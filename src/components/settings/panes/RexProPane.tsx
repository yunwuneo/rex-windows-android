import {
  CheckCircleFillIcon,
  ChevronRightIcon,
  CrownIcon,
} from "@/design-system/icons";
import {
  SettingsCard,
  SettingsRow,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import { Button, SpecBadge } from "@/components/ui/Primitives";
import { Switch } from "@/components/ui/Switch";
import { dictionaries } from "@/i18n";
import { useAppStore } from "@/stores/appStore";

/** Pane 1: Rex PRO — Plan status, Windows desktop feature matrix & jump to Licensing. */
export function RexProPane({
  updateSetting,
  navigatePane,
  savingKey,
}: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const settingsMap = useAppStore((s) => s.settingsMap);
  const t = dictionaries[locale];
  const pro = t.settingsPanes.rexPro;

  const bannerDismissed = Boolean(
    settingsMap["pro.bannerDismissed"]?.value ?? false,
  );

  const features = [
    pro.features.hdr,
    pro.features.rexscript,
    pro.features.boards,
    pro.features.environments,
    pro.features.subtitlesDanmu,
  ];

  return (
    <div data-testid="settings-pane-rex-pro" className="space-y-6">
      {/* Status Card */}
      <SettingsCard padded>
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="flex items-start gap-3.5">
            <div className="flex h-12 w-12 shrink-0 items-center justify-center rounded-card bg-accent-soft text-accent">
              <CrownIcon size={24} />
            </div>
            <div className="space-y-1">
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-[16px] font-semibold text-fg">
                  {pro.statusTitle}
                </span>
                <SpecBadge tone="success">{pro.statusActive}</SpecBadge>
              </div>
              <p className="text-[14px] leading-[22px] text-fg-muted">
                {pro.statusDesc}
              </p>
            </div>
          </div>

          <Button
            variant="secondary"
            size="sm"
            rightIcon={<ChevronRightIcon size={14} />}
            onClick={() => navigatePane("pro-licensing")}
          >
            {pro.gotoLicensing}
          </Button>
        </div>
      </SettingsCard>

      {/* Desktop Capability Matrix */}
      <SettingsCard title={pro.matrixTitle}>
        {features.map((label, idx) => (
          <div
            key={idx}
            className="flex items-center justify-between gap-3 px-4 py-3"
          >
            <span className="text-[14px] text-fg">{label}</span>
            <CheckCircleFillIcon size={18} className="shrink-0 text-success" />
          </div>
        ))}
      </SettingsCard>

      {/* Banner Preference */}
      <SettingsCard>
        <SettingsRow
          title={
            locale === "zh-Hans"
              ? "隐藏应用内 PRO 推广提示"
              : "Hide in-app PRO promotion banners"
          }
          control={
            <Switch
              checked={bannerDismissed}
              loading={savingKey === "pro.bannerDismissed"}
              onChange={(v) => void updateSetting("pro.bannerDismissed", v)}
            />
          }
        />
      </SettingsCard>
    </div>
  );
}
