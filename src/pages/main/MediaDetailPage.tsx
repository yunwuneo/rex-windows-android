import { useEffect, useMemo, useRef, useState } from "react";
import { RexScriptMediaDetail } from "@/components/detail/RexScriptMediaDetail";
import { useQueryClient } from "@tanstack/react-query";
import {
  AlertTriangleIcon,
  BellFillIcon,
  BellIcon,
  BookmarkFillIcon,
  BookmarkIcon,
  CheckCircleFillIcon,
  CheckCircleIcon,
  CheckIcon,
  ChevronDownIcon,
  ChevronLeftIcon,
  ChevronRightIcon,
  CopyIcon,
  FolderNetworkIcon,
  HeartFillIcon,
  HeartIcon,
  MoreHorizontalIcon,
  PlayFillIcon,
  RefreshIcon,
  RssIcon,
  SpinnerIcon,
  StarFillIcon,
} from "@/design-system/icons";
import { ErrorStateIllustration } from "@/design-system/illustrations";
import {
  computeAdaptiveHeroVeil,
  extractPaletteFromImage,
  getThemeAccentFallbackRgb,
  type AmbientPalette,
} from "@/design-system/ambient";
import { CastRail } from "@/components/detail/CastRail";
import { RatingStrip } from "@/components/detail/RatingStrip";
import { ReminderPopover } from "@/components/detail/ReminderPopover";
import { TrailerRail, type TrailerItem } from "@/components/detail/TrailerRail";
import { WatchlistTicket } from "@/components/detail/WatchlistTicket";
import { SmbShareDialog } from "@/components/library/SmbShareDialog";
import { PosterCard } from "@/components/media/PosterCard";
import { Rail } from "@/components/media/Rail";
import { RexImage } from "@/components/media/RexImage";
import { Dialog } from "@/components/ui/Dialog";
import { FloatingMenu, type MenuItemSpec } from "@/components/ui/Menu";
import {
  Button,
  EmptyState,
  IconButton,
  ProgressBar,
  Skeleton,
  SourceMonogram,
  SpecBadge,
} from "@/components/ui/Primitives";
import {
  useDrivembyEpisodes,
  useDrivembyItem,
  useDrivembyNextUp,
  useDrivembyPlaybackInfo,
  useDrivembySeasons,
  useDrivembySimilar,
  useEpisodeReminders,
  useSmbShares,
  useSubscriptions,
  useToggleFavorite,
  useTogglePlayed,
  useToggleWatchlist,
} from "@/data/hooks";
import { qk } from "@/data/keys";
import { dictionaries, fmt, plural } from "@/i18n";
import { getLocalizedErrorMessage, getLocalizedPlaybackErrorMessage, parseAppError } from "@/lib/errors";
import {
  classifyDriveKind,
  computeProgressPercent,
  deriveSourceBadges,
  formatClockTime,
  formatDuration,
  formatRemaining,
  formatShortDate,
  getDriveDisplayName,
  isUnaired,
  middleTruncateFileName,
  parseBigIntSafe,
  ticksToSeconds,
  zeroTicks,
} from "@/lib/format";
import { resolveRexImageUrl } from "@/lib/rexImg";
import {
  playbackStartItem,
  subscriptionDelete,
  subscriptionUpsert,
} from "@/lib/tauri";
import { useAppStore, useReducedMotion } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { useNavStore } from "@/stores/navStore";
import { useSearchStore } from "@/stores/searchStore";
import { useToastStore } from "@/stores/toastStore";
import { sourcePrefKey } from "@/lib/playbackSourcePreference";
import type {
  ItemDto,
  MediaSourceDto,
  SmbBindPrefill,
  TicksStr,
} from "@/types/phase1";
import type { HeroArtworkMode, RexScriptDetailItem } from "@/types/phase4";

type PlayButtonState =
  | "idle"
  | "preparing"
  | "preparingSlow"
  | "bindRequired"
  | "failed";

function seasonPrefKey(catalogId: string, seriesId: string) {
  return `rex.detail.season.${catalogId}.${seriesId}`;
}

interface MediaDetailNavigationProps {
  itemId: string;
  onBack: () => void;
  initialSeasonId?: string;
  seedItem?: ItemDto;
  getScrollTop?: () => number;
}

export function MediaDetailPage(props: MediaDetailNavigationProps & {
  catalogId?: string;
  rexscriptItem?: RexScriptDetailItem;
}) {
  if (props.rexscriptItem) {
    return (
      <RexScriptMediaDetail
        key={JSON.stringify([props.rexscriptItem.installId, props.itemId])}
        source={props.rexscriptItem}
        onBack={props.onBack}
      />
    );
  }
  if (!props.catalogId) return null;
  return <DrivembyMediaDetail {...props} catalogId={props.catalogId} />;
}

