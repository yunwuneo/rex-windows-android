import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import {
  SettingsCard,
  SettingsResetFooter,
  SettingsRow,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import {
  Button,
  InlineBanner,
  SpecBadge,
  TextField,
} from "@/components/ui/Primitives";
import { SegmentedControl } from "@/components/ui/SegmentedControl";
import { Select } from "@/components/ui/Select";
import { useServiceConfig } from "@/data/hooks";
import { qk } from "@/data/keys";
import { dictionaries } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { serviceConfigTest, serviceConfigUpsert } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useToastStore } from "@/stores/toastStore";
import type {
  AsrModel,
  SubtitleDisplayMode,
  TranslateMode,
} from "@/types/phase4";

const ASR_MODELS: AsrModel[] = [
  "none",
  "whisper-tiny",
  "whisper-base",
  "whisper-small",
  "whisper-medium",
  "whisper-large-v3-turbo",
];

const SRC_LANGS = [
  { value: "auto", label: "Auto" },
  { value: "en", label: "English (en)" },
  { value: "ja", label: "日本語 (ja)" },
  { value: "ko", label: "한국어 (ko)" },
  { value: "zh-CN", label: "简体中文 (zh-CN)" },
];

const TARGET_LANGS = [
  { value: "zh-CN", label: "简体中文 (zh-CN)" },
  { value: "zh-TW", label: "繁體中文 (zh-TW)" },
  { value: "en", label: "English (en)" },
  { value: "ja", label: "日本語 (ja)" },
];

/**
 * Pane 8: AI Subtitles (Spec §9.2 & P4-B2).
 * ASR model/languages, translation & display mode, provider endpoint/model + SecretStore API key
 * via `service_configs('ai_subtitles')`, connectivity test, and bilingual rules textarea.
 */
