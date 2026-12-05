import { Channel } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";
import { isTauriRuntime, listenPlayerContextChanged, listenPlayerSourceFallback, playerAttach, playerGetSessionContext, playerOverlayReady } from "@/lib/tauri";
import { INITIAL_PLAYER_SNAPSHOT, INITIAL_WINDOW_STATE, type PlayerEvent, type PlayerSessionContextDto, type PlayerSnapshot, type SourceFallbackEvent } from "@/types/player";

export function usePlayerSession(onError: (error: unknown) => void, onFallback: (event: SourceFallbackEvent) => void) {
  const [snapshot, setSnapshot] = useState(INITIAL_PLAYER_SNAPSHOT);
  const snapshotRef = useRef<PlayerSnapshot>(INITIAL_PLAYER_SNAPSHOT);
  const [windowState, setWindowState] = useState(INITIAL_WINDOW_STATE);
  const [context, setContext] = useState<PlayerSessionContextDto | null>(null);
  const handlers = useRef({ onError, onFallback });
  handlers.current = { onError, onFallback };
  const acceptSnapshot = useCallback((next: PlayerSnapshot) => {
    if (next.generation < snapshotRef.current.generation) return;
    snapshotRef.current = next;
    setSnapshot(next);
  }, []);
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    let lastSequence = -1;
    const unlisten = new Set<() => void>();
    const register = (listener: Promise<() => void>) => listener.then((close) => {
      if (active) unlisten.add(close);
      else close();
    }, () => {});
    void register(listenPlayerContextChanged((next) => {
      if (active) setContext((current) => current && current.generation > next.generation ? current : next);
    }));
    void register(listenPlayerSourceFallback((event) => { if (active) handlers.current.onFallback(event); }));
    const channel = new Channel<PlayerEvent>();
    channel.onmessage = (event) => {
      if (!active) return;
      if (event.kind === "windowState") {
        const { fullscreen, fullscreenPhase, minimized, topmost, dpi, liveResizing } = event;
        setWindowState({ fullscreen, fullscreenPhase, minimized, topmost, dpi, liveResizing });
        return;
      }
      if (event.seq <= lastSequence) return;
      lastSequence = event.seq;
      if (event.kind === "snapshot") acceptSnapshot(event.snapshot);
      else if (event.gen === snapshotRef.current.generation) {
        const { position, duration, paused, pausedForCache, cacheDuration, cacheSpeedKbps } = event;
        acceptSnapshot({ ...snapshotRef.current, position, duration, paused, pausedForCache, cacheDuration, cacheSpeedKbps });
      }
    };
    void playerAttach(channel).then((next) => {
      if (active && lastSequence < 0) acceptSnapshot(next);
    }, (error) => { if (active) handlers.current.onError(error); });
    let secondFrame = 0;
    let signaled = false;
    const ready = () => {
      if (!active || signaled) return;
      signaled = true;
      void playerOverlayReady().catch((error: unknown) => { if (active) handlers.current.onError(error); });
    };
    const frame = window.requestAnimationFrame(() => { secondFrame = window.requestAnimationFrame(ready); });
    const timer = window.setTimeout(ready, 250);
    return () => {
      active = false;
      window.cancelAnimationFrame(frame);
      window.cancelAnimationFrame(secondFrame);
      window.clearTimeout(timer);
      for (const close of unlisten) close();
    };
  }, [acceptSnapshot]);
  const gen = snapshot.generation;
  useEffect(() => {
    if (!gen || !isTauriRuntime()) return;
    let active = true;
    void playerGetSessionContext(gen).then((next) => {
      if (active) setContext((previous) => previous && previous.generation >= next.generation ? previous : next);
    }, () => {});
    return () => { active = false; };
  }, [gen]);
  return { snapshot, snapshotRef, windowState, setWindowState, context: context?.generation === gen ? context : null, acceptSnapshot };
}
