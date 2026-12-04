import { Channel, invoke } from "@tauri-apps/api/core";
import { emitTo, listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  AllowedSettingKey,
  AuthStateEvent,
  CatalogView,
  DrivembyHistoryQuery,
  DrivembyLoginInput,
  DrivembyProbeInput,
  DrivembyUpdateCatalogMetaInput,
  DrivembyUpdatePasswordInput,
  ItemDto,
  ItemListDto,
  ItemsQueryParams,
  OpenLocalRequest,
  PlaybackHistoryDto,
  PlaybackInfoDto,
  ProbeResult,
  SessionEndedEvent,
  SetSettingRequest,
  SettingChangedEvent,
  SettingRecord,
  SmbShareUpsertInput,
  SmbShareView,
  SmbTestResult,
  StartItemRequest,
  StartPlaybackResponse,
  UserDataChangedEvent,
  UserDataDto,
} from "@/types/phase1";
import type {
  PlayerEvent,
  PlayerSnapshot,
  WindowStatePayload,
} from "@/types/player";
import type {
  DanmuCommentsResultDto,
  InstalledModuleDto,
  ModuleParamValueDto,
  ModuleParamWriteItem,
  ModulesChangedEvent,
  PlayerDanmuAnimeView,
  PlayerDanmuEpisodeView,
  RexMediaItem,
  ScriptSourceDto,
  SetTmdbConfigRequest,
  SourceImportReport,
  StreamCandidateView,
  SubtitleCandidateView,
  TestInvokeResultDto,
  TmdbChangedEvent,
  TmdbConfigDto,
} from "@/types/rexscript";

export type WindowKind = "main" | "settings" | "player";

export function isTauriRuntime(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)
  );
}

export function resolveWindowKind(): WindowKind {
  const params = new URLSearchParams(window.location.search);
  const queryWindow = params.get("window");
  if (
    queryWindow === "main" ||
    queryWindow === "settings" ||
    queryWindow === "player"
  ) {
    return queryWindow;
  }

  if (isTauriRuntime()) {
    try {
      const label = getCurrentWindow().label;
      if (label === "settings" || label === "player" || label === "main") {
        return label;
      }
    } catch {
      // Fallback to main
    }
  }

  return "main";
}

// ---------------------------------------------------------------------------
// Window Management
// ---------------------------------------------------------------------------

export async function openSettingsWindow(): Promise<void> {
  if (!isTauriRuntime()) {
    window.open(`${window.location.origin}/?window=settings`, "_blank");
    return;
  }
  await invoke("open_settings_window");
}

export async function focusMainWindow(): Promise<void> {
  if (!isTauriRuntime()) {
    window.open(`${window.location.origin}/?window=main`, "_blank");
    return;
  }
  await invoke("focus_main_window");
}

// ---------------------------------------------------------------------------
// Phase 0 + Phase 1 Player Commands
// ---------------------------------------------------------------------------

export async function playerAttach(
  onEvent: Channel<PlayerEvent>,
): Promise<PlayerSnapshot> {
  return invoke<PlayerSnapshot>("player_attach", { onEvent });
}

export async function playerOverlayReady(): Promise<void> {
  await invoke("player_overlay_ready");
}

export async function playerOpenWindow(): Promise<PlayerSnapshot | null> {
  if (!isTauriRuntime()) {
    window.open(`${window.location.origin}/?window=player`, "_blank");
    return null;
  }
  return invoke<PlayerSnapshot>("player_open_window");
}

export async function playerCloseWindow(): Promise<void> {
  if (!isTauriRuntime()) {
    window.close();
    return;
  }
  await invoke("player_close_window");
}

export async function playerGetStatus(): Promise<PlayerSnapshot> {
  return invoke<PlayerSnapshot>("player_get_status");
}

export async function playerTogglePause(gen?: number): Promise<PlayerSnapshot> {
  return invoke<PlayerSnapshot>("player_toggle_pause", {
    gen: gen ?? null,
  });
}

export async function playerSeek(
  position: number,
  gen?: number,
): Promise<PlayerSnapshot> {
  return invoke<PlayerSnapshot>("player_seek", {
    position,
    gen: gen ?? null,
  });
}

