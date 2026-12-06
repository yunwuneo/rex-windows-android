import { useState } from "react";
import {
  EnvironmentAvatar,
  isAvatarPresetId,
} from "@/design-system/avatars";
import {
  BookmarkIcon,
  CalendarIcon,
  ChevronRightIcon,
  ClockIcon,
  CrownIcon,
  EditIcon,
  FolderKanbanIcon,
  HardDriveIcon,
  HeartIcon,
  PaletteIcon,
  PlayFillIcon,
  SettingsIcon,
} from "@/design-system/icons";
import { EnvironmentDialog } from "@/components/layout/EnvironmentDialog";
import { RexImage } from "@/components/media/RexImage";
import { FloatingMenu, type MenuItemSpec } from "@/components/ui/Menu";
import {
  Button,
  ProgressBar,
  SpecBadge,
  StatusPill,
} from "@/components/ui/Primitives";
import {
  useDrivembyFavorites,
  useDrivembyHistoryInfinite,
  useDrivembyNextUp,
  useDrivembyResume,
  useDrivembyWatchlist,
  usePrimaryCatalog,
  useRexScriptModules,
} from "@/data/hooks";
import { dictionaries, fmt } from "@/i18n";
import {
  computeProgressPercent,
  formatShortTime,
  formatWatchedPosition,
  hasKnownProgressPercent,
  parseBigIntSafe,
} from "@/lib/format";
import { buildAvatarImgUrl, buildRexImgUrl } from "@/lib/rexImg";
import { environmentSetActive, openSettingsWindow } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { useNavStore } from "@/stores/navStore";
import { useToastStore } from "@/stores/toastStore";
import type { AvatarPresetId } from "@/types/phase4";

export interface MyPageProps {
  getScrollTop?: () => number;
}

/**
 * "My" Personal Overview Page (Phase 4 UI/UX Spec §8.3).
 * Shows active viewing environment & Drivemby account overview, 4 real watch stat cards,
 * recent watched items, and quick action tiles.
 */
