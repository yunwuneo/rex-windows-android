import type { CatalogView, ItemDto } from "@/types/phase1";
import type { MediaSpec } from "@/types/player";
import type { BoardSectionConfig, EnvironmentDto, HomeBoardDto, SubscriptionDto } from "@/types/phase4";
import type { InstalledModuleDto } from "@/types/rexscript";

export const catalog: CatalogView = {
  id: "library", kind: "drivemby", name: "Film library",
  serverUrl: "https://example.com", latestServerUrl: "https://example.com",
  backupUrls: [], allowHttp: false, userName: "Viewer", userId: "viewer",
  serverId: "server", deviceId: "device", hasPassword: false, hasToken: true,
  authState: "ok", preferOriginalStrm: false, rev: 1, createdAt: 1, modifiedAt: 1,
};

export function movie(name = "Midnight Screening", overrides: Partial<ItemDto> = {}): ItemDto {
  return {
    id: "film", catalogId: catalog.id, name, itemType: "Movie", isFolder: false,
    providerIds: {}, genres: ["Drama"], studios: [], people: [], chapters: [],
    mediaSources: [], images: { primaryUrl: "rex-img://localhost/library/film/Primary/0" },
    ...overrides,
  };
}

export const environment: EnvironmentDto = {
  id: "env-default", name: "Cinema", avatarId: "avatar-1", activeBoardId: "board",
  sidebarConfig: {}, lastRouteJson: '{"name":"home"}',
  sortOrder: 0, rev: 1, createdAt: 1, modifiedAt: 1,
};

export const section: BoardSectionConfig = {
  sectionId: "featured", title: "Featured films", style: "list", visible: true,
  source: { kind: "drivemby", catalogId: catalog.id, preset: "movies" },
};

export const board: HomeBoardDto = {
  id: "board", environmentId: environment.id, name: "Cinema Home",
  sourceType: "custom", locked: false, schemaVersion: 1, sections: [section],
  sortOrder: 0, rev: 1, createdAt: 1, modifiedAt: 1,
};

export const subscription: SubscriptionDto = {
  id: "subscription", environmentId: environment.id, sourceKind: "tmdb",
  externalId: "123", mediaType: "tv", title: "New episodes", status: "watching",
  nextSeason: 2, nextEpisode: 4, notifyEnabled: true, metadata: {},
  rev: 1, createdAt: 1, modifiedAt: 1,
};

export function itemList(...items: ItemDto[]) {
  return { items, totalRecordCount: items.length };
}

export const installedModule: InstalledModuleDto = {
  installId: "tmdb-install", widgetId: "rex.tmdb", title: "Cinema database",
  version: "1.0.0", requiredVersion: "0.0.6", locationKind: "bundled",
  isDisabled: false, hasPreviousVersion: false, installRev: 1, rev: 1,
  capabilities: ["list", "search"],
  metadata: {
    id: "rex.tmdb", title: "Cinema database", version: "1.0.0", requiredVersion: "0.0.6",
    modules: [{ id: "trending", title: "Trending cinema", functionName: "loadTrending" }],
  },
};
export function mediaSpec(patch: Partial<MediaSpec> = {}): MediaSpec {
  return {
    resolutionLabel: null, width: null, height: null, dynamicRange: null, dolbyVisionProfile: null,
    videoCodec: null, bitDepth: null, fps: null, bitrateKbps: null, audioCodec: null, audioChannels: null,
    isAtmos: false, hwdec: null, container: null, pixelFormat: null, colorPrimaries: null, colorTransfer: null,
    targetTransfer: null, hdrOutputActive: false, toneMappingActive: null, audioSampleRate: null,
    audioChannelLayout: null, audioBitrateKbps: null, ...patch,
  };
}
