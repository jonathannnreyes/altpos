import { AlertTriangle, ArrowDownToLine, ClipboardCheck, Package, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import type { SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { DataTable } from "@/components/data-table";
import type { Column } from "@/components/data-table";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Field, Input, Select } from "@/components/ui/field";
import { api, errorMessage } from "@/lib/api";
import type { ExpiringAlert, LowStockAlert, Product, StockLedgerEntry } from "@/lib/api";
import { formatDateTime, formatPeso, formatQty, milliToInput } from "@/lib/format";

export function InventoryPage() {
  const { t } = useTranslation();
  const [products, setProducts] = useState<Product[] | null>(null);
  const [ledger, setLedger] = useState<StockLedgerEntry[] | null>(null);
  const [low, setLow] = useState<LowStockAlert[] | null>(null);
  const [expiring, setExpiring] = useState<ExpiringAlert[] | null>(null);
  const [selectedId, setSelectedId] = useState("");
  const [receiveQty, setReceiveQty] = useState("");
  const [unitCost, setUnitCost] = useState("");
  const [lotNo, setLotNo] = useState("");
  const [expiryDate, setExpiryDate] = useState("");
  const [countedDrafts, setCountedDrafts] = useState<Record<number, string>>({});
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setError(null);
    try {
      const [p, l, lo, ex] = await Promise.all([
        api.productsList(),
        api.stockLedger(null, 500),
        api.alertsLowStock(),
        api.alertsExpiring(30),
      ]);
      setProducts(p.filter((x) => x.trackStock));
      setLedger(l);
      setLow(lo);
      setExpiring(ex);
      setSelectedId((current) =>
        p.some((x) => String(x.id) === current && x.trackStock)
          ? current
          : String(p.find((x) => x.trackStock)?.id ?? ""),
      );
    } catch (e) {
      setError(errorMessage(e));
      setProducts([]);
      setLedger([]);
      setLow([]);
      setExpiring([]);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    Promise.all([
      api.productsList(),
      api.stockLedger(null, 500),
      api.alertsLowStock(),
      api.alertsExpiring(30),
    ]).then(
      ([p, l, lo, ex]) => {
        if (cancelled) return;
        setProducts(p.filter((x) => x.trackStock));
        setLedger(l);
        setLow(lo);
        setExpiring(ex);
        setSelectedId((current) =>
          p.some((x) => String(x.id) === current && x.trackStock)
            ? current
            : String(p.find((x) => x.trackStock)?.id ?? ""),
        );
      },
      (e: unknown) => {
        if (cancelled) return;
        setError(errorMessage(e));
        setProducts([]);
        setLedger([]);
        setLow([]);
        setExpiring([]);
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  const selectedProduct = products?.find((p) => String(p.id) === selectedId) ?? null;
  const countedQty = selectedProduct
    ? (countedDrafts[selectedProduct.id] ?? milliToInput(selectedProduct.stockQtyMilli))
    : "";

  const submitReceive = async (e: SyntheticEvent) => {
    e.preventDefault();
    if (!selectedProduct) return;
    setBusy(true);
    try {
      const result = await api.stockReceive({
        productId: selectedProduct.id,
        quantity: receiveQty,
        unitCost,
        lotNo: lotNo.trim() || null,
        expiryDate: expiryDate || null,
      });
      toast.success(t("inventory.received", { name: result.productName }));
      setReceiveQty("");
      setUnitCost("");
      setLotNo("");
      setExpiryDate("");
      await load();
    } catch (e) {
      toast.error(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const submitAdjust = async (e: SyntheticEvent) => {
    e.preventDefault();
    if (!selectedProduct) return;
    setBusy(true);
    try {
      const result = await api.stockAdjust({
        productId: selectedProduct.id,
        countedQuantity: countedQty,
        reason,
      });
      toast.success(
        t("inventory.adjusted", {
          name: result.productName,
          quantity: formatQty(result.newQuantityMilli),
        }),
      );
      setReason("");
      setCountedDrafts((current) =>
        Object.fromEntries(
          Object.entries(current).filter(([id]) => Number(id) !== selectedProduct.id),
        ),
      );
      await load();
    } catch (e) {
      toast.error(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const columns = useMemo<Column<StockLedgerEntry>[]>(
    () => [
      {
        id: "created",
        header: t("inventory.date"),
        cell: (row) => formatDateTime(row.createdAt),
        sortValue: (row) => row.createdAt,
      },
      {
        id: "product",
        header: t("inventory.product"),
        cell: (row) => (
          <span className="flex flex-col">
            <span className="font-medium">{row.productName}</span>
            <span className="text-xs text-muted-foreground">{row.sku}</span>
          </span>
        ),
        sortValue: (row) => row.productName,
      },
      {
        id: "kind",
        header: t("inventory.movement"),
        cell: (row) => (
          <Badge tone={row.quantityDeltaMilli < 0 ? "warning" : "success"}>
            {t(`inventory.kind.${row.kind}`)}
          </Badge>
        ),
        sortValue: (row) => row.kind,
      },
      {
        id: "lot",
        header: t("inventory.lotNo"),
        cell: (row) => [row.lotNo, row.expiryDate].filter(Boolean).join(" · ") || "—",
        sortValue: (row) => `${row.lotNo ?? ""} ${row.expiryDate ?? ""}`,
      },
      {
        id: "quantity",
        header: t("inventory.quantity"),
        align: "right",
        cell: (row) => (
          <span
            className={
              row.quantityDeltaMilli < 0
                ? "text-danger-soft-foreground"
                : "text-success-soft-foreground"
            }
          >
            {row.quantityDeltaMilli > 0 ? "+" : ""}
            {formatQty(row.quantityDeltaMilli)}
          </span>
        ),
        sortValue: (row) => row.quantityDeltaMilli,
      },
      {
        id: "cost",
        header: t("inventory.unitCost"),
        align: "right",
        cell: (row) => formatPeso(row.unitCostCentavos),
        sortValue: (row) => row.unitCostCentavos,
      },
      {
        id: "user",
        header: t("inventory.staff"),
        cell: (row) => row.userName ?? "—",
        sortValue: (row) => row.userName ?? "",
      },
    ],
    [t],
  );

  const trackedProducts = products ?? [];

  return (
    <div className="mx-auto flex max-w-7xl flex-col gap-5 p-6">
      <div className="flex items-end justify-between gap-3">
        <div>
          <h2 className="text-xl font-semibold tracking-tight">{t("inventory.title")}</h2>
          <p className="text-sm text-muted-foreground">{t("inventory.intro")}</p>
        </div>
        <Button variant="secondary" onClick={() => void load()} disabled={busy}>
          <RefreshCw /> {t("common.retry")}
        </Button>
      </div>

      <div className="grid gap-4 lg:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <ArrowDownToLine className="size-5 text-brand-text" />
              {t("inventory.receive")}
            </CardTitle>
            <CardDescription>{t("inventory.receiveHint")}</CardDescription>
          </CardHeader>
          <CardContent>
            <form className="grid gap-3 sm:grid-cols-2" onSubmit={(e) => void submitReceive(e)}>
              <Field label={t("inventory.product")} className="sm:col-span-2">
                {(id) => (
                  <Select
                    id={id}
                    value={selectedId}
                    onChange={(e) => setSelectedId(e.target.value)}
                    disabled={!trackedProducts.length}
                  >
                    {trackedProducts.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name} · {formatQty(p.stockQtyMilli)} {p.unit}
                      </option>
                    ))}
                  </Select>
                )}
              </Field>
              <Field label={t("inventory.receiveQty")}>
                {(id) => (
                  <Input
                    id={id}
                    required
                    inputMode="decimal"
                    value={receiveQty}
                    onChange={(e) => setReceiveQty(e.target.value)}
                    placeholder="12"
                  />
                )}
              </Field>
              <Field label={t("inventory.unitCost")}>
                {(id) => (
                  <Input
                    id={id}
                    required
                    inputMode="decimal"
                    value={unitCost}
                    onChange={(e) => setUnitCost(e.target.value)}
                    placeholder="25.00"
                  />
                )}
              </Field>
              <Field label={t("inventory.lotNo")}>
                {(id) => (
                  <Input
                    id={id}
                    maxLength={60}
                    value={lotNo}
                    onChange={(e) => setLotNo(e.target.value)}
                  />
                )}
              </Field>
              <Field label={t("inventory.expiry")}>
                {(id) => (
                  <Input
                    id={id}
                    type="date"
                    value={expiryDate}
                    onChange={(e) => setExpiryDate(e.target.value)}
                  />
                )}
              </Field>
              <div className="flex justify-end sm:col-span-2">
                <Button type="submit" disabled={busy || !selectedProduct}>
                  <ArrowDownToLine />
                  {t("inventory.recordReceiving")}
                </Button>
              </div>
            </form>
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <ClipboardCheck className="size-5 text-brand-text" />
              {t("inventory.adjust")}
            </CardTitle>
            <CardDescription>{t("inventory.adjustHint")}</CardDescription>
          </CardHeader>
          <CardContent>
            <form className="grid gap-3 sm:grid-cols-2" onSubmit={(e) => void submitAdjust(e)}>
              <Field label={t("inventory.product")} className="sm:col-span-2">
                {(id) => (
                  <Select
                    id={id}
                    value={selectedId}
                    onChange={(e) => setSelectedId(e.target.value)}
                    disabled={!trackedProducts.length}
                  >
                    {trackedProducts.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name} · {formatQty(p.stockQtyMilli)} {p.unit}
                      </option>
                    ))}
                  </Select>
                )}
              </Field>
              <Field label={t("inventory.countedQty")}>
                {(id) => (
                  <Input
                    id={id}
                    required
                    inputMode="decimal"
                    value={countedQty}
                    onChange={(e) => {
                      if (!selectedProduct) return;
                      setCountedDrafts((current) => ({
                        ...current,
                        [selectedProduct.id]: e.target.value,
                      }));
                    }}
                  />
                )}
              </Field>
              <Field label={t("inventory.reason")}>
                {(id) => (
                  <Input
                    id={id}
                    required
                    minLength={3}
                    maxLength={200}
                    value={reason}
                    onChange={(e) => setReason(e.target.value)}
                    placeholder={t("inventory.reasonPlaceholder")}
                  />
                )}
              </Field>
              <div className="flex justify-end sm:col-span-2">
                <Button type="submit" variant="secondary" disabled={busy || !selectedProduct}>
                  <ClipboardCheck />
                  {t("inventory.saveCount")}
                </Button>
              </div>
            </form>
          </CardContent>
        </Card>
      </div>

      <div className="grid gap-4 lg:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <Package className="size-5 text-brand-text" />
              {t("inventory.lowTitle", { count: low?.length ?? 0 })}
            </CardTitle>
            <CardDescription>{t("inventory.lowHint")}</CardDescription>
          </CardHeader>
          <CardContent>
            {(low ?? []).length === 0 ? (
              <p className="text-sm text-muted-foreground">{t("inventory.noneLow")}</p>
            ) : (
              <ul className="divide-y divide-border">
                {(low ?? []).map((item) => (
                  <li
                    key={item.productId}
                    className="flex items-center gap-3 py-2 first:pt-0 last:pb-0"
                  >
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-sm font-medium">{item.name}</span>
                      <span className="text-xs text-muted-foreground">{item.sku}</span>
                    </span>
                    <Badge tone={item.quantityMilli <= 0 ? "danger" : "warning"}>
                      {formatQty(item.quantityMilli)} / {formatQty(item.reorderLevelMilli)}{" "}
                      {item.unit}
                    </Badge>
                    {!item.isActive && <Badge>{t("products.statusArchived")}</Badge>}
                  </li>
                ))}
              </ul>
            )}
          </CardContent>
        </Card>

        <Card>
          <CardHeader>
            <CardTitle className="flex items-center gap-2">
              <AlertTriangle className="size-5 text-warning-soft-foreground" />
              {t("inventory.expiringTitle", { count: expiring?.length ?? 0 })}
            </CardTitle>
            <CardDescription>{t("inventory.expiringHint")}</CardDescription>
          </CardHeader>
          <CardContent>
            {(expiring ?? []).length === 0 ? (
              <p className="text-sm text-muted-foreground">{t("inventory.noneExpiring")}</p>
            ) : (
              <ul className="divide-y divide-border">
                {(expiring ?? []).map((item) => (
                  <li
                    key={item.batchId}
                    className="flex items-center gap-3 py-2 first:pt-0 last:pb-0"
                  >
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-sm font-medium">{item.productName}</span>
                      <span className="text-xs text-muted-foreground">
                        {item.lotNo || item.sku} · {item.expiryDate}
                      </span>
                    </span>
                    <Badge tone={item.daysToExpiry < 0 ? "danger" : "warning"}>
                      {item.daysToExpiry < 0
                        ? t("inventory.expired")
                        : item.daysToExpiry === 0
                          ? t("inventory.expiresToday")
                          : t("inventory.inDays", { count: item.daysToExpiry })}
                    </Badge>
                    <span className="text-sm tabular-nums">{formatQty(item.quantityMilli)}</span>
                  </li>
                ))}
              </ul>
            )}
          </CardContent>
        </Card>
      </div>

      <DataTable
        rows={ledger}
        columns={columns}
        rowKey={(row) => row.id}
        searchText={(row) =>
          `${row.productName} ${row.sku} ${row.kind} ${row.lotNo ?? ""} ${row.reason ?? ""} ${row.userName ?? ""}`
        }
        searchPlaceholder={t("inventory.searchLedger")}
        error={error}
        onRetry={() => void load()}
        initialSort={{ id: "created", dir: "desc" }}
        pageSize={12}
        empty={{ icon: Package, title: t("inventory.emptyLedger") }}
      />
    </div>
  );
}
