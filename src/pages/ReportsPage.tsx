import { Download, FileText, Play, Printer } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import { useTranslation } from "react-i18next";

import { useSettings } from "@/app/SettingsProvider";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { EmptyState } from "@/components/ui/empty-state";
import { Field, Input } from "@/components/ui/field";
import { Skeleton } from "@/components/ui/skeleton";
import { api, errorMessage } from "@/lib/api";
import type { DashboardKpis, ReportCategory, ReportDef, ReportTable } from "@/lib/api";
import { formatPeso } from "@/lib/format";
import {
  RANGE_PRESETS,
  downloadCsv,
  formatCell,
  isNumeric,
  presetRange,
  printReport,
  reportFileName,
  todayManila,
} from "@/lib/reportFormat";
import { cn } from "@/lib/utils";

const CATEGORY_ORDER: ReportCategory[] = [
  "sales",
  "profit",
  "tax",
  "inventory",
  "purchasing",
  "cash",
];

export function ReportsPage() {
  const { t } = useTranslation();
  const { settings } = useSettings();
  const [kpis, setKpis] = useState<DashboardKpis | null>(null);
  const [catalog, setCatalog] = useState<ReportDef[] | null>(null);
  const [selected, setSelected] = useState<string>("sales_daily");
  const [from, setFrom] = useState(todayManila());
  const [to, setTo] = useState(todayManila());
  const [table, setTable] = useState<ReportTable | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let cancelled = false;
    Promise.all([api.dashboardKpis(), api.reportsCatalog()]).then(
      ([k, c]) => {
        if (cancelled) return;
        setKpis(k);
        setCatalog(c);
      },
      (e: unknown) => {
        if (!cancelled) setError(errorMessage(e));
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  const def = catalog?.find((d) => d.id === selected) ?? null;
  const title = (d: ReportDef) =>
    t(`reportCatalog.reports.${d.id}.title`, { defaultValue: d.title });
  const describe = (d: ReportDef) =>
    t(`reportCatalog.reports.${d.id}.description`, { defaultValue: d.description });
  const grouped = useMemo(
    () =>
      CATEGORY_ORDER.map((c) => ({
        category: c,
        reports: (catalog ?? []).filter((d) => d.category === c),
      })).filter((g) => g.reports.length > 0),
    [catalog],
  );
  // The shown table is stale once the report or dates change.
  const current =
    table && table.id === selected && (!table.usesDates || (table.from === from && table.to === to))
      ? table
      : null;

  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const runReport = () =>
    void run(async () => {
      setTable(await api.reportRun(selected, from, to));
    });

  const period = (tb: ReportTable) =>
    tb.usesDates
      ? tb.from === tb.to
        ? tb.from
        : t("reportCatalog.periodRange", { from: tb.from, to: tb.to })
      : t("reportCatalog.asOf", { date: tb.asOf });
  // Report-specific label first (some keys mean different things per report), then shared.
  const columnLabel = (report: string, key: string, fallback: string) =>
    t([`reportCatalog.columnsByReport.${report}.${key}`, `reportCatalog.columns.${key}`], {
      defaultValue: fallback,
    });

  const download = () =>
    void run(async () => {
      if (!def) return;
      const csv = await api.reportExportCsv(selected, from, to);
      const today = todayManila();
      downloadCsv(
        reportFileName({
          id: def.id,
          usesDates: def.usesDates,
          from: def.usesDates ? from : today,
          to: def.usesDates ? to : today,
        }),
        csv,
      );
      toast.success(t("reportCatalog.downloaded"));
    });

  const print = () =>
    void run(async () => {
      const tb = current ?? (await api.reportRun(selected, from, to));
      setTable(tb);
      printReport(tb, {
        title: title(tb),
        period: period(tb),
        store: settings["business.name"] ?? "",
        columns: tb.columns.map((c) => columnLabel(tb.id, c.key, c.label)),
        notes: tb.notes,
      });
    });

  return (
    <div className="space-y-5">
      <header>
        <h1 className="text-2xl font-semibold">{t("reports.title")}</h1>
        <p className="text-muted-foreground">{t("reportCatalog.pageDescription")}</p>
      </header>
      {error && (
        <p role="alert" className="text-sm text-danger-soft-foreground">
          {error}
        </p>
      )}

      <Card>
        <CardHeader>
          <CardTitle>{t("reports.today")}</CardTitle>
        </CardHeader>
        <CardContent className="grid gap-4 sm:grid-cols-2 lg:grid-cols-5">
          {[
            [t("reports.netSales"), kpis ? formatPeso(kpis.salesToday) : "—"],
            [t("reports.sales"), kpis?.transactionsToday ?? "—"],
            [t("reports.averageSale"), kpis ? formatPeso(kpis.averageSaleToday) : "—"],
            [t("reports.lowStock"), kpis?.lowStockCount ?? "—"],
            [t("reports.expiringLots"), kpis?.expiringCount ?? "—"],
          ].map(([label, value]) => (
            <div key={String(label)}>
              <p className="text-sm text-muted-foreground">{label}</p>
              <p className="text-xl font-semibold money">{value}</p>
            </div>
          ))}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t("reports.businessReports")}</CardTitle>
        </CardHeader>
        <CardContent className="grid gap-5 lg:grid-cols-[260px_minmax(0,1fr)]">
          {/* Catalog */}
          <nav aria-label={t("reports.businessReports")} className="flex flex-col gap-4">
            {catalog === null ? (
              <Skeleton className="h-64 w-full" />
            ) : (
              grouped.map((g) => (
                <div key={g.category} className="flex flex-col gap-1">
                  <h3 className="px-2 text-xs font-semibold tracking-wide text-muted-foreground uppercase">
                    {t(`reportCatalog.category.${g.category}`)}
                  </h3>
                  {g.reports.map((d) => (
                    <button
                      key={d.id}
                      type="button"
                      onClick={() => setSelected(d.id)}
                      aria-current={d.id === selected ? "true" : undefined}
                      className={cn(
                        "rounded-lg px-2 py-1.5 text-left text-sm transition-colors hover:bg-muted focus-visible:outline-2 focus-visible:outline-ring",
                        d.id === selected && "bg-brand-soft font-medium text-brand-soft-foreground",
                      )}
                    >
                      {title(d)}
                    </button>
                  ))}
                </div>
              ))
            )}
          </nav>

          {/* Selected report */}
          <section className="flex min-w-0 flex-col gap-4">
            {def && (
              <>
                <div>
                  <h2 className="text-lg font-semibold">{title(def)}</h2>
                  <p className="text-sm text-muted-foreground">{describe(def)}</p>
                </div>
                <div className="flex flex-wrap items-end gap-3">
                  {def.usesDates ? (
                    <>
                      <Field label={t("reports.from")}>
                        {(id) => (
                          <Input
                            id={id}
                            type="date"
                            value={from}
                            max={to}
                            onChange={(e) => setFrom(e.target.value)}
                          />
                        )}
                      </Field>
                      <Field label={t("reports.to")}>
                        {(id) => (
                          <Input
                            id={id}
                            type="date"
                            value={to}
                            min={from}
                            onChange={(e) => setTo(e.target.value)}
                          />
                        )}
                      </Field>
                      <div className="flex flex-wrap gap-1">
                        {RANGE_PRESETS.map((p) => (
                          <Button
                            key={p}
                            variant="ghost"
                            size="sm"
                            onClick={() => {
                              const [a, b] = presetRange(p);
                              setFrom(a);
                              setTo(b);
                            }}
                          >
                            {t(`reportCatalog.preset.${p}`)}
                          </Button>
                        ))}
                      </div>
                    </>
                  ) : (
                    <Badge tone="info">{t("reportCatalog.asOfNow")}</Badge>
                  )}
                </div>
                <div className="flex flex-wrap gap-2">
                  <Button onClick={runReport} disabled={busy}>
                    <Play /> {t("reportCatalog.run")}
                  </Button>
                  <Button variant="secondary" onClick={download} disabled={busy}>
                    <Download /> {t("reportCatalog.downloadCsv")}
                  </Button>
                  <Button variant="secondary" onClick={print} disabled={busy}>
                    <Printer /> {t("reportCatalog.print")}
                  </Button>
                </div>

                {current === null ? (
                  busy ? (
                    <Skeleton className="h-48 w-full" />
                  ) : (
                    <p className="text-sm text-muted-foreground">{t("reportCatalog.runHint")}</p>
                  )
                ) : current.rows.length === 0 ? (
                  <EmptyState icon={FileText} title={t("reportCatalog.empty")} />
                ) : (
                  <div className="flex flex-col gap-2">
                    <p className="text-xs text-muted-foreground">
                      {period(current)} ·{" "}
                      {t("reportCatalog.rowCount", { count: current.rows.length })}
                    </p>
                    <div className="max-h-[60vh] overflow-auto rounded-xl border border-border">
                      <table className="w-full text-sm">
                        <thead className="sticky top-0 bg-surface-raised">
                          <tr>
                            {current.columns.map((c) => (
                              <th
                                key={c.key}
                                scope="col"
                                className={cn(
                                  "border-b border-border px-3 py-2 text-left font-semibold whitespace-nowrap",
                                  isNumeric(c.kind) && "text-right",
                                )}
                              >
                                {columnLabel(current.id, c.key, c.label)}
                              </th>
                            ))}
                          </tr>
                        </thead>
                        <tbody>
                          {current.rows.map((r, i) => (
                            <tr key={i} className="border-b border-border last:border-0">
                              {r.map((cell, j) => {
                                const kind = current.columns[j]?.kind ?? "text";
                                return (
                                  <td
                                    key={j}
                                    className={cn(
                                      "px-3 py-1.5 align-top",
                                      isNumeric(kind) && "text-right money whitespace-nowrap",
                                      typeof cell === "number" &&
                                        cell < 0 &&
                                        "text-danger-soft-foreground",
                                    )}
                                  >
                                    {formatCell(cell, kind)}
                                  </td>
                                );
                              })}
                            </tr>
                          ))}
                        </tbody>
                        {current.totals && (
                          <tfoot className="sticky bottom-0 bg-surface-raised">
                            <tr className="border-t-2 border-foreground/40 font-semibold">
                              {current.totals.map((cell, j) => {
                                const kind = current.columns[j]?.kind ?? "text";
                                return (
                                  <td
                                    key={j}
                                    className={cn(
                                      "px-3 py-2",
                                      isNumeric(kind) && "text-right money whitespace-nowrap",
                                    )}
                                  >
                                    {j === 0 ? t("reportCatalog.total") : formatCell(cell, kind)}
                                  </td>
                                );
                              })}
                            </tr>
                          </tfoot>
                        )}
                      </table>
                    </div>
                    {current.notes.map((n) => (
                      <p key={n} className="text-xs text-muted-foreground">
                        {n}
                      </p>
                    ))}
                  </div>
                )}
              </>
            )}
          </section>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t("reports.journalExport")}</CardTitle>
        </CardHeader>
        <CardContent className="flex flex-col gap-3">
          <p className="text-sm text-muted-foreground">
            {t("reportCatalog.journalHint", { from, to })}
          </p>
          <div>
            <Button
              variant="secondary"
              disabled={busy}
              onClick={() =>
                void run(async () => {
                  downloadCsv(
                    `altpos-journal-${from}-${to}.csv`,
                    await api.journalExportCsv(from, to),
                  );
                  toast.success(t("reports.journalExported"));
                })
              }
            >
              <Download /> {t("reports.exportJournal")}
            </Button>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>{t("reports.auditTrail")}</CardTitle>
        </CardHeader>
        <CardContent className="flex flex-wrap gap-3">
          <p className="w-full text-sm text-muted-foreground">
            {t("reports.auditRangeHint", { from, to })}
          </p>
          <Button
            variant="secondary"
            disabled={busy}
            onClick={() =>
              void run(async () => {
                const r = await api.auditVerify();
                toast.success(
                  r.ok
                    ? t("reports.auditValid", { count: r.entries })
                    : t("reports.auditFailed", { id: r.firstBadId }),
                );
              })
            }
          >
            {t("reports.verifyAudit")}
          </Button>
          <Button
            variant="secondary"
            disabled={busy}
            onClick={() =>
              void run(async () => {
                downloadCsv(`altpos-audit-${from}-${to}.csv`, await api.auditExportCsv(from, to));
                toast.success(t("reports.auditExported"));
              })
            }
          >
            <Download /> {t("reports.exportAudit")}
          </Button>
        </CardContent>
      </Card>
    </div>
  );
}
