
import { act, cleanup, fireEvent, render, renderHook, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "@/app/App";
import { DanmuCanvas, parseDanmu } from "@/components/player/DanmuCanvas";
import { PixelDinoLoader } from "@/components/player/PixelDinoLoader";
import { PlayerTimeline } from "@/components/player/PlayerTimeline";
import { StartupSpecHud } from "@/components/player/StartupSpecHud";
import { danmuDefaults } from "@/components/player/panels/DanmuPanel";
import { usePlayerPreferences } from "@/components/player/usePlayerPreferences";
import { dictionaries, fmt } from "@/i18n";
import { PlayerWindow } from "@/pages/PlayerWindow";
import { useAppStore } from "@/stores/appStore";
import { INITIAL_PLAYER_SNAPSHOT, INITIAL_WINDOW_STATE, type PlayerPreferenceRequest, type PlayerSessionContextDto, type PlayerSnapshot, type PlayerWritableSettingKey, type ThumbnailCapabilityDto, type TrackInfo } from "@/types/player";
import type { StartPlaybackResponse, TicksStr } from "@/types/phase1";
import { resetStores } from "./render";
import { mediaSpec } from "./fixtures";
import { emitEvent, emitPlayerEvent, emitToMock, enableTauri, invokeMock, stubCommand } from "./tauriMock";

const t = dictionaries.en.player;
const movie: PlayerSnapshot = {
  ...INITIAL_PLAYER_SNAPSHOT, generation: 8, mediaId: "episode-8", title: "Test title", phase: "playing", position: 30,
  duration: 200, paused: false, voConfigured: true,
  mediaSpec: mediaSpec({ resolutionLabel: "4K", videoCodec: "HEVC", fps: 23.976 }),
};
const episode = { itemId: "episode-8", name: "E8", seasonNumber: 1, episodeNumber: 8, overview: null,
  runtimeTicks: "3000000000" as TicksStr, positionTicks: "0" as TicksStr, played: false, playedPercentage: null, thumbUrl: null };
const context: PlayerSessionContextDto = {
  generation: 8, sourceKind: "drivemby", mediaKey: "drivemby:library:item:episode-8", catalogId: "library", itemId: episode.itemId,
  itemType: "Episode", title: "E8", subtitleLabel: null, seriesId: "series", seriesName: "Test Series", seasonId: "s1",
  seasonNumber: 1, episodeNumber: 8, tmdbId: null, imdbId: null, premiereDate: null, posterUrl: null,
  currentMediaSourceId: "original", currentTransport: "http",
  mediaSources: ["original", "alternate"].map((id) => ({ id, name: id, container: "mkv", size: null, bitrateKbps: 10000,
    resolutionLabel: "4K", videoCodec: "hevc", audioCodec: null, dynamicRange: null, isSmb: false,
    originDrive: null, originFileName: null, status: id === "original" ? "active" : "available" })),
  serverLines: [{ index: 0, label: "Primary", isPrimary: true, isActive: true }],
  seasons: [{ id: "s1", name: "Season 1", seasonNumber: 1, episodeCount: 10 }, { id: "s2", name: "Season 2", seasonNumber: 2, episodeCount: 8 }],
  currentSeasonId: "s1", episodes: [episode],
  previousEpisode: { ...episode, itemId: "episode-7", name: "E7" }, nextEpisode: { ...episode, itemId: "episode-9", name: "E9" },
  thumbnails: { mode: "none", trickplay: null, chapterThumbs: [] },
};
const canvasContext = () => ({
  clearRect: vi.fn(), fillRect: vi.fn(), ellipse: vi.fn(), beginPath: vi.fn(), fill: vi.fn(),
  setTransform: vi.fn(), strokeText: vi.fn(), fillText: vi.fn(), measureText: vi.fn(() => ({ width: 80 })),
});
let sequence = 0;
const pushSnapshot = (snapshot: PlayerSnapshot) => act(() => emitPlayerEvent({ kind: "snapshot", gen: snapshot.generation, seq: ++sequence, snapshot }));
const clock = (ms: number) => act(() => vi.advanceTimersByTime(ms));
const ipc = (command: string) => invokeMock.mock.calls.filter(([name]) => name === command);
function applySetting(key: string, value: unknown, rev = 1) {
  act(() => useAppStore.getState().applySettingEvent(key, value, rev));
}
function playbackResponse(snapshot: PlayerSnapshot, mediaSourceId: string | null = null): StartPlaybackResponse {
  return { sessionUuid: "session", generation: snapshot.generation, playSessionId: null, mediaSourceId, transport: "http", snapshot };
}
function mountPlayer(initial = movie, ctx = context) {
  enableTauri("player");
  stubCommand("player_attach", () => initial);
  stubCommand("player_overlay_ready", () => undefined);
  stubCommand("player_get_session_context", () => ctx);
  stubCommand("player_get_status", () => initial);
  stubCommand("player_toggle_pause", () => ({ ...initial, paused: !initial.paused }));
  stubCommand("player_seek", ({ position }) => ({ ...initial, position }));
  stubCommand("player_set_volume", ({ volume }) => ({ ...initial, volume }));
  stubCommand("player_set_rate", ({ rate }) => ({ ...initial, rate }));
  stubCommand("player_toggle_fullscreen", ({ fullscreen }) => ({ ...initial, fullscreen }));
  stubCommand("player_switch_episode", () => playbackResponse(initial));
  stubCommand("player_capture_screenshot", () => ({ fileName: "frame.png", folderLabel: "Pictures/Rex", width: 1920, height: 1080, positionSec: 30 }));
  stubCommand("player_skip_list", () => ({ manualRecords: [], segments: initial.segments }));
  stubCommand("focus_main_window", () => undefined);
  stubCommand("open_settings_window", () => undefined);
  return render(<PlayerWindow />);
}
async function ready() {
  await act(async () => {});
  expect(ipc("player_attach")).toHaveLength(1);
}
function size(width: number) {
  vi.stubGlobal("innerWidth", width);
  act(() => window.dispatchEvent(new Event("resize")));
}
function press(key: string, options: KeyboardEventInit = {}, target: EventTarget = window) {
  fireEvent.keyDown(target as Element, { key, ...options });
}
function rect(x: number, y: number, width: number, height: number) {
  return { x, y, left: x, top: y, right: x + width, bottom: y + height, width, height, toJSON: () => ({}) };
}

beforeEach(() => {
  resetStores();
  sequence = 0;
  vi.stubGlobal("innerWidth", 1250);
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(() => canvasContext() as unknown as CanvasRenderingContext2D);
  vi.stubGlobal("PointerEvent", class extends MouseEvent {
    pointerId: number;
    constructor(type: string, options: PointerEventInit) { super(type, options); this.pointerId = options.pointerId ?? 1; }
  });
});
afterEach(() => { cleanup(); vi.useRealTimers(); vi.restoreAllMocks(); });

describe("Phase 5 surfaces and startup", () => {
  it("sets the player-only Cinema-Dark root and reduced transparency in the App shell", async () => {
    window.history.replaceState(null, "", "/?window=player");
    useAppStore.setState({ theme: "light", reducedTransparency: true });
    render(<App />);
    expect(await screen.findByTestId("player-topbar")).toBeInTheDocument();
    expect(screen.getByTestId("player-bottombar")).toBeInTheDocument();
    expect(document.documentElement).toHaveClass("window-player");
    expect(document.documentElement).toHaveAttribute("data-theme", "light");
    expect(document.documentElement).toHaveAttribute("data-reduced-transparency", "true");
  });

  it("deduplicates the HUD and honors timing, preference, manual pin and relink", () => {
    vi.useFakeTimers();
    const props = { enabled: true, pinned: false, suppressed: false, emptyLabel: t.hudEmpty };
    const { rerender } = render(<StartupSpecHud {...props} snapshot={{ ...movie, hudShown: true }} />);
    expect(screen.getByTestId("startup-spec-badges")).toHaveTextContent("4K");
    expect(screen.getByTestId("startup-spec-secondary")).toHaveTextContent("HEVC · 23.976 fps");
    expect(screen.getByTestId("startup-spec-hud")).toHaveClass("player-hud");
    clock(2759);
    expect(screen.getByTestId("startup-spec-hud")).toHaveAttribute("data-phase", "shown");
    clock(1);
    expect(screen.getByTestId("startup-spec-hud")).toHaveAttribute("data-phase", "leaving");
    clock(180);
    expect(screen.queryByTestId("startup-spec-hud")).toBeNull();
    rerender(<StartupSpecHud {...props} snapshot={{ ...movie, position: 55, hudShown: true }} />);
    expect(screen.queryByTestId("startup-spec-hud")).toBeNull();
    rerender(<StartupSpecHud {...props} snapshot={{ ...movie, generation: 9, hudShown: true, loadReason: "relink" }} />);
    expect(screen.queryByTestId("startup-spec-hud")).toBeNull();
    rerender(<StartupSpecHud {...props} snapshot={{ ...movie, generation: 10, hudShown: true }} />);
    expect(screen.getByTestId("startup-spec-hud")).toBeInTheDocument();
    rerender(<StartupSpecHud {...props} enabled={false} snapshot={{ ...movie, generation: 11, hudShown: true }} />);
    expect(screen.queryByTestId("startup-spec-hud")).toBeNull();
    rerender(<StartupSpecHud {...props} enabled={false} pinned snapshot={INITIAL_PLAYER_SNAPSHOT} />);
    expect(screen.getByTestId("startup-spec-hud")).toHaveTextContent(t.hudEmpty);
  });

  it("delays and exits the original canvas and covers static and spinner fallbacks", () => {
    vi.useFakeTimers();
    const raf = vi.spyOn(window, "requestAnimationFrame");
    const loading = { ...movie, phase: "loading" as const, voConfigured: false };
    const props = { enabled: true, reducedMotion: true, suppressed: false, title: t.preparing };
    const { rerender } = render(<PixelDinoLoader {...props} snapshot={loading} />);
    clock(299);
    expect(screen.queryByTestId("pixel-dino-loader")).toBeNull();
    clock(1);
    expect(screen.getByTestId("pixel-dino-canvas")).toBeInTheDocument();
    expect(raf).not.toHaveBeenCalled();
    rerender(<PixelDinoLoader {...props} enabled={false} reducedMotion={false} snapshot={loading} />);
    expect(screen.getByTestId("player-spinner-fallback")).toBeInTheDocument();
    expect(screen.queryByTestId("pixel-dino-canvas")).toBeNull();
    rerender(<PixelDinoLoader {...props} reducedMotion={false} snapshot={loading} />);
    expect(raf).toHaveBeenCalled();
    rerender(<PixelDinoLoader {...props} reducedMotion={false} snapshot={movie} />);
    expect(screen.getByTestId("pixel-dino-loader")).toHaveAttribute("data-finishing", "true");
    clock(120);
    expect(screen.queryByTestId("pixel-dino-loader")).toBeNull();
  });

  it("shows mid-playback speed, suppresses chrome while resizing and exposes error actions", async () => {
    mountPlayer({ ...movie, pausedForCache: true, cacheDuration: 3.4, cacheSpeedKbps: 8000 });
    await ready();
    expect(screen.getByTestId("player-rebuffering-pill")).toHaveTextContent("3.4s · 8.0 Mbps");
    expect(screen.queryByTestId("pixel-dino-loader")).toBeNull();
    act(() => emitPlayerEvent({ kind: "windowState", ...INITIAL_WINDOW_STATE, liveResizing: true }));
    expect(screen.queryByTestId("player-rebuffering-pill")).toBeNull();
    act(() => emitPlayerEvent({ kind: "windowState", ...INITIAL_WINDOW_STATE }));
    let finishRetry!: (result: StartPlaybackResponse) => void;
    stubCommand("player_retry_current", () => new Promise<StartPlaybackResponse>((resolve) => { finishRetry = resolve; }));
    const rawError = "libmpv: loading failed";
    pushSnapshot({ ...movie, phase: "error", error: rawError });
    const card = within(screen.getByTestId("player-error-card"));
    expect(card.getByText(dictionaries.en.errors.playbackFailed)).toBeInTheDocument();
    expect(card.queryByText(rawError)).not.toBeInTheDocument();
    fireEvent.click(card.getByRole("button", { name: t.backToMain }));
    expect(ipc("focus_main_window")).toHaveLength(1);
    fireEvent.click(card.getByRole("button", { name: t.errorSwitchSource }));
    expect(screen.getByTestId("drawer-panel-sources")).toBeInTheDocument();
    const retryButton = card.getByRole("button", { name: t.labels.retry });
    act(() => {
      fireEvent.click(retryButton);
      fireEvent.click(retryButton);
    });
    expect(ipc("player_retry_current")).toHaveLength(1);
    expect(card.getByRole("button", { name: t.preparing })).toBeDisabled();
    await act(async () => finishRetry(playbackResponse(movie)));
    expect(screen.queryByTestId("player-error-card")).toBeNull();
    expect(ipc("player_retry_current")[0][1]).toEqual({ expectedGen: 8 });
  });

  it("forwards single-source SMB binding to the main window", async () => {
    mountPlayer(movie, { ...context, mediaSources: context.mediaSources.slice(0, 1) });
    await ready();
    pushSnapshot({ ...movie, phase: "error", error: JSON.stringify({ code: "library.drivemby.shareMissing", message: "Share required" }) });
    const card = within(screen.getByTestId("player-error-card"));
    fireEvent.click(card.getByRole("button", { name: t.errorBindInMain }));
    await waitFor(() => expect(emitToMock).toHaveBeenCalledWith("main", "player://bind-smb-requested", null));
    expect(ipc("focus_main_window")).toHaveLength(1);
  });
});

describe("timeline and Danmu Canvas", () => {
  const chapters = [{ id: "chapter-a", title: "First scene", start: 10, end: null }];
  const segments = ["intro", "credits", "recap", "preview", "clips", "custom"].map((kind, index) => ({
    id: kind, kind, start: index * 10, end: index * 10 + 6, source: "manual",
  }));
  const thumbnails: ThumbnailCapabilityDto = { mode: "trickplay", trickplay: {
    width: 320, height: 180, tileWidth: 2, tileHeight: 1, thumbnailCount: 12, intervalMs: 6000,
    tileUrlTemplate: "rex-img://localhost/trickplay/lib/item/320/{tileIndex}",
  }, chapterThumbs: [{ index: 0, startSec: 10, title: "First scene", imageUrl: "rex-img://localhost/lib/item/Chapter/0" }] };
  function mountTimeline(override: Partial<React.ComponentProps<typeof PlayerTimeline>> = {}) {
    const props = { position: 30, duration: 120, generation: 1, chapters, segments, seekableRanges: [{ start: 0, end: 23 }, { start: 45, end: 60 }],
      t, onSeekCommit: vi.fn(), onPreview: vi.fn(), cancelRef: { current: null as (() => boolean) | null }, ...override };
    const result = render(<PlayerTimeline {...props} />);
    const timeline = screen.getByTestId("player-timeline");
    vi.spyOn(timeline, "getBoundingClientRect").mockReturnValue(rect(0, 90, 300, 24));
    return { ...result, timeline, props };
  }

  it("renders six types, buffers and chapters, previews locally, and commits only on release", () => {
    const { timeline, props } = mountTimeline();
    expect(screen.getAllByTestId("timeline-buffer")).toHaveLength(2);
    for (const { id } of segments) expect(screen.getByTestId(`timeline-segment-${id}`)).toBeInTheDocument();
    expect(screen.getByTestId("timeline-chapter-chapter-a")).toBeInTheDocument();
    fireEvent.pointerDown(timeline, { pointerId: 1, clientX: 60, button: 0 });
    fireEvent.pointerMove(timeline, { pointerId: 1, clientX: 90 });
    expect(props.onPreview).toHaveBeenLastCalledWith(36);
    expect(props.onSeekCommit).not.toHaveBeenCalled();
    expect(screen.getByTestId("timeline-preview")).toHaveTextContent("First scene");
    expect(screen.queryByTestId("timeline-preview-thumb")).toBeNull();
    fireEvent.pointerUp(timeline, { pointerId: 1, clientX: 90 });
    expect(props.onSeekCommit).toHaveBeenCalledExactlyOnceWith(36);
    fireEvent.pointerDown(timeline, { pointerId: 1, clientX: 10, button: 0 });
    fireEvent(window, new Event("blur"));
    fireEvent.pointerUp(timeline, { pointerId: 1, clientX: 10 });
    expect(props.onSeekCommit).toHaveBeenCalledTimes(1);
    fireEvent.pointerDown(timeline, { pointerId: 1, clientX: 10, button: 0 });
    act(() => { expect(props.cancelRef.current?.()).toBe(true); });
    fireEvent.pointerUp(timeline, { pointerId: 1, clientX: 10 });
    expect(props.onSeekCommit).toHaveBeenCalledTimes(1);
    const leaked = vi.fn();
    window.addEventListener("keydown", leaked);
    press("ArrowRight", { shiftKey: true }, timeline);
    press("Home", {}, timeline);
    window.removeEventListener("keydown", leaked);
    expect(leaked).not.toHaveBeenCalled();
    expect(vi.mocked(props.onSeekCommit).mock.calls.map(([target]) => target)).toEqual([36, 60, 0]);
  });

  it("clamps 160×90 preview, cancels older generations and falls back after consecutive tile failures", () => {
    vi.useFakeTimers();
    const images: FakeImage[] = [];
    class FakeImage {
      src = "";
      onload: (() => void) | null = null;
      onerror: (() => void) | null = null;
      removeAttribute = vi.fn();
      constructor() { images.push(this); }
    }
    vi.stubGlobal("Image", FakeImage);
    const { timeline, props, rerender } = mountTimeline({ thumbnails });
    const hover = (x: number) => { fireEvent.pointerMove(timeline, { clientX: x }); clock(60); };
    hover(5);
    act(() => images[0].onload?.());
    expect(screen.getByTestId("timeline-preview-thumb")).toHaveStyle({ width: "160px", height: "90px" });
    expect(screen.getByTestId("timeline-preview").style.left).toContain("clamp(84px");
    hover(50);
    const stale = images.at(-1)?.onload;
    rerender(<PlayerTimeline {...props} generation={2} />);
    expect(images.at(-1)?.removeAttribute).toHaveBeenCalled();
    act(() => stale?.());
    hover(50);
    act(() => images.at(-1)?.onerror?.());
    expect(images.at(-1)?.src).toContain("/Chapter/");
    act(() => images.at(-1)?.onerror?.());
    hover(95);
    act(() => images.at(-1)?.onerror?.());
    const requestCount = images.length;
    hover(296);
    expect(images).toHaveLength(requestCount);
    expect(screen.queryByTestId("timeline-preview-thumb")).toBeNull();
    expect(screen.getByTestId("timeline-preview")).toHaveTextContent("First scene");
  });

  it("keeps frozen comments in place through a long pause and resumes scrolling without clearing them", () => {
    let now = 0;
    let frame: FrameRequestCallback | undefined;
    vi.spyOn(performance, "now").mockImplementation(() => now);
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => { frame = callback; return 1; });
    vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => { frame = undefined; });
    vi.spyOn(HTMLCanvasElement.prototype, "getBoundingClientRect").mockReturnValue(rect(0, 0, 600, 360));
    const ctx = canvasContext();
    vi.mocked(HTMLCanvasElement.prototype.getContext).mockReturnValue(ctx as unknown as CanvasRenderingContext2D);
    const props = { comments: parseDanmu([{ p: "0,1,100", m: "Scrolling" }]), settings: danmuDefaults,
      position: 0, rate: 1, generation: 1, paused: false, minimized: false, reducedMotion: false, dpi: 96 };
    const { rerender } = render(<DanmuCanvas {...props} />);
    act(() => frame?.(now = 16));
    act(() => frame?.(now = 96));
    const frozenX = Number(ctx.fillText.mock.calls.at(-1)?.[1]);
    expect(frozenX).toBeLessThan(600);
    rerender(<DanmuCanvas {...props} position={0.096} paused />);
    const clears = ctx.clearRect.mock.calls.length;
    expect(frame).toBeUndefined();
    now += 2500;
    rerender(<DanmuCanvas {...props} position={0.096} />);
    expect(ctx.clearRect).toHaveBeenCalledTimes(clears);
    act(() => frame?.(now));
    expect(ctx.fillText).toHaveBeenLastCalledWith("Scrolling", frozenX, 14);
    act(() => frame?.(now += 16));
    expect(Number(ctx.fillText.mock.calls.at(-1)?.[1])).toBeLessThan(frozenX);
  });

  it("freezes paused frames, resets on seeks, responds to DPR and stops the frame loop when idle", () => {
    const callbacks = new Map<number, FrameRequestCallback>();
    let id = 0;
    const request = vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => { callbacks.set(++id, callback); return id; });
    const cancel = vi.spyOn(window, "cancelAnimationFrame").mockImplementation((id) => { callbacks.delete(id); });
    vi.spyOn(HTMLCanvasElement.prototype, "getBoundingClientRect").mockReturnValue(rect(0, 0, 600, 360));
    const ctx = canvasContext();
    vi.mocked(HTMLCanvasElement.prototype.getContext).mockReturnValue(ctx as unknown as CanvasRenderingContext2D);
    const comments = parseDanmu([{ p: "0,1,100", m: "first" }, { p: "0,5,50", m: "fixed" }, { p: "10,1,50", m: "later" }]);
    const settings = { ...danmuDefaults, convertFixedToScroll: true };
    const props = { comments, settings, position: 0, rate: 1, generation: 1, paused: false, minimized: false, reducedMotion: false, dpi: 96 };
    const { rerender } = render(<DanmuCanvas {...props} />);
    const frame = (delta: number) => act(() => {
      const next = [...callbacks.entries()];
      callbacks.clear();
      for (const [, callback] of next) callback(performance.now() + delta);
    });
    frame(16);
    expect(ctx.fillText.mock.calls.slice(-2)).toEqual([["first", 600, 14], ["fixed", 600, 38]]);
    const normalStart = ctx.fillText.mock.calls.at(-2)?.[1] as number;
    frame(99);
    expect(ctx.fillText.mock.calls.at(-2)?.[1]).toBeLessThan(normalStart);
    rerender(<DanmuCanvas {...props} reducedMotion />);
    frame(140);
    const reducedStart = ctx.fillText.mock.calls.at(-2)?.[1] as number;
    frame(200);
    expect(reducedStart - Number(ctx.fillText.mock.calls.at(-2)?.[1])).toBeLessThan(8);
    rerender(<DanmuCanvas {...props} paused />);
    expect(cancel).toHaveBeenCalled();
    expect(callbacks.size).toBe(0);
    vi.stubGlobal("devicePixelRatio", 2.5);
    rerender(<DanmuCanvas {...props} paused dpi={240} />);
    expect(screen.getByTestId("player-danmu-canvas")).toHaveAttribute("width", "1200");
    expect(ctx.setTransform).toHaveBeenLastCalledWith(2, 0, 0, 2, 0, 0);
    ctx.fillText.mockClear();
    rerender(<DanmuCanvas {...props} position={10} />);
    frame(16);
    expect(ctx.fillText.mock.calls.map(([text]) => text)).toEqual(["later"]);
    rerender(<DanmuCanvas {...props} minimized />);
    expect(callbacks.size).toBe(0);
    rerender(<DanmuCanvas {...props} settings={{ ...settings, enabled: false }} />);
    expect(callbacks.size).toBe(0);
    rerender(<DanmuCanvas {...props} comments={[]} />);
    expect(callbacks.size).toBe(0);
    expect(request).toHaveBeenCalled();
  });
});

