import { useCallback, useEffect, useRef, useState } from "react";
import type { SyntheticEvent } from "react";
import { toast } from "sonner";
import { useTranslation } from "react-i18next";

import { useUser } from "@/app/AuthProvider";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Field, Input } from "@/components/ui/field";
import { api, errorMessage, hasRole } from "@/lib/api";
import type { ShiftSummary } from "@/lib/api";
import { formatDateTime, formatPeso } from "@/lib/format";

export function ShiftsPage() {
  const { t } = useTranslation();
  const user = useUser();
  const canCashOut = hasRole(user, "manager");
  const cashForm = useRef<HTMLFormElement>(null);
  const [summary, setSummary] = useState<ShiftSummary | null>(null);
  const [opening, setOpening] = useState("");
  const [counted, setCounted] = useState("");
  const [amount, setAmount] = useState("");
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(async () => {
    try {
      setSummary(await api.shiftSummary());
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    let cancelled = false;
    api.shiftSummary().then(
      (value) => {
        if (!cancelled) setSummary(value);
      },
      (e: unknown) => {
        if (!cancelled) setError(errorMessage(e));
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);
  const act = async (fn: () => Promise<unknown>, message: string, onDone?: () => void) => {
    setBusy(true);
    setError(null);
    try {
      await fn();
      toast.success(message);
      onDone?.();
      await load();
    } catch (e) {
      // Also as a toast: the inline message is at the top of a long page.
      const msg = errorMessage(e);
      setError(msg);
      toast.error(msg);
    } finally {
      setBusy(false);
    }
  };
  const run =
    (fn: () => Promise<unknown>, success: string, onDone?: () => void) => (e: SyntheticEvent) => {
      e.preventDefault();
      void act(fn, success, onDone);
    };
  const clearCash = () => {
    setAmount("");
    setReason("");
  };
  return (
    <div className="space-y-5">
      <header>
        <h1 className="text-2xl font-semibold">{t("shifts.title")}</h1>
        <p className="text-muted-foreground">{t("shifts.description")}</p>
      </header>
      {error && (
        <p role="alert" className="text-sm text-danger-soft-foreground">
          {error}
        </p>
      )}
      {!summary ? (
        <Card>
          <CardHeader>
            <CardTitle>{t("shifts.openTitle")}</CardTitle>
          </CardHeader>
          <CardContent>
            <form
              className="flex items-end gap-3"
              onSubmit={run(
                () => api.shiftOpen(opening),
                t("shifts.opened"),
                () => setOpening(""),
              )}
            >
              <Field label={t("shifts.openingCash")}>
                {(id, describedBy) => (
                  <Input
                    id={id}
                    aria-describedby={describedBy}
                    inputMode="decimal"
                    value={opening}
                    onChange={(e) => setOpening(e.target.value)}
                  />
                )}
              </Field>
              <Button type="submit" disabled={busy}>
                {t("shifts.open")}
              </Button>
            </form>
          </CardContent>
        </Card>
      ) : (
        <>
          <Card>
            <CardHeader>
              <CardTitle>{t("shifts.shiftNumber", { id: summary.shift.id })}</CardTitle>
              <p className="text-muted-foreground">
                {t("shifts.openedBy", {
                  date: formatDateTime(summary.shift.openedAt),
                  name: summary.shift.userName,
                })}
              </p>
            </CardHeader>
            <CardContent className="grid gap-3 sm:grid-cols-3">
              <p>
                {t("shifts.openingCashTotal")}{" "}
                <strong>{formatPeso(summary.shift.openingCashCentavos)}</strong>
              </p>
              <p>
                {t("shifts.grossSales")} <strong>{formatPeso(summary.grossCentavos)}</strong>
              </p>
              <p>
                {t("shifts.discountsTotal")}{" "}
                <strong>{formatPeso(summary.discountsCentavos)}</strong>
              </p>
              <p>
                {t("shifts.seniorDiscount")}{" "}
                <strong>{formatPeso(summary.seniorDiscountCentavos)}</strong>
              </p>
              <p>
                {t("shifts.pwdDiscount")} <strong>{formatPeso(summary.pwdDiscountCentavos)}</strong>
              </p>
              <p>
                {t("shifts.otherDiscount")}{" "}
                <strong>{formatPeso(summary.otherDiscountCentavos)}</strong>
              </p>
              <p>
                {t("shifts.netSales")} <strong>{formatPeso(summary.netSalesCentavos)}</strong>
              </p>
              <p>
                {t("shifts.vatable")} <strong>{formatPeso(summary.vatableCentavos)}</strong>
              </p>
              <p>
                {t("shifts.vat")} <strong>{formatPeso(summary.vatCentavos)}</strong>
              </p>
              <p>
                {t("shifts.vatExempt")} <strong>{formatPeso(summary.vatExemptCentavos)}</strong>
              </p>
              <p>
                {t("shifts.zeroRated")} <strong>{formatPeso(summary.zeroRatedCentavos)}</strong>
              </p>
              <p>
                {t("shifts.expectedDrawer")}{" "}
                <strong>{formatPeso(summary.expectedCashCentavos)}</strong>
              </p>
              <p>
                {t("shifts.cashSales")} <strong>{formatPeso(summary.cashSalesCentavos)}</strong>
              </p>
              <p>
                {t("shifts.cashReversals")}{" "}
                <strong>{formatPeso(summary.cashReversalsCentavos)}</strong>
              </p>
              <p>
                {t("shifts.nonCashSales")} <strong>{formatPeso(summary.nonCashCentavos)}</strong>
              </p>
              <p>
                {t("shifts.cashIn")} <strong>{formatPeso(summary.cashInCentavos)}</strong>
              </p>
              <p>
                {t("shifts.cashOut")} <strong>{formatPeso(summary.cashOutCentavos)}</strong>
              </p>
              <p>
                {t("shifts.sales")} <strong>{summary.saleCount}</strong>
              </p>
              <p>
                {t("shifts.voids")} <strong>{summary.voidCount}</strong> ·{" "}
                {formatPeso(summary.voidCentavos)}
              </p>
              <p>
                {t("shifts.refunds")} <strong>{summary.refundCount}</strong> ·{" "}
                {formatPeso(summary.refundCentavos)}
              </p>
              <p>
                {t("shifts.documentRange")}{" "}
                <strong>
                  {summary.firstDocument ?? "—"} – {summary.lastDocument ?? "—"}
                </strong>
              </p>
              {summary.paymentTotals.map((payment) => (
                <p key={payment.method}>
                  {t(`shifts.method.${payment.method}`, { defaultValue: payment.method })}{" "}
                  <strong>{formatPeso(payment.amountCentavos)}</strong>
                </p>
              ))}
            </CardContent>
          </Card>
          <div className="grid gap-4 lg:grid-cols-2">
            <Card>
              <CardHeader>
                <CardTitle>{t("shifts.cashMovement")}</CardTitle>
              </CardHeader>
              <CardContent>
                <form
                  ref={cashForm}
                  className="space-y-3"
                  onSubmit={run(
                    () => api.cashMove("IN", amount, reason),
                    t("shifts.cashInRecorded"),
                    clearCash,
                  )}
                >
                  <Field label={t("shifts.amount")}>
                    {(id, describedBy) => (
                      <Input
                        id={id}
                        aria-describedby={describedBy}
                        inputMode="decimal"
                        value={amount}
                        onChange={(e) => setAmount(e.target.value)}
                        required
                      />
                    )}
                  </Field>
                  <Field label={t("shifts.reason")}>
                    {(id, describedBy) => (
                      <Input
                        id={id}
                        aria-describedby={describedBy}
                        value={reason}
                        onChange={(e) => setReason(e.target.value)}
                        required
                        minLength={3}
                        maxLength={200}
                      />
                    )}
                  </Field>
                  <div className="flex gap-2">
                    <Button type="submit" disabled={busy}>
                      {t("shifts.recordCashIn")}
                    </Button>
                    {canCashOut && (
                      <Button
                        type="button"
                        variant="secondary"
                        disabled={busy}
                        onClick={() => {
                          // Same field checks as Cash in before sending.
                          if (cashForm.current?.reportValidity() === false) return;
                          void act(
                            () => api.cashMove("OUT", amount, reason),
                            t("shifts.cashOutRecorded"),
                            clearCash,
                          );
                        }}
                      >
                        {t("shifts.cashOutManager")}
                      </Button>
                    )}
                  </div>
                </form>
              </CardContent>
            </Card>
            <Card>
              <CardHeader>
                <CardTitle>{t("shifts.closeShift")}</CardTitle>
              </CardHeader>
              <CardContent>
                <form
                  className="space-y-3"
                  onSubmit={run(
                    () => api.shiftClose(counted),
                    t("shifts.closed"),
                    () => setCounted(""),
                  )}
                >
                  <p>
                    {t("shifts.expectedCash")}{" "}
                    <strong>{formatPeso(summary.expectedCashCentavos)}</strong>
                  </p>
                  <Field label={t("shifts.countedCash")}>
                    {(id, describedBy) => (
                      <Input
                        id={id}
                        aria-describedby={describedBy}
                        inputMode="decimal"
                        value={counted}
                        onChange={(e) => setCounted(e.target.value)}
                        required
                      />
                    )}
                  </Field>
                  <div className="flex gap-2">
                    <Button type="submit" disabled={busy}>
                      {t("shifts.closeShift")}
                    </Button>
                    <Button
                      type="button"
                      variant="secondary"
                      disabled={busy}
                      onClick={() => void act(() => api.xReading(), t("shifts.xSaved"))}
                    >
                      {t("shifts.saveX")}
                    </Button>
                  </div>
                </form>
              </CardContent>
            </Card>
          </div>
        </>
      )}
    </div>
  );
}
