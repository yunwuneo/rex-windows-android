import { Channel, invoke } from "@tauri-apps/api/core";
import { emitTo, listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { version as appVersion } from "../../package.json";
import { parseAppError } from "@/lib/errors";
import { sourcePrefKey } from "@/lib/playbackSourcePreference";
import type {
  AllowedSettingKey,
  AuthStateEvent,
  BytesStr,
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
  SmbBindPrefill,
  SmbShareUpsertInput,
  SmbShareView,
  SmbTestResult,
  StartItemRequest,
  StartPlaybackResponse,
  UserDataChangedEvent,
  UserDataDto,
} from "@/types/phase1";
import type {
  LocalDanmuImportResultDto,
  ManualSkipInput,
  PlayerEvent,
  PlayerEpisodeSummary,
  PlayerMediaModuleView,
  PlayerPreferenceRequest,
  PlayerSessionContextDto,
  PlayerSnapshot,
  ScreenshotResultDto,
  SkipSessionStateDto,
  SourceFallbackEvent,
  SubtitleAttachment,
  SubtitleStylePatch,
  TrackSelectionPatch,
  VideoTuningPatch,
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

import type {
  AboutInfoDto,
  AppUpdateChannel,
  AppUpdateCheckResult,
  AppUpdateProgressEvent,
  BoardChangedEvent,
  BoardCreateInput,
  BoardUpdateInput,
  CacheCategory,
  CacheClearedEvent,
  CacheClearResultDto,
  CacheStatsDto,
  ConfigBackupExportDto,
  ConfigBackupImportResultDto,
  DownloadDto,
  EnvironmentChangedEvent,
  EnvironmentCreateInput,
  EnvironmentDto,
  EnvironmentUpdateInput,
  EpisodeReminderDto,
  EpisodeReminderUpsertInput,
  FeedbackCreateInput,
  FeedbackRecordDto,
  GenreListDto,
  HomeBoardDto,
  LibrarySourcesChangedEvent,
  LocalFolderDto,
  PersonDetailDto,
  RawFilesListRequest,
  RawFilesListResponse,
  ReminderStatus,
  RexBoardExportV1,
  SearchHistoryAddInput,
  SearchHistoryDto,
  ServiceConfigChangedEvent,
  ServiceConfigDto,
  ServiceConfigTestResult,
  ServiceConfigUpsertInput,
  ServiceKind,
  SettingsNavigateEvent,
  SettingsPaneId,
  SettingsResetGroup,
  StartRawFilePlaybackRequest,
  SubscriptionDto,
  SubscriptionStatus,
  SubscriptionUpsertInput,
  UpcomingListDto,
  WindowStateDto,
} from "@/types/phase4";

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

export async function openSettingsWindow(pane?: SettingsPaneId): Promise<void> {
  if (!isTauriRuntime()) {
    const query = pane ? `?window=settings&pane=${encodeURIComponent(pane)}` : "?window=settings";
    window.open(`${window.location.origin}/${query}`, "_blank");
    return;
  }
  await invoke("open_settings_window", { pane: pane ?? null });
}

export async function focusMainWindow(): Promise<void> {
  if (!isTauriRuntime()) {
    window.open(`${window.location.origin}/?window=main`, "_blank");
    return;
  }
  await invoke("focus_main_window");
}

export async function requestPlayerSmbBinding(prefill: SmbBindPrefill | null): Promise<void> {
  await focusMainWindow();
  if (isTauriRuntime()) await emitTo("main", "player://bind-smb-requested", prefill);
}

export function listenPlayerSmbBinding(handler: (prefill: SmbBindPrefill | null) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return Promise.resolve(() => {});
  return listen<SmbBindPrefill | null>("player://bind-smb-requested", ({ payload }) => handler(payload));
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

export function playerGetSessionContext(expectedGen: number) {
  return invoke<PlayerSessionContextDto>("player_get_session_context", { expectedGen });
}

export function playerListSeasonEpisodes(expectedGen: number, seasonId: string) {
  return invoke<PlayerEpisodeSummary[]>("player_list_season_episodes", { expectedGen, seasonId });
}

export function playerSwitchSource(expectedGen: number, mediaSourceId?: string, serverLineIndex?: number) {
  return invoke<StartPlaybackResponse>("player_switch_source", { expectedGen, mediaSourceId, serverLineIndex });
}

export function playerSwitchEpisode(expectedGen: number, target: { direction?: "previous" | "next"; targetItemId?: string; autoPlay?: boolean }) {
  return invoke<StartPlaybackResponse>("player_switch_episode", { expectedGen, ...target });
}

export function playerRetryCurrent(expectedGen?: number) {
  return invoke<StartPlaybackResponse>("player_retry_current", { expectedGen });
}

export function playerSetTracks(expectedGen: number, tracks: TrackSelectionPatch) {
  return invoke<PlayerSnapshot>("player_set_tracks", { expectedGen, ...tracks });
}

export function playerSetAudioDelay(expectedGen: number, delaySec: number) {
  return invoke<PlayerSnapshot>("player_set_audio_delay", { expectedGen, delaySec });
}

export function playerSetSubDelay(expectedGen: number, delaySec: number) {
  return invoke<PlayerSnapshot>("player_set_sub_delay", { expectedGen, delaySec });
}

export function playerApplySubtitleStyle(expectedGen: number, style: SubtitleStylePatch, persist = false) {
  return invoke<PlayerSnapshot>("player_apply_subtitle_style", { expectedGen, style, persist });
}

export function playerSetVideoTuning(expectedGen: number, tuning: VideoTuningPatch, persist = false) {
  return invoke<PlayerSnapshot>("player_set_video_tuning", { expectedGen, ...tuning, persist });
}

export function playerCaptureScreenshot(expectedGen: number, mode?: "subtitles" | "video") {
  return invoke<ScreenshotResultDto>("player_capture_screenshot", { expectedGen, mode });
}

export function playerPickAndAddSubtitle(expectedGen: number, selectPrimary = true) {
  return invoke<SubtitleAttachment>("player_pick_and_add_subtitle", selectPrimary ? { expectedGen } : { expectedGen, selectPrimary });
}

export function playerImportLocalDanmu(expectedGen: number) {
  return invoke<LocalDanmuImportResultDto>("player_import_local_danmu", { expectedGen });
}

export function playerListMediaModules(capability: "danmu" | "subtitle") {
  return invoke<PlayerMediaModuleView[]>("player_list_media_modules", { capability });
}

export function playerSkipList(expectedGen: number) {
  return invoke<SkipSessionStateDto>("player_skip_list", { expectedGen });
}

export function playerSkipUpsertManual(expectedGen: number, input: ManualSkipInput) {
  return invoke<SkipSessionStateDto>("player_skip_upsert_manual", { expectedGen, ...input });
}

export function playerSkipDeleteManual(expectedGen: number, segmentId: string) {
  return invoke<SkipSessionStateDto>("player_skip_delete_manual", { expectedGen, segmentId });
}

export function playerUpdatePreference(item: PlayerPreferenceRequest) {
  return invoke<SettingRecord>("player_update_preference", { ...item });
}

export function playerUpdatePreferences(items: PlayerPreferenceRequest[]) {
  return invoke<SettingRecord[]>("player_update_preferences", { items });
}

export function listenPlayerContextChanged(handler: (context: PlayerSessionContextDto) => void) {
  if (!isTauriRuntime()) return Promise.resolve(() => {});
  return listen<PlayerSessionContextDto>("player://context-changed", ({ payload }) => handler(payload));
}

export function listenPlayerSourceFallback(handler: (event: SourceFallbackEvent) => void) {
  if (!isTauriRuntime()) return Promise.resolve(() => {});
  return listen<SourceFallbackEvent>("player://source-fallback", ({ payload }) => handler(payload));
}

/** Phase 1 Rust-orchestrated Drivemby item playback (B1). */
export async function playbackStartItem(
  request: StartItemRequest,
): Promise<StartPlaybackResponse> {
  const key = sourcePrefKey(request.catalogId, request.itemId);
  const preferred = request.mediaSourceId == null ? window.localStorage.getItem(key) : null;
  if (preferred) {
    try {
      return await invoke<StartPlaybackResponse>("playback_start_item", {
        request: { ...request, mediaSourceId: preferred },
      });
    } catch (error) {
      if (parseAppError(error).code !== "playback.noMediaSources") throw error;
      if (window.localStorage.getItem(key) === preferred) window.localStorage.removeItem(key);
    }
  }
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
  selectPrimary = true,
): Promise<SubtitleAttachment & { displayName: string; language?: string; generation: number }> {
  return invoke("rexscript_apply_subtitle", {
    request: { candidateId, expectedGeneration, languageHint, selectPrimary },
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

// ---------------------------------------------------------------------------
// Phase 4 Window State, About & Settings Batch/Reset (§3.1)
// ---------------------------------------------------------------------------

export async function windowGetState(): Promise<WindowStateDto | null> {
  if (!isTauriRuntime()) return null;
  return invoke<WindowStateDto | null>("window_get_state");
}

export async function windowSaveSettingsPane(
  pane: SettingsPaneId,
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("window_save_settings_pane", { pane });
}

export async function appGetAboutInfo(): Promise<AboutInfoDto> {
  if (!isTauriRuntime()) {
    return {
      appName: "Rex for Windows",
      appVersion,
      tauriVersion: "2.x (browser)",
      webview2Version: null,
      libmpvApiVersion: null,
      rexScriptVersion: "0.0.6",
      platform: "windows",
      arch: "x86_64",
      deviceId: "browser-preview",
      deviceName: "Browser Preview",
      dataDir: "%LOCALAPPDATA%\\Rex",
      buildChannel: "beta",
    };
  }
  return invoke<AboutInfoDto>("app_get_about_info");
}

export async function appCheckUpdate(channel?: AppUpdateChannel): Promise<AppUpdateCheckResult> {
  if (!isTauriRuntime()) return { status: "unconfigured" };
  return invoke<AppUpdateCheckResult>("app_check_update", { channel: channel ?? null });
}

export async function appInstallUpdate(): Promise<void> {
  if (!isTauriRuntime()) throw new Error("Update installation requires the Windows app.");
  await invoke("app_install_update");
}

export async function listenAppUpdateProgress(
  handler: (event: AppUpdateProgressEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<AppUpdateProgressEvent>(
    "app-updater://progress",
    (event) => handler(event.payload),
    { target: "settings" },
  );
}

export async function settingsSetBatch(
  items: SetSettingRequest[],
): Promise<SettingRecord[]> {
  if (!isTauriRuntime()) {
    const now = Date.now();
    return items.map((it) => ({
      key: it.key,
      value: it.value,
      rev: (it.expectedRev ?? 0) + 1,
      modifiedAt: now,
    }));
  }
  return invoke<SettingRecord[]>("settings_set_batch", { items });
}

export async function settingsResetGroup(
  group: SettingsResetGroup,
): Promise<SettingRecord[]> {
  if (!isTauriRuntime()) return [];
  return invoke<SettingRecord[]>("settings_reset_group", { group });
}

// ---------------------------------------------------------------------------
// Phase 4 Viewing Environments & Home Boards (§3.1)
// ---------------------------------------------------------------------------

export async function environmentList(): Promise<EnvironmentDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<EnvironmentDto[]>("environment_list");
}

export async function environmentCreate(
  input: EnvironmentCreateInput,
): Promise<EnvironmentDto> {
  if (!isTauriRuntime()) {
    const now = Date.now();
    return {
      id: `env-${now}`,
      name: input.name,
      avatarId: input.avatarId ?? "avatar-1",
      customAvatarPath: null,
      customAvatarUrl: null,
      activeBoardId: null,
      sidebarConfig: input.sidebarConfig ?? {},
      lastRouteJson: '{"name":"home"}',
      sortOrder: 0,
      rev: 1,
      createdAt: now,
      modifiedAt: now,
    };
  }
  return invoke<EnvironmentDto>("environment_create", {
    name: input.name,
    avatarId: input.avatarId ?? null,
    sidebarConfig: input.sidebarConfig ?? null,
  });
}

export async function environmentUpdate(
  input: EnvironmentUpdateInput,
): Promise<EnvironmentDto> {
  if (!isTauriRuntime()) {
    const now = Date.now();
    return {
      id: input.id,
      name: input.name ?? "Environment",
      avatarId: input.avatarId ?? "avatar-1",
      customAvatarPath: null,
      customAvatarUrl: null,
      activeBoardId: input.activeBoardId ?? null,
      sidebarConfig: input.sidebarConfig ?? {},
      lastRouteJson: '{"name":"home"}',
      sortOrder: 0,
      rev: input.expectedRev + 1,
      createdAt: now,
      modifiedAt: now,
    };
  }
  return invoke<EnvironmentDto>("environment_update", {
    id: input.id,
    name: input.name ?? null,
    avatarId: input.avatarId ?? null,
    clearCustomAvatar: input.clearCustomAvatar ?? null,
    activeBoardId: input.activeBoardId ?? null,
    sidebarConfig: input.sidebarConfig ?? null,
    expectedRev: input.expectedRev,
  });
}

export async function environmentDelete(id: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("environment_delete", { id });
}

export async function environmentSetActive(
  id: string,
): Promise<EnvironmentDto | null> {
  if (!isTauriRuntime()) return null;
  return invoke<EnvironmentDto | null>("environment_set_active", { id });
}

export async function environmentReorder(orderedIds: string[]): Promise<EnvironmentDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<EnvironmentDto[]>("environment_reorder", { orderedIds });
}

export async function environmentPickCustomAvatar(
  environmentId: string,
): Promise<EnvironmentDto | null> {
  if (!isTauriRuntime()) return null;
  return invoke<EnvironmentDto | null>("environment_pick_custom_avatar", {
    environmentId,
  });
}

export async function environmentSaveRoute(
  environmentId: string,
  route: string,
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("environment_save_route", { environmentId, route });
}

export async function boardList(
  environmentId: string,
): Promise<HomeBoardDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<HomeBoardDto[]>("board_list", { environmentId });
}

export async function boardCreate(
  input: BoardCreateInput,
): Promise<HomeBoardDto> {
  if (!isTauriRuntime()) {
    const now = Date.now();
    return {
      id: `board-${now}`,
      environmentId: input.environmentId,
      name: input.name,
      sourceType: "custom",
      sourceUrl: null,
      locked: false,
      schemaVersion: 1,
      sections: input.sections ?? [],
      lastSyncedAt: null,
      lastSyncError: null,
      sortOrder: 0,
      rev: 1,
      createdAt: now,
      modifiedAt: now,
    };
  }
  return invoke<HomeBoardDto>("board_create", {
    environmentId: input.environmentId,
    name: input.name,
    sections: input.sections ?? null,
  });
}

export async function boardUpdate(
  input: BoardUpdateInput,
): Promise<HomeBoardDto> {
  if (!isTauriRuntime()) {
    const now = Date.now();
    return {
      id: input.boardId,
      environmentId: "env-default",
      name: input.name ?? "Home",
      sourceType: "custom",
      sourceUrl: null,
      locked: input.locked ?? false,
      schemaVersion: 1,
      sections: input.sections ?? [],
      lastSyncedAt: null,
      lastSyncError: null,
      sortOrder: 0,
      rev: input.expectedRev + 1,
      createdAt: now,
      modifiedAt: now,
    };
  }
  return invoke<HomeBoardDto>("board_update", {
    boardId: input.boardId,
    name: input.name ?? null,
    locked: input.locked ?? null,
    sections: input.sections ?? null,
    expectedRev: input.expectedRev,
  });
}

export async function boardDetachSubscription(
  boardId: string,
  expectedRev: number,
): Promise<HomeBoardDto> {
  return invoke<HomeBoardDto>("board_detach_subscription", {
    boardId,
    expectedRev,
  });
}

export async function boardDelete(boardId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("board_delete", { boardId });
}

export async function boardReorder(
  environmentId: string,
  orderedIds: string[],
): Promise<HomeBoardDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<HomeBoardDto[]>("board_reorder", { environmentId, orderedIds });
}

export async function boardDuplicate(
  boardId: string,
  targetEnvironmentId: string,
): Promise<HomeBoardDto> {
  return invoke<HomeBoardDto>("board_duplicate", {
    boardId,
    targetEnvironmentId,
  });
}

export async function boardExport(boardId: string): Promise<RexBoardExportV1> {
  return invoke<RexBoardExportV1>("board_export", { boardId });
}

export async function boardImportJson(
  environmentId: string,
  rawJson: string,
): Promise<HomeBoardDto> {
  return invoke<HomeBoardDto>("board_import_json", {
    environmentId,
    rawJson,
  });
}

export async function boardSubscribeUrl(
  environmentId: string,
  url: string,
  name?: string,
): Promise<HomeBoardDto> {
  return invoke<HomeBoardDto>("board_subscribe_url", {
    environmentId,
    url,
    name: name ?? null,
  });
}

export async function boardSyncSubscribed(
  boardId: string,
): Promise<HomeBoardDto> {
  return invoke<HomeBoardDto>("board_sync_subscribed", { boardId });
}

// ---------------------------------------------------------------------------
// Phase 4 Search History, Subscriptions, Reminders & Downloads (§3.1)
// ---------------------------------------------------------------------------

export async function searchHistoryList(
  environmentId: string,
  limit?: number,
): Promise<SearchHistoryDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<SearchHistoryDto[]>("search_history_list", {
    environmentId,
    limit: limit ?? null,
  });
}

export async function searchHistoryAdd(
  input: SearchHistoryAddInput,
): Promise<SearchHistoryDto> {
  if (!isTauriRuntime()) {
    return {
      id: `sh-${Date.now()}`,
      environmentId: input.environmentId,
      query: input.query,
      sourceScope: input.sourceScope ?? "all",
      createdAt: Date.now(),
    };
  }
  return invoke<SearchHistoryDto>("search_history_add", {
    environmentId: input.environmentId,
    query: input.query,
    sourceScope: input.sourceScope ?? null,
  });
}

export async function searchHistoryDelete(id: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("search_history_delete", { id });
}

export async function searchHistoryClear(environmentId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("search_history_clear", { environmentId });
}

export async function subscriptionList(
  environmentId: string,
  status?: SubscriptionStatus,
): Promise<SubscriptionDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<SubscriptionDto[]>("subscription_list", {
    environmentId,
    status: status ?? null,
  });
}

export async function subscriptionUpsert(
  input: SubscriptionUpsertInput,
): Promise<SubscriptionDto> {
  return invoke<SubscriptionDto>("subscription_upsert", { input });
}

export async function subscriptionDelete(id: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("subscription_delete", { id });
}

export async function reminderList(
  status?: ReminderStatus,
): Promise<EpisodeReminderDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<EpisodeReminderDto[]>("reminder_list", {
    status: status ?? null,
  });
}

