import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  ChevronDownIcon,
  CopyIcon,
  DrivembyMark,
  ExternalLinkIcon,
  FilmIcon,
  FolderNetworkIcon,
  MoreHorizontalIcon,
  PlusIcon,
  RefreshIcon,
  StackIcon,
  TrashIcon,
  TvIcon,
} from "@/design-system/icons";
import { CloudNasIllustration } from "@/design-system/illustrations";
import { DrivembyConnectDialog } from "@/components/library/DrivembyConnectDialog";
import { SmbShareDialog } from "@/components/library/SmbShareDialog";
import { Dialog } from "@/components/ui/Dialog";
import { FloatingMenu, type MenuItemSpec } from "@/components/ui/Menu";
import {
  Button,
  EmptyState,
  IconButton,
  InlineBanner,
  Skeleton,
  SourceMonogram,
  SpecBadge,
  StatusPill,
  type ConnectionStatus,
} from "@/components/ui/Primitives";
import { useCatalogs, useDrivembyViews, useSmbShares } from "@/data/hooks";
import { qk } from "@/data/keys";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import {
  classifyDriveKind,
  formatShortTime,
  getDriveDisplayName,
} from "@/lib/format";
import { smbShareDelete, smbShareTest } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import { useToastStore } from "@/stores/toastStore";
import type { CatalogView, SmbShareView } from "@/types/phase1";

const COLLAPSE_STORAGE_KEY = "rex.libraries.collapsed";

function loadCollapsedGroups(): Record<string, boolean> {
  try {
    const raw = window.localStorage.getItem(COLLAPSE_STORAGE_KEY);
    return raw ? (JSON.parse(raw) as Record<string, boolean>) : {};
  } catch {
    return {};
  }
}

