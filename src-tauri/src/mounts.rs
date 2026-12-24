use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};

use crate::agents::AgentDef;
use crate::error::{AppError, AppResult};
use crate::models::{BatchFailure, BatchResult, ClearResult, DuplicateSkip, ToggleResult};
use crate::paths::{is_under, norm_key, same_path, simplify_path, validate_mount_name};
use crate::probe;

const REPARSE_POINT_ATTR: u32 = 0x400;

pub fn now_string() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn is_link_like(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & REPARSE_POINT_ATTR != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

fn raw_to_target(raw: &Path, link: &Path) -> PathBuf {
    let text = raw.to_string_lossy().replace('\\', "/");
    let stripped = if let Some(rest) = text.strip_prefix("//?/UNC/") {
        format!("//{rest}")
    } else if let Some(rest) = text.strip_prefix("//?/") {
        rest.to_string()
    } else if let Some(rest) = text.strip_prefix("/??/") {
        rest.to_string()
    } else if let Some(rest) = text.strip_prefix("//??/") {
        rest.to_string()
    } else {
        text
    };
    #[cfg(windows)]
    let path = PathBuf::from(stripped.replace('/', "\\"));
    #[cfg(not(windows))]
    let path = PathBuf::from(stripped);
    if path.is_absolute() {
        path
    } else {
        link.parent().unwrap_or_else(|| Path::new(".")).join(path)
    }
}

pub fn read_link_target(link: &Path) -> Option<PathBuf> {
    std::fs::read_link(link)
        .ok()
        .map(|raw| raw_to_target(&raw, link))
}

fn is_vault_packs_path(path: &Path) -> bool {
    let key = norm_key(path);
    key == "vault/_packs" || key.contains("/vault/_packs/") || key.ends_with("/vault/_packs")
}

/// A link is "ours" if it resolves inside any vault/_packs tree (current workspace or legacy version dirs).
fn is_own_target(target: &Path, packs_root: &Path) -> bool {
    is_under(target, packs_root) || is_vault_packs_path(target)
}

#[cfg(windows)]
fn create_link(link: &Path, target: &Path) -> AppResult<()> {
    match win_junction::create_junction(link, target) {
        Ok(()) => Ok(()),
        Err(primary) => {
            let _ = std::fs::remove_dir(link);
            use std::os::windows::process::CommandExt;
            use std::process::Command;
            let output = Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .creation_flags(0x0800_0000)
                .output()
                .map_err(|e| {
                    AppError::io(format!(
                        "创建目录联接失败：{}（原生错误：{primary}；回退失败：{e}）",
                        simplify_path(link)
                    ))
                })?;
            if output.status.success() && is_link_like(link) {
                Ok(())
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let _ = std::fs::remove_dir(link);
                Err(AppError::io(format!(
                    "创建目录联接失败：{}（原生错误：{primary}；mklink：{stderr}）",
                    simplify_path(link)
                )))
            }
        }
    }
}

#[cfg(unix)]
fn create_link(link: &Path, target: &Path) -> AppResult<()> {
    std::os::unix::fs::symlink(target, link)
        .map_err(|e| AppError::io(format!("创建符号链接失败：{}（{e}）", simplify_path(link))))
}

#[cfg(windows)]
fn remove_link_only(link: &Path) -> AppResult<()> {
    std::fs::remove_dir(link)
        .map_err(|e| AppError::io(format!("删除目录联接失败：{}（{e}）", simplify_path(link))))
}

#[cfg(unix)]
fn remove_link_only(link: &Path) -> AppResult<()> {
    std::fs::remove_file(link)
        .map_err(|e| AppError::io(format!("删除符号链接失败：{}（{e}）", simplify_path(link))))
}

fn path_exists_no_follow(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Ensures `link` is a link to `target`. Idempotent; refuses to overwrite real files,
/// real directories, or links pointing outside vault/_packs.
pub fn ensure_link(link: &Path, target: &Path, packs_root: &Path) -> AppResult<bool> {
    let target_canon = std::fs::canonicalize(target)
        .map_err(|_| AppError::not_found(format!("技能目录不存在：{}", simplify_path(target))))?;
    if !target_canon.is_dir() {
        return Err(AppError::not_found(format!(
            "技能路径不是目录：{}",
            simplify_path(&target_canon)
        )));
    }
    if !is_under(&target_canon, packs_root) {
        return Err(AppError::path_escape(format!(
            "技能目录越过了 vault/_packs：{}",
            simplify_path(&target_canon)
        )));
    }
    if let Some(parent) = link.parent() {
        std::fs::create_dir_all(parent)?;
    }

    if path_exists_no_follow(link) {
        if is_link_like(link) {
            if let Some(current) = read_link_target(link) {
                if crate::paths::same_path(&current, &target_canon) {
                    return Ok(false);
                }
                if is_own_target(&current, packs_root) {
                    remove_link_only(link)?;
                } else {
                    return Err(AppError::conflict(format!(
                        "目标位置已有外部链接，未覆盖：{}",
                        simplify_path(link)
                    ))
                    .with_detail(format!("现有指向：{}", simplify_path(&current))));
                }
            } else {
                return Err(AppError::conflict(format!(
                    "目标位置已有无法识别的链接，未覆盖：{}",
                    simplify_path(link)
                )));
            }
        } else {
            return Err(AppError::conflict(format!(
                "目标位置已有真实文件或目录，未覆盖：{}",
                simplify_path(link)
            )));
        }
    }

    create_link(link, &target_canon)?;
    let created = std::fs::canonicalize(link)
        .map(|p| crate::paths::same_path(&p, &target_canon))
        .unwrap_or(false);
    if !created {
        let _ = remove_link_only(link);
        return Err(AppError::io(format!(
            "链接创建后校验失败：{}",
            simplify_path(link)
        )));
    }
    Ok(true)
}

fn preflight_removable(link: &Path, packs_root: &Path) -> AppResult<bool> {
    if !path_exists_no_follow(link) {
        return Ok(false);
    }
    if !is_link_like(link) {
        return Err(AppError::conflict(format!(
            "目标位置是真实文件或目录，拒绝删除：{}",
            simplify_path(link)
        )));
    }
    match read_link_target(link) {
        Some(current) if is_own_target(&current, packs_root) => Ok(true),
        Some(current) => Err(AppError::conflict(format!(
            "目标位置是外部链接，拒绝删除：{}",
            simplify_path(link)
        ))
        .with_detail(format!("现有指向：{}", simplify_path(&current)))),
        None => Err(AppError::conflict(format!(
            "无法识别链接指向，拒绝删除：{}",
            simplify_path(link)
        ))),
    }
}

/// Removes a link only if it is ours; missing link counts as success (idempotent).
/// Returns true when a link was removed.
pub fn remove_own_link(link: &Path, packs_root: &Path) -> AppResult<bool> {
    if !preflight_removable(link, packs_root)? {
        return Ok(false);
    }
    remove_link_only(link)?;
    Ok(true)
}

fn find_agent<'a>(agents: &'a [AgentDef], agent_id: &str) -> AppResult<&'a AgentDef> {
    agents
        .iter()
        .find(|a| a.id == agent_id)
        .ok_or_else(|| AppError::invalid(format!("未知的智能体目标：{agent_id}")))
}

fn pack_exists(conn: &Connection, slug: &str) -> AppResult<bool> {
    let found: Option<String> = conn
        .query_row(
            "SELECT slug FROM packs WHERE slug = ?1",
            params![slug],
            |row| row.get(0),
        )
        .optional()?;
    Ok(found.is_some())
}

