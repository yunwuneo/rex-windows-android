import { useCallback, useEffect, useState, type ComponentType } from "react";
import {
  BellIcon,
  ChevronLeftIcon,
  ChevronRightIcon,
  CloudIcon,
  CrownIcon,
  DatabaseIcon,
  GlobeIcon,
  HardDriveIcon,
  InfoIcon,
  KeyboardIcon,
  KeyIcon,
  MessageSquareIcon,
  PaletteIcon,
  PlayIcon,
  PuzzleIcon,
  RefreshIcon,
  ServerIcon,
  SlidersIcon,
  SparkleIcon,
  SubtitlesIcon,
} from "@/design-system/icons";
import { ModulesSettingsPane } from "@/components/settings/ModulesSettingsPane";
import type { SettingsPaneProps } from "@/components/settings/SettingsPaneShell";
import { AboutPane } from "@/components/settings/panes/AboutPane";
import { AggregatedDataPane } from "@/components/settings/panes/AggregatedDataPane";
import { AiSubtitlesPane } from "@/components/settings/panes/AiSubtitlesPane";
import { CachePane } from "@/components/settings/panes/CachePane";
import { ControlsPane } from "@/components/settings/panes/ControlsPane";
import { EpisodeRemindersPane } from "@/components/settings/panes/EpisodeRemindersPane";
import { FeedbackPane } from "@/components/settings/panes/FeedbackPane";
import { ICloudPane } from "@/components/settings/panes/ICloudPane";
import { InterfacePane } from "@/components/settings/panes/InterfacePane";
import { OnboardingPane } from "@/components/settings/panes/OnboardingPane";
import { PictureSoundPane } from "@/components/settings/panes/PictureSoundPane";
import { PlaybackPane } from "@/components/settings/panes/PlaybackPane";
import { ProLicensingPane } from "@/components/settings/panes/ProLicensingPane";
import { ReverseProxyPane } from "@/components/settings/panes/ReverseProxyPane";
import { RexProPane } from "@/components/settings/panes/RexProPane";
import { SelfHostedSubPane } from "@/components/settings/panes/SelfHostedSubPane";
import { TraktPane } from "@/components/settings/panes/TraktPane";
import { ToastContainer } from "@/components/ui/ToastContainer";
import { dictionaries, type Dictionary } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import {
  boardList,
  environmentList,
  isTauriRuntime,
  listenBoardChanged,
  listenEnvironmentChanged,
  listenSettingsNavigate,
  settingsGetAll,
  settingsResetGroup,
  settingsSet,
  settingsSetBatch,
  windowGetState,
  windowSaveSettingsPane,
} from "@/lib/tauri";
import { useAppStore, type SettingsPaneId } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { useToastStore } from "@/stores/toastStore";
import type { AllowedSettingKey } from "@/types/phase1";
import type { SettingsResetGroup } from "@/types/phase4";

interface SettingsItemSpec {
  id: SettingsPaneId;
  icon: ComponentType<{ size?: number; className?: string }>;
}

interface SettingsGroupSpec {
  id: keyof Dictionary["settings"]["groups"];
  items: SettingsItemSpec[];
}

/**
 * 6 groups / 18 pages strictly aligned with docs/specs/03-ui-ux-and-player.md §4
 * and phase4-ui-ux-design-spec.md §9.2. Zero lucide-react dependencies.
 */
const SETTINGS_GROUPS: SettingsGroupSpec[] = [
  {
    id: "general",
    items: [
      { id: "rex-pro", icon: CrownIcon },
      { id: "cache", icon: HardDriveIcon },
      { id: "icloud", icon: CloudIcon },
      { id: "trakt", icon: RefreshIcon },
    ],
  },
  {
    id: "playbackExperience",
    items: [
      { id: "playback", icon: PlayIcon },
      { id: "picture-sound", icon: SlidersIcon },
      { id: "controls", icon: KeyboardIcon },
      { id: "ai-subtitles", icon: SubtitlesIcon },
    ],
  },
  {
    id: "appPreferences",
    items: [
      { id: "aggregated-data", icon: DatabaseIcon },
      { id: "modules", icon: PuzzleIcon },
      { id: "interface", icon: PaletteIcon },
    ],
  },
  {
    id: "services",
    items: [
      { id: "episode-reminders", icon: BellIcon },
      { id: "reverse-proxy", icon: GlobeIcon },
      { id: "self-hosted-subscriptions", icon: ServerIcon },
    ],
  },
  {
    id: "app",
    items: [
      { id: "pro-licensing", icon: KeyIcon },
      { id: "feedback", icon: MessageSquareIcon },
      { id: "onboarding", icon: SparkleIcon },
    ],
  },
  {
    id: "about",
    items: [{ id: "about", icon: InfoIcon }],
  },
];

