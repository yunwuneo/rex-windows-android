import type { BytesStr, ItemDto, PersonDto, TicksStr } from "@/types/phase1";
import type { RexMediaItem } from "@/types/rexscript";

// ============================================================================
// Settings & Control Enums (aligned with phase4-arch-review.md §2.1)
// ============================================================================

export type SettingsPaneId =
  | "rex-pro"
  | "cache"
  | "icloud"
  | "trakt"
  | "playback"
  | "picture-sound"
  | "controls"
  | "ai-subtitles"
  | "aggregated-data"
  | "modules"
  | "interface"
  | "episode-reminders"
  | "reverse-proxy"
  | "self-hosted-subscriptions"
  | "pro-licensing"
  | "feedback"
  | "onboarding"
  | "about";

export type SettingsResetGroup =
  | "playback"
  | "picture-sound"
  | "controls"
  | "ai-subtitles"
  | "danmu"
  | "aggregated-data"
  | "interface"
  | "reminders"
  | "cache"
  | "updates"
  | "sync";

export type ReducedMotionMode = "system" | "on" | "off";
export type SkipMode = "off" | "manual" | "auto";
export type SkipAutoNotice = "before" | "after" | "none";
export type SkipSource =
  | "manual"
  | "emby"
  | "theintrodb"
  | "introdb"
  | "publicmetadb";

export type AspectMode = "fit" | "fill" | "stretch" | "original";
export type HdrMode = "auto" | "force_hdr" | "sdr_tonemap";
export type ToneMappingMode =
  | "auto"
  | "bt.2446a"
  | "spline"
  | "reinhard"
  | "hable"
  | "clip";
export type VideoEnhancement = "off" | "cas" | "anime4k_fast" | "anime4k_hq";
export type AudioEngine = "wasapi" | "wasapi_exclusive" | "auto";
export type PlaybackRateOption = 0.5 | 0.75 | 1.0 | 1.25 | 1.5 | 1.75 | 2.0;
export type AsrModel =
  | "none"
  | "whisper-tiny"
  | "whisper-base"
  | "whisper-small"
  | "whisper-medium"
  | "whisper-large-v3-turbo";
export type TranslateMode = "off" | "system" | "ai";
export type SubtitleDisplayMode =
  | "translated_only"
  | "orig_plus_trans"
  | "trans_plus_orig";
export type DataProviderKind = "drivemby" | "tmdb" | "rexscript";
export type SourceSortOrder = "quality" | "bitrate" | "size" | "name" | "origin";
export type HeroArtworkMode = "backdrop" | "textless_poster" | "auto";
export type TrailerAutoplayMode = "off" | "muted" | "on";
export type IconPack = "default" | "minimal" | "classic";
export type SidebarAutoVisibility = "auto" | "show" | "hide";

// ============================================================================
// Player Shortcuts (8 fixed actions, aligned with §2.1)
// ============================================================================

export type PlayerShortcutAction =
  | "playPause"
  | "seekBackward"
  | "seekForward"
  | "volumeUp"
  | "volumeDown"
  | "previousEpisode"
  | "nextEpisode"
  | "captureFrame";

export interface PlayerShortcuts {
  playPause: string | null;
  seekBackward: string | null;
  seekForward: string | null;
  volumeUp: string | null;
  volumeDown: string | null;
  previousEpisode: string | null;
  nextEpisode: string | null;
  captureFrame: string | null;
}

export const PLAYER_SHORTCUT_ACTIONS: readonly PlayerShortcutAction[] = [
  "playPause",
  "seekBackward",
  "seekForward",
  "volumeUp",
  "volumeDown",
  "previousEpisode",
  "nextEpisode",
  "captureFrame",
] as const;

export const DEFAULT_PLAYER_SHORTCUTS: PlayerShortcuts = {
  playPause: "Space",
  seekBackward: "ArrowLeft",
  seekForward: "ArrowRight",
  volumeUp: "ArrowUp",
  volumeDown: "ArrowDown",
  previousEpisode: null,
  nextEpisode: null,
  captureFrame: "Ctrl+'",
};

export const RESERVED_SHORTCUTS = new Set<string>([
  "Escape",
  "Alt+F4",
  "Ctrl+W",
  "Ctrl+Q",
  "Alt+ArrowLeft",
  "Alt+ArrowRight",
  "F11",
  "Tab",
  "Shift+Tab",
  "PrintScreen",
]);

