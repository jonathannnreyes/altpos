import { ScanBarcode } from "lucide-react";
import { useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { Badge } from "@/components/ui/badge";
import { Input } from "@/components/ui/field";
import type { PoStatus, Product } from "@/lib/api";
import { cn } from "@/lib/utils";

const TONE: Record<PoStatus, "neutral" | "info" | "warning" | "success" | "danger"> = {
  draft: "neutral",
  ordered: "info",
  partial: "warning",
  received: "success",
  cancelled: "danger",
};

export function PoStatusBadge({ status }: { status: PoStatus }) {
  const { t } = useTranslation();
  return <Badge tone={TONE[status]}>{t(`purchasing.statusName.${status}`)}</Badge>;
}

/**
 * Scan a barcode or type a SKU / name. Enter with an exact barcode or SKU
 * adds it at once (scanners send Enter); otherwise pick from the matches.
 */
export function ProductPicker({
  products,
  onPick,
  autoFocus,
}: {
  products: Product[];
  onPick: (p: Product) => void;
  autoFocus?: boolean;
}) {
  const { t } = useTranslation();
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const input = useRef<HTMLInputElement>(null);

  const matches = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return [];
    const words = q.split(/\s+/);
    return products
      .filter((p) => {
        const hay = `${p.name} ${p.sku} ${p.barcode ?? ""}`.toLowerCase();
        return words.every((w) => hay.includes(w));
      })
      .slice(0, 8);
  }, [products, query]);

  const pick = (p: Product) => {
    onPick(p);
    setQuery("");
    setActive(0);
    input.current?.focus();
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((i) => Math.min(i + 1, Math.max(matches.length - 1, 0)));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((i) => Math.max(i - 1, 0));
    } else if (e.key === "Enter") {
      e.preventDefault();
      const code = query.trim().toLowerCase();
      const exact = products.find(
        (p) => p.barcode?.toLowerCase() === code || p.sku.toLowerCase() === code,
      );
      const chosen = exact ?? matches[active];
      if (chosen) pick(chosen);
    } else if (e.key === "Escape") {
      setQuery("");
    }
  };

  return (
    <div className="relative">
      <ScanBarcode
        className="pointer-events-none absolute top-1/2 left-3 size-5 -translate-y-1/2 text-muted-foreground"
        aria-hidden="true"
      />
      <Input
        ref={input}
        value={query}
        autoFocus={autoFocus}
        onChange={(e) => {
          setQuery(e.target.value);
          setActive(0);
        }}
        onKeyDown={onKeyDown}
        placeholder={t("purchasing.scanOrSearch")}
        aria-label={t("purchasing.scanOrSearch")}
        className="pl-10"
        role="combobox"
        aria-expanded={matches.length > 0}
        aria-controls="po-product-matches"
        autoComplete="off"
      />
      {matches.length > 0 && (
        <ul
          id="po-product-matches"
          role="listbox"
          className="absolute z-20 mt-1 max-h-80 w-full overflow-auto rounded-xl border border-border bg-surface-raised p-1 shadow-lg"
        >
          {matches.map((p, i) => (
            <li key={p.id} role="option" aria-selected={i === active}>
              <button
                type="button"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => pick(p)}
                className={cn(
                  "flex w-full items-center justify-between gap-3 rounded-lg px-3 py-2 text-left text-sm",
                  i === active ? "bg-brand-soft text-brand-soft-foreground" : "hover:bg-muted",
                )}
              >
                <span className="min-w-0 truncate font-medium">{p.name}</span>
                <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
                  {p.sku}
                  {p.barcode ? ` · ${p.barcode}` : ""}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