function DrivembyMediaDetail({
  catalogId,
  itemId,
  initialSeasonId,
  seedItem,
  onBack,
  getScrollTop,
}: MediaDetailNavigationProps & { catalogId: string }) {
  const locale = useAppStore((s) => s.locale);
  const theme = useAppStore((s) => s.theme);
  const settingsMap = useAppStore((s) => s.settingsMap);
  const setActivePlayback = useAppStore((s) => s.setActivePlayback);
  const reducedMotion = useReducedMotion();
  const activeEnv = useEnvironmentStore((s) => s.getActiveEnvironment());
  const push = useNavStore((s) => s.push);
  const recordRecentOpened = useSearchStore((s) => s.recordRecentOpened);
  const qc = useQueryClient();
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);

  const heroArtworkMode = (settingsMap["interface.heroArtworkMode"]?.value ??
    "auto") as HeroArtworkMode;

  const {
    data: item,
    isPending: itemPending,
    isError: itemError,
    error: itemErrorObj,
    refetch: refetchItem,
  } = useDrivembyItem(catalogId, itemId, seedItem);

  const isSeries = item?.itemType === "Series";

  const { data: seasonsData } = useDrivembySeasons(
    catalogId,
    itemId,
    Boolean(isSeries),
  );
  const { data: nextUpData } = useDrivembyNextUp(
    catalogId,
    itemId,
    1,
  );
  const nextUpEpisode = isSeries ? nextUpData?.items[0] : undefined;

  // Sort seasons: regular ascending, Specials (IndexNumber === 0) last
  const sortedSeasons = useMemo(() => {
    const list = seasonsData?.items ?? [];
    return [...list].sort((a, b) => {
      const ai = a.indexNumber ?? 9999;
      const bi = b.indexNumber ?? 9999;
      if (ai === 0 && bi !== 0) return 1;
      if (bi === 0 && ai !== 0) return -1;
      return ai - bi;
    });
  }, [seasonsData?.items]);

  const [selectedSeasonId, setSelectedSeasonId] = useState<string | undefined>(
    initialSeasonId,
  );
  const [logoFailed, setLogoFailed] = useState(false);

  useEffect(() => {
    setLogoFailed(false);
  }, [item?.id, item?.images.logoUrl]);

  // Pick default season: explicit -> persisted -> nextUp season -> first season
  useEffect(() => {
    if (!isSeries || sortedSeasons.length === 0) return;
    if (
      selectedSeasonId &&
      sortedSeasons.some((s) => s.id === selectedSeasonId)
    ) {
      return;
    }
    const persisted = (() => {
      try {
        return window.localStorage.getItem(seasonPrefKey(catalogId, itemId));
      } catch {
        return null;
      }
    })();
    const pick =
      sortedSeasons.find((s) => s.id === persisted)?.id ??
      sortedSeasons.find((s) => s.id === nextUpEpisode?.seasonId)?.id ??
      sortedSeasons[0]?.id;
    if (pick) setSelectedSeasonId(pick);
  }, [
    isSeries,
    sortedSeasons,
    selectedSeasonId,
    catalogId,
    itemId,
    nextUpEpisode?.seasonId,
  ]);

  const {
    data: episodesData,
    isPending: episodesPending,
    isError: episodesError,
    refetch: refetchEpisodes,
  } = useDrivembyEpisodes(catalogId, itemId, selectedSeasonId, Boolean(isSeries));

  const episodes = episodesData?.items ?? [];

  // Target playable item (movie itself OR series nextUp / first episode)
  const targetPlayItem = isSeries
    ? nextUpEpisode ?? episodes[0]
    : item;

  const { data: playbackInfo } = useDrivembyPlaybackInfo(
    catalogId,
    targetPlayItem?.id,
    Boolean(targetPlayItem?.id),
  );
  const { data: smbShares = [] } = useSmbShares();
  const { data: similarData } = useDrivembySimilar(
    catalogId,
    itemId,
    18,
    Boolean(item),
  );
  const { data: subscriptions = [] } = useSubscriptions(activeEnv.id);
  const { data: reminders = [] } = useEpisodeReminders();

  const existingSubscription = useMemo(
    () =>
      subscriptions.find(
        (s) =>
          s.externalId === itemId &&
          (!s.catalogId || s.catalogId === catalogId),
      ) ?? null,
    [subscriptions, itemId, catalogId],
  );

  const existingReminder = useMemo(
    () =>
      reminders.find(
        (r) =>
          r.status !== "dismissed" &&
          ((existingSubscription && r.subscriptionId === existingSubscription.id) ||
            (r.catalogId === catalogId &&
              (r.itemId === itemId || r.seriesTitle === item?.name))),
      ) ?? null,
    [reminders, existingSubscription, catalogId, itemId, item?.name],
  );

  // Record recently opened item for Zero-Query Search view
  useEffect(() => {
    if (!item) return;
    recordRecentOpened({
      key: `media:${catalogId}:${item.id}`,
      kind: "media",
      title: item.name,
      subtitle: item.productionYear ? String(item.productionYear) : undefined,
      posterUrl: item.images.primaryUrl,
      catalogId,
      itemId: item.id,
    });
  }, [item?.id, item?.name, item?.productionYear, item?.images.primaryUrl, catalogId, recordRecentOpened]);

  const mediaSources: MediaSourceDto[] = useMemo(() => {
    if (playbackInfo?.mediaSources?.length) return playbackInfo.mediaSources;
    if (targetPlayItem?.mediaSources?.length) return targetPlayItem.mediaSources;
    return item?.mediaSources ?? [];
  }, [playbackInfo?.mediaSources, targetPlayItem?.mediaSources, item?.mediaSources]);

  const [selectedSourceId, setSelectedSourceId] = useState<string | undefined>(
    () => {
      try {
        return (
          window.localStorage.getItem(sourcePrefKey(catalogId, itemId)) ??
          undefined
        );
      } catch {
        return undefined;
      }
    },
  );
  useEffect(() => {
    const key = sourcePrefKey(catalogId, itemId);
    const sync = (event: StorageEvent) => {
      if (event.key === key) setSelectedSourceId(event.newValue ?? undefined);
    };
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, [catalogId, itemId]);

  const activeSource: MediaSourceDto | undefined = useMemo(() => {
    if (mediaSources.length === 0) return undefined;
    return (
      mediaSources.find((s) => s.id === selectedSourceId) ?? mediaSources[0]
    );
  }, [mediaSources, selectedSourceId]);

  // Dynamic Hero palette & adaptive contrast veil
  const [palette, setPalette] = useState<AmbientPalette>(() => ({
    ambient: getThemeAccentFallbackRgb(),
    luminanceBL: 0.14,
    isFallback: true,
  }));

  const heroImageRaw = useMemo(() => {
    if (!item) return null;
    if (heroArtworkMode === "textless_poster") {
      return item.images.primaryUrl ?? item.images.backdropUrl;
    }
    if (heroArtworkMode === "backdrop") {
      return item.images.backdropUrl ?? item.images.primaryUrl;
    }
    return item.images.backdropUrl ?? item.images.primaryUrl;
  }, [item, heroArtworkMode]);
  const isPosterHeroBlur = Boolean(
    item &&
      heroArtworkMode !== "textless_poster" &&
      !item.images.backdropUrl &&
      item.images.primaryUrl,
  );
  const heroImageUrl = resolveRexImageUrl(heroImageRaw);

  useEffect(() => {
    let active = true;
    if (!heroImageUrl || !item) return;
    void extractPaletteFromImage(
      heroImageUrl,
      `${item.catalogId}:${item.id}:${heroImageRaw}`,
    ).then((p) => {
      if (active) setPalette(p);
    });
    return () => {
      active = false;
    };
  }, [heroImageUrl, heroImageRaw, item]);

  const isDarkTheme =
    theme === "dark" ||
    (theme === "system" &&
      window.matchMedia("(prefers-color-scheme: dark)").matches);

  const { veil, needsScrimPlate } = useMemo(
    () => computeAdaptiveHeroVeil(palette.luminanceBL, isDarkTheme),
    [palette.luminanceBL, isDarkTheme],
  );

  // Sticky topbar transition after scrolling past Hero
  const heroEndSentinelRef = useRef<HTMLDivElement | null>(null);
  const [passedHero, setPassedHero] = useState(false);

  useEffect(() => {
    const el = heroEndSentinelRef.current;
    if (!el) return;
    const io = new IntersectionObserver(
      (entries) => setPassedHero(!entries[0]?.isIntersecting),
      { threshold: 0 },
    );
    io.observe(el);
    return () => io.disconnect();
  }, [item?.id]);

  // UI states
  const [overviewExpanded, setOverviewExpanded] = useState(false);
  const [overviewOverflows, setOverviewOverflows] = useState(false);
  const overviewRef = useRef<HTMLParagraphElement | null>(null);
  const [mediaInfoOpen, setMediaInfoOpen] = useState(false);
  const [playState, setPlayState] = useState<PlayButtonState>("idle");
  const [playErrorMsg, setPlayErrorMsg] = useState<string | null>(null);
  const [loadingEpisodeId, setLoadingEpisodeId] = useState<string | null>(null);
  const [subBusy, setSubBusy] = useState(false);
  const [reminderAnchor, setReminderAnchor] = useState<DOMRect | null>(null);

  // Precise 2-line overview overflow detection via ResizeObserver (Spec §6.1)
  useEffect(() => {
    const el = overviewRef.current;
    if (!el || overviewExpanded) return;
    const measure = () => {
      setOverviewOverflows(el.scrollHeight > el.clientHeight + 1);
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [item?.overview, overviewExpanded]);

  const [shareMissingPrefill, setShareMissingPrefill] =
    useState<SmbBindPrefill | null>(null);
  const [shareLinkedBanner, setShareLinkedBanner] = useState<string | null>(
    null,
  );
  const [bindDialogOpen, setBindDialogOpen] = useState(false);

  const [splitMenuAnchor, setSplitMenuAnchor] = useState<DOMRect | null>(null);
  const [moreMenuAnchor, setMoreMenuAnchor] = useState<DOMRect | null>(null);
  const [sourcePickerAnchor, setSourcePickerAnchor] = useState<DOMRect | null>(
    null,
  );
  const [confirmSeriesPlayed, setConfirmSeriesPlayed] = useState(false);

  // Watchlist ticket animation state
  const watchlistBtnRef = useRef<HTMLButtonElement | null>(null);
  const playBtnRef = useRef<HTMLButtonElement | null>(null);
  const shareGuideRef = useRef<HTMLDivElement | null>(null);
  const [ticketState, setTicketState] = useState<{
    key: number;
    rect: DOMRect;
  } | null>(null);
  const [heartPulse, setHeartPulse] = useState(false);
  const [guidePulse, setGuidePulse] = useState(false);

  const toggleFav = useToggleFavorite();
  const toggleWatchlist = useToggleWatchlist();
  const togglePlayed = useTogglePlayed();

  // Pre-check SMB share presence when activeSource is SMB
  const smbPrecheckMissing = Boolean(
    activeSource?.isSmb && smbShares.length === 0,
  );

  const effectiveShareMissing =
    shareMissingPrefill ??
    (smbPrecheckMissing
      ? {
          host: "nas.local",
          port: 445,
          share: activeSource?.originDrive ?? "Media",
          rootPath: "/",
        }
      : null);

  const isBindRequired =
    Boolean(effectiveShareMissing) && !shareLinkedBanner;

  const selectSource = (srcId: string) => {
    setSelectedSourceId(srcId);
    setShareMissingPrefill(null);
    setPlayErrorMsg(null);
    setPlayState("idle");
    try {
      window.localStorage.setItem(sourcePrefKey(catalogId, itemId), srcId);
    } catch {
      // ignore
    }
  };

  const triggerPlay = async (
    playItem: ItemDto | undefined,
    opts?: { fromStart?: boolean; mediaSourceId?: string },
  ) => {
    if (!playItem) return;
    setPlayErrorMsg(null);
    setPlayState("preparing");
    if (playItem.itemType === "Episode") {
      setLoadingEpisodeId(playItem.id);
    }

    const slowTimer = window.setTimeout(() => {
      setPlayState((cur) => (cur === "preparing" ? "preparingSlow" : cur));
    }, 8000);

    try {
      const startTicks: TicksStr | undefined = opts?.fromStart
        ? zeroTicks()
        : undefined;
      const titleStr =
        playItem.itemType === "Episode" && playItem.seriesName
          ? `${playItem.seriesName} · S${playItem.parentIndexNumber ?? 1}E${playItem.indexNumber ?? 1} ${playItem.name}`
          : playItem.name;

      const res = await playbackStartItem({
        catalogId,
        itemId: playItem.id,
        mediaSourceId:
          opts?.mediaSourceId ??
          (playItem.id === targetPlayItem?.id ? activeSource?.id : undefined),
        startTicks,
        title: titleStr,
      });

      setActivePlayback({
        catalogId,
        itemId: playItem.id,
        title: titleStr,
        transport: res.transport,
        mediaSourceId: res.mediaSourceId,
      });
      setPlayState("idle");
    } catch (err) {
      const parsed = parseAppError(err);
      if (parsed.code === "library.drivemby.shareMissing") {
        setShareMissingPrefill(
          parsed.shareMissingPrefill ?? {
            host: "nas.local",
            port: 445,
            share: "Media",
            rootPath: "/",
          },
        );
        setPlayState("bindRequired");
        setGuidePulse(true);
        window.setTimeout(() => setGuidePulse(false), 650);
        shareGuideRef.current?.scrollIntoView({
          behavior: "smooth",
          block: "center",
        });
      } else {
        setPlayState("failed");
        setPlayErrorMsg(getLocalizedPlaybackErrorMessage(parsed, locale));
      }
    } finally {
      window.clearTimeout(slowTimer);
      setLoadingEpisodeId(null);
    }
  };

  const handleToggleWatchlistClick = () => {
    if (!item) return;
    const nextVal = !item.userData?.isWatchlisted;

    toggleWatchlist.mutate(
      { catalogId, itemId: item.id, watchlisted: nextVal },
      {
        onSuccess: () => {
          if (nextVal) {
            if (!reducedMotion && watchlistBtnRef.current) {
              setTicketState({
                key: Date.now(),
                rect: watchlistBtnRef.current.getBoundingClientRect(),
              });
            }
            pushToast({
              message: t.detail.watchlistAdded,
              tone: reducedMotion ? "ticket" : "success",
              actionLabel: t.common.undo,
              onAction: () =>
                toggleWatchlist.mutate({
                  catalogId,
                  itemId: item.id,
                  watchlisted: false,
                }),
            });
          } else {
            pushToast({
              message: t.detail.watchlistRemoved,
              tone: "info",
              actionLabel: t.common.undo,
              onAction: () =>
                toggleWatchlist.mutate({
                  catalogId,
                  itemId: item.id,
                  watchlisted: true,
                }),
            });
          }
        },
        onError: () => {
          pushToast({
            message: t.watch.toast.syncFailed,
            tone: "danger",
          });
        },
      },
    );
  };

  const handleToggleSubscription = async () => {
    if (!item || subBusy) return;
    setSubBusy(true);
    try {
      if (existingSubscription) {
        const snapshot = existingSubscription;
        await subscriptionDelete(snapshot.id);
        await qc.invalidateQueries({
          queryKey: qk.subscriptions(activeEnv.id),
        });
        pushToast({
          message: t.detailExtra.unsubscribedToast,
          tone: "info",
          actionLabel: t.common.undo,
          onAction: () => {
            void subscriptionUpsert({
              environmentId: snapshot.environmentId,
              sourceKind: snapshot.sourceKind,
              catalogId: snapshot.catalogId ?? undefined,
              externalId: snapshot.externalId,
              mediaType: snapshot.mediaType,
              title: snapshot.title,
              posterUrl: snapshot.posterUrl ?? undefined,
              tmdbId: snapshot.tmdbId ?? undefined,
              imdbId: snapshot.imdbId ?? undefined,
              status: snapshot.status,
              nextAirDate: snapshot.nextAirDate ?? undefined,
              nextSeason: snapshot.nextSeason ?? undefined,
              nextEpisode: snapshot.nextEpisode ?? undefined,
              notifyEnabled: snapshot.notifyEnabled,
            }).then(() =>
              qc.invalidateQueries({
                queryKey: qk.subscriptions(activeEnv.id),
              }),
            );
          },
        });
      } else {
        const created = await subscriptionUpsert({
          environmentId: activeEnv.id,
          sourceKind: "drivemby",
          catalogId,
          externalId: item.id,
          mediaType: isSeries ? "tv" : "movie",
          title: item.name,
          posterUrl: item.images.primaryUrl ?? null,
          tmdbId: item.providerIds?.Tmdb ?? item.providerIds?.tmdb ?? null,
          imdbId: item.providerIds?.Imdb ?? item.providerIds?.imdb ?? null,
          status: "watching",
          nextAirDate: nextUpEpisode?.premiereDate ?? null,
          nextSeason: nextUpEpisode?.parentIndexNumber ?? null,
          nextEpisode: nextUpEpisode?.indexNumber ?? null,
          notifyEnabled: true,
        });
        await qc.invalidateQueries({
          queryKey: qk.subscriptions(activeEnv.id),
        });
        pushToast({
          message: t.detailExtra.subscribedToast,
          tone: "success",
          actionLabel: t.common.undo,
          onAction: () => {
            void subscriptionDelete(created.id).then(() =>
              qc.invalidateQueries({
                queryKey: qk.subscriptions(activeEnv.id),
              }),
            );
          },
        });
      }
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setSubBusy(false);
    }
  };

  const handleToggleFavoriteClick = () => {
    if (!item) return;
    const nextVal = !item.userData?.isFavorite;
    if (nextVal) {
      setHeartPulse(true);
      window.setTimeout(() => setHeartPulse(false), 200);
    }
    toggleFav.mutate(
      { catalogId, itemId: item.id, favorite: nextVal },
      {
        onSuccess: () => {
          pushToast({
            message: nextVal ? t.detail.favoriteAdded : t.detail.favoriteRemoved,
            tone: nextVal ? "success" : "info",
            actionLabel: t.common.undo,
            onAction: () =>
              toggleFav.mutate({
                catalogId,
                itemId: item.id,
                favorite: !nextVal,
              }),
          });
        },
        onError: () => {
          pushToast({ message: t.watch.toast.syncFailed, tone: "danger" });
        },
      },
    );
  };

  const handleTogglePlayedClick = () => {
    if (!item) return;
    const nextVal = !item.userData?.played;
    if (isSeries && nextVal) {
      setConfirmSeriesPlayed(true);
      return;
    }
    togglePlayed.mutate(
      { catalogId, itemId: item.id, played: nextVal },
      {
        onSuccess: () => {
          pushToast({
            message: nextVal ? t.watch.toast.markedPlayed : t.detail.markUnplayed,
            tone: "info",
          });
        },
        onError: () => {
          pushToast({ message: t.watch.toast.syncFailed, tone: "danger" });
        },
      },
    );
  };

  if (itemPending && !item) {
    return (
      <div className="space-y-6 pb-10">
        <Skeleton className="h-[360px] w-full rounded-none" />
        <div className="rex-page-pad space-y-4">
          <div className="flex gap-3">
            <Skeleton className="h-10 w-40" />
            <Skeleton className="h-10 w-10" />
            <Skeleton className="h-10 w-10" />
            <Skeleton className="h-10 w-10" />
          </div>
          <Skeleton className="h-20 max-w-[640px] rounded-card" />
        </div>
      </div>
    );
  }

  if (itemError && !item) {
    const parsed = parseAppError(itemErrorObj);
    return (
      <div className="rex-page-pad py-12">
        <EmptyState
          illustration={<ErrorStateIllustration />}
          title={
            parsed.httpStatus === 404
              ? t.detail.error.notFound
              : t.detail.error.load
          }
          description={getLocalizedErrorMessage(parsed, locale)}
          actions={
            <>
              <Button variant="secondary" onClick={onBack}>
                {t.common.back}
              </Button>
              <Button variant="primary" onClick={() => void refetchItem()}>
                {t.common.retry}
              </Button>
            </>
          }
        />
      </div>
    );
  }

  if (!item) return null;

  // Primary Play button label & progress
  const targetUd = targetPlayItem?.userData;
  const targetPosTicks = parseBigIntSafe(targetUd?.playbackPositionTicks);
  const hasResume = !targetUd?.played && targetPosTicks > 0n;
  const resumePct = computeProgressPercent(
    targetUd?.playbackPositionTicks,
    targetPlayItem?.runTimeTicks,
    targetUd?.playedPercentage,
  );
  const remainingLabel = formatRemaining(
    targetPlayItem?.runTimeTicks,
    targetUd?.playbackPositionTicks,
    locale,
  );

  const primaryBtnLabel = (() => {
    if (playState === "preparing") return t.detail.preparing;
    if (playState === "preparingSlow") return t.detail.preparingSlow;
    if (playState === "failed") return t.detail.retry;
    if (isBindRequired) return t.detail.bindToPlay;
    if (isSeries && nextUpEpisode) {
      const s = nextUpEpisode.parentIndexNumber ?? 1;
      const e = nextUpEpisode.indexNumber ?? 1;
      if (hasResume) {
        return fmt(t.detail.resumeEpisode, {
          s,
          e,
          time: formatClockTime(ticksToSeconds(targetUd?.playbackPositionTicks)),
        });
      }
      return fmt(t.detail.playEpisode, { s, e });
    }
    if (hasResume) {
      return remainingLabel
        ? fmt(t.detail.resumeRemaining, { remaining: remainingLabel })
        : t.detail.resume;
    }
    return t.detail.play;
  })();

  const hasSplitDropdown = hasResume || mediaSources.length > 1;
  const metaParts: string[] = [];
  if (item.productionYear) metaParts.push(String(item.productionYear));
  if (isSeries && sortedSeasons.length > 0) {
    metaParts.push(
      plural(
        locale,
        sortedSeasons.length,
        t.browse.seasonsCount_one,
        t.browse.seasonsCount_other,
      ),
    );
  } else {
    const dur = formatDuration(item.runTimeTicks, locale);
    if (dur) metaParts.push(dur);
  }
  if (item.genres.length > 0) {
    metaParts.push(item.genres.slice(0, 3).join(" / "));
  }

  const alternateSources = mediaSources.filter((s) => s.id !== activeSource?.id);
  const playableAlternate = alternateSources.find((s) => !s.isSmb);

  const sourcePickerItems: MenuItemSpec[] = mediaSources.map((src) => {
    const driveKind = classifyDriveKind(src.originDrive, src.isSmb);
    const driveLabel = getDriveDisplayName(src.originDrive, src.isSmb, locale);
    const fname = src.originFileName ?? src.name ?? src.id;
    const badges = deriveSourceBadges(src)
      .slice(0, 4)
      .map((b) => b.label)
      .join(" · ");
    return {
      id: src.id,
      label: `${driveLabel} · ${middleTruncateFileName(fname, 34)}`,
      sublabel: src.isSmb && smbShares.length === 0
        ? `${t.detail.source.needsBinding}${badges ? ` · ${badges}` : ""}`
        : badges || undefined,
      icon: <SourceMonogram kind={driveKind} size="sm" />,
      checked: src.id === activeSource?.id,
      onSelect: () => selectSource(src.id),
    };
  });

  const playedEpCount = episodes.filter((e) => e.userData?.played).length;

  // Derive trailers from providerIds if present (e.g. `trailerUrl` / `trailer_url`)
  const derivedTrailers: TrailerItem[] = (() => {
    const out: TrailerItem[] = [];
    const rawUrl =
      item.providerIds?.trailerUrl ??
      item.providerIds?.trailer_url ??
      item.providerIds?.Trailer;
    if (rawUrl && /^https?:\/\//i.test(rawUrl.trim())) {
      out.push({
        id: `${item.id}-trailer-0`,
        title: `${item.name} · ${t.detailExtra.trailer}`,
        url: rawUrl.trim(),
        thumbnailUrl: item.images.backdropUrl ?? item.images.primaryUrl,
        kind: "trailer",
      });
    }
    return out;
  })();

  const hasUnairedOrOngoing =
    isSeries &&
    (episodes.some((ep) => isUnaired(ep.premiereDate)) ||
      Boolean(nextUpEpisode) ||
      Boolean(existingSubscription) ||
      Boolean(existingReminder));

  const similarItems = similarData?.items ?? [];

  const renderHeroTextBlock = (attachOverviewRef: boolean) => (
    <div
      className={`max-w-[720px] ${
        needsScrimPlate
          ? "rounded-panel p-4"
          : ""
      }`}
      style={
        needsScrimPlate
          ? { backgroundColor: "color-mix(in srgb, var(--page) 45%, transparent)" }
          : undefined
      }
    >
      {item.images.logoUrl && !logoFailed ? (
        <img
          src={resolveRexImageUrl(item.images.logoUrl) ?? undefined}
          alt={item.name}
          aria-label={item.name}
          onError={() => setLogoFailed(true)}
          className="max-h-[80px] max-w-[min(420px,80%)] object-contain object-left @min-[660px]/main:max-h-[120px]"
        />
      ) : (
        <h1 className="line-clamp-2 text-[28px] font-bold leading-[34px] tracking-[-0.01em] text-fg @min-[660px]/main:text-[40px] @min-[660px]/main:leading-[44px]">
          {item.name}
        </h1>
      )}

      {/* Metadata Row */}
      <div className="mt-3 flex flex-wrap items-center gap-x-2 gap-y-1 text-[14px] text-fg-muted tabular-nums">
        <span>{metaParts.join(" · ")}</span>
        {item.communityRating != null && item.communityRating > 0 && (
          <span className="inline-flex items-center gap-1 font-semibold text-fg">
            <StarFillIcon size={13} className="text-warning" />
            <span>{item.communityRating.toFixed(1)}</span>
          </span>
        )}
      </div>

      {/* Multi-Source Rating Strip (§6.1) */}
      <RatingStrip item={item} className="mt-2.5" />

      {/* Expandable Overview (ResizeObserver overflow detection) */}
      {item.overview && (
        <div className="mt-3">
          <p
            ref={attachOverviewRef ? overviewRef : undefined}
            className={`text-[14px] leading-[22px] text-fg-muted ${
              overviewExpanded ? "" : "line-clamp-2"
            }`}
          >
            {item.overview}
          </p>
          {(overviewOverflows || overviewExpanded) && (
            <button
              type="button"
              onClick={() => setOverviewExpanded((v) => !v)}
              className="mt-1 cursor-pointer text-[12px] font-medium text-accent hover:underline"
            >
              {overviewExpanded
                ? t.detail.overviewCollapse
                : t.detail.overviewExpand}
            </button>
          )}
        </div>
      )}
    </div>
  );

  return (
    <div className="relative pb-14">
      {/* Floating Transparent / Sticky Topbar */}
      <div
        className={`sticky top-0 z-30 flex h-[52px] items-center justify-between px-4 transition-colors duration-[180ms] ${
          passedHero
            ? "border-b border-line bg-surface"
            : "bg-transparent"
        }`}
      >
        <div className="flex min-w-0 items-center gap-3">
          <IconButton
            label={t.common.back}
            size="md"
            variant={passedHero ? "ghost" : "glass"}
            onClick={onBack}
          >
            <ChevronLeftIcon size={18} />
          </IconButton>
          <span
            className={`truncate text-[16px] font-semibold text-fg transition-opacity duration-[180ms] ${
              passedHero ? "opacity-100" : "pointer-events-none opacity-0"
            }`}
          >
            {item.name}
          </span>
        </div>

        <IconButton
          label={t.common.more}
          size="md"
          variant={passedHero ? "ghost" : "glass"}
          onClick={(e) => setMoreMenuAnchor(e.currentTarget.getBoundingClientRect())}
        >
          <MoreHorizontalIcon size={18} />
        </IconButton>
      </div>

      {/* Hero Section (pulled up behind sticky transparent 52px topbar) */}
      <div className="-mt-[52px] relative">
        <div
          className="relative w-full overflow-hidden"
          style={{ height: "clamp(300px, 43cqw, 520px)" }}
        >
          {/* L1 Backdrop Image (respects interface.heroArtworkMode) */}
          {heroImageUrl ? (
            <img
              src={heroImageUrl}
              alt=""
              className={`h-full w-full object-cover object-[center_25%] ${
                isPosterHeroBlur ? "scale-110 blur-[24px] saturate-125" : ""
              }`}
            />
          ) : (
            <div className="h-full w-full bg-group" />
          )}

          {/* L2 Vertical page gradient */}
          <div
            className="pointer-events-none absolute inset-0"
            style={{
              background:
                "linear-gradient(to top, var(--page) 0%, color-mix(in srgb, var(--page) 88%, transparent) 22%, color-mix(in srgb, var(--page) 40%, transparent) 55%, transparent 82%)",
            }}
          />

          {/* L3 Adaptive left veil */}
          <div
            className="pointer-events-none absolute inset-0"
            style={{
              background: `linear-gradient(to right, color-mix(in srgb, var(--page) ${Math.round(
                veil * 100,
              )}%, transparent) 0%, transparent 62%)`,
            }}
          />

          {/* L4 Ambient dynamic color glow */}
          <div
            className="pointer-events-none absolute inset-0"
            style={{
              background: `radial-gradient(ellipse 70% 80% at 18% 85%, rgb(${palette.ambient.join(
                " ",
              )} / ${palette.isFallback ? 0.1 : 0.22}), transparent 70%)`,
            }}
          />

          {/* L5 Text content on wide layout (>= 660px) */}
          <div className="rex-page-pad absolute inset-x-0 bottom-0 hidden pb-6 @min-[660px]/main:block">
            {renderHeroTextBlock(true)}
          </div>
        </div>

        {/* Hero bottom ambient bleed */}
        <div
          className="pointer-events-none absolute inset-x-0 top-full h-[120px]"
          style={{
            background: `radial-gradient(ellipse 60% 100% at 18% 0%, rgb(${palette.ambient.join(
              " ",
            )} / ${palette.isFallback ? 0.08 : 0.16}), transparent 70%)`,
          }}
        />
      </div>

      {/* Sentinel marking end of Hero */}
      <div ref={heroEndSentinelRef} className="h-px w-full" />

      {/* Narrow layout (< 660px): Hero text below image */}
      <div className="rex-page-pad pt-3 @min-[660px]/main:hidden">
        {renderHeroTextBlock(false)}
      </div>

      {/* Action Row & Source Section */}
      <div className="rex-page-pad relative z-10 mt-5 space-y-4">
        {/* Action Row */}
        <div className="flex flex-wrap items-center gap-3">
          {/* Split Primary Play Button */}
          <div className="inline-flex items-stretch overflow-hidden rounded-control bg-accent text-on-accent shadow-sm">
            <button
              ref={playBtnRef}
              type="button"
              disabled={playState === "preparing" || playState === "preparingSlow"}
              title={
                hasResume
                  ? fmt(t.detail.resumeAt, {
                      time: formatClockTime(
                        ticksToSeconds(targetUd?.playbackPositionTicks),
                      ),
                    })
                  : undefined
              }
              onClick={() => {
                if (isBindRequired) {
                  setBindDialogOpen(true);
                } else {
                  void triggerPlay(targetPlayItem);
                }
              }}
              className="relative flex h-10 min-w-[156px] cursor-pointer items-center justify-center gap-2 px-5 text-[14px] font-semibold transition-all hover:brightness-105 active:brightness-95 disabled:cursor-wait disabled:opacity-80"
            >
              {playState === "preparing" || playState === "preparingSlow" ? (
                <SpinnerIcon size={16} />
              ) : playState === "failed" ? (
                <RefreshIcon size={16} />
              ) : isBindRequired ? (
                <FolderNetworkIcon size={16} />
              ) : (
                <PlayFillIcon size={16} />
              )}
              <span className="tabular-nums">{primaryBtnLabel}</span>

              {/* Embedded 2px resume bar */}
              {hasResume && resumePct > 0 && !isBindRequired && (
                <span
                  className="pointer-events-none absolute inset-x-0 bottom-0 h-[2px]"
                  style={{ backgroundColor: "rgb(255 255 255 / 0.25)" }}
                >
                  <span
                    className="block h-full bg-on-accent transition-[width] duration-[400ms]"
                    style={{ width: `${resumePct}%` }}
                  />
                </span>
              )}
            </button>

            {hasSplitDropdown && (
              <button
                type="button"
                aria-label={t.common.more}
                onClick={(e) =>
                  setSplitMenuAnchor(e.currentTarget.getBoundingClientRect())
                }
                className="flex w-8 cursor-pointer items-center justify-center border-l border-on-accent/25 hover:brightness-105"
              >
                <ChevronDownIcon size={15} />
              </button>
            )}
          </div>

          {/* Watchlist IconButton */}
          <IconButton
            ref={watchlistBtnRef}
            label={
              item.userData?.isWatchlisted
                ? t.detail.watchlistRemove
                : t.detail.watchlistAdd
            }
            size="lg"
            variant="surface"
            active={Boolean(item.userData?.isWatchlisted)}
            onClick={handleToggleWatchlistClick}
          >
            {item.userData?.isWatchlisted ? (
              <BookmarkFillIcon size={18} />
            ) : (
              <BookmarkIcon size={18} />
            )}
          </IconButton>

          {/* Favorite IconButton */}
          <IconButton
            label={
              item.userData?.isFavorite
                ? t.detail.favoriteRemove
                : t.detail.favoriteAdd
            }
            size="lg"
            variant="surface"
            onClick={handleToggleFavoriteClick}
          >
            {item.userData?.isFavorite ? (
              <HeartFillIcon
                size={18}
                className={`text-danger ${heartPulse ? "rex-heart-pulse" : ""}`}
              />
            ) : (
              <HeartIcon size={18} />
            )}
          </IconButton>

          {/* Played IconButton */}
          <IconButton
            label={
              item.userData?.played
                ? t.detail.markUnplayed
                : `${t.detail.markPlayed} (${t.detail.markPlayedHint})`
            }
            size="lg"
            variant="surface"
            onClick={handleTogglePlayedClick}
          >
            {item.userData?.played ? (
              <CheckCircleFillIcon size={18} className="text-success" />
            ) : (
              <CheckCircleIcon size={18} />
            )}
          </IconButton>

          {/* Subscribe IconButton (Series / Trackable media) */}
          {isSeries && (
            <IconButton
              label={
                existingSubscription
                  ? t.detailExtra.unsubscribe
                  : t.detailExtra.subscribe
              }
              size="lg"
              variant="surface"
              active={Boolean(existingSubscription)}
              disabled={subBusy}
              onClick={() => void handleToggleSubscription()}
            >
              <RssIcon size={18} />
            </IconButton>
          )}

          {/* Episode Reminder IconButton (Series with ongoing/upcoming episodes) */}
          {hasUnairedOrOngoing && (
            <IconButton
              label={t.detailExtra.reminder}
              size="lg"
              variant="surface"
              active={Boolean(existingReminder)}
              onClick={(e) =>
                setReminderAnchor(e.currentTarget.getBoundingClientRect())
              }
            >
              {existingReminder ? (
                <BellFillIcon size={18} />
              ) : (
                <BellIcon size={18} />
              )}
            </IconButton>
          )}

          {playErrorMsg && (
            <p role="alert" className="basis-full text-[14px] font-medium text-danger">
              {playErrorMsg}
            </p>
          )}
        </div>

        {/* Share Linked 2-second Success Feedback Card */}
        {shareLinkedBanner ? (
          <div className="flex max-w-[640px] items-center gap-3 rounded-card border border-success/35 bg-success-soft px-4 py-3.5 text-success">
            <CheckCircleFillIcon size={20} className="shrink-0" />
            <div>
              <div className="text-[14px] font-semibold">
                {t.detail.shareLinked.title}
              </div>
              <div className="text-[12px] text-fg-muted">
                {shareLinkedBanner}
              </div>
            </div>
          </div>
        ) : effectiveShareMissing ? (
          /* shareMissing Guide Card (§4.5) */
          <div
            ref={shareGuideRef}
            className={`max-w-[640px] rounded-card border border-warning/35 bg-warning-soft p-4 ${
              guidePulse ? "rex-warning-pulse" : ""
            }`}
          >
            <div className="flex items-start gap-3">
              <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-control bg-warning/15 text-warning">
                <AlertTriangleIcon size={18} />
              </div>
              <div className="min-w-0 flex-1 space-y-2.5">
                <div>
                  <div className="text-[14px] font-semibold text-fg">
                    {t.detail.shareMissing.title}
                  </div>
                  <p className="mt-0.5 text-[14px] text-fg-muted">
                    {fmt(t.detail.shareMissing.desc, {
                      share: `\\\\${effectiveShareMissing.host}\\${effectiveShareMissing.share}`,
                    })}
                  </p>
                </div>

                {effectiveShareMissing.smbUrl && (
                  <div className="flex items-center justify-between gap-2 rounded-control bg-surface/65 px-3 py-1.5">
                    <code className="font-mono-code truncate text-[12px] text-fg">
                      {effectiveShareMissing.smbUrl}
                    </code>
                    <IconButton
                      label={t.detail.shareMissing.copyPath}
                      size="sm"
                      onClick={() => {
                        void navigator.clipboard?.writeText(
                          effectiveShareMissing.smbUrl ?? "",
                        );
                        pushToast({ message: t.common.copied, tone: "info" });
                      }}
                    >
                      <CopyIcon size={13} />
                    </IconButton>
                  </div>
                )}

                <div className="flex flex-wrap items-center gap-2 pt-0.5">
                  <Button
                    variant="primary"
                    size="sm"
                    onClick={() => setBindDialogOpen(true)}
                  >
                    {t.detail.shareMissing.bind}
                  </Button>
                  {playableAlternate && (
                    <Button
                      variant="secondary"
                      size="sm"
                      onClick={() => selectSource(playableAlternate.id)}
                    >
                      {fmt(t.detail.shareMissing.useOther, {
                        count: alternateSources.length,
                      })}
                    </Button>
                  )}
                </div>
              </div>
            </div>
          </div>
        ) : activeSource ? (
          /* Normal SourceCard (§4.4) */
          <div className="max-w-[640px] space-y-2">
            <div className="rex-card flex items-start justify-between gap-3 px-4 py-3">
              <div className="flex min-w-0 items-start gap-3">
                <SourceMonogram
                  kind={classifyDriveKind(
                    activeSource.originDrive,
                    activeSource.isSmb,
                  )}
                  size="md"
                />
                <div className="min-w-0">
                  <div
                    title={
                      [
                        activeSource.originDirectory,
                        activeSource.originFileName ?? activeSource.name,
                      ]
                        .filter(Boolean)
                        .join("/") || undefined
                    }
                    className="truncate text-[14px] font-semibold text-fg"
                  >
                    {getDriveDisplayName(
                      activeSource.originDrive,
                      activeSource.isSmb,
                      locale,
                    )}
                    {" · "}
                    {middleTruncateFileName(
                      activeSource.originFileName ??
                        activeSource.name ??
                        activeSource.id,
                      38,
                    )}
                  </div>
                  <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
                    {deriveSourceBadges(activeSource).map((b, idx) => (
                      <SpecBadge key={`${b.label}-${idx}`} accent={b.accent}>
                        {b.label}
                      </SpecBadge>
                    ))}
                    <SpecBadge
                      tone={activeSource.isSmb ? "success" : "accent"}
                    >
                      {activeSource.isSmb
                        ? fmt(t.detail.source.smbLinked, {
                            name: smbShares[0]?.name ?? "SMB",
                          })
                        : t.detail.source.directLink}
                    </SpecBadge>
                  </div>
                </div>
              </div>

              {mediaSources.length > 1 && (
                <Button
                  variant="ghost"
                  size="sm"
                  rightIcon={<ChevronDownIcon size={13} />}
                  onClick={(e) =>
                    setSourcePickerAnchor(
                      e.currentTarget.getBoundingClientRect(),
                    )
                  }
                >
                  {fmt(t.detail.source.switchCount, {
                    count: mediaSources.length,
                  })}
                </Button>
              )}
            </div>

            {/* Collapsible Media Info panel */}
            {activeSource.mediaStreams.length > 0 && (
              <div>
                <button
                  type="button"
                  onClick={() => setMediaInfoOpen((v) => !v)}
                  className="inline-flex cursor-pointer items-center gap-1 text-[12px] font-medium text-fg-subtle hover:text-fg"
                >
                  <ChevronRightIcon
                    size={13}
                    className={`transition-transform duration-[140ms] ${
                      mediaInfoOpen ? "rotate-90" : ""
                    }`}
                  />
                  <span>{t.detail.mediaInfo.title}</span>
                </button>
                {mediaInfoOpen && (
                  <div className="mt-2 grid grid-cols-1 gap-3 rounded-card border border-line bg-surface p-3.5 text-[12px] sm:grid-cols-3">
                    {(["Video", "Audio", "Subtitle"] as const).map((kind) => {
                      const streams = activeSource.mediaStreams.filter(
                        (s) => s.kind?.toLowerCase() === kind.toLowerCase(),
                      );
                      if (streams.length === 0) return null;
                      const label =
                        kind === "Video"
                          ? t.detail.mediaInfo.video
                          : kind === "Audio"
                            ? t.detail.mediaInfo.audio
                            : t.detail.mediaInfo.subtitle;
                      return (
                        <div key={kind} className="space-y-1">
                          <div className="font-semibold text-fg">{label}</div>
                          {streams.slice(0, 4).map((st, i) => (
                            <div
                              key={st.index ?? i}
                              className="truncate text-fg-muted tabular-nums"
                            >
                              {st.displayTitle ||
                                [st.codec?.toUpperCase(), st.language]
                                  .filter(Boolean)
                                  .join(" · ")}
                            </div>
                          ))}
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            )}
          </div>
        ) : null}

        {/* Series Seasons & Episodes (§4.7) */}
        {isSeries && (
          <section className="pt-4">
            <div className="mb-3 flex items-center justify-between gap-3">
              <h2 className="text-[20px] font-semibold text-fg">
                {t.detail.episodes}
              </h2>
              {episodes.length > 0 && (
                <span className="text-[12px] text-fg-subtle tabular-nums">
                  {fmt(t.detail.episodesSummary, {
                    count: episodes.length,
                    played: playedEpCount,
                  })}
                </span>
              )}
            </div>

            {/* Season Tabs */}
            {sortedSeasons.length > 0 && (
              <div
                role="tablist"
                className="rex-rail-scroll mb-4 flex gap-2 overflow-x-auto pb-1"
              >
                {sortedSeasons.map((season) => {
                  const active = season.id === selectedSeasonId;
                  const isSpecials = season.indexNumber === 0;
                  const hasNextUp = nextUpEpisode?.seasonId === season.id;
                  const label = isSpecials
                    ? t.detail.specials
                    : season.indexNumber != null
                      ? fmt(t.detail.season, { n: season.indexNumber })
                      : season.name;

                  return (
                    <button
                      key={season.id}
                      type="button"
                      role="tab"
                      aria-selected={active}
                      onClick={() => {
                        setSelectedSeasonId(season.id);
                        try {
                          window.localStorage.setItem(
                            seasonPrefKey(catalogId, itemId),
                            season.id,
                          );
                        } catch {
                          // ignore
                        }
                      }}
                      className={`inline-flex h-8 shrink-0 cursor-pointer items-center gap-1.5 rounded-full px-3.5 text-[14px] font-medium transition-colors ${
                        active
                          ? "bg-accent-soft text-accent"
                          : "text-fg-muted hover:bg-group hover:text-fg"
                      }`}
                    >
                      <span>{label}</span>
                      {hasNextUp && (
                        <span className="h-1.5 w-1.5 rounded-full bg-accent" />
                      )}
                    </button>
                  );
                })}
              </div>
            )}

            {/* Episode Rows */}
            {episodesPending && episodes.length === 0 ? (
              <div className="space-y-3">
                {Array.from({ length: 4 }).map((_, i) => (
                  <Skeleton key={i} className="h-[110px] w-full rounded-card" />
                ))}
              </div>
            ) : episodesError ? (
              <EmptyState
                title={t.detail.error.load}
                actions={
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => void refetchEpisodes()}
                  >
                    {t.common.retry}
                  </Button>
                }
              />
            ) : episodes.length === 0 ? (
              <div className="py-8 text-center text-[14px] text-fg-muted">
                {t.detail.seasonEmpty}
              </div>
            ) : (
              <div className="space-y-1">
                {episodes.map((ep) => {
                  const unaired = isUnaired(ep.premiereDate);
                  const epUd = ep.userData;
                  const epPlayed = Boolean(epUd?.played);
                  const epPos = parseBigIntSafe(epUd?.playbackPositionTicks);
                  const epPct = computeProgressPercent(
                    epUd?.playbackPositionTicks,
                    ep.runTimeTicks,
                    epUd?.playedPercentage,
                  );
                  const epInProgress = !epPlayed && epPos > 0n;
                  const isUpNext = nextUpEpisode?.id === ep.id;
                  const isBusy = loadingEpisodeId === ep.id;

                  const epNumLabel =
                    ep.indexNumber != null &&
                    ep.indexNumberEnd != null &&
                    ep.indexNumberEnd > ep.indexNumber
                      ? fmt(t.detail.episodeRange, {
                          a: ep.indexNumber,
                          b: ep.indexNumberEnd,
                        })
                      : ep.indexNumber != null
                        ? fmt(t.detail.episodeNumber, { n: ep.indexNumber })
                        : "";

                  const epMeta = [
                    epNumLabel,
                    formatDuration(ep.runTimeTicks, locale),
                    unaired && ep.premiereDate
                      ? fmt(t.detail.airsOn, {
                          date: formatShortDate(ep.premiereDate, locale),
                        })
                      : formatShortDate(ep.premiereDate, locale),
                  ]
                    .filter(Boolean)
                    .join(" · ");

                  return (
                    <div
                      key={ep.id}
                      role={unaired ? undefined : "button"}
                      tabIndex={unaired ? -1 : 0}
                      aria-busy={isBusy}
                      onClick={() => {
                        if (!unaired) void triggerPlay(ep);
                      }}
                      onKeyDown={(e) => {
                        if (!unaired && (e.key === "Enter" || e.key === " ")) {
                          e.preventDefault();
                          void triggerPlay(ep);
                        }
                      }}
                      className={`group grid grid-cols-[128px_1fr_auto] items-center gap-4 rounded-card p-2 transition-colors @min-[660px]/main:grid-cols-[176px_1fr_auto] ${
                        unaired
                          ? "cursor-default opacity-55"
                          : "cursor-pointer hover:bg-group/60"
                      }`}
                    >
                      {/* 16:9 Still */}
                      <div className="relative aspect-video w-full overflow-hidden rounded-control border border-line bg-group">
                        <RexImage
                          src={ep.images.primaryUrl ?? ep.images.backdropUrl ?? item.images.backdropUrl}
                          alt={ep.name}
                          fallbackTitle={epNumLabel || ep.name}
                          fallbackMode="backdrop"
                          className="object-cover"
                        />

                        {!unaired && (
                          <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
                            {isBusy ? (
                              <div className="rex-glass flex h-9 w-9 items-center justify-center rounded-full text-fg">
                                <SpinnerIcon size={16} />
                              </div>
                            ) : (
                              <div className="rex-glass flex h-9 w-9 items-center justify-center rounded-full text-fg opacity-0 transition-opacity duration-[140ms] group-hover:opacity-100">
                                <PlayFillIcon size={15} className="ml-0.5" />
                              </div>
                            )}
                          </div>
                        )}

                        {epPlayed && (
                          <span className="absolute right-1.5 top-1.5 flex h-[18px] w-[18px] items-center justify-center rounded-full bg-accent text-on-accent">
                            <CheckIcon size={11} strokeWidth={2.5} />
                          </span>
                        )}

                        {epInProgress && epPct > 0 && (
                          <div className="pointer-events-none absolute inset-x-0 bottom-0">
                            <ProgressBar
                              percent={epPct}
                              height={3}
                              onMedia
                              className="rounded-none"
                            />
                          </div>
                        )}
                      </div>

                      {/* Metadata */}
                      <div className="min-w-0 space-y-1">
                        <div className="flex flex-wrap items-center gap-2 text-[12px] text-fg-muted tabular-nums">
                          {epPlayed && (
                            <CheckIcon
                              size={12}
                              className="shrink-0 text-success"
                            />
                          )}
                          <span>{epMeta}</span>
                          {epInProgress && (
                            <SpecBadge accent>
                              {t.detail.nowWatching}
                              {epPct === 0 && ` · ${formatClockTime(ticksToSeconds(epUd?.playbackPositionTicks))}`}
                            </SpecBadge>
                          )}
                          {!epInProgress && isUpNext && (
                            <SpecBadge accent>{t.detail.upNext}</SpecBadge>
                          )}
                        </div>
                        <div className="truncate text-[14px] font-semibold text-fg">
                          {ep.name}
                        </div>
                        {ep.overview && (
                          <p className="line-clamp-2 text-[12px] leading-[18px] text-fg-muted">
                            {ep.overview}
                          </p>
                        )}
                      </div>

                      {/* Quick played toggle */}
                      <div
                        className="opacity-0 transition-opacity group-hover:opacity-100 group-focus-within:opacity-100"
                        onClick={(e) => e.stopPropagation()}
                      >
                        <IconButton
                          label={
                            epPlayed
                              ? t.detail.markUnplayed
                              : t.detail.markPlayed
                          }
                          size="sm"
                          onClick={() =>
                            togglePlayed.mutate({
                              catalogId,
                              itemId: ep.id,
                              played: !epPlayed,
                            })
                          }
                        >
                          {epPlayed ? (
                            <CheckCircleFillIcon
                              size={16}
                              className="text-success"
                            />
                          ) : (
                            <CheckCircleIcon size={16} />
                          )}
                        </IconButton>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </section>
        )}
      </div>

      {/* Cast & Crew Rail (§6.1) */}
      {item.people.length > 0 && (
        <CastRail
          people={item.people}
          catalogId={catalogId}
          getScrollTop={getScrollTop}
        />
      )}

      {/* Trailers & Extras Rail (§6.1) */}
      {derivedTrailers.length > 0 && (
        <TrailerRail
          trailers={derivedTrailers}
          fallbackBackdropUrl={item.images.backdropUrl ?? item.images.primaryUrl}
        />
      )}

      {/* Similar Titles Rail (§6.1 / P4-B9 graceful hide when empty) */}
      {similarItems.length > 0 && (
        <div data-testid="similar-titles-rail" className="mt-8">
          <Rail title={t.detailExtra.similarTitles} arrowTopOffset={108}>
            {similarItems.map((sim) => (
              <PosterCard
                key={sim.id}
                item={sim}
                width={142}
                onOpen={(target) =>
                  push(
                    {
                      name: "detail",
                      catalogId: target.catalogId || catalogId,
                      itemId: target.id,
                      seedItem: target,
                    },
                    {
                      scrollTop: getScrollTop?.() ?? 0,
                      focusKey: `item:${target.id}`,
                    },
                  )
                }
              />
            ))}
          </Rail>
        </div>
      )}

      {/* Episode Reminder Popover */}
      <ReminderPopover
        open={Boolean(reminderAnchor)}
        onClose={() => setReminderAnchor(null)}
        anchorRect={reminderAnchor}
        item={item}
        catalogId={catalogId}
        existingSubscription={existingSubscription}
        existingReminder={existingReminder}
        nextEpisode={nextUpEpisode}
      />

      {/* Menus & Popovers */}
      <FloatingMenu
        open={Boolean(splitMenuAnchor)}
        onClose={() => setSplitMenuAnchor(null)}
        anchorRect={splitMenuAnchor}
        items={[
          ...(hasResume
            ? [
                {
                  id: "fromStart",
                  label: t.detail.playFromStart,
                  icon: <PlayFillIcon size={14} />,
                  onSelect: () =>
                    void triggerPlay(targetPlayItem, { fromStart: true }),
                },
              ]
            : []),
          ...(mediaSources.length > 1
            ? [
                {
                  id: "chooseSource",
                  label: t.detail.chooseSource,
                  onSelect: () => setSourcePickerAnchor(splitMenuAnchor),
                },
              ]
            : []),
        ]}
      />

      <FloatingMenu
        open={Boolean(moreMenuAnchor)}
        onClose={() => setMoreMenuAnchor(null)}
        anchorRect={moreMenuAnchor}
        align="right"
        items={[
          {
            id: "playFromStart",
            label: t.detail.playFromStart,
            icon: <PlayFillIcon size={14} />,
            onSelect: () =>
              void triggerPlay(targetPlayItem, { fromStart: true }),
          },
          {
            id: "copyTitle",
            label: t.detail.copyTitle,
            icon: <CopyIcon size={14} />,
            onSelect: () => {
              void navigator.clipboard?.writeText(item.name);
              pushToast({ message: t.common.copied, tone: "info" });
            },
          },
        ]}
      />

      <FloatingMenu
        open={Boolean(sourcePickerAnchor)}
        onClose={() => setSourcePickerAnchor(null)}
        anchorRect={sourcePickerAnchor}
        minWidth={360}
        align="right"
        items={sourcePickerItems}
      />

      {/* SMB Bind Dialog triggered from shareMissing */}
      <SmbShareDialog
        open={bindDialogOpen}
        mode="bind"
        bindPrefill={effectiveShareMissing}
        focusField="user"
        onClose={() => setBindDialogOpen(false)}
        onSaved={(saved) => {
          setShareMissingPrefill(null);
          setPlayState("idle");
          setShareLinkedBanner(saved.name);
          window.setTimeout(() => {
            setShareLinkedBanner(null);
            playBtnRef.current?.focus();
          }, 2000);
        }}
      />

      {/* Confirm mark entire series played */}
      <Dialog
        open={confirmSeriesPlayed}
        onClose={() => setConfirmSeriesPlayed(false)}
        width={420}
        title={t.detail.markPlayed}
        footer={
          <>
            <div />
            <div className="flex items-center gap-2">
              <Button
                variant="ghost"
                size="sm"
                onClick={() => setConfirmSeriesPlayed(false)}
              >
                {t.common.cancel}
              </Button>
              <Button
                variant="primary"
                size="sm"
                onClick={() => {
                  setConfirmSeriesPlayed(false);
                  togglePlayed.mutate({
                    catalogId,
                    itemId: item.id,
                    played: true,
                  });
                }}
              >
                {t.detail.markPlayed}
              </Button>
            </div>
          </>
        }
      >
        <p className="text-[14px] text-fg-muted">
          {fmt(t.detail.markSeriesPlayedConfirm, {
            count: episodes.length || item.childCount || 0,
          })}
        </p>
      </Dialog>

      {/* Watchlist Ticket Micro-Interaction */}
      {ticketState && (
        <WatchlistTicket
          key={ticketState.key}
          item={item}
          anchorRect={ticketState.rect}
          ambientRgb={palette.ambient}
          onDone={() => setTicketState(null)}
        />
      )}
    </div>
  );
}
