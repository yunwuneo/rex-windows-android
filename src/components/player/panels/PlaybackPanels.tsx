import { useEffect, useRef, useState } from "react";
import { CheckIcon, SourceSwitchIcon, SpinnerIcon } from "@/design-system/icons";
import { InlineBanner } from "@/components/ui/Primitives";
import { Switch } from "@/components/ui/Switch";
import { fmt } from "@/i18n";
import { computeProgressPercent, ticksToSeconds } from "@/lib/format";
import { resolveRexImageUrl } from "@/lib/rexImg";
import { openSettingsWindow, playerListSeasonEpisodes, playerSetAudioDelay, playerSetTracks } from "@/lib/tauri";
import type { PlayerEpisodeSummary, PlayerMediaSourceItem, TrackInfo } from "@/types/player";
import { formatKbps } from "../StartupSpecHud";
import { DelayField, PanelError, Section, usePanelRequest, type PanelProps } from "./shared";

export function isSeries(context: PanelProps["context"]) {
  return Boolean(context?.seriesId || context?.itemType?.toLowerCase() === "episode" || (context?.episodes.length ?? 0) > 1);
}
export function transportLabel(context: PanelProps["context"], url: string | null | undefined, t: PanelProps["t"]) {
  const transport = context?.currentTransport ?? "";
  if (transport.startsWith("rexscript") || transport === "plugin") return t.toolbar.transportPlugin;
  if (/smb.*proxy/.test(transport) || url?.startsWith("http://127.0.0.1:")) return t.transportSmbProxy;
  if (/smb.*unc/.test(transport) || url?.startsWith("\\\\")) return t.transportSmbUnc;
  if (transport.startsWith("http") || /^https?:/.test(url ?? "")) return t.transportHttp;
  return context || url ? t.transportLocal : "";
}
function sourceMetadata(source: PlayerMediaSourceItem) {
  const size = Number(source.size);
  return [source.resolutionLabel, source.dynamicRange, source.videoCodec?.toUpperCase(), source.audioCodec?.toUpperCase(),
    formatKbps(source.bitrateKbps), size > 0 ? `${(size / 1024 ** 3).toFixed(1)} GB` : ""].filter(Boolean);
}

export function SourcesPanel({ t, context, snapshot, sourceWarning, clearWarning, pendingSource, switchSource, remembered, setRemembered }: PanelProps & {
  sourceWarning: string; clearWarning: () => void; pendingSource: string | null;
  switchSource: (id?: string, line?: number) => void; remembered: boolean; setRemembered: (remember: boolean) => void;
}) {
  const sources = context?.mediaSources ?? [];
  const current = sources.find((source) => source.id === context?.currentMediaSourceId);
  const alternatives = sources.filter((source) => source !== current);
  const sourceCard = (source: PlayerMediaSourceItem) => <>
    <strong className="truncate">{source.name}</strong>
    {source.originFileName && source.originFileName !== source.name && <small className="truncate" title={source.originFileName}>{source.originFileName}</small>}
    <div className="player-badges">{sourceMetadata(source).map((spec, index) => <span key={index} className="player-badge">{spec}</span>)}</div>
  </>;
  return <>
    {sourceWarning && <InlineBanner tone="warning" action={<button className="player-button" onClick={clearWarning}>{t.labels.done}</button>}>{fmt(t.sources.switchFailedKept, { reason: sourceWarning })}</InlineBanner>}
    <Section title={t.sources.current} scope={t.drawer.scopeSession}>
      <div className="player-current-source">
        <SourceSwitchIcon size={20} />
        <div>{current ? sourceCard(current) : <strong>{context?.title ?? snapshot.title ?? t.labels.sourceUnknown}</strong>}
          <small>{transportLabel(context, snapshot.sourceUrl, t)}</small>
        </div>
      </div>
      {sources.length > 1 && <Switch checked={remembered} onChange={setRemembered} label={t.sources.rememberChoice} />}
    </Section>
    <Section title={t.sources.alternatives}>
      {alternatives.length === 0 && <p className="player-muted">{t.labels.noSource}</p>}
      {alternatives.map((source) => <button className="player-list-row" disabled={pendingSource !== null} key={source.id}
        onClick={() => switchSource(source.id)}>
        {sourceCard(source)}
        {pendingSource === source.id && <small><SpinnerIcon /> {t.sources.switching}</small>}
        {source.status === "preloaded" && <small>{t.sources.preloaded}</small>}
      </button>)}
    </Section>
    {Boolean(context?.serverLines.length) && <Section title={t.labels.sourceLines}>
      {context?.serverLines.map((line) => <button key={line.index} className="player-list-row"
        aria-pressed={line.isActive} disabled={line.isActive || pendingSource !== null} onClick={() => switchSource(undefined, line.index)}>
        {pendingSource === `line:${line.index}` ? <SpinnerIcon /> : line.isActive ? <CheckIcon /> : null}{line.label}
      </button>)}
    </Section>}
  </>;
}

