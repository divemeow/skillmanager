use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};

use crate::agents::AgentDef;
use crate::classify::{self, classify, encode_tag_list, parse_tag_list, sanitize_tags};
use crate::deps::seed_manual_deps;
use crate::error::{AppError, AppResult};
use crate::frontmatter::extract_headings;
use crate::models::{
    AgentInfo, CategoryCount, DependencyItem, FilterCounts, Finding, FindingCounts, Frontmatter,
    ListQuery, MetadataImportFailure, MetadataImportResult, PackAgentState, PackDetail,
    PackDetailPack, PackListItem, PackListResponse, Prefs, ScriptItem, SkillDocument,
    SkillListItem, SkillListResponse, SkillMetadataImportEntry, SkillProfileInput,
    SkillProfileResult, SkillSummary, SkillSummaryResult, SkillUpdateInfo, Stats, SummaryResult,
};
use crate::paths::{escape_like, quote_fts};
use crate::scanner::{assign_mounts, ScanOutcome, ScannedPack};
use crate::sources::{normalize_branch_subpath, resolve_source_fields};

pub const SCHEMA_VERSION: i64 = 5;
pub const MAX_SKILL_SUMMARY_CHARS: usize = 200;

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
            category TEXT NOT NULL DEFAULT '效率方法',
            category_source TEXT NOT NULL DEFAULT 'auto',
            summary TEXT NOT NULL DEFAULT '',
            summary_source TEXT NOT NULL DEFAULT '',
            summary_updated_at TEXT,
            description TEXT NOT NULL DEFAULT '',
            version TEXT NOT NULL DEFAULT '',
            license TEXT NOT NULL DEFAULT '',
            kind_source TEXT NOT NULL DEFAULT 'auto',
            repo TEXT NOT NULL DEFAULT '',
            url TEXT NOT NULL DEFAULT '',
            owner TEXT NOT NULL DEFAULT '',
            repo_slug TEXT NOT NULL DEFAULT '',
            branch TEXT NOT NULL DEFAULT '',
            subpath TEXT NOT NULL DEFAULT '',
            ready TEXT NOT NULL DEFAULT '',
            avail TEXT NOT NULL DEFAULT '',
            suitable_agents TEXT NOT NULL DEFAULT '[]',
            suitable_models TEXT NOT NULL DEFAULT '[]',
            profile_source TEXT NOT NULL DEFAULT 'auto',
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
            source TEXT NOT NULL DEFAULT 'legacy',
            PRIMARY KEY (pack_slug, requires_slug, kind)
        );
        CREATE TABLE IF NOT EXISTS mounts (
            pack_slug TEXT NOT NULL REFERENCES packs(slug) ON DELETE CASCADE,
            agent_id TEXT NOT NULL,
            mounted_at TEXT NOT NULL,
            PRIMARY KEY (pack_slug, agent_id)
        );
        CREATE TABLE IF NOT EXISTS pack_updates (
            pack_slug TEXT PRIMARY KEY,
            remote_ref TEXT NOT NULL DEFAULT '',
            remote_sha TEXT NOT NULL DEFAULT '',
            checked_at TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT '',
            message TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE IF NOT EXISTS skill_summaries (
            pack_slug TEXT NOT NULL,
            rel_dir TEXT NOT NULL,
            summary TEXT NOT NULL DEFAULT '',
            source TEXT NOT NULL DEFAULT 'manual',
            updated_at TEXT,
            PRIMARY KEY (pack_slug, rel_dir)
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
        "#,
    )?;
    // Do not bump user_version here: migrate_schema must still see V1 databases
    // created by CREATE TABLE IF NOT EXISTS and add the V1.1 columns in place.
    migrate_schema(conn)
}

fn table_has_column(conn: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name == column {
            return Ok(true);
        }
    }
    Ok(false)
}

fn add_column_if_missing(
    conn: &Connection,
    table: &str,
    column: &str,
    ddl: &str,
) -> rusqlite::Result<()> {
    if !table_has_column(conn, table, column)? {
        conn.execute(
            &format!("ALTER TABLE {table} ADD COLUMN {column} {ddl}"),
            [],
        )?;
    }
    Ok(())
}

/// Upgrades older indexes in place: adds profile columns, dependency source and
/// pack_updates, reclassifies auto categories, and backfills empty pack metadata
/// from the root/first SKILL.md rows captured by the scanner.
pub fn migrate_schema(conn: &Connection) -> rusqlite::Result<()> {
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap_or(0);
    if version >= SCHEMA_VERSION {
        return Ok(());
    }
    add_column_if_missing(
        conn,
        "packs",
        "category_source",
        "TEXT NOT NULL DEFAULT 'auto'",
    )?;
    add_column_if_missing(
        conn,
        "packs",
        "suitable_agents",
        "TEXT NOT NULL DEFAULT '[]'",
    )?;
    add_column_if_missing(
        conn,
        "packs",
        "suitable_models",
        "TEXT NOT NULL DEFAULT '[]'",
    )?;
    add_column_if_missing(
        conn,
        "packs",
        "profile_source",
        "TEXT NOT NULL DEFAULT 'auto'",
    )?;
    add_column_if_missing(
        conn,
        "pack_deps",
        "source",
        "TEXT NOT NULL DEFAULT 'legacy'",
    )?;
    add_column_if_missing(conn, "packs", "kind_source", "TEXT NOT NULL DEFAULT 'auto'")?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS pack_updates (
            pack_slug TEXT PRIMARY KEY,
            remote_ref TEXT NOT NULL DEFAULT '',
            remote_sha TEXT NOT NULL DEFAULT '',
            checked_at TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT '',
            message TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE IF NOT EXISTS skill_summaries (
            pack_slug TEXT NOT NULL,
            rel_dir TEXT NOT NULL,
            summary TEXT NOT NULL DEFAULT '',
            source TEXT NOT NULL DEFAULT 'manual',
            updated_at TEXT,
            PRIMARY KEY (pack_slug, rel_dir)
        );",
    )?;

    // Reclassify all existing rows with the new taxonomy; legacy V1.0 did not
    // track manual overrides, so every row starts as automatic.
    let rows: Vec<(String, String, String, String)> = {
        let mut stmt = conn.prepare("SELECT slug, name, summary, description FROM packs")?;
        let mapped = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?;
        mapped.collect::<Result<Vec<_>, _>>()?
    };
    for (slug, name, summary, description) in rows {
        let category = classify(&slug, &name, &summary, &description);
        let (agents, models) =
            classify::analyze_suitability(&slug, &name, &summary, &description, "");
        conn.execute(
            "UPDATE packs SET category = ?1, category_source = 'auto',
                suitable_agents = ?2, suitable_models = ?3, profile_source = 'auto'
             WHERE slug = ?4",
            params![
                category,
                encode_tag_list(&agents),
                encode_tag_list(&models),
                slug
            ],
        )?;
    }
    // V1.2: backfill empty pack metadata from root/first SKILL.md frontmatter.
    conn.execute_batch(
        "UPDATE packs SET
            description = CASE WHEN TRIM(description) = '' THEN COALESCE(
                (SELECT s.description FROM skills s WHERE s.pack_slug = packs.slug
                 ORDER BY CASE WHEN s.rel_dir = '.' THEN 0 ELSE 1 END, s.rel_dir LIMIT 1), ''
            ) ELSE description END,
            version = CASE WHEN TRIM(version) = '' THEN COALESCE(
                (SELECT s.version FROM skills s WHERE s.pack_slug = packs.slug
                 ORDER BY CASE WHEN s.rel_dir = '.' THEN 0 ELSE 1 END, s.rel_dir LIMIT 1), ''
            ) ELSE version END,
            license = CASE WHEN TRIM(license) = '' THEN COALESCE(
                (SELECT s.license FROM skills s WHERE s.pack_slug = packs.slug
                 ORDER BY CASE WHEN s.rel_dir = '.' THEN 0 ELSE 1 END, s.rel_dir LIMIT 1), ''
            ) ELSE license END;",
    )?;
    // V1.3: derive skill vs bundle from the SKILL.md count for auto-typed rows.
    conn.execute_batch(
        "UPDATE packs SET kind = CASE
            WHEN slug = '_companions' THEN 'companion'
            WHEN skill_count = 1 THEN 'skill'
            ELSE 'bundle' END
         WHERE kind_source = 'auto';",
    )?;
    conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    Ok(())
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

pub fn validate_update_repo(repo: &str) -> AppResult<()> {
    let trimmed = repo.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    let Some((owner, name)) = trimmed.split_once('/') else {
        return Err(AppError::invalid("更新源仓库格式应为 owner/repo"));
    };
    let valid_part = |part: &str| {
        !part.is_empty()
            && part.len() <= 100
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    if !valid_part(owner) || !valid_part(name) || name.contains('/') {
        return Err(AppError::invalid("更新源仓库格式应为 owner/repo"));
    }
    Ok(())
}

pub fn load_prefs(conn: &Connection, agents: &[AgentDef]) -> AppResult<Prefs> {
    let mut prefs = meta_get(conn, "prefs")?
        .and_then(|raw| serde_json::from_str::<Prefs>(&raw).ok())
        .unwrap_or_else(|| Prefs::default_for(agents));
    if let Ok(Some(last)) = meta_get(conn, "last_update_check_at") {
        prefs.last_update_check_at = Some(last);
    }
    if let Ok(Some(last)) = meta_get(conn, "last_skill_scan_at") {
        prefs.last_skill_scan_at = Some(last);
    }
    Ok(sanitize_prefs(prefs, agents))
}

pub fn sanitize_prefs(mut prefs: Prefs, agents: &[AgentDef]) -> Prefs {
    let all_ids: Vec<String> = agents.iter().map(|a| a.id.clone()).collect();
    let mut visible: Vec<String> = Vec::new();
    for id in prefs.visible_agents.drain(..) {
        if all_ids.contains(&id) && !visible.contains(&id) {
            visible.push(id);
        }
    }
    if visible.is_empty() {
        visible = Prefs::default_for(agents).visible_agents;
    }
    let mut selected: Vec<String> = Vec::new();
    for id in prefs.selected_agents.drain(..) {
        if visible.contains(&id) && !selected.contains(&id) {
            selected.push(id);
        }
    }
    if selected.is_empty() {
        if let Some(first) = visible.first() {
            selected.push(first.clone());
        }
    }
    prefs.visible_agents = visible;
    prefs.selected_agents = selected;
    if !matches!(prefs.theme.as_str(), "light" | "dark" | "system") {
        prefs.theme = "system".to_string();
    }
    prefs.auto_check_interval_days = prefs.auto_check_interval_days.clamp(1, 365);
    prefs.update_repo = prefs.update_repo.trim().to_string();
    prefs
}

pub fn save_prefs(conn: &Connection, prefs: &Prefs, agents: &[AgentDef]) -> AppResult<Prefs> {
    let mut clean = sanitize_prefs(prefs.clone(), agents);
    let mut stored = clean.clone();
    stored.last_update_check_at = None;
    stored.last_skill_scan_at = None;
    meta_set(conn, "prefs", &serde_json::to_string(&stored)?)?;
    if let Some(last) = &clean.last_update_check_at {
        meta_set(conn, "last_update_check_at", last)?;
    }
    if let Some(last) = &clean.last_skill_scan_at {
        meta_set(conn, "last_skill_scan_at", last)?;
    }
    // derive from DB to keep both sources consistent
    clean.last_update_check_at = meta_get(conn, "last_update_check_at")?;
    clean.last_skill_scan_at = meta_get(conn, "last_skill_scan_at")?;
    Ok(clean)
}

/// Timestamp (local `YYYY-MM-DD HH:MM:SS`) recorded when a skill-update scan task finishes.
pub fn set_last_skill_scan_at(conn: &Connection, value: &str) -> AppResult<()> {
    meta_set(conn, "last_skill_scan_at", value)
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

pub(crate) fn rebuild_fts_pack(conn: &Connection, slug: &str) -> AppResult<()> {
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
/// and prunes packs deleted from disk.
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
        let root_skill = pack.skills.iter().find(|skill| skill.rel_dir == ".");
        let initial_description = root_skill
            .map(|skill| skill.description.clone())
            .unwrap_or_default();
        let initial_version = root_skill
            .map(|skill| skill.version.clone())
            .unwrap_or_default();
        let initial_license = root_skill
            .map(|skill| skill.license.clone())
            .unwrap_or_default();
        let existing: Option<(String, String, String, String, String)> = tx
            .query_row(
                "SELECT name, summary, description, category_source, profile_source FROM packs WHERE slug = ?1",
                params![pack.slug],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .optional()?;
        let (name, summary, description, category_source, profile_source) =
            existing.clone().unwrap_or_else(|| {
                let initial_name = if pack.name.trim().is_empty() {
                    pack.slug.clone()
                } else {
                    pack.name.clone()
                };
                (
                    initial_name,
                    String::new(),
                    initial_description.clone(),
                    "auto".to_string(),
                    "auto".to_string(),
                )
            });
        let _ = (&summary, &description, &category_source, &profile_source);
        let skill_text = pack
            .skills
            .iter()
            .take(80)
            .map(|skill| format!("{} {}", skill.name, skill.description))
            .collect::<Vec<_>>()
            .join(" ");
        let body_sample = pack
            .skills
            .iter()
            .take(3)
            .map(|skill| skill.body.chars().take(1500).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        let auto_category = classify(
            &pack.slug,
            &name,
            &summary,
            &format!("{description} {skill_text}"),
        );
        let (auto_agents, auto_models) = classify::analyze_suitability(
            &pack.slug,
            &name,
            &summary,
            &description,
            &format!("{skill_text} {body_sample}"),
        );
        tx.execute(
            "INSERT INTO packs(
                slug, name, kind, category, category_source, summary, description, version, license,
                suitable_agents, suitable_models, profile_source,
                skill_count, file_count, char_count, risk_level, risk_score, fingerprint, scanned_at
             ) VALUES (?1, ?2, ?3, ?4, 'auto', '', ?5, ?6, ?7, ?8, ?9, 'auto', ?10, ?11, ?12, ?13, ?14, ?15, ?16)
             ON CONFLICT(slug) DO UPDATE SET
                kind = CASE WHEN packs.kind_source = 'manual' THEN packs.kind ELSE excluded.kind END,
                category = CASE WHEN packs.category_source = 'manual' THEN packs.category ELSE excluded.category END,
                suitable_agents = CASE WHEN packs.profile_source = 'manual' THEN packs.suitable_agents ELSE excluded.suitable_agents END,
                suitable_models = CASE WHEN packs.profile_source = 'manual' THEN packs.suitable_models ELSE excluded.suitable_models END,
                skill_count = excluded.skill_count,
                file_count = excluded.file_count,
                char_count = excluded.char_count,
                risk_level = excluded.risk_level,
                risk_score = excluded.risk_score,
                fingerprint = excluded.fingerprint,
                scanned_at = excluded.scanned_at",
            params![
                pack.slug,
                name,
                pack.kind,
                auto_category,
                description,
                initial_version,
                initial_license,
                encode_tag_list(&auto_agents),
                encode_tag_list(&auto_models),
                pack.skills.len() as i64,
                pack.file_count as i64,
                pack.char_count as i64,
                pack.risk_level,
                pack.risk_score,
                pack.fingerprint,
                now,
            ],
        )?;
        // Existing pack metadata (summary, name, description, manual profile) is preserved by
        // the conflict clause above; new packs start with an empty Chinese summary.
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
                tx.execute(
                    "DELETE FROM pack_updates WHERE pack_slug = ?1",
                    params![slug],
                )?;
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
    tx.execute("DELETE FROM pack_updates", [])?;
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

fn mounted_on_all(mounted: &[String], selected: &[String]) -> bool {
    !selected.is_empty() && selected.iter().all(|id| mounted.iter().any(|m| m == id))
}

pub fn stats(conn: &Connection, agent_ids: &[String]) -> AppResult<Stats> {
    let skills: i64 = conn.query_row("SELECT COUNT(*) FROM packs", [], |row| row.get(0))?;
    let sub_skills: i64 = conn.query_row("SELECT COUNT(*) FROM skills", [], |row| row.get(0))?;
    let risk: i64 = conn.query_row(
        "SELECT COUNT(*) FROM packs WHERE risk_level <> 'none'",
        [],
        |row| row.get(0),
    )?;
    let mounted_map = mounts_map(conn)?;
    let mut mounted_selected = 0usize;
    for agents in mounted_map.values() {
        if mounted_on_all(agents, agent_ids) {
            mounted_selected += 1;
        }
    }
    Ok(Stats {
        skills: skills.max(0) as usize,
        sub_skills: sub_skills.max(0) as usize,
        mounted_selected,
        risk_skills: risk.max(0) as usize,
    })
}

/// User-managed category list (defaults to the 13 built-in categories).
pub fn managed_categories(conn: &Connection) -> AppResult<Vec<String>> {
    if let Some(raw) = meta_get(conn, "categories")? {
        if let Ok(list) = serde_json::from_str::<Vec<String>>(&raw) {
            let mut unique: Vec<String> = Vec::new();
            for name in list {
                let name = name.trim().to_string();
                if name.is_empty()
                    || name.chars().count() > 40
                    || name.chars().any(|c| c.is_control())
                    || unique.contains(&name)
                {
                    continue;
                }
                unique.push(name);
            }
            if !unique.is_empty() {
                return Ok(unique);
            }
        }
    }
    Ok(classify::CATEGORIES
        .iter()
        .map(|name| name.to_string())
        .collect())
}

fn save_managed_categories(conn: &Connection, categories: &[String]) -> AppResult<()> {
    meta_set(conn, "categories", &serde_json::to_string(categories)?)
}

pub fn category_counts(conn: &Connection) -> AppResult<Vec<CategoryCount>> {
    let managed = managed_categories(conn)?;
    let mut counts: HashMap<String, usize> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT category, COUNT(*) FROM packs GROUP BY category")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?.max(0) as usize,
            ))
        })?;
        for row in rows {
            let (name, count) = row?;
            *counts.entry(name).or_insert(0) += count;
        }
    }
    let mut out: Vec<CategoryCount> = Vec::new();
    for name in &managed {
        let count = counts.remove(name).unwrap_or(0);
        out.push(CategoryCount {
            name: name.clone(),
            count,
        });
    }
    let mut extras: Vec<CategoryCount> = counts
        .into_iter()
        .map(|(name, count)| CategoryCount { name, count })
        .collect();
    extras.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    out.extend(extras);
    Ok(out)
}

