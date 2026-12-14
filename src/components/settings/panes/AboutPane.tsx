import { useState } from "react";
import {
  ChevronRightIcon,
  RexMark,
  TerminalIcon,
} from "@/design-system/icons";
import {
  SettingsCard,
  SettingsRow,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import { Button, SegmentedControl, SpecBadge } from "@/components/ui/Primitives";
import { Switch } from "@/components/ui/Switch";
import { useAboutInfo } from "@/data/hooks";
import { dictionaries } from "@/i18n";
import { parseAppError } from "@/lib/errors";
import { formatBytes } from "@/lib/format";
import { appCheckUpdate, appInstallUpdate, listenAppUpdateProgress } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useToastStore } from "@/stores/toastStore";
import type { AppUpdateChannel, AppUpdateCheckResult, AppUpdateProgressEvent } from "@/types/phase4";

const UPDATE_CHANNEL_KEY = "updates.channel";
const TELEMETRY_ENABLED_KEY = "telemetry.enabled";

function updateChannel(value: unknown): AppUpdateChannel | undefined {
  return value === "stable" || value === "beta" ? value : undefined;
}

/**
 * Pane 18: About Rex (Spec §9.2).
 * Calls `app_get_about_info`, displays version/Tauri/WebView2/libmpv/RexScript v0.0.6,
 * privacy/terms/OSS acknowledgements, mandatory TMDB disclaimer, and collapsible CLI/AI notes.
 */
