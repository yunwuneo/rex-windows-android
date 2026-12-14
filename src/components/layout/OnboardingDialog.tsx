import { useState } from "react";
import { Dialog } from "@/components/ui/Dialog";
import { Button } from "@/components/ui/Primitives";
import { dictionaries } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { settingsGetAll, settingsSet } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useToastStore } from "@/stores/toastStore";

export function OnboardingDialog() {
  const locale = useAppStore((s) => s.locale);
  const zh = locale === "zh-Hans";
  const t = dictionaries[locale];
  const ob = t.settingsPanes.onboarding;
  const [step, setStep] = useState(0);
  const [saving, setSaving] = useState(false);
  const steps = [
    [ob.step1Title, ob.step1Desc],
    [ob.step2Title, ob.step2Desc],
    [ob.step3Title, ob.step3Desc],
    [ob.step4Title, ob.step4Desc],
  ];
  const isLast = step === steps.length - 1;

  const complete = async () => {
    if (saving) return;
    setSaving(true);
    const store = useAppStore.getState();
    try {
      const record = await settingsSet({
        key: "onboarding.completed",
        value: true,
        expectedRev: store.settingsMap["onboarding.completed"]?.rev,
      });
      store.applySettingEvent(record.key, record.value, record.rev);
    } catch (error) {
      const parsed = parseAppError(error);
      if (parsed.code === "storage.conflict") {
        const records = await settingsGetAll().catch(() => undefined);
        if (records) store.hydrateSettings(records);
      }
      useToastStore.getState().push({
        message: getLocalizedErrorMessage(parsed, locale),
        tone: "danger",
      });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog
      open
      title={zh ? "欢迎使用 Rex for Windows" : "Welcome to Rex for Windows"}
      busy={saving}
      onClose={() => void complete()}
      footer={
        <>
          <Button variant="ghost" disabled={saving} onClick={() => void complete()}>
            {zh ? "跳过引导" : "Skip tour"}
          </Button>
          {step > 0 && (
            <Button variant="secondary" disabled={saving} onClick={() => setStep(step - 1)}>
              {t.common.back}
            </Button>
          )}
          <Button
            variant="primary"
            loading={saving}
            onClick={() => isLast ? void complete() : setStep(step + 1)}
          >
            {isLast ? (zh ? "完成" : "Finish") : (zh ? "下一步" : "Next")}
          </Button>
        </>
      }
    >
      <div className="space-y-3">
        <progress className="w-full accent-current text-accent" max={steps.length} value={step + 1}
          aria-label={zh ? "引导进度" : "Tour progress"} />
        <h3 className="text-[20px] font-semibold">{steps[step][0]}</h3>
        <p className="text-[14px] leading-[22px] text-fg-muted">{steps[step][1]}</p>
        <div className="rounded-control border border-line bg-surface px-3 py-2 text-[12px] leading-[18px] text-fg-muted">
          <span className="font-semibold text-fg">{ob.disclaimerTitle}: </span>
          <span>{ob.disclaimerText}</span>
        </div>
      </div>
    </Dialog>
  );
}