export async function reminderUpsert(
  input: EpisodeReminderUpsertInput,
): Promise<EpisodeReminderDto> {
  return invoke<EpisodeReminderDto>("reminder_upsert", { input });
}

export async function reminderDismiss(id: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("reminder_dismiss", { id });
}

export async function downloadList(
  environmentId?: string,
): Promise<DownloadDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<DownloadDto[]>("download_list", {
    environmentId: environmentId ?? null,
  });
}

export async function downloadDelete(
  id: string,
  deleteLocalFile: boolean,
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("download_delete", { id, deleteLocalFile });
}

// ---------------------------------------------------------------------------
// Phase 4 Local Folders & Raw Files Browser (§3.1, §3.2)
// ---------------------------------------------------------------------------

export async function localFolderList(): Promise<LocalFolderDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<LocalFolderDto[]>("local_folder_list");
}

export async function localFolderPickAndAdd(
  name?: string,
): Promise<LocalFolderDto | null> {
  if (!isTauriRuntime()) return null;
  return invoke<LocalFolderDto | null>("local_folder_pick_and_add", {
    name: name ?? null,
  });
}

export async function localFolderRemove(folderId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("local_folder_remove", { folderId });
}

export async function rawFilesList(
  request: RawFilesListRequest,
): Promise<RawFilesListResponse> {
  if (!isTauriRuntime()) {
    return {
      rootKind: request.rootKind,
      rootId: request.rootId,
      rootName: request.rootId,
      relSegments: request.relSegments,
      entries: [],
      totalCount: 0,
      truncated: false,
    };
  }
  return invoke<RawFilesListResponse>("raw_files_list", { request });
}

