use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::models::AgentCandidate;
use crate::paths::same_path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentDef {
    pub id: String,
    pub label: String,
    pub path: String,
}

impl AgentDef {
    pub fn path_buf(&self) -> PathBuf {
        PathBuf::from(&self.path)
    }
}

pub fn default_agents() -> Vec<AgentDef> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let join = |parts: &[&str]| home.join(parts.iter().collect::<PathBuf>());
    let entries: [(&str, &str, PathBuf); 8] = [
        ("agents", "通用 .agents", join(&[".agents", "skills"])),
        ("dsh", "dsh", join(&[".dsh", "skills"])),
        ("doubao", "豆包", join(&["DoubaoWork", "skills"])),
        ("workbuddy", "WorkBuddy", join(&[".workbuddy", "skills"])),
        ("claude", "Claude Code", join(&[".claude", "skills"])),
        ("codex", "Codex", join(&[".codex", "skills"])),
        ("zcode", "ZCode", join(&[".zcode", "skills"])),
        ("kimi", "Kimi", join(&[".kimi-work", "skills"])),
    ];
    entries
        .into_iter()
        .map(|(id, label, path)| AgentDef {
            id: id.to_string(),
            label: label.to_string(),
            path: path.to_string_lossy().to_string(),
        })
        .collect()
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// Loads optional `<app_data_dir>/agents.json` overrides, falling back per-item to defaults.
pub fn load_agents(app_data_dir: &Path) -> Vec<AgentDef> {
    let mut agents = default_agents();
    let override_path = app_data_dir.join("agents.json");
    let Ok(raw) = std::fs::read_to_string(&override_path) else {
        return agents;
    };
    let Ok(parsed) = serde_json::from_str::<Vec<AgentDef>>(&raw) else {
        eprintln!(
            "[skillmanager] agents.json 解析失败，使用默认智能体目录：{}",
            override_path.display()
        );
        return agents;
    };
    for item in parsed {
        let path = Path::new(item.path.trim());
        if !valid_id(&item.id) || item.label.trim().is_empty() || !path.is_absolute() {
            continue;
        }
        let clean = AgentDef {
            id: item.id,
            label: item.label.trim().to_string(),
            path: path.to_string_lossy().to_string(),
        };
        if let Some(existing) = agents.iter_mut().find(|a| a.id == clean.id) {
            *existing = clean;
        } else if !agents.iter().any(|a| a.id == clean.id) {
            agents.push(clean);
        }
    }
    agents
}

/// Persists the full (merged) agent target list to `<app_data_dir>/agents.json`.
pub fn save_agents(app_data_dir: &Path, agents: &[AgentDef]) -> AppResult<()> {
    std::fs::create_dir_all(app_data_dir)?;
    let payload = serde_json::to_string_pretty(agents)?;
    std::fs::write(app_data_dir.join("agents.json"), payload)?;
    Ok(())
}

fn slug_id(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().trim_start_matches('.').to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else if matches!(ch, ' ' | '.') && !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 24 {
            break;
        }
    }
    let cleaned = out.trim_matches('-').to_string();
    if cleaned.is_empty() {
        "custom".to_string()
    } else {
        cleaned
    }
}

fn unique_id(base: &str, taken: &[String]) -> String {
    if !taken.iter().any(|id| id == base) {
        return base.to_string();
    }
    for index in 2..1000 {
        let candidate = format!("{base}-{index}");
        if candidate.len() <= 32 && !taken.iter().any(|id| id == &candidate) {
            return candidate;
        }
    }
    format!("custom-{}", taken.len() + 1)
}

/// Adds a user-chosen directory as a new mount target (validates absolute existing directory,
/// rejects duplicates by path, generates a unique id/label). The caller persists `agents`.
pub fn add_agent_target(
    agents: &mut Vec<AgentDef>,
    path_raw: &str,
    label: Option<&str>,
    id: Option<&str>,
) -> AppResult<AgentDef> {
    let raw = path_raw.trim();
    if raw.is_empty() {
        return Err(AppError::invalid("请选择要添加的挂载目标目录"));
    }
    let path = PathBuf::from(raw);
    if !path.is_absolute() {
        return Err(AppError::invalid("挂载目标目录必须是绝对路径"));
    }
    let canonical = std::fs::canonicalize(&path)
        .map_err(|_| AppError::not_found(format!("目录不存在：{raw}")))?;
    if !canonical.is_dir() {
        return Err(AppError::invalid("选择的路径不是目录"));
    }
    let canonical_text = canonical.to_string_lossy().to_string();
    if agents
        .iter()
        .any(|agent| same_path(Path::new(&agent.path), &canonical))
    {
        return Err(AppError::invalid("该目录已经是挂载目标"));
    }
    let label_text = label
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| {
            canonical
                .file_name()
                .map(|name| name.to_string_lossy().trim().to_string())
        })
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "自定义目标".to_string());
    let label_text: String = label_text.chars().take(40).collect();
    let taken: Vec<String> = agents.iter().map(|agent| agent.id.clone()).collect();
    let id_text = match id.map(str::trim).filter(|value| !value.is_empty()) {
        Some(explicit) => {
            if !valid_id(explicit) {
                return Err(AppError::invalid(
                    "目标 id 只能包含小写字母、数字、下划线和连字符（≤32 字符）",
                ));
            }
            if taken.iter().any(|existing| existing == explicit) {
                return Err(AppError::invalid(format!("目标 id 已存在：{explicit}")));
            }
            explicit.to_string()
        }
        None => unique_id(&slug_id(&label_text), &taken),
    };
    let agent = AgentDef {
        id: id_text,
        label: label_text,
        path: canonical_text,
    };
    agents.push(agent.clone());
    Ok(agent)
}

