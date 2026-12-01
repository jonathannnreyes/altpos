import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import type { ReactNode } from "react";

import { api, errorMessage, inTauri, setUnauthenticatedHandler } from "@/lib/api";
import type { SessionUser, UserSummary } from "@/lib/api";

import { useSettings } from "./SettingsProvider";

type Phase = "loading" | "setup" | "login" | "ready" | "error";

interface AuthContextValue {
  phase: Phase;
  user: SessionUser | null;
  /** Active users for login tiles. */
  users: UserSummary[];
  error: string | null;
  refresh: () => Promise<void>;
  login: (userId: number, pin: string) => Promise<void>;
  bootstrap: (fullName: string, username: string, pin: string) => Promise<void>;
  /** Owner forgot their PIN: reset it with the recovery code and sign in. */
  recover: (ownerId: number, code: string, newPin: string) => Promise<void>;
  logout: (reason?: "manual" | "auto_lock") => Promise<void>;
  /** A freshly issued recovery code the owner must save before continuing. */
  pendingRecoveryCode: string | null;
  showRecoveryCode: (code: string) => void;
  acknowledgeRecoveryCode: () => void;
}

const AuthContext = createContext<AuthContextValue | null>(null);

/** Browser preview (no Rust backend): pretend an owner is signed in. */
const PREVIEW_USER: SessionUser = {
  id: 0,
  username: "preview",
  fullName: "Preview",
  role: "owner",
};

export function AuthProvider({ children }: { children: ReactNode }) {
  const tauri = inTauri();
  const [phase, setPhase] = useState<Phase>(tauri ? "loading" : "ready");
  const [user, setUser] = useState<SessionUser | null>(tauri ? null : PREVIEW_USER);
  const [users, setUsers] = useState<UserSummary[]>([]);
  const [error, setError] = useState<string | null>(null);

  const applyStatus = useCallback(
    (s: { needsSetup: boolean; user: SessionUser | null; users: UserSummary[] }) => {
      setUsers(s.users);
      setUser(s.user);
      setError(null);
      setPhase(s.needsSetup ? "setup" : s.user ? "ready" : "login");
    },
    [],
  );

  const refresh = useCallback(async () => {
    if (!tauri) return;
    try {
      applyStatus(await api.authStatus());
    } catch (e) {
      setError(errorMessage(e));
      setPhase("error");
    }
  }, [tauri, applyStatus]);

  useEffect(() => {
    if (!tauri) return;
    let cancelled = false;
    api.authStatus().then(
      (s) => {
        if (!cancelled) applyStatus(s);
      },
      (e: unknown) => {
        if (cancelled) return;
        setError(errorMessage(e));
        setPhase("error");
      },
    );
    return () => {
      cancelled = true;
    };
  }, [tauri, applyStatus]);

  // Any backend call that finds no session sends us back to the login screen.
  useEffect(() => {
    setUnauthenticatedHandler(() => void refresh());
    return () => setUnauthenticatedHandler(null);
  }, [refresh]);

  // Every sign-in starts on Checkout, never on the previous user's screen.
  const startSession = useCallback((u: SessionUser) => {
    window.location.hash = "#/checkout";
    setUser(u);
    setPhase("ready");
  }, []);

  const login = useCallback(
    async (userId: number, pin: string) => {
      const u = await api.authLogin(userId, pin);
      startSession(u);
    },
    [startSession],
  );

  const [pendingRecoveryCode, setPendingRecoveryCode] = useState<string | null>(null);

  const bootstrap = useCallback(
    async (fullName: string, username: string, pin: string) => {
      const res = await api.authBootstrap(fullName, username, pin);
      setPendingRecoveryCode(res.recoveryCode);
      startSession(res.user);
    },
    [startSession],
  );

  const recover = useCallback(
    async (ownerId: number, code: string, newPin: string) => {
      const res = await api.authRecover(ownerId, code, newPin);
      setPendingRecoveryCode(res.recoveryCode);
      startSession(res.user);
    },
    [startSession],
  );

  const logout = useCallback(
    async (reason: "manual" | "auto_lock" = "manual") => {
      if (!tauri) return;
      setPendingRecoveryCode(null);
      await api.authLogout(reason);
      await refresh();
    },
    [tauri, refresh],
  );

  const acknowledgeRecoveryCode = useCallback(() => setPendingRecoveryCode(null), []);

  // Never auto-lock while a recovery code is on screen waiting to be saved.
  useAutoLock(phase === "ready" && tauri && pendingRecoveryCode === null, logout);

  const value = useMemo(
    () => ({
      phase,
      user,
      users,
      error,
      refresh,
      login,
      bootstrap,
      recover,
      logout,
      pendingRecoveryCode,
      showRecoveryCode: setPendingRecoveryCode,
      acknowledgeRecoveryCode,
    }),
    [
      phase,
      user,
      users,
      error,
      refresh,
      login,
      bootstrap,
      recover,
      logout,
      pendingRecoveryCode,
      acknowledgeRecoveryCode,
    ],
  );
  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

/** Lock the screen after `security.auto_lock_minutes` of no pointer/keyboard activity. */
function useAutoLock(active: boolean, logout: (reason: "auto_lock") => Promise<void>) {
  const { settings } = useSettings();
  const minutes = Number(settings["security.auto_lock_minutes"] ?? "15");
  const lastActivity = useRef(0);

  useEffect(() => {
    if (!active || !Number.isFinite(minutes) || minutes <= 0) return;
    lastActivity.current = Date.now();
    const bump = () => {
      lastActivity.current = Date.now();
    };
    const events = ["pointerdown", "keydown", "wheel"] as const;
    events.forEach((ev) => window.addEventListener(ev, bump, { passive: true }));
    const timer = window.setInterval(() => {
      if (Date.now() - lastActivity.current >= minutes * 60_000) void logout("auto_lock");
    }, 10_000);
    return () => {
      events.forEach((ev) => window.removeEventListener(ev, bump));
      window.clearInterval(timer);
    };
  }, [active, minutes, logout]);
}

// eslint-disable-next-line react-refresh/only-export-components
export function useAuth(): AuthContextValue {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error("useAuth must be used inside <AuthProvider>");
  return ctx;
}

/** The signed-in user. Only use below the auth gate. */
// eslint-disable-next-line react-refresh/only-export-components
export function useUser(): SessionUser {
  const { user } = useAuth();
  if (!user) throw new Error("useUser called without a signed-in user");
  return user;
}
