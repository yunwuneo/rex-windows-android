import {
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { patchCachedItemUserData } from "@/data/eventBridge";
import { qk } from "@/data/keys";
import {
  appGetAboutInfo,
  boardList,
  cacheGetStats,
  downloadList,
  drivembyCatalogList,
  drivembyGetEpisodes,
  drivembyGetGenres,
  drivembyGetItem,
  drivembyGetItems,
  drivembyGetLatest,
  drivembyGetNextUp,
  drivembyGetPersonDetail,
  drivembyGetPersonItems,
  drivembyGetPlaybackHistory,
  drivembyGetPlaybackInfo,
  drivembyGetResume,
  drivembyGetSeasons,
  drivembyGetSimilar,
  drivembyGetUpcoming,
  drivembyGetViews,
  drivembyGetWatchlist,
  drivembyHideFromResume,
  drivembySetFavorite,
  drivembySetPlayed,
  drivembySetWatchlist,
  environmentList,
  feedbackList,
  localFolderList,
  rawFilesList,
  reminderList,
  rexscriptGetTmdbConfig,
  rexscriptList,
  rexscriptListModules,
  rexscriptListSources,
  rexscriptSearch,
  searchHistoryList,
  serviceConfigGet,
  serviceConfigList,
  smbShareList,
  subscriptionList,
  windowGetState,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import type {
  CatalogView,
  ItemDto,
  ItemListDto,
  ItemsQueryParams,
  TicksStr,
  UserDataDto,
} from "@/types/phase1";
import type {
  RawFilesListRequest,
  ReminderStatus,
  ServiceKind,
  SubscriptionStatus,
} from "@/types/phase4";

export function useCatalogs() {
  return useQuery({
    queryKey: qk.catalogs(),
    queryFn: drivembyCatalogList,
    staleTime: 60_000,
  });
}

export function usePrimaryCatalog(): {
  catalog: CatalogView | undefined;
  catalogs: CatalogView[];
  isLoading: boolean;
} {
  const { data: catalogs = [], isPending } = useCatalogs();
  const defaultId = useAppStore(
    (s) => s.settingsMap["library.defaultCatalogId"]?.value,
  );
  const catalog =
    catalogs.find((c) => c.id === defaultId) ??
    catalogs.find((c) => c.authState === "ok") ??
    catalogs[0];
  return { catalog, catalogs, isLoading: isPending };
}

export function useSmbShares() {
  return useQuery({
    queryKey: qk.smbShares(),
    queryFn: smbShareList,
    staleTime: 60_000,
  });
}

export function useDrivembyViews(catalogId?: string) {
  return useQuery({
    queryKey: qk.views(catalogId ?? ""),
    queryFn: () => drivembyGetViews(catalogId!),
    enabled: Boolean(catalogId),
    staleTime: 5 * 60_000,
  });
}

export function useDrivembyItemsInfinite(
  catalogId: string | undefined,
  baseParams: Omit<ItemsQueryParams, "startIndex" | "limit">,
  limit = 60,
  enabled = true,
) {
  return useInfiniteQuery({
    queryKey: qk.items(catalogId ?? "", { ...baseParams, limit }),
    queryFn: ({ pageParam = 0 }) =>
      drivembyGetItems(catalogId!, {
        ...baseParams,
        startIndex: pageParam as number,
        limit,
      }),
    initialPageParam: 0,
    getNextPageParam: (lastPage, allPages) => {
      const loaded = allPages.reduce((sum, p) => sum + p.items.length, 0);
      if (lastPage.items.length === 0 || loaded >= lastPage.totalRecordCount) {
        return undefined;
      }
      return loaded;
    },
    enabled: Boolean(catalogId) && enabled,
    placeholderData: (prev) => prev,
  });
}

export function useDrivembyItem(
  catalogId: string | undefined,
  itemId: string | undefined,
  seedItem?: ItemDto,
) {
  const recordDrives = useAppStore((s) => s.recordDiscoveredDrives);
  return useQuery({
    queryKey: qk.item(catalogId ?? "", itemId ?? ""),
    queryFn: async () => {
      const item = await drivembyGetItem(catalogId!, itemId!);
      const drives = item.mediaSources
        .map((m) => m.originDrive)
        .filter((d): d is string => Boolean(d));
      if (drives.length > 0) {
        recordDrives(catalogId!, drives);
      }
      return item;
    },
    enabled: Boolean(catalogId && itemId),
    placeholderData: seedItem,
  });
}

export function useDrivembyPlaybackInfo(
  catalogId: string | undefined,
  itemId: string | undefined,
  enabled = true,
) {
  const recordDrives = useAppStore((s) => s.recordDiscoveredDrives);
  return useQuery({
    queryKey: qk.playbackInfo(catalogId ?? "", itemId ?? ""),
    queryFn: async () => {
      const info = await drivembyGetPlaybackInfo(catalogId!, itemId!);
      const drives = info.mediaSources
        .map((m) => m.originDrive)
        .filter((d): d is string => Boolean(d));
      if (drives.length > 0 && catalogId) {
        recordDrives(catalogId, drives);
      }
      return info;
    },
    enabled: Boolean(catalogId && itemId) && enabled,
    staleTime: 60_000,
  });
}

export function useDrivembySeasons(
  catalogId: string | undefined,
  seriesId: string | undefined,
  enabled = true,
) {
  return useQuery({
    queryKey: qk.seasons(catalogId ?? "", seriesId ?? ""),
    queryFn: () => drivembyGetSeasons(catalogId!, seriesId!),
    enabled: Boolean(catalogId && seriesId) && enabled,
    staleTime: 5 * 60_000,
  });
}

export function useDrivembyEpisodes(
  catalogId: string | undefined,
  seriesId: string | undefined,
  seasonId: string | undefined,
  enabled = true,
) {
  return useQuery({
    queryKey: qk.episodes(catalogId ?? "", seriesId ?? "", seasonId),
    queryFn: () =>
      drivembyGetEpisodes(catalogId!, seriesId!, {
        seasonId,
      }),
    enabled: Boolean(catalogId && seriesId && seasonId) && enabled,
    placeholderData: (prev) => prev,
  });
}

export function useDrivembyResume(catalogId?: string, limit = 48) {
  return useQuery({
    queryKey: qk.resume(catalogId ?? ""),
    queryFn: () => drivembyGetResume(catalogId!, 0, limit),
    enabled: Boolean(catalogId),
  });
}

export function useDrivembyNextUp(
  catalogId?: string,
  seriesId?: string,
  limit = 24,
) {
  return useQuery({
    queryKey: qk.nextUp(catalogId ?? "", seriesId),
    queryFn: () => drivembyGetNextUp(catalogId!, seriesId, limit),
    enabled: Boolean(catalogId),
  });
}

export function useDrivembyLatest(
  catalogId?: string,
  parentId?: string,
  limit = 24,
) {
  return useQuery({
    queryKey: qk.latest(catalogId ?? "", parentId),
    queryFn: () => drivembyGetLatest(catalogId!, parentId, limit),
    enabled: Boolean(catalogId),
  });
}

export function useDrivembyWatchlist(
  catalogId: string | undefined,
  params?: ItemsQueryParams,
) {
  return useQuery({
    queryKey: qk.watchlist(catalogId ?? "", params),
    queryFn: () => drivembyGetWatchlist(catalogId!, params),
    enabled: Boolean(catalogId),
    placeholderData: (prev) => prev,
  });
}

export function useDrivembyFavorites(
  catalogId: string | undefined,
  params?: ItemsQueryParams,
) {
  return useQuery({
    queryKey: qk.favorites(catalogId ?? "", params),
    queryFn: () =>
      drivembyGetItems(catalogId!, {
        isFavorite: true,
        recursive: true,
        includeItemTypes: params?.includeItemTypes ?? ["Movie", "Series"],
        sortBy: params?.sortBy ?? ["DateCreated"],
        sortOrder: params?.sortOrder ?? "Descending",
        limit: params?.limit ?? 100,
      }),
    enabled: Boolean(catalogId),
    placeholderData: (prev) => prev,
  });
}

export function useDrivembyHistoryInfinite(
  catalogId: string | undefined,
  searchTerm?: string,
  limit = 50,
) {
  return useInfiniteQuery({
    queryKey: qk.history(catalogId ?? "", searchTerm),
    queryFn: ({ pageParam }) =>
      drivembyGetPlaybackHistory({
        catalogId: catalogId!,
        cursor: (pageParam as string | undefined) ?? undefined,
        limit,
        searchTerm: searchTerm?.trim() || undefined,
      }),
    initialPageParam: undefined as string | undefined,
    getNextPageParam: (lastPage) => lastPage.nextCursor ?? undefined,
    enabled: Boolean(catalogId),
  });
}

// ---------------------------------------------------------------------------
// Optimistic UserData Mutations
// ---------------------------------------------------------------------------

export function useToggleFavorite() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      catalogId,
      itemId,
      favorite,
    }: {
      catalogId: string;
      itemId: string;
      favorite: boolean;
    }) => drivembySetFavorite(catalogId, itemId, favorite),
    onMutate: async ({ catalogId, itemId, favorite }) => {
      patchCachedItemUserData(catalogId, itemId, (prev) => ({
        ...prev,
        isFavorite: favorite,
      }));
    },
    onError: (_err, { catalogId, itemId, favorite }) => {
      patchCachedItemUserData(catalogId, itemId, (prev) => ({
        ...prev,
        isFavorite: !favorite,
      }));
    },
    onSuccess: (userData, { catalogId, itemId }) => {
      patchCachedItemUserData(catalogId, itemId, () => userData);
      void qc.invalidateQueries({
        queryKey: ["favorites", catalogId],
        refetchType: "active",
      });
    },
  });
}

