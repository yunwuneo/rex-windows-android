import {
  PuzzleIcon,
  RefreshIcon,
  SearchIcon,
  SparkleIcon,
  SpinnerIcon,
} from "@/design-system/icons";
import { adaptRexMediaItem } from "@/components/board/adapters";
import { BoardPosterTile } from "@/components/board/styles/types";
import {
  Button,
  InlineBanner,
  SpecBadge,
} from "@/components/ui/Primitives";
import { dictionaries } from "@/i18n";
import { openSettingsWindow } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import type { AiSearchStatus } from "@/stores/searchStore";
import type { BoardItem } from "@/types/phase4";
import type { InstalledModuleDto, RexMediaItem } from "@/types/rexscript";

export interface AiSearchPanelProps {
  nlModule: InstalledModuleDto | null;
  status: AiSearchStatus;
  error: string | null;
  results: RexMediaItem[];
  lastQuery: string;
  onSelectExample: (prompt: string) => void;
  onCancel: () => void;
  onRetry: () => void;
  onSwitchToStandard: (keepQuery?: boolean) => void;
  onOpenItem: (item: BoardItem) => void;
}

/**
 * Natural Language AI Search panel (`rex.nlsearch` compatible, Phase 4 UI/UX Spec §5.5):
 * - Friendly onboarding card when `rex.nlsearch` is missing or disabled
 * - 6 clickable example prompt cards when idle
 * - Single-line progress bar + cancel button while analyzing
 * - Warning banner + retry + standard-search fallback on error
 * - Poster grid with 1-line AI recommendation reason summary
 */
export function AiSearchPanel({
  nlModule,
  status,
  error,
  results,
  lastQuery,
  onSelectExample,
  onCancel,
  onRetry,
  onSwitchToStandard,
  onOpenItem,
}: AiSearchPanelProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const push = useNavStore((s) => s.push);

  // Missing or disabled `rex.nlsearch` module -> Friendly Guide Card (§5.5)
  if (!nlModule || nlModule.isDisabled) {
    return (
      <div
        data-testid="ai-search-missing-card"
        className="mx-auto max-w-[640px] pt-4"
      >
        <div className="rex-card flex flex-col items-center p-8 text-center">
          <div className="flex h-12 w-12 items-center justify-center rounded-card bg-accent-soft text-accent">
            <SparkleIcon size={24} />
          </div>
          <h2 className="mt-4 text-[20px] font-semibold leading-[28px] text-fg">
            {t.search.ai.missingTitle}
          </h2>
          <p className="mt-2 max-w-[460px] text-[14px] leading-[22px] text-fg-muted">
            {t.search.ai.missingDesc}
          </p>
          <div className="mt-6 flex flex-wrap items-center justify-center gap-3">
            <Button
              variant="primary"
              size="sm"
              leftIcon={<PuzzleIcon size={14} />}
              onClick={() => push({ name: "moduleBrowser" })}
            >
              {t.discover.moduleBrowser}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={() => void openSettingsWindow("modules")}
            >
              {t.search.ai.gotoModules}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => onSwitchToStandard(false)}
            >
              {t.search.ai.backToStandard}
            </Button>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div
      data-testid="ai-search-panel"
      className="mx-auto max-w-[1120px] space-y-6 pt-2"
    >
      {/* Loading analyzing bar */}
      {status === "loading" && (
        <div className="rex-card flex items-center justify-between gap-4 px-5 py-4">
          <div className="flex min-w-0 items-center gap-3">
            <SpinnerIcon size={18} className="shrink-0 text-accent" />
            <span className="truncate text-[14px] font-medium text-fg">
              {t.search.ai.analyzing}
            </span>
          </div>
          <Button variant="ghost" size="sm" onClick={onCancel}>
            {t.common.cancel}
          </Button>
        </div>
      )}

      {/* Error Banner with Retry & Standard Fallback */}
      {status === "error" && (
        <InlineBanner
          tone="warning"
          action={
            <div className="flex items-center gap-2">
              <Button
                variant="secondary"
                size="sm"
                leftIcon={<RefreshIcon size={13} />}
                onClick={onRetry}
              >
                {t.common.retry}
              </Button>
              <Button
                variant="primary"
                size="sm"
                leftIcon={<SearchIcon size={13} />}
                onClick={() => onSwitchToStandard(true)}
              >
                {t.search.ai.tryStandard}
              </Button>
            </div>
          }
        >
          {error || t.search.ai.unavailableBanner}
        </InlineBanner>
      )}

      {/* Idle State: 6 Clickable Example Prompt Chips */}
      {status === "idle" && results.length === 0 && (
        <div className="space-y-3">
          <div className="flex items-center gap-2 text-[14px] font-semibold text-fg">
            <SparkleIcon size={15} className="text-accent" />
            <span>{t.search.ai.examplesTitle}</span>
          </div>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 @min-[920px]/main:grid-cols-3">
            {t.search.ai.examples.map((example, idx) => (
              <button
                key={idx}
                type="button"
                data-testid={`ai-example-${idx}`}
                onClick={() => onSelectExample(example)}
                className="rex-card group flex cursor-pointer items-start gap-2.5 p-4 text-left transition-colors hover:border-accent hover:bg-accent-soft/30"
              >
                <SparkleIcon
                  size={15}
                  className="mt-0.5 shrink-0 text-accent opacity-80 group-hover:opacity-100"
                />
                <span className="text-[14px] leading-[20px] text-fg">
                  {example}
                </span>
              </button>
            ))}
          </div>
        </div>
      )}

      {/* Results Grid with 1-line AI recommendation reason */}
      {status === "success" &&
        (results.length === 0 ? (
          <div className="rex-card p-8 text-center">
            <div className="text-[16px] font-semibold text-fg">
              {t.search.results.emptyTitle}
            </div>
            <p className="mt-1 text-[14px] text-fg-muted">
              {lastQuery}
            </p>
            <div className="mt-4">
              <Button
                variant="secondary"
                size="sm"
                onClick={() => onSwitchToStandard(true)}
              >
                {t.search.ai.tryStandard}
              </Button>
            </div>
          </div>
        ) : (
          <div className="grid grid-cols-[repeat(auto-fill,minmax(164px,1fr))] gap-4">
            {results.map((raw, idx) => {
              const boardItem = adaptRexMediaItem(
                raw,
                nlModule.installId,
                nlModule.widgetId,
                { rank: idx + 1, sourceLabel: nlModule.title },
              );
              return (
                <div key={boardItem.key} className="flex flex-col">
                  <BoardPosterTile
                    item={boardItem}
                    onOpenItem={onOpenItem}
                    className="w-full"
                  />
                  {raw.description && (
                    <div className="mt-1.5 flex items-start gap-1.5 rounded-control bg-group/60 px-2 py-1 text-[12px] leading-[16px] text-fg-muted">
                      <SpecBadge tone="accent" className="mt-0.5">
                        AI
                      </SpecBadge>
                      <span className="line-clamp-2">{raw.description}</span>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        ))}
    </div>
  );
}
