import { lazy, Suspense, useEffect, useState } from "react";
import { AlertTriangle, RefreshCw } from "lucide-react";

import { subscribeScanEvents, subscribeSkillUpdateEvents } from "@/lib/api";
import { useAppStore } from "@/store/useAppStore";

import { BrandMark } from "./components/BrandMark";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { DetailPane } from "./components/DetailPane";
import { DuplicateSkipDialog } from "./components/DuplicateSkipDialog";
import { EditProfileDialog } from "./components/EditProfileDialog";
import { Onboarding } from "./components/Onboarding";
import { Sidebar } from "./components/Sidebar";
import { TargetBar } from "./components/TargetBar";
import { TitleBar } from "./components/TitleBar";
import { Toaster } from "./components/Toaster";
import { Button, Skeleton } from "./components/ui/primitives";

const SettingsDialog = lazy(() => import("./components/SettingsDialog"));
const ProbePanel = lazy(() => import("./components/ProbePanel"));
const ImportSkillDialog = lazy(() => import("./components/ImportSkillDialog"));
const MetadataImportDialog = lazy(() => import("./components/MetadataImportDialog"));
const InstallJobsDialog = lazy(() => import("./components/InstallJobsDialog"));

function BootSplash() {
  return (
    <div className="bg-paper-glow flex min-h-0 flex-1 items-center justify-center">
      <div className="flex flex-col items-center" role="status" aria-label="正在启动 SkillManager">
        <BrandMark className="size-12 rounded-2xl [&_svg]:size-6" />
        <div className="mt-4 text-[15px] font-semibold tracking-tight">SkillManager</div>
        <div className="mt-1 text-xs text-muted-foreground">正在读取本地技能库快照…</div>
        <div className="mt-5 w-56 space-y-2">
          <Skeleton className="h-2.5 w-full" />
          <Skeleton className="h-2.5 w-4/5" />
          <Skeleton className="h-2.5 w-3/5" />
        </div>
      </div>
    </div>
  );
}

function BootError({ message }: { message: string }) {
  const [retrying, setRetrying] = useState(false);
  return (
    <div className="bg-paper-glow flex min-h-0 flex-1 items-center justify-center p-8">
      <div className="w-full max-w-md rounded-2xl border border-destructive/25 bg-card p-6 text-center shadow-xl">
        <div className="mx-auto grid size-11 place-items-center rounded-xl bg-risk-high-bg text-risk-high">
          <AlertTriangle className="size-5" aria-hidden="true" />
        </div>
        <h1 className="mt-3 text-[16px] font-semibold tracking-tight">启动失败</h1>
        <p className="mt-1.5 break-words text-[13px] leading-relaxed text-muted-foreground">{message}</p>
        <Button
          className="mt-4"
          loading={retrying}
          onClick={async () => {
            setRetrying(true);
            try {
              await useAppStore.getState().retryInit();
            } finally {
              setRetrying(false);
            }
          }}
        >
          <RefreshCw className="size-3.5" aria-hidden="true" />
          重试
        </Button>
        <p className="mt-3 text-[11px] leading-relaxed text-muted-foreground">
          如果问题持续，可删除安装目录 data/ 下的 skillmanager.db 后重新启动，索引会自动重建；旧数据备份保留在 data/legacy-appdata/。
        </p>
      </div>
    </div>
  );
}

export default function App() {
  const booted = useAppStore((s) => s.booted);
  const bootError = useAppStore((s) => s.bootError);
  const workspace = useAppStore((s) => s.workspace);
  const selectedSlug = useAppStore((s) => s.selectedSlug);
  const detail = useAppStore((s) => s.detail);
  const detailLoading = useAppStore((s) => s.detailLoading);
  const settingsOpen = useAppStore((s) => s.settingsOpen);
  const importOpen = useAppStore((s) => s.importOpen);
  const metadataOpen = useAppStore((s) => s.metadataOpen);
  const jobsOpen = useAppStore((s) => s.jobsOpen);
  const probeOpen = useAppStore((s) => s.probeOpen);

  useEffect(() => {
    const store = useAppStore.getState();
    store.setTheme(store.theme);
    void store.init();
  }, []);

  useEffect(() => {
    let cancelled = false;
    let dispose: (() => void) | undefined;
    subscribeScanEvents({
      onStarted: (event) => useAppStore.getState().handleScanStarted(event),
      onProgress: (event) => useAppStore.getState().handleScanProgress(event),
      onComplete: (event) => {
        void useAppStore.getState().handleScanComplete(event);
      },
      onError: (event) => useAppStore.getState().handleScanError(event),
    })
      .then((unlisten) => {
        if (cancelled) unlisten();
        else dispose = unlisten;
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      dispose?.();
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    let dispose: (() => void) | undefined;
    subscribeSkillUpdateEvents({
      onProgress: (event) => useAppStore.getState().handleSkillUpdateProgress(event),
      onComplete: (event) => {
        void useAppStore.getState().handleSkillUpdateComplete(event);
      },
    })
      .then((unlisten) => {
        if (cancelled) unlisten();
        else dispose = unlisten;
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      dispose?.();
    };
  }, []);

  useEffect(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") return;
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = () => {
      const state = useAppStore.getState();
      if (state.theme === "system") {
        state.setTheme("system");
      }
    };
    query.addEventListener?.("change", onChange);
    return () => query.removeEventListener?.("change", onChange);
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        const input = document.getElementById("global-search") as HTMLInputElement | null;
        if (input) {
          input.focus();
          input.select();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  // Automatic app update check: only after the UI is ready and idle for 5 seconds.
  useEffect(() => {
    if (!booted || bootError || !workspace?.configured) return;
    const timer = window.setTimeout(() => {
      void useAppStore.getState().maybeAutoUpdate();
    }, 5000);
    return () => window.clearTimeout(timer);
  }, [booted, bootError, workspace?.configured]);

  const interactive =
    booted &&
    (Boolean(bootError) ||
      !workspace?.configured ||
      (!detailLoading && (detail !== null || !selectedSlug)));

  useEffect(() => {
    document.documentElement.dataset.appReady = interactive ? "true" : "false";
  }, [interactive]);

  return (
    <div className="flex h-full flex-col overflow-hidden bg-background text-foreground">
      <TitleBar />
      {!booted ? (
        <BootSplash />
      ) : bootError ? (
        <BootError message={bootError} />
      ) : !workspace?.configured ? (
        <Onboarding />
      ) : (
        <>
          <TargetBar />
          <main className="flex min-h-0 flex-1 overflow-hidden">
            <Sidebar />
            <DetailPane />
          </main>
        </>
      )}
      <ConfirmDialog />
      <DuplicateSkipDialog />
      <EditProfileDialog />
      {settingsOpen && (
        <Suspense fallback={null}>
          <SettingsDialog />
        </Suspense>
      )}
      {importOpen && (
        <Suspense fallback={null}>
          <ImportSkillDialog />
        </Suspense>
      )}
      {metadataOpen && (
        <Suspense fallback={null}>
          <MetadataImportDialog />
        </Suspense>
      )}
      {jobsOpen && (
        <Suspense fallback={null}>
          <InstallJobsDialog />
        </Suspense>
      )}
      {probeOpen && (
        <Suspense fallback={null}>
          <ProbePanel />
        </Suspense>
      )}
      <Toaster />
    </div>
  );
}
