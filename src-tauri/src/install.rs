use std::fs::File;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{params, Connection, OptionalExtension};
use zip::ZipArchive;

use crate::agents::AgentDef;
use crate::classify::CATEGORIES;
use crate::error::{AppError, AppResult};
use crate::frontmatter::parse_skill;
use crate::models::{
    InstallBatchResult, InstallFailure, InstallInput, InstallResult, SkillUpdateInfo,
};
use crate::paths::{is_under, simplify_path, validate_mount_name, Workspace};
use crate::sources::parse_github_url;

pub const MAX_IMPORT_BYTES: u64 = 200 * 1024 * 1024;
pub const MAX_IMPORT_FILES: usize = 20_000;

static STAGING_SEQ: AtomicU64 = AtomicU64::new(0);

fn skip_component(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        ".git" | "node_modules" | "__macosx" | ".ds_store" | "thumbs.db"
    )
}

pub fn unique_staging_dir(workspace: &Workspace, prefix: &str) -> AppResult<PathBuf> {
    let base = workspace.root.join("vault").join("_staging");
    std::fs::create_dir_all(&base)?;
    let seq = STAGING_SEQ.fetch_add(1, Ordering::Relaxed);
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let dir = base.join(format!("{prefix}-{millis}-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn sanitize_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in raw.trim().to_lowercase().chars() {
        if ch.is_alphanumeric() || matches!(ch, '.' | '_') {
            out.push(ch);
            last_dash = false;
        } else if matches!(
            ch,
            ' ' | '-' | '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
        ) && !last_dash
            && !out.is_empty()
        {
            out.push('-');
            last_dash = true;
        }
    }
    let mut cleaned = out.trim_matches(['-', '.', ' ']).to_string();
    if cleaned.chars().count() > 80 {
        cleaned = cleaned.chars().take(80).collect();
        cleaned = cleaned.trim_matches(['-', '.', ' ']).to_string();
    }
    if cleaned.is_empty() {
        cleaned = "skill".to_string();
    }
    if validate_mount_name(&cleaned).is_err() {
        let stem = cleaned.split('.').next().unwrap_or("").to_ascii_uppercase();
        if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ((stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.len() == 4
                && stem.as_bytes()[3].is_ascii_digit())
        {
            cleaned = format!("skill-{cleaned}");
        }
    }
    cleaned
}

/// Copies a directory into `dest`, skipping VCS/build noise and symlinks.
pub fn copy_dir_filtered(src: &Path, dest: &Path) -> AppResult<usize> {
    std::fs::create_dir_all(dest)?;
    let mut files = 0usize;
    let mut bytes = 0u64;
    let mut stack: Vec<(PathBuf, PathBuf)> = vec![(src.to_path_buf(), dest.to_path_buf())];
    while let Some((from, to)) = stack.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&from)?
            .flatten()
            .map(|entry| {
                (
                    entry.file_name().to_string_lossy().to_string(),
                    entry.path(),
                )
            })
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, path) in entries {
            if skip_component(&name) {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            let target = to.join(&name);
            if meta.is_dir() {
                std::fs::create_dir_all(&target)?;
                stack.push((path, target));
            } else if meta.is_file() {
                files += 1;
                bytes = bytes.saturating_add(meta.len());
                if files > MAX_IMPORT_FILES {
                    return Err(AppError::invalid(format!(
                        "来源文件数超过上限 {MAX_IMPORT_FILES}"
                    )));
                }
                if bytes > MAX_IMPORT_BYTES {
                    return Err(AppError::invalid("来源内容超过 200MB 上限"));
                }
                std::fs::copy(&path, &target)?;
            }
        }
    }
    Ok(files)
}

/// Safely extracts a zip archive. Rejects absolute paths, `..` and drive prefixes;
/// optionally strips N leading components and restricts to `subpath`.
pub fn extract_zip_filtered(
    zip_path: &Path,
    dest: &Path,
    strip_components: usize,
    subpath: Option<&str>,
    max_bytes: u64,
    max_files: usize,
) -> AppResult<usize> {
    let file = File::open(zip_path)
        .map_err(|e| AppError::io(format!("无法打开 ZIP：{}（{e}）", simplify_path(zip_path))))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| AppError::invalid(format!("ZIP 文件无效：{e}")))?;
    std::fs::create_dir_all(dest)?;
    let sub_components: Vec<String> = subpath
        .unwrap_or("")
        .split(['/', '\\'])
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_lowercase())
        .collect();
    let mut total_bytes = 0u64;
    let mut files = 0usize;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| AppError::invalid(format!("读取 ZIP 条目失败：{e}")))?;
        let Some(rel) = entry.enclosed_name() else {
            return Err(AppError::path_escape(
                "ZIP 包含越界路径（../ 或绝对路径），已拒绝",
            ));
        };
        let mut comps: Vec<String> = Vec::new();
        for comp in rel.components() {
            match comp {
                Component::Normal(part) => comps.push(part.to_string_lossy().to_string()),
                Component::CurDir => {}
                _ => {
                    return Err(AppError::path_escape(
                        "ZIP 包含绝对路径、盘符或父级目录组件，已拒绝",
                    ))
                }
            }
        }
        if comps.len() <= strip_components {
            continue;
        }
        let mut rest: Vec<String> = comps.split_off(strip_components);
        if !sub_components.is_empty() {
            if rest.len() < sub_components.len()
                || !rest
                    .iter()
                    .take(sub_components.len())
                    .zip(sub_components.iter())
                    .all(|(a, b)| a.to_lowercase() == *b)
            {
                continue;
            }
            rest = rest.split_off(sub_components.len());
        }
        if rest.is_empty() || rest.iter().any(|part| skip_component(part)) {
            continue;
        }
        let mut target = dest.to_path_buf();
        for part in &rest {
            target.push(part);
        }
        if !is_under_lexical(&target, dest) {
            return Err(AppError::path_escape("ZIP 条目解析后越出目标目录，已拒绝"));
        }
        if entry.is_dir() {
            std::fs::create_dir_all(&target)?;
            continue;
        }
        files += 1;
        if files > max_files {
            return Err(AppError::invalid(format!("ZIP 文件数超过上限 {max_files}")));
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let remaining = max_bytes.saturating_sub(total_bytes);
        let mut out = File::create(&target)?;
        let written = io::copy(&mut entry.by_ref().take(remaining + 1), &mut out)?;
        if written > remaining {
            return Err(AppError::invalid(format!(
                "ZIP 解压体积超过上限 {} MB",
                max_bytes / (1024 * 1024)
            )));
        }
        total_bytes += written;
    }
    Ok(files)
}

