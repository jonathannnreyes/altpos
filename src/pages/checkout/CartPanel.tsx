import {
  BadgePercent,
  ReceiptText,
  Minus,
  CirclePause,
  Play,
  Plus,
  ShoppingCart,
  TriangleExclamationPoint,
  X,
} from "lucide-react";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { Kbd } from "@/components/ui/kbd";
import { Skeleton } from "@/components/ui/skeleton";
import { formatPeso, formatQty } from "@/lib/format";
import { cn } from "@/lib/utils";

import type { Cart } from "./useCart";

interface Props {
  cart: Cart;
  onInc: (i: number) => void;
  onDec: (i: number) => void;
  onRemove: (i: number) => void;
  onQty: (i: number) => void;
  onDiscount: () => void;
  onHold: () => void;
  onRecall: () => void;
  onSales: () => void;
  onCancel: () => void;
  onCharge: () => void;
}

export function CartPanel(p: Props) {
  const { t } = useTranslation();
  const { cart } = p;
  const q = cart.quote;
  const t$ = q?.totals ?? cart.staleQuote?.totals ?? null;
  const listRef = useRef<HTMLUListElement>(null);

  // Keep the selected line in view.
  useEffect(() => {
    listRef.current
      ?.querySelector<HTMLElement>(`[data-index="${String(cart.selected)}"]`)
      ?.scrollIntoView({ block: "nearest" });
  }, [cart.selected, cart.lines.length]);

  const empty = cart.lines.length === 0;
  const discountLabel = cart.discount ? t(`discount.${cart.discount.kind}`) : null;

  return (
    <aside className="flex w-[clamp(340px,36vw,440px)] shrink-0 flex-col border-l border-border bg-surface">
      <div className="flex h-touch-lg shrink-0 items-center justify-between gap-2 border-b border-border px-4">
        <h2 className="font-semibold">{t("checkout.cart")}</h2>
        <div className="flex items-center gap-2">
          {discountLabel && (
            <Badge tone="brand">
              <BadgePercent /> {discountLabel}
            </Badge>
          )}
          <span className="text-sm text-muted-foreground tabular-nums">
            {t("cart.items", { count: cart.lines.length })}
          </span>
        </div>
      </div>

      {empty ? (
        <div className="flex min-h-0 flex-1 items-center justify-center">
          <EmptyState
            icon={ShoppingCart}
            title={t("checkout.cartEmpty")}
            description={t("checkout.cartEmptyHint")}
            className="py-6"
          />
        </div>
      ) : (
        <ul ref={listRef} className="min-h-0 flex-1 overflow-auto" aria-label={t("checkout.cart")}>
          {cart.lines.map((l, i) => {
            const priced = q?.lines[i];
            const warn = q?.stockWarnings.find((w) => w.productId === l.product.id);
            const sel = i === cart.selected;
            const unit = t(`units.${l.product.unit}`, { defaultValue: l.product.unit });
            return (
              <li
                key={l.key}
                data-index={i}
                className={cn(
                  "group flex flex-col gap-1 border-b border-border px-4 py-2.5 transition-colors",
                  sel ? "bg-brand-soft" : "hover:bg-muted/50",
                )}
                onClick={() => cart.setSelected(i)}
                aria-selected={sel}
              >
                <div className="flex items-start gap-2">
                  <span className="line-clamp-2 flex-1 text-sm leading-snug font-medium">
                    {l.product.name}
                  </span>
                  <span className="flex flex-col items-end">
                    {priced ? (
                      <>
                        <span className="text-sm font-semibold money">
                          {/* An amount discount shows once in the totals, not split per item. */}
                          {formatPeso(priced.discountKind === "AMOUNT" ? priced.gross : priced.net)}
                        </span>
                        {priced.discountKind !== "AMOUNT" &&
                          priced.discount + priced.vatExemption > 0 && (
                            <span className="text-xs money text-muted-foreground line-through">
                              {formatPeso(priced.gross)}
                            </span>
                          )}
                      </>
                    ) : (
                      <Skeleton className="h-4 w-14" />
                    )}
                  </span>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      p.onQty(i);
                    }}
                    className="rounded text-xs text-muted-foreground tabular-nums hover:text-foreground hover:underline"
                    aria-label={t("cart.changeQty", { name: l.product.name })}
                  >
                    {formatQty(l.qtyMilli)} {unit} × {formatPeso(l.product.priceCentavos)}
                  </button>
                  {warn && (
                    <span className="flex items-center gap-1 text-2xs font-medium text-warning-soft-foreground">
                      <TriangleExclamationPoint className="size-3" aria-hidden="true" />
                      {warn.requestedMilli > warn.availableMilli &&
                        t("cart.onlyInStock", { qty: formatQty(warn.availableMilli) })}
                      {warn.requestedMilli > warn.availableMilli && warn.expiredMilli > 0 && " · "}
                      {warn.expiredMilli > 0 &&
                        t("cart.expiredLotsWarn", { qty: formatQty(warn.expiredMilli) })}
                    </span>
                  )}
                  {priced?.discountKind && priced.discountKind !== "AMOUNT" && (
                    <span className="text-2xs font-medium text-brand-soft-foreground">
                      −{formatPeso(priced.discount + priced.vatExemption)}
                    </span>
                  )}
                  <span className="ml-auto flex items-center gap-1">
                    {!l.product.isWeighted && (
                      <>
                        <IconBtn label={t("cart.less")} onClick={() => p.onDec(i)}>
                          <Minus />
                        </IconBtn>
                        <IconBtn label={t("cart.more")} onClick={() => p.onInc(i)}>
                          <Plus />
                        </IconBtn>
                      </>
                    )}
                    <IconBtn label={t("cart.remove")} onClick={() => p.onRemove(i)} danger>
                      <X />
                    </IconBtn>
                  </span>
                </div>
              </li>
            );
          })}
        </ul>
      )}

      <div className="shrink-0 border-t border-border p-3 tall:p-4">
        {(cart.quoteError ?? q?.notices[0]) && (
          <p
            className={cn(
              "mb-2 rounded-lg px-3 py-2 text-xs",
              cart.quoteError
                ? "bg-danger-soft text-danger-soft-foreground"
                : "bg-warning-soft text-warning-soft-foreground",
            )}
            role="alert"
          >
            {cart.quoteError ?? q?.notices[0]}
          </p>
        )}
        <div className="flex flex-col gap-1 text-sm">
          <Row label={t("checkout.subtotal")} value={t$ ? formatPeso(t$.gross) : "—"} />
          {t$ && t$.vatExemption > 0 && (
            <Row label={t("cart.lessVat")} value={`−${formatPeso(t$.vatExemption)}`} accent />
          )}
          {t$ && t$.discount > 0 && (
            <Row
              label={t("cart.lessDiscount", { kind: discountLabel ?? "" })}
              value={`−${formatPeso(t$.discount)}`}
              accent
            />
          )}
          <Row label={t("cart.vatIncluded")} value={t$ ? formatPeso(t$.vat) : "—"} muted />
        </div>
        <div className="mt-1.5 flex items-end justify-between">
          <span className="text-sm font-medium text-muted-foreground">{t("checkout.total")}</span>
          <span className="text-display money">{formatPeso(t$?.total ?? 0)}</span>
        </div>

        <div className="mt-2 grid grid-cols-4 gap-1.5">
          <Action
            icon={BadgePercent}
            label={t("cart.discount")}
            k="F6"
            onClick={p.onDiscount}
            disabled={empty}
          />
          <Action
            icon={CirclePause}
            label={t("cart.hold")}
            k="F8"
            onClick={p.onHold}
            disabled={empty}
          />
          <Action icon={Play} label={t("cart.recall")} k="F9" onClick={p.onRecall} />
          <Action icon={ReceiptText} label={t("cart.sales")} k="F7" onClick={p.onSales} />
        </div>
        <div className="mt-2 flex gap-2">
          <Button
            variant="secondary"
            size="lg"
            className="px-3"
            onClick={p.onCancel}
            disabled={empty}
            aria-label={t("cart.cancelSale")}
          >
            <X />
          </Button>
          <Button
            size="lg"
            className="h-touch-lg flex-1 justify-between rounded-xl text-lg font-semibold tall:h-16"
            onClick={p.onCharge}
            disabled={empty || !q || Boolean(cart.quoteError)}
          >
            <span>{t("checkout.charge")}</span>
            <Kbd className="border-transparent bg-black/15 text-current">F12</Kbd>
          </Button>
        </div>
      </div>
    </aside>
  );
}