// ============================================================================
// Sensitive Service Configs (P4-B2: SecretStore + service_configs)
// ============================================================================

export interface AiSubtitlesConfig {
  provider?: string;
  baseUrl?: string;
  model?: string;
  enabled?: boolean;
}

export interface ReverseProxyConfig {
  name?: string;
  proxyUrl?: string;
  username?: string;
  enabled?: boolean;
  applyToExternal?: boolean;
  boundCatalogIds?: string[];
}

export interface SelfHostedSubConfig {
  enabled?: boolean;
  serverUrl?: string;
  authType?: "token" | "password";
  username?: string;
  requireOtp?: boolean;
  removeOnUnsubscribe?: boolean;
  lastVerifiedAt?: number;
}

export interface TraktConfig {
  enabled?: boolean;
  username?: string;
  scrobblePlayback?: boolean;
  syncPlayed?: boolean;
  syncWatchlist?: boolean;
  syncFavorites?: boolean;
  lastSyncedAt?: number;
}

export interface ProLicenseConfig {
  edition?: string;
  email?: string;
  active?: boolean;
  activatedAt?: number;
}

interface ServiceConfigByKind {
  ai_subtitles: AiSubtitlesConfig;
  reverse_proxy: ReverseProxyConfig;
  self_hosted_sub: SelfHostedSubConfig;
  trakt: TraktConfig;
  pro_license: ProLicenseConfig;
}

export type ServiceKind = keyof ServiceConfigByKind;

export type SecretWriteAction = "keep" | "set" | "clear";

export interface ServiceConfigDto<K extends ServiceKind = ServiceKind> {
  serviceId: string;
  serviceKind: K;
  config: ServiceConfigByKind[K];
  hasSecret: boolean;
  hasSecondarySecret?: boolean;
  maskedHint?: string | null;
  rev: number;
  createdAt: number;
  modifiedAt: number;
}

export type ServiceConfigUpsertInput = {
  [K in ServiceKind]: {
    serviceKind: K;
    config: ServiceConfigByKind[K];
  };
}[ServiceKind] & {
  serviceId: string;
  secretAction: SecretWriteAction;
  secretValue?: string;
  secondarySecretAction?: SecretWriteAction;
  secondarySecretValue?: string;
  expectedRev?: number;
};

export interface ServiceConfigTestResult {
  ok: boolean;
  message: string;
  latencyMs: number | null;
}

// ============================================================================
// Viewing Environments, Avatars & Customizable Sidebar
// ============================================================================

export type AvatarPresetId =
  | "avatar-1"
  | "avatar-2"
  | "avatar-3"
  | "avatar-4"
  | "avatar-5"
  | "avatar-6"
  | "avatar-7"
  | "avatar-8"
  | "avatar-9"
  | "avatar-10"
  | "avatar-11"
  | "avatar-12"
  | "avatar-13"
  | "avatar-14"
  | "avatar-15"
  | "avatar-16"
  | "avatar-17"
  | "avatar-18"
  | "avatar-19"
  | "avatar-20"
  | "avatar-21"
  | "avatar-22"
  | "avatar-23"
  | "avatar-24";

export interface EnvironmentAvatarSpec {
  presetId: AvatarPresetId;
  /** Controlled `rex-img://localhost/avatar/<envId>?v=<rev>` URL (P4-B5). */
  customAvatarUrl?: string | null;
  /** Optional 1–2 char glyph override for avatar-19..24. */
  customGlyph?: string | null;
}

export type SidebarGroupId = "primary" | "watch" | "manage";

export type SidebarItemId =
  | "home"
  | "discover"
  | "search"
  | "watching"
  | "calendar"
  | "watchlist"
  | "favorites"
  | "subscription"
  | "download"
  | "libraries"
  | "my";

export interface SidebarItemState {
  id: SidebarItemId;
  group: SidebarGroupId;
  /** `home` is always visible; `subscription` / `download` default to `"auto"`. */
  visibilityMode: SidebarAutoVisibility;
}

export interface SidebarConfig {
  collapsed?: boolean;
  /** Full absolute ordering across all 11 items (hidden items retain their slot). */
  items?: SidebarItemState[];
  /** Optional compatibility mirrors for backend schemas using watchOrder + hiddenIds. */
  watchOrder?: SidebarItemId[];
  hiddenIds?: SidebarItemId[];
  /** Custom glyph override for character stamp avatars (avatar-19..24). */
  customGlyph?: string | null;
}