fn is_under_lexical(path: &Path, base: &Path) -> bool {
    let mut depth = 0i32;
    let base_count = base.components().count();
    let mut count = 0usize;
    for comp in path.components() {
        count += 1;
        match comp {
            Component::Normal(_) => {
                if count > base_count {
                    depth += 1;
                }
            }
            Component::ParentDir => depth -= 1,
            _ => {}
        }
    }
    depth >= 0 && count >= base_count
}

/// Descends through a single wrapper directory (e.g. repo-main/) when the selected
/// folder/zip has no root SKILL.md.
pub fn effective_root(dir: &Path) -> PathBuf {
    let mut current = dir.to_path_buf();
    for _ in 0..4 {
        let has_md = std::fs::read_dir(&current)
            .map(|entries| {
                entries.flatten().any(|e| {
                    e.file_type().map(|t| t.is_file()).unwrap_or(false)
                        && e.file_name()
                            .to_string_lossy()
                            .eq_ignore_ascii_case("SKILL.md")
                })
            })
            .unwrap_or(false);
        if has_md {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&current) else {
            break;
        };
        let children: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .map(|n| !n.to_string_lossy().starts_with('.'))
                    .unwrap_or(false)
            })
            .collect();
        if children.len() == 1 && children[0].is_dir() && !crate::mounts::is_link_like(&children[0])
        {
            current = children[0].clone();
        } else {
            break;
        }
    }
    current
}

pub fn find_first_skill_md(dir: &Path) -> Option<PathBuf> {
    fn walk(dir: &Path, depth: usize, visited: &mut usize) -> Option<PathBuf> {
        if depth == 0 || *visited > 5000 {
            return None;
        }
        let mut entries: Vec<(String, PathBuf, std::fs::FileType)> = std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                Some((name, e.path(), e.file_type().ok()?))
            })
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, path, ft) in &entries {
            if ft.is_file() && name.eq_ignore_ascii_case("SKILL.md") {
                return Some(path.clone());
            }
        }
        for (name, path, ft) in entries {
            if skip_component(&name) || ft.is_symlink() || !ft.is_dir() {
                continue;
            }
            *visited += 1;
            if let Some(found) = walk(&path, depth - 1, visited) {
                return Some(found);
            }
        }
        None
    }
    let mut visited = 0;
    walk(dir, 10, &mut visited)
}

#[derive(Debug, Clone)]
struct RootMeta {
    description: String,
    version: String,
    license: String,
}

#[derive(Debug, Clone)]
struct GithubSource {
    repo: String,
    url: String,
    owner: String,
    repo_slug: String,
    branch: String,
    subpath: String,
    remote_sha: String,
}

#[derive(Debug)]
pub struct PreparedInstall {
    staging: PathBuf,
    content_root: PathBuf,
    slug: String,
    input: InstallInput,
    github: Option<GithubSource>,
    root_meta: Option<RootMeta>,
}

impl PreparedInstall {
    pub fn cleanup(&self) {
        let _ = std::fs::remove_dir_all(&self.staging);
    }
}

/// Progress/cancellation hooks used by background install jobs. All callbacks are
/// synchronous; `is_cancelled` is polled at phase boundaries and per download chunk.
pub struct InstallObserver<'a> {
    pub on_phase: &'a dyn Fn(&str),
    pub on_download: &'a dyn Fn(u64, Option<u64>),
    pub is_cancelled: &'a dyn Fn() -> bool,
}

impl<'a> InstallObserver<'a> {
    fn phase(&self, name: &str) {
        (self.on_phase)(name);
    }

    fn progress(&self, done: u64, total: Option<u64>) {
        (self.on_download)(done, total);
    }

    pub fn cancelled(&self) -> bool {
        (self.is_cancelled)()
    }
}

pub fn cancelled_error() -> AppError {
    AppError::new(crate::error::codes::CANCELLED, "安装任务已取消")
}

