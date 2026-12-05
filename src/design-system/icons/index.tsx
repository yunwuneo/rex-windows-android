import type { SVGProps } from "react";

export interface IconProps extends Omit<SVGProps<SVGSVGElement>, "width" | "height"> {
  size?: number;
}

const base = (size: number, props: IconProps) => {
  const { className, ...rest } = props;
  return {
    width: size,
    height: size,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.75,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    "aria-hidden": true as const,
    className,
    ...rest,
  };
};

export function PlayIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <polygon points="7 4.5 19.5 12 7 19.5 7 4.5" />
    </svg>
  );
}

export function PlayFillIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)} fill="currentColor" stroke="none">
      <path d="M7.5 4.86a1 1 0 0 1 1.52-.85l11.2 6.86a1 1 0 0 1 0 1.7l-11.2 6.86a1 1 0 0 1-1.52-.85V4.86Z" />
    </svg>
  );
}

export function PauseIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)} fill="currentColor" stroke="none">
      <rect x="6" y="4.5" width="4.2" height="15" rx="1.2" />
      <rect x="13.8" y="4.5" width="4.2" height="15" rx="1.2" />
    </svg>
  );
}

export function ResumeIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3L4.5 8.8" />
      <path d="M4.5 4.5v4.3h4.3" />
      <polygon points="10.5 9 15.5 12 10.5 15 10.5 9" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function BookmarkIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M6.5 4.5h11a1 1 0 0 1 1 1v14.8l-6.5-4.1-6.5 4.1V5.5a1 1 0 0 1 1-1Z" />
    </svg>
  );
}

export function BookmarkFillIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)} fill="currentColor">
      <path d="M6.5 4.5h11a1 1 0 0 1 1 1v14.8l-6.5-4.1-6.5 4.1V5.5a1 1 0 0 1 1-1Z" />
    </svg>
  );
}

export function HeartIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M12 20s-7.2-4.6-8.7-8.7C2.1 8 4.4 4.8 7.7 4.8c1.9 0 3.4 1 4.3 2.4.9-1.4 2.4-2.4 4.3-2.4 3.3 0 5.6 3.2 4.4 6.5C19.2 15.4 12 20 12 20Z" />
    </svg>
  );
}

export function HeartFillIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)} fill="currentColor">
      <path d="M12 20s-7.2-4.6-8.7-8.7C2.1 8 4.4 4.8 7.7 4.8c1.9 0 3.4 1 4.3 2.4.9-1.4 2.4-2.4 4.3-2.4 3.3 0 5.6 3.2 4.4 6.5C19.2 15.4 12 20 12 20Z" />
    </svg>
  );
}

export function CheckIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="m5 12.5 4.5 4.5L19 7.5" />
    </svg>
  );
}

export function CheckCircleIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <circle cx="12" cy="12" r="9" />
      <path d="m8.5 12.2 2.4 2.4 4.8-5" />
    </svg>
  );
}

export function CheckCircleFillIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <circle cx="12" cy="12" r="9.2" fill="currentColor" stroke="none" />
      <path d="m8.3 12.2 2.5 2.5 5-5.2" stroke="var(--surface)" strokeWidth="2.1" />
    </svg>
  );
}

export function MoreHorizontalIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)} fill="currentColor" stroke="none">
      <circle cx="5.5" cy="12" r="1.5" />
      <circle cx="12" cy="12" r="1.5" />
      <circle cx="18.5" cy="12" r="1.5" />
    </svg>
  );
}

export function ChevronLeftIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="m14.5 6-6 6 6 6" />
    </svg>
  );
}

export function ChevronRightIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="m9.5 6 6 6-6 6" />
    </svg>
  );
}

export function ChevronDownIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="m6 9.5 6 6 6-6" />
    </svg>
  );
}

export function RefreshIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M20 12a8 8 0 1 1-2.3-5.6" />
      <path d="M20 4.5v4.8h-4.8" />
    </svg>
  );
}

export function SearchIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <circle cx="10.8" cy="10.8" r="6.8" />
      <path d="m19.5 19.5-3.8-3.8" />
    </svg>
  );
}

export function CloseIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M6.5 6.5 17.5 17.5M17.5 6.5 6.5 17.5" />
    </svg>
  );
}

