import { useMemo, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  BellFillIcon,
  BellIcon,
  CalendarIcon,
  ChevronLeftIcon,
  ChevronRightIcon,
  RefreshIcon,
} from "@/design-system/icons";
import { RexImage } from "@/components/media/RexImage";
import {
  Button,
  Chip,
  EmptyState,
  IconButton,
  Skeleton,
  SpecBadge,
} from "@/components/ui/Primitives";
import { SegmentedControl } from "@/components/ui/SegmentedControl";
import {
  useDrivembyNextUp,
  useDrivembyUpcoming,
  useEpisodeReminders,
  usePrimaryCatalog,
  useSubscriptions,
} from "@/data/hooks";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { formatShortTime } from "@/lib/format";
import { reminderDismiss, reminderUpsert } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { useNavStore } from "@/stores/navStore";
import { useToastStore } from "@/stores/toastStore";
import { DayUnderlineSvg } from "@/design-system/icons";
import type { ItemDto } from "@/types/phase1";
import type { EpisodeReminderDto } from "@/types/phase4";

type CalendarViewMode = "week" | "agenda";
type CalendarSourceFilter = "all" | "watch" | "anime";

interface CalendarEntry {
  key: string;
  dateKey: string; // YYYY-MM-DD (local)
  airTimestamp: number | null;
  seriesTitle: string;
  episodeTitle: string;
  seasonNumber?: number | null;
  episodeNumber?: number | null;
  stillUrl?: string | null;
  catalogId?: string | null;
  seriesId?: string | null;
  seasonId?: string | null;
  itemId?: string | null;
  source: "upcoming" | "nextUp" | "subscription" | "reminder";
  isAnime: boolean;
  isAired: boolean;
  reminder?: EpisodeReminderDto | null;
  seedItem?: ItemDto;
}

function toLocalDateKey(d: Date): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

function getStartOfWeekMonday(base: Date): Date {
  const d = new Date(base.getFullYear(), base.getMonth(), base.getDate());
  const day = d.getDay(); // 0=Sun..6=Sat
  const diff = day === 0 ? -6 : 1 - day;
  d.setDate(d.getDate() + diff);
  return d;
}

function addDays(base: Date, days: number): Date {
  const d = new Date(base.getFullYear(), base.getMonth(), base.getDate());
  d.setDate(d.getDate() + days);
  return d;
}

export interface CalendarPageProps {
  getScrollTop?: () => number;
}

/**
 * Broadcast Calendar Page (Phase 4 UI/UX Spec §7.1).
 * Features Week/Agenda toggle, 7-day strip with hand-drawn `DayUnderlineSvg`,
 * and aggregates Drivemby Upcoming + NextUp + local Subscriptions + Episode Reminders.
 */
