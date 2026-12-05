import type { ReactNode } from "react";
import { AudioTrackIcon, ChevronUpIcon, DanmuIcon, DanmuOffIcon, FullscreenEnterIcon, FullscreenExitIcon, ListEpisodesIcon, NextEpisodeIcon, PauseIcon, PlayFillIcon, PrevEpisodeIcon, SeekBackwardIcon, SeekForwardIcon, SlidersIcon, SourceSwitchIcon, SubtitlesIcon, VolumeHighIcon, VolumeLowIcon, VolumeMuteIcon } from "@/design-system/icons";
import { fmt, type Dictionary } from "@/i18n";
import type { PlayerShortcuts } from "@/types/phase4";
import { formatTime } from "./PlayerTimeline";
import type { PlayerDrawerTab } from "./PlayerDrawer";
import { ToolbarButton, type PlayerPopover } from "./PlayerTopBar";

export function PlayerBottomBar({ t, timeline, width, position, duration, remaining, toggleRemaining, fullscreen, toggleFullscreen, series, previous, next, episode, paused, togglePause, seek, seekBack, seekForward,
  volume, muted, changeVolume, toggleMute, volumeDragging, rate, temporary, cycleRate, drawer, openDrawer, lastDrawer, danmu, subtitles, sourceCount, popover, showPopover, shortcuts }: {
  t: Dictionary["player"]; timeline: ReactNode; width: number; position: number; duration: number;
  remaining: boolean; toggleRemaining: () => void; fullscreen: boolean; toggleFullscreen: () => void;
  series: boolean; previous?: string; next?: string; episode: (direction: "previous" | "next") => void;
  paused: boolean; togglePause: () => void; seek: (delta: number) => void; seekBack: number; seekForward: number;
  volume: number; muted: boolean; changeVolume: (value: number) => void; toggleMute: () => void; volumeDragging: (dragging: boolean) => void;
  rate: number; temporary: boolean; cycleRate: () => void; drawer: PlayerDrawerTab | null; lastDrawer: PlayerDrawerTab;
  openDrawer: (tab: PlayerDrawerTab, trigger: HTMLElement) => void; danmu: boolean; subtitles: number; sourceCount: number;
  popover: PlayerPopover | null; showPopover: (popover: PlayerPopover | null, trigger?: HTMLElement) => void; shortcuts: PlayerShortcuts;
}) {
  const VolumeIcon = muted || volume === 0 ? VolumeMuteIcon : volume < 50 ? VolumeLowIcon : VolumeHighIcon;
  const panel = (tab: PlayerDrawerTab, children: ReactNode) => <ToolbarButton label={t.drawer.tabs[tab]} active={drawer === tab}
    testId={`player-panel-btn-${tab}`} onClick={(event) => openDrawer(tab, event.currentTarget)}>{children}</ToolbarButton>;
  const withShortcut = (label: string, shortcut: string | null) => shortcut ? `${label} (${shortcut})` : label;
  const slider = <input className="player-volume-slider" aria-label={t.labels.volumeControl} data-player-slider type="range" min={0} max={100}
    value={volume} onChange={(event) => changeVolume(event.currentTarget.valueAsNumber)}
    onPointerDown={(event) => { event.currentTarget.setPointerCapture?.(event.pointerId); volumeDragging(true); }}
    onPointerUp={() => volumeDragging(false)} onLostPointerCapture={() => volumeDragging(false)} onPointerCancel={() => volumeDragging(false)} />;
  return <footer className="player-bottombar" data-testid="player-bottombar">
    <div className="player-time-row"><span data-testid="player-current-time">{formatTime(position)}</span>{timeline}
      <button title={t.controls.remainingToggle} aria-label={remaining ? t.labels.remaining : t.labels.total} onClick={toggleRemaining}>
        {remaining ? `−${formatTime(Math.max(0, duration - position))}` : formatTime(duration)}
      </button>
    </div>
    <div className="player-transport">
      <div>
        {series && <button className="player-icon" disabled={!previous} title={withShortcut(previous ?? t.controls.prevEpisode, shortcuts.previousEpisode)}
          aria-label={t.controls.prevEpisode} onClick={() => episode("previous")}><PrevEpisodeIcon /></button>}
        <ToolbarButton label={paused ? t.play : t.pause} className="player-play" onClick={togglePause} testId="player-play-btn">
          {paused ? <PlayFillIcon size={18} /> : <PauseIcon size={18} />}
        </ToolbarButton>
        <ToolbarButton label={withShortcut(fmt(t.controls.seekBackSecs, { secs: seekBack }), shortcuts.seekBackward)} onClick={() => seek(-seekBack)}>
          <SeekBackwardIcon size={18} /><small className="player-seek-badge">{seekBack}</small>
        </ToolbarButton>
        <ToolbarButton label={withShortcut(fmt(t.controls.seekForwardSecs, { secs: seekForward }), shortcuts.seekForward)} onClick={() => seek(seekForward)}>
          <SeekForwardIcon size={18} /><small className="player-seek-badge">{seekForward}</small>
        </ToolbarButton>
        {series && <button className="player-icon" disabled={!next} title={withShortcut(next ?? t.controls.nextEpisode, shortcuts.nextEpisode)}
          aria-label={t.controls.nextEpisode} onClick={() => episode("next")}><NextEpisodeIcon /></button>}
      </div>
      <div>
        <div className="player-volume">
          <ToolbarButton label={muted || !volume ? t.controls.unmute : t.controls.mute} onClick={toggleMute}><VolumeIcon /></ToolbarButton>
          {width < 760 && <button className="player-volume-open" aria-label={t.labels.volumeControl}
            aria-expanded={popover === "volume"} onClick={(event) => showPopover(popover === "volume" ? null : "volume", event.currentTarget)}>
            <ChevronUpIcon size={11} />
          </button>}
          {width >= 760 && slider}
          {width >= 900 && <small>{volume}%</small>}
          {width < 760 && popover === "volume" && <div data-player-popover className="player-volume-popover rex-player-glass">
            {slider}<span>{volume}%</span>
          </div>}
        </div>
        <button className="player-icon player-icon-text rex-player-glass" aria-label={t.drawer.tabs.speedVideo} title={t.speedVideo.rateSection}
          data-testid="player-rate-btn" aria-pressed={temporary || rate !== 1 || drawer === "speedVideo"}
          onContextMenu={(event) => { event.preventDefault(); cycleRate(); }}
          onClick={(event) => openDrawer("speedVideo", event.currentTarget)}>
          {rate}× {temporary && <small className="player-badge">{t.controls.tempRateBadge}</small>}
        </button>
        {series && width >= 480 && panel("episodes", <ListEpisodesIcon />)}
        {width >= 425 && panel("sources", <><SourceSwitchIcon />{sourceCount > 1 && <small className="player-corner-badge">{sourceCount}</small>}</>)}
        {width >= 520 && panel("subtitles", <><SubtitlesIcon />{subtitles === 2 && <small className="player-corner-badge">2</small>}</>)}
        {width >= 840 && panel("audio", <AudioTrackIcon />)}
        {width >= 780 && panel("danmu", danmu ? <DanmuIcon /> : <DanmuOffIcon />)}
        <ToolbarButton label={t.controls.morePanels} onClick={(event) => openDrawer(lastDrawer, event.currentTarget)}><SlidersIcon /></ToolbarButton>
        <ToolbarButton label={fullscreen ? t.exitFullscreen : t.fullscreen} className={width >= 880 ? "player-icon-text" : ""} onClick={toggleFullscreen}>
          {fullscreen ? <FullscreenExitIcon /> : <FullscreenEnterIcon />}{width >= 880 && (fullscreen ? t.exitFullscreen : t.fullscreen)}
        </ToolbarButton>
      </div>
    </div>
  </footer>;
}