export function PlusIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M12 5v14M5 12h14" />
    </svg>
  );
}

export function SortIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M7.5 5v14M4.5 8l3-3 3 3" />
      <path d="M16.5 19V5M13.5 16l3 3 3-3" />
    </svg>
  );
}

export function FilterIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M4 6h16M7 12h10M10 18h4" />
    </svg>
  );
}

export function StackIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="4.5" y="9" width="15" height="10.5" rx="2" />
      <path d="M7 6.2h10M9.5 3.5h5" />
    </svg>
  );
}

export function FilmIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="3.5" y="4.5" width="17" height="15" rx="2.5" />
      <path d="M7.5 4.5v15M16.5 4.5v15M3.5 9.5h4M3.5 14.5h4M16.5 9.5h4M16.5 14.5h4" />
    </svg>
  );
}

export function TvIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="3.5" y="6" width="17" height="12" rx="2.2" />
      <path d="M8.5 20h7M9 3.5 12 6l3-2.5" />
    </svg>
  );
}

export function FolderNetworkIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M4 6.5a2 2 0 0 1 2-2h3.8l1.8 2H18a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-8Z" />
      <path d="M12 16.5v3M7 19.5h10" />
    </svg>
  );
}

export function CloudIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M7.2 18h9.8a4 4 0 0 0 .8-7.9A5.5 5.5 0 0 0 7.2 9.4 3.8 3.8 0 0 0 7.2 18Z" />
    </svg>
  );
}

export function ServerIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="3.5" y="4" width="17" height="6.5" rx="2" />
      <rect x="3.5" y="13.5" width="17" height="6.5" rx="2" />
      <circle cx="7.5" cy="7.25" r="0.8" fill="currentColor" stroke="none" />
      <circle cx="7.5" cy="16.75" r="0.8" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function LockIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="5" y="10.5" width="14" height="9.5" rx="2.2" />
      <path d="M8.2 10.5V7.8a3.8 3.8 0 0 1 7.6 0v2.7" />
    </svg>
  );
}

export function EyeIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M2.5 12s3.5-6 9.5-6 9.5 6 9.5 6-3.5 6-9.5 6-9.5-6-9.5-6Z" />
      <circle cx="12" cy="12" r="2.6" />
    </svg>
  );
}

export function EyeOffIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M3 3l18 18" />
      <path d="M10.4 6.2A9.7 9.7 0 0 1 12 6c6 0 9.5 6 9.5 6a16.5 16.5 0 0 1-3.3 4" />
      <path d="M6.5 6.8A16.2 16.2 0 0 0 2.5 12s3.5 6 9.5 6c1.5 0 2.9-.3 4.1-.9" />
    </svg>
  );
}

export function CopyIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="9" y="9" width="11" height="11" rx="2" />
      <path d="M6 15H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v1" />
    </svg>
  );
}

export function TrashIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M4.5 7h15M9.5 4.2h5M6.5 7l.8 11.8a1.8 1.8 0 0 0 1.8 1.7h5.8a1.8 1.8 0 0 0 1.8-1.7L17.5 7" />
      <path d="M10 11v5.5M14 11v5.5" />
    </svg>
  );
}

export function ClockIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 7.5v4.8l3.2 2" />
    </svg>
  );
}

export function DeviceDesktopIcon({ size = 15, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="3" y="4.5" width="18" height="12" rx="2" />
      <path d="M8.5 20h7M12 16.5V20" />
    </svg>
  );
}

export function DevicePhoneIcon({ size = 15, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="7" y="3" width="10" height="18" rx="2.2" />
      <path d="M11 17.8h2" />
    </svg>
  );
}

export function DeviceBrowserIcon({ size = 15, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M3.8 12h16.4M12 3.5a13 13 0 0 1 0 17M12 3.5a13 13 0 0 0 0 17" />
    </svg>
  );
}

export function ExternalLinkIcon({ size = 14, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M14 4.5h5.5V10M19.2 4.8 11 13" />
      <path d="M18 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4" />
    </svg>
  );
}

