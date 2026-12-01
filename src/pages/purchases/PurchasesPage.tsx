import { ClipboardList, FileSpreadsheet, PackagePlus, Truck } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { DataTable } from "@/components/data-table";
import { ImportExportDialog } from "@/components/import-export-dialog";
import type { Column } from "@/components/data-table";
import { Button } from "@/components/ui/button";
import { Select } from "@/components/ui/field";
import { api, errorMessage } from "@/lib/api";
import type { PoStatus, PoSummary, Product, Supplier } from "@/lib/api";
import { formatPeso } from "@/lib/format";
import { cn } from "@/lib/utils";

import { PoDetail } from "./PoDetail";
import { PoEditor } from "./PoEditor";
import { PoStatusBadge } from "./bits";
import { SuppliersPanel } from "./SuppliersPanel";

type Tab = "orders" | "suppliers";
/** What the Orders tab shows: the list, a new/draft editor, or one PO. */
type View =
  | { kind: "list" }
  | { kind: "edit"; id: number | null; quick: boolean }
  | { kind: "po"; id: number };

const STATUSES: PoStatus[] = ["draft", "ordered", "partial", "received", "cancelled"];

export function PurchasesPage() {
  const { t } = useTranslation();
  const [tab, setTab] = useState<Tab>("orders");
  const [view, setView] = useState<View>({ kind: "list" });
  const [status, setStatus] = useState<PoStatus | "">("");
  const [orders, setOrders] = useState<PoSummary[] | null>(null);
  const [suppliers, setSuppliers] = useState<Supplier[] | null>(null);
  const [products, setProducts] = useState<Product[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [importing, setImporting] = useState(false);

  const load = useCallback(async () => {
    setError(null);
    try {
      const [o, s, p] = await Promise.all([
        api.poList(null, null, null),
        api.suppliersList(true),
        api.productsList(),
      ]);
      setOrders(o);
      setSuppliers(s);
      setProducts(p.filter((x) => x.trackStock && x.isActive));
    } catch (e) {
      setOrders([]);
      setSuppliers([]);
      setError(errorMessage(e));
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    Promise.all([api.poList(null, null, null), api.suppliersList(true), api.productsList()]).then(
      ([o, s, p]) => {
        if (cancelled) return;
        setOrders(o);
        setSuppliers(s);
        setProducts(p.filter((x) => x.trackStock && x.isActive));
      },
      (e: unknown) => {
        if (cancelled) return;
        setOrders([]);
        setSuppliers([]);
        setError(errorMessage(e));
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  const backToList = () => {
    setView({ kind: "list" });
    void load();
  };

  const tabs: { id: Tab; label: string; count?: number }[] = [
    {
      id: "orders",
      label: t("purchasing.ordersTab"),
      count: orders?.filter((o) => o.status === "ordered" || o.status === "partial").length,
    },
    { id: "suppliers", label: t("purchasing.suppliersTab"), count: suppliers?.length },
  ];

  const columns: Column<PoSummary>[] = [
    {
      id: "no",
      header: t("purchasing.poNo"),
      sortValue: (o) => o.id,
      cell: (o) => <span className="font-medium tabular-nums">{o.poNo}</span>,
    },
    {
      id: "supplier",
      header: t("purchasing.supplier"),
      sortValue: (o) => o.supplierName,
      cell: (o) => o.supplierName,
    },
    {
      id: "date",
      header: t("purchasing.orderDate"),
      sortValue: (o) => o.orderDate ?? "",
      className: "max-md:hidden",
      cell: (o) => <span className="tabular-nums">{o.orderDate ?? "—"}</span>,
    },
    {
      id: "expected",
      header: t("purchasing.expected"),
      sortValue: (o) => o.expectedDate ?? "",
      className: "max-lg:hidden",
      cell: (o) => (
        <span className="text-muted-foreground tabular-nums">{o.expectedDate ?? "—"}</span>
      ),
    },
    {
      id: "items",
      header: t("purchasing.items"),
      align: "right",
      sortValue: (o) => o.lineCount,
      className: "max-md:hidden",
      cell: (o) => <span className="tabular-nums">{o.lineCount}</span>,
    },
    {
      id: "ordered",
      header: t("purchasing.orderedValue"),
      align: "right",
      sortValue: (o) => o.orderedCentavos,
      cell: (o) => <span className="money">{formatPeso(o.orderedCentavos)}</span>,
    },
    {
      id: "received",
      header: t("purchasing.receivedValue"),
      align: "right",
      sortValue: (o) => o.receivedCentavos,
      className: "max-lg:hidden",
      cell: (o) => <span className="money">{formatPeso(o.receivedCentavos)}</span>,
    },
    {
      id: "status",
      header: t("purchasing.status"),
      sortValue: (o) => STATUSES.indexOf(o.status),
      cell: (o) => <PoStatusBadge status={o.status} />,
    },
    {
      id: "open",
      header: "",
      align: "right",
      cell: (o) => (
        <Button
          variant="ghost"
          size="sm"
          onClick={() =>
            setView(
              o.status === "draft"
                ? { kind: "edit", id: o.id, quick: false }
                : { kind: "po", id: o.id },
            )
          }
        >
          {o.status === "draft" ? t("purchasing.edit") : t("purchasing.open")}
        </Button>
      ),
    },
  ];

  const visible = orders?.filter((o) => !status || o.status === status) ?? null;
  const activeSuppliers = suppliers?.filter((s) => s.isActive) ?? [];

  return (
    <div className="mx-auto flex max-w-7xl flex-col gap-4 p-6">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div className="flex flex-col gap-1">
          <h2 className="text-xl font-semibold tracking-tight">{t("purchasing.title")}</h2>
          <p className="text-sm text-muted-foreground">{t("purchasing.intro")}</p>
        </div>
        <div role="tablist" className="inline-flex rounded-xl border border-border bg-muted p-1">
          {tabs.map((x) => (
            <button
              key={x.id}
              type="button"
              role="tab"
              aria-selected={tab === x.id}
              onClick={() => {
                setTab(x.id);
                setView({ kind: "list" });
              }}
              className={cn(
                "flex h-10 items-center gap-2 rounded-lg px-4 text-sm font-medium transition-colors duration-150",
                tab === x.id
                  ? "bg-surface text-foreground shadow-sm"
                  : "text-muted-foreground hover:text-foreground",
              )}
            >
              {x.label}
              {x.count !== undefined && (
                <span className="rounded-full bg-muted px-1.5 text-xs tabular-nums">{x.count}</span>
              )}
            </button>
          ))}
        </div>
      </div>

      {tab === "suppliers" ? (
        <>
          <SuppliersPanel
            suppliers={suppliers}
            error={error}
            reload={() => void load()}
            toolbar={
              <Button variant="secondary" onClick={() => setImporting(true)}>
                <FileSpreadsheet /> {t("dataIo.button")}
              </Button>
            }
          />
          <ImportExportDialog
            kind="suppliers"
            open={importing}
            onOpenChange={setImporting}
            onImported={() => void load()}
          />
        </>
      ) : view.kind === "edit" ? (
        <PoEditor
          id={view.id}
          quick={view.quick}
          suppliers={activeSuppliers}
          products={products}
          onCancel={backToList}
          onSaved={(po) => {
            void load();
            setView(
              po.status === "draft"
                ? { kind: "edit", id: po.id, quick: false }
                : { kind: "po", id: po.id },
            );
          }}
          onDeleted={backToList}
        />
      ) : view.kind === "po" ? (
        <PoDetail id={view.id} onBack={backToList} onChanged={() => void load()} />
      ) : (
        <DataTable
          rows={visible}
          columns={columns}
          rowKey={(o) => o.id}
          searchText={(o) => `${o.poNo} ${o.supplierName}`}
          searchPlaceholder={t("purchasing.searchOrders")}
          error={error}
          onRetry={() => void load()}
          initialSort={{ id: "no", dir: "desc" }}
          pageSize={15}
          empty={{
            icon: ClipboardList,
            title: t("purchasing.emptyTitle"),
            description:
              activeSuppliers.length === 0
                ? t("purchasing.emptyNoSuppliers")
                : t("purchasing.emptyBody"),
          }}
          toolbar={
            <>
              <Select
                aria-label={t("purchasing.status")}
                value={status}
                onChange={(e) => setStatus(e.target.value as PoStatus | "")}
                className="w-auto"
              >
                <option value="">{t("purchasing.allStatuses")}</option>
                {STATUSES.map((s) => (
                  <option key={s} value={s}>
                    {t(`purchasing.statusName.${s}`)}
                  </option>
                ))}
              </Select>
              <Button
                variant="secondary"
                disabled={activeSuppliers.length === 0}
                onClick={() => setView({ kind: "edit", id: null, quick: true })}
              >
                <Truck /> {t("purchasing.receiveDelivery")}
              </Button>
              <Button
                disabled={activeSuppliers.length === 0}
                onClick={() => setView({ kind: "edit", id: null, quick: false })}
              >
                <PackagePlus /> {t("purchasing.newPo")}
              </Button>
            </>
          }
        />
      )}
    </div>
  );
}