export function useToggleWatchlist() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      catalogId,
      itemId,
      watchlisted,
    }: {
      catalogId: string;
      itemId: string;
      watchlisted: boolean;
    }) => drivembySetWatchlist(catalogId, itemId, watchlisted),
    onMutate: async ({ catalogId, itemId, watchlisted }) => {
      patchCachedItemUserData(catalogId, itemId, (prev) => ({
        ...prev,
        isWatchlisted: watchlisted,
      }));
    },
    onError: (_err, { catalogId, itemId, watchlisted }) => {
      patchCachedItemUserData(catalogId, itemId, (prev) => ({
        ...prev,
        isWatchlisted: !watchlisted,
      }));
    },
    onSuccess: (userData, { catalogId, itemId }) => {
      patchCachedItemUserData(catalogId, itemId, () => userData);
      void qc.invalidateQueries({
        queryKey: ["watchlist", catalogId],
        refetchType: "active",
      });
    },
  });
}

export function useTogglePlayed() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      catalogId,
      itemId,
      played,
    }: {
      catalogId: string;
      itemId: string;
      played: boolean;
    }) => drivembySetPlayed(catalogId, itemId, played),
    onMutate: async ({ catalogId, itemId, played }) => {
      let prevSnapshot: UserDataDto | undefined;
      patchCachedItemUserData(catalogId, itemId, (prev) => {
        if (!prevSnapshot) {
          prevSnapshot = { ...prev };
        }
        return {
          ...prev,
          played,
          playbackPositionTicks: played
            ? ("0" as TicksStr)
            : prev.playbackPositionTicks,
          playedPercentage: played ? 100 : prev.playedPercentage,
        };
      });
      return { prevSnapshot };
    },
    onError: (_err, { catalogId, itemId, played }, ctx) => {
      patchCachedItemUserData(catalogId, itemId, (prev) =>
        ctx?.prevSnapshot
          ? { ...ctx.prevSnapshot }
          : {
              ...prev,
              played: !played,
            },
      );
    },
    onSuccess: (userData, { catalogId, itemId }) => {
      patchCachedItemUserData(catalogId, itemId, () => userData);
      void qc.invalidateQueries({
        queryKey: ["resume", catalogId],
        refetchType: "active",
      });
      void qc.invalidateQueries({
        queryKey: ["nextUp", catalogId],
        refetchType: "active",
      });
    },
  });
}

