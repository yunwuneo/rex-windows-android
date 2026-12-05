import { homeBoardLockBlocksEdit } from "@/components/board/homeBoardLock";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  BookmarkIcon,
  FilterIcon,
  RotateCcwIcon,
} from "@/design-system/icons";
import { getDefaultVariantForStyle } from "@/components/board/adapters";
import { Dialog } from "@/components/ui/Dialog";
import {
  Button,
  Chip,
  TextField,
} from "@/components/ui/Primitives";
import { Select } from "@/components/ui/Select";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { boardUpdate } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { hasActiveSearchFilters } from "@/stores/searchStore";
import { useToastStore } from "@/stores/toastStore";
import {
  ALL_BOARD_WIDGET_STYLES,
  type BoardSectionConfig,
  type BoardWidgetStyle,
  type SavedFilterPreset,
  type SavedFilterSnapshot,
} from "@/types/phase4";

const GENRE_OPTIONS = [
  "Action",
  "Adventure",
  "Animation",
  "Comedy",
  "Crime",
  "Documentary",
  "Drama",
  "Fantasy",
  "Horror",
  "Mystery",
  "Romance",
  "Sci-Fi",
  "Thriller",
];

const REGION_OPTIONS = [
  { value: "", labelZh: "全部地区", labelEn: "All Regions" },
  { value: "CN", labelZh: "中国大陆", labelEn: "China" },
  { value: "US", labelZh: "美国", labelEn: "United States" },
  { value: "JP", labelZh: "日本", labelEn: "Japan" },
  { value: "KR", labelZh: "韩国", labelEn: "South Korea" },
  { value: "GB", labelZh: "英国", labelEn: "United Kingdom" },
  { value: "HK", labelZh: "中国香港", labelEn: "Hong Kong" },
  { value: "TW", labelZh: "中国台湾", labelEn: "Taiwan" },
  { value: "FR", labelZh: "法国", labelEn: "France" },
];

const LANG_OPTIONS = [
  { value: "", labelZh: "全部语言", labelEn: "All Languages" },
  { value: "zh", labelZh: "中文", labelEn: "Chinese" },
  { value: "en", labelZh: "英语", labelEn: "English" },
  { value: "ja", labelZh: "日语", labelEn: "Japanese" },
  { value: "ko", labelZh: "韩语", labelEn: "Korean" },
  { value: "fr", labelZh: "法语", labelEn: "French" },
];

const YEAR_PRESETS = [
  { value: "", labelKey: "all" as const },
  { value: "2026", label: "2026" },
  { value: "2025", label: "2025" },
  { value: "2024", label: "2024" },
  { value: "2020-2026", label: "2020s" },
  { value: "2010-2019", label: "2010s" },
  { value: "2000-2009", label: "2000s" },
  { value: "custom", labelKey: "custom" as const },
];

function countActiveFilters(f: SavedFilterSnapshot): number {
  let n = 0;
  if (f.mediaType && f.mediaType !== "all") n++;
  if (f.yearPreset || f.yearFrom || f.yearTo) n++;
  if (f.region) n++;
  if (f.language) n++;
  if (f.genres && f.genres.length > 0) n++;
  if (f.studio?.trim()) n++;
  if (f.customId?.trim()) n++;
  if (f.sortBy && f.sortBy !== "popularity") n++;
  return n;
}

export interface SearchFilterBarProps {
  draftFilters: SavedFilterSnapshot;
  committedFilters: SavedFilterSnapshot;
  committedQuery: string;
  selectedSourceIds: string[];
  supportsRegionLanguage?: boolean;
  panelOpen: boolean;
  onPanelOpenChange: (open: boolean) => void;
  onUpdateDraft: (patch: Partial<SavedFilterSnapshot>) => void;
  onApplyDraft: () => void;
  onCancelDraft: () => void;
  onResetDraft: () => void;
  onResetAll: () => void;
}

/**
 * Responsive Search Filter Bar & Drawer (Phase 4 UI/UX Spec §5.4):
 * - `@min-[660px]/main`: compact inline filter controls + "More Filters" glass popover
 * - `<660px`: single "Filters (N)" button opening full filter drawer Dialog
 * - Strict `draftFilters` vs `committedFilters` separation (Reset / Cancel / Apply)
 * - "Save Filter as Home Section" dialog writing to `savedFilters` & target `HomeBoardDto`
 */