fn validate_category_name(raw: &str) -> AppResult<String> {
    let name = raw.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err(AppError::invalid("分类名称需为 1–40 个字符"));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(AppError::invalid("分类名称不能包含控制字符"));
    }
    Ok(name.to_string())
}

fn category_exists_on_packs(conn: &Connection, category: &str) -> AppResult<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM packs WHERE category = ?1",
        params![category],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

fn pack_slugs_with_category(conn: &Connection, category: &str) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare("SELECT slug FROM packs WHERE category = ?1")?;
    let rows = stmt.query_map(params![category], |row| row.get::<_, String>(0))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn add_category(conn: &Connection, raw_name: &str) -> AppResult<Vec<CategoryCount>> {
    let name = validate_category_name(raw_name)?;
    let mut managed = managed_categories(conn)?;
    if managed.iter().any(|item| item == &name) {
        return Err(AppError::invalid(format!("分类已存在：{name}")));
    }
    managed.push(name);
    save_managed_categories(conn, &managed)?;
    category_counts(conn)
}

pub fn rename_category(
    conn: &Connection,
    raw_from: &str,
    raw_to: &str,
) -> AppResult<Vec<CategoryCount>> {
    let from = validate_category_name(raw_from)?;
    let to = validate_category_name(raw_to)?;
    if from == to {
        return category_counts(conn);
    }
    let mut managed = managed_categories(conn)?;
    let in_managed = managed.iter().any(|item| item == &from);
    if !in_managed && !category_exists_on_packs(conn, &from)? {
        return Err(AppError::not_found(format!("未找到分类：{from}")));
    }
    if managed.iter().any(|item| item == &to) {
        return Err(AppError::invalid(format!("分类已存在：{to}")));
    }
    let affected = pack_slugs_with_category(conn, &from)?;
    if in_managed {
        for item in managed.iter_mut() {
            if item == &from {
                *item = to.clone();
            }
        }
    } else {
        managed.push(to.clone());
    }
    save_managed_categories(conn, &managed)?;
    conn.execute(
        "UPDATE packs SET category = ?1 WHERE category = ?2",
        params![to, from],
    )?;
    for slug in &affected {
        rebuild_fts_pack(conn, slug)?;
    }
    category_counts(conn)
}

pub fn delete_category(conn: &Connection, raw_name: &str) -> AppResult<Vec<CategoryCount>> {
    let name = validate_category_name(raw_name)?;
    let mut managed = managed_categories(conn)?;
    let in_managed = managed.iter().any(|item| item == &name);
    if !in_managed && !category_exists_on_packs(conn, &name)? {
        return Err(AppError::not_found(format!("未找到分类：{name}")));
    }
    if in_managed && managed.len() <= 1 {
        return Err(AppError::invalid("至少保留一个分类"));
    }
    if in_managed {
        managed.retain(|item| item != &name);
    }
    let fallback = if managed.iter().any(|item| item == "效率方法") {
        "效率方法".to_string()
    } else {
        managed
            .first()
            .cloned()
            .unwrap_or_else(|| "未分类".to_string())
    };
    save_managed_categories(conn, &managed)?;
    let affected = pack_slugs_with_category(conn, &name)?;
    conn.execute(
        "UPDATE packs SET category = ?1, category_source = 'auto' WHERE category = ?2",
        params![fallback, name],
    )?;
    for slug in &affected {
        rebuild_fts_pack(conn, slug)?;
    }
    category_counts(conn)
}

fn pack_query_clause(trimmed: &str, use_fts: bool, params: &mut Vec<Value>) -> String {
    if use_fts {
        params.push(Value::Text(quote_fts(trimmed)));
        "p.slug IN (SELECT pack_slug FROM packs_fts WHERE packs_fts MATCH ?)".to_string()
    } else {
        let like = format!("%{}%", escape_like(trimmed));
        for _ in 0..6 {
            params.push(Value::Text(like.clone()));
        }
        "(p.name LIKE ? ESCAPE '\\' OR p.summary LIKE ? ESCAPE '\\' OR p.category LIKE ? ESCAPE '\\' \
          OR EXISTS (SELECT 1 FROM skills s WHERE s.pack_slug = p.slug AND \
            (s.name LIKE ? ESCAPE '\\' OR s.description LIKE ? ESCAPE '\\' OR s.rel_dir LIKE ? ESCAPE '\\')))"
            .to_string()
    }
}

