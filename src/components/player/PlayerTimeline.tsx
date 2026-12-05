import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type RefObject } from "react";
import { resolveRexImageUrl } from "@/lib/rexImg";
import type { ChapterInfo, SeekableRange, SegmentInfo, ThumbnailCapabilityDto, TrickplaySpecDto } from "@/types/player";
import type { Dictionary } from "@/i18n";
import { segmentColors, segmentKind } from "./skipStateMachine";

export function formatTime(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "00:00";
  const total = Math.floor(seconds);
  const pad = (n: number) => String(n).padStart(2, "0");
  const h = Math.floor(total / 3600);
  const m = pad(Math.floor((total % 3600) / 60));
  const s = pad(total % 60);
  return h ? `${pad(h)}:${m}:${s}` : `${m}:${s}`;
}

export function trickplayFrame(spec: TrickplaySpecDto, time: number) {
  const { intervalMs, thumbnailCount, tileWidth, tileHeight, tileUrlTemplate } = spec;
  if (Math.min(intervalMs, thumbnailCount, tileWidth, tileHeight, spec.width, spec.height) <= 0) return null;
  const index = Math.max(0, Math.min(thumbnailCount - 1, Math.floor(time * 1000 / intervalMs)));
  const perTile = tileWidth * tileHeight;
  const local = index % perTile;
  const url = resolveRexImageUrl(tileUrlTemplate.replace("{tileIndex}", String(Math.floor(index / perTile))));
  if (!url) return null;
  return { url, column: local % tileWidth, row: Math.floor(local / tileWidth), columns: tileWidth, rows: tileHeight };
}
type PreviewFrame = NonNullable<ReturnType<typeof trickplayFrame>>;
type PreviewCache = { loaded: Set<string>; failed: Set<string>; misses: number };
const emptyCache = (): PreviewCache => ({ loaded: new Set(), failed: new Set(), misses: 0 });

function useThumbnail(time: number | null, thumbnails: ThumbnailCapabilityDto | undefined, generation: number) {
  const [revision, refresh] = useState(0);
  const [sample, setSample] = useState<{ time: number; generation: number } | null>(null);
  const cacheRef = useRef({ generation, cache: emptyCache() });
  const latestTime = useRef(time);
  latestTime.current = time;
  if (cacheRef.current.generation !== generation) cacheRef.current = { generation, cache: emptyCache() };
  const { cache } = cacheRef.current;
  const hovering = time !== null && Boolean(thumbnails);
  useEffect(() => {
    if (!hovering) {
      setSample(null);
      return;
    }
    const timer = window.setInterval(() => {
      const time = latestTime.current;
      if (time !== null) setSample((last) => last?.generation === generation && last.time === time ? last : { time, generation });
    }, 60);
    return () => window.clearInterval(timer);
  }, [hovering, generation]);

  const currentTime = time !== null && sample?.generation === generation ? sample.time : null;
  function choose(at: number | null): PreviewFrame | null {
    if (at === null || !thumbnails || thumbnails.mode === "none") return null;
    const trick = thumbnails.trickplay && cache.misses < 2 ? trickplayFrame(thumbnails.trickplay, at) : null;
    if (trick && !cache.failed.has(trick.url)) return trick;
    const chapter = thumbnails.chapterThumbs.reduce<typeof thumbnails.chapterThumbs[number] | undefined>(
      (best, entry) => entry.startSec <= at && (!best || entry.startSec > best.startSec) ? entry : best, undefined,
    );
    const url = resolveRexImageUrl(chapter?.imageUrl);
    return url && !cache.failed.has(url) ? { url, column: 0, row: 0, columns: 1, rows: 1 } : null;
  }
  const candidate = choose(currentTime);
  const candidateUrl = candidate?.url;
  const isTrick = candidateUrl?.includes("/trickplay/") || (candidate?.columns ?? 1) > 1 || (candidate?.rows ?? 1) > 1;
  useEffect(() => {
    if (!candidateUrl || cache.loaded.has(candidateUrl) || cache.failed.has(candidateUrl)) return;
    const image = new Image();
    let active = true;
    let timeout = 0;
    const finish = (ok: boolean) => {
      if (!active || cacheRef.current.cache !== cache) return;
      active = false;
      window.clearTimeout(timeout);
      if (ok) {
        cache.loaded.add(candidateUrl);
        if (isTrick) cache.misses = 0;
      } else {
        cache.failed.add(candidateUrl);
        if (isTrick) cache.misses++;
      }
      refresh((n) => n + 1);
    };
    timeout = window.setTimeout(() => finish(false), 1800);
    image.onload = () => finish(true);
    image.onerror = () => finish(false);
    image.src = candidateUrl;
    return () => {
      const pending = active;
      active = false;
      window.clearTimeout(timeout);
      image.onload = image.onerror = null;
      if (pending) image.removeAttribute("src");
    };
  }, [candidateUrl, cache, isTrick, revision]);
  const frame = choose(time);
  return frame && cache.loaded.has(frame.url) ? frame : null;
}

