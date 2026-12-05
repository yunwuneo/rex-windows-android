import { useState } from "react";
import { InlineBanner } from "@/components/ui/Primitives";
import { Switch } from "@/components/ui/Switch";
import { playerListMediaModules, rexscriptGetDanmuDetail, rexscriptSearchDanmu } from "@/lib/tauri";
import { fmt } from "@/i18n";
import type { PlayerMediaModuleView } from "@/types/player";
import type { PlayerDanmuAnimeView, PlayerDanmuEpisodeView } from "@/types/rexscript";
import { Choice, PanelError, RangeField, Section, usePanelRequest, type PanelProps } from "./shared";
import type { DanmuSettings } from "../DanmuCanvas";

export const danmuDefaults: DanmuSettings = {
  enabled: true, opacity: 0.85, maxLines: 8, lineSpacing: 6, allowTop: true, allowBottom: true, allowScroll: true,
  convertFixedToScroll: false, keywordFilters: [],
};
export interface DanmuPanelState {
  busy: boolean;
  label: string;
  count: number;
  filtered: number;
  error: string;
  expiredRequest: number | null;
  truncated: boolean;
  load: (moduleId: string, episodeRef: string, title: string) => void;
  reload: () => void;
  importLocal: () => void;
}
export function DanmuPanel({ t, snapshot, context, locale, reducedMotion, danmu, view, set }: PanelProps & {
  reducedMotion: boolean; danmu: DanmuSettings; view: DanmuPanelState;
  set: <K extends keyof DanmuSettings>(key: K, value: DanmuSettings[K]) => void;
}) {
  const { run, busy, error } = usePanelRequest(locale);
  const [search, setSearch] = useState(false);
  const [query, setQuery] = useState(context?.seriesName ?? snapshot.title ?? "");
  const [moduleId, setModuleId] = useState("");
  const [modules, setModules] = useState<PlayerMediaModuleView[] | null>(null);
  const [results, setResults] = useState<PlayerDanmuAnimeView[] | null>(null);
  const [episodes, setEpisodes] = useState<PlayerDanmuEpisodeView[] | null>(null);
  const [keyword, setKeyword] = useState("");
  const [lastExpiredRequest, setLastExpiredRequest] = useState(view.expiredRequest);
  if (lastExpiredRequest !== view.expiredRequest) {
    setLastExpiredRequest(view.expiredRequest);
    if (view.expiredRequest !== null) {
      setResults(null);
      setEpisodes(null);
    }
  }
  const addKeyword = () => {
    const value = keyword.trim();
    if (!value || danmu.keywordFilters.length >= 50 || danmu.keywordFilters.some((word) => word.toLowerCase() === value.toLowerCase())) return;
    set("keywordFilters", [...danmu.keywordFilters, value]);
    setKeyword("");
  };
  return <div data-testid="danmu-panel">
    <PanelError error={view.error || error} />
    <Section title={t.toolbar.danmu} scope={t.drawer.scopeSession}>
      <Switch checked={danmu.enabled} onChange={(checked) => set("enabled", checked)} label={t.danmu.masterToggle} />
      <small role="status">{view.busy ? t.labels.loading : view.label
        ? `${view.label} · ${fmt(t.danmu.loadedCount, { count: view.count })}` : t.danmu.unbound}</small>
      {view.truncated && <small className="text-[var(--warning)]">{t.labels.truncated}</small>}
      {view.expiredRequest !== null && <InlineBanner tone="info">{t.danmu.expiredBinding}</InlineBanner>}
      <div className="player-panel-actions">
        <button className="player-button" disabled={!snapshot.generation} aria-expanded={search} onClick={() => {
          setSearch(!search);
          if (!modules) void run(() => playerListMediaModules("danmu"), (entries) => {
            setModules(entries); setModuleId(entries[0]?.installId ?? "");
          });
        }}>{t.danmu.searchSource}</button>
        <button className="player-button" disabled={!snapshot.generation || view.busy} onClick={view.importLocal}>{t.danmu.importLocal}</button>
        <button className="player-button" disabled={!view.label || view.busy} onClick={view.reload}>{t.danmu.reload}</button>
      </div>
      {search && <form className="player-panel-section" onSubmit={(event) => {
        event.preventDefault();
        setEpisodes(null);
        if (moduleId) void run(() => rexscriptSearchDanmu(moduleId, snapshot.generation, query.trim() || undefined), setResults);
      }}>
        <input aria-label={t.danmu.searchSource} placeholder={t.danmu.searchPlaceholder} value={query} onChange={(e) => setQuery(e.currentTarget.value)} />
        <Choice label={t.danmu.searchSource} value={moduleId}
          options={modules?.map((entry) => [entry.installId, entry.title]) ?? []}
          onChange={(value) => { setModuleId(value); setResults(null); setEpisodes(null); }} />
        <button className="player-button" type="submit" disabled={busy || !moduleId}>{busy ? t.labels.loading : t.labels.search}</button>
        {modules?.length === 0 && <small>{t.labels.emptyResults}</small>}
        {results?.length === 0 && <small>{t.labels.emptyResults}</small>}
        {results?.map((anime) => <button className="player-list-row" type="button" key={anime.animeRef} disabled={busy}
          onClick={() => {
            if (anime.episodes?.length) setEpisodes(anime.episodes);
            else void run(() => rexscriptGetDanmuDetail(moduleId, snapshot.generation, anime.animeRef), setEpisodes);
          }}>{anime.animeTitle}</button>)}
        {episodes && <h3>{t.danmu.selectEpisode}</h3>}
        {episodes?.map((episode) => <button className="player-list-row" type="button" key={episode.episodeRef} disabled={view.busy}
          onClick={() => view.load(moduleId, episode.episodeRef, episode.episodeTitle)}>{episode.episodeTitle}</button>)}
      </form>}
    </Section>
    <Section title={t.danmu.displaySection} scope={t.drawer.scopeSession}>
      {reducedMotion && <InlineBanner tone="info">{t.danmu.reducedMotionNotice}</InlineBanner>}
      <RangeField label={t.labels.opacity} value={danmu.opacity} min={0.1} max={1} step={0.05} display={`${Math.round(danmu.opacity * 100)}%`} onChange={(v) => set("opacity", v)} />
      <RangeField label={t.labels.maxLines} value={danmu.maxLines} min={4} max={16} step={1} onChange={(v) => set("maxLines", v)} />
      <RangeField label={t.labels.lineSpacing} value={danmu.lineSpacing} min={2} max={12} step={1} display={`${(1 + danmu.lineSpacing / 20).toFixed(2)}×`} onChange={(v) => set("lineSpacing", v)} />
      {([["allowScroll", t.labels.allowScroll], ["allowTop", t.labels.allowTop], ["allowBottom", t.labels.allowBottom],
        ["convertFixedToScroll", t.labels.convertFixed]] as const).map(([key, label]) =>
          <Switch key={key} checked={danmu[key]} label={label} onChange={(value) => set(key, value)} />)}
    </Section>
    <Section title={t.danmu.keywordSection} scope={t.drawer.scopeSession}>
      <small>{fmt(t.danmu.filteredCount, { count: view.filtered })}</small>
      <div className="player-panel-actions">
        <input aria-label={t.danmu.keywordSection} placeholder={t.danmu.keywordPlaceholder} value={keyword} maxLength={64}
          onChange={(event) => setKeyword(event.currentTarget.value)} onKeyDown={(event) => {
            if (event.key === "Enter" && !event.nativeEvent.isComposing && event.keyCode !== 229) { event.preventDefault(); addKeyword(); }
          }} />
        <button className="player-button" onClick={addKeyword} disabled={!keyword.trim()}>{t.labels.add}</button>
      </div>
      <div className="player-badges">{danmu.keywordFilters.map((word) => <button className="player-badge" key={word} aria-label={`${t.labels.delete} ${word}`}
        onClick={() => set("keywordFilters", danmu.keywordFilters.filter((entry) => entry !== word))}>{word} ×</button>)}</div>
      {danmu.keywordFilters.length > 0 && <button className="player-button" onClick={() => set("keywordFilters", [])}>{t.labels.clear}</button>}
    </Section>
  </div>;
}
