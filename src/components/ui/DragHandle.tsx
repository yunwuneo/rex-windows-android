import { useCallback, useRef, useState, type DragEvent, type PointerEvent } from "react";
import { GripIcon } from "@/design-system/icons";

export interface DragHandleProps {
  /** Human-readable label of the item being reordered (for ARIA & live announcements). */
  itemLabel: string;
  /** Axis for keyboard reordering: vertical (↑/↓) or horizontal (←/→). */
  orientation?: "vertical" | "horizontal";
  disabled?: boolean;
  /** Called when keyboard moves item by -1 or +1 while grabbed. */
  onKeyboardMove?: (delta: -1 | 1) => void;
  /** Called when keyboard grab starts (caller may snapshot current order for Esc rollback). */
  onKeyboardGrabStart?: () => void;
  /** Called when Space/Enter commits the keyboard reorder. */
  onKeyboardCommit?: () => void;
  /** Called when Escape cancels the keyboard reorder (restore snapshot). */
  onKeyboardCancel?: () => void;
  /** Pointer down hook for pointer-based drag orchestration. */
  onPointerDragStart?: (e: PointerEvent<HTMLButtonElement>) => void;
  draggable?: boolean;
  onDragStart?: (e: DragEvent<HTMLButtonElement>) => void;
  onDragEnd?: () => void;
  /** Optional external dragging indicator. */
  isDragging?: boolean;
  /** Localized strings for assistive live announcements. */
  announcements?: {
    grabbed?: string;
    movedUp?: string;
    movedDown?: string;
    committed?: string;
    cancelled?: string;
  };
  className?: string;
  "data-testid"?: string;
}

/**
 * Reorder grip handle supporting both Pointer drag and keyboard `Space + ↑/↓` loop
 * with `aria-live="assertive"` announcements (Phase 4 UI/UX Spec §1.1).
 */
export function DragHandle({
  itemLabel,
  orientation = "vertical",
  disabled = false,
  onKeyboardMove,
  onKeyboardGrabStart,
  onKeyboardCommit,
  onKeyboardCancel,
  onPointerDragStart,
  draggable,
  onDragStart,
  onDragEnd,
  isDragging = false,
  announcements,
  className = "",
  "data-testid": testId,
}: DragHandleProps) {
  const [grabbed, setGrabbed] = useState(false);
  const [liveText, setLiveText] = useState("");

  const announce = useCallback((msg: string) => {
    setLiveText("");
    window.requestAnimationFrame(() => setLiveText(msg));
  }, []);

  const handleKeyDown = (e: React.KeyboardEvent<HTMLButtonElement>) => {
    if (disabled) return;

    if (e.key === " ") {
      e.preventDefault();
      e.stopPropagation();
      if (!grabbed) {
        setGrabbed(true);
        onKeyboardGrabStart?.();
        announce(
          announcements?.grabbed ??
            `${itemLabel} grabbed. Use arrow keys to move, Enter to confirm, Escape to cancel.`,
        );
      } else {
        setGrabbed(false);
        onKeyboardCommit?.();
        announce(announcements?.committed ?? `${itemLabel} position saved.`);
      }
      return;
    }

    if (!grabbed) return;

    const prevKey = orientation === "horizontal" ? "ArrowLeft" : "ArrowUp";
    const nextKey = orientation === "horizontal" ? "ArrowRight" : "ArrowDown";

    if (e.key === prevKey) {
      e.preventDefault();
      e.stopPropagation();
      onKeyboardMove?.(-1);
      announce(announcements?.movedUp ?? `Moved ${itemLabel} earlier.`);
    } else if (e.key === nextKey) {
      e.preventDefault();
      e.stopPropagation();
      onKeyboardMove?.(1);
      announce(announcements?.movedDown ?? `Moved ${itemLabel} later.`);
    } else if (e.key === "Enter") {
      e.preventDefault();
      e.stopPropagation();
      setGrabbed(false);
      onKeyboardCommit?.();
      announce(announcements?.committed ?? `${itemLabel} position saved.`);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      setGrabbed(false);
      onKeyboardCancel?.();
      announce(announcements?.cancelled ?? `Reorder cancelled.`);
    }
  };

  return (
    <>
      <button
        type="button"
        disabled={disabled}
        aria-label={itemLabel}
        aria-pressed={grabbed}
        aria-roledescription="reorder handle"
        data-testid={testId}
        data-grabbed={grabbed ? "true" : "false"}
        draggable={!disabled && draggable}
        onDragStart={onDragStart}
        onDragEnd={onDragEnd}
        onKeyDown={handleKeyDown}
        onBlur={() => {
          if (grabbed) {
            setGrabbed(false);
            onKeyboardCommit?.();
          }
        }}
        onPointerDown={(e) => {
          if (disabled) return;
          onPointerDragStart?.(e);
        }}
        className={`inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-control transition-colors duration-[140ms] disabled:cursor-not-allowed disabled:opacity-40 ${
          grabbed || isDragging
            ? "cursor-grabbing bg-accent-soft text-accent ring-2 ring-accent"
            : "cursor-grab text-fg-subtle hover:bg-group hover:text-fg"
        } ${className}`}
      >
        <GripIcon size={16} />
      </button>
      <span className="sr-only" aria-live="assertive" aria-atomic="true">
        {liveText}
      </span>
    </>
  );
}

