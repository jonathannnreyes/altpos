import { Copy, KeyRound } from "lucide-react";
import { useState } from "react";
import type { SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { useAuth } from "@/app/AuthProvider";
import { useLicense } from "@/app/LicenseProvider";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Field } from "@/components/ui/field";
import { Skeleton } from "@/components/ui/skeleton";
import { api, errorMessage, hasRole } from "@/lib/api";
import type { LicenseStatus } from "@/lib/api";
import { cn } from "@/lib/utils";

type Tone = "success" | "warning" | "danger" | "info";

function stateTone(s: LicenseStatus): Tone {
  if (s.readOnly) return "danger";
  if (s.state === "trial") return "info";
  return s.daysLeft !== null && s.daysLeft <= 14 ? "warning" : "success";
}

/** Settings → License: status, this PC's Machine ID, and key activation (owner). */
export function LicenseCard() {
  const { t } = useTranslation();
  const { user } = useAuth();
  const { license, refresh } = useLicense();
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const isOwner = hasRole(user, "owner");

  const copyMachineId = async () => {
    if (!license) return;
    try {
      await navigator.clipboard.writeText(license.machineId);
      toast.success(t("license.copied"));
    } catch {
      toast.error(t("license.copyFailed"));
    }
  };

  const activate = async (e: SyntheticEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const status = await api.licenseActivate(key);
      setKey("");
      await refresh();
      toast.success(t("license.activated", { customer: status.customer ?? "" }));
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Card id="license">
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <KeyRound className="size-5 text-brand-text" aria-hidden="true" />
          {t("license.title")}
        </CardTitle>
        <CardDescription>{t("license.description")}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-col gap-5">
        {!license ? (
          <Skeleton className="h-24 w-full" />
        ) : (
          <dl className="grid grid-cols-[max-content_1fr] items-center gap-x-6 gap-y-2 text-sm">
            <dt className="text-muted-foreground">{t("license.status")}</dt>
            <dd>
              <Badge tone={stateTone(license)}>{t(`license.state.${license.state}`)}</Badge>
            </dd>
            {license.customer && (
              <>
                <dt className="text-muted-foreground">{t("license.licensedTo")}</dt>
                <dd className="font-medium">
                  {license.customer}
                  {license.licenseNo !== null && (
                    <span className="ml-2 text-muted-foreground">
                      {t("license.number", { no: license.licenseNo })}
                    </span>
                  )}
                </dd>
              </>
            )}
            {license.state !== "trial" && license.state !== "trialOver" && (
              <>
                <dt className="text-muted-foreground">{t("license.expires")}</dt>
                <dd className="font-medium">{license.expiresOn ?? t("license.never")}</dd>
              </>
            )}
            {license.state === "trial" && license.trialEndsOn && (
              <>
                <dt className="text-muted-foreground">{t("license.trialEnds")}</dt>
                <dd className="font-medium">
                  {license.trialEndsOn}{" "}
                  <span className="text-muted-foreground">
                    ({t("license.daysLeft", { count: (license.daysLeft ?? 0) + 1 })})
                  </span>
                </dd>
              </>
            )}
            <dt className="text-muted-foreground">{t("license.machineId")}</dt>
            <dd className="flex items-center gap-2">
              <code className="selectable rounded-md bg-muted px-2 py-1 font-mono text-base tracking-wider">
                {license.machineId}
              </code>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => void copyMachineId()}
                aria-label={t("license.copy")}
              >
                <Copy /> {t("license.copy")}
              </Button>
            </dd>
          </dl>
        )}

        {license?.readOnly && (
          <p className="rounded-lg bg-danger-soft px-3 py-2 text-sm text-danger-soft-foreground">
            {t("license.readOnlyExplain")}
          </p>
        )}

        {isOwner ? (
          <form className="flex flex-col gap-3" onSubmit={(e) => void activate(e)}>
            <Field label={t("license.keyLabel")} hint={t("license.keyHint")} error={error}>
              {(id, describedBy) => (
                <textarea
                  id={id}
                  aria-describedby={describedBy}
                  aria-invalid={error ? true : undefined}
                  value={key}
                  onChange={(e) => setKey(e.target.value)}
                  rows={3}
                  spellCheck={false}
                  autoComplete="off"
                  placeholder="ALTPOS1-…"
                  className={cn(
                    "w-full rounded-lg border border-input bg-surface px-3 py-2 font-mono text-sm shadow-xs",
                    "placeholder:text-muted-foreground focus:border-ring focus:ring-4 focus:ring-ring/20 focus:outline-none",
                    "aria-invalid:border-danger",
                  )}
                />
              )}
            </Field>
            <div>
              <Button type="submit" disabled={busy || key.trim().length < 20}>
                <KeyRound /> {t("license.activate")}
              </Button>
            </div>
          </form>
        ) : (
          <p className="text-sm text-muted-foreground">{t("license.ownerOnly")}</p>
        )}
      </CardContent>
    </Card>
  );
}
