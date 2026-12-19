import { Radar, Target } from "lucide-react";

import { cn, formatNumber } from "@/lib/utils";
import { EMPTY_AGENT_IDS, pendingKey, useAppStore } from "@/store/useAppStore";

import { Button, Spinner, Tip, TooltipProvider } from "./ui/primitives";

/**
 * Top strip: workspace summary + read-only probe entry on the left, multi-selectable
 * mount targets (visible agents) on the right. Selection is persisted in prefs.
 */
export function TargetBar() {
  const agents = useAppStore((s) => s.agents);
  const prefs = useAppStore((s) => s.prefs);
  const stats = useAppStore((s) => s.stats);
  const pending = useAppStore((s) => s.pending);
  const setSelectedAgentIds = useAppStore((s) => s.setSelectedAgentIds);
  const openProbe = useAppStore((s) => s.openProbe);
  const openSettings = useAppStore((s) => s.openSettings);

  const visibleIds = prefs?.visibleAgents ?? EMPTY_AGENT_IDS;
  const selectedIds = prefs?.selectedAgents ?? EMPTY_AGENT_IDS;
  const visibleAgents = visibleIds
    .map((id) => agents.find((a) => a.id === id))
    .filter((a): a is NonNullable<typeof a> => Boolean(a));
  const prefsBusy = Boolean(pending[pendingKey("prefs")]);

  const toggle = (agentId: string) => {
    if (selectedIds.includes(agentId)) {
      if (selectedIds.length <= 1) {
        void setSelectedAgentIds([]);
        return;
      }
      void setSelectedAgentIds(selectedIds.filter((id) => id !== agentId));
    } else {
      void setSelectedAgentIds([...selectedIds, agentId]);
    }
  };

  return (
    <TooltipProvider delayDuration={350}>
      <div
        data-testid="target-bar"
        className="flex h-11 shrink-0 items-center gap-2 border-b border-border/75 bg-card/55 px-3 backdrop-blur-sm"
      >
        <div className="flex min-w-0 items-center gap-2">
          <span className="inline-flex shrink-0 items-center gap-1 text-[11px] font-medium text-muted-foreground">
            <Target className="size-3.5 text-primary/80" aria-hidden="true" />
            挂载目标
          </span>
          <span className="hidden truncate text-[11px] text-muted-foreground/80 lg:inline">
            {formatNumber(stats.mountedSelected)} / {formatNumber(stats.skills)} 个技能已挂载到全部所选目标
          </span>
        </div>

        <Button
          variant="outline"
          size="sm"
          className="h-7 shrink-0 gap-1.5 px-2 text-[11.5px]"
          onClick={() => void openProbe()}
        >
          <Radar className="size-3.5 text-primary" aria-hidden="true" />
          探查内置技能
        </Button>

        <div className="flex-1" />

        <div
          className="flex min-w-0 items-center justify-end gap-1.5 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
          role="group"
          aria-label="选择挂载目标（可多选）"
        >
          {visibleAgents.length === 0 && (
            <button
              type="button"
              onClick={() => void openSettings()}
              className="text-[11px] text-muted-foreground underline-offset-2 hover:text-foreground hover:underline"
            >
              尚无可显示的智能体，去设置
            </button>
          )}
          {visibleAgents.map((agent) => {
            const active = selectedIds.includes(agent.id);
            return (
              <Tip
                key={agent.id}
                side="bottom"
                label={
                  <span className="block whitespace-pre-line">
                    {`${agent.label}${agent.exists ? "" : "（目录尚未创建，首次挂载时自动创建）"}\n${agent.path}\n点击${active ? "取消选择" : "选中"}挂载目标`}
                  </span>
                }
              >
                <button
                  type="button"
                  aria-pressed={active}
                  aria-label={`挂载目标 ${agent.label}${active ? "（已选中）" : ""}`}
                  onClick={() => toggle(agent.id)}
                  disabled={prefsBusy}
                  className={cn(
                    "inline-flex h-7 shrink-0 items-center gap-1.5 rounded-full border px-2.5 text-[11.5px] font-medium outline-none transition focus-visible:ring-2 focus-visible:ring-ring/60 disabled:opacity-60",
                    active
                      ? "border-primary/55 bg-primary text-primary-foreground shadow-sm"
                      : "border-border/80 bg-card text-muted-foreground hover:border-input hover:text-foreground",
                  )}
                >
                  <span
                    className={cn(
                      "size-1.5 shrink-0 rounded-full",
                      agent.exists
                        ? active
                          ? "bg-primary-foreground"
                          : "bg-success"
                        : active
                          ? "border border-primary-foreground/70"
                          : "border border-muted-foreground/60",
                    )}
                    aria-hidden="true"
                  />
                  <span className="whitespace-nowrap">{agent.label}</span>
                  <span
                    className={cn(
                      "rounded-full px-1.5 py-px font-tabular text-[10px] leading-none",
                      active
                        ? "bg-primary-foreground/15 text-primary-foreground"
                        : "bg-muted text-muted-foreground",
                    )}
                  >
                    {agent.count}
                  </span>
                </button>
              </Tip>
            );
          })}
          {prefsBusy && <Spinner className="size-3.5" />}
        </div>
      </div>
    </TooltipProvider>
  );
}
