import { useMemo, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  BellFillIcon,
  BellIcon,
  RefreshIcon,
  RssIcon,
  SettingsIcon,
  TrashIcon,
} from "@/design-system/icons";
import { RexImage } from "@/components/media/RexImage";
import {
  Button,
  EmptyState,
  IconButton,
  InlineBanner,
  SearchField,
  Skeleton,
  SpecBadge,
  StatusPill,
} from "@/components/ui/Primitives";
import { SegmentedControl } from "@/components/ui/SegmentedControl";
import { useSubscriptions } from "@/data/hooks";
import { qk } from "@/data/keys";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { formatShortDate, formatShortTime } from "@/lib/format";
import {
  openSettingsWindow,
  subscriptionDelete,
  subscriptionUpsert,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { useNavStore } from "@/stores/navStore";
import { useToastStore } from "@/stores/toastStore";
import type { SubscriptionDto, SubscriptionStatus } from "@/types/phase4";

type SubFilter = "all" | SubscriptionStatus;

export interface SubscriptionPageProps {
  getScrollTop?: () => number;
}

/**
 * Subscription Management Page (Phase 4 UI/UX Spec §7.2).
 * Displays self-hosted service status card (guided to Settings `self-hosted-subscriptions`),
 * status filter, search, notification toggles, and 4s undoable unsubscribe.
 */
export function SubscriptionPage({ getScrollTop }: SubscriptionPageProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const subT = t.watchExtra.subscription;
  const push = useNavStore((s) => s.push);
  const navigateRoot = useNavStore((s) => s.navigateRoot);
  const pushToast = useToastStore((s) => s.push);
  const qc = useQueryClient();

  const activeEnv = useEnvironmentStore((s) => s.getActiveEnvironment());
  const selfHostedConfigured = useEnvironmentStore(
    (s) => s.selfHostedSubConfigured,
  );

  const {
    data: subscriptions = [],
    isPending,
    isFetching,
    dataUpdatedAt,
    refetch,
  } = useSubscriptions(activeEnv.id);

  const [filter, setFilter] = useState<SubFilter>("all");
  const [search, setSearch] = useState("");
  const [bannerDismissed, setBannerDismissed] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return subscriptions.filter((s) => {
      if (filter !== "all" && s.status !== filter) return false;
      if (q && !s.title.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [subscriptions, filter, search]);

  const handleToggleNotify = async (sub: SubscriptionDto) => {
    setBusyId(sub.id);
    try {
      await subscriptionUpsert({
        id: sub.id,
        environmentId: sub.environmentId,
        sourceKind: sub.sourceKind,
        catalogId: sub.catalogId ?? undefined,
        installId: sub.installId ?? undefined,
        externalId: sub.externalId,
        mediaType: sub.mediaType,
        title: sub.title,
        posterUrl: sub.posterUrl ?? undefined,
        tmdbId: sub.tmdbId ?? undefined,
        imdbId: sub.imdbId ?? undefined,
        status: sub.status,
        nextAirDate: sub.nextAirDate ?? undefined,
        nextSeason: sub.nextSeason ?? undefined,
        nextEpisode: sub.nextEpisode ?? undefined,
        notifyEnabled: !sub.notifyEnabled,
        expectedRev: sub.rev,
      });
      await qc.invalidateQueries({ queryKey: qk.subscriptions(activeEnv.id) });
      pushToast({
        message: !sub.notifyEnabled
          ? t.watchExtra.calendar.reminderOn
          : t.watchExtra.calendar.reminderOff,
        tone: "info",
      });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusyId(null);
    }
  };

  const handleRemove = async (sub: SubscriptionDto) => {
    setBusyId(sub.id);
    try {
      await subscriptionDelete(sub.id);
      await qc.invalidateQueries({ queryKey: qk.subscriptions(activeEnv.id) });
      pushToast({
        message: subT.unsubscribedToast,
        tone: "info",
        actionLabel: t.common.undo,
        durationMs: 4000,
        onAction: () => {
          void subscriptionUpsert({
            environmentId: sub.environmentId,
            sourceKind: sub.sourceKind,
            catalogId: sub.catalogId ?? undefined,
            installId: sub.installId ?? undefined,
            externalId: sub.externalId,
            mediaType: sub.mediaType,
            title: sub.title,
            posterUrl: sub.posterUrl ?? undefined,
            tmdbId: sub.tmdbId ?? undefined,
            imdbId: sub.imdbId ?? undefined,
            status: sub.status,
            nextAirDate: sub.nextAirDate ?? undefined,
            nextSeason: sub.nextSeason ?? undefined,
            nextEpisode: sub.nextEpisode ?? undefined,
            notifyEnabled: sub.notifyEnabled,
          }).then(() =>
            qc.invalidateQueries({ queryKey: qk.subscriptions(activeEnv.id) }),
          );
        },
      });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusyId(null);
    }
  };

  const handleOpenDetail = (sub: SubscriptionDto) => {
    if (!sub.catalogId || !sub.externalId) return;
    push(
      {
        name: "detail",
        catalogId: sub.catalogId,
        itemId: sub.externalId,
      },
      { scrollTop: getScrollTop?.() ?? 0 },
    );
  };

  const statusLabel = (st: SubscriptionStatus) => {
    if (st === "watching") return subT.filterWatching;
    if (st === "upcoming") return t.watchExtra.calendar.upcoming;
    if (st === "completed") return subT.filterCompleted;
    return locale === "zh-Hans" ? "已暂停" : "Paused";
  };

  return (
    <div
      data-testid="subscription-page"
      className="rex-page-pad mx-auto max-w-[1120px] space-y-6 py-6 pb-14"
    >
      {/* Top Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-baseline gap-3">
          <h1 className="text-[28px] font-bold leading-[34px] text-fg">
            {subT.title}
          </h1>
          {dataUpdatedAt > 0 && (
            <span className="text-[12px] text-fg-subtle tabular-nums">
              {fmt(t.time.updatedAt, {
                time: formatShortTime(dataUpdatedAt, locale),
              })}
            </span>
          )}
        </div>

        <div className="flex items-center gap-2">
          <Button
            variant="ghost"
            size="sm"
            leftIcon={
              <RefreshIcon
                size={14}
                className={isFetching ? "animate-spin text-accent" : ""}
              />
            }
            onClick={() => void refetch()}
          >
            {subT.refreshAll}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            leftIcon={<SettingsIcon size={14} />}
            onClick={() => void openSettingsWindow("self-hosted-subscriptions")}
          >
            {subT.configureSelfHosted}
          </Button>
        </div>
      </div>

      {/* Self-Hosted Subscription Service Card or Info Banner */}
      {selfHostedConfigured ? (
        <div className="rex-card flex flex-wrap items-center justify-between gap-4 p-4">
          <div className="flex items-center gap-3">
            <div className="flex h-10 w-10 items-center justify-center rounded-card bg-accent-soft text-accent">
              <RssIcon size={18} />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <span className="text-[14px] font-semibold text-fg">
                  {subT.selfHostedTitle}
                </span>
                <StatusPill status="connected" label={t.status.connected} />
              </div>
              <div className="mt-0.5 text-[12px] text-fg-muted tabular-nums">
                {fmt(subT.syncedItemsCount, { count: subscriptions.length })}
              </div>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <Button
              variant="secondary"
              size="sm"
              onClick={() => void refetch()}
            >
              {subT.syncNow}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onClick={() =>
                void openSettingsWindow("self-hosted-subscriptions")
              }
            >
              {subT.manageService}
            </Button>
          </div>
        </div>
      ) : (
        !bannerDismissed && (
          <InlineBanner
            tone="info"
            action={
              <div className="flex items-center gap-2">
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() =>
                    void openSettingsWindow("self-hosted-subscriptions")
                  }
                >
                  {subT.configureSelfHosted}
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => setBannerDismissed(true)}
                >
                  {t.common.close}
                </Button>
              </div>
            }
          >
            {subT.selfHostedBanner}
          </InlineBanner>
        )
      )}

      {/* Filter Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <SegmentedControl<SubFilter>
          size="sm"
          value={filter}
          onChange={setFilter}
          options={[
            { value: "all", label: subT.filterAll },
            { value: "watching", label: subT.filterWatching },
            { value: "upcoming", label: t.watchExtra.calendar.upcoming },
            { value: "completed", label: subT.filterCompleted },
          ]}
        />

        <div className="flex items-center gap-3">
          <SearchField
            value={search}
            onChange={setSearch}
            placeholder={subT.searchPlaceholder}
            className="w-[220px]"
          />
          <span className="text-[12px] font-medium text-fg-subtle tabular-nums">
            {filtered.length}
          </span>
        </div>
      </div>

      {/* Subscription Cards Grid */}
      {isPending && subscriptions.length === 0 ? (
        <div
          className="grid gap-4"
          style={{
            gridTemplateColumns: "repeat(auto-fill, minmax(320px, 1fr))",
          }}
        >
          {Array.from({ length: 4 }).map((_, i) => (
            <Skeleton key={i} className="h-[108px] rounded-card" />
          ))}
        </div>
      ) : filtered.length === 0 ? (
        <EmptyState
          illustration={<RssIcon size={52} className="text-fg-subtle" />}
          title={subT.emptyTitle}
          description={subT.emptyDesc}
          actions={
            <>
              <Button
                variant="primary"
                size="sm"
                onClick={() => navigateRoot("discover")}
              >
                {subT.gotoDiscover}
              </Button>
              <Button
                variant="secondary"
                size="sm"
                onClick={() =>
                  void openSettingsWindow("self-hosted-subscriptions")
                }
              >
                {subT.configureSelfHosted}
              </Button>
            </>
          }
        />
      ) : (
        <div
          className="grid gap-4"
          style={{
            gridTemplateColumns: "repeat(auto-fill, minmax(320px, 1fr))",
          }}
        >
          {filtered.map((sub) => {
            const canOpen = Boolean(sub.catalogId && sub.externalId);
            const isBusy = busyId === sub.id;
            const epText =
              sub.nextSeason != null && sub.nextEpisode != null
                ? fmt(subT.updatedTo, {
                    s: sub.nextSeason,
                    e: sub.nextEpisode,
                  })
                : null;
            const nextAirText = sub.nextAirDate
              ? fmt(subT.nextAir, {
                  date: formatShortDate(sub.nextAirDate, locale),
                })
              : null;

            return (
              <div
                key={sub.id}
                role={canOpen ? "button" : undefined}
                tabIndex={canOpen ? 0 : undefined}
                onClick={() => canOpen && handleOpenDetail(sub)}
                onKeyDown={(e) => {
                  if (canOpen && (e.key === "Enter" || e.key === " ")) {
                    e.preventDefault();
                    handleOpenDetail(sub);
                  }
                }}
                className={`rex-card flex items-center gap-3.5 p-3 transition-colors ${
                  canOpen ? "cursor-pointer hover:border-line-strong" : ""
                }`}
              >
                <div className="h-[84px] w-[56px] shrink-0 overflow-hidden rounded-control border border-line bg-group">
                  <RexImage
                    src={sub.posterUrl}
                    alt={sub.title}
                    fallbackTitle={sub.title}
                    fallbackMode="poster"
                    className="object-cover"
                  />
                </div>

                <div className="min-w-0 flex-1 space-y-1">
                  <div className="truncate text-[14px] font-semibold leading-[20px] text-fg">
                    {sub.title}
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <SpecBadge>
                      {sub.sourceKind === "self_hosted"
                        ? subT.selfHostedTitle
                        : subT.localSource}
                    </SpecBadge>
                    <SpecBadge
                      tone={
                        sub.status === "completed"
                          ? "success"
                          : sub.status === "watching"
                            ? "accent"
                            : "default"
                      }
                    >
                      {statusLabel(sub.status)}
                    </SpecBadge>
                  </div>
                  {(epText || nextAirText) && (
                    <div className="truncate text-[12px] text-fg-muted tabular-nums">
                      {[epText, nextAirText].filter(Boolean).join(" · ")}
                    </div>
                  )}
                </div>

                <div
                  className="flex shrink-0 flex-col items-center gap-1.5"
                  onClick={(e) => e.stopPropagation()}
                >
                  <IconButton
                    size="sm"
                    variant="surface"
                    active={sub.notifyEnabled}
                    disabled={isBusy}
                    label={
                      sub.notifyEnabled
                        ? t.watchExtra.calendar.reminderOff
                        : t.watchExtra.calendar.reminderOn
                    }
                    onClick={() => void handleToggleNotify(sub)}
                  >
                    {sub.notifyEnabled ? (
                      <BellFillIcon size={14} />
                    ) : (
                      <BellIcon size={14} />
                    )}
                  </IconButton>
                  <IconButton
                    size="sm"
                    variant="ghost"
                    disabled={isBusy}
                    label={subT.unsubscribe}
                    onClick={() => void handleRemove(sub)}
                  >
                    <TrashIcon size={14} className="text-danger" />
                  </IconButton>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