export function CalendarPage({ getScrollTop }: CalendarPageProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const cal = t.watchExtra.calendar;
  const push = useNavStore((s) => s.push);
  const navigateRoot = useNavStore((s) => s.navigateRoot);
  const pushToast = useToastStore((s) => s.push);
  const qc = useQueryClient();

  const activeEnv = useEnvironmentStore((s) => s.getActiveEnvironment());
  const { catalog } = usePrimaryCatalog();

  const {
    data: upcomingData,
    isFetching: upcomingFetching,
    isPending: upcomingPending,
    refetch: refetchUpcoming,
  } = useDrivembyUpcoming(catalog?.id, 60);
  const {
    data: nextUpData,
    isFetching: nextUpFetching,
    refetch: refetchNextUp,
  } = useDrivembyNextUp(catalog?.id, undefined, 40);
  const { data: reminders = [], refetch: refetchReminders } =
    useEpisodeReminders();
  const { data: subscriptions = [], refetch: refetchSubs } = useSubscriptions(
    activeEnv.id,
  );

  const today = useMemo(() => {
    const n = new Date();
    return new Date(n.getFullYear(), n.getMonth(), n.getDate());
  }, []);
  const todayKey = useMemo(() => toLocalDateKey(today), [today]);

  const [viewMode, setViewMode] = useState<CalendarViewMode>("week");
  const [sourceFilter, setSourceFilter] = useState<CalendarSourceFilter>("all");
  const [weekOffset, setWeekOffset] = useState(0);
  const [selectedDateKey, setSelectedDateKey] = useState(todayKey);
  const [busyReminderKey, setBusyReminderKey] = useState<string | null>(null);

  const weekStart = useMemo(
    () => addDays(getStartOfWeekMonday(today), weekOffset * 7),
    [today, weekOffset],
  );

  const weekDays = useMemo(() => {
    return Array.from({ length: 7 }, (_, i) => {
      const date = addDays(weekStart, i);
      return {
        date,
        dateKey: toLocalDateKey(date),
        dayNum: date.getDate(),
        weekdayShort: cal.weekdaysShort[i] ?? "",
        isToday: toLocalDateKey(date) === todayKey,
      };
    });
  }, [weekStart, todayKey, cal.weekdaysShort]);

  const weekRangeLabel = useMemo(() => {
    const end = addDays(weekStart, 6);
    const formatter = new Intl.DateTimeFormat(
      locale === "zh-Hans" ? "zh-CN" : "en-US",
      { month: "short", day: "numeric" },
    );
    return `${formatter.format(weekStart)} – ${formatter.format(end)}`;
  }, [weekStart, locale]);

  // Aggregate entries from Upcoming + NextUp + Subscriptions + Reminders
  const allEntries = useMemo<CalendarEntry[]>(() => {
    const map = new Map<string, CalendarEntry>();
    const nowMs = Date.now();

    const findReminder = (
      seriesTitle: string,
      season?: number | null,
      episode?: number | null,
      itemId?: string | null,
    ) =>
      reminders.find(
        (r) =>
          r.status !== "dismissed" &&
          ((itemId && r.itemId === itemId) ||
            (r.seriesTitle === seriesTitle &&
              (season == null || r.seasonNumber == null || r.seasonNumber === season) &&
              (episode == null || r.episodeNumber == null || r.episodeNumber === episode))),
      ) ?? null;

    const ingestItem = (
      item: ItemDto,
      source: "upcoming" | "nextUp",
    ) => {
      const iso = item.premiereDate ?? item.dateCreated;
      const ts = iso ? Date.parse(iso) : NaN;
      const d = Number.isFinite(ts) ? new Date(ts) : today;
      const dateKey = toLocalDateKey(d);
      const seriesTitle = item.seriesName || item.name;
      const dedupKey = `${item.seriesId || seriesTitle}:S${item.parentIndexNumber ?? 0}E${item.indexNumber ?? 0}`;
      if (map.has(dedupKey)) return;

      const genresLower = item.genres.map((g) => g.toLowerCase());
      const isAnime =
        genresLower.some(
          (g) => g.includes("anim") || g.includes("动画") || g.includes("番剧"),
        ) || false;

      map.set(dedupKey, {
        key: dedupKey,
        dateKey,
        airTimestamp: Number.isFinite(ts) ? ts : null,
        seriesTitle,
        episodeTitle: item.seriesName ? item.name : "",
        seasonNumber: item.parentIndexNumber,
        episodeNumber: item.indexNumber,
        stillUrl: item.images.primaryUrl ?? item.images.backdropUrl,
        catalogId: item.catalogId || catalog?.id,
        seriesId: item.seriesId ?? item.id,
        seasonId: item.seasonId,
        itemId: item.id,
        source,
        isAnime,
        isAired: Number.isFinite(ts) ? ts <= nowMs : source === "nextUp",
        reminder: findReminder(
          seriesTitle,
          item.parentIndexNumber,
          item.indexNumber,
          item.id,
        ),
        seedItem: item,
      });
    };

    for (const item of upcomingData?.items ?? []) {
      ingestItem(item, "upcoming");
    }
    for (const item of nextUpData?.items ?? []) {
      ingestItem(item, "nextUp");
    }

    for (const sub of subscriptions) {
      if (!sub.nextAirDate) continue;
      const ts = Date.parse(sub.nextAirDate);
      if (!Number.isFinite(ts)) continue;
      const dateKey = toLocalDateKey(new Date(ts));
      const dedupKey = `${sub.externalId || sub.title}:S${sub.nextSeason ?? 0}E${sub.nextEpisode ?? 0}`;
      if (map.has(dedupKey)) continue;
      map.set(dedupKey, {
        key: dedupKey,
        dateKey,
        airTimestamp: ts,
        seriesTitle: sub.title,
        episodeTitle: "",
        seasonNumber: sub.nextSeason,
        episodeNumber: sub.nextEpisode,
        stillUrl: sub.posterUrl,
        catalogId: sub.catalogId,
        seriesId: sub.externalId,
        itemId: sub.externalId,
        source: "subscription",
        isAnime: sub.mediaType === "anime",
        isAired: ts <= nowMs,
        reminder: findReminder(
          sub.title,
          sub.nextSeason,
          sub.nextEpisode,
          sub.externalId,
        ),
      });
    }

    for (const rem of reminders) {
      if (rem.status === "dismissed" || !rem.airAt) continue;
      const dateKey = toLocalDateKey(new Date(rem.airAt));
      const dedupKey = `${rem.itemId || rem.seriesTitle}:S${rem.seasonNumber ?? 0}E${rem.episodeNumber ?? 0}`;
      if (map.has(dedupKey)) continue;
      map.set(dedupKey, {
        key: dedupKey,
        dateKey,
        airTimestamp: rem.airAt,
        seriesTitle: rem.seriesTitle,
        episodeTitle: "",
        seasonNumber: rem.seasonNumber,
        episodeNumber: rem.episodeNumber,
        catalogId: rem.catalogId,
        seriesId: rem.itemId,
        itemId: rem.itemId,
        source: "reminder",
        isAnime: false,
        isAired: rem.airAt <= nowMs,
        reminder: rem,
      });
    }

    return Array.from(map.values()).sort(
      (a, b) => (a.airTimestamp ?? 0) - (b.airTimestamp ?? 0),
    );
  }, [upcomingData?.items, nextUpData?.items, subscriptions, reminders, catalog?.id, today]);

  const filteredEntries = useMemo(() => {
    if (sourceFilter === "anime") {
      return allEntries.filter((e) => e.isAnime);
    }
    if (sourceFilter === "watch") {
      return allEntries.filter(
        (e) =>
          e.source === "nextUp" ||
          e.source === "subscription" ||
          e.source === "reminder",
      );
    }
    return allEntries;
  }, [allEntries, sourceFilter]);

  const entriesByDate = useMemo(() => {
    const grouped = new Map<string, CalendarEntry[]>();
    for (const entry of filteredEntries) {
      const list = grouped.get(entry.dateKey);
      if (list) list.push(entry);
      else grouped.set(entry.dateKey, [entry]);
    }
    return grouped;
  }, [filteredEntries]);

  const weekEntriesCount = useMemo(() => {
    return weekDays.reduce(
      (acc, d) => acc + (entriesByDate.get(d.dateKey)?.length ?? 0),
      0,
    );
  }, [weekDays, entriesByDate]);

  const handleRefresh = () => {
    void refetchUpcoming();
    void refetchNextUp();
    void refetchReminders();
    void refetchSubs();
  };

  const handleToggleReminder = async (entry: CalendarEntry) => {
    if (busyReminderKey) return;
    setBusyReminderKey(entry.key);
    try {
      if (entry.reminder) {
        await reminderDismiss(entry.reminder.id);
        pushToast({ message: cal.reminderOff, tone: "info" });
      } else {
        await reminderUpsert({
          catalogId: entry.catalogId ?? undefined,
          itemId: entry.itemId ?? undefined,
          seriesTitle: entry.seriesTitle,
          seasonNumber: entry.seasonNumber ?? undefined,
          episodeNumber: entry.episodeNumber ?? undefined,
          airAt: entry.airTimestamp ?? undefined,
          triggerKind: "both",
          status: "pending",
        });
        pushToast({ message: cal.reminderOn, tone: "success" });
      }
      await qc.invalidateQueries({ queryKey: ["reminders"] });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusyReminderKey(null);
    }
  };

  const handleOpenEntry = (entry: CalendarEntry) => {
    if (!entry.catalogId || !entry.seriesId) return;
    push(
      {
        name: "detail",
        catalogId: entry.catalogId,
        itemId: entry.seriesId,
        seasonId: entry.seasonId ?? undefined,
        seedItem: entry.seedItem,
      },
      { scrollTop: getScrollTop?.() ?? 0 },
    );
  };

  const renderEntryCard = (entry: CalendarEntry) => {
    const epTag = [
      entry.seasonNumber != null ? `S${entry.seasonNumber}` : null,
      entry.episodeNumber != null ? `E${entry.episodeNumber}` : null,
      entry.episodeTitle || null,
    ]
      .filter(Boolean)
      .join(" · ");

    const timeText = entry.airTimestamp
      ? fmt(cal.airsAt, { time: formatShortTime(entry.airTimestamp, locale) })
      : "";

    const canNavigate = Boolean(entry.catalogId && entry.seriesId);
    const hasRem = Boolean(entry.reminder);

    return (
      <div
        key={entry.key}
        role={canNavigate ? "button" : undefined}
        tabIndex={canNavigate ? 0 : undefined}
        onClick={() => canNavigate && handleOpenEntry(entry)}
        onKeyDown={(e) => {
          if (canNavigate && (e.key === "Enter" || e.key === " ")) {
            e.preventDefault();
            handleOpenEntry(entry);
          }
        }}
        className={`rex-card grid min-h-[84px] grid-cols-[112px_1fr_auto] items-center gap-4 px-3 py-2.5 transition-colors ${
          canNavigate ? "cursor-pointer hover:border-line-strong" : ""
        }`}
      >
        <div className="relative aspect-video w-[112px] overflow-hidden rounded-control border border-line bg-group">
          <RexImage
            src={entry.stillUrl}
            alt={entry.seriesTitle}
            fallbackTitle={entry.seriesTitle}
            fallbackMode="backdrop"
            className="object-cover"
          />
        </div>

        <div className="min-w-0 space-y-1">
          <div className="truncate text-[14px] font-semibold leading-[20px] text-fg">
            {entry.seriesTitle}
          </div>
          {epTag && (
            <div className="truncate text-[12px] text-fg-muted tabular-nums">
              {epTag}
            </div>
          )}
          <div className="flex flex-wrap items-center gap-1.5">
            {entry.isAired ? (
              <SpecBadge tone="success">{cal.aired}</SpecBadge>
            ) : (
              <SpecBadge tone="accent">{cal.upcoming}</SpecBadge>
            )}
            {timeText && (
              <span className="text-[12px] text-fg-subtle tabular-nums">
                {timeText}
              </span>
            )}
          </div>
        </div>

        <div
          className="flex items-center gap-1.5"
          onClick={(e) => e.stopPropagation()}
        >
          <IconButton
            size="sm"
            variant="surface"
            active={hasRem}
            disabled={busyReminderKey === entry.key}
            label={hasRem ? cal.reminderOff : cal.reminderOn}
            onClick={() => void handleToggleReminder(entry)}
          >
            {hasRem ? <BellFillIcon size={14} /> : <BellIcon size={14} />}
          </IconButton>
          {canNavigate && (
            <ChevronRightIcon size={16} className="text-fg-subtle" />
          )}
        </div>
      </div>
    );
  };

  const orderedDisplayDays = useMemo(() => {
    if (viewMode === "agenda") {
      return weekDays.filter(
        (d) => (entriesByDate.get(d.dateKey)?.length ?? 0) > 0,
      );
    }
    // Week mode: show selected day first, then remaining days in week with entries
    const selected = weekDays.find((d) => d.dateKey === selectedDateKey);
    const others = weekDays.filter(
      (d) =>
        d.dateKey !== selectedDateKey &&
        (entriesByDate.get(d.dateKey)?.length ?? 0) > 0,
    );
    return selected ? [selected, ...others] : weekDays;
  }, [viewMode, weekDays, selectedDateKey, entriesByDate]);

  const isLoading = upcomingPending && allEntries.length === 0;

  return (
    <div
      data-testid="calendar-page"
      className="rex-page-pad mx-auto max-w-[1120px] space-y-6 py-6 pb-14"
    >
      {/* Top Controls Row */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-3">
          <h1 className="text-[28px] font-bold leading-[34px] text-fg">
            {cal.title}
          </h1>
          <SegmentedControl<CalendarViewMode>
            size="sm"
            value={viewMode}
            onChange={setViewMode}
            options={[
              { value: "week", label: cal.viewWeek },
              { value: "agenda", label: cal.viewAgenda },
            ]}
          />
        </div>

        {/* Week Stepper */}
        <div className="flex items-center gap-1.5">
          <IconButton
            size="sm"
            variant="surface"
            label={cal.prevWeek}
            onClick={() => {
              const nextOff = weekOffset - 1;
              setWeekOffset(nextOff);
              setSelectedDateKey(
                toLocalDateKey(addDays(getStartOfWeekMonday(today), nextOff * 7)),
              );
            }}
          >
            <ChevronLeftIcon size={15} />
          </IconButton>
          <span className="min-w-[136px] text-center text-[14px] font-medium text-fg tabular-nums">
            {weekRangeLabel}
          </span>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => {
              setWeekOffset(0);
              setSelectedDateKey(todayKey);
            }}
          >
            {cal.today}
          </Button>
          <IconButton
            size="sm"
            variant="surface"
            label={cal.nextWeek}
            onClick={() => {
              const nextOff = weekOffset + 1;
              setWeekOffset(nextOff);
              setSelectedDateKey(
                toLocalDateKey(addDays(getStartOfWeekMonday(today), nextOff * 7)),
              );
            }}
          >
            <ChevronRightIcon size={15} />
          </IconButton>
        </div>

        {/* Source Filter Chips + Refresh */}
        <div className="flex flex-wrap items-center gap-1.5">
          <Chip
            active={sourceFilter === "all"}
            onClick={() => setSourceFilter("all")}
          >
            {cal.filterAll}
          </Chip>
          <Chip
            active={sourceFilter === "watch"}
            onClick={() => setSourceFilter("watch")}
          >
            {cal.filterWatch}
          </Chip>
          <Chip
            active={sourceFilter === "anime"}
            onClick={() => setSourceFilter("anime")}
          >
            {cal.filterAnime}
          </Chip>
          <IconButton
            size="md"
            variant="ghost"
            label={t.common.refresh}
            onClick={handleRefresh}
          >
            <RefreshIcon
              size={16}
              className={
                upcomingFetching || nextUpFetching
                  ? "animate-spin text-accent"
                  : ""
              }
            />
          </IconButton>
        </div>
      </div>

      {/* 7-Day Calendar Strip with Hand-Drawn DayUnderlineSvg */}
      <div
        data-testid="calendar-week-strip"
        className="rex-rail-scroll grid grid-cols-7 gap-2 overflow-x-auto pb-1"
      >
        {weekDays.map((day) => {
          const isSelected = day.dateKey === selectedDateKey;
          const count = entriesByDate.get(day.dateKey)?.length ?? 0;
          const dotCount = Math.min(3, count);

          return (
            <button
              key={day.dateKey}
              type="button"
              data-date={day.dateKey}
              aria-pressed={isSelected}
              onClick={() => setSelectedDateKey(day.dateKey)}
              className={`relative flex h-[74px] min-w-[56px] cursor-pointer flex-col items-center justify-center rounded-card border transition-colors ${
                isSelected
                  ? "border-accent/45 bg-accent-soft/60 text-fg"
                  : day.isToday
                    ? "border-line-strong bg-surface text-fg"
                    : "border-line bg-surface text-fg-muted hover:border-line-strong hover:text-fg"
              }`}
            >
              <span className="text-[12px] leading-[16px] text-fg-subtle">
                {day.weekdayShort}
              </span>
              <span
                className={`mt-0.5 text-[20px] font-semibold leading-[24px] tabular-nums ${
                  isSelected || day.isToday ? "text-accent" : "text-fg"
                }`}
              >
                {day.dayNum}
              </span>

              {/* Original Hand-Drawn Underline SVG under Today & Selected Day */}
              <div className="mt-0.5 flex h-[8px] items-center justify-center">
                {isSelected || day.isToday ? (
                  <DayUnderlineSvg
                    data-testid={
                      isSelected
                        ? "calendar-day-underline-selected"
                        : "calendar-day-underline-today"
                    }
                    className={isSelected ? "opacity-100" : "opacity-60"}
                  />
                ) : (
                  <div className="flex items-center gap-1">
                    {Array.from({ length: dotCount }).map((_, idx) => (
                      <span
                        key={idx}
                        className="h-1 w-1 rounded-full bg-accent"
                      />
                    ))}
                  </div>
                )}
              </div>

              {(isSelected || day.isToday) && dotCount > 0 && (
                <div className="absolute right-2 top-2 flex items-center gap-0.5">
                  {Array.from({ length: dotCount }).map((_, idx) => (
                    <span
                      key={idx}
                      className="h-1 w-1 rounded-full bg-accent"
                    />
                  ))}
                </div>
              )}
            </button>
          );
        })}
      </div>

      {/* Schedule Content */}
      {isLoading ? (
        <div className="space-y-3">
          {Array.from({ length: 4 }).map((_, i) => (
            <Skeleton key={i} className="h-[84px] w-full rounded-card" />
          ))}
        </div>
      ) : weekEntriesCount === 0 ? (
        <EmptyState
          illustration={<CalendarIcon size={56} className="text-fg-subtle" />}
          title={cal.emptyTitle}
          description={cal.emptyDesc}
          actions={
            <>
              {sourceFilter !== "all" && (
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => setSourceFilter("all")}
                >
                  {cal.filterAll}
                </Button>
              )}
              <Button
                variant="primary"
                size="sm"
                onClick={() => navigateRoot("discover")}
              >
                {cal.gotoDiscover}
              </Button>
            </>
          }
        />
      ) : (
        <div className="space-y-6">
          {orderedDisplayDays.map((day) => {
            const list = entriesByDate.get(day.dateKey) ?? [];
            const dayHeader = new Intl.DateTimeFormat(
              locale === "zh-Hans" ? "zh-CN" : "en-US",
              { month: "short", day: "numeric", weekday: "short" },
            ).format(day.date);

            return (
              <section key={day.dateKey} className="space-y-2.5">
                <div className="flex items-center gap-2">
                  <h2 className="text-[16px] font-semibold leading-[22px] text-fg tabular-nums">
                    {dayHeader}
                  </h2>
                  {day.isToday && <SpecBadge accent>{cal.today}</SpecBadge>}
                  <span className="text-[12px] text-fg-subtle tabular-nums">
                    ({list.length})
                  </span>
                </div>

                {list.length === 0 ? (
                  <div className="rounded-card border border-line bg-surface px-4 py-5 text-[14px] text-fg-muted">
                    {cal.emptyTitle}
                  </div>
                ) : (
                  <div className="space-y-2.5">
                    {list.map((entry) => renderEntryCard(entry))}
                  </div>
                )}
              </section>
            );
          })}
        </div>
      )}
    </div>
  );
}
