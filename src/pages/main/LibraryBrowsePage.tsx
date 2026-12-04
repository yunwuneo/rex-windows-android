import { useEffect, useMemo, useRef, useState } from "react";
import {
  ChevronDownIcon,
  ChevronRightIcon,
  FilterIcon,
  RefreshIcon,
  SortIcon,
} from "@/design-system/icons";
import {
  EmptyFilmIllustration,
  ErrorStateIllustration,
} from "@/design-system/illustrations";
import { PosterCard } from "@/components/media/PosterCard";
import { FloatingMenu, type MenuItemSpec } from "@/components/ui/Menu";
import {
  Button,
  Chip,
  EmptyState,
  IconButton,
  SearchField,
  SegmentedControl,
  Skeleton,
} from "@/components/ui/Primitives";
import {
  useDrivembyItemsInfinite,
  useDrivembyViews,
  useToggleFavorite,
  useTogglePlayed,
  useToggleWatchlist,
} from "@/data/hooks";
import { dictionaries, fmt, plural } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { playbackStartItem } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useNavStore, type BrowseKind } from "@/stores/navStore";
import { useToastStore } from "@/stores/toastStore";
import type { ItemDto, ItemsQueryParams } from "@/types/phase1";

type FilterStatus = "all" | "unplayed" | "played" | "favorite";
type SortField =
  | "SortName"
  | "DateCreated"
  | "PremiereDate"
  | "ProductionYear,SortName"
  | "CommunityRating"
  | "DatePlayed";

interface SortPref {
  sortBy: SortField;
  sortOrder: "Ascending" | "Descending";
}

function loadSortPref(catalogId: string, kind: BrowseKind): SortPref {
  try {
    const raw = window.localStorage.getItem(
      `rex.browse.sort.${catalogId}.${kind}`,
    );
    if (raw) {
      const parsed = JSON.parse(raw) as SortPref;
      if (parsed.sortBy && parsed.sortOrder) return parsed;
    }
  } catch {
    // ignore
  }
  return { sortBy: "DateCreated", sortOrder: "Descending" };
}

function saveSortPref(catalogId: string, kind: BrowseKind, pref: SortPref) {
  try {
    window.localStorage.setItem(
      `rex.browse.sort.${catalogId}.${kind}`,
      JSON.stringify(pref),
    );
  } catch {
    // ignore
  }
}

