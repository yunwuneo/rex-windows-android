import { useEffect, useMemo, useState } from "react";
import {
  BookmarkIcon,
  ClockIcon,
  FilmIcon,
  FilterIcon,
  HeartIcon,
  PlayFillIcon,
  PuzzleIcon,
  StackIcon,
  TvIcon,
} from "@/design-system/icons";
import {
  getDefaultVariantForStyle,
  getRecommendedStyleForPreset,
  resolveBoardSource,
} from "@/components/board/adapters";
import {
  buildInitialParamValues,
  ParamForm,
} from "@/components/board/ParamForm";
import { Dialog } from "@/components/ui/Dialog";
import {
  Button,
  InlineBanner,
  SegmentedControl,
  SpecBadge,
  TextField,
} from "@/components/ui/Primitives";
import { Select } from "@/components/ui/Select";
import { useRexScriptModules } from "@/data/hooks";
import { dictionaries } from "@/i18n";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import {
  ALL_BOARD_WIDGET_STYLES,
  type BoardSectionConfig,
  type BoardWidgetStyle,
  type DrivembyBoardPreset,
} from "@/types/phase4";
import type { InstalledModuleDto, ModuleDeclDto } from "@/types/rexscript";

type AddTab = "drivemby" | "rexscript" | "savedFilter";
const EMPTY_MODULES: InstalledModuleDto[] = [];

const DRIVEMBY_PRESETS: Array<{
  preset: DrivembyBoardPreset;
  icon: typeof FilmIcon;
}> = [
  { preset: "resume", icon: PlayFillIcon },
  { preset: "nextUp", icon: ClockIcon },
  { preset: "latest", icon: FilmIcon },
  { preset: "movies", icon: FilmIcon },
  { preset: "tvshows", icon: TvIcon },
  { preset: "boxsets", icon: StackIcon },
  { preset: "watchlist", icon: BookmarkIcon },
  { preset: "favorites", icon: HeartIcon },
];

export interface AddSectionDialogProps {
  open: boolean;
  editingSection?: BoardSectionConfig | null;
  onClose: () => void;
  onConfirm: (section: BoardSectionConfig) => void;
}

/**
 * 640px 3-tab Add / Configure Section Dialog (Phase 4 UI/UX Spec §3.2):
 * - Tab 1: Drivemby library presets (auto-recommends default style)
 * - Tab 2: Enabled RexScript list modules + `ParamItemDto` form
 * - Tab 3: Saved Search Filter presets
 */
