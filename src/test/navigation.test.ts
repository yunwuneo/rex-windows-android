import { beforeEach, describe, expect, it } from "vitest";
import {
  buildSidebarConfigPayload, isSidebarItemVisible, moveVisibleSidebarItem, normalizeSidebarItems,
} from "@/stores/environmentStore";
import { parsePersistedRoute, serializeRouteForPersistence, useNavStore } from "@/stores/navStore";
import { movie } from "./fixtures";

beforeEach(() => useNavStore.setState(useNavStore.getInitialState(), true));

describe("environment navigation", () => {
  it("preserves each environment's independent stack, index, scroll and focus", () => {
    const nav = () => useNavStore.getState();
    nav().navigateRoot("libraries");
    nav().push({ name: "detail", catalogId: "library", itemId: "film" }, { scrollTop: 280, focusKey: "item:film" });
    nav().switchEnvironment("other", { currentScrollTop: 56, restoreLastTab: true, lastRouteJson: '{"name":"calendar"}' });
    expect(nav().currentFrame().route).toEqual({ name: "calendar" });
    expect(nav().canGoBack()).toBe(false);
    nav().push({ name: "person", personId: "p" });
    nav().switchEnvironment("env-default");
    expect(nav().currentFrame()).toMatchObject({ route: { name: "detail" }, scrollTop: 56 });
    expect(nav().goBack()).toBe(true);
    expect(nav().currentFrame()).toMatchObject({ route: { name: "libraries" }, scrollTop: 280, focusKey: "item:film" });
    expect(nav().goForward()).toBe(true);
    nav().switchEnvironment("other");
    expect(nav().currentFrame().route).toEqual({ name: "person", personId: "p" });
  });

  it.each(["", "}", "null", "[]", '{"name":"unknown"}', '{"name":"detail","itemId":"film"}', '{"name":"person","personId":42}'])(
    "falls back to Home for invalid lastRouteJson %s",
    (raw) => expect(parsePersistedRoute(raw)).toEqual({ name: "home" }),
  );

  it("omits seed DTOs from persistence and can disable last-route restore", () => {
    const route = { name: "detail", catalogId: "library", itemId: "film" } as const;
    expect(JSON.parse(serializeRouteForPersistence({ ...route, seedItem: movie() }))).toEqual(route);
    const nav = useNavStore.getState();
    nav.switchEnvironment("other", { restoreLastTab: false, lastRouteJson: '{"name":"calendar"}' });
    expect(useNavStore.getState().currentFrame().route).toEqual({ name: "home" });
  });
});

describe("sidebar visibility", () => {
  it("retains a hidden row's index when visible rows move and config is reloaded", () => {
    const items = normalizeSidebarItems({ hiddenIds: ["calendar"] });
    const originalIndex = items.findIndex((item) => item.id === "calendar");
    const moved = moveVisibleSidebarItem(items, ["watching", "watchlist", "favorites"], "watching", 1);
    const persisted = buildSidebarConfigPayload(undefined, moved, true);
    const restored = normalizeSidebarItems(persisted);
    expect(persisted.collapsed).toBe(true);
    expect(restored[originalIndex]).toMatchObject({ id: "calendar", visibilityMode: "hide" });
    expect(restored[originalIndex - 1].id).toBe("watchlist");
    expect(restored[originalIndex + 1].id).toBe("watching");
  });

  it("automatically shows subscriptions and downloads only when relevant or explicitly shown", () => {
    const items = normalizeSidebarItems();
    const subscriptions = items.find(({ id }) => id === "subscription")!;
    const downloads = items.find(({ id }) => id === "download")!;
    const empty = { hasSelfHostedSub: false, subscriptionCount: 0, downloadCount: 0 };
    expect(isSidebarItemVisible(subscriptions, empty)).toBe(false);
    expect(isSidebarItemVisible(downloads, empty)).toBe(false);
    expect(isSidebarItemVisible(subscriptions, { ...empty, hasSelfHostedSub: true })).toBe(true);
    expect(isSidebarItemVisible(subscriptions, { ...empty, subscriptionCount: 1 })).toBe(true);
    expect(isSidebarItemVisible(downloads, { ...empty, downloadCount: 1 })).toBe(true);
    expect(isSidebarItemVisible(downloads, { ...empty, downloadSetting: "show" })).toBe(true);
    expect(isSidebarItemVisible(subscriptions, { ...empty, hasSelfHostedSub: true, subscriptionSetting: "hide" })).toBe(false);
  });
});
