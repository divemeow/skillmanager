import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  AppError,
  BatchInput,
  BatchResult,
  Bootstrap,
  ClearResult,
  ListQuery,
  PackDetail,
  PackDetailInput,
  PackListResponse,
  ScanCompleteEvent,
  ScanErrorEvent,
  ScanProgressEvent,
  ScanStartedEvent,
  ScanStarted,
  SkillDocInput,
  SkillDocument,
  SkillListResponse,
  StartupMetrics,
  StartupReport,
  SummaryInput,
  SummaryResult,
  ToggleInput,
  ToggleResult,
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
    call<ToggleResult>("set_pack_enabled", { input } satisfies { input: ToggleInput }),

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
