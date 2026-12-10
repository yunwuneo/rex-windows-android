import {
  useCallback,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import {
  ChevronLeftIcon,
  ChevronRightIcon,
  StarFillIcon,
} from "@/design-system/icons";
import { PosterCard } from "@/components/media/PosterCard";
import { RexImage } from "@/components/media/RexImage";
import type { Locale } from "@/i18n";
import type { BoardItem, BoardSectionConfig } from "@/types/phase4";

export interface BoardStyleProps {
  items: BoardItem[];
  section: BoardSectionConfig;
  locale: Locale;
  variant?: string;
  showSourceLabel?: boolean;
  busyItemId?: string | null;
  onOpenItem: (item: BoardItem) => void;
  onPlayItem?: (item: BoardItem, fromStart?: boolean) => void;
  onOpenSectionAll?: () => void;
  onHideFromResume?: (item: BoardItem) => void;
  onMarkPlayed?: (item: BoardItem) => void;
  onToggleWatchlist?: (item: BoardItem) => void;
  onToggleFavorite?: (item: BoardItem) => void;
}

/**
 * Shared horizontal rail scroller following Phase 4 UI/UX Spec §3.1:
 * - `scroll-snap-type: x proximity`
 * - Dynamic 24px edge fade `mask-image`
 * - `.rex-glass` 32px arrows visible per scrollable direction on hover/focus
 * - Never hijacks normal vertical wheel; `Shift + wheel` scrolls horizontally
 * - Keyboard `←` / `→` moves focus across focusable cards
 */
export function BoardHorizontalRail({
  children,
  arrowTop = "50%",
  className = "",
  scrollerClassName = "",
  gridMode = false,
  ariaLabel,
}: {
  children: ReactNode;
  arrowTop?: number | string;
  className?: string;
  scrollerClassName?: string;
  gridMode?: boolean;
  ariaLabel?: string;
}) {
  const scrollerRef = useRef<HTMLDivElement | null>(null);
  const [canLeft, setCanLeft] = useState(false);
  const [canRight, setCanRight] = useState(false);

  const updateScrollState = useCallback(() => {
    const el = scrollerRef.current;
    if (!el) return;
    // Allow for fractional offsets when WebView zoom or DPI scaling is active.
    const edgeTolerance = 4;
    const offset = Math.max(0, el.scrollLeft);
    const maxOffset = el.scrollWidth - el.clientWidth;
    setCanLeft(offset > edgeTolerance);
    setCanRight(maxOffset - offset > edgeTolerance);
  }, []);

  useLayoutEffect(() => {
    updateScrollState();
    const el = scrollerRef.current;
    if (!el) return;
    const ro = new ResizeObserver(updateScrollState);
    ro.observe(el);
    return () => ro.disconnect();
  }, [updateScrollState, children]);

  const scrollByPage = (dir: -1 | 1) => {
    const el = scrollerRef.current;
    if (!el) return;
    el.scrollBy({
      left: dir * Math.round(el.clientWidth * 0.8),
      behavior: "smooth",
    });
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    const el = scrollerRef.current;
    if (!el) return;
    const focusables = Array.from(
      el.querySelectorAll<HTMLElement>('[data-board-card="true"]'),
    );
    const active = document.activeElement as HTMLElement | null;
    const idx = focusables.indexOf(active as HTMLElement);
    if (idx < 0) return;
    const nextIdx = e.key === "ArrowRight" ? idx + 1 : idx - 1;
    if (nextIdx >= 0 && nextIdx < focusables.length) {
      e.preventDefault();
      focusables[nextIdx].focus();
      focusables[nextIdx].scrollIntoView({
        behavior: "smooth",
        block: "nearest",
        inline: "nearest",
      });
    }
  };

  return (
    <div className={`group/rail relative ${className}`}>
      <div
        ref={scrollerRef}
        role="region"
        aria-label={ariaLabel}
        onScroll={updateScrollState}
        onKeyDown={handleKeyDown}
        onWheel={(e) => {
          if (e.shiftKey && Math.abs(e.deltaY) > 0 && scrollerRef.current) {
            e.preventDefault();
            scrollerRef.current.scrollLeft += e.deltaY;
          }
        }}
        className={`rex-rail-scroll rex-page-pad overflow-x-auto pb-2 pt-2 ${
          gridMode
            ? "grid grid-flow-col grid-rows-2 gap-4"
            : "flex gap-4"
        } ${scrollerClassName}`}
        style={{
          scrollSnapType: "x proximity",
          maskImage:
            canLeft && canRight
              ? "linear-gradient(to right, transparent, black 24px, black calc(100% - 24px), transparent)"
              : canLeft
                ? "linear-gradient(to right, transparent, black 24px, black 100%)"
                : canRight
                  ? "linear-gradient(to right, black 0%, black calc(100% - 24px), transparent)"
                  : undefined,
        }}
      >
        {children}
      </div>

      {canLeft && (
        <button
          type="button"
          aria-label="Scroll left"
          onClick={() => scrollByPage(-1)}
          style={{ top: arrowTop }}
          className="rex-glass absolute left-3 z-20 flex h-8 w-8 -translate-y-1/2 cursor-pointer items-center justify-center rounded-full text-fg opacity-0 transition-opacity duration-[140ms] group-hover/rail:opacity-100 focus-visible:opacity-100"
        >
          <ChevronLeftIcon size={16} />
        </button>
      )}

      {canRight && (
        <button
          type="button"
          aria-label="Scroll right"
          onClick={() => scrollByPage(1)}
          style={{ top: arrowTop }}
          className="rex-glass absolute right-3 z-20 flex h-8 w-8 -translate-y-1/2 cursor-pointer items-center justify-center rounded-full text-fg opacity-0 transition-opacity duration-[140ms] group-hover/rail:opacity-100 focus-visible:opacity-100"
        >
          <ChevronRightIcon size={16} />
        </button>
      )}
    </div>
  );
}

/**
 * Unified 2:3 Poster Tile: uses existing `PosterCard` for Drivemby items (full
 * context menu, played/unplayed pills, quick play) and a visual-parity card for
 * RexScript / Subscription items.
 */
export function BoardPosterTile({
  item,
  width,
  showSourceLabel = false,
  onOpenItem,
  onPlayItem,
  onToggleWatchlist,
  onToggleFavorite,
  onMarkPlayed,
  className = "",
}: {
  item: BoardItem;
  width?: number;
  showSourceLabel?: boolean;
  onOpenItem: (item: BoardItem) => void;
  onPlayItem?: (item: BoardItem) => void;
  onToggleWatchlist?: (item: BoardItem) => void;
  onToggleFavorite?: (item: BoardItem) => void;
  onMarkPlayed?: (item: BoardItem) => void;
  className?: string;
}) {
  if (item.source.kind === "drivemby") {
    const dto = item.source.item;
    return (
      <div
        data-board-card="true"
        className={`shrink-0 snap-start ${className}`}
        style={width ? { width, minWidth: width } : undefined}
      >
        <PosterCard
          item={dto}
          width={width}
          onOpen={() => onOpenItem(item)}
          onQuickPlay={onPlayItem ? () => onPlayItem(item) : undefined}
          onToggleWatchlist={
            onToggleWatchlist ? () => onToggleWatchlist(item) : undefined
          }
          onToggleFavorite={
            onToggleFavorite ? () => onToggleFavorite(item) : undefined
          }
          onTogglePlayed={onMarkPlayed ? () => onMarkPlayed(item) : undefined}
        />
      </div>
    );
  }

  return (
    <button
      type="button"
      data-board-card="true"
      onClick={() => onOpenItem(item)}
      style={width ? { width, minWidth: width } : undefined}
      className={`rex-poster-card group shrink-0 snap-start cursor-pointer select-none rounded-card text-left outline-none ${className}`}
    >
      <div className="rex-poster-frame relative aspect-[2/3] w-full overflow-hidden rounded-card border border-line bg-group">
        <RexImage
          src={item.posterUrl}
          alt={item.title}
          fallbackTitle={item.title}
          fallbackMode="poster"
          className="rex-poster-img object-cover"
        />
        {showSourceLabel && item.sourceLabel && (
          <span
            className="absolute left-2 top-2 inline-flex h-5 max-w-[80%] items-center truncate rounded-[6px] px-1.5 text-[12px] font-semibold text-white"
            style={{ backgroundColor: "var(--media-scrim)" }}
          >
            {item.sourceLabel}
          </span>
        )}
      </div>
      <div className="mt-2 space-y-0.5 px-0.5">
        <div className="truncate text-[14px] font-semibold leading-[20px] text-fg">
          {item.title}
        </div>
        {(item.year != null || item.rating != null || item.subtitle) && (
          <div className="flex items-center gap-1.5 truncate text-[12px] leading-[16px] text-fg-muted tabular-nums">
            {item.year != null && <span>{item.year}</span>}
            {item.year != null && item.rating != null && <span>·</span>}
            {item.rating != null && (
              <span className="inline-flex items-center gap-0.5">
                <StarFillIcon size={11} className="text-warning" />
                <span>{item.rating.toFixed(1)}</span>
              </span>
            )}
            {item.year == null && item.rating == null && item.subtitle && (
              <span className="truncate">{item.subtitle}</span>
            )}
          </div>
        )}
      </div>
    </button>
  );
}
