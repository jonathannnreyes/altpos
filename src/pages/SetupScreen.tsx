import { ArrowLeft, ScanBarcode } from "lucide-react";
import { useState } from "react";
import type { SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { useAuth } from "@/app/AuthProvider";
import { useSettings } from "@/app/SettingsProvider";
import { PinDots, PinPad } from "@/components/pin-pad";
import { Button } from "@/components/ui/button";
import { Field, Input } from "@/components/ui/field";
import { errorMessage } from "@/lib/api";

type Step = "details" | "pin" | "confirm";

/** First run: create the owner account (and name the store). */
export function SetupScreen() {
  const { t } = useTranslation();
  const { bootstrap } = useAuth();
  const { update } = useSettings();
  const [step, setStep] = useState<Step>("details");
  const [storeName, setStoreName] = useState("");
  const [fullName, setFullName] = useState("");
  const [username, setUsername] = useState("");
  const [pin, setPin] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const submitDetails = (e: SyntheticEvent) => {
    e.preventDefault();
    if (!fullName.trim() || username.trim().length < 3) {
      setError(t("setup.detailsRequired"));
      return;
    }
    setError(null);
    setStep("pin");
  };

  const finish = async (confirmed: string) => {
    if (confirmed !== pin) {
      setError(t("setup.pinMismatch"));
      setConfirm("");
      return;
    }
    setBusy(true);
    try {
      await bootstrap(fullName, username, pin);
      if (storeName.trim()) await update("business.name", storeName.trim());
      toast.success(t("setup.done"));
    } catch (e) {
      // e.g. weak PIN or invalid username: send them back to fix it.
      setError(errorMessage(e));
      setPin("");
      setConfirm("");
      setStep(errorMessage(e).toLowerCase().includes("pin") ? "pin" : "details");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex h-full items-center justify-center overflow-auto bg-background p-4 tall:p-6">
      <div className="m-auto flex w-full max-w-md flex-col gap-4 rounded-2xl border border-border bg-surface p-6 shadow-md tall:gap-6 tall:p-8">
        <header className="flex items-center gap-3">
          <div className="flex size-11 items-center justify-center rounded-xl bg-primary text-primary-foreground">
            <ScanBarcode className="size-6" aria-hidden="true" />
          </div>
          <div>
            <h1 className="text-xl font-semibold tracking-tight">{t("setup.title")}</h1>
            <p className="text-sm text-muted-foreground">
              {t("setup.step", { n: step === "details" ? 1 : step === "pin" ? 2 : 3 })}
            </p>
          </div>
        </header>

        {step === "details" ? (
          <form className="flex flex-col gap-4" onSubmit={submitDetails} noValidate>
            <p className="text-sm text-muted-foreground">{t("setup.intro")}</p>
            <Field label={t("setup.storeName")} hint={t("setup.storeNameHint")}>
              {(id, d) => (
                <Input
                  id={id}
                  aria-describedby={d}
                  value={storeName}
                  onChange={(e) => setStoreName(e.target.value)}
                  placeholder="Aling Nena's Mini Mart"
                  autoFocus
                />
              )}
            </Field>
            <Field label={t("setup.fullName")}>
              {(id) => (
                <Input
                  id={id}
                  value={fullName}
                  onChange={(e) => setFullName(e.target.value)}
                  required
                />
              )}
            </Field>
            <Field label={t("users.username")} hint={t("users.usernameHint")}>
              {(id, d) => (
                <Input
                  id={id}
                  aria-describedby={d}
                  value={username}
                  onChange={(e) => setUsername(e.target.value.toLowerCase())}
                  autoCapitalize="none"
                  spellCheck={false}
                  required
                />
              )}
            </Field>
            {error && (
              <p className="text-sm text-danger-soft-foreground" role="alert">
                {error}
              </p>
            )}
            <Button type="submit" size="lg">
              {t("setup.next")}
            </Button>
          </form>
        ) : (
          <div className="flex flex-col items-center gap-4">
            <div className="flex w-full items-center gap-2">
              <Button
                variant="ghost"
                size="icon"
                aria-label={t("setup.back")}
                onClick={() => {
                  setError(null);
                  if (step === "confirm") {
                    setConfirm("");
                    setStep("pin");
                  } else {
                    setPin("");
                    setStep("details");
                  }
                }}
              >
                <ArrowLeft />
              </Button>
              <div>
                <p className="font-semibold">
                  {step === "pin" ? t("setup.createPin") : t("setup.confirmPin")}
                </p>
                <p className="text-xs text-muted-foreground">{t("setup.pinRules")}</p>
              </div>
            </div>
            <PinDots length={(step === "pin" ? pin : confirm).length} error={Boolean(error)} />
            <p className="min-h-5 text-center text-sm text-danger-soft-foreground" role="alert">
              {error}
            </p>
            <PinPad
              key={step}
              value={step === "pin" ? pin : confirm}
              onChange={(v) => {
                setError(null);
                if (step === "pin") setPin(v);
                else setConfirm(v);
              }}
              onSubmit={(v) => {
                if (step === "pin") {
                  setPin(v);
                  setStep("confirm");
                } else void finish(v);
              }}
              disabled={busy}
              submitLabel={step === "pin" ? t("setup.next") : t("setup.finish")}
            />
          </div>
        )}
      </div>
    </div>
  );
}