fn hard_dependencies(conn: &Connection, slug: &str) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT d.requires_slug FROM pack_deps d
         JOIN packs p ON p.slug = d.requires_slug
         WHERE d.pack_slug = ?1 AND d.kind = 'hard' ORDER BY d.requires_slug",
    )?;
    let rows = stmt
        .query_map(params![slug], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn closure_order(conn: &Connection, slug: &str) -> AppResult<Vec<String>> {
    fn visit(
        conn: &Connection,
        slug: &str,
        visited: &mut HashSet<String>,
        order: &mut Vec<String>,
    ) -> AppResult<()> {
        if !visited.insert(slug.to_string()) {
            return Ok(());
        }
        for dep in hard_dependencies(conn, slug)? {
            visit(conn, &dep, visited, order)?;
        }
        order.push(slug.to_string());
        Ok(())
    }
    let mut order = Vec::new();
    let mut visited = HashSet::new();
    visit(conn, slug, &mut visited, &mut order)?;
    Ok(order)
}

fn is_mounted(conn: &Connection, slug: &str, agent_id: &str) -> AppResult<bool> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM mounts WHERE pack_slug = ?1 AND agent_id = ?2",
            params![slug, agent_id],
            |row| row.get(0),
        )
        .optional()?;
    Ok(found.is_some())
}

fn validate_pack_slug(slug: &str) -> AppResult<()> {
    validate_mount_name(slug).map_err(|_| {
        AppError::new(
            crate::error::codes::INVALID_MOUNT_NAME,
            format!("技能目录名不能直接作为挂载名：{slug:?}"),
        )
    })
}

fn pack_root_dir(packs_root: &Path, slug: &str) -> AppResult<PathBuf> {
    let dir = std::fs::canonicalize(packs_root.join(slug))
        .map_err(|_| AppError::not_found(format!("技能目录不存在：{slug}")))?;
    if !dir.is_dir() || !is_under(&dir, packs_root) {
        return Err(AppError::path_escape(format!(
            "技能目录越过了 vault/_packs：{slug}"
        )));
    }
    Ok(dir)
}

// ---------------------------------------------------------------------------
// Skill units (V1.3.4 §19): one link per skill directory agents can discover
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct SkillUnit {
    /// `.` for a bundle root that directly contains SKILL.md, else the forward-slash relative path.
    rel_dir: String,
    default_name: String,
    target: PathBuf,
}

const UNIT_SKIP_DIRS: &[&str] = &[".git", "node_modules", "__macosx", ".github", ".ds_store"];
const UNIT_MAX_DEPTH: usize = 8;
const UNIT_MAX_VISITED: usize = 2000;

fn direct_skill_md(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut names: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    names.sort();
    names.into_iter().find(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().eq_ignore_ascii_case("skill.md"))
            .unwrap_or(false)
            && std::fs::symlink_metadata(path)
                .map(|meta| meta.file_type().is_file())
                .unwrap_or(false)
    })
}

fn collect_nested_units(
    dir: &Path,
    pack_dir: &Path,
    depth: usize,
    visited: &mut usize,
    out: &mut Vec<SkillUnit>,
) {
    if depth == 0 || *visited >= UNIT_MAX_VISITED {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() || file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if UNIT_SKIP_DIRS.contains(&name.to_ascii_lowercase().as_str()) {
            continue;
        }
        children.push((name, entry.path()));
    }
    children.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, path) in children {
        if *visited >= UNIT_MAX_VISITED {
            break;
        }
        *visited += 1;
        if direct_skill_md(&path).is_some() {
            let rel_dir = path
                .strip_prefix(pack_dir)
                .map(|rel| {
                    rel.components()
                        .map(|component| component.as_os_str().to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("/")
                })
                .unwrap_or_default();
            if !rel_dir.is_empty() {
                out.push(SkillUnit {
                    rel_dir,
                    default_name: name,
                    target: std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone()),
                });
            }
        }
        collect_nested_units(&path, pack_dir, depth - 1, visited, out);
    }
}

/// Lists the directories inside a pack that an agent can discover as skills: the pack root
/// when it directly contains SKILL.md, plus every nested directory that directly contains one.
fn collect_skill_units(packs_root: &Path, slug: &str) -> AppResult<Vec<SkillUnit>> {
    let pack_dir = pack_root_dir(packs_root, slug)?;
    let mut units = Vec::new();
    if direct_skill_md(&pack_dir).is_some() {
        units.push(SkillUnit {
            rel_dir: ".".to_string(),
            default_name: slug.to_string(),
            target: pack_dir.clone(),
        });
    }
    let mut nested = Vec::new();
    let mut visited = 0usize;
    collect_nested_units(
        &pack_dir,
        &pack_dir,
        UNIT_MAX_DEPTH,
        &mut visited,
        &mut nested,
    );
    nested.sort_by(|a, b| a.rel_dir.cmp(&b.rel_dir));
    units.extend(nested);
    Ok(units)
}

/// Computes the slash-command name (without the leading `/`) for every skill unit of a pack
/// (V1.3.5 §20.3). Mounted units use the actual link name found in an agent target directory
/// (including collision prefixes); unmounted units get the name the mount rules would pick.
pub fn reference_names_for_pack(
    agents: &[AgentDef],
    packs_root: &Path,
    slug: &str,
) -> HashMap<String, String> {
    let mut names = HashMap::new();
    let Ok(units) = collect_skill_units(packs_root, slug) else {
        return names;
    };
    let agent_roots: Vec<PathBuf> = agents
        .iter()
        .map(|agent| agent.path_buf())
        .filter(|path| path.is_dir())
        .filter_map(|path| std::fs::canonicalize(&path).ok())
        .collect();
    for unit in &units {
        let mut linked: Option<String> = None;
        for root in &agent_roots {
            if let Some(link) = find_link_to_target(root, &unit.target, packs_root) {
                if let Some(name) = link.file_name() {
                    linked = Some(name.to_string_lossy().to_string());
                    break;
                }
            }
        }
        let reference = linked.unwrap_or_else(|| {
            if unit.rel_dir == "." {
                slug.to_string()
            } else if let Some(root) = agent_roots.first() {
                pick_unit_link_name(root, packs_root, slug, unit)
                    .unwrap_or_else(|| crate::scanner::sanitize_mount_candidate(&unit.default_name))
            } else {
                crate::scanner::sanitize_mount_candidate(&unit.default_name)
            }
        });
        names.insert(unit.rel_dir.clone(), reference);
    }
    names
}

/// Finds an own link in `agent_root` that already points at `target` (any link name).
fn find_link_to_target(agent_root: &Path, target: &Path, packs_root: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(agent_root).ok()?;
    let mut matches: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let link = entry.path();
        if !is_link_like(&link) {
            continue;
        }
        let Some(link_target) = read_link_target(&link) else {
            continue;
        };
        if !is_own_target(&link_target, packs_root) {
            continue;
        }
        let canonical = std::fs::canonicalize(&link_target).unwrap_or(link_target);
        if same_path(&canonical, target) {
            matches.push((entry.file_name().to_string_lossy().to_string(), link));
        }
    }
    matches.sort_by(|a, b| a.0.cmp(&b.0));
    matches.into_iter().next().map(|(_, link)| link)
}

fn candidate_unit_names(slug: &str, unit: &SkillUnit) -> Vec<String> {
    if unit.rel_dir == "." {
        return vec![slug.to_string()];
    }
    let base = crate::scanner::sanitize_mount_candidate(&unit.default_name);
    let mut names: Vec<String> = Vec::new();
    let mut push = |raw: String| {
        let trimmed: String = raw.chars().take(120).collect();
        let name = trimmed.trim_end_matches(['.', ' ', '-']).to_string();
        if !name.is_empty() && validate_mount_name(&name).is_ok() && !names.contains(&name) {
            names.push(name);
        }
    };
    push(base.clone());
    push(format!("{slug}--{base}"));
    if let Some((parent, _)) = unit.rel_dir.rsplit_once('/') {
        if let Some(parent_name) = parent.rsplit('/').next() {
            if !parent_name.is_empty() && parent_name != "." && parent_name != "skills" {
                push(format!("{slug}--{parent_name}--{base}"));
            }
        }
    }
    for index in 2..=20 {
        push(format!("{slug}--{base}-{index}"));
    }
    names
}