export function LinkIcon({ size = 14, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M10.2 13.8a4.2 4.2 0 0 0 6 0l2.3-2.3a4.2 4.2 0 1 0-6-6l-1.2 1.2" />
      <path d="M13.8 10.2a4.2 4.2 0 0 0-6 0l-2.3 2.3a4.2 4.2 0 1 0 6 6l1.2-1.2" />
    </svg>
  );
}

export function AlertTriangleIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M10.4 4.6 3.1 17.4a1.8 1.8 0 0 0 1.6 2.7h14.6a1.8 1.8 0 0 0 1.6-2.7L13.6 4.6a1.8 1.8 0 0 0-3.2 0Z" />
      <path d="M12 9.5v4.2" />
      <circle cx="12" cy="16.8" r="0.8" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function AlertCircleIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 8v4.5" />
      <circle cx="12" cy="16" r="0.85" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function WifiOffIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M3 3l18 18" />
      <path d="M8.5 16.5a5 5 0 0 1 7 0" />
      <path d="M5.2 12.8a9.5 9.5 0 0 1 5.3-2.5M14.7 10.7a9.5 9.5 0 0 1 4.1 2.1" />
      <circle cx="12" cy="19.3" r="0.9" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function KeyIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <circle cx="8.5" cy="12" r="4" />
      <path d="M12.5 12H20M17.5 12v2.8M15 12v2" />
    </svg>
  );
}

export function GripIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)} fill="currentColor" stroke="none">
      <circle cx="9" cy="7" r="1.2" />
      <circle cx="15" cy="7" r="1.2" />
      <circle cx="9" cy="12" r="1.2" />
      <circle cx="15" cy="12" r="1.2" />
      <circle cx="9" cy="17" r="1.2" />
      <circle cx="15" cy="17" r="1.2" />
    </svg>
  );
}

export function StarFillIcon({ size = 12, ...props }: IconProps) {
  return (
    <svg {...base(size, props)} fill="currentColor" stroke="none">
      <path d="m12 3.2 2.6 5.4 6 .8-4.4 4.2 1.1 5.9L12 16.7 6.7 19.5l1.1-5.9-4.4-4.2 6-.8L12 3.2Z" />
    </svg>
  );
}

export function NextEpisodeIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <polygon points="5.5 6 14 12 5.5 18 5.5 6" fill="currentColor" stroke="none" />
      <path d="M17.5 6.5v11" strokeWidth="2.1" />
    </svg>
  );
}

export function TicketMiniIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M4 7a1.5 1.5 0 0 1 1.5-1.5h13A1.5 1.5 0 0 1 20 7v2.8a2.2 2.2 0 0 0 0 4.4V17a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 17v-2.8a2.2 2.2 0 0 0 0-4.4V7Z" />
      <path d="M10 6v12" strokeDasharray="2 2" />
    </svg>
  );
}

export function SpinnerIcon({ size = 16, className = "", ...props }: IconProps) {
  return (
    <svg
      {...base(size, { ...props, className: `animate-spin ${className}` })}
      strokeWidth={2}
    >
      <circle cx="12" cy="12" r="8.5" strokeOpacity={0.22} />
      <path d="M20.5 12a8.5 8.5 0 0 0-8.5-8.5" />
    </svg>
  );
}

/**
 * Original abstract Drivemby mark: rounded square containing a film strip & cloud motif.
 * Does not copy third-party logos.
 */
export function DrivembyMark({ size = 24, ...props }: IconProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      aria-hidden="true"
      {...props}
    >
      <rect
        x="2"
        y="2"
        width="28"
        height="28"
        rx="8"
        fill="var(--accent-soft)"
        stroke="var(--accent)"
        strokeWidth="1.5"
      />
      <path
        d="M9.8 21.5h12.2a3.7 3.7 0 0 0 .7-7.3 5 5 0 0 0-9.6-.8 3.4 3.4 0 0 0-3.3 8.1Z"
        stroke="var(--accent)"
        strokeWidth="1.75"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M14.2 15.2 18.8 17.8 14.2 20.4Z"
        fill="var(--accent)"
      />
    </svg>
  );
}

// ============================================================================
// Phase 4 Original SVG Icons (phase4-ui-ux-design-spec.md §1.5)
// ============================================================================

