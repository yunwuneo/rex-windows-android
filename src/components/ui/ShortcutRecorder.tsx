import { useEffect, useRef, useState } from "react";
import { CloseIcon } from "@/design-system/icons";
import { Button } from "@/components/ui/Primitives";
import {
  RESERVED_SHORTCUTS,
  type PlayerShortcutAction,
  type PlayerShortcuts,
} from "@/types/phase4";

const MODIFIER_KEYS = new Set(["Control", "Alt", "Shift", "Meta"]);

/**
 * Normalize a browser KeyboardEvent into canonical `Ctrl+Alt+Shift+<Key>` form
 * aligned with `phase4-arch-review.md §2.1`.
 */
export function normalizeKeyboardShortcut(e: KeyboardEvent): string | null {
  if (MODIFIER_KEYS.has(e.key)) return null;

  let key = e.key;
  if (key === " ") {
    key = "Space";
  } else if (key.length === 1) {
    key = /^[a-z]$/.test(key) ? key.toUpperCase() : key;
  } else if (key === "Esc") {
    key = "Escape";
  }

  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey && !(key.length === 1 && !/^[A-Z0-9]$/.test(key))) {
    parts.push("Shift");
  }
  parts.push(key);

  const normalized = parts.join("+");
  if (normalized.length > 32) return null;
  return normalized;
}

export interface ShortcutConflictInfo {
  action: PlayerShortcutAction;
  conflictingAction: PlayerShortcutAction;
  shortcut: string;
}

export interface ShortcutRecorderLabels {
  unset: string;
  recording: string;
  clear: string;
  reservedHint: string;
  conflictPrompt: (otherActionLabel: string, shortcut: string) => string;
  replaceConfirm: string;
  cancel: string;
}

export interface ShortcutRecorderProps {
  action: PlayerShortcutAction;
  actionLabel: string;
  value: string | null;
  allShortcuts: PlayerShortcuts;
  actionLabels: Record<PlayerShortcutAction, string>;
  labels: ShortcutRecorderLabels;
  disabled?: boolean;
  /** Called with the updated full shortcuts object (including clearing conflicted action if confirmed). */
  onChangeShortcuts: (next: PlayerShortcuts) => void;
  /** Optional external conflict hook; if omitted, an inline confirm prompt is rendered. */
  onConflict?: (info: ShortcutConflictInfo) => void;
  "data-testid"?: string;
}

/**
 * Player shortcut recorder supporting 8 fixed actions:
 * - Click to record (`Ctrl+Alt+Shift+<Key>`)
 * - Delete/Backspace clears to `null`
 * - Esc cancels recording
 * - Reserved keys (`Escape`, `Alt+F4`, `Ctrl+W`, `Ctrl+Q`, `Alt+ArrowLeft/Right`, `F11`, `Tab`, `PrintScreen`) rejected
 * - Conflicts with another action ask for confirmation before clearing the conflicting action
 */