export function AddSectionDialog({
  open,
  editingSection,
  onClose,
  onConfirm,
}: AddSectionDialogProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const { data: modules = EMPTY_MODULES } = useRexScriptModules();
  const savedFilters = useEnvironmentStore((s) => s.savedFilters);

  const listModules = useMemo(
    () =>
      modules.filter(
        (m) => !m.isDisabled && m.metadata.modules && m.metadata.modules.length > 0,
      ),
    [modules],
  );

  const [tab, setTab] = useState<AddTab>("drivemby");
  const [preset, setPreset] = useState<DrivembyBoardPreset>("latest");
  const [selectedInstallId, setSelectedInstallId] = useState<string>("");
  const [selectedModuleId, setSelectedModuleId] = useState<string>("");
  const [paramValues, setParamValues] = useState<Record<string, string>>({});
  const [selectedFilterId, setSelectedFilterId] = useState<string>("");

  const [keepOriginalModuleSource, setKeepOriginalModuleSource] = useState(false);
  const [title, setTitle] = useState("");
  const [style, setStyle] = useState<BoardWidgetStyle>("fullWidthPoster");

  const activeInstalled: InstalledModuleDto | undefined = useMemo(
    () =>
      keepOriginalModuleSource ? undefined : (
        listModules.find((m) => m.installId === selectedInstallId) ?? listModules[0]
      ),
    [keepOriginalModuleSource, listModules, selectedInstallId],
  );

  const activeEntry: ModuleDeclDto | undefined = useMemo(
    () =>
      activeInstalled?.metadata.modules.find((e) => e.id === selectedModuleId) ??
      activeInstalled?.metadata.modules[0],
    [activeInstalled, selectedModuleId],
  );

  useEffect(() => {
    if (!open) return;
    setKeepOriginalModuleSource(false);
    if (editingSection) {
      setTitle(editingSection.title);
      setStyle(editingSection.style);
      const src = resolveBoardSource(editingSection.source);
      if (src.kind === "drivemby" && src.preset !== "items") {
        setTab("drivemby");
        setPreset(src.preset);
      } else if (src.kind === "rexscript") {
        setTab("rexscript");
        const found =
          modules.find((m) => m.installId === src.installId) ??
          listModules.find((m) => m.widgetId === src.widgetId);
        const entry = found?.isDisabled ? undefined : found?.metadata.modules.find((e) => e.id === src.moduleId);
        if (found && entry) {
          setSelectedInstallId(found.installId);
          setSelectedModuleId(entry.id);
          setParamValues(buildInitialParamValues(entry.params, src.params));
        } else {
          setKeepOriginalModuleSource(true);
          setSelectedInstallId("");
          setSelectedModuleId("");
          setParamValues({});
        }
      } else if (src.kind === "savedFilter") {
        setTab("savedFilter");
        setSelectedFilterId(src.filterId);
      }
      return;
    }

    // Fresh add state
    setTab("drivemby");
    setPreset("latest");
    setTitle(t.board.addDialog.presets.latest);
    setStyle(getRecommendedStyleForPreset("latest").style);
    if (listModules[0]) {
      setSelectedInstallId(listModules[0].installId);
      const firstEntry = listModules[0].metadata.modules[0];
      setSelectedModuleId(firstEntry?.id ?? "");
      setParamValues(buildInitialParamValues(firstEntry?.params));
    }
    if (savedFilters[0]) {
      setSelectedFilterId(savedFilters[0].id);
    }
  }, [open, editingSection, modules, listModules, savedFilters, t.board.addDialog.presets.latest]);

  const handleSelectPreset = (p: DrivembyBoardPreset) => {
    setPreset(p);
    if (!editingSection) {
      setTitle(t.board.addDialog.presets[p]);
      setStyle(getRecommendedStyleForPreset(p).style);
    }
  };

  const handleSelectModule = (mod: InstalledModuleDto) => {
    setKeepOriginalModuleSource(false);
    setSelectedInstallId(mod.installId);
    const first = mod.metadata.modules[0];
    setSelectedModuleId(first?.id ?? "");
    setParamValues(buildInitialParamValues(first?.params));
    if (!editingSection && first) {
      setTitle(first.title || mod.title);
      setStyle("fullWidthPoster");
    }
  };

  const handleSelectEntry = (entry: ModuleDeclDto) => {
    setSelectedModuleId(entry.id);
    setParamValues(buildInitialParamValues(entry.params));
    if (!editingSection) {
      setTitle(entry.title);
    }
  };

  const canSubmit =
    tab === "drivemby" ||
    (tab === "rexscript" && (keepOriginalModuleSource || Boolean(activeInstalled && activeEntry))) ||
    (tab === "savedFilter" &&
      Boolean(savedFilters.find((f) => f.id === selectedFilterId)));

  const handleSubmit = () => {
    const id =
      editingSection?.sectionId ??
      `sec-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    const defaultVar = getDefaultVariantForStyle(style);
    const resolvedVariant =
      editingSection && editingSection.style === style
        ? editingSection.variant
        : defaultVar;

    if (tab === "drivemby") {
      onConfirm({
        sectionId: id,
        title: title.trim() || t.board.addDialog.presets[preset],
        style,
        variant: resolvedVariant,
        visible: editingSection?.visible ?? true,
        maxItems: editingSection?.maxItems ?? 24,
        source: { kind: "drivemby", preset },
      });
      onClose();
      return;
    }

    if (tab === "rexscript" && keepOriginalModuleSource && editingSection) {
      onConfirm({ ...editingSection, title: title.trim() || editingSection.title, style, variant: resolvedVariant });
      onClose();
      return;
    }

    if (tab === "rexscript" && activeInstalled && activeEntry) {
      onConfirm({
        sectionId: id,
        title: title.trim() || activeEntry.title || activeInstalled.title,
        style,
        variant: resolvedVariant,
        visible: editingSection?.visible ?? true,
        maxItems: editingSection?.maxItems ?? 24,
        source: {
          kind: "rexscript",
          installId: activeInstalled.installId,
          widgetId: activeInstalled.widgetId,
          moduleId: activeEntry.id,
          functionName: activeEntry.functionName,
          params: { ...paramValues },
        },
      });
      onClose();
      return;
    }

    if (tab === "savedFilter") {
      const chosen = savedFilters.find((f) => f.id === selectedFilterId);
      if (!chosen) return;
      onConfirm({
        sectionId: id,
        title: title.trim() || chosen.label,
        style,
        variant: resolvedVariant,
        visible: editingSection?.visible ?? true,
        maxItems: editingSection?.maxItems ?? 24,
        source: {
          kind: "savedFilter",
          filterId: chosen.id,
          label: chosen.label,
          query: chosen.query,
        },
      });
      onClose();
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      title={
        editingSection
          ? t.board.editor.configSource
          : t.board.addDialog.title
      }
      width={640}
      footer={
        <>
          <Button variant="ghost" size="sm" onClick={onClose}>
            {t.common.cancel}
          </Button>
          <Button
            variant="primary"
            size="sm"
            disabled={!canSubmit}
            onClick={handleSubmit}
            data-testid="add-section-confirm"
          >
            {editingSection ? t.common.save : t.board.addDialog.addButton}
          </Button>
        </>
      }
    >
      <div className="space-y-5">
        <SegmentedControl<AddTab>
          fullWidth
          value={tab}
          onChange={(nextTab) => {
            setTab(nextTab);
            if (!editingSection) {
              if (nextTab === "rexscript" && activeEntry) {
                setTitle(activeEntry.title);
              } else if (nextTab === "savedFilter" && savedFilters[0]) {
                setSelectedFilterId(savedFilters[0].id);
                setTitle(savedFilters[0].label);
              } else if (nextTab === "drivemby") {
                setTitle(t.board.addDialog.presets[preset]);
              }
            }
          }}
          options={[
            { value: "drivemby", label: t.board.addDialog.tabDrivemby },
            { value: "rexscript", label: t.board.addDialog.tabRexscript },
            { value: "savedFilter", label: t.board.addDialog.tabSavedFilters },
          ]}
        />

        {/* Tab 1: Drivemby Presets */}
        {tab === "drivemby" && (
          <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
            {DRIVEMBY_PRESETS.map(({ preset: p, icon: Icon }) => {
              const active = preset === p;
              return (
                <button
                  key={p}
                  type="button"
                  onClick={() => handleSelectPreset(p)}
                  className={`flex cursor-pointer flex-col items-start gap-1.5 rounded-card border p-3 text-left transition-colors duration-[140ms] ${
                    active
                      ? "border-accent bg-accent-soft/65 text-accent"
                      : "border-line bg-surface text-fg hover:border-line-strong hover:bg-group/50"
                  }`}
                >
                  <Icon size={16} />
                  <span className="text-[14px] font-semibold">
                    {t.board.addDialog.presets[p]}
                  </span>
                </button>
              );
            })}
          </div>
        )}

        {/* Tab 2: RexScript List Modules */}
        {tab === "rexscript" && keepOriginalModuleSource && (
          <InlineBanner tone="warning">{t.board.editor.missingModuleDesc}</InlineBanner>
        )}
        {tab === "rexscript" &&
          (listModules.length === 0 ? (
            <div className="rounded-card border border-line bg-group/50 p-6 text-center text-[14px] text-fg-muted">
              {t.board.addDialog.noModules}
            </div>
          ) : (
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-[200px_1fr]">
              {/* Left module list */}
              <div className="rex-scroll max-h-[260px] space-y-1 rounded-card border border-line bg-surface p-1.5">
                {listModules.map((mod) => {
                  const active = mod.installId === activeInstalled?.installId;
                  return (
                    <button
                      key={mod.installId}
                      type="button"
                      onClick={() => handleSelectModule(mod)}
                      className={`flex w-full cursor-pointer items-center gap-2 rounded-control px-2.5 py-2 text-left text-[14px] transition-colors ${
                        active
                          ? "bg-accent-soft font-semibold text-accent"
                          : "text-fg hover:bg-group"
                      }`}
                    >
                      <PuzzleIcon size={14} className="shrink-0 opacity-80" />
                      <span className="truncate">{mod.title}</span>
                    </button>
                  );
                })}
              </div>

              {/* Right entry list & ParamForm */}
              <div className="space-y-3">
                <div className="flex flex-wrap gap-1.5">
                  {activeInstalled?.metadata.modules.map((entry) => {
                    const active = entry.id === activeEntry?.id;
                    return (
                      <button
                        key={entry.id}
                        type="button"
                        onClick={() => handleSelectEntry(entry)}
                        className={`cursor-pointer rounded-control border px-2.5 py-1.5 text-[12px] font-medium transition-colors ${
                          active
                            ? "border-accent bg-accent-soft text-accent"
                            : "border-line bg-surface text-fg-muted hover:border-line-strong hover:text-fg"
                        }`}
                      >
                        {entry.title}
                      </button>
                    );
                  })}
                </div>

                {activeEntry?.params && activeEntry.params.length > 0 && (
                  <div className="rounded-card border border-line bg-surface p-3">
                    <ParamForm
                      compact
                      params={activeEntry.params}
                      values={paramValues}
                      onChange={setParamValues}
                    />
                  </div>
                )}
              </div>
            </div>
          ))}

        {/* Tab 3: Saved Filters */}
        {tab === "savedFilter" &&
          (savedFilters.length === 0 ? (
            <div className="rounded-card border border-line bg-group/50 p-6 text-center text-[14px] text-fg-muted">
              {t.board.addDialog.noSavedFilters}
            </div>
          ) : (
            <div className="rex-scroll max-h-[240px] space-y-2">
              {savedFilters.map((sf) => {
                const active = sf.id === selectedFilterId;
                return (
                  <button
                    key={sf.id}
                    type="button"
                    onClick={() => {
                      setSelectedFilterId(sf.id);
                      if (!editingSection) setTitle(sf.label);
                    }}
                    className={`flex w-full cursor-pointer items-center justify-between gap-3 rounded-card border p-3 text-left transition-colors ${
                      active
                        ? "border-accent bg-accent-soft/60"
                        : "border-line bg-surface hover:border-line-strong"
                    }`}
                  >
                    <div className="flex min-w-0 items-center gap-2.5">
                      <FilterIcon size={15} className="shrink-0 text-accent" />
                      <div className="min-w-0">
                        <div className="truncate text-[14px] font-semibold text-fg">
                          {sf.label}
                        </div>
                        <div className="mt-0.5 truncate text-[12px] text-fg-muted">
                          {[
                            sf.query.mediaType && sf.query.mediaType !== "all"
                              ? sf.query.mediaType
                              : null,
                            sf.query.keyword,
                            ...(sf.query.genres ?? []),
                          ]
                            .filter(Boolean)
                            .join(" · ") || "—"}
                        </div>
                      </div>
                    </div>
                    <SpecBadge>{t.board.editor.sourceSavedFilter}</SpecBadge>
                  </button>
                );
              })}
            </div>
          ))}

        {/* Shared Section Title & Widget Style selectors */}
        <div className="grid grid-cols-1 gap-3 border-t border-line pt-4 sm:grid-cols-2">
          <TextField
            label={t.board.addDialog.sectionTitleLabel}
            value={title}
            placeholder={t.board.editor.sectionTitlePlaceholder}
            onChange={(e) => setTitle(e.target.value)}
          />
          <div className="space-y-1.5">
            <label className="text-[14px] font-medium text-fg">
              {t.board.addDialog.styleLabel}
            </label>
            <Select<BoardWidgetStyle>
              value={style}
              onChange={setStyle}
              className="w-full"
              options={ALL_BOARD_WIDGET_STYLES.map((st) => ({
                value: st,
                label: t.board.styles[st].label,
                description: t.board.styles[st].desc,
              }))}
            />
          </div>
        </div>
      </div>
    </Dialog>
  );
}
