import { useCallback, useEffect, useRef, useState } from "react";
import { Settings } from "lucide-react";
import {
  ChevronLeftIcon,
  ChevronRightIcon,
  ClockIcon,
  PlayFillIcon,
  SearchIcon,
} from "@/design-system/icons";
import { EmptyFilmIllustration } from "@/design-system/illustrations";
import { Sidebar } from "@/components/layout/Sidebar";
import { DrivembyConnectDialog } from "@/components/library/DrivembyConnectDialog";
import { SmbShareDialog } from "@/components/library/SmbShareDialog";
import { Button, EmptyState, IconButton } from "@/components/ui/Primitives";
import { ToastContainer } from "@/components/ui/ToastContainer";
import { usePrimaryCatalog } from "@/data/hooks";
import { dictionaries } from "@/i18n";
import { openSettingsWindow, playerOpenWindow } from "@/lib/tauri";
import { CalendarPage } from "@/pages/main/CalendarPage";
import { HistoryPage } from "@/pages/main/HistoryPage";
import { HomePage } from "@/pages/main/HomePage";
import { LibrariesPage } from "@/pages/main/LibrariesPage";
import { LibraryBrowsePage } from "@/pages/main/LibraryBrowsePage";
import { MediaDetailPage } from "@/pages/main/MediaDetailPage";
import {
  FavoritesPage,
  WatchlistPage,
} from "@/pages/main/WatchCollectionPages";
import { WatchingPage } from "@/pages/main/WatchingPage";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import type { CatalogView } from "@/types/phase1";

export function MainWindow() {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];

  const frame = useNavStore((s) => s.currentFrame());
  const canBack = useNavStore((s) => s.canGoBack());
  const canForward = useNavStore((s) => s.canGoForward());
  const goBack = useNavStore((s) => s.goBack);
  const goForward = useNavStore((s) => s.goForward);
  const push = useNavStore((s) => s.push);
  const navigateRoot = useNavStore((s) => s.navigateRoot);

  const { catalog } = usePrimaryCatalog();
  const mainScrollRef = useRef<HTMLElement | null>(null);

  const [drivembyModal, setDrivembyModal] = useState<{
    open: boolean;
    mode: "connect" | "manage";
    catalog?: CatalogView | null;
  }>({ open: false, mode: "connect" });
  const [smbModalOpen, setSmbModalOpen] = useState(false);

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
  }, [goBack, goForward, getScrollTop]);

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
      case "history":
        return t.watch.history.title;
      case "libraries":
        return t.library.title;
      case "my":
        return t.nav.my;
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
            initialSeasonId={route.seasonId}
            seedItem={route.seedItem}
            onBack={() => goBack(getScrollTop())}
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
        return <CalendarPage />;
      case "my":
        return (
          <div className="rex-page-pad mx-auto max-w-[820px] space-y-6 py-6">
            <h1 className="text-[28px] font-bold text-fg">{t.nav.my}</h1>
            <div className="rex-card flex flex-wrap items-center justify-between gap-4 p-5">
              <div>
                <div className="text-[16px] font-semibold text-fg">
                  {catalog ? catalog.userName : t.status.notConnected}
                </div>
                <div className="mt-0.5 text-[13px] text-fg-muted">
                  {catalog
                    ? `${catalog.name} · ${catalog.latestServerUrl || catalog.serverUrl}`
                    : t.home.onboarding.desc}
                </div>
              </div>
              <div className="flex items-center gap-2">
                {catalog && (
                  <Button
                    variant="secondary"
                    size="sm"
                    leftIcon={<ClockIcon size={15} />}
                    onClick={() =>
                      push(
                        { name: "history", catalogId: catalog.id },
                        { scrollTop: getScrollTop() },
                      )
                    }
                  >
                    {t.watch.watching.history}
                  </Button>
                )}
                <Button
                  variant="primary"
                  size="sm"
                  onClick={() => navigateRoot("libraries")}
                >
                  {t.library.title}
                </Button>
              </div>
            </div>
          </div>
        );
      case "search":
        if (catalog && catalog.authState === "ok") {
          return (
            <LibraryBrowsePage
              catalogId={catalog.id}
              initialKind="all"
              getScrollTop={getScrollTop}
            />
          );
        }
        return (
          <div className="rex-page-pad py-12">
            <EmptyState
              illustration={<EmptyFilmIllustration />}
              title={t.nav.search}
              description={t.home.placeholderNotice}
              actions={
                <Button
                  variant="primary"
                  onClick={() => navigateRoot("libraries")}
                >
                  {t.library.title}
                </Button>
              }
            />
          </div>
        );
      default:
        return (
          <div className="rex-page-pad py-12">
            <EmptyState
              illustration={<EmptyFilmIllustration />}
              title={topbarTitle}
              description={t.home.placeholderNotice}
              actions={
                <Button
                  variant="secondary"
                  onClick={() => navigateRoot("home")}
                >
                  {t.nav.home}
                </Button>
              }
            />
          </div>
        );
    }
  };

  return (
    <div className="flex h-full w-full overflow-hidden bg-page text-fg">
      <Sidebar />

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
                onClick={() => navigateRoot("search")}
                className="hidden h-8 cursor-pointer items-center gap-2 rounded-control border border-line bg-group px-3 text-[12px] text-fg-muted transition-colors hover:border-line-strong hover:text-fg md:flex"
              >
                <SearchIcon size={14} />
                <span>{t.toolbar.quickSearch}</span>
              </button>

              <Button
                variant="secondary"
                size="sm"
                leftIcon={<Settings size={14} />}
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
        open={smbModalOpen}
        mode="add"
        onClose={() => setSmbModalOpen(false)}
      />

      <ToastContainer />
    </div>
  );
}
