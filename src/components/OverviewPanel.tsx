import { useEffect, useState } from "react";
import {
  Bot,
  ExternalLink,
  FolderOpen,
  Info,
  Layers,
  Link2,
  Pencil,
  Plus,
  Save,
  Sparkles,
  X,
} from "lucide-react";

import { pendingKey, useAppStore } from "@/store/useAppStore";
import { cn, formatChars, formatNumber } from "@/lib/utils";

import {
  Badge,
  Button,
  RiskBadge,
  Spinner,
  Switch,
  Textarea,
  Tip,
} from "./ui/primitives";

const SOURCE_TEXT: Record<string, string> = {
  "ai-official": "AI 阅读官方项目后总结",
  manual: "用户手动填写",
};

function MetaItem({
  label,
  children,
  className,
}: {
  label: string;
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <div className={cn("min-w-0 rounded-lg bg-muted/45 px-3 py-2.5", className)}>
      <div className="text-[10.5px] font-medium uppercase tracking-wider text-muted-foreground">
        {label}
      </div>
      <div className="mt-1 min-w-0 text-[13px] font-medium text-foreground">{children}</div>
    </div>
  );
}

export function OverviewPanel() {
  const detail = useAppStore((s) => s.detail);
  const agentId = useAppStore((s) => s.agentId);
  const agents = useAppStore((s) => s.agents);
  const pending = useAppStore((s) => s.pending);
  const updateSummary = useAppStore((s) => s.updateSummary);
  const togglePack = useAppStore((s) => s.togglePack);
  const selectPack = useAppStore((s) => s.selectPack);
  const openExternal = useAppStore((s) => s.openExternal);

  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");

  const pack = detail?.pack;
  const packSlug = pack?.slug ?? "";

  useEffect(() => {
    setEditing(false);
    setDraft(pack?.summary ?? "");
  }, [packSlug, pack?.summary]);

  if (!detail || !pack) return null;

  const summaryPending = Boolean(pending[pendingKey("summary", pack.slug)]);
  const draftLength = draft.trim().length;
  const tooLong = draftLength > 2000;
  const unchanged = draft.trim() === pack.summary.trim();
  const currentAgent = agents.find((a) => a.id === agentId);
  const sourceLabel =
    SOURCE_TEXT[pack.summarySource] ??
    (pack.summarySource ? pack.summarySource : "尚未填写来源");

  const saveSummary = async () => {
    if (tooLong || unchanged) return;
    const ok = await updateSummary(draft.trim());
    if (ok) setEditing(false);
  };

  return (
    <div className="h-full overflow-y-auto px-6 py-5">
      <div className="mx-auto w-full max-w-[1040px] space-y-4 pb-8">
        {pack.kind === "companion" && (
          <div className="flex items-start gap-2.5 rounded-xl border border-primary/25 bg-accent/45 px-4 py-3 text-[12.5px] leading-relaxed text-accent-foreground">
            <Layers className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
            <span>
              <strong className="font-semibold">组合技能：</strong>
              这是一组互为依赖的底层技能，由主 skill 自动带出，通常不需要单独挂载；手动挂载也只影响对应的主流程。
            </span>
          </div>
        )}

        <section className="rounded-2xl border border-border/85 bg-card p-5 shadow-sm">
          <div className="flex items-center gap-2">
            <Sparkles className="size-4 text-primary" aria-hidden="true" />
            <h2 className="text-[13.5px] font-semibold tracking-tight">中文概述</h2>
            <Badge tone={pack.summarySource === "manual" ? "primary" : "neutral"} className="ml-1">
              {pack.summarySource === "manual" ? "手动填写" : pack.summarySource === "ai-official" ? "AI 总结" : "未标注"}
            </Badge>
            <span className="ml-auto text-[11px] text-muted-foreground">{sourceLabel}</span>
            {!editing && (
              <Button
                variant="outline"
                size="sm"
                onClick={() => {
                  setDraft(pack.summary);
                  setEditing(true);
                }}
              >
                <Pencil className="size-3.5" aria-hidden="true" />
                编辑概述
              </Button>
            )}
          </div>

          {editing ? (
            <div className="mt-3">
              <Textarea
                value={draft}
                onChange={(event) => setDraft(event.target.value)}
                rows={5}
                aria-label="编辑中文概述"
                placeholder="用 150–250 字概括这个技能包解决什么问题、什么时候使用…"
                className={cn(tooLong && "border-destructive focus-visible:border-destructive")}
                autoFocus
              />
              <div className="mt-2 flex items-center gap-2">
                <span
                  className={cn(
                    "font-tabular text-[11px]",
                    tooLong ? "font-semibold text-destructive" : "text-muted-foreground",
                  )}
                >
                  {draftLength} / 2000
                </span>
                <span className="text-[11px] text-muted-foreground">
                  保存后来源记为「用户手动填写」，仅写入本地数据库。
                </span>
                <div className="ml-auto flex items-center gap-2">
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={summaryPending}
                    onClick={() => {
                      setDraft(pack.summary);
                      setEditing(false);
                    }}
                  >
                    <X className="size-3.5" aria-hidden="true" />
                    取消
                  </Button>
                  <Button
                    size="sm"
                    loading={summaryPending}
                    disabled={tooLong || unchanged}
                    onClick={() => void saveSummary()}
                  >
                    <Save className="size-3.5" aria-hidden="true" />
                    保存概述
                  </Button>
                </div>
              </div>
            </div>
          ) : pack.summary ? (
            <p className="mt-3 whitespace-pre-wrap text-[13.5px] leading-[1.85] text-foreground/90 selectable">
              {pack.summary}
            </p>
          ) : (
            <p className="mt-3 text-[13px] italic text-muted-foreground">
              还没有中文概述。点击「编辑概述」补充，方便在列表中快速识别这个包。
            </p>
          )}

          {pack.description && pack.description !== pack.summary && (
            <div className="mt-4 flex items-start gap-2 rounded-xl bg-muted/45 px-3.5 py-2.5 text-xs leading-relaxed text-muted-foreground">
              <Info className="mt-0.5 size-3.5 shrink-0 text-primary/75" aria-hidden="true" />
              <span>
                <span className="font-medium text-foreground/80">官方定位：</span>
                {pack.description}
              </span>
            </div>
          )}
        </section>

        <section className="rounded-2xl border border-border/85 bg-card p-5 shadow-sm">
          <div className="mb-3 flex items-center gap-2">
            <Layers className="size-4 text-primary" aria-hidden="true" />
            <h2 className="text-[13.5px] font-semibold tracking-tight">元数据</h2>
            <RiskBadge level={pack.riskLevel} className="ml-1" />
            {pack.url && (
              <Button
                variant="outline"
                size="sm"
                className="ml-auto"
                onClick={() => openExternal(pack.url)}
              >
                <ExternalLink className="size-3.5" aria-hidden="true" />
                打开官方仓库
              </Button>
            )}
          </div>
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-4">
            <MetaItem label="版本">
              <span className="block truncate font-mono text-xs" title={pack.version || "未标注"}>
                {pack.version || "未标注"}
              </span>
            </MetaItem>
            <MetaItem label="许可协议">
              <span className="block truncate" title={pack.license || "未标注"}>
                {pack.license || "未标注"}
              </span>
            </MetaItem>
            <MetaItem label="分类">
              <span className="block truncate">{pack.category}</span>
            </MetaItem>
            <MetaItem label="包类型">
              {pack.kind === "companion" ? "组合技能" : "技能包"}
            </MetaItem>
            <MetaItem label="子技能">
              <span className="font-tabular">{formatNumber(pack.skillCount)} 个</span>
            </MetaItem>
            <MetaItem label="文件总数">
              <span className="font-tabular">{formatNumber(pack.fileCount)} 个</span>
            </MetaItem>
            <MetaItem label="文档体量">
              <span className="font-tabular">{formatChars(pack.charCount)}</span>
            </MetaItem>
            <MetaItem label="风险评分">
              <span className="flex items-baseline gap-1 font-tabular">
                {pack.riskScore}
                <span className="text-[11px] font-normal text-muted-foreground">/ 100</span>
              </span>
            </MetaItem>
            <MetaItem label="来源仓库" className="col-span-2">
              <span className="block truncate font-mono text-xs" title={pack.repo || "本地包"}>
                {pack.repo || "本地包（未登记远端）"}
              </span>
            </MetaItem>
            <MetaItem label="最近扫描" className="col-span-2">
              <span className="block truncate font-tabular text-xs text-muted-foreground">
                {pack.scannedAt ?? "尚未扫描"}
                {pack.avail ? ` · ${pack.avail}` : ""}
              </span>
            </MetaItem>
          </div>
        </section>

        <section className="rounded-2xl border border-border/85 bg-card p-5 shadow-sm">
          <div className="mb-1 flex items-center gap-2">
            <Bot className="size-4 text-primary" aria-hidden="true" />
            <h2 className="text-[13.5px] font-semibold tracking-tight">挂载到智能体</h2>
            <span className="ml-auto text-[11px] text-muted-foreground">
              当前目标：{currentAgent?.label ?? "—"}
            </span>
          </div>
          <p className="mb-3 text-xs leading-relaxed text-muted-foreground">
            每个智能体各自独立：开启只在该目标目录下创建指向库内技能目录的联接，撤下只移除联接，技能文件本体永不移动或删除。
          </p>
          <div className="grid gap-2 sm:grid-cols-2">
            {detail.agents.map((agent) => {
              const isCurrent = agent.id === agentId;
              const key = pendingKey("toggle", pack.slug, agent.id);
              const busy = Boolean(pending[key]);
              return (
                <div
                  key={agent.id}
                  className={cn(
                    "flex items-center gap-3 rounded-xl border px-3 py-2.5 transition-colors",
                    isCurrent ? "border-primary/35 bg-accent/30" : "border-border/75 bg-background/35",
                  )}
                >
                  <div
                    className={cn(
                      "grid size-8 shrink-0 place-items-center rounded-lg text-[12px] font-semibold",
                      agent.enabled
                        ? "bg-primary text-primary-foreground"
                        : "bg-muted text-muted-foreground",
                    )}
                    aria-hidden="true"
                  >
                    {agent.label.slice(0, 1).toUpperCase()}
                  </div>
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-1.5">
                      <span className="truncate text-[13px] font-medium">{agent.label}</span>
                      {isCurrent && <Badge tone="primary">当前</Badge>}
                      {!agent.exists && <Badge tone="warning" title="该目标目录尚未创建，首次挂载时会自动创建">目录待创建</Badge>}
                    </div>
                    <Tip label={agent.path} side="bottom">
                      <div className="truncate font-mono text-[10.5px] text-muted-foreground">
                        {agent.path}
                      </div>
                    </Tip>
                  </div>
                  {busy ? (
                    <Spinner className="mr-1 size-4" />
                  ) : (
                    <Switch
                      checked={agent.enabled}
                      onCheckedChange={(checked) => void togglePack(pack.slug, checked, agent.id)}
                      aria-label={`${agent.enabled ? "从" : "挂到"} ${agent.label} ${agent.enabled ? "撤下" : "挂载"} ${pack.name}`}
                    />
                  )}
                </div>
              );
            })}
          </div>
        </section>

        <section className="rounded-2xl border border-border/85 bg-card p-5 shadow-sm">
          <div className="mb-3 flex items-center gap-2">
            <Link2 className="size-4 text-primary" aria-hidden="true" />
            <h2 className="text-[13.5px] font-semibold tracking-tight">技能依赖</h2>
            {detail.dependencies.length > 0 && (
              <Badge className="ml-1 font-tabular">{detail.dependencies.length}</Badge>
            )}
          </div>
          {detail.dependencies.length === 0 ? (
            <div className="flex items-center gap-2 rounded-xl border border-dashed border-border bg-background/35 px-4 py-3 text-xs text-muted-foreground">
              <Link2 className="size-3.5" aria-hidden="true" />
              没有需要额外挂载的包，可独立使用。
            </div>
          ) : (
            <div className="space-y-2">
              {detail.dependencies.map((dep) => {
                const key = pendingKey("toggle", dep.slug, agentId);
                const busy = Boolean(pending[key]);
                return (
                  <div
                    key={`${dep.kind}-${dep.slug}`}
                    className="flex items-center gap-3 rounded-xl border border-border/75 bg-background/35 px-3 py-2.5"
                  >
                    <button
                      type="button"
                      onClick={() => void selectPack(dep.slug)}
                      className="min-w-0 flex-1 text-left outline-none focus-visible:underline"
                    >
                      <div className="flex items-center gap-2">
                        <span className="truncate text-[13px] font-medium text-foreground hover:text-primary">
                          {dep.name}
                        </span>
                        <Badge tone={dep.kind === "hard" ? "primary" : "neutral"}>
                          {dep.kind === "hard" ? "硬依赖" : "软依赖"}
                        </Badge>
                        {dep.enabled && (
                          <Badge tone="success">
                            <span className="size-1.5 rounded-full bg-success" aria-hidden="true" />
                            已启用
                          </Badge>
                        )}
                      </div>
                      <div className="mt-0.5 truncate text-[11.5px] text-muted-foreground" title={dep.reason}>
                        {dep.reason || (dep.kind === "hard" ? "启用本包时会自动一起启用" : "可选搭配，缺省仍可使用")}
                      </div>
                    </button>
                    <Button
                      variant={dep.enabled ? "outline" : "secondary"}
                      size="sm"
                      loading={busy}
                      disabled={dep.enabled}
                      onClick={() => void togglePack(dep.slug, true)}
                    >
                      {!dep.enabled && <Plus className="size-3.5" aria-hidden="true" />}
                      {dep.enabled ? "已启用" : "挂载"}
                    </Button>
                  </div>
                );
              })}
            </div>
          )}
        </section>

        <div className="flex items-center gap-2 px-1 text-[11px] leading-relaxed text-muted-foreground">
          <FolderOpen className="size-3.5 shrink-0" aria-hidden="true" />
          所有路径由 Rust 后端规范化并校验位于 <code className="rounded bg-muted px-1 font-mono">vault/_packs</code> 内；遇到真实目录或外部链接会拒绝覆盖。外部链接仅经系统默认浏览器打开。
        </div>
      </div>
    </div>
  );
}
