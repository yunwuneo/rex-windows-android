import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { CopyIcon } from "@/design-system/icons";
import {
  SettingsCard,
  SettingsRow,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import {
  Button,
  IconButton,
  SpecBadge,
  TextField,
} from "@/components/ui/Primitives";
import { useAboutInfo, useServiceConfig } from "@/data/hooks";
import { qk } from "@/data/keys";
import { dictionaries } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { serviceConfigUpsert } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useToastStore } from "@/stores/toastStore";

/**
 * Pane 15: PRO & Licensing (Spec §9.2 & P4-B2).
 * Real local Windows device metadata, desktop license status, license key redemption via
 * `service_configs('pro_license')`, and honest order history empty state.
 */
export function ProLicensingPane(_props: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const pl = t.settingsPanes.proLicensing;
  const common = t.settingsPanes.common;
  const pushToast = useToastStore((s) => s.push);
  const qc = useQueryClient();

  const { data: about } = useAboutInfo();
  const { data: licenseCfg } = useServiceConfig("pro_license");

  const [licenseKey, setLicenseKey] = useState("");
  const [saving, setSaving] = useState(false);

  const deviceId = about?.deviceId ?? "—";
  const deviceName = about?.deviceName ?? "Windows Desktop";

  const handleRedeem = async () => {
    const trimmed = licenseKey.trim();
    if (!trimmed) return;
    setSaving(true);
    try {
      await serviceConfigUpsert({
        serviceId: "pro_license",
        serviceKind: "pro_license",
        config: { ...licenseCfg?.config, activatedAt: Date.now() },
        secretAction: "set",
        secretValue: trimmed,
        expectedRev: licenseCfg?.rev,
      });
      setLicenseKey("");
      await qc.invalidateQueries({ queryKey: qk.serviceConfig("pro_license") });
      pushToast({ message: common.savedToast, tone: "success" });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setSaving(false);
    }
  };

  return (
    <div data-testid="settings-pane-pro-licensing" className="space-y-6">
      <SettingsCard title={pl.deviceCard}>
        <SettingsRow
          title={pl.deviceName}
          control={
            <span className="text-[14px] font-medium text-fg">
              {deviceName}
            </span>
          }
        />
        <SettingsRow
          title={pl.deviceId}
          control={
            <div className="flex items-center gap-1.5">
              <code className="font-mono-code text-[12px] text-fg-muted tabular-nums">
                {deviceId.length > 18
                  ? `${deviceId.slice(0, 8)}…${deviceId.slice(-6)}`
                  : deviceId}
              </code>
              {deviceId !== "—" && (
                <IconButton
                  size="sm"
                  variant="ghost"
                  label={t.common.copy}
                  onClick={() => {
                    void navigator.clipboard?.writeText(deviceId);
                    pushToast({ message: t.common.copied, tone: "info" });
                  }}
                >
                  <CopyIcon size={13} />
                </IconButton>
              )}
            </div>
          }
        />
        <SettingsRow
          title={pl.statusLabel}
          control={<SpecBadge tone="success">{pl.desktopFullBadge}</SpecBadge>}
        />
      </SettingsCard>

      <SettingsCard title={pl.licenseCard} padded>
        <TextField
          type="password"
          label={pl.licenseKeyLabel}
          value={licenseKey}
          onChange={(e) => setLicenseKey(e.target.value)}
          placeholder={
            licenseCfg?.hasSecret
              ? licenseCfg.maskedHint || common.secretSaved
              : "REX-XXXX-XXXX-XXXX"
          }
        />
        <div className="flex items-center gap-2">
          <Button
            variant="primary"
            size="sm"
            loading={saving}
            disabled={!licenseKey.trim()}
            onClick={() => void handleRedeem()}
          >
            {pl.redeemBtn}
          </Button>
          {licenseCfg?.hasSecret && (
            <SpecBadge tone="success">{common.secretSaved}</SpecBadge>
          )}
        </div>
      </SettingsCard>

      <SettingsCard title={pl.ordersCard} padded>
        <p className="text-[14px] leading-[22px] text-fg-muted">
          {pl.ordersEmpty}
        </p>
      </SettingsCard>
    </div>
  );
}