export function SearchFilterBar({
  draftFilters,
  committedFilters,
  committedQuery,
  selectedSourceIds,
  supportsRegionLanguage = true,
  panelOpen,
  onPanelOpenChange,
  onUpdateDraft,
  onApplyDraft,
  onCancelDraft,
  onResetDraft,
  onResetAll,
}: SearchFilterBarProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);

  const activeEnvId = useEnvironmentStore((s) => s.activeEnvironmentId);
  const boardsByEnv = useEnvironmentStore((s) => s.boardsByEnv);
  const upsertBoardLocal = useEnvironmentStore((s) => s.upsertBoardLocal);
  const addSavedFilter = useEnvironmentStore((s) => s.addSavedFilter);

  const editableBoards = (boardsByEnv[activeEnvId] ?? []).filter(
    (b) => b.sourceType === "custom" && !b.locked,
  );

  const moreBtnRef = useRef<HTMLButtonElement | null>(null);
  const popRef = useRef<HTMLDivElement | null>(null);
  const [popPos, setPopPos] = useState({ left: 16, top: 120 });
  const [narrowDrawerOpen, setNarrowDrawerOpen] = useState(false);

  // Save filter as Home section dialog state
  const [saveOpen, setSaveOpen] = useState(false);
  const [saveTitle, setSaveTitle] = useState("");
  const [saveBoardId, setSaveBoardId] = useState("");
  const [saveStyle, setSaveStyle] =
    useState<BoardWidgetStyle>("fullWidthPoster");
  const [savingFilter, setSavingFilter] = useState(false);

  const activeCount = countActiveFilters(committedFilters);
  const canSaveAsSection = hasActiveSearchFilters(committedFilters);

  useLayoutEffect(() => {
    if (!panelOpen || !moreBtnRef.current) return;
    const rect = moreBtnRef.current.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const w = 440;
    const h = Math.min(popRef.current?.getBoundingClientRect().height ?? 420, 480);
    let left = rect.left;
    if (left + w > vw - 12) left = Math.max(12, vw - w - 12);
    let top = rect.bottom + 8;
    if (top + h > vh - 12 && rect.top - h - 8 >= 12) {
      top = rect.top - h - 8;
    }
    setPopPos({ left, top });
  }, [panelOpen]);

  useEffect(() => {
    if (!panelOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest?.('[role="listbox"]')) return;
      if (
        popRef.current?.contains(target) ||
        moreBtnRef.current?.contains(target)
      ) {
        return;
      }
      // Clicking outside discards uncommitted draft edits cleanly
      onCancelDraft();
      onPanelOpenChange(false);
    };
    window.addEventListener("mousedown", onPointerDown, true);
    return () => window.removeEventListener("mousedown", onPointerDown, true);
  }, [panelOpen, onCancelDraft, onPanelOpenChange]);

  const handleYearPresetChange = (val: string) => {
    if (val === "") {
      onUpdateDraft({ yearPreset: "", yearFrom: null, yearTo: null });
    } else if (val === "custom") {
      onUpdateDraft({ yearPreset: "custom" });
    } else if (val.includes("-")) {
      const [from, to] = val.split("-").map(Number);
      onUpdateDraft({ yearPreset: val, yearFrom: from, yearTo: to });
    } else {
      const y = Number(val);
      onUpdateDraft({ yearPreset: val, yearFrom: y, yearTo: y });
    }
  };

  const toggleGenre = (genre: string) => {
    const cur = draftFilters.genres ?? [];
    const next = cur.includes(genre)
      ? cur.filter((g) => g !== genre)
      : [...cur, genre];
    onUpdateDraft({ genres: next });
  };

  const openSaveDialog = () => {
    if (homeBoardLockBlocksEdit()) return;
    const parts = [
      committedQuery.trim() || null,
      committedFilters.mediaType && committedFilters.mediaType !== "all"
        ? committedFilters.mediaType === "movie"
          ? t.search.filters.typeMovie
          : t.search.filters.typeTv
        : null,
      ...(committedFilters.genres ?? []).slice(0, 2),
      committedFilters.yearPreset && committedFilters.yearPreset !== "custom"
        ? committedFilters.yearPreset
        : null,
    ].filter(Boolean);
    setSaveTitle(parts.join(" · ") || t.board.editor.sourceSavedFilter);
    setSaveBoardId(editableBoards[0]?.id ?? "");
    setSaveStyle("fullWidthPoster");
    setSaveOpen(true);
  };

  const handleConfirmSaveFilter = async () => {
    if (homeBoardLockBlocksEdit()) return;
    const target =
      editableBoards.find((b) => b.id === saveBoardId) ?? editableBoards[0];
    if (!target) return;

    const label = saveTitle.trim() || t.board.editor.sourceSavedFilter;
    const now = Date.now();
    const filterId = `flt-${now}-${Math.random().toString(36).slice(2, 6)}`;
    const snapshot: SavedFilterSnapshot = {
      ...committedFilters,
      keyword: committedQuery.trim() || undefined,
      sourceIds: selectedSourceIds,
    };
    const preset: SavedFilterPreset = {
      id: filterId,
      label,
      query: snapshot,
      createdAt: now,
      modifiedAt: now,
    };

    setSavingFilter(true);
    try {
      addSavedFilter(preset);
      const newSec: BoardSectionConfig = {
        sectionId: `sec-${now}-${Math.random().toString(36).slice(2, 6)}`,
        title: label,
        style: saveStyle,
        variant: getDefaultVariantForStyle(saveStyle),
        visible: true,
        maxItems: 24,
        source: {
          kind: "savedFilter",
          filterId,
          label,
          query: snapshot,
        },
      };
      const nextSections = [...target.sections, newSec];
      const updated = await boardUpdate({
        boardId: target.id,
        sections: nextSections,
        expectedRev: target.rev,
      });
      upsertBoardLocal({ ...target, ...updated, sections: nextSections });
      pushToast({
        message: fmt(t.search.filterSavedToast, { name: target.name }),
        tone: "success",
      });
      setSaveOpen(false);
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setSavingFilter(false);
    }
  };

  const renderFilterFormBody = () => (
    <div className="space-y-4">
      <div className="grid grid-cols-2 gap-3">
        {/* Type */}
        <div className="space-y-1">
          <label className="text-[12px] font-medium text-fg-muted">
            {t.search.filters.type}
          </label>
          <Select<"all" | "movie" | "tv">
            size="sm"
            className="w-full"
            value={draftFilters.mediaType ?? "all"}
            onChange={(v) => {
              const patch: Partial<SavedFilterSnapshot> = { mediaType: v };
              if (v === "tv" && draftFilters.sortBy === "revenue") {
                patch.sortBy = "popularity";
              }
              onUpdateDraft(patch);
            }}
            options={[
              { value: "all", label: t.search.filters.typeAll },
              { value: "movie", label: t.search.filters.typeMovie },
              { value: "tv", label: t.search.filters.typeTv },
            ]}
          />
        </div>

        {/* Sort */}
        <div className="space-y-1">
          <label className="text-[12px] font-medium text-fg-muted">
            {t.search.filters.sort}
          </label>
          <Select
            size="sm"
            className="w-full"
            value={draftFilters.sortBy ?? "popularity"}
            onChange={(v) => onUpdateDraft({ sortBy: v })}
            options={[
              { value: "popularity", label: t.search.filters.sortPopularity },
              { value: "rating", label: t.search.filters.sortRating },
              { value: "votes", label: t.search.filters.sortVotes },
              { value: "releaseDate", label: t.search.filters.sortReleaseDate },
              {
                value: "revenue",
                label: t.search.filters.sortRevenue,
                disabled: draftFilters.mediaType === "tv",
              },
            ]}
          />
        </div>

        {/* Year preset */}
        <div className="space-y-1">
          <label className="text-[12px] font-medium text-fg-muted">
            {t.search.filters.year}
          </label>
          <Select
            size="sm"
            className="w-full"
            value={draftFilters.yearPreset ?? ""}
            onChange={handleYearPresetChange}
            options={YEAR_PRESETS.map((yp) => ({
              value: yp.value,
              label:
                yp.labelKey === "all"
                  ? t.search.filters.yearAll
                  : yp.labelKey === "custom"
                    ? t.search.filters.yearCustom
                    : yp.label!,
            }))}
          />
        </div>

        {/* Region */}
        <div
          className="space-y-1"
          title={
            !supportsRegionLanguage
              ? t.search.filters.unsupportedBySource
              : undefined
          }
        >
          <label className="text-[12px] font-medium text-fg-muted">
            {t.search.filters.region}
          </label>
          <Select
            size="sm"
            className="w-full"
            disabled={!supportsRegionLanguage}
            value={draftFilters.region ?? ""}
            onChange={(v) => onUpdateDraft({ region: v })}
            options={REGION_OPTIONS.map((r) => ({
              value: r.value,
              label: locale === "zh-Hans" ? r.labelZh : r.labelEn,
            }))}
          />
        </div>

        {/* Language */}
        <div
          className="space-y-1"
          title={
            !supportsRegionLanguage
              ? t.search.filters.unsupportedBySource
              : undefined
          }
        >
          <label className="text-[12px] font-medium text-fg-muted">
            {t.search.filters.language}
          </label>
          <Select
            size="sm"
            className="w-full"
            disabled={!supportsRegionLanguage}
            value={draftFilters.language ?? ""}
            onChange={(v) => onUpdateDraft({ language: v })}
            options={LANG_OPTIONS.map((l) => ({
              value: l.value,
              label: locale === "zh-Hans" ? l.labelZh : l.labelEn,
            }))}
          />
        </div>

        {/* Studio / Platform */}
        <TextField
          label={t.search.filters.studio}
          value={draftFilters.studio ?? ""}
          onChange={(e) => onUpdateDraft({ studio: e.target.value })}
        />
      </div>

      {/* Custom year range inputs */}
      {draftFilters.yearPreset === "custom" && (
        <div className="grid grid-cols-2 gap-3">
          <TextField
            label={t.search.filters.yearFrom}
            type="number"
            value={draftFilters.yearFrom ?? ""}
            placeholder="1990"
            onChange={(e) =>
              onUpdateDraft({
                yearFrom: e.target.value ? Number(e.target.value) : null,
              })
            }
          />
          <TextField
            label={t.search.filters.yearTo}
            type="number"
            value={draftFilters.yearTo ?? ""}
            placeholder="2026"
            onChange={(e) =>
              onUpdateDraft({
                yearTo: e.target.value ? Number(e.target.value) : null,
              })
            }
          />
        </div>
      )}

      {/* Multi-select Genres */}
      <div className="space-y-1.5">
        <label className="text-[12px] font-medium text-fg-muted">
          {t.search.filters.genres}
        </label>
        <div className="flex flex-wrap gap-1.5">
          {GENRE_OPTIONS.map((g) => {
            const active = (draftFilters.genres ?? []).includes(g);
            return (
              <Chip key={g} active={active} onClick={() => toggleGenre(g)}>
                {g}
              </Chip>
            );
          })}
        </div>
      </div>

      {/* Custom ID */}
      <TextField
        label={t.search.filters.customId}
        value={draftFilters.customId ?? ""}
        placeholder={t.search.filters.customIdPlaceholder}
        onChange={(e) => onUpdateDraft({ customId: e.target.value })}
      />
    </div>
  );

  return (
    <>
      <div className="flex flex-wrap items-center gap-2">
        {/* Desktop (>=660px): compact inline controls + More Filters popover trigger */}
        <div className="hidden items-center gap-2 @min-[660px]/main:flex">
          <button
            ref={moreBtnRef}
            type="button"
            data-testid="search-filter-trigger"
            aria-expanded={panelOpen}
            onClick={() => onPanelOpenChange(!panelOpen)}
            className={`inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-control border px-3 text-[12px] font-medium tabular-nums transition-colors duration-[140ms] ${
              activeCount > 0 || panelOpen
                ? "border-accent bg-accent-soft/60 text-accent"
                : "border-line bg-surface text-fg hover:border-line-strong hover:bg-group"
            }`}
          >
            <FilterIcon size={13} />
            <span>
              {activeCount > 0
                ? `${t.search.filterBtn} (${activeCount})`
                : t.search.filterBtn}
            </span>
          </button>

          {activeCount > 0 && (
            <Button
              variant="ghost"
              size="sm"
              leftIcon={<RotateCcwIcon size={13} />}
              onClick={onResetAll}
            >
              {t.search.resetFilters}
            </Button>
          )}
        </div>

        {/* Narrow (<660px): single Filter drawer button */}
        <div className="flex items-center gap-2 @min-[660px]/main:hidden">
          <button
            type="button"
            data-testid="search-filter-drawer-btn"
            onClick={() => setNarrowDrawerOpen(true)}
            className={`inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-control border px-3 text-[12px] font-medium tabular-nums transition-colors ${
              activeCount > 0
                ? "border-accent bg-accent-soft/60 text-accent"
                : "border-line bg-surface text-fg hover:border-line-strong"
            }`}
          >
            <FilterIcon size={13} />
            <span>
              {activeCount > 0
                ? `${t.search.filterBtn} (${activeCount})`
                : t.search.filterBtn}
            </span>
          </button>
        </div>

        {/* Save Filter as Home Section button (when filters are active) */}
        {canSaveAsSection && (
          <Button
            variant="secondary"
            size="sm"
            leftIcon={<BookmarkIcon size={13} />}
            onClick={openSaveDialog}
            data-testid="search-save-filter-btn"
          >
            {t.search.saveAsHomeSection}
          </Button>
        )}
      </div>

      {/* Desktop Glass Filter Popover (strict draft / commit separation) */}
      {panelOpen &&
        createPortal(
          <div
            ref={popRef}
            role="dialog"
            aria-label={t.search.moreFilters}
            data-testid="search-filter-popover"
            className="rex-glass rex-popover-in fixed z-[75] flex max-h-[min(520px,calc(100vh-32px))] w-[min(440px,calc(100vw-24px))] flex-col overflow-hidden rounded-panel text-fg"
            style={{ left: popPos.left, top: popPos.top }}
          >
            <div className="rex-scroll flex-1 p-4">
              {renderFilterFormBody()}
            </div>
            <div className="flex shrink-0 items-center justify-between gap-2 border-t border-line bg-surface/60 px-4 py-3">
              <Button
                variant="ghost"
                size="sm"
                onClick={onResetDraft}
                data-testid="filter-reset-btn"
              >
                {t.search.resetFilters}
              </Button>
              <div className="flex items-center gap-2">
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => {
                    onCancelDraft();
                    onPanelOpenChange(false);
                  }}
                  data-testid="filter-cancel-btn"
                >
                  {t.search.cancelFilters}
                </Button>
                <Button
                  variant="primary"
                  size="sm"
                  onClick={() => {
                    onApplyDraft();
                    onPanelOpenChange(false);
                  }}
                  data-testid="filter-apply-btn"
                >
                  {t.search.applyFilters}
                </Button>
              </div>
            </div>
          </div>,
          document.body,
        )}

      {/* Narrow Screen (<660px) Filter Drawer Dialog */}
      <Dialog
        open={narrowDrawerOpen}
        onClose={() => {
          onCancelDraft();
          setNarrowDrawerOpen(false);
        }}
        title={t.search.moreFilters}
        width={480}
        footer={
          <>
            <Button variant="ghost" size="sm" onClick={onResetDraft}>
              {t.search.resetFilters}
            </Button>
            <div className="flex items-center gap-2">
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  onCancelDraft();
                  setNarrowDrawerOpen(false);
                }}
              >
                {t.search.cancelFilters}
              </Button>
              <Button
                variant="primary"
                size="sm"
                onClick={() => {
                  onApplyDraft();
                  setNarrowDrawerOpen(false);
                }}
              >
                {t.search.applyFilters}
              </Button>
            </div>
          </>
        }
      >
        {renderFilterFormBody()}
      </Dialog>

      {/* Save Filter as Home Section Dialog (§5.4) */}
      <Dialog
        open={saveOpen}
        onClose={() => setSaveOpen(false)}
        title={t.search.saveFilterTitle}
        width={480}
        busy={savingFilter}
        footer={
          <>
            <Button
              variant="ghost"
              size="sm"
              disabled={savingFilter}
              onClick={() => setSaveOpen(false)}
            >
              {t.common.cancel}
            </Button>
            <Button
              variant="primary"
              size="sm"
              loading={savingFilter}
              disabled={editableBoards.length === 0}
              onClick={() => void handleConfirmSaveFilter()}
              data-testid="save-filter-confirm-btn"
            >
              {t.common.save}
            </Button>
          </>
        }
      >
        <div className="space-y-4">
          <TextField
            label={t.search.saveFilterName}
            value={saveTitle}
            onChange={(e) => setSaveTitle(e.target.value)}
          />
          <div className="space-y-1.5">
            <label className="text-[14px] font-medium text-fg">
              {t.search.saveFilterTargetBoard}
            </label>
            <Select
              value={saveBoardId}
              onChange={setSaveBoardId}
              className="w-full"
              options={editableBoards.map((b) => ({
                value: b.id,
                label: b.name,
              }))}
            />
          </div>
          <div className="space-y-1.5">
            <label className="text-[14px] font-medium text-fg">
              {t.search.saveFilterStyle}
            </label>
            <Select<BoardWidgetStyle>
              value={saveStyle}
              onChange={setSaveStyle}
              className="w-full"
              options={ALL_BOARD_WIDGET_STYLES.map((st) => ({
                value: st,
                label: t.board.styles[st].label,
              }))}
            />
          </div>
        </div>
      </Dialog>
    </>
  );
}
