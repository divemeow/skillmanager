import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  AgentProbe,
  AppError,
  AppUpdateInfo,
  AutoUpdateResult,
  BatchInput,
  BatchResult,
  Bootstrap,
  ClearResult,
  BackgroundTask,
  CategoryCount,
  InstallBatchInput,
  InstallBatchResult,
  InstallInput,
  InstallResult,
  ListQuery,
  MetadataImportInput,
  MetadataImportResult,
  PackDetail,
  PackDetailInput,
  PackListResponse,
  Prefs,
  ProbeSkillDocument,
  ReclassifyResult,
  ScanCompleteEvent,
  ScanErrorEvent,
  ScanProgressEvent,
  ScanStarted,
  ScanStartedEvent,
  SkillBackup,
  SkillDocInput,
  SkillDocument,
  SkillListResponse,
  SkillProfileInput,
  SkillProfileResult,
  SkillSummaryResult,
  SkillUpdateCompleteEvent,
  SkillUpdateInfo,
  SkillUpdateProgressEvent,
  SourceProbeInput,
  SourceProbeResult,
  StartupMetrics,
  StartupReport,
  SummaryInput,
  TaskIdInput,
  SummaryResult,
  ToggleInput,
  UrlInput,
  WorkspaceInput,
} from "./types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && typeof window.__TAURI_INTERNALS__ !== "undefined";
}

export function isMockRuntime(): boolean {
  if (isTauriRuntime()) return false;
  return import.meta.env.DEV || import.meta.env.VITE_USE_MOCK === "1";
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime() && (import.meta.env.DEV || import.meta.env.VITE_USE_MOCK === "1")) {
    const { mockInvoke } = await import("./mock");
    return mockInvoke<T>(command, args);
  }
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw normalizeError(error);
  }
}

export function normalizeError(error: unknown): AppError {
  if (error && typeof error === "object" && "message" in error && "code" in error) {
    const candidate = error as Partial<AppError>;
    if (typeof candidate.code === "string" && typeof candidate.message === "string") {
      return {
        code: candidate.code,
        message: candidate.message,
        detail: typeof candidate.detail === "string" ? candidate.detail : undefined,
      };
    }
  }
  if (typeof error === "string") {
    return { code: "INTERNAL", message: error };
  }
  if (error instanceof Error) {
    return { code: "INTERNAL", message: error.message };
  }
  return { code: "INTERNAL", message: "操作失败，请重试" };
}