pub fn list_packs(
    conn: &Connection,
    q: &ListQuery,
    agents: &[AgentDef],
) -> AppResult<PackListResponse> {
    let selected: Vec<String> = if q.agent_ids.is_empty() {
        agents
            .first()
            .map(|a| vec![a.id.clone()])
            .unwrap_or_default()
    } else {
        q.agent_ids.clone()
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

    let mut params: Vec<Value> = Vec::new();
    let where_sql = if trimmed.is_empty() {
        "1=1".to_string()
    } else {
        pack_query_clause(trimmed, use_fts, &mut params)
    };
    let sql = format!(
        "SELECT p.slug, p.name, p.kind, p.category, p.summary, p.summary_source, p.skill_count,
                p.version, p.license, p.risk_level, p.risk_score, p.suitable_agents, p.suitable_models,
                COALESCE(u.status, ''), p.repo, p.owner, p.repo_slug,
                p.description, p.url, p.branch, p.subpath
         FROM packs p LEFT JOIN pack_updates u ON u.pack_slug = p.slug
         WHERE {where_sql}"
    );
    let mounted = mounts_map(conn)?;
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(params.iter()), |row| {
        let slug: String = row.get(0)?;
        let mounted_agents = mounted.get(&slug).cloned().unwrap_or_default();
        let enabled = mounted_on_all(&mounted_agents, &selected);
        let suitable_agents: String = row.get(11)?;
        let suitable_models: String = row.get(12)?;
        let update_status: String = row.get(13)?;
        Ok(PackListItem {
            slug,
            name: row.get(1)?,
            kind: row.get(2)?,
            category: row.get(3)?,
            summary: row.get(4)?,
            summary_source: row.get(5)?,
            skill_count: row.get::<_, i64>(6)?.max(0) as usize,
            version: row.get(7)?,
            license: row.get(8)?,
            risk_level: row.get(9)?,
            risk_score: row.get(10)?,
            mounted_agents,
            enabled,
            update_available: update_status == "update_available",
            suitable_agents: parse_tag_list(&suitable_agents),
            suitable_models: parse_tag_list(&suitable_models),
            repo: row.get(14)?,
            owner: row.get(15)?,
            repo_slug: row.get(16)?,
            description: row.get(17)?,
            url: row.get(18)?,
            branch: row.get(19)?,
            subpath: row.get(20)?,
        })
    })?;
    let all_items = rows.collect::<Result<Vec<_>, _>>()?;

    // Counts respect the search query but ignore filter/category tabs.
    let counts = FilterCounts {
        all: all_items.len(),
        enabled: all_items.iter().filter(|item| item.enabled).count(),
        risk: all_items
            .iter()
            .filter(|item| item.risk_level != "none")
            .count(),
        updates: all_items
            .iter()
            .filter(|item| item.update_available)
            .count(),
    };
    let categories = category_counts(conn)?;

    let mut items: Vec<PackListItem> = all_items
        .into_iter()
        .filter(|item| {
            if let Some(cat) = &category {
                if &item.category != cat {
                    return false;
                }
            }
            match filter {
                "enabled" => item.enabled,
                "risk" => item.risk_level != "none",
                _ => true,
            }
        })
        .collect();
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
        counts,
        categories,
    })
}

