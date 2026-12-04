import {
  forwardRef,
  useEffect,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type InputHTMLAttributes,
  type ReactNode,
} from "react";
import {
  AlertCircleIcon,
  AlertTriangleIcon,
  CloseIcon,
  CloudIcon,
  FolderNetworkIcon,
  KeyIcon,
  SearchIcon,
  SpinnerIcon,
  WifiOffIcon,
} from "@/design-system/icons";
import type { CloudDriveKind } from "@/types/phase1";

// ---------------------------------------------------------------------------
// Button
// ---------------------------------------------------------------------------

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";
export type ButtonSize = "md" | "sm";

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  loading?: boolean;
  loadingText?: string;
  leftIcon?: ReactNode;
  rightIcon?: ReactNode;
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(
  (
    {
      variant = "secondary",
      size = "md",
      loading = false,
      loadingText,
      leftIcon,
      rightIcon,
      disabled,
      className = "",
      children,
      ...rest
    },
    ref,
  ) => {
    const sizeCls =
      size === "sm"
        ? "h-8 px-3 text-[13px] gap-1.5"
        : "h-10 px-5 text-[14px] gap-2";

    const variantCls =
      variant === "primary"
        ? "bg-accent text-on-accent font-semibold hover:brightness-105 active:brightness-95"
        : variant === "secondary"
          ? "bg-surface text-fg border border-line font-medium hover:border-line-strong hover:bg-group"
          : variant === "danger"
            ? "bg-surface text-danger border border-line font-medium hover:bg-danger-soft hover:border-danger/40"
            : "bg-transparent text-fg-muted font-medium hover:bg-group hover:text-fg";

    return (
      <button
        ref={ref}
        type={rest.type ?? "button"}
        disabled={disabled || loading}
        className={`inline-flex shrink-0 cursor-pointer items-center justify-center rounded-control transition-[background-color,border-color,filter,opacity] duration-[140ms] disabled:cursor-not-allowed disabled:opacity-45 ${sizeCls} ${variantCls} ${className}`}
        {...rest}
      >
        {loading ? (
          <>
            <SpinnerIcon size={16} />
            <span>{loadingText ?? children}</span>
          </>
        ) : (
          <>
            {leftIcon}
            <span>{children}</span>
            {rightIcon}
          </>
        )}
      </button>
    );
  },
);
Button.displayName = "Button";

// ---------------------------------------------------------------------------
// IconButton
// ---------------------------------------------------------------------------

export interface IconButtonProps
  extends ButtonHTMLAttributes<HTMLButtonElement> {
  label: string;
  size?: "lg" | "md" | "sm";
  variant?: "surface" | "ghost" | "glass" | "accentSoft";
  active?: boolean;
}

export const IconButton = forwardRef<HTMLButtonElement, IconButtonProps>(
  (
    {
      label,
      size = "md",
      variant = "ghost",
      active = false,
      className = "",
      children,
      ...rest
    },
    ref,
  ) => {
    const dim =
      size === "lg" ? "h-10 w-10" : size === "sm" ? "h-7 w-7" : "h-8 w-8";
    const tone =
      variant === "glass"
        ? "rex-glass text-fg hover:brightness-105"
        : variant === "surface"
          ? active
            ? "bg-accent-soft text-accent border border-accent/35"
            : "bg-surface text-fg border border-line hover:border-line-strong hover:bg-group"
          : variant === "accentSoft"
            ? "bg-accent-soft text-accent hover:brightness-105"
            : active
              ? "bg-accent-soft text-accent"
              : "bg-transparent text-fg-muted hover:bg-group hover:text-fg";

    return (
      <button
        ref={ref}
        type={rest.type ?? "button"}
        aria-label={label}
        title={rest.title ?? label}
        className={`inline-flex shrink-0 cursor-pointer items-center justify-center rounded-control transition-colors duration-[140ms] disabled:cursor-not-allowed disabled:opacity-40 ${dim} ${tone} ${className}`}
        {...rest}
      >
        {children}
      </button>
    );
  },
);
IconButton.displayName = "IconButton";

// ---------------------------------------------------------------------------
// SegmentedControl
// ---------------------------------------------------------------------------

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
}

