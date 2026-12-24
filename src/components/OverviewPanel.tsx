import { useEffect, useState } from "react";
import {
  AlertCircle,
  ArrowUpCircle,
  Bot,
  CheckCircle2,
  Copy,
  ExternalLink,
  FolderOpen,
  GitBranch,
  History,
  Info,
  KeyRound,
  Layers,
  Link2,
  Pencil,
  Plus,
  RefreshCw,
  Save,
  Sparkles,
  TerminalSquare,
  Undo2,
  X,
} from "lucide-react";

import { api } from "@/lib/api";
import { buildSummaryPrompt } from "@/lib/prompts";
import type { ExternalDependency, SkillBackup } from "@/lib/types";
import { cn, formatChars, formatNumber, packKindLabel } from "@/lib/utils";
import { EMPTY_AGENT_IDS, pendingKey, useAppStore } from "@/store/useAppStore";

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

const DEP_STATE_LABEL: Record<string, string> = {
  ok: "已具备",
  missing: "未找到",
  needs_config: "需配置",
};

const DEP_KIND_LABEL: Record<string, string> = {
  bin: "命令行工具",
  pip: "Python 包",
  py: "Python 解释器",
  npm: "Node 包",
  browser: "浏览器",
  acct: "账号 / 配置",
};

const UPDATE_STATUS_LABEL: Record<string, string> = {
  up_to_date: "已是最新",
  update_available: "可更新",
  baseline: "已记录基线",
  not_configured: "未配置来源",
  error: "检查失败",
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

function ExternalDependencyRow({ dep }: { dep: ExternalDependency }) {
  const copyText = useAppStore((s) => s.copyText);
  const openExternal = useAppStore((s) => s.openExternal);
  const mentioned = dep.source === "mentioned";
  const missingRequired = dep.state === "missing" && !mentioned;
  const stateTone =
    dep.state === "ok" ? "success" : dep.state === "needs_config" ? "warning" : missingRequired ? "danger" : "warning";
  const stateText =
    dep.state === "missing" && mentioned ? "未找到（文中提及）" : DEP_STATE_LABEL[dep.state] ?? dep.state;
  const StateIcon = dep.state === "ok" ? CheckCircle2 : dep.state === "needs_config" ? KeyRound : AlertCircle;

  return (
    <div
      className={cn(
        "rounded-xl border px-3.5 py-3",
        missingRequired ? "border-destructive/25 bg-risk-high-bg/40" : "border-border/75 bg-background/35",
      )}
    >
      <div className="flex flex-wrap items-center gap-2">
        <StateIcon
          className={cn(
            "size-4 shrink-0",
            dep.state === "ok"
              ? "text-success"
              : missingRequired
                ? "text-risk-high"
                : "text-warning",
          )}
          aria-hidden="true"
        />
        <span className="font-mono text-[13px] font-semibold text-foreground">{dep.name}</span>
        <Badge tone="outline">{DEP_KIND_LABEL[dep.kind] ?? dep.kind}</Badge>
        <Badge tone={stateTone}>{stateText}</Badge>
        <Badge tone={mentioned ? "neutral" : "primary"}>{mentioned ? "文中提及" : "必需"}</Badge>
        {dep.version && <span className="font-tabular text-[11px] text-muted-foreground">v{dep.version}</span>}
      </div>
      <div className="mt-1.5 text-[12px] leading-relaxed text-muted-foreground">
        {dep.why || "技能运行所需依赖"}
        {dep.detail ? ` · ${dep.detail}` : ""}
      </div>
      {dep.location && (
        <div className="mt-1 break-all font-mono text-[10.5px] text-muted-foreground/85">
          位置：{dep.location}
        </div>
      )}
      {(dep.state !== "ok") && (
        <div className="mt-2.5 flex flex-wrap items-center gap-2">
          {dep.installCommand && (
            <div className="flex min-w-0 items-center gap-1 rounded-lg border border-border/75 bg-muted/55 py-1 pl-2.5 pr-1">
              <code className="selectable truncate font-mono text-[11.5px] text-foreground/90">
                {dep.installCommand}
              </code>
              <Tip label="复制安装命令（不会自动执行）" side="top">
                <Button
                  variant="ghost"
                  size="iconSm"
                  className="size-6"
                  aria-label={`复制 ${dep.name} 的安装命令`}
                  onClick={() => void copyText(dep.installCommand, "已复制安装命令")}
                >
                  <Copy className="size-3" aria-hidden="true" />
                </Button>
              </Tip>
            </div>
          )}
          {dep.officialUrl && (
            <Button
              variant="outline"
              size="sm"
              className="h-7 px-2.5 text-[11.5px]"
              onClick={() => openExternal(dep.officialUrl)}
            >
              <ExternalLink className="size-3" aria-hidden="true" />
              打开官方安装页
            </Button>
          )}
          {mentioned && dep.state === "missing" && (
            <span className="text-[11px] text-muted-foreground">
              仅在 SKILL.md 正文中提到，可按需安装。
            </span>
          )}
        </div>
      )}
    </div>
  );
}

export function OverviewPanel() {
  const detail = useAppStore((s) => s.detail);
  const selectedAgents = useAppStore((s) => s.prefs?.selectedAgents ?? EMPTY_AGENT_IDS);
  const pending = useAppStore((s) => s.pending);
  const updateSummary = useAppStore((s) => s.updateSummary);
  const togglePack = useAppStore((s) => s.togglePack);
  const togglePackForAgent = useAppStore((s) => s.togglePackForAgent);
  const selectPack = useAppStore((s) => s.selectPack);
  const openExternal = useAppStore((s) => s.openExternal);
  const openEditProfile = useAppStore((s) => s.openEditProfile);
  const openImport = useAppStore((s) => s.openImport);
  const copyText = useAppStore((s) => s.copyText);
  const checkSkillUpdate = useAppStore((s) => s.checkSkillUpdate);
  const requestConfirm = useAppStore((s) => s.requestConfirm);
  const skillBackups = useAppStore((s) => s.skillBackups);
  const updateTask = useAppStore((s) => {
    const slug = s.detail?.pack.slug;
    if (!slug) return undefined;
    return s.tasks.find(
      (task) =>
        task.taskType === "skill_update" &&
        task.source === slug &&
        (task.status === "queued" || task.status === "running"),
    );
  });
  const rollbackTask = useAppStore((s) => {
    const slug = s.detail?.pack.slug;
    if (!slug) return undefined;
    return s.tasks.find(
      (task) =>
        task.taskType === "skill_rollback" &&
        task.source === slug &&
        (task.status === "queued" || task.status === "running"),
    );
  });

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
  const sourceLabel =
    SOURCE_TEXT[pack.summarySource] ??
    (pack.summarySource ? pack.summarySource : "尚未填写来源");
  const update = detail.update;
  const checkBusy = Boolean(pending[pendingKey("checkUpdate", pack.slug)]);
  const updatePending = Boolean(pending[pendingKey("updateSkill", pack.slug)]);
  const updateBusy = updatePending || Boolean(updateTask);
  const rollbackBusy =
    Boolean(pending[pendingKey("rollbackSkill", pack.slug)]) || Boolean(rollbackTask);
  const hasSource = Boolean(pack.owner && pack.repoSlug);
  const visibleBackups = skillBackups.slice(0, 6);
  const hasRootSkill = detail.skills.some((skill) => skill.relDir === ".");
  const hasNestedSkills = detail.skills.some((skill) => skill.relDir !== ".");

  const saveSummary = async () => {
    if (tooLong || unchanged) return;
    const ok = await updateSummary(draft.trim());
    if (ok) setEditing(false);
  };

  const copySummaryPrompt = async () => {
    if (!detail) return;
    let body = "";
    let meta: { relDir?: string; name?: string } | undefined;
    const first = detail.skills[0];
    if (first) {
      try {
        const doc = await api.getSkillDocument({ skillId: first.id });
        body = doc.body;
        meta = { relDir: doc.relDir, name: doc.name };
      } catch {
        // Prompt still works with the description and subskill list.
      }
    }
    await copyText(buildSummaryPrompt(detail, body, meta), "已复制 AI 补全提示词");
  };

  const askUpdateSkill = () => {
    requestConfirm({
      title: `更新技能 ${pack.name}？`,
      description: `会从官方来源下载最新内容：先把当前目录备份到 workspace/_archive/pack-backups/，再替换 vault/_packs/${pack.slug}。\n更新在后台进行，可以看进度、取消或重试；摘要、分类、适用标签和手动依赖都会保留，其他技能和目标目录的挂载不受影响。`,
      confirmLabel: "下载并更新",
      onConfirm: async () => {
        await useAppStore.getState().updateSkill(pack.slug);
      },
    });
  };

  const askRollback = (backup: SkillBackup) => {
    requestConfirm({
      title: `将 ${pack.name} 回滚到 ${backup.createdAt} 的备份？`,
      description: `当前版本会先备份到 workspace/_archive/pack-backups/（之后仍可再更新回来），再用 ${backup.name} 替换 vault/_packs/${pack.slug} 并重新扫描。\n摘要、分类和目标目录的挂载保持不变；回滚在本机后台执行。`,
      confirmLabel: "回滚到此备份",
      onConfirm: async () => {
        await useAppStore.getState().rollbackSkill(pack.slug, backup.name);
      },
    });
  };

  return (
    <div className="h-full overflow-y-auto px-6 py-5">
      <div className="mx-auto w-full max-w-[1040px] space-y-4 pb-8">
        {pack.kind === "companion" && (
          <div className="flex items-start gap-2.5 rounded-xl border border-primary/25 bg-accent/45 px-4 py-3 text-[12.5px] leading-relaxed text-accent-foreground">
            <Layers className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
            <span>
              <strong className="font-semibold">组合技能：</strong>
              一组互为依赖的底层技能，由主技能自动带出，通常不用单独挂载。挂载后每个子技能会在目标目录里各有一条联接，可以直接用 /子技能名 引用。
            </span>
          </div>
        )}
        <section className="rounded-2xl border border-border/85 bg-card p-5 shadow-sm">
          <div className="flex flex-wrap items-center gap-2">
            <Sparkles className="size-4 text-primary" aria-hidden="true" />
            <h2 className="text-[13.5px] font-semibold tracking-tight">中文概述</h2>
            <Badge
              tone={
                pack.summarySource === "manual"
                  ? "primary"
                  : pack.summarySource === "ai-official"
                    ? "success"
                    : "neutral"
              }
              className="ml-1"
            >
              {pack.summarySource === "manual"
                ? "手动填写"
                : pack.summarySource === "ai-official"
                  ? "AI 总结"
                  : "暂无中文概述"}
            </Badge>
            <span className="text-[11px] text-muted-foreground">{sourceLabel}</span>
            <div className="ml-auto flex flex-wrap items-center gap-1.5">
              <Button
                variant="outline"
                size="sm"
                onClick={() => void copySummaryPrompt()}
                title="复制包含技能描述和 SKILL.md 片段的提示词，自己粘给任意 AI 补全；应用不会自动发送内容"
              >
                <Copy className="size-3.5" aria-hidden="true" />
                复制 AI 补全提示词
              </Button>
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
                  {pack.summary ? "编辑概述" : "补全概述"}
                </Button>
              )}
            </div>
          </div>

          {editing ? (
            <div className="mt-3">
              <Textarea
                value={draft}
                onChange={(event) => setDraft(event.target.value)}
                rows={5}
                aria-label="编辑中文概述"
                placeholder="用 150–250 字概括这个技能解决什么问题、什么时候使用…"
                className={cn(tooLong && "border-destructive focus-visible:border-destructive")}
                autoFocus
              />
              <div className="mt-2 flex flex-wrap items-center gap-2">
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
            <div className="mt-3 rounded-xl border border-dashed border-border bg-background/35 px-3.5 py-3 text-[12.5px] leading-relaxed text-muted-foreground">
              还没有中文概述。新装的技能默认不带概述：可以点「补全概述」自己写，或复制 AI 补全提示词，让任意 AI 生成后粘贴回来。
            </div>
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
          <div className="mb-3 flex flex-wrap items-center gap-2">
            <Layers className="size-4 text-primary" aria-hidden="true" />
            <h2 className="text-[13.5px] font-semibold tracking-tight">元数据与适用标签</h2>
            <RiskBadge level={pack.riskLevel} className="ml-1" />
            <div className="ml-auto flex flex-wrap items-center gap-1.5">
              {pack.url && (
                <Button variant="outline" size="sm" onClick={() => openExternal(pack.url)}>
                  <ExternalLink className="size-3.5" aria-hidden="true" />
                  打开官方仓库
                </Button>
              )}
              <Button variant="outline" size="sm" onClick={openEditProfile}>
                <Pencil className="size-3.5" aria-hidden="true" />
                编辑资料与依赖
              </Button>
            </div>
          </div>

          <div className="mb-3 flex flex-wrap items-center gap-1.5">
            <span className="text-[11px] font-medium text-muted-foreground">适用智能体：</span>
            {pack.suitableAgents.length ? (
              pack.suitableAgents.map((tag) => (
                <Badge key={tag} tone="primary" className="font-mono">
                  {tag}
                </Badge>
              ))
            ) : (
              <span className="text-[11px] text-muted-foreground/70">未标注</span>
            )}
            <span className="ml-2 text-[11px] font-medium text-muted-foreground">适用模型：</span>
            {pack.suitableModels.length ? (
              pack.suitableModels.map((tag) => (
                <Badge key={tag} tone="outline" className="font-mono">
                  {tag}
                </Badge>
              ))
            ) : (
              <span className="text-[11px] text-muted-foreground/70">未标注</span>
            )}
            <span className="ml-auto text-[10.5px] text-muted-foreground/75">
              资料维护：{pack.profileSource === "manual" || pack.categorySource === "manual" ? "手动" : "自动检测"}
            </span>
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
            <MetaItem label="类型">
              <span className="flex items-baseline gap-1.5">
                {packKindLabel(pack.kind)}
                <span className="text-[10.5px] font-normal text-muted-foreground">
                  {pack.kindSource === "manual" ? "手动指定" : "自动判定"}
                </span>
              </span>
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
              <span className="flex items-center gap-1.5">
                <span className="min-w-0 flex-1 truncate font-mono text-xs" title={pack.repo || "本地技能"}>
                  {pack.repo || "本地技能（未登记远端仓库）"}
                </span>
                {pack.repo && (
                  <button
                    type="button"
                    aria-label="复制来源仓库"
                    title="复制来源仓库"
                    onClick={() => void copyText(pack.repo, "已复制来源仓库")}
                    className="grid size-5 shrink-0 place-items-center rounded-md text-muted-foreground outline-none transition hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
                  >
                    <Copy className="size-3" aria-hidden="true" />
                  </button>
                )}
              </span>
            </MetaItem>
            <MetaItem label="最近扫描" className="col-span-2">
              <span className="block truncate font-tabular text-xs text-muted-foreground">
                {pack.scannedAt ?? "尚未扫描"}
              </span>
            </MetaItem>
          </div>
        </section>

        <section className="rounded-2xl border border-border/85 bg-card p-5 shadow-sm">
          <div className="mb-1 flex items-center gap-2">
            <Bot className="size-4 text-primary" aria-hidden="true" />
            <h2 className="text-[13.5px] font-semibold tracking-tight">挂载到智能体</h2>
            <span className="ml-auto text-[11px] text-muted-foreground">
              顶栏所选目标：{selectedAgents.length} 个
            </span>
          </div>
          <p className="mb-3 text-xs leading-relaxed text-muted-foreground">
            {hasNestedSkills ? (
              <>
                这个条目的 <code className="rounded bg-muted px-1 font-mono">SKILL.md</code> 在子目录里，挂载时会给每个子技能各建一条目录联接{" "}
                <code className="rounded bg-muted px-1 font-mono">{"<目标目录>/<子技能名>"}</code> →{" "}
                <code className="rounded bg-muted px-1 font-mono">vault/_packs/&lt;slug&gt;/…</code>
                ，智能体就能在 <code>/</code> 菜单里直接引用；遇到同名冲突会自动加{" "}
                <code className="rounded bg-muted px-1 font-mono">{pack.slug}--</code> 前缀。撤下只移除联接，技能文件本体不动。
              </>
            ) : (
              <>
                每个目标创建一条目录联接 <code className="rounded bg-muted px-1 font-mono">{"<目标目录>/<slug>"}</code> →{" "}
                <code className="rounded bg-muted px-1 font-mono">vault/_packs/&lt;slug&gt;</code>；撤下只移除联接，技能文件本体不动。
              </>
            )}
            {hasRootSkill && hasNestedSkills && " 根目录的 SKILL.md 仍以包名创建一条顶层联接。"}
          </p>
          <div className="grid gap-2 sm:grid-cols-2">
            {detail.agents.map((agent) => {
              const isSelected = selectedAgents.includes(agent.id);
              const key = pendingKey("toggle", pack.slug, agent.id);
              const busy = Boolean(pending[key]);
              return (
                <div
                  key={agent.id}
                  className={cn(
                    "flex items-center gap-3 rounded-xl border px-3 py-2.5 transition-colors",
                    isSelected ? "border-primary/35 bg-accent/30" : "border-border/75 bg-background/35",
                    !agent.visible && "opacity-80",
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
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="truncate text-[13px] font-medium">{agent.label}</span>
                      {isSelected && <Badge tone="primary">当前目标</Badge>}
                      {!agent.visible && <Badge tone="neutral">已隐藏</Badge>}
                      {!agent.exists && (
                        <Badge tone="warning" title="该目标目录尚未创建，首次挂载时会自动创建">
                          目录待创建
                        </Badge>
                      )}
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
                      onCheckedChange={(checked) => void togglePackForAgent(pack.slug, agent.id, checked)}
                      aria-label={`${agent.enabled ? "从" : "挂到"} ${agent.label} ${agent.enabled ? "撤下" : "挂载"} ${pack.name}`}
                    />
                  )}
                </div>
              );
            })}
          </div>
        </section>

        <section className="rounded-2xl border border-border/85 bg-card p-5 shadow-sm">
          <div className="mb-3 flex flex-wrap items-center gap-2">
            <Link2 className="size-4 text-primary" aria-hidden="true" />
            <h2 className="text-[13.5px] font-semibold tracking-tight">技能依赖</h2>
            {detail.dependencies.length > 0 && (
              <Badge className="ml-1 font-tabular">{detail.dependencies.length}</Badge>
            )}
            <Button variant="outline" size="sm" className="ml-auto" onClick={openEditProfile}>
              <Pencil className="size-3.5" aria-hidden="true" />
              编辑依赖
            </Button>
          </div>
          {detail.dependencies.length === 0 ? (
            <div className="flex flex-wrap items-center gap-2 rounded-xl border border-dashed border-border bg-background/35 px-4 py-3 text-xs text-muted-foreground">
              <Link2 className="size-3.5" aria-hidden="true" />
              <span>没有需要额外挂载的依赖技能，可独立使用。</span>
              <button
                type="button"
                onClick={openEditProfile}
                className="ml-auto text-primary underline-offset-2 hover:underline"
              >
                添加依赖
              </button>
            </div>
          ) : (
            <div className="space-y-2">
              {detail.dependencies.map((dep) => {
                const key = pendingKey("toggle", dep.slug, selectedAgents.join(","));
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
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="truncate text-[13px] font-medium text-foreground hover:text-primary">
                          {dep.name}
                        </span>
                        <Badge tone={dep.kind === "hard" ? "primary" : "neutral"}>
                          {dep.kind === "hard" ? "硬依赖" : "软依赖"}
                        </Badge>
                        <Badge tone="outline">{dep.source === "manual" ? "手动" : "自动"}</Badge>
                        {dep.enabled && (
                          <Badge tone="success">
                            <span className="size-1.5 rounded-full bg-success" aria-hidden="true" />
                            已挂载到所选目标
                          </Badge>
                        )}
                      </div>
                      <div className="mt-0.5 truncate text-[11.5px] text-muted-foreground" title={dep.reason}>
                        {dep.reason ||
                          (dep.kind === "hard"
                            ? "挂载本技能时会自动一起挂载"
                            : "可选搭配，缺省仍可使用")}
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
                      {dep.enabled ? "已挂载" : "挂载"}
                    </Button>
                  </div>
                );
              })}
            </div>
          )}
        </section>

        <section className="rounded-2xl border border-border/85 bg-card p-5 shadow-sm">
          <div className="mb-1 flex flex-wrap items-center gap-2">
            <TerminalSquare className="size-4 text-primary" aria-hidden="true" />
            <h2 className="text-[13.5px] font-semibold tracking-tight">运行环境依赖</h2>
            <Badge className="font-tabular">{detail.externalDeps.length}</Badge>
            <span className="ml-auto text-[11px] text-muted-foreground">
              优先使用本机已有环境 · 不捆绑运行时
            </span>
          </div>
          <p className="mb-3 text-xs leading-relaxed text-muted-foreground">
            应用不打包 Python / Node 运行时，也不会自动安装或修改系统 PATH；它只查找本机已有的依赖（包括旧版{" "}
            <code className="rounded bg-muted px-1 font-mono">_deps/</code>），缺失时给出官方安装方式。
          </p>
          {detail.externalDeps.length === 0 ? (
            <div className="flex items-center gap-2 rounded-xl border border-dashed border-border bg-background/35 px-4 py-3 text-xs text-muted-foreground">
              <CheckCircle2 className="size-3.5 text-success" aria-hidden="true" />
              未检测到该技能需要额外运行环境依赖。
            </div>
          ) : (
            <div className="space-y-2">
              {detail.externalDeps.map((dep) => (
                <ExternalDependencyRow key={`${dep.kind}-${dep.name}`} dep={dep} />
              ))}
            </div>
          )}
        </section>

        <section className="rounded-2xl border border-border/85 bg-card p-5 shadow-sm">
          <div className="mb-3 flex flex-wrap items-center gap-2">
            <GitBranch className="size-4 text-primary" aria-hidden="true" />
            <h2 className="text-[13.5px] font-semibold tracking-tight">来源与更新</h2>
            {update && (
              <Badge
                tone={
                  update.status === "update_available"
                    ? "warning"
                    : update.status === "up_to_date"
                      ? "success"
                      : update.status === "error"
                        ? "danger"
                        : "neutral"
                }
              >
                {UPDATE_STATUS_LABEL[update.status] ?? update.status}
              </Badge>
            )}
            <div className="ml-auto flex flex-wrap items-center gap-1.5">
              <Button variant="outline" size="sm" onClick={openEditProfile}>
                <Pencil className="size-3.5" aria-hidden="true" />
                编辑来源
              </Button>
              <Button
                variant="outline"
                size="sm"
                loading={checkBusy}
                disabled={!hasSource || checkBusy}
                onClick={() => void checkSkillUpdate(pack.slug)}
              >
                <RefreshCw className="size-3.5" aria-hidden="true" />
                检查更新
              </Button>
              {(update?.status === "update_available" || updateTask) && (
                <Button
                  size="sm"
                  loading={updateBusy}
                  disabled={Boolean(updateTask)}
                  onClick={askUpdateSkill}
                >
                  <ArrowUpCircle className="size-3.5" aria-hidden="true" />
                  {updateTask ? updateTask.phase || "更新中…" : "更新到最新"}
                </Button>
              )}
            </div>
          </div>
          {hasSource ? (
            <div className="space-y-2 text-[12.5px]">
              {updateTask && (
                <div className="rounded-lg border border-primary/25 bg-accent/40 px-3 py-2 text-[12px] text-accent-foreground">
                  <div className="flex items-center gap-2">
                    <Spinner className="size-3.5 shrink-0" />
                    <span className="min-w-0 flex-1 truncate" title={updateTask.message}>
                      {updateTask.message || "正在更新…"}
                    </span>
                    <span className="shrink-0 font-tabular text-[11px] opacity-80">
                      {updateTask.phase}
                    </span>
                  </div>
                  {typeof updateTask.progress === "number" && (
                    <div className="mt-1.5 h-1.5 overflow-hidden rounded-full bg-muted">
                      <div
                        className="h-full rounded-full bg-primary transition-all"
                        style={{
                          width: `${Math.round(Math.max(0, Math.min(1, updateTask.progress)) * 100)}%`,
                        }}
                      />
                    </div>
                  )}
                </div>
              )}
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-muted-foreground">来源仓库：</span>
                <button
                  type="button"
                  onClick={() => pack.url && openExternal(pack.url)}
                  className="inline-flex items-center gap-1 font-mono text-[12px] text-primary underline-offset-2 hover:underline"
                >
                  {pack.owner}/{pack.repoSlug}
                  <ExternalLink className="size-3" aria-hidden="true" />
                </button>
                <button
                  type="button"
                  aria-label="复制来源仓库链接"
                  title="复制来源仓库链接"
                  onClick={() => void copyText(pack.url, "已复制来源仓库链接")}
                  className="grid size-5 shrink-0 place-items-center rounded-md text-muted-foreground outline-none transition hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
                >
                  <Copy className="size-3" aria-hidden="true" />
                </button>
                <Badge tone="outline" className="font-mono">
                  分支 {pack.branch || "默认"}
                </Badge>
                {pack.subpath && (
                  <Badge tone="outline" className="font-mono">
                    子目录 {pack.subpath}
                  </Badge>
                )}
              </div>
              <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-muted-foreground">
                <span>
                  本地版本：
                  <span className="font-mono text-foreground">{pack.version || "未标注"}</span>
                </span>
                {update?.checkedAt && <span>最近检查：{update.checkedAt}</span>}
                {update?.remoteSha && (
                  <span>
                    远端提交：<span className="font-mono">{update.remoteSha.slice(0, 7)}</span>
                  </span>
                )}
              </div>
              {update?.message && (
                <div
                  className={cn(
                    "rounded-lg border px-3 py-2 text-[12px] leading-relaxed",
                    update.status === "update_available"
                      ? "border-warning/30 bg-warning-bg text-warning"
                      : update.status === "error"
                        ? "border-destructive/25 bg-risk-high-bg text-risk-high"
                        : "border-border/70 bg-muted/40 text-muted-foreground",
                  )}
                >
                  {update.message}
                </div>
              )}
              {!update && (
                <div className="text-[11.5px] leading-relaxed text-muted-foreground">
                  点「检查更新」会用 GitHub 提交订阅探测 {pack.owner}/{pack.repoSlug} 的最新提交。第一次检查只记录远端基线，之后再检查才判断有没有更新。更新前会把旧目录备份到 workspace/_archive/pack-backups/。
                </div>
              )}
            </div>
          ) : (
            <div className="rounded-xl border border-dashed border-border bg-background/35 px-3.5 py-3 text-xs leading-relaxed text-muted-foreground">
              这个技能没有登记 GitHub 来源仓库（可能是本地导入的，或旧元数据里缺了来源），所以没法在线检查更新。
              {pack.url && (
                <button
                  type="button"
                  onClick={() => openExternal(pack.url)}
                  className="ml-2 inline-flex items-center gap-1 text-primary underline-offset-2 hover:underline"
                >
                  打开官方链接
                  <ExternalLink className="size-3" aria-hidden="true" />
                </button>
              )}
              {pack.url && (
                <button
                  type="button"
                  aria-label="复制官方链接"
                  title="复制官方链接"
                  onClick={() => void copyText(pack.url, "已复制官方链接")}
                  className="ml-1 inline-flex align-middle text-muted-foreground outline-none transition hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
                >
                  <Copy className="size-3" aria-hidden="true" />
                </button>
              )}
              <div className="mt-2 flex flex-wrap items-center gap-3">
                <button
                  type="button"
                  onClick={openEditProfile}
                  className="text-primary underline-offset-2 hover:underline"
                >
                  填写官方链接
                </button>
                <button
                  type="button"
                  onClick={openImport}
                  className="text-primary underline-offset-2 hover:underline"
                >
                  从 GitHub 链接或本地安装技能
                </button>
              </div>
            </div>
          )}

          <div className="mt-4 border-t border-border/70 pt-3">
            <div className="flex flex-wrap items-center gap-2 text-[12px]">
              <History className="size-3.5 text-muted-foreground" aria-hidden="true" />
              <span className="font-medium">历史备份</span>
              <Badge tone="outline" className="font-tabular">
                {skillBackups.length}
              </Badge>
              <span className="ml-auto text-[11px] text-muted-foreground">
                更新或回滚前的版本保存在 workspace/_archive/pack-backups/
              </span>
            </div>
            {skillBackups.length === 0 ? (
              <div className="mt-2 text-[11.5px] leading-relaxed text-muted-foreground">
                还没有历史备份。更新技能时会自动把旧版本备份到这里，之后可以一键回滚。
              </div>
            ) : (
              <ul className="mt-2 space-y-1.5">
                {visibleBackups.map((backup) => (
                  <li
                    key={backup.name}
                    className="flex flex-wrap items-center gap-2 rounded-lg border border-border/70 bg-background/40 px-3 py-2 text-[11.5px]"
                  >
                    <span className="font-tabular text-foreground">{backup.createdAt}</span>
                    {backup.version && (
                      <Badge tone="outline" className="font-mono">
                        {backup.version}
                      </Badge>
                    )}
                    <Badge tone={backup.reason === "rollback" ? "neutral" : "outline"}>
                      {backup.reason === "rollback" ? "回滚前备份" : "更新前备份"}
                    </Badge>
                    <span
                      className="min-w-0 flex-1 truncate font-mono text-[10.5px] text-muted-foreground"
                      title={`${backup.name} · ${backup.path}`}
                    >
                      {backup.name}
                    </span>
                    <Button
                      variant="outline"
                      size="sm"
                      className="h-6 shrink-0 px-2 text-[11px]"
                      loading={rollbackBusy}
                      disabled={Boolean(rollbackTask)}
                      onClick={() => askRollback(backup)}
                    >
                      <Undo2 className="size-3" aria-hidden="true" />
                      回滚
                    </Button>
                  </li>
                ))}
              </ul>
            )}
            {rollbackTask && (
              <div className="mt-2 flex items-center gap-2 text-[11.5px] text-muted-foreground">
                <Spinner className="size-3.5 shrink-0" />
                <span className="min-w-0 flex-1 truncate">{rollbackTask.message || "正在回滚…"}</span>
                <span className="shrink-0 font-tabular">{rollbackTask.phase}</span>
              </div>
            )}
            {skillBackups.length > visibleBackups.length && (
              <div className="mt-1.5 text-[11px] text-muted-foreground">
                另有 {skillBackups.length - visibleBackups.length} 个更早的备份保存在
                workspace/_archive/pack-backups/。
              </div>
            )}
          </div>
        </section>

        <div className="flex items-center gap-2 px-1 text-[11px] leading-relaxed text-muted-foreground">
          <FolderOpen className="size-3.5 shrink-0" aria-hidden="true" />
          路径都由 Rust 后端规范化，并检查确实位于 <code className="rounded bg-muted px-1 font-mono">vault/_packs</code> 内；遇到真实目录或外部链接会拒绝覆盖。外部链接只用系统默认浏览器打开。
        </div>
      </div>
    </div>
  );
}
