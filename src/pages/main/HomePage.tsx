import { useState } from "react";
import { ChevronRightIcon } from "@/design-system/icons";
import { PosterCard } from "@/components/media/PosterCard";
import { ProgressThumbCard } from "@/components/media/ProgressThumbCard";
import { Rail } from "@/components/media/Rail";
import { OnboardingCard } from "@/components/watch/OnboardingCard";
import { Button, InlineBanner, Skeleton } from "@/components/ui/Primitives";
import {
  useDrivembyLatest,
  useDrivembyResume,
  useHideFromResume,
  usePrimaryCatalog,
  useSmbShares,
  useToggleFavorite,
  useTogglePlayed,
  useToggleWatchlist,
} from "@/data/hooks";
import { dictionaries } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { zeroTicks } from "@/lib/format";
import { playbackStartItem } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import { useToastStore } from "@/stores/toastStore";
import type { CatalogView, ItemDto } from "@/types/phase1";

export function HomePage({
  onConnectDrivemby,
  onManageDrivemby,
  onAddSmb,
  getScrollTop,
}: {
  onConnectDrivemby: () => void;
  onManageDrivemby: (catalog: CatalogView) => void;
  onAddSmb: () => void;
  getScrollTop: () => number;
}) {
  const locale = useAppStore((s) => s.locale);
  const setActivePlayback = useAppStore((s) => s.setActivePlayback);
  const t = dictionaries[locale];
  const push = useNavStore((s) => s.push);
  const navigateRoot = useNavStore((s) => s.navigateRoot);
  const pushToast = useToastStore((s) => s.push);

  const { catalog, isLoading: catalogLoading } = usePrimaryCatalog();
  const { data: smbShares = [] } = useSmbShares();

  const isAuthExpired =
    Boolean(catalog) &&
    (catalog?.authState === "password_invalid" ||
      catalog?.authState === "needs_login");
  const activeCatalogId = catalog && !isAuthExpired ? catalog.id : undefined;

  const {
    data: resumeData,
    isPending: resumePending,
    isError: resumeError,
    refetch: refetchResume,
  } = useDrivembyResume(activeCatalogId, 20);

  const {
    data: latestItems = [],
    isPending: latestPending,
    isError: latestError,
    refetch: refetchLatest,
  } = useDrivembyLatest(activeCatalogId, undefined, 24);

  const hideFromResume = useHideFromResume();
  const togglePlayed = useTogglePlayed();
  const toggleFav = useToggleFavorite();
  const toggleWatchlist = useToggleWatchlist();
  const [busyItemId, setBusyItemId] = useState<string | null>(null);

  const handleOpenDetail = (item: ItemDto) => {
    const targetId =
      item.itemType === "Episode" && item.seriesId ? item.seriesId : item.id;
    push(
      {
        name: "detail",
        catalogId: item.catalogId,
        itemId: targetId,
        seasonId: item.seasonId ?? undefined,
        seedItem: item.itemType === "Episode" ? undefined : item,
      },
      { scrollTop: getScrollTop(), focusKey: `item:${item.id}` },
    );
  };

  const handlePlay = async (item: ItemDto, fromStart = false) => {
    setBusyItemId(item.id);
    try {
      const titleStr =
        item.itemType === "Episode" && item.seriesName
          ? `${item.seriesName} · S${item.parentIndexNumber ?? 1}E${item.indexNumber ?? 1} ${item.name}`
          : item.name;
      const res = await playbackStartItem({
        catalogId: item.catalogId,
        itemId: item.id,
        startTicks: fromStart ? zeroTicks() : undefined,
        title: titleStr,
      });
      setActivePlayback({
        catalogId: item.catalogId,
        itemId: item.id,
        title: titleStr,
        transport: res.transport,
        mediaSourceId: res.mediaSourceId,
      });
    } catch (err) {
      const parsed = parseAppError(err);
      if (parsed.code === "library.drivemby.shareMissing") {
        handleOpenDetail(item);
        return;
      }
      pushToast({
        message: getLocalizedErrorMessage(parsed, locale),
        tone: "danger",
      });
    } finally {
      setBusyItemId(null);
    }
  };

  // Not connected yet -> Onboarding Hero Card (§6.2)
  if (!catalogLoading && !catalog) {
    return (
      <div className="rex-page-pad mx-auto max-w-[1160px] py-6">
        <OnboardingCard
          hasSmbOnly={smbShares.length > 0}
          onConnectDrivemby={onConnectDrivemby}
          onAddSmb={onAddSmb}
        />
      </div>
    );
  }

  const resumeItems = resumeData?.items ?? [];

  return (
    <div className="space-y-8 py-6">
      {/* Auth expired top banner */}
      {isAuthExpired && catalog && (
        <div className="rex-page-pad">
          <InlineBanner
            tone="danger"
            action={
              <Button
                variant="primary"
                size="sm"
                onClick={() => onManageDrivemby(catalog)}
              >
                {t.library.drivemby.reauth}
              </Button>
            }
          >
            {t.library.drivemby.authExpiredBanner}
          </InlineBanner>
        </div>
      )}

      {/* Section 1: Continue Watching Rail (240x135) */}
      {activeCatalogId && (resumePending || resumeError || resumeItems.length > 0) && (
        <Rail
          title={t.home.continueWatching}
          arrowTopOffset={80}
          action={
            resumeItems.length > 0 ? (
              <Button
                variant="ghost"
                size="sm"
                rightIcon={<ChevronRightIcon size={14} />}
                onClick={() => navigateRoot("watching")}
              >
                {t.common.seeAll}
              </Button>
            ) : undefined
          }
        >
          {resumePending && !resumeData ? (
            Array.from({ length: 5 }).map((_, i) => (
              <div key={i} className="w-[240px] shrink-0 space-y-2">
                <Skeleton className="h-[135px] w-[240px] rounded-card" />
                <Skeleton className="h-4 w-3/4" />
                <Skeleton className="h-3 w-1/2" />
              </div>
            ))
          ) : resumeError ? (
            <div className="flex h-[135px] w-full items-center justify-between rounded-card border border-line bg-surface px-5">
              <span className="text-[14px] text-fg-muted">
                {t.home.sectionError}
              </span>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => void refetchResume()}
              >
                {t.common.retry}
              </Button>
            </div>
          ) : (
            resumeItems.map((item) => (
              <ProgressThumbCard
                key={item.id}
                item={item}
                width={240}
                busy={busyItemId === item.id}
                onPlay={(it, fromStart) => void handlePlay(it, fromStart)}
                onOpenDetail={handleOpenDetail}
                onMarkPlayed={(it) =>
                  togglePlayed.mutate({
                    catalogId: it.catalogId,
                    itemId: it.id,
                    played: true,
                  })
                }
                onHideFromResume={(it) => {
                  hideFromResume.mutate(
                    { catalogId: it.catalogId, itemId: it.id, hide: true },
                    {
                      onSuccess: () =>
                        pushToast({
                          message: t.watch.toast.hidden,
                          tone: "info",
                          actionLabel: t.common.undo,
                          onAction: () =>
                            hideFromResume.mutate({
                              catalogId: it.catalogId,
                              itemId: it.id,
                              hide: false,
                            }),
                        }),
                    },
                  );
                }}
              />
            ))
          )}
        </Rail>
      )}

      {/* Section 2: Recently Added Rail (142x213 PosterWall) */}
      {activeCatalogId && (
        latestPending && latestItems.length === 0 ? (
          <Rail title={t.home.latest} arrowTopOffset={118}>
            {Array.from({ length: 8 }).map((_, i) => (
              <div key={i} className="w-[142px] shrink-0 space-y-2">
                <Skeleton className="h-[213px] w-[142px] rounded-card" />
                <Skeleton className="h-3.5 w-3/4" />
                <Skeleton className="h-3 w-1/2" />
              </div>
            ))}
          </Rail>
        ) : latestError && latestItems.length === 0 ? (
          <div className="rex-page-pad">
            <h2 className="mb-3 text-[20px] font-semibold text-fg">
              {t.home.latest}
            </h2>
            <div className="flex h-[135px] items-center justify-between rounded-card border border-line bg-surface px-5">
              <span className="text-[14px] text-fg-muted">
                {t.home.sectionError}
              </span>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => void refetchLatest()}
              >
                {t.common.retry}
              </Button>
            </div>
          </div>
        ) : latestItems.length === 0 ? (
          <div className="rex-page-pad mx-auto max-w-[1160px]">
            <OnboardingCard
              variant="libraryEmpty"
              onRefresh={() => void refetchLatest()}
            />
          </div>
        ) : (
          <Rail
            title={t.home.latest}
            arrowTopOffset={118}
            action={
              <Button
                variant="ghost"
                size="sm"
                rightIcon={<ChevronRightIcon size={14} />}
                onClick={() =>
                  push(
                    {
                      name: "libraryBrowse",
                      catalogId: activeCatalogId,
                      kind: "all",
                      sortBy: "DateCreated",
                      sortOrder: "Descending",
                    },
                    { scrollTop: getScrollTop() },
                  )
                }
              >
                {t.common.seeAll}
              </Button>
            }
          >
            {latestItems.map((item) => (
              <PosterCard
                key={item.id}
                item={item}
                width={142}
                onOpen={handleOpenDetail}
                onQuickPlay={(it) => void handlePlay(it)}
                onToggleWatchlist={(it) =>
                  toggleWatchlist.mutate({
                    catalogId: it.catalogId,
                    itemId: it.id,
                    watchlisted: !it.userData?.isWatchlisted,
                  })
                }
                onToggleFavorite={(it) =>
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
          </Rail>
        )
      )}
    </div>
  );
}