/// Removes nested `SKILL.md` copies that are byte-identical to the repository-root
/// `SKILL.md` and are the only entry in their directory (a common plugin-marketplace
/// layout, e.g. `SKILL.md` + `skills/<name>/SKILL.md`). This keeps single-skill
/// repositories installing as a 技能 rather than a two-child 技能包.
fn prune_duplicate_root_skill_copies(root: &Path) -> usize {
    let Ok(root_bytes) = std::fs::read(root.join("SKILL.md")) else {
        return 0;
    };
    let mut duplicates: Vec<PathBuf> = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        visited += 1;
        if visited > 4000 {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let children: Vec<(String, PathBuf, std::fs::FileType)> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().to_string();
                if skip_component(&name) {
                    return None;
                }
                let meta = std::fs::symlink_metadata(entry.path()).ok()?;
                let file_type = meta.file_type();
                if file_type.is_symlink() {
                    return None;
                }
                Some((name, entry.path(), file_type))
            })
            .collect();
        if dir != root {
            if let [(name, path, file_type)] = children.as_slice() {
                if file_type.is_file()
                    && name.eq_ignore_ascii_case("SKILL.md")
                    && std::fs::read(path)
                        .map(|bytes| bytes == root_bytes)
                        .unwrap_or(false)
                {
                    duplicates.push(dir.clone());
                    continue;
                }
            }
        }
        for (_, path, file_type) in children {
            if file_type.is_dir() {
                stack.push(path);
            }
        }
    }
    let mut removed = 0usize;
    for dup in duplicates {
        if std::fs::remove_dir_all(&dup).is_ok() {
            removed += 1;
            let mut current = dup.parent().map(Path::to_path_buf);
            while let Some(parent) = current {
                if parent == root || !is_under_lexical(&parent, root) {
                    break;
                }
                let empty = std::fs::read_dir(&parent)
                    .map(|mut entries| entries.next().is_none())
                    .unwrap_or(false);
                if !empty || std::fs::remove_dir(&parent).is_err() {
                    break;
                }
                current = parent.parent().map(Path::to_path_buf);
            }
        }
    }
    removed
}

struct PlacedInstall {
    target: PathBuf,
    slug: String,
    input: InstallInput,
    github: Option<GithubSource>,
    root_meta: Option<RootMeta>,
}

fn resolve_github_branch(owner: &str, repo: &str, requested: &str) -> AppResult<(String, String)> {
    if requested.trim().is_empty() {
        if let Ok(found) = crate::updates::fetch_remote_head(owner, repo, "") {
            return Ok(found);
        }
        let info = crate::updates::fetch_github_repo_info(owner, repo)?;
        let branch = info.default_branch.trim().to_string();
        if branch.is_empty() {
            return Err(AppError::io("无法确定 GitHub 仓库的默认分支"));
        }
        return crate::updates::fetch_remote_head(owner, repo, &branch)
            .map_err(|err| AppError::io(format!("无法访问 GitHub 分支 {branch}：{err}")));
    }
    crate::updates::fetch_remote_head(owner, repo, requested)
        .map_err(|err| AppError::io(format!("无法访问 GitHub 仓库或分支：{err}")))
}

/// GitHub repos with the same repository name (e.g. several `agent-skills` collections)
/// would collide on the repo-derived slug; when that directory already exists, fall back
/// to `<owner>-<slug>` so both collections can be installed side by side. An explicit
/// user-supplied slug never falls back and reports the conflict instead.
fn github_slug_fallback(packs_dir: &Path, slug: &str, owner: &str) -> String {
    if std::fs::symlink_metadata(packs_dir.join(slug)).is_err() {
        return slug.to_string();
    }
    let alt = sanitize_slug(&format!("{owner}-{slug}"));
    if validate_mount_name(&alt).is_ok() {
        alt
    } else {
        slug.to_string()
    }
}

fn missing_skill_message(kind: &str, repo_ref: Option<&str>, subpath: Option<&str>) -> String {
    if kind == "github" {
        if let Some(sub) = subpath.filter(|value| !value.is_empty()) {
            return format!(
                "链接指定的子目录「{sub}」中没有找到 SKILL.md，无法作为技能安装。请确认 /tree/<分支>/<子目录>（或 /blob/…/SKILL.md）指向包含 SKILL.md 的技能目录，可打开仓库页面核对目录结构后重试。"
            );
        }
        let repo = repo_ref.unwrap_or("该仓库");
        return format!(
            "仓库 {repo} 中没有找到 SKILL.md，无法作为技能或技能包安装。它可能不是技能仓库，或技能位于需要指定的子目录中：可改用 https://github.com/{repo}/tree/<分支>/<子目录> 链接重试；也可以打开仓库页面查看 README 的手动安装说明，把技能下载到本地后用「本地文件夹 / ZIP」安装。"
        );
    }
    "来源中没有找到 SKILL.md，无法作为技能安装；请确认选择的是包含 SKILL.md 的技能目录或压缩包。"
        .to_string()
}

pub fn prepare_install(workspace: &Workspace, input: &InstallInput) -> AppResult<PreparedInstall> {
    prepare_install_with(workspace, input, None)
}

