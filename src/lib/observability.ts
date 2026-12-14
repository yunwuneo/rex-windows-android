import { invoke } from "@tauri-apps/api/core";
import { isTauriRuntime } from "@/lib/tauri";

export type TelemetryLevel = "debug" | "info" | "warn" | "error";
export type TelemetryLogType = "runtime" | "access" | "exception" | "audit";

export interface TelemetryPayload {
  level: TelemetryLevel;
  logType: TelemetryLogType;
  module: string;
  message: string;
  errorCode?: string;
  fields?: Record<string, string | number | boolean>;
}

const THROTTLE_WINDOW_MS = 5000;
const MAX_EVENTS_PER_WINDOW = 10;
const MAX_MESSAGE_CHARS = 2000;

let installed = false;
let telemetryEnabled = false;
let isReporting = false;
let recentTimestamps: number[] = [];
const recentMessages = new Map<string, number>();

let onErrorHandler: ((event: ErrorEvent) => void) | null = null;
let onRejectionHandler: ((event: PromiseRejectionEvent) => void) | null = null;

function truncate(text: string, maxChars: number): string {
  return text.length <= maxChars ? text : `${text.slice(0, maxChars - 3)}...`;
}

function shouldSend(dedupKey: string, now: number): boolean {
  recentTimestamps = recentTimestamps.filter((ts) => now - ts < THROTTLE_WINDOW_MS);
  if (recentTimestamps.length >= MAX_EVENTS_PER_WINDOW) {
    return false;
  }

  for (const [k, ts] of recentMessages.entries()) {
    if (now - ts >= THROTTLE_WINDOW_MS) {
      recentMessages.delete(k);
    }
  }
  if (recentMessages.has(dedupKey)) {
    return false;
  }

  recentTimestamps.push(now);
  recentMessages.set(dedupKey, now);
  return true;
}

/** Toggle frontend telemetry reporting at runtime (defaults to `false`). */
export function setFrontendTelemetryEnabled(enabled: boolean): void {
  telemetryEnabled = Boolean(enabled);
}

export function isFrontendTelemetryEnabled(): boolean {
  return telemetryEnabled;
}

/**
 * Forward a bounded frontend diagnostic or exception event to the Rust OpenObserve exporter.
 * Safely no-ops when telemetry is disabled or outside Tauri runtime, and swallows all transport errors.
 */
export function reportFrontendTelemetry(payload: TelemetryPayload): void {
  if (!telemetryEnabled || !isTauriRuntime() || isReporting) {
    return;
  }

  const normalizedMessage = truncate(payload.message.trim(), MAX_MESSAGE_CHARS);
  if (!normalizedMessage) {
    return;
  }

  const dedupKey = `${payload.module}:${normalizedMessage}`;
  if (!shouldSend(dedupKey, Date.now())) {
    return;
  }

  isReporting = true;
  try {
    void invoke("telemetry_log", {
      payload: {
        ...payload,
        message: normalizedMessage,
      },
    }).catch(() => {});
  } catch {
    // Never propagate telemetry failures into application flow.
  } finally {
    isReporting = false;
  }
}

function formatUnknownReason(reason: unknown): string {
  if (reason instanceof Error) {
    return reason.stack
      ? `${reason.name}: ${reason.message}\n${reason.stack}`
      : `${reason.name}: ${reason.message}`;
  }
  if (typeof reason === "string") {
    return reason;
  }
  try {
    return JSON.stringify(reason) ?? "[Unserializable error]";
  } catch {
    try {
      return String(reason);
    } catch {
      return "[Unserializable error]";
    }
  }
}

/**
 * Install idempotent global `error` and `unhandledrejection` listeners in Tauri windows.
 */
export function installGlobalErrorReporting(): void {
  if (installed || typeof window === "undefined" || !isTauriRuntime()) {
    return;
  }

  onErrorHandler = (event: ErrorEvent) => {
    try {
      const baseMsg = event.error
        ? formatUnknownReason(event.error)
        : event.message || "Unhandled window error";
      const fields: Record<string, string | number | boolean> = {};
      if (event.filename) fields.filename = event.filename;
      if (typeof event.lineno === "number" && event.lineno > 0) fields.lineno = event.lineno;
      if (typeof event.colno === "number" && event.colno > 0) fields.colno = event.colno;

      reportFrontendTelemetry({
        level: "error",
        logType: "exception",
        module: "rex_frontend::window_error",
        message: baseMsg,
        fields,
      });
    } catch {
      // Ignore unserializable or hostile error events.
    }
  };

  onRejectionHandler = (event: PromiseRejectionEvent) => {
    try {
      reportFrontendTelemetry({
        level: "error",
        logType: "exception",
        module: "rex_frontend::unhandled_rejection",
        message: formatUnknownReason(event.reason),
      });
    } catch {
      // Ignore unserializable rejection payloads.
    }
  };

  window.addEventListener("error", onErrorHandler);
  window.addEventListener("unhandledrejection", onRejectionHandler);
  installed = true;
}

/** Reset listener and throttle state (for Vitest isolation). */
export function resetGlobalErrorReportingForTests(): void {
  if (typeof window !== "undefined") {
    if (onErrorHandler) window.removeEventListener("error", onErrorHandler);
    if (onRejectionHandler) window.removeEventListener("unhandledrejection", onRejectionHandler);
  }
  onErrorHandler = null;
  onRejectionHandler = null;
  installed = false;
  telemetryEnabled = false;
  isReporting = false;
  recentTimestamps = [];
  recentMessages.clear();
}