export async function playbackStartRawFile(
  request: StartRawFilePlaybackRequest,
): Promise<StartPlaybackResponse> {
  return invoke<StartPlaybackResponse>("playback_start_raw_file", { request });
}

// ---------------------------------------------------------------------------
// Phase 4 Sensitive Service Configs, Cache, Feedback & Backup (§3.1)
// ---------------------------------------------------------------------------

const legacyServiceConfigKeys: Partial<Record<ServiceKind, Record<string, string>>> = {
  ai_subtitles: { endpointUrl: "baseUrl", modelName: "model" },
  reverse_proxy: { url: "proxyUrl", catalogIds: "boundCatalogIds" },
  self_hosted_sub: {
    endpointUrl: "serverUrl",
    authMode: "authType",
    syncUnsubscribe: "removeOnUnsubscribe",
  },
  trakt: {
    scrobble: "scrobblePlayback",
    watched: "syncPlayed",
    watchlist: "syncWatchlist",
    favorites: "syncFavorites",
  },
};

function normalizeServiceConfig<K extends ServiceKind>(dto: ServiceConfigDto<K>): ServiceConfigDto<K> {
  const aliases = legacyServiceConfigKeys[dto.serviceKind];
  if (!aliases) return dto;
  const config: Record<string, unknown> = { ...dto.config };
  for (const [legacy, current] of Object.entries(aliases)) {
    if (!Object.hasOwn(config, legacy)) continue;
    config[current] ??= config[legacy];
    delete config[legacy];
  }
  return { ...dto, config: config as ServiceConfigDto<K>["config"] };
}

