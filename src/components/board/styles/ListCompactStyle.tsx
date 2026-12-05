import { ChevronRightIcon, StarFillIcon } from "@/design-system/icons";
import { dictionaries } from "@/i18n";
import type { BoardStyleProps } from "@/components/board/styles/types";

/**
 * 7. `listCompact` — Rankings Compact (Spec §3.1)
 * - Variants: `1col` (default) | `2col` (>=920px)
 * - Fixed row height: 56px, px-4, grid 36px 1fr auto
 * - Rank (Top 3 accent) + Title + subtle year (hidden <660px) + Rating + hover/focus "详情 ›"
 */
export function ListCompactStyle({
  items,
  locale,
  variant = "1col",
  onOpenItem,
}: BoardStyleProps) {
  const t = dictionaries[locale];
  const is2Col = variant === "2col";
  const visible = items.slice(0, is2Col ? 12 : 8);

  return (
    <div
      data-testid="board-style-listCompact"
      data-variant={variant}
      className="rex-page-pad"
    >
      <div
        className={
          is2Col
            ? "grid grid-cols-1 gap-4 @min-[920px]/main:grid-cols-2"
            : "block"
        }
      >
        {(is2Col
          ? [
              visible.slice(0, Math.ceil(visible.length / 2)),
              visible.slice(Math.ceil(visible.length / 2)),
            ].filter((col) => col.length > 0)
          : [visible]
        ).map((colItems, colIdx) => {
          const offset = colIdx === 0 ? 0 : Math.ceil(visible.length / 2);
          return (
            <div
              key={colIdx}
              className="rex-card divide-y divide-line overflow-hidden"
            >
              {colItems.map((item, idx) => {
                const rank = item.rank ?? offset + idx + 1;
                const isTop3 = rank <= 3;
                return (
                  <div
                    key={item.key}
                    role="button"
                    tabIndex={0}
                    onClick={() => onOpenItem(item)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" || e.key === " ") {
                        e.preventDefault();
                        onOpenItem(item);
                      }
                    }}
                    className="group grid h-[56px] cursor-pointer grid-cols-[36px_1fr_auto] items-center gap-3 px-4 transition-colors duration-[140ms] hover:bg-group/60 focus-visible:bg-group/60"
                  >
                    <span
                      className={`text-[16px] font-bold tabular-nums ${
                        isTop3 ? "text-accent" : "text-fg-subtle"
                      }`}
                    >
                      {rank}
                    </span>

                    <div className="flex min-w-0 items-baseline gap-2">
                      <span className="truncate text-[14px] font-semibold text-fg group-hover:text-accent">
                        {item.title}
                      </span>
                      {item.year != null && (
                        <span className="hidden shrink-0 text-[12px] text-fg-subtle tabular-nums @min-[660px]/main:inline">
                          {item.year}
                        </span>
                      )}
                    </div>

                    <div className="flex shrink-0 items-center gap-3">
                      {item.rating != null && (
                        <span className="inline-flex items-center gap-1 text-[12px] font-semibold text-fg-muted tabular-nums">
                          <StarFillIcon size={11} className="text-warning" />
                          <span>{item.rating.toFixed(1)}</span>
                        </span>
                      )}
                      <span className="inline-flex items-center gap-0.5 text-[12px] font-medium text-accent opacity-0 transition-opacity duration-[140ms] group-hover:opacity-100 group-focus-visible:opacity-100">
                        <span>{t.board.editor.viewDetails}</span>
                        <ChevronRightIcon size={13} />
                      </span>
                    </div>
                  </div>
                );
              })}
            </div>
          );
        })}
      </div>
    </div>
  );
}