function Row({
  label,
  value,
  accent,
  muted,
}: {
  label: string;
  value: string;
  accent?: boolean;
  muted?: boolean;
}) {
  return (
    <div className={cn("flex justify-between", muted && "text-xs")}>
      <span className="text-muted-foreground">{label}</span>
      <span
        className={cn(
          "font-medium money",
          accent && "text-brand-soft-foreground",
          muted && "text-muted-foreground",
        )}
      >
        {value}
      </span>
    </div>
  );
}

function IconBtn({
  label,
  onClick,
  danger,
  children,
}: {
  label: string;
  onClick: () => void;
  danger?: boolean;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
      className={cn(
        "flex size-9 items-center justify-center rounded-lg border border-border bg-surface text-muted-foreground transition-colors [&_svg]:size-4",
        danger
          ? "hover:bg-danger-soft hover:text-danger-soft-foreground"
          : "hover:bg-muted hover:text-foreground",
      )}
    >
      {children}
    </button>
  );
}

function Action({
  icon: Icon,
  label,
  k,
  onClick,
  disabled,
}: {
  icon: typeof Play;
  label: string;
  k: string;
  onClick: () => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className="flex min-h-touch flex-col items-center justify-center gap-0.5 rounded-lg border border-border bg-surface px-1 py-1.5 text-2xs font-medium transition-colors hover:bg-muted disabled:opacity-40"
    >
      <Icon className="size-4" aria-hidden="true" />
      <span className="truncate">{label}</span>
      <span className="text-[10px] text-muted-foreground">{k}</span>
    </button>
  );
}