pub fn prepare_install_with(
    workspace: &Workspace,
    input: &InstallInput,
    observer: Option<&InstallObserver>,
) -> AppResult<PreparedInstall> {
    let kind = input.kind.trim().to_lowercase();
    if !matches!(kind.as_str(), "folder" | "zip" | "github") {
        return Err(AppError::invalid("来源类型只能是 folder、zip 或 github"));
    }
    let raw_path = input.path.trim();
    if raw_path.is_empty() {
        return Err(AppError::invalid(
            "请选择要安装的文件夹、ZIP 文件或输入 GitHub 仓库链接",
        ));
    }
    let staging = unique_staging_dir(workspace, "import")?;
    let content = staging.join("content");
    let result: AppResult<PreparedInstall> = (|| {
        let mut local_fallback = String::new();
        let mut github: Option<GithubSource> = None;
        let mut github_fallback: Option<String> = None;
        match kind.as_str() {
            "folder" | "zip" => {
                let source = PathBuf::from(raw_path);
                if !source.is_absolute() {
                    return Err(AppError::invalid("来源路径必须是绝对路径"));
                }
                let source = std::fs::canonicalize(&source)
                    .map_err(|_| AppError::not_found(format!("来源不存在：{raw_path}")))?;
                if is_under(&source, &workspace.packs_dir)
                    || is_under(&workspace.packs_dir, &source)
                {
                    return Err(AppError::invalid("不能从技能库内部导入"));
                }
                local_fallback = source
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "skill".to_string());
                if kind == "folder" {
                    if !source.is_dir() {
                        return Err(AppError::invalid("选择的路径不是文件夹"));
                    }
                    if source == workspace.packs_dir || is_under(&workspace.packs_dir, &source) {
                        return Err(AppError::invalid("不能直接导入整个 vault/_packs 目录"));
                    }
                    copy_dir_filtered(&source, &content)?;
                } else {
                    if !source.is_file() {
                        return Err(AppError::invalid("选择的路径不是 ZIP 文件"));
                    }
                    extract_zip_filtered(
                        &source,
                        &content,
                        0,
                        None,
                        MAX_IMPORT_BYTES,
                        MAX_IMPORT_FILES,
                    )?;
                }
            }
            "github" => {
                let gh = parse_github_url(raw_path)?;
                let repo_ref = format!("{}/{}", gh.owner, gh.repo);
                let check_cancel = |observer: Option<&InstallObserver>| -> AppResult<()> {
                    if observer.map(|item| item.cancelled()).unwrap_or(false) {
                        Err(cancelled_error())
                    } else {
                        Ok(())
                    }
                };
                check_cancel(observer)?;
                if let Some(item) = observer {
                    item.phase("resolve");
                }
                let (remote_sha, branch) = resolve_github_branch(&gh.owner, &gh.repo, &gh.branch)?;
                check_cancel(observer)?;
                if let Some(item) = observer {
                    item.phase("download");
                }
                let zip_path = staging.join("source.zip");
                let download_url = format!(
                    "https://codeload.github.com/{}/{}/zip/refs/heads/{}",
                    crate::updates::encode_segment(&gh.owner),
                    crate::updates::encode_segment(&gh.repo),
                    crate::updates::encode_segment(&branch)
                );
                let downloaded = match observer {
                    Some(obs) => crate::updates::download_url_to_file_with(
                        &download_url,
                        &zip_path,
                        crate::updates::MAX_SKILL_ZIP_BYTES,
                        15,
                        120,
                        |done, total| {
                            obs.progress(done, total);
                            !obs.cancelled()
                        },
                    ),
                    None => crate::updates::download_url_to_file(
                        &download_url,
                        &zip_path,
                        crate::updates::MAX_SKILL_ZIP_BYTES,
                        15,
                        120,
                    ),
                };
                if let Err(err) = downloaded {
                    if err.code == crate::error::codes::CANCELLED {
                        return Err(err);
                    }
                    return Err(AppError::io(format!(
                        "下载 GitHub 仓库失败（{repo_ref}，分支 {branch}）：{}。请确认链接中的仓库可公开访问、分支存在；私有仓库无法匿名下载，可打开仓库页面手动下载后用「本地文件夹 / ZIP」安装。",
                        err.message
                    )));
                }
                check_cancel(observer)?;
                if let Some(item) = observer {
                    item.phase("extract");
                }
                let sub = gh.subpath.trim();
                let extracted = extract_zip_filtered(
                    &zip_path,
                    &content,
                    1,
                    if sub.is_empty() { None } else { Some(sub) },
                    MAX_IMPORT_BYTES,
                    MAX_IMPORT_FILES,
                );
                let _ = std::fs::remove_file(&zip_path);
                let extracted_count = extracted?;
                if extracted_count == 0 && !sub.is_empty() {
                    return Err(AppError::invalid(format!(
                        "仓库 {repo_ref} 中不存在子目录「{sub}」（或该子目录为空）。请核对 /tree/<分支>/<子目录> 链接中的分支与目录拼写，或打开仓库页面查看目录结构后重试。"
                    )));
                }
                // Plugin-marketplace repos often ship a copy of the root SKILL.md under
                // skills/<name>/; drop identical single-file copies so the repo installs
                // as a single 技能 instead of a 技能包 with duplicate children.
                let _ = prune_duplicate_root_skill_copies(&content);
                github_fallback = if !sub.is_empty() {
                    sub.split(['/', '\\'])
                        .rfind(|part| !part.is_empty())
                        .map(str::to_string)
                } else {
                    Some(gh.repo.clone())
                };
                github = Some(GithubSource {
                    repo: repo_ref,
                    url: gh.url.clone(),
                    owner: gh.owner.clone(),
                    repo_slug: gh.repo.clone(),
                    branch,
                    subpath: gh.subpath.clone(),
                    remote_sha,
                });
            }
            _ => unreachable!(),
        }
        let effective = effective_root(&content);
        let root_md = effective.join("SKILL.md");
        let root_meta = if root_md.is_file() {
            let raw = std::fs::read_to_string(&root_md).unwrap_or_default();
            let parsed = parse_skill(&raw);
            Some(RootMeta {
                description: parsed
                    .frontmatter
                    .description
                    .trim()
                    .chars()
                    .take(4000)
                    .collect(),
                version: parsed.frontmatter.version.trim().to_string(),
                license: parsed.frontmatter.license.trim().to_string(),
            })
        } else {
            None
        };
        let first_md = if root_meta.is_some() {
            Some(root_md)
        } else {
            find_first_skill_md(&effective)
        };
        let Some(first_md) = first_md else {
            let repo_ref = github.as_ref().map(|item| item.repo.clone());
            let subpath = github.as_ref().map(|item| item.subpath.clone());
            return Err(AppError::invalid(missing_skill_message(
                &kind,
                repo_ref.as_deref(),
                subpath.as_deref(),
            )));
        };
        let raw = std::fs::read_to_string(&first_md).unwrap_or_default();
        let parsed = parse_skill(&raw);
        let fm_name = parsed.frontmatter.name.trim().to_string();
        let has_root_md = root_meta.is_some();
        let fallback_name = if kind == "github" {
            github_fallback.unwrap_or_else(|| "skill".to_string())
        } else {
            local_fallback
        };
        let prefer_source_name = kind == "github" && !has_root_md;
        let candidate_raw = input
            .slug
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or({
                if fm_name.is_empty() || prefer_source_name {
                    None
                } else {
                    Some(fm_name)
                }
            })
            .unwrap_or(fallback_name);
        let mut slug = sanitize_slug(&candidate_raw);
        if kind == "github"
            && input
                .slug
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
            && prefer_source_name
        {
            if let Some(owner) = github.as_ref().map(|item| item.owner.as_str()) {
                slug = github_slug_fallback(&workspace.packs_dir, &slug, owner);
            }
        }
        validate_mount_name(&slug)?;
        let canonical_effective = std::fs::canonicalize(&effective)?;
        let canonical_content = std::fs::canonicalize(&content)?;
        if !is_under(&canonical_effective, &canonical_content) {
            return Err(AppError::path_escape("导入内容越出了暂存目录"));
        }
        Ok(PreparedInstall {
            staging: staging.clone(),
            content_root: canonical_effective,
            slug,
            input: input.clone(),
            github,
            root_meta,
        })
    })();
    result.inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&staging);
    })
}

