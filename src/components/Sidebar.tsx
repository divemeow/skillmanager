import { memo, useCallback, useEffect, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  ArrowDownToLine,
  Check,
  ChevronDown,
  Minus,
  Plus,
  RefreshCw,
  Search,
  SearchX,
  ShieldAlert,
  Sparkles,
  X,
} from "lucide-react";

import type { AgentInfo, FilterMode, PackListItem } from "@/lib/types";
import { cn, formatNumber, packKindLabel, packRepoLabel } from "@/lib/utils";
import { EMPTY_AGENT_IDS, pendingKey, useAppStore } from "@/store/useAppStore";

import {
  Badge,
  Button,
  Checkbox,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  Input,
  RiskBadge,
  Skeleton,
  Spinner,
  Switch,
  Tip,
  TooltipProvider,
} from "./ui/primitives";

const PACK_ROW_HEIGHT = 126;

function CategoryDropdown() {
  const categories = useAppStore((s) => s.categories);
  const category = useAppStore((s) => s.category);
  const setCategory = useAppStore((s) => s.setCategory);

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          className="flex h-8 min-w-0 max-w-[190px] items-center gap-1.5 rounded-lg border border-border bg-card px-2.5 text-left text-xs text-foreground outline-none transition hover:border-input hover:bg-muted/40 focus-visible:ring-2 focus-visible:ring-ring/50"
          aria-label="按分类筛选"
        >
          <span className="truncate">{category ?? "全部分类"}</span>
          <ChevronDown className="ml-auto size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="max-h-[360px] w-[250px] overflow-y-auto">
        <DropdownMenuLabel>分类（共 {categories.length} 类）</DropdownMenuLabel>
        <DropdownMenuItem onSelect={() => void setCategory(null)}>
          <span className="flex-1">全部分类</span>
          {!category && <Check className="size-3.5 text-primary" aria-hidden="true" />}
        </DropdownMenuItem>
        <DropdownMenuSeparator />
        {categories.map((item) => (
          <DropdownMenuItem key={item.name} onSelect={() => void setCategory(item.name)}>
            <span className="flex-1 truncate">{item.name}</span>
            <span className="font-tabular text-[11px] text-muted-foreground">{item.count}</span>
            {category === item.name && <Check className="size-3.5 text-primary" aria-hidden="true" />}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

interface PackRowProps {
  pack: PackListItem;
  selected: boolean;
  selectedAgents: string[];
  agents: AgentInfo[];
  pending: boolean;
  selectionChecked: boolean;
  onSelect: (slug: string) => void;
  onToggle: (slug: string, enabled: boolean) => void;
  onToggleSelection: (slug: string) => void;
}

const PackRow = memo(function PackRow({
  pack,
  selected,
  selectedAgents,
  agents,
  pending,
  selectionChecked,
  onSelect,
  onToggle,
  onToggleSelection,
}: PackRowProps) {
  const repoLabel = packRepoLabel(pack) || "本地";
  const repoPath = `${repoLabel}\\${pack.name}`;
  const mounted = agents.filter((a) => pack.mountedAgents.includes(a.id));
  const selectedMounted = selectedAgents.filter((id) => pack.mountedAgents.includes(id)).length;
  const total = selectedAgents.length;
  const partial = !pack.enabled && total > 0 && selectedMounted > 0 && selectedMounted < total;
  const targetLabel = selectedAgents
    .map((id) => agents.find((a) => a.id === id)?.label ?? id)
    .join("、");

  return (
    <div
      role="button"
      tabIndex={0}
      aria-pressed={selected}
      aria-label={`查看技能 ${pack.name}`}
      onClick={() => onSelect(pack.slug)}
      onKeyDown={(event) => {
        if (event.target !== event.currentTarget) return;
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          onSelect(pack.slug);
        }
      }}
      className={cn(
        "flex h-[124px] cursor-pointer flex-col rounded-xl border bg-card px-2.5 py-2.5 text-left outline-none transition-all duration-150",
        "hover:border-primary/35 hover:shadow-md hover:shadow-black/[0.04]",
        "focus-visible:ring-2 focus-visible:ring-ring/60",
        selected
          ? "border-primary/55 bg-accent/35 shadow-md shadow-primary/[0.07] ring-1 ring-primary/15"
          : "border-border/85",
      )}
    >
      <div className="flex min-w-0 items-center gap-2">
        <span
          onClick={(event) => event.stopPropagation()}
          onKeyDown={(event) => event.stopPropagation()}
          className="app-no-drag flex shrink-0 items-center"
        >
          <Checkbox
            checked={selectionChecked}
            onCheckedChange={() => onToggleSelection(pack.slug)}
            aria-label={`选择 ${pack.name}`}
          />
        </span>
        <span
          className="min-w-0 flex-1 truncate text-[13.5px] font-semibold tracking-[-0.01em] text-foreground"
          title={pack.name}
        >
          {pack.name}
        </span>
        {pack.updateAvailable && (
          <Badge tone="warning" className="h-[18px] gap-1 px-1.5 text-[10px]">
            <Sparkles className="size-2.5" aria-hidden="true" />
            可更新
          </Badge>
        )}
        <RiskBadge level={pack.riskLevel} hideNone short className="h-[18px] px-1.5 text-[10.5px]" />
        <Badge className="h-[18px] px-1.5 text-[10.5px] font-tabular" title={`类型：${packKindLabel(pack.kind)}`}>
          {pack.kind === "skill" ? "技能" : `${pack.skillCount} 子技能`}
        </Badge>
      </div>

      <div
        className="mt-0.5 truncate font-mono text-[10.5px] leading-[14px] text-muted-foreground/85"
        title={repoPath}
      >
        {repoPath}
      </div>

      <p
        className={cn(
          "mt-1 line-clamp-2 h-[34px] text-[11.5px] leading-[17px]",
          pack.summary ? "text-muted-foreground" : "italic text-muted-foreground/60",
          selected && "text-foreground/80",
        )}
        title={pack.summary}
      >
        {pack.summary || "暂无中文概述，可在右侧概览中补全。"}
      </p>

      <div className="mt-auto flex min-w-0 items-center gap-1.5">
        <span className="max-w-[92px] shrink-0 truncate rounded-md bg-muted px-1.5 py-0.5 text-[10.5px] text-muted-foreground">
          {pack.category}
        </span>
        {pack.suitableModels.slice(0, 1).map((model) => (
          <span
            key={model}
            className="hidden max-w-[64px] shrink-0 truncate rounded-md border border-border/75 px-1.5 py-0.5 text-[10px] text-muted-foreground sm:inline"
            title={`适用模型：${pack.suitableModels.join("、")}`}
          >
            {model}
          </span>
        ))}
        {mounted.length > 0 ? (
          <Tip label={`已挂载：${mounted.map((a) => a.label).join("、")}`} side="top">
            <span
              className="flex shrink-0 items-center gap-0.5"
              aria-label={`已挂载到 ${mounted.length} 个智能体`}
            >
              {mounted.slice(0, 3).map((agent) => (
                <span
                  key={agent.id}
                  className="grid size-4 place-items-center rounded-full border border-card bg-secondary text-[8.5px] font-semibold text-secondary-foreground"
                >
                  {agent.label.slice(0, 1).toUpperCase()}
                </span>
              ))}
              {mounted.length > 3 && (
                <span className="ml-0.5 font-tabular text-[10px] text-muted-foreground">
                  +{mounted.length - 3}
                </span>
              )}
            </span>
          </Tip>
        ) : (
          <span className="truncate text-[10.5px] text-muted-foreground/65">未挂载</span>
        )}

        <div
          className="ml-auto flex shrink-0 items-center gap-1.5"
          onClick={(event) => event.stopPropagation()}
          onKeyDown={(event) => event.stopPropagation()}
        >
          {pending ? (
            <span className="flex items-center gap-1 text-[11px] text-muted-foreground">
              <Spinner className="size-3.5" />
              处理中
            </span>
          ) : (
            <>
              <span
                className={cn(
                  "text-[11px] font-medium whitespace-nowrap",
                  pack.enabled
                    ? "text-primary"
                    : partial
                      ? "text-warning"
                      : "text-muted-foreground",
                )}
              >
                {pack.enabled ? "已挂载" : partial ? `部分 ${selectedMounted}/${total}` : "挂载"}
              </span>
              <Switch
                size="sm"
                checked={pack.enabled}
                partial={partial}
                onCheckedChange={(checked) => onToggle(pack.slug, checked)}
                aria-label={`${pack.enabled ? "从" : "挂到"} ${targetLabel || "所选目标"} ${pack.enabled ? "撤下" : "挂载"} ${pack.name}`}
              />
            </>
          )}
        </div>
      </div>
    </div>
  );
});

function ListSkeleton() {
  return (
    <div className="space-y-2 px-0.5" aria-label="加载中" role="status">
      {Array.from({ length: 6 }).map((_, index) => (
        <div key={index} className="h-[124px] rounded-xl border border-border/70 bg-card p-2.5">
          <div className="flex items-center gap-2">
            <Skeleton className="size-4 rounded" />
            <Skeleton className="h-3.5 w-2/5" />
            <Skeleton className="ml-auto h-4 w-12" />
          </div>
          <Skeleton className="mt-2.5 h-2.5 w-full" />
          <Skeleton className="mt-1.5 h-2.5 w-4/5" />
          <div className="mt-3 flex items-center gap-2">
            <Skeleton className="h-4 w-16" />
            <Skeleton className="ml-auto h-4 w-16" />
          </div>
        </div>
      ))}
    </div>
  );
}

export function Sidebar() {
  const agents = useAppStore((s) => s.agents);
  const selectedAgents = useAppStore((s) => s.prefs?.selectedAgents ?? EMPTY_AGENT_IDS);
  const query = useAppStore((s) => s.query);
  const filter = useAppStore((s) => s.filter);
  const category = useAppStore((s) => s.category);
  const packs = useAppStore((s) => s.packs);
  const packTotal = useAppStore((s) => s.packTotal);
  const counts = useAppStore((s) => s.counts);
  const listLoading = useAppStore((s) => s.listLoading);
  const listError = useAppStore((s) => s.listError);
  const selectedSlug = useAppStore((s) => s.selectedSlug);
  const selection = useAppStore((s) => s.selection);
  const pending = useAppStore((s) => s.pending);

  const setQuery = useAppStore((s) => s.setQuery);
  const setFilter = useAppStore((s) => s.setFilter);
  const loadListNow = useAppStore((s) => s.loadListNow);
  const selectPack = useAppStore((s) => s.selectPack);
  const togglePack = useAppStore((s) => s.togglePack);
  const toggleSelection = useAppStore((s) => s.toggleSelection);
  const clearSelection = useAppStore((s) => s.clearSelection);
  const batchSet = useAppStore((s) => s.batchSet);
  const requestConfirm = useAppStore((s) => s.requestConfirm);
  const startAllSkillUpdates = useAppStore((s) => s.startAllSkillUpdates);
  const updateCandidateCount = counts.updates ?? 0;

  const handleSelectPack = useCallback(
    (slug: string) => {
      void selectPack(slug);
    },
    [selectPack],
  );
  const handleToggle = useCallback(
    (slug: string, enabled: boolean) => {
      void togglePack(slug, enabled);
    },
    [togglePack],
  );

  const scrollRef = useRef<HTMLDivElement>(null);
  const [searchFocused, setSearchFocused] = useState(false);

  const virtualizer = useVirtualizer({
    count: packs.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => PACK_ROW_HEIGHT,
    initialRect: { width: 380, height: 720 },
    overscan: 8,
    getItemKey: (index) => packs[index]?.slug ?? index,
  });
  const virtualItems = virtualizer.getVirtualItems();
  const selectedAgentsKey = selectedAgents.join(",");

  useEffect(() => {
    scrollRef.current?.scrollTo({ top: 0 });
  }, [selectedAgentsKey, filter, category, query]);

  const batchPending = Boolean(pending[pendingKey("batch")]);
  const selectedLabels = selectedAgents
    .map((id) => agents.find((a) => a.id === id)?.label ?? id)
    .join("、");
  const singleTarget = selectedAgents.length === 1;

  const resetFilters = async () => {
    useAppStore.setState({ query: "", filter: "all", category: null, selection: [] });
    await loadListNow();
  };

  const askBatchDisable = () => {
    if (selection.length === 0) return;
    requestConfirm({
      title: `从 ${selectedLabels} 撤下 ${selection.length} 个技能？`,
      description: `将移除所选 ${selection.length} 个技能在 ${selectedLabels} 中的顶层目录联接。\n技能文件本体与其他智能体上的挂载保持不变。`,
      confirmLabel: `撤下 ${selection.length} 个技能`,
      destructive: true,
      onConfirm: async () => {
        await useAppStore.getState().batchSet(false);
      },
    });
  };

  const askUpdateAll = () => {
    if (updateCandidateCount <= 0) return;
    requestConfirm({
      title: `更新全部 ${updateCandidateCount} 个可更新技能？`,
      description: `将通过官方 GitHub 来源依次更新 ${updateCandidateCount} 个技能，每个技能更新前都会把旧版本备份到 workspace/_archive/pack-backups/。\n更新在后台网络通道串行执行，不会阻塞界面；可在「后台任务」查看进度、取消或重试，更新后也可以在技能概览中一键回滚。`,
      confirmLabel: `更新 ${updateCandidateCount} 个技能`,
      onConfirm: async () => {
        await startAllSkillUpdates();
      },
    });
  };

  const filters: Array<{ value: FilterMode; label: string; count: number }> = [
    { value: "all", label: "全部", count: counts.all },
    { value: "enabled", label: "已挂载", count: counts.enabled },
  ];

  const hasActiveFilters = Boolean(query.trim() || filter !== "all" || category);

  return (
    <TooltipProvider delayDuration={350}>
      <aside className="flex w-[400px] shrink-0 flex-col border-r border-border/80 bg-sidebar/80">
        <div className="space-y-2.5 border-b border-border/70 px-3 pb-3 pt-3">
          <div className="relative">
            <Search
              className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground"
              aria-hidden="true"
            />
            <Input
              id="global-search"
              type="search"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onFocus={() => setSearchFocused(true)}
              onBlur={() => setSearchFocused(false)}
              placeholder="搜索技能名、子技能或中文概述…"
              aria-label="搜索技能或子技能"
              className={cn(
                "h-9 pl-9 pr-16 text-[13px] [&::-webkit-search-cancel-button]:hidden",
                searchFocused && "border-primary/55 ring-2 ring-ring/25",
              )}
              spellCheck={false}
            />
            {query ? (
              <button
                type="button"
                aria-label="清除搜索"
                onClick={() => setQuery("")}
                className="absolute right-2 top-1/2 grid size-6 -translate-y-1/2 place-items-center rounded-md text-muted-foreground outline-none transition hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
              >
                <X className="size-3.5" aria-hidden="true" />
              </button>
            ) : (
              <kbd className="pointer-events-none absolute right-2.5 top-1/2 hidden -translate-y-1/2 rounded border border-border bg-muted px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground/80 sm:block">
                Ctrl K
              </kbd>
            )}
          </div>

          <div className="flex items-center gap-2">
            <div className="min-w-0">
              <CategoryDropdown />
            </div>
          </div>

          <div className="flex items-center gap-1.5" role="group" aria-label="状态筛选">
            {filters.map((item) => (
              <button
                key={item.value}
                type="button"
                onClick={() => void setFilter(item.value)}
                aria-pressed={filter === item.value}
                className={cn(
                  "inline-flex h-7 flex-1 items-center justify-center gap-1.5 rounded-lg border text-[12px] font-medium outline-none transition focus-visible:ring-2 focus-visible:ring-ring/60",
                  filter === item.value
                    ? "border-primary/40 bg-primary text-primary-foreground shadow-sm"
                    : "border-border/70 bg-card text-muted-foreground hover:border-input hover:text-foreground",
                )}
              >
                {item.label}
                <span
                  className={cn(
                    "font-tabular text-[11px]",
                    filter === item.value ? "text-primary-foreground/80" : "text-muted-foreground/75",
                  )}
                >
                  {formatNumber(item.count)}
                </span>
              </button>
            ))}
          </div>
        </div>

        <div className="flex items-center justify-between gap-2 px-4 pb-1.5 pt-2.5 text-[11px] text-muted-foreground">
          <span className="min-w-0 truncate font-tabular">
            {formatNumber(packTotal)} 个技能
            {query.trim() && <span className="ml-1 text-muted-foreground/75">· 搜索 “{query.trim()}”</span>}
          </span>
          {updateCandidateCount > 0 ? (
            <button
              type="button"
              onClick={askUpdateAll}
              aria-label={`全部更新 ${updateCandidateCount} 个可更新技能`}
              title="依次更新全部可更新技能：每个技能更新前自动备份旧版本，可在后台任务中取消或重试"
              className="inline-flex h-6 shrink-0 items-center gap-1 rounded-md border border-warning/35 bg-warning-bg px-2 text-[11px] font-medium text-warning outline-none transition hover:border-warning/60 focus-visible:ring-2 focus-visible:ring-ring"
            >
              <ArrowDownToLine className="size-3" aria-hidden="true" />
              全部更新
              <span className="font-tabular">({updateCandidateCount})</span>
            </button>
          ) : (
            <span className="truncate pl-2 text-muted-foreground/70">开关作用于全部所选目标</span>
          )}
        </div>

        <div className="relative min-h-0 flex-1">
          <div
            ref={scrollRef}
            className="h-full overflow-y-auto px-2.5 pb-4 [scrollbar-gutter:stable]"
            data-testid="sidebar-scroll"
          >
            {listError ? (
              <div className="mx-0.5 mt-4 rounded-xl border border-destructive/25 bg-risk-high-bg p-4 text-center">
                <ShieldAlert className="mx-auto size-5 text-risk-high" aria-hidden="true" />
                <div className="mt-2 text-[13px] font-semibold text-foreground">列表加载失败</div>
                <div className="mt-1 break-words text-xs text-muted-foreground">{listError}</div>
                <Button variant="outline" size="sm" className="mt-3" onClick={() => void loadListNow()}>
                  <RefreshCw className="size-3.5" aria-hidden="true" />
                  重试
                </Button>
              </div>
            ) : listLoading && packs.length === 0 ? (
              <ListSkeleton />
            ) : packs.length === 0 ? (
              <div className="mx-0.5 mt-6 flex flex-col items-center rounded-xl border border-dashed border-border bg-card/60 px-5 py-9 text-center">
                <SearchX className="size-7 text-muted-foreground/60" aria-hidden="true" />
                <div className="mt-3 text-[13px] font-semibold">没有匹配的结果</div>
                <div className="mt-1 text-xs leading-relaxed text-muted-foreground">
                  {hasActiveFilters
                    ? "试试缩短关键词，或清除分类与状态筛选。"
                    : "当前技能库还没有索引到技能。确认 workspace 的 vault/_packs 中有 SKILL.md，或点击右上角重新扫描。"}
                </div>
                {hasActiveFilters && (
                  <Button variant="outline" size="sm" className="mt-3" onClick={() => void resetFilters()}>
                    清除筛选条件
                  </Button>
                )}
              </div>
            ) : (
              <div
                className="relative w-full"
                style={{ height: `${virtualizer.getTotalSize()}px` }}
                data-testid="virtual-list"
              >
                {virtualItems.map((virtualItem) => {
                  const index = virtualItem.index;
                  const pack = packs[index];
                  if (!pack) return null;
                  const isSelected = selectedSlug === pack.slug;
                  const isPending = Boolean(pending[pendingKey("toggle", pack.slug, selectedAgents.join(","))]);
                  return (
                    <div
                      key={pack.slug}
                      data-index={index}
                      className="absolute left-0 top-0 w-full px-0.5 pb-2"
                      style={{ height: `${virtualItem.size}px`, transform: `translateY(${virtualItem.start}px)` }}
                    >
                      <PackRow
                        pack={pack}
                        selected={isSelected}
                        selectedAgents={selectedAgents}
                        agents={agents}
                        pending={isPending}
                        selectionChecked={selection.includes(pack.slug)}
                        onSelect={handleSelectPack}
                        onToggle={handleToggle}
                        onToggleSelection={toggleSelection}
                      />
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          {selection.length > 0 && (
            <div className="absolute inset-x-2.5 bottom-3 z-20 flex animate-slide-up items-center gap-2 rounded-xl border border-primary/30 bg-popover/95 p-2 pl-3 shadow-2xl backdrop-blur-md">
              <span className="shrink-0 text-xs font-semibold font-tabular text-foreground">
                已选 {selection.length} 项
              </span>
              <span className="min-w-0 flex-1 truncate text-[11px] text-muted-foreground">
                挂到 {selectedLabels}
              </span>
              <Button
                size="sm"
                loading={batchPending}
                onClick={() => void batchSet(true)}
                className="h-7 px-2.5"
              >
                <Plus className="size-3.5" aria-hidden="true" />
                挂载
              </Button>
              <Button
                variant="outline"
                size="sm"
                disabled={batchPending}
                onClick={askBatchDisable}
                className="h-7 px-2.5 text-risk-high hover:border-destructive/40 hover:bg-risk-high-bg hover:text-risk-high"
              >
                <Minus className="size-3.5" aria-hidden="true" />
                撤下
              </Button>
              <Button variant="ghost" size="iconSm" aria-label="取消选择" onClick={clearSelection} disabled={batchPending}>
                <X className="size-3.5" aria-hidden="true" />
              </Button>
            </div>
          )}
        </div>

        <div className="flex h-7 shrink-0 items-center justify-between border-t border-border/70 bg-card/50 px-3 text-[10.5px] text-muted-foreground">
          <span className="truncate">
            {singleTarget
              ? `${selectedLabels}：${counts.enabled} 个技能已挂载`
              : `已选 ${selectedAgents.length} 个目标 · ${counts.enabled} 个技能已挂载到全部所选目标`}
          </span>
          <span className="flex shrink-0 items-center gap-1">
            <span className="size-1.5 rounded-full bg-success" aria-hidden="true" />
            本地数据 · 手动联网
          </span>
        </div>
      </aside>
    </TooltipProvider>
  );
}
