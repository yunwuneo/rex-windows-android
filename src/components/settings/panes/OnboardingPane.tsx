import { useState } from "react";
import {
  FolderKanbanIcon,
  LayoutGridIcon,
  PlayIcon,
  PuzzleIcon,
  SparkleIcon,
} from "@/design-system/icons";
import {
  SettingsCard,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import { Button } from "@/components/ui/Primitives";
import { dictionaries } from "@/i18n";
import { focusMainWindow } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";

/**
 * Pane 17: Onboarding Highlights (Spec §9.2).
 * 4-step feature overview + "Re-enter Onboarding" button resetting `onboarding.completed`
 * and focusing the main window without clearing user data.
 */
export function OnboardingPane({ updateSetting }: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const ob = t.settingsPanes.onboarding;
  const [busy, setBusy] = useState(false);

  const steps = [
    {
      num: "01",
      icon: <FolderKanbanIcon size={18} className="text-accent" />,
      title: ob.step1Title,
      desc: ob.step1Desc,
    },
    {
      num: "02",
      icon: <LayoutGridIcon size={18} className="text-accent" />,
      title: ob.step2Title,
      desc: ob.step2Desc,
    },
    {
      num: "03",
      icon: <PuzzleIcon size={18} className="text-accent" />,
      title: ob.step3Title,
      desc: ob.step3Desc,
    },
    {
      num: "04",
      icon: <PlayIcon size={18} className="text-accent" />,
      title: ob.step4Title,
      desc: ob.step4Desc,
    },
  ];

  const handleReenter = async () => {
    setBusy(true);
    try {
      await updateSetting("onboarding.completed", false);
      await focusMainWindow();
    } finally {
      setBusy(false);
    }
  };

  return (
    <div data-testid="settings-pane-onboarding" className="space-y-6">
      <SettingsCard title={ob.highlightsTitle}>
        {steps.map((step) => (
          <div
            key={step.num}
            className="flex items-start gap-3.5 px-4 py-3.5"
          >
            <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-control bg-accent-soft">
              {step.icon}
            </div>
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2">
                <span className="text-[12px] font-semibold text-accent tabular-nums">
                  {step.num}
                </span>
                <span className="text-[14px] font-semibold text-fg">
                  {step.title}
                </span>
              </div>
              <p className="mt-0.5 text-[12px] leading-[18px] text-fg-muted">
                {step.desc}
              </p>
            </div>
          </div>
        ))}
      </SettingsCard>

      <SettingsCard title={ob.disclaimerTitle} padded>
        <p className="text-[14px] leading-[22px] text-fg-muted">
          {ob.disclaimerText}
        </p>
      </SettingsCard>

      <div>
        <Button
          variant="primary"
          size="md"
          loading={busy}
          leftIcon={<SparkleIcon size={16} />}
          onClick={() => void handleReenter()}
        >
          {ob.reenterBtn}
        </Button>
      </div>
    </div>
  );
}
