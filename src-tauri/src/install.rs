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
use crate::models::{InstallInput, InstallResult};
use crate::paths::{is_under, simplify_path, validate_mount_name, Workspace};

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

pub fn install_skill_from_source(
    conn: &mut Connection,
    workspace: &Workspace,
    agents: &[AgentDef],
    input: &InstallInput,
) -> AppResult<InstallResult> {
    let kind = input.kind.trim().to_lowercase();
    if !matches!(kind.as_str(), "folder" | "zip") {
        return Err(AppError::invalid("来源类型只能是 folder 或 zip"));
    }
    let raw_path = input.path.trim();
    if raw_path.is_empty() {
        return Err(AppError::invalid("请选择要安装的文件夹或 ZIP 文件"));
    }
    let source = PathBuf::from(raw_path);
    if !source.is_absolute() {
        return Err(AppError::invalid("来源路径必须是绝对路径"));
    }
    let source = std::fs::canonicalize(&source)
        .map_err(|_| AppError::not_found(format!("来源不存在：{raw_path}")))?;
    if is_under(&source, &workspace.packs_dir) || is_under(&workspace.packs_dir, &source) {
        return Err(AppError::invalid("不能从技能库内部导入"));
    }

    let staging = unique_staging_dir(workspace, "import")?;
    let content = staging.join("content");
    let cleanup = |staging: &Path| {
        let _ = std::fs::remove_dir_all(staging);
    };
    let prep_result: AppResult<PathBuf> = (|| {
        match kind.as_str() {
            "folder" => {
                if !source.is_dir() {
                    return Err(AppError::invalid("选择的路径不是文件夹"));
                }
                if source == workspace.packs_dir || is_under(&workspace.packs_dir, &source) {
                    return Err(AppError::invalid("不能直接导入整个 vault/_packs 目录"));
                }
                copy_dir_filtered(&source, &content)?;
            }
            "zip" => {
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
            _ => unreachable!(),
        }
        let effective = effective_root(&content);
        let Some(first_md) = find_first_skill_md(&effective) else {
            return Err(AppError::invalid(
                "来源中没有找到 SKILL.md，无法作为技能安装",
            ));
        };
        let raw = std::fs::read_to_string(&first_md).unwrap_or_default();
        let parsed = parse_skill(&raw);
        let fm_name = parsed.frontmatter.name.trim().to_string();
        let fallback_name = source
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "skill".to_string());
        let candidate_raw = input
            .slug
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or({
                if fm_name.is_empty() {
                    None
                } else {
                    Some(fm_name)
                }
            })
            .unwrap_or(fallback_name);
        let slug = sanitize_slug(&candidate_raw);
        validate_mount_name(&slug)?;
        let target = workspace.packs_dir.join(&slug);
        if std::fs::symlink_metadata(&target).is_ok() {
            return Err(
                AppError::conflict(format!("技能目录已存在：{slug}（不会覆盖已有技能）"))
                    .with_detail("可在安装时指定另一个名称"),
            );
        }
        // Ensure the effective root itself is inside the staging directory.
        let canonical_effective = std::fs::canonicalize(&effective)?;
        let canonical_content = std::fs::canonicalize(&content)?;
        if !is_under(&canonical_effective, &canonical_content) {
            return Err(AppError::path_escape("导入内容越出了暂存目录"));
        }
        std::fs::rename(&canonical_effective, &target)?;
        Ok(target)
    })();

    let target = match prep_result {
        Ok(target) => target,
        Err(err) => {
            cleanup(&staging);
            return Err(err);
        }
    };
    cleanup(&staging);

    let slug = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let scan_result: AppResult<()> = (|| {
        let fps = crate::db::get_fingerprints(conn)?;
        let outcome = crate::scanner::scan_packs(&workspace.packs_dir, &fps, false, |_| {})?;
        crate::db::apply_scan(conn, &outcome, false)?;
        let _ = crate::mounts::reconcile_mounts(conn, agents, &workspace.packs_dir);
        Ok(())
    })();
    if let Err(err) = scan_result {
        // Keep the imported directory (never delete user content on scan failure) but report.
        return Err(AppError::io(format!(
            "技能已复制到 {}，但建立索引失败：{}",
            simplify_path(&target),
            err.message
        )));
    }
    if let Some(category) = input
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
            params![category, slug],
        )?;
        crate::db::rebuild_fts_all(conn)?;
    }
    let (name, sub_skills, category): (String, i64, String) = conn
        .query_row(
            "SELECT name, skill_count, category FROM packs WHERE slug = ?1",
            params![slug],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::internal("安装后未在索引中找到该技能"))?;
    Ok(InstallResult {
        slug,
        name,
        sub_skills: sub_skills.max(0) as usize,
        category,
    })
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
}
