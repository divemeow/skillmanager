export type RiskLevel = "none" | "low" | "medium" | "high" | "critical";
export type Severity = "critical" | "high" | "medium" | "low" | "info";
export type ViewMode = "packs" | "skills";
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

export interface Stats {
  packs: number;
  skills: number;
  mountedCurrent: number;
  riskPacks: number;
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
  agents: AgentInfo[];
  stats: Stats;
  categories: CategoryCount[];
  scan: ScanStatus;
}

export interface ListQuery {
  query: string;
  filter: FilterMode;
  category: string | null;
  agentId: string;
}

export interface PackDetailInput {
  slug: string;
  agentId: string;
}

export interface SkillDocInput {
  skillId: string;
}

export interface ToggleInput {
  packSlug: string;
  agentId: string;
  enabled: boolean;
}

export interface BatchInput {
  packs: string[];
  agentId: string;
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
}

export interface PackListItem {
  slug: string;
  name: string;
  kind: string;
  category: string;
  summary: string;
  skillCount: number;
  version: string;
  license: string;
  riskLevel: RiskLevel;
  riskScore: number;
  mountedAgents: string[];
  enabled: boolean;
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
}

export interface PackAgentState {
  id: string;
  label: string;
  path: string;
  exists: boolean;
  enabled: boolean;
}

export interface DependencyItem {
  slug: string;
  name: string;
  kind: "hard" | "soft" | string;
  reason: string;
  enabled: boolean;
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
}

export interface ToggleResult {
  packSlug: string;
  agentId: string;
  enabled: boolean;
  addedPacks: string[];
  warnings: string[];
}

export interface BatchFailure {
  packSlug: string;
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
