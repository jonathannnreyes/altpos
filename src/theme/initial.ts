export type ThemeMode = "light" | "dark" | "system";

export const THEME_STORAGE_KEY = "altpos.theme";

export function readMode(): ThemeMode {
  const v = localStorage.getItem(THEME_STORAGE_KEY);
  return v === "light" || v === "dark" || v === "system" ? v : "system";
}

export const systemDark = (): boolean => window.matchMedia("(prefers-color-scheme: dark)").matches;

/** Apply synchronously before first render to avoid a theme flash. */
export function applyInitialTheme(): void {
  const mode = readMode();
  const dark = mode === "dark" || (mode === "system" && systemDark());
  document.documentElement.classList.toggle("dark", dark);
}
