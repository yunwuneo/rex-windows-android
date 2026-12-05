import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  BOARD_STYLE_VARIANTS,
  getDefaultVariantForStyle,
} from "@/components/board/adapters";
import { dictionaries } from "@/i18n";
import { useAppStore } from "@/stores/appStore";
import { ALL_BOARD_WIDGET_STYLES, type BoardWidgetStyle } from "@/types/phase4";

/** Original wireframe SVG thumbnails for all 13 BoardWidgetStyle layouts. */
export function BoardStyleWireframe({
  style,
  active,
}: {
  style: BoardWidgetStyle;
  active?: boolean;
}) {
  const accent = active ? "var(--accent)" : "var(--text-subtle)";
  const fillSoft = active ? "var(--accent-soft)" : "var(--group)";

  return (
    <svg
      width={108}
      height={54}
      viewBox="0 0 108 54"
      fill="none"
      aria-hidden="true"
      className="mx-auto block"
    >
      {style === "banner" && (
        <>
          <rect x="4" y="6" width="100" height="42" rx="6" fill={fillSoft} stroke={accent} strokeWidth="1.4" />
          <rect x="12" y="27" width="38" height="4" rx="2" fill={accent} />
          <rect x="12" y="34" width="24" height="3" rx="1.5" fill={accent} fillOpacity="0.45" />
          <circle cx="84" cy="41" r="1.8" fill={accent} />
          <circle cx="90" cy="41" r="1.5" fill={accent} fillOpacity="0.4" />
          <circle cx="96" cy="41" r="1.5" fill={accent} fillOpacity="0.4" />
        </>
      )}
      {style === "stack" && (
        <>
          {[0, 1, 2].map((col) => (
            <g key={col} transform={`translate(${6 + col * 33}, 5)`}>
              <rect x="0" y="0" width="29" height="44" rx="4" fill={fillSoft} stroke={accent} strokeWidth="1.2" />
              <rect x="3" y="3" width="10.5" height="14" rx="1.5" fill={accent} fillOpacity="0.35" />
              <rect x="15.5" y="3" width="10.5" height="14" rx="1.5" fill={accent} fillOpacity="0.35" />
              <rect x="3" y="19" width="10.5" height="14" rx="1.5" fill={accent} fillOpacity="0.25" />
              <rect x="15.5" y="19" width="10.5" height="14" rx="1.5" fill={accent} fillOpacity="0.25" />
              <rect x="3" y="37" width="16" height="3" rx="1.5" fill={accent} />
            </g>
          ))}
        </>
      )}
      {style === "stackEditorial" && (
        <>
          <rect x="6" y="6" width="96" height="42" rx="5" fill={fillSoft} stroke={accent} strokeWidth="1.3" />
          <rect x="10" y="10" width="48" height="34" rx="3" fill={accent} fillOpacity="0.4" />
          <rect x="62" y="10" width="36" height="15" rx="3" fill={accent} fillOpacity="0.25" />
          <rect x="62" y="29" width="36" height="15" rx="3" fill={accent} fillOpacity="0.25" />
        </>
      )}
      {style === "posterCollage" && (
        <>
          {[0, 1, 2, 3].map((c) =>
            [0, 1].map((r) => (
              <rect
                key={`${c}-${r}`}
                x={8 + c * 24}
                y={5 + r * 23}
                width="20"
                height="20"
                rx="3"
                fill={fillSoft}
                stroke={accent}
                strokeWidth="1.2"
              />
            )),
          )}
        </>
      )}
      {style === "cover" && (
        <>
          {[0, 1, 2, 3].map((c) => (
            <g key={c} transform={`translate(${7 + c * 24}, 6)`}>
              <rect x="0" y="0" width="20" height="30" rx="3" fill={fillSoft} stroke={accent} strokeWidth="1.2" />
              <rect x="0" y="34" width="15" height="2.8" rx="1.4" fill={accent} />
              <rect x="0" y="39" width="10" height="2.2" rx="1.1" fill={accent} fillOpacity="0.4" />
            </g>
          ))}
        </>
      )}
      {style === "list" && (
        <>
          {[0, 1, 2].map((c) =>
            [0, 1, 2].map((r) => (
              <g key={`${c}-${r}`} transform={`translate(${6 + c * 33}, ${6 + r * 15})`}>
                <rect x="0" y="2" width="4" height="8" rx="1" fill={r === 0 ? accent : fillSoft} />
                <rect x="6" y="0" width="8" height="12" rx="1.5" fill={fillSoft} stroke={accent} strokeWidth="1" />
                <rect x="16" y="2" width="13" height="3" rx="1.5" fill={accent} fillOpacity="0.65" />
                <rect x="16" y="7" width="9" height="2.5" rx="1" fill={accent} fillOpacity="0.3" />
              </g>
            )),
          )}
        </>
      )}
      {style === "listCompact" && (
        <>
          <rect x="8" y="5" width="92" height="44" rx="5" fill={fillSoft} stroke={accent} strokeWidth="1.2" />
          {[0, 1, 2, 3].map((r) => (
            <g key={r} transform={`translate(14, ${10 + r * 10})`}>
              <rect x="0" y="1" width="6" height="4" rx="1" fill={r < 2 ? accent : accent} fillOpacity={r < 2 ? 1 : 0.4} />
              <rect x="11" y="1" width="42" height="4" rx="1.5" fill={accent} fillOpacity="0.6" />
              <rect x="68" y="1" width="12" height="4" rx="1.5" fill={accent} fillOpacity="0.35" />
            </g>
          ))}
        </>
      )}
      {style === "posterWall" && (
        <>
          {[0, 1, 2, 3, 4].map((c) =>
            [0, 1].map((r) => (
              <rect
                key={`${c}-${r}`}
                x={6 + c * 20}
                y={5 + r * 23}
                width="16"
                height="20"
                rx="2.5"
                fill={fillSoft}
                stroke={accent}
                strokeWidth="1.1"
              />
            )),
          )}
        </>
      )}
      {style === "backdropFeature" && (
        <>
          <rect x="6" y="6" width="66" height="32" rx="5" fill={fillSoft} stroke={accent} strokeWidth="1.3" />
          <rect x="6" y="42" width="38" height="3.5" rx="1.5" fill={accent} />
          <rect x="6" y="48" width="54" height="2.5" rx="1.2" fill={accent} fillOpacity="0.4" />
          <rect x="78" y="6" width="26" height="32" rx="5" fill={fillSoft} stroke={accent} strokeWidth="1.2" strokeOpacity="0.5" />
        </>
      )}
      {style === "fullWidthBackdrop" && (
        <>
          {[0, 1, 2].map((c) => (
            <g key={c} transform={`translate(${6 + c * 33}, 9)`}>
              <rect x="0" y="0" width="29" height="19" rx="3.5" fill={fillSoft} stroke={accent} strokeWidth="1.2" />
              <rect x="0" y="23" width="20" height="3" rx="1.5" fill={accent} />
              <rect x="0" y="28" width="13" height="2.2" rx="1.1" fill={accent} fillOpacity="0.4" />
            </g>
          ))}
        </>
      )}
      {style === "fullWidthPoster" && (
        <>
          {[0, 1, 2, 3, 4].map((c) => (
            <g key={c} transform={`translate(${6 + c * 20}, 7)`}>
              <rect x="0" y="0" width="16" height="25" rx="2.5" fill={fillSoft} stroke={accent} strokeWidth="1.2" />
              <rect x="0" y="29" width="12" height="2.5" rx="1.2" fill={accent} />
              <rect x="0" y="34" width="8" height="2" rx="1" fill={accent} fillOpacity="0.4" />
            </g>
          ))}
        </>
      )}
      {style === "fullWidthWatchProgress" && (
        <>
          {[0, 1, 2].map((c) => (
            <g key={c} transform={`translate(${6 + c * 33}, 9)`}>
              <rect x="0" y="0" width="29" height="18" rx="3.5" fill={fillSoft} stroke={accent} strokeWidth="1.2" />
              <rect x="2" y="14" width="18" height="2.2" rx="1" fill={accent} />
              <rect x="0" y="22" width="22" height="3" rx="1.5" fill={accent} />
              <rect x="0" y="27" width="14" height="2.2" rx="1.1" fill={accent} fillOpacity="0.4" />
            </g>
          ))}
        </>
      )}
      {style === "personRail" && (
        <>
          {[0, 1, 2, 3].map((c) => (
            <g key={c} transform={`translate(${8 + c * 24}, 9)`}>
              <circle cx="10" cy="11" r="10" fill={fillSoft} stroke={accent} strokeWidth="1.3" />
              <rect x="2" y="25" width="16" height="3" rx="1.5" fill={accent} />
              <rect x="4" y="31" width="12" height="2.2" rx="1" fill={accent} fillOpacity="0.4" />
            </g>
          ))}
        </>
      )}
    </svg>
  );
}

