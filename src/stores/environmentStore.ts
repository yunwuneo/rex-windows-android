import { create } from "zustand";
import type {
  BoardSectionConfig,
  EnvironmentDto,
  HomeBoardDto,
  SavedFilterPreset,
  SidebarAutoVisibility,
  SidebarConfig,
  SidebarGroupId,
  SidebarItemId,
  SidebarItemState,
} from "@/types/phase4";

// ============================================================================
// Sidebar Ordering & Conditional Visibility Algorithm (Spec §2.3 SSOT)
// ============================================================================

export const DEFAULT_SIDEBAR_ITEMS: readonly SidebarItemState[] = [
  { id: "home", group: "primary", visibilityMode: "show" },
  { id: "discover", group: "primary", visibilityMode: "show" },
  { id: "search", group: "primary", visibilityMode: "show" },
  { id: "watching", group: "watch", visibilityMode: "show" },
  { id: "calendar", group: "watch", visibilityMode: "show" },
  { id: "watchlist", group: "watch", visibilityMode: "show" },
  { id: "favorites", group: "watch", visibilityMode: "show" },
  { id: "subscription", group: "watch", visibilityMode: "auto" },
  { id: "download", group: "watch", visibilityMode: "auto" },
  { id: "libraries", group: "manage", visibilityMode: "show" },
  { id: "my", group: "manage", visibilityMode: "show" },
] as const;

const DEFAULT_ITEM_MAP = new Map<SidebarItemId, SidebarItemState>(
  DEFAULT_SIDEBAR_ITEMS.map((item) => [item.id, item]),
);

const GROUP_ORDER: readonly SidebarGroupId[] = ["primary", "watch", "manage"];

/**
 * Normalize persisted `SidebarConfig` into the canonical 11-item full array,
 * preserving absolute indices of all items (including hidden ones).
 */
export function normalizeSidebarItems(
  config?: SidebarConfig | null,
): SidebarItemState[] {
  const seen = new Set<SidebarItemId>();
  const result: SidebarItemState[] = [];
  const hiddenSet = new Set<SidebarItemId>(Array.isArray(config?.hiddenIds) ? config.hiddenIds : []);

  if (Array.isArray(config?.items) && config.items.length > 0) {
    for (const raw of config.items) {
      const def = DEFAULT_ITEM_MAP.get(raw.id);
      if (!def || seen.has(def.id)) continue;
      seen.add(def.id);
      const mode: SidebarAutoVisibility =
        def.id === "home"
          ? "show"
          : raw.visibilityMode === "show" ||
              raw.visibilityMode === "hide" ||
              raw.visibilityMode === "auto"
            ? raw.visibilityMode
            : def.visibilityMode;
      result.push({ id: def.id, group: def.group, visibilityMode: mode });
    }
  } else if (Array.isArray(config?.watchOrder) && config.watchOrder.length > 0) {
    // Primary group
    for (const def of DEFAULT_SIDEBAR_ITEMS.filter((i) => i.group === "primary")) {
      seen.add(def.id);
      result.push({
        ...def,
        visibilityMode:
          def.id === "home" ? "show" : hiddenSet.has(def.id) ? "hide" : "show",
      });
    }
    // Watch group in custom watchOrder
    for (const id of config.watchOrder) {
      const def = DEFAULT_ITEM_MAP.get(id);
      if (!def || def.group !== "watch" || seen.has(def.id)) continue;
      seen.add(def.id);
      result.push({
        ...def,
        visibilityMode: hiddenSet.has(def.id) ? "hide" : def.visibilityMode,
      });
    }
    // Manage group
    for (const def of DEFAULT_SIDEBAR_ITEMS.filter((i) => i.group === "manage")) {
      seen.add(def.id);
      result.push({
        ...def,
        visibilityMode: hiddenSet.has(def.id) ? "hide" : "show",
      });
    }
  }

  // Append any missing default items in their natural group order
  for (const def of DEFAULT_SIDEBAR_ITEMS) {
    if (!seen.has(def.id)) {
      seen.add(def.id);
      result.push({
        ...def,
        visibilityMode: def.id !== "home" && hiddenSet.has(def.id) ? "hide" : def.visibilityMode,
      });
    }
  }

  // Ensure grouped stability while preserving within-group relative order
  const byGroup = new Map<SidebarGroupId, SidebarItemState[]>();
  for (const g of GROUP_ORDER) byGroup.set(g, []);
  for (const item of result) {
    byGroup.get(item.group)?.push(item);
  }
  return GROUP_ORDER.flatMap((g) => byGroup.get(g) ?? []);
}

