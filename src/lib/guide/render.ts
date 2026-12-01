// Renders the user guide (docs/user-guide/*.md) to HTML. Shared by the in-app
// Help screen and scripts/build-guide-pdf.ts, so this file must not use the
// "@/" alias or anything browser- or Node-specific.
//
// The guide is our own bundled Markdown, not user input, so the HTML is trusted.

import { Marked, Renderer } from "marked";
import type { Tokens } from "marked";

export interface GuideChapter {
  /** File name without ".md"; "index" for README.md. */
  slug: string;
  title: string;
  html: string;
}

export interface RenderOptions {
  /** href for a link to another chapter, optionally to a section in it. */
  chapterHref: (chapter: string, section?: string) => string;
  /** src for an image path written in the Markdown, e.g. "images/x.svg". */
  imageSrc: (path: string) => string;
  /** Element id for a heading; default "<chapter>--<section>". */
  headingId?: (chapter: string, section: string) => string;
}

/** "index" (README) first, then the numbered chapters in order. */
export function compareChapters(a: GuideChapter, b: GuideChapter): number {
  if (a.slug === b.slug) return 0;
  if (a.slug === "index") return -1;
  if (b.slug === "index") return 1;
  return a.slug.localeCompare(b.slug);
}

export const defaultHeadingId = (chapter: string, section: string) => `${chapter}--${section}`;

/** "README.md" -> "index", "03-checkout.md" -> "03-checkout". */
export function chapterSlug(fileName: string): string {
  const base = fileName.replace(/^.*[\\/]/, "").replace(/\.md$/i, "");
  return base.toLowerCase() === "readme" ? "index" : base;
}

/** GitHub-style heading anchor, so links work on GitHub and here alike. */
export function slugify(text: string): string {
  return text
    .toLowerCase()
    .replace(/<[^>]*>/g, "")
    .replace(/[^\p{L}\p{N}\s_-]/gu, "")
    .trim()
    .replace(/\s/g, "-");
}

function escapeHtml(s: string): string {
  return s
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/** Plain heading text, without Markdown emphasis or code marks. */
function plainText(tokens: Tokens.Generic[] | undefined, fallback: string): string {
  if (!tokens) return fallback;
  return tokens
    .map((t) =>
      "tokens" in t && t.tokens
        ? plainText(t.tokens, "")
        : ((t.text as string | undefined) ?? t.raw),
    )
    .join("");
}

export function renderChapter(
  fileName: string,
  markdown: string,
  options: RenderOptions,
): GuideChapter {
  const slug = chapterSlug(fileName);
  const headingId = options.headingId ?? defaultHeadingId;
  let title = slug;
  const marked = new Marked({ gfm: true });

  marked.use({
    renderer: {
      heading({ tokens, depth, text }) {
        const plain = plainText(tokens, text);
        if (depth === 1) title = plain;
        const id = depth === 1 ? headingId(slug, "") : headingId(slug, slugify(plain));
        return `<h${depth} id="${escapeHtml(id)}">${this.parser.parseInline(tokens)}</h${depth}>\n`;
      },
      link({ href, tokens }) {
        const inner = this.parser.parseInline(tokens);
        const [path = "", section] = href.split("#");
        if (!path && section) {
          return `<a href="${escapeHtml(options.chapterHref(slug, section))}">${inner}</a>`;
        }
        // Another chapter of the guide: same folder, plain "*.md" name.
        if (/^[\w-]+\.md$/i.test(path)) {
          return `<a href="${escapeHtml(options.chapterHref(chapterSlug(path), section))}">${inner}</a>`;
        }
        // Anything else (the handover pack, the web) isn't part of the guide.
        return `<span class="guide-ref">${inner}</span>`;
      },
      image({ href, text }) {
        return `<img src="${escapeHtml(options.imageSrc(href))}" alt="${escapeHtml(text)}" />`;
      },
      table(token) {
        // Wrap so wide tables scroll instead of squeezing the page.
        const html = Renderer.prototype.table.call(this, token) as string;
        return `<div class="guide-table">${html}</div>`;
      },
    },
  });

  const html = marked.parse(markdown, { async: false });
  return { slug, title, html };
}

export interface BookOptions {
  title: string;
  /** Shown under the title on the cover, e.g. "Version 0.1.0 · November 2026". */
  subtitle: string;
  css: string;
  imageSrc: (path: string) => string;
  /** Start with a title page (default true). Off when printing one chapter. */
  cover?: boolean;
}

/**
 * The whole guide as one printable HTML document: a cover, then each chapter on
 * a new page. Links between chapters become links inside the document.
 */
export function renderBook(
  files: { file: string; markdown: string }[],
  { title, subtitle, css, imageSrc, cover = true }: BookOptions,
): string {
  const chapterHref = (chapter: string, section?: string) =>
    `#${defaultHeadingId(chapter, section ?? "")}`;
  const chapters = files
    .map(({ file, markdown }) => renderChapter(file, markdown, { chapterHref, imageSrc }))
    .sort(compareChapters);
  const body = chapters
    // The cover carries the guide title, so drop the contents page's own heading.
    .map((c) =>
      cover && c.slug === "index" ? c.html.replace(/^<h1[^>]*>.*?<\/h1>\n?/, "") : c.html,
    )
    .map((html) => `<section class="guide-chapter">${html}</section>`)
    .join("\n");
  const docTitle = cover ? title : (chapters[0]?.title ?? title);
  const coverHtml = cover
    ? `<section class="guide-cover"><h1>${escapeHtml(title)}</h1><p>${escapeHtml(subtitle)}</p></section>`
    : "";
  return `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>${escapeHtml(docTitle)}</title>
<style>
@page { size: A4; margin: 16mm 15mm; }
html { -webkit-print-color-adjust: exact; print-color-adjust: exact; }
body { margin: 0; font-family: "Segoe UI", Inter, system-ui, sans-serif; }
${css}
</style></head>
<body><main class="guide-prose guide-book">
${coverHtml}
${body}
</main></body></html>`;
}
