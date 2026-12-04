import { Channel } from "@tauri-apps/api/core";
import {
  ArrowLeft,
  Eye,
  EyeOff,
  Maximize,
  Minimize,
  Pause,
  Pin,
  PinOff,
  Play,
  RotateCcw,
  RotateCw,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { AlertTriangleIcon, SpinnerIcon } from "@/design-system/icons";
import {
  PlayerTimeline,
  formatTime,
} from "@/components/player/PlayerTimeline";
import { StartupSpecHud } from "@/components/player/StartupSpecHud";
import { dictionaries } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import {
  emitPlayerRetryRequested,
  focusMainWindow,
  isTauriRuntime,
  playerAttach,
  playerCloseWindow,
  playerGetStatus,
  playerOverlayReady,
  playerSeek,
  playerSetRate,
  playerSetTopmost,
  playerSetVolume,
  playerToggleFullscreen,
  playerTogglePause,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import {
  INITIAL_PLAYER_SNAPSHOT,
  INITIAL_WINDOW_STATE,
  type PlayerEvent,
  type PlayerSnapshot,
  type WindowStatePayload,
} from "@/types/player";

const RATE_PRESETS = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

function inferTransportBadge(
  sourceUrl: string | null | undefined,
  t: (typeof dictionaries)["zh-Hans"]["player"],
): string | null {
  if (!sourceUrl) return null;
  if (sourceUrl.startsWith("http://127.0.0.1:")) return t.transportSmbProxy;
  if (sourceUrl.startsWith("\\\\")) return t.transportSmbUnc;
  if (sourceUrl.startsWith("http://") || sourceUrl.startsWith("https://")) {
    return t.transportHttp;
  }
  return t.transportLocal;
}

export function PlayerWindow() {
  const { locale } = useAppStore();
  const t = dictionaries[locale];

  const [snapshot, setSnapshot] = useState<PlayerSnapshot>(
    INITIAL_PLAYER_SNAPSHOT,
  );
  const [windowState, setWindowState] =
    useState<WindowStatePayload>(INITIAL_WINDOW_STATE);
  const [hudVisible, setHudVisible] = useState(false);
  const [controlsVisible, setControlsVisible] = useState(true);
  const [showRemaining, setShowRemaining] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [showPreparingSpinner, setShowPreparingSpinner] = useState(false);

  const localeRef = useRef(locale);
  localeRef.current = locale;
  const snapshotRef = useRef<PlayerSnapshot>(snapshot);
  snapshotRef.current = snapshot;
  const windowStateRef = useRef<WindowStatePayload>(windowState);
  windowStateRef.current = windowState;

  const lastSeqRef = useRef<number>(0);
  const lastHudGenRef = useRef<number>(0);
  const hudTimerRef = useRef<number | null>(null);
  const hideControlsTimerRef = useRef<number | null>(null);
  const clickTimerRef = useRef<number | null>(null);

  // Show preparing spinner only if loading lasts > 300ms (§7)
  useEffect(() => {
    if (snapshot.phase === "loading" && !snapshot.voConfigured) {
      const id = window.setTimeout(() => setShowPreparingSpinner(true), 300);
      return () => window.clearTimeout(id);
    }
    setShowPreparingSpinner(false);
    return undefined;
  }, [snapshot.phase, snapshot.voConfigured]);

  // Attach to Rust Channel<PlayerEvent> and signal overlay_ready after first painted frame.
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let cancelled = false;

    const channel = new Channel<PlayerEvent>();
    channel.onmessage = (event) => {
      if (cancelled) return;

      if (event.kind === "windowState") {
        setWindowState({
          fullscreen: event.fullscreen,
          fullscreenPhase: event.fullscreenPhase ?? null,
          minimized: event.minimized,
          topmost: event.topmost,
          dpi: event.dpi,
          liveResizing: event.liveResizing,
        });
        return;
      }

      if (event.seq < lastSeqRef.current) {
        return;
      }
      lastSeqRef.current = event.seq;

      if (event.kind === "snapshot") {
        setSnapshot(event.snapshot);
        if (event.snapshot.phase !== "error") {
          setStatusMessage(null);
        }
        return;
      }

      if (event.kind === "tick") {
        setSnapshot((prev) => {
          if (event.gen !== prev.generation) {
            return prev;
          }
          return {
            ...prev,
            position: event.position,
            duration: event.duration,
            paused: event.paused,
            pausedForCache: event.pausedForCache,
            cacheDuration: event.cacheDuration,
          };
        });
      }
    };

    const attachTimer = window.setTimeout(() => {
      void playerAttach(channel).catch((err: unknown) => {
        if (!cancelled) {
          setStatusMessage(
            getLocalizedErrorMessage(parseAppError(err), localeRef.current),
          );
        }
      });
    }, 0);

    let signaled = false;
    let raf2 = 0;
    const signalReady = () => {
      if (cancelled || signaled) return;
      signaled = true;
      void playerOverlayReady().catch((err: unknown) => {
        if (!cancelled) {
          setStatusMessage(
            getLocalizedErrorMessage(parseAppError(err), localeRef.current),
          );
        }
      });
    };
    const raf1 = window.requestAnimationFrame(() => {
      raf2 = window.requestAnimationFrame(signalReady);
    });
    const readyTimer = window.setTimeout(signalReady, 250);

    return () => {
      cancelled = true;
      window.clearTimeout(attachTimer);
      window.cancelAnimationFrame(raf1);
      window.cancelAnimationFrame(raf2);
      window.clearTimeout(readyTimer);
    };
  }, []);

  // Auto-display Startup Spec HUD once per generation when Rust confirms first frame (`hudShown`).
  useEffect(() => {
    if (
      snapshot.hudShown &&
      snapshot.generation > 0 &&
      lastHudGenRef.current !== snapshot.generation
    ) {
      lastHudGenRef.current = snapshot.generation;
      setHudVisible(true);
      if (hudTimerRef.current !== null) {
        window.clearTimeout(hudTimerRef.current);
      }
      hudTimerRef.current = window.setTimeout(() => {
        setHudVisible(false);
        hudTimerRef.current = null;
      }, 2600);
    }
  }, [snapshot.hudShown, snapshot.generation]);

  useEffect(() => {
    return () => {
      if (hudTimerRef.current !== null) window.clearTimeout(hudTimerRef.current);
      if (hideControlsTimerRef.current !== null) {
        window.clearTimeout(hideControlsTimerRef.current);
      }
      if (clickTimerRef.current !== null) window.clearTimeout(clickTimerRef.current);
    };
  }, []);

  const scheduleControlsAutoHide = useCallback(() => {
    if (hideControlsTimerRef.current !== null) {
      window.clearTimeout(hideControlsTimerRef.current);
    }
    hideControlsTimerRef.current = window.setTimeout(() => {
      const snap = snapshotRef.current;
      if (!snap.paused && snap.phase === "playing") {
        setControlsVisible(false);
      }
    }, 2400);
  }, []);

  const wakeControls = useCallback(() => {
    setControlsVisible(true);
    scheduleControlsAutoHide();
  }, [scheduleControlsAutoHide]);

  const handleRetry = useCallback(async () => {
    setStatusMessage(null);
    if (!isTauriRuntime()) {
      setSnapshot((prev) => ({
        ...prev,
        phase: prev.phase === "error" ? "idle" : prev.phase,
        error: null,
      }));
      return;
    }
    try {
      const latest = await playerGetStatus();
      setSnapshot(latest);
      if (latest.phase === "error" || latest.phase === "idle") {
        await emitPlayerRetryRequested(latest.generation);
      }
    } catch (err: unknown) {
      setStatusMessage(
        getLocalizedErrorMessage(parseAppError(err), localeRef.current),
      );
    }
  }, []);

  const handleTogglePause = useCallback(async () => {
    const cur = snapshotRef.current;
    if (!isTauriRuntime()) {
      setSnapshot((prev) => ({
        ...prev,
        paused: !prev.paused,
        phase: prev.paused ? "playing" : "paused",
      }));
      return;
    }
    try {
      await playerTogglePause(cur.generation);
    } catch (err: unknown) {
      setStatusMessage(
        getLocalizedErrorMessage(parseAppError(err), localeRef.current),
      );
    }
  }, []);

  const handleSeek = useCallback(async (target: number) => {
    const cur = snapshotRef.current;
    const clamped = Math.max(
      0,
      cur.duration > 0 ? Math.min(cur.duration, target) : target,
    );
    if (!isTauriRuntime()) {
      setSnapshot((prev) => ({ ...prev, position: clamped }));
      return;
    }
    try {
      await playerSeek(clamped, cur.generation);
    } catch (err: unknown) {
      setStatusMessage(
        getLocalizedErrorMessage(parseAppError(err), localeRef.current),
      );
    }
  }, []);

  const handleVolumeChange = useCallback(async (volume: number) => {
    const clamped = Math.max(0, Math.min(100, Math.round(volume)));
    const cur = snapshotRef.current;
    if (!isTauriRuntime()) {
      setSnapshot((prev) => ({ ...prev, volume: clamped, muted: clamped === 0 }));
      return;
    }
    try {
      await playerSetVolume(clamped, cur.generation);
    } catch (err: unknown) {
      setStatusMessage(
        getLocalizedErrorMessage(parseAppError(err), localeRef.current),
      );
    }
  }, []);

  const handleRateChange = useCallback(async (rate: number) => {
    const cur = snapshotRef.current;
    if (!isTauriRuntime()) {
      setSnapshot((prev) => ({ ...prev, rate }));
      return;
    }
    try {
      await playerSetRate(rate, cur.generation);
    } catch (err: unknown) {
      setStatusMessage(
        getLocalizedErrorMessage(parseAppError(err), localeRef.current),
      );
    }
  }, []);

  const handleToggleFullscreen = useCallback(async (explicit?: boolean) => {
    const curFs = windowStateRef.current.fullscreen;
    const targetFs = explicit ?? !curFs;
    if (!isTauriRuntime()) {
      setWindowState((prev) => ({ ...prev, fullscreen: targetFs }));
      setSnapshot((prev) => ({ ...prev, fullscreen: targetFs }));
      return;
    }
    try {
      await playerToggleFullscreen(explicit);
    } catch (err: unknown) {
      setStatusMessage(
        getLocalizedErrorMessage(parseAppError(err), localeRef.current),
      );
    }
  }, []);

  const handleToggleTopmost = useCallback(async () => {
    const nextPin = !windowStateRef.current.topmost;
    if (!isTauriRuntime()) {
      setWindowState((prev) => ({ ...prev, topmost: nextPin }));
      return;
    }
    try {
      await playerSetTopmost(nextPin);
    } catch (err: unknown) {
      setStatusMessage(
        getLocalizedErrorMessage(parseAppError(err), localeRef.current),
      );
    }
  }, []);

  // Keyboard shortcuts (Space, Left/Right, Up/Down, Esc).
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable)
      ) {
        if (e.key === "Escape") {
          target.blur();
        }
        return;
      }

      if (e.code === "Space") {
        e.preventDefault();
        wakeControls();
        void handleTogglePause();
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        wakeControls();
        void handleSeek(snapshotRef.current.position - 10);
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        wakeControls();
        void handleSeek(snapshotRef.current.position + 10);
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        wakeControls();
        void handleVolumeChange(snapshotRef.current.volume + 5);
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        wakeControls();
        void handleVolumeChange(snapshotRef.current.volume - 5);
      } else if (e.key === "Escape") {
        e.preventDefault();
        if (windowStateRef.current.fullscreen) {
          void handleToggleFullscreen(false);
        } else {
          setControlsVisible((v) => !v);
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    handleSeek,
    handleToggleFullscreen,
    handleTogglePause,
    handleVolumeChange,
    wakeControls,
  ]);

  const handleStageClick = () => {
    if (clickTimerRef.current !== null) {
      window.clearTimeout(clickTimerRef.current);
      clickTimerRef.current = null;
      return;
    }
    clickTimerRef.current = window.setTimeout(() => {
      clickTimerRef.current = null;
      setControlsVisible((prev) => {
        const next = !prev;
        if (next) scheduleControlsAutoHide();
        return next;
      });
    }, 180);
  };

  const handleStageDoubleClick = () => {
    if (clickTimerRef.current !== null) {
      window.clearTimeout(clickTimerRef.current);
      clickTimerRef.current = null;
    }
    void handleToggleFullscreen();
  };

  const isFullscreen = windowState.fullscreen;
  const suppressChrome =
    windowState.liveResizing || windowState.fullscreenPhase === "entering";
  const showChrome =
    !suppressChrome &&
    (controlsVisible ||
      snapshot.paused ||
      snapshot.phase === "idle" ||
      snapshot.phase === "error");

  const rightTimeDisplay =
    showRemaining && snapshot.duration > 0
      ? `-${formatTime(Math.max(0, snapshot.duration - snapshot.position))}`
      : formatTime(snapshot.duration);

  const cycleRate = () => {
    const idx = RATE_PRESETS.findIndex((r) => Math.abs(r - snapshot.rate) < 0.05);
    const nextRate = RATE_PRESETS[(idx + 1) % RATE_PRESETS.length];
    void handleRateChange(nextRate);
  };

  const transportLabel = inferTransportBadge(snapshot.sourceUrl, t.player);
  const localizedErrorMessage = statusMessage
    ? statusMessage
    : snapshot.error
      ? (() => {
          const parsed = parseAppError(snapshot.error);
          return parsed.code !== "unknown"
            ? getLocalizedErrorMessage(parsed, locale)
            : t.errors.playbackFailed;
        })()
      : t.errors.playbackFailed;
  const specSummary = [
    snapshot.mediaSpec?.resolutionLabel,
    snapshot.mediaSpec?.dynamicRange,
    snapshot.mediaSpec?.videoCodec,
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <div
      className="relative flex h-full w-full flex-col justify-between overflow-hidden text-white"
      style={{ background: "transparent" }}
      onPointerMove={() => {
        if (!suppressChrome) wakeControls();
      }}
    >
      {/* Top Bar — 54px */}
      <header
        className={`flex shrink-0 items-center justify-between px-4 transition-opacity duration-150 ${
          showChrome ? "opacity-100" : "pointer-events-none opacity-0"
        }`}
        style={{
          height: "var(--player-topbar)",
          background:
            "linear-gradient(180deg, rgb(0 0 0 / 0.72) 0%, rgb(0 0 0 / 0) 100%)",
        }}
      >
        <div className="flex min-w-0 items-center gap-2.5">
          <button
            type="button"
            onClick={() => void focusMainWindow()}
            className="rex-player-glass flex h-8 cursor-pointer items-center gap-1.5 rounded-[8px] px-2.5 text-[12px] font-medium text-white hover:bg-white/15"
          >
            <ArrowLeft size={14} />
            <span>{t.player.backToMain}</span>
          </button>

          <div className="min-w-0">
            <div className="truncate text-[14px] font-semibold leading-tight drop-shadow">
              {snapshot.title ?? t.player.defaultTitle}
            </div>
            {(transportLabel || specSummary) && (
              <div className="flex items-center gap-1.5 truncate text-[11px] text-white/70 tabular-nums">
                {transportLabel && <span>{transportLabel}</span>}
                {transportLabel && specSummary && <span>·</span>}
                {specSummary && <span>{specSummary}</span>}
              </div>
            )}
          </div>

          {import.meta.env.DEV && (
            <span className="hidden rounded-full border border-white/15 bg-black/55 px-2 py-0.5 text-[11px] text-white/85 tabular-nums lg:inline-flex">
              {snapshot.phase} · #{snapshot.generation}
              {snapshot.currentVo ? ` · ${snapshot.currentVo}` : ""}
              {snapshot.hwdecCurrent ? ` · ${snapshot.hwdecCurrent}` : ""}
              {` · ${windowState.dpi}dpi`}
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            title={t.player.toggleHud}
            onClick={() => setHudVisible((v) => !v)}
            className="rex-player-glass flex h-8 cursor-pointer items-center gap-1.5 rounded-[8px] px-2.5 text-[12px] font-medium text-white hover:bg-white/15"
          >
            {hudVisible ? <Eye size={14} /> : <EyeOff size={14} />}
            <span className="hidden sm:inline">{t.player.toggleHud}</span>
          </button>

          <button
            type="button"
            title={t.player.alwaysOnTop}
            onClick={() => void handleToggleTopmost()}
            className={`rex-player-glass flex h-8 w-8 cursor-pointer items-center justify-center rounded-[8px] text-white hover:bg-white/15 ${
              windowState.topmost ? "border-accent/70 text-accent" : ""
            }`}
          >
            {windowState.topmost ? <Pin size={14} /> : <PinOff size={14} />}
          </button>

          <button
            type="button"
            title={t.player.close}
            onClick={() => void playerCloseWindow()}
            className="rex-player-glass flex h-8 w-8 cursor-pointer items-center justify-center rounded-[8px] text-white hover:bg-red-500/70"
          >
            <X size={15} />
          </button>
        </div>
      </header>

      {/* Transparent Center Stage */}
      <div
        className="relative flex-1 px-4 py-2"
        onClick={handleStageClick}
        onDoubleClick={handleStageDoubleClick}
      >
        {/* Top-left Startup Spec HUD */}
        <div
          className="pointer-events-none absolute left-4 top-2"
          onClick={(e) => e.stopPropagation()}
          onDoubleClick={(e) => e.stopPropagation()}
        >
          <StartupSpecHud
            visible={hudVisible && !suppressChrome}
            spec={snapshot.mediaSpec}
            currentVo={snapshot.currentVo}
            hwdecCurrent={snapshot.hwdecCurrent}
            generation={snapshot.generation}
            titleLabel={t.player.hudTitle}
            emptyLabel={t.player.hudEmpty}
          />
        </div>

        {/* Preparing spinner (> 300ms before first frame) */}
        {showPreparingSpinner && !suppressChrome && (
          <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
            <div className="rex-player-glass flex flex-col items-center gap-2.5 rounded-[14px] px-5 py-4 text-white">
              <SpinnerIcon size={28} className="text-accent" />
              <span className="text-[13px] font-medium">
                {t.player.preparing}
              </span>
            </div>
          </div>
        )}

        {/* Buffering indicator */}
        {snapshot.pausedForCache && !suppressChrome && (
          <div className="pointer-events-none absolute right-4 top-2">
            <div className="rex-player-glass rounded-[10px] px-3 py-1.5 text-[12px] text-white/90 tabular-nums">
              {t.player.buffering} ({snapshot.cacheDuration.toFixed(1)}s)
            </div>
          </div>
        )}

        {/* Centered Playback Error Card (§7, M8) */}
        {(snapshot.phase === "error" || Boolean(statusMessage)) &&
          !suppressChrome && (
            <div
              className="absolute inset-0 flex items-center justify-center p-4"
              onClick={(e) => e.stopPropagation()}
              onDoubleClick={(e) => e.stopPropagation()}
            >
              <div className="rex-player-glass w-full max-w-[360px] space-y-3 rounded-[14px] p-5 text-white">
                <div className="flex items-center gap-2 text-[15px] font-semibold">
                  <AlertTriangleIcon size={18} className="text-danger" />
                  <span>{t.player.errorTitle}</span>
                </div>
                <p className="text-[13px] leading-[20px] text-white/80">
                  {localizedErrorMessage}
                </p>
                {import.meta.env.DEV &&
                  snapshot.error &&
                  snapshot.error !== localizedErrorMessage && (
                    <p className="font-mono-code break-all text-[11px] text-white/50">
                      {snapshot.error}
                    </p>
                  )}
                <div className="flex flex-wrap justify-end gap-2 pt-1">
                  <button
                    type="button"
                    onClick={() => void focusMainWindow()}
                    className="h-8 cursor-pointer rounded-[8px] border border-white/20 px-3 text-[12px] font-medium text-white hover:bg-white/10"
                  >
                    {t.player.backToMain}
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleRetry()}
                    className="h-8 cursor-pointer rounded-[8px] bg-accent px-3 text-[12px] font-semibold text-on-accent"
                  >
                    {t.common.retry}
                  </button>
                </div>
              </div>
            </div>
          )}
      </div>

      {/* Bottom Bar — 96px */}
      <footer
        className={`flex shrink-0 flex-col justify-end gap-2 px-5 pb-3.5 pt-2 transition-opacity duration-150 ${
          showChrome ? "opacity-100" : "pointer-events-none opacity-0"
        }`}
        style={{
          height: "var(--player-bottombar)",
          background:
            "linear-gradient(0deg, rgb(0 0 0 / 0.82) 0%, rgb(0 0 0 / 0.38) 65%, rgb(0 0 0 / 0) 100%)",
        }}
      >
        {/* Row 1: Time + Timeline + Duration */}
        <div className="flex items-center gap-3">
          <span className="w-14 text-right text-[12px] font-medium text-white/90 tabular-nums">
            {formatTime(snapshot.position)}
          </span>

          <PlayerTimeline
            position={snapshot.position}
            duration={snapshot.duration}
            seekableRanges={snapshot.seekableRanges}
            onSeekCommit={(sec) => void handleSeek(sec)}
          />

          <button
            type="button"
            onClick={() => setShowRemaining((v) => !v)}
            className="w-16 cursor-pointer text-left text-[12px] font-medium text-white/75 tabular-nums hover:text-white"
          >
            {rightTimeDisplay}
          </button>
        </div>

        {/* Row 2: Transport & Window Controls */}
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              title={snapshot.paused ? t.player.play : t.player.pause}
              onClick={() => void handleTogglePause()}
              className="flex h-9 w-9 cursor-pointer items-center justify-center rounded-full bg-white text-[#121723] transition-transform hover:scale-105"
            >
              {snapshot.paused ? (
                <Play size={16} fill="currentColor" className="ml-0.5" />
              ) : (
                <Pause size={16} fill="currentColor" />
              )}
            </button>

            <button
              type="button"
              title={t.player.seekBack}
              onClick={() => void handleSeek(snapshot.position - 10)}
              className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-[8px] text-white/85 hover:bg-white/12 hover:text-white"
            >
              <RotateCcw size={16} />
            </button>

            <button
              type="button"
              title={t.player.seekForward}
              onClick={() => void handleSeek(snapshot.position + 10)}
              className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-[8px] text-white/85 hover:bg-white/12 hover:text-white"
            >
              <RotateCw size={16} />
            </button>
          </div>

          <div className="flex items-center gap-3">
            {/* Playback rate */}
            <button
              type="button"
              onClick={cycleRate}
              className="rex-player-glass flex h-8 cursor-pointer items-center rounded-[8px] px-2.5 text-[12px] font-medium text-white/90 tabular-nums hover:bg-white/15"
            >
              {snapshot.rate
                .toFixed(2)
                .replace(/\.00$/, "")
                .replace(/(\.\d)0$/, "$1")}
              ×
            </button>

            {/* Volume */}
            <div className="flex items-center gap-2">
              <button
                type="button"
                title={t.player.volume}
                onClick={() =>
                  void handleVolumeChange(snapshot.volume > 0 ? 0 : 80)
                }
                className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-[8px] text-white/85 hover:bg-white/12 hover:text-white"
              >
                {snapshot.muted || snapshot.volume === 0 ? (
                  <VolumeX size={16} />
                ) : (
                  <Volume2 size={16} />
                )}
              </button>
              <input
                type="range"
                min={0}
                max={100}
                value={snapshot.volume}
                aria-label={t.player.volume}
                onChange={(e) => void handleVolumeChange(Number(e.target.value))}
                className="h-1 w-20 cursor-pointer accent-[var(--accent)]"
              />
              <span className="w-7 text-[11px] text-white/75 tabular-nums">
                {snapshot.volume}%
              </span>
            </div>

            <button
              type="button"
              title={
                isFullscreen ? t.player.exitFullscreen : t.player.fullscreen
              }
              onClick={() => void handleToggleFullscreen()}
              className="flex h-8 cursor-pointer items-center gap-1.5 rounded-[8px] px-2.5 text-[12px] font-medium text-white/90 hover:bg-white/12 hover:text-white"
            >
              {isFullscreen ? <Minimize size={16} /> : <Maximize size={16} />}
              <span className="hidden sm:inline">
                {isFullscreen ? t.player.exitFullscreen : t.player.fullscreen}
              </span>
            </button>
          </div>
        </div>
      </footer>
    </div>
  );
}
