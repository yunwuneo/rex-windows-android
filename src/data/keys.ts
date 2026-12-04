import type { ItemsQueryParams } from "@/types/phase1";

export const qk = {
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
};
