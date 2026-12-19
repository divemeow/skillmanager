import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ArrowUpCircle,
  CheckCircle2,
  Database,
  Download,
  ExternalLink,
  FolderOpen,
  GitBranch,
  Monitor,
  Moon,
  Palette,
  RefreshCw,
  Settings2,
  Sun,
  Tag,
  Trash2,
} from "lucide-react";

import { isTauriRuntime } from "@/lib/api";
import type { AppUpdateInfo } from "@/lib/types";
import { cn, formatBytes, formatNumber } from "@/lib/utils";
import { EMPTY_AGENT_IDS, pendingKey, useAppStore } from "@/store/useAppStore";

import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  Input,
  Switch,
  Spinner,
} from "./ui/primitives";

const INTERVALS: Array<{ value: number; label: string }> = [
  { value: 0, label: "每次启动" },
  { value: 1, label: "每 1 天" },
  { value: 3, label: "每 3 天" },
  { value: 7, label: "每 7 天" },
  { value: 14, label: "每 14 天" },
  { value: 30, label: "每 30 天" },
];

const THEME_OPTIONS = [
  { value: "system", label: "跟随系统", icon: Monitor },
  { value: "light", label: "浅色", icon: Sun },
  { value: "dark", label: "深色", icon: Moon },
] as const;

const APP_STATUS: Record<string, { label: string; tone: "success" | "warning" | "danger" | "neutral" }> = {
  update_available: { label: "发现新版本", tone: "warning" },
  up_to_date: { label: "已是最新", tone: "success" },
  no_release: { label: "尚无 Release", tone: "neutral" },
  not_configured: { label: "未配置更新源", tone: "neutral" },
  error: { label: "检查失败", tone: "danger" },
};

function Section({
  icon: Icon,
  title,
  hint,
  children,
}: {
  icon: typeof Settings2;
  title: string;
  hint?: string;
  children: React.ReactNode;
}) {
  return (
    <section className="rounded-2xl border border-border/85 bg-card p-4 shadow-sm">
      <div className="mb-3 flex items-start gap-2">
        <span className="grid size-7 shrink-0 place-items-center rounded-lg bg-accent text-accent-foreground">
          <Icon className="size-3.5" aria-hidden="true" />
        </span>
        <div className="min-w-0">
          <h3 className="text-[13px] font-semibold tracking-tight">{title}</h3>
          {hint && <p className="mt-0.5 text-[11.5px] leading-relaxed text-muted-foreground">{hint}</p>}
        </div>
      </div>
      {children}
    </section>
  );
}