export async function playerSetVolume(
  volume: number,
  gen?: number,
): Promise<PlayerSnapshot> {
  return invoke<PlayerSnapshot>("player_set_volume", {
    volume,
    gen: gen ?? null,
  });
}

export async function playerSetRate(
  rate: number,
  gen?: number,
): Promise<PlayerSnapshot> {
  return invoke<PlayerSnapshot>("player_set_rate", {
    rate,
    gen: gen ?? null,
  });
}

export async function playerToggleFullscreen(
  fullscreen?: boolean,
): Promise<PlayerSnapshot> {
  return invoke<PlayerSnapshot>("player_toggle_fullscreen", {
    fullscreen: fullscreen ?? null,
  });
}

export async function playerSetTopmost(
  topmost: boolean,
): Promise<WindowStatePayload> {
  return invoke<WindowStatePayload>("player_set_topmost", { topmost });
}

/** Phase 1 Rust-orchestrated Drivemby item playback (B1). */
export async function playbackStartItem(
  request: StartItemRequest,
): Promise<StartPlaybackResponse> {
  return invoke<StartPlaybackResponse>("playback_start_item", { request });
}

/** Phase 1 local file / manual URL playback (`MediaOrigin::UserProvided`). */
export async function playbackOpenLocal(
  request: OpenLocalRequest,
): Promise<StartPlaybackResponse> {
  return invoke<StartPlaybackResponse>("playback_open_local", { request });
}

// ---------------------------------------------------------------------------
// Phase 1 Settings Commands (§2.3)
// ---------------------------------------------------------------------------

export async function settingsGet(
  key: AllowedSettingKey,
): Promise<SettingRecord> {
  return invoke<SettingRecord>("settings_get", { key });
}

export async function settingsGetAll(): Promise<SettingRecord[]> {
  return invoke<SettingRecord[]>("settings_get_all");
}

export async function settingsSet(
  request: SetSettingRequest,
): Promise<SettingRecord> {
  return invoke<SettingRecord>("settings_set", { request });
}

// ---------------------------------------------------------------------------
// Phase 1 SMB Share Commands (§6)
// ---------------------------------------------------------------------------

export async function smbShareList(): Promise<SmbShareView[]> {
  if (!isTauriRuntime()) return [];
  return invoke<SmbShareView[]>("smb_share_list");
}

export async function smbShareUpsert(
  input: SmbShareUpsertInput,
): Promise<SmbShareView> {
  return invoke<SmbShareView>("smb_share_upsert", { input });
}

export async function smbShareDelete(shareId: string): Promise<void> {
  await invoke("smb_share_delete", { shareId });
}

export async function smbShareTest(shareId: string): Promise<SmbTestResult> {
  return invoke<SmbTestResult>("smb_share_test", { shareId });
}

// ---------------------------------------------------------------------------
// Phase 1 Drivemby Emby-Compatible Commands (§4)
// ---------------------------------------------------------------------------

export async function drivembyProbe(
  input: DrivembyProbeInput,
): Promise<ProbeResult> {
  return invoke<ProbeResult>("drivemby_probe", { input });
}

export async function drivembyCatalogList(): Promise<CatalogView[]> {
  if (!isTauriRuntime()) return [];
  return invoke<CatalogView[]>("drivemby_catalog_list");
}

export async function drivembyLogin(
  input: DrivembyLoginInput,
): Promise<CatalogView> {
  return invoke<CatalogView>("drivemby_login", { input });
}

export async function drivembyUpdatePassword(
  input: DrivembyUpdatePasswordInput,
): Promise<CatalogView> {
  return invoke<CatalogView>("drivemby_update_password", { input });
}

export async function drivembyUpdateCatalogMeta(
  input: DrivembyUpdateCatalogMetaInput,
): Promise<CatalogView> {
  return invoke<CatalogView>("drivemby_update_catalog_meta", { input });
}

export async function drivembyLogout(catalogId: string): Promise<void> {
  await invoke("drivemby_logout", { catalogId });
}

export async function drivembyCatalogDelete(catalogId: string): Promise<void> {
  await invoke("drivemby_catalog_delete", { catalogId });
}

export async function drivembyGetViews(
  catalogId: string,
): Promise<ItemListDto> {
  return invoke<ItemListDto>("drivemby_get_views", { catalogId });
}

