import { useEffect, useState } from "react";
import { resolveRexImageUrl } from "@/lib/rexImg";
import type { AvatarPresetId, EnvironmentAvatarSpec } from "@/types/phase4";

export type AvatarCategory = "cinema" | "atmosphere" | "badge" | "stamp";

export interface AvatarPresetMeta {
  id: AvatarPresetId;
  category: AvatarCategory;
  bg: string;
  fg: string;
  accent: string;
  defaultGlyph?: string;
}

/**
 * 24 original geometric & glyph avatar presets (avatar-1..24) per Phase 4 UI/UX Spec §1.2.
 * All palettes maintain >= 4.5:1 foreground-to-background contrast.
 */
export const AVATAR_PRESETS: readonly AvatarPresetMeta[] = [
  // 1..6 Cinema Geometry
  { id: "avatar-1", category: "cinema", bg: "#1E46B8", fg: "#FFFFFF", accent: "#9AB5FF" },
  { id: "avatar-2", category: "cinema", bg: "#9A5508", fg: "#FFFDF7", accent: "#FFD48A" },
  { id: "avatar-3", category: "cinema", bg: "#146B43", fg: "#FFFFFF", accent: "#8BE8B5" },
  { id: "avatar-4", category: "cinema", bg: "#A82436", fg: "#FFFFFF", accent: "#FFB3BD" },
  { id: "avatar-5", category: "cinema", bg: "#4C35A8", fg: "#FFFFFF", accent: "#C9BCFF" },
  { id: "avatar-6", category: "cinema", bg: "#0F6670", fg: "#FFFFFF", accent: "#8EE7F0" },

  // 7..12 Atmosphere & Nature
  { id: "avatar-7", category: "atmosphere", bg: "#16355E", fg: "#F5F9FF", accent: "#9AC7FF" },
  { id: "avatar-8", category: "atmosphere", bg: "#A84514", fg: "#FFFDF8", accent: "#FFD09C" },
  { id: "avatar-9", category: "atmosphere", bg: "#2F5E38", fg: "#F7FFF8", accent: "#A9E6B2" },
  { id: "avatar-10", category: "atmosphere", bg: "#37526B", fg: "#F6FAFF", accent: "#B0D2F0" },
  { id: "avatar-11", category: "atmosphere", bg: "#572B8A", fg: "#FCF8FF", accent: "#DCAEFF" },
  { id: "avatar-12", category: "atmosphere", bg: "#7E5B12", fg: "#FFFDF5", accent: "#FFE18F" },

  // 13..18 Geometric Badges
  { id: "avatar-13", category: "badge", bg: "#1F4CC2", fg: "#FFFFFF", accent: "#A8C2FF" },
  { id: "avatar-14", category: "badge", bg: "#B5364A", fg: "#FFFFFF", accent: "#FFC2CC" },
  { id: "avatar-15", category: "badge", bg: "#323A8C", fg: "#FFFFFF", accent: "#B2BAFF" },
  { id: "avatar-16", category: "badge", bg: "#8A5E0A", fg: "#FFFDF5", accent: "#FFE091" },
  { id: "avatar-17", category: "badge", bg: "#1B633F", fg: "#FFFFFF", accent: "#9AE8C0" },
  { id: "avatar-18", category: "badge", bg: "#8C2959", fg: "#FFFFFF", accent: "#FFB8DA" },

  // 19..24 Character Stamps (Morandi high-contrast pairs)
  { id: "avatar-19", category: "stamp", bg: "#2B3C59", fg: "#EBF2FF", accent: "#8FAEE0", defaultGlyph: "R" },
  { id: "avatar-20", category: "stamp", bg: "#543C2E", fg: "#FFF3EB", accent: "#E0B496", defaultGlyph: "★" },
  { id: "avatar-21", category: "stamp", bg: "#294D46", fg: "#EBFFF9", accent: "#8FD4C6", defaultGlyph: "▶" },
  { id: "avatar-22", category: "stamp", bg: "#473759", fg: "#F6EBFF", accent: "#C5A8E6", defaultGlyph: "∞" },
  { id: "avatar-23", category: "stamp", bg: "#59333C", fg: "#FFEDF1", accent: "#E8A5B5", defaultGlyph: "影" },
  { id: "avatar-24", category: "stamp", bg: "#334752", fg: "#EDF7FC", accent: "#9EC2D6", defaultGlyph: "剧" },
] as const;

