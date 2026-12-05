import { OnboardingDialog } from "@/components/layout/OnboardingDialog";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  ChevronLeftIcon,
  ChevronRightIcon,
  CommandIcon,
  PlayFillIcon,
  SearchIcon,
  SettingsIcon,
} from "@/design-system/icons";
import {
  ImportBoardDialog,
  ManageBoardsDialog,
} from "@/components/board/HomeConfigDialogs";
import { Sidebar } from "@/components/layout/Sidebar";
import { DrivembyConnectDialog } from "@/components/library/DrivembyConnectDialog";
import { SmbShareDialog } from "@/components/library/SmbShareDialog";
import { CommandPalette } from "@/components/ui/CommandPalette";
import { Button, IconButton } from "@/components/ui/Primitives";
import { ToastContainer } from "@/components/ui/ToastContainer";
import { usePrimaryCatalog } from "@/data/hooks";
import { dictionaries } from "@/i18n";
import { listenPlayerSmbBinding, openSettingsWindow, playerOpenWindow } from "@/lib/tauri";
import { CalendarPage } from "@/pages/main/CalendarPage";
import { DiscoverPage } from "@/pages/main/DiscoverPage";
import { DownloadPage } from "@/pages/main/DownloadPage";
import { HistoryPage } from "@/pages/main/HistoryPage";
import { HomePage } from "@/pages/main/HomePage";
import { LibrariesPage } from "@/pages/main/LibrariesPage";
import { LibraryBrowsePage } from "@/pages/main/LibraryBrowsePage";
import { MediaDetailPage } from "@/pages/main/MediaDetailPage";
import { ModuleBrowserPage } from "@/pages/main/ModuleBrowserPage";
import { ModuleDetailPage } from "@/pages/main/ModuleDetailPage";
import { MyPage } from "@/pages/main/MyPage";
import { PersonDetailPage } from "@/pages/main/PersonDetailPage";
import { RawFilesPage } from "@/pages/main/RawFilesPage";
import { SearchPage } from "@/pages/main/SearchPage";
import { SectionAllPage } from "@/pages/main/SectionAllPage";
import { SubscriptionPage } from "@/pages/main/SubscriptionPage";
import {
  FavoritesPage,
  WatchlistPage,
} from "@/pages/main/WatchCollectionPages";
import { WatchingPage } from "@/pages/main/WatchingPage";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import type { CatalogView, SmbBindPrefill } from "@/types/phase1";

