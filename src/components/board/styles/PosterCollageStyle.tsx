import { StarFillIcon } from "@/design-system/icons";
import { RexImage } from "@/components/media/RexImage";
import type { BoardStyleProps } from "@/components/board/styles/types";

/**
 * 4. `posterCollage` — Poster Collage - Extra Large (Spec §3.1)
 * - Desktop: 4 columns (`4x4` max 16, `4x2` max 8), gap 12px
 * - `@container/main` <660px: strictly degrades to `3x3` (3 columns, max 9 items)
 * - Hover highlights 2px accent border without lifting
 */
export function PosterCollageStyle({
  items,
  variant = "4x4",
  onOpenItem,
}: BoardStyleProps) {
  const maxDesktop = variant === "4x2" ? 8 : 16;
  const visible = items.slice(0, maxDesktop);

  return (
    <div
      data-testid="board-style-posterCollage"
      data-variant={variant}
      className="rex-page-pad"
    >
      <div className="grid grid-cols-3 gap-2.5 @min-[660px]/main:grid-cols-4 @min-[920px]/main:gap-3">
        {visible.map((item, idx) => (
          <button
            key={item.key}
            type="button"
            onClick={() => onOpenItem(item)}
            className={`group relative aspect-[2/3] w-full cursor-pointer overflow-hidden rounded-card border-2 border-line bg-group text-left outline-none transition-colors duration-[140ms] hover:border-accent focus-visible:border-accent ${
              idx >= 9 ? "hidden @min-[660px]/main:block" : ""
            }`}
          >
            <RexImage
              src={item.posterUrl}
              alt={item.title}
              fallbackTitle={item.title}
              fallbackMode="poster"
              className="object-cover"
            />
            <div
              aria-hidden="true"
              className="pointer-events-none absolute inset-x-0 bottom-0 h-[42%]"
              style={{
                background:
                  "linear-gradient(to top, rgb(0 0 0 / 0.72), transparent)",
              }}
            />
            <div className="absolute inset-x-0 bottom-0 flex items-center justify-between gap-2 px-2.5 pb-2">
              <span className="truncate text-[14px] font-semibold leading-[18px] text-white">
                {item.title}
              </span>
              {item.rating != null && (
                <span className="inline-flex shrink-0 items-center gap-0.5 text-[12px] font-medium text-white/90 tabular-nums">
                  <StarFillIcon size={11} className="text-warning" />
                  <span>{item.rating.toFixed(1)}</span>
                </span>
              )}
            </div>
          </button>
        ))}
      </div>
    </div>
  );
}
