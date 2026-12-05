import type { BytesStr, SetSettingRequest, TicksStr } from "@/types/phase1";
import type { DanmuCommentDto } from "@/types/rexscript";

export type PlayerPhase =
  | "idle"
  | "loading"
  | "buffering"
  | "playing"
  | "paused"
  | "ended"
  | "error";

export interface MediaSpec {
  resolutionLabel: string | null;
  width: number | null;
  height: number | null;
  dynamicRange: string | null;
  dolbyVisionProfile: string | null;
  videoCodec: string | null;
  bitDepth: number | null;
  fps: number | null;
  bitrateKbps: number | null;
  audioCodec: string | null;
  audioChannels: string | null;
  isAtmos: boolean;
  hwdec: string | null;
  container: string | null;
  pixelFormat: string | null;
  colorPrimaries: string | null;
  colorTransfer: string | null;
  targetTransfer: string | null;
  hdrOutputActive: boolean;
  toneMappingActive: string | null;
  audioSampleRate: number | null;
  audioChannelLayout: string | null;
  audioBitrateKbps: number | null;
}

export interface SeekableRange {
  start: number;
  end: number;
}

export interface ChapterInfo {
  id: string;
  title: string;
  start: number;
  end: number | null;
}

export interface SegmentInfo {
  id: string;
  kind: string;
  start: number;
  end: number;
  source: string;
}

export interface TrackInfo {
  id: number;
  kind: string;
  title: string | null;
  lang: string | null;
  codec: string | null;
  channels: string | null;
  isDefault: boolean;
  isExternal: boolean;
  isForced: boolean;
  isImage: boolean;
  sampleRate: number | null;
}

export interface SelectedTracks {
  videoId: number | null;
  audioId: number | null;
  primarySubtitleId: number | null;
  secondarySubtitleId: number | null;
}

export interface SubtitleAttachment {
  trackId: number;
  snapshot: PlayerSnapshot;
}

export interface PlayerSnapshot {
  generation: number;
  mediaId: string | null;
  title: string | null;
  sourceUrl: string | null;
  phase: PlayerPhase;
  position: number;
  duration: number;
  cacheDuration: number;
  paused: boolean;
  volume: number;
  muted: boolean;
  fullscreen: boolean;
  pausedForCache: boolean;
  voConfigured: boolean;
  hudShown: boolean;
  currentVo: string | null;
  hwdecCurrent: string | null;
  seekableRanges: SeekableRange[];
  chapters: ChapterInfo[];
  segments: SegmentInfo[];
  tracks: TrackInfo[];
  selectedTracks: SelectedTracks;
  rate: number;
  mediaSpec: MediaSpec | null;
  error: string | null;
  loadReason: LoadReason;
  suppressStartupFeedback: boolean;
  audioDelaySec: number;
  subDelaySec: number;
  aspectMode: AspectMode;
  hdrMode: HdrMode;
  sdrToHdr: boolean;
  toneMapping: string;
  videoEnhancement: VideoEnhancement;
  activeVideoEnhancement: VideoEnhancement;
  rejectedVideoEnhancement: VideoEnhancement | null;
  cacheSpeedKbps: number | null;
  demuxerCacheBytes: BytesStr | null;
  capabilities: PlayerCapabilities;
  subtitleConflict: SubtitleConflictInfo | null;
}

export interface WindowStatePayload {
  fullscreen: boolean;
  fullscreenPhase: string | null;
  minimized: boolean;
  topmost: boolean;
  dpi: number;
  liveResizing: boolean;
}

export type PlayerEvent =
  | {
      kind: "tick";
      gen: number;
      seq: number;
      position: number;
      duration: number;
      paused: boolean;
      pausedForCache: boolean;
      cacheDuration: number;
      cacheSpeedKbps: number | null;
    }
  | {
      kind: "snapshot";
      gen: number;
      seq: number;
      snapshot: PlayerSnapshot;
    }
  | ({
      kind: "windowState";
    } & WindowStatePayload);

export const INITIAL_WINDOW_STATE: WindowStatePayload = {
  fullscreen: false,
  fullscreenPhase: null,
  minimized: false,
  topmost: false,
  dpi: 96,
  liveResizing: false,
};

