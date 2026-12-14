import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "@/app/App";
import { BoardSection } from "@/components/board/BoardSection";
import { AddSectionDialog } from "@/components/board/AddSectionDialog";
import { AddToHomeQuickDialog } from "@/components/board/HomeConfigDialogs";
import { DrivembyConnectDialog } from "@/components/library/DrivembyConnectDialog";
import { OnboardingCard } from "@/components/watch/OnboardingCard";
import { Dialog } from "@/components/ui/Dialog";
import { Select } from "@/components/ui/Select";
import { useAppEventBridge } from "@/data/eventBridge";
import { MainWindow } from "@/pages/MainWindow";
import { dictionaries } from "@/i18n";
import { CalendarPage } from "@/pages/main/CalendarPage";
import { DiscoverPage } from "@/pages/main/DiscoverPage";
import { LibrariesPage } from "@/pages/main/LibrariesPage";
import { MediaDetailPage } from "@/pages/main/MediaDetailPage";
import { ModuleBrowserPage } from "@/pages/main/ModuleBrowserPage";
import { ModuleDetailPage } from "@/pages/main/ModuleDetailPage";
import { MyPage } from "@/pages/main/MyPage";
import { PersonDetailPage } from "@/pages/main/PersonDetailPage";
import { RawFilesPage } from "@/pages/main/RawFilesPage";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { useNavStore } from "@/stores/navStore";
import { useSearchStore } from "@/stores/searchStore";
import { useToastStore } from "@/stores/toastStore";
import type { BytesStr, TicksStr } from "@/types/phase1";
import type { BoardSectionConfig, RawFileEntryDto, RawFilesListRequest } from "@/types/phase4";
import { board, catalog, environment, installedModule, itemList, movie, section } from "./fixtures";
import { renderWithQueries, resetStores } from "./render";
import { emitEvent, enableTauri, invokeMock, listenMock, stubCommand } from "./tauriMock";

const t = dictionaries.en;
const top = () => 0;

beforeEach(resetStores);

function stubMainWindow() {
  enableTauri();
  stubCommand("drivemby_catalog_list", () => [catalog]);
  stubCommand("environment_save_route", () => undefined);
  stubCommand("search_history_list", () => []);
  stubCommand("subscription_list", () => []);
  stubCommand("download_list", () => []);
  stubCommand("board_list", () => [board]);
}

