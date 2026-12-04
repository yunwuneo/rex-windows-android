import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { ChevronLeftIcon, ChevronRightIcon } from "@/design-system/icons";

export function Rail({
  title,
  action,
  children,
  arrowTopOffset = 90,
}: {
  title?: string;
  action?: ReactNode;
  children: ReactNode;
  arrowTopOffset?: number;
}) {
  const scrollerRef = useRef<HTMLDivElement | null>(null);
  const [canLeft, setCanLeft] = useState(false);
  const [canRight, setCanRight] = useState(false);

  const updateScrollState = useCallback(() => {
    const el = scrollerRef.current;
    if (!el) return;
    setCanLeft(el.scrollLeft > 4);
    setCanRight(el.scrollLeft + el.clientWidth < el.scrollWidth - 4);
  }, []);

  useEffect(() => {
    updateScrollState();
    const el = scrollerRef.current;
    if (!el) return;
    const ro = new ResizeObserver(updateScrollState);
    ro.observe(el);
    return () => ro.disconnect();
  }, [updateScrollState, children]);

  const scrollByPage = (dir: -1 | 1) => {
    const el = scrollerRef.current;
    if (!el) return;
    el.scrollBy({
      left: dir * Math.round(el.clientWidth * 0.8),
      behavior: "smooth",
    });
  };

  return (
    <section className="group/rail relative">
      {(title || action) && (
        <div className="rex-page-pad mb-3 flex items-center justify-between gap-3">
          {title && (
            <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
              {title}
            </h2>
          )}
          {action}
        </div>
      )}

      <div className="relative">
        <div
          ref={scrollerRef}
          onScroll={updateScrollState}
          onWheel={(e) => {
            // Only horizontal-scroll when Shift is pressed or native horizontal trackpad delta;
            // never hijack regular vertical wheel scrolling.
            if (e.shiftKey && Math.abs(e.deltaY) > 0 && scrollerRef.current) {
              e.preventDefault();
              scrollerRef.current.scrollLeft += e.deltaY;
            }
          }}
          className="rex-rail-scroll rex-page-pad flex gap-4 overflow-x-auto pb-2 pt-3"
          style={{
            scrollSnapType: "x proximity",
            maskImage:
              canLeft && canRight
                ? "linear-gradient(to right, transparent, black 24px, black calc(100% - 24px), transparent)"
                : canLeft
                  ? "linear-gradient(to right, transparent, black 24px, black 100%)"
                  : canRight
                    ? "linear-gradient(to right, black 0%, black calc(100% - 24px), transparent)"
                    : undefined,
          }}
        >
          {children}
        </div>

        {/* Left scroll arrow */}
        {canLeft && (
          <button
            type="button"
            aria-label="Scroll left"
            onClick={() => scrollByPage(-1)}
            style={{ top: arrowTopOffset }}
            className="rex-glass absolute left-3 z-20 flex h-8 w-8 -translate-y-1/2 cursor-pointer items-center justify-center rounded-full text-fg opacity-0 transition-opacity duration-[140ms] group-hover/rail:opacity-100"
          >
            <ChevronLeftIcon size={16} />
          </button>
        )}

        {/* Right scroll arrow */}
        {canRight && (
          <button
            type="button"
            aria-label="Scroll right"
            onClick={() => scrollByPage(1)}
            style={{ top: arrowTopOffset }}
            className="rex-glass absolute right-3 z-20 flex h-8 w-8 -translate-y-1/2 cursor-pointer items-center justify-center rounded-full text-fg opacity-0 transition-opacity duration-[140ms] group-hover/rail:opacity-100"
          >
            <ChevronRightIcon size={16} />
          </button>
        )}
      </div>
    </section>
  );
}
