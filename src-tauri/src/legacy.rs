use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection};
use serde_json::Value;

use crate::deps::seed_manual_deps;

#[derive(Debug, Clone, Default)]
pub struct LegacyPack {
    pub slug: String,
    pub name: String,
    pub kind: String,
    pub category: String,
    pub summary: String,
    pub summary_source: String,
    pub description: String,
    pub version: String,
    pub license: String,
    pub repo: String,
    pub url: String,
    pub owner: String,
    pub repo_slug: String,
    pub branch: String,
    pub subpath: String,
    pub ready: String,
    pub avail: String,
}

#[derive(Debug, Clone)]
pub struct LegacySkill {
    pub id: String,
    pub pack_slug: String,
    pub name: String,
    pub mount: String,
    pub rel_dir: String,
    pub dir_path: String,
    pub description: String,
    pub version: String,
    pub license: String,
    pub chars: usize,
    pub files: usize,
    pub hash: String,
    pub mtime: i64,
}

#[derive(Debug, Clone, Default)]
pub struct LegacyMeta {
    pub source_dir: PathBuf,
    pub packs: HashMap<String, LegacyPack>,
    pub skills: Vec<LegacySkill>,
}

fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn number(value: Option<&Value>) -> f64 {
    value.and_then(Value::as_f64).unwrap_or(0.0)
}

fn find_legacy_dir(workspace_root: &Path) -> Option<PathBuf> {
    let mut search_dirs = vec![workspace_root.to_path_buf()];
    let archived = workspace_root.join("_archive").join("legacy-v0.1.8");
    if archived.is_dir() {
        search_dirs.push(archived);
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    for dir in search_dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir()
                && name.starts_with("SkillManager_V")
                && path.join("catalog.json").is_file()
            {
                candidates.push(path);
            }
        }
    }
    candidates.sort();
    candidates.pop()
}

fn resolve_edge_target(
    target: &str,
    by_mount: &HashMap<String, (String, String)>,
    by_pack_name: &HashMap<(String, String), String>,
) -> Option<String> {
    if let Some((pack, _)) = by_mount.get(target) {
        return Some(pack.clone());
    }
    if let Some((pack, name)) = target.split_once(':') {
        if let Some(found) = by_pack_name.get(&(pack.to_string(), name.to_string())) {
            return Some(found.clone());
        }
        return Some(pack.to_string());
    }
    None
}

