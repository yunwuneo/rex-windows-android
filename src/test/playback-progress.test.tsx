import { act, renderHook, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { usePhase1EventBridge } from "@/data/eventBridge";
import { qk } from "@/data/keys";
import { queryClient } from "@/data/queryClient";
import { formatWatchedPosition, hasKnownProgressPercent } from "@/lib/format";
import { HistoryPage } from "@/pages/main/HistoryPage";
import { MyPage } from "@/pages/main/MyPage";
import { useAppStore } from "@/stores/appStore";
import type { HistoryEntryDto, ItemDto, ItemListDto, TicksStr } from "@/types/phase1";
import { catalog, itemList, movie } from "./fixtures";
import { renderWithQueries, resetStores } from "./render";
import { emitEvent, enableTauri, listenMock, stubCommand } from "./tauriMock";

const positionTicks = "7540000000" as TicksStr; // 12:34
const totalTicks = "18850000000" as TicksStr; // 40% watched

beforeEach(resetStores);

describe("playback progress formatting", () => {
  it("recognizes positive duration or a finite server percentage", () => {
    expect(hasKnownProgressPercent(positionTicks, totalTicks)).toBe(true);
    expect(hasKnownProgressPercent(positionTicks, null, 0)).toBe(true);
    expect(hasKnownProgressPercent(positionTicks, undefined, 40)).toBe(true);
    expect(hasKnownProgressPercent(positionTicks, null)).toBe(false);
    expect(hasKnownProgressPercent(positionTicks, "0", NaN)).toBe(false);
    expect(hasKnownProgressPercent(positionTicks, "-5", Infinity)).toBe(false);
    expect(hasKnownProgressPercent(positionTicks, null, -5)).toBe(false);
  });

  it("formats a positive position as localized elapsed time", () => {
    expect(formatWatchedPosition(positionTicks, "zh-Hans")).toBe("看到 12:34");
    expect(formatWatchedPosition("36710000000", "en")).toBe("At 1:01:11");
    expect(formatWatchedPosition("0", "en")).toBe("");
    expect(formatWatchedPosition("-1", "zh-Hans")).toBe("");
    expect(formatWatchedPosition(undefined, "en")).toBe("");
  });
});

describe("watch history progress", () => {
  const entries: HistoryEntryDto[] = [
    {
      id: "unknown",
      itemId: "film",
      name: "Unknown duration",
      playbackPositionTicks: positionTicks,
      startedAt: "2026-01-01T12:00:00Z",
      completed: false,
    },
    {
      id: "known",
      itemId: "other-film",
      name: "Known duration",
      playbackPositionTicks: positionTicks,
      runTimeTicks: totalTicks,
      startedAt: "2026-01-01T12:30:00Z",
      completed: false,
    },
    {
      id: "done-unknown",
      itemId: "done-film",
      name: "Completed unknown",
      playbackPositionTicks: "0" as TicksStr,
      startedAt: "2026-01-01T13:00:00Z",
      completed: true,
    },
  ];
  const getScrollTop = () => 0;

  it.each([
    ["My Page", <MyPage getScrollTop={getScrollTop} />],
    ["History Page", <HistoryPage getScrollTop={getScrollTop} />],
  ])("shows elapsed time and interpolates the known percentage on %s", async (_, page) => {
    enableTauri();
    useAppStore.setState({ locale: "zh-Hans" });
    stubCommand("drivemby_catalog_list", () => [catalog]);
    stubCommand("rexscript_list_modules", () => []);
    stubCommand("drivemby_get_resume", () => itemList());
    stubCommand("drivemby_get_next_up", () => itemList());
    stubCommand("drivemby_get_watchlist", () => itemList());
    stubCommand("drivemby_get_items", () => itemList());
    stubCommand("drivemby_get_playback_history", () => ({
      items: entries,
      totalRecordCount: entries.length,
    }));

    renderWithQueries(page);
    const unknown = await screen.findByRole("button", { name: /Unknown duration/ });
    const known = screen.getByRole("button", { name: /Known duration/ });
    const completed = screen.getByRole("button", { name: /Completed unknown/ });
    expect(unknown).toHaveTextContent("看到 12:34");
    expect(known).toHaveTextContent("观看 40%");
    expect(completed).toHaveTextContent("已看完");
    expect(screen.queryByText(/\{p\}/)).not.toBeInTheDocument();
    const bar = '[class~="transition-[width]"]';
    expect(unknown.querySelector(bar)).toBeNull();
    expect(known.querySelector(bar)).toHaveStyle({ width: "40%" });
    expect(completed.querySelector(bar)).toHaveStyle({ width: "100%" });
  });
});

it("backfills cached item durations when playback ends and preserves known durations", async () => {
  enableTauri();
  const item = movie();
  const other = movie("Unknown duration", {
    id: "unknown",
    userData: {
      isFavorite: false,
      isWatchlisted: false,
      played: false,
      playbackPositionTicks: "10000000" as TicksStr,
      playCount: 0,
      playedPercentage: 25,
    },
  });
  const rewound = movie("Rewound", {
    id: "rewound",
    runTimeTicks: totalTicks,
    userData: {
      isFavorite: false,
      isWatchlisted: false,
      played: false,
      playbackPositionTicks: positionTicks,
      playCount: 0,
      playedPercentage: 40,
    },
  });
  const detailKey = qk.item(catalog.id, item.id);
  const resumeKey = qk.resume(catalog.id);
  const latestKey = qk.latest(catalog.id);
  const rewoundKey = qk.item(catalog.id, rewound.id);
  const historyKey = qk.history(catalog.id, "");
  const existingRuntime = "37700000000" as TicksStr;
  queryClient.setQueryData(detailKey, item);
  queryClient.setQueryData(resumeKey, itemList({ ...item, runTimeTicks: existingRuntime }));
  queryClient.setQueryData(latestKey, [other]);
  queryClient.setQueryData(rewoundKey, rewound);
  queryClient.setQueryData(historyKey, {
    pages: [{ items: [{ id: item.id, itemId: item.id, name: item.name, playbackPositionTicks: "0", completed: false }], totalRecordCount: 1 }],
    pageParams: [undefined],
  });
  const { unmount } = renderHook(() => usePhase1EventBridge("main"));
  try {
    await waitFor(() => expect(listenMock).toHaveBeenCalledWith(
      "playback://session-ended",
      expect.any(Function),
    ));
    const ended = {
      catalogId: catalog.id,
      sessionUuid: "session",
      positionTicks,
      completed: false,
      reason: "stop",
    };
    act(() => {
      emitEvent("playback://session-ended", { ...ended, itemId: item.id, runtimeTicks: totalTicks });
      emitEvent("playback://session-ended", { ...ended, itemId: other.id });
      emitEvent("playback://session-ended", { ...ended, itemId: rewound.id, positionTicks: "0" as TicksStr });
    });
    expect(queryClient.getQueryData(detailKey)).toMatchObject({
      runTimeTicks: totalTicks,
      userData: { playbackPositionTicks: positionTicks, playedPercentage: 40 },
    });
    expect(queryClient.getQueryData<ItemListDto>(resumeKey)?.items[0]).toMatchObject({
      runTimeTicks: existingRuntime,
      userData: { playedPercentage: 20 },
    });
    const [unknown] = queryClient.getQueryData<ItemDto[]>(latestKey) ?? [];
    expect(unknown?.userData?.playbackPositionTicks).toBe(positionTicks);
    expect(unknown?.userData?.playedPercentage).toBeUndefined();
    expect(queryClient.getQueryData(rewoundKey)).toMatchObject({
      runTimeTicks: totalTicks,
      userData: { playbackPositionTicks: "0", playedPercentage: 0 },
    });
    const historyData = queryClient.getQueryData<{ pages: Array<{ items: Array<Record<string, unknown>> }> }>(historyKey);
    expect(historyData?.pages[0].items[0]).not.toHaveProperty("userData");
  } finally {
    unmount();
    queryClient.clear();
  }
});
