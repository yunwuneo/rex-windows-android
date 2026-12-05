import { RotateCcwIcon } from "@/design-system/icons";
import {
  SettingsCard,
  SettingsResetFooter,
  SettingsRow,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import { Button } from "@/components/ui/Primitives";
import { Select } from "@/components/ui/Select";
import { ShortcutRecorder } from "@/components/ui/ShortcutRecorder";
import { Switch } from "@/components/ui/Switch";
import { dictionaries, fmt } from "@/i18n";
import { useAppStore } from "@/stores/appStore";
import {
  DEFAULT_PLAYER_SHORTCUTS,
  PLAYER_SHORTCUT_ACTIONS,
  type PlayerShortcuts,
} from "@/types/phase4";

const SEEK_OPTIONS = ["5", "10", "15", "30", "60"];
const RATE_OPTIONS = ["0.5", "0.75", "1", "1.25", "1.5", "1.75", "2"];
const LONG_PRESS_OPTIONS = ["1.5", "2", "2.5", "3", "4"];

/**
 * Pane 7: Controls & Player Shortcuts (Spec §9.2).
 * Seek seconds, double-click fullscreen, default/long-press rates,
 * and 8-action `ShortcutRecorder` with reserved-key rejection & conflict replacement.
 */
export function ControlsPane({
  updateSetting,
  resetGroup,
  savingKey,
}: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const settingsMap = useAppStore((s) => s.settingsMap);
  const t = dictionaries[locale];
  const ctrl = t.settingsPanes.controls;

  const seekBack = String(
    settingsMap["controls.seekBackwardSecs"]?.value ?? 10,
  );
  const seekForward = String(
    settingsMap["controls.seekForwardSecs"]?.value ?? 15,
  );
  const doubleClickFullscreen = Boolean(
    settingsMap["controls.doubleClickFullscreen"]?.value ?? true,
  );
  const defaultRate = String(
    settingsMap["controls.defaultRate"]?.value ?? 1.0,
  );
  const longPressRate = String(
    settingsMap["controls.longPressRate"]?.value ?? 2.0,
  );

  const rawShortcuts = settingsMap["controls.shortcuts"]?.value;
  const shortcuts: PlayerShortcuts = {
    ...DEFAULT_PLAYER_SHORTCUTS,
    ...(rawShortcuts && typeof rawShortcuts === "object"
      ? (rawShortcuts as Partial<PlayerShortcuts>)
      : {}),
  };

  return (
    <div data-testid="settings-pane-controls" className="space-y-6">
      <SettingsCard title={ctrl.basicCard}>
        <SettingsRow
          title={ctrl.seekBackwardSecs}
          control={
            <Select
              size="sm"
              value={seekBack}
              options={SEEK_OPTIONS.map((s) => ({ value: s, label: `${s}s` }))}
              onChange={(v) =>
                void updateSetting("controls.seekBackwardSecs", Number(v))
              }
            />
          }
        />
        <SettingsRow
          title={ctrl.seekForwardSecs}
          control={
            <Select
              size="sm"
              value={seekForward}
              options={SEEK_OPTIONS.map((s) => ({ value: s, label: `${s}s` }))}
              onChange={(v) =>
                void updateSetting("controls.seekForwardSecs", Number(v))
              }
            />
          }
        />
        <SettingsRow
          title={ctrl.doubleClickFullscreen}
          control={
            <Switch
              checked={doubleClickFullscreen}
              loading={savingKey === "controls.doubleClickFullscreen"}
              onChange={(v) =>
                void updateSetting("controls.doubleClickFullscreen", v)
              }
            />
          }
        />
        <SettingsRow
          title={ctrl.defaultRate}
          control={
            <Select
              size="sm"
              value={defaultRate}
              options={RATE_OPTIONS.map((r) => ({
                value: r,
                label: `${Number(r).toFixed(2).replace(/\.00$/, "")}×`,
              }))}
              onChange={(v) =>
                void updateSetting("controls.defaultRate", Number(v))
              }
            />
          }
        />
        <SettingsRow
          title={ctrl.longPressRate}
          control={
            <Select
              size="sm"
              value={longPressRate}
              options={LONG_PRESS_OPTIONS.map((r) => ({
                value: r,
                label: `${r}×`,
              }))}
              onChange={(v) =>
                void updateSetting("controls.longPressRate", Number(v))
              }
            />
          }
        />
      </SettingsCard>

      {/* 8 Player Shortcut Recorders */}
      <SettingsCard
        title={ctrl.shortcutsCard}
        headerAction={
          <Button
            variant="ghost"
            size="sm"
            leftIcon={<RotateCcwIcon size={13} />}
            onClick={() =>
              void updateSetting("controls.shortcuts", {
                ...DEFAULT_PLAYER_SHORTCUTS,
              })
            }
          >
            {ctrl.resetShortcuts}
          </Button>
        }
      >
        {PLAYER_SHORTCUT_ACTIONS.map((action) => (
          <SettingsRow
            key={action}
            title={ctrl.actions[action]}
            control={
              <ShortcutRecorder
                action={action}
                actionLabel={ctrl.actions[action]}
                value={shortcuts[action]}
                allShortcuts={shortcuts}
                actionLabels={ctrl.actions}
                disabled={savingKey === "controls.shortcuts"}
                labels={{
                  unset: ctrl.unset,
                  recording: ctrl.recording,
                  clear: ctrl.clear,
                  reservedHint: ctrl.reservedHint,
                  conflictPrompt: (otherAction, shortcut) =>
                    fmt(ctrl.conflictPrompt, { action: otherAction, shortcut }),
                  replaceConfirm: ctrl.replaceConfirm,
                  cancel: t.common.cancel,
                }}
                onChangeShortcuts={(next) =>
                  void updateSetting("controls.shortcuts", next)
                }
              />
            }
          />
        ))}
      </SettingsCard>

      <SettingsResetFooter group="controls" onReset={resetGroup} />
    </div>
  );
}
