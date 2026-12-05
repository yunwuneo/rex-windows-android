import { useEffect, useRef, useState } from "react";
import { FilmIcon, SpinnerIcon } from "@/design-system/icons";
import type { PlayerSnapshot } from "@/types/player";

const palette: Record<string, string> = { O: "#1E2B4A", B: "#7DA2FF", L: "#B8CEFF", S: "#5376D6", C: "#3E5EC0", U: "#E4ECFF", E: "#FFFFFF", K: "#0E1629", A: "#F5B942" };
const body = [
  "................OOOOOO", "..............OOLLLLLLO", ".............OLBBBBBBBBO",
  ".............OBBBBBBBBBBOO", "............COBBBBBBBBBBBBBO", "...........CCOBBBBBBBBBBBSSO",
  ".............OBBBBBSSOOOOOO", "..........CCOAAAAAAO", "..........COBBBBBUUO",
  ".......O..OBBBBBBUUUO", "..O...OBOOBBBBBBBUUUBO", ".OCOOOBBBBBBBBBBUUUUBO",
  ".OSBBBBBBBBBBBBBUUUBSO", "..OOSBBBBBBBBBBBBBBSSO", ".....OOSSBBBBBBBBSSOO",
  "........OOOOOOOOOOO",
].map((row) => row.padEnd(32, "."));
const feet = ["OBBBO", "OBSBO", "OSSSO", "OOOOO"];
function drawDino(ctx: CanvasRenderingContext2D, ms: number, theme: "cinema" | "night" | "rain", blinkOffset: number) {
  const pixel = (x: number, y: number, color: string) => {
    ctx.fillStyle = palette[color];
    ctx.fillRect(32 + x * 3, 2 + y * 3, 3, 3);
  };
  ctx.clearRect(0, 0, 160, 108);
  ctx.fillStyle = "rgb(255 255 255 / 0.12)";
  ctx.fillRect(0, 98, 160, 1);
  if (theme === "cinema") {
    ctx.fillStyle = "rgb(255 228 170 / 0.10)";
    for (let y = 0; y < 66; y += 3) ctx.fillRect(y, y, 18 + y / 2, 3);
  } else if (theme === "night") {
    [14, 42, 123, 145].forEach((x, i) => {
      ctx.fillStyle = `rgb(207 224 255 / ${0.3 + Math.sin(ms / 287 + i) * 0.13})`;
      ctx.fillRect(x, 8 + (i * 17) % 43, 2, 2);
    });
    ctx.fillStyle = "#8195bd";
    [[2,0],[3,0],[1,1],[1,2],[2,3],[3,3],[4,2]].forEach(([x,y]) => ctx.fillRect(130 + x * 2, 8 + y * 2, 2, 2));
  } else {
    ctx.fillStyle = "rgb(183 207 255 / 0.20)";
    for (let i = 0; i < 4; i++) {
      const y = (ms * 0.06 + i * 29) % 94;
      for (let j = 0; j < 3; j++) ctx.fillRect(18 + i * 39 - j, Math.floor(y) + j, 2, 1);
    }
  }

  const breath = Math.floor(ms / 420) % 2;
  body.forEach((row, y) => [...row].forEach((color, x) => {
    if (color !== ".") pixel(x, y + 8 - (y < 11 || x < 5 ? breath : 0), color);
  }));
  const step = Math.floor(ms / 160) % 4;
  ctx.fillStyle = "rgb(0 0 0 / 0.28)";
  ctx.beginPath();
  ctx.ellipse(79 + (step === 1 ? 4 : step === 3 ? -4 : 0), 97, step % 2 ? 21 : 25, 3, 0, 0, Math.PI * 2);
  ctx.fill();
  [10, 17].forEach((x, foot) => feet.forEach((line, y) => [...line].forEach((color, dx) => {
    pixel(x + dx, 24 + y - (step === foot * 2 + 1 ? 2 : 0), color);
  })));
  const blink = ms > blinkOffset && (ms - blinkOffset) % 3380 < 140;
  const eye = blink ? ["KKK"] : ["KKE", "KKK", ".K."];
  eye.forEach((line, y) => [...line].forEach((color, x) => {
    if (color !== ".") pixel(19 + x, 11 + y - breath, color);
  }));
}

export function PixelDinoLoader({ snapshot, enabled, reducedMotion, suppressed, title, subtitle }: {
  snapshot: PlayerSnapshot; enabled: boolean; reducedMotion: boolean; suppressed: boolean; title: string; subtitle?: string | null;
}) {
  const { generation, phase, voConfigured, suppressStartupFeedback, loadReason } = snapshot;
  const [visibleGen, setVisibleGen] = useState<number | null>(null);
  const waiting = phase === "loading" && !voConfigured && !suppressStartupFeedback && loadReason !== "relink";
  const visible = visibleGen === generation && (waiting || voConfigured || phase === "playing" || phase === "paused");
  useEffect(() => {
    if (waiting) {
      const timer = window.setTimeout(() => setVisibleGen(generation), 300);
      return () => window.clearTimeout(timer);
    }
    if (visibleGen === null) return;
    const timer = window.setTimeout(() => setVisibleGen(null), visible ? (reducedMotion ? 100 : 120) : 0);
    return () => window.clearTimeout(timer);
  }, [generation, waiting, visible, visibleGen, reducedMotion]);
  const canvas = useRef<HTMLCanvasElement>(null);
  const showCanvas = visible && enabled && !suppressed;
  useEffect(() => {
    if (!showCanvas || !canvas.current) return;
    const node = canvas.current;
    const ctx = node.getContext("2d");
    if (!ctx) return;
    const dpr = window.devicePixelRatio || 1;
    node.width = Math.round(160 * dpr);
    node.height = Math.round(108 * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.imageSmoothingEnabled = false;
    const hour = new Date().getHours();
    const theme = reducedMotion ? "cinema" : hour >= 22 || hour < 5 ? "night" : hour >= 18 ? "rain" : "cinema";
    const blinkOffset = 2400 + Math.random() * 1800;
    drawDino(ctx, 0, theme, blinkOffset);
    if (reducedMotion || !waiting) return;
    const started = performance.now();
    let frame = -1;
    let request = 0;
    const tick = (stamp: number) => {
      const elapsed = stamp - started;
      const index = Math.floor(elapsed / 83);
      if (index !== frame) { frame = index; drawDino(ctx, elapsed, theme, blinkOffset); }
      request = window.requestAnimationFrame(tick);
    };
    request = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(request);
  }, [showCanvas, reducedMotion, waiting]);
  if (!visible || suppressed) return null;
  return <div className="player-center">
    <div className="player-loader rex-player-glass" data-testid="pixel-dino-loader" data-finishing={!waiting} data-animated={enabled} role="status">
      {enabled ? <canvas ref={canvas} className="pixel-dino-canvas" data-testid="pixel-dino-canvas" aria-hidden="true" />
        : <span data-testid="player-spinner-fallback" className="text-[var(--accent)]">{reducedMotion ? <FilmIcon size={24} /> : <SpinnerIcon size={28} />}</span>}
      <strong>{title}</strong>
      {subtitle && <small className="truncate">{subtitle}</small>}
    </div>
  </div>;
}
