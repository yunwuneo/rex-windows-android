import type { Locale } from "@/i18n";
import {
  computeProgressPercent,
  deriveSourceBadges,
  formatDuration,
  formatRemaining,
  formatWatchedPosition,
} from "@/lib/format";
import { buildExtImgUrl } from "@/lib/rexImg";
import type { ItemDto, PersonDto } from "@/types/phase1";
import type {
  BoardItem,
  BoardItemMediaKind,
  BoardSectionSource,
  BoardSectionWireSource,
  BoardWidgetStyle,
  DrivembyBoardPreset,
  SubscriptionDto,
} from "@/types/phase4";
import type { RexMediaItem } from "@/types/rexscript";

const importedDrivembyPresets = {
  drivemby_resume: "resume",
  drivemby_next_up: "nextUp",
  drivemby_latest: "latest",
  drivemby_items: "items",
  drivemby_watchlist: "watchlist",
  drivemby_favorites: "favorites",
} as const;

type ResolvedBoardSource = Exclude<BoardSectionSource, { kind: "drivemby" }>
  | (Omit<Extract<BoardSectionSource, { kind: "drivemby" }>, "preset"> & {
      preset: DrivembyBoardPreset | "items";
    });

export function resolveBoardSource(source: BoardSectionWireSource): ResolvedBoardSource {
  switch (source.kind) {
    case "rexscript_module":
      return { ...source, kind: "rexscript" };
    case "drivemby_resume":
    case "drivemby_next_up":
    case "drivemby_latest":
    case "drivemby_items":
    case "drivemby_watchlist":
    case "drivemby_favorites": {
      const { params } = source;
      const sortOrder = params?.sortOrder;
      return {
        kind: "drivemby",
        catalogId: source.catalogId,
        preset: importedDrivembyPresets[source.kind],
        viewId: "parentId" in source ? source.parentId : undefined,
        genres: params?.genres?.split(",").map((genre) => genre.trim()).filter(Boolean),
        sortBy: params?.sortBy?.split(",").map((field) => field.trim()).filter(Boolean),
        sortOrder: sortOrder === "Ascending" || sortOrder === "Descending" ? sortOrder : undefined,
      };
    }
    default:
      return source;
  }
}

// ============================================================================
// Variant Metadata for all 13 BoardWidgetStyle renderers (Spec §3.1)
// ============================================================================

export interface StyleVariantOption {
  value: string;
  labelKey:
    | "single"
    | "carousel"
    | "grid2x1"
    | "grid2x2"
    | "grid3x2"
    | "grid4x4"
    | "grid4x2"
    | "portrait"
    | "wide"
    | "grid3x3"
    | "col1"
    | "col2"
    | "standard"
    | "large";
}

export const BOARD_STYLE_VARIANTS: Record<
  BoardWidgetStyle,
  { defaultVariant?: string; options: StyleVariantOption[] }
> = {
  banner: {
    defaultVariant: "carousel",
    options: [
      { value: "carousel", labelKey: "carousel" },
      { value: "single", labelKey: "single" },
    ],
  },
  stack: {
    defaultVariant: "2x2",
    options: [
      { value: "2x1", labelKey: "grid2x1" },
      { value: "2x2", labelKey: "grid2x2" },
      { value: "3x2", labelKey: "grid3x2" },
      { value: "4x4", labelKey: "grid4x4" },
    ],
  },
  stackEditorial: {
    defaultVariant: undefined,
    options: [],
  },
  posterCollage: {
    defaultVariant: "4x4",
    options: [
      { value: "4x4", labelKey: "grid4x4" },
      { value: "4x2", labelKey: "grid4x2" },
    ],
  },
  cover: {
    defaultVariant: "portrait",
    options: [
      { value: "portrait", labelKey: "portrait" },
      { value: "wide", labelKey: "wide" },
    ],
  },
  list: {
    defaultVariant: "3x3",
    options: [
      { value: "3x3", labelKey: "grid3x3" },
      { value: "4x4", labelKey: "grid4x4" },
    ],
  },
  listCompact: {
    defaultVariant: "1col",
    options: [
      { value: "1col", labelKey: "col1" },
      { value: "2col", labelKey: "col2" },
    ],
  },
  posterWall: {
    defaultVariant: undefined,
    options: [],
  },
  backdropFeature: {
    defaultVariant: undefined,
    options: [],
  },
  fullWidthBackdrop: {
    defaultVariant: undefined,
    options: [],
  },
  fullWidthPoster: {
    defaultVariant: "standard",
    options: [
      { value: "standard", labelKey: "standard" },
      { value: "large", labelKey: "large" },
    ],
  },
  fullWidthWatchProgress: {
    defaultVariant: undefined,
    options: [],
  },
  personRail: {
    defaultVariant: undefined,
    options: [],
  },
};

