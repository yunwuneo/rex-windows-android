import { StarFillIcon } from "@/design-system/icons";
import { RexImage } from "@/components/media/RexImage";
import {
  BoardHorizontalRail,
  type BoardStyleProps,
} from "@/components/board/styles/types";

/**
 * 9. `backdropFeature` — Featured Backdrop Rail (Spec §3.1)
 * - Item width: `min(66cqw, 560px)` desktop; `min(84cqw, 420px)` <660px
 * - 16:9 top backdrop + below: title 16px semibold, right year/rating tabular-nums, 2-line overview (1-line <660px)
 */
export function BackdropFeatureStyle({
  items,
  section,
  onOpenItem,
}: BoardStyleProps) {
  return (
    <div data-testid="board-style-backdropFeature">
      <BoardHorizontalRail ariaLabel={section.title} arrowTop="36%">
        {items.map((item) => (
          <button
            key={item.key}
            type="button"
            data-board-card="true"
            onClick={() => onOpenItem(item)}
            className="rex-poster-card group w-[min(84cqw,420px)] shrink-0 snap-start cursor-pointer select-none rounded-card text-left outline-none @min-[660px]/main:w-[min(66cqw,560px)]"
          >
            <div className="rex-poster-frame relative aspect-video w-full overflow-hidden rounded-card border border-line bg-group">
              <RexImage
                src={item.backdropUrl ?? item.posterUrl}
                alt={item.title}
                fallbackTitle={item.title}
                fallbackMode="backdrop"
                className="rex-poster-img object-cover"
              />
            </div>

            <div className="mt-2.5 px-0.5">
              <div className="flex items-baseline justify-between gap-3">
                <h3 className="truncate text-[16px] font-semibold leading-[22px] text-fg group-hover:text-accent">
                  {item.title}
                </h3>
                <div className="flex shrink-0 items-center gap-1.5 text-[12px] font-medium text-fg-muted tabular-nums">
                  {item.year != null && <span>{item.year}</span>}
                  {item.year != null && item.rating != null && <span>·</span>}
                  {item.rating != null && (
                    <span className="inline-flex items-center gap-0.5">
                      <StarFillIcon size={11} className="text-warning" />
                      <span>{item.rating.toFixed(1)}</span>
                    </span>
                  )}
                </div>
              </div>

              {item.overview && (
                <p className="mt-1 line-clamp-1 text-[14px] leading-[22px] text-fg-muted @min-[660px]/main:line-clamp-2">
                  {item.overview}
                </p>
              )}
            </div>
          </button>
        ))}
      </BoardHorizontalRail>
    </div>
  );
}
