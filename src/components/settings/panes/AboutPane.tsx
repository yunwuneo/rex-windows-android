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
import { Button, SpecBadge } from "@/components/ui/Primitives";
import { useAboutInfo } from "@/data/hooks";
import { dictionaries } from "@/i18n";
import { useAppStore } from "@/stores/appStore";
import { useToastStore } from "@/stores/toastStore";

/**
 * Pane 18: About Rex (Spec §9.2).
 * Calls `app_get_about_info`, displays version/Tauri/WebView2/libmpv/RexScript v0.0.6,
 * privacy/terms/OSS acknowledgements, mandatory TMDB disclaimer, and collapsible CLI/AI notes.
 */
export function AboutPane(_props: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const ab = t.settingsPanes.about;
  const pushToast = useToastStore((s) => s.push);

  const { data: info } = useAboutInfo();
  const [showCliAi, setShowCliAi] = useState(false);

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
                <SpecBadge accent>v{info?.appVersion || "0.4.0"}</SpecBadge>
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
            onClick={() => pushToast({ message: ab.upToDate, tone: "info" })}
          >
            {ab.checkUpdates}
          </Button>
        </div>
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
          title={ab.privacyPolicy}
          control={
            <span className="text-[12px] text-fg-subtle">
              {locale === "zh-Hans"
                ? "本机优先存储，无第三方遥测"
                : "Local-first storage, no third-party telemetry"}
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