/**
 * Reorder `dragId` relative to `overId` within the same group inside the full
 * underlying `items` array. All hidden items retain their exact relative slots!
 */
export function reorderSidebarItemsInGroup(
  items: SidebarItemState[],
  dragId: SidebarItemId,
  overId: SidebarItemId,
  position: "before" | "after" = "before",
  visibleIds?: readonly SidebarItemId[],
): SidebarItemState[] {
  if (dragId === overId) return items;
  const group = items.find((item) => item.id === dragId)?.group;
  if (!group) return items;
  const isMovable = (item: SidebarItemState) =>
    item.group === group && (!visibleIds || visibleIds.includes(item.id));
  const movable = items.filter(isMovable);
  const dragIdx = movable.findIndex((i) => i.id === dragId);
  const overIdx = movable.findIndex((i) => i.id === overId);
  if (dragIdx < 0 || overIdx < 0) return items;

  const [moved] = movable.splice(dragIdx, 1);
  const newOverIdx = overIdx - (dragIdx < overIdx ? 1 : 0);
  movable.splice(position === "after" ? newOverIdx + 1 : newOverIdx, 0, moved);
  let index = 0;
  return items.map((item) => isMovable(item) ? movable[index++] : item);
}

/**
 * Move a visible sidebar item up (-1) or down (+1) among visible items in the
 * same group while keeping hidden items anchored at their underlying positions.
 */
export function moveVisibleSidebarItem(
  items: SidebarItemState[],
  visibleGroupIds: SidebarItemId[],
  itemId: SidebarItemId,
  delta: -1 | 1,
): SidebarItemState[] {
  const visIdx = visibleGroupIds.indexOf(itemId);
  if (visIdx < 0) return items;
  const targetVisIdx = visIdx + delta;
  if (targetVisIdx < 0 || targetVisIdx >= visibleGroupIds.length) return items;
  const targetId = visibleGroupIds[targetVisIdx];
  return reorderSidebarItemsInGroup(
    items,
    itemId,
    targetId,
    delta < 0 ? "before" : "after",
    visibleGroupIds,
  );
}

export interface SidebarVisibilityContext {
  subscriptionSetting?: SidebarAutoVisibility;
  downloadSetting?: SidebarAutoVisibility;
  hasSelfHostedSub: boolean;
  subscriptionCount: number;
  downloadCount: number;
}

export function isSidebarItemVisible(
  item: SidebarItemState,
  ctx: SidebarVisibilityContext,
): boolean {
  if (item.id === "home") return true;

  if (item.id === "subscription") {
    const effectiveMode =
      item.visibilityMode === "auto"
        ? (ctx.subscriptionSetting ?? "auto")
        : item.visibilityMode;
    if (effectiveMode === "show") return true;
    if (effectiveMode === "hide") return false;
    return ctx.hasSelfHostedSub || ctx.subscriptionCount > 0;
  }

  if (item.id === "download") {
    const effectiveMode =
      item.visibilityMode === "auto"
        ? (ctx.downloadSetting ?? "auto")
        : item.visibilityMode;
    if (effectiveMode === "show") return true;
    if (effectiveMode === "hide") return false;
    return ctx.downloadCount > 0;
  }

  return item.visibilityMode !== "hide";
}

export function buildSidebarConfigPayload(
  base: SidebarConfig | undefined,
  items: SidebarItemState[],
  collapsed?: boolean,
): SidebarConfig {
  const watchOrder = items
    .filter((i) => i.group === "watch")
    .map((i) => i.id);
  const hiddenIds = items
    .filter((i) => i.visibilityMode === "hide")
    .map((i) => i.id);
  return {
    ...base,
    collapsed: collapsed ?? base?.collapsed ?? false,
    items,
    watchOrder,
    hiddenIds,
  };
}