export async function serviceConfigList<K extends ServiceKind = ServiceKind>(
  serviceKind?: K,
): Promise<ServiceConfigDto<K>[]> {
  if (!isTauriRuntime()) return [];
  const configs = await invoke<ServiceConfigDto<K>[]>("service_config_list", {
    serviceKind: serviceKind ?? null,
  });
  return configs.map(normalizeServiceConfig);
}

export function serviceConfigGet<K extends Exclude<ServiceKind, "reverse_proxy">>(
  serviceId: K,
): Promise<ServiceConfigDto<K> | null>;
export function serviceConfigGet(serviceId: string): Promise<ServiceConfigDto | null>;
export async function serviceConfigGet(
  serviceId: string,
): Promise<ServiceConfigDto | null> {
  if (!isTauriRuntime()) return null;
  const config = await invoke<ServiceConfigDto | null>("service_config_get", { serviceId });
  return config ? normalizeServiceConfig(config) : null;
}

export async function serviceConfigUpsert(
  input: ServiceConfigUpsertInput,
): Promise<ServiceConfigDto> {
  return invoke<ServiceConfigDto>("service_config_upsert", {
    serviceId: input.serviceId,
    serviceKind: input.serviceKind,
    config: input.config,
    secretAction: input.secretAction,
    secretValue: input.secretValue ?? null,
    secondarySecretAction: input.secondarySecretAction ?? null,
    secondarySecretValue: input.secondarySecretValue ?? null,
    expectedRev: input.expectedRev ?? null,
  });
}