/// Picks the link name for a nested sub-skill unit: the plain directory name when free, else a
/// `<slug>--…` qualified name. Root units always use the pack slug (conflicts surface as CONFLICT).
fn pick_unit_link_name(
    agent_root: &Path,
    packs_root: &Path,
    slug: &str,
    unit: &SkillUnit,
) -> Option<String> {
    for name in candidate_unit_names(slug, unit) {
        let link = agent_root.join(&name);
        if !path_exists_no_follow(&link) {
            return Some(name);
        }
        if is_link_like(&link) {
            if let Some(existing) = read_link_target(&link) {
                if is_own_target(&existing, packs_root) {
                    let canonical = std::fs::canonicalize(&existing).unwrap_or(existing);
                    if same_path(&canonical, &unit.target) {
                        return Some(name);
                    }
                }
            }
        }
    }
    None
}

fn unit_duplicate(
    packs_root: &Path,
    slug: &str,
    unit: &SkillUnit,
    probe_result: &crate::models::AgentProbe,
) -> Option<DuplicateSkip> {
    if unit.rel_dir == "." {
        probe::find_duplicate_for_pack(packs_root, slug, probe_result)
    } else {
        probe::find_duplicate_for_subskill(packs_root, slug, &unit.rel_dir, probe_result)
    }
}

fn rollback_created_links(
    conn: &Connection,
    packs_root: &Path,
    created_links: &[PathBuf],
    newly_added: &[String],
    agent_id: &str,
) {
    for prev in created_links.iter().rev() {
        let _ = remove_own_link(prev, packs_root);
    }
    for added in newly_added {
        let _ = conn.execute(
            "DELETE FROM mounts WHERE pack_slug = ?1 AND agent_id = ?2",
            params![added, agent_id],
        );
    }
}

fn enable_pack(
    conn: &mut Connection,
    agents: &[AgentDef],
    packs_root: &Path,
    slug: &str,
    agent_id: &str,
) -> AppResult<ToggleResult> {
    let agent = find_agent(agents, agent_id)?;
    if !pack_exists(conn, slug)? {
        return Err(AppError::not_found(format!("未找到技能：{slug}")));
    }
    validate_pack_slug(slug)?;
    let agent_path = agent.path_buf();
    if !agent_path.is_absolute() {
        return Err(AppError::invalid(format!(
            "智能体目录必须是绝对路径：{}",
            agent.path
        )));
    }
    let probe_result = probe::probe_agent(conn, agent, Some(packs_root));

    // Pre-check the requested pack: when none of its skill units can be mounted (every unit is
    // already linked or blocked by a builtin/existing duplicate), report the duplicates and do
    // not mount dependencies either.
    {
        let requested_units = collect_skill_units(packs_root, slug)?;
        let mut all_blocked = !requested_units.is_empty();
        let mut pre_skipped: Vec<DuplicateSkip> = Vec::new();
        for unit in &requested_units {
            let already_linked = if agent_path.is_dir() {
                let root = std::fs::canonicalize(&agent_path)?;
                find_link_to_target(&root, &unit.target, packs_root).is_some()
            } else {
                false
            };
            if already_linked {
                all_blocked = false;
                continue;
            }
            match unit_duplicate(packs_root, slug, unit, &probe_result) {
                Some(dup) => pre_skipped.push(dup),
                None => all_blocked = false,
            }
        }
        if all_blocked && !pre_skipped.is_empty() {
            return Ok(ToggleResult {
                pack_slug: slug.to_string(),
                agent_id: agent_id.to_string(),
                enabled: false,
                added_packs: Vec::new(),
                warnings: Vec::new(),
                skipped: pre_skipped,
                mounted_links: Vec::new(),
            });
        }
    }

    let order = closure_order(conn, slug)?;
    std::fs::create_dir_all(&agent_path)?;
    let agent_root = std::fs::canonicalize(&agent_path)?;

    let mut created_links: Vec<PathBuf> = Vec::new();
    let mut newly_added: Vec<String> = Vec::new();
    let mut skipped: Vec<DuplicateSkip> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut linked_packs: Vec<String> = Vec::new();
    let mut mounted_links: Vec<String> = Vec::new();

    for current in &order {
        validate_pack_slug(current)?;
        let units = collect_skill_units(packs_root, current)
            .map_err(|e| e.with_detail(format!("启用 {slug} 的依赖 {current} 时失败")))?;
        let mut linked_this_pack = false;
        for unit in &units {
            // Already linked to this exact unit (any name, including a qualified one): reuse it.
            if let Some(existing_link) = find_link_to_target(&agent_root, &unit.target, packs_root)
            {
                linked_this_pack = true;
                if current == slug {
                    if let Some(name) = existing_link.file_name() {
                        mounted_links.push(name.to_string_lossy().to_string());
                    }
                }
                continue;
            }
            if let Some(dup) = unit_duplicate(packs_root, current, unit, &probe_result) {
                skipped.push(dup);
                continue;
            }
            let name = if unit.rel_dir == "." {
                // Root skills keep the fixed `<slug>` link; conflicts surface as CONFLICT below.
                current.clone()
            } else {
                match pick_unit_link_name(&agent_root, packs_root, current, unit) {
                    Some(name) => name,
                    None => {
                        warnings.push(format!(
                            "技能 {current} 的子技能 {} 在目标目录中没有可用名称，已跳过",
                            unit.default_name
                        ));
                        continue;
                    }
                }
            };
            let link = agent_root.join(&name);
            let parent_ok = link
                .parent()
                .map(|p| same_path(p, &agent_root))
                .unwrap_or(false);
            if !parent_ok {
                rollback_created_links(conn, packs_root, &created_links, &newly_added, agent_id);
                return Err(AppError::path_escape("挂载路径越过了智能体目录"));
            }
            match ensure_link(&link, &unit.target, packs_root) {
                Ok(created) => {
                    if created {
                        created_links.push(link);
                    }
                    linked_this_pack = true;
                    if current == slug {
                        mounted_links.push(name);
                    }
                }
                Err(err) => {
                    rollback_created_links(
                        conn,
                        packs_root,
                        &created_links,
                        &newly_added,
                        agent_id,
                    );
                    return Err(err.with_detail(format!(
                        "技能 {current}，目标 {}（已回滚本次新启用的链接）",
                        simplify_path(&agent_root.join(&name))
                    )));
                }
            }
        }
        if linked_this_pack {
            linked_packs.push(current.clone());
            let already = is_mounted(conn, current, agent_id)?;
            if !already {
                conn.execute(
                    "INSERT OR IGNORE INTO mounts(pack_slug, agent_id, mounted_at) VALUES (?1, ?2, ?3)",
                    params![current, agent_id, now_string()],
                )?;
                newly_added.push(current.clone());
            }
        }
    }

    if !linked_packs.iter().any(|pack| pack == slug) {
        rollback_created_links(conn, packs_root, &created_links, &newly_added, agent_id);
        return Ok(ToggleResult {
            pack_slug: slug.to_string(),
            agent_id: agent_id.to_string(),
            enabled: false,
            added_packs: Vec::new(),
            warnings,
            skipped,
            mounted_links: Vec::new(),
        });
    }

    for added in &newly_added {
        if added != slug {
            warnings.push(format!("同时启用了依赖技能：{added}"));
        }
    }

    Ok(ToggleResult {
        pack_slug: slug.to_string(),
        agent_id: agent_id.to_string(),
        enabled: true,
        added_packs: newly_added,
        warnings,
        skipped,
        mounted_links,
    })
}

