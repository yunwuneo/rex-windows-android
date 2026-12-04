import type { SVGProps } from "react";

interface IllustrationProps extends SVGProps<SVGSVGElement> {
  size?: number;
}

/** Original duotone line-art: Cloud + Film + NAS for Onboarding & Empty Libraries */
export function CloudNasIllustration({
  width = 200,
  height = 160,
  className,
  ...props
}: SVGProps<SVGSVGElement>) {
  return (
    <svg
      width={width}
      height={height}
      viewBox="0 0 200 160"
      fill="none"
      aria-hidden="true"
      className={className}
      {...props}
    >
      {/* Subtle ambient ellipse */}
      <ellipse cx="100" cy="134" rx="74" ry="10" fill="var(--accent-soft)" />

      {/* Floating cloud */}
      <g className="rex-cloud-float">
        <path
          d="M58 68h58a18 18 0 0 0 3.2-35.7A25 25 0 0 0 70.5 29a17.5 17.5 0 0 0-12.5 39Z"
          fill="var(--surface)"
          stroke="var(--accent)"
          strokeWidth="2.2"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
        <polygon points="84 44 100 53 84 62 84 44" fill="var(--accent-soft)" stroke="var(--accent)" strokeWidth="1.8" strokeLinejoin="round" />
      </g>

      {/* Connector arcs */}
      <path
        d="M72 78c-10 8-14 16-14 26"
        stroke="var(--text-subtle)"
        strokeWidth="1.6"
        strokeDasharray="4 4"
        strokeLinecap="round"
      />
      <path
        d="M118 76c14 6 22 14 26 26"
        stroke="var(--text-subtle)"
        strokeWidth="1.6"
        strokeDasharray="4 4"
        strokeLinecap="round"
      />

      {/* Film strip card (left) */}
      <g>
        <rect
          x="26"
          y="96"
          width="66"
          height="42"
          rx="8"
          fill="var(--surface)"
          stroke="var(--text-subtle)"
          strokeWidth="1.8"
        />
        <line x1="38" y1="96" x2="38" y2="138" stroke="var(--text-subtle)" strokeWidth="1.4" />
        <line x1="80" y1="96" x2="80" y2="138" stroke="var(--text-subtle)" strokeWidth="1.4" />
        <circle cx="32" cy="107" r="1.8" fill="var(--text-subtle)" />
        <circle cx="32" cy="117" r="1.8" fill="var(--text-subtle)" />
        <circle cx="32" cy="127" r="1.8" fill="var(--text-subtle)" />
        <circle cx="86" cy="107" r="1.8" fill="var(--text-subtle)" />
        <circle cx="86" cy="117" r="1.8" fill="var(--text-subtle)" />
        <circle cx="86" cy="127" r="1.8" fill="var(--text-subtle)" />
        <polygon points="55 110 66 117 55 124 55 110" fill="var(--accent)" />
      </g>

      {/* Local NAS box (right) */}
      <g>
        <rect
          x="112"
          y="94"
          width="62"
          height="44"
          rx="8"
          fill="var(--surface)"
          stroke="var(--text-subtle)"
          strokeWidth="1.8"
        />
        <line x1="112" y1="116" x2="174" y2="116" stroke="var(--line-strong)" strokeWidth="1.4" />
        <circle cx="124" cy="105" r="2.5" fill="var(--accent)" />
        <circle cx="124" cy="127" r="2.5" fill="var(--success)" />
        <rect x="136" y="102.5" width="26" height="5" rx="2.5" fill="var(--group)" />
        <rect x="136" y="124.5" width="26" height="5" rx="2.5" fill="var(--group)" />
      </g>
    </svg>
  );
}

/** Empty Film Reel illustration (Watching / Library empty) */
export function EmptyFilmIllustration({ size = 72, ...props }: IllustrationProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 72 72" fill="none" aria-hidden="true" {...props}>
      <rect x="10" y="16" width="52" height="40" rx="8" stroke="currentColor" strokeWidth="2" />
      <line x1="20" y1="16" x2="20" y2="56" stroke="currentColor" strokeWidth="1.75" />
      <line x1="52" y1="16" x2="52" y2="56" stroke="currentColor" strokeWidth="1.75" />
      <path d="M10 26h10M10 36h10M10 46h10M52 26h10M52 36h10M52 46h10" stroke="currentColor" strokeWidth="1.5" />
      <polygon points="32 29 44 36 32 43 32 29" fill="var(--accent-soft)" stroke="var(--accent)" strokeWidth="1.8" strokeLinejoin="round" />
    </svg>
  );
}

/** Empty Ticket Wallet illustration (Watchlist empty) */
export function EmptyTicketIllustration({ size = 72, ...props }: IllustrationProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 72 72" fill="none" aria-hidden="true" {...props}>
      <path
        d="M14 22a4 4 0 0 1 4-4h36a4 4 0 0 1 4 4v9a5 5 0 0 0 0 10v9a4 4 0 0 1-4 4H18a4 4 0 0 1-4-4v-9a5 5 0 0 0 0-10v-9Z"
        stroke="currentColor"
        strokeWidth="2"
      />
      <line x1="28" y1="19" x2="28" y2="53" stroke="currentColor" strokeWidth="1.6" strokeDasharray="3 3" />
      <path d="M36 31h14M36 38h10M36 45h12" stroke="var(--accent)" strokeWidth="2" strokeLinecap="round" />
    </svg>
  );
}

/** Empty Heart illustration (Favorites empty) */
export function EmptyHeartIllustration({ size = 72, ...props }: IllustrationProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 72 72" fill="none" aria-hidden="true" {...props}>
      <path
        d="M36 58s-20-12.5-24-24C8.8 24.8 15.2 16 24.4 16c5.3 0 9.4 2.8 11.6 6.6C38.2 18.8 42.3 16 47.6 16 56.8 16 63.2 24.8 60 34 56 45.5 36 58 36 58Z"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinejoin="round"
      />
      <path
        d="M28 29c0-2.8 2.2-5 5-5"
        stroke="var(--accent)"
        strokeWidth="2"
        strokeLinecap="round"
      />
    </svg>
  );
}

/** Empty Clock / History illustration */
export function EmptyClockIllustration({ size = 72, ...props }: IllustrationProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 72 72" fill="none" aria-hidden="true" {...props}>
      <circle cx="36" cy="36" r="22" stroke="currentColor" strokeWidth="2" />
      <path d="M36 23v14l9 6" stroke="var(--accent)" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

/** Error / Alert illustration */
export function ErrorStateIllustration({ size = 72, ...props }: IllustrationProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 72 72" fill="none" aria-hidden="true" {...props}>
      <circle cx="36" cy="36" r="22" stroke="currentColor" strokeWidth="2" />
      <path d="M36 25v14" stroke="var(--danger)" strokeWidth="2.5" strokeLinecap="round" />
      <circle cx="36" cy="46.5" r="2.2" fill="var(--danger)" />
    </svg>
  );
}