const PRESET_MAP = new Map<string, AvatarPresetMeta>(
  AVATAR_PRESETS.map((p) => [p.id, p]),
);

export function isAvatarPresetId(value: string): value is AvatarPresetId {
  return PRESET_MAP.has(value);
}

export function isStampAvatar(id: string): boolean {
  const meta = PRESET_MAP.get(id);
  return meta?.category === "stamp";
}

function renderPresetArtwork(
  meta: AvatarPresetMeta,
  customGlyph?: string | null,
) {
  const { id, fg, accent } = meta;

  switch (id) {
    // 1. Film concentric rings
    case "avatar-1":
      return (
        <>
          <circle cx="16" cy="16" r="10" stroke={fg} strokeWidth="2" />
          <circle cx="16" cy="16" r="4.2" fill={accent} />
          <circle cx="16" cy="9.5" r="1.3" fill={fg} />
          <circle cx="16" cy="22.5" r="1.3" fill={fg} />
          <circle cx="9.5" cy="16" r="1.3" fill={fg} />
          <circle cx="22.5" cy="16" r="1.3" fill={fg} />
        </>
      );
    // 2. Curved cinema screen arc
    case "avatar-2":
      return (
        <>
          <path d="M5.5 11.5Q16 7 26.5 11.5v9Q16 17 5.5 20.5Z" fill={accent} fillOpacity="0.28" stroke={fg} strokeWidth="1.9" strokeLinejoin="round" />
          <polygon points="14,12.5 20,16 14,19.5" fill={fg} />
        </>
      );
    // 3. Refracted dual prism
    case "avatar-3":
      return (
        <>
          <polygon points="13,7 22.5,23 5.5,23" fill={accent} fillOpacity="0.32" stroke={fg} strokeWidth="1.8" strokeLinejoin="round" />
          <polygon points="19,9 26.5,23 11.5,23" fill="none" stroke={fg} strokeWidth="1.8" strokeLinejoin="round" />
        </>
      );
    // 4. Three acoustic equalizer bars
    case "avatar-4":
      return (
        <>
          <rect x="7.5" y="13" width="3.6" height="11" rx="1.8" fill={accent} />
          <rect x="14.2" y="7.5" width="3.6" height="16.5" rx="1.8" fill={fg} />
          <rect x="20.9" y="11" width="3.6" height="13" rx="1.8" fill={accent} />
        </>
      );
    // 5. Six-blade aperture
    case "avatar-5":
      return (
        <>
          <circle cx="16" cy="16" r="9.5" stroke={fg} strokeWidth="1.8" />
          <polygon points="16,10.5 20.8,13.2 20.8,18.8 16,21.5 11.2,18.8 11.2,13.2" fill={accent} fillOpacity="0.35" stroke={fg} strokeWidth="1.5" />
          <path d="M16 6.5L19.5 13M24.2 11.2L19.5 18.5M24.2 20.8L14 21M16 25.5L12.5 19M7.8 20.8L12.5 13.5M7.8 11.2L18 11" stroke={fg} strokeWidth="1.4" strokeLinecap="round" />
        </>
      );
    // 6. Split aspect frame grid
    case "avatar-6":
      return (
        <>
          <rect x="6" y="7" width="12.5" height="9" rx="2" fill={fg} />
          <rect x="20.5" y="7" width="5.5" height="9" rx="2" fill={accent} />
          <rect x="6" y="18" width="7.5" height="7" rx="2" fill={accent} />
          <rect x="15.5" y="18" width="10.5" height="7" rx="2" fill={fg} fillOpacity="0.85" />
        </>
      );

    // 7. Crescent moon & clouds
    case "avatar-7":
      return (
        <>
          <path d="M19.5 7.5a6.5 6.5 0 1 0 5 9.8 5.2 5.2 0 1 1-5-9.8Z" fill={accent} />
          <path d="M8 23h13.5a3 3 0 0 0 .5-5.95 4.2 4.2 0 0 0-8-1A3.1 3.1 0 0 0 8 23Z" fill={fg} />
        </>
      );
    // 8. Sunset horizon
    case "avatar-8":
      return (
        <>
          <path d="M9.5 19a6.5 6.5 0 0 1 13 0Z" fill={accent} />
          <path d="M5.5 19.5h21M8.5 23h15M11.5 26h9" stroke={fg} strokeWidth="2" strokeLinecap="round" />
        </>
      );
    // 9. Twin geometric peaks
    case "avatar-9":
      return (
        <>
          <polygon points="5,24 13,10 21,24" fill={fg} />
          <polygon points="14,24 21,13 27.5,24" fill={accent} fillOpacity="0.85" />
          <circle cx="22.5" cy="8.5" r="2" fill={fg} />
        </>
      );
    // 10. Raindrop & ripples
    case "avatar-10":
      return (
        <>
          <path d="M16 6.5C16 6.5 11.5 12.2 11.5 15.2a4.5 4.5 0 0 0 9 0C20.5 12.2 16 6.5 16 6.5Z" fill={fg} />
          <ellipse cx="16" cy="23" rx="8.5" ry="2.2" stroke={accent} strokeWidth="1.6" />
          <ellipse cx="16" cy="23" rx="4.2" ry="1" stroke={fg} strokeWidth="1.3" />
        </>
      );
    // 11. Aurora folded ribbon
    case "avatar-11":
      return (
        <>
          <path d="M5.5 21.5C9 12 13 10 16 14s6.5 2.5 10.5-5.5" stroke={accent} strokeWidth="3.2" strokeLinecap="round" />
          <path d="M5.5 25C9.5 17 13.5 15.5 16.5 19s6 2 10-4.5" stroke={fg} strokeWidth="2.2" strokeLinecap="round" />
          <circle cx="10" cy="8.5" r="1.2" fill={fg} />
          <circle cx="21" cy="7.5" r="1" fill={accent} />
        </>
      );
    // 12. Star orbit ring
    case "avatar-12":
      return (
        <>
          <ellipse cx="16" cy="16" rx="11" ry="5" transform="rotate(-24 16 16)" stroke={accent} strokeWidth="1.8" />
          <circle cx="16" cy="16" r="4.5" fill={fg} />
          <circle cx="23.5" cy="11.5" r="1.8" fill={accent} />
        </>
      );

    // 13. Original 6x6 geometric dino silhouette tribute
    case "avatar-13":
      return (
        <>
          <rect x="15" y="7" width="9" height="6" rx="1.5" fill={fg} />
          <circle cx="18" cy="9.5" r="1" fill={meta.bg} />
          <rect x="11" y="13" width="8" height="7" rx="1.5" fill={fg} />
          <rect x="7" y="16" width="5" height="3.5" rx="1.2" fill={accent} />
          <rect x="19" y="15" width="3.5" height="2" rx="0.8" fill={accent} />
          <rect x="11.5" y="20" width="2.8" height="4.8" rx="1" fill={fg} />
          <rect x="15.8" y="20" width="2.8" height="4.8" rx="1" fill={fg} />
        </>
      );
    // 14. Geometric cat ears
    case "avatar-14":
      return (
        <>
          <path d="M8 22V11l4.5 3.8h7L24 11v11a4 4 0 0 1-4 4h-8a4 4 0 0 1-4-4Z" fill={fg} />
          <circle cx="13" cy="18.2" r="1.3" fill={meta.bg} />
          <circle cx="19" cy="18.2" r="1.3" fill={meta.bg} />
          <path d="M14.8 21.2 16 22.3l1.2-1.1" stroke={meta.bg} strokeWidth="1.4" strokeLinecap="round" />
        </>
      );
    // 15. Dual-reel projector
    case "avatar-15":
      return (
        <>
          <circle cx="11.5" cy="10.5" r="3.4" stroke={accent} strokeWidth="1.9" />
          <circle cx="19.5" cy="10.5" r="3.4" stroke={accent} strokeWidth="1.9" />
          <rect x="7.5" y="14.5" width="13.5" height="9" rx="2.2" fill={fg} />
          <polygon points="21,17 25.5,14.8 25.5,23.2 21,21" fill={accent} />
        </>
      );
    // 16. Astronaut visor
    case "avatar-16":
      return (
        <>
          <circle cx="16" cy="16" r="9.5" fill={fg} />
          <rect x="10" y="11.5" width="12" height="7.5" rx="3.75" fill={meta.bg} />
          <path d="M12.5 14a2.2 2.2 0 0 1 2.2-1.2" stroke={accent} strokeWidth="1.6" strokeLinecap="round" />
        </>
      );
    // 17. Classic hand-crank movie camera
    case "avatar-17":
      return (
        <>
          <rect x="6.5" y="11" width="14" height="11" rx="2.2" fill={fg} />
          <polygon points="20.5,14 25.5,11.5 25.5,21.5 20.5,19" fill={accent} />
          <path d="M10.5 22 8.5 26M16.5 22l2 4" stroke={accent} strokeWidth="1.8" strokeLinecap="round" />
          <circle cx="13.5" cy="16.5" r="2.2" fill={meta.bg} />
        </>
      );
    // 18. Geometric popcorn bucket
    case "avatar-18":
      return (
        <>
          <circle cx="11.5" cy="10.5" r="2.8" fill={accent} />
          <circle cx="16" cy="9" r="3" fill={fg} />
          <circle cx="20.5" cy="10.5" r="2.8" fill={accent} />
          <polygon points="8.5,13 23.5,13 21.2,25 10.8,25" fill={fg} />
          <path d="M13 13l.6 12M19 13l-.6 12" stroke={meta.bg} strokeWidth="1.6" />
        </>
      );

    // 19..24 Character stamps
    default: {
      const glyph = (customGlyph?.trim() || meta.defaultGlyph || "R").slice(0, 2);
      const fontSize = glyph.length > 1 ? 11.5 : 14.5;
      return (
        <>
          <rect
            x="4"
            y="4"
            width="24"
            height="24"
            rx="6"
            stroke={accent}
            strokeOpacity="0.45"
            strokeWidth="1.4"
          />
          <text
            x="16"
            y="16.5"
            textAnchor="middle"
            dominantBaseline="central"
            fill={fg}
            fontSize={fontSize}
            fontWeight="700"
            fontFamily="var(--font-mono), system-ui, sans-serif"
          >
            {glyph}
          </text>
        </>
      );
    }
  }
}

