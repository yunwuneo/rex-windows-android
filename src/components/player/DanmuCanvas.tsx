import { useEffect, useLayoutEffect, useRef } from "react";
import type { DanmuCommentDto } from "@/types/rexscript";

type DanmuMode = "scroll" | "top" | "bottom";
export interface ParsedDanmuItem {
  id: string;
  time: number;
  mode: DanmuMode;
  color: string;
  text: string;
  strokeColor: string;
}
export interface DanmuSettings {
  enabled: boolean;
  opacity: number;
  maxLines: number;
  lineSpacing: number;
  allowTop: boolean;
  allowBottom: boolean;
  allowScroll: boolean;
  convertFixedToScroll: boolean;
  keywordFilters: string[];
}

export function parseDanmu(comments: DanmuCommentDto[]): ParsedDanmuItem[] {
  return comments.flatMap(({ p, m }, index) => {
    const [at, type, rawColor] = p.split(",");
    const time = Number(at);
    const text = m.trim();
    if (!text || !at?.trim() || !Number.isFinite(time) || time < 0) return [];
    const value = Number(rawColor);
    const color = rawColor?.trim() && Number.isInteger(value) && value >= 0 && value <= 0xffffff ? value : 0xffffff;
    const luminance = ((color >> 16) * 299 + ((color >> 8) & 255) * 587 + (color & 255) * 114) / 1000;
    const mode: DanmuMode = type === "4" ? "bottom" : type === "5" ? "top" : "scroll";
    return [{ id: String(index), time, mode, color: `#${color.toString(16).padStart(6, "0")}`, text, strokeColor: luminance < 55 ? "#FFFFFF" : "#000000" }];
  }).sort((a,b) => a.time - b.time);
}

export function keywordMatcher(filters: string[]) {
  const predicates = filters.filter(Boolean).map((filter) => {
    const separator = filter.lastIndexOf("/");
    if (filter.startsWith("/") && separator > 0) {
      const pattern = filter.slice(1, separator);
      const flags = filter.slice(separator + 1);
      // Keep regex matching to simple branches, character classes and a single unbounded atom.
      // Group repetition, backreferences, lookarounds and multiple unbounded atoms can backtrack explosively.
      const atoms = pattern.replace(/\\./g, "x").replace(/\[(?:[^\]\\]|\\.)*\]/g, "x");
      const repetitions = atoms.match(/[*+{]/g)?.length ?? 0;
      if (pattern.length <= 128 && repetitions <= 1 && !/[(){}]/.test(atoms) && !/\\[1-9]/.test(pattern) && /^[imu]*$/.test(flags)) {
        try {
          const regex = new RegExp(pattern, flags.includes("i") ? flags : flags + "i");
          return (text: string) => regex.test(text.slice(0, 512));
        } catch { /* A malformed expression can still be used as a literal. */ }
      }
    }
    const needle = filter.toLowerCase();
    return (text: string) => text.toLowerCase().includes(needle);
  });
  return (item: ParsedDanmuItem) => predicates.some((matches) => matches(item.text));
}

export function danmuCursor(comments: ParsedDanmuItem[], time: number) {
  let low = 0;
  let high = comments.length;
  while (low < high) {
    const mid = (low + high) >>> 1;
    if (comments[mid].time < time) low = mid + 1;
    else high = mid;
  }
  return low;
}

export function effectiveDanmuMode(mode: DanmuMode, settings: DanmuSettings): DanmuMode | null {
  const effective = settings.convertFixedToScroll ? "scroll" : mode;
  const allowed = { top: settings.allowTop, bottom: settings.allowBottom, scroll: settings.allowScroll };
  return allowed[effective] ? effective : null;
}
type Visible = { item: ParsedDanmuItem; mode: DanmuMode; lane: number; x: number; width: number; speed: number; age: number };
export function availableDanmuLane(active: (Pick<Visible, "lane" | "x" | "width" | "mode"> & { speed?: number })[], mode: DanmuMode, width: number, lanes: number, speed = 0) {
  for (let i = 0; i < lanes; i++) {
    const lane = mode === "bottom" ? lanes - 1 - i : i;
    const clear = active.every((other) => {
      if (other.lane !== lane) return true;
      if (mode !== "scroll" || other.mode !== "scroll") return false;
      const tail = other.x + other.width;
      const gap = width - tail - 28;
      const previous = other.speed ?? speed;
      return gap >= 0 && (speed <= previous || (previous > 0 && tail / previous <= gap / (speed - previous)));
    });
    if (clear) return lane;
  }
  return -1;
}