interface PlayerTimelineProps {
  position: number;
  duration: number;
  seekableRanges: SeekableRange[];
  chapters: ChapterInfo[];
  segments: SegmentInfo[];
  thumbnails?: ThumbnailCapabilityDto;
  generation: number;
  t: Dictionary["player"];
  onSeekCommit: (targetSeconds: number) => void;
  onPreview: (target: number | null) => void;
  cancelRef: RefObject<(() => boolean) | null>;
}
export function PlayerTimeline({ position, duration, seekableRanges, chapters, segments, thumbnails, generation, t, onSeekCommit, onPreview, cancelRef }: PlayerTimelineProps) {
  const track = useRef<HTMLDivElement>(null);
  const preview = useRef<HTMLDivElement>(null);
  const pointer = useRef<number | null>(null);
  const [drag, setDrag] = useState<number | null>(null);
  const [hover, setHover] = useState<number | null>(null);
  const [half, setHalf] = useState(52);
  const [trackWidth, setTrackWidth] = useState(0);
  const time = drag ?? hover;
  const frame = useThumbnail(time, thumbnails, generation);
  const limit = (value: number) => Math.max(0, Math.min(duration || 0, value));
  const pct = (value: number) => duration > 0 ? 100 * limit(value) / duration : 0;
  const played = drag ?? limit(position);
  const getTime = (x: number) => {
    const rect = track.current?.getBoundingClientRect();
    return rect && rect.width > 0 ? limit((x - rect.left) / rect.width * duration) : 0;
  };
  const release = () => {
    const id = pointer.current;
    pointer.current = null;
    if (id !== null && track.current?.hasPointerCapture?.(id)) track.current.releasePointerCapture(id);
  };
  const cancel = useCallback(() => {
    const dragging = pointer.current !== null;
    release();
    setDrag(null);
    setHover(null);
    if (dragging) onPreview(null);
    return dragging;
  }, [onPreview]);
  useEffect(() => {
    cancelRef.current = cancel;
    window.addEventListener("blur", cancel);
    return () => {
      cancelRef.current = null;
      window.removeEventListener("blur", cancel);
    };
  }, [cancel, cancelRef]);
  useEffect(() => { cancel(); }, [cancel, generation]);
  useLayoutEffect(() => {
    const node = track.current;
    if (!node) return;
    const resize = () => setTrackWidth(node.getBoundingClientRect().width);
    resize();
    const observer = new ResizeObserver(resize);
    observer.observe(node);
    return () => observer.disconnect();
  }, []);
  const atChapter = (target: number) => chapters.reduce<ChapterInfo | undefined>((best, chapter) =>
    chapter.start <= target && (chapter.end == null || chapter.end > target) && (!best || best.start < chapter.start) ? chapter : best, undefined);
  const chapter = time !== null ? atChapter(time) : undefined;
  const segment = time !== null ? segments.find((range) => range.start <= time && time < range.end) : undefined;
  useLayoutEffect(() => {
    const width = preview.current?.getBoundingClientRect().width;
    if (width) setHalf(width / 2);
  }, [time, frame?.url, chapter?.id, segment?.id]);

  const rangeStyle = ({ start, end }: SeekableRange): CSSProperties => ({ left: `${pct(start)}%`, width: `${Math.max(0, pct(end) - pct(start))}%` });
  const marks = chapters.filter((chapter) => chapter.start > 0 && chapter.start < duration).sort((a, b) => a.start - b.start);
  return <div ref={track} data-testid="player-timeline" data-player-slider role="slider" tabIndex={0}
    aria-label={t.timeline.ariaLabel} aria-valuemin={0} aria-valuemax={Math.floor(duration || 0)}
    aria-valuenow={Math.floor(played)} aria-valuetext={[formatTime(played), atChapter(played)?.title].filter(Boolean).join(" · ")}
    aria-disabled={duration <= 0} data-dragging={drag !== null} className="player-timeline"
    onPointerMove={(event) => {
      if (duration <= 0) return;
      const next = getTime(event.clientX);
      setHover(next);
      if (pointer.current === event.pointerId) { setDrag(next); onPreview(next); }
    }}
    onPointerLeave={() => setHover(null)}
    onPointerDown={(event) => {
      if (duration <= 0 || event.button !== 0 || pointer.current !== null) return;
      pointer.current = event.pointerId;
      event.currentTarget.setPointerCapture?.(event.pointerId);
      const next = getTime(event.clientX);
      setDrag(next);
      onPreview(next);
    }}
    onPointerUp={(event) => {
      if (pointer.current !== event.pointerId) return;
      const next = getTime(event.clientX);
      release();
      setDrag(null);
      onPreview(null);
      onSeekCommit(next);
    }}
    onPointerCancel={cancel} onLostPointerCapture={() => { if (pointer.current !== null) cancel(); }}
    onKeyDown={(event) => {
      const step = event.shiftKey ? 30 : 5;
      const targets: Record<string, number> = { ArrowLeft: played - step, ArrowRight: played + step, Home: 0, End: duration };
      if (!(event.key in targets) || duration <= 0) return;
      event.stopPropagation();
      event.preventDefault();
      if (pointer.current === null) onSeekCommit(limit(targets[event.key]));
    }}>
    <div className="player-timeline-track" data-testid="timeline-base">
      {seekableRanges.map((range, index) => <i className="timeline-buffer" data-testid="timeline-buffer" key={index} style={rangeStyle(range)} />)}
      {segments.map((entry) => <i key={entry.id} className="timeline-segment" data-testid={`timeline-segment-${entry.id}`}
        style={{ ...rangeStyle(entry), backgroundColor: segmentColors[segmentKind(entry.kind)] }} />)}
      <i className="timeline-played" data-testid="timeline-played" style={{ width: `${pct(played)}%` }} />
      {segments.filter((entry) => entry.start < played).map((entry) => <i key={entry.id} className="timeline-segment-edge"
        style={{ ...rangeStyle({ ...entry, end: Math.min(played, entry.end) }), backgroundColor: segmentColors[segmentKind(entry.kind)] }} />)}
    </div>
    {marks.map((chapter, index) => {
      const near = [marks[index - 1], marks[index + 1]].some((other) => other && Math.abs(other.start - chapter.start) * trackWidth / duration < 12);
      return <i key={chapter.id} data-testid={`timeline-chapter-${chapter.id}`} className="timeline-chapter"
        data-crowded={near} style={{ left: `${pct(chapter.start)}%` }} />;
    })}
    <i className="timeline-thumb" style={{ left: `${pct(played)}%` }} />
    {time !== null && duration > 0 && <div ref={preview} className="timeline-preview rex-player-glass-soft"
      data-testid="timeline-preview" data-image={Boolean(frame)}
      style={{ left: `clamp(${frame ? 84 : half}px, ${pct(time)}%, calc(100% - ${frame ? 84 : half}px))` }}>
      {frame && <div data-testid="timeline-preview-thumb" className="timeline-preview-image" style={{
        width: 160, height: 90, backgroundImage: `url("${frame.url}")`,
        backgroundSize: frame.columns === 1 && frame.rows === 1 ? "cover" : `${frame.columns * 160}px ${frame.rows * 90}px`,
        backgroundPosition: frame.columns === 1 && frame.rows === 1 ? "center" : `${-frame.column * 160}px ${-frame.row * 90}px`,
      }} />}
      <strong>{formatTime(time)}</strong>
      {(chapter?.title || segment) && <small>{chapter?.title}{segment && <>
        {" "}<i style={{ backgroundColor: segmentColors[segmentKind(segment.kind)] }} />{" "}{t.skip.kind[segmentKind(segment.kind)]}
      </>}</small>}
    </div>}
  </div>;
}
