import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { AlertCircleIcon, AlertTriangleIcon, CameraCaptureIcon, CheckIcon, ClockIcon, GaugeSpeedIcon, InfoIcon, SeekBackwardIcon, SeekForwardIcon, SpinnerIcon, VolumeHighIcon, VolumeMuteIcon } from "@/design-system/icons";
import { DanmuCanvas, type DanmuSettings } from "@/components/player/DanmuCanvas";
import { PixelDinoLoader } from "@/components/player/PixelDinoLoader";
import { PlayerBottomBar } from "@/components/player/PlayerBottomBar";
import { PlayerDrawer, type PlayerDrawerTab } from "@/components/player/PlayerDrawer";
import { PlayerEchoToast, type PlayerEcho } from "@/components/player/PlayerEchoToast";
import { formatTime, PlayerTimeline } from "@/components/player/PlayerTimeline";
import { DEFAULT_PLAYER_TOOLBAR, parseToolbar, PlayerTopBar, TOOLBAR_STORAGE_KEY, type PlayerPopover, type PlayerToolbarConfig } from "@/components/player/PlayerTopBar";
import { formatKbps, StartupSpecHud } from "@/components/player/StartupSpecHud";
import { SkipOverlay, useSkipOverlay } from "@/components/player/SkipOverlay";
import { defaultSkipMode, skipModeKey, type SkipModeKey } from "@/components/player/skipStateMachine";
import { playerShortcuts, usePlayerShortcuts } from "@/components/player/playerShortcuts";
import { AudioTrackPanel, EpisodesPanel, isSeries, SourcesPanel, transportLabel } from "@/components/player/panels/PlaybackPanels";
import { SubtitlesPanel, subtitleStyleDefaults } from "@/components/player/panels/SubtitlesPanel";
import { danmuDefaults, DanmuPanel } from "@/components/player/panels/DanmuPanel";
import { InfoTuningPanel, RATE_PRESETS, SpeedVideoPanel } from "@/components/player/panels/VideoPanels";
import { SkipEditorPanel } from "@/components/player/panels/SkipEditorPanel";
import { useDanmuSource } from "@/components/player/useDanmuSource";
import { usePlayerSession } from "@/components/player/usePlayerSession";
import { usePlayerPreferences } from "@/components/player/usePlayerPreferences";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { sourcePrefKey } from "@/lib/playbackSourcePreference";
import { focusMainWindow, isTauriRuntime, openSettingsWindow, playerApplySubtitleStyle, playerCaptureScreenshot, playerCloseWindow, playerRetryCurrent, playerSeek,
  playerSetRate, playerSetTopmost, playerSetTracks, playerSetVideoTuning, playerSetVolume, playerSwitchEpisode, playerSwitchSource, playerToggleFullscreen, playerTogglePause, requestPlayerDebugLoad, requestPlayerSmbBinding } from "@/lib/tauri";
import { useAppStore, useReducedMotion } from "@/stores/appStore";
import type { SkipMode, SkipNotice, SkipSessionStateDto, SubtitleStylePatch, TrackSelectionPatch, VideoTuningPatch } from "@/types/player";
import type { PlayerShortcutAction } from "@/types/phase4";
import "./player.css";