export interface EnvironmentAvatarProps {
  avatar: EnvironmentAvatarSpec;
  size?: 24 | 28 | 32 | 40 | 64 | 88;
  shape?: "squircle" | "circle";
  fallbackLabel?: string;
  className?: string;
}

/**
 * Environment avatar with controlled custom image fallback chain (P4-B5):
 * customAvatarUrl (via `rex-img://localhost/avatar/<envId>`) -> preset SVG -> avatar-1 / fallbackLabel.
 */
export function EnvironmentAvatar({
  avatar,
  size = 32,
  shape = "squircle",
  fallbackLabel,
  className = "",
}: EnvironmentAvatarProps) {
  const resolvedCustomUrl = resolveRexImageUrl(avatar.customAvatarUrl);
  const [imgFailed, setImgFailed] = useState(false);

  useEffect(() => {
    setImgFailed(false);
  }, [resolvedCustomUrl]);

  const radiusStyle =
    shape === "circle" ? "9999px" : `${Math.round(size * 0.28)}px`;

  if (resolvedCustomUrl && !imgFailed) {
    return (
      <span
        className={`relative inline-flex shrink-0 overflow-hidden border border-line bg-group ${className}`}
        style={{ width: size, height: size, borderRadius: radiusStyle }}
      >
        <img
          src={resolvedCustomUrl}
          alt={fallbackLabel ?? "Environment avatar"}
          className="h-full w-full object-cover"
          loading="lazy"
          draggable={false}
          onError={() => setImgFailed(true)}
        />
      </span>
    );
  }

  const preset = PRESET_MAP.get(avatar.presetId) ?? AVATAR_PRESETS[0];
  const glyphOverride =
    preset.category === "stamp"
      ? avatar.customGlyph?.trim() || preset.defaultGlyph
      : undefined;

  // If presetId wasn't recognized and caller gave a fallbackLabel, render a clean initial stamp
  const useFallbackInitial =
    !PRESET_MAP.has(avatar.presetId) && Boolean(fallbackLabel?.trim());

  return (
    <span
      className={`relative inline-flex shrink-0 items-center justify-center overflow-hidden select-none ${className}`}
      style={{
        width: size,
        height: size,
        borderRadius: radiusStyle,
        backgroundColor: preset.bg,
      }}
      aria-hidden="true"
    >
      {useFallbackInitial ? (
        <span
          className="font-bold leading-none"
          style={{
            color: preset.fg,
            fontSize: Math.max(11, Math.round(size * 0.44)),
          }}
        >
          {fallbackLabel!.trim().slice(0, 1).toUpperCase()}
        </span>
      ) : (
        <svg
          width={size}
          height={size}
          viewBox="0 0 32 32"
          fill="none"
          aria-hidden="true"
        >
          <rect width="32" height="32" fill={preset.bg} />
          {renderPresetArtwork(preset, glyphOverride)}
        </svg>
      )}
    </span>
  );
}
