import { create } from "zustand";
import type {
  RecentOpenedItem,
  SavedFilterSnapshot,
  SearchHistoryDto,
} from "@/types/phase4";
import type { RexMediaItem } from "@/types/rexscript";

export type SearchMode = "standard" | "ai";
export type AiSearchStatus = "idle" | "loading" | "success" | "error";

export const DEFAULT_SEARCH_FILTERS: SavedFilterSnapshot = {
  mediaType: "all",
  yearPreset: "",
  yearFrom: null,
  yearTo: null,
  region: "",
  language: "",
  genres: [],
  studio: "",
  sortBy: "popularity",
  sortOrder: "Descending",
  customId: "",
};

const STORAGE_KEY_HISTORY = "rex.search.history";
const STORAGE_KEY_RECENT = "rex.search.recent";
const MAX_HISTORY_LOCAL = 20;
const MAX_RECENT_OPENED = 10;

function readLocalHistory(): SearchHistoryDto[] {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY_HISTORY);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    return Array.isArray(parsed) ? (parsed as SearchHistoryDto[]) : [];
  } catch {
    return [];
  }
}

function writeLocalHistory(list: SearchHistoryDto[]): void {
  try {
    window.localStorage.setItem(
      STORAGE_KEY_HISTORY,
      JSON.stringify(list.slice(0, MAX_HISTORY_LOCAL)),
    );
  } catch {
    // ignore
  }
}

function readLocalRecent(): RecentOpenedItem[] {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY_RECENT);
    if (!raw) return [];
    const parsed = JSON.parse(raw) as unknown;
    return Array.isArray(parsed) ? (parsed as RecentOpenedItem[]) : [];
  } catch {
    return [];
  }
}

function writeLocalRecent(list: RecentOpenedItem[]): void {
  try {
    // Raw RexScript items can contain transient playback URLs and plugin parameters.
    const entries = list.slice(0, MAX_RECENT_OPENED).map(({ rexscriptItem: _transient, ...entry }) => entry);
    window.localStorage.setItem(
      STORAGE_KEY_RECENT,
      JSON.stringify(entries),
    );
  } catch {
    // ignore
  }
}

export function hasActiveSearchFilters(filters: SavedFilterSnapshot): boolean {
  return Boolean(
    (filters.mediaType && filters.mediaType !== "all") ||
      filters.yearPreset ||
      filters.yearFrom ||
      filters.yearTo ||
      filters.region ||
      filters.language ||
      (filters.genres && filters.genres.length > 0) ||
      filters.studio ||
      filters.customId?.trim() ||
      (filters.sortBy && filters.sortBy !== "popularity"),
  );
}

interface SearchStoreState {
  mode: SearchMode;
  query: string;
  committedQuery: string;
  history: SearchHistoryDto[];
  recentOpened: RecentOpenedItem[];
  /** When `allSourcesSelected` is true, every enabled search source participates. */
  allSourcesSelected: boolean;
  selectedSourceIds: string[];
  /** Draft vs committed advanced filters separation (P4-B10 / §5.4). */
  draftFilters: SavedFilterSnapshot;
  committedFilters: SavedFilterSnapshot;
  /** AI natural language search state */
  aiStatus: AiSearchStatus;
  aiError: string | null;
  aiResults: RexMediaItem[];
  /** Monotonic query generation sequence for async race cancellation (P4-B10). */
  requestSeq: number;

  setMode: (mode: SearchMode) => void;
  setQuery: (query: string) => void;
  commitQuery: (query: string) => number;
  clearQuery: () => number;

  hydrateHistory: (items: SearchHistoryDto[]) => void;
  addHistoryLocal: (item: SearchHistoryDto) => void;
  removeHistoryLocal: (id: string) => void;
  clearHistoryLocal: () => void;

  recordRecentOpened: (item: Omit<RecentOpenedItem, "openedAt">) => void;
  removeRecentOpened: (key: string) => void;
  clearRecentOpened: () => void;

  toggleSourceId: (sourceId: string, allAvailableIds: string[]) => number;
  selectAllSources: (allAvailableIds?: string[]) => number;
  clearAllSources: () => number;
  setSelectedSourceIds: (ids: string[]) => number;

  setDraftFilters: (patch: Partial<SavedFilterSnapshot>) => void;
  commitDraftFilters: () => number;
  cancelDraftFilters: () => void;
  resetDraftFilters: () => void;
  resetAllFilters: () => number;

  setAiState: (patch: {
    aiStatus?: AiSearchStatus;
    aiError?: string | null;
    aiResults?: RexMediaItem[];
  }) => void;

  /** Increment and return a new monotonic request sequence token. */
  nextRequestSeq: () => number;
  /** Verify whether `seq` is still the active search request generation. */
  isCurrentSeq: (seq: number) => boolean;
}

