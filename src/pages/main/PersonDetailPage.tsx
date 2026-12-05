import { useEffect, useMemo, useRef, useState } from "react";
import { SearchIcon, UserIcon } from "@/design-system/icons";
import { PosterCard } from "@/components/media/PosterCard";
import { Rail } from "@/components/media/Rail";
import {
  Button,
  Chip,
  EmptyState,
  InlineBanner,
  Skeleton,
  SpecBadge,
} from "@/components/ui/Primitives";
import { SegmentedControl } from "@/components/ui/SegmentedControl";
import { Select } from "@/components/ui/Select";
import {
  useDrivembyPersonDetail,
  useDrivembyPersonItems,
  usePrimaryCatalog,
} from "@/data/hooks";
import { dictionaries, fmt } from "@/i18n";
import { formatShortDate } from "@/lib/format";
import { resolveRexImageUrl } from "@/lib/rexImg";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import { useSearchStore } from "@/stores/searchStore";
import type { ItemDto } from "@/types/phase1";

type MediaFilter = "all" | "movie" | "tv";
type RoleFilter = "all" | "actor" | "crew";
type SortKind = "yearDesc" | "rating" | "title";

export interface PersonDetailPageProps {
  personId: string;
  personName?: string;
  catalogId?: string;
  installId?: string;
  roleHint?: string;
  avatarUrl?: string;
  getScrollTop?: () => number;
}

/**
 * Independent Person Detail Page (Phase 4 UI/UX Spec §6.2 & P4-B9).
 * Gracefully degrades when Drivemby server does not support standalone person endpoints
 * (`capabilitySupported === false`), keeping seed avatar/name/role and offering a Search shortcut.
 */
