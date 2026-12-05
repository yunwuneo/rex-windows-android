import { useState, type ReactNode } from "react";
import { RotateCcwIcon } from "@/design-system/icons";
import { Dialog } from "@/components/ui/Dialog";
import { Button } from "@/components/ui/Primitives";
import { dictionaries } from "@/i18n";
import { useAppStore } from "@/stores/appStore";
import type { AllowedSettingKey } from "@/types/phase1";
import type { SettingsPaneId, SettingsResetGroup } from "@/types/phase4";

/** Shared props passed by SettingsWindow to every settings pane. */
export interface SettingsPaneProps {
  updateSetting: (key: AllowedSettingKey, value: unknown) => Promise<void>;
  updateSettingsBatch: (
    items: Array<{ key: AllowedSettingKey; value: unknown }>,
  ) => Promise<void>;
  resetGroup: (group: SettingsResetGroup) => Promise<boolean>;
  navigatePane: (pane: SettingsPaneId) => void;
  savingKey: string | null;
}

/** Standard settings group card container (solid --surface, divide-y divide-line). */
export function SettingsCard({
  title,
  description,
  headerAction,
  children,
  className = "",
  padded = false,
}: {
  title?: string;
  description?: string;
  headerAction?: ReactNode;
  children: ReactNode;
  className?: string;
  padded?: boolean;
}) {
  return (
    <section className={`space-y-2.5 ${className}`}>
      {(title || description || headerAction) && (
        <div className="flex items-end justify-between gap-3">
          <div className="min-w-0">
            {title && (
              <h2 className="text-[16px] font-semibold leading-[22px] text-fg">
                {title}
              </h2>
            )}
            {description && (
              <p className="mt-0.5 text-[12px] leading-[16px] text-fg-muted">
                {description}
              </p>
            )}
          </div>
          {headerAction && <div className="shrink-0">{headerAction}</div>}
        </div>
      )}
      <div
        className={`rex-card ${
          padded ? "p-4 space-y-4" : "divide-y divide-line"
        }`}
      >
        {children}
      </div>
    </section>
  );
}

/** Standard 54px+ settings row per Spec §9.1. */
export function SettingsRow({
  title,
  description,
  control,
  className = "",
}: {
  title: ReactNode;
  description?: ReactNode;
  control: ReactNode;
  className?: string;
}) {
  return (
    <div
      className={`flex min-h-[54px] flex-wrap items-center justify-between gap-4 px-4 py-3.5 ${className}`}
    >
      <div className="min-w-0 flex-1">
        <div className="text-[14px] font-medium leading-[20px] text-fg">
          {title}
        </div>
        {description && (
          <div className="mt-0.5 text-[12px] leading-[16px] text-fg-muted">
            {description}
          </div>
        )}
      </div>
      <div className="shrink-0">{control}</div>
    </div>
  );
}

/** Standardized "Reset this group to defaults" footer button with confirmation dialog. */
export function SettingsResetFooter({
  group,
  onReset,
}: {
  group: SettingsResetGroup;
  onReset: (group: SettingsResetGroup) => Promise<boolean>;
}) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [busy, setBusy] = useState(false);

  const handleConfirm = async () => {
    setBusy(true);
    try {
      if (await onReset(group)) setConfirmOpen(false);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex justify-end pt-2">
      <Button
        variant="ghost"
        size="sm"
        leftIcon={<RotateCcwIcon size={14} />}
        onClick={() => setConfirmOpen(true)}
      >
        {t.settingsPanes.common.resetGroup}
      </Button>

      <Dialog
        open={confirmOpen}
        onClose={() => setConfirmOpen(false)}
        busy={busy}
        width={420}
        title={t.settingsPanes.common.resetGroup}
        footer={
          <>
            <div />
            <div className="flex items-center gap-2">
              <Button
                variant="ghost"
                size="sm"
                onClick={() => setConfirmOpen(false)}
              >
                {t.common.cancel}
              </Button>
              <Button
                variant="danger"
                size="sm"
                loading={busy}
                onClick={() => void handleConfirm()}
              >
                {t.settingsPanes.common.resetGroup}
              </Button>
            </div>
          </>
        }
      >
        <p className="text-[14px] leading-[22px] text-fg-muted">
          {t.settingsPanes.common.resetConfirm}
        </p>
      </Dialog>
    </div>
  );
}