export function LibraryBrowsePage({
  catalogId,
  initialKind,
  viewId,
  boxSetId,
  boxSetName,
  initialSortBy,
  initialSortOrder,
  getScrollTop,
}: {
  catalogId: string;
  initialKind: BrowseKind;
  viewId?: string;
  boxSetId?: string;
  boxSetName?: string;
  initialSortBy?: string;
  initialSortOrder?: "Ascending" | "Descending";
  getScrollTop: () => number;
}) {
  const locale = useAppStore((s) => s.locale);
  const setActivePlayback = useAppStore((s) => s.setActivePlayback);
  const t = dictionaries[locale];
  const push = useNavStore((s) => s.push);
  const replaceCurrent = useNavStore((s) => s.replaceCurrent);
  const pushToast = useToastStore((s) => s.push);

  const [kind, setKind] = useState<BrowseKind>(initialKind);
  const [searchTerm, setSearchTerm] = useState("");
  const [filterStatus, setFilterStatus] = useState<FilterStatus>("all");
  const [sortPref, setSortPref] = useState<SortPref>(() =>
    initialSortBy
      ? {
          sortBy: initialSortBy as SortField,
          sortOrder: initialSortOrder ?? "Descending",
        }
      : loadSortPref(catalogId, initialKind),
  );
  const [sortAnchor, setSortAnchor] = useState<DOMRect | null>(null);
  const [narrowFilterAnchor, setNarrowFilterAnchor] = useState<DOMRect | null>(
    null,
  );
  const [stuck, setStuck] = useState(false);

  const sentinelTopRef = useRef<HTMLDivElement | null>(null);
  const sentinelBottomRef = useRef<HTMLDivElement | null>(null);

  const { data: viewsData } = useDrivembyViews(catalogId);
  const views = viewsData?.items ?? [];
  const movieView = views.find(
    (v) => v.collectionType?.toLowerCase() === "movies",
  );
  const tvView = views.find(
    (v) => v.collectionType?.toLowerCase() === "tvshows",
  );

  // Sync kind if route changes externally
  useEffect(() => {
    setKind(initialKind);
    if (!initialSortBy) {
      setSortPref(loadSortPref(catalogId, initialKind));
    }
  }, [catalogId, initialKind, initialSortBy]);

  // Sticky toolbar shadow sentinel
  useEffect(() => {
    const el = sentinelTopRef.current;
    if (!el) return;
    const io = new IntersectionObserver(
      (entries) => setStuck(!entries[0]?.isIntersecting),
      { threshold: 0 },
    );
    io.observe(el);
    return () => io.disconnect();
  }, []);

  const queryParams = useMemo<Omit<ItemsQueryParams, "startIndex" | "limit">>(() => {
    const base: Omit<ItemsQueryParams, "startIndex" | "limit"> = {
      sortBy: sortPref.sortBy.split(","),
      sortOrder: sortPref.sortOrder,
    };

    if (boxSetId) {
      base.parentId = boxSetId;
      base.recursive = true;
    } else if (kind === "movies") {
      base.parentId = viewId ?? movieView?.id;
      base.includeItemTypes = ["Movie"];
      base.recursive = true;
    } else if (kind === "tvshows") {
      base.parentId = viewId ?? tvView?.id;
      base.includeItemTypes = ["Series"];
      base.recursive = true;
    } else if (kind === "boxsets") {
      base.includeItemTypes = ["BoxSet"];
      base.recursive = true;
    } else {
      base.includeItemTypes = ["Movie", "Series"];
      base.recursive = true;
      base.groupItemsIntoCollections = false;
    }

    if (searchTerm.trim()) {
      base.searchTerm = searchTerm.trim();
    }

    if (filterStatus === "unplayed") {
      base.filters = ["IsUnplayed"];
      base.isPlayed = false;
    } else if (filterStatus === "played") {
      base.filters = ["IsPlayed"];
      base.isPlayed = true;
    } else if (filterStatus === "favorite") {
      base.filters = ["IsFavorite"];
      base.isFavorite = true;
    }

    return base;
  }, [boxSetId, kind, viewId, movieView?.id, tvView?.id, searchTerm, filterStatus, sortPref]);

  const {
    data,
    isPending,
    isFetching,
    isFetchingNextPage,
    hasNextPage,
    fetchNextPage,
    isError,
    error,
    refetch,
  } = useDrivembyItemsInfinite(catalogId, queryParams, 60);

  // Infinite scroll sentinel
  useEffect(() => {
    const el = sentinelBottomRef.current;
    if (!el || !hasNextPage || isFetchingNextPage) return;
    const io = new IntersectionObserver(
      (entries) => {
        if (entries[0]?.isIntersecting) {
          void fetchNextPage();
        }
      },
      { rootMargin: "800px" },
    );
    io.observe(el);
    return () => io.disconnect();
  }, [hasNextPage, isFetchingNextPage, fetchNextPage]);

  const allItems = useMemo(
    () => data?.pages.flatMap((p) => p.items) ?? [],
    [data],
  );
  const totalCount = data?.pages[0]?.totalRecordCount ?? allItems.length;

  const toggleFav = useToggleFavorite();
  const toggleWatchlist = useToggleWatchlist();
  const togglePlayed = useTogglePlayed();

  const handleOpenItem = (item: ItemDto) => {
    const leaveState = {
      scrollTop: getScrollTop(),
      focusKey: `item:${item.id}`,
    };
    if (item.itemType === "BoxSet") {
      push(
        {
          name: "libraryBrowse",
          catalogId,
          kind: "boxsets",
          boxSetId: item.id,
          boxSetName: item.name,
        },
        leaveState,
      );
      return;
    }
    push(
      {
        name: "detail",
        catalogId,
        itemId: item.id,
        seedItem: item,
      },
      leaveState,
    );
  };

  const handleQuickPlay = async (item: ItemDto) => {
    try {
      const res = await playbackStartItem({
        catalogId,
        itemId: item.id,
        title: item.name,
      });
      setActivePlayback({
        catalogId,
        itemId: item.id,
        title: item.name,
        transport: res.transport,
        mediaSourceId: res.mediaSourceId,
      });
    } catch (err) {
      const parsed = parseAppError(err);
      if (parsed.code === "library.drivemby.shareMissing") {
        // Navigate into detail where shareMissing guide & bind modal live
        handleOpenItem(item);
        return;
      }
      pushToast({
        message: getLocalizedErrorMessage(parsed, locale),
        tone: "danger",
      });
    }
  };

  const handleKindChange = (nextKind: BrowseKind) => {
    setKind(nextKind);
    const pref = loadSortPref(catalogId, nextKind);
    setSortPref(pref);
    replaceCurrent({
      name: "libraryBrowse",
      catalogId,
      kind: nextKind,
      viewId:
        nextKind === "movies"
          ? movieView?.id
          : nextKind === "tvshows"
            ? tvView?.id
            : undefined,
    });
  };

  const applySort = (field: SortField, order?: "Ascending" | "Descending") => {
    const defaultOrder: "Ascending" | "Descending" =
      field === "SortName" ? "Ascending" : "Descending";
    const next: SortPref = {
      sortBy: field,
      sortOrder: order ?? defaultOrder,
    };
    setSortPref(next);
    saveSortPref(catalogId, kind, next);
  };

  const sortLabelMap: Record<SortField, string> = {
    SortName: t.browse.sort.sortName,
    DateCreated: t.browse.sort.dateCreated,
    PremiereDate: t.browse.sort.premiereDate,
    "ProductionYear,SortName": t.browse.sort.productionYear,
    CommunityRating: t.browse.sort.communityRating,
    DatePlayed: t.browse.sort.datePlayed,
  };

  const sortMenuItems: MenuItemSpec[] = [
    {
      id: "DateCreated",
      label: t.browse.sort.dateCreated,
      checked: sortPref.sortBy === "DateCreated",
      onSelect: () => applySort("DateCreated"),
    },
    {
      id: "SortName",
      label: t.browse.sort.sortName,
      checked: sortPref.sortBy === "SortName",
      onSelect: () => applySort("SortName"),
    },
    {
      id: "PremiereDate",
      label: t.browse.sort.premiereDate,
      checked: sortPref.sortBy === "PremiereDate",
      onSelect: () => applySort("PremiereDate"),
    },
    {
      id: "ProductionYear,SortName",
      label: t.browse.sort.productionYear,
      checked: sortPref.sortBy === "ProductionYear,SortName",
      onSelect: () => applySort("ProductionYear,SortName"),
    },
    {
      id: "CommunityRating",
      label: t.browse.sort.communityRating,
      sublabel: t.browse.sort.unsupported,
      disabled: true,
    },
    {
      id: "DatePlayed",
      label: t.browse.sort.datePlayed,
      checked: sortPref.sortBy === "DatePlayed",
      onSelect: () => applySort("DatePlayed"),
    },
    {
      id: "asc",
      label: t.browse.sort.asc,
      checked: sortPref.sortOrder === "Ascending",
      dividerBefore: true,
      onSelect: () => applySort(sortPref.sortBy, "Ascending"),
    },
    {
      id: "desc",
      label: t.browse.sort.desc,
      checked: sortPref.sortOrder === "Descending",
      onSelect: () => applySort(sortPref.sortBy, "Descending"),
    },
  ];

  const narrowFilterMenuItems: MenuItemSpec[] = [
    {
      id: "all",
      label: t.browse.filter.all,
      checked: filterStatus === "all",
      onSelect: () => setFilterStatus("all"),
    },
    {
      id: "unplayed",
      label: t.browse.filter.unplayed,
      checked: filterStatus === "unplayed",
      onSelect: () => setFilterStatus("unplayed"),
    },
    {
      id: "played",
      label: t.browse.filter.played,
      checked: filterStatus === "played",
      onSelect: () => setFilterStatus("played"),
    },
    {
      id: "favorite",
      label: t.browse.filter.favorite,
      checked: filterStatus === "favorite",
      onSelect: () => setFilterStatus("favorite"),
    },
  ];

  const hasFilters = filterStatus !== "all" || Boolean(searchTerm.trim());
  const currentKindLabel = boxSetName ?? t.browse.kind[kind];

  return (
    <div className="pb-10">
      <div ref={sentinelTopRef} className="h-px w-full" />

      {/* Sticky Toolbar */}
      <div
        className={`rex-page-pad sticky top-0 z-30 bg-page transition-[border-color] duration-[140ms] ${
          stuck ? "border-b border-line" : "border-b border-transparent"
        }`}
      >
        {/* BoxSet Breadcrumb */}
        {boxSetId && (
          <div className="flex items-center gap-1 pt-3 text-[12px] text-fg-subtle">
            <span>{t.browse.breadcrumbCollections}</span>
            <ChevronRightIcon size={12} />
            <span className="font-medium text-fg">{boxSetName}</span>
          </div>
        )}

        {/* Row 1 (56px) */}
        <div className="flex min-h-[56px] flex-wrap items-center justify-between gap-3 py-2">
          {!boxSetId ? (
            <SegmentedControl<BrowseKind>
              value={kind}
              onChange={handleKindChange}
              options={[
                { value: "movies", label: t.browse.kind.movies },
                { value: "tvshows", label: t.browse.kind.tvshows },
                { value: "boxsets", label: t.browse.kind.boxsets },
                { value: "all", label: t.browse.kind.all },
              ]}
            />
          ) : (
            <h1 className="text-[20px] font-semibold text-fg">{boxSetName}</h1>
          )}

          <div className="flex flex-1 items-center justify-end gap-2 sm:flex-initial">
            <SearchField
              value={searchTerm}
              onChange={setSearchTerm}
              placeholder={fmt(t.browse.searchPlaceholder, {
                library: currentKindLabel,
              })}
              className="w-full max-w-[300px] sm:w-[240px]"
            />

            <Button
              variant="secondary"
              size="sm"
              className="h-9"
              leftIcon={<SortIcon size={14} />}
              rightIcon={<ChevronDownIcon size={13} />}
              onClick={(e) =>
                setSortAnchor(e.currentTarget.getBoundingClientRect())
              }
            >
              {sortLabelMap[sortPref.sortBy]}
            </Button>

            {/* Narrow (<660) filter trigger */}
            <Button
              variant="secondary"
              size="sm"
              className="h-9 @min-[660px]/main:hidden"
              leftIcon={<FilterIcon size={14} />}
              onClick={(e) =>
                setNarrowFilterAnchor(e.currentTarget.getBoundingClientRect())
              }
            >
              {t.browse.filter.filters}
              {filterStatus !== "all" ? " · 1" : ""}
            </Button>

            <IconButton
              label={t.common.refresh}
              size="md"
              className="hidden @min-[660px]/main:inline-flex"
              onClick={() => void refetch()}
            >
              <RefreshIcon
                size={16}
                className={isFetching ? "animate-spin text-accent" : ""}
              />
            </IconButton>
          </div>
        </div>

        {/* Row 2 (44px) — hidden in narrow <660 container */}
        <div className="hidden h-11 items-center justify-between gap-3 @min-[660px]/main:flex">
          <div className="flex items-center gap-2">
            {(["all", "unplayed", "played", "favorite"] as FilterStatus[]).map(
              (f) => (
                <Chip
                  key={f}
                  active={filterStatus === f}
                  onClick={() => setFilterStatus(f)}
                >
                  {t.browse.filter[f]}
                </Chip>
              ),
            )}
            {hasFilters && (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  setFilterStatus("all");
                  setSearchTerm("");
                }}
              >
                {t.browse.filter.clear}
              </Button>
            )}
          </div>
          {!isPending && (
            <span className="text-[12px] text-fg-subtle tabular-nums">
              {plural(locale, totalCount, t.browse.total_one, t.browse.total_other)}
            </span>
          )}
        </div>
      </div>

      {/* Main Grid Area */}
      <div className="rex-page-pad pt-3">
        {isPending ? (
          <div
            className="grid gap-4"
            style={{
              gridTemplateColumns: "repeat(auto-fill, minmax(148px, 1fr))",
            }}
          >
            {Array.from({ length: 18 }).map((_, idx) => (
              <div key={idx} className="space-y-2">
                <Skeleton className="aspect-[2/3] w-full rounded-card" />
                <Skeleton className="h-3.5 w-3/4" />
                <Skeleton className="h-3 w-1/2" />
              </div>
            ))}
          </div>
        ) : isError && allItems.length === 0 ? (
          <EmptyState
            illustration={<ErrorStateIllustration />}
            title={t.browse.error.title}
            description={getLocalizedErrorMessage(parseAppError(error), locale)}
            actions={
              <Button variant="primary" onClick={() => void refetch()}>
                {t.common.retry}
              </Button>
            }
          />
        ) : allItems.length === 0 ? (
          <EmptyState
            illustration={<EmptyFilmIllustration />}
            title={
              searchTerm.trim()
                ? fmt(t.browse.empty.search, { query: searchTerm.trim() })
                : filterStatus !== "all"
                  ? t.browse.empty.filtered
                  : t.browse.empty.library
            }
            description={
              !hasFilters ? t.browse.empty.libraryDesc : undefined
            }
            actions={
              hasFilters ? (
                <Button
                  variant="secondary"
                  onClick={() => {
                    setSearchTerm("");
                    setFilterStatus("all");
                  }}
                >
                  {searchTerm.trim()
                    ? t.browse.empty.clearSearch
                    : t.browse.filter.clear}
                </Button>
              ) : undefined
            }
          />
        ) : (
          <>
            <div
              className={`grid gap-4 transition-opacity duration-[140ms] ${
                isFetching && !isFetchingNextPage ? "opacity-60" : "opacity-100"
              }`}
              style={{
                gridTemplateColumns: "repeat(auto-fill, minmax(148px, 1fr))",
              }}
            >
              {allItems.map((item) => (
                <PosterCard
                  key={item.id}
                  item={item}
                  onOpen={handleOpenItem}
                  onQuickPlay={(it) => void handleQuickPlay(it)}
                  onToggleWatchlist={(it) =>
                    toggleWatchlist.mutate({
                      catalogId,
                      itemId: it.id,
                      watchlisted: !it.userData?.isWatchlisted,
                    })
                  }
                  onToggleFavorite={(it) =>
                    toggleFav.mutate({
                      catalogId,
                      itemId: it.id,
                      favorite: !it.userData?.isFavorite,
                    })
                  }
                  onTogglePlayed={(it) =>
                    togglePlayed.mutate({
                      catalogId,
                      itemId: it.id,
                      played: !it.userData?.played,
                    })
                  }
                />
              ))}

              {isFetchingNextPage &&
                Array.from({ length: 12 }).map((_, idx) => (
                  <div key={`skel-more-${idx}`} className="space-y-2">
                    <Skeleton className="aspect-[2/3] w-full rounded-card" />
                    <Skeleton className="h-3.5 w-3/4" />
                    <Skeleton className="h-3 w-1/2" />
                  </div>
                ))}
            </div>

            <div ref={sentinelBottomRef} className="h-4 w-full" />

            {!hasNextPage && allItems.length > 0 && (
              <div className="py-6 text-center text-[12px] text-fg-subtle tabular-nums">
                {fmt(t.common.endOfList_other, {
                  count: new Intl.NumberFormat(
                    locale === "zh-Hans" ? "zh-CN" : "en-US",
                  ).format(allItems.length),
                })}
              </div>
            )}
          </>
        )}
      </div>

      <FloatingMenu
        open={Boolean(sortAnchor)}
        onClose={() => setSortAnchor(null)}
        anchorRect={sortAnchor}
        align="right"
        items={sortMenuItems}
      />

      <FloatingMenu
        open={Boolean(narrowFilterAnchor)}
        onClose={() => setNarrowFilterAnchor(null)}
        anchorRect={narrowFilterAnchor}
        align="right"
        items={narrowFilterMenuItems}
      />
    </div>
  );
}