export async function drivembyGetItems(
  catalogId: string,
  params?: ItemsQueryParams,
): Promise<ItemListDto> {
  return invoke<ItemListDto>("drivemby_get_items", {
    catalogId,
    params: params ?? null,
  });
}

export async function drivembyGetItem(
  catalogId: string,
  itemId: string,
): Promise<ItemDto> {
  return invoke<ItemDto>("drivemby_get_item", { catalogId, itemId });
}

export async function drivembyGetLatest(
  catalogId: string,
  parentId?: string,
  limit?: number,
): Promise<ItemDto[]> {
  return invoke<ItemDto[]>("drivemby_get_latest", {
    catalogId,
    parentId: parentId ?? null,
    limit: limit ?? null,
  });
}

export async function drivembyGetSeasons(
  catalogId: string,
  seriesId: string,
): Promise<ItemListDto> {
  return invoke<ItemListDto>("drivemby_get_seasons", { catalogId, seriesId });
}

export async function drivembyGetEpisodes(
  catalogId: string,
  seriesId: string,
  params?: ItemsQueryParams,
): Promise<ItemListDto> {
  return invoke<ItemListDto>("drivemby_get_episodes", {
    catalogId,
    seriesId,
    params: params ?? null,
  });
}

export async function drivembyGetNextUp(
  catalogId: string,
  seriesId?: string,
  limit?: number,
): Promise<ItemListDto> {
  return invoke<ItemListDto>("drivemby_get_next_up", {
    catalogId,
    seriesId: seriesId ?? null,
    limit: limit ?? null,
  });
}

export async function drivembyGetResume(
  catalogId: string,
  startIndex?: number,
  limit?: number,
): Promise<ItemListDto> {
  return invoke<ItemListDto>("drivemby_get_resume", {
    catalogId,
    startIndex: startIndex ?? null,
    limit: limit ?? null,
  });
}

export async function drivembyHideFromResume(
  catalogId: string,
  itemId: string,
  hide: boolean,
): Promise<UserDataDto> {
  return invoke<UserDataDto>("drivemby_hide_from_resume", {
    catalogId,
    itemId,
    hide,
  });
}

export async function drivembySetFavorite(
  catalogId: string,
  itemId: string,
  favorite: boolean,
): Promise<UserDataDto> {
  return invoke<UserDataDto>("drivemby_set_favorite", {
    catalogId,
    itemId,
    favorite,
  });
}

export async function drivembySetPlayed(
  catalogId: string,
  itemId: string,
  played: boolean,
): Promise<UserDataDto> {
  return invoke<UserDataDto>("drivemby_set_played", {
    catalogId,
    itemId,
    played,
  });
}

export async function drivembySetWatchlist(
  catalogId: string,
  itemId: string,
  watchlisted: boolean,
): Promise<UserDataDto> {
  return invoke<UserDataDto>("drivemby_set_watchlist", {
    catalogId,
    itemId,
    watchlisted,
  });
}

export async function drivembyGetWatchlist(
  catalogId: string,
  params?: ItemsQueryParams,
): Promise<ItemListDto> {
  return invoke<ItemListDto>("drivemby_get_watchlist", {
    catalogId,
    params: params ?? null,
  });
}

export async function drivembyGetPlaybackHistory(
  query: DrivembyHistoryQuery,
): Promise<PlaybackHistoryDto> {
  return invoke<PlaybackHistoryDto>("drivemby_get_playback_history", { query });
}

export async function drivembyDeletePlaybackHistory(
  catalogId: string,
  historyId: string,
): Promise<void> {
  await invoke("drivemby_delete_playback_history", { catalogId, historyId });
}

export async function drivembyClearPlaybackHistory(
  catalogId: string,
  before?: string,
): Promise<void> {
  await invoke("drivemby_clear_playback_history", {
    catalogId,
    before: before ?? null,
  });
}

export async function drivembyGetPlaybackInfo(
  catalogId: string,
  itemId: string,
  mediaSourceId?: string,
): Promise<PlaybackInfoDto> {
  return invoke<PlaybackInfoDto>("drivemby_get_playback_info", {
    catalogId,
    itemId,
    mediaSourceId: mediaSourceId ?? null,
  });
}