const VALID_PANE_IDS = new Set<string>(
  SETTINGS_GROUPS.flatMap((g) => g.items.map((i) => i.id)),
);

const NAV_STACK_STORAGE_KEY = "rex.settings.navStack";

function isValidPaneId(v: unknown): v is SettingsPaneId {
  return typeof v === "string" && VALID_PANE_IDS.has(v);
}

interface PersistedSettingsNav {
  history: SettingsPaneId[];
  index: number;
}

function readInitialNavStack(fallback: SettingsPaneId): PersistedSettingsNav {
  // Check explicit URL query param first (?pane=...)
  try {
    const params = new URLSearchParams(window.location.search);
    const queryPane = params.get("pane");
    if (isValidPaneId(queryPane)) {
      return { history: [queryPane], index: 0 };
    }
  } catch {
    // ignore
  }

  try {
    const raw = window.localStorage.getItem(NAV_STACK_STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<PersistedSettingsNav>;
      const list = Array.isArray(parsed.history)
        ? parsed.history.filter(isValidPaneId)
        : [];
      if (list.length > 0) {
        const idx =
          typeof parsed.index === "number" &&
          parsed.index >= 0 &&
          parsed.index < list.length
            ? parsed.index
            : list.length - 1;
        return { history: list, index: idx };
      }
    }
  } catch {
    // ignore
  }

  return { history: [fallback], index: 0 };
}

function writeNavStack(nav: PersistedSettingsNav) {
  try {
    const start = Math.max(0, Math.min(nav.history.length - 40, nav.index));
    const history = nav.history.slice(start, start + 40);
    window.localStorage.setItem(
      NAV_STACK_STORAGE_KEY,
      JSON.stringify({ history, index: nav.index - start }),
    );
  } catch {
    // ignore
  }
}