export function AiSubtitlesPane({
  updateSetting,
  resetGroup,
  savingKey,
}: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const settingsMap = useAppStore((s) => s.settingsMap);
  const t = dictionaries[locale];
  const ai = t.settingsPanes.aiSubtitles;
  const common = t.settingsPanes.common;
  const pushToast = useToastStore((s) => s.push);
  const qc = useQueryClient();

  const { data: svc } = useServiceConfig("ai_subtitles");

  const asrModel = (settingsMap["aiSubtitle.asrModel"]?.value ??
    "none") as AsrModel;
  const sourceLang = String(
    settingsMap["aiSubtitle.sourceLang"]?.value ?? "auto",
  );
  const targetLang = String(
    settingsMap["aiSubtitle.targetLang"]?.value ?? "zh-CN",
  );
  const translateMode = (settingsMap["aiSubtitle.translateMode"]?.value ??
    "off") as TranslateMode;
  const displayMode = (settingsMap["aiSubtitle.displayMode"]?.value ??
    "orig_plus_trans") as SubtitleDisplayMode;
  const persistedRules = String(
    settingsMap["aiSubtitle.bilingualRules"]?.value ?? "",
  );

  const [endpointUrl, setEndpointUrl] = useState("");
  const [modelName, setModelName] = useState("");
  const [apiKeyInput, setApiKeyInput] = useState("");
  const [rulesDraft, setRulesDraft] = useState(persistedRules);
  const [savingSvc, setSavingSvc] = useState(false);
  const [testingSvc, setTestingSvc] = useState(false);

  useEffect(() => {
    setRulesDraft(persistedRules);
  }, [persistedRules]);

  useEffect(() => {
    if (!svc) return;
    setEndpointUrl(String(svc.config.baseUrl ?? ""));
    setModelName(String(svc.config.model ?? ""));
  }, [svc]);

  const handleSaveProvider = async (clearKey = false) => {
    setSavingSvc(true);
    try {
      const action = clearKey
        ? "clear"
        : apiKeyInput.trim()
          ? "set"
          : "keep";
      await serviceConfigUpsert({
        serviceId: "ai_subtitles",
        serviceKind: "ai_subtitles",
        config: {
          provider: svc?.config.provider,
          enabled: svc?.config.enabled,
          baseUrl: endpointUrl.trim(),
          model: modelName.trim(),
        },
        secretAction: action,
        secretValue: action === "set" ? apiKeyInput.trim() : undefined,
        expectedRev: svc?.rev,
      });
      setApiKeyInput("");
      await qc.invalidateQueries({
        queryKey: qk.serviceConfig("ai_subtitles"),
      });
      pushToast({ message: common.savedToast, tone: "success" });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setSavingSvc(false);
    }
  };

  const handleTest = async () => {
    setTestingSvc(true);
    try {
      const res = await serviceConfigTest("ai_subtitles");
      pushToast({
        message: res.ok
          ? `${common.testSuccess}${res.latencyMs ? ` (${res.latencyMs} ms)` : ""}`
          : res.message || common.testFailed,
        tone: res.ok ? "success" : "danger",
      });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setTestingSvc(false);
    }
  };

  return (
    <div data-testid="settings-pane-ai-subtitles" className="space-y-6">
      <InlineBanner tone="info">{common.phase5Note}</InlineBanner>

      {/* ASR Card */}
      <SettingsCard title={ai.asrCard}>
        <SettingsRow
          title={ai.asrModel}
          control={
            <Select<AsrModel>
              size="sm"
              value={asrModel}
              options={ASR_MODELS.map((m) => ({
                value: m,
                label: m === "none" ? ai.asrNone : m,
              }))}
              onChange={(v) => void updateSetting("aiSubtitle.asrModel", v)}
            />
          }
        />
        <SettingsRow
          title={ai.sourceLang}
          control={
            <Select
              size="sm"
              value={sourceLang}
              options={SRC_LANGS}
              onChange={(v) => void updateSetting("aiSubtitle.sourceLang", v)}
            />
          }
        />
        <SettingsRow
          title={ai.targetLang}
          control={
            <Select
              size="sm"
              value={targetLang}
              options={TARGET_LANGS}
              onChange={(v) => void updateSetting("aiSubtitle.targetLang", v)}
            />
          }
        />
      </SettingsCard>

      {/* Translation Provider Card */}
      <SettingsCard
        title={ai.providerCard}
        headerAction={
          svc?.hasSecret ? (
            <SpecBadge tone="success">
              {svc.maskedHint ?? common.secretSaved}
            </SpecBadge>
          ) : undefined
        }
      >
        <SettingsRow
          title={ai.translateMode}
          control={
            <SegmentedControl<TranslateMode>
              size="sm"
              value={translateMode}
              options={[
                { value: "off", label: ai.modeOff },
                { value: "system", label: ai.modeSystem },
                { value: "ai", label: ai.modeAi },
              ]}
              onChange={(v) =>
                void updateSetting("aiSubtitle.translateMode", v)
              }
            />
          }
        />
        <SettingsRow
          title={ai.displayMode}
          control={
            <SegmentedControl<SubtitleDisplayMode>
              size="sm"
              value={displayMode}
              options={[
                { value: "translated_only", label: ai.displayTransOnly },
                { value: "orig_plus_trans", label: ai.displayOrigPlusTrans },
                { value: "trans_plus_orig", label: ai.displayTransPlusOrig },
              ]}
              onChange={(v) => void updateSetting("aiSubtitle.displayMode", v)}
            />
          }
        />
        <div className="space-y-3 px-4 py-4">
          <TextField
            type="url"
            label={ai.endpointUrl}
            value={endpointUrl}
            onChange={(e) => setEndpointUrl(e.target.value)}
            placeholder="https://api.openai.com/v1/chat/completions"
          />
          <TextField
            label={ai.modelName}
            value={modelName}
            onChange={(e) => setModelName(e.target.value)}
            placeholder="gpt-4o-mini"
          />
          <TextField
            type="password"
            label={ai.apiKey}
            value={apiKeyInput}
            onChange={(e) => setApiKeyInput(e.target.value)}
            placeholder={
              svc?.hasSecret
                ? svc.maskedHint || common.secretSaved
                : common.secretPlaceholder
            }
          />
          <div className="flex flex-wrap items-center gap-2 pt-1">
            <Button
              variant="primary"
              size="sm"
              loading={savingSvc}
              onClick={() => void handleSaveProvider(false)}
            >
              {t.common.save}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              loading={testingSvc}
              disabled={!svc?.hasSecret}
              onClick={() => void handleTest()}
            >
              {common.testConnection}
            </Button>
            {svc?.hasSecret && (
              <Button
                variant="ghost"
                size="sm"
                disabled={savingSvc}
                onClick={() => void handleSaveProvider(true)}
              >
                {common.secretClear}
              </Button>
            )}
          </div>
        </div>
      </SettingsCard>

      {/* Bilingual Rules Card */}
      <SettingsCard title={ai.rulesCard} padded>
        <div className="space-y-2">
          <div className="flex items-center justify-between text-[14px] font-medium text-fg">
            <span>{ai.bilingualRules}</span>
            <span className="text-[12px] text-fg-subtle tabular-nums">
              {rulesDraft.length} / 2000
            </span>
          </div>
          <textarea
            rows={4}
            maxLength={2000}
            value={rulesDraft}
            onChange={(e) => setRulesDraft(e.target.value)}
            placeholder={ai.bilingualRulesPlaceholder}
            className="w-full rounded-control border border-line bg-surface p-3 text-[14px] text-fg placeholder:text-fg-subtle focus:border-accent focus:outline-none"
          />
          <div className="flex items-center justify-between">
            <span className="text-[12px] text-fg-subtle tabular-nums">
              {ai.usageLabel}: 0
            </span>
            <Button
              variant="secondary"
              size="sm"
              loading={savingKey === "aiSubtitle.bilingualRules"}
              disabled={rulesDraft === persistedRules}
              onClick={() =>
                void updateSetting("aiSubtitle.bilingualRules", rulesDraft)
              }
            >
              {t.common.save}
            </Button>
          </div>
        </div>
      </SettingsCard>

      <SettingsResetFooter group="ai-subtitles" onReset={resetGroup} />
    </div>
  );
}
