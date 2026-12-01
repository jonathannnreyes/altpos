import { useRef, useState } from "react";
import type { KeyboardEvent, SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { Segmented } from "@/components/catalog-bits";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { CheckboxField, Field, Input, Select } from "@/components/ui/field";
import { api, errorMessage } from "@/lib/api";
import type { CatalogMeta, Category, Product, ProductInput, ScPwdType, VatType } from "@/lib/api";
import { centavosToInput, milliToInput } from "@/lib/format";

interface Props {
  product: Product | null;
  categories: Category[];
  meta: CatalogMeta;
  onClose: () => void;
  onSaved: (p: Product) => void;
}

function initialInput(p: Product | null): ProductInput {
  return {
    sku: p?.sku ?? "",
    barcode: p?.barcode ?? "",
    name: p?.name ?? "",
    categoryId: p?.categoryId ?? null,
    unit: p?.unit ?? "pc",
    price: p ? centavosToInput(p.priceCentavos) : "",
    cost: p ? centavosToInput(p.costCentavos) : "",
    vatType: p?.vatType ?? "VAT",
    scPwdType: p?.scPwdType ?? "NONE",
    isWeighted: p?.isWeighted ?? false,
    trackStock: p?.trackStock ?? true,
    reorderLevel: p ? milliToInput(p.reorderLevelMilli) : "",
    isActive: p?.isActive ?? true,
  };
}

/** Create/edit a product. All parsing & validation of amounts happens in Rust. */
export function ProductFormDialog({ product, categories, meta, onClose, onSaved }: Props) {
  const { t } = useTranslation();
  const [form, setForm] = useState<ProductInput>(() => initialInput(product));
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const skuRef = useRef<HTMLInputElement>(null);

  const set = <K extends keyof ProductInput>(key: K, value: ProductInput[K]) =>
    setForm((f) => ({ ...f, [key]: value }));

  const submit = async (e: SyntheticEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const saved = await api.productsSave(product?.id ?? null, {
        ...form,
        sku: form.sku?.trim() ? form.sku : null,
        barcode: form.barcode?.trim() ? form.barcode : null,
      });
      toast.success(
        product
          ? t("products.saved", { name: saved.name })
          : t("products.created", { name: saved.name }),
      );
      onSaved(saved);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  // Scanners send Enter after the code: move on instead of submitting the form.
  const onBarcodeKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") {
      e.preventDefault();
      skuRef.current?.focus();
    }
  };

  const measure = meta.measureUnits.includes(form.unit);
  const vatOptions: { value: VatType; label: string }[] = [
    { value: "VAT", label: t("vat.VAT") },
    { value: "EXEMPT", label: t("vat.EXEMPT") },
    { value: "ZERO", label: t("vat.ZERO") },
  ];
  const scOptions: { value: ScPwdType; label: string }[] = [
    { value: "NONE", label: t("scpwd.NONE") },
    { value: "BASIC", label: t("scpwd.BASIC") },
    { value: "FULL", label: t("scpwd.FULL") },
  ];

  const formId = "product-form";
  return (
    <Dialog
      open
      onOpenChange={(o) => {
        if (!o) onClose();
      }}
      title={product ? t("products.editTitle") : t("products.addTitle")}
      className="w-[min(94vw,680px)]"
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button type="submit" form={formId} disabled={busy}>
            {product ? t("common.save") : t("products.add")}
          </Button>
        </>
      }
    >
      <form
        id={formId}
        className="grid grid-cols-2 gap-4"
        onSubmit={(e) => void submit(e)}
        noValidate
      >
        <Field label={t("products.name")} className="col-span-2">
          {(id) => (
            <Input
              id={id}
              value={form.name}
              onChange={(e) => set("name", e.target.value)}
              placeholder="Century Tuna Flakes in Oil 155g"
              autoFocus
            />
          )}
        </Field>

        <Field label={t("products.barcode")} hint={t("products.barcodeHint")}>
          {(id, d) => (
            <Input
              id={id}
              aria-describedby={d}
              value={form.barcode ?? ""}
              onChange={(e) => set("barcode", e.target.value)}
              onKeyDown={onBarcodeKey}
              inputMode="numeric"
              autoComplete="off"
              spellCheck={false}
              className="font-mono"
            />
          )}
        </Field>
        <Field label={t("products.sku")} hint={product ? undefined : t("products.skuHint")}>
          {(id, d) => (
            <Input
              id={id}
              ref={skuRef}
              aria-describedby={d}
              value={form.sku ?? ""}
              onChange={(e) => set("sku", e.target.value.toUpperCase())}
              placeholder={product ? undefined : t("products.skuAuto")}
              autoComplete="off"
              spellCheck={false}
              className="font-mono"
            />
          )}
        </Field>

        <Field label={t("products.category")}>
          {(id) => (
            <Select
              id={id}
              value={form.categoryId ?? ""}
              onChange={(e) => set("categoryId", e.target.value ? Number(e.target.value) : null)}
            >
              <option value="">{t("products.noCategory")}</option>
              {categories.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                  {c.isActive ? "" : ` (${t("products.inactive")})`}
                </option>
              ))}
            </Select>
          )}
        </Field>
        <Field label={t("products.unit")}>
          {(id) => (
            <Select
              id={id}
              value={form.unit}
              onChange={(e) => {
                const unit = e.target.value;
                setForm((f) => ({
                  ...f,
                  unit,
                  // Per-piece units can't be sold by weight.
                  isWeighted: meta.measureUnits.includes(unit) ? f.isWeighted : false,
                }));
              }}
            >
              {meta.units.map((u) => (
                <option key={u} value={u}>
                  {t(`units.${u}`, { defaultValue: u })}
                </option>
              ))}
            </Select>
          )}
        </Field>

        <Field
          label={
            form.isWeighted ? t("products.pricePer", { unit: form.unit }) : t("products.price")
          }
          hint={t("products.priceHint")}
        >
          {(id, d) => (
            <MoneyInput
              id={id}
              describedBy={d}
              value={form.price}
              onChange={(v) => set("price", v)}
            />
          )}
        </Field>
        <Field label={t("products.cost")} hint={t("products.costHint")}>
          {(id, d) => (
            <MoneyInput
              id={id}
              describedBy={d}
              value={form.cost}
              onChange={(v) => set("cost", v)}
            />
          )}
        </Field>

        <Field label={t("products.vatType")} hint={t(`vat.${form.vatType}Hint`)}>
          {(id, d) => (
            <div id={id} aria-describedby={d}>
              <Segmented
                label={t("products.vatType")}
                value={form.vatType}
                options={vatOptions}
                onChange={(v) => set("vatType", v)}
              />
            </div>
          )}
        </Field>
        <Field label={t("products.reorderLevel")} hint={t("products.reorderHint")}>
          {(id, d) => (
            <Input
              id={id}
              aria-describedby={d}
              value={form.reorderLevel}
              onChange={(e) => set("reorderLevel", e.target.value)}
              inputMode="decimal"
              placeholder="0"
            />
          )}
        </Field>

        <Field
          label={t("products.scPwd")}
          hint={t(`scpwd.${form.scPwdType}Hint`)}
          className="col-span-2"
        >
          {(id, d) => (
            <div id={id} aria-describedby={d}>
              <Segmented
                label={t("products.scPwd")}
                value={form.scPwdType}
                options={scOptions}
                onChange={(v) => set("scPwdType", v)}
              />
            </div>
          )}
        </Field>

        <CheckboxField
          label={t("products.soldByWeight")}
          hint={measure ? t("products.soldByWeightHint") : t("products.soldByWeightDisabled")}
          checked={form.isWeighted}
          disabled={!measure}
          onChange={(v) => set("isWeighted", v)}
        />
        <CheckboxField
          label={t("products.trackStock")}
          hint={t("products.trackStockHint")}
          checked={form.trackStock}
          onChange={(v) => set("trackStock", v)}
        />

        {error && (
          <p className="col-span-2 text-sm text-danger-soft-foreground" role="alert">
            {error}
          </p>
        )}
      </form>
    </Dialog>
  );
}

function MoneyInput({
  id,
  describedBy,
  value,
  onChange,
}: {
  id: string;
  describedBy?: string;
  value: string;
  onChange: (v: string) => void;
}) {
  return (
    <div className="relative">
      <span className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-sm text-muted-foreground">
        ₱
      </span>
      <Input
        id={id}
        aria-describedby={describedBy}
        value={value}
        onChange={(e) => onChange(e.target.value.replace(/[^\d.,]/g, ""))}
        inputMode="decimal"
        placeholder="0.00"
        className="pl-7 text-right money"
      />
    </div>
  );
}
