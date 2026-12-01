import { CircleX } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { Skeleton } from "@/components/ui/skeleton";
import { LoginScreen } from "@/pages/LoginScreen";
import { RecoveryCodeScreen } from "@/pages/RecoveryCodeScreen";
import { SetupScreen } from "@/pages/SetupScreen";

import { useAuth } from "./AuthProvider";

/** Renders setup / login / the app depending on the auth phase. */
export function AuthGate({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  const { phase, error, refresh, pendingRecoveryCode } = useAuth();

  // A newly issued recovery code blocks everything until the owner saves it.
  if (phase === "ready" && pendingRecoveryCode) {
    return <RecoveryCodeScreen code={pendingRecoveryCode} />;
  }

  switch (phase) {
    case "loading":
      return (
        <div className="flex h-full items-center justify-center gap-3 p-8">
          <Skeleton className="size-11 rounded-xl" />
          <Skeleton className="h-5 w-40" />
        </div>
      );
    case "error":
      return (
        <div className="flex h-full items-center justify-center">
          <EmptyState
            icon={CircleX}
            title={t("common.error")}
            description={error ?? undefined}
            action={
              <Button variant="secondary" onClick={() => void refresh()}>
                {t("common.retry")}
              </Button>
            }
          />
        </div>
      );
    case "setup":
      return <SetupScreen />;
    case "login":
      return <LoginScreen />;
    case "ready":
      return <>{children}</>;
  }
}
