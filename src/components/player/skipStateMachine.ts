import type { SettingRecord } from "@/types/phase1";
import { SKIP_KINDS, type SegmentInfo, type SkipMode, type SkipNotice, type SkipSegmentKind } from "@/types/player";

export const segmentColors: Record<SkipSegmentKind, string> = {
  intro: "#F5B942", credits: "#8B7CFF", recap: "#4CC9F0", preview: "#6FD69A", clips: "#F48FB1", custom: "#9AB5FF",
};
export function segmentKind(kind: string): SkipSegmentKind {
  if (kind === "outro") return "credits";
  if (kind === "intermission") return "clips";
  return SKIP_KINDS.find((value) => value === kind) ?? "custom";
}

export type SkipModeKey = "player.skipIntroMode" | "player.skipCreditsMode" | "player.skipClipsMode";
export const skipModeKeys: SkipModeKey[] = ["player.skipIntroMode", "player.skipCreditsMode", "player.skipClipsMode"];
export function skipModeKey(kind: string): SkipModeKey {
  switch (segmentKind(kind)) {
    case "intro": return "player.skipIntroMode";
    case "credits": return "player.skipCreditsMode";
    default: return "player.skipClipsMode";
  }
}
export function defaultSkipMode(key: SkipModeKey, settings: Record<string, SettingRecord | undefined>): SkipMode {
  const record = settings[key];
  const legacy = key === "player.skipIntroMode" ? "player.autoSkipIntro" : "player.autoSkipCredits";
  if (key !== "player.skipClipsMode" && (record?.rev ?? 0) === 0 && settings[legacy]?.value === true) return "auto";
  return (record?.value as SkipMode | undefined) ?? (key === "player.skipClipsMode" ? "off" : "manual");
}

type Handled = "cancelled" | "auto_skipped" | "manual_skipped";
export type SkipPrompt =
  | { type: "manual"; segment: SegmentInfo; key: string }
  | { type: "countdown"; segment: SegmentInfo; key: string; remaining: number }
  | { type: "undo"; segment: SegmentInfo; key: string; remaining: number; returnPosition: number };
export interface SkipState {
  session: string;
  handled: Record<string, Handled>;
  prompt: SkipPrompt | null;
  seek?: { position: number };
}
export interface SkipInput {
  generation: number;
  mediaKey: string;
  position: number;
  segments: SegmentInfo[];
  mode: (kind: string) => SkipMode;
  notice: SkipNotice;
  keepManual: boolean;
  paused: boolean;
  dragging: boolean;
  elapsed: number;
}
export const initialSkipState: SkipState = { session: "", handled: {}, prompt: null };
export type SkipAction = "tick" | "jump" | "cancel" | "undo" | { resetId: string };

function jump(state: SkipState, prompt: SkipPrompt, input: SkipInput, automatic: boolean): SkipState {
  return {
    ...state,
    handled: { ...state.handled, [prompt.key]: automatic ? "auto_skipped" : "manual_skipped" },
    prompt: automatic && input.notice === "after"
      ? { ...prompt, type: "undo", remaining: 4000, returnPosition: input.position }
      : null,
    seek: { position: prompt.segment.end },
  };
}

export function advanceSkip(previous: SkipState, input: SkipInput, action: SkipAction = "tick"): SkipState {
  const session = `${input.generation}:${input.mediaKey}`;
  const state = previous.session === session ? { ...previous, seek: undefined } : { ...initialSkipState, session };
  const { prompt } = state;
  if (typeof action === "object") {
    const key = `${session}:${action.resetId}`;
    const handled = { ...state.handled };
    delete handled[key];
    return { ...state, handled, prompt: prompt?.key === key ? null : prompt };
  }
  if (action === "undo" && prompt?.type === "undo") {
    return { ...state, prompt: null, handled: { ...state.handled, [prompt.key]: "cancelled" }, seek: { position: prompt.returnPosition } };
  }
  if (action === "jump" && prompt && prompt.type !== "undo") return jump(state, prompt, input, prompt.type === "countdown");
  if (action === "cancel" && prompt?.type === "countdown") {
    return { ...state, handled: { ...state.handled, [prompt.key]: "cancelled" }, prompt: input.keepManual ? { ...prompt, type: "manual" } : null };
  }
  if (prompt?.type === "undo" && prompt.remaining > input.elapsed) {
    return { ...state, prompt: { ...prompt, remaining: prompt.remaining - input.elapsed } };
  }
  if (input.dragging) return { ...state, prompt: null };

  for (const segment of input.segments) {
    const key = `${session}:${segment.id}`;
    const handled = state.handled[key];
    const mode = input.mode(segment.kind);
    const end = handled ? segment.end : segment.end - 0.5;
    if (mode === "off" || input.position < segment.start || input.position >= end) continue;
    if (handled && handled !== "manual_skipped" && !input.keepManual) continue;
    if (input.paused && !handled && prompt?.key !== key) continue;
    const next = { type: "manual" as const, key, segment };
    if (handled || mode === "manual") return { ...state, prompt: next };
    if (input.notice !== "before") return input.paused ? state : jump(state, next, input, true);
    const remaining = prompt?.type === "countdown" && prompt.key === key
      ? prompt.remaining - (input.paused ? 0 : input.elapsed)
      : 3000;
    if (remaining <= 0) return jump(state, next, input, true);
    return { ...state, prompt: { ...next, type: "countdown", remaining } };
  }
  return { ...state, prompt: null };
}
