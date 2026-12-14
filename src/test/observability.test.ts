import { afterEach, describe, expect, it } from "vitest";
import {
  installGlobalErrorReporting,
  isFrontendTelemetryEnabled,
  reportFrontendTelemetry,
  resetGlobalErrorReportingForTests,
  setFrontendTelemetryEnabled,
} from "@/lib/observability";
import { enableTauri, invokeMock, stubCommand } from "@/test/tauriMock";

describe("frontend observability reporting", () => {
  afterEach(() => {
    resetGlobalErrorReportingForTests();
  });

  it("defaults to disabled and no-ops outside Tauri or when telemetry toggle is off", () => {
    expect(isFrontendTelemetryEnabled()).toBe(false);

    installGlobalErrorReporting();
    reportFrontendTelemetry({
      level: "error",
      logType: "exception",
      module: "rex_frontend::test",
      message: "should not invoke outside Tauri",
    });
    expect(invokeMock).not.toHaveBeenCalled();

    enableTauri("main");
    installGlobalErrorReporting();
    window.dispatchEvent(new ErrorEvent("error", { message: "ignored while off" }));
    expect(invokeMock).not.toHaveBeenCalled();
  });

  it("installs idempotently when enabled, deduplicates identical messages, and swallows invoke failures", async () => {
    enableTauri("player");
    setFrontendTelemetryEnabled(true);
    // Deliberately leave `telemetry_log` unstubbed first to verify errors are swallowed.
    installGlobalErrorReporting();
    installGlobalErrorReporting();

    window.dispatchEvent(new ErrorEvent("error", { message: "boom failure" }));
    window.dispatchEvent(new ErrorEvent("error", { message: "boom failure" }));
    await Promise.resolve();

    // Second identical event within 5s must be deduplicated.
    expect(invokeMock).toHaveBeenCalledTimes(1);
    expect(invokeMock).toHaveBeenCalledWith("telemetry_log", {
      payload: expect.objectContaining({
        level: "error",
        logType: "exception",
        module: "rex_frontend::window_error",
        message: "boom failure",
      }),
    });

    // When stubbed, distinct messages up to window budget succeed.
    stubCommand("telemetry_log", () => null);
    reportFrontendTelemetry({
      level: "warn",
      logType: "runtime",
      module: "rex_frontend::ui",
      message: "distinct warning",
    });
    expect(invokeMock).toHaveBeenCalledTimes(2);
  });
});
