import { create } from "zustand";
import { environmentSaveRoute, isTauriRuntime } from "@/lib/tauri";
import type { ItemDto } from "@/types/phase1";
import type { BoardSectionConfig, RawFilesRootKind, RexScriptDetailItem } from "@/types/phase4";

export type RootRouteName =
  | "home"
  | "discover"
  | "search"
  | "watching"
  | "calendar"
  | "watchlist"
  | "favorites"
  | "subscription"
  | "download"
  | "libraries"
  | "my";

export const ROOT_ROUTE_NAMES: readonly RootRouteName[] = [
  "home",
  "discover",
  "search",
  "watching",
  "calendar",
  "watchlist",
  "favorites",
  "subscription",
  "download",
  "libraries",
  "my",
] as const;

const ROOT_ROUTE_SET = new Set<string>(ROOT_ROUTE_NAMES);

export type BrowseKind = "movies" | "tvshows" | "boxsets" | "all";

export type RouteEntry =
  | { name: "home" }
  | { name: "discover" }
  | { name: "search" }
  | { name: "watching" }
  | { name: "calendar" }
  | { name: "watchlist" }
  | { name: "favorites" }
  | { name: "subscription" }
  | { name: "download" }
  | { name: "history"; catalogId?: string }
  | { name: "libraries" }
  | { name: "my" }
  | { name: "moduleBrowser" }
  | { name: "moduleDetail"; installId?: string; widgetId: string }
  | {
      name: "person";
      personId: string;
      nameLabel?: string;
      /** Display name of the person (spec §6.2). */
      personName?: string;
      catalogId?: string;
      installId?: string;
      roleHint?: string;
      avatarUrl?: string;
    }
  | {
      name: "rawFiles";
      rootKind: RawFilesRootKind;
      rootId: string;
      sourceName: string;
      relSegments: string[];
    }
  | {
      name: "sectionAll";
      title: string;
      section: BoardSectionConfig;
    }
  | {
      name: "libraryBrowse";
      catalogId: string;
      viewId?: string;
      viewName?: string;
      kind: BrowseKind;
      boxSetId?: string;
      boxSetName?: string;
      sortBy?: string;
      sortOrder?: "Ascending" | "Descending";
    }
  | {
      name: "detail";
      itemId: string;
      seasonId?: string;
      seedItem?: ItemDto;
    } & (
      | { catalogId: string; rexscriptItem?: undefined }
      | { catalogId?: string; rexscriptItem: RexScriptDetailItem }
    );

export interface StackFrame {
  id: string;
  route: RouteEntry;
  scrollTop: number;
  focusKey?: string;
  viewState?: Record<string, unknown>;
}

export interface EnvNavBucket {
  stack: StackFrame[];
  index: number;
}

const MAX_PERSISTED_ROUTE_BYTES = 4096;

/**
 * Strip transient fields (`seedItem`, large section configs) before persisting
 * a route snapshot into `environments.last_route_json` (≤ 4 KiB guard, §4.2).
 */
export function serializeRouteForPersistence(route: RouteEntry): string {
  let clean: Record<string, unknown>;
  switch (route.name) {
    case "detail":
      if (route.rexscriptItem) {
        clean = { name: "discover" };
        break;
      }
      clean = {
        name: "detail",
        catalogId: route.catalogId,
        itemId: route.itemId,
        ...(route.seasonId ? { seasonId: route.seasonId } : {}),
      };
      break;
    case "sectionAll":
      // SectionAll holds a dynamic section config; persist home root instead
      clean = { name: "home" };
      break;
    default:
      clean = { ...route };
      break;
  }

  try {
    const json = JSON.stringify(clean);
    if (json.length <= MAX_PERSISTED_ROUTE_BYTES) {
      return json;
    }
  } catch {
    // fallback below
  }
  return '{"name":"home"}';
}

/**
 * Defensive parser for `environments.last_route_json` (§4.2).
 * Rejects malformed JSON, unknown route names, or missing required fields,
 * always falling back safely to `{ name: "home" }`.
 */