export const INITIAL_PLAYER_SNAPSHOT: PlayerSnapshot = {
  generation: 0,
  mediaId: null,
  title: null,
  sourceUrl: null,
  phase: "idle",
  position: 0,
  duration: 0,
  cacheDuration: 0,
  paused: true,
  volume: 80,
  muted: false,
  fullscreen: false,
  pausedForCache: false,
  voConfigured: false,
  hudShown: false,
  currentVo: null,
  hwdecCurrent: null,
  seekableRanges: [],
  chapters: [],
  segments: [],
  tracks: [],
  selectedTracks: {
    videoId: null,
    audioId: null,
    primarySubtitleId: null,
    secondarySubtitleId: null,
  },
  rate: 1.0,
  mediaSpec: null,
  error: null,
  loadReason: "initial",
  suppressStartupFeedback: false,
  audioDelaySec: 0,
  subDelaySec: 0,
  aspectMode: "fit",
  hdrMode: "auto",
  sdrToHdr: false,
  toneMapping: "auto",
  videoEnhancement: "off",
  activeVideoEnhancement: "off",
  rejectedVideoEnhancement: null,
  cacheSpeedKbps: null,
  demuxerCacheBytes: null,
  capabilities: {
    supportsGpuShaders: false,
    supportsHdrHint: false,
    hdrOutputActive: false,
    supportsInverseToneMapping: false,
    supportsSecondarySub: false,
    audioExclusiveActive: false,
    currentAo: null,
    availableEnhancements: [],
  },
  subtitleConflict: null,
};