/** Original Rex brand mark (rounded squircle with geometric R/play crest). */
export function RexMark({ size = 28, ...props }: IconProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      aria-hidden="true"
      {...props}
    >
      <rect width="32" height="32" rx="9" fill="var(--accent)" />
      <path
        d="M10.5 8.5h6.2c3 0 5.1 1.7 5.1 4.5 0 2-1.1 3.5-2.9 4.1l3.6 6.4h-3.6l-3.1-5.8h-2.1v5.8h-3.2V8.5Zm3.2 2.7v3.9h2.8c1.3 0 2.1-.7 2.1-1.95s-.8-1.95-2.1-1.95h-2.8Z"
        fill="var(--on-accent)"
      />
    </svg>
  );
}

/** Hand-drawn asymmetric arc underline for Calendar today/selected day (§7.1). */
export function DayUnderlineSvg({
  className = "",
  ...props
}: SVGProps<SVGSVGElement>) {
  return (
    <svg
      width={44}
      height={8}
      viewBox="0 0 44 8"
      fill="none"
      aria-hidden="true"
      className={`rex-day-underline ${className}`}
      {...props}
    >
      <path
        d="M3 5.8C12.5 2.4 28.5 1.8 41 4.6"
        stroke="var(--accent)"
        strokeWidth="2.4"
        strokeLinecap="round"
      />
    </svg>
  );
}

// --- Navigation & Global ---

export function HomeIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M4 10.8 12 4.2l8 6.6" />
      <path d="M6.2 9.5V19a1.5 1.5 0 0 0 1.5 1.5h8.6a1.5 1.5 0 0 0 1.5-1.5V9.5" />
      <path d="M10 20.5v-5.5h4v5.5" />
    </svg>
  );
}

export function CompassIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <circle cx="12" cy="12" r="9" />
      <polygon points="15.8 8.2 13.8 13.8 8.2 15.8 10.2 10.2 15.8 8.2" />
    </svg>
  );
}

export function CalendarIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="3.5" y="5" width="17" height="15.5" rx="2.5" />
      <path d="M8 3.2v3.6M16 3.2v3.6M3.5 9.8h17" />
    </svg>
  );
}

export function BellIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M6.5 15.5v-4.2a5.5 5.5 0 0 1 11 0v4.2l1.5 2H5l1.5-2Z" />
      <path d="M9.8 17.5a2.2 2.2 0 0 0 4.4 0" />
    </svg>
  );
}

export function BellFillIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)} fill="currentColor">
      <path d="M6.5 15.5v-4.2a5.5 5.5 0 0 1 11 0v4.2l1.5 2H5l1.5-2Z" />
      <path d="M9.8 18.2a2.2 2.2 0 0 0 4.4 0" fill="none" />
    </svg>
  );
}

export function RssIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M5 11.2a7.8 7.8 0 0 1 7.8 7.8" />
      <path d="M5 5.5a13.5 13.5 0 0 1 13.5 13.5" />
      <circle cx="6.2" cy="17.8" r="1.4" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function DownloadIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M12 4.5v10.5M8 11.5l4 4 4-4" />
      <path d="M4.5 17.5v1.2a1.8 1.8 0 0 0 1.8 1.8h11.4a1.8 1.8 0 0 0 1.8-1.8v-1.2" />
    </svg>
  );
}

export function FolderKanbanIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M3.5 6.8a2 2 0 0 1 2-2h4.2l1.8 2H18.5a2 2 0 0 1 2 2v8.4a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2V6.8Z" />
      <path d="M8.5 11v4.5M12 11v3M15.5 11v5" />
    </svg>
  );
}

export function UserIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <circle cx="12" cy="8.2" r="3.7" />
      <path d="M5 19.5a7 7 0 0 1 14 0" />
    </svg>
  );
}

