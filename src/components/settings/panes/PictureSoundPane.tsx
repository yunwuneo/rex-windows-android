import { useEffect, useState } from "react";
import {
  SettingsCard,
  SettingsResetFooter,
  SettingsRow,
  type SettingsPaneProps,
} from "@/components/settings/SettingsPaneShell";
import { InlineBanner } from "@/components/ui/Primitives";
import { SegmentedControl } from "@/components/ui/SegmentedControl";
import { Select } from "@/components/ui/Select";
import { Switch } from "@/components/ui/Switch";
import { dictionaries } from "@/i18n";
import { useAppStore } from "@/stores/appStore";
import type {
  AspectMode,
  AudioEngine,
  HdrMode,
  ToneMappingMode,
  VideoEnhancement,
} from "@/types/phase4";

const LANG_OPTIONS = [
  { value: "zh-CN", label: "简体中文 (zh-CN)" },
  { value: "zh-TW", label: "繁體中文 (zh-TW)" },
  { value: "en", label: "English (en)" },
  { value: "ja", label: "日本語 (ja)" },
  { value: "ko", label: "한국어 (ko)" },
];

/**
 * Pane 6: Picture & Sound (Spec §9.2).
 * Covers hwdec, aspect mode, HDR/tonemapping/enhancement + Windows DV banner,
 * audio engine/spatial/preferred languages, subtitle style & danmu preferences.
 */
