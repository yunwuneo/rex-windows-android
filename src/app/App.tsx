import { QueryClientProvider } from "@tanstack/react-query";
import { useEffect, useMemo } from "react";
import { usePhase1EventBridge } from "@/data/eventBridge";
import { queryClient } from "@/data/queryClient";
import { resolveWindowKind } from "@/lib/tauri";
import { MainWindow } from "@/pages/MainWindow";
import { PlayerWindow } from "@/pages/PlayerWindow";
import { SettingsWindow } from "@/pages/SettingsWindow";
import { useAppStore } from "@/stores/appStore";

function AppShell() {
  const windowKind = useMemo(() => resolveWindowKind(), []);
  const { theme, locale, setTheme, setLocale } = useAppStore();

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
      }
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, [setLocale, setTheme]);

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

  if (windowKind === "settings") {
    return <SettingsWindow />;
  }
  if (windowKind === "player") {
    return <PlayerWindow />;
  }
  return <MainWindow />;
}

export function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <AppShell />
    </QueryClientProvider>
  );
}