fn pack_slug_from_target(target: &Path, packs_root: &Path) -> Option<String> {
    if let Ok(canonical) = std::fs::canonicalize(target) {
        if let Ok(rel) = canonical.strip_prefix(packs_root) {
            if let Some(first) = rel.components().next() {
                return Some(first.as_os_str().to_string_lossy().to_string());
            }
        }
    }
    // Fallback for stale links: find the component right after `_packs`.
    let parts: Vec<String> = target
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    for (index, part) in parts.iter().enumerate() {
        if part.eq_ignore_ascii_case("_packs") {
            if let Some(next) = parts.get(index + 1) {
                return Some(next.clone());
            }
        }
    }
    None
}

fn disable_pack(
    conn: &mut Connection,
    agents: &[AgentDef],
    packs_root: &Path,
    slug: &str,
    agent_id: &str,
) -> AppResult<ToggleResult> {
    let agent = find_agent(agents, agent_id)?;
    if !pack_exists(conn, slug)? {
        return Err(AppError::not_found(format!("未找到技能：{slug}")));
    }
    validate_pack_slug(slug)?;
    let agent_path = agent.path_buf();
    let mut candidates: Vec<(PathBuf, PathBuf)> = Vec::new(); // (link, target)
    if agent_path.is_dir() {
        let agent_root = std::fs::canonicalize(&agent_path)?;
        if let Ok(entries) = std::fs::read_dir(&agent_root) {
            for entry in entries.flatten() {
                let link = entry.path();
                if !is_link_like(&link) {
                    continue;
                }
                let Some(target) = read_link_target(&link) else {
                    continue;
                };
                if !is_own_target(&target, packs_root) {
                    continue;
                }
                if pack_slug_from_target(&target, packs_root).as_deref() == Some(slug) {
                    candidates.push((link, target));
                }
            }
        }
    }
    candidates.sort_by(|a, b| a.0.cmp(&b.0));
    // Preflight everything before mutating anything.
    for (link, _) in &candidates {
        preflight_removable(link, packs_root)
            .map_err(|e| e.with_detail(format!("技能 {slug}，目标 {}", simplify_path(link))))?;
    }
    let mut removed: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (link, target) in &candidates {
        match remove_own_link(link, packs_root) {
            Ok(true) => removed.push((link.clone(), target.clone())),
            Ok(false) => {}
            Err(err) => {
                for (prev_link, prev_target) in removed.iter().rev() {
                    let _ = ensure_link(prev_link, prev_target, packs_root);
                }
                return Err(err);
            }
        }
    }
    conn.execute(
        "DELETE FROM mounts WHERE pack_slug = ?1 AND agent_id = ?2",
        params![slug, agent_id],
    )?;
    Ok(ToggleResult {
        pack_slug: slug.to_string(),
        agent_id: agent_id.to_string(),
        enabled: false,
        added_packs: Vec::new(),
        warnings: Vec::new(),
        skipped: Vec::new(),
        mounted_links: Vec::new(),
    })
}

pub fn set_pack_enabled(
    conn: &mut Connection,
    agents: &[AgentDef],
    packs_root: &Path,
    slug: &str,
    agent_id: &str,
    enabled: bool,
) -> AppResult<ToggleResult> {
    if enabled {
        enable_pack(conn, agents, packs_root, slug, agent_id)
    } else {
        disable_pack(conn, agents, packs_root, slug, agent_id)
    }
}

/// Applies a single skill toggle to every selected agent; errors are reported per agent.
pub fn toggle_for_agents(
    conn: &mut Connection,
    agents: &[AgentDef],
    packs_root: &Path,
    slug: &str,
    agent_ids: &[String],
    enabled: bool,
) -> BatchResult {
    let mut result = BatchResult {
        succeeded: Vec::new(),
        failed: Vec::new(),
    };
    let targets: Vec<String> = if agent_ids.is_empty() {
        agents
            .first()
            .map(|a| vec![a.id.clone()])
            .unwrap_or_default()
    } else {
        agent_ids.to_vec()
    };
    for agent_id in targets {
        match set_pack_enabled(conn, agents, packs_root, slug, &agent_id, enabled) {
            Ok(toggle) => result.succeeded.push(toggle),
            Err(error) => result.failed.push(BatchFailure {
                pack_slug: slug.to_string(),
                agent_id,
                error,
            }),
        }
    }
    result
}

pub fn batch_set_enabled(
    conn: &mut Connection,
    agents: &[AgentDef],
    packs_root: &Path,
    packs: &[String],
    agent_ids: &[String],
    enabled: bool,
) -> BatchResult {
    let mut result = BatchResult {
        succeeded: Vec::new(),
        failed: Vec::new(),
    };
    let targets: Vec<String> = if agent_ids.is_empty() {
        agents
            .first()
            .map(|a| vec![a.id.clone()])
            .unwrap_or_default()
    } else {
        agent_ids.to_vec()
    };
    for slug in packs {
        for agent_id in &targets {
            match set_pack_enabled(conn, agents, packs_root, slug, agent_id, enabled) {
                Ok(toggle) => result.succeeded.push(toggle),
                Err(error) => result.failed.push(BatchFailure {
                    pack_slug: slug.clone(),
                    agent_id: agent_id.clone(),
                    error,
                }),
            }
        }
    }
    result
}

