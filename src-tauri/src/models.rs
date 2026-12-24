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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prefs {
    pub visible_agents: Vec<String>,
    pub selected_agents: Vec<String>,
    pub theme: String,
    pub auto_check_updates: bool,
    pub auto_check_interval_days: u32,
    pub auto_update_download: bool,
    pub update_repo: String,
    #[serde(default)]
    pub last_update_check_at: Option<String>,
    #[serde(default)]
    pub last_skill_scan_at: Option<String>,
    #[serde(default)]
    pub keep_tray: bool,
    #[serde(default)]
    pub autostart: bool,
}

impl Prefs {
    pub fn default_for(agents: &[crate::agents::AgentDef]) -> Self {
        let existing: Vec<String> = agents
            .iter()
            .filter(|a| a.path_buf().is_dir())
            .map(|a| a.id.clone())
            .collect();
        let visible = if existing.is_empty() {
            agents.iter().map(|a| a.id.clone()).collect::<Vec<_>>()
        } else {
            existing
        };
        let selected = visible.first().cloned().into_iter().collect::<Vec<_>>();
        Self {
            visible_agents: visible,
            selected_agents: selected,
            theme: "system".to_string(),
            auto_check_updates: false,
            auto_check_interval_days: 3,
            auto_update_download: false,
            update_repo: option_env!("SKILLMANAGER_UPDATE_REPO")
                .unwrap_or("")
                .trim()
                .to_string(),
            last_update_check_at: None,
            last_skill_scan_at: None,
            keep_tray: false,
            autostart: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub skills: usize,
    pub sub_skills: usize,
    pub mounted_selected: usize,
    pub risk_skills: usize,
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
    pub data_dir: String,
    pub agents: Vec<AgentInfo>,
    pub prefs: Prefs,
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
    pub agent_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FilterCounts {
    pub all: usize,
    pub enabled: usize,
    pub risk: usize,
    pub updates: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackListItem {
    pub slug: String,
    pub name: String,
    pub kind: String,
    pub category: String,
    pub summary: String,
    pub summary_source: String,
    pub skill_count: usize,
    pub version: String,
    pub license: String,
    pub risk_level: String,
    pub risk_score: i64,
    pub mounted_agents: Vec<String>,
    pub enabled: bool,
    pub update_available: bool,
    pub suitable_agents: Vec<String>,
    pub suitable_models: Vec<String>,
    pub repo: String,
    pub owner: String,
    pub repo_slug: String,
    pub description: String,
    pub url: String,
    pub branch: String,
    pub subpath: String,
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
    pub suitable_agents: Vec<String>,
    pub suitable_models: Vec<String>,
    pub category_source: String,
    pub profile_source: String,
    pub kind_source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackAgentState {
    pub id: String,
    pub label: String,
    pub path: String,
    pub exists: bool,
    pub enabled: bool,
    pub visible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyItem {
    pub slug: String,
    pub name: String,
    pub kind: String,
    pub reason: String,
    pub enabled: bool,
    pub source: String,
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
    /// Short Chinese description saved in `skill_summaries` (V1.3.5 §20.2).
    #[serde(default)]
    pub summary: String,
    /// Slash-command name without the leading `/` (V1.3.5 §20.3).
    #[serde(default)]
    pub reference: String,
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
pub struct ExternalDependency {
    pub kind: String,
    pub name: String,
    pub why: String,
    pub state: String,
    pub location: String,
    pub version: String,
    pub detail: String,
    pub install_command: String,
    pub official_url: String,
    pub source: String,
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
    pub external_deps: Vec<ExternalDependency>,
    pub update: Option<SkillUpdateInfo>,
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
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub reference: String,
}

/// Result of saving a sub-skill's short Chinese description (V1.3.5 §20.2).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSummaryResult {
    pub id: String,
    pub summary: String,
    pub summary_source: String,
    pub summary_updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateSkip {
    pub agent_id: String,
    pub name: String,
    pub slug: String,
    pub reason: String,
    pub existing_kind: String,
    pub existing_path: String,
    pub existing_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToggleResult {
    pub pack_slug: String,
    pub agent_id: String,
    pub enabled: bool,
    pub added_packs: Vec<String>,
    pub warnings: Vec<String>,
    #[serde(default)]
    pub skipped: Vec<DuplicateSkip>,
    /// Link names created (or already present) for the requested pack on this agent (V1.3.4 §19.1).
    #[serde(default)]
    pub mounted_links: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchFailure {
    pub pack_slug: String,
    pub agent_id: String,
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
pub struct DependencyInput {
    pub slug: String,
    pub kind: String,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SkillMetadataInput {
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub subpath: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillProfileInput {
    pub slug: String,
    pub category: String,
    #[serde(default)]
    pub suitable_agents: Vec<String>,
    #[serde(default)]
    pub suitable_models: Vec<String>,
    #[serde(default)]
    pub dependencies: Vec<DependencyInput>,
    #[serde(default)]
    pub metadata: Option<SkillMetadataInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillProfileResult {
    pub slug: String,
    pub category: String,
    pub suitable_agents: Vec<String>,
    pub suitable_models: Vec<String>,
    pub dependencies: Vec<DependencyItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallInput {
    pub kind: String,
    pub path: String,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallBatchInput {
    pub inputs: Vec<InstallInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallFailure {
    pub source: String,
    pub error: AppError,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallBatchResult {
    pub succeeded: Vec<InstallResult>,
    pub failed: Vec<InstallFailure>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub slug: String,
    pub name: String,
    pub kind: String,
    pub sub_skills: usize,
    pub category: String,
}

/// Unified background task (V1.3.2 §17, V1.3.3 §18). `status` ∈ queued | running | succeeded | failed | cancelled.
/// `task_type` ∈ install | skill_update_scan | skill_update | skill_rollback | app_update_download | agent_scan | probe_scan;
/// `lane` ∈ network (serial) | local (parallel).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundTask {
    pub id: String,
    pub task_type: String,
    pub lane: String,
    pub title: String,
    pub source: String,
    pub kind: String,
    pub status: String,
    pub phase: String,
    pub progress: Option<f64>,
    pub message: String,
    pub error: Option<AppError>,
    pub result: Option<InstallResult>,
    pub data: Option<serde_json::Value>,
    pub hint: String,
    pub retry_count: u32,
    pub max_retries: u32,
    pub created_at: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskIdInput {
    pub id: String,
}

/// A mount target candidate discovered by the background agent-directory scan.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCandidate {
    pub id: String,
    pub label: String,
    pub path: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SkillMetadataImportEntry {
    #[serde(default)]
    pub slug: String,
    #[serde(default, alias = "type", alias = "skill_type")]
    pub kind: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub suitable_agents: Option<Vec<String>>,
    #[serde(default)]
    pub suitable_models: Option<Vec<String>>,
    #[serde(default)]
    pub dependencies: Option<Vec<DependencyInput>>,
    #[serde(
        default,
        alias = "source_url",
        alias = "url",
        alias = "repo_url",
        alias = "link"
    )]
    pub source_url: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub subpath: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataImportInput {
    pub json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataImportFailure {
    pub slug: String,
    pub error: AppError,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataImportResult {
    pub succeeded: Vec<String>,
    pub failed: Vec<MetadataImportFailure>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceProbeInput {
    pub url: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub subpath: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceProbeResult {
    pub repo: String,
    pub url: String,
    pub owner: String,
    pub repo_slug: String,
    pub branch: String,
    pub subpath: String,
    pub description: String,
    pub license: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbedSkill {
    pub key: String,
    pub name: String,
    pub kind: String,
    pub path: String,
    pub skill_md_path: String,
    pub description: String,
    pub version: String,
    pub pack_slug: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentProbe {
    pub agent_id: String,
    pub label: String,
    pub path: String,
    pub exists: bool,
    pub skills: Vec<ProbedSkill>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeSkillDocument {
    pub agent_id: String,
    pub name: String,
    pub kind: String,
    pub path: String,
    pub skill_md_path: String,
    pub frontmatter: Frontmatter,
    pub headings: Vec<Heading>,
    pub body: String,
    pub truncated: bool,
    pub chars: usize,
    pub read_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SkillUpdateInfo {
    pub slug: String,
    pub status: String,
    pub local_version: String,
    pub remote_sha: String,
    pub remote_ref: String,
    pub checked_at: String,
    pub message: String,
    pub official_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillUpdateResult {
    pub slug: String,
    pub backup_path: String,
    pub sub_skills: usize,
    pub message: String,
}

/// A historical copy of a skill directory under `<workspace>/_archive/pack-backups/` (V1.3.3 §18.3).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillBackup {
    pub name: String,
    pub slug: String,
    pub path: String,
    pub created_at: String,
    pub version: String,
    /// `update` (backup taken before an update), `rollback` (backup taken before a rollback), or empty for legacy backups.
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillUpdateProgressEvent {
    pub done: usize,
    pub total: usize,
    pub current: String,
    pub available: usize,
    pub failed: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillUpdateCompleteEvent {
    pub checked: usize,
    pub available: usize,
    pub failed: usize,
    pub available_slugs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub status: String,
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    pub notes: String,
    pub published_at: String,
    pub assets: Vec<AppUpdateAsset>,
    pub checked_at: String,
    pub message: String,
    #[serde(default)]
    pub downloaded_path: Option<String>,
}

impl AppUpdateInfo {
    pub fn error(current_version: &str, message: impl Into<String>) -> Self {
        Self {
            status: "error".into(),
            current_version: current_version.into(),
            latest_version: String::new(),
            release_url: String::new(),
            notes: String::new(),
            published_at: String::new(),
            assets: Vec::new(),
            checked_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            message: message.into(),
            downloaded_path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoUpdateResult {
    pub skipped: bool,
    pub info: Option<AppUpdateInfo>,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReclassifyResult {
    pub updated: usize,
}
