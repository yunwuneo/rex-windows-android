import type { PlayerSnapshot } from "@/types/player";

/**
 * Branded 64-bit decimal strings matching Rust `crate::error::Ticks` & `Bytes` (B4).
 * Always serialized & deserialized as base-10 strings across IPC to avoid IEEE-754 loss.
 */
export type TicksStr = string & { readonly __brand: "ticks" };
export type BytesStr = string & { readonly __brand: "bytes" };

/** Unified Rust `AppError` payload (B5). */
export interface AppErrorPayload {
  code: string;
  message: string;
  retryable: boolean;
  details?: Record<string, unknown>;
}

/** Rust `drivemby::models::ItemType` */
export type ItemType =
  | "CollectionFolder"
  | "Movie"
  | "BoxSet"
  | "Series"
  | "Season"
  | "Episode"
  | "Video"
  | "Folder"
  | "Other";

/** Rust `drivemby::models::CatalogView` */
export interface CatalogView {
  id: string;
  kind: string;
  name: string;
  serverUrl: string;
  latestServerUrl: string;
  backupUrls: string[];
  allowHttp: boolean;
  userName: string;
  userId: string;
  serverId: string;
  deviceId: string;
  hasPassword: boolean;
  hasToken: boolean;
  authState: "ok" | "needs_login" | "password_invalid" | string;
  preferOriginalStrm: boolean;
  rev: number;
  createdAt: number;
  modifiedAt: number;
}

/** Rust `drivemby::media_client::ProbeResult` */
export interface ProbeResult {
  resolvedBaseUrl: string;
  serverId?: string | null;
  serverName?: string | null;
  version?: string | null;
}

/** Rust `drivemby::models::UserDataDto` */
export interface UserDataDto {
  key?: string | null;
  isFavorite: boolean;
  isWatchlisted: boolean;
  played: boolean;
  playbackPositionTicks: TicksStr;
  playCount: number;
  lastPlayedDate?: string | null;
  playedPercentage?: number | null;
  unplayedItemCount?: number | null;
}

/** Rust `drivemby::models::MediaStreamDto` */
export interface MediaStreamDto {
  index?: number | null;
  kind?: string | null;
  codec?: string | null;
  isExternal: boolean;
  isTextSubtitleStream: boolean;
  displayTitle?: string | null;
  language?: string | null;
  isDefault: boolean;
  bitRate?: BytesStr | null;
  width?: number | null;
  height?: number | null;
  channels?: number | null;
  channelLayout?: string | null;
  sampleRate?: number | null;
  videoRange?: string | null;
  videoRangeType?: string | null;
  profile?: string | null;
  realFrameRate?: number | null;
  colorSpace?: string | null;
  colorPrimaries?: string | null;
  bitDepth?: number | null;
}

/** Rust `drivemby::models::MediaSourceDto` */
export interface MediaSourceDto {
  id: string;
  name?: string | null;
  container?: string | null;
  size?: BytesStr | null;
  runTimeTicks?: TicksStr | null;
  protocol?: string | null;
  isSmb: boolean;
  originDrive?: string | null;
  originDirectory?: string | null;
  originFileName?: string | null;
  mediaStreams: MediaStreamDto[];
}

export interface PersonDto {
  id?: string | null;
  name: string;
  role?: string | null;
  kind?: string | null;
  primaryUrl?: string | null;
}

export interface ChapterDto {
  startPositionTicks: TicksStr;
  name?: string | null;
  markerType?: string | null;
}

/** Token-free `rex-img://localhost/...` image URLs (B8). */
export interface ItemImagesDto {
  primaryUrl?: string | null;
  backdropUrl?: string | null;
  logoUrl?: string | null;
}

/** Rust `drivemby::models::ItemDto` */
export interface ItemDto {
  id: string;
  catalogId: string;
  name: string;
  itemType: ItemType;
  isFolder: boolean;
  serverId?: string | null;
  parentId?: string | null;
  collectionType?: string | null;
  sortName?: string | null;
  overview?: string | null;
  productionYear?: number | null;
  premiereDate?: string | null;
  dateCreated?: string | null;
  runTimeTicks?: TicksStr | null;
  providerIds: Record<string, string>;
  genres: string[];
  studios: string[];
  images: ItemImagesDto;
  userData?: UserDataDto | null;
  mediaSources: MediaSourceDto[];
  seriesId?: string | null;
  seriesName?: string | null;
  seasonId?: string | null;
  seasonName?: string | null;
  parentIndexNumber?: number | null;
  indexNumber?: number | null;
  indexNumberEnd?: number | null;
  childCount?: number | null;
  communityRating?: number | null;
  people: PersonDto[];
  chapters: ChapterDto[];
}

/** Rust `drivemby::models::ItemListDto` */
export interface ItemListDto {
  items: ItemDto[];
  totalRecordCount: number;
}

