import { useEffect, useState } from "react";
import { create } from "zustand";
import type { Locale } from "@/i18n";
import { isTauriRuntime, settingsSet } from "@/lib/tauri";
import { setFrontendTelemetryEnabled } from "@/lib/observability";
import type { AllowedSettingKey, SettingRecord } from "@/types/phase1";
import type { ReducedMotionMode, SettingsPaneId } from "@/types/phase4";

export type { SettingsPaneId };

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
  reducedMotion: ReducedMotionMode;
  reducedTransparency: boolean;
  sidebarCollapsed: boolean;
  commandPaletteOpen: boolean;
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
  setReducedMotion: (mode: ReducedMotionMode, persistToRust?: boolean) => void;
  setReducedTransparency: (enabled: boolean, persistToRust?: boolean) => void;
  setSidebarCollapsed: (collapsed: boolean) => void;
  toggleSidebar: () => void;
  setCommandPaletteOpen: (open: boolean) => void;
  toggleCommandPalette: () => void;
  setActiveSettingsPane: (pane: SettingsPaneId) => void;
  hydrateSettings: (records: SettingRecord[]) => void;
  applySettingEvent: (key: string, value: unknown, rev: number) => void;
  recordDiscoveredDrives: (catalogId: string, drives: string[]) => void;
  setActivePlayback: (meta: ActivePlaybackMeta | null) => void;
}

const STORAGE_KEY_THEME = "rex.theme";
const STORAGE_KEY_LOCALE = "rex.locale";
const STORAGE_KEY_REDUCED_MOTION = "rex.reducedMotion";
const STORAGE_KEY_REDUCED_TRANSPARENCY = "rex.reducedTransparency";
const STORAGE_KEY_SIDEBAR_COLLAPSED = "rex.sidebar.collapsed";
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

function readInitialReducedMotion(): ReducedMotionMode {
  try {
    const saved = window.localStorage.getItem(STORAGE_KEY_REDUCED_MOTION);
    if (saved === "system" || saved === "on" || saved === "off") {
      return saved;
    }
  } catch {
    // ignore
  }
  return "system";
}

function readInitialBool(key: string, fallback = false): boolean {
  try {
    const saved = window.localStorage.getItem(key);
    if (saved === "true") return true;
    if (saved === "false") return false;
  } catch {
    // ignore
  }
  return fallback;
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
    const rec = await settingsSet({
      key,
      value,
      expectedRev: currentRev,
    });
    useAppStore.getState().applySettingEvent(rec.key, rec.value, rec.rev);
  } catch {
    // Retry without expectedRev on minor optimistic mismatch from quick toolbar toggle
    try {
      const rec = await settingsSet({ key, value });
      useAppStore.getState().applySettingEvent(rec.key, rec.value, rec.rev);
    } catch {
      // Ignore outside main/settings windows
    }
  }
}

