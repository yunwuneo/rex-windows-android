import { RexImage } from "@/components/media/RexImage";
import {
  BoardHorizontalRail,
  type BoardStyleProps,
} from "@/components/board/styles/types";

/**
 * 5. `cover` — Content Cover (Spec §3.1)
 * - Variants: `portrait` (2:3, 168px) | `wide` (16:9, 280px, <660px min(78cqw, 260px))
 * - Below image: 2 lines (title 14px semibold + source/subtitle 12px fg-muted)
 * - Hover: NO lift, NO scale — only border -> line-strong and title -> text-accent
 */
export function CoverStyle({
  items,
  section,
  variant = "portrait",
  onOpenItem,
}: BoardStyleProps) {
  const isWide = variant === "wide";

  return (
    <div data-testid="board-style-cover" data-variant={variant}>
      <BoardHorizontalRail
        ariaLabel={section.title}
        arrowTop={isWide ? 82 : 130}
      >
        {items.map((item) => (
          <button
            key={item.key}
            type="button"
            data-board-card="true"
            onClick={() => onOpenItem(item)}
            className={`group shrink-0 snap-start cursor-pointer select-none text-left outline-none ${
              isWide
                ? "w-[min(78cqw,260px)] @min-[660px]/main:w-[280px]"
                : "w-[168px]"
            }`}
          >
            <div
              className={`relative w-full overflow-hidden rounded-card border border-line bg-group transition-colors duration-[140ms] group-hover:border-line-strong ${
                isWide ? "aspect-video" : "aspect-[2/3]"
              }`}
            >
              <RexImage
                src={isWide ? item.backdropUrl ?? item.posterUrl : item.posterUrl}
                alt={item.title}
                fallbackTitle={item.title}
                fallbackMode={isWide ? "backdrop" : "poster"}
                className="object-cover"
              />
            </div>
            <div className="mt-2 space-y-0.5 px-0.5">
              <div className="truncate text-[14px] font-semibold leading-[20px] text-fg transition-colors duration-[140ms] group-hover:text-accent">
                {item.title}
              </div>
              <div className="truncate text-[12px] leading-[16px] text-fg-muted">
                {item.sourceLabel ?? item.subtitle ?? (item.year ? String(item.year) : "")}
              </div>
            </div>
          </button>
        ))}
      </BoardHorizontalRail>
    </div>
  );
}
