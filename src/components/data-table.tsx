import {
  ArrowDown,
  ArrowUp,
  ArrowUpDown,
  ChevronLeft,
  ChevronRight,
  CircleX,
  Search,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { useMemo, useState } from "react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { cn } from "@/lib/utils";

import { Button } from "./ui/button";
import { EmptyState } from "./ui/empty-state";
import { Skeleton } from "./ui/skeleton";

export interface Column<T> {
  id: string;
  header: string;
  cell: (row: T) => ReactNode;
  /** Provide to make the column sortable. */
  sortValue?: (row: T) => string | number;
  align?: "left" | "right" | "center";
  className?: string;
}

interface DataTableProps<T> {
  rows: T[] | null;
  columns: Column<T>[];
  rowKey: (row: T) => string | number;
  /** Text searched by the search box (lower-cased by the table). */
  searchText?: (row: T) => string;
  searchPlaceholder?: string;
  /** Extra controls (filters, primary action) shown in the toolbar. */
  toolbar?: ReactNode;
  loading?: boolean;
  error?: string | null;
  onRetry?: () => void;
  empty: { icon: LucideIcon; title: string; description?: string; action?: ReactNode };
  pageSize?: number;
  initialSort?: { id: string; dir: "asc" | "desc" };
  rowClassName?: (row: T) => string | undefined;
}

/** Client-side table: search, sort, paginate, with loading/empty/error states. */
export function DataTable<T>({
  rows,
  columns,
  rowKey,
  searchText,
  searchPlaceholder,
  toolbar,
  loading,
  error,
  onRetry,
  empty,
  pageSize = 10,
  initialSort,
  rowClassName,
}: DataTableProps<T>) {
  const { t } = useTranslation();
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState(initialSort ?? null);
  const [page, setPage] = useState(0);

  const processed = useMemo(() => {
    let out = rows ?? [];
    const q = query.trim().toLowerCase();
    if (q && searchText) out = out.filter((r) => searchText(r).toLowerCase().includes(q));
    const col = sort ? columns.find((c) => c.id === sort.id) : undefined;
    if (sort && col?.sortValue) {
      const get = col.sortValue;
      const dir = sort.dir === "asc" ? 1 : -1;
      out = [...out].sort((a, b) => {
        const va = get(a);
        const vb = get(b);
        const cmp =
          typeof va === "number" && typeof vb === "number"
            ? va - vb
            : String(va).localeCompare(String(vb), undefined, { sensitivity: "base" });
        return cmp * dir;
      });
    }
    return out;
  }, [rows, query, searchText, sort, columns]);

  const pageCount = Math.max(1, Math.ceil(processed.length / pageSize));
  const current = Math.min(page, pageCount - 1);
  const visible = processed.slice(current * pageSize, current * pageSize + pageSize);

  const toggleSort = (id: string) => {
    setSort((s) =>
      s?.id !== id ? { id, dir: "asc" } : s.dir === "asc" ? { id, dir: "desc" } : null,
    );
  };

  const isLoading = loading ?? rows === null;

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        {searchText && (
          <div className="relative min-w-56 flex-1">
            <Search
              className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
              aria-hidden="true"
            />
            <input
              type="search"
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                setPage(0);
              }}
              placeholder={searchPlaceholder ?? t("table.search")}
              aria-label={searchPlaceholder ?? t("table.search")}
              className="h-touch w-full rounded-lg border border-input bg-surface pr-3 pl-9 text-sm shadow-xs placeholder:text-muted-foreground focus:border-ring focus:ring-4 focus:ring-ring/20 focus:outline-none"
            />
          </div>
        )}
        {toolbar}
      </div>

      <div className="overflow-hidden rounded-xl border border-border bg-surface">
        <div className="overflow-x-auto">
          <table className="w-full text-sm">
            <thead className="bg-muted/60 text-left text-xs font-medium text-muted-foreground">
              <tr>
                {columns.map((c) => {
                  const active = sort?.id === c.id;
                  const SortIcon = !active ? ArrowUpDown : sort.dir === "asc" ? ArrowUp : ArrowDown;
                  return (
                    <th
                      key={c.id}
                      scope="col"
                      aria-sort={
                        active ? (sort.dir === "asc" ? "ascending" : "descending") : undefined
                      }
                      className={cn(
                        "h-11 px-4 font-medium whitespace-nowrap",
                        c.align === "right" && "text-right",
                        c.align === "center" && "text-center",
                        c.className,
                      )}
                    >
                      {c.sortValue ? (
                        <button
                          type="button"
                          onClick={() => toggleSort(c.id)}
                          className={cn(
                            "inline-flex items-center gap-1 rounded hover:text-foreground",
                            active && "text-foreground",
                          )}
                        >
                          {c.header}
                          <SortIcon className="size-3.5" aria-hidden="true" />
                        </button>
                      ) : (
                        c.header
                      )}
                    </th>
                  );
                })}
              </tr>
            </thead>
            <tbody>
              {isLoading
                ? Array.from({ length: 4 }, (_, i) => (
                    <tr key={i} className="border-t border-border">
                      {columns.map((c) => (
                        <td key={c.id} className="h-14 px-4">
                          <Skeleton className="h-4 w-3/4" />
                        </td>
                      ))}
                    </tr>
                  ))
                : visible.map((row) => (
                    <tr
                      key={rowKey(row)}
                      className={cn(
                        "border-t border-border transition-colors hover:bg-muted/40",
                        rowClassName?.(row),
                      )}
                    >
                      {columns.map((c) => (
                        <td
                          key={c.id}
                          className={cn(
                            "h-14 px-4",
                            c.align === "right" && "text-right",
                            c.align === "center" && "text-center",
                            c.className,
                          )}
                        >
                          {c.cell(row)}
                        </td>
                      ))}
                    </tr>
                  ))}
            </tbody>
          </table>
        </div>

        {!isLoading && error ? (
          <EmptyState
            icon={CircleX}
            title={t("common.error")}
            description={error}
            action={
              onRetry && (
                <Button variant="secondary" onClick={onRetry}>
                  {t("common.retry")}
                </Button>
              )
            }
          />
        ) : !isLoading && processed.length === 0 ? (
          query ? (
            <EmptyState icon={Search} title={t("table.noMatches", { query })} />
          ) : (
            <EmptyState {...empty} />
          )
        ) : null}
      </div>

      {!isLoading && processed.length > pageSize && (
        <div className="flex items-center justify-between text-sm text-muted-foreground">
          <span>
            {t("table.range", {
              from: current * pageSize + 1,
              to: Math.min(processed.length, (current + 1) * pageSize),
              total: processed.length,
            })}
          </span>
          <div className="flex items-center gap-1">
            <Button
              variant="secondary"
              size="icon"
              aria-label={t("table.prev")}
              disabled={current === 0}
              onClick={() => setPage(current - 1)}
            >
              <ChevronLeft />
            </Button>
            <span className="px-2 tabular-nums">
              {current + 1} / {pageCount}
            </span>
            <Button
              variant="secondary"
              size="icon"
              aria-label={t("table.next")}
              disabled={current >= pageCount - 1}
              onClick={() => setPage(current + 1)}
            >
              <ChevronRight />
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