// ============================================================================
// Default Bootstrap Fallbacks (for browser preview / initial mount)
// ============================================================================

export function createDefaultBoardSections(): BoardSectionConfig[] {
  return [
    {
      sectionId: "sec-default-resume",
      title: "继续观看",
      style: "fullWidthWatchProgress",
      visible: true,
      maxItems: 18,
      source: { kind: "drivemby", preset: "resume" },
    },
    {
      sectionId: "sec-default-latest",
      title: "最近添加",
      style: "fullWidthPoster",
      variant: "standard",
      visible: true,
      maxItems: 24,
      source: { kind: "drivemby", preset: "latest" },
    },
    {
      sectionId: "sec-default-movies",
      title: "精选电影",
      style: "posterWall",
      visible: true,
      maxItems: 24,
      source: { kind: "drivemby", preset: "movies" },
    },
  ];
}

function createFallbackEnvironment(): EnvironmentDto {
  const now = Date.now();
  return {
    id: "env-default",
    name: "默认环境",
    avatarId: "avatar-1",
    customAvatarPath: null,
    customAvatarUrl: null,
    activeBoardId: "board-default",
    sidebarConfig: buildSidebarConfigPayload({}, [...DEFAULT_SIDEBAR_ITEMS], false),
    lastRouteJson: '{"name":"home"}',
    sortOrder: 0,
    rev: 1,
    createdAt: now,
    modifiedAt: now,
  };
}

function createFallbackBoard(envId = "env-default"): HomeBoardDto {
  const now = Date.now();
  return {
    id: "board-default",
    environmentId: envId,
    name: "首页",
    sourceType: "custom",
    sourceUrl: null,
    locked: false,
    schemaVersion: 1,
    sections: createDefaultBoardSections(),
    lastSyncedAt: null,
    lastSyncError: null,
    sortOrder: 0,
    rev: 1,
    createdAt: now,
    modifiedAt: now,
  };
}

// ============================================================================
// Deep Clone & Local Storage Helpers
// ============================================================================

const STORAGE_KEY_SAVED_FILTERS = "rex.savedFilters";
const MAX_EDITOR_HISTORY = 50;

function cloneBoard(board: HomeBoardDto): HomeBoardDto {
  return JSON.parse(JSON.stringify(board)) as HomeBoardDto;
}

function readSavedFilters(): SavedFilterPreset[] {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY_SAVED_FILTERS);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    return Array.isArray(parsed) ? (parsed as SavedFilterPreset[]) : [];
  } catch {
    return [];
  }
}

function writeSavedFilters(list: SavedFilterPreset[]): void {
  try {
    window.localStorage.setItem(STORAGE_KEY_SAVED_FILTERS, JSON.stringify(list));
  } catch {
    // ignore
  }
}

// ============================================================================
// Store Definition
// ============================================================================

export interface BoardEditorState {
  active: boolean;
  boardId: string | null;
  original: HomeBoardDto | null;
  draft: HomeBoardDto | null;
  undoStack: HomeBoardDto[];
  redoStack: HomeBoardDto[];
  dirty: boolean;
}

const EMPTY_EDITOR: BoardEditorState = {
  active: false,
  boardId: null,
  original: null,
  draft: null,
  undoStack: [],
  redoStack: [],
  dirty: false,
};

interface EnvironmentStoreState {
  hydrated: boolean;
  environments: EnvironmentDto[];
  activeEnvironmentId: string;
  boardsByEnv: Record<string, HomeBoardDto[]>;
  envRevs: Record<string, number>;
  boardRevs: Record<string, number>;
  savedFilters: SavedFilterPreset[];
  boardEditor: BoardEditorState;
  /** Sidebar auto-visibility live signals */
  selfHostedSubConfigured: boolean;
  subscriptionCount: number;
  downloadCount: number;
  /** Sidebar drag-reorder mode flag */
  sidebarReordering: boolean;

