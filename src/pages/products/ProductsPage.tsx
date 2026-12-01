import {
  Archive,
  ArchiveArrowUp,
  DatabaseZap,
  Ellipsis,
  FileSpreadsheet,
  Package,
  PackagePlus,
  Pencil,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { useAuth } from "@/app/AuthProvider";
import { CategoryDot, VatBadge } from "@/components/catalog-bits";
import { ImportExportDialog } from "@/components/import-export-dialog";
import { DataTable } from "@/components/data-table";
import type { Column } from "@/components/data-table";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Select } from "@/components/ui/field";
import { api, errorMessage, hasRole } from "@/lib/api";
import type { CatalogMeta, Category, Product, VatType } from "@/lib/api";
import { formatBp, formatPeso, formatQty } from "@/lib/format";
import { cn } from "@/lib/utils";

import { CategoriesPanel } from "./CategoriesPanel";
import { ProductFormDialog } from "./ProductFormDialog";

type Tab = "products" | "categories";
type StatusFilter = "active" | "low" | "archived" | "all";

export function ProductsPage() {
  const { t } = useTranslation();
  const [tab, setTab] = useState<Tab>("products");
  const [products, setProducts] = useState<Product[] | null>(null);
  const [categories, setCategories] = useState<Category[] | null>(null);
  const [meta, setMeta] = useState<CatalogMeta | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setError(null);
    try {
      const [p, c, m] = await Promise.all([
        api.productsList(),
        api.categoriesList(true),
        api.catalogMeta(),
      ]);
      setProducts(p);
      setCategories(c);
      setMeta(m);
    } catch (e) {
      setProducts([]);
      setCategories([]);
      setError(errorMessage(e));
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    Promise.all([api.productsList(), api.categoriesList(true), api.catalogMeta()]).then(
      ([p, c, m]) => {
        if (cancelled) return;
        setProducts(p);
        setCategories(c);
        setMeta(m);
      },
      (e: unknown) => {
        if (cancelled) return;
        setProducts([]);
        setCategories([]);
        setError(errorMessage(e));
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  const tabs: { id: Tab; label: string; count?: number }[] = [
    { id: "products", label: t("products.tab"), count: products?.filter((p) => p.isActive).length },
    { id: "categories", label: t("categories.tab"), count: categories?.length },
  ];

  return (
    <div className="mx-auto flex max-w-7xl flex-col gap-4 p-6">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div className="flex flex-col gap-1">
          <h2 className="text-xl font-semibold tracking-tight">{t("products.title")}</h2>
          <p className="text-sm text-muted-foreground">{t("products.intro")}</p>
        </div>
        <div role="tablist" className="inline-flex rounded-xl border border-border bg-muted p-1">
          {tabs.map((x) => (
            <button
              key={x.id}
              type="button"
              role="tab"
              aria-selected={tab === x.id}
              onClick={() => setTab(x.id)}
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

      {tab === "products" ? (
        <ProductsPanel
          products={products}
          categories={categories ?? []}
          meta={meta}
          error={error}
          reload={() => void load()}
        />
      ) : (
        <CategoriesPanel
          categories={categories}
          meta={meta}
          error={error}
          reload={() => void load()}
        />
      )}
    </div>
  );
}

function ProductsPanel({
  products,
  categories,
  meta,
  error,
  reload,
}: {
  products: Product[] | null;
  categories: Category[];
  meta: CatalogMeta | null;
  error: string | null;
  reload: () => void;
}) {
  const { t } = useTranslation();
  const { user } = useAuth();
  const [categoryFilter, setCategoryFilter] = useState<string>("all");
  const [vatFilter, setVatFilter] = useState<VatType | "all">("all");
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("active");
  const [editing, setEditing] = useState<Product | "new" | null>(null);
  const [archiving, setArchiving] = useState<Product | null>(null);
  const [seeding, setSeeding] = useState(false);
  const [importing, setImporting] = useState(false);

  const filtered = useMemo(
    () =>
      products?.filter((p) => {
        if (categoryFilter === "none" && p.categoryId !== null) return false;
        if (
          categoryFilter !== "all" &&
          categoryFilter !== "none" &&
          String(p.categoryId) !== categoryFilter
        )
          return false;
        if (vatFilter !== "all" && p.vatType !== vatFilter) return false;
        if (statusFilter === "active") return p.isActive;
        if (statusFilter === "archived") return !p.isActive;
        if (statusFilter === "low") return p.isLowStock;
        return true;
      }) ?? null,
    [products, categoryFilter, vatFilter, statusFilter],
  );

  const setActive = async (p: Product, active: boolean) => {
    try {
      await api.productsSetActive(p.id, active);
      toast.success(t(active ? "products.restored" : "products.archived", { name: p.name }));
      reload();
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  const seed = async () => {
    setSeeding(true);
    try {
      const r = await api.catalogSeedDemo();
      toast.success(t("products.seeded", { products: r.products, categories: r.categories }));
      reload();
    } catch (e) {
      toast.error(errorMessage(e));
    } finally {
      setSeeding(false);
    }
  };

  const columns: Column<Product>[] = [
    {
      id: "name",
      header: t("products.product"),
      sortValue: (p) => p.name,
      cell: (p) => (
        <div className="flex min-w-0 flex-col">
          <span className="truncate font-medium">{p.name}</span>
          <span className="truncate font-mono text-xs text-muted-foreground">
            {p.sku}
            {p.barcode ? ` · ${p.barcode}` : ""}
          </span>
        </div>
      ),
    },
    {
      id: "category",
      header: t("products.category"),
      sortValue: (p) => p.categoryName ?? "",
      className: "max-lg:hidden",
      cell: (p) =>
        p.categoryName ? (
          <span className="flex items-center gap-2 whitespace-nowrap">
            <CategoryDot color={p.categoryColor} />
            {p.categoryName}
          </span>
        ) : (
          <span className="text-muted-foreground">—</span>
        ),
    },
    {
      id: "price",
      header: t("products.price"),
      align: "right",
      sortValue: (p) => p.priceCentavos,
      cell: (p) => (
        <div className="flex flex-col items-end">
          <span className="font-semibold money whitespace-nowrap">
            {formatPeso(p.priceCentavos)}
          </span>
          <span className="text-xs text-muted-foreground">
            /{t(`units.${p.unit}`, { defaultValue: p.unit })}
          </span>
        </div>
      ),
    },
    {
      id: "margin",
      header: t("products.margin"),
      align: "right",
      sortValue: (p) => p.marginBp ?? -1e9,
      className: "max-md:hidden",
      cell: (p) =>
        p.marginBp === null ? (
          "—"
        ) : (
          <div className="flex flex-col items-end">
            <span
              className={cn(
                "tabular-nums",
                p.marginBp < 0 && "font-semibold text-danger-soft-foreground",
              )}
            >
              {formatBp(p.marginBp)}
            </span>
            <span className="text-xs money text-muted-foreground">
              {formatPeso(p.costCentavos)}
            </span>
          </div>
        ),
    },
    {
      id: "vat",
      header: t("products.vatType"),
      sortValue: (p) => p.vatType,
      cell: (p) => <VatBadge vat={p.vatType} />,
    },
    {
      id: "stock",
      header: t("products.stock"),
      align: "right",
      sortValue: (p) => p.stockQtyMilli,
      cell: (p) =>
        !p.trackStock ? (
          <span className="text-xs text-muted-foreground">{t("products.notTracked")}</span>
        ) : (
          <div className="flex flex-col items-end gap-0.5">
            <span
              className={cn("tabular-nums", p.stockQtyMilli <= 0 && "text-danger-soft-foreground")}
            >
              {formatQty(p.stockQtyMilli)}
            </span>
            {p.isLowStock && <Badge tone="warning">{t("products.low")}</Badge>}
          </div>
        ),
    },
    {
      id: "actions",
      header: "",
      align: "right",
      cell: (p) => (
        <div className="flex items-center justify-end gap-1">
          {!p.isActive && <Badge tone="neutral">{t("products.archivedBadge")}</Badge>}
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button
                variant="ghost"
                size="icon"
                aria-label={t("users.actionsFor", { name: p.name })}
              >
                <Ellipsis />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent>
              <DropdownMenuItem onSelect={() => setEditing(p)}>
                <Pencil /> {t("users.edit")}
              </DropdownMenuItem>
              {p.isActive ? (
                <DropdownMenuItem onSelect={() => setArchiving(p)} destructive>
                  <Archive /> {t("products.archive")}
                </DropdownMenuItem>
              ) : (
                <DropdownMenuItem onSelect={() => void setActive(p, true)}>
                  <ArchiveArrowUp /> {t("products.restore")}
                </DropdownMenuItem>
              )}
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      ),
    },
  ];

  const catalogEmpty = products !== null && products.length === 0 && !error;

  return (
    <>
      <DataTable
        rows={filtered}
        columns={columns}
        rowKey={(p) => p.id}
        searchText={(p) => `${p.name} ${p.sku} ${p.barcode ?? ""}`}
        searchPlaceholder={t("products.search")}
        error={error}
        onRetry={reload}
        initialSort={{ id: "name", dir: "asc" }}
        rowClassName={(p) => (p.isActive ? undefined : "opacity-60")}
        pageSize={12}
        empty={
          catalogEmpty
            ? {
                icon: Package,
                title: t("products.emptyTitle"),
                description: t("products.emptyBody"),
                action: (
                  <div className="flex flex-wrap justify-center gap-2">
                    <Button onClick={() => setEditing("new")} disabled={!meta}>
                      <PackagePlus /> {t("products.add")}
                    </Button>
                    {hasRole(user, "owner") && (
                      <Button variant="secondary" onClick={() => void seed()} disabled={seeding}>
                        <DatabaseZap /> {t("products.loadDemo")}
                      </Button>
                    )}
                  </div>
                ),
              }
            : { icon: Package, title: t("products.noneInFilter") }
        }
        toolbar={
          <>
            <Select
              aria-label={t("products.category")}
              className="w-44"
              value={categoryFilter}
              onChange={(e) => setCategoryFilter(e.target.value)}
            >
              <option value="all">{t("products.allCategories")}</option>
              {categories.map((c) => (
                <option key={c.id} value={String(c.id)}>
                  {c.name}
                </option>
              ))}
              <option value="none">{t("products.noCategory")}</option>
            </Select>
            <Select
              aria-label={t("products.vatType")}
              className="w-36"
              value={vatFilter}
              onChange={(e) => setVatFilter(e.target.value as VatType | "all")}
            >
              <option value="all">{t("products.allVat")}</option>
              <option value="VAT">{t("vat.VAT")}</option>
              <option value="EXEMPT">{t("vat.EXEMPT")}</option>
              <option value="ZERO">{t("vat.ZERO")}</option>
            </Select>
            <Select
              aria-label={t("users.status")}
              className="w-36"
              value={statusFilter}
              onChange={(e) => setStatusFilter(e.target.value as StatusFilter)}
            >
              <option value="active">{t("products.statusActive")}</option>
              <option value="low">{t("products.statusLow")}</option>
              <option value="archived">{t("products.statusArchived")}</option>
              <option value="all">{t("products.statusAll")}</option>
            </Select>
            <Button variant="secondary" onClick={() => setImporting(true)}>
              <FileSpreadsheet /> {t("dataIo.button")}
            </Button>
            <Button onClick={() => setEditing("new")} disabled={!meta}>
              <PackagePlus /> {t("products.add")}
            </Button>
          </>
        }
      />
      <ImportExportDialog
        kind="products"
        open={importing}
        onOpenChange={setImporting}
        onImported={reload}
      />
      {editing && meta && (
        <ProductFormDialog
          product={editing === "new" ? null : editing}
          categories={categories}
          meta={meta}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            reload();
          }}
        />
      )}
      <ConfirmDialog
        open={archiving !== null}
        onOpenChange={(o) => {
          if (!o) setArchiving(null);
        }}
        title={t("products.archiveTitle", { name: archiving?.name ?? "" })}
        description={t("products.archiveBody")}
        confirmLabel={t("products.archive")}
        destructive
        onConfirm={() => {
          if (archiving) void setActive(archiving, false);
        }}
      />
    </>
  );
}
