import { ArrowLeft, Ban, PackageCheck, Printer, Undo2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { useSettings } from "@/app/SettingsProvider";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Dialog } from "@/components/ui/dialog";
import { EmptyState } from "@/components/ui/empty-state";
import { Field, Input } from "@/components/ui/field";
import { Skeleton } from "@/components/ui/skeleton";
import { api, errorMessage } from "@/lib/api";
import type { PurchaseOrder } from "@/lib/api";
import { centavosToInput, formatDateTime, formatPeso, formatQty, milliToInput } from "@/lib/format";
import { printHtml } from "@/lib/print";

import { PoStatusBadge } from "./bits";

export function PoDetail({
  id,
  onBack,
  onChanged,
}: {
  id: number;
  onBack: () => void;
  onChanged: () => void;
}) {
  const { t } = useTranslation();
  const { settings } = useSettings();
  const [po, setPo] = useState<PurchaseOrder | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [dialog, setDialog] = useState<"receive" | "return" | "cancel" | null>(null);

  useEffect(() => {
    let cancelled = false;
    api.poGet(id).then(
      (p) => {
        if (!cancelled) setPo(p);
      },
      (e: unknown) => {
        if (!cancelled) setError(errorMessage(e));
      },
    );
    return () => {
      cancelled = true;
    };
  }, [id]);

  const changed = useCallback(
    (p: PurchaseOrder) => {
      setPo(p);
      setDialog(null);
      onChanged();
    },
    [onChanged],
  );

  if (error) return <EmptyState icon={Ban} title={t("common.error")} description={error} />;
  if (!po) return <Skeleton className="h-96 w-full" />;

  const open = po.status === "ordered" || po.status === "partial";
  const returnable = po.receipts.some((r) => r.lines.some((l) => l.qtyReturnableMilli > 0));

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-3">
        <Button variant="ghost" onClick={onBack}>
          <ArrowLeft /> {t("purchasing.backToList")}
        </Button>
        <h3 className="text-lg font-semibold tabular-nums">{po.poNo}</h3>
        <PoStatusBadge status={po.status} />
        <div className="ml-auto flex flex-wrap gap-2">
          <Button variant="ghost" onClick={() => printPo(po, settings["business.name"] ?? "", t)}>
            <Printer /> {t("purchasing.print")}
          </Button>
          {returnable && (
            <Button variant="secondary" onClick={() => setDialog("return")}>
              <Undo2 /> {t("purchasing.returnToSupplier")}
            </Button>
          )}
          {open && (
            <>
              <Button variant="secondary" onClick={() => setDialog("cancel")}>
                <Ban />{" "}
                {po.status === "partial" ? t("purchasing.cancelRest") : t("purchasing.cancelPo")}
              </Button>
              <Button onClick={() => setDialog("receive")}>
                <PackageCheck /> {t("purchasing.receive")}
              </Button>
            </>
          )}
        </div>
      </div>

      <Card>
        <CardContent className="grid gap-x-8 gap-y-3 pt-6 text-sm sm:grid-cols-2 lg:grid-cols-4">
          <Info label={t("purchasing.supplier")} value={po.supplierName} />
          <Info label={t("purchasing.orderDate")} value={po.orderDate ?? "—"} />
          <Info label={t("purchasing.expected")} value={po.expectedDate ?? "—"} />
          <Info
            label={t("purchasing.orderedBy")}
            value={
              po.orderedBy
                ? `${po.orderedBy} · ${formatDateTime(po.orderedAt ?? po.createdAt)}`
                : "—"
            }
          />
          <Info label={t("purchasing.orderedValue")} value={formatPeso(po.orderedCentavos)} money />
          <Info
            label={t("purchasing.receivedValue")}
            value={formatPeso(po.receivedCentavos)}
            money
          />
          <Info
            label={t("purchasing.returnedValue")}
            value={formatPeso(po.returnedCentavos)}
            money
          />
          {po.notes && <Info label={t("purchasing.notes")} value={po.notes} />}
          {po.cancelReason && (
            <Info
              label={t("purchasing.cancelled")}
              value={`${po.cancelReason} (${po.cancelledBy ?? ""})`}
            />
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t("purchasing.items")}</CardTitle>
        </CardHeader>
        <CardContent className="overflow-x-auto">
          <table className="w-full text-sm">
            <thead className="text-left text-xs text-muted-foreground">
              <tr className="border-b border-border">
                <th className="py-2 pr-3 font-medium">{t("purchasing.product")}</th>
                <th className="py-2 pr-3 text-right font-medium">{t("purchasing.ordered")}</th>
                <th className="py-2 pr-3 text-right font-medium">{t("purchasing.received")}</th>
                <th className="py-2 pr-3 text-right font-medium">{t("purchasing.outstanding")}</th>
                <th className="py-2 pr-3 text-right font-medium">{t("purchasing.cancelledQty")}</th>
                <th className="py-2 pr-3 text-right font-medium">{t("purchasing.returned")}</th>
                <th className="py-2 pr-3 text-right font-medium">{t("purchasing.unitCost")}</th>
                <th className="py-2 text-right font-medium">{t("purchasing.lineTotal")}</th>
              </tr>
            </thead>
            <tbody>
              {po.lines.map((l) => (
                <tr key={l.id} className="border-b border-border last:border-0">
                  <td className="py-2 pr-3">
                    <div className="font-medium">{l.name}</div>
                    <div className="text-xs text-muted-foreground">{l.sku}</div>
                  </td>
                  <Num v={l.qtyOrderedMilli} />
                  <Num v={l.qtyReceivedMilli} />
                  <Num v={l.qtyOutstandingMilli} strong={l.qtyOutstandingMilli > 0} />
                  <Num v={l.qtyCancelledMilli} muted />
                  <Num v={l.qtyReturnedMilli} muted />
                  <td className="py-2 pr-3 text-right money">{formatPeso(l.unitCostCentavos)}</td>
                  <td className="py-2 text-right money">{formatPeso(l.lineTotalCentavos)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t("purchasing.history")}</CardTitle>
        </CardHeader>
        <CardContent className="flex flex-col gap-4 text-sm">
          {po.receipts.length === 0 && po.returns.length === 0 && (
            <p className="text-muted-foreground">{t("purchasing.noHistory")}</p>
          )}
          {po.receipts.map((r) => (
            <div key={r.grNo} className="rounded-lg border border-border p-3">
              <div className="flex flex-wrap items-baseline justify-between gap-2">
                <span className="font-medium">
                  {t("purchasing.receiptLine", { no: r.grNo })}
                  {r.supplierDocNo && (
                    <span className="text-muted-foreground">
                      {" "}
                      · {t("purchasing.docNo", { no: r.supplierDocNo })}
                    </span>
                  )}
                </span>
                <span className="text-muted-foreground">
                  {formatDateTime(r.receivedAt)} · {r.userName} ·{" "}
                  <span className="money">{formatPeso(r.totalCentavos)}</span>
                </span>
              </div>
              <ul className="mt-2 flex flex-col gap-0.5 text-muted-foreground">
                {r.lines.map((l) => (
                  <li key={l.id}>
                    {formatQty(l.qtyMilli)} {l.unit} {l.name} @ {formatPeso(l.unitCostCentavos)}
                    {l.lotNo && ` · ${t("purchasing.lotShort", { lot: l.lotNo })}`}
                    {l.expiryDate && ` · ${t("purchasing.expShort", { date: l.expiryDate })}`}
                  </li>
                ))}
              </ul>
            </div>
          ))}
          {po.returns.map((r) => (
            <div
              key={r.rsNo}
              className="rounded-lg border border-warning/40 bg-warning-soft/40 p-3"
            >
              <div className="flex flex-wrap items-baseline justify-between gap-2">
                <span className="font-medium">
                  {t("purchasing.returnLine", { no: r.rsNo })} · {r.reason}
                </span>
                <span className="text-muted-foreground">
                  {formatDateTime(r.createdAt)} · {r.userName} ·{" "}
                  <span className="money">{formatPeso(r.totalCentavos)}</span>
                </span>
              </div>
              <ul className="mt-2 flex flex-col gap-0.5 text-muted-foreground">
                {r.lines.map((l) => (
                  <li key={`${r.rsNo}-${l.grLineId}`}>
                    {formatQty(l.qtyMilli)} {l.unit} {l.name}
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </CardContent>
      </Card>

      {dialog === "receive" && (
        <ReceiveDialog po={po} onClose={() => setDialog(null)} onDone={changed} />
      )}
      {dialog === "return" && (
        <ReturnDialog po={po} onClose={() => setDialog(null)} onDone={changed} />
      )}
      {dialog === "cancel" && (
        <CancelDialog po={po} onClose={() => setDialog(null)} onDone={changed} />
      )}
    </div>
  );
}

function Info({ label, value, money }: { label: string; value: string; money?: boolean }) {
  return (
    <div className="flex flex-col gap-0.5">
      <span className="text-xs text-muted-foreground">{label}</span>
      <span className={money ? "font-medium money" : "font-medium"}>{value}</span>
    </div>
  );
}

function Num({ v, strong, muted }: { v: number; strong?: boolean; muted?: boolean }) {
  return (
    <td
      className={`py-2 pr-3 text-right tabular-nums ${strong ? "font-semibold" : ""} ${muted ? "text-muted-foreground" : ""}`}
    >
      {v === 0 && muted ? "—" : formatQty(v)}
    </td>
  );
}

interface DialogProps {
  po: PurchaseOrder;
  onClose: () => void;
  onDone: (po: PurchaseOrder) => void;
}

interface RecvRow {
  poLineId: number;
  qty: string;
  cost: string;
  lotNo: string;
  expiryDate: string;
}

function ReceiveDialog({ po, onClose, onDone }: DialogProps) {
  const { t } = useTranslation();
  const outstanding = po.lines.filter((l) => l.qtyOutstandingMilli > 0);
  const fill = (): RecvRow[] =>
    outstanding.map((l) => ({
      poLineId: l.id,
      qty: milliToInput(l.qtyOutstandingMilli),
      cost: centavosToInput(l.unitCostCentavos),
      lotNo: "",
      expiryDate: "",
    }));
  const [rows, setRows] = useState<RecvRow[]>(fill);
  const [docNo, setDocNo] = useState("");
  const [notes, setNotes] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const set = (poLineId: number, patch: Partial<RecvRow>) =>
    setRows((rs) => rs.map((r) => (r.poLineId === poLineId ? { ...r, ...patch } : r)));

  const submit = async () => {
    const lines = rows
      .filter((r) => r.qty.trim() !== "" && r.qty.trim() !== "0")
      .map((r) => ({
        poLineId: r.poLineId,
        quantity: r.qty,
        unitCost: r.cost.trim() || null,
        lotNo: r.lotNo.trim() || null,
        expiryDate: r.expiryDate || null,
      }));
    if (lines.length === 0) {
      setError(t("purchasing.nothingToReceive"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const updated = await api.poReceive(po.id, {
        supplierDocNo: docNo.trim() || null,
        notes: notes.trim() || null,
        lines,
      });
      toast.success(t("purchasing.receivedToast", { no: updated.poNo }));
      onDone(updated);
    } catch (e) {
      setError(errorMessage(e));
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
      title={t("purchasing.receiveTitle", { no: po.poNo })}
      description={t("purchasing.receiveHint")}
      className="w-[min(96vw,1040px)]"
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button onClick={() => void submit()} disabled={busy}>
            <PackageCheck /> {t("purchasing.postReceipt")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <div className="grid gap-3 sm:grid-cols-2">
          <Field label={t("purchasing.supplierDocNo")} hint={t("purchasing.supplierDocNoHint")}>
            {(fid, d) => (
              <Input
                id={fid}
                aria-describedby={d}
                value={docNo}
                maxLength={60}
                onChange={(e) => setDocNo(e.target.value)}
              />
            )}
          </Field>
          <Field label={t("purchasing.notes")}>
            {(fid) => (
              <Input
                id={fid}
                value={notes}
                maxLength={500}
                onChange={(e) => setNotes(e.target.value)}
              />
            )}
          </Field>
        </div>
        <div className="flex gap-2">
          <Button size="sm" variant="secondary" onClick={() => setRows(fill())}>
            {t("purchasing.fillAll")}
          </Button>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => setRows((rs) => rs.map((r) => ({ ...r, qty: "" })))}
          >
            {t("purchasing.clearAll")}
          </Button>
        </div>
        <div className="overflow-x-auto">
          <table className="w-full text-sm">
            <thead className="text-left text-xs text-muted-foreground">
              <tr className="border-b border-border">
                <th className="py-2 pr-3 font-medium">{t("purchasing.product")}</th>
                <th className="py-2 pr-3 text-right font-medium">{t("purchasing.outstanding")}</th>
                <th className="py-2 pr-3 font-medium">{t("purchasing.receiveQty")}</th>
                <th className="py-2 pr-3 font-medium">{t("purchasing.unitCost")}</th>
                <th className="py-2 pr-3 font-medium">{t("purchasing.lotNo")}</th>
                <th className="py-2 font-medium">{t("purchasing.expiry")}</th>
              </tr>
            </thead>
            <tbody>
              {outstanding.map((l) => {
                const r = rows.find((x) => x.poLineId === l.id);
                if (!r) return null;
                return (
                  <tr key={l.id} className="border-b border-border last:border-0">
                    <td className="py-2 pr-3 font-medium">{l.name}</td>
                    <td className="py-2 pr-3 text-right tabular-nums">
                      {formatQty(l.qtyOutstandingMilli)} {l.unit}
                    </td>
                    <td className="py-2 pr-3">
                      <Input
                        inputMode="decimal"
                        value={r.qty}
                        onChange={(e) => set(l.id, { qty: e.target.value })}
                        onFocus={(e) => e.target.select()}
                        aria-label={t("purchasing.qtyFor", { name: l.name })}
                        className="w-24 text-right tabular-nums"
                      />
                    </td>
                    <td className="py-2 pr-3">
                      <Input
                        inputMode="decimal"
                        value={r.cost}
                        onChange={(e) => set(l.id, { cost: e.target.value })}
                        aria-label={t("purchasing.costFor", { name: l.name })}
                        className="w-28 text-right tabular-nums"
                      />
                    </td>
                    <td className="py-2 pr-3">
                      <Input
                        value={r.lotNo}
                        maxLength={60}
                        onChange={(e) => set(l.id, { lotNo: e.target.value })}
                        aria-label={t("purchasing.lotFor", { name: l.name })}
                        className="w-28"
                      />
                    </td>
                    <td className="py-2">
                      <Input
                        type="date"
                        value={r.expiryDate}
                        onChange={(e) => set(l.id, { expiryDate: e.target.value })}
                        aria-label={t("purchasing.expiryFor", { name: l.name })}
                        className="w-40"
                      />
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
        {error && (
          <p role="alert" className="text-sm text-danger-soft-foreground">
            {error}
          </p>
        )}
      </div>
    </Dialog>
  );
}

function ReturnDialog({ po, onClose, onDone }: DialogProps) {
  const { t } = useTranslation();
  const lines = po.receipts.flatMap((r) =>
    r.lines.filter((l) => l.qtyReturnableMilli > 0).map((l) => ({ ...l, grNo: r.grNo })),
  );
  const [qty, setQty] = useState<Record<number, string>>({});
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async () => {
    const chosen = lines
      .filter((l) => (qty[l.id] ?? "").trim() !== "" && qty[l.id]?.trim() !== "0")
      .map((l) => ({ grLineId: l.id, quantity: qty[l.id] ?? "" }));
    if (chosen.length === 0) {
      setError(t("purchasing.nothingToReturn"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const updated = await api.poReturn(po.id, { reason, lines: chosen });
      toast.success(t("purchasing.returnedToast", { no: updated.returns.at(-1)?.rsNo ?? "" }));
      onDone(updated);
    } catch (e) {
      setError(errorMessage(e));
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
      title={t("purchasing.returnTitle", { no: po.poNo })}
      description={t("purchasing.returnHint")}
      className="w-[min(96vw,860px)]"
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button
            variant="danger"
            onClick={() => void submit()}
            disabled={busy || reason.trim().length < 3}
          >
            <Undo2 /> {t("purchasing.postReturn")}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <Field label={t("purchasing.returnReason")} hint={t("purchasing.returnReasonHint")}>
          {(fid, d) => (
            <Input
              id={fid}
              aria-describedby={d}
              value={reason}
              maxLength={200}
              onChange={(e) => setReason(e.target.value)}
            />
          )}
        </Field>
        <table className="w-full text-sm">
          <thead className="text-left text-xs text-muted-foreground">
            <tr className="border-b border-border">
              <th className="py-2 pr-3 font-medium">{t("purchasing.delivery")}</th>
              <th className="py-2 pr-3 font-medium">{t("purchasing.product")}</th>
              <th className="py-2 pr-3 text-right font-medium">{t("purchasing.returnable")}</th>
              <th className="py-2 font-medium">{t("purchasing.returnQty")}</th>
            </tr>
          </thead>
          <tbody>
            {lines.map((l) => (
              <tr key={l.id} className="border-b border-border last:border-0">
                <td className="py-2 pr-3 text-muted-foreground tabular-nums">
                  {l.grNo}
                  {l.lotNo && ` · ${l.lotNo}`}
                </td>
                <td className="py-2 pr-3 font-medium">{l.name}</td>
                <td className="py-2 pr-3 text-right tabular-nums">
                  {formatQty(l.qtyReturnableMilli)} {l.unit}
                </td>
                <td className="py-2">
                  <Input
                    inputMode="decimal"
                    value={qty[l.id] ?? ""}
                    onChange={(e) => setQty((q) => ({ ...q, [l.id]: e.target.value }))}
                    aria-label={t("purchasing.qtyFor", { name: l.name })}
                    className="w-24 text-right tabular-nums"
                  />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {error && (
          <p role="alert" className="text-sm text-danger-soft-foreground">
            {error}
          </p>
        )}
      </div>
    </Dialog>
  );
}

function CancelDialog({ po, onClose, onDone }: DialogProps) {
  const { t } = useTranslation();
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async () => {
    setBusy(true);
    setError(null);
    try {
      const updated = await api.poCancel(po.id, reason);
      toast.success(t("purchasing.cancelledToast", { no: updated.poNo }));
      onDone(updated);
    } catch (e) {
      setError(errorMessage(e));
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
      title={
        po.status === "partial"
          ? t("purchasing.cancelRestTitle", { no: po.poNo })
          : t("purchasing.cancelTitle", { no: po.poNo })
      }
      description={
        po.status === "partial" ? t("purchasing.cancelRestBody") : t("purchasing.cancelBody")
      }
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("purchasing.keepOrder")}
          </Button>
          <Button
            variant="danger"
            onClick={() => void submit()}
            disabled={busy || reason.trim().length < 3}
          >
            <Ban />{" "}
            {po.status === "partial" ? t("purchasing.cancelRest") : t("purchasing.cancelPo")}
          </Button>
        </>
      }
    >
      <Field label={t("purchasing.cancelReason")} error={error}>
        {(fid, d) => (
          <Input
            id={fid}
            aria-describedby={d}
            value={reason}
            maxLength={200}
            autoFocus
            onChange={(e) => setReason(e.target.value)}
          />
        )}
      </Field>
    </Dialog>
  );
}

function esc(s: string): string {
  return s
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/** A printable purchase order to send to the supplier (or save as PDF). */
function printPo(po: PurchaseOrder, store: string, t: TFunction) {
  const rows = po.lines
    .map(
      (l) =>
        `<tr><td>${l.lineNo}</td><td>${esc(l.sku)}</td><td>${esc(l.name)}</td><td class="num">${esc(formatQty(l.qtyOrderedMilli))} ${esc(l.unit)}</td><td class="num">${esc(formatPeso(l.unitCostCentavos))}</td><td class="num">${esc(formatPeso(l.lineTotalCentavos))}</td></tr>`,
    )
    .join("");
  printHtml(`<!doctype html><html><head><meta charset="utf-8"><title>${esc(po.poNo)}</title>
<style>
  @page { size: A4; margin: 15mm; }
  body { font: 10.5pt system-ui, "Segoe UI", sans-serif; color: #111; }
  h1 { font-size: 16pt; margin: 0; }
  .meta { display: grid; grid-template-columns: 1fr 1fr; gap: 4px 24px; margin: 12px 0 16px; }
  table { border-collapse: collapse; width: 100%; }
  th, td { border-bottom: 1px solid #ccc; padding: 5px 6px; text-align: left; }
  th { background: #f2f2f2; }
  .num { text-align: right; white-space: nowrap; }
  tfoot td { font-weight: 700; border-top: 2px solid #111; }
  .sign { margin-top: 48px; display: grid; grid-template-columns: 1fr 1fr; gap: 48px; }
  .sign div { border-top: 1px solid #111; padding-top: 4px; }
</style></head><body>
<h1>${esc(t("purchasing.printTitle"))} ${esc(po.poNo)}</h1>
<div>${esc(store)}</div>
<div class="meta">
  <div><b>${esc(t("purchasing.supplier"))}:</b> ${esc(po.supplierName)}</div>
  <div><b>${esc(t("purchasing.orderDate"))}:</b> ${esc(po.orderDate ?? "")}</div>
  <div><b>${esc(t("purchasing.status"))}:</b> ${esc(t(`purchasing.statusName.${po.status}`))}</div>
  <div><b>${esc(t("purchasing.expected"))}:</b> ${esc(po.expectedDate ?? "—")}</div>
  ${po.notes ? `<div><b>${esc(t("purchasing.notes"))}:</b> ${esc(po.notes)}</div>` : ""}
</div>
<table><thead><tr><th>#</th><th>SKU</th><th>${esc(t("purchasing.product"))}</th><th class="num">${esc(t("purchasing.qty"))}</th><th class="num">${esc(t("purchasing.unitCost"))}</th><th class="num">${esc(t("purchasing.lineTotal"))}</th></tr></thead>
<tbody>${rows}</tbody>
<tfoot><tr><td colspan="5">${esc(t("purchasing.total"))}</td><td class="num">${esc(formatPeso(po.orderedCentavos))}</td></tr></tfoot></table>
<div class="sign"><div>${esc(t("purchasing.preparedBy"))}: ${esc(po.createdBy)}</div><div>${esc(t("purchasing.approvedBy"))}</div></div>
</body></html>`);
}
