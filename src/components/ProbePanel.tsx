import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  FileText,
  Lock,
  Radar,
  RefreshCw,
  Search,
} from "lucide-react";

import { api } from "@/lib/api";
import { MarkdownView } from "@/lib/markdown";
import type { ProbeSkillDocument, ProbedSkill } from "@/lib/types";
import { cn, formatNumber } from "@/lib/utils";
import { useAppStore } from "@/store/useAppStore";

import { Badge, Button, Dialog, DialogContent, Input, Spinner } from "./ui/primitives";

const KIND_LABEL: Record<string, string> = {
  builtin: "内置",
  plugin: "插件",
  existing: "已有",
  managed: "已挂载",
};

const KIND_TONE: Record<string, "primary" | "success" | "warning" | "neutral"> = {
  builtin: "primary",
  plugin: "success",
  existing: "warning",
  managed: "neutral",
};

export default function ProbePanel() {
  const open = useAppStore((s) => s.probeOpen);
  const probes = useAppStore((s) => s.probes);
  const loading = useAppStore((s) => s.probesLoading);
  const error = useAppStore((s) => s.probesError);
  const closeProbe = useAppStore((s) => s.closeProbe);
  const loadProbes = useAppStore((s) => s.loadProbes);
  const openExternal = useAppStore((s) => s.openExternal);

  const [activeAgentId, setActiveAgentId] = useState("");
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState<ProbedSkill | null>(null);
  const [doc, setDoc] = useState<ProbeSkillDocument | null>(null);
  const [docLoading, setDocLoading] = useState(false);
  const [docError, setDocError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setSelected(null);
    setDoc(null);
    setDocError(null);
    setQuery("");
  }, [open]);

  useEffect(() => {
    if (!probes || probes.length === 0) return;
    if (!activeAgentId || !probes.some((p) => p.agentId === activeAgentId)) {
      const preferred = probes.find((p) => p.skills.length > 0) ?? probes[0];
      setActiveAgentId(preferred.agentId);
    }
  }, [probes, activeAgentId]);

  const activeProbe = probes?.find((p) => p.agentId === activeAgentId) ?? null;
  const filteredSkills = useMemo(() => {
    const skills = activeProbe?.skills ?? [];
    const q = query.trim().toLowerCase();
    if (!q) return skills;
    return skills.filter((skill) =>
      `${skill.name} ${skill.description} ${skill.path} ${skill.kind}`.toLowerCase().includes(q),
    );
  }, [activeProbe, query]);

  if (!open) return null;

  const selectSkill = async (skill: ProbedSkill) => {
    if (!activeProbe) return;
    setSelected(skill);
    setDoc(null);
    setDocError(null);
    if (skill.kind === "managed") return;
    setDocLoading(true);
    try {
      const result = await api.getProbedSkillDocument({
        agentId: activeProbe.agentId,
        path: skill.path,
      });
      setDoc(result);
    } catch (err) {
      setDocError(err instanceof Error ? err.message : typeof err === "string" ? err : "读取失败");
    } finally {
      setDocLoading(false);
    }
  };

  return (
    <Dialog open onOpenChange={(next) => !next && closeProbe()}>
      <DialogContent
        className="w-[min(96vw,1060px)]"
        title={
          <span className="flex items-center gap-2">
            <span className="grid size-7 place-items-center rounded-lg bg-accent text-accent-foreground">
              <Radar className="size-4" aria-hidden="true" />
            </span>
            探查内置与已有技能（只读）
          </span>
        }
        description="只读查看各智能体内置（如 Codex 的 .system）、插件缓存与已有目录中的技能；不提供任何修改、删除或重命名入口。"
      >
        <div className="grid h-[62vh] min-h-[380px] grid-cols-[330px_minmax(0,1fr)] overflow-hidden rounded-xl border border-border/80">
          <div className="flex min-h-0 flex-col border-r border-border/75 bg-sidebar/45">
            <div className="space-y-2 border-b border-border/70 p-2.5">
              <div className="flex items-center gap-1.5 overflow-x-auto pb-0.5 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
                {(probes ?? []).map((probe) => {
                  const active = probe.agentId === activeAgentId;
                  return (
                    <button
                      key={probe.agentId}
                      type="button"
                      aria-pressed={active}
                      onClick={() => {
                        setActiveAgentId(probe.agentId);
                        setSelected(null);
                        setDoc(null);
                        setDocError(null);
                      }}
                      className={cn(
                        "inline-flex h-7 shrink-0 items-center gap-1 rounded-full border px-2.5 text-[11.5px] font-medium outline-none transition focus-visible:ring-2 focus-visible:ring-ring/60",
                        active
                          ? "border-primary/50 bg-primary text-primary-foreground"
                          : "border-border/80 bg-card text-muted-foreground hover:text-foreground",
                      )}
                    >
                      {probe.label}
                      <span
                        className={cn(
                          "rounded-full px-1 font-tabular text-[10px]",
                          active ? "bg-primary-foreground/15" : "bg-muted",
                        )}
                      >
                        {probe.skills.length}
                      </span>
                    </button>
                  );
                })}
                <Button
                  variant="ghost"
                  size="iconSm"
                  aria-label="重新探查"
                  className="ml-auto shrink-0"
                  disabled={loading}
                  onClick={() => void loadProbes()}
                >
                  <RefreshCw className={cn("size-3.5", loading && "animate-spin")} aria-hidden="true" />
                </Button>
              </div>
              <div className="relative">
                <Search
                  className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground"
                  aria-hidden="true"
                />
                <Input
                  value={query}
                  onChange={(event) => setQuery(event.target.value)}
                  placeholder="搜索名称、描述或路径…"
                  aria-label="搜索探查到的技能"
                  className="h-7 pl-8 text-xs"
                  spellCheck={false}
                />
              </div>
            </div>

            <div className="min-h-0 flex-1 overflow-y-auto p-2 [scrollbar-gutter:stable]">
              {loading && !probes ? (
                <div className="flex items-center justify-center gap-2 py-10 text-xs text-muted-foreground">
                  <Spinner className="size-4" /> 正在只读探查…
                </div>
              ) : error ? (
                <div className="rounded-lg border border-destructive/25 bg-risk-high-bg p-3 text-xs text-risk-high">
                  {error}
                </div>
              ) : !activeProbe ? (
                <div className="py-10 text-center text-xs text-muted-foreground">没有可用的智能体目标。</div>
              ) : filteredSkills.length === 0 ? (
                <div className="px-2 py-10 text-center text-xs leading-relaxed text-muted-foreground">
                  {activeProbe.skills.length === 0
                    ? activeProbe.exists
                      ? "该目标目录下没有探查到内置、插件或已有技能。"
                      : "该目标目录尚未创建。"
                    : "没有匹配的技能。"}
                </div>
              ) : (
                <div className="space-y-1">
                  {filteredSkills.map((skill) => {
                    const isSelected =
                      selected?.kind === skill.kind &&
                      selected?.path === skill.path &&
                      selected?.name === skill.name;
                    return (
                      <button
                        key={`${skill.kind}-${skill.key}`}
                        type="button"
                        onClick={() => void selectSkill(skill)}
                        className={cn(
                          "flex w-full flex-col rounded-lg border px-2.5 py-2 text-left outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring/60",
                          isSelected
                            ? "border-primary/40 bg-accent text-accent-foreground shadow-sm"
                            : "border-transparent hover:border-border/80 hover:bg-card",
                        )}
                      >
                        <div className="flex min-w-0 items-center gap-1.5">
                          <FileText className="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
                          <span className="min-w-0 flex-1 truncate text-[12.5px] font-medium">{skill.name}</span>
                          <Badge tone={KIND_TONE[skill.kind] ?? "neutral"} className="h-[18px] px-1.5 text-[10px]">
                            {KIND_LABEL[skill.kind] ?? skill.kind}
                          </Badge>
                        </div>
                        {skill.description && (
                          <span className="mt-0.5 line-clamp-1 text-[11px] text-muted-foreground">
                            {skill.description}
                          </span>
                        )}
                        <span className="mt-0.5 truncate font-mono text-[10px] text-muted-foreground/75" title={skill.path}>
                          {skill.path}
                        </span>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
            {activeProbe?.truncated && (
              <div className="border-t border-border/70 px-2.5 py-1.5 text-[10.5px] text-warning">
                该目标探查结果超过上限，仅展示前 {formatNumber(activeProbe.skills.length)} 条。
              </div>
            )}
          </div>

          <div className="flex min-h-0 flex-col bg-background/40">
            {!selected ? (
              <div className="grid h-full place-items-center p-8 text-center">
                <div className="max-w-sm">
                  <Lock className="mx-auto size-7 text-muted-foreground/50" aria-hidden="true" />
                  <div className="mt-3 text-[13px] font-medium">只读探查</div>
                  <div className="mt-1 text-xs leading-relaxed text-muted-foreground">
                    从左侧选择一个内置、插件或已有技能，查看其 SKILL.md。这里看到的全部内容都直接来自磁盘上的已有文件，SkillManager 不会修改它们。
                  </div>
                </div>
              </div>
            ) : selected.kind === "managed" ? (
              <div className="grid h-full place-items-center p-8 text-center">
                <div className="max-w-sm rounded-xl border border-dashed border-border bg-card/60 p-5">
                  <Lock className="mx-auto size-6 text-muted-foreground/60" aria-hidden="true" />
                  <div className="mt-2 text-[13px] font-semibold">{selected.name} 由 SkillManager 挂载</div>
                  <div className="mt-1 text-xs leading-relaxed text-muted-foreground">
                    这是本软件创建的目录联接，指向 <code className="rounded bg-muted px-1 font-mono">vault/_packs/{selected.packSlug ?? "…"}</code>。
                    请关闭本窗口后从左侧技能库中查看详情与文档。
                  </div>
                  <div className="mt-2 break-all font-mono text-[10.5px] text-muted-foreground/80">{selected.path}</div>
                </div>
              </div>
            ) : docLoading ? (
              <div className="flex h-full items-center justify-center gap-2 text-xs text-muted-foreground">
                <Spinner className="size-4" /> 正在读取 SKILL.md…
              </div>
            ) : docError ? (
              <div className="grid h-full place-items-center p-8">
                <div className="max-w-sm rounded-xl border border-destructive/25 bg-risk-high-bg p-4 text-center">
                  <AlertTriangle className="mx-auto size-5 text-risk-high" aria-hidden="true" />
                  <div className="mt-2 text-sm font-semibold">读取失败</div>
                  <div className="mt-1 break-words text-xs text-muted-foreground">{docError}</div>
                </div>
              </div>
            ) : doc ? (
              <div className="min-h-0 flex-1 overflow-y-auto [scrollbar-gutter:stable]">
                <div className="space-y-3 px-5 py-4">
                  <div className="rounded-xl border border-border/80 bg-card p-4">
                    <div className="flex flex-wrap items-center gap-2">
                      <h3 className="min-w-0 break-all text-[16px] font-semibold tracking-tight">{doc.name}</h3>
                      <Badge tone={KIND_TONE[doc.kind] ?? "neutral"}>
                        {KIND_LABEL[doc.kind] ?? doc.kind}
                      </Badge>
                      <Badge tone="outline" className="gap-1">
                        <Lock className="size-2.5" aria-hidden="true" />
                        只读
                      </Badge>
                      {doc.frontmatter.version && (
                        <Badge tone="outline" className="font-mono">
                          v{doc.frontmatter.version.replace(/^v/i, "")}
                        </Badge>
                      )}
                    </div>
                    {doc.frontmatter.description && (
                      <p className="mt-1.5 whitespace-pre-wrap text-[12.5px] leading-relaxed text-muted-foreground">
                        {doc.frontmatter.description}
                      </p>
                    )}
                    <div className="mt-2 break-all font-mono text-[10.5px] text-muted-foreground/80">
                      {doc.skillMdPath}
                    </div>
                    {doc.truncated && (
                      <div className="mt-2 rounded-lg border border-warning/30 bg-warning-bg px-2.5 py-1.5 text-[11px] text-warning">
                        文件超过 1 MiB，仅展示前 1 MiB 内容。
                      </div>
                    )}
                  </div>
                  <div className="selectable rounded-xl border border-border/80 bg-card px-5 py-4">
                    <MarkdownView source={doc.body} onOpenExternal={openExternal} />
                  </div>
                </div>
              </div>
            ) : (
              <div className="h-full" />
            )}
          </div>
        </div>

        <div className="mt-3 flex items-start gap-2 rounded-xl bg-muted/45 px-3.5 py-2.5 text-[11.5px] leading-relaxed text-muted-foreground">
          <Lock className="mt-0.5 size-3.5 shrink-0 text-primary/75" aria-hidden="true" />
          <span>
            探查严格只读：后端只允许读取该智能体目录及其受控的插件/连接器根目录内的 SKILL.md，拒绝越界路径；本应用没有任何修改或删除内置技能的 IPC 命令。
          </span>
        </div>
      </DialogContent>
    </Dialog>
  );
}