function AppUpdateSection() {
  const version = useAppStore((s) => s.version);
  const prefs = useAppStore((s) => s.prefs);
  const pending = useAppStore((s) => s.pending);
  const appUpdate = useAppStore((s) => s.appUpdate);
  const updatePrefs = useAppStore((s) => s.updatePrefs);
  const checkAppUpdate = useAppStore((s) => s.checkAppUpdate);
  const downloadAppUpdate = useAppStore((s) => s.downloadAppUpdate);
  const openExternal = useAppStore((s) => s.openExternal);
  const requestConfirm = useAppStore((s) => s.requestConfirm);
  const addToast = useAppStore((s) => s.addToast);

  const [repoDraft, setRepoDraft] = useState("");
  useEffect(() => {
    setRepoDraft(prefs?.updateRepo ?? "");
  }, [prefs?.updateRepo]);

  if (!prefs) return null;
  const prefsBusy = Boolean(pending[pendingKey("prefs")]);
  const checkBusy = Boolean(pending[pendingKey("appUpdate")]);
  const downloadBusy = Boolean(pending[pendingKey("appDownload")]);
  const installBusy = Boolean(pending[pendingKey("appInstall")]);
  const info: AppUpdateInfo | null = appUpdate;
  const status = info ? APP_STATUS[info.status] : null;
  const downloadedExe = Boolean(info?.downloadedPath && info.downloadedPath.toLowerCase().endsWith(".exe"));
  const lastChecked = prefs.lastUpdateCheckAt ?? info?.checkedAt ?? "从未检查";

  const saveRepo = async () => {
    const value = repoDraft.trim();
    if (value && !/^[A-Za-z0-9._-]+\/[A-Za-z0-9._-]+$/.test(value)) {
      addToast("error", "更新源格式应为 owner/repo", "例如 your-name/SkillManager");
      return;
    }
    await updatePrefs({ updateRepo: value });
  };

  const askInstall = () => {
    requestConfirm({
      title: "退出并安装更新？",
      description:
        "应用将退出并启动隐藏的安装助手：等待当前进程结束后，以静默方式把新版本安装到当前安装目录，data/ 内的数据库、设置和 WebView 数据会保留。",
      confirmLabel: "退出并安装",
      onConfirm: async () => {
        await useAppStore.getState().installAppUpdate();
      },
    });
  };

  return (
    <Section
      icon={ArrowUpCircle}
      title="应用更新"
      hint="自动检查和自动下载默认关闭。开启后只会在界面就绪空闲 5 秒后检查，绝不阻塞启动；网络不可达或限流时静默记录，不打断使用。"
    >
      <div className="space-y-3">
        <div className="flex flex-wrap items-center gap-2 rounded-xl bg-muted/40 px-3 py-2.5 text-[12px]">
          <span className="text-muted-foreground">当前版本</span>
          <span className="font-mono font-semibold text-foreground">v{version}</span>
          <span className="text-muted-foreground">· 最近检查：{lastChecked}</span>
          {status && (
            <Badge tone={status.tone} className="ml-auto">
              {status.label}
            </Badge>
          )}
        </div>

        <div>
          <label htmlFor="update-repo" className="mb-1.5 block text-xs font-medium">
            更新源仓库（GitHub owner/repo）
          </label>
          <div className="flex gap-2">
            <Input
              id="update-repo"
              value={repoDraft}
              onChange={(event) => setRepoDraft(event.target.value)}
              placeholder="例如 your-name/SkillManager（留空表示未配置）"
              className="h-8 font-mono text-xs"
              spellCheck={false}
              maxLength={201}
            />
            <Button
              variant="outline"
              size="sm"
              className="h-8"
              loading={prefsBusy}
              disabled={repoDraft.trim() === prefs.updateRepo}
              onClick={() => void saveRepo()}
            >
              保存
            </Button>
          </div>
        </div>

        <div className="space-y-2.5 rounded-xl border border-border/75 bg-background/35 p-3">
          <label className="flex items-center gap-3 text-[12.5px]">
            <Switch
              checked={prefs.autoCheckUpdates}
              onCheckedChange={(checked) => void updatePrefs({ autoCheckUpdates: checked })}
              aria-label="启动后空闲时自动检查更新"
            />
            <span className="min-w-0 flex-1">
              启动后空闲时自动检查更新
              <span className="block text-[11px] text-muted-foreground">默认关闭；仅在 UI 就绪 5 秒后触发</span>
            </span>
          </label>
          <div className="flex items-center gap-3 pl-[52px] text-[12px]">
            <label htmlFor="update-interval" className="text-muted-foreground">
              检查间隔
            </label>
            <select
              id="update-interval"
              value={prefs.autoCheckIntervalDays}
              disabled={!prefs.autoCheckUpdates || prefsBusy}
              onChange={(event) => void updatePrefs({ autoCheckIntervalDays: Number(event.target.value) })}
              className="h-7 rounded-lg border border-border bg-card px-2 text-xs text-foreground outline-none focus-visible:ring-2 focus-visible:ring-ring/25 disabled:opacity-50"
            >
              {INTERVALS.map((item) => (
                <option key={item.value} value={item.value}>
                  {item.label}
                </option>
              ))}
            </select>
          </div>
          <label className="flex items-center gap-3 text-[12.5px]">
            <Switch
              checked={prefs.autoUpdateDownload}
              onCheckedChange={(checked) => void updatePrefs({ autoUpdateDownload: checked })}
              aria-label="发现新版本后自动下载安装包"
            />
            <span className="min-w-0 flex-1">
              发现新版本后自动下载安装包
              <span className="block text-[11px] text-muted-foreground">默认关闭；下载后仍会先询问再退出安装</span>
            </span>
          </label>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Button size="sm" loading={checkBusy} disabled={!prefs.updateRepo.trim()} onClick={() => void checkAppUpdate()}>
            <RefreshCw className="size-3.5" aria-hidden="true" />
            检查更新
          </Button>
          {!prefs.updateRepo.trim() && (
            <span className="text-[11px] text-muted-foreground">填写并保存更新源仓库后可检查更新。</span>
          )}
        </div>

        {info && (
          <div
            className={cn(
              "rounded-xl border px-3.5 py-3 text-[12px] leading-relaxed",
              info.status === "update_available"
                ? "border-warning/30 bg-warning-bg/60"
                : info.status === "error"
                  ? "border-destructive/25 bg-risk-high-bg"
                  : "border-border/75 bg-background/35",
            )}
          >
            <div className="flex flex-wrap items-center gap-2">
              <span
                className={cn(
                  "font-semibold",
                  info.status === "error" ? "text-risk-high" : "text-foreground",
                )}
              >
                {info.message}
              </span>
              {info.releaseUrl && (
                <Button
                  variant="outline"
                  size="sm"
                  className="ml-auto h-7 px-2 text-[11.5px]"
                  onClick={() => openExternal(info.releaseUrl)}
                >
                  <ExternalLink className="size-3" aria-hidden="true" />
                  打开 Release 页面
                </Button>
              )}
            </div>
            {info.notes && (
              <pre className="mt-2 max-h-28 overflow-y-auto whitespace-pre-wrap rounded-lg bg-card/70 px-2.5 py-2 font-sans text-[11.5px] text-muted-foreground">
                {info.notes}
              </pre>
            )}
            {info.assets.length > 0 && (
              <div className="mt-2.5 space-y-1.5">
                {info.assets.map((asset) => (
                  <div
                    key={asset.name}
                    className="flex flex-wrap items-center gap-2 rounded-lg border border-border/70 bg-card/70 px-2.5 py-1.5"
                  >
                    <span className="min-w-0 flex-1 truncate font-mono text-[11px]">{asset.name}</span>
                    <span className="font-tabular text-[10.5px] text-muted-foreground">{formatBytes(asset.size)}</span>
                    <Button
                      variant="outline"
                      size="sm"
                      className="h-6 px-2 text-[11px]"
                      disabled={downloadBusy}
                      loading={downloadBusy && pending[pendingKey("appDownload")]}
                      onClick={() => void downloadAppUpdate(asset.name)}
                    >
                      <Download className="size-3" aria-hidden="true" />
                      下载
                    </Button>
                  </div>
                ))}
              </div>
            )}
            {info.downloadedPath && (
              <div className="mt-2.5 space-y-2">
                <div className="break-all font-mono text-[10.5px] text-muted-foreground">
                  已下载：{info.downloadedPath}
                </div>
                {downloadedExe ? (
                  <Button size="sm" loading={installBusy} onClick={askInstall}>
                    <ArrowUpCircle className="size-3.5" aria-hidden="true" />
                    退出并安装更新
                  </Button>
                ) : (
                  <div className="text-[11px] text-muted-foreground">
                    .zip 便携包不会自动安装，请手动解压到新的散文件目录后运行其中的 exe（无需每次解压）。
                  </div>
                )}
              </div>
            )}
          </div>
        )}
      </div>
    </Section>
  );
}