export const useAppStore = create<AppState>((set, get) => ({
  theme: readInitialTheme(),
  locale: readInitialLocale(),
  reducedMotion: readInitialReducedMotion(),
  reducedTransparency: readInitialBool(STORAGE_KEY_REDUCED_TRANSPARENCY, false),
  sidebarCollapsed: readInitialBool(STORAGE_KEY_SIDEBAR_COLLAPSED, false),
  commandPaletteOpen: false,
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

  setReducedMotion: (reducedMotion, persistToRust = true) => {
    try {
      window.localStorage.setItem(STORAGE_KEY_REDUCED_MOTION, reducedMotion);
    } catch {
      // ignore
    }
    set({ reducedMotion });
    if (persistToRust) {
      const rev = get().settingsMap["interface.reducedMotion"]?.rev;
      void persistSettingQuietly("interface.reducedMotion", reducedMotion, rev);
    }
  },

  setReducedTransparency: (reducedTransparency, persistToRust = true) => {
    try {
      window.localStorage.setItem(
        STORAGE_KEY_REDUCED_TRANSPARENCY,
        String(reducedTransparency),
      );
    } catch {
      // ignore
    }
    set({ reducedTransparency });
    if (persistToRust) {
      const rev = get().settingsMap["interface.reducedTransparency"]?.rev;
      void persistSettingQuietly(
        "interface.reducedTransparency",
        reducedTransparency,
        rev,
      );
    }
  },

  setSidebarCollapsed: (sidebarCollapsed) => {
    try {
      window.localStorage.setItem(
        STORAGE_KEY_SIDEBAR_COLLAPSED,
        String(sidebarCollapsed),
      );
    } catch {
      // ignore
    }
    set({ sidebarCollapsed });
  },

  toggleSidebar: () => {
    const next = !get().sidebarCollapsed;
    get().setSidebarCollapsed(next);
  },

  setCommandPaletteOpen: (commandPaletteOpen) => set({ commandPaletteOpen }),
  toggleCommandPalette: () =>
    set((state) => ({ commandPaletteOpen: !state.commandPaletteOpen })),

  setActiveSettingsPane: (activeSettingsPane) => set({ activeSettingsPane }),

  hydrateSettings: (records) => {
    const map = { ...get().settingsMap };
    let nextTheme = get().theme;
    let nextLocale = get().locale;
    let nextReducedMotion = get().reducedMotion;
    let nextReducedTransparency = get().reducedTransparency;
    let nextTelemetryEnabled = false;

    for (const record of records) {
      if ((map[record.key]?.rev ?? -1) <= record.rev) map[record.key] = record;
    }

    for (const r of Object.values(map)) {
      if (
        r.key === "appearance.theme" &&
        (r.value === "light" || r.value === "dark" || r.value === "system")
      ) {
        nextTheme = r.value;
      } else if (r.key === "appearance.language") {
        const mapped = mapRustLangToLocale(r.value);
        if (mapped) nextLocale = mapped;
      } else if (
        r.key === "interface.reducedMotion" &&
        (r.value === "system" || r.value === "on" || r.value === "off")
      ) {
        nextReducedMotion = r.value;
      } else if (
        r.key === "interface.reducedTransparency" &&
        typeof r.value === "boolean"
      ) {
        nextReducedTransparency = r.value;
      } else if (
        r.key === "telemetry.enabled" &&
        typeof r.value === "boolean"
      ) {
        nextTelemetryEnabled = r.value;
      }
    }

    setFrontendTelemetryEnabled(nextTelemetryEnabled);

    try {
      window.localStorage.setItem(STORAGE_KEY_THEME, nextTheme);
      window.localStorage.setItem(STORAGE_KEY_LOCALE, nextLocale);
      window.localStorage.setItem(STORAGE_KEY_REDUCED_MOTION, nextReducedMotion);
      window.localStorage.setItem(
        STORAGE_KEY_REDUCED_TRANSPARENCY,
        String(nextReducedTransparency),
      );
    } catch {
      // ignore
    }

    set({
      settingsMap: map,
      theme: nextTheme,
      locale: nextLocale,
      reducedMotion: nextReducedMotion,
      reducedTransparency: nextReducedTransparency,
    });
  },

  applySettingEvent: (key, value, rev) => {
    const prev = get().settingsMap;
    // Monotonic rev guard (P4-B10): discard duplicate or out-of-order echoes
    const existing = prev[key];
    if (existing && rev <= existing.rev) {
      return;
    }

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
    } else if (
      key === "interface.reducedMotion" &&
      (value === "system" || value === "on" || value === "off")
    ) {
      updates.reducedMotion = value;
      try {
        window.localStorage.setItem(STORAGE_KEY_REDUCED_MOTION, value);
      } catch {
        // ignore
      }
    } else if (
      key === "interface.reducedTransparency" &&
      typeof value === "boolean"
    ) {
      updates.reducedTransparency = value;
      try {
        window.localStorage.setItem(
          STORAGE_KEY_REDUCED_TRANSPARENCY,
          String(value),
        );
      } catch {
        // ignore
      }
    } else if (
      key === "telemetry.enabled" &&
      typeof value === "boolean"
    ) {
      setFrontendTelemetryEnabled(value);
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

/**
 * Dual-linked reduced motion hook (Phase 4 UI/UX Spec §1.3):
 * Returns `true` when in-app setting is `"on"`, or `"system"` while OS prefers reduced motion.
 */
export function useReducedMotion(): boolean {
  const mode = useAppStore((s) => s.reducedMotion);
  const [osPrefers, setOsPrefers] = useState(() => {
    if (typeof window === "undefined" || !window.matchMedia) return false;
    return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  });

  useEffect(() => {
    if (typeof window === "undefined" || !window.matchMedia) return;
    const media = window.matchMedia("(prefers-reduced-motion: reduce)");
    const onChange = () => setOsPrefers(media.matches);
    onChange();
    media.addEventListener("change", onChange);
    return () => media.removeEventListener("change", onChange);
  }, []);

  return mode === "on" || (mode === "system" && osPrefers);
}
