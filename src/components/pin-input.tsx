import type { InputHTMLAttributes } from "react";

import { Input } from "./ui/field";

/** Masked numeric PIN text field (for forms; the PinPad is for touch entry). */
export function PinInput(
  props: Omit<InputHTMLAttributes<HTMLInputElement>, "type" | "onChange"> & {
    onValueChange: (v: string) => void;
  },
) {
  const { onValueChange, className, ...rest } = props;
  return (
    <Input
      type="password"
      inputMode="numeric"
      autoComplete="off"
      maxLength={6}
      className={["font-mono tracking-[0.4em]", className].filter(Boolean).join(" ")}
      onChange={(e) => onValueChange(e.target.value.replace(/\D/g, "").slice(0, 6))}
      {...rest}
    />
  );
}
