import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Braces,
  FolderOpen,
  ListTodo,
  Minus,
  PackagePlus,
  RefreshCw,
  Settings,
  Square,
  X,
} from "lucide-react";

import { isTauriRuntime } from "@/lib/api";
import { cn, formatNumber } from "@/lib/utils";
import { pendingKey, useAppStore } from "@/store/useAppStore";

import { BrandMark } from "./BrandMark";
import { Button, Spinner, Tip, TooltipProvider } from "./ui/primitives";

const SOURCE_LABEL: Record<string, string> = {
  env: "环境变量 SKILLMANAGER_HOME",
  saved: "上次选择的技能库",
  portable: "便携模式（应用同目录）",
  home: "默认目录 ~/SkillManager",
  user: "手动选择",
  mock: "浏览器预览 Mock 数据",
};

export function TitleBar() {
  const workspace = useAppStore((s) => s.workspace);
  const dataDir = useAppStore((s) => s.dataDir);
  const version = useAppStore((s) => s.version);
  const scan = useAppStore((s) => s.scan);
  const stats = useAppStore((s) => s.stats);
  const pending = useAppStore((s) => s.pending);
  const appUpdate = useAppStore((s) => s.appUpdate);
  const rescan = useAppStore((s) => s.rescan);
  const openImport = useAppStore((s) => s.openImport);
  const openMetadataImport = useAppStore((s) => s.openMetadataImport);
  const openJobs = useAppStore((s) => s.openJobs);
  const installJobs = useAppStore((s) => s.installJobs);
  const openSettings = useAppStore((s) => s.openSettings);

  const activeJobCount = installJobs.filter((job) => job.status === "queued" || job.status === "running").length;

  const scanning = scan.state === "scanning";
  const rescanPending = Boolean(pending[pendingKey("rescan")]);
  const root = workspace?.root ?? "";
  const rootName = root.split(/[\\/]/).filter(Boolean).pop() ?? "未连接";
  const hasUpdate = appUpdate?.status === "update_available";

  const handleMinimize = () => {
    if (isTauriRuntime()) void getCurrentWindow().minimize();
  };
  const handleMaximize = () => {
    if (isTauriRuntime()) void getCurrentWindow().toggleMaximize();
  };
  const handleClose = () => {
    if (isTauriRuntime()) void getCurrentWindow().close();
  };

  return (
    <TooltipProvider delayDuration={350}>
      <header
        data-tauri-drag-region
        className="app-drag relative z-30 flex h-11 shrink-0 items-center gap-2 border-b border-border/80 bg-[var(--titlebar)] px-2.5 backdrop-blur-xl"
      >
        <div data-tauri-drag-region className="flex min-w-0 items-center gap-2 pl-1">
          <BrandMark />
          <div data-tauri-drag-region className="flex items-baseline gap-1.5">
            <span data-tauri-drag-region className="text-[13.5px] font-semibold tracking-tight">
              SkillManager
            </span>
            <span
              data-tauri-drag-region
              className="rounded border border-primary/25 bg-accent px-1 py-px font-mono text-[10px] font-medium text-accent-foreground"
            >
              v{version}
            </span>
          </div>
        </div>

        <div data-tauri-drag-region className="mx-1 h-4 w-px bg-border" />

        <Tip
          label={
            workspace?.configured ? (
              <span className="block whitespace-pre-line">
                {`技能库：${workspace.root}\n来源：${SOURCE_LABEL[workspace.source ?? ""] ?? workspace.source ?? "未知"}\n数据目录：${dataDir || "—"}`}
              </span>
            ) : (
              workspace?.error ?? "尚未选择包含 vault/_packs 的目录"
            )
          }
          side="bottom"
        >
          <div
            data-tauri-drag-region
            className="flex min-w-0 max-w-[380px] items-center gap-1.5 rounded-md px-1.5 py-1 text-xs text-muted-foreground"
          >
            <FolderOpen className="size-3.5 shrink-0 text-primary/80" aria-hidden="true" />
            <span data-tauri-drag-region className="truncate font-medium text-foreground/85">
              {rootName}
            </span>
            {workspace?.configured && (
              <span
                data-tauri-drag-region
                className="hidden shrink-0 font-tabular text-[11px] text-muted-foreground xl:inline"
              >
                {formatNumber(stats.skills)} 技能 · {formatNumber(stats.subSkills)} 子技能
              </span>
            )}
          </div>
        </Tip>

        <div data-tauri-drag-region className="flex-1" />

        <div className="app-no-drag flex items-center gap-1.5">
          {workspace?.configured && (
            <Tip
              label={
                scan.state === "error"
                  ? `上次扫描失败：${scan.message ?? "未知错误"}`
                  : scanning
                    ? `正在${scan.mode === "full" ? "全量" : "增量"}扫描 ${scan.done}/${scan.total}${scan.current ? ` · ${scan.current}` : ""}`
                    : scan.lastScanAt
                      ? `最近扫描：${scan.lastScanAt}${scan.updatedPacks != null ? ` · 更新 ${scan.updatedPacks} 个技能` : ""}${scan.durationMs != null ? ` · ${scan.durationMs} ms` : ""}`
                      : "尚未扫描"
              }
              side="bottom"
            >
              <div
                className={cn(
                  "flex h-7 items-center gap-1.5 rounded-lg border px-2 text-[11.5px] font-medium",
                  scan.state === "error"
                    ? "border-destructive/30 bg-risk-high-bg text-risk-high"
                    : scanning
                      ? "border-primary/30 bg-accent text-accent-foreground"
                      : "border-border/80 bg-card text-muted-foreground",
                )}
              >
                {scanning ? (
                  <Spinner className="size-3" />
                ) : (
                  <span
                    className={cn(
                      "size-1.5 rounded-full",
                      scan.state === "error" ? "bg-destructive" : "bg-success",
                    )}
                    aria-hidden="true"
                  />
                )}
                <span className="font-tabular whitespace-nowrap">
                  {scanning
                    ? `扫描中 ${scan.done}/${scan.total || "…"}`
                    : scan.state === "error"
                      ? "扫描失败"
                      : scan.lastScanAt
                        ? `已同步 ${scan.lastScanAt.slice(11, 16) || scan.lastScanAt}`
                        : "待扫描"}
                </span>
              </div>
            </Tip>
          )}

          {workspace?.configured && (
            <>
              <Tip label="后台全量重扫 vault/_packs；不阻塞界面" side="bottom">
                <Button
                  variant="ghost"
                  size="iconSm"
                  aria-label="重新扫描技能库"
                  onClick={() => void rescan()}
                  disabled={scanning || rescanPending}
                >
                  <RefreshCw
                    className={cn("size-3.5", (scanning || rescanPending) && "animate-spin")}
                    aria-hidden="true"
                  />
                </Button>
              </Tip>
              <Button
                variant="outline"
                size="sm"
                className="h-7 gap-1.5 px-2.5 text-xs"
                onClick={openImport}
              >
                <PackagePlus className="size-3.5" aria-hidden="true" />
                安装技能
              </Button>
              <Tip label="批量导入 AI 生成的元数据 JSON 或复制提示词模板" side="bottom">
                <Button
                  variant="outline"
                  size="sm"
                  className="h-7 gap-1.5 px-2.5 text-xs"
                  onClick={openMetadataImport}
                  aria-label="批量元数据"
                >
                  <Braces className="size-3.5" aria-hidden="true" />
                  批量元数据
                </Button>
              </Tip>
              <Tip label="查看后台安装任务：进度、结果与取消" side="bottom">
                <Button
                  variant="outline"
                  size="sm"
                  className="h-7 gap-1.5 px-2.5 text-xs"
                  onClick={openJobs}
                  aria-label="安装任务"
                >
                  <ListTodo className="size-3.5" aria-hidden="true" />
                  安装任务
                  {activeJobCount > 0 && (
                    <span
                      data-testid="install-job-active-count"
                      className="ml-0.5 grid h-4 min-w-4 place-items-center rounded-full bg-primary px-1 font-tabular text-[10px] font-semibold text-primary-foreground"
                    >
                      {activeJobCount}
                    </span>
                  )}
                </Button>
              </Tip>
            </>
          )}

          <Tip
            label={hasUpdate ? `发现新版本 v${appUpdate?.latestVersion}，点击查看设置` : "设置"}
            side="bottom"
          >
            <Button
              variant="ghost"
              size="iconSm"
              aria-label="打开设置"
              className="relative"
              onClick={() => void openSettings()}
            >
              <Settings className="size-4" aria-hidden="true" />
              {hasUpdate && (
                <span
                  className="absolute right-0.5 top-0.5 size-2 rounded-full bg-primary ring-2 ring-[var(--titlebar)]"
                  aria-label="有可用更新"
                />
              )}
            </Button>
          </Tip>

          <div className="mx-1 h-4 w-px bg-border" />

          <div className="flex items-center">
            <button
              type="button"
              aria-label="最小化"
              onClick={handleMinimize}
              className="grid h-8 w-10 place-items-center rounded-md text-muted-foreground outline-none transition hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
            >
              <Minus className="size-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              aria-label="最大化或还原"
              onClick={handleMaximize}
              className="grid h-8 w-10 place-items-center rounded-md text-muted-foreground outline-none transition hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
            >
              <Square className="size-3" aria-hidden="true" />
            </button>
            <button
              type="button"
              aria-label="关闭"
              onClick={handleClose}
              className="grid h-8 w-10 place-items-center rounded-md text-muted-foreground outline-none transition hover:bg-destructive hover:text-destructive-foreground focus-visible:ring-2 focus-visible:ring-ring"
            >
              <X className="size-4" aria-hidden="true" />
            </button>
          </div>
        </div>
      </header>
    </TooltipProvider>
  );
}
