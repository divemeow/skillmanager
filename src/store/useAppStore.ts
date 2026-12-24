import { create } from "zustand";

import { api, subscribeTaskEvents } from "@/lib/api";
import type {
  AgentCandidate,
  AgentInfo,
  AgentProbe,
  AppUpdateInfo,
  BatchResult,
  Bootstrap,
  CategoryCount,
  ConfirmRequest,
  DetailTab,
  DuplicateSkip,
  FilterCounts,
  FilterMode,
  BackgroundTask,
  InstallBatchResult,
  InstallInput,
  MetadataImportResult,
  PackDetail,
  PackListItem,
  Prefs,
  ScanCompleteEvent,
  ScanErrorEvent,
  ScanProgressEvent,
  ScanStartedEvent,
  ScanStatus,
  SkillBackup,
  SkillDocument,
  SkillProfileInput,
  SkillUpdateCompleteEvent,
  SkillUpdateProgressEvent,
  Stats,
  ThemePref,
  ToastItem,
  ToggleResult,
  WorkspaceState,
} from "@/lib/types";
import { errorMessage, packKindLabel } from "@/lib/utils";

const bootStart = typeof performance !== "undefined" ? performance.now() : 0;

export const EMPTY_AGENT_IDS: string[] = [];

function readPref(key: string): string | null {
  try {
    return typeof localStorage !== "undefined" ? localStorage.getItem(key) : null;
  } catch {
    return null;
  }
}

function writePref(key: string, value: string) {
  try {
    if (typeof localStorage !== "undefined") localStorage.setItem(key, value);
  } catch {
    // UI preferences are best-effort only.
  }
}

export function pendingKey(kind: string, a = "", b = "") {
  return [kind, a, b].filter(Boolean).join(":");
}

function normalizeTheme(raw: unknown): ThemePref {
  return raw === "light" || raw === "dark" || raw === "system" ? raw : "system";
}

export function applyTheme(theme: ThemePref) {
  if (typeof document === "undefined") return;
  const systemDark =
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-color-scheme: dark)").matches;
  const dark = theme === "dark" || (theme === "system" && systemDark);
  const root = document.documentElement;
  root.dataset.theme = dark ? "dark" : "light";
  root.style.colorScheme = dark ? "dark" : "light";
}

