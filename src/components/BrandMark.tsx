import { Layers3 } from "lucide-react";

import { cn } from "@/lib/utils";

export function BrandMark({ className }: { className?: string }) {
  return (
    <span
      className={cn(
        "relative grid size-7 shrink-0 place-items-center rounded-[9px] bg-primary text-primary-foreground shadow-sm ring-1 ring-black/10",
        className,
      )}
      aria-hidden="true"
    >
      <Layers3 className="size-4" strokeWidth={2.25} />
      <span className="absolute right-1 top-1 size-1.5 rounded-full bg-warning ring-2 ring-primary" />
    </span>
  );
}