export function useHideFromResume() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      catalogId,
      itemId,
      hide,
    }: {
      catalogId: string;
      itemId: string;
      hide: boolean;
    }) => drivembyHideFromResume(catalogId, itemId, hide),
    onMutate: async ({ catalogId, itemId, hide }) => {
      const prevResume = qc.getQueryData<ItemListDto>(qk.resume(catalogId));
      if (hide && prevResume) {
        qc.setQueryData<ItemListDto>(qk.resume(catalogId), {
          ...prevResume,
          items: prevResume.items.filter((i) => i.id !== itemId),
          totalRecordCount: Math.max(0, prevResume.totalRecordCount - 1),
        });
      }
      return { prevResume };
    },
    onError: (_err, { catalogId }, ctx) => {
      if (ctx?.prevResume) {
        qc.setQueryData(qk.resume(catalogId), ctx.prevResume);
      }
    },
    onSuccess: (_ud, { catalogId }) => {
      void qc.invalidateQueries({
        queryKey: qk.resume(catalogId),
        refetchType: "active",
      });
    },
  });
}

// ---------------------------------------------------------------------------
// Phase 4: Environments & Home Boards Hooks
// ---------------------------------------------------------------------------

export function useEnvironments() {
  return useQuery({
    queryKey: qk.environments(),
    queryFn: async () => {
      const list = await environmentList();
      if (list.length > 0) {
        const activeFromSettings = useAppStore.getState().settingsMap[
          "interface.activeEnvironmentId"
        ]?.value;
        useEnvironmentStore
          .getState()
          .hydrateEnvironments(
            list,
            typeof activeFromSettings === "string"
              ? activeFromSettings
              : undefined,
          );
      }
      return list;
    },
    staleTime: 60_000,
  });
}

