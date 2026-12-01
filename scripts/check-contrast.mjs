// WCAG 2.1 contrast check for every brand preset and fixed semantic token pair.
// Usage: npm run check:contrast   (exits 1 if any pair fails)
import { readFileSync } from "node:fs";

const palettes = JSON.parse(
  readFileSync(new URL("../src/theme/palettes.json", import.meta.url), "utf8"),
);

const channel = (c) => {
  const s = c / 255;
  return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
};
const luminance = (hex) => {
  const n = parseInt(hex.slice(1), 16);
  const [r, g, b] = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map(channel);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const ratio = (a, b) => {
  const [l1, l2] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (l1 + 0.05) / (l2 + 0.05);
};
const resolve = (ref, scale) => (ref.startsWith("brand.") ? scale[ref.slice(6)] : ref);

let failures = 0;
const check = (label, pair, scale = {}) => {
  const fg = resolve(pair.fg, scale);
  const bg = resolve(pair.bg, scale);
  const r = ratio(fg, bg);
  const ok = r >= pair.min;
  if (!ok) failures++;
  console.log(
    `${ok ? "PASS" : "FAIL"}  ${r.toFixed(2).padStart(5)}:1 (min ${pair.min})  ${label} — ${pair.name}`,
  );
};

for (const [id, brand] of Object.entries(palettes.brands)) {
  for (const mode of ["light", "dark"]) {
    for (const pair of palettes.contrastPairs[mode]) check(`${id}/${mode}`, pair, brand.scale);
  }
}
for (const pair of palettes.contrastPairs.fixed) check("semantic", pair);

console.log(
  failures ? `\n${failures} contrast check(s) failed.` : "\nAll contrast checks passed (WCAG AA).",
);
process.exit(failures ? 1 : 0);
