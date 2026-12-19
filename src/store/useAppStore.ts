import { create } from "zustand";

import { api } from "@/lib/api";
import type {
  AgentInfo,
  Bootstrap,
  CategoryCount,
  ConfirmRequest,
  DetailTab,
  FilterCounts,
  FilterMode,
  PackDetail,
  PackListItem,
  ScanCompleteEvent,
  ScanErrorEvent,
  ScanProgressEvent,
  ScanStartedEvent,
  ScanStatus,
  SkillDocument,
  SkillListItem,
  Stats,
  ThemePref,
  ToastItem,
  ToggleResult,
  ViewMode,
  WorkspaceState,
} from "@/lib/types";
import { errorMessage } from "@/lib/utils";

const bootStart = typeof performance !== "undefined" ? performance.now() : 0;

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

export function pendingKey(kind: "toggle" | "batch" | "rescan" | "summary" | "workspace" | "clear", a = "", b = "") {
  return [kind, a, b].filter(Boolean).join(":");
}

function initialTheme(): ThemePref {
  const raw = readPref("sm.theme");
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

interface AppStore {
  booted: boolean;
  bootError: string | null;
  version: string;
  workspace: WorkspaceState | null;
  agents: AgentInfo[];
  stats: Stats;
  scan: ScanStatus;
  agentId: string;
  view: ViewMode;
  query: string;
  filter: FilterMode;
  category: string | null;
  categories: CategoryCount[];
  packs: PackListItem[];
  packTotal: number;
  counts: FilterCounts;
  skills: SkillListItem[];
  skillTotal: number;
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

  init: () => Promise<void>;
  retryInit: () => Promise<void>;
  setAgent: (agentId: string) => Promise<void>;
  setView: (view: ViewMode) => Promise<void>;
  setQuery: (query: string) => void;
  setFilter: (filter: FilterMode) => Promise<void>;
  setCategory: (category: string | null) => Promise<void>;
  loadListNow: (options?: { silent?: boolean }) => Promise<void>;
  selectPack: (slug: string, options?: { skillId?: string; tab?: DetailTab }) => Promise<void>;
  setActiveTab: (tab: DetailTab) => Promise<void>;
  selectSkill: (skillId: string) => Promise<void>;
  refreshDetail: () => Promise<void>;
  togglePack: (slug: string, enabled: boolean, agentIdOverride?: string) => Promise<void>;
  batchSet: (enabled: boolean) => Promise<void>;
  clearAgent: () => Promise<void>;
  rescan: () => Promise<void>;
  updateSummary: (summary: string) => Promise<boolean>;
  setWorkspace: (path: string) => Promise<boolean>;
  openExternal: (url: string) => void;
  toggleSelection: (slug: string) => void;
  clearSelection: () => void;
  requestConfirm: (request: ConfirmRequest) => void;
  closeConfirm: () => void;
  acceptConfirm: () => Promise<void>;
  addToast: (kind: ToastItem["kind"], title: string, message?: string) => void;
  dismissToast: (id: number) => void;
  setTheme: (theme: ThemePref) => void;
  handleScanStarted: (event: ScanStartedEvent) => void;
  handleScanProgress: (event: ScanProgressEvent) => void;
  handleScanComplete: (event: ScanCompleteEvent) => Promise<void>;
  handleScanError: (event: ScanErrorEvent) => void;
  refreshBootstrap: () => Promise<void>;
}

let initPromise: Promise<void> | null = null;
let listSeq = 0;
let detailSeq = 0;
let docSeq = 0;
let toastSeq = 0;
let queryTimer: ReturnType<typeof setTimeout> | null = null;

const EMPTY_STATS: Stats = { packs: 0, skills: 0, mountedCurrent: 0, riskPacks: 0 };

export const useAppStore = create<AppStore>((set, get) => {
  const syncMountedCurrent = (agents: AgentInfo[], agentId: string): number =>
    agents.find((a) => a.id === agentId)?.count ?? 0;

  const applyBootstrap = (boot: Bootstrap, agentId: string, view: ViewMode) => {
    set({
      version: boot.version,
      workspace: boot.workspace,
      agents: boot.agents,
      stats: {
        ...boot.stats,
        mountedCurrent: syncMountedCurrent(boot.agents, agentId),
      },
      scan: boot.scan,
      categories: boot.categories,
      agentId,
      view,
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

  const store: AppStore = {
    booted: false,
    bootError: null,
    version: "1.0.0",
    workspace: null,
    agents: [],
    stats: EMPTY_STATS,
    scan: { state: "idle", mode: null, done: 0, total: 0, current: null, updatedPacks: null, lastScanAt: null, message: null, durationMs: null },
    agentId: "",
    view: "packs",
    query: "",
    filter: "all",
    category: null,
    categories: [],
    packs: [],
    packTotal: 0,
    counts: { all: 0, enabled: 0, risk: 0 },
    skills: [],
    skillTotal: 0,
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
    theme: initialTheme(),
    detailRefreshTick: 0,

    init: async () => {
      if (initPromise) return initPromise;
      initPromise = (async () => {
        const t0 = typeof performance !== "undefined" ? performance.now() : 0;
        try {
          const boot = await api.bootstrap();
          const storedAgent = readPref("sm.agent");
          const storedView = readPref("sm.view");
          const view: ViewMode = storedView === "skills" ? "skills" : "packs";
          const agentId =
            (storedAgent && boot.agents.some((a) => a.id === storedAgent) ? storedAgent : null) ??
            boot.agents.find((a) => a.exists && a.count > 0)?.id ??
            boot.agents.find((a) => a.exists)?.id ??
            boot.agents[0]?.id ??
            "";
          applyBootstrap(boot, agentId, view);
          set({ booted: true, bootError: null });
          if (boot.workspace.configured) {
            await get().loadListNow();
            const first =
              get().packs.find((pack) => pack.kind !== "companion" && pack.skillCount > 0) ??
              get().packs[0];
            if (first) await get().selectPack(first.slug);
          }
          const bootstrapMs = (typeof performance !== "undefined" ? performance.now() : 0) - t0;
          await nextFrames(2);
          const firstFrameMs = (typeof performance !== "undefined" ? performance.now() : 0) - bootStart;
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
        const { agentId, view } = get();
        applyBootstrap(boot, agentId, view);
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
      const { view, query, filter, category, agentId } = get();
      if (!options?.silent) set({ listLoading: true, listError: null });
      try {
        if (view === "packs") {
          const res = await api.listPacks({ query, filter, category, agentId });
          if (seq !== listSeq) return;
          set({
            packs: res.items,
            packTotal: res.total,
            counts: res.counts,
            categories: res.categories,
            listLoading: false,
            listError: null,
          });
        } else {
          const res = await api.listSkills({ query, filter, category, agentId });
          if (seq !== listSeq) return;
          set({
            skills: res.items,
            skillTotal: res.total,
            listLoading: false,
            listError: null,
          });
        }
      } catch (error) {
        if (seq !== listSeq) return;
        set({ listLoading: false, listError: errorMessage(error) });
      }
    },

    setAgent: async (agentId) => {
      if (agentId === get().agentId) return;
      writePref("sm.agent", agentId);
      set((state) => ({
        agentId,
        selection: [],
        stats: { ...state.stats, mountedCurrent: syncMountedCurrent(state.agents, agentId) },
        detail: state.detail
          ? {
              ...state.detail,
              agents: state.detail.agents.map((a) => ({ ...a })),
            }
          : null,
      }));
      await get().loadListNow();
      await get().refreshDetail();
    },

    setView: async (view) => {
      if (view === get().view) return;
      writePref("sm.view", view);
      set({ view, selection: [] });
      await get().loadListNow();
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
        selectedSkillId: options?.skillId ?? (state.selectedSlug === slug ? state.selectedSkillId : null),
        activeTab: options?.tab ?? state.activeTab,
      }));
      try {
        const detail = await api.getPackDetail({ slug, agentId: get().agentId });
        if (seq !== detailSeq) return;
        const preferred =
          options?.skillId && detail.skills.some((s) => s.id === options.skillId)
            ? options.skillId
            : detail.skills[0]?.id ?? null;
        set({
          detail,
          detailLoading: false,
          detailError: null,
          selectedSkillId: preferred,
          detailRefreshTick: get().detailRefreshTick + 1,
        });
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

    togglePack: async (slug, enabled, agentIdOverride) => {
      const state = get();
      const agentId = agentIdOverride ?? state.agentId;
      const key = pendingKey("toggle", slug, agentId);
      if (state.pending[key]) return;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const result: ToggleResult = await api.setPackEnabled({ packSlug: slug, agentId, enabled });
        const current = get();
        const added = new Set(result.addedPacks);
        const affected = enabled ? added : new Set([slug]);
        let agents = current.agents;
        const packs = current.packs.map((pack) => {
          if (!affected.has(pack.slug)) return pack;
          const had = pack.mountedAgents.includes(agentId);
          if (enabled) {
            if (!had) {
              agents = agents.map((a) => (a.id === agentId ? { ...a, count: a.count + 1 } : a));
            }
            return {
              ...pack,
              enabled: agentId === current.agentId ? true : pack.enabled,
              mountedAgents: had ? pack.mountedAgents : [...pack.mountedAgents, agentId],
            };
          }
          if (had) {
            agents = agents.map((a) =>
              a.id === agentId ? { ...a, count: Math.max(0, a.count - 1) } : a,
            );
          }
          return {
            ...pack,
            enabled: agentId === current.agentId ? false : pack.enabled,
            mountedAgents: pack.mountedAgents.filter((id) => id !== agentId),
          };
        });
        const skills =
          agentId === current.agentId
            ? current.skills.map((skill) =>
                affected.has(skill.packSlug) ? { ...skill, enabled } : skill,
              )
            : current.skills;
        let detail = current.detail;
        if (detail) {
          const isSelectedPack = detail.pack.slug === slug;
          detail = {
            ...detail,
            agents: isSelectedPack
              ? detail.agents.map((a) => (a.id === agentId ? { ...a, enabled } : a))
              : detail.agents,
            dependencies: detail.dependencies.map((dep) =>
              added.has(dep.slug)
                ? { ...dep, enabled: true }
                : !enabled && dep.slug === slug
                  ? { ...dep, enabled: false }
                  : dep,
            ),
          };
        }
        set({
          pending: omitKey(current.pending, key),
          packs,
          skills,
          agents,
          detail,
          stats: { ...current.stats, mountedCurrent: syncMountedCurrent(agents, current.agentId) },
        });
        const agentLabel = current.agents.find((a) => a.id === agentId)?.label ?? agentId;
        const packName =
          current.packs.find((p) => p.slug === slug)?.name ??
          (current.detail?.pack.slug === slug ? current.detail.pack.name : slug);
        if (enabled) {
          const depNames = result.addedPacks
            .filter((dep) => dep !== slug)
            .map((dep) => current.packs.find((p) => p.slug === dep)?.name ?? dep);
          get().addToast(
            "success",
            `已挂载 ${packName}`,
            depNames.length ? `同时启用依赖：${depNames.join("、")}` : `目标智能体：${agentLabel}`,
          );
        } else {
          get().addToast("info", `已从 ${agentLabel} 撤下 ${packName}`);
        }
        if (current.filter === "enabled" || current.view === "skills") {
          void get().loadListNow({ silent: true });
        }
        if (agentId !== current.agentId) {
          void get().refreshDetail();
        }
      } catch (error) {
        set((s) => ({ pending: omitKey(s.pending, key) }));
        get().addToast("error", enabled ? "挂载失败" : "撤下失败", errorMessage(error));
      }
    },

    batchSet: async (enabled) => {
      const state = get();
      const packs = [...state.selection];
      if (!packs.length) return;
      const key = pendingKey("batch");
      if (state.pending[key]) return;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const result = await api.batchSetEnabled({ packs, agentId: state.agentId, enabled });
        if (result.failed.length === 0) {
          get().addToast(
            "success",
            enabled ? `已挂载 ${result.succeeded.length} 个包` : `已撤下 ${result.succeeded.length} 个包`,
          );
        } else {
          get().addToast(
            result.succeeded.length ? "info" : "error",
            `${result.succeeded.length} 个成功，${result.failed.length} 个失败`,
            result.failed
              .slice(0, 3)
              .map((f) => `${f.packSlug}：${f.error.message}`)
              .join("；"),
          );
        }
        set((s) => ({ pending: omitKey(s.pending, key), selection: [] }));
        await get().refreshBootstrap();
        await get().loadListNow({ silent: true });
        await get().refreshDetail();
      } catch (error) {
        set((s) => ({ pending: omitKey(s.pending, key) }));
        get().addToast("error", "批量操作失败", errorMessage(error));
      }
    },

    clearAgent: async () => {
      const state = get();
      const key = pendingKey("clear", state.agentId);
      if (state.pending[key]) return;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const result = await api.clearAgent(state.agentId);
        if (result.failed.length) {
          get().addToast(
            "error",
            `已撤下 ${result.disabled.length} 个，${result.failed.length} 个失败`,
            result.failed.map((f) => `${f.packSlug}：${f.error.message}`).join("；"),
          );
        } else {
          get().addToast("success", `已清空当前智能体的 ${result.disabled.length} 个挂载`);
        }
        set((s) => ({ pending: omitKey(s.pending, key), selection: [] }));
        await get().refreshBootstrap();
        await get().loadListNow({ silent: true });
        await get().refreshDetail();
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
            p.slug === saved.slug ? { ...p, summary: saved.summary } : p,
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

    setWorkspace: async (path) => {
      const key = pendingKey("workspace");
      if (get().pending[key]) return false;
      set((s) => ({ pending: { ...s.pending, [key]: true } }));
      try {
        const boot = await api.setWorkspace(path);
        const storedAgent = readPref("sm.agent");
        const agentId =
          (storedAgent && boot.agents.some((a) => a.id === storedAgent) ? storedAgent : null) ??
          boot.agents.find((a) => a.exists)?.id ??
          boot.agents[0]?.id ??
          "";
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
        applyBootstrap(boot, agentId, get().view);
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

    setTheme: (theme) => {
      writePref("sm.theme", theme);
      applyTheme(theme);
      set({ theme });
    },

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
        `更新 ${event.updatedPacks} 个包 · 共 ${event.totalSkills} 个技能 · ${event.durationMs} ms`,
      );
      await get().refreshBootstrap();
      await get().loadListNow({ silent: true });
      if (get().selectedSlug) await get().refreshDetail();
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