fn place_prepared(workspace: &Workspace, prepared: PreparedInstall) -> AppResult<PlacedInstall> {
    validate_mount_name(&prepared.slug)?;
    let target = workspace.packs_dir.join(&prepared.slug);
    if std::fs::symlink_metadata(&target).is_ok() {
        prepared.cleanup();
        return Err(AppError::conflict(format!(
            "技能目录已存在：{}（不会覆盖已有技能）",
            prepared.slug
        ))
        .with_detail("可在安装时指定另一个名称"));
    }
    if let Err(err) = std::fs::rename(&prepared.content_root, &target) {
        prepared.cleanup();
        return Err(err.into());
    }
    prepared.cleanup();
    Ok(PlacedInstall {
        target,
        slug: prepared.slug,
        input: prepared.input,
        github: prepared.github,
        root_meta: prepared.root_meta,
    })
}

fn finalize_placed(
    conn: &mut Connection,
    workspace: &Workspace,
    agents: &[AgentDef],
    placed: &[PlacedInstall],
) -> AppResult<Vec<InstallResult>> {
    if placed.is_empty() {
        return Ok(Vec::new());
    }
    let fps = crate::db::get_fingerprints(conn)?;
    let outcome = crate::scanner::scan_packs(&workspace.packs_dir, &fps, false, |_| {})?;
    crate::db::apply_scan(conn, &outcome, false)?;
    let _ = crate::mounts::reconcile_mounts(conn, agents, &workspace.packs_dir);
    let checked_at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mut results = Vec::new();
    for item in placed {
        if let Some(category) = item
            .input
            .category
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
        {
            let category = if CATEGORIES.contains(&category) {
                category.to_string()
            } else {
                category.chars().take(40).collect()
            };
            conn.execute(
                "UPDATE packs SET category = ?1, category_source = 'manual' WHERE slug = ?2",
                params![category, item.slug],
            )?;
        }
        if let Some(meta) = &item.root_meta {
            conn.execute(
                "UPDATE packs SET
                    description = CASE WHEN TRIM(description) = '' THEN ?1 ELSE description END,
                    version = CASE WHEN TRIM(version) = '' THEN ?2 ELSE version END,
                    license = CASE WHEN TRIM(license) = '' THEN ?3 ELSE license END
                 WHERE slug = ?4",
                params![meta.description, meta.version, meta.license, item.slug],
            )?;
        }
        if let Some(gh) = &item.github {
            conn.execute(
                "UPDATE packs SET repo = ?1, url = ?2, owner = ?3, repo_slug = ?4,
                    branch = ?5, subpath = ?6
                 WHERE slug = ?7",
                params![
                    gh.repo,
                    gh.url,
                    gh.owner,
                    gh.repo_slug,
                    gh.branch,
                    gh.subpath,
                    item.slug
                ],
            )?;
            let local_version: String = conn
                .query_row(
                    "SELECT version FROM packs WHERE slug = ?1",
                    params![item.slug],
                    |row| row.get(0),
                )
                .optional()?
                .unwrap_or_default();
            let short = &gh.remote_sha[..gh.remote_sha.len().min(7)];
            let info = SkillUpdateInfo {
                slug: item.slug.clone(),
                status: "up_to_date".to_string(),
                local_version,
                remote_sha: gh.remote_sha.clone(),
                remote_ref: gh.branch.clone(),
                checked_at: checked_at.clone(),
                message: format!("已记录安装时的远端提交 {short}；再次检查即可判断是否有更新"),
                official_url: gh.url.clone(),
            };
            crate::db::save_pack_update(conn, &info)?;
        }
        crate::db::rebuild_fts_pack(conn, &item.slug)?;
        let (name, kind, sub_skills, category): (String, String, i64, String) = conn
            .query_row(
                "SELECT name, kind, skill_count, category FROM packs WHERE slug = ?1",
                params![item.slug],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::internal("安装后未在索引中找到该技能"))?;
        results.push(InstallResult {
            slug: item.slug.clone(),
            name,
            kind,
            sub_skills: sub_skills.max(0) as usize,
            category,
        });
    }
    Ok(results)
}