export function getDefaultVariantForStyle(
  style: BoardWidgetStyle,
): string | undefined {
  return BOARD_STYLE_VARIANTS[style]?.defaultVariant;
}

export function getRecommendedStyleForPreset(
  preset: DrivembyBoardPreset,
): { style: BoardWidgetStyle; variant?: string } {
  switch (preset) {
    case "resume":
    case "nextUp":
      return { style: "fullWidthWatchProgress" };
    case "latest":
      return { style: "posterWall" };
    case "movies":
      return { style: "fullWidthPoster", variant: "standard" };
    case "tvshows":
      return { style: "fullWidthPoster", variant: "standard" };
    case "boxsets":
      return { style: "stack", variant: "2x2" };
    case "watchlist":
      return { style: "fullWidthPoster", variant: "standard" };
    case "favorites":
      return { style: "posterCollage", variant: "4x2" };
  }
}

// ============================================================================
// Pure-text Technical Spec Badges Derived from MediaStreams
// ============================================================================

const CORE_SPEC_ALLOW = new Set([
  "4K",
  "1080p",
  "DV",
  "HDR10+",
  "HDR10",
  "HLG",
  "Atmos",
  "HEVC",
  "AV1",
]);

/**
 * Derive compact pure-text spec badges (`4K`, `DV`, `HDR10+`, `Atmos`, `HEVC`, etc.)
 * from an ItemDto's mediaSources streams.
 */
export function deriveTextSpecBadges(item: ItemDto): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const src of item.mediaSources ?? []) {
    const derived = deriveSourceBadges(src);
    for (const b of derived) {
      if (CORE_SPEC_ALLOW.has(b.label) && !seen.has(b.label)) {
        seen.add(b.label);
        out.push(b.label);
      }
    }
    if (out.length >= 5) break;
  }
  return out;
}

// ============================================================================
// Unified BoardItem Adapters (Drivemby / RexScript / Person / Subscription)
// ============================================================================

function mapDrivembyKind(itemType: ItemDto["itemType"]): BoardItemMediaKind {
  switch (itemType) {
    case "Movie":
    case "Video":
      return "movie";
    case "Series":
    case "Season":
      return "series";
    case "Episode":
      return "episode";
    case "BoxSet":
      return "boxset";
    case "CollectionFolder":
    case "Folder":
      return "collection";
    default:
      return "other";
  }
}

export function adaptDrivembyItem(
  item: ItemDto,
  locale: Locale,
  opts?: {
    rank?: number;
    sourceLabel?: string;
    subPosters?: string[];
  },
): BoardItem {
  const isEpisode = item.itemType === "Episode";
  const ud = item.userData;
  const pct = computeProgressPercent(
    ud?.playbackPositionTicks,
    item.runTimeTicks,
    ud?.playedPercentage,
  );
  const remainingText =
    formatRemaining(item.runTimeTicks, ud?.playbackPositionTicks, locale) ||
    formatWatchedPosition(ud?.playbackPositionTicks, locale);
  const epLabel =
    isEpisode && item.parentIndexNumber != null && item.indexNumber != null
      ? `S${item.parentIndexNumber} · E${item.indexNumber}`
      : undefined;

  const title = isEpisode ? item.seriesName ?? item.name : item.name;
  const subtitle = isEpisode
    ? [epLabel, item.name].filter(Boolean).join(" · ")
    : item.genres.length > 0
      ? item.genres.slice(0, 2).join(" / ")
      : formatDuration(item.runTimeTicks, locale) || undefined;

  const hasProgress =
    pct > 0 || Boolean(remainingText) || Boolean(epLabel);

  return {
    key: `drivemby:${item.catalogId}:${item.id}`,
    title,
    subtitle,
    overview: item.overview ?? undefined,
    year: item.productionYear ?? null,
    rating:
      typeof item.communityRating === "number" && item.communityRating > 0
        ? item.communityRating
        : null,
    rank: opts?.rank,
    mediaKind: mapDrivembyKind(item.itemType),
    posterUrl: item.images.primaryUrl ?? null,
    backdropUrl: isEpisode
      ? item.images.primaryUrl ?? item.images.backdropUrl ?? null
      : item.images.backdropUrl ?? item.images.primaryUrl ?? null,
    logoUrl: item.images.logoUrl ?? null,
    progress: hasProgress
      ? {
          percent: pct,
          positionTicks: ud?.playbackPositionTicks,
          runTimeTicks: item.runTimeTicks,
          remainingText: remainingText || undefined,
          episodeLabel: epLabel,
        }
      : undefined,
    badges: deriveTextSpecBadges(item),
    sourceLabel: opts?.sourceLabel,
    childCount: item.childCount ?? null,
    subPosters: opts?.subPosters,
    source: {
      kind: "drivemby",
      catalogId: item.catalogId,
      itemId: item.id,
      item,
    },
  };
}

