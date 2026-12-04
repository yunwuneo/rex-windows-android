import {
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { patchCachedItemUserData } from "@/data/eventBridge";
import { qk } from "@/data/keys";
import {
  drivembyCatalogList,
  drivembyGetEpisodes,
  drivembyGetItem,
  drivembyGetItems,
  drivembyGetLatest,
  drivembyGetNextUp,
  drivembyGetPlaybackHistory,
  drivembyGetPlaybackInfo,
  drivembyGetResume,
  drivembyGetSeasons,
  drivembyGetViews,
  drivembyGetWatchlist,
  drivembyHideFromResume,
  drivembySetFavorite,
  drivembySetPlayed,
  drivembySetWatchlist,
  smbShareList,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import type {
  CatalogView,
  ItemDto,
  ItemListDto,
  ItemsQueryParams,
  TicksStr,
  UserDataDto,
} from "@/types/phase1";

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