fn candidate_id_for(label: &str, taken: &[String]) -> String {
    unique_id(&slug_id(label), taken)
}

/// Scans the user's home directory for likely agent skill directories: the known
/// built-in targets that exist on disk plus `<home>/<dir>/skills` folders not yet
/// configured. Read-only: returns candidates and never modifies the agent list.
pub fn scan_agent_candidates(agents: &[AgentDef]) -> Vec<AgentCandidate> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    scan_agent_candidates_in(agents, &home)
}

pub fn scan_agent_candidates_in(agents: &[AgentDef], home: &Path) -> Vec<AgentCandidate> {
    let mut out: Vec<AgentCandidate> = Vec::new();
    let mut taken_ids: Vec<String> = agents.iter().map(|agent| agent.id.clone()).collect();
    let mut seen_paths: Vec<PathBuf> = agents.iter().map(|agent| agent.path_buf()).collect();
    fn configured(seen: &[PathBuf], path: &Path) -> bool {
        seen.iter().any(|existing| same_path(existing, path))
    }

    for default in default_agents() {
        let path = default.path_buf();
        if !path.is_dir() || configured(&seen_paths, &path) {
            continue;
        }
        taken_ids.push(default.id.clone());
        seen_paths.push(path.clone());
        out.push(AgentCandidate {
            id: default.id,
            label: default.label,
            path: default.path,
            source: "known".to_string(),
        });
    }

    let skip = [
        "appdata",
        "application data",
        "desktop",
        "documents",
        "downloads",
        "music",
        "pictures",
        "videos",
        "node_modules",
        "onedrive",
        "local settings",
        "cookies",
        "nethood",
        "recent",
    ];
    let Ok(entries) = std::fs::read_dir(home) else {
        return out;
    };
    let mut names: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            let path = entry.path();
            if !path.is_dir() || path.is_symlink() {
                return None;
            }
            if skip
                .iter()
                .any(|skip_name| name.eq_ignore_ascii_case(skip_name))
            {
                return None;
            }
            Some((name, path))
        })
        .collect();
    names.sort_by_key(|entry| entry.0.to_lowercase());
    for (name, dir) in names {
        let skills_dir = dir.join("skills");
        if !skills_dir.is_dir() || configured(&seen_paths, &skills_dir) {
            continue;
        }
        // Only treat it as a skill directory when it has at least one child entry.
        let has_children = std::fs::read_dir(&skills_dir)
            .map(|mut entries| entries.next().is_some())
            .unwrap_or(false);
        if !has_children {
            continue;
        }
        let display = name.trim_start_matches('.').to_string();
        let id = candidate_id_for(&display, &taken_ids);
        taken_ids.push(id.clone());
        seen_paths.push(skills_dir.clone());
        out.push(AgentCandidate {
            id,
            label: display,
            path: skills_dir.to_string_lossy().to_string(),
            source: "discovered".to_string(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_derive_from_home_and_are_absolute() {
        let agents = default_agents();
        assert_eq!(agents.len(), 8);
        for agent in &agents {
            assert!(Path::new(&agent.path).is_absolute(), "{}", agent.path);
        }
        assert_eq!(agents[0].id, "agents");
        assert!(agents.iter().any(|a| a.id == "kimi"));
    }

    #[test]
    fn overrides_are_validated_and_merged() {
        let dir = tempfile::tempdir().unwrap();
        let custom = dir.path().join("custom-workbuddy");
        let payload = serde_json::json!([
            {"id": "workbuddy", "label": "WB", "path": custom.to_string_lossy()},
            {"id": "bad/id", "label": "x", "path": custom.to_string_lossy()},
            {"id": "relative", "label": "x", "path": "relative/path"},
            {"id": "extra", "label": "Extra", "path": custom.to_string_lossy()}
        ]);
        std::fs::write(dir.path().join("agents.json"), payload.to_string()).unwrap();
        let agents = load_agents(dir.path());
        let wb = agents.iter().find(|a| a.id == "workbuddy").unwrap();
        assert_eq!(wb.label, "WB");
        assert_eq!(wb.path, custom.to_string_lossy());
        assert!(agents.iter().any(|a| a.id == "extra"));
        assert!(!agents.iter().any(|a| a.id == "bad/id"));
        assert!(agents.iter().all(|a| a.id != "relative"));
    }
}