function DrivembyCard({
  catalog,
  onManage,
  onBrowse,
}: {
  catalog: CatalogView;
  onManage: (catalog: CatalogView, focusPassword?: boolean) => void;
  onBrowse: (
    catalogId: string,
    kind: "movies" | "tvshows" | "boxsets" | "all",
    viewId?: string,
  ) => void;
}) {
  const locale = useAppStore((s) => s.locale);
  const discoveredDrives = useAppStore(
    (s) => s.discoveredDrives[catalog.id] ?? [],
  );
  const t = dictionaries[locale];
  const qc = useQueryClient();

  const { data: viewsData, isFetching, isError, dataUpdatedAt } =
    useDrivembyViews(catalog.authState === "ok" ? catalog.id : undefined);

  const [menuAnchor, setMenuAnchor] = useState<DOMRect | null>(null);

  const status: ConnectionStatus =
    catalog.authState === "password_invalid" ||
    catalog.authState === "needs_login"
      ? "authExpired"
      : isError
        ? "offline"
        : isFetching && !viewsData
          ? "checking"
          : "connected";

  const statusLabel =
    status === "authExpired"
      ? t.status.authExpired
      : status === "offline"
        ? t.status.offline
        : status === "checking"
          ? t.status.checking
          : t.status.connected;

  const views = viewsData?.items ?? [];
  const movieView = views.find(
    (v) => v.collectionType?.toLowerCase() === "movies",
  );
  const tvView = views.find(
    (v) => v.collectionType?.toLowerCase() === "tvshows",
  );

  const handleRefresh = () => {
    void qc.invalidateQueries({ queryKey: qk.views(catalog.id) });
    void qc.invalidateQueries({ queryKey: qk.latest(catalog.id) });
    void qc.invalidateQueries({ queryKey: qk.resume(catalog.id) });
  };

  const menuItems: MenuItemSpec[] = [
    {
      id: "manage",
      label: t.library.drivemby.manage,
      onSelect: () => onManage(catalog, false),
    },
    {
      id: "console",
      label: t.library.drivemby.openConsole,
      icon: <ExternalLinkIcon size={14} />,
      onSelect: () => window.open("https://drivemby.com/console", "_blank"),
    },
    {
      id: "reauth",
      label: t.library.drivemby.reauth,
      dividerBefore: true,
      onSelect: () => onManage(catalog, true),
    },
  ];

  const hostDisplay = (() => {
    try {
      return new URL(catalog.latestServerUrl || catalog.serverUrl).host;
    } catch {
      return catalog.serverUrl;
    }
  })();

  return (
    <div className="rex-card p-5">
      {/* Header Row */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex min-w-0 items-center gap-3.5">
          <div className="flex h-12 w-12 shrink-0 items-center justify-center rounded-card">
            <DrivembyMark size={48} />
          </div>
          <div className="min-w-0">
            <div className="truncate text-[16px] font-semibold text-fg">
              {catalog.name || "Drivemby"}
            </div>
            <div className="mt-0.5 truncate text-[12px] text-fg-muted">
              {catalog.userName} · {hostDisplay}
            </div>
          </div>
        </div>

        <div className="flex items-center gap-2">
          <StatusPill status={status} label={statusLabel} />
          <Button
            variant="secondary"
            size="sm"
            disabled={status === "authExpired"}
            onClick={() => onBrowse(catalog.id, "all")}
          >
            {t.library.drivemby.browse}
          </Button>
          <IconButton
            label={t.library.drivemby.refresh}
            size="md"
            onClick={handleRefresh}
          >
            <RefreshIcon
              size={16}
              className={isFetching ? "animate-spin text-accent" : ""}
            />
          </IconButton>
          <IconButton
            label={t.common.more}
            size="md"
            onClick={(e) => setMenuAnchor(e.currentTarget.getBoundingClientRect())}
          >
            <MoreHorizontalIcon size={16} />
          </IconButton>
        </div>
      </div>

      {/* Auth Expired / Offline Banners */}
      {status === "authExpired" && (
        <InlineBanner
          tone="danger"
          className="mt-4"
          action={
            <Button
              variant="primary"
              size="sm"
              onClick={() => onManage(catalog, true)}
            >
              {t.library.drivemby.reauth}
            </Button>
          }
        >
          {t.library.drivemby.authExpiredBanner}
        </InlineBanner>
      )}
      {status === "offline" && (
        <InlineBanner
          tone="warning"
          className="mt-4"
          action={
            <Button variant="ghost" size="sm" onClick={handleRefresh}>
              {t.common.retry}
            </Button>
          }
        >
          {fmt(t.library.drivemby.offlineBanner, { line: hostDisplay })}
        </InlineBanner>
      )}

      {/* Divider */}
      <div className="my-4 border-t border-line" />

      {/* Library View Tiles */}
      <div
        className="grid gap-3"
        style={{ gridTemplateColumns: "repeat(auto-fill, minmax(160px, 1fr))" }}
      >
        <button
          type="button"
          onClick={() => onBrowse(catalog.id, "movies", movieView?.id)}
          className="flex h-16 cursor-pointer items-center gap-3 rounded-control border border-transparent bg-group px-3.5 text-left transition-colors hover:border-line-strong"
        >
          <FilmIcon size={20} className="shrink-0 text-accent" />
          <div className="min-w-0">
            <div className="truncate text-[14px] font-semibold text-fg">
              {movieView?.name ?? t.library.drivemby.viewMovies}
            </div>
            <div className="text-[12px] text-fg-muted">
              {t.browse.kind.movies}
            </div>
          </div>
        </button>

        <button
          type="button"
          onClick={() => onBrowse(catalog.id, "tvshows", tvView?.id)}
          className="flex h-16 cursor-pointer items-center gap-3 rounded-control border border-transparent bg-group px-3.5 text-left transition-colors hover:border-line-strong"
        >
          <TvIcon size={20} className="shrink-0 text-accent" />
          <div className="min-w-0">
            <div className="truncate text-[14px] font-semibold text-fg">
              {tvView?.name ?? t.library.drivemby.viewShows}
            </div>
            <div className="text-[12px] text-fg-muted">
              {t.browse.kind.tvshows}
            </div>
          </div>
        </button>

        <button
          type="button"
          onClick={() => onBrowse(catalog.id, "boxsets")}
          className="flex h-16 cursor-pointer items-center gap-3 rounded-control border border-transparent bg-group px-3.5 text-left transition-colors hover:border-line-strong"
        >
          <StackIcon size={20} className="shrink-0 text-accent" />
          <div className="min-w-0">
            <div className="truncate text-[14px] font-semibold text-fg">
              {t.library.drivemby.viewCollections}
            </div>
            <div className="text-[12px] text-fg-muted">
              {t.browse.kind.boxsets}
            </div>
          </div>
        </button>
      </div>

      {/* Cloud Sources Row */}
      <div className="mt-4 flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2.5">
          <span className="text-[12px] text-fg-subtle">
            {t.library.drivemby.cloudSources}
          </span>
          {discoveredDrives.length > 0 ? (
            discoveredDrives.map((drive) => {
              const kind = classifyDriveKind(drive, false);
              return (
                <span
                  key={drive}
                  className="inline-flex items-center gap-1.5 text-[13px] text-fg"
                >
                  <SourceMonogram kind={kind} size="sm" />
                  <span>{getDriveDisplayName(drive, false, locale)}</span>
                </span>
              );
            })
          ) : (
            <div className="flex flex-wrap items-center gap-2">
              <SourceMonogram kind="baiduyun" size="sm" muted />
              <SourceMonogram kind="guangyapan" size="sm" muted />
              <SourceMonogram kind="pan115" size="sm" muted />
              <span className="text-[12px] text-fg-subtle">
                {t.library.drivemby.cloudSourcesEmpty}
              </span>
            </div>
          )}
        </div>

        <a
          href="https://drivemby.com/console"
          target="_blank"
          rel="noreferrer"
          className="inline-flex items-center gap-1 text-[12px] font-medium text-accent hover:underline"
        >
          <span>{t.library.drivemby.openConsole}</span>
          <ExternalLinkIcon size={12} />
        </a>
      </div>

      {dataUpdatedAt > 0 && (
        <div className="mt-2 text-[12px] text-fg-subtle tabular-nums">
          {fmt(t.library.drivemby.lastRefreshed, {
            time: formatShortTime(dataUpdatedAt, locale),
          })}
        </div>
      )}

      <FloatingMenu
        open={Boolean(menuAnchor)}
        onClose={() => setMenuAnchor(null)}
        anchorRect={menuAnchor}
        align="right"
        items={menuItems}
      />
    </div>
  );
}

function SmbShareCard({
  share,
  onEdit,
  onRequestDelete,
}: {
  share: SmbShareView;
  onEdit: (share: SmbShareView) => void;
  onRequestDelete: (share: SmbShareView) => void;
}) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);

  const [status, setStatus] = useState<ConnectionStatus>("connected");
  const [testing, setTesting] = useState(false);
  const [menuAnchor, setMenuAnchor] = useState<DOMRect | null>(null);

  const uncPath = `\\\\${share.host}\\${share.share}${
    share.rootPath ? share.rootPath.replace(/\//g, "\\") : ""
  }`;

  const authLabel =
    share.authMode === "system"
      ? t.library.smb.authSystem
      : share.authMode === "guest"
        ? t.library.smb.authGuest
        : t.library.smb.authPassword;

  const handleTest = async () => {
    setTesting(true);
    setStatus("checking");
    try {
      await smbShareTest(share.id);
      setStatus("connected");
      pushToast({
        message: fmt(t.library.smb.testOk, { name: share.name }),
        tone: "success",
      });
    } catch (err) {
      const parsed = parseAppError(err);
      setStatus(
        parsed.code === "smb.authFailed" || parsed.code === "smb.guestBlocked"
          ? "authExpired"
          : "offline",
      );
      pushToast({
        message: getLocalizedErrorMessage(parsed, locale),
        tone: "danger",
      });
    } finally {
      setTesting(false);
    }
  };

  const menuItems: MenuItemSpec[] = [
    {
      id: "copy",
      label: t.library.smb.copyUnc,
      icon: <CopyIcon size={14} />,
      onSelect: () => {
        void navigator.clipboard?.writeText(uncPath);
        pushToast({ message: t.common.copied, tone: "info" });
      },
    },
    {
      id: "remove",
      label: t.library.smb.remove,
      icon: <TrashIcon size={14} />,
      danger: true,
      dividerBefore: true,
      onSelect: () => onRequestDelete(share),
    },
  ];

  return (
    <div className="rex-card flex min-h-[128px] flex-col justify-between p-4">
      <div className="space-y-2">
        <div className="flex items-start justify-between gap-2">
          <div className="flex min-w-0 items-center gap-2.5">
            <SourceMonogram kind="smb" size="lg" />
            <div className="min-w-0">
              <div className="truncate text-[14px] font-semibold text-fg">
                {share.name}
              </div>
              <div
                title={uncPath}
                className="font-mono-code truncate text-[12px] text-fg-muted"
              >
                {uncPath}
              </div>
            </div>
          </div>
          <StatusPill
            status={status}
            label={
              status === "checking"
                ? t.status.checking
                : status === "authExpired"
                  ? t.status.credentialInvalid
                  : status === "offline"
                    ? t.status.offline
                    : t.status.connected
            }
          />
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <SpecBadge>{authLabel}</SpecBadge>
          {share.port !== 445 && <SpecBadge>:{share.port}</SpecBadge>}
        </div>
      </div>

      <div className="mt-3 flex items-center justify-end gap-1.5">
        <Button
          variant="ghost"
          size="sm"
          loading={testing}
          onClick={() => void handleTest()}
        >
          {t.library.smb.test}
        </Button>
        <Button variant="ghost" size="sm" onClick={() => onEdit(share)}>
          {t.library.smb.edit}
        </Button>
        <IconButton
          label={t.common.more}
          size="sm"
          onClick={(e) => setMenuAnchor(e.currentTarget.getBoundingClientRect())}
        >
          <MoreHorizontalIcon size={15} />
        </IconButton>
      </div>

      <FloatingMenu
        open={Boolean(menuAnchor)}
        onClose={() => setMenuAnchor(null)}
        anchorRect={menuAnchor}
        align="right"
        items={menuItems}
      />
    </div>
  );
}

