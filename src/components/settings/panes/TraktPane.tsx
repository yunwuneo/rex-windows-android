import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  SettingsCard,
  SettingsRow,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import {
  Button,
  InlineBanner,
  StatusPill,
  TextField,
} from "@/components/ui/Primitives";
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

/**
 * Pane 4: Trakt Integration (Spec §9.2 & P4-B2).
 * All config & tokens persist via `service_configs('trakt')` + SecretStore.
 */
export function TraktPane(_props: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const tr = t.settingsPanes.trakt;
  const common = t.settingsPanes.common;
  const pushToast = useToastStore((s) => s.push);
  const qc = useQueryClient();

  const { data: cfg } = useServiceConfig("trakt");

  const [username, setUsername] = useState("");
  const [tokenInput, setTokenInput] = useState("");
  const [scrobble, setScrobble] = useState(true);
  const [watched, setWatched] = useState(true);
  const [watchlist, setWatchlist] = useState(false);
  const [favorites, setFavorites] = useState(false);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);

  useEffect(() => {
    if (!cfg) return;
    setUsername(String(cfg.config.username ?? ""));
    setScrobble(Boolean(cfg.config.scrobblePlayback ?? true));
    setWatched(Boolean(cfg.config.syncPlayed ?? true));
    setWatchlist(Boolean(cfg.config.syncWatchlist ?? false));
    setFavorites(Boolean(cfg.config.syncFavorites ?? false));
  }, [cfg]);

  const isConnected = Boolean(cfg?.hasSecret);

  const saveConfig = async (overrides?: {
    scrobble?: boolean;
    watched?: boolean;
    watchlist?: boolean;
    favorites?: boolean;
  }) => {
    setSaving(true);
    try {
      const hasNewToken = tokenInput.trim().length > 0;
      await serviceConfigUpsert({
        serviceId: "trakt",
        serviceKind: "trakt",
        config: {
          username: username.trim(),
          enabled: cfg?.config.enabled ?? true,
          lastSyncedAt: cfg?.config.lastSyncedAt,
          scrobblePlayback: overrides?.scrobble ?? scrobble,
          syncPlayed: overrides?.watched ?? watched,
          syncWatchlist: overrides?.watchlist ?? watchlist,
          syncFavorites: overrides?.favorites ?? favorites,
        },
        secretAction: hasNewToken ? "set" : "keep",
        secretValue: hasNewToken ? tokenInput.trim() : undefined,
        expectedRev: cfg?.rev,
      });
      setTokenInput("");
      await qc.invalidateQueries({ queryKey: qk.serviceConfig("trakt") });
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

  const handleDisconnect = async () => {
    setSaving(true);
    try {
      await serviceConfigDelete("trakt");
      setTokenInput("");
      await qc.invalidateQueries({ queryKey: qk.serviceConfig("trakt") });
      pushToast({ message: tr.disconnectBtn, tone: "info" });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setSaving(false);
    }
  };

  const handleTest = async () => {
    setTesting(true);
    try {
      const res = await serviceConfigTest("trakt");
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

  return (
    <div data-testid="settings-pane-trakt" className="space-y-6">
      <SettingsCard
        title={tr.connectionTitle}
        headerAction={
          <StatusPill
            status={isConnected ? "connected" : "notConnected"}
            label={isConnected ? t.status.connected : t.status.notConnected}
          />
        }
        padded
      >
        <TextField
          label={tr.usernameLabel}
          value={username}
          onChange={(e) => setUsername(e.target.value)}
          placeholder={tr.usernameLabel}
        />

        <TextField
          type="password"
          label={tr.tokenLabel}
          value={tokenInput}
          onChange={(e) => setTokenInput(e.target.value)}
          placeholder={
            isConnected ? common.secretSaved : common.secretPlaceholder
          }
        />

        <div className="flex flex-wrap items-center gap-2">
          <Button
            variant="primary"
            size="sm"
            loading={saving}
            onClick={() => void saveConfig()}
          >
            {isConnected ? t.common.save : tr.connectBtn}
          </Button>
          {isConnected && (
            <>
              <Button
                variant="secondary"
                size="sm"
                loading={testing}
                onClick={() => void handleTest()}
              >
                {common.testConnection}
              </Button>
              <Button
                variant="danger"
                size="sm"
                disabled={saving}
                onClick={() => void handleDisconnect()}
              >
                {tr.disconnectBtn}
              </Button>
            </>
          )}
        </div>
      </SettingsCard>

      {!isConnected && <InlineBanner tone="info">{tr.needConnectHint}</InlineBanner>}

      <SettingsCard title={tr.scopesTitle}>
        <SettingsRow
          title={tr.scrobble}
          control={
            <Switch
              checked={scrobble}
              disabled={!isConnected || saving}
              onChange={(v) => {
                setScrobble(v);
                void saveConfig({ scrobble: v });
              }}
            />
          }
        />
        <SettingsRow
          title={tr.watched}
          control={
            <Switch
              checked={watched}
              disabled={!isConnected || saving}
              onChange={(v) => {
                setWatched(v);
                void saveConfig({ watched: v });
              }}
            />
          }
        />
        <SettingsRow
          title={tr.watchlist}
          control={
            <Switch
              checked={watchlist}
              disabled={!isConnected || saving}
              onChange={(v) => {
                setWatchlist(v);
                void saveConfig({ watchlist: v });
              }}
            />
          }
        />
        <SettingsRow
          title={tr.favorites}
          control={
            <Switch
              checked={favorites}
              disabled={!isConnected || saving}
              onChange={(v) => {
                setFavorites(v);
                void saveConfig({ favorites: v });
              }}
            />
          }
        />
      </SettingsCard>
    </div>
  );
}
