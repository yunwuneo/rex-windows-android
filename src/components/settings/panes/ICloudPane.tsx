import { useRef, useState } from "react";
import { DownloadIcon, UploadIcon } from "@/design-system/icons";
import {
  SettingsCard,
  SettingsResetFooter,
  SettingsRow,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import { Dialog } from "@/components/ui/Dialog";
import { Button, InlineBanner } from "@/components/ui/Primitives";
import { Switch } from "@/components/ui/Switch";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { formatShortDate, formatShortTime } from "@/lib/format";
import {
  configBackupExport,
  configBackupImport,
  settingsGetAll,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useToastStore } from "@/stores/toastStore";

/**
 * Pane 3: iCloud / Local Snapshot Backup (Spec §9.2).
 * Explains Windows CloudKit boundary honestly and provides local JSON config backup export/import.
 */
export function ICloudPane({
  updateSetting,
  resetGroup,
  savingKey,
}: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const settingsMap = useAppStore((s) => s.settingsMap);
  const hydrateSettings = useAppStore((s) => s.hydrateSettings);
  const t = dictionaries[locale];
  const ic = t.settingsPanes.icloud;
  const pushToast = useToastStore((s) => s.push);

  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const [exporting, setExporting] = useState(false);
  const [importing, setImporting] = useState(false);
  const [pendingRawJson, setPendingRawJson] = useState<string | null>(null);

  const includeBoards = Boolean(
    settingsMap["sync.includeBoards"]?.value ?? true,
  );
  const includeSettings = Boolean(
    settingsMap["sync.includeSettings"]?.value ?? true,
  );
  const includeWatchState = Boolean(
    settingsMap["sync.includeWatchState"]?.value ?? true,
  );
  const [exportedAt, setExportedAt] = useState(0);
  const storedBackupAt = settingsMap["sync.lastBackupAt"]?.value;
  const lastBackupAt = Math.max(exportedAt, typeof storedBackupAt === "number" ? storedBackupAt : 0);

  const lastBackupLabel =
    typeof lastBackupAt === "number" && lastBackupAt > 0
      ? `${formatShortDate(new Date(lastBackupAt).toISOString(), locale)} ${formatShortTime(lastBackupAt, locale)}`
      : ic.neverBackedUp;

  const handleExport = async () => {
    setExporting(true);
    try {
      const dto = await configBackupExport();
      const blob = new Blob([dto.rawJson], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      const stamp = new Date(dto.exportedAt).toISOString().slice(0, 10);
      a.href = url;
      a.download = `rex-backup-${stamp}.json`;
      a.click();
      URL.revokeObjectURL(url);
      setExportedAt(dto.exportedAt);

      pushToast({ message: ic.exportSuccess, tone: "success" });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setExporting(false);
    }
  };

  const handleFilePick = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    const text = await file.text();
    setPendingRawJson(text);
  };

  const handleConfirmImport = async () => {
    if (!pendingRawJson) return;
    setImporting(true);
    try {
      const res = await configBackupImport(pendingRawJson);
      const fresh = await settingsGetAll().catch(() => null);
      if (fresh) hydrateSettings(fresh);
      setPendingRawJson(null);
      pushToast({
        message: fmt(ic.importSuccess, {
          boards: res.boardsRestored,
          settings: res.settingsRestored,
        }),
        tone: "success",
      });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setImporting(false);
    }
  };

  return (
    <div data-testid="settings-pane-icloud" className="space-y-6">
      <InlineBanner tone="info">{ic.windowsNotice}</InlineBanner>

      <SettingsCard>
        <SettingsRow
          title={ic.icloudToggle}
          description={ic.icloudUnavailable}
          control={<Switch checked={false} disabled onChange={() => {}} />}
        />
      </SettingsCard>

      <SettingsCard title={ic.backupCardTitle}>
        <SettingsRow
          title={ic.includeBoards}
          control={
            <Switch
              checked={includeBoards}
              loading={savingKey === "sync.includeBoards"}
              onChange={(v) => void updateSetting("sync.includeBoards", v)}
            />
          }
        />
        <SettingsRow
          title={ic.includeSettings}
          control={
            <Switch
              checked={includeSettings}
              loading={savingKey === "sync.includeSettings"}
              onChange={(v) => void updateSetting("sync.includeSettings", v)}
            />
          }
        />
        <SettingsRow
          title={ic.includeWatchState}
          control={
            <Switch
              checked={includeWatchState}
              loading={savingKey === "sync.includeWatchState"}
              onChange={(v) => void updateSetting("sync.includeWatchState", v)}
            />
          }
        />
        <SettingsRow
          title={ic.lastBackup}
          control={
            <span className="text-[14px] text-fg-muted tabular-nums">
              {lastBackupLabel}
            </span>
          }
        />
        <div className="flex flex-wrap items-center gap-2.5 px-4 py-3.5">
          <Button
            variant="primary"
            size="sm"
            loading={exporting}
            leftIcon={<DownloadIcon size={14} />}
            onClick={() => void handleExport()}
          >
            {ic.exportBtn}
          </Button>
          <input
            ref={fileInputRef}
            type="file"
            accept=".json,application/json"
            onChange={(e) => void handleFilePick(e)}
            className="hidden"
          />
          <Button
            variant="secondary"
            size="sm"
            loading={importing}
            leftIcon={<UploadIcon size={14} />}
            onClick={() => fileInputRef.current?.click()}
          >
            {ic.importBtn}
          </Button>
        </div>
      </SettingsCard>

      <SettingsResetFooter group="sync" onReset={resetGroup} />

      <Dialog
        open={Boolean(pendingRawJson)}
        onClose={() => setPendingRawJson(null)}
        busy={importing}
        width={440}
        title={ic.importBtn}
        footer={
          <>
            <div />
            <div className="flex items-center gap-2">
              <Button
                variant="ghost"
                size="sm"
                onClick={() => setPendingRawJson(null)}
              >
                {t.common.cancel}
              </Button>
              <Button
                variant="primary"
                size="sm"
                loading={importing}
                onClick={() => void handleConfirmImport()}
              >
                {t.common.save}
              </Button>
            </div>
          </>
        }
      >
        <p className="text-[14px] leading-[22px] text-fg-muted">
          {locale === "zh-Hans"
            ? "确认从此本地 JSON 快照恢复设置与首页画板配置？凭据不会包含在快照内，既有敏感密码保持不变。"
            : "Restore settings and home boards from this local JSON snapshot? Credentials are never exported and existing secrets remain untouched."}
        </p>
      </Dialog>
    </div>
  );
}
