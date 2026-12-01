import { Ban, Eye, Printer, ReceiptText, CirclePause, Store, Undo2 } from "lucide-react";
import { useEffect, useState } from "react";
import type { SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { EmptyState } from "@/components/ui/empty-state";
import { Field, Input } from "@/components/ui/field";
import { Skeleton } from "@/components/ui/skeleton";
import { api, errorMessage } from "@/lib/api";
import type { HeldCart, SaleSummary } from "@/lib/api";
import { formatDateTime, formatPeso } from "@/lib/format";
import { cn } from "@/lib/utils";

import { ReceiptPreviewDialog } from "./ReceiptPreviewDialog";
import { SaleDetailView } from "./SaleDetailView";

// ------------------------------------------------------------------ hold
export function HoldDialog({
  onHold,
  onClose,
}: {
  onHold: (label: string) => Promise<void>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [label, setLabel] = useState("");
  const [busy, setBusy] = useState(false);
  const submit = async (e: SyntheticEvent) => {
    e.preventDefault();
    setBusy(true);
    try {
      await onHold(label);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => {
        if (!o) onClose();
      }}
      title={t("hold.title")}
      description={t("hold.body")}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button type="submit" form="hold-form" disabled={busy}>
            <CirclePause /> {t("hold.hold")}
          </Button>
        </>
      }
    >
      <form id="hold-form" onSubmit={(e) => void submit(e)}>
        <Field label={t("hold.label")} hint={t("hold.labelHint")}>
          {(id, d) => (
            <Input
              id={id}
              aria-describedby={d}
              value={label}
              onChange={(e) => setLabel(e.target.value)}
              maxLength={40}
              autoFocus
            />
          )}
        </Field>
      </form>
    </Dialog>
  );
}

// ------------------------------------------------------------------ recall
export function RecallDialog({
  onRecall,
  onClose,
}: {
  onRecall: (cart: HeldCart) => Promise<void>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [carts, setCarts] = useState<HeldCart[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    api.heldList().then(
      (c) => {
        if (!cancelled) setCarts(c);
      },
      (e: unknown) => {
        if (!cancelled) setError(errorMessage(e));
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  return (
    <Dialog
      open
      onOpenChange={(o) => {
        if (!o) onClose();
      }}
      title={t("recall.title")}
      className="w-[min(94vw,520px)]"
    >
      {error ? (
        <p className="text-sm text-danger-soft-foreground">{error}</p>
      ) : carts === null ? (
        <div className="flex flex-col gap-2">
          <Skeleton className="h-14 w-full" />
          <Skeleton className="h-14 w-full" />
        </div>
      ) : carts.length === 0 ? (
        <EmptyState
          icon={CirclePause}
          title={t("recall.empty")}
          description={t("recall.emptyHint")}
        />
      ) : (
        <ul className="flex flex-col gap-2">
          {carts.map((c, i) => (
            <li key={c.id}>
              <button
                type="button"
                onClick={() => void onRecall(c)}
                className="flex min-h-touch-lg w-full items-center gap-3 rounded-xl border border-border p-3 text-left transition-colors hover:bg-muted"
                autoFocus={i === 0}
              >
                <CirclePause className="size-5 shrink-0 text-brand-text" aria-hidden="true" />
                <span className="flex min-w-0 flex-1 flex-col">
                  <span className="truncate font-medium">{c.label}</span>
                  <span className="text-xs text-muted-foreground">
                    {t("recall.meta", {
                      count: c.lines.length,
                      user: c.userName,
                      time: formatDateTime(c.createdAt),
                    })}
                  </span>
                </span>
                <span className="text-sm font-medium text-brand-text">{t("recall.recall")}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </Dialog>
  );
}

// ------------------------------------------------------------------ recent sales / void
export function RecentSalesDialog({
  onVoid,
  onRefund,
  onPrinted,
  onClose,
}: {
  onVoid: (sale: SaleSummary, reason: string) => Promise<boolean>;
  onRefund: (sale: SaleSummary, reason: string) => Promise<boolean>;
  onPrinted: (sale: SaleSummary) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [sales, setSales] = useState<SaleSummary[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [action, setAction] = useState<{ sale: SaleSummary; kind: "void" | "refund" } | null>(null);
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const [reload, setReload] = useState(0);
  const [previewSale, setPreviewSale] = useState<SaleSummary | null>(null);
  const [viewId, setViewId] = useState<number | null>(null);
  const viewed = viewId === null ? undefined : sales?.find((x) => x.id === viewId);
  const reversible = (s: SaleSummary) =>
    s.kind === "SALE" && s.voidedByDocNo === null && s.refundedByDocNo === null;

  useEffect(() => {
    let cancelled = false;
    api.salesRecent().then(
      (s) => {
        if (!cancelled) setSales(s);
      },
      (e: unknown) => {
        if (!cancelled) setError(errorMessage(e));
      },
    );
    return () => {
      cancelled = true;
    };
  }, [reload]);

  const confirmVoid = async (e: SyntheticEvent) => {
    e.preventDefault();
    if (!action) return;
    setBusy(true);
    try {
      const done =
        action.kind === "void"
          ? await onVoid(action.sale, reason)
          : await onRefund(action.sale, reason);
      if (done) {
        setAction(null);
        setReason("");
        setReload((n) => n + 1);
      }
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open
      onOpenChange={(o) => {
        if (!o) onClose();
      }}
      title={t("recent.title")}
      description={t("recent.body")}
      className="w-[min(94vw,640px)]"
    >
      {action ? (
        <form className="flex flex-col gap-4" onSubmit={(e) => void confirmVoid(e)}>
          <div className="rounded-xl border border-danger/40 bg-danger-soft p-4 text-sm text-danger-soft-foreground">
            {t(action.kind === "void" ? "recent.voidWarn" : "recent.refundWarn", {
              doc: action.sale.docNo,
              total: formatPeso(action.sale.total),
            })}
          </div>
          <Field label={t(action.kind === "void" ? "recent.reason" : "recent.refundReason")}>
            {(id) => (
              <Input
                id={id}
                value={reason}
                onChange={(e) => setReason(e.target.value)}
                maxLength={200}
                autoFocus
                placeholder={t(
                  action.kind === "void"
                    ? "recent.reasonPlaceholder"
                    : "recent.refundReasonPlaceholder",
                )}
              />
            )}
          </Field>
          <div className="flex justify-end gap-2">
            <Button variant="secondary" onClick={() => setAction(null)}>
              {t("common.cancel")}
            </Button>
            <Button type="submit" variant="danger" disabled={busy || reason.trim().length < 3}>
              {action.kind === "void" ? <Ban /> : <Undo2 />}
              {t(action.kind === "void" ? "recent.void" : "recent.refund")}
            </Button>
          </div>
        </form>
      ) : viewId !== null ? (
        <SaleDetailView
          saleId={viewId}
          reloadKey={reload}
          onBack={() => setViewId(null)}
          onOpen={setViewId}
          onPreview={viewed ? () => setPreviewSale(viewed) : undefined}
          onVoid={
            viewed && reversible(viewed) && viewed.currentShift
              ? () => setAction({ sale: viewed, kind: "void" })
              : undefined
          }
          onRefund={
            viewed && reversible(viewed)
              ? () => setAction({ sale: viewed, kind: "refund" })
              : undefined
          }
        />
      ) : error ? (
        <p className="text-sm text-danger-soft-foreground">{error}</p>
      ) : sales === null ? (
        <div className="flex flex-col gap-2">
          <Skeleton className="h-12 w-full" />
          <Skeleton className="h-12 w-full" />
        </div>
      ) : sales.length === 0 ? (
        <EmptyState icon={ReceiptText} title={t("recent.empty")} />
      ) : (
        <ul className="flex flex-col divide-y divide-border rounded-xl border border-border">
          {sales.map((s) => {
            const isVoid = s.kind === "VOID";
            const isRefund = s.kind === "REFUND";
            const voided = s.voidedByDocNo !== null;
            const refunded = s.refundedByDocNo !== null;
            const canReverse = reversible(s);
            return (
              <li
                key={s.id}
                className={cn(
                  "flex items-center gap-3 px-3 py-2.5",
                  (isVoid || isRefund || voided || refunded) && "opacity-70",
                )}
              >
                <button
                  type="button"
                  onClick={() => setViewId(s.id)}
                  aria-label={t("saleDetail.viewFor", { doc: s.docNo })}
                  className="-mx-1 flex min-w-0 flex-1 flex-col rounded-md px-1 text-left hover:bg-muted focus-visible:outline-2 focus-visible:outline-ring"
                >
                  <span className="flex flex-wrap items-center gap-2 font-mono text-sm font-medium">
                    {s.docNo}
                    {isVoid && (
                      <Badge tone="danger">{t("recent.voidOf", { doc: s.refDocNo ?? "" })}</Badge>
                    )}
                    {isRefund && (
                      <Badge tone="danger">{t("recent.refundOf", { doc: s.refDocNo ?? "" })}</Badge>
                    )}
                    {voided && (
                      <Badge tone="neutral">
                        {t("recent.voidedBy", { doc: s.voidedByDocNo ?? "" })}
                      </Badge>
                    )}
                    {refunded && (
                      <Badge tone="neutral">
                        {t("recent.refundedBy", { doc: s.refundedByDocNo ?? "" })}
                      </Badge>
                    )}
                  </span>
                  {s.itemsPreview && (
                    <span className="truncate text-xs text-foreground">
                      {s.itemsPreview}
                      {s.lineCount > 3 &&
                        ` ${t("saleDetail.moreItems", { count: s.lineCount - 3 })}`}
                    </span>
                  )}
                  <span className="text-xs text-muted-foreground">
                    {formatDateTime(s.postedAt)} · {s.cashier} · {s.methods}
                  </span>
                </button>
                <span
                  className={cn(
                    "font-semibold money",
                    (isVoid || isRefund) && "text-danger-soft-foreground",
                  )}
                >
                  {formatPeso(s.total)}
                </span>
                <Button variant="ghost" size="sm" onClick={() => setViewId(s.id)}>
                  <Eye /> {t("saleDetail.view")}
                </Button>
                {canReverse ? (
                  <span className="flex gap-1">
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() => setPreviewSale(s)}
                      aria-label={t("receiptPreview.openFor", { doc: s.docNo })}
                    >
                      <Printer />
                    </Button>
                    {s.currentShift && (
                      <Button
                        variant="ghost"
                        size="sm"
                        onClick={() => setAction({ sale: s, kind: "void" })}
                      >
                        {t("recent.void")}
                      </Button>
                    )}
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() => setAction({ sale: s, kind: "refund" })}
                    >
                      {t("recent.refund")}
                    </Button>
                  </span>
                ) : (
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => setPreviewSale(s)}
                    aria-label={t("receiptPreview.openFor", { doc: s.docNo })}
                  >
                    <Printer />
                  </Button>
                )}
              </li>
            );
          })}
        </ul>
      )}
      {previewSale && (
        <ReceiptPreviewDialog
          saleId={previewSale.id}
          onPrinted={() => onPrinted(previewSale)}
          onClose={() => setPreviewSale(null)}
        />
      )}
    </Dialog>
  );
}

// ------------------------------------------------------------------ open shift
export function OpenShiftDialog({ onOpened }: { onOpened: () => void }) {
  const { t } = useTranslation();
  const [cash, setCash] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const submit = async (e: SyntheticEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await api.shiftOpen(cash);
      onOpened();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="flex h-full items-center justify-center p-6">
      <form
        onSubmit={(e) => void submit(e)}
        className="flex w-full max-w-sm flex-col gap-4 rounded-2xl border border-border bg-surface p-6 shadow-md"
      >
        <div className="flex items-center gap-3">
          <div className="flex size-11 items-center justify-center rounded-xl bg-brand-soft text-brand-soft-foreground">
            <Store className="size-6" aria-hidden="true" />
          </div>
          <div>
            <h2 className="text-lg font-semibold">{t("shift.openTitle")}</h2>
            <p className="text-sm text-muted-foreground">{t("shift.openBody")}</p>
          </div>
        </div>
        <Field label={t("shift.openingCash")} hint={t("shift.openingCashHint")} error={error}>
          {(id, d) => (
            <div className="relative">
              <span className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-muted-foreground">
                ₱
              </span>
              <Input
                id={id}
                aria-describedby={d}
                value={cash}
                onChange={(e) => setCash(e.target.value.replace(/[^\d.,]/g, ""))}
                inputMode="decimal"
                placeholder="0.00"
                className="h-touch-lg pl-7 text-right text-xl money"
                autoFocus
              />
            </div>
          )}
        </Field>
        <Button type="submit" size="lg" disabled={busy}>
          {t("shift.open")}
        </Button>
      </form>
    </div>
  );
}
