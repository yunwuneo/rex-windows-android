import { dictionaries, fmt, type Locale } from "@/i18n";
import type { BytesStr, CloudDriveKind, MediaSourceDto, TicksStr } from "@/types/phase1";

const TICKS_PER_SECOND = 10_000_000n;
const TICKS_PER_MS = 10_000n;

/** Parse a base-10 64-bit string safely using BigInt. */
export function parseBigIntSafe(raw: string | number | null | undefined): bigint {
  if (raw === null || raw === undefined) return 0n;
  if (typeof raw === "number") {
    if (!Number.isFinite(raw) || raw <= 0) return 0n;
    return BigInt(Math.round(raw));
  }
  const trimmed = raw.trim();
  if (!trimmed || !/^-?\d+$/.test(trimmed)) return 0n;
  try {
    return BigInt(trimmed);
  } catch {
    return 0n;
  }
}

/** Convert 64-bit Emby ticks decimal string to floating-point seconds without BigInt loss. */
export function ticksToSeconds(ticks: TicksStr | string | null | undefined): number {
  const bi = parseBigIntSafe(ticks);
  if (bi <= 0n) return 0;
  const wholeSecs = bi / TICKS_PER_SECOND;
  const remMs = (bi % TICKS_PER_SECOND) / TICKS_PER_MS;
  return Number(wholeSecs) + Number(remMs) / 1000;
}

/** Convert floating-point seconds into a branded 64-bit decimal `TicksStr`. */
export function secondsToTicksStr(seconds: number): TicksStr {
  if (!Number.isFinite(seconds) || seconds <= 0) {
    return "0" as TicksStr;
  }
  const wholeSecs = BigInt(Math.floor(seconds));
  const fracMs = BigInt(Math.round((seconds - Math.floor(seconds)) * 1000));
  return (wholeSecs * TICKS_PER_SECOND + fracMs * TICKS_PER_MS).toString() as TicksStr;
}

export function zeroTicks(): TicksStr {
  return "0" as TicksStr;
}

/** Format 64-bit byte count using BigInt division (B4 safe above 2^53). */
export function formatBytes(bytes: BytesStr | string | null | undefined): string {
  const bi = parseBigIntSafe(bytes);
  if (bi <= 0n) return "";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bi;
  let unitIdx = 0;
  let remainder = 0n;
  while (value >= 1024n && unitIdx < units.length - 1) {
    remainder = value % 1024n;
    value = value / 1024n;
    unitIdx++;
  }
  if (unitIdx === 0) return `${value.toString()} B`;
  const decimal = Math.round((Number(remainder) / 1024) * 10);
  const adjustedVal = decimal === 10 ? value + 1n : value;
  const adjustedDec = decimal === 10 ? 0 : decimal;
  return `${adjustedVal.toString()}.${adjustedDec} ${units[unitIdx]}`;
}

export function formatBitrateMbps(bitRate: BytesStr | string | null | undefined): string {
  const bi = parseBigIntSafe(bitRate);
  if (bi <= 0n) return "";
  const kbps = Number(bi / 1000n);
  if (kbps < 1000) return `${kbps} kbps`;
  return `${(kbps / 1000).toFixed(1)} Mbps`;
}