export function PlayerWindow() {
  const locale = useAppStore((state) => state.locale);
  const settings = useAppStore((state) => state.settingsMap);
  const reducedMotion = useReducedMotion();
  const t = dictionaries[locale].player;
  const describe = (error: unknown) => getLocalizedErrorMessage(parseAppError(error), locale);
  const [status, setStatus] = useState<ReturnType<typeof parseAppError> | null>(null);
  const [sourceWarning, setSourceWarning] = useState("");
  const { snapshot, snapshotRef, windowState, setWindowState, context, acceptSnapshot } = usePlayerSession(
    (error) => setStatus(parseAppError(error)),
    (event) => {
      setSourceWarning(describe({ code: event.reason, message: "" }));
      if (sourcePreferenceKey && event.restoredSourceId && localStorage.getItem(sourcePreferenceKey) === event.failedSourceId) {
        localStorage.setItem(sourcePreferenceKey, event.restoredSourceId);
      }
    },
  );
  const gen = snapshot.generation;
  useEffect(() => {
    if (gen > 0 && snapshot.phase !== "error") setStatus(null);
  }, [gen, snapshot.phase]);
  const mediaKey = context?.mediaKey ?? snapshot.mediaId ?? "";
  const sourcePreferenceKey = context?.catalogId && context.itemId ? sourcePrefKey(context.catalogId, context.itemId) : null;
  const prefs = usePlayerPreferences(settings, String(gen), describe, snapshot.activeVideoEnhancement);
  const shortcuts = playerShortcuts(settings["controls.shortcuts"]?.value);
  const seekBack = Number(settings["controls.seekBackwardSecs"]?.value ?? 10);
  const seekForward = Number(settings["controls.seekForwardSecs"]?.value ?? 15);
  const longRate = Number(settings["controls.longPressRate"]?.value ?? 2);
  const series = isSeries(context);

  const root = useRef<HTMLElement>(null);
  const [width, setWidth] = useState(window.innerWidth);
  const [visible, setVisible] = useState(true);
  const [drawer, setDrawer] = useState<PlayerDrawerTab | null>(null);
  const lastDrawer = useRef<PlayerDrawerTab>("speedVideo");
  const drawerTrigger = useRef<HTMLElement | null>(null);
  const [popover, setPopover] = useState<PlayerPopover | null>(null);
  const popoverTrigger = useRef<HTMLElement | null>(null);
  const [chromeHover, setChromeHover] = useState(false);
  const [chromeFocus, setChromeFocus] = useState(false);
  const [drag, setDrag] = useState<number | null>(null);
  const [volumeDrag, setVolumeDrag] = useState(false);
  const cancelDrag = useRef<(() => boolean) | null>(null);
  const [hudPin, setHudPin] = useState<{ gen: number; enabled: boolean } | null>(null);
  const [toolbar, setToolbarState] = useState(() => {
    try { return parseToolbar(localStorage.getItem(TOOLBAR_STORAGE_KEY)); }
    catch { return DEFAULT_PLAYER_TOOLBAR; }
  });
  const suppressChrome = windowState.liveResizing || ["entering", "exiting"].includes(windowState.fullscreenPhase ?? "");
  const docked = drawer !== null && width >= 720;
  const available = width - (docked ? 320 : 0);
  useEffect(() => {
    const node = root.current;
    if (!node) return;
    const resize = () => setWidth(node.clientWidth || window.innerWidth);
    const observer = new ResizeObserver(resize);
    observer.observe(node);
    resize();
    const onStorage = (event: StorageEvent) => { if (event.key === TOOLBAR_STORAGE_KEY) setToolbarState(parseToolbar(event.newValue)); };
    const blur = () => { setVolumeDrag(false); setChromeHover(false); };
    window.addEventListener("resize", resize);
    window.addEventListener("storage", onStorage);
    window.addEventListener("blur", blur);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", resize);
      window.removeEventListener("storage", onStorage);
      window.removeEventListener("blur", blur);
    };
  }, []);
  const setToolbar = (config: PlayerToolbarConfig) => {
    setToolbarState(config);
    localStorage.setItem(TOOLBAR_STORAGE_KEY, JSON.stringify(config));
  };
  const closePopover = (focus = false) => {
    setPopover(null);
    if (focus) popoverTrigger.current?.focus({ preventScroll: true });
  };
  const showPopover = (next: PlayerPopover | null, trigger?: HTMLElement) => {
    if (trigger) popoverTrigger.current = trigger;
    if (next) { setPopover(next); setVisible(true); }
    else closePopover(true);
  };
  const closeDrawer = () => {
    setDrawer(null);
    drawerTrigger.current?.focus({ preventScroll: true });
  };
  const openDrawer = (tab: PlayerDrawerTab, trigger?: HTMLElement) => {
    if (drawer === tab) { closeDrawer(); return; }
    if (!drawer) drawerTrigger.current = popover ? popoverTrigger.current : trigger ?? null;
    setPopover(null);
    setDrawer(tab);
    if (tab !== "skip") lastDrawer.current = tab;
    setVisible(true);
  };
  const hideTimer = useRef(0);
  const pinned = snapshot.paused || snapshot.phase !== "playing" || chromeHover || chromeFocus || drag !== null || volumeDrag || Boolean(drawer || popover);
  const pinRef = useRef(pinned);
  pinRef.current = pinned;
  const startHideTimer = useCallback(() => {
    window.clearTimeout(hideTimer.current);
    if (!pinRef.current) hideTimer.current = window.setTimeout(() => setVisible(false), 2400);
  }, []);
  const wake = useCallback(() => { setVisible(true); startHideTimer(); }, [startHideTimer]);
  useEffect(() => {
    if (pinned) setVisible(true);
    startHideTimer();
    return () => window.clearTimeout(hideTimer.current);
  }, [pinned, startHideTimer]);
  useEffect(() => {
    if (drawer === "episodes" && context && !series) setDrawer("sources");
  }, [drawer, series, context]);

  const [echo, setEcho] = useState<PlayerEcho | null>(null);
  const echoTimer = useRef(0);
  const showEcho = (echo: PlayerEcho, ms = 1200) => {
    setEcho(echo);
    window.clearTimeout(echoTimer.current);
    echoTimer.current = window.setTimeout(() => setEcho(null), ms);
  };
  useEffect(() => () => window.clearTimeout(echoTimer.current), []);
  const notify = (text: string) => showEcho({ icon: <InfoIcon />, text }, 1800);
  const commandError = (error: unknown) => {
    const parsed = parseAppError(error);
    if (!["player.staleGeneration", "player.dialogCancelled"].includes(parsed.code)) notify(getLocalizedErrorMessage(parsed, locale));
  };
  const [rateOverride, setRateOverride] = useState<{ gen: number; rate: number } | null>(null);
  const [temporary, setTemporary] = useState<{ gen: number; rate: number } | null>(null);
  const held = useRef<{ gen: number; restore: number } | null>(null);
  const rateQueue = useRef(Promise.resolve());
  const usualRate = rateOverride?.gen === gen ? rateOverride.rate : held.current?.gen === gen ? held.current.restore : snapshot.rate;
  const tempRate = temporary?.gen === gen ? temporary.rate : null;
  const queueRate = (rate: number, targetGen: number, showError = true) => {
    const apply = async () => {
      if (snapshotRef.current.generation !== targetGen) return;
      try {
        const next = isTauriRuntime() ? await playerSetRate(rate, targetGen) : { ...snapshotRef.current, rate };
        if (snapshotRef.current.generation === targetGen && next.generation === targetGen) {
          acceptSnapshot({ ...snapshotRef.current, rate: next.rate });
        }
      } catch (error) { if (showError) commandError(error); }
    };
    rateQueue.current = rateQueue.current.then(apply, apply);
  };
  const holdStart = () => {
    const current = snapshotRef.current;
    if (!current.voConfigured || current.phase !== "playing" || current.paused) return false;
    held.current = { gen, restore: usualRate };
    setTemporary({ gen, rate: longRate });
    queueRate(longRate, gen);
    return true;
  };
  const holdEnd = () => {
    const active = held.current;
    if (!active) return;
    held.current = null;
    setTemporary(null);
    queueRate(active.restore, active.gen, false);
  };
  const setRate = (value: number) => {
    setRateOverride({ gen, rate: value });
    prefs.change("controls.defaultRate", value);
    if (held.current) held.current.restore = value;
    else queueRate(value, gen);
    showEcho({ icon: <GaugeSpeedIcon />, text: fmt(t.echo.rate, { rate: value }) });
  };
  const applyStyle = async (style: SubtitleStylePatch) => {
    try { await playerApplySubtitleStyle(gen, style); }
    catch (error) { commandError(error); }
  };
  const handleSnapshotCommand = (request: Promise<typeof snapshot>) => void request.then(acceptSnapshot, commandError);
  const applyVideo = (patch: VideoTuningPatch) => {
    handleSnapshotCommand(playerSetVideoTuning(gen, patch).then((next) => {
      if (snapshotRef.current.generation === gen) {
        if (patch.aspectMode !== undefined) prefs.change("video.aspectMode", patch.aspectMode);
        if (patch.hdrMode !== undefined) prefs.change("video.hdrMode", patch.hdrMode);
        if (patch.toneMapping !== undefined) prefs.change("video.dynamicToneMapping", patch.toneMapping);
        if (patch.sdrToHdr !== undefined) prefs.change("video.sdrToHdr", patch.sdrToHdr);
        if (patch.enhancement === next.activeVideoEnhancement) prefs.change("video.enhancement", patch.enhancement);
      }
      return next;
    }));
  };
  const restoreDefaults = () => {
    const defaults = <T,>(key: string, fallback: T) => (settings[key]?.value ?? fallback) as T;
    const styles: SubtitleStylePatch = {};
    for (const key of Object.keys(subtitleStyleDefaults) as (keyof SubtitleStylePatch)[]) {
      if (Object.hasOwn(prefs.values, `subtitle.${key}`)) Object.assign(styles, { [key]: defaults(`subtitle.${key}`, subtitleStyleDefaults[key]) });
    }
    if (Object.keys(styles).length) void applyStyle(styles);
    const video: VideoTuningPatch = {};
    if (Object.hasOwn(prefs.values, "video.aspectMode")) video.aspectMode = defaults("video.aspectMode", "fit");
    if (Object.hasOwn(prefs.values, "video.hdrMode")) video.hdrMode = defaults("video.hdrMode", "auto");
    if (Object.hasOwn(prefs.values, "video.sdrToHdr")) video.sdrToHdr = defaults("video.sdrToHdr", false);
    if (Object.hasOwn(prefs.values, "video.dynamicToneMapping")) video.toneMapping = defaults("video.dynamicToneMapping", "auto");
    if (Object.hasOwn(prefs.values, "video.enhancement")) video.enhancement = defaults("video.enhancement", "off");
    if (Object.keys(video).length) handleSnapshotCommand(playerSetVideoTuning(gen, video));
    if (Object.hasOwn(prefs.values, "controls.defaultRate")) {
      const rate = defaults("controls.defaultRate", 1);
      setRateOverride({ gen, rate });
      queueRate(rate, gen);
    }
    prefs.clear();
  };

  const estimated = useRef<{ gen: number; from: number; to: number } | null>(null);
  const [cancelledAutoPlay, setCancelledAutoPlay] = useState<number | null>(null);
  const seek = (time: number) => {
    const cur = snapshotRef.current;
    if (cur.duration <= 0) return;
    const target = Math.max(0, Math.min(cur.duration, time));
    if (cur.phase === "ended") setCancelledAutoPlay(cur.generation);
    const pending = { gen: cur.generation, from: cur.position, to: target };
    estimated.current = pending;
    if (isTauriRuntime()) void playerSeek(target, cur.generation).then(acceptSnapshot, (error) => {
      if (estimated.current === pending) estimated.current = null;
      commandError(error);
    });
    else acceptSnapshot({ ...cur, position: target });
  };
  const seekRelative = (delta: number) => {
    const cur = snapshotRef.current;
    if (cur.duration <= 0) return;
    const pending = estimated.current;
    const base = pending?.gen === cur.generation && pending.from === cur.position ? pending.to : cur.position;
    const target = Math.max(0, Math.min(cur.duration, base + delta));
    seek(target);
    showEcho({ icon: delta > 0 ? <SeekForwardIcon /> : <SeekBackwardIcon />,
      text: fmt(delta > 0 ? t.echo.seekForward : t.echo.seekBack, { secs: Math.abs(delta), time: formatTime(target) }) }, 1000);
  };
  const setPreview = useCallback((value: number | null) => {
    setDrag(value);
    if (value !== null && snapshotRef.current.phase === "ended") setCancelledAutoPlay(snapshotRef.current.generation);
  }, [snapshotRef]);

  const [editedSegments, setEditedSegments] = useState<{ gen: number; base: typeof snapshot.segments; value: typeof snapshot.segments } | null>(null);
  const segments = editedSegments?.gen === gen && editedSegments.base === snapshot.segments ? editedSegments.value : snapshot.segments;
  const [skipModes, setSkipModes] = useState<{ gen: number; values: Partial<Record<SkipModeKey, SkipMode>> }>({ gen, values: {} });
  const overrides = skipModes.gen === gen ? skipModes.values : undefined;
  const skipMode = useCallback((kind: string) => {
    const key = skipModeKey(kind);
    return overrides?.[key] ?? defaultSkipMode(key, settings);
  }, [overrides, settings]);
  const skip = useSkipOverlay({ generation: gen, mediaKey, position: snapshot.position, segments, mode: skipMode,
    notice: (settings["player.skipAutoNotice"]?.value as SkipNotice | undefined) ?? "before",
    keepManual: settings["player.skipKeepManualAfterCancel"]?.value !== false,
    paused: snapshot.paused || snapshot.pausedForCache || !snapshot.voConfigured, dragging: !context || drag !== null }, seek);

  const danmuEnabled = prefs.preference("danmu.enabled", danmuDefaults.enabled);
  const opacity = prefs.preference("danmu.opacity", danmuDefaults.opacity);
  const maxLines = prefs.preference("danmu.maxLines", danmuDefaults.maxLines);
  const lineSpacing = prefs.preference("danmu.lineSpacing", danmuDefaults.lineSpacing);
  const allowTop = prefs.preference("danmu.allowTop", danmuDefaults.allowTop);
  const allowBottom = prefs.preference("danmu.allowBottom", danmuDefaults.allowBottom);
  const allowScroll = prefs.preference("danmu.allowScroll", danmuDefaults.allowScroll);
  const convertFixedToScroll = prefs.preference("danmu.convertFixedToScroll", danmuDefaults.convertFixedToScroll);
  const keywordFilters = prefs.preference("danmu.keywordFilters", danmuDefaults.keywordFilters);
  const danmu = useMemo<DanmuSettings>(() => ({
    enabled: danmuEnabled, opacity, maxLines, lineSpacing, allowTop, allowBottom, allowScroll, convertFixedToScroll, keywordFilters,
  }), [danmuEnabled, opacity, maxLines, lineSpacing, allowTop, allowBottom, allowScroll, convertFixedToScroll, keywordFilters]);
  const danmuSource = useDanmuSource(gen, mediaKey, danmu, describe);
  const setDanmu = <K extends keyof DanmuSettings,>(key: K, value: DanmuSettings[K]) => prefs.change(`danmu.${key}`, value);
  const [pluginTracks, setPluginTracks] = useState<{ gen: number; ids: number[] }>({ gen, ids: [] });
  const subtitleRestore = useRef<{ gen: number; patch: TrackSelectionPatch } | null>(null);
  const subtitles = Number(snapshot.selectedTracks.primarySubtitleId != null) + Number(snapshot.selectedTracks.secondarySubtitleId != null);
  const toggleSubtitles = () => {
    const { primarySubtitleId, secondarySubtitleId } = snapshot.selectedTracks;
    if (subtitles) {
      subtitleRestore.current = { gen, patch: { primarySubtitleId: primarySubtitleId ?? "off", secondarySubtitleId: secondarySubtitleId ?? "off" } };
      handleSnapshotCommand(playerSetTracks(gen, { primarySubtitleId: "off", secondarySubtitleId: "off" }));
    } else {
      const restore = subtitleRestore.current;
      const tracks = snapshot.tracks.filter((track) => track.kind === "subtitle");
      const first = tracks.find((track) => track.isDefault) ?? tracks[0];
      if (restore?.gen === gen || first) handleSnapshotCommand(playerSetTracks(gen, restore?.gen === gen ? restore.patch : { primarySubtitleId: first?.id }));
    }
  };

  const lastNonZeroVolume = useRef(80);
  const requestedVolume = useRef<{ gen: number; before: number; value: number } | null>(null);
  const queuedVolume = requestedVolume.current;
  const volume = queuedVolume?.gen === gen && queuedVolume.before === snapshot.volume ? queuedVolume.value : snapshot.muted ? 0 : snapshot.volume;
  if (volume > 0) lastNonZeroVolume.current = volume;
  const changeVolume = (value: number) => {
    const next = Math.max(0, Math.min(100, Math.round(value)));
    const current = snapshotRef.current;
    const pending = { gen: current.generation, before: current.volume, value: next };
    requestedVolume.current = pending;
    showEcho({ icon: next ? <VolumeHighIcon /> : <VolumeMuteIcon />, text: next ? fmt(t.echo.volume, { value: next }) : t.echo.muted, progress: next });
    if (isTauriRuntime()) void playerSetVolume(next, current.generation).then((result) => {
      if (requestedVolume.current !== pending) return;
      requestedVolume.current = null;
      if (snapshotRef.current.generation === result.generation) {
        acceptSnapshot({ ...snapshotRef.current, volume: result.volume, muted: result.muted });
      }
    }, (error) => {
      if (requestedVolume.current !== pending) return;
      requestedVolume.current = null;
      commandError(error);
    });
    else {
      requestedVolume.current = null;
      acceptSnapshot({ ...current, volume: next, muted: next === 0 });
    }
  };
  const toggleMute = () => changeVolume(volume ? 0 : lastNonZeroVolume.current);
  const togglePause = () => {
    const current = snapshotRef.current;
    if (isTauriRuntime()) handleSnapshotCommand(playerTogglePause(current.generation));
    else acceptSnapshot({ ...current, paused: !current.paused, phase: current.paused ? "playing" : "paused" });
  };
  const toggleFullscreen = (value = !windowState.fullscreen) => {
    if (isTauriRuntime()) handleSnapshotCommand(playerToggleFullscreen(value));
    else setWindowState((state) => ({ ...state, fullscreen: value }));
  };
  const capture = () => void playerCaptureScreenshot(gen).then((result) => {
    showEcho({ icon: <><CameraCaptureIcon /><CheckIcon className="text-[var(--success)]" /></>, text: t.echo.captureSaved, title: `${result.folderLabel} / ${result.fileName}` }, 2000);
  }, (error) => showEcho({ icon: <AlertCircleIcon className="text-[var(--danger)]" />, text: fmt(t.echo.captureFailed, { reason: describe(error) }) }, 2000));

  const [pendingSource, setPendingSource] = useState<string | null>(null);
  const [remembered, setRemembered] = useState<{ mediaKey: string; enabled: boolean } | null>(null);
  const remembering = remembered?.mediaKey === mediaKey ? remembered.enabled : Boolean(sourcePreferenceKey && localStorage.getItem(sourcePreferenceKey));
  const setRemembering = (enabled: boolean) => {
    setRemembered({ mediaKey, enabled });
    if (!sourcePreferenceKey) return;
    if (enabled && context?.currentMediaSourceId) localStorage.setItem(sourcePreferenceKey, context.currentMediaSourceId);
    else localStorage.removeItem(sourcePreferenceKey);
  };
  const sourceLock = useRef(false);
  const switchSource = (id?: string, line?: number) => {
    if (sourceLock.current) return;
    sourceLock.current = true;
    setPendingSource(id ?? `line:${line}`);
    setSourceWarning("");
    void playerSwitchSource(gen, id, line).then((result) => {
      acceptSnapshot(result.snapshot);
      if (remembering && sourcePreferenceKey && result.mediaSourceId) localStorage.setItem(sourcePreferenceKey, result.mediaSourceId);
    }, (error) => setSourceWarning(describe(error))).finally(() => { sourceLock.current = false; setPendingSource(null); });
  };
  const episodeLock = useRef(false);
  const [episodePending, setEpisodePending] = useState(false);
  const switchEpisode = (target: { direction?: "previous" | "next"; targetItemId?: string; autoPlay?: boolean }) => {
    if (episodeLock.current) return;
    episodeLock.current = true;
    setEpisodePending(true);
    setCancelledAutoPlay(gen);
    void playerSwitchEpisode(gen, target).then((result) => {
      setSourceWarning("");
      acceptSnapshot(result.snapshot);
    }, commandError).finally(() => {
      episodeLock.current = false;
      setEpisodePending(false);
    });
  };
  const episode = (direction: "previous" | "next") => {
    if (direction === "previous" ? !context?.previousEpisode : !context?.nextEpisode) {
      showEcho({ icon: <InfoIcon />, text: direction === "previous" ? t.echo.noPrevEpisode : t.echo.noNextEpisode }, 1400);
    } else switchEpisode({ direction });
  };
  const next = context?.nextEpisode;
  const shouldAutoplay = Boolean(next && snapshot.phase === "ended" && cancelledAutoPlay !== gen);
  const [autoSeconds, setAutoSeconds] = useState(5);
  const latestNext = useRef(switchEpisode);
  latestNext.current = switchEpisode;
  useEffect(() => {
    setAutoSeconds(5);
    if (!shouldAutoplay) return;
    const start = Date.now();
    const timer = window.setInterval(() => {
      const remaining = 5 - Math.floor((Date.now() - start) / 1000);
      if (remaining <= 0) {
        window.clearInterval(timer);
        latestNext.current({ direction: "next", autoPlay: true });
      } else setAutoSeconds(remaining);
    }, 100);
    return () => window.clearInterval(timer);
  }, [gen, shouldAutoplay]);

  const byShortcut: Record<PlayerShortcutAction, () => void> = {
    playPause: togglePause, seekBackward: () => seekRelative(-seekBack), seekForward: () => seekRelative(seekForward),
    volumeUp: () => changeVolume(volume + 5), volumeDown: () => changeVolume(volume - 5), captureFrame: capture,
    previousEpisode: () => episode("previous"), nextEpisode: () => episode("next"),
  };
  const gestures = usePlayerShortcuts({
    shortcuts, run: (action) => byShortcut[action](), wake, generation: gen, blocked: Boolean(drawer || popover || suppressChrome || windowState.minimized),
    suspended: Boolean(popover || suppressChrome || windowState.minimized),
    escape: () => {
      if (popover) closePopover(true);
      else if (cancelDrag.current?.()) return;
      else if (drawer) closeDrawer();
      else if (windowState.fullscreen) toggleFullscreen(false);
      else setVisible((current) => !current);
    },
    fullscreen: () => toggleFullscreen(), toggleControls: () => { setVisible((current) => !current); startHideTimer(); },
    enterSkip: () => {
      if (skip.prompt?.type !== "manual") return false;
      skip.dispatch("jump");
      return true;
    },
    holdStart, holdEnd, doubleClickFullscreen: settings["controls.doubleClickFullscreen"]?.value !== false,
  });
  const retryLock = useRef(false);
  const retry = () => {
    if (retryLock.current) return;
    retryLock.current = true;
    setStatus(null);
    void playerRetryCurrent(gen || undefined).then((result) => acceptSnapshot(result.snapshot), (error) => setStatus(parseAppError(error))).finally(() => { retryLock.current = false; });
  };
  const back = () => void focusMainWindow().catch(commandError);
  const seriesInfo = context?.seriesName && [context.seriesName, [
    context.seasonNumber != null ? `S${context.seasonNumber}` : "", context.episodeNumber != null ? `E${context.episodeNumber}` : "",
  ].join("") + " " + context.title].filter(Boolean).join(" · ");
  const title = seriesInfo || context?.title || snapshot.title || t.defaultTitle;
  const transport = transportLabel(context, snapshot.sourceUrl, t);
  const summary = [transport, snapshot.mediaSpec?.resolutionLabel, snapshot.mediaSpec?.dynamicRange !== "SDR" ? snapshot.mediaSpec?.dynamicRange : "", snapshot.mediaSpec?.videoCodec].filter(Boolean).join(" · ");
  const rawError = snapshot.error;
  const parsedError = status ?? (rawError ? parseAppError(rawError) : null);
  const missingShare = parsedError?.code === "library.drivemby.shareMissing" || parsedError?.code === "share_missing" || rawError?.includes("share_missing");
  const hasError = snapshot.phase === "error" || Boolean(status);
  const thumbnails = settings["player.timelinePreview"]?.value !== false && settings["data.useServerThumbnails"]?.value !== false ? context?.thumbnails : undefined;

  const basePanel = { t, locale, snapshot, context, settings, preference: prefs.preference, change: prefs.change, acceptSnapshot, notify };
  const panels = {
    sources: <SourcesPanel {...basePanel} sourceWarning={sourceWarning} clearWarning={() => setSourceWarning("")} pendingSource={pendingSource}
      switchSource={switchSource} remembered={remembering} setRemembered={setRemembering} />,
    episodes: <EpisodesPanel {...basePanel} reducedMotion={reducedMotion} episodePending={episodePending} switchEpisode={(id) => switchEpisode({ targetItemId: id })} />,
    audio: <AudioTrackPanel {...basePanel} />,
    subtitles: <SubtitlesPanel {...basePanel} pluginTracks={pluginTracks.gen === gen ? pluginTracks.ids : []} applyStyle={applyStyle}
      onPluginTrack={(id) => { if (snapshotRef.current.generation === gen) setPluginTracks((prev) => ({ gen, ids: [...(prev.gen === gen ? prev.ids : []), id] })); }} />,
    danmu: <DanmuPanel {...basePanel} reducedMotion={reducedMotion} danmu={danmu} view={danmuSource.view} set={setDanmu} />,
    speedVideo: <SpeedVideoPanel {...basePanel} rate={usualRate} setRate={setRate} longRate={longRate} applyVideo={applyVideo} />,
    infoTuning: <InfoTuningPanel {...basePanel} applyVideo={applyVideo} />,
    skip: <SkipEditorPanel {...basePanel} segments={segments} seek={seek} skipOverrides={overrides ?? {}}
      setSkipOverride={(key, value) => {
        const merged = { ...overrides };
        if (value) merged[key] = value;
        else delete merged[key];
        setSkipModes({ gen, values: merged });
      }} onSegments={(result: SkipSessionStateDto, action, changedId) => {
        if (snapshotRef.current.generation !== gen) return;
        setEditedSegments({ gen, base: snapshotRef.current.segments, value: result.segments });
        if (changedId) skip.dispatch({ resetId: changedId });
        notify(action === "delete" ? t.skip.deletedToast : t.skip.savedToast);
      }} />,
  };
  const chrome = visible && !suppressChrome;
  const hudPinned = hudPin?.gen === gen && hudPin.enabled;
  const remaining = prefs.preference("player.showRemainingTime", false);
  return <main className="player-root" ref={root} data-testid="player-root" data-chrome={chrome} data-suppressed={suppressChrome}
    data-reduced-motion={reducedMotion} style={{ "--player-dock": docked ? "320px" : "0px" } as CSSProperties}
    onPointerMove={wake} onPointerDown={(event) => {
      if (popover && !(event.target as Element).closest("[data-player-popover],.player-volume,[data-testid=player-more-btn]")) closePopover();
    }}>
    <div data-testid="player-stage" className="player-stage" {...gestures} />
    <DanmuCanvas comments={danmuSource.comments} settings={danmu} position={snapshot.position} rate={tempRate ?? snapshot.rate}
      generation={gen} paused={snapshot.paused || snapshot.pausedForCache || snapshot.phase !== "playing"} minimized={windowState.minimized} dpi={windowState.dpi} reducedMotion={reducedMotion} />
    <PixelDinoLoader snapshot={snapshot} enabled={settings["player.startupLoadingAnimation"]?.value !== false}
      reducedMotion={reducedMotion} suppressed={suppressChrome || hasError} title={t.preparing} subtitle={transport || snapshot.title} />
    <StartupSpecHud snapshot={snapshot} enabled={settings["player.showStartupSpecHud"]?.value !== false}
      pinned={hudPinned} suppressed={suppressChrome || (hudPin?.gen === gen && !hudPin.enabled)} emptyLabel={t.hudEmpty} />
    {!suppressChrome && snapshot.voConfigured && snapshot.pausedForCache && !hasError && (
      <div className="player-buffering rex-player-glass-soft tabular-nums" data-testid="player-rebuffering-pill" role="status">
        {reducedMotion ? <ClockIcon size={14} /> : <SpinnerIcon size={14} />}
        {[t.buffering, snapshot.cacheDuration > 0 ? `${snapshot.cacheDuration.toFixed(1)}s` : "", formatKbps(snapshot.cacheSpeedKbps)].filter(Boolean).join(" · ")}
      </div>
    )}
    {!suppressChrome && hasError && <div className="player-center"><section className="player-error rex-player-glass-panel" data-testid="player-error-card" role="alert">
      <h2><AlertTriangleIcon className="text-[var(--danger)]" size={18} />{t.errorTitle}</h2>
      <p>{parsedError ? getLocalizedErrorMessage(parsedError, locale) : t.errorTitle}</p>
      {import.meta.env.DEV && rawError && <small className="break-all">{rawError}</small>}
      <div className="player-panel-actions">
        <button className="player-button" onClick={back}>{t.backToMain}</button>
        {missingShare && (context?.mediaSources.length ?? 0) <= 1
          ? <button className="player-button" onClick={() => void requestPlayerSmbBinding(parsedError?.shareMissingPrefill ?? null).catch(commandError)}>{t.errorBindInMain}</button>
          : <button className="player-button rex-player-glass" onClick={(event) => openDrawer("sources", event.currentTarget)}>{t.errorSwitchSource}</button>}
        <button className="player-button player-primary" onClick={retry}>{t.labels.retry}</button>
      </div>
    </section></div>}
    {!suppressChrome && !hasError && skip.prompt && <div onPointerEnter={() => setChromeHover(true)} onPointerLeave={() => setChromeHover(false)}>
      <SkipOverlay prompt={skip.prompt} dispatch={skip.dispatch} t={t} chrome={chrome} />
    </div>}
    {!suppressChrome && !hasError && shouldAutoplay && next && <section data-testid="player-autoplay-next" className="player-next rex-player-glass" data-chrome={chrome}>
      <small>{fmt(t.labels.nextCountdown, { secs: autoSeconds })}</small><strong>{next.name}</strong>
      <div className="player-panel-actions">
        <button className="player-button player-primary" onClick={() => switchEpisode({ direction: "next", autoPlay: true })}>{t.labels.now}</button>
        <button className="player-button" onClick={() => setCancelledAutoPlay(gen)}>{t.labels.cancel}</button>
      </div>
    </section>}
    {!suppressChrome && <PlayerEchoToast t={t} echo={echo} temporary={tempRate} />}
    <div className="player-chrome" data-visible={chrome} inert={!chrome}
      onPointerOver={(event) => { if ((event.target as Element).closest(".player-topbar,.player-bottombar")) setChromeHover(true); }}
      onPointerOut={(event) => {
        if (!(event.relatedTarget instanceof Element) || !event.relatedTarget.closest(".player-topbar,.player-bottombar")) setChromeHover(false);
      }}
      onFocus={(event) => { if ((event.target as HTMLElement).matches(":focus-visible")) setChromeFocus(true); }}
      onBlur={(event) => { if (!event.relatedTarget || !event.currentTarget.contains(event.relatedTarget)) setChromeFocus(false); }}>
      <PlayerTopBar t={t} title={title} summary={summary} width={available} state={windowState} hud={hudPinned} subtitles={subtitles}
        danmu={danmu.enabled && danmuSource.view.count > 0} segment={segments.length > 0} drawer={drawer} toolbar={toolbar} setToolbar={setToolbar}
        diagnostics={import.meta.env.DEV ? [snapshot.phase, `#${gen}`, snapshot.currentVo, snapshot.hwdecCurrent, `${windowState.dpi} dpi`].filter(Boolean).join(" · ") : undefined}
        popover={popover} showPopover={showPopover} openDrawer={openDrawer} toggleSubtitles={toggleSubtitles} toggleDanmu={() => setDanmu("enabled", !danmu.enabled)}
        onBack={back} onHud={() => setHudPin({ gen, enabled: !hudPinned })}
        onTopmost={() => {
          if (isTauriRuntime()) void playerSetTopmost(!windowState.topmost).then(setWindowState, commandError);
          else setWindowState((previous) => ({ ...previous, topmost: !previous.topmost }));
        }} onCapture={capture} captureKey={shortcuts.captureFrame} onSettings={() => void openSettingsWindow("playback").catch(commandError)}
        onDebugLoad={() => void requestPlayerDebugLoad().catch(commandError)}
        onClose={() => {
          holdEnd();
          setDrawer(null);
          setPopover(null);
          setHudPin(null);
          void playerCloseWindow().catch(commandError);
        }} />
      <PlayerBottomBar t={t} width={available} position={drag ?? snapshot.position} duration={snapshot.duration} remaining={remaining}
        toggleRemaining={() => prefs.change("player.showRemainingTime", !remaining)} fullscreen={windowState.fullscreen} toggleFullscreen={() => toggleFullscreen()}
        series={series} previous={context?.previousEpisode?.name} next={next?.name} episode={episode}
        paused={snapshot.paused} togglePause={togglePause} seek={seekRelative} seekBack={seekBack} seekForward={seekForward}
        volume={volume} muted={volume === 0} changeVolume={changeVolume} toggleMute={toggleMute} volumeDragging={setVolumeDrag}
        rate={tempRate ?? usualRate} temporary={tempRate !== null} cycleRate={() => setRate(RATE_PRESETS[(RATE_PRESETS.indexOf(usualRate) + 1) % RATE_PRESETS.length])}
        drawer={drawer} openDrawer={openDrawer} lastDrawer={lastDrawer.current === "episodes" && !series ? "speedVideo" : lastDrawer.current}
        danmu={danmu.enabled} subtitles={subtitles} sourceCount={context?.mediaSources.length ?? 0} popover={popover} showPopover={showPopover} shortcuts={shortcuts}
        timeline={<PlayerTimeline t={t} position={snapshot.position} duration={snapshot.duration} seekableRanges={snapshot.seekableRanges}
          chapters={snapshot.chapters} segments={segments} generation={gen} thumbnails={thumbnails} onSeekCommit={seek} onPreview={setPreview} cancelRef={cancelDrag} />} />
    </div>
    {!suppressChrome && drawer && <PlayerDrawer t={t} tab={drawer} docked={docked} series={series}
      onTab={setDrawer} onClose={closeDrawer} dirty={prefs.dirty} save={() => void prefs.save()} restore={restoreDefaults}
      saving={prefs.saving} saved={prefs.saved} error={prefs.error}>
      <div key={`${gen}:${drawer}`} className="player-panel">{panels[drawer]}</div>
    </PlayerDrawer>}
  </main>;
}
