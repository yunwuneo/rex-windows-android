import { useState } from "react";
import { ClockIcon, RefreshIcon } from "@/design-system/icons";
import {
  EmptyFilmIllustration,
  ErrorStateIllustration,
} from "@/design-system/illustrations";
import { ProgressThumbCard } from "@/components/media/ProgressThumbCard";
import { OnboardingCard } from "@/components/watch/OnboardingCard";
import {
  Button,
  EmptyState,
  IconButton,
  Skeleton,
} from "@/components/ui/Primitives";
import {
  useDrivembyNextUp,
  useDrivembyResume,
  useHideFromResume,
  usePrimaryCatalog,
  useTogglePlayed,
} from "@/data/hooks";
import { dictionaries } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { zeroTicks } from "@/lib/format";
import { playbackStartItem } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import { useToastStore } from "@/stores/toastStore";
import type { ItemDto } from "@/types/phase1";

export function WatchingPage({
  onConnectDrivemby,
  getScrollTop,
}: {
  onConnectDrivemby: () => void;
  getScrollTop: () => number;
}) {
  const locale = useAppStore((s) => s.locale);
  const setActivePlayback = useAppStore((s) => s.setActivePlayback);
  const t = dictionaries[locale];
  const push = useNavStore((s) => s.push);
  const navigateRoot = useNavStore((s) => s.navigateRoot);
  const pushToast = useToastStore((s) => s.push);

  const { catalog, isLoading: catalogLoading } = usePrimaryCatalog();
  const catalogId = catalog?.authState === "ok" ? catalog.id : undefined;

  const {
    data: resumeData,
    isPending: resumePending,
    isFetching: resumeFetching,
    isError: resumeError,
    error: resumeErrObj,
    refetch: refetchResume,
  } = useDrivembyResume(catalogId, 48);

  const {
    data: nextUpData,
    isPending: nextUpPending,
    isFetching: nextUpFetching,
    refetch: refetchNextUp,
  } = useDrivembyNextUp(catalogId, undefined, 24);

  const hideFromResume = useHideFromResume();
  const togglePlayed = useTogglePlayed();
  const [busyItemId, setBusyItemId] = useState<string | null>(null);

  if (!catalogLoading && !catalogId) {
    return (
      <div className="rex-page-pad py-6">
        <OnboardingCard compact onConnectDrivemby={onConnectDrivemby} />
      </div>
    );
  }

  const resumeItems = resumeData?.items ?? [];
  const resumeIds = new Set(resumeItems.map((i) => i.id));
  const nextUpItems = (nextUpData?.items ?? []).filter(
    (i) => !resumeIds.has(i.id),
  );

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
      { scrollTop: getScrollTop(), focusKey: `resume:${item.id}` },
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

  const handleHide = (item: ItemDto) => {
    hideFromResume.mutate(
      { catalogId: item.catalogId, itemId: item.id, hide: true },
      {
        onSuccess: () => {
          pushToast({
            message: t.watch.toast.hidden,
            tone: "info",
            actionLabel: t.common.undo,
            onAction: () => {
              hideFromResume.mutate({
                catalogId: item.catalogId,
                itemId: item.id,
                hide: false,
              });
            },
          });
        },
        onError: () => {
          pushToast({ message: t.watch.toast.syncFailed, tone: "danger" });
        },
      },
    );
  };

  const handleMarkPlayed = (item: ItemDto) => {
    togglePlayed.mutate(
      { catalogId: item.catalogId, itemId: item.id, played: true },
      {
        onSuccess: () => {
          pushToast({ message: t.watch.toast.markedPlayed, tone: "info" });
        },
        onError: () => {
          pushToast({ message: t.watch.toast.syncFailed, tone: "danger" });
        },
      },
    );
  };

  const isLoading = (resumePending && !resumeData) || (nextUpPending && !nextUpData);
  const isEmpty = !isLoading && resumeItems.length === 0 && nextUpItems.length === 0;

  return (
    <div className="rex-page-pad space-y-8 py-6">
      {/* Header Row */}
      <div className="flex items-center justify-between gap-3">
        <h1 className="text-[28px] font-bold leading-[34px] text-fg">
          {t.watch.watching.title}
        </h1>
        <div className="flex items-center gap-2">
          <Button
            variant="ghost"
            size="sm"
            leftIcon={<ClockIcon size={15} />}
            onClick={() =>
              push(
                { name: "history", catalogId },
                { scrollTop: getScrollTop() },
              )
            }
          >
            {t.watch.watching.history}
          </Button>
          <IconButton
            label={t.common.refresh}
            size="md"
            onClick={() => {
              void refetchResume();
              void refetchNextUp();
            }}
          >
            <RefreshIcon
              size={16}
              className={
                resumeFetching || nextUpFetching
                  ? "animate-spin text-accent"
                  : ""
              }
            />
          </IconButton>
        </div>
      </div>

      {isLoading ? (
        <div className="space-y-6">
          <div
            className="grid gap-4"
            style={{
              gridTemplateColumns: "repeat(auto-fill, minmax(240px, 1fr))",
            }}
          >
            {Array.from({ length: 4 }).map((_, i) => (
              <div key={i} className="space-y-2">
                <Skeleton className="aspect-video w-full rounded-card" />
                <Skeleton className="h-4 w-2/3" />
                <Skeleton className="h-3 w-1/2" />
              </div>
            ))}
          </div>
        </div>
      ) : resumeError && resumeItems.length === 0 ? (
        <EmptyState
          illustration={<ErrorStateIllustration />}
          title={t.home.sectionError}
          description={getLocalizedErrorMessage(parseAppError(resumeErrObj), locale)}
          actions={
            <Button variant="primary" onClick={() => void refetchResume()}>
              {t.common.retry}
            </Button>
          }
        />
      ) : isEmpty ? (
        <EmptyState
          illustration={<EmptyFilmIllustration />}
          title={t.watch.empty.watching.title}
          description={t.watch.empty.watching.desc}
          actions={
            <Button
              variant="primary"
              onClick={() => navigateRoot("libraries")}
            >
              {t.watch.empty.watching.cta}
            </Button>
          }
        />
      ) : (
        <>
          {/* Section 1: Continue Watching */}
          {resumeItems.length > 0 && (
            <section className="space-y-3">
              <h2 className="text-[20px] font-semibold text-fg">
                {t.watch.watching.continue}
              </h2>
              <div
                className="grid gap-4"
                style={{
                  gridTemplateColumns: "repeat(auto-fill, minmax(240px, 1fr))",
                }}
              >
                {resumeItems.map((item) => (
                  <ProgressThumbCard
                    key={item.id}
                    item={item}
                    variant="resume"
                    busy={busyItemId === item.id}
                    onPlay={(it, fromStart) => void handlePlay(it, fromStart)}
                    onOpenDetail={handleOpenDetail}
                    onMarkPlayed={handleMarkPlayed}
                    onHideFromResume={handleHide}
                  />
                ))}
              </div>
            </section>
          )}

          {/* Section 2: Up Next */}
          {nextUpItems.length > 0 && (
            <section className="space-y-3">
              <h2 className="text-[20px] font-semibold text-fg">
                {t.watch.watching.nextUp}
              </h2>
              <div
                className="grid gap-4"
                style={{
                  gridTemplateColumns: "repeat(auto-fill, minmax(240px, 1fr))",
                }}
              >
                {nextUpItems.map((item) => (
                  <ProgressThumbCard
                    key={item.seriesId ?? item.id}
                    item={item}
                    variant="nextUp"
                    busy={busyItemId === item.id}
                    onPlay={(it, fromStart) => void handlePlay(it, fromStart)}
                    onOpenDetail={handleOpenDetail}
                    onMarkPlayed={handleMarkPlayed}
                  />
                ))}
              </div>
            </section>
          )}
        </>
      )}
    </div>
  );
}