/** Rust `drivemby::models::PlaybackInfoDto` */
export interface PlaybackInfoDto {
  mediaSources: MediaSourceDto[];
  playSessionId?: string | null;
  errorCode?: string | null;
}

/** Rust `drivemby::models::HistoryEntryDto` */
export interface HistoryEntryDto {
  id: string;
  itemId: string;
  name: string;
  mediaSourceId?: string | null;
  sourceName?: string | null;
  client?: string | null;
  deviceName?: string | null;
  startedAt?: string | null;
  stoppedAt?: string | null;
  playbackPositionTicks: TicksStr;
  runTimeTicks?: TicksStr | null;
  completed: boolean;
  playedPercentage?: number | null;
}

/** Rust `drivemby::models::PlaybackHistoryDto` */
export interface PlaybackHistoryDto {
  items: HistoryEntryDto[];
  totalRecordCount: number;
  nextCursor?: string | null;
}

/** Rust `drivemby::models::ItemsQueryParams` */
export interface ItemsQueryParams {
  parentId?: string;
  recursive?: boolean;
  includeItemTypes?: string[];
  searchTerm?: string;
  ids?: string[];
  anyProviderIdEquals?: string[];
  isPlayed?: boolean;
  isFavorite?: boolean;
  isWatchlisted?: boolean;
  filters?: string[];
  sortBy?: string[];
  sortOrder?: "Ascending" | "Descending";
  groupItemsIntoCollections?: boolean;
  genres?: string[];
  studios?: string[];
  startItemId?: string;
  startIndex?: number;
  limit?: number;
  seasonId?: string;
  season?: number;
  personIds?: string[];
  years?: number[];
  officialRatings?: string[];
}

/** Rust `drivemby::DrivembyProbeInput` */
export interface DrivembyProbeInput {
  serverUrl: string;
  allowHttp?: boolean;
}

/** Rust `drivemby::DrivembyLoginInput` */
export interface DrivembyLoginInput {
  catalogId?: string;
  name?: string;
  serverUrl: string;
  allowHttp?: boolean;
  email: string;
  password: string;
  preferOriginalStrm?: boolean;
}

/** Rust `drivemby::DrivembyUpdatePasswordInput` */
export interface DrivembyUpdatePasswordInput {
  catalogId: string;
  password: string;
  name?: string;
  preferOriginalStrm?: boolean;
}

/** Rust `drivemby::DrivembyUpdateCatalogMetaInput` */
export interface DrivembyUpdateCatalogMetaInput {
  catalogId: string;
  name?: string;
  preferOriginalStrm?: boolean;
}

/** Rust `drivemby::DrivembyHistoryQuery` */
export interface DrivembyHistoryQuery {
  catalogId: string;
  cursor?: string;
  startIndex?: number;
  limit?: number;
  searchTerm?: string;
  itemId?: string;
}

/** Rust `sources::SmbShareView` */
export type SmbAuthMode = "system" | "password" | "guest";

export interface SmbShareView {
  id: string;
  name: string;
  host: string;
  port: number;
  share: string;
  rootPath: string;
  authMode: SmbAuthMode | string;
  userName?: string | null;
  domain?: string | null;
  hasPassword: boolean;
  aliases: string[];
  rev: number;
  createdAt: number;
  modifiedAt: number;
}

/** Rust `sources::SmbShareUpsertInput` */
export interface SmbShareUpsertInput {
  id?: string;
  name: string;
  host: string;
  port?: number;
  share: string;
  rootPath?: string;
  authMode: SmbAuthMode;
  userName?: string;
  domain?: string;
  password?: string;
  aliases?: string[];
  expectedRev?: number;
}

/** Rust `sources::smb::SmbTestResult` */
export interface SmbTestResult {
  ok: boolean;
  message: string;
  entriesSampled: number;
}

/** Rust `player::coordinator::StartItemRequest` */
export interface StartItemRequest {
  catalogId: string;
  itemId: string;
  mediaSourceId?: string;
  startTicks?: TicksStr;
  title?: string;
}

/** Rust `player::coordinator::OpenLocalRequest` */
export interface OpenLocalRequest {
  path: string;
  title?: string;
  startTicks?: TicksStr;
}

/** Rust `player::coordinator::StartPlaybackResponse` */
export interface StartPlaybackResponse {
  sessionUuid: string;
  generation: number;
  playSessionId: string | null;
  mediaSourceId: string | null;
  transport: "http" | "smb-proxy" | "smb-direct-unc" | "local" | string;
  snapshot: PlayerSnapshot;
}

