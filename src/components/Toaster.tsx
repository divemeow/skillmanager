import { AlertCircle, CheckCircle2, Info, LoaderCircle, X } from "lucide-react";

import { cn } from "@/lib/utils";
import { useAppStore } from "@/store/useAppStore";

const ICONS = {
  success: CheckCircle2,
  error: AlertCircle,
  info: Info,
  pending: LoaderCircle,
} as const;

export function Toaster() {
  const toasts = useAppStore((s) => s.toasts);
  const dismissToast = useAppStore((s) => s.dismissToast);

  return (
    <div
      aria-live="polite"
      aria-atomic="false"
      className="pointer-events-none fixed bottom-5 right-5 z-[100] flex w-[360px] max-w-[calc(100vw-2rem)] flex-col gap-2"
    >
      {toasts.map((toast) => {
        const Icon = ICONS[toast.kind];
        return (
          <div
            key={toast.id}
            role={toast.kind === "error" ? "alert" : "status"}
            className={cn(
              "pointer-events-auto flex items-start gap-2.5 rounded-xl border bg-popover/95 p-3 pr-2 text-foreground shadow-xl backdrop-blur-md animate-slide-up",
              toast.kind === "error" ? "border-destructive/35" : "border-border/90",
            )}
          >
            <Icon
              className={cn(
                "mt-0.5 size-4 shrink-0",
                toast.kind === "success" && "text-success",
                toast.kind === "error" && "text-destructive",
                toast.kind === "info" && "text-primary",
                toast.kind === "pending" && "animate-spin text-primary",
              )}
              aria-hidden="true"
            />
            <div className="min-w-0 flex-1">
              <div className="text-[13px] font-semibold leading-snug">{toast.title}</div>
              {toast.message && (
                <div className="mt-0.5 break-words text-xs leading-relaxed text-muted-foreground">
                  {toast.message}
                </div>
              )}
            </div>
            <button
              type="button"
              aria-label="关闭通知"
              onClick={() => dismissToast(toast.id)}
              className="grid size-6 shrink-0 place-items-center rounded-md text-muted-foreground outline-none transition hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
            >
              <X className="size-3.5" aria-hidden="true" />
            </button>
          </div>
        );
      })}
    </div>
  );
}
