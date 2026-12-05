import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { InlineBanner } from "@/components/ui/Primitives";
import { Select } from "@/components/ui/Select";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import type { Dictionary, Locale } from "@/i18n";
import type { SettingRecord } from "@/types/phase1";
import type { PlayerSessionContextDto, PlayerSnapshot, PlayerWritableSettingKey } from "@/types/player";

export interface PanelProps {
  t: Dictionary["player"];
  locale: Locale;
  snapshot: PlayerSnapshot;
  context: PlayerSessionContextDto | null;
  settings: Record<string, SettingRecord>;
  preference: <T>(key: PlayerWritableSettingKey, fallback: T) => T;
  change: (key: PlayerWritableSettingKey, value: unknown) => void;
  acceptSnapshot: (snapshot: PlayerSnapshot) => void;
  notify: (text: string) => void;
}

export function usePanelRequest(locale: Locale) {
  const active = useRef(true);
  const pending = useRef(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => { active.current = true; return () => { active.current = false; }; }, []);
  const run = async <T,>(request: () => Promise<T>, accept?: (value: T) => void) => {
    if (pending.current) return false;
    pending.current = true;
    setBusy(true);
    setError("");
    try {
      const value = await request();
      if (active.current) accept?.(value);
      return true;
    } catch (error) {
      const parsed = parseAppError(error);
      if (active.current && parsed.code !== "player.dialogCancelled" && parsed.code !== "player.staleGeneration") setError(getLocalizedErrorMessage(parsed, locale));
      return false;
    } finally {
      pending.current = false;
      if (active.current) setBusy(false);
    }
  };
  return { run, busy, error, clearError: () => setError("") };
}
export function Section({ title, children, scope }: { title: string; children: ReactNode; scope?: string }) {
  return <section className="player-panel-section">
    <header><h3>{title}</h3>{scope && <span className="player-badge">{scope}</span>}</header>
    {children}
  </section>;
}
export function PanelError({ error }: {error: string}) {
  return error ? <InlineBanner tone="warning">{error}</InlineBanner> : null;
}
export function RangeField({ label, value, min, max, step, onChange, display }: {
  label: string; value: number; min: number; max: number; step: number; onChange: (value: number) => void; display?: string;
}) {
  return <label className="player-range-field"><span>{label}</span><output>{display ?? value}</output>
    <input aria-label={label} type="range" min={min} max={max} step={step} value={value} onChange={(event) => onChange(event.currentTarget.valueAsNumber)} />
  </label>;
}
export function Choice<T extends string>({ label, value, options, onChange, disabled, reason }: {
  label: string; value: T; options: readonly (readonly [T, string, boolean?])[]; onChange: (v: T) => void; disabled?: boolean; reason?: string;
}) {
  const id = useId();
  return <div className="player-choice"><span>{label}</span>
    <Select size="sm" ariaLabel={label} ariaDescribedBy={reason ? `${id}-reason` : undefined}
      value={value} disabled={disabled} onChange={onChange} className="player-choice-trigger"
      options={options.map(([value, label, disabled]) => ({ value, label, disabled }))} />
    {reason && <small id={`${id}-reason`} className="text-[var(--warning)]">{reason}</small>}
  </div>;
}
export function DelayField({ label, reset, value, step, limit, onChange }: {
  label: string; reset: string; value: number; step: number; limit: number; onChange: (value: number) => void;
}) {
  const precision = step === 0.05 ? 2 : 1;
  const [local, setLocal] = useState(value);
  const localRef = useRef(value);
  const currentChange = useRef(onChange);
  currentChange.current = onChange;
  const repeat = useRef<number | undefined>(undefined);
  const lastEdit = useRef(0);
  useEffect(() => {
    if (repeat.current === undefined && (value === localRef.current || Date.now() - lastEdit.current > 350)) {
      localRef.current = value;
      setLocal(value);
    }
  }, [value]);
  const stop = () => { window.clearTimeout(repeat.current); repeat.current = undefined; };
  useEffect(() => {
    window.addEventListener("blur", stop);
    return () => { stop(); window.removeEventListener("blur", stop); };
  }, []);
  const update = (next: number) => {
    const clamped = Number(Math.min(limit, Math.max(-limit, next)).toFixed(precision));
    lastEdit.current = Date.now();
    localRef.current = clamped;
    setLocal(clamped);
    currentChange.current(clamped);
  };
  const bump = (sign: number) => {
    const delta = sign * step;
    const title = `${sign > 0 ? "+" : "−"}${step}s`;
    return <button aria-label={title} onClick={(event) => { if (event.detail === 0) update(localRef.current + delta); }}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.currentTarget.setPointerCapture?.(event.pointerId);
        update(localRef.current + delta);
        const next = () => { update(localRef.current + delta); repeat.current = window.setTimeout(next, 100); };
        repeat.current = window.setTimeout(next, 350);
      }} onLostPointerCapture={stop} onPointerUp={stop} onPointerCancel={stop}>{title}</button>;
  };
  return <div className="player-delay">
    <header><span>{label}</span><output>{local > 0 ? "+" : ""}{local.toFixed(precision)}s</output>
      <button disabled={!local} onClick={() => update(0)}>{reset}</button></header>
    <div className="player-panel-actions">{bump(-1)}
      <input type="range" aria-label={label} min={-limit} max={limit} step={step} value={Math.max(-limit, Math.min(limit, local))}
        onChange={(event) => update(event.currentTarget.valueAsNumber)} />
      {bump(1)}</div>
  </div>;
}
