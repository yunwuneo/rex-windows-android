import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  SettingsCard,
  SettingsRow,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import {
  Button,
  StatusPill,
  TextField,
} from "@/components/ui/Primitives";
import { SegmentedControl } from "@/components/ui/SegmentedControl";
import { Switch } from "@/components/ui/Switch";
import { useServiceConfig } from "@/data/hooks";
import { qk } from "@/data/keys";
import { dictionaries } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import {
  serviceConfigDelete,
  serviceConfigTest,
  serviceConfigUpsert,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useToastStore } from "@/stores/toastStore";

type AuthMode = "token" | "password";

/**
 * Pane 14: Self-Hosted Subscriptions Service (Spec §9.2 & P4-B2).
 * Persists via `service_configs('self_hosted_sub')` + SecretStore with OTP verification.
 */
export function SelfHostedSubPane(_props: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const sh = t.settingsPanes.selfHostedSub;
  const common = t.settingsPanes.common;
  const pushToast = useToastStore((s) => s.push);
  const qc = useQueryClient();

  const { data: cfg } = useServiceConfig("self_hosted_sub");

  const [enabled, setEnabled] = useState(false);
  const [serverUrl, setServerUrl] = useState("");
  const [authType, setAuthType] = useState<AuthMode>("token");
  const [username, setUsername] = useState("");
  const [secretInput, setSecretInput] = useState("");
  const [otpCode, setOtpCode] = useState("");
  const [syncUnsubscribe, setSyncUnsubscribe] = useState(false);
  const [verified, setVerified] = useState(false);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);

  useEffect(() => {
    if (!cfg) {
      setEnabled(false);
      setVerified(false);
      return;
    }
    setEnabled(cfg.config.enabled === true);
    setServerUrl(String(cfg.config.serverUrl ?? ""));
    setAuthType(cfg.config.authType === "token" ? "token" : "password");
    setUsername(String(cfg.config.username ?? ""));
    setSyncUnsubscribe(Boolean(cfg.config.removeOnUnsubscribe ?? false));
    setVerified(Boolean(cfg.config.lastVerifiedAt));
  }, [cfg]);

  const handleSave = async (nextOverrides?: {
    enabled?: boolean;
    syncUnsubscribe?: boolean;
  }) => {
    setSaving(true);
    try {
      const hasSecret = secretInput.trim().length > 0;
      await serviceConfigUpsert({
        serviceId: "self_hosted_sub",
        serviceKind: "self_hosted_sub",
        config: {
          enabled: nextOverrides?.enabled ?? enabled,
          serverUrl: serverUrl.trim(),
          authType,
          username: authType === "password" ? username.trim() : undefined,
          removeOnUnsubscribe: nextOverrides?.syncUnsubscribe ?? syncUnsubscribe,
          requireOtp: cfg?.config.requireOtp,
          lastVerifiedAt: cfg?.config.lastVerifiedAt,
        },
        secretAction: hasSecret ? "set" : "keep",
        secretValue: hasSecret ? secretInput.trim() : undefined,
        expectedRev: cfg?.rev,
      });
      setSecretInput("");
      await qc.invalidateQueries({
        queryKey: qk.serviceConfig("self_hosted_sub"),
      });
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

  const handleVerify = async () => {
    setTesting(true);
    try {
      const res = await serviceConfigTest(
        "self_hosted_sub",
        otpCode.trim() || undefined,
      );
      setVerified(res.ok);
      pushToast({
        message: res.ok
          ? `${common.testSuccess}${res.latencyMs ? ` (${res.latencyMs} ms)` : ""}`
          : res.message || common.testFailed,
        tone: res.ok ? "success" : "danger",
      });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setTesting(false);
    }
  };

  const handleDisconnect = async () => {
    setSaving(true);
    try {
      await serviceConfigDelete("self_hosted_sub");
      setEnabled(false);
      setServerUrl("");
      setUsername("");
      setSecretInput("");
      setOtpCode("");
      setVerified(false);
      await qc.invalidateQueries({
        queryKey: qk.serviceConfig("self_hosted_sub"),
      });
      pushToast({ message: sh.disconnectBtn, tone: "info" });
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
    <div
      data-testid="settings-pane-self-hosted-subscriptions"
      className="space-y-6"
    >
      <SettingsCard>
        <SettingsRow
          title={sh.enabledLabel}
          control={
            <Switch
              checked={enabled}
              loading={saving}
              onChange={(v) => {
                setEnabled(v);
                if (serverUrl.trim()) {
                  void handleSave({ enabled: v });
                }
              }}
            />
          }
        />
      </SettingsCard>

      <SettingsCard
        title={sh.connectionCard}
        headerAction={
          <StatusPill
            status={verified ? "connected" : "notConnected"}
            label={verified ? t.status.connected : t.status.notConnected}
          />
        }
        padded
      >
        <TextField
          type="url"
          label={sh.endpointUrl}
          value={serverUrl}
          onChange={(e) => setServerUrl(e.target.value)}
          placeholder="https://subs.example.com"
        />

        <div className="space-y-1.5">
          <div className="text-[14px] font-medium text-fg">{sh.authMode}</div>
          <SegmentedControl<AuthMode>
            size="sm"
            value={authType}
            onChange={setAuthType}
            options={[
              { value: "token", label: sh.authToken },
              { value: "password", label: sh.authPassword },
            ]}
          />
        </div>

        {authType === "password" && (
          <TextField
            label={sh.username}
            value={username}
            onChange={(e) => setUsername(e.target.value)}
          />
        )}

        <TextField
          type="password"
          label={sh.secretLabel}
          value={secretInput}
          onChange={(e) => setSecretInput(e.target.value)}
          placeholder={
            cfg?.hasSecret
              ? (authType === "token" && cfg.config.authType === "token" ? cfg.maskedHint : null) || common.secretSaved
              : common.secretPlaceholder
          }
        />

        <TextField
          label={sh.otpLabel}
          value={otpCode}
          onChange={(e) => setOtpCode(e.target.value)}
          placeholder={sh.otpPlaceholder}
          className="tabular-nums"
        />

        <div className="flex flex-wrap items-center gap-2 pt-1">
          <Button
            variant="primary"
            size="sm"
            loading={saving}
            disabled={!serverUrl.trim()}
            onClick={() => void handleSave()}
          >
            {t.common.save}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            loading={testing}
            disabled={!cfg}
            onClick={() => void handleVerify()}
          >
            {sh.verifyBtn}
          </Button>
          {cfg && (
            <Button
              variant="danger"
              size="sm"
              disabled={saving}
              onClick={() => void handleDisconnect()}
            >
              {sh.disconnectBtn}
            </Button>
          )}
        </div>
      </SettingsCard>

      <SettingsCard title={sh.syncCard}>
        <SettingsRow
          title={sh.syncUnsubscribe}
          control={
            <Switch
              checked={syncUnsubscribe}
              disabled={!cfg || saving}
              onChange={(v) => {
                setSyncUnsubscribe(v);
                void handleSave({ syncUnsubscribe: v });
              }}
            />
          }
        />
      </SettingsCard>
    </div>
  );
}
