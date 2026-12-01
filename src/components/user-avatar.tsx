import { useTranslation } from "react-i18next";

import type { Role } from "@/lib/api";
import { initials } from "@/lib/text";
import { cn } from "@/lib/utils";

import { Badge } from "./ui/badge";

export function UserAvatar({ name, size = "md" }: { name: string; size?: "sm" | "md" | "lg" }) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "flex shrink-0 items-center justify-center rounded-full bg-brand-soft font-semibold text-brand-soft-foreground",
        size === "sm" && "size-8 text-xs",
        size === "md" && "size-11 text-sm",
        size === "lg" && "size-16 text-xl",
      )}
    >
      {initials(name)}
    </span>
  );
}

export function RoleBadge({ role }: { role: Role }) {
  const { t } = useTranslation();
  const tone = role === "owner" ? "brand" : role === "manager" ? "info" : "neutral";
  return <Badge tone={tone}>{t(`roles.${role}`)}</Badge>;
}