export function formatClockTime(seconds: number): string {
  const safe = Math.max(0, Math.floor(seconds));
  const h = Math.floor(safe / 3600);
  const m = Math.floor((safe % 3600) / 60);
  const s = safe % 60;
  if (h > 0) {
    return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

export function formatDuration(
  ticks: TicksStr | string | null | undefined,
  locale: Locale,
): string {
  const secs = ticksToSeconds(ticks);
  if (secs <= 0) return "";
  const totalMin = Math.max(1, Math.round(secs / 60));
  const h = Math.floor(totalMin / 60);
  const m = totalMin % 60;
  const t = dictionaries[locale].time;
  if (h > 0) {
    return fmt(t.durationHourMin, { h, m });
  }
  return fmt(t.durationMin, { m: totalMin });
}

export function formatRemaining(
  runTimeTicks: TicksStr | string | null | undefined,
  positionTicks: TicksStr | string | null | undefined,
  locale: Locale,
): string {
  const total = parseBigIntSafe(runTimeTicks);
  const pos = parseBigIntSafe(positionTicks);
  if (total <= 0n || pos >= total) return "";
  const remSecs = Number((total - pos) / TICKS_PER_SECOND);
  const totalMin = Math.max(1, Math.round(remSecs / 60));
  const h = Math.floor(totalMin / 60);
  const m = totalMin % 60;
  const t = dictionaries[locale].time;
  if (h > 0) {
    return fmt(t.remainingHourMin, { h, m: String(m).padStart(2, "0") });
  }
  return fmt(t.remainingMin, { m: totalMin });
}

export function computeProgressPercent(
  positionTicks: TicksStr | string | null | undefined,
  runTimeTicks: TicksStr | string | null | undefined,
  fallbackPercent?: number | null,
): number {
  const total = parseBigIntSafe(runTimeTicks);
  const pos = parseBigIntSafe(positionTicks);
  if (total > 0n && pos > 0n) {
    const pct = Number((pos * 1000n) / total) / 10;
    return Math.max(0, Math.min(100, pct));
  }
  if (typeof fallbackPercent === "number" && Number.isFinite(fallbackPercent)) {
    return Math.max(0, Math.min(100, fallbackPercent));
  }
  return 0;
}

export function hasKnownProgressPercent(
  _positionTicks: TicksStr | string | null | undefined,
  runTimeTicks: TicksStr | string | null | undefined,
  fallbackPercent?: number | null,
): boolean {
  return (
    parseBigIntSafe(runTimeTicks) > 0n ||
    (typeof fallbackPercent === "number" &&
      Number.isFinite(fallbackPercent) &&
      fallbackPercent >= 0)
  );
}

export function formatWatchedPosition(
  positionTicks: TicksStr | string | null | undefined,
  locale: Locale,
): string {
  if (parseBigIntSafe(positionTicks) <= 0n) return "";
  return fmt(dictionaries[locale].watch.history.watchedAt, {
    time: formatClockTime(ticksToSeconds(positionTicks)),
  });
}

export function formatShortTime(ts: number | string | Date, locale: Locale): string {
  const d = ts instanceof Date ? ts : new Date(ts);
  if (Number.isNaN(d.getTime())) return "";
  return new Intl.DateTimeFormat(locale === "zh-Hans" ? "zh-CN" : "en-US", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(d);
}

export function formatHistoryDayHeader(iso: string | null | undefined, locale: Locale): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const now = new Date();
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const startOfTarget = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const diffDays = Math.round((startOfToday - startOfTarget) / 86_400_000);
  const t = dictionaries[locale].time;
  if (diffDays === 0) return t.today;
  if (diffDays === 1) return t.yesterday;
  const sameYear = d.getFullYear() === now.getFullYear();
  return new Intl.DateTimeFormat(locale === "zh-Hans" ? "zh-CN" : "en-US", {
    year: sameYear ? undefined : "numeric",
    month: "short",
    day: "numeric",
    weekday: "short",
  }).format(d);
}

/** Map opaque `Origin.Drive` string into a normalized CloudDriveKind. */
export function classifyDriveKind(
  drive: string | null | undefined,
  isSmb?: boolean,
): CloudDriveKind {
  if (isSmb) return "smb";
  const raw = (drive ?? "").toLowerCase();
  if (!raw) return "unknown";
  if (raw.includes("baidu") || raw.includes("百度")) return "baiduyun";
  if (raw.includes("guangya") || raw.includes("光鸭")) return "guangyapan";
  if (raw.includes("115")) return "pan115";
  if (raw.includes("smb") || raw.includes("nas") || raw.includes("local")) return "smb";
  return "unknown";
}

export function getDriveDisplayName(
  drive: string | null | undefined,
  isSmb: boolean | undefined,
  locale: Locale,
): string {
  const kind = classifyDriveKind(drive, isSmb);
  const t = dictionaries[locale].source;
  switch (kind) {
    case "baiduyun":
      return t.baiduyun;
    case "guangyapan":
      return t.guangyapan;
    case "pan115":
      return t.pan115;
    case "smb":
      return t.smb;
    default:
      return drive?.trim() || t.unknown;
  }
}

/** Derive compact technical SpecBadges from a MediaSourceDto's MediaStreams. */
export interface DerivedSourceBadge {
  label: string;
  accent?: boolean;
}

export function deriveSourceBadges(source: MediaSourceDto): DerivedSourceBadge[] {
  const badges: DerivedSourceBadge[] = [];
  const video = source.mediaStreams.find(
    (s) => s.kind?.toLowerCase() === "video",
  );
  const audio =
    source.mediaStreams.find(
      (s) => s.kind?.toLowerCase() === "audio" && s.isDefault,
    ) ?? source.mediaStreams.find((s) => s.kind?.toLowerCase() === "audio");

  if (video?.width) {
    if (video.width >= 3800) badges.push({ label: "4K", accent: true });
    else if (video.width >= 1900) badges.push({ label: "1080p" });
    else if (video.width >= 1260) badges.push({ label: "720p" });
    else badges.push({ label: "SD" });
  }

  const range = (video?.videoRangeType ?? video?.videoRange ?? "").toUpperCase();
  if (range.includes("DOVI") || range.includes("DOLBY")) {
    badges.push({ label: "DV", accent: true });
  } else if (range.includes("HDR10PLUS") || range.includes("HDR10+")) {
    badges.push({ label: "HDR10+", accent: true });
  } else if (range.includes("HDR10") || range === "HDR") {
    badges.push({ label: "HDR10", accent: true });
  } else if (range.includes("HLG")) {
    badges.push({ label: "HLG", accent: true });
  }

  if (video?.codec) {
    const c = video.codec.toLowerCase();
    if (c === "hevc" || c === "h265") badges.push({ label: "HEVC" });
    else if (c === "h264" || c === "avc") badges.push({ label: "H.264" });
    else if (c === "av1") badges.push({ label: "AV1" });
    else badges.push({ label: video.codec.toUpperCase() });
  }

  if (audio?.codec) {
    const c = audio.codec.toLowerCase();
    let audioName = audio.codec.toUpperCase();
    if (c.includes("truehd")) audioName = "TrueHD";
    else if (c.includes("dts") && (audio.profile?.toLowerCase().includes("ma") || audio.displayTitle?.toLowerCase().includes("ma"))) {
      audioName = "DTS-HD MA";
    } else if (c.includes("dts")) audioName = "DTS";
    else if (c === "eac3" || c === "dd+") audioName = "DD+";
    else if (c === "ac3" || c === "dd") audioName = "DD";
    else if (c === "aac") audioName = "AAC";

    const layout = audio.channelLayout ?? (audio.channels === 8 ? "7.1" : audio.channels === 6 ? "5.1" : audio.channels === 2 ? "2.0" : "");
    badges.push({ label: layout ? `${audioName} ${layout}` : audioName });

    const atmosHit =
      audio.profile?.toLowerCase().includes("atmos") ||
      audio.displayTitle?.toLowerCase().includes("atmos");
    if (atmosHit) {
      badges.push({ label: "Atmos", accent: true });
    }
  }

  if (source.container) {
    badges.push({ label: source.container.toUpperCase() });
  }

  const sizeLabel = formatBytes(source.size);
  if (sizeLabel) {
    badges.push({ label: sizeLabel });
  }

  const brLabel = formatBitrateMbps(video?.bitRate);
  if (brLabel) {
    badges.push({ label: brLabel });
  }

  return badges;
}

/** Middle-truncate long filenames while preserving extension. */
export function middleTruncateFileName(name: string, maxLen = 42): string {
  if (name.length <= maxLen) return name;
  const dotIdx = name.lastIndexOf(".");
  const ext = dotIdx > 0 && name.length - dotIdx <= 8 ? name.slice(dotIdx) : "";
  const stem = ext ? name.slice(0, dotIdx) : name;
  const keepStart = Math.max(10, Math.floor((maxLen - ext.length - 1) * 0.65));
  const keepEnd = Math.max(4, maxLen - ext.length - 1 - keepStart);
  if (stem.length <= keepStart + keepEnd) return name;
  return `${stem.slice(0, keepStart)}…${stem.slice(stem.length - keepEnd)}${ext}`;
}

/** Parse pasted `\\host\share\path` or `smb://host[:port]/share/path` into SMB form fields. */
export function parseSmbAddressInput(raw: string): {
  host: string;
  port?: number;
  share: string;
  rootPath: string;
} | null {
  const trimmed = raw.trim();
  if (trimmed.toLowerCase().startsWith("smb://")) {
    const rest = trimmed.slice(6);
    const slashIdx = rest.indexOf("/");
    const authority = slashIdx >= 0 ? rest.slice(0, slashIdx) : rest;
    const pathPart = slashIdx >= 0 ? rest.slice(slashIdx + 1) : "";
    let host = authority;
    let port: number | undefined;
    if (authority.startsWith("[")) {
      const closeBracket = authority.indexOf("]");
      if (closeBracket > 0) {
        host = authority.slice(0, closeBracket + 1);
        const portPart = authority.slice(closeBracket + 1);
        if (portPart.startsWith(":")) {
          const p = Number(portPart.slice(1));
          if (Number.isInteger(p) && p > 0 && p <= 65535) port = p;
        }
      }
    } else if (authority.includes(":")) {
      const [h, pStr] = authority.split(":");
      host = h;
      const p = Number(pStr);
      if (Number.isInteger(p) && p > 0 && p <= 65535) port = p;
    }
    const segs = pathPart
      .split("/")
      .filter(Boolean)
      .map((s) => {
        try {
          return decodeURIComponent(s);
        } catch {
          return s;
        }
      });
    if (!host || segs.length === 0) return null;
    const [share, ...restSegs] = segs;
    return {
      host: host.toLowerCase(),
      port,
      share,
      rootPath: restSegs.length > 0 ? `/${restSegs.join("/")}` : "/",
    };
  }

  if (trimmed.startsWith("\\\\")) {
    const segs = trimmed.slice(2).split(/[\\/]+/).filter(Boolean);
    if (segs.length < 2) return null;
    const [host, share, ...restSegs] = segs;
    return {
      host: host.toLowerCase(),
      share,
      rootPath: restSegs.length > 0 ? `/${restSegs.join("/")}` : "/",
    };
  }

  return null;
}

/** Check if an Episode PremiereDate is strictly in the future. */
export function isUnaired(premiereDate: string | null | undefined): boolean {
  if (!premiereDate) return false;
  const ts = Date.parse(premiereDate);
  return !Number.isNaN(ts) && ts > Date.now();
}

/** Format ISO date cleanly for episode air date display. */
export function formatShortDate(iso: string | null | undefined, locale: Locale): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso.slice(0, 10);
  return new Intl.DateTimeFormat(locale === "zh-Hans" ? "zh-CN" : "en-US", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  }).format(d);
}