export function SettingsIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <circle cx="12" cy="12" r="3" />
      <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a1.9 1.9 0 1 1-2.68 2.68l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a1.9 1.9 0 1 1-3.8 0v-.09A1.65 1.65 0 0 0 9.4 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a1.9 1.9 0 1 1-2.68-2.68l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3.6a1.9 1.9 0 1 1 0-3.8h.09A1.65 1.65 0 0 0 5.2 9.4a1.65 1.65 0 0 0-.33-1.82l-.06-.06a1.9 1.9 0 1 1 2.68-2.68l.06.06a1.65 1.65 0 0 0 1.82.33H9.4a1.65 1.65 0 0 0 1-1.51V3.6a1.9 1.9 0 1 1 3.8 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a1.9 1.9 0 1 1 2.68 2.68l-.06.06a1.65 1.65 0 0 0-.33 1.82V9.4a1.65 1.65 0 0 0 1.51 1h.09a1.9 1.9 0 1 1 0 3.8h-.09a1.65 1.65 0 0 0-1.51 1Z" />
    </svg>
  );
}

export function PanelLeftCloseIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="3.5" y="4.5" width="17" height="15" rx="2.2" />
      <path d="M9.5 4.5v15M15.8 9.5 13 12l2.8 2.5" />
    </svg>
  );
}

export function PanelLeftOpenIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="3.5" y="4.5" width="17" height="15" rx="2.2" />
      <path d="M9.5 4.5v15M13.5 9.5 16.3 12l-2.8 2.5" />
    </svg>
  );
}

export function SunIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <circle cx="12" cy="12" r="4" />
      <path d="M12 3v2M12 19v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M3 12h2M19 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
    </svg>
  );
}

export function MoonIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M19.5 14.2A7.5 7.5 0 0 1 9.8 4.5a7.5 7.5 0 1 0 9.7 9.7Z" />
    </svg>
  );
}

export function MonitorIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="3" y="4.5" width="18" height="12" rx="2" />
      <path d="M8.5 20h7M12 16.5V20" />
    </svg>
  );
}

export function GlobeIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M3.6 12h16.8M12 3.5a12.5 12.5 0 0 1 0 17M12 3.5a12.5 12.5 0 0 0 0 17" />
    </svg>
  );
}

export function CommandIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M8.5 8.5V6.5a2 2 0 1 0-2 2h11a2 2 0 1 0-2-2v11a2 2 0 1 0 2-2h-11a2 2 0 1 0 2 2v-9Z" />
    </svg>
  );
}

export function SparkleIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M12 3.5 14 9l5.5 2-5.5 2-2 5.5-2-5.5L4.5 11 10 9l2-5.5Z" />
      <path d="M18.5 4.2v2.6M17.2 5.5h2.6" />
    </svg>
  );
}

export function UpdateArrowIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 16V8M8.8 11.2 12 8l3.2 3.2" />
    </svg>
  );
}

export function ChevronUpIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="m6 14.5 6-6 6 6" />
    </svg>
  );
}

export function ArrowUpIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M12 18.5v-13M6.8 10.8 12 5.5l5.2 5.3" />
    </svg>
  );
}

export function ArrowDownIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M12 5.5v13M6.8 13.2 12 18.5l5.2-5.3" />
    </svg>
  );
}

// --- Editing & Board ---

export function EditIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M15.6 5.2 18.8 8.4 8.7 18.5H5.5v-3.2L15.6 5.2Z" />
      <path d="M13.5 7.3 16.7 10.5" />
    </svg>
  );
}

export function LayoutGridIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="4" y="4" width="6.5" height="6.5" rx="1.5" />
      <rect x="13.5" y="4" width="6.5" height="6.5" rx="1.5" />
      <rect x="4" y="13.5" width="6.5" height="6.5" rx="1.5" />
      <rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1.5" />
    </svg>
  );
}

export function LayoutListIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M9 6.5h11M9 12h11M9 17.5h11" />
      <circle cx="5" cy="6.5" r="1.1" fill="currentColor" stroke="none" />
      <circle cx="5" cy="12" r="1.1" fill="currentColor" stroke="none" />
      <circle cx="5" cy="17.5" r="1.1" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function ColumnsIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="3.5" y="4.5" width="17" height="15" rx="2.2" />
      <path d="M12 4.5v15" />
    </svg>
  );
}

export function CopyPlusIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="9" y="9" width="11" height="11" rx="2" />
      <path d="M6 15H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v1" />
      <path d="M14.5 12v5M12 14.5h5" />
    </svg>
  );
}

export function UploadIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M12 15V4.5M8 8.5l4-4 4 4" />
      <path d="M4.5 17.5v1.2a1.8 1.8 0 0 0 1.8 1.8h11.4a1.8 1.8 0 0 0 1.8-1.8v-1.2" />
    </svg>
  );
}