export async function serviceConfigDelete(serviceId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("service_config_delete", { serviceId });
}

export async function serviceConfigTest(
  serviceId: string,
  otpCode?: string,
): Promise<ServiceConfigTestResult> {
  if (!isTauriRuntime()) {
    return { ok: false, message: "Not running inside Tauri runtime", latencyMs: null };
  }
  return invoke<ServiceConfigTestResult>("service_config_test", {
    serviceId,
    otpCode: otpCode ?? null,
  });
}

export async function cacheGetStats(): Promise<CacheStatsDto> {
  if (!isTauriRuntime()) {
    return {
      dataDirDisplay: "%LOCALAPPDATA%\\Rex",
      totalBytes: "0" as BytesStr,
      freeDiskBytes: null,
      categories: [
        { category: "images", sizeBytes: "0" as BytesStr, itemCount: 0, safeToAutoClear: true },
        { category: "videoCache", sizeBytes: "0" as BytesStr, itemCount: 0, safeToAutoClear: true },
        { category: "downloads", sizeBytes: "0" as BytesStr, itemCount: 0, safeToAutoClear: false },
        { category: "models", sizeBytes: "0" as BytesStr, itemCount: 0, safeToAutoClear: false },
        { category: "mediaMetadata", sizeBytes: "0" as BytesStr, itemCount: 0, safeToAutoClear: true },
        { category: "scriptResults", sizeBytes: "0" as BytesStr, itemCount: 0, safeToAutoClear: true },
        { category: "scriptSharedCache", sizeBytes: "0" as BytesStr, itemCount: 0, safeToAutoClear: false },
        { category: "tempSubtitles", sizeBytes: "0" as BytesStr, itemCount: 0, safeToAutoClear: true },
      ],
      measuredAt: Date.now(),
    };
  }
  return invoke<CacheStatsDto>("cache_get_stats");
}

