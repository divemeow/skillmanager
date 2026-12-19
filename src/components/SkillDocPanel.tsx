import { useEffect, useMemo, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  AlertTriangle,
  FileCode2,
  FileText,
  Hash,
  ListTree,
  RefreshCw,
  Search,
  ShieldAlert,
  Wrench,
} from "lucide-react";

import { MarkdownView } from "@/lib/markdown";
import { RISK_META, isRiskLevel } from "@/lib/risk";
import type { Heading } from "@/lib/types";
import { cn, formatChars, formatNumber } from "@/lib/utils";
import { useAppStore } from "@/store/useAppStore";

import { Badge, Button, Input, RiskBadge, Skeleton } from "./ui/primitives";

function scrollToHeading(root: HTMLElement | null, heading: Heading) {
  if (!root) return;
  const elements = Array.from(root.querySelectorAll<HTMLElement>("h1,h2,h3,h4,h5,h6"));
  const target = elements.find((element) => (element.textContent ?? "").trim() === heading.text);
  target?.scrollIntoView({ behavior: "smooth", block: "start" });
}

function DocSkeleton() {
  return (
    <div className="mx-auto w-full max-w-[860px] space-y-4 p-6" role="status" aria-label="正在加载 SKILL.md">
      <div className="rounded-2xl border border-border/80 bg-card p-5">
        <div className="flex items-center gap-3">
          <Skeleton className="size-9 rounded-xl" />
          <div className="flex-1 space-y-2">
            <Skeleton className="h-4 w-1/3" />
            <Skeleton className="h-3 w-2/3" />
          </div>
        </div>
        <div className="mt-4 flex gap-2">
          <Skeleton className="h-5 w-16" />
          <Skeleton className="h-5 w-16" />
          <Skeleton className="h-5 w-28" />
        </div>
      </div>
      <div className="rounded-2xl border border-border/80 bg-card p-6">
        <Skeleton className="h-5 w-1/4" />
        <Skeleton className="mt-4 h-3 w-full" />
        <Skeleton className="mt-2 h-3 w-11/12" />
        <Skeleton className="mt-2 h-3 w-4/5" />
        <Skeleton className="mt-6 h-4 w-1/5" />
        <Skeleton className="mt-3 h-3 w-full" />
        <Skeleton className="mt-2 h-3 w-10/12" />
        <Skeleton className="mt-5 h-24 w-full rounded-xl" />
      </div>
    </div>
  );
}

