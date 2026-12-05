import {
  BoardHorizontalRail,
  BoardPosterTile,
  type BoardStyleProps,
} from "@/components/board/styles/types";

/**
 * 8. `posterWall` — Two-Row Horizontal Poster Wall (Spec §3.1)
 * - `display: grid; grid-auto-flow: column; grid-template-rows: repeat(2, auto); gap: 16px`
 * - Card width fixed 142px, poster strictly 142×213px (2:3)
 * - Left/right `.rex-glass` arrows vertically centered on the two-row midline
 */
export function PosterWallStyle({
  items,
  section,
  showSourceLabel,
  onOpenItem,
  onPlayItem,
  onToggleWatchlist,
  onToggleFavorite,
  onMarkPlayed,
}: BoardStyleProps) {
  return (
    <div data-testid="board-style-posterWall">
      <BoardHorizontalRail
        gridMode
        arrowTop="50%"
        ariaLabel={section.title}
      >
        {items.map((item) => (
          <BoardPosterTile
            key={item.key}
            item={item}
            width={142}
            showSourceLabel={showSourceLabel}
            onOpenItem={onOpenItem}
            onPlayItem={onPlayItem}
            onToggleWatchlist={onToggleWatchlist}
            onToggleFavorite={onToggleFavorite}
            onMarkPlayed={onMarkPlayed}
          />
        ))}
      </BoardHorizontalRail>
    </div>
  );
}