describe("shortcuts, gestures and drawers", () => {
  it("dispatches all eight mappings with live controls, protects editable and IME focus, and keeps one echo", async () => {
    mountPlayer();
    await ready();
    applySetting("controls.shortcuts", { playPause: "P", seekBackward: "B", seekForward: "F", volumeUp: "U", volumeDown: "D",
      previousEpisode: "J", nextEpisode: "K", captureFrame: "Ctrl+S" });
    applySetting("controls.seekBackwardSecs", 7);
    applySetting("controls.seekForwardSecs", 12);
    const key = async (value: string, options?: KeyboardEventInit) => {
      press(value, options);
      await act(async () => {});
    };
    await key("p");
    await key("b");
    await key("f");
    expect(ipc("player_toggle_pause")).toHaveLength(1);
    expect(ipc("player_seek").map(([, args]) => args?.position)).toEqual([23, 35]);
    expect(screen.getByTestId("player-echo-toast")).toHaveTextContent("+12s");
    await key("u");
    await key("d");
    expect(ipc("player_set_volume").map(([, args]) => args?.volume)).toEqual([85, 80]);
    await key("j");
    await key("k");
    expect(ipc("player_switch_episode").map(([, args]) => args?.direction)).toEqual(["previous", "next"]);
    await key("s", { ctrlKey: true });
    expect(ipc("player_capture_screenshot")).toHaveLength(1);
    expect(screen.getAllByTestId("player-echo-toast")).toHaveLength(1);
    expect(screen.getByTestId("player-echo-toast")).toHaveTextContent(t.echo.captureSaved);
    press("p", { isComposing: true });
    press("p", { keyCode: 229 });
    const input = document.createElement("input");
    document.body.append(input);
    input.focus();
    press("p", {}, input);
    press("ArrowRight", {}, input);
    expect(ipc("player_toggle_pause")).toHaveLength(1);
    expect(ipc("player_seek")).toHaveLength(2);
    press("Escape", {}, input);
    expect(input).not.toHaveFocus();
    input.remove();
    applySetting("controls.shortcuts", { playPause: "K" }, 2);
    await key("p");
    await key("k");
    expect(ipc("player_toggle_pause")).toHaveLength(2);
  });

  it("restores the session rate for both mouse buttons, ArrowRight, cancellation, blur and unmount", async () => {
    vi.useFakeTimers();
    const view = mountPlayer({ ...movie, rate: 1.25 });
    await ready();
    applySetting("controls.longPressRate", 2.5);
    const stage = screen.getByTestId("player-stage");
    fireEvent.pointerDown(stage, { pointerId: 1, button: 0, clientX: 10, clientY: 10 });
    clock(259);
    expect(ipc("player_set_rate")).toHaveLength(0);
    clock(1);
    await act(async () => {});
    expect(screen.getByTestId("player-echo-toast")).toHaveTextContent("2.5× Fast Forward");
    expect(screen.getByTestId("player-rate-btn")).toHaveTextContent("HOLD");
    fireEvent.pointerUp(stage, { pointerId: 1, button: 0 });
    await act(async () => {});
    expect(screen.getByTestId("player-root")).toHaveAttribute("data-chrome", "true");
    fireEvent.pointerDown(stage, { pointerId: 2, button: 2 });
    clock(220);
    await act(async () => {});
    fireEvent(window, new Event("blur"));
    await act(async () => {});
    fireEvent.pointerDown(stage, { pointerId: 3, button: 0, clientX: 10 });
    fireEvent.pointerMove(stage, { pointerId: 3, clientX: 22 });
    clock(300);
    expect(ipc("player_set_rate")).toHaveLength(4);
    press("ArrowRight");
    clock(349);
    expect(ipc("player_set_rate")).toHaveLength(4);
    fireEvent.keyUp(window, { key: "ArrowRight" });
    await act(async () => {});
    expect(ipc("player_seek")).toHaveLength(1);
    press("ArrowRight");
    clock(350);
    await act(async () => {});
    expect(screen.getByTestId("player-rate-btn")).toHaveTextContent("HOLD");
    view.unmount();
    await act(async () => {});
    expect(ipc("player_set_rate").map(([, args]) => args?.rate)).toEqual([2.5, 1.25, 2.5, 1.25, 2.5, 1.25]);
    expect(ipc("player_update_preference")).toHaveLength(0);
    expect(ipc("settings_set")).toHaveLength(0);
  });

  it("handles immediate single clicks, F11 and Escape popover → timeline → drawer → fullscreen → chrome", async () => {
    mountPlayer();
    await ready();
    applySetting("controls.doubleClickFullscreen", false);
    const stage = screen.getByTestId("player-stage");
    const click = () => { fireEvent.pointerDown(stage, { button: 0 }); fireEvent.pointerUp(stage, { button: 0 }); };
    click();
    expect(screen.getByTestId("player-root")).toHaveAttribute("data-chrome", "false");
    click();
    expect(screen.getByTestId("player-root")).toHaveAttribute("data-chrome", "true");
    expect(ipc("player_toggle_fullscreen")).toHaveLength(0);
    press("F11");
    await act(async () => {});
    expect(ipc("player_toggle_fullscreen")[0][1]).toEqual({ fullscreen: true });
    act(() => emitPlayerEvent({ kind: "windowState", ...INITIAL_WINDOW_STATE, fullscreen: true }));
    fireEvent.click(screen.getByTestId("player-rate-btn"));
    const timeline = screen.getByTestId("player-timeline");
    vi.spyOn(timeline, "getBoundingClientRect").mockReturnValue(rect(0, 0, 200, 24));
    fireEvent.pointerDown(timeline, { clientX: 60, button: 0 });
    fireEvent.click(screen.getByTestId("player-more-btn"));
    press("Escape");
    expect(screen.queryByTestId("player-more-menu")).toBeNull();
    expect(screen.getByTestId("player-drawer")).toBeInTheDocument();
    expect(timeline).toHaveAttribute("data-dragging", "true");
    press("Escape");
    expect(timeline).toHaveAttribute("data-dragging", "false");
    fireEvent.pointerUp(timeline, { clientX: 60, button: 0 });
    expect(ipc("player_seek")).toHaveLength(0);
    press("Escape");
    expect(screen.queryByTestId("player-drawer")).toBeNull();
    press("Escape");
    await act(async () => {});
    expect(ipc("player_toggle_fullscreen").at(-1)?.[1]).toEqual({ fullscreen: false });
    act(() => emitPlayerEvent({ kind: "windowState", ...INITIAL_WINDOW_STATE }));
    press("Escape");
    expect(screen.getByTestId("player-root")).toHaveAttribute("data-chrome", "false");
  });

  it("shows episode progress from position and runtime ticks without a percentage", async () => {
    const partial = { ...episode, positionTicks: "1200000000" as TicksStr };
    mountPlayer(movie, { ...context, episodes: [partial] });
    await ready();
    fireEvent.click(screen.getByTestId("player-panel-btn-sources"));
    fireEvent.click(screen.getByTestId("drawer-tab-episodes"));
    const panel = within(screen.getByTestId("drawer-panel-episodes"));
    const row = panel.getByRole("button", { name: /E8/ });
    expect(row.querySelector(".player-episode-progress")).toHaveStyle({ width: "40%" });
  });

  it("renders all seven panels, preserves failed sources, gates tuning and persists allowlisted changes", async () => {
    mountPlayer();
    await ready();
    stubCommand("player_switch_source", () => { throw { code: "playback.loadFailed", message: "alternate unavailable" }; });
    fireEvent.click(screen.getByTestId("player-panel-btn-sources"));
    const drawer = screen.getByTestId("player-drawer");
    expect(drawer).toHaveAttribute("data-layout", "side");
    fireEvent.click(within(drawer).getByRole("button", { name: /alternate/ }));
    await waitFor(() => expect(drawer).toHaveTextContent(/kept current source/i));
    expect(drawer).toHaveTextContent("original");
    act(() => emitEvent("player://source-fallback", { failedSourceId: "alternate", restoredSourceId: "original", reason: "playback.loadFailed" }));
    expect(drawer).toHaveTextContent(/kept current source/i);

    const activate = (id: string) => {
      fireEvent.click(screen.getByTestId(`drawer-tab-${id}`));
      return within(screen.getByTestId(`drawer-panel-${id}`));
    };
    const scroll = vi.mocked(Element.prototype.scrollIntoView);
    scroll.mockClear();
    expect(activate("episodes").getByRole("button", { name: /E8/ })).toHaveAttribute("aria-current", "true");
    expect(scroll).toHaveBeenCalledWith({ block: "center", behavior: "smooth" });
    expect(activate("audio").getByRole("slider", { name: t.audio.delay })).toBeInTheDocument();
    expect(activate("subtitles").getByRole("button", { name: t.subtitles.importLocal })).toBeInTheDocument();
    const danmu = activate("danmu");
    expect(danmu.getByRole("switch", { name: t.danmu.masterToggle })).toBeChecked();
    act(() => useAppStore.setState({ reducedMotion: "on" }));
    await waitFor(() => expect(danmu.getByText(t.danmu.reducedMotionNotice)).toBeInTheDocument());
    fireEvent.click(danmu.getByRole("switch", { name: t.danmu.masterToggle }));
    expect(screen.getByTestId("drawer-save-default-bar")).toBeInTheDocument();
    stubCommand("player_update_preference", ({ key, value }) => ({ key, value, rev: 3, modifiedAt: 0 }));
    fireEvent.click(screen.getByRole("button", { name: t.drawer.saveAsDefault }));
    await waitFor(() => expect(screen.queryByTestId("drawer-save-default-bar")).toBeNull());
    expect(ipc("player_update_preference")[0][1]).toEqual({ key: "danmu.enabled", value: false, expectedRev: 0 });
    const speed = activate("speedVideo");
    expect(speed.getAllByRole("button", { name: /^[\d.]+×$/ })).toHaveLength(7);
    fireEvent.click(speed.getByRole("button", { name: t.labels.controlsSettings }));
    expect(ipc("open_settings_window").at(-1)?.[1]).toEqual({ pane: "controls" });
    const info = activate("infoTuning");
    expect(info.getByRole("combobox", { name: t.labels.hdrMode })).toBeDisabled();
    expect(info.getAllByText(t.labels.unavailableHdr)).not.toHaveLength(0);
    expect(info.getAllByRole("definition")).toHaveLength(15);
    expect(ipc("player_update_preferences")).toHaveLength(0);
    expect(ipc("settings_set")).toHaveLength(0);
    size(640);
    expect(drawer).toHaveAttribute("data-layout", "bottom");
  });

  it("reorders toolbar entries with the keyboard and folds them into More on narrow widths", async () => {
    mountPlayer();
    await ready();
    fireEvent.click(screen.getByTestId("player-more-btn"));
    fireEvent.click(screen.getByRole("button", { name: t.toolbar.customize }));
    const popover = within(screen.getByTestId("toolbar-customize-popover"));
    const handle = popover.getByRole("button", { name: "Reorder Danmu" });
    press(" ", {}, handle);
    press("ArrowUp", {}, handle);
    press("Enter", {}, handle);
    expect(JSON.parse(localStorage.getItem("rex.player.toolbar.v1")!).order[0]).toBe("danmu");
    fireEvent.click(popover.getByRole("button", { name: t.labels.done }));
    size(640);
    expect(screen.queryByTestId("toolbar-item-danmu")).toBeNull();
    fireEvent.click(screen.getByTestId("player-more-btn"));
    expect(within(screen.getByTestId("player-more-menu")).getByTestId("toolbar-item-danmu")).toBeInTheDocument();
  });

  it("uses the same remembered source as the library and restores it after a fallback", async () => {
    mountPlayer();
    await ready();
    const switched = { ...movie, generation: 9 };
    stubCommand("player_switch_source", () => playbackResponse(switched, "alternate"));
    fireEvent.click(screen.getByTestId("player-panel-btn-sources"));
    const panel = within(screen.getByTestId("drawer-panel-sources"));
    fireEvent.click(panel.getByRole("switch", { name: t.sources.rememberChoice }));
    expect(localStorage.getItem("rex.source.pref.library.episode-8")).toBe("original");
    fireEvent.click(panel.getByRole("button", { name: /alternate/ }));
    await waitFor(() => expect(localStorage.getItem("rex.source.pref.library.episode-8")).toBe("alternate"));
    act(() => emitEvent("player://context-changed", { ...context, generation: 9, currentMediaSourceId: "alternate" }));
    act(() => emitEvent("player://source-fallback", { failedSourceId: "alternate", restoredSourceId: "original", reason: "playback.loadFailed" }));
    expect(localStorage.getItem("rex.source.pref.library.episode-8")).toBe("original");
  });
});

