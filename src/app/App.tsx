import { QueryClientProvider } from "@tanstack/react-query";
import { lazy, Suspense, useEffect, useMemo } from "react";
import { usePhase1EventBridge } from "@/data/eventBridge";
import { queryClient } from "@/data/queryClient";
import { resolveWindowKind } from "@/lib/tauri";
import { useAppStore, useReducedMotion } from "@/stores/appStore";

const MainWindow = lazy(() => import("@/pages/MainWindow").then((module) => ({ default: module.MainWindow })));
const SettingsWindow = lazy(() => import("@/pages/SettingsWindow").then((module) => ({ default: module.SettingsWindow })));
const PlayerWindow = lazy(() => import("@/pages/PlayerWindow").then((module) => ({ default: module.PlayerWindow })));

function AppShell() {
  const windowKind = useMemo(() => resolveWindowKind(), []);
  const {
    theme,
    locale,
    reducedTransparency,
    setTheme,
    setLocale,
    setReducedMotion,
    setReducedTransparency,
  } = useAppStore();
  const isReducedMotion = useReducedMotion();

  usePhase1EventBridge(windowKind);

  // Apply light/dark theme attribute to document root
  useEffect(() => {
    const root = document.documentElement;
    const media = window.matchMedia("(prefers-color-scheme: dark)");

    const apply = () => {
      const effective =
        theme === "system" ? (media.matches ? "dark" : "light") : theme;
      root.dataset.theme = effective;
    };

    apply();
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [theme]);

  // Apply dual-linked reduced motion & reduced transparency attributes across all 3 windows (§1.3)
  useEffect(() => {
    document.documentElement.dataset.reducedMotion = isReducedMotion
      ? "true"
      : "false";
  }, [isReducedMotion]);

  useEffect(() => {
    document.documentElement.dataset.reducedTransparency = reducedTransparency
      ? "true"
      : "false";
  }, [reducedTransparency]);

  // Fallback cross-window localStorage sync for non-Tauri browser preview
  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (
        event.key === "rex.theme" &&
        (event.newValue === "light" ||
          event.newValue === "dark" ||
          event.newValue === "system")
      ) {
        setTheme(event.newValue, false);
      } else if (
        event.key === "rex.locale" &&
        (event.newValue === "zh-Hans" || event.newValue === "en")
      ) {
        setLocale(event.newValue, false);
      } else if (
        event.key === "rex.reducedMotion" &&
        (event.newValue === "system" ||
          event.newValue === "on" ||
          event.newValue === "off")
      ) {
        setReducedMotion(event.newValue, false);
      } else if (
        event.key === "rex.reducedTransparency" &&
        (event.newValue === "true" || event.newValue === "false")
      ) {
        setReducedTransparency(event.newValue === "true", false);
      }
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, [setLocale, setReducedMotion, setReducedTransparency, setTheme]);

  // Keep <html lang> and player transparent class updated
  useEffect(() => {
    document.documentElement.lang = locale;
  }, [locale]);

  useEffect(() => {
    const root = document.documentElement;
    if (windowKind === "player") {
      root.classList.add("window-player");
    } else {
      root.classList.remove("window-player");
    }
    return () => root.classList.remove("window-player");
  }, [windowKind]);

  const Window = windowKind === "settings" ? SettingsWindow
    : windowKind === "player" ? PlayerWindow : MainWindow;
  return <Suspense fallback={null}><Window /></Suspense>;
}

export function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <AppShell />
    </QueryClientProvider>
  );
}
