import { Component } from "react";
import type { ErrorInfo, ReactNode } from "react";

interface State {
  error: Error | null;
}

/**
 * Last line of defence: a render crash must never leave the counter on a
 * blank window. Shows the error and a reload button. Data is safe: everything
 * posted lives in SQLite, and the reload simply asks the cashier to sign in.
 *
 * Plain strings (no i18n) on purpose: i18n itself might be what failed.
 */
export class ErrorBoundary extends Component<{ children: ReactNode }, State> {
  override state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  override componentDidCatch(error: Error, info: ErrorInfo): void {
    console.error("AltPOS UI crashed:", error, info.componentStack);
  }

  override render(): ReactNode {
    const { error } = this.state;
    if (!error) return this.props.children;
    return (
      <div className="flex h-full items-center justify-center bg-background p-6">
        <div className="flex max-w-md flex-col items-center gap-4 rounded-2xl border border-border bg-surface p-8 text-center shadow-md">
          <p className="text-lg font-semibold">AltPOS hit an unexpected error</p>
          <p className="text-sm text-muted-foreground">
            No sales data was lost. Reload to continue — you’ll need to sign in again.
          </p>
          <pre className="selectable max-h-32 w-full overflow-auto rounded-lg bg-muted p-3 text-left text-xs text-muted-foreground">
            {error.message}
          </pre>
          <button
            type="button"
            onClick={() => window.location.reload()}
            className="h-touch-lg w-full rounded-xl bg-primary font-semibold text-primary-foreground hover:bg-primary-hover"
          >
            Reload AltPOS
          </button>
        </div>
      </div>
    );
  }
}
