import { useMemo, useState } from "react";
import {
  ArrowDownIcon,
  ArrowUpIcon,
  ChevronRightIcon,
  CopyIcon,
  FileAudioIcon,
  FileGenericIcon,
  FileImageIcon,
  FileSubtitleIcon,
  FileTextIcon,
  FileVideoIcon,
  FolderIcon,
  LayoutGridIcon,
  LayoutListIcon,
  PlayFillIcon,
  RefreshIcon,
  SpinnerIcon,
} from "@/design-system/icons";
import { ErrorStateIllustration } from "@/design-system/illustrations";
import { FloatingMenu, type MenuItemSpec } from "@/components/ui/Menu";
import {
  Button,
  EmptyState,
  IconButton,
  SearchField,
  Skeleton,
  SourceMonogram,
  SpecBadge,
} from "@/components/ui/Primitives";
import { SegmentedControl } from "@/components/ui/SegmentedControl";
import { Select } from "@/components/ui/Select";
import { useRawFiles } from "@/data/hooks";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { formatBytes, parseBigIntSafe, formatShortDate } from "@/lib/format";
import { playbackStartRawFile } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import { useToastStore } from "@/stores/toastStore";
import type {
  RawFileEntryDto,
  RawFileMediaKind,
  RawFilesRootKind,
} from "@/types/phase4";

type RawViewMode = "list" | "grid";
type RawSortBy = "name" | "modifiedAt" | "size";
type RawSortOrder = "asc" | "desc";

export interface RawFilesPageProps {
  rootKind: RawFilesRootKind;
  rootId: string;
  sourceName: string;
  relSegments: string[];
  getScrollTop?: () => number;
}

function renderFileIcon(kind: RawFileMediaKind, size = 20) {
  switch (kind) {
    case "directory":
      return <FolderIcon size={size} className="text-fg-muted" />;
    case "video":
      return <FileVideoIcon size={size} className="text-accent" />;
    case "subtitle":
      return <FileSubtitleIcon size={size} className="text-fg-muted" />;
    case "image":
      return <FileImageIcon size={size} className="text-fg-muted" />;
    case "audio":
      return <FileAudioIcon size={size} className="text-fg-muted" />;
    case "text":
      return <FileTextIcon size={size} className="text-fg-muted" />;
    default:
      return <FileGenericIcon size={size} className="text-fg-subtle" />;
  }
}

/**
 * Controlled Raw Files Browser (Phase 4 UI/UX Spec §8.2 & P4-B4).
 * Strictly operates only on `(rootKind, rootId, relSegments)` — never builds or exposes
 * absolute host filesystem paths or raw UNC strings.
 */