export function parsePersistedRoute(raw: string | unknown): RouteEntry {
  let obj: Record<string, unknown> | null = null;
  if (typeof raw === "string") {
    if (!raw.trim() || raw.length > MAX_PERSISTED_ROUTE_BYTES) {
      return { name: "home" };
    }
    try {
      const parsed = JSON.parse(raw) as unknown;
      if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
        obj = parsed as Record<string, unknown>;
      }
    } catch {
      return { name: "home" };
    }
  } else if (raw && typeof raw === "object" && !Array.isArray(raw)) {
    obj = raw as Record<string, unknown>;
  }

  if (!obj || typeof obj.name !== "string") {
    return { name: "home" };
  }

  const name = obj.name;
  if (ROOT_ROUTE_SET.has(name)) {
    return { name: name as RootRouteName };
  }

  switch (name) {
    case "history":
      return {
        name: "history",
        catalogId:
          typeof obj.catalogId === "string" ? obj.catalogId : undefined,
      };
    case "moduleBrowser":
      return { name: "moduleBrowser" };
    case "moduleDetail":
      if (typeof obj.widgetId === "string" && obj.widgetId.trim()) {
        return {
          name: "moduleDetail",
          widgetId: obj.widgetId,
          installId:
            typeof obj.installId === "string" ? obj.installId : undefined,
        };
      }
      return { name: "discover" };
    case "person":
      if (typeof obj.personId === "string" && obj.personId.trim()) {
        return {
          name: "person",
          personId: obj.personId,
          personName:
            typeof obj.personName === "string" ? obj.personName : undefined,
          catalogId:
            typeof obj.catalogId === "string" ? obj.catalogId : undefined,
          installId:
            typeof obj.installId === "string" ? obj.installId : undefined,
          roleHint:
            typeof obj.roleHint === "string" ? obj.roleHint : undefined,
          avatarUrl:
            typeof obj.avatarUrl === "string" ? obj.avatarUrl : undefined,
        };
      }
      return { name: "home" };
    case "rawFiles":
      if (
        (obj.rootKind === "smb_share" || obj.rootKind === "local_folder") &&
        typeof obj.rootId === "string" &&
        obj.rootId.trim() &&
        typeof obj.sourceName === "string"
      ) {
        const segs = Array.isArray(obj.relSegments)
          ? obj.relSegments.filter((s): s is string => typeof s === "string")
          : [];
        return {
          name: "rawFiles",
          rootKind: obj.rootKind,
          rootId: obj.rootId,
          sourceName: obj.sourceName,
          relSegments: segs,
        };
      }
      return { name: "libraries" };
    case "libraryBrowse":
      if (
        typeof obj.catalogId === "string" &&
        obj.catalogId.trim() &&
        (obj.kind === "movies" ||
          obj.kind === "tvshows" ||
          obj.kind === "boxsets" ||
          obj.kind === "all")
      ) {
        return {
          name: "libraryBrowse",
          catalogId: obj.catalogId,
          kind: obj.kind,
          viewId: typeof obj.viewId === "string" ? obj.viewId : undefined,
          viewName: typeof obj.viewName === "string" ? obj.viewName : undefined,
          boxSetId: typeof obj.boxSetId === "string" ? obj.boxSetId : undefined,
          boxSetName:
            typeof obj.boxSetName === "string" ? obj.boxSetName : undefined,
          sortBy: typeof obj.sortBy === "string" ? obj.sortBy : undefined,
          sortOrder:
            obj.sortOrder === "Ascending" || obj.sortOrder === "Descending"
              ? obj.sortOrder
              : undefined,
        };
      }
      return { name: "libraries" };
    case "detail":
      if (
        typeof obj.catalogId === "string" &&
        obj.catalogId.trim() &&
        !obj.catalogId.startsWith("rexscript:") &&
        typeof obj.itemId === "string" &&
        obj.itemId.trim()
      ) {
        return {
          name: "detail",
          catalogId: obj.catalogId,
          itemId: obj.itemId,
          seasonId: typeof obj.seasonId === "string" ? obj.seasonId : undefined,
        };
      }
      return { name: "home" };
    default:
      return { name: "home" };
  }
}

interface NavState {
  activeEnvId: string;
  stacksByEnv: Record<string, EnvNavBucket>;
  /** Mirror of active environment's stack for backwards compatibility */
  stack: StackFrame[];
  /** Mirror of active environment's index for backwards compatibility */
  index: number;

