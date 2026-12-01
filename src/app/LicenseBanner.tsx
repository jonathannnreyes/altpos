import { CircleAlert, KeyRound, Lock } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router-dom";

import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { hasRole } from "@/lib/api";
import type { LicenseStatus } from "@/lib/api";
import { cn } from "@/lib/utils";

import { useAuth } from "./AuthProvider";
import { useLicense } from "./LicenseProvider";

const WARN_DAYS = 14;

/** Days left including today (the backend counts the last day as 0). */
const remaining = (s: LicenseStatus) => (s.daysLeft ?? 0) + 1;

/** Why AltPOS is read-only, in one sentence. */
// eslint-disable-next-line react-refresh/only-export-components
export function useReadOnlyReason(): string | null {
  const { t } = useTranslation();
  const { license } = useLicense();
  if (!license?.readOnly) return null;
  return t(`license.reason.${license.state}`, { date: license.expiresOn ?? "" });
}

/** Strip under the top bar: trial days, an expiry warning, or read-only mode. */
export function LicenseBanner() {
  const { t } = useTranslation();
  const { user } = useAuth();
  const { license } = useLicense();
  const reason = useReadOnlyReason();
  if (!license) return null;

  const canOpenSettings = hasRole(user, "manager");
  let tone: "danger" | "warning" | "info";
  let text: string;
  if (license.readOnly) {
    tone = "danger";
    text = `${reason ?? ""} ${t("license.banner.readOnly")}`;
  } else if (license.state === "trial") {
    tone = "info";
    text = t("license.banner.trial", { count: remaining(license), date: license.trialEndsOn });
  } else if (license.daysLeft !== null && license.daysLeft < WARN_DAYS) {
    tone = "warning";
    text = t("license.banner.expiring", { count: remaining(license), date: license.expiresOn });
  } else {
    return null;
  }

  return (
    <div
      role={tone === "danger" ? "alert" : "status"}
      className={cn(
        "flex shrink-0 items-center gap-3 border-b px-4 py-2 text-sm",
        tone === "danger" && "border-danger/30 bg-danger-soft text-danger-soft-foreground",
        tone === "warning" && "border-warning/30 bg-warning-soft text-warning-soft-foreground",
        tone === "info" && "border-info/30 bg-info-soft text-info-soft-foreground",
      )}
    >
      {tone === "danger" ? (
        <Lock className="size-4 shrink-0" aria-hidden="true" />
      ) : (
        <CircleAlert className="size-4 shrink-0" aria-hidden="true" />
      )}
      <span className="min-w-0 flex-1">{text}</span>
      {canOpenSettings ? (
        <Button asChild size="sm" variant="secondary" className="shrink-0">
          <Link to="/settings">
            <KeyRound /> {t("license.banner.enterKey")}
          </Link>
        </Button>
      ) : (
        <span className="shrink-0 text-xs">{t("license.banner.askOwner")}</span>
      )}
    </div>
  );
}

/** Wraps screens that can't be used while read-only (Checkout). */
export function LicensedOnly({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  const { user } = useAuth();
  const reason = useReadOnlyReason();
  if (!reason) return <>{children}</>;
  return (
    <div className="flex h-full items-center justify-center p-6">
      <EmptyState
        icon={Lock}
        title={t("license.checkoutBlockedTitle")}
        description={`${reason} ${t("license.checkoutBlockedBody")}`}
        action={
          hasRole(user, "manager") ? (
            <Button asChild variant="secondary">
              <Link to="/settings">
                <KeyRound /> {t("license.banner.enterKey")}
              </Link>
            </Button>
          ) : undefined
        }
      />
    </div>
  );
}
