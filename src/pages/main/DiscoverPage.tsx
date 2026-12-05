import { homeBoardLockBlocksEdit } from "@/components/board/homeBoardLock";
import { useMemo, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  ChevronRightIcon,
  CompassIcon,
  PlusIcon,
  PuzzleIcon,
  RefreshIcon,
  SettingsIcon,
  SparkleIcon,
} from "@/design-system/icons";
import { BoardSection } from "@/components/board/BoardSection";
import { AddToHomeQuickDialog } from "@/components/board/HomeConfigDialogs";
import { useBoardItemActions } from "@/components/board/boardActions";
import { sanitizeRexExternalImage } from "@/components/board/adapters";
import { BoardHorizontalRail } from "@/components/board/styles/types";
import {
  Button,
  Chip,
  EmptyState,
  IconButton,
  InlineBanner,
  SpecBadge,
} from "@/components/ui/Primitives";
import {
  useRexScriptModules,
  useAboutInfo,
} from "@/data/hooks";
import { qk } from "@/data/keys";
import { dictionaries } from "@/i18n";
import { resolveRexImageUrl } from "@/lib/rexImg";
import { openSettingsWindow } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import { useSearchStore } from "@/stores/searchStore";
import type { BoardSectionConfig, BoardWidgetStyle } from "@/types/phase4";
import type { InstalledModuleDto, ModuleDeclDto } from "@/types/rexscript";

type DiscoverTab = "featured" | "movies" | "tv" | "anime" | "trending" | "ai";

interface DiscoveryChannel {
  key: string;
  module: InstalledModuleDto;
  entry: ModuleDeclDto;
  section: BoardSectionConfig;
  categories: DiscoverTab[];
}

function classifyChannel(
  mod: InstalledModuleDto,
  entry: ModuleDeclDto,
): DiscoverTab[] {
  const cats = new Set<DiscoverTab>(["featured"]);
  const text =
    `${mod.widgetId} ${mod.title} ${entry.id} ${entry.title} ${entry.type ?? ""}`.toLowerCase();
  if (
    text.includes("bangumi") ||
    text.includes("anime") ||
    text.includes("番") ||
    text.includes("动漫")
  ) {
    cats.add("anime");
  }
  if (
    text.includes("movie") ||
    text.includes("film") ||
    text.includes("电影") ||
    text.includes("院线")
  ) {
    cats.add("movies");
  }
  if (
    text.includes("tv") ||
    text.includes("series") ||
    text.includes("drama") ||
    text.includes("剧")
  ) {
    cats.add("tv");
  }
  if (
    text.includes("trend") ||
    text.includes("top") ||
    text.includes("popular") ||
    text.includes("hot") ||
    text.includes("榜") ||
    text.includes("热门") ||
    text.includes("趋势")
  ) {
    cats.add("trending");
  }
  return Array.from(cats);
}

function ModuleIconTile({
  url,
  size = 40,
}: {
  url?: string;
  size?: number;
}) {
  const safe = sanitizeRexExternalImage(url);
  const resolved = resolveRexImageUrl(safe);
  const [failed, setFailed] = useState(false);

  if (!resolved || failed) {
    return (
      <div
        style={{ width: size, height: size }}
        className="flex shrink-0 items-center justify-center rounded-[10px] bg-accent-soft text-accent"
      >
        <PuzzleIcon size={Math.round(size * 0.5)} />
      </div>
    );
  }
  return (
    <img
      src={resolved}
      alt=""
      onError={() => setFailed(true)}
      style={{ width: size, height: size }}
      className="shrink-0 rounded-[10px] border border-line bg-group object-cover"
    />
  );
}

export interface DiscoverPageProps {
  getScrollTop: () => number;
}