export function useBoards(environmentId?: string) {
  return useQuery({
    queryKey: qk.boards(environmentId ?? ""),
    queryFn: async () => {
      const list = await boardList(environmentId!);
      if (list.length > 0) {
        useEnvironmentStore.getState().hydrateBoards(environmentId!, list);
      }
      return list;
    },
    enabled: Boolean(environmentId),
    staleTime: 30_000,
  });
}

// ---------------------------------------------------------------------------
// Phase 4: Drivemby Incremental Queries (P4-B9 graceful degradation)
// ---------------------------------------------------------------------------

export function useDrivembySimilar(
  catalogId: string | undefined,
  itemId: string | undefined,
  limit = 20,
  enabled = true,
) {
  return useQuery({
    queryKey: qk.similar(catalogId ?? "", itemId ?? "", limit),
    queryFn: () => drivembyGetSimilar(catalogId!, itemId!, limit),
    enabled: Boolean(catalogId && itemId) && enabled,
    staleTime: 10 * 60_000,
  });
}

export function useDrivembyPersonDetail(
  catalogId: string | undefined,
  personId: string | undefined,
  enabled = true,
) {
  return useQuery({
    queryKey: qk.personDetail(catalogId ?? "", personId ?? ""),
    queryFn: () => drivembyGetPersonDetail(catalogId!, personId!),
    enabled: Boolean(catalogId && personId) && enabled,
    staleTime: 30 * 60_000,
  });
}

export function useDrivembyPersonItems(
  catalogId: string | undefined,
  personId: string | undefined,
  params?: ItemsQueryParams,
  enabled = true,
) {
  return useQuery({
    queryKey: qk.personItems(catalogId ?? "", personId ?? "", params),
    queryFn: () => drivembyGetPersonItems(catalogId!, personId!, params),
    enabled: Boolean(catalogId && personId) && enabled,
    staleTime: 10 * 60_000,
  });
}

export function useDrivembyUpcoming(
  catalogId: string | undefined,
  limit = 60,
  enabled = true,
) {
  return useQuery({
    queryKey: qk.upcoming(catalogId ?? ""),
    queryFn: () => drivembyGetUpcoming(catalogId!, 0, limit),
    enabled: Boolean(catalogId) && enabled,
    staleTime: 15 * 60_000,
  });
}

export function useDrivembyGenres(
  catalogId: string | undefined,
  parentId?: string,
  enabled = true,
) {
  return useQuery({
    queryKey: qk.genres(catalogId ?? "", parentId),
    queryFn: () => drivembyGetGenres(catalogId!, parentId),
    enabled: Boolean(catalogId) && enabled,
    staleTime: 30 * 60_000,
  });
}

// ---------------------------------------------------------------------------
// Phase 4: RexScript Discover, Module List & Search Hooks
// ---------------------------------------------------------------------------

export function useRexScriptModules() {
  return useQuery({
    queryKey: qk.rexscriptModules(),
    queryFn: rexscriptListModules,
    staleTime: 60_000,
  });
}

export function useRexScriptSources() {
  return useQuery({
    queryKey: qk.rexscriptSources(),
    queryFn: rexscriptListSources,
    staleTime: 60_000,
  });
}

export function useRexScriptTmdbConfig(enabled = true) {
  return useQuery({
    queryKey: qk.rexscriptTmdb(),
    queryFn: rexscriptGetTmdbConfig,
    enabled,
    staleTime: 5 * 60_000,
  });
}