export async function cacheClearCategory(
  category: CacheCategory,
): Promise<CacheClearResultDto> {
  if (!isTauriRuntime()) {
    return { category, freedBytes: "0" as BytesStr, skippedCount: 0 };
  }
  return invoke<CacheClearResultDto>("cache_clear_category", { category });
}

export async function feedbackList(): Promise<FeedbackRecordDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<FeedbackRecordDto[]>("feedback_list");
}

export async function feedbackCreate(
  input: FeedbackCreateInput,
): Promise<FeedbackRecordDto> {
  if (!isTauriRuntime()) {
    const now = Date.now();
    return {
      id: `fb-${now}`,
      category: input.category,
      title: input.title,
      content: input.content,
      contact: input.contact ?? null,
      attachments: [],
      diagnostics: input.includeDiagnostics ? { runtime: "browser" } : null,
      status: "saved_local",
      createdAt: now,
      modifiedAt: now,
    };
  }
  return invoke<FeedbackRecordDto>("feedback_create", {
    category: input.category,
    title: input.title,
    content: input.content,
    contact: input.contact ?? null,
    includeDiagnostics: input.includeDiagnostics,
  });
}

export async function feedbackDelete(id: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("feedback_delete", { id });
}

export async function configBackupExport(): Promise<ConfigBackupExportDto> {
  return invoke<ConfigBackupExportDto>("config_backup_export");
}

