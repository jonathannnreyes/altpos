import { Lock, ScanBarcode } from "lucide-react";
import { useEffect, useState } from "react";
import type { SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";

import { useAuth } from "@/app/AuthProvider";
import { useSettings } from "@/app/SettingsProvider";
import { PinInput } from "@/components/pin-input";
import { PinDots, PinPad } from "@/components/pin-pad";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";
import { Field, Input } from "@/components/ui/field";
import { RoleBadge, UserAvatar } from "@/components/user-avatar";
import { AppError, errorMessage } from "@/lib/api";
import type { UserSummary } from "@/lib/api";
import { cn } from "@/lib/utils";

const LAST_USER_KEY = "altpos.lastUser";

const dateFmt = new Intl.DateTimeFormat("en-PH", {
  weekday: "long",
  month: "long",
  day: "numeric",
  timeZone: "Asia/Manila",
});
const timeFmt = new Intl.DateTimeFormat("en-PH", {
  hour: "numeric",
  minute: "2-digit",
  timeZone: "Asia/Manila",
});

export function LoginScreen() {
  const { t } = useTranslation();
  const { users, login, refresh } = useAuth();
  const { settings } = useSettings();
  const [selectedId, setSelectedId] = useState<number | null>(() => {
    const last = Number(localStorage.getItem(LAST_USER_KEY));
    if (users.some((u) => u.id === last)) return last;
    return users.length === 1 ? (users[0]?.id ?? null) : null;
  });
  const [pin, setPin] = useState("");
  const [busy, setBusy] = useState(false);
  const [recovering, setRecovering] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [shakeKey, setShakeKey] = useState(0);
  const now = useNow();

  const selected = users.find((u) => u.id === selectedId) ?? null;

  const select = (u: UserSummary) => {
    setSelectedId(u.id);
    setPin("");
    setError(null);
  };

  const submit = async (enteredPin: string) => {
    if (!selected || busy) return;
    setBusy(true);
    try {
      await login(selected.id, enteredPin);
      localStorage.setItem(LAST_USER_KEY, String(selected.id));
    } catch (e) {
      setError(errorMessage(e));
      setShakeKey((k) => k + 1);
      setPin("");
      if (e instanceof AppError && e.code === "LOCKED") void refresh();
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex h-full bg-background">
      {/* Left: identity + user tiles */}
      <section className="flex min-w-0 flex-1 flex-col gap-6 overflow-hidden p-8">
        <header className="flex items-center gap-3">
          <div className="flex size-11 items-center justify-center rounded-xl bg-primary text-primary-foreground shadow-sm">
            <ScanBarcode className="size-6" aria-hidden="true" />
          </div>
          <div className="flex flex-col leading-tight">
            <span className="text-lg font-bold tracking-tight">
              {settings["business.name"] ?? t("app.name")}
            </span>
            <span className="text-sm text-muted-foreground">
              {dateFmt.format(now)} · <span className="tabular-nums">{timeFmt.format(now)}</span>
            </span>
          </div>
        </header>

        <div className="flex flex-col gap-1">
          <h1 className="text-2xl font-semibold tracking-tight">{t("login.title")}</h1>
          <p className="text-sm text-muted-foreground">{t("login.subtitle")}</p>
        </div>

        <ul
          className="grid auto-rows-min grid-cols-[repeat(auto-fill,minmax(200px,1fr))] gap-3 overflow-auto pb-2"
          aria-label={t("login.users")}
        >
          {users.map((u) => {
            const active = u.id === selectedId;
            return (
              <li key={u.id}>
                <button
                  type="button"
                  onClick={() => select(u)}
                  aria-pressed={active}
                  className={cn(
                    "flex min-h-touch-lg w-full items-center gap-3 rounded-xl border p-3 text-left transition-colors duration-150",
                    active
                      ? "border-ring bg-brand-soft"
                      : "border-border bg-surface hover:bg-muted",
                  )}
                >
                  <UserAvatar name={u.fullName} />
                  <span className="flex min-w-0 flex-col gap-1">
                    <span className="truncate font-medium">{u.fullName}</span>
                    <span className="flex items-center gap-1.5">
                      <RoleBadge role={u.role} />
                      {u.isLocked && (
                        <Lock
                          className="size-3.5 text-danger-soft-foreground"
                          aria-label={t("login.locked")}
                        />
                      )}
                    </span>
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      </section>

      {/* Right: PIN entry */}
      <section className="flex w-[clamp(340px,38vw,440px)] shrink-0 flex-col items-center justify-center gap-3 overflow-auto border-l border-border bg-surface p-6 tall:gap-5 tall:p-8">
        {selected ? (
          <>
            <div className="flex flex-col items-center gap-2 text-center">
              <span className="tall:hidden">
                <UserAvatar name={selected.fullName} size="md" />
              </span>
              <span className="hidden tall:block">
                <UserAvatar name={selected.fullName} size="lg" />
              </span>
              <p className="text-lg font-semibold">{selected.fullName}</p>
              <p className="text-sm text-muted-foreground">{t("login.enterPin")}</p>
            </div>
            <PinDots
              key={shakeKey}
              length={pin.length}
              error={Boolean(error) && pin.length === 0}
            />
            <p
              className={cn(
                "min-h-5 text-center text-sm",
                error ? "text-danger-soft-foreground" : "text-transparent",
              )}
              role="alert"
            >
              {error ?? "."}
            </p>
            <PinPad
              value={pin}
              onChange={(v) => {
                setPin(v);
                if (error) setError(null);
              }}
              onSubmit={(v) => void submit(v)}
              onCancel={() => setSelectedId(null)}
              disabled={busy}
              captureKeyboard={!recovering}
              submitLabel={busy ? t("login.signingIn") : t("login.signIn")}
            />
            {selected.role === "owner" ? (
              <Button variant="link" size="sm" onClick={() => setRecovering(true)}>
                {t("login.forgotPin")}
              </Button>
            ) : (
              <p className="text-center text-xs text-muted-foreground">{t("login.forgotHint")}</p>
            )}
            {recovering && (
              <RecoverPinDialog owner={selected} onClose={() => setRecovering(false)} />
            )}
          </>
        ) : (
          <div className="flex flex-col items-center gap-3 text-center text-muted-foreground">
            <div className="flex size-14 items-center justify-center rounded-2xl bg-muted">
              <Lock className="size-6" aria-hidden="true" />
            </div>
            <p className="max-w-56 text-sm">{t("login.pickUser")}</p>
          </div>
        )}
      </section>
    </div>
  );
}

function RecoverPinDialog({ owner, onClose }: { owner: UserSummary; onClose: () => void }) {
  const { t } = useTranslation();
  const { recover } = useAuth();
  const [code, setCode] = useState("");
  const [pin, setPin] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const submit = async (e: SyntheticEvent) => {
    e.preventDefault();
    if (pin !== confirm) {
      setError(t("setup.pinMismatch"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      // On success the app switches to the "save your new code" screen.
      await recover(owner.id, code, pin);
    } catch (err) {
      setError(errorMessage(err));
      setBusy(false);
    }
  };

  const formId = "recover-pin-form";
  return (
    <Dialog
      open
      onOpenChange={(o) => {
        if (!o) onClose();
      }}
      title={t("recovery.resetTitle", { name: owner.fullName })}
      description={t("recovery.resetBody")}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button type="submit" form={formId} disabled={busy || code.length < 20 || pin.length < 4}>
            {t("recovery.resetSubmit")}
          </Button>
        </>
      }
    >
      <form id={formId} className="flex flex-col gap-4" onSubmit={(e) => void submit(e)}>
        <Field label={t("recovery.codeLabel")} hint={t("recovery.codeHint")}>
          {(id, d) => (
            <Input
              id={id}
              aria-describedby={d}
              value={code}
              onChange={(e) => setCode(e.target.value.toUpperCase())}
              placeholder="XXXXX-XXXXX-XXXXX-XXXXX"
              autoComplete="off"
              autoCapitalize="characters"
              spellCheck={false}
              className="font-mono tracking-wider"
              autoFocus
            />
          )}
        </Field>
        <div className="grid grid-cols-2 gap-3">
          <Field label={t("pin.new")} hint={t("setup.pinRules")}>
            {(id, d) => (
              <PinInput id={id} aria-describedby={d} value={pin} onValueChange={setPin} />
            )}
          </Field>
          <Field label={t("pin.confirm")}>
            {(id) => <PinInput id={id} value={confirm} onValueChange={setConfirm} />}
          </Field>
        </div>
        {error && (
          <p className="text-sm text-danger-soft-foreground" role="alert">
            {error}
          </p>
        )}
      </form>
    </Dialog>
  );
}

function useNow(): Date {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 15_000);
    return () => window.clearInterval(id);
  }, []);
  return now;
}