describe("Phase 4 main-window fixes", () => {
  it("reads only the module schema and opens the trusted settings window from both module entry points", async () => {
    stubMainWindow();
    const module = {
      ...installedModule, isDisabled: true, locationKind: "remote", hasPreviousVersion: true,
      metadata: {
        ...installedModule.metadata, globalParams: [{ name: "key", title: "API key", type: "input", sensitive: true, value: "fixture-secret" }],
      },
    };
    stubCommand("rexscript_list_modules", () => [module]);
    stubCommand("open_settings_window", () => undefined);
    stubCommand("app_get_about_info", () => ({ tmdbKeyConfigured: false }));
    const moduleSection: BoardSectionConfig = {
      ...section,
      source: { kind: "rexscript", installId: module.installId, widgetId: module.widgetId, moduleId: "trending", params: {} },
    };
    const view = renderWithQueries(<>
      <ModuleDetailPage widgetId={module.widgetId} getScrollTop={top} />
      <BoardSection section={moduleSection} onOpenItem={vi.fn()} onOpenSectionAll={vi.fn()} />
    </>);
    expect(await screen.findByText("API key")).toBeVisible();
    expect(screen.queryByText("fixture-secret")).not.toBeInTheDocument();
    await userEvent.click(within(screen.getByTestId("module-detail-page"))
      .getByRole("button", { name: t.discover.detail.manageInSettings }));
    await userEvent.click(within(screen.getByTestId("board-section-missing-module"))
      .getByRole("button", { name: t.board.editor.gotoModules }));
    expect(invokeMock.mock.calls.filter(([name]) => name === "open_settings_window"))
      .toEqual([["open_settings_window", { pane: "modules" }], ["open_settings_window", { pane: "modules" }]]);
    view.rerender(<DiscoverPage getScrollTop={top} />);
    expect(await screen.findByText(t.discover.tmdbKeyBanner)).toBeVisible();
    for (const name of ["get_tmdb_config", "get_module_params", "set_module_enabled", "update_module", "rollback_module", "uninstall_module", "set_module_params"]) {
      expect(invokeMock.mock.calls.some(([command]) => command === `rexscript_${name}`)).toBe(false);
    }
  });

  it("opens RexScript cards with seed data, loads module detail and plays a resolved candidate", async () => {
    stubMainWindow();
    stubCommand("app_get_about_info", () => ({ tmdbKeyConfigured: true }));
    stubCommand("rexscript_list_modules", () => [{ ...installedModule, capabilities: ["list", "detail", "stream"] }]);
    const media = {
      id: "plugin-film", type: "movie", title: "Plugin Film", rating: 8.5,
      releaseDate: "2024-05-01", description: "Seed overview",
      link: "https://example.com/plugin-film", posterPath: "https://example.com/poster.jpg",
      backdropPath: "https://example.com/backdrop.jpg",
    };
    stubCommand("rexscript_list", () => [media]);
    let finishDetail!: (value: object) => void;
    const pending = new Promise<object>((resolve) => { finishDetail = resolve; });
    stubCommand("rexscript_detail", () => pending);
    stubCommand("rexscript_resolve_stream", () => [{ candidateId: "stream", name: "Candidate" }]);
    stubCommand("playback_start_module", () => ({ generation: 1 }));
    useNavStore.getState().navigateRoot("discover");
    renderWithQueries(<MainWindow />);
    await userEvent.click(await screen.findByRole("button", { name: t.board.editor.viewDetails }));
    const detail = screen.getByTestId("rexscript-media-detail");
    expect(within(detail).getByText("Seed overview")).toBeVisible();
    expect(within(detail).getByText("2024 · 8.5")).toBeVisible();
    expect(within(detail).getByAltText(media.title)).toHaveAttribute("src", expect.stringContaining("rex-img.localhost/ext"));
    expect(useNavStore.getState().currentFrame().route).toMatchObject({
      name: "detail", rexscriptItem: { installId: installedModule.installId, item: media },
    });
    await act(async () => finishDetail({ id: media.id, description: "Full module description" }));
    expect(await within(detail).findByText("Full module description")).toBeVisible();
    expect(invokeMock).toHaveBeenCalledWith("rexscript_detail", {
      request: { installId: installedModule.installId, args: { abi: "link", link: media.link }, locale: "en" },
    });
    await userEvent.click(within(detail).getByRole("button", { name: "Resolve streams and play" }));
    expect(invokeMock).toHaveBeenCalledWith("playback_start_module", {
      request: expect.objectContaining({ candidateId: "stream", title: media.title }),
    });
    await userEvent.click(within(detail).getByRole("button", { name: "Search for this title in libraries" }));
    expect(useSearchStore.getState()).toMatchObject({ committedQuery: media.title, selectedSourceIds: [`catalog:${catalog.id}`] });
    expect(window.localStorage.getItem("rex.search.recent")).not.toContain(media.link);
    act(() => { useSearchStore.getState().clearQuery(); });
    const recent = await screen.findByRole("heading", { name: t.search.zeroQuery.recentOpened });
    await userEvent.click(within(recent.closest("section")!).getByRole("button", { name: /Plugin Film.*2024/ }));
    expect(screen.getByTestId("rexscript-media-detail")).toBeVisible();
    expect(invokeMock.mock.calls.some(([name]) => name === "drivemby_get_item")).toBe(false);
  });

  it("gives an open Select the first Escape inside a Dialog", async () => {
    const close = vi.fn();
    renderWithQueries(<Dialog open title="Edit source" onClose={close}>
      <Select value="one" options={[{ value: "one", label: "First" }]} onChange={vi.fn()} />
    </Dialog>);
    const user = userEvent.setup();
    const select = screen.getByRole("combobox");
    await user.click(select);
    expect(screen.getByRole("listbox")).toBeVisible();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(close).not.toHaveBeenCalled();
    expect(select).toHaveFocus();
    await user.keyboard("{Escape}");
    expect(close).toHaveBeenCalledOnce();
  });

  it("blocks locked Home edits and direct add-section confirmations", async () => {
    stubMainWindow();
    stubCommand("board_update", () => board);
    useEnvironmentStore.getState().hydrateBoards(environment.id, [board]);
    useAppStore.getState().applySettingEvent("interface.lockHomeBoard", true, 1);
    const user = userEvent.setup();
    const view = renderWithQueries(<MainWindow />);
    await user.click(screen.getByTestId("environment-switcher-btn"));
    await user.click(within(screen.getByTestId("environment-popover"))
      .getByRole("button", { name: t.environment.editCurrentHome }));
    expect(useEnvironmentStore.getState().boardEditor.active).toBe(false);
    act(() => useAppStore.getState().setCommandPaletteOpen(true));
    await user.click(screen.getByTestId("palette-item-action:editHome"));
    expect(useEnvironmentStore.getState().boardEditor.active).toBe(false);
    view.rerender(<AddToHomeQuickDialog
      open defaultTitle="Blocked" onClose={vi.fn()} onBuildSource={() => section.source}
    />);
    await user.click(screen.getByTestId("add-to-home-confirm"));
    expect(invokeMock.mock.calls.some(([name]) => name === "board_update")).toBe(false);
    expect(useToastStore.getState().toasts.at(-1)?.actionLabel).toBe(t.board.editor.gotoInterfaceUnlock);
  });

  it("hydrates subscription activity and honors active=false in subsequent events", async () => {
    stubMainWindow();
    stubCommand("app_get_about_info", () => ({ selfHostedSubActive: true }));
    stubCommand("settings_get_all", () => []);
    stubCommand("environment_list", () => [environment]);
    function Bridge() {
      useAppEventBridge("main");
      return null;
    }
    renderWithQueries(<Bridge />);
    await waitFor(() => expect(useEnvironmentStore.getState().selfHostedSubConfigured).toBe(true));
    await waitFor(() => expect(listenMock).toHaveBeenCalledWith("service-config://changed", expect.any(Function)));
    act(() => emitEvent("service-config://changed", { serviceKind: "self_hosted_sub", serviceId: "self_hosted_sub", hasSecret: true, active: false, rev: 2 }));
    expect(useEnvironmentStore.getState().selfHostedSubConfigured).toBe(false);
    act(() => emitEvent("service-config://changed", { serviceKind: "self_hosted_sub", serviceId: "self_hosted_sub", hasSecret: true, rev: 3 }));
    expect(useEnvironmentStore.getState().selfHostedSubConfigured).toBe(true);
  });

  it("offers four onboarding steps after a false setting and supports skipping on reentry", async () => {
    stubMainWindow();
    const set = vi.fn(({ request }) => ({ key: "onboarding.completed", value: true, rev: (request as { expectedRev: number }).expectedRev + 1 }));
    stubCommand("settings_set", set);
    renderWithQueries(<MainWindow />);
    expect(screen.queryByRole("dialog", { name: /Welcome to Rex/ })).not.toBeInTheDocument();
    const user = userEvent.setup();
    act(() => useAppStore.getState().applySettingEvent("onboarding.completed", false, 1));
    expect(screen.getByRole("dialog", { name: /Welcome to Rex/ })).toHaveTextContent(t.settingsPanes.onboarding.disclaimerText);
    for (let step = 1; step <= 4; step++) {
      expect(screen.getByRole("progressbar")).toHaveAttribute("value", String(step));
      await user.click(screen.getByRole("button", { name: step < 4 ? "Next" : "Finish" }));
    }
    expect(set).toHaveBeenCalledWith({ request: { key: "onboarding.completed", value: true, expectedRev: 1 } });
    act(() => useAppStore.getState().applySettingEvent("onboarding.completed", false, 3));
    await user.click(screen.getByRole("button", { name: "Skip tour" }));
    expect(screen.queryByRole("dialog", { name: /Welcome to Rex/ })).not.toBeInTheDocument();
    expect(set).toHaveBeenCalledTimes(2);
    renderWithQueries(<OnboardingCard onConnectDrivemby={vi.fn()} />);
    expect(screen.getByText(t.home.onboarding.portNotice)).toBeInTheDocument();
  });

  it("renders all Drivemby genre views and browses only the selected folder", async () => {
    stubMainWindow();
    stubCommand("smb_share_list", () => []);
    stubCommand("local_folder_list", () => []);
    stubCommand("drivemby_catalog_list", () => [catalog, {
      ...catalog, id: "signed-out", name: "Signed-out library", authState: "needs_login",
    }]);
    const names = ["剧情", "综艺", "动作", "科幻", "悬疑", "喜剧", "动画", "音乐", "未分类"];
    stubCommand("drivemby_get_views", () => itemList(...names.map((name, index) => movie(name, {
      id: `genre-${index}`, itemType: "CollectionFolder", isFolder: true, collectionType: null,
      images: { primaryUrl: `rex-img://localhost/library/genre-${index}/Primary/0` },
    }))));
    const getItems = vi.fn(() => itemList(movie("Genre selection")));
    stubCommand("drivemby_get_items", getItems);
    useNavStore.getState().navigateRoot("libraries");
    renderWithQueries(<MainWindow />);
    const cards = await Promise.all(names.map((name) => screen.findByRole("button", { name })));
    cards.forEach((card, index) => {
      const image = card.querySelector("img");
      expect(image).toHaveAttribute("src", expect.stringContaining(`/genre-${index}/Primary/0`));
      expect(image?.closest(".aspect-video")).toBeInTheDocument();
    });
    expect(screen.getByText(t.status.authExpired)).toBeVisible();
    expect(screen.queryByText(/CollectionFolder|needs_login/)).not.toBeInTheDocument();
    const header = within(screen.getByRole("banner"));
    expect(header.queryByText(/Debug Player/)).not.toBeInTheDocument();
    expect(header.queryByRole("button", { name: t.nav.settings })).not.toBeInTheDocument();
    expect(screen.getByTestId("sidebar-go-open-btn")).toBeInTheDocument();

    await userEvent.click(cards[7]);
    expect(screen.getByRole("heading", { name: `${catalog.name} · ${names[7]}` })).toBeVisible();
    expect(await screen.findByText("Genre selection")).toBeVisible();
    expect(getItems).toHaveBeenCalledWith(expect.objectContaining({
      catalogId: catalog.id, params: expect.objectContaining({ parentId: "genre-7", recursive: true }),
    }));
  });

  it.each(["https://drivemby.com", "https://drivemby.com/emby"])("shows the primary Drivemby preset and probes %s", async (serverUrl) => {
    const probe = vi.fn(() => ({ resolvedBaseUrl: serverUrl }));
    enableTauri();
    stubCommand("drivemby_probe", probe);
    const savedCatalog = serverUrl.endsWith("/emby")
      ? { ...catalog, serverUrl, latestServerUrl: serverUrl }
      : undefined;
    renderWithQueries(<DrivembyConnectDialog open mode={savedCatalog ? "manage" : "connect"}
      catalog={savedCatalog} onClose={vi.fn()} />);
    expect(screen.getByRole("combobox", { name: t.drivemby.field.server })).toHaveTextContent(/drivemby\.com$/);
    await userEvent.click(screen.getByRole("button", { name: t.drivemby.action.test }));
    expect(probe).toHaveBeenCalledWith({ input: { serverUrl, allowHttp: false } });
  });

  it("persists a local library card order after dragging its handle", async () => {
    enableTauri();
    stubCommand("drivemby_catalog_list", () => []);
    stubCommand("smb_share_list", () => []);
    const folders = ["First folder", "Second folder"].map((name, index) => ({
      id: String(index), name, rootPath: name, sortOrder: index, rev: 1, createdAt: 1, modifiedAt: 1,
    }));
    stubCommand("local_folder_list", () => folders);
    const view = renderWithQueries(<LibrariesPage />);
    await userEvent.click(await screen.findByRole("button", { name: t.common.reorder }));
    const source = screen.getByRole("button", { name: folders[0].name });
    const target = screen.getByRole("button", { name: folders[1].name });
    const dataTransfer = { setData: vi.fn(), effectAllowed: "", dropEffect: "" };
    fireEvent.dragStart(source, { dataTransfer });
    fireEvent.dragOver(target, { dataTransfer });
    expect(dataTransfer.dropEffect).toBe("move");
    fireEvent.drop(target, { dataTransfer });
    view.unmount();
    renderWithQueries(<LibrariesPage />);
    const paths = await screen.findAllByTitle(/folder/);
    expect(paths.map((el) => el.getAttribute("title"))).toEqual([folders[1].name, folders[0].name]);
  });

  it("keeps a disabled RexScript source when editing its section without selecting a replacement", async () => {
    enableTauri();
    const disabled = { ...installedModule, isDisabled: true };
    const alternative = { ...installedModule, installId: "different", widgetId: "rex.other", title: "Alternative module" };
    stubCommand("rexscript_list_modules", () => [disabled, alternative]);
    const edited: BoardSectionConfig = { ...section, source: {
      kind: "rexscript_module", widgetId: disabled.widgetId, moduleId: "trending", params: { genre: "drama" },
    } };
    const confirm = vi.fn();
    renderWithQueries(<AddSectionDialog open editingSection={edited} onClose={vi.fn()} onConfirm={confirm} />);
    await screen.findByRole("button", { name: alternative.title });
    const title = screen.getByLabelText(t.board.addDialog.sectionTitleLabel);
    fireEvent.change(title, { target: { value: "Renamed section" } });
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: t.common.save }));
    expect(confirm).toHaveBeenCalledWith(expect.objectContaining({ title: "Renamed section", source: edited.source }));
  });
});

