use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};

use crate::agents::AgentDef;
use crate::deps::seed_manual_deps;
use crate::error::{AppError, AppResult};
use crate::frontmatter::extract_headings;
use crate::models::{
    AgentInfo, CategoryCount, DependencyItem, FilterCounts, Finding, FindingCounts, Frontmatter,
    ListQuery, PackAgentState, PackDetail, PackDetailPack, PackListItem, PackListResponse,
    ScriptItem, SkillDocument, SkillListItem, SkillListResponse, SkillSummary, Stats,
    SummaryResult,
};
use crate::paths::{escape_like, quote_fts};
use crate::scanner::{assign_mounts, ScanOutcome, ScannedPack};

pub const SCHEMA_VERSION: i64 = 1;

pub fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        r#"
        PRAGMA foreign_keys = ON;
        CREATE TABLE IF NOT EXISTS meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS packs (
            slug TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            kind TEXT NOT NULL DEFAULT 'skill',
            category TEXT NOT NULL DEFAULT '未分类',
            summary TEXT NOT NULL DEFAULT '',
            summary_source TEXT NOT NULL DEFAULT '',
            summary_updated_at TEXT,
            description TEXT NOT NULL DEFAULT '',
            version TEXT NOT NULL DEFAULT '',
            license TEXT NOT NULL DEFAULT '',
            repo TEXT NOT NULL DEFAULT '',
            url TEXT NOT NULL DEFAULT '',
            owner TEXT NOT NULL DEFAULT '',
            repo_slug TEXT NOT NULL DEFAULT '',
            branch TEXT NOT NULL DEFAULT '',
            subpath TEXT NOT NULL DEFAULT '',
            ready TEXT NOT NULL DEFAULT '',
            avail TEXT NOT NULL DEFAULT '',
            skill_count INTEGER NOT NULL DEFAULT 0,
            file_count INTEGER NOT NULL DEFAULT 0,
            char_count INTEGER NOT NULL DEFAULT 0,
            risk_level TEXT NOT NULL DEFAULT 'none',
            risk_score INTEGER NOT NULL DEFAULT 0,
            fingerprint TEXT NOT NULL DEFAULT '',
            scanned_at TEXT
        );
        CREATE TABLE IF NOT EXISTS skills (
            id TEXT PRIMARY KEY,
            pack_slug TEXT NOT NULL REFERENCES packs(slug) ON DELETE CASCADE,
            name TEXT NOT NULL,
            mount TEXT NOT NULL UNIQUE,
            rel_dir TEXT NOT NULL,
            dir_path TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            version TEXT NOT NULL DEFAULT '',
            license TEXT NOT NULL DEFAULT '',
            allowed_tools TEXT NOT NULL DEFAULT '',
            chars INTEGER NOT NULL DEFAULT 0,
            files INTEGER NOT NULL DEFAULT 0,
            hash TEXT NOT NULL DEFAULT '',
            mtime INTEGER NOT NULL DEFAULT 0,
            body TEXT NOT NULL DEFAULT '',
            truncated INTEGER NOT NULL DEFAULT 0,
            risk_level TEXT NOT NULL DEFAULT 'none'
        );
        CREATE TABLE IF NOT EXISTS scripts (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            pack_slug TEXT NOT NULL REFERENCES packs(slug) ON DELETE CASCADE,
            skill_id TEXT,
            rel_path TEXT NOT NULL,
            ext TEXT NOT NULL,
            size INTEGER NOT NULL,
            executable INTEGER NOT NULL DEFAULT 0,
            shebang TEXT NOT NULL DEFAULT '',
            risk_level TEXT NOT NULL DEFAULT 'none'
        );
        CREATE TABLE IF NOT EXISTS findings (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            pack_slug TEXT NOT NULL REFERENCES packs(slug) ON DELETE CASCADE,
            skill_id TEXT,
            file_path TEXT NOT NULL,
            line INTEGER NOT NULL DEFAULT 1,
            severity TEXT NOT NULL,
            rule_id TEXT NOT NULL,
            title TEXT NOT NULL,
            excerpt TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE IF NOT EXISTS pack_deps (
            pack_slug TEXT NOT NULL,
            requires_slug TEXT NOT NULL,
            kind TEXT NOT NULL,
            reason TEXT NOT NULL DEFAULT '',
            PRIMARY KEY (pack_slug, requires_slug, kind)
        );
        CREATE TABLE IF NOT EXISTS mounts (
            pack_slug TEXT NOT NULL REFERENCES packs(slug) ON DELETE CASCADE,
            agent_id TEXT NOT NULL,
            mounted_at TEXT NOT NULL,
            PRIMARY KEY (pack_slug, agent_id)
        );
        CREATE INDEX IF NOT EXISTS idx_skills_pack ON skills(pack_slug);
        CREATE INDEX IF NOT EXISTS idx_scripts_pack ON scripts(pack_slug);
        CREATE INDEX IF NOT EXISTS idx_findings_pack ON findings(pack_slug);
        CREATE INDEX IF NOT EXISTS idx_findings_skill ON findings(skill_id);
        CREATE INDEX IF NOT EXISTS idx_mounts_agent ON mounts(agent_id);
        CREATE INDEX IF NOT EXISTS idx_pack_deps_pack ON pack_deps(pack_slug);
        CREATE VIRTUAL TABLE IF NOT EXISTS packs_fts USING fts5(
            pack_slug UNINDEXED, name, summary, keywords, content, tokenize='trigram'
        );
        PRAGMA user_version = 1;
        "#,
    )
}

