import { create } from "zustand";
import type { ItemDto } from "@/types/phase1";

export type RootRouteName =
  | "home"
  | "discover"
  | "search"
  | "watching"
  | "calendar"
  | "watchlist"
  | "favorites"
  | "libraries"
  | "my";

export type BrowseKind = "movies" | "tvshows" | "boxsets" | "all";

export type RouteEntry =
  | { name: "home" }
  | { name: "discover" }
  | { name: "search" }
  | { name: "watching" }
  | { name: "calendar" }
  | { name: "watchlist" }
  | { name: "favorites" }
  | { name: "history"; catalogId?: string }
  | { name: "libraries" }
  | { name: "my" }
  | {
      name: "libraryBrowse";
      catalogId: string;
      viewId?: string;
      kind: BrowseKind;
      boxSetId?: string;
      boxSetName?: string;
      sortBy?: string;
      sortOrder?: "Ascending" | "Descending";
    }
  | {
      name: "detail";
      catalogId: string;
      itemId: string;
      seasonId?: string;
      seedItem?: ItemDto;
    };

export interface StackFrame {
  id: string;
  route: RouteEntry;
  scrollTop: number;
  focusKey?: string;
  viewState?: Record<string, unknown>;
}

interface NavState {
  stack: StackFrame[];
  index: number;
  /** Reset navigation stack to a sidebar root route. */
  navigateRoot: (name: RootRouteName) => void;
  /** Push a sub-route onto the stack, capturing current scroll & focus. */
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
}

let frameSeq = 1;
const makeFrame = (route: RouteEntry): StackFrame => ({
  id: `f-${frameSeq++}`,
  route,
  scrollTop: 0,
});

export const useNavStore = create<NavState>((set, get) => ({
  stack: [makeFrame({ name: "home" })],
  index: 0,

  navigateRoot: (name) => {
    const cur = get().currentFrame();
    if (cur.route.name === name && get().index === 0) return;
    set({
      stack: [makeFrame({ name } as RouteEntry)],
      index: 0,
    });
  },

  push: (route, leaveState) => {
    const { stack, index } = get();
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
    set({
      stack: updated,
      index: updated.length - 1,
    });
  },

  replaceCurrent: (route, viewState) => {
    const { stack, index } = get();
    const next = [...stack];
    next[index] = {
      ...next[index],
      route,
      viewState: viewState ?? next[index].viewState,
    };
    set({ stack: next });
  },

  patchCurrentViewState: (patch) => {
    const { stack, index } = get();
    const next = [...stack];
    next[index] = {
      ...next[index],
      viewState: { ...(next[index].viewState ?? {}), ...patch },
    };
    set({ stack: next });
  },

  goBack: (currentScrollTop) => {
    const { stack, index } = get();
    if (index <= 0) return false;
    const next = [...stack];
    if (typeof currentScrollTop === "number") {
      next[index] = { ...next[index], scrollTop: currentScrollTop };
    }
    set({ stack: next, index: index - 1 });
    return true;
  },

  goForward: (currentScrollTop) => {
    const { stack, index } = get();
    if (index >= stack.length - 1) return false;
    const next = [...stack];
    if (typeof currentScrollTop === "number") {
      next[index] = { ...next[index], scrollTop: currentScrollTop };
    }
    set({ stack: next, index: index + 1 });
    return true;
  },

  canGoBack: () => get().index > 0,
  canGoForward: () => get().index < get().stack.length - 1,
  currentFrame: () => get().stack[get().index] ?? get().stack[0],
  rootRouteName: () => {
    const root = get().stack[0]?.route.name;
    if (
      root === "home" ||
      root === "discover" ||
      root === "search" ||
      root === "watching" ||
      root === "calendar" ||
      root === "watchlist" ||
      root === "favorites" ||
      root === "libraries" ||
      root === "my"
    ) {
      return root;
    }
    return "home";
  },
}));
