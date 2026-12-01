import { KeyRound, TriangleExclamationPoint } from "lucide-react";
import { useEffect, useState } from "react";
import type { SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";

import { useAuth } from "@/app/AuthProvider";
import { api, errorMessage } from "@/lib/api";
import type { RecoveryStatus } from "@/lib/api";
import { formatDateTime } from "@/lib/format";

import { PinInput } from "./pin-input";
import { Badge } from "./ui/badge";
import { Button } from "./ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "./ui/card";
import { Dialog } from "./ui/dialog";
import { Field } from "./ui/field";
import { Skeleton } from "./ui/skeleton";

/** Owner-only: shows whether a recovery code exists and lets them issue a new one. */
export function RecoveryCard() {
  const { t } = useTranslation();
  const { showRecoveryCode } = useAuth();
  const [status, setStatus] = useState<RecoveryStatus | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [pin, setPin] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let cancelled = false;
    api.recoveryStatus().then(
      (s) => {
        if (!cancelled) setStatus(s);
      },
      () => {
        if (!cancelled) setStatus({ active: false, createdAt: null });
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  const generate = async (e: SyntheticEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const code = await api.recoveryRegenerate(pin);
      setConfirming(false);
      setPin("");
      // Switches to the blocking "save your code" screen.
      showRecoveryCode(code);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <KeyRound className="size-5 text-brand-text" aria-hidden="true" />
          {t("recovery.cardTitle")}
        </CardTitle>
        <CardDescription>{t("recovery.cardHint")}</CardDescription>
      </CardHeader>
      <CardContent className="flex flex-wrap items-center justify-between gap-3">
        {status === null ? (
          <Skeleton className="h-6 w-56" />
        ) : status.active && status.createdAt ? (
          <Badge tone="success">
            {t("recovery.activeSince", { date: formatDateTime(status.createdAt) })}
          </Badge>
        ) : (
          <Badge tone="warning">
            <TriangleExclamationPoint /> {t("recovery.none")}
          </Badge>
        )}
        <Button
          variant={status?.active ? "secondary" : "primary"}
          onClick={() => setConfirming(true)}
        >
          {status?.active ? t("recovery.regenerate") : t("recovery.generate")}
        </Button>
      </CardContent>

      <Dialog
        open={confirming}
        onOpenChange={(o) => {
          setConfirming(o);
          if (!o) {
            setPin("");
            setError(null);
          }
        }}
        title={t("recovery.confirmTitle")}
        description={status?.active ? t("recovery.confirmBodyReplace") : t("recovery.confirmBody")}
        footer={
          <>
            <Button variant="secondary" onClick={() => setConfirming(false)}>
              {t("common.cancel")}
            </Button>
            <Button type="submit" form="regen-form" disabled={busy || pin.length < 4}>
              {t("recovery.generate")}
            </Button>
          </>
        }
      >
        <form id="regen-form" onSubmit={(e) => void generate(e)}>
          <Field label={t("pin.yourPin")} error={error}>
            {(id, d) => (
              <PinInput id={id} aria-describedby={d} value={pin} onValueChange={setPin} autoFocus />
            )}
          </Field>
        </form>
      </Dialog>
    </Card>
  );
}
