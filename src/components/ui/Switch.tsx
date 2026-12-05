import { useId, type ReactNode } from "react";
import { SpinnerIcon } from "@/design-system/icons";

export interface SwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label?: ReactNode;
  description?: ReactNode;
  disabled?: boolean;
  loading?: boolean;
  ariaLabel?: string;
  className?: string;
  id?: string;
  "data-testid"?: string;
}

/**
 * Accessible toggle switch per Phase 4 UI/UX Spec §1.1:
 * Track 38x22px, thumb 18x18px, 160ms standard easing, loading spinner guard.
 */
export function Switch({
  checked,
  onChange,
  label,
  description,
  disabled = false,
  loading = false,
  ariaLabel,
  className = "",
  id,
  "data-testid": testId,
}: SwitchProps) {
  const autoId = useId();
  const labelId = `${autoId}-label`;
  const descId = `${autoId}-desc`;
  const isDisabled = disabled || loading;

  const toggle = () => {
    if (isDisabled) return;
    onChange(!checked);
  };

  const control = (
    <button
      id={id}
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={!label ? ariaLabel : undefined}
      aria-labelledby={label ? labelId : undefined}
      aria-describedby={description ? descId : undefined}
      aria-busy={loading || undefined}
      disabled={isDisabled}
      data-testid={testId}
      onClick={toggle}
      onKeyDown={(e) => {
        if (e.key === " " || e.key === "Enter") {
          e.preventDefault();
          toggle();
        }
      }}
      className={`relative inline-flex h-[22px] w-[38px] shrink-0 cursor-pointer items-center rounded-full p-[2px] transition-colors duration-[160ms] ease-[var(--ease-standard)] disabled:cursor-not-allowed disabled:opacity-45 ${
        checked ? "bg-accent" : "bg-line-strong"
      }`}
    >
      <span
        className={`flex h-[18px] w-[18px] items-center justify-center rounded-full shadow-[0_1px_2px_rgb(0_0_0/0.22)] transition-transform duration-[160ms] ease-[var(--ease-standard)] ${
          checked
            ? "translate-x-[16px] bg-on-accent text-accent"
            : "translate-x-0 bg-surface text-fg-muted"
        }`}
      >
        {loading && <SpinnerIcon size={10} />}
      </span>
    </button>
  );

  if (!label && !description) {
    return <span className={`inline-flex items-center ${className}`}>{control}</span>;
  }

  return (
    <div
      className={`flex items-center justify-between gap-4 ${
        isDisabled ? "opacity-60" : ""
      } ${className}`}
    >
      <div
        className={`min-w-0 flex-1 ${isDisabled ? "cursor-not-allowed" : "cursor-pointer"}`}
        onClick={toggle}
      >
        {label && (
          <div
            id={labelId}
            className="text-[14px] font-medium leading-[20px] text-fg"
          >
            {label}
          </div>
        )}
        {description && (
          <div
            id={descId}
            className="mt-0.5 text-[12px] leading-[16px] text-fg-muted"
          >
            {description}
          </div>
        )}
      </div>
      {control}
    </div>
  );
}
