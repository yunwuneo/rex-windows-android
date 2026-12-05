import { ChevronRightIcon } from "@/design-system/icons";
import { RexImage } from "@/components/media/RexImage";
import type { BoardItem } from "@/types/phase4";
import type { BoardStyleProps } from "@/components/board/styles/types";

/**
 * 3. `stackEditorial` — Curated Collection (Spec §3.1)
 * - Outer grid: repeat(auto-fill, minmax(380px, 1fr)) desktop; 1 col <660px
 * - 2:1 panel (aspect-[16/10] <660px), grid 1.35fr 1fr / 1fr 1fr (1.2fr 1fr <660px)
 * - Left hero spans 2 rows with bottom scrim + title; right 2 secondary items
 * - Each image independently opens its item detail; header/footer title opens collection
 */
export function StackEditorialStyle({
  items,
  section,
  onOpenItem,
  onOpenSectionAll,
}: BoardStyleProps) {
  const groups: BoardItem[][] = [];
  for (let i = 0; i < items.length && groups.length < 4; i += 3) {
    const chunk = items.slice(i, i + 3);
    if (chunk.length > 0) groups.push(chunk);
  }

  return (
    <div
      data-testid="board-style-stackEditorial"
      className="rex-page-pad"
    >
      <div className="grid grid-cols-1 gap-4 @min-[660px]/main:grid-cols-[repeat(auto-fill,minmax(380px,1fr))]">
        {groups.map((chunk, gIdx) => {
          const lead = chunk[0];
          const second = chunk[1];
          const third = chunk[2];
          return (
            <div
              key={`${section.sectionId}-ed-${gIdx}`}
              className="rounded-card border border-line bg-surface p-2.5 transition-colors hover:border-line-strong"
            >
              {/* 2:1 Editorial Media Panel */}
              <div className="grid aspect-[16/10] min-h-[200px] w-full grid-cols-[1.2fr_1fr] grid-rows-2 gap-2 @min-[660px]/main:aspect-[2/1] @min-[660px]/main:grid-cols-[1.35fr_1fr]">
                {/* Left primary (spans 2 rows) */}
                {lead && (
                  <button
                    type="button"
                    onClick={() => onOpenItem(lead)}
                    className="group/item relative row-span-2 cursor-pointer overflow-hidden rounded-[10px] border border-line/70 bg-group text-left outline-none"
                  >
                    <RexImage
                      src={lead.backdropUrl ?? lead.posterUrl}
                      alt={lead.title}
                      fallbackTitle={lead.title}
                      fallbackMode="backdrop"
                      className="object-cover transition-[filter] duration-[140ms] group-hover/item:brightness-105"
                    />
                    <div
                      aria-hidden="true"
                      className="pointer-events-none absolute inset-x-0 bottom-0 h-[55%]"
                      style={{
                        background:
                          "linear-gradient(to top, rgb(0 0 0 / 0.72), transparent)",
                      }}
                    />
                    <div className="absolute inset-x-0 bottom-0 p-3">
                      <div className="line-clamp-1 text-[14px] font-semibold text-white">
                        {lead.title}
                      </div>
                      {lead.year != null && (
                        <div className="text-[12px] text-white/75 tabular-nums">
                          {lead.year}
                        </div>
                      )}
                    </div>
                  </button>
                )}

                {/* Right top secondary */}
                {second ? (
                  <button
                    type="button"
                    onClick={() => onOpenItem(second)}
                    className="group/item relative cursor-pointer overflow-hidden rounded-[10px] border border-line/70 bg-group text-left outline-none"
                  >
                    <RexImage
                      src={second.backdropUrl ?? second.posterUrl}
                      alt={second.title}
                      fallbackTitle={second.title}
                      fallbackMode="backdrop"
                      className="object-cover transition-[filter] duration-[140ms] group-hover/item:brightness-105"
                    />
                    <div
                      aria-hidden="true"
                      className="pointer-events-none absolute inset-x-0 bottom-0 h-[55%]"
                      style={{
                        background:
                          "linear-gradient(to top, rgb(0 0 0 / 0.68), transparent)",
                      }}
                    />
                    <span className="absolute inset-x-2.5 bottom-2 truncate text-[12px] font-semibold text-white">
                      {second.title}
                    </span>
                  </button>
                ) : (
                  <div className="rounded-[10px] bg-group/60" />
                )}

                {/* Right bottom secondary */}
                {third ? (
                  <button
                    type="button"
                    onClick={() => onOpenItem(third)}
                    className="group/item relative cursor-pointer overflow-hidden rounded-[10px] border border-line/70 bg-group text-left outline-none"
                  >
                    <RexImage
                      src={third.backdropUrl ?? third.posterUrl}
                      alt={third.title}
                      fallbackTitle={third.title}
                      fallbackMode="backdrop"
                      className="object-cover transition-[filter] duration-[140ms] group-hover/item:brightness-105"
                    />
                    <div
                      aria-hidden="true"
                      className="pointer-events-none absolute inset-x-0 bottom-0 h-[55%]"
                      style={{
                        background:
                          "linear-gradient(to top, rgb(0 0 0 / 0.68), transparent)",
                      }}
                    />
                    <span className="absolute inset-x-2.5 bottom-2 truncate text-[12px] font-semibold text-white">
                      {third.title}
                    </span>
                  </button>
                ) : (
                  <div className="rounded-[10px] bg-group/60" />
                )}
              </div>

              {/* Collection Title Bar (opens full collection) */}
              <button
                type="button"
                onClick={() => onOpenSectionAll?.()}
                className="mt-2.5 flex w-full cursor-pointer items-center justify-between gap-2 rounded-control px-1.5 py-1 text-left transition-colors hover:bg-group"
              >
                <span className="truncate text-[14px] font-semibold text-fg">
                  {groups.length > 1
                    ? `${section.title} · ${gIdx + 1}`
                    : section.title}
                </span>
                <ChevronRightIcon size={14} className="shrink-0 text-fg-muted" />
              </button>
            </div>
          );
        })}
      </div>
    </div>
  );
}