describe("Phase 4 pages", () => {
  it("opens the module browser from Discover and filters installed modules by search, source and capability", async () => {
    enableTauri();
    stubCommand("drivemby_catalog_list", () => []);
    stubCommand("environment_save_route", () => undefined);
    stubCommand("rexscript_list_modules", () => [
      installedModule,
      { ...installedModule, installId: "local", widgetId: "rex.local", title: "Cinema local",
        locationKind: "local", capabilities: ["subtitle"], metadata: { ...installedModule.metadata, modules: [] } },
    ]);
    stubCommand("rexscript_list", () => []);
    const view = renderWithQueries(<DiscoverPage getScrollTop={top} />);
    await userEvent.click(screen.getByTestId("discover-module-browser-btn"));
    expect(useNavStore.getState().currentFrame().route).toEqual({ name: "moduleBrowser" });
    view.rerender(<ModuleBrowserPage getScrollTop={top} />);
    expect(await screen.findByTestId("module-card-rex.tmdb")).toBeInTheDocument();
    expect(screen.getByTestId("module-card-rex.local")).toBeInTheDocument();
    const search = screen.getByPlaceholderText(t.discover.browser.searchPlaceholder);
    const user = userEvent.setup();
    await user.type(search, "database");
    await waitFor(() => expect(screen.queryByTestId("module-card-rex.local")).not.toBeInTheDocument());
    await user.clear(search);
    await screen.findByTestId("module-card-rex.local");
    await user.click(screen.getByRole("radio", { name: t.discover.browser.sourceLocal }));
    expect(screen.queryByTestId("module-card-rex.tmdb")).not.toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: t.discover.browser.sourceAll }));
    await user.click(screen.getByRole("button", { name: t.discover.browser.capSubtitle }));
    expect(screen.getByTestId("module-card-rex.local")).toBeInTheDocument();
    expect(screen.queryByTestId("module-card-rex.tmdb")).not.toBeInTheDocument();
    await user.click(screen.getByTestId("module-card-rex.local"));
    expect(useNavStore.getState().currentFrame().route).toMatchObject({ name: "moduleDetail", widgetId: "rex.local" });
  });

  it("appends a module detail entry to the target home board using the current revision", async () => {
    enableTauri();
    useEnvironmentStore.getState().hydrateBoards(environment.id, [board]);
    stubCommand("rexscript_list_modules", () => [installedModule]);
    stubCommand("rexscript_get_module_params", () => []);
    const update = vi.fn(({ sections }) => ({ ...board, sections, rev: board.rev + 1 }));
    stubCommand("board_update", update);
    renderWithQueries(<ModuleDetailPage widgetId={installedModule.widgetId} getScrollTop={top} />);
    await userEvent.click(await screen.findByTestId("entry-add-home-trending"));
    await userEvent.click(screen.getByTestId("add-to-home-confirm"));
    await waitFor(() => expect(update).toHaveBeenCalledOnce());
    const sections = update.mock.calls[0][0].sections as BoardSectionConfig[];
    expect(update).toHaveBeenCalledWith(expect.objectContaining({ boardId: board.id, expectedRev: board.rev }));
    expect(sections[0]).toEqual(board.sections[0]);
    expect(sections[1]).toMatchObject({
      title: "Trending cinema", style: "fullWidthPoster", variant: "standard",
      source: { kind: "rexscript", installId: installedModule.installId, moduleId: "trending" },
    });
    expect(useEnvironmentStore.getState().boardsByEnv[environment.id][0].sections).toEqual(sections);
  });

  it.each([false, true])("adds a watchlist ticket only when reduced motion is disabled (%s)", async (reduced) => {
    enableTauri();
    useAppStore.getState().setReducedMotion(reduced ? "on" : "off", false);
    const item = movie("Ada's film", { people: [{ id: "p1", name: "Ada Actor", kind: "Actor" }] });
    const userData = { playbackPositionTicks: "0" as TicksStr, playCount: 0,
      played: false, isWatchlisted: true, isFavorite: false };
    stubCommand("drivemby_get_item", () => item);
    stubCommand("drivemby_get_next_up", () => itemList());
    stubCommand("drivemby_get_similar", () => itemList());
    stubCommand("drivemby_get_playback_info", () => ({ mediaSources: [] }));
    stubCommand("drivemby_set_watchlist", () => userData);
    stubCommand("smb_share_list", () => []);
    stubCommand("subscription_list", () => []);
    stubCommand("environment_save_route", () => undefined);
    renderWithQueries(<MediaDetailPage
      seedItem={item} catalogId={catalog.id} itemId={item.id} onBack={vi.fn()} getScrollTop={() => 250}
    />);
    expect(screen.queryByTestId("media-rating-strip")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: t.detail.watchlistAdd }));
    await waitFor(() => expect(useToastStore.getState().toasts).toEqual(
      expect.arrayContaining([expect.objectContaining({ message: t.detail.watchlistAdded })]),
    ));
    if (reduced) {
      expect(screen.queryByTestId("watchlist-ticket")).not.toBeInTheDocument();
    } else {
      expect(screen.getByTestId("watchlist-ticket")).toBeInTheDocument();
    }
    await userEvent.click(within(screen.getByTestId("cast-rail")).getByRole("button", { name: /Ada Actor/ }));
    expect(useNavStore.getState().currentFrame().route).toMatchObject({ name: "person", personId: "p1" });
    act(() => expect(useNavStore.getState().goBack()).toBe(true));
    expect(useNavStore.getState().currentFrame().scrollTop).toBe(250);
  });

  it("marks the selected calendar day with the original SVG and changes the week", async () => {
    renderWithQueries(<CalendarPage getScrollTop={top} />);
    const strip = screen.getByTestId("calendar-week-strip");
    const svg = within(strip).getByTestId("calendar-day-underline-selected");
    expect(svg.tagName.toLowerCase()).toBe("svg");
    expect(svg.querySelector("path")).toBeInTheDocument();
    const beforeWeek = within(strip).getAllByRole("button").map((day) => day.textContent);
    await userEvent.click(screen.getByRole("button", { name: /next week/i }));
    expect(within(strip).getAllByRole("button").map((day) => day.textContent)).not.toEqual(beforeWeek);
    expect(within(strip).getByTestId("calendar-day-underline-selected")).toBeVisible();
  });

  it("lists and sorts relative raw files, switches view, plays a video and navigates breadcrumbs", async () => {
    enableTauri();
    const rf = t.librariesExtra.rawFiles;
    const entry = (name: string): RawFileEntryDto => ({
      name, relSegments: ["Drama", name], isDir: false, sizeBytes: "9007199254740993" as BytesStr,
      modifiedAt: 1, mediaKind: "video", playable: true, navigable: false, extension: "mkv",
    });
    const list = vi.fn(({ request }) => {
      const req = request as RawFilesListRequest;
      const entries = !req.relSegments.length || req.filter ? [] : [entry("A.mkv"), entry("Z.mkv")];
      return { rootId: req.rootId, rootKind: req.rootKind, rootName: "Disk", relSegments: req.relSegments,
        entries, totalCount: entries.length, truncated: false };
    });
    const play = vi.fn(() => ({ generation: 1 }));
    stubCommand("raw_files_list", list);
    stubCommand("playback_start_raw_file", play);
    stubCommand("environment_save_route", () => undefined);
    const props = { rootKind: "local_folder", rootId: "root", sourceName: "Folder", getScrollTop: top } as const;
    const view = renderWithQueries(<RawFilesPage {...props} relSegments={["Drama"]} />);
    expect(await screen.findByRole("button", { name: /A\.mkv/ })).toBeInTheDocument();
    const order = () => screen.getAllByRole("button", { name: /[AZ]\.mkv/ }).map((element) => element.textContent);
    expect(order()[0]).toContain("A.mkv");
    await userEvent.click(screen.getByRole("button", { name: t.browse.sort.asc }));
    await waitFor(() => expect(order()[0]).toContain("Z.mkv"));
    expect(list).toHaveBeenCalledWith({ request: expect.objectContaining({ sortOrder: "desc", relSegments: ["Drama"] }) });
    await userEvent.click(screen.getByRole("radio", { name: rf.viewGrid }));
    expect(screen.getByRole("radio", { name: rf.viewGrid })).toBeChecked();
    await userEvent.click(screen.getByRole("button", { name: /A\.mkv/ }));
    expect(play).toHaveBeenCalledWith({ request: expect.objectContaining({ rootKind: "local_folder", rootId: "root", relSegments: ["Drama", "A.mkv"] }) });

    const breadcrumb = within(screen.getByRole("navigation", { name: rf.title }));
    expect(breadcrumb.getByRole("button", { name: "Drama" })).toBeDisabled();
    await userEvent.click(breadcrumb.getByRole("button", { name: "Disk" }));
    expect(useNavStore.getState().currentFrame().route).toMatchObject({ name: "rawFiles", relSegments: [] });
    view.rerender(<RawFilesPage {...props} relSegments={[]} />);
    expect(await screen.findByText(rf.emptyTitle)).toBeInTheDocument();
  });

  it("retains seed identity and offers search when person detail is unsupported", async () => {
    enableTauri();
    stubCommand("drivemby_catalog_list", () => [catalog]);
    stubCommand("drivemby_get_person_detail", () => ({ id: "p1", name: "", providerIds: {}, capabilitySupported: false }));
    stubCommand("drivemby_get_person_items", () => itemList());
    stubCommand("environment_save_route", () => undefined);
    renderWithQueries(<PersonDetailPage personId="p1" personName="Ada Actor" roleHint="Pilot" catalogId={catalog.id} />);
    expect(screen.getByRole("heading", { name: "Ada Actor" })).toBeInTheDocument();
    expect(screen.getByText("Pilot")).toBeInTheDocument();
    const warning = await screen.findByText(/does not expose a standalone person biography/);
    const header = within(warning.closest("section")!);
    await userEvent.click(header.getByRole("button", { name: t.detailExtra.person.searchInLibraryFallback }));
    expect(useNavStore.getState().currentFrame().route).toEqual({ name: "search" });
    expect(useSearchStore.getState().committedQuery).toBe("Ada Actor");
  });

  it("shows My Page statistics from IPC and opens a watch route", async () => {
    enableTauri();
    useEnvironmentStore.getState().hydrateEnvironments([environment], environment.id);
    stubCommand("drivemby_catalog_list", () => [catalog]);
    stubCommand("rexscript_list_modules", () => []);
    stubCommand("drivemby_get_resume", () => ({ items: [], totalRecordCount: 3 }));
    stubCommand("drivemby_get_next_up", () => ({ items: [], totalRecordCount: 4 }));
    stubCommand("drivemby_get_watchlist", () => ({ items: [], totalRecordCount: 23 }));
    stubCommand("drivemby_get_items", () => ({ items: [], totalRecordCount: 12 }));
    stubCommand("drivemby_get_playback_history", () => ({ items: [], totalRecordCount: 0 }));
    stubCommand("environment_save_route", () => undefined);

    renderWithQueries(<MyPage getScrollTop={top} />);
    expect(screen.getByTestId("my-page")).toHaveTextContent("Cinema");
    expect(await screen.findByText("23")).toHaveClass("tabular-nums");
    expect(await screen.findByText("7")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: t.myPage.linkWatchlist }));
    expect(useNavStore.getState().currentFrame().route).toEqual({ name: "watchlist" });
  });

  it("applies both the settings control and OS preference to the document", async () => {
    const reduced = "(prefers-reduced-motion: reduce)";
    const listeners = new Map<string, () => void>();
    let osReduced = false;
    vi.stubGlobal("matchMedia", (query: string) => ({
      get matches() { return query === reduced && osReduced; },
      addEventListener: (_: string, listener: () => void) => listeners.set(query, listener),
      removeEventListener: () => listeners.delete(query),
    }));
    window.history.replaceState(null, "", "/?window=settings&pane=interface");
    renderWithQueries(<App />);
    expect(document.documentElement).toHaveAttribute("data-reduced-motion", "false");
    const motion = within(await screen.findByTestId("setting-reduced-motion"));
    await userEvent.click(motion.getAllByRole("radio")[1]);
    expect(document.documentElement).toHaveAttribute("data-reduced-motion", "true");
    await userEvent.click(motion.getAllByRole("radio")[0]);
    expect(document.documentElement).toHaveAttribute("data-reduced-motion", "false");
    act(() => {
      osReduced = true;
      listeners.get(reduced)?.();
    });
    expect(document.documentElement).toHaveAttribute("data-reduced-motion", "true");
    expect(useAppStore.getState().reducedMotion).toBe("system");
  });
});
