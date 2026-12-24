import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ChevronRight,
  Copy,
  FileCode2,
  FileJson,
  FileText,
  Folder,
  FolderOpen,
  Hash,
  ListTree,
  Pencil,
  RefreshCw,
  Save,
  Search,
  ShieldAlert,
  Wrench,
} from "lucide-react";

import { MarkdownView } from "@/lib/markdown";
import { buildSkillBriefBatchPrompt, buildSkillBriefPrompt } from "@/lib/prompts";
import { RISK_META, isRiskLevel } from "@/lib/risk";
import { commonSkillWrapper, displayRelPath } from "@/lib/skillTree";
import type { Heading, MetadataImportResult, SkillSummary } from "@/lib/types";
import { cn, formatChars, formatNumber } from "@/lib/utils";
import { pendingKey, useAppStore } from "@/store/useAppStore";

import { Badge, Button, Dialog, DialogContent, Input, RiskBadge, Skeleton, Textarea } from "./ui/primitives";

interface TreeNode {
  id: string;
  name: string;
  path: string;
  children: TreeNode[];
  skill?: SkillSummary;
  count: number;
}

function buildTree(skills: SkillSummary[]): TreeNode[] {
  const roots: TreeNode[] = [];
  const wrapper = commonSkillWrapper(skills);
  const findOrCreate = (list: TreeNode[], name: string, path: string): TreeNode => {
    let node = list.find((item) => item.path === path && !item.skill);
    if (!node) {
      node = { id: path, name, path, children: [], count: 0 };
      list.push(node);
    }
    return node;
  };
  for (const skill of skills) {
    const rel = skill.relDir && skill.relDir !== "." ? skill.relDir : "";
    if (!rel) {
      let node = roots.find((item) => item.id === "root-skill");
      if (!node) {
        node = { id: "root-skill", name: "SKILL.md（根）", path: ".", children: [], count: 0 };
        roots.unshift(node);
      }
      node.skill = skill;
      continue;
    }
    const display = displayRelPath(rel, wrapper);
    const segments = display.split("/").filter(Boolean);
    let level = roots;
    let acc = "";
    let current: TreeNode | undefined;
    for (const segment of segments) {
      acc = acc ? `${acc}/${segment}` : segment;
      current = findOrCreate(level, segment, acc);
      level = current.children;
    }
    if (current) current.skill = skill;
  }
  const finalize = (nodes: TreeNode[]): number => {
    nodes.sort((a, b) => {
      const aDir = a.children.length > 0 ? 0 : 1;
      const bDir = b.children.length > 0 ? 0 : 1;
      if (aDir !== bDir) return aDir - bDir;
      return a.name.localeCompare(b.name);
    });
    for (const node of nodes) {
      node.count = (node.skill ? 1 : 0) + finalize(node.children);
    }
    return nodes.reduce((sum, node) => sum + node.count, 0);
  };
  finalize(roots);
  return roots;
}

