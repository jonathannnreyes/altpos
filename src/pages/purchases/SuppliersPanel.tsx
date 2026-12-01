import { Building2, Pencil, Plus } from "lucide-react";
import { useState } from "react";
import type { ReactNode, SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { DataTable } from "@/components/data-table";
import type { Column } from "@/components/data-table";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { CheckboxField, Field, Input } from "@/components/ui/field";
import { api, errorMessage } from "@/lib/api";
import type { Supplier, SupplierInput } from "@/lib/api";

interface Props {
  suppliers: Supplier[] | null;
  error: string | null;
  reload: () => void;
  /** Extra toolbar buttons (import / export). */
  toolbar?: ReactNode;
}

export function SuppliersPanel({ suppliers, error, reload, toolbar }: Props) {
  const { t } = useTranslation();
  const [editing, setEditing] = useState<Supplier | "new" | null>(null);

  const columns: Column<Supplier>[] = [
    {
      id: "name",
      header: t("purchasing.supplierName"),
      sortValue: (s) => s.name,
      cell: (s) => <span className="font-medium">{s.name}</span>,
    },
    {
      id: "contact",
      header: t("purchasing.contact"),
      cell: (s) => (
        <span className="text-muted-foreground">
          {[s.contactPerson, s.phone].filter(Boolean).join(" · ") || "—"}
        </span>
      ),
    },
    {
      id: "terms",
      header: t("purchasing.terms"),
      className: "max-md:hidden",
      cell: (s) => <span className="text-muted-foreground">{s.terms ?? "—"}</span>,
    },
    {
      id: "open",
      header: t("purchasing.openOrders"),
      align: "right",
      sortValue: (s) => s.openOrders,
      cell: (s) => <span className="tabular-nums">{s.openOrders}</span>,
    },
    {
      id: "status",
      header: t("purchasing.status"),
      sortValue: (s) => (s.isActive ? 0 : 1),
      cell: (s) =>
        s.isActive ? (
          <Badge tone="success">{t("users.statusActive")}</Badge>
        ) : (
          <Badge tone="neutral">{t("products.inactive")}</Badge>
        ),
    },
    {
      id: "edit",
      header: "",
      align: "right",
      cell: (s) => (
        <Button variant="ghost" size="sm" onClick={() => setEditing(s)}>
          <Pencil /> {t("users.edit")}
        </Button>
      ),
    },
  ];

  return (
    <>
      <DataTable
        rows={suppliers}
        columns={columns}
        rowKey={(s) => s.id}
        searchText={(s) => `${s.name} ${s.contactPerson ?? ""} ${s.phone ?? ""} ${s.tin ?? ""}`}
        searchPlaceholder={t("purchasing.searchSuppliers")}
        error={error}
        onRetry={reload}
        initialSort={{ id: "name", dir: "asc" }}
        rowClassName={(s) => (s.isActive ? undefined : "opacity-60")}
        pageSize={15}
        empty={{
          icon: Building2,
          title: t("purchasing.noSuppliersTitle"),
          description: t("purchasing.noSuppliersBody"),
        }}
        toolbar={
          <>
            {toolbar}
            <Button onClick={() => setEditing("new")}>
              <Plus /> {t("purchasing.addSupplier")}
            </Button>
          </>
        }
      />
      {editing && (
        <SupplierDialog
          supplier={editing === "new" ? null : editing}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            reload();
          }}
        />
      )}
    </>
  );
}

const FIELDS: { key: keyof SupplierInput; label: string; max: number }[] = [
  { key: "contactPerson", label: "purchasing.contactPerson", max: 80 },
  { key: "phone", label: "purchasing.phone", max: 40 },
  { key: "email", label: "purchasing.email", max: 120 },
  { key: "tin", label: "purchasing.tin", max: 20 },
  { key: "terms", label: "purchasing.terms", max: 60 },
  { key: "address", label: "purchasing.address", max: 200 },
  { key: "notes", label: "purchasing.notes", max: 500 },
];

function SupplierDialog({
  supplier,
  onClose,
  onSaved,
}: {
  supplier: Supplier | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { t } = useTranslation();
  const [form, setForm] = useState<SupplierInput>({
    name: supplier?.name ?? "",
    contactPerson: supplier?.contactPerson ?? null,
    phone: supplier?.phone ?? null,
    email: supplier?.email ?? null,
    address: supplier?.address ?? null,
    tin: supplier?.tin ?? null,
    terms: supplier?.terms ?? null,
    notes: supplier?.notes ?? null,
    isActive: supplier?.isActive ?? true,
  });
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const formId = "supplier-form";

  const submit = async (e: SyntheticEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const saved = await api.supplierSave(supplier?.id ?? null, form);
      toast.success(t("purchasing.supplierSaved", { name: saved.name }));
      onSaved();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open
      onOpenChange={(o) => {
        if (!o) onClose();
      }}
      title={supplier ? t("purchasing.editSupplier") : t("purchasing.addSupplier")}
      className="w-[min(94vw,620px)]"
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button type="submit" form={formId} disabled={busy}>
            {t("common.save")}
          </Button>
        </>
      }
    >
      <form id={formId} className="grid gap-4 sm:grid-cols-2" onSubmit={(e) => void submit(e)}>
        <Field label={t("purchasing.supplierName")} className="sm:col-span-2">
          {(id) => (
            <Input
              id={id}
              value={form.name}
              maxLength={80}
              required
              autoFocus
              onChange={(e) => setForm({ ...form, name: e.target.value })}
            />
          )}
        </Field>
        {FIELDS.map((f) => (
          <Field
            key={f.key}
            label={t(f.label)}
            className={f.key === "address" || f.key === "notes" ? "sm:col-span-2" : undefined}
          >
            {(id) => (
              <Input
                id={id}
                value={(form[f.key] as string | null) ?? ""}
                maxLength={f.max}
                type={f.key === "email" ? "email" : "text"}
                onChange={(e) => setForm({ ...form, [f.key]: e.target.value || null })}
              />
            )}
          </Field>
        ))}
        <div className="sm:col-span-2">
          <CheckboxField
            label={t("purchasing.supplierActive")}
            checked={form.isActive}
            onChange={(v) => setForm({ ...form, isActive: v })}
          />
        </div>
        {error && (
          <p role="alert" className="text-sm text-danger-soft-foreground sm:col-span-2">
            {error}
          </p>
        )}
      </form>
    </Dialog>
  );
}
