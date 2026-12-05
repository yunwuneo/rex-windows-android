import { homeBoardLockBlocksEdit } from "@/components/board/homeBoardLock";
import { useMemo, useState } from "react";
import {
  AlertCircleIcon,
  ExternalLinkIcon,
  EyeIcon,
  PlusIcon,
  PuzzleIcon,
  SettingsIcon,
} from "@/design-system/icons";
import {
  adaptRexMediaItem,
  sanitizeRexExternalImage,
} from "@/components/board/adapters";
import { AddToHomeQuickDialog } from "@/components/board/HomeConfigDialogs";
import { buildInitialParamValues } from "@/components/board/ParamForm";
import { useBoardItemActions } from "@/components/board/boardActions";
import { BoardPosterTile } from "@/components/board/styles/types";
import {
  Button,
  EmptyState,
  InlineBanner,
  Skeleton,
  SpecBadge,
} from "@/components/ui/Primitives";
import { useRexScriptModules } from "@/data/hooks";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { resolveRexImageUrl } from "@/lib/rexImg";
import { openSettingsWindow, rexscriptList } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import type { BoardItem } from "@/types/phase4";
import type { ModuleDeclDto, ParamItemDto } from "@/types/rexscript";

export interface ModuleDetailPageProps {
  installId?: string;
  widgetId: string;
  getScrollTop: () => number;
}

interface PreviewState {
  loading: boolean;
  items: BoardItem[];
  error?: string;
  loaded: boolean;
}

