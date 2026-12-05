import { useRef, useState } from "react";
import { playerUpdatePreference, playerUpdatePreferences } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import type { SettingRecord } from "@/types/phase1";
import type { PlayerPreferenceRequest, PlayerWritableSettingKey, VideoEnhancement } from "@/types/player";

type Values = Partial<Record<PlayerWritableSettingKey, unknown>>;
const MAX_PREFERENCE_BATCH = 16;
export function usePlayerPreferences(settings: Record<string, SettingRecord>, session: string, describe: (error: unknown) => string, activeEnhancement: VideoEnhancement) {
  const [overrides, setOverrides] = useState<{ session: string; values: Values }>({ session, values: {} });
  const [feedback, setFeedback] = useState({ session, error: "", saved: false });
  const [saving, setSaving] = useState(false);
  const locked = useRef(false);
  const values = overrides.session === session ? overrides.values : {};
  const preference = <T,>(key: PlayerWritableSettingKey, fallback: T): T =>
    (Object.hasOwn(values, key) ? values[key] : settings[key]?.value ?? fallback) as T;
  const change = (key: PlayerWritableSettingKey, value: unknown) => {
    setFeedback({ session, error: "", saved: false });
    setOverrides((previous) => ({ session, values: { ...(previous.session === session ? previous.values : {}), [key]: value } }));
  };
  const dirty = (Object.entries(values) as [PlayerWritableSettingKey, unknown][]).filter(([key, value]) =>
    (key !== "video.enhancement" || value === activeEnhancement) && JSON.stringify(value) !== JSON.stringify(settings[key]?.value));
  const save = async () => {
    if (locked.current || !dirty.length) return;
    locked.current = true;
    setSaving(true);
    const items: PlayerPreferenceRequest[] = dirty.map(([key, value]) => ({ key, value, expectedRev: settings[key]?.rev ?? 0 }));
    try {
      const apply = useAppStore.getState().applySettingEvent;
      for (let start = 0; start < items.length; start += MAX_PREFERENCE_BATCH) {
        const batch = items.slice(start, start + MAX_PREFERENCE_BATCH);
        const records = items.length === 1 ? [await playerUpdatePreference(batch[0])] : await playerUpdatePreferences(batch);
        records.forEach((record) => apply(record.key, record.value, record.rev));
        setOverrides((previous) => {
          if (previous.session !== session) return previous;
          const values = { ...previous.values };
          for (const { key, value } of batch) if (JSON.stringify(values[key]) === JSON.stringify(value)) delete values[key];
          return { session, values };
        });
      }
      setFeedback({ session, error: "", saved: true });
    } catch (error) {
      setFeedback({ session, error: describe(error), saved: false });
    } finally {
      locked.current = false;
      setSaving(false);
    }
  };
  return {
    preference, change, values, dirty: dirty.length > 0, save, saving,
    error: feedback.session === session ? feedback.error : "",
    saved: feedback.session === session && feedback.saved,
    clear: () => { setOverrides({ session, values: {} }); setFeedback({ session, error: "", saved: false }); },
  };
}
