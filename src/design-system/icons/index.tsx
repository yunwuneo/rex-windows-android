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