export function DiscoverPage({ getScrollTop }: DiscoverPageProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const qc = useQueryClient();
  const push = useNavStore((s) => s.push);
  const navigateRoot = useNavStore((s) => s.navigateRoot);
  const setSearchMode = useSearchStore((s) => s.setMode);

  const { data: modules = [], isPending: modulesLoading } =
    useRexScriptModules();
  const tmdbKeyConfigured = useAboutInfo().data?.tmdbKeyConfigured;

  const [activeTab, setActiveTab] = useState<DiscoverTab>("featured");
  const [addTarget, setAddTarget] = useState<{
    module: InstalledModuleDto;
    entry: ModuleDeclDto;
    defaultStyle: BoardWidgetStyle;
  } | null>(null);

  const actions = useBoardItemActions(getScrollTop);

  const enabledModules = useMemo(
    () => modules.filter((m) => !m.isDisabled),
    [modules],
  );

  const hasTmdbInstalled = useMemo(
    () => modules.some((m) => m.widgetId === "rex.tmdb"),
    [modules],
  );
  const showTmdbKeyBanner =
    hasTmdbInstalled && tmdbKeyConfigured === false;

  // Build auto-aggregated discovery channels from enabled list modules
  const allChannels = useMemo<DiscoveryChannel[]>(() => {
    const out: DiscoveryChannel[] = [];
    for (const mod of enabledModules) {
      for (const entry of mod.metadata.modules ?? []) {
        const defaultParams: Record<string, string> = {};
        for (const p of entry.params ?? []) {
          if (p.value !== undefined) defaultParams[p.name] = p.value;
          else if (p.type === "enumeration" && p.enumOptions?.[0]) {
            defaultParams[p.name] = p.enumOptions[0].value;
          }
        }
        const section: BoardSectionConfig = {
          sectionId: `discover-${mod.installId}-${entry.id}`,
          title: `${entry.title}`,
          subtitle: mod.title,
          style: "fullWidthPoster",
          variant: "standard",
          visible: true,
          maxItems: 18,
          source: {
            kind: "rexscript",
            installId: mod.installId,
            widgetId: mod.widgetId,
            moduleId: entry.id,
            functionName: entry.functionName,
            params: defaultParams,
          },
        };
        out.push({
          key: `${mod.installId}:${entry.id}`,
          module: mod,
          entry,
          section,
          categories: classifyChannel(mod, entry),
        });
      }
    }
    return out;
  }, [enabledModules]);

  // Select primary trending hero channel (prefer rex.tmdb trending/nowPlaying or rex.bangumi)
  const heroChannel = useMemo(() => {
    const tmdbHero = allChannels.find(
      (c) =>
        c.module.widgetId === "rex.tmdb" &&
        (c.entry.id.toLowerCase().includes("trend") ||
          c.entry.id.toLowerCase().includes("now") ||
          c.entry.functionName.toLowerCase().includes("trend")),
    );
    const bangumiHero = allChannels.find(
      (c) =>
        c.module.widgetId === "rex.bangumi" &&
        c.entry.id.toLowerCase().includes("trend"),
    );
    return tmdbHero ?? bangumiHero ?? allChannels[0] ?? null;
  }, [allChannels]);

  const heroSection = useMemo<BoardSectionConfig | null>(() => {
    if (!heroChannel) return null;
    return {
      ...heroChannel.section,
      sectionId: `discover-hero-${heroChannel.key}`,
      style: "banner",
      variant: "carousel",
      maxItems: 6,
    };
  }, [heroChannel]);

  const filteredChannels = useMemo(() => {
    if (activeTab === "ai") return [];
    const list = allChannels.filter(
      (c) => c.categories.includes(activeTab) && c.key !== heroChannel?.key,
    );
    return list.slice(0, 10);
  }, [activeTab, allChannels, heroChannel?.key]);

  // Prioritize official 4 contract modules in the summary rail
  const summaryModules = useMemo(() => {
    const priority = new Map([
      ["rex.tmdb", 0],
      ["rex.bangumi", 1],
      ["rex.danmu", 2],
      ["rex.nlsearch", 3],
    ]);
    return [...modules].sort((a, b) => {
      const pa = priority.get(a.widgetId) ?? 99;
      const pb = priority.get(b.widgetId) ?? 99;
      if (pa !== pb) return pa - pb;
      return a.title.localeCompare(b.title);
    });
  }, [modules]);

  const handleRefresh = () => {
    void qc.invalidateQueries({ queryKey: qk.rexscriptModules() });
    void qc.invalidateQueries({ queryKey: ["boardSection"] });
  };

  const tabs: Array<{ id: DiscoverTab; label: string }> = [
    { id: "featured", label: t.discover.tabs.featured },
    { id: "movies", label: t.discover.tabs.movies },
    { id: "tv", label: t.discover.tabs.tv },
    { id: "anime", label: t.discover.tabs.anime },
    { id: "trending", label: t.discover.tabs.trending },
    { id: "ai", label: t.discover.tabs.ai },
  ];

  return (
    <div data-testid="discover-page" className="space-y-8 py-6">
      {/* Top Header */}
      <div className="rex-page-pad flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-[28px] font-bold leading-[34px] text-fg">
          {t.discover.title}
        </h1>
        <div className="flex flex-wrap items-center gap-2">
          <Button
            variant="secondary"
            size="sm"
            leftIcon={<PuzzleIcon size={14} />}
            onClick={() =>
              push({ name: "moduleBrowser" }, { scrollTop: getScrollTop() })
            }
            data-testid="discover-module-browser-btn"
          >
            {t.discover.moduleBrowser}
          </Button>
          <Button
            variant="ghost"
            size="sm"
            leftIcon={<SettingsIcon size={14} />}
            onClick={() => void openSettingsWindow("modules")}
          >
            {t.discover.manageModules}
          </Button>
          <IconButton
            label={t.common.refresh}
            variant="surface"
            size="md"
            onClick={handleRefresh}
          >
            <RefreshIcon size={15} />
          </IconButton>
        </div>
      </div>

      {/* TMDB Key Missing Banner (§4.1) */}
      {showTmdbKeyBanner && (
        <div className="rex-page-pad">
          <InlineBanner
            tone="warning"
            action={
              <Button
                variant="primary"
                size="sm"
                onClick={() => void openSettingsWindow("modules")}
              >
                {t.discover.configureKey}
              </Button>
            }
          >
            {t.discover.tmdbKeyBanner}
          </InlineBanner>
        </div>
      )}

      {/* Zero Modules Empty State (§4.1) */}
      {!modulesLoading && modules.length === 0 ? (
        <div className="rex-page-pad py-10">
          <EmptyState
            illustration={<CompassIcon size={56} />}
            title={t.discover.noModulesTitle}
            description={t.discover.noModulesDesc}
            actions={
              <>
                <Button
                  variant="primary"
                  size="sm"
                  leftIcon={<PuzzleIcon size={14} />}
                  onClick={() =>
                    push({ name: "moduleBrowser" }, { scrollTop: getScrollTop() })
                  }
                >
                  {t.discover.moduleBrowser}
                </Button>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => void openSettingsWindow("modules")}
                >
                  {t.discover.manageModules}
                </Button>
              </>
            }
          />
        </div>
      ) : (
        <>
          {/* 1. Category Navigation Chips */}
          <div className="rex-page-pad flex items-center gap-2 overflow-x-auto rex-rail-scroll pb-1">
            {tabs.map((tab) => (
              <Chip
                key={tab.id}
                active={activeTab === tab.id}
                onClick={() => setActiveTab(tab.id)}
              >
                {tab.label}
              </Chip>
            ))}
          </div>

          {/* AI Discover Focus View */}
          {activeTab === "ai" ? (
            <div className="rex-page-pad">
              <div className="rex-card flex flex-wrap items-center justify-between gap-5 p-6">
                <div className="flex min-w-0 items-start gap-4">
                  <span className="flex h-12 w-12 shrink-0 items-center justify-center rounded-card bg-accent-soft text-accent">
                    <SparkleIcon size={22} />
                  </span>
                  <div className="min-w-0 space-y-1">
                    <h2 className="text-[20px] font-semibold text-fg">
                      {t.search.modeAi}
                    </h2>
                    <p className="max-w-[540px] text-[14px] leading-[22px] text-fg-muted">
                      {t.search.aiPlaceholder}
                    </p>
                  </div>
                </div>
                <Button
                  variant="primary"
                  leftIcon={<SparkleIcon size={15} />}
                  onClick={() => {
                    setSearchMode("ai");
                    navigateRoot("search");
                  }}
                >
                  {t.search.modeAi}
                </Button>
              </div>
            </div>
          ) : (
            <>
              {/* 2. Trending Featured Hero */}
              {heroSection && heroChannel && activeTab === "featured" && (
                <div className="space-y-3">
                  <div className="rex-page-pad flex items-center justify-between gap-3">
                    <div className="flex min-w-0 items-center gap-2">
                      <h2 className="truncate text-[20px] font-semibold leading-[28px] text-fg">
                        {heroChannel.entry.title}
                      </h2>
                      <SpecBadge>{heroChannel.module.title}</SpecBadge>
                    </div>
                    <Button
                      variant="secondary"
                      size="sm"
                      leftIcon={<PlusIcon size={14} />}
                      onClick={() => {
                        if (homeBoardLockBlocksEdit()) return;
                        setAddTarget({
                          module: heroChannel.module,
                          entry: heroChannel.entry,
                          defaultStyle: "banner",
                        });
                      }}
                    >
                      {t.discover.addToHome}
                    </Button>
                  </div>

                  <BoardSection
                    section={heroSection}
                    busyItemId={actions.busyItemId}
                    onOpenItem={actions.handleOpenItem}
                    onPlayItem={(it, fromStart) =>
                      void actions.handlePlayItem(it, fromStart)
                    }
                    onOpenSectionAll={actions.handleOpenSectionAll}
                  />
                </div>
              )}

              {/* 3. Official & Installed Modules Summary Rail (260px cards) */}
              {summaryModules.length > 0 && (
                <div className="space-y-2">
                  <div className="rex-page-pad flex items-center justify-between gap-3">
                    <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
                      {t.discover.officialModules}
                    </h2>
                    <Button
                      variant="ghost"
                      size="sm"
                      rightIcon={<ChevronRightIcon size={14} />}
                      onClick={() =>
                        push(
                          { name: "moduleBrowser" },
                          { scrollTop: getScrollTop() },
                        )
                      }
                    >
                      {t.common.seeAll}
                    </Button>
                  </div>

                  <BoardHorizontalRail
                    ariaLabel={t.discover.officialModules}
                    arrowTop="50%"
                  >
                    {summaryModules.map((mod) => (
                      <button
                        key={mod.installId}
                        type="button"
                        data-board-card="true"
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
                        className="rex-card group flex w-[260px] shrink-0 snap-start cursor-pointer flex-col gap-3 p-4 text-left hover:border-line-strong"
                      >
                        <div className="flex items-start justify-between gap-2.5">
                          <div className="flex min-w-0 items-center gap-2.5">
                            <ModuleIconTile url={mod.iconUrl} size={36} />
                            <div className="min-w-0">
                              <div className="truncate text-[14px] font-semibold text-fg group-hover:text-accent">
                                {mod.title}
                              </div>
                              <div className="mt-0.5 text-[12px] text-fg-subtle tabular-nums">
                                v{mod.version}
                              </div>
                            </div>
                          </div>
                          <SpecBadge
                            tone={mod.isDisabled ? "default" : "success"}
                          >
                            {mod.isDisabled
                              ? t.discover.browser.statusDisabled
                              : t.discover.browser.statusEnabled}
                          </SpecBadge>
                        </div>

                        {mod.description && (
                          <p className="line-clamp-2 text-[12px] leading-[18px] text-fg-muted">
                            {mod.description}
                          </p>
                        )}

                        <div className="mt-auto flex flex-wrap items-center gap-1">
                          {mod.capabilities.slice(0, 3).map((cap) => (
                            <SpecBadge key={cap}>{cap}</SpecBadge>
                          ))}
                          {mod.capabilities.length > 3 && (
                            <SpecBadge>
                              +{mod.capabilities.length - 3}
                            </SpecBadge>
                          )}
                        </div>
                      </button>
                    ))}
                  </BoardHorizontalRail>
                </div>
              )}

              {/* 4. Auto-aggregated Discovery Channel Rails */}
              {filteredChannels.map((ch) => (
                <div key={ch.key} className="space-y-1">
                  <div className="rex-page-pad flex items-center justify-between gap-3">
                    <div className="flex min-w-0 items-center gap-2">
                      <button
                        type="button"
                        onClick={() => actions.handleOpenSectionAll(ch.section)}
                        className="cursor-pointer truncate text-left text-[20px] font-semibold leading-[28px] text-fg transition-colors hover:text-accent"
                      >
                        {ch.entry.title}
                      </button>
                      <SpecBadge>{ch.module.title}</SpecBadge>
                    </div>
                    <div className="flex shrink-0 items-center gap-1.5">
                      <Button
                        variant="ghost"
                        size="sm"
                        leftIcon={<PlusIcon size={13} />}
                        onClick={() => {
                          if (homeBoardLockBlocksEdit()) return;
                          setAddTarget({
                            module: ch.module,
                            entry: ch.entry,
                            defaultStyle: "fullWidthPoster",
                          });
                        }}
                      >
                        {t.discover.addToHome}
                      </Button>
                      <Button
                        variant="ghost"
                        size="sm"
                        rightIcon={<ChevronRightIcon size={14} />}
                        onClick={() => actions.handleOpenSectionAll(ch.section)}
                      >
                        {t.common.seeAll}
                      </Button>
                    </div>
                  </div>

                  <BoardSection
                    hideHeader
                    section={{
                      ...ch.section,
                      style: "fullWidthPoster",
                    }}
                    busyItemId={actions.busyItemId}
                    onOpenItem={actions.handleOpenItem}
                    onPlayItem={(it, fromStart) =>
                      void actions.handlePlayItem(it, fromStart)
                    }
                    onOpenSectionAll={actions.handleOpenSectionAll}
                  />
                </div>
              ))}
            </>
          )}
        </>
      )}

      {/* Quick Add-to-Home Dialog */}
      <AddToHomeQuickDialog
        open={Boolean(addTarget)}
        defaultTitle={addTarget?.entry.title ?? ""}
        defaultStyle={addTarget?.defaultStyle ?? "fullWidthPoster"}
        paramsSchema={addTarget?.entry.params}
        onClose={() => setAddTarget(null)}
        onBuildSource={(params) => ({
          kind: "rexscript",
          installId: addTarget?.module.installId,
          widgetId: addTarget?.module.widgetId ?? "",
          moduleId: addTarget?.entry.id ?? "",
          functionName: addTarget?.entry.functionName ?? "",
          params,
        })}
      />
    </div>
  );
}
