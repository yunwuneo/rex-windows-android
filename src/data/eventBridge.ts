import { useEffect, useRef } from "react";
import { queryClient } from "@/data/queryClient";
import { qk } from "@/data/keys";
import { computeProgressPercent } from "@/lib/format";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { useToastStore } from "@/stores/toastStore";
import {
  isTauriRuntime,
  listenDrivembyAuthState,
  listenLibraryUserDataChanged,
  listenPlaybackSessionEnded,
  listenPlayerRetryRequested,
  listenSettingsChanged,
  playbackStartItem,
  settingsGetAll,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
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
 * Subscribe to Rust Phase 1 events (`settings://changed`, `drivemby://auth-state`,
 * `playback://session-ended`, `library://user-data-changed`) and coordinate
 * Step 1 immediate local cache patching + Step 2 debounced silent background refresh.
 */
export function usePhase1EventBridge(windowKind: "main" | "settings" | "player") {
  const dirtyCatalogsRef = useRef<Set<string>>(new Set());
  const debounceTimerRef = useRef<number | null>(null);
  const lastFocusRefreshRef = useRef<number>(Date.now());

  useEffect(() => {
    const hydrateSettings = useAppStore.getState().hydrateSettings;
    const applySettingEvent = useAppStore.getState().applySettingEvent;
    const setActivePlayback = useAppStore.getState().setActivePlayback;

    // Hydrate Rust app_settings as single source of truth on startup
    if (isTauriRuntime()) {
      void settingsGetAll()
        .then((records) => hydrateSettings(records))
        .catch(() => {
          // Ignore if unavailable during startup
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
      // Refresh resume & nextUp silently if > 30s since last window focus refresh
      if (windowKind === "main" && Date.now() - lastFocusRefreshRef.current > 30_000) {
        lastFocusRefreshRef.current = Date.now();
        const catalogs = queryClient.getQueryData<CatalogView[]>(qk.catalogs()) ?? [];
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
    let cancelled = false;

    const attach = async () => {
      const u1 = await listenSettingsChanged((ev) => {
        applySettingEvent(ev.key, ev.value, ev.rev);
      });
      if (cancelled) {
        u1();
        return;
      }
      unlisteners.push(u1);

      if (windowKind === "main" || windowKind === "settings") {
        const u2 = await listenDrivembyAuthState((ev) => {
          queryClient.setQueryData<CatalogView[]>(qk.catalogs(), (prev) =>
            prev?.map((c) =>
              c.id === ev.catalogId ? { ...c, authState: ev.state } : c,
            ),
          );
          void queryClient.invalidateQueries({
            queryKey: qk.catalogs(),
            refetchType: "active",
          });
        });
        if (cancelled) {
          u2();
          return;
        }
        unlisteners.push(u2);
      }

      if (windowKind === "main") {
        // Step 1: Immediate local cache patch on playback://session-ended (DB already committed)
        const u3 = await listenPlaybackSessionEnded((ev) => {
          setActivePlayback(null);
          if (!ev.catalogId || !ev.itemId) return;
          patchCachedItemUserData(ev.catalogId, ev.itemId, (prev, item) => {
            const nextPos = ev.completed ? ("0" as TicksStr) : ev.positionTicks;
            const pct = ev.completed
              ? 100
              : computeProgressPercent(nextPos, item.runTimeTicks, prev.playedPercentage);
            return {
              ...prev,
              played: ev.completed ? true : prev.played,
              playbackPositionTicks: nextPos,
              playedPercentage: pct,
              lastPlayedDate: new Date().toISOString(),
            };
          });
          // Mark dirty so if user-data-changed is offline/delayed, focus refresh still catches up
          dirtyCatalogsRef.current.add(ev.catalogId);
        });
        if (cancelled) {
          u3();
          return;
        }
        unlisteners.push(u3);

        // Step 2: Authoritative server confirmation via SyncOutbox -> library://user-data-changed
        const u4 = await listenLibraryUserDataChanged((ev) => {
          if (ev.userData) {
            patchCachedItemUserData(ev.catalogId, ev.itemId, () => ev.userData!);
          }
          scheduleBackgroundRefresh(ev.catalogId);
        });
        if (cancelled) {
          u4();
          return;
        }
        unlisteners.push(u4);

        // Retry requested from the least-privilege player overlay window (M8)
        const u5 = await listenPlayerRetryRequested(() => {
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
        });
        if (cancelled) {
          u5();
          return;
        }
        unlisteners.push(u5);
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
