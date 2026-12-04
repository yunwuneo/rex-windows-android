import { useRef, useState } from "react";
import type { SeekableRange } from "@/types/player";

interface PlayerTimelineProps {
  position: number;
  duration: number;
  seekableRanges: SeekableRange[];
  onSeekCommit: (targetSeconds: number) => void;
}

export function formatTime(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "00:00";
  const total = Math.floor(seconds);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const pad = (n: number) => n.toString().padStart(2, "0");
  return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${pad(m)}:${pad(s)}`;
}

export function PlayerTimeline({
  position,
  duration,
  seekableRanges,
  onSeekCommit,
}: PlayerTimelineProps) {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const [draggingValue, setDraggingValue] = useState<number | null>(null);
  const [hoverTime, setHoverTime] = useState<number | null>(null);
  const [hoverPercent, setHoverPercent] = useState<number>(0);

  const safeDuration = duration > 0 ? duration : 0;
  const displayedPos = draggingValue ?? position;
  const playedPct =
    safeDuration > 0 ? Math.min(100, Math.max(0, (displayedPos / safeDuration) * 100)) : 0;

  const clientXToSeconds = (clientX: number): { time: number; pct: number } => {
    const rect = trackRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0 || safeDuration <= 0) {
      return { time: 0, pct: 0 };
    }
    const ratio = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    return { time: ratio * safeDuration, pct: ratio * 100 };
  };

  return (
    <div
      ref={trackRef}
      role="slider"
      tabIndex={0}
      aria-label="Timeline"
      aria-valuemin={0}
      aria-valuemax={Math.floor(safeDuration)}
      aria-valuenow={Math.floor(displayedPos)}
      className="group relative flex h-[24px] flex-1 cursor-pointer items-center outline-none"
      onPointerMove={(e) => {
        const { time, pct } = clientXToSeconds(e.clientX);
        setHoverTime(time);
        setHoverPercent(pct);
        if (draggingValue !== null) {
          setDraggingValue(time);
        }
      }}
      onPointerLeave={() => {
        setHoverTime(null);
      }}
      onPointerDown={(e) => {
        if (safeDuration <= 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        const { time } = clientXToSeconds(e.clientX);
        setDraggingValue(time);
      }}
      onPointerUp={(e) => {
        if (draggingValue === null) return;
        const { time } = clientXToSeconds(e.clientX);
        setDraggingValue(null);
        if (e.currentTarget.hasPointerCapture(e.pointerId)) {
          e.currentTarget.releasePointerCapture(e.pointerId);
        }
        onSeekCommit(time);
      }}
      onPointerCancel={() => {
        setDraggingValue(null);
      }}
      onKeyDown={(e) => {
        if (safeDuration <= 0) return;
        if (e.key === "ArrowLeft") {
          e.preventDefault();
          e.stopPropagation();
          onSeekCommit(Math.max(0, position - 5));
        } else if (e.key === "ArrowRight") {
          e.preventDefault();
          e.stopPropagation();
          onSeekCommit(Math.min(safeDuration, position + 5));
        }
      }}
    >
      {/* Hover preview pill */}
      {hoverTime !== null && safeDuration > 0 && (
        <div
          className="pointer-events-none absolute -top-8 -translate-x-1/2 rounded-[6px] bg-black/80 px-2 py-0.5 text-[11px] font-medium text-white tabular-nums shadow"
          style={{ left: `clamp(28px, ${hoverPercent}%, calc(100% - 28px))` }}
        >
          {formatTime(hoverTime)}
        </div>
      )}

      {/* Visual 4px track */}
      <div className="relative h-[4px] w-full overflow-hidden rounded-full bg-white/20 transition-[height] duration-150 group-hover:h-[6px]">
        {/* Buffered ranges */}
        {safeDuration > 0 &&
          seekableRanges.map((range, idx) => {
            const left = Math.max(0, (range.start / safeDuration) * 100);
            const width = Math.max(
              0,
              Math.min(100 - left, ((range.end - range.start) / safeDuration) * 100),
            );
            return (
              <div
                key={idx}
                className="absolute top-0 h-full bg-white/30"
                style={{ left: `${left}%`, width: `${width}%` }}
              />
            );
          })}

        {/* Played segment */}
        <div
          className="absolute left-0 top-0 h-full rounded-full"
          style={{
            width: `${playedPct}%`,
            backgroundColor: "var(--player-accent)",
          }}
        />
      </div>

      {/* Thumb */}
      <div
        className="pointer-events-none absolute top-1/2 h-3 w-3 -translate-x-1/2 -translate-y-1/2 rounded-full bg-white opacity-0 shadow transition-opacity duration-150 group-hover:opacity-100"
        style={{
          left: `${playedPct}%`,
          opacity: draggingValue !== null ? 1 : undefined,
        }}
      />
    </div>
  );
}
