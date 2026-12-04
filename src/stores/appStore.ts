import { create } from "zustand";
import type { Locale } from "@/i18n";
import { isTauriRuntime, settingsSet } from "@/lib/tauri";
import type { AllowedSettingKey, SettingRecord } from "@/types/phase1";

export type ThemeMode = "system" | "light" | "dark";

export type MainRoute =
  | "home"
  | "discover"
  | "search"
  | "watching"
  | "calendar"
  | "watchlist"
  | "favorites"
  | "subscription"
  | "download"
  | "libraries"
  | "my";

export type SettingsPaneId =
  | "rex-pro"
  | "cache"
  | "icloud"
  | "trakt"
  | "playback"
  | "picture-sound"
  | "controls"
  | "ai-subtitles"
  | "aggregated-data"
  | "modules"
  | "interface"
  | "episode-reminders"
  | "reverse-proxy"
  | "self-hosted-subscriptions"
  | "pro-licensing"
  | "feedback"
  | "onboarding"
  | "about";

interface ActivePlaybackMeta {
  catalogId?: string | null;
  itemId?: string | null;
  title?: string | null;
  transport?: string | null;
  mediaSourceId?: string | null;
}

interface AppState {
  theme: ThemeMode;
  locale: Locale;
  sidebarCollapsed: boolean;
  activeSettingsPane: SettingsPaneId;
  /** Rust `app_settings` mirror keyed by AllowedSettingKey */
  settingsMap: Record<string, SettingRecord>;
  /** Discovered cloud drive names per catalog (persisted in localStorage) */
  discoveredDrives: Record<string, string[]>;
  /** Currently playing item metadata (for NowPlayingBadge & Player sync) */
  activePlayback: ActivePlaybackMeta | null;
  /** Most recently started playback item (used when PlayerWindow triggers Retry) */
  lastPlayback: ActivePlaybackMeta | null;

  setTheme: (theme: ThemeMode, persistToRust?: boolean) => void;
  cycleTheme: () => void;
  setLocale: (locale: Locale, persistToRust?: boolean) => void;
  toggleLocale: () => void;
  setSidebarCollapsed: (collapsed: boolean) => void;
  toggleSidebar: () => void;
  setActiveSettingsPane: (pane: SettingsPaneId) => void;
  hydrateSettings: (records: SettingRecord[]) => void;
  applySettingEvent: (key: string, value: unknown, rev: number) => void;
  recordDiscoveredDrives: (catalogId: string, drives: string[]) => void;
  setActivePlayback: (meta: ActivePlaybackMeta | null) => void;
}

const STORAGE_KEY_THEME = "rex.theme";
const STORAGE_KEY_LOCALE = "rex.locale";
const STORAGE_KEY_DRIVES = "rex.discoveredDrives";

function mapRustLangToLocale(lang: unknown): Locale | null {
  if (typeof lang !== "string") return null;
  if (lang === "en" || lang.toLowerCase().startsWith("en")) return "en";
  if (lang === "zh-Hans" || lang.toLowerCase().startsWith("zh")) return "zh-Hans";
  return null;
}

function mapLocaleToRustLang(locale: Locale): string {
  return locale === "en" ? "en" : "zh-CN";
}

function readInitialTheme(): ThemeMode {
  try {
    const saved = window.localStorage.getItem(STORAGE_KEY_THEME);
    if (saved === "light" || saved === "dark" || saved === "system") {
      return saved;
    }
  } catch {
    // ignore storage failures
  }
  return "dark";
}

function readInitialLocale(): Locale {
  try {
    const saved = window.localStorage.getItem(STORAGE_KEY_LOCALE);
    if (saved === "zh-Hans" || saved === "en") {
      return saved;
    }
  } catch {
    // ignore storage failures
  }
  return "zh-Hans";
}

function readDiscoveredDrives(): Record<string, string[]> {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY_DRIVES);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Record<string, string[]>;
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

async function persistSettingQuietly(
  key: AllowedSettingKey,
  value: unknown,
  currentRev?: number,
) {
  if (!isTauriRuntime()) return;
  try {
    await settingsSet({
      key,
      value,
      expectedRev: currentRev,
    });
  } catch {
    // Retry without expectedRev on minor optimistic mismatch from quick toolbar toggle
    try {
      await settingsSet({ key, value });
    } catch {
      // Ignore outside main/settings windows
    }
  }
}

