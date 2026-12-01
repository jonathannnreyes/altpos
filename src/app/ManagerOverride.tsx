import { ShieldCheck } from "lucide-react";
import { createContext, useCallback, useContext, useMemo, useRef, useState } from "react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { PinDots, PinPad } from "@/components/pin-pad";
import { Dialog } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { RoleBadge, UserAvatar } from "@/components/user-avatar";
import { api, errorMessage } from "@/lib/api";
import type { OverrideGrant, UserSummary } from "@/lib/api";
import { cn } from "@/lib/utils";

export interface OverrideRequest {
  /** Backend action key the grant is scoped to, e.g. "sale.void". */
  action: string;
  /** Human description shown in the dialog, e.g. "Void line: Coke 1.5L". */
  description: string;
  /** Exact structured context bound to the approval token in Rust. */
  scope: Record<string, unknown>;
  reason?: string;
}

type RequestFn = (req: OverrideRequest) => Promise<OverrideGrant | null>;

const OverrideContext = createContext<RequestFn | null>(null);

/**
 * Provides `useManagerOverride()`: opens an approver + PIN dialog and resolves
 * with a one-time grant token (to pass to the protected command) or `null` if
 * cancelled. The grant is verified and consumed in Rust.
 */
export function ManagerOverrideProvider({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  const [request, setRequest] = useState<OverrideRequest | null>(null);
  const [approvers, setApprovers] = useState<UserSummary[] | null>(null);
  const [approverId, setApproverId] = useState<number | null>(null);
  const [pin, setPin] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [shakeKey, setShakeKey] = useState(0);
  const resolver = useRef<((g: OverrideGrant | null) => void) | null>(null);

  const close = useCallback((grant: OverrideGrant | null) => {
    resolver.current?.(grant);
    resolver.current = null;
    setRequest(null);
    setPin("");
    setError(null);
  }, []);

  const requestOverride = useCallback<RequestFn>((req) => {
    resolver.current?.(null); // supersede any pending request
    setRequest(req);
    setApprovers(null);
    setApproverId(null);
    setPin("");
    setError(null);
    api.authApprovers().then(
      (list) => {
        setApprovers(list);
        if (list.length === 1) setApproverId(list[0]?.id ?? null);
      },
      (e: unknown) => setError(errorMessage(e)),
    );
    return new Promise<OverrideGrant | null>((resolve) => {
      resolver.current = resolve;
    });
  }, []);

  const submit = async (enteredPin: string) => {
    if (!request || approverId === null) return;
    setBusy(true);
    try {
      const grant = await api.authOverride(
        approverId,
        enteredPin,
        request.action,
        request.scope,
        request.reason,
      );
      close(grant);
    } catch (e) {
      setError(errorMessage(e));
      setPin("");
      setShakeKey((k) => k + 1);
    } finally {
      setBusy(false);
    }
  };

  const selected = approvers?.find((a) => a.id === approverId) ?? null;
  const value = useMemo(() => requestOverride, [requestOverride]);

  return (
    <OverrideContext.Provider value={value}>
      {children}
      <Dialog
        open={request !== null}
        onOpenChange={(open) => {
          if (!open) close(null);
        }}
        title={t("override.title")}
        description={request?.description}
        className="w-[min(94vw,720px)]"
      >
        <div className="flex gap-6 max-sm:flex-col">
          <div className="flex min-w-0 flex-1 flex-col gap-2">
            <p className="text-sm font-medium">{t("override.approver")}</p>
            {approvers === null ? (
              <>
                <Skeleton className="h-14 w-full" />
                <Skeleton className="h-14 w-full" />
              </>
            ) : approvers.length === 0 ? (
              <p className="text-sm text-muted-foreground">{t("override.noApprovers")}</p>
            ) : (
              approvers.map((a) => (
                <button
                  key={a.id}
                  type="button"
                  onClick={() => {
                    setApproverId(a.id);
                    setPin("");
                    setError(null);
                  }}
                  aria-pressed={a.id === approverId}
                  className={cn(
                    "flex min-h-touch-lg items-center gap-3 rounded-xl border p-2.5 text-left transition-colors duration-150",
                    a.id === approverId
                      ? "border-ring bg-brand-soft"
                      : "border-border hover:bg-muted",
                  )}
                >
                  <UserAvatar name={a.fullName} size="sm" />
                  <span className="min-w-0 flex-1 truncate text-sm font-medium">{a.fullName}</span>
                  <RoleBadge role={a.role} />
                </button>
              ))
            )}
          </div>
          <div className="flex flex-col items-center gap-3">
            <div className="flex items-center gap-2 text-sm text-muted-foreground">
              <ShieldCheck className="size-4" aria-hidden="true" />
              {selected
                ? t("override.pinFor", { name: selected.fullName })
                : t("override.pickApprover")}
            </div>
            <PinDots
              key={shakeKey}
              length={pin.length}
              error={Boolean(error) && pin.length === 0}
            />
            <p
              className="min-h-5 max-w-64 text-center text-sm text-danger-soft-foreground"
              role="alert"
            >
              {error}
            </p>
            <PinPad
              value={pin}
              onChange={(v) => {
                setPin(v);
                if (error) setError(null);
              }}
              onSubmit={(v) => void submit(v)}
              disabled={busy || selected === null}
              captureKeyboard={request !== null}
              submitLabel={t("override.approve")}
            />
          </div>
        </div>
      </Dialog>
    </OverrideContext.Provider>
  );
}

// eslint-disable-next-line react-refresh/only-export-components
export function useManagerOverride(): RequestFn {
  const ctx = useContext(OverrideContext);
  if (!ctx) throw new Error("useManagerOverride must be used inside <ManagerOverrideProvider>");
  return ctx;
}
