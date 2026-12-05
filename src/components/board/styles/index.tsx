import type { ComponentType } from "react";
import { Skeleton } from "@/components/ui/Primitives";
import type { BoardWidgetStyle } from "@/types/phase4";
import { BackdropFeatureStyle } from "@/components/board/styles/BackdropFeatureStyle";
import { BannerStyle } from "@/components/board/styles/BannerStyle";
import { CoverStyle } from "@/components/board/styles/CoverStyle";
import { FullWidthBackdropStyle } from "@/components/board/styles/FullWidthBackdropStyle";
import { FullWidthPosterStyle } from "@/components/board/styles/FullWidthPosterStyle";
import { FullWidthWatchProgressStyle } from "@/components/board/styles/FullWidthWatchProgressStyle";
import { ListCompactStyle } from "@/components/board/styles/ListCompactStyle";
import { ListStyle } from "@/components/board/styles/ListStyle";
import { PersonRailStyle } from "@/components/board/styles/PersonRailStyle";
import { PosterCollageStyle } from "@/components/board/styles/PosterCollageStyle";
import { PosterWallStyle } from "@/components/board/styles/PosterWallStyle";
import { StackEditorialStyle } from "@/components/board/styles/StackEditorialStyle";
import { StackStyle } from "@/components/board/styles/StackStyle";
import type { BoardStyleProps } from "@/components/board/styles/types";

export type { BoardStyleProps };

/**
 * Exhaustive registry of all 13 `BoardWidgetStyle` renderers.
 */
export const BOARD_STYLE_REGISTRY: Record<
  BoardWidgetStyle,
  ComponentType<BoardStyleProps>
> = {
  banner: BannerStyle,
  stack: StackStyle,
  stackEditorial: StackEditorialStyle,
  posterCollage: PosterCollageStyle,
  cover: CoverStyle,
  list: ListStyle,
  listCompact: ListCompactStyle,
  posterWall: PosterWallStyle,
  backdropFeature: BackdropFeatureStyle,
  fullWidthBackdrop: FullWidthBackdropStyle,
  fullWidthPoster: FullWidthPosterStyle,
  fullWidthWatchProgress: FullWidthWatchProgressStyle,
  personRail: PersonRailStyle,
};

/**
 * Geometry-accurate loading skeleton matching each `BoardWidgetStyle` + `variant` (Spec §3.1).
 */
