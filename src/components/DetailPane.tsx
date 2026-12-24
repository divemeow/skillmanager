import { lazy, Suspense } from "react";
import {
  AlertTriangle,
  Copy,
  FileText,
  LayoutDashboard,
  MousePointerClick,
  RefreshCw,
  ShieldAlert,
  Sparkles,
} from "lucide-react";

import { EMPTY_AGENT_IDS, pendingKey, useAppStore } from "@/store/useAppStore";
import type { DetailTab } from "@/lib/types";
import { cn, formatNumber, packKindLabel } from "@/lib/utils";

import { OverviewPanel } from "./OverviewPanel";
import {
  Badge,
  Button,
  RiskBadge,
  Skeleton,
  Spinner,
  Switch,
  Tabs,
  TabsList,
  TabsTrigger,
  TooltipProvider,
} from "./ui/primitives";

const SkillDocPanel = lazy(() => import("./SkillDocPanel"));
const SecurityPanel = lazy(() => import("./SecurityPanel"));

function PanelFallback({ label }: { label: string }) {
  return (
    <div className="flex h-full items-center justify-center gap-2 text-xs text-muted-foreground" role="status">
      <Spinner className="size-4" />
      正在加载{label}…
    </div>
  );
}

function DetailSkeleton() {
  return (
    <div className="flex h-full flex-col" role="status" aria-label="正在加载技能详情">
      <div className="border-b border-border/70 px-6 pb-4 pt-5">
        <Skeleton className="h-3 w-32" />
        <div className="mt-3 flex items-center gap-3">
          <Skeleton className="h-7 w-2/5" />
          <Skeleton className="h-5 w-16" />
          <div className="ml-auto">
            <Skeleton className="h-8 w-32" />
          </div>
        </div>
        <div className="mt-3 flex gap-2">
          <Skeleton className="h-5 w-20" />
          <Skeleton className="h-5 w-16" />
          <Skeleton className="h-5 w-20" />
        </div>
        <Skeleton className="mt-4 h-8 w-56 rounded-lg" />
      </div>
      <div className="mx-auto w-full max-w-[1040px] space-y-4 p-6">
        <div className="rounded-2xl border border-border/80 bg-card p-5">
          <Skeleton className="h-4 w-24" />
          <Skeleton className="mt-3 h-3 w-full" />
          <Skeleton className="mt-2 h-3 w-11/12" />
          <Skeleton className="mt-2 h-3 w-3/4" />
        </div>
        <div className="rounded-2xl border border-border/80 bg-card p-5">
          <Skeleton className="h-4 w-20" />
          <div className="mt-3 grid grid-cols-4 gap-2">
            {Array.from({ length: 8 }).map((_, index) => (
              <Skeleton key={index} className="h-14 rounded-lg" />
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}

function EmptyDetail() {
  return (
    <div className="grid h-full place-items-center p-8">
      <div className="max-w-md text-center">
        <div className="mx-auto grid size-14 place-items-center rounded-2xl border border-border bg-card text-primary shadow-sm">
          <MousePointerClick className="size-6" aria-hidden="true" />
        </div>
        <h2 className="mt-4 text-[17px] font-semibold tracking-tight">选择一个技能开始</h2>
        <p className="mt-1.5 text-[13px] leading-relaxed text-muted-foreground">
          从左侧列表选择顶层技能，查看中文概述、子技能文档、运行环境依赖与启发式安全审计；开关会把整个技能目录挂载到顶栏所选的全部目标。
        </p>
      </div>
    </div>
  );
}

export function DetailPane() {
  const agents = useAppStore((s) => s.agents);
  const selectedAgents = useAppStore((s) => s.prefs?.selectedAgents ?? EMPTY_AGENT_IDS);
  const selectedSlug = useAppStore((s) => s.selectedSlug);
  const detail = useAppStore((s) => s.detail);
  const detailLoading = useAppStore((s) => s.detailLoading);
  const detailError = useAppStore((s) => s.detailError);
  const activeTab = useAppStore((s) => s.activeTab);
  const pending = useAppStore((s) => s.pending);
  const setActiveTab = useAppStore((s) => s.setActiveTab);
  const selectPack = useAppStore((s) => s.selectPack);
  const togglePack = useAppStore((s) => s.togglePack);
  const copyText = useAppStore((s) => s.copyText);

  const pack = detail?.pack;

  if (!selectedSlug) return <EmptyDetail />;
  if (detailLoading && (!detail || detail.pack.slug !== selectedSlug)) return <DetailSkeleton />;
  if (detailError) {
    return (
      <div className="grid h-full place-items-center p-8">
        <div className="max-w-sm rounded-2xl border border-destructive/25 bg-risk-high-bg p-5 text-center">
          <AlertTriangle className="mx-auto size-6 text-risk-high" aria-hidden="true" />
          <div className="mt-2 text-sm font-semibold">详情加载失败</div>
          <div className="mt-1 break-words text-xs text-muted-foreground">{detailError}</div>
          <Button variant="outline" size="sm" className="mt-3" onClick={() => void selectPack(selectedSlug)}>
            <RefreshCw className="size-3.5" aria-hidden="true" />
            重试
          </Button>
        </div>
      </div>
    );
  }
  if (!detail || !pack) return <EmptyDetail />;

  const selectedStates = selectedAgents
    .map((id) => detail.agents.find((a) => a.id === id))
    .filter((a): a is NonNullable<typeof a> => Boolean(a));
  const mountedCount = selectedStates.filter((a) => a.enabled).length;
  const allEnabled = selectedStates.length > 0 && mountedCount === selectedStates.length;
  const partial = mountedCount > 0 && mountedCount < selectedStates.length;
  const toggleBusy = Boolean(pending[pendingKey("toggle", pack.slug, selectedAgents.join(","))]);
  const labelFor = (id: string) => agents.find((a) => a.id === id)?.label ?? id;
  const selectedLabel = selectedAgents.map(labelFor).join("、");
  const findingTotal = detail.findingTotal;
  const activeSecurity =
    detail.findingCounts.critical +
    detail.findingCounts.high +
    detail.findingCounts.medium +
    detail.findingCounts.low +
    detail.findingCounts.info;
  const updateAvailable = detail.update?.status === "update_available";

  const handleTabChange = (value: string) => {
    void setActiveTab(value as DetailTab);
  };

  return (
    <TooltipProvider delayDuration={350}>
      <section className="flex h-full min-w-0 flex-1 flex-col bg-background/30">
        <header className="shrink-0 border-b border-border/75 bg-card/55 px-6 pb-3 pt-4 backdrop-blur-sm">
          <div className="flex items-center gap-2 text-[11px] text-muted-foreground">
            <span className="inline-flex items-center gap-1 rounded-md bg-muted px-1.5 py-0.5 font-medium">
              {pack.category}
            </span>
            <span className="text-muted-foreground/50">/</span>
            <span>{packKindLabel(pack.kind)}</span>
            <span className="text-muted-foreground/50">/</span>
            <span className="truncate font-mono text-[10.5px]">{pack.slug}</span>
            {detailLoading && (
              <span className="ml-1 inline-flex items-center gap-1 text-primary">
                <Spinner className="size-3" />
                刷新中
              </span>
            )}
          </div>

          <div className="mt-2 flex items-center gap-3">
            <h1 className="min-w-0 break-all text-[22px] font-semibold leading-tight tracking-[-0.02em] text-foreground">
              {pack.name}
            </h1>
            <button
              type="button"
              aria-label={`复制名称 ${pack.name}`}
              title="复制名称"
              onClick={() => void copyText(pack.name, "已复制名称")}
              className="grid size-6 shrink-0 place-items-center rounded-md text-muted-foreground outline-none transition hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
            >
              <Copy className="size-3.5" aria-hidden="true" />
            </button>
            <RiskBadge level={pack.riskLevel} />
            <Badge className="font-tabular">
              {pack.kind === "skill"
                ? "单技能"
                : `${formatNumber(pack.skillCount)} 子技能`}
            </Badge>
            {updateAvailable && (
              <Badge tone="warning" className="gap-1">
                <Sparkles className="size-3" aria-hidden="true" />
                可更新
              </Badge>
            )}
            {pack.riskScore > 0 && (
              <Badge tone="outline" className="font-tabular">
                风险分 {pack.riskScore}
              </Badge>
            )}
            <div className="ml-auto flex shrink-0 items-center gap-2.5">
              <div className="hidden max-w-[240px] text-right leading-tight sm:block">
                <div className="text-[11px] text-muted-foreground">
                  挂载到 {selectedStates.length > 1 ? `${selectedStates.length} 个目标` : "目标"}
                </div>
                <div className="truncate text-xs font-semibold text-foreground" title={selectedLabel}>
                  {selectedLabel || "—"}
                  {partial && (
                    <span className="ml-1.5 font-tabular text-warning">
                      部分 {mountedCount}/{selectedStates.length}
                    </span>
                  )}
                </div>
              </div>
              {toggleBusy ? (
                <div className="grid h-6 w-11 place-items-center">
                  <Spinner className="size-4" />
                </div>
              ) : (
                <Switch
                  checked={allEnabled}
                  partial={partial}
                  onCheckedChange={(checked) => void togglePack(pack.slug, checked)}
                  aria-label={`${allEnabled ? "从" : "挂到"} ${selectedLabel || "所选目标"} ${allEnabled ? "撤下" : "挂载"} ${pack.name}`}
                />
              )}
            </div>
          </div>

          <div className="mt-3 flex flex-wrap items-center justify-between gap-2">
            <Tabs value={activeTab} onValueChange={handleTabChange}>
              <TabsList>
                <TabsTrigger value="overview">
                  <LayoutDashboard className="size-3.5" aria-hidden="true" />
                  概览
                </TabsTrigger>
                <TabsTrigger value="doc">
                  <FileText className="size-3.5" aria-hidden="true" />
                  SKILL.md
                </TabsTrigger>
                <TabsTrigger value="security">
                  <ShieldAlert className="size-3.5" aria-hidden="true" />
                  脚本与审计
                  {(findingTotal > 0 || detail.scriptTotal > 0) && (
                    <span
                      className={cn(
                        "ml-0.5 rounded px-1 py-px font-tabular text-[10px] font-semibold",
                        activeSecurity > 0
                          ? "bg-risk-medium-bg text-risk-medium"
                          : "bg-muted text-muted-foreground",
                      )}
                    >
                      {formatNumber(findingTotal > 0 ? findingTotal : detail.scriptTotal)}
                    </span>
                  )}
                </TabsTrigger>
              </TabsList>
            </Tabs>
            <span className="hidden text-[11px] text-muted-foreground/80 xl:inline">
              {pack.kind === "skill"
                ? "单技能"
                : `${packKindLabel(pack.kind)}（拥有 ${formatNumber(pack.skillCount)} 个子技能）`}
            </span>
          </div>
        </header>

        <div className="min-h-0 flex-1 overflow-hidden">
          {activeTab === "overview" && <OverviewPanel />}
          {activeTab === "doc" && (
            <Suspense fallback={<PanelFallback label=" SKILL.md 面板" />}>
              <SkillDocPanel />
            </Suspense>
          )}
          {activeTab === "security" && (
            <Suspense fallback={<PanelFallback label="安全审计面板" />}>
              <SecurityPanel />
            </Suspense>
          )}
        </div>
      </section>
    </TooltipProvider>
  );
}
