import { StarFillIcon } from "@/design-system/icons";
import { dictionaries } from "@/i18n";
import { useAppStore } from "@/stores/appStore";
import type { ItemDto } from "@/types/phase1";

export interface RatingSourceItem {
  id: string;
  label: string;
  score: number;
  max?: number;
}

export interface RatingStripProps {
  item: ItemDto;
  extraRatings?: RatingSourceItem[];
  className?: string;
}

/**
 * Multi-source rating strip (Phase 4 UI/UX Spec §6.1).
 * Only renders sources with valid positive numeric scores (> 0); omits entirely when empty.
 */
export function RatingStrip({
  item,
  extraRatings,
  className = "",
}: RatingStripProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];

  const sources: RatingSourceItem[] = [];
  const seen = new Set<string>();

  if (extraRatings && extraRatings.length > 0) {
    for (const r of extraRatings) {
      if (Number.isFinite(r.score) && r.score > 0 && !seen.has(r.id)) {
        seen.add(r.id);
        sources.push(r);
      }
    }
  }

  // Primary community rating with best-effort provider attribution
  if (
    item.communityRating != null &&
    Number.isFinite(item.communityRating) &&
    item.communityRating > 0 &&
    !seen.has("primary")
  ) {
    const providerKeys = Object.keys(item.providerIds ?? {}).map((k) =>
      k.toLowerCase(),
    );
    let label = locale === "zh-Hans" ? "评分" : "Rating";
    if (providerKeys.includes("tmdb") && !seen.has("tmdb")) {
      label = "TMDB";
      seen.add("tmdb");
    } else if (providerKeys.includes("imdb") && !seen.has("imdb")) {
      label = "IMDb";
      seen.add("imdb");
    } else if (providerKeys.includes("douban") && !seen.has("douban")) {
      label = locale === "zh-Hans" ? "豆瓣" : "Douban";
      seen.add("douban");
    } else if (providerKeys.includes("bangumi") && !seen.has("bangumi")) {
      label = "Bangumi";
      seen.add("bangumi");
    }
    sources.push({
      id: "primary",
      label,
      score: item.communityRating,
    });
  }

  // Check for explicit provider ratings if embedded in providerIds (e.g. `tmdb_rating`)
  const providerScoreKeys: Array<[string, string]> = [
    ["tmdb_rating", "TMDB"],
    ["imdb_rating", "IMDb"],
    ["douban_rating", locale === "zh-Hans" ? "豆瓣" : "Douban"],
    ["bangumi_rating", "Bangumi"],
  ];
  for (const [key, label] of providerScoreKeys) {
    const raw = item.providerIds?.[key];
    if (!raw) continue;
    const num = Number.parseFloat(raw);
    const id = key.replace("_rating", "");
    if (Number.isFinite(num) && num > 0 && !seen.has(id)) {
      seen.add(id);
      sources.push({ id, label, score: num });
    }
  }

  if (sources.length === 0) return null;

  return (
    <div
      aria-label={t.detailExtra.ratings}
      data-testid="media-rating-strip"
      className={`flex flex-wrap items-center gap-2 ${className}`}
    >
      {sources.map((src) => (
        <span
          key={src.id}
          className="inline-flex h-[26px] items-center gap-1.5 rounded-[8px] border border-line bg-group/85 px-2.5 text-[12px] font-medium text-fg tabular-nums"
        >
          <span className="text-fg-muted">{src.label}</span>
          <StarFillIcon size={11} className="shrink-0 text-warning" />
          <span className="font-semibold">{src.score.toFixed(1)}</span>
        </span>
      ))}
    </div>
  );
}
