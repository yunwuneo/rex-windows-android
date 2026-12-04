import {
  Bell,
  ChevronLeft,
  ChevronRight,
  Cloud,
  Cpu,
  Crown,
  Database,
  Globe,
  HardDrive,
  Info,
  KeyRound,
  Keyboard,
  Layers,
  MessageSquare,
  Palette,
  Play,
  Puzzle,
  RefreshCw,
  Server,
  Sliders,
  Sparkles,
  Subtitles,
} from "lucide-react";
import { useEffect, useState, type ComponentType } from "react";
import { ModulesSettingsPane } from "@/components/settings/ModulesSettingsPane";
import { InlineBanner } from "@/components/ui/Primitives";
import { ToastContainer } from "@/components/ui/ToastContainer";
import { dictionaries, type Dictionary } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { isTauriRuntime, settingsGetAll, settingsSet } from "@/lib/tauri";
import {
  useAppStore,
  type SettingsPaneId,
  type ThemeMode,
} from "@/stores/appStore";
import { useToastStore } from "@/stores/toastStore";
import type { AllowedSettingKey } from "@/types/phase1";

interface SettingsItemSpec {
  id: SettingsPaneId;
  icon: ComponentType<{ size?: number; className?: string }>;
}

interface SettingsGroupSpec {
  id: keyof Dictionary["settings"]["groups"];
  items: SettingsItemSpec[];
}

/**
 * 6 groups / 18 pages strictly aligned with docs/specs/03-ui-ux-and-player.md §4.
 */
const SETTINGS_GROUPS: SettingsGroupSpec[] = [
  {
    id: "general",
    items: [
      { id: "rex-pro", icon: Crown },
      { id: "cache", icon: HardDrive },
      { id: "icloud", icon: Cloud },
      { id: "trakt", icon: RefreshCw },
    ],
  },
  {
    id: "playbackExperience",
    items: [
      { id: "playback", icon: Play },
      { id: "picture-sound", icon: Sliders },
      { id: "controls", icon: Keyboard },
      { id: "ai-subtitles", icon: Subtitles },
    ],
  },
  {
    id: "appPreferences",
    items: [
      { id: "aggregated-data", icon: Database },
      { id: "modules", icon: Puzzle },
      { id: "interface", icon: Palette },
    ],
  },
  {
    id: "services",
    items: [
      { id: "episode-reminders", icon: Bell },
      { id: "reverse-proxy", icon: Globe },
      { id: "self-hosted-subscriptions", icon: Server },
    ],
  },
  {
    id: "app",
    items: [
      { id: "pro-licensing", icon: KeyRound },
      { id: "feedback", icon: MessageSquare },
      { id: "onboarding", icon: Sparkles },
    ],
  },
  {
    id: "about",
    items: [{ id: "about", icon: Info }],
  },
];

