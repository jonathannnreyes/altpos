import { ArrowLeft, ListPlus, Save, Send, Trash2, Truck, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { EmptyState } from "@/components/ui/empty-state";
import { Field, Input, Select } from "@/components/ui/field";
import { Skeleton } from "@/components/ui/skeleton";
import { api, errorMessage } from "@/lib/api";
import type { PoInput, Product, PurchaseOrder, Supplier } from "@/lib/api";
import { centavosToInput, formatQty, milliToInput } from "@/lib/format";
import { parseQtyMilli } from "@/lib/qty";

import { ProductPicker } from "./bits";

interface Line {
  productId: number;
  name: string;
  sku: string;
  unit: string;
  isWeighted: boolean;
  qty: string;
  cost: string;
  lotNo: string;
  expiryDate: string;
}

interface Props {
  /** Draft to edit, or null for a new one. */
  id: number | null;
  /** "Receive a delivery now": create, order and receive in one step. */
  quick: boolean;
  suppliers: Supplier[];
  products: Product[];
  onCancel: () => void;
  onSaved: (po: PurchaseOrder) => void;
  onDeleted: () => void;
}

export function PoEditor({ id, quick, suppliers, products, onCancel, onSaved, onDeleted }: Props) {
  const { t } = useTranslation();
  const [loaded, setLoaded] = useState<PurchaseOrder | null>(null);
  const [loading, setLoading] = useState(id !== null);
  const [supplierId, setSupplierId] = useState<string>(
    suppliers.length === 1 ? String(suppliers[0]?.id ?? "") : "",
  );
  const [orderDate, setOrderDate] = useState("");
  const [expectedDate, setExpectedDate] = useState("");
  const [notes, setNotes] = useState("");
  const [docNo, setDocNo] = useState("");
  const [lines, setLines] = useState<Line[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const grid = useRef<HTMLTableElement>(null);

  useEffect(() => {
    if (id === null) return;
    let cancelled = false;
    api.poGet(id).then(
      (po) => {
        if (cancelled) return;
        setLoaded(po);
        setSupplierId(String(po.supplierId));
        setOrderDate(po.orderDate ?? "");
        setExpectedDate(po.expectedDate ?? "");
        setNotes(po.notes ?? "");
        setLines(
          po.lines.map((l) => ({
            productId: l.productId,
            name: l.name,
            sku: l.sku,
            unit: l.unit,
            isWeighted: l.isWeighted,
            qty: milliToInput(l.qtyOrderedMilli),
            cost: centavosToInput(l.unitCostCentavos),
            lotNo: "",
            expiryDate: "",
          })),
        );
        setLoading(false);
      },
      (e: unknown) => {
        if (cancelled) return;
        setError(errorMessage(e));
        setLoading(false);
      },
    );
    return () => {
      cancelled = true;
    };
  }, [id]);

  const addProduct = (p: Product) => {
    setLines((current) => {
      const existing = current.find((l) => l.productId === p.id);
      if (existing) {
        const milli = parseQtyMilli(existing.qty, existing.isWeighted) ?? 0;
        return current.map((l) =>
          l.productId === p.id ? { ...l, qty: milliToInput(milli + 1000) } : l,
        );
      }
      return [
        ...current,
        {
          productId: p.id,
          name: p.name,
          sku: p.sku,
          unit: p.unit,
          isWeighted: p.isWeighted,
          qty: "1",
          cost: centavosToInput(p.costCentavos),
          lotNo: "",
          expiryDate: "",
        },
      ];
    });
  };

  const addLowStock = async () => {
    try {
      const suggested = await api.poSuggestLowStock();
      const fresh = suggested.filter((x) => !lines.some((l) => l.productId === x.productId));
      setLines([
        ...lines,
        ...fresh.map((x) => ({
          productId: x.productId,
          name: x.name,
          sku: x.sku,
          unit: x.unit,
          isWeighted: x.isWeighted,
          qty: milliToInput(x.qtyMilli),
          cost: centavosToInput(x.unitCostCentavos),
          lotNo: "",
          expiryDate: "",
        })),
      ]);
      toast.success(
        suggested.length === 0
          ? t("purchasing.noLowStock")
          : t("purchasing.lowStockAdded", { count: fresh.length }),
      );
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  const update = (productId: number, patch: Partial<Line>) =>
    setLines((current) => current.map((l) => (l.productId === productId ? { ...l, ...patch } : l)));

  /** Enter moves to the next box in the grid. */
  const nextCell = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key !== "Enter") return;
    e.preventDefault();
    const cells = Array.from(
      grid.current?.querySelectorAll<HTMLInputElement>("input[data-cell]") ?? [],
    );
    const i = cells.indexOf(e.currentTarget);
    cells[i + 1]?.focus();
    cells[i + 1]?.select();
  };

  const input = (): PoInput => ({
    supplierId: Number(supplierId),
    orderDate: orderDate || null,
    expectedDate: expectedDate || null,
    notes: notes.trim() || null,
    lines: lines.map((l) => ({
      productId: l.productId,
      quantity: l.qty,
      unitCost: l.cost.trim() || null,
      lotNo: quick ? l.lotNo.trim() || null : null,
      expiryDate: quick ? l.expiryDate || null : null,
    })),
  });

  const run = async (action: "draft" | "order" | "receive") => {
    if (!supplierId) {
      setError(t("purchasing.chooseSupplier"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      let po: PurchaseOrder;
      if (action === "receive") {
        po = await api.poQuickReceive(input(), docNo.trim() || null);
        toast.success(t("purchasing.receivedToast", { no: po.poNo }));
      } else {
        po = id === null ? await api.poCreate(input()) : await api.poUpdate(id, input());
        if (action === "order") {
          po = await api.poMarkOrdered(po.id);
          toast.success(t("purchasing.orderedToast", { no: po.poNo }));
        } else {
          toast.success(t("purchasing.draftSaved", { no: po.poNo }));
        }
      }
      onSaved(po);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    if (id === null) return;
    try {
      await api.poDelete(id);
      toast.success(t("purchasing.draftDeleted"));
      onDeleted();
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  const onHand = (productId: number, unit: string) => {
    const p = products.find((x) => x.id === productId);
    return p ? `${formatQty(p.stockQtyMilli)} ${unit}` : "—";
  };

  if (loading) return <Skeleton className="h-96 w-full" />;

  const title = quick
    ? t("purchasing.receiveDeliveryTitle")
    : loaded
      ? t("purchasing.editDraft", { no: loaded.poNo })
      : t("purchasing.newPoTitle");

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-3">
        <Button variant="ghost" onClick={onCancel}>
          <ArrowLeft /> {t("purchasing.backToList")}
        </Button>
        <h3 className="text-lg font-semibold">{title}</h3>
      </div>
      {quick && (
        <p className="text-sm text-muted-foreground">{t("purchasing.receiveDeliveryHint")}</p>
      )}

      <Card>
        <CardContent className="grid gap-4 pt-6 sm:grid-cols-2 lg:grid-cols-4">
          <Field label={t("purchasing.supplier")}>
            {(fid) => (
              <Select id={fid} value={supplierId} onChange={(e) => setSupplierId(e.target.value)}>
                <option value="">{t("purchasing.chooseSupplier")}</option>
                {suppliers.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.name}
                  </option>
                ))}
              </Select>
            )}
          </Field>
          {quick ? (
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
          ) : (
            <>
              <Field label={t("purchasing.orderDate")} hint={t("purchasing.orderDateHint")}>
                {(fid, d) => (
                  <Input
                    id={fid}
                    aria-describedby={d}
                    type="date"
                    value={orderDate}
                    onChange={(e) => setOrderDate(e.target.value)}
                  />
                )}
              </Field>
              <Field label={t("purchasing.expected")}>
                {(fid) => (
                  <Input
                    id={fid}
                    type="date"
                    value={expectedDate}
                    onChange={(e) => setExpectedDate(e.target.value)}
                  />
                )}
              </Field>
            </>
          )}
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
        </CardContent>
      </Card>

      <Card>
        <CardContent className="flex flex-col gap-4 pt-6">
          <div className="flex flex-wrap items-center gap-3">
            <div className="min-w-64 flex-1">
              <ProductPicker products={products} onPick={addProduct} autoFocus />
            </div>
            {!quick && (
              <Button variant="secondary" onClick={() => void addLowStock()}>
                <ListPlus /> {t("purchasing.addLowStock")}
              </Button>
            )}
          </div>

          {lines.length === 0 ? (
            <EmptyState
              icon={ListPlus}
              title={t("purchasing.noLines")}
              description={t("purchasing.noLinesHint")}
            />
          ) : (
            <div className="overflow-x-auto">
              <table ref={grid} className="w-full text-sm">
                <thead className="text-left text-xs text-muted-foreground">
                  <tr className="border-b border-border">
                    <th className="py-2 pr-3 font-medium">{t("purchasing.product")}</th>
                    <th className="py-2 pr-3 text-right font-medium">{t("purchasing.onHand")}</th>
                    <th className="py-2 pr-3 font-medium">{t("purchasing.qty")}</th>
                    <th className="py-2 pr-3 font-medium">{t("purchasing.unitCost")}</th>
                    {quick && (
                      <>
                        <th className="py-2 pr-3 font-medium">{t("purchasing.lotNo")}</th>
                        <th className="py-2 pr-3 font-medium">{t("purchasing.expiry")}</th>
                      </>
                    )}
                    <th className="py-2" />
                  </tr>
                </thead>
                <tbody>
                  {lines.map((l) => (
                    <tr key={l.productId} className="border-b border-border last:border-0">
                      <td className="py-2 pr-3">
                        <div className="font-medium">{l.name}</div>
                        <div className="text-xs text-muted-foreground">{l.sku}</div>
                      </td>
                      <td className="py-2 pr-3 text-right text-muted-foreground tabular-nums">
                        {onHand(l.productId, l.unit)}
                      </td>
                      <td className="py-2 pr-3">
                        <Input
                          data-cell
                          inputMode="decimal"
                          value={l.qty}
                          onChange={(e) => update(l.productId, { qty: e.target.value })}
                          onKeyDown={nextCell}
                          onFocus={(e) => e.target.select()}
                          aria-label={t("purchasing.qtyFor", { name: l.name })}
                          className="w-24 text-right tabular-nums"
                        />
                      </td>
                      <td className="py-2 pr-3">
                        <Input
                          data-cell
                          inputMode="decimal"
                          value={l.cost}
                          onChange={(e) => update(l.productId, { cost: e.target.value })}
                          onKeyDown={nextCell}
                          onFocus={(e) => e.target.select()}
                          aria-label={t("purchasing.costFor", { name: l.name })}
                          className="w-28 text-right tabular-nums"
                        />
                      </td>
                      {quick && (
                        <>
                          <td className="py-2 pr-3">
                            <Input
                              data-cell
                              value={l.lotNo}
                              maxLength={60}
                              onChange={(e) => update(l.productId, { lotNo: e.target.value })}
                              onKeyDown={nextCell}
                              aria-label={t("purchasing.lotFor", { name: l.name })}
                              className="w-28"
                            />
                          </td>
                          <td className="py-2 pr-3">
                            <Input
                              data-cell
                              type="date"
                              value={l.expiryDate}
                              onChange={(e) => update(l.productId, { expiryDate: e.target.value })}
                              onKeyDown={nextCell}
                              aria-label={t("purchasing.expiryFor", { name: l.name })}
                              className="w-40"
                            />
                          </td>
                        </>
                      )}
                      <td className="py-2 text-right">
                        <Button
                          variant="ghost"
                          size="icon"
                          aria-label={t("purchasing.removeLine", { name: l.name })}
                          onClick={() =>
                            setLines((c) => c.filter((x) => x.productId !== l.productId))
                          }
                        >
                          <X />
                        </Button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}

          {error && (
            <p role="alert" className="text-sm text-danger-soft-foreground">
              {error}
            </p>
          )}

          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border pt-4">
            <span className="text-sm text-muted-foreground">
              {t("purchasing.lineCount", { count: lines.length })}
            </span>
            <div className="flex flex-wrap gap-2">
              {id !== null && (
                <Button variant="ghost" onClick={() => setConfirmDelete(true)} disabled={busy}>
                  <Trash2 /> {t("purchasing.deleteDraft")}
                </Button>
              )}
              {quick ? (
                <Button onClick={() => void run("receive")} disabled={busy || lines.length === 0}>
                  <Truck /> {t("purchasing.receiveNow")}
                </Button>
              ) : (
                <>
                  <Button
                    variant="secondary"
                    onClick={() => void run("draft")}
                    disabled={busy || lines.length === 0}
                  >
                    <Save /> {t("purchasing.saveDraft")}
                  </Button>
                  <Button onClick={() => void run("order")} disabled={busy || lines.length === 0}>
                    <Send /> {t("purchasing.markOrdered")}
                  </Button>
                </>
              )}
            </div>
          </div>
        </CardContent>
      </Card>

      <ConfirmDialog
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title={t("purchasing.deleteDraftTitle", { no: loaded?.poNo ?? "" })}
        description={t("purchasing.deleteDraftBody")}
        confirmLabel={t("purchasing.deleteDraft")}
        destructive
        onConfirm={() => void remove()}
      />
    </div>
  );
}