export const useSearchStore = create<SearchStoreState>((set, get) => ({
  mode: "standard",
  query: "",
  committedQuery: "",
  history: readLocalHistory(),
  recentOpened: readLocalRecent(),
  allSourcesSelected: true,
  selectedSourceIds: [],
  draftFilters: { ...DEFAULT_SEARCH_FILTERS },
  committedFilters: { ...DEFAULT_SEARCH_FILTERS },
  aiStatus: "idle",
  aiError: null,
  aiResults: [],
  requestSeq: 0,

  setMode: (mode) =>
    set((state) => ({
      mode,
      requestSeq: state.requestSeq + 1,
      aiError: null,
    })),

  setQuery: (query) => set({ query }),

  commitQuery: (query) => {
    const nextSeq = get().requestSeq + 1;
    set({
      query,
      committedQuery: query.trim(),
      requestSeq: nextSeq,
    });
    return nextSeq;
  },

  clearQuery: () => {
    const nextSeq = get().requestSeq + 1;
    set({
      query: "",
      committedQuery: "",
      aiStatus: "idle",
      aiError: null,
      aiResults: [],
      requestSeq: nextSeq,
    });
    return nextSeq;
  },

  hydrateHistory: (items) => {
    const trimmed = items.slice(0, MAX_HISTORY_LOCAL);
    writeLocalHistory(trimmed);
    set({ history: trimmed });
  },

  addHistoryLocal: (item) => {
    const norm = item.query.trim().toLowerCase();
    if (!norm) return;
    const filtered = get().history.filter(
      (h) =>
        !(
          h.query.trim().toLowerCase() === norm &&
          h.sourceScope === item.sourceScope
        ),
    );
    const next = [item, ...filtered].slice(0, MAX_HISTORY_LOCAL);
    writeLocalHistory(next);
    set({ history: next });
  },

  removeHistoryLocal: (id) => {
    const next = get().history.filter((h) => h.id !== id);
    writeLocalHistory(next);
    set({ history: next });
  },

  clearHistoryLocal: () => {
    writeLocalHistory([]);
    set({ history: [] });
  },

  recordRecentOpened: (item) => {
    const entry: RecentOpenedItem = { ...item, openedAt: Date.now() };
    const next = [
      entry,
      ...get().recentOpened.filter((r) => r.key !== item.key),
    ].slice(0, MAX_RECENT_OPENED);
    writeLocalRecent(next);
    set({ recentOpened: next });
  },

  removeRecentOpened: (key) => {
    const next = get().recentOpened.filter((r) => r.key !== key);
    writeLocalRecent(next);
    set({ recentOpened: next });
  },

  clearRecentOpened: () => {
    writeLocalRecent([]);
    set({ recentOpened: [] });
  },

  toggleSourceId: (sourceId, allAvailableIds) => {
    const { allSourcesSelected, selectedSourceIds, requestSeq } = get();
    const base = allSourcesSelected ? allAvailableIds : selectedSourceIds;
    const setIds = new Set(base);
    if (setIds.has(sourceId)) {
      setIds.delete(sourceId);
    } else {
      setIds.add(sourceId);
    }
    const nextIds = Array.from(setIds);
    const nextAll =
      allAvailableIds.length > 0 && nextIds.length >= allAvailableIds.length;
    const nextSeq = requestSeq + 1;
    set({
      allSourcesSelected: nextAll,
      selectedSourceIds: nextIds,
      requestSeq: nextSeq,
    });
    return nextSeq;
  },

  selectAllSources: (allAvailableIds = []) => {
    const nextSeq = get().requestSeq + 1;
    set({
      allSourcesSelected: true,
      selectedSourceIds: [...allAvailableIds],
      requestSeq: nextSeq,
    });
    return nextSeq;
  },

  clearAllSources: () => {
    const nextSeq = get().requestSeq + 1;
    set({
      allSourcesSelected: false,
      selectedSourceIds: [],
      requestSeq: nextSeq,
    });
    return nextSeq;
  },

  setSelectedSourceIds: (ids) => {
    const nextSeq = get().requestSeq + 1;
    set({
      allSourcesSelected: false,
      selectedSourceIds: [...ids],
      requestSeq: nextSeq,
    });
    return nextSeq;
  },

  setDraftFilters: (patch) =>
    set((state) => ({
      draftFilters: { ...state.draftFilters, ...patch },
    })),

  commitDraftFilters: () => {
    const nextSeq = get().requestSeq + 1;
    set((state) => ({
      committedFilters: {
        ...state.draftFilters,
        genres: [...(state.draftFilters.genres ?? [])],
      },
      requestSeq: nextSeq,
    }));
    return nextSeq;
  },

  cancelDraftFilters: () =>
    set((state) => ({
      draftFilters: {
        ...state.committedFilters,
        genres: [...(state.committedFilters.genres ?? [])],
      },
    })),

  resetDraftFilters: () =>
    set({
      draftFilters: { ...DEFAULT_SEARCH_FILTERS, genres: [] },
    }),

  resetAllFilters: () => {
    const nextSeq = get().requestSeq + 1;
    set({
      draftFilters: { ...DEFAULT_SEARCH_FILTERS, genres: [] },
      committedFilters: { ...DEFAULT_SEARCH_FILTERS, genres: [] },
      requestSeq: nextSeq,
    });
    return nextSeq;
  },

  setAiState: (patch) => set((state) => ({ ...state, ...patch })),

  nextRequestSeq: () => {
    const next = get().requestSeq + 1;
    set({ requestSeq: next });
    return next;
  },

  isCurrentSeq: (seq) => get().requestSeq === seq,
}));
