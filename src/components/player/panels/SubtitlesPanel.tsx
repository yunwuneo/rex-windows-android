import { useState } from "react";
import { CheckIcon, SearchIcon, UploadIcon } from "@/design-system/icons";
import { InlineBanner } from "@/components/ui/Primitives";
import { Switch } from "@/components/ui/Switch";
import { openSettingsWindow, playerListMediaModules, playerPickAndAddSubtitle, playerSetSubDelay, playerSetTracks, rexscriptApplySubtitle, rexscriptListSubtitles } from "@/lib/tauri";
import type { PlayerMediaModuleView, PlayerWritableSettingKey, SubtitleAttachment, SubtitleStylePatch, TrackInfo, TrackSelectionPatch } from "@/types/player";
import type { SubtitleCandidateView } from "@/types/rexscript";
import { trackLabel } from "./PlaybackPanels";
import { Choice, DelayField, PanelError, RangeField, Section, usePanelRequest, type PanelProps } from "./shared";

const colors = ["#FFFFFF", "#FFE47A", "#9EF0FF", "#B7F7C8", "#D6C2FF", "#D4DAE6"];
export const subtitleStyleDefaults = {
  fontSize: 36, color: "#FFFFFF", strokeWidth: 1.5, bgOpacity: 0.45, positionY: 90,
  imageScale: 1, useEmbeddedStyle: true, hdrSubtitlePeakNits: 203,
} satisfies Required<SubtitleStylePatch>;
export const isImageSubtitle = (track?: TrackInfo) => Boolean(track && (track.isImage || /pgs|vobsub|dvd_sub|dvb_sub|xsub|hdmv/i.test(track.codec ?? "")));

