import {
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { createPortal } from "react-dom";
import { CheckIcon, ChevronDownIcon } from "@/design-system/icons";

export interface SelectOption<T extends string = string> {
  value: T;
  label: string;
  description?: string;
  icon?: ReactNode;
  group?: string;
  disabled?: boolean;
}

export interface SelectProps<T extends string = string> {
  options: Array<SelectOption<T>>;
  value: T;
  onChange: (value: T) => void;
  size?: "md" | "sm";
  placeholder?: string;
  disabled?: boolean;
  ariaLabel?: string;
  ariaDescribedBy?: string;
  className?: string;
  popoverMinWidth?: number;
  "data-testid"?: string;
}

/**
 * Custom glass-popover Select component (NO native `<select>`) per Phase 4 UI/UX Spec §1.1.
 * Full combobox/listbox ARIA, Arrow/Home/End/Enter/Esc + typeahead, viewport edge flip.
 */
export function Select<T extends string = string>({
  options,
  value,
  onChange,
  size = "md",
  placeholder,
  disabled = false,
  ariaLabel,
  ariaDescribedBy,
  className = "",
  popoverMinWidth,
  "data-testid": testId,
}: SelectProps<T>) {
  const listboxId = useId();
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const popoverRef = useRef<HTMLDivElement | null>(null);
  const typeaheadRef = useRef<{ buffer: string; timer: number | null }>({
    buffer: "",
    timer: null,
  });

  const [open, setOpen] = useState(false);
  const [highlightedIdx, setHighlightedIdx] = useState<number>(-1);
  const [pos, setPos] = useState<{
    left: number;
    top: number;
    minWidth: number;
  }>({ left: 0, top: 0, minWidth: 160 });

  const selectedOption = useMemo(
    () => options.find((o) => o.value === value),
    [options, value],
  );

  // Group options while keeping flat index for keyboard navigation
  const groupedSections = useMemo(() => {
    const sections: Array<{
      group?: string;
      items: Array<{ opt: SelectOption<T>; flatIndex: number }>;
    }> = [];
    const byGroup = new Map<string | undefined, number>();

    options.forEach((opt, flatIndex) => {
      const key = opt.group;
      let secIdx = byGroup.get(key);
      if (secIdx === undefined) {
        secIdx = sections.length;
        byGroup.set(key, secIdx);
        sections.push({ group: key, items: [] });
      }
      sections[secIdx].items.push({ opt, flatIndex });
    });

    return sections;
  }, [options]);

  const findNextEnabled = (start: number, step: 1 | -1): number => {
    const len = options.length;
    if (len === 0) return -1;
    let idx = start;
    for (let i = 0; i < len; i++) {
      idx = (idx + step + len) % len;
      if (!options[idx]?.disabled) return idx;
    }
    return -1;
  };

  const openMenu = () => {
    if (disabled) return;
    const selIdx = options.findIndex((o) => o.value === value && !o.disabled);
    setHighlightedIdx(
      selIdx >= 0 ? selIdx : options.findIndex((o) => !o.disabled),
    );
    setOpen(true);
  };

  const closeMenu = (restoreFocus = false) => {
    setOpen(false);
    if (restoreFocus) {
      triggerRef.current?.focus();
    }
  };

  const commitIndex = (idx: number) => {
    const opt = options[idx];
    if (!opt || opt.disabled) return;
    onChange(opt.value);
    closeMenu(true);
  };

  useLayoutEffect(() => {
    if (!open || !triggerRef.current) return;
    const rect = triggerRef.current.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const minW = Math.max(rect.width, popoverMinWidth ?? 0);
    const popRect = popoverRef.current?.getBoundingClientRect();
    const popW = popRect?.width ?? minW;
    const popH = Math.min(popRect?.height ?? 220, 280);

    let left = rect.left;
    if (left + popW > vw - 12) left = Math.max(12, vw - popW - 12);

    const spaceBelow = vh - rect.bottom - 12;
    const spaceAbove = rect.top - 12;
    let top = rect.bottom + 6;
    if (spaceBelow < popH && spaceAbove > spaceBelow) {
      top = Math.max(12, rect.top - popH - 6);
    }

    setPos({ left, top, minWidth: minW });
  }, [open, options.length, popoverMinWidth]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (
        popoverRef.current?.contains(target) ||
        triggerRef.current?.contains(target)
      ) {
        return;
      }
      closeMenu(false);
    };
    const onEscape = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopImmediatePropagation();
      closeMenu(true);
    };
    window.addEventListener("mousedown", onPointerDown, true);
    window.addEventListener("keydown", onEscape, true);
    return () => {
      window.removeEventListener("mousedown", onPointerDown, true);
      window.removeEventListener("keydown", onEscape, true);
    };
  }, [open]);

  // Scroll highlighted option into view
  useEffect(() => {
    if (!open || highlightedIdx < 0 || !popoverRef.current) return;
    const el = popoverRef.current.querySelector<HTMLElement>(
      `[data-option-idx="${highlightedIdx}"]`,
    );
    el?.scrollIntoView({ block: "nearest" });
  }, [open, highlightedIdx]);

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (disabled) return;

    if (!open) {
      if (
        e.key === "ArrowDown" ||
        e.key === "ArrowUp" ||
        e.key === "Enter" ||
        e.key === " "
      ) {
        e.preventDefault();
        openMenu();
      }
      return;
    }

    if (e.key === "ArrowDown") {
      e.preventDefault();
      setHighlightedIdx((cur) => findNextEnabled(cur, 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setHighlightedIdx((cur) =>
        findNextEnabled(cur < 0 ? options.length : cur, -1),
      );
    } else if (e.key === "Home") {
      e.preventDefault();
      setHighlightedIdx(options.findIndex((o) => !o.disabled));
    } else if (e.key === "End") {
      e.preventDefault();
      for (let i = options.length - 1; i >= 0; i--) {
        if (!options[i].disabled) {
          setHighlightedIdx(i);
          break;
        }
      }
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      if (highlightedIdx >= 0) commitIndex(highlightedIdx);
    } else if (e.key === "Tab") {
      closeMenu(false);
    } else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
      // Typeahead jump
      if (typeaheadRef.current.timer !== null) {
        window.clearTimeout(typeaheadRef.current.timer);
      }
      typeaheadRef.current.buffer += e.key.toLowerCase();
      const q = typeaheadRef.current.buffer;
      const match = options.findIndex(
        (o) => !o.disabled && o.label.toLowerCase().startsWith(q),
      );
      if (match >= 0) {
        setHighlightedIdx(match);
      }
      typeaheadRef.current.timer = window.setTimeout(() => {
        typeaheadRef.current.buffer = "";
        typeaheadRef.current.timer = null;
      }, 600);
    }
  };

  const triggerSizeCls =
    size === "sm" ? "h-8 text-[12px]" : "h-9 text-[14px]";

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        role="combobox"
        aria-expanded={open}
        aria-haspopup="listbox"
        aria-controls={open ? listboxId : undefined}
        aria-activedescendant={
          open && highlightedIdx >= 0
            ? `${listboxId}-opt-${highlightedIdx}`
            : undefined
        }
        aria-label={ariaLabel}
        aria-describedby={ariaDescribedBy}
        disabled={disabled}
        data-testid={testId}
        onClick={() => (open ? closeMenu(false) : openMenu())}
        onKeyDown={handleKeyDown}
        className={`inline-flex cursor-pointer items-center justify-between gap-2 rounded-control border border-line bg-surface pl-3 pr-2.5 text-left font-medium text-fg transition-colors duration-[140ms] hover:border-line-strong disabled:cursor-not-allowed disabled:opacity-45 ${
          open ? "border-accent shadow-[0_0_0_3px_var(--accent-soft)]" : ""
        } ${triggerSizeCls} ${className}`}
      >
        <span className="flex min-w-0 items-center gap-2 truncate">
          {selectedOption?.icon && (
            <span className="shrink-0 opacity-85">{selectedOption.icon}</span>
          )}
          <span
            className={`truncate ${
              selectedOption ? "text-fg" : "text-fg-subtle"
            }`}
          >
            {selectedOption?.label ?? placeholder ?? ""}
          </span>
        </span>
        <ChevronDownIcon
          size={14}
          className={`shrink-0 text-fg-muted transition-transform duration-[160ms] ${
            open ? "rotate-180" : ""
          }`}
        />
      </button>

      {open &&
        createPortal(
          <div
            ref={popoverRef}
            id={listboxId}
            role="listbox"
            aria-label={ariaLabel}
            className="rex-glass rex-popover-in rex-scroll fixed z-[90] max-h-[280px] rounded-card p-1.5 text-fg"
            style={{
              left: pos.left,
              top: pos.top,
              minWidth: pos.minWidth,
            }}
          >
            {groupedSections.map((sec, sIdx) => (
              <div key={sec.group ?? `sec-${sIdx}`}>
                {sec.group && (
                  <div className="px-2.5 pb-1 pt-1.5 text-[12px] font-medium text-fg-subtle">
                    {sec.group}
                  </div>
                )}
                {sec.items.map(({ opt, flatIndex }) => {
                  const selected = opt.value === value;
                  const highlighted = flatIndex === highlightedIdx;
                  return (
                    <button
                      key={opt.value}
                      id={`${listboxId}-opt-${flatIndex}`}
                      data-option-idx={flatIndex}
                      type="button"
                      role="option"
                      aria-selected={selected}
                      disabled={opt.disabled}
                      onMouseEnter={() => {
                        if (!opt.disabled) setHighlightedIdx(flatIndex);
                      }}
                      onClick={() => commitIndex(flatIndex)}
                      className={`flex min-h-[32px] w-full cursor-pointer items-center justify-between gap-2.5 rounded-control px-2.5 py-1.5 text-left transition-colors duration-[120ms] disabled:cursor-not-allowed disabled:opacity-40 ${
                        highlighted
                          ? "bg-group text-fg"
                          : selected
                            ? "bg-accent-soft/60 text-fg"
                            : "text-fg hover:bg-group"
                      }`}
                    >
                      <div className="flex min-w-0 items-center gap-2">
                        {opt.icon && (
                          <span className="shrink-0 opacity-85">{opt.icon}</span>
                        )}
                        <div className="min-w-0">
                          <div className="truncate text-[14px] leading-[18px] font-medium">
                            {opt.label}
                          </div>
                          {opt.description && (
                            <div className="truncate text-[12px] leading-[16px] text-fg-muted">
                              {opt.description}
                            </div>
                          )}
                        </div>
                      </div>
                      {selected && (
                        <CheckIcon size={14} className="shrink-0 text-accent" />
                      )}
                    </button>
                  );
                })}
              </div>
            ))}
          </div>,
          document.body,
        )}
    </>
  );
}
