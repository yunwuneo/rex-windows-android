import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { BellIcon, TrashIcon } from "@/design-system/icons";
import {
  SettingsCard,
  SettingsResetFooter,
  SettingsRow,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import { Button, IconButton, SpecBadge } from "@/components/ui/Primitives";
import { Select } from "@/components/ui/Select";
import { Switch } from "@/components/ui/Switch";
import { useEpisodeReminders } from "@/data/hooks";
import { dictionaries } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { formatShortDate, formatShortTime } from "@/lib/format";
import { reminderDismiss } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useToastStore } from "@/stores/toastStore";

const ADVANCE_OPTIONS = ["0", "15", "30", "60", "120", "1440"];

/**
 * Pane 12: Episode Reminders (Spec §9.2).
 * Master switches, HH:MM default time, advance minutes, test notification,
 * and active reminder list with per-item dismiss (`reminderDismiss`).
 */
export function EpisodeRemindersPane({
  updateSetting,
  resetGroup,
  savingKey,
}: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const settingsMap = useAppStore((s) => s.settingsMap);
  const t = dictionaries[locale];
  const rm = t.settingsPanes.reminders;
  const pushToast = useToastStore((s) => s.push);
  const qc = useQueryClient();

  const { data: reminders = [] } = useEpisodeReminders("pending");
  const [dismissingId, setDismissingId] = useState<string | null>(null);

  const enabled = Boolean(settingsMap["reminders.enabled"]?.value ?? false);
  const defaultTime = String(
    settingsMap["reminders.defaultTime"]?.value ?? "20:00",
  );
  const advanceMinutes = String(
    settingsMap["reminders.advanceMinutes"]?.value ?? 0,
  );
  const notifyOnAirDate = Boolean(
    settingsMap["reminders.notifyOnAirDate"]?.value ?? true,
  );
  const notifyOnLibraryArrival = Boolean(
    settingsMap["reminders.notifyOnLibraryArrival"]?.value ?? true,
  );

  const handleDismiss = async (id: string) => {
    setDismissingId(id);
    try {
      await reminderDismiss(id);
      await qc.invalidateQueries({ queryKey: ["reminders"] });
      pushToast({ message: rm.dismiss, tone: "info" });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setDismissingId(null);
    }
  };

  return (
    <div data-testid="settings-pane-episode-reminders" className="space-y-6">
      <SettingsCard title={rm.masterCard}>
        <SettingsRow
          title={rm.enabled}
          control={
            <Switch
              checked={enabled}
              loading={savingKey === "reminders.enabled"}
              onChange={(v) => void updateSetting("reminders.enabled", v)}
            />
          }
        />
        <SettingsRow
          title={rm.defaultTime}
          control={
            <input
              type="time"
              value={defaultTime}
              disabled={!enabled}
              onChange={(e) => {
                if (/^\d{2}:\d{2}$/.test(e.target.value)) {
                  void updateSetting("reminders.defaultTime", e.target.value);
                }
              }}
              className="h-8 rounded-control border border-line bg-surface px-2.5 text-[14px] text-fg tabular-nums focus:border-accent focus:outline-none disabled:opacity-45"
            />
          }
        />
        <SettingsRow
          title={rm.advanceMinutes}
          control={
            <Select
              size="sm"
              disabled={!enabled}
              value={advanceMinutes}
              options={ADVANCE_OPTIONS.map((m) => ({
                value: m,
                label:
                  m === "0"
                    ? locale === "zh-Hans"
                      ? "准时"
                      : "On time"
                    : m === "1440"
                      ? locale === "zh-Hans"
                        ? "提前 1 天"
                        : "1 day before"
                      : `${m} min`,
              }))}
              onChange={(v) =>
                void updateSetting("reminders.advanceMinutes", Number(v))
              }
            />
          }
        />
        <SettingsRow
          title={rm.notifyOnAirDate}
          control={
            <Switch
              checked={notifyOnAirDate}
              disabled={!enabled}
              loading={savingKey === "reminders.notifyOnAirDate"}
              onChange={(v) =>
                void updateSetting("reminders.notifyOnAirDate", v)
              }
            />
          }
        />
        <SettingsRow
          title={rm.notifyOnLibraryArrival}
          control={
            <Switch
              checked={notifyOnLibraryArrival}
              disabled={!enabled}
              loading={savingKey === "reminders.notifyOnLibraryArrival"}
              onChange={(v) =>
                void updateSetting("reminders.notifyOnLibraryArrival", v)
              }
            />
          }
        />
        <div className="px-4 py-3.5">
          <Button
            variant="secondary"
            size="sm"
            leftIcon={<BellIcon size={14} />}
            onClick={() =>
              pushToast({ message: rm.testSentToast, tone: "info" })
            }
          >
            {rm.sendTest}
          </Button>
        </div>
      </SettingsCard>

      {/* Pending Reminders List */}
      <SettingsCard title={rm.listCard}>
        {reminders.length === 0 ? (
          <div className="px-4 py-6 text-center text-[14px] text-fg-muted">
            {rm.emptyList}
          </div>
        ) : (
          reminders.map((r) => (
            <div
              key={r.id}
              className="flex items-center justify-between gap-3 px-4 py-3"
            >
              <div className="min-w-0">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="truncate text-[14px] font-medium text-fg">
                    {r.seriesTitle}
                  </span>
                  {r.seasonNumber != null && r.episodeNumber != null && (
                    <SpecBadge accent>
                      S{r.seasonNumber}E{r.episodeNumber}
                    </SpecBadge>
                  )}
                </div>
                {r.airAt && (
                  <div className="mt-0.5 text-[12px] text-fg-subtle tabular-nums">
                    {formatShortDate(new Date(r.airAt).toISOString(), locale)}{" "}
                    {formatShortTime(r.airAt, locale)}
                  </div>
                )}
              </div>
              <IconButton
                size="sm"
                variant="ghost"
                disabled={dismissingId === r.id}
                label={rm.dismiss}
                onClick={() => void handleDismiss(r.id)}
              >
                <TrashIcon size={14} className="text-danger" />
              </IconButton>
            </div>
          ))
        )}
      </SettingsCard>

      <SettingsResetFooter group="reminders" onReset={resetGroup} />
    </div>
  );
}