export function FileJsonIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M6.5 3.5h7.2L18.5 8.3V19a1.5 1.5 0 0 1-1.5 1.5H6.5A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z" />
      <path d="M13.5 3.5v5h5" />
      <path d="M10.2 12c-.8 0-1 .5-1 1v.7c0 .5-.3.8-.8.8.5 0 .8.3.8.8v.7c0 .5.2 1 1 1M13.8 12c.8 0 1 .5 1 1v.7c0 .5.3.8.8.8-.5 0-.8.3-.8.8v.7c0 .5-.2 1-1 1" />
    </svg>
  );
}

export function UndoIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M8.5 7.5H15a4.5 4.5 0 1 1 0 9h-4.5" />
      <path d="M11 4.5 7.8 7.5 11 10.5" />
    </svg>
  );
}

export function RedoIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M15.5 7.5H9a4.5 4.5 0 1 0 0 9h4.5" />
      <path d="m13 4.5 3.2 3-3.2 3" />
    </svg>
  );
}

export function UnlockIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="5" y="10.5" width="14" height="9.5" rx="2.2" />
      <path d="M8.2 10.5V7.8a3.8 3.8 0 0 1 7.2-1.5" />
    </svg>
  );
}

export function PinIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M12 17v4M8 4.5h8l-1.2 5.2 2.2 2.3v1.5H7V12l2.2-2.3L8 4.5Z" />
    </svg>
  );
}

export function DragDropIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M12 3.5v17M3.5 12h17" />
      <path d="m9.5 6 2.5-2.5L14.5 6M9.5 18l2.5 2.5 2.5-2.5M6 9.5 3.5 12 6 14.5M18 9.5 20.5 12 18 14.5" />
    </svg>
  );
}

// --- Modules & Settings ---

export function PuzzleIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M10.2 4.5a2 2 0 1 1 3.6 0H17a1.5 1.5 0 0 1 1.5 1.5v3.2a2 2 0 1 1 0 3.6V16a1.5 1.5 0 0 1-1.5 1.5h-3.2a2 2 0 1 0-3.6 0H7A1.5 1.5 0 0 1 5.5 16v-3.2a2 2 0 1 0 0-3.6V6A1.5 1.5 0 0 1 7 4.5h3.2Z" />
    </svg>
  );
}

export function CrownIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="m4 17.5 1.6-9 4.2 4 2.2-5 2.2 5 4.2-4 1.6 9H4Z" />
      <path d="M5 20h14" />
    </svg>
  );
}

export function HardDriveIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M4.2 13.5 6.8 6a1.8 1.8 0 0 1 1.7-1.2h7a1.8 1.8 0 0 1 1.7 1.2l2.6 7.5" />
      <rect x="3.5" y="13.5" width="17" height="6" rx="2" />
      <circle cx="16.5" cy="16.5" r="0.9" fill="currentColor" stroke="none" />
      <circle cx="13.2" cy="16.5" r="0.9" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function SlidersIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M4 7h4M12 7h8M4 12h10M18 12h2M4 17h6M14 17h6" />
      <circle cx="10" cy="7" r="2" />
      <circle cx="16" cy="12" r="2" />
      <circle cx="12" cy="17" r="2" />
    </svg>
  );
}

export function KeyboardIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="3" y="6" width="18" height="12" rx="2.2" />
      <path d="M7 10h.01M10.5 10h.01M14 10h.01M17 10h.01M7 14h10" />
    </svg>
  );
}

export function SubtitlesIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="3" y="5.5" width="18" height="13" rx="2.2" />
      <path d="M7 11.5h4M13.5 11.5H17M7 15h6.5M16 15h1" />
    </svg>
  );
}

export function DatabaseIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <ellipse cx="12" cy="6.2" rx="7.5" ry="2.7" />
      <path d="M4.5 6.2v11.6c0 1.5 3.4 2.7 7.5 2.7s7.5-1.2 7.5-2.7V6.2" />
      <path d="M4.5 12c0 1.5 3.4 2.7 7.5 2.7s7.5-1.2 7.5-2.7" />
    </svg>
  );
}

