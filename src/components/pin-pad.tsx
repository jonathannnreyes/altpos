import { Delete } from "lucide-react";
import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";

import { cn } from "@/lib/utils";

export const PIN_MAX = 6;
export const PIN_MIN = 4;

interface PinDotsProps {
  length: number;
  error?: boolean;
}

/** Masked PIN display: filled dots for entered digits, at least 4 slots. */
export function PinDots({ length, error }: PinDotsProps) {
  const slots = Math.max(PIN_MIN, Math.min(PIN_MAX, length + (length < PIN_MAX ? 1 : 0)));
  return (
    <div
      className={cn("flex h-6 items-center justify-center gap-3", error && "animate-shake")}
      aria-live="polite"
      aria-label={`${length} digits entered`}
    >
      {Array.from({ length: slots }, (_, i) => (
        <span
          key={i}
          className={cn(
            "size-3.5 rounded-full border-2 transition-colors duration-150",
            i < length
              ? error
                ? "border-danger bg-danger"
                : "border-primary bg-primary"
              : "border-input bg-transparent",
          )}
        />
      ))}
    </div>
  );
}

interface PinPadProps {
  value: string;
  onChange: (value: string) => void;
  /** Receives the entered PIN — use it rather than parent state, which may lag a render. */
  onSubmit: (value: string) => void;
  onCancel?: () => void;
  disabled?: boolean;
  submitLabel: string;
  /** Listen to the physical keyboard (digits, Backspace, Enter, Esc). */
  captureKeyboard?: boolean;
}

export function PinPad({
  value,
  onChange,
  onSubmit,
  onCancel,
  disabled,
  submitLabel,
  captureKeyboard = true,
}: PinPadProps) {
  const { t } = useTranslation();
  // Keep latest values for the keyboard listener without re-subscribing.
  const latest = useRef({ value, onChange, onSubmit, onCancel, disabled });
  useEffect(() => {
    latest.current = { value, onChange, onSubmit, onCancel, disabled };
  });

  const press = (digit: string) => {
    if (!disabled && value.length < PIN_MAX) onChange(value + digit);
  };
  const back = () => {
    if (!disabled) onChange(value.slice(0, -1));
  };
  const canSubmit = !disabled && value.length >= PIN_MIN;

  useEffect(() => {
    if (!captureKeyboard) return;
    const onKey = (e: KeyboardEvent) => {
      const s = latest.current;
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      // Keys can arrive faster than React re-renders (fast typists, USB
      // keypads), so track the value in the ref synchronously.
      const update = (next: string) => {
        latest.current = { ...s, value: next };
        s.onChange(next);
      };
      if (/^\d$/.test(e.key)) {
        e.preventDefault();
        if (!s.disabled && s.value.length < PIN_MAX) update(s.value + e.key);
      } else if (e.key === "Backspace") {
        e.preventDefault();
        if (!s.disabled) update(s.value.slice(0, -1));
      } else if (e.key === "Enter") {
        e.preventDefault();
        if (!s.disabled && s.value.length >= PIN_MIN) s.onSubmit(s.value);
      } else if (e.key === "Escape" && s.onCancel) {
        e.preventDefault();
        s.onCancel();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [captureKeyboard]);

  const key =
    "flex h-14 tall:h-16 items-center justify-center rounded-xl border border-border bg-surface text-2xl font-semibold shadow-xs transition-[background-color,transform] duration-150 select-none hover:bg-muted active:scale-[0.96] disabled:opacity-50";

  return (
    <div className="flex w-full max-w-xs flex-col gap-3">
      <div className="grid grid-cols-3 gap-2.5">
        {["1", "2", "3", "4", "5", "6", "7", "8", "9"].map((d) => (
          <button
            key={d}
            type="button"
            className={key}
            onClick={() => press(d)}
            disabled={disabled}
          >
            {d}
          </button>
        ))}
        <button
          type="button"
          className={cn(key, "text-sm font-medium text-muted-foreground")}
          onClick={() => onChange("")}
          disabled={disabled || value.length === 0}
        >
          {t("pin.clear")}
        </button>
        <button type="button" className={key} onClick={() => press("0")} disabled={disabled}>
          0
        </button>
        <button
          type="button"
          className={cn(key, "text-muted-foreground")}
          onClick={back}
          disabled={disabled || value.length === 0}
          aria-label={t("pin.backspace")}
        >
          <Delete className="size-6" />
        </button>
      </div>
      <button
        type="button"
        onClick={() => onSubmit(value)}
        disabled={!canSubmit}
        className="h-touch-lg rounded-xl bg-primary text-base font-semibold text-primary-foreground shadow-sm transition-[background-color,transform] duration-150 hover:bg-primary-hover active:scale-[0.98] disabled:opacity-50"
      >
        {submitLabel}
      </button>
    </div>
  );
}
