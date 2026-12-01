import * as RadixDialog from "@radix-ui/react-dialog";
import { Banknote, CircleCheck, Eye, Printer, Smartphone, Wallet } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/field";
import { Kbd } from "@/components/ui/kbd";
import { api, errorMessage } from "@/lib/api";
import type { CheckoutInput, PayMethod, PaymentInput, PostedSale, Quote } from "@/lib/api";
import { centavosToInput, formatPeso } from "@/lib/format";
import { cn } from "@/lib/utils";

import { ReceiptPreviewDialog } from "./ReceiptPreviewDialog";

const QUICK_CASH = ["100", "200", "500", "1000"];

interface Props {
  input: Omit<CheckoutInput, "payments">;
  total: number;
  onPosted: (sale: PostedSale) => void;
  onNewSale: () => void;
  onClose: () => void;
}

/** Take payment. Change is computed by Rust (via quote); posting is one transaction. */
export function PaymentDialog({ input, total, onPosted, onNewSale, onClose }: Props) {
  const { t } = useTranslation();
  const [method, setMethod] = useState<PayMethod>("CASH");
  const [tendered, setTendered] = useState("");
  const [reference, setReference] = useState("");
  const [preview, setPreview] = useState<Quote["payment"]>(null);
  const [posting, setPosting] = useState(false);
  const [printing, setPrinting] = useState(false);
  const [previewing, setPreviewing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [posted, setPosted] = useState<PostedSale | null>(null);
  const fieldRef = useRef<HTMLInputElement>(null);

  const payments: PaymentInput[] =
    method === "CASH"
      ? [{ method, tendered: tendered || null }]
      : [{ method, reference: reference || null }];

  // Live change / validation preview from Rust.
  const payKey = JSON.stringify(payments);
  useEffect(() => {
    if (posted) return;
    let cancelled = false;
    const tm = window.setTimeout(() => {
      api.checkoutQuote({ ...input, payments: JSON.parse(payKey) as PaymentInput[] }).then(
        (q) => {
          if (!cancelled) setPreview(q.payment);
        },
        (e: unknown) => {
          if (!cancelled) setPreview({ ok: false, change: 0, message: errorMessage(e) });
        },
      );
    }, 60);
    return () => {
      cancelled = true;
      window.clearTimeout(tm);
    };
  }, [payKey, input, posted]);

  useEffect(() => {
    fieldRef.current?.focus();
  }, [method]);

  const submit = async (e?: SyntheticEvent) => {
    e?.preventDefault();
    if (posting || !preview?.ok) return;
    setPosting(true);
    setError(null);
    try {
      const sale = await api.checkoutPost({ ...input, payments });
      setPosted(sale);
      setError(sale.drawerKickError);
      onPosted(sale);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setPosting(false);
    }
  };

  const printReceipt = async () => {
    if (!posted || printing) return;
    setPrinting(true);
    setError(null);
    try {
      await api.printReceipt(posted.saleId);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setPrinting(false);
    }
  };

  // After success, Enter starts the next sale.
  useEffect(() => {
    if (!posted) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Enter") {
        e.preventDefault();
        onNewSale();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [posted, onNewSale]);

  const methods: { id: PayMethod; label: string; icon: typeof Banknote }[] = [
    { id: "CASH", label: t("pay.CASH"), icon: Banknote },
    { id: "GCASH", label: t("pay.GCASH"), icon: Smartphone },
    { id: "MAYA", label: t("pay.MAYA"), icon: Wallet },
  ];

  return (
    <RadixDialog.Root
      open
      onOpenChange={(o) => {
        if (!o) (posted ? onNewSale : onClose)();
      }}
    >
      <RadixDialog.Portal>
        <RadixDialog.Overlay className="fixed inset-0 z-50 animate-fade-in bg-overlay" />
        <RadixDialog.Content
          className="fixed top-1/2 left-1/2 z-50 flex max-h-[96vh] w-[min(96vw,560px)] -translate-x-1/2 -translate-y-1/2 animate-scale-in flex-col overflow-auto rounded-2xl border border-border bg-surface-raised shadow-lg"
          onOpenAutoFocus={(e) => {
            // Focus the amount/reference field, never leave focus on the scan box behind.
            e.preventDefault();
            fieldRef.current?.focus();
          }}
        >
          {posted ? (
            <div className="flex flex-col items-center gap-4 p-8 text-center" role="status">
              <RadixDialog.Title className="sr-only">{t("pay.success")}</RadixDialog.Title>
              <RadixDialog.Description className="sr-only">{posted.docNo}</RadixDialog.Description>
              <div className="flex size-16 items-center justify-center rounded-full bg-success-soft text-success-soft-foreground">
                <CircleCheck className="size-9" aria-hidden="true" />
              </div>
              <p className="text-lg font-semibold">{t("pay.success")}</p>
              {posted.change > 0 ? (
                <div className="flex flex-col gap-1">
                  <span className="text-sm text-muted-foreground">{t("pay.changeDue")}</span>
                  <span className="text-6xl font-bold money">{formatPeso(posted.change)}</span>
                </div>
              ) : (
                <span className="text-sm text-muted-foreground">{t("pay.noChange")}</span>
              )}
              <p className="font-mono text-sm text-muted-foreground">
                {posted.docNo} · {formatPeso(posted.totals.total)}
              </p>
              {error && (
                <p className="text-sm text-danger-soft-foreground" role="alert">
                  {error}
                </p>
              )}
              <div className="flex w-full gap-2">
                <Button
                  variant="secondary"
                  className="flex-1"
                  onClick={() => void printReceipt()}
                  disabled={printing}
                >
                  <Printer /> {printing ? t("pay.printing") : t("pay.printReceipt")}
                </Button>
                <Button variant="secondary" onClick={() => setPreviewing(true)} disabled={printing}>
                  <Eye /> {t("receiptPreview.open")}
                </Button>
              </div>
              {previewing && (
                <ReceiptPreviewDialog
                  saleId={posted.saleId}
                  onPrinted={() => setError(null)}
                  onClose={() => setPreviewing(false)}
                />
              )}
              <Button
                size="xl"
                className="mt-2 w-full justify-between"
                onClick={onNewSale}
                autoFocus
              >
                {t("pay.newSale")}
                <Kbd className="border-transparent bg-black/15 text-current">Enter</Kbd>
              </Button>
            </div>
          ) : (
            <form className="flex flex-col gap-5 p-6" onSubmit={(e) => void submit(e)}>
              <div className="flex items-end justify-between gap-4">
                <div>
                  <RadixDialog.Title className="text-lg font-semibold">
                    {t("pay.title")}
                  </RadixDialog.Title>
                  <RadixDialog.Description className="text-sm text-muted-foreground">
                    {t("pay.amountDue")}
                  </RadixDialog.Description>
                </div>
                <span className="text-display money">{formatPeso(total)}</span>
              </div>

              <div
                role="radiogroup"
                aria-label={t("pay.method")}
                className="grid grid-cols-3 gap-2"
              >
                {methods.map(({ id, label, icon: Icon }) => (
                  <button
                    key={id}
                    type="button"
                    role="radio"
                    aria-checked={method === id}
                    onClick={() => {
                      setMethod(id);
                      setError(null);
                    }}
                    className={cn(
                      "flex h-touch-lg items-center justify-center gap-2 rounded-xl border text-sm font-semibold transition-colors duration-150",
                      method === id
                        ? "border-ring bg-brand-soft text-brand-soft-foreground"
                        : "border-border hover:bg-muted",
                    )}
                  >
                    <Icon className="size-5" aria-hidden="true" />
                    {label}
                  </button>
                ))}
              </div>

              {method === "CASH" ? (
                <div className="flex flex-col gap-3">
                  <label className="text-sm font-medium" htmlFor="tendered">
                    {t("pay.cashReceived")}
                  </label>
                  <div className="relative">
                    <span className="pointer-events-none absolute top-1/2 left-4 -translate-y-1/2 text-xl text-muted-foreground">
                      ₱
                    </span>
                    <Input
                      id="tendered"
                      ref={fieldRef}
                      value={tendered}
                      onChange={(e) => setTendered(e.target.value.replace(/[^\d.,]/g, ""))}
                      inputMode="decimal"
                      placeholder={centavosToInput(total)}
                      className="h-16 pl-10 text-right text-3xl font-semibold money"
                      autoComplete="off"
                    />
                  </div>
                  <div className="grid grid-cols-5 gap-2">
                    {QUICK_CASH.map((v) => (
                      <Button
                        key={v}
                        variant="secondary"
                        className="money"
                        onClick={() => setTendered(v)}
                      >
                        ₱{Number(v).toLocaleString("en-PH")}
                      </Button>
                    ))}
                    <Button variant="soft" onClick={() => setTendered(centavosToInput(total))}>
                      {t("pay.exact")}
                    </Button>
                  </div>
                  <div className="flex items-center justify-between rounded-xl bg-muted px-4 py-3">
                    <span className="text-sm font-medium text-muted-foreground">
                      {t("pay.change")}
                    </span>
                    <span className="text-2xl font-bold money">
                      {preview?.ok ? formatPeso(preview.change) : "—"}
                    </span>
                  </div>
                </div>
              ) : (
                <div className="flex flex-col gap-2">
                  <label className="text-sm font-medium" htmlFor="reference">
                    {t("pay.reference", { method: t(`pay.${method}`) })}
                  </label>
                  <Input
                    id="reference"
                    ref={fieldRef}
                    value={reference}
                    onChange={(e) => setReference(e.target.value.toUpperCase())}
                    autoComplete="off"
                    spellCheck={false}
                    className="h-touch-lg font-mono text-lg tracking-wider"
                    placeholder="1234 567 890123"
                  />
                  <p className="text-xs text-muted-foreground">{t("pay.referenceHint")}</p>
                </div>
              )}

              <p
                role="alert"
                className={cn(
                  "min-h-5 text-sm",
                  error || (preview && !preview.ok && (tendered || reference))
                    ? "text-danger-soft-foreground"
                    : "text-transparent",
                )}
              >
                {error ?? (tendered || reference ? preview?.message : null) ?? "."}
              </p>

              <Button
                type="submit"
                size="xl"
                className="w-full justify-between"
                disabled={posting || !preview?.ok}
              >
                {posting ? t("pay.posting") : t("pay.complete")}
                <Kbd className="border-transparent bg-black/15 text-current">Enter</Kbd>
              </Button>
            </form>
          )}
        </RadixDialog.Content>
      </RadixDialog.Portal>
    </RadixDialog.Root>
  );
}
