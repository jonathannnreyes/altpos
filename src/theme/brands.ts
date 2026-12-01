import palettes from "./palettes.json";

export type BrandId = keyof typeof palettes.brands;
export type ScaleStep = keyof (typeof palettes.brands)["emerald"]["scale"];

export const BRANDS = palettes.brands;
export const BRAND_IDS = Object.keys(palettes.brands) as BrandId[];
export const DEFAULT_BRAND: BrandId = "shop";

const STORAGE_KEY = "altpos.brand";

export function isBrandId(value: unknown): value is BrandId {
  return typeof value === "string" && value in palettes.brands;
}

/** Write the brand scale onto :root so every semantic token picks it up. */
export function applyBrand(id: BrandId): void {
  const root = document.documentElement;
  const scale = palettes.brands[id].scale;
  for (const [step, hex] of Object.entries(scale)) {
    root.style.setProperty(`--brand-${step}`, hex);
  }
  root.dataset.brand = id;
  localStorage.setItem(STORAGE_KEY, id);
}

/** Cached brand for first paint (before settings arrive from Rust). */
export function cachedBrand(): BrandId {
  const v = localStorage.getItem(STORAGE_KEY);
  return isBrandId(v) ? v : DEFAULT_BRAND;
}
