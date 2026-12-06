import { useRef, useState } from "react";
import {
  CheckCircleIcon,
  EyeOffIcon,
  MoreHorizontalIcon,
  PlayFillIcon,
  ResumeIcon,
  SpinnerIcon,
} from "@/design-system/icons";
import { RexImage } from "@/components/media/RexImage";
import { FloatingMenu, type MenuItemSpec } from "@/components/ui/Menu";
import { ProgressBar } from "@/components/ui/Primitives";
import { dictionaries } from "@/i18n";
import {
  computeProgressPercent,
  formatDuration,
  formatRemaining,
  formatWatchedPosition,
} from "@/lib/format";
import { useAppStore } from "@/stores/appStore";
import type { ItemDto } from "@/types/phase1";

export interface ProgressThumbCardProps {
  item: ItemDto;
  variant?: "resume" | "nextUp";
  busy?: boolean;
  width?: number;
  onPlay: (item: ItemDto, fromStart?: boolean) => void;
  onOpenDetail: (item: ItemDto) => void;
  onMarkPlayed?: (item: ItemDto) => void;
  onHideFromResume?: (item: ItemDto) => void;
}

export function ProgressThumbCard({
  item,
  variant = "resume",
  busy = false,
  width,
  onPlay,
  onOpenDetail,
  onMarkPlayed,
  onHideFromResume,
}: ProgressThumbCardProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];

  const [menuPoint, setMenuPoint] = useState<{ x: number; y: number } | null>(
    null,
  );
  const [anchorRect, setAnchorRect] = useState<DOMRect | null>(null);
  const moreRef = useRef<HTMLButtonElement | null>(null);

  const isEpisode = item.itemType === "Episode";
  const imageSrc = isEpisode
    ? item.images.primaryUrl ?? item.images.backdropUrl
    : item.images.backdropUrl ?? item.images.primaryUrl;

  const ud = item.userData;
  const pct = computeProgressPercent(
    ud?.playbackPositionTicks,
    item.runTimeTicks,
    ud?.playedPercentage,
  );
  const resumeLabel =
    formatRemaining(item.runTimeTicks, ud?.playbackPositionTicks, locale) ||
    formatWatchedPosition(ud?.playbackPositionTicks, locale);

  const primaryTitle = isEpisode ? item.seriesName ?? item.name : item.name;
  const epCode =
    isEpisode && item.parentIndexNumber != null && item.indexNumber != null
      ? `S${item.parentIndexNumber} · E${item.indexNumber}`
      : null;
  const subtitle = isEpisode
    ? [epCode, item.name].filter(Boolean).join(" · ")
    : [item.productionYear, formatDuration(item.runTimeTicks, locale)]
        .filter(Boolean)
        .join(" · ");

  const menuItems: MenuItemSpec[] = [
    {
      id: "resume",
      label:
        variant === "nextUp" ? t.browse.quickPlay : t.watch.menu.resume,
      icon: <PlayFillIcon size={14} />,
      onSelect: () => onPlay(item, false),
    },
    ...(variant === "resume"
      ? [
          {
            id: "fromStart",
            label: t.watch.menu.playFromStart,
            icon: <ResumeIcon size={14} />,
            onSelect: () => onPlay(item, true),
          },
        ]
      : []),
    {
      id: "detail",
      label: t.watch.menu.viewDetails,
      onSelect: () => onOpenDetail(item),
    },
    ...(onMarkPlayed
      ? [
          {
            id: "markPlayed",
            label: t.watch.menu.markPlayed,
            sublabel: t.detail.markPlayedHint,
            icon: <CheckCircleIcon size={14} />,
            dividerBefore: true,
            onSelect: () => onMarkPlayed(item),
          },
        ]
      : []),
    ...(variant === "resume" && onHideFromResume
      ? [
          {
            id: "hide",
            label: t.watch.menu.hideFromResume,
            icon: <EyeOffIcon size={14} />,
            onSelect: () => onHideFromResume(item),
          },
        ]
      : []),
  ];

  return (
    <>
      <div
        data-focus-key={`resume:${item.id}`}
        style={width ? { width, minWidth: width } : undefined}
        onContextMenu={(e) => {
          e.preventDefault();
          setAnchorRect(null);
          setMenuPoint({ x: e.clientX, y: e.clientY });
        }}
        className="rex-poster-card group shrink-0 select-none text-left"
      >
        {/* 16:9 Thumbnail — clicking plays immediately */}
        <div
          role="button"
          tabIndex={0}
          onClick={() => onPlay(item, false)}
          onKeyDown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              onPlay(item, false);
            }
          }}
          className="rex-poster-frame relative aspect-video w-full cursor-pointer overflow-hidden rounded-card border border-line bg-group outline-none"
        >
          <RexImage
            src={imageSrc}
            alt={primaryTitle}
            fallbackTitle={primaryTitle}
            fallbackMode="backdrop"
            className="rex-poster-img object-cover"
          />

          {/* Bottom gradient scrim */}
          <div
            className="pointer-events-none absolute inset-x-0 bottom-0 h-[45%]"
            style={{
              background:
                "linear-gradient(to top, rgb(0 0 0 / 0.65), transparent)",
            }}
          />

          {/* Top-right more button */}
          <button
            ref={moreRef}
            type="button"
            aria-label={t.common.more}
            onClick={(e) => {
              e.stopPropagation();
              setMenuPoint(null);
              setAnchorRect(e.currentTarget.getBoundingClientRect());
            }}
            className="rex-glass absolute right-2 top-2 flex h-7 w-7 cursor-pointer items-center justify-center rounded-full text-fg opacity-0 transition-opacity duration-[140ms] group-hover:opacity-100 group-focus-within:opacity-100"
          >
            <MoreHorizontalIcon size={15} />
          </button>

          {/* Center play or loading spinner */}
          <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
            {busy ? (
              <div className="rex-glass flex h-11 w-11 items-center justify-center rounded-full text-fg">
                <SpinnerIcon size={20} />
              </div>
            ) : (
              <div className="rex-glass flex h-11 w-11 items-center justify-center rounded-full text-fg opacity-0 transition-opacity duration-[140ms] group-hover:opacity-100">
                <PlayFillIcon size={18} className="ml-0.5" />
              </div>
            )}
          </div>

          {/* Playback time or Up Next pill */}
          <div className="pointer-events-none absolute bottom-2.5 left-2.5">
            {variant === "nextUp" ? (
              <span className="inline-flex h-5 items-center rounded-[6px] bg-accent px-1.5 text-[11px] font-semibold text-on-accent">
                {t.detail.upNext}
              </span>
            ) : resumeLabel ? (
              <span
                className="text-[12px] font-medium text-white tabular-nums"
                style={{ textShadow: "0 1px 4px rgb(0 0 0 / 0.7)" }}
              >
                {resumeLabel}
              </span>
            ) : null}
          </div>

          {/* Flush bottom 4px progress bar */}
          {variant === "resume" && pct > 0 && (
            <div className="pointer-events-none absolute inset-x-0 bottom-0">
              <ProgressBar
                percent={pct}
                height={4}
                onMedia
                className="rounded-none"
              />
            </div>
          )}
        </div>

        {/* Title & subtitle — clicking opens detail */}
        <button
          type="button"
          onClick={() => onOpenDetail(item)}
          className="mt-2 block w-full cursor-pointer text-left outline-none"
        >
          <div className="truncate text-[14px] font-semibold leading-[20px] text-fg group-hover:text-accent">
            {primaryTitle}
          </div>
          {subtitle && (
            <div className="mt-0.5 truncate text-[12px] leading-[16px] text-fg-muted tabular-nums">
              {subtitle}
            </div>
          )}
        </button>
      </div>

      <FloatingMenu
        open={Boolean(menuPoint || anchorRect)}
        onClose={() => {
          setMenuPoint(null);
          setAnchorRect(null);
        }}
        point={menuPoint}
        anchorRect={anchorRect}
        align="right"
        items={menuItems}
      />
    </>
  );
}
