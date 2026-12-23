import { useState } from "react";
import {
  CheckCircle2,
  CircleSlash,
  ExternalLink,
  ListTodo,
  PackagePlus,
  XCircle,
} from "lucide-react";

import type { InstallJob } from "@/lib/types";
import { cn, formatNumber, packKindLabel } from "@/lib/utils";
import { pendingKey, useAppStore } from "@/store/useAppStore";

import { Badge, Button, Dialog, DialogContent, Spinner } from "./ui/primitives";

const TERMINAL = new Set(["succeeded", "failed", "cancelled"]);

const KIND_LABEL: Record<string, string> = {
  github: "GitHub 链接",
  folder: "本地文件夹",
  zip: "ZIP 压缩包",
};

function statusTone(status: string): "neutral" | "primary" | "success" | "danger" | "outline" {
  if (status === "running") return "primary";
  if (status === "succeeded") return "success";
  if (status === "failed") return "danger";
  if (status === "cancelled") return "neutral";
  return "outline";
}

function statusLabel(job: InstallJob): string {
  if (job.status === "running") return job.phase || "进行中";
  if (job.status === "queued") return "排队中";
  if (job.status === "succeeded") return "已完成";
  if (job.status === "failed") return "失败";
  if (job.status === "cancelled") return "已取消";
  return job.status;
}

function JobRow({ job }: { job: InstallJob }) {
  const pending = useAppStore((s) => s.pending);
  const cancelInstallJob = useAppStore((s) => s.cancelInstallJob);
  const openExternal = useAppStore((s) => s.openExternal);
  const busy = Boolean(pending[pendingKey("installJobCancel", job.id)]);
  const active = !TERMINAL.has(job.status);
  const showProgress = job.status === "running";
  const percent =
    job.progress !== null && job.progress !== undefined
      ? Math.max(0, Math.min(100, Math.round(job.progress * 100)))
      : null;

  return (
    <div
      data-testid="install-job-row"
      data-job-status={job.status}
      className={cn(
        "rounded-xl border px-3.5 py-3 text-[12px] leading-relaxed",
        job.status === "failed"
          ? "border-destructive/25 bg-risk-high-bg/40"
          : job.status === "succeeded"
            ? "border-success/25 bg-success-bg/30"
            : "border-border/80 bg-background/40",
      )}
    >
      <div className="flex flex-wrap items-center gap-2">
        <Badge tone={statusTone(job.status)} className="gap-1">
          {job.status === "running" && <Spinner className="size-2.5" />}
          {job.status === "succeeded" && <CheckCircle2 className="size-3" aria-hidden="true" />}
          {job.status === "failed" && <XCircle className="size-3" aria-hidden="true" />}
          {job.status === "cancelled" && <CircleSlash className="size-3" aria-hidden="true" />}
          {statusLabel(job)}
        </Badge>
        <Badge tone="outline">{KIND_LABEL[job.kind] ?? job.kind}</Badge>
        {job.result && (
          <Badge tone={job.result.kind === "skill" ? "neutral" : "primary"}>
            {packKindLabel(job.result.kind)}
            {job.result.kind !== "skill" ? ` · ${formatNumber(job.result.subSkills)} 子技能` : ""}
          </Badge>
        )}
        <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-muted-foreground" title={job.source}>
          {job.source}
        </span>
        {active && (
          <Button
            variant="outline"
            size="sm"
            className="h-6 shrink-0 px-2 text-[11px]"
            loading={busy}
            onClick={() => void cancelInstallJob(job.id)}
          >
            取消
          </Button>
        )}
        {job.status === "failed" && /^https?:\/\//i.test(job.source) && (
          <Button
            variant="outline"
            size="sm"
            className="h-6 shrink-0 px-2 text-[11px]"
            onClick={() => openExternal(job.source)}
          >
            <ExternalLink className="size-3" aria-hidden="true" />
            打开来源页面
          </Button>
        )}
      </div>

      {job.message && (
        <div className={cn("mt-1.5 break-words", job.status === "failed" ? "text-risk-high" : "text-foreground/85")}>
          {job.message}
        </div>
      )}

      {showProgress && (
        <div className="mt-2">
          <div
            className="h-1.5 w-full overflow-hidden rounded-full bg-muted"
            role="progressbar"
            aria-label={`安装进度 ${percent ?? "未知"}`}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={percent ?? undefined}
          >
            <div
              className={cn(
                "h-full rounded-full bg-primary transition-all duration-200",
                percent === null && "w-1/3 animate-pulse",
              )}
              style={percent === null ? undefined : { width: `${percent}%` }}
            />
          </div>
          {percent !== null && (
            <div className="mt-1 text-right font-tabular text-[10.5px] text-muted-foreground">{percent}%</div>
          )}
        </div>
      )}

      {job.hint && (
        <div
          className={cn(
            "mt-2 rounded-lg border px-2.5 py-1.5 text-[11.5px] leading-relaxed",
            job.status === "failed"
              ? "border-destructive/20 bg-card/70 text-muted-foreground"
              : "border-border/70 bg-card/70 text-muted-foreground",
          )}
        >
          {job.hint}
        </div>
      )}
    </div>
  );
}

