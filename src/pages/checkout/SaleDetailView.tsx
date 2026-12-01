import { ArrowLeft, Ban, Printer, Undo2 } from "lucide-react";
import { useEffect, useState } from "react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { api, errorMessage } from "@/lib/api";
import type { SaleDetail } from "@/lib/api";
import { formatBp, formatDateTime, formatPeso, formatQty } from "@/lib/format";
import { cn } from "@/lib/utils";

interface Props {
  saleId: number;
  /** Changes after a void/refund so the view reloads. */
  reloadKey: number;
  onBack: () => void;
  /** Open another record of the same family (original sale, its void or refund). */
  onOpen: (saleId: number) => void;
  /** Present when the record is in the recent list and can be previewed/printed. */
  onPreview?: () => void;
  /** Present only when the action is allowed for this record. */
  onVoid?: () => void;
  onRefund?: () => void;
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-2">
      <h3 className="text-xs font-semibold tracking-wide text-muted-foreground uppercase">
        {title}
      </h3>
      {children}
    </section>
  );
}

function Row({ label, value, strong }: { label: ReactNode; value: ReactNode; strong?: boolean }) {
  return (
    <div className={cn("flex items-baseline justify-between gap-4", strong && "font-semibold")}>
      <dt className={cn(!strong && "text-muted-foreground")}>{label}</dt>
      <dd className="text-right money">{value}</dd>
    </div>
  );
}