export function RawFilesPage({
  rootKind,
  rootId,
  sourceName,
  relSegments,
  getScrollTop,
}: RawFilesPageProps) {
  const locale = useAppStore((s) => s.locale);
  const setActivePlayback = useAppStore((s) => s.setActivePlayback);
  const t = dictionaries[locale];
  const rf = t.librariesExtra.rawFiles;
  const push = useNavStore((s) => s.push);
  const pushToast = useToastStore((s) => s.push);

  const [viewMode, setViewMode] = useState<RawViewMode>("list");
  const [sortBy, setSortBy] = useState<RawSortBy>("name");
  const [sortOrder, setSortOrder] = useState<RawSortOrder>("asc");
  const [filter, setFilter] = useState("");
  const [playingKey, setPlayingKey] = useState<string | null>(null);
  const [ellipsisAnchor, setEllipsisAnchor] = useState<DOMRect | null>(null);
  const [ctxMenu, setCtxMenu] = useState<{
    point: { x: number; y: number };
    entry: RawFileEntryDto;
  } | null>(null);

  const {
    data,
    isPending,
    isFetching,
    isError,
    error,
    refetch,
  } = useRawFiles({
    rootKind,
    rootId,
    relSegments,
    sortBy,
    sortOrder,
    filter: filter.trim() || undefined,
    limit: 500,
  });

  const displayRootName = data?.rootName || sourceName;

  const sortedEntries = useMemo(() => {
    const raw = data?.entries ?? [];
    const q = filter.trim().toLowerCase();
    const filtered = q
      ? raw.filter((e) => e.name.toLowerCase().includes(q))
      : raw;

    return [...filtered].sort((a, b) => {
      // Directories always pinned first
      if (a.isDir && !b.isDir) return -1;
      if (!a.isDir && b.isDir) return 1;

      let cmp = 0;
      if (sortBy === "size") {
        const sa = parseBigIntSafe(a.sizeBytes);
        const sb = parseBigIntSafe(b.sizeBytes);
        cmp = sa < sb ? -1 : sa > sb ? 1 : 0;
      } else if (sortBy === "modifiedAt") {
        cmp = (a.modifiedAt ?? 0) - (b.modifiedAt ?? 0);
      } else {
        cmp = a.name.localeCompare(b.name, undefined, { numeric: true });
      }
      return sortOrder === "asc" ? cmp : -cmp;
    });
  }, [data?.entries, filter, sortBy, sortOrder]);

  const counts = useMemo(() => {
    let dirs = 0;
    let files = 0;
    for (const e of sortedEntries) {
      if (e.isDir) dirs++;
      else files++;
    }
    return { dirs, files };
  }, [sortedEntries]);

  const navigateToSegments = (nextSegs: string[]) => {
    push(
      {
        name: "rawFiles",
        rootKind,
        rootId,
        sourceName: displayRootName,
        relSegments: nextSegs,
      },
      { scrollTop: getScrollTop?.() ?? 0 },
    );
  };

  const handlePlayFile = async (entry: RawFileEntryDto) => {
    if (!entry.playable || playingKey) return;
    const entryKey = entry.relSegments.join("/");
    setPlayingKey(entryKey);
    try {
      const res = await playbackStartRawFile({
        rootKind,
        rootId,
        relSegments: entry.relSegments,
        title: entry.name,
      });
      setActivePlayback({
        title: entry.name,
        transport: res.transport,
      });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setPlayingKey(null);
    }
  };

  const handleActivateEntry = (entry: RawFileEntryDto) => {
    if (entry.isDir) {
      if (entry.navigable === false) return;
      navigateToSegments(entry.relSegments);
    } else if (entry.playable) {
      void handlePlayFile(entry);
    }
  };

  const copyRelativePath = (segs: string[]) => {
    const relDisplay = `/${segs.join("/")}`;
    void navigator.clipboard?.writeText(relDisplay);
    pushToast({ message: t.common.copied, tone: "info" });
  };

  const mediaTypeLabel = (kind: RawFileMediaKind): string => {
    switch (kind) {
      case "directory":
        return rf.typeDirectory;
      case "video":
        return rf.typeVideo;
      case "subtitle":
        return rf.typeSubtitle;
      case "image":
        return rf.typeImage;
      case "audio":
        return rf.typeAudio;
      case "text":
        return rf.typeText;
      default:
        return rf.typeOther;
    }
  };

  const toggleColumnSort = (col: RawSortBy) => {
    if (sortBy === col) {
      setSortOrder((prev) => (prev === "asc" ? "desc" : "asc"));
    } else {
      setSortBy(col);
      setSortOrder("asc");
    }
  };

  // Breadcrumb collapsing when depth > 4
  const collapseMiddle = relSegments.length > 4;
  const hiddenMiddleSegs = collapseMiddle
    ? relSegments.slice(0, relSegments.length - 2)
    : [];
  const visibleTailSegs = collapseMiddle
    ? relSegments.slice(relSegments.length - 2)
    : relSegments;

  const ctxMenuItems: MenuItemSpec[] = ctxMenu
    ? [
        ...(ctxMenu.entry.isDir
          ? [
              {
                id: "open",
                label: rf.openFolder,
                icon: <FolderIcon size={14} />,
                disabled: ctxMenu.entry.navigable === false,
                onSelect: () => navigateToSegments(ctxMenu.entry.relSegments),
              },
            ]
          : ctxMenu.entry.playable
            ? [
                {
                  id: "play",
                  label: rf.playFile,
                  icon: <PlayFillIcon size={14} />,
                  onSelect: () => void handlePlayFile(ctxMenu.entry),
                },
              ]
            : []),
        {
          id: "copyRel",
          label: rf.copyRelPath,
          icon: <CopyIcon size={14} />,
          onSelect: () => copyRelativePath(ctxMenu.entry.relSegments),
        },
      ]
    : [];

  return (
    <div data-testid="raw-files-page" className="pb-14">
      {/* Sticky 2-Row Toolbar */}
      <div className="sticky top-0 z-20 border-b border-line bg-page/95">
        {/* Row 1: Breadcrumbs */}
        <div className="rex-page-pad flex min-h-[44px] items-center justify-between gap-3 py-1.5">
          <nav
            aria-label={rf.title}
            className="flex min-w-0 flex-wrap items-center gap-1 text-[14px]"
          >
            <button
              type="button"
              onClick={() => navigateToSegments([])}
              className="inline-flex cursor-pointer items-center gap-2 rounded-control px-2 py-1 font-semibold text-fg hover:bg-group"
            >
              {rootKind === "smb_share" ? (
                <SourceMonogram kind="smb" size="sm" />
              ) : (
                <FolderIcon size={16} className="text-accent" />
              )}
              <span className="truncate">{displayRootName}</span>
            </button>

            {collapseMiddle && (
              <>
                <ChevronRightIcon size={12} className="shrink-0 text-fg-subtle" />
                <button
                  type="button"
                  onClick={(e) =>
                    setEllipsisAnchor(e.currentTarget.getBoundingClientRect())
                  }
                  className="cursor-pointer rounded-control px-2 py-1 text-fg-muted hover:bg-group hover:text-fg"
                >
                  …
                </button>
              </>
            )}

            {visibleTailSegs.map((seg, idx) => {
              const absoluteIdx = collapseMiddle
                ? hiddenMiddleSegs.length + idx
                : idx;
              const isLast = absoluteIdx === relSegments.length - 1;
              const targetSegs = relSegments.slice(0, absoluteIdx + 1);
              return (
                <div
                  key={`${seg}-${absoluteIdx}`}
                  className="flex min-w-0 items-center gap-1"
                >
                  <ChevronRightIcon
                    size={12}
                    className="shrink-0 text-fg-subtle"
                  />
                  <button
                    type="button"
                    disabled={isLast}
                    onClick={() => navigateToSegments(targetSegs)}
                    className={`max-w-[180px] truncate rounded-control px-2 py-1 text-[14px] ${
                      isLast
                        ? "font-semibold text-fg"
                        : "cursor-pointer text-fg-muted hover:bg-group hover:text-fg"
                    }`}
                  >
                    {seg}
                  </button>
                </div>
              );
            })}
          </nav>

          <IconButton
            size="sm"
            variant="ghost"
            label={rf.copyRelPath}
            onClick={() => copyRelativePath(relSegments)}
          >
            <CopyIcon size={14} />
          </IconButton>
        </div>

        {/* Row 2: View / Sort / Search */}
        <div className="rex-page-pad flex flex-wrap items-center justify-between gap-2 pb-2.5 pt-1">
          <div className="flex flex-wrap items-center gap-2">
            <SegmentedControl<RawViewMode>
              size="sm"
              value={viewMode}
              onChange={setViewMode}
              options={[
                {
                  value: "list",
                  label: rf.viewList,
                  icon: <LayoutListIcon size={14} />,
                },
                {
                  value: "grid",
                  label: rf.viewGrid,
                  icon: <LayoutGridIcon size={14} />,
                },
              ]}
            />

            <Select<RawSortBy>
              size="sm"
              value={sortBy}
              onChange={setSortBy}
              options={[
                { value: "name", label: rf.sortName },
                { value: "modifiedAt", label: rf.sortModified },
                { value: "size", label: rf.sortSize },
              ]}
            />

            <IconButton
              size="sm"
              variant="surface"
              label={
                sortOrder === "asc" ? t.browse.sort.asc : t.browse.sort.desc
              }
              onClick={() =>
                setSortOrder((prev) => (prev === "asc" ? "desc" : "asc"))
              }
            >
              {sortOrder === "asc" ? (
                <ArrowUpIcon size={14} />
              ) : (
                <ArrowDownIcon size={14} />
              )}
            </IconButton>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <SearchField
              value={filter}
              onChange={setFilter}
              placeholder={rf.filterPlaceholder}
              className="w-full @min-[660px]/main:w-[220px]"
            />
            <IconButton
              size="sm"
              variant="ghost"
              label={t.common.refresh}
              onClick={() => void refetch()}
            >
              <RefreshIcon
                size={15}
                className={isFetching ? "animate-spin text-accent" : ""}
              />
            </IconButton>
            <span className="text-[12px] text-fg-subtle tabular-nums">
              {fmt(rf.summaryCounts, { dirs: counts.dirs, files: counts.files })}
            </span>
          </div>
        </div>
      </div>

      {/* Main Content */}
      <div className="rex-page-pad py-5">
        {isPending && !data ? (
          <div className="space-y-2">
            {Array.from({ length: 8 }).map((_, i) => (
              <Skeleton key={i} className="h-[44px] w-full rounded-control" />
            ))}
          </div>
        ) : isError ? (
          <EmptyState
            illustration={<ErrorStateIllustration />}
            title={
              rootKind === "smb_share" ? rf.smbOfflineTitle : t.browse.error.title
            }
            description={getLocalizedErrorMessage(parseAppError(error), locale)}
            actions={
              <Button variant="primary" size="sm" onClick={() => void refetch()}>
                {t.common.retry}
              </Button>
            }
          />
        ) : sortedEntries.length === 0 ? (
          <EmptyState
            illustration={<FolderIcon size={52} className="text-fg-subtle" />}
            title={filter.trim() ? rf.noSearchResults : rf.emptyTitle}
            description={filter.trim() ? undefined : rf.emptyDesc}
            actions={
              <>
                {filter.trim() ? (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => setFilter("")}
                  >
                    {t.browse.empty.clearSearch}
                  </Button>
                ) : relSegments.length > 0 ? (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() =>
                      navigateToSegments(relSegments.slice(0, -1))
                    }
                  >
                    {rf.goUp}
                  </Button>
                ) : null}
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => void refetch()}
                >
                  {t.common.refresh}
                </Button>
              </>
            }
          />
        ) : viewMode === "list" ? (
          /* List View */
          <div className="rex-card overflow-hidden">
            <div className="grid h-8 grid-cols-[1fr_84px] items-center gap-3 border-b border-line bg-group/50 px-3 text-[12px] font-medium text-fg-subtle @min-[660px]/main:grid-cols-[minmax(200px,1fr)_88px_104px_152px]">
              <button
                type="button"
                onClick={() => toggleColumnSort("name")}
                className="flex cursor-pointer items-center gap-1 text-left hover:text-fg"
              >
                <span>{rf.colName}</span>
                {sortBy === "name" && (
                  <span>{sortOrder === "asc" ? "↑" : "↓"}</span>
                )}
              </button>
              <span className="hidden @min-[660px]/main:block">{rf.colType}</span>
              <button
                type="button"
                onClick={() => toggleColumnSort("size")}
                className="flex cursor-pointer items-center justify-end gap-1 text-right hover:text-fg"
              >
                <span>{rf.colSize}</span>
                {sortBy === "size" && (
                  <span>{sortOrder === "asc" ? "↑" : "↓"}</span>
                )}
              </button>
              <button
                type="button"
                onClick={() => toggleColumnSort("modifiedAt")}
                className="hidden cursor-pointer items-center justify-end gap-1 text-right hover:text-fg @min-[660px]/main:flex"
              >
                <span>{rf.colModified}</span>
                {sortBy === "modifiedAt" && (
                  <span>{sortOrder === "asc" ? "↑" : "↓"}</span>
                )}
              </button>
            </div>

            <div className="divide-y divide-line">
              {sortedEntries.map((entry) => {
                const entryKey = entry.relSegments.join("/");
                const isBusy = playingKey === entryKey;
                const interactive =
                  (entry.isDir && entry.navigable !== false) || entry.playable;

                return (
                  <div
                    key={entryKey}
                    role={interactive ? "button" : undefined}
                    tabIndex={interactive ? 0 : undefined}
                    onClick={() => handleActivateEntry(entry)}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      setCtxMenu({
                        point: { x: e.clientX, y: e.clientY },
                        entry,
                      });
                    }}
                    onKeyDown={(e) => {
                      if (
                        interactive &&
                        (e.key === "Enter" || e.key === " ")
                      ) {
                        e.preventDefault();
                        handleActivateEntry(entry);
                      }
                    }}
                    className={`group grid h-[44px] grid-cols-[1fr_84px] items-center gap-3 px-3 text-[14px] transition-colors @min-[660px]/main:grid-cols-[minmax(200px,1fr)_88px_104px_152px] ${
                      interactive
                        ? "cursor-pointer hover:bg-group/70"
                        : "opacity-65"
                    }`}
                  >
                    <div className="flex min-w-0 items-center gap-2.5">
                      <span className="shrink-0">
                        {renderFileIcon(entry.mediaKind, 18)}
                      </span>
                      <span className="truncate font-medium text-fg">
                        {entry.name}
                      </span>
                      {entry.playable && (
                        <span className="ml-auto flex shrink-0 items-center">
                          {isBusy ? (
                            <SpinnerIcon size={14} className="text-accent" />
                          ) : (
                            <span className="flex h-6 w-6 items-center justify-center rounded-full bg-accent-soft text-accent opacity-0 transition-opacity group-hover:opacity-100">
                              <PlayFillIcon size={11} className="ml-0.5" />
                            </span>
                          )}
                        </span>
                      )}
                    </div>

                    <span className="hidden truncate text-[12px] text-fg-muted @min-[660px]/main:block">
                      {mediaTypeLabel(entry.mediaKind)}
                    </span>

                    <span className="text-right text-[12px] text-fg-muted tabular-nums">
                      {entry.isDir ? "—" : formatBytes(entry.sizeBytes) || "0 B"}
                    </span>

                    <span className="hidden text-right text-[12px] text-fg-subtle tabular-nums @min-[660px]/main:block">
                      {entry.modifiedAt
                        ? formatShortDate(
                            new Date(entry.modifiedAt).toISOString(),
                            locale,
                          )
                        : "—"}
                    </span>
                  </div>
                );
              })}
            </div>
          </div>
        ) : (
          /* Thumbnail Grid View */
          <div
            className="grid gap-4"
            style={{
              gridTemplateColumns: "repeat(auto-fill, minmax(156px, 1fr))",
            }}
          >
            {sortedEntries.map((entry) => {
              const entryKey = entry.relSegments.join("/");
              const isBusy = playingKey === entryKey;
              const interactive =
                (entry.isDir && entry.navigable !== false) || entry.playable;
              const ext =
                entry.extension?.replace(/^\./, "").toUpperCase() ||
                (entry.name.includes(".") && !entry.isDir
                  ? entry.name.split(".").pop()?.toUpperCase()
                  : undefined);

              return (
                <div
                  key={entryKey}
                  role={interactive ? "button" : undefined}
                  tabIndex={interactive ? 0 : undefined}
                  onClick={() => handleActivateEntry(entry)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    setCtxMenu({
                      point: { x: e.clientX, y: e.clientY },
                      entry,
                    });
                  }}
                  onKeyDown={(e) => {
                    if (interactive && (e.key === "Enter" || e.key === " ")) {
                      e.preventDefault();
                      handleActivateEntry(entry);
                    }
                  }}
                  className={`rex-card group flex flex-col overflow-hidden p-2.5 transition-colors ${
                    interactive
                      ? "cursor-pointer hover:border-line-strong"
                      : "opacity-65"
                  }`}
                >
                  <div className="relative flex aspect-video w-full items-center justify-center rounded-control bg-group">
                    {isBusy ? (
                      <SpinnerIcon size={26} className="text-accent" />
                    ) : (
                      renderFileIcon(entry.mediaKind, 32)
                    )}
                    {entry.playable && !isBusy && (
                      <span className="rex-glass absolute flex h-8 w-8 items-center justify-center rounded-full text-fg opacity-0 transition-opacity group-hover:opacity-100">
                        <PlayFillIcon size={13} className="ml-0.5" />
                      </span>
                    )}
                    {ext && (
                      <SpecBadge className="absolute bottom-1.5 right-1.5">
                        {ext}
                      </SpecBadge>
                    )}
                  </div>

                  <div className="mt-2 line-clamp-2 text-[14px] font-medium leading-[18px] text-fg">
                    {entry.name}
                  </div>
                  <div className="mt-1 text-[12px] text-fg-subtle tabular-nums">
                    {entry.isDir
                      ? rf.typeDirectory
                      : formatBytes(entry.sizeBytes) || "0 B"}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Collapsed Breadcrumb Menu */}
      <FloatingMenu
        open={Boolean(ellipsisAnchor)}
        onClose={() => setEllipsisAnchor(null)}
        anchorRect={ellipsisAnchor}
        items={hiddenMiddleSegs.map((seg, idx) => ({
          id: `bc-${idx}`,
          label: seg,
          icon: <FolderIcon size={14} />,
          onSelect: () => navigateToSegments(relSegments.slice(0, idx + 1)),
        }))}
      />

      {/* Entry Context Menu */}
      <FloatingMenu
        open={Boolean(ctxMenu)}
        onClose={() => setCtxMenu(null)}
        point={ctxMenu?.point}
        items={ctxMenuItems}
      />
    </div>
  );
}