export function LibrariesPage() {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const push = useNavStore((s) => s.push);
  const pushToast = useToastStore((s) => s.push);
  const qc = useQueryClient();

  const { data: catalogs = [], isPending: catalogsLoading } = useCatalogs();
  const { data: shares = [], isPending: sharesLoading } = useSmbShares();

  const [collapsed, setCollapsed] = useState<Record<string, boolean>>(
    loadCollapsedGroups,
  );
  const [addMenuAnchor, setAddMenuAnchor] = useState<DOMRect | null>(null);

  const [drivembyDialog, setDrivembyDialog] = useState<{
    open: boolean;
    mode: "connect" | "manage";
    catalog?: CatalogView | null;
    focusPassword?: boolean;
  }>({ open: false, mode: "connect" });

  const [smbDialog, setSmbDialog] = useState<{
    open: boolean;
    mode: "add" | "edit";
    share?: SmbShareView | null;
  }>({ open: false, mode: "add" });

  const [deleteTarget, setDeleteTarget] = useState<SmbShareView | null>(null);
  const [deleting, setDeleting] = useState(false);

  const toggleGroup = (id: string) => {
    setCollapsed((prev) => {
      const next = { ...prev, [id]: !prev[id] };
      try {
        window.localStorage.setItem(COLLAPSE_STORAGE_KEY, JSON.stringify(next));
      } catch {
        // ignore
      }
      return next;
    });
  };

  const handleConfirmDeleteShare = async () => {
    if (!deleteTarget) return;
    setDeleting(true);
    try {
      await smbShareDelete(deleteTarget.id);
      await qc.invalidateQueries({ queryKey: qk.smbShares() });
      pushToast({ message: t.library.smb.remove, tone: "info" });
      setDeleteTarget(null);
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setDeleting(false);
    }
  };

  const addMenuItems: MenuItemSpec[] = [
    {
      id: "add-drivemby",
      label: t.library.addDrivemby,
      sublabel:
        catalogs.length > 0 ? t.library.alreadyConnected : undefined,
      icon: <DrivembyMark size={16} />,
      onSelect: () =>
        setDrivembyDialog({
          open: true,
          mode: catalogs.length > 0 ? "manage" : "connect",
          catalog: catalogs[0],
        }),
    },
    {
      id: "add-smb",
      label: t.library.addSmb,
      icon: <FolderNetworkIcon size={16} />,
      onSelect: () => setSmbDialog({ open: true, mode: "add" }),
    },
    {
      id: "add-115",
      label: t.library.add115Native,
      sublabel: t.common.phaseLater,
      icon: <SourceMonogram kind="pan115" size="sm" />,
      disabled: true,
      dividerBefore: true,
    },
  ];

  const isLoading = catalogsLoading && sharesLoading;
  const isEmpty = !isLoading && catalogs.length === 0 && shares.length === 0;

  return (
    <div className="rex-page-pad mx-auto max-w-[1120px] py-6">
      {/* Page Action Header */}
      <div className="mb-6 flex items-center justify-between gap-3">
        <h1 className="text-[28px] font-bold leading-[34px] text-fg">
          {t.library.title}
        </h1>
        <Button
          variant="primary"
          size="sm"
          leftIcon={<PlusIcon size={15} />}
          rightIcon={<ChevronDownIcon size={14} />}
          onClick={(e) =>
            setAddMenuAnchor(e.currentTarget.getBoundingClientRect())
          }
        >
          {t.library.add}
        </Button>
      </div>

      {isLoading ? (
        <div className="space-y-6">
          <Skeleton className="h-[220px] w-full rounded-card" />
          <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
            <Skeleton className="h-[128px] rounded-card" />
            <Skeleton className="h-[128px] rounded-card" />
          </div>
        </div>
      ) : isEmpty ? (
        <div className="flex flex-col items-center py-6">
          <EmptyState
            illustration={<CloudNasIllustration width={200} height={160} />}
            title={t.library.empty.title}
            description={t.library.empty.desc}
          />
          <div className="mt-2 grid w-full max-w-[520px] grid-cols-1 gap-4 sm:grid-cols-2">
            <button
              type="button"
              onClick={() =>
                setDrivembyDialog({ open: true, mode: "connect" })
              }
              className="rex-card flex h-[124px] cursor-pointer flex-col items-start justify-between p-4 text-left hover:-translate-y-0.5"
            >
              <DrivembyMark size={34} />
              <div>
                <div className="text-[14px] font-semibold text-fg">
                  {t.library.addDrivemby}
                </div>
                <div className="mt-0.5 text-[12px] text-fg-muted">
                  {t.library.empty.drivembyCardDesc}
                </div>
              </div>
            </button>

            <button
              type="button"
              onClick={() => setSmbDialog({ open: true, mode: "add" })}
              className="rex-card flex h-[124px] cursor-pointer flex-col items-start justify-between p-4 text-left hover:-translate-y-0.5"
            >
              <SourceMonogram kind="smb" size="md" />
              <div>
                <div className="text-[14px] font-semibold text-fg">
                  {t.library.addSmb}
                </div>
                <div className="mt-0.5 text-[12px] text-fg-muted">
                  {t.library.empty.smbCardDesc}
                </div>
              </div>
            </button>
          </div>
        </div>
      ) : (
        <div className="space-y-7">
          {/* Drivemby Group */}
          {catalogs.length > 0 && (
            <section>
              <div className="mb-3 flex h-9 items-center justify-between">
                <button
                  type="button"
                  aria-expanded={!collapsed.drivemby}
                  onClick={() => toggleGroup("drivemby")}
                  className="inline-flex cursor-pointer items-center gap-2 text-[14px] font-semibold text-fg"
                >
                  <ChevronDownIcon
                    size={16}
                    className={`transition-transform duration-[180ms] ${
                      collapsed.drivemby ? "-rotate-90" : ""
                    }`}
                  />
                  <span>{t.library.group.drivemby}</span>
                  <span className="inline-flex h-5 items-center rounded-full bg-group px-2 text-[12px] font-medium text-fg-muted tabular-nums">
                    {catalogs.length}
                  </span>
                </button>
              </div>
              {!collapsed.drivemby && (
                <div className="space-y-4">
                  {catalogs.map((cat) => (
                    <DrivembyCard
                      key={cat.id}
                      catalog={cat}
                      onManage={(c, focusPw) =>
                        setDrivembyDialog({
                          open: true,
                          mode: "manage",
                          catalog: c,
                          focusPassword: focusPw,
                        })
                      }
                      onBrowse={(cid, kind, viewId) =>
                        push({
                          name: "libraryBrowse",
                          catalogId: cid,
                          kind,
                          viewId,
                        })
                      }
                    />
                  ))}
                </div>
              )}
            </section>
          )}

          {/* Local SMB Shares Group */}
          <section>
            <div className="mb-3 flex h-9 items-center justify-between">
              <button
                type="button"
                aria-expanded={!collapsed.smb}
                onClick={() => toggleGroup("smb")}
                className="inline-flex cursor-pointer items-center gap-2 text-[14px] font-semibold text-fg"
              >
                <ChevronDownIcon
                  size={16}
                  className={`transition-transform duration-[180ms] ${
                    collapsed.smb ? "-rotate-90" : ""
                  }`}
                />
                <span>{t.library.group.smb}</span>
                <span className="inline-flex h-5 items-center rounded-full bg-group px-2 text-[12px] font-medium text-fg-muted tabular-nums">
                  {shares.length}
                </span>
              </button>
              <Button
                variant="ghost"
                size="sm"
                leftIcon={<PlusIcon size={14} />}
                onClick={() => setSmbDialog({ open: true, mode: "add" })}
              >
                {t.library.group.addShare}
              </Button>
            </div>
            {!collapsed.smb && (
              <div
                className="grid gap-4"
                style={{
                  gridTemplateColumns:
                    "repeat(auto-fill, minmax(300px, 1fr))",
                }}
              >
                {shares.map((s) => (
                  <SmbShareCard
                    key={s.id}
                    share={s}
                    onEdit={(target) =>
                      setSmbDialog({ open: true, mode: "edit", share: target })
                    }
                    onRequestDelete={(target) => setDeleteTarget(target)}
                  />
                ))}

                {/* Dashed Add Share Card */}
                <button
                  type="button"
                  onClick={() => setSmbDialog({ open: true, mode: "add" })}
                  className="flex min-h-[128px] cursor-pointer flex-col items-center justify-center gap-2 rounded-card border-[1.5px] border-dashed border-line-strong text-[13px] font-medium text-fg-muted transition-colors hover:bg-group hover:text-fg"
                >
                  <PlusIcon size={20} />
                  <span>{t.library.group.addShare}</span>
                </button>
              </div>
            )}
          </section>
        </div>
      )}

      {/* Menus & Dialogs */}
      <FloatingMenu
        open={Boolean(addMenuAnchor)}
        onClose={() => setAddMenuAnchor(null)}
        anchorRect={addMenuAnchor}
        align="right"
        items={addMenuItems}
      />

      <DrivembyConnectDialog
        open={drivembyDialog.open}
        mode={drivembyDialog.mode}
        catalog={drivembyDialog.catalog}
        focusPassword={drivembyDialog.focusPassword}
        onClose={() => setDrivembyDialog((prev) => ({ ...prev, open: false }))}
      />

      <SmbShareDialog
        open={smbDialog.open}
        mode={smbDialog.mode}
        share={smbDialog.share}
        onClose={() => setSmbDialog((prev) => ({ ...prev, open: false }))}
      />

      <Dialog
        open={Boolean(deleteTarget)}
        onClose={() => setDeleteTarget(null)}
        busy={deleting}
        width={420}
        title={fmt(t.library.smb.removeConfirmTitle, {
          name: deleteTarget?.name ?? "",
        })}
        footer={
          <>
            <div />
            <div className="flex items-center gap-2">
              <Button
                variant="ghost"
                size="sm"
                disabled={deleting}
                onClick={() => setDeleteTarget(null)}
              >
                {t.common.cancel}
              </Button>
              <Button
                variant="danger"
                size="sm"
                loading={deleting}
                onClick={() => void handleConfirmDeleteShare()}
              >
                {t.library.smb.remove}
              </Button>
            </div>
          </>
        }
      >
        <p className="text-[14px] leading-[22px] text-fg-muted">
          {t.library.smb.removeConfirmDesc}
        </p>
      </Dialog>
    </div>
  );
}
