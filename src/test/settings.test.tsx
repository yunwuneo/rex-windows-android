import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "@/app/App";
import { dictionaries } from "@/i18n";
import { SettingsWindow } from "@/pages/SettingsWindow";
import { useAppStore } from "@/stores/appStore";
import { DEFAULT_SIDEBAR_ITEMS, useEnvironmentStore } from "@/stores/environmentStore";
import { board, catalog, environment, installedModule, section } from "./fixtures";
import type { SettingRecord } from "@/types/phase1";
import { PLAYER_SHORTCUT_ACTIONS, type AppUpdateProgressEvent, type SettingsPaneId } from "@/types/phase4";
import ipcFixture from "./phase4-ipc.json";
import { renderWithQueries, resetStores } from "./render";
import { emitEvent, enableTauri, invokeMock, listenMock, stubCommand } from "./tauriMock";

const t = dictionaries.en;
const panes: SettingsPaneId[] = [
  "rex-pro", "cache", "icloud", "trakt", "playback", "picture-sound",
  "controls", "ai-subtitles", "aggregated-data", "modules", "interface",
  "episode-reminders", "reverse-proxy", "self-hosted-subscriptions",
  "pro-licensing", "feedback", "onboarding", "about",
];

const openPane = (id: SettingsPaneId) => userEvent.click(screen.getByTestId(`settings-nav-${id}`));
const back = () => screen.getByRole("button", { name: t.common.back });
const forward = () => screen.getByRole("button", { name: t.common.forward });

beforeEach(resetStores);

function renderSettingsPane(pane: SettingsPaneId, records: SettingRecord[] = []) {
  enableTauri("settings");
  window.history.replaceState(null, "", `/?window=settings&pane=${pane}`);
  stubCommand("settings_get_all", () => records);
  return renderWithQueries(<SettingsWindow />);
}

function dragTo(source: HTMLElement, target: HTMLElement) {
  const dataTransfer = { setData: vi.fn(), dropEffect: "", effectAllowed: "" };
  expect(source).toHaveAttribute("draggable", "true");
  fireEvent.dragStart(source, { dataTransfer });
  fireEvent.dragOver(target, { dataTransfer });
  expect(dataTransfer.dropEffect).toBe("move");
  fireEvent.drop(target, { dataTransfer });
}