export const api = {
  bootstrap: () => call<Bootstrap>("bootstrap"),

  listPacks: (input: ListQuery) =>
    call<PackListResponse>("list_packs", { input } satisfies { input: ListQuery }),

  listSkills: (input: ListQuery) =>
    call<SkillListResponse>("list_skills", { input } satisfies { input: ListQuery }),

  getPackDetail: (input: PackDetailInput) =>
    call<PackDetail>("get_pack_detail", { input } satisfies { input: PackDetailInput }),

  getSkillDocument: (input: SkillDocInput) =>
    call<SkillDocument>("get_skill_document", { input } satisfies { input: SkillDocInput }),

  setPackEnabled: (input: ToggleInput) =>
    call<BatchResult>("set_pack_enabled", { input } satisfies { input: ToggleInput }),

  batchSetEnabled: (input: BatchInput) =>
    call<BatchResult>("batch_set_enabled", { input } satisfies { input: BatchInput }),

  clearAgent: (agentId: string) =>
    call<ClearResult>("clear_agent", {
      input: { agentId } satisfies { agentId: string },
    }),

  rescanVault: () => call<ScanStarted>("rescan_vault"),

  setWorkspace: (path: string) =>
    call<Bootstrap>("set_workspace", {
      input: { path } satisfies WorkspaceInput,
    }),

  updateSummary: (input: SummaryInput) =>
    call<SummaryResult>("update_summary", { input } satisfies { input: SummaryInput }),

  updateSkillProfile: (input: SkillProfileInput) =>
    call<SkillProfileResult>("update_skill_profile", {
      input,
    } satisfies { input: SkillProfileInput }),

  reclassifyAll: () => call<ReclassifyResult>("reclassify_all"),

  updatePrefs: (prefs: Prefs) =>
    call<Prefs>("update_prefs", { input: prefs } satisfies { input: Prefs }),

  installSkill: (input: InstallInput) =>
    call<InstallResult>("install_skill", { input } satisfies { input: InstallInput }),

  installSkills: (inputs: InstallInput[]) =>
    call<InstallBatchResult>("install_skills_batch", {
      input: { inputs } satisfies InstallBatchInput,
    }),

  startInstallJobs: (inputs: InstallInput[]) =>
    call<BackgroundTask[]>("start_install_jobs", {
      input: { inputs } satisfies InstallBatchInput,
    }),

  listTasks: () => call<BackgroundTask[]>("list_tasks"),

  cancelTask: (id: string) =>
    call<BackgroundTask>("cancel_task", {
      input: { id } satisfies TaskIdInput,
    }),

  clearFinishedTasks: () => call<BackgroundTask[]>("clear_finished_tasks"),

  retryTask: (id: string) =>
    call<BackgroundTask>("retry_task", {
      input: { id } satisfies TaskIdInput,
    }),

  startAgentScan: () => call<BackgroundTask>("start_agent_scan"),

  startProbeScan: () => call<BackgroundTask>("start_probe_scan"),

  startAppUpdateDownload: (assetName: string) =>
    call<BackgroundTask>("start_app_update_download", {
      input: { assetName } satisfies { assetName: string },
    }),

  addAgentTarget: (input: { path: string; label?: string | null; id?: string | null }) =>
    call<Bootstrap>("add_agent_target", { input }),

  addCategory: (name: string) =>
    call<CategoryCount[]>("add_category", { input: { name } }),

  renameCategory: (from: string, to: string) =>
    call<CategoryCount[]>("rename_category", { input: { from, to } }),

  deleteCategory: (name: string) =>
    call<CategoryCount[]>("delete_category", { input: { name } }),

  probeSourceMetadata: (input: SourceProbeInput) =>
    call<SourceProbeResult>("probe_source_metadata", {
      input,
    } satisfies { input: SourceProbeInput }),

  importSkillMetadata: (json: string) =>
    call<MetadataImportResult>("import_skill_metadata", {
      input: { json } satisfies MetadataImportInput,
    }),

  updateSkillSummary: (skillId: string, summary: string) =>
    call<SkillSummaryResult>("update_skill_summary", {
      input: { skillId, summary } satisfies { skillId: string; summary: string },
    }),

  importSkillSummaries: (packSlug: string, json: string) =>
    call<MetadataImportResult>("import_skill_summaries", {
      input: { packSlug, json } satisfies { packSlug: string; json: string },
    }),

  readMetadataFile: (path: string) =>
    call<string>("read_metadata_file", {
      input: { path } satisfies { path: string },
    }),

  probeAgents: () => call<AgentProbe[]>("probe_agents"),

  getProbedSkillDocument: (input: { agentId: string; path: string }) =>
    call<ProbeSkillDocument>("get_probed_skill_document", {
      input,
    } satisfies { input: { agentId: string; path: string } }),

  checkSkillUpdate: (slug: string) =>
    call<SkillUpdateInfo>("check_skill_update", {
      input: { slug } satisfies { slug: string },
    }),

  updateSkill: (slug: string) =>
    call<BackgroundTask>("start_skill_update", {
      input: { slug } satisfies { slug: string },
    }),

  startSkillUpdates: () => call<BackgroundTask[]>("start_skill_updates"),

  startSkillRollback: (slug: string, backup?: string | null) =>
    call<BackgroundTask>("start_skill_rollback", {
      input: { slug, backup: backup ?? null } satisfies { slug: string; backup: string | null },
    }),

  listSkillBackups: (slug: string) =>
    call<SkillBackup[]>("list_skill_backups", {
      input: { slug } satisfies { slug: string },
    }),

  scanSkillUpdates: () => call<ScanStarted>("scan_skill_updates"),

  getAppUpdateLatest: () => call<AppUpdateInfo | null>("get_app_update_latest"),

  checkAppUpdate: () => call<AppUpdateInfo>("check_app_update"),

  maybeAutoUpdate: () => call<AutoUpdateResult>("maybe_auto_update"),

  installAppUpdate: () => call<void>("install_app_update"),

  openExternal: (url: string) =>
    call<void>("open_external", { input: { url } satisfies UrlInput }),

  reportUiReady: (metrics: StartupMetrics) =>
    call<StartupReport>("report_ui_ready", { metrics } satisfies { metrics: StartupMetrics }),
};