export default function SkillDocPanel() {
  const detail = useAppStore((s) => s.detail);
  const selectedSkillId = useAppStore((s) => s.selectedSkillId);
  const doc = useAppStore((s) => s.doc);
  const docLoading = useAppStore((s) => s.docLoading);
  const docError = useAppStore((s) => s.docError);
  const selectSkill = useAppStore((s) => s.selectSkill);
  const openExternal = useAppStore((s) => s.openExternal);
  const setActiveTab = useAppStore((s) => s.setActiveTab);

  const [skillQuery, setSkillQuery] = useState("");
  const listRef = useRef<HTMLDivElement>(null);
  const docScrollRef = useRef<HTMLDivElement>(null);
  const docBodyRef = useRef<HTMLDivElement>(null);

  const packSlug = detail?.pack.slug ?? "";
  const allSkills = useMemo(() => detail?.skills ?? [], [detail]);
  const filteredSkills = useMemo(() => {
    const q = skillQuery.trim().toLowerCase();
    if (!q) return allSkills;
    return allSkills.filter((skill) =>
      `${skill.name} ${skill.relDir} ${skill.description} ${skill.mount}`.toLowerCase().includes(q),
    );
  }, [allSkills, skillQuery]);

  useEffect(() => {
    setSkillQuery("");
    listRef.current?.scrollTo({ top: 0 });
    docScrollRef.current?.scrollTo({ top: 0 });
  }, [packSlug]);

  const virtualizer = useVirtualizer({
    count: filteredSkills.length,
    getScrollElement: () => listRef.current,
    estimateSize: () => 58,
    initialRect: { width: 248, height: 720 },
    overscan: 8,
    getItemKey: (index) => filteredSkills[index]?.id ?? index,
  });

  return (
    <div className="grid h-full min-h-0 grid-cols-[248px_minmax(0,1fr)]">
      <div className="flex min-h-0 flex-col border-r border-border/75 bg-sidebar/45">
        <div className="border-b border-border/70 px-3 py-2.5">
          <div className="mb-2 flex items-center gap-2">
            <ListTree className="size-3.5 text-primary" aria-hidden="true" />
            <span className="text-xs font-semibold">选择子技能</span>
            <span className="ml-auto font-tabular text-[11px] text-muted-foreground">
              {filteredSkills.length === allSkills.length
                ? formatNumber(allSkills.length)
                : `${formatNumber(filteredSkills.length)} / ${formatNumber(allSkills.length)}`}
            </span>
          </div>
          <div className="relative">
            <Search
              className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground"
              aria-hidden="true"
            />
            <Input
              value={skillQuery}
              onChange={(event) => setSkillQuery(event.target.value)}
              placeholder="筛选子技能…"
              aria-label="筛选当前包内的子技能"
              className="h-7 pl-8 text-xs"
              spellCheck={false}
            />
          </div>
        </div>

        <div ref={listRef} className="min-h-0 flex-1 overflow-y-auto p-2 [scrollbar-gutter:stable]">
          {filteredSkills.length === 0 ? (
            <div className="px-2 py-8 text-center text-xs leading-relaxed text-muted-foreground">
              {allSkills.length === 0 ? "该包内没有索引到 SKILL.md。" : "没有匹配的子技能。"}
            </div>
          ) : (
            <div className="relative w-full" style={{ height: `${virtualizer.getTotalSize()}px` }}>
              {virtualizer.getVirtualItems().map((virtualItem) => {
                const skill = filteredSkills[virtualItem.index];
                if (!skill) return null;
                const selected = skill.id === selectedSkillId;
                const meta = RISK_META[isRiskLevel(skill.riskLevel) ? skill.riskLevel : "none"];
                return (
                  <div
                    key={skill.id}
                    className="absolute left-0 top-0 w-full px-0.5 pb-1"
                    style={{
                      height: `${virtualItem.size}px`,
                      transform: `translateY(${virtualItem.start}px)`,
                    }}
                  >
                    <button
                      type="button"
                      onClick={() => void selectSkill(skill.id)}
                      title={skill.description}
                      className={cn(
                        "flex h-[50px] w-full flex-col justify-center rounded-lg border px-2.5 py-1.5 text-left outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring/60",
                        selected
                          ? "border-primary/40 bg-accent text-accent-foreground shadow-sm"
                          : "border-transparent text-foreground hover:border-border/80 hover:bg-card",
                      )}
                    >
                      <div className="flex min-w-0 items-center gap-1.5">
                        <FileText
                          className={cn("size-3.5 shrink-0", selected ? "text-primary" : "text-muted-foreground")}
                          aria-hidden="true"
                        />
                        <span className="min-w-0 flex-1 truncate text-[12.5px] font-medium">
                          {skill.name}
                        </span>
                        {skill.riskLevel !== "none" && (
                          <span
                            className={cn("size-1.5 shrink-0 rounded-full", meta.dot)}
                            title={meta.label}
                            aria-label={meta.label}
                          />
                        )}
                      </div>
                      <div
                        className={cn(
                          "mt-0.5 truncate pl-5 font-mono text-[10px]",
                          selected ? "text-accent-foreground/70" : "text-muted-foreground",
                        )}
                      >
                        {skill.relDir === "." ? "./" : skill.relDir}
                      </div>
                    </button>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>

      <div className="min-h-0 overflow-hidden bg-background/40">
        {!selectedSkillId ? (
          <div className="grid h-full place-items-center p-8 text-center">
            <div>
              <FileCode2 className="mx-auto size-8 text-muted-foreground/50" aria-hidden="true" />
              <div className="mt-3 text-sm font-medium">这个包还没有可展示的 SKILL.md</div>
              <div className="mt-1 text-xs text-muted-foreground">
                先执行一次扫描，或在 workspace 的 vault/_packs 中确认技能文件。
              </div>
            </div>
          </div>
        ) : docLoading && (!doc || doc.id !== selectedSkillId) ? (
          <div className="h-full overflow-y-auto">
            <DocSkeleton />
          </div>
        ) : docError ? (
          <div className="grid h-full place-items-center p-8">
            <div className="max-w-sm rounded-2xl border border-destructive/25 bg-risk-high-bg p-5 text-center">
              <AlertTriangle className="mx-auto size-6 text-risk-high" aria-hidden="true" />
              <div className="mt-2 text-sm font-semibold">SKILL.md 加载失败</div>
              <div className="mt-1 break-words text-xs text-muted-foreground">{docError}</div>
              <Button
                variant="outline"
                size="sm"
                className="mt-3"
                onClick={() => void selectSkill(selectedSkillId)}
              >
                <RefreshCw className="size-3.5" aria-hidden="true" />
                重试
              </Button>
            </div>
          </div>
        ) : doc ? (
          <div ref={docScrollRef} className="h-full overflow-y-auto [scrollbar-gutter:stable]">
            <div className="mx-auto w-full max-w-[880px] space-y-4 px-6 py-5 pb-10">
              {doc.truncated && (
                <div className="flex items-start gap-2 rounded-xl border border-warning/30 bg-warning-bg px-3.5 py-2.5 text-xs leading-relaxed text-warning">
                  <AlertTriangle className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
                  该 SKILL.md 正文超过 256,000 字符，数据库与检索仅保留前部内容；完整内容可通过挂载目录直接查看。
                </div>
              )}

              <section className="rounded-2xl border border-border/85 bg-card p-5 shadow-sm">
                <div className="flex items-start gap-3">
                  <div className="grid size-10 shrink-0 place-items-center rounded-xl bg-accent text-accent-foreground">
                    <FileText className="size-5" aria-hidden="true" />
                  </div>
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <h2 className="min-w-0 break-all text-[17px] font-semibold tracking-tight">
                        {doc.frontmatter.name || doc.name}
                      </h2>
                      <RiskBadge level={doc.riskLevel} />
                    </div>
                    <p className="mt-1 whitespace-pre-wrap text-[12.5px] leading-relaxed text-muted-foreground">
                      {doc.frontmatter.description || "（frontmatter 中没有 description）"}
                    </p>
                  </div>
                  <div className="hidden shrink-0 flex-col items-end gap-1 text-right font-mono text-[10.5px] text-muted-foreground sm:flex">
                    <span>{formatChars(doc.chars)}</span>
                    <span>{formatNumber(doc.files)} 个文件</span>
                    <span title={`内容摘要 ${doc.hash}`}>#{doc.hash}</span>
                  </div>
                </div>

                <div className="mt-4 flex flex-wrap items-center gap-1.5">
                  {doc.frontmatter.version && (
                    <Badge tone="outline" className="font-mono">
                      v{doc.frontmatter.version.replace(/^v/i, "")}
                    </Badge>
                  )}
                  {doc.frontmatter.license && <Badge tone="outline">{doc.frontmatter.license}</Badge>}
                  {doc.frontmatter.allowedTools && (
                    <Badge tone="primary" className="max-w-full gap-1 font-mono" title="frontmatter allowed-tools">
                      <Wrench className="size-2.5 shrink-0" aria-hidden="true" />
                      <span className="truncate">{doc.frontmatter.allowedTools}</span>
                    </Badge>
                  )}
                  <Badge tone="neutral" className="font-mono">
                    <Hash className="size-2.5" aria-hidden="true" />
                    {doc.mount}
                  </Badge>
                </div>

                {doc.findings.length > 0 && (
                  <button
                    type="button"
                    onClick={() => void setActiveTab("security")}
                    className="mt-4 flex w-full items-center gap-2 rounded-xl border border-risk-medium/25 bg-risk-medium-bg px-3 py-2 text-left text-xs text-risk-medium outline-none transition hover:brightness-[0.98] focus-visible:ring-2 focus-visible:ring-ring"
                  >
                    <ShieldAlert className="size-3.5 shrink-0" aria-hidden="true" />
                    该技能的 SKILL.md 命中 {doc.findings.length} 条启发式审计发现，点击查看「脚本与审计」。
                  </button>
                )}
              </section>

              {doc.headings.length > 0 && (
                <section className="rounded-2xl border border-border/85 bg-card px-5 py-4 shadow-sm">
                  <div className="mb-2.5 flex items-center gap-2">
                    <ListTree className="size-3.5 text-primary" aria-hidden="true" />
                    <span className="text-xs font-semibold">文档结构</span>
                    <span className="font-tabular text-[11px] text-muted-foreground">
                      {doc.headings.length} 个标题
                    </span>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {doc.headings.slice(0, 24).map((heading, index) => (
                      <button
                        key={`${heading.text}-${index}`}
                        type="button"
                        onClick={() => scrollToHeading(docBodyRef.current, heading)}
                        className={cn(
                          "inline-flex max-w-full items-center gap-1 rounded-md border border-border/70 bg-background/60 px-2 py-1 text-left text-[11.5px] text-foreground/85 outline-none transition hover:border-primary/40 hover:bg-accent hover:text-accent-foreground focus-visible:ring-2 focus-visible:ring-ring/60",
                          heading.level === 1 && "font-semibold",
                        )}
                        title={`H${heading.level} · 点击跳转`}
                      >
                        <span className="shrink-0 font-mono text-[9.5px] text-muted-foreground">
                          H{heading.level}
                        </span>
                        <span className="truncate">{heading.text}</span>
                      </button>
                    ))}
                    {doc.headings.length > 24 && (
                      <span className="inline-flex items-center px-1 text-[11px] text-muted-foreground">
                        另 {doc.headings.length - 24} 个…
                      </span>
                    )}
                  </div>
                </section>
              )}

              <section className="rounded-2xl border border-border/85 bg-card px-6 py-5 shadow-sm">
                <div className="mb-1 flex items-center justify-between border-b border-border/60 pb-3">
                  <div className="flex items-center gap-2">
                    <FileCode2 className="size-4 text-primary" aria-hidden="true" />
                    <span className="text-[13px] font-semibold">SKILL.md</span>
                    <span className="font-mono text-[10.5px] text-muted-foreground">
                      {doc.relDir === "." ? "SKILL.md" : `${doc.relDir}/SKILL.md`}
                    </span>
                  </div>
                  <span className="rounded-md bg-muted px-1.5 py-0.5 text-[10.5px] font-medium text-muted-foreground">
                    安全渲染 · 不执行脚本
                  </span>
                </div>
                <div ref={docBodyRef} className="selectable pt-2">
                  {doc.body.trim() ? (
                    <MarkdownView source={doc.body} onOpenExternal={openExternal} />
                  ) : (
                    <div className="py-8 text-center text-xs italic text-muted-foreground">
                      SKILL.md 正文为空。
                    </div>
                  )}
                </div>
              </section>
            </div>
          </div>
        ) : (
          <div className="h-full" />
        )}
      </div>
    </div>
  );
}