function EntryParamTable({
  params,
  locale,
}: {
  params: ParamItemDto[];
  locale: "zh-Hans" | "en";
}) {
  const t = dictionaries[locale];
  if (params.length === 0) return null;

  return (
    <div className="mt-3 overflow-x-auto rounded-control border border-line">
      <table className="w-full border-collapse text-left text-[12px]">
        <thead className="bg-group/70 text-fg-muted">
          <tr>
            <th className="px-3 py-2 font-medium">{t.discover.detail.paramName}</th>
            <th className="px-3 py-2 font-medium">{t.discover.detail.paramType}</th>
            <th className="px-3 py-2 font-medium">{t.discover.detail.paramDefault}</th>
            <th className="px-3 py-2 font-medium">{t.discover.detail.paramCondition}</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-line">
          {params.map((p) => (
            <tr key={p.name} className="bg-surface">
              <td className="px-3 py-2">
                <div className="font-medium text-fg">{p.title || p.name}</div>
                <div className="font-mono-code text-[12px] text-fg-subtle">
                  {p.name}
                </div>
              </td>
              <td className="px-3 py-2 text-fg-muted">
                <SpecBadge>{p.type}</SpecBadge>
              </td>
              <td className="px-3 py-2 text-fg-muted">
                {p.enumOptions && p.enumOptions.length > 0 ? (
                  <div className="flex flex-wrap gap-1">
                    {p.enumOptions.slice(0, 4).map((o) => (
                      <span
                        key={o.value}
                        className="rounded bg-group px-1.5 py-0.5 text-[12px]"
                      >
                        {o.title || o.value}
                      </span>
                    ))}
                    {p.enumOptions.length > 4 && (
                      <span className="text-[12px] text-fg-subtle tabular-nums">
                        +{p.enumOptions.length - 4}
                      </span>
                    )}
                  </div>
                ) : (
                  <span className="font-mono-code">
                    {p.sensitive ? "••••" : (p.value ?? "—")}
                  </span>
                )}
              </td>
              <td className="px-3 py-2 font-mono-code text-fg-subtle">
                {p.belongTo
                  ? `${p.belongTo.paramName} ∈ [${p.belongTo.value.join(", ")}]`
                  : "—"}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/**
 * Module Detail Page (`route.name === "moduleDetail"`, Phase 4 UI/UX Spec §4.2):
 * - Read-only module metadata and parameter schema
 * - List entries (with live "Preview Data" up to 12 items & "Add to Home"), Search entries, Capabilities
 */
export function ModuleDetailPage({
  installId,
  widgetId,
  getScrollTop,
}: ModuleDetailPageProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const goBack = useNavStore((s) => s.goBack);

  const { data: modules = [], isPending } = useRexScriptModules();
  const mod = useMemo(
    () =>
      (installId
        ? modules.find((m) => m.installId === installId)
        : undefined) ?? modules.find((m) => m.widgetId === widgetId),
    [modules, installId, widgetId],
  );

  const actions = useBoardItemActions(getScrollTop);

  // Entry preview states (keyed by entry.id)
  const [previews, setPreviews] = useState<Record<string, PreviewState>>({});

  // Add to home dialog target
  const [addEntryTarget, setAddEntryTarget] = useState<ModuleDeclDto | null>(
    null,
  );

  if (isPending) {
    return (
      <div className="rex-page-pad mx-auto max-w-[1040px] space-y-6 py-6">
        <Skeleton className="h-[120px] w-full rounded-panel" />
        <Skeleton className="h-[220px] w-full rounded-card" />
      </div>
    );
  }

  if (!mod) {
    return (
      <div className="rex-page-pad py-12">
        <EmptyState
          illustration={<PuzzleIcon size={52} />}
          title={fmt(t.board.editor.missingModuleTitle, { widgetId })}
          actions={
            <Button variant="secondary" size="sm" onClick={() => goBack()}>
              {t.common.back}
            </Button>
          }
        />
      </div>
    );
  }

  const iconUrl = resolveRexImageUrl(sanitizeRexExternalImage(mod.iconUrl));
  const safeSiteUrl =
    mod.site && mod.site.trim().startsWith("https://")
      ? mod.site.trim()
      : null;

  const handlePreviewEntry = async (entry: ModuleDeclDto) => {
    const params = buildInitialParamValues(entry.params);
    setPreviews((prev) => ({
      ...prev,
      [entry.id]: { loading: true, items: [], loaded: false },
    }));
    try {
      const raw = await rexscriptList(
        mod.installId,
        entry.id,
        params,
        locale === "en" ? "en" : "zh-CN",
      );
      const adapted = raw
        .slice(0, 12)
        .map((it, idx) =>
          adaptRexMediaItem(it, mod.installId, mod.widgetId, {
            rank: idx + 1,
            sourceLabel: mod.title,
          }),
        );
      setPreviews((prev) => ({
        ...prev,
        [entry.id]: { loading: false, items: adapted, loaded: true },
      }));
    } catch (err) {
      setPreviews((prev) => ({
        ...prev,
        [entry.id]: {
          loading: false,
          items: [],
          loaded: true,
          error: getLocalizedErrorMessage(parseAppError(err), locale),
        },
      }));
    }
  };

  const listEntries = mod.metadata.modules ?? [];
  const searchEntry = mod.metadata.search;

  return (
    <div
      data-testid="module-detail-page"
      className="rex-page-pad mx-auto max-w-[1080px] space-y-6 py-6"
    >
      {/* Top Info Card (§4.2) */}
      <div className="rex-card flex flex-wrap items-start justify-between gap-5 p-6">
        <div className="flex min-w-0 items-start gap-4">
          {iconUrl ? (
            <img
              src={iconUrl}
              alt={mod.title}
              className="h-14 w-14 shrink-0 rounded-card border border-line bg-group object-cover"
            />
          ) : (
            <div className="flex h-14 w-14 shrink-0 items-center justify-center rounded-card bg-accent-soft text-accent">
              <PuzzleIcon size={28} />
            </div>
          )}

          <div className="min-w-0 space-y-1.5">
            <h1 className="truncate text-[28px] font-bold leading-[34px] text-fg">
              {mod.title}
            </h1>
            <div className="flex flex-wrap items-center gap-2 text-[12px] text-fg-muted tabular-nums">
              <span className="font-mono-code text-fg-subtle">
                {mod.widgetId}
              </span>
              <span>·</span>
              <span>v{mod.version}</span>
              <span>·</span>
              <span>
                {fmt(t.discover.detail.engineReq, { ver: mod.requiredVersion })}
              </span>
              {mod.author && (
                <>
                  <span>·</span>
                  <span>
                    {fmt(t.discover.detail.author, { name: mod.author })}
                  </span>
                </>
              )}
              {safeSiteUrl && (
                <>
                  <span>·</span>
                  <a
                    href={safeSiteUrl}
                    target="_blank"
                    rel="noreferrer"
                    className="inline-flex items-center gap-1 text-accent hover:underline"
                  >
                    <span>{t.discover.detail.site}</span>
                    <ExternalLinkIcon size={12} />
                  </a>
                </>
              )}
            </div>
            {mod.description && (
              <p className="max-w-[640px] text-[14px] leading-[22px] text-fg-muted">
                {mod.description}
              </p>
            )}
          </div>
        </div>

        <Button
          variant="secondary"
          size="sm"
          leftIcon={<SettingsIcon size={14} />}
          onClick={() => void openSettingsWindow("modules")}
        >
          {t.discover.detail.manageInSettings}
        </Button>
      </div>

      {(mod.metadata.globalParams?.length ?? 0) > 0 && (
        <div className="rex-card p-5">
          <h2 className="text-[16px] font-semibold text-fg">
            {t.discover.detail.globalParams}
          </h2>
          <EntryParamTable params={mod.metadata.globalParams ?? []} locale={locale} />
        </div>
      )}

      {/* Group 1: List Entries */}
      <div className="space-y-3">
        <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
          {t.discover.detail.listEntries}
        </h2>

        {listEntries.length === 0 ? (
          <div className="rex-card p-5 text-[14px] text-fg-muted">
            {t.discover.detail.noEntries}
          </div>
        ) : (
          <div className="space-y-3">
            {listEntries.map((entry) => {
              const pv = previews[entry.id];
              return (
                <div
                  key={entry.id}
                  data-testid={`module-entry-${entry.id}`}
                  className="rex-card p-5"
                >
                  <div className="flex flex-wrap items-start justify-between gap-3">
                    <div className="min-w-0 space-y-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <h3 className="text-[14px] font-semibold text-fg">
                          {entry.title}
                        </h3>
                        <span className="rounded bg-group px-1.5 py-0.5 font-mono-code text-[12px] text-fg-muted">
                          {entry.functionName}()
                        </span>
                        {entry.cacheDuration != null && (
                          <SpecBadge>
                            {fmt(t.discover.detail.cacheDuration, {
                              sec: entry.cacheDuration,
                            })}
                          </SpecBadge>
                        )}
                      </div>
                      {entry.subtitle && (
                        <p className="text-[12px] text-fg-muted">
                          {entry.subtitle}
                        </p>
                      )}
                    </div>

                    <div className="flex shrink-0 items-center gap-2">
                      <Button
                        variant="secondary"
                        size="sm"
                        leftIcon={<EyeIcon size={14} />}
                        loading={pv?.loading}
                        loadingText={t.discover.detail.previewLoading}
                        disabled={mod.isDisabled}
                        onClick={() => void handlePreviewEntry(entry)}
                      >
                        {t.discover.detail.previewData}
                      </Button>
                      <Button
                        variant="primary"
                        size="sm"
                        leftIcon={<PlusIcon size={14} />}
                        disabled={mod.isDisabled}
                        onClick={() => {
                          if (!homeBoardLockBlocksEdit()) setAddEntryTarget(entry);
                        }}
                        data-testid={`entry-add-home-${entry.id}`}
                      >
                        {t.discover.addToHome}
                      </Button>
                    </div>
                  </div>

                  <EntryParamTable params={entry.params ?? []} locale={locale} />

                  {/* Live Preview Output (up to 12 items) */}
                  {pv?.loaded && (
                    <div className="mt-4 border-t border-line pt-4">
                      {pv.error ? (
                        <InlineBanner
                          tone="danger"
                          icon={<AlertCircleIcon size={16} />}
                        >
                          {pv.error}
                        </InlineBanner>
                      ) : pv.items.length === 0 ? (
                        <div className="text-[14px] text-fg-muted">
                          {t.discover.detail.previewEmpty}
                        </div>
                      ) : (
                        <div className="grid grid-cols-[repeat(auto-fill,minmax(120px,1fr))] gap-3">
                          {pv.items.map((item) => (
                            <BoardPosterTile
                              key={item.key}
                              item={item}
                              onOpenItem={actions.handleOpenItem}
                              className="w-full"
                            />
                          ))}
                        </div>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Group 2: Search Entry */}
      <div className="space-y-3">
        <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
          {t.discover.detail.searchEntries}
        </h2>
        {searchEntry ? (
          <div className="rex-card p-5">
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="text-[14px] font-semibold text-fg">
                {searchEntry.title}
              </h3>
              <span className="rounded bg-group px-1.5 py-0.5 font-mono-code text-[12px] text-fg-muted">
                {searchEntry.functionName}()
              </span>
              {searchEntry.cacheDuration != null && (
                <SpecBadge>
                  {fmt(t.discover.detail.cacheDuration, {
                    sec: searchEntry.cacheDuration,
                  })}
                </SpecBadge>
              )}
            </div>
            <EntryParamTable params={searchEntry.params ?? []} locale={locale} />
          </div>
        ) : (
          <div className="rex-card p-5 text-[14px] text-fg-muted">
            {t.discover.detail.noEntries}
          </div>
        )}
      </div>

      {/* Group 3: Capabilities */}
      <div className="space-y-3">
        <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
          {t.discover.detail.capabilities}
        </h2>
        <div className="rex-card flex flex-wrap gap-2 p-5">
          {mod.capabilities.length > 0 ? (
            mod.capabilities.map((cap) => (
              <SpecBadge key={cap} tone="accent">
                {cap}
              </SpecBadge>
            ))
          ) : (
            <span className="text-[14px] text-fg-muted">
              {t.discover.detail.noEntries}
            </span>
          )}
        </div>
      </div>

      {/* Add List Entry to Home Dialog */}
      <AddToHomeQuickDialog
        open={Boolean(addEntryTarget)}
        defaultTitle={addEntryTarget?.title ?? mod.title}
        defaultStyle="fullWidthPoster"
        paramsSchema={addEntryTarget?.params}
        onClose={() => setAddEntryTarget(null)}
        onBuildSource={(params) => ({
          kind: "rexscript",
          installId: mod.installId,
          widgetId: mod.widgetId,
          moduleId: addEntryTarget?.id ?? "",
          functionName: addEntryTarget?.functionName ?? "",
          params,
        })}
      />
    </div>
  );
}