export function ShortcutRecorder({
  action,
  actionLabel,
  value,
  allShortcuts,
  actionLabels,
  labels,
  disabled = false,
  onChangeShortcuts,
  onConflict,
  "data-testid": testId,
}: ShortcutRecorderProps) {
  const [recording, setRecording] = useState(false);
  const [warning, setWarning] = useState<string | null>(null);
  const [pendingConflict, setPendingConflict] =
    useState<ShortcutConflictInfo | null>(null);
  const btnRef = useRef<HTMLButtonElement | null>(null);

  useEffect(() => {
    if (!recording) return;

    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();

      if (e.key === "Escape") {
        setRecording(false);
        setWarning(null);
        return;
      }

      if (
        (e.key === "Delete" || e.key === "Backspace") &&
        !e.ctrlKey &&
        !e.altKey &&
        !e.shiftKey
      ) {
        setRecording(false);
        setWarning(null);
        setPendingConflict(null);
        onChangeShortcuts({ ...allShortcuts, [action]: null });
        return;
      }

      const normalized = normalizeKeyboardShortcut(e);
      if (!normalized) return;

      if (RESERVED_SHORTCUTS.has(normalized)) {
        setWarning(`${labels.reservedHint} (${normalized})`);
        return;
      }

      // Check conflict against other actions
      const conflictEntry = (
        Object.entries(allShortcuts) as Array<
          [PlayerShortcutAction, string | null]
        >
      ).find(([k, v]) => k !== action && v === normalized);

      setRecording(false);
      setWarning(null);

      if (conflictEntry) {
        const info: ShortcutConflictInfo = {
          action,
          conflictingAction: conflictEntry[0],
          shortcut: normalized,
        };
        if (onConflict) {
          onConflict(info);
        } else {
          setPendingConflict(info);
        }
        return;
      }

      setPendingConflict(null);
      onChangeShortcuts({ ...allShortcuts, [action]: normalized });
    };

    const onBlur = () => {
      setRecording(false);
    };

    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("blur", onBlur);
    };
  }, [action, allShortcuts, labels.reservedHint, onChangeShortcuts, onConflict, recording]);

  const confirmReplace = () => {
    if (!pendingConflict) return;
    onChangeShortcuts({
      ...allShortcuts,
      [pendingConflict.conflictingAction]: null,
      [pendingConflict.action]: pendingConflict.shortcut,
    });
    setPendingConflict(null);
  };

  return (
    <div className="space-y-1.5">
      <div className="flex items-center gap-1.5">
        <button
          ref={btnRef}
          type="button"
          disabled={disabled}
          data-testid={testId ?? `shortcut-recorder-${action}`}
          data-recording={recording ? "true" : "false"}
          aria-label={`${actionLabel}: ${value ?? labels.unset}`}
          onClick={() => {
            if (disabled) return;
            setWarning(null);
            setPendingConflict(null);
            setRecording((prev) => !prev);
          }}
          onKeyDown={(e) => {
            if (!recording && (e.key === "Delete" || e.key === "Backspace")) {
              e.preventDefault();
              onChangeShortcuts({ ...allShortcuts, [action]: null });
            }
          }}
          className={`inline-flex h-8 min-w-[136px] cursor-pointer items-center justify-center rounded-control border px-3 text-[12px] font-medium tabular-nums transition-all duration-[140ms] disabled:cursor-not-allowed disabled:opacity-45 ${
            recording
              ? "border-accent bg-accent-soft text-accent shadow-[0_0_0_3px_var(--accent-soft)]"
              : value
                ? "border-line bg-group text-fg hover:border-line-strong"
                : "border-dashed border-line-strong bg-surface text-fg-subtle hover:text-fg"
          }`}
        >
          <span className="font-mono-code">
            {recording ? labels.recording : (value ?? labels.unset)}
          </span>
        </button>

        {value && !recording && (
          <button
            type="button"
            disabled={disabled}
            aria-label={labels.clear}
            title={labels.clear}
            onClick={() => {
              setWarning(null);
              setPendingConflict(null);
              onChangeShortcuts({ ...allShortcuts, [action]: null });
            }}
            className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-control text-fg-subtle transition-colors hover:bg-group hover:text-fg disabled:cursor-not-allowed disabled:opacity-40"
          >
            <CloseIcon size={13} />
          </button>
        )}
      </div>

      {warning && (
        <div
          role="alert"
          className="text-[12px] leading-[16px] text-warning"
        >
          {warning}
        </div>
      )}

      {pendingConflict && (
        <div
          role="alert"
          className="flex flex-wrap items-center justify-between gap-2 rounded-control border border-warning/35 bg-warning-soft px-3 py-2 text-[12px] text-fg"
        >
          <span>
            {labels.conflictPrompt(
              actionLabels[pendingConflict.conflictingAction],
              pendingConflict.shortcut,
            )}
          </span>
          <div className="flex items-center gap-1.5">
            <Button
              size="sm"
              variant="ghost"
              onClick={() => setPendingConflict(null)}
            >
              {labels.cancel}
            </Button>
            <Button size="sm" variant="primary" onClick={confirmReplace}>
              {labels.replaceConfirm}
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
