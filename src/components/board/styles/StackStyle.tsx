import { RexImage } from "@/components/media/RexImage";
import { dictionaries, fmt } from "@/i18n";
import type { BoardItem } from "@/types/phase4";
import type { BoardStyleProps } from "@/components/board/styles/types";

type StackGridVariant = "2x1" | "2x2" | "3x2" | "4x4";

function getGridConfig(variant?: string): {
  cols: number;
  slots: number;
  narrowCols: number;
  narrowSlots: number;
} {
  switch (variant as StackGridVariant) {
    case "2x1":
      return { cols: 2, slots: 2, narrowCols: 2, narrowSlots: 2 };
    case "3x2":
      return { cols: 3, slots: 6, narrowCols: 3, narrowSlots: 6 };
    case "4x4":
      return { cols: 4, slots: 16, narrowCols: 3, narrowSlots: 9 };
    case "2x2":
    default:
      return { cols: 2, slots: 4, narrowCols: 2, narrowSlots: 4 };
  }
}

/**
 * 2. `stack` — Stacked List / Collection Cards (Spec §3.1)
 * - Variants: 2x1 / 2x2 (default) / 3x2 / 4x4
 * - <660px: 4x4 internal grid degrades to 3x3 (9 mini posters)
 * - Outer grid: minmax(240px, 1fr) desktop, minmax(200px, 1fr) <660px
 * - Bottom single line: title (14px semibold) + tabular-nums count pill
 */
export function StackStyle({
  items,
  section,
  locale,
  variant = "2x2",
  onOpenItem,
  onOpenSectionAll,
}: BoardStyleProps) {
  const t = dictionaries[locale];
  const cfg = getGridConfig(variant);

  // If items are BoxSets/collections with childCount or subPosters, render each item as a card;
  // otherwise group flat items into collection stack cards of `cfg.slots` each.
  const hasNativeCollections = items.some(
    (it) => it.mediaKind === "boxset" || it.mediaKind === "collection" || (it.subPosters && it.subPosters.length > 0),
  );

  interface StackCardModel {
    key: string;
    title: string;
    count: number;
    posters: Array<{ url?: string | null; title: string }>;
    clickTarget?: BoardItem;
  }

  const cards: StackCardModel[] = [];

  if (hasNativeCollections) {
    for (const it of items.slice(0, 8)) {
      const posters: Array<{ url?: string | null; title: string }> =
        it.subPosters && it.subPosters.length > 0
          ? it.subPosters.map((u) => ({ url: u, title: it.title }))
          : [{ url: it.posterUrl, title: it.title }];
      cards.push({
        key: it.key,
        title: it.title,
        count: it.childCount ?? posters.length,
        posters,
        clickTarget: it,
      });
    }
  } else {
    const chunkSize = Math.max(cfg.slots, 4);
    const totalChunks = Math.min(4, Math.max(1, Math.ceil(items.length / chunkSize)));
    for (let c = 0; c < totalChunks; c++) {
      const slice = items.slice(c * chunkSize, (c + 1) * chunkSize);
      if (slice.length === 0) break;
      cards.push({
        key: `${section.sectionId}-stack-${c}`,
        title: totalChunks === 1 ? section.title : `${section.title} #${c + 1}`,
        count: totalChunks === 1 ? items.length : slice.length,
        posters: slice.map((s) => ({ url: s.posterUrl, title: s.title })),
      });
    }
  }

  const is4x4 = variant === "4x4";
  const gridCls =
    cfg.cols === 4
      ? "grid-cols-3 @min-[660px]/main:grid-cols-4"
      : cfg.cols === 3
        ? "grid-cols-3"
        : "grid-cols-2";

  return (
    <div
      data-testid="board-style-stack"
      data-variant={variant}
      className="rex-page-pad"
    >
      <div className="grid grid-cols-[repeat(auto-fill,minmax(200px,1fr))] gap-4 @min-[660px]/main:grid-cols-[repeat(auto-fill,minmax(240px,1fr))]">
        {cards.map((card) => {
          const slotsToShow = Array.from({ length: cfg.slots }).map(
            (_, idx) => card.posters[idx],
          );
          return (
            <button
              key={card.key}
              type="button"
              onClick={() => {
                if (card.clickTarget) {
                  onOpenItem(card.clickTarget);
                } else {
                  onOpenSectionAll?.();
                }
              }}
              className="rex-card group flex cursor-pointer flex-col gap-3 p-3 text-left transition-transform duration-[140ms] hover:-translate-y-0.5 hover:border-line-strong"
            >
              <div className={`grid gap-1 ${gridCls}`}>
                {slotsToShow.map((poster, idx) => (
                  <div
                    key={idx}
                    className={`aspect-[2/3] overflow-hidden rounded-[6px] border border-line/60 bg-group ${
                      is4x4 && idx >= 9 ? "hidden @min-[660px]/main:block" : ""
                    }`}
                  >
                    {poster ? (
                      <RexImage
                        src={poster.url}
                        alt={poster.title}
                        fallbackTitle={poster.title}
                        fallbackMode="poster"
                        className="object-cover"
                      />
                    ) : (
                      <div className="h-full w-full bg-group/70" />
                    )}
                  </div>
                ))}
              </div>

              <div className="flex items-center justify-between gap-2 px-0.5">
                <span className="truncate text-[14px] font-semibold leading-[20px] text-fg group-hover:text-accent">
                  {card.title}
                </span>
                <span className="inline-flex h-5 shrink-0 items-center rounded-full bg-group px-2 text-[12px] font-semibold text-fg-muted tabular-nums">
                  {fmt(t.board.editor.itemsCount, { count: card.count })}
                </span>
              </div>
            </button>
          );
        })}
      </div>
    </div>
  );
}
