import { PackageSearch, Search } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import type { KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { useUser } from "@/app/AuthProvider";
import { useManagerOverride } from "@/app/ManagerOverride";
import { usePageHints } from "@/app/PageMeta";
import { CategoryDot } from "@/components/catalog-bits";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { EmptyState } from "@/components/ui/empty-state";
import { Kbd } from "@/components/ui/kbd";
import { Skeleton } from "@/components/ui/skeleton";
import { useHotkeys } from "@/hooks/useHotkeys";
import { useScannerFocus } from "@/hooks/useScannerFocus";
import { api, errorMessage, hasRole } from "@/lib/api";
import type { CartLineInput, DiscountInput, Product, SaleSummary, Shift } from "@/lib/api";
import { formatPeso, formatQty } from "@/lib/format";
import { cn } from "@/lib/utils";

import { CartPanel } from "./checkout/CartPanel";
import { DiscountDialog } from "./checkout/DiscountDialog";
import { PaymentDialog } from "./checkout/PaymentDialog";
import { QtyDialog } from "./checkout/QtyDialog";
import {
  HoldDialog,
  OpenShiftDialog,
  RecallDialog,
  RecentSalesDialog,
} from "./checkout/SideDialogs";
import { useCart, toInput } from "./checkout/useCart";
import { useCatalogBrowser } from "./checkout/useCatalogBrowser";

type Modal =
  | { kind: "qty-add"; product: Product }
  | { kind: "qty-edit"; index: number }
  | { kind: "discount" }
  | { kind: "pay" }
  | { kind: "hold" }
  | { kind: "recall" }
  | { kind: "sales" }
  | { kind: "cancel" }
  | null;

export function CheckoutPage() {
  const [shift, setShift] = useState<Shift | null | undefined>(undefined);
  const loadShift = useCallback(() => {
    api.shiftCurrent().then(setShift, (e: unknown) => {
      toast.error(errorMessage(e));
      setShift(null);
    });
  }, []);
  useEffect(loadShift, [loadShift]);

  if (shift === undefined) {
    return (
      <div className="flex h-full items-center justify-center">
        <Skeleton className="h-40 w-80" />
      </div>
    );
  }
  if (shift === null) return <OpenShiftDialog onOpened={loadShift} />;
  return <Register />;
}

function Register() {
  const { t } = useTranslation();
  const user = useUser();
  const requestOverride = useManagerOverride();
  const scanRef = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState("");
  const [categoryId, setCategoryId] = useState<number | null>(null);
  const { categories, products, error } = useCatalogBrowser(query, categoryId);
  const cart = useCart();
  const [modal, setModal] = useState<Modal>(null);
  const [voidNeedsApproval, setVoidNeedsApproval] = useState(true);

  useEffect(() => {
    api.cartVoidNeedsApproval().then(setVoidNeedsApproval, () => undefined);
  }, []);

  useScannerFocus(scanRef, modal === null);

  // ---------------------------------------------------------------- approvals
  /** Audit removed quantity; cashiers need a manager when configured. */
  const approveVoid = async (lines: CartLineInput[], description: string): Promise<boolean> => {
    try {
      let token: string | null = null;
      if (voidNeedsApproval) {
        const grant = await requestOverride({
          action: "cart.void_line",
          description,
          scope: { lines },
        });
        if (!grant) return false;
        token = grant.token;
      }
      await api.cartVoidLines(lines, token);
      return true;
    } catch (e) {
      toast.error(errorMessage(e));
      return false;
    }
  };

  // ---------------------------------------------------------------- cart actions
  const addProduct = (p: Product) => {
    if (p.isWeighted) {
      setModal({ kind: "qty-add", product: p });
      return;
    }
    cart.add(p);
    if (p.trackStock && p.stockQtyMilli <= 0) {
      toast.warning(t("cart.outOfStockWarn", { name: p.name }));
    }
  };

  const changeQty = async (index: number, next: number) => {
    const line = cart.lines[index];
    if (!line || next === line.qtyMilli) return;
    if (next < line.qtyMilli) {
      const removed = line.qtyMilli - next;
      const ok = await approveVoid(
        [{ productId: line.product.id, qtyMilli: removed }],
        t("cart.reduceDesc", { name: line.product.name, qty: formatQty(removed) }),
      );
      if (!ok) return;
    }
    cart.setQty(index, next);
  };

  const removeLine = async (index: number) => {
    const line = cart.lines[index];
    if (!line) return;
    const ok = await approveVoid(
      [{ productId: line.product.id, qtyMilli: line.qtyMilli }],
      t("cart.removeDesc", { name: line.product.name }),
    );
    if (ok) cart.remove(index);
  };

  const cancelSale = async () => {
    const ok = await approveVoid(
      toInput(cart.lines),
      t("cart.cancelDesc", { count: cart.lines.length }),
    );
    if (!ok) return;
    if (cart.discount) void api.cartClearDiscount();
    cart.reset();
    toast.success(t("cart.cancelled"));
  };

  const applyDiscount = async (d: DiscountInput) => {
    try {
      let token: string | null = null;
      if (!hasRole(user, "manager")) {
        const quote = await api.checkoutQuote({
          lines: toInput(cart.lines),
          discount: d,
          payments: [],
        });
        const details =
          d.kind === "PERCENT"
            ? `${d.rate}%`
            : d.kind === "AMOUNT"
              ? d.amount
              : `${d.customerName} (${d.idNo})`;
        const grant = await requestOverride({
          action: "discount.apply",
          scope: { discount: d, lines: toInput(cart.lines) },
          description: t("discount.approveDesc", {
            kind: t(`discount.${d.kind}`),
            details,
            scope: t("discount.approveScope", {
              count: cart.lines.length,
              gross: formatPeso(quote.totals.gross),
              discount: formatPeso(quote.totals.discount),
              total: formatPeso(quote.totals.total),
            }),
          }),
        });
        if (!grant) return;
        token = grant.token;
      }
      await api.cartAuthorizeDiscount(d, toInput(cart.lines), token);
      cart.setDiscount(d);
      setModal(null);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  const removeDiscount = () => {
    cart.setDiscount(null);
    void api.cartClearDiscount();
    setModal(null);
  };

  const hold = async (label: string) => {
    try {
      await api.heldSave(label, toInput(cart.lines));
      if (cart.discount) void api.cartClearDiscount();
      cart.reset();
      setModal(null);
      toast.success(t("hold.done"));
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  const recall = async (held: { id: number; lines: CartLineInput[] }) => {
    if (cart.lines.length > 0) {
      toast.error(t("recall.finishFirst"));
      return;
    }
    try {
      const lines = await api.heldTake(held.id);
      const prods = await api.productsByIds([...new Set(lines.map((l) => l.productId))]);
      cart.load(lines, prods);
      setModal(null);
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  const voidSale = async (sale: SaleSummary, reason: string): Promise<boolean> => {
    try {
      let token: string | null = null;
      if (!hasRole(user, "manager")) {
        const grant = await requestOverride({
          action: "sale.void",
          scope: { saleId: sale.id, reason },
          description: t("recent.approveDesc", { doc: sale.docNo, total: formatPeso(sale.total) }),
          reason,
        });
        if (!grant) return false;
        token = grant.token;
      }
      const r = await api.saleVoid(sale.id, reason, token);
      toast.success(t("recent.voided", { doc: r.originalDocNo, void: r.voidDocNo }));
      return true;
    } catch (e) {
      toast.error(errorMessage(e));
      return false;
    }
  };

  const refundSale = async (sale: SaleSummary, reason: string): Promise<boolean> => {
    try {
      let token: string | null = null;
      if (!hasRole(user, "manager")) {
        const grant = await requestOverride({
          action: "sale.refund",
          scope: { saleId: sale.id, reason },
          description: t("recent.refundApproveDesc", {
            doc: sale.docNo,
            total: formatPeso(sale.total),
          }),
          reason,
        });
        if (!grant) return false;
        token = grant.token;
      }
      const result = await api.saleRefund(sale.id, reason, token);
      toast.success(
        t("recent.refunded", {
          doc: result.originalDocNo,
          refund: result.refundDocNo,
        }),
      );
      return true;
    } catch (e) {
      toast.error(errorMessage(e));
      return false;
    }
  };

  const salePrinted = (sale: SaleSummary) => {
    toast.success(t("recent.printed", { doc: sale.docNo }));
  };

  const charge = () => {
    if (cart.lines.length > 0 && cart.quote && !cart.quoteError) setModal({ kind: "pay" });
  };

  // ---------------------------------------------------------------- keyboard
  const sel = cart.selected;
  const selLine = cart.lines[sel];
  const idle = modal === null;
  useHotkeys(
    {
      F2: () => scanRef.current?.focus(),
      F4: () => {
        if (selLine) setModal({ kind: "qty-edit", index: sel });
      },
      F6: () => {
        if (cart.lines.length) setModal({ kind: "discount" });
      },
      F7: () => setModal({ kind: "sales" }),
      F8: () => {
        if (cart.lines.length) setModal({ kind: "hold" });
      },
      F9: () => setModal({ kind: "recall" }),
      F12: charge,
    },
    { enabled: idle },
  );
  usePageHints([
    { keys: "F2", label: t("shortcuts.scan") },
    { keys: "+/−", label: t("shortcuts.qty") },
    { keys: "F6", label: t("shortcuts.discount") },
    { keys: "F7", label: t("cart.sales") },
    { keys: "F8", label: t("shortcuts.hold") },
    { keys: "F9", label: t("shortcuts.recall") },
    { keys: "Del", label: t("shortcuts.void") },
    { keys: "F12", label: t("shortcuts.charge") },
  ]);

  /** The scan box is always focused: handle scans and cart keys here. */
  const onScanKey = async (e: KeyboardEvent<HTMLInputElement>) => {
    // Never act on keystrokes meant for a dialog (defense in depth vs. focus slips).
    if (modal !== null || document.querySelector('[role="dialog"], [role="alertdialog"]')) {
      e.preventDefault();
      return;
    }
    const emptyQuery = query === "";
    if (e.key === "Escape") {
      setQuery("");
      return;
    }
    if (emptyQuery && selLine) {
      if (e.key === "+" || e.key === "=") {
        e.preventDefault();
        if (selLine.product.isWeighted) setModal({ kind: "qty-edit", index: sel });
        else void changeQty(sel, selLine.qtyMilli + 1000);
        return;
      }
      if (e.key === "-") {
        e.preventDefault();
        if (selLine.product.isWeighted) setModal({ kind: "qty-edit", index: sel });
        else if (selLine.qtyMilli > 1000) void changeQty(sel, selLine.qtyMilli - 1000);
        return;
      }
      if (e.key === "Delete") {
        e.preventDefault();
        void removeLine(sel);
        return;
      }
      if (e.key === "ArrowUp" || e.key === "ArrowDown") {
        e.preventDefault();
        const d = e.key === "ArrowUp" ? -1 : 1;
        cart.setSelected(Math.max(0, Math.min(cart.lines.length - 1, sel + d)));
        return;
      }
    }
    if (e.key !== "Enter") return;
    e.preventDefault();
    const code = query.trim();
    if (!code) {
      charge();
      return;
    }
    try {
      const found = await api.productsLookup(code);
      const only = products?.length === 1 ? products[0] : undefined;
      const pick = found ?? only;
      if (pick) {
        setQuery("");
        addProduct(pick);
      } else {
        toast.error(t("checkout.notFound", { code }));
      }
    } catch (err) {
      toast.error(errorMessage(err));
    }
  };

  const qtyEditLine = modal?.kind === "qty-edit" ? cart.lines[modal.index] : undefined;

  return (
    <div className="flex h-full min-h-0">
      <section className="flex min-w-0 flex-1 flex-col gap-3 p-4">
        <div className="relative">
          <Search
            className="pointer-events-none absolute top-1/2 left-4 size-5 -translate-y-1/2 text-muted-foreground"
            aria-hidden="true"
          />
          <input
            ref={scanRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => void onScanKey(e)}
            placeholder={t("checkout.searchPlaceholder")}
            aria-label={t("checkout.searchPlaceholder")}
            autoComplete="off"
            spellCheck={false}
            className="h-touch-lg w-full rounded-xl border border-input bg-surface pr-16 pl-12 text-base shadow-xs transition-shadow duration-150 placeholder:text-muted-foreground focus:border-ring focus:ring-4 focus:ring-ring/20 focus:outline-none"
          />
          <Kbd className="absolute top-1/2 right-4 -translate-y-1/2">F2</Kbd>
        </div>

        <div
          className="no-scrollbar flex gap-2 overflow-x-auto"
          role="tablist"
          aria-label={t("products.category")}
        >
          {[null, ...categories].map((c) => {
            const id = c?.id ?? null;
            const active = categoryId === id;
            return (
              <button
                key={id ?? "all"}
                type="button"
                role="tab"
                aria-selected={active}
                onClick={() => setCategoryId(id)}
                className={cn(
                  "flex h-touch shrink-0 items-center gap-2 rounded-full border px-4 text-sm font-medium transition-colors duration-150",
                  active
                    ? "border-transparent bg-primary text-primary-foreground"
                    : "border-border bg-surface text-foreground hover:bg-muted",
                )}
              >
                {c && <CategoryDot color={c.color} />}
                {c ? c.name : t("checkout.allCategories")}
              </button>
            );
          })}
        </div>

        <ProductGrid
          products={products}
          error={error}
          filtered={query !== "" || categoryId !== null}
          onPick={addProduct}
        />
      </section>

      <CartPanel
        cart={cart}
        onInc={(i) => {
          const l = cart.lines[i];
          if (l) void changeQty(i, l.qtyMilli + 1000);
        }}
        onDec={(i) => {
          const l = cart.lines[i];
          if (l && l.qtyMilli > 1000) void changeQty(i, l.qtyMilli - 1000);
          else void removeLine(i);
        }}
        onRemove={(i) => void removeLine(i)}
        onQty={(i) => setModal({ kind: "qty-edit", index: i })}
        onDiscount={() => setModal({ kind: "discount" })}
        onHold={() => setModal({ kind: "hold" })}
        onRecall={() => setModal({ kind: "recall" })}
        onSales={() => setModal({ kind: "sales" })}
        onCancel={() => setModal({ kind: "cancel" })}
        onCharge={charge}
      />

      {modal?.kind === "qty-add" && (
        <QtyDialog
          product={modal.product}
          initialMilli={null}
          onClose={() => setModal(null)}
          onApply={(q) => {
            cart.add(modal.product, q);
            setModal(null);
          }}
        />
      )}
      {modal?.kind === "qty-edit" && qtyEditLine && (
        <QtyDialog
          product={qtyEditLine.product}
          initialMilli={qtyEditLine.qtyMilli}
          onClose={() => setModal(null)}
          onApply={(q) => {
            setModal(null);
            void changeQty(modal.index, q);
          }}
        />
      )}
      {modal?.kind === "discount" && (
        <DiscountDialog
          current={cart.discount}
          onApply={(d) => void applyDiscount(d)}
          onRemove={removeDiscount}
          onClose={() => setModal(null)}
        />
      )}
      {modal?.kind === "pay" && cart.quote && (
        <PaymentDialog
          input={{ lines: toInput(cart.lines), discount: cart.discount }}
          total={cart.quote.totals.total}
          onPosted={() => undefined}
          onNewSale={() => {
            cart.reset();
            setModal(null);
          }}
          onClose={() => setModal(null)}
        />
      )}
      {modal?.kind === "hold" && <HoldDialog onHold={hold} onClose={() => setModal(null)} />}
      {modal?.kind === "recall" && (
        <RecallDialog onRecall={recall} onClose={() => setModal(null)} />
      )}
      {modal?.kind === "sales" && (
        <RecentSalesDialog
          onVoid={voidSale}
          onRefund={refundSale}
          onPrinted={salePrinted}
          onClose={() => setModal(null)}
        />
      )}
      <ConfirmDialog
        open={modal?.kind === "cancel"}
        onOpenChange={(o) => {
          if (!o) setModal(null);
        }}
        title={t("cart.cancelTitle")}
        description={t("cart.cancelBody")}
        confirmLabel={t("cart.cancelSale")}
        destructive
        onConfirm={() => {
          setModal(null);
          void cancelSale();
        }}
      />
    </div>
  );
}

const GRID =
  "grid min-h-0 flex-1 auto-rows-min grid-cols-[repeat(auto-fill,minmax(140px,1fr))] gap-2.5 overflow-auto pb-1";

function ProductGrid({
  products,
  error,
  filtered,
  onPick,
}: {
  products: Product[] | null;
  error: string | null;
  filtered: boolean;
  onPick: (p: Product) => void;
}) {
  const { t } = useTranslation();
  if (error) {
    return <EmptyState icon={PackageSearch} title={t("common.error")} description={error} />;
  }
  if (products === null) {
    return (
      <div className={GRID}>
        {Array.from({ length: 12 }, (_, i) => (
          <div
            key={i}
            className="flex flex-col gap-2 rounded-xl border border-border bg-surface p-3"
          >
            <Skeleton className="h-10 w-full" />
            <Skeleton className="h-4 w-1/2" />
          </div>
        ))}
      </div>
    );
  }
  if (products.length === 0) {
    return filtered ? (
      <EmptyState
        icon={PackageSearch}
        title={t("checkout.noResults")}
        description={t("checkout.noResultsHint")}
      />
    ) : (
      <EmptyState
        icon={PackageSearch}
        title={t("checkout.emptyCatalog")}
        description={t("checkout.emptyCatalogHint")}
      />
    );
  }
  return (
    <div className={GRID}>
      {products.map((p) => {
        const out = p.trackStock && p.stockQtyMilli <= 0;
        const unit = t(`units.${p.unit}`, { defaultValue: p.unit });
        return (
          <button
            key={p.id}
            type="button"
            onClick={() => onPick(p)}
            className="relative flex min-h-24 flex-col justify-between gap-2 overflow-hidden rounded-xl border border-border bg-surface p-3 pl-4 text-left shadow-xs transition-[background-color,transform,box-shadow] duration-150 hover:bg-muted/60 hover:shadow-sm active:scale-[0.98]"
          >
            <span
              aria-hidden="true"
              className="absolute inset-y-0 left-0 w-1"
              style={{ backgroundColor: p.categoryColor ?? "var(--border)" }}
            />
            <span className="line-clamp-2 text-sm leading-snug font-medium">{p.name}</span>
            <span className="flex items-end justify-between gap-2">
              <span className="flex flex-col">
                <span className="text-base font-semibold money">{formatPeso(p.priceCentavos)}</span>
                <span className="text-2xs text-muted-foreground">/{unit}</span>
              </span>
              {p.trackStock && (
                <span
                  className={cn(
                    "rounded-md px-1.5 py-0.5 text-2xs font-medium tabular-nums",
                    out
                      ? "bg-danger-soft text-danger-soft-foreground"
                      : p.isLowStock
                        ? "bg-warning-soft text-warning-soft-foreground"
                        : "text-muted-foreground",
                  )}
                  title={
                    out
                      ? t("checkout.outOfStock")
                      : p.isLowStock
                        ? t("checkout.lowStock")
                        : undefined
                  }
                >
                  {formatQty(p.stockQtyMilli)}
                </span>
              )}
            </span>
          </button>
        );
      })}
    </div>
  );
}