pub fn install_prepared_single(
    conn: &mut Connection,
    workspace: &Workspace,
    agents: &[AgentDef],
    prepared: PreparedInstall,
) -> AppResult<InstallResult> {
    let placed = place_prepared(workspace, prepared)?;
    let target = placed.target.clone();
    match finalize_placed(conn, workspace, agents, std::slice::from_ref(&placed)) {
        Ok(mut results) => results
            .pop()
            .ok_or_else(|| AppError::internal("安装后未在索引中找到该技能")),
        Err(err) => Err(AppError::io(format!(
            "技能已复制到 {}，但建立索引失败：{}",
            simplify_path(&target),
            err.message
        ))),
    }
}

pub fn install_skill_from_source(
    conn: &mut Connection,
    workspace: &Workspace,
    agents: &[AgentDef],
    input: &InstallInput,
) -> AppResult<InstallResult> {
    let prepared = prepare_install(workspace, input)?;
    install_prepared_single(conn, workspace, agents, prepared)
}

pub fn finish_prepared_batch(
    conn: &mut Connection,
    workspace: &Workspace,
    agents: &[AgentDef],
    prepared: Vec<PreparedInstall>,
    mut failed: Vec<InstallFailure>,
) -> AppResult<InstallBatchResult> {
    let mut placed = Vec::new();
    for item in prepared {
        let source = item.input.path.clone();
        match place_prepared(workspace, item) {
            Ok(placed_item) => placed.push(placed_item),
            Err(error) => failed.push(InstallFailure { source, error }),
        }
    }
    let succeeded = finalize_placed(conn, workspace, agents, &placed)?;
    Ok(InstallBatchResult { succeeded, failed })
}

