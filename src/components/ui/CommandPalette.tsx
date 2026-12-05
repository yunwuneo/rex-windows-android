import { homeBoardLockBlocksEdit } from "@/components/board/homeBoardLock";
import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import {
  BellIcon,
  BookmarkIcon,
  CalendarIcon,
  CheckIcon,
  ClockIcon,
  CloudIcon,
  CompassIcon,
  DownloadIcon,
  EditIcon,
  FilmIcon,
  FolderKanbanIcon,
  GlobeIcon,
  HeartIcon,
  HomeIcon,
  LayoutGridIcon,
  LockIcon,
  MoonIcon,
  PlayFillIcon,
  PuzzleIcon,
  SearchIcon,
  SettingsIcon,
  UploadIcon,
  UserIcon,
} from "@/design-system/icons";
import { EnvironmentAvatar, isAvatarPresetId } from "@/design-system/avatars";
import { Dialog } from "@/components/ui/Dialog";
import { Button, SpecBadge, TextField } from "@/components/ui/Primitives";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { buildAvatarImgUrl } from "@/lib/rexImg";
import {
  boardList,
  environmentSetActive,
  environmentUpdate,
  isTauriRuntime,
  listenPlayerDebugLoad,
  openSettingsWindow,
  playbackOpenLocal,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import {
  isSidebarItemVisible,
  normalizeSidebarItems,
  useEnvironmentStore,
} from "@/stores/environmentStore";
import { useNavStore, type RootRouteName } from "@/stores/navStore";
import { useToastStore } from "@/stores/toastStore";
import type { SidebarAutoVisibility } from "@/types/phase4";

interface PaletteItem {
  id: string;
  group: "pages" | "boards" | "environments" | "actions";
  label: string;
  keywords: string;
  icon: ReactNode;
  badge?: string;
  active?: boolean;
  onExecute: () => void;
}

export interface CommandPaletteProps {
  open: boolean;
  onClose: () => void;
  onEditHome?: () => void;
  onManageBoards?: () => void;
  onImportBoard?: () => void;
  getScrollTop?: () => number;
}

const ROUTE_ICON_MAP: Record<RootRouteName, ReactNode> = {
  home: <HomeIcon size={16} />,
  discover: <CompassIcon size={16} />,
  search: <SearchIcon size={16} />,
  watching: <FilmIcon size={16} />,
  calendar: <CalendarIcon size={16} />,
  watchlist: <BookmarkIcon size={16} />,
  favorites: <HeartIcon size={16} />,
  subscription: <BellIcon size={16} />,
  download: <DownloadIcon size={16} />,
  libraries: <FolderKanbanIcon size={16} />,
  my: <UserIcon size={16} />,
};

/**
 * `Ctrl+K` / "Go › Open" command palette (Phase 4 UI/UX Spec §2.4):
 * Reaches all pages including sidebar-hidden routes, switches home boards &
 * viewing environments, and executes quick actions (including Quick Play Local/URL).
 */
export function CommandPalette({
  open,
  onClose,
  onEditHome,
  onManageBoards,
  onImportBoard,
  getScrollTop,
}: CommandPaletteProps) {
  const { locale, cycleTheme, toggleLocale, settingsMap } = useAppStore();
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);

  const navigateRoot = useNavStore((s) => s.navigateRoot);
  const pushRoute = useNavStore((s) => s.push);
  const switchNavEnv = useNavStore((s) => s.switchEnvironment);

  const environments = useEnvironmentStore((s) => s.environments);
  const activeEnvironmentId = useEnvironmentStore((s) => s.activeEnvironmentId);
  const boardsByEnv = useEnvironmentStore((s) => s.boardsByEnv);
  const selfHostedSubConfigured = useEnvironmentStore(
    (s) => s.selfHostedSubConfigured,
  );
  const subscriptionCount = useEnvironmentStore((s) => s.subscriptionCount);
  const downloadCount = useEnvironmentStore((s) => s.downloadCount);
  const setActiveEnvLocal = useEnvironmentStore(
    (s) => s.setActiveEnvironmentLocal,
  );
  const upsertEnvLocal = useEnvironmentStore((s) => s.upsertEnvironmentLocal);
  const hydrateBoards = useEnvironmentStore((s) => s.hydrateBoards);
  const enterBoardEditor = useEnvironmentStore((s) => s.enterBoardEditor);

  const activeEnv =
    environments.find((e) => e.id === activeEnvironmentId) ?? environments[0];
  const activeBoards = activeEnv ? (boardsByEnv[activeEnv.id] ?? []) : [];
  const activeBoard =
    activeBoards.find((b) => b.id === activeEnv?.activeBoardId) ??
    activeBoards[0];

  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [quickPlayOpen, setQuickPlayOpen] = useState(false);
  const [quickPlayPath, setQuickPlayPath] = useState("");
  const [quickPlayBusy, setQuickPlayBusy] = useState(false);

  const inputRef = useRef<HTMLInputElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);
  const isComposingRef = useRef(false);

  useEffect(() => {
    if (!import.meta.env.DEV) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    void listenPlayerDebugLoad(() => {
      if (!active) return;
      setQuickPlayPath("");
      setQuickPlayOpen(true);
    }).then((dispose) => {
      if (active) unlisten = dispose;
      else dispose();
    }, () => {});
    return () => { active = false; unlisten?.(); };
  }, []);

  useEffect(() => {
    if (open) {
      setQuery("");
      setSelectedIndex(0);
      window.requestAnimationFrame(() => inputRef.current?.focus());
    }
  }, [open]);

  // Determine which sidebar items are currently hidden
  const hiddenRouteIds = useMemo(() => {
    const items = normalizeSidebarItems(activeEnv?.sidebarConfig);
    const subSetting = settingsMap["interface.sidebarShowSubscription"]
      ?.value as SidebarAutoVisibility | undefined;
    const dlSetting = settingsMap["interface.sidebarShowDownload"]?.value as
      | SidebarAutoVisibility
      | undefined;

    const hidden = new Set<string>();
    for (const it of items) {
      const visible = isSidebarItemVisible(it, {
        subscriptionSetting: subSetting,
        downloadSetting: dlSetting,
        hasSelfHostedSub: selfHostedSubConfigured,
        subscriptionCount,
        downloadCount,
      });
      if (!visible) hidden.add(it.id);
    }
    return hidden;
  }, [
    activeEnv?.sidebarConfig,
    downloadCount,
    selfHostedSubConfigured,
    settingsMap,
    subscriptionCount,
  ]);

  const allItems = useMemo<PaletteItem[]>(() => {
    const items: PaletteItem[] = [];

    // 1. Go to Page (all 11 root routes + history + moduleBrowser)
    const rootList: RootRouteName[] = [
      "home",
      "discover",
      "search",
      "watching",
      "calendar",
      "watchlist",
      "favorites",
      "subscription",
      "download",
      "libraries",
      "my",
    ];

    for (const routeName of rootList) {
      const label = t.nav[routeName];
      items.push({
        id: `page:${routeName}`,
        group: "pages",
        label,
        keywords: `${label} ${routeName}`,
        icon: ROUTE_ICON_MAP[routeName],
        badge: hiddenRouteIds.has(routeName)
          ? t.commandPalette.hiddenTag
          : undefined,
        onExecute: () => {
          navigateRoot(routeName);
          onClose();
        },
      });
    }

    items.push({
      id: "page:history",
      group: "pages",
      label: t.watch.history.title,
      keywords: `${t.watch.history.title} history`,
      icon: <ClockIcon size={16} />,
      onExecute: () => {
        pushRoute({ name: "history" }, { scrollTop: getScrollTop?.() });
        onClose();
      },
    });

    items.push({
      id: "page:moduleBrowser",
      group: "pages",
      label: t.discover.moduleBrowser,
      keywords: `${t.discover.moduleBrowser} modules browser plugins`,
      icon: <PuzzleIcon size={16} />,
      onExecute: () => {
        pushRoute({ name: "moduleBrowser" }, { scrollTop: getScrollTop?.() });
        onClose();
      },
    });

    // 2. Switch Home Board
    for (const board of activeBoards) {
      const isActive = board.id === activeBoard?.id;
      items.push({
        id: `board:${board.id}`,
        group: "boards",
        label: board.name,
        keywords: `${board.name} home board`,
        icon:
          board.sourceType === "subscribed" ? (
            <CloudIcon size={16} />
          ) : board.locked ? (
            <LockIcon size={16} />
          ) : (
            <LayoutGridIcon size={16} />
          ),
        active: isActive,
        onExecute: () => {
          if (activeEnv && board.id !== activeEnv.activeBoardId) {
            upsertEnvLocal({ ...activeEnv, activeBoardId: board.id });
            if (isTauriRuntime()) {
              void environmentUpdate({
                id: activeEnv.id,
                activeBoardId: board.id,
                expectedRev: activeEnv.rev,
              })
                .then((updated) => upsertEnvLocal(updated))
                .catch(() => {});
            }
          }
          navigateRoot("home");
          onClose();
        },
      });
    }

    // 3. Switch Viewing Environment
    for (const env of environments) {
      const isCurrent = env.id === activeEnv?.id;
      const customUrl =
        env.customAvatarUrl ??
        (env.customAvatarPath ? buildAvatarImgUrl(env.id, env.rev) : null);
      items.push({
        id: `env:${env.id}`,
        group: "environments",
        label: env.name,
        keywords: `${env.name} environment`,
        icon: (
          <EnvironmentAvatar
            avatar={{
              presetId: isAvatarPresetId(env.avatarId)
                ? env.avatarId
                : "avatar-1",
              customAvatarUrl: customUrl,
              customGlyph: env.sidebarConfig?.customGlyph,
            }}
            size={24}
            fallbackLabel={env.name}
          />
        ),
        active: isCurrent,
        onExecute: () => {
          onClose();
          if (env.id === activeEnv?.id) return;
          setActiveEnvLocal(env.id);
          const restoreLastTab =
            settingsMap["interface.restoreLastTab"]?.value !== false;
          switchNavEnv(env.id, {
            currentScrollTop: getScrollTop?.(),
            lastRouteJson: env.lastRouteJson,
            restoreLastTab,
          });
          if (isTauriRuntime()) {
            void environmentSetActive(env.id).catch(() => {});
            void boardList(env.id)
              .then((list) => {
                if (list.length > 0) hydrateBoards(env.id, list);
              })
              .catch(() => {});
          }
          pushToast({
            message: fmt(t.environment.switchedToast, { name: env.name }),
            tone: "info",
          });
        },
      });
    }

    // 4. Quick Actions
    items.push({
      id: "action:quickPlay",
      group: "actions",
      label: t.commandPalette.actionQuickPlay,
      keywords: `${t.commandPalette.actionQuickPlay} play local url file`,
      icon: <PlayFillIcon size={15} />,
      onExecute: () => {
        onClose();
        setQuickPlayPath("");
        setQuickPlayOpen(true);
      },
    });

    items.push({
      id: "action:editHome",
      group: "actions",
      label: t.commandPalette.actionEditHome,
      keywords: `${t.commandPalette.actionEditHome} edit home board`,
      icon: <EditIcon size={16} />,
      onExecute: () => {
        onClose();
        if (homeBoardLockBlocksEdit()) return;
        navigateRoot("home");
        if (onEditHome) {
          onEditHome();
        } else if (activeBoard && !activeBoard.locked && activeBoard.sourceType === "custom") {
          enterBoardEditor(activeBoard);
        }
      },
    });

    if (onManageBoards) {
      items.push({
        id: "action:manageBoards",
        group: "actions",
        label: t.commandPalette.actionManageBoards,
        keywords: `${t.commandPalette.actionManageBoards} manage home boards`,
        icon: <LayoutGridIcon size={16} />,
        onExecute: () => {
          onClose();
          onManageBoards();
        },
      });
    }

    if (onImportBoard) {
      items.push({
        id: "action:importBoard",
        group: "actions",
        label: t.commandPalette.actionImportBoard,
        keywords: `${t.commandPalette.actionImportBoard} import json`,
        icon: <UploadIcon size={16} />,
        onExecute: () => {
          onClose();
          if (!homeBoardLockBlocksEdit()) onImportBoard();
        },
      });
    }

    items.push({
      id: "action:openSettings",
      group: "actions",
      label: t.commandPalette.actionOpenSettings,
      keywords: `${t.commandPalette.actionOpenSettings} settings preferences`,
      icon: <SettingsIcon size={16} />,
      onExecute: () => {
        onClose();
        void openSettingsWindow();
      },
    });

    items.push({
      id: "action:toggleTheme",
      group: "actions",
      label: t.commandPalette.actionToggleTheme,
      keywords: `${t.commandPalette.actionToggleTheme} theme light dark`,
      icon: <MoonIcon size={16} />,
      onExecute: () => {
        cycleTheme();
        onClose();
      },
    });

    items.push({
      id: "action:toggleLocale",
      group: "actions",
      label: t.commandPalette.actionToggleLocale,
      keywords: `${t.commandPalette.actionToggleLocale} language english chinese`,
      icon: <GlobeIcon size={16} />,
      onExecute: () => {
        toggleLocale();
        onClose();
      },
    });

    return items;
  }, [
    activeBoard,
    activeBoards,
    activeEnv,
    cycleTheme,
    enterBoardEditor,
    environments,
    getScrollTop,
    hiddenRouteIds,
    hydrateBoards,
    navigateRoot,
    onClose,
    onEditHome,
    onImportBoard,
    onManageBoards,
    pushRoute,
    pushToast,
    setActiveEnvLocal,
    settingsMap,
    switchNavEnv,
    t,
    toggleLocale,
    upsertEnvLocal,
  ]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return allItems;
    return allItems.filter(
      (it) =>
        it.label.toLowerCase().includes(q) ||
        it.keywords.toLowerCase().includes(q),
    );
  }, [allItems, query]);

  useEffect(() => {
    setSelectedIndex(0);
  }, [query]);

  useEffect(() => {
    if (!open || !listRef.current) return;
    const el = listRef.current.querySelector<HTMLElement>(
      `[data-palette-idx="${selectedIndex}"]`,
    );
    el?.scrollIntoView({ block: "nearest" });
  }, [open, selectedIndex]);

  const grouped = useMemo(() => {
    const groups: Array<{
      id: PaletteItem["group"];
      title: string;
      items: Array<{ item: PaletteItem; flatIndex: number }>;
    }> = [];
    const titles: Record<PaletteItem["group"], string> = {
      pages: t.commandPalette.groupPages,
      boards: t.commandPalette.groupBoards,
      environments: t.commandPalette.groupEnvironments,
      actions: t.commandPalette.groupActions,
    };
    const order: PaletteItem["group"][] = [
      "pages",
      "boards",
      "environments",
      "actions",
    ];
    let flatIndex = 0;
    for (const g of order) {
      const matches = filtered.filter((it) => it.group === g);
      if (matches.length === 0) continue;
      groups.push({
        id: g,
        title: titles[g],
        items: matches.map((item) => ({ item, flatIndex: flatIndex++ })),
      });
    }
    return groups;
  }, [filtered, t.commandPalette]);

  const handleQuickPlaySubmit = async () => {
    const target = quickPlayPath.trim();
    if (!target) return;
    setQuickPlayBusy(true);
    try {
      await playbackOpenLocal({ path: target });
      setQuickPlayOpen(false);
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setQuickPlayBusy(false);
    }
  };

  return (
    <>
      {open &&
        createPortal(
          <div
            className="fixed inset-0 z-[80] flex items-start justify-center px-4 pt-[14vh]"
            style={{ backgroundColor: "var(--scrim)" }}
            onMouseDown={(e) => {
              if (e.target === e.currentTarget) onClose();
            }}
          >
            <div
              role="dialog"
              aria-modal="true"
              aria-label={t.sidebar.goOpen}
              data-testid="command-palette"
              className="rex-glass rex-popover-in flex max-h-[480px] w-full max-w-[540px] flex-col overflow-hidden rounded-panel text-fg"
            >
              {/* 48px Search Header */}
              <div className="flex h-12 shrink-0 items-center gap-2.5 border-b border-line px-4">
                <SearchIcon size={16} className="shrink-0 text-fg-subtle" />
                <input
                  ref={inputRef}
                  type="text"
                  value={query}
                  placeholder={t.commandPalette.placeholder}
                  onCompositionStart={() => {
                    isComposingRef.current = true;
                  }}
                  onCompositionEnd={() => {
                    isComposingRef.current = false;
                  }}
                  onChange={(e) => setQuery(e.target.value)}
                  onKeyDown={(e) => {
                    if (
                      e.nativeEvent.isComposing ||
                      isComposingRef.current ||
                      e.keyCode === 229
                    ) {
                      return;
                    }
                    if (e.key === "Escape") {
                      e.preventDefault();
                      e.stopPropagation();
                      onClose();
                    } else if (e.key === "ArrowDown") {
                      e.preventDefault();
                      if (filtered.length > 0) {
                        setSelectedIndex((i) => (i + 1) % filtered.length);
                      }
                    } else if (e.key === "ArrowUp") {
                      e.preventDefault();
                      if (filtered.length > 0) {
                        setSelectedIndex(
                          (i) => (i - 1 + filtered.length) % filtered.length,
                        );
                      }
                    } else if (e.key === "Enter") {
                      e.preventDefault();
                      filtered[selectedIndex]?.onExecute();
                    }
                  }}
                  className="h-full flex-1 bg-transparent text-[14px] text-fg placeholder:text-fg-subtle focus:outline-none"
                />
                <kbd className="rounded-[6px] border border-line bg-group px-1.5 py-0.5 font-mono-code text-[12px] font-medium text-fg-subtle tabular-nums">
                  {t.commandPalette.escHint}
                </kbd>
              </div>

              {/* Grouped Results */}
              <div ref={listRef} className="rex-scroll flex-1 p-2">
                {grouped.length === 0 ? (
                  <div className="py-10 text-center text-[14px] text-fg-muted">
                    {t.commandPalette.empty}
                  </div>
                ) : (
                  <div className="space-y-3">
                    {grouped.map((sec) => (
                      <div key={sec.id}>
                        <div className="px-2.5 pb-1 text-[12px] font-medium text-fg-subtle">
                          {sec.title}
                        </div>
                        <div className="space-y-0.5">
                          {sec.items.map(({ item, flatIndex }) => {
                            const selected = flatIndex === selectedIndex;
                            return (
                              <button
                                key={item.id}
                                type="button"
                                data-palette-idx={flatIndex}
                                data-testid={`palette-item-${item.id}`}
                                onMouseEnter={() => setSelectedIndex(flatIndex)}
                                onClick={() => item.onExecute()}
                                className={`flex h-[38px] w-full cursor-pointer items-center justify-between gap-3 rounded-control px-2.5 text-left text-[14px] transition-colors duration-[100ms] ${
                                  selected
                                    ? "bg-accent-soft text-accent"
                                    : "text-fg hover:bg-group"
                                }`}
                              >
                                <div className="flex min-w-0 items-center gap-2.5">
                                  <span className="shrink-0 opacity-85">
                                    {item.icon}
                                  </span>
                                  <span className="truncate font-medium">
                                    {item.label}
                                  </span>
                                </div>
                                <div className="flex shrink-0 items-center gap-2">
                                  {item.badge && (
                                    <SpecBadge>{item.badge}</SpecBadge>
                                  )}
                                  {item.active && (
                                    <CheckIcon
                                      size={14}
                                      className="text-accent"
                                    />
                                  )}
                                </div>
                              </button>
                            );
                          })}
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          </div>,
          document.body,
        )}

      {/* Quick Play Local File / URL Dialog */}
      <Dialog
        open={quickPlayOpen}
        onClose={() => setQuickPlayOpen(false)}
        title={t.commandPalette.quickPlayTitle}
        subtitle={t.commandPalette.quickPlaySubtitle}
        width={480}
        busy={quickPlayBusy}
        footer={
          <>
            <Button
              variant="ghost"
              size="sm"
              disabled={quickPlayBusy}
              onClick={() => setQuickPlayOpen(false)}
            >
              {t.common.cancel}
            </Button>
            <Button
              variant="primary"
              size="sm"
              loading={quickPlayBusy}
              disabled={!quickPlayPath.trim()}
              onClick={() => void handleQuickPlaySubmit()}
            >
              {t.commandPalette.quickPlaySubmit}
            </Button>
          </>
        }
      >
        <TextField
          value={quickPlayPath}
          onChange={(e) => setQuickPlayPath(e.target.value)}
          placeholder={t.commandPalette.quickPlayPlaceholder}
          autoFocus
          onKeyDown={(e) => {
            if (e.key === "Enter" && quickPlayPath.trim()) {
              void handleQuickPlaySubmit();
            }
          }}
        />
      </Dialog>
    </>
  );
}
