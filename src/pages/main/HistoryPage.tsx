import { useEffect, useMemo, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  DeviceBrowserIcon,
  DeviceDesktopIcon,
  DevicePhoneIcon,
  PlayFillIcon,
  TrashIcon,
  TvIcon,
} from "@/design-system/icons";
import {
  EmptyClockIllustration,
  ErrorStateIllustration,
} from "@/design-system/illustrations";
import { RexImage } from "@/components/media/RexImage";
import { Dialog } from "@/components/ui/Dialog";
import {
  Button,
  EmptyState,
  IconButton,
  ProgressBar,
  SearchField,
  Skeleton,
  SourceMonogram,
  SpecBadge,
} from "@/components/ui/Primitives";
import { useDrivembyHistoryInfinite, usePrimaryCatalog } from "@/data/hooks";
import { qk } from "@/data/keys";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import {
  classifyDriveKind,
  computeProgressPercent,
  formatHistoryDayHeader,
  formatShortTime,
  formatWatchedPosition,
  hasKnownProgressPercent,
  parseBigIntSafe,
} from "@/lib/format";
import { buildRexImgUrl } from "@/lib/rexImg";
import {
  drivembyClearPlaybackHistory,
  drivembyDeletePlaybackHistory,
  playbackStartItem,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import { useToastStore } from "@/stores/toastStore";
import type { HistoryEntryDto } from "@/types/phase1";

type ClearRange = "all" | "today" | "7d" | "30d";

function inferDeviceIcon(client?: string | null, device?: string | null) {
  const s = `${client ?? ""} ${device ?? ""}`.toLowerCase();
  if (s.includes("iphone") || s.includes("android") || s.includes("mobile")) {
    return <DevicePhoneIcon size={13} />;
  }
  if (s.includes("tv") || s.includes("appletv")) {
    return <TvIcon size={13} />;
  }
  if (s.includes("web") || s.includes("browser") || s.includes("chrome")) {
    return <DeviceBrowserIcon size={13} />;
  }
  return <DeviceDesktopIcon size={13} />;
}

export function HistoryPage({
  catalogId: explicitCatalogId,
  getScrollTop,
}: {
  catalogId?: string;
  getScrollTop: () => number;
}) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const push = useNavStore((s) => s.push);
  const pushToast = useToastStore((s) => s.push);
  const flushAllPending = useToastStore((s) => s.flushAllPending);
  const qc = useQueryClient();

  const { catalog } = usePrimaryCatalog();
  const catalogId = explicitCatalogId ?? catalog?.id;

  const [searchTerm, setSearchTerm] = useState("");
  const [hiddenIds, setHiddenIds] = useState<Set<string>>(() => new Set());
  const [clearDialogOpen, setClearDialogOpen] = useState(false);
  const [clearRange, setClearRange] = useState<ClearRange>("7d");
  const [clearing, setClearing] = useState(false);

  const bottomSentinelRef = useRef<HTMLDivElement | null>(null);

  const {
    data,
    isPending,
    isFetchingNextPage,
    hasNextPage,
    fetchNextPage,
    isError,
    error,
    refetch,
  } = useDrivembyHistoryInfinite(catalogId, searchTerm, 50);

  // Flush any delayed-commit deletions immediately when leaving HistoryPage
  useEffect(() => {
    return () => {
      flushAllPending();
    };
  }, [flushAllPending]);

  useEffect(() => {
    const el = bottomSentinelRef.current;
    if (!el || !hasNextPage || isFetchingNextPage) return;
    const io = new IntersectionObserver(
      (entries) => {
        if (entries[0]?.isIntersecting) void fetchNextPage();
      },
      { rootMargin: "600px" },
    );
    io.observe(el);
    return () => io.disconnect();
  }, [hasNextPage, isFetchingNextPage, fetchNextPage]);

  const entries = useMemo(() => {
    const raw = data?.pages.flatMap((p) => p.items) ?? [];
    return raw.filter((e) => !hiddenIds.has(e.id));
  }, [data, hiddenIds]);

  const groupedByDay = useMemo(() => {
    const toLocalDateKey = (iso: string): string => {
      if (!iso) return "unknown";
      const d = new Date(iso);
      if (Number.isNaN(d.getTime())) return iso.slice(0, 10) || "unknown";
      const y = d.getFullYear();
      const m = String(d.getMonth() + 1).padStart(2, "0");
      const day = String(d.getDate()).padStart(2, "0");
      return `${y}-${m}-${day}`;
    };

    const map = new Map<string, { label: string; items: HistoryEntryDto[] }>();
    for (const entry of entries) {
      const iso = entry.startedAt ?? entry.stoppedAt ?? "";
      const dateKey = toLocalDateKey(iso);
      const label = formatHistoryDayHeader(iso, locale) || dateKey;
      const group = map.get(dateKey);
      if (group) {
        group.items.push(entry);
      } else {
        map.set(dateKey, { label, items: [entry] });
      }
    }
    return Array.from(map.entries());
  }, [entries, locale]);

  /** Delayed-commit single delete (4000ms undo window per §5.4). */
  const handleDeleteEntry = (entry: HistoryEntryDto) => {
    if (!catalogId) return;
    setHiddenIds((prev) => new Set(prev).add(entry.id));

    pushToast({
      message: t.watch.history.deleted,
      tone: "info",
      durationMs: 4000,
      actionLabel: t.common.undo,
      onAction: () => {
        setHiddenIds((prev) => {
          const next = new Set(prev);
          next.delete(entry.id);
          return next;
        });
      },
      onExpire: () => {
        void drivembyDeletePlaybackHistory(catalogId, entry.id)
          .then(() => {
            void qc.invalidateQueries({ queryKey: qk.history(catalogId, searchTerm) });
          })
          .catch(() => {
            setHiddenIds((prev) => {
              const next = new Set(prev);
              next.delete(entry.id);
              return next;
            });
            pushToast({ message: t.watch.toast.syncFailed, tone: "danger" });
          });
      },
    });
  };

  const handleConfirmClear = async () => {
    if (!catalogId) return;
    setClearing(true);
    try {
      const now = new Date();
      let beforeIso: string | undefined;
      if (clearRange === "all") {
        beforeIso = undefined;
      } else if (clearRange === "today") {
        beforeIso = new Date(
          now.getFullYear(),
          now.getMonth(),
          now.getDate(),
        ).toISOString();
      } else if (clearRange === "7d") {
        beforeIso = new Date(now.getTime() - 7 * 86_400_000).toISOString();
      } else {
        beforeIso = new Date(now.getTime() - 30 * 86_400_000).toISOString();
      }

      await drivembyClearPlaybackHistory(catalogId, beforeIso);
      await qc.invalidateQueries({ queryKey: ["history", catalogId] });
      setClearDialogOpen(false);
      pushToast({ message: t.watch.history.cleared, tone: "success" });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setClearing(false);
    }
  };

  const handleResumeEntry = async (entry: HistoryEntryDto) => {
    if (!catalogId) return;
    try {
      const res = await playbackStartItem({
        catalogId,
        itemId: entry.itemId,
        mediaSourceId: entry.mediaSourceId ?? undefined,
        startTicks: entry.completed ? undefined : entry.playbackPositionTicks,
        title: entry.name,
      });
      useAppStore.getState().setActivePlayback({
        catalogId,
        itemId: entry.itemId,
        title: entry.name,
        transport: res.transport,
        mediaSourceId: res.mediaSourceId ?? entry.mediaSourceId ?? null,
      });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    }
  };

  return (
    <div className="rex-page-pad mx-auto max-w-[1040px] py-6">
      {/* Header Row */}
      <div className="mb-6 flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-[28px] font-bold leading-[34px] text-fg">
          {t.watch.history.title}
        </h1>
        <div className="flex items-center gap-2">
          <SearchField
            value={searchTerm}
            onChange={setSearchTerm}
            placeholder={t.watch.history.searchPlaceholder}
            className="w-[220px] sm:w-[240px]"
          />
          <Button
            variant="danger"
            size="sm"
            disabled={entries.length === 0}
            onClick={() => setClearDialogOpen(true)}
          >
            {t.watch.history.clear}
          </Button>
        </div>
      </div>

      {isPending && !data ? (
        <div className="space-y-4">
          {Array.from({ length: 6 }).map((_, i) => (
            <Skeleton key={i} className="h-[76px] w-full rounded-card" />
          ))}
        </div>
      ) : isError && entries.length === 0 ? (
        <EmptyState
          illustration={<ErrorStateIllustration />}
          title={t.home.sectionError}
          description={getLocalizedErrorMessage(parseAppError(error), locale)}
          actions={
            <Button variant="primary" onClick={() => void refetch()}>
              {t.common.retry}
            </Button>
          }
        />
      ) : entries.length === 0 ? (
        <EmptyState
          illustration={<EmptyClockIllustration />}
          title={
            searchTerm.trim()
              ? fmt(t.watch.history.empty.search, { query: searchTerm.trim() })
              : t.watch.history.empty.title
          }
        />
      ) : (
        <div className="space-y-6">
          {groupedByDay.map(([dayKey, group]) => (
            <section key={dayKey}>
              <div className="sticky top-0 z-10 flex h-9 items-center border-b border-line bg-page text-[12px] font-semibold text-fg-subtle">
                {group.label}
              </div>

              <div className="mt-1 space-y-1">
                {group.items.map((entry) => {
                  const pct = computeProgressPercent(
                    entry.playbackPositionTicks,
                    entry.runTimeTicks,
                    entry.playedPercentage,
                  );
                  const posTicks = parseBigIntSafe(entry.playbackPositionTicks);
                  const knownPct = hasKnownProgressPercent(
                    entry.playbackPositionTicks,
                    entry.runTimeTicks,
                    entry.playedPercentage,
                  );
                  const timeSpan = [
                    entry.startedAt
                      ? formatShortTime(entry.startedAt, locale)
                      : "",
                    entry.stoppedAt
                      ? formatShortTime(entry.stoppedAt, locale)
                      : "",
                  ]
                    .filter(Boolean)
                    .join("–");

                  const driveKind = classifyDriveKind(entry.sourceName, false);
                  const thumbUrl = catalogId
                    ? buildRexImgUrl(catalogId, entry.itemId, "Primary", 0)
                    : null;

                  return (
                    <div
                      key={entry.id}
                      role="button"
                      tabIndex={0}
                      onClick={() => {
                        if (!catalogId) return;
                        push(
                          {
                            name: "detail",
                            catalogId,
                            itemId: entry.itemId,
                          },
                          { scrollTop: getScrollTop() },
                        );
                      }}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" && catalogId) {
                          push(
                            { name: "detail", catalogId, itemId: entry.itemId },
                            { scrollTop: getScrollTop() },
                          );
                        }
                      }}
                      className="group grid cursor-pointer grid-cols-[112px_1fr_auto] items-center gap-4 rounded-card px-3 py-2 transition-colors hover:bg-group/60"
                    >
                      {/* 112x63 16:9 Thumb */}
                      <div className="relative h-[63px] w-[112px] overflow-hidden rounded-control border border-line bg-group">
                        <RexImage
                          src={thumbUrl}
                          fallbackTitle={entry.name}
                          fallbackMode="backdrop"
                          className="object-cover"
                        />
                        {(entry.completed || pct > 0) && (
                          <div className="pointer-events-none absolute inset-x-0 bottom-0">
                            <ProgressBar
                              percent={entry.completed ? 100 : pct}
                              height={3}
                              onMedia
                              className="rounded-none"
                            />
                          </div>
                        )}
                      </div>

                      {/* Middle Info */}
                      <div className="min-w-0 space-y-1">
                        <div className="truncate text-[14px] font-semibold text-fg">
                          {entry.name}
                        </div>
                        <div className="flex flex-wrap items-center gap-2 text-[12px] text-fg-subtle">
                          <span className="inline-flex items-center gap-1">
                            {inferDeviceIcon(entry.client, entry.deviceName)}
                            <span>
                              {entry.deviceName || t.watch.history.thisDevice}
                            </span>
                          </span>
                          {entry.client && <span>· {entry.client}</span>}
                          {entry.sourceName && (
                            <span className="inline-flex items-center gap-1">
                              <span>·</span>
                              <SourceMonogram kind={driveKind} size="sm" />
                              <span className="truncate max-w-[160px]">
                                {entry.sourceName}
                              </span>
                            </span>
                          )}
                        </div>
                      </div>

                      {/* Right Time / Progress + Hover Actions */}
                      <div className="flex items-center gap-3">
                        <div className="w-[116px] text-right tabular-nums">
                          {timeSpan && (
                            <div className="text-[12px] text-fg-muted">
                              {timeSpan}
                            </div>
                          )}
                          <div className="mt-1 flex justify-end">
                            {entry.completed ? (
                              <SpecBadge tone="success">
                                {t.watch.history.completed}
                              </SpecBadge>
                            ) : (
                              <span className="text-[12px] text-fg-subtle">
                                {!knownPct && posTicks > 0n
                                  ? formatWatchedPosition(
                                      entry.playbackPositionTicks,
                                      locale,
                                    )
                                  : fmt(t.watch.history.watchedPercent, {
                                      p: Math.round(pct),
                                    })}
                              </span>
                            )}
                          </div>
                        </div>

                        <div
                          className="flex items-center gap-1 opacity-0 transition-opacity group-hover:opacity-100 group-focus-within:opacity-100"
                          onClick={(e) => e.stopPropagation()}
                        >
                          {!entry.completed && (
                            <IconButton
                              label={t.watch.history.resume}
                              size="sm"
                              onClick={() => void handleResumeEntry(entry)}
                            >
                              <PlayFillIcon size={13} />
                            </IconButton>
                          )}
                          <IconButton
                            label={t.common.delete}
                            size="sm"
                            className="hover:text-danger"
                            onClick={() => handleDeleteEntry(entry)}
                          >
                            <TrashIcon size={14} />
                          </IconButton>
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            </section>
          ))}

          <div ref={bottomSentinelRef} className="h-4 w-full" />
        </div>
      )}

      {/* Clear History Confirm Dialog (§5.4) */}
      <Dialog
        open={clearDialogOpen}
        onClose={() => setClearDialogOpen(false)}
        busy={clearing}
        width={440}
        title={t.watch.history.clearTitle}
        subtitle={t.watch.history.clearDesc}
        footer={
          <>
            <div />
            <div className="flex items-center gap-2">
              <Button
                variant="ghost"
                size="sm"
                disabled={clearing}
                onClick={() => setClearDialogOpen(false)}
              >
                {t.common.cancel}
              </Button>
              <Button
                variant="danger"
                size="sm"
                loading={clearing}
                onClick={() => void handleConfirmClear()}
              >
                {t.watch.history.clearConfirm}
              </Button>
            </div>
          </>
        }
      >
        <div className="space-y-2">
          {(
            [
              ["all", t.watch.history.clearAll],
              ["today", t.watch.history.clearBeforeToday],
              ["7d", t.watch.history.clearBefore7d],
              ["30d", t.watch.history.clearBefore30d],
            ] as Array<[ClearRange, string]>
          ).map(([val, label]) => (
            <label
              key={val}
              className="flex cursor-pointer items-center gap-3 rounded-control border border-line bg-surface px-3.5 py-2.5 text-[14px] text-fg hover:border-line-strong"
            >
              <input
                type="radio"
                name="clear-range"
                value={val}
                checked={clearRange === val}
                onChange={() => setClearRange(val)}
                className="accent-[var(--accent)]"
              />
              <span>{label}</span>
            </label>
          ))}
        </div>
      </Dialog>
    </div>
  );
}
