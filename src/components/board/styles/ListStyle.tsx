import { StarFillIcon } from "@/design-system/icons";
import { RexImage } from "@/components/media/RexImage";
import type { BoardStyleProps } from "@/components/board/styles/types";

/**
 * 6. `list` — Rankings Multi-column List (Spec §3.1)
 * - Variants: `3x3` (9 items, default) | `4x4` (16 items)
 * - <660px: degrades to 2 columns (max 8 items)
 * - Row: grid 28px 44px 1fr, height 74px, 44x66 poster, rank Top 3 accent, title + rating/year
 */
export function ListStyle({
  items,
  variant = "3x3",
  onOpenItem,
}: BoardStyleProps) {
  const is4x4 = variant === "4x4";
  const maxItems = is4x4 ? 16 : 9;
  const visible = items.slice(0, maxItems);

  return (
    <div
      data-testid="board-style-list"
      data-variant={variant}
      className="rex-page-pad"
    >
      <div
        className={`grid grid-cols-2 gap-x-5 gap-y-2.5 ${
          is4x4
            ? "@min-[660px]/main:grid-cols-3 @min-[920px]/main:grid-cols-4"
            : "@min-[660px]/main:grid-cols-3"
        }`}
      >
        {visible.map((item, idx) => {
          const rank = item.rank ?? idx + 1;
          const isTop3 = rank <= 3;
          return (
            <button
              key={item.key}
              type="button"
              onClick={() => onOpenItem(item)}
              className={`group grid h-[74px] cursor-pointer grid-cols-[28px_44px_1fr] items-center gap-3 rounded-[10px] px-2 text-left transition-colors duration-[140ms] hover:bg-group/70 ${
                idx >= 8 ? "hidden @min-[660px]/main:grid" : ""
              }`}
            >
              <span
                className={`text-center text-[16px] font-bold tabular-nums ${
                  isTop3 ? "text-accent" : "text-fg-subtle"
                }`}
              >
                {rank}
              </span>

              <div className="h-[66px] w-[44px] shrink-0 overflow-hidden rounded-[6px] border border-line bg-group">
                <RexImage
                  src={item.posterUrl}
                  alt={item.title}
                  fallbackTitle={item.title}
                  fallbackMode="poster"
                  className="object-cover"
                />
              </div>

              <div className="min-w-0 space-y-1">
                <div className="truncate text-[14px] font-semibold leading-[20px] text-fg group-hover:text-accent">
                  {item.title}
                </div>
                <div className="flex items-center gap-1.5 truncate text-[12px] leading-[16px] text-fg-muted tabular-nums">
                  {item.rating != null && (
                    <span className="inline-flex items-center gap-0.5">
                      <StarFillIcon size={11} className="text-warning" />
                      <span>{item.rating.toFixed(1)}</span>
                    </span>
                  )}
                  {item.rating != null && item.year != null && <span>·</span>}
                  {item.year != null && <span>{item.year}</span>}
                  {item.subtitle && (
                    <>
                      {(item.rating != null || item.year != null) && (
                        <span>·</span>
                      )}
                      <span className="truncate">{item.subtitle}</span>
                    </>
                  )}
                </div>
              </div>
            </button>
          );
        })}
      </div>
    </div>
  );
}
