import { useEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  AlertCircleIcon,
  AlertTriangleIcon,
  CheckCircleFillIcon,
  EyeIcon,
  EyeOffIcon,
  LinkIcon,
  LockIcon,
} from "@/design-system/icons";
import { Dialog } from "@/components/ui/Dialog";
import {
  Button,
  IconButton,
  InlineBanner,
  SegmentedControl,
  TextField,
} from "@/components/ui/Primitives";
import { qk } from "@/data/keys";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { parseSmbAddressInput } from "@/lib/format";
import { smbShareTest, smbShareUpsert } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useToastStore } from "@/stores/toastStore";
import type { SmbAuthMode, SmbBindPrefill, SmbShareView } from "@/types/phase1";

export function SmbShareDialog({
  open,
  mode,
  share,
  bindPrefill,
  focusField,
  onClose,
  onSaved,
}: {
  open: boolean;
  mode: "add" | "edit" | "bind";
  share?: SmbShareView | null;
  bindPrefill?: SmbBindPrefill | null;
  focusField?: "host" | "user" | "password" | "rootPath";
  onClose: () => void;
  onSaved?: (saved: SmbShareView) => void;
}) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);
  const qc = useQueryClient();

  const [host, setHost] = useState("");
  const [port, setPort] = useState("445");
  const [shareName, setShareName] = useState("");
  const [rootPath, setRootPath] = useState("/");
  const [displayName, setDisplayName] = useState("");
  const [aliases, setAliases] = useState("");
  const [authMode, setAuthMode] = useState<SmbAuthMode>("password");
  const [domain, setDomain] = useState("");
  const [userName, setUserName] = useState("");
  const [password, setPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);

  const [hostError, setHostError] = useState<string | null>(null);
  const [portError, setPortError] = useState<string | null>(null);
  const [shareError, setShareError] = useState<string | null>(null);
  const [userError, setUserError] = useState<string | null>(null);
  const [passwordError, setPasswordError] = useState<string | null>(null);
  const [globalError, setGlobalError] = useState<string | null>(null);
  const [testBanner, setTestBanner] = useState<{
    ok: boolean;
    message: string;
  } | null>(null);

  const [busy, setBusy] = useState(false);
  const [testing, setTesting] = useState(false);

  const hostRef = useRef<HTMLInputElement | null>(null);
  const userRef = useRef<HTMLInputElement | null>(null);
  const passwordRef = useRef<HTMLInputElement | null>(null);
  const rootPathRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!open) return;
    setHostError(null);
    setPortError(null);
    setShareError(null);
    setUserError(null);
    setPasswordError(null);
    setGlobalError(null);
    setTestBanner(null);
    setPassword("");
    setBusy(false);
    setTesting(false);

    if (mode === "edit" && share) {
      setHost(share.host);
      setPort(String(share.port || 445));
      setShareName(share.share);
      setRootPath(share.rootPath || "/");
      setDisplayName(share.name);
      setAliases(share.aliases.join(", "));
      setAuthMode(
        share.authMode === "system" ||
          share.authMode === "guest" ||
          share.authMode === "password"
          ? share.authMode
          : "password",
      );
      setDomain(share.domain ?? "");
      setUserName(share.userName ?? "");
    } else if (mode === "bind" && bindPrefill) {
      setHost(bindPrefill.host);
      setPort(String(bindPrefill.port ?? 445));
      setShareName(bindPrefill.share);
      setRootPath(bindPrefill.rootPath ?? "/");
      setDisplayName(`${bindPrefill.host} · ${bindPrefill.share}`);
      setAliases("");
      setAuthMode("password");
      setDomain("");
      setUserName("");
    } else {
      setHost("");
      setPort("445");
      setShareName("");
      setRootPath("/");
      setDisplayName("");
      setAliases("");
      setAuthMode("password");
      setDomain("");
      setUserName("");
    }

    window.setTimeout(() => {
      if (mode === "bind" || focusField === "user") {
        userRef.current?.focus();
      } else if (focusField === "password") {
        passwordRef.current?.focus();
      } else if (focusField === "rootPath") {
        rootPathRef.current?.focus();
      } else {
        hostRef.current?.focus();
      }
    }, 50);
  }, [open, mode, share, bindPrefill, focusField]);

  const parsedPort = Number(port.trim() || "445");
  const isNonDefaultPort = Number.isFinite(parsedPort) && parsedPort !== 445;

  const handleHostChange = (val: string) => {
    setHostError(null);
    const parsed = parseSmbAddressInput(val);
    if (parsed) {
      setHost(parsed.host);
      if (parsed.port) setPort(String(parsed.port));
      setShareName(parsed.share);
      if (parsed.rootPath && parsed.rootPath !== "/") {
        setRootPath(parsed.rootPath);
      }
      if (!displayName.trim()) {
        setDisplayName(`${parsed.host} · ${parsed.share}`);
      }
      pushToast({ message: t.smb.dialog.addressParsed, tone: "info" });
    } else {
      setHost(val);
    }
  };

  const validate = (): boolean => {
    let ok = true;
    setHostError(null);
    setPortError(null);
    setShareError(null);
    setUserError(null);
    setPasswordError(null);
    setGlobalError(null);

    if (!host.trim()) {
      setHostError(t.smb.validation.hostRequired);
      ok = false;
    }
    if (!Number.isInteger(parsedPort) || parsedPort < 1 || parsedPort > 65535) {
      setPortError(t.smb.validation.portInvalid);
      ok = false;
    } else if (parsedPort !== 445) {
      setPortError(t.errors.smbAltPortUnsupported);
      ok = false;
    }
    if (!shareName.trim()) {
      setShareError(t.smb.validation.shareRequired);
      ok = false;
    }
    if (authMode === "password") {
      if (!userName.trim()) {
        setUserError(t.smb.validation.userRequired);
        ok = false;
      }
      if (mode !== "edit" && !password) {
        setPasswordError(t.drivemby.validation.passwordRequired);
        ok = false;
      } else if (mode === "edit" && !share?.hasPassword && !password) {
        setPasswordError(t.drivemby.validation.passwordRequired);
        ok = false;
      }
    }
    return ok;
  };

  const persistShare = async (): Promise<SmbShareView | null> => {
    const cleanHost = host.trim().toLowerCase();
    const cleanShare = shareName.trim();
    const resolvedName =
      displayName.trim() || `${cleanHost} · ${cleanShare}`;
    const aliasList = aliases
      .split(/[,，\s]+/)
      .map((a) => a.trim())
      .filter(Boolean);

    const saved = await smbShareUpsert({
      id: mode === "edit" ? share?.id : undefined,
      name: resolvedName,
      host: cleanHost,
      port: parsedPort,
      share: cleanShare,
      rootPath: rootPath.trim() === "/" ? "" : rootPath.trim(),
      authMode,
      userName: authMode === "password" ? userName.trim() : undefined,
      domain:
        authMode === "password" && domain.trim() ? domain.trim() : undefined,
      password:
        authMode === "password" && password ? password : undefined,
      aliases: aliasList.length > 0 ? aliasList : undefined,
      expectedRev: mode === "edit" ? share?.rev : undefined,
    });
    await qc.invalidateQueries({ queryKey: qk.smbShares() });
    return saved;
  };

  const handleSave = async (e?: React.FormEvent) => {
    e?.preventDefault();
    if (busy || !validate()) return;
    setBusy(true);
    setGlobalError(null);
    try {
      const saved = await persistShare();
      if (!saved) return;
      pushToast({
        message: mode === "bind" ? t.smb.bindSuccess : t.smb.success,
        tone: "success",
      });
      onSaved?.(saved);
      onClose();
    } catch (err) {
      const parsed = parseAppError(err);
      const msg = getLocalizedErrorMessage(parsed, locale);
      if (parsed.code === "smb.altPortUnsupported") {
        setPortError(msg);
      } else if (parsed.code === "smb.authFailed") {
        setPasswordError(msg);
      } else {
        setGlobalError(msg);
      }
    } finally {
      setBusy(false);
    }
  };

  const handleTestExisting = async () => {
    if (!share) return;
    setTesting(true);
    setTestBanner(null);
    try {
      const res = await smbShareTest(share.id);
      setTestBanner({
        ok: res.ok,
        message: res.message,
      });
    } catch (err) {
      const parsed = parseAppError(err);
      setTestBanner({
        ok: false,
        message: getLocalizedErrorMessage(parsed, locale),
      });
    } finally {
      setTesting(false);
    }
  };

  const prefillBadge =
    mode === "bind" ? (
      <span className="inline-flex items-center gap-1 text-[11px] text-accent">
        <LinkIcon size={11} />
        <span>{t.smb.dialog.prefilledFromDrivemby}</span>
      </span>
    ) : null;

  return (
    <Dialog
      open={open}
      onClose={onClose}
      busy={busy || testing}
      width={600}
      title={
        mode === "bind"
          ? t.smb.dialog.titleBind
          : mode === "edit"
            ? t.smb.dialog.titleEdit
            : t.smb.dialog.titleAdd
      }
      footer={
        <>
          <div>
            {mode === "edit" && share && (
              <Button
                variant="secondary"
                size="sm"
                loading={testing}
                disabled={busy}
                onClick={() => void handleTestExisting()}
              >
                {t.smb.action.test}
              </Button>
            )}
          </div>
          <div className="flex items-center gap-2">
            <Button
              variant="ghost"
              size="sm"
              disabled={busy}
              onClick={onClose}
            >
              {t.common.cancel}
            </Button>
            <Button
              variant="primary"
              size="sm"
              loading={busy}
              onClick={() => void handleSave()}
            >
              {t.smb.action.save}
            </Button>
          </div>
        </>
      }
    >
      <form className="space-y-5" onSubmit={(e) => void handleSave(e)}>
        {mode === "bind" && bindPrefill && (
          <InlineBanner tone="info" icon={<LinkIcon size={16} />}>
            {fmt(t.smb.dialog.bindBanner, {
              path: `\\\\${bindPrefill.host}\\${bindPrefill.share}`,
            })}
          </InlineBanner>
        )}

        {/* Section 1: Server */}
        <div className="space-y-3">
          <div className="text-[12px] font-semibold uppercase tracking-wider text-fg-subtle">
            {t.smb.section.server}
          </div>
          <div className="grid grid-cols-[1fr_96px] gap-3">
            <TextField
              ref={hostRef}
              label={t.smb.field.host}
              labelAdornment={prefillBadge}
              placeholder={t.smb.field.hostPlaceholder}
              helperText={t.smb.field.hostHelp}
              value={host}
              onChange={(e) => handleHostChange(e.target.value)}
              error={hostError}
              className="font-mono-code text-[13px]"
            />
            <TextField
              label={t.smb.field.port}
              type="number"
              min={1}
              max={65535}
              value={port}
              onChange={(e) => {
                setPort(e.target.value);
                setPortError(null);
              }}
              error={portError}
              className="font-mono-code text-[13px] tabular-nums"
            />
          </div>
          {isNonDefaultPort && !portError && (
            <div className="flex items-center gap-2 rounded-control bg-warning-soft px-3 py-2 text-[12px] text-warning">
              <AlertTriangleIcon size={14} className="shrink-0" />
              <span>{t.smb.field.portHelpNonDefault}</span>
            </div>
          )}
        </div>

        {/* Section 2: Authentication */}
        <div className="space-y-3">
          <div className="text-[12px] font-semibold uppercase tracking-wider text-fg-subtle">
            {t.smb.section.auth}
          </div>
          <SegmentedControl<SmbAuthMode>
            ariaLabel={t.smb.field.authMode}
            value={authMode}
            onChange={(next) => {
              setAuthMode(next);
              setUserError(null);
              setPasswordError(null);
            }}
            options={[
              { value: "system", label: t.library.smb.authSystem },
              { value: "password", label: t.library.smb.authPassword },
              { value: "guest", label: t.library.smb.authGuest },
            ]}
          />

          {authMode === "system" && (
            <p className="text-[12px] text-fg-muted">{t.smb.auth.systemHelp}</p>
          )}
          {authMode === "guest" && (
            <div className="flex items-center gap-2 rounded-control bg-warning-soft px-3 py-2 text-[12px] text-warning">
              <AlertTriangleIcon size={14} className="shrink-0" />
              <span>{t.smb.auth.guestHelp}</span>
            </div>
          )}
          {authMode === "password" && (
            <div className="space-y-3">
              <div className="grid grid-cols-[1fr_2fr] gap-3">
                <TextField
                  label={t.smb.field.domain}
                  placeholder={t.smb.field.domainPlaceholder}
                  value={domain}
                  onChange={(e) => setDomain(e.target.value)}
                />
                <TextField
                  ref={userRef}
                  label={t.smb.field.user}
                  value={userName}
                  onChange={(e) => {
                    setUserName(e.target.value);
                    setUserError(null);
                  }}
                  error={userError}
                />
              </div>
              <TextField
                ref={passwordRef}
                type={showPassword ? "text" : "password"}
                label={t.smb.field.password}
                placeholder={
                  mode === "edit" && share?.hasPassword
                    ? t.smb.field.passwordSaved
                    : "••••••••"
                }
                value={password}
                onChange={(e) => {
                  setPassword(e.target.value);
                  setPasswordError(null);
                }}
                error={passwordError}
                helperText={
                  <span className="inline-flex items-center gap-1">
                    <LockIcon size={11} />
                    <span>{t.smb.field.credentialNote}</span>
                  </span>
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
                    {showPassword ? (
                      <EyeOffIcon size={15} />
                    ) : (
                      <EyeIcon size={15} />
                    )}
                  </IconButton>
                }
              />
            </div>
          )}
        </div>

        {/* Section 3: Share & Root Path */}
        <div className="space-y-3">
          <div className="text-[12px] font-semibold uppercase tracking-wider text-fg-subtle">
            {t.smb.section.shares}
          </div>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <TextField
              label={t.smb.field.share}
              labelAdornment={prefillBadge}
              placeholder={t.smb.field.sharePlaceholder}
              value={shareName}
              onChange={(e) => {
                setShareName(e.target.value);
                setShareError(null);
              }}
              error={shareError}
              className="font-mono-code text-[13px]"
            />
            <TextField
              ref={rootPathRef}
              label={t.smb.field.rootPath}
              placeholder={t.smb.field.rootPathPlaceholder}
              helperText={
                mode === "bind"
                  ? t.smb.field.rootPathBindHelp
                  : t.smb.field.rootPathHelp
              }
              value={rootPath}
              onChange={(e) => setRootPath(e.target.value)}
              className="font-mono-code text-[13px]"
            />
          </div>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <TextField
              label={t.smb.field.displayName}
              placeholder={
                host && shareName ? `${host} · ${shareName}` : "NAS · Movies"
              }
              value={displayName}
              onChange={(e) => setDisplayName(e.target.value)}
            />
            <TextField
              label={t.smb.field.aliases}
              placeholder={t.smb.field.aliasesPlaceholder}
              value={aliases}
              onChange={(e) => setAliases(e.target.value)}
              className="font-mono-code text-[13px]"
            />
          </div>
        </div>

        {testBanner && (
          <InlineBanner
            tone={testBanner.ok ? "success" : "danger"}
            icon={
              testBanner.ok ? (
                <CheckCircleFillIcon size={16} />
              ) : (
                <AlertCircleIcon size={16} />
              )
            }
          >
            {testBanner.message}
          </InlineBanner>
        )}

        {globalError && (
          <InlineBanner tone="danger">{globalError}</InlineBanner>
        )}

        <button type="submit" className="hidden" aria-hidden="true" />
      </form>
    </Dialog>
  );
}
