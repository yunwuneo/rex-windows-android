import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useQueryClient } from "@tanstack/react-query";
import { BellFillIcon, BellIcon } from "@/design-system/icons";
import { Select } from "@/components/ui/Select";
import { Switch } from "@/components/ui/Switch";
import { qk } from "@/data/keys";
import { dictionaries } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import {
  reminderDismiss,
  reminderUpsert,
  subscriptionUpsert,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { useToastStore } from "@/stores/toastStore";
import type { ItemDto } from "@/types/phase1";
import type {
  EpisodeReminderDto,
  ReminderTriggerKind,
  SubscriptionDto,
} from "@/types/phase4";

type TimingChoice = "default" | "air_day" | "1h_before";

export interface ReminderPopoverProps {
  open: boolean;
  onClose: () => void;
  anchorRect: DOMRect | null;
  item: ItemDto;
  catalogId: string;
  existingSubscription?: SubscriptionDto | null;
  existingReminder?: EpisodeReminderDto | null;
  nextEpisode?: ItemDto | null;
}

function offsetToChoice(offsetMin?: number | null): TimingChoice {
  if (offsetMin === 60) return "1h_before";
  if (offsetMin === 0) return "air_day";
  return "default";
}

function choiceToOffset(choice: TimingChoice, defaultAdvance: number): number {
  if (choice === "1h_before") return 60;
  if (choice === "air_day") return 0;
  return defaultAdvance;
}

/**
 * Subscription & Episode Reminder popover (.rex-glass, 260px wide, Spec §6.1).
 * Persists via `subscriptionUpsert` and `reminderUpsert` / `reminderDismiss`.
 */
export function ReminderPopover({
  open,
  onClose,
  anchorRect,
  item,
  catalogId,
  existingSubscription,
  existingReminder,
  nextEpisode,
}: ReminderPopoverProps) {
  const locale = useAppStore((s) => s.locale);
  const settingsMap = useAppStore((s) => s.settingsMap);
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);
  const activeEnv = useEnvironmentStore((s) => s.getActiveEnvironment());
  const qc = useQueryClient();

  const popoverRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState<{ left: number; top: number }>({
    left: 16,
    top: 16,
  });

  const defaultAdvance = Number(
    settingsMap["reminders.advanceMinutes"]?.value ?? 0,
  );

  const [enabled, setEnabled] = useState(
    Boolean(existingReminder && existingReminder.status !== "dismissed"),
  );
  const [timing, setTiming] = useState<TimingChoice>(
    existingReminder
      ? offsetToChoice(existingReminder.remindOffsetMin)
      : "default",
  );
  const [onArrival, setOnArrival] = useState(
    existingReminder
      ? existingReminder.triggerKind === "both" ||
          existingReminder.triggerKind === "library_arrival"
      : true,
  );
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    setEnabled(
      Boolean(existingReminder && existingReminder.status !== "dismissed"),
    );
    setTiming(
      existingReminder
        ? offsetToChoice(existingReminder.remindOffsetMin)
        : "default",
    );
    setOnArrival(
      existingReminder
        ? existingReminder.triggerKind === "both" ||
            existingReminder.triggerKind === "library_arrival"
        : true,
    );
  }, [open, existingReminder]);

  useLayoutEffect(() => {
    if (!open || !anchorRect) return;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const width = 264;
    const height = popoverRef.current?.getBoundingClientRect().height ?? 210;

    let left = anchorRect.left;
    if (left + width > vw - 12) left = Math.max(12, vw - width - 12);
    let top = anchorRect.bottom + 8;
    if (top + height > vh - 12) {
      top = Math.max(12, anchorRect.top - height - 8);
    }
    setPos({ left, top });
  }, [open, anchorRect]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (popoverRef.current?.contains(target)) return;
      // Ignore clicks inside portal-rendered Select listbox
      if ((target as HTMLElement)?.closest?.('[role="listbox"]')) return;
      onClose();
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("mousedown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("mousedown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open, onClose]);

  const persistReminder = async (
    nextEnabled: boolean,
    nextTiming: TimingChoice,
    nextArrival: boolean,
  ) => {
    setSaving(true);
    try {
      if (!nextEnabled) {
        if (existingReminder) {
          await reminderDismiss(existingReminder.id);
        }
        await qc.invalidateQueries({ queryKey: ["reminders"] });
        pushToast({
          message: t.watchExtra.calendar.reminderOff,
          tone: "info",
        });
        return;
      }

      let subId = existingSubscription?.id ?? null;
      if (!subId) {
        const sub = await subscriptionUpsert({
          environmentId: activeEnv.id,
          sourceKind: "drivemby",
          catalogId,
          externalId: item.id,
          mediaType: item.itemType === "Movie" ? "movie" : "tv",
          title: item.name,
          posterUrl: item.images.primaryUrl ?? null,
          tmdbId: item.providerIds?.Tmdb ?? item.providerIds?.tmdb ?? null,
          imdbId: item.providerIds?.Imdb ?? item.providerIds?.imdb ?? null,
          status: "watching",
          nextAirDate: nextEpisode?.premiereDate ?? null,
          nextSeason: nextEpisode?.parentIndexNumber ?? null,
          nextEpisode: nextEpisode?.indexNumber ?? null,
          notifyEnabled: true,
        });
        subId = sub.id;
        await qc.invalidateQueries({
          queryKey: qk.subscriptions(activeEnv.id),
        });
      }

      const airAtMs = nextEpisode?.premiereDate
        ? Date.parse(nextEpisode.premiereDate)
        : null;
      const triggerKind: ReminderTriggerKind = nextArrival
        ? "both"
        : "air_date";

      await reminderUpsert({
        id: existingReminder?.id,
        subscriptionId: subId,
        catalogId,
        itemId: nextEpisode?.id ?? item.id,
        seriesTitle: item.name,
        seasonNumber: nextEpisode?.parentIndexNumber ?? null,
        episodeNumber: nextEpisode?.indexNumber ?? null,
        airAt:
          airAtMs && Number.isFinite(airAtMs) ? Math.floor(airAtMs) : null,
        remindOffsetMin: choiceToOffset(nextTiming, defaultAdvance),
        triggerKind,
        status: "pending",
      });

      await qc.invalidateQueries({ queryKey: ["reminders"] });
      pushToast({
        message: t.watchExtra.calendar.reminderOn,
        tone: "success",
      });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setSaving(false);
    }
  };

  if (!open) return null;

  return createPortal(
    <div
      ref={popoverRef}
      role="dialog"
      aria-label={t.detailExtra.reminderTitle}
      data-testid="reminder-popover"
      className="rex-glass rex-popover-in fixed z-[60] w-[264px] rounded-card p-3.5 text-fg"
      style={{ left: pos.left, top: pos.top }}
    >
      <div className="mb-3 flex items-center gap-2 text-[14px] font-semibold">
        {enabled ? (
          <BellFillIcon size={15} className="text-accent" />
        ) : (
          <BellIcon size={15} className="text-fg-muted" />
        )}
        <span>{t.detailExtra.reminderTitle}</span>
      </div>

      <div className="space-y-3">
        <Switch
          checked={enabled}
          loading={saving}
          label={t.detailExtra.reminderEnable}
          onChange={(val) => {
            setEnabled(val);
            void persistReminder(val, timing, onArrival);
          }}
        />

        <div className={`space-y-1.5 ${!enabled ? "opacity-50" : ""}`}>
          <div className="text-[12px] font-medium text-fg-muted">
            {t.detailExtra.reminderTiming}
          </div>
          <Select<TimingChoice>
            size="sm"
            disabled={!enabled || saving}
            value={timing}
            className="w-full"
            ariaLabel={t.detailExtra.reminderTiming}
            options={[
              { value: "default", label: t.detailExtra.reminderTimingDefault },
              { value: "air_day", label: t.detailExtra.reminderTimingAirDay },
              {
                value: "1h_before",
                label: t.detailExtra.reminderTiming1hBefore,
              },
            ]}
            onChange={(val) => {
              setTiming(val);
              if (enabled) {
                void persistReminder(true, val, onArrival);
              }
            }}
          />
        </div>

        <Switch
          checked={onArrival}
          disabled={!enabled || saving}
          label={t.detailExtra.reminderOnArrival}
          onChange={(val) => {
            setOnArrival(val);
            if (enabled) {
              void persistReminder(true, timing, val);
            }
          }}
        />
      </div>
    </div>,
    document.body,
  );
}
