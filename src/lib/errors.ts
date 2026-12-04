import { dictionaries, fmt, type Locale } from "@/i18n";
import type { AppErrorPayload, SmbBindPrefill } from "@/types/phase1";

export interface ParsedAppError {
  code: string;
  message: string;
  retryable: boolean;
  details?: Record<string, unknown>;
  retryAfterSeconds?: number;
  httpStatus?: number;
  shareMissingPrefill?: SmbBindPrefill;
  currentRev?: number;
}

/**
 * Parse any thrown Tauri IPC error into a structured `ParsedAppError`.
 * Handles native Rust `AppError` JSON objects, stringified JSON, and plain strings.
 */
export function parseAppError(err: unknown): ParsedAppError {
  let payload: Partial<AppErrorPayload> | null = null;

  if (err && typeof err === "object" && "code" in err && "message" in err) {
    payload = err as AppErrorPayload;
  } else if (typeof err === "string") {
    try {
      const parsed = JSON.parse(err) as unknown;
      if (parsed && typeof parsed === "object" && "code" in parsed) {
        payload = parsed as AppErrorPayload;
      }
    } catch {
      // plain string error
    }
  } else if (err instanceof Error) {
    try {
      const parsed = JSON.parse(err.message) as unknown;
      if (parsed && typeof parsed === "object" && "code" in parsed) {
        payload = parsed as AppErrorPayload;
      }
    } catch {
      // plain Error
    }
  }

  const code = payload?.code ?? "unknown";
  const message =
    payload?.message ??
    (err instanceof Error ? err.message : typeof err === "string" ? err : "Unknown error");
  const retryable = Boolean(payload?.retryable);
  const details =
    payload?.details && typeof payload.details === "object"
      ? (payload.details as Record<string, unknown>)
      : undefined;

  const retryAfterSeconds =
    typeof details?.retryAfter === "number"
      ? details.retryAfter
      : typeof details?.retryAfterSeconds === "number"
        ? details.retryAfterSeconds
        : undefined;

  const httpStatus =
    typeof details?.status === "number" ? details.status : undefined;

  const currentRev =
    typeof details?.currentRev === "number" ? details.currentRev : undefined;

  let shareMissingPrefill: SmbBindPrefill | undefined;
  if (code === "library.drivemby.shareMissing" && details) {
    const host = typeof details.host === "string" ? details.host : "";
    const share = typeof details.share === "string" ? details.share : "";
    if (host && share) {
      const port = typeof details.port === "number" ? details.port : 445;
      const suggestedRootPath =
        typeof details.suggestedRootPath === "string"
          ? details.suggestedRootPath
          : undefined;
      shareMissingPrefill = {
        host,
        port,
        share,
        rootPath: "/",
        suggestedRootPath,
        smbUrl: `smb://${host}:${port}/${share}${suggestedRootPath ?? ""}`,
      };
    }
  }

  return {
    code,
    message,
    retryable,
    details,
    retryAfterSeconds,
    httpStatus,
    shareMissingPrefill,
    currentRev,
  };
}

/** Map a `ParsedAppError` to localized user-facing UI text. */
export function getLocalizedErrorMessage(
  err: ParsedAppError,
  locale: Locale,
): string {
  const e = dictionaries[locale].errors;
  const host = typeof err.details?.host === "string" ? err.details.host : "";
  const share = typeof err.details?.share === "string" ? err.details.share : "";
  const port = typeof err.details?.port === "number" ? err.details.port : 445;

  switch (err.code) {
    case "drivemby.httpsRequired":
      return e.httpsRequired;
    case "drivemby.passwordInvalid":
    case "auth_expired":
      return e.authExpired;
    case "drivemby.authFailed":
    case "auth_invalid":
      return e.authInvalid;
    case "drivemby.rateLimited":
    case "rate_limited":
      return fmt(e.rateLimited, { seconds: err.retryAfterSeconds ?? 10 });
    case "drivemby.probeFailed":
    case "drivemby.networkError":
    case "network_unreachable":
      return e.network;
    case "drivemby.timeout":
    case "smb.timeout":
    case "timeout":
      return e.timeout;
    case "drivemby.httpError":
      if (err.httpStatus === 401 || err.httpStatus === 403) return e.authExpired;
      if (err.httpStatus === 429) {
        return fmt(e.rateLimited, { seconds: err.retryAfterSeconds ?? 10 });
      }
      return fmt(e.server, { code: err.httpStatus ?? 500 });
    case "library.drivemby.shareMissing":
    case "share_missing":
      return dictionaries[locale].detail.shareMissing.title;
    case "smb.credentialConflict":
      return e.smbCredentialConflict;
    case "smb.guestBlocked":
    case "smb_guest_denied":
      return e.smbGuestDenied;
    case "smb.altPortUnsupported":
      return e.smbAltPortUnsupported;
    case "smb.authFailed":
    case "share_auth_failed":
      return e.smbAuthFailed;
    case "smb.hostUnreachable":
    case "share_offline":
      return fmt(e.smbHostUnreachable, { host: host || "NAS" });
    case "smb.shareNotFound":
    case "smb_share_not_found":
      return fmt(e.smbShareNotFound, { share: share || "SMB" });
    case "smb.outsideRoot":
    case "smb.pathNotFound":
    case "share_path_denied":
      return e.smbPathNotFound;
    case "smb.portBlocked":
      return fmt(e.smbPortBlocked, { port });
    case "storage.conflict":
      return e.storageConflict;
    case "playback.loadFailed":
    case "playback.noMediaSources":
    case "playback.unsupportedSource":
      return err.message || e.playbackFailed;
    default:
      return err.message || e.unknown;
  }
}