export function PictureSoundPane({
  updateSetting,
  resetGroup,
  savingKey,
}: SettingsPaneProps) {
  const locale = useAppStore((s) => s.locale);
  const settingsMap = useAppStore((s) => s.settingsMap);
  const t = dictionaries[locale];
  const ps = t.settingsPanes.pictureSound;

  const hwdec = String(settingsMap["player.hwdec"]?.value ?? "auto") as
    | "auto"
    | "d3d11va"
    | "no";
  const aspectMode = (settingsMap["video.aspectMode"]?.value ??
    "fit") as AspectMode;
  const hdrMode = (settingsMap["video.hdrMode"]?.value ?? "auto") as HdrMode;
  const sdrToHdr = Boolean(settingsMap["video.sdrToHdr"]?.value ?? false);
  const dynamicToneMapping = (settingsMap["video.dynamicToneMapping"]?.value ??
    "auto") as ToneMappingMode;
  const enhancement = (settingsMap["video.enhancement"]?.value ??
    "off") as VideoEnhancement;

  const audioEngine = (settingsMap["audio.engine"]?.value ??
    "wasapi") as AudioEngine;
  const spatialAudio = Boolean(
    settingsMap["audio.spatialAudio"]?.value ?? false,
  );
  const preferredAudioLang = String(
    settingsMap["audio.preferredLang"]?.value ?? "zh-CN",
  );
  const preferredSubLang = String(
    settingsMap["subtitle.preferredLang"]?.value ?? "zh-CN",
  );
  const secondarySubLang = String(
    settingsMap["subtitle.secondaryLang"]?.value ?? "",
  );

  const subFontSize = Number(settingsMap["subtitle.fontSize"]?.value ?? 36);
  const subUseEmbedded = Boolean(
    settingsMap["subtitle.useEmbeddedStyle"]?.value ?? true,
  );
  const subHdrPeak = Number(
    settingsMap["subtitle.hdrSubtitlePeakNits"]?.value ?? 203,
  );

  const danmuEnabled = Boolean(settingsMap["danmu.enabled"]?.value ?? true);
  const danmuOpacity = Number(settingsMap["danmu.opacity"]?.value ?? 0.85);
  const [opacityDraft, setOpacityDraft] = useState<number | null>(null);
  useEffect(() => {
    if (opacityDraft === null) return;
    if (opacityDraft === danmuOpacity) {
      setOpacityDraft(null);
      return;
    }
    const timer = window.setTimeout(() => {
      void updateSetting("danmu.opacity", opacityDraft).finally(() => {
        setOpacityDraft((current) => current === opacityDraft ? null : current);
      });
    }, 300);
    return () => window.clearTimeout(timer);
  }, [danmuOpacity, opacityDraft, updateSetting]);
  const opacityPercent = Math.round((opacityDraft ?? danmuOpacity) * 100);
  const danmuMaxLines = Number(settingsMap["danmu.maxLines"]?.value ?? 8);

  return (
    <div data-testid="settings-pane-picture-sound" className="space-y-6">
      {/* Video & Decoding */}
      <SettingsCard title={ps.videoCard}>
        <SettingsRow
          title={t.settings.interfacePreview.hwdecLabel}
          control={
            <SegmentedControl<"auto" | "d3d11va" | "no">
              size="sm"
              value={hwdec}
              options={[
                { value: "auto", label: "auto" },
                { value: "d3d11va", label: "d3d11va" },
                { value: "no", label: "no" },
              ]}
              onChange={(v) => void updateSetting("player.hwdec", v)}
            />
          }
        />
        <SettingsRow
          title={ps.aspectMode}
          control={
            <Select<AspectMode>
              size="sm"
              value={aspectMode}
              options={[
                { value: "fit", label: ps.aspectFit },
                { value: "fill", label: ps.aspectFill },
                { value: "stretch", label: ps.aspectStretch },
                { value: "original", label: ps.aspectOriginal },
              ]}
              onChange={(v) => void updateSetting("video.aspectMode", v)}
            />
          }
        />
      </SettingsCard>

      {/* Color & HDR */}
      <SettingsCard title={ps.hdrCard}>
        <SettingsRow
          title={ps.hdrMode}
          control={
            <Select<HdrMode>
              size="sm"
              value={hdrMode}
              options={[
                { value: "auto", label: ps.hdrAuto },
                { value: "force_hdr", label: ps.hdrForce },
                { value: "sdr_tonemap", label: ps.hdrSdrTonemap },
              ]}
              onChange={(v) => void updateSetting("video.hdrMode", v)}
            />
          }
        />
        <SettingsRow
          title={ps.sdrToHdr}
          control={
            <Switch
              checked={sdrToHdr}
              loading={savingKey === "video.sdrToHdr"}
              onChange={(v) => void updateSetting("video.sdrToHdr", v)}
            />
          }
        />
        <SettingsRow
          title={ps.dynamicToneMapping}
          control={
            <Select<ToneMappingMode>
              size="sm"
              value={dynamicToneMapping}
              options={[
                { value: "auto", label: "Auto" },
                { value: "bt.2446a", label: "BT.2446a" },
                { value: "spline", label: "Spline" },
                { value: "reinhard", label: "Reinhard" },
                { value: "hable", label: "Hable" },
                { value: "clip", label: "Clip" },
              ]}
              onChange={(v) => void updateSetting("video.dynamicToneMapping", v)}
            />
          }
        />
        <SettingsRow
          title={ps.enhancement}
          control={
            <Select<VideoEnhancement>
              size="sm"
              value={enhancement}
              options={[
                { value: "off", label: ps.enhanceOff },
                { value: "cas", label: ps.enhanceCas },
                { value: "anime4k_fast", label: ps.enhanceAnime4kFast },
                { value: "anime4k_hq", label: ps.enhanceAnime4kHq },
              ]}
              onChange={(v) => void updateSetting("video.enhancement", v)}
            />
          }
        />
      </SettingsCard>

      <InlineBanner tone="info">{ps.dvWindowsBanner}</InlineBanner>

      {/* Audio & Preferred Languages */}
      <SettingsCard title={ps.audioCard}>
        <SettingsRow
          title={ps.audioEngine}
          control={
            <Select<AudioEngine>
              size="sm"
              value={audioEngine}
              options={[
                { value: "wasapi", label: ps.engineWasapi },
                { value: "wasapi_exclusive", label: ps.engineWasapiExclusive },
                { value: "auto", label: ps.engineAuto },
              ]}
              onChange={(v) => void updateSetting("audio.engine", v)}
            />
          }
        />
        <SettingsRow
          title={ps.spatialAudio}
          control={
            <Switch
              checked={spatialAudio}
              loading={savingKey === "audio.spatialAudio"}
              onChange={(v) => void updateSetting("audio.spatialAudio", v)}
            />
          }
        />
        <SettingsRow
          title={ps.preferredAudioLang}
          control={
            <Select
              size="sm"
              value={preferredAudioLang}
              options={LANG_OPTIONS}
              onChange={(v) => void updateSetting("audio.preferredLang", v)}
            />
          }
        />
        <SettingsRow
          title={ps.preferredSubLang}
          control={
            <Select
              size="sm"
              value={preferredSubLang}
              options={LANG_OPTIONS}
              onChange={(v) => void updateSetting("subtitle.preferredLang", v)}
            />
          }
        />
        <SettingsRow
          title={ps.secondarySubLang}
          control={
            <Select
              size="sm"
              value={secondarySubLang}
              options={[
                { value: "", label: locale === "zh-Hans" ? "关闭" : "None" },
                ...LANG_OPTIONS,
              ]}
              onChange={(v) =>
                void updateSetting("subtitle.secondaryLang", v || null)
              }
            />
          }
        />
      </SettingsCard>

      {/* Subtitle Style & Danmu */}
      <SettingsCard title={ps.subtitleStyleCard}>
        <SettingsRow
          title={ps.fontSize}
          control={
            <Select
              size="sm"
              value={String(subFontSize)}
              options={["24", "30", "36", "42", "48", "56"].map((sz) => ({
                value: sz,
                label: `${sz} px`,
              }))}
              onChange={(v) =>
                void updateSetting("subtitle.fontSize", Number(v))
              }
            />
          }
        />
        <SettingsRow
          title={ps.useEmbeddedStyle}
          control={
            <Switch
              checked={subUseEmbedded}
              loading={savingKey === "subtitle.useEmbeddedStyle"}
              onChange={(v) =>
                void updateSetting("subtitle.useEmbeddedStyle", v)
              }
            />
          }
        />
        <SettingsRow
          title={ps.hdrSubtitlePeakNits}
          control={
            <Select
              size="sm"
              value={String(subHdrPeak)}
              options={["100", "203", "300", "400", "600", "800"].map((n) => ({
                value: n,
                label: `${n} nits`,
              }))}
              onChange={(v) =>
                void updateSetting("subtitle.hdrSubtitlePeakNits", Number(v))
              }
            />
          }
        />
      </SettingsCard>

      <SettingsCard title={ps.danmuCard}>
        <SettingsRow
          title={ps.danmuEnabled}
          control={
            <Switch
              checked={danmuEnabled}
              loading={savingKey === "danmu.enabled"}
              onChange={(v) => void updateSetting("danmu.enabled", v)}
            />
          }
        />
        <SettingsRow
          title={ps.danmuOpacity}
          control={
            <span className="flex items-center gap-3">
              <input
                type="range"
                min={10}
                max={100}
                step={5}
                value={opacityPercent}
                onChange={(e) => setOpacityDraft(Number(e.target.value) / 100)}
                className="w-28 accent-[var(--accent)]"
              />
              <span className="w-10 text-right text-[14px] text-fg-muted tabular-nums">
                {opacityPercent}%
              </span>
            </span>
          }
        />
        <SettingsRow
          title={ps.danmuMaxLines}
          control={
            <Select
              size="sm"
              value={String(danmuMaxLines)}
              options={["4", "6", "8", "10", "12", "16"].map((l) => ({
                value: l,
                label: l,
              }))}
              onChange={(v) =>
                void updateSetting("danmu.maxLines", Number(v))
              }
            />
          }
        />
      </SettingsCard>

      <SettingsResetFooter group="picture-sound" onReset={resetGroup} />
    </div>
  );
}
