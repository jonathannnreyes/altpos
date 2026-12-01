import type { HTMLAttributes } from "react";

import { cn } from "@/lib/utils";

/** Keyboard shortcut hint, e.g. <Kbd>F12</Kbd> */
export function Kbd({ className, ...props }: HTMLAttributes<HTMLElement>) {
  return (
    <kbd
      className={cn(
        "inline-flex h-5 min-w-5 items-center justify-center rounded-sm border border-border bg-surface px-1",
        "font-sans text-2xs font-semibold text-muted-foreground shadow-xs",
        className,
      )}
      {...props}
    />
  );
}
