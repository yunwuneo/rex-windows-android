import {
  BoardHorizontalRail,
  BoardPosterTile,
  type BoardStyleProps,
} from "@/components/board/styles/types";

/**
 * 11. `fullWidthPoster` — Full-width Single-Row 2:3 Poster Rail (Spec §3.1)
 * - Variants: `standard` (148px desktop / 136px <660px) | `large` (172px desktop / 148px <660px)
 */
export function FullWidthPosterStyle({
  items,
  section,
  variant = "standard",
  showSourceLabel,
  onOpenItem,
  onPlayItem,
  onToggleWatchlist,
  onToggleFavorite,
  onMarkPlayed,
}: BoardStyleProps) {
  const isLarge = variant === "large";

  return (
    <div data-testid="board-style-fullWidthPoster" data-variant={variant}>
      <BoardHorizontalRail
        ariaLabel={section.title}
        arrowTop={isLarge ? 132 : 114}
      >
        {items.map((item) => (
          <BoardPosterTile
            key={item.key}
            item={item}
            showSourceLabel={showSourceLabel}
            onOpenItem={onOpenItem}
            onPlayItem={onPlayItem}
            onToggleWatchlist={onToggleWatchlist}
            onToggleFavorite={onToggleFavorite}
            onMarkPlayed={onMarkPlayed}
            className={
              isLarge
                ? "w-[148px] @min-[660px]/main:w-[172px]"
                : "w-[136px] @min-[660px]/main:w-[148px]"
            }
          />
        ))}
      </BoardHorizontalRail>
    </div>
  );
}