export function PersonDetailPage({
  personId,
  personName,
  catalogId,
  installId,
  roleHint,
  avatarUrl,
  getScrollTop,
}: PersonDetailPageProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const push = useNavStore((s) => s.push);
  const navigateRoot = useNavStore((s) => s.navigateRoot);
  const setSearchMode = useSearchStore((s) => s.setMode);
  const commitQuery = useSearchStore((s) => s.commitQuery);
  const recordRecentOpened = useSearchStore((s) => s.recordRecentOpened);

  const { catalog: primaryCatalog } = usePrimaryCatalog();
  const effectiveCatalogId = catalogId || primaryCatalog?.id;
  const isSyntheticNameId = personId.startsWith("name:");

  const { data: detail, isLoading: detailPending } = useDrivembyPersonDetail(
    effectiveCatalogId,
    personId,
    Boolean(effectiveCatalogId && !isSyntheticNameId),
  );

  const { data: itemsData, isLoading: itemsPending } = useDrivembyPersonItems(
    effectiveCatalogId,
    personId,
    { limit: 120 },
    Boolean(effectiveCatalogId && !isSyntheticNameId),
  );

  const [mediaFilter, setMediaFilter] = useState<MediaFilter>("all");
  const [roleFilter, setRoleFilter] = useState<RoleFilter>("all");
  const [sortBy, setSortBy] = useState<SortKind>("yearDesc");
  const [bioExpanded, setBioExpanded] = useState(false);
  const [bioOverflows, setBioOverflows] = useState(false);
  const [imgFailed, setImgFailed] = useState(false);
  const bioRef = useRef<HTMLParagraphElement | null>(null);

  const displayName =
    detail?.name?.trim() ||
    personName?.trim() ||
    (isSyntheticNameId ? personId.slice(5) : personId);

  const resolvedAvatar = resolveRexImageUrl(
    detail?.primaryUrl ?? avatarUrl ?? null,
  );

  useEffect(() => {
    setImgFailed(false);
  }, [resolvedAvatar]);

  useEffect(() => {
    if (!displayName) return;
    recordRecentOpened({
      key: `person:${personId}`,
      kind: "person",
      title: displayName,
      subtitle: roleHint,
      posterUrl: detail?.primaryUrl ?? avatarUrl ?? null,
      catalogId: effectiveCatalogId,
      personId,
      installId,
    });
  }, [
    personId,
    displayName,
    roleHint,
    detail?.primaryUrl,
    avatarUrl,
    effectiveCatalogId,
    installId,
    recordRecentOpened,
  ]);

  useEffect(() => {
    const el = bioRef.current;
    if (!el || bioExpanded) return;
    const measure = () => {
      setBioOverflows(el.scrollHeight > el.clientHeight + 1);
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [detail?.overview, bioExpanded]);

  const rawItems = itemsData?.items ?? [];

  // Known For: top 8 highest-rated works
  const knownForItems = useMemo(() => {
    return [...rawItems]
      .sort(
        (a, b) =>
          (b.communityRating ?? 0) - (a.communityRating ?? 0) ||
          (b.productionYear ?? 0) - (a.productionYear ?? 0),
      )
      .slice(0, 8);
  }, [rawItems]);

  const filteredItems = useMemo(() => {
    let list = rawItems;
    if (mediaFilter === "movie") {
      list = list.filter((it) => it.itemType === "Movie");
    } else if (mediaFilter === "tv") {
      list = list.filter(
        (it) => it.itemType === "Series" || it.itemType === "Episode",
      );
    }

    if (roleFilter !== "all") {
      list = list.filter((it) => {
        const match = it.people.find(
          (p) =>
            (p.id && p.id === personId) ||
            p.name.toLowerCase() === displayName.toLowerCase(),
        );
        if (!match?.kind) return true;
        const k = match.kind.toLowerCase();
        const isActor = k === "actor" || k === "gueststar";
        return roleFilter === "actor" ? isActor : !isActor;
      });
    }

    const sorted = [...list];
    if (sortBy === "yearDesc") {
      sorted.sort(
        (a, b) =>
          (b.productionYear ?? 0) - (a.productionYear ?? 0) ||
          a.name.localeCompare(b.name),
      );
    } else if (sortBy === "rating") {
      sorted.sort(
        (a, b) =>
          (b.communityRating ?? 0) - (a.communityRating ?? 0) ||
          (b.productionYear ?? 0) - (a.productionYear ?? 0),
      );
    } else {
      sorted.sort((a, b) => a.name.localeCompare(b.name));
    }
    return sorted;
  }, [rawItems, mediaFilter, roleFilter, sortBy, personId, displayName]);

  const handleOpenItem = (item: ItemDto) => {
    push(
      {
        name: "detail",
        catalogId: item.catalogId || effectiveCatalogId || "",
        itemId: item.id,
        seedItem: item,
      },
      {
        scrollTop: getScrollTop?.() ?? 0,
        focusKey: `item:${item.id}`,
      },
    );
  };

  const handleSearchPerson = () => {
    setSearchMode("standard");
    commitQuery(displayName);
    navigateRoot("search");
  };

  const capabilityUnsupported =
    isSyntheticNameId ||
    !effectiveCatalogId ||
    detail?.capabilitySupported === false;

  const birthDateFormatted = detail?.birthDate
    ? formatShortDate(detail.birthDate, locale)
    : "";

  return (
    <div
      data-testid="person-detail-page"
      className="rex-page-pad mx-auto max-w-[1280px] space-y-8 py-6 pb-14"
    >
      {/* Person Header */}
      <section className="grid grid-cols-1 items-start justify-items-center gap-6 text-center @min-[660px]/main:grid-cols-[136px_1fr] @min-[660px]/main:justify-items-start @min-[660px]/main:text-left">
        {/* Circular Avatar */}
        <div className="h-[104px] w-[104px] shrink-0 overflow-hidden rounded-full border-2 border-line bg-group @min-[660px]/main:h-[136px] @min-[660px]/main:w-[136px]">
          {resolvedAvatar && !imgFailed ? (
            <img
              src={resolvedAvatar}
              alt={displayName}
              onError={() => setImgFailed(true)}
              className="h-full w-full object-cover object-top"
            />
          ) : (
            <div className="flex h-full w-full items-center justify-center bg-group text-fg-muted">
              {displayName ? (
                <span className="text-[40px] font-bold leading-none">
                  {displayName.slice(0, 1).toUpperCase()}
                </span>
              ) : (
                <UserIcon size={44} className="text-fg-subtle" />
              )}
            </div>
          )}
        </div>

        {/* Info & Biography */}
        <div className="min-w-0 w-full space-y-3">
          <div className="flex flex-wrap items-center justify-center gap-2.5 @min-[660px]/main:justify-start">
            <h1 className="text-[28px] font-bold leading-[34px] text-fg">
              {displayName}
            </h1>
            {roleHint && <SpecBadge accent>{roleHint}</SpecBadge>}
          </div>

          {(birthDateFormatted || detail?.birthPlace) && (
            <div className="flex flex-wrap items-center justify-center gap-x-4 gap-y-1 text-[14px] text-fg-muted tabular-nums @min-[660px]/main:justify-start">
              {birthDateFormatted && (
                <span>
                  {t.detailExtra.person.born}: {birthDateFormatted}
                </span>
              )}
              {detail?.birthPlace && (
                <span>
                  {t.detailExtra.person.birthPlace}: {detail.birthPlace}
                </span>
              )}
            </div>
          )}

          {detailPending && !detail ? (
            <div className="space-y-2 pt-1">
              <Skeleton className="h-4 w-3/4" />
              <Skeleton className="h-4 w-1/2" />
            </div>
          ) : detail?.overview ? (
            <div className="max-w-[760px]">
              <p
                ref={bioRef}
                className={`text-[14px] leading-[22px] text-fg-muted ${
                  bioExpanded ? "" : "line-clamp-3"
                }`}
              >
                {detail.overview}
              </p>
              {(bioOverflows || bioExpanded) && (
                <button
                  type="button"
                  onClick={() => setBioExpanded((v) => !v)}
                  className="mt-1 cursor-pointer text-[12px] font-medium text-accent hover:underline"
                >
                  {bioExpanded ? t.common.collapse : t.common.expand}
                </button>
              )}
            </div>
          ) : null}

          {capabilityUnsupported && (
            <div className="pt-1">
              <InlineBanner
                tone="info"
                action={
                  <Button
                    variant="secondary"
                    size="sm"
                    leftIcon={<SearchIcon size={14} />}
                    onClick={handleSearchPerson}
                  >
                    {t.detailExtra.person.searchInLibraryFallback}
                  </Button>
                }
              >
                {locale === "zh-Hans"
                  ? "当前片库未提供独立人物传记接口，可直接通过搜索查找该人物关联作品。"
                  : "This media server does not expose a standalone person biography endpoint. You can search for this person across sources."}
              </InlineBanner>
            </div>
          )}
        </div>
      </section>

      {/* Known For Rail */}
      {knownForItems.length > 0 && (
        <section className="-mx-5 @min-[660px]/main:-mx-7 @min-[1220px]/main:-mx-9">
          <Rail title={t.detailExtra.person.knownFor} arrowTopOffset={108}>
            {knownForItems.map((it) => (
              <PosterCard
                key={`kf-${it.id}`}
                item={it}
                width={142}
                onOpen={handleOpenItem}
              />
            ))}
          </Rail>
        </section>
      )}

      {/* Filmography Section */}
      <section className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
              {t.detailExtra.person.filmography}
            </h2>
            <span className="rounded-full bg-group px-2.5 py-0.5 text-[12px] font-medium text-fg-muted tabular-nums">
              {fmt(t.detailExtra.person.totalCredits, {
                count: filteredItems.length,
              })}
            </span>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <SegmentedControl<MediaFilter>
              size="sm"
              value={mediaFilter}
              onChange={setMediaFilter}
              options={[
                { value: "all", label: t.watch.filter.all },
                { value: "movie", label: t.watch.filter.movies },
                { value: "tv", label: t.watch.filter.shows },
              ]}
            />

            <div className="flex items-center gap-1.5">
              <Chip
                active={roleFilter === "all"}
                onClick={() => setRoleFilter("all")}
              >
                {t.detailExtra.person.roleAll}
              </Chip>
              <Chip
                active={roleFilter === "actor"}
                onClick={() => setRoleFilter("actor")}
              >
                {t.detailExtra.person.roleActor}
              </Chip>
              <Chip
                active={roleFilter === "crew"}
                onClick={() => setRoleFilter("crew")}
              >
                {t.detailExtra.person.roleCrew}
              </Chip>
            </div>

            <Select<SortKind>
              size="sm"
              value={sortBy}
              onChange={setSortBy}
              options={[
                {
                  value: "yearDesc",
                  label: t.detailExtra.person.sortYearDesc,
                },
                { value: "rating", label: t.detailExtra.person.sortRating },
                { value: "title", label: t.detailExtra.person.sortTitle },
              ]}
            />
          </div>
        </div>

        {itemsPending && rawItems.length === 0 && !isSyntheticNameId ? (
          <div
            className="grid gap-4"
            style={{
              gridTemplateColumns: "repeat(auto-fill, minmax(148px, 1fr))",
            }}
          >
            {Array.from({ length: 8 }).map((_, i) => (
              <div key={i} className="space-y-2">
                <Skeleton className="aspect-[2/3] w-full rounded-card" />
                <Skeleton className="h-4 w-3/4" />
              </div>
            ))}
          </div>
        ) : filteredItems.length === 0 ? (
          <EmptyState
            illustration={<UserIcon size={48} className="text-fg-subtle" />}
            title={t.detailExtra.person.noCredits}
            actions={
              <Button
                variant="primary"
                size="sm"
                leftIcon={<SearchIcon size={14} />}
                onClick={handleSearchPerson}
              >
                {t.detailExtra.person.searchInLibraryFallback}
              </Button>
            }
          />
        ) : (
          <div
            className="grid gap-4"
            style={{
              gridTemplateColumns: "repeat(auto-fill, minmax(148px, 1fr))",
            }}
          >
            {filteredItems.map((it) => (
              <PosterCard
                key={it.id}
                item={it}
                onOpen={handleOpenItem}
              />
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
