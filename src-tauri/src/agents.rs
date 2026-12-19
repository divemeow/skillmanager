use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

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