export interface EnvironmentDto {
  id: string;
  name: string;
  avatarId: AvatarPresetId | string;
  /** Controlled relative filename under `%LOCALAPPDATA%/avatars/` or null (P4-B5). */
  customAvatarPath?: string | null;
  /** Ready-to-resolve `rex-img://localhost/avatar/{id}?v={rev}` if custom avatar is set. */
  customAvatarUrl?: string | null;
  activeBoardId?: string | null;
  sidebarConfig: SidebarConfig;
  lastRouteJson: string;
  sortOrder: number;
  rev: number;
  createdAt: number;
  modifiedAt: number;
}

export interface EnvironmentCreateInput {
  name: string;
  avatarId?: AvatarPresetId;
  sidebarConfig?: SidebarConfig;
}

export interface EnvironmentUpdateInput {
  id: string;
  name?: string;
  avatarId?: AvatarPresetId;
  clearCustomAvatar?: boolean;
  activeBoardId?: string | null;
  sidebarConfig?: SidebarConfig;
  expectedRev: number;
}

// ============================================================================
// 13 BoardWidgetStyle Home Boards & Unified BoardItem Adapter Model
// ============================================================================

export type BoardWidgetStyle =
  | "banner"
  | "stack"
  | "stackEditorial"
  | "posterCollage"
  | "cover"
  | "list"
  | "listCompact"
  | "posterWall"
  | "backdropFeature"
  | "fullWidthBackdrop"
  | "fullWidthPoster"
  | "fullWidthWatchProgress"
  | "personRail";

export const ALL_BOARD_WIDGET_STYLES: readonly BoardWidgetStyle[] = [
  "banner",
  "stack",
  "stackEditorial",
  "posterCollage",
  "cover",
  "list",
  "listCompact",
  "posterWall",
  "backdropFeature",
  "fullWidthBackdrop",
  "fullWidthPoster",
  "fullWidthWatchProgress",
  "personRail",
] as const;

export type DrivembyBoardPreset =
  | "resume"
  | "nextUp"
  | "latest"
  | "movies"
  | "tvshows"
  | "boxsets"
  | "watchlist"
  | "favorites";

export interface SavedFilterSnapshot {
  mediaType?: "all" | "movie" | "tv";
  yearPreset?: string;
  yearFrom?: number | null;
  yearTo?: number | null;
  region?: string;
  language?: string;
  genres?: string[];
  studio?: string;
  sortBy?: string;
  sortOrder?: "Ascending" | "Descending";
  customId?: string;
  keyword?: string;
  sourceIds?: string[];
}

export interface SavedFilterPreset {
  id: string;
  label: string;
  query: SavedFilterSnapshot;
  createdAt: number;
  modifiedAt: number;
}

export type BoardSectionSource =
  | {
      kind: "drivemby";
      catalogId?: string;
      preset: DrivembyBoardPreset;
      viewId?: string;
      genres?: string[];
      sortBy?: string[];
      sortOrder?: "Ascending" | "Descending";
    }
  | {
      kind: "rexscript";
      installId?: string;
      widgetId: string;
      moduleId: string;
      functionName?: string;
      params: Record<string, string>;
    }
  | {
      kind: "savedFilter";
      filterId: string;
      label: string;
      query: SavedFilterSnapshot;
    }
  | {
      kind: "local_subscriptions";
      status?: SubscriptionStatus;
      params?: Record<string, string>;
    };

export type BoardSectionWireSource = BoardSectionSource
  | {
      kind: "drivemby_resume" | "drivemby_next_up" | "drivemby_watchlist" | "drivemby_favorites";
      catalogId?: string;
      params?: Record<string, string>;
    }
  | {
      kind: "drivemby_latest" | "drivemby_items";
      catalogId?: string;
      parentId?: string;
      params?: Record<string, string>;
    }
  | {
      kind: "rexscript_module";
      widgetId: string;
      moduleId: string;
      params: Record<string, string>;
    };

export interface BoardSectionConfig {
  sectionId: string;
  title: string;
  subtitle?: string;
  style: BoardWidgetStyle;
  variant?: string;
  visible: boolean;
  maxItems?: number;
  source: BoardSectionWireSource;
}

export type HomeBoardSourceType = "custom" | "subscribed";

