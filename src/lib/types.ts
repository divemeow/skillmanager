export type RiskLevel = "none" | "low" | "medium" | "high" | "critical";
export type Severity = "critical" | "high" | "medium" | "low" | "info";
export type FilterMode = "all" | "enabled" | "risk";
export type DetailTab = "overview" | "doc" | "security";
export type ThemePref = "light" | "dark" | "system";

export interface AppError {
  code: string;
  message: string;
  detail?: string;
}

export interface WorkspaceState {
  configured: boolean;
  root: string | null;
  packsDir: string | null;
  source: string | null;
  error: string | null;
}

export interface AgentInfo {
  id: string;
  label: string;
  path: string;
  exists: boolean;
  count: number;
}

export interface Prefs {
  visibleAgents: string[];
  selectedAgents: string[];
  theme: ThemePref | string;
  autoCheckUpdates: boolean;
  autoCheckIntervalDays: number;
  autoUpdateDownload: boolean;
  updateRepo: string;
  lastUpdateCheckAt?: string | null;
  lastSkillScanAt?: string | null;
  keepTray: boolean;
  autostart: boolean;
}

export interface Stats {
  skills: number;
  subSkills: number;
  mountedSelected: number;
  riskSkills: number;
}

export interface CategoryCount {
  name: string;
  count: number;
}

export interface ScanStatus {
  state: "idle" | "scanning" | "done" | "error";
  mode: string | null;
  done: number;
  total: number;
  current: string | null;
  updatedPacks: number | null;
  lastScanAt: string | null;
  message: string | null;
  durationMs: number | null;
}

export interface Bootstrap {
  version: string;
  workspace: WorkspaceState;
  dataDir: string;
  agents: AgentInfo[];
  prefs: Prefs;
  stats: Stats;
  categories: CategoryCount[];
  scan: ScanStatus;
}

export interface ListQuery {
  query: string;
  filter: FilterMode;
  category: string | null;
  agentIds: string[];
}

export interface PackDetailInput {
  slug: string;
  agentIds: string[];
}

export interface SkillDocInput {
  skillId: string;
}

export interface ToggleInput {
  packSlug: string;
  agentIds: string[];
  enabled: boolean;
}

export interface BatchInput {
  packs: string[];
  agentIds: string[];
  enabled: boolean;
}

export interface WorkspaceInput {
  path: string;
}

export interface SummaryInput {
  packSlug: string;
  summary: string;
}

export interface UrlInput {
  url: string;
}

export interface FilterCounts {
  all: number;
  enabled: number;
  risk: number;
  updates: number;
}

export interface PackListItem {
  slug: string;
  name: string;
  kind: string;
  category: string;
  summary: string;
  summarySource: string;
  skillCount: number;
  version: string;
  license: string;
  riskLevel: RiskLevel;
  riskScore: number;
  mountedAgents: string[];
  enabled: boolean;
  updateAvailable: boolean;
  suitableAgents: string[];
  suitableModels: string[];
  repo: string;
  owner: string;
  repoSlug: string;
  description: string;
  url: string;
  branch: string;
  subpath: string;
}

export interface PackListResponse {
  items: PackListItem[];
  total: number;
  counts: FilterCounts;
  categories: CategoryCount[];
}

export interface SkillListItem {
  id: string;
  packSlug: string;
  packName: string;
  name: string;
  mount: string;
  relDir: string;
  description: string;
  chars: number;
  files: number;
  riskLevel: RiskLevel;
  category: string;
  enabled: boolean;
}

export interface SkillListResponse {
  items: SkillListItem[];
  total: number;
}

export interface PackDetailPack {
  slug: string;
  name: string;
  kind: string;
  category: string;
  summary: string;
  summarySource: string;
  summaryUpdatedAt: string | null;
  description: string;
  version: string;
  license: string;
  repo: string;
  url: string;
  owner: string;
  repoSlug: string;
  branch: string;
  subpath: string;
  ready: string;
  avail: string;
  skillCount: number;
  fileCount: number;
  charCount: number;
  riskLevel: RiskLevel;
  riskScore: number;
  scannedAt: string | null;
  suitableAgents: string[];
  suitableModels: string[];
  categorySource: string;
  profileSource: string;
  kindSource: string;
}

export interface PackAgentState {
  id: string;
  label: string;
  path: string;
  exists: boolean;
  enabled: boolean;
  visible: boolean;
}

