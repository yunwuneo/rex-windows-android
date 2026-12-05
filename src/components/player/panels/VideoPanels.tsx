import { CopyIcon } from "@/design-system/icons";
import { InlineBanner } from "@/components/ui/Primitives";
import { Switch } from "@/components/ui/Switch";
import { openSettingsWindow } from "@/lib/tauri";
import type { AspectMode, HdrMode, VideoEnhancement, VideoTuningPatch } from "@/types/player";
import { formatKbps } from "../StartupSpecHud";
import { transportLabel } from "./PlaybackPanels";
import { Choice, Section, usePanelRequest, PanelError, type PanelProps } from "./shared";

export const RATE_PRESETS = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2];
const aspects: AspectMode[] = ["fit", "fill", "stretch", "original"];
const enhancements: VideoEnhancement[] = ["off", "cas", "anime4k_fast", "anime4k_hq"];
const hdrModes: HdrMode[] = ["auto", "force_hdr", "sdr_tonemap"];
const toneMappings = ["auto", "bt.2446a", "spline", "reinhard", "hable", "clip"];

function AspectArt({ mode }: { mode: AspectMode }) {
  return <svg width="68" height="38" viewBox="0 0 68 38" fill="none" stroke="currentColor" aria-hidden="true">
    <rect x="4.5" y="2.5" width="59" height="33" rx="4" opacity=".45" />
    {mode === "fit" && <rect x="7" y="6" width="54" height="26" rx="2" fill="currentColor" fillOpacity=".19" />}
    {mode === "fill" && <><rect x="1.5" y="6" width="65" height="26" rx="2" fill="currentColor" fillOpacity=".19" /><path d="M10 6v26m48-26v26" strokeDasharray="2 2" /></>}
    {mode === "stretch" && <path d="M34 12v14m-13-7h26m-16-4 3-3 3 3m-6 8 3 3 3-3m-13-7-3 3 3 3m20-6 3 3-3 3" strokeWidth="1.6" />}
    {mode === "original" && <><rect x="21" y="7" width="26" height="24" rx="2" fill="currentColor" fillOpacity=".19" /><path d="m26 17 3-2v8m-3 0h6m4-5v.1m0 3v.1m4-4 2-2v8m-2 0h4" /></>}
  </svg>;
}
export function SpeedVideoPanel({ t, snapshot, rate, setRate, longRate, applyVideo }: PanelProps & {
  rate: number; setRate: (value: number) => void; longRate: number; applyVideo: (patch: VideoTuningPatch) => void;
}) {
  return <>
    <Section title={t.speedVideo.rateSection} scope={t.drawer.scopeSession}>
      <div className="player-rate-grid">{RATE_PRESETS.map((value) => <button className="player-button rex-player-glass" key={value}
        aria-pressed={rate === value} onClick={() => setRate(value)}>{value}×</button>)}</div>
    </Section>
    <Section title={t.speedVideo.longPressSection} scope={t.drawer.scopeDefault}>
      <div className="player-current-source"><strong className="text-[var(--accent)] tabular-nums">{longRate}×</strong>
        <small>{t.speedVideo.longPressHint}</small></div>
      <button className="player-button" onClick={() => void openSettingsWindow("controls")}>{t.labels.controlsSettings}</button>
    </Section>
    <Section title={t.speedVideo.aspectSection} scope={t.drawer.scopeSession}>
      <div className="player-grid-two">{aspects.map((mode) => <button className="player-aspect player-list-row" key={mode}
        aria-pressed={snapshot.aspectMode === mode} onClick={() => applyVideo({ aspectMode: mode })}>
        <AspectArt mode={mode} />{t.labels[mode]}
      </button>)}</div>
    </Section>
  </>;
}

