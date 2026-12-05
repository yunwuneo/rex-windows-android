import { useCallback, useState } from "react";
import { resolveBoardSource } from "@/components/board/adapters";
import {
  useHideFromResume,
  usePrimaryCatalog,
  useToggleFavorite,
  useTogglePlayed,
  useToggleWatchlist,
} from "@/data/hooks";
import { dictionaries } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { zeroTicks } from "@/lib/format";
import { playbackStartItem } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import { useSearchStore } from "@/stores/searchStore";
import { useToastStore } from "@/stores/toastStore";
import type { BoardItem, BoardSectionConfig } from "@/types/phase4";

/**
 * Shared navigation, playback, and userData action handlers for `BoardItem`s
 * across HomePage, SectionAllPage, DiscoverPage, and SearchPage.
 */
export function useBoardItemActions(getScrollTop?: () => number) {
  const locale = useAppStore((s) => s.locale);
  const setActivePlayback = useAppStore((s) => s.setActivePlayback);
  const t = dictionaries[locale];
  const push = useNavStore((s) => s.push);
  const navigateRoot = useNavStore((s) => s.navigateRoot);
  const pushToast = useToastStore((s) => s.push);
  const recordRecentOpened = useSearchStore((s) => s.recordRecentOpened);
  const { catalog } = usePrimaryCatalog();

  const hideFromResume = useHideFromResume();
  const togglePlayed = useTogglePlayed();
  const toggleFav = useToggleFavorite();
  const toggleWatchlist = useToggleWatchlist();
  const [busyItemId, setBusyItemId] = useState<string | null>(null);

  const handleOpenItem = useCallback(
    (item: BoardItem) => {
      const scrollTop = getScrollTop?.() ?? 0;

      if (item.source.kind === "drivemby") {
        const dto = item.source.item;
        if (dto.itemType === "BoxSet") {
          push(
            {
              name: "libraryBrowse",
              catalogId: dto.catalogId,
              kind: "boxsets",
              boxSetId: dto.id,
              boxSetName: dto.name,
            },
            { scrollTop, focusKey: `item:${dto.id}` },
          );
          return;
        }
        const targetId =
          dto.itemType === "Episode" && dto.seriesId ? dto.seriesId : dto.id;
        recordRecentOpened({
          key: item.key,
          kind: "media",
          title: item.title,
          subtitle: item.year ? String(item.year) : item.subtitle,
          posterUrl: item.posterUrl,
          catalogId: dto.catalogId,
          itemId: targetId,
        });
        push(
          {
            name: "detail",
            catalogId: dto.catalogId,
            itemId: targetId,
            seasonId: dto.seasonId ?? undefined,
            seedItem: dto.itemType === "Episode" ? undefined : dto,
          },
          { scrollTop, focusKey: `item:${dto.id}` },
        );
        return;
      }

      if (item.source.kind === "person") {
        recordRecentOpened({
          key: item.key,
          kind: "person",
          title: item.title,
          subtitle: item.subtitle,
          posterUrl: item.posterUrl,
          catalogId: item.source.catalogId,
          installId: item.source.installId,
          personId: item.source.personId,
        });
        push(
          {
            name: "person",
            personId: item.source.personId,
            personName: item.title,
            nameLabel: item.title,
            catalogId: item.source.catalogId ?? catalog?.id,
            installId: item.source.installId,
            roleHint: item.subtitle,
            avatarUrl: item.posterUrl ?? undefined,
          },
          { scrollTop },
        );
        return;
      }

      if (item.source.kind === "rexscript") {
        const raw = item.source.item;
        if (item.mediaKind === "person") {
          recordRecentOpened({
            key: item.key,
            kind: "person",
            title: item.title,
            subtitle: item.subtitle,
            posterUrl: item.posterUrl,
            installId: item.source.installId,
            personId: raw.id,
          });
          push(
            {
              name: "person",
              personId: raw.id,
              personName: item.title,
              nameLabel: item.title,
              installId: item.source.installId,
              catalogId: catalog?.id,
              roleHint: item.subtitle,
              avatarUrl: item.posterUrl ?? undefined,
            },
            { scrollTop },
          );
          return;
        }
        const rexscriptItem = {
          installId: item.source.installId,
          widgetId: item.source.widgetId,
          item: raw,
        };
        recordRecentOpened({
          key: item.key,
          kind: "media",
          title: item.title,
          subtitle: item.year ? String(item.year) : item.sourceLabel,
          posterUrl: item.posterUrl,
          itemId: raw.id,
          installId: item.source.installId,
          rexscriptItem,
        });
        push(
          {
            name: "detail",
            itemId: raw.id,
            rexscriptItem,
          },
          { scrollTop },
        );
        return;
      }

      if (item.source.kind === "subscription") {
        const sub = item.source.subscription;
        if (sub.catalogId && sub.externalId) {
          push(
            {
              name: "detail",
              catalogId: sub.catalogId,
              itemId: sub.externalId,
            },
            { scrollTop },
          );
        } else {
          navigateRoot("subscription");
        }
      }
    },
    [catalog?.id, getScrollTop, navigateRoot, push, recordRecentOpened],
  );

  const handlePlayItem = useCallback(
    async (item: BoardItem, fromStart = false) => {
      if (item.source.kind === "drivemby") {
        const dto = item.source.item;
        setBusyItemId(dto.id);
        try {
          const titleStr =
            dto.itemType === "Episode" && dto.seriesName
              ? `${dto.seriesName} · S${dto.parentIndexNumber ?? 1}E${dto.indexNumber ?? 1} ${dto.name}`
              : dto.name;
          const res = await playbackStartItem({
            catalogId: dto.catalogId,
            itemId: dto.id,
            startTicks: fromStart ? zeroTicks() : undefined,
            title: titleStr,
          });
          setActivePlayback({
            catalogId: dto.catalogId,
            itemId: dto.id,
            title: titleStr,
            transport: res.transport,
            mediaSourceId: res.mediaSourceId,
          });
        } catch (err) {
          const parsed = parseAppError(err);
          if (parsed.code === "library.drivemby.shareMissing") {
            handleOpenItem(item);
            return;
          }
          pushToast({
            message: getLocalizedErrorMessage(parsed, locale),
            tone: "danger",
          });
        } finally {
          setBusyItemId(null);
        }
        return;
      }

      handleOpenItem(item);
    },
    [handleOpenItem, locale, pushToast, setActivePlayback],
  );

  const handleOpenSectionAll = useCallback(
    (section: BoardSectionConfig) => {
      const scrollTop = getScrollTop?.() ?? 0;
      const source = resolveBoardSource(section.source);
      if (source.kind === "drivemby") {
        if (source.preset === "resume" || source.preset === "nextUp") {
          navigateRoot("watching");
          return;
        }
        if (source.preset === "watchlist") {
          navigateRoot("watchlist");
          return;
        }
        if (source.preset === "favorites") {
          navigateRoot("favorites");
          return;
        }
      }
      push(
        {
          name: "sectionAll",
          title: section.title,
          section,
        },
        { scrollTop },
      );
    },
    [getScrollTop, navigateRoot, push],
  );

  const handleHideFromResume = useCallback(
    (item: BoardItem) => {
      if (item.source.kind !== "drivemby") return;
      const dto = item.source.item;
      hideFromResume.mutate(
        { catalogId: dto.catalogId, itemId: dto.id, hide: true },
        {
          onSuccess: () =>
            pushToast({
              message: t.watch.toast.hidden,
              tone: "info",
              actionLabel: t.common.undo,
              onAction: () =>
                hideFromResume.mutate({
                  catalogId: dto.catalogId,
                  itemId: dto.id,
                  hide: false,
                }),
            }),
        },
      );
    },
    [hideFromResume, pushToast, t.common.undo, t.watch.toast.hidden],
  );

  const handleMarkPlayed = useCallback(
    (item: BoardItem) => {
      if (item.source.kind !== "drivemby") return;
      const dto = item.source.item;
      togglePlayed.mutate({
        catalogId: dto.catalogId,
        itemId: dto.id,
        played: !dto.userData?.played,
      });
    },
    [togglePlayed],
  );

  const handleToggleWatchlist = useCallback(
    (item: BoardItem) => {
      if (item.source.kind !== "drivemby") return;
      const dto = item.source.item;
      toggleWatchlist.mutate({
        catalogId: dto.catalogId,
        itemId: dto.id,
        watchlisted: !dto.userData?.isWatchlisted,
      });
    },
    [toggleWatchlist],
  );

  const handleToggleFavorite = useCallback(
    (item: BoardItem) => {
      if (item.source.kind !== "drivemby") return;
      const dto = item.source.item;
      toggleFav.mutate({
        catalogId: dto.catalogId,
        itemId: dto.id,
        favorite: !dto.userData?.isFavorite,
      });
    },
    [toggleFav],
  );

  return {
    busyItemId,
    handleOpenItem,
    handlePlayItem,
    handleOpenSectionAll,
    handleHideFromResume,
    handleMarkPlayed,
    handleToggleWatchlist,
    handleToggleFavorite,
  };
}
