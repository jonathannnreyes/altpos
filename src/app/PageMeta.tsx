import { createContext, useContext, useEffect, useMemo, useState } from "react";
import type { ReactNode } from "react";

/** A keyboard hint shown in the status bar, e.g. { keys: "F12", label: "Charge" }. */
export interface Hint {
  keys: string;
  label: string;
}

interface PageMetaValue {
  hints: Hint[];
  setHints: (hints: Hint[]) => void;
}

const PageMetaContext = createContext<PageMetaValue | null>(null);

export function PageMetaProvider({ children }: { children: ReactNode }) {
  const [hints, setHints] = useState<Hint[]>([]);
  const value = useMemo(() => ({ hints, setHints }), [hints]);
  return <PageMetaContext.Provider value={value}>{children}</PageMetaContext.Provider>;
}

function usePageMetaContext(): PageMetaValue {
  const ctx = useContext(PageMetaContext);
  if (!ctx) throw new Error("PageMeta hooks must be used inside <PageMetaProvider>");
  return ctx;
}

// eslint-disable-next-line react-refresh/only-export-components
export function useStatusHints(): Hint[] {
  return usePageMetaContext().hints;
}

/** Register the current page's shortcut hints for the status bar. */
// eslint-disable-next-line react-refresh/only-export-components
export function usePageHints(hints: Hint[]): void {
  const { setHints } = usePageMetaContext();
  const key = JSON.stringify(hints);
  useEffect(() => {
    setHints(JSON.parse(key) as Hint[]);
    return () => setHints([]);
  }, [key, setHints]);
}
