import { useState } from "react";
import { RotateCcwIcon } from "@/design-system/icons";
import {
  SettingsCard,
  SettingsResetFooter,
  SettingsRow,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import { DragHandle, useListDrag } from "@/components/ui/DragHandle";
import { Button, SpecBadge } from "@/components/ui/Primitives";
import { SegmentedControl } from "@/components/ui/SegmentedControl";
import { Select } from "@/components/ui/Select";
import { Switch } from "@/components/ui/Switch";
import { dictionaries } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { environmentUpdate, isTauriRuntime } from "@/lib/tauri";
import { useAppStore, type ThemeMode } from "@/stores/appStore";
import {
  buildSidebarConfigPayload,
  DEFAULT_SIDEBAR_ITEMS,
  normalizeSidebarItems,
  reorderSidebarItemsInGroup,
  useEnvironmentStore,
} from "@/stores/environmentStore";
import { useToastStore } from "@/stores/toastStore";
import type {
  HeroArtworkMode,
  IconPack,
  ReducedMotionMode,
  SidebarAutoVisibility,
  SidebarItemId,
  SidebarItemState,
  TrailerAutoplayMode,
} from "@/types/phase4";

/**
 * Pane 11: Appearance & Interface (Spec §9.2).
 * Theme, language, 3-state reduced motion, reduced transparency, restore last tab,
 * hero artwork mode, trailer autoplay, icon pack, resource badges, home board lock,
 * and full sidebar item visibility & reorder table (with 3-state auto/show/hide for subscription/download).
 */
export function InterfacePane({
  updateSetting,
  resetGroup,
  savingKey,
}: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const theme = useAppStore((s) => s.theme);
  const reducedMotion = useAppStore((s) => s.reducedMotion);
  const reducedTransparency = useAppStore((s) => s.reducedTransparency);
  const settingsMap = useAppStore((s) => s.settingsMap);
  const setTheme = useAppStore((s) => s.setTheme);
  const setLocale = useAppStore((s) => s.setLocale);
  const setReducedMotion = useAppStore((s) => s.setReducedMotion);
  const setReducedTransparency = useAppStore((s) => s.setReducedTransparency);

  const activeEnv = useEnvironmentStore((s) => s.getActiveEnvironment());
  const upsertEnvironmentLocal = useEnvironmentStore(
    (s) => s.upsertEnvironmentLocal,
  );
  const updateSidebarConfigLocal = useEnvironmentStore(
    (s) => s.updateSidebarConfigLocal,
  );

  const t = dictionaries[locale];
  const ui = t.settingsPanes.interfacePane;
  const pushToast = useToastStore((s) => s.push);
  const [savingSidebar, setSavingSidebar] = useState(false);

  const restoreLastTab = Boolean(
    settingsMap["interface.restoreLastTab"]?.value ?? true,
  );
  const heroArtworkMode = (settingsMap["interface.heroArtworkMode"]?.value ??
    "auto") as HeroArtworkMode;
  const trailerAutoplay = (settingsMap["interface.trailerAutoplay"]?.value ??
    "off") as TrailerAutoplayMode;
  const iconPack = (settingsMap["interface.iconPack"]?.value ??
    "default") as IconPack;
  const showResourceBadges = Boolean(
    settingsMap["interface.showResourceBadges"]?.value ?? true,
  );
  const lockHomeBoard = Boolean(
    settingsMap["interface.lockHomeBoard"]?.value ?? false,
  );

  const sidebarItems = normalizeSidebarItems(activeEnv.sidebarConfig);

  const navItemLabel = (id: SidebarItemId): string => {
    return t.nav[id];
  };

  const persistSidebarItems = async (nextItems: SidebarItemState[], reset = false) => {
    const nextConfig = buildSidebarConfigPayload(
      reset ? undefined : activeEnv.sidebarConfig,
      nextItems,
    );
    if (!isTauriRuntime()) {
      updateSidebarConfigLocal(activeEnv.id, nextConfig);
      return true;
    }
    setSavingSidebar(true);
    try {
      const updated = await environmentUpdate({
        id: activeEnv.id,
        sidebarConfig: nextConfig,
        expectedRev: activeEnv.rev,
      });
      upsertEnvironmentLocal(updated);
      return true;
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
      return false;
    } finally {
      setSavingSidebar(false);
    }
  };

  const handleMoveSidebarItem = (item: SidebarItemState, delta: -1 | 1) => {
    const groupItems = sidebarItems.filter((i) => i.group === item.group);
    const idx = groupItems.findIndex((i) => i.id === item.id);
    const targetIdx = idx + delta;
    if (targetIdx < 0 || targetIdx >= groupItems.length) return;
    const overId = groupItems[targetIdx].id;
    const next = reorderSidebarItemsInGroup(
      sidebarItems,
      item.id,
      overId,
      delta < 0 ? "before" : "after",
    );
    void persistSidebarItems(next);
  };

  const sidebarDrag = useListDrag(
    sidebarItems.map((item) => item.id),
    (index, delta) => {
      const item = sidebarItems[index];
      const target = sidebarItems[index + delta];
      void persistSidebarItems(reorderSidebarItemsInGroup(
        sidebarItems, item.id, target.id, delta < 0 ? "before" : "after",
      ));
    },
    { canMove: (from, to) => sidebarItems[from].group === sidebarItems[to].group },
  );

  const handleSetItemMode = (
    itemId: SidebarItemId,
    mode: SidebarAutoVisibility,
  ) => {
    if (itemId === "home") return;
    const next = sidebarItems.map((i) =>
      i.id === itemId ? { ...i, visibilityMode: mode } : i,
    );
    void persistSidebarItems(next);
    if (itemId === "subscription") {
      void updateSetting("interface.sidebarShowSubscription", mode);
    } else if (itemId === "download") {
      void updateSetting("interface.sidebarShowDownload", mode);
    }
  };

  const handleResetSidebar = () => {
    void persistSidebarItems([...DEFAULT_SIDEBAR_ITEMS]);
    void updateSetting("interface.sidebarShowSubscription", "auto");
    void updateSetting("interface.sidebarShowDownload", "auto");
  };

  return (
    <div data-testid="settings-pane-interface" className="space-y-6">
      {/* Appearance & Language */}
      <SettingsCard title={ui.appearanceCard}>
        <SettingsRow
          title={t.settings.interfacePreview.themeLabel}
          control={
            <SegmentedControl<ThemeMode>
              size="sm"
              ariaLabel={t.settings.interfacePreview.themeLabel}
              value={theme}
              options={[
                { value: "light", label: t.nav.themeLight },
                { value: "dark", label: t.nav.themeDark },
                { value: "system", label: t.nav.themeSystem },
              ]}
              onChange={(mode) => {
                setTheme(mode, false);
                void updateSetting("appearance.theme", mode);
              }}
            />
          }
        />
        <SettingsRow
          title={t.settings.interfacePreview.languageLabel}
          control={
            <SegmentedControl<"zh-Hans" | "en">
              size="sm"
              value={locale}
              options={[
                { value: "zh-Hans", label: "简体中文" },
                { value: "en", label: "English" },
              ]}
              onChange={(loc) => {
                setLocale(loc, false);
                void updateSetting(
                  "appearance.language",
                  loc === "en" ? "en" : "zh-CN",
                );
              }}
            />
          }
        />
      </SettingsCard>

      {/* Motion & Startup */}
      <SettingsCard title={ui.motionCard}>
        <SettingsRow
          title={ui.reducedMotion}
          control={
            <SegmentedControl<ReducedMotionMode>
              size="sm"
              data-testid="setting-reduced-motion"
              value={reducedMotion}
              options={[
                { value: "system", label: ui.reducedMotionSystem },
                { value: "on", label: ui.reducedMotionOn },
                { value: "off", label: ui.reducedMotionOff },
              ]}
              onChange={(mode) => {
                setReducedMotion(mode, false);
                void updateSetting("interface.reducedMotion", mode);
              }}
            />
          }
        />
        <SettingsRow
          title={ui.reducedTransparency}
          description={ui.reducedTransparencyDesc}
          control={
            <Switch
              checked={reducedTransparency}
              loading={savingKey === "interface.reducedTransparency"}
              onChange={(v) => {
                setReducedTransparency(v, false);
                void updateSetting("interface.reducedTransparency", v);
              }}
            />
          }
        />
        <SettingsRow
          title={ui.restoreLastTab}
          control={
            <Switch
              checked={restoreLastTab}
              loading={savingKey === "interface.restoreLastTab"}
              onChange={(v) => void updateSetting("interface.restoreLastTab", v)}
            />
          }
        />
      </SettingsCard>

      {/* Content & Artwork */}
      <SettingsCard title={ui.mediaCard}>
        <SettingsRow
          title={ui.heroArtworkMode}
          control={
            <SegmentedControl<HeroArtworkMode>
              size="sm"
              value={heroArtworkMode}
              options={[
                { value: "auto", label: ui.heroAuto },
                { value: "backdrop", label: ui.heroBackdrop },
                { value: "textless_poster", label: ui.heroTextless },
              ]}
              onChange={(v) =>
                void updateSetting("interface.heroArtworkMode", v)
              }
            />
          }
        />
        <SettingsRow
          title={ui.trailerAutoplay}
          control={
            <SegmentedControl<TrailerAutoplayMode>
              size="sm"
              value={trailerAutoplay}
              options={[
                { value: "off", label: ui.trailerOff },
                { value: "muted", label: ui.trailerMuted },
                { value: "on", label: ui.trailerOn },
              ]}
              onChange={(v) =>
                void updateSetting("interface.trailerAutoplay", v)
              }
            />
          }
        />
        <SettingsRow
          title={ui.iconPack}
          control={
            <Select<IconPack>
              size="sm"
              value={iconPack}
              options={[
                { value: "default", label: ui.iconDefault },
                { value: "minimal", label: ui.iconMinimal },
                { value: "classic", label: ui.iconClassic },
              ]}
              onChange={(v) => void updateSetting("interface.iconPack", v)}
            />
          }
        />
        <SettingsRow
          title={ui.showResourceBadges}
          control={
            <Switch
              checked={showResourceBadges}
              loading={savingKey === "interface.showResourceBadges"}
              onChange={(v) =>
                void updateSetting("interface.showResourceBadges", v)
              }
            />
          }
        />
      </SettingsCard>

      {/* Home Board Lock & Full Sidebar Configuration */}
      <SettingsCard
        title={ui.homeSidebarCard}
        headerAction={
          <Button
            variant="ghost"
            size="sm"
            disabled={savingSidebar}
            leftIcon={<RotateCcwIcon size={13} />}
            onClick={handleResetSidebar}
          >
            {ui.resetSidebar}
          </Button>
        }
      >
        <SettingsRow
          title={ui.lockHomeBoard}
          description={ui.lockHomeBoardDesc}
          control={
            <Switch
              checked={lockHomeBoard}
              loading={savingKey === "interface.lockHomeBoard"}
              onChange={(v) => void updateSetting("interface.lockHomeBoard", v)}
            />
          }
        />

        <div className="space-y-2.5 px-4 py-3.5">
          <div className="text-[14px] font-medium text-fg">
            {ui.sidebarConfigTitle}
          </div>
          <div className="divide-y divide-line rounded-control border border-line bg-group/40">
            {sidebarItems.map((item) => {
              const isTriState =
                item.id === "subscription" || item.id === "download";
              const isHome = item.id === "home";
              return (
                <div
                  key={item.id}
                  {...sidebarDrag.targetProps(item.id)}
                  className="relative flex items-center justify-between gap-3 px-3 py-2"
                >
                  {sidebarDrag.indicator(item.id)}
                  <div className="flex items-center gap-2">
                    <DragHandle
                      {...sidebarDrag.handleProps(item.id)}
                      disabled={savingSidebar}
                      itemLabel={navItemLabel(item.id)}
                      onKeyboardMove={(d) => handleMoveSidebarItem(item, d)}
                      announcements={t.sidebar.dragAnnouncements}
                    />
                    <span className="text-[14px] font-medium text-fg">
                      {navItemLabel(item.id)}
                    </span>
                    {isHome && (
                      <SpecBadge>{t.sidebar.homeCannotHide}</SpecBadge>
                    )}
                  </div>

                  {isTriState ? (
                    <Select<SidebarAutoVisibility>
                      size="sm"
                      value={item.visibilityMode}
                      disabled={savingSidebar}
                      options={[
                        { value: "auto", label: t.sidebar.visAuto },
                        { value: "show", label: t.sidebar.visShow },
                        { value: "hide", label: t.sidebar.visHide },
                      ]}
                      onChange={(mode) => handleSetItemMode(item.id, mode)}
                    />
                  ) : (
                    <Switch
                      checked={item.visibilityMode !== "hide"}
                      disabled={isHome || savingSidebar}
                      onChange={(checked) =>
                        handleSetItemMode(item.id, checked ? "show" : "hide")
                      }
                    />
                  )}
                </div>
              );
            })}
          </div>
        </div>
      </SettingsCard>

      <SettingsResetFooter group="interface" onReset={async (group) => {
        if (!await resetGroup(group)) return false;
        return persistSidebarItems([...DEFAULT_SIDEBAR_ITEMS], true);
      }} />
    </div>
  );
}
