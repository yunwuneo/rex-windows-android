import { useEffect, useState, type ReactNode } from "react";
import { FastForwardPulseIcon } from "@/design-system/icons";
import { fmt, type Dictionary } from "@/i18n";

export interface PlayerEcho {
  icon: ReactNode;
  text: string;
  progress?: number;
  title?: string;
}
export function PlayerEchoToast({ echo, temporary, t }: { echo: PlayerEcho | null; temporary: number | null; t: Dictionary["player"] }) {
  const [lastTemporary, setLastTemporary] = useState<number | null>(null);
  useEffect(() => {
    if (temporary !== null) { setLastTemporary(temporary); return; }
    if (lastTemporary === null) return;
    const timer = window.setTimeout(() => setLastTemporary(null), 140);
    return () => window.clearTimeout(timer);
  }, [temporary, lastTemporary]);
  const rate = temporary ?? (!echo ? lastTemporary : null);
  if (!echo && rate === null) return null;
  return <div className="player-echo rex-player-glass-soft tabular-nums" role="status" data-testid="player-echo-toast"
    data-leaving={temporary === null && rate !== null} title={echo?.title}>
    {rate !== null ? <><FastForwardPulseIcon className="text-[var(--accent)]" />{fmt(t.echo.tempSpeed, { rate })}</>
      : <>{echo?.icon}{echo?.text}{echo?.progress !== undefined && <span className="player-volume-meter"><i style={{ width: `${echo.progress}%` }} /></span>}</>}
  </div>;
}