export async function configBackupImport(
  rawJson: string,
): Promise<ConfigBackupImportResultDto> {
  return invoke<ConfigBackupImportResultDto>("config_backup_import", {
    rawJson,
  });
}

export async function rexscriptReorderModules(
  orderedInstallIds: string[],
): Promise<InstalledModuleDto[]> {
  if (!isTauriRuntime()) return [];
  return invoke<InstalledModuleDto[]>("rexscript_reorder_modules", { orderedInstallIds });
}

// ---------------------------------------------------------------------------
// Phase 4 Drivemby Incremental Queries (§3.4)
// ---------------------------------------------------------------------------

export async function drivembyGetSimilar(
  catalogId: string,
  itemId: string,
  limit?: number,
): Promise<ItemListDto> {
  if (!isTauriRuntime()) return { items: [], totalRecordCount: 0 };
  return invoke<ItemListDto>("drivemby_get_similar", {
    catalogId,
    itemId,
    limit: limit ?? null,
  });
}

export async function drivembyGetPersonDetail(
  catalogId: string,
  personId: string,
): Promise<PersonDetailDto> {
  if (!isTauriRuntime()) {
    return {
      id: personId,
      name: "",
      providerIds: {},
      capabilitySupported: false,
    };
  }
  return invoke<PersonDetailDto>("drivemby_get_person_detail", {
    catalogId,
    personId,
  });
}

