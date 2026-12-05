import { PlayFillIcon } from "@/design-system/icons";
import { ProgressThumbCard } from "@/components/media/ProgressThumbCard";
import { RexImage } from "@/components/media/RexImage";
import { ProgressBar } from "@/components/ui/Primitives";
import {
  BoardHorizontalRail,
  type BoardStyleProps,
} from "@/components/board/styles/types";

/**
 * 12. `fullWidthWatchProgress` — Continue Watching 240×135 Rail (Spec §3.1)
 * - Desktop: 240px (16:9 => 240×135px); <660px: 224px
 * - Drivemby items reuse `ProgressThumbCard` with full context menu (Hide from Resume, Mark Played, Resume, Play from Start)
 */
export function FullWidthWatchProgressStyle({
  items,
  section,
  busyItemId,
  onOpenItem,
  onPlayItem,
  onMarkPlayed,
  onHideFromResume,
}: BoardStyleProps) {
  const isNextUp =
    section.source.kind === "drivemby_next_up" ||
    (section.source.kind === "drivemby" && section.source.preset === "nextUp");

  return (
    <div data-testid="board-style-fullWidthWatchProgress">
      <BoardHorizontalRail ariaLabel={section.title} arrowTop={76}>
        {items.map((item) => {
          if (item.source.kind === "drivemby") {
            const dto = item.source.item;
            return (
              <div
                key={item.key}
                data-board-card="true"
                className="w-[224px] shrink-0 snap-start @min-[660px]/main:w-[240px]"
              >
                <ProgressThumbCard
                  item={dto}
                  variant={isNextUp ? "nextUp" : "resume"}
                  busy={busyItemId === dto.id}
                  onPlay={(_it, fromStart) => onPlayItem?.(item, fromStart)}
                  onOpenDetail={() => onOpenItem(item)}
                  onMarkPlayed={
                    onMarkPlayed ? () => onMarkPlayed(item) : undefined
                  }
                  onHideFromResume={
                    onHideFromResume ? () => onHideFromResume(item) : undefined
                  }
                />
              </div>
            );
          }

          const pct = item.progress?.percent ?? 0;
          return (
            <div
              key={item.key}
              data-board-card="true"
              className="rex-poster-card group w-[224px] shrink-0 snap-start select-none text-left @min-[660px]/main:w-[240px]"
            >
              <button
                type="button"
                onClick={() =>
                  onPlayItem ? onPlayItem(item, false) : onOpenItem(item)
                }
                className="rex-poster-frame relative aspect-video w-full cursor-pointer overflow-hidden rounded-card border border-line bg-group outline-none"
              >
                <RexImage
                  src={item.backdropUrl ?? item.posterUrl}
                  alt={item.title}
                  fallbackTitle={item.title}
                  fallbackMode="backdrop"
                  className="rex-poster-img object-cover"
                />
                <div
                  aria-hidden="true"
                  className="pointer-events-none absolute inset-x-0 bottom-0 h-[45%]"
                  style={{
                    background:
                      "linear-gradient(to top, rgb(0 0 0 / 0.65), transparent)",
                  }}
                />
                <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
                  <div className="rex-glass flex h-11 w-11 items-center justify-center rounded-full text-fg opacity-0 transition-opacity duration-[140ms] group-hover:opacity-100">
                    <PlayFillIcon size={18} className="ml-0.5" />
                  </div>
                </div>
                {item.progress?.remainingText && (
                  <span
                    className="pointer-events-none absolute bottom-2.5 left-2.5 text-[12px] font-medium text-white tabular-nums"
                    style={{ textShadow: "0 1px 4px rgb(0 0 0 / 0.7)" }}
                  >
                    {item.progress.remainingText}
                  </span>
                )}
                {pct > 0 && (
                  <div className="pointer-events-none absolute inset-x-0 bottom-0">
                    <ProgressBar
                      percent={pct}
                      height={4}
                      onMedia
                      className="rounded-none"
                    />
                  </div>
                )}
              </button>
              <button
                type="button"
                onClick={() => onOpenItem(item)}
                className="mt-2 block w-full cursor-pointer text-left outline-none"
              >
                <div className="truncate text-[14px] font-semibold leading-[20px] text-fg group-hover:text-accent">
                  {item.title}
                </div>
                {item.subtitle && (
                  <div className="mt-0.5 truncate text-[12px] leading-[16px] text-fg-muted tabular-nums">
                    {item.subtitle}
                  </div>
                )}
              </button>
            </div>
          );
        })}
      </BoardHorizontalRail>
    </div>
  );
}
