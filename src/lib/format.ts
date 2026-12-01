/**
 * DISPLAY-ONLY formatting. Amounts arrive from Rust as integer centavos; the
 * frontend never does money arithmetic — it only renders what Rust computed.
 */
const pesoFormatter = new Intl.NumberFormat("en-PH", {
  style: "currency",
  currency: "PHP",
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});

export function formatPeso(centavos: number): string {
  // Integer centavos -> pesos for display. Exact for |centavos| < 2^53.
  return pesoFormatter.format(centavos / 100);
}

const dateTimeFormatter = new Intl.DateTimeFormat("en-PH", {
  dateStyle: "medium",
  timeStyle: "short",
  timeZone: "Asia/Manila",
});

export function formatDateTime(iso: string): string {
  return dateTimeFormatter.format(new Date(iso));
}

/** Milli-units -> "1.5", "12", "0.25" (display only). */
export function formatQty(milli: number): string {
  const sign = milli < 0 ? "-" : "";
  const abs = Math.abs(milli);
  const whole = Math.trunc(abs / 1000);
  const frac = abs % 1000;
  if (frac === 0) return sign + whole.toLocaleString("en-PH");
  return `${sign}${whole.toLocaleString("en-PH")}.${String(frac).padStart(3, "0").replace(/0+$/, "")}`;
}

/** Basis points -> "15.3%" (display only). */
export function formatBp(bp: number): string {
  return `${(bp / 100).toFixed(1)}%`;
}

/** Centavos -> "45.50" for pre-filling an amount input (Rust re-parses it). */
export function centavosToInput(centavos: number): string {
  const abs = Math.abs(centavos);
  return `${centavos < 0 ? "-" : ""}${Math.trunc(abs / 100)}.${String(abs % 100).padStart(2, "0")}`;
}

/** Milli-units -> "2.5" for pre-filling a quantity input. */
export function milliToInput(milli: number): string {
  return formatQty(milli).replace(/,/g, "");
}
