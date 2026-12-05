import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { HardDriveIcon, RefreshIcon, TrashIcon } from "@/design-system/icons";
import {
  SettingsCard,
  SettingsResetFooter,
  SettingsRow,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import { Dialog } from "@/components/ui/Dialog";
import {
  Button,
  IconButton,
  InlineBanner,
  Skeleton,
  SpecBadge,
} from "@/components/ui/Primitives";
import { Select } from "@/components/ui/Select";
import { Switch } from "@/components/ui/Switch";
import { useCacheStats } from "@/data/hooks";
import { qk } from "@/data/keys";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { formatBytes, parseBigIntSafe } from "@/lib/format";
import { cacheClearCategory } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useToastStore } from "@/stores/toastStore";
import type { CacheCategory } from "@/types/phase4";

const IMAGE_MAX_OPTIONS = ["256", "512", "1024", "2048", "4096", "8192"];
const VIDEO_MAX_OPTIONS = ["512", "1024", "2048", "4096", "8192", "16384"];

/**
 * Pane 2: Storage & Cache (Spec §9.2 & P4-B8).
 * Segmented usage bar, per-category cleanup, `allSafe` double-confirm, and size limits.
 */
export function CachePane({
  updateSetting,
  resetGroup,
  savingKey,
}: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const settingsMap = useAppStore((s) => s.settingsMap);
  const t = dictionaries[locale];
  const ct = t.settingsPanes.cache;
  const pushToast = useToastStore((s) => s.push);
  const qc = useQueryClient();

  const { data: stats, isPending, isFetching, refetch } = useCacheStats();

  const [busyCategory, setBusyCategory] = useState<CacheCategory | null>(null);
  const [confirmTarget, setConfirmTarget] = useState<CacheCategory | null>(
    null,
  );

  const imageMaxMb = String(
    settingsMap["cache.imageMaxSizeMb"]?.value ?? 1024,
  );
  const videoMaxMb = String(
    settingsMap["cache.videoCacheMaxSizeMb"]?.value ?? 2048,
  );
  const autoCleanExpired = Boolean(
    settingsMap["cache.autoCleanExpired"]?.value ?? true,
  );

  const totalBi = parseBigIntSafe(stats?.totalBytes);
  const totalFormatted = formatBytes(stats?.totalBytes) || "0 B";

  const categoryLabel = (cat: Exclude<CacheCategory, "allSafe">): string => {
    return ct.categories[cat] ?? cat;
  };

  const executeClear = async (category: CacheCategory) => {
    setBusyCategory(category);
    try {
      const res = await cacheClearCategory(category);
      await qc.invalidateQueries({ queryKey: qk.cacheStats() });
      pushToast({
        message: fmt(ct.clearedToast, {
          size: formatBytes(res.freedBytes) || "0 B",
        }),
        tone: "success",
      });
      setConfirmTarget(null);
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusyCategory(null);
    }
  };

  const segments = (stats?.categories ?? []).map((c, idx) => {
    const bi = parseBigIntSafe(c.sizeBytes);
    const pct = totalBi > 0n ? Number((bi * 1000n) / totalBi) / 10 : 0;
    const toneCls =
      idx % 4 === 0
        ? "bg-accent"
        : idx % 4 === 1
          ? "bg-success"
          : idx % 4 === 2
            ? "bg-warning"
            : "bg-fg-subtle";
    return { ...c, pct, toneCls };
  });

  return (
    <div data-testid="settings-pane-cache" className="space-y-6">
      {/* Total Storage Summary */}
      <SettingsCard padded>
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-3">
            <div className="flex h-10 w-10 items-center justify-center rounded-card bg-accent-soft text-accent">
              <HardDriveIcon size={18} />
            </div>
            <div>
              <div className="text-[12px] text-fg-muted">{ct.totalUsed}</div>
              <div className="text-[20px] font-bold leading-[28px] text-fg tabular-nums">
                {isPending && !stats ? "…" : totalFormatted}
              </div>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <IconButton
              size="sm"
              variant="surface"
              label={t.common.refresh}
              onClick={() => void refetch()}
            >
              <RefreshIcon
                size={14}
                className={isFetching ? "animate-spin text-accent" : ""}
              />
            </IconButton>
            <Button
              variant="danger"
              size="sm"
              leftIcon={<TrashIcon size={14} />}
              disabled={busyCategory !== null}
              onClick={() => setConfirmTarget("allSafe")}
            >
              {ct.clearAllSafe}
            </Button>
          </div>
        </div>

        {/* Segmented Capacity Bar */}
        <div className="flex h-2.5 w-full overflow-hidden rounded-full bg-group">
          {segments.map((seg) =>
            seg.pct > 0 ? (
              <div
                key={seg.category}
                title={`${categoryLabel(seg.category)}: ${formatBytes(seg.sizeBytes) || "0 B"}`}
                className={`h-full ${seg.toneCls}`}
                style={{ width: `${Math.max(seg.pct, 1.5)}%` }}
              />
            ) : null,
          )}
        </div>

        {stats?.dataDirDisplay && (
          <div className="flex items-center justify-between gap-2 text-[12px] text-fg-muted">
            <span>{ct.dataDir}</span>
            <code className="font-mono-code truncate text-fg">
              {stats.dataDirDisplay}
            </code>
          </div>
        )}
        {stats?.freeDiskBytes != null && (
          <div className="text-[12px] text-fg-muted tabular-nums">
            {fmt(ct.diskFree, { free: formatBytes(stats.freeDiskBytes) || "0 B" })}
          </div>
        )}
      </SettingsCard>

      {/* Auto-clean & Quotas */}
      <SettingsCard>
        <SettingsRow
          title={ct.autoCleanExpired}
          description={ct.autoCleanExpiredDesc}
          control={
            <Switch
              checked={autoCleanExpired}
              loading={savingKey === "cache.autoCleanExpired"}
              onChange={(v) => void updateSetting("cache.autoCleanExpired", v)}
            />
          }
        />
        <SettingsRow
          title={`${ct.categories.images} · ${ct.maxSizeLabel}`}
          control={
            <Select
              size="sm"
              value={imageMaxMb}
              disabled={savingKey === "cache.imageMaxSizeMb"}
              options={IMAGE_MAX_OPTIONS.map((mb) => ({
                value: mb,
                label:
                  Number(mb) >= 1024 ? `${Number(mb) / 1024} GB` : `${mb} MB`,
              }))}
              onChange={(v) =>
                void updateSetting("cache.imageMaxSizeMb", Number(v))
              }
            />
          }
        />
        <SettingsRow
          title={`${ct.categories.videoCache} · ${ct.maxSizeLabel}`}
          control={
            <Select
              size="sm"
              value={videoMaxMb}
              disabled={savingKey === "cache.videoCacheMaxSizeMb"}
              options={VIDEO_MAX_OPTIONS.map((mb) => ({
                value: mb,
                label:
                  Number(mb) >= 1024 ? `${Number(mb) / 1024} GB` : `${mb} MB`,
              }))}
              onChange={(v) =>
                void updateSetting("cache.videoCacheMaxSizeMb", Number(v))
              }
            />
          }
        />
      </SettingsCard>

      {/* Per-Category Storage Breakdown */}
      <SettingsCard>
        {isPending && !stats ? (
          <div className="space-y-2 p-4">
            <Skeleton className="h-10 w-full" />
            <Skeleton className="h-10 w-full" />
            <Skeleton className="h-10 w-full" />
          </div>
        ) : (
          (stats?.categories ?? []).map((cat) => {
            const sizeStr = formatBytes(cat.sizeBytes) || "0 B";
            const isProtected = !cat.safeToAutoClear;
            return (
              <SettingsRow
                key={cat.category}
                title={
                  <div className="flex items-center gap-2">
                    <span>{categoryLabel(cat.category)}</span>
                    {!cat.safeToAutoClear && (
                      <SpecBadge tone="warning">
                        {locale === "zh-Hans" ? "谨慎" : "Manual"}
                      </SpecBadge>
                    )}
                  </div>
                }
                description={
                  <span className="tabular-nums">
                    {sizeStr} · {cat.itemCount}{" "}
                    {locale === "zh-Hans" ? "项" : "items"}
                  </span>
                }
                control={
                  <Button
                    variant={isProtected ? "danger" : "secondary"}
                    size="sm"
                    loading={busyCategory === cat.category}
                    disabled={busyCategory !== null}
                    onClick={() => {
                      if (isProtected) {
                        setConfirmTarget(cat.category);
                      } else {
                        void executeClear(cat.category);
                      }
                    }}
                  >
                    {ct.clearBtn}
                  </Button>
                }
              />
            );
          })
        )}
      </SettingsCard>

      <InlineBanner tone="info">{ct.protectedNote}</InlineBanner>

      <SettingsResetFooter group="cache" onReset={resetGroup} />

      {/* Confirmation Dialog for allSafe or protected categories */}
      <Dialog
        open={Boolean(confirmTarget)}
        onClose={() => setConfirmTarget(null)}
        busy={busyCategory !== null}
        width={420}
        title={
          confirmTarget === "allSafe"
            ? ct.clearAllSafeTitle
            : ct.clearProtectedTitle
        }
        footer={
          <>
            <div />
            <div className="flex items-center gap-2">
              <Button
                variant="ghost"
                size="sm"
                onClick={() => setConfirmTarget(null)}
              >
                {t.common.cancel}
              </Button>
              <Button
                variant="danger"
                size="sm"
                loading={busyCategory !== null}
                onClick={() => {
                  if (confirmTarget) void executeClear(confirmTarget);
                }}
              >
                {ct.clearBtn}
              </Button>
            </div>
          </>
        }
      >
        <p className="text-[14px] leading-[22px] text-fg-muted">
          {confirmTarget === "allSafe"
            ? ct.clearAllSafeDesc
            : ct.clearProtectedDesc}
        </p>
      </Dialog>
    </div>
  );
}