export function SegmentedControl<T extends string>({
  options,
  value,
  onChange,
  className = "",
  ariaLabel,
}: {
  options: Array<SegmentedOption<T>>;
  value: T;
  onChange: (value: T) => void;
  className?: string;
  ariaLabel?: string;
}) {
  const handleKeyDown = (e: React.KeyboardEvent, idx: number) => {
    if (e.key === "ArrowRight") {
      e.preventDefault();
      const next = options[(idx + 1) % options.length];
      if (next) onChange(next.value);
    } else if (e.key === "ArrowLeft") {
      e.preventDefault();
      const prev = options[(idx - 1 + options.length) % options.length];
      if (prev) onChange(prev.value);
    }
  };

  return (
    <div
      role="radiogroup"
      aria-label={ariaLabel}
      className={`inline-flex h-9 items-center rounded-[10px] bg-group p-[3px] ${className}`}
    >
      {options.map((opt, idx) => {
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            role="radio"
            aria-checked={active}
            onClick={() => onChange(opt.value)}
            onKeyDown={(e) => handleKeyDown(e, idx)}
            className={`h-[30px] cursor-pointer rounded-control px-3.5 text-[14px] font-medium transition-all duration-[180ms] ${
              active
                ? "bg-surface text-fg shadow-[0_1px_2px_rgb(0_0_0/0.12)]"
                : "text-fg-muted hover:text-fg"
            }`}
          >
            {opt.label}
          </button>
        );
      })}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Chip
// ---------------------------------------------------------------------------

export function Chip({
  active = false,
  onClick,
  children,
  className = "",
  rightIcon,
}: {
  active?: boolean;
  onClick?: () => void;
  children: ReactNode;
  className?: string;
  rightIcon?: ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`inline-flex h-[30px] shrink-0 cursor-pointer items-center gap-1.5 rounded-full px-3 text-[13px] font-medium transition-colors duration-[140ms] ${
        active
          ? "bg-accent-soft text-accent"
          : "border border-line text-fg-muted hover:bg-group hover:text-fg"
      } ${className}`}
    >
      <span>{children}</span>
      {rightIcon}
    </button>
  );
}

// ---------------------------------------------------------------------------
// TextField
// ---------------------------------------------------------------------------

export interface TextFieldProps extends InputHTMLAttributes<HTMLInputElement> {
  label?: string;
  helperText?: ReactNode;
  error?: string | null;
  rightAdornment?: ReactNode;
  labelAdornment?: ReactNode;
}

export const TextField = forwardRef<HTMLInputElement, TextFieldProps>(
  (
    {
      label,
      helperText,
      error,
      rightAdornment,
      labelAdornment,
      className = "",
      id,
      ...rest
    },
    ref,
  ) => {
    return (
      <div className="space-y-1.5">
        {label && (
          <div className="flex items-center justify-between gap-2">
            <label
              htmlFor={id}
              className="text-[13px] font-medium text-fg"
            >
              {label}
            </label>
            {labelAdornment}
          </div>
        )}
        <div className="relative flex items-center">
          <input
            ref={ref}
            id={id}
            className={`h-9 w-full rounded-control border bg-surface px-3 text-[14px] text-fg placeholder:text-fg-subtle transition-all duration-[140ms] focus:outline-none ${
              error
                ? "border-danger focus:border-danger focus:shadow-[0_0_0_3px_var(--danger-soft)]"
                : "border-line focus:border-accent focus:shadow-[0_0_0_3px_var(--accent-soft)]"
            } ${rightAdornment ? "pr-9" : ""} ${className}`}
            {...rest}
          />
          {rightAdornment && (
            <div className="absolute right-1.5 flex items-center">
              {rightAdornment}
            </div>
          )}
        </div>
        {error ? (
          <div className="flex items-center gap-1.5 text-[12px] text-danger">
            <AlertCircleIcon size={12} className="shrink-0" />
            <span>{error}</span>
          </div>
        ) : helperText ? (
          <div className="text-[12px] text-fg-subtle">{helperText}</div>
        ) : null}
      </div>
    );
  },
);
TextField.displayName = "TextField";

// ---------------------------------------------------------------------------
// SearchField (300ms debounced with IME composition guard)
// ---------------------------------------------------------------------------

