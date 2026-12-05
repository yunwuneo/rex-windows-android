import { useRef, type ReactNode } from "react";

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
  icon?: ReactNode;
  badge?: number;
  disabled?: boolean;
}

export interface SegmentedControlProps<T extends string> {
  options: Array<SegmentedOption<T>>;
  value: T;
  onChange: (value: T) => void;
  size?: "md" | "sm";
  fullWidth?: boolean;
  className?: string;
  ariaLabel?: string;
  "data-testid"?: string;
}

/**
 * Enhanced SegmentedControl with roving `tabIndex`, `.focus()` sync, `md`/`sm` sizing,
 * optional icon & tabular-nums badge, and `fullWidth` support (Phase 4 UI/UX Spec §1.1).
 */
export function SegmentedControl<T extends string>({
  options,
  value,
  onChange,
  size = "md",
  fullWidth = false,
  className = "",
  ariaLabel,
  "data-testid": testId,
}: SegmentedControlProps<T>) {
  const btnRefs = useRef<Array<HTMLButtonElement | null>>([]);

  const selectAndFocus = (nextIdx: number) => {
    const opt = options[nextIdx];
    if (!opt || opt.disabled) return;
    onChange(opt.value);
    btnRefs.current[nextIdx]?.focus();
  };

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

  const handleKeyDown = (e: React.KeyboardEvent, idx: number) => {
    if (e.key === "ArrowRight") {
      e.preventDefault();
      const next = findNextEnabled(idx, 1);
      if (next >= 0) selectAndFocus(next);
    } else if (e.key === "ArrowLeft") {
      e.preventDefault();
      const prev = findNextEnabled(idx, -1);
      if (prev >= 0) selectAndFocus(prev);
    } else if (e.key === "Home") {
      e.preventDefault();
      const first = options.findIndex((o) => !o.disabled);
      if (first >= 0) selectAndFocus(first);
    } else if (e.key === "End") {
      e.preventDefault();
      for (let i = options.length - 1; i >= 0; i--) {
        if (!options[i].disabled) {
          selectAndFocus(i);
          break;
        }
      }
    }
  };

  const containerHeight = size === "sm" ? "h-8" : "h-9";
  const itemSizing =
    size === "sm"
      ? "h-[26px] px-2.5 text-[12px] gap-1.5"
      : "h-[30px] px-3.5 text-[14px] gap-1.5";

  const activeIdx = options.findIndex((o) => o.value === value);

  return (
    <div
      role="radiogroup"
      aria-label={ariaLabel}
      data-testid={testId}
      className={`${
        fullWidth ? "flex w-full" : "inline-flex"
      } ${containerHeight} items-center rounded-[10px] bg-group p-[3px] ${className}`}
    >
      {options.map((opt, idx) => {
        const active = opt.value === value;
        const isTabbable = active || (activeIdx === -1 && idx === 0);
        return (
          <button
            key={opt.value}
            ref={(el) => {
              btnRefs.current[idx] = el;
            }}
            type="button"
            role="radio"
            aria-checked={active}
            disabled={opt.disabled}
            tabIndex={isTabbable ? 0 : -1}
            onClick={() => {
              if (!opt.disabled) onChange(opt.value);
            }}
            onKeyDown={(e) => handleKeyDown(e, idx)}
            className={`inline-flex cursor-pointer items-center justify-center rounded-control font-medium transition-all duration-[180ms] disabled:cursor-not-allowed disabled:opacity-40 ${itemSizing} ${
              fullWidth ? "flex-1" : ""
            } ${
              active
                ? "bg-surface text-fg shadow-[0_1px_2px_rgb(0_0_0/0.12)]"
                : "text-fg-muted hover:text-fg"
            }`}
          >
            {opt.icon && <span className="shrink-0">{opt.icon}</span>}
            <span className="truncate">{opt.label}</span>
            {typeof opt.badge === "number" && (
              <span className="rounded-full bg-group px-1.5 text-[12px] font-semibold leading-[16px] text-fg-muted tabular-nums">
                {opt.badge}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}