export interface DependencyItem {
  slug: string;
  name: string;
  kind: "hard" | "soft" | string;
  reason: string;
  enabled: boolean;
  source: string;
}

export interface SkillSummary {
  id: string;
  name: string;
  mount: string;
  relDir: string;
  description: string;
  version: string;
  license: string;
  allowedTools: string;
  chars: number;
  files: number;
  riskLevel: RiskLevel;
  summary: string;
  reference: string;
}

export interface SkillSummaryResult {
  id: string;
  summary: string;
  summarySource: string;
  summaryUpdatedAt: string | null;
}

export interface ScriptItem {
  skillId: string | null;
  relPath: string;
  ext: string;
  size: number;
  executable: boolean;
  shebang: string;
  riskLevel: RiskLevel;
}

export interface ExternalDependency {
  kind: string;
  name: string;
  why: string;
  state: "ok" | "missing" | "needs_config" | string;
  location: string;
  version: string;
  detail: string;
  installCommand: string;
  officialUrl: string;
  source: "required" | "mentioned" | string;
}

export interface Finding {
  skillId: string | null;
  filePath: string;
  line: number;
  severity: Severity;
  ruleId: string;
  title: string;
  excerpt: string;
}

export interface FindingCounts {
  critical: number;
  high: number;
  medium: number;
  low: number;
  info: number;
}

export interface PackDetail {
  pack: PackDetailPack;
  agents: PackAgentState[];
  dependencies: DependencyItem[];
  skills: SkillSummary[];
  scripts: ScriptItem[];
  scriptTotal: number;
  scriptsTruncated: boolean;
  findings: Finding[];
  findingTotal: number;
  findingsTruncated: boolean;
  findingCounts: FindingCounts;
  externalDeps: ExternalDependency[];
  update: SkillUpdateInfo | null;
}

export interface Frontmatter {
  name: string;
  description: string;
  version: string;
  license: string;
  allowedTools: string;
}

export interface Heading {
  level: number;
  text: string;
}

export interface SkillDocument {
  id: string;
  packSlug: string;
  name: string;
  mount: string;
  relDir: string;
  frontmatter: Frontmatter;
  headings: Heading[];
  body: string;
  truncated: boolean;
  chars: number;
  files: number;
  hash: string;
  riskLevel: RiskLevel;
  findings: Finding[];
  summary: string;
  reference: string;
}

export interface DuplicateSkip {
  agentId: string;
  name: string;
  slug: string;
  reason: string;
  existingKind: string;
  existingPath: string;
  existingName: string;
}

export interface ToggleResult {
  packSlug: string;
  agentId: string;
  enabled: boolean;
  addedPacks: string[];
  warnings: string[];
  skipped: DuplicateSkip[];
  mountedLinks?: string[];
}

export interface BatchFailure {
  packSlug: string;
  agentId: string;
  error: AppError;
}

export interface BatchResult {
  succeeded: ToggleResult[];
  failed: BatchFailure[];
}

export interface ClearResult {
  agentId: string;
  disabled: string[];
  failed: BatchFailure[];
}

export interface SummaryResult {
  slug: string;
  summary: string;
  summarySource: string;
  summaryUpdatedAt: string;
}

export interface DependencyInput {
  slug: string;
  kind: "hard" | "soft" | string;
  reason: string;
}

export interface SkillMetadataInput {
  kind?: string | null;
  name?: string | null;
  description?: string | null;
  version?: string | null;
  license?: string | null;
  sourceUrl?: string | null;
  branch?: string | null;
  subpath?: string | null;
}

export interface SkillProfileInput {
  slug: string;
  category: string;
  suitableAgents: string[];
  suitableModels: string[];
  dependencies: DependencyInput[];
  metadata?: SkillMetadataInput | null;
}

export interface SkillProfileResult {
  slug: string;
  category: string;
  suitableAgents: string[];
  suitableModels: string[];
  dependencies: DependencyItem[];
}

export interface InstallInput {
  kind: "folder" | "zip" | "github" | string;
  path: string;
  slug?: string | null;
  category?: string | null;
}

export interface InstallBatchInput {
  inputs: InstallInput[];
}

export interface InstallFailure {
  source: string;
  error: AppError;
}

export interface InstallBatchResult {
  succeeded: InstallResult[];
  failed: InstallFailure[];
}

export interface InstallResult {
  slug: string;
  name: string;
  kind: string;
  subSkills: number;
  category: string;
}