/// Reads legacy metadata files without writing anything into the workspace.
pub fn load_legacy_meta(workspace_root: &Path) -> Option<LegacyMeta> {
    let source_dir = find_legacy_dir(workspace_root)?;
    let meta_json: Value = std::fs::read_to_string(source_dir.join("packs_meta.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    let zh_json: Value = std::fs::read_to_string(source_dir.join("packs_zh.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    let catalog_json: Value = std::fs::read_to_string(source_dir.join("catalog.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())?;

    let mut packs: HashMap<String, LegacyPack> = HashMap::new();

    if let Some(cat_packs) = catalog_json.get("packs").and_then(Value::as_array) {
        for item in cat_packs {
            let slug = text(item.get("slug"));
            if slug.is_empty() {
                continue;
            }
            packs.entry(slug.clone()).or_insert_with(|| LegacyPack {
                slug: slug.clone(),
                name: text(item.get("name")),
                kind: item
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("skill")
                    .to_string(),
                ..Default::default()
            });
        }
    }

    let meta_packs = meta_json.get("packs").and_then(Value::as_object);
    if let Some(map) = meta_packs {
        for (slug, item) in map {
            let entry = packs.entry(slug.clone()).or_insert_with(|| LegacyPack {
                slug: slug.clone(),
                name: text(item.get("name")),
                kind: item
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("skill")
                    .to_string(),
                ..Default::default()
            });
            if entry.name.is_empty() {
                entry.name = text(item.get("name"));
            }
            if let Some(kind) = item.get("kind").and_then(Value::as_str) {
                entry.kind = kind.to_string();
            }
            entry.summary_source = text(item.get("summary_source"));
            entry.version = text(item.get("version"));
            entry.license = text(item.get("license"));
            entry.repo = text(item.get("repo"));
            entry.url = text(item.get("url"));
            entry.owner = text(item.get("owner"));
            entry.repo_slug = text(item.get("repo_slug"));
            entry.branch = text(item.get("branch"));
            entry.subpath = text(item.get("subpath"));
            entry.ready = text(item.get("ready"));
            entry.avail = text(item.get("avail"));
        }
    }

    if let Some(map) = zh_json.as_object() {
        for (slug, item) in map {
            let Some(entry) = packs.get_mut(slug) else {
                continue;
            };
            let summary = text(item.get("summary"));
            if !summary.is_empty() {
                entry.summary = summary;
            }
            entry.summary_source = text(item.get("src"));
            let zh = text(item.get("zh"));
            if !zh.is_empty() {
                entry.description = zh;
            }
            if entry.version.is_empty() {
                entry.version = text(item.get("ver"));
            }
            if entry.license.is_empty() {
                entry.license = text(item.get("license"));
            }
            if entry.repo.is_empty() {
                entry.repo = text(item.get("repo"));
            }
            if entry.url.is_empty() {
                entry.url = text(item.get("url"));
            }
            if entry.ready.is_empty() {
                entry.ready = text(item.get("ready"));
            }
            if entry.avail.is_empty() {
                entry.avail = text(item.get("avail"));
            }
        }
    }

    let mut skills: Vec<LegacySkill> = Vec::new();
    if let Some(cat_skills) = catalog_json.get("skills").and_then(Value::as_array) {
        for item in cat_skills {
            let id = text(item.get("id"));
            let pack_slug = text(item.get("pack"));
            if id.is_empty() || pack_slug.is_empty() {
                continue;
            }
            let name = text(item.get("name"));
            let mount = text(item.get("mount"));
            let rel_dir = id
                .split_once('/')
                .map(|(_, rest)| rest.to_string())
                .unwrap_or_else(|| ".".to_string());
            let cat = text(item.get("cat"));
            if let Some(pack) = packs.get_mut(&pack_slug) {
                if pack.category.is_empty() && !cat.is_empty() {
                    pack.category = cat;
                }
            }
            skills.push(LegacySkill {
                id,
                pack_slug,
                name,
                mount,
                rel_dir,
                dir_path: text(item.get("dir")),
                description: text(item.get("desc")),
                version: text(item.get("version")),
                license: text(item.get("license")),
                chars: number(item.get("chars")) as usize,
                files: number(item.get("files")) as usize,
                hash: text(item.get("hash")),
                mtime: (number(item.get("mtime")) * 1000.0) as i64,
            });
        }
    }

    Some(LegacyMeta {
        source_dir,
        packs,
        skills,
    })
}

/// Imports legacy metadata into an empty DB. Returns the number of packs imported.
pub fn import_legacy(conn: &mut Connection, workspace_root: &Path) -> Option<usize> {
    let already: i64 = conn
        .query_row("SELECT COUNT(*) FROM packs", [], |row| row.get(0))
        .unwrap_or(0);
    if already > 0 {
        return None;
    }
    let meta_path = find_legacy_dir(workspace_root)?;
    let meta_json: Value = std::fs::read_to_string(meta_path.join("packs_meta.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    let zh_json: Value = std::fs::read_to_string(meta_path.join("packs_zh.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    let catalog_json: Value = std::fs::read_to_string(meta_path.join("catalog.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())?;

    let mut pack_names: HashMap<String, (String, String)> = HashMap::new();
    if let Some(list) = catalog_json.get("packs").and_then(Value::as_array) {
        for item in list {
            let slug = text(item.get("slug"));
            if slug.is_empty() {
                continue;
            }
            pack_names.insert(
                slug.clone(),
                (
                    text(item.get("name")),
                    item.get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or("skill")
                        .to_string(),
                ),
            );
        }
    }

    let mut pack_rows: Vec<LegacyPack> = Vec::new();
    for (slug, (cat_name, kind)) in &pack_names {
        let mp = meta_json
            .get("packs")
            .and_then(|p| p.get(slug))
            .cloned()
            .unwrap_or(Value::Null);
        let zp = zh_json.get(slug).cloned().unwrap_or(Value::Null);
        let zh_zh = text(zp.get("zh"));
        let meta_name = text(mp.get("name"));
        pack_rows.push(LegacyPack {
            slug: slug.clone(),
            name: if meta_name.is_empty() {
                cat_name.clone()
            } else {
                meta_name
            },
            kind: mp
                .get("kind")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| kind.clone()),
            category: String::new(),
            summary: text(zp.get("summary")),
            summary_source: text(zp.get("src")),
            description: if zh_zh.is_empty() {
                text(zp.get("zh"))
            } else {
                zh_zh
            },
            version: {
                let v = text(zp.get("ver"));
                if v.is_empty() {
                    text(mp.get("version"))
                } else {
                    v
                }
            },
            license: {
                let v = text(zp.get("license"));
                if v.is_empty() {
                    text(mp.get("license"))
                } else {
                    v
                }
            },
            repo: {
                let v = text(zp.get("repo"));
                if v.is_empty() {
                    text(mp.get("repo"))
                } else {
                    v
                }
            },
            url: {
                let v = text(zp.get("url"));
                if v.is_empty() {
                    text(mp.get("url"))
                } else {
                    v
                }
            },
            owner: text(mp.get("owner")),
            repo_slug: text(mp.get("repo_slug")),
            branch: text(mp.get("branch")),
            subpath: text(mp.get("subpath")),
            ready: {
                let v = text(zp.get("ready"));
                if v.is_empty() {
                    text(mp.get("ready"))
                } else {
                    v
                }
            },
            avail: {
                let v = text(zp.get("avail"));
                if v.is_empty() {
                    text(mp.get("avail"))
                } else {
                    v
                }
            },
        });
    }

    let mut skills: Vec<LegacySkill> = Vec::new();
    let mut by_mount: HashMap<String, (String, String)> = HashMap::new();
    let mut by_pack_name: HashMap<(String, String), String> = HashMap::new();
    let mut pack_cat: HashMap<String, String> = HashMap::new();
    if let Some(list) = catalog_json.get("skills").and_then(Value::as_array) {
        for item in list {
            let id = text(item.get("id"));
            let pack_slug = text(item.get("pack"));
            if id.is_empty() || pack_slug.is_empty() {
                continue;
            }
            let name = text(item.get("name"));
            let mount = text(item.get("mount"));
            let rel_dir = id
                .split_once('/')
                .map(|(_, rest)| rest.to_string())
                .unwrap_or_else(|| ".".to_string());
            let cat = text(item.get("cat"));
            if !cat.is_empty() {
                pack_cat.entry(pack_slug.clone()).or_insert(cat);
            }
            if !mount.is_empty() {
                by_mount.insert(mount.clone(), (pack_slug.clone(), name.clone()));
                by_pack_name.insert((pack_slug.clone(), name.clone()), pack_slug.clone());
                by_pack_name.insert((pack_slug.clone(), mount.clone()), pack_slug.clone());
            }
            skills.push(LegacySkill {
                id,
                pack_slug,
                name,
                mount,
                rel_dir,
                dir_path: text(item.get("dir")),
                description: text(item.get("desc")),
                version: text(item.get("version")),
                license: text(item.get("license")),
                chars: number(item.get("chars")) as usize,
                files: number(item.get("files")) as usize,
                hash: text(item.get("hash")),
                mtime: (number(item.get("mtime")) * 1000.0) as i64,
            });
        }
    }
    for pack in &mut pack_rows {
        pack.category = pack_cat
            .get(&pack.slug)
            .cloned()
            .unwrap_or_else(|| "未分类".to_string());
    }

    // Resolve auto edges (mount -> pack) into hard pack dependencies.
    let mut auto_deps: HashSet<(String, String)> = HashSet::new();
    if let Ok(deps_raw) = std::fs::read_to_string(meta_path.join("deps_auto.json")) {
        if let Ok(deps_json) = serde_json::from_str::<Value>(&deps_raw) {
            if let Some(edges) = deps_json.get("edges").and_then(Value::as_object) {
                for (src_mount, targets) in edges {
                    let Some((src_pack, _)) = by_mount.get(src_mount) else {
                        continue;
                    };
                    let Some(list) = targets.as_array() else {
                        continue;
                    };
                    for target in list {
                        let Some(t) = target.as_str() else { continue };
                        let Some(dep_pack) = resolve_edge_target(t, &by_mount, &by_pack_name)
                        else {
                            continue;
                        };
                        if &dep_pack != src_pack {
                            auto_deps.insert((src_pack.clone(), dep_pack));
                        }
                    }
                }
            }
        }
    }

    let tx = conn.transaction().ok()?;
    let mut count = 0usize;
    for pack in &pack_rows {
        let skill_count = skills.iter().filter(|s| s.pack_slug == pack.slug).count();
        let file_count: usize = skills
            .iter()
            .filter(|s| s.pack_slug == pack.slug)
            .map(|s| s.files)
            .sum();
        let char_count: usize = skills
            .iter()
            .filter(|s| s.pack_slug == pack.slug)
            .map(|s| s.chars)
            .sum();
        let inserted = tx
            .execute(
                "INSERT OR IGNORE INTO packs(
                    slug, name, kind, category, summary, summary_source, description,
                    version, license, repo, url, owner, repo_slug, branch, subpath,
                    ready, avail, skill_count, file_count, char_count, risk_level, risk_score, fingerprint
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,'none',0,'')",
                params![
                    pack.slug,
                    pack.name,
                    pack.kind,
                    pack.category,
                    pack.summary,
                    pack.summary_source,
                    pack.description,
                    pack.version,
                    pack.license,
                    pack.repo,
                    pack.url,
                    pack.owner,
                    pack.repo_slug,
                    pack.branch,
                    pack.subpath,
                    pack.ready,
                    pack.avail,
                    skill_count as i64,
                    file_count as i64,
                    char_count as i64,
                ],
            )
            .ok()?;
        count += inserted;
    }
    for skill in &skills {
        let exists: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM packs WHERE slug = ?1",
                params![skill.pack_slug],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if exists == 0 || skill.mount.is_empty() {
            continue;
        }
        let _ = tx.execute(
            "INSERT OR IGNORE INTO skills(
                id, pack_slug, name, mount, rel_dir, dir_path, description, version, license,
                allowed_tools, chars, files, hash, mtime, body, truncated, risk_level
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,'',?10,?11,?12,?13,'',0,'none')",
            params![
                skill.id,
                skill.pack_slug,
                skill.name,
                skill.mount,
                skill.rel_dir,
                skill.dir_path,
                skill.description,
                skill.version,
                skill.license,
                skill.chars as i64,
                skill.files as i64,
                skill.hash,
                skill.mtime,
            ],
        );
    }
    for (src, dep) in &auto_deps {
        let _ = tx.execute(
            "INSERT OR IGNORE INTO pack_deps(pack_slug, requires_slug, kind, reason)
             VALUES (?1, ?2, 'hard', '旧版 deps_auto.json 识别的硬引用')",
            params![src, dep],
        );
    }
    tx.commit().ok()?;
    let _ = seed_manual_deps(conn);
    Some(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_legacy_metadata_read_only_and_imports() {
        let tmp = tempfile::tempdir().unwrap();
        let legacy = tmp.path().join("SkillManager_V0.1.8");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(
            legacy.join("catalog.json"),
            serde_json::json!({
                "packs": [{"slug": "alpha", "name": "alpha", "kind": "skill"}],
                "skills": [
                    {"id": "alpha/.", "pack": "alpha", "name": "alpha", "mount": "alpha", "dir": "C:/x/vault/_packs/alpha", "cat": "元技能与效率", "chars": 100, "files": 2, "hash": "abc", "mtime": 1.0}
                ]
            })
            .to_string(),
        )
        .unwrap();
        std::fs::write(
            legacy.join("packs_meta.json"),
            serde_json::json!({"packs": {"alpha": {"slug": "alpha", "name": "alpha", "kind": "skill", "url": "https://github.com/a/b", "owner": "a", "repo_slug": "b"}}}).to_string(),
        )
        .unwrap();
        std::fs::write(
            legacy.join("packs_zh.json"),
            serde_json::json!({"alpha": {"summary": "中文概述", "src": "ai-official", "zh": "官方定位"}}).to_string(),
        )
        .unwrap();
        std::fs::write(
            legacy.join("deps_auto.json"),
            serde_json::json!({"edges": {}}).to_string(),
        )
        .unwrap();

        let meta = load_legacy_meta(tmp.path()).unwrap();
        assert_eq!(meta.packs["alpha"].summary, "中文概述");
        assert_eq!(meta.packs["alpha"].category, "元技能与效率");

        let mut conn = Connection::open_in_memory().unwrap();
        crate::db::init_schema(&conn).unwrap();
        let imported = import_legacy(&mut conn, tmp.path()).unwrap();
        assert_eq!(imported, 1);
        let (summary, source, category): (String, String, String) = conn
            .query_row(
                "SELECT summary, summary_source, category FROM packs WHERE slug='alpha'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(summary, "中文概述");
        assert_eq!(source, "ai-official");
        assert_eq!(category, "元技能与效率");
        let mount: String = conn
            .query_row("SELECT mount FROM skills WHERE id='alpha/.'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(mount, "alpha");
        // Legacy files must remain untouched.
        assert!(legacy.join("packs_meta.json").is_file());
    }
}