describe("About pane updates", () => {
  const about = t.settingsPanes.about;
  const checkButton = () => screen.getByRole("button", { name: about.checkUpdates });

  beforeEach(() => {
    stubCommand("app_get_about_info", () => ({ ...ipcFixture.about, buildChannel: "beta" }));
  });

  it("starts on the saved channel and persists a switch before checking", async () => {
    stubCommand("settings_set", ({ request }) => ({
      ...(request as { key: string; value: unknown }),
      rev: 3,
      modifiedAt: 1,
    }));
    stubCommand("app_check_update", () => ({ status: "up_to_date", noReleaseInChannel: false }));
    renderSettingsPane("about", [{ key: "updates.channel", value: "stable", rev: 2, modifiedAt: 1 }]);
    const stable = screen.getByRole("radio", { name: about.stableChannel });
    await waitFor(() => expect(stable).toBeChecked());
    await userEvent.click(screen.getByRole("radio", { name: about.betaChannel }));
    expect(invokeMock).toHaveBeenCalledWith("settings_set", {
      request: { key: "updates.channel", value: "beta", expectedRev: 2 },
    });
    await userEvent.click(checkButton());
    expect(invokeMock).toHaveBeenCalledWith("app_check_update", { channel: "beta" });
    expect(await screen.findByText(about.upToDate)).toBeInTheDocument();
  });

  it("uses the build channel and distinguishes a channel with no releases", async () => {
    stubCommand("app_get_about_info", () => ({ ...ipcFixture.about, buildChannel: "stable" }));
    stubCommand("app_check_update", () => ({ status: "up_to_date", noReleaseInChannel: true }));
    renderSettingsPane("about");
    await waitFor(() => expect(screen.getByRole("radio", { name: about.stableChannel })).toBeChecked());
    await userEvent.click(checkButton());
    expect(invokeMock).toHaveBeenCalledWith("app_check_update", { channel: "stable" });
    expect(await screen.findByText(about.noReleaseInChannel)).toBeInTheDocument();
  });

  it("displays a signed update and tracks download, verification, and installer launch", async () => {
    stubCommand("app_check_update", () => ({
      status: "update_available", latestVersion: "0.2.0", notes: "Playback fixes", critical: true,
    }));
    let finishInstall!: () => void;
    stubCommand("app_install_update", () => new Promise<void>((resolve) => { finishInstall = resolve; }));
    renderSettingsPane("about");
    await userEvent.click(checkButton());
    expect(await screen.findByText("v0.2.0")).toBeInTheDocument();
    expect(screen.getByText(about.criticalUpdate)).toBeInTheDocument();
    expect(screen.getByText("Playback fixes")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: about.downloadAndInstall }));
    expect(listenMock).toHaveBeenCalledWith("app-updater://progress", expect.any(Function), { target: "settings" });
    expect(invokeMock).toHaveBeenCalledWith("app_install_update");
    expect(checkButton()).toBeDisabled();
    expect(screen.getByRole("radio", { name: about.stableChannel })).toBeDisabled();
    const emitProgress = (phase: AppUpdateProgressEvent["phase"], downloadedBytes: number) =>
      act(() => emitEvent("app-updater://progress", { phase, downloadedBytes, totalBytes: 200 }));
    emitProgress("downloading", 100);
    expect(screen.getByRole("progressbar", { name: about.updateProgress.downloading }))
      .toHaveAttribute("value", "100");
    emitProgress("verifying", 200);
    expect(screen.getByRole("progressbar", { name: about.updateProgress.verifying })).toBeInTheDocument();
    emitProgress("installing", 200);
    expect(screen.getByRole("progressbar", { name: about.updateProgress.installing })).toBeInTheDocument();
    await act(async () => { finishInstall(); });
  });

  it("offers the portal for an unsigned server release", async () => {
    const portalUrl = "https://updates.neo7.cn/";
    stubCommand("app_check_update", () => ({
      status: "server_unsupported", latestVersion: "0.2.0", notes: "Manual release",
      critical: false, portalUrl, message: "Requires a signature",
    }));
    renderSettingsPane("about");
    await userEvent.click(checkButton());
    expect(await screen.findByText(about.updateServerUnsupported)).toBeInTheDocument();
    expect(screen.getByText("Manual release")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: portalUrl })).toHaveAttribute("href", portalUrl);
    expect(screen.queryByRole("button", { name: about.downloadAndInstall })).not.toBeInTheDocument();
  });

  it("reports unconfigured builds without an install action", async () => {
    stubCommand("app_check_update", () => ({ status: "unconfigured" }));
    renderSettingsPane("about");
    await userEvent.click(checkButton());
    expect(await screen.findByText(about.updateUnconfigured)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: about.downloadAndInstall })).not.toBeInTheDocument();
  });

  it("can retry a failed check", async () => {
    const check = vi.fn()
      .mockImplementationOnce(() => { throw new Error("The update server returned HTTP 503."); })
      .mockReturnValue({ status: "up_to_date", noReleaseInChannel: false });
    stubCommand("app_check_update", check);
    renderSettingsPane("about");
    await userEvent.click(checkButton());
    expect(await screen.findByRole("alert")).toHaveTextContent("The update server returned HTTP 503.");
    await userEvent.click(screen.getByRole("button", { name: t.common.retry }));
    expect(await screen.findByText(about.upToDate)).toBeInTheDocument();
  });

  it("keeps diagnostic telemetry disabled by default and persists toggle changes", async () => {
    stubCommand("settings_set", ({ request }) => ({
      ...(request as { key: string; value: unknown }),
      rev: 1,
      modifiedAt: 1,
    }));
    renderSettingsPane("about");
    const toggle = screen.getByRole("switch", { name: about.diagnosticTelemetry });
    expect(toggle).not.toBeChecked();
    await userEvent.click(toggle);
    expect(invokeMock).toHaveBeenCalledWith("settings_set", {
      request: { key: "telemetry.enabled", value: true },
    });
  });
});

