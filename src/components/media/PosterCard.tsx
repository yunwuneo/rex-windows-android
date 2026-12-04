import { useState } from "react";
import {
  BookmarkFillIcon,
  BookmarkIcon,
  CheckCircleIcon,
  CheckIcon,
  CloseIcon,
  HeartFillIcon,
  HeartIcon,
  PlayFillIcon,
  StackIcon,
  StarFillIcon,
} from "@/design-system/icons";
import { RexImage } from "@/components/media/RexImage";
import { FloatingMenu, type MenuItemSpec } from "@/components/ui/Menu";
import { ProgressBar } from "@/components/ui/Primitives";
import { dictionaries, fmt, plural } from "@/i18n";
import { computeProgressPercent, parseBigIntSafe } from "@/lib/format";
import { useAppStore } from "@/stores/appStore";
import type { ItemDto } from "@/types/phase1";

export interface PosterCardProps {
  item: ItemDto;
  onOpen: (item: ItemDto) => void;
  onQuickPlay?: (item: ItemDto) => void;
  onToggleWatchlist?: (item: ItemDto) => void;
  onToggleFavorite?: (item: ItemDto) => void;
  onTogglePlayed?: (item: ItemDto) => void;
  removeBadgeMode?: "watchlist" | "favorites";
  onQuickRemove?: (item: ItemDto) => void;
  width?: number;
  focusKey?: string;
}