pub fn list_skills(
    conn: &Connection,
    q: &ListQuery,
    agents: &[AgentDef],
) -> AppResult<SkillListResponse> {
    let selected: Vec<String> = if q.agent_ids.is_empty() {
        agents
            .first()
            .map(|a| vec![a.id.clone()])
            .unwrap_or_default()
    } else {
        q.agent_ids.clone()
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

    let mut params: Vec<Value> = Vec::new();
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
    let sql = format!(
        "SELECT s.id, s.pack_slug, p.name, s.name, s.mount, s.rel_dir, s.description, s.chars,
                s.files, s.risk_level, p.category
         FROM skills s JOIN packs p ON p.slug = s.pack_slug
         WHERE {base}
         ORDER BY p.name COLLATE NOCASE, s.rel_dir COLLATE NOCASE"
    );
    let mounted = mounts_map(conn)?;
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(params.iter()), |row| {
        let pack_slug: String = row.get(1)?;
        let enabled = mounted
            .get(&pack_slug)
            .map(|agents| mounted_on_all(agents, &selected))
            .unwrap_or(false);
        Ok(SkillListItem {
            id: row.get(0)?,
            pack_slug,
            pack_name: row.get(2)?,
            name: row.get(3)?,
            mount: row.get(4)?,
            rel_dir: row.get(5)?,
            description: row.get(6)?,
            chars: row.get::<_, i64>(7)?.max(0) as usize,
            files: row.get::<_, i64>(8)?.max(0) as usize,
            risk_level: row.get(9)?,
            category: row.get(10)?,
            enabled,
        })
    })?;
    let items: Vec<SkillListItem> = rows
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|item| match filter {
            "enabled" => item.enabled,
            "risk" => item.risk_level != "none",
            _ => true,
        })
        .collect();
    let total = items.len();
    Ok(SkillListResponse { items, total })
}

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
    agent_ids: &[String],
    agents: &[AgentDef],
    workspace_root: Option<&Path>,
) -> AppResult<PackDetail> {
    let selected: Vec<String> = if agent_ids.is_empty() {
        agents
            .first()
            .map(|a| vec![a.id.clone()])
            .unwrap_or_default()
    } else {
        agent_ids.to_vec()
    };
    let prefs = load_prefs(conn, agents)?;
    let pack = conn
        .query_row(
            "SELECT slug, name, kind, category, summary, summary_source, summary_updated_at,
                    description, version, license, repo, url, owner, repo_slug, branch, subpath,
                    ready, avail, skill_count, file_count, char_count, risk_level, risk_score, scanned_at,
                    suitable_agents, suitable_models, category_source, profile_source, kind_source
             FROM packs WHERE slug = ?1",
            params![slug],
            |row| {
                let suitable_agents: String = row.get(24)?;
                let suitable_models: String = row.get(25)?;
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
                    suitable_agents: parse_tag_list(&suitable_agents),
                    suitable_models: parse_tag_list(&suitable_models),
                    category_source: row.get(26)?,
                    profile_source: row.get(27)?,
                    kind_source: row.get(28)?,
                })
            },
        )
        .optional()?
        .ok_or_else(|| AppError::not_found(format!("未找到技能：{slug}")))?;

    let mounted_by_agent = mounts_map(conn)?;
    let mounted_for_this: Vec<String> = mounted_by_agent.get(slug).cloned().unwrap_or_default();
    let agent_states: Vec<PackAgentState> = agents
        .iter()
        .map(|agent| PackAgentState {
            id: agent.id.clone(),
            label: agent.label.clone(),
            path: agent.path.clone(),
            exists: agent.path_buf().is_dir(),
            enabled: mounted_for_this.iter().any(|id| id == &agent.id),
            visible: prefs.visible_agents.iter().any(|id| id == &agent.id),
        })
        .collect();

    let dependencies: Vec<DependencyItem> = {
        let mut stmt = conn.prepare(
            "SELECT d.requires_slug, p.name, d.kind, d.reason, d.source
             FROM pack_deps d JOIN packs p ON p.slug = d.requires_slug
             WHERE d.pack_slug = ?1
             ORDER BY CASE d.kind WHEN 'hard' THEN 0 ELSE 1 END, p.name COLLATE NOCASE",
        )?;
        let rows = stmt.query_map(params![slug], |row| {
            let dep_slug: String = row.get(0)?;
            Ok(DependencyItem {
                slug: dep_slug,
                name: row.get(1)?,
                kind: row.get(2)?,
                reason: row.get(3)?,
                source: row.get(4)?,
                enabled: false,
            })
        })?;
        let mut deps = rows.collect::<Result<Vec<_>, _>>()?;
        for dep in &mut deps {
            let dep_mounted = mounted_by_agent.get(&dep.slug).cloned().unwrap_or_default();
            dep.enabled = mounted_on_all(&dep_mounted, &selected);
        }
        deps
    };

    let skills: Vec<SkillSummary> = {
        let mut stmt = conn.prepare(
            "SELECT s.id, s.name, s.mount, s.rel_dir, s.description, s.version, s.license,
                    s.allowed_tools, s.chars, s.files, s.risk_level, COALESCE(ss.summary, '')
             FROM skills s
             LEFT JOIN skill_summaries ss ON ss.pack_slug = s.pack_slug AND ss.rel_dir = s.rel_dir
             WHERE s.pack_slug = ?1 ORDER BY s.rel_dir COLLATE NOCASE",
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
                summary: row.get(11)?,
                reference: String::new(),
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
        let sql = "SELECT skill_id, rel_path, ext, size, executable, shebang, risk_level
             FROM scripts WHERE pack_slug = ?1
             ORDER BY CASE risk_level WHEN 'critical' THEN 5 WHEN 'high' THEN 4 WHEN 'medium' THEN 3 WHEN 'low' THEN 2 WHEN 'info' THEN 1 ELSE 0 END DESC,
                      rel_path COLLATE NOCASE
             LIMIT 500";
        let mut stmt = conn.prepare(sql)?;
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

    let bodies: Vec<String> = {
        let mut stmt = conn
            .prepare("SELECT body FROM skills WHERE pack_slug = ?1 ORDER BY rel_dir LIMIT 200")?;
        let rows = stmt.query_map(params![slug], |row| row.get::<_, String>(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let external_deps = crate::runtime_deps::detect_for_pack(slug, &bodies, workspace_root);
    let update = get_pack_update(conn, slug)?;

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
        external_deps,
        update,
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
                    summary: String::new(),
                    reference: String::new(),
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
    let summary = get_skill_summary(conn, &doc.pack_slug, &doc.rel_dir)?;
    Ok(SkillDocument {
        summary,
        findings,
        ..doc
    })
}

/// Short Chinese description of a sub-skill (V1.3.5 §20.2). Stored separately from `skills`
/// because `apply_scan` rebuilds the skills rows for every rescanned pack.
pub fn get_skill_summary(conn: &Connection, pack_slug: &str, rel_dir: &str) -> AppResult<String> {
    let summary: Option<String> = conn
        .query_row(
            "SELECT summary FROM skill_summaries WHERE pack_slug = ?1 AND rel_dir = ?2",
            params![pack_slug, rel_dir],
            |row| row.get(0),
        )
        .optional()?;
    Ok(summary.unwrap_or_default())
}

fn normalize_skill_summary(summary: &str) -> AppResult<String> {
    let trimmed = summary.trim();
    if trimmed.chars().count() > MAX_SKILL_SUMMARY_CHARS {
        return Err(AppError::invalid(format!(
            "简要中文描述最多 {MAX_SKILL_SUMMARY_CHARS} 个字符"
        )));
    }
    Ok(trimmed.to_string())
}

pub fn save_skill_summary(
    conn: &Connection,
    pack_slug: &str,
    rel_dir: &str,
    summary: &str,
    source: &str,
) -> AppResult<String> {
    let trimmed = normalize_skill_summary(summary)?;
    if trimmed.is_empty() {
        conn.execute(
            "DELETE FROM skill_summaries WHERE pack_slug = ?1 AND rel_dir = ?2",
            params![pack_slug, rel_dir],
        )?;
        return Ok(String::new());
    }
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    conn.execute(
        "INSERT INTO skill_summaries(pack_slug, rel_dir, summary, source, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(pack_slug, rel_dir) DO UPDATE SET
            summary = excluded.summary, source = excluded.source, updated_at = excluded.updated_at",
        params![pack_slug, rel_dir, trimmed, source, now],
    )?;
    Ok(trimmed)
}

fn get_skill_summary_record(
    conn: &Connection,
    pack_slug: &str,
    rel_dir: &str,
) -> AppResult<(String, String, Option<String>)> {
    let row: Option<(String, String, Option<String>)> = conn
        .query_row(
            "SELECT summary, source, updated_at FROM skill_summaries WHERE pack_slug = ?1 AND rel_dir = ?2",
            params![pack_slug, rel_dir],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    Ok(row.unwrap_or_else(|| (String::new(), String::new(), None)))
}

pub fn update_skill_summary(
    conn: &Connection,
    skill_id: &str,
    summary: &str,
) -> AppResult<SkillSummaryResult> {
    let (pack_slug, rel_dir): (String, String) = conn
        .query_row(
            "SELECT pack_slug, rel_dir FROM skills WHERE id = ?1",
            params![skill_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::not_found(format!("未找到技能：{skill_id}")))?;
    let saved = save_skill_summary(conn, &pack_slug, &rel_dir, summary, "manual")?;
    let (_, source, updated_at) = get_skill_summary_record(conn, &pack_slug, &rel_dir)?;
    Ok(SkillSummaryResult {
        id: skill_id.to_string(),
        summary: saved,
        summary_source: source,
        summary_updated_at: updated_at,
    })
}

/// Imports short Chinese descriptions for the sub-skills of one pack (V1.3.5 §20.2).
/// Entries are `{ "relDir": "...", "summary": "..." }`; failures are isolated per entry.
pub fn import_skill_summaries_json(
    conn: &Connection,
    pack_slug: &str,
    raw_json: &str,
) -> AppResult<MetadataImportResult> {
    let slug = pack_slug.trim();
    if slug.is_empty() {
        return Err(AppError::invalid("缺少技能包标识"));
    }
    let exists: Option<String> = conn
        .query_row(
            "SELECT slug FROM packs WHERE slug = ?1",
            params![slug],
            |row| row.get(0),
        )
        .optional()?;
    if exists.is_none() {
        return Err(AppError::not_found(format!("未找到技能：{slug}")));
    }
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid("请粘贴 AI 生成的简述 JSON"));
    }
    if trimmed.len() > 1024 * 1024 {
        return Err(AppError::invalid("简述 JSON 过大（最多 1MB）"));
    }
    let value: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|err| AppError::invalid(format!("JSON 解析失败：{err}")))?;
    let entries: Vec<serde_json::Value> = match value {
        serde_json::Value::Array(items) => items,
        serde_json::Value::Object(map) => {
            if let Some(list) = ["skills", "items", "summaries"]
                .iter()
                .find_map(|key| map.get(*key).and_then(|value| value.as_array()))
            {
                list.clone()
            } else {
                vec![serde_json::Value::Object(map)]
            }
        }
        _ => {
            return Err(AppError::invalid(
                "简述 JSON 应为对象数组或 {\"skills\":[...]}",
            ))
        }
    };
    if entries.is_empty() {
        return Err(AppError::invalid("没有可导入的简述条目"));
    }
    let known: HashSet<String> = {
        let mut stmt = conn.prepare("SELECT rel_dir FROM skills WHERE pack_slug = ?1")?;
        let rows = stmt.query_map(params![slug], |row| row.get::<_, String>(0))?;
        rows.collect::<Result<HashSet<_>, _>>()?
    };
    let mut succeeded: Vec<String> = Vec::new();
    let mut failed: Vec<MetadataImportFailure> = Vec::new();
    for item in entries {
        let rel_dir = item
            .get("relDir")
            .or_else(|| item.get("rel_dir"))
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let label = if rel_dir.is_empty() {
            "(缺少 relDir)".to_string()
        } else {
            rel_dir.clone()
        };
        if rel_dir.is_empty() {
            failed.push(MetadataImportFailure {
                slug: label,
                error: AppError::invalid("缺少 relDir 字段"),
            });
            continue;
        }
        if !known.contains(&rel_dir) {
            failed.push(MetadataImportFailure {
                slug: label,
                error: AppError::not_found(format!("该技能包下没有 relDir 为 {rel_dir} 的子技能")),
            });
            continue;
        }
        let summary = item
            .get("summary")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        match save_skill_summary(conn, slug, &rel_dir, summary, "ai") {
            Ok(_) => succeeded.push(rel_dir),
            Err(error) => failed.push(MetadataImportFailure { slug: label, error }),
        }
    }
    Ok(MetadataImportResult { succeeded, failed })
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
        return Err(AppError::not_found(format!("未找到技能：{slug}")));
    }
    rebuild_fts_pack(conn, slug)?;
    Ok(SummaryResult {
        slug: slug.to_string(),
        summary: trimmed.to_string(),
        summary_source: "manual".to_string(),
        summary_updated_at: now,
    })
}

pub fn update_skill_profile(
    conn: &mut Connection,
    input: &SkillProfileInput,
) -> AppResult<SkillProfileResult> {
    let category = input.category.trim();
    if category.is_empty() || category.chars().count() > 40 {
        return Err(AppError::invalid("分类名称需为 1–40 个字符"));
    }
    let exists: Option<String> = conn
        .query_row(
            "SELECT slug FROM packs WHERE slug = ?1",
            params![input.slug],
            |row| row.get(0),
        )
        .optional()?;
    if exists.is_none() {
        return Err(AppError::not_found(format!("未找到技能：{}", input.slug)));
    }
    let suitable_agents = sanitize_tags(&input.suitable_agents);
    let suitable_models = sanitize_tags(&input.suitable_models);
    let mut deps: Vec<(String, String, String)> = Vec::new();
    for dep in &input.dependencies {
        let dep_slug = dep.slug.trim();
        if dep_slug.is_empty() || dep_slug == input.slug {
            return Err(AppError::invalid("依赖目标不能为空或指向自身"));
        }
        if !matches!(dep.kind.as_str(), "hard" | "soft") {
            return Err(AppError::invalid("依赖类型只能是 hard 或 soft"));
        }
        let target_exists: Option<String> = conn
            .query_row(
                "SELECT slug FROM packs WHERE slug = ?1",
                params![dep_slug],
                |row| row.get(0),
            )
            .optional()?;
        if target_exists.is_none() {
            return Err(AppError::invalid(format!("依赖目标技能不存在：{dep_slug}")));
        }
        if deps.iter().any(|(s, k, _)| s == dep_slug && k == &dep.kind) {
            continue;
        }
        deps.push((
            dep_slug.to_string(),
            dep.kind.clone(),
            dep.reason.trim().chars().take(200).collect(),
        ));
    }
    let metadata = input.metadata.as_ref();
    let metadata_kind = match metadata.and_then(|item| item.kind.as_deref()) {
        Some(raw) if !raw.trim().is_empty() => Some(normalize_manual_kind(raw)?),
        _ => None,
    };
    let metadata_name = match metadata.and_then(|item| item.name.as_deref()) {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Err(AppError::invalid("技能名称不能为空"));
            }
            if trimmed.chars().count() > 120 {
                return Err(AppError::invalid("技能名称最多 120 个字符"));
            }
            Some(trimmed.to_string())
        }
        None => None,
    };
    let metadata_description = match metadata.and_then(|item| item.description.as_deref()) {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.chars().count() > 4000 {
                return Err(AppError::invalid("官方描述最多 4000 个字符"));
            }
            Some(trimmed.to_string())
        }
        None => None,
    };
    let metadata_version = match metadata.and_then(|item| item.version.as_deref()) {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.chars().count() > 80 {
                return Err(AppError::invalid("版本号最多 80 个字符"));
            }
            Some(trimmed.to_string())
        }
        None => None,
    };
    let metadata_license = match metadata.and_then(|item| item.license.as_deref()) {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.chars().count() > 120 {
                return Err(AppError::invalid("许可协议最多 120 个字符"));
            }
            Some(trimmed.to_string())
        }
        None => None,
    };
    let source_fields: Option<crate::sources::SourceFields> = match metadata {
        Some(item) => match item.source_url.as_deref() {
            Some(raw) => Some(resolve_source_fields(
                raw,
                item.branch.as_deref(),
                item.subpath.as_deref(),
            )?),
            None => None,
        },
        None => None,
    };
    let branch_only = match metadata {
        Some(item) if source_fields.is_none() => {
            let branch = item.branch.as_deref().map(str::trim).unwrap_or("");
            let subpath = item.subpath.as_deref().map(str::trim).unwrap_or("");
            if branch.is_empty() && subpath.is_empty() {
                None
            } else {
                Some(normalize_branch_subpath(branch, subpath)?)
            }
        }
        _ => None,
    };

    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE packs SET category = ?1, category_source = 'manual',
            suitable_agents = ?2, suitable_models = ?3, profile_source = 'manual'
         WHERE slug = ?4",
        params![
            category,
            encode_tag_list(&suitable_agents),
            encode_tag_list(&suitable_models),
            input.slug
        ],
    )?;
    if let Some(name) = &metadata_name {
        tx.execute(
            "UPDATE packs SET name = ?1 WHERE slug = ?2",
            params![name, input.slug],
        )?;
    }
    if let Some(kind) = &metadata_kind {
        tx.execute(
            "UPDATE packs SET kind = ?1, kind_source = 'manual' WHERE slug = ?2",
            params![kind, input.slug],
        )?;
    }
    if let Some(description) = &metadata_description {
        tx.execute(
            "UPDATE packs SET description = ?1 WHERE slug = ?2",
            params![description, input.slug],
        )?;
    }
    if let Some(version) = &metadata_version {
        tx.execute(
            "UPDATE packs SET version = ?1 WHERE slug = ?2",
            params![version, input.slug],
        )?;
    }
    if let Some(license) = &metadata_license {
        tx.execute(
            "UPDATE packs SET license = ?1 WHERE slug = ?2",
            params![license, input.slug],
        )?;
    }
    if let Some(fields) = &source_fields {
        tx.execute(
            "UPDATE packs SET repo = ?1, url = ?2, owner = ?3, repo_slug = ?4,
                branch = ?5, subpath = ?6
             WHERE slug = ?7",
            params![
                fields.repo,
                fields.url,
                fields.owner,
                fields.repo_slug,
                fields.branch,
                fields.subpath,
                input.slug
            ],
        )?;
    } else if let Some((branch, subpath)) = &branch_only {
        tx.execute(
            "UPDATE packs SET branch = ?1, subpath = ?2 WHERE slug = ?3",
            params![branch, subpath, input.slug],
        )?;
    }
    tx.execute(
        "DELETE FROM pack_deps WHERE pack_slug = ?1",
        params![input.slug],
    )?;
    for (dep_slug, kind, reason) in &deps {
        tx.execute(
            "INSERT OR IGNORE INTO pack_deps(pack_slug, requires_slug, kind, reason, source)
             VALUES (?1, ?2, ?3, ?4, 'manual')",
            params![input.slug, dep_slug, kind, reason],
        )?;
    }
    tx.commit()?;
    rebuild_fts_pack(conn, &input.slug)?;

    let mut stmt = conn.prepare(
        "SELECT d.requires_slug, p.name, d.kind, d.reason, d.source
         FROM pack_deps d JOIN packs p ON p.slug = d.requires_slug
         WHERE d.pack_slug = ?1 ORDER BY CASE d.kind WHEN 'hard' THEN 0 ELSE 1 END, p.name",
    )?;
    let dependencies = stmt
        .query_map(params![input.slug], |row| {
            Ok(DependencyItem {
                slug: row.get(0)?,
                name: row.get(1)?,
                kind: row.get(2)?,
                reason: row.get(3)?,
                source: row.get(4)?,
                enabled: false,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SkillProfileResult {
        slug: input.slug.clone(),
        category: category.to_string(),
        suitable_agents,
        suitable_models,
        dependencies,
    })
}

/// 校验并规范化用户提供的类型：skill=技能，bundle/pack=技能包；companion 仅由扫描器内部使用。
pub fn normalize_manual_kind(raw: &str) -> AppResult<String> {
    let normalized = raw.trim().to_lowercase();
    match normalized.as_str() {
        "skill" => Ok("skill".to_string()),
        "bundle" | "pack" => Ok("bundle".to_string()),
        _ => Err(AppError::invalid(
            "类型只能是 skill（技能）或 bundle（技能包）",
        )),
    }
}

fn optional_import_text(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn apply_metadata_import_entry(
    conn: &mut Connection,
    entry: &SkillMetadataImportEntry,
) -> AppResult<()> {
    let slug = entry.slug.trim();
    if slug.is_empty() {
        return Err(AppError::invalid("缺少 slug（技能目录名）"));
    }
    let exists: Option<String> = conn
        .query_row(
            "SELECT slug FROM packs WHERE slug = ?1",
            params![slug],
            |row| row.get(0),
        )
        .optional()?;
    if exists.is_none() {
        return Err(AppError::not_found(format!("未找到技能：{slug}")));
    }
    let name = optional_import_text(&entry.name);
    if let Some(name) = &name {
        if name.chars().count() > 120 {
            return Err(AppError::invalid("技能名称最多 120 个字符"));
        }
    }
    let kind = match optional_import_text(&entry.kind) {
        Some(raw) => Some(normalize_manual_kind(&raw)?),
        None => None,
    };
    let summary = optional_import_text(&entry.summary);
    if let Some(summary) = &summary {
        if summary.chars().count() > 2000 {
            return Err(AppError::invalid("中文概述最多 2000 个字符"));
        }
    }
    let description = optional_import_text(&entry.description);
    if let Some(description) = &description {
        if description.chars().count() > 4000 {
            return Err(AppError::invalid("官方描述最多 4000 个字符"));
        }
    }
    let version = optional_import_text(&entry.version);
    if let Some(version) = &version {
        if version.chars().count() > 80 {
            return Err(AppError::invalid("版本号最多 80 个字符"));
        }
    }
    let license = optional_import_text(&entry.license);
    if let Some(license) = &license {
        if license.chars().count() > 120 {
            return Err(AppError::invalid("许可协议最多 120 个字符"));
        }
    }
    let category = optional_import_text(&entry.category);
    if let Some(category) = &category {
        if category.chars().count() > 40 {
            return Err(AppError::invalid("分类名称需为 1–40 个字符"));
        }
    }
    let suitable_agents = entry
        .suitable_agents
        .as_ref()
        .map(|tags| sanitize_tags(tags));
    let suitable_models = entry
        .suitable_models
        .as_ref()
        .map(|tags| sanitize_tags(tags));
    let dependencies = match &entry.dependencies {
        Some(list) => {
            let mut out: Vec<(String, String, String)> = Vec::new();
            for dep in list {
                let dep_slug = dep.slug.trim();
                if dep_slug.is_empty() || dep_slug == slug {
                    return Err(AppError::invalid("依赖目标不能为空或指向自身"));
                }
                if !matches!(dep.kind.as_str(), "hard" | "soft") {
                    return Err(AppError::invalid("依赖类型只能是 hard 或 soft"));
                }
                let target_exists: Option<String> = conn
                    .query_row(
                        "SELECT slug FROM packs WHERE slug = ?1",
                        params![dep_slug],
                        |row| row.get(0),
                    )
                    .optional()?;
                if target_exists.is_none() {
                    return Err(AppError::invalid(format!("依赖目标技能不存在：{dep_slug}")));
                }
                if out
                    .iter()
                    .any(|(existing, kind, _)| existing == dep_slug && kind == &dep.kind)
                {
                    continue;
                }
                out.push((
                    dep_slug.to_string(),
                    dep.kind.clone(),
                    dep.reason.trim().chars().take(200).collect(),
                ));
            }
            Some(out)
        }
        None => None,
    };
    let source_url = entry.source_url.as_deref().map(str::trim).unwrap_or("");
    let source_fields = if source_url.is_empty() {
        None
    } else {
        Some(resolve_source_fields(
            source_url,
            entry.branch.as_deref(),
            entry.subpath.as_deref(),
        )?)
    };
    let branch_only = if source_fields.is_none() {
        let branch = entry.branch.as_deref().map(str::trim).unwrap_or("");
        let subpath = entry.subpath.as_deref().map(str::trim).unwrap_or("");
        if branch.is_empty() && subpath.is_empty() {
            None
        } else {
            Some(normalize_branch_subpath(branch, subpath)?)
        }
    } else {
        None
    };
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let tx = conn.transaction()?;
    if let Some(name) = &name {
        tx.execute(
            "UPDATE packs SET name = ?1 WHERE slug = ?2",
            params![name, slug],
        )?;
    }
    if let Some(kind) = &kind {
        tx.execute(
            "UPDATE packs SET kind = ?1, kind_source = 'manual' WHERE slug = ?2",
            params![kind, slug],
        )?;
    }
    if let Some(description) = &description {
        tx.execute(
            "UPDATE packs SET description = ?1 WHERE slug = ?2",
            params![description, slug],
        )?;
    }
    if let Some(version) = &version {
        tx.execute(
            "UPDATE packs SET version = ?1 WHERE slug = ?2",
            params![version, slug],
        )?;
    }
    if let Some(license) = &license {
        tx.execute(
            "UPDATE packs SET license = ?1 WHERE slug = ?2",
            params![license, slug],
        )?;
    }
    if let Some(summary) = &summary {
        tx.execute(
            "UPDATE packs SET summary = ?1, summary_source = 'manual', summary_updated_at = ?2
             WHERE slug = ?3",
            params![summary, now, slug],
        )?;
    }
    if let Some(category) = &category {
        tx.execute(
            "UPDATE packs SET category = ?1, category_source = 'manual' WHERE slug = ?2",
            params![category, slug],
        )?;
    }
    if let Some(agents) = &suitable_agents {
        tx.execute(
            "UPDATE packs SET suitable_agents = ?1 WHERE slug = ?2",
            params![encode_tag_list(agents), slug],
        )?;
    }
    if let Some(models) = &suitable_models {
        tx.execute(
            "UPDATE packs SET suitable_models = ?1 WHERE slug = ?2",
            params![encode_tag_list(models), slug],
        )?;
    }
    if let Some((branch, subpath)) = &branch_only {
        tx.execute(
            "UPDATE packs SET branch = ?1, subpath = ?2 WHERE slug = ?3",
            params![branch, subpath, slug],
        )?;
    }
    if let Some(fields) = &source_fields {
        tx.execute(
            "UPDATE packs SET repo = ?1, url = ?2, owner = ?3, repo_slug = ?4,
                branch = ?5, subpath = ?6
             WHERE slug = ?7",
            params![
                fields.repo,
                fields.url,
                fields.owner,
                fields.repo_slug,
                fields.branch,
                fields.subpath,
                slug
            ],
        )?;
    }
    if let Some(deps) = &dependencies {
        tx.execute("DELETE FROM pack_deps WHERE pack_slug = ?1", params![slug])?;
        for (dep_slug, kind, reason) in deps {
            tx.execute(
                "INSERT OR IGNORE INTO pack_deps(pack_slug, requires_slug, kind, reason, source)
                 VALUES (?1, ?2, ?3, ?4, 'manual')",
                params![slug, dep_slug, kind, reason],
            )?;
        }
    }
    tx.execute(
        "UPDATE packs SET profile_source = 'manual' WHERE slug = ?1",
        params![slug],
    )?;
    tx.commit()?;
    rebuild_fts_pack(conn, slug)?;
    Ok(())
}

pub fn import_skill_metadata_json(
    conn: &mut Connection,
    raw_json: &str,
) -> AppResult<MetadataImportResult> {
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid("请粘贴 AI 生成的 JSON 元数据"));
    }
    if trimmed.len() > 2 * 1024 * 1024 {
        return Err(AppError::invalid("元数据 JSON 过大（最多 2MB）"));
    }
    let value: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|err| AppError::invalid(format!("JSON 解析失败：{err}")))?;
    let entries: Vec<serde_json::Value> = match value {
        serde_json::Value::Array(items) => items,
        serde_json::Value::Object(map) => {
            if let Some(list) = ["skills", "items", "metadata"]
                .iter()
                .find_map(|key| map.get(*key).and_then(|value| value.as_array()))
            {
                list.clone()
            } else {
                vec![serde_json::Value::Object(map)]
            }
        }
        _ => {
            return Err(AppError::invalid(
                "元数据 JSON 应为对象、对象数组或 {\"skills\":[...]}",
            ))
        }
    };
    if entries.is_empty() {
        return Err(AppError::invalid("没有可导入的技能元数据条目"));
    }
    let mut succeeded: Vec<String> = Vec::new();
    let mut failed: Vec<MetadataImportFailure> = Vec::new();
    for item in entries {
        let raw_slug = item
            .get("slug")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let label = if raw_slug.is_empty() {
            "(缺少 slug)".to_string()
        } else {
            raw_slug
        };
        match serde_json::from_value::<SkillMetadataImportEntry>(item) {
            Ok(entry) => match apply_metadata_import_entry(conn, &entry) {
                Ok(()) => succeeded.push(entry.slug.trim().to_string()),
                Err(error) => failed.push(MetadataImportFailure { slug: label, error }),
            },
            Err(err) => failed.push(MetadataImportFailure {
                slug: label,
                error: AppError::invalid(format!("条目格式无效：{err}")),
            }),
        }
    }
    Ok(MetadataImportResult { succeeded, failed })
}

