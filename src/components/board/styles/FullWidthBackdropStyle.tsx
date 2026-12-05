import { StarFillIcon } from "@/design-system/icons";
import { RexImage } from "@/components/media/RexImage";
import {
  BoardHorizontalRail,
  type BoardStyleProps,
} from "@/components/board/styles/types";

/**
 * 10. `fullWidthBackdrop` — Full-width 16:9 Backdrop Rail (Spec §3.1)
 * - Desktop (>=920px): ~3 cards visible (`max(260px, calc((100cqw - 56px - 32px) / 3))`)
 * - 660-919px: ~2.2 cards (`calc((100cqw - 56px - 16px) / 2.2)`)
 * - <660px: `78cqw` revealing next card peek
 */
export function FullWidthBackdropStyle({
  items,
  section,
  showSourceLabel,
  onOpenItem,
}: BoardStyleProps) {
  return (
    <div data-testid="board-style-fullWidthBackdrop">
      <BoardHorizontalRail ariaLabel={section.title} arrowTop="38%">
        {items.map((item) => (
          <button
            key={item.key}
            type="button"
            data-board-card="true"
            onClick={() => onOpenItem(item)}
            className="rex-poster-card group w-[78cqw] shrink-0 snap-start cursor-pointer select-none rounded-card text-left outline-none @min-[660px]/main:w-[calc((100cqw-72px)/2.2)] @min-[920px]/main:w-[max(260px,calc((100cqw-88px)/3))]"
          >
            <div className="rex-poster-frame relative aspect-video w-full overflow-hidden rounded-card border border-line bg-group">
              <RexImage
                src={item.backdropUrl ?? item.posterUrl}
                alt={item.title}
                fallbackTitle={item.title}
                fallbackMode="backdrop"
                className="rex-poster-img object-cover"
              />
              {item.progress?.episodeLabel && (
                <span
                  className="absolute bottom-2 right-2 inline-flex h-5 items-center rounded-[6px] px-1.5 text-[12px] font-semibold text-white tabular-nums"
                  style={{ backgroundColor: "var(--media-scrim)" }}
                >
                  {item.progress.episodeLabel}
                </span>
              )}
            </div>

            <div className="mt-2 space-y-0.5 px-0.5">
              <div className="truncate text-[14px] font-semibold leading-[20px] text-fg group-hover:text-accent">
                {item.title}
              </div>
              <div className="flex items-center gap-1.5 truncate text-[12px] leading-[16px] text-fg-muted tabular-nums">
                {item.year != null && <span>{item.year}</span>}
                {item.year != null && item.rating != null && <span>·</span>}
                {item.rating != null && (
                  <span className="inline-flex items-center gap-0.5">
                    <StarFillIcon size={11} className="text-warning" />
                    <span>{item.rating.toFixed(1)}</span>
                  </span>
                )}
                {showSourceLabel && item.sourceLabel && (
                  <>
                    {(item.year != null || item.rating != null) && (
                      <span>·</span>
                    )}
                    <span className="truncate">{item.sourceLabel}</span>
                  </>
                )}
              </div>
            </div>
          </button>
        ))}
      </BoardHorizontalRail>
    </div>
  );
}
