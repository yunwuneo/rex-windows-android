import { useEffect, useRef, useState } from "react";
import type { PlayerSnapshot } from "@/types/player";

export function formatKbps(value?: number | null) {
  if (!value || value < 0) return "";
  return value < 1000 ? `${value} kbps` : `${(value / 1000).toFixed(1)} Mbps`;
}

export function startupSpecs(snapshot: PlayerSnapshot) {
  const { mediaSpec: spec } = snapshot;
  const range = spec?.dynamicRange?.toUpperCase() === "SDR" ? null : spec?.dynamicRange;
  const audio = spec?.audioCodec;
  const badges = [...new Set([
    spec?.resolutionLabel, spec?.dolbyVisionProfile || range,
    spec?.isAtmos ? "Atmos" : null,
    /truehd|dts|flac|^dd/i.test(audio ?? "") ? audio : null,
  ].filter((entry): entry is string => Boolean(entry)))];
  const secondary = [
    [spec?.videoCodec, spec?.bitDepth ? `${spec.bitDepth}-bit` : ""].filter(Boolean).join(" "),
    spec?.fps && spec.fps > 0 ? `${Number(spec.fps.toFixed(3))} fps` : "",
    formatKbps(spec?.bitrateKbps),
    [audio, spec?.audioChannels].filter(Boolean).join(" "),
    [snapshot.hwdecCurrent ?? spec?.hwdec, snapshot.currentVo].filter(Boolean).join("/"),
  ].filter(Boolean).join(" · ");
  return { badges, secondary };
}

export function StartupSpecHud({ snapshot, enabled, pinned, suppressed, emptyLabel }: {
  snapshot: PlayerSnapshot; enabled: boolean; pinned: boolean; suppressed: boolean; emptyLabel: string;
}) {
  const { badges, secondary } = startupSpecs(snapshot);
  const hasContent = badges.length > 0 || Boolean(secondary);
  const seen = useRef(0);
  const [phase, setPhase] = useState<{ generation: number; value: "shown" | "leaving" } | null>(null);
  const { generation, hudShown, suppressStartupFeedback, loadReason } = snapshot;
  useEffect(() => {
    if (!enabled || !hasContent || !hudShown || generation <= 0 || suppressStartupFeedback || loadReason === "relink" || seen.current === generation) return;
    seen.current = generation;
    setPhase({ generation, value: "shown" });
  }, [enabled, generation, hasContent, hudShown, suppressStartupFeedback, loadReason]);
  useEffect(() => {
    if (!phase) return;
    const timer = window.setTimeout(() => setPhase(
      phase.value === "shown" ? { ...phase, value: "leaving" } : null,
    ), phase.value === "shown" ? 2760 : 180);
    return () => window.clearTimeout(timer);
  }, [phase]);
  if (suppressed || (!pinned && (!enabled || phase?.generation !== generation))) return null;
  return <div className="player-hud rex-player-glass tabular-nums" data-testid="startup-spec-hud"
    data-phase={pinned ? "pinned" : phase?.value} role="status" aria-live="polite">
    {badges.length > 0 && <div data-testid="startup-spec-badges" className="player-hud-badges">
      {badges.map((badge) => <span key={badge} data-accent={/4k|hdr|^dv|hlg|atmos|dts:x/i.test(badge)}>{badge}</span>)}
    </div>}
    {secondary && <div data-testid="startup-spec-secondary" title={secondary} className="truncate">{secondary}</div>}
    {!hasContent && pinned && <span>{emptyLabel}</span>}
  </div>;
}
