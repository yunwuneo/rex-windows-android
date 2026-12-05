import { useEffect, useRef, type PointerEvent as ReactPointerEvent } from "react";
import { normalizeKeyboardShortcut } from "@/components/ui/ShortcutRecorder";
import { DEFAULT_PLAYER_SHORTCUTS, PLAYER_SHORTCUT_ACTIONS, type PlayerShortcutAction, type PlayerShortcuts } from "@/types/phase4";

export function playerShortcuts(value: unknown): PlayerShortcuts {
  if (!value || typeof value !== "object") return DEFAULT_PLAYER_SHORTCUTS;
  const result = { ...DEFAULT_PLAYER_SHORTCUTS };
  for (const action of PLAYER_SHORTCUT_ACTIONS) {
    const key = (value as Record<string, unknown>)[action];
    if (typeof key === "string" || key === null) result[action] = key;
  }
  return result;
}
export function shortcutAction(event: KeyboardEvent, shortcuts: PlayerShortcuts) {
  const normalized = normalizeKeyboardShortcut(event);
  return normalized && PLAYER_SHORTCUT_ACTIONS.find((action) => shortcuts[action] === normalized) || null;
}
type Bindings = {
  shortcuts: PlayerShortcuts;
  run: (action: PlayerShortcutAction) => void;
  escape: () => void;
  fullscreen: () => void;
  wake: () => void;
  toggleControls: () => void;
  enterSkip: () => boolean;
  blocked: boolean;
  suspended: boolean;
  doubleClickFullscreen: boolean;
  holdStart: () => boolean;
  holdEnd: () => void;
  generation: number;
};
type Hold = { id: "keyboard" | number; timer: number; active: boolean; began: boolean; short: () => void; origin?: [number, number] };

export function usePlayerShortcuts(bindings: Bindings) {
  const latest = useRef(bindings);
  latest.current = bindings;
  const hold = useRef<Hold | null>(null);
  const click = useRef<number | null>(null);
  const clearClick = () => {
    if (click.current !== null) window.clearTimeout(click.current);
    click.current = null;
  };
  const finish = (id?: Hold["id"], completed = false) => {
    const current = hold.current;
    if (!current || (id !== undefined && current.id !== id)) return;
    hold.current = null;
    window.clearTimeout(current.timer);
    if (current.active) latest.current.holdEnd();
    else if (completed && !current.began) current.short();
  };
  const begin = (id: Hold["id"], delay: number, short: () => void, origin?: [number, number]) => {
    if (hold.current) return;
    const next: Hold = { id, active: false, began: false, short, timer: 0, origin };
    next.timer = window.setTimeout(() => {
      next.active = latest.current.holdStart();
      next.began = next.active;
      if (next.active) clearClick();
    }, delay);
    hold.current = next;
  };
  useEffect(() => {
    const keydown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || event.keyCode === 229) return;
      const state = latest.current;
      const target = event.target instanceof Element && event.target !== document.body
        ? event.target : document.activeElement;
      const editable = target?.closest('input,textarea,select,[contenteditable]:not([contenteditable="false"])');
      if (event.key === "Escape" || event.key === "Esc") {
        if (event.repeat) return;
        event.preventDefault();
        finish();
        if (editable && editable instanceof HTMLElement) editable.blur();
        else state.escape();
        return;
      }
      if (state.suspended || target?.closest('[data-player-popover],[role=combobox][aria-expanded=true],[role=listbox]')) return;
      const volume = target?.matches('.player-volume-slider');
      if (editable && !(volume && event.key === " ")) return;
      if (target?.closest('[data-testid="player-timeline"]') && ["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
      if (state.blocked && !(target?.closest("[data-testid=player-drawer]") && (event.ctrlKey || event.altKey))) return;
      const isButton = target?.closest("button,a,[role=button],[role=tab]");
      if (isButton && (event.key === " " || event.key === "Enter")) return;
      if (event.key === "F11") {
        event.preventDefault();
        if (!event.repeat) state.fullscreen();
        return;
      }
      if (event.key === "Enter" && state.enterSkip()) {
        event.preventDefault();
        return;
      }
      if (event.key === "ArrowRight" && !event.ctrlKey && !event.shiftKey && !event.altKey && !event.metaKey) {
        event.preventDefault();
        if (!event.repeat) {
          state.wake();
          begin("keyboard", 350, () => {
            if (latest.current.shortcuts.seekForward === "ArrowRight") latest.current.run("seekForward");
            else {
              const action = PLAYER_SHORTCUT_ACTIONS.find((key) => latest.current.shortcuts[key] === "ArrowRight");
              if (action) latest.current.run(action);
            }
          });
        }
        return;
      }
      const action = shortcutAction(event, state.shortcuts);
      if (!action) return;
      event.preventDefault();
      if (event.repeat && ["playPause", "previousEpisode", "nextEpisode", "captureFrame"].includes(action)) return;
      state.wake();
      state.run(action);
    };
    const keyup = (event: KeyboardEvent) => {
      if (event.key === "ArrowRight") finish("keyboard", !event.isComposing && !latest.current.blocked);
    };
    const reset = () => { finish(); clearClick(); };
    window.addEventListener("keydown", keydown);
    window.addEventListener("keyup", keyup);
    window.addEventListener("blur", reset);
    return () => {
      reset();
      window.removeEventListener("keydown", keydown);
      window.removeEventListener("keyup", keyup);
      window.removeEventListener("blur", reset);
    };
  }, []);
  useEffect(() => { finish(); clearClick(); }, [bindings.generation, bindings.blocked]);

  const pointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (latest.current.blocked || hold.current || (event.button !== 0 && event.button !== 2)) return;
    const { pointerId, button, currentTarget } = event;
    currentTarget.setPointerCapture?.(pointerId);
    begin(pointerId, button === 0 ? 260 : 220, () => {
      if (button !== 0) return;
      const state = latest.current;
      if (!state.doubleClickFullscreen) {
        state.toggleControls();
      } else if (click.current !== null) {
        clearClick();
        state.fullscreen();
      } else {
        click.current = window.setTimeout(() => {
          click.current = null;
          latest.current.toggleControls();
        }, 180);
      }
    }, [event.clientX, event.clientY]);
  };
  return {
    onPointerDown: pointerDown,
    onPointerMove: (event: ReactPointerEvent<HTMLDivElement>) => {
      const current = hold.current;
      if (current?.id !== event.pointerId || !current.origin || current.active) return;
      if (Math.hypot(event.clientX - current.origin[0], event.clientY - current.origin[1]) > 8) finish(event.pointerId);
    },
    onPointerUp: (event: ReactPointerEvent<HTMLDivElement>) => {
      finish(event.pointerId, true);
      if (event.currentTarget.hasPointerCapture?.(event.pointerId)) event.currentTarget.releasePointerCapture(event.pointerId);
    },
    onPointerCancel: (event: ReactPointerEvent<HTMLDivElement>) => finish(event.pointerId),
    onLostPointerCapture: (event: ReactPointerEvent<HTMLDivElement>) => finish(event.pointerId),
    onContextMenu: (event: React.MouseEvent) => event.preventDefault(),
  };
}