export const useAppStore = create<AppState>((set, get) => ({
  theme: readInitialTheme(),
  locale: readInitialLocale(),
  sidebarCollapsed: false,
  activeSettingsPane: "interface",
  settingsMap: {},
  discoveredDrives: readDiscoveredDrives(),
  activePlayback: null,
  lastPlayback: null,

  setTheme: (theme, persistToRust = true) => {
    try {
      window.localStorage.setItem(STORAGE_KEY_THEME, theme);
    } catch {
      // ignore
    }
    set({ theme });
    if (persistToRust) {
      const rev = get().settingsMap["appearance.theme"]?.rev;
      void persistSettingQuietly("appearance.theme", theme, rev);
    }
  },

  cycleTheme: () => {
    const order: ThemeMode[] = ["light", "dark", "system"];
    const next = order[(order.indexOf(get().theme) + 1) % order.length];
    get().setTheme(next, true);
  },

  setLocale: (locale, persistToRust = true) => {
    try {
      window.localStorage.setItem(STORAGE_KEY_LOCALE, locale);
    } catch {
      // ignore
    }
    set({ locale });
    if (persistToRust) {
      const rev = get().settingsMap["appearance.language"]?.rev;
      void persistSettingQuietly(
        "appearance.language",
        mapLocaleToRustLang(locale),
        rev,
      );
    }
  },

  toggleLocale: () => {
    const next: Locale = get().locale === "zh-Hans" ? "en" : "zh-Hans";
    get().setLocale(next, true);
  },

  setSidebarCollapsed: (sidebarCollapsed) => set({ sidebarCollapsed }),
  toggleSidebar: () =>
    set((state) => ({ sidebarCollapsed: !state.sidebarCollapsed })),
  setActiveSettingsPane: (activeSettingsPane) => set({ activeSettingsPane }),

  hydrateSettings: (records) => {
    const map: Record<string, SettingRecord> = {};
    let nextTheme = get().theme;
    let nextLocale = get().locale;
    for (const r of records) {
      map[r.key] = r;
      if (
        r.key === "appearance.theme" &&
        (r.value === "light" || r.value === "dark" || r.value === "system")
      ) {
        nextTheme = r.value;
      } else if (r.key === "appearance.language") {
        const mapped = mapRustLangToLocale(r.value);
        if (mapped) nextLocale = mapped;
      }
    }
    try {
      window.localStorage.setItem(STORAGE_KEY_THEME, nextTheme);
      window.localStorage.setItem(STORAGE_KEY_LOCALE, nextLocale);
    } catch {
      // ignore
    }
    set({ settingsMap: map, theme: nextTheme, locale: nextLocale });
  },

  applySettingEvent: (key, value, rev) => {
    const prev = get().settingsMap;
    const nextMap: Record<string, SettingRecord> = {
      ...prev,
      [key]: {
        key,
        value,
        rev,
        modifiedAt: Date.now(),
      },
    };
    const updates: Partial<AppState> = { settingsMap: nextMap };
    if (
      key === "appearance.theme" &&
      (value === "light" || value === "dark" || value === "system")
    ) {
      updates.theme = value;
      try {
        window.localStorage.setItem(STORAGE_KEY_THEME, value);
      } catch {
        // ignore
      }
    } else if (key === "appearance.language") {
      const mapped = mapRustLangToLocale(value);
      if (mapped) {
        updates.locale = mapped;
        try {
          window.localStorage.setItem(STORAGE_KEY_LOCALE, mapped);
        } catch {
          // ignore
        }
      }
    }
    set(updates);
  },

  recordDiscoveredDrives: (catalogId, drives) => {
    const valid = drives.map((d) => d.trim()).filter(Boolean);
    if (valid.length === 0) return;
    const cur = get().discoveredDrives;
    const existing = cur[catalogId] ?? [];
    const merged = Array.from(new Set([...existing, ...valid]));
    if (merged.length === existing.length) return;
    const next = { ...cur, [catalogId]: merged };
    try {
      window.localStorage.setItem(STORAGE_KEY_DRIVES, JSON.stringify(next));
    } catch {
      // ignore
    }
    set({ discoveredDrives: next });
  },

  setActivePlayback: (activePlayback) =>
    set((state) => ({
      activePlayback,
      lastPlayback: activePlayback ?? state.lastPlayback,
    })),
}));