export async function drivembyGetPersonItems(
  catalogId: string,
  personId: string,
  params?: ItemsQueryParams,
): Promise<ItemListDto> {
  if (!isTauriRuntime()) return { items: [], totalRecordCount: 0 };
  return invoke<ItemListDto>("drivemby_get_person_items", {
    catalogId,
    personId,
    params: params ?? null,
  });
}

export async function drivembyGetUpcoming(
  catalogId: string,
  startIndex?: number,
  limit?: number,
): Promise<UpcomingListDto> {
  if (!isTauriRuntime()) {
    return {
      items: [],
      totalRecordCount: 0,
      capabilitySupported: false,
      fromCache: false,
    };
  }
  return invoke<UpcomingListDto>("drivemby_get_upcoming", {
    catalogId,
    startIndex: startIndex ?? null,
    limit: limit ?? null,
  });
}

export async function drivembyGetGenres(
  catalogId: string,
  parentId?: string,
  startIndex?: number,
  limit?: number,
): Promise<GenreListDto> {
  if (!isTauriRuntime()) return { items: [], totalRecordCount: 0 };
  return invoke<GenreListDto>("drivemby_get_genres", {
    catalogId,
    parentId: parentId ?? null,
    startIndex: startIndex ?? null,
    limit: limit ?? null,
  });
}

// ---------------------------------------------------------------------------
// Phase 4 Cross-Window Event Listeners (§2.3)
// ---------------------------------------------------------------------------

export async function listenServiceConfigChanged(
  handler: (event: ServiceConfigChangedEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<ServiceConfigChangedEvent>("service-config://changed", (ev) =>
    handler(ev.payload),
  );
}

export async function listenEnvironmentChanged(
  handler: (event: EnvironmentChangedEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<EnvironmentChangedEvent>("environment://changed", (ev) =>
    handler(ev.payload),
  );
}

export async function listenBoardChanged(
  handler: (event: BoardChangedEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<BoardChangedEvent>("board://changed", (ev) =>
    handler(ev.payload),
  );
}

export async function listenCacheCleared(
  handler: (event: CacheClearedEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<CacheClearedEvent>("cache://cleared", (ev) =>
    handler(ev.payload),
  );
}

export async function listenLibrarySourcesChanged(
  handler: (event: LibrarySourcesChangedEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<LibrarySourcesChangedEvent>("library://sources-changed", (ev) =>
    handler(ev.payload),
  );
}

export async function listenSettingsNavigate(
  handler: (event: SettingsNavigateEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<SettingsNavigateEvent>("settings://navigate", (ev) =>
    handler(ev.payload),
  );
}
