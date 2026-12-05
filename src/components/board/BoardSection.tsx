import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { useEffect, useRef, useState, type DragEvent } from "react";
import {
  AlertCircleIcon,
  AlertTriangleIcon,
  ChevronRightIcon,
  CopyIcon,
  CopyPlusIcon,
  LayoutGridIcon,
  MoreHorizontalIcon,
  PuzzleIcon,
  RefreshIcon,
  SlidersIcon,
  TrashIcon,
} from "@/design-system/icons";
import { BoardSectionErrorBoundary } from "@/components/board/BoardSectionErrorBoundary";
import { BOARD_STYLE_VARIANTS, resolveBoardSource } from "@/components/board/adapters";
import {
  BOARD_STYLE_REGISTRY,
  BoardStyleSkeleton,
} from "@/components/board/styles";
import { StylePickerPopover } from "@/components/board/StylePickerPopover";
import { useBoardSectionData } from "@/components/board/useBoardSectionData";
import { DragHandle } from "@/components/ui/DragHandle";
import { FloatingMenu, type MenuItemSpec } from "@/components/ui/Menu";
import { Button, IconButton, SpecBadge } from "@/components/ui/Primitives";
import { Switch } from "@/components/ui/Switch";
import { dictionaries, fmt } from "@/i18n";
import { openSettingsWindow } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import type {
  BoardItem,
  BoardSectionConfig,
  BoardWidgetStyle,
} from "@/types/phase4";

export interface BoardSectionProps {
  section: BoardSectionConfig;
  editMode?: boolean;
  hideHeader?: boolean;
  isDragging?: boolean;
  busyItemId?: string | null;
  onOpenItem: (item: BoardItem) => void;
  onPlayItem?: (item: BoardItem, fromStart?: boolean) => void;
  onOpenSectionAll: (section: BoardSectionConfig) => void;
  onHideFromResume?: (item: BoardItem) => void;
  onMarkPlayed?: (item: BoardItem) => void;
  onToggleWatchlist?: (item: BoardItem) => void;
  onToggleFavorite?: (item: BoardItem) => void;
  // Edit-mode callbacks
  onUpdateSection?: (patch: Partial<BoardSectionConfig>) => void;
  onConfigureSource?: (section: BoardSectionConfig) => void;
  onDuplicateSection?: (section: BoardSectionConfig) => void;
  onCopyToOtherBoard?: (section: BoardSectionConfig) => void;
  onDeleteSection?: (sectionId: string) => void;
  onKeyboardMove?: (delta: -1 | 1) => void;
  onDragStart?: (e: DragEvent<HTMLDivElement>) => void;
  onDragOver?: (e: DragEvent<HTMLDivElement>) => void;
  onDrop?: (e: DragEvent<HTMLDivElement>) => void;
  onDragEnd?: () => void;
}

/**
 * Unified Home Board section shell & 5-state renderer (Phase 4 UI/UX Spec §3.1–3.2):
 * - Loading skeleton (150ms fade-in matching exact style + variant geometry)
 * - Per-section error boundary + isolated fetch failure retry
 * - Missing / disabled RexScript module guidance card
 * - Empty list handling (auto-hide watch progress in browse mode; always visible in edit mode)
 * - Offline cache badge
 * - Live inline editing frame with DragHandle, inline title, StylePickerPopover, visibility Switch & more menu
 */