export function useRexScriptList(
  installId: string | undefined,
  moduleId: string | undefined,
  params: Record<string, string> = {},
  locale?: string,
  enabled = true,
) {
  return useQuery({
    queryKey: qk.rexscriptList(installId ?? "", moduleId ?? "", params),
    queryFn: () => rexscriptList(installId!, moduleId!, params, locale),
    enabled: Boolean(installId && moduleId) && enabled,
    staleTime: 5 * 60_000,
  });
}

export function useRexScriptSearch(
  installId: string | undefined,
  keyword: string,
  params: Record<string, string> = {},
  locale?: string,
  enabled = true,
) {
  return useQuery({
    queryKey: qk.rexscriptSearch(installId ?? "", keyword, params),
    queryFn: () => rexscriptSearch(installId!, keyword, params, locale),
    enabled: Boolean(installId && keyword.trim()) && enabled,
    staleTime: 2 * 60_000,
  });
}

// ---------------------------------------------------------------------------
// Phase 4: Search History, Subscriptions, Reminders, Downloads, Files, Settings
// ---------------------------------------------------------------------------

export function useSearchHistory(environmentId?: string, limit = 20) {
  return useQuery({
    queryKey: qk.searchHistory(environmentId ?? ""),
    queryFn: () => searchHistoryList(environmentId!, limit),
    enabled: Boolean(environmentId),
    staleTime: 30_000,
  });
}

export function useSubscriptions(
  environmentId?: string,
  status?: SubscriptionStatus,
) {
  return useQuery({
    queryKey: qk.subscriptions(environmentId ?? "", status),
    queryFn: async () => {
      const list = await subscriptionList(environmentId!, status);
      if (!status) {
        useEnvironmentStore
          .getState()
          .setSidebarVisibilityHints({ subscriptionCount: list.length });
      }
      return list;
    },
    enabled: Boolean(environmentId),
    staleTime: 30_000,
  });
}

export function useEpisodeReminders(status?: ReminderStatus) {
  return useQuery({
    queryKey: qk.reminders(status),
    queryFn: () => reminderList(status),
    staleTime: 30_000,
  });
}

export function useDownloads(environmentId?: string) {
  return useQuery({
    queryKey: qk.downloads(environmentId),
    queryFn: async () => {
      const list = await downloadList(environmentId);
      useEnvironmentStore
        .getState()
        .setSidebarVisibilityHints({ downloadCount: list.length });
      return list;
    },
    staleTime: 15_000,
  });
}

export function useLocalFolders() {
  return useQuery({
    queryKey: qk.localFolders(),
    queryFn: localFolderList,
    staleTime: 60_000,
  });
}

export function useRawFiles(
  request: RawFilesListRequest | null,
  enabled = true,
) {
  return useQuery({
    queryKey: request
      ? qk.rawFiles(request)
      : (["rawFiles", "disabled"] as const),
    queryFn: () => rawFilesList(request!),
    enabled: Boolean(request?.rootId) && enabled,
    placeholderData: (prev) => prev,
  });
}

export function useCacheStats(enabled = true) {
  return useQuery({
    queryKey: qk.cacheStats(),
    queryFn: cacheGetStats,
    enabled,
    staleTime: 15_000,
  });
}

export function useServiceConfigs<K extends ServiceKind>(kind?: K, enabled = true) {
  return useQuery({
    queryKey: qk.serviceConfigs(kind),
    queryFn: () => serviceConfigList(kind),
    enabled,
    staleTime: 30_000,
  });
}

export function useServiceConfig<K extends Exclude<ServiceKind, "reverse_proxy">>(serviceId: K, enabled = true) {
  return useQuery({
    queryKey: qk.serviceConfig(serviceId),
    queryFn: () => serviceConfigGet(serviceId),
    enabled: Boolean(serviceId) && enabled,
    staleTime: 30_000,
  });
}

export function useFeedbackRecords(enabled = true) {
  return useQuery({
    queryKey: qk.feedbacks(),
    queryFn: feedbackList,
    enabled,
    staleTime: 30_000,
  });
}

export function useAboutInfo(enabled = true) {
  return useQuery({
    queryKey: qk.aboutInfo(),
    queryFn: appGetAboutInfo,
    enabled,
    staleTime: 10 * 60_000,
  });
}

export function useWindowState(enabled = true) {
  return useQuery({
    queryKey: qk.windowState(),
    queryFn: windowGetState,
    enabled,
    staleTime: 60_000,
  });
}