  hydrateEnvironments: (envs: EnvironmentDto[], activeEnvId?: string | null) => void;
  hydrateBoards: (envId: string, boards: HomeBoardDto[]) => void;
  setActiveEnvironmentLocal: (envId: string) => void;
  upsertEnvironmentLocal: (env: EnvironmentDto, fromEvent?: boolean) => void;
  removeEnvironmentLocal: (envId: string) => void;
  reorderEnvironmentsLocal: (orderedIds: string[]) => void;
  upsertBoardLocal: (board: HomeBoardDto, fromEvent?: boolean) => void;
  removeBoardLocal: (envId: string, boardId: string) => void;
  reorderBoardsLocal: (envId: string, orderedIds: string[]) => void;
  updateSidebarConfigLocal: (envId: string, config: SidebarConfig) => void;
  setSidebarReordering: (reordering: boolean) => void;
  setSidebarVisibilityHints: (hints: {
    selfHostedSubConfigured?: boolean;
    subscriptionCount?: number;
    downloadCount?: number;
  }) => void;

  // Draft Home Board Editor (up to 50 undo/redo steps)
  enterBoardEditor: (board: HomeBoardDto) => void;
  updateDraftBoard: (updater: (draft: HomeBoardDto) => HomeBoardDto) => void;
  undoDraft: () => void;
  redoDraft: () => void;
  resetDraftToOriginal: () => void;
  exitBoardEditor: () => void;

  // Saved Filter Presets
  addSavedFilter: (preset: SavedFilterPreset) => void;
  removeSavedFilter: (id: string) => void;

  // Selectors
  getActiveEnvironment: () => EnvironmentDto;
  getActiveBoards: () => HomeBoardDto[];
  getActiveBoard: () => HomeBoardDto | undefined;
}

const fallbackEnv = createFallbackEnvironment();
const fallbackBoard = createFallbackBoard(fallbackEnv.id);