// ---------------------------------------------------------------------------
// Phase 1 Tauri Event Listeners
// ---------------------------------------------------------------------------

export async function listenSettingsChanged(
  handler: (event: SettingChangedEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<SettingChangedEvent>("settings://changed", (ev) =>
    handler(ev.payload),
  );
}

export async function listenDrivembyAuthState(
  handler: (event: AuthStateEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<AuthStateEvent>("drivemby://auth-state", (ev) =>
    handler(ev.payload),
  );
}

export async function listenPlaybackSessionEnded(
  handler: (event: SessionEndedEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<SessionEndedEvent>("playback://session-ended", (ev) =>
    handler(ev.payload),
  );
}

export async function listenLibraryUserDataChanged(
  handler: (event: UserDataChangedEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<UserDataChangedEvent>("library://user-data-changed", (ev) =>
    handler(ev.payload),
  );
}

export async function emitPlayerRetryRequested(
  generation: number,
): Promise<void> {
  if (!isTauriRuntime()) return;
  await emitTo("main", "player://retry-requested", { generation });
}

export async function listenPlayerRetryRequested(
  handler: (payload: { generation: number }) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<{ generation: number }>("player://retry-requested", (ev) =>
    handler(ev.payload),
  );
}

// ---------------------------------------------------------------------------
// Phase 3 RexScript v0.0.6 IPC Commands (B9)
// ---------------------------------------------------------------------------

export async function rexscriptListModules(): Promise<InstalledModuleDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<InstalledModuleDto[]>("rexscript_list_modules");
}

export async function rexscriptListSources(): Promise<ScriptSourceDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ScriptSourceDto[]>("rexscript_list_sources");
}

export async function rexscriptImportLocal(
  fileName: string,
  content: string,
): Promise<InstalledModuleDto> {
  return invoke<InstalledModuleDto>("rexscript_import_local", {
    request: { fileName, content },
  });
}

export async function rexscriptImportUrl(
  url: string,
): Promise<InstalledModuleDto> {
  return invoke<InstalledModuleDto>("rexscript_import_url", { url });
}

export async function rexscriptImportSource(
  url: string,
): Promise<SourceImportReport> {
  return invoke<SourceImportReport>("rexscript_import_source", { url });
}

export async function rexscriptRefreshSource(
  sourceId: string,
): Promise<SourceImportReport> {
  return invoke<SourceImportReport>("rexscript_refresh_source", { sourceId });
}

export async function rexscriptRemoveSource(
  sourceId: string,
  uninstallModules = false,
): Promise<void> {
  await invoke("rexscript_remove_source", {
    request: { sourceId, uninstallModules },
  });
}

export async function rexscriptUpdateModule(
  installId: string,
): Promise<InstalledModuleDto> {
  return invoke<InstalledModuleDto>("rexscript_update_module", { installId });
}

export async function rexscriptRollbackModule(
  installId: string,
): Promise<InstalledModuleDto> {
  return invoke<InstalledModuleDto>("rexscript_rollback_module", { installId });
}

export async function rexscriptSetModuleEnabled(
  installId: string,
  enabled: boolean,
  expectedRev?: number,
): Promise<InstalledModuleDto> {
  return invoke<InstalledModuleDto>("rexscript_set_module_enabled", {
    request: { installId, enabled, expectedRev },
  });
}

export async function rexscriptUninstallModule(
  installId: string,
): Promise<void> {
  await invoke("rexscript_uninstall_module", { installId });
}

export async function rexscriptGetModuleParams(
  installId: string,
): Promise<ModuleParamValueDto[]> {
  return invoke<ModuleParamValueDto[]>("rexscript_get_module_params", {
    installId,
  });
}

export async function rexscriptSetModuleParams(
  installId: string,
  items: ModuleParamWriteItem[],
  expectedRev?: number,
): Promise<ModuleParamValueDto[]> {
  return invoke<ModuleParamValueDto[]>("rexscript_set_module_params", {
    request: { installId, items, expectedRev },
  });
}

export async function rexscriptClearCaches(
  includeSharedCache = false,
): Promise<void> {
  await invoke("rexscript_clear_caches", {
    request: { includeSharedCache },
  });
}

export async function rexscriptGetTmdbConfig(): Promise<TmdbConfigDto> {
  return invoke<TmdbConfigDto>("rexscript_get_tmdb_config");
}

export async function rexscriptSetTmdbConfig(
  request: SetTmdbConfigRequest,
): Promise<TmdbConfigDto> {
  return invoke<TmdbConfigDto>("rexscript_set_tmdb_config", { request });
}

export async function rexscriptTestInvoke(
  installId: string,
  functionName: string,
  params: Record<string, string> = {},
): Promise<TestInvokeResultDto> {
  return invoke<TestInvokeResultDto>("rexscript_test_invoke", {
    request: { installId, functionName, params },
  });
}

export async function rexscriptList(
  installId: string,
  moduleId: string,
  params: Record<string, string> = {},
  locale?: string,
): Promise<RexMediaItem[]> {
  return invoke<RexMediaItem[]>("rexscript_list", {
    request: { installId, moduleId, params, locale },
  });
}

export async function rexscriptSearch(
  installId: string,
  keyword: string,
  params: Record<string, string> = {},
  locale?: string,
): Promise<RexMediaItem[]> {
  return invoke<RexMediaItem[]>("rexscript_search", {
    request: { installId, keyword, params, locale },
  });
}

export async function rexscriptDetail(
  installId: string,
  args:
    | { abi: "link"; link: string }
    | { abi: "parameters"; params: Record<string, string> },
  locale?: string,
): Promise<RexMediaItem> {
  return invoke<RexMediaItem>("rexscript_detail", {
    request: { installId, args, locale },
  });
}

export async function rexscriptResolveStream(
  installId: string,
  params: Record<string, string> = {},
  locale?: string,
): Promise<StreamCandidateView[]> {
  return invoke<StreamCandidateView[]>("rexscript_resolve_stream", {
    request: { installId, params, locale },
  });
}

export async function playbackStartModule(
  candidateId: string,
  title?: string,
  startTicks?: string,
): Promise<StartPlaybackResponse> {
  return invoke<StartPlaybackResponse>("playback_start_module", {
    request: { candidateId, title, startTicks },
  });
}

export async function rexscriptSearchDanmu(
  installId: string,
  expectedGeneration: number,
  keywordOverride?: string,
): Promise<PlayerDanmuAnimeView[]> {
  return invoke<PlayerDanmuAnimeView[]>("rexscript_search_danmu", {
    request: { installId, expectedGeneration, keywordOverride },
  });
}

export async function rexscriptGetDanmuDetail(
  installId: string,
  expectedGeneration: number,
  animeRef: string,
): Promise<PlayerDanmuEpisodeView[]> {
  return invoke<PlayerDanmuEpisodeView[]>("rexscript_get_danmu_detail", {
    request: { installId, expectedGeneration, animeRef },
  });
}

export async function rexscriptGetDanmuComments(
  installId: string,
  expectedGeneration: number,
  episodeRef?: string,
): Promise<DanmuCommentsResultDto | null> {
  return invoke<DanmuCommentsResultDto | null>("rexscript_get_danmu_comments", {
    request: { installId, expectedGeneration, episodeRef },
  });
}

export async function rexscriptListSubtitles(
  installId: string,
  expectedGeneration: number,
  languageHint?: string,
): Promise<SubtitleCandidateView[]> {
  return invoke<SubtitleCandidateView[]>("rexscript_list_subtitles", {
    request: { installId, expectedGeneration, languageHint },
  });
}

export async function rexscriptApplySubtitle(
  candidateId: string,
  expectedGeneration: number,
  languageHint?: string,
): Promise<{ displayName: string; language?: string; generation: number }> {
  return invoke("rexscript_apply_subtitle", {
    request: { candidateId, expectedGeneration, languageHint },
  });
}

export async function listenRexScriptModulesChanged(
  handler: (event: ModulesChangedEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<ModulesChangedEvent>("rexscript://modules-changed", (ev) =>
    handler(ev.payload),
  );
}

export async function listenRexScriptTmdbChanged(
  handler: (event: TmdbChangedEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<TmdbChangedEvent>("rexscript://tmdb-changed", (ev) =>
    handler(ev.payload),
  );
}