export function MyPage({ getScrollTop }: MyPageProps) {
  const locale = useAppStore((s) => s.locale);
  const settingsMap = useAppStore((s) => s.settingsMap);
  const t = dictionaries[locale];
  const myT = t.myPage;
  const push = useNavStore((s) => s.push);
  const navigateRoot = useNavStore((s) => s.navigateRoot);
  const switchEnvRoute = useNavStore((s) => s.switchEnvironment);
  const pushToast = useToastStore((s) => s.push);

  const environments = useEnvironmentStore((s) => s.environments);
  const activeEnv = useEnvironmentStore((s) => s.getActiveEnvironment());
  const setActiveEnvironmentLocal = useEnvironmentStore(
    (s) => s.setActiveEnvironmentLocal,
  );

  const { catalog } = usePrimaryCatalog();
  const { data: resumeData } = useDrivembyResume(catalog?.id, 48);
  const { data: nextUpData } = useDrivembyNextUp(catalog?.id, undefined, 24);
  const { data: watchlistData } = useDrivembyWatchlist(catalog?.id, {
    limit: 1,
  });
  const { data: favoritesData } = useDrivembyFavorites(catalog?.id, {
    limit: 1,
  });
  const { data: historyData } = useDrivembyHistoryInfinite(
    catalog?.id,
    undefined,
    6,
  );
  const { data: modules = [] } = useRexScriptModules();

  const [editEnvOpen, setEditEnvOpen] = useState(false);
  const [envMenuAnchor, setEnvMenuAnchor] = useState<DOMRect | null>(null);

  const watchingCount =
    (resumeData?.totalRecordCount ?? resumeData?.items.length ?? 0) +
    (nextUpData?.totalRecordCount ?? nextUpData?.items.length ?? 0);
  const watchlistCount = watchlistData?.totalRecordCount ?? null;
  const favoritesCount = favoritesData?.totalRecordCount ?? null;
  const enabledModulesCount = modules.filter((m) => !m.isDisabled).length;
  const recentHistory = historyData?.pages[0]?.items.slice(0, 6) ?? [];

  const hostDisplay = (() => {
    if (!catalog) return "";
    try {
      return new URL(catalog.latestServerUrl || catalog.serverUrl).host;
    } catch {
      return catalog.serverUrl;
    }
  })();

  const avatarPreset: AvatarPresetId = isAvatarPresetId(activeEnv.avatarId)
    ? activeEnv.avatarId
    : "avatar-1";
  const avatarUrl =
    activeEnv.customAvatarUrl ??
    (activeEnv.customAvatarPath
      ? buildAvatarImgUrl(activeEnv.id, activeEnv.rev)
      : null);

  const handleSwitchEnvironment = async (envId: string) => {
    if (envId === activeEnv.id) return;
    const target = environments.find((e) => e.id === envId);
    if (!target) return;
    setActiveEnvironmentLocal(envId);
    switchEnvRoute(envId, {
      currentScrollTop: getScrollTop?.() ?? 0,
      lastRouteJson: target.lastRouteJson,
      restoreLastTab: settingsMap["interface.restoreLastTab"]?.value !== false,
    });
    void environmentSetActive(envId).catch(() => {});
    pushToast({
      message: fmt(t.environment.switchedToast, { name: target.name }),
      tone: "info",
    });
  };

  const envMenuItems: MenuItemSpec[] = environments.map((env) => ({
    id: env.id,
    label: env.name,
    checked: env.id === activeEnv.id,
    onSelect: () => void handleSwitchEnvironment(env.id),
  }));

  const quickLinks = [
    {
      id: "history",
      label: myT.linkHistory,
      icon: <ClockIcon size={18} className="text-accent" />,
      onClick: () =>
        push(
          { name: "history", catalogId: catalog?.id },
          { scrollTop: getScrollTop?.() ?? 0 },
        ),
    },
    {
      id: "favorites",
      label: myT.linkFavorites,
      icon: <HeartIcon size={18} className="text-danger" />,
      onClick: () => navigateRoot("favorites"),
    },
    {
      id: "watchlist",
      label: myT.linkWatchlist,
      icon: <BookmarkIcon size={18} className="text-accent" />,
      onClick: () => navigateRoot("watchlist"),
    },
    {
      id: "calendar",
      label: myT.linkCalendar,
      icon: <CalendarIcon size={18} className="text-accent" />,
      onClick: () => navigateRoot("calendar"),
    },
    {
      id: "libraries",
      label: myT.linkLibraries,
      icon: <FolderKanbanIcon size={18} className="text-accent" />,
      onClick: () => navigateRoot("libraries"),
    },
    {
      id: "cache",
      label: myT.linkCache,
      icon: <HardDriveIcon size={18} className="text-fg-muted" />,
      onClick: () => void openSettingsWindow("cache"),
    },
    {
      id: "interface",
      label: myT.linkInterface,
      icon: <PaletteIcon size={18} className="text-fg-muted" />,
      onClick: () => void openSettingsWindow("interface"),
    },
    {
      id: "settings",
      label: myT.linkSettings,
      icon: <SettingsIcon size={18} className="text-fg-muted" />,
      onClick: () => void openSettingsWindow(),
    },
  ];

  return (
    <div
      data-testid="my-page"
      className="rex-page-pad mx-auto max-w-[1080px] space-y-7 py-6 pb-14"
    >
      {/* 1. Viewing Environment & Primary Library Overview Card */}
      <section
        className="rex-card relative overflow-hidden rounded-panel p-6"
        style={{
          backgroundImage:
            "radial-gradient(ellipse 65% 90% at 8% 15%, var(--accent-soft), transparent 65%)",
        }}
      >
        <div className="relative flex flex-wrap items-center justify-between gap-4">
          <div className="flex min-w-0 items-center gap-4">
            <button
              type="button"
              onClick={() => setEditEnvOpen(true)}
              aria-label={t.environment.editEnv}
              className="group relative shrink-0 cursor-pointer rounded-[18px] focus-visible:outline-2 focus-visible:outline-accent"
            >
              <EnvironmentAvatar
                size={64}
                avatar={{
                  presetId: avatarPreset,
                  customAvatarUrl: avatarUrl,
                  customGlyph: activeEnv.sidebarConfig?.customGlyph,
                }}
                fallbackLabel={activeEnv.name}
              />
              <span className="absolute -bottom-1 -right-1 flex h-6 w-6 items-center justify-center rounded-full border border-line bg-surface text-fg-muted shadow-xs transition-colors group-hover:border-accent group-hover:text-accent">
                <EditIcon size={12} />
              </span>
            </button>

            <div className="min-w-0 space-y-1.5">
              <div className="flex flex-wrap items-center gap-2">
                <h1 className="truncate text-[20px] font-bold leading-[28px] text-fg">
                  {activeEnv.name}
                </h1>
                <SpecBadge accent>
                  <CrownIcon size={11} className="mr-1" />
                  {myT.proDesktopBadge}
                </SpecBadge>
              </div>
              <div className="flex flex-wrap items-center gap-2 text-[14px] text-fg-muted">
                {catalog ? (
                  <>
                    <span className="truncate">
                      {catalog.userName} · {hostDisplay}
                    </span>
                    <StatusPill
                      status={
                        catalog.authState === "ok" ? "connected" : "authExpired"
                      }
                      label={
                        catalog.authState === "ok"
                          ? t.status.connected
                          : t.status.authExpired
                      }
                    />
                  </>
                ) : (
                  <StatusPill
                    status="notConnected"
                    label={t.status.notConnected}
                  />
                )}
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {environments.length > 1 && (
              <Button
                variant="secondary"
                size="sm"
                onClick={(e) =>
                  setEnvMenuAnchor(e.currentTarget.getBoundingClientRect())
                }
              >
                {myT.switchEnv}
              </Button>
            )}
            <Button
              variant="secondary"
              size="sm"
              onClick={() => navigateRoot("libraries")}
            >
              {myT.manageLibraries}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              leftIcon={<SettingsIcon size={14} />}
              onClick={() => void openSettingsWindow()}
            >
              {myT.openSettings}
            </Button>
          </div>
        </div>
      </section>

      {/* 2. Four Watch Stats Cards */}
      <section className="grid grid-cols-2 gap-4 @min-[920px]/main:grid-cols-4">
        <button
          type="button"
          onClick={() => navigateRoot("watching")}
          className="rex-card flex cursor-pointer flex-col justify-between p-4 text-left transition-colors hover:border-line-strong"
        >
          <span className="text-[12px] font-medium text-fg-muted">
            {myT.statWatching}
          </span>
          <span className="mt-2 text-[28px] font-bold leading-[34px] text-fg tabular-nums">
            {catalog ? watchingCount : "—"}
          </span>
        </button>

        <button
          type="button"
          onClick={() => navigateRoot("watchlist")}
          className="rex-card flex cursor-pointer flex-col justify-between p-4 text-left transition-colors hover:border-line-strong"
        >
          <span className="text-[12px] font-medium text-fg-muted">
            {myT.statWatchlist}
          </span>
          <span className="mt-2 text-[28px] font-bold leading-[34px] text-fg tabular-nums">
            {catalog && watchlistCount !== null ? watchlistCount : "—"}
          </span>
        </button>

        <button
          type="button"
          onClick={() => navigateRoot("favorites")}
          className="rex-card flex cursor-pointer flex-col justify-between p-4 text-left transition-colors hover:border-line-strong"
        >
          <span className="text-[12px] font-medium text-fg-muted">
            {myT.statFavorites}
          </span>
          <span className="mt-2 text-[28px] font-bold leading-[34px] text-fg tabular-nums">
            {catalog && favoritesCount !== null ? favoritesCount : "—"}
          </span>
        </button>

        <button
          type="button"
          onClick={() => void openSettingsWindow("cache")}
          className="rex-card flex cursor-pointer flex-col justify-between p-4 text-left transition-colors hover:border-line-strong"
        >
          <span className="text-[12px] font-medium text-fg-muted">
            {myT.statModulesCache}
          </span>
          <div className="mt-2">
            <span className="text-[28px] font-bold leading-[34px] text-fg tabular-nums">
              {enabledModulesCount}
            </span>
            <div className="mt-0.5 text-[12px] text-fg-subtle tabular-nums">
              {fmt(myT.enabledModulesCount, { count: enabledModulesCount })}
            </div>
          </div>
        </button>
      </section>

      {/* 3. Recent Watched */}
      <section className="space-y-3">
        <div className="flex items-center justify-between gap-3">
          <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
            {myT.recentWatched}
          </h2>
          {catalog && (
            <Button
              variant="ghost"
              size="sm"
              rightIcon={<ChevronRightIcon size={14} />}
              onClick={() =>
                push(
                  { name: "history", catalogId: catalog.id },
                  { scrollTop: getScrollTop?.() ?? 0 },
                )
              }
            >
              {t.common.seeAll}
            </Button>
          )}
        </div>

        {recentHistory.length === 0 ? (
          <div className="rex-card px-4 py-5 text-[14px] text-fg-muted">
            {myT.noRecentWatched}
          </div>
        ) : (
          <div className="rex-card divide-y divide-line overflow-hidden">
            {recentHistory.map((entry) => {
              const pct = computeProgressPercent(
                entry.playbackPositionTicks,
                entry.runTimeTicks,
                entry.playedPercentage,
              );
              const posTicks = parseBigIntSafe(entry.playbackPositionTicks);
              const knownPct = hasKnownProgressPercent(
                entry.playbackPositionTicks,
                entry.runTimeTicks,
                entry.playedPercentage,
              );
              const showWatchedPosition =
                !entry.completed && !knownPct && posTicks > 0n;
              const thumbUrl = catalog
                ? buildRexImgUrl(catalog.id, entry.itemId, "Primary")
                : null;
              const timeStr = entry.stoppedAt ?? entry.startedAt;

              return (
                <button
                  key={entry.id}
                  type="button"
                  onClick={() => {
                    if (!catalog) return;
                    push(
                      {
                        name: "detail",
                        catalogId: catalog.id,
                        itemId: entry.itemId,
                      },
                      { scrollTop: getScrollTop?.() ?? 0 },
                    );
                  }}
                  className="group flex h-[64px] w-full cursor-pointer items-center gap-3.5 px-4 text-left transition-colors hover:bg-group/70"
                >
                  <div className="relative aspect-video h-10 shrink-0 overflow-hidden rounded-[6px] border border-line bg-group">
                    <RexImage
                      src={thumbUrl}
                      alt={entry.name}
                      fallbackTitle={entry.name}
                      fallbackMode="backdrop"
                      className="object-cover"
                    />
                    <span className="pointer-events-none absolute inset-0 flex items-center justify-center opacity-0 transition-opacity group-hover:opacity-100">
                      <PlayFillIcon size={14} className="text-white" />
                    </span>
                  </div>

                  <div className="min-w-0 flex-1 space-y-1">
                    <div className="truncate text-[14px] font-semibold text-fg">
                      {entry.name}
                    </div>
                    <div className="flex items-center gap-2">
                      {!showWatchedPosition && (
                        <ProgressBar
                          percent={entry.completed ? 100 : pct}
                          height={2}
                          className="max-w-[140px]"
                        />
                      )}
                      <span className="text-[12px] text-fg-subtle tabular-nums">
                        {entry.completed
                          ? t.watch.history.completed
                          : showWatchedPosition
                            ? formatWatchedPosition(
                                entry.playbackPositionTicks,
                                locale,
                              )
                            : fmt(t.watch.history.watchedPercent, {
                                p: Math.round(pct),
                              })}
                      </span>
                    </div>
                  </div>

                  {timeStr && (
                    <span className="shrink-0 text-[12px] text-fg-subtle tabular-nums">
                      {formatShortTime(timeStr, locale)}
                    </span>
                  )}
                  <ChevronRightIcon
                    size={15}
                    className="shrink-0 text-fg-subtle"
                  />
                </button>
              );
            })}
          </div>
        )}
      </section>

      {/* 4. Quick Actions Grid */}
      <section className="space-y-3">
        <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
          {myT.quickLinks}
        </h2>
        <div
          className="grid gap-3"
          style={{
            gridTemplateColumns: "repeat(auto-fill, minmax(220px, 1fr))",
          }}
        >
          {quickLinks.map((link) => (
            <button
              key={link.id}
              type="button"
              onClick={link.onClick}
              className="rex-card flex h-[64px] cursor-pointer items-center justify-between gap-3 px-4 text-left transition-colors hover:border-line-strong"
            >
              <div className="flex min-w-0 items-center gap-3">
                <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-control bg-group">
                  {link.icon}
                </span>
                <span className="truncate text-[14px] font-semibold text-fg">
                  {link.label}
                </span>
              </div>
              <ChevronRightIcon size={15} className="shrink-0 text-fg-subtle" />
            </button>
          ))}
        </div>
      </section>

      {/* Environment Edit Dialog */}
      <EnvironmentDialog
        open={editEnvOpen}
        mode="edit"
        environment={activeEnv}
        onClose={() => setEditEnvOpen(false)}
      />

      {/* Switch Environment Menu */}
      <FloatingMenu
        open={Boolean(envMenuAnchor)}
        onClose={() => setEnvMenuAnchor(null)}
        anchorRect={envMenuAnchor}
        align="right"
        items={envMenuItems}
      />
    </div>
  );
}
