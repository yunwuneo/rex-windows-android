import { useRef, type MouseEvent, type ReactNode } from "react";
import { ArrowLeftIcon, CameraCaptureIcon, CloseIcon, DanmuIcon, DanmuOffIcon, EyeIcon, EyeOffIcon, InfoIcon, MoreHorizontalIcon, PinIcon, PinOffIcon, SkipForwardIcon, SubtitlesIcon, SubtitlesOffIcon, ToolbarCustomizeIcon } from "@/design-system/icons";
import { DragHandle } from "@/components/ui/DragHandle";
import { Switch } from "@/components/ui/Switch";
import { fmt, type Dictionary } from "@/i18n";
import type { WindowStatePayload } from "@/types/player";
import type { PlayerDrawerTab } from "./PlayerDrawer";

const toolbarIds = ["subtitles", "danmu", "skip"] as const;
type ToolbarItem = typeof toolbarIds[number];
export const TOOLBAR_STORAGE_KEY = "rex.player.toolbar.v1";
export interface PlayerToolbarConfig {
  order: ToolbarItem[];
  visible: Record<ToolbarItem, boolean>;
}
export const DEFAULT_PLAYER_TOOLBAR: PlayerToolbarConfig = { order: [...toolbarIds], visible: { subtitles: true, danmu: true, skip: true } };
export function parseToolbar(value: string | null): PlayerToolbarConfig {
  try {
    const stored = JSON.parse(value || "null") as Partial<PlayerToolbarConfig> | null;
    const order = new Set(Array.isArray(stored?.order) ? stored.order.filter((id) => toolbarIds.includes(id)) : []);
    toolbarIds.forEach((id) => order.add(id));
    return { order: [...order], visible: {
      subtitles: stored?.visible?.subtitles !== false, danmu: stored?.visible?.danmu !== false, skip: stored?.visible?.skip !== false,
    } };
  } catch { return DEFAULT_PLAYER_TOOLBAR; }
}
export type PlayerPopover = "more" | "toolbar" | "volume";
export function ToolbarButton({ children, label, active, onClick, testId, className = "" }: {
  children: ReactNode; label: string; active?: boolean; onClick: (event: MouseEvent<HTMLButtonElement>) => void; testId?: string; className?: string;
}) {
  return <button className={`player-icon ${className}`} data-testid={testId} aria-label={label} title={label} aria-pressed={active} onClick={onClick}>{children}</button>;
}
export function PlayerTopBar({ t, title, summary, diagnostics, width, state, hud, subtitles, danmu, segment, drawer, toolbar, setToolbar, popover, showPopover, openDrawer, toggleSubtitles, toggleDanmu, onBack, onHud, onTopmost, onCapture, onSettings, onClose, onDebugLoad, captureKey }: {
  t: Dictionary["player"]; title: string; summary: string; diagnostics?: string; width: number;
  state: WindowStatePayload; hud: boolean; subtitles: number; danmu: boolean; segment: boolean;
  drawer: PlayerDrawerTab | null; toolbar: PlayerToolbarConfig; setToolbar: (toolbar: PlayerToolbarConfig) => void;
  popover: PlayerPopover | null; showPopover: (popover: PlayerPopover | null, trigger?: HTMLElement) => void;
  openDrawer: (tab: PlayerDrawerTab, trigger?: HTMLElement) => void; toggleSubtitles: () => void; toggleDanmu: () => void;
  onBack: () => void; onHud: () => void; onTopmost: () => void; onCapture: () => void; onSettings: () => void; onClose: () => void;
  onDebugLoad: () => void; captureKey: string | null;
}) {
  const more = useRef<HTMLButtonElement>(null);
  const dragging = useRef<ToolbarItem | null>(null);
  const restoreOrder = useRef<ToolbarItem[]>([]);
  const visible = toolbar.order.filter((item) => toolbar.visible[item]);
  const narrow = width < 660;
  const openAction = (item: ToolbarItem, event: MouseEvent<HTMLButtonElement>) => {
    if (event.altKey && item === "subtitles") toggleSubtitles();
    else if (event.altKey && item === "danmu") toggleDanmu();
    else { showPopover(null); openDrawer(item, event.currentTarget); }
  };
  const reorder = (item: ToolbarItem, to: number) => {
    const from = toolbar.order.indexOf(item);
    if (to < 0 || to >= toolbar.order.length || from === to) return;
    const order = [...toolbar.order];
    order.splice(from, 1);
    order.splice(to, 0, item);
    setToolbar({ ...toolbar, order });
  };
  const statusIcon = (id: ToolbarItem) => id === "subtitles" ? subtitles > 0 ? <SubtitlesIcon /> : <SubtitlesOffIcon />
    : id === "danmu" ? danmu ? <DanmuIcon /> : <DanmuOffIcon /> : <SkipForwardIcon />;
  const statusActive = (id: ToolbarItem) => id === "subtitles" ? Boolean(subtitles) : id === "danmu" ? danmu : segment;
  const statusButton = (id: ToolbarItem, full: boolean) => <ToolbarButton key={id} label={t.toolbar[id]}
    active={statusActive(id) || id === drawer} className={`${full ? "player-icon-text" : ""} rex-player-glass`}
    testId={`toolbar-item-${id}`} onClick={(e) => openAction(id, e)}>
    {statusIcon(id)}{full && <span>{t.toolbar[id]}</span>}
    {id === "subtitles" && subtitles === 2 && <small className="player-corner-badge">2</small>}
    {id === "skip" && segment && <i className="player-dot player-corner-dot" />}
  </ToolbarButton>;
  return <header className="player-topbar" data-testid="player-topbar">
    <button className="player-icon player-icon-text rex-player-glass" title={t.backToMain} aria-label={t.backToMain} onClick={onBack}>
      <ArrowLeftIcon size={14} />{width >= 680 && <span>{t.backToMain}</span>}
    </button>
    <div className="player-heading"><h1 title={title}>{title}</h1>{summary && <p title={summary}>{summary}</p>}</div>
    {width >= 1120 && diagnostics && <span className="player-badge">{diagnostics}</span>}
    <div className="player-toolbar" onContextMenu={(event) => { event.preventDefault(); showPopover("toolbar", more.current ?? undefined); }}>
      {!narrow && visible.map((id) => statusButton(id, width >= 900))}
      {!narrow && visible.length > 0 && <i className="player-divider" />}
      <ToolbarButton label={t.toggleHud} active={hud} className={`rex-player-glass ${width >= 1040 ? "player-icon-text" : ""}`} onClick={onHud}
        testId="player-hud-toggle">{hud ? <EyeIcon /> : <EyeOffIcon />}{width >= 1040 && "HUD"}</ToolbarButton>
      <ToolbarButton label={t.toolbar.info} className="rex-player-glass" active={drawer === "infoTuning"} onClick={(e) => openDrawer("infoTuning", e.currentTarget)}><InfoIcon /></ToolbarButton>
      <ToolbarButton label={t.alwaysOnTop} className="rex-player-glass" active={state.topmost} onClick={onTopmost}>
        {state.topmost ? <PinIcon /> : <PinOffIcon />}
      </ToolbarButton>
      <button className="player-icon rex-player-glass" data-testid="player-more-btn" ref={more} aria-label={t.toolbar.more} title={t.toolbar.more}
        aria-expanded={popover === "more" || popover === "toolbar"} onClick={(event) => showPopover(popover ? null : "more", event.currentTarget)}>
        <MoreHorizontalIcon />{narrow && visible.length > 0 && <small className="player-corner-badge">{visible.length}</small>}
      </button>
      <ToolbarButton className="player-close rex-player-glass" label={t.close} onClick={onClose}><CloseIcon /></ToolbarButton>
    </div>
    {popover === "more" && <div data-player-popover className="player-toolbar-popover rex-player-glass-panel" data-testid="player-more-menu">
      {narrow && visible.length > 0 && <div className="player-more-status">{visible.map((id) => statusButton(id, true))}</div>}
      <button onClick={() => showPopover("toolbar", more.current ?? undefined)}><ToolbarCustomizeIcon />{t.toolbar.customize}</button>
      <button onClick={() => { showPopover(null); onCapture(); }}><CameraCaptureIcon />{t.toolbar.captureFrame}{captureKey && <kbd>{captureKey}</kbd>}</button>
      <button onClick={() => { showPopover(null); onSettings(); }}><InfoIcon />{t.toolbar.openSettings}</button>
      {import.meta.env.DEV && <button onClick={() => { showPopover(null); onDebugLoad(); }}><ArrowLeftIcon />{t.debugLoad}</button>}
    </div>}
    {popover === "toolbar" && <div data-player-popover className="player-toolbar-popover toolbar-customize rex-player-glass-panel" data-testid="toolbar-customize-popover" role="dialog" aria-label={t.toolbar.customizeTitle}>
      <h2>{t.toolbar.customizeTitle}</h2><small>{t.toolbar.customizeDesc}</small>
      {toolbar.order.map((id, index) => <div className="player-toolbar-row" key={id} onDragOver={(event) => event.preventDefault()}
        onDrop={(event) => { event.preventDefault(); if (dragging.current) reorder(dragging.current, index); dragging.current = null; }}>
        <DragHandle itemLabel={fmt(t.labels.toolbarMove, { label: t.toolbar[id] })} draggable
          onDragStart={(event) => { dragging.current = id; event.dataTransfer?.setData("text/plain", id); }}
          onDragEnd={() => { dragging.current = null; }}
          onKeyboardGrabStart={() => { restoreOrder.current = toolbar.order; }}
          onKeyboardCancel={() => setToolbar({ ...toolbar, order: restoreOrder.current })}
          onKeyboardMove={(delta) => reorder(id, index + delta)} />
        {statusIcon(id)}<span>{t.toolbar[id]}</span>
        <Switch checked={toolbar.visible[id]} ariaLabel={t.toolbar[id]} onChange={(checked) => setToolbar({ ...toolbar, visible: { ...toolbar.visible, [id]: checked } })} />
      </div>)}
      <div className="player-panel-actions">
        <button className="player-button" onClick={() => setToolbar(DEFAULT_PLAYER_TOOLBAR)}>{t.toolbar.resetDefault}</button>
        <button className="player-button player-primary" onClick={() => showPopover(null)}>{t.labels.done}</button>
      </div>
    </div>}
  </header>;
}
