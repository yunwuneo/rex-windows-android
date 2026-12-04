export type PlayerPhase =
  | "idle"
  | "loading"
  | "buffering"
  | "playing"
  | "paused"
  | "ended"
  | "error";

export interface MediaSpec {
  resolutionLabel?: string | null;
  width?: number | null;
  height?: number | null;
  dynamicRange?: string | null;
  dolbyVisionProfile?: string | null;
  videoCodec?: string | null;
  bitDepth?: number | null;
  fps?: number | null;
  bitrateKbps?: number | null;
  audioCodec?: string | null;
  audioChannels?: string | null;
  isAtmos: boolean;
  hwdec?: string | null;
}

export interface SeekableRange {
  start: number;
  end: number;
}

export interface ChapterInfo {
  id: string;
  title: string;
  start: number;
  end?: number | null;
}

export interface SegmentInfo {
  id: string;
  kind: "intro" | "outro" | "recap" | "preview" | "intermission";
  start: number;
  end: number;
  source: string;
}

export interface TrackInfo {
  id: number;
  kind: "video" | "audio" | "subtitle";
  title?: string | null;
  lang?: string | null;
  codec?: string | null;
  channels?: string | null;
  isDefault: boolean;
  isExternal: boolean;
}

export interface SelectedTracks {
  videoId?: number | null;
  audioId?: number | null;
  primarySubtitleId?: number | null;
  secondarySubtitleId?: number | null;
}

export interface PlayerSnapshot {
  generation: number;
  mediaId?: string | null;
  title?: string | null;
  sourceUrl?: string | null;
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
  currentVo?: string | null;
  hwdecCurrent?: string | null;
  seekableRanges: SeekableRange[];
  chapters: ChapterInfo[];
  segments: SegmentInfo[];
  tracks: TrackInfo[];
  selectedTracks: SelectedTracks;
  rate: number;
  mediaSpec?: MediaSpec | null;
  error?: string | null;
}

export interface WindowStatePayload {
  fullscreen: boolean;
  fullscreenPhase?: string | null;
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
};
