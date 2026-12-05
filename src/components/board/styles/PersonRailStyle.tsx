import { useState } from "react";
import { UserIcon } from "@/design-system/icons";
import { resolveRexImageUrl } from "@/lib/rexImg";
import {
  BoardHorizontalRail,
  type BoardStyleProps,
} from "@/components/board/styles/types";

function PersonAvatarCircle({
  name,
  src,
}: {
  name: string;
  src?: string | null;
}) {
  const resolved = resolveRexImageUrl(src);
  const [failed, setFailed] = useState(false);
  const initial = name.trim().slice(0, 1).toUpperCase();

  if (!resolved || failed) {
    return (
      <div className="mx-auto flex h-[76px] w-[76px] flex-col items-center justify-center rounded-full border border-line bg-accent-soft text-accent @min-[660px]/main:h-[88px] @min-[660px]/main:w-[88px]">
        {initial ? (
          <span className="text-[20px] font-bold leading-none">{initial}</span>
        ) : (
          <UserIcon size={28} />
        )}
      </div>
    );
  }

  return (
    <div className="mx-auto h-[76px] w-[76px] overflow-hidden rounded-full border border-line bg-group transition-colors duration-[140ms] group-hover:border-line-strong @min-[660px]/main:h-[88px] @min-[660px]/main:w-[88px]">
      <img
        src={resolved}
        alt={name}
        loading="lazy"
        decoding="async"
        onError={() => setFailed(true)}
        className="h-full w-full object-cover"
      />
    </div>
  );
}

/**
 * 13. `personRail` — Popular People Horizontal Rail (Spec §3.1)
 * - Desktop: 104px card, 88×88px circular avatar; <660px: 92px card, 76×76px avatar
 * - Clicking pushes `person` route via `onOpenItem`
 */
export function PersonRailStyle({
  items,
  section,
  onOpenItem,
}: BoardStyleProps) {
  return (
    <div data-testid="board-style-personRail">
      <BoardHorizontalRail ariaLabel={section.title} arrowTop={52}>
        {items.map((item) => (
          <button
            key={item.key}
            type="button"
            data-board-card="true"
            onClick={() => onOpenItem(item)}
            className="group w-[92px] shrink-0 snap-start cursor-pointer select-none text-center outline-none @min-[660px]/main:w-[104px]"
          >
            <PersonAvatarCircle name={item.title} src={item.posterUrl} />
            <div className="mt-2 space-y-0.5">
              <div className="truncate text-[14px] font-semibold leading-[20px] text-fg group-hover:text-accent">
                {item.title}
              </div>
              {item.subtitle && (
                <div className="truncate text-[12px] leading-[16px] text-fg-muted">
                  {item.subtitle}
                </div>
              )}
            </div>
          </button>
        ))}
      </BoardHorizontalRail>
    </div>
  );
}