pub fn clear_agent(
    conn: &mut Connection,
    agents: &[AgentDef],
    packs_root: &Path,
    agent_id: &str,
) -> AppResult<ClearResult> {
    find_agent(agents, agent_id)?;
    let slugs: Vec<String> = {
        let mut stmt =
            conn.prepare("SELECT pack_slug FROM mounts WHERE agent_id = ?1 ORDER BY pack_slug")?;
        let rows = stmt
            .query_map(params![agent_id], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };
    let mut result = ClearResult {
        agent_id: agent_id.to_string(),
        disabled: Vec::new(),
        failed: Vec::new(),
    };
    for slug in slugs {
        match disable_pack(conn, agents, packs_root, &slug, agent_id) {
            Ok(_) => result.disabled.push(slug),
            Err(error) => result.failed.push(BatchFailure {
                pack_slug: slug,
                agent_id: agent_id.to_string(),
                error,
            }),
        }
    }
    Ok(result)
}

/// Reconciles mounts from disk into the `mounts` table (V1.3.4 §19.2). Own links that point at
/// a current skill unit are kept; legacy top-level links of packs without a root SKILL.md are
/// migrated to per-sub-skill links; stale and duplicate own links are removed; missing unit
/// links of mounted packs are restored.
pub fn reconcile_mounts(
    conn: &mut Connection,
    agents: &[AgentDef],
    packs_root: &Path,
) -> AppResult<Vec<String>> {
    let known_packs: HashSet<String> = {
        let mut stmt = conn.prepare("SELECT slug FROM packs")?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter().collect()
    };

    let mut warnings = Vec::new();
    let mut unit_cache: HashMap<String, Vec<SkillUnit>> = HashMap::new();
    let mut mounted_rows: Vec<(String, String)> = Vec::new();

    for agent in agents {
        let dir = agent.path_buf();
        if !dir.is_dir() {
            continue;
        }
        let Ok(agent_root) = std::fs::canonicalize(&dir) else {
            continue;
        };
        let Ok(entries) = std::fs::read_dir(&agent_root) else {
            continue;
        };

        let mut own_links: Vec<(String, PathBuf, PathBuf)> = Vec::new();
        for entry in entries.flatten() {
            let link = entry.path();
            if !is_link_like(&link) {
                continue;
            }
            let Some(target) = read_link_target(&link) else {
                continue;
            };
            if !is_own_target(&target, packs_root) {
                continue;
            }
            let canonical = std::fs::canonicalize(&target).unwrap_or(target);
            let name = entry.file_name().to_string_lossy().to_string();
            own_links.push((name, link, canonical));
        }
        own_links.sort_by(|a, b| a.0.cmp(&b.0));

        let mut per_pack: HashMap<String, Vec<(String, PathBuf, PathBuf)>> = HashMap::new();
        let mut legacy_bundle: HashMap<String, Vec<PathBuf>> = HashMap::new();
        let mut stale: Vec<PathBuf> = Vec::new();

        for (name, link, target) in own_links {
            let Some(pack_slug) = pack_slug_from_target(&target, packs_root) else {
                continue;
            };
            if !known_packs.contains(&pack_slug) {
                continue;
            }
            let units = unit_cache
                .entry(pack_slug.clone())
                .or_insert_with(|| collect_skill_units(packs_root, &pack_slug).unwrap_or_default());
            if units.iter().any(|unit| same_path(&unit.target, &target)) {
                per_pack
                    .entry(pack_slug)
                    .or_default()
                    .push((name, link, target));
                continue;
            }
            let pack_dir_canon = std::fs::canonicalize(packs_root.join(&pack_slug))
                .unwrap_or_else(|_| packs_root.join(&pack_slug));
            let has_root_unit = units.iter().any(|unit| unit.rel_dir == ".");
            if !has_root_unit && same_path(&target, &pack_dir_canon) {
                legacy_bundle.entry(pack_slug).or_default().push(link);
            } else {
                stale.push(link);
            }
        }

        for link in &stale {
            match remove_own_link(link, packs_root) {
                Ok(true) => warnings.push(format!(
                    "{}：已移除失效的技能联接 {}",
                    agent.label,
                    simplify_path(link)
                )),
                Ok(false) => {}
                Err(err) => warnings.push(format!(
                    "{}：清理失效联接失败 {}（{}）",
                    agent.label,
                    simplify_path(link),
                    err.message
                )),
            }
        }

        let mut slugs: Vec<String> = per_pack.keys().cloned().collect();
        for slug in legacy_bundle.keys() {
            if !per_pack.contains_key(slug) {
                slugs.push(slug.clone());
            }
        }
        slugs.sort();

        for slug in slugs {
            let units = unit_cache.get(&slug).cloned().unwrap_or_default();
            let mut migrated_legacy = false;
            if let Some(old_links) = legacy_bundle.get(&slug) {
                for link in old_links {
                    match remove_own_link(link, packs_root) {
                        Ok(true) => {
                            migrated_legacy = true;
                            warnings.push(format!(
                                "{}：已将旧整包联接 {} 迁移为子技能联接",
                                agent.label,
                                simplify_path(link)
                            ));
                        }
                        Ok(false) => {}
                        Err(err) => warnings.push(format!(
                            "{}：移除旧整包联接失败 {}（{}）",
                            agent.label,
                            simplify_path(link),
                            err.message
                        )),
                    }
                }
            }

            // Keep one link per unit: prefer the default candidate names, then name order.
            let mut ranked: Vec<(usize, String, &PathBuf, String)> = Vec::new();
            if let Some(links) = per_pack.get(&slug) {
                for (name, link, target) in links {
                    let target_key = norm_key(target);
                    let rank = units
                        .iter()
                        .find(|unit| norm_key(&unit.target) == target_key)
                        .map(|unit| {
                            let candidates = candidate_unit_names(&slug, unit);
                            candidates
                                .iter()
                                .position(|candidate| candidate == name)
                                .unwrap_or(candidates.len())
                        })
                        .unwrap_or(usize::MAX);
                    ranked.push((rank, name.clone(), link, target_key));
                }
            }
            ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            let mut kept_targets: HashSet<String> = HashSet::new();
            for (_, _, link, target_key) in ranked {
                if kept_targets.insert(target_key) {
                    continue;
                }
                match remove_own_link(link, packs_root) {
                    Ok(true) => warnings.push(format!(
                        "{}：已清理重复的技能联接 {}",
                        agent.label,
                        simplify_path(link)
                    )),
                    Ok(false) => {}
                    Err(err) => warnings.push(format!(
                        "{}：清理重复联接失败 {}（{}）",
                        agent.label,
                        simplify_path(link),
                        err.message
                    )),
                }
            }

            let mut has_link = !kept_targets.is_empty();
            for unit in &units {
                if kept_targets.contains(&norm_key(&unit.target)) {
                    continue;
                }
                if find_link_to_target(&agent_root, &unit.target, packs_root).is_some() {
                    has_link = true;
                    continue;
                }
                let name = if unit.rel_dir == "." {
                    slug.clone()
                } else {
                    match pick_unit_link_name(&agent_root, packs_root, &slug, unit) {
                        Some(name) => name,
                        None => {
                            warnings.push(format!(
                                "{}：技能 {slug} 的子技能 {} 找不到可用挂载名，已跳过",
                                agent.label, unit.default_name
                            ));
                            continue;
                        }
                    }
                };
                match ensure_link(&agent_root.join(&name), &unit.target, packs_root) {
                    Ok(_) => has_link = true,
                    Err(err) => warnings.push(format!(
                        "{}：恢复技能 {slug} 的子技能 {} 挂载失败（{}）",
                        agent.label, unit.default_name, err.message
                    )),
                }
            }
            if migrated_legacy && !has_link {
                warnings.push(format!(
                    "{}：技能 {slug} 的旧整包联接无法迁移（没有可挂载的子技能）",
                    agent.label
                ));
            }
            if has_link {
                mounted_rows.push((slug, agent.id.clone()));
            }
        }
    }

    {
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM mounts", [])?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR IGNORE INTO mounts(pack_slug, agent_id, mounted_at) VALUES (?1, ?2, ?3)",
            )?;
            let now = now_string();
            for (pack, agent) in &mounted_rows {
                stmt.execute(params![pack, agent, now])?;
            }
        }
        tx.commit()?;
    }

    Ok(warnings)
}

#[cfg(windows)]
mod win_junction {
    use std::ffi::OsStr;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows_sys::Win32::Foundation::{
        CloseHandle, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
        FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;

    fn wide_null(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn create_junction(link: &Path, target: &Path) -> io::Result<()> {
        std::fs::create_dir(link)?;
        if let Err(err) = set_mount_point(link, target) {
            let _ = std::fs::remove_dir(link);
            return Err(err);
        }
        Ok(())
    }

    fn set_mount_point(link: &Path, target: &Path) -> io::Result<()> {
        let target_abs = std::fs::canonicalize(target)?;
        let target_text = crate::paths::simplify_path(&target_abs).replace('/', "\\");
        let target_text = target_text.trim_end_matches('\\').to_string();
        let substitute = format!("\\??\\{target_text}");
        let sub_w: Vec<u16> = substitute.encode_utf16().collect();
        let print_w: Vec<u16> = target_text.encode_utf16().collect();
        let sub_bytes = sub_w.len() * 2;
        let print_bytes = print_w.len() * 2;
        let path_buffer_bytes = sub_bytes + print_bytes;
        let reparse_data_length = 8 + path_buffer_bytes;
        if sub_bytes > u16::MAX as usize
            || print_bytes > u16::MAX as usize
            || reparse_data_length > u16::MAX as usize
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "path too long for junction reparse buffer",
            ));
        }

        let mut buffer: Vec<u8> = Vec::with_capacity(8 + reparse_data_length);
        buffer.extend_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
        buffer.extend_from_slice(&(reparse_data_length as u16).to_le_bytes());
        buffer.extend_from_slice(&0u16.to_le_bytes());
        buffer.extend_from_slice(&0u16.to_le_bytes());
        buffer.extend_from_slice(&(sub_bytes as u16).to_le_bytes());
        buffer.extend_from_slice(&(sub_bytes as u16).to_le_bytes());
        buffer.extend_from_slice(&(print_bytes as u16).to_le_bytes());
        for unit in &sub_w {
            buffer.extend_from_slice(&unit.to_le_bytes());
        }
        for unit in &print_w {
            buffer.extend_from_slice(&unit.to_le_bytes());
        }

