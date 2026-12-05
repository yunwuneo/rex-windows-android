import { useEffect, useRef, type KeyboardEvent, type ReactNode } from "react";
import { CloseIcon } from "@/design-system/icons";
import { type Dictionary } from "@/i18n";

const tabs = ["sources", "episodes", "audio", "subtitles", "danmu", "speedVideo", "infoTuning", "skip"] as const;
export type PlayerDrawerTab = typeof tabs[number];

export function PlayerDrawer({ t, tab, docked, series, onTab, onClose, children, dirty, save, restore, saving, saved, error }: {
  t: Dictionary["player"]; tab: PlayerDrawerTab; docked: boolean; series: boolean;
  onTab: (tab: PlayerDrawerTab) => void; onClose: () => void; children: ReactNode;
  dirty: boolean; save: () => void; restore: () => void; saving: boolean; saved: boolean; error: string;
}) {
  const content = useRef<HTMLDivElement>(null);
  const closeButton = useRef<HTMLButtonElement>(null);
  const focusOnOpen = useRef(false);
  const available = tabs.filter((item) => (item !== "episodes" || series) && (item !== "skip" || tab === "skip"));
  useEffect(() => {
    if (content.current) content.current.scrollTop = 0;
    if (!focusOnOpen.current) closeButton.current?.focus({ preventScroll: true });
    focusOnOpen.current = true;
  }, [tab]);
  const move = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
    const key = event.key;
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(key)) return;
    event.preventDefault();
    event.stopPropagation();
    const next = available[key === "Home" ? 0 : key === "End" ? available.length - 1
      : (index + (key === "ArrowRight" ? 1 : -1) + available.length) % available.length];
    onTab(next);
    document.getElementById(`drawer-tab-${next}`)?.focus();
  };
  const heading = tab === "skip" ? t.skip.editorTitle : tab === "infoTuning" ? t.toolbar.info : t.drawer.tabs[tab];
  return <>
    {!docked && <div aria-hidden="true" className="player-drawer-scrim" onClick={onClose} />}
    <aside role="dialog" aria-labelledby="player-drawer-title" data-testid="player-drawer"
      data-layout={docked ? "side" : "bottom"} className="player-drawer rex-player-glass-panel">
      <div className="player-drawer-handle" aria-hidden="true" />
      <header className="player-drawer-header">
        <h2 id="player-drawer-title">{heading}</h2>
        <span className="player-badge">{t.drawer.scopeSession}</span>
        <button ref={closeButton} className="player-icon" aria-label={t.close} onClick={onClose}><CloseIcon /></button>
      </header>
      <div role="tablist" aria-label={t.controls.morePanels} className="player-drawer-tabs">
        {available.map((item, index) => <button role="tab" key={item} id={`drawer-tab-${item}`} data-testid={`drawer-tab-${item}`}
          aria-selected={item === tab} aria-controls={item === tab ? `drawer-panel-${tab}` : undefined} tabIndex={item === tab ? 0 : -1}
          onClick={() => onTab(item)} onKeyDown={(event) => move(event, index)}>{t.drawer.tabs[item]}</button>)}
      </div>
      <div ref={content} className="player-drawer-content rex-scroll" role="tabpanel" id={`drawer-panel-${tab}`}
        aria-labelledby={`drawer-tab-${tab}`} data-testid={`drawer-panel-${tab}`}>
        {children}
      </div>
      {error && <div role="alert" className="player-drawer-save text-[var(--warning)]">{error}</div>}
      {dirty ? <footer data-testid="drawer-save-default-bar" className="player-drawer-save">
        <small>{t.drawer.sessionDirtyHint}</small>
        <button className="player-button" disabled={saving} onClick={restore}>{t.drawer.restoreDefault}</button>
        <button className="player-button player-primary" disabled={saving} onClick={save}>{t.drawer.saveAsDefault}</button>
      </footer> : saved && <div className="player-drawer-save text-[var(--success)]" role="status">{t.drawer.savedDefaultToast}</div>}
    </aside>
  </>;
}
