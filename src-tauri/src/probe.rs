use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use sha2::{Digest, Sha256};

use crate::agents::AgentDef;
use crate::error::{AppError, AppResult};
use crate::frontmatter::{parse_skill, truncate_chars};
use crate::models::{
    AgentProbe, DuplicateSkip, Frontmatter, Heading, ProbeSkillDocument, ProbedSkill,
};
use crate::paths::{is_under, simplify_path};

const MAX_PROBE_SKILLS: usize = 500;
const MAX_VISITED: usize = 6000;
const SKIP_DIRS: &[&str] = &[".git", "node_modules", "__macosx", ".ds_store"];

pub fn normalize_skill_name(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.trim().to_lowercase().chars() {
        if ch.is_alphanumeric() {
            out.push(ch);
            last_dash = false;
        } else if matches!(ch, ' ' | '_' | '-' | '.') && !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

fn dir_basename(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn find_skill_md(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut names: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    names.sort();
    names.into_iter().find(|p| {
        p.is_file()
            && p.file_name()
                .map(|n| n.to_string_lossy().eq_ignore_ascii_case("SKILL.md"))
                .unwrap_or(false)
    })
}

fn read_meta(md_path: &Path) -> (Frontmatter, String) {
    let bytes = std::fs::read(md_path).unwrap_or_default();
    let limited = &bytes[..bytes.len().min(512 * 1024)];
    let raw = String::from_utf8_lossy(limited);
    let parsed = parse_skill(&raw);
    (parsed.frontmatter, parsed.body)
}

pub fn skill_md_hash_file(md_path: &Path) -> Option<String> {
    let bytes = std::fs::read(md_path).ok()?;
    let limited = &bytes[..bytes.len().min(2 * 1024 * 1024)];
    let text = String::from_utf8_lossy(limited);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut hasher = Sha256::new();
    hasher.update(normalized.trim().as_bytes());
    Some(hex::encode(&hasher.finalize()[..12]))
}

fn extra_readonly_roots(agent: &AgentDef) -> Vec<(PathBuf, &'static str)> {
    let mut roots = Vec::new();
    let Some(parent) = agent.path_buf().parent().map(Path::to_path_buf) else {
        return roots;
    };
    if agent.id == "claude" {
        roots.push((parent.join("plugins").join("cache"), "plugin"));
    } else if agent.id == "zcode" {
        roots.push((parent.join("cli").join("plugins").join("cache"), "plugin"));
    } else if agent.id == "workbuddy" {
        roots.push((parent.join("connectors").join("skills"), "existing"));
    }
    roots
}

fn allowed_roots(agent: &AgentDef) -> Vec<PathBuf> {
    let mut roots = vec![agent.path_buf()];
    for (root, _) in extra_readonly_roots(agent) {
        roots.push(root);
    }
    roots
}

fn collect_skills_under(
    root: &Path,
    kind: &'static str,
    depth_left: usize,
    visited: &mut usize,
    truncated: &mut bool,
    out: &mut Vec<ProbedSkill>,
    allow_system_builtin: bool,
) {
    if depth_left == 0 || *visited >= MAX_VISITED || out.len() >= MAX_PROBE_SKILLS {
        if out.len() >= MAX_PROBE_SKILLS || *visited >= MAX_VISITED {
            *truncated = true;
        }
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut paths: Vec<(String, PathBuf, std::fs::FileType)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            let file_type = entry.file_type().ok()?;
            Some((name, entry.path(), file_type))
        })
        .collect();
    paths.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, path, file_type) in paths {
        if *visited >= MAX_VISITED || out.len() >= MAX_PROBE_SKILLS {
            *truncated = true;
            return;
        }
        let lower = name.to_lowercase();
        if SKIP_DIRS.contains(&lower.as_str()) || file_type.is_symlink() {
            continue;
        }
        if !file_type.is_dir() {
            continue;
        }
        *visited += 1;
        let entry_kind: &'static str = if allow_system_builtin && lower == ".system" {
            "builtin"
        } else {
            kind
        };
        if let Some(md) = find_skill_md(&path) {
            let (fm, _) = read_meta(&md);
            let name_from_fm = fm.name.trim().to_string();
            let display_name = if name_from_fm.is_empty() {
                name.clone()
            } else {
                name_from_fm
            };
            let (desc, _) = truncate_chars(fm.description.trim(), 240);
            out.push(ProbedSkill {
                key: simplify_path(&path),
                name: display_name,
                kind: entry_kind.to_string(),
                path: simplify_path(&path),
                skill_md_path: simplify_path(&md),
                description: desc,
                version: fm.version.trim().to_string(),
                pack_slug: None,
            });
            continue;
        }
        collect_skills_under(
            &path,
            entry_kind,
            depth_left - 1,
            visited,
            truncated,
            out,
            false,
        );
    }
}