pub fn install_skills_batch_from_sources(
    conn: &mut Connection,
    workspace: &Workspace,
    agents: &[AgentDef],
    inputs: &[InstallInput],
) -> AppResult<InstallBatchResult> {
    let mut failed: Vec<InstallFailure> = Vec::new();
    let mut prepared = Vec::new();
    for input in inputs {
        match prepare_install(workspace, input) {
            Ok(item) => prepared.push(item),
            Err(error) => failed.push(InstallFailure {
                source: input.path.clone(),
                error,
            }),
        }
    }
    finish_prepared_batch(conn, workspace, agents, prepared, failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::Workspace;
    use std::io::Write;

    fn write_skill(dir: &Path, name: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: new skill\n---\n\n# {name}\n"),
        )
        .unwrap();
    }

    fn workspace(tmp: &Path) -> Workspace {
        let root = std::fs::canonicalize(tmp).unwrap();
        let packs = root.join("vault").join("_packs");
        std::fs::create_dir_all(&packs).unwrap();
        Workspace {
            root,
            packs_dir: std::fs::canonicalize(&packs).unwrap(),
        }
    }

    fn conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::init_schema(&conn).unwrap();
        conn
    }

    #[test]
    fn install_from_folder_creates_skill_with_empty_summary() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = workspace(tmp.path());
        let source = tmp.path().join("my-folder-skill");
        write_skill(&source.join("nested"), "my-new-skill");
        std::fs::write(source.join("nested").join("helper.txt"), "x").unwrap();
        let mut conn = conn();
        let result = install_skill_from_source(
            &mut conn,
            &ws,
            &[],
            &InstallInput {
                kind: "folder".into(),
                path: source.to_string_lossy().to_string(),
                slug: None,
                category: Some("写作内容".into()),
            },
        )
        .unwrap();
        assert_eq!(result.slug, "my-new-skill");
        assert_eq!(result.sub_skills, 1);
        assert_eq!(result.kind, "skill");
        assert_eq!(result.category, "写作内容");
        let (summary, source_col): (String, String) = conn
            .query_row(
                "SELECT summary, category_source FROM packs WHERE slug = ?1",
                params![result.slug],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(
            summary.is_empty(),
            "new skills must start without a Chinese summary"
        );
        assert_eq!(source_col, "manual");
        assert!(ws.packs_dir.join("my-new-skill").join("SKILL.md").is_file());

        // Installing again with the same slug must not overwrite.
        let again = install_skill_from_source(
            &mut conn,
            &ws,
            &[],
            &InstallInput {
                kind: "folder".into(),
                path: source.to_string_lossy().to_string(),
                slug: Some("my-new-skill".into()),
                category: None,
            },
        )
        .unwrap_err();
        assert_eq!(again.code, crate::error::codes::CONFLICT);
    }

    #[test]
    fn install_from_zip_unwraps_wrapper_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = workspace(tmp.path());
        let zip_path = tmp.path().join("skill.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            writer
                .start_file("repo-main/wrapper/SKILL.md", options)
                .unwrap();
            writer
                .write_all(b"---\nname: zip-skill\ndescription: from zip\n---\n\n# zip\n")
                .unwrap();
            writer
                .start_file("repo-main/wrapper/scripts/run.py", options)
                .unwrap();
            writer.write_all(b"print('ok')\n").unwrap();
            writer.finish().unwrap();
        }
        let mut conn = conn();
        let result = install_skill_from_source(
            &mut conn,
            &ws,
            &[],
            &InstallInput {
                kind: "zip".into(),
                path: zip_path.to_string_lossy().to_string(),
                slug: None,
                category: None,
            },
        )
        .unwrap();
        assert_eq!(result.slug, "zip-skill");
        assert_eq!(result.kind, "skill");
        assert!(ws
            .packs_dir
            .join("zip-skill")
            .join("scripts/run.py")
            .is_file());
    }

    #[test]
    fn zip_slip_entries_are_rejected_and_staging_cleaned() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = workspace(tmp.path());
        let zip_path = tmp.path().join("evil.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file("../evil.txt", options).unwrap();
            writer.write_all(b"owned").unwrap();
            writer.finish().unwrap();
        }
        let mut conn = conn();
        let err = install_skill_from_source(
            &mut conn,
            &ws,
            &[],
            &InstallInput {
                kind: "zip".into(),
                path: zip_path.to_string_lossy().to_string(),
                slug: Some("evil".into()),
                category: None,
            },
        )
        .unwrap_err();
        assert_eq!(err.code, crate::error::codes::PATH_ESCAPE);
        assert!(!tmp.path().join("evil.txt").exists());
        assert!(!ws.packs_dir.join("evil").exists());
        let staging = ws.root.join("vault").join("_staging");
        if staging.is_dir() {
            assert_eq!(std::fs::read_dir(staging).unwrap().count(), 0);
        }
    }

    #[test]
    fn zip_without_skill_md_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = workspace(tmp.path());
        let zip_path = tmp.path().join("empty.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            writer
                .start_file("README.md", zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(b"no skill here").unwrap();
            writer.finish().unwrap();
        }
        let mut conn = conn();
        let err = install_skill_from_source(
            &mut conn,
            &ws,
            &[],
            &InstallInput {
                kind: "zip".into(),
                path: zip_path.to_string_lossy().to_string(),
                slug: None,
                category: None,
            },
        )
        .unwrap_err();
        assert_eq!(err.code, crate::error::codes::INVALID_ARGUMENT);
        let staging = ws.root.join("vault").join("_staging");
        if staging.is_dir() {
            assert_eq!(std::fs::read_dir(staging).unwrap().count(), 0);
        }
    }

    #[test]
    fn slug_sanitizer_keeps_cjk_and_removes_bad_chars() {
        assert_eq!(sanitize_slug("My Cool Skill!"), "my-cool-skill");
        assert_eq!(sanitize_slug("../../etc/passwd"), "etc-passwd");
        assert_eq!(sanitize_slug("中文技能"), "中文技能");
        assert_eq!(sanitize_slug("   "), "skill");
    }

    fn write_zip(dir: &Path, file_name: &str, entries: &[(&str, &str)]) -> PathBuf {
        let zip_path = dir.join(file_name);
        let file = File::create(&zip_path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for (name, content) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(content.as_bytes()).unwrap();
        }
        writer.finish().unwrap();
        zip_path
    }

    #[test]
    fn batch_zip_install_reports_partial_failures_and_populates_frontmatter_metadata() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = workspace(tmp.path());
        let inputs_dir = tmp.path().join("archives");
        std::fs::create_dir_all(&inputs_dir).unwrap();
        let zip_a = write_zip(
            &inputs_dir,
            "a.zip",
            &[(
                "skill-a/SKILL.md",
                "---\nname: skill-a\ndescription: Alpha official description\nversion: 2.3.1\nlicense: Apache-2.0\n---\n\n# Alpha\n",
            )],
        );
        let zip_b = write_zip(
            &inputs_dir,
            "b.zip",
            &[(
                "skill-b/SKILL.md",
                "---\nname: skill-b\ndescription: Beta description\n---\n\n# Beta\n",
            )],
        );
        let zip_bad = write_zip(
            &inputs_dir,
            "bad.zip",
            &[("README.md", "no skill markdown here")],
        );
        let inputs = vec![
            InstallInput {
                kind: "zip".into(),
                path: zip_a.to_string_lossy().to_string(),
                slug: None,
                category: Some("软件开发".into()),
            },
            InstallInput {
                kind: "zip".into(),
                path: zip_b.to_string_lossy().to_string(),
                slug: None,
                category: None,
            },
            InstallInput {
                kind: "zip".into(),
                path: zip_bad.to_string_lossy().to_string(),
                slug: None,
                category: None,
            },
        ];
        let mut conn = conn();
        let result = install_skills_batch_from_sources(&mut conn, &ws, &[], &inputs).unwrap();
        assert_eq!(result.succeeded.len(), 2);
        assert_eq!(result.failed.len(), 1);
        assert!(result.failed[0].source.contains("bad.zip"));
        assert_eq!(
            result.failed[0].error.code,
            crate::error::codes::INVALID_ARGUMENT
        );
        assert_eq!(result.succeeded[0].slug, "skill-a");
        assert_eq!(result.succeeded[0].category, "软件开发");
        assert_eq!(result.succeeded[1].slug, "skill-b");
        assert!(ws.packs_dir.join("skill-a").is_dir());
        assert!(ws.packs_dir.join("skill-b").is_dir());
        assert!(!ws.packs_dir.join("bad").exists());
        let (description, version, license): (String, String, String) = conn
            .query_row(
                "SELECT description, version, license FROM packs WHERE slug = 'skill-a'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(description, "Alpha official description");
        assert_eq!(version, "2.3.1");
        assert_eq!(license, "Apache-2.0");
        let staging = ws.root.join("vault").join("_staging");
        if staging.is_dir() {
            assert_eq!(std::fs::read_dir(staging).unwrap().count(), 0);
        }
    }

    #[test]
    fn install_multiskill_collection_is_typed_as_bundle() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = workspace(tmp.path());
        let source = tmp.path().join("skill-collection");
        write_skill(&source, "skill-collection");
        write_skill(&source.join("skills").join("alpha"), "alpha");
        write_skill(&source.join("skills").join("beta"), "beta");
        let mut conn = conn();
        let result = install_skill_from_source(
            &mut conn,
            &ws,
            &[],
            &InstallInput {
                kind: "folder".into(),
                path: source.to_string_lossy().to_string(),
                slug: None,
                category: None,
            },
        )
        .unwrap();
        assert_eq!(result.slug, "skill-collection");
        assert_eq!(result.kind, "bundle");
        assert_eq!(result.sub_skills, 3);
        let kind: String = conn
            .query_row(
                "SELECT kind FROM packs WHERE slug = ?1",
                params![result.slug],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kind, "bundle");
    }

    #[test]
    fn prune_removes_only_identical_single_file_root_skill_copies() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("repo");
        std::fs::create_dir_all(&root).unwrap();
        let root_md = "---\nname: humanizer\ndescription: rewrite prose\n---\n\n# Humanizer\n";
        std::fs::write(root.join("SKILL.md"), root_md).unwrap();
        // Exact copy, only entry in its directory → pruned.
        std::fs::create_dir_all(root.join("skills").join("humanizer")).unwrap();
        std::fs::write(root.join("skills/humanizer/SKILL.md"), root_md).unwrap();
        // Copy with extra assets → kept.
        std::fs::create_dir_all(root.join("skills").join("with-assets")).unwrap();
        std::fs::write(root.join("skills/with-assets/SKILL.md"), root_md).unwrap();
        std::fs::write(root.join("skills/with-assets/notes.txt"), "keep").unwrap();
        // Different content → kept.
        std::fs::create_dir_all(root.join("skills").join("other")).unwrap();
        std::fs::write(
            root.join("skills/other/SKILL.md"),
            "---\nname: other\n---\n\n# other\n",
        )
        .unwrap();

        let removed = prune_duplicate_root_skill_copies(&root);
        assert_eq!(removed, 1);
        assert!(root.join("SKILL.md").is_file());
        assert!(!root.join("skills/humanizer").exists());
        assert!(root.join("skills/with-assets/SKILL.md").is_file());
        assert!(root.join("skills/other/SKILL.md").is_file());

        // Without a root SKILL.md nothing is pruned.
        let plain = tmp.path().join("plain");
        std::fs::create_dir_all(plain.join("a")).unwrap();
        std::fs::create_dir_all(plain.join("b")).unwrap();
        std::fs::write(plain.join("a").join("SKILL.md"), "same").unwrap();
        std::fs::write(plain.join("b").join("SKILL.md"), "same").unwrap();
        assert_eq!(prune_duplicate_root_skill_copies(&plain), 0);
        assert!(plain.join("a").join("SKILL.md").is_file());
    }

    #[test]
    fn missing_skill_messages_guide_users_for_each_source_kind() {
        let repo = missing_skill_message("github", Some("acme/skills"), Some(""));
        assert!(repo.contains("acme/skills"));
        assert!(repo.contains("/tree/<分支>/<子目录>"));
        assert!(repo.contains("本地文件夹 / ZIP"));
        let sub = missing_skill_message("github", Some("acme/skills"), Some("skills/demo"));
        assert!(sub.contains("skills/demo"));
        assert!(sub.contains("/blob/…/SKILL.md"));
        let local = missing_skill_message("folder", None, None);
        assert!(local.contains("包含 SKILL.md 的技能目录或压缩包"));
    }

    #[test]
    fn github_slug_falls_back_to_owner_prefix_on_collision() {
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        std::fs::create_dir_all(packs.join("agent-skills")).unwrap();
        assert_eq!(
            github_slug_fallback(&packs, "agent-skills", "supabase"),
            "supabase-agent-skills"
        );
        assert_eq!(
            github_slug_fallback(&packs, "fresh-collection", "acme"),
            "fresh-collection"
        );
        // Fallback name itself taken → still returns the fallback; placement reports CONFLICT.
        assert_eq!(
            github_slug_fallback(&packs, "agent-skills", "supabase"),
            "supabase-agent-skills"
        );
    }

    #[test]
    fn github_install_rejects_invalid_links_without_downloading() {
        let tmp = tempfile::tempdir().unwrap();
        let ws = workspace(tmp.path());
        let mut conn = conn();
        let err = install_skill_from_source(
            &mut conn,
            &ws,
            &[],
            &InstallInput {
                kind: "github".into(),
                path: "https://example.com/acme/skills".into(),
                slug: None,
                category: None,
            },
        )
        .unwrap_err();
        assert_eq!(err.code, crate::error::codes::INVALID_ARGUMENT);
        let staging = ws.root.join("vault").join("_staging");
        if staging.is_dir() {
            assert_eq!(std::fs::read_dir(staging).unwrap().count(), 0);
        }
    }
}