export function BoardSection({
  section,
  editMode = false,
  hideHeader = false,
  isDragging = false,
  busyItemId,
  onOpenItem,
  onPlayItem,
  onOpenSectionAll,
  onHideFromResume,
  onMarkPlayed,
  onToggleWatchlist,
  onToggleFavorite,
  onUpdateSection,
  onConfigureSource,
  onDuplicateSection,
  onCopyToOtherBoard,
  onDeleteSection,
  onKeyboardMove,
  onDragStart,
  onDragOver,
  onDrop,
  onDragEnd,
}: BoardSectionProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];

  const shouldFetch = section.visible || editMode;
  const data = useBoardSectionData(section, { enabled: shouldFetch });

  // Delay skeleton visibility by 150ms to prevent flicker on fast cache hits (§3.1)
  const [showSkeleton, setShowSkeleton] = useState(false);
  useEffect(() => {
    if (!data.isLoading) {
      setShowSkeleton(false);
      return;
    }
    const id = window.setTimeout(() => setShowSkeleton(true), 150);
    return () => window.clearTimeout(id);
  }, [data.isLoading]);

  // Style picker popover & more menu state
  const styleBtnRef = useRef<HTMLButtonElement | null>(null);
  const moreBtnRef = useRef<HTMLButtonElement | null>(null);
  const [stylePopOpen, setStylePopOpen] = useState(false);
  const [stylePopRect, setStylePopRect] = useState<DOMRect | null>(null);
  const [moreMenuOpen, setMoreMenuOpen] = useState(false);
  const [moreMenuRect, setMoreMenuRect] = useState<DOMRect | null>(null);

  // Hidden sections are completely omitted in normal browsing mode
  if (!editMode && !section.visible) {
    return null;
  }

  // Auto-hide empty `fullWidthWatchProgress` in normal browsing mode (§3.1)
  if (
    !editMode &&
    section.style === "fullWidthWatchProgress" &&
    !data.isLoading &&
    !data.isError &&
    !data.missingModuleWidgetId &&
    !data.disabledModule &&
    data.items.length === 0
  ) {
    return null;
  }

  const sourceKind = resolveBoardSource(section.source).kind;
  const sourceKindLabel =
    sourceKind === "drivemby"
      ? t.board.editor.sourceDrivemby
      : sourceKind === "rexscript"
        ? t.board.editor.sourceRexscript
        : sourceKind === "savedFilter"
          ? t.board.editor.sourceSavedFilter
          : t.board.editor.sourceSubscriptions;

  const StyleComponent =
    BOARD_STYLE_REGISTRY[section.style] ?? BOARD_STYLE_REGISTRY.fullWidthPoster;

  const moreMenuItems: MenuItemSpec[] = [
    ...(onConfigureSource
      ? [
          {
            id: "config",
            label: t.board.editor.configSource,
            icon: <SlidersIcon size={14} />,
            onSelect: () => onConfigureSource(section),
          },
        ]
      : []),
    ...(onDuplicateSection
      ? [
          {
            id: "duplicate",
            label: t.board.editor.duplicateSection,
            icon: <CopyIcon size={14} />,
            onSelect: () => onDuplicateSection(section),
          },
        ]
      : []),
    ...(onCopyToOtherBoard
      ? [
          {
            id: "copyToOther",
            label: t.board.editor.copyToOtherBoard,
            icon: <CopyPlusIcon size={14} />,
            onSelect: () => onCopyToOtherBoard(section),
          },
        ]
      : []),
    ...(onDeleteSection
      ? [
          {
            id: "delete",
            label: t.board.editor.deleteSection,
            icon: <TrashIcon size={14} />,
            danger: true,
            dividerBefore: true,
            onSelect: () => onDeleteSection(section.sectionId),
          },
        ]
      : []),
  ];

  // Collapsed hidden strip in edit mode (48px translucent single-line strip, §3.2)
  if (editMode && !section.visible) {
    return (
      <div
        draggable
        onDragStart={onDragStart}
        onDragOver={onDragOver}
        onDrop={onDrop}
        onDragEnd={onDragEnd}
        data-testid={`board-section-${section.sectionId}`}
        data-hidden="true"
        className={`rex-page-pad ${isDragging ? "opacity-35" : ""}`}
      >
        <div className="flex h-[48px] items-center justify-between gap-3 rounded-card border border-dashed border-line-strong bg-surface/60 px-3 opacity-70 transition-opacity hover:opacity-100">
          <div className="flex min-w-0 items-center gap-2.5">
            <DragHandle
              itemLabel={section.title}
              isDragging={isDragging}
              announcements={t.sidebar.dragAnnouncements}
              onKeyboardMove={onKeyboardMove}
            />
            <span className="truncate text-[14px] font-medium text-fg-muted">
              {section.title}
            </span>
            <SpecBadge>{sourceKindLabel}</SpecBadge>
            <span className="hidden truncate text-[12px] text-fg-subtle @min-[660px]/main:inline">
              {t.board.editor.hiddenSectionRow}
            </span>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            <Switch
              checked={false}
              ariaLabel={section.title}
              onChange={(v) => onUpdateSection?.({ visible: v })}
            />
            <IconButton
              label={t.board.editor.deleteSection}
              size="sm"
              variant="ghost"
              onClick={() => onDeleteSection?.(section.sectionId)}
            >
              <TrashIcon size={14} className="text-danger" />
            </IconButton>
          </div>
        </div>
      </div>
    );
  }

  // Render section body according to 5-state contract (§3.1)
  const renderBody = () => {
    // State 3: Missing or Disabled RexScript module
    if (data.missingModuleWidgetId || data.disabledModule) {
      const widgetId =
        data.missingModuleWidgetId ?? data.disabledModule?.widgetId ?? "";
      return (
        <div className="rex-page-pad">
          <div
            data-testid="board-section-missing-module"
            className="flex flex-wrap items-center justify-between gap-4 rounded-card border border-warning/35 bg-warning-soft/50 px-5 py-4"
          >
            <div className="flex min-w-0 items-start gap-3">
              <span className="mt-0.5 flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-warning-soft text-warning">
                <AlertTriangleIcon size={18} />
              </span>
              <div className="min-w-0">
                <div className="text-[14px] font-semibold text-fg">
                  {fmt(t.board.editor.missingModuleTitle, { widgetId })}
                </div>
                <div className="mt-0.5 text-[12px] leading-[18px] text-fg-muted">
                  {t.board.editor.missingModuleDesc}
                </div>
              </div>
            </div>
            <div className="flex shrink-0 flex-wrap items-center gap-2">
              <Button
                variant={data.disabledModule ? "primary" : "secondary"}
                size="sm"
                leftIcon={<PuzzleIcon size={14} />}
                onClick={() => void openSettingsWindow("modules")}
              >
                {t.board.editor.gotoModules}
              </Button>
              {editMode && onDeleteSection && (
                <Button
                  variant="danger"
                  size="sm"
                  onClick={() => onDeleteSection(section.sectionId)}
                >
                  {t.board.editor.removeSection}
                </Button>
              )}
            </div>
          </div>
        </div>
      );
    }

    // State 1: Loading skeleton
    if (data.isLoading) {
      if (!showSkeleton) {
        return <div className="h-[120px]" />;
      }
      return (
        <BoardStyleSkeleton style={section.style} variant={section.variant} />
      );
    }

    // State 2: Single-section load error
    if (data.isError) {
      const errMsg = data.error
        ? getLocalizedErrorMessage(parseAppError(data.error), locale)
        : t.home.sectionError;
      return (
        <div className="rex-page-pad">
          <div
            data-testid="board-section-error"
            className="flex min-h-[120px] items-center justify-between gap-4 rounded-card border border-line bg-surface px-5 py-4"
          >
            <div className="flex min-w-0 items-center gap-3">
              <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-danger-soft text-danger">
                <AlertCircleIcon size={18} />
              </span>
              <div className="min-w-0">
                <div className="truncate text-[14px] font-semibold text-fg">
                  {section.title}
                </div>
                <div className="mt-0.5 truncate text-[12px] text-fg-muted">
                  {errMsg}
                </div>
              </div>
            </div>
            <Button
              variant="secondary"
              size="sm"
              leftIcon={<RefreshIcon size={14} />}
              onClick={data.refetch}
            >
              {t.common.retry}
            </Button>
          </div>
        </div>
      );
    }

    // State 4: Empty list
    if (data.items.length === 0) {
      return (
        <div className="rex-page-pad">
          <div className="flex h-[88px] items-center justify-between gap-4 rounded-card border border-line bg-surface px-5">
            <span className="text-[14px] text-fg-muted">
              {t.board.editor.emptySection}
            </span>
            <Button
              variant="ghost"
              size="sm"
              leftIcon={<RefreshIcon size={14} />}
              onClick={data.refetch}
            >
              {t.common.refresh}
            </Button>
          </div>
        </div>
      );
    }

    // Normal rendered style widget
    return (
      <StyleComponent
        items={data.items}
        section={section}
        locale={locale}
        variant={section.variant}
        busyItemId={busyItemId}
        onOpenItem={onOpenItem}
        onPlayItem={onPlayItem}
        onOpenSectionAll={() => onOpenSectionAll(section)}
        onHideFromResume={onHideFromResume}
        onMarkPlayed={onMarkPlayed}
        onToggleWatchlist={onToggleWatchlist}
        onToggleFavorite={onToggleFavorite}
      />
    );
  };

  const showBrowseHeader =
    !editMode &&
    !hideHeader &&
    (section.style !== "banner" ||
      data.isError ||
      Boolean(data.missingModuleWidgetId) ||
      Boolean(data.disabledModule));

  const showSeeAll =
    section.style === "posterCollage" ||
    data.items.length > 0;

  const variantMeta = BOARD_STYLE_VARIANTS[section.style];
  const currentVariantKey = variantMeta.options.find(
    (o) => o.value === (section.variant ?? variantMeta.defaultVariant),
  )?.labelKey;
  const styleBtnLabel = currentVariantKey
    ? `${t.board.styles[section.style].label} · ${t.board.variants[currentVariantKey]}`
    : t.board.styles[section.style].label;

  return (
    <section
      draggable={editMode}
      onDragStart={editMode ? onDragStart : undefined}
      onDragOver={editMode ? onDragOver : undefined}
      onDrop={editMode ? onDrop : undefined}
      onDragEnd={editMode ? onDragEnd : undefined}
      data-testid={`board-section-${section.sectionId}`}
      className={`relative ${
        editMode
          ? `mx-3 rounded-panel border-2 border-dashed border-line-strong bg-surface/40 py-3 transition-colors duration-[140ms] hover:border-accent focus-within:border-accent @min-[660px]/main:mx-5 ${
              isDragging ? "opacity-35" : ""
            }`
          : ""
      }`}
    >
      {/* Edit-mode inline toolbar (§3.2) */}
      {editMode && (
        <div className="rex-page-pad mb-3 flex flex-wrap items-center justify-between gap-2.5 border-b border-line pb-2.5">
          <div className="flex min-w-0 flex-1 items-center gap-2">
            <DragHandle
              itemLabel={section.title}
              isDragging={isDragging}
              announcements={t.sidebar.dragAnnouncements}
              onKeyboardMove={onKeyboardMove}
              data-testid={`section-drag-${section.sectionId}`}
            />
            <input
              type="text"
              value={section.title}
              placeholder={t.board.editor.sectionTitlePlaceholder}
              onChange={(e) =>
                onUpdateSection?.({ title: e.target.value })
              }
              className="h-8 min-w-[140px] max-w-[260px] flex-1 rounded-control border border-line bg-surface px-2.5 text-[14px] font-semibold text-fg transition-colors focus:border-accent focus:outline-none"
            />
            <SpecBadge>{sourceKindLabel}</SpecBadge>
          </div>

          <div className="flex shrink-0 flex-wrap items-center gap-2">
            <button
              ref={styleBtnRef}
              type="button"
              data-testid={`section-style-btn-${section.sectionId}`}
              onClick={() => {
                setStylePopRect(
                  styleBtnRef.current?.getBoundingClientRect() ?? null,
                );
                setStylePopOpen((v) => !v);
              }}
              className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-control border border-line bg-surface px-2.5 text-[12px] font-medium text-fg transition-colors hover:border-line-strong hover:bg-group"
            >
              <LayoutGridIcon size={14} className="text-accent" />
              <span className="max-w-[190px] truncate">{styleBtnLabel}</span>
            </button>

            <Switch
              checked={section.visible}
              ariaLabel={section.title}
              onChange={(v) => onUpdateSection?.({ visible: v })}
            />

            <IconButton
              ref={moreBtnRef}
              label={t.common.more}
              size="sm"
              variant="surface"
              onClick={() => {
                setMoreMenuRect(
                  moreBtnRef.current?.getBoundingClientRect() ?? null,
                );
                setMoreMenuOpen(true);
              }}
            >
              <MoreHorizontalIcon size={15} />
            </IconButton>
          </div>
        </div>
      )}

      {/* Standard Browse Section Header (28px height, mb-3, §3.1) */}
      {showBrowseHeader && (
        <div className="rex-page-pad mb-3 flex min-h-[28px] items-center justify-between gap-3">
          <div className="flex min-w-0 items-center gap-2">
            <button
              type="button"
              onClick={() => onOpenSectionAll(section)}
              className="truncate text-left text-[20px] font-semibold leading-[28px] text-fg transition-colors hover:text-accent cursor-pointer"
            >
              {section.title}
            </button>
            {section.subtitle && (
              <span className="hidden truncate text-[12px] text-fg-subtle @min-[660px]/main:inline">
                {section.subtitle}
              </span>
            )}
            {data.isCached && (
              <SpecBadge tone="warning">{t.board.editor.cachedBadge}</SpecBadge>
            )}
          </div>

          {showSeeAll && (
            <Button
              variant="ghost"
              size="sm"
              rightIcon={<ChevronRightIcon size={14} />}
              onClick={() => onOpenSectionAll(section)}
            >
              {t.common.seeAll}
            </Button>
          )}
        </div>
      )}

      {/* Error-bounded Style Renderer */}
      <BoardSectionErrorBoundary
        sectionTitle={section.title}
        onRetry={data.refetch}
      >
        {renderBody()}
      </BoardSectionErrorBoundary>

      {/* Style & Variant Glass Popover */}
      <StylePickerPopover
        open={stylePopOpen}
        anchorRect={stylePopRect}
        style={section.style}
        variant={section.variant}
        onSelect={(nextStyle: BoardWidgetStyle, nextVariant?: string) => {
          onUpdateSection?.({ style: nextStyle, variant: nextVariant });
        }}
        onClose={() => setStylePopOpen(false)}
      />

      {/* Section More Menu */}
      <FloatingMenu
        open={moreMenuOpen}
        onClose={() => setMoreMenuOpen(false)}
        anchorRect={moreMenuRect}
        align="right"
        items={moreMenuItems}
      />
    </section>
  );
}