/** 2px accent drop indicator line with 6px left anchor dot (§1.1). */
export function DropIndicator({ className = "" }: { className?: string }) {
  return (
    <div
      aria-hidden="true"
      className={`pointer-events-none relative my-0.5 flex items-center ${className}`}
    >
      <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-accent" />
      <span className="h-[2px] flex-1 bg-accent" />
    </div>
  );
}

export function useListDrag<T extends string>(
  ids: readonly T[],
  move: (index: number, delta: number) => void,
  options: { horizontal?: boolean; canMove?: (from: number, to: number) => boolean } = {},
) {
  const source = useRef<T | null>(null);
  const [dragging, setDragging] = useState<T | null>(null);
  const [over, setOver] = useState<T | null>(null);

  const end = () => {
    source.current = null;
    setDragging(null);
    setOver(null);
  };

  const indices = (id: T) => {
    if (!source.current || source.current === id) return;
    const from = ids.indexOf(source.current);
    const to = ids.indexOf(id);
    if (from >= 0 && to >= 0 && (options.canMove?.(from, to) ?? true)) return { from, to };
  };

  return {
    handleProps: (id: T) => ({
      draggable: true,
      isDragging: dragging === id,
      onDragStart: (event: DragEvent<HTMLButtonElement>) => {
        source.current = id;
        setDragging(id);
        event.dataTransfer.effectAllowed = "move";
        event.dataTransfer.setData("text/plain", id);
      },
      onDragEnd: end,
    }),
    targetProps: (id: T) => ({
      onDragOver: (event: DragEvent<HTMLElement>) => {
        if (!indices(id)) return;
        event.preventDefault();
        event.dataTransfer.dropEffect = "move";
        setOver(id);
      },
      onDragLeave: (event: DragEvent<HTMLElement>) => {
        if (event.relatedTarget instanceof Node && event.currentTarget.contains(event.relatedTarget)) return;
        setOver((previous) => previous === id ? null : previous);
      },
      onDrop: (event: DragEvent<HTMLElement>) => {
        const target = indices(id);
        if (!target) return;
        event.preventDefault();
        end();
        move(target.from, target.to - target.from);
      },
    }),
    indicator: (id: T) => {
      const target = over === id ? indices(id) : undefined;
      if (!target) return null;
      const before = target.to < target.from;
      const className = options.horizontal
        ? `!absolute top-1/2 w-16 -translate-y-1/2 rotate-90 ${before ? "-left-8" : "-right-8"}`
        : `!absolute inset-x-0 z-10 ${before ? "-top-1" : "-bottom-1"}`;
      return <DropIndicator className={className} />;
    },
  };
}