export function InfoTuningPanel({ t, snapshot, context, locale, notify, applyVideo }: PanelProps & {
  applyVideo: (patch: VideoTuningPatch) => void;
}) {
  const { error, run } = usePanelRequest(locale);
  const { capabilities: caps, mediaSpec: spec } = snapshot;
  const active = context?.mediaSources.find((source) => source.id === context.currentMediaSourceId);
  const line = context?.serverLines.find((line) => line.isActive);
  const source = active?.originFileName ?? active?.name ?? line?.label ?? context?.title ?? "";
  const safeSource = source.split(/[\\/]/).pop()?.split(/[?#]/)[0];
  const phases = {
    idle: t.labels.idle, loading: t.labels.loadingPhase, buffering: t.labels.bufferingPhase,
    playing: t.labels.playing, paused: t.labels.paused, ended: t.labels.ended, error: t.errorTitle,
  };
  const join = (...parts: (string | undefined | null | false)[]) => parts.filter(Boolean).join(" · ");
  const fields = {
    source: safeSource,
    transport: transportLabel(context, snapshot.sourceUrl, t),
    container: spec?.container?.toUpperCase(),
    vo: snapshot.currentVo,
    hwdec: snapshot.hwdecCurrent,
    resolution: join(spec?.width && spec.height ? `${spec.width} × ${spec.height}` : "", spec?.resolutionLabel),
    fps: spec?.fps ? `${Number(spec.fps.toFixed(3))} fps` : "",
    bitDepth: spec?.bitDepth ? `${spec.bitDepth}-bit` : "",
    dynamicRange: [spec?.dolbyVisionProfile ?? spec?.dynamicRange, spec?.targetTransfer].filter(Boolean).join(" → "),
    videoCodec: spec?.videoCodec,
    audioCodec: join(spec?.audioCodec, spec?.isAtmos && "Atmos"),
    audioChannels: join(spec?.audioChannelLayout ?? spec?.audioChannels, spec?.audioSampleRate ? `${(spec.audioSampleRate / 1000).toFixed(1)} kHz` : ""),
    bitrate: formatKbps(spec?.bitrateKbps),
    cache: join(snapshot.cacheDuration ? `${snapshot.cacheDuration.toFixed(1)} s` : "", formatKbps(snapshot.cacheSpeedKbps)),
    status: join(phases[snapshot.phase], snapshot.generation ? `#${snapshot.generation}` : ""),
  };
  const rows = (Object.keys(fields) as (keyof typeof fields)[]).map((key) => [t.infoTuning.fields[key], fields[key] || "—"] as const);
  const hdrDisabled = !caps.supportsHdrHint;
  const shadersDisabled = !caps.supportsGpuShaders || !caps.availableEnhancements.some((value) => value !== "off");
  return <>
    <PanelError error={error} />
    <Section title={t.infoTuning.techSpecs}>
      <button className="player-button" onClick={() => void run(async () => {
        await navigator.clipboard.writeText(rows.map(([label, value]) => `${label}\t${value}`).join("\n"));
        notify(t.labels.copied);
      })}><CopyIcon />{t.infoTuning.copySpecs}</button>
      <dl className="player-diagnostics">{rows.map(([label, value]) => <div key={label}><dt>{label}</dt><dd>{value}</dd></div>)}</dl>
    </Section>
    <Section title={t.infoTuning.tuningSection} scope={t.drawer.scopeSession}>
      {snapshot.voConfigured && <InlineBanner tone="info">{caps.hdrOutputActive ? t.infoTuning.windowsHdrOn : t.infoTuning.windowsHdrOff}</InlineBanner>}
      <Choice label={t.labels.hdrMode} value={snapshot.hdrMode} options={hdrModes.map((mode) => [mode, t.labels[mode]])}
        onChange={(hdrMode) => applyVideo({ hdrMode })} disabled={hdrDisabled} reason={hdrDisabled ? t.labels.unavailableHdr : undefined} />
      <Choice label={t.labels.toneMapping} value={snapshot.toneMapping} options={toneMappings.map((value) => [value, value === "auto" ? t.labels.auto : value === "bt.2446a" ? "BT.2446a" : value[0].toUpperCase() + value.slice(1)])}
        onChange={(toneMapping) => applyVideo({ toneMapping })} disabled={hdrDisabled} reason={hdrDisabled ? t.labels.unavailableHdr : undefined} />
      <Switch label={t.labels.sdrToHdr} checked={snapshot.sdrToHdr} disabled={!caps.supportsInverseToneMapping} onChange={(sdrToHdr) => applyVideo({ sdrToHdr })} />
      {!caps.supportsInverseToneMapping && <small className="text-[var(--warning)]">{t.labels.unavailableInverse}</small>}
      {(snapshot.rejectedVideoEnhancement || snapshot.activeVideoEnhancement !== snapshot.videoEnhancement) &&
        <InlineBanner tone="warning">{t.infoTuning.enhancementFallback}</InlineBanner>}
      <Choice label={t.labels.enhancement} value={snapshot.activeVideoEnhancement}
        options={enhancements.map((value) => [value, t.labels[value], value !== "off" && !caps.availableEnhancements.includes(value)])}
        onChange={(enhancement) => applyVideo({ enhancement })} disabled={shadersDisabled} reason={shadersDisabled ? t.labels.unavailableShaders : undefined} />
    </Section>
  </>;
}
