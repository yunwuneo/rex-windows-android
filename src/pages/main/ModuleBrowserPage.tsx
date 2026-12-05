import { useMemo, useState } from "react";
import { PlusIcon, PuzzleIcon } from "@/design-system/icons";
import { sanitizeRexExternalImage } from "@/components/board/adapters";
import {
  Button,
  Chip,
  EmptyState,
  SearchField,
  SegmentedControl,
  Skeleton,
  SpecBadge,
} from "@/components/ui/Primitives";
import { useRexScriptModules } from "@/data/hooks";
import { dictionaries, fmt } from "@/i18n";
import { resolveRexImageUrl } from "@/lib/rexImg";
import { openSettingsWindow } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import type { InstalledModuleDto } from "@/types/rexscript";

type SourceFilter = "all" | "bundled" | "remote" | "local";
type CapabilityFilter =
  | "all"
  | "list"
  | "search"
  | "detail"
  | "stream"
  | "subtitle"
  | "danmu"
  | "nlsearch";

function matchesCapability(
  mod: InstalledModuleDto,
  cap: CapabilityFilter,
): boolean {
  if (cap === "all") return true;
  const caps = mod.capabilities.map((c) => c.toLowerCase());
  switch (cap) {
    case "list":
      return (
        caps.some((c) => c.includes("list")) ||
        (mod.metadata.modules?.length ?? 0) > 0
      );
    case "search":
      return (
        caps.some((c) => c === "search" || c.includes("search")) ||
        Boolean(mod.metadata.search)
      );
    case "detail":
      return (
        caps.some((c) => c.includes("detail")) ||
        Boolean(mod.metadata.hasLoadDetail)
      );
    case "stream":
      return caps.some((c) => c.includes("stream") || c.includes("video"));
    case "subtitle":
      return (
        caps.some((c) => c.includes("sub")) ||
        Boolean(mod.metadata.hasResolveSubtitleArchive)
      );
    case "danmu":
      return caps.some((c) => c.includes("danmu")) || mod.widgetId === "rex.danmu";
    case "nlsearch":
      return (
        caps.some((c) => c.includes("nlsearch") || c.includes("ai")) ||
        mod.widgetId === "rex.nlsearch"
      );
  }
}

function ModuleCardIcon({ url }: { url?: string }) {
  const resolved = resolveRexImageUrl(sanitizeRexExternalImage(url));
  const [failed, setFailed] = useState(false);

  if (!resolved || failed) {
    return (
      <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-[10px] bg-accent-soft text-accent">
        <PuzzleIcon size={20} />
      </div>
    );
  }
  return (
    <img
      src={resolved}
      alt=""
      onError={() => setFailed(true)}
      className="h-10 w-10 shrink-0 rounded-[10px] border border-line bg-group object-cover"
    />
  );
}

export interface ModuleBrowserPageProps {
  getScrollTop: () => number;
}

/**
 * Module Browser page (`route.name === "moduleBrowser"`, Phase 4 UI/UX Spec §4.2):
 * Sticky 2-row filter toolbar (search, source segmented control, capability chips)
 * and responsive card grid linking to `ModuleDetailPage`.
 */
