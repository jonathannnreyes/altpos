import type { LucideIcon } from "lucide-react";
import { useTranslation } from "react-i18next";

import { EmptyState } from "@/components/ui/empty-state";

interface PlaceholderPageProps {
  icon: LucideIcon;
  screenKey: string;
  phase: string;
}

export function PlaceholderPage({ icon, screenKey, phase }: PlaceholderPageProps) {
  const { t } = useTranslation();
  return (
    <div className="flex h-full items-center justify-center p-6">
      <EmptyState
        icon={icon}
        title={t("placeholder.title", { screen: t(screenKey) })}
        description={t("placeholder.body", { phase })}
      />
    </div>
  );
}