export interface BackgroundTask {
  id: string;
  taskType:
    | "install"
    | "skill_update_scan"
    | "skill_update"
    | "skill_rollback"
    | "app_update_download"
    | "agent_scan"
    | "probe_scan"
    | string;
  lane: "network" | "local" | string;
  title: string;
  source: string;
  kind: string;
  status: "queued" | "running" | "succeeded" | "failed" | "cancelled" | string;
  phase: string;
  progress: number | null;
  message: string;
  error: AppError | null;
  result: InstallResult | null;
  data: Record<string, unknown> | null;
  hint: string;
  retryCount: number;
  maxRetries: number;
  createdAt: string;
  startedAt: string | null;
  finishedAt: string | null;
}

export interface TaskIdInput {
  id: string;
}

export interface AgentCandidate {
  id: string;
  label: string;
  path: string;
  source: string;
}

export interface MetadataImportInput {
  json: string;
}

export interface MetadataImportFailure {
  slug: string;
  error: AppError;
}

export interface MetadataImportResult {
  succeeded: string[];
  failed: MetadataImportFailure[];
}

export interface SourceProbeInput {
  url: string;
  branch?: string | null;
  subpath?: string | null;
}

export interface SourceProbeResult {
  repo: string;
  url: string;
  owner: string;
  repoSlug: string;
  branch: string;
  subpath: string;
  description: string;
  license: string;
  message: string;
}

export interface ProbedSkill {
  key: string;
  name: string;
  kind: "builtin" | "plugin" | "existing" | "managed" | string;
  path: string;
  skillMdPath: string;
  description: string;
  version: string;
  packSlug: string | null;
}

export interface AgentProbe {
  agentId: string;
  label: string;
  path: string;
  exists: boolean;
  skills: ProbedSkill[];
  truncated: boolean;
}

export interface ProbeSkillDocument {
  agentId: string;
  name: string;
  kind: string;
  path: string;
  skillMdPath: string;
  frontmatter: Frontmatter;
  headings: Heading[];
  body: string;
  truncated: boolean;
  chars: number;
  readOnly: boolean;
}

export interface SkillUpdateInfo {
  slug: string;
  status: string;
  localVersion: string;
  remoteSha: string;
  remoteRef: string;
  checkedAt: string;
  message: string;
  officialUrl: string;
}

export interface SkillUpdateResult {
  slug: string;
  backupPath: string;
  subSkills: number;
  message: string;
}

export interface SkillBackup {
  name: string;
  slug: string;
  path: string;
  createdAt: string;
  version: string;
  reason: string;
}

export interface SkillUpdateProgressEvent {
  done: number;
  total: number;
  current: string;
  available: number;
  failed: number;
}

export interface SkillUpdateCompleteEvent {
  checked: number;
  available: number;
  failed: number;
  availableSlugs: string[];
}

export interface AppUpdateAsset {
  name: string;
  url: string;
  size: number;
}

export interface AppUpdateInfo {
  status: string;
  currentVersion: string;
  latestVersion: string;
  releaseUrl: string;
  notes: string;
  publishedAt: string;
  assets: AppUpdateAsset[];
  checkedAt: string;
  message: string;
  downloadedPath?: string | null;
}

export interface AutoUpdateResult {
  skipped: boolean;
  info: AppUpdateInfo | null;
}

export interface ReclassifyResult {
  updated: number;
}

export interface StartupMetrics {
  bootstrapMs: number;
  firstFrameMs: number;
}

export interface StartupReport {
  readyMs: number;
}

export interface ScanStarted {
  started: boolean;
}

export interface ScanStartedEvent {
  mode: string;
  totalPacks: number;
}

export interface ScanProgressEvent {
  mode: string;
  done: number;
  total: number;
  current: string;
  updatedPacks: number;
}

export interface ScanCompleteEvent {
  mode: string;
  totalPacks: number;
  updatedPacks: number;
  totalSkills: number;
  durationMs: number;
}

export interface ScanErrorEvent {
  message: string;
}

export interface ToastItem {
  id: number;
  kind: "success" | "error" | "info" | "pending";
  title: string;
  message?: string;
}

export interface ConfirmRequest {
  title: string;
  description: string;
  confirmLabel: string;
  cancelLabel?: string;
  destructive?: boolean;
  onConfirm: () => void | Promise<void>;
}
