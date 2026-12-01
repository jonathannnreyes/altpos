// The user guide, bundled into the app at build time from docs/user-guide.

import { printHtml } from "@/lib/print";

import guideCss from "./guide.css?raw";
import { chapterSlug, compareChapters, renderBook, renderChapter } from "./render";
import type { GuideChapter } from "./render";

const sources = import.meta.glob<string>("../../../docs/user-guide/*.md", {
  query: "?raw",
  import: "default",
  eager: true,
});

const images = import.meta.glob<string>("../../../docs/user-guide/images/*", {
  query: "?url",
  import: "default",
  eager: true,
});

function imageSrc(path: string): string {
  const name = path.replace(/^.*\//, "");
  const hit = Object.entries(images).find(([file]) => file.endsWith(`/images/${name}`));
  return hit?.[1] ?? "";
}

/** Route for a chapter, with the section passed as a query (hash routing owns "#"). */
export function guideHref(chapter: string, section?: string): string {
  const base = chapter === "index" ? "#/help" : `#/help/${chapter}`;
  return section ? `${base}?section=${encodeURIComponent(section)}` : base;
}

export const GUIDE_CHAPTERS: GuideChapter[] = Object.entries(sources)
  .map(([file, md]) => renderChapter(file, md, { chapterHref: guideHref, imageSrc }))
  .sort(compareChapters);

export function findChapter(slug: string | undefined): GuideChapter | undefined {
  return GUIDE_CHAPTERS.find((c) => c.slug === (slug ?? "index"));
}

/** Words of a chapter, lower-cased, for search. */
export function chapterText(chapter: GuideChapter): string {
  return chapter.html
    .replace(/<[^>]+>/g, " ")
    .replace(/&[a-z]+;|&#\d+;/g, " ")
    .replace(/\s+/g, " ")
    .toLowerCase();
}

/** Opens the print dialog for the whole guide, or for one chapter. */
export function printGuide(subtitle: string, only?: string) {
  const files = Object.entries(sources)
    .filter(([file]) => !only || chapterSlug(file) === only)
    .map(([file, markdown]) => ({ file, markdown }));
  printHtml(
    renderBook(files, {
      title: "AltPOS user guide",
      subtitle,
      css: guideCss,
      imageSrc,
      cover: !only,
    }),
  );
}
