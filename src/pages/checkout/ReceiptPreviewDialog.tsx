import { Printer } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { api, errorMessage } from "@/lib/api";
import type { ReceiptPreview } from "@/lib/api";

interface Props {
  saleId: number;
  /** Called after the receipt was sent to the printer; the preview then closes. */
  onPrinted?: () => void;
  onClose: () => void;
}

/**
 * Shows the receipt exactly as the printer will receive it. The text is
 * rendered by the same Rust code that builds the ESC/POS document, at the
 * configured paper width, including the REPRINT marker when it applies.
 */
export function ReceiptPreviewDialog({ saleId, onPrinted, onClose }: Props) {
  const { t } = useTranslation();
  const [preview, setPreview] = useState<ReceiptPreview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [printing, setPrinting] = useState(false);
  const [printError, setPrintError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    api.receiptPreview(saleId).then(
      (p) => {
        if (!cancelled) setPreview(p);
      },
      (e: unknown) => {
        if (!cancelled) setError(errorMessage(e));
      },
    );
    return () => {
      cancelled = true;
    };
  }, [saleId]);

  const print = async () => {
    if (printing) return;
    setPrinting(true);
    setPrintError(null);
    try {
      await api.printReceipt(saleId);
      onPrinted?.();
      onClose();
    } catch (e) {
      setPrintError(errorMessage(e));
    } finally {
      setPrinting(false);
    }
  };

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={t("receiptPreview.title")}
      description={
        preview
          ? t("receiptPreview.description", {
              doc: preview.docNo,
              mm: preview.paperWidthMm,
              chars: preview.width,
            })
          : undefined
      }
      className="w-[min(94vw,520px)]"
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("receiptPreview.close")}
          </Button>
          <Button onClick={() => void print()} disabled={!preview || printing} autoFocus>
            <Printer /> {printing ? t("receiptPreview.printing") : t("receiptPreview.print")}
          </Button>
        </>
      }
    >
      {error ? (
        <p className="text-sm text-danger-soft-foreground" role="alert">
          {error}
        </p>
      ) : preview ? (
        <div className="flex flex-col items-center gap-3">
          {printError && (
            <p className="w-full text-sm text-danger-soft-foreground" role="alert">
              {printError}
            </p>
          )}
          {preview.reprint && (
            <p className="w-full text-sm text-muted-foreground">
              {t("receiptPreview.reprintNote")}
            </p>
          )}
          <div className="rounded-md border border-dashed border-border bg-surface px-3 py-4 shadow-xs">
            <pre
              aria-label={t("receiptPreview.paperLabel")}
              className="font-mono text-xs leading-snug whitespace-pre text-foreground"
              style={{ width: `${String(preview.width)}ch` }}
            >
              {preview.text}
            </pre>
          </div>
        </div>
      ) : (
        <div className="flex flex-col gap-2" aria-label={t("receiptPreview.loading")}>
          <Skeleton className="h-4 w-2/3" />
          <Skeleton className="h-4 w-full" />
          <Skeleton className="h-4 w-5/6" />
          <Skeleton className="h-40 w-full" />
        </div>
      )}
    </Dialog>
  );
}
