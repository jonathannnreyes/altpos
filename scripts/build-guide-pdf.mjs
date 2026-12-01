// Builds the printable user guide: docs/user-guide/AltPOS-User-Guide.pdf
// Usage: npm run guide:pdf
//
// Renders the Markdown with the same code as the in-app Help screen
// (src/lib/guide/render.ts, loaded through Node's TypeScript support), checks
// that every link inside the guide points at a real section, then prints the
// page to PDF with Microsoft Edge (or Chrome) in headless mode.
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { renderBook } from "../src/lib/guide/render.ts";

const root = fileURLToPath(new URL("..", import.meta.url));
const guideDir = join(root, "docs", "user-guide");
const output = join(guideDir, "AltPOS-User-Guide.pdf");
const version = JSON.parse(readFileSync(join(root, "package.json"), "utf8")).version;

const files = readdirSync(guideDir)
  .filter((f) => f.endsWith(".md"))
  .map((file) => ({ file, markdown: readFileSync(join(guideDir, file), "utf8") }));

// Inline the diagrams so the HTML stands alone.
const imageSrc = (path) => {
  const file = join(guideDir, path);
  if (!existsSync(file)) throw new Error(`Missing image: ${path}`);
  const mime = path.endsWith(".svg") ? "image/svg+xml" : "image/png";
  return `data:${mime};base64,${readFileSync(file).toString("base64")}`;
};

const date = new Intl.DateTimeFormat("en-PH", {
  dateStyle: "long",
  timeZone: "Asia/Manila",
}).format(new Date());
const html = renderBook(files, {
  title: "AltPOS user guide",
  subtitle: `Version ${version} · ${date}`,
  css: readFileSync(join(root, "src", "lib", "guide", "guide.css"), "utf8"),
  imageSrc,
});

// Every in-document link must land on a heading.
const ids = new Set([...html.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]));
const broken = [...html.matchAll(/href="#([^"]+)"/g)].map((m) => m[1]).filter((id) => !ids.has(id));
if (broken.length > 0) {
  console.error(`Broken guide links:\n  ${[...new Set(broken)].join("\n  ")}`);
  process.exit(1);
}

const browser = [
  process.env.GUIDE_BROWSER,
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
  "C:/Program Files/Google/Chrome/Application/chrome.exe",
].find((p) => p && existsSync(p));
if (!browser) {
  console.error("Microsoft Edge or Chrome is needed. Set GUIDE_BROWSER to its .exe path.");
  process.exit(1);
}

const work = mkdtempSync(join(tmpdir(), "altpos-guide-"));
try {
  const page = join(work, "guide.html");
  writeFileSync(page, html);
  execFileSync(
    browser,
    [
      "--headless=new",
      "--disable-gpu",
      "--no-first-run",
      "--no-default-browser-check",
      `--user-data-dir=${join(work, "profile")}`,
      "--no-pdf-header-footer",
      `--print-to-pdf=${output}`,
      pathToFileURL(page).href,
    ],
    { stdio: "ignore", timeout: 120_000 },
  );
} finally {
  rmSync(work, { recursive: true, force: true });
}

if (!existsSync(output)) {
  console.error("The browser didn't produce a PDF.");
  process.exit(1);
}
console.log(`Wrote ${output} (${files.length} chapters, ${ids.size} sections).`);
