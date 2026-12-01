import {
  Check,
  Monitor,
  Moon,
  Palette,
  Printer,
  RefreshCw,
  ShieldCheck,
  Sun,
  Timer,
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import type { SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { useAuth } from "@/app/AuthProvider";
import { useSettings } from "@/app/SettingsProvider";
import { LicenseCard } from "@/components/license-card";
import { RecoveryCard } from "@/components/recovery-card";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Field, Input, Select } from "@/components/ui/field";
import { Skeleton } from "@/components/ui/skeleton";
import { api, errorMessage, hasRole, inTauri } from "@/lib/api";
import type { HealthReport } from "@/lib/api";
import { cn } from "@/lib/utils";
import { BRAND_IDS, BRANDS, DEFAULT_BRAND, isBrandId } from "@/theme/brands";
import type { BrandId } from "@/theme/brands";
import { useTheme } from "@/theme/ThemeProvider";
import type { ThemeMode } from "@/theme/ThemeProvider";

export function SettingsPage() {
  const { user } = useAuth();
  return (
    <div className="mx-auto flex max-w-4xl flex-col gap-5 p-6">
      <LicenseCard />
      <AppearanceCard />
      <PrinterCard />
      <BackupCard />
      {hasRole(user, "owner") && (
        <>
          <BusinessTaxCard />
          <SecurityCard />
          <RecoveryCard />
        </>
      )}
      <AboutCard />
    </div>
  );
}

const BUSINESS_TAX_FIELDS = [
  ["business.name", "businessName"],
  ["business.owner_name", "ownerName"],
  ["business.address", "businessAddress"],
  ["business.tin", "businessTin"],
  ["bir.min", "birMin"],
  ["bir.serial_no", "birSerial"],
  ["bir.ptu_no", "birPtu"],
  ["bir.ptu_date_issued", "birPtuDate"],
  ["bir.accreditation_no", "birAccreditation"],
  ["bir.accreditation_date", "birAccreditationDate"],
  ["bir.supplier_name", "birSupplier"],
  ["bir.supplier_address", "birSupplierAddress"],
  ["bir.supplier_tin", "birSupplierTin"],
  ["tax.vat_rate_bp", "vatRateBp"],
  ["tax.sc_pwd_discount_bp", "scPwdRateBp"],
  ["tax.bn_discount_bp", "basicRateBp"],
  ["tax.bn_cap_centavos", "basicCapCentavos"],
] as const;

function settingTextLimit(key: string): number {
  if (key.endsWith(".address")) return 200;
  if (key.endsWith(".tin")) return 20;
  if (key === "bir.min" || key === "bir.serial_no") return 40;
  if (key === "bir.ptu_no" || key === "bir.accreditation_no") return 60;
  if (key.includes("date")) return 10;
  return 80;
}

function BusinessTaxCard() {
  const { t } = useTranslation();
  const { settings, update } = useSettings();
  const [draft, setDraft] = useState<Record<string, string> | null>(null);
  const [busy, setBusy] = useState(false);
  const values = draft ?? settings;
  const value = (key: string) => values[key] ?? "";
  const changed =
    BUSINESS_TAX_FIELDS.some(([key]) => value(key) !== (settings[key] ?? "")) ||
    value("business.vat_registered") !== (settings["business.vat_registered"] ?? "true") ||
    value("tax.bn_vat_exempt") !== (settings["tax.bn_vat_exempt"] ?? "false");
  const set = (key: string, next: string) =>
    setDraft((old) => ({ ...(old ?? settings), [key]: next }));
  const save = async (e: SyntheticEvent) => {
    e.preventDefault();
    setBusy(true);
    try {
      for (const [key] of BUSINESS_TAX_FIELDS)
        if (value(key) !== (settings[key] ?? "")) await update(key, value(key));
      for (const key of ["business.vat_registered", "tax.bn_vat_exempt"])
        if (
          value(key) !== (settings[key] ?? (key === "business.vat_registered" ? "true" : "false"))
        )
          await update(key, value(key));
      setDraft(null);
      toast.success(t("settings.saved"));
    } catch (error) {
      toast.error(t("settings.saveFailed"), { description: errorMessage(error) });
    } finally {
      setBusy(false);
    }
  };
  return (
    <Card>
      <CardHeader>
        <CardTitle>{t("businessSettings.title")}</CardTitle>
        <CardDescription>{t("businessSettings.hint")}</CardDescription>
      </CardHeader>
      <CardContent className="space-y-4">
        <p
          role="note"
          className="rounded-lg border border-warning/30 bg-warning-soft p-3 text-sm text-warning-soft-foreground"
        >
          {t("businessSettings.unconfirmed")}
        </p>
        <form className="space-y-4" onSubmit={(event) => void save(event)}>
          <fieldset className="grid gap-3 sm:grid-cols-2">
            <legend className="mb-2 font-medium">{t("businessSettings.identity")}</legend>
            {BUSINESS_TAX_FIELDS.slice(0, 4).map(([key, label]) => (
              <Field key={key} label={t(`businessSettings.${label}`)}>
                {(id, describedBy) => (
                  <Input
                    id={id}
                    aria-describedby={describedBy}
                    value={value(key)}
                    onChange={(e) => set(key, e.target.value)}
                    maxLength={settingTextLimit(key)}
                  />
                )}
              </Field>
            ))}
            <Field label={t("businessSettings.vatRegistered")}>
              {(id) => (
                <Select
                  id={id}
                  value={value("business.vat_registered") || "true"}
                  onChange={(e) => set("business.vat_registered", e.target.value)}
                >
                  <option value="true">{t("common.yes")}</option>
                  <option value="false">{t("common.no")}</option>
                </Select>
              )}
            </Field>
          </fieldset>
          <fieldset className="grid gap-3 sm:grid-cols-2">
            <legend className="mb-2 font-medium">{t("businessSettings.bir")}</legend>
            {BUSINESS_TAX_FIELDS.slice(4, 13).map(([key, label]) => (
              <Field key={key} label={t(`businessSettings.${label}`)}>
                {(id, describedBy) => (
                  <Input
                    id={id}
                    aria-describedby={describedBy}
                    type={key.includes("date") ? "date" : "text"}
                    value={value(key)}
                    onChange={(e) => set(key, e.target.value)}
                    maxLength={settingTextLimit(key)}
                  />
                )}
              </Field>
            ))}
          </fieldset>
          <fieldset className="grid gap-3 sm:grid-cols-2">
            <legend className="mb-2 font-medium">{t("businessSettings.tax")}</legend>
            {BUSINESS_TAX_FIELDS.slice(13).map(([key, label]) => (
              <Field
                key={key}
                label={t(`businessSettings.${label}`)}
                hint={t(`businessSettings.${label}Hint`)}
              >
                {(id, describedBy) => (
                  <Input
                    id={id}
                    aria-describedby={describedBy}
                    inputMode="numeric"
                    value={value(key)}
                    onChange={(e) => set(key, e.target.value)}
                  />
                )}
              </Field>
            ))}
            <Field label={t("businessSettings.basicVatExempt")}>
              {(id) => (
                <Select
                  id={id}
                  value={value("tax.bn_vat_exempt") || "false"}
                  onChange={(e) => set("tax.bn_vat_exempt", e.target.value)}
                >
                  <option value="true">{t("common.yes")}</option>
                  <option value="false">{t("common.no")}</option>
                </Select>
              )}
            </Field>
          </fieldset>
          <div className="flex justify-end gap-2">
            {changed && (
              <Button type="button" variant="secondary" onClick={() => setDraft(null)}>
                {t("common.cancel")}
              </Button>
            )}
            <Button type="submit" disabled={!changed || busy}>
              {busy ? t("common.saving") : t("common.save")}
            </Button>
          </div>
        </form>
      </CardContent>
    </Card>
  );
}

function BackupCard() {
  const { user } = useAuth();
  const { t } = useTranslation();
  const [backups, setBackups] = useState<{ name: string; bytes: number; modified: string }[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(async () => {
    try {
      setBackups(await api.backupList());
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    let cancelled = false;
    api.backupList().then(
      (v) => {
        if (!cancelled) setBackups(v);
      },
      (e: unknown) => {
        if (!cancelled) setError(errorMessage(e));
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);
  const create = async () => {
    setBusy(true);
    try {
      const b = await api.backupCreate();
      toast.success(t("backups.created", { name: b.name }));
      await load();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const restore = async (name: string) => {
    if (!window.confirm(t("backups.restoreConfirm", { name }))) return;
    setBusy(true);
    try {
      await api.backupRestore(name);
      toast.success(t("backups.restored"));
      window.location.reload();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Card>
      <CardHeader>
        <CardTitle>{t("backups.title")}</CardTitle>
        <CardDescription>{t("backups.description")}</CardDescription>
      </CardHeader>
      <CardContent className="space-y-3">
        <Button disabled={busy || !inTauri()} onClick={() => void create()}>
          {t("backups.create")}
        </Button>
        {error && (
          <p role="alert" className="text-sm text-danger-soft-foreground">
            {error}
          </p>
        )}
        <ul className="space-y-2">
          {backups.map((b) => (
            <li
              key={b.name}
              className="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border p-3"
            >
              <span>
                {b.name} · {(b.bytes / 1024).toFixed(1)} KB · {b.modified}
              </span>
              {hasRole(user, "owner") && (
                <Button
                  variant="danger"
                  size="sm"
                  disabled={busy}
                  onClick={() => void restore(b.name)}
                >
                  {t("backups.restore")}
                </Button>
              )}
            </li>
          ))}
        </ul>
        {backups.length === 0 && (
          <p className="text-sm text-muted-foreground">{t("backups.empty")}</p>
        )}
      </CardContent>
    </Card>
  );
}

function PrinterCard() {
  const { t } = useTranslation();
  const { settings, update } = useSettings();
  const [printers, setPrinters] = useState<{ name: string; isDefault: boolean }[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [footer, setFooter] = useState(settings["receipt.footer"] ?? "");

  const load = useCallback(async () => {
    setError(null);
    try {
      setPrinters(await api.printersList());
    } catch (e) {
      setPrinters([]);
      setError(errorMessage(e));
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    api.printersList().then(
      (list) => {
        if (!cancelled) setPrinters(list);
      },
      (e: unknown) => {
        if (!cancelled) {
          setPrinters([]);
          setError(errorMessage(e));
        }
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  const save = async (key: string, value: string) => {
    setBusy(true);
    try {
      await update(key, value);
    } catch (e) {
      toast.error(t("settings.saveFailed"), { description: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  };

  const testPrint = async () => {
    setBusy(true);
    try {
      await api.printTest();
      toast.success(t("printer.testSent"));
    } catch (e) {
      toast.error(t("printer.testFailed"), { description: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  };

  const testDrawer = async () => {
    setBusy(true);
    try {
      await api.drawerKick();
      toast.success(t("printer.drawerSent"));
    } catch (e) {
      toast.error(t("printer.drawerFailed"), { description: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <Printer className="size-5 text-brand-text" aria-hidden="true" />
          {t("printer.title")}
        </CardTitle>
        <CardDescription>{t("printer.hint")}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        <div className="grid gap-4 sm:grid-cols-2">
          <Field label={t("printer.device")} hint={error ?? t("printer.deviceHint")}>
            {(id, describedBy) => (
              <Select
                id={id}
                aria-describedby={describedBy}
                value={settings["printer.name"] ?? ""}
                onChange={(e) => void save("printer.name", e.target.value)}
                disabled={busy || printers === null}
              >
                <option value="">{t("printer.systemDefault")}</option>
                {(printers ?? []).map((printer) => (
                  <option key={printer.name} value={printer.name}>
                    {printer.name}
                    {printer.isDefault ? ` (${t("printer.default")})` : ""}
                  </option>
                ))}
              </Select>
            )}
          </Field>
          <Field label={t("printer.width")} hint={t("printer.widthHint")}>
            {(id, describedBy) => (
              <Select
                id={id}
                aria-describedby={describedBy}
                value={settings["receipt.paper_width_mm"] ?? "80"}
                onChange={(e) => void save("receipt.paper_width_mm", e.target.value)}
                disabled={busy}
              >
                <option value="58">58 mm</option>
                <option value="80">80 mm</option>
              </Select>
            )}
          </Field>
        </div>
        <Field label={t("printer.footer")} hint={t("printer.footerHint")}>
          {(id, describedBy) => (
            <Input
              id={id}
              aria-describedby={describedBy}
              maxLength={200}
              value={footer}
              onChange={(e) => setFooter(e.target.value)}
              onBlur={() => {
                if (footer !== (settings["receipt.footer"] ?? ""))
                  void save("receipt.footer", footer);
              }}
              disabled={busy}
            />
          )}
        </Field>
        <label className="flex items-start gap-3 rounded-lg border border-border p-3 text-sm">
          <input
            type="checkbox"
            className="mt-1 size-4 accent-[var(--primary)]"
            checked={settings["printer.kick_drawer"] === "true"}
            onChange={(e) => void save("printer.kick_drawer", String(e.target.checked))}
            disabled={busy}
          />
          <span className="flex flex-col gap-1">
            <span className="font-medium">{t("printer.drawer")}</span>
            <span className="text-xs text-muted-foreground">{t("printer.drawerHint")}</span>
          </span>
        </label>
        <div className="flex flex-wrap justify-end gap-2">
          <Button variant="secondary" onClick={() => void load()} disabled={busy}>
            <RefreshCw /> {t("printer.refresh")}
          </Button>
          <Button
            variant="secondary"
            onClick={() => void testDrawer()}
            disabled={busy || settings["printer.kick_drawer"] !== "true"}
          >
            {t("printer.testDrawer")}
          </Button>
          <Button onClick={() => void testPrint()} disabled={busy}>
            <Printer /> {t("printer.testPrint")}
          </Button>
        </div>
      </CardContent>
    </Card>
  );
}

const SECURITY_FIELDS = [
  { key: "security.auto_lock_minutes", min: 0, max: 120 },
  { key: "security.max_pin_attempts", min: 3, max: 10 },
  { key: "security.lockout_minutes", min: 1, max: 60 },
] as const;

/** Owner-only: session and PIN lockout policy. */
function SecurityCard() {
  const { t } = useTranslation();
  const { settings, update } = useSettings();
  const [draft, setDraft] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);

  const value = (key: string) => draft[key] ?? settings[key] ?? "";
  const dirty = SECURITY_FIELDS.some(
    (f) => draft[f.key] !== undefined && draft[f.key] !== settings[f.key],
  );

  const save = async (e: SyntheticEvent) => {
    e.preventDefault();
    setBusy(true);
    try {
      for (const f of SECURITY_FIELDS) {
        const v = draft[f.key];
        if (v !== undefined && v !== settings[f.key]) await update(f.key, v);
      }
      setDraft({});
      toast.success(t("security.saved"));
    } catch (err) {
      toast.error(t("settings.saveFailed"), { description: errorMessage(err) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <Timer className="size-5 text-brand-text" aria-hidden="true" />
          {t("security.title")}
        </CardTitle>
        <CardDescription>{t("security.hint")}</CardDescription>
      </CardHeader>
      <CardContent>
        <form className="flex flex-col gap-4" onSubmit={(e) => void save(e)}>
          <div className="grid gap-4 sm:grid-cols-3">
            {SECURITY_FIELDS.map((f) => (
              <Field
                key={f.key}
                label={t(`security.${f.key.split(".")[1] ?? ""}`)}
                hint={t(`security.${f.key.split(".")[1] ?? ""}Hint`)}
              >
                {(id, d) => (
                  <Input
                    id={id}
                    aria-describedby={d}
                    type="number"
                    inputMode="numeric"
                    min={f.min}
                    max={f.max}
                    value={value(f.key)}
                    onChange={(e) => setDraft((prev) => ({ ...prev, [f.key]: e.target.value }))}
                  />
                )}
              </Field>
            ))}
          </div>
          <div className="flex justify-end gap-2">
            {dirty && (
              <Button variant="secondary" onClick={() => setDraft({})}>
                {t("common.cancel")}
              </Button>
            )}
            <Button type="submit" disabled={!dirty || busy}>
              {t("common.save")}
            </Button>
          </div>
        </form>
      </CardContent>
    </Card>
  );
}

function AppearanceCard() {
  const { t } = useTranslation();
  const { mode, setMode } = useTheme();
  const { settings, update } = useSettings();
  const raw = settings["theme.brand"];
  const current: BrandId = isBrandId(raw) ? raw : DEFAULT_BRAND;
  const [saving, setSaving] = useState<BrandId | null>(null);

  const modes: { id: ThemeMode; label: string; icon: typeof Sun }[] = [
    { id: "light", label: t("settings.light"), icon: Sun },
    { id: "dark", label: t("settings.dark"), icon: Moon },
    { id: "system", label: t("settings.system"), icon: Monitor },
  ];

  const pickBrand = async (id: BrandId) => {
    if (id === current) return;
    setSaving(id);
    try {
      await update("theme.brand", id);
      toast.success(t("settings.saved"), { description: BRANDS[id].label });
    } catch (e) {
      toast.error(t("settings.saveFailed"), { description: e instanceof Error ? e.message : "" });
    } finally {
      setSaving(null);
    }
  };

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <Palette className="size-5 text-brand-text" aria-hidden="true" />
          {t("settings.appearance")}
        </CardTitle>
        <CardDescription>{t("settings.appearanceHint")}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-6">
        <fieldset className="flex flex-col gap-2">
          <legend className="mb-2 text-sm font-medium">{t("settings.themeMode")}</legend>
          <div
            className="inline-flex w-fit rounded-xl border border-border bg-muted p-1"
            role="radiogroup"
          >
            {modes.map(({ id, label, icon: Icon }) => (
              <button
                key={id}
                type="button"
                role="radio"
                aria-checked={mode === id}
                onClick={() => setMode(id)}
                className={cn(
                  "flex h-touch items-center gap-2 rounded-lg px-4 text-sm font-medium transition-colors duration-150",
                  mode === id
                    ? "bg-surface text-foreground shadow-sm"
                    : "text-muted-foreground hover:text-foreground",
                )}
              >
                <Icon className="size-4" aria-hidden="true" />
                {label}
              </button>
            ))}
          </div>
        </fieldset>

        <fieldset className="flex flex-col gap-2">
          <legend className="text-sm font-medium">{t("settings.brandColor")}</legend>
          <p className="mb-2 text-sm text-muted-foreground">{t("settings.brandHint")}</p>
          <div className="grid grid-cols-4 gap-2 lg:grid-cols-8" role="radiogroup">
            {BRAND_IDS.map((id) => {
              const brand = BRANDS[id];
              const selected = id === current;
              return (
                <button
                  key={id}
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  aria-label={brand.label}
                  disabled={saving !== null}
                  onClick={() => void pickBrand(id)}
                  className={cn(
                    "flex min-h-touch-lg flex-col items-center justify-center gap-1.5 rounded-xl border p-2 text-xs font-medium transition-colors duration-150",
                    selected
                      ? "border-ring bg-brand-soft text-brand-soft-foreground"
                      : "border-border hover:bg-muted",
                  )}
                >
                  <span
                    className="flex size-8 items-center justify-center rounded-full text-white shadow-sm ring-1 ring-black/10 ring-inset dark:ring-white/25"
                    style={{ backgroundColor: brand.scale["700"] }}
                  >
                    {selected && <Check className="size-4" aria-hidden="true" />}
                    {saving === id && (
                      <RefreshCw className="size-4 animate-spin" aria-hidden="true" />
                    )}
                  </span>
                  {brand.label}
                </button>
              );
            })}
          </div>
        </fieldset>

        <div className="flex flex-col gap-2">
          <span className="text-sm font-medium">{t("settings.preview")}</span>
          <div className="flex flex-wrap items-center gap-3 rounded-xl border border-dashed border-border bg-background p-4">
            <Button size="lg">{t("settings.previewButton")}</Button>
            <Button variant="soft">{t("settings.previewChip")}</Button>
            <Badge tone="brand">{t("settings.previewChip")}</Badge>
            <Button variant="link">{t("settings.previewLink")}</Button>
            <Badge tone="success">success</Badge>
            <Badge tone="warning">warning</Badge>
            <Badge tone="danger">danger</Badge>
            <Badge tone="info">info</Badge>
          </div>
        </div>
      </CardContent>
    </Card>
  );
}

function AboutCard() {
  const { t } = useTranslation();
  const { info, status } = useSettings();
  const [health, setHealth] = useState<HealthReport | null>(null);
  const [checking, setChecking] = useState(false);

  const runCheck = async () => {
    setChecking(true);
    try {
      setHealth(await api.healthCheck());
    } catch (e) {
      toast.error(t("common.error"), { description: e instanceof Error ? e.message : "" });
    } finally {
      setChecking(false);
    }
  };

  const rows: [string, string | undefined][] = [
    [t("settings.version"), info?.version],
    [t("settings.schema"), info ? `v${info.schemaVersion}` : undefined],
    [t("settings.sqlite"), info?.sqliteVersion],
    [t("settings.journal"), info?.journalMode.toUpperCase()],
    [t("settings.database"), info?.dbPath],
  ];

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <ShieldCheck className="size-5 text-brand-text" aria-hidden="true" />
          {t("settings.about")}
        </CardTitle>
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        {status === "preview" ? (
          <p className="text-sm text-muted-foreground">{t("status.browserPreview")}</p>
        ) : (
          <dl className="grid grid-cols-[max-content_1fr] gap-x-6 gap-y-2 text-sm">
            {rows.map(([label, value]) => (
              <div key={label} className="contents">
                <dt className="text-muted-foreground">{label}</dt>
                <dd className="selectable font-medium break-all">
                  {value ?? <Skeleton className="h-4 w-40" />}
                </dd>
              </div>
            ))}
            {health && (
              <>
                <dt className="text-muted-foreground">{t("settings.integrity")}</dt>
                <dd>
                  <Badge tone={health.dbOk ? "success" : "danger"}>
                    {health.dbOk ? t("settings.ok") : health.integrity}
                  </Badge>
                </dd>
                <dt className="text-muted-foreground">{t("settings.auditChain")}</dt>
                <dd className="flex items-center gap-2">
                  <Badge tone={health.auditChain.ok ? "success" : "danger"}>
                    {health.auditChain.ok ? t("settings.ok") : t("settings.problem")}
                  </Badge>
                  <span className="text-muted-foreground">
                    {t("settings.auditEntries", { count: health.auditChain.entries })}
                  </span>
                </dd>
                <dt className="text-muted-foreground">{t("settings.inventoryLedger")}</dt>
                <dd>
                  <Badge tone={health.inventory.ok ? "success" : "danger"}>
                    {health.inventory.ok
                      ? t("settings.balancesMatch")
                      : t("settings.inventoryMismatches", {
                          products: health.inventory.productMismatches.length,
                          batches: health.inventory.batchMismatches.length,
                        })}
                  </Badge>
                </dd>
              </>
            )}
          </dl>
        )}
        <Button
          variant="secondary"
          className="w-fit"
          onClick={() => void runCheck()}
          disabled={!inTauri() || checking}
        >
          <RefreshCw className={cn(checking && "animate-spin")} aria-hidden="true" />
          {checking ? t("settings.checking") : t("settings.runCheck")}
        </Button>
      </CardContent>
    </Card>
  );
}