pub fn reclassify_all(conn: &mut Connection) -> AppResult<usize> {
    let rows: Vec<(String, String, String, String)> = {
        let mut stmt = conn.prepare("SELECT slug, name, summary, description FROM packs")?;
        let mapped = stmt.query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?;
        mapped.collect::<Result<Vec<_>, _>>()?
    };
    let tx = conn.transaction()?;
    for (slug, name, summary, description) in &rows {
        let category = classify(slug, name, summary, description);
        tx.execute(
            "UPDATE packs SET category = ?1, category_source = 'auto' WHERE slug = ?2",
            params![category, slug],
        )?;
    }
    tx.commit()?;
    rebuild_fts_all(conn)?;
    Ok(rows.len())
}

#[derive(Debug, Clone)]
pub struct PackSource {
    pub slug: String,
    pub name: String,
    pub owner: String,
    pub repo_slug: String,
    pub branch: String,
    pub subpath: String,
    pub url: String,
    pub version: String,
}

pub fn get_pack_source(conn: &Connection, slug: &str) -> AppResult<Option<PackSource>> {
    Ok(conn
        .query_row(
            "SELECT slug, name, owner, repo_slug, branch, subpath, url, version FROM packs WHERE slug = ?1",
            params![slug],
            |row| {
                Ok(PackSource {
                    slug: row.get(0)?,
                    name: row.get(1)?,
                    owner: row.get(2)?,
                    repo_slug: row.get(3)?,
                    branch: row.get(4)?,
                    subpath: row.get(5)?,
                    url: row.get(6)?,
                    version: row.get(7)?,
                })
            },
        )
        .optional()?)
}

