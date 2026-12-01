/**
 * Parse a typed quantity ("2", "0.25", "1.5") into integer milli-units using
 * string arithmetic only (no floating point). Returns null if invalid.
 */
export function parseQtyMilli(input: string, allowFraction: boolean): number | null {
  const s = input.trim();
  const m = /^(\d{1,5})(?:\.(\d{1,3}))?$/.exec(s) ?? /^()\.(\d{1,3})$/.exec(s);
  if (!m) return null;
  const whole = m[1] ? Number(m[1]) : 0;
  const frac = m[2] ? Number(m[2].padEnd(3, "0")) : 0;
  if (!allowFraction && frac !== 0) return null;
  const milli = whole * 1000 + frac;
  return milli > 0 ? milli : null;
}