function nextFrames(times = 2): Promise<void> {
  if (typeof requestAnimationFrame !== "function") return Promise.resolve();
  return new Promise((resolve) => {
    let left = times;
    const tick = () => {
      left -= 1;
      if (left <= 0) resolve();
      else requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
}

function omitKey(record: Record<string, boolean>, key: string): Record<string, boolean> {
  if (!(key in record)) return record;
  const next = { ...record };
  delete next[key];
  return next;
}

function fallbackCopy(text: string) {
  if (typeof document === "undefined") throw new Error("当前环境不支持剪贴板");
  const area = document.createElement("textarea");
  area.value = text;
  area.setAttribute("readonly", "");
  area.style.position = "fixed";
  area.style.opacity = "0";
  document.body.appendChild(area);
  area.select();
  const ok = typeof document.execCommand === "function" && document.execCommand("copy");
  document.body.removeChild(area);
  if (!ok) throw new Error("当前环境不支持剪贴板");
}

export interface SkillScanState {
  running: boolean;
  done: number;
  total: number;
  current: string;
  available: number;
  failed: number;
  last: SkillUpdateCompleteEvent | null;
}

const EMPTY_SCAN: SkillScanState = {
  running: false,
  done: 0,
  total: 0,
  current: "",
  available: 0,
  failed: 0,
  last: null,
};

export const TERMINAL_TASK_STATUSES = new Set(["succeeded", "failed", "cancelled"]);

function mergeTask(list: BackgroundTask[], task: BackgroundTask): BackgroundTask[] {
  const index = list.findIndex((item) => item.id === task.id);
  if (index >= 0) {
    const existing = list[index];
    // A retry restarts the same task id: accept its queued snapshot over a terminal one.
    const isRestart = !TERMINAL_TASK_STATUSES.has(task.status) && task.phase === "等待重试";
    const existingIsNewer =
      !isRestart &&
      (TERMINAL_TASK_STATUSES.has(existing.status) ||
        (!TERMINAL_TASK_STATUSES.has(task.status) && Boolean(existing.startedAt) && !task.startedAt));
    if (existingIsNewer) return list;
    const next = list.slice();
    next[index] = task;
    return next;
  }
  return [...list, task];
}

interface AppStore {
  booted: boolean;
  bootError: string | null;
  version: string;
  workspace: WorkspaceState | null;
  dataDir: string;
  agents: AgentInfo[];
  prefs: Prefs | null;
  stats: Stats;
  scan: ScanStatus;
  query: string;
  filter: FilterMode;
  category: string | null;
  categories: CategoryCount[];
  packs: PackListItem[];
  packTotal: number;
  counts: FilterCounts;
  listLoading: boolean;
  listError: string | null;
  selectedSlug: string | null;
  detail: PackDetail | null;
  detailLoading: boolean;
  detailError: string | null;
  selectedSkillId: string | null;
  doc: SkillDocument | null;
  docLoading: boolean;
  docError: string | null;
  activeTab: DetailTab;
  pending: Record<string, boolean>;
  selection: string[];
  toasts: ToastItem[];
  confirm: ConfirmRequest | null;
  confirmPending: boolean;
  theme: ThemePref;
  detailRefreshTick: number;
  duplicateDialog: DuplicateSkip[] | null;
  settingsOpen: boolean;
  importOpen: boolean;
  metadataOpen: boolean;
  editProfileOpen: boolean;
  probeOpen: boolean;
  probes: AgentProbe[] | null;
  probesLoading: boolean;
  probesError: string | null;
  skillScan: SkillScanState;
  appUpdate: AppUpdateInfo | null;
  tasks: BackgroundTask[];
  tasksOpen: boolean;
  agentCandidates: AgentCandidate[];
  skillBackups: SkillBackup[];

  init: () => Promise<void>;
  retryInit: () => Promise<void>;
  refreshBootstrap: () => Promise<void>;
  setQuery: (query: string) => void;
  setFilter: (filter: FilterMode) => Promise<void>;
  setCategory: (category: string | null) => Promise<void>;
  loadListNow: (options?: { silent?: boolean }) => Promise<void>;
  selectPack: (slug: string, options?: { skillId?: string; tab?: DetailTab }) => Promise<void>;
  setActiveTab: (tab: DetailTab) => Promise<void>;
  selectSkill: (skillId: string) => Promise<void>;
  refreshDetail: () => Promise<void>;
  togglePack: (slug: string, enabled: boolean, agentIdsOverride?: string[]) => Promise<void>;
  togglePackForAgent: (slug: string, agentId: string, enabled: boolean) => Promise<void>;
  setSelectedAgentIds: (ids: string[]) => Promise<boolean>;
  updatePrefs: (patch: Partial<Prefs>) => Promise<boolean>;
  setTheme: (theme: ThemePref) => void;
  batchSet: (enabled: boolean) => Promise<void>;
  clearAgent: (agentId: string) => Promise<void>;
  rescan: () => Promise<void>;
  updateSummary: (summary: string) => Promise<boolean>;
  updateSkillSummary: (skillId: string, summary: string) => Promise<boolean>;
  importSkillSummaries: (packSlug: string, json: string) => Promise<MetadataImportResult | null>;
  updateSkillProfile: (input: SkillProfileInput) => Promise<boolean>;
  reclassifyAll: () => Promise<void>;
  installSkill: (input: InstallInput) => Promise<boolean>;
  installSkills: (inputs: InstallInput[]) => Promise<InstallBatchResult | null>;
  startInstallJobs: (inputs: InstallInput[]) => Promise<boolean>;
  openTasks: () => void;
  closeTasks: () => void;
  cancelTask: (id: string) => Promise<void>;
  clearFinishedTasks: () => Promise<void>;
  retryTask: (id: string) => Promise<void>;
  handleTaskUpdate: (task: BackgroundTask) => Promise<void>;
  startAgentScan: () => Promise<boolean>;
  addAgentTarget: (path: string, label?: string) => Promise<boolean>;
  startProbeScan: () => Promise<void>;
  addCategory: (name: string) => Promise<boolean>;
  renameCategory: (from: string, to: string) => Promise<boolean>;
  deleteCategory: (name: string) => Promise<boolean>;
  importMetadata: (json: string) => Promise<MetadataImportResult | null>;
  openSettings: () => Promise<void>;
  closeSettings: () => void;
  openImport: () => void;
  closeImport: () => void;
  openMetadataImport: () => void;
  closeMetadataImport: () => void;
  openEditProfile: () => void;
  closeEditProfile: () => void;
  openProbe: () => Promise<void>;
  closeProbe: () => void;
  loadProbes: () => Promise<void>;
  closeDuplicateDialog: () => void;
  scanSkillUpdates: () => Promise<void>;
  handleSkillUpdateProgress: (event: SkillUpdateProgressEvent) => void;
  handleSkillUpdateComplete: (event: SkillUpdateCompleteEvent) => Promise<void>;
  checkSkillUpdate: (slug: string) => Promise<void>;
  updateSkill: (slug: string) => Promise<void>;
  startAllSkillUpdates: () => Promise<boolean>;
  loadSkillBackups: (slug: string) => Promise<void>;
  rollbackSkill: (slug: string, backup?: string) => Promise<void>;
  checkAppUpdate: () => Promise<void>;
  maybeAutoUpdate: () => Promise<void>;
  downloadAppUpdate: (assetName: string) => Promise<void>;
  installAppUpdate: () => Promise<void>;
  setWorkspace: (path: string) => Promise<boolean>;
  openExternal: (url: string) => void;
  copyText: (text: string, successTitle?: string) => Promise<boolean>;
  toggleSelection: (slug: string) => void;
  clearSelection: () => void;
  requestConfirm: (request: ConfirmRequest) => void;
  closeConfirm: () => void;
  acceptConfirm: () => Promise<void>;
  addToast: (kind: ToastItem["kind"], title: string, message?: string) => void;
  dismissToast: (id: number) => void;
  handleScanStarted: (event: ScanStartedEvent) => void;
  handleScanProgress: (event: ScanProgressEvent) => void;
  handleScanComplete: (event: ScanCompleteEvent) => Promise<void>;
  handleScanError: (event: ScanErrorEvent) => void;
}

let initPromise: Promise<void> | null = null;
let tasksSubscribed = false;
let listSeq = 0;
let detailSeq = 0;
let docSeq = 0;
let toastSeq = 0;
let queryTimer: ReturnType<typeof setTimeout> | null = null;

const EMPTY_STATS: Stats = { skills: 0, subSkills: 0, mountedSelected: 0, riskSkills: 0 };

function currentSelected(state: { prefs: Prefs | null; agents: AgentInfo[] }): string[] {
  const selected = state.prefs?.selectedAgents ?? [];
  if (selected.length) return selected;
  const first = state.agents[0]?.id;
  return first ? [first] : [];
}

function agentLabels(agents: AgentInfo[], ids: string[]): string {
  return ids.map((id) => agents.find((a) => a.id === id)?.label ?? id).join("、");
}

export const useAppStore = create<AppStore>((set, get) => {
  const applyBootstrap = (boot: Bootstrap) => {
    const theme = normalizeTheme(boot.prefs.theme);
    writePref("sm.theme", theme);
    applyTheme(theme);
    set({
      version: boot.version,
      workspace: boot.workspace,
      dataDir: boot.dataDir,
      agents: boot.agents,
      prefs: boot.prefs,
      stats: boot.stats,
      scan: boot.scan,
      categories: boot.categories,
      theme,
    });
  };

  const loadDoc = async (skillId: string) => {
    const seq = ++docSeq;
    set({ docLoading: true, docError: null });
    try {
      const doc = await api.getSkillDocument({ skillId });
      if (seq !== docSeq) return;
      set({ doc, docLoading: false });
    } catch (error) {
      if (seq !== docSeq) return;
      set({ docLoading: false, docError: errorMessage(error), doc: null });
    }
  };

  const reloadAfterMutation = async () => {
    await get().refreshBootstrap();
    await get().loadListNow({ silent: true });
    if (get().selectedSlug) await get().refreshDetail();
  };

  const runToggle = async (slug: string, agentIds: string[], enabled: boolean) => {
    const state = get();
    const key = pendingKey("toggle", slug, agentIds.join(","));
    if (state.pending[key]) return;
    set((s) => ({ pending: { ...s.pending, [key]: true } }));
    const packName =
      state.packs.find((p) => p.slug === slug)?.name ??
      (state.detail?.pack.slug === slug ? state.detail.pack.name : slug);
    const packKind =
      state.packs.find((p) => p.slug === slug)?.kind ??
      (state.detail?.pack.slug === slug ? state.detail.pack.kind : "");
    try {
      const result: BatchResult = await api.setPackEnabled({
        packSlug: slug,
        agentIds,
        enabled,
      });
      const skipped = result.succeeded.flatMap((item) => item.skipped);
      const failures = result.failed;
      const active = result.succeeded.filter((item) => (enabled ? item.enabled : !item.enabled));
      const addedDeps = Array.from(
        new Set(
          result.succeeded.flatMap((item) => item.addedPacks).filter((dep) => dep !== slug),
        ),
      );
      if (skipped.length) set({ duplicateDialog: skipped });
      if (failures.length) {
        get().addToast(
          active.length ? "info" : "error",
          enabled ? "部分目标挂载失败" : "部分目标撤下失败",
          failures
            .slice(0, 3)
            .map(
              (f) =>
                `${state.agents.find((a) => a.id === f.agentId)?.label ?? f.agentId}：${f.error.message}`,
            )
            .join("；"),
        );
      } else if (enabled) {
        if (active.length) {
          const labels = agentLabels(state.agents, active.map((item) => item.agentId));
          const depNames = addedDeps.map(
            (dep) => state.packs.find((p) => p.slug === dep)?.name ?? dep,
          );
          const mountedLinks = Array.from(
            new Set(result.succeeded.flatMap((item) => item.mountedLinks ?? [])),
          );
          const subskillHint =
            (packKind === "bundle" || packKind === "companion") && mountedLinks.length > 0
              ? ` · 已挂载 ${mountedLinks.length} 个子技能，可在智能体里用 /子技能名 引用（如 /${mountedLinks[0]}）`
              : "";
          get().addToast(
            "success",
            `已挂载 ${packName}`,
            `目标：${labels}${depNames.length ? ` · 同时启用依赖：${depNames.join("、")}` : ""}${subskillHint}`,
          );
        } else if (!skipped.length) {
          get().addToast("info", `没有需要挂载的目标：${packName}`);
        }
      } else if (active.length) {
        get().addToast(
          "info",
          `已从 ${agentLabels(state.agents, active.map((item) => item.agentId))} 撤下 ${packName}`,
        );
      }
      await reloadAfterMutation();
    } catch (error) {
      get().addToast("error", enabled ? "挂载失败" : "撤下失败", errorMessage(error));
    } finally {
      set((s) => ({ pending: omitKey(s.pending, key) }));
    }
  };

  const store: AppStore = {
    booted: false,
    bootError: null,
    version: "1.3.5",
    workspace: null,
    dataDir: "",
    agents: [],
    prefs: null,
    stats: EMPTY_STATS,
    scan: {
      state: "idle",
      mode: null,
      done: 0,
      total: 0,
      current: null,
      updatedPacks: null,
      lastScanAt: null,
      message: null,
      durationMs: null,
    },
    query: "",
    filter: "all",
    category: null,
    categories: [],
    packs: [],
    packTotal: 0,
    counts: { all: 0, enabled: 0, risk: 0, updates: 0 },
    listLoading: false,
    listError: null,
    selectedSlug: null,
    detail: null,
    detailLoading: false,
    detailError: null,
    selectedSkillId: null,
    doc: null,
    docLoading: false,
    docError: null,
    activeTab: "overview",
    pending: {},
    selection: [],
    toasts: [],
    confirm: null,
    confirmPending: false,
    theme: normalizeTheme(readPref("sm.theme")),
    detailRefreshTick: 0,
    duplicateDialog: null,
    settingsOpen: false,
    importOpen: false,
    metadataOpen: false,
    editProfileOpen: false,
    probeOpen: false,
    probes: null,
    probesLoading: false,
    probesError: null,
    skillScan: EMPTY_SCAN,
    appUpdate: null,
    tasks: [],
    tasksOpen: false,
    agentCandidates: [],
    skillBackups: [],

    init: async () => {
      if (initPromise) return initPromise;
      initPromise = (async () => {
        if (!tasksSubscribed) {
          tasksSubscribed = true;
          subscribeTaskEvents({
            onUpdate: (task) => {
              void useAppStore.getState().handleTaskUpdate(task);
            },
          }).catch(() => undefined);
        }
        const t0 = typeof performance !== "undefined" ? performance.now() : 0;
        try {
          const boot = await api.bootstrap();
          applyBootstrap(boot);
          set({ booted: true, bootError: null });
          if (boot.workspace.configured) {
            try {
              const tasks = await api.listTasks();
              if (tasks.length) set({ tasks });
            } catch {
              // Background task history is optional at boot.
            }
            await get().loadListNow();
            const first =
              get().packs.find((pack) => pack.kind !== "companion" && pack.skillCount > 0) ??
              get().packs[0];
            if (first) await get().selectPack(first.slug);
          }
          const bootstrapMs = (typeof performance !== "undefined" ? performance.now() : 0) - t0;
          await nextFrames(2);
          const firstFrameMs =
            (typeof performance !== "undefined" ? performance.now() : 0) - bootStart;
          api.reportUiReady({ bootstrapMs, firstFrameMs }).catch(() => undefined);
        } catch (error) {
          set({ booted: true, bootError: errorMessage(error) });
        }
      })();
      return initPromise;
    },

    retryInit: async () => {
      initPromise = null;
      set({ booted: false, bootError: null });
      await get().init();
    },

    refreshBootstrap: async () => {
      try {
        const boot = await api.bootstrap();
        applyBootstrap(boot);
      } catch {
        // Bootstrap refresh is best-effort; explicit actions surface errors.
      }
    },

    refreshDetail: async () => {
      const { selectedSlug, selectedSkillId } = get();
      if (!selectedSlug) return;
      await get().selectPack(selectedSlug, { skillId: selectedSkillId ?? undefined });
    },

    loadListNow: async (options) => {
      const seq = ++listSeq;
      const state = get();
      const { query, filter, category } = state;
      const agentIds = currentSelected(state);
      if (!options?.silent) set({ listLoading: true, listError: null });
      try {
        const res = await api.listPacks({ query, filter, category, agentIds });
        if (seq !== listSeq) return;
        set({
          packs: res.items,
          packTotal: res.total,
          counts: res.counts,
          categories: res.categories,
          listLoading: false,
          listError: null,
        });
      } catch (error) {
        if (seq !== listSeq) return;
        set({ listLoading: false, listError: errorMessage(error) });
      }
    },

    setQuery: (query) => {
      set({ query, selection: [] });
      if (queryTimer) clearTimeout(queryTimer);
      queryTimer = setTimeout(() => {
        queryTimer = null;
        void get().loadListNow();
      }, 120);
    },

    setFilter: async (filter) => {
      set({ filter, selection: [] });
      await get().loadListNow();
    },

    setCategory: async (category) => {
      const next = category === get().category ? null : category;
      set({ category: next, selection: [] });
      await get().loadListNow();
    },

    selectPack: async (slug, options) => {
      const seq = ++detailSeq;
      set((state) => ({
        selectedSlug: slug,
        detailLoading: true,
        detailError: null,
        doc: state.selectedSlug === slug ? state.doc : null,
        selectedSkillId:
          options?.skillId ?? (state.selectedSlug === slug ? state.selectedSkillId : null),
        activeTab: options?.tab ?? state.activeTab,
        skillBackups: state.selectedSlug === slug ? state.skillBackups : [],
      }));
      const agentIds = currentSelected(get());
      try {
        const detail = await api.getPackDetail({ slug, agentIds });
        if (seq !== detailSeq) return;
        const preferred =
          options?.skillId && detail.skills.some((s) => s.id === options.skillId)
            ? options.skillId
            : (detail.skills[0]?.id ?? null);
        set({
          detail,
          detailLoading: false,
          detailError: null,
          selectedSkillId: preferred,
          detailRefreshTick: get().detailRefreshTick + 1,
        });
        void get().loadSkillBackups(slug);
        if (get().activeTab === "doc" && preferred) {
          await loadDoc(preferred);
        }
      } catch (error) {
        if (seq !== detailSeq) return;
        set({
          detailLoading: false,
          detailError: errorMessage(error),
          detail: null,
        });
      }
    },

    setActiveTab: async (tab) => {
      set({ activeTab: tab });
      if (tab === "doc") {
        const { selectedSkillId, doc } = get();
        if (selectedSkillId && (!doc || doc.id !== selectedSkillId)) {
          await loadDoc(selectedSkillId);
        }
      }
    },

    selectSkill: async (skillId) => {
      set({ selectedSkillId: skillId, activeTab: "doc" });
      await loadDoc(skillId);
    },

    togglePack: async (slug, enabled, agentIdsOverride) => {
      const state = get();
      const agentIds = agentIdsOverride?.length ? agentIdsOverride : currentSelected(state);
      if (!agentIds.length) {
        get().addToast("info", "请先选择至少一个挂载目标");
        return;
      }
      await runToggle(slug, agentIds, enabled);
    },

    togglePackForAgent: async (slug, agentId, enabled) => {
      await runToggle(slug, [agentId], enabled);
    },

    setSelectedAgentIds: async (ids) => {
      const state = get();
      if (!state.prefs) return false;
      const visible = new Set(state.prefs.visibleAgents);
      const selected = state.prefs.selectedAgents;
      const known = new Set(state.agents.map((a) => a.id));
      const nextSelected: string[] = [];
      for (const id of ids) {
        if (visible.has(id) && known.has(id) && !nextSelected.includes(id)) nextSelected.push(id);
      }
      if (nextSelected.length === 0) {
        get().addToast("info", "至少保留一个挂载目标", "可在设置中调整显示的目标。");
        return false;
      }
      const same =
        nextSelected.length === selected.length &&
        nextSelected.every((id, index) => selected[index] === id);
      if (same) return true;
      set({ selection: [] });
      return get().updatePrefs({ selectedAgents: nextSelected });
    },

    updatePrefs: async (patch) => {
      const state = get();
      if (!state.prefs) return false;
      const key = pendingKey("prefs");
      if (state.pending[key]) return false;
      if (patch.theme) {
        const theme = normalizeTheme(patch.theme);
        writePref("sm.theme", theme);
        applyTheme(theme);
        set({ theme });
      }
      const before = state.prefs;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const saved = await api.updatePrefs({ ...before, ...patch });
        const theme = normalizeTheme(saved.theme);
        writePref("sm.theme", theme);
        applyTheme(theme);
        const selectedChanged =
          JSON.stringify(saved.selectedAgents) !== JSON.stringify(before.selectedAgents);
        set({
          prefs: saved,
          theme,
          pending: omitKey(get().pending, key),
        });
        await get().refreshBootstrap();
        if (selectedChanged) {
          await get().loadListNow({ silent: true });
          if (get().selectedSlug) await get().refreshDetail();
        }
        return true;
      } catch (error) {
        set((s) => ({ pending: omitKey(s.pending, key) }));
        get().addToast("error", "保存设置失败", errorMessage(error));
        await get().refreshBootstrap();
        return false;
      }
    },

    setTheme: (theme) => {
      const normalized = normalizeTheme(theme);
      writePref("sm.theme", normalized);
      applyTheme(normalized);
      set({ theme: normalized });
      if (get().prefs) void get().updatePrefs({ theme: normalized });
    },

    batchSet: async (enabled) => {
      const state = get();
      const packs = [...state.selection];
      const agentIds = currentSelected(state);
      if (!packs.length) return;
      const key = pendingKey("batch");
      if (state.pending[key]) return;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const result = await api.batchSetEnabled({ packs, agentIds, enabled });
        const skipped = result.succeeded.flatMap((item) => item.skipped);
        const failures = result.failed;
        const targets = agentLabels(state.agents, agentIds);
        if (skipped.length) set({ duplicateDialog: skipped });
        if (failures.length) {
          get().addToast(
            result.succeeded.length ? "info" : "error",
            `${result.succeeded.length} 个目标操作成功，${failures.length} 个失败`,
            failures
              .slice(0, 3)
              .map(
                (f) =>
                  `${f.packSlug}（${state.agents.find((a) => a.id === f.agentId)?.label ?? f.agentId}）：${f.error.message}`,
              )
              .join("；"),
          );
        } else if (enabled) {
          get().addToast(
            skipped.length ? "info" : "success",
            skipped.length
              ? `已处理 ${packs.length} 个技能（跳过 ${skipped.length} 项重复）`
              : `已挂载 ${packs.length} 个技能`,
            `目标：${targets}`,
          );
        } else {
          get().addToast("success", `已撤下 ${packs.length} 个技能`, `目标：${targets}`);
        }
        set((s) => ({ pending: omitKey(s.pending, key), selection: [] }));
        await reloadAfterMutation();
      } catch (error) {
        set((s) => ({ pending: omitKey(s.pending, key) }));
        get().addToast("error", "批量操作失败", errorMessage(error));
      }
    },

    clearAgent: async (agentId) => {
      const state = get();
      const key = pendingKey("clear", agentId);
      if (state.pending[key]) return;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      const label = state.agents.find((a) => a.id === agentId)?.label ?? agentId;
      try {
        const result = await api.clearAgent(agentId);
        if (result.failed.length) {
          get().addToast(
            "error",
            `已撤下 ${result.disabled.length} 个，${result.failed.length} 个失败`,
            result.failed.map((f) => `${f.packSlug}：${f.error.message}`).join("；"),
          );
        } else {
          get().addToast("success", `已清空 ${label} 的 ${result.disabled.length} 个挂载`);
        }
        set((s) => ({ pending: omitKey(s.pending, key), selection: [] }));
        await reloadAfterMutation();
      } catch (error) {
        set((s) => ({ pending: omitKey(s.pending, key) }));
        get().addToast("error", "清空失败", errorMessage(error));
      }
    },

    rescan: async () => {
      const key = pendingKey("rescan");
      if (get().pending[key]) return;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        await api.rescanVault();
        get().addToast("info", "已开始后台全量扫描", "界面可继续使用，完成后会自动刷新列表");
      } catch (error) {
        get().addToast("error", "无法开始扫描", errorMessage(error));
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    updateSummary: async (summary) => {
      const state = get();
      const detail = state.detail;
      if (!detail) return false;
      const key = pendingKey("summary", detail.pack.slug);
      if (state.pending[key]) return false;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const saved = await api.updateSummary({ packSlug: detail.pack.slug, summary });
        const current = get();
        set({
          pending: omitKey(current.pending, key),
          packs: current.packs.map((p) =>
            p.slug === saved.slug ? { ...p, summary: saved.summary, summarySource: saved.summarySource } : p,
          ),
          detail:
            current.detail && current.detail.pack.slug === saved.slug
              ? {
                  ...current.detail,
                  pack: {
                    ...current.detail.pack,
                    summary: saved.summary,
                    summarySource: saved.summarySource,
                    summaryUpdatedAt: saved.summaryUpdatedAt,
                  },
                }
              : current.detail,
        });
        get().addToast("success", "中文概述已保存");
        return true;
      } catch (error) {
        set((s) => ({ pending: omitKey(s.pending, key) }));
        get().addToast("error", "保存失败", errorMessage(error));
        return false;
      }
    },

    updateSkillSummary: async (skillId, summary) => {
      const key = pendingKey("skillSummary", skillId);
      if (get().pending[key]) return false;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const saved = await api.updateSkillSummary(skillId, summary);
        const current = get();
        set({
          detail: current.detail
            ? {
                ...current.detail,
                skills: current.detail.skills.map((item) =>
                  item.id === saved.id ? { ...item, summary: saved.summary } : item,
                ),
              }
            : current.detail,
          doc: current.doc && current.doc.id === saved.id ? { ...current.doc, summary: saved.summary } : current.doc,
        });
        get().addToast("success", saved.summary ? "简要中文描述已保存" : "已清除简要中文描述");
        return true;
      } catch (error) {
        get().addToast("error", "保存简要描述失败", errorMessage(error));
        return false;
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    importSkillSummaries: async (packSlug, json) => {
      const key = pendingKey("skillSummariesImport", packSlug);
      if (get().pending[key]) return null;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const result = await api.importSkillSummaries(packSlug, json);
        const failed = result.failed.length;
        get().addToast(
          failed ? "info" : "success",
          failed ? `部分简述未导入（${failed} 条失败）` : "子技能简述已导入",
          `已更新 ${result.succeeded.length} 条${failed ? `；${result.failed.slice(0, 3).map((item) => `${item.slug}：${item.error.message}`).join("；")}` : ""}`,
        );
        await get().refreshDetail();
        return result;
      } catch (error) {
        get().addToast("error", "导入子技能简述失败", errorMessage(error));
        return null;
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    updateSkillProfile: async (input) => {
      const key = pendingKey("profile", input.slug);
      if (get().pending[key]) return false;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        await api.updateSkillProfile(input);
        get().addToast("success", "技能资料已保存", "元数据、分类、适用标签与依赖已标记为手动维护，扫描不会覆盖。");
        set({ editProfileOpen: false });
        await reloadAfterMutation();
        return true;
      } catch (error) {
        get().addToast("error", "保存资料失败", errorMessage(error));
        return false;
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    reclassifyAll: async () => {
      const key = pendingKey("reclassify");
      if (get().pending[key]) return;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const result = await api.reclassifyAll();
        get().addToast("success", `已按新规则重新分类 ${result.updated} 个技能`);
        await reloadAfterMutation();
      } catch (error) {
        get().addToast("error", "重新分类失败", errorMessage(error));
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    installSkill: async (input) => {
      const key = pendingKey("install");
      if (get().pending[key]) return false;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const result = await api.installSkill(input);
        get().addToast(
          "success",
          `已安装${packKindLabel(result.kind)} ${result.name}`,
          `位置 vault/_packs/${result.slug} · 分类：${result.category} · ${
            result.kind === "skill"
              ? "单技能"
              : `含 ${result.subSkills} 个子技能，可用总开关整体挂载`
          } · 新技能默认没有中文概述`,
        );
        set({
          importOpen: false,
          query: "",
          filter: "all",
          category: null,
          selection: [],
        });
        await get().refreshBootstrap();
        await get().loadListNow({ silent: true });
        await get().selectPack(result.slug);
        return true;
      } catch (error) {
        get().addToast("error", "安装技能失败", errorMessage(error));
        return false;
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    installSkills: async (inputs) => {
      const key = pendingKey("install");
      if (get().pending[key]) return null;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const result = await api.installSkills(inputs);
        const okCount = result.succeeded.length;
        const failCount = result.failed.length;
        if (okCount > 0) {
          const bundleCount = result.succeeded.filter((item) => item.kind !== "skill").length;
          const skillCount = okCount - bundleCount;
          get().addToast(
            failCount ? "info" : "success",
            failCount ? "批量安装部分完成" : "批量安装完成",
            `成功安装 ${okCount} 个（技能 ${skillCount} · 技能包 ${bundleCount}）${failCount ? ` · 失败 ${failCount} 个` : ""}`,
          );
          set({ query: "", filter: "all", category: null, selection: [] });
          await get().refreshBootstrap();
          await get().loadListNow({ silent: true });
          const first = result.succeeded[0];
          if (first) await get().selectPack(first.slug);
        } else if (failCount > 0) {
          get().addToast("error", "批量安装失败", `全部 ${failCount} 个来源都未能安装，请查看详细错误。`);
        }
        return result;
      } catch (error) {
        get().addToast("error", "批量安装失败", errorMessage(error));
        return null;
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    startInstallJobs: async (inputs) => {
      const key = pendingKey("tasksStart");
      if (get().pending[key]) return false;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const tasks = await api.startInstallJobs(inputs);
        if (tasks.length === 0) return false;
        const immediate = tasks.filter((task) => TERMINAL_TASK_STATUSES.has(task.status));
        const active = tasks.filter((task) => !TERMINAL_TASK_STATUSES.has(task.status));
        if (active.length > 0) {
          set((state) => ({
            tasks: active.reduce(mergeTask, state.tasks),
            tasksOpen: true,
          }));
          get().addToast(
            "info",
            `已创建 ${tasks.length} 个后台任务`,
            "可在顶栏「后台任务」查看进度或取消；安装期间页面可正常操作。",
          );
        } else {
          set({ tasksOpen: true });
        }
        // A backend that completes tasks synchronously returns terminal snapshots;
        // feed them through the same update path as background events.
        for (const task of immediate) await get().handleTaskUpdate(task);
        return true;
      } catch (error) {
        get().addToast("error", "创建后台任务失败", errorMessage(error));
        return false;
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    openTasks: () => set({ tasksOpen: true }),
    closeTasks: () => set({ tasksOpen: false }),

    cancelTask: async (id) => {
      const key = pendingKey("taskCancel", id);
      if (get().pending[key]) return;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const task = await api.cancelTask(id);
        await get().handleTaskUpdate(task);
      } catch (error) {
        get().addToast("error", "取消后台任务失败", errorMessage(error));
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    clearFinishedTasks: async () => {
      try {
        const tasks = await api.clearFinishedTasks();
        set({ tasks });
      } catch (error) {
        get().addToast("error", "清除后台任务失败", errorMessage(error));
      }
    },

    retryTask: async (id) => {
      const key = pendingKey("taskRetry", id);
      if (get().pending[key]) return;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const task = await api.retryTask(id);
        await get().handleTaskUpdate(task);
      } catch (error) {
        get().addToast("error", "重试后台任务失败", errorMessage(error));
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    handleTaskUpdate: async (task) => {
      const previous = get().tasks.find((item) => item.id === task.id);
      set((state) => ({ tasks: mergeTask(state.tasks, task) }));
      if (task.taskType === "probe_scan") {
        if (task.status === "queued" || task.status === "running") {
          set({ probesLoading: true, probesError: null });
        } else if (task.status === "succeeded") {
          const probes = Array.isArray(task.data?.probes) ? (task.data?.probes as AgentProbe[]) : [];
          set({ probes, probesLoading: false, probesError: null });
        } else if (task.status === "failed") {
          set({
            probesLoading: false,
            probesError: task.error?.message ?? task.message ?? "探查失败",
          });
        } else if (task.status === "cancelled") {
          set({ probesLoading: false });
        }
        return;
      }
      if (task.taskType === "agent_scan") {
        if (task.status === "succeeded") {
          const raw = task.data?.candidates;
          const candidates = Array.isArray(raw) ? (raw as AgentCandidate[]) : [];
          set({ agentCandidates: candidates });
          get().addToast(
            "info",
            "挂载目标扫描完成",
            candidates.length > 0
              ? `发现 ${candidates.length} 个可添加的目录，请在设置中选择需要添加的挂载目标（不会自动修改）。`
              : "没有发现新的智能体框架目录；可手动添加目录。",
          );
        } else if (task.status === "failed") {
          get().addToast(
            "error",
            "扫描挂载目标失败",
            task.error?.message ?? task.message ?? "扫描失败",
          );
        }
        return;
      }
      if (task.taskType === "skill_update" || task.taskType === "skill_rollback") {
        if (!TERMINAL_TASK_STATUSES.has(task.status)) return;
        if (previous && previous.status === task.status) return;
        const slug = task.source || String(task.data?.slug ?? "");
        const message = String(task.data?.message ?? task.message ?? "");
        if (task.status === "succeeded") {
          get().addToast(
            "success",
            task.taskType === "skill_update" ? `已更新 ${slug}` : `已回滚 ${slug}`,
            message,
          );
          await get().refreshBootstrap();
          await get().loadListNow({ silent: true });
          if (slug && get().selectedSlug === slug) await get().refreshDetail();
        } else if (task.status === "failed") {
          get().addToast(
            "error",
            task.taskType === "skill_update" ? "更新技能失败" : "回滚技能失败",
            [task.error?.message ?? task.message, task.hint].filter(Boolean).join(" "),
          );
        } else if (task.status === "cancelled") {
          get().addToast(
            "info",
            task.taskType === "skill_update" ? "已取消技能更新" : "已取消版本回滚",
            task.message,
          );
        }
        return;
      }
      if (!TERMINAL_TASK_STATUSES.has(task.status)) return;
      if (previous && previous.status === task.status) return;
      if (task.taskType === "app_update_download") {
        if (task.status === "succeeded") {
          try {
            const info = await api.getAppUpdateLatest();
            if (info) set({ appUpdate: info });
          } catch {
            // Refresh is best-effort; the task data still carries the download path.
          }
          get().addToast("success", "安装包已下载", task.message);
        } else if (task.status === "failed") {
          get().addToast(
            "error",
            "下载应用更新失败",
            [task.error?.message ?? task.message, task.hint].filter(Boolean).join(" "),
          );
        } else if (task.status === "cancelled") {
          get().addToast("info", "已取消下载应用更新", task.message);
        }
        return;
      }
      if (task.taskType === "skill_update_scan") {
        if (task.status === "failed") {
          set((s) => ({ skillScan: { ...s.skillScan, running: false } }));
          get().addToast(
            "error",
            "扫描技能更新失败",
            task.error?.message ?? task.message ?? "扫描失败",
          );
        }
        return;
      }
      if (task.taskType !== "install") return;
      if (task.status === "succeeded") {
        const result = task.result;
        const label = result ? packKindLabel(result.kind) : "技能";
        get().addToast(
          "success",
          result ? `已安装${label} ${result.name}` : "后台安装任务完成",
          result
            ? `位置 vault/_packs/${result.slug} · 分类：${result.category} · ${
                result.kind === "skill"
                  ? "单技能"
                  : `含 ${result.subSkills} 个子技能，可用总开关整体挂载`
              }`
            : task.message,
        );
        await get().refreshBootstrap();
        await get().loadListNow({ silent: true });
        if (result && get().selectedSlug === result.slug) await get().refreshDetail();
      } else if (task.status === "failed") {
        get().addToast(
          "error",
          "后台安装任务失败",
          [task.error?.message ?? task.message, task.hint].filter(Boolean).join(" "),
        );
      } else if (task.status === "cancelled") {
        get().addToast("info", "安装任务已取消", task.message);
      }
    },

    startAgentScan: async () => {
      const key = pendingKey("agentScan");
      if (get().pending[key]) return false;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const task = await api.startAgentScan();
        const immediate = TERMINAL_TASK_STATUSES.has(task.status);
        await get().handleTaskUpdate(task);
        if (!immediate) {
          get().addToast("info", "已开始扫描挂载目标", "扫描在后台进行，完成后请在列表中选择需要添加的目录。");
        }
        return true;
      } catch (error) {
        get().addToast("error", "扫描挂载目标失败", errorMessage(error));
        return false;
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    addAgentTarget: async (path, label) => {
      const key = pendingKey("addAgent");
      if (get().pending[key]) return false;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const boot = await api.addAgentTarget({ path, label: label ?? null });
        applyBootstrap(boot);
        set((state) => ({
          agentCandidates: state.agentCandidates.filter(
            (candidate) => candidate.path.toLowerCase() !== path.toLowerCase(),
          ),
        }));
        await get().loadListNow({ silent: true });
        const added =
          boot.agents.find((agent) => agent.path.toLowerCase() === path.toLowerCase()) ??
          boot.agents[boot.agents.length - 1];
        get().addToast(
          "success",
          added ? `已添加挂载目标：${added.label}` : "已添加挂载目标",
          added ? added.path : path,
        );
        return true;
      } catch (error) {
        get().addToast("error", "添加挂载目标失败", errorMessage(error));
        return false;
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    startProbeScan: async () => {
      set({ probesLoading: true, probesError: null });
      try {
        const task = await api.startProbeScan();
        await get().handleTaskUpdate(task);
      } catch (error) {
        set({ probesLoading: false, probesError: errorMessage(error) });
      }
    },

    addCategory: async (name) => {
      try {
        const categories = await api.addCategory(name);
        set({ categories });
        get().addToast("success", `已新增分类：${name.trim()}`);
        return true;
      } catch (error) {
        get().addToast("error", "新增分类失败", errorMessage(error));
        return false;
      }
    },

    renameCategory: async (from, to) => {
      try {
        const categories = await api.renameCategory(from, to);
        set((state) => ({
          categories,
          category: state.category === from ? to.trim() : state.category,
        }));
        await get().loadListNow({ silent: true });
        if (get().selectedSlug) await get().refreshDetail();
        get().addToast("success", `已重命名分类：${from} → ${to.trim()}`);
        return true;
      } catch (error) {
        get().addToast("error", "重命名分类失败", errorMessage(error));
        return false;
      }
    },

    deleteCategory: async (name) => {
      try {
        const categories = await api.deleteCategory(name);
        set((state) => ({
          categories,
          category: state.category === name ? null : state.category,
        }));
        await get().loadListNow({ silent: true });
        if (get().selectedSlug) await get().refreshDetail();
        get().addToast("success", `已删除分类：${name}`);
        return true;
      } catch (error) {
        get().addToast("error", "删除分类失败", errorMessage(error));
        return false;
      }
    },

    importMetadata: async (json) => {
      const key = pendingKey("metadataImport");
      if (get().pending[key]) return null;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const result = await api.importSkillMetadata(json);
        const failCount = result.failed.length;
        if (result.succeeded.length > 0) {
          await reloadAfterMutation();
        }
        get().addToast(
          failCount ? "info" : "success",
          failCount ? "元数据导入部分完成" : "元数据导入完成",
          `更新 ${result.succeeded.length} 个技能${failCount ? ` · 失败 ${failCount} 个` : ""}`,
        );
        return result;
      } catch (error) {
        get().addToast("error", "元数据导入失败", errorMessage(error));
        return null;
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    openSettings: async () => {
      set({ settingsOpen: true });
      try {
        const info = await api.getAppUpdateLatest();
        if (info) set({ appUpdate: info });
      } catch {
        // Cached update info is optional.
      }
    },
    closeSettings: () => set({ settingsOpen: false }),
    openImport: () => set({ importOpen: true }),
    closeImport: () => set({ importOpen: false }),
    openMetadataImport: () => set({ metadataOpen: true }),
    closeMetadataImport: () => set({ metadataOpen: false }),
    openEditProfile: () => set({ editProfileOpen: true }),
    closeEditProfile: () => set({ editProfileOpen: false }),

    loadProbes: async () => {
      await get().startProbeScan();
    },

    openProbe: async () => {
      set({ probes: null, probeOpen: true, probesError: null });
      await get().startProbeScan();
    },
    closeProbe: () => set({ probeOpen: false }),
    closeDuplicateDialog: () => set({ duplicateDialog: null }),

    scanSkillUpdates: async () => {
      const key = pendingKey("skillScan");
      if (get().pending[key]) return;
      set((s) => ({
        pending: { ...s.pending, [key]: true },
        skillScan: {
          ...s.skillScan,
          running: true,
          done: 0,
          total: 0,
          current: "",
          available: 0,
          failed: 0,
        },
      }));
      try {
        const started = await api.scanSkillUpdates();
        const mockComplete = (
          started as typeof started & { mockComplete?: SkillUpdateCompleteEvent }
        ).mockComplete;
        if (mockComplete) {
          await get().handleSkillUpdateComplete(mockComplete);
        } else {
          get().addToast("info", "已开始扫描技能更新", "后台按官方来源仓库探测提交，网络失败不会中断其它技能。");
          set((s) => ({ pending: omitKey(s.pending, key) }));
        }
      } catch (error) {
        set((s) => ({
          pending: omitKey(s.pending, key),
          skillScan: { ...s.skillScan, running: false },
        }));
        get().addToast("error", "无法开始技能更新扫描", errorMessage(error));
      }
    },

    handleSkillUpdateProgress: (event) => {
      set((s) => ({
        skillScan: {
          ...s.skillScan,
          running: true,
          done: event.done,
          total: event.total,
          current: event.current,
          available: event.available,
          failed: event.failed,
        },
      }));
    },

    handleSkillUpdateComplete: async (event) => {
      const key = pendingKey("skillScan");
      set((s) => ({
        pending: omitKey(s.pending, key),
        skillScan: {
          running: false,
          done: event.checked,
          total: event.checked,
          current: "",
          available: event.available,
          failed: event.failed,
          last: event,
        },
      }));
      get().addToast(
        event.failed > 0 ? "info" : "success",
        "技能更新扫描完成",
        `检查 ${event.checked} 个 · 可更新 ${event.available} 个${event.failed ? ` · 网络失败 ${event.failed} 个` : ""}`,
      );
      await reloadAfterMutation();
    },

    checkSkillUpdate: async (slug) => {
      const key = pendingKey("checkUpdate", slug);
      if (get().pending[key]) return;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const info = await api.checkSkillUpdate(slug);
        const state = get();
        if (state.detail && state.detail.pack.slug === slug) {
          set({ detail: { ...state.detail, update: info } });
        }
        await get().loadListNow({ silent: true });
        if (info.status === "update_available") {
          get().addToast("info", `发现技能更新：${info.slug}`, info.message);
        } else if (info.status === "up_to_date" || info.status === "baseline") {
          get().addToast("success", "检查完成", info.message);
        } else if (info.status === "not_configured") {
          get().addToast("info", "未配置更新源", info.message);
        } else {
          get().addToast("error", "检查技能更新失败", info.message);
        }
      } catch (error) {
        get().addToast("error", "检查技能更新失败", errorMessage(error));
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    updateSkill: async (slug) => {
      const key = pendingKey("updateSkill", slug);
      if (get().pending[key]) return;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const task = await api.updateSkill(slug);
        const immediate = TERMINAL_TASK_STATUSES.has(task.status);
        await get().handleTaskUpdate(task);
        if (!immediate) {
          get().addToast(
            "info",
            `已将更新 ${slug} 加入后台任务`,
            "可在顶栏「后台任务」查看下载进度、取消或重试。",
          );
        }
      } catch (error) {
        get().addToast("error", "更新技能失败", errorMessage(error));
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    startAllSkillUpdates: async () => {
      const key = pendingKey("skillUpdatesAll");
      if (get().pending[key]) return false;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const tasks = await api.startSkillUpdates();
        if (tasks.length === 0) {
          get().addToast("info", "没有可更新的技能", "请先扫描技能更新。");
          return false;
        }
        const immediate = tasks.filter((task) => TERMINAL_TASK_STATUSES.has(task.status));
        set((state) => ({
          tasks: tasks.reduce(mergeTask, state.tasks),
          tasksOpen: true,
        }));
        get().addToast(
          "info",
          `已加入 ${tasks.length} 个技能更新任务`,
          "后台会逐个更新，每个技能更新前都会自动备份旧版本；进度、取消和重试在「后台任务」里。",
        );
        for (const task of immediate) await get().handleTaskUpdate(task);
        return true;
      } catch (error) {
        get().addToast("error", "批量更新技能失败", errorMessage(error));
        return false;
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    loadSkillBackups: async (slug) => {
      try {
        const backups = await api.listSkillBackups(slug);
        if (get().selectedSlug === slug) set({ skillBackups: backups });
      } catch {
        if (get().selectedSlug === slug) set({ skillBackups: [] });
      }
    },

    rollbackSkill: async (slug, backup) => {
      const key = pendingKey("rollbackSkill", slug);
      if (get().pending[key]) return;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const task = await api.startSkillRollback(slug, backup ?? null);
        const immediate = TERMINAL_TASK_STATUSES.has(task.status);
        await get().handleTaskUpdate(task);
        if (!immediate) {
          get().addToast(
            "info",
            `已开始回滚 ${slug}`,
            "回滚在本机执行，完成后会刷新技能内容、版本与历史备份。",
          );
        }
      } catch (error) {
        get().addToast("error", "回滚技能失败", errorMessage(error));
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    checkAppUpdate: async () => {
      const key = pendingKey("appUpdate");
      if (get().pending[key]) return;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const info = await api.checkAppUpdate();
        set({ appUpdate: info });
        set((s) =>
          s.prefs
            ? { prefs: { ...s.prefs, lastUpdateCheckAt: info.checkedAt } }
            : {},
        );
        if (info.status === "update_available") {
          get().addToast("info", "发现新版本", info.message);
        } else if (info.status === "up_to_date") {
          get().addToast("success", "已是最新版本", info.message);
        } else if (info.status === "not_configured" || info.status === "no_release") {
          get().addToast("info", info.status === "no_release" ? "尚未发布 Release" : "未配置更新源", info.message);
        } else {
          get().addToast("error", "检查更新失败", info.message);
        }
      } catch (error) {
        get().addToast("error", "检查更新失败", errorMessage(error));
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    maybeAutoUpdate: async () => {
      try {
        const result = await api.maybeAutoUpdate();
        if (result.skipped || !result.info) return;
        const info = result.info;
        set({ appUpdate: info });
        set((s) =>
          s.prefs ? { prefs: { ...s.prefs, lastUpdateCheckAt: info.checkedAt } } : {},
        );
        if (info.status === "update_available") {
          get().addToast("info", "发现新版本", info.message);
        }
      } catch {
        // Automatic checks are silent: offline or rate-limited network never interrupts the UI.
      }
    },

    downloadAppUpdate: async (assetName) => {
      const key = pendingKey("appDownload");
      if (get().pending[key]) return;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const task = await api.startAppUpdateDownload(assetName);
        const immediate = TERMINAL_TASK_STATUSES.has(task.status);
        await get().handleTaskUpdate(task);
        if (!immediate) {
          get().addToast(
            "info",
            "已加入后台下载任务",
            "可在顶栏「后台任务」查看进度；下载完成后会提示退出并安装。",
          );
        }
      } catch (error) {
        get().addToast("error", "下载更新失败", errorMessage(error));
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    installAppUpdate: async () => {
      const key = pendingKey("appInstall");
      if (get().pending[key]) return;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        await api.installAppUpdate();
        get().addToast("info", "正在退出并安装更新", "安装程序会在本应用退出后运行，并保留 data/ 目录。");
      } catch (error) {
        get().addToast("error", "安装更新失败", errorMessage(error));
      } finally {
        set((s) => ({ pending: omitKey(s.pending, key) }));
      }
    },

    setWorkspace: async (path) => {
      const key = pendingKey("workspace");
      if (get().pending[key]) return false;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const boot = await api.setWorkspace(path);
        set({
          selectedSlug: null,
          detail: null,
          detailError: null,
          doc: null,
          selectedSkillId: null,
          selection: [],
          query: "",
          filter: "all",
          category: null,
        });
        applyBootstrap(boot);
        set((s) => ({ pending: omitKey(s.pending, key) }));
        await get().loadListNow();
        const first =
          get().packs.find((pack) => pack.kind !== "companion" && pack.skillCount > 0) ??
          get().packs[0];
        if (first) await get().selectPack(first.slug);
        get().addToast("success", "技能库已切换");
        return true;
      } catch (error) {
        set((s) => ({ pending: omitKey(s.pending, key) }));
        get().addToast("error", "切换技能库失败", errorMessage(error));
        return false;
      }
    },

    openExternal: (url) => {
      api.openExternal(url).catch((error) => {
        get().addToast("error", "无法打开链接", errorMessage(error));
      });
    },

    copyText: async (text, successTitle = "已复制到剪贴板") => {
      try {
        if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
          await navigator.clipboard.writeText(text);
        } else {
          fallbackCopy(text);
        }
        get().addToast("success", successTitle, "内容仅复制到剪贴板，未自动发送给任何外部服务。");
        return true;
      } catch (error) {
        get().addToast("error", "复制失败", errorMessage(error));
        return false;
      }
    },

    toggleSelection: (slug) => {
      set((state) => ({
        selection: state.selection.includes(slug)
          ? state.selection.filter((s) => s !== slug)
          : [...state.selection, slug],
      }));
    },

    clearSelection: () => set({ selection: [] }),

    requestConfirm: (request) => set({ confirm: request, confirmPending: false }),

    closeConfirm: () => {
      if (get().confirmPending) return;
      set({ confirm: null });
    },

    acceptConfirm: async () => {
      const confirm = get().confirm;
      if (!confirm || get().confirmPending) return;
      set({ confirmPending: true });
      try {
        await confirm.onConfirm();
      } finally {
        set({ confirm: null, confirmPending: false });
      }
    },

    addToast: (kind, title, message) => {
      const id = ++toastSeq;
      set((state) => ({ toasts: [...state.toasts.slice(-3), { id, kind, title, message }] }));
      const timeout = kind === "error" ? 6500 : 3600;
      setTimeout(() => get().dismissToast(id), timeout);
    },

    dismissToast: (id) =>
      set((state) => ({ toasts: state.toasts.filter((t) => t.id !== id) })),

    handleScanStarted: (event) => {
      set((state) => ({
        scan: {
          ...state.scan,
          state: "scanning",
          mode: event.mode,
          done: 0,
          total: event.totalPacks,
          current: null,
          updatedPacks: 0,
          message: null,
          durationMs: null,
        },
      }));
    },

    handleScanProgress: (event) => {
      set((state) => ({
        scan: {
          ...state.scan,
          state: "scanning",
          mode: event.mode,
          done: event.done,
          total: event.total,
          current: event.current,
          updatedPacks: event.updatedPacks,
        },
      }));
    },

    handleScanComplete: async (event) => {
      const state = get();
      set({
        scan: {
          ...state.scan,
          state: "done",
          mode: event.mode,
          done: event.totalPacks,
          total: event.totalPacks,
          current: null,
          updatedPacks: event.updatedPacks,
          durationMs: event.durationMs,
          message: null,
        },
      });
      get().addToast(
        "success",
        event.mode === "full" ? "全量扫描完成" : "增量扫描完成",
        `更新 ${event.updatedPacks} 个技能 · 共 ${event.totalSkills} 个子技能 · ${event.durationMs} ms`,
      );
      await reloadAfterMutation();
    },

    handleScanError: (event) => {
      set((state) => ({
        scan: { ...state.scan, state: "error", current: null, message: event.message },
      }));
      get().addToast("error", "扫描失败", event.message);
    },
  };

  return store;
});

export type { ToggleResult };