describe("subtitles, danmu, segments and autoplay", () => {
  const track = (id: number, codec: string, isImage: boolean): TrackInfo => ({
    id, codec, isImage, kind: "subtitle", isDefault: false, isExternal: false, isForced: false, sampleRate: null,
    channels: null, title: null, lang: null,
  });
  it("repairs bitmap conflicts, steps subtitle delay and attaches online subtitles to the chosen slot", async () => {
    const tracks = [track(9, "pgs", true), track(2, "vobsub", true), track(3, "srt", false)];
    const initial = { ...movie, tracks, capabilities: { ...movie.capabilities, supportsSecondarySub: true },
      selectedTracks: { ...movie.selectedTracks, primarySubtitleId: 9, secondarySubtitleId: 2 } };
    mountPlayer(initial);
    await ready();
    const online = { ...track(19, "srt", false), title: "Added SRT", isExternal: true };
    const bitmap = { ...track(20, "pgs", true), title: "Added PGS", isExternal: true };
    const withOnline = { ...initial, tracks: [...tracks, online] };
    stubCommand("player_set_tracks", ({ secondarySubtitleId }) => {
      if (secondarySubtitleId === bitmap.id) throw { code: "player.dualImageSubConflict", message: "Bitmap conflict" };
      return {
        ...(secondarySubtitleId === online.id ? withOnline : initial),
        selectedTracks: { primarySubtitleId: 9, secondarySubtitleId: secondarySubtitleId === "off" ? null : secondarySubtitleId },
      };
    });
    stubCommand("player_set_sub_delay", ({ delaySec }) => ({ ...initial, selectedTracks: { primarySubtitleId: 9, secondarySubtitleId: 3 }, subDelaySec: delaySec }));
    fireEvent.click(screen.getByTestId("player-panel-btn-subtitles"));
    expect(screen.getByTestId("dual-bitmap-subtitle-warning")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("subtitles-disable-secondary-btn"));
    await waitFor(() => expect(screen.queryByTestId("dual-bitmap-subtitle-warning")).toBeNull());
    expect(ipc("player_set_tracks")[0][1]).toEqual({ expectedGen: 8, secondarySubtitleId: "off" });
    pushSnapshot({ ...initial, selectedTracks: { ...initial.selectedTracks, primarySubtitleId: 9, secondarySubtitleId: 3 } });
    expect(screen.queryByTestId("dual-bitmap-subtitle-warning")).toBeNull();
    const drawer = within(screen.getByTestId("drawer-panel-subtitles"));
    fireEvent.click(drawer.getByRole("button", { name: "+0.1s" }));
    await waitFor(() => expect(ipc("player_set_sub_delay").at(-1)?.[1]?.delaySec).toBe(0.1));
    fireEvent.click(drawer.getByRole("button", { name: t.audio.resetDelay }));
    await waitFor(() => expect(ipc("player_set_sub_delay").at(-1)?.[1]?.delaySec).toBe(0));
    stubCommand("player_list_media_modules", () => [{ installId: "subtitle-module", widgetId: "sub", version: "1", title: "Module" }]);
    stubCommand("rexscript_list_subtitles", () => [{ candidateId: "candidate", title: "Online SRT", language: "en", isArchiveHint: false }]);
    stubCommand("rexscript_apply_subtitle", () => ({ displayName: "Online SRT", generation: 8, trackId: 19,
      snapshot: { ...withOnline, selectedTracks: { primarySubtitleId: 9, secondarySubtitleId: 3 } } }));
    fireEvent.click(drawer.getByRole("button", { name: /^Secondary/ }));
    fireEvent.click(drawer.getByRole("button", { name: t.subtitles.searchOnline }));
    fireEvent.click(await drawer.findByRole("button", { name: t.labels.search }));
    fireEvent.click(await drawer.findByRole("button", { name: /Online SRT/ }));
    await waitFor(() => expect(ipc("player_set_tracks").at(-1)?.[1]).toEqual({ expectedGen: 8, secondarySubtitleId: 19 }));
    expect(ipc("rexscript_list_subtitles").at(-1)?.[1]).toMatchObject({ request: { installId: "subtitle-module", expectedGeneration: 8 } });
    expect(ipc("rexscript_apply_subtitle").at(-1)?.[1]).toMatchObject({ request: { candidateId: "candidate", expectedGeneration: 8, selectPrimary: false } });
    const pluginTrack = await drawer.findByRole("button", { name: /^Added SRT/ });
    expect(pluginTrack.closest("section")).toHaveTextContent(t.subtitles.groupPlugin);
    expect(pluginTrack).toHaveAttribute("aria-pressed", "true");

    stubCommand("player_pick_and_add_subtitle", () => ({ trackId: 20, snapshot: {
      ...withOnline, tracks: [...withOnline.tracks, bitmap], selectedTracks: { primarySubtitleId: 9, secondarySubtitleId: 19 },
    } }));
    fireEvent.click(drawer.getByRole("button", { name: t.subtitles.importLocal }));
    await drawer.findByText(t.subtitles.dualBitmapWarning);
    expect(ipc("player_pick_and_add_subtitle").at(-1)?.[1]).toEqual({ expectedGen: 8, selectPrimary: false });
    expect(drawer.getByRole("button", { name: /Added PGS/ })).toBeDisabled();
    expect(pluginTrack).toHaveAttribute("aria-pressed", "true");
  });

  it("imports and filters local danmu and binds an online episode with the composite reference intact", async () => {
    mountPlayer();
    await ready();
    stubCommand("player_import_local_danmu", () => ({ fileName: "local.xml", totalCount: 2, truncated: false, generation: 8,
      comments: [{ p: "30,1,16777215", m: "spoiler" }, { p: "40,4,50", m: "other" }] }));
    stubCommand("player_list_media_modules", () => [{ installId: "danmu-module", widgetId: "danmu", version: "1", title: "Module" }]);
    stubCommand("rexscript_search_danmu", () => [{ animeRef: "anime-a", animeTitle: "Anime A" }]);
    stubCommand("rexscript_get_danmu_detail", () => [{ episodeRef: "__REX_DANMU_SERVER__:id:9", episodeTitle: "Matched episode" }]);
    stubCommand("rexscript_get_danmu_comments", () => ({ comments: [{ p: "0,1,0", m: "online" }] }));
    fireEvent.click(screen.getByTestId("toolbar-item-danmu"));
    const panel = within(screen.getByTestId("danmu-panel"));
    fireEvent.click(panel.getByRole("button", { name: t.danmu.importLocal }));
    await panel.findByText("local.xml · 2 comments");
    const keywords = panel.getByRole("textbox", { name: t.danmu.keywordSection });
    fireEvent.change(keywords, { target: { value: "spoiler" } });
    press("Enter", { isComposing: true }, keywords);
    expect(panel.getByText("0 filtered")).toBeInTheDocument();
    press("Enter", {}, keywords);
    expect(panel.getByText("1 filtered")).toBeInTheDocument();
    fireEvent.click(panel.getByRole("button", { name: t.danmu.searchSource }));
    fireEvent.click(await panel.findByRole("button", { name: t.labels.search }));
    fireEvent.click(await panel.findByRole("button", { name: "Anime A" }));
    fireEvent.click(await panel.findByRole("button", { name: "Matched episode" }));
    await panel.findByText("Matched episode · 1 comments");
    expect(ipc("rexscript_get_danmu_comments").at(-1)?.[1]).toMatchObject({
      request: { installId: "danmu-module", expectedGeneration: 8, episodeRef: "__REX_DANMU_SERVER__:id:9" },
    });
    fireEvent.click(panel.getByRole("button", { name: t.danmu.reload }));
    await waitFor(() => expect(ipc("rexscript_get_danmu_comments")).toHaveLength(2));
  });

  it("explains danmu DNS and access failures and clears the message after a successful retry", async () => {
    mountPlayer();
    await ready();
    stubCommand("player_list_media_modules", () => [{ installId: "module", widgetId: "danmu", version: "1", title: "Module" }]);
    stubCommand("rexscript_search_danmu", () => {
      throw { code: "rexscript.http.nonPublicDns", message: "Non-public DNS address" };
    });
    fireEvent.click(screen.getByTestId("toolbar-item-danmu"));
    const panel = within(screen.getByTestId("danmu-panel"));
    fireEvent.click(panel.getByRole("button", { name: t.danmu.searchSource }));
    const search = await panel.findByRole("button", { name: t.labels.search });
    await waitFor(() => expect(search).toBeEnabled());
    fireEvent.click(search);
    const { pluginNonPublicDns, pluginAccessDenied } = dictionaries.en.errors;
    await panel.findByText(pluginNonPublicDns);

    stubCommand("rexscript_search_danmu", () => {
      throw { code: "rexscript.http.status", message: "HTTP 403", details: { statusCode: 403 } };
    });
    fireEvent.click(search);
    const accessDenied = fmt(pluginAccessDenied, { code: 403 });
    await panel.findByText(accessDenied);
    expect(panel.queryByText(pluginNonPublicDns)).not.toBeInTheDocument();

    stubCommand("rexscript_search_danmu", () => [{ animeRef: "anime", animeTitle: "Anime" }]);
    fireEvent.click(search);
    await panel.findByRole("button", { name: "Anime" });
    expect(panel.queryByText(accessDenied)).not.toBeInTheDocument();
  });

  it("discards legacy stored danmu handles and never reloads an online handle across generations", async () => {
    const key = `rex.player.danmu.v1.${context.mediaKey}`;
    localStorage.setItem(key, JSON.stringify({ installId: "module", episodeRef: "legacy", title: "Old episode" }));
    mountPlayer();
    await ready();
    expect(localStorage.getItem(key)).toBeNull();
    expect(ipc("rexscript_get_danmu_comments")).toHaveLength(0);
    const panel = await chooseDanmuEpisode();
    await panel.findByText("Online episode · 1 comments");
    expect(localStorage.getItem(key)).toBeNull();
    act(() => emitEvent("player://context-changed", { ...context, generation: 9 }));
    pushSnapshot({ ...movie, generation: 9 });
    await act(async () => {});
    const current = within(screen.getByTestId("danmu-panel"));
    expect(current.getByText(t.danmu.unbound)).toBeInTheDocument();
    expect(current.getByRole("button", { name: t.danmu.reload })).toBeDisabled();
    expect(ipc("rexscript_get_danmu_comments")).toHaveLength(1);
  });

  it("clears an expired danmu binding and lets the user search for a replacement", async () => {
    mountPlayer();
    await ready();
    const panel = await chooseDanmuEpisode();
    await panel.findByText("Online episode · 1 comments");
    stubCommand("rexscript_get_danmu_comments", () => { throw { code: "rexscript.danmu.expiredCandidate", message: "Stale UUID" }; });
    fireEvent.click(panel.getByRole("button", { name: t.danmu.reload }));
    expect(await panel.findByText(t.danmu.expiredBinding)).toBeInTheDocument();
    expect(panel.getByText(t.danmu.unbound)).toBeInTheDocument();
    expect(panel.getByRole("button", { name: t.danmu.reload })).toBeDisabled();
    expect(panel.queryByText("Stale UUID")).toBeNull();
    expect(panel.queryByRole("button", { name: "Online episode" })).toBeNull();

    stubCommand("rexscript_search_danmu", () => [{ animeRef: "new-anime", animeTitle: "Replacement anime", episodes: [{ episodeRef: "fresh", episodeTitle: "New episode" }] }]);
    stubCommand("rexscript_get_danmu_comments", () => ({ comments: [{ p: "0,1,0", m: "fresh" }] }));
    fireEvent.click(panel.getByRole("button", { name: t.labels.search }));
    fireEvent.click(await panel.findByRole("button", { name: "Replacement anime" }));
    fireEvent.click(panel.getByRole("button", { name: "New episode" }));
    await panel.findByText("New episode · 1 comments");
    expect(panel.queryByText(t.danmu.expiredBinding)).toBeNull();
  });

  async function chooseDanmuEpisode() {
    stubCommand("player_list_media_modules", () => [{ installId: "module", widgetId: "danmu", version: "1", title: "Module" }]);
    stubCommand("rexscript_search_danmu", () => [{ animeRef: "anime", animeTitle: "Anime", episodes: [{ episodeRef: "only-generation-8", episodeTitle: "Online episode" }] }]);
    stubCommand("rexscript_get_danmu_comments", () => ({ comments: [{ p: "0,1,0", m: "online" }] }));
    fireEvent.click(screen.getByTestId("toolbar-item-danmu"));
    const panel = within(screen.getByTestId("danmu-panel"));
    fireEvent.click(panel.getByRole("button", { name: t.danmu.searchSource }));
    fireEvent.click(await panel.findByRole("button", { name: t.labels.search }));
    fireEvent.click(await panel.findByRole("button", { name: "Anime" }));
    fireEvent.click(panel.getByRole("button", { name: "Online episode" }));
    return panel;
  }

  it("keeps an unchanged skip anchor and steps from-end edits in timeline order", async () => {
    mountPlayer(movie, { ...context, seasonId: null, seasonNumber: 0 });
    await ready();
    fireEvent.click(screen.getByTestId("toolbar-item-skip"));
    const editor = within(screen.getByTestId("skip-editor"));
    const start = editor.getByRole("spinbutton", { name: t.skip.startLabel });
    const end = editor.getByRole("spinbutton", { name: t.skip.endLabel });
    fireEvent.change(start, { target: { value: "30.21" } });
    fireEvent.change(end, { target: { value: "90.29" } });
    const anchor = editor.getByRole("combobox", { name: `${t.skip.startLabel} / ${t.skip.endLabel}` });
    fireEvent.click(anchor);
    fireEvent.click(screen.getByRole("option", { name: t.labels.absolute }));
    expect(start).toHaveValue(30.21);
    expect(end).toHaveValue(90.29);

    fireEvent.click(anchor);
    fireEvent.click(screen.getByRole("option", { name: t.labels.fromEnd }));
    expect(start).toHaveAccessibleName(`${t.skip.startLabel} (${t.skip.secondsFromEnd})`);
    expect(end).toHaveAccessibleName(`${t.skip.endLabel} (${t.skip.secondsFromEnd})`);
    expect(start).toHaveValue(169.79);
    expect(end).toHaveValue(109.71);
    fireEvent.click(editor.getByRole("button", { name: `${t.skip.startLabel} +1s` }));
    fireEvent.click(editor.getByRole("button", { name: `${t.skip.endLabel} −1s` }));
    expect(start).toHaveValue(168.79);
    expect(end).toHaveValue(110.71);

    fireEvent.click(editor.getByRole("combobox", { name: t.labels.scope }));
    const season = screen.getByRole("option", { name: t.labels.seasonScope });
    expect(season).toBeEnabled();
    fireEvent.click(season);
    stubCommand("player_skip_upsert_manual", () => ({ segments: [], manualRecords: [] }));
    const saveMarker = editor.getByRole("button", { name: t.skip.saveMarker });
    await waitFor(() => expect(saveMarker).toBeEnabled());
    fireEvent.click(saveMarker);
    await waitFor(() => expect(ipc("player_skip_upsert_manual").at(-1)?.[1]).toMatchObject({
      startSec: 110.71, endSec: 168.79, scope: "season", anchor: "fromEnd",
    }));
  });

  it("marks, saves, seeks to, and removes only manual segments", async () => {
    const external = { id: "external", kind: "credits", start: 180, end: 195, source: "emby" };
    const initial = { ...movie, segments: [external] };
    mountPlayer(initial);
    await ready();
    stubCommand("player_skip_upsert_manual", ({ startSec, endSec, kind }) => ({
      segments: [external, { id: "marker", start: startSec, end: endSec, kind, source: "manual" }],
      manualRecords: [{ id: "marker", startSec, endSec, kind, scope: "episode", anchor: "absolute", title: null }],
    }));
    stubCommand("player_skip_delete_manual", () => ({ segments: [external], manualRecords: [] }));
    fireEvent.click(screen.getByTestId("toolbar-item-skip"));
    const editor = within(screen.getByTestId("skip-editor"));
    await act(async () => {});
    fireEvent.click(editor.getByTestId("skip-mark-start"));
    pushSnapshot({ ...initial, position: 40 });
    fireEvent.click(editor.getByTestId("skip-mark-end"));
    fireEvent.click(editor.getByRole("button", { name: t.skip.kind.intro }));
    fireEvent.click(editor.getByRole("button", { name: t.skip.saveMarker }));
    await waitFor(() => expect(screen.getByTestId("timeline-segment-marker")).toBeInTheDocument());
    expect(screen.getByText(t.skip.savedToast)).toBeInTheDocument();
    expect(ipc("player_skip_upsert_manual").at(-1)?.[1]).toMatchObject({ expectedGen: 8, startSec: 30, endSec: 40, kind: "intro" });
    expect(editor.getAllByRole("button", { name: t.labels.delete })).toHaveLength(1);
    expect(editor.getByText(t.skip.sourceManual, { selector: "span" })).toBeInTheDocument();
    fireEvent.click(editor.getAllByRole("button", { name: t.skip.jumpToStart })[0]);
    expect(ipc("player_seek").at(-1)?.[1]).toEqual({ position: 30, gen: 8 });
    fireEvent.click(editor.getByRole("button", { name: t.labels.delete }));
    await waitFor(() => expect(screen.queryByTestId("timeline-segment-marker")).toBeNull());
    expect(screen.getByText(t.skip.deletedToast)).toBeInTheDocument();
    expect(ipc("player_skip_delete_manual").at(-1)?.[1]).toEqual({ segmentId: "marker", expectedGen: 8 });
  });

  it("cancels a timed skip to manual, then supports undo without auto-jumping again", async () => {
    vi.useFakeTimers();
    const intro = { id: "intro", kind: "intro", start: 25, end: 60, source: "emby" };
    const initial = { ...movie, segments: [intro] };
    applySetting("player.skipIntroMode", "auto");
    mountPlayer(initial);
    await ready();
    expect(screen.getByTestId("skip-overlay-countdown")).toHaveTextContent("3s");
    fireEvent.click(within(screen.getByTestId("skip-overlay-countdown")).getByText(t.labels.cancel));
    expect(screen.getByTestId("skip-overlay-manual")).toBeInTheDocument();
    clock(3000);
    expect(ipc("player_seek")).toHaveLength(0);
    fireEvent.click(within(screen.getByTestId("skip-overlay-manual")).getByRole("button"));
    await act(async () => {});
    expect(ipc("player_seek").at(-1)?.[1]?.position).toBe(60);
    applySetting("player.skipAutoNotice", "after");
    act(() => emitEvent("player://context-changed", { ...context, generation: 9 }));
    pushSnapshot({ ...initial, generation: 9 });
    await act(async () => {});
    expect(screen.getByTestId("skip-overlay-undo")).toBeInTheDocument();
    expect(ipc("player_seek").at(-1)?.[1]?.position).toBe(60);
    fireEvent.click(within(screen.getByTestId("skip-overlay-undo")).getByRole("button", { name: t.skip.undoJump }));
    await act(async () => {});
    expect(ipc("player_seek").at(-1)?.[1]?.position).toBe(30);
    clock(4100);
    expect(ipc("player_seek")).toHaveLength(3);
  });

  it("autoplays the next episode after five seconds and cancels on a preview drag", async () => {
    vi.useFakeTimers();
    mountPlayer();
    await ready();
    pushSnapshot({ ...movie, phase: "ended", position: 200 });
    expect(screen.getByTestId("player-autoplay-next")).toHaveTextContent("5s");
    clock(4999);
    expect(ipc("player_switch_episode")).toHaveLength(0);
    clock(1);
    await act(async () => {});
    expect(ipc("player_switch_episode").at(-1)?.[1]).toEqual({ expectedGen: 8, direction: "next", autoPlay: true });
    act(() => emitEvent("player://context-changed", { ...context, generation: 9 }));
    pushSnapshot({ ...movie, generation: 9, phase: "ended", position: 200 });
    expect(screen.getByTestId("player-autoplay-next")).toBeInTheDocument();
    fireEvent.pointerDown(screen.getByTestId("player-timeline"), { button: 0, clientX: 32 });
    clock(5000);
    expect(screen.queryByTestId("player-autoplay-next")).toBeNull();
    expect(ipc("player_switch_episode")).toHaveLength(1);
  });
});

