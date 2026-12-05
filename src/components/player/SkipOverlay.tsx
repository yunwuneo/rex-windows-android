import { useCallback, useEffect, useRef, useState } from "react";
import { CheckIcon, SkipForwardIcon } from "@/design-system/icons";
import { fmt, type Dictionary } from "@/i18n";
import { formatTime } from "./PlayerTimeline";
import { advanceSkip, initialSkipState, segmentKind, type SkipAction, type SkipInput, type SkipPrompt } from "./skipStateMachine";

export function useSkipOverlay(input: Omit<SkipInput, "elapsed">, seek: (position: number) => void) {
  const state = useRef(initialSkipState);
  const latest = useRef({ input, seek });
  latest.current = { input, seek };
  const [prompt, setPrompt] = useState<SkipPrompt | null>(null);
  const dispatch = useCallback((action: SkipAction, elapsed = 0) => {
    const { input, seek } = latest.current;
    const next = advanceSkip(state.current, { ...input, elapsed }, action);
    state.current = next;
    setPrompt(next.prompt);
    if (next.seek) seek(next.seek.position);
  }, []);
  useEffect(() => {
    dispatch("tick");
  }, [dispatch, input.generation, input.mediaKey, input.position, input.segments, input.paused, input.dragging, input.mode, input.notice, input.keepManual]);
  const timed = prompt?.type === "countdown" && !input.paused || prompt?.type === "undo";
  useEffect(() => {
    if (!timed) return;
    let last = Date.now();
    const timer = window.setInterval(() => {
      const now = Date.now();
      dispatch("tick", now - last);
      last = now;
    }, 100);
    return () => window.clearInterval(timer);
  }, [dispatch, timed]);
  return { prompt, dispatch };
}

export function SkipOverlay({ prompt, dispatch, t, chrome }: {
  prompt: SkipPrompt; dispatch: (action: SkipAction) => void; t: Dictionary["player"]; chrome: boolean;
}) {
  const label = t.skip.kind[segmentKind(prompt.segment.kind)];
  return <div className="player-skip rex-player-glass" data-testid={`skip-overlay-${prompt.type}`} data-chrome={chrome} data-prompt={prompt.type}>
    {prompt.type === "manual" ? <button onClick={() => dispatch("jump")}>
      <SkipForwardIcon /> {fmt(t.skip.actionManual, { kind: label })}
      <small>{formatTime(prompt.segment.end)} · Enter</small>
    </button> : prompt.type === "countdown" ? <>
      <SkipForwardIcon />
      <span role="status">{fmt(t.skip.countdownAuto, { kind: label, secs: Math.ceil(prompt.remaining / 1000) })}</span>
      <button onClick={() => dispatch("jump")}>{t.skip.skipNow}</button>
      <button onClick={() => dispatch("cancel")}>{t.labels.cancel}</button>
      <i style={{ width: `${prompt.remaining / 30}%` }} />
    </> : <>
      <CheckIcon className="text-[var(--success)]" />
      <span role="status">{fmt(t.skip.autoSkipped, { kind: label })}</span>
      <button onClick={() => dispatch("undo")}>{t.skip.undoJump}</button>
    </>}
  </div>;
}