export function ModuleBrowserPage({ getScrollTop }: ModuleBrowserPageProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const push = useNavStore((s) => s.push);

  const { data: modules = [], isPending } = useRexScriptModules();

  const [query, setQuery] = useState("");
  const [sourceFilter, setSourceFilter] = useState<SourceFilter>("all");
  const [capFilter, setCapFilter] = useState<CapabilityFilter>("all");

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return modules.filter((mod) => {
      if (sourceFilter !== "all" && mod.locationKind !== sourceFilter) {
        return false;
      }
      if (!matchesCapability(mod, capFilter)) {
        return false;
      }
      if (!q) return true;
      return (
        mod.title.toLowerCase().includes(q) ||
        mod.widgetId.toLowerCase().includes(q) ||
        (mod.description ?? "").toLowerCase().includes(q) ||
        (mod.author ?? "").toLowerCase().includes(q)
      );
    });
  }, [modules, query, sourceFilter, capFilter]);

  const capOptions: Array<{ id: CapabilityFilter; label: string }> = [
    { id: "all", label: t.discover.browser.capAll },
    { id: "list", label: t.discover.browser.capList },
    { id: "search", label: t.discover.browser.capSearch },
    { id: "detail", label: t.discover.browser.capDetail },
    { id: "stream", label: t.discover.browser.capStream },
    { id: "subtitle", label: t.discover.browser.capSubtitle },
    { id: "danmu", label: t.discover.browser.capDanmu },
    { id: "nlsearch", label: t.discover.browser.capAiSearch },
  ];

  return (
    <div data-testid="module-browser-page" className="pb-10">
      {/* Sticky 2-row Toolbar (§4.2) */}
      <div className="sticky top-0 z-20 border-b border-line bg-page/95 py-4">
        <div className="rex-page-pad space-y-3">
          {/* Row 1: Search + Source Filter + Import Button */}
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex min-w-0 flex-1 flex-wrap items-center gap-3">
              <SearchField
                value={query}
                onChange={setQuery}
                placeholder={t.discover.browser.searchPlaceholder}
                className="w-full max-w-[340px]"
              />
              <SegmentedControl<SourceFilter>
                size="sm"
                value={sourceFilter}
                onChange={setSourceFilter}
                options={[
                  { value: "all", label: t.discover.browser.sourceAll },
                  { value: "bundled", label: t.discover.browser.sourceBundled },
                  { value: "remote", label: t.discover.browser.sourceRemote },
                  { value: "local", label: t.discover.browser.sourceLocal },
                ]}
              />
            </div>

            <Button
              variant="primary"
              size="sm"
              leftIcon={<PlusIcon size={14} />}
              onClick={() => void openSettingsWindow("modules")}
              data-testid="module-browser-import-btn"
            >
              {t.discover.browser.importModule}
            </Button>
          </div>

          {/* Row 2: Capability Chips + Total Count */}
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5">
              {capOptions.map((c) => (
                <Chip
                  key={c.id}
                  active={capFilter === c.id}
                  onClick={() => setCapFilter(c.id)}
                >
                  {c.label}
                </Chip>
              ))}
            </div>

            <span className="text-[12px] font-medium text-fg-muted tabular-nums">
              {fmt(t.discover.browser.totalCount, { count: filtered.length })}
            </span>
          </div>
        </div>
      </div>

      {/* Module Card Grid */}
      <div className="rex-page-pad pt-6">
        {isPending ? (
          <div className="grid grid-cols-[repeat(auto-fill,minmax(280px,1fr))] gap-4">
            {Array.from({ length: 6 }).map((_, i) => (
              <div key={i} className="rex-card p-4 space-y-3">
                <div className="flex items-center gap-3">
                  <Skeleton className="h-10 w-10 rounded-[10px]" />
                  <div className="flex-1 space-y-1.5">
                    <Skeleton className="h-4 w-2/3" />
                    <Skeleton className="h-3 w-1/3" />
                  </div>
                </div>
                <Skeleton className="h-8 w-full" />
              </div>
            ))}
          </div>
        ) : filtered.length === 0 ? (
          <EmptyState
            illustration={<PuzzleIcon size={48} />}
            title={t.discover.browser.emptyTitle}
            description={t.discover.browser.emptyDesc}
            actions={
              <Button
                variant="secondary"
                size="sm"
                onClick={() => {
                  setQuery("");
                  setSourceFilter("all");
                  setCapFilter("all");
                }}
              >
                {t.search.resetFilters}
              </Button>
            }
          />
        ) : (
          <div className="grid grid-cols-[repeat(auto-fill,minmax(280px,1fr))] gap-4">
            {filtered.map((mod) => {
              const entryCount =
                (mod.metadata.modules?.length ?? 0) +
                (mod.metadata.search ? 1 : 0);
              return (
                <button
                  key={mod.installId}
                  type="button"
                  data-testid={`module-card-${mod.widgetId}`}
                  onClick={() =>
                    push(
                      {
                        name: "moduleDetail",
                        installId: mod.installId,
                        widgetId: mod.widgetId,
                      },
                      { scrollTop: getScrollTop() },
                    )
                  }
                  className="rex-card group flex cursor-pointer flex-col gap-3 p-4 text-left hover:border-line-strong"
                >
                  {/* Top row */}
                  <div className="flex items-start justify-between gap-2.5">
                    <div className="flex min-w-0 items-center gap-3">
                      <ModuleCardIcon url={mod.iconUrl} />
                      <div className="min-w-0">
                        <div className="flex items-center gap-1.5">
                          <span className="truncate text-[14px] font-semibold text-fg group-hover:text-accent">
                            {mod.title}
                          </span>
                          <SpecBadge>v{mod.version}</SpecBadge>
                        </div>
                        <div className="mt-0.5 truncate font-mono-code text-[12px] text-fg-subtle">
                          {mod.widgetId}
                        </div>
                      </div>
                    </div>

                    <SpecBadge tone={mod.isDisabled ? "default" : "success"}>
                      {mod.isDisabled
                        ? t.discover.browser.statusDisabled
                        : t.discover.browser.statusEnabled}
                    </SpecBadge>
                  </div>

                  {/* Description */}
                  {mod.description && (
                    <p className="line-clamp-2 text-[12px] leading-[18px] text-fg-muted">
                      {mod.description}
                    </p>
                  )}

                  {/* Bottom row: Author + Capability badges + Entry count */}
                  <div className="mt-auto flex flex-wrap items-center justify-between gap-2 border-t border-line/60 pt-2.5">
                    <div className="flex min-w-0 flex-wrap items-center gap-1">
                      {mod.author && (
                        <span className="mr-1 truncate text-[12px] text-fg-subtle">
                          {mod.author}
                        </span>
                      )}
                      {mod.capabilities.slice(0, 4).map((cap) => (
                        <SpecBadge key={cap}>{cap}</SpecBadge>
                      ))}
                      {mod.capabilities.length > 4 && (
                        <SpecBadge>+{mod.capabilities.length - 4}</SpecBadge>
                      )}
                    </div>

                    <span className="shrink-0 text-[12px] font-medium text-fg-muted tabular-nums">
                      {fmt(t.discover.browser.entryCount, {
                        count: entryCount,
                      })}
                    </span>
                  </div>
                </button>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
