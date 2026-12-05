
import { describe, expect, it, vi } from "vitest";
import { Channel } from "@tauri-apps/api/core";
import { availableDanmuLane, danmuCursor, effectiveDanmuMode, keywordMatcher, parseDanmu } from "@/components/player/DanmuCanvas";
import { trickplayFrame } from "@/components/player/PlayerTimeline";
import { DEFAULT_PLAYER_TOOLBAR, parseToolbar } from "@/components/player/PlayerTopBar";
import { playerShortcuts, shortcutAction } from "@/components/player/playerShortcuts";
import { advanceSkip, defaultSkipMode, initialSkipState, segmentKind, type SkipInput } from "@/components/player/skipStateMachine";
import { danmuDefaults } from "@/components/player/panels/DanmuPanel";
import { startupSpecs } from "@/components/player/StartupSpecHud";
import { INITIAL_PLAYER_SNAPSHOT, PLAYER_WRITABLE_SETTING_KEYS, type PlayerEvent } from "@/types/player";
import type { SettingRecord } from "@/types/phase1";
import { enableTauri, invokeMock, stubCommand } from "./tauriMock";
import { mediaSpec } from "./fixtures";
import * as bridge from "@/lib/tauri";
import rustSettings from "../../src-tauri/src/storage/mod.rs?raw";

const segment = { id: "credits", kind: "outro", start: 10, end: 20, source: "manual" };
const skipInput: SkipInput = {
  generation: 1, mediaKey: "movie", position: 11, segments: [segment],
  mode: () => "auto", notice: "before", keepManual: true, paused: false, dragging: false, elapsed: 0,
};

describe("skip policy and state machine", () => {
  it("normalizes historical kinds and honors rev 0 legacy switches", () => {
    const record = (key: string, value: unknown, rev: number): SettingRecord => ({ key, value, rev, modifiedAt: 0 });
    expect(segmentKind("outro")).toBe("credits");
    for (const [key, legacy] of [["player.skipIntroMode", "player.autoSkipIntro"], ["player.skipCreditsMode", "player.autoSkipCredits"]] as const) {
      const settings = { [key]: record(key, "manual", 0), [legacy]: record(legacy, true, 1) };
      expect(defaultSkipMode(key, settings)).toBe("auto");
      expect(defaultSkipMode(key, { ...settings, [key]: record(key, "off", 2) })).toBe("off");
    }
  });

  it.each([true, false])("resolves cancel and re-entry with keepManual=%s", (keepManual) => {
    const input = { ...skipInput, keepManual };
    const countdown = advanceSkip(initialSkipState, input);
    expect(countdown.prompt).toMatchObject({ key: "1:movie:credits", remaining: 3000 });
    const frozen = advanceSkip(countdown, { ...input, paused: true, elapsed: 600 });
    expect(frozen.prompt).toMatchObject({ remaining: 3000 });
    const cancelled = advanceSkip(frozen, input, "cancel");
    expect(cancelled.handled["1:movie:credits"]).toBe("cancelled");
    expect(cancelled.prompt?.type ?? null).toBe(keepManual ? "manual" : null);
    const outside = advanceSkip(cancelled, { ...input, position: 0 });
    expect(advanceSkip(outside, input).prompt?.type ?? null).toBe(keepManual ? "manual" : null);
    expect(advanceSkip(outside, { ...input, generation: 2 }).prompt?.type).toBe("countdown");
  });

  it("handles timed, immediate, silent, undo and edited segments", () => {
    const countdown = advanceSkip(initialSkipState, skipInput);
    expect(advanceSkip(countdown, { ...skipInput, elapsed: 3000 }).seek?.position).toBe(20);
    expect(advanceSkip(countdown, skipInput, "jump").seek?.position).toBe(20);
    expect(advanceSkip(countdown, { ...skipInput, dragging: true }).prompt).toBeNull();
    expect(advanceSkip(countdown, { ...skipInput, position: 24 }).prompt).toBeNull();
    const auto = advanceSkip(initialSkipState, { ...skipInput, notice: "after" });
    expect(auto.prompt).toMatchObject({ type: "undo", remaining: 4000 });
    expect(advanceSkip(auto, { ...skipInput, position: 20, elapsed: 4000 }).prompt).toBeNull();
    const undo = advanceSkip(auto, skipInput, "undo");
    expect(undo.seek?.position).toBe(11);
    expect(advanceSkip(undo, skipInput).prompt?.type).toBe("manual");
    const reset = advanceSkip(undo, skipInput, { resetId: segment.id });
    expect(advanceSkip(reset, skipInput).prompt?.type).toBe("countdown");
    const silent = advanceSkip(initialSkipState, { ...skipInput, notice: "none" });
    expect(silent).toMatchObject({ prompt: null, seek: { position: 20 } });
    expect(advanceSkip(silent, { ...skipInput, keepManual: false }).seek).toBeUndefined();
    const manual = { ...skipInput, mode: () => "manual" as const };
    const skipped = advanceSkip(advanceSkip(initialSkipState, manual), manual, "jump");
    expect(skipped.seek?.position).toBe(20);
    expect(advanceSkip(skipped, manual).prompt?.type).toBe("manual");
  });
});