export function MainWindow() {
  const locale = useAppStore((s) => s.locale);
  const showOnboarding = useAppStore((s) => s.settingsMap["onboarding.completed"]?.value === false);
  const commandPaletteOpen = useAppStore((s) => s.commandPaletteOpen);
  const setCommandPaletteOpen = useAppStore((s) => s.setCommandPaletteOpen);
  const toggleCommandPalette = useAppStore((s) => s.toggleCommandPalette);
  const t = dictionaries[locale];

  const frame = useNavStore((s) => s.currentFrame());
  const canBack = useNavStore((s) => s.canGoBack());
  const canForward = useNavStore((s) => s.canGoForward());
  const goBack = useNavStore((s) => s.goBack);
  const goForward = useNavStore((s) => s.goForward);
  const navigateRoot = useNavStore((s) => s.navigateRoot);

  const { catalog } = usePrimaryCatalog();
  const mainScrollRef = useRef<HTMLElement | null>(null);

  const [drivembyModal, setDrivembyModal] = useState<{
    open: boolean;
    mode: "connect" | "manage";
    catalog?: CatalogView | null;
  }>({ open: false, mode: "connect" });
  const [smbModalOpen, setSmbModalOpen] = useState(false);
  const [playerSmbBinding, setPlayerSmbBinding] = useState<{ prefill: SmbBindPrefill | null } | null>(null);
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    void listenPlayerSmbBinding((prefill) => {
      if (active) setPlayerSmbBinding({ prefill });
    }).then((dispose) => {
      if (active) unlisten = dispose;
      else dispose();
    }, () => {});
    return () => { active = false; unlisten?.(); };
  }, []);
  const [manageBoardsOpen, setManageBoardsOpen] = useState(false);
  const [importBoardOpen, setImportBoardOpen] = useState(false);

  const getScrollTop = useCallback(
    () => mainScrollRef.current?.scrollTop ?? 0,
    [],
  );

  // Restore scroll position & trigger focus when switching frames
  useEffect(() => {
    const el = mainScrollRef.current;
    if (!el) return;
    window.requestAnimationFrame(() => {
      el.scrollTop = frame.scrollTop || 0;
      if (frame.focusKey) {
        const target = el.querySelector<HTMLElement>(
          `[data-focus-key="${CSS.escape(frame.focusKey)}"]`,
        );
        target?.focus({ preventScroll: true });
      }
    });
  }, [frame.id, frame.scrollTop, frame.focusKey]);

  // Global navigation shortcuts (Alt+Left/Right, Backspace outside inputs, mouse XButton1/2)
  // and disable native WebView2 context menu outside inputs (§1.7).
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        const recording = target?.closest?.('[data-recording="true"]');
        if (!recording) {
          e.preventDefault();
          toggleCommandPalette();
          return;
        }
      }

      if (e.altKey && e.key === "ArrowLeft") {
        e.preventDefault();
        goBack(getScrollTop());
      } else if (e.altKey && e.key === "ArrowRight") {
        e.preventDefault();
        goForward(getScrollTop());
      } else if (e.key === "Backspace" && !inInput) {
        if (useNavStore.getState().canGoBack()) {
          e.preventDefault();
          goBack(getScrollTop());
        }
      }
    };

    const onMouseUp = (e: MouseEvent) => {
      if (e.button === 3) {
        e.preventDefault();
        goBack(getScrollTop());
      } else if (e.button === 4) {
        e.preventDefault();
        goForward(getScrollTop());
      }
    };

    const onContextMenu = (e: MouseEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.isContentEditable);
      if (!inInput) {
        e.preventDefault();
      }
    };

    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("mouseup", onMouseUp);
    window.addEventListener("contextmenu", onContextMenu);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("mouseup", onMouseUp);
      window.removeEventListener("contextmenu", onContextMenu);
    };
  }, [goBack, goForward, getScrollTop, toggleCommandPalette]);

  const route = frame.route;
  const isDetailRoute = route.name === "detail";

  const topbarTitle = (() => {
    switch (route.name) {
      case "home":
        return t.nav.home;
      case "discover":
        return t.nav.discover;
      case "search":
        return t.nav.search;
      case "watching":
        return t.watch.watching.title;
      case "calendar":
        return t.nav.calendar;
      case "watchlist":
        return t.watch.watchlist.title;
      case "favorites":
        return t.watch.favorites.title;
      case "subscription":
        return t.watchExtra.subscription.title;
      case "download":
        return t.watchExtra.download.title;
      case "history":
        return t.watch.history.title;
      case "libraries":
        return t.library.title;
      case "my":
        return t.nav.my;
      case "moduleBrowser":
        return t.discover.browser.title;
      case "moduleDetail":
        return route.widgetId;
      case "person":
        return route.personName ?? route.nameLabel ?? route.personId;
      case "rawFiles":
        return route.sourceName;
      case "sectionAll":
        return route.title;
      case "libraryBrowse":
        return route.boxSetName ?? `${catalog?.name ?? "Drivemby"} · ${t.browse.kind[route.kind]}`;
      case "detail":
        return "";
    }
  })();

  const openConnectDrivemby = () =>
    setDrivembyModal({ open: true, mode: "connect", catalog: null });

  const openManageDrivemby = (cat: CatalogView) =>
    setDrivembyModal({ open: true, mode: "manage", catalog: cat });

  const renderPage = () => {
    switch (route.name) {
      case "home":
        return (
          <HomePage
            onConnectDrivemby={openConnectDrivemby}
            onManageDrivemby={openManageDrivemby}
            onAddSmb={() => setSmbModalOpen(true)}
            getScrollTop={getScrollTop}
          />
        );
      case "libraries":
        return <LibrariesPage />;
      case "libraryBrowse":
        return (
          <LibraryBrowsePage
            catalogId={route.catalogId}
            initialKind={route.kind}
            viewId={route.viewId}
            boxSetId={route.boxSetId}
            boxSetName={route.boxSetName}
            initialSortBy={route.sortBy}
            initialSortOrder={route.sortOrder}
            getScrollTop={getScrollTop}
          />
        );
      case "detail":
        return (
          <MediaDetailPage
            catalogId={route.catalogId}
            itemId={route.itemId}
            rexscriptItem={route.rexscriptItem}
            initialSeasonId={route.seasonId}
            seedItem={route.seedItem}
            onBack={() => goBack(getScrollTop())}
            getScrollTop={getScrollTop}
          />
        );
      case "watching":
        return (
          <WatchingPage
            onConnectDrivemby={openConnectDrivemby}
            getScrollTop={getScrollTop}
          />
        );
      case "watchlist":
        return (
          <WatchlistPage
            onConnectDrivemby={openConnectDrivemby}
            getScrollTop={getScrollTop}
          />
        );
      case "favorites":
        return (
          <FavoritesPage
            onConnectDrivemby={openConnectDrivemby}
            getScrollTop={getScrollTop}
          />
        );
      case "history":
        return (
          <HistoryPage
            catalogId={route.catalogId}
            getScrollTop={getScrollTop}
          />
        );
      case "calendar":
        return <CalendarPage getScrollTop={getScrollTop} />;
      case "subscription":
        return <SubscriptionPage getScrollTop={getScrollTop} />;
      case "download":
        return <DownloadPage getScrollTop={getScrollTop} />;
      case "my":
        return <MyPage getScrollTop={getScrollTop} />;
      case "discover":
        return <DiscoverPage getScrollTop={getScrollTop} />;
      case "search":
        return <SearchPage getScrollTop={getScrollTop} />;
      case "moduleBrowser":
        return <ModuleBrowserPage getScrollTop={getScrollTop} />;
      case "moduleDetail":
        return (
          <ModuleDetailPage
            installId={route.installId}
            widgetId={route.widgetId}
            getScrollTop={getScrollTop}
          />
        );
      case "person":
        return (
          <PersonDetailPage
            personId={route.personId}
            personName={route.personName ?? route.nameLabel}
            catalogId={route.catalogId}
            installId={route.installId}
            roleHint={route.roleHint}
            avatarUrl={route.avatarUrl}
            getScrollTop={getScrollTop}
          />
        );
      case "rawFiles":
        return (
          <RawFilesPage
            rootKind={route.rootKind}
            rootId={route.rootId}
            sourceName={route.sourceName}
            relSegments={route.relSegments}
            getScrollTop={getScrollTop}
          />
        );
      case "sectionAll":
        return (
          <SectionAllPage
            title={route.title}
            section={route.section}
            getScrollTop={getScrollTop}
          />
        );
    }
  };

  return (
    <div className="flex h-full w-full overflow-hidden bg-page text-fg">
      <Sidebar
        getScrollTop={getScrollTop}
        onManageBoards={() => setManageBoardsOpen(true)}
        onImportBoard={() => setImportBoardOpen(true)}
      />

      <div className="flex min-w-0 flex-1 flex-col">
        {/* Regular 52px Topbar (hidden on detail route, which owns a transparent Hero topbar) */}
        {!isDetailRoute && (
          <header
            data-tauri-drag-region
            className="flex shrink-0 items-center justify-between gap-4 border-b border-line bg-surface px-5"
            style={{ height: "var(--topbar-height)" }}
          >
            <div className="flex min-w-0 items-center gap-3">
              <div className="flex items-center gap-1">
                <IconButton
                  label={t.common.back}
                  size="sm"
                  variant="surface"
                  disabled={!canBack}
                  onClick={() => goBack(getScrollTop())}
                >
                  <ChevronLeftIcon size={15} />
                </IconButton>
                <IconButton
                  label={t.common.forward}
                  size="sm"
                  variant="surface"
                  disabled={!canForward}
                  onClick={() => goForward(getScrollTop())}
                >
                  <ChevronRightIcon size={15} />
                </IconButton>
              </div>
              <h1 className="truncate text-[16px] font-semibold text-fg">
                {topbarTitle}
              </h1>
            </div>

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => setCommandPaletteOpen(true)}
                className="hidden h-8 cursor-pointer items-center gap-1.5 rounded-control border border-line bg-group px-2.5 text-[12px] text-fg-muted transition-colors hover:border-line-strong hover:text-fg sm:flex"
              >
                <CommandIcon size={13} />
                <span>{t.sidebar.goOpen}</span>
                <kbd className="rounded bg-surface px-1 py-0.5 font-mono-code text-[12px] text-fg-subtle tabular-nums">
                  {t.sidebar.goOpenShortcut}
                </kbd>
              </button>

              <button
                type="button"
                onClick={() => navigateRoot("search")}
                className="hidden h-8 cursor-pointer items-center gap-2 rounded-control border border-line bg-group px-3 text-[12px] text-fg-muted transition-colors hover:border-line-strong hover:text-fg md:flex"
              >
                <SearchIcon size={14} />
                <span>{t.toolbar.quickSearch}</span>
              </button>

              <Button
                variant="secondary"
                size="sm"
                leftIcon={<SettingsIcon size={14} />}
                onClick={() => void openSettingsWindow()}
              >
                {t.toolbar.openSettings}
              </Button>

              {import.meta.env.DEV && (
                <Button
                  variant="ghost"
                  size="sm"
                  leftIcon={<PlayFillIcon size={13} />}
                  onClick={() => void playerOpenWindow()}
                >
                  {t.toolbar.openPlayerTest}
                </Button>
              )}
            </div>
          </header>
        )}

        {/* Main Scroll Container with CSS Container Query `@container/main` */}
        <main
          ref={mainScrollRef}
          className="rex-main-container rex-scroll @container/main flex-1"
        >
          {renderPage()}
        </main>
      </div>

      {showOnboarding && <OnboardingDialog />}

      {/* Global Dialogs & Toasts */}
      <DrivembyConnectDialog
        open={drivembyModal.open}
        mode={drivembyModal.mode}
        catalog={drivembyModal.catalog}
        focusPassword={
          drivembyModal.mode === "manage" &&
          drivembyModal.catalog?.authState !== "ok"
        }
        onClose={() => setDrivembyModal((p) => ({ ...p, open: false }))}
      />

      <SmbShareDialog
        open={smbModalOpen || Boolean(playerSmbBinding)}
        mode={playerSmbBinding ? "bind" : "add"}
        bindPrefill={playerSmbBinding?.prefill}
        focusField={playerSmbBinding?.prefill ? "user" : undefined}
        onClose={() => { setSmbModalOpen(false); setPlayerSmbBinding(null); }}
      />

      <CommandPalette
        open={commandPaletteOpen}
        onClose={() => setCommandPaletteOpen(false)}
        getScrollTop={getScrollTop}
        onManageBoards={() => setManageBoardsOpen(true)}
        onImportBoard={() => setImportBoardOpen(true)}
      />

      <ManageBoardsDialog
        open={manageBoardsOpen}
        onClose={() => setManageBoardsOpen(false)}
        onOpenImport={() => {
          setManageBoardsOpen(false);
          setImportBoardOpen(true);
        }}
      />

      <ImportBoardDialog
        open={importBoardOpen}
        onClose={() => setImportBoardOpen(false)}
      />

      <ToastContainer />
    </div>
  );
}