export function EpisodesPanel({ t, context, snapshot, locale, reducedMotion, episodePending, switchEpisode }: PanelProps & {
  reducedMotion: boolean; episodePending: boolean; switchEpisode: (id: string) => void;
}) {
  const currentSeason = context?.currentSeasonId;
  const [season, setSeason] = useState<string | null | undefined>(currentSeason);
  const chosen = season ?? currentSeason;
  const [otherEpisodes, setOtherEpisodes] = useState<{ season: string; rows: PlayerEpisodeSummary[] } | null>(null);
  const [error, setError] = useState("");
  const current = useRef<HTMLButtonElement>(null);
  const episodes = chosen === currentSeason ? context?.episodes : otherEpisodes?.season === chosen ? otherEpisodes?.rows : undefined;
  useEffect(() => {
    if (!chosen || chosen === currentSeason) return;
    let active = true;
    setError("");
    void playerListSeasonEpisodes(snapshot.generation, chosen).then((rows) => {
      if (active) setOtherEpisodes({ season: chosen, rows });
    }, () => {
      if (active) setError(t.labels.emptyResults);
    });
    return () => { active = false; };
  }, [chosen, currentSeason, snapshot.generation, t.labels.emptyResults]);
  useEffect(() => { current.current?.scrollIntoView?.({ block: "center", behavior: reducedMotion ? "auto" : "smooth" }); }, [episodes, reducedMotion, context?.itemId]);
  const seasons = [...(context?.seasons ?? [])].sort((a, b) => (a.seasonNumber || Infinity) - (b.seasonNumber || Infinity));
  return <>
    {seasons.length > 0 && <div className="player-seasons" aria-label={t.drawer.tabs.episodes}>
      {seasons.map((season) => <button key={season.id} aria-pressed={season.id === chosen} className="player-button"
        onClick={() => setSeason(season.id)}>{season.seasonNumber === 0 ? t.labels.specialSeason : season.name}
        {season.id === currentSeason && <i className="player-dot" />}</button>)}
    </div>}
    <PanelError error={error} />
    {!episodes && !error && <p role="status">{t.labels.loading}</p>}
    {episodes?.length === 0 && <p className="player-muted">{t.episodes.empty}</p>}
    {episodes?.map((episode) => {
      const playing = episode.itemId === context?.itemId;
      const image = resolveRexImageUrl(episode.thumbUrl);
      const minutes = Math.floor(ticksToSeconds(episode.runtimeTicks) / 60);
      const progress = computeProgressPercent(
        episode.positionTicks,
        episode.runtimeTicks,
        episode.playedPercentage,
      );
      return <button key={episode.itemId} ref={playing ? current : null} className="player-episode player-list-row"
        aria-current={playing ? "true" : undefined} disabled={episodePending || playing} onClick={() => switchEpisode(episode.itemId)} lang={locale}>
        <span className="player-episode-image">
          {episode.episodeNumber ?? "—"}{image && <img src={image} alt="" loading="lazy" onError={(event) => { event.currentTarget.hidden = true; }} />}
          {episode.played && <CheckIcon size={14} />}
          {playing && <span className="player-equalizer" aria-hidden="true"><i /><i /><i /></span>}
          {progress > 0 && <i className="player-episode-progress" style={{ width: `${progress}%` }} />}
        </span>
        <span><small>{[episode.episodeNumber != null ? `E${String(episode.episodeNumber).padStart(2, "0")}` : "", minutes > 0 ? `${minutes}m` : ""].filter(Boolean).join(" · ")}
          {playing && <span className="player-badge">{t.episodes.nowPlaying}</span>}</small><strong className="line-clamp-2">{episode.name}</strong></span>
      </button>;
    })}
  </>;
}
export function trackLabel(track: TrackInfo, t: PanelProps["t"], locale: PanelProps["locale"]) {
  let language = track.lang || "";
  if (language) {
    try { language = new Intl.DisplayNames([locale], { type: "language" }).of(language) ?? language; }
    catch { /* Some containers use non-BCP 47 language tags. */ }
  }
  return [language, track.title].filter(Boolean).join(" · ") || fmt(t.labels.unknownTrack, { id: track.id });
}
export function AudioTrackPanel({ t, snapshot, locale, settings, acceptSnapshot }: PanelProps) {
  const { run, busy, error } = usePanelRequest(locale);
  const gen = snapshot.generation;
  const tracks = snapshot.tracks.filter((track) => track.kind === "audio");
  const changeDelay = (value: number) => {
    void playerSetAudioDelay(gen, value).then(acceptSnapshot, (error: unknown) => { void run(() => Promise.reject(error)); });
  };
  return <>
    <PanelError error={error} />
    <Section title={t.audio.tracks} scope={t.drawer.scopeSession}>
      {!tracks.length && <p className="player-muted">{t.audio.noTracks}</p>}
      {tracks.map((track) => {
        const selected = snapshot.selectedTracks.audioId === track.id;
        return <button key={track.id} className="player-list-row" aria-pressed={selected} disabled={busy}
          onClick={() => void run(() => playerSetTracks(gen, { audioId: track.id }), acceptSnapshot)}>
          <strong>{trackLabel(track, t, locale)} {selected && <CheckIcon />}</strong>
          <span className="player-badges">{[track.codec?.toUpperCase(), track.channels, track.isDefault && t.audio.defaultTag, track.isExternal && t.audio.externalTag].filter(Boolean)
            .map((item, index) => <span key={index} className="player-badge">{item}</span>)}</span>
        </button>;
      })}
      {snapshot.capabilities.audioExclusiveActive && <small>{[t.labels.audioExclusive, snapshot.capabilities.currentAo].filter(Boolean).join(" · ")}</small>}
    </Section>
    <Section title={t.audio.delay} scope={t.drawer.scopeSession}>
      <DelayField label={t.audio.delay} reset={t.audio.resetDelay} value={snapshot.audioDelaySec} step={0.05} limit={5} onChange={changeDelay} />
    </Section>
    <button className="player-button" onClick={() => void openSettingsWindow("picture-sound")}>
      {t.audio.openLangSettings} {String(settings["audio.preferredLang"]?.value ?? "")}
    </button>
  </>;
}