export function BoardStyleSkeleton({
  style,
  variant,
}: {
  style: BoardWidgetStyle;
  variant?: string;
}) {
  switch (style) {
    case "banner":
      return (
        <div className="rex-page-pad">
          <Skeleton className="aspect-video w-full rounded-card @min-[660px]/main:aspect-[2.8/1] @min-[660px]/main:min-h-[240px] @min-[660px]/main:max-h-[400px] @min-[660px]/main:rounded-panel" />
        </div>
      );

    case "stack":
      return (
        <div className="rex-page-pad grid grid-cols-[repeat(auto-fill,minmax(200px,1fr))] gap-4 @min-[660px]/main:grid-cols-[repeat(auto-fill,minmax(240px,1fr))]">
          {Array.from({ length: 4 }).map((_, i) => (
            <div
              key={i}
              className="rounded-card border border-line bg-surface p-3 space-y-3"
            >
              <div className="grid grid-cols-2 gap-1">
                {Array.from({ length: 4 }).map((__, j) => (
                  <Skeleton key={j} className="aspect-[2/3] w-full rounded-[6px]" />
                ))}
              </div>
              <Skeleton className="h-4 w-2/3" />
            </div>
          ))}
        </div>
      );

    case "stackEditorial":
      return (
        <div className="rex-page-pad grid grid-cols-1 gap-4 @min-[660px]/main:grid-cols-[repeat(auto-fill,minmax(380px,1fr))]">
          {Array.from({ length: 2 }).map((_, i) => (
            <div
              key={i}
              className="rounded-card border border-line bg-surface p-2.5 space-y-2.5"
            >
              <Skeleton className="aspect-[2/1] min-h-[200px] w-full rounded-[10px]" />
              <Skeleton className="h-4 w-1/2" />
            </div>
          ))}
        </div>
      );

    case "posterCollage": {
      const count = variant === "4x2" ? 8 : 12;
      return (
        <div className="rex-page-pad grid grid-cols-3 gap-2.5 @min-[660px]/main:grid-cols-4 @min-[920px]/main:gap-3">
          {Array.from({ length: count }).map((_, i) => (
            <Skeleton key={i} className="aspect-[2/3] w-full rounded-card" />
          ))}
        </div>
      );
    }

    case "cover": {
      const wide = variant === "wide";
      return (
        <div className="rex-page-pad flex gap-4 overflow-hidden">
          {Array.from({ length: wide ? 4 : 6 }).map((_, i) => (
            <div
              key={i}
              className={`shrink-0 space-y-2 ${wide ? "w-[280px]" : "w-[168px]"}`}
            >
              <Skeleton
                className={`w-full rounded-card ${
                  wide ? "aspect-video" : "aspect-[2/3]"
                }`}
              />
              <Skeleton className="h-4 w-3/4" />
              <Skeleton className="h-3 w-1/2" />
            </div>
          ))}
        </div>
      );
    }

    case "list":
      return (
        <div className="rex-page-pad grid grid-cols-2 gap-x-5 gap-y-2.5 @min-[660px]/main:grid-cols-3">
          {Array.from({ length: 6 }).map((_, i) => (
            <div
              key={i}
              className="grid h-[74px] grid-cols-[28px_44px_1fr] items-center gap-3 px-2"
            >
              <Skeleton className="h-5 w-5" />
              <Skeleton className="h-[66px] w-[44px] rounded-[6px]" />
              <div className="space-y-2">
                <Skeleton className="h-4 w-3/4" />
                <Skeleton className="h-3 w-1/2" />
              </div>
            </div>
          ))}
        </div>
      );

    case "listCompact":
      return (
        <div className="rex-page-pad">
          <div className="rex-card divide-y divide-line overflow-hidden">
            {Array.from({ length: 5 }).map((_, i) => (
              <div
                key={i}
                className="flex h-[56px] items-center justify-between gap-4 px-4"
              >
                <div className="flex items-center gap-3">
                  <Skeleton className="h-4 w-6" />
                  <Skeleton className="h-4 w-48" />
                </div>
                <Skeleton className="h-4 w-12" />
              </div>
            ))}
          </div>
        </div>
      );

    case "posterWall":
      return (
        <div className="rex-page-pad grid grid-flow-col grid-rows-2 gap-4 overflow-hidden">
          {Array.from({ length: 12 }).map((_, i) => (
            <div key={i} className="w-[142px] shrink-0 space-y-2">
              <Skeleton className="h-[213px] w-[142px] rounded-card" />
              <Skeleton className="h-3.5 w-3/4" />
              <Skeleton className="h-3 w-1/2" />
            </div>
          ))}
        </div>
      );

    case "backdropFeature":
      return (
        <div className="rex-page-pad flex gap-4 overflow-hidden">
          {Array.from({ length: 2 }).map((_, i) => (
            <div
              key={i}
              className="w-[min(66cqw,560px)] shrink-0 space-y-2.5"
            >
              <Skeleton className="aspect-video w-full rounded-card" />
              <Skeleton className="h-4 w-2/3" />
              <Skeleton className="h-3.5 w-full" />
            </div>
          ))}
        </div>
      );

    case "fullWidthBackdrop":
      return (
        <div className="rex-page-pad flex gap-4 overflow-hidden">
          {Array.from({ length: 3 }).map((_, i) => (
            <div key={i} className="w-[280px] shrink-0 space-y-2">
              <Skeleton className="aspect-video w-full rounded-card" />
              <Skeleton className="h-4 w-3/4" />
              <Skeleton className="h-3 w-1/2" />
            </div>
          ))}
        </div>
      );

    case "fullWidthWatchProgress":
      return (
        <div className="rex-page-pad flex gap-4 overflow-hidden">
          {Array.from({ length: 4 }).map((_, i) => (
            <div key={i} className="w-[240px] shrink-0 space-y-2">
              <Skeleton className="h-[135px] w-[240px] rounded-card" />
              <Skeleton className="h-4 w-3/4" />
              <Skeleton className="h-3 w-1/2" />
            </div>
          ))}
        </div>
      );

    case "personRail":
      return (
        <div className="rex-page-pad flex gap-4 overflow-hidden">
          {Array.from({ length: 8 }).map((_, i) => (
            <div
              key={i}
              className="flex w-[104px] shrink-0 flex-col items-center gap-2"
            >
              <Skeleton className="h-[88px] w-[88px] rounded-full" />
              <Skeleton className="h-3.5 w-16" />
              <Skeleton className="h-3 w-12" />
            </div>
          ))}
        </div>
      );

    case "fullWidthPoster":
    default:
      return (
        <div className="rex-page-pad flex gap-4 overflow-hidden">
          {Array.from({ length: 7 }).map((_, i) => (
            <div key={i} className="w-[148px] shrink-0 space-y-2">
              <Skeleton className="aspect-[2/3] w-full rounded-card" />
              <Skeleton className="h-3.5 w-3/4" />
              <Skeleton className="h-3 w-1/2" />
            </div>
          ))}
        </div>
      );
  }
}
