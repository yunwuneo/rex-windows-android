import { useState } from "react";
import {
  SettingsCard,
  SettingsResetFooter,
  SettingsRow,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import { DragHandle, useListDrag } from "@/components/ui/DragHandle";
import { InlineBanner } from "@/components/ui/Primitives";
import { Select } from "@/components/ui/Select";
import { Switch } from "@/components/ui/Switch";
import { dictionaries } from "@/i18n";
import { useAppStore } from "@/stores/appStore";
import type { SkipAutoNotice, SkipMode, SkipSource } from "@/types/phase4";

const DEFAULT_SKIP_SOURCES: SkipSource[] = [
  "manual",
  "emby",
  "theintrodb",
  "introdb",
  "publicmetadb",
];

const SKIP_SOURCE_LABELS: Record<SkipSource, { zh: string; en: string }> = {
  manual: { zh: "手动标记", en: "Manual Markers" },
  emby: { zh: "Emby / Drivemby 章节", en: "Emby / Drivemby Chapters" },
  theintrodb: { zh: "TheIntroDB", en: "TheIntroDB" },
  introdb: { zh: "IntroDB", en: "IntroDB" },
  publicmetadb: { zh: "PublicMetaDB", en: "PublicMetaDB" },
};

const DEMUXER_OPTIONS = ["32", "64", "128", "256", "512", "1024", "2048"];

/**
 * Pane 5: Playback (Spec §9.2).
 * Covers startup HUD/animation, remaining time, play from start, volume, demuxer cache,
 * preloading, exact seek, timeline preview, skip intro/credits/clips + reorderable skip sources,
 * and collapsible SMB UNC fallback diagnostics.
 */
export function PlaybackPane({
  updateSetting,
  resetGroup,
  savingKey,
}: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const settingsMap = useAppStore((s) => s.settingsMap);
  const t = dictionaries[locale];
  const pb = t.settingsPanes.playback;

  const [volumeDraft, setVolumeDraft] = useState<number | null>(null);
  const [showDiagnostics, setShowDiagnostics] = useState(false);

  const defaultVolume = Number(
    settingsMap["player.defaultVolume"]?.value ?? 80,
  );
  const displayedVolume = volumeDraft ?? defaultVolume;
  const commitVolume = (v: number) => {
    const clamped = Math.max(0, Math.min(100, Math.round(v)));
    setVolumeDraft(null);
    if (clamped !== defaultVolume) {
      void updateSetting("player.defaultVolume", clamped);
    }
  };

  const showStartupSpecHud = Boolean(
    settingsMap["player.showStartupSpecHud"]?.value ?? true,
  );
  const startupLoadingAnimation = Boolean(
    settingsMap["player.startupLoadingAnimation"]?.value ?? true,
  );
  const showRemainingTime = Boolean(
    settingsMap["player.showRemainingTime"]?.value ?? false,
  );
  const alwaysPlayFromStart = Boolean(
    settingsMap["player.alwaysPlayFromStart"]?.value ?? false,
  );
  const demuxerCacheMb = String(
    settingsMap["player.demuxerCacheMb"]?.value ?? 256,
  );
  const preloadDetail = Boolean(
    settingsMap["player.preloadDetail"]?.value ?? true,
  );
  const preloadNextEpisode = Boolean(
    settingsMap["player.preloadNextEpisode"]?.value ?? true,
  );
  const exactSeek = Boolean(settingsMap["player.exactSeek"]?.value ?? true);
  const timelinePreview = Boolean(
    settingsMap["player.timelinePreview"]?.value ?? true,
  );
  const skipIntroMode = (settingsMap["player.skipIntroMode"]?.value ??
    "manual") as SkipMode;
  const skipCreditsMode = (settingsMap["player.skipCreditsMode"]?.value ??
    "manual") as SkipMode;
  const skipClipsMode = (settingsMap["player.skipClipsMode"]?.value ??
    "off") as SkipMode;
  const skipAutoNotice = (settingsMap["player.skipAutoNotice"]?.value ??
    "before") as SkipAutoNotice;
  const skipKeepManualAfterCancel = Boolean(
    settingsMap["player.skipKeepManualAfterCancel"]?.value ?? true,
  );
  const smbDirectUncFallback = Boolean(
    settingsMap["player.smbDirectUncFallback"]?.value ?? false,
  );

  const rawOrder = settingsMap["player.skipSourcesOrder"]?.value;
  const skipSourcesOrder: SkipSource[] = Array.isArray(rawOrder)
    ? (rawOrder.filter((s): s is SkipSource =>
        DEFAULT_SKIP_SOURCES.includes(s as SkipSource),
      ) as SkipSource[])
    : DEFAULT_SKIP_SOURCES;
  const normalizedOrder = [
    ...skipSourcesOrder,
    ...DEFAULT_SKIP_SOURCES.filter((s) => !skipSourcesOrder.includes(s)),
  ];

  const rawEnabled = settingsMap["player.skipSourcesEnabled"]?.value;
  const skipSourcesEnabled: Record<SkipSource, boolean> = {
    manual: true,
    emby: true,
    theintrodb: true,
    introdb: true,
    publicmetadb: true,
    ...(rawEnabled && typeof rawEnabled === "object"
      ? (rawEnabled as Partial<Record<SkipSource, boolean>>)
      : {}),
  };

  const skipModeOptions: Array<{ value: SkipMode; label: string }> = [
    { value: "off", label: pb.skipModeOff },
    { value: "manual", label: pb.skipModeManual },
    { value: "auto", label: pb.skipModeAuto },
  ];

  const moveSkipSource = (idx: number, delta: number) => {
    const target = idx + delta;
    if (delta === 0 || target < 0 || target >= normalizedOrder.length) return;
    const next = [...normalizedOrder];
    const [moved] = next.splice(idx, 1);
    next.splice(target, 0, moved);
    void updateSetting("player.skipSourcesOrder", next);
  };

  const skipDrag = useListDrag(normalizedOrder, moveSkipSource);

  const toggleSkipSource = (src: SkipSource, checked: boolean) => {
    void updateSetting("player.skipSourcesEnabled", {
      ...skipSourcesEnabled,
      [src]: checked,
    });
  };

  return (
    <div data-testid="settings-pane-playback" className="space-y-6">
      {/* Startup & Display */}
      <SettingsCard title={pb.startupCard}>
        <SettingsRow
          title={pb.showStartupSpecHud}
          control={
            <Switch
              checked={showStartupSpecHud}
              loading={savingKey === "player.showStartupSpecHud"}
              onChange={(v) =>
                void updateSetting("player.showStartupSpecHud", v)
              }
            />
          }
        />
        <SettingsRow
          title={pb.startupLoadingAnimation}
          control={
            <Switch
              checked={startupLoadingAnimation}
              loading={savingKey === "player.startupLoadingAnimation"}
              onChange={(v) =>
                void updateSetting("player.startupLoadingAnimation", v)
              }
            />
          }
        />
        <SettingsRow
          title={pb.showRemainingTime}
          control={
            <Switch
              checked={showRemainingTime}
              loading={savingKey === "player.showRemainingTime"}
              onChange={(v) =>
                void updateSetting("player.showRemainingTime", v)
              }
            />
          }
        />
        <SettingsRow
          title={pb.alwaysPlayFromStart}
          control={
            <Switch
              checked={alwaysPlayFromStart}
              loading={savingKey === "player.alwaysPlayFromStart"}
              onChange={(v) =>
                void updateSetting("player.alwaysPlayFromStart", v)
              }
            />
          }
        />
        <SettingsRow
          title={t.settings.interfacePreview.defaultVolumeLabel}
          control={
            <div className="flex items-center gap-3">
              <input
                type="range"
                min={0}
                max={100}
                step={1}
                value={displayedVolume}
                onChange={(e) => setVolumeDraft(Number(e.target.value))}
                onPointerUp={(e) => commitVolume(Number(e.currentTarget.value))}
                onKeyUp={(e) => commitVolume(Number(e.currentTarget.value))}
                onBlur={(e) => commitVolume(Number(e.currentTarget.value))}
                className="w-36 accent-[var(--accent)]"
              />
              <span className="w-10 text-right text-[14px] font-medium text-fg-muted tabular-nums">
                {displayedVolume}%
              </span>
            </div>
          }
        />
      </SettingsCard>

      {/* Cache & Preload */}
      <SettingsCard title={pb.cacheCard}>
        <SettingsRow
          title={pb.demuxerCacheMb}
          control={
            <Select
              size="sm"
              value={demuxerCacheMb}
              disabled={savingKey === "player.demuxerCacheMb"}
              options={DEMUXER_OPTIONS.map((v) => ({
                value: v,
                label: `${v} MB`,
              }))}
              onChange={(v) =>
                void updateSetting("player.demuxerCacheMb", Number(v))
              }
            />
          }
        />
        <SettingsRow
          title={pb.preloadDetail}
          control={
            <Switch
              checked={preloadDetail}
              loading={savingKey === "player.preloadDetail"}
              onChange={(v) => void updateSetting("player.preloadDetail", v)}
            />
          }
        />
        <SettingsRow
          title={pb.preloadNextEpisode}
          control={
            <Switch
              checked={preloadNextEpisode}
              loading={savingKey === "player.preloadNextEpisode"}
              onChange={(v) =>
                void updateSetting("player.preloadNextEpisode", v)
              }
            />
          }
        />
      </SettingsCard>

      {/* Seek & Preview */}
      <SettingsCard title={pb.seekCard}>
        <SettingsRow
          title={pb.exactSeek}
          control={
            <Switch
              checked={exactSeek}
              loading={savingKey === "player.exactSeek"}
              onChange={(v) => void updateSetting("player.exactSeek", v)}
            />
          }
        />
        <SettingsRow
          title={pb.timelinePreview}
          control={
            <Switch
              checked={timelinePreview}
              loading={savingKey === "player.timelinePreview"}
              onChange={(v) => void updateSetting("player.timelinePreview", v)}
            />
          }
        />
      </SettingsCard>

      {/* Skip Segments & Priority Sources */}
      <SettingsCard title={pb.skipCard}>
        <SettingsRow
          title={pb.skipIntroMode}
          control={
            <Select<SkipMode>
              size="sm"
              value={skipIntroMode}
              options={skipModeOptions}
              onChange={(v) => void updateSetting("player.skipIntroMode", v)}
            />
          }
        />
        <SettingsRow
          title={pb.skipCreditsMode}
          control={
            <Select<SkipMode>
              size="sm"
              value={skipCreditsMode}
              options={skipModeOptions}
              onChange={(v) => void updateSetting("player.skipCreditsMode", v)}
            />
          }
        />
        <SettingsRow
          title={pb.skipClipsMode}
          control={
            <Select<SkipMode>
              size="sm"
              value={skipClipsMode}
              options={skipModeOptions}
              onChange={(v) => void updateSetting("player.skipClipsMode", v)}
            />
          }
        />
        <SettingsRow
          title={pb.skipAutoNotice}
          control={
            <Select<SkipAutoNotice>
              size="sm"
              value={skipAutoNotice}
              options={[
                { value: "before", label: pb.skipNoticeBefore },
                { value: "after", label: pb.skipNoticeAfter },
                { value: "none", label: pb.skipNoticeNone },
              ]}
              onChange={(v) => void updateSetting("player.skipAutoNotice", v)}
            />
          }
        />
        <SettingsRow
          title={pb.skipKeepManualAfterCancel}
          control={
            <Switch
              checked={skipKeepManualAfterCancel}
              loading={savingKey === "player.skipKeepManualAfterCancel"}
              onChange={(v) =>
                void updateSetting("player.skipKeepManualAfterCancel", v)
              }
            />
          }
        />

        <div className="space-y-2.5 px-4 py-3.5">
          <div>
            <div className="text-[14px] font-medium text-fg">
              {pb.skipSourcesTitle}
            </div>
            <div className="text-[12px] text-fg-muted">{pb.skipSourcesDesc}</div>
          </div>
          <div className="divide-y divide-line rounded-control border border-line bg-group/40">
            {normalizedOrder.map((src, idx) => {
              const label =
                locale === "zh-Hans"
                  ? SKIP_SOURCE_LABELS[src].zh
                  : SKIP_SOURCE_LABELS[src].en;
              return (
                <div
                  key={src}
                  {...skipDrag.targetProps(src)}
                  className="relative flex items-center justify-between gap-3 px-3 py-2"
                >
                  {skipDrag.indicator(src)}
                  <div className="flex items-center gap-2">
                    <DragHandle
                      {...skipDrag.handleProps(src)}
                      itemLabel={label}
                      onKeyboardMove={(d) => moveSkipSource(idx, d)}
                      announcements={t.sidebar.dragAnnouncements}
                    />
                    <span className="w-5 text-[12px] font-semibold text-fg-subtle tabular-nums">
                      {idx + 1}
                    </span>
                    <span className="text-[14px] text-fg">{label}</span>
                  </div>
                  <Switch
                    checked={Boolean(skipSourcesEnabled[src])}
                    onChange={(v) => toggleSkipSource(src, v)}
                  />
                </div>
              );
            })}
          </div>
        </div>
      </SettingsCard>

      {/* Collapsible SMB Diagnostics */}
      <div className="space-y-2.5 pt-1">
        <button
          type="button"
          onClick={() => setShowDiagnostics((v) => !v)}
          className="cursor-pointer text-[12px] font-medium text-fg-subtle hover:text-fg"
        >
          {showDiagnostics ? "▾" : "▸"}{" "}
          {t.settings.interfacePreview.diagnosticSection}
        </button>

        {showDiagnostics && (
          <div className="space-y-3">
            <SettingsCard>
              <SettingsRow
                title={t.settings.interfacePreview.smbDirectUncLabel}
                description={t.settings.interfacePreview.smbDirectUncDesc}
                control={
                  <Switch
                    checked={smbDirectUncFallback}
                    loading={savingKey === "player.smbDirectUncFallback"}
                    onChange={(v) =>
                      void updateSetting("player.smbDirectUncFallback", v)
                    }
                  />
                }
              />
            </SettingsCard>
            {smbDirectUncFallback && (
              <InlineBanner tone="warning">
                player.smbDirectUncFallback = true
              </InlineBanner>
            )}
          </div>
        )}
      </div>

      <SettingsResetFooter group="playback" onReset={resetGroup} />
    </div>
  );
}
