import { useMemo, useState } from "react";
import { ChevronDownIcon, RefreshIcon, SortIcon } from "@/design-system/icons";
import {
  EmptyHeartIllustration,
  EmptyTicketIllustration,
  ErrorStateIllustration,
} from "@/design-system/illustrations";
import { PosterCard } from "@/components/media/PosterCard";
import { OnboardingCard } from "@/components/watch/OnboardingCard";
import { FloatingMenu, type MenuItemSpec } from "@/components/ui/Menu";
import {
  Button,
  EmptyState,
  IconButton,
  SegmentedControl,
  Skeleton,
} from "@/components/ui/Primitives";
import {
  useDrivembyFavorites,
  useDrivembyWatchlist,
  usePrimaryCatalog,
  useToggleFavorite,
  useTogglePlayed,
  useToggleWatchlist,
} from "@/data/hooks";
import { dictionaries, plural } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { playbackStartItem } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import { useToastStore } from "@/stores/toastStore";
import type { ItemDto } from "@/types/phase1";

type TypeFilter = "all" | "movies" | "shows";
type SortChoice = "dateAdded" | "title" | "year";

function WatchCollectionPage({
  mode,
  onConnectDrivemby,
  getScrollTop,
}: {
  mode: "watchlist" | "favorites";
  onConnectDrivemby: () => void;
  getScrollTop: () => number;
}) {
  const locale = useAppStore((s) => s.locale);
  const setActivePlayback = useAppStore((s) => s.setActivePlayback);
  const t = dictionaries[locale];
  const push = useNavStore((s) => s.push);
  const pushToast = useToastStore((s) => s.push);

  const { catalog, isLoading: catalogLoading } = usePrimaryCatalog();
  const catalogId = catalog?.authState === "ok" ? catalog.id : undefined;

  const [typeFilter, setTypeFilter] = useState<TypeFilter>("all");
  const [sortChoice, setSortChoice] = useState<SortChoice>("dateAdded");
  const [sortAnchor, setSortAnchor] = useState<DOMRect | null>(null);
  const [optimisticRemoved, setOptimisticRemoved] = useState<Set<string>>(
    () => new Set(),
  );

  const includeItemTypes = useMemo(() => {
    if (typeFilter === "movies") return ["Movie"];
    if (typeFilter === "shows") return ["Series"];
    return ["Movie", "Series"];
  }, [typeFilter]);

  const sortBy = useMemo(() => {
    if (sortChoice === "title") return ["SortName"];
    if (sortChoice === "year") return ["ProductionYear", "SortName"];
    return [mode === "watchlist" ? "DateWatchlisted" : "DateCreated"];
  }, [sortChoice, mode]);

  const sortOrder: "Ascending" | "Descending" =
    sortChoice === "title" ? "Ascending" : "Descending";

  const watchlistQuery = useDrivembyWatchlist(
    mode === "watchlist" ? catalogId : undefined,
    {
      includeItemTypes,
      sortBy,
      sortOrder,
      limit: 100,
    },
  );
  const favoritesQuery = useDrivembyFavorites(
    mode === "favorites" ? catalogId : undefined,
    {
      includeItemTypes,
      sortBy,
      sortOrder,
      limit: 100,
    },
  );

  const query = mode === "watchlist" ? watchlistQuery : favoritesQuery;
  const toggleWatchlist = useToggleWatchlist();
  const toggleFav = useToggleFavorite();
  const togglePlayed = useTogglePlayed();

  if (!catalogLoading && !catalogId) {
    return (
      <div className="rex-page-pad py-6">
        <OnboardingCard compact onConnectDrivemby={onConnectDrivemby} />
      </div>
    );
  }

  const rawItems = query.data?.items ?? [];
  const items = rawItems.filter((it) => !optimisticRemoved.has(it.id));

  const handleOpen = (item: ItemDto) => {
    push(
      {
        name: "detail",
        catalogId: item.catalogId,
        itemId: item.id,
        seedItem: item,
      },
      { scrollTop: getScrollTop(), focusKey: `item:${item.id}` },
    );
  };

  const handleQuickPlay = async (item: ItemDto) => {
    try {
      const res = await playbackStartItem({
        catalogId: item.catalogId,
        itemId: item.id,
        title: item.name,
      });
      setActivePlayback({
        catalogId: item.catalogId,
        itemId: item.id,
        title: item.name,
        transport: res.transport,
        mediaSourceId: res.mediaSourceId,
      });
    } catch (err) {
      const parsed = parseAppError(err);
      if (parsed.code === "library.drivemby.shareMissing") {
        handleOpen(item);
        return;
      }
      pushToast({
        message: getLocalizedErrorMessage(parsed, locale),
        tone: "danger",
      });
    }
  };

  const handleRemove = (item: ItemDto) => {
    setOptimisticRemoved((prev) => new Set(prev).add(item.id));
    const restoreLocal = () => {
      setOptimisticRemoved((prev) => {
        const next = new Set(prev);
        next.delete(item.id);
        return next;
      });
    };

    const toastMsg =
      mode === "watchlist"
        ? t.watch.toast.removedWatchlist
        : t.watch.toast.removedFavorites;

    const doMutate = (val: boolean, onErrorCb?: () => void) => {
      if (mode === "watchlist") {
        toggleWatchlist.mutate(
          { catalogId: item.catalogId, itemId: item.id, watchlisted: val },
          { onError: onErrorCb },
        );
      } else {
        toggleFav.mutate(
          { catalogId: item.catalogId, itemId: item.id, favorite: val },
          { onError: onErrorCb },
        );
      }
    };

    pushToast({
      message: toastMsg,
      tone: "info",
      actionLabel: t.common.undo,
      onAction: () => {
        restoreLocal();
        doMutate(true);
      },
    });

    doMutate(false, () => {
      restoreLocal();
      pushToast({ message: t.watch.toast.syncFailed, tone: "danger" });
    });
  };

  const sortMenuItems: MenuItemSpec[] = [
    {
      id: "dateAdded",
      label: t.watch.sort.dateAdded,
      checked: sortChoice === "dateAdded",
      onSelect: () => setSortChoice("dateAdded"),
    },
    {
      id: "title",
      label: t.watch.sort.title,
      checked: sortChoice === "title",
      onSelect: () => setSortChoice("title"),
    },
    {
      id: "year",
      label: t.watch.sort.year,
      checked: sortChoice === "year",
      onSelect: () => setSortChoice("year"),
    },
  ];

  const pageTitle =
    mode === "watchlist" ? t.watch.watchlist.title : t.watch.favorites.title;

  return (
    <div className="rex-page-pad space-y-5 py-6">
      {/* Header & Sticky Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-[28px] font-bold leading-[34px] text-fg">
          {pageTitle}
        </h1>
        <IconButton
          label={t.common.refresh}
          size="md"
          onClick={() => {
            setOptimisticRemoved(new Set());
            void query.refetch();
          }}
        >
          <RefreshIcon
            size={16}
            className={query.isFetching ? "animate-spin text-accent" : ""}
          />
        </IconButton>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3">
        <SegmentedControl<TypeFilter>
          value={typeFilter}
          onChange={setTypeFilter}
          options={[
            { value: "all", label: t.watch.filter.all },
            { value: "movies", label: t.watch.filter.movies },
            { value: "shows", label: t.watch.filter.shows },
          ]}
        />

        <div className="flex items-center gap-3">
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
            {t.watch.sort[sortChoice]}
          </Button>
          {!query.isPending && (
            <span className="text-[12px] text-fg-subtle tabular-nums">
              {plural(locale, items.length, t.browse.total_one, t.browse.total_other)}
            </span>
          )}
        </div>
      </div>

      {query.isPending && !query.data ? (
        <div
          className="grid gap-4"
          style={{
            gridTemplateColumns: "repeat(auto-fill, minmax(148px, 1fr))",
          }}
        >
          {Array.from({ length: 12 }).map((_, i) => (
            <div key={i} className="space-y-2">
              <Skeleton className="aspect-[2/3] w-full rounded-card" />
              <Skeleton className="h-3.5 w-3/4" />
            </div>
          ))}
        </div>
      ) : query.isError && items.length === 0 ? (
        <EmptyState
          illustration={<ErrorStateIllustration />}
          title={t.home.sectionError}
          description={getLocalizedErrorMessage(
            parseAppError(query.error),
            locale,
          )}
          actions={
            <Button variant="primary" onClick={() => void query.refetch()}>
              {t.common.retry}
            </Button>
          }
        />
      ) : items.length === 0 ? (
        <EmptyState
          illustration={
            mode === "watchlist" ? (
              <EmptyTicketIllustration />
            ) : (
              <EmptyHeartIllustration />
            )
          }
          title={
            typeFilter !== "all"
              ? t.browse.empty.filtered
              : mode === "watchlist"
                ? t.watch.watchlist.empty.title
                : t.watch.favorites.empty.title
          }
          description={
            typeFilter === "all"
              ? mode === "watchlist"
                ? t.watch.watchlist.empty.desc
                : t.watch.favorites.empty.desc
              : undefined
          }
        />
      ) : (
        <div
          className="grid gap-4 pt-1"
          style={{
            gridTemplateColumns: "repeat(auto-fill, minmax(148px, 1fr))",
          }}
        >
          {items.map((item) => (
            <PosterCard
              key={item.id}
              item={item}
              removeBadgeMode={mode}
              onQuickRemove={handleRemove}
              onOpen={handleOpen}
              onQuickPlay={(it) => void handleQuickPlay(it)}
              onToggleWatchlist={
                mode === "watchlist"
                  ? handleRemove
                  : (it) =>
                      toggleWatchlist.mutate({
                        catalogId: it.catalogId,
                        itemId: it.id,
                        watchlisted: !it.userData?.isWatchlisted,
                      })
              }
              onToggleFavorite={
                mode === "favorites"
                  ? handleRemove
                  : (it) =>
                      toggleFav.mutate({
                        catalogId: it.catalogId,
                        itemId: it.id,
                        favorite: !it.userData?.isFavorite,
                      })
              }
              onTogglePlayed={(it) =>
                togglePlayed.mutate({
                  catalogId: it.catalogId,
                  itemId: it.id,
                  played: !it.userData?.played,
                })
              }
            />
          ))}
        </div>
      )}

      <FloatingMenu
        open={Boolean(sortAnchor)}
        onClose={() => setSortAnchor(null)}
        anchorRect={sortAnchor}
        align="right"
        items={sortMenuItems}
      />
    </div>
  );
}

export function WatchlistPage(props: {
  onConnectDrivemby: () => void;
  getScrollTop: () => number;
}) {
  return <WatchCollectionPage mode="watchlist" {...props} />;
}

export function FavoritesPage(props: {
  onConnectDrivemby: () => void;
  getScrollTop: () => number;
}) {
  return <WatchCollectionPage mode="favorites" {...props} />;
}
