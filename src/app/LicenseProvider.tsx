import { createContext, useCallback, useContext, useEffect, useMemo, useState } from "react";
import type { ReactNode } from "react";

import { api, inTauri, setUnlicensedHandler } from "@/lib/api";
import type { LicenseStatus } from "@/lib/api";

interface LicenseContextValue {
  /** null while loading (treated as not read-only). */
  license: LicenseStatus | null;
  refresh: () => Promise<void>;
}

const LicenseContext = createContext<LicenseContextValue | null>(null);

/** Browser preview has no backend: behave as licensed. */
const PREVIEW: LicenseStatus = {
  state: "licensed",
  readOnly: false,
  machineId: "PREV-IEW0-0000-0000",
  customer: "Browser preview",
  licenseNo: 0,
  expiresOn: null,
  daysLeft: null,
  trialEndsOn: null,
};

// Re-check now and then so a trial or license ending mid-day takes effect.
const RECHECK_MS = 10 * 60_000;

export function LicenseProvider({ children }: { children: ReactNode }) {
  const [license, setLicense] = useState<LicenseStatus | null>(inTauri() ? null : PREVIEW);

  const refresh = useCallback(async () => {
    if (!inTauri()) return;
    try {
      setLicense(await api.licenseStatus());
    } catch {
      // Keep the last known status; the backend still enforces read-only.
    }
  }, []);

  useEffect(() => {
    if (!inTauri()) return;
    let cancelled = false;
    const load = () =>
      api.licenseStatus().then(
        (s) => {
          if (!cancelled) setLicense(s);
        },
        () => undefined,
      );
    void load();
    const id = window.setInterval(() => void load(), RECHECK_MS);
    setUnlicensedHandler(() => void load());
    return () => {
      cancelled = true;
      window.clearInterval(id);
      setUnlicensedHandler(null);
    };
  }, []);

  const value = useMemo(() => ({ license, refresh }), [license, refresh]);
  return <LicenseContext.Provider value={value}>{children}</LicenseContext.Provider>;
}

// eslint-disable-next-line react-refresh/only-export-components
export function useLicense(): LicenseContextValue {
  const ctx = useContext(LicenseContext);
  if (!ctx) throw new Error("useLicense must be used inside <LicenseProvider>");
  return ctx;
}
