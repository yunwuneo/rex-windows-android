import {
  SettingsCard,
  SettingsResetFooter,
  SettingsRow,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import { DragHandle, useListDrag } from "@/components/ui/DragHandle";
import { Select } from "@/components/ui/Select";
import { Switch } from "@/components/ui/Switch";
import { dictionaries } from "@/i18n";
import { useAppStore } from "@/stores/appStore";
import type { DataProviderKind, SourceSortOrder } from "@/types/phase4";

const LANG_OPTIONS = [
  { value: "zh-CN", label: "简体中文 (zh-CN)" },
  { value: "zh-TW", label: "繁體中文 (zh-TW)" },
  { value: "en", label: "English (en)" },
  { value: "ja", label: "日本語 (ja)" },
  { value: "ko", label: "한국어 (ko)" },
];

const DEFAULT_PRIORITY: DataProviderKind[] = ["drivemby", "tmdb", "rexscript"];

/**
 * Pane 9: Aggregated Data & Sources (Spec §9.2).
 * Metadata/poster/logo language, primary metadata provider, server thumbnails toggle,
 * DragHandle aggregation priority list, and default media source sort order.
 */
export function AggregatedDataPane({
  updateSetting,
  resetGroup,
  savingKey,
}: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const settingsMap = useAppStore((s) => s.settingsMap);
  const t = dictionaries[locale];
  const ad = t.settingsPanes.aggregatedData;

  const metadataLang = String(
    settingsMap["data.metadataLang"]?.value ?? "zh-CN",
  );
  const posterLang = String(settingsMap["data.posterLang"]?.value ?? "zh-CN");
  const logoLang = String(settingsMap["data.logoLang"]?.value ?? "zh-CN");
  const primarySource = (settingsMap["data.primarySource"]?.value ??
    "drivemby") as DataProviderKind;
  const useServerThumbnails = Boolean(
    settingsMap["data.useServerThumbnails"]?.value ?? true,
  );
  const sourceSortOrder = (settingsMap["data.sourceSortOrder"]?.value ??
    "quality") as SourceSortOrder;

  const rawPriority = settingsMap["data.aggregationPriority"]?.value;
  const parsedPriority: DataProviderKind[] = Array.isArray(rawPriority)
    ? rawPriority.filter((p): p is DataProviderKind =>
        DEFAULT_PRIORITY.includes(p as DataProviderKind),
      )
    : DEFAULT_PRIORITY;
  const priorityOrder = [
    ...parsedPriority,
    ...DEFAULT_PRIORITY.filter((p) => !parsedPriority.includes(p)),
  ];

  const providerLabel = (p: DataProviderKind) => {
    if (p === "drivemby") return ad.providerDrivemby;
    if (p === "tmdb") return ad.providerTmdb;
    return ad.providerRexscript;
  };

  const movePriority = (idx: number, delta: number) => {
    const target = idx + delta;
    if (delta === 0 || target < 0 || target >= priorityOrder.length) return;
    const next = [...priorityOrder];
    const [moved] = next.splice(idx, 1);
    next.splice(target, 0, moved);
    void updateSetting("data.aggregationPriority", next);
  };

  const priorityDrag = useListDrag(priorityOrder, movePriority);

  return (
    <div data-testid="settings-pane-aggregated-data" className="space-y-6">
      <SettingsCard title={ad.metadataCard}>
        <SettingsRow
          title={ad.metadataLang}
          control={
            <Select
              size="sm"
              value={metadataLang}
              options={LANG_OPTIONS}
              onChange={(v) => void updateSetting("data.metadataLang", v)}
            />
          }
        />
        <SettingsRow
          title={ad.posterLang}
          control={
            <Select
              size="sm"
              value={posterLang}
              options={LANG_OPTIONS}
              onChange={(v) => void updateSetting("data.posterLang", v)}
            />
          }
        />
        <SettingsRow
          title={ad.logoLang}
          control={
            <Select
              size="sm"
              value={logoLang}
              options={LANG_OPTIONS}
              onChange={(v) => void updateSetting("data.logoLang", v)}
            />
          }
        />
        <SettingsRow
          title={ad.primarySource}
          control={
            <Select<DataProviderKind>
              size="sm"
              value={primarySource}
              options={[
                { value: "drivemby", label: ad.providerDrivemby },
                { value: "tmdb", label: ad.providerTmdb },
                { value: "rexscript", label: ad.providerRexscript },
              ]}
              onChange={(v) => void updateSetting("data.primarySource", v)}
            />
          }
        />
        <SettingsRow
          title={ad.useServerThumbnails}
          control={
            <Switch
              checked={useServerThumbnails}
              loading={savingKey === "data.useServerThumbnails"}
              onChange={(v) =>
                void updateSetting("data.useServerThumbnails", v)
              }
            />
          }
        />
      </SettingsCard>

      <SettingsCard title={ad.priorityCard}>
        <div className="space-y-2.5 px-4 py-3.5">
          <div className="text-[14px] font-medium text-fg">
            {ad.aggregationPriority}
          </div>
          <div className="divide-y divide-line rounded-control border border-line bg-group/40">
            {priorityOrder.map((p, idx) => (
              <div
                key={p}
                {...priorityDrag.targetProps(p)}
                className="relative flex items-center gap-2.5 px-3 py-2 text-[14px]"
              >
                {priorityDrag.indicator(p)}
                <DragHandle
                  {...priorityDrag.handleProps(p)}
                  itemLabel={providerLabel(p)}
                  onKeyboardMove={(d) => movePriority(idx, d)}
                  announcements={t.sidebar.dragAnnouncements}
                />
                <span className="w-5 text-[12px] font-semibold text-fg-subtle tabular-nums">
                  {idx + 1}
                </span>
                <span className="font-medium text-fg">{providerLabel(p)}</span>
              </div>
            ))}
          </div>
        </div>

        <SettingsRow
          title={ad.sourceSortOrder}
          control={
            <Select<SourceSortOrder>
              size="sm"
              value={sourceSortOrder}
              options={[
                { value: "quality", label: ad.sortQuality },
                { value: "bitrate", label: ad.sortBitrate },
                { value: "size", label: ad.sortSize },
                { value: "name", label: ad.sortName },
                { value: "origin", label: ad.sortOrigin },
              ]}
              onChange={(v) => void updateSetting("data.sourceSortOrder", v)}
            />
          }
        />
      </SettingsCard>

      <SettingsResetFooter group="aggregated-data" onReset={resetGroup} />
    </div>
  );
}