pub fn open_database(path: &Path) -> AppResult<Connection> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(path)?;
    conn.busy_timeout(std::time::Duration::from_millis(5000))?;
    let _: String = conn.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
    conn.pragma_update(None, "synchronous", 1)?;
    init_schema(&conn)?;
    Ok(conn)
}

pub fn meta_get(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM meta WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()?)
}

pub fn meta_set(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO meta(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn is_empty(conn: &Connection) -> AppResult<bool> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM packs", [], |row| row.get(0))?;
    Ok(count == 0)
}

pub fn get_fingerprints(conn: &Connection) -> AppResult<HashMap<String, String>> {
    let mut stmt = conn.prepare("SELECT slug, fingerprint FROM packs")?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<HashMap<_, _>, _>>()?;
    Ok(rows)
}

pub fn get_skill_mounts(
    conn: &Connection,
) -> AppResult<(HashMap<String, String>, HashSet<String>)> {
    let mut stmt = conn.prepare("SELECT id, mount FROM skills")?;
    let mut map = HashMap::new();
    let mut used = HashSet::new();
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (id, mount) = row?;
        used.insert(mount.clone());
        map.insert(id, mount);
    }
    Ok((map, used))
}

fn rebuild_fts_pack(conn: &Connection, slug: &str) -> AppResult<()> {
    conn.execute("DELETE FROM packs_fts WHERE pack_slug = ?1", params![slug])?;
    let pack: Option<(String, String, String)> = conn
        .query_row(
            "SELECT name, summary, category FROM packs WHERE slug = ?1",
            params![slug],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((name, summary, category)) = pack else {
        return Ok(());
    };
    let mut keywords = category.clone();
    let mut content = String::new();
    let mut stmt = conn.prepare(
        "SELECT name, description, rel_dir, mount, allowed_tools FROM skills WHERE pack_slug = ?1 ORDER BY rel_dir",
    )?;
    let rows = stmt.query_map(params![slug], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
        ))
    })?;
    for row in rows {
        let (skill_name, description, rel_dir, mount, tools) = row?;
        keywords.push(' ');
        keywords.push_str(&skill_name);
        keywords.push(' ');
        keywords.push_str(&rel_dir);
        keywords.push(' ');
        keywords.push_str(&mount);
        content.push_str(&skill_name);
        content.push('\n');
        content.push_str(&description);
        content.push('\n');
        content.push_str(&rel_dir);
        content.push('\n');
        if !tools.is_empty() {
            content.push_str(&tools);
            content.push('\n');
        }
    }
    conn.execute(
        "INSERT INTO packs_fts(pack_slug, name, summary, keywords, content) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![slug, name, summary, keywords, content],
    )?;
    Ok(())
}

pub fn rebuild_fts_all(conn: &Connection) -> AppResult<()> {
    let slugs: Vec<String> = {
        let mut stmt = conn.prepare("SELECT slug FROM packs")?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        rows
    };
    conn.execute("DELETE FROM packs_fts", [])?;
    for slug in slugs {
        rebuild_fts_pack(conn, &slug)?;
    }
    Ok(())
}

