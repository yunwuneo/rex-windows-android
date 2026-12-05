import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { StarFillIcon } from "@/design-system/icons";
import { RexImage } from "@/components/media/RexImage";
import { dictionaries, fmt } from "@/i18n";
import { useAppStore } from "@/stores/appStore";
import type { ItemDto } from "@/types/phase1";

/**
 * Original vertical "Admit One" admission ticket micro-interaction (§4.6).
 * Timeline: 180ms emphasized enter -> 1400ms gentle float -> 160ms exit.
 */
export function WatchlistTicket({
  item,
  anchorRect,
  ambientRgb,
  onDone,
}: {
  item: ItemDto;
  anchorRect: DOMRect;
  ambientRgb: [number, number, number];
  onDone: () => void;
}) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];

  const [phase, setPhase] = useState<"enter" | "hold" | "exit">("enter");

  useEffect(() => {
    const t1 = window.setTimeout(() => setPhase("hold"), 180);
    const t2 = window.setTimeout(() => setPhase("exit"), 180 + 1400);
    const t3 = window.setTimeout(() => onDone(), 180 + 1400 + 160);
    return () => {
      window.clearTimeout(t1);
      window.clearTimeout(t2);
      window.clearTimeout(t3);
    };
  }, [onDone]);

  const cardW = 148;
  const cardH = 220;
  const rawLeft = anchorRect.left + anchorRect.width / 2 - cardW / 2;
  const left = Math.max(16, Math.min(window.innerWidth - cardW - 16, rawLeft));
  const top = Math.max(16, anchorRect.top - cardH - 12);

  const ticketNo = item.id.slice(-6).toUpperCase().padStart(6, "0");
  const animCls =
    phase === "enter"
      ? "rex-ticket-enter"
      : phase === "hold"
        ? "rex-ticket-hold"
        : "rex-ticket-exit";

  return createPortal(
    <div
      data-testid="watchlist-ticket"
      onClick={() => {
        setPhase("exit");
        window.setTimeout(onDone, 160);
      }}
      style={{
        left,
        top,
        width: cardW,
        height: cardH,
        boxShadow: "var(--glass-shadow)",
      }}
      className={`fixed z-[80] cursor-pointer overflow-hidden rounded-card border border-line bg-surface text-fg ${animCls}`}
    >
      {/* Top 20% ambient tint */}
      <div
        className="pointer-events-none absolute inset-x-0 top-0 h-[44px]"
        style={{
          background: `linear-gradient(to bottom, rgb(${ambientRgb.join(" ")} / 0.2), transparent)`,
        }}
      />

      <div className="relative flex h-full flex-col justify-between p-3">
        <div>
          <div className="text-[10px] font-semibold uppercase tracking-[0.12em] text-fg-subtle">
            {t.detail.ticket.label}
          </div>

          <div className="mt-2.5 flex gap-2">
            <div className="h-[66px] w-[44px] shrink-0 overflow-hidden rounded-[6px] border border-line bg-group">
              <RexImage
                src={item.images.primaryUrl}
                fallbackTitle={item.name}
                className="object-cover"
              />
            </div>
            <div className="min-w-0 flex-1">
              <div className="line-clamp-2 text-[14px] font-semibold leading-[17px] text-fg">
                {item.name}
              </div>
              <div className="mt-1 flex items-center gap-1 text-[12px] text-fg-muted tabular-nums">
                {item.productionYear && <span>{item.productionYear}</span>}
                {item.communityRating != null && item.communityRating > 0 && (
                  <span className="inline-flex items-center gap-0.5">
                    <StarFillIcon size={10} className="text-warning" />
                    {item.communityRating.toFixed(1)}
                  </span>
                )}
              </div>
            </div>
          </div>
        </div>

        {/* Perforation tear line with side notches */}
        <div className="relative my-2 flex items-center">
          <span className="absolute -left-[19px] h-3.5 w-3.5 rounded-full border border-line bg-page" />
          <div className="w-full border-t border-dashed border-line-strong" />
          <span className="absolute -right-[19px] h-3.5 w-3.5 rounded-full border border-line bg-page" />
        </div>

        {/* Original procedural barcode */}
        <div className="flex flex-col items-center gap-1.5">
          <div
            className="h-7 w-[96px] opacity-80"
            style={{
              backgroundImage:
                "repeating-linear-gradient(90deg, var(--text) 0 2px, transparent 2px 4px, var(--text) 4px 5px, transparent 5px 8px, var(--text) 8px 11px, transparent 11px 13px)",
            }}
          />
          <div className="font-mono-code text-[10px] text-fg-subtle tabular-nums">
            {fmt(t.detail.ticket.no, { no: ticketNo })}
          </div>
        </div>
      </div>
    </div>,
    document.body,
  );
}
