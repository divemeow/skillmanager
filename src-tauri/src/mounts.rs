use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};

use crate::agents::AgentDef;
use crate::error::{AppError, AppResult};
use crate::models::{BatchFailure, BatchResult, ClearResult, DuplicateSkip, ToggleResult};
use crate::paths::{is_under, norm_key, simplify_path, validate_mount_name};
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
    // Check the requested unit first: if it is builtin/existing on this agent, do nothing.
    if let Some(dup) = probe::find_duplicate_for_pack(packs_root, slug, &probe_result) {
        return Ok(ToggleResult {
            pack_slug: slug.to_string(),
            agent_id: agent_id.to_string(),
            enabled: false,
            added_packs: Vec::new(),
            warnings: Vec::new(),
            skipped: vec![dup],
        });
    }

    let order = closure_order(conn, slug)?;
    std::fs::create_dir_all(&agent_path)?;
    let agent_root = std::fs::canonicalize(&agent_path)?;

    let mut created_links: Vec<PathBuf> = Vec::new();
    let mut newly_added: Vec<String> = Vec::new();
    let mut skipped: Vec<DuplicateSkip> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    for current in &order {
        validate_pack_slug(current)?;
        let target = pack_root_dir(packs_root, current)
            .map_err(|e| e.with_detail(format!("启用 {slug} 的依赖 {current} 时失败")))?;

        // Dependencies that are already provided by builtin/plugin/existing skills on this
        // agent are treated as satisfied: skip the link, keep enabling the main skill.
        if current != slug {
            if let Some(dup) = probe::find_duplicate_for_pack(packs_root, current, &probe_result) {
                skipped.push(dup);
                continue;
            }
        }

        let link = agent_root.join(current);
        let parent_ok = link
            .parent()
            .map(|p| crate::paths::same_path(p, &agent_root))
            .unwrap_or(false);
        if !parent_ok {
            for prev in created_links.iter().rev() {
                let _ = remove_own_link(prev, packs_root);
            }
            for added in &newly_added {
                let _ = conn.execute(
                    "DELETE FROM mounts WHERE pack_slug = ?1 AND agent_id = ?2",
                    params![added, agent_id],
                );
            }
            return Err(AppError::path_escape("挂载路径越过了智能体目录"));
        }
        let already = is_mounted(conn, current, agent_id)?;
        match ensure_link(&link, &target, packs_root) {
            Ok(created) => {
                if created {
                    created_links.push(link);
                }
            }
            Err(err) => {
                for prev in created_links.iter().rev() {
                    let _ = remove_own_link(prev, packs_root);
                }
                for added in &newly_added {
                    let _ = conn.execute(
                        "DELETE FROM mounts WHERE pack_slug = ?1 AND agent_id = ?2",
                        params![added, agent_id],
                    );
                }
                return Err(err.with_detail(format!(
                    "技能 {current}，目标 {}（已回滚本次新启用的链接）",
                    simplify_path(&agent_root.join(current))
                )));
            }
        }
        if !already {
            conn.execute(
                "INSERT OR IGNORE INTO mounts(pack_slug, agent_id, mounted_at) VALUES (?1, ?2, ?3)",
                params![current, agent_id, now_string()],
            )?;
            newly_added.push(current.clone());
        }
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
        let top_link = agent_root.join(slug);
        if path_exists_no_follow(&top_link) {
            if !is_link_like(&top_link) {
                return Err(AppError::conflict(format!(
                    "目标位置是真实文件或目录，拒绝删除：{}",
                    simplify_path(&top_link)
                ))
                .with_detail(format!("技能 {slug} 未从该目标撤下")));
            }
            let target = read_link_target(&top_link).ok_or_else(|| {
                AppError::conflict(format!(
                    "无法识别链接指向，拒绝删除：{}",
                    simplify_path(&top_link)
                ))
            })?;
            if !is_own_target(&target, packs_root) {
                return Err(AppError::conflict(format!(
                    "目标位置是外部链接，拒绝删除：{}",
                    simplify_path(&top_link)
                )));
            }
            candidates.push((top_link, target));
            // Also clean legacy per-subskill own links belonging to this pack.
            if let Ok(entries) = std::fs::read_dir(&agent_root) {
                for entry in entries.flatten() {
                    let link = entry.path();
                    if link == agent_root.join(slug) || !is_link_like(&link) {
                        continue;
                    }
                    let Some(target) = read_link_target(&link) else {
                        continue;
                    };
                    if pack_slug_from_target(&target, packs_root).as_deref() == Some(slug) {
                        candidates.push((link, target));
                    }
                }
            }
        } else {
            // No top-level link; still clean up legacy per-subskill own links for this pack.
            if let Ok(entries) = std::fs::read_dir(&agent_root) {
                for entry in entries.flatten() {
                    let link = entry.path();
                    if !is_link_like(&link) {
                        continue;
                    }
                    let Some(target) = read_link_target(&link) else {
                        continue;
                    };
                    if pack_slug_from_target(&target, packs_root).as_deref() == Some(slug) {
                        candidates.push((link, target));
                    }
                }
            }
        }
    }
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
                for (prev_link, prev_target) in &removed {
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

/// Reconciles mounts from disk into the `mounts` table, migrates V1.0 per-subskill own
/// links into one top-level link per skill, then ensures every mounted skill has its link.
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
    let mut per_agent: Vec<(String, HashMap<String, Vec<PathBuf>>)> = Vec::new();

    for agent in agents {
        let dir = agent.path_buf();
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut found: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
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
            let Some(pack_slug) = pack_slug_from_target(&target, packs_root) else {
                continue;
            };
            if !known_packs.contains(&pack_slug) {
                continue;
            }
            let slot = found.entry(pack_slug.clone()).or_default();
            if name != pack_slug {
                // Legacy V1.0 per-subskill link, to be removed after the top-level link exists.
                slot.push(link);
            }
        }
        if !found.is_empty() {
            per_agent.push((agent.id.clone(), found));
        }
    }

    let mut mounted_rows: Vec<(String, String)> = Vec::new();
    for (agent_id, packs) in &per_agent {
        let Ok(agent) = find_agent(agents, agent_id) else {
            continue;
        };
        let Ok(agent_root) = std::fs::canonicalize(agent.path_buf()) else {
            continue;
        };
        let mut slugs: Vec<&String> = packs.keys().collect();
        slugs.sort();
        for slug in slugs {
            let old_links = &packs[slug];
            validate_pack_slug(slug).ok();
            let target = packs_root.join(slug);
            let link = agent_root.join(slug);
            match ensure_link(&link, &target, packs_root) {
                Ok(_) => {
                    for old in old_links {
                        if let Err(err) = remove_own_link(old, packs_root) {
                            warnings.push(format!(
                                "{}：清理旧子技能链接失败 {}（{}）",
                                agent.label,
                                simplify_path(old),
                                err.message
                            ));
                        }
                    }
                    mounted_rows.push((slug.clone(), agent.id.clone()));
                }
                Err(err) => {
                    if !old_links.is_empty() {
                        // Old links still work; keep the pack marked as mounted and warn.
                        mounted_rows.push((slug.clone(), agent.id.clone()));
                    }
                    warnings.push(format!(
                        "{}：恢复技能 {slug} 的挂载失败（{}）",
                        agent.label, err.message
                    ));
                }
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

    // Ensure already-mounted skills have top-level links (e.g. after scan/updates).
    for (pack, agent_id) in &mounted_rows {
        let Ok(agent) = find_agent(agents, agent_id) else {
            continue;
        };
        let Ok(agent_root) = std::fs::canonicalize(agent.path_buf()) else {
            continue;
        };
        let link = agent_root.join(pack);
        if let Err(err) = ensure_link(&link, &packs_root.join(pack), packs_root) {
            warnings.push(format!("同步已挂载技能 {pack} 失败：{}", err.message));
        }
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
    fn enable_mounts_single_top_level_dir_with_dependency_and_is_idempotent() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "alpha", "skills/hello", "alpha-hello", "# hello");
        write_skill(&packs, "beta", "skills/helper", "beta-helper", "# helper");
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
        // One directory link per top-level skill, not one per subskill.
        let entries: Vec<String> = std::fs::read_dir(&agent_root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(entries.len(), 2, "entries={entries:?}");
        assert!(is_link_like(&agent_root.join("alpha")));
        assert!(is_link_like(&agent_root.join("beta")));
        assert!(agent_root
            .join("alpha")
            .join("skills")
            .join("hello")
            .join("SKILL.md")
            .is_file());
        assert!(!agent_root.join("alpha-hello").exists());

        let second =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", true).unwrap();
        assert!(second.added_packs.is_empty());

        let off =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", false).unwrap();
        assert!(!off.enabled);
        assert!(!path_exists_no_follow(&agent_root.join("alpha")));
        assert!(packs
            .join("alpha")
            .join("skills")
            .join("hello")
            .join("SKILL.md")
            .is_file());
        assert!(is_link_like(&agent_root.join("beta")));

        let off_again =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", false).unwrap();
        assert!(!off_again.enabled);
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
    fn reconcile_migrates_legacy_subskill_links_to_single_top_link() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "alpha", "skills/helper", "alpha-helper", "# helper");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        let agents = test_agents(tmp.path(), 1);
        let agent_root = PathBuf::from(&agents[0].path);
        // Simulate a V1.0 per-subskill link: <agent>/alpha-helper -> packs/alpha/skills/helper
        let legacy_link = agent_root.join("alpha-helper");
        let nested_target = packs_canon.join("alpha").join("skills").join("helper");
        ensure_link(&legacy_link, &nested_target, &packs_canon).unwrap();
        assert!(is_link_like(&legacy_link));

        let warnings = reconcile_mounts(&mut conn, &agents, &packs_canon).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(is_link_like(&agent_root.join("alpha")));
        assert!(!path_exists_no_follow(&legacy_link));
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM mounts WHERE pack_slug='alpha' AND agent_id='agent0'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
        assert!(agent_root
            .join("alpha")
            .join("skills/helper/SKILL.md")
            .is_file());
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
}
