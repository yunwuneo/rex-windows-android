import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import {
  AlertCircleIcon,
  ClockIcon,
  CloseIcon,
  RefreshIcon,
  SearchIcon,
  SparkleIcon,
  TrashIcon,
  UserIcon,
} from "@/design-system/icons";
import { EmptyFilmIllustration } from "@/design-system/illustrations";
import {
  adaptDrivembyItem,
  adaptPersonDto,
  adaptRexMediaItem,
} from "@/components/board/adapters";
import { useBoardItemActions } from "@/components/board/boardActions";
import {
  BoardHorizontalRail,
  BoardPosterTile,
} from "@/components/board/styles/types";
import { AiSearchPanel } from "@/components/search/AiSearchPanel";
import { SearchFilterBar } from "@/components/search/SearchFilterBar";
import {
  SearchSourcePicker,
  type SearchSourceOption,
} from "@/components/search/SearchSourcePicker";
import { RexImage } from "@/components/media/RexImage";
import { FloatingMenu } from "@/components/ui/Menu";
import {
  Button,
  EmptyState,
  InlineBanner,
  SegmentedControl,
  Skeleton,
  SpecBadge,
} from "@/components/ui/Primitives";
import {
  useCatalogs,
  usePrimaryCatalog,
  useRexScriptModules,
  useSearchHistory,
} from "@/data/hooks";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { resolveRexImageUrl } from "@/lib/rexImg";
import {
  drivembyGetItems,
  drivembyGetLatest,
  isTauriRuntime,
  rexscriptList,
  rexscriptSearch,
  searchHistoryAdd,
  searchHistoryClear,
  searchHistoryDelete,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { useNavStore } from "@/stores/navStore";
import {
  hasActiveSearchFilters,
  useSearchStore,
  type SearchMode,
} from "@/stores/searchStore";
import { useToastStore } from "@/stores/toastStore";
import type { ItemsQueryParams } from "@/types/phase1";
import type {
  BoardItem,
  RecentOpenedItem,
  SavedFilterSnapshot,
  SearchHistoryDto,
} from "@/types/phase4";

interface SourceResultBucket {
  sourceId: string;
  sourceLabel: string;
  loading: boolean;
  items: BoardItem[];
  people: BoardItem[];
  error?: string;
}

export interface SearchPageProps {
  getScrollTop: () => number;
}

/**
 * Unified Search & Natural Language AI Search Page (Phase 4 UI/UX Spec §5):
 * - Centered 40px height, `min(100%, 640px)` width search bar
 * - Double IME composition guard (`onCompositionStart/End` + `isComposing || keyCode === 229`)
 * - Layered `Esc` (close popovers/dropdowns -> clear input -> blur)
 * - Arrow-key history/suggestions navigation (`aria-activedescendant`)
 * - Multi-source grouped picker + monotonic `requestSeq` & `AbortController` race cancellation
 * - Draft/Committed filter separation + Save filter as Home section
 * - Zero-query view (history + 4s undo clear, recent opened, today/week trending)
 * - Natural language AI search (`rex.nlsearch`) with graceful fallback
 */
export function SearchPage({ getScrollTop }: SearchPageProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);
  const push = useNavStore((s) => s.push);
  const activeEnvId = useEnvironmentStore((s) => s.activeEnvironmentId);

  // Store state
  const mode = useSearchStore((s) => s.mode);
  const query = useSearchStore((s) => s.query);
  const committedQuery = useSearchStore((s) => s.committedQuery);
  const history = useSearchStore((s) => s.history);
  const recentOpened = useSearchStore((s) => s.recentOpened);
  const allSourcesSelected = useSearchStore((s) => s.allSourcesSelected);
  const selectedSourceIds = useSearchStore((s) => s.selectedSourceIds);
  const draftFilters = useSearchStore((s) => s.draftFilters);
  const committedFilters = useSearchStore((s) => s.committedFilters);
  const aiStatus = useSearchStore((s) => s.aiStatus);
  const aiError = useSearchStore((s) => s.aiError);
  const aiResults = useSearchStore((s) => s.aiResults);

  const setMode = useSearchStore((s) => s.setMode);
  const setQuery = useSearchStore((s) => s.setQuery);
  const commitQuery = useSearchStore((s) => s.commitQuery);
  const clearQuery = useSearchStore((s) => s.clearQuery);
  const hydrateHistory = useSearchStore((s) => s.hydrateHistory);
  const addHistoryLocal = useSearchStore((s) => s.addHistoryLocal);
  const removeHistoryLocal = useSearchStore((s) => s.removeHistoryLocal);
  const clearHistoryLocal = useSearchStore((s) => s.clearHistoryLocal);
  const removeRecentOpened = useSearchStore((s) => s.removeRecentOpened);
  const toggleSourceId = useSearchStore((s) => s.toggleSourceId);
  const selectAllSources = useSearchStore((s) => s.selectAllSources);
  const clearAllSources = useSearchStore((s) => s.clearAllSources);
  const setDraftFilters = useSearchStore((s) => s.setDraftFilters);
  const commitDraftFilters = useSearchStore((s) => s.commitDraftFilters);
  const cancelDraftFilters = useSearchStore((s) => s.cancelDraftFilters);
  const resetDraftFilters = useSearchStore((s) => s.resetDraftFilters);
  const resetAllFilters = useSearchStore((s) => s.resetAllFilters);
  const setAiState = useSearchStore((s) => s.setAiState);
  const nextRequestSeq = useSearchStore((s) => s.nextRequestSeq);

  const { data: catalogs = [], isLoading: catalogsLoading } = useCatalogs();
  const { catalog: primaryCatalog } = usePrimaryCatalog();
  const { data: modules = [], isLoading: modulesLoading } = useRexScriptModules();
  const { data: remoteHistory } = useSearchHistory(activeEnvId, 20);

  useEffect(() => {
    if (remoteHistory && remoteHistory.length > 0) {
      hydrateHistory(remoteHistory);
    }
  }, [remoteHistory, hydrateHistory]);

  const actions = useBoardItemActions(getScrollTop);

  // Refs for IME guard, layered Esc, and race cancellation
  const inputRef = useRef<HTMLInputElement | null>(null);
  const sourceBtnRef = useRef<HTMLButtonElement | null>(null);
  const composingRef = useRef(false);
  const abortRef = useRef<AbortController | null>(null);
  const blurTimeout = useRef<number>(undefined);
  const restoredSearch = useRef(false);
  const listboxId = useId();

  // Local UI states
  const [sourcePopOpen, setSourcePopOpen] = useState(false);
  const [filterPanelOpen, setFilterPanelOpen] = useState(false);
  const [suggestionsOpen, setSuggestionsOpen] = useState(false);
  const [highlightedSugIdx, setHighlightedSugIdx] = useState(-1);
  const [noSourceWarn, setNoSourceWarn] = useState(false);
  const [resultView, setResultView] = useState<"bySource" | "byType">("bySource");
  const [trendingWindow, setTrendingWindow] = useState<"day" | "week">("day");
  const [buckets, setBuckets] = useState<SourceResultBucket[]>([]);
  const [recentCtxMenu, setRecentCtxMenu] = useState<{
    point: { x: number; y: number };
    item: RecentOpenedItem;
  } | null>(null);

  // Build available search sources (3 groups: Builtin / Library / RexScript)
  const searchSources = useMemo<SearchSourceOption[]>(() => {
    const out: SearchSourceOption[] = [];

    // 1. Builtin local/aggregated source if no catalog or always as quick scope
    if (catalogs.length === 0) {
      out.push({
        id: "builtin:local",
        group: "builtin",
        label: t.search.groupBuiltin,
      });
    }

    // 2. Drivemby catalogs
    for (const cat of catalogs) {
      const expired =
        cat.authState === "password_invalid" || cat.authState === "needs_login";
      out.push({
        id: `catalog:${cat.id}`,
        group: "library",
        label: cat.name || cat.userName,
        sublabel: cat.latestServerUrl || cat.serverUrl,
        status: expired ? "authExpired" : "connected",
        statusLabel: expired ? t.status.authExpired : t.status.connected,
        catalogId: cat.id,
      });
    }

    // 3. Enabled RexScript modules declaring search entry (exclude nlsearch from standard sources)
    for (const mod of modules) {
      if (mod.isDisabled || !mod.metadata.search) continue;
      if (mod.widgetId === "rex.nlsearch") continue;
      out.push({
        id: `rexscript:${mod.installId}`,
        group: "rexscript",
        label: mod.title,
        sublabel: mod.widgetId,
        installId: mod.installId,
        widgetId: mod.widgetId,
      });
    }

    return out;
  }, [catalogs, modules, t.search.groupBuiltin, t.status.authExpired, t.status.connected]);

  const allSourceIds = useMemo(
    () => searchSources.map((s) => s.id),
    [searchSources],
  );

  const activeSources = useMemo(() => {
    if (allSourcesSelected) return searchSources;
    const set = new Set(selectedSourceIds);
    return searchSources.filter((s) => set.has(s.id));
  }, [allSourcesSelected, searchSources, selectedSourceIds]);

  const supportsRegionLanguage = useMemo(
    () => activeSources.some((s) => s.group === "rexscript"),
    [activeSources],
  );

  // Detect `rex.nlsearch` AI Search module
  const nlModule = useMemo(
    () =>
      modules.find(
        (m) =>
          m.widgetId === "rex.nlsearch" ||
          m.capabilities.some((c) => c.toLowerCase().includes("nlsearch")),
      ) ?? null,
    [modules],
  );

  // History / suggestion dropdown items matching current input
  const suggestionItems = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = q
      ? history.filter((h) => h.query.toLowerCase().includes(q))
      : history;
    return list.slice(0, 8);
  }, [history, query]);

  // Cancel any in-flight searches cleanly
  const abortInFlight = useCallback(() => {
    if (abortRef.current) {
      abortRef.current.abort();
      abortRef.current = null;
    }
  }, []);

  useEffect(() => () => abortInFlight(), [abortInFlight]);
  useEffect(() => () => window.clearTimeout(blurTimeout.current), []);

  // Execute Standard multi-source search
  const executeStandardSearch = useCallback(
    async (
      searchText: string,
      filters: SavedFilterSnapshot,
      sourcesToQuery: SearchSourceOption[],
      seq: number,
    ) => {
      abortInFlight();
      const controller = new AbortController();
      abortRef.current = controller;

      const trimmed = searchText.trim();
      const hasFilters = hasActiveSearchFilters(filters);
      if (!trimmed && !hasFilters) {
        setBuckets([]);
        return;
      }

      if (sourcesToQuery.length === 0) {
        setNoSourceWarn(true);
        sourceBtnRef.current?.focus();
        setBuckets([]);
        return;
      }
      setNoSourceWarn(false);

      // Record search history
      if (trimmed) {
        const entry: SearchHistoryDto = {
          id: `sh-${Date.now()}`,
          environmentId: activeEnvId,
          query: trimmed,
          sourceScope: useSearchStore.getState().allSourcesSelected
            ? "all"
            : sourcesToQuery.map(({ id }) => id).join(","),
          createdAt: Date.now(),
        };
        addHistoryLocal(entry);
        if (isTauriRuntime()) {
          void searchHistoryAdd({
            environmentId: activeEnvId,
            query: trimmed,
            sourceScope: entry.sourceScope,
          }).catch(() => {});
        }
      }

      // Initialize loading buckets
      setBuckets(
        sourcesToQuery.map((src) => ({
          sourceId: src.id,
          sourceLabel: src.label,
          loading: true,
          items: [],
          people: [],
        })),
      );

      const queryOneSource = async (src: SearchSourceOption) => {
        try {
          if (src.group === "library" && src.catalogId) {
            const includeItemTypes =
              filters.mediaType === "movie"
                ? ["Movie"]
                : filters.mediaType === "tv"
                  ? ["Series"]
                  : ["Movie", "Series"];

            const years: number[] = [];
            if (filters.yearFrom && filters.yearTo && filters.yearTo >= filters.yearFrom) {
              for (
                let y = Math.max(1900, filters.yearFrom);
                y <= Math.min(2100, filters.yearTo) && years.length < 30;
                y++
              ) {
                years.push(y);
              }
            } else if (filters.yearFrom) {
              years.push(filters.yearFrom);
            }

            const params: ItemsQueryParams = {
              recursive: true,
              includeItemTypes,
              searchTerm: trimmed || undefined,
              genres:
                filters.genres && filters.genres.length > 0
                  ? filters.genres
                  : undefined,
              studios: filters.studio?.trim() ? [filters.studio.trim()] : undefined,
              years: years.length > 0 ? years : undefined,
              anyProviderIdEquals: filters.customId?.trim()
                ? [filters.customId.trim()]
                : undefined,
              sortBy:
                filters.sortBy === "rating"
                  ? ["CommunityRating"]
                  : filters.sortBy === "releaseDate"
                    ? ["PremiereDate"]
                    : ["DateCreated"],
              sortOrder: filters.sortOrder ?? "Descending",
              limit: 36,
            };

            const res = await drivembyGetItems(src.catalogId, params);
            if (
              controller.signal.aborted ||
              !useSearchStore.getState().isCurrentSeq(seq)
            ) {
              return;
            }

            const adapted = res.items.map((it, idx) =>
              adaptDrivembyItem(it, locale, {
                rank: idx + 1,
                sourceLabel: src.label,
              }),
            );

            // Extract matching people from returned items
            const seenP = new Set<string>();
            const people: BoardItem[] = [];
            for (const it of res.items) {
              for (const p of it.people ?? []) {
                const pk = p.id || p.name;
                if (!pk || seenP.has(pk)) continue;
                if (trimmed && !p.name.toLowerCase().includes(trimmed.toLowerCase())) {
                  continue;
                }
                seenP.add(pk);
                people.push(
                  adaptPersonDto(p, {
                    catalogId: src.catalogId,
                    subtitle: p.role || it.name,
                  }),
                );
                if (people.length >= 12) break;
              }
            }

            setBuckets((prev) =>
              prev.map((b) =>
                b.sourceId === src.id
                  ? { ...b, loading: false, items: adapted, people, error: undefined }
                  : b,
              ),
            );
            return;
          }

          if (src.group === "rexscript" && src.installId && src.widgetId) {
            const extraParams: Record<string, string> = {};
            if (filters.mediaType && filters.mediaType !== "all") {
              extraParams.type = filters.mediaType;
            }
            if (filters.region) extraParams.region = filters.region;
            if (filters.language) extraParams.language = filters.language;
            if (filters.yearFrom) extraParams.year = String(filters.yearFrom);
            if (filters.sortBy) extraParams.sort = filters.sortBy;

            const rawList = await rexscriptSearch(
              src.installId,
              trimmed || filters.customId?.trim() || "",
              extraParams,
              locale === "en" ? "en" : "zh-CN",
            );
            if (
              controller.signal.aborted ||
              !useSearchStore.getState().isCurrentSeq(seq)
            ) {
              return;
            }

            const allAdapted = rawList.map((raw, idx) =>
              adaptRexMediaItem(raw, src.installId!, src.widgetId!, {
                rank: idx + 1,
                sourceLabel: src.label,
              }),
            );
            const people = allAdapted.filter((i) => i.mediaKind === "person");
            const media = allAdapted.filter((i) => i.mediaKind !== "person");

            setBuckets((prev) =>
              prev.map((b) =>
                b.sourceId === src.id
                  ? { ...b, loading: false, items: media, people, error: undefined }
                  : b,
              ),
            );
            return;
          }

          // Builtin empty fallback
          setBuckets((prev) =>
            prev.map((b) =>
              b.sourceId === src.id
                ? { ...b, loading: false, items: [], people: [] }
                : b,
            ),
          );
        } catch (err) {
          if (
            controller.signal.aborted ||
            !useSearchStore.getState().isCurrentSeq(seq)
          ) {
            return;
          }
          const msg = getLocalizedErrorMessage(parseAppError(err), locale);
          setBuckets((prev) =>
            prev.map((b) =>
              b.sourceId === src.id
                ? { ...b, loading: false, error: msg }
                : b,
            ),
          );
        }
      };

      await Promise.allSettled(sourcesToQuery.map(queryOneSource));
    },
    [
      abortInFlight,
      activeEnvId,
      addHistoryLocal,
      locale,
    ],
  );

  // Execute AI natural language single submit (`rex.nlsearch`)
  const executeAiSearch = useCallback(
    async (promptText: string, seq: number) => {
      abortInFlight();
      const trimmed = promptText.trim();
      if (!trimmed || !nlModule || nlModule.isDisabled) return;

      const controller = new AbortController();
      abortRef.current = controller;

      setAiState({ aiStatus: "loading", aiError: null, aiResults: [] });

      try {
        const res = await rexscriptSearch(
          nlModule.installId,
          trimmed,
          {
            language: locale === "en" ? "en" : "zh-CN",
            userId: primaryCatalog?.userId ?? "local",
          },
          locale === "en" ? "en" : "zh-CN",
        );
        if (
          controller.signal.aborted ||
          !useSearchStore.getState().isCurrentSeq(seq)
        ) {
          return;
        }
        setAiState({ aiStatus: "success", aiError: null, aiResults: res });
      } catch (err) {
        if (
          controller.signal.aborted ||
          !useSearchStore.getState().isCurrentSeq(seq)
        ) {
          return;
        }
        setAiState({
          aiStatus: "error",
          aiError: getLocalizedErrorMessage(parseAppError(err), locale),
          aiResults: [],
        });
      }
    },
    [abortInFlight, locale, nlModule, primaryCatalog?.userId, setAiState],
  );

  // Submit handler (used by Enter, Search button, History chip, AI example)
  const submitSearch = useCallback(
    (overrideText?: string, overrideMode?: SearchMode) => {
      const nextMode = overrideMode ?? mode;
      const text = overrideText !== undefined ? overrideText : query;
      setSuggestionsOpen(false);
      setHighlightedSugIdx(-1);

      const seq = commitQuery(text);
      if (nextMode === "ai") {
        void executeAiSearch(text, seq);
      } else {
        void executeStandardSearch(
          text,
          useSearchStore.getState().committedFilters,
          activeSources,
          seq,
        );
      }
    },
    [
      activeSources,
      commitQuery,
      executeAiSearch,
      executeStandardSearch,
      mode,
      query,
    ],
  );

  useEffect(() => {
    if (restoredSearch.current || catalogsLoading || modulesLoading) return;
    restoredSearch.current = true;
    const state = useSearchStore.getState();
    if (state.mode === "standard" &&
        (state.committedQuery.trim() || hasActiveSearchFilters(state.committedFilters))) {
      void executeStandardSearch(
        state.committedQuery,
        state.committedFilters,
        activeSources,
        nextRequestSeq(),
      );
    }
  }, [activeSources, catalogsLoading, executeStandardSearch, modulesLoading, nextRequestSeq]);

  useEffect(() => {
    if (!sourcePopOpen && !filterPanelOpen) return;
    const onEscape = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.key !== "Escape" || event.isComposing) return;
      event.preventDefault();
      if (filterPanelOpen) cancelDraftFilters();
      setFilterPanelOpen(false);
      setSourcePopOpen(false);
    };
    window.addEventListener("keydown", onEscape);
    return () => window.removeEventListener("keydown", onEscape);
  }, [cancelDraftFilters, filterPanelOpen, sourcePopOpen]);

  // Zero-query Trending query (prefer rex.tmdb trending, fallback to Drivemby latest)
  const isZeroQuery =
    mode === "standard" &&
    !committedQuery.trim() &&
    !hasActiveSearchFilters(committedFilters);

  const tmdbTrendingMod = useMemo(
    () => modules.find((m) => !m.isDisabled && m.widgetId === "rex.tmdb"),
    [modules],
  );
  const tmdbTrendingEntry = useMemo(
    () =>
      tmdbTrendingMod?.metadata.modules.find(
        (e) =>
          e.id.toLowerCase().includes("trend") ||
          e.functionName.toLowerCase().includes("trend"),
      ) ?? tmdbTrendingMod?.metadata.modules[0],
    [tmdbTrendingMod],
  );

  const trendingQuery = useQuery({
    queryKey: [
      "searchTrending",
      trendingWindow,
      tmdbTrendingMod?.installId ?? "",
      tmdbTrendingEntry?.id ?? "",
      primaryCatalog?.id ?? "",
      locale,
    ],
    enabled: isZeroQuery && (Boolean(tmdbTrendingMod) || Boolean(primaryCatalog?.id)),
    staleTime: 5 * 60_000,
    queryFn: async (): Promise<BoardItem[]> => {
      if (tmdbTrendingMod && tmdbTrendingEntry) {
        try {
          const list = await rexscriptList(
            tmdbTrendingMod.installId,
            tmdbTrendingEntry.id,
            { time_window: trendingWindow },
            locale === "en" ? "en" : "zh-CN",
          );
          if (list.length > 0) {
            return list
              .slice(0, 18)
              .map((raw, idx) =>
                adaptRexMediaItem(
                  raw,
                  tmdbTrendingMod.installId,
                  tmdbTrendingMod.widgetId,
                  { rank: idx + 1, sourceLabel: tmdbTrendingMod.title },
                ),
              );
          }
        } catch {
          // fallback to Drivemby latest
        }
      }
      if (primaryCatalog && primaryCatalog.authState === "ok") {
        const latest = await drivembyGetLatest(primaryCatalog.id, undefined, 18);
        return latest.map((it, idx) =>
          adaptDrivembyItem(it, locale, {
            rank: idx + 1,
            sourceLabel: primaryCatalog.name,
          }),
        );
      }
      return [];
    },
  });

  // Clear history with 4s Undo Toast (§5.2)
  const handleClearHistory = () => {
    const prevSnapshot = [...history];
    clearHistoryLocal();
    const timer = window.setTimeout(() => {
      if (isTauriRuntime()) {
        void searchHistoryClear(activeEnvId).catch(() => {});
      }
    }, 4000);
    pushToast({
      message: t.search.zeroQuery.historyCleared,
      tone: "info",
      durationMs: 4000,
      actionLabel: t.common.undo,
      onAction: () => {
        window.clearTimeout(timer);
        hydrateHistory(prevSnapshot);
      },
    });
  };

  const handleDeleteHistoryItem = (id: string) => {
    removeHistoryLocal(id);
    if (isTauriRuntime()) {
      void searchHistoryDelete(id).catch(() => {});
    }
  };

  // Source change helper: increments requestSeq & cancels previous request
  const handleSourceMutation = (nextSeq: number) => {
    abortInFlight();
    setNoSourceWarn(false);
    if (
      mode === "standard" &&
      (committedQuery.trim() || hasActiveSearchFilters(committedFilters))
    ) {
      const state = useSearchStore.getState();
      const nextActive = state.allSourcesSelected
        ? searchSources
        : searchSources.filter((s) => state.selectedSourceIds.includes(s.id));
      void executeStandardSearch(
        committedQuery,
        state.committedFilters,
        nextActive,
        nextSeq,
      );
    }
  };

  // Aggregate counts & by-type groups
  const totalResultsCount = useMemo(
    () =>
      buckets.reduce(
        (sum, b) => sum + b.items.length + b.people.length,
        0,
      ),
    [buckets],
  );
  const anyBucketLoading = buckets.some((b) => b.loading);

  const groupedByType = useMemo(() => {
    const movies: BoardItem[] = [];
    const shows: BoardItem[] = [];
    const people: BoardItem[] = [];
    const seen = new Set<string>();
    for (const b of buckets) {
      for (const it of b.items) {
        if (seen.has(it.key)) continue;
        seen.add(it.key);
        if (it.mediaKind === "series" || it.mediaKind === "episode") {
          shows.push(it);
        } else {
          movies.push(it);
        }
      }
      for (const p of b.people) {
        if (seen.has(p.key)) continue;
        seen.add(p.key);
        people.push(p);
      }
    }
    return { movies, shows, people };
  }, [buckets]);

  return (
    <div data-testid="search-page" className="rex-page-pad space-y-8 py-6">
      {/* Centered Header: Mode Switcher + 40px Search Box + Controls (§5.1) */}
      <div className="mx-auto flex w-full max-w-[640px] flex-col items-center gap-3">
        <SegmentedControl<SearchMode>
          size="sm"
          value={mode}
          onChange={(nextMode) => {
            abortInFlight();
            setMode(nextMode);
            setSourcePopOpen(false);
            setFilterPanelOpen(false);
          }}
          data-testid="search-mode-switch"
          options={[
            {
              value: "standard",
              label: t.search.modeStandard,
              icon: <SearchIcon size={13} />,
            },
            {
              value: "ai",
              label: t.search.modeAi,
              icon: <SparkleIcon size={13} />,
            },
          ]}
        />

        {/* Strictly 40px height, min(100%, 640px) width search box */}
        <div className="relative w-full max-w-[640px]">
          <div
            data-testid="search-box-wrapper"
            className="flex h-[40px] w-full items-center gap-2 rounded-[10px] border border-line bg-surface pl-3.5 pr-1.5 transition-all duration-[140ms] focus-within:border-accent focus-within:shadow-[0_0_0_3px_var(--accent-soft)]"
          >
            {mode === "ai" ? (
              <SparkleIcon size={16} className="shrink-0 text-accent" />
            ) : (
              <SearchIcon size={16} className="shrink-0 text-fg-subtle" />
            )}

            <input
              ref={inputRef}
              type="text"
              role="combobox"
              aria-expanded={suggestionsOpen && suggestionItems.length > 0}
              aria-controls={suggestionsOpen ? listboxId : undefined}
              aria-activedescendant={
                suggestionsOpen && highlightedSugIdx >= 0
                  ? `${listboxId}-item-${highlightedSugIdx}`
                  : undefined
              }
              data-testid="search-input"
              value={query}
              placeholder={
                mode === "ai" ? t.search.aiPlaceholder : t.search.placeholder
              }
              onFocus={() => {
                window.clearTimeout(blurTimeout.current);
                if (mode === "standard" && suggestionItems.length > 0) {
                  setSuggestionsOpen(true);
                }
              }}
              onBlur={() => {
                window.clearTimeout(blurTimeout.current);
                blurTimeout.current = window.setTimeout(() => setSuggestionsOpen(false), 140);
              }}
              onCompositionStart={() => {
                composingRef.current = true;
              }}
              onCompositionEnd={(e) => {
                composingRef.current = false;
                setQuery(e.currentTarget.value);
              }}
              onChange={(e) => {
                const val = e.target.value;
                setQuery(val);
                if (mode === "standard") {
                  setSuggestionsOpen(true);
                  setHighlightedSugIdx(-1);
                }
              }}
              onKeyDown={(e) => {
                // Double IME composition guard (§5.1)
                if (
                  composingRef.current ||
                  e.nativeEvent.isComposing ||
                  e.keyCode === 229
                ) {
                  return;
                }

                // Layered Esc (§5.1): 1) close topmost popover/dropdown -> 2) clear input -> 3) blur
                if (e.key === "Escape") {
                  e.preventDefault();
                  e.stopPropagation();
                  if (suggestionsOpen && suggestionItems.length > 0) {
                    setSuggestionsOpen(false);
                    setHighlightedSugIdx(-1);
                    return;
                  }
                  if (filterPanelOpen) {
                    cancelDraftFilters();
                    setFilterPanelOpen(false);
                    return;
                  }
                  if (sourcePopOpen) {
                    setSourcePopOpen(false);
                    return;
                  }
                  if (query.length > 0) {
                    abortInFlight();
                    clearQuery();
                    setBuckets([]);
                    return;
                  }
                  inputRef.current?.blur();
                  return;
                }

                // Arrow navigation inside suggestions dropdown
                if (
                  mode === "standard" &&
                  suggestionsOpen &&
                  suggestionItems.length > 0
                ) {
                  if (e.key === "ArrowDown") {
                    e.preventDefault();
                    setHighlightedSugIdx((idx) =>
                      idx + 1 >= suggestionItems.length ? 0 : idx + 1,
                    );
                    return;
                  }
                  if (e.key === "ArrowUp") {
                    e.preventDefault();
                    setHighlightedSugIdx((idx) =>
                      idx <= 0 ? suggestionItems.length - 1 : idx - 1,
                    );
                    return;
                  }
                }

                if (e.key === "Enter") {
                  e.preventDefault();
                  if (
                    mode === "standard" &&
                    suggestionsOpen &&
                    highlightedSugIdx >= 0 &&
                    suggestionItems[highlightedSugIdx]
                  ) {
                    submitSearch(suggestionItems[highlightedSugIdx].query);
                  } else {
                    submitSearch();
                  }
                }
              }}
              className="h-full min-w-0 flex-1 bg-transparent text-[14px] text-fg placeholder:text-fg-subtle focus:outline-none"
            />

            {query && (
              <button
                type="button"
                aria-label={t.common.close}
                onClick={() => {
                  abortInFlight();
                  clearQuery();
                  setBuckets([]);
                  inputRef.current?.focus();
                }}
                className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-full text-fg-muted hover:bg-group hover:text-fg"
              >
                <CloseIcon size={13} />
              </button>
            )}

            <Button
              variant="primary"
              size="sm"
              className="h-7 px-3 text-[12px]"
              onClick={() => submitSearch()}
              data-testid="search-submit-btn"
            >
              {mode === "ai" ? t.search.aiSubmit : t.search.submit}
            </Button>
          </div>

          {/* History / Suggestion Dropdown (`aria-activedescendant`) */}
          {mode === "standard" &&
            suggestionsOpen &&
            suggestionItems.length > 0 && (
              <div
                id={listboxId}
                role="listbox"
                data-testid="search-suggestions-listbox"
                className="rex-glass rex-popover-in absolute inset-x-0 top-[46px] z-40 rounded-card p-1.5"
              >
                {suggestionItems.map((h, idx) => {
                  const highlighted = idx === highlightedSugIdx;
                  return (
                    <button
                      key={h.id}
                      id={`${listboxId}-item-${idx}`}
                      role="option"
                      aria-selected={highlighted}
                      type="button"
                      onMouseDown={(e) => {
                        e.preventDefault();
                        submitSearch(h.query);
                      }}
                      onMouseEnter={() => setHighlightedSugIdx(idx)}
                      className={`flex h-9 w-full cursor-pointer items-center gap-2.5 rounded-control px-2.5 text-left text-[14px] transition-colors ${
                        highlighted
                          ? "bg-accent-soft text-accent"
                          : "text-fg hover:bg-group"
                      }`}
                    >
                      <ClockIcon size={14} className="shrink-0 opacity-70" />
                      <span className="truncate">{h.query}</span>
                    </button>
                  );
                })}
              </div>
            )}
        </div>

        {/* Standard Mode Controls Row: Source Picker + Filters + Save as Home Section */}
        {mode === "standard" && (
          <div className="flex w-full flex-wrap items-center justify-center gap-2">
            <SearchSourcePicker
              sources={searchSources}
              allSelected={allSourcesSelected}
              selectedIds={selectedSourceIds}
              open={sourcePopOpen}
              onOpenChange={(next) => {
                setSourcePopOpen(next);
                if (next) setFilterPanelOpen(false);
              }}
              onToggleSource={(id) => {
                const seq = toggleSourceId(id, allSourceIds);
                handleSourceMutation(seq);
              }}
              onSelectAll={() => {
                const seq = selectAllSources(allSourceIds);
                handleSourceMutation(seq);
              }}
              onClearAll={() => {
                const seq = clearAllSources();
                handleSourceMutation(seq);
              }}
              triggerRef={sourceBtnRef}
            />

            <SearchFilterBar
              draftFilters={draftFilters}
              committedFilters={committedFilters}
              committedQuery={committedQuery}
              selectedSourceIds={activeSources.map((s) => s.id)}
              supportsRegionLanguage={supportsRegionLanguage}
              panelOpen={filterPanelOpen}
              onPanelOpenChange={(next) => {
                setFilterPanelOpen(next);
                if (next) setSourcePopOpen(false);
              }}
              onUpdateDraft={setDraftFilters}
              onApplyDraft={() => {
                const seq = commitDraftFilters();
                const nextFilters = useSearchStore.getState().committedFilters;
                void executeStandardSearch(
                  committedQuery || query,
                  nextFilters,
                  activeSources,
                  seq,
                );
              }}
              onCancelDraft={cancelDraftFilters}
              onResetDraft={resetDraftFilters}
              onResetAll={() => {
                const seq = resetAllFilters();
                if (committedQuery.trim()) {
                  void executeStandardSearch(
                    committedQuery,
                    useSearchStore.getState().committedFilters,
                    activeSources,
                    seq,
                  );
                } else {
                  setBuckets([]);
                }
              }}
            />
          </div>
        )}

        {/* No-source warning (§5.3) */}
        {mode === "standard" && noSourceWarn && (
          <InlineBanner tone="warning" className="w-full">
            {t.search.noSourceSelected}
          </InlineBanner>
        )}
      </div>

      {/* Mode 2: Natural Language AI Search */}
      {mode === "ai" ? (
        <AiSearchPanel
          nlModule={nlModule}
          status={aiStatus}
          error={aiError}
          results={aiResults}
          lastQuery={committedQuery}
          onSelectExample={(prompt) => {
            setQuery(prompt);
            submitSearch(prompt, "ai");
          }}
          onCancel={() => {
            abortInFlight();
            nextRequestSeq();
            setAiState({ aiStatus: "idle", aiError: null });
          }}
          onRetry={() => submitSearch(committedQuery || query, "ai")}
          onSwitchToStandard={(keepQuery) => {
            abortInFlight();
            setMode("standard");
            if (keepQuery && (committedQuery || query).trim()) {
              submitSearch(committedQuery || query, "standard");
            }
          }}
          onOpenItem={actions.handleOpenItem}
        />
      ) : isZeroQuery ? (
        /* Zero-Query View (max-w 1120px centered, §5.2) */
        <div
          data-testid="search-zero-query"
          className="mx-auto max-w-[1120px] space-y-8"
        >
          {/* 1. Search History */}
          {history.length > 0 && (
            <section className="space-y-3">
              <div className="flex items-center justify-between gap-3">
                <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
                  {t.search.zeroQuery.history}
                </h2>
                <Button
                  variant="ghost"
                  size="sm"
                  leftIcon={<TrashIcon size={13} />}
                  onClick={handleClearHistory}
                >
                  {t.search.zeroQuery.clearHistory}
                </Button>
              </div>
              <div className="flex flex-wrap gap-2">
                {history.map((h) => (
                  <div
                    key={h.id}
                    className="inline-flex h-8 items-center gap-1 rounded-full border border-line bg-surface pl-3 pr-1.5 text-[14px] text-fg transition-colors hover:border-line-strong"
                  >
                    <button
                      type="button"
                      onClick={() => submitSearch(h.query)}
                      className="cursor-pointer truncate max-w-[200px] font-medium hover:text-accent"
                    >
                      {h.query}
                    </button>
                    <button
                      type="button"
                      aria-label={t.common.delete}
                      onClick={() => handleDeleteHistoryItem(h.id)}
                      className="flex h-5 w-5 cursor-pointer items-center justify-center rounded-full text-fg-subtle hover:bg-group hover:text-fg"
                    >
                      <CloseIcon size={11} />
                    </button>
                  </div>
                ))}
              </div>
            </section>
          )}

          {/* 2. Recent Opened (112x168 posters or 64px person circles) */}
          {recentOpened.length > 0 && (
            <section className="space-y-3">
              <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
                {t.search.zeroQuery.recentOpened}
              </h2>
              <div className="rex-rail-scroll flex gap-4 overflow-x-auto pb-2 pt-1">
                {recentOpened.map((item) => {
                  const isPerson = item.kind === "person";
                  const resolvedImg = resolveRexImageUrl(item.posterUrl);
                  return (
                    <button
                      key={item.key}
                      type="button"
                      onClick={() => {
                        if (isPerson && item.personId) {
                          push(
                            {
                              name: "person",
                              personId: item.personId,
                              personName: item.title,
                              nameLabel: item.title,
                              catalogId: item.catalogId,
                              installId: item.installId,
                              avatarUrl: item.posterUrl ?? undefined,
                            },
                            { scrollTop: getScrollTop() },
                          );
                        } else if (item.installId && item.itemId) {
                          push({
                            name: "detail",
                            itemId: item.itemId,
                            rexscriptItem: item.rexscriptItem ?? {
                              installId: item.installId,
                              item: {
                                id: item.itemId,
                                type: "media",
                                title: item.title,
                                coverUrl: item.posterUrl ?? undefined,
                                releaseDate: /^\d{4}$/.test(item.subtitle ?? "") ? item.subtitle : undefined,
                              },
                            },
                          }, { scrollTop: getScrollTop() });
                        } else if (item.catalogId && item.itemId && !item.catalogId.startsWith("rexscript:")) {
                          push(
                            {
                              name: "detail",
                              catalogId: item.catalogId,
                              itemId: item.itemId,
                            },
                            { scrollTop: getScrollTop() },
                          );
                        }
                      }}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        setRecentCtxMenu({
                          point: { x: e.clientX, y: e.clientY },
                          item,
                        });
                      }}
                      className={`group shrink-0 cursor-pointer text-left ${
                        isPerson ? "w-[88px] text-center" : "w-[112px]"
                      }`}
                    >
                      {isPerson ? (
                        <div className="mx-auto flex h-[64px] w-[64px] items-center justify-center overflow-hidden rounded-full border border-line bg-group group-hover:border-line-strong">
                          {resolvedImg ? (
                            <img
                              src={resolvedImg}
                              alt={item.title}
                              className="h-full w-full object-cover"
                            />
                          ) : (
                            <UserIcon size={24} className="text-fg-subtle" />
                          )}
                        </div>
                      ) : (
                        <div className="h-[168px] w-[112px] overflow-hidden rounded-card border border-line bg-group group-hover:border-line-strong">
                          <RexImage
                            src={item.posterUrl}
                            alt={item.title}
                            fallbackTitle={item.title}
                            fallbackMode="poster"
                            className="object-cover"
                          />
                        </div>
                      )}
                      <div className="mt-1.5 truncate text-[12px] font-semibold text-fg group-hover:text-accent">
                        {item.title}
                      </div>
                      {item.subtitle && (
                        <div className="truncate text-[12px] text-fg-muted tabular-nums">
                          {item.subtitle}
                        </div>
                      )}
                    </button>
                  );
                })}
              </div>
            </section>
          )}

          {/* 3. Trending (Today / This Week) */}
          {(trendingQuery.isPending ||
            (trendingQuery.data && trendingQuery.data.length > 0)) && (
            <section className="space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
                  {t.search.zeroQuery.trending}
                </h2>
                <SegmentedControl<"day" | "week">
                  size="sm"
                  value={trendingWindow}
                  onChange={setTrendingWindow}
                  options={[
                    { value: "day", label: t.search.zeroQuery.today },
                    { value: "week", label: t.search.zeroQuery.thisWeek },
                  ]}
                />
              </div>

              {trendingQuery.isPending ? (
                <div className="grid grid-cols-[repeat(auto-fill,minmax(148px,1fr))] gap-4">
                  {Array.from({ length: 12 }).map((_, i) => (
                    <div key={i} className="space-y-2">
                      <Skeleton className="aspect-[2/3] w-full rounded-card" />
                      <Skeleton className="h-4 w-3/4" />
                    </div>
                  ))}
                </div>
              ) : (
                <div className="grid grid-cols-[repeat(auto-fill,minmax(148px,1fr))] gap-4">
                  {(trendingQuery.data ?? []).map((item) => (
                    <BoardPosterTile
                      key={item.key}
                      item={item}
                      onOpenItem={actions.handleOpenItem}
                      onPlayItem={(it) => void actions.handlePlayItem(it)}
                      className="w-full"
                    />
                  ))}
                </div>
              )}
            </section>
          )}
        </div>
      ) : (
        /* Standard Search Results View (§5.5) */
        <div
          data-testid="search-results-view"
          className="mx-auto max-w-[1280px] space-y-6"
        >
          {/* Results Summary + Group By Switch */}
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="text-[14px] font-medium text-fg-muted tabular-nums">
              {fmt(t.search.results.summary, { count: totalResultsCount })}
            </div>
            <SegmentedControl<"bySource" | "byType">
              size="sm"
              value={resultView}
              onChange={setResultView}
              options={[
                { value: "bySource", label: t.search.results.groupBySource },
                { value: "byType", label: t.search.results.groupByType },
              ]}
            />
          </div>

          {!anyBucketLoading &&
          totalResultsCount === 0 &&
          buckets.every((b) => !b.error) ? (
            <EmptyState
              illustration={<EmptyFilmIllustration />}
              title={t.search.results.emptyTitle}
              description={t.search.results.emptyDesc}
            />
          ) : resultView === "bySource" ? (
            <div className="space-y-8">
              {buckets.map((bucket) => (
                <section key={bucket.sourceId} className="space-y-3">
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
                        {bucket.sourceLabel}
                      </h2>
                      {!bucket.loading && !bucket.error && (
                        <SpecBadge>
                          {bucket.items.length + bucket.people.length}
                        </SpecBadge>
                      )}
                    </div>
                  </div>

                  {bucket.loading ? (
                    <div className="grid grid-cols-[repeat(auto-fill,minmax(148px,1fr))] gap-4">
                      {Array.from({ length: 6 }).map((_, i) => (
                        <div key={i} className="space-y-2">
                          <Skeleton className="aspect-[2/3] w-full rounded-card" />
                          <Skeleton className="h-4 w-3/4" />
                        </div>
                      ))}
                    </div>
                  ) : bucket.error ? (
                    <InlineBanner
                      tone="danger"
                      icon={<AlertCircleIcon size={16} />}
                      action={
                        <Button
                          variant="secondary"
                          size="sm"
                          leftIcon={<RefreshIcon size={13} />}
                          onClick={() => submitSearch(committedQuery)}
                        >
                          {t.common.retry}
                        </Button>
                      }
                    >
                      {fmt(t.search.results.sourceError, {
                        name: bucket.sourceLabel,
                      })}
                      {bucket.error ? ` · ${bucket.error}` : ""}
                    </InlineBanner>
                  ) : bucket.items.length === 0 && bucket.people.length === 0 ? (
                    <div className="rounded-card border border-line bg-surface px-4 py-3 text-[14px] text-fg-muted">
                      {t.search.results.emptyTitle}
                    </div>
                  ) : (
                    <div className="space-y-5">
                      {bucket.items.length > 0 && (
                        <div className="grid grid-cols-[repeat(auto-fill,minmax(148px,1fr))] gap-4">
                          {bucket.items.slice(0, 12).map((item) => (
                            <BoardPosterTile
                              key={item.key}
                              item={item}
                              onOpenItem={actions.handleOpenItem}
                              onPlayItem={(it) => void actions.handlePlayItem(it)}
                              className="w-full"
                            />
                          ))}
                        </div>
                      )}

                      {bucket.people.length > 0 && (
                        <BoardHorizontalRail
                          ariaLabel={t.search.results.people}
                          arrowTop={44}
                        >
                          {bucket.people.map((person) => {
                            const avatar = resolveRexImageUrl(person.posterUrl);
                            return (
                              <button
                                key={person.key}
                                type="button"
                                data-board-card="true"
                                onClick={() => actions.handleOpenItem(person)}
                                className="group w-[104px] shrink-0 snap-start cursor-pointer text-center"
                              >
                                <div className="mx-auto flex h-[88px] w-[88px] items-center justify-center overflow-hidden rounded-full border border-line bg-group group-hover:border-line-strong">
                                  {avatar ? (
                                    <img
                                      src={avatar}
                                      alt={person.title}
                                      className="h-full w-full object-cover"
                                    />
                                  ) : (
                                    <UserIcon size={28} className="text-fg-subtle" />
                                  )}
                                </div>
                                <div className="mt-2 truncate text-[14px] font-semibold text-fg group-hover:text-accent">
                                  {person.title}
                                </div>
                                {person.subtitle && (
                                  <div className="truncate text-[12px] text-fg-muted">
                                    {person.subtitle}
                                  </div>
                                )}
                              </button>
                            );
                          })}
                        </BoardHorizontalRail>
                      )}
                    </div>
                  )}
                </section>
              ))}
            </div>
          ) : (
            /* Group by Type: Movies / Shows / People */
            <div className="space-y-8">
              {groupedByType.movies.length > 0 && (
                <section className="space-y-3">
                  <div className="flex items-center gap-2">
                    <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
                      {t.search.results.movies}
                    </h2>
                    <SpecBadge>{groupedByType.movies.length}</SpecBadge>
                  </div>
                  <div className="grid grid-cols-[repeat(auto-fill,minmax(148px,1fr))] gap-4">
                    {groupedByType.movies.map((item) => (
                      <BoardPosterTile
                        key={item.key}
                        item={item}
                        showSourceLabel
                        onOpenItem={actions.handleOpenItem}
                        onPlayItem={(it) => void actions.handlePlayItem(it)}
                        className="w-full"
                      />
                    ))}
                  </div>
                </section>
              )}

              {groupedByType.shows.length > 0 && (
                <section className="space-y-3">
                  <div className="flex items-center gap-2">
                    <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
                      {t.search.results.shows}
                    </h2>
                    <SpecBadge>{groupedByType.shows.length}</SpecBadge>
                  </div>
                  <div className="grid grid-cols-[repeat(auto-fill,minmax(148px,1fr))] gap-4">
                    {groupedByType.shows.map((item) => (
                      <BoardPosterTile
                        key={item.key}
                        item={item}
                        showSourceLabel
                        onOpenItem={actions.handleOpenItem}
                        onPlayItem={(it) => void actions.handlePlayItem(it)}
                        className="w-full"
                      />
                    ))}
                  </div>
                </section>
              )}

              {groupedByType.people.length > 0 && (
                <section className="space-y-3">
                  <div className="flex items-center gap-2">
                    <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
                      {t.search.results.people}
                    </h2>
                    <SpecBadge>{groupedByType.people.length}</SpecBadge>
                  </div>
                  <div className="grid grid-cols-[repeat(auto-fill,minmax(112px,1fr))] gap-4">
                    {groupedByType.people.map((person) => {
                      const avatar = resolveRexImageUrl(person.posterUrl);
                      return (
                        <button
                          key={person.key}
                          type="button"
                          onClick={() => actions.handleOpenItem(person)}
                          className="group flex cursor-pointer flex-col items-center text-center"
                        >
                          <div className="flex h-[88px] w-[88px] items-center justify-center overflow-hidden rounded-full border border-line bg-group group-hover:border-line-strong">
                            {avatar ? (
                              <img
                                src={avatar}
                                alt={person.title}
                                className="h-full w-full object-cover"
                              />
                            ) : (
                              <UserIcon size={28} className="text-fg-subtle" />
                            )}
                          </div>
                          <div className="mt-2 w-full truncate text-[14px] font-semibold text-fg group-hover:text-accent">
                            {person.title}
                          </div>
                          {person.subtitle && (
                            <div className="w-full truncate text-[12px] text-fg-muted">
                              {person.subtitle}
                            </div>
                          )}
                        </button>
                      );
                    })}
                  </div>
                </section>
              )}
            </div>
          )}
        </div>
      )}

      {/* Recent Opened Context Menu */}
      <FloatingMenu
        open={Boolean(recentCtxMenu)}
        onClose={() => setRecentCtxMenu(null)}
        point={recentCtxMenu?.point ?? null}
        items={
          recentCtxMenu
            ? [
                {
                  id: "remove",
                  label: t.common.delete,
                  icon: <TrashIcon size={14} />,
                  danger: true,
                  onSelect: () => removeRecentOpened(recentCtxMenu.item.key),
                },
              ]
            : []
        }
      />
    </div>
  );
}