export default function InstallJobsDialog() {
  const open = useAppStore((s) => s.jobsOpen);
  const jobs = useAppStore((s) => s.installJobs);
  const closeJobs = useAppStore((s) => s.closeJobs);
  const clearFinishedJobs = useAppStore((s) => s.clearFinishedJobs);
  const [clearing, setClearing] = useState(false);

  if (!open) return null;
  const finishedCount = jobs.filter((job) => TERMINAL.has(job.status)).length;
  const activeCount = jobs.length - finishedCount;
  const ordered = jobs.slice().reverse();

  const clearFinished = async () => {
    if (clearing) return;
    setClearing(true);
    try {
      await clearFinishedJobs();
    } finally {
      setClearing(false);
    }
  };

  return (
    <Dialog open onOpenChange={(next) => !next && closeJobs()}>
      <DialogContent
        className="w-[min(94vw,720px)]"
        title={
          <span className="flex items-center gap-2">
            <span className="grid size-7 place-items-center rounded-lg bg-accent text-accent-foreground">
              <ListTodo className="size-4" aria-hidden="true" />
            </span>
            <span className="flex items-center gap-2">
              安装任务
              <span className="font-tabular text-xs font-normal text-muted-foreground">
                {jobs.length === 0
                  ? "暂无任务"
                  : activeCount > 0
                    ? `${activeCount} 个进行中 · 共 ${jobs.length} 个`
                    : `共 ${jobs.length} 个`}
              </span>
            </span>
          </span>
        }
        description="GitHub 链接安装在后台按顺序执行，页面可继续正常操作；关闭此窗口不会中断任务，进度与结果会保留在这里。失败的任务会给出原因与手动安装指引。"
      >
        {jobs.length === 0 ? (
          <div className="flex flex-col items-center gap-2 rounded-xl border border-dashed border-border bg-background/35 px-4 py-8 text-center text-[12.5px] leading-relaxed text-muted-foreground">
            <PackagePlus className="size-5 text-muted-foreground/70" aria-hidden="true" />
            暂无安装任务。在「安装技能 → GitHub 链接」中粘贴仓库链接后，后台任务会出现在这里，可查看进度或取消。
          </div>
        ) : (
          <div className="max-h-[58vh] space-y-2 overflow-y-auto pr-1">
            {ordered.map((job) => (
              <JobRow key={job.id} job={job} />
            ))}
          </div>
        )}

        <div className="mt-4 flex items-center justify-end gap-2 border-t border-border/70 pt-3">
          <span className="mr-auto text-[11px] text-muted-foreground">
            SkillManager 只检测依赖，不会自动安装任何依赖。
          </span>
          <Button
            variant="outline"
            size="sm"
            disabled={finishedCount === 0 || clearing}
            loading={clearing}
            onClick={() => void clearFinished()}
          >
            清除已完成
          </Button>
          <Button size="sm" onClick={closeJobs}>
            关闭
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}