export interface HomeBoardDto {
  id: string;
  environmentId: string;
  name: string;
  sourceType: HomeBoardSourceType;
  sourceUrl?: string | null;
  locked: boolean;
  schemaVersion: number;
  sections: BoardSectionConfig[];
  lastSyncedAt?: number | null;
  lastSyncError?: string | null;
  sortOrder: number;
  rev: number;
  createdAt: number;
  modifiedAt: number;
}

export interface BoardCreateInput {
  environmentId: string;
  name: string;
  sections?: BoardSectionConfig[];
}

export interface BoardUpdateInput {
  boardId: string;
  name?: string;
  locked?: boolean;
  sections?: BoardSectionConfig[];
  expectedRev: number;
}

export interface RexBoardExportV1 {
  schemaVersion: 1;
  exportedAt: number;
  board: {
    name: string;
    sections: BoardSectionConfig[];
  };
}

export type BoardItemMediaKind =
  | "movie"
  | "series"
  | "episode"
  | "boxset"
  | "person"
  | "collection"
  | "other";

export type BoardItemSource =
  | {
      kind: "drivemby";
      catalogId: string;
      itemId: string;
      item: ItemDto;
    }
  | {
      kind: "rexscript";
      installId: string;
      widgetId: string;
      item: RexMediaItem;
    }
  | {
      kind: "person";
      catalogId?: string;
      installId?: string;
      personId: string;
      person: PersonDto;
    }
  | {
      kind: "subscription";
      subscriptionId: string;
      subscription: SubscriptionDto;
    };

export interface BoardItemProgress {
  percent: number;
  positionTicks?: TicksStr;
  runTimeTicks?: TicksStr | null;
  remainingText?: string;
  episodeLabel?: string;
}

/** Unified data model consumed by all 13 `BoardWidgetStyle` renderers. */
export interface BoardItem {
  key: string;
  title: string;
  subtitle?: string;
  overview?: string;
  year?: number | null;
  rating?: number | null;
  rank?: number;
  mediaKind: BoardItemMediaKind;
  posterUrl?: string | null;
  backdropUrl?: string | null;
  logoUrl?: string | null;
  progress?: BoardItemProgress;
  badges?: string[];
  sourceLabel?: string;
  childCount?: number | null;
  /** Optional grouped thumbnails for `stack` / `stackEditorial` collections. */
  subPosters?: string[];
  source: BoardItemSource;
}

// ============================================================================
// Search History & Recent Opened
// ============================================================================

export interface SearchHistoryDto {
  id: string;
  environmentId: string;
  query: string;
  sourceScope: string;
  createdAt: number;
}

export interface SearchHistoryAddInput {
  environmentId: string;
  query: string;
  sourceScope?: string;
}

export interface RexScriptDetailItem {
  installId: string;
  widgetId?: string;
  item: RexMediaItem;
}

export interface RecentOpenedItem {
  key: string;
  kind: "media" | "person";
  title: string;
  subtitle?: string;
  posterUrl?: string | null;
  catalogId?: string;
  itemId?: string;
  personId?: string;
  installId?: string;
  rexscriptItem?: RexScriptDetailItem;
  openedAt: number;
}

// ============================================================================
// Watch Sub-Pages: Subscriptions, Episode Reminders, Downloads
// ============================================================================

export type SubscriptionSourceKind =
  | "drivemby"
  | "rexscript"
  | "tmdb"
  | "self_hosted";
export type SubscriptionMediaType = "movie" | "tv" | "anime" | "other";
export type SubscriptionStatus =
  | "watching"
  | "upcoming"
  | "completed"
  | "paused";

export interface SubscriptionDto {
  id: string;
  environmentId: string;
  sourceKind: SubscriptionSourceKind;
  catalogId?: string | null;
  installId?: string | null;
  externalId: string;
  mediaType: SubscriptionMediaType;
  title: string;
  posterUrl?: string | null;
  tmdbId?: string | null;
  imdbId?: string | null;
  status: SubscriptionStatus;
  nextAirDate?: string | null;
  nextSeason?: number | null;
  nextEpisode?: number | null;
  notifyEnabled: boolean;
  metadata: Record<string, unknown>;
  rev: number;
  createdAt: number;
  modifiedAt: number;
}

export interface SubscriptionUpsertInput {
  id?: string;
  environmentId: string;
  sourceKind: SubscriptionSourceKind;
  catalogId?: string | null;
  installId?: string | null;
  externalId: string;
  mediaType: SubscriptionMediaType;
  title: string;
  posterUrl?: string | null;
  tmdbId?: string | null;
  imdbId?: string | null;
  status?: SubscriptionStatus;
  nextAirDate?: string | null;
  nextSeason?: number | null;
  nextEpisode?: number | null;
  notifyEnabled?: boolean;
  metadata?: Record<string, unknown>;
  expectedRev?: number;
}

