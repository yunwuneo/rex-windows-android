import { useState } from "react";
import { PlayFillIcon, SpinnerIcon } from "@/design-system/icons";
import { Rail } from "@/components/media/Rail";
import { RexImage } from "@/components/media/RexImage";
import { dictionaries } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { formatDuration } from "@/lib/format";
import { playbackOpenLocal } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useToastStore } from "@/stores/toastStore";
import type { TicksStr } from "@/types/phase1";

export interface TrailerItem {
  id: string;
  title: string;
  url?: string | null;
  thumbnailUrl?: string | null;
  kind?: "trailer" | "extra";
  runTimeTicks?: TicksStr | null;
  durationText?: string;
}

export interface TrailerRailProps {
  trailers: TrailerItem[];
  fallbackBackdropUrl?: string | null;
  onPlayTrailer?: (trailer: TrailerItem) => Promise<void> | void;
}

/**
 * Trailers & Extras horizontal card rail (Phase 4 UI/UX Spec §6.1).
 * 240px wide 16:9 cards with glass play button and type/duration badge; hides when empty.
 */
export function TrailerRail({
  trailers,
  fallbackBackdropUrl,
  onPlayTrailer,
}: TrailerRailProps) {
  const locale = useAppStore((s) => s.locale);
  const setActivePlayback = useAppStore((s) => s.setActivePlayback);
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);
  const [busyId, setBusyId] = useState<string | null>(null);

  if (!trailers || trailers.length === 0) return null;

  const handlePlay = async (trailer: TrailerItem) => {
    if (busyId) return;
    setBusyId(trailer.id);
    try {
      if (onPlayTrailer) {
        await onPlayTrailer(trailer);
      } else if (trailer.url) {
        const res = await playbackOpenLocal({
          path: trailer.url,
          title: trailer.title,
        });
        setActivePlayback({
          title: trailer.title,
          transport: res.transport,
        });
      }
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusyId(null);
    }
  };

  return (
    <div data-testid="trailer-rail" className="mt-8">
      <Rail title={t.detailExtra.trailersExtras} arrowTopOffset={82}>
        {trailers.map((tr) => {
          const isBusy = busyId === tr.id;
          const dur =
            tr.durationText || formatDuration(tr.runTimeTicks, locale);
          const kindLabel =
            tr.kind === "extra" ? t.detailExtra.extra : t.detailExtra.trailer;
          return (
            <button
              key={tr.id}
              type="button"
              disabled={isBusy}
              onClick={() => void handlePlay(tr)}
              className="group flex w-[240px] shrink-0 cursor-pointer flex-col text-left outline-none disabled:cursor-wait"
            >
              <div className="relative aspect-video w-full overflow-hidden rounded-card border border-line bg-group transition-colors group-hover:border-line-strong">
                <RexImage
                  src={tr.thumbnailUrl ?? fallbackBackdropUrl}
                  alt={tr.title}
                  fallbackTitle={tr.title}
                  fallbackMode="backdrop"
                  className="object-cover"
                />
                <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
                  <span className="rex-glass flex h-9 w-9 items-center justify-center rounded-full text-fg transition-opacity duration-[140ms] opacity-90 group-hover:opacity-100">
                    {isBusy ? (
                      <SpinnerIcon size={16} />
                    ) : (
                      <PlayFillIcon size={15} className="ml-0.5" />
                    )}
                  </span>
                </div>
                <span
                  className="absolute bottom-2 right-2 inline-flex h-5 items-center gap-1 rounded-[6px] px-1.5 text-[12px] font-semibold text-white tabular-nums"
                  style={{ backgroundColor: "var(--media-scrim)" }}
                >
                  <span>{kindLabel}</span>
                  {dur && <span>· {dur}</span>}
                </span>
              </div>
              <div className="mt-2 truncate text-[14px] font-semibold leading-[20px] text-fg group-hover:text-accent">
                {tr.title}
              </div>
            </button>
          );
        })}
      </Rail>
    </div>
  );
}
