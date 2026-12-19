import { AlertTriangle, Info } from "lucide-react";

import { useAppStore } from "@/store/useAppStore";

import { Button, Dialog, DialogContent } from "./ui/primitives";

export function ConfirmDialog() {
  const confirm = useAppStore((s) => s.confirm);
  const pending = useAppStore((s) => s.confirmPending);
  const closeConfirm = useAppStore((s) => s.closeConfirm);
  const acceptConfirm = useAppStore((s) => s.acceptConfirm);

  if (!confirm) return null;
  const destructive = Boolean(confirm.destructive);
  const Icon = destructive ? AlertTriangle : Info;

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) closeConfirm();
      }}
    >
      <DialogContent
        hideClose
        title={
          <span className="flex items-center gap-2">
            <span
              className={
                destructive
                  ? "grid size-7 place-items-center rounded-lg bg-risk-high-bg text-risk-high"
                  : "grid size-7 place-items-center rounded-lg bg-accent text-accent-foreground"
              }
            >
              <Icon className="size-4" aria-hidden="true" />
            </span>
            {confirm.title}
          </span>
        }
        description={<span className="block whitespace-pre-line pl-9">{confirm.description}</span>}
      >
        <div className="mt-5 flex items-center justify-end gap-2">
          <Button variant="outline" onClick={closeConfirm} disabled={pending}>
            {confirm.cancelLabel ?? "取消"}
          </Button>
          <Button
            variant={destructive ? "destructive" : "default"}
            loading={pending}
            onClick={() => void acceptConfirm()}
            autoFocus
          >
            {confirm.confirmLabel}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