export function PaletteIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M12 3.5a8.5 8.5 0 1 0 0 17h1.4a2.2 2.2 0 0 0 1.7-3.6 1.8 1.8 0 0 1 1.4-2.9h1.2A2.8 2.8 0 0 0 20.5 11.2 8.2 8.2 0 0 0 12 3.5Z" />
      <circle cx="8" cy="10.5" r="1" fill="currentColor" stroke="none" />
      <circle cx="11" cy="7.8" r="1" fill="currentColor" stroke="none" />
      <circle cx="15" cy="8.5" r="1" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function MessageSquareIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M4.5 6.5a2 2 0 0 1 2-2h11a2 2 0 0 1 2 2v8.2a2 2 0 0 1-2 2H9l-4.5 3V6.5Z" />
    </svg>
  );
}

export function InfoIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 11.5V16" />
      <circle cx="12" cy="8.2" r="0.9" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function RotateCcwIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3L4.5 8.8" />
      <path d="M4.5 4.5v4.3h4.3" />
    </svg>
  );
}

export function TerminalIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="3.5" y="4.5" width="17" height="15" rx="2.2" />
      <path d="m7.5 9.5 3 2.5-3 2.5M12.5 14.5h4" />
    </svg>
  );
}

export function ShieldIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M12 3.5 5 6.3v5.4c0 4.3 3 7.4 7 8.8 4-1.4 7-4.5 7-8.8V6.3L12 3.5Z" />
      <path d="m9.2 12 2 2 3.8-4" />
    </svg>
  );
}

export function CpuIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <rect x="6.5" y="6.5" width="11" height="11" rx="2" />
      <rect x="9.5" y="9.5" width="5" height="5" rx="0.8" />
      <path d="M9.5 3.5v3M14.5 3.5v3M9.5 17.5v3M14.5 17.5v3M3.5 9.5h3M3.5 14.5h3M17.5 9.5h3M17.5 14.5h3" />
    </svg>
  );
}

export function LayersIcon({ size = 16, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <polygon points="12 4 3.5 8.5 12 13 20.5 8.5 12 4" />
      <path d="m3.5 12.8 8.5 4.5 8.5-4.5M3.5 16.5 12 21l8.5-4.5" />
    </svg>
  );
}

// --- Raw File Types ---

export function FolderIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M3.5 6.8a2 2 0 0 1 2-2h4.2l1.8 2H18.5a2 2 0 0 1 2 2v8.4a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2V6.8Z" />
    </svg>
  );
}

export function FileVideoIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M6.5 3.5h7.2L18.5 8.3V19a1.5 1.5 0 0 1-1.5 1.5H6.5A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z" />
      <path d="M13.5 3.5v5h5" />
      <polygon points="10.2 11.8 15 14.5 10.2 17.2 10.2 11.8" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function FileSubtitleIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M6.5 3.5h7.2L18.5 8.3V19a1.5 1.5 0 0 1-1.5 1.5H6.5A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z" />
      <path d="M13.5 3.5v5h5M8.5 13h4M14 13h1.5M8.5 16h5.5" />
    </svg>
  );
}

export function FileImageIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M6.5 3.5h7.2L18.5 8.3V19a1.5 1.5 0 0 1-1.5 1.5H6.5A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z" />
      <path d="M13.5 3.5v5h5M7.5 17.5l2.8-3.2 2 2 2.2-2.6 2 3.8" />
      <circle cx="9.2" cy="11.2" r="1" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function FileAudioIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M6.5 3.5h7.2L18.5 8.3V19a1.5 1.5 0 0 1-1.5 1.5H6.5A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z" />
      <path d="M13.5 3.5v5h5M11.5 16.5v-4.2l3.5-.8v4" />
      <circle cx="10.2" cy="16.5" r="1.3" />
      <circle cx="13.7" cy="15.5" r="1.3" />
    </svg>
  );
}

export function FileTextIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M6.5 3.5h7.2L18.5 8.3V19a1.5 1.5 0 0 1-1.5 1.5H6.5A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z" />
      <path d="M13.5 3.5v5h5M8.5 12.5h7M8.5 16h5" />
    </svg>
  );
}