/** Read-only details and history of one posted record, shown inside Recent sales. */
export function SaleDetailView({
  saleId,
  reloadKey,
  onBack,
  onOpen,
  onPreview,
  onVoid,
  onRefund,
}: Props) {
  const { t } = useTranslation();
  // Results are tagged with the request they answer; a stale one reads as loading.
  const key = `${String(saleId)}:${String(reloadKey)}`;
  const [loaded, setLoaded] = useState<{
    key: string;
    sale: SaleDetail | null;
    error: string | null;
  } | null>(null);
  const current = loaded?.key === key ? loaded : null;
  const sale = current?.sale ?? null;
  const error = current?.error ?? null;

  useEffect(() => {
    let cancelled = false;
    api.saleDetail(saleId).then(
      (d) => {
        if (!cancelled) setLoaded({ key, sale: d, error: null });
      },
      (e: unknown) => {
        if (!cancelled) setLoaded({ key, sale: null, error: errorMessage(e) });
      },
    );
    return () => {
      cancelled = true;
    };
  }, [saleId, key]);

  const back = (
    <Button variant="ghost" size="sm" className="self-start" onClick={onBack}>
      <ArrowLeft /> {t("saleDetail.back")}
    </Button>
  );

  if (error) {
    return (
      <div className="flex flex-col gap-3">
        {back}
        <p className="text-sm text-danger-soft-foreground" role="alert">
          {error}
        </p>
      </div>
    );
  }
  if (!sale) {
    return (
      <div className="flex flex-col gap-3">
        {back}
        <Skeleton className="h-10 w-1/2" />
        <Skeleton className="h-32 w-full" />
        <Skeleton className="h-24 w-full" />
      </div>
    );
  }

  const tt = sale.totals;
  const reversed = sale.kind !== "SALE";
  const link = (doc: { id: number; docNo: string }) => (
    <button
      type="button"
      className="font-mono underline underline-offset-2 hover:text-foreground"
      onClick={() => onOpen(doc.id)}
      aria-label={t("saleDetail.open", { doc: doc.docNo })}
    >
      {doc.docNo}
    </button>
  );

  return (
    <div className="flex flex-col gap-5 text-sm">
      {back}

      {/* Header */}
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex flex-col gap-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="font-mono text-lg font-semibold">{sale.docNo}</span>
            <Badge tone={reversed ? "danger" : "brand"}>{t(`saleDetail.kind.${sale.kind}`)}</Badge>
            {sale.original && (
              <Badge tone="danger">
                {t(sale.kind === "VOID" ? "recent.voidOf" : "recent.refundOf", { doc: "" })}
                {link(sale.original)}
              </Badge>
            )}
            {sale.voidedBy && (
              <Badge tone="neutral">
                {t("recent.voidedBy", { doc: "" })}
                {link(sale.voidedBy)}
              </Badge>
            )}
            {sale.refundedBy && (
              <Badge tone="neutral">
                {t("recent.refundedBy", { doc: "" })}
                {link(sale.refundedBy)}
              </Badge>
            )}
          </div>
          <span className="text-muted-foreground">
            {formatDateTime(sale.postedAt)} ·{" "}
            {sale.currentShift
              ? t("saleDetail.currentShift")
              : t("saleDetail.shift", { id: sale.shiftId })}
          </span>
        </div>
        <span className={cn("text-2xl font-bold money", reversed && "text-danger-soft-foreground")}>
          {formatPeso(tt.total)}
        </span>
      </div>

      <dl className="grid grid-cols-1 gap-1 sm:grid-cols-2 sm:gap-x-6">
        <Row label={t("saleDetail.cashier")} value={sale.cashier} />
        {sale.approvedBy && <Row label={t("saleDetail.approvedBy")} value={sale.approvedBy} />}
        {sale.customerName && <Row label={t("saleDetail.customer")} value={sale.customerName} />}
        {sale.customerTin && <Row label={t("saleDetail.customerTin")} value={sale.customerTin} />}
        {sale.reason && <Row label={t("saleDetail.reason")} value={sale.reason} />}
      </dl>

      {/* Items */}
      <Section title={`${t("saleDetail.items")} (${String(sale.items.length)})`}>
        <ul className="flex flex-col divide-y divide-border rounded-xl border border-border">
          {sale.items.map((item) => (
            <li key={item.lineNo} className="flex items-start gap-3 px-3 py-2">
              <span className="flex min-w-0 flex-1 flex-col">
                <span className="font-medium">{item.name}</span>
                <span className="text-xs text-muted-foreground">
                  {formatQty(Math.abs(item.qtyMilli))} {item.unit} × {formatPeso(item.unitPrice)}
                  {item.sku && ` · ${item.sku}`}
                  {item.discount !== 0 &&
                    item.discountKind !== "AMOUNT" &&
                    ` · ${t("saleDetail.lineDiscount", { amount: formatPeso(-item.discount) })}`}
                </span>
              </span>
              {/* An amount discount shows once in the totals, not split per item. */}
              <span className="font-medium money">
                {formatPeso(item.discountKind === "AMOUNT" ? item.gross : item.net)}
              </span>
            </li>
          ))}
        </ul>
      </Section>

      <div className="grid grid-cols-1 gap-5 sm:grid-cols-2">
        {/* Totals */}
        <Section title={t("saleDetail.totals")}>
          <dl className="flex flex-col gap-1">
            <Row label={t("saleDetail.gross")} value={formatPeso(tt.gross)} />
            {tt.vatExemption !== 0 && (
              <Row label={t("saleDetail.vatExemption")} value={formatPeso(-tt.vatExemption)} />
            )}
            {tt.discount !== 0 && (
              <Row label={t("saleDetail.discount")} value={formatPeso(-tt.discount)} />
            )}
            <Row label={t("saleDetail.vatable")} value={formatPeso(tt.vatable)} />
            <Row label={t("saleDetail.vat")} value={formatPeso(tt.vat)} />
            {tt.vatExempt !== 0 && (
              <Row label={t("saleDetail.vatExempt")} value={formatPeso(tt.vatExempt)} />
            )}
            {tt.zeroRated !== 0 && (
              <Row label={t("saleDetail.zeroRated")} value={formatPeso(tt.zeroRated)} />
            )}
            <Row label={t("saleDetail.totalDue")} value={formatPeso(tt.total)} strong />
          </dl>
        </Section>

        {/* Payment */}
        <Section title={t("saleDetail.payment")}>
          {sale.payments.length === 0 ? (
            <p className="text-muted-foreground">{t("saleDetail.noPayments")}</p>
          ) : (
            <dl className="flex flex-col gap-1">
              {sale.payments.map((p, i) => (
                <Row
                  key={i}
                  label={
                    <span className="flex flex-col">
                      <span>{t(`pay.${p.method}`, { defaultValue: p.method })}</span>
                      {p.reference && (
                        <span className="font-mono text-xs">
                          {t("saleDetail.reference", { ref: p.reference })}
                        </span>
                      )}
                    </span>
                  }
                  value={formatPeso(p.amount)}
                />
              ))}
              <Row label={t("saleDetail.amountPaid")} value={formatPeso(sale.amountPaid)} strong />
              {!reversed && (
                <>
                  <Row label={t("saleDetail.tendered")} value={formatPeso(sale.tendered)} />
                  <Row label={t("saleDetail.change")} value={formatPeso(sale.change)} strong />
                </>
              )}
            </dl>
          )}
        </Section>
      </div>

      {/* Discount */}
      {sale.discount && (
        <Section title={t("saleDetail.discountTitle")}>
          <dl className="grid grid-cols-1 gap-1 sm:grid-cols-2 sm:gap-x-6">
            <Row label={t("saleDetail.discountKind")} value={t(`discount.${sale.discount.kind}`)} />
            {sale.discount.rateBp !== null && (
              <Row label={t("saleDetail.rate")} value={formatBp(sale.discount.rateBp)} />
            )}
            <Row label={t("saleDetail.discountAmount")} value={formatPeso(sale.discount.amount)} />
            {sale.discount.customerName && (
              <Row label={t("saleDetail.customer")} value={sale.discount.customerName} />
            )}
            {sale.discount.customerIdNo && (
              <Row label={t("saleDetail.idNo")} value={sale.discount.customerIdNo} />
            )}
            {sale.discount.customerTin && (
              <Row label={t("saleDetail.customerTin")} value={sale.discount.customerTin} />
            )}
            {sale.discount.approvedBy && (
              <Row label={t("saleDetail.approvedBy")} value={sale.discount.approvedBy} />
            )}
          </dl>
        </Section>
      )}

      {/* History */}
      <Section title={t("saleDetail.history")}>
        {sale.history.length === 0 ? (
          <p className="text-muted-foreground">{t("saleDetail.noHistory")}</p>
        ) : (
          <ol className="flex flex-col gap-2 border-l border-border pl-4">
            {sale.history.map((h, i) => (
              <li key={i} className="relative flex flex-col">
                <span
                  aria-hidden="true"
                  className="absolute top-1.5 -left-[21px] size-2.5 rounded-full border-2 border-surface-raised bg-border"
                />
                <span className="flex flex-wrap items-center gap-2">
                  <span className="font-medium">
                    {t(`saleDetail.action.${h.action.replace(/\./g, "_")}`, {
                      defaultValue: h.action,
                    })}
                  </span>
                  <span className="font-mono text-xs text-muted-foreground">{h.docNo}</span>
                </span>
                <span className="text-xs text-muted-foreground">
                  {formatDateTime(h.ts)}
                  {h.user && ` · ${t("saleDetail.by", { name: h.user })}`}
                  {h.approvedBy && ` · ${t("saleDetail.approvedByName", { name: h.approvedBy })}`}
                </span>
                {h.reason && <span className="text-xs">{h.reason}</span>}
              </li>
            ))}
          </ol>
        )}
      </Section>

      {/* Actions */}
      <div className="flex flex-wrap justify-end gap-2 border-t border-border pt-4">
        {onPreview && (
          <Button variant="secondary" onClick={onPreview}>
            <Printer /> {t("receiptPreview.open")}
          </Button>
        )}
        {onVoid && (
          <Button variant="secondary" onClick={onVoid}>
            <Ban /> {t("recent.void")}
          </Button>
        )}
        {onRefund && (
          <Button variant="secondary" onClick={onRefund}>
            <Undo2 /> {t("recent.refund")}
          </Button>
        )}
      </div>
    </div>
  );
}