export function DanmuCanvas({ comments, settings, position, rate, generation, paused, minimized, reducedMotion, dpi }: {
  comments: ParsedDanmuItem[]; settings: DanmuSettings; position: number; rate: number; generation: number;
  paused: boolean; minimized: boolean; reducedMotion: boolean; dpi: number;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const runtime = useRef({ position, rate, paused, minimized, reducedMotion, settings, comments });
  const clock = useRef({ position, stamp: performance.now(), paused, rate });
  const state = useRef({ active: [] as Visible[], cursor: 0, width: 0, height: 0 });
  const wakeFrames = useRef<(() => void) | null>(null);
  runtime.current = { position, rate, paused, minimized, reducedMotion, settings, comments };
  const enabled = settings.enabled && comments.length > 0;
  const fontSize = () => Math.round(Math.max(18, Math.min(26, state.current.height * 0.034)));
  const font = () => `600 ${fontSize()}px system-ui, "PingFang SC", "Microsoft YaHei UI", sans-serif`;
  const laneHeight = () => fontSize() + runtime.current.settings.lineSpacing;
  const countLanes = () => Math.min(runtime.current.settings.maxLines, Math.max(0,
    Math.floor((state.current.height - Math.max(112, state.current.height * 0.22) - 14) / laneHeight())));
  const draw = () => {
    const ctx = canvas.current?.getContext("2d");
    if (!ctx) return;
    const { width, height, active } = state.current;
    ctx.clearRect(0, 0, width, height);
    if (!runtime.current.settings.enabled || runtime.current.minimized) return;
    ctx.globalAlpha = runtime.current.settings.opacity;
    ctx.font = font();
    ctx.textBaseline = "top";
    ctx.lineWidth = 2.5;
    ctx.lineJoin = "round";
    for (const { item, x, lane } of active) {
      ctx.fillStyle = item.color;
      ctx.strokeStyle = item.strokeColor;
      const y = 14 + lane * laneHeight();
      ctx.strokeText(item.text, x, y);
      ctx.fillText(item.text, x, y);
    }
  };
  const reset = () => {
    state.current.active = [];
    state.current.cursor = danmuCursor(runtime.current.comments, runtime.current.position);
    const { position, paused, rate } = runtime.current;
    clock.current = { position, stamp: performance.now(), paused, rate };
    draw();
    wakeFrames.current?.();
  };
  useLayoutEffect(() => { reset(); }, [comments, generation, enabled, minimized]);
  useLayoutEffect(() => {
    const now = performance.now();
    const previous = clock.current;
    const predicted = previous.position + (previous.paused ? 0 : (now - previous.stamp) / 1000 * previous.rate);
    if (Math.abs(position - predicted) > 1.2 || position < clock.current.position - 0.1) reset();
    clock.current = { position, stamp: now, paused, rate };
  }, [position, paused, rate]);
  useLayoutEffect(() => {
    state.current.active = state.current.active.filter((entry) => entry.lane < countLanes() && effectiveDanmuMode(entry.item.mode, settings) === entry.mode);
    draw();
  }, [settings]);
  useLayoutEffect(() => {
    const node = canvas.current;
    if (!node) return;
    let media: MediaQueryList | undefined;
    const resize = () => {
      const { width, height } = node.getBoundingClientRect();
      const dpr = Math.min(window.devicePixelRatio || dpi / 96 || 1, 2);
      const previousWidth = state.current.width;
      state.current.width = width;
      state.current.height = height;
      node.width = Math.round(width * dpr);
      node.height = Math.round(height * dpr);
      const ctx = node.getContext("2d");
      ctx?.setTransform(dpr, 0, 0, dpr, 0, 0);
      if (ctx) ctx.font = font();
      state.current.active = state.current.active.filter((entry) => entry.lane < countLanes());
      for (const entry of state.current.active) {
        if (ctx) entry.width = ctx.measureText(entry.item.text).width;
        entry.speed = (width + entry.width) / 7.5;
        entry.x = entry.mode === "scroll" ? entry.x * width / (previousWidth || width || 1) : (width - entry.width) / 2;
      }
      draw();
    };
    const watchResolution = () => {
      media?.removeEventListener("change", watchResolution);
      media = window.matchMedia(`(resolution: ${window.devicePixelRatio || 1}dppx)`);
      media.addEventListener("change", watchResolution);
      resize();
    };
    const observer = new ResizeObserver(resize);
    observer.observe(node);
    watchResolution();
    return () => { observer.disconnect(); media?.removeEventListener("change", watchResolution); };
  }, [dpi]);
  useEffect(() => {
    if (!enabled || paused || minimized) return;
    const ctx = canvas.current?.getContext("2d");
    if (!ctx) return;
    let previous = performance.now();
    let request = 0;
    const wake = () => { if (!request) request = window.requestAnimationFrame(tick); };
    const tick = (stamp: number) => {
      request = 0;
      const current = runtime.current;
      if (current.paused || current.minimized || !current.settings.enabled || !current.comments.length) return;
      const canvasState = state.current;
      const seconds = Math.min(0.1, Math.max(0, stamp - previous) / 1000) * current.rate;
      previous = stamp;
      const motionScale = current.reducedMotion ? 0.6 : 1;
      const time = clock.current.position + Math.max(0, stamp - clock.current.stamp) / 1000 * current.rate;
      for (const entry of canvasState.active) {
        entry.age += seconds;
        if (entry.mode === "scroll") entry.x -= entry.speed * motionScale * seconds;
      }
      canvasState.active = canvasState.active.filter((entry) => entry.mode === "scroll" ? entry.x + entry.width > 0 : entry.age < 4);
      ctx.font = font();
      for (let n = 0; n < 64 && canvasState.cursor < current.comments.length; n++) {
        const item = current.comments[canvasState.cursor];
        if (item.time > time) break;
        canvasState.cursor++;
        const mode = effectiveDanmuMode(item.mode, current.settings);
        if (!mode || item.time < time - 1.2) continue;
        const width = ctx.measureText(item.text).width;
        const speed = (canvasState.width + width) / 7.5;
        const lane = availableDanmuLane(canvasState.active, mode, canvasState.width, countLanes(), speed);
        if (lane < 0) continue;
        const x = mode === "scroll" ? canvasState.width : (canvasState.width - width) / 2;
        canvasState.active.push({ item, mode, lane, width, x, age: 0, speed });
      }
      draw();
      if (canvasState.cursor < current.comments.length || canvasState.active.length) wake();
    };
    wakeFrames.current = wake;
    wake();
    return () => { wakeFrames.current = null; window.cancelAnimationFrame(request); };
  }, [enabled, paused, minimized, generation, comments]);
  return <canvas ref={canvas} data-testid="player-danmu-canvas" aria-hidden="true" className="player-danmu-canvas" />;
}
