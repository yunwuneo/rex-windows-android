import type { MediaSpec } from "@/types/player";

interface StartupSpecHudProps {
  visible: boolean;
  spec: MediaSpec | null | undefined;
  currentVo?: string | null;
  hwdecCurrent?: string | null;
  generation: number;
  titleLabel: string;
  emptyLabel: string;
}

export function StartupSpecHud({
  visible,
  spec,
  currentVo,
  hwdecCurrent,
  generation,
  titleLabel,
  emptyLabel,
}: StartupSpecHudProps) {
  if (!visible) return null;

  const primaryBadges: string[] = [];
  if (spec?.resolutionLabel) primaryBadges.push(spec.resolutionLabel);
  if (spec?.dynamicRange) primaryBadges.push(spec.dynamicRange);
  if (spec?.dolbyVisionProfile && spec.dolbyVisionProfile !== spec.dynamicRange) {
    primaryBadges.push(spec.dolbyVisionProfile);
  }
  if (spec?.isAtmos) primaryBadges.push("Atmos");

  const secondaryParts: string[] = [];
  if (spec?.videoCodec) {
    secondaryParts.push(
      spec.bitDepth ? `${spec.videoCodec} ${spec.bitDepth}-bit` : spec.videoCodec,
    );
  }
  if (spec?.fps) {
    secondaryParts.push(`${spec.fps.toFixed(3).replace(/\.000$/, "")} fps`);
  }
  if (spec?.bitrateKbps) {
    secondaryParts.push(`${(spec.bitrateKbps / 1000).toFixed(1)} Mbps`);
  }
  if (spec?.audioCodec) {
    secondaryParts.push(
      spec.audioChannels
        ? `${spec.audioCodec} ${spec.audioChannels}`
        : spec.audioCodec,
    );
  }
  const effectiveHwdec = hwdecCurrent ?? spec?.hwdec;
  if (effectiveHwdec) secondaryParts.push(`hw:${effectiveHwdec}`);
  if (currentVo) secondaryParts.push(`vo:${currentVo}`);

  const hasContent = Boolean(spec || currentVo || hwdecCurrent);

  return (
    <div
      className="rex-player-glass pointer-events-auto w-[290px] max-w-[360px] rounded-[14px] px-3.5 py-2.5 text-white transition-opacity duration-150"
      role="status"
      aria-live="polite"
    >
      <div className="flex items-center justify-between text-[11px] text-white/60">
        <span className="font-medium tracking-wide">{titleLabel}</span>
        <span className="tabular-nums">gen #{generation}</span>
      </div>

      {hasContent ? (
        <div className="mt-2 space-y-1.5">
          {primaryBadges.length > 0 && (
            <div className="flex flex-wrap items-center gap-1.5">
              {primaryBadges.map((badge) => (
                <span
                  key={badge}
                  className="rounded-[6px] border border-white/20 bg-white/12 px-2 py-0.5 text-[11px] font-semibold tracking-wide text-white"
                >
                  {badge}
                </span>
              ))}
            </div>
          )}
          {secondaryParts.length > 0 && (
            <div className="truncate text-[11px] text-white/75 tabular-nums">
              {secondaryParts.join(" · ")}
            </div>
          )}
        </div>
      ) : (
        <p className="mt-1.5 text-[11px] leading-relaxed text-white/65">
          {emptyLabel}
        </p>
      )}
    </div>
  );
}
