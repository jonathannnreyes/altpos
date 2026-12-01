import { useState } from "react";
import type { SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { Field, Input } from "@/components/ui/field";
import type { Product } from "@/lib/api";
import { milliToInput } from "@/lib/format";
import { parseQtyMilli } from "@/lib/qty";

/** Enter a quantity: weight for sold-by-weight items, a count otherwise. */
export function QtyDialog({
  product,
  initialMilli,
  onApply,
  onClose,
}: {
  product: Product;
  initialMilli: number | null;
  onApply: (qtyMilli: number) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [value, setValue] = useState(initialMilli ? milliToInput(initialMilli) : "");
  const [error, setError] = useState<string | null>(null);
  const unit = t(`units.${product.unit}`, { defaultValue: product.unit });

  const submit = (e: SyntheticEvent) => {
    e.preventDefault();
    const milli = parseQtyMilli(value, product.isWeighted);
    if (milli === null || milli > 10_000_000) {
      setError(product.isWeighted ? t("cart.qtyInvalidWeight") : t("cart.qtyInvalidCount"));
      return;
    }
    onApply(milli);
  };

  return (
    <Dialog
      open
      onOpenChange={(o) => {
        if (!o) onClose();
      }}
      title={product.name}
      description={product.isWeighted ? t("cart.enterWeight", { unit }) : t("cart.enterQty")}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button type="submit" form="qty-form">
            {t("cart.setQty")}
          </Button>
        </>
      }
    >
      <form id="qty-form" onSubmit={submit}>
        <Field label={t("cart.qtyIn", { unit })} error={error}>
          {(id, d) => (
            <Input
              id={id}
              aria-describedby={d}
              value={value}
              onChange={(e) => {
                setValue(e.target.value.replace(/[^\d.]/g, ""));
                setError(null);
              }}
              inputMode="decimal"
              autoFocus
              className="h-touch-lg text-right text-2xl tabular-nums"
              placeholder={product.isWeighted ? "0.250" : "1"}
            />
          )}
        </Field>
      </form>
    </Dialog>
  );
}
