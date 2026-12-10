import { homeBoardLockBlocksEdit } from "@/components/board/homeBoardLock";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ComponentType,
  type DragEvent,
  type MouseEvent as ReactMouseEvent,
} from "react";
import { createPortal } from "react-dom";
import { EnvironmentAvatar, isAvatarPresetId } from "@/design-system/avatars";
import {
  ArrowDownIcon,
  ArrowUpIcon,
  BellIcon,
  BookmarkIcon,
  CalendarIcon,
  ChevronDownIcon,
  CommandIcon,
  CompassIcon,
  DownloadIcon,
  DragDropIcon,
  EyeOffIcon,
  FilmIcon,
  FolderKanbanIcon,
  GlobeIcon,
  HeartIcon,
  HomeIcon,
  MonitorIcon,
  MoonIcon,
  PanelLeftCloseIcon,
  PanelLeftOpenIcon,
  RotateCcwIcon,
  SearchIcon,
  SettingsIcon,
  SunIcon,
  UserIcon,
} from "@/design-system/icons";
import { EnvironmentDialog } from "@/components/layout/EnvironmentDialog";
import { EnvironmentPopover } from "@/components/layout/EnvironmentPopover";
import { DragHandle, DropIndicator } from "@/components/ui/DragHandle";
import { FloatingMenu, type MenuItemSpec } from "@/components/ui/Menu";
import { dictionaries, fmt } from "@/i18n";
import { buildAvatarImgUrl } from "@/lib/rexImg";
import {
  boardList,
  environmentSetActive,
  environmentUpdate,
  isTauriRuntime,
  openSettingsWindow,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import {
  buildSidebarConfigPayload,
  DEFAULT_SIDEBAR_ITEMS,
  isSidebarItemVisible,
  moveVisibleSidebarItem,
  normalizeSidebarItems,
  reorderSidebarItemsInGroup,
  useEnvironmentStore,
} from "@/stores/environmentStore";
import { useNavStore, type RootRouteName } from "@/stores/navStore";
import { useToastStore } from "@/stores/toastStore";
import type {
  EnvironmentDto,
  HomeBoardDto,
  SidebarAutoVisibility,
  SidebarGroupId,
  SidebarItemId,
  SidebarItemState,
} from "@/types/phase4";

const SIDEBAR_ICONS: Record<
  SidebarItemId,
  ComponentType<{ size?: number; className?: string }>
> = {
  home: HomeIcon,
  discover: CompassIcon,
  search: SearchIcon,
  watching: FilmIcon,
  calendar: CalendarIcon,
  watchlist: BookmarkIcon,
  favorites: HeartIcon,
  subscription: BellIcon,
  download: DownloadIcon,
  libraries: FolderKanbanIcon,
  my: UserIcon,
};

export interface SidebarProps {
  onEditCurrentBoard?: () => void;
  onManageBoards?: () => void;
  onImportBoard?: () => void;
  getScrollTop?: () => number;
}

interface TooltipState {
  label: string;
  top: number;
  left: number;
}

/**
 * Customizable Phase 4 Sidebar (248px / 64px) with:
 * - Viewing Environment switcher (`EnvironmentPopover` + `EnvironmentDialog`)
 * - Same-group pointer drag & keyboard `Space + ↑/↓` reorder preserving hidden items' indices
 * - Right-click context menu (Open / Hide / Move Up / Move Down / Reorder / Settings)
 * - Conditional auto-visibility & tri-state override for Subscription & Download
 * - Persistent 64px collapsed mode with 500ms delayed `.rex-glass` tooltips
 * - Bottom "Go › Open (`Ctrl+K`)" entry
 */
export function Sidebar({
  onEditCurrentBoard,
  onManageBoards,
  onImportBoard,
  getScrollTop,
}: SidebarProps = {}) {
  const {
    locale,
    theme,
    sidebarCollapsed,
    settingsMap,
    setSidebarCollapsed,
    setCommandPaletteOpen,
    cycleTheme,
    toggleLocale,
  } = useAppStore();
  const pushToast = useToastStore((s) => s.push);
  const t = dictionaries[locale];

  const rootRoute = useNavStore((s) => s.rootRouteName());
  const navigateRoot = useNavStore((s) => s.navigateRoot);
  const switchNavEnv = useNavStore((s) => s.switchEnvironment);

  const environments = useEnvironmentStore((s) => s.environments);
  const activeEnvironmentId = useEnvironmentStore((s) => s.activeEnvironmentId);
  const boardsByEnv = useEnvironmentStore((s) => s.boardsByEnv);
  const selfHostedSubConfigured = useEnvironmentStore(
    (s) => s.selfHostedSubConfigured,
  );
  const subscriptionCount = useEnvironmentStore((s) => s.subscriptionCount);
  const downloadCount = useEnvironmentStore((s) => s.downloadCount);
  const sidebarReordering = useEnvironmentStore((s) => s.sidebarReordering);
  const setSidebarReordering = useEnvironmentStore(
    (s) => s.setSidebarReordering,
  );
  const setActiveEnvLocal = useEnvironmentStore(
    (s) => s.setActiveEnvironmentLocal,
  );
  const upsertEnvLocal = useEnvironmentStore((s) => s.upsertEnvironmentLocal);
  const updateSidebarConfigLocal = useEnvironmentStore(
    (s) => s.updateSidebarConfigLocal,
  );
  const hydrateBoards = useEnvironmentStore((s) => s.hydrateBoards);
  const enterBoardEditor = useEnvironmentStore((s) => s.enterBoardEditor);

  const activeEnv =
    environments.find((e) => e.id === activeEnvironmentId) ?? environments[0];
  const activeBoards = activeEnv ? (boardsByEnv[activeEnv.id] ?? []) : [];
  const activeBoard =
    activeBoards.find((b) => b.id === activeEnv?.activeBoardId) ??
    activeBoards[0];

  // Environment popover & dialog state
  const envTriggerRef = useRef<HTMLButtonElement | null>(null);
  const [envPopOpen, setEnvPopOpen] = useState(false);
  const [envPopRect, setEnvPopRect] = useState<DOMRect | null>(null);
  const [envDialog, setEnvDialog] = useState<{
    open: boolean;
    mode: "create" | "edit";
    env?: EnvironmentDto | null;
  }>({ open: false, mode: "create" });

  // Context menu state
  const [ctxMenu, setCtxMenu] = useState<{
    open: boolean;
    point: { x: number; y: number } | null;
    itemId: SidebarItemId | null;
  }>({ open: false, point: null, itemId: null });

  // Drag-and-drop state (same-group only)
  const [dragItemId, setDragItemId] = useState<SidebarItemId | null>(null);
  const [dropTarget, setDropTarget] = useState<{
    id: SidebarItemId;
    position: "before" | "after";
  } | null>(null);
  const kbSnapshotRef = useRef<SidebarItemState[] | null>(null);

  // Collapsed 500ms delayed tooltip state
  const [tooltip, setTooltip] = useState<TooltipState | null>(null);
  const tooltipTimerRef = useRef<number | null>(null);

  const showTooltipDelayed = useCallback(
    (label: string, el: HTMLElement) => {
      if (!sidebarCollapsed) return;
      if (tooltipTimerRef.current !== null) {
        window.clearTimeout(tooltipTimerRef.current);
      }
      const rect = el.getBoundingClientRect();
      tooltipTimerRef.current = window.setTimeout(() => {
        setTooltip({
          label,
          top: rect.top + rect.height / 2,
          left: rect.right + 8,
        });
      }, 500);
    },
    [sidebarCollapsed],
  );

  const hideTooltip = useCallback(() => {
    if (tooltipTimerRef.current !== null) {
      window.clearTimeout(tooltipTimerRef.current);
      tooltipTimerRef.current = null;
    }
    setTooltip(null);
  }, []);

  useEffect(() => {
    if (!sidebarCollapsed) hideTooltip();
    return () => {
      if (tooltipTimerRef.current !== null) {
        window.clearTimeout(tooltipTimerRef.current);
      }
    };
  }, [sidebarCollapsed, hideTooltip]);

  const fullSidebarItems = useMemo(
    () => normalizeSidebarItems(activeEnv?.sidebarConfig),
    [activeEnv?.sidebarConfig],
  );

  const visibilityCtx = useMemo(
    () => ({
      subscriptionSetting: settingsMap["interface.sidebarShowSubscription"]
        ?.value as SidebarAutoVisibility | undefined,
      downloadSetting: settingsMap["interface.sidebarShowDownload"]?.value as
        | SidebarAutoVisibility
        | undefined,
      hasSelfHostedSub: selfHostedSubConfigured,
      subscriptionCount,
      downloadCount,
    }),
    [
      downloadCount,
      selfHostedSubConfigured,
      settingsMap,
      subscriptionCount,
    ],
  );

  const visibleByGroup = useMemo(() => {
    const map: Record<SidebarGroupId, SidebarItemState[]> = {
      primary: [],
      watch: [],
      manage: [],
    };
    for (const item of fullSidebarItems) {
      if (isSidebarItemVisible(item, visibilityCtx)) {
        map[item.group].push(item);
      }
    }
    return map;
  }, [fullSidebarItems, visibilityCtx]);

  const persistSidebarConfig = useCallback(
    (nextItems: SidebarItemState[], nextCollapsed?: boolean) => {
      if (!activeEnv) return;
      const payload = buildSidebarConfigPayload(
        activeEnv.sidebarConfig,
        nextItems,
        nextCollapsed ?? sidebarCollapsed,
      );
      updateSidebarConfigLocal(activeEnv.id, payload);
      if (isTauriRuntime()) {
        void environmentUpdate({
          id: activeEnv.id,
          sidebarConfig: payload,
          expectedRev: activeEnv.rev,
        })
          .then((updated) => upsertEnvLocal(updated))
          .catch(() => {});
      }
    },
    [
      activeEnv,
      sidebarCollapsed,
      updateSidebarConfigLocal,
      upsertEnvLocal,
    ],
  );

  const handleToggleCollapse = () => {
    const next = !sidebarCollapsed;
    setSidebarCollapsed(next);
    if (next && sidebarReordering) {
      setSidebarReordering(false);
    }
    persistSidebarConfig(fullSidebarItems, next);
  };

  const handleSelectEnvironment = (env: EnvironmentDto) => {
    if (env.id === activeEnv?.id) return;
    setActiveEnvLocal(env.id);
    if (typeof env.sidebarConfig?.collapsed === "boolean") {
      setSidebarCollapsed(env.sidebarConfig.collapsed);
    }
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
  };

  const handleSelectBoard = (board: HomeBoardDto) => {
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
  };

  const handleEditCurrentBoard = () => {
    if (homeBoardLockBlocksEdit()) return;
    navigateRoot("home");
    if (onEditCurrentBoard) {
      onEditCurrentBoard();
    } else if (
      activeBoard &&
      !activeBoard.locked &&
      activeBoard.sourceType === "custom"
    ) {
      enterBoardEditor(activeBoard);
    }
  };

  const handleHideItem = (id: SidebarItemId) => {
    if (id === "home") return;
    const next = fullSidebarItems.map((it) =>
      it.id === id ? { ...it, visibilityMode: "hide" as const } : it,
    );
    persistSidebarConfig(next);
    if (rootRoute === id) {
      navigateRoot("home");
    }
  };

  const handleMoveItem = (
    item: SidebarItemState,
    delta: -1 | 1,
    commit = true,
  ) => {
    const visibleGroupIds = visibleByGroup[item.group].map((i) => i.id);
    const next = moveVisibleSidebarItem(
      fullSidebarItems,
      visibleGroupIds,
      item.id,
      delta,
    );
    if (next === fullSidebarItems) return;
    if (commit) {
      persistSidebarConfig(next);
    } else if (activeEnv) {
      updateSidebarConfigLocal(
        activeEnv.id,
        buildSidebarConfigPayload(activeEnv.sidebarConfig, next, sidebarCollapsed),
      );
    }
  };

  const handleResetSidebar = () => {
    persistSidebarConfig([...DEFAULT_SIDEBAR_ITEMS]);
    setSidebarReordering(false);
  };

  // Drag handlers (same-group only, preserving hidden item indices)
  const onItemDragStart = (e: DragEvent, item: SidebarItemState) => {
    setDragItemId(item.id);
    e.dataTransfer.effectAllowed = "move";
    e.dataTransfer.setData("text/plain", item.id);
  };

  const onItemDragOver = (e: DragEvent, overItem: SidebarItemState) => {
    if (!dragItemId || dragItemId === overItem.id) return;
    const dragged = fullSidebarItems.find((i) => i.id === dragItemId);
    if (!dragged || dragged.group !== overItem.group) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const position =
      e.clientY < rect.top + rect.height / 2 ? "before" : "after";
    setDropTarget({ id: overItem.id, position });
  };

  const onItemDrop = (e: DragEvent, overItem: SidebarItemState) => {
    e.preventDefault();
    if (!dragItemId || dragItemId === overItem.id) {
      setDragItemId(null);
      setDropTarget(null);
      return;
    }
    const dragged = fullSidebarItems.find((i) => i.id === dragItemId);
    if (dragged && dragged.group === overItem.group) {
      const pos =
        dropTarget?.id === overItem.id ? dropTarget.position : "before";
      const next = reorderSidebarItemsInGroup(
        fullSidebarItems,
        dragItemId,
        overItem.id,
        pos,
        visibleByGroup[overItem.group].map(({ id }) => id),
      );
      persistSidebarConfig(next);
    }
    setDragItemId(null);
    setDropTarget(null);
  };

  const onItemDragEnd = () => {
    setDragItemId(null);
    setDropTarget(null);
  };

  // Build context menu items for right-clicked sidebar row
  const ctxMenuItems = useMemo<MenuItemSpec[]>(() => {
    if (!ctxMenu.itemId) return [];
    const item = fullSidebarItems.find((i) => i.id === ctxMenu.itemId);
    if (!item) return [];
    const groupVis = visibleByGroup[item.group];
    const visIdx = groupVis.findIndex((i) => i.id === item.id);
    const canMoveUp = visIdx > 0;
    const canMoveDown = visIdx >= 0 && visIdx < groupVis.length - 1;

    return [
      {
        id: "open",
        label: t.sidebar.ctxOpen,
        onSelect: () => navigateRoot(item.id as RootRouteName),
      },
      {
        id: "hide",
        label: t.sidebar.ctxHide,
        icon: <EyeOffIcon size={14} />,
        disabled: item.id === "home",
        onSelect: () => handleHideItem(item.id),
      },
      {
        id: "moveUp",
        label: t.sidebar.ctxMoveUp,
        icon: <ArrowUpIcon size={14} />,
        disabled: !canMoveUp,
        onSelect: () => handleMoveItem(item, -1, true),
      },
      {
        id: "moveDown",
        label: t.sidebar.ctxMoveDown,
        icon: <ArrowDownIcon size={14} />,
        disabled: !canMoveDown,
        onSelect: () => handleMoveItem(item, 1, true),
      },
      {
        id: "reorder",
        label: t.sidebar.ctxReorder,
        icon: <DragDropIcon size={14} />,
        dividerBefore: true,
        onSelect: () => {
          if (sidebarCollapsed) setSidebarCollapsed(false);
          setSidebarReordering(true);
        },
      },
      {
        id: "settings",
        label: t.sidebar.ctxSettings,
        icon: <SettingsIcon size={14} />,
        onSelect: () => void openSettingsWindow("interface"),
      },
    ];
  }, [
    ctxMenu.itemId,
    fullSidebarItems,
    navigateRoot,
    setSidebarCollapsed,
    setSidebarReordering,
    sidebarCollapsed,
    t.sidebar,
    visibleByGroup,
  ]);

  const ThemeIcon =
    theme === "light" ? SunIcon : theme === "dark" ? MoonIcon : MonitorIcon;
  const themeLabel =
    theme === "light"
      ? t.nav.themeLight
      : theme === "dark"
        ? t.nav.themeDark
        : t.nav.themeSystem;

  const customAvatarUrl =
    activeEnv?.customAvatarUrl ??
    (activeEnv?.customAvatarPath
      ? buildAvatarImgUrl(activeEnv.id, activeEnv.rev)
      : null);

  const renderGroup = (groupId: SidebarGroupId, groupLabel?: string) => {
    const items = visibleByGroup[groupId];
    if (items.length === 0) return null;

    return (
      <div key={groupId} className="space-y-0.5" data-sidebar-group={groupId}>
        {groupLabel ? (
          !sidebarCollapsed ? (
            <div className="px-2.5 pb-1 text-[12px] font-medium text-fg-subtle">
              {groupLabel}
            </div>
          ) : (
            <div className="mx-2 my-1.5 border-t border-line" />
          )
        ) : null}

        {items.map((item) => {
          const Icon = SIDEBAR_ICONS[item.id];
          const isActive = rootRoute === item.id;
          const label = t.nav[item.id];
          const isDragging = dragItemId === item.id;
          const showBefore =
            dropTarget?.id === item.id && dropTarget.position === "before";
          const showAfter =
            dropTarget?.id === item.id && dropTarget.position === "after";

          return (
            <div
              key={item.id}
              draggable={sidebarReordering && !sidebarCollapsed}
              onDragStart={(e) => onItemDragStart(e, item)}
              onDragOver={(e) => onItemDragOver(e, item)}
              onDrop={(e) => onItemDrop(e, item)}
              onDragEnd={onItemDragEnd}
              className={`relative ${isDragging ? "opacity-35" : ""}`}
            >
              {showBefore && <DropIndicator />}

              <div
                onContextMenu={(e: ReactMouseEvent) => {
                  e.preventDefault();
                  setCtxMenu({
                    open: true,
                    point: { x: e.clientX, y: e.clientY },
                    itemId: item.id,
                  });
                }}
                className="flex items-center gap-0.5"
              >
                {sidebarReordering && !sidebarCollapsed && (
                  <DragHandle
                    itemLabel={label}
                    isDragging={isDragging}
                    announcements={t.sidebar.dragAnnouncements}
                    onKeyboardGrabStart={() => {
                      kbSnapshotRef.current = [...fullSidebarItems];
                    }}
                    onKeyboardMove={(delta) => handleMoveItem(item, delta, false)}
                    onKeyboardCommit={() => {
                      kbSnapshotRef.current = null;
                      persistSidebarConfig(
                        normalizeSidebarItems(
                          useEnvironmentStore.getState().getActiveEnvironment()
                            .sidebarConfig,
                        ),
                      );
                    }}
                    onKeyboardCancel={() => {
                      if (kbSnapshotRef.current && activeEnv) {
                        updateSidebarConfigLocal(
                          activeEnv.id,
                          buildSidebarConfigPayload(
                            activeEnv.sidebarConfig,
                            kbSnapshotRef.current,
                            sidebarCollapsed,
                          ),
                        );
                        kbSnapshotRef.current = null;
                      }
                    }}
                  />
                )}

                <button
                  type="button"
                  data-testid={`sidebar-item-${item.id}`}
                  aria-current={isActive ? "page" : undefined}
                  onMouseEnter={(e) => showTooltipDelayed(label, e.currentTarget)}
                  onMouseLeave={hideTooltip}
                  onFocus={(e) => showTooltipDelayed(label, e.currentTarget)}
                  onBlur={hideTooltip}
                  onClick={() => navigateRoot(item.id as RootRouteName)}
                  className={`group relative flex h-[38px] min-w-0 flex-1 cursor-pointer items-center rounded-control px-2.5 text-left text-[14px] transition-colors duration-[140ms] ${
                    isActive
                      ? "bg-accent-soft text-accent"
                      : "text-fg hover:bg-group"
                  }`}
                  style={{
                    justifyContent: sidebarCollapsed ? "center" : "flex-start",
                  }}
                >
                  {isActive && (
                    <span
                      aria-hidden="true"
                      className="absolute left-0 top-1/2 h-4 w-[3px] -translate-y-1/2 rounded-r-full bg-accent"
                    />
                  )}
                  <Icon size={18} className="shrink-0" />
                  {!sidebarCollapsed && (
                    <span className="ml-3 truncate font-medium">{label}</span>
                  )}
                </button>
              </div>

              {showAfter && <DropIndicator />}
            </div>
          );
        })}
      </div>
    );
  };

  return (
    <>
      <aside
        data-testid="main-sidebar"
        data-collapsed={sidebarCollapsed ? "true" : "false"}
        className="flex h-full shrink-0 flex-col border-r border-line bg-surface transition-[width] duration-[160ms] ease-[var(--ease-standard)]"
        style={{
          width: sidebarCollapsed
            ? "var(--sidebar-collapsed)"
            : "var(--sidebar-expanded)",
        }}
      >
        {/* Top 52px Viewing Environment Header */}
        <div
          className="flex shrink-0 items-center justify-between gap-1 border-b border-line px-3"
          style={{ height: "var(--topbar-height)" }}
        >
          <button
            ref={envTriggerRef}
            type="button"
            data-testid="environment-switcher-btn"
            aria-label={sidebarCollapsed ? activeEnv?.name ?? t.toolbar.environmentDefault : undefined}
            aria-expanded={envPopOpen}
            onMouseEnter={(e) =>
              showTooltipDelayed(
                `${activeEnv?.name ?? t.toolbar.environmentDefault}${activeBoard ? ` · ${activeBoard.name}` : ""}`,
                e.currentTarget,
              )
            }
            onMouseLeave={hideTooltip}
            onClick={() => {
              hideTooltip();
              setEnvPopRect(
                envTriggerRef.current?.getBoundingClientRect() ?? null,
              );
              setEnvPopOpen((v) => !v);
            }}
            className={`flex min-w-0 flex-1 cursor-pointer items-center gap-2.5 rounded-control py-1 transition-colors hover:bg-group ${
              sidebarCollapsed ? "justify-center px-0" : "px-1.5"
            }`}
          >
            <EnvironmentAvatar
              avatar={{
                presetId:
                  activeEnv && isAvatarPresetId(activeEnv.avatarId)
                    ? activeEnv.avatarId
                    : "avatar-1",
                customAvatarUrl,
                customGlyph: activeEnv?.sidebarConfig?.customGlyph,
              }}
              size={32}
              fallbackLabel={activeEnv?.name ?? "R"}
            />
            {!sidebarCollapsed && (
              <>
                <div className="min-w-0 flex-1 text-left">
                  <div className="truncate text-[14px] font-semibold leading-[18px] text-fg">
                    {activeEnv?.name ?? t.toolbar.environmentDefault}
                  </div>
                  {activeBoard && (
                    <div className="truncate text-[12px] leading-[15px] text-fg-subtle">
                      {activeBoard.name}
                    </div>
                  )}
                </div>
                <ChevronDownIcon
                  size={14}
                  className="shrink-0 text-fg-muted"
                />
              </>
            )}
          </button>

          {!sidebarCollapsed && (
            <button
              type="button"
              aria-label={t.nav.collapseSidebar}
              title={t.nav.collapseSidebar}
              onClick={handleToggleCollapse}
              className="flex h-7 w-7 shrink-0 cursor-pointer items-center justify-center rounded-control text-fg-muted transition-colors hover:bg-group hover:text-fg"
            >
              <PanelLeftCloseIcon size={16} />
            </button>
          )}
        </div>

        {/* Reorder Mode Compact 36px Banner (§2.3) */}
        {sidebarReordering && !sidebarCollapsed && (
          <div className="flex h-9 shrink-0 items-center justify-between gap-2 border-b border-line bg-accent-soft/50 px-2.5">
            <button
              type="button"
              onClick={handleResetSidebar}
              className="inline-flex cursor-pointer items-center gap-1 rounded-control px-1.5 py-1 text-[12px] font-medium text-fg-muted transition-colors hover:bg-surface hover:text-fg"
            >
              <RotateCcwIcon size={12} />
              <span>{t.sidebar.resetDefault}</span>
            </button>
            <button
              type="button"
              onClick={() => setSidebarReordering(false)}
              className="cursor-pointer rounded-control bg-accent px-2.5 py-1 text-[12px] font-semibold text-on-accent transition-opacity hover:brightness-105"
            >
              {t.sidebar.doneReorder}
            </button>
          </div>
        )}

        {/* Scrollable Navigation Sections */}
        <nav className="rex-scroll flex-1 space-y-4 px-2 py-3">
          {renderGroup("primary")}
          {renderGroup("watch", t.nav.watchGroup)}
          {renderGroup("manage", t.nav.manageGroup)}
        </nav>

        {/* Footer Controls */}
        <div className="shrink-0 space-y-1 border-t border-line p-2">
          {sidebarCollapsed && (
            <button
              type="button"
              aria-label={t.nav.expandSidebar}
              onMouseEnter={(e) =>
                showTooltipDelayed(t.nav.expandSidebar, e.currentTarget)
              }
              onMouseLeave={hideTooltip}
              onClick={handleToggleCollapse}
              className="flex h-9 w-full cursor-pointer items-center justify-center rounded-control text-fg-muted transition-colors hover:bg-group hover:text-fg"
            >
              <PanelLeftOpenIcon size={18} />
            </button>
          )}

          {/* Go › Open (Ctrl+K) Command Palette Trigger */}
          <button
            type="button"
            data-testid="sidebar-go-open-btn"
            aria-keyshortcuts="Control+K Meta+K"
            aria-label={`${t.sidebar.goOpen} (${t.sidebar.goOpenShortcut})`}
            onMouseEnter={(e) =>
              showTooltipDelayed(
                `${t.sidebar.goOpen} (${t.sidebar.goOpenShortcut})`,
                e.currentTarget,
              )
            }
            onMouseLeave={hideTooltip}
            onClick={() => setCommandPaletteOpen(true)}
            className={`flex h-9 w-full cursor-pointer items-center rounded-control border border-line bg-group/60 text-[12px] font-medium text-fg-muted transition-colors hover:border-line-strong hover:bg-group hover:text-fg ${
              sidebarCollapsed ? "justify-center px-0" : "justify-between px-2.5"
            }`}
          >
            <span className="flex min-w-0 items-center gap-2">
              <CommandIcon size={14} className="shrink-0" />
              {!sidebarCollapsed && (
                <span className="truncate">{t.sidebar.goOpen}</span>
              )}
            </span>
            {!sidebarCollapsed && (
              <kbd className="rounded-[5px] bg-surface px-1.5 py-0.5 font-mono-code text-[12px] text-fg-subtle tabular-nums">
                {t.sidebar.goOpenShortcut}
              </kbd>
            )}
          </button>

          {/* Theme & Language */}
          <div
            className={
              sidebarCollapsed
                ? "flex flex-col gap-1"
                : "grid grid-cols-2 gap-1"
            }
          >
            <button
              type="button"
              aria-label={themeLabel}
              onMouseEnter={(e) => showTooltipDelayed(themeLabel, e.currentTarget)}
              onMouseLeave={hideTooltip}
              onClick={cycleTheme}
              className="flex h-9 cursor-pointer items-center justify-center gap-1.5 rounded-control bg-group px-2 text-[12px] font-medium text-fg-muted transition-colors hover:text-fg"
            >
              <ThemeIcon size={15} />
              {!sidebarCollapsed && (
                <span className="truncate">{themeLabel}</span>
              )}
            </button>

            <button
              type="button"
              aria-label={t.nav.switchLang}
              onMouseEnter={(e) =>
                showTooltipDelayed(t.nav.switchLang, e.currentTarget)
              }
              onMouseLeave={hideTooltip}
              onClick={toggleLocale}
              className="flex h-9 cursor-pointer items-center justify-center gap-1.5 rounded-control bg-group px-2 text-[12px] font-medium text-fg-muted transition-colors hover:text-fg"
            >
              <GlobeIcon size={15} />
              {!sidebarCollapsed && (
                <span className="truncate">{t.nav.switchLang}</span>
              )}
            </button>
          </div>

          {/* Settings */}
          <button
            type="button"
            aria-label={t.nav.settings}
            onMouseEnter={(e) => showTooltipDelayed(t.nav.settings, e.currentTarget)}
            onMouseLeave={hideTooltip}
            onClick={() => void openSettingsWindow()}
            className="flex h-[38px] w-full cursor-pointer items-center rounded-control px-2.5 text-[14px] font-medium text-fg transition-colors hover:bg-group"
            style={{
              justifyContent: sidebarCollapsed ? "center" : "flex-start",
            }}
          >
            <SettingsIcon size={18} className="shrink-0" />
            {!sidebarCollapsed && (
              <span className="ml-3 truncate">{t.nav.settings}</span>
            )}
          </button>
        </div>
      </aside>

      {/* Collapsed Mode 500ms Delayed Glass Tooltip */}
      {tooltip &&
        sidebarCollapsed &&
        createPortal(
          <div
            role="tooltip"
            className="rex-glass rex-popover-in pointer-events-none fixed z-[80] -translate-y-1/2 whitespace-nowrap rounded-control px-2.5 py-1 text-[12px] font-medium text-fg"
            style={{ top: tooltip.top, left: tooltip.left }}
          >
            {tooltip.label}
          </div>,
          document.body,
        )}

      {/* Environment & Home Board Quick Switcher Popover */}
      <EnvironmentPopover
        open={envPopOpen}
        anchorRect={envPopRect}
        environments={environments}
        activeEnvironmentId={activeEnvironmentId}
        boards={activeBoards}
        activeBoardId={activeBoard?.id}
        onClose={() => setEnvPopOpen(false)}
        onSelectEnvironment={handleSelectEnvironment}
        onCreateEnvironment={() =>
          setEnvDialog({ open: true, mode: "create", env: null })
        }
        onEditEnvironment={(env) =>
          setEnvDialog({ open: true, mode: "edit", env })
        }
        onSelectBoard={handleSelectBoard}
        onEditCurrentBoard={handleEditCurrentBoard}
        onManageBoards={onManageBoards}
        onImportBoard={onImportBoard}
      />

      {/* Environment Create / Edit / Delete Dialog */}
      <EnvironmentDialog
        open={envDialog.open}
        mode={envDialog.mode}
        environment={envDialog.env}
        onClose={() => setEnvDialog((prev) => ({ ...prev, open: false }))}
      />

      {/* Sidebar Item Right-Click Context Menu */}
      <FloatingMenu
        open={ctxMenu.open}
        onClose={() => setCtxMenu({ open: false, point: null, itemId: null })}
        point={ctxMenu.point}
        items={ctxMenuItems}
        minWidth={188}
      />
    </>
  );
}