export const useEnvironmentStore = create<EnvironmentStoreState>((set, get) => ({
  hydrated: false,
  environments: [fallbackEnv],
  activeEnvironmentId: fallbackEnv.id,
  boardsByEnv: { [fallbackEnv.id]: [fallbackBoard] },
  envRevs: { [fallbackEnv.id]: fallbackEnv.rev },
  boardRevs: { [fallbackBoard.id]: fallbackBoard.rev },
  savedFilters: readSavedFilters(),
  boardEditor: EMPTY_EDITOR,
  selfHostedSubConfigured: false,
  subscriptionCount: 0,
  downloadCount: 0,
  sidebarReordering: false,

  hydrateEnvironments: (envs, activeEnvId) => {
    if (envs.length === 0) {
      set({ hydrated: true });
      return;
    }
    const sorted = [...envs].sort(
      (a, b) => a.sortOrder - b.sortOrder || a.createdAt - b.createdAt,
    );
    const nextEnvRevs: Record<string, number> = { ...get().envRevs };
    for (const e of sorted) {
      nextEnvRevs[e.id] = Math.max(nextEnvRevs[e.id] ?? 0, e.rev);
    }
    const curActive = activeEnvId ?? get().activeEnvironmentId;
    const validActive = sorted.some((e) => e.id === curActive)
      ? curActive
      : sorted[0].id;
    set({
      hydrated: true,
      environments: sorted,
      activeEnvironmentId: validActive,
      envRevs: nextEnvRevs,
    });
  },

  hydrateBoards: (envId, boards) => {
    const sorted = [...boards].sort(
      (a, b) => a.sortOrder - b.sortOrder || a.createdAt - b.createdAt,
    );
    const nextBoardRevs = { ...get().boardRevs };
    for (const b of sorted) {
      nextBoardRevs[b.id] = Math.max(nextBoardRevs[b.id] ?? 0, b.rev);
    }
    set((state) => ({
      boardsByEnv: {
        ...state.boardsByEnv,
        [envId]: sorted,
      },
      boardRevs: nextBoardRevs,
    }));
  },

  setActiveEnvironmentLocal: (envId) => {
    const exists = get().environments.some((e) => e.id === envId);
    if (!exists) return;
    set({
      activeEnvironmentId: envId,
      boardEditor: EMPTY_EDITOR,
      sidebarReordering: false,
    });
  },

  upsertEnvironmentLocal: (env, fromEvent = false) => {
    const currentRev = get().envRevs[env.id] ?? 0;
    if (fromEvent && env.rev <= currentRev) return;

    set((state) => {
      const exists = state.environments.some((e) => e.id === env.id);
      const nextList = exists
        ? state.environments.map((e) => (e.id === env.id ? env : e))
        : [...state.environments, env];
      nextList.sort(
        (a, b) => a.sortOrder - b.sortOrder || a.createdAt - b.createdAt,
      );
      return {
        environments: nextList,
        envRevs: {
          ...state.envRevs,
          [env.id]: Math.max(currentRev, env.rev),
        },
      };
    });
  },

  removeEnvironmentLocal: (envId) => {
    set((state) => {
      const remaining = state.environments.filter((e) => e.id !== envId);
      if (remaining.length === 0) return state;
      const nextBoards = { ...state.boardsByEnv };
      delete nextBoards[envId];
      const nextActive =
        state.activeEnvironmentId === envId
          ? remaining[0].id
          : state.activeEnvironmentId;
      return {
        environments: remaining,
        boardsByEnv: nextBoards,
        activeEnvironmentId: nextActive,
      };
    });
  },

  reorderEnvironmentsLocal: (orderedIds) => {
    set((state) => {
      const rank = new Map(orderedIds.map((id, idx) => [id, idx]));
      const next = [...state.environments]
        .map((e) => ({
          ...e,
          sortOrder: rank.has(e.id) ? rank.get(e.id)! : e.sortOrder,
        }))
        .sort((a, b) => a.sortOrder - b.sortOrder);
      return { environments: next };
    });
  },

  upsertBoardLocal: (board, fromEvent = false) => {
    const currentRev = get().boardRevs[board.id] ?? 0;
    if (fromEvent && board.rev <= currentRev) return;

    set((state) => {
      const list = state.boardsByEnv[board.environmentId] ?? [];
      const exists = list.some((b) => b.id === board.id);
      const nextList = exists
        ? list.map((b) => (b.id === board.id ? board : b))
        : [...list, board];
      nextList.sort(
        (a, b) => a.sortOrder - b.sortOrder || a.createdAt - b.createdAt,
      );
      return {
        boardsByEnv: {
          ...state.boardsByEnv,
          [board.environmentId]: nextList,
        },
        boardRevs: {
          ...state.boardRevs,
          [board.id]: Math.max(currentRev, board.rev),
        },
      };
    });
  },

  removeBoardLocal: (envId, boardId) => {
    set((state) => {
      const list = state.boardsByEnv[envId] ?? [];
      const remaining = list.filter((b) => b.id !== boardId);
      if (remaining.length === 0) return state;
      return {
        boardsByEnv: {
          ...state.boardsByEnv,
          [envId]: remaining,
        },
        environments: state.environments.map((e) =>
          e.id === envId && e.activeBoardId === boardId
            ? { ...e, activeBoardId: remaining[0].id }
            : e,
        ),
      };
    });
  },

  reorderBoardsLocal: (envId, orderedIds) => {
    set((state) => {
      const list = state.boardsByEnv[envId] ?? [];
      const rank = new Map(orderedIds.map((id, idx) => [id, idx]));
      const next = [...list]
        .map((b) => ({
          ...b,
          sortOrder: rank.has(b.id) ? rank.get(b.id)! : b.sortOrder,
        }))
        .sort((a, b) => a.sortOrder - b.sortOrder);
      return {
        boardsByEnv: {
          ...state.boardsByEnv,
          [envId]: next,
        },
      };
    });
  },

  updateSidebarConfigLocal: (envId, config) => {
    set((state) => ({
      environments: state.environments.map((e) =>
        e.id === envId ? { ...e, sidebarConfig: config } : e,
      ),
    }));
  },

  setSidebarReordering: (sidebarReordering) => set({ sidebarReordering }),

  setSidebarVisibilityHints: (hints) =>
    set((state) => ({
      selfHostedSubConfigured:
        hints.selfHostedSubConfigured ?? state.selfHostedSubConfigured,
      subscriptionCount: hints.subscriptionCount ?? state.subscriptionCount,
      downloadCount: hints.downloadCount ?? state.downloadCount,
    })),

  enterBoardEditor: (board) => {
    const snap = cloneBoard(board);
    set({
      boardEditor: {
        active: true,
        boardId: board.id,
        original: snap,
        draft: cloneBoard(board),
        undoStack: [],
        redoStack: [],
        dirty: false,
      },
    });
  },

  updateDraftBoard: (updater) => {
    const { boardEditor } = get();
    if (!boardEditor.active || !boardEditor.draft) return;
    const prevSnap = cloneBoard(boardEditor.draft);
    const nextDraft = updater(cloneBoard(boardEditor.draft));
    const nextUndo = [...boardEditor.undoStack, prevSnap].slice(
      -MAX_EDITOR_HISTORY,
    );
    set({
      boardEditor: {
        ...boardEditor,
        draft: nextDraft,
        undoStack: nextUndo,
        redoStack: [],
        dirty: true,
      },
    });
  },

  undoDraft: () => {
    const { boardEditor } = get();
    if (!boardEditor.active || !boardEditor.draft || boardEditor.undoStack.length === 0) {
      return;
    }
    const nextUndo = [...boardEditor.undoStack];
    const previous = nextUndo.pop()!;
    const nextRedo = [
      ...boardEditor.redoStack,
      cloneBoard(boardEditor.draft),
    ].slice(-MAX_EDITOR_HISTORY);
    set({
      boardEditor: {
        ...boardEditor,
        draft: previous,
        undoStack: nextUndo,
        redoStack: nextRedo,
        dirty:
          JSON.stringify(previous) !== JSON.stringify(boardEditor.original),
      },
    });
  },

  redoDraft: () => {
    const { boardEditor } = get();
    if (!boardEditor.active || !boardEditor.draft || boardEditor.redoStack.length === 0) {
      return;
    }
    const nextRedo = [...boardEditor.redoStack];
    const restored = nextRedo.pop()!;
    const nextUndo = [
      ...boardEditor.undoStack,
      cloneBoard(boardEditor.draft),
    ].slice(-MAX_EDITOR_HISTORY);
    set({
      boardEditor: {
        ...boardEditor,
        draft: restored,
        undoStack: nextUndo,
        redoStack: nextRedo,
        dirty:
          JSON.stringify(restored) !== JSON.stringify(boardEditor.original),
      },
    });
  },

  resetDraftToOriginal: () => {
    const { boardEditor } = get();
    if (!boardEditor.active || !boardEditor.original) return;
    set({
      boardEditor: {
        ...boardEditor,
        draft: cloneBoard(boardEditor.original),
        undoStack: boardEditor.draft
          ? [...boardEditor.undoStack, cloneBoard(boardEditor.draft)].slice(
              -MAX_EDITOR_HISTORY,
            )
          : boardEditor.undoStack,
        redoStack: [],
        dirty: false,
      },
    });
  },

  exitBoardEditor: () => set({ boardEditor: EMPTY_EDITOR }),

  addSavedFilter: (preset) => {
    const next = [
      preset,
      ...get().savedFilters.filter((f) => f.id !== preset.id),
    ].slice(0, 50);
    writeSavedFilters(next);
    set({ savedFilters: next });
  },

  removeSavedFilter: (id) => {
    const next = get().savedFilters.filter((f) => f.id !== id);
    writeSavedFilters(next);
    set({ savedFilters: next });
  },

  getActiveEnvironment: () => {
    const { environments, activeEnvironmentId } = get();
    return (
      environments.find((e) => e.id === activeEnvironmentId) ??
      environments[0] ??
      fallbackEnv
    );
  },

  getActiveBoards: () => {
    const env = get().getActiveEnvironment();
    return get().boardsByEnv[env.id] ?? [];
  },

  getActiveBoard: () => {
    const env = get().getActiveEnvironment();
    const boards = get().boardsByEnv[env.id] ?? [];
    if (boards.length === 0) return undefined;
    return boards.find((b) => b.id === env.activeBoardId) ?? boards[0];
  },
}));
