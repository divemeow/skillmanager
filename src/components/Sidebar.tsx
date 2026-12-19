import { memo, useCallback, useEffect, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  Boxes,
  Check,
  ChevronDown,
  FileText,
  ListTree,
  Minus,
  Plus,
  RefreshCw,
  Search,
  SearchX,
  ShieldAlert,
  Trash2,
  X,
} from "lucide-react";

import type { AgentInfo, FilterMode, PackListItem, SkillListItem, ViewMode } from "@/lib/types";
import { cn, formatChars, formatNumber } from "@/lib/utils";
import { pendingKey, useAppStore } from "@/store/useAppStore";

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

const PACK_ROW_HEIGHT = 112;
const SKILL_ROW_HEIGHT = 80;

function AgentDropdown() {
  const agents = useAppStore((s) => s.agents);
  const agentId = useAppStore((s) => s.agentId);
  const setAgent = useAppStore((s) => s.setAgent);
  const current = agents.find((a) => a.id === agentId) ?? agents[0];

  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button
          type="button"
          className="flex h-8 min-w-0 flex-1 items-center gap-2 rounded-lg border border-border bg-card px-2.5 text-left text-[13px] font-medium outline-none transition hover:border-input hover:bg-muted/40 focus-visible:ring-2 focus-visible:ring-ring/50"
          aria-label="选择挂载目标智能体"
        >
          <span
            className={cn(
              "size-2 shrink-0 rounded-full",
              current?.exists ? "bg-success" : "bg-muted-foreground/45",
            )}
            aria-hidden="true"
          />
          <span className="truncate">{current?.label ?? "未选择"}</span>
          <span className="ml-auto shrink-0 rounded-md bg-muted px-1.5 py-0.5 font-tabular text-[11px] text-muted-foreground">
            {current?.count ?? 0}
          </span>
          <ChevronDown className="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" className="w-[310px] max-h-[360px] overflow-y-auto">
        <DropdownMenuLabel>挂载目标 · 开关只作用于当前智能体</DropdownMenuLabel>
        {agents.map((agent) => (
          <DropdownMenuItem
            key={agent.id}
            onSelect={() => void setAgent(agent.id)}
            className="py-2"
          >
            <span
              className={cn(
                "size-2 shrink-0 rounded-full",
                agent.exists ? "bg-success" : "border border-muted-foreground/50",
              )}
              aria-hidden="true"
            />
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-1.5">
                <span className="truncate font-medium">{agent.label}</span>
                {agent.id === agentId && <Check className="size-3.5 text-primary" aria-hidden="true" />}
              </div>
              <div className="truncate font-mono text-[10.5px] text-muted-foreground" title={agent.path}>
                {agent.path}
              </div>
            </div>
            <span className="shrink-0 rounded-md bg-muted px-1.5 py-0.5 font-tabular text-[11px] text-muted-foreground">
              {agent.count}
            </span>
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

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
      <DropdownMenuContent align="start" className="w-[250px] max-h-[340px] overflow-y-auto">
        <DropdownMenuLabel>分类</DropdownMenuLabel>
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
  currentAgentId: string;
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
  currentAgentId,
  agents,
  pending,
  selectionChecked,
  onSelect,
  onToggle,
  onToggleSelection,
}: PackRowProps) {
  const mounted = agents.filter((a) => pack.mountedAgents.includes(a.id));
  const currentAgent = agents.find((a) => a.id === currentAgentId);

  return (
    <div
      role="button"
      tabIndex={0}
      aria-pressed={selected}
      aria-label={`查看技能包 ${pack.name}`}
      onClick={() => onSelect(pack.slug)}
      onKeyDown={(event) => {
        if (event.target !== event.currentTarget) return;
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          onSelect(pack.slug);
        }
      }}
      className={cn(
        "flex h-[104px] cursor-pointer flex-col rounded-xl border bg-card px-2.5 py-2.5 text-left outline-none transition-all duration-150",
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
        <span className="min-w-0 flex-1 truncate text-[13.5px] font-semibold tracking-[-0.01em] text-foreground" title={pack.name}>
          {pack.name}
        </span>
        <RiskBadge level={pack.riskLevel} hideNone short className="h-[18px] px-1.5 text-[10.5px]" />
        <Badge className="h-[18px] px-1.5 text-[10.5px] font-tabular">{pack.skillCount} 技能</Badge>
      </div>

      <p
        className={cn(
          "mt-1 line-clamp-2 h-[34px] text-[11.5px] leading-[17px]",
          pack.summary ? "text-muted-foreground" : "italic text-muted-foreground/60",
          selected && "text-foreground/80",
        )}
        title={pack.summary}
      >
        {pack.summary || "暂无中文概述，可在右侧概览中补充。"}
      </p>

      <div className="mt-auto flex min-w-0 items-center gap-1.5">
        <span className="max-w-[104px] shrink-0 truncate rounded-md bg-muted px-1.5 py-0.5 text-[10.5px] text-muted-foreground">
          {pack.category}
        </span>
        {mounted.length > 0 ? (
          <Tip
            label={`已挂载：${mounted.map((a) => a.label).join("、")}`}
            side="top"
          >
            <span className="flex shrink-0 items-center gap-0.5" aria-label={`已挂载到 ${mounted.length} 个智能体`}>
              {mounted.slice(0, 4).map((agent) => (
                <span
                  key={agent.id}
                  className="grid size-4 place-items-center rounded-full border border-card bg-secondary text-[8.5px] font-semibold text-secondary-foreground"
                >
                  {agent.label.slice(0, 1).toUpperCase()}
                </span>
              ))}
              {mounted.length > 4 && (
                <span className="ml-0.5 font-tabular text-[10px] text-muted-foreground">
                  +{mounted.length - 4}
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
                  "text-[11px] font-medium",
                  pack.enabled ? "text-primary" : "text-muted-foreground",
                )}
              >
                {pack.enabled ? "已挂载" : "挂载"}
              </span>
              <Switch
                size="sm"
                checked={pack.enabled}
                onCheckedChange={(checked) => onToggle(pack.slug, checked)}
                aria-label={`${pack.enabled ? "从" : "挂到"} ${currentAgent?.label ?? "当前智能体"} ${pack.enabled ? "撤下" : "挂载"} ${pack.name}`}
              />
            </>
          )}
        </div>
      </div>
    </div>
  );
});

interface SkillRowProps {
  skill: SkillListItem;
  selected: boolean;
  onOpen: (skill: SkillListItem) => void;
}

const SkillRow = memo(function SkillRow({ skill, selected, onOpen }: SkillRowProps) {
  return (
    <button
      type="button"
      onClick={() => onOpen(skill)}
      className={cn(
        "flex h-[72px] w-full flex-col rounded-xl border bg-card px-2.5 py-2 text-left outline-none transition-all duration-150",
        "hover:border-primary/35 hover:shadow-md hover:shadow-black/[0.04] focus-visible:ring-2 focus-visible:ring-ring/60",
        selected ? "border-primary/55 bg-accent/35 ring-1 ring-primary/15" : "border-border/85",
      )}
    >
      <div className="flex min-w-0 items-center gap-1.5">
        <FileText className="size-3.5 shrink-0 text-primary/75" aria-hidden="true" />
        <span className="min-w-0 flex-1 truncate text-[13px] font-semibold text-foreground">{skill.name}</span>
        <RiskBadge level={skill.riskLevel} hideNone short className="h-[18px] px-1.5 text-[10.5px]" />
        <span
          className={cn(
            "flex shrink-0 items-center gap-1 text-[10.5px] font-medium",
            skill.enabled ? "text-primary" : "text-muted-foreground/75",
          )}
        >
          <span
            className={cn("size-1.5 rounded-full", skill.enabled ? "bg-primary" : "bg-muted-foreground/40")}
            aria-hidden="true"
          />
          {skill.enabled ? "已启用" : "未启用"}
        </span>
      </div>
      <div className="mt-0.5 truncate font-mono text-[10.5px] text-muted-foreground">
        {skill.packName} · {skill.relDir === "." ? "./" : skill.relDir}
      </div>
      <div className="mt-0.5 flex min-w-0 items-center gap-2">
        <span className="min-w-0 flex-1 truncate text-[11.5px] text-muted-foreground">
          {skill.description || "（无描述）"}
        </span>
        <span className="shrink-0 font-tabular text-[10.5px] text-muted-foreground/75">
          {formatChars(skill.chars)}
        </span>
      </div>
    </button>
  );
});

function ListSkeleton({ view }: { view: ViewMode }) {
  const height = view === "packs" ? 104 : 72;
  return (
    <div className="space-y-2 px-0.5" aria-label="加载中" role="status">
      {Array.from({ length: 6 }).map((_, index) => (
        <div
          key={index}
          className="rounded-xl border border-border/70 bg-card p-2.5"
          style={{ height }}
        >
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
  const agentId = useAppStore((s) => s.agentId);
  const view = useAppStore((s) => s.view);
  const query = useAppStore((s) => s.query);
  const filter = useAppStore((s) => s.filter);
  const category = useAppStore((s) => s.category);
  const packs = useAppStore((s) => s.packs);
  const packTotal = useAppStore((s) => s.packTotal);
  const skills = useAppStore((s) => s.skills);
  const skillTotal = useAppStore((s) => s.skillTotal);
  const counts = useAppStore((s) => s.counts);
  const listLoading = useAppStore((s) => s.listLoading);
  const listError = useAppStore((s) => s.listError);
  const selectedSlug = useAppStore((s) => s.selectedSlug);
  const selectedSkillId = useAppStore((s) => s.selectedSkillId);
  const activeTab = useAppStore((s) => s.activeTab);
  const selection = useAppStore((s) => s.selection);
  const pending = useAppStore((s) => s.pending);

  const setView = useAppStore((s) => s.setView);
  const setQuery = useAppStore((s) => s.setQuery);
  const setFilter = useAppStore((s) => s.setFilter);
  const loadListNow = useAppStore((s) => s.loadListNow);
  const selectPack = useAppStore((s) => s.selectPack);
  const togglePack = useAppStore((s) => s.togglePack);
  const toggleSelection = useAppStore((s) => s.toggleSelection);
  const clearSelection = useAppStore((s) => s.clearSelection);
  const batchSet = useAppStore((s) => s.batchSet);
  const requestConfirm = useAppStore((s) => s.requestConfirm);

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
  const handleOpenSkill = useCallback(
    (skill: SkillListItem) => {
      void selectPack(skill.packSlug, { skillId: skill.id, tab: "doc" });
    },
    [selectPack],
  );

  const scrollRef = useRef<HTMLDivElement>(null);
  const [searchFocused, setSearchFocused] = useState(false);
  const currentAgent = agents.find((a) => a.id === agentId) ?? agents[0];
  const items = view === "packs" ? packs : skills;
  const rowHeight = view === "packs" ? PACK_ROW_HEIGHT : SKILL_ROW_HEIGHT;

  const virtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowHeight,
    initialRect: { width: 380, height: 720 },
    overscan: 8,
    getItemKey: (index) =>
      view === "packs" ? packs[index]?.slug ?? index : skills[index]?.id ?? index,
  });
  const virtualItems = virtualizer.getVirtualItems();

  useEffect(() => {
    scrollRef.current?.scrollTo({ top: 0 });
  }, [view, agentId, filter, category, query]);

  const batchPending = Boolean(pending[pendingKey("batch")]);
  const clearPending = Boolean(pending[pendingKey("clear", agentId)]);

  const resetFilters = async () => {
    useAppStore.setState({ query: "", filter: "all", category: null, selection: [] });
    await loadListNow();
  };

  const askClearAgent = () => {
    if (!currentAgent || currentAgent.count === 0) return;
    requestConfirm({
      title: `清空 ${currentAgent.label} 的挂载？`,
      description: `将撤下 ${currentAgent.label} 中全部 ${currentAgent.count} 个包的目录联接。\n技能文件本体不会删除，其他智能体上的挂载不受影响。`,
      confirmLabel: `清空 ${currentAgent.count} 个挂载`,
      destructive: true,
      onConfirm: async () => {
        await useAppStore.getState().clearAgent();
      },
    });
  };

  const askBatchDisable = () => {
    if (!currentAgent || selection.length === 0) return;
    requestConfirm({
      title: `从 ${currentAgent.label} 撤下 ${selection.length} 个包？`,
      description: `将移除所选 ${selection.length} 个包在 ${currentAgent.label} 中的目录联接。\n技能包本体和其他智能体上的挂载保持不变。`,
      confirmLabel: `撤下 ${selection.length} 个包`,
      destructive: true,
      onConfirm: async () => {
        await useAppStore.getState().batchSet(false);
      },
    });
  };

  const filters: Array<{ value: FilterMode; label: string; count: number }> = [
    { value: "all", label: "全部", count: counts.all },
    { value: "enabled", label: "已启用", count: counts.enabled },
    { value: "risk", label: "有风险", count: counts.risk },
  ];

  const hasActiveFilters = Boolean(query.trim() || filter !== "all" || category);

  return (
    <TooltipProvider delayDuration={350}>
      <aside className="flex w-[400px] shrink-0 flex-col border-r border-border/80 bg-sidebar/80">
        <div className="space-y-2.5 border-b border-border/70 px-3 pb-3 pt-3">
          <div className="flex items-center gap-2">
            <span className="shrink-0 text-[11px] font-medium text-muted-foreground">挂载目标</span>
            <AgentDropdown />
            <Tip label={currentAgent?.exists ? "清空当前智能体的全部挂载（技能文件不删除）" : "智能体目录尚未创建；挂载时会自动创建"} side="bottom">
              <Button
                variant="ghost"
                size="icon"
                aria-label="清空当前智能体的全部挂载"
                disabled={!currentAgent || currentAgent.count === 0 || clearPending}
                onClick={askClearAgent}
                className="shrink-0 text-muted-foreground hover:text-destructive"
              >
                {clearPending ? <Spinner className="size-4" /> : <Trash2 className="size-4" aria-hidden="true" />}
              </Button>
            </Tip>
          </div>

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
              placeholder="搜索包名、技能或中文概述…"
              aria-label="搜索技能包或技能"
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
            <div className="inline-flex h-8 shrink-0 items-center rounded-lg bg-muted/80 p-0.5" role="group" aria-label="列表视图">
              <button
                type="button"
                onClick={() => void setView("packs")}
                aria-pressed={view === "packs"}
                className={cn(
                  "inline-flex h-7 items-center gap-1.5 rounded-md px-2.5 text-xs font-medium outline-none transition focus-visible:ring-2 focus-visible:ring-ring/60",
                  view === "packs"
                    ? "bg-card text-foreground shadow-sm"
                    : "text-muted-foreground hover:text-foreground",
                )}
              >
                <Boxes className="size-3.5" aria-hidden="true" />
                包
              </button>
              <button
                type="button"
                onClick={() => void setView("skills")}
                aria-pressed={view === "skills"}
                className={cn(
                  "inline-flex h-7 items-center gap-1.5 rounded-md px-2.5 text-xs font-medium outline-none transition focus-visible:ring-2 focus-visible:ring-ring/60",
                  view === "skills"
                    ? "bg-card text-foreground shadow-sm"
                    : "text-muted-foreground hover:text-foreground",
                )}
              >
                <ListTree className="size-3.5" aria-hidden="true" />
                技能
              </button>
            </div>
            <div className="ml-auto min-w-0">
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

        <div className="flex items-center justify-between px-4 pb-1.5 pt-2.5 text-[11px] text-muted-foreground">
          <span className="font-tabular">
            {view === "packs"
              ? `${formatNumber(packTotal)} 个技能包`
              : `${formatNumber(skillTotal)} 个技能`}
            {query.trim() && <span className="ml-1 text-muted-foreground/75">· 搜索 “{query.trim()}”</span>}
          </span>
          <span className="truncate pl-2 text-muted-foreground/70">
            {view === "packs" ? "点击查看详情 · 开关即挂载" : "点击技能直达 SKILL.md"}
          </span>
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
            ) : listLoading && items.length === 0 ? (
              <ListSkeleton view={view} />
            ) : items.length === 0 ? (
              <div className="mx-0.5 mt-6 flex flex-col items-center rounded-xl border border-dashed border-border bg-card/60 px-5 py-9 text-center">
                <SearchX className="size-7 text-muted-foreground/60" aria-hidden="true" />
                <div className="mt-3 text-[13px] font-semibold">没有匹配的结果</div>
                <div className="mt-1 text-xs leading-relaxed text-muted-foreground">
                  {hasActiveFilters
                    ? "试试缩短关键词，或清除分类与状态筛选。"
                    : valueEmptyHint(view)}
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
                  if (view === "packs") {
                    const pack = packs[index];
                    if (!pack) return null;
                    const isSelected = selectedSlug === pack.slug;
                    const isPending = Boolean(pending[pendingKey("toggle", pack.slug, agentId)]);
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
                          currentAgentId={agentId}
                          agents={agents}
                          pending={isPending}
                          selectionChecked={selection.includes(pack.slug)}
                          onSelect={handleSelectPack}
                          onToggle={handleToggle}
                          onToggleSelection={toggleSelection}
                        />
                      </div>
                    );
                  }
                  const skill = skills[index];
                  if (!skill) return null;
                  const isSelected =
                    selectedSlug === skill.packSlug && selectedSkillId === skill.id && activeTab === "doc";
                  return (
                    <div
                      key={skill.id}
                      data-index={index}
                      className="absolute left-0 top-0 w-full px-0.5 pb-2"
                      style={{ height: `${virtualItem.size}px`, transform: `translateY(${virtualItem.start}px)` }}
                    >
                      <SkillRow
                        skill={skill}
                        selected={isSelected}
                        onOpen={handleOpenSkill}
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
                挂到 {currentAgent?.label}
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
            {currentAgent
              ? `${currentAgent.label}：${currentAgent.count} 个包已挂载`
              : "未选择智能体"}
          </span>
          <span className="flex shrink-0 items-center gap-1">
            <span className="size-1.5 rounded-full bg-success" aria-hidden="true" />
            本地数据 · 无网络
          </span>
        </div>
      </aside>
    </TooltipProvider>
  );
}

function valueEmptyHint(view: ViewMode): string {
  return view === "packs"
    ? "当前智能体还没有匹配的包。确认 workspace 的 vault/_packs 中有 SKILL.md。"
    : "当前技能库还没有索引到技能。点击右上角重新扫描，或检查 workspace 配置。";
}
