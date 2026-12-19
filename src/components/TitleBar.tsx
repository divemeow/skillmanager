import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Check,
  ChevronDown,
  FolderOpen,
  Minus,
  Monitor,
  Moon,
  RefreshCw,
  Square,
  Sun,
  X,
} from "lucide-react";

import { isTauriRuntime } from "@/lib/api";
import type { ThemePref } from "@/lib/types";
import { cn, formatNumber } from "@/lib/utils";
import { pendingKey, useAppStore } from "@/store/useAppStore";

import { BrandMark } from "./BrandMark";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  Spinner,
  Tip,
  TooltipProvider,
} from "./ui/primitives";

const SOURCE_LABEL: Record<string, string> = {
  env: "环境变量 SKILLMANAGER_HOME",
  saved: "上次选择的技能库",
  portable: "便携模式（应用同目录）",
  home: "默认目录 ~/SkillManager",
  user: "手动选择",
  mock: "浏览器预览 Mock 数据",
};

const THEME_OPTIONS: Array<{ value: ThemePref; label: string; icon: typeof Sun }> = [
  { value: "system", label: "跟随系统", icon: Monitor },
  { value: "light", label: "浅色", icon: Sun },
  { value: "dark", label: "深色", icon: Moon },
];

export function TitleBar() {
  const workspace = useAppStore((s) => s.workspace);
  const version = useAppStore((s) => s.version);
  const scan = useAppStore((s) => s.scan);
  const stats = useAppStore((s) => s.stats);
  const pending = useAppStore((s) => s.pending);
  const theme = useAppStore((s) => s.theme);
  const setTheme = useAppStore((s) => s.setTheme);
  const rescan = useAppStore((s) => s.rescan);

  const scanning = scan.state === "scanning";
  const rescanPending = Boolean(pending[pendingKey("rescan")]);
  const root = workspace?.root ?? "";
  const rootName = root.split(/[\\/]/).filter(Boolean).pop() ?? "未连接";
  const activeTheme = THEME_OPTIONS.find((t) => t.value === theme) ?? THEME_OPTIONS[0];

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
            workspace?.configured
              ? `${workspace.root}\n来源：${SOURCE_LABEL[workspace.source ?? ""] ?? workspace.source ?? "未知"}`
              : workspace?.error ?? "尚未选择包含 vault/_packs 的目录"
          }
          side="bottom"
        >
          <div
            data-tauri-drag-region
            className="flex min-w-0 max-w-[340px] items-center gap-1.5 rounded-md px-1.5 py-1 text-xs text-muted-foreground"
          >
            <FolderOpen className="size-3.5 shrink-0 text-primary/80" aria-hidden="true" />
            <span data-tauri-drag-region className="truncate font-medium text-foreground/85">
              {rootName}
            </span>
            {workspace?.configured && (
              <span data-tauri-drag-region className="hidden shrink-0 font-tabular text-[11px] text-muted-foreground xl:inline">
                {formatNumber(stats.packs)} 包 · {formatNumber(stats.skills)} 技能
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
                      ? `最近扫描：${scan.lastScanAt}${scan.updatedPacks != null ? ` · 更新 ${scan.updatedPacks} 个包` : ""}${scan.durationMs != null ? ` · ${scan.durationMs} ms` : ""}`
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
          )}

          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button variant="ghost" size="sm" className="gap-1 px-2 text-xs" aria-label="切换主题">
                <activeTheme.icon className="size-3.5" aria-hidden="true" />
                <ChevronDown className="size-3 opacity-60" aria-hidden="true" />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuLabel>外观主题</DropdownMenuLabel>
              {THEME_OPTIONS.map((option) => (
                <DropdownMenuItem key={option.value} onSelect={() => setTheme(option.value)}>
                  <option.icon className="size-3.5 text-muted-foreground" aria-hidden="true" />
                  <span className="flex-1">{option.label}</span>
                  {theme === option.value && <Check className="size-3.5 text-primary" aria-hidden="true" />}
                </DropdownMenuItem>
              ))}
              <DropdownMenuSeparator />
              <div className="px-2.5 py-1.5 text-[11px] leading-relaxed text-muted-foreground">
                偏好仅保存在本机，不涉及任何敏感数据。
              </div>
            </DropdownMenuContent>
          </DropdownMenu>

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
