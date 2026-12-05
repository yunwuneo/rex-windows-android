import { useState } from "react";
import { RefreshIcon, UserIcon } from "@/design-system/icons";
import { EmptyFilmIllustration } from "@/design-system/illustrations";
import { useBoardItemActions } from "@/components/board/boardActions";
import { BoardPosterTile } from "@/components/board/styles/types";
import { useBoardSectionData } from "@/components/board/useBoardSectionData";
import {
  Button,
  EmptyState,
  IconButton,
  InlineBanner,
  Skeleton,
  SpecBadge,
} from "@/components/ui/Primitives";
import { dictionaries, fmt } from "@/i18n";
import { resolveRexImageUrl } from "@/lib/rexImg";
import { useAppStore } from "@/stores/appStore";
import type { BoardSectionConfig } from "@/types/phase4";

export interface SectionAllPageProps {
  title: string;
  section: BoardSectionConfig;
  getScrollTop: () => number;
}

/**
 * Full-page paginated grid view when clicking "See All ›" on any Home or Discover section
 * (`route.name === "sectionAll"`).
 */
export function SectionAllPage({
  title,
  section,
  getScrollTop,
}: SectionAllPageProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const [page, setPage] = useState(1);
  const pageSize = 48;

  const data = useBoardSectionData(section, {
    limitOverride: pageSize,
    page,
    enabled: true,
  });

  const actions = useBoardItemActions(getScrollTop);
  const isPersonSection =
    section.style === "personRail" ||
    (data.items.length > 0 && data.items.every((it) => it.mediaKind === "person"));

  const hasMore =
    section.source.kind === "rexscript" || section.source.kind === "rexscript_module"
      ? data.items.length >= pageSize
      : data.totalCount > page * pageSize;

  return (
    <div
      data-testid="section-all-page"
      className="rex-page-pad mx-auto max-w-[1440px] space-y-6 py-6"
    >
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex min-w-0 items-center gap-3">
          <h1 className="truncate text-[28px] font-bold leading-[34px] text-fg">
            {title || section.title}
          </h1>
          {data.totalCount > 0 && (
            <SpecBadge>{fmt(t.board.editor.itemsCount, { count: data.totalCount })}</SpecBadge>
          )}
          {data.isCached && (
            <SpecBadge tone="warning">{t.board.editor.cachedBadge}</SpecBadge>
          )}
        </div>

        <IconButton
          label={t.common.refresh}
          variant="surface"
          size="md"
          onClick={data.refetch}
        >
          <RefreshIcon size={16} />
        </IconButton>
      </div>

      {/* Error */}
      {data.isError && (
        <InlineBanner
          tone="danger"
          action={
            <Button variant="secondary" size="sm" onClick={data.refetch}>
              {t.common.retry}
            </Button>
          }
        >
          {t.home.sectionError}
        </InlineBanner>
      )}

      {/* Loading skeleton */}
      {data.isLoading ? (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(148px,1fr))] gap-4">
          {Array.from({ length: 16 }).map((_, i) => (
            <div key={i} className="space-y-2">
              <Skeleton className="aspect-[2/3] w-full rounded-card" />
              <Skeleton className="h-4 w-3/4" />
              <Skeleton className="h-3 w-1/2" />
            </div>
          ))}
        </div>
      ) : data.items.length === 0 ? (
        <EmptyState
          illustration={<EmptyFilmIllustration />}
          title={t.board.editor.emptySection}
          actions={
            <Button variant="secondary" size="sm" onClick={data.refetch}>
              {t.common.refresh}
            </Button>
          }
        />
      ) : isPersonSection ? (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(120px,1fr))] gap-5">
          {data.items.map((item) => {
            const avatar = resolveRexImageUrl(item.posterUrl);
            return (
              <button
                key={item.key}
                type="button"
                onClick={() => actions.handleOpenItem(item)}
                className="group flex cursor-pointer flex-col items-center text-center"
              >
                <div className="flex h-[88px] w-[88px] items-center justify-center overflow-hidden rounded-full border border-line bg-group group-hover:border-line-strong">
                  {avatar ? (
                    <img
                      src={avatar}
                      alt={item.title}
                      loading="lazy"
                      className="h-full w-full object-cover"
                    />
                  ) : (
                    <UserIcon size={28} className="text-fg-subtle" />
                  )}
                </div>
                <div className="mt-2 w-full truncate text-[14px] font-semibold text-fg group-hover:text-accent">
                  {item.title}
                </div>
                {item.subtitle && (
                  <div className="w-full truncate text-[12px] text-fg-muted">
                    {item.subtitle}
                  </div>
                )}
              </button>
            );
          })}
        </div>
      ) : (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(148px,1fr))] gap-4">
          {data.items.map((item) => (
            <BoardPosterTile
              key={item.key}
              item={item}
              onOpenItem={actions.handleOpenItem}
              onPlayItem={(it) => void actions.handlePlayItem(it)}
              onToggleWatchlist={actions.handleToggleWatchlist}
              onToggleFavorite={actions.handleToggleFavorite}
              onMarkPlayed={actions.handleMarkPlayed}
              className="w-full"
            />
          ))}
        </div>
      )}

      {/* Pagination Footer */}
      {(page > 1 || hasMore) && (
        <div className="flex items-center justify-center gap-3 pt-4">
          <Button
            variant="secondary"
            size="sm"
            disabled={page <= 1 || data.isLoading}
            onClick={() => setPage((p) => Math.max(1, p - 1))}
          >
            {t.common.back}
          </Button>
          <span className="text-[14px] font-medium text-fg-muted tabular-nums">
            {page}
          </span>
          <Button
            variant="secondary"
            size="sm"
            disabled={!hasMore || data.isLoading}
            onClick={() => setPage((p) => p + 1)}
          >
            {t.common.forward}
          </Button>
        </div>
      )}
    </div>
  );
}