export function SubtitlesPanel({ t, snapshot, locale, settings, preference, change, acceptSnapshot, pluginTracks, onPluginTrack, applyStyle }: PanelProps & {
  pluginTracks: number[]; onPluginTrack: (id: number) => void; applyStyle: (style: SubtitleStylePatch) => Promise<void>;
}) {
  const { run, busy, error } = usePanelRequest(locale);
  const [slot, setSlot] = useState<"primary" | "secondary">("primary");
  const [modules, setModules] = useState<PlayerMediaModuleView[] | null>(null);
  const [moduleId, setModuleId] = useState("");
  const [candidates, setCandidates] = useState<SubtitleCandidateView[] | null>(null);
  const [online, setOnline] = useState(false);
  const gen = snapshot.generation;
  const tracks = snapshot.tracks.filter((track) => track.kind === "subtitle");
  const primary = tracks.find((track) => track.id === snapshot.selectedTracks.primarySubtitleId);
  const secondary = tracks.find((track) => track.id === snapshot.selectedTracks.secondarySubtitleId);
  const conflict = snapshot.subtitleConflict;
  const dual = conflict?.kind === "dual_image_overlap" || (isImageSubtitle(primary) && isImageSubtitle(secondary));
  const slotField = slot === "primary" ? "primarySubtitleId" : "secondarySubtitleId";
  const applyTracks = (patch: TrackSelectionPatch) => void run(() => playerSetTracks(gen, patch), acceptSnapshot);
  const secondAllowed = snapshot.capabilities.supportsSecondarySub && Boolean(primary);
  const attachAllowed = gen > 0 && (slot === "primary" || secondAllowed);
  const trackName = (track?: TrackInfo) => track ? trackLabel(track, t, locale) : t.subtitles.off;
  const showModules = () => {
    setOnline(!online);
    if (modules === null) void run(() => playerListMediaModules("subtitle"), (modules) => {
      setModules(modules);
      setModuleId(modules[0]?.installId ?? "");
    });
  };
  const attach = async (request: () => Promise<SubtitleAttachment>, plugin: boolean) => {
    const { trackId, snapshot: next } = await request();
    if (next.generation !== gen) return next;
    if (plugin) onPluginTrack(trackId);
    if (slot === "primary") return next;
    acceptSnapshot(next);
    if (next.selectedTracks.primarySubtitleId == null) throw new Error(t.labels.selectPrimaryFirst);
    // The backend validates bitmap conflicts before changing either subtitle slot.
    return playerSetTracks(gen, { secondarySubtitleId: trackId });
  };
  const style = <K extends keyof SubtitleStylePatch>(key: K) => preference(`subtitle.${key}`, subtitleStyleDefaults[key]);
  const setStyle = <K extends keyof SubtitleStylePatch>(key: K, value: Required<SubtitleStylePatch>[K]) => {
    change(`subtitle.${key}` as PlayerWritableSettingKey, value);
    void applyStyle({ [key]: value });
  };
  const delay = (value: number) => void playerSetSubDelay(gen, value).then(acceptSnapshot, (error: unknown) => { void run(() => Promise.reject(error)); });
  const translate = String(settings["aiSubtitle.translateMode"]?.value ?? "off");
  const display = String(settings["aiSubtitle.displayMode"]?.value ?? "orig_plus_trans");
  return <>
    <PanelError error={error} />
    <div className="player-grid-two">
      {(["primary", "secondary"] as const).map((type) => <button key={type} className="player-list-row" aria-pressed={type === slot}
        onClick={() => setSlot(type)}>
        <strong>{type === "primary" ? t.subtitles.primarySlot : t.subtitles.secondarySlot}</strong>
        <small>{type === "primary" ? trackName(primary) : secondary ? trackName(secondary) : !primary ? t.labels.selectPrimaryFirst : t.subtitles.off}</small>
      </button>)}
    </div>
    {(dual || conflict || isImageSubtitle(secondary)) && <div data-testid="dual-bitmap-subtitle-warning"><InlineBanner tone="warning">
      <p>{dual ? t.subtitles.dualBitmapWarning : t.labels.secondaryImage}</p>
      <div className="player-panel-actions">
        <button className="player-button" data-testid="subtitles-disable-secondary-btn" onClick={() => applyTracks({ secondarySubtitleId: "off" })}>{t.subtitles.disableSecondary}</button>
        {(secondary || conflict) && <button className="player-button" onClick={() => applyTracks({
          primarySubtitleId: secondary?.id ?? conflict?.secondaryTrackId, secondarySubtitleId: "off",
        })}>{t.labels.makePrimary}</button>}
      </div>
    </InlineBanner></div>}
    <div className="player-panel-actions">
      <button className="player-button" disabled={busy || !attachAllowed} onClick={() => void run(() => attach(() => playerPickAndAddSubtitle(gen, slot === "primary"), false), acceptSnapshot)}><UploadIcon />{t.subtitles.importLocal}</button>
      <button className="player-button" disabled={busy || !gen} aria-expanded={online} onClick={showModules}><SearchIcon />{t.subtitles.searchOnline}</button>
    </div>
    {online && <div className="player-panel-section">
      {modules?.length === 0 && <p>{t.subtitles.noPluginModules}</p>}
      {modules && modules.length > 0 && <>
        <Choice label={t.subtitles.groupPlugin} value={moduleId} options={modules.map((entry) => [entry.installId, entry.title])}
          onChange={(id) => { setModuleId(id); setCandidates(null); }} />
        <button className="player-button" disabled={busy || !moduleId}
          onClick={() => void run(() => rexscriptListSubtitles(moduleId, gen), setCandidates)}>{busy ? t.subtitles.searching : t.labels.search}</button>
        {candidates?.length === 0 && <p className="player-muted">{t.labels.emptyResults}</p>}
        {candidates?.map((candidate) => <button className="player-list-row" key={candidate.candidateId} disabled={busy || !attachAllowed}
          onClick={() => void run(() => attach(() => rexscriptApplySubtitle(candidate.candidateId, gen, undefined, slot === "primary"), true), acceptSnapshot)}>
          <strong>{candidate.title ?? candidate.id ?? candidate.candidateId}</strong>
          <small>{[candidate.language, candidate.isArchiveHint && "ZIP/RAR"].filter(Boolean).join(" · ")}</small>
        </button>)}
      </>}
    </div>}
    <button className="player-list-row" disabled={busy || !gen} aria-pressed={slot === "primary" ? !primary : !secondary}
      onClick={() => applyTracks(slot === "primary" ? { primarySubtitleId: "off", secondarySubtitleId: "off" } : { secondarySubtitleId: "off" })}>{t.subtitles.off}</button>
    {([
      [t.subtitles.groupEmbedded, tracks.filter((track) => !track.isExternal)],
      [t.subtitles.groupExternal, tracks.filter((track) => track.isExternal && !pluginTracks.includes(track.id))],
      [t.subtitles.groupPlugin, tracks.filter((track) => pluginTracks.includes(track.id))],
    ] as const).map(([group, entries]) => entries.length > 0 && <Section key={group} title={group}>
      {entries.map((track) => {
        const bitmap = isImageSubtitle(track);
        const selected = snapshot.selectedTracks[slotField] === track.id;
        const other = snapshot.selectedTracks[slot === "primary" ? "secondarySubtitleId" : "primarySubtitleId"] === track.id;
        return <div key={track.id} className="player-track-row">
          <button className="player-list-row" aria-pressed={selected}
            title={slot === "secondary" && bitmap ? t.labels.secondaryImage : undefined}
            disabled={busy || (slot === "secondary" && (!secondAllowed || bitmap || other))}
            onClick={() => applyTracks(slot === "primary" && other ? { primarySubtitleId: track.id, secondarySubtitleId: "off" } : { [slotField]: track.id })}>
            <strong>{trackName(track)} {selected && <CheckIcon />}</strong>
            <small>{[track.codec?.toUpperCase(), bitmap && t.subtitles.bitmapTag, track.isForced && t.labels.forced,
              track.id === primary?.id && t.subtitles.primarySlot, track.id === secondary?.id && t.subtitles.secondarySlot].filter(Boolean).join(" · ")}</small>
          </button>
          {slot === "secondary" && bitmap && !other && <button className="player-button" disabled={busy}
            onClick={() => applyTracks({ primarySubtitleId: track.id, ...(secondary && isImageSubtitle(secondary) ? { secondarySubtitleId: "off" as const } : {}) })}>{t.labels.makePrimary}</button>}
        </div>;
      })}
    </Section>)}
    {slot === "secondary" && !snapshot.capabilities.supportsSecondarySub && <small className="text-[var(--warning)]">{t.labels.secondaryUnavailable}</small>}
    <Section title={t.subtitles.delay} scope={t.drawer.scopeSession}>
      <DelayField label={t.subtitles.delay} reset={t.audio.resetDelay} value={snapshot.subDelaySec} step={0.1} limit={10} onChange={delay} />
    </Section>
    <Section title={t.subtitles.aiStatus} scope={t.drawer.scopeDefault}>
      <div className="player-badges"><span className="player-badge">{translate === "off" ? t.labels.aiOff : /system/.test(translate) ? t.labels.aiSystem : t.labels.aiTranslate}</span>
        <span className="player-badge">{display === "translated_only" ? t.labels.translationOnly : display === "trans_plus_orig" ? t.labels.translationFirst : t.labels.originalFirst}</span></div>
      <button className="player-button" onClick={() => void openSettingsWindow("ai-subtitles")}>{t.labels.aiSettings}</button>
    </Section>
    <Section title={t.subtitles.appearance} scope={t.drawer.scopeSession}>
      <RangeField label={t.labels.fontSize} value={style("fontSize")} min={20} max={64} step={1} onChange={(value) => setStyle("fontSize", value)} />
      <span className="player-muted">{t.labels.color}</span>
      <div className="player-swatches">{colors.map((color) => <button key={color} aria-label={`${t.labels.color} ${color}`}
        aria-pressed={style("color").toUpperCase() === color} style={{ backgroundColor: color }} onClick={() => setStyle("color", color)} />)}</div>
      <RangeField label={t.labels.strokeWidth} value={style("strokeWidth")} min={0} max={4} step={0.5} onChange={(value) => setStyle("strokeWidth", value)} />
      <RangeField label={t.labels.bgOpacity} value={style("bgOpacity")} min={0} max={1} step={0.05} display={`${Math.round(style("bgOpacity") * 100)}%`} onChange={(value) => setStyle("bgOpacity", value)} />
      <RangeField label={t.labels.positionY} value={style("positionY")} min={0} max={100} step={1} display={`${style("positionY")}%`} onChange={(value) => setStyle("positionY", value)} />
      <RangeField label={t.labels.imageScale} value={style("imageScale")} min={0.5} max={1.5} step={0.05} display={`${Math.round(style("imageScale") * 100)}%`} onChange={(value) => setStyle("imageScale", value)} />
      <Switch checked={style("useEmbeddedStyle")} label={t.labels.embeddedStyle} onChange={(value) => setStyle("useEmbeddedStyle", value)} />
      {style("useEmbeddedStyle") && <small>{t.labels.embeddedHint}</small>}
      <Choice label={t.labels.hdrPeak} value={String(style("hdrSubtitlePeakNits"))} options={[100, 203, 300, 400, 600, 800].map((n) => [String(n), `${n} nits`])}
        onChange={(value) => setStyle("hdrSubtitlePeakNits", Number(value))} reason={snapshot.capabilities.hdrOutputActive ? t.subtitles.hdrPeakRecommended : undefined} />
    </Section>
  </>;
}