/** Rust `storage::db::SettingRecord` — full Phase 1–4 allowlist (`phase4-arch-review.md §2.1`) */
export type AllowedSettingKey =
  | "updates.channel"
  | "telemetry.enabled"
  // General · Rex PRO / Cache / Sync
  | "pro.bannerDismissed"
  | "cache.imageMaxSizeMb"
  | "cache.videoCacheMaxSizeMb"
  | "cache.autoCleanExpired"
  | "sync.enabled"
  | "sync.includeBoards"
  | "sync.includeSettings"
  | "sync.includeWatchState"
  | "sync.lastBackupAt"
  // Playback Experience · Playback
  | "player.defaultVolume"
  | "player.hwdec"
  | "player.autoSkipIntro"
  | "player.autoSkipCredits"
  | "player.smbDirectUncFallback"
  | "player.showStartupSpecHud"
  | "player.startupLoadingAnimation"
  | "player.showRemainingTime"
  | "player.alwaysPlayFromStart"
  | "player.demuxerCacheMb"
  | "player.preloadDetail"
  | "player.preloadNextEpisode"
  | "player.exactSeek"
  | "player.timelinePreview"
  | "player.skipIntroMode"
  | "player.skipCreditsMode"
  | "player.skipClipsMode"
  | "player.skipAutoNotice"
  | "player.skipKeepManualAfterCancel"
  | "player.skipSourcesOrder"
  | "player.skipSourcesEnabled"
  // Playback Experience · Picture & Sound
  | "video.aspectMode"
  | "video.hdrMode"
  | "video.sdrToHdr"
  | "video.dynamicToneMapping"
  | "video.enhancement"
  | "audio.engine"
  | "audio.spatialAudio"
  | "audio.preferredLang"
  | "subtitle.preferredLang"
  | "subtitle.secondaryLang"
  | "subtitle.fontSize"
  | "subtitle.color"
  | "subtitle.strokeWidth"
  | "subtitle.bgOpacity"
  | "subtitle.positionY"
  | "subtitle.imageScale"
  | "subtitle.useEmbeddedStyle"
  | "subtitle.hdrSubtitlePeakNits"
  // Playback Experience · Controls
  | "controls.seekBackwardSecs"
  | "controls.seekForwardSecs"
  | "controls.doubleClickFullscreen"
  | "controls.defaultRate"
  | "controls.longPressRate"
  | "controls.shortcuts"
  // Playback Experience · AI Subtitles
  | "aiSubtitle.asrModel"
  | "aiSubtitle.sourceLang"
  | "aiSubtitle.targetLang"
  | "aiSubtitle.translateMode"
  | "aiSubtitle.displayMode"
  | "aiSubtitle.bilingualRules"
  // Playback Experience · Danmu
  | "danmu.enabled"
  | "danmu.opacity"
  | "danmu.maxLines"
  | "danmu.lineSpacing"
  | "danmu.allowTop"
  | "danmu.allowBottom"
  | "danmu.allowScroll"
  | "danmu.convertFixedToScroll"
  | "danmu.keywordFilters"
  // App Preferences · Aggregated Data & Library
  | "library.defaultCatalogId"
  | "data.metadataLang"
  | "data.posterLang"
  | "data.logoLang"
  | "data.primarySource"
  | "data.aggregationPriority"
  | "data.sourceSortOrder"
  | "data.useServerThumbnails"
  // App Preferences · Interface
  | "appearance.theme"
  | "appearance.language"
  | "interface.restoreLastTab"
  | "interface.reducedMotion"
  | "interface.reducedTransparency"
  | "interface.heroArtworkMode"
  | "interface.trailerAutoplay"
  | "interface.iconPack"
  | "interface.showResourceBadges"
  | "interface.lockHomeBoard"
  | "interface.sidebarShowSubscription"
  | "interface.sidebarShowDownload"
  | "interface.activeEnvironmentId"
  // Services · Reminders & Reverse Proxy
  | "reminders.enabled"
  | "reminders.defaultTime"
  | "reminders.notifyOnAirDate"
  | "reminders.notifyOnLibraryArrival"
  | "reminders.advanceMinutes"
  | "proxy.enabled"
  // App · Onboarding
  | "onboarding.completed"
  | "onboarding.lastShownVersion";

export interface SettingRecord {
  key: AllowedSettingKey | string;
  value: unknown;
  rev: number;
  modifiedAt: number;
}

export interface SetSettingRequest {
  key: AllowedSettingKey;
  value: unknown;
  expectedRev?: number;
}

/** Tauri Event payloads */
export interface SettingChangedEvent {
  key: string;
  value: unknown;
  rev: number;
  sourceWindow?: string;
}

export interface AuthStateEvent {
  catalogId: string;
  state: "ok" | "needs_login" | "password_invalid" | string;
}

export interface SessionEndedEvent {
  catalogId?: string | null;
  itemId?: string | null;
  sessionUuid: string;
  positionTicks: TicksStr;
  runtimeTicks?: TicksStr | null;
  completed: boolean;
  reason: string;
}

export interface UserDataChangedEvent {
  catalogId: string;
  itemId: string;
  userData?: UserDataDto | null;
}

export type CloudDriveKind = "baiduyun" | "guangyapan" | "pan115" | "smb" | "unknown";

export interface SmbBindPrefill {
  host: string;
  port?: number;
  share: string;
  rootPath?: string;
  smbUrl?: string;
  suggestedRootPath?: string;
}