export interface ScanEventHandlers {
  onStarted?: (payload: ScanStartedEvent) => void;
  onProgress?: (payload: ScanProgressEvent) => void;
  onComplete?: (payload: ScanCompleteEvent) => void;
  onError?: (payload: ScanErrorEvent) => void;
}

export async function subscribeScanEvents(handlers: ScanEventHandlers): Promise<() => void> {
  if (isMockRuntime() || !isTauriRuntime()) {
    return () => undefined;
  }
  const unlisteners: UnlistenFn[] = [];
  if (handlers.onStarted) {
    unlisteners.push(await listen<ScanStartedEvent>("scan:started", (e) => handlers.onStarted?.(e.payload)));
  }
  if (handlers.onProgress) {
    unlisteners.push(
      await listen<ScanProgressEvent>("scan:progress", (e) => handlers.onProgress?.(e.payload)),
    );
  }
  if (handlers.onComplete) {
    unlisteners.push(
      await listen<ScanCompleteEvent>("scan:complete", (e) => handlers.onComplete?.(e.payload)),
    );
  }
  if (handlers.onError) {
    unlisteners.push(await listen<ScanErrorEvent>("scan:error", (e) => handlers.onError?.(e.payload)));
  }
  return () => {
    for (const unlisten of unlisteners) unlisten();
  };
}

export interface TaskEventHandlers {
  onUpdate?: (payload: BackgroundTask) => void;
}

export async function subscribeTaskEvents(handlers: TaskEventHandlers): Promise<() => void> {
  if (!isTauriRuntime() && (import.meta.env.DEV || import.meta.env.VITE_USE_MOCK === "1")) {
    const { mockSubscribeTaskEvents } = await import("./mock");
    return mockSubscribeTaskEvents((task) => handlers.onUpdate?.(task));
  }
  if (!isTauriRuntime()) {
    return () => undefined;
  }
  const unlisten = await listen<BackgroundTask>("task:update", (e) =>
    handlers.onUpdate?.(e.payload),
  );
  return () => unlisten();
}

export interface SkillUpdateEventHandlers {
  onProgress?: (payload: SkillUpdateProgressEvent) => void;
  onComplete?: (payload: SkillUpdateCompleteEvent) => void;
}

export async function subscribeSkillUpdateEvents(
  handlers: SkillUpdateEventHandlers,
): Promise<() => void> {
  if (isMockRuntime() || !isTauriRuntime()) {
    return () => undefined;
  }
  const unlisteners: UnlistenFn[] = [];
  if (handlers.onProgress) {
    unlisteners.push(
      await listen<SkillUpdateProgressEvent>("skill-update:progress", (e) =>
        handlers.onProgress?.(e.payload),
      ),
    );
  }
  if (handlers.onComplete) {
    unlisteners.push(
      await listen<SkillUpdateCompleteEvent>("skill-update:complete", (e) =>
        handlers.onComplete?.(e.payload),
      ),
    );
  }
  return () => {
    for (const unlisten of unlisteners) unlisten();
  };
}
