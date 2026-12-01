import { Lock } from "lucide-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { EmptyState } from "@/components/ui/empty-state";
import { hasRole } from "@/lib/api";
import type { Role } from "@/lib/api";

import { useAuth } from "./AuthProvider";

/**
 * UX-level guard only: hides screens the user can't use. Real enforcement is
 * in Rust (every command checks the session role).
 */
export function RequireRole({ min, children }: { min: Role; children: ReactNode }) {
  const { t } = useTranslation();
  const { user } = useAuth();
  if (hasRole(user, min)) return <>{children}</>;
  return (
    <div className="flex h-full items-center justify-center p-6">
      <EmptyState
        icon={Lock}
        title={t("access.deniedTitle")}
        description={t("access.deniedBody", { role: t(`roles.${min}`) })}
      />
    </div>
  );
}
