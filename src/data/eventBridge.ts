import { useEffect, useRef } from "react";
import { queryClient } from "@/data/queryClient";
import { qk } from "@/data/keys";
import { computeProgressPercent } from "@/lib/format";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import {
  appGetAboutInfo,
  boardList,
  environmentList,
  isTauriRuntime,
  listenBoardChanged,
  listenCacheCleared,
  listenDrivembyAuthState,
  listenEnvironmentChanged,
  listenLibrarySourcesChanged,
  listenLibraryUserDataChanged,
  listenPlaybackSessionEnded,
  listenPlayerRetryRequested,
  listenRexScriptModulesChanged,
  listenRexScriptTmdbChanged,
  listenServiceConfigChanged,
  listenSettingsChanged,
  playbackStartItem,
  settingsGetAll,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { useNavStore } from "@/stores/navStore";
import { useToastStore } from "@/stores/toastStore";
import type { AboutInfoDto } from "@/types/phase4";
import type {
  CatalogView,
  ItemDto,
  ItemListDto,
  TicksStr,
  UserDataDto,
} from "@/types/phase1";

interface InfiniteItemListData {
  pages: ItemListDto[];
  pageParams: unknown[];
}

function patchItemUserData(
  item: ItemDto,
  itemId: string,
  patcher: (prev: UserDataDto) => UserDataDto,
): ItemDto {
  if (item.id !== itemId) return item;
  const base: UserDataDto = item.userData ?? {
    isFavorite: false,
    isWatchlisted: false,
    played: false,
    playbackPositionTicks: "0" as TicksStr,
    playCount: 0,
  };
  return {
    ...item,
    userData: patcher(base),
  };
}

/**
 * Step 1 of two-phase flicker-free refresh:
 * Patch all cached query entries containing `itemId` in place so progress bars
 * animate smoothly (400ms transition) with zero skeletons and zero scroll reset.
 */
export function patchCachedItemUserData(
  catalogId: string,
  itemId: string,
  patcher: (prev: UserDataDto, item: ItemDto) => UserDataDto,
): void {
  const cache = queryClient.getQueryCache();
  for (const query of cache.getAll()) {
    const key = query.queryKey;
    if (!Array.isArray(key) || key[1] !== catalogId) continue;

    const data = query.state.data;
    if (!data) continue;

    // Single ItemDto (`["item", cid, itemId]`)
    if (key[0] === "item" && key[2] === itemId) {
      const item = data as ItemDto;
      queryClient.setQueryData(
        key,
        patchItemUserData(item, itemId, (prev) => patcher(prev, item)),
      );
      continue;
    }

    // ItemDto[] (`["latest", cid, ...]`)
    if (Array.isArray(data) && data.length > 0 && "id" in data[0]) {
      const list = data as ItemDto[];
      if (list.some((it) => it.id === itemId)) {
        queryClient.setQueryData(
          key,
          list.map((it) =>
            patchItemUserData(it, itemId, (prev) => patcher(prev, it)),
          ),
        );
      }
      continue;
    }

    // ItemListDto (`resume`, `nextUp`, `episodes`, `watchlist`, `favorites`)
    if (
      typeof data === "object" &&
      "items" in data &&
      Array.isArray((data as ItemListDto).items)
    ) {
      const listDto = data as ItemListDto;
      if (listDto.items.some((it) => it.id === itemId)) {
        queryClient.setQueryData<ItemListDto>(key, {
          ...listDto,
          items: listDto.items.map((it) =>
            patchItemUserData(it, itemId, (prev) => patcher(prev, it)),
          ),
        });
      }
      continue;
    }

    // InfiniteData<ItemListDto> (`items` infinite query)
    if (
      typeof data === "object" &&
      "pages" in data &&
      Array.isArray((data as InfiniteItemListData).pages)
    ) {
      const inf = data as InfiniteItemListData;
      const hasHit = inf.pages.some((p) =>
        p.items.some((it) => it.id === itemId),
      );
      if (hasHit) {
        queryClient.setQueryData<InfiniteItemListData>(key, {
          ...inf,
          pages: inf.pages.map((p) => ({
            ...p,
            items: p.items.map((it) =>
              patchItemUserData(it, itemId, (prev) => patcher(prev, it)),
            ),
          })),
        });
      }
    }
  }
}

/**
 * Subscribe to all Rust Phase 1–4 cross-window events and hydrate authoritative
 * SQLite state on startup with strict monotonic `rev` anti-loop guards (P4-B10).
 */
export function usePhase1EventBridge(windowKind: "main" | "settings" | "player") {
  const dirtyCatalogsRef = useRef<Set<string>>(new Set());
  const debounceTimerRef = useRef<number | null>(null);
  const lastFocusRefreshRef = useRef<number>(Date.now());

  useEffect(() => {
    const hydrateSettings = useAppStore.getState().hydrateSettings;
    const applySettingEvent = useAppStore.getState().applySettingEvent;
    const setActivePlayback = useAppStore.getState().setActivePlayback;
    const setSidebarCollapsed = useAppStore.getState().setSidebarCollapsed;

    let cancelled = false;
    let receivedServiceState = false;

    const hydrateEnvsAndActiveBoards = async () => {
      if (windowKind !== "main" || !isTauriRuntime()) return;
      try {
        const envs = await environmentList();
        if (cancelled || envs.length === 0) return;

        const settingsMap = useAppStore.getState().settingsMap;
        const activeFromSettings =
          typeof settingsMap["interface.activeEnvironmentId"]?.value === "string"
            ? (settingsMap["interface.activeEnvironmentId"].value as string)
            : undefined;
        useEnvironmentStore
          .getState()
          .hydrateEnvironments(envs, activeFromSettings);

        const activeEnv = useEnvironmentStore.getState().getActiveEnvironment();
        if (typeof activeEnv.sidebarConfig?.collapsed === "boolean") {
          setSidebarCollapsed(activeEnv.sidebarConfig.collapsed);
        }

        if (windowKind === "main") {
          const restoreLastTab =
            settingsMap["interface.restoreLastTab"]?.value !== false;
          useNavStore.getState().switchEnvironment(activeEnv.id, {
            lastRouteJson: activeEnv.lastRouteJson,
            restoreLastTab,
          });
        }

        const boards = await boardList(activeEnv.id).catch(() => []);
        if (!cancelled) {
          useEnvironmentStore.getState().hydrateBoards(activeEnv.id, boards);
        }
      } catch {
        // Backend may still be initializing or running Phase 3 subset
      }
    };

    // Hydrate Rust app_settings & environments as single source of truth on startup
    if (isTauriRuntime()) {
      if (windowKind === "main") {
        void appGetAboutInfo().then((info) => {
          if (cancelled || receivedServiceState) return;
          useEnvironmentStore.getState().setSidebarVisibilityHints({
            selfHostedSubConfigured: Boolean(info.selfHostedSubActive),
          });
        }).catch(() => {});
      }
      if (windowKind !== "settings") void settingsGetAll()
        .then((records) => {
          if (cancelled) return;
          hydrateSettings(records);
          return hydrateEnvsAndActiveBoards();
        })
        .catch(() => {
          void hydrateEnvsAndActiveBoards();
        });
    }

    const flushSilentRefresh = (catalogIds: string[]) => {
      for (const cid of catalogIds) {
        void queryClient.invalidateQueries({
          queryKey: ["resume", cid],
          refetchType: "active",
        });
        void queryClient.invalidateQueries({
          queryKey: ["nextUp", cid],
          refetchType: "active",
        });
        void queryClient.invalidateQueries({
          queryKey: ["item", cid],
          refetchType: "active",
        });
        void queryClient.invalidateQueries({
          queryKey: ["episodes", cid],
          refetchType: "active",
        });
        void queryClient.invalidateQueries({
          queryKey: ["watchlist", cid],
          refetchType: "active",
        });
        void queryClient.invalidateQueries({
          queryKey: ["favorites", cid],
          refetchType: "active",
        });
        void queryClient.invalidateQueries({
          queryKey: ["history", cid],
          refetchType: "active",
        });
      }
    };

    const scheduleBackgroundRefresh = (catalogId: string) => {
      if (document.visibilityState === "hidden") {
        dirtyCatalogsRef.current.add(catalogId);
        return;
      }
      dirtyCatalogsRef.current.add(catalogId);
      if (debounceTimerRef.current !== null) {
        window.clearTimeout(debounceTimerRef.current);
      }
      debounceTimerRef.current = window.setTimeout(() => {
        const list = Array.from(dirtyCatalogsRef.current);
        dirtyCatalogsRef.current.clear();
        debounceTimerRef.current = null;
        flushSilentRefresh(list);
      }, 800);
    };

    const onFocusOrVisible = () => {
      if (document.visibilityState === "hidden") return;
      if (dirtyCatalogsRef.current.size > 0) {
        const list = Array.from(dirtyCatalogsRef.current);
        dirtyCatalogsRef.current.clear();
        flushSilentRefresh(list);
        lastFocusRefreshRef.current = Date.now();
        return;
      }
      if (
        windowKind === "main" &&
        Date.now() - lastFocusRefreshRef.current > 30_000
      ) {
        lastFocusRefreshRef.current = Date.now();
        const catalogs =
          queryClient.getQueryData<CatalogView[]>(qk.catalogs()) ?? [];
        for (const c of catalogs) {
          void queryClient.invalidateQueries({
            queryKey: ["resume", c.id],
            refetchType: "active",
          });
          void queryClient.invalidateQueries({
            queryKey: ["nextUp", c.id],
            refetchType: "active",
          });
        }
      }
    };

    window.addEventListener("focus", onFocusOrVisible);
    document.addEventListener("visibilitychange", onFocusOrVisible);

    const unlisteners: Array<() => void> = [];

    const register = async (factory: () => Promise<() => void>) => {
      const fn = await factory();
      if (cancelled) {
        fn();
        return false;
      }
      unlisteners.push(fn);
      return true;
    };

    const attach = async () => {
      // 1. settings://changed (all windows; monotonic rev guard inside applySettingEvent)
      if (
        !(await register(() =>
          listenSettingsChanged((ev) => {
            applySettingEvent(ev.key, ev.value, ev.rev);
          }),
        ))
      ) {
        return;
      }

      if (windowKind === "main" || windowKind === "settings") {
        // 2. drivemby://auth-state
        if (
          !(await register(() =>
            listenDrivembyAuthState((ev) => {
              queryClient.setQueryData<CatalogView[]>(qk.catalogs(), (prev) =>
                prev?.map((c) =>
                  c.id === ev.catalogId ? { ...c, authState: ev.state } : c,
                ),
              );
              void queryClient.invalidateQueries({
                queryKey: qk.catalogs(),
                refetchType: "active",
              });
            }),
          ))
        ) {
          return;
        }

        // 3. service-config://changed
        if (
          !(await register(() =>
            listenServiceConfigChanged((ev) => {
              if (ev.serviceKind === "self_hosted_sub") {
                receivedServiceState = true;
                useEnvironmentStore
                  .getState()
                  .setSidebarVisibilityHints({
                    selfHostedSubConfigured: ev.active ?? ev.hasSecret,
                  });
              }
              void queryClient.invalidateQueries({
                queryKey: ["serviceConfigs"],
                refetchType: "active",
              });
              void queryClient.invalidateQueries({
                queryKey: qk.serviceConfig(ev.serviceId),
                refetchType: "active",
              });
            }),
          ))
        ) {
          return;
        }

        // 4. environment://changed (monotonic rev guard)
        if (
          !(await register(() =>
            listenEnvironmentChanged((ev) => {
              const store = useEnvironmentStore.getState();
              const localRev = store.envRevs[ev.environmentId] ?? 0;
              if (ev.action === "updated" && ev.rev <= localRev) {
                return;
              }
              if (windowKind === "main") void environmentList()
                .then((list) => {
                  if (!cancelled && list.length > 0) {
                    const store = useEnvironmentStore.getState();
                    store.hydrateEnvironments(list, ev.activeEnvironmentId);
                    const collapsed = store.getActiveEnvironment().sidebarConfig?.collapsed;
                    if (typeof collapsed === "boolean") setSidebarCollapsed(collapsed);
                  }
                })
                .catch(() => {});
              void queryClient.invalidateQueries({
                queryKey: qk.environments(),
                refetchType: "active",
              });
            }),
          ))
        ) {
          return;
        }

        // 5. board://changed (monotonic rev guard)
        if (
          !(await register(() =>
            listenBoardChanged((ev) => {
              const store = useEnvironmentStore.getState();
              const localRev = store.boardRevs[ev.boardId] ?? 0;
              if (ev.action === "updated" && ev.rev <= localRev) {
                return;
              }
              if (windowKind === "main") void boardList(ev.environmentId)
                .then((boards) => {
                  if (!cancelled && windowKind === "main") {
                    useEnvironmentStore
                      .getState()
                      .hydrateBoards(ev.environmentId, boards);
                  }
                })
                .catch(() => {});
              void queryClient.invalidateQueries({
                queryKey: qk.boards(ev.environmentId),
                refetchType: "active",
              });
            }),
          ))
        ) {
          return;
        }

        // 6. rexscript://modules-changed & rexscript://tmdb-changed
        if (
          !(await register(() =>
            listenRexScriptModulesChanged(() => {
              void queryClient.invalidateQueries({
                queryKey: ["rexscript"],
                refetchType: "active",
              });
            }),
          ))
        ) {
          return;
        }

        if (
          !(await register(() =>
            listenRexScriptTmdbChanged((ev) => {
              queryClient.setQueryData<AboutInfoDto>(qk.aboutInfo(), (info) =>
                info ? { ...info, tmdbKeyConfigured: ev.apiKeyIsSet } : info,
              );
              void queryClient.invalidateQueries({ queryKey: qk.aboutInfo() });
              void queryClient.invalidateQueries({
                queryKey: qk.rexscriptTmdb(),
                refetchType: "active",
              });
            }),
          ))
        ) {
          return;
        }

        // 7. cache://cleared
        if (
          !(await register(() =>
            listenCacheCleared((ev) => {
              void queryClient.invalidateQueries({
                queryKey: qk.cacheStats(),
                refetchType: "active",
              });
              if (
                ev.category === "scriptResults" ||
                ev.category === "scriptSharedCache" ||
                ev.category === "allSafe"
              ) {
                void queryClient.invalidateQueries({
                  queryKey: ["rexscript", "list"],
                  refetchType: "active",
                });
                void queryClient.invalidateQueries({
                  queryKey: ["rexscript", "search"],
                  refetchType: "active",
                });
              }
              if (
                ev.category === "mediaMetadata" ||
                ev.category === "allSafe"
              ) {
                void queryClient.invalidateQueries({
                  queryKey: ["similar"],
                  refetchType: "active",
                });
                void queryClient.invalidateQueries({
                  queryKey: ["upcoming"],
                  refetchType: "active",
                });
                void queryClient.invalidateQueries({
                  queryKey: ["genres"],
                  refetchType: "active",
                });
              }
            }),
          ))
        ) {
          return;
        }

        // 8. library://sources-changed
        if (
          !(await register(() =>
            listenLibrarySourcesChanged((ev) => {
              if (ev.kind === "catalog") {
                void queryClient.invalidateQueries({
                  queryKey: qk.catalogs(),
                  refetchType: "active",
                });
              } else if (ev.kind === "smb") {
                void queryClient.invalidateQueries({
                  queryKey: qk.smbShares(),
                  refetchType: "active",
                });
              } else if (ev.kind === "local_folder") {
                void queryClient.invalidateQueries({
                  queryKey: qk.localFolders(),
                  refetchType: "active",
                });
              }
            }),
          ))
        ) {
          return;
        }
      }

      if (windowKind === "main") {
        // Step 1: Immediate local cache patch on playback://session-ended
        if (
          !(await register(() =>
            listenPlaybackSessionEnded((ev) => {
              setActivePlayback(null);
              if (!ev.catalogId || !ev.itemId) return;
              patchCachedItemUserData(ev.catalogId, ev.itemId, (prev, item) => {
                const nextPos = ev.completed
                  ? ("0" as TicksStr)
                  : ev.positionTicks;
                const pct = ev.completed
                  ? 100
                  : computeProgressPercent(
                      nextPos,
                      item.runTimeTicks,
                      prev.playedPercentage,
                    );
                return {
                  ...prev,
                  played: ev.completed ? true : prev.played,
                  playbackPositionTicks: nextPos,
                  playedPercentage: pct,
                  lastPlayedDate: new Date().toISOString(),
                };
              });
              dirtyCatalogsRef.current.add(ev.catalogId);
            }),
          ))
        ) {
          return;
        }

        // Step 2: Authoritative server confirmation via library://user-data-changed
        if (
          !(await register(() =>
            listenLibraryUserDataChanged((ev) => {
              if (ev.userData) {
                patchCachedItemUserData(
                  ev.catalogId,
                  ev.itemId,
                  () => ev.userData!,
                );
              }
              scheduleBackgroundRefresh(ev.catalogId);
            }),
          ))
        ) {
          return;
        }

        // Retry requested from least-privilege player overlay window (M8)
        await register(() =>
          listenPlayerRetryRequested(() => {
            const { activePlayback, lastPlayback } = useAppStore.getState();
            const target = activePlayback ?? lastPlayback;
            if (!target?.catalogId || !target.itemId) return;
            void playbackStartItem({
              catalogId: target.catalogId,
              itemId: target.itemId,
              mediaSourceId: target.mediaSourceId ?? undefined,
              title: target.title ?? undefined,
            })
              .then((res) => {
                setActivePlayback({
                  catalogId: target.catalogId,
                  itemId: target.itemId,
                  title: target.title,
                  transport: res.transport,
                  mediaSourceId: res.mediaSourceId ?? target.mediaSourceId,
                });
              })
              .catch((err) => {
                const locale = useAppStore.getState().locale;
                useToastStore.getState().push({
                  message: getLocalizedErrorMessage(parseAppError(err), locale),
                  tone: "danger",
                });
              });
          }),
        );
      }
    };

    void attach();

    return () => {
      cancelled = true;
      window.removeEventListener("focus", onFocusOrVisible);
      document.removeEventListener("visibilitychange", onFocusOrVisible);
      if (debounceTimerRef.current !== null) {
        window.clearTimeout(debounceTimerRef.current);
      }
      for (const fn of unlisteners) fn();
    };
  }, [windowKind]);
}

export const useAppEventBridge = usePhase1EventBridge;
