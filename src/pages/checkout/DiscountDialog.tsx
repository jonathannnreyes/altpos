import { useState } from "react";
import type { SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";

import { Segmented } from "@/components/catalog-bits";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { CheckboxField, Field, Input } from "@/components/ui/field";
import type { DiscountInput } from "@/lib/api";

type Kind = DiscountInput["kind"];

/** Choose one sale-level discount. SC/PWD require the customer's details. */
export function DiscountDialog({
  current,
  onApply,
  onRemove,
  onClose,
}: {
  current: DiscountInput | null;
  onApply: (d: DiscountInput) => void;
  onRemove: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [kind, setKind] = useState<Kind>(current?.kind ?? "SENIOR");
  const sc = current && (current.kind === "SENIOR" || current.kind === "PWD") ? current : null;
  const [name, setName] = useState(sc?.customerName ?? "");
  const [idNo, setIdNo] = useState(sc?.idNo ?? "");
  const [tin, setTin] = useState(sc?.tin ?? "");
  const [booklet, setBooklet] = useState(sc?.bookletConfirmed ?? false);
  const [rate, setRate] = useState(current?.kind === "PERCENT" ? current.rate : "");
  const [amount, setAmount] = useState(current?.kind === "AMOUNT" ? current.amount : "");

  const submit = (e: SyntheticEvent) => {
    e.preventDefault();
    if (kind === "SENIOR" || kind === "PWD") {
      onApply({
        kind,
        customerName: name,
        idNo,
        tin: tin.trim() ? tin : null,
        bookletConfirmed: booklet,
      });
    } else if (kind === "PERCENT") {
      onApply({ kind, rate });
    } else {
      onApply({ kind, amount });
    }
  };

  const scPwd = kind === "SENIOR" || kind === "PWD";
  const canApply = scPwd
    ? name.trim() !== "" && idNo.trim() !== ""
    : kind === "PERCENT"
      ? rate.trim() !== ""
      : amount.trim() !== "";

  return (
    <Dialog
      open
      onOpenChange={(o) => {
        if (!o) onClose();
      }}
      title={t("discount.title")}
      description={t("discount.oneOnly")}
      className="w-[min(94vw,560px)]"
      footer={
        <>
          {current && (
            <Button
              variant="ghost"
              className="mr-auto text-danger-soft-foreground"
              onClick={onRemove}
            >
              {t("discount.remove")}
            </Button>
          )}
          <Button variant="secondary" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button type="submit" form="discount-form" disabled={!canApply}>
            {t("discount.apply")}
          </Button>
        </>
      }
    >
      <form id="discount-form" className="flex flex-col gap-4" onSubmit={submit}>
        <Segmented
          label={t("discount.type")}
          value={kind}
          onChange={setKind}
          options={[
            { value: "SENIOR", label: t("discount.SENIOR") },
            { value: "PWD", label: t("discount.PWD") },
            { value: "PERCENT", label: t("discount.PERCENT") },
            { value: "AMOUNT", label: t("discount.AMOUNT") },
          ]}
        />
        {scPwd ? (
          <>
            <p className="rounded-lg bg-info-soft px-3 py-2 text-sm text-info-soft-foreground">
              {t("discount.scPwdHint")}
            </p>
            <Field label={t("discount.customerName")}>
              {(id) => (
                <Input id={id} value={name} onChange={(e) => setName(e.target.value)} autoFocus />
              )}
            </Field>
            <div className="grid grid-cols-2 gap-3">
              <Field label={kind === "SENIOR" ? t("discount.oscaId") : t("discount.pwdId")}>
                {(id) => (
                  <Input
                    id={id}
                    value={idNo}
                    onChange={(e) => setIdNo(e.target.value)}
                    className="font-mono"
                  />
                )}
              </Field>
              <Field label={t("discount.tin")} hint={t("discount.optional")}>
                {(id, d) => (
                  <Input
                    id={id}
                    aria-describedby={d}
                    value={tin}
                    onChange={(e) => setTin(e.target.value)}
                    className="font-mono"
                  />
                )}
              </Field>
            </div>
            <CheckboxField
              label={t("discount.booklet")}
              hint={t("discount.bookletHint")}
              checked={booklet}
              onChange={setBooklet}
            />
          </>
        ) : kind === "PERCENT" ? (
          <Field label={t("discount.percent")} hint={t("discount.percentHint")}>
            {(id, d) => (
              <Input
                id={id}
                aria-describedby={d}
                value={rate}
                onChange={(e) => setRate(e.target.value.replace(/[^\d.]/g, ""))}
                inputMode="decimal"
                autoFocus
                className="text-right text-lg tabular-nums"
                placeholder="10"
              />
            )}
          </Field>
        ) : (
          <Field label={t("discount.amount")} hint={t("discount.amountHint")}>
            {(id, d) => (
              <Input
                id={id}
                aria-describedby={d}
                value={amount}
                onChange={(e) => setAmount(e.target.value.replace(/[^\d.,]/g, ""))}
                inputMode="decimal"
                autoFocus
                className="text-right text-lg tabular-nums"
                placeholder="0.00"
              />
            )}
          </Field>
        )}
        <p className="text-xs text-muted-foreground">{t("discount.approvalNote")}</p>
      </form>
    </Dialog>
  );
}
