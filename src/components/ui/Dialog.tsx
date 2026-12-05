import { useEffect, useRef, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { CloseIcon } from "@/design-system/icons";
import { IconButton } from "@/components/ui/Primitives";

export interface DialogProps {
  open: boolean;
  onClose: () => void;
  title: string;
  subtitle?: string;
  width?: 420 | 440 | 480 | 520 | 600 | 640;
  busy?: boolean;
  children: ReactNode;
  footer?: ReactNode;
}

export function Dialog({
  open,
  onClose,
  title,
  subtitle,
  width = 480,
  busy = false,
  children,
  footer,
}: DialogProps) {
  const panelRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const prevFocused = document.activeElement as HTMLElement | null;

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (document.querySelector('[role="listbox"]')) return;
        e.stopPropagation();
        if (!busy) onClose();
      } else if (e.key === "Tab" && panelRef.current) {
        const focusables = panelRef.current.querySelectorAll<HTMLElement>(
          'button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])',
        );
        if (focusables.length === 0) return;
        const first = focusables[0];
        const last = focusables[focusables.length - 1];
        if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first.focus();
        }
      }
    };

    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      prevFocused?.focus?.();
    };
  }, [open, busy, onClose]);

  if (!open) return null;

  return createPortal(
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-4"
      style={{ backgroundColor: "var(--scrim)" }}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !busy) {
          onClose();
        }
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        className="rex-glass rex-popover-in flex max-h-[min(720px,calc(100vh-64px))] w-full flex-col overflow-hidden rounded-panel text-fg"
        style={{ maxWidth: width }}
      >
        {/* Header 56px */}
        <div className="flex h-14 shrink-0 items-center justify-between border-b border-line px-6">
          <h2 className="truncate text-[16px] font-semibold">{title}</h2>
          <IconButton
            label="Close"
            size="md"
            disabled={busy}
            onClick={onClose}
          >
            <CloseIcon size={16} />
          </IconButton>
        </div>

        {/* Body */}
        <div className="rex-scroll flex-1 px-6 py-5">
          {subtitle && (
            <p className="mb-4 text-[14px] leading-[22px] text-fg-muted">
              {subtitle}
            </p>
          )}
          {children}
        </div>

        {/* Footer */}
        {footer && (
          <div className="flex shrink-0 items-center justify-between gap-2 border-t border-line px-6 py-4">
            {footer}
          </div>
        )}
      </div>
    </div>,
    document.body,
  );
}