export function SettingsWindow() {
  const {
    locale,
    theme,
    settingsMap,
    activeSettingsPane,
    setActiveSettingsPane,
    setTheme,
    setLocale,
    hydrateSettings,
    applySettingEvent,
  } = useAppStore();
  const pushToast = useToastStore((s) => s.push);
  const t = dictionaries[locale];

  const [history, setHistory] = useState<SettingsPaneId[]>([
    activeSettingsPane,
  ]);
  const [historyIndex, setHistoryIndex] = useState(0);
  const [savingKey, setSavingKey] = useState<string | null>(null);
  const [showDiagnostics, setShowDiagnostics] = useState(false);
  const [volumeDraft, setVolumeDraft] = useState<number | null>(null);

  // Hydrate settings directly on mount
  useEffect(() => {
    if (!isTauriRuntime()) return;
    void settingsGetAll()
      .then((records) => hydrateSettings(records))
      .catch(() => {});
  }, [hydrateSettings]);

  const updateSetting = async (key: AllowedSettingKey, value: unknown) => {
    if (!isTauriRuntime()) {
      applySettingEvent(key, value, (settingsMap[key]?.rev ?? 0) + 1);
      return;
    }
    setSavingKey(key);
    try {
      const expectedRev = settingsMap[key]?.rev;
      const rec = await settingsSet({ key, value, expectedRev });
      applySettingEvent(rec.key, rec.value, rec.rev);
    } catch (err) {
      const parsed = parseAppError(err);
      if (parsed.code === "storage.conflict") {
        // Optimistic lock mismatch -> reload authoritative values from Rust SQLite
        const fresh = await settingsGetAll().catch(() => null);
        if (fresh) hydrateSettings(fresh);
        pushToast({
          message: t.settings.interfacePreview.conflictReloaded,
          tone: "warning",
        });
      } else {
        pushToast({
          message: getLocalizedErrorMessage(parsed, locale),
          tone: "danger",
        });
      }
    } finally {
      setSavingKey(null);
    }
  };

  const selectPane = (pane: SettingsPaneId) => {
    if (pane === activeSettingsPane) return;
    const nextHistory = history.slice(0, historyIndex + 1);
    nextHistory.push(pane);
    setHistory(nextHistory);
    setHistoryIndex(nextHistory.length - 1);
    setActiveSettingsPane(pane);
  };

  const canGoBack = historyIndex > 0;
  const canGoForward = historyIndex < history.length - 1;

  const goBack = () => {
    if (!canGoBack) return;
    const nextIndex = historyIndex - 1;
    setHistoryIndex(nextIndex);
    setActiveSettingsPane(history[nextIndex]);
  };

  const goForward = () => {
    if (!canGoForward) return;
    const nextIndex = historyIndex + 1;
    setHistoryIndex(nextIndex);
    setActiveSettingsPane(history[nextIndex]);
  };

  const activeGroup = SETTINGS_GROUPS.find((group) =>
    group.items.some((item) => item.id === activeSettingsPane),
  );
  const activeMeta = t.settings.items[activeSettingsPane];

  const defaultVolume = Number(
    settingsMap["player.defaultVolume"]?.value ?? 80,
  );
  const displayedVolume = volumeDraft ?? defaultVolume;
  const commitVolumeDraft = (val: number) => {
    const clamped = Math.max(0, Math.min(100, Math.round(val)));
    setVolumeDraft(null);
    if (clamped !== defaultVolume) {
      void updateSetting("player.defaultVolume", clamped);
    }
  };
  const hwdec = String(settingsMap["player.hwdec"]?.value ?? "auto");
  const autoSkipIntro = Boolean(
    settingsMap["player.autoSkipIntro"]?.value ?? false,
  );
  const autoSkipCredits = Boolean(
    settingsMap["player.autoSkipCredits"]?.value ?? false,
  );
  const smbDirectUncFallback = Boolean(
    settingsMap["player.smbDirectUncFallback"]?.value ?? false,
  );

  return (
    <div className="flex h-full w-full overflow-hidden bg-page text-fg">
      {/* Left 228px Settings Sidebar */}
      <aside
        className="flex h-full shrink-0 flex-col border-r border-line bg-surface"
        style={{ width: "var(--settings-sidebar)" }}
      >
        <div
          data-tauri-drag-region
          className="flex shrink-0 items-center justify-between border-b border-line px-4"
          style={{ height: "var(--topbar-height)" }}
        >
          <span className="text-[14px] font-semibold">
            {t.settings.windowTitle}
          </span>
          <span className="text-[11px] text-fg-subtle tabular-nums">
            6 / 18
          </span>
        </div>

        <nav className="rex-scroll flex-1 space-y-4 px-2 py-3">
          {SETTINGS_GROUPS.map((group) => {
            const groupLabel = t.settings.groups[group.id];
            return (
              <div key={group.id} className="space-y-0.5">
                {groupLabel && (
                  <div className="px-2.5 pb-1 text-[11px] font-semibold uppercase tracking-wider text-fg-subtle">
                    {groupLabel}
                  </div>
                )}
                {group.items.map((item) => {
                  const Icon = item.icon;
                  const isActive = activeSettingsPane === item.id;
                  const meta = t.settings.items[item.id];
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => selectPane(item.id)}
                      className={`relative flex h-[34px] w-full cursor-pointer items-center gap-2.5 rounded-control px-2.5 text-left text-[13px] transition-colors ${
                        isActive
                          ? "bg-accent-soft font-semibold text-accent"
                          : "font-medium text-fg hover:bg-group"
                      }`}
                    >
                      {isActive && (
                        <span
                          aria-hidden="true"
                          className="absolute left-0 top-1/2 h-4 w-[3px] -translate-y-1/2 rounded-r-full bg-accent"
                        />
                      )}
                      <Icon size={16} className="shrink-0" />
                      <span className="truncate">{meta.label}</span>
                    </button>
                  );
                })}
              </div>
            );
          })}
        </nav>
      </aside>

      {/* Right Detail Pane */}
      <div className="flex min-w-0 flex-1 flex-col">
        <header
          data-tauri-drag-region
          className="flex shrink-0 items-center justify-between border-b border-line bg-surface px-6"
          style={{ height: "var(--topbar-height)" }}
        >
          <div className="flex items-center gap-3">
            <div className="flex items-center gap-1">
              <button
                type="button"
                onClick={goBack}
                disabled={!canGoBack}
                className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-control border border-line text-fg-muted disabled:cursor-default disabled:opacity-40"
              >
                <ChevronLeft size={15} />
              </button>
              <button
                type="button"
                onClick={goForward}
                disabled={!canGoForward}
                className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-control border border-line text-fg-muted disabled:cursor-default disabled:opacity-40"
              >
                <ChevronRight size={15} />
              </button>
            </div>
            <div className="flex items-center gap-2 text-[14px]">
              {activeGroup && t.settings.groups[activeGroup.id] && (
                <>
                  <span className="text-fg-subtle">
                    {t.settings.groups[activeGroup.id]}
                  </span>
                  <span className="text-fg-subtle">/</span>
                </>
              )}
              <span className="font-semibold">{activeMeta.label}</span>
            </div>
          </div>

          <span className="rounded-full bg-group px-2.5 py-0.5 text-[11px] font-medium text-fg-muted">
            {savingKey
              ? t.settings.interfacePreview.saving
              : t.settings.interfacePreview.syncedBadge}
          </span>
        </header>

        <main className="rex-scroll flex-1 p-7">
          <div className="mx-auto max-w-2xl space-y-6">
            <div className="space-y-1.5">
              <h1 className="text-[24px] font-bold">{activeMeta.label}</h1>
              <p className="text-[14px] leading-relaxed text-fg-muted">
                {activeMeta.desc}
              </p>
            </div>

            {activeSettingsPane === "interface" ? (
              <div className="space-y-4">
                <div className="rex-card flex items-center justify-between p-4">
                  <div className="text-[14px] font-medium">
                    {t.settings.interfacePreview.themeLabel}
                  </div>
                  <div className="flex gap-1.5">
                    {(["light", "dark", "system"] as ThemeMode[]).map(
                      (mode) => (
                        <button
                          key={mode}
                          type="button"
                          onClick={() => {
                            setTheme(mode, false);
                            void updateSetting("appearance.theme", mode);
                          }}
                          className={`h-8 cursor-pointer rounded-control border px-3 text-[12px] font-medium transition-colors ${
                            theme === mode
                              ? "border-accent bg-accent-soft text-accent"
                              : "border-line bg-group text-fg-muted hover:text-fg"
                          }`}
                        >
                          {mode === "light"
                            ? t.nav.themeLight
                            : mode === "dark"
                              ? t.nav.themeDark
                              : t.nav.themeSystem}
                        </button>
                      ),
                    )}
                  </div>
                </div>

                <div className="rex-card flex items-center justify-between p-4">
                  <div className="text-[14px] font-medium">
                    {t.settings.interfacePreview.languageLabel}
                  </div>
                  <div className="flex gap-1.5">
                    <button
                      type="button"
                      onClick={() => {
                        setLocale("zh-Hans", false);
                        void updateSetting("appearance.language", "zh-CN");
                      }}
                      className={`h-8 cursor-pointer rounded-control border px-3 text-[12px] font-medium ${
                        locale === "zh-Hans"
                          ? "border-accent bg-accent-soft text-accent"
                          : "border-line bg-group text-fg-muted hover:text-fg"
                      }`}
                    >
                      简体中文
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setLocale("en", false);
                        void updateSetting("appearance.language", "en");
                      }}
                      className={`h-8 cursor-pointer rounded-control border px-3 text-[12px] font-medium ${
                        locale === "en"
                          ? "border-accent bg-accent-soft text-accent"
                          : "border-line bg-group text-fg-muted hover:text-fg"
                      }`}
                    >
                      English
                    </button>
                  </div>
                </div>
              </div>
            ) : activeSettingsPane === "playback" ? (
              <div className="space-y-4">
                {/* Default Volume */}
                <div className="rex-card flex items-center justify-between gap-4 p-4">
                  <div className="text-[14px] font-medium">
                    {t.settings.interfacePreview.defaultVolumeLabel}
                  </div>
                  <div className="flex items-center gap-3">
                    <input
                      type="range"
                      min={0}
                      max={100}
                      step={1}
                      value={displayedVolume}
                      onChange={(e) => setVolumeDraft(Number(e.target.value))}
                      onPointerUp={(e) =>
                        commitVolumeDraft(Number(e.currentTarget.value))
                      }
                      onKeyUp={(e) =>
                        commitVolumeDraft(Number(e.currentTarget.value))
                      }
                      onBlur={(e) =>
                        commitVolumeDraft(Number(e.currentTarget.value))
                      }
                      className="w-36 accent-[var(--accent)]"
                    />
                    <span className="w-10 text-right text-[13px] font-medium text-fg-muted tabular-nums">
                      {displayedVolume}%
                    </span>
                  </div>
                </div>

                {/* Hardware Decoding */}
                <div className="rex-card flex items-center justify-between p-4">
                  <div className="text-[14px] font-medium">
                    {t.settings.interfacePreview.hwdecLabel}
                  </div>
                  <div className="flex gap-1.5">
                    {(["auto", "d3d11va", "no"] as const).map((val) => (
                      <button
                        key={val}
                        type="button"
                        onClick={() => void updateSetting("player.hwdec", val)}
                        className={`h-8 cursor-pointer rounded-control border px-3 text-[12px] font-medium ${
                          hwdec === val
                            ? "border-accent bg-accent-soft text-accent"
                            : "border-line bg-group text-fg-muted hover:text-fg"
                        }`}
                      >
                        {val}
                      </button>
                    ))}
                  </div>
                </div>

                {/* Auto Skip Toggles */}
                <div className="rex-card divide-y divide-line">
                  <label className="flex cursor-pointer items-center justify-between p-4">
                    <span className="text-[14px] font-medium">
                      {t.settings.interfacePreview.autoSkipIntroLabel}
                    </span>
                    <input
                      type="checkbox"
                      checked={autoSkipIntro}
                      onChange={(e) =>
                        void updateSetting(
                          "player.autoSkipIntro",
                          e.target.checked,
                        )
                      }
                      className="h-4 w-4 accent-[var(--accent)]"
                    />
                  </label>
                  <label className="flex cursor-pointer items-center justify-between p-4">
                    <span className="text-[14px] font-medium">
                      {t.settings.interfacePreview.autoSkipCreditsLabel}
                    </span>
                    <input
                      type="checkbox"
                      checked={autoSkipCredits}
                      onChange={(e) =>
                        void updateSetting(
                          "player.autoSkipCredits",
                          e.target.checked,
                        )
                      }
                      className="h-4 w-4 accent-[var(--accent)]"
                    />
                  </label>
                </div>

                {/* Hidden Diagnostic Toggle: player.smbDirectUncFallback */}
                <div className="pt-2">
                  <button
                    type="button"
                    onClick={() => setShowDiagnostics((v) => !v)}
                    className="cursor-pointer text-[12px] font-medium text-fg-subtle hover:text-fg"
                  >
                    {showDiagnostics ? "▾" : "▸"}{" "}
                    {t.settings.interfacePreview.diagnosticSection}
                  </button>

                  {showDiagnostics && (
                    <div className="mt-2 space-y-3">
                      <div className="rex-card p-4">
                        <label className="flex cursor-pointer items-start justify-between gap-4">
                          <div>
                            <div className="text-[14px] font-medium">
                              {t.settings.interfacePreview.smbDirectUncLabel}
                            </div>
                            <p className="mt-1 text-[12px] leading-[18px] text-fg-muted">
                              {t.settings.interfacePreview.smbDirectUncDesc}
                            </p>
                          </div>
                          <input
                            type="checkbox"
                            checked={smbDirectUncFallback}
                            onChange={(e) =>
                              void updateSetting(
                                "player.smbDirectUncFallback",
                                e.target.checked,
                              )
                            }
                            className="mt-1 h-4 w-4 shrink-0 accent-[var(--accent)]"
                          />
                        </label>
                      </div>
                      {smbDirectUncFallback && (
                        <InlineBanner tone="warning">
                          player.smbDirectUncFallback = true
                        </InlineBanner>
                      )}
                    </div>
                  )}
                </div>
              </div>
            ) : activeSettingsPane === "modules" ? (
              <ModulesSettingsPane locale={locale} />
            ) : (
              <div className="rex-card space-y-4 p-5">
                <div className="flex items-center gap-3">
                  <div className="flex h-10 w-10 items-center justify-center rounded-[10px] bg-accent-soft text-accent">
                    {activeSettingsPane === "picture-sound" ? (
                      <Cpu size={18} />
                    ) : (
                      <Layers size={18} />
                    )}
                  </div>
                  <div>
                    <div className="text-[14px] font-semibold">
                      {activeMeta.label}
                    </div>
                    <div className="text-[12px] text-fg-subtle">
                      Pane ID: {activeSettingsPane}
                    </div>
                  </div>
                </div>

                <div className="rounded-[10px] border border-dashed border-line-strong p-4 text-[13px] leading-relaxed text-fg-muted">
                  {activeMeta.desc}
                </div>
              </div>
            )}
          </div>
        </main>
      </div>

      <ToastContainer />
    </div>
  );
}
