import { useEffect } from "react";
import type { RefObject } from "react";

function isTextEntry(el: Element | null): boolean {
  if (!(el instanceof HTMLElement)) return false;
  if (el.isContentEditable) return true;
  if (el.tagName === "TEXTAREA" || el.tagName === "SELECT") return true;
  if (el.tagName !== "INPUT") return false;
  const type = (el as HTMLInputElement).type;
  return !["button", "checkbox", "radio", "submit", "reset", "range", "color"].includes(type);
}

/**
 * Keeps the barcode input focused so USB/HID scanners (which "type" the code
 * followed by Enter) always land in it. After any click or blur, focus returns
 * to the scanner input unless the user moved into another text field or a
 * dialog is open.
 */
export function useScannerFocus(ref: RefObject<HTMLInputElement | null>, enabled = true) {
  useEffect(() => {
    if (!enabled) return;
    ref.current?.focus();

    let timer = 0;
    const reclaim = () => {
      window.clearTimeout(timer);
      // Defer so the browser finishes moving focus / handling the click first.
      timer = window.setTimeout(() => {
        const dialogOpen = document.querySelector('[role="dialog"], [role="alertdialog"]');
        if (dialogOpen || isTextEntry(document.activeElement)) return;
        ref.current?.focus({ preventScroll: true });
      }, 0);
    };

    document.addEventListener("focusout", reclaim);
    document.addEventListener("pointerup", reclaim);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener("focusout", reclaim);
      document.removeEventListener("pointerup", reclaim);
    };
  }, [ref, enabled]);
}