export function PosterCard({
  item,
  onOpen,
  onQuickPlay,
  onToggleWatchlist,
  onToggleFavorite,
  onTogglePlayed,
  removeBadgeMode,
  onQuickRemove,
  width,
  focusKey,
}: PosterCardProps) {
  const locale = useAppStore((s) => s.locale);
  const activePlayback = useAppStore((s) => s.activePlayback);
  const t = dictionaries[locale];

  const [menuPoint, setMenuPoint] = useState<{ x: number; y: number } | null>(
    null,
  );
  const [removeHovered, setRemoveHovered] = useState(false);

  const isBoxSet = item.itemType === "BoxSet";
  const isSeries = item.itemType === "Series";
  const canQuickPlay =
    (item.itemType === "Movie" ||
      item.itemType === "Episode" ||
      item.itemType === "Video") &&
    Boolean(onQuickPlay);

  const ud = item.userData;
  const isPlayed = Boolean(ud?.played);
  const unplayedCount = ud?.unplayedItemCount ?? null;
  const posTicks = parseBigIntSafe(ud?.playbackPositionTicks);
  const progressPct = computeProgressPercent(
    ud?.playbackPositionTicks,
    item.runTimeTicks,
    ud?.playedPercentage,
  );
  const showProgress =
    !isPlayed && (posTicks > 0n || (progressPct > 0 && progressPct < 100));

  const isPlaying =
    activePlayback?.catalogId === item.catalogId &&
    activePlayback?.itemId === item.id;

  const metaParts: string[] = [];
  if (isBoxSet && item.childCount) {
    metaParts.push(
      fmt(t.browse.collectionMeta_other, { count: item.childCount }),
    );
  } else if (isSeries && item.childCount) {
    if (item.productionYear) metaParts.push(String(item.productionYear));
    metaParts.push(
      plural(
        locale,
        item.childCount,
        t.browse.seasonsCount_one,
        t.browse.seasonsCount_other,
      ),
    );
  } else {
    if (item.productionYear) metaParts.push(String(item.productionYear));
  }

  const menuItems: MenuItemSpec[] = [
    ...(canQuickPlay
      ? [
          {
            id: "play",
            label: t.browse.quickPlay,
            icon: <PlayFillIcon size={14} />,
            onSelect: () => onQuickPlay?.(item),
          },
        ]
      : []),
    {
      id: "detail",
      label: t.watch.menu.viewDetails,
      onSelect: () => onOpen(item),
    },
    ...(onToggleWatchlist
      ? [
          {
            id: "watchlist",
            label: ud?.isWatchlisted
              ? t.detail.watchlistRemove
              : t.detail.watchlistAdd,
            icon: ud?.isWatchlisted ? (
              <BookmarkFillIcon size={14} />
            ) : (
              <BookmarkIcon size={14} />
            ),
            dividerBefore: true,
            onSelect: () => onToggleWatchlist(item),
          },
        ]
      : []),
    ...(onToggleFavorite
      ? [
          {
            id: "favorite",
            label: ud?.isFavorite
              ? t.detail.favoriteRemove
              : t.detail.favoriteAdd,
            icon: ud?.isFavorite ? (
              <HeartFillIcon size={14} className="text-danger" />
            ) : (
              <HeartIcon size={14} />
            ),
            onSelect: () => onToggleFavorite(item),
          },
        ]
      : []),
    ...(onTogglePlayed
      ? [
          {
            id: "played",
            label: isPlayed ? t.detail.markUnplayed : t.detail.markPlayed,
            sublabel: !isPlayed ? t.detail.markPlayedHint : undefined,
            icon: <CheckCircleIcon size={14} />,
            onSelect: () => onTogglePlayed(item),
          },
        ]
      : []),
  ];

  return (
    <>
      <div
        role="button"
        tabIndex={0}
        data-focus-key={focusKey ?? `item:${item.id}`}
        onClick={() => onOpen(item)}
        onContextMenu={(e) => {
          e.preventDefault();
          setMenuPoint({ x: e.clientX, y: e.clientY });
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            onOpen(item);
          } else if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
            e.preventDefault();
            const r = e.currentTarget.getBoundingClientRect();
            setMenuPoint({ x: r.left + r.width / 2, y: r.top + r.height / 2 });
          }
        }}
        style={width ? { width, minWidth: width } : undefined}
        className="rex-poster-card group relative shrink-0 cursor-pointer select-none rounded-card text-left outline-none"
      >
        {/* Poster Frame (2:3) */}
        <div className={isBoxSet ? "rex-boxset-stack" : "relative"}>
          <div className="rex-poster-frame relative z-10 aspect-[2/3] w-full overflow-hidden rounded-card border border-line bg-group">
            <RexImage
              src={item.images.primaryUrl}
              alt={item.name}
              fallbackTitle={item.name}
              fallbackMode="poster"
              className="rex-poster-img object-cover"
            />

            {/* Top-left: BoxSet badge OR NowPlaying badge */}
            {isBoxSet && (
              <div
                className="absolute left-2 top-2 inline-flex h-5 items-center gap-1 rounded-[6px] px-1.5 text-[11px] font-semibold text-white tabular-nums"
                style={{ backgroundColor: "var(--media-scrim)" }}
              >
                <StackIcon size={12} />
                <span>
                  {fmt(t.browse.collectionBadge, {
                    count: item.childCount ?? 0,
                  })}
                </span>
              </div>
            )}

            {isPlaying && !isBoxSet && (
              <div
                className="absolute left-2 top-2 inline-flex h-5 items-end gap-[2px] rounded-[6px] px-1.5 py-1"
                style={{ backgroundColor: "var(--media-scrim)" }}
              >
                <span className="rex-eq-bar h-2.5 w-[2px] rounded-full bg-accent" />
                <span
                  className="rex-eq-bar h-3 w-[2px] rounded-full bg-accent"
                  style={{ animationDelay: "0.2s" }}
                />
                <span
                  className="rex-eq-bar h-2 w-[2px] rounded-full bg-accent"
                  style={{ animationDelay: "0.4s" }}
                />
              </div>
            )}

            {/* Top-right: Quick-remove (Watchlist/Favorites) OR Played check / Unplayed pill */}
            {removeBadgeMode && onQuickRemove ? (
              <button
                type="button"
                aria-label={
                  removeBadgeMode === "watchlist"
                    ? t.watch.remove.watchlist
                    : t.watch.remove.favorites
                }
                onMouseEnter={() => setRemoveHovered(true)}
                onMouseLeave={() => setRemoveHovered(false)}
                onClick={(e) => {
                  e.stopPropagation();
                  onQuickRemove(item);
                }}
                className="rex-glass absolute right-2 top-2 flex h-7 w-7 cursor-pointer items-center justify-center rounded-full text-fg opacity-0 transition-opacity duration-[140ms] group-hover:opacity-100 group-focus-within:opacity-100"
              >
                {removeHovered ? (
                  <CloseIcon size={13} />
                ) : removeBadgeMode === "watchlist" ? (
                  <BookmarkFillIcon size={13} className="text-accent" />
                ) : (
                  <HeartFillIcon size={13} className="text-danger" />
                )}
              </button>
            ) : isPlayed ? (
              <span className="absolute right-2 top-2 flex h-5 w-5 items-center justify-center rounded-full bg-accent text-on-accent shadow">
                <CheckIcon size={12} strokeWidth={2.5} />
              </span>
            ) : unplayedCount && unplayedCount > 0 ? (
              <span className="absolute right-2 top-2 inline-flex h-5 items-center rounded-full bg-accent px-1.5 text-[11px] font-semibold text-on-accent tabular-nums">
                {unplayedCount}
              </span>
            ) : null}

            {/* Bottom progress scrim & bar */}
            {showProgress && (
              <div
                className="pointer-events-none absolute inset-x-0 bottom-0 px-2 pb-2 pt-7"
                style={{
                  background:
                    "linear-gradient(to top, rgb(0 0 0 / 0.48), transparent)",
                }}
              >
                <ProgressBar percent={progressPct} height={3} onMedia />
              </div>
            )}

            {/* Hover quick play (Movies & Episodes only) */}
            {canQuickPlay && (
              <button
                type="button"
                aria-label={t.browse.quickPlay}
                onClick={(e) => {
                  e.stopPropagation();
                  onQuickPlay?.(item);
                }}
                className="rex-glass absolute bottom-2 right-2 flex h-9 w-9 cursor-pointer items-center justify-center rounded-full text-fg opacity-0 transition-opacity duration-[140ms] hover:scale-105 group-hover:opacity-100 group-focus-within:opacity-100"
              >
                <PlayFillIcon size={16} className="ml-0.5" />
              </button>
            )}
          </div>
        </div>

        {/* Title & Metadata */}
        <div className="mt-2 space-y-0.5 px-0.5">
          <div className="truncate text-[14px] font-semibold leading-[20px] text-fg">
            {item.name}
          </div>
          {(metaParts.length > 0 || item.communityRating != null) && (
            <div className="flex items-center gap-1.5 truncate text-[12px] leading-[16px] text-fg-muted tabular-nums">
              {metaParts.length > 0 && <span>{metaParts.join(" · ")}</span>}
              {metaParts.length > 0 && item.communityRating != null && (
                <span>·</span>
              )}
              {item.communityRating != null && item.communityRating > 0 && (
                <span className="inline-flex items-center gap-0.5">
                  <StarFillIcon size={11} className="text-warning" />
                  <span>{item.communityRating.toFixed(1)}</span>
                </span>
              )}
            </div>
          )}
        </div>
      </div>

      <FloatingMenu
        open={Boolean(menuPoint)}
        onClose={() => setMenuPoint(null)}
        point={menuPoint}
        items={menuItems}
      />
    </>
  );
}
