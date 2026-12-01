import { Download, FileSpreadsheet, FileUp, Upload } from "lucide-react";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { api, errorMessage } from "@/lib/api";
import type { FileFormat, ImportAction, ImportKind, ImportResult } from "@/lib/api";
import { downloadBytes, fileBytes } from "@/lib/download";
import { cn } from "@/lib/utils";

const TONE: Record<ImportAction, "success" | "info" | "neutral" | "danger"> = {
  create: "success",
  update: "info",
  unchanged: "neutral",
  error: "danger",
};

/**
 * Template download, export, and two-step import (preview, then import) for
 * products or suppliers. Excel (.xlsx) or CSV.
 */
export function ImportExportDialog({
  kind,
  open,
  onOpenChange,
  onImported,
}: {
  kind: ImportKind;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onImported: () => void;
}) {
  const { t } = useTranslation();
  const fileInput = useRef<HTMLInputElement>(null);
  const [file, setFile] = useState<{ name: string; bytes: number[] } | null>(null);
  const [preview, setPreview] = useState<ImportResult | null>(null);
  const [onlyNotable, setOnlyNotable] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const reset = () => {
    setFile(null);
    setPreview(null);
    setError(null);
    if (fileInput.current) fileInput.current.value = "";
  };

  const save = async (what: "template" | "export", format: FileFormat) => {
    try {
      const f =
        what === "template"
          ? await api.importTemplate(kind, format)
          : await api.dataExport(kind, format);
      downloadBytes(f.fileName, f.mime, f.bytes);
      toast.success(t("dataIo.downloaded", { name: f.fileName }));
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  const choose = async (picked: File | undefined) => {
    if (!picked) return;
    setBusy(true);
    setError(null);
    setPreview(null);
    try {
      const bytes = await fileBytes(picked);
      setFile({ name: picked.name, bytes });
      setPreview(await api.importPreview(kind, picked.name, bytes));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const commit = async () => {
    if (!file) return;
    setBusy(true);
    setError(null);
    try {
      const done = await api.importCommit(kind, file.name, file.bytes);
      toast.success(t("dataIo.imported", { created: done.created, updated: done.updated }));
      reset();
      onImported();
      onOpenChange(false);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const rows = preview?.rows.filter((r) => !onlyNotable || r.action !== "unchanged") ?? [];
  const nothingToDo = preview !== null && preview.created + preview.updated === 0;

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => {
        if (!o) reset();
        onOpenChange(o);
      }}
      title={t(`dataIo.title.${kind}`)}
      description={t(`dataIo.intro.${kind}`)}
      className="w-[min(96vw,980px)]"
      footer={
        preview ? (
          <>
            <Button variant="secondary" onClick={reset} disabled={busy}>
              {t("dataIo.chooseAnother")}
            </Button>
            <Button
              onClick={() => void commit()}
              disabled={busy || preview.errors > 0 || nothingToDo}
            >
              <Upload /> {t("dataIo.import", { count: preview.created + preview.updated })}
            </Button>
          </>
        ) : undefined
      }
    >
      <div className="flex flex-col gap-5">
        {!preview && (
          <div className="grid gap-4 md:grid-cols-2">
            <section className="flex flex-col gap-2 rounded-xl border border-border p-4">
              <h3 className="flex items-center gap-2 font-semibold">
                <FileSpreadsheet className="size-4 text-brand-text" aria-hidden="true" />
                {t("dataIo.templateTitle")}
              </h3>
              <p className="text-sm text-muted-foreground">{t(`dataIo.templateBody.${kind}`)}</p>
              <div className="mt-auto flex flex-wrap gap-2 pt-1">
                <Button size="sm" variant="secondary" onClick={() => void save("template", "xlsx")}>
                  <Download /> {t("dataIo.excelTemplate")}
                </Button>
                <Button size="sm" variant="ghost" onClick={() => void save("template", "csv")}>
                  {t("dataIo.csvTemplate")}
                </Button>
              </div>
            </section>
            <section className="flex flex-col gap-2 rounded-xl border border-border p-4">
              <h3 className="flex items-center gap-2 font-semibold">
                <Download className="size-4 text-brand-text" aria-hidden="true" />
                {t("dataIo.exportTitle")}
              </h3>
              <p className="text-sm text-muted-foreground">{t(`dataIo.exportBody.${kind}`)}</p>
              <div className="mt-auto flex flex-wrap gap-2 pt-1">
                <Button size="sm" variant="secondary" onClick={() => void save("export", "xlsx")}>
                  <Download /> {t("dataIo.exportExcel")}
                </Button>
                <Button size="sm" variant="ghost" onClick={() => void save("export", "csv")}>
                  {t("dataIo.exportCsv")}
                </Button>
              </div>
            </section>
            <section className="flex flex-col gap-3 rounded-xl border-2 border-dashed border-border p-4 md:col-span-2">
              <h3 className="flex items-center gap-2 font-semibold">
                <FileUp className="size-4 text-brand-text" aria-hidden="true" />
                {t("dataIo.importTitle")}
              </h3>
              <p className="text-sm text-muted-foreground">{t(`dataIo.importBody.${kind}`)}</p>
              <div>
                <input
                  ref={fileInput}
                  type="file"
                  accept=".xlsx,.xls,.ods,.csv"
                  className="sr-only"
                  onChange={(e) => void choose(e.target.files?.[0])}
                />
                <Button onClick={() => fileInput.current?.click()} disabled={busy}>
                  <FileUp /> {busy ? t("dataIo.checking") : t("dataIo.chooseFile")}
                </Button>
              </div>
            </section>
          </div>
        )}

        {error && (
          <p
            role="alert"
            className="rounded-lg bg-danger-soft px-3 py-2 text-sm text-danger-soft-foreground"
          >
            {error}
          </p>
        )}

        {preview && (
          <>
            <div className="flex flex-wrap items-center gap-2 text-sm">
              <span className="font-medium">{preview.fileName}</span>
              <Badge tone="success">{t("dataIo.countCreate", { count: preview.created })}</Badge>
              <Badge tone="info">{t("dataIo.countUpdate", { count: preview.updated })}</Badge>
              <Badge tone="neutral">
                {t("dataIo.countUnchanged", { count: preview.unchanged })}
              </Badge>
              {preview.errors > 0 && (
                <Badge tone="danger">{t("dataIo.countError", { count: preview.errors })}</Badge>
              )}
              <label className="ml-auto flex items-center gap-2 text-muted-foreground">
                <input
                  type="checkbox"
                  checked={onlyNotable}
                  onChange={(e) => setOnlyNotable(e.target.checked)}
                />
                {t("dataIo.hideUnchanged")}
              </label>
            </div>
            {preview.errors > 0 ? (
              <p className="rounded-lg bg-danger-soft px-3 py-2 text-sm text-danger-soft-foreground">
                {t("dataIo.fixErrors")}
              </p>
            ) : nothingToDo ? (
              <p className="text-sm text-muted-foreground">{t("dataIo.nothingToDo")}</p>
            ) : (
              <p className="text-sm text-muted-foreground">{t("dataIo.readyToImport")}</p>
            )}
            {preview.ignoredColumns.length > 0 && (
              <p className="text-xs text-muted-foreground">
                {t("dataIo.ignoredColumns", { columns: preview.ignoredColumns.join(", ") })}
              </p>
            )}
            <div className="max-h-[45vh] overflow-auto rounded-lg border border-border">
              <table className="w-full text-sm">
                <thead className="sticky top-0 bg-muted text-left text-xs text-muted-foreground">
                  <tr>
                    <th className="px-3 py-2 font-medium">{t("dataIo.row")}</th>
                    <th className="px-3 py-2 font-medium">{t("dataIo.item")}</th>
                    <th className="px-3 py-2 font-medium">{t("dataIo.result")}</th>
                    <th className="px-3 py-2 font-medium">{t("dataIo.details")}</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map((r) => (
                    <tr
                      key={r.rowNo}
                      className={cn(
                        "border-t border-border align-top",
                        r.action === "error" && "bg-danger-soft/40",
                      )}
                    >
                      <td className="px-3 py-2 text-muted-foreground tabular-nums">{r.rowNo}</td>
                      <td className="px-3 py-2 font-medium">{r.label || "—"}</td>
                      <td className="px-3 py-2">
                        <Badge tone={TONE[r.action]}>{t(`dataIo.action.${r.action}`)}</Badge>
                      </td>
                      <td className="px-3 py-2">
                        {[...r.messages, ...r.changes].map((m) => (
                          <div
                            key={m}
                            className={
                              r.action === "error"
                                ? "text-danger-soft-foreground"
                                : "text-muted-foreground"
                            }
                          >
                            {m}
                          </div>
                        ))}
                      </td>
                    </tr>
                  ))}
                  {rows.length === 0 && (
                    <tr>
                      <td colSpan={4} className="px-3 py-6 text-center text-muted-foreground">
                        {t("dataIo.noRowsShown")}
                      </td>
                    </tr>
                  )}
                </tbody>
              </table>
            </div>
          </>
        )}
      </div>
    </Dialog>
  );
}
