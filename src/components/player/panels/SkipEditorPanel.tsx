import { useEffect, useState } from "react";
import { EditIcon, FlagMarkerIcon, PlayFillIcon, TrashIcon } from "@/design-system/icons";
import { fmt } from "@/i18n";
import { openSettingsWindow, playerSkipDeleteManual, playerSkipList, playerSkipUpsertManual } from "@/lib/tauri";
import { SKIP_KINDS, type ManualSkipInput, type ManualSkipSegmentDto, type SegmentInfo, type SkipMode, type SkipSessionStateDto } from "@/types/player";
import { formatTime } from "../PlayerTimeline";
import { segmentColors, segmentKind, skipModeKeys, type SkipModeKey } from "../skipStateMachine";
import { Choice, PanelError, Section, usePanelRequest, type PanelProps } from "./shared";

const initialMarker: ManualSkipInput = { kind: "intro", anchor: "absolute", startSec: 0, endSec: 0, scope: "episode", title: null };
const sourceNames: Record<string, string> = { emby: "Emby", theintrodb: "TheIntroDB", introdb: "IntroDB", publicmetadb: "PublicMetaDB" };
const roundTime = (value: number) => Math.round(value * 100) / 100;
export function SkipEditorPanel({ t, snapshot, context, locale, segments, onSegments, seek, skipOverrides, setSkipOverride }: PanelProps & {
  segments: SegmentInfo[]; onSegments: (state: SkipSessionStateDto, action: "save" | "delete", changedId?: string) => void;
  seek: (time: number) => void; skipOverrides: Partial<Record<SkipModeKey, SkipMode>>; setSkipOverride: (key: SkipModeKey, mode: SkipMode | "") => void;
}) {
  const [marker, setMarker] = useState(initialMarker);
  const [manual, setManual] = useState<ManualSkipSegmentDto[]>([]);
  const { run, busy, error } = usePanelRequest(locale);
  const gen = snapshot.generation;
  useEffect(() => { if (gen > 0) void run(() => playerSkipList(gen), ({ manualRecords }) => setManual(manualRecords)); }, [gen]);
  const duration = snapshot.duration;
  const fromEnd = marker.anchor === "fromEnd";
  const rawPosition = fromEnd ? duration - snapshot.position : snapshot.position;
  const timeValid = marker.startSec >= 0 && marker.endSec <= duration;
  const rangeValid = marker.endSec - marker.startSec >= 2;
  const touched = Boolean(marker.startSec || marker.endSec || marker.id);
  const setTime = (key: "startSec" | "endSec", value: number) => {
    setMarker((current) => ({ ...current, [key]: roundTime(Math.max(0, Math.min(duration, value || 0))) }));
  };
  const mark = (key: "startSec" | "endSec") => {
    const field = fromEnd ? key === "startSec" ? "endSec" : "startSec" : key;
    setTime(field, rawPosition);
  };
  const apply = (result: SkipSessionStateDto, action: "save" | "delete", changedId?: string) => {
    setManual(result.manualRecords);
    onSegments(result, action, changedId);
  };
  const save = () => void run(() => playerSkipUpsertManual(gen, marker), (result) => {
    apply(result, "save", marker.id);
    setMarker(initialMarker);
  });
  const absoluteRange = (record: ManualSkipSegmentDto) => record.anchor === "absolute"
    ? { start: record.startSec, end: record.endSec } : { start: duration - record.endSec, end: duration - record.startSec };
  const entries = [...segments, ...manual.filter((record) => !segments.some((entry) => entry.id === record.id))
    .map((record) => ({ id: record.id, kind: record.kind, source: "manual", ...absoluteRange(record) }))].sort((a, b) => a.start - b.start);
  return <div data-testid="skip-editor">
    <PanelError error={error} />
    <Section title={t.skip.editorTitle} scope={t.drawer.scopeSession}>
      <p>{t.skip.currentPosition} <strong className="tabular-nums">{formatTime(snapshot.position)}</strong></p>
      {(["startSec", "endSec"] as const).map((key) => {
        const start = key === "startSec";
        const field = fromEnd ? start ? "endSec" : "startSec" : key;
        const label = start ? t.skip.startLabel : t.skip.endLabel;
        const step = fromEnd ? -1 : 1;
        return <div className="player-marker-row" key={key}>
          <label>{label}{fromEnd && ` (${t.skip.secondsFromEnd})`}<input type="number" min={0} max={duration} step={0.01} value={marker[field]}
            onChange={(event) => setTime(field, event.currentTarget.valueAsNumber)} /></label>
          <div className="player-panel-actions">
            <button className="player-button" aria-label={`${label} −1s`} onClick={() => setTime(field, marker[field] - step)}>−1s</button>
            <button className="player-button" aria-label={`${label} +1s`} onClick={() => setTime(field, marker[field] + step)}>+1s</button>
            <button className="player-button" data-testid={start ? "skip-mark-start" : "skip-mark-end"} onClick={() => mark(key)}>
              <FlagMarkerIcon />{start ? t.skip.markStart : t.skip.markEnd}</button>
          </div>
        </div>;
      })}
      <div className="player-badges" role="group" aria-label={t.labels.kind}>{SKIP_KINDS.map((kind) => <button className="player-button" key={kind}
        aria-pressed={marker.kind === kind} onClick={() => setMarker({ ...marker, kind })}><i className="player-dot" style={{ backgroundColor: segmentColors[kind] }} />{t.skip.kind[kind]}</button>)}</div>
      <Choice label={t.labels.scope} value={marker.scope}
        options={[["episode", t.labels.episodeScope], ["season", t.labels.seasonScope, !(context?.seriesId && context?.catalogId && context?.seasonNumber != null)]]}
        onChange={(scope) => setMarker({ ...marker, scope })} />
      <Choice label={t.skip.startLabel + " / " + t.skip.endLabel} value={marker.anchor}
        options={[["absolute", t.labels.absolute], ["fromEnd", t.labels.fromEnd]]}
        onChange={(anchor) => {
          if (anchor === marker.anchor) return;
          setMarker({ ...marker, anchor, startSec: roundTime(Math.max(0, duration - marker.endSec)), endSec: roundTime(Math.max(0, duration - marker.startSec)) });
        }} />
      {touched && !(timeValid && rangeValid) && <small className="text-[var(--warning)]">{timeValid ? t.labels.minimumMarker : t.labels.invalidMarker}</small>}
      <div className="player-panel-actions">
        <button className="player-button" onClick={() => setMarker(initialMarker)}>{t.labels.clear}</button>
        <button className="player-button" disabled={!gen || !timeValid || !rangeValid || busy} onClick={save}>{t.skip.saveMarker}</button>
      </div>
    </Section>
    <Section title={fmt(t.skip.allSegments, { count: entries.length })}>
      {!entries.length && <small>{t.skip.emptySegments}</small>}
      {entries.map((entry) => {
        const kind = segmentKind(entry.kind);
        const record = manual.find((record) => record.id === entry.id);
        return <div className="player-segment-row" key={entry.id}>
          <div><strong><i className="player-dot" style={{ backgroundColor: segmentColors[kind] }} />{t.skip.kind[kind]}</strong>
            <span className="player-badge">{entry.source === "manual" ? t.skip.sourceManual : sourceNames[entry.source] ?? entry.source}</span>
            <small>{formatTime(entry.start)} – {formatTime(entry.end)}</small></div>
          <button className="player-icon" title={t.skip.jumpToStart} aria-label={t.skip.jumpToStart} onClick={() => seek(entry.start)}><PlayFillIcon size={12} /></button>
          {entry.source === "manual" && <>
            {record && <button className="player-icon" aria-label={t.labels.edit} onClick={() => setMarker(record)}><EditIcon size={13} /></button>}
            <button className="player-icon" aria-label={t.labels.delete} disabled={busy}
              onClick={() => void run(() => playerSkipDeleteManual(gen, entry.id), (result) => apply(result, "delete", entry.id))}><TrashIcon size={13} /></button>
          </>}
        </div>;
      })}
    </Section>
    <Section title={t.toolbar.skip} scope={t.drawer.scopeSession}>
      {skipModeKeys.map((key, index) => <Choice key={key} label={[t.skip.kind.intro, t.skip.kind.credits, t.skip.kind.clips][index]}
        value={skipOverrides[key] ?? ""} options={[["", t.labels.followDefault], ["manual", t.labels.manual], ["auto", t.labels.auto], ["off", t.labels.off]]}
        onChange={(mode) => setSkipOverride(key, mode)} />)}
      <button className="player-button" onClick={() => void openSettingsWindow("playback")}>{t.skip.manageSources}</button>
    </Section>
  </div>;
}