describe("Phase 4 settings changes", () => {
  it.each([
    ["playback", "player.skipSourcesOrder", ["emby", "manual", "theintrodb", "introdb", "publicmetadb"]],
    ["aggregated-data", "data.aggregationPriority", ["tmdb", "drivemby", "rexscript"]],
  ] as const)("reorders %s preferences using a mouse drag", (pane, key, order) => {
    stubCommand("settings_set", ({ request }) => ({ key, value: (request as { value: unknown }).value, rev: 1 }));
    const view = renderSettingsPane(pane);
    const [from, to] = view.container.querySelectorAll<HTMLElement>('[aria-roledescription="reorder handle"]');
    dragTo(from, to);
    expect(invokeMock).toHaveBeenCalledWith("settings_set", { request: { key, value: order } });
  });

  it("reorders sidebar items within their group and persists default sidebar config on group reset", async () => {
    let saved = { ...environment, id: "active-env", sidebarConfig: { collapsed: true } };
    stubCommand("environment_list", () => [environment, saved]);
    stubCommand("board_list", () => []);
    stubCommand("settings_reset_group", () => []);
    stubCommand("environment_update", ({ sidebarConfig, expectedRev }) => {
      saved = { ...saved, sidebarConfig: sidebarConfig as typeof saved.sidebarConfig, rev: Number(expectedRev) + 1 };
      return saved;
    });
    renderSettingsPane("interface", [{
      key: "interface.activeEnvironmentId", value: saved.id, rev: 1, modifiedAt: 1,
    }]);
    await waitFor(() => expect(useEnvironmentStore.getState().getActiveEnvironment().sidebarConfig.collapsed).toBe(true));
    dragTo(screen.getByRole("button", { name: t.nav.watching }),
      screen.getByRole("button", { name: t.nav.calendar }));
    expect(invokeMock).toHaveBeenCalledWith("environment_update", expect.objectContaining({
      sidebarConfig: expect.objectContaining({ watchOrder: expect.arrayContaining(["calendar", "watching"]) }),
      id: saved.id,
      expectedRev: 1,
    }));
    await waitFor(() => expect(useEnvironmentStore.getState().getActiveEnvironment().rev).toBe(2));
    const reset = t.settingsPanes.common.resetGroup;
    await userEvent.click(screen.getByRole("button", { name: reset }));
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: reset }));
    await waitFor(() => expect(saved.sidebarConfig).toMatchObject({
      collapsed: false, items: DEFAULT_SIDEBAR_ITEMS, hiddenIds: [],
    }));
  });

  it("submits the self-hosted password form using the Rust config keys", async () => {
    stubCommand("service_config_get", () => null);
    stubCommand("service_config_upsert", () => null);
    renderSettingsPane("self-hosted-subscriptions");
    const fields = t.settingsPanes.selfHostedSub;
    fireEvent.change(screen.getByLabelText(fields.endpointUrl), { target: { value: "https://subs.example.com" } });
    await userEvent.click(screen.getByRole("radio", { name: fields.authPassword }));
    fireEvent.change(screen.getByLabelText(fields.username), { target: { value: "viewer" } });
    await userEvent.click(screen.getByRole("button", { name: t.common.save }));
    expect(invokeMock).toHaveBeenCalledWith("service_config_upsert", expect.objectContaining({
      serviceKind: "self_hosted_sub",
      config: {
        enabled: false, serverUrl: "https://subs.example.com", authType: "password",
        username: "viewer", removeOnUnsubscribe: false,
      },
    }));
  });

  it("submits the AI provider base URL and model using the Rust config keys", async () => {
    stubCommand("service_config_get", () => null);
    stubCommand("service_config_upsert", () => null);
    renderSettingsPane("ai-subtitles");
    const fields = t.settingsPanes.aiSubtitles;
    const endpoint = screen.getByLabelText(fields.endpointUrl);
    const providerCard = within(endpoint.closest("section")!);
    fireEvent.change(endpoint, { target: { value: "https://ai.example.com" } });
    fireEvent.change(providerCard.getByLabelText(fields.modelName), { target: { value: "translation-model" } });
    await userEvent.click(providerCard.getByRole("button", { name: t.common.save }));
    expect(invokeMock).toHaveBeenCalledWith("service_config_upsert", expect.objectContaining({
      serviceKind: "ai_subtitles", config: { baseUrl: "https://ai.example.com", model: "translation-model" },
    }));
  });

  it("preserves proxy bindings and submits proxyUrl and boundCatalogIds", async () => {
    stubCommand("drivemby_catalog_list", () => [catalog]);
    stubCommand("service_config_list", () => [{
      serviceId: "proxy:test", serviceKind: "reverse_proxy", rev: 4, hasSecret: true,
      config: { name: "Test Proxy", proxyUrl: "https://old.example.com", boundCatalogIds: [catalog.id], enabled: true },
    }]);
    stubCommand("service_config_upsert", () => null);
    renderSettingsPane("reverse-proxy");
    await userEvent.click(await screen.findByRole("button", { name: t.common.edit }));
    const dialog = within(screen.getByRole("dialog"));
    fireEvent.change(dialog.getByLabelText(t.settingsPanes.reverseProxy.urlLabel), { target: { value: "https://new.example.com" } });
    await userEvent.click(dialog.getByRole("button", { name: t.common.save }));
    expect(invokeMock).toHaveBeenCalledWith("service_config_upsert", expect.objectContaining({
      serviceKind: "reverse_proxy", expectedRev: 4, secretAction: "keep",
      config: {
        name: "Test Proxy",
        proxyUrl: "https://new.example.com",
        boundCatalogIds: [catalog.id],
        enabled: true,
        applyToExternal: false,
      },
    }));
  });

  it("saves applyToExternal, displays the external badge, and renders updated security scope notice", async () => {
    let proxies = [{
      serviceId: "proxy:test", serviceKind: "reverse_proxy", rev: 1, hasSecret: false,
      config: { name: "Local SOCKS", proxyUrl: "socks5h://127.0.0.1:7890", enabled: true, applyToExternal: false },
    }];
    stubCommand("drivemby_catalog_list", () => []);
    stubCommand("service_config_list", () => proxies);
    stubCommand("service_config_upsert", ({ config }) => {
      proxies = [{ ...proxies[0], rev: 2, config: config as typeof proxies[0]["config"] }];
      return proxies[0];
    });
    renderSettingsPane("reverse-proxy");
    const rp = t.settingsPanes.reverseProxy;
    expect(screen.getByText(rp.securityBanner)).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: t.common.edit }));
    const dialog = within(screen.getByRole("dialog"));
    const externalSwitch = dialog.getByRole("switch", { name: rp.applyToExternalLabel });
    expect(externalSwitch).not.toBeChecked();
    await userEvent.click(externalSwitch);
    await userEvent.click(dialog.getByRole("button", { name: t.common.save }));
    expect(invokeMock).toHaveBeenCalledWith("service_config_upsert", expect.objectContaining({
      serviceId: "proxy:test",
      serviceKind: "reverse_proxy",
      expectedRev: 1,
      config: expect.objectContaining({
        proxyUrl: "socks5h://127.0.0.1:7890",
        applyToExternal: true,
        boundCatalogIds: [],
      }),
    }));
    expect(await screen.findByText(rp.externalBadge)).toBeInTheDocument();
  });

  it("preserves applyToExternal when modifying boundCatalogIds", async () => {
    stubCommand("drivemby_catalog_list", () => [catalog]);
    stubCommand("service_config_list", () => [{
      serviceId: "proxy:ext", serviceKind: "reverse_proxy", rev: 7, hasSecret: false,
      config: {
        name: "External Proxy",
        proxyUrl: "http://127.0.0.1:7890",
        enabled: true,
        applyToExternal: true,
        boundCatalogIds: [],
      },
    }]);
    stubCommand("service_config_upsert", () => null);
    renderSettingsPane("reverse-proxy", [{ key: "proxy.enabled", value: true, rev: 1, modifiedAt: 1 }]);
    const rp = t.settingsPanes.reverseProxy;
    expect(await screen.findByText(rp.externalBadge)).toBeInTheDocument();
    const selector = screen.getByRole("combobox");
    await waitFor(() => expect(selector).toBeEnabled());
    await userEvent.click(selector);
    await userEvent.click(within(screen.getByRole("listbox")).getByRole("option", { name: "External Proxy" }));
    expect(invokeMock).toHaveBeenCalledWith("service_config_upsert", expect.objectContaining({
      serviceId: "proxy:ext",
      serviceKind: "reverse_proxy",
      expectedRev: 7,
      secretAction: "keep",
      config: {
        name: "External Proxy",
        proxyUrl: "http://127.0.0.1:7890",
        username: undefined,
        enabled: true,
        applyToExternal: true,
        boundCatalogIds: [catalog.id],
      },
    }));
  });

  it("updates the displayed backup time without a second setting write", async () => {
    const createObjectURL = vi.fn(() => "blob:backup");
    vi.stubGlobal("URL", class extends URL {
      static createObjectURL = createObjectURL;
      static revokeObjectURL = vi.fn();
    });
    const download = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});
    try {
      stubCommand("config_backup_export", () => ({
        schemaVersion: 1, exportedAt: Date.UTC(2026, 5, 1), rawJson: "{}", byteLength: 2,
      }));
      renderSettingsPane("icloud");
      const ic = t.settingsPanes.icloud;
      expect(screen.getByText(ic.neverBackedUp)).toBeVisible();
      await userEvent.click(screen.getByRole("button", { name: ic.exportBtn }));
      expect(download).toHaveBeenCalledOnce();
      expect(screen.queryByText(ic.neverBackedUp)).not.toBeInTheDocument();
      expect(invokeMock.mock.calls.some(([name]) => name === "settings_set")).toBe(false);
    } finally {
      download.mockRestore();
    }
  });

  it("loads references across environments, refreshes changed boards and confirms every uninstall", async () => {
    const other = { ...environment, id: "secondary", name: "Second environment" };
    const module = { ...installedModule, locationKind: "remote" };
    const unreferenced = { ...module, installId: "other-install", widgetId: "rex.other", title: "Unused module" };
    const widgetRef = { ...section, source: { kind: "rexscript_module", widgetId: module.widgetId, moduleId: "trending", params: {} } };
    const installRef = { ...section, source: { kind: "rexscript", installId: module.installId, widgetId: module.widgetId, moduleId: "trending" } };
    const secondaryBoard = { ...board, id: "secondary-board", environmentId: other.id, name: "Second Home", sections: [installRef] };
    let secondaryName = secondaryBoard.name;
    stubCommand("environment_list", () => [environment, other]);
    stubCommand("board_list", ({ environmentId }) => environmentId === other.id
      ? [{ ...secondaryBoard, name: secondaryName }]
      : [{ ...board, sections: [widgetRef] }]);
    stubCommand("rexscript_list_modules", () => [module, unreferenced]);
    stubCommand("rexscript_list_sources", () => []);
    stubCommand("rexscript_get_tmdb_config", () => ({ apiKeyIsSet: false, rev: 1 }));
    const uninstall = vi.fn(() => undefined);
    stubCommand("rexscript_uninstall_module", uninstall);
    renderSettingsPane("modules");
    expect(await screen.findByText("2 board ref(s)")).toBeVisible();
    secondaryName = "Renamed Second Home";
    await act(async () => emitEvent("board://changed", {
      action: "updated", environmentId: other.id, boardId: secondaryBoard.id, rev: 2,
    }));
    expect(useEnvironmentStore.getState().boardsByEnv[other.id][0].name).toBe(secondaryName);
    const buttons = screen.getAllByRole("button", { name: "Uninstall Module" });
    await userEvent.click(buttons[0]);
    const dialog = within(screen.getByRole("dialog"));
    expect(dialog.getByText(board.name)).toBeVisible();
    expect(dialog.getByText(secondaryName)).toBeVisible();
    expect(uninstall).not.toHaveBeenCalled();
    await userEvent.click(dialog.getByRole("button", { name: t.common.cancel }));
    await userEvent.click(buttons[1]);
    expect(uninstall).not.toHaveBeenCalled();
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Uninstall" }));
    expect(uninstall).toHaveBeenCalledOnce();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    stubCommand("rexscript_reorder_modules", () => [unreferenced, module]);
    dragTo(screen.getByRole("button", { name: module.title }),
      screen.getByRole("button", { name: unreferenced.title }));
    expect(invokeMock).toHaveBeenCalledWith("rexscript_reorder_modules", {
      orderedInstallIds: [unreferenced.installId, module.installId],
    });
  });
});