  /** Reset navigation stack to a sidebar root route inside the active environment. */
  navigateRoot: (name: RootRouteName) => void;
  /** Push a sub-route onto the active environment's stack, capturing current scroll & focus. */
  push: (
    route: RouteEntry,
    leaveState?: {
      scrollTop?: number;
      focusKey?: string;
      viewState?: Record<string, unknown>;
    },
  ) => void;
  /** Replace current frame route without growing the history stack. */
  replaceCurrent: (
    route: RouteEntry,
    viewState?: Record<string, unknown>,
  ) => void;
  /** Update current frame's transient view state (filters, search, season). */
  patchCurrentViewState: (patch: Record<string, unknown>) => void;
  goBack: (currentScrollTop?: number) => boolean;
  goForward: (currentScrollTop?: number) => boolean;
  canGoBack: () => boolean;
  canGoForward: () => boolean;
  currentFrame: () => StackFrame;
  rootRouteName: () => RootRouteName;

  /** Switch navigation bucket to another Viewing Environment (§4.2). */
  switchEnvironment: (
    nextEnvId: string,
    options?: {
      currentScrollTop?: number;
      lastRouteJson?: string | null;
      restoreLastTab?: boolean;
    },
  ) => void;
  /** Remove bucket when an environment is deleted. */
  dropEnvironmentBucket: (envId: string) => void;
}

let frameSeq = 1;
const makeFrame = (route: RouteEntry): StackFrame => ({
  id: `f-${frameSeq++}`,
  route,
  scrollTop: 0,
});

const INITIAL_ENV_ID = "env-default";
const initialFrame = makeFrame({ name: "home" });
const initialBucket: EnvNavBucket = { stack: [initialFrame], index: 0 };

function persistActiveRoute(envId: string, route: RouteEntry): void {
  if (!isTauriRuntime()) return;
  const serialized = serializeRouteForPersistence(route);
  void environmentSaveRoute(envId, serialized).catch(() => {
    // non-fatal persistence failure
  });
}