function collectMatches(nodes: TreeNode[], q: string, matched: Set<string>, ancestors: Set<string>): boolean {
  let hit = false;
  for (const node of nodes) {
    const childHit = collectMatches(node.children, q, matched, ancestors);
    const selfHit = Boolean(
      (node.skill &&
        `${node.skill.name} ${node.skill.relDir} ${node.skill.description} ${node.skill.mount} ${node.skill.summary} ${node.skill.reference}`
          .toLowerCase()
          .includes(q)) ||
        (!node.skill && node.name.toLowerCase().includes(q)),
    );
    if (selfHit) matched.add(node.id);
    if (selfHit || childHit) {
      hit = true;
      ancestors.add(node.id);
      if (node.skill && node.children.length > 0 && childHit) matched.add(node.id);
    }
  }
  return hit;
}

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
  const copyText = useAppStore((s) => s.copyText);
  const updateSkillSummary = useAppStore((s) => s.updateSkillSummary);
  const importSkillSummaries = useAppStore((s) => s.importSkillSummaries);
  const pending = useAppStore((s) => s.pending);

  const [skillQuery, setSkillQuery] = useState("");
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [editingBrief, setEditingBrief] = useState(false);
  const [briefDraft, setBriefDraft] = useState("");
  const [batchOpen, setBatchOpen] = useState(false);
  const [batchJson, setBatchJson] = useState("");
  const [batchResult, setBatchResult] = useState<MetadataImportResult | null>(null);
  const [batchBusy, setBatchBusy] = useState(false);
  const docScrollRef = useRef<HTMLDivElement>(null);
  const docBodyRef = useRef<HTMLDivElement>(null);

  const packSlug = detail?.pack.slug ?? "";
  const allSkills = useMemo(() => detail?.skills ?? [], [detail]);
  const tree = useMemo(() => buildTree(allSkills), [allSkills]);
  const query = skillQuery.trim().toLowerCase();
  const searching = query.length > 0;

  const { matchedIds, ancestorIds } = useMemo(() => {
    const matched = new Set<string>();
    const ancestors = new Set<string>();
    if (searching) collectMatches(tree, query, matched, ancestors);
    return { matchedIds: matched, ancestorIds: ancestors };
  }, [tree, query, searching]);

  useEffect(() => {
    setSkillQuery("");
    setExpanded(new Set());
    setEditingBrief(false);
    setBatchOpen(false);
    docScrollRef.current?.scrollTo({ top: 0 });
  }, [packSlug]);

  useEffect(() => {
    setEditingBrief(false);
    setBriefDraft(doc?.summary ?? "");
  }, [doc?.id, doc?.summary]);

  const briefPending = doc ? Boolean(pending[pendingKey("skillSummary", doc.id)]) : false;
  const referenceMounted = Boolean(detail?.agents.some((agent) => agent.enabled));
  const briefCharCount = [...briefDraft.trim()].length;

  const copyBriefPrompt = async () => {
    if (!detail || !doc) return;
    const skillInfo = detail.skills.find((item) => item.id === doc.id) ?? {
      name: doc.name,
      relDir: doc.relDir,
      description: doc.frontmatter.description,
    };
    await copyText(buildSkillBriefPrompt(detail, skillInfo, doc.body), "已复制 AI 简述提示词");
  };

  const saveBrief = async () => {
    if (!doc || briefPending) return;
    const ok = await updateSkillSummary(doc.id, briefDraft);
    if (ok) setEditingBrief(false);
  };

  const copyAllBriefPrompt = async () => {
    if (!detail) return;
    await copyText(buildSkillBriefBatchPrompt(detail), "已复制全部子技能简述提示词");
  };

  const submitBatchImport = async () => {
    if (!packSlug || !batchJson.trim() || batchBusy) return;
    setBatchBusy(true);
    try {
      const result = await importSkillSummaries(packSlug, batchJson);
      if (result) setBatchResult(result);
    } finally {
      setBatchBusy(false);
    }
  };

  const visibleRows = useMemo(() => {
    const rows: Array<{ node: TreeNode; depth: number }> = [];
    const walk = (nodes: TreeNode[], depth: number) => {
      for (const node of nodes) {
        if (searching && !ancestorIds.has(node.id) && !matchedIds.has(node.id)) continue;
        rows.push({ node, depth });
        const hasChildren = node.children.length > 0;
        if (!hasChildren) continue;
        const open = searching ? ancestorIds.has(node.id) || matchedIds.has(node.id) : expanded.has(node.id);
        if (open) walk(node.children, depth + 1);
      }
    };
    walk(tree, 0);
    return rows;
  }, [tree, expanded, searching, ancestorIds, matchedIds]);

  const toggleFolder = (id: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const matchedCount = searching ? matchedIds.size : 0;

  return (
    <div className="grid h-full min-h-0 grid-cols-[272px_minmax(0,1fr)]">
      <div className="flex min-h-0 flex-col border-r border-border/75 bg-sidebar/45">
        <div className="border-b border-border/70 px-3 py-2.5">
          <div className="mb-1.5 flex items-center gap-2">
            <ListTree className="size-3.5 text-primary" aria-hidden="true" />
            <span className="text-xs font-semibold">子技能目录</span>
            <span className="ml-auto font-tabular text-[11px] text-muted-foreground">
              {searching
                ? `${formatNumber(matchedCount)} / ${formatNumber(allSkills.length)}`
                : formatNumber(allSkills.length)}
            </span>
          </div>
          <div className="mb-2 text-[10.5px] leading-relaxed text-muted-foreground/85">
            按目录层级折叠，默认只显示第一层；点文件夹展开下一层。
          </div>
          <div className="relative">
            <Search
              className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground"
              aria-hidden="true"
            />
            <Input
              value={skillQuery}
              onChange={(event) => setSkillQuery(event.target.value)}
              placeholder="搜索子技能或路径…"
              aria-label="搜索当前技能内的子技能"
              className="h-7 pl-8 text-xs"
              spellCheck={false}
            />
          </div>
          <div className="mt-2 flex items-center gap-1.5">
            <Button
              variant="outline"
              size="sm"
              className="h-7 min-w-0 flex-1 px-2 text-[11px]"
              onClick={() => void copyAllBriefPrompt()}
              title="复制让 AI 为全部子技能写简短中文描述的提示词"
            >
              <Copy className="size-3" aria-hidden="true" />
              复制全部简述提示词
            </Button>
            <Button
              variant="outline"
              size="sm"
              className="h-7 shrink-0 px-2 text-[11px]"
              aria-label="批量导入子技能简述"
              onClick={() => {
                setBatchResult(null);
                setBatchOpen(true);
              }}
            >
              <FileJson className="size-3" aria-hidden="true" />
              批量导入…
            </Button>
          </div>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto p-2 [scrollbar-gutter:stable]">
          {allSkills.length === 0 ? (
            <div className="px-2 py-8 text-center text-xs leading-relaxed text-muted-foreground">
              该技能内没有索引到 SKILL.md。
            </div>
          ) : visibleRows.length === 0 ? (
            <div className="px-2 py-8 text-center text-xs leading-relaxed text-muted-foreground">
              没有匹配的子技能。试试缩短关键词。
            </div>
          ) : (
            <div className="space-y-0.5" role="tree" aria-label="子技能目录树">
              {visibleRows.map(({ node, depth }) => {
                const hasChildren = node.children.length > 0;
                const open = searching
                  ? ancestorIds.has(node.id) || matchedIds.has(node.id)
                  : expanded.has(node.id);
                const skill = node.skill;
                const selected = Boolean(skill && skill.id === selectedSkillId);
                const meta = skill
                  ? RISK_META[isRiskLevel(skill.riskLevel) ? skill.riskLevel : "none"]
                  : null;
                const indent = 6 + depth * 14;
                if (!skill) {
                  return (
                    <button
                      key={node.id}
                      type="button"
                      role="treeitem"
                      aria-expanded={open}
                      onClick={() => toggleFolder(node.id)}
                      style={{ paddingLeft: indent }}
                      title={`${node.path}（${node.count} 个子技能）`}
                      className="flex h-8 w-full items-center gap-1.5 rounded-lg pr-2 text-left text-[12.5px] text-foreground outline-none transition-colors hover:bg-card focus-visible:ring-2 focus-visible:ring-ring/60"
                    >
                      <ChevronRight
                        className={cn(
                          "size-3.5 shrink-0 text-muted-foreground transition-transform",
                          open && "rotate-90",
                        )}
                        aria-hidden="true"
                      />
                      {open ? (
                        <FolderOpen className="size-3.5 shrink-0 text-primary/80" aria-hidden="true" />
                      ) : (
                        <Folder className="size-3.5 shrink-0 text-primary/70" aria-hidden="true" />
                      )}
                      <span className="min-w-0 flex-1 truncate font-medium">{node.name}</span>
                      <span className="shrink-0 rounded bg-muted px-1.5 py-px font-tabular text-[10px] text-muted-foreground">
                        {node.count}
                      </span>
                    </button>
                  );
                }
                return (
                  <div key={`${node.id}-${skill.id}`} className="flex items-start gap-0.5" style={{ paddingLeft: indent }}>
                    {hasChildren ? (
                      <button
                        type="button"
                        aria-label={`${open ? "收起" : "展开"} ${node.name}`}
                        onClick={() => toggleFolder(node.id)}
                        className="mt-1 grid size-5 shrink-0 place-items-center rounded text-muted-foreground outline-none transition hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/60"
                      >
                        <ChevronRight
                          className={cn("size-3.5 transition-transform", open && "rotate-90")}
                          aria-hidden="true"
                        />
                      </button>
                    ) : (
                      <span className="mt-1 size-5 shrink-0" aria-hidden="true" />
                    )}
                    <button
                      type="button"
                      role="treeitem"
                      aria-selected={selected}
                      onClick={() => void selectSkill(skill.id)}
                      title={skill.relDir === "." ? "SKILL.md（根）" : `${skill.relDir}/SKILL.md`}
                      className={cn(
                        "flex min-w-0 flex-1 flex-col gap-0.5 rounded-lg border px-2 py-1.5 text-left outline-none transition-colors focus-visible:ring-2 focus-visible:ring-ring/60",
                        selected
                          ? "border-primary/40 bg-accent text-accent-foreground shadow-sm"
                          : "border-transparent text-foreground hover:border-border/80 hover:bg-card",
                      )}
                    >
                      <span className="flex min-w-0 items-center gap-1.5">
                        <FileText
                          className={cn(
                            "size-3.5 shrink-0",
                            selected ? "text-primary" : "text-muted-foreground",
                          )}
                          aria-hidden="true"
                        />
                        <span className="min-w-0 flex-1 truncate text-[12.5px] font-medium">
                          {skill.name}
                        </span>
                        {hasChildren && (
                          <span className="shrink-0 font-tabular text-[10px] text-muted-foreground">
                            +{node.children.reduce((sum, child) => sum + child.count, 0)}
                          </span>
                        )}
                        {meta && skill.riskLevel !== "none" && (
                          <span
                            className={cn("size-1.5 shrink-0 rounded-full", meta.dot)}
                            title={meta.label}
                            aria-label={meta.label}
                          />
                        )}
                      </span>
                      <span className="flex min-w-0 items-center gap-1 pl-5 text-[10.5px] leading-relaxed text-muted-foreground">
                        <span className="shrink-0 font-mono text-primary/85">/{skill.reference}</span>
                        {skill.summary && (
                          <span className="min-w-0 truncate">· {skill.summary}</span>
                        )}
                      </span>
                    </button>
                    <button
                      type="button"
                      aria-label={`复制引用命令 /${skill.reference}`}
                      title={`复制引用命令 /${skill.reference}`}
                      onClick={() => void copyText(`/${skill.reference}`, `已复制引用命令 /${skill.reference}`)}
                      className="mt-1.5 grid size-6 shrink-0 place-items-center rounded-md text-muted-foreground outline-none transition hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/60"
                    >
                      <Copy className="size-3" aria-hidden="true" />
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
              <div className="mt-3 text-sm font-medium">这个技能还没有可展示的 SKILL.md</div>
              <div className="mt-1 text-xs text-muted-foreground">
                先扫描一次，或确认 workspace 的 vault/_packs 里有这个技能的文件。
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
                  这份 SKILL.md 超过 256,000 字符，数据库和检索只保留前面的内容；完整内容可以在挂载目录里直接查看。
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
                  <Badge tone="neutral" className="max-w-full font-mono">
                    <Hash className="size-2.5 shrink-0" aria-hidden="true" />
                    <span className="truncate">
                      {doc.relDir === "." ? "SKILL.md" : `${doc.relDir}/SKILL.md`}
                    </span>
                  </Badge>
                  {doc.reference && (
                    <span className="inline-flex max-w-full items-center gap-1 rounded-md border border-primary/30 bg-accent/45 px-1.5 py-0.5 font-mono text-[11px] text-accent-foreground">
                      <span className="truncate">引用命令 /{doc.reference}</span>
                      <button
                        type="button"
                        aria-label={`复制引用命令 /${doc.reference}`}
                        title={
                          referenceMounted
                            ? `复制引用命令 /${doc.reference}`
                            : `复制引用命令 /${doc.reference}（挂载后生效）`
                        }
                        onClick={() => void copyText(`/${doc.reference}`, `已复制引用命令 /${doc.reference}`)}
                        className="grid size-4 shrink-0 place-items-center rounded text-accent-foreground/80 outline-none transition hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring/60"
                      >
                        <Copy className="size-3" aria-hidden="true" />
                      </button>
                      {!referenceMounted && (
                        <span className="font-sans text-[10px] text-muted-foreground">挂载后生效</span>
                      )}
                    </span>
                  )}
                </div>

                <div className="mt-4 rounded-xl border border-border/75 bg-background/40 px-3.5 py-2.5">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-xs font-semibold">简要中文描述</span>
                    <span className="text-[10.5px] text-muted-foreground">30–80 字，会显示在左侧子技能列表里</span>
                    <div className="ml-auto flex items-center gap-1.5">
                      <Button
                        variant="outline"
                        size="sm"
                        className="h-6 px-2 text-[11px]"
                        onClick={() => void copyBriefPrompt()}
                        title="复制让 AI 写一段简短中文描述的提示词，粘到任意 AI 后把结果贴回这里"
                      >
                        <Copy className="size-3" aria-hidden="true" />
                        复制 AI 简述提示词
                      </Button>
                      {!editingBrief && (
                        <Button
                          variant="outline"
                          size="sm"
                          className="h-6 px-2 text-[11px]"
                          onClick={() => {
                            setBriefDraft(doc.summary);
                            setEditingBrief(true);
                          }}
                        >
                          <Pencil className="size-3" aria-hidden="true" />
                          {doc.summary ? "编辑" : "填写"}
                        </Button>
                      )}
                    </div>
                  </div>
                  {editingBrief ? (
                    <div className="mt-2 space-y-1.5">
                      <Textarea
                        value={briefDraft}
                        onChange={(event) => setBriefDraft(event.target.value)}
                        rows={2}
                        aria-label={`编辑简要描述 ${doc.name}`}
                        placeholder="用 30–80 字说明这个技能做什么、什么时候用…"
                        className="text-xs leading-relaxed"
                      />
                      <div className="flex items-center gap-1.5 text-[10.5px] text-muted-foreground">
                        <span className={cn("font-tabular", briefCharCount > 200 && "text-risk-high")}>
                          {briefCharCount} / 200
                        </span>
                        <div className="ml-auto flex items-center gap-1.5">
                          <Button
                            variant="outline"
                            size="sm"
                            className="h-6 px-2 text-[11px]"
                            disabled={briefPending}
                            onClick={() => {
                              setBriefDraft(doc.summary);
                              setEditingBrief(false);
                            }}
                          >
                            取消
                          </Button>
                          <Button
                            size="sm"
                            className="h-6 px-2 text-[11px]"
                            loading={briefPending}
                            disabled={briefCharCount > 200}
                            onClick={() => void saveBrief()}
                          >
                            <Save className="size-3" aria-hidden="true" />
                            保存
                          </Button>
                        </div>
                      </div>
                    </div>
                  ) : doc.summary ? (
                    <p className="mt-1.5 text-[12px] leading-relaxed text-foreground/85">{doc.summary}</p>
                  ) : (
                    <p className="mt-1.5 text-[11.5px] leading-relaxed text-muted-foreground">
                      还没有简要描述。可以手动填写，或复制 AI 简述提示词让 AI 生成后粘贴回来。
                    </p>
                  )}
                </div>

                {doc.findings.length > 0 && (
                  <button
                    type="button"
                    onClick={() => void setActiveTab("security")}
                    className="mt-4 flex w-full items-center gap-2 rounded-xl border border-risk-medium/25 bg-risk-medium-bg px-3 py-2 text-left text-xs text-risk-medium outline-none transition hover:brightness-[0.98] focus-visible:ring-2 focus-visible:ring-ring"
                  >
                    <ShieldAlert className="size-3.5 shrink-0" aria-hidden="true" />
                    该子技能的 SKILL.md 命中 {doc.findings.length} 条启发式审计发现，点击查看「脚本与审计」。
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
                  <div className="flex min-w-0 items-center gap-2">
                    <FileCode2 className="size-4 shrink-0 text-primary" aria-hidden="true" />
                    <span className="text-[13px] font-semibold">SKILL.md</span>
                    <span className="truncate font-mono text-[10.5px] text-muted-foreground">
                      {doc.relDir === "." ? "SKILL.md" : `${doc.relDir}/SKILL.md`}
                    </span>
                  </div>
                  <span className="ml-2 shrink-0 rounded-md bg-muted px-1.5 py-0.5 text-[10.5px] font-medium text-muted-foreground">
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

      {batchOpen && (
        <Dialog open onOpenChange={(next) => !next && !batchBusy && setBatchOpen(false)}>
          <DialogContent
            className="w-[min(94vw,640px)]"
            title={
              <span className="flex items-center gap-2">
                <span className="grid size-7 place-items-center rounded-lg bg-accent text-accent-foreground">
                  <ListTree className="size-4" aria-hidden="true" />
                </span>
                批量导入子技能简述
              </span>
            }
            description='粘贴 AI 按「复制全部简述提示词」返回的 JSON：[{"relDir": "…", "summary": "…"}]。按 relDir 精确匹配，未知条目和不合格的内容会单独列出失败原因。'
          >
            <div className="space-y-3">
              <div className="flex flex-wrap items-center gap-2">
                <Button variant="outline" size="sm" onClick={() => void copyAllBriefPrompt()}>
                  <Copy className="size-3.5" aria-hidden="true" />
                  复制全部简述提示词
                </Button>
                <span className="text-[11px] text-muted-foreground">
                  共 {allSkills.length} 个子技能，已填写 {allSkills.filter((skill) => skill.summary).length} 个
                </span>
              </div>
              <Textarea
                value={batchJson}
                onChange={(event) => {
                  setBatchJson(event.target.value);
                  setBatchResult(null);
                }}
                rows={10}
                aria-label="子技能简述 JSON"
                placeholder='[{"relDir": "skills/brainstorming", "summary": "把模糊想法追问成清晰方案的头脑风暴技能。"}]'
                className="font-mono text-xs leading-relaxed"
                spellCheck={false}
              />
              {batchResult && (
                <div className="space-y-1.5 rounded-xl border border-border/75 bg-background/45 p-3 text-[12px] leading-relaxed">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-medium">已更新 {batchResult.succeeded.length} 条简述</span>
                    {batchResult.succeeded.length > 0 && (
                      <span className="break-all font-mono text-[11px] text-muted-foreground">
                        {batchResult.succeeded.join("、")}
                      </span>
                    )}
                  </div>
                  {batchResult.failed.length > 0 && (
                    <div className="space-y-1 rounded-lg border border-destructive/25 bg-risk-high-bg/40 p-2.5">
                      <div className="font-medium text-risk-high">
                        {batchResult.failed.length} 条失败（其它条目已正常导入）
                      </div>
                      {batchResult.failed.map((item, index) => (
                        <div key={`${item.slug}-${index}`} className="break-all text-[11.5px] text-risk-high">
                          {item.slug}：{item.error.message}
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </div>
            <div className="mt-4 flex items-center justify-end gap-2 border-t border-border/70 pt-3">
              <Button variant="outline" disabled={batchBusy} onClick={() => setBatchOpen(false)}>
                关闭
              </Button>
              <Button loading={batchBusy} disabled={!batchJson.trim()} onClick={() => void submitBatchImport()}>
                导入简述
              </Button>
            </div>
          </DialogContent>
        </Dialog>
      )}
    </div>
  );
}