describe("rendering calculations", () => {
  it("selects and clamps the sprite tile and local frame", () => {
    const spec = { width: 320, height: 180, tileWidth: 5, tileHeight: 2, thumbnailCount: 24, intervalMs: 1000,
      tileUrlTemplate: "rex-img://localhost/trickplay/lib/movie/320/{tileIndex}?msid=source" };
    expect(trickplayFrame(spec, 17.9)).toMatchObject({ url: "http://rex-img.localhost/trickplay/lib/movie/320/1?msid=source", column: 2, row: 1 });
    expect(trickplayFrame(spec, -3)).toMatchObject({ column: 0, row: 0 });
    expect(trickplayFrame(spec, 200)).toMatchObject({ column: 3, row: 0 });
    expect(trickplayFrame({ ...spec, intervalMs: 0 }, 0)).toBeNull();
  });

  it("parses standard p/m data and filters using literal and restricted regex", () => {
    const comments = parseDanmu([{ p: "3,4,16711680", m: "spoiler" }, { p: "1,5,0", m: "Ad Break" },
      { p: "2,1,16777215", m: "hello" }, { p: ",3,99", m: "invalid" }, { p: "4,1,12", m: " " }]);
    expect(comments.map(({ time, color, mode, strokeColor }) => [time, color, mode, strokeColor])).toEqual([
      [1, "#000000", "top", "#FFFFFF"], [2, "#ffffff", "scroll", "#000000"], [3, "#ff0000", "bottom", "#000000"],
    ]);
    expect(comments.filter(keywordMatcher(["SPOILER", "/ad|promo/i"])).map((item) => item.time)).toEqual([1, 3]);
    expect(comments.some(keywordMatcher(["/(a+)+$/", "/[/i"]))).toBe(false);
    expect(danmuCursor(comments, 2.4)).toBe(2);
    expect(effectiveDanmuMode("top", { ...danmuDefaults, convertFixedToScroll: true })).toBe("scroll");
    expect(effectiveDanmuMode("bottom", { ...danmuDefaults, allowBottom: false })).toBeNull();
  });

  it("keeps adjacent scrolling and fixed comments from colliding", () => {
    expect(availableDanmuLane([{ lane: 0, x: 480, width: 60, mode: "scroll" }], "scroll", 500, 3)).toBe(1);
    expect(availableDanmuLane([{ lane: 0, x: 100, width: 60, mode: "scroll" }], "scroll", 500, 3)).toBe(0);
    expect(availableDanmuLane([{ lane: 2, x: 150, width: 60, mode: "top" }], "bottom", 500, 3)).toBe(1);
  });

  it("builds compact specs without placeholders and restores toolbar defaults safely", () => {
    expect(startupSpecs(INITIAL_PLAYER_SNAPSHOT)).toEqual({ badges: [], secondary: "" });
    expect(startupSpecs({ ...INITIAL_PLAYER_SNAPSHOT, mediaSpec: mediaSpec({ fps: 60, bitrateKbps: 640 }) }).secondary).toBe("60 fps · 640 kbps");
    expect(parseToolbar("broken")).toEqual(DEFAULT_PLAYER_TOOLBAR);
    expect(parseToolbar('{"order":["skip","skip","invalid"],"visible":{"danmu":false}}')).toEqual({
      order: ["skip", "subtitles", "danmu"], visible: { subtitles: true, danmu: false, skip: true },
    });
    const mapped = playerShortcuts({ captureFrame: "Ctrl+K", seekForward: null });
    expect(shortcutAction(new KeyboardEvent("keydown", { key: "k", ctrlKey: true }), mapped)).toBe("captureFrame");
    expect(shortcutAction(new KeyboardEvent("keydown", { key: "ArrowRight" }), mapped)).toBeNull();
  });
});