export type ReminderTriggerKind = "air_date" | "library_arrival" | "both";
export type ReminderStatus = "pending" | "notified" | "dismissed" | "snoozed";

export interface EpisodeReminderDto {
  id: string;
  subscriptionId?: string | null;
  catalogId?: string | null;
  itemId?: string | null;
  seriesTitle: string;
  seasonNumber?: number | null;
  episodeNumber?: number | null;
  airAt?: number | null;
  remindOffsetMin: number;
  triggerKind: ReminderTriggerKind;
  status: ReminderStatus;
  notifiedAt?: number | null;
  createdAt: number;
  modifiedAt: number;
}

export interface EpisodeReminderUpsertInput {
  id?: string;
  subscriptionId?: string | null;
  catalogId?: string | null;
  itemId?: string | null;
  seriesTitle: string;
  seasonNumber?: number | null;
  episodeNumber?: number | null;
  airAt?: number | null;
  remindOffsetMin?: number;
  triggerKind?: ReminderTriggerKind;
  status?: ReminderStatus;
}

export type DownloadSourceKind = "drivemby" | "smb" | "local" | "rexscript";
export type DownloadStatus =
  | "queued"
  | "downloading"
  | "paused"
  | "completed"
  | "failed"
  | "cancelled";

export interface DownloadDto {
  id: string;
  environmentId?: string | null;
  sourceKind: DownloadSourceKind;
  catalogId?: string | null;
  itemId?: string | null;
  mediaSourceId?: string | null;
  title: string;
  subtitle?: string | null;
  posterUrl?: string | null;
  /** Controlled relative path under downloads root only (never an OS path). */
  localRelPath?: string | null;
  status: DownloadStatus;
  totalBytes: BytesStr;
  downloadedBytes: BytesStr;
  errorMessage?: string | null;
  createdAt: number;
  modifiedAt: number;
  completedAt?: number | null;
}

// ============================================================================
// Feedback, Local Folders & Raw Files Browser (P4-B4)
// ============================================================================

export type FeedbackCategory = "bug" | "feature" | "playback" | "ui" | "other";
export type FeedbackStatus = "draft" | "saved_local" | "submitted" | "closed";

export interface FeedbackRecordDto {
  id: string;
  category: FeedbackCategory;
  title: string;
  content: string;
  contact?: string | null;
  attachments: string[];
  diagnostics?: Record<string, unknown> | null;
  status: FeedbackStatus;
  createdAt: number;
  modifiedAt: number;
}

export interface FeedbackCreateInput {
  category: FeedbackCategory;
  title: string;
  content: string;
  contact?: string;
  includeDiagnostics: boolean;
}

export interface LocalFolderDto {
  id: string;
  name: string;
  /** Display label or redacted/canonical path returned by backend for Settings/Libraries. */
  rootPath: string;
  sortOrder: number;
  rev: number;
  createdAt: number;
  modifiedAt: number;
}

export type RawFilesRootKind = "smb_share" | "local_folder";
export type RawFileMediaKind =
  | "directory"
  | "video"
  | "subtitle"
  | "image"
  | "audio"
  | "text"
  | "other";

export interface RawFileEntryDto {
  name: string;
  relSegments: string[];
  isDir: boolean;
  sizeBytes: BytesStr;
  modifiedAt: number;
  mediaKind: RawFileMediaKind;
  playable: boolean;
  navigable: boolean;
  extension?: string | null;
}

export interface RawFilesListRequest {
  rootKind: RawFilesRootKind;
  rootId: string;
  relSegments: string[];
  sortBy?: "name" | "modifiedAt" | "size";
  sortOrder?: "asc" | "desc";
  filter?: string | null;
  offset?: number;
  limit?: number;
}

export interface RawFilesListResponse {
  rootKind: RawFilesRootKind;
  rootId: string;
  rootName: string;
  relSegments: string[];
  entries: RawFileEntryDto[];
  totalCount: number;
  truncated: boolean;
}

export interface StartRawFilePlaybackRequest {
  rootKind: RawFilesRootKind;
  rootId: string;
  relSegments: string[];
  title?: string;
  startTicks?: TicksStr;
}

// ============================================================================
// Cache Stats & Cleanup (P4-B8), Window State, About, Backup
// ============================================================================

