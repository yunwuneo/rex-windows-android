import { beforeEach, describe, expect, it } from "vitest";
import * as ipc from "@/lib/tauri";
import { ALL_BOARD_WIDGET_STYLES, type RawFilesListRequest } from "@/types/phase4";
import { emitEvent, enableTauri, invokeMock, stubCommand } from "./tauriMock";
import fixture from "./phase4-ipc.json";

beforeEach(() => enableTauri());

describe("Phase 4 Tauri wire contracts", () => {
  it("enforces separate window capabilities even when a command is stubbed", async () => {
    stubCommand("rexscript_get_tmdb_config", () => ({ apiKeyIsSet: true }));
    await expect(ipc.rexscriptGetTmdbConfig()).rejects.toThrow("auth.forbiddenWindow");
    enableTauri("settings");
    await expect(ipc.rexscriptGetTmdbConfig()).resolves.toMatchObject({ apiKeyIsSet: true });
    await expect(ipc.rexscriptDetail("module", { abi: "link", link: "test" })).rejects.toThrow("auth.forbiddenWindow");
    enableTauri("player");
    await expect(ipc.appGetAboutInfo()).rejects.toThrow("auth.forbiddenWindow");
  });

  it("loads the Rust fixture DTOs through production wrappers with exact argument names", async () => {
    const request: RawFilesListRequest = { ...fixture.rawRequest, rootKind: "local_folder", sortBy: "modifiedAt", sortOrder: "desc" };
    const cases = [
      ["cache_get_stats", () => ipc.cacheGetStats(), {}, fixture.cacheStats],
      ["cache_clear_category", () => ipc.cacheClearCategory("allSafe"), { category: "allSafe" }, fixture.cacheClear],
      ["app_get_about_info", () => ipc.appGetAboutInfo(), {}, fixture.about],
      ["window_get_state", () => ipc.windowGetState(), {}, fixture.window],
      ["environment_list", () => ipc.environmentList(), {}, [fixture.environment]],
      ["environment_save_route", () => ipc.environmentSaveRoute("environment", fixture.environment.lastRouteJson),
        { environmentId: "environment", route: fixture.environment.lastRouteJson }, null],
      ["board_list", () => ipc.boardList("environment"), { environmentId: "environment" }, [fixture.board]],
      ["board_import_json", () => ipc.boardImportJson("environment", "board-json"),
        { environmentId: "environment", rawJson: "board-json" }, fixture.board],
      ["service_config_get", () => ipc.serviceConfigGet("reverse_proxy"), { serviceId: "reverse_proxy" }, fixture.service],
      ["service_config_test", () => ipc.serviceConfigTest("reverse_proxy"), { serviceId: "reverse_proxy", otpCode: null }, fixture.serviceTest],
      ["raw_files_list", () => ipc.rawFilesList(request), { request }, fixture.rawResponse],
      ["subscription_list", () => ipc.subscriptionList("environment"), { environmentId: "environment", status: null }, [fixture.subscription]],
      ["reminder_list", () => ipc.reminderList(), { status: null }, [fixture.reminder]],
      ["download_list", () => ipc.downloadList(), { environmentId: null }, [fixture.download]],
      ["feedback_list", () => ipc.feedbackList(), {}, [fixture.feedback]],
      ["config_backup_export", () => ipc.configBackupExport(), {}, fixture.backup],
      ["config_backup_import", () => ipc.configBackupImport("{}"), { rawJson: "{}" }, fixture.backupImport],
      ["drivemby_get_person_detail", () => ipc.drivembyGetPersonDetail("catalog", "person"), { catalogId: "catalog", personId: "person" }, fixture.person],
      ["drivemby_get_upcoming", () => ipc.drivembyGetUpcoming("catalog"), { catalogId: "catalog", startIndex: null, limit: null }, fixture.upcoming],
      ["drivemby_get_genres", () => ipc.drivembyGetGenres("catalog"), { catalogId: "catalog", parentId: null, startIndex: null, limit: null }, fixture.genres],
    ] as const;

    const settingsOnly = new Set([
      "cache_get_stats", "cache_clear_category", "service_config_get", "service_config_test",
      "feedback_list", "config_backup_export", "config_backup_import",
    ]);
    for (const [name, call, args, response] of cases) {
      enableTauri(settingsOnly.has(name) ? "settings" : "main");
      stubCommand(name, (actual) => {
        expect(actual).toEqual(args);
        return response;
      });
      if (name === "environment_save_route") {
        await expect(call()).resolves.toBeUndefined();
      } else {
        await expect(call()).resolves.toEqual(response);
      }
      expect(invokeMock.mock.lastCall?.[0]).toBe(name);
    }

    const [loaded] = await ipc.boardList("environment");
    expect(loaded.sections.map(({ style }) => style)).toEqual(ALL_BOARD_WIDGET_STYLES);
    expect(BigInt((await ipc.downloadList())[0].downloadedBytes)).toBe(2n ** 53n + 1n);
    enableTauri("settings");
    expect(BigInt((await ipc.cacheGetStats()).totalBytes)).toBe(2n ** 53n + 1n);
  });

  it("keeps the IPC nesting and defaults for settings and service writes", async () => {
    enableTauri("settings");
    const item = { key: "interface.reducedMotion", value: "on", expectedRev: 2 } as const;
    stubCommand("settings_set_batch", () => []);
    stubCommand("service_config_upsert", () => fixture.service);
    await ipc.settingsSetBatch([item]);
    expect(invokeMock).toHaveBeenLastCalledWith("settings_set_batch", { items: [item] });
    await ipc.serviceConfigUpsert({ serviceId: "reverse_proxy", serviceKind: "reverse_proxy", config: {}, secretAction: "keep" });
    expect(invokeMock).toHaveBeenLastCalledWith("service_config_upsert", {
      serviceId: "reverse_proxy", serviceKind: "reverse_proxy", config: {}, secretAction: "keep",
      secretValue: null, secondarySecretAction: null, secondarySecretValue: null, expectedRev: null,
    });
  });

  it("normalizes persisted legacy service field names before loading an edit form", async () => {
    enableTauri("settings");
    stubCommand("service_config_list", () => [{
      ...fixture.service,
      config: { url: "https://legacy.example.com", catalogIds: ["library"], enabled: true },
    }]);
    const [config] = await ipc.serviceConfigList("reverse_proxy");
    expect(config.config).toEqual({
      proxyUrl: "https://legacy.example.com", boundCatalogIds: ["library"], enabled: true,
    });
  });

  it("delivers and unregisters a scoped cache event", async () => {
    const received: unknown[] = [];
    const unlisten = await ipc.listenCacheCleared((event) => { received.push(event); });
    const event = { category: fixture.cacheClear.category, freedBytes: fixture.cacheClear.freedBytes };
    emitEvent("cache://cleared", event);
    unlisten();
    emitEvent("cache://cleared", event);
    expect(received).toEqual([event]);
  });
});