describe("player contract", () => {
  it("uses only the Rust writable keys and the three isolated materials", async () => {
    const list = rustSettings.split("pub const PLAYER_WRITABLE_SETTING_KEYS")[1].split("];")[0];
    expect(PLAYER_WRITABLE_SETTING_KEYS).toEqual([...list.matchAll(/"([^"]+)"/g)].map((match) => match[1]));
    const { readFileSync } = await vi.importActual<{ readFileSync: (path: string, encoding: "utf8") => string }>("node:fs");
    const css = readFileSync("src/design-system/tokens.css", "utf8");
    expect(css).toMatch(/html\.window-player\s*\{\s*color-scheme: dark/);
    for (const [name, opacity] of [["rex-player-glass-soft", "0.86"], ["rex-player-glass", "0.88"], ["rex-player-glass-panel", "0.90"]]) {
      expect(css).toMatch(new RegExp(`\\.${name}(?:,| \\{)[^}]*${opacity}`));
    }
    expect(css).toContain(':root[data-reduced-transparency="true"] .rex-player-glass');
    const sourceFiles = import.meta.glob<string>(["../pages/PlayerWindow.tsx", "../components/player/**/*.{ts,tsx}"], { eager: true, query: "?raw", import: "default" });
    for (const [file, source] of Object.entries(sourceFiles)) {
      expect(source, file).not.toContain("lucide-react");
    }
    expect(readFileSync("src/pages/player.css", "utf8")).not.toContain("backdrop-filter");
  });

  it("sends the exact IPC arguments for every player command", async () => {
    enableTauri("player");
    const pref = { key: "danmu.enabled", value: true, expectedRev: 4 } as const;
    const style = { fontSize: 42, useEmbeddedStyle: false, hdrSubtitlePeakNits: 203 };
    const tuning = { aspectMode: "fill", hdrMode: "sdr_tonemap", sdrToHdr: false, toneMapping: "spline", enhancement: "anime4k_fast" } as const;
    const track = { audioId: 3, primarySubtitleId: "unchanged", secondarySubtitleId: "off" } as const;
    const marker = { id: "marker", kind: "credits", scope: "episode", anchor: "fromEnd", startSec: 1, endSec: 5, title: null } as const;
    const channel = new Channel<PlayerEvent>();
    const calls: [string, () => Promise<unknown>, Record<string, unknown>][] = [
      ["player_attach", () => bridge.playerAttach(channel), { onEvent: channel }],
      ["player_overlay_ready", () => bridge.playerOverlayReady(), {}],
      ["player_close_window", () => bridge.playerCloseWindow(), {}],
      ["player_get_status", () => bridge.playerGetStatus(), {}],
      ["player_toggle_pause", () => bridge.playerTogglePause(), { gen: null }],
      ["player_seek", () => bridge.playerSeek(12, 2), { position: 12, gen: 2 }],
      ["player_set_volume", () => bridge.playerSetVolume(35, 2), { volume: 35, gen: 2 }],
      ["player_set_rate", () => bridge.playerSetRate(1.5, 2), { rate: 1.5, gen: 2 }],
      ["player_toggle_fullscreen", () => bridge.playerToggleFullscreen(false), { fullscreen: false }],
      ["player_set_topmost", () => bridge.playerSetTopmost(true), { topmost: true }],
      ["player_get_session_context", () => bridge.playerGetSessionContext(2), { expectedGen: 2 }],
      ["player_list_season_episodes", () => bridge.playerListSeasonEpisodes(2, "s"), { expectedGen: 2, seasonId: "s" }],
      ["player_switch_source", () => bridge.playerSwitchSource(2, "media", 1), { expectedGen: 2, mediaSourceId: "media", serverLineIndex: 1 }],
      ["player_switch_episode", () => bridge.playerSwitchEpisode(2, { targetItemId: "ep", autoPlay: false }), { expectedGen: 2, targetItemId: "ep", autoPlay: false }],
      ["player_retry_current", () => bridge.playerRetryCurrent(2), { expectedGen: 2 }],
      ["player_set_tracks", () => bridge.playerSetTracks(2, track), { expectedGen: 2, ...track }],
      ["player_set_audio_delay", () => bridge.playerSetAudioDelay(2, 0.05), { expectedGen: 2, delaySec: 0.05 }],
      ["player_set_sub_delay", () => bridge.playerSetSubDelay(2, 0.1), { expectedGen: 2, delaySec: 0.1 }],
      ["player_apply_subtitle_style", () => bridge.playerApplySubtitleStyle(2, style, true), { expectedGen: 2, style, persist: true }],
      ["player_set_video_tuning", () => bridge.playerSetVideoTuning(2, tuning), { expectedGen: 2, ...tuning, persist: false }],
      ["player_capture_screenshot", () => bridge.playerCaptureScreenshot(2, "video"), { expectedGen: 2, mode: "video" }],
      ["player_pick_and_add_subtitle", () => bridge.playerPickAndAddSubtitle(2), { expectedGen: 2 }],
      ["player_import_local_danmu", () => bridge.playerImportLocalDanmu(2), { expectedGen: 2 }],
      ["player_list_media_modules", () => bridge.playerListMediaModules("danmu"), { capability: "danmu" }],
      ["player_skip_list", () => bridge.playerSkipList(2), { expectedGen: 2 }],
      ["player_skip_upsert_manual", () => bridge.playerSkipUpsertManual(2, marker), { expectedGen: 2, ...marker }],
      ["player_skip_delete_manual", () => bridge.playerSkipDeleteManual(2, "marker"), { expectedGen: 2, segmentId: "marker" }],
      ["player_update_preference", () => bridge.playerUpdatePreference(pref), pref],
      ["player_update_preferences", () => bridge.playerUpdatePreferences([pref]), { items: [pref] }],
    ];
    for (const [command, call, args] of calls) {
      stubCommand(command, (actual) => expect(actual, command).toStrictEqual(args));
      await call();
      expect(invokeMock.mock.lastCall?.[0]).toBe(command);
    }

    for (const command of ["player_open_window", "settings_set", "settings_set_batch", "rexscript_list_modules", "drivemby_get_playback_info"]) {
      stubCommand(command, () => undefined);
      await expect(invokeMock(command)).rejects.toThrow("auth.forbiddenWindow");
    }
    enableTauri("main");
    stubCommand("player_open_window", () => INITIAL_PLAYER_SNAPSHOT);
    await expect(bridge.playerOpenWindow()).resolves.toEqual(INITIAL_PLAYER_SNAPSHOT);
    expect(invokeMock.mock.lastCall).toEqual(["player_open_window"]);
  });
});
