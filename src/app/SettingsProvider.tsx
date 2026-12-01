import { createContext, useCallback, useContext, useEffect, useMemo, useState } from "react";
import type { ReactNode } from "react";

import i18n from "@/i18n";
import { api, inTauri } from "@/lib/api";
import type { AppInfo, Settings } from "@/lib/api";
import { applyBrand, isBrandId } from "@/theme/brands";

type Status = "loading" | "ready" | "error" | "preview";

interface SettingsContextValue {
  status: Status;
  error: string | null;
  settings: Settings;
  info: AppInfo | null;
  reload: () => Promise<void>;
  /** Persist one setting via Rust (validated + audited there) and refresh local state. */
  update: (key: string, value: string) => Promise<void>;
}

const SettingsContext = createContext<SettingsContextValue | null>(null);

function applySideEffects(settings: Settings) {
  const brand = settings["theme.brand"];
  if (isBrandId(brand)) applyBrand(brand);
  const locale = settings["app.locale"];
  if (locale && locale !== i18n.language) void i18n.changeLanguage(locale);
}

const fetchAll = () => Promise.all([api.getSettings(), api.appInfo()]);

export function SettingsProvider({ children }: { children: ReactNode }) {
  const [status, setStatus] = useState<Status>(inTauri() ? "loading" : "preview");
  const [error, setError] = useState<string | null>(null);
  const [settings, setSettings] = useState<Settings>({});
  const [info, setInfo] = useState<AppInfo | null>(null);

  const apply = useCallback((s: Settings, i: AppInfo) => {
    setSettings(s);
    setInfo(i);
    applySideEffects(s);
    setError(null);
    setStatus("ready");
  }, []);

  const fail = useCallback((e: unknown) => {
    setError(e instanceof Error ? e.message : String(e));
    setStatus("error");
  }, []);

  const reload = useCallback(async () => {
    if (!inTauri()) return;
    try {
      const [s, i] = await fetchAll();
      apply(s, i);
    } catch (e) {
      fail(e);
    }
  }, [apply, fail]);

  // Initial load. State is only set in promise callbacks (not synchronously).
  useEffect(() => {
    if (!inTauri()) return;
    let cancelled = false;
    fetchAll().then(
      ([s, i]) => {
        if (!cancelled) apply(s, i);
      },
      (e: unknown) => {
        if (!cancelled) fail(e);
      },
    );
    return () => {
      cancelled = true;
    };
  }, [apply, fail]);

  const update = useCallback(async (key: string, value: string) => {
    if (!inTauri()) {
      // Browser preview: apply locally so the UI can still be explored.
      setSettings((prev) => {
        const next = { ...prev, [key]: value };
        applySideEffects(next);
        return next;
      });
      return;
    }
    await api.updateSetting(key, value);
    const fresh = await api.getSettings();
    setSettings(fresh);
    applySideEffects(fresh);
  }, []);

  const value = useMemo(
    () => ({ status, error, settings, info, reload, update }),
    [status, error, settings, info, reload, update],
  );
  return <SettingsContext.Provider value={value}>{children}</SettingsContext.Provider>;
}

// eslint-disable-next-line react-refresh/only-export-components
export function useSettings(): SettingsContextValue {
  const ctx = useContext(SettingsContext);
  if (!ctx) throw new Error("useSettings must be used inside <SettingsProvider>");
  return ctx;
}