        let link_w = wide_null(link.as_os_str());
        let handle = unsafe {
            CreateFileW(
                link_w.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let mut returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                FSCTL_SET_REPARSE_POINT,
                buffer.as_ptr() as *const _,
                buffer.len() as u32,
                std::ptr::null_mut(),
                0,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        let result = if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        };
        unsafe {
            CloseHandle(handle);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::codes;
    use crate::scanner::scan_packs;
    use std::sync::Mutex;

    static FS_LOCK: Mutex<()> = Mutex::new(());

    fn setup_db(packs: &Path) -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::init_schema(&conn).unwrap();
        let outcome = scan_packs(packs, &HashMap::new(), true, |_| {}).unwrap();
        crate::db::apply_scan(&mut conn, &outcome, true).unwrap();
        conn
    }

    fn write_skill(packs: &Path, slug: &str, rel: &str, name: &str, body: &str) {
        let dir = if rel == "." {
            packs.join(slug)
        } else {
            packs.join(slug).join(rel)
        };
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: x\n---\n\n{body}\n"),
        )
        .unwrap();
    }

    fn test_agents(tmp: &Path, count: usize) -> Vec<AgentDef> {
        (0..count)
            .map(|i| {
                let skills_dir = tmp.join(format!("agents-{i}")).join("skills");
                std::fs::create_dir_all(&skills_dir).unwrap();
                AgentDef {
                    id: format!("agent{i}"),
                    label: format!("Agent {i}"),
                    path: skills_dir.to_string_lossy().to_string(),
                }
            })
            .collect()
    }

