import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { PlusIcon, TrashIcon } from "@/design-system/icons";
import {
  SettingsCard,
  SettingsRow,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import { Dialog } from "@/components/ui/Dialog";
import {
  Button,
  IconButton,
  InlineBanner,
  SpecBadge,
  TextField,
} from "@/components/ui/Primitives";
import { Select } from "@/components/ui/Select";
import { Switch } from "@/components/ui/Switch";
import { useCatalogs, useServiceConfigs } from "@/data/hooks";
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
import type { ServiceConfigDto } from "@/types/phase4";

/**
 * Pane 13: Reverse Proxy (Spec §9.2 & P4-B2).
 * Master toggle (`proxy.enabled`), isolation security banner, CRUD & test for `service_configs('proxy:<uuid>')`,
 * and per-catalog media server binding selector.
 */
export function ReverseProxyPane({
  updateSetting,
  savingKey,
}: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const settingsMap = useAppStore((s) => s.settingsMap);
  const t = dictionaries[locale];
  const rp = t.settingsPanes.reverseProxy;
  const common = t.settingsPanes.common;
  const pushToast = useToastStore((s) => s.push);
  const qc = useQueryClient();

  const proxyEnabled = Boolean(settingsMap["proxy.enabled"]?.value ?? false);
  const { data: proxies = [] } = useServiceConfigs("reverse_proxy");
  const { data: catalogs = [] } = useCatalogs();

  const [dialogOpen, setDialogOpen] = useState(false);
  const [editing, setEditing] = useState<ServiceConfigDto<"reverse_proxy"> | null>(null);
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [applyToExternal, setApplyToExternal] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);

  const openAddDialog = () => {
    setEditing(null);
    setName("");
    setUrl("");
    setUsername("");
    setPassword("");
    setApplyToExternal(false);
    setDialogOpen(true);
  };

  const openEditDialog = (item: ServiceConfigDto<"reverse_proxy">) => {
    setEditing(item);
    setName(String(item.config.name ?? ""));
    setUrl(String(item.config.proxyUrl ?? ""));
    setUsername(String(item.config.username ?? ""));
    setPassword("");
    setApplyToExternal(Boolean(item.config.applyToExternal));
    setDialogOpen(true);
  };

  const handleSaveProxy = async () => {
    if (!name.trim() || !url.trim()) return;
    setBusyId("save");
    try {
      const id = editing?.serviceId ?? `proxy:${crypto.randomUUID()}`;
      const existingCatalogIds = editing?.config.boundCatalogIds ?? [];
      await serviceConfigUpsert({
        serviceId: id,
        serviceKind: "reverse_proxy",
        config: {
          name: name.trim(),
          proxyUrl: url.trim(),
          enabled: editing?.config.enabled ?? true,
          applyToExternal,
          username: username.trim() || undefined,
          boundCatalogIds: existingCatalogIds,
        },
        secretAction: password.trim() ? "set" : "keep",
        secretValue: password.trim() || undefined,
        expectedRev: editing?.rev,
      });
      await qc.invalidateQueries({
        queryKey: qk.serviceConfigs("reverse_proxy"),
      });
      setDialogOpen(false);
      pushToast({ message: common.savedToast, tone: "success" });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusyId(null);
    }
  };

  const handleDeleteProxy = async (serviceId: string) => {
    setBusyId(serviceId);
    try {
      await serviceConfigDelete(serviceId);
      await qc.invalidateQueries({
        queryKey: qk.serviceConfigs("reverse_proxy"),
      });
      pushToast({ message: t.common.delete, tone: "info" });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusyId(null);
    }
  };

  const handleTestProxy = async (serviceId: string) => {
    setBusyId(`test:${serviceId}`);
    try {
      const res = await serviceConfigTest(serviceId);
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
      setBusyId(null);
    }
  };

  const getBoundProxyId = (catalogId: string): string => {
    const found = proxies.find(
      (p) =>
        p.config.boundCatalogIds?.includes(catalogId),
    );
    return found?.serviceId ?? "";
  };

  const handleBindCatalog = async (catalogId: string, nextProxyId: string) => {
    setBusyId(`bind:${catalogId}`);
    try {
      for (const p of proxies) {
        const curIds = p.config.boundCatalogIds ?? [];
        const has = curIds.includes(catalogId);
        const shouldHave = p.serviceId === nextProxyId;
        if (has === shouldHave) continue;
        const updatedIds = shouldHave
          ? [...curIds, catalogId]
          : curIds.filter((c) => c !== catalogId);
        await serviceConfigUpsert({
          serviceId: p.serviceId,
          serviceKind: "reverse_proxy",
          config: {
            name: p.config.name,
            proxyUrl: p.config.proxyUrl,
            username: p.config.username,
            enabled: p.config.enabled,
            applyToExternal: p.config.applyToExternal,
            boundCatalogIds: updatedIds,
          },
          secretAction: "keep",
          expectedRev: p.rev,
        });
      }
      await qc.invalidateQueries({
        queryKey: qk.serviceConfigs("reverse_proxy"),
      });
      pushToast({ message: common.savedToast, tone: "success" });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusyId(null);
    }
  };

  return (
    <div data-testid="settings-pane-reverse-proxy" className="space-y-6">
      <SettingsCard>
        <SettingsRow
          title={rp.enabledLabel}
          control={
            <Switch
              checked={proxyEnabled}
              loading={savingKey === "proxy.enabled"}
              onChange={(v) => void updateSetting("proxy.enabled", v)}
            />
          }
        />
      </SettingsCard>

      <InlineBanner tone="warning">{rp.securityBanner}</InlineBanner>

      {/* Proxy Routes List */}
      <SettingsCard
        title={rp.listCard}
        headerAction={
          <Button
            variant="secondary"
            size="sm"
            leftIcon={<PlusIcon size={14} />}
            onClick={openAddDialog}
          >
            {rp.addProxy}
          </Button>
        }
      >
        {proxies.length === 0 ? (
          <div className="px-4 py-6 text-center text-[14px] text-fg-muted">
            {rp.emptyProxies}
          </div>
        ) : (
          proxies.map((p) => (
            <div
              key={p.serviceId}
              className="flex flex-wrap items-center justify-between gap-3 px-4 py-3"
            >
              <div className="min-w-0">
                <div className="flex items-center gap-2">
                  <span className="truncate text-[14px] font-semibold text-fg">
                    {String(p.config.name ?? p.serviceId)}
                  </span>
                  {p.config.applyToExternal && (
                    <SpecBadge tone="accent">{rp.externalBadge}</SpecBadge>
                  )}
                  {p.hasSecret && <SpecBadge>{common.secretSaved}</SpecBadge>}
                </div>
                <div className="font-mono-code truncate text-[12px] text-fg-muted">
                  {String(p.config.proxyUrl ?? "")}
                </div>
              </div>
              <div className="flex items-center gap-1.5">
                <Button
                  variant="ghost"
                  size="sm"
                  loading={busyId === `test:${p.serviceId}`}
                  onClick={() => void handleTestProxy(p.serviceId)}
                >
                  {common.testConnection}
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => openEditDialog(p)}
                >
                  {t.common.edit}
                </Button>
                <IconButton
                  size="sm"
                  variant="ghost"
                  disabled={busyId === p.serviceId}
                  label={t.common.delete}
                  onClick={() => void handleDeleteProxy(p.serviceId)}
                >
                  <TrashIcon size={14} className="text-danger" />
                </IconButton>
              </div>
            </div>
          ))
        )}
      </SettingsCard>

      {/* Media Server Bindings */}
      {catalogs.length > 0 && (
        <SettingsCard title={rp.bindingsCard}>
          {catalogs.map((cat) => (
            <SettingsRow
              key={cat.id}
              title={cat.name || "Drivemby"}
              description={cat.serverUrl}
              control={
                <Select
                  size="sm"
                  disabled={!proxyEnabled || busyId === `bind:${cat.id}`}
                  value={getBoundProxyId(cat.id)}
                  options={[
                    { value: "", label: rp.directConnection },
                    ...proxies.map((p) => ({
                      value: p.serviceId,
                      label: String(p.config.name ?? p.serviceId),
                    })),
                  ]}
                  onChange={(val) => void handleBindCatalog(cat.id, val)}
                />
              }
            />
          ))}
        </SettingsCard>
      )}

      {/* Add / Edit Proxy Dialog */}
      <Dialog
        open={dialogOpen}
        onClose={() => setDialogOpen(false)}
        busy={busyId === "save"}
        width={480}
        title={editing ? t.common.edit : rp.addProxy}
        footer={
          <>
            <div />
            <div className="flex items-center gap-2">
              <Button
                variant="ghost"
                size="sm"
                onClick={() => setDialogOpen(false)}
              >
                {t.common.cancel}
              </Button>
              <Button
                variant="primary"
                size="sm"
                loading={busyId === "save"}
                disabled={!name.trim() || !url.trim()}
                onClick={() => void handleSaveProxy()}
              >
                {t.common.save}
              </Button>
            </div>
          </>
        }
      >
        <div className="space-y-3.5">
          <TextField
            label={rp.nameLabel}
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="HK Reverse Proxy"
          />
          <TextField
            type="url"
            label={rp.urlLabel}
            value={url}
            onChange={(e) => setUrl(e.target.value)}
            placeholder={rp.urlPlaceholder}
          />
          <TextField
            label={rp.usernameLabel}
            value={username}
            onChange={(e) => setUsername(e.target.value)}
          />
          <TextField
            type="password"
            label={rp.passwordLabel}
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            placeholder={
              editing?.hasSecret
                ? common.secretSaved
                : common.secretPlaceholder
            }
          />
          <Switch
            checked={applyToExternal}
            onChange={setApplyToExternal}
            label={rp.applyToExternalLabel}
            description={rp.applyToExternalDesc}
          />
        </div>
      </Dialog>
    </div>
  );
}