export default function SettingsDialog() {
  const open_ = useAppStore((s) => s.settingsOpen);
  const agents = useAppStore((s) => s.agents);
  const workspace = useAppStore((s) => s.workspace);
  const dataDir = useAppStore((s) => s.dataDir);
  const prefs = useAppStore((s) => s.prefs);
  const pending = useAppStore((s) => s.pending);
  const skillScan = useAppStore((s) => s.skillScan);
  const version = useAppStore((s) => s.version);
  const closeSettings = useAppStore((s) => s.closeSettings);
  const updatePrefs = useAppStore((s) => s.updatePrefs);
  const setWorkspace = useAppStore((s) => s.setWorkspace);
  const clearAgent = useAppStore((s) => s.clearAgent);
  const scanSkillUpdates = useAppStore((s) => s.scanSkillUpdates);
  const requestConfirm = useAppStore((s) => s.requestConfirm);
  const addToast = useAppStore((s) => s.addToast);

  if (!open_ || !prefs) return null;

  const visible = prefs.visibleAgents ?? EMPTY_AGENT_IDS;
  const selected = prefs.selectedAgents ?? EMPTY_AGENT_IDS;
  const prefsBusy = Boolean(pending[pendingKey("prefs")]);
  const workspaceBusy = Boolean(pending[pendingKey("workspace")]);
  const reclassifyBusy = Boolean(pending[pendingKey("reclassify")]);
  const scanBusy = skillScan.running || Boolean(pending[pendingKey("skillScan")]);

  const applyVisibility = async (nextVisible: string[]) => {
    if (nextVisible.length === 0) {
      addToast("info", "至少保留一个在顶栏显示的目标");
      return;
    }
    const nextSelected = selected.filter((id) => nextVisible.includes(id));
    if (nextSelected.length === 0) nextSelected.push(nextVisible[0]);
    await updatePrefs({ visibleAgents: nextVisible, selectedAgents: nextSelected });
  };

  const toggleVisible = (agentId: string) => {
    if (visible.includes(agentId)) {
      if (visible.length <= 1) {
        addToast("info", "至少保留一个在顶栏显示的目标");
        return;
      }
      void applyVisibility(visible.filter((id) => id !== agentId));
    } else {
      void applyVisibility([...visible, agentId]);
    }
  };

  const showExistingOnly = () => {
    const existing = agents.filter((a) => a.exists).map((a) => a.id);
    void applyVisibility(existing.length ? existing : agents.map((a) => a.id));
  };

  const pickWorkspace = async () => {
    if (!isTauriRuntime()) {
      addToast("info", "浏览器预览模式下不能切换技能库", "请在桌面应用中使用。");
      return;
    }
    try {
      const picked = await open({
        directory: true,
        multiple: false,
        title: "选择包含 vault/_packs 的技能库目录",
      });
      if (typeof picked === "string" && picked) {
        await setWorkspace(picked);
      }
    } catch {
      // Cancelled.
    }
  };

  const askClearAgent = (agentId: string, label: string, count: number) => {
    requestConfirm({
      title: `清空 ${label} 的挂载？`,
      description: `将撤下 ${label} 中全部 ${count} 个顶层目录联接。\n技能文件本体不会删除，其他智能体上的挂载不受影响。`,
      confirmLabel: `清空 ${count} 个挂载`,
      destructive: true,
      onConfirm: async () => {
        await clearAgent(agentId);
      },
    });
  };

  const askReclassify = () => {
    requestConfirm({
      title: "按新规则重新分类全部技能？",
      description:
        "将使用新版 13 类分类体系与关键词规则重新计算所有技能的自动分类，并把分类来源重置为「自动」。手动编辑过的适用标签与依赖不会受影响。",
      confirmLabel: "重新分类",
      onConfirm: async () => {
        await useAppStore.getState().reclassifyAll();
      },
    });
  };

  return (
    <Dialog open onOpenChange={(next) => !next && closeSettings()}>
      <DialogContent
        className="w-[min(94vw,820px)]"
        title={
          <span className="flex items-center gap-2">
            <span className="grid size-7 place-items-center rounded-lg bg-accent text-accent-foreground">
              <Settings2 className="size-4" aria-hidden="true" />
            </span>
            设置
          </span>
        }
        description={`SkillManager v${version} · 设置保存在安装目录的数据文件中`}
      >
        <div className="max-h-[70vh] space-y-3.5 overflow-y-auto pr-1">
          <Section
            icon={Monitor}
            title="挂载目标"
            hint="控制在顶栏显示哪些智能体目标；未安装的目标可以隐藏。挂载详情页始终列出全部目标。"
          >
            <div className="mb-2 flex flex-wrap items-center gap-2">
              <Button variant="outline" size="sm" className="h-7" onClick={showExistingOnly}>
                仅显示已存在目录的目标
              </Button>
              <span className="text-[11px] text-muted-foreground">
                顶栏当前显示 {visible.length} / {agents.length} 个 · 已选 {selected.length} 个
              </span>
            </div>
            <div className="space-y-1.5">
              {agents.map((agent) => {
                const shown = visible.includes(agent.id);
                const busy = Boolean(pending[pendingKey("clear", agent.id)]);
                return (
                  <div
                    key={agent.id}
                    className="flex items-center gap-2.5 rounded-xl border border-border/75 bg-background/35 px-3 py-2"
                  >
                    <span
                      className={cn(
                        "size-2 shrink-0 rounded-full",
                        agent.exists ? "bg-success" : "border border-muted-foreground/50",
                      )}
                      aria-hidden="true"
                    />
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="text-[12.5px] font-medium">{agent.label}</span>
                        {!agent.exists && <Badge tone="warning">目录未创建</Badge>}
                        <Badge tone="neutral" className="font-tabular">
                          {agent.count} 个已挂载
                        </Badge>
                      </div>
                      <div className="truncate font-mono text-[10.5px] text-muted-foreground" title={agent.path}>
                        {agent.path}
                      </div>
                    </div>
                    <Button
                      variant="ghost"
                      size="iconSm"
                      aria-label={`清空 ${agent.label} 的挂载`}
                      disabled={agent.count === 0 || busy}
                      onClick={() => askClearAgent(agent.id, agent.label, agent.count)}
                      className="text-muted-foreground hover:text-destructive"
                    >
                      {busy ? <Spinner className="size-3.5" /> : <Trash2 className="size-3.5" aria-hidden="true" />}
                    </Button>
                    <label className="flex shrink-0 items-center gap-1.5 text-[11.5px] text-muted-foreground">
                      在顶栏显示
                      <Switch
                        size="sm"
                        checked={shown}
                        disabled={prefsBusy}
                        onCheckedChange={() => toggleVisible(agent.id)}
                        aria-label={`${agent.label} 在顶栏显示`}
                      />
                    </label>
                  </div>
                );
              })}
            </div>
          </Section>

          <Section
            icon={Database}
            title="技能库与数据"
            hint="所有由本软件生成的文件（数据库、设置、WebView 数据、更新下载包）都保存在应用所在目录的 data/ 中，不写入用户目录。"
          >
            <div className="space-y-2 text-[12px]">
              <div className="rounded-xl border border-border/75 bg-background/35 px-3 py-2">
                <div className="text-[11px] text-muted-foreground">技能库（workspace）</div>
                <div className="mt-0.5 break-all font-mono text-[11.5px]">{workspace?.root ?? "未配置"}</div>
                <div className="mt-2 flex flex-wrap items-center gap-2">
                  <Button variant="outline" size="sm" className="h-7" loading={workspaceBusy} onClick={() => void pickWorkspace()}>
                    <FolderOpen className="size-3.5" aria-hidden="true" />
                    选择并切换技能库…
                  </Button>
                  <span className="text-[10.5px] text-muted-foreground">
                    技能内容位于 vault/_packs，只创建/移除目标目录中的联接，不修改技能文件本体。
                  </span>
                </div>
              </div>
              <div className="rounded-xl border border-border/75 bg-background/35 px-3 py-2">
                <div className="text-[11px] text-muted-foreground">应用数据目录（随安装目录）</div>
                <div className="mt-0.5 break-all font-mono text-[11.5px]">{dataDir || "—"}</div>
                <div className="mt-1 text-[11px] leading-relaxed text-muted-foreground">
                  包含 skillmanager.db、webview/、updates/ 与 legacy-appdata/。首次启动若旧位置{" "}
                  <code className="rounded bg-muted px-1 font-mono">%APPDATA%/io.skillmanager.desktop</code> 存在数据库，会自动复制到 legacy-appdata/ 作为备份并把数据库迁移过来，然后移除旧目录；升级安装会保留 data/。
                </div>
              </div>
            </div>
          </Section>

          <Section icon={Palette} title="外观">
            <div className="flex flex-wrap gap-2" role="group" aria-label="外观主题">
              {THEME_OPTIONS.map((option) => {
                const active = prefs.theme === option.value;
                return (
                  <button
                    key={option.value}
                    type="button"
                    aria-pressed={active}
                    disabled={prefsBusy}
                    onClick={() => void updatePrefs({ theme: option.value })}
                    className={cn(
                      "inline-flex h-8 items-center gap-1.5 rounded-lg border px-3 text-[12.5px] font-medium outline-none transition focus-visible:ring-2 focus-visible:ring-ring/60 disabled:opacity-60",
                      active
                        ? "border-primary/50 bg-primary text-primary-foreground shadow-sm"
                        : "border-border/80 bg-card text-muted-foreground hover:border-input hover:text-foreground",
                    )}
                  >
                    <option.icon className="size-3.5" aria-hidden="true" />
                    {option.label}
                  </button>
                );
              })}
            </div>
          </Section>

          <Section
            icon={Tag}
            title="分类维护"
            hint="13 类分类体系：文档办公、科研学术、软件开发、前端设计、图表可视化、视频媒体、浏览器自动化、搜索调研、写作内容、营销增长、云与安全、效率方法、综合合集。"
          >
            <div className="flex flex-wrap items-center gap-2">
              <Button variant="outline" size="sm" loading={reclassifyBusy} onClick={askReclassify}>
                <RefreshCw className="size-3.5" aria-hidden="true" />
                按新规则重新分类全部技能
              </Button>
              <span className="text-[11px] text-muted-foreground">
                会覆盖自动分类；单个技能可在「编辑资料」中手动指定分类。
              </span>
            </div>
          </Section>

          <Section
            icon={GitBranch}
            title="技能更新"
            hint="默认不联网。仅在你点击下方按钮时，后台按官方来源仓库（GitHub 提交订阅）逐个探测；网络失败逐项记录，不中断其它技能。"
          >
            <div className="space-y-2.5">
              <div className="flex flex-wrap items-center gap-2">
                <Button size="sm" loading={scanBusy} onClick={() => void scanSkillUpdates()}>
                  <RefreshCw className={cn("size-3.5", scanBusy && "animate-spin")} aria-hidden="true" />
                  扫描全部技能更新
                </Button>
                {skillScan.last && !skillScan.running && (
                  <span className="text-[11.5px] text-muted-foreground">
                    上次检查 {formatNumber(skillScan.last.checked)} 个 · 可更新 {skillScan.last.available} 个
                    {skillScan.last.failed > 0 ? ` · 失败 ${skillScan.last.failed} 个` : ""}
                  </span>
                )}
              </div>
              {(skillScan.running || skillScan.total > 0) && (
                <div className="rounded-xl border border-border/75 bg-background/35 p-3">
                  <div className="flex items-center justify-between text-[11.5px] text-muted-foreground">
                    <span className="truncate">
                      {skillScan.running
                        ? `正在检查 ${skillScan.done}/${skillScan.total || "…"}${skillScan.current ? ` · ${skillScan.current}` : ""}`
                        : "最近一次扫描结果"}
                    </span>
                    <span className="shrink-0 font-tabular">
                      可更新 {skillScan.available} · 失败 {skillScan.failed}
                    </span>
                  </div>
                  <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-muted">
                    <div
                      className="h-full rounded-full bg-primary transition-all"
                      style={{
                        width: `${skillScan.total > 0 ? Math.min(100, Math.round((skillScan.done / skillScan.total) * 100)) : skillScan.running ? 15 : 100}%`,
                      }}
                    />
                  </div>
                </div>
              )}
              {skillScan.last && skillScan.last.availableSlugs.length > 0 && (
                <div className="flex flex-wrap items-center gap-1.5 text-[11px] text-muted-foreground">
                  <span>可更新技能：</span>
                  {skillScan.last.availableSlugs.slice(0, 24).map((slug) => (
                    <Badge key={slug} tone="warning" className="font-mono">
                      {slug}
                    </Badge>
                  ))}
                  {skillScan.last.availableSlugs.length > 24 && (
                    <span>等 {skillScan.last.availableSlugs.length} 个</span>
                  )}
                </div>
              )}
            </div>
          </Section>

          <AppUpdateSection />

          <div className="flex items-center gap-2 px-1 text-[11px] text-muted-foreground">
            <CheckCircle2 className="size-3.5 text-success" aria-hidden="true" />
            应用不会执行技能脚本，也不会自动安装系统依赖或向外部服务发送技能内容。
          </div>
        </div>

        <div className="mt-3 flex justify-end border-t border-border/70 pt-3">
          <Button onClick={closeSettings}>完成</Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
