import { useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import {
  adaptDrivembyItem,
  adaptPersonDto,
  adaptRexMediaItem,
  adaptSubscriptionDto,
  resolveBoardSource,
} from "@/components/board/adapters";
import {
  usePrimaryCatalog,
  useRexScriptModules,
  useSubscriptions,
} from "@/data/hooks";
import {
  drivembyGetItems,
  drivembyGetLatest,
  drivembyGetNextUp,
  drivembyGetResume,
  drivembyGetWatchlist,
  rexscriptList,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import type { ItemDto, ItemsQueryParams } from "@/types/phase1";
import type { BoardItem, BoardSectionConfig } from "@/types/phase4";
import type { InstalledModuleDto } from "@/types/rexscript";

export interface BoardSectionDataResult {
  items: BoardItem[];
  totalCount: number;
  isLoading: boolean;
  isError: boolean;
  error: unknown;
  isCached: boolean;
  refetch: () => void;
  missingModuleWidgetId?: string;
  disabledModule?: InstalledModuleDto;
  resolvedModule?: InstalledModuleDto;
}

function buildSavedFilterItemsParams(
  query: Extract<BoardSectionConfig["source"], { kind: "savedFilter" }>["query"],
  limit: number,
): ItemsQueryParams {
  const includeItemTypes =
    query.mediaType === "movie"
      ? ["Movie"]
      : query.mediaType === "tv"
        ? ["Series"]
        : ["Movie", "Series"];

  const years: number[] = [];
  if (query.yearFrom && query.yearTo && query.yearTo >= query.yearFrom) {
    const start = Math.max(1900, query.yearFrom);
    const end = Math.min(2100, query.yearTo);
    for (let y = start; y <= end && years.length < 30; y++) {
      years.push(y);
    }
  } else if (query.yearFrom) {
    years.push(query.yearFrom);
  } else if (query.yearPreset && /^\d{4}$/.test(query.yearPreset)) {
    years.push(Number(query.yearPreset));
  }

  let sortBy: string[] = ["DateCreated"];
  if (query.sortBy === "rating") sortBy = ["CommunityRating"];
  else if (query.sortBy === "releaseDate") sortBy = ["PremiereDate"];
  else if (query.sortBy === "popularity") sortBy = ["DateCreated"];

  return {
    recursive: true,
    includeItemTypes,
    searchTerm: query.keyword?.trim() || undefined,
    genres: query.genres && query.genres.length > 0 ? query.genres : undefined,
    studios: query.studio?.trim() ? [query.studio.trim()] : undefined,
    years: years.length > 0 ? years : undefined,
    anyProviderIdEquals: query.customId?.trim()
      ? [query.customId.trim()]
      : undefined,
    sortBy,
    sortOrder: query.sortOrder ?? "Descending",
    limit,
  };
}

/**
 * Unified data fetcher for any `BoardSectionConfig`:
 * - Drivemby presets (resume, nextUp, latest, movies, tvshows, boxsets, watchlist, favorites)
 * - RexScript list modules (with missing/disabled module detection)
 * - Saved Filter presets
 * - Local Subscriptions
 */
export function useBoardSectionData(
  section: BoardSectionConfig,
  opts?: { limitOverride?: number; page?: number; enabled?: boolean },
): BoardSectionDataResult {
  const locale = useAppStore((s) => s.locale);
  const activeEnvId = useEnvironmentStore((s) => s.activeEnvironmentId);
  const { catalog, catalogs } = usePrimaryCatalog();
  const { data: modules = [], isPending: modulesLoading } =
    useRexScriptModules();

  const limit = opts?.limitOverride ?? section.maxItems ?? 24;
  const page = opts?.page ?? 1;
  const enabled = opts?.enabled !== false;
  const source = useMemo(() => resolveBoardSource(section.source), [section.source]);

  // Resolve target Drivemby catalog
  const resolvedCatalog = useMemo(() => {
    if (source.kind === "drivemby" && source.catalogId) {
      return catalogs.find((c) => c.id === source.catalogId) ?? catalog;
    }
    return catalog;
  }, [catalog, catalogs, source]);

  const catalogOk =
    Boolean(resolvedCatalog) &&
    resolvedCatalog?.authState !== "password_invalid" &&
    resolvedCatalog?.authState !== "needs_login";

  // Resolve RexScript module (by installId or widgetId)
  const moduleLookup = useMemo(() => {
    if (source.kind !== "rexscript") return null;
    const found =
      (source.installId
        ? modules.find((m) => m.installId === source.installId)
        : undefined) ??
      modules.find((m) => m.widgetId === source.widgetId && !m.isDisabled) ??
      modules.find((m) => m.widgetId === source.widgetId);
    return found ?? null;
  }, [modules, source]);

  const missingModuleWidgetId =
    source.kind === "rexscript" && !modulesLoading && !moduleLookup
      ? source.widgetId
      : undefined;
  const disabledModule =
    source.kind === "rexscript" && moduleLookup?.isDisabled
      ? moduleLookup
      : undefined;

  // 1. Drivemby / SavedFilter / RexScript main query
  const isSubs = source.kind === "local_subscriptions";
  const queryEnabled =
    enabled &&
    !isSubs &&
    ((source.kind === "drivemby" && catalogOk && Boolean(resolvedCatalog?.id)) ||
      (source.kind === "savedFilter" && catalogOk && Boolean(resolvedCatalog?.id)) ||
      (source.kind === "rexscript" &&
        Boolean(moduleLookup && !moduleLookup.isDisabled)));

  const mainQuery = useQuery({
    queryKey: [
      "boardSection",
      section.sectionId,
      section.style,
      source,
      resolvedCatalog?.id ?? "",
      moduleLookup?.installId ?? "",
      limit,
      page,
      locale,
    ],
    enabled: queryEnabled,
    staleTime: source.kind === "rexscript" ? 3 * 60_000 : 60_000,
    queryFn: async (): Promise<{
      items: BoardItem[];
      totalCount: number;
      fromCache?: boolean;
    }> => {
      if (source.kind === "drivemby" && resolvedCatalog) {
        const cid = resolvedCatalog.id;
        let rawItems: ItemDto[] = [];
        let total = 0;

        switch (source.preset) {
          case "resume": {
            const res = await drivembyGetResume(cid, 0, limit);
            rawItems = res.items;
            total = res.totalRecordCount;
            break;
          }
          case "nextUp": {
            const res = await drivembyGetNextUp(cid, undefined, limit);
            rawItems = res.items;
            total = res.totalRecordCount;
            break;
          }
          case "latest": {
            rawItems = await drivembyGetLatest(cid, source.viewId, limit);
            total = rawItems.length;
            break;
          }
          case "watchlist": {
            const res = await drivembyGetWatchlist(cid, {
              limit,
              startIndex: (page - 1) * limit,
            });
            rawItems = res.items;
            total = res.totalRecordCount;
            break;
          }
          case "favorites": {
            const res = await drivembyGetItems(cid, {
              isFavorite: true,
              recursive: true,
              includeItemTypes: ["Movie", "Series"],
              sortBy: source.sortBy ?? ["DateCreated"],
              sortOrder: source.sortOrder ?? "Descending",
              startIndex: (page - 1) * limit,
              limit,
            });
            rawItems = res.items;
            total = res.totalRecordCount;
            break;
          }
          case "items":
          case "movies":
          case "tvshows": {
            const res = await drivembyGetItems(cid, {
              parentId: source.viewId,
              recursive: true,
              includeItemTypes: source.preset === "items"
                ? ["Movie", "Series"]
                : [source.preset === "movies" ? "Movie" : "Series"],
              genres: source.genres,
              sortBy: source.sortBy ?? ["DateCreated"],
              sortOrder: source.sortOrder ?? "Descending",
              startIndex: (page - 1) * limit,
              limit,
            });
            rawItems = res.items;
            total = res.totalRecordCount;
            break;
          }
          case "boxsets": {
            const res = await drivembyGetItems(cid, {
              parentId: source.viewId,
              recursive: true,
              includeItemTypes: ["BoxSet"],
              sortBy: source.sortBy ?? ["SortName"],
              sortOrder: source.sortOrder ?? "Ascending",
              startIndex: (page - 1) * limit,
              limit,
            });
            rawItems = res.items;
            total = res.totalRecordCount;
            break;
          }
        }

        // For personRail style on a Drivemby source, extract unique people across returned items
        if (section.style === "personRail") {
          const seen = new Set<string>();
          const peopleItems: BoardItem[] = [];
          for (const it of rawItems) {
            for (const p of it.people ?? []) {
              const pKey = p.id || p.name;
              if (!pKey || seen.has(pKey)) continue;
              seen.add(pKey);
              peopleItems.push(
                adaptPersonDto(p, {
                  catalogId: cid,
                  rank: peopleItems.length + 1,
                  subtitle: p.role || it.name,
                }),
              );
              if (peopleItems.length >= limit) break;
            }
            if (peopleItems.length >= limit) break;
          }
          return { items: peopleItems, totalCount: peopleItems.length };
        }

        return {
          items: rawItems.map((it, i) =>
            adaptDrivembyItem(it, locale, {
              rank: (page - 1) * limit + i + 1,
              sourceLabel: resolvedCatalog.name,
            }),
          ),
          totalCount: total,
        };
      }

      if (source.kind === "savedFilter" && resolvedCatalog) {
        const params = buildSavedFilterItemsParams(source.query, limit);
        params.startIndex = (page - 1) * limit;
        const res = await drivembyGetItems(resolvedCatalog.id, params);
        return {
          items: res.items.map((it, i) =>
            adaptDrivembyItem(it, locale, {
              rank: (page - 1) * limit + i + 1,
              sourceLabel: resolvedCatalog.name,
            }),
          ),
          totalCount: res.totalRecordCount,
        };
      }

      if (source.kind === "rexscript" && moduleLookup) {
        const mergedParams: Record<string, string> = {
          ...source.params,
          ...(page > 1 ? { page: String(page) } : {}),
        };
        const rustLocale = locale === "en" ? "en" : "zh-CN";
        const list = await rexscriptList(
          moduleLookup.installId,
          source.moduleId,
          mergedParams,
          rustLocale,
        );
        const sliced = list.slice(0, limit);
        return {
          items: sliced.map((it, i) =>
            adaptRexMediaItem(it, moduleLookup.installId, moduleLookup.widgetId, {
              rank: (page - 1) * limit + i + 1,
              sourceLabel: moduleLookup.title,
            }),
          ),
          totalCount: list.length,
        };
      }

      return { items: [], totalCount: 0 };
    },
  });

  // 2. Local Subscriptions query (only when source.kind === "local_subscriptions")
  const subsQuery = useSubscriptions(
    isSubs && enabled ? activeEnvId : undefined,
    isSubs ? source.status : undefined,
  );

  if (isSubs) {
    const subs = subsQuery.data ?? [];
    return {
      items: subs
        .slice(0, limit)
        .map((sub, i) => adaptSubscriptionDto(sub, { rank: i + 1 })),
      totalCount: subs.length,
      isLoading: subsQuery.isPending && !subsQuery.data,
      isError: subsQuery.isError,
      error: subsQuery.error,
      isCached: subsQuery.isStale && Boolean(subsQuery.data),
      refetch: () => void subsQuery.refetch(),
    };
  }

  return {
    items: mainQuery.data?.items ?? [],
    totalCount: mainQuery.data?.totalCount ?? 0,
    isLoading:
      (source.kind === "rexscript" && modulesLoading) ||
      (queryEnabled && mainQuery.isPending && !mainQuery.data),
    isError: mainQuery.isError && !mainQuery.data,
    error: mainQuery.error,
    isCached: Boolean(mainQuery.isError && mainQuery.data) || Boolean(mainQuery.data?.fromCache),
    refetch: () => void mainQuery.refetch(),
    missingModuleWidgetId,
    disabledModule,
    resolvedModule: moduleLookup ?? undefined,
  };
}