fn kind_priority(kind: &str) -> u8 {
    match kind {
        "builtin" => 3,
        "plugin" => 2,
        "existing" => 1,
        "managed" => 0,
        _ => 0,
    }
}

pub fn probe_agent(conn: &Connection, agent: &AgentDef, packs_root: Option<&Path>) -> AgentProbe {
    let _ = conn;
    let target = agent.path_buf();
    let exists = target.is_dir();
    let mut skills: Vec<ProbedSkill> = Vec::new();
    let mut truncated = false;
    let mut visited = 0usize;

    if exists {
        let entries = std::fs::read_dir(&target)
            .map(|it| it.flatten().collect::<Vec<_>>())
            .unwrap_or_default();
        let mut sorted: Vec<_> = entries
            .into_iter()
            .map(|e| (e.file_name().to_string_lossy().to_string(), e.path()))
            .collect();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, path) in sorted {
            if skills.len() >= MAX_PROBE_SKILLS {
                truncated = true;
                break;
            }
            let lower = name.to_lowercase();
            if SKIP_DIRS.contains(&lower.as_str()) {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if crate::mounts::is_link_like(&path) {
                let Some(link_target) = crate::mounts::read_link_target(&path) else {
                    continue;
                };
                if let Some(root) = packs_root {
                    if is_under(&link_target, root) {
                        let canonical_root =
                            std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
                        let rel_slug = std::fs::canonicalize(&link_target)
                            .ok()
                            .and_then(|p| {
                                p.strip_prefix(&canonical_root).ok().map(Path::to_path_buf)
                            })
                            .or_else(|| link_target.strip_prefix(root).ok().map(Path::to_path_buf))
                            .and_then(|p| {
                                p.components()
                                    .next()
                                    .map(|c| c.as_os_str().to_string_lossy().to_string())
                            });
                        let pack_slug = rel_slug.unwrap_or_else(|| name.clone());
                        let canonical_target = std::fs::canonicalize(&link_target)
                            .unwrap_or_else(|_| link_target.clone());
                        let md = find_skill_md(&canonical_target)
                            .map(|p| simplify_path(&p))
                            .unwrap_or_default();
                        skills.push(ProbedSkill {
                            key: simplify_path(&path),
                            name: name.clone(),
                            kind: "managed".into(),
                            path: simplify_path(&canonical_target),
                            skill_md_path: md,
                            description: "由 SkillManager 挂载".into(),
                            version: String::new(),
                            pack_slug: Some(pack_slug),
                        });
                    }
                }
                continue;
            }
            if !meta.file_type().is_dir() {
                continue;
            }
            visited += 1;
            if let Some(md) = find_skill_md(&path) {
                let (fm, _) = read_meta(&md);
                let name_from_fm = fm.name.trim().to_string();
                let display_name = if name_from_fm.is_empty() {
                    name.clone()
                } else {
                    name_from_fm
                };
                let (desc, _) = truncate_chars(fm.description.trim(), 240);
                skills.push(ProbedSkill {
                    key: simplify_path(&path),
                    name: display_name,
                    kind: "existing".into(),
                    path: simplify_path(&path),
                    skill_md_path: simplify_path(&md),
                    description: desc,
                    version: fm.version.trim().to_string(),
                    pack_slug: None,
                });
            } else {
                // Handles `.system/<skill>/SKILL.md` and other nested existing skill folders.
                collect_skills_under(
                    &path,
                    if lower == ".system" {
                        "builtin"
                    } else {
                        "existing"
                    },
                    2,
                    &mut visited,
                    &mut truncated,
                    &mut skills,
                    lower == ".system",
                );
            }
        }
    }

    for (root, kind) in extra_readonly_roots(agent) {
        if root.is_dir() {
            collect_skills_under(
                &root,
                kind,
                8,
                &mut visited,
                &mut truncated,
                &mut skills,
                false,
            );
        }
    }

    // Deduplicate read-only skills by normalized name, preferring builtin > plugin > existing.
    let mut ordered = skills;
    ordered.sort_by(|a, b| {
        kind_priority(&b.kind)
            .cmp(&kind_priority(&a.kind))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.path.cmp(&b.path))
    });
    let mut seen: HashSet<String> = HashSet::new();
    let mut deduped: Vec<ProbedSkill> = Vec::new();
    for skill in ordered {
        if skill.kind == "managed" {
            deduped.push(skill);
            continue;
        }
        let key = normalize_skill_name(&skill.name);
        if seen.insert(key) {
            deduped.push(skill);
        }
    }
    deduped.sort_by(|a, b| {
        kind_priority(&b.kind)
            .cmp(&kind_priority(&a.kind))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    AgentProbe {
        agent_id: agent.id.clone(),
        label: agent.label.clone(),
        path: simplify_path(&target),
        exists,
        skills: deduped,
        truncated,
    }
}

pub fn probe_agents(
    conn: &Connection,
    agents: &[AgentDef],
    packs_root: Option<&Path>,
) -> Vec<AgentProbe> {
    agents
        .iter()
        .map(|agent| probe_agent(conn, agent, packs_root))
        .collect()
}

fn pack_primary_skill_md(pack_dir: &Path) -> Option<PathBuf> {
    if let Some(md) = find_skill_md(pack_dir) {
        return Some(md);
    }
    // Fallback: first SKILL.md in sorted traversal (bounded depth 4).
    fn walk(dir: &Path, depth: usize, visited: &mut usize) -> Option<PathBuf> {
        if depth == 0 || *visited > 2000 {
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
        for (name, path, ft) in entries {
            if SKIP_DIRS.contains(&name.to_lowercase().as_str()) || ft.is_symlink() || !ft.is_dir()
            {
                continue;
            }
            *visited += 1;
            if let Some(md) = find_skill_md(&path) {
                return Some(md);
            }
            if let Some(found) = walk(&path, depth - 1, visited) {
                return Some(found);
            }
        }
        None
    }
    let mut visited = 0;
    walk(pack_dir, 4, &mut visited)
}

/// Checks whether mounting top-level skill `slug` into `probe`'s agent would duplicate
/// a built-in, plugin-bundled, or pre-existing skill (identical or same name).
pub fn find_duplicate_for_pack(
    packs_root: &Path,
    slug: &str,
    probe: &AgentProbe,
) -> Option<DuplicateSkip> {
    let pack_dir = packs_root.join(slug);
    let md = pack_primary_skill_md(&pack_dir)?;
    let (fm, _) = read_meta(&md);
    let source_hash = skill_md_hash_file(&md);
    let mut candidates: HashSet<String> = HashSet::new();
    candidates.insert(normalize_skill_name(slug));
    if !fm.name.trim().is_empty() {
        candidates.insert(normalize_skill_name(&fm.name));
    }
    candidates.remove("");
    if candidates.is_empty() {
        return None;
    }
    for existing in &probe.skills {
        if existing.kind == "managed" {
            continue;
        }
        let norm_name = normalize_skill_name(&existing.name);
        let norm_dir = normalize_skill_name(
            Path::new(&existing.path)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
                .as_str(),
        );
        if !candidates.contains(&norm_name) && !candidates.contains(&norm_dir) {
            continue;
        }
        let existing_hash = skill_md_hash_file(Path::new(&existing.skill_md_path));
        let identical = source_hash.is_some() && source_hash == existing_hash;
        let builtin_like = matches!(existing.kind.as_str(), "builtin" | "plugin");
        let reason = match (builtin_like, identical) {
            (true, true) => "builtin_identical",
            (true, false) => "builtin_conflict",
            (false, true) => "existing_identical",
            (false, false) => "existing_conflict",
        };
        return Some(DuplicateSkip {
            agent_id: probe.agent_id.clone(),
            name: fm.name.trim().to_string(),
            slug: slug.to_string(),
            reason: reason.to_string(),
            existing_kind: existing.kind.clone(),
            existing_path: existing.path.clone(),
            existing_name: existing.name.clone(),
        });
    }
    None
}

/// Duplicate check for a nested sub-skill unit of a bundle (V1.3.4 §19.1): matches the
/// target directory's existing/builtin/plugin skills by the sub-skill directory name or its
/// frontmatter `name`, then compares normalized SKILL.md hashes.
pub fn find_duplicate_for_subskill(
    packs_root: &Path,
    slug: &str,
    rel_dir: &str,
    probe: &AgentProbe,
) -> Option<DuplicateSkip> {
    let unit_dir = if rel_dir == "." {
        packs_root.join(slug)
    } else {
        packs_root.join(slug).join(rel_dir)
    };
    let md = find_skill_md(&unit_dir)?;
    let (fm, _) = read_meta(&md);
    let source_hash = skill_md_hash_file(&md);
    let dir_name = dir_basename(Path::new(rel_dir));
    let mut candidates: HashSet<String> = HashSet::new();
    candidates.insert(normalize_skill_name(&dir_name));
    if !fm.name.trim().is_empty() {
        candidates.insert(normalize_skill_name(&fm.name));
    }
    candidates.remove("");
    if candidates.is_empty() {
        return None;
    }
    for existing in &probe.skills {
        if existing.kind == "managed" {
            continue;
        }
        let norm_name = normalize_skill_name(&existing.name);
        let norm_dir = normalize_skill_name(&dir_basename(Path::new(&existing.path)));
        if !candidates.contains(&norm_name) && !candidates.contains(&norm_dir) {
            continue;
        }
        let existing_hash = skill_md_hash_file(Path::new(&existing.skill_md_path));
        let identical = source_hash.is_some() && source_hash == existing_hash;
        let builtin_like = matches!(existing.kind.as_str(), "builtin" | "plugin");
        let reason = match (builtin_like, identical) {
            (true, true) => "builtin_identical",
            (true, false) => "builtin_conflict",
            (false, true) => "existing_identical",
            (false, false) => "existing_conflict",
        };
        return Some(DuplicateSkip {
            agent_id: probe.agent_id.clone(),
            name: if fm.name.trim().is_empty() {
                dir_name
            } else {
                fm.name.trim().to_string()
            },
            slug: slug.to_string(),
            reason: reason.to_string(),
            existing_kind: existing.kind.clone(),
            existing_path: existing.path.clone(),
            existing_name: existing.name.clone(),
        });
    }
    None
}

pub fn read_probed_document(agent: &AgentDef, raw_path: &str) -> AppResult<ProbeSkillDocument> {
    let requested = PathBuf::from(raw_path);
    if !requested.is_absolute() {
        return Err(AppError::invalid("探查路径必须是绝对路径"));
    }
    let canonical = std::fs::canonicalize(&requested)
        .map_err(|_| AppError::not_found(format!("探查目录不存在：{raw_path}")))?;
    if !canonical.is_dir() {
        return Err(AppError::invalid("探查路径必须是技能目录"));
    }
    let roots: Vec<PathBuf> = allowed_roots(agent)
        .into_iter()
        .filter_map(|root| std::fs::canonicalize(root).ok())
        .collect();
    if !roots.iter().any(|root| is_under(&canonical, root)) {
        return Err(AppError::path_escape(
            "探查路径越过了该智能体允许的只读目录",
        ));
    }
    let md =
        find_skill_md(&canonical).ok_or_else(|| AppError::not_found("该目录下没有 SKILL.md"))?;
    let md_canonical = std::fs::canonicalize(&md)?;
    if !roots.iter().any(|root| is_under(&md_canonical, root)) {
        return Err(AppError::path_escape("SKILL.md 越过了允许的只读目录"));
    }
    let bytes = std::fs::read(&md_canonical)?;
    let limited = bytes.len() > 1024 * 1024;
    let slice = &bytes[..bytes.len().min(1024 * 1024)];
    let raw = String::from_utf8_lossy(slice);
    let parsed = parse_skill(&raw);
    let chars = raw.chars().count();
    let kind = {
        let lower_path = simplify_path(&canonical).to_lowercase();
        if lower_path.contains("/skills/.system/") || lower_path.ends_with("/skills/.system") {
            "builtin".to_string()
        } else if lower_path.contains("/plugins/cache/") {
            "plugin".to_string()
        } else {
            "existing".to_string()
        }
    };
    let name = if parsed.frontmatter.name.trim().is_empty() {
        dir_basename(&canonical)
    } else {
        parsed.frontmatter.name.trim().to_string()
    };
    let headings: Vec<Heading> = parsed.headings;
    Ok(ProbeSkillDocument {
        agent_id: agent.id.clone(),
        name,
        kind,
        path: simplify_path(&canonical),
        skill_md_path: simplify_path(&md_canonical),
        frontmatter: parsed.frontmatter,
        headings,
        body: parsed.body,
        truncated: limited,
        chars,
        read_only: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_skill(dir: &Path, name: &str, body: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: desc {name}\n---\n\n{body}\n"),
        )
        .unwrap();
    }

    fn setup() -> (tempfile::TempDir, AgentDef, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let agent_root = tmp.path().join("agent").join("skills");
        let packs = tmp.path().join("vault").join("_packs");
        std::fs::create_dir_all(&agent_root).unwrap();
        std::fs::create_dir_all(&packs).unwrap();
        write_skill(
            &agent_root.join(".system").join("skill-creator"),
            "skill-creator",
            "# builtin creator",
        );
        write_skill(&agent_root.join("docx"), "docx", "# existing docx");
        write_skill(
            &tmp.path()
                .join("agent")
                .join("plugins")
                .join("cache")
                .join("mkt")
                .join("frontend-design")
                .join("1.0.0")
                .join("skills")
                .join("frontend-design"),
            "frontend-design",
            "# plugin frontend",
        );
        write_skill(&packs.join("docx"), "docx", "# existing docx");
        write_skill(&packs.join("fresh-skill"), "Fresh Skill", "# fresh");
        write_skill(
            &packs.join("skill-creator"),
            "skill-creator",
            "# different creator body",
        );
        let agent = AgentDef {
            id: "claude".into(),
            label: "Claude Code".into(),
            path: agent_root.to_string_lossy().to_string(),
        };
        (tmp, agent, packs)
    }

    #[test]
    fn probe_lists_builtin_existing_and_plugin_skills() {
        let (_tmp, agent, packs) = setup();
        let conn = Connection::open_in_memory().unwrap();
        let probe = probe_agent(&conn, &agent, Some(&packs));
        let kinds: std::collections::HashMap<_, _> = probe
            .skills
            .iter()
            .map(|s| (s.name.as_str(), s.kind.as_str()))
            .collect();
        assert_eq!(kinds.get("skill-creator"), Some(&"builtin"));
        assert_eq!(kinds.get("docx"), Some(&"existing"));
        assert_eq!(kinds.get("frontend-design"), Some(&"plugin"));
    }

    #[test]
    fn duplicate_detection_distinguishes_identical_and_conflict() {
        let (_tmp, agent, packs) = setup();
        let conn = Connection::open_in_memory().unwrap();
        let probe = probe_agent(&conn, &agent, Some(&packs));

        // Same SKILL.md content as the existing Claude skill -> identical + skipped.
        let dup = find_duplicate_for_pack(&packs, "docx", &probe).unwrap();
        assert_eq!(dup.reason, "existing_identical");
        assert_eq!(dup.existing_kind, "existing");

        // Codex-style builtin with different content -> conflict + skipped.
        let conflict = find_duplicate_for_pack(&packs, "skill-creator", &probe).unwrap();
        assert_eq!(conflict.reason, "builtin_conflict");
        assert_eq!(conflict.existing_kind, "builtin");

        // New skill does not collide.
        assert!(find_duplicate_for_pack(&packs, "fresh-skill", &probe).is_none());
    }

    #[test]
    fn probed_document_is_read_only_and_blocks_escape() {
        let (tmp, agent, _packs) = setup();
        let doc =
            read_probed_document(&agent, &agent.path_buf().join("docx").to_string_lossy()).unwrap();
        assert!(doc.read_only);
        assert_eq!(doc.name, "docx");
        assert!(doc.body.contains("# existing docx"));
        assert_eq!(doc.kind, "existing");

        let outside = tmp.path().join("outside");
        write_skill(&outside, "outside", "# secret");
        let err = read_probed_document(&agent, &outside.to_string_lossy()).unwrap_err();
        assert_eq!(err.code, crate::error::codes::PATH_ESCAPE);
    }

    #[test]
    fn name_normalization_is_stable() {
        assert_eq!(normalize_skill_name("  Skill_Creator  "), "skill-creator");
        assert_eq!(normalize_skill_name("Frontend--Design"), "frontend-design");
        assert_eq!(normalize_skill_name("数据分析"), "数据分析");
    }
}
