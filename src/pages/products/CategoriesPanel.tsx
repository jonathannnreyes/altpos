import { Check, Ellipsis, FolderPlus, Pencil, Shapes, Trash } from "lucide-react";
import { useState } from "react";
import type { SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { CategoryDot } from "@/components/catalog-bits";
import { DataTable } from "@/components/data-table";
import type { Column } from "@/components/data-table";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { Dialog } from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { CheckboxField, Field, Input } from "@/components/ui/field";
import { api, errorMessage } from "@/lib/api";
import type { CatalogMeta, Category, CategoryInput } from "@/lib/api";
import { cn } from "@/lib/utils";

interface Props {
  categories: Category[] | null;
  error: string | null;
  meta: CatalogMeta | null;
  reload: () => void;
}

export function CategoriesPanel({ categories, error, meta, reload }: Props) {
  const { t } = useTranslation();
  const [editing, setEditing] = useState<Category | "new" | null>(null);
  const [deleting, setDeleting] = useState<Category | null>(null);

  const remove = async (c: Category) => {
    try {
      await api.categoriesDelete(c.id);
      toast.success(t("categories.deleted", { name: c.name }));
      reload();
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  const columns: Column<Category>[] = [
    {
      id: "name",
      header: t("categories.name"),
      sortValue: (c) => c.name,
      cell: (c) => (
        <span className="flex items-center gap-2.5 font-medium">
          <CategoryDot color={c.color} className="size-3" />
          {c.name}
        </span>
      ),
    },
    {
      id: "count",
      header: t("categories.products"),
      align: "right",
      sortValue: (c) => c.productCount,
      cell: (c) => <span className="tabular-nums">{c.productCount}</span>,
    },
    {
      id: "order",
      header: t("categories.sortOrder"),
      align: "right",
      sortValue: (c) => c.sortOrder,
      className: "max-md:hidden",
      cell: (c) => <span className="text-muted-foreground tabular-nums">{c.sortOrder}</span>,
    },
    {
      id: "status",
      header: t("users.status"),
      sortValue: (c) => (c.isActive ? 0 : 1),
      cell: (c) =>
        c.isActive ? (
          <Badge tone="success">{t("users.statusActive")}</Badge>
        ) : (
          <Badge tone="neutral">{t("products.inactive")}</Badge>
        ),
    },
    {
      id: "actions",
      header: "",
      align: "right",
      cell: (c) => (
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button
              variant="ghost"
              size="icon"
              aria-label={t("users.actionsFor", { name: c.name })}
            >
              <Ellipsis />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent>
            <DropdownMenuItem onSelect={() => setEditing(c)}>
              <Pencil /> {t("users.edit")}
            </DropdownMenuItem>
            <DropdownMenuItem onSelect={() => setDeleting(c)} destructive>
              <Trash /> {t("categories.delete")}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      ),
    },
  ];

  return (
    <>
      <DataTable
        rows={categories}
        columns={columns}
        rowKey={(c) => c.id}
        searchText={(c) => c.name}
        searchPlaceholder={t("categories.search")}
        error={error}
        onRetry={reload}
        initialSort={{ id: "order", dir: "asc" }}
        rowClassName={(c) => (c.isActive ? undefined : "opacity-60")}
        pageSize={12}
        empty={{
          icon: Shapes,
          title: t("categories.emptyTitle"),
          description: t("categories.emptyBody"),
        }}
        toolbar={
          <Button onClick={() => setEditing("new")}>
            <FolderPlus /> {t("categories.add")}
          </Button>
        }
      />
      {editing && meta && (
        <CategoryFormDialog
          category={editing === "new" ? null : editing}
          colors={meta.categoryColors}
          nextSortOrder={(categories?.reduce((m, c) => Math.max(m, c.sortOrder), 0) ?? 0) + 10}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            reload();
          }}
        />
      )}
      <ConfirmDialog
        open={deleting !== null}
        onOpenChange={(o) => {
          if (!o) setDeleting(null);
        }}
        title={t("categories.deleteTitle", { name: deleting?.name ?? "" })}
        description={t("categories.deleteBody")}
        confirmLabel={t("categories.delete")}
        destructive
        onConfirm={() => {
          if (deleting) void remove(deleting);
        }}
      />
    </>
  );
}

function CategoryFormDialog({
  category,
  colors,
  nextSortOrder,
  onClose,
  onSaved,
}: {
  category: Category | null;
  colors: string[];
  nextSortOrder: number;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { t } = useTranslation();
  const [form, setForm] = useState<CategoryInput>({
    name: category?.name ?? "",
    color: category?.color ?? colors[0] ?? null,
    sortOrder: category?.sortOrder ?? nextSortOrder,
    isActive: category?.isActive ?? true,
  });
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const submit = async (e: SyntheticEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const saved = await api.categoriesSave(category?.id ?? null, form);
      toast.success(t("categories.saved", { name: saved.name }));
      onSaved();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const formId = "category-form";
  return (
    <Dialog
      open
      onOpenChange={(o) => {
        if (!o) onClose();
      }}
      title={category ? t("categories.editTitle") : t("categories.addTitle")}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button type="submit" form={formId} disabled={busy}>
            {category ? t("common.save") : t("categories.add")}
          </Button>
        </>
      }
    >
      <form id={formId} className="flex flex-col gap-4" onSubmit={(e) => void submit(e)}>
        <Field label={t("categories.name")}>
          {(id) => (
            <Input
              id={id}
              value={form.name}
              onChange={(e) => setForm({ ...form, name: e.target.value })}
              autoFocus
            />
          )}
        </Field>
        <fieldset className="flex flex-col gap-2">
          <legend className="mb-1.5 text-sm font-medium">{t("categories.color")}</legend>
          <div className="grid grid-cols-6 gap-2" role="radiogroup">
            {colors.map((c) => (
              <button
                key={c}
                type="button"
                role="radio"
                aria-checked={form.color === c}
                aria-label={c}
                onClick={() => setForm({ ...form, color: c })}
                className={cn(
                  "flex h-touch items-center justify-center rounded-lg text-white ring-offset-2 ring-offset-surface-raised transition-shadow",
                  form.color === c && "ring-2 ring-foreground",
                )}
                style={{ backgroundColor: c }}
              >
                {form.color === c && <Check className="size-5 drop-shadow" aria-hidden="true" />}
              </button>
            ))}
          </div>
        </fieldset>
        <Field label={t("categories.sortOrder")} hint={t("categories.sortOrderHint")}>
          {(id, d) => (
            <Input
              id={id}
              aria-describedby={d}
              type="number"
              value={form.sortOrder}
              onChange={(e) => setForm({ ...form, sortOrder: Number(e.target.value) || 0 })}
            />
          )}
        </Field>
        <CheckboxField
          label={t("categories.active")}
          hint={t("categories.activeHint")}
          checked={form.isActive}
          onChange={(v) => setForm({ ...form, isActive: v })}
        />
        {error && (
          <p className="text-sm text-danger-soft-foreground" role="alert">
            {error}
          </p>
        )}
      </form>
    </Dialog>
  );
}