pub fn list_pack_sources(conn: &Connection) -> AppResult<Vec<PackSource>> {
    let mut stmt = conn.prepare(
        "SELECT slug, name, owner, repo_slug, branch, subpath, url, version FROM packs
         WHERE owner <> '' AND repo_slug <> '' ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok(PackSource {
                slug: row.get(0)?,
                name: row.get(1)?,
                owner: row.get(2)?,
                repo_slug: row.get(3)?,
                branch: row.get(4)?,
                subpath: row.get(5)?,
                url: row.get(6)?,
                version: row.get(7)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn get_pack_update(conn: &Connection, slug: &str) -> AppResult<Option<SkillUpdateInfo>> {
    let row: Option<(String, String, String, String, String)> = conn
        .query_row(
            "SELECT remote_ref, remote_sha, checked_at, status, message FROM pack_updates WHERE pack_slug = ?1",
            params![slug],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )
        .optional()?;
    let Some((remote_ref, remote_sha, checked_at, status, message)) = row else {
        return Ok(None);
    };
    let source = get_pack_source(conn, slug)?;
    Ok(Some(SkillUpdateInfo {
        slug: slug.to_string(),
        status,
        local_version: source
            .as_ref()
            .map(|s| s.version.clone())
            .unwrap_or_default(),
        remote_sha,
        remote_ref,
        checked_at,
        message,
        official_url: source.map(|s| s.url).unwrap_or_default(),
    }))
}

pub fn save_pack_update(conn: &Connection, info: &SkillUpdateInfo) -> AppResult<()> {
    conn.execute(
        "INSERT INTO pack_updates(pack_slug, remote_ref, remote_sha, checked_at, status, message)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(pack_slug) DO UPDATE SET
            remote_ref = excluded.remote_ref, remote_sha = excluded.remote_sha,
            checked_at = excluded.checked_at, status = excluded.status, message = excluded.message",
        params![
            info.slug,
            info.remote_ref,
            info.remote_sha,
            info.checked_at,
            info.status,
            info.message
        ],
    )?;
    Ok(())
}

pub fn remote_head(conn: &Connection, slug: &str) -> AppResult<(String, String)> {
    let row: Option<(String, String)> = conn
        .query_row(
            "SELECT remote_ref, remote_sha FROM pack_updates WHERE pack_slug = ?1",
            params![slug],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    Ok(row.unwrap_or_default())
}

/// Slugs whose last update check found a newer remote commit (V1.3.3 §18.2).
pub fn list_updatable_slugs(conn: &Connection) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT p.slug FROM packs p JOIN pack_updates u ON u.pack_slug = p.slug
         WHERE u.status = 'update_available' ORDER BY p.slug COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn get_pack_version(conn: &Connection, slug: &str) -> AppResult<String> {
    let version: Option<String> = conn
        .query_row(
            "SELECT version FROM packs WHERE slug = ?1",
            params![slug],
            |row| row.get(0),
        )
        .optional()?;
    Ok(version.unwrap_or_default())
}

/// Version declared by the pack's root SKILL.md, used when a legacy backup has no sidecar metadata.
pub fn get_pack_root_version(conn: &Connection, slug: &str) -> AppResult<String> {
    let version: Option<String> = conn
        .query_row(
            "SELECT version FROM skills WHERE pack_slug = ?1 AND rel_dir = '.' LIMIT 1",
            params![slug],
            |row| row.get(0),
        )
        .optional()?;
    Ok(version.unwrap_or_default())
}

pub fn get_app_update_latest(conn: &Connection) -> AppResult<Option<crate::models::AppUpdateInfo>> {
    Ok(meta_get(conn, "app_update_latest")?.and_then(|raw| serde_json::from_str(&raw).ok()))
}

pub fn save_app_update_latest(
    conn: &Connection,
    info: &crate::models::AppUpdateInfo,
) -> AppResult<()> {
    meta_set(conn, "app_update_latest", &serde_json::to_string(info)?)?;
    meta_set(conn, "last_update_check_at", &info.checked_at)?;
    Ok(())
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
            "UPDATE packs SET summary = '处理办公文档', summary_source = 'manual' WHERE slug = 'docx'",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE packs SET summary = '拆分与合并 PDF 文件专用', summary_source = 'manual' WHERE slug = 'pdf'",
            [],
        )
        .unwrap();
        conn.execute(
            "UPDATE packs SET summary = '风险脚本与命令', summary_source = 'manual' WHERE slug = 'weird'",
            [],
        )
        .unwrap();
        rebuild_fts_all(&conn).unwrap();
        let agents = vec![
            AgentDef {
                id: "claude".into(),
                label: "Claude Code".into(),
                path: tmp
                    .path()
                    .join("agents-claude")
                    .to_string_lossy()
                    .to_string(),
            },
            AgentDef {
                id: "codex".into(),
                label: "Codex".into(),
                path: tmp
                    .path()
                    .join("agents-codex")
                    .to_string_lossy()
                    .to_string(),
            },
        ];
        (tmp, conn, agents)
    }

    fn query(agent_ids: &[&str]) -> ListQuery {
        ListQuery {
            agent_ids: agent_ids.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn init_schema_upgrades_legacy_v1_tables_in_place() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            CREATE TABLE packs (
                slug TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                kind TEXT NOT NULL DEFAULT 'skill',
                category TEXT NOT NULL DEFAULT '效率方法',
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
            CREATE TABLE pack_deps (
                pack_slug TEXT NOT NULL,
                requires_slug TEXT NOT NULL,
                kind TEXT NOT NULL,
                reason TEXT NOT NULL DEFAULT '',
                PRIMARY KEY (pack_slug, requires_slug, kind)
            );
            INSERT INTO packs(slug, name, category) VALUES ('docx', 'docx', '文档与办公');
            INSERT INTO pack_deps(pack_slug, requires_slug, kind) VALUES ('docx', 'pdf', 'hard');
            PRAGMA user_version = 1;
            "#,
        )
        .unwrap();
        init_schema(&conn).unwrap();
        for column in [
            "category_source",
            "suitable_agents",
            "suitable_models",
            "profile_source",
        ] {
            assert!(
                table_has_column(&conn, "packs", column).unwrap(),
                "{column}"
            );
        }
        assert!(table_has_column(&conn, "pack_deps", "source").unwrap());
        let (category, source): (String, String) = conn
            .query_row(
                "SELECT category, category_source FROM packs WHERE slug = 'docx'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(category, "文档办公");
        assert_eq!(source, "auto");
        let dep_source: String = conn
            .query_row("SELECT source FROM pack_deps LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(dep_source, "legacy");
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
    }

    #[test]
    fn schema_is_v2_and_migration_upgrades_v1_rows() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        conn.execute(
            "INSERT INTO packs(slug, name, category) VALUES ('docx', 'docx', '科研与学术')",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        migrate_schema(&conn).unwrap();
        let (cat, source): (String, String) = conn
            .query_row(
                "SELECT category, category_source FROM packs WHERE slug = 'docx'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(cat, "文档办公");
        assert_eq!(source, "auto");
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
    }

    #[test]
    fn list_packs_search_filter_and_multi_agent_enabled() {
        let (tmp, conn, agents) = fixture();
        let all = list_packs(&conn, &query(&["claude"]), &agents).unwrap();
        assert_eq!(all.total, 3);
        assert_eq!(all.counts.all, 3);
        assert_eq!(all.counts.risk, 1);
        assert_eq!(all.items[0].name, "docx");

        // Mount pdf on both agents, docx only on claude.
        conn.execute(
            "INSERT INTO mounts(pack_slug, agent_id, mounted_at) VALUES ('pdf','claude','now'),('pdf','codex','now'),('docx','claude','now')",
            [],
        )
        .unwrap();
        let _ = tmp;
        let single = list_packs(&conn, &query(&["claude"]), &agents).unwrap();
        assert_eq!(single.counts.enabled, 2);
        let multi = list_packs(&conn, &query(&["claude", "codex"]), &agents).unwrap();
        assert_eq!(multi.counts.enabled, 1);
        let enabled_filter = list_packs(
            &conn,
            &ListQuery {
                filter: "enabled".into(),
                ..query(&["claude", "codex"])
            },
            &agents,
        )
        .unwrap();
        assert_eq!(enabled_filter.total, 1);
        assert_eq!(enabled_filter.items[0].slug, "pdf");

        let fts = ListQuery {
            query: "拆分与合并".into(),
            ..query(&["claude"])
        };
        let found = list_packs(&conn, &fts, &agents).unwrap();
        assert_eq!(found.total, 1);
        assert_eq!(found.items[0].slug, "pdf");

        let short = ListQuery {
            query: "PDF".into(),
            ..query(&["claude"])
        };
        assert_eq!(list_packs(&conn, &short, &agents).unwrap().total, 1);

        let risky = ListQuery {
            filter: "risk".into(),
            ..query(&["claude"])
        };
        let found = list_packs(&conn, &risky, &agents).unwrap();
        assert_eq!(found.total, 1);
        assert_eq!(found.items[0].slug, "weird");
        let cat = ListQuery {
            category: Some("文档办公".into()),
            ..query(&["claude"])
        };
        let found = list_packs(&conn, &cat, &agents).unwrap();
        assert_eq!(found.total, 2);
        // Categories list is the managed 13-category list (including zero-count ones).
        assert_eq!(found.categories.len(), 13);
        let doc = found
            .categories
            .iter()
            .find(|item| item.name == "文档办公")
            .unwrap();
        assert_eq!(doc.count, 2);

        // V1.3.3 §18.2: updatable count respects the search query; helpers back batch update/rollback.
        assert_eq!(found.counts.updates, 0);
        conn.execute("UPDATE packs SET version = '1.0.0' WHERE slug = 'docx'", [])
            .unwrap();
        assert_eq!(get_pack_version(&conn, "docx").unwrap(), "1.0.0");
        save_pack_update(
            &conn,
            &crate::models::SkillUpdateInfo {
                slug: "docx".into(),
                status: "update_available".into(),
                local_version: "1.0.0".into(),
                remote_sha: "abc".into(),
                remote_ref: "main".into(),
                checked_at: "now".into(),
                message: String::new(),
                official_url: String::new(),
            },
        )
        .unwrap();
        assert_eq!(
            list_updatable_slugs(&conn).unwrap(),
            vec!["docx".to_string()]
        );
        assert_eq!(
            list_packs(&conn, &query(&["claude"]), &agents)
                .unwrap()
                .counts
                .updates,
            1
        );
        assert_eq!(
            list_packs(&conn, &short, &agents).unwrap().counts.updates,
            0
        );
    }

    #[test]
    fn like_wildcards_are_escaped() {
        let (_tmp, conn, agents) = fixture();
        let q = ListQuery {
            query: "100%".into(),
            ..query(&["claude"])
        };
        assert_eq!(list_packs(&conn, &q, &agents).unwrap().total, 0);
    }

    #[test]
    fn list_skills_returns_all_and_filters() {
        let (_tmp, conn, agents) = fixture();
        let res = list_skills(&conn, &query(&["claude"]), &agents).unwrap();
        assert_eq!(res.total, 3);
        let risk = ListQuery {
            filter: "risk".into(),
            ..query(&["claude"])
        };
        assert_eq!(list_skills(&conn, &risk, &agents).unwrap().total, 1);
    }

    #[test]
    fn detail_returns_skills_scripts_findings_and_caps() {
        let (_tmp, conn, agents) = fixture();
        let detail =
            get_pack_detail(&conn, "weird", &["claude".to_string()], &agents, None).unwrap();
        assert_eq!(detail.pack.slug, "weird");
        assert_eq!(detail.skills.len(), 1);
        assert_eq!(detail.scripts.len(), 1);
        assert!(detail.scripts[0].executable);
        assert_eq!(detail.finding_counts.high, 1);
        assert_eq!(detail.finding_total, 1);
        assert!(!detail.findings_truncated);
        let err = get_pack_detail(&conn, "missing", &[], &agents, None).unwrap_err();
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
            ..query(&["claude"])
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
        assert_eq!(stats(&conn, &["claude".to_string()]).unwrap().skills, 2);
        let err = get_pack_detail(&conn, "pdf", &[], &agents, None).unwrap_err();
        assert_eq!(err.code, crate::error::codes::NOT_FOUND);
        assert_eq!(
            list_packs(&conn, &query(&["claude"]), &agents)
                .unwrap()
                .total,
            2
        );
    }

    #[test]
    fn profile_update_persists_manual_category_tags_and_dependencies() {
        let (_tmp, mut conn, agents) = fixture();
        let input = SkillProfileInput {
            slug: "docx".into(),
            category: "文档办公".into(),
            suitable_agents: vec!["Codex".into(), "claude-code".into()],
            suitable_models: vec!["gpt".into()],
            dependencies: vec![crate::models::DependencyInput {
                slug: "pdf".into(),
                kind: "hard".into(),
                reason: "依赖 PDF 工具".into(),
            }],
            metadata: None,
        };
        let result = update_skill_profile(&mut conn, &input).unwrap();
        assert_eq!(result.suitable_agents, vec!["Codex", "claude-code"]);
        assert_eq!(result.dependencies.len(), 1);
        let detail =
            get_pack_detail(&conn, "docx", &["claude".to_string()], &agents, None).unwrap();
        assert_eq!(detail.pack.category_source, "manual");
        assert_eq!(detail.pack.profile_source, "manual");
        assert_eq!(detail.pack.suitable_agents, vec!["Codex", "claude-code"]);
        assert_eq!(detail.dependencies.len(), 1);
        assert_eq!(detail.dependencies[0].source, "manual");

        // Validation failures do not mutate data.
        let mut bad = input.clone();
        bad.dependencies[0].slug = "docx".into();
        assert!(update_skill_profile(&mut conn, &bad).is_err());
        let mut bad_slug = input.clone();
        bad_slug.slug = "missing".into();
        assert_eq!(
            update_skill_profile(&mut conn, &bad_slug).unwrap_err().code,
            crate::error::codes::NOT_FOUND
        );
    }

    #[test]
    fn reclassify_all_resets_auto_categories() {
        let (_tmp, mut conn, _agents) = fixture();
        conn.execute(
            "UPDATE packs SET category = '乱七八糟', category_source = 'manual' WHERE slug = 'docx'",
            [],
        )
        .unwrap();
        let updated = reclassify_all(&mut conn).unwrap();
        assert_eq!(updated, 3);
        let cat: String = conn
            .query_row("SELECT category FROM packs WHERE slug='docx'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(cat, "文档办公");
    }

    #[test]
    fn profile_update_persists_editable_metadata_and_source_link() {
        let (_tmp, mut conn, agents) = fixture();
        let mut input = SkillProfileInput {
            slug: "docx".into(),
            category: "文档办公".into(),
            suitable_agents: vec![],
            suitable_models: vec![],
            dependencies: vec![],
            metadata: Some(crate::models::SkillMetadataInput {
                kind: None,
                name: Some("文档工具箱".into()),
                description: Some("Official toolkit description".into()),
                version: Some("3.0.0".into()),
                license: Some("Apache-2.0".into()),
                source_url: Some("https://github.com/acme/skills/tree/dev/packs/docx".into()),
                branch: None,
                subpath: None,
            }),
        };
        update_skill_profile(&mut conn, &input).unwrap();
        let detail =
            get_pack_detail(&conn, "docx", &["claude".to_string()], &agents, None).unwrap();
        assert_eq!(detail.pack.name, "文档工具箱");
        assert_eq!(detail.pack.description, "Official toolkit description");
        assert_eq!(detail.pack.version, "3.0.0");
        assert_eq!(detail.pack.license, "Apache-2.0");
        assert_eq!(detail.pack.repo, "acme/skills");
        assert_eq!(detail.pack.url, "https://github.com/acme/skills");
        assert_eq!(detail.pack.owner, "acme");
        assert_eq!(detail.pack.repo_slug, "skills");
        assert_eq!(detail.pack.branch, "dev");
        assert_eq!(detail.pack.subpath, "packs/docx");

        // Plain official website link is stored for display but clears GitHub update fields.
        input.metadata.as_mut().unwrap().source_url =
            Some("https://example.com/skills/docx".into());
        update_skill_profile(&mut conn, &input).unwrap();
        let detail =
            get_pack_detail(&conn, "docx", &["claude".to_string()], &agents, None).unwrap();
        assert_eq!(detail.pack.url, "https://example.com/skills/docx");
        assert_eq!(detail.pack.repo, "https://example.com/skills/docx");
        assert!(detail.pack.owner.is_empty());
        assert!(detail.pack.repo_slug.is_empty());
        assert!(detail.pack.branch.is_empty());

        // Explicit empty link clears all source fields.
        input.metadata.as_mut().unwrap().source_url = Some(String::new());
        update_skill_profile(&mut conn, &input).unwrap();
        let detail =
            get_pack_detail(&conn, "docx", &["claude".to_string()], &agents, None).unwrap();
        assert!(detail.pack.url.is_empty());
        assert!(detail.pack.repo.is_empty());

        // Invalid links and empty names are rejected without mutating.
        input.metadata.as_mut().unwrap().source_url = Some("ftp://example.com/skill".into());
        assert_eq!(
            update_skill_profile(&mut conn, &input).unwrap_err().code,
            crate::error::codes::INVALID_ARGUMENT
        );
        input.metadata.as_mut().unwrap().source_url = Some(String::new());
        input.metadata.as_mut().unwrap().name = Some("  ".into());
        assert_eq!(
            update_skill_profile(&mut conn, &input).unwrap_err().code,
            crate::error::codes::INVALID_ARGUMENT
        );
    }

    #[test]
    fn metadata_import_updates_valid_entries_and_isolates_failures() {
        let (_tmp, mut conn, agents) = fixture();
        let payload = r#"{
            "skills": [
                {
                    "slug": "docx",
                    "name": "DOCX 工具",
                    "summary": "处理 Word 文档。",
                    "description": "Word toolkit",
                    "version": "1.2.0",
                    "license": "MIT",
                    "category": "文档办公",
                    "suitableAgents": ["claude-code", "codex"],
                    "suitableModels": ["claude"],
                    "dependencies": [{"slug": "pdf", "kind": "soft", "reason": "导出 PDF"}],
                    "sourceUrl": "https://github.com/acme/docx",
                    "branch": "main",
                    "subpath": "skills/docx"
                },
                {"slug": "missing-skill", "summary": "不会成功"},
                {"slug": "pdf", "dependencies": [{"slug": "nope", "kind": "hard", "reason": "bad"}]}
            ]
        }"#;
        let result = import_skill_metadata_json(&mut conn, payload).unwrap();
        assert_eq!(result.succeeded, vec!["docx"]);
        assert_eq!(result.failed.len(), 2);
        assert_eq!(result.failed[0].slug, "missing-skill");
        assert_eq!(result.failed[0].error.code, crate::error::codes::NOT_FOUND);
        assert_eq!(result.failed[1].slug, "pdf");
        assert_eq!(
            result.failed[1].error.code,
            crate::error::codes::INVALID_ARGUMENT
        );
        let detail =
            get_pack_detail(&conn, "docx", &["claude".to_string()], &agents, None).unwrap();
        assert_eq!(detail.pack.name, "DOCX 工具");
        assert_eq!(detail.pack.summary, "处理 Word 文档。");
        assert_eq!(detail.pack.summary_source, "manual");
        assert_eq!(detail.pack.description, "Word toolkit");
        assert_eq!(detail.pack.version, "1.2.0");
        assert_eq!(detail.pack.license, "MIT");
        assert_eq!(detail.pack.category, "文档办公");
        assert_eq!(detail.pack.suitable_agents, vec!["claude-code", "codex"]);
        assert_eq!(detail.pack.suitable_models, vec!["claude"]);
        assert_eq!(detail.pack.owner, "acme");
        assert_eq!(detail.pack.repo_slug, "docx");
        assert_eq!(detail.pack.branch, "main");
        assert_eq!(detail.pack.subpath, "skills/docx");
        assert_eq!(detail.dependencies.len(), 1);
        assert_eq!(detail.dependencies[0].slug, "pdf");
        assert_eq!(detail.dependencies[0].source, "manual");
        // The failed pdf entry must not have had its dependencies mutated.
        let pdf = get_pack_detail(&conn, "pdf", &["claude".to_string()], &agents, None).unwrap();
        assert!(pdf.dependencies.is_empty());
        assert!(import_skill_metadata_json(&mut conn, "not json").is_err());
        assert!(import_skill_metadata_json(&mut conn, "[]").is_err());
    }

    #[test]
    fn v2_migration_backfills_empty_pack_metadata_from_skills() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("skillmanager.db");
        {
            let conn = open_database(&path).unwrap();
            conn.execute_batch(
                "INSERT INTO packs(slug, name, kind, category, description, version, license)
                 VALUES ('legacy-skill', 'legacy-skill', 'skill', '软件开发', '', '', '');
                 INSERT INTO skills(id, pack_slug, name, mount, rel_dir, dir_path, description, version, license)
                 VALUES ('legacy-skill/.', 'legacy-skill', 'legacy-skill', 'legacy-skill', '.', 'legacy-skill', '旧库描述', '1.0.0', 'MIT');
                 UPDATE packs SET description = '', version = '', license = '';
                 PRAGMA user_version = 2;",
            )
            .unwrap();
        }
        let conn = open_database(&path).unwrap();
        let (description, version, license): (String, String, String) = conn
            .query_row(
                "SELECT description, version, license FROM packs WHERE slug = 'legacy-skill'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(description, "旧库描述");
        assert_eq!(version, "1.0.0");
        assert_eq!(license, "MIT");
    }

    #[test]
    fn kind_auto_detection_manual_override_and_rescan() {
        let (tmp, mut conn, _agents) = fixture();
        // fixture 的每个技能只有一个（嵌套的）SKILL.md → 自动判定为技能。
        let kinds: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT kind FROM packs ORDER BY slug")
                .unwrap();
            let rows = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            rows
        };
        assert_eq!(kinds, vec!["skill", "skill", "skill"]);

        // 多个 SKILL.md 的合集目录 → 技能包。
        let packs_dir = tmp.path().join("vault").join("_packs");
        let solo = packs_dir.join("solo");
        std::fs::create_dir_all(solo.join("skills").join("a")).unwrap();
        std::fs::create_dir_all(solo.join("skills").join("b")).unwrap();
        for sub in ["a", "b"] {
            std::fs::write(
                solo.join("skills").join(sub).join("SKILL.md"),
                format!("---\nname: {sub}\ndescription: single\n---\n\n# {sub}\n"),
            )
            .unwrap();
        }
        let fps = get_fingerprints(&conn).unwrap();
        let outcome = scan_packs(&packs_dir, &fps, false, |_| {}).unwrap();
        apply_scan(&mut conn, &outcome, false).unwrap();
        let solo_kind: String = conn
            .query_row("SELECT kind FROM packs WHERE slug = 'solo'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(solo_kind, "bundle");

        // 手动改为技能后，重扫不覆盖。
        conn.execute(
            "UPDATE packs SET kind = 'skill', kind_source = 'manual' WHERE slug = 'solo'",
            [],
        )
        .unwrap();
        std::fs::write(
            solo.join("skills").join("a").join("SKILL.md"),
            "---\nname: a\ndescription: changed\n---\n\n# a v2\n",
        )
        .unwrap();
        let fps = get_fingerprints(&conn).unwrap();
        let outcome = scan_packs(&packs_dir, &fps, false, |_| {}).unwrap();
        apply_scan(&mut conn, &outcome, false).unwrap();
        let (kind, source): (String, String) = conn
            .query_row(
                "SELECT kind, kind_source FROM packs WHERE slug = 'solo'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(kind, "skill");
        assert_eq!(source, "manual");
    }

    #[test]
    fn metadata_kind_edit_import_and_validation() {
        let (_tmp, mut conn, agents) = fixture();
        let input = SkillProfileInput {
            slug: "docx".into(),
            category: "文档办公".into(),
            suitable_agents: vec![],
            suitable_models: vec![],
            dependencies: vec![],
            metadata: Some(crate::models::SkillMetadataInput {
                kind: Some("bundle".into()),
                name: None,
                description: None,
                version: None,
                license: None,
                source_url: None,
                branch: None,
                subpath: None,
            }),
        };
        update_skill_profile(&mut conn, &input).unwrap();
        let detail =
            get_pack_detail(&conn, "docx", &["claude".to_string()], &agents, None).unwrap();
        assert_eq!(detail.pack.kind, "bundle");
        assert_eq!(detail.pack.kind_source, "manual");

        let mut bad = input.clone();
        bad.metadata.as_mut().unwrap().kind = Some("plugin".into());
        assert_eq!(
            update_skill_profile(&mut conn, &bad).unwrap_err().code,
            crate::error::codes::INVALID_ARGUMENT
        );

        // 批量导入：pack 别名 → bundle；非法 kind 只失败该条目。
        let payload = r#"[
            {"slug": "pdf", "kind": "pack"},
            {"slug": "weird", "kind": "plugin"}
        ]"#;
        let result = import_skill_metadata_json(&mut conn, payload).unwrap();
        assert_eq!(result.succeeded, vec!["pdf".to_string()]);
        assert_eq!(result.failed.len(), 1);
        assert_eq!(result.failed[0].slug, "weird");
        let (kind, source): (String, String) = conn
            .query_row(
                "SELECT kind, kind_source FROM packs WHERE slug = 'pdf'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(kind, "bundle");
        assert_eq!(source, "manual");
    }

    #[test]
    fn v3_migration_derives_kind_from_skill_count() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("skillmanager.db");
        {
            let conn = open_database(&path).unwrap();
            conn.execute_batch(
                "INSERT INTO packs(slug, name, kind, skill_count) VALUES
                    ('solo', 'solo', 'skill', 1),
                    ('collection', 'collection', 'skill', 3),
                    ('wrapped', 'wrapped', 'skill', 1),
                    ('_companions', '_companions', 'skill', 2),
                    ('hand-typed', 'hand-typed', 'bundle', 1);
                 INSERT INTO skills(id, pack_slug, name, mount, rel_dir, dir_path) VALUES
                    ('solo/.', 'solo', 'solo', 'solo', '.', 'solo'),
                    ('collection/a', 'collection', 'a', 'collection-a', 'skills/a', 'collection/skills/a'),
                    ('wrapped/b', 'wrapped', 'b', 'wrapped-b', 'skills/b', 'wrapped/skills/b'),
                    ('_companions/.', '_companions', '_companions', '_companions', '.', '_companions'),
                    ('hand-typed/.', 'hand-typed', 'hand-typed', 'hand-typed', '.', 'hand-typed');
                 UPDATE packs SET kind_source = 'manual' WHERE slug = 'hand-typed';
                 PRAGMA user_version = 3;",
            )
            .unwrap();
        }
        let conn = open_database(&path).unwrap();
        let kinds: Vec<(String, String)> = {
            let mut stmt = conn
                .prepare("SELECT slug, kind FROM packs ORDER BY slug")
                .unwrap();
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            rows
        };
        assert_eq!(
            kinds,
            vec![
                ("_companions".to_string(), "companion".to_string()),
                ("collection".to_string(), "bundle".to_string()),
                ("hand-typed".to_string(), "bundle".to_string()),
                ("solo".to_string(), "skill".to_string()),
                ("wrapped".to_string(), "skill".to_string()),
            ]
        );
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
    }

    #[test]
    fn prefs_roundtrip_sanitizes_agents_and_interval() {
        let (_tmp, conn, agents) = fixture();
        let defaults = load_prefs(&conn, &agents).unwrap();
        assert!(!defaults.auto_check_updates);
        assert!(!defaults.auto_update_download);
        assert!(!defaults.keep_tray);
        assert!(!defaults.autostart);
        assert_eq!(defaults.auto_check_interval_days, 3);
        assert!(defaults.last_skill_scan_at.is_none());
        let prefs = Prefs {
            visible_agents: vec!["codex".into(), "ghost".into()],
            selected_agents: vec!["claude".into(), "codex".into()],
            theme: "neon".into(),
            auto_check_updates: true,
            auto_check_interval_days: 99,
            auto_update_download: true,
            update_repo: " owner/repo ".into(),
            last_update_check_at: None,
            last_skill_scan_at: Some("2026-12-23 10:00:00".into()),
            keep_tray: true,
            autostart: true,
        };
        let saved = save_prefs(&conn, &prefs, &agents).unwrap();
        assert_eq!(saved.visible_agents, vec!["codex"]);
        assert_eq!(saved.selected_agents, vec!["codex"]);
        assert_eq!(saved.theme, "system");
        assert_eq!(saved.auto_check_interval_days, 99);
        assert_eq!(saved.update_repo, "owner/repo");
        assert_eq!(
            saved.last_skill_scan_at.as_deref(),
            Some("2026-12-23 10:00:00")
        );
        assert!(saved.keep_tray);
        assert!(saved.autostart);
        assert!(validate_update_repo("bad").is_err());
        assert!(validate_update_repo("owner/repo").is_ok());
        assert!(validate_update_repo("").is_ok());

        let mut zero = prefs.clone();
        zero.auto_check_interval_days = 0;
        assert_eq!(
            save_prefs(&conn, &zero, &agents)
                .unwrap()
                .auto_check_interval_days,
            1
        );
        zero.auto_check_interval_days = 9999;
        assert_eq!(
            save_prefs(&conn, &zero, &agents)
                .unwrap()
                .auto_check_interval_days,
            365
        );
    }

    #[test]
    fn category_management_add_rename_delete_updates_packs() {
        let (_tmp, conn, _agents) = fixture();
        let defaults = category_counts(&conn).unwrap();
        assert_eq!(defaults.len(), 13);
        assert!(defaults
            .iter()
            .any(|c| c.name == "效率方法" && c.count == 0));
        assert!(defaults
            .iter()
            .any(|c| c.name == "文档办公" && c.count >= 1));

        let after_add = add_category(&conn, " 我的分类 ").unwrap();
        assert!(after_add
            .iter()
            .any(|c| c.name == "我的分类" && c.count == 0));
        assert_eq!(
            add_category(&conn, "我的分类").unwrap_err().code,
            crate::error::codes::INVALID_ARGUMENT
        );
        assert_eq!(
            add_category(&conn, "   ").unwrap_err().code,
            crate::error::codes::INVALID_ARGUMENT
        );

        conn.execute(
            "UPDATE packs SET category = '我的分类', category_source = 'manual' WHERE slug = 'docx'",
            [],
        )
        .unwrap();
        let after_rename = rename_category(&conn, "我的分类", "自用分类").unwrap();
        assert!(after_rename
            .iter()
            .any(|c| c.name == "自用分类" && c.count == 1));
        assert!(!after_rename.iter().any(|c| c.name == "我的分类"));
        let cat: String = conn
            .query_row("SELECT category FROM packs WHERE slug = 'docx'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(cat, "自用分类");
        assert_eq!(
            rename_category(&conn, "自用分类", "效率方法")
                .unwrap_err()
                .code,
            crate::error::codes::INVALID_ARGUMENT
        );

        let after_delete = delete_category(&conn, "自用分类").unwrap();
        assert!(!after_delete.iter().any(|c| c.name == "自用分类"));
        let (cat, source): (String, String) = conn
            .query_row(
                "SELECT category, category_source FROM packs WHERE slug = 'docx'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(cat, "效率方法");
        assert_eq!(source, "auto");
        assert_eq!(
            delete_category(&conn, "不存在").unwrap_err().code,
            crate::error::codes::NOT_FOUND
        );

        // The last remaining category cannot be deleted.
        meta_set(&conn, "categories", r#"["唯一分类"]"#).unwrap();
        assert_eq!(
            delete_category(&conn, "唯一分类").unwrap_err().code,
            crate::error::codes::INVALID_ARGUMENT
        );
    }

    #[test]
    fn schema_v5_adds_skill_summaries_table_in_place() {
        let (_tmp, conn, _agents) = fixture();
        conn.execute_batch("DROP TABLE skill_summaries; PRAGMA user_version = 4;")
            .unwrap();
        migrate_schema(&conn).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 5);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM skill_summaries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn skill_summaries_persist_across_rescan_and_validate_length() {
        let (tmp, mut conn, agents) = fixture();
        let packs = tmp.path().join("vault").join("_packs");
        let skill_id = "docx/skills/main".to_string();
        let saved =
            update_skill_summary(&conn, &skill_id, "  生成与编辑 Word 文档的简述。  ").unwrap();
        assert_eq!(saved.id, skill_id);
        assert_eq!(saved.summary, "生成与编辑 Word 文档的简述。");
        assert_eq!(saved.summary_source, "manual");
        assert!(saved.summary_updated_at.is_some());
        let selected = vec!["claude".to_string()];
        let detail = get_pack_detail(&conn, "docx", &selected, &agents, Some(tmp.path())).unwrap();
        assert_eq!(detail.skills[0].summary, "生成与编辑 Word 文档的简述。");
        let doc = get_skill_document(&conn, &skill_id).unwrap();
        assert_eq!(doc.summary, "生成与编辑 Word 文档的简述。");

        // Rescanning rebuilds `skills` rows but must keep the saved summary.
        let outcome = scan_packs(&packs, &HashMap::new(), true, |_| {}).unwrap();
        apply_scan(&mut conn, &outcome, true).unwrap();
        let detail = get_pack_detail(&conn, "docx", &selected, &agents, Some(tmp.path())).unwrap();
        assert_eq!(detail.skills[0].summary, "生成与编辑 Word 文档的简述。");

        // Length limit: 200 chars ok, 201 rejected; empty string clears the record.
        let ok = "字".repeat(MAX_SKILL_SUMMARY_CHARS);
        assert_eq!(
            update_skill_summary(&conn, &skill_id, &ok).unwrap().summary,
            ok
        );
        let too_long = "字".repeat(MAX_SKILL_SUMMARY_CHARS + 1);
        assert_eq!(
            update_skill_summary(&conn, &skill_id, &too_long)
                .unwrap_err()
                .code,
            crate::error::codes::INVALID_ARGUMENT
        );
        let cleared = update_skill_summary(&conn, &skill_id, "   ").unwrap();
        assert_eq!(cleared.summary, "");
        assert!(cleared.summary_updated_at.is_none());
        assert_eq!(get_skill_summary(&conn, "docx", "skills/main").unwrap(), "");
        assert_eq!(
            update_skill_summary(&conn, "missing/skills/main", "x")
                .unwrap_err()
                .code,
            crate::error::codes::NOT_FOUND
        );
    }

    #[test]
    fn skill_summary_import_isolates_failures() {
        let (_tmp, conn, _agents) = fixture();
        let json = r#"[
            {"relDir": "skills/main", "summary": "导入的 Word 简述"},
            {"relDir": "skills/missing", "summary": "没有这个子技能"},
            {"summary": "缺少 relDir"},
            {"relDir": "skills/main", "summary": ""}
        ]"#;
        let result = import_skill_summaries_json(&conn, "docx", json).unwrap();
        assert_eq!(result.succeeded.len(), 2);
        assert!(result.succeeded.iter().all(|slug| slug == "skills/main"));
        assert_eq!(result.failed.len(), 2);
        assert!(result
            .failed
            .iter()
            .any(|item| item.slug == "skills/missing"));
        assert!(result
            .failed
            .iter()
            .any(|item| item.slug == "(缺少 relDir)"));
        // The last entry cleared the summary written by the first one.
        assert_eq!(get_skill_summary(&conn, "docx", "skills/main").unwrap(), "");

        let wrap = r#"{"skills":[{"relDir":"skills/main","summary":"包装对象里的简述"}]}"#;
        let result = import_skill_summaries_json(&conn, "docx", wrap).unwrap();
        assert_eq!(result.succeeded, vec!["skills/main".to_string()]);
        assert_eq!(
            get_skill_summary(&conn, "docx", "skills/main").unwrap(),
            "包装对象里的简述"
        );
        let (_, source, _) = get_skill_summary_record(&conn, "docx", "skills/main").unwrap();
        assert_eq!(source, "ai");
        assert_eq!(
            import_skill_summaries_json(&conn, "missing", "[]")
                .unwrap_err()
                .code,
            crate::error::codes::NOT_FOUND
        );
    }

    #[test]
    fn list_packs_exposes_metadata_fields_for_batch_prompt() {
        let (_tmp, conn, agents) = fixture();
        conn.execute(
            "UPDATE packs SET description = '官方描述', url = 'https://github.com/o/r', branch = 'main', subpath = 'skills/docx' WHERE slug = 'docx'",
            [],
        )
        .unwrap();
        let all = list_packs(&conn, &query(&["claude"]), &agents).unwrap();
        let docx = all.items.iter().find(|item| item.slug == "docx").unwrap();
        assert_eq!(docx.description, "官方描述");
        assert_eq!(docx.url, "https://github.com/o/r");
        assert_eq!(docx.branch, "main");
        assert_eq!(docx.subpath, "skills/docx");
        let pdf = all.items.iter().find(|item| item.slug == "pdf").unwrap();
        assert_eq!(pdf.url, "");
    }
}
