import { Info, ShieldAlert } from "lucide-react";

import { useAppStore } from "@/store/useAppStore";

import { Badge, Button, Dialog, DialogContent } from "./ui/primitives";

const KIND_LABEL: Record<string, string> = {
  builtin: "内置技能",
  plugin: "插件技能",
  existing: "已有目录技能",
};

function skipReasonLabel(reason: string): { text: string; tone: "warning" | "danger" | "neutral" } {
  switch (reason) {
    case "builtin_identical":
    case "existing_identical":
      return { text: "内容完全一致，无需重复挂载", tone: "neutral" };
    case "builtin_conflict":
      return { text: "同名内置技能且内容不同，已跳过", tone: "danger" };
    case "existing_conflict":
      return { text: "同名已有技能且内容不同，已跳过", tone: "warning" };
    default:
      return { text: reason, tone: "neutral" };
  }
}

export function DuplicateSkipDialog() {
  const skips = useAppStore((s) => s.duplicateDialog);
  const agents = useAppStore((s) => s.agents);
  const close = useAppStore((s) => s.closeDuplicateDialog);

  if (!skips || skips.length === 0) return null;

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) close();
      }}
    >
      <DialogContent
        className="w-[min(92vw,620px)]"
        title={
          <span className="flex items-center gap-2">
            <span className="grid size-7 place-items-center rounded-lg bg-warning-bg text-warning">
              <ShieldAlert className="size-4" aria-hidden="true" />
            </span>
            已跳过重复或内置技能
          </span>
        }
        description="以下目标中已经存在同名或内容相同的技能，本次没有为其创建目录联接，也没有修改任何内置或已有技能。"
      >
        <div className="max-h-[50vh] space-y-2 overflow-y-auto pr-1">
          {skips.map((skip, index) => {
            const agentLabel = agents.find((a) => a.id === skip.agentId)?.label ?? skip.agentId;
            const reason = skipReasonLabel(skip.reason);
            return (
              <div key={`${skip.agentId}-${skip.slug}-${index}`} className="rounded-xl border border-border/80 bg-background/40 p-3">
                <div className="flex flex-wrap items-center gap-1.5">
                  <span className="text-[13px] font-semibold">{skip.name}</span>
                  <span className="text-muted-foreground">→</span>
                  <Badge tone="primary">{agentLabel}</Badge>
                  <Badge tone="outline">{KIND_LABEL[skip.existingKind] ?? skip.existingKind}</Badge>
                  <Badge tone={reason.tone}>{reason.text}</Badge>
                </div>
                <div className="mt-1.5 break-all font-mono text-[11px] text-muted-foreground">
                  已有技能：{skip.existingName} · {skip.existingPath}
                </div>
              </div>
            );
          })}
        </div>
        <div className="mt-4 flex items-start gap-2 rounded-xl bg-muted/45 px-3.5 py-2.5 text-[11.5px] leading-relaxed text-muted-foreground">
          <Info className="mt-0.5 size-3.5 shrink-0 text-primary/75" aria-hidden="true" />
          <span>
            其余目标已按正常流程处理。你可以在顶栏「探查内置技能」中只读查看这些已有技能；本应用没有任何修改或删除内置技能的入口。
          </span>
        </div>
        <div className="mt-4 flex justify-end">
          <Button onClick={close} autoFocus>
            知道了
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
