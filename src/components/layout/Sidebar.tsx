import {
  Bookmark,
  Calendar,
  Compass,
  Film,
  FolderKanban,
  Globe,
  Heart,
  Home,
  Monitor,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Search,
  Settings,
  Sun,
  User,
} from "lucide-react";
import type { ComponentType } from "react";
import { dictionaries } from "@/i18n";
import { openSettingsWindow } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useNavStore, type RootRouteName } from "@/stores/navStore";

interface NavItemConfig {
  id: RootRouteName;
  icon: ComponentType<{ size?: number; className?: string }>;
  labelKey: keyof (typeof dictionaries)["zh-Hans"]["nav"];
}

const PRIMARY_ITEMS: NavItemConfig[] = [
  { id: "home", icon: Home, labelKey: "home" },
  { id: "discover", icon: Compass, labelKey: "discover" },
  { id: "search", icon: Search, labelKey: "search" },
];

/**
 * Per §5.1 SSOT: Subscription and Download are hidden when unconfigured/empty in Phase 1.
 */
const WATCH_ITEMS: NavItemConfig[] = [
  { id: "watching", icon: Film, labelKey: "watching" },
  { id: "calendar", icon: Calendar, labelKey: "calendar" },
  { id: "watchlist", icon: Bookmark, labelKey: "watchlist" },
  { id: "favorites", icon: Heart, labelKey: "favorites" },
];

const MANAGE_ITEMS: NavItemConfig[] = [
  { id: "libraries", icon: FolderKanban, labelKey: "libraries" },
  { id: "my", icon: User, labelKey: "my" },
];

export function Sidebar() {
  const {
    locale,
    theme,
    sidebarCollapsed,
    toggleSidebar,
    cycleTheme,
    toggleLocale,
  } = useAppStore();
  const rootRoute = useNavStore((s) => s.rootRouteName());
  const navigateRoot = useNavStore((s) => s.navigateRoot);

  const t = dictionaries[locale];

  const ThemeIcon = theme === "light" ? Sun : theme === "dark" ? Moon : Monitor;
  const themeLabel =
    theme === "light"
      ? t.nav.themeLight
      : theme === "dark"
        ? t.nav.themeDark
        : t.nav.themeSystem;

  const renderItem = (item: NavItemConfig) => {
    const Icon = item.icon;
    const isActive = rootRoute === item.id;
    const label = t.nav[item.labelKey];

    return (
      <button
        key={item.id}
        type="button"
        title={sidebarCollapsed ? label : undefined}
        onClick={() => navigateRoot(item.id)}
        className={`group relative flex h-[38px] w-full cursor-pointer items-center rounded-control px-2.5 text-left text-[14px] transition-colors ${
          isActive
            ? "bg-accent-soft text-accent"
            : "text-fg hover:bg-group"
        }`}
        style={{
          justifyContent: sidebarCollapsed ? "center" : "flex-start",
        }}
      >
        {isActive && (
          <span
            aria-hidden="true"
            className="absolute left-0 top-1/2 h-4 w-[3px] -translate-y-1/2 rounded-r-full bg-accent"
          />
        )}
        <Icon size={18} className="shrink-0" />
        {!sidebarCollapsed && (
          <span className="ml-3 truncate font-medium">{label}</span>
        )}
      </button>
    );
  };

  return (
    <aside
      className="flex h-full shrink-0 flex-col border-r border-line bg-surface transition-[width] duration-150"
      style={{
        width: sidebarCollapsed
          ? "var(--sidebar-collapsed)"
          : "var(--sidebar-expanded)",
      }}
    >
      {/* Environment & Brand Header */}
      <div
        className="flex shrink-0 items-center justify-between border-b border-line px-3"
        style={{ height: "var(--topbar-height)" }}
      >
        <div className="flex min-w-0 items-center gap-2.5">
          <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-control bg-accent text-[13px] font-bold text-on-accent">
            R
          </div>
          {!sidebarCollapsed && (
            <div className="min-w-0">
              <div className="truncate text-[14px] font-semibold leading-tight text-fg">
                {t.appName}
              </div>
              <div className="truncate text-[11px] text-fg-subtle">
                {t.toolbar.environmentDefault}
              </div>
            </div>
          )}
        </div>
        {!sidebarCollapsed && (
          <button
            type="button"
            title={t.nav.collapseSidebar}
            onClick={toggleSidebar}
            className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-control text-fg-muted transition-colors hover:bg-group hover:text-fg"
          >
            <PanelLeftClose size={16} />
          </button>
        )}
      </div>

      {/* Scrollable Navigation Sections */}
      <nav className="rex-scroll flex-1 space-y-4 px-2 py-3">
        <div className="space-y-0.5">{PRIMARY_ITEMS.map(renderItem)}</div>

        <div className="space-y-0.5">
          {!sidebarCollapsed ? (
            <div className="px-2.5 pb-1 text-[11px] font-semibold uppercase tracking-wider text-fg-subtle">
              {t.nav.watchGroup}
            </div>
          ) : (
            <div className="mx-2 my-1.5 border-t border-line" />
          )}
          {WATCH_ITEMS.map(renderItem)}
        </div>

        <div className="space-y-0.5">
          {!sidebarCollapsed ? (
            <div className="px-2.5 pb-1 text-[11px] font-semibold uppercase tracking-wider text-fg-subtle">
              {t.nav.manageGroup}
            </div>
          ) : (
            <div className="mx-2 my-1.5 border-t border-line" />
          )}
          {MANAGE_ITEMS.map(renderItem)}
        </div>
      </nav>

      {/* Footer Controls */}
      <div className="shrink-0 space-y-1 border-t border-line p-2">
        {sidebarCollapsed && (
          <button
            type="button"
            title={t.nav.expandSidebar}
            onClick={toggleSidebar}
            className="flex h-9 w-full cursor-pointer items-center justify-center rounded-control text-fg-muted transition-colors hover:bg-group hover:text-fg"
          >
            <PanelLeftOpen size={18} />
          </button>
        )}

        <div
          className={
            sidebarCollapsed
              ? "flex flex-col gap-1"
              : "grid grid-cols-2 gap-1"
          }
        >
          <button
            type="button"
            title={themeLabel}
            onClick={cycleTheme}
            className="flex h-9 cursor-pointer items-center justify-center gap-1.5 rounded-control bg-group px-2 text-[12px] font-medium text-fg-muted transition-colors hover:text-fg"
          >
            <ThemeIcon size={15} />
            {!sidebarCollapsed && <span className="truncate">{themeLabel}</span>}
          </button>

          <button
            type="button"
            title={t.nav.switchLang}
            onClick={toggleLocale}
            className="flex h-9 cursor-pointer items-center justify-center gap-1.5 rounded-control bg-group px-2 text-[12px] font-medium text-fg-muted transition-colors hover:text-fg"
          >
            <Globe size={15} />
            {!sidebarCollapsed && (
              <span className="truncate">{t.nav.switchLang}</span>
            )}
          </button>
        </div>

        <button
          type="button"
          title={sidebarCollapsed ? t.nav.settings : undefined}
          onClick={() => void openSettingsWindow()}
          className="flex h-[38px] w-full cursor-pointer items-center rounded-control px-2.5 text-[14px] font-medium text-fg transition-colors hover:bg-group"
          style={{
            justifyContent: sidebarCollapsed ? "center" : "flex-start",
          }}
        >
          <Settings size={18} className="shrink-0" />
          {!sidebarCollapsed && (
            <span className="ml-3 truncate">{t.nav.settings}</span>
          )}
        </button>
      </div>
    </aside>
  );
}
