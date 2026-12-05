import type { ItemsQueryParams } from "@/types/phase1";
import type {
  RawFilesListRequest,
  ReminderStatus,
  ServiceKind,
  SubscriptionStatus,
} from "@/types/phase4";

export const qk = {
  // Phase 1
  catalogs: () => ["catalogs"] as const,
  smbShares: () => ["smbShares"] as const,
  settings: () => ["settings"] as const,
  views: (catalogId: string) => ["views", catalogId] as const,
  items: (catalogId: string, params?: ItemsQueryParams) =>
    ["items", catalogId, params ?? {}] as const,
  item: (catalogId: string, itemId: string) =>
    ["item", catalogId, itemId] as const,
  playbackInfo: (catalogId: string, itemId: string, mediaSourceId?: string) =>
    ["playbackInfo", catalogId, itemId, mediaSourceId ?? "default"] as const,
  seasons: (catalogId: string, seriesId: string) =>
    ["seasons", catalogId, seriesId] as const,
  episodes: (catalogId: string, seriesId: string, seasonId?: string) =>
    ["episodes", catalogId, seriesId, seasonId ?? "all"] as const,
  resume: (catalogId: string) => ["resume", catalogId] as const,
  nextUp: (catalogId: string, seriesId?: string) =>
    ["nextUp", catalogId, seriesId ?? "all"] as const,
  latest: (catalogId: string, parentId?: string) =>
    ["latest", catalogId, parentId ?? "all"] as const,
  watchlist: (catalogId: string, params?: ItemsQueryParams) =>
    ["watchlist", catalogId, params ?? {}] as const,
  favorites: (catalogId: string, params?: ItemsQueryParams) =>
    ["favorites", catalogId, params ?? {}] as const,
  history: (catalogId: string, search?: string) =>
    ["history", catalogId, search ?? ""] as const,

  // Phase 4: Environments & Home Boards
  environments: () => ["environments"] as const,
  boards: (envId: string) => ["boards", envId] as const,

  // Phase 4: Drivemby Incremental Endpoints
  similar: (catalogId: string, itemId: string, limit = 20) =>
    ["similar", catalogId, itemId, limit] as const,
  personDetail: (catalogId: string, personId: string) =>
    ["personDetail", catalogId, personId] as const,
  personItems: (
    catalogId: string,
    personId: string,
    params?: ItemsQueryParams,
  ) => ["personItems", catalogId, personId, params ?? {}] as const,
  upcoming: (catalogId: string) => ["upcoming", catalogId] as const,
  genres: (catalogId: string, parentId?: string) =>
    ["genres", catalogId, parentId ?? "all"] as const,

  // Phase 4: RexScript Discover / Modules / Search
  rexscriptModules: () => ["rexscript", "modules"] as const,
  rexscriptSources: () => ["rexscript", "sources"] as const,
  rexscriptTmdb: () => ["rexscript", "tmdb"] as const,
  rexscriptList: (
    installId: string,
    moduleId: string,
    params?: Record<string, string>,
  ) => ["rexscript", "list", installId, moduleId, params ?? {}] as const,
  rexscriptSearch: (
    installId: string,
    keyword: string,
    params?: Record<string, string>,
  ) => ["rexscript", "search", installId, keyword, params ?? {}] as const,

  // Phase 4: Search History, Watch Sub-Pages, Local Folders, Raw Files
  searchHistory: (envId: string) => ["searchHistory", envId] as const,
  subscriptions: (envId: string, status?: SubscriptionStatus) =>
    ["subscriptions", envId, status ?? "all"] as const,
  reminders: (status?: ReminderStatus) =>
    ["reminders", status ?? "all"] as const,
  downloads: (envId?: string) => ["downloads", envId ?? "all"] as const,
  localFolders: () => ["localFolders"] as const,
  rawFiles: (req: RawFilesListRequest) =>
    [
      "rawFiles",
      req.rootKind,
      req.rootId,
      req.relSegments.join("/"),
      req.sortBy ?? "name",
      req.sortOrder ?? "asc",
      req.filter ?? "",
    ] as const,

  // Phase 4: Settings / Services / Cache / Feedback / About / Window State
  cacheStats: () => ["cacheStats"] as const,
  serviceConfigs: (kind?: ServiceKind) =>
    ["serviceConfigs", kind ?? "all"] as const,
  serviceConfig: (serviceId: string) => ["serviceConfig", serviceId] as const,
  feedbacks: () => ["feedbacks"] as const,
  aboutInfo: () => ["aboutInfo"] as const,
  windowState: () => ["windowState"] as const,
};