export type AspectMode = "fit" | "fill" | "stretch" | "original";
export type HdrMode = "auto" | "force_hdr" | "sdr_tonemap";
export type VideoEnhancement = "off" | "cas" | "anime4k_fast" | "anime4k_hq";
export type LoadReason = "initial" | "episodeSwitch" | "sourceSwitch" | "relink";
export type TrackSelection = number | "off" | "unchanged";
export interface TrackSelectionPatch {
  audioId?: TrackSelection;
  primarySubtitleId?: TrackSelection;
  secondarySubtitleId?: TrackSelection;
}
export interface PlayerCapabilities {
  supportsGpuShaders: boolean;
  supportsHdrHint: boolean;
  hdrOutputActive: boolean;
  supportsInverseToneMapping: boolean;
  supportsSecondarySub: boolean;
  audioExclusiveActive: boolean;
  currentAo: string | null;
  availableEnhancements: VideoEnhancement[];
}
export interface SubtitleConflictInfo {
  kind: string;
  primaryTrackId: number;
  secondaryTrackId: number;
  primaryCodec: string | null;
  secondaryCodec: string | null;
}
export interface SubtitleStylePatch {
  fontSize?: number;
  color?: string;
  strokeWidth?: number;
  bgOpacity?: number;
  positionY?: number;
  imageScale?: number;
  useEmbeddedStyle?: boolean;
  hdrSubtitlePeakNits?: number;
}
export interface VideoTuningPatch {
  aspectMode?: AspectMode;
  hdrMode?: HdrMode;
  sdrToHdr?: boolean;
  toneMapping?: string;
  enhancement?: VideoEnhancement;
}
export interface ScreenshotResultDto {
  fileName: string;
  folderLabel: string;
  width: number | null;
  height: number | null;
  positionSec: number;
}
export interface LocalDanmuImportResultDto {
  fileName: string;
  format: string;
  totalCount: number;
  truncated: boolean;
  generation: number;
  comments: DanmuCommentDto[];
}
export interface PlayerMediaSourceItem {
  id: string;
  name: string;
  container: string | null;
  size: BytesStr | null;
  bitrateKbps: number | null;
  resolutionLabel: string | null;
  videoCodec: string | null;
  audioCodec: string | null;
  dynamicRange: string | null;
  isSmb: boolean;
  originDrive: string | null;
  originFileName: string | null;
  status: string;
}
export interface PlayerServerLineItem {
  index: number;
  label: string;
  isActive: boolean;
  isPrimary: boolean;
}
export interface PlayerSeasonSummary {
  id: string;
  name: string;
  seasonNumber: number;
  episodeCount: number | null;
}
export interface PlayerEpisodeSummary {
  itemId: string;
  name: string;
  seasonNumber: number | null;
  episodeNumber: number | null;
  overview: string | null;
  runtimeTicks: TicksStr | null;
  positionTicks: TicksStr;
  played: boolean;
  playedPercentage: number | null;
  thumbUrl: string | null;
}
export interface TrickplaySpecDto {
  width: number;
  height: number;
  tileWidth: number;
  tileHeight: number;
  thumbnailCount: number;
  intervalMs: number;
  tileUrlTemplate: string;
}
export interface ChapterThumbDto {
  index: number;
  startSec: number;
  title: string;
  imageUrl: string;
}
export interface ThumbnailCapabilityDto {
  mode: "trickplay" | "chapters" | "none";
  trickplay: TrickplaySpecDto | null;
  chapterThumbs: ChapterThumbDto[];
}
export interface PlayerSessionContextDto {
  generation: number;
  sourceKind: string;
  mediaKey: string;
  catalogId: string | null;
  itemId: string | null;
  itemType: string | null;
  title: string;
  subtitleLabel: string | null;
  seriesId: string | null;
  seriesName: string | null;
  seasonId: string | null;
  seasonNumber: number | null;
  episodeNumber: number | null;
  tmdbId: string | null;
  imdbId: string | null;
  premiereDate: string | null;
  posterUrl: string | null;
  currentMediaSourceId: string | null;
  currentTransport: string;
  mediaSources: PlayerMediaSourceItem[];
  serverLines: PlayerServerLineItem[];
  seasons: PlayerSeasonSummary[];
  currentSeasonId: string | null;
  episodes: PlayerEpisodeSummary[];
  previousEpisode: PlayerEpisodeSummary | null;
  nextEpisode: PlayerEpisodeSummary | null;
  thumbnails: ThumbnailCapabilityDto;
}
export interface SourceFallbackEvent {
  failedSourceId: string;
  restoredSourceId: string | null;
  reason: string;
}
export const SKIP_KINDS = ["intro", "credits", "recap", "preview", "clips", "custom"] as const;
export type SkipSegmentKind = typeof SKIP_KINDS[number];
export type SkipMode = "off" | "manual" | "auto";
export type SkipNotice = "before" | "after" | "none";
export interface ManualSkipSegmentDto {
  id: string;
  kind: SkipSegmentKind;
  anchor: "absolute" | "fromEnd";
  startSec: number;
  endSec: number;
  scope: "episode" | "season";
  title: string | null;
}
export type ManualSkipInput = Omit<ManualSkipSegmentDto, "id" | "title"> & { id?: string; title?: string | null };
export interface SkipSessionStateDto {
  segments: SegmentInfo[];
  manualRecords: ManualSkipSegmentDto[];
}
export interface PlayerMediaModuleView {
  installId: string;
  widgetId: string;
  title: string;
  version: string;
}

export const PLAYER_WRITABLE_SETTING_KEYS = [
  "player.showRemainingTime", "player.skipIntroMode", "player.skipCreditsMode",
  "player.skipClipsMode", "player.skipAutoNotice", "player.skipKeepManualAfterCancel",
  "player.skipSourcesOrder", "player.skipSourcesEnabled", "video.aspectMode", "video.hdrMode",
  "video.sdrToHdr", "video.dynamicToneMapping", "video.enhancement", "audio.preferredLang",
  "subtitle.preferredLang", "subtitle.secondaryLang", "subtitle.fontSize", "subtitle.color",
  "subtitle.strokeWidth", "subtitle.bgOpacity", "subtitle.positionY", "subtitle.imageScale",
  "subtitle.useEmbeddedStyle", "subtitle.hdrSubtitlePeakNits", "controls.defaultRate",
  "danmu.enabled", "danmu.opacity", "danmu.maxLines", "danmu.lineSpacing", "danmu.allowTop",
  "danmu.allowBottom", "danmu.allowScroll", "danmu.convertFixedToScroll", "danmu.keywordFilters",
] as const;
export type PlayerWritableSettingKey = typeof PLAYER_WRITABLE_SETTING_KEYS[number];
export type PlayerPreferenceRequest = Omit<SetSettingRequest, "key"> & { key: PlayerWritableSettingKey };