export const useNavStore = create<NavState>((set, get) => ({
  activeEnvId: INITIAL_ENV_ID,
  stacksByEnv: { [INITIAL_ENV_ID]: initialBucket },
  stack: initialBucket.stack,
  index: initialBucket.index,

  navigateRoot: (name) => {
    const { activeEnvId, stacksByEnv } = get();
    const cur = get().currentFrame();
    if (cur.route.name === name && get().index === 0) return;

    const nextRoute: RouteEntry = { name };
    const nextBucket: EnvNavBucket = {
      stack: [makeFrame(nextRoute)],
      index: 0,
    };
    set({
      stacksByEnv: { ...stacksByEnv, [activeEnvId]: nextBucket },
      stack: nextBucket.stack,
      index: nextBucket.index,
    });
    persistActiveRoute(activeEnvId, nextRoute);
  },

  push: (route, leaveState) => {
    const { activeEnvId, stacksByEnv, stack, index } = get();
    const updated = stack.slice(0, index + 1);
    const current = updated[index];
    if (current && leaveState) {
      updated[index] = {
        ...current,
        scrollTop: leaveState.scrollTop ?? current.scrollTop,
        focusKey: leaveState.focusKey ?? current.focusKey,
        viewState: leaveState.viewState ?? current.viewState,
      };
    }
    updated.push(makeFrame(route));
    const nextBucket: EnvNavBucket = {
      stack: updated,
      index: updated.length - 1,
    };
    set({
      stacksByEnv: { ...stacksByEnv, [activeEnvId]: nextBucket },
      stack: nextBucket.stack,
      index: nextBucket.index,
    });
    persistActiveRoute(activeEnvId, route);
  },

  replaceCurrent: (route, viewState) => {
    const { activeEnvId, stacksByEnv, stack, index } = get();
    const next = [...stack];
    next[index] = {
      ...next[index],
      route,
      viewState: viewState ?? next[index].viewState,
    };
    const nextBucket: EnvNavBucket = { stack: next, index };
    set({
      stacksByEnv: { ...stacksByEnv, [activeEnvId]: nextBucket },
      stack: nextBucket.stack,
      index: nextBucket.index,
    });
    persistActiveRoute(activeEnvId, route);
  },

  patchCurrentViewState: (patch) => {
    const { activeEnvId, stacksByEnv, stack, index } = get();
    const next = [...stack];
    next[index] = {
      ...next[index],
      viewState: { ...(next[index].viewState ?? {}), ...patch },
    };
    const nextBucket: EnvNavBucket = { stack: next, index };
    set({
      stacksByEnv: { ...stacksByEnv, [activeEnvId]: nextBucket },
      stack: nextBucket.stack,
      index: nextBucket.index,
    });
  },

  goBack: (currentScrollTop) => {
    const { activeEnvId, stacksByEnv, stack, index } = get();
    if (index <= 0) return false;
    const next = [...stack];
    if (typeof currentScrollTop === "number") {
      next[index] = { ...next[index], scrollTop: currentScrollTop };
    }
    const nextIdx = index - 1;
    const nextBucket: EnvNavBucket = { stack: next, index: nextIdx };
    set({
      stacksByEnv: { ...stacksByEnv, [activeEnvId]: nextBucket },
      stack: nextBucket.stack,
      index: nextBucket.index,
    });
    persistActiveRoute(activeEnvId, next[nextIdx].route);
    return true;
  },

  goForward: (currentScrollTop) => {
    const { activeEnvId, stacksByEnv, stack, index } = get();
    if (index >= stack.length - 1) return false;
    const next = [...stack];
    if (typeof currentScrollTop === "number") {
      next[index] = { ...next[index], scrollTop: currentScrollTop };
    }
    const nextIdx = index + 1;
    const nextBucket: EnvNavBucket = { stack: next, index: nextIdx };
    set({
      stacksByEnv: { ...stacksByEnv, [activeEnvId]: nextBucket },
      stack: nextBucket.stack,
      index: nextBucket.index,
    });
    persistActiveRoute(activeEnvId, next[nextIdx].route);
    return true;
  },

  canGoBack: () => get().index > 0,
  canGoForward: () => get().index < get().stack.length - 1,
  currentFrame: () => get().stack[get().index] ?? get().stack[0],
  rootRouteName: () => {
    const root = get().stack[0]?.route.name;
    if (root && ROOT_ROUTE_SET.has(root)) {
      return root as RootRouteName;
    }
    return "home";
  },

  switchEnvironment: (nextEnvId, options) => {
    const { activeEnvId, stacksByEnv, stack, index } = get();
    if (nextEnvId === activeEnvId && stacksByEnv[nextEnvId]) {
      return;
    }

    // Save current scrollTop & persist stripped route for old environment
    const nextBuckets: Record<string, EnvNavBucket> = { ...stacksByEnv };
    if (stack[index]) {
      const updatedOldStack = [...stack];
      if (typeof options?.currentScrollTop === "number") {
        updatedOldStack[index] = {
          ...updatedOldStack[index],
          scrollTop: options.currentScrollTop,
        };
      }
      nextBuckets[activeEnvId] = { stack: updatedOldStack, index };
      persistActiveRoute(activeEnvId, updatedOldStack[index].route);
    }

    // Restore in-memory bucket if already visited; else restore persisted route if allowed
    let targetBucket = nextBuckets[nextEnvId];
    if (!targetBucket) {
      const shouldRestore = options?.restoreLastTab !== false;
      const restoredRoute =
        shouldRestore && options?.lastRouteJson
          ? parsePersistedRoute(options.lastRouteJson)
          : ({ name: "home" } as RouteEntry);
      targetBucket = {
        stack: [makeFrame(restoredRoute)],
        index: 0,
      };
      nextBuckets[nextEnvId] = targetBucket;
    }

    set({
      activeEnvId: nextEnvId,
      stacksByEnv: nextBuckets,
      stack: targetBucket.stack,
      index: targetBucket.index,
    });
  },

  dropEnvironmentBucket: (envId) => {
    set((state) => {
      const nextBuckets = { ...state.stacksByEnv };
      delete nextBuckets[envId];
      return { stacksByEnv: nextBuckets };
    });
  },
}));