describe("saving player preferences", () => {
  it("commits up to 16 changes in order and retries only the remaining batch after a failure", async () => {
    enableTauri("player");
    const edits: [PlayerWritableSettingKey, unknown][] = [
      ["player.showRemainingTime", true], ["controls.defaultRate", 1.25], ["video.aspectMode", "fill"],
      ["subtitle.fontSize", 42], ["subtitle.color", "#FF0000"], ["subtitle.strokeWidth", 2],
      ["subtitle.bgOpacity", 0.7], ["subtitle.positionY", 82], ["subtitle.imageScale", 1.2],
      ["subtitle.useEmbeddedStyle", false], ["subtitle.hdrSubtitlePeakNits", 300], ["danmu.enabled", false],
      ["danmu.opacity", 0.7], ["danmu.maxLines", 10], ["danmu.lineSpacing", 4], ["danmu.allowTop", false],
      ["danmu.allowBottom", false], ["danmu.keywordFilters", ["spoiler"]],
    ];
    let batches = 0;
    stubCommand("player_update_preferences", (args) => {
      const items = args.items as PlayerPreferenceRequest[];
      if (items.length > 16 || ++batches === 2) throw new Error("Batch rejected");
      return items.map(({ key, value, expectedRev }) => ({ key, value, rev: (expectedRev ?? 0) + 1, modifiedAt: 0 }));
    });
    const { result } = renderHook(() => usePlayerPreferences(useAppStore((state) => state.settingsMap), "8", String, "off"));
    act(() => { for (const [key, value] of edits) result.current.change(key, value); });
    await act(async () => { await result.current.save(); });
    expect(result.current.error).toContain("Batch rejected");
    expect(Object.keys(result.current.values)).toEqual(edits.slice(16).map(([key]) => key));
    await act(async () => { await result.current.save(); });
    const keys = ipc("player_update_preferences").map(([, args]) => (args?.items as PlayerPreferenceRequest[]).map(({ key }) => key));
    const expected = edits.map(([key]) => key);
    expect(keys).toEqual([expected.slice(0, 16), expected.slice(16), expected.slice(16)]);
    expect(result.current.dirty).toBe(false);
    expect(result.current.saved).toBe(true);
  });

  it("shows the active enhancement and removes a rejected preset from pending defaults", async () => {
    const initial: PlayerSnapshot = { ...movie, capabilities: {
      ...movie.capabilities, supportsGpuShaders: true, availableEnhancements: ["off", "cas", "anime4k_fast"],
    } };
    mountPlayer(initial);
    await ready();
    fireEvent.click(screen.getByTestId("player-panel-btn-sources"));
    fireEvent.click(screen.getByTestId("drawer-tab-infoTuning"));
    const info = within(screen.getByTestId("drawer-panel-infoTuning"));
    stubCommand("player_set_video_tuning", () => ({ ...initial, videoEnhancement: "anime4k_fast", activeVideoEnhancement: "anime4k_fast" }));
    const enhancement = info.getByRole("combobox", { name: t.labels.enhancement });
    fireEvent.click(enhancement);
    fireEvent.click(screen.getByRole("option", { name: t.labels.anime4k_fast }));
    await waitFor(() => expect(enhancement).toHaveTextContent(t.labels.anime4k_fast));
    expect(screen.getByTestId("drawer-save-default-bar")).toBeInTheDocument();
    pushSnapshot({ ...initial, rejectedVideoEnhancement: "anime4k_fast", capabilities: { ...initial.capabilities, availableEnhancements: ["off", "cas"] } });
    expect(info.getByText(t.infoTuning.enhancementFallback)).toBeInTheDocument();
    expect(enhancement).toHaveTextContent(t.labels.off);
    expect(screen.queryByTestId("drawer-save-default-bar")).toBeNull();
    expect(ipc("player_update_preference")).toHaveLength(0);
  });
});
