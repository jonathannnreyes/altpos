import { useTranslation } from "react-i18next";

import type { VatType } from "@/lib/api";
import { cn } from "@/lib/utils";

import { Badge } from "./ui/badge";

export function VatBadge({ vat }: { vat: VatType }) {
  const { t } = useTranslation();
  const tone = vat === "VAT" ? "neutral" : vat === "EXEMPT" ? "info" : "warning";
  return <Badge tone={tone}>{t(`vat.${vat}`)}</Badge>;
}

export function CategoryDot({ color, className }: { color: string | null; className?: string }) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "inline-block size-2.5 shrink-0 rounded-full bg-muted-foreground/40",
        className,
      )}
      style={color ? { backgroundColor: color } : undefined}
    />
  );
}

/** Segmented control (single choice), touch-sized. */
export function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (v: T) => void;
  label: string;
}) {
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className="inline-flex w-full rounded-lg border border-border bg-muted p-1"
    >
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="radio"
          aria-checked={value === o.value}
          onClick={() => onChange(o.value)}
          className={cn(
            "h-9 flex-1 rounded-md px-3 text-sm font-medium transition-colors duration-150",
            value === o.value
              ? "bg-surface text-foreground shadow-sm"
              : "text-muted-foreground hover:text-foreground",
          )}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}
