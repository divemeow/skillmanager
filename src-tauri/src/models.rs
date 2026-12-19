use serde::{Deserialize, Serialize};

use crate::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceState {
    pub configured: bool,
    pub root: Option<String>,
    pub packs_dir: Option<String>,
    pub source: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub id: String,
    pub label: String,
    pub path: String,
    pub exists: bool,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub packs: usize,
    pub skills: usize,
    pub mounted_current: usize,
    pub risk_packs: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryCount {
    pub name: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanStatus {
    pub state: String,
    pub mode: Option<String>,
    pub done: usize,
    pub total: usize,
    pub current: Option<String>,
    pub updated_packs: Option<usize>,
    pub last_scan_at: Option<String>,
    pub message: Option<String>,
    pub duration_ms: Option<u64>,
}

impl Default for ScanStatus {
    fn default() -> Self {
        Self {
            state: "idle".into(),
            mode: None,
            done: 0,
            total: 0,
            current: None,
            updated_packs: None,
            last_scan_at: None,
            message: None,
            duration_ms: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub version: String,
    pub workspace: WorkspaceState,
    pub agents: Vec<AgentInfo>,
    pub stats: Stats,
    pub categories: Vec<CategoryCount>,
    pub scan: ScanStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ListQuery {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub filter: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub agent_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FilterCounts {
    pub all: usize,
    pub enabled: usize,
    pub risk: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackListItem {
    pub slug: String,
    pub name: String,
    pub kind: String,
    pub category: String,
    pub summary: String,
    pub skill_count: usize,
    pub version: String,
    pub license: String,
    pub risk_level: String,
    pub risk_score: i64,
    pub mounted_agents: Vec<String>,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackListResponse {
    pub items: Vec<PackListItem>,
    pub total: usize,
    pub counts: FilterCounts,
    pub categories: Vec<CategoryCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillListItem {
    pub id: String,
    pub pack_slug: String,
    pub pack_name: String,
    pub name: String,
    pub mount: String,
    pub rel_dir: String,
    pub description: String,
    pub chars: usize,
    pub files: usize,
    pub risk_level: String,
    pub category: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillListResponse {
    pub items: Vec<SkillListItem>,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackDetailPack {
    pub slug: String,
    pub name: String,
    pub kind: String,
    pub category: String,
    pub summary: String,
    pub summary_source: String,
    pub summary_updated_at: Option<String>,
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
    pub skill_count: usize,
    pub file_count: usize,
    pub char_count: usize,
    pub risk_level: String,
    pub risk_score: i64,
    pub scanned_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackAgentState {
    pub id: String,
    pub label: String,
    pub path: String,
    pub exists: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyItem {
    pub slug: String,
    pub name: String,
    pub kind: String,
    pub reason: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSummary {
    pub id: String,
    pub name: String,
    pub mount: String,
    pub rel_dir: String,
    pub description: String,
    pub version: String,
    pub license: String,
    pub allowed_tools: String,
    pub chars: usize,
    pub files: usize,
    pub risk_level: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptItem {
    pub skill_id: Option<String>,
    pub rel_path: String,
    pub ext: String,
    pub size: u64,
    pub executable: bool,
    pub shebang: String,
    pub risk_level: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub skill_id: Option<String>,
    pub file_path: String,
    pub line: usize,
    pub severity: String,
    pub rule_id: String,
    pub title: String,
    pub excerpt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FindingCounts {
    pub critical: usize,
    pub high: usize,
    pub medium: usize,
    pub low: usize,
    pub info: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackDetail {
    pub pack: PackDetailPack,
    pub agents: Vec<PackAgentState>,
    pub dependencies: Vec<DependencyItem>,
    pub skills: Vec<SkillSummary>,
    pub scripts: Vec<ScriptItem>,
    pub script_total: usize,
    pub scripts_truncated: bool,
    pub findings: Vec<Finding>,
    pub finding_total: usize,
    pub findings_truncated: bool,
    pub finding_counts: FindingCounts,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Frontmatter {
    pub name: String,
    pub description: String,
    pub version: String,
    pub license: String,
    pub allowed_tools: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Heading {
    pub level: u8,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillDocument {
    pub id: String,
    pub pack_slug: String,
    pub name: String,
    pub mount: String,
    pub rel_dir: String,
    pub frontmatter: Frontmatter,
    pub headings: Vec<Heading>,
    pub body: String,
    pub truncated: bool,
    pub chars: usize,
    pub files: usize,
    pub hash: String,
    pub risk_level: String,
    pub findings: Vec<Finding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToggleResult {
    pub pack_slug: String,
    pub agent_id: String,
    pub enabled: bool,
    pub added_packs: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchFailure {
    pub pack_slug: String,
    pub error: AppError,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchResult {
    pub succeeded: Vec<ToggleResult>,
    pub failed: Vec<BatchFailure>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearResult {
    pub agent_id: String,
    pub disabled: Vec<String>,
    pub failed: Vec<BatchFailure>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryResult {
    pub slug: String,
    pub summary: String,
    pub summary_source: String,
    pub summary_updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupMetrics {
    pub bootstrap_ms: f64,
    pub first_frame_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupReport {
    pub ready_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanStarted {
    pub started: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanStartedEvent {
    pub mode: String,
    pub total_packs: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgressEvent {
    pub mode: String,
    pub done: usize,
    pub total: usize,
    pub current: String,
    pub updated_packs: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanCompleteEvent {
    pub mode: String,
    pub total_packs: usize,
    pub updated_packs: usize,
    pub total_skills: usize,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanErrorEvent {
    pub message: String,
}