/// Persists a scan outcome: assigns mounts, upserts only updated packs, rebuilds FTS rows,
/// and prunes deleted packs on full scans (or when `disk_slugs` is provided).
pub fn apply_scan(
    conn: &mut Connection,
    outcome: &ScanOutcome,
    _full_mode: bool,
) -> AppResult<usize> {
    let (existing_mounts, used_mounts) = get_skill_mounts(conn)?;
    let mut packs: Vec<ScannedPack> = outcome.packs.clone();
    let warnings = assign_mounts(&mut packs, &existing_mounts, &used_mounts);
    for warning in warnings {
        eprintln!("[skillmanager] {warning}");
    }

    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let tx = conn.transaction()?;
    for pack in &packs {
        tx.execute(
            "INSERT INTO packs(
                slug, name, kind, category, summary, skill_count, file_count, char_count,
                risk_level, risk_score, fingerprint, scanned_at
             ) VALUES (?1, ?2, ?3, '未分类', '', ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(slug) DO UPDATE SET
                kind = excluded.kind,
                skill_count = excluded.skill_count,
                file_count = excluded.file_count,
                char_count = excluded.char_count,
                risk_level = excluded.risk_level,
                risk_score = excluded.risk_score,
                fingerprint = excluded.fingerprint,
                scanned_at = excluded.scanned_at",
            params![
                pack.slug,
                pack.name,
                pack.kind,
                pack.skills.len() as i64,
                pack.file_count as i64,
                pack.char_count as i64,
                pack.risk_level,
                pack.risk_score,
                pack.fingerprint,
                now,
            ],
        )?;
        tx.execute(
            "DELETE FROM skills WHERE pack_slug = ?1",
            params![pack.slug],
        )?;
        tx.execute(
            "DELETE FROM scripts WHERE pack_slug = ?1",
            params![pack.slug],
        )?;
        tx.execute(
            "DELETE FROM findings WHERE pack_slug = ?1",
            params![pack.slug],
        )?;

        {
            let mut stmt = tx.prepare(
                "INSERT INTO skills(
                    id, pack_slug, name, mount, rel_dir, dir_path, description, version, license,
                    allowed_tools, chars, files, hash, mtime, body, truncated, risk_level
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
            )?;
            for skill in &pack.skills {
                stmt.execute(params![
                    skill.id,
                    skill.pack_slug,
                    skill.name,
                    skill.mount,
                    skill.rel_dir,
                    skill.dir_path,
                    skill.description,
                    skill.version,
                    skill.license,
                    skill.allowed_tools,
                    skill.chars as i64,
                    skill.files as i64,
                    skill.hash,
                    skill.mtime,
                    skill.body,
                    i64::from(skill.truncated),
                    skill.risk_level,
                ])?;
            }
        }
        {
            let mut stmt = tx.prepare(
                "INSERT INTO scripts(pack_slug, skill_id, rel_path, ext, size, executable, shebang, risk_level)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            )?;
            for script in &pack.scripts {
                stmt.execute(params![
                    pack.slug,
                    script.skill_id,
                    script.rel_path,
                    script.ext,
                    script.size as i64,
                    i64::from(script.executable),
                    script.shebang,
                    script.risk_level,
                ])?;
            }
        }
        {
            let mut stmt = tx.prepare(
                "INSERT INTO findings(pack_slug, skill_id, file_path, line, severity, rule_id, title, excerpt)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            )?;
            for finding in &pack.findings {
                stmt.execute(params![
                    pack.slug,
                    finding.skill_id,
                    finding.file_path,
                    finding.line as i64,
                    finding.severity,
                    finding.rule_id,
                    finding.title,
                    finding.excerpt,
                ])?;
            }
        }
    }
    seed_manual_deps(&tx)?;

    // `disk_slugs` always lists every eligible directory currently on disk, even on
    // incremental scans, so packs deleted from vault/_packs are pruned in both modes.
    {
        let disk: HashSet<&str> = outcome.disk_slugs.iter().map(String::as_str).collect();
        let existing: Vec<String> = {
            let mut stmt = tx.prepare("SELECT slug FROM packs")?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            rows
        };
        for slug in existing {
            if !disk.contains(slug.as_str()) {
                tx.execute("DELETE FROM packs WHERE slug = ?1", params![slug])?;
            }
        }
    }
    tx.execute(
        "DELETE FROM packs_fts WHERE pack_slug NOT IN (SELECT slug FROM packs)",
        [],
    )?;
    for pack in &packs {
        rebuild_fts_pack(&tx, &pack.slug)?;
    }
    tx.execute(
        "INSERT INTO meta(key, value) VALUES ('last_scan_at', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![now],
    )?;
    tx.commit()?;
    let total: i64 = conn.query_row("SELECT COUNT(*) FROM skills", [], |row| row.get(0))?;
    Ok(total.max(0) as usize)
}

pub fn clear_workspace_data(conn: &mut Connection) -> AppResult<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM packs_fts", [])?;
    tx.execute("DELETE FROM pack_deps", [])?;
    tx.execute("DELETE FROM mounts", [])?;
    tx.execute("DELETE FROM packs", [])?;
    tx.execute("DELETE FROM meta WHERE key IN ('last_scan_at')", [])?;
    tx.commit()?;
    Ok(())
}

pub fn set_last_scan_at(conn: &Connection, value: &str) -> AppResult<()> {
    meta_set(conn, "last_scan_at", value)
}

fn mounts_map(conn: &Connection) -> AppResult<HashMap<String, Vec<String>>> {
    let mut stmt = conn.prepare("SELECT pack_slug, agent_id FROM mounts ORDER BY agent_id")?;
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (pack, agent) = row?;
        map.entry(pack).or_default().push(agent);
    }
    Ok(map)
}

pub fn agent_infos(conn: &Connection, agents: &[AgentDef]) -> AppResult<Vec<AgentInfo>> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT agent_id, COUNT(*) FROM mounts GROUP BY agent_id")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        for row in rows {
            let (agent, count) = row?;
            counts.insert(agent, count.max(0) as usize);
        }
    }
    Ok(agents
        .iter()
        .map(|agent| AgentInfo {
            id: agent.id.clone(),
            label: agent.label.clone(),
            path: agent.path.clone(),
            exists: agent.path_buf().is_dir(),
            count: counts.get(&agent.id).copied().unwrap_or(0),
        })
        .collect())
}

pub fn stats(conn: &Connection, agent_id: &str) -> AppResult<Stats> {
    let packs: i64 = conn.query_row("SELECT COUNT(*) FROM packs", [], |row| row.get(0))?;
    let skills: i64 = conn.query_row("SELECT COUNT(*) FROM skills", [], |row| row.get(0))?;
    let mounted: i64 = conn.query_row(
        "SELECT COUNT(*) FROM mounts WHERE agent_id = ?1",
        params![agent_id],
        |row| row.get(0),
    )?;
    let risk: i64 = conn.query_row(
        "SELECT COUNT(*) FROM packs WHERE risk_level <> 'none'",
        [],
        |row| row.get(0),
    )?;
    Ok(Stats {
        packs: packs.max(0) as usize,
        skills: skills.max(0) as usize,
        mounted_current: mounted.max(0) as usize,
        risk_packs: risk.max(0) as usize,
    })
}

