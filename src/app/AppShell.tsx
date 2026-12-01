import { ChevronDown, Database, KeyRound, Lock, Moon, ScanBarcode, Store, Sun } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { NavLink, Outlet, useLocation, useNavigate } from "react-router-dom";

import { ChangePinDialog } from "@/components/change-pin-dialog";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Kbd } from "@/components/ui/kbd";
import { Tooltip } from "@/components/ui/tooltip";
import { RoleBadge, UserAvatar } from "@/components/user-avatar";
import { useHotkeys } from "@/hooks/useHotkeys";
import { hasRole } from "@/lib/api";
import { cn } from "@/lib/utils";
import { useTheme } from "@/theme/ThemeProvider";

import { useAuth, useUser } from "./AuthProvider";
import { LicenseBanner } from "./LicenseBanner";
import { NAV_ITEMS } from "./nav";
import type { NavItem } from "./nav";
import { useStatusHints } from "./PageMeta";
import { useSettings } from "./SettingsProvider";

/** Nav items the current user may see, numbered for Alt+N. */
function useVisibleNav(): (NavItem & { hotkey: string })[] {
  const { user } = useAuth();
  return useMemo(
    () =>
      NAV_ITEMS.filter((n) => hasRole(user, n.minRole)).map((n, i) => ({
        ...n,
        hotkey: String(i + 1),
      })),
    [user],
  );
}

export function AppShell() {
  const navigate = useNavigate();
  const { logout } = useAuth();
  const items = useVisibleNav();
  useHotkeys(
    {
      ...Object.fromEntries(items.map((item) => [`alt+${item.hotkey}`, () => navigate(item.path)])),
      "ctrl+l": () => void logout("manual"),
      f1: () => void navigate("/help"),
    },
    { allowInInputs: true },
  );

  return (
    <div className="flex h-full overflow-hidden">
      <NavRail items={items} />
      <div className="flex min-w-0 flex-1 flex-col">
        <TopBar />
        <LicenseBanner />
        <main className="min-h-0 flex-1 overflow-auto">
          <Outlet />
        </main>
        <StatusBar />
      </div>
    </div>
  );
}

/** 76px icon rail below 1280px; 224px labelled sidebar at xl and above. */
function NavRail({ items }: { items: (NavItem & { hotkey: string })[] }) {
  const { t } = useTranslation();
  return (
    <nav
      aria-label="Main"
      className="flex w-rail shrink-0 flex-col border-r border-border bg-surface xl:w-sidebar"
    >
      <div className="flex h-topbar items-center justify-center gap-2.5 border-b border-border px-3 xl:justify-start xl:px-5">
        <div className="flex size-9 items-center justify-center rounded-lg bg-primary text-primary-foreground shadow-sm">
          <ScanBarcode className="size-5" aria-hidden="true" />
        </div>
        <div className="hidden flex-col leading-tight xl:flex">
          <span className="text-sm font-bold tracking-tight">{t("app.name")}</span>
          <span className="text-2xs text-muted-foreground">{t("app.tagline")}</span>
        </div>
      </div>
      <ul className="flex flex-1 flex-col gap-1 p-2 xl:p-3">
        {items.map(({ path, labelKey, icon: Icon, hotkey }) => (
          <li key={path}>
            <Tooltip
              side="right"
              content={
                <>
                  {t(labelKey)}
                  <span className="opacity-70">Alt+{hotkey}</span>
                </>
              }
            >
              <NavLink
                to={path}
                className={({ isActive }) =>
                  cn(
                    "group flex min-h-touch-lg flex-col items-center justify-center gap-1 rounded-lg px-1 text-2xs font-medium",
                    "transition-colors duration-150 xl:min-h-touch xl:flex-row xl:justify-start xl:gap-3 xl:px-3 xl:text-sm",
                    isActive
                      ? "bg-brand-soft text-brand-soft-foreground"
                      : "text-muted-foreground hover:bg-muted hover:text-foreground",
                  )
                }
              >
                <Icon className="size-5 shrink-0" aria-hidden="true" />
                <span className="truncate">{t(labelKey)}</span>
                <Kbd className="ml-auto hidden opacity-0 transition-opacity group-hover:opacity-100 xl:inline-flex">
                  Alt {hotkey}
                </Kbd>
              </NavLink>
            </Tooltip>
          </li>
        ))}
      </ul>
    </nav>
  );
}

