import { useEffect, useState } from "react";
import {
  ChevronLeftIcon,
  ChevronRightIcon,
  StarFillIcon,
} from "@/design-system/icons";
import { RexImage } from "@/components/media/RexImage";
import { Button } from "@/components/ui/Primitives";
import { dictionaries } from "@/i18n";
import { useReducedMotion } from "@/stores/appStore";
import type { BoardStyleProps } from "@/components/board/styles/types";

/**
 * 1. `banner` — Featured Banner (Spec §3.1)
 * - Desktop: 2.8:1 (min 240px, max 400px), rounded-panel (20px)
 * - <660px: 16:9, rounded-card (14px), hides overview
 * - Variant: "carousel" (default, max 6 slides, 6500ms auto-rotate pausing on hover/focus/reduced-motion) | "single"
 */
export function BannerStyle({
  items,
  locale,
  variant = "carousel",
  onOpenItem,
}: BoardStyleProps) {
  const t = dictionaries[locale];
  const reducedMotion = useReducedMotion();
  const isSingle = variant === "single";
  const slides = isSingle ? items.slice(0, 1) : items.slice(0, 6);
  const [activeIdx, setActiveIdx] = useState(0);
  const [paused, setPaused] = useState(false);

  const safeIdx = slides.length > 0 ? activeIdx % slides.length : 0;
  const current = slides[safeIdx];

  useEffect(() => {
    if (isSingle || slides.length <= 1 || paused || reducedMotion) return;
    const id = window.setInterval(() => {
      setActiveIdx((i) => (i + 1) % slides.length);
    }, 6500);
    return () => window.clearInterval(id);
  }, [isSingle, slides.length, paused, reducedMotion]);

  if (!current) return null;

  const goPrev = () =>
    setActiveIdx((i) => (i - 1 + slides.length) % slides.length);
  const goNext = () => setActiveIdx((i) => (i + 1) % slides.length);

  return (
    <div
      data-testid="board-style-banner"
      data-variant={variant}
      className="rex-page-pad"
    >
      <div
        onMouseEnter={() => setPaused(true)}
        onMouseLeave={() => setPaused(false)}
        onFocusCapture={() => setPaused(true)}
        onBlurCapture={() => setPaused(false)}
        className="group relative aspect-video w-full overflow-hidden rounded-card border border-line bg-surface @min-[660px]/main:aspect-[2.8/1] @min-[660px]/main:min-h-[240px] @min-[660px]/main:max-h-[400px] @min-[660px]/main:rounded-panel"
      >
        <RexImage
          src={current.backdropUrl ?? current.posterUrl}
          alt={current.title}
          fallbackTitle={current.title}
          fallbackMode="backdrop"
          className="object-cover"
        />

        {/* High-contrast left-to-right + bottom gradient scrim (>= 4.5:1) */}
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-0"
          style={{
            background:
              "linear-gradient(90deg, rgb(10 14 22 / 0.86) 0%, rgb(10 14 22 / 0.56) 46%, rgb(10 14 22 / 0.12) 100%), linear-gradient(0deg, rgb(10 14 22 / 0.72) 0%, transparent 55%)",
          }}
        />

        {/* Content bottom-left */}
        <div className="absolute inset-x-0 bottom-0 flex flex-col justify-end p-5 text-white @min-[660px]/main:max-w-[62%] @min-[660px]/main:p-7">
          <h3 className="line-clamp-2 text-[20px] font-bold leading-[26px] tracking-[-0.01em] @min-[660px]/main:text-[28px] @min-[660px]/main:leading-[34px]">
            {current.title}
          </h3>

          <div className="mt-1.5 flex flex-wrap items-center gap-2 text-[12px] font-medium text-white/85 tabular-nums @min-[660px]/main:text-[14px]">
            {current.year != null && <span>{current.year}</span>}
            {current.subtitle && (
              <>
                {current.year != null && <span aria-hidden="true">·</span>}
                <span className="truncate">{current.subtitle}</span>
              </>
            )}
            {current.rating != null && (
              <>
                {(current.year != null || current.subtitle) && (
                  <span aria-hidden="true">·</span>
                )}
                <span className="inline-flex items-center gap-1">
                  <StarFillIcon size={12} className="text-warning" />
                  <span>{current.rating.toFixed(1)}</span>
                </span>
              </>
            )}
          </div>

          {current.overview && (
            <p className="mt-2 hidden line-clamp-2 text-[14px] leading-[22px] text-white/80 @min-[660px]/main:block">
              {current.overview}
            </p>
          )}

          <div className="mt-3.5 flex items-center gap-2.5">
            <Button
              variant="primary"
              size="sm"
              onClick={() => onOpenItem(current)}
            >
              {t.board.editor.viewDetails}
            </Button>
          </div>
        </div>

        {/* Carousel controls */}
        {!isSingle && slides.length > 1 && (
          <>
            <button
              type="button"
              aria-label={t.common.back}
              onClick={goPrev}
              className="rex-glass absolute left-3 top-1/2 z-20 flex h-9 w-9 -translate-y-1/2 cursor-pointer items-center justify-center rounded-full text-fg opacity-0 transition-opacity duration-[140ms] group-hover:opacity-100 focus-visible:opacity-100"
            >
              <ChevronLeftIcon size={16} />
            </button>
            <button
              type="button"
              aria-label={t.common.forward}
              onClick={goNext}
              className="rex-glass absolute right-3 top-1/2 z-20 flex h-9 w-9 -translate-y-1/2 cursor-pointer items-center justify-center rounded-full text-fg opacity-0 transition-opacity duration-[140ms] group-hover:opacity-100 focus-visible:opacity-100"
            >
              <ChevronRightIcon size={16} />
            </button>

            {/* Bottom-right indicator dots */}
            <div
              role="tablist"
              aria-label="Banner slides"
              className="absolute bottom-4 right-5 z-20 flex items-center gap-1.5"
            >
              {slides.map((s, idx) => {
                const active = idx === safeIdx;
                return (
                  <button
                    key={s.key}
                    type="button"
                    role="tab"
                    aria-selected={active}
                    aria-label={s.title}
                    onClick={() => setActiveIdx(idx)}
                    className={`h-2 cursor-pointer rounded-full transition-all duration-[180ms] ${
                      active
                        ? "w-5 bg-white"
                        : "w-2 bg-white/45 hover:bg-white/75"
                    }`}
                  />
                );
              })}
            </div>
          </>
        )}
      </div>
    </div>
  );
}
