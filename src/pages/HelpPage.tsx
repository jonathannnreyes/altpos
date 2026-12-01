import { BookOpen, ChevronLeft, ChevronRight, Printer, Search } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, NavLink, useParams, useSearchParams } from "react-router-dom";

import { useSettings } from "@/app/SettingsProvider";
import { Button } from "@/components/ui/button";
import { EmptyState } from "@/components/ui/empty-state";
import { Input } from "@/components/ui/field";
import { GUIDE_CHAPTERS, chapterText, findChapter, printGuide } from "@/lib/guide/chapters";
import { defaultHeadingId } from "@/lib/guide/render";
import { cn } from "@/lib/utils";

import "@/lib/guide/guide.css";

const SEARCH_TEXT = new Map(GUIDE_CHAPTERS.map((c) => [c.slug, chapterText(c)]));

const chapterPath = (slug: string) => (slug === "index" ? "/help" : `/help/${slug}`);

export function HelpPage() {
  const { t } = useTranslation();
  const { info } = useSettings();
  const { chapter: slug } = useParams();
  const [params] = useSearchParams();
  const section = params.get("section") ?? undefined;
  const [query, setQuery] = useState("");
  const articleRef = useRef<HTMLDivElement>(null);

  const chapter = findChapter(slug);
  const index = chapter ? GUIDE_CHAPTERS.indexOf(chapter) : -1;
  const prev = index > 0 ? GUIDE_CHAPTERS[index - 1] : undefined;
  const next = index >= 0 ? GUIDE_CHAPTERS[index + 1] : undefined;

  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const visible = GUIDE_CHAPTERS.filter((c) => {
    const text = SEARCH_TEXT.get(c.slug) ?? "";
    return words.every((w) => text.includes(w) || c.title.toLowerCase().includes(w));
  });

  // Jump to the linked section, or to the top of a newly opened chapter.
  useEffect(() => {
    const box = articleRef.current;
    if (!box || !chapter) return;
    const target = section
      ? document.getElementById(defaultHeadingId(chapter.slug, section))
      : null;
    if (target) target.scrollIntoView({ block: "start" });
    else box.scrollTo({ top: 0 });
  }, [chapter, section]);

  const subtitle = t("help.printSubtitle", {
    version: info?.version ?? "",
    date: new Intl.DateTimeFormat("en-PH", { dateStyle: "long", timeZone: "Asia/Manila" }).format(
      new Date(),
    ),
  });

  return (
    <div className="flex h-full min-h-0">
      <aside
        aria-label={t("help.chapters")}
        className="flex w-72 shrink-0 flex-col border-r border-border bg-surface"
      >
        <div className="border-b border-border p-3">
          <label className="relative block">
            <span className="sr-only">{t("help.search")}</span>
            <Search
              className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
              aria-hidden="true"
            />
            <Input
              type="search"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t("help.search")}
              className="pl-9"
            />
          </label>
        </div>
        <nav className="min-h-0 flex-1 overflow-auto p-2">
          {visible.length === 0 ? (
            <p className="px-3 py-4 text-sm text-muted-foreground">{t("help.noMatches")}</p>
          ) : (
            <ul className="flex flex-col gap-0.5">
              {visible.map((c) => (
                <li key={c.slug}>
                  <NavLink
                    to={chapterPath(c.slug)}
                    end
                    className={({ isActive }) =>
                      cn(
                        "block rounded-lg px-3 py-2 text-sm transition-colors",
                        isActive
                          ? "bg-brand-soft font-medium text-brand-soft-foreground"
                          : "text-foreground hover:bg-muted",
                      )
                    }
                  >
                    {c.slug === "index" ? t("help.contents") : c.title}
                  </NavLink>
                </li>
              ))}
            </ul>
          )}
        </nav>
        <div className="flex flex-col gap-2 border-t border-border p-3">
          <Button
            variant="secondary"
            disabled={!chapter}
            onClick={() => chapter && printGuide(subtitle, chapter.slug)}
          >
            <Printer /> {t("help.printChapter")}
          </Button>
          <Button variant="secondary" onClick={() => printGuide(subtitle)}>
            <BookOpen /> {t("help.printGuide")}
          </Button>
        </div>
      </aside>

      <div ref={articleRef} className="min-w-0 flex-1 overflow-auto">
        {chapter ? (
          <div className="px-8 py-6">
            <article
              className="guide-prose"
              // Bundled, trusted Markdown from docs/user-guide (see lib/guide/render.ts).
              dangerouslySetInnerHTML={{ __html: chapter.html }}
            />
            <nav
              aria-label={t("help.pager")}
              className="mt-10 flex max-w-[78ch] justify-between gap-4 border-t border-border pt-4"
            >
              {prev ? (
                <Button asChild variant="ghost">
                  <Link to={chapterPath(prev.slug)}>
                    <ChevronLeft /> {prev.slug === "index" ? t("help.contents") : prev.title}
                  </Link>
                </Button>
              ) : (
                <span />
              )}
              {next && (
                <Button asChild variant="ghost">
                  <Link to={chapterPath(next.slug)}>
                    {next.title} <ChevronRight />
                  </Link>
                </Button>
              )}
            </nav>
          </div>
        ) : (
          <EmptyState
            icon={BookOpen}
            title={t("help.notFound")}
            action={
              <Button asChild variant="secondary">
                <Link to="/help">{t("help.contents")}</Link>
              </Button>
            }
          />
        )}
      </div>
    </div>
  );
}