function useClock(): Date {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 15_000);
    return () => window.clearInterval(id);
  }, []);
  return now;
}

const clockFmt = new Intl.DateTimeFormat("en-PH", {
  weekday: "short",
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
  timeZone: "Asia/Manila",
});

function TopBar() {
  const { t } = useTranslation();
  const { settings } = useSettings();
  const { resolved, setMode } = useTheme();
  const { pathname } = useLocation();
  const now = useClock();
  const current = NAV_ITEMS.find((n) => pathname.startsWith(n.path));
  const storeName = settings["business.name"] ?? "";

  return (
    <header className="flex h-topbar shrink-0 items-center gap-3 border-b border-border bg-surface px-4">
      <h1 className="text-lg font-semibold tracking-tight">{current ? t(current.labelKey) : ""}</h1>
      {storeName && (
        <span className="hidden items-center gap-1.5 text-sm text-muted-foreground md:flex">
          <Store className="size-4" aria-hidden="true" />
          {storeName}
        </span>
      )}
      <div className="ml-auto flex items-center gap-2">
        <time className="hidden text-sm text-muted-foreground tabular-nums lg:block">
          {clockFmt.format(now)}
        </time>
        <UserMenu />
        <Tooltip content={t("topbar.toggleTheme")} side="bottom">
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("topbar.toggleTheme")}
            onClick={() => setMode(resolved === "dark" ? "light" : "dark")}
          >
            {resolved === "dark" ? <Sun /> : <Moon />}
          </Button>
        </Tooltip>
      </div>
    </header>
  );
}

function UserMenu() {
  const { t } = useTranslation();
  const user = useUser();
  const { logout } = useAuth();
  const [changingPin, setChangingPin] = useState(false);

  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <button
            type="button"
            className="flex h-touch items-center gap-2 rounded-lg border border-border pr-2 pl-1.5 text-sm transition-colors hover:bg-muted"
            aria-label={t("topbar.userMenu")}
          >
            <UserAvatar name={user.fullName} size="sm" />
            <span className="hidden max-w-36 truncate font-medium sm:inline">{user.fullName}</span>
            <ChevronDown className="size-4 text-muted-foreground" aria-hidden="true" />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent>
          <DropdownMenuLabel>
            <div className="flex flex-col gap-1">
              <span className="text-sm font-semibold">{user.fullName}</span>
              <span className="flex items-center gap-2 text-xs text-muted-foreground">
                @{user.username} <RoleBadge role={user.role} />
              </span>
            </div>
          </DropdownMenuLabel>
          <DropdownMenuSeparator />
          <DropdownMenuItem onSelect={() => setChangingPin(true)}>
            <KeyRound /> {t("topbar.changePin")}
          </DropdownMenuItem>
          <DropdownMenuItem onSelect={() => void logout("manual")} shortcut="Ctrl+L">
            <Lock /> {t("topbar.lock")}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <ChangePinDialog open={changingPin} onOpenChange={setChangingPin} />
    </>
  );
}

function StatusBar() {
  const { t } = useTranslation();
  const { status, info } = useSettings();
  const hints = useStatusHints();

  const dbLabel =
    status === "ready" && info
      ? t("status.dbReady", { version: info.schemaVersion })
      : status === "preview"
        ? t("status.browserPreview")
        : status === "error"
          ? t("status.dbError")
          : t("common.loading");
  const dotClass =
    status === "ready" ? "bg-success" : status === "error" ? "bg-danger" : "bg-warning";

  return (
    <footer className="flex h-statusbar shrink-0 items-center gap-4 border-t border-border bg-surface px-4 text-xs text-muted-foreground">
      <span className="flex items-center gap-1.5">
        <span className={cn("size-2 rounded-full", dotClass)} aria-hidden="true" />
        <Database className="size-3.5" aria-hidden="true" />
        {dbLabel}
      </span>
      {hints.length > 0 && (
        <ul
          aria-label={t("status.shortcuts")}
          className="ml-auto flex min-w-0 items-center gap-3 overflow-hidden"
        >
          {hints.map((h) => (
            <li key={h.keys} className="flex shrink-0 items-center gap-1">
              <Kbd>{h.keys}</Kbd>
              <span>{h.label}</span>
            </li>
          ))}
        </ul>
      )}
    </footer>
  );
}
