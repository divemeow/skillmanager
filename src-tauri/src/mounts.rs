use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};

use crate::agents::AgentDef;
use crate::error::{AppError, AppResult};
use crate::models::{BatchFailure, BatchResult, ClearResult, ToggleResult};
use crate::paths::{is_under, norm_key, simplify_path, validate_mount_name};

const REPARSE_POINT_ATTR: u32 = 0x400;

#[derive(Debug, Clone)]
struct SkillLinkSpec {
    id: String,
    mount: String,
    dir_path: String,
}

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

fn load_pack_skills(conn: &Connection, slug: &str) -> AppResult<Vec<SkillLinkSpec>> {
    let exists: Option<String> = conn
        .query_row(
            "SELECT slug FROM packs WHERE slug = ?1",
            params![slug],
            |row| row.get(0),
        )
        .optional()?;
    if exists.is_none() {
        return Err(AppError::not_found(format!("未找到技能包：{slug}")));
    }
    let mut stmt = conn
        .prepare("SELECT id, mount, dir_path FROM skills WHERE pack_slug = ?1 ORDER BY rel_dir")?;
    let rows = stmt
        .query_map(params![slug], |row| {
            Ok(SkillLinkSpec {
                id: row.get(0)?,
                mount: row.get(1)?,
                dir_path: row.get(2)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    if rows.is_empty() {
        return Err(AppError::invalid(format!(
            "技能包 {slug} 内没有可挂载的技能"
        )));
    }
    Ok(rows)
}

fn validate_link_specs(specs: &[SkillLinkSpec], packs_root: &Path) -> AppResult<()> {
    for spec in specs {
        validate_mount_name(&spec.mount)?;
        let source = Path::new(&spec.dir_path);
        let canonical = std::fs::canonicalize(source).map_err(|_| {
            AppError::not_found(format!("技能目录不存在：{}", simplify_path(source)))
        })?;
        if !canonical.is_dir() || !is_under(&canonical, packs_root) {
            return Err(AppError::path_escape(format!(
                "技能目录不在允许的库根目录内：{}",
                simplify_path(&canonical)
            )));
        }
    }
    Ok(())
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

fn enable_pack(
    conn: &mut Connection,
    agents: &[AgentDef],
    packs_root: &Path,
    slug: &str,
    agent_id: &str,
) -> AppResult<ToggleResult> {
    let agent = find_agent(agents, agent_id)?;
    let order = closure_order(conn, slug)?;
    let mut specs_by_pack: Vec<(String, Vec<SkillLinkSpec>)> = Vec::new();
    for current in &order {
        let specs = load_pack_skills(conn, current)?;
        validate_link_specs(&specs, packs_root)?;
        specs_by_pack.push((current.clone(), specs));
    }
    let agent_path = agent.path_buf();
    if !agent_path.is_absolute() {
        return Err(AppError::invalid(format!(
            "智能体目录必须是绝对路径：{}",
            agent.path
        )));
    }
    std::fs::create_dir_all(&agent_path)?;
    let agent_root = std::fs::canonicalize(&agent_path)?;

    let mut created_links: Vec<PathBuf> = Vec::new();
    let mut newly_added: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    for (current, specs) in &specs_by_pack {
        let already = is_mounted(conn, current, agent_id)?;
        let mut pack_failed: Option<AppError> = None;
        for spec in specs {
            let link = agent_root.join(&spec.mount);
            let parent_ok = link
                .parent()
                .map(|p| crate::paths::same_path(p, &agent_root))
                .unwrap_or(false);
            if !parent_ok {
                pack_failed = Some(AppError::path_escape("挂载路径越过了智能体目录"));
                break;
            }
            let target = PathBuf::from(&spec.dir_path);
            match ensure_link(&link, &target, packs_root) {
                Ok(created) => {
                    if created {
                        created_links.push(link);
                    }
                }
                Err(err) => {
                    pack_failed = Some(err.with_detail(format!(
                        "包 {current}，技能 {}，目标 {}",
                        spec.id,
                        simplify_path(&link)
                    )));
                    break;
                }
            }
        }
        if let Some(err) = pack_failed {
            for link in created_links.iter().rev() {
                let _ = remove_own_link(link, packs_root);
            }
            for added in &newly_added {
                let _ = conn.execute(
                    "DELETE FROM mounts WHERE pack_slug = ?1 AND agent_id = ?2",
                    params![added, agent_id],
                );
            }
            return Err(err.with_detail("已回滚本次新启用的链接"));
        }
        if !already {
            conn.execute(
                "INSERT OR IGNORE INTO mounts(pack_slug, agent_id, mounted_at) VALUES (?1, ?2, ?3)",
                params![current, agent_id, now_string()],
            )?;
            newly_added.push(current.clone());
        }
    }

    // Keep the pack itself last; added_packs reflects newly mounted packs in dependency-first order.
    for added in &newly_added {
        if added != slug {
            warnings.push(format!("同时启用了依赖包：{added}"));
        }
    }

    Ok(ToggleResult {
        pack_slug: slug.to_string(),
        agent_id: agent_id.to_string(),
        enabled: true,
        added_packs: newly_added,
        warnings,
    })
}

fn disable_pack(
    conn: &mut Connection,
    agents: &[AgentDef],
    packs_root: &Path,
    slug: &str,
    agent_id: &str,
) -> AppResult<ToggleResult> {
    let agent = find_agent(agents, agent_id)?;
    let specs = load_pack_skills(conn, slug)?;
    // Disabling must stay possible even if the source skill directory vanished from vault;
    // only the link name and ownership of the existing target are validated below.
    for spec in &specs {
        validate_mount_name(&spec.mount)?;
    }
    let agent_path = agent.path_buf();
    let mut links: Vec<PathBuf> = Vec::new();
    if agent_path.is_dir() {
        let agent_root = std::fs::canonicalize(&agent_path)?;
        for spec in &specs {
            links.push(agent_root.join(&spec.mount));
        }
    }
    // Preflight: if any target is occupied by a real directory or foreign link, change nothing.
    for link in &links {
        preflight_removable(link, packs_root)
            .map_err(|e| e.with_detail(format!("包 {slug}，目标 {}", simplify_path(link))))?;
    }
    let mut removed: Vec<(PathBuf, usize)> = Vec::new();
    for (idx, link) in links.iter().enumerate() {
        match remove_own_link(link, packs_root) {
            Ok(true) => removed.push((link.clone(), idx)),
            Ok(false) => {}
            Err(err) => {
                // Best-effort rollback of links removed so far.
                for (prev_link, prev_idx) in &removed {
                    let _ =
                        ensure_link(prev_link, Path::new(&specs[*prev_idx].dir_path), packs_root);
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

pub fn batch_set_enabled(
    conn: &mut Connection,
    agents: &[AgentDef],
    packs_root: &Path,
    packs: &[String],
    agent_id: &str,
    enabled: bool,
) -> AppResult<BatchResult> {
    let mut result = BatchResult {
        succeeded: Vec::new(),
        failed: Vec::new(),
    };
    for slug in packs {
        match set_pack_enabled(conn, agents, packs_root, slug, agent_id, enabled) {
            Ok(toggle) => result.succeeded.push(toggle),
            Err(error) => result.failed.push(BatchFailure {
                pack_slug: slug.clone(),
                error,
            }),
        }
    }
    Ok(result)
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
                error,
            }),
        }
    }
    Ok(result)
}

/// Reconciles mounts from disk into the `mounts` table, repairs stale own links,
/// then ensures every mounted pack still has links for all of its current skills.
pub fn reconcile_mounts(
    conn: &mut Connection,
    agents: &[AgentDef],
    packs_root: &Path,
) -> AppResult<Vec<String>> {
    #[derive(Clone)]
    struct SkillRow {
        pack_slug: String,
        mount: String,
        dir_path: String,
    }
    let skills: Vec<SkillRow> = {
        let mut stmt = conn.prepare("SELECT pack_slug, mount, dir_path FROM skills ORDER BY id")?;
        let rows = stmt
            .query_map([], |row| {
                Ok(SkillRow {
                    pack_slug: row.get(0)?,
                    mount: row.get(1)?,
                    dir_path: row.get(2)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };
    let by_mount: HashMap<String, SkillRow> = skills
        .iter()
        .cloned()
        .map(|row| (row.mount.clone(), row))
        .collect();

    let mut warnings = Vec::new();
    let mut found: Vec<(String, String)> = Vec::new();
    for agent in agents {
        let dir = agent.path_buf();
        if !dir.is_dir() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Some(row) = by_mount.get(&name) else {
                continue;
            };
            let link = entry.path();
            if !is_link_like(&link) {
                continue;
            }
            match ensure_link(&link, Path::new(&row.dir_path), packs_root) {
                Ok(_) => found.push((row.pack_slug.clone(), agent.id.clone())),
                Err(err) => warnings.push(format!("{}：{}（{}）", agent.label, name, err.message)),
            }
        }
    }

    let mounted_packs: Vec<(String, String)> = {
        let mut result = Vec::new();
        for (pack, agent) in &found {
            if !result.iter().any(|(p, a)| p == pack && a == agent) {
                result.push((pack.clone(), agent.clone()));
            }
        }
        result
    };

    {
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM mounts", [])?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR IGNORE INTO mounts(pack_slug, agent_id, mounted_at) VALUES (?1, ?2, ?3)",
            )?;
            let now = now_string();
            for (pack, agent) in &mounted_packs {
                stmt.execute(params![pack, agent, now])?;
            }
        }
        tx.commit()?;
    }

    // Ensure newly scanned skills inside already-mounted packs are linked too.
    for (pack, agent_id) in &mounted_packs {
        let Ok(agent) = find_agent(agents, agent_id) else {
            continue;
        };
        let Ok(specs) = load_pack_skills(conn, pack) else {
            continue;
        };
        let agent_root = match std::fs::canonicalize(agent.path_buf()) {
            Ok(root) => root,
            Err(_) => continue,
        };
        for spec in specs {
            let link = agent_root.join(&spec.mount);
            if let Err(err) = ensure_link(&link, Path::new(&spec.dir_path), packs_root) {
                warnings.push(format!("同步已挂载包 {pack} 失败：{}", err.message));
            }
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

    fn write_skill(packs: &Path, slug: &str, rel: &str, mount_dir: &str) {
        let dir = packs.join(slug).join(rel);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {mount_dir}\ndescription: x\n---\n# {mount_dir}\n"),
        )
        .unwrap();
    }

    fn test_agents(tmp: &Path, count: usize) -> Vec<AgentDef> {
        (0..count)
            .map(|i| AgentDef {
                id: format!("agent{i}"),
                label: format!("Agent {i}"),
                path: tmp
                    .join(format!("agents-{i}"))
                    .to_string_lossy()
                    .to_string(),
            })
            .collect()
    }

    #[test]
    fn enable_disable_are_idempotent_and_keep_source_files() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "alpha", "skills/hello", "alpha-hello");
        write_skill(&packs, "beta", "skills/helper", "beta-helper");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        conn.execute(
            "INSERT OR IGNORE INTO pack_deps(pack_slug, requires_slug, kind, reason) VALUES ('alpha','beta','hard','needs helper')",
            [],
        )
        .unwrap();
        let agents = test_agents(tmp.path(), 1);

        let first =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", true).unwrap();
        assert!(first.enabled);
        assert_eq!(
            first.added_packs,
            vec!["beta".to_string(), "alpha".to_string()]
        );
        let link = tmp.path().join("agents-0").join("alpha-hello");
        assert!(is_link_like(&link));
        assert!(link.join("SKILL.md").is_file());
        assert!(tmp
            .path()
            .join("agents-0")
            .join("beta-helper")
            .join("SKILL.md")
            .is_file());

        // Idempotent re-enable: nothing newly added, existing links stay valid.
        let second =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", true).unwrap();
        assert!(second.added_packs.is_empty());

        let off =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", false).unwrap();
        assert!(!off.enabled);
        assert!(!path_exists_no_follow(&link));
        // Source skill file must still exist untouched.
        assert!(packs
            .join("alpha")
            .join("skills")
            .join("hello")
            .join("SKILL.md")
            .is_file());
        // Dependency pack stays mounted (shared dependencies are not auto-removed).
        assert!(is_link_like(
            &tmp.path().join("agents-0").join("beta-helper")
        ));

        // Idempotent disable.
        let off_again =
            set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", false).unwrap();
        assert!(!off_again.enabled);
    }

    #[test]
    fn refuses_to_overwrite_real_directory_or_foreign_link() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "alpha", ".", "alpha");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        let agents = test_agents(tmp.path(), 1);

        let occupied = tmp.path().join("agents-0").join("alpha");
        std::fs::create_dir_all(&occupied).unwrap();
        std::fs::write(occupied.join("keep.txt"), "user data").unwrap();

        let err = set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", true)
            .unwrap_err();
        assert_eq!(err.code, codes::CONFLICT);
        assert!(
            occupied.join("keep.txt").is_file(),
            "real directory must be untouched"
        );
        let mounted: Option<i64> = conn
            .query_row("SELECT 1 FROM mounts WHERE pack_slug='alpha'", [], |r| {
                r.get(0)
            })
            .optional()
            .unwrap();
        assert!(mounted.is_none());

        std::fs::remove_dir_all(&occupied).unwrap();
        // Foreign link elsewhere must be rejected, not removed.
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
        }
    }

    #[test]
    fn failure_during_enable_rolls_back_new_links() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "alpha", "a1", "alpha-one");
        write_skill(&packs, "alpha", "a2", "alpha-two");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        let agents = test_agents(tmp.path(), 1);
        let occupied = tmp.path().join("agents-0").join("alpha-two");
        std::fs::create_dir_all(&occupied).unwrap();

        let err = set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", true)
            .unwrap_err();
        assert_eq!(err.code, codes::CONFLICT);
        assert!(!path_exists_no_follow(
            &tmp.path().join("agents-0").join("alpha-one")
        ));
        assert!(occupied.is_dir());
    }

    #[test]
    fn reconcile_recognizes_links_and_repairs_stale_own_links() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "alpha", ".", "alpha");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        let agents = test_agents(tmp.path(), 1);
        set_pack_enabled(&mut conn, &agents, &packs_canon, "alpha", "agent0", true).unwrap();

        conn.execute("DELETE FROM mounts", []).unwrap();
        let warnings = reconcile_mounts(&mut conn, &agents, &packs_canon).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM mounts WHERE pack_slug='alpha' AND agent_id='agent0'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
        assert!(tmp
            .path()
            .join("agents-0")
            .join("alpha")
            .join("SKILL.md")
            .is_file());
    }

    #[test]
    fn batch_and_clear_report_per_pack_results() {
        let _guard = FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        write_skill(&packs, "alpha", ".", "alpha");
        write_skill(&packs, "beta", ".", "beta");
        write_skill(&packs, "gamma", ".", "gamma");
        let packs_canon = std::fs::canonicalize(&packs).unwrap();
        let mut conn = setup_db(&packs);
        let agents = test_agents(tmp.path(), 1);
        std::fs::create_dir_all(tmp.path().join("agents-0").join("beta")).unwrap();

        let batch = batch_set_enabled(
            &mut conn,
            &agents,
            &packs_canon,
            &["alpha".into(), "beta".into(), "gamma".into()],
            "agent0",
            true,
        )
        .unwrap();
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
    }
}