export function AboutPane({ updateSetting, savingKey }: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const savedChannel = useAppStore((s) => s.settingsMap[UPDATE_CHANNEL_KEY]?.value);
  const savedTelemetry = useAppStore((s) => s.settingsMap[TELEMETRY_ENABLED_KEY]?.value);
  const telemetryEnabled = savedTelemetry === true;
  const t = dictionaries[locale];
  const ab = t.settingsPanes.about;
  const pushToast = useToastStore((s) => s.push);

  const { data: info } = useAboutInfo();
  const [showCliAi, setShowCliAi] = useState(false);
  const [operation, setOperation] = useState<"checking" | "installing" | null>(null);
  const [checked, setChecked] = useState<{
    channel: AppUpdateChannel;
    result: AppUpdateCheckResult;
  } | null>(null);
  const [progress, setProgress] = useState<AppUpdateProgressEvent | null>(null);
  const [failure, setFailure] = useState<string | null>(null);
  const channel = updateChannel(savedChannel) ?? updateChannel(info?.buildChannel) ?? "beta";
  const result = checked?.channel === channel ? checked.result : null;
  const busy = operation !== null || savingKey === UPDATE_CHANNEL_KEY;
  const activeProgress = progress && progress.phase !== "error" ? progress : null;
  const release = result?.status === "update_available" || result?.status === "server_unsupported"
    ? result
    : null;

  const selectChannel = (next: AppUpdateChannel) => {
    if (next === channel) return;
    setChecked(null);
    setProgress(null);
    setFailure(null);
    void updateSetting(UPDATE_CHANNEL_KEY, next);
  };

  const checkForUpdate = async () => {
    setOperation("checking");
    setChecked(null);
    setProgress(null);
    setFailure(null);
    try {
      setChecked({ channel, result: await appCheckUpdate(channel) });
    } catch (error) {
      setFailure(parseAppError(error).message);
    } finally {
      setOperation(null);
    }
  };

  const installUpdate = async () => {
    setOperation("installing");
    setProgress({ phase: "downloading", downloadedBytes: 0, totalBytes: null });
    let unlisten: (() => void) | undefined;
    try {
      unlisten = await listenAppUpdateProgress((event) => {
        setProgress(event);
        if (event.phase === "error") setFailure(event.message || ab.updateFailed);
      });
      await appInstallUpdate();
    } catch (error) {
      setFailure(parseAppError(error).message);
    } finally {
      unlisten?.();
      setChecked(null);
      setProgress(null);
      setOperation(null);
    }
  };

  const copyPortal = async (url: string) => {
    try {
      await navigator.clipboard.writeText(url);
      pushToast({ message: ab.updatePortalCopied, tone: "info" });
    } catch {
      // The link text remains selectable if WebView clipboard access is unavailable.
    }
  };

  return (
    <div data-testid="settings-pane-about" className="space-y-6">
      {/* Brand & Runtime Versions */}
      <SettingsCard padded>
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex items-center gap-4">
            <RexMark size={56} />
            <div className="space-y-1">
              <div className="flex items-center gap-2">
                <span className="text-[20px] font-bold leading-[28px] text-fg">
                  {info?.appName || "Rex for Windows"}
                </span>
                <SpecBadge accent>{info?.appVersion ? `v${info.appVersion}` : "—"}</SpecBadge>
              </div>
              <div className="text-[12px] text-fg-muted tabular-nums">
                {info?.platform ?? "windows"} · {info?.arch ?? "x86_64"}
                {info?.buildChannel ? ` · ${info.buildChannel}` : ""}
              </div>
            </div>
          </div>

          <Button
            variant="secondary"
            size="sm"
            onClick={checkForUpdate}
            disabled={busy}
            loading={operation === "checking"}
            loadingText={ab.checkingUpdates}
          >
            {ab.checkUpdates}
          </Button>
        </div>
      </SettingsCard>

      {/* Independent Port & Non-Affiliation Disclaimer */}
      <SettingsCard title={ab.portDisclaimerTitle} padded>
        <p className="text-[14px] leading-[22px] text-fg-muted">
          {ab.portDisclaimerText}
        </p>
      </SettingsCard>

      <SettingsCard>
        <SettingsRow
          title={ab.updateChannel}
          control={
            <SegmentedControl<AppUpdateChannel>
              ariaLabel={ab.updateChannel}
              size="sm"
              value={channel}
              onChange={selectChannel}
              options={[
                { value: "beta", label: ab.betaChannel, disabled: busy },
                { value: "stable", label: ab.stableChannel, disabled: busy },
              ]}
            />
          }
        />
        {(result || failure || activeProgress) && (
          <div className="space-y-3 px-4 py-3.5 text-[14px] text-fg-muted">
            {failure ? (
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div role="alert" className="min-w-0">
                  <p className="font-medium text-danger">{ab.updateFailed}</p>
                  <p className="break-words">{failure}</p>
                </div>
                <Button size="sm" disabled={busy} onClick={checkForUpdate}>{t.common.retry}</Button>
              </div>
            ) : (
              <>
                {result?.status === "up_to_date" && (
                  <p role="status">
                    {result.noReleaseInChannel ? ab.noReleaseInChannel : ab.upToDate}
                  </p>
                )}
                {result?.status === "unconfigured" && <p role="status">{ab.updateUnconfigured}</p>}
                {release && (
                  <>
                    <div className="flex flex-wrap items-center gap-2">
                      <span role="status" className="font-medium text-fg">{ab.updateAvailable}</span>
                      {release.latestVersion && <SpecBadge accent>v{release.latestVersion}</SpecBadge>}
                      {release.critical && <SpecBadge>{ab.criticalUpdate}</SpecBadge>}
                    </div>
                    {release.status === "server_unsupported" && (
                      <>
                        <p>{ab.updateServerUnsupported}</p>
                        <div className="flex flex-wrap items-center gap-3">
                          <a
                            href={release.portalUrl}
                            target="_blank"
                            rel="noopener noreferrer"
                            className="select-text text-accent underline underline-offset-2"
                          >
                            {release.portalUrl}
                          </a>
                          <Button size="sm" variant="ghost" onClick={() => void copyPortal(release.portalUrl)}>
                            {ab.copyUpdatePortal}
                          </Button>
                        </div>
                      </>
                    )}
                    {release.notes && <p className="whitespace-pre-wrap break-words">{release.notes}</p>}
                    {release.status === "update_available" && !activeProgress && (
                      <Button size="sm" variant="primary" disabled={busy} onClick={installUpdate}>
                        {ab.downloadAndInstall}
                      </Button>
                    )}
                  </>
                )}
                {activeProgress && (
                  <div className="space-y-1">
                    <div className="flex flex-wrap justify-between gap-2">
                      <span role="status">{ab.updateProgress[activeProgress.phase]}</span>
                      <span className="tabular-nums">
                        {formatBytes(String(activeProgress.downloadedBytes)) || "0 B"}
                        {activeProgress.totalBytes ? ` / ${formatBytes(String(activeProgress.totalBytes))}` : null}
                      </span>
                    </div>
                    <progress
                      aria-label={ab.updateProgress[activeProgress.phase]}
                      className="block h-1.5 w-full accent-accent"
                      max={activeProgress.totalBytes ?? undefined}
                      value={activeProgress.totalBytes ? activeProgress.downloadedBytes : undefined}
                    />
                  </div>
                )}
              </>
            )}
          </div>
        )}
      </SettingsCard>

      <SettingsCard>
        <SettingsRow
          title={ab.appVersion}
          control={
            <span className="font-mono-code text-[14px] text-fg-muted tabular-nums">
              {info?.appVersion ?? "—"}
            </span>
          }
        />
        <SettingsRow
          title={ab.tauriVersion}
          control={
            <span className="font-mono-code text-[14px] text-fg-muted tabular-nums">
              {info?.tauriVersion ?? "—"}
            </span>
          }
        />
        <SettingsRow
          title={ab.webview2Version}
          control={
            <span className="font-mono-code text-[14px] text-fg-muted tabular-nums">
              {info?.webview2Version ?? "—"}
            </span>
          }
        />
        <SettingsRow
          title={ab.libmpvVersion}
          control={
            <span className="font-mono-code text-[14px] text-fg-muted tabular-nums">
              {info?.libmpvApiVersion ?? "—"}
            </span>
          }
        />
        <SettingsRow
          title={ab.rexScriptVersion}
          control={
            <span className="font-mono-code text-[14px] text-fg-muted tabular-nums">
              v{info?.rexScriptVersion ?? "0.0.6"}
            </span>
          }
        />
      </SettingsCard>

      {/* Legal & Acknowledgements */}
      <SettingsCard title={ab.legalCard}>
        <SettingsRow
          title={ab.diagnosticTelemetry}
          description={ab.diagnosticTelemetryDesc}
          control={
            <Switch
              checked={telemetryEnabled}
              disabled={savingKey === TELEMETRY_ENABLED_KEY}
              onChange={(next) => {
                void updateSetting(TELEMETRY_ENABLED_KEY, next);
              }}
              ariaLabel={ab.diagnosticTelemetry}
            />
          }
        />
        <SettingsRow
          title={ab.privacyPolicy}
          control={
            <span className="text-[12px] text-fg-subtle">
              {locale === "zh-Hans"
                ? "本机优先存储，遥测默认关闭"
                : "Local-first storage, telemetry off by default"}
            </span>
          }
        />
        <SettingsRow
          title={ab.termsOfUse}
          control={
            <span className="text-[12px] text-fg-subtle">
              {locale === "zh-Hans"
                ? "仅用于个人合法自建片库与本地媒体"
                : "For personal lawful media libraries only"}
            </span>
          }
        />
        <SettingsRow
          title={ab.openSourceLicenses}
          control={
            <span className="text-[12px] text-fg-subtle">
              Tauri · React · libmpv · QuickJS · SQLite
            </span>
          }
        />
      </SettingsCard>

      {/* Mandatory TMDB Compliance Disclaimer */}
      <SettingsCard title={ab.tmdbDisclaimerTitle} padded>
        <p className="text-[14px] leading-[22px] text-fg-muted">
          {ab.tmdbDisclaimerText}
        </p>
      </SettingsCard>

      {/* Collapsible CLI & AI Control Section */}
      <div className="space-y-2">
        <button
          type="button"
          onClick={() => setShowCliAi((v) => !v)}
          className="inline-flex cursor-pointer items-center gap-1.5 text-[12px] font-medium text-fg-subtle hover:text-fg"
        >
          <ChevronRightIcon
            size={13}
            className={`transition-transform duration-[140ms] ${
              showCliAi ? "rotate-90" : ""
            }`}
          />
          <TerminalIcon size={13} />
          <span>{ab.cliAiCard}</span>
        </button>

        {showCliAi && (
          <SettingsCard padded>
            <p className="text-[14px] leading-[22px] text-fg-muted">
              {ab.cliAiDesc}
            </p>
          </SettingsCard>
        )}
      </div>
    </div>
  );
}
