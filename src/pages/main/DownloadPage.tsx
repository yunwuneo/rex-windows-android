import { useMemo, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { DownloadIcon, PlayFillIcon, TrashIcon } from "@/design-system/icons";
import { RexImage } from "@/components/media/RexImage";
import { Dialog } from "@/components/ui/Dialog";
import {
  Button,
  EmptyState,
  IconButton,
  ProgressBar,
  Skeleton,
  SpecBadge,
} from "@/components/ui/Primitives";
import { SegmentedControl } from "@/components/ui/SegmentedControl";
import { useDownloads } from "@/data/hooks";
import { qk } from "@/data/keys";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { formatBytes, parseBigIntSafe } from "@/lib/format";
import {
  downloadDelete,
  openSettingsWindow,
  playbackStartItem,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { useNavStore } from "@/stores/navStore";
import { useToastStore } from "@/stores/toastStore";
import type { DownloadDto } from "@/types/phase4";

type DownloadTab = "active" | "completed";

export interface DownloadPageProps {
  getScrollTop?: () => number;
}

/**
 * Download Queue & Offline Records Page (Phase 4 UI/UX Spec §7.3).
 * Displays status tabs, tabular-nums byte progress, deletion confirmation with local cache toggle,
 * and an honest empty state explaining streaming-first architecture.
 */
export function DownloadPage(_props: DownloadPageProps) {
  const locale = useAppStore((s) => s.locale);
  const setActivePlayback = useAppStore((s) => s.setActivePlayback);
  const t = dictionaries[locale];
  const dlT = t.watchExtra.download;
  const navigateRoot = useNavStore((s) => s.navigateRoot);
  const pushToast = useToastStore((s) => s.push);
  const qc = useQueryClient();

  const activeEnv = useEnvironmentStore((s) => s.getActiveEnvironment());
  const { data: downloads = [], isPending } = useDownloads(activeEnv.id);

  const [tab, setTab] = useState<DownloadTab>("active");
  const [deleteTarget, setDeleteTarget] = useState<DownloadDto | null>(null);
  const [deleteLocalFile, setDeleteLocalFile] = useState(true);
  const [deleting, setDeleting] = useState(false);

  const activeItems = useMemo(
    () =>
      downloads.filter(
        (d) =>
          d.status === "queued" ||
          d.status === "downloading" ||
          d.status === "paused" ||
          d.status === "failed",
      ),
    [downloads],
  );

  const completedItems = useMemo(
    () =>
      downloads.filter(
        (d) => d.status === "completed" || d.status === "cancelled",
      ),
    [downloads],
  );

  const totalUsedBytes = useMemo(() => {
    let sum = 0n;
    for (const d of downloads) {
      sum += parseBigIntSafe(d.downloadedBytes);
    }
    return sum.toString();
  }, [downloads]);

  const displayed = tab === "active" ? activeItems : completedItems;

  const handleConfirmDelete = async () => {
    if (!deleteTarget) return;
    setDeleting(true);
    try {
      await downloadDelete(deleteTarget.id, deleteLocalFile);
      await qc.invalidateQueries({ queryKey: qk.downloads(activeEnv.id) });
      pushToast({ message: t.common.delete, tone: "info" });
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

  const handleClearCompleted = async () => {
    if (completedItems.length === 0) return;
    setDeleting(true);
    try {
      for (const item of completedItems) {
        await downloadDelete(item.id, false);
      }
      await qc.invalidateQueries({ queryKey: qk.downloads(activeEnv.id) });
      pushToast({ message: dlT.clearCompleted, tone: "info" });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setDeleting(false);
    }
  };

  const handlePlayCompleted = async (dl: DownloadDto) => {
    if (!dl.catalogId || !dl.itemId) return;
    try {
      const res = await playbackStartItem({
        catalogId: dl.catalogId,
        itemId: dl.itemId,
        mediaSourceId: dl.mediaSourceId ?? undefined,
        title: dl.title,
      });
      setActivePlayback({
        catalogId: dl.catalogId,
        itemId: dl.itemId,
        title: dl.title,
        transport: res.transport,
        mediaSourceId: res.mediaSourceId,
      });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    }
  };

  const usedLabel = formatBytes(totalUsedBytes) || "0 B";

  return (
    <div
      data-testid="download-page"
      className="rex-page-pad mx-auto max-w-[1120px] space-y-6 py-6 pb-14"
    >
      {/* Top Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-[28px] font-bold leading-[34px] text-fg">
          {dlT.title}
        </h1>

        <div className="flex flex-wrap items-center gap-3">
          <span className="text-[12px] text-fg-muted tabular-nums">
            {fmt(dlT.diskSummary, { used: usedLabel })}
          </span>
          <Button
            variant="ghost"
            size="sm"
            disabled={completedItems.length === 0 || deleting}
            onClick={() => void handleClearCompleted()}
          >
            {dlT.clearCompleted}
          </Button>
        </div>
      </div>

      {/* Tabs */}
      <SegmentedControl<DownloadTab>
        size="sm"
        value={tab}
        onChange={setTab}
        options={[
          {
            value: "active",
            label: dlT.tabActive,
            badge: activeItems.length,
          },
          {
            value: "completed",
            label: dlT.tabCompleted,
            badge: completedItems.length,
          },
        ]}
      />

      {/* Task List or Honest Empty State */}
      {isPending && downloads.length === 0 ? (
        <div className="space-y-3">
          {Array.from({ length: 3 }).map((_, i) => (
            <Skeleton key={i} className="h-[76px] w-full rounded-card" />
          ))}
        </div>
      ) : displayed.length === 0 ? (
        <EmptyState
          illustration={<DownloadIcon size={52} className="text-fg-subtle" />}
          title={dlT.emptyTitle}
          description={dlT.emptyDesc}
          actions={
            <>
              <Button
                variant="primary"
                size="sm"
                onClick={() => navigateRoot("libraries")}
              >
                {dlT.browseLibraries}
              </Button>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => void openSettingsWindow("cache")}
              >
                {dlT.cacheSettings}
              </Button>
            </>
          }
        />
      ) : (
        <div className="space-y-3">
          {displayed.map((dl) => {
            const totalBi = parseBigIntSafe(dl.totalBytes);
            const doneBi = parseBigIntSafe(dl.downloadedBytes);
            const pct =
              dl.status === "completed"
                ? 100
                : totalBi > 0n
                  ? Math.min(100, Number((doneBi * 1000n) / totalBi) / 10)
                  : 0;
            const doneStr = formatBytes(dl.downloadedBytes) || "0 B";
            const totalStr = formatBytes(dl.totalBytes) || "—";

            const statusTone =
              dl.status === "completed"
                ? "success"
                : dl.status === "failed"
                  ? "danger"
                  : dl.status === "downloading"
                    ? "accent"
                    : "default";

            return (
              <div
                key={dl.id}
                className="rex-card grid min-h-[76px] grid-cols-[112px_1fr_auto] items-center gap-4 px-3.5 py-2.5"
              >
                <div className="aspect-video w-[112px] overflow-hidden rounded-control border border-line bg-group">
                  <RexImage
                    src={dl.posterUrl}
                    alt={dl.title}
                    fallbackTitle={dl.title}
                    fallbackMode="backdrop"
                    className="object-cover"
                  />
                </div>

                <div className="min-w-0 space-y-1.5">
                  <div className="truncate text-[14px] font-semibold text-fg">
                    {dl.title}
                  </div>
                  {dl.subtitle && (
                    <div className="truncate text-[12px] text-fg-muted">
                      {dl.subtitle}
                    </div>
                  )}
                  <div className="flex items-center gap-3">
                    <ProgressBar percent={pct} height={4} className="flex-1" />
                    <span className="shrink-0 text-[12px] text-fg-muted tabular-nums">
                      {pct.toFixed(0)}% · {doneStr} / {totalStr}
                    </span>
                  </div>
                  {dl.errorMessage && (
                    <div className="truncate text-[12px] text-danger">
                      {dl.errorMessage}
                    </div>
                  )}
                </div>

                <div className="flex shrink-0 items-center gap-1.5">
                  <SpecBadge tone={statusTone}>{dl.status}</SpecBadge>
                  {dl.status === "completed" && dl.catalogId && dl.itemId && (
                    <IconButton
                      size="sm"
                      variant="surface"
                      label={dlT.playNow}
                      onClick={() => void handlePlayCompleted(dl)}
                    >
                      <PlayFillIcon size={13} />
                    </IconButton>
                  )}
                  <IconButton
                    size="sm"
                    variant="ghost"
                    label={t.common.delete}
                    onClick={() => {
                      setDeleteLocalFile(true);
                      setDeleteTarget(dl);
                    }}
                  >
                    <TrashIcon size={14} className="text-danger" />
                  </IconButton>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {/* Delete Confirmation Dialog */}
      <Dialog
        open={Boolean(deleteTarget)}
        onClose={() => setDeleteTarget(null)}
        busy={deleting}
        width={420}
        title={dlT.deleteConfirmTitle}
        footer={
          <>
            <div />
            <div className="flex items-center gap-2">
              <Button
                variant="ghost"
                size="sm"
                onClick={() => setDeleteTarget(null)}
              >
                {t.common.cancel}
              </Button>
              <Button
                variant="danger"
                size="sm"
                loading={deleting}
                onClick={() => void handleConfirmDelete()}
              >
                {t.common.delete}
              </Button>
            </div>
          </>
        }
      >
        <div className="space-y-4">
          <p className="text-[14px] text-fg-muted">{dlT.deleteConfirmDesc}</p>
          <label className="flex cursor-pointer items-center gap-2 text-[14px] text-fg">
            <input
              type="checkbox"
              checked={deleteLocalFile}
              onChange={(e) => setDeleteLocalFile(e.target.checked)}
              className="h-4 w-4 accent-[var(--accent)]"
            />
            <span>{dlT.deleteLocalFileCheck}</span>
          </label>
        </div>
      </Dialog>
    </div>
  );
}
