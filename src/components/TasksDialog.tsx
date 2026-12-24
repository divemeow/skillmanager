import { useState } from "react";
import {
  CheckCircle2,
  CircleSlash,
  ExternalLink,
  ListTodo,
  PackagePlus,
  RotateCcw,
  XCircle,
} from "lucide-react";

import type { BackgroundTask } from "@/lib/types";
import { cn, formatNumber, packKindLabel } from "@/lib/utils";
import { pendingKey, useAppStore } from "@/store/useAppStore";

import { Badge, Button, Dialog, DialogContent, Spinner } from "./ui/primitives";

const TERMINAL = new Set(["succeeded", "failed", "cancelled"]);

const TYPE_LABEL: Record<string, string> = {
  install: "安装技能 / 技能包",
  skill_update_scan: "扫描技能更新",
  skill_update: "更新技能",
  skill_rollback: "回滚技能版本",
  app_update_download: "下载应用更新",
  agent_scan: "扫描挂载目标",
  probe_scan: "探查内置技能",
};

function statusTone(status: string): "neutral" | "primary" | "success" | "danger" | "outline" {
  if (status === "running") return "primary";
  if (status === "succeeded") return "success";
  if (status === "failed") return "danger";
  if (status === "cancelled") return "neutral";
  return "outline";
}

function statusLabel(task: BackgroundTask): string {
  if (task.status === "running") return task.phase || "进行中";
  if (task.status === "queued") return task.phase || "排队中";
  if (task.status === "succeeded") return "已完成";
  if (task.status === "failed") return "失败";
  if (task.status === "cancelled") return "已取消";
  return task.status;
}

