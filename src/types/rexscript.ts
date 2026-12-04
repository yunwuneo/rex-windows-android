/**
 * Phase 3 RexScript v0.0.6 IPC DTOs matching `src-tauri/src/rexscript/*`.
 */

export interface ParamOptionDto {
  title: string;
  value: string;
}

export interface BelongToDto {
  paramName: string;
  value: string[];
}

export interface ParamItemDto {
  name: string;
  title: string;
  type:
    | "input"
    | "count"
    | "page"
    | "offset"
    | "constant"
    | "enumeration"
    | "language"
    | "timezone"
    | "folder"
    | "userId"
    | "configId";
  value?: string;
  description?: string;
  placeholders?: ParamOptionDto[];
  enumOptions?: ParamOptionDto[];
  belongTo?: BelongToDto;
  startPage?: number;
  sensitive?: boolean;
}

export interface ModuleDeclDto {
  id: string;
  title: string;
  functionName: string;
  subtitle?: string;
  type?: string;
  params?: ParamItemDto[];
  cacheDuration?: number;
  iconUrl?: string;
}

export interface WidgetMetadataDto {
  id: string;
  title: string;
  version: string;
  requiredVersion: string;
  description?: string;
  author?: string;
  site?: string;
  iconUrl?: string;
  globalParams?: ParamItemDto[];
  modules: ModuleDeclDto[];
  search?: ModuleDeclDto;
  detailCacheDuration?: number;
  hasLoadDetail?: boolean;
  hasResolveSubtitleArchive?: boolean;
}

export interface ScriptSourceDto {
  id: string;
  kind: "local" | "single_url" | "source_json" | "bundled" | string;
  normalizedUri: string;
  title?: string;
  description?: string;
  iconUrl?: string;
  lastRefreshAt?: number;
  lastError?: string;
  rev: number;
}

export interface InstalledModuleDto {
  installId: string;
  sourceId?: string;
  widgetId: string;
  title: string;
  version: string;
  requiredVersion: string;
  description?: string;
  author?: string;
  site?: string;
  iconUrl?: string;
  locationKind: "local" | "remote" | "bundled" | string;
  sourceUrl?: string;
  originalFileName?: string;
  isDisabled: boolean;
  hasPreviousVersion: boolean;
  installRev: number;
  rev: number;
  capabilities: string[];
  metadata: WidgetMetadataDto;
}

export interface ModuleParamValueDto {
  name: string;
  title: string;
  type: string;
  isSensitive: boolean;
  isSet: boolean;
  value?: string;
  defaultValue?: string;
  description?: string;
  rev: number;
}

export interface ModuleParamWriteItem {
  name: string;
  action: "keep" | "set" | "clear";
  value?: string;
}

export interface SourceEntryFailure {
  widgetId: string;
  url: string;
  code: string;
  message: string;
}

export interface SourceImportReport {
  source: ScriptSourceDto;
  installed: InstalledModuleDto[];
  failures: SourceEntryFailure[];
}

export interface TmdbConfigDto {
  apiKeyIsSet: boolean;
  proxyBaseUrl?: string;
  storageDegraded: boolean;
  rev: number;
}

export interface SetTmdbConfigRequest {
  apiKeyAction: "keep" | "set" | "clear";
  apiKey?: string;
  proxyBaseUrl?: string | null;
  expectedRev?: number;
}

export interface ScriptLogEntry {
  level: string;
  message: string;
  timestampMs: number;
}

export interface TestInvokeResultDto {
  installId: string;
  functionName: string;
  durationMs: number;
  payload: unknown;
  logs: ScriptLogEntry[];
}

export interface RexMediaItem {
  id: string;
  type: string;
  title?: string;
  description?: string;
  coverUrl?: string;
  coverRatio?: number;
  posterPath?: string;
  detailPoster?: string;
  backdropPath?: string;
  backdropPaths?: string[];
  releaseDate?: string;
  mediaType?: string;
  rating?: number;
  genreTitle?: string;
  link?: string;
  videoUrl?: string;
  season?: number;
  episode?: number;
  extra?: Record<string, unknown>;
}

export interface StreamCandidateView {
  candidateId: string;
  installId: string;
  name: string;
  description?: string;
  playerType?: string;
  hasCustomHeaders: boolean;
  subtitleCount: number;
}

export interface SubtitleCandidateView {
  candidateId: string;
  installId: string;
  id?: string;
  title?: string;
  language?: string;
  isArchiveHint: boolean;
}

export interface PlayerDanmuEpisodeView {
  episodeRef: string;
  episodeTitle: string;
  episodeNumber?: string;
}

export interface PlayerDanmuAnimeView {
  animeRef: string;
  animeTitle: string;
  animeType?: string;
  episodes?: PlayerDanmuEpisodeView[];
}

export interface DanmuCommentDto {
  p: string;
  m: string;
}

export interface DanmuCommentsResultDto {
  comments: DanmuCommentDto[];
}

export interface ModulesChangedEvent {
  action: string;
  installId?: string;
  sourceId?: string;
}

export interface TmdbChangedEvent {
  apiKeyIsSet: boolean;
  rev: number;
}