export function SearchField({
  value,
  onChange,
  placeholder,
  height = 36,
  className = "",
  autoFocus,
}: {
  value: string;
  onChange: (debouncedValue: string) => void;
  placeholder?: string;
  height?: 36 | 40;
  className?: string;
  autoFocus?: boolean;
}) {
  const [local, setLocal] = useState(value);
  const composingRef = useRef(false);
  const timerRef = useRef<number | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    setLocal(value);
  }, [value]);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    };
  }, []);

  const scheduleEmit = (next: string) => {
    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(() => {
      onChange(next);
      timerRef.current = null;
    }, 300);
  };

  return (
    <div
      className={`relative flex items-center ${className}`}
      style={{ height }}
    >
      <SearchIcon
        size={16}
        className="pointer-events-none absolute left-3 text-fg-subtle"
      />
      <input
        ref={inputRef}
        type="text"
        value={local}
        autoFocus={autoFocus}
        placeholder={placeholder}
        onCompositionStart={() => {
          composingRef.current = true;
        }}
        onCompositionEnd={(e) => {
          composingRef.current = false;
          const next = e.currentTarget.value;
          setLocal(next);
          scheduleEmit(next);
        }}
        onChange={(e) => {
          const next = e.target.value;
          setLocal(next);
          if (!composingRef.current) {
            scheduleEmit(next);
          }
        }}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.preventDefault();
            if (local) {
              setLocal("");
              if (timerRef.current !== null) {
                window.clearTimeout(timerRef.current);
              }
              onChange("");
            } else {
              inputRef.current?.blur();
            }
          }
        }}
        className="h-full w-full rounded-control border border-line bg-surface pl-9 pr-8 text-[14px] text-fg placeholder:text-fg-subtle transition-all duration-[140ms] focus:border-accent focus:shadow-[0_0_0_3px_var(--accent-soft)] focus:outline-none"
      />
      {local && (
        <button
          type="button"
          aria-label="Clear search"
          onClick={() => {
            setLocal("");
            if (timerRef.current !== null) window.clearTimeout(timerRef.current);
            onChange("");
            inputRef.current?.focus();
          }}
          className="absolute right-2 flex h-5 w-5 cursor-pointer items-center justify-center rounded-full text-fg-muted hover:bg-group hover:text-fg"
        >
          <CloseIcon size={12} />
        </button>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// StatusPill (§2.3)
// ---------------------------------------------------------------------------

export type ConnectionStatus =
  | "connected"
  | "checking"
  | "refreshing"
  | "offline"
  | "authExpired"
  | "notConnected";

export function StatusPill({
  status,
  label,
}: {
  status: ConnectionStatus;
  label: string;
}) {
  const tone =
    status === "connected"
      ? "bg-success-soft text-success"
      : status === "offline"
        ? "bg-warning-soft text-warning"
        : status === "authExpired"
          ? "bg-danger-soft text-danger"
          : status === "notConnected"
            ? "bg-group text-fg-subtle"
            : "bg-group text-fg-muted";

  return (
    <span
      className={`inline-flex h-[22px] shrink-0 items-center gap-1.5 rounded-full px-2 text-[12px] font-medium ${tone}`}
    >
      {status === "checking" || status === "refreshing" ? (
        <SpinnerIcon size={10} />
      ) : status === "offline" ? (
        <WifiOffIcon size={12} />
      ) : status === "authExpired" ? (
        <KeyIcon size={12} />
      ) : (
        <span
          className="h-1.5 w-1.5 rounded-full"
          style={{
            backgroundColor:
              status === "connected" ? "var(--success)" : "currentColor",
          }}
        />
      )}
      <span>{label}</span>
    </span>
  );
}

// ---------------------------------------------------------------------------
// SpecBadge
// ---------------------------------------------------------------------------

export function SpecBadge({
  children,
  accent = false,
  tone,
  className = "",
}: {
  children: ReactNode;
  accent?: boolean;
  tone?: "default" | "accent" | "success" | "warning" | "danger";
  className?: string;
}) {
  const resolved = tone ?? (accent ? "accent" : "default");
  const cls =
    resolved === "accent"
      ? "bg-accent-soft text-accent"
      : resolved === "success"
        ? "bg-success-soft text-success"
        : resolved === "warning"
          ? "bg-warning-soft text-warning"
          : resolved === "danger"
            ? "bg-danger-soft text-danger"
            : "bg-group text-fg-muted";

  return (
    <span
      className={`inline-flex h-5 shrink-0 items-center rounded-[6px] px-1.5 text-[11px] font-semibold leading-none tabular-nums ${cls} ${className}`}
    >
      {children}
    </span>
  );
}

// ---------------------------------------------------------------------------
// ProgressBar
// ---------------------------------------------------------------------------

export function ProgressBar({
  percent,
  height = 3,
  onMedia = false,
  className = "",
}: {
  percent: number;
  height?: 2 | 3 | 4;
  onMedia?: boolean;
  className?: string;
}) {
  const clamped = Math.max(0, Math.min(100, percent));
  return (
    <div
      className={`w-full overflow-hidden rounded-full ${className}`}
      style={{
        height,
        backgroundColor: onMedia ? "rgb(255 255 255 / 0.28)" : "var(--line)",
      }}
    >
      <div
        className="h-full rounded-full bg-accent transition-[width] duration-[400ms] ease-[var(--ease-standard)]"
        style={{ width: `${clamped}%` }}
      />
    </div>
  );
}

// ---------------------------------------------------------------------------
// Skeleton
// ---------------------------------------------------------------------------

export function Skeleton({ className = "" }: { className?: string }) {
  return <div className={`rex-skeleton rounded-control ${className}`} />;
}

// ---------------------------------------------------------------------------
// EmptyState
// ---------------------------------------------------------------------------

export function EmptyState({
  illustration,
  title,
  description,
  actions,
  className = "",
}: {
  illustration?: ReactNode;
  title: string;
  description?: string;
  actions?: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={`mx-auto flex max-w-[440px] flex-col items-center justify-center py-14 text-center ${className}`}
    >
      {illustration && (
        <div className="mb-4 text-fg-subtle">{illustration}</div>
      )}
      <h2 className="text-[20px] font-semibold leading-[28px] text-fg">
        {title}
      </h2>
      {description && (
        <p className="mt-2 text-[14px] leading-[22px] text-fg-muted">
          {description}
        </p>
      )}
      {actions && (
        <div className="mt-6 flex flex-wrap items-center justify-center gap-3">
          {actions}
        </div>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// InlineBanner
// ---------------------------------------------------------------------------

export function InlineBanner({
  tone = "info",
  icon,
  children,
  action,
  className = "",
}: {
  tone?: "info" | "warning" | "danger" | "success";
  icon?: ReactNode;
  children: ReactNode;
  action?: ReactNode;
  className?: string;
}) {
  const styleCls =
    tone === "warning"
      ? "bg-warning-soft text-warning border-warning/30"
      : tone === "danger"
        ? "bg-danger-soft text-danger border-danger/30"
        : tone === "success"
          ? "bg-success-soft text-success border-success/30"
          : "bg-accent-soft text-accent border-accent/30";

  const defaultIcon =
    tone === "warning" ? (
      <AlertTriangleIcon size={16} />
    ) : tone === "danger" ? (
      <AlertCircleIcon size={16} />
    ) : null;

  return (
    <div
      className={`flex items-center justify-between gap-3 rounded-card border px-4 py-3 text-[13px] ${styleCls} ${className}`}
    >
      <div className="flex min-w-0 items-center gap-2.5">
        <span className="shrink-0">{icon ?? defaultIcon}</span>
        <div className="min-w-0 leading-[20px] text-fg">{children}</div>
      </div>
      {action && <div className="shrink-0">{action}</div>}
    </div>
  );
}

// ---------------------------------------------------------------------------
// SourceMonogram (§1.6 original monogram tiles — no third-party logos)
// ---------------------------------------------------------------------------

export function SourceMonogram({
  kind,
  size = "md",
  muted = false,
}: {
  kind: CloudDriveKind;
  size?: "sm" | "md" | "lg";
  muted?: boolean;
}) {
  const dim =
    size === "sm"
      ? "h-5 w-5 rounded-[6px] text-[10px]"
      : size === "lg"
        ? "h-10 w-10 rounded-[10px] text-[14px]"
        : "h-9 w-9 rounded-control text-[13px]";

  const iconSz = size === "sm" ? 12 : size === "lg" ? 20 : 18;

  if (kind === "baiduyun") {
    return (
      <span
        className={`inline-flex shrink-0 items-center justify-center font-bold ${dim} ${muted ? "opacity-50" : ""}`}
        style={{
          backgroundColor: "var(--drive-baidu-bg)",
          color: "var(--drive-baidu-fg)",
        }}
      >
        百
      </span>
    );
  }
  if (kind === "guangyapan") {
    return (
      <span
        className={`inline-flex shrink-0 items-center justify-center font-bold ${dim} ${muted ? "opacity-50" : ""}`}
        style={{
          backgroundColor: "var(--drive-guangya-bg)",
          color: "var(--drive-guangya-fg)",
        }}
      >
        鸭
      </span>
    );
  }
  if (kind === "pan115") {
    return (
      <span
        className={`inline-flex shrink-0 items-center justify-center font-bold tabular-nums ${dim} ${muted ? "opacity-50" : ""}`}
        style={{
          backgroundColor: "var(--drive-115-bg)",
          color: "var(--drive-115-fg)",
        }}
      >
        115
      </span>
    );
  }
  if (kind === "smb") {
    return (
      <span
        className={`inline-flex shrink-0 items-center justify-center bg-group text-fg-muted ${dim} ${muted ? "opacity-50" : ""}`}
      >
        <FolderNetworkIcon size={iconSz} />
      </span>
    );
  }
  return (
    <span
      className={`inline-flex shrink-0 items-center justify-center bg-group text-fg-muted ${dim} ${muted ? "opacity-50" : ""}`}
    >
      <CloudIcon size={iconSz} />
    </span>
  );
}