function TaskRow({ task }: { task: BackgroundTask }) {
  const pending = useAppStore((s) => s.pending);
  const cancelTask = useAppStore((s) => s.cancelTask);
  const retryTask = useAppStore((s) => s.retryTask);
  const openExternal = useAppStore((s) => s.openExternal);
  const cancelBusy = Boolean(pending[pendingKey("taskCancel", task.id)]);
  const retryBusy = Boolean(pending[pendingKey("taskRetry", task.id)]);
  const active = !TERMINAL.has(task.status);
  const showProgress = task.status === "running";
  const percent =
    task.progress !== null && task.progress !== undefined
      ? Math.max(0, Math.min(100, Math.round(task.progress * 100)))
      : null;
  const labelText = task.source || task.title;

  return (
    <div
      data-testid="task-row"
      data-task-type={task.taskType}
      data-task-status={task.status}
      className={cn(
        "rounded-xl border px-3.5 py-3 text-[12px] leading-relaxed",
        task.status === "failed"
          ? "border-destructive/25 bg-risk-high-bg/40"
          : task.status === "succeeded"
            ? "border-success/25 bg-success-bg/30"
            : "border-border/80 bg-background/40",
      )}
    >
      <div className="flex flex-wrap items-center gap-2">
        <Badge tone={statusTone(task.status)} className="gap-1">
          {task.status === "running" && <Spinner className="size-2.5" />}
          {task.status === "succeeded" && <CheckCircle2 className="size-3" aria-hidden="true" />}
          {task.status === "failed" && <XCircle className="size-3" aria-hidden="true" />}
          {task.status === "cancelled" && <CircleSlash className="size-3" aria-hidden="true" />}
          {statusLabel(task)}
        </Badge>
        <Badge tone="outline">{TYPE_LABEL[task.taskType] ?? task.taskType}</Badge>
        {task.retryCount > 0 && (
          <Badge tone="warning" className="font-tabular">
            重试 {task.retryCount}/{task.maxRetries}
          </Badge>
        )}
        {task.result && (
          <Badge tone={task.result.kind === "skill" ? "neutral" : "primary"}>
            {packKindLabel(task.result.kind)}
            {task.result.kind !== "skill" ? ` · ${formatNumber(task.result.subSkills)} 子技能` : ""}
          </Badge>
        )}
        <span className="min-w-0 flex-1 truncate font-mono text-[11px] text-muted-foreground" title={labelText}>
          {labelText}
        </span>
        {active && (
          <Button
            variant="outline"
            size="sm"
            className="h-6 shrink-0 px-2 text-[11px]"
            loading={cancelBusy}
            onClick={() => void cancelTask(task.id)}
          >
            取消
          </Button>
        )}
        {(task.status === "failed" || task.status === "cancelled") && (
          <Button
            variant="outline"
            size="sm"
            className="h-6 shrink-0 px-2 text-[11px]"
            loading={retryBusy}
            onClick={() => void retryTask(task.id)}
          >
            <RotateCcw className="size-3" aria-hidden="true" />
            重试
          </Button>
        )}
        {task.status === "failed" && /^https?:\/\//i.test(task.source) && (
          <Button
            variant="outline"
            size="sm"
            className="h-6 shrink-0 px-2 text-[11px]"
            onClick={() => openExternal(task.source)}
          >
            <ExternalLink className="size-3" aria-hidden="true" />
            打开来源页面
          </Button>
        )}
      </div>

      {task.message && (
        <div className={cn("mt-1.5 break-words", task.status === "failed" ? "text-risk-high" : "text-foreground/85")}>
          {task.message}
        </div>
      )}

      {showProgress && (
        <div className="mt-2">
          <div
            className="h-1.5 w-full overflow-hidden rounded-full bg-muted"
            role="progressbar"
            aria-label={`任务进度 ${percent ?? "未知"}`}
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

      {task.hint && (
        <div
          className={cn(
            "mt-2 rounded-lg border px-2.5 py-1.5 text-[11.5px] leading-relaxed",
            task.status === "failed"
              ? "border-destructive/20 bg-card/70 text-muted-foreground"
              : "border-border/70 bg-card/70 text-muted-foreground",
          )}
        >
          {task.hint}
        </div>
      )}
    </div>
  );
}

export default function TasksDialog() {
  const open = useAppStore((s) => s.tasksOpen);
  const tasks = useAppStore((s) => s.tasks);
  const closeTasks = useAppStore((s) => s.closeTasks);
  const clearFinishedTasks = useAppStore((s) => s.clearFinishedTasks);
  const [clearing, setClearing] = useState(false);

  if (!open) return null;
  const finishedCount = tasks.filter((task) => TERMINAL.has(task.status)).length;
  const activeCount = tasks.length - finishedCount;
  const ordered = tasks.slice().reverse();

  const clearFinished = async () => {
    if (clearing) return;
    setClearing(true);
    try {
      await clearFinishedTasks();
    } finally {
      setClearing(false);
    }
  };

  return (
    <Dialog open onOpenChange={(next) => !next && closeTasks()}>
      <DialogContent
        className="w-[min(94vw,760px)]"
        title={
          <span className="flex items-center gap-2">
            <span className="grid size-7 place-items-center rounded-lg bg-accent text-accent-foreground">
              <ListTodo className="size-4" aria-hidden="true" />
            </span>
            <span className="flex items-center gap-2">
              后台任务
              <span className="font-tabular text-xs font-normal text-muted-foreground">
                {tasks.length === 0
                  ? "暂无任务"
                  : activeCount > 0
                    ? `${activeCount} 个进行中 · 共 ${tasks.length} 个`
                    : `共 ${tasks.length} 个`}
              </span>
            </span>
          </span>
        }
        description="GitHub 安装、技能更新扫描、单个/批量技能更新与应用更新下载在网络通道串行执行；挂载目标扫描、内置技能探查与版本回滚在本地通道并行执行。关闭此窗口不会中断任务，进度与结果会保留在这里。"
      >
        {tasks.length === 0 ? (
          <div className="flex flex-col items-center gap-2 rounded-xl border border-dashed border-border bg-background/35 px-4 py-8 text-center text-[12.5px] leading-relaxed text-muted-foreground">
            <PackagePlus className="size-5 text-muted-foreground/70" aria-hidden="true" />
            暂无后台任务。GitHub 链接安装、技能更新与回滚、自动扫描更新、应用更新下载与目录扫描都会出现在这里，可查看进度、取消或重试。
          </div>
        ) : (
          <div className="max-h-[58vh] space-y-2 overflow-y-auto pr-1">
            {ordered.map((task) => (
              <TaskRow key={task.id} task={task} />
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
          <Button size="sm" onClick={closeTasks}>
            关闭
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
