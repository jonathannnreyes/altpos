// Display, download and print helpers for report tables. All numbers arrive
// from Rust already computed; these functions only format them.
import type { ReportCell, ReportColumnKind, ReportTable } from "@/lib/api";
import { formatDateTime, formatPeso, formatQty } from "@/lib/format";
import { printHtml } from "@/lib/print";

export function formatCell(cell: ReportCell, kind: ReportColumnKind): string {
  if (cell === null) return "";
  if (typeof cell === "string") return kind === "dateTime" ? formatDateTime(cell) : cell;
  switch (kind) {
    case "money":
      return formatPeso(cell);
    case "qty":
      return formatQty(cell);
    case "percent":
      return `${(cell / 100).toFixed(2)}%`;
    case "int":
      return cell.toLocaleString("en-PH");
    default:
      return String(cell);
  }
}

export const isNumeric = (kind: ReportColumnKind) =>
  kind === "money" || kind === "qty" || kind === "int" || kind === "percent";

/** Save text as a UTF-8 CSV file (with BOM so Excel reads ₱ and ñ correctly). */
export function downloadCsv(name: string, csv: string) {
  const url = URL.createObjectURL(new Blob(["﻿", csv], { type: "text/csv;charset=utf-8" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  URL.revokeObjectURL(url);
}

export function reportFileName(table: Pick<ReportTable, "id" | "from" | "to" | "usesDates">) {
  const range = table.usesDates
    ? table.from === table.to
      ? table.from
      : `${table.from}_to_${table.to}`
    : `as-of-${table.from}`;
  return `altpos-${table.id.replace(/_/g, "-")}-${range}.csv`;
}

// ------------------------------------------------------------------ dates

/** Today's date in Manila as YYYY-MM-DD. */
export const todayManila = () =>
  new Intl.DateTimeFormat("en-CA", {
    timeZone: "Asia/Manila",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  }).format(new Date());

const toDate = (ymd: string) => new Date(`${ymd}T00:00:00Z`);
const toYmd = (d: Date) => d.toISOString().slice(0, 10);
const addDays = (ymd: string, n: number) => {
  const d = toDate(ymd);
  d.setUTCDate(d.getUTCDate() + n);
  return toYmd(d);
};

export type RangePreset = "today" | "yesterday" | "last7" | "thisMonth" | "lastMonth" | "thisYear";
export const RANGE_PRESETS: RangePreset[] = [
  "today",
  "yesterday",
  "last7",
  "thisMonth",
  "lastMonth",
  "thisYear",
];

export function presetRange(preset: RangePreset, today = todayManila()): [string, string] {
  const [y, m] = today.split("-").map(Number) as [number, number];
  const monthStart = (yy: number, mm: number) => toYmd(new Date(Date.UTC(yy, mm - 1, 1)));
  switch (preset) {
    case "today":
      return [today, today];
    case "yesterday":
      return [addDays(today, -1), addDays(today, -1)];
    case "last7":
      return [addDays(today, -6), today];
    case "thisMonth":
      return [monthStart(y, m), today];
    case "lastMonth": {
      const start = monthStart(m === 1 ? y - 1 : y, m === 1 ? 12 : m - 1);
      return [start, addDays(monthStart(y, m), -1)];
    }
    case "thisYear":
      return [`${String(y)}-01-01`, today];
  }
}

// ------------------------------------------------------------------ print

const escapeHtml = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${String(c.charCodeAt(0))};`);

/**
 * Print a report through the system print dialog (choose "Microsoft Print to
 * PDF" to save a PDF). Rendered in a hidden frame so the app UI isn't printed.
 */
export function printReport(
  table: ReportTable,
  labels: { title: string; period: string; columns: string[]; notes: string[]; store: string },
) {
  const head = labels.columns
    .map(
      (c, i) =>
        `<th class="${isNumeric(table.columns[i]?.kind ?? "text") ? "num" : ""}">${escapeHtml(c)}</th>`,
    )
    .join("");
  const row = (r: ReportCell[], cls = "") =>
    `<tr class="${cls}">${r
      .map((cell, i) => {
        const kind = table.columns[i]?.kind ?? "text";
        return `<td class="${isNumeric(kind) ? "num" : ""}">${escapeHtml(formatCell(cell, kind))}</td>`;
      })
      .join("")}</tr>`;
  const body =
    table.rows.map((r) => row(r)).join("") + (table.totals ? row(table.totals, "total") : "");
  const html = `<!doctype html><html><head><meta charset="utf-8"><title>${escapeHtml(labels.title)}</title>
<style>
  @page { size: A4 landscape; margin: 12mm; }
  body { font: 10pt system-ui, "Segoe UI", sans-serif; color: #111; }
  h1 { font-size: 14pt; margin: 0 0 2px; }
  .meta { color: #555; margin-bottom: 10px; }
  table { border-collapse: collapse; width: 100%; }
  th, td { border-bottom: 1px solid #ddd; padding: 3px 6px; text-align: left; vertical-align: top; }
  th { background: #f2f2f2; font-weight: 600; }
  .num { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  tr.total td { font-weight: 700; border-top: 2px solid #111; }
  .notes { margin-top: 10px; color: #555; font-size: 9pt; }
</style></head><body>
<h1>${escapeHtml(labels.title)}</h1>
<div class="meta">${escapeHtml(labels.store)} · ${escapeHtml(labels.period)}</div>
<table><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table>
<div class="notes">${labels.notes.map((n) => `<p>${escapeHtml(n)}</p>`).join("")}</div>
</body></html>`;

  printHtml(html);
}