export function FileGenericIcon({ size = 18, ...props }: IconProps) {
  return (
    <svg {...base(size, props)}>
      <path d="M6.5 3.5h7.2L18.5 8.3V19a1.5 1.5 0 0 1-1.5 1.5H6.5A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5Z" />
      <path d="M13.5 3.5v5h5" />
    </svg>
  );
}

export function ArrowLeftIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M19 12H5m6-6-6 6 6 6" /></svg>;
}

export function PinOffIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M9 4.5h6l-.6 5 2.6 3v2H7v-2l1.3-1.5M12 14.5V21M3.5 3.5l17 17" /></svg>;
}

export function PrevEpisodeIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M6.5 6.5v11 M17.5 6.5 9 12l8.5 5.5z" /></svg>;
}

export function SeekBackwardIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M4.5 11a8 8 0 1 0 4-6m-4 1v5h5" /></svg>;
}

export function SeekForwardIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M19.5 11a8 8 0 1 1-4-6m4 1v5h-5" /></svg>;
}

export function VolumeHighIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M3.5 9h4L13 5v14l-5.5-4h-4zm12.5 0c2 1.4 2 4.6 0 6m2.4-8.8c3.8 3 3.8 8.6 0 11.6" /></svg>;
}

export function VolumeLowIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M3.5 9h4L13 5v14l-5.5-4h-4zm12.5 0c2.4 1.4 2.4 4.6 0 6" /></svg>;
}

export function VolumeMuteIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M3.5 9h4L13 5v14l-5.5-4h-4zm12.5 1 5 5m0-5-5 5" /></svg>;
}

export function FullscreenEnterIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M9 4.5H4.5V9M15 4.5h4.5V9M19.5 15v4.5H15M9 19.5H4.5V15" /></svg>;
}

export function FullscreenExitIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M4.5 9H9V4.5m10.5 4.5H15V4.5M15 19.5V15h4.5M9 19.5V15H4.5" /></svg>;
}

export function DanmuIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M4 5h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zm2 4h7m2 0h3m-8 3h8M6 15h6" /></svg>;
}

export function DanmuOffIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M4 5h16a1 1 0 0 1 1 1v12M18 19H4a1 1 0 0 1-1-1V8m9 1h6m-4 3h4M6 15h5M3.5 3.5l17 17" /></svg>;
}

export function SubtitlesOffIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M7 5h13a1 1 0 0 1 1 1v12M17 19H4a1 1 0 0 1-1-1V8m13 5h2M6 15h4m-6.5-11.5 17 17" /></svg>;
}

export function SkipForwardIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M4.5 7v10l7-5zm7 0v10l6-5zm8 0v10" /></svg>;
}

export function AudioTrackIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M4 10v4m4-8v12m4-14v16m4-14v12m4-8v4" /></svg>;
}

export function GaugeSpeedIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M5 17a8 8 0 1 1 14 0m-7-5 4-4m-4 4v.2M6 15h1m10 0h1" /></svg>;
}

export function AspectRatioIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M4 6h16v12H4zm3 6V9h3m4 6h3v-3" /></svg>;
}

export function ListEpisodesIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M4.5 5.5v5l4-2.5zm7 2.5h8M5 13h14.5M5 18h14.5" /></svg>;
}

export function SourceSwitchIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M4 7h14m-3-3 3 3-3 3M20 17H6m3-3-3 3 3 3M4 7v.1M20 17v.1" /></svg>;
}

export function CameraCaptureIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M4 7h4l1.4-2h5.2L16 7h4v12H4zm11.25 6a3.25 3.25 0 1 1-6.5 0 3.25 3.25 0 0 1 6.5 0Z" /></svg>;
}

export function FlagMarkerIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M6 21V4m0 1c5-3 7 4 12 1v8c-5 3-7-4-12-1" /></svg>;
}

export function ToolbarCustomizeIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M3.5 5h17v3h-17zm2 7h3v7h-3zm5 0h3v7h-3zm5 0h3v7h-3z" /></svg>;
}

export function FastForwardPulseIcon({ size = 16, ...props }: IconProps) {
  return <svg {...base(size, props)}><path d="M4 6.5v11l7.5-5.5zm8 0v11l7.5-5.5z" fill="currentColor" /></svg>;
}