describe("settings navigation and controls", () => {
  it("opens every pane across all six groups with its own interactive controls", async () => {
    renderWithQueries(<SettingsWindow />);
    const sidebar = screen.getByTestId("settings-window").querySelector("aside")!;
    const sidebarControls = within(sidebar);
    for (const label of Object.values(t.settings.groups)) {
      expect(sidebarControls.getByText(label)).toBeInTheDocument();
    }
    expect(sidebarControls.getAllByTestId(/^settings-nav-/)).toHaveLength(18);
    for (const id of panes) {
      await openPane(id);
      const active = screen.getByTestId(`settings-pane-${id}`);
      expect(active).toBeVisible();
      expect(active.querySelector("input, select, textarea, button:not([disabled])")).toBeInTheDocument();
      expect(active).not.toHaveTextContent(/coming soon|developer placeholder/i);
      if (id === "onboarding") {
        expect(active).toHaveTextContent(t.settingsPanes.onboarding.disclaimerText);
      }
      if (id === "about") {
        expect(active).toHaveTextContent(t.settingsPanes.about.portDisclaimerText);
      }
    }
  });

  it("restores forward and back history after remount", async () => {
    const settings = renderWithQueries(<SettingsWindow />);
    await openPane("interface");
    await openPane("controls");
    await userEvent.click(back());
    expect(screen.getByTestId("settings-pane-interface")).toBeVisible();
    expect(forward()).toBeEnabled();

    settings.unmount();
    renderWithQueries(<SettingsWindow />);
    expect(screen.getByTestId("settings-pane-interface")).toBeVisible();
    await userEvent.click(forward());
    expect(screen.getByTestId("settings-pane-controls")).toBeVisible();
    await userEvent.click(back());
    expect(screen.getByTestId("settings-pane-interface")).toBeVisible();
  });

  it("exposes all eight recorders and handles clear, Escape, reserved and conflicting keys", async () => {
    renderWithQueries(<SettingsWindow />);
    await openPane("controls");
    const controls = t.settingsPanes.controls;
    for (const action of PLAYER_SHORTCUT_ACTIONS) {
      expect(screen.getByTestId(`shortcut-recorder-${action}`)).toBeEnabled();
    }
    const play = screen.getByTestId("shortcut-recorder-playPause");
    const seek = screen.getByTestId("shortcut-recorder-seekBackward");
    const user = userEvent.setup();
    await user.click(play);
    expect(play).toHaveAttribute("data-recording", "true");
    await user.keyboard("{Escape}");
    expect(play).toHaveTextContent("Space");

    await user.click(play);
    fireEvent.keyDown(play, { key: "w", ctrlKey: true });
    expect(screen.getByRole("alert")).toHaveTextContent("Ctrl+W");
    expect(play).toHaveAttribute("data-recording", "true");
    await user.keyboard("{ArrowLeft}");
    expect(screen.getByRole("alert")).toHaveTextContent(controls.actions.seekBackward);
    expect(seek).toHaveTextContent("ArrowLeft");
    await user.click(within(screen.getByRole("alert")).getByRole("button", { name: controls.replaceConfirm }));
    expect(play).toHaveTextContent("ArrowLeft");
    expect(seek).toHaveTextContent(controls.unset);

    await user.click(play);
    await user.keyboard("{Backspace}");
    expect(play).toHaveTextContent(controls.unset);
  });

  it("reloads authoritative settings after a stale optimistic write", async () => {
    enableTauri("settings");
    let records: SettingRecord[] = [{ key: "appearance.theme", value: "light", rev: 1, modifiedAt: 1 }];
    stubCommand("settings_get_all", () => records);
    stubCommand("environment_list", () => []);
    stubCommand("window_get_state", () => null);
    stubCommand("window_save_settings_pane", () => undefined);
    const set = vi.fn(() => {
      records = [{ key: "appearance.theme", value: "system", rev: 2, modifiedAt: 2 }];
      throw { code: "storage.conflict", message: "Stale revision" };
    });
    stubCommand("settings_set", set);
    renderWithQueries(<SettingsWindow />);
    await waitFor(() => expect(useAppStore.getState().theme).toBe("light"));
    await openPane("interface");
    await userEvent.click(screen.getByRole("radio", { name: t.nav.themeDark }));
    expect(await screen.findByText(t.settings.interfacePreview.conflictReloaded)).toBeInTheDocument();
    expect(set).toHaveBeenCalledWith({ request: { key: "appearance.theme", value: "dark", expectedRev: 1 } });
    const theme = within(screen.getByRole("radiogroup", { name: t.settings.interfacePreview.themeLabel }));
    expect(theme.getByRole("radio", { name: t.nav.themeSystem })).toBeChecked();
    expect(useAppStore.getState().settingsMap["appearance.theme"].rev).toBe(2);
  });

  it("discards duplicate or older events and a late snapshot without writing back", async () => {
    enableTauri("settings");
    window.history.replaceState(null, "", "/?window=settings&pane=interface");
    let resolveSnapshot!: (records: SettingRecord[]) => void;
    const snapshot = new Promise<SettingRecord[]>((resolve) => { resolveSnapshot = resolve; });
    stubCommand("settings_get_all", () => snapshot);
    stubCommand("environment_list", () => []);
    renderWithQueries(<App />);
    await waitFor(() => expect(listenMock).toHaveBeenCalledWith("settings://changed", expect.any(Function)));
    const emitTheme = (value: string, rev: number) =>
      emitEvent("settings://changed", { key: "appearance.theme", value, rev, sourceWindow: "main" });
    await act(async () => {
      emitTheme("dark", 5);
      emitTheme("light", 4);
      emitTheme("system", 5);
      resolveSnapshot([{ key: "appearance.theme", value: "light", rev: 3, modifiedAt: 3 }]);
    });
    expect(useAppStore.getState().settingsMap["appearance.theme"]).toMatchObject({ value: "dark", rev: 5 });
    expect(screen.getByRole("radio", { name: t.nav.themeDark })).toBeChecked();
    expect(invokeMock.mock.calls.some(([command]) => command === "settings_set" || command === "settings_set_batch")).toBe(false);
  });
});
