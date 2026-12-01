import { useEffect, useRef } from "react";

/**
 * Key combo syntax: "F12", "Escape", "Enter", "+", "-", "alt+1", "ctrl+shift+k".
 * Modifiers: ctrl, alt, shift, meta. Keys are matched case-insensitively on
 * `KeyboardEvent.key`.
 */
export type HotkeyMap = Record<string, (e: KeyboardEvent) => void>;

interface Options {
  enabled?: boolean;
  /** Fire even when focus is in an input (default true for F-keys, Escape, Enter). */
  allowInInputs?: boolean;
}

const ALWAYS_IN_INPUTS = /^(f\d{1,2}|escape|enter)$/;

function normalize(e: KeyboardEvent): string {
  const parts: string[] = [];
  if (e.ctrlKey) parts.push("ctrl");
  if (e.altKey) parts.push("alt");
  if (e.shiftKey && e.key.length > 1) parts.push("shift"); // "+" already implies shift
  if (e.metaKey) parts.push("meta");
  // With Alt held, e.key may be a symbol on some layouts; fall back to the physical digit.
  const key = e.altKey && /^Digit\d$/.test(e.code) ? e.code.slice(5) : e.key;
  parts.push(key.toLowerCase());
  return parts.join("+");
}

function isTypingTarget(el: EventTarget | null): boolean {
  if (!(el instanceof HTMLElement)) return false;
  return el.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName);
}

export function useHotkeys(map: HotkeyMap, { enabled = true, allowInInputs }: Options = {}) {
  const mapRef = useRef(map);
  useEffect(() => {
    mapRef.current = map;
  });

  useEffect(() => {
    if (!enabled) return;
    const onKeyDown = (e: KeyboardEvent) => {
      const combo = normalize(e);
      const handler = Object.entries(mapRef.current).find(([k]) => k.toLowerCase() === combo)?.[1];
      if (!handler) return;
      const lastKey = combo.split("+").pop() ?? "";
      const inInput = isTypingTarget(e.target);
      if (inInput && !(allowInInputs ?? ALWAYS_IN_INPUTS.test(lastKey))) return;
      e.preventDefault();
      handler(e);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [enabled, allowInInputs]);
}