export function SettingsWindow() {
  const {
    locale,
    settingsMap,
    activeSettingsPane,
    setActiveSettingsPane,
    hydrateSettings,
    applySettingEvent,
  } = useAppStore();
  const pushToast = useToastStore((s) => s.push);
  const t = dictionaries[locale];

  const [nav, setNav] = useState<PersistedSettingsNav>(() =>
    readInitialNavStack(activeSettingsPane),
  );
  const [savingKey, setSavingKey] = useState<string | null>(null);

  const currentPane = nav.history[nav.index] ?? activeSettingsPane;
  const activeEnvironmentId = settingsMap["interface.activeEnvironmentId"]?.value;

  useEffect(() => {
    if (typeof activeEnvironmentId === "string") {
      useEnvironmentStore.getState().setActiveEnvironmentLocal(activeEnvironmentId);
    }
  }, [activeEnvironmentId]);

  // Keep appStore activeSettingsPane in sync & persist nav stack
  useEffect(() => {
    if (activeSettingsPane !== currentPane) {
      setActiveSettingsPane(currentPane);
    }
    writeNavStack(nav);
  }, [nav, currentPane, activeSettingsPane, setActiveSettingsPane]);

  const selectPane = useCallback((pane: SettingsPaneId) => {
    setNav((prev) => {
      const cur = prev.history[prev.index];
      if (cur === pane) return prev;
      const nextHistory = prev.history.slice(0, prev.index + 1);
      nextHistory.push(pane);
      return { history: nextHistory, index: nextHistory.length - 1 };
    });
    void windowSaveSettingsPane(pane).catch(() => {});
  }, []);

  const canGoBack = nav.index > 0;
  const canGoForward = nav.index < nav.history.length - 1;

  const goBack = useCallback(() => {
    setNav((prev) => {
      if (prev.index <= 0) return prev;
      const nextIdx = prev.index - 1;
      const target = prev.history[nextIdx];
      void windowSaveSettingsPane(target).catch(() => {});
      return { ...prev, index: nextIdx };
    });
  }, []);

  const goForward = useCallback(() => {
    setNav((prev) => {
      if (prev.index >= prev.history.length - 1) return prev;
      const nextIdx = prev.index + 1;
      const target = prev.history[nextIdx];
      void windowSaveSettingsPane(target).catch(() => {});
      return { ...prev, index: nextIdx };
    });
  }, []);

  // Hydrate settings, environments, lastSettingsPane & subscribe to `settings://navigate`
  useEffect(() => {
    if (!isTauriRuntime()) return;

    let cancelled = false;
    const unlisteners: Array<() => void> = [];
    const register = (listener: Promise<() => void>) => {
      void listener.then((unlisten) => {
        if (cancelled) unlisten();
        else unlisteners.push(unlisten);
      }).catch(() => {});
    };

    void settingsGetAll()
      .then((records) => { if (!cancelled) hydrateSettings(records); })
      .catch(() => {});

    const boardRequests = new Map<string, number>();
    const refreshBoards = async (environmentId: string) => {
      const request = (boardRequests.get(environmentId) ?? 0) + 1;
      boardRequests.set(environmentId, request);
      const boards = await boardList(environmentId).catch(() => undefined);
      const store = useEnvironmentStore.getState();
      if (!cancelled && boards && boardRequests.get(environmentId) === request &&
          store.environments.some((env) => env.id === environmentId)) {
        store.hydrateBoards(environmentId, boards);
      }
    };
    let environmentRequest = 0;
    const refreshEnvironments = async (activeId?: string | null) => {
      const request = ++environmentRequest;
      const envs = await environmentList().catch(() => undefined);
      if (cancelled || !envs?.length || request !== environmentRequest) return;
      const stored = useAppStore.getState().settingsMap["interface.activeEnvironmentId"]?.value;
      const selected = activeId ?? (typeof stored === "string" ? stored : undefined);
      useEnvironmentStore.getState().hydrateEnvironments(envs, selected);
      await Promise.all(envs.map((env) => refreshBoards(env.id)));
    };
    register(listenBoardChanged((event) => { void refreshBoards(event.environmentId); }));
    register(listenEnvironmentChanged((event) => { void refreshEnvironments(event.activeEnvironmentId); }));
    void refreshEnvironments();

    // Restore lastSettingsPane from Rust window_states if no explicit ?pane= query was given
    const params = new URLSearchParams(window.location.search);
    if (!params.get("pane")) {
      void windowGetState()
        .then((st) => {
          if (!cancelled && st?.lastSettingsPane && isValidPaneId(st.lastSettingsPane)) {
            setNav((prev) => {
              const cur = prev.history[prev.index];
              if (cur === st.lastSettingsPane) return prev;
              return { history: [st.lastSettingsPane!], index: 0 };
            });
          }
        })
        .catch(() => {});
    }

    register(listenSettingsNavigate((ev) => {
      if (isValidPaneId(ev.pane)) selectPane(ev.pane);
    }));

    return () => {
      cancelled = true;
      for (const unlisten of unlisteners) unlisten();
    };
  }, [hydrateSettings, selectPane]);

  // Keyboard Alt+Left / Alt+Right & Mouse XButton1/2 navigation (§9.1)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.altKey && !e.ctrlKey && !e.shiftKey) {
        if (e.key === "ArrowLeft") {
          e.preventDefault();
          goBack();
        } else if (e.key === "ArrowRight") {
          e.preventDefault();
          goForward();
        }
      }
    };
    const onMouseUp = (e: MouseEvent) => {
      if (e.button === 3) {
        e.preventDefault();
        goBack();
      } else if (e.button === 4) {
        e.preventDefault();
        goForward();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("mouseup", onMouseUp);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("mouseup", onMouseUp);
    };
  }, [goBack, goForward]);

  const handleStorageError = useCallback(
    async (err: unknown) => {
      const parsed = parseAppError(err);
      if (parsed.code === "storage.conflict") {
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
    },
    [hydrateSettings, locale, pushToast, t.settings.interfacePreview.conflictReloaded],
  );

  const updateSetting = useCallback(
    async (key: AllowedSettingKey, value: unknown) => {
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
        await handleStorageError(err);
      } finally {
        setSavingKey(null);
      }
    },
    [applySettingEvent, handleStorageError, settingsMap],
  );

  const updateSettingsBatch = useCallback(
    async (items: Array<{ key: AllowedSettingKey; value: unknown }>) => {
      if (items.length === 0) return;
      if (!isTauriRuntime()) {
        for (const it of items) {
          applySettingEvent(it.key, it.value, (settingsMap[it.key]?.rev ?? 0) + 1);
        }
        return;
      }
      setSavingKey(items[0].key);
      try {
        const reqs = items.map((it) => ({
          key: it.key,
          value: it.value,
          expectedRev: settingsMap[it.key]?.rev,
        }));
        const records = await settingsSetBatch(reqs);
        for (const rec of records) {
          applySettingEvent(rec.key, rec.value, rec.rev);
        }
      } catch (err) {
        await handleStorageError(err);
      } finally {
        setSavingKey(null);
      }
    },
    [applySettingEvent, handleStorageError, settingsMap],
  );

  const resetGroup = useCallback(
    async (group: SettingsResetGroup) => {
      setSavingKey(`reset:${group}`);
      try {
        await settingsResetGroup(group);
        const fresh = await settingsGetAll().catch(() => null);
        if (fresh) hydrateSettings(fresh);
        pushToast({
          message: t.settingsPanes.common.savedToast,
          tone: "success",
        });
        return true;
      } catch (err) {
        await handleStorageError(err);
        return false;
      } finally {
        setSavingKey(null);
      }
    },
    [handleStorageError, hydrateSettings, pushToast, t.settingsPanes.common.savedToast],
  );

  const activeGroup = SETTINGS_GROUPS.find((group) =>
    group.items.some((item) => item.id === currentPane),
  );
  const activeMeta = t.settings.items[currentPane] ?? {
    label: currentPane,
    desc: "",
  };

  const paneProps: SettingsPaneProps = {
    updateSetting,
    updateSettingsBatch,
    resetGroup,
    navigatePane: selectPane,
    savingKey,
  };

  const renderPane = () => {
    switch (currentPane) {
      case "rex-pro":
        return <RexProPane {...paneProps} />;
      case "cache":
        return <CachePane {...paneProps} />;
      case "icloud":
        return <ICloudPane {...paneProps} />;
      case "trakt":
        return <TraktPane {...paneProps} />;
      case "playback":
        return <PlaybackPane {...paneProps} />;
      case "picture-sound":
        return <PictureSoundPane {...paneProps} />;
      case "controls":
        return <ControlsPane {...paneProps} />;
      case "ai-subtitles":
        return <AiSubtitlesPane {...paneProps} />;
      case "aggregated-data":
        return <AggregatedDataPane {...paneProps} />;
      case "modules":
        return <ModulesSettingsPane locale={locale} />;
      case "interface":
        return <InterfacePane {...paneProps} />;
      case "episode-reminders":
        return <EpisodeRemindersPane {...paneProps} />;
      case "reverse-proxy":
        return <ReverseProxyPane {...paneProps} />;
      case "self-hosted-subscriptions":
        return <SelfHostedSubPane {...paneProps} />;
      case "pro-licensing":
        return <ProLicensingPane {...paneProps} />;
      case "feedback":
        return <FeedbackPane {...paneProps} />;
      case "onboarding":
        return <OnboardingPane {...paneProps} />;
      case "about":
        return <AboutPane {...paneProps} />;
      default:
        return <InterfacePane {...paneProps} />;
    }
  };

  return (
    <div
      data-testid="settings-window"
      className="flex h-full w-full overflow-hidden bg-page text-fg"
    >
      {/* Left 228px Settings Sidebar (solid surface) */}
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
          <span className="text-[12px] text-fg-subtle tabular-nums">
            6 / 18
          </span>
        </div>

        <nav className="rex-scroll flex-1 space-y-4 px-2 py-3">
          {SETTINGS_GROUPS.map((group) => {
            const groupLabel = t.settings.groups[group.id];
            return (
              <div key={group.id} className="space-y-0.5">
                {groupLabel && (
                  <div className="px-2.5 pb-1 text-[12px] font-semibold text-fg-subtle">
                    {groupLabel}
                  </div>
                )}
                {group.items.map((item) => {
                  const Icon = item.icon;
                  const isActive = currentPane === item.id;
                  const meta = t.settings.items[item.id];
                  return (
                    <button
                      key={item.id}
                      type="button"
                      data-testid={`settings-nav-${item.id}`}
                      aria-current={isActive ? "page" : undefined}
                      onClick={() => selectPane(item.id)}
                      className={`relative flex h-[34px] w-full cursor-pointer items-center gap-2.5 rounded-control px-2.5 text-left text-[14px] transition-colors ${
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
                      <span className="truncate">{meta?.label ?? item.id}</span>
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
                aria-label={t.common.back}
                onClick={goBack}
                disabled={!canGoBack}
                className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-control border border-line text-fg-muted hover:bg-group hover:text-fg disabled:cursor-default disabled:opacity-40"
              >
                <ChevronLeftIcon size={15} />
              </button>
              <button
                type="button"
                aria-label={t.common.forward}
                onClick={goForward}
                disabled={!canGoForward}
                className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-control border border-line text-fg-muted hover:bg-group hover:text-fg disabled:cursor-default disabled:opacity-40"
              >
                <ChevronRightIcon size={15} />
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

          <span className="rounded-full bg-group px-2.5 py-0.5 text-[12px] font-medium text-fg-muted">
            {savingKey
              ? t.settings.interfacePreview.saving
              : t.settings.interfacePreview.syncedBadge}
          </span>
        </header>

        <main className="rex-scroll flex-1 p-7">
          <div
            className={`mx-auto space-y-6 ${
              currentPane === "modules" ? "max-w-[760px]" : "max-w-[680px]"
            }`}
          >
            <div className="space-y-1.5">
              <h1 className="text-[28px] font-bold leading-[34px] text-fg">
                {activeMeta.label}
              </h1>
              {activeMeta.desc && (
                <p className="text-[14px] leading-[22px] text-fg-muted">
                  {activeMeta.desc}
                </p>
              )}
            </div>

            {renderPane()}
          </div>
        </main>
      </div>

      <ToastContainer />
    </div>
  );
}
