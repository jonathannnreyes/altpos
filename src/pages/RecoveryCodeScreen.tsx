import { Copy, KeyRound, Printer } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { useAuth } from "@/app/AuthProvider";
import { useSettings } from "@/app/SettingsProvider";
import { Button } from "@/components/ui/button";
import { formatDateTime } from "@/lib/format";

/**
 * Blocking screen shown whenever a new owner recovery code is issued.
 * The code exists only here (and in the owner's safekeeping); Rust keeps a hash.
 */
export function RecoveryCodeScreen({ code }: { code: string }) {
  const { t } = useTranslation();
  const { acknowledgeRecoveryCode, user } = useAuth();
  const { settings } = useSettings();
  const [saved, setSaved] = useState(false);
  const issuedAt = formatDateTime(new Date().toISOString());

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(code);
      toast.success(t("recovery.copied"));
    } catch {
      toast.error(t("recovery.copyFailed"));
    }
  };

  return (
    <div className="flex h-full items-center justify-center overflow-auto bg-background p-4 tall:p-6">
      <div className="m-auto flex w-full max-w-lg flex-col gap-5 rounded-2xl border border-border bg-surface p-6 shadow-md tall:p-8">
        <header className="flex items-start gap-3">
          <div className="flex size-11 shrink-0 items-center justify-center rounded-xl bg-warning-soft text-warning-soft-foreground">
            <KeyRound className="size-6" aria-hidden="true" />
          </div>
          <div className="flex flex-col gap-1">
            <h1 className="text-xl font-semibold tracking-tight">{t("recovery.title")}</h1>
            <p className="text-sm text-muted-foreground">{t("recovery.body")}</p>
          </div>
        </header>

        {/* Only this block is printed (see .print-area in globals.css). */}
        <div className="print-area flex flex-col gap-2 rounded-xl border-2 border-dashed border-border bg-muted/50 p-5 text-center">
          <p className="hidden text-base font-semibold print:block">
            {settings["business.name"] ?? "AltPOS"} — {t("recovery.printHeading")}
          </p>
          <p
            className="selectable font-mono text-2xl font-semibold tracking-wider break-all tall:text-3xl"
            aria-label={t("recovery.codeLabel")}
          >
            {code}
          </p>
          <p className="text-xs text-muted-foreground">
            {t("recovery.issued", { name: user?.fullName ?? "", date: issuedAt })}
          </p>
          <p className="hidden text-xs print:block">{t("recovery.printFooter")}</p>
        </div>

        <ul className="flex list-disc flex-col gap-1 pl-5 text-sm text-muted-foreground">
          <li>{t("recovery.tip1")}</li>
          <li>{t("recovery.tip2")}</li>
          <li>{t("recovery.tip3")}</li>
        </ul>

        <div className="flex flex-wrap gap-2">
          <Button variant="secondary" onClick={() => window.print()}>
            <Printer /> {t("recovery.print")}
          </Button>
          <Button variant="secondary" onClick={() => void copy()}>
            <Copy /> {t("recovery.copy")}
          </Button>
        </div>

        <label className="flex min-h-touch cursor-pointer items-center gap-3 rounded-lg border border-border px-3 text-sm font-medium">
          <input
            type="checkbox"
            className="size-5 accent-[var(--primary)]"
            checked={saved}
            onChange={(e) => setSaved(e.target.checked)}
          />
          {t("recovery.confirm")}
        </label>

        <Button size="lg" disabled={!saved} onClick={acknowledgeRecoveryCode}>
          {t("recovery.continue")}
        </Button>
      </div>
    </div>
  );
}
