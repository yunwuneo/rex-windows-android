import { Select } from "@/components/ui/Select";
import { useEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  AlertCircleIcon,
  AlertTriangleIcon,
  CheckCircleFillIcon,
  ExternalLinkIcon,
  EyeIcon,
  EyeOffIcon,
  SpinnerIcon,
} from "@/design-system/icons";
import { Dialog } from "@/components/ui/Dialog";
import {
  Button,
  IconButton,
  InlineBanner,
  TextField,
} from "@/components/ui/Primitives";
import { qk } from "@/data/keys";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import {
  drivembyCatalogDelete,
  drivembyLogin,
  drivembyLogout,
  drivembyProbe,
  drivembyUpdateCatalogMeta,
  drivembyUpdatePassword,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useToastStore } from "@/stores/toastStore";
import type { CatalogView, ProbeResult } from "@/types/phase1";

const DEFAULT_PRIMARY_URL = "https://drivemby.com";
const LEGACY_PRIMARY_URL = `${DEFAULT_PRIMARY_URL}/emby`;

type StepStatus = "idle" | "running" | "ok" | "fail";

interface CheckStep {
  status: StepStatus;
  detail?: string;
}

export function DrivembyConnectDialog({
  open,
  mode,
  catalog,
  focusPassword = false,
  onClose,
  onSuccess,
}: {
  open: boolean;
  mode: "connect" | "manage";
  catalog?: CatalogView | null;
  focusPassword?: boolean;
  onClose: () => void;
  onSuccess?: (catalog: CatalogView) => void;
}) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);
  const qc = useQueryClient();
  const savedUrl = (catalog?.latestServerUrl || catalog?.serverUrl)?.trim().replace(/\/+$/, "");
  const primaryUrl = savedUrl === LEGACY_PRIMARY_URL ? savedUrl : DEFAULT_PRIMARY_URL;
  const backupUrls = catalog?.backupUrls;

  const [serverMode, setServerMode] = useState<"preset" | "custom">("preset");
  const [serverUrl, setServerUrl] = useState(DEFAULT_PRIMARY_URL);
  const [allowHttp, setAllowHttp] = useState(false);
  const [name, setName] = useState("Drivemby");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);

  const [urlError, setUrlError] = useState<string | null>(null);
  const [emailError, setEmailError] = useState<string | null>(null);
  const [passwordError, setPasswordError] = useState<string | null>(null);
  const [globalError, setGlobalError] = useState<string | null>(null);

  const [busy, setBusy] = useState(false);
  const [succeeded, setSucceeded] = useState(false);
  const [retryCountdown, setRetryCountdown] = useState(0);
  const [confirmSignOut, setConfirmSignOut] = useState(false);

  const [serverStep, setServerStep] = useState<CheckStep>({ status: "idle" });
  const [authStep, setAuthStep] = useState<CheckStep>({ status: "idle" });
  const [showCheckPanel, setShowCheckPanel] = useState(false);

  const emailRef = useRef<HTMLInputElement | null>(null);
  const passwordRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!open) return;
    setUrlError(null);
    setEmailError(null);
    setPasswordError(null);
    setGlobalError(null);
    setSucceeded(false);
    setBusy(false);
    setConfirmSignOut(false);
    setShowCheckPanel(false);
    setServerStep({ status: "idle" });
    setAuthStep({ status: "idle" });
    setPassword("");

    if (mode === "manage" && catalog) {
      const url = savedUrl || DEFAULT_PRIMARY_URL;
      setServerUrl(url);
      setServerMode(url === primaryUrl || backupUrls?.includes(url) ? "preset" : "custom");
      setAllowHttp(catalog.allowHttp);
      setName(catalog.name || "Drivemby");
      setEmail(catalog.userName || "");
    } else {
      setServerUrl(DEFAULT_PRIMARY_URL);
      setServerMode("preset");
      setAllowHttp(false);
      setName("Drivemby");
      setEmail("");
    }

    window.setTimeout(() => {
      if (focusPassword || mode === "manage") {
        passwordRef.current?.focus();
      } else {
        emailRef.current?.focus();
      }
    }, 50);
  }, [open, mode, catalog, focusPassword, savedUrl, primaryUrl, backupUrls]);

  useEffect(() => {
    if (retryCountdown <= 0) return;
    const id = window.setInterval(() => {
      setRetryCountdown((prev) => (prev <= 1 ? 0 : prev - 1));
    }, 1000);
    return () => window.clearInterval(id);
  }, [retryCountdown]);

  const trimmedUrl = serverUrl.trim().replace(/\/+$/, "");
  const isPlainHttp = trimmedUrl.toLowerCase().startsWith("http://");
  const isSameEndpointAndAccount =
    mode === "manage" &&
    Boolean(catalog) &&
    trimmedUrl === savedUrl &&
    email.trim() === catalog?.userName &&
    allowHttp === catalog?.allowHttp;
  const canSkipPassword =
    isSameEndpointAndAccount && catalog?.authState === "ok";

  const validateFields = (requirePassword: boolean): boolean => {
    let ok = true;
    setUrlError(null);
    setEmailError(null);
    setPasswordError(null);
    setGlobalError(null);

    if (
      !trimmedUrl.toLowerCase().startsWith("https://") &&
      !trimmedUrl.toLowerCase().startsWith("http://")
    ) {
      setUrlError(t.drivemby.validation.urlInvalid);
      ok = false;
    } else if (isPlainHttp && !allowHttp) {
      setUrlError(t.errors.httpsRequired);
      ok = false;
    }

    if (!email.trim() || !email.includes("@")) {
      setEmailError(t.drivemby.validation.emailInvalid);
      ok = false;
    }

    if (requirePassword && !password) {
      setPasswordError(t.drivemby.validation.passwordRequired);
      ok = false;
    }

    return ok;
  };

  const runProbe = async (): Promise<ProbeResult | null> => {
    setShowCheckPanel(true);
    setServerStep({ status: "running" });
    setAuthStep({ status: "idle" });
    const t0 = performance.now();
    try {
      const res = await drivembyProbe({
        serverUrl: trimmedUrl,
        allowHttp,
      });
      const ms = Math.max(1, Math.round(performance.now() - t0));
      setServerStep({
        status: "ok",
        detail: fmt(t.drivemby.check.serverDetail, {
          name: res.serverName ?? "Drivemby",
          version: res.version ?? "4.x",
          ms,
        }),
      });
      return res;
    } catch (err) {
      const parsed = parseAppError(err);
      const msg = getLocalizedErrorMessage(parsed, locale);
      setServerStep({ status: "fail", detail: msg });
      setGlobalError(msg);
      return null;
    }
  };

  const handleTest = async () => {
    setUrlError(null);
    setGlobalError(null);
    if (
      !trimmedUrl.toLowerCase().startsWith("https://") &&
      !trimmedUrl.toLowerCase().startsWith("http://")
    ) {
      setUrlError(t.drivemby.validation.urlInvalid);
      return;
    }
    if (isPlainHttp && !allowHttp) {
      setUrlError(t.errors.httpsRequired);
      return;
    }
    setBusy(true);
    try {
      await runProbe();
    } finally {
      setBusy(false);
    }
  };

  const handleSubmit = async (e?: React.FormEvent) => {
    e?.preventDefault();
    if (busy || retryCountdown > 0) return;

    const requirePassword = !canSkipPassword;
    if (!validateFields(requirePassword)) return;

    setBusy(true);
    try {
      const trimmedName = name.trim() || "Drivemby";

      // Manage mode with unchanged endpoint/account and empty password: save metadata only (M7).
      if (canSkipPassword && !password && catalog) {
        const saved = await drivembyUpdateCatalogMeta({
          catalogId: catalog.id,
          name: trimmedName,
        });
        setSucceeded(true);
        await qc.invalidateQueries({ queryKey: qk.catalogs() });
        window.setTimeout(() => {
          pushToast({ message: t.drivemby.success, tone: "success" });
          onSuccess?.(saved);
          onClose();
        }, 400);
        return;
      }

      const probe = await runProbe();
      if (!probe) return;

      setAuthStep({ status: "running" });
      let saved: CatalogView;
      if (isSameEndpointAndAccount && catalog && password) {
        saved = await drivembyUpdatePassword({
          catalogId: catalog.id,
          password,
          name: trimmedName,
        });
      } else {
        saved = await drivembyLogin({
          catalogId: mode === "manage" ? catalog?.id : undefined,
          name: trimmedName,
          serverUrl: trimmedUrl,
          allowHttp,
          email: email.trim(),
          password,
        });
      }

      setAuthStep({ status: "ok" });
      setSucceeded(true);
      await qc.invalidateQueries({ queryKey: qk.catalogs() });
      await qc.invalidateQueries({ queryKey: qk.views(saved.id) });

      window.setTimeout(() => {
        pushToast({ message: t.drivemby.success, tone: "success" });
        onSuccess?.(saved);
        onClose();
      }, 600);
    } catch (err) {
      const parsed = parseAppError(err);
      const msg = getLocalizedErrorMessage(parsed, locale);
      setAuthStep({ status: "fail", detail: msg });
      if (
        parsed.code === "drivemby.passwordInvalid" ||
        parsed.code === "drivemby.authFailed" ||
        parsed.httpStatus === 401
      ) {
        setPasswordError(t.errors.authInvalid);
        passwordRef.current?.focus();
        passwordRef.current?.select();
      } else if (parsed.httpStatus === 429 || parsed.retryAfterSeconds) {
        setRetryCountdown(parsed.retryAfterSeconds ?? 10);
        setGlobalError(msg);
      } else {
        setGlobalError(msg);
      }
    } finally {
      setBusy(false);
    }
  };

  const handleSignOut = async () => {
    if (!catalog) return;
    setBusy(true);
    try {
      await drivembyLogout(catalog.id);
      await qc.invalidateQueries({ queryKey: qk.catalogs() });
      pushToast({ message: t.library.drivemby.signOut, tone: "info" });
      onClose();
    } catch (err) {
      const parsed = parseAppError(err);
      setGlobalError(getLocalizedErrorMessage(parsed, locale));
    } finally {
      setBusy(false);
    }
  };

  const handleDelete = async () => {
    if (!catalog) return;
    setBusy(true);
    try {
      await drivembyCatalogDelete(catalog.id);
      await qc.invalidateQueries({ queryKey: qk.catalogs() });
      pushToast({ message: t.library.drivemby.deleteCatalog, tone: "info" });
      onClose();
    } catch (err) {
      const parsed = parseAppError(err);
      setGlobalError(getLocalizedErrorMessage(parsed, locale));
    } finally {
      setBusy(false);
    }
  };

  const renderStepIcon = (status: StepStatus) => {
    if (status === "running") return <SpinnerIcon size={15} className="text-accent" />;
    if (status === "ok") return <CheckCircleFillIcon size={15} className="text-success" />;
    if (status === "fail") return <AlertCircleIcon size={15} className="text-danger" />;
    return <span className="h-2 w-2 rounded-full bg-fg-subtle opacity-50" />;
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      busy={busy}
      width={480}
      title={
        mode === "manage"
          ? focusPassword
            ? t.drivemby.dialog.updatePasswordTitle
            : t.drivemby.dialog.titleManage
          : t.drivemby.dialog.titleConnect
      }
      subtitle={t.drivemby.dialog.subtitle}
      footer={
        <>
          <div>
            {mode === "manage" && catalog && !confirmSignOut && (
              <Button
                variant="danger"
                size="sm"
                disabled={busy}
                onClick={() => setConfirmSignOut(true)}
              >
                {t.library.drivemby.signOut}
              </Button>
            )}
            {mode === "manage" && catalog && confirmSignOut && (
              <div className="flex items-center gap-1.5">
                <Button
                  variant="danger"
                  size="sm"
                  disabled={busy}
                  onClick={() => void handleSignOut()}
                >
                  {t.library.drivemby.signOut}
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={busy}
                  onClick={() => void handleDelete()}
                >
                  {t.library.drivemby.deleteCatalog}
                </Button>
              </div>
            )}
          </div>
          <div className="flex items-center gap-2">
            <Button
              variant="secondary"
              size="sm"
              disabled={busy}
              onClick={() => void handleTest()}
            >
              {t.drivemby.action.test}
            </Button>
            <Button
              variant="primary"
              size="sm"
              loading={busy && !succeeded}
              loadingText={t.drivemby.action.connecting}
              disabled={retryCountdown > 0}
              leftIcon={
                succeeded ? (
                  <CheckCircleFillIcon size={16} />
                ) : undefined
              }
              onClick={() => void handleSubmit()}
            >
              {retryCountdown > 0
                ? fmt(t.drivemby.action.retryIn, { seconds: retryCountdown })
                : mode === "manage"
                  ? t.drivemby.action.saveChanges
                  : t.drivemby.action.connect}
            </Button>
          </div>
        </>
      }
    >
      <form className="space-y-4" onSubmit={(e) => void handleSubmit(e)}>
        {/* Server preset selector */}
        <div className="space-y-1.5">
          <label className="text-[14px] font-medium text-fg">
            {t.drivemby.field.server}
          </label>
          <Select
            value={serverMode === "preset" ? serverUrl : "__custom__"}
            onChange={(val) => {
              if (val === "__custom__") {
                setServerMode("custom");
              } else {
                setServerMode("preset");
                setServerUrl(val);
                setUrlError(null);
              }
            }}
            ariaLabel={t.drivemby.field.server}
            className="w-full"
            options={[
              { value: primaryUrl, label: `${t.drivemby.field.serverPrimary} · drivemby.com` },
              ...(backupUrls ?? []).filter((url) => url !== primaryUrl).map((url) => ({
                value: url,
                label: t.drivemby.field.serverBackupGroup + " \u00b7 " + url,
              })),
              { value: "__custom__", label: t.drivemby.field.serverCustom },
            ]}
          />
        </div>

        {serverMode === "custom" && (
          <TextField
            value={serverUrl}
            onChange={(e) => {
              setServerUrl(e.target.value);
              setUrlError(null);
            }}
            placeholder={t.drivemby.field.serverCustomPlaceholder}
            error={urlError}
            className="font-mono-code text-[14px]"
          />
        )}

        {isPlainHttp && (
          <div className="space-y-2 rounded-control border border-warning/35 bg-warning-soft px-3 py-2.5">
            <div className="flex items-center gap-2 text-[12px] text-warning">
              <AlertTriangleIcon size={14} className="shrink-0" />
              <span>{t.drivemby.field.serverHttpWarning}</span>
            </div>
            <label className="flex cursor-pointer items-center gap-2 text-[12px] text-fg">
              <input
                type="checkbox"
                checked={allowHttp}
                onChange={(e) => {
                  setAllowHttp(e.target.checked);
                  setUrlError(null);
                }}
                className="accent-[var(--accent)]"
              />
              <span>{t.drivemby.field.allowHttpLabel}</span>
            </label>
          </div>
        )}

        <TextField
          label={t.drivemby.field.name}
          placeholder={t.drivemby.field.namePlaceholder}
          value={name}
          onChange={(e) => setName(e.target.value)}
        />

        <TextField
          ref={emailRef}
          type="email"
          autoComplete="username"
          label={t.drivemby.field.email}
          placeholder={t.drivemby.field.emailPlaceholder}
          value={email}
          onChange={(e) => {
            setEmail(e.target.value);
            setEmailError(null);
          }}
          error={emailError}
        />

        <TextField
          ref={passwordRef}
          type={showPassword ? "text" : "password"}
          autoComplete="current-password"
          label={t.drivemby.field.password}
          placeholder={
            canSkipPassword
              ? t.drivemby.field.passwordSaved
              : "••••••••••••"
          }
          value={password}
          onChange={(e) => {
            setPassword(e.target.value);
            setPasswordError(null);
          }}
          error={passwordError}
          helperText={
            <a
              href="https://drivemby.com/console"
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-1 text-fg-subtle hover:text-accent"
            >
              <span>{t.drivemby.field.passwordHelp}</span>
              <ExternalLinkIcon size={11} />
            </a>
          }
          rightAdornment={
            <IconButton
              label={
                showPassword
                  ? t.drivemby.field.hidePassword
                  : t.drivemby.field.showPassword
              }
              size="sm"
              onClick={() => setShowPassword((v) => !v)}
            >
              {showPassword ? <EyeOffIcon size={15} /> : <EyeIcon size={15} />}
            </IconButton>
          }
        />

        {/* Progressive check panel */}
        {showCheckPanel && (
          <div className="space-y-2 rounded-card border border-line bg-group/60 p-3.5 text-[14px]">
            <div className="flex items-start gap-2.5">
              <span className="mt-0.5 flex h-4 w-4 items-center justify-center">
                {renderStepIcon(serverStep.status)}
              </span>
              <div className="min-w-0 flex-1">
                <div className="font-medium text-fg">
                  {t.drivemby.check.server}
                </div>
                {serverStep.detail && (
                  <div
                    className={`text-[12px] tabular-nums ${
                      serverStep.status === "fail"
                        ? "text-danger"
                        : "text-fg-muted"
                    }`}
                  >
                    {serverStep.detail}
                  </div>
                )}
              </div>
            </div>

            <div className="flex items-start gap-2.5">
              <span className="mt-0.5 flex h-4 w-4 items-center justify-center">
                {renderStepIcon(authStep.status)}
              </span>
              <div className="min-w-0 flex-1">
                <div className="font-medium text-fg">
                  {t.drivemby.check.auth}
                </div>
                {authStep.detail && (
                  <div
                    className={`text-[12px] ${
                      authStep.status === "fail"
                        ? "text-danger"
                        : "text-fg-muted"
                    }`}
                  >
                    {authStep.detail}
                  </div>
                )}
              </div>
            </div>
          </div>
        )}

        {globalError && !showCheckPanel && (
          <InlineBanner tone="danger">{globalError}</InlineBanner>
        )}

        <button type="submit" className="hidden" aria-hidden="true" />
      </form>
    </Dialog>
  );
}