pub fn category_counts(conn: &Connection) -> AppResult<Vec<CategoryCount>> {
    let mut stmt = conn.prepare(
        "SELECT category, COUNT(*) AS n FROM packs GROUP BY category ORDER BY n DESC, category COLLATE NOCASE",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok(CategoryCount {
                name: row.get(0)?,
                count: row.get::<_, i64>(1)?.max(0) as usize,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn push_query_params(
    trimmed: &str,
    use_fts: bool,
    pack_alias: &str,
    params: &mut Vec<Value>,
) -> String {
    if use_fts {
        params.push(Value::Text(quote_fts(trimmed)));
        format!("{pack_alias}.slug IN (SELECT pack_slug FROM packs_fts WHERE packs_fts MATCH ?)")
    } else {
        let like = format!("%{}%", escape_like(trimmed));
        for _ in 0..6 {
            params.push(Value::Text(like.clone()));
        }
        format!(
            "({alias}.name LIKE ? ESCAPE '\\' OR {alias}.summary LIKE ? ESCAPE '\\' OR {alias}.category LIKE ? ESCAPE '\\' \
              OR EXISTS (SELECT 1 FROM skills s WHERE s.pack_slug = {alias}.slug AND \
                (s.name LIKE ? ESCAPE '\\' OR s.description LIKE ? ESCAPE '\\' OR s.rel_dir LIKE ? ESCAPE '\\')))",
            alias = pack_alias
        )
    }
}

fn filter_condition(filter: &str, _alias: &str, enabled_expr: &str, risk_expr: &str) -> String {
    match filter {
        "enabled" => format!(" AND {enabled_expr}"),
        "risk" => format!(" AND {risk_expr}"),
        _ => String::new(),
    }
}

pub fn list_packs(
    conn: &Connection,
    q: &ListQuery,
    agents: &[AgentDef],
) -> AppResult<PackListResponse> {
    let agent_id = if q.agent_id.is_empty() {
        agents.first().map(|a| a.id.clone()).unwrap_or_default()
    } else {
        q.agent_id.clone()
    };
    let trimmed = q.query.trim();
    let use_fts = trimmed.chars().count() >= 3;
    let filter = match q.filter.as_str() {
        "enabled" | "risk" => q.filter.as_str(),
        _ => "all",
    };
    let category = q
        .category
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty() && *c != "all")
        .map(str::to_string);

    let fts_ranks: HashMap<String, f64> = if use_fts {
        let mut stmt = conn
            .prepare("SELECT pack_slug, bm25(packs_fts) FROM packs_fts WHERE packs_fts MATCH ?1")?;
        let rows = stmt.query_map(params![quote_fts(trimmed)], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        })?;
        rows.collect::<Result<HashMap<_, _>, _>>()?
    } else {
        HashMap::new()
    };

    let mut where_parts: Vec<String> = Vec::new();
    let mut params: Vec<Value> = vec![Value::Text(agent_id.clone())];
    if !trimmed.is_empty() {
        where_parts.push(push_query_params(trimmed, use_fts, "p", &mut params));
    }
    if let Some(cat) = &category {
        where_parts.push("p.category = ?".to_string());
        params.push(Value::Text(cat.clone()));
    }
    let base_where = if where_parts.is_empty() {
        "1=1".to_string()
    } else {
        where_parts.join(" AND ")
    };
    let from = "FROM packs p LEFT JOIN mounts m ON m.pack_slug = p.slug AND m.agent_id = ?";

    // Counts ignore the active filter tab but respect query + category.
    let (all_count, enabled_count, risk_count): (i64, i64, i64) = conn.query_row(
        &format!(
            "SELECT COUNT(*),
                    COALESCE(SUM(CASE WHEN m.pack_slug IS NOT NULL THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN p.risk_level <> 'none' THEN 1 ELSE 0 END), 0)
             {from} WHERE {base_where}"
        ),
        params_from_iter(params.iter()),
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;

    // Category facet ignores category selection, respects query + filter.
    let mut cat_where_parts: Vec<String> = Vec::new();
    let mut cat_params: Vec<Value> = vec![Value::Text(agent_id.clone())];
    if !trimmed.is_empty() {
        cat_where_parts.push(push_query_params(trimmed, use_fts, "p", &mut cat_params));
    }
    let cat_filter = filter_condition(
        filter,
        "p",
        "m.pack_slug IS NOT NULL",
        "p.risk_level <> 'none'",
    );
    let cat_base = if cat_where_parts.is_empty() {
        "1=1".to_string()
    } else {
        cat_where_parts.join(" AND ")
    };
    let categories: Vec<CategoryCount> = {
        let mut stmt = conn.prepare(&format!(
            "SELECT p.category, COUNT(*) AS n {from} WHERE {cat_base}{cat_filter} GROUP BY p.category ORDER BY n DESC, p.category COLLATE NOCASE"
        ))?;
        let rows = stmt.query_map(params_from_iter(cat_params.iter()), |row| {
            Ok(CategoryCount {
                name: row.get(0)?,
                count: row.get::<_, i64>(1)?.max(0) as usize,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };

    let item_filter = filter_condition(
        filter,
        "p",
        "m.pack_slug IS NOT NULL",
        "p.risk_level <> 'none'",
    );
    let item_params = params;
    let sql = format!(
        "SELECT p.slug, p.name, p.kind, p.category, p.summary, p.skill_count, p.version, p.license,
                p.risk_level, p.risk_score, (m.pack_slug IS NOT NULL)
         {from} WHERE {base_where}{item_filter}"
    );
    let mounted = mounts_map(conn)?;
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(item_params.iter()), |row: &Row<'_>| {
        let slug: String = row.get(0)?;
        let agent_list = mounted.get(&slug).cloned().unwrap_or_default();
        Ok(PackListItem {
            slug,
            name: row.get(1)?,
            kind: row.get(2)?,
            category: row.get(3)?,
            summary: row.get(4)?,
            skill_count: row.get::<_, i64>(5)?.max(0) as usize,
            version: row.get(6)?,
            license: row.get(7)?,
            risk_level: row.get(8)?,
            risk_score: row.get(9)?,
            mounted_agents: agent_list,
            enabled: row.get::<_, i64>(10)? != 0,
        })
    })?;
    let mut items = rows.collect::<Result<Vec<_>, _>>()?;
    if use_fts {
        items.sort_by(|a, b| {
            let ra = fts_ranks.get(&a.slug).copied().unwrap_or(f64::MAX);
            let rb = fts_ranks.get(&b.slug).copied().unwrap_or(f64::MAX);
            ra.partial_cmp(&rb)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
    } else {
        items.sort_by_key(|item| item.name.to_lowercase());
    }
    let total = items.len();
    Ok(PackListResponse {
        items,
        total,
        counts: FilterCounts {
            all: all_count.max(0) as usize,
            enabled: enabled_count.max(0) as usize,
            risk: risk_count.max(0) as usize,
        },
        categories,
    })
}

pub fn list_skills(
    conn: &Connection,
    q: &ListQuery,
    agents: &[AgentDef],
) -> AppResult<SkillListResponse> {
    let agent_id = if q.agent_id.is_empty() {
        agents.first().map(|a| a.id.clone()).unwrap_or_default()
    } else {
        q.agent_id.clone()
    };
    let trimmed = q.query.trim();
    let use_fts = trimmed.chars().count() >= 3;
    let filter = match q.filter.as_str() {
        "enabled" | "risk" => q.filter.as_str(),
        _ => "all",
    };
    let category = q
        .category
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty() && *c != "all");

    let mut params: Vec<Value> = vec![Value::Text(agent_id)];
    let mut where_parts: Vec<String> = Vec::new();
    if !trimmed.is_empty() {
        if use_fts {
            params.push(Value::Text(quote_fts(trimmed)));
            where_parts.push(
                "s.pack_slug IN (SELECT pack_slug FROM packs_fts WHERE packs_fts MATCH ?)"
                    .to_string(),
            );
        } else {
            let like = format!("%{}%", escape_like(trimmed));
            for _ in 0..5 {
                params.push(Value::Text(like.clone()));
            }
            where_parts.push(
                "(s.name LIKE ? ESCAPE '\\' OR s.description LIKE ? ESCAPE '\\' OR s.rel_dir LIKE ? ESCAPE '\\' OR p.name LIKE ? ESCAPE '\\' OR p.summary LIKE ? ESCAPE '\\')"
                    .to_string(),
            );
        }
    }
    if let Some(cat) = category {
        params.push(Value::Text(cat.to_string()));
        where_parts.push("p.category = ?".to_string());
    }
    let base = if where_parts.is_empty() {
        "1=1".to_string()
    } else {
        where_parts.join(" AND ")
    };
    let filter_sql = filter_condition(
        filter,
        "p",
        "m.pack_slug IS NOT NULL",
        "s.risk_level <> 'none'",
    );
    let sql = format!(
        "SELECT s.id, s.pack_slug, p.name, s.name, s.mount, s.rel_dir, s.description, s.chars,
                s.files, s.risk_level, p.category, (m.pack_slug IS NOT NULL)
         FROM skills s
         JOIN packs p ON p.slug = s.pack_slug
         LEFT JOIN mounts m ON m.pack_slug = s.pack_slug AND m.agent_id = ?
         WHERE {base}{filter_sql}
         ORDER BY p.name COLLATE NOCASE, s.rel_dir COLLATE NOCASE"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(params.iter()), |row| {
        Ok(SkillListItem {
            id: row.get(0)?,
            pack_slug: row.get(1)?,
            pack_name: row.get(2)?,
            name: row.get(3)?,
            mount: row.get(4)?,
            rel_dir: row.get(5)?,
            description: row.get(6)?,
            chars: row.get::<_, i64>(7)?.max(0) as usize,
            files: row.get::<_, i64>(8)?.max(0) as usize,
            risk_level: row.get(9)?,
            category: row.get(10)?,
            enabled: row.get::<_, i64>(11)? != 0,
        })
    })?;
    let items = rows.collect::<Result<Vec<_>, _>>()?;
    let total = items.len();
    Ok(SkillListResponse { items, total })
}

const SEVERITY_ORDER_SQL: &str = "CASE risk_level WHEN 'critical' THEN 5 WHEN 'high' THEN 4 WHEN 'medium' THEN 3 WHEN 'low' THEN 2 WHEN 'info' THEN 1 ELSE 0 END";

fn row_to_finding(row: &Row<'_>) -> rusqlite::Result<Finding> {
    Ok(Finding {
        skill_id: row.get(0)?,
        file_path: row.get(1)?,
        line: row.get::<_, i64>(2)?.max(1) as usize,
        severity: row.get(3)?,
        rule_id: row.get(4)?,
        title: row.get(5)?,
        excerpt: row.get(6)?,
    })
}

pub fn get_pack_detail(
    conn: &Connection,
    slug: &str,
    agent_id: &str,
    agents: &[AgentDef],
) -> AppResult<PackDetail> {
    let pack = conn
        .query_row(
            "SELECT slug, name, kind, category, summary, summary_source, summary_updated_at,
                    description, version, license, repo, url, owner, repo_slug, branch, subpath,
                    ready, avail, skill_count, file_count, char_count, risk_level, risk_score, scanned_at
             FROM packs WHERE slug = ?1",
            params![slug],
            |row| {
                Ok(PackDetailPack {
                    slug: row.get(0)?,
                    name: row.get(1)?,
                    kind: row.get(2)?,
                    category: row.get(3)?,
                    summary: row.get(4)?,
                    summary_source: row.get(5)?,
                    summary_updated_at: row.get(6)?,
                    description: row.get(7)?,
                    version: row.get(8)?,
                    license: row.get(9)?,
                    repo: row.get(10)?,
                    url: row.get(11)?,
                    owner: row.get(12)?,
                    repo_slug: row.get(13)?,
                    branch: row.get(14)?,
                    subpath: row.get(15)?,
                    ready: row.get(16)?,
                    avail: row.get(17)?,
                    skill_count: row.get::<_, i64>(18)?.max(0) as usize,
                    file_count: row.get::<_, i64>(19)?.max(0) as usize,
                    char_count: row.get::<_, i64>(20)?.max(0) as usize,
                    risk_level: row.get(21)?,
                    risk_score: row.get(22)?,
                    scanned_at: row.get(23)?,
                })
            },
        )
        .optional()?
        .ok_or_else(|| AppError::not_found(format!("未找到技能包：{slug}")))?;

    let mounted_for_agent = is_mounted(conn, slug, agent_id)?;
    let agent_states: Vec<PackAgentState> = agents
        .iter()
        .map(|agent| PackAgentState {
            id: agent.id.clone(),
            label: agent.label.clone(),
            path: agent.path.clone(),
            exists: agent.path_buf().is_dir(),
            enabled: if agent.id == agent_id {
                mounted_for_agent
            } else {
                is_mounted(conn, slug, &agent.id).unwrap_or(false)
            },
        })
        .collect();

    let dependencies: Vec<DependencyItem> = {
        let mut stmt = conn.prepare(
            "SELECT d.requires_slug, p.name, d.kind, d.reason,
                    EXISTS(SELECT 1 FROM mounts m WHERE m.pack_slug = d.requires_slug AND m.agent_id = ?1)
             FROM pack_deps d JOIN packs p ON p.slug = d.requires_slug
             WHERE d.pack_slug = ?2
             ORDER BY CASE d.kind WHEN 'hard' THEN 0 ELSE 1 END, p.name COLLATE NOCASE",
        )?;
        let rows = stmt.query_map(params![agent_id, slug], |row| {
            Ok(DependencyItem {
                slug: row.get(0)?,
                name: row.get(1)?,
                kind: row.get(2)?,
                reason: row.get(3)?,
                enabled: row.get::<_, i64>(4)? != 0,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };

    let skills: Vec<SkillSummary> = {
        let mut stmt = conn.prepare(
            "SELECT id, name, mount, rel_dir, description, version, license, allowed_tools, chars, files, risk_level
             FROM skills WHERE pack_slug = ?1 ORDER BY rel_dir COLLATE NOCASE",
        )?;
        let rows = stmt.query_map(params![slug], |row| {
            Ok(SkillSummary {
                id: row.get(0)?,
                name: row.get(1)?,
                mount: row.get(2)?,
                rel_dir: row.get(3)?,
                description: row.get(4)?,
                version: row.get(5)?,
                license: row.get(6)?,
                allowed_tools: row.get(7)?,
                chars: row.get::<_, i64>(8)?.max(0) as usize,
                files: row.get::<_, i64>(9)?.max(0) as usize,
                risk_level: row.get(10)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };

    let script_total: i64 = conn.query_row(
        "SELECT COUNT(*) FROM scripts WHERE pack_slug = ?1",
        params![slug],
        |row| row.get(0),
    )?;
    let scripts: Vec<ScriptItem> = {
        let sql = format!(
            "SELECT skill_id, rel_path, ext, size, executable, shebang, risk_level
             FROM scripts WHERE pack_slug = ?1 ORDER BY {SEVERITY_ORDER_SQL} DESC, rel_path COLLATE NOCASE LIMIT 500"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params![slug], |row| {
            Ok(ScriptItem {
                skill_id: row.get(0)?,
                rel_path: row.get(1)?,
                ext: row.get(2)?,
                size: row.get::<_, i64>(3)?.max(0) as u64,
                executable: row.get::<_, i64>(4)? != 0,
                shebang: row.get(5)?,
                risk_level: row.get(6)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };

    let finding_total: i64 = conn.query_row(
        "SELECT COUNT(*) FROM findings WHERE pack_slug = ?1",
        params![slug],
        |row| row.get(0),
    )?;
    let mut finding_counts = FindingCounts::default();
    {
        let mut stmt = conn.prepare(
            "SELECT severity, COUNT(*) FROM findings WHERE pack_slug = ?1 GROUP BY severity",
        )?;
        let rows = stmt.query_map(params![slug], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        for row in rows {
            let (severity, count) = row?;
            let count = count.max(0) as usize;
            match severity.as_str() {
                "critical" => finding_counts.critical = count,
                "high" => finding_counts.high = count,
                "medium" => finding_counts.medium = count,
                "low" => finding_counts.low = count,
                "info" => finding_counts.info = count,
                _ => {}
            }
        }
    }
    let findings: Vec<Finding> = {
        let sql = "SELECT skill_id, file_path, line, severity, rule_id, title, excerpt
             FROM findings WHERE pack_slug = ?1
             ORDER BY CASE severity WHEN 'critical' THEN 5 WHEN 'high' THEN 4 WHEN 'medium' THEN 3 WHEN 'low' THEN 2 WHEN 'info' THEN 1 ELSE 0 END DESC,
                      file_path COLLATE NOCASE, line, rule_id
             LIMIT 200";
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt.query_map(params![slug], row_to_finding)?;
        rows.collect::<Result<Vec<_>, _>>()?
    };

    Ok(PackDetail {
        pack,
        agents: agent_states,
        dependencies,
        skills,
        scripts,
        scripts_truncated: scripts_len(script_total, 500),
        script_total: script_total.max(0) as usize,
        findings,
        findings_truncated: findings_len(finding_total, 200),
        finding_total: finding_total.max(0) as usize,
        finding_counts,
    })
}

fn scripts_len(total: i64, cap: usize) -> bool {
    total.max(0) as usize > cap
}
fn findings_len(total: i64, cap: usize) -> bool {
    total.max(0) as usize > cap
}

pub fn get_skill_document(conn: &Connection, skill_id: &str) -> AppResult<SkillDocument> {
    let doc = conn
        .query_row(
            "SELECT id, pack_slug, name, mount, rel_dir, description, version, license,
                    allowed_tools, chars, files, hash, body, truncated, risk_level
             FROM skills WHERE id = ?1",
            params![skill_id],
            |row| {
                let body: String = row.get(12)?;
                let headings = extract_headings(&body);
                Ok(SkillDocument {
                    id: row.get(0)?,
                    pack_slug: row.get(1)?,
                    name: row.get(2)?,
                    mount: row.get(3)?,
                    rel_dir: row.get(4)?,
                    frontmatter: Frontmatter {
                        name: row.get(2)?,
                        description: row.get(5)?,
                        version: row.get(6)?,
                        license: row.get(7)?,
                        allowed_tools: row.get(8)?,
                    },
                    headings,
                    body,
                    truncated: row.get::<_, i64>(13)? != 0,
                    chars: row.get::<_, i64>(9)?.max(0) as usize,
                    files: row.get::<_, i64>(10)?.max(0) as usize,
                    hash: row.get(11)?,
                    risk_level: row.get(14)?,
                    findings: Vec::new(),
                })
            },
        )
        .optional()?
        .ok_or_else(|| AppError::not_found(format!("未找到技能：{skill_id}")))?;
    let mut stmt = conn.prepare(
        "SELECT skill_id, file_path, line, severity, rule_id, title, excerpt
         FROM findings WHERE skill_id = ?1
         ORDER BY CASE severity WHEN 'critical' THEN 5 WHEN 'high' THEN 4 WHEN 'medium' THEN 3 WHEN 'low' THEN 2 WHEN 'info' THEN 1 ELSE 0 END DESC,
                  file_path COLLATE NOCASE, line
         LIMIT 100",
    )?;
    let findings = stmt
        .query_map(params![skill_id], row_to_finding)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SkillDocument { findings, ..doc })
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

pub fn update_summary(
    conn: &mut Connection,
    slug: &str,
    summary: &str,
) -> AppResult<SummaryResult> {
    let trimmed = summary.trim();
    if trimmed.chars().count() > 2000 {
        return Err(AppError::invalid("中文概述最多 2000 个字符"));
    }
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let updated = conn.execute(
        "UPDATE packs SET summary = ?1, summary_source = 'manual', summary_updated_at = ?2 WHERE slug = ?3",
        params![trimmed, now, slug],
    )?;
    if updated == 0 {
        return Err(AppError::not_found(format!("未找到技能包：{slug}")));
    }
    rebuild_fts_pack(conn, slug)?;
    Ok(SummaryResult {
        slug: slug.to_string(),
        summary: trimmed.to_string(),
        summary_source: "manual".to_string(),
        summary_updated_at: now,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::scan_packs;

    fn fixture() -> (tempfile::TempDir, Connection, Vec<AgentDef>) {
        let tmp = tempfile::tempdir().unwrap();
        let packs = tmp.path().join("vault").join("_packs");
        for (slug, name, body, script) in [
            (
                "docx",
                "docx",
                "# 文档处理\n用于生成 Word 文档",
                Some("print('hi')"),
            ),
            ("pdf", "pdf", "# PDF 工具\n拆分与合并 PDF 文件", None),
            (
                "weird",
                "weird",
                "# Weird\nThis one has a risky script",
                Some("#!/usr/bin/env python3\neval(x)\n"),
            ),
        ] {
            let dir = packs.join(slug).join("skills").join("main");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: 测试描述 {name}\nversion: 1.0.0\nlicense: MIT\n---\n\n{body}\n"),
            )
            .unwrap();
            if let Some(code) = script {
                std::fs::write(dir.join("run.py"), code).unwrap();
            }
        }
        let outcome = scan_packs(&packs, &HashMap::new(), true, |_| {}).unwrap();
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        apply_scan(&mut conn, &outcome, true).unwrap();
        conn.execute(
            "UPDATE packs SET category = '文档与办公', summary = '处理办公文档' WHERE slug IN ('docx','pdf')",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE packs SET summary = '拆分与合并 PDF 文件专用' WHERE slug = 'pdf'",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE packs SET category = '工程与开发流程' WHERE slug = 'weird'",
            [],
        )
        .unwrap();
        rebuild_fts_all(&conn).unwrap();
        let agents = vec![AgentDef {
            id: "claude".into(),
            label: "Claude Code".into(),
            path: tmp
                .path()
                .join("agents-claude")
                .to_string_lossy()
                .to_string(),
        }];
        (tmp, conn, agents)
    }

    #[test]
    fn list_packs_search_filter_and_counts() {
        let (_tmp, conn, agents) = fixture();
        let base = ListQuery {
            agent_id: "claude".into(),
            ..Default::default()
        };
        let all = list_packs(&conn, &base, &agents).unwrap();
        assert_eq!(all.total, 3);
        assert_eq!(all.counts.all, 3);
        assert_eq!(all.counts.risk, 1);
        assert_eq!(all.items[0].name, "docx");

        // Chinese substring via trigram FTS (>= 3 chars).
        let fts = ListQuery {
            query: "拆分与合并".into(),
            agent_id: "claude".into(),
            ..Default::default()
        };
        let found = list_packs(&conn, &fts, &agents).unwrap();
        assert_eq!(found.total, 1);
        assert_eq!(found.items[0].slug, "pdf");

        // Short queries fall back to LIKE.
        let short = ListQuery {
            query: "PDF".into(),
            agent_id: "claude".into(),
            ..Default::default()
        };
        assert_eq!(list_packs(&conn, &short, &agents).unwrap().total, 1);

        // Risk filter and category filter.
        let risky = ListQuery {
            filter: "risk".into(),
            agent_id: "claude".into(),
            ..Default::default()
        };
        let found = list_packs(&conn, &risky, &agents).unwrap();
        assert_eq!(found.total, 1);
        assert_eq!(found.items[0].slug, "weird");
        let cat = ListQuery {
            category: Some("文档与办公".into()),
            agent_id: "claude".into(),
            ..Default::default()
        };
        let found = list_packs(&conn, &cat, &agents).unwrap();
        assert_eq!(found.total, 2);
        assert_eq!(found.categories.len(), 2);
    }

    #[test]
    fn like_wildcards_are_escaped() {
        let (_tmp, conn, agents) = fixture();
        let q = ListQuery {
            query: "100%".into(),
            agent_id: "claude".into(),
            ..Default::default()
        };
        assert_eq!(list_packs(&conn, &q, &agents).unwrap().total, 0);
    }

    #[test]
    fn list_skills_returns_all_and_filters() {
        let (_tmp, conn, agents) = fixture();
        let q = ListQuery {
            agent_id: "claude".into(),
            ..Default::default()
        };
        let res = list_skills(&conn, &q, &agents).unwrap();
        assert_eq!(res.total, 3);
        let risk = ListQuery {
            filter: "risk".into(),
            agent_id: "claude".into(),
            ..Default::default()
        };
        assert_eq!(list_skills(&conn, &risk, &agents).unwrap().total, 1);
    }

    #[test]
    fn detail_returns_skills_scripts_findings_and_caps() {
        let (_tmp, conn, agents) = fixture();
        let detail = get_pack_detail(&conn, "weird", "claude", &agents).unwrap();
        assert_eq!(detail.pack.slug, "weird");
        assert_eq!(detail.skills.len(), 1);
        assert_eq!(detail.scripts.len(), 1);
        assert!(detail.scripts[0].executable);
        assert_eq!(detail.finding_counts.high, 1);
        assert_eq!(detail.finding_total, 1);
        assert!(!detail.findings_truncated);
        let err = get_pack_detail(&conn, "missing", "claude", &agents).unwrap_err();
        assert_eq!(err.code, crate::error::codes::NOT_FOUND);
    }

    #[test]
    fn skill_document_contains_body_and_headings() {
        let (_tmp, conn, _agents) = fixture();
        let doc = get_skill_document(&conn, "docx/skills/main").unwrap();
        assert_eq!(doc.frontmatter.name, "docx");
        assert_eq!(doc.frontmatter.license, "MIT");
        assert!(doc.body.contains("# 文档处理"));
        assert_eq!(doc.headings[0].text, "文档处理");
    }

    #[test]
    fn summary_update_validates_and_reindexes() {
        let (_tmp, mut conn, agents) = fixture();
        let updated = update_summary(&mut conn, "docx", "  新的中文概述  ").unwrap();
        assert_eq!(updated.summary, "新的中文概述");
        assert_eq!(updated.summary_source, "manual");
        let too_long = "字".repeat(2001);
        assert_eq!(
            update_summary(&mut conn, "docx", &too_long)
                .unwrap_err()
                .code,
            crate::error::codes::INVALID_ARGUMENT
        );
        let q = ListQuery {
            query: "新的中文概述".into(),
            agent_id: "claude".into(),
            ..Default::default()
        };
        let found = list_packs(&conn, &q, &agents).unwrap();
        assert_eq!(found.total, 1);
        assert_eq!(found.items[0].slug, "docx");
    }

    #[test]
    fn incremental_scan_prunes_pack_deleted_from_disk() {
        let (tmp, mut conn, agents) = fixture();
        let packs = tmp.path().join("vault").join("_packs");
        let fps = get_fingerprints(&conn).unwrap();
        std::fs::remove_dir_all(packs.join("pdf")).unwrap();
        let outcome = scan_packs(&packs, &fps, false, |_| {}).unwrap();
        assert_eq!(outcome.updated_packs, 0, "remaining packs are unchanged");
        apply_scan(&mut conn, &outcome, false).unwrap();
        assert_eq!(stats(&conn, "claude").unwrap().packs, 2);
        let err = get_pack_detail(&conn, "pdf", "claude", &agents).unwrap_err();
        assert_eq!(err.code, crate::error::codes::NOT_FOUND);
        let q = ListQuery {
            agent_id: "claude".into(),
            ..Default::default()
        };
        assert_eq!(list_packs(&conn, &q, &agents).unwrap().total, 2);
    }
}
