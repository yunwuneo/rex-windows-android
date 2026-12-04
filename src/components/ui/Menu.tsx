import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { CheckIcon } from "@/design-system/icons";

export interface MenuItemSpec {
  id: string;
  label: string;
  sublabel?: string;
  icon?: ReactNode;
  checked?: boolean;
  danger?: boolean;
  disabled?: boolean;
  dividerBefore?: boolean;
  onSelect?: () => void;
}

/** Floating glass menu positioned at viewport (x, y) or anchored below an element rect. */
export function FloatingMenu({
  open,
  onClose,
  anchorRect,
  point,
  items,
  minWidth = 200,
  align = "left",
}: {
  open: boolean;
  onClose: () => void;
  anchorRect?: DOMRect | null;
  point?: { x: number; y: number } | null;
  items: MenuItemSpec[];
  minWidth?: number;
  align?: "left" | "right";
}) {
  const menuRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState<{ left: number; top: number }>({
    left: 0,
    top: 0,
  });

  useLayoutEffect(() => {
    if (!open) return;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const rect = menuRef.current?.getBoundingClientRect();
    const w = rect?.width ?? minWidth;
    const h = rect?.height ?? 200;

    let left = point ? point.x : anchorRect ? (align === "right" ? anchorRect.right - w : anchorRect.left) : 16;
    let top = point ? point.y : anchorRect ? anchorRect.bottom + 6 : 16;

    if (left + w > vw - 12) left = Math.max(12, vw - w - 12);
    if (left < 12) left = 12;
    if (top + h > vh - 12) {
      top = anchorRect
        ? Math.max(12, anchorRect.top - h - 6)
        : Math.max(12, vh - h - 12);
    }
    setPos({ left, top });
  }, [open, anchorRect, point, minWidth, align, items.length]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onClose();
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("mousedown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("mousedown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open, onClose]);

  if (!open) return null;

  return createPortal(
    <div
      ref={menuRef}
      role="menu"
      className="rex-glass rex-popover-in fixed z-[60] rounded-card p-1.5 text-fg"
      style={{ left: pos.left, top: pos.top, minWidth }}
    >
      {items.map((item) => (
        <div key={item.id}>
          {item.dividerBefore && <div className="my-1 border-t border-line" />}
          <button
            type="button"
            role="menuitem"
            disabled={item.disabled}
            onClick={() => {
              if (item.disabled) return;
              onClose();
              item.onSelect?.();
            }}
            className={`flex w-full cursor-pointer items-center justify-between gap-3 rounded-control px-2.5 py-1.5 text-left text-[13px] transition-colors duration-[120ms] disabled:cursor-not-allowed disabled:opacity-45 ${
              item.danger
                ? "text-danger hover:bg-danger-soft"
                : "text-fg hover:bg-group"
            }`}
          >
            <div className="flex min-w-0 items-center gap-2.5">
              {item.icon && <span className="shrink-0 opacity-85">{item.icon}</span>}
              <div className="min-w-0">
                <div className="truncate font-medium leading-[18px]">
                  {item.label}
                </div>
                {item.sublabel && (
                  <div className="truncate text-[11px] text-fg-subtle">
                    {item.sublabel}
                  </div>
                )}
              </div>
            </div>
            {item.checked && (
              <CheckIcon size={14} className="shrink-0 text-accent" />
            )}
          </button>
        </div>
      ))}
    </div>,
    document.body,
  );
}