export type CacheCategory =
  | "images"
  | "scriptResults"
  | "scriptSharedCache"
  | "mediaMetadata"
  | "tempSubtitles"
  | "videoCache"
  | "downloads"
  | "models"
  | "allSafe";

export interface CacheCategoryStatDto {
  category: Exclude<CacheCategory, "allSafe">;
  sizeBytes: BytesStr;
  itemCount: number;
  safeToAutoClear: boolean;
}

export interface CacheStatsDto {
  dataDirDisplay: string;
  totalBytes: BytesStr;
  freeDiskBytes?: BytesStr | null;
  categories: CacheCategoryStatDto[];
  measuredAt: number;
}

export interface CacheClearResultDto {
  category: CacheCategory;
  freedBytes: BytesStr;
  skippedCount?: number;
}

export interface WindowStateDto {
  windowLabel: "main" | "settings" | "player";
  x?: number | null;
  y?: number | null;
  width: number;
  height: number;
  maximized: boolean;
  lastSettingsPane?: SettingsPaneId | null;
  scaleFactorMilli: number;
  updatedAt: number;
}

export interface AboutInfoDto {
  tmdbKeyConfigured?: boolean;
  selfHostedSubActive?: boolean;
  appName: string;
  appVersion: string;
  tauriVersion: string;
  webview2Version?: string | null;
  libmpvApiVersion?: string | null;
  rexScriptVersion: string;
  platform: string;
  arch: string;
  deviceId?: string | null;
  deviceName?: string | null;
  dataDir?: string | null;
  buildChannel?: string | null;
}

export type AppUpdateChannel = "beta" | "stable";

export type AppUpdateCheckResult =
  | { status: "unconfigured" }
  | { status: "up_to_date"; noReleaseInChannel: boolean }
  | {
      status: "update_available";
      latestVersion: string;
      notes: string | null;
      critical: boolean;
    }
  | {
      status: "server_unsupported";
      latestVersion: string | null;
      notes: string | null;
      critical: boolean;
      portalUrl: string;
      message: string;
    };

export type AppUpdateProgressEvent = {
  downloadedBytes: number;
  totalBytes: number | null;
} & (
  | { phase: "downloading" | "verifying" | "installing" }
  | { phase: "error"; message?: string }
);

export interface ConfigBackupExportDto {
  schemaVersion: number;
  exportedAt: number;
  rawJson: string;
  byteLength: number;
}

export interface ConfigBackupImportResultDto {
  boardsRestored: number;
  settingsRestored: number;
  environmentsRestored: number;
  warnings: string[];
}

// ============================================================================
// Drivemby Phase 4 Incremental DTOs (P4-B9)
// ============================================================================

export interface PersonDetailDto {
  id: string;
  name: string;
  overview?: string | null;
  birthDate?: string | null;
  birthPlace?: string | null;
  primaryUrl?: string | null;
  providerIds: Record<string, string>;
  capabilitySupported: boolean;
}

export interface UpcomingListDto {
  items: ItemDto[];
  totalRecordCount: number;
  capabilitySupported: boolean;
  fromCache: boolean;
}

export interface GenreDto {
  id: string;
  name: string;
  itemCount?: number | null;
}

export interface GenreListDto {
  items: GenreDto[];
  totalRecordCount: number;
}

// ============================================================================
// Phase 4 Cross-Window Tauri Event Payloads (§2.3)
// ============================================================================

export interface ServiceConfigChangedEvent {
  serviceId: string;
  serviceKind: ServiceKind;
  hasSecret: boolean;
  active?: boolean;
  rev: number;
}

export interface EnvironmentChangedEvent {
  action: "created" | "updated" | "deleted" | "activated" | "reordered" | string;
  environmentId: string;
  activeEnvironmentId?: string | null;
  rev: number;
}

export interface BoardChangedEvent {
  action:
    | "created"
    | "updated"
    | "deleted"
    | "reordered"
    | "imported"
    | "synced"
    | "detached"
    | string;
  environmentId: string;
  boardId: string;
  rev: number;
}

export interface CacheClearedEvent {
  category: CacheCategory;
  freedBytes: BytesStr;
}

export interface LibrarySourcesChangedEvent {
  kind: "catalog" | "smb" | "local_folder";
  action: "created" | "updated" | "deleted" | string;
  id: string;
}

export interface SettingsNavigateEvent {
  pane: SettingsPaneId;
}