/**
 * `.rex-glass` 440px popover displaying all 13 `BoardWidgetStyle` wireframes
 * in a 3-column grid + dynamic variant pills below (Phase 4 UI/UX Spec §3.2).
 * Switching style or variant updates the draft immediately for live preview.
 */
export function StylePickerPopover({
  open,
  anchorRect,
  style,
  variant,
  onSelect,
  onClose,
}: {
  open: boolean;
  anchorRect: DOMRect | null;
  style: BoardWidgetStyle;
  variant?: string;
  onSelect: (nextStyle: BoardWidgetStyle, nextVariant?: string) => void;
  onClose: () => void;
}) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const popRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState({ left: 16, top: 64 });

  useLayoutEffect(() => {
    if (!open || !anchorRect) return;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const w = 440;
    const h = popRef.current?.getBoundingClientRect().height ?? 440;

    let left = anchorRect.left;
    let top = anchorRect.bottom + 8;
    if (left + w > vw - 12) left = Math.max(12, vw - w - 12);
    if (left < 12) left = 12;
    if (top + h > vh - 12) {
      top = Math.max(12, Math.min(anchorRect.top - h - 8, vh - h - 12));
    }
    setPos({ left, top });
  }, [open, anchorRect, style]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      if (popRef.current && !popRef.current.contains(e.target as Node)) {
        onClose();
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("mousedown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("mousedown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [open, onClose]);

  if (!open) return null;

  const variantMeta = BOARD_STYLE_VARIANTS[style];
  const activeVariant = variant ?? variantMeta.defaultVariant;

  return createPortal(
    <div
      ref={popRef}
      role="dialog"
      aria-label={t.board.editor.stylePickerTitle}
      data-testid="style-picker-popover"
      className="rex-glass rex-popover-in fixed z-[75] flex max-h-[min(560px,calc(100vh-32px))] w-[min(440px,calc(100vw-24px))] flex-col overflow-hidden rounded-panel text-fg"
      style={{ left: pos.left, top: pos.top }}
    >
      <div className="border-b border-line px-4 py-3">
        <div className="text-[14px] font-semibold text-fg">
          {t.board.editor.stylePickerTitle}
        </div>
      </div>

      {/* 3-column grid of all 13 styles */}
      <div className="rex-scroll flex-1 p-3">
        <div className="grid grid-cols-3 gap-2">
          {ALL_BOARD_WIDGET_STYLES.map((st) => {
            const active = st === style;
            const label = t.board.styles[st].label;
            return (
              <button
                key={st}
                type="button"
                data-testid={`style-option-${st}`}
                aria-pressed={active}
                onClick={() => {
                  const nextVar =
                    st === style ? activeVariant : getDefaultVariantForStyle(st);
                  onSelect(st, nextVar);
                }}
                className={`flex cursor-pointer flex-col items-center gap-1.5 rounded-card border p-2 text-center transition-colors duration-[140ms] ${
                  active
                    ? "border-accent bg-accent-soft/65 text-accent"
                    : "border-line bg-surface/80 text-fg hover:border-line-strong hover:bg-group/70"
                }`}
              >
                <BoardStyleWireframe style={st} active={active} />
                <span className="line-clamp-1 w-full text-[12px] font-medium leading-[16px]">
                  {label}
                </span>
              </button>
            );
          })}
        </div>
      </div>

      {/* Dynamic variant pills */}
      {variantMeta.options.length > 0 && (
        <div className="border-t border-line bg-surface/60 px-4 py-3">
          <div className="mb-2 text-[12px] font-medium text-fg-muted">
            {t.board.editor.variantLabel}
          </div>
          <div className="flex flex-wrap gap-1.5">
            {variantMeta.options.map((opt) => {
              const isSelected = activeVariant === opt.value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  data-testid={`variant-option-${opt.value}`}
                  onClick={() => onSelect(style, opt.value)}
                  className={`h-7 cursor-pointer rounded-full px-3 text-[12px] font-medium tabular-nums transition-colors duration-[140ms] ${
                    isSelected
                      ? "bg-accent text-on-accent"
                      : "border border-line bg-surface text-fg-muted hover:border-line-strong hover:text-fg"
                  }`}
                >
                  {t.board.variants[opt.labelKey]}
                </button>
              );
            })}
          </div>
        </div>
      )}
    </div>,
    document.body,
  );
}