    #[test]
    fn enable_mounts_root_skill_as_single_top_link_with_dependency_and_is_idempotent() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "alpha", ".", "alpha", "# alpha");
        write_skill(&packs, "beta", ".", "beta", "# beta");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        conn.execute(
            "INSERT OR IGNORE INTO pack_deps(pack_slug, requires_slug, kind, reason) VALUES ('alpha','beta','hard','needs helper')",
            [],
        )
        .unwrap();
        let agents = test_agents(tmp.path(), 1);
        let agent_root = PathBuf::from(&agents[0].path);

        let first =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", true).unwrap();
        assert!(first.enabled);
        assert_eq!(
            first.added_packs,
            vec!["beta".to_string(), "alpha".to_string()]
        );
        assert_eq!(first.mounted_links, vec!["alpha".to_string()]);
        // A pack with a root SKILL.md still creates one top-level link.
        let entries: Vec<String> = std::fs::read_dir(&agent_root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(entries.len(), 2, "entries={entries:?}");
        assert!(is_link_like(&agent_root.join("alpha")));
        assert!(is_link_like(&agent_root.join("beta")));
        assert!(agent_root.join("alpha").join("SKILL.md").is_file());
        assert!(!agent_root.join("alpha-hello").exists());

        let second =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", true).unwrap();
        assert!(second.added_packs.is_empty());
        assert_eq!(second.mounted_links, vec!["alpha".to_string()]);

        let off =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", false).unwrap();
        assert!(!off.enabled);
        assert!(!path_exists_no_follow(&agent_root.join("alpha")));
        assert!(packs.join("alpha").join("SKILL.md").is_file());
        assert!(is_link_like(&agent_root.join("beta")));

        let off_again =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", false).unwrap();
        assert!(!off_again.enabled);
    }

    fn link_names_in(root: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(root)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn enable_mounts_bundle_subskills_as_individual_links() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        // Bundle without a root SKILL.md: nested skills at two depths.
        write_skill(&packs, "bundle", "skills/one", "one", "# one");
        write_skill(&packs, "bundle", "skills/group/two", "two", "# two");
        // Single-skill pack whose only SKILL.md is nested: mounted by its sub-skill name too.
        write_skill(&packs, "nested-single", "skills/only", "only", "# only");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        let agents = test_agents(tmp.path(), 1);
        let agent_root = PathBuf::from(&agents[0].path);

        let result =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "bundle", "agent0", true).unwrap();
        assert!(result.enabled);
        assert_eq!(
            link_names_in(&agent_root),
            vec!["one".to_string(), "two".to_string()]
        );
        let mut links = result.mounted_links.clone();
        links.sort();
        assert_eq!(links, vec!["one".to_string(), "two".to_string()]);
        // Agents discover a skill at <target>/<name>/SKILL.md.
        assert!(agent_root.join("one").join("SKILL.md").is_file());
        assert!(agent_root.join("two").join("SKILL.md").is_file());
        assert!(!path_exists_no_follow(&agent_root.join("bundle")));

        let again =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "bundle", "agent0", true).unwrap();
        assert!(again.enabled);
        assert!(again.added_packs.is_empty());
        assert_eq!(link_names_in(&agent_root), vec!["one", "two"]);

        let single = set_pack_enabled(
            &mut conn,
            &agents,
            &packs_canon,
            "nested-single",
            "agent0",
            true,
        )
        .unwrap();
        assert!(single.enabled);
        assert_eq!(single.mounted_links, vec!["only".to_string()]);
        assert!(agent_root.join("only").join("SKILL.md").is_file());
        assert!(!path_exists_no_follow(&agent_root.join("nested-single")));

        let off =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "bundle", "agent0", false).unwrap();
        assert!(!off.enabled);
        assert_eq!(link_names_in(&agent_root), vec!["only".to_string()]);
        assert!(packs.join("bundle/skills/one/SKILL.md").is_file());
        assert!(packs.join("bundle/skills/group/two/SKILL.md").is_file());

        let off_single = set_pack_enabled(
            &mut conn,
            &agents,
            &packs_canon,
            "nested-single",
            "agent0",
            false,
        )
        .unwrap();
        assert!(!off_single.enabled);
        assert!(link_names_in(&agent_root).is_empty());
    }

    #[test]
    fn cross_bundle_same_subskill_name_gets_qualified_link() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "aa", "skills/shared", "shared", "# shared by aa");
        write_skill(&packs, "bb", "skills/shared", "shared", "# shared by bb");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        let agents = test_agents(tmp.path(), 1);
        let agent_root = PathBuf::from(&agents[0].path);

        let first =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "aa", "agent0", true).unwrap();
        assert_eq!(first.mounted_links, vec!["shared".to_string()]);
        let second =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "bb", "agent0", true).unwrap();
        assert!(second.enabled);
        assert_eq!(second.mounted_links, vec!["bb--shared".to_string()]);
        assert_eq!(
            link_names_in(&agent_root),
            vec!["bb--shared".to_string(), "shared".to_string()]
        );
        assert!(
            std::fs::read_to_string(agent_root.join("shared").join("SKILL.md"))
                .unwrap()
                .contains("shared by aa")
        );
        assert!(
            std::fs::read_to_string(agent_root.join("bb--shared").join("SKILL.md"))
                .unwrap()
                .contains("shared by bb")
        );

        // Re-enabling keeps the qualified link instead of creating another one.
        let again =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "bb", "agent0", true).unwrap();
        assert!(again.added_packs.is_empty());
        assert_eq!(again.mounted_links, vec!["bb--shared".to_string()]);

        // Disabling `aa` removes only its link; `bb` keeps its qualified link.
        set_pack_enabled(&mut conn, &agents, &packs_canon, "aa", "agent0", false).unwrap();
        assert_eq!(link_names_in(&agent_root), vec!["bb--shared".to_string()]);
        set_pack_enabled(&mut conn, &agents, &packs_canon, "bb", "agent0", false).unwrap();
        assert!(link_names_in(&agent_root).is_empty());
    }

    #[test]
    fn subskill_duplicates_are_skipped_per_unit_without_blocking_others() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "bundle", "skills/dup", "dup", "# from bundle");
        write_skill(&packs, "bundle", "skills/ok", "ok", "# ok skill");
        write_skill(&packs, "bundle", "skills/blocked", "blocked", "# blocked");
        write_skill(&packs, "only", "skills/dup", "dup", "# only dup");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        let agents = test_agents(tmp.path(), 1);
        let agent_root = PathBuf::from(&agents[0].path);
        // Existing same-named skill with different content -> conflict skip.
        write_skill(&agent_root, "dup", ".", "dup", "# user's own dup");
        // A real directory occupying a sub-skill name (not a skill) -> qualified fallback.
        std::fs::create_dir_all(agent_root.join("ok")).unwrap();
        std::fs::write(agent_root.join("ok").join("keep.txt"), "user data").unwrap();

        let result =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "bundle", "agent0", true).unwrap();
        assert!(result.enabled);
        assert_eq!(result.skipped.len(), 1);
        assert_eq!(result.skipped[0].slug, "bundle");
        assert_eq!(result.skipped[0].reason, "existing_conflict");
        assert_eq!(result.skipped[0].existing_kind, "existing");
        assert_eq!(result.skipped[0].name, "dup");
        let mut links = result.mounted_links.clone();
        links.sort();
        assert_eq!(links, vec!["blocked".to_string(), "bundle--ok".to_string()]);
        assert!(agent_root.join("blocked").join("SKILL.md").is_file());
        assert!(agent_root.join("bundle--ok").join("SKILL.md").is_file());
        assert_eq!(
            std::fs::read_to_string(agent_root.join("dup").join("SKILL.md")).unwrap(),
            "---\nname: dup\ndescription: x\n---\n\n# user's own dup\n"
        );
        assert_eq!(
            std::fs::read_to_string(agent_root.join("ok").join("keep.txt")).unwrap(),
            "user data"
        );

        // A pack whose only unit is a duplicate is skipped entirely.
        let only =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "only", "agent0", true).unwrap();
        assert!(!only.enabled);
        assert_eq!(only.skipped.len(), 1);
        assert_eq!(only.skipped[0].reason, "existing_conflict");
        assert!(only.mounted_links.is_empty());
        let mounted: Option<i64> = conn
            .query_row("SELECT 1 FROM mounts WHERE pack_slug='only'", [], |r| {
                r.get(0)
            })
            .optional()
            .unwrap();
        assert!(mounted.is_none());
    }

    #[test]
    fn refuses_to_overwrite_real_directory_or_foreign_link() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "alpha", ".", "alpha", "# alpha");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        let agents = test_agents(tmp.path(), 1);
        let agent_root = PathBuf::from(&agents[0].path);

        let occupied = agent_root.join("alpha");
        std::fs::create_dir_all(&occupied).unwrap();
        std::fs::write(occupied.join("keep.txt"), "user data").unwrap();

        // A plain real directory without SKILL.md is not a skill and must be refused.
        let refused = set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", true)
            .unwrap_err();
        assert_eq!(refused.code, codes::CONFLICT);
        assert!(occupied.join("keep.txt").is_file());

        // Same name + identical content is detected as an existing duplicate and skipped.
        std::fs::write(
            occupied.join("SKILL.md"),
            "---\nname: alpha\ndescription: x\n---\n\n# alpha\n",
        )
        .unwrap();
        let skipped =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", true).unwrap();
        assert!(!skipped.enabled);
        assert_eq!(skipped.skipped.len(), 1);
        assert_eq!(skipped.skipped[0].reason, "existing_identical");
        assert!(occupied.join("keep.txt").is_file());

        // Same name but different content -> conflict skip, still untouched.
        std::fs::write(
            occupied.join("SKILL.md"),
            "---\nname: alpha\n---\n# different\n",
        )
        .unwrap();
        let conflict =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", true).unwrap();
        assert!(!conflict.enabled);
        assert_eq!(conflict.skipped[0].reason, "existing_conflict");
        assert!(occupied.join("keep.txt").is_file());
        let mounted: Option<i64> = conn
            .query_row("SELECT 1 FROM mounts WHERE pack_slug='alpha'", [], |r| {
                r.get(0)
            })
            .optional()
            .unwrap();
        assert!(mounted.is_none());

        std::fs::remove_dir_all(&occupied).unwrap();
        let foreign_target = tmp.path().join("foreign");
        std::fs::create_dir_all(&foreign_target).unwrap();
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_dir(&foreign_target, &occupied).is_ok();
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&foreign_target, &occupied).is_ok();
        if linked {
            let err = remove_own_link(&occupied, &packs_canon).unwrap_err();
            assert_eq!(err.code, codes::CONFLICT);
            assert!(path_exists_no_follow(&occupied));
            let err = set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", true)
                .unwrap_err();
            assert_eq!(err.code, codes::CONFLICT);
        }
    }

    #[test]
    fn failure_during_enable_rolls_back_new_links() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "alpha", ".", "alpha", "# alpha");
        write_skill(&packs, "beta", ".", "beta", "# beta");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        conn.execute(
            "INSERT OR IGNORE INTO pack_deps(pack_slug, requires_slug, kind, reason) VALUES ('alpha','beta','hard','dep')",
            [],
        )
        .unwrap();
        let agents = test_agents(tmp.path(), 1);
        let agent_root = PathBuf::from(&agents[0].path);
        std::fs::create_dir_all(agent_root.join("alpha")).unwrap();

        let err = set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", true)
            .unwrap_err();
        assert_eq!(err.code, codes::CONFLICT);
        assert!(!path_exists_no_follow(&agent_root.join("beta")));
        assert!(agent_root.join("alpha").is_dir());
        let mounted: Option<i64> = conn
            .query_row("SELECT 1 FROM mounts WHERE pack_slug='beta'", [], |r| {
                r.get(0)
            })
            .optional()
            .unwrap();
        assert!(mounted.is_none());
    }

    #[test]
    fn builtin_duplicate_is_skipped_without_creating_links() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(
            &packs,
            "skill-creator",
            ".",
            "skill-creator",
            "# builtin creator",
        );
        write_skill(&packs, "fresh", ".", "fresh", "# fresh");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        let agents = test_agents(tmp.path(), 2);
        // agent1 has a Codex-style builtin .system skill with identical content.
        write_skill(
            &PathBuf::from(&agents[1].path).join(".system"),
            "skill-creator",
            ".",
            "skill-creator",
            "# builtin creator",
        );

        let multi = toggle_for_agents(
            &mut conn,
            &agents,
            &packs_canon,
            "skill-creator",
            &["agent0".into(), "agent1".into()],
            true,
        );
        assert_eq!(multi.succeeded.len(), 2);
        assert!(multi.failed.is_empty());
        let agent0_result = multi
            .succeeded
            .iter()
            .find(|r| r.agent_id == "agent0")
            .unwrap();
        let agent1_result = multi
            .succeeded
            .iter()
            .find(|r| r.agent_id == "agent1")
            .unwrap();
        assert!(agent0_result.enabled);
        assert!(agent0_result.skipped.is_empty());
        assert!(!agent1_result.enabled);
        assert_eq!(agent1_result.skipped.len(), 1);
        assert_eq!(agent1_result.skipped[0].reason, "builtin_identical");
        assert_eq!(agent1_result.skipped[0].existing_kind, "builtin");
        assert!(is_link_like(
            &PathBuf::from(&agents[0].path).join("skill-creator")
        ));
        assert!(!path_exists_no_follow(
            &PathBuf::from(&agents[1].path).join("skill-creator")
        ));
        // .system builtin is read-only and untouched.
        assert!(PathBuf::from(&agents[1].path)
            .join(".system")
            .join("skill-creator")
            .join("SKILL.md")
            .is_file());
    }

    #[test]
    fn reconcile_migrates_legacy_bundle_top_link_and_cleans_stale_links() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "alpha", ".", "alpha", "# alpha root");
        write_skill(&packs, "bundle", "skills/one", "one", "# one");
        write_skill(&packs, "bundle", "skills/two", "two", "# two");
        std::fs::create_dir_all(packs.join("bundle").join("skills").join("gone")).unwrap();
        std::fs::write(
            packs
                .join("bundle")
                .join("skills")
                .join("gone")
                .join("README.txt"),
            "x",
        )
        .unwrap();
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        let agents = test_agents(tmp.path(), 1);
        let agent_root = PathBuf::from(&agents[0].path);

        // V1.3.3 style top-level bundle link, one valid sub-skill link, one stale link, and a
        // root-skill link.
        ensure_link(
            &agent_root.join("bundle"),
            &packs_canon.join("bundle"),
            &packs_canon,
        )
        .unwrap();
        ensure_link(
            &agent_root.join("one"),
            &packs_canon.join("bundle/skills/one"),
            &packs_canon,
        )
        .unwrap();
        ensure_link(
            &agent_root.join("ghost"),
            &packs_canon.join("bundle/skills/gone"),
            &packs_canon,
        )
        .unwrap();
        ensure_link(
            &agent_root.join("alpha"),
            &packs_canon.join("alpha"),
            &packs_canon,
        )
        .unwrap();

        let warnings = reconcile_mounts(&mut conn, &agents, &packs_canon).unwrap();
        assert!(
            warnings.iter().any(|w| w.contains("迁移为子技能联接")),
            "{warnings:?}"
        );
        assert!(
            warnings.iter().any(|w| w.contains("失效的技能联接")),
            "{warnings:?}"
        );
        assert_eq!(link_names_in(&agent_root), vec!["alpha", "one", "two"]);
        assert!(agent_root.join("two").join("SKILL.md").is_file());
        assert!(!path_exists_no_follow(&agent_root.join("bundle")));
        assert!(!path_exists_no_follow(&agent_root.join("ghost")));
        for slug in ["alpha", "bundle"] {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM mounts WHERE pack_slug=?1 AND agent_id='agent0'",
                    params![slug],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(count, 1, "mounts row for {slug}");
        }
        // Idempotent second pass: nothing left to migrate or clean.
        let again = reconcile_mounts(&mut conn, &agents, &packs_canon).unwrap();
        assert!(again.is_empty(), "{again:?}");
    }

    #[test]
    fn reconcile_restores_missing_subskill_links_and_removes_duplicates() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "bundle", "skills/one", "one", "# one");
        write_skill(&packs, "bundle", "skills/two", "two", "# two");
        write_skill(&packs, "bundle", "skills/three", "three", "# three");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        let agents = test_agents(tmp.path(), 1);
        let agent_root = PathBuf::from(&agents[0].path);

        let mounted =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "bundle", "agent0", true).unwrap();
        assert!(mounted.enabled);
        assert_eq!(link_names_in(&agent_root), vec!["one", "three", "two"]);

        // A link disappears and a duplicate alias for the same unit is added.
        std::fs::remove_dir(agent_root.join("two")).unwrap();
        ensure_link(
            &agent_root.join("dup-three"),
            &packs_canon.join("bundle/skills/three"),
            &packs_canon,
        )
        .unwrap();

        let warnings = reconcile_mounts(&mut conn, &agents, &packs_canon).unwrap();
        assert!(
            warnings.iter().any(|w| w.contains("已清理重复的技能联接")),
            "{warnings:?}"
        );
        assert_eq!(link_names_in(&agent_root), vec!["one", "three", "two"]);
        assert!(agent_root.join("two").join("SKILL.md").is_file());
        assert!(!path_exists_no_follow(&agent_root.join("dup-three")));
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM mounts WHERE pack_slug='bundle' AND agent_id='agent0'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);

        // Removing every link drops the mount row.
        for name in ["one", "three", "two"] {
            std::fs::remove_dir(agent_root.join(name)).unwrap();
        }
        let warnings = reconcile_mounts(&mut conn, &agents, &packs_canon).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM mounts", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn batch_and_clear_report_per_pack_results() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "alpha", ".", "alpha", "# alpha");
        write_skill(&packs, "beta", ".", "beta", "# beta");
        write_skill(&packs, "gamma", ".", "gamma", "# gamma");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        let agents = test_agents(tmp.path(), 1);
        let agent_root = PathBuf::from(&agents[0].path);
        std::fs::create_dir_all(agent_root.join("beta")).unwrap();

        let batch = batch_set_enabled(
            &mut conn,
            &agents,
            &packs_canon,
            &["alpha".into(), "beta".into(), "gamma".into()],
            &["agent0".into()],
            true,
        );
        assert_eq!(batch.succeeded.len(), 2);
        assert_eq!(batch.failed.len(), 1);
        assert_eq!(batch.failed[0].pack_slug, "beta");
        assert_eq!(batch.failed[0].error.code, codes::CONFLICT);

        let cleared = clear_agent(&mut conn, &agents, &packs_canon, "agent0").unwrap();
        assert_eq!(
            cleared.disabled,
            vec!["alpha".to_string(), "gamma".to_string()]
        );
        assert!(cleared.failed.is_empty());
        assert!(packs.join("alpha").join("SKILL.md").is_file());
        assert!(agent_root.join("beta").is_dir());
    }

    #[test]
    fn reference_names_use_actual_links_and_predict_otherwise() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "alpha", ".", "alpha", "# alpha");
        write_skill(&packs, "aa", "skills/shared", "shared", "# shared by aa");
        write_skill(&packs, "aa", "skills/one", "one", "# one");
        write_skill(&packs, "bb", "skills/shared", "shared", "# shared by bb");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        let agents = test_agents(tmp.path(), 1);

        // Unmounted: root skill predicts the slug; nested skills predict their directory names.
        let refs = reference_names_for_pack(&agents, &packs_canon, "alpha");
        assert_eq!(refs.get(".").map(String::as_str), Some("alpha"));
        let refs = reference_names_for_pack(&agents, &packs_canon, "aa");
        assert_eq!(refs.get("skills/one").map(String::as_str), Some("one"));
        assert_eq!(
            refs.get("skills/shared").map(String::as_str),
            Some("shared")
        );

        // Mounting bb after aa makes its colliding sub-skill use the qualified link name.
        set_pack_enabled(&mut conn, &agents, &packs_canon, "aa", "agent0", true).unwrap();
        set_pack_enabled(&mut conn, &agents, &packs_canon, "bb", "agent0", true).unwrap();
        let refs = reference_names_for_pack(&agents, &packs_canon, "bb");
        assert_eq!(
            refs.get("skills/shared").map(String::as_str),
            Some("bb--shared")
        );
        let refs = reference_names_for_pack(&agents, &packs_canon, "aa");
        assert_eq!(
            refs.get("skills/shared").map(String::as_str),
            Some("shared")
        );
        assert_eq!(refs.get("skills/one").map(String::as_str), Some("one"));

        // With aa still mounted, bb's unmounted prediction still sees the occupied name.
        set_pack_enabled(&mut conn, &agents, &packs_canon, "bb", "agent0", false).unwrap();
        let refs = reference_names_for_pack(&agents, &packs_canon, "bb");
        assert_eq!(
            refs.get("skills/shared").map(String::as_str),
            Some("bb--shared")
        );
        // After unmounting both, the prediction falls back to the plain directory name.
        set_pack_enabled(&mut conn, &agents, &packs_canon, "aa", "agent0", false).unwrap();
        let refs = reference_names_for_pack(&agents, &packs_canon, "bb");
        assert_eq!(
            refs.get("skills/shared").map(String::as_str),
            Some("shared")
        );
    }
}