/**
 * Strictly map an external URL to a controlled `rex-img://localhost/ext?url=...` URI.
 * Rejects non-`https://` schemes (`http://`, `javascript:`, `file:`, `data:`, etc.).
 */
export function sanitizeRexExternalImage(
  raw: string | null | undefined,
): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!trimmed) return null;
  // Already controlled local protocol from Rust backend
  if (trimmed.startsWith("rex-img://localhost/")) {
    return trimmed;
  }
  // TMDB relative path shorthand (e.g. "/abc.jpg") -> https://image.tmdb.org/t/p/w500/...
  if (trimmed.startsWith("/") && !trimmed.startsWith("//")) {
    return buildExtImgUrl(`https://image.tmdb.org/t/p/w500${trimmed}`);
  }
  return buildExtImgUrl(trimmed);
}

function mapRexMediaKind(item: RexMediaItem): BoardItemMediaKind {
  const mt = (item.mediaType ?? item.type ?? "").toLowerCase();
  if (mt.includes("person") || mt.includes("actor") || mt.includes("director")) {
    return "person";
  }
  if (mt.includes("movie") || mt.includes("film")) return "movie";
  if (mt.includes("tv") || mt.includes("series") || mt.includes("anime")) {
    return "series";
  }
  if (mt.includes("episode")) return "episode";
  if (mt.includes("collection") || mt.includes("boxset")) return "collection";
  return "other";
}

function parseYearFromDate(raw?: string): number | null {
  if (!raw) return null;
  const match = raw.match(/^(\d{4})/);
  if (!match) return null;
  const y = Number(match[1]);
  return Number.isInteger(y) && y >= 1880 && y <= 2100 ? y : null;
}

export function adaptRexMediaItem(
  item: RexMediaItem,
  installId: string,
  widgetId: string,
  opts?: {
    rank?: number;
    sourceLabel?: string;
  },
): BoardItem {
  const posterRaw = item.posterPath || item.detailPoster || item.coverUrl;
  const backdropRaw =
    item.backdropPath ||
    item.backdropPaths?.[0] ||
    item.coverUrl ||
    item.posterPath;

  const posterUrl = sanitizeRexExternalImage(posterRaw);
  const backdropUrl = sanitizeRexExternalImage(backdropRaw) ?? posterUrl;

  const rating =
    typeof item.rating === "number" && Number.isFinite(item.rating) && item.rating > 0
      ? item.rating
      : null;

  return {
    key: `rexscript:${installId}:${item.id}`,
    title: item.title?.trim() || item.id,
    subtitle: item.genreTitle?.trim() || undefined,
    overview: item.description?.trim() || undefined,
    year: parseYearFromDate(item.releaseDate),
    rating,
    rank: opts?.rank,
    mediaKind: mapRexMediaKind(item),
    posterUrl,
    backdropUrl,
    sourceLabel: opts?.sourceLabel ?? widgetId,
    source: {
      kind: "rexscript",
      installId,
      widgetId,
      item,
    },
  };
}

export function adaptPersonDto(
  person: PersonDto,
  opts?: {
    catalogId?: string;
    installId?: string;
    rank?: number;
    subtitle?: string;
  },
): BoardItem {
  const personId = person.id?.trim() || `person:${person.name}`;
  const rawAvatar = person.primaryUrl;
  const posterUrl = rawAvatar
    ? rawAvatar.startsWith("rex-img://localhost/")
      ? rawAvatar
      : sanitizeRexExternalImage(rawAvatar)
    : null;

  return {
    key: `person:${opts?.catalogId ?? opts?.installId ?? "local"}:${personId}`,
    title: person.name,
    subtitle: opts?.subtitle ?? person.role ?? person.kind ?? undefined,
    rank: opts?.rank,
    mediaKind: "person",
    posterUrl,
    backdropUrl: posterUrl,
    source: {
      kind: "person",
      catalogId: opts?.catalogId,
      installId: opts?.installId,
      personId,
      person,
    },
  };
}

export function adaptSubscriptionDto(
  sub: SubscriptionDto,
  opts?: { rank?: number },
): BoardItem {
  const epHint =
    sub.nextSeason != null && sub.nextEpisode != null
      ? `S${sub.nextSeason} · E${sub.nextEpisode}`
      : sub.nextAirDate || undefined;
  const posterUrl = sub.posterUrl
    ? sub.posterUrl.startsWith("rex-img://localhost/")
      ? sub.posterUrl
      : sanitizeRexExternalImage(sub.posterUrl)
    : null;

  return {
    key: `subscription:${sub.id}`,
    title: sub.title,
    subtitle: epHint,
    rank: opts?.rank,
    mediaKind: sub.mediaType === "movie" ? "movie" : "series",
    posterUrl,
    backdropUrl: posterUrl,
    source: {
      kind: "subscription",
      subscriptionId: sub.id,
      subscription: sub,
    },
  };
}
