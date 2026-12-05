import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { RexImage } from "@/components/media/RexImage";
import { Button, IconButton, InlineBanner } from "@/components/ui/Primitives";
import { ChevronLeftIcon } from "@/design-system/icons";
import { useCatalogs, useRexScriptModules } from "@/data/hooks";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { resolveRexImageUrl } from "@/lib/rexImg";
import { playbackStartModule, rexscriptDetail, rexscriptResolveStream } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useNavStore } from "@/stores/navStore";
import { useSearchStore } from "@/stores/searchStore";
import type { RexScriptDetailItem } from "@/types/phase4";
import type { StreamCandidateView } from "@/types/rexscript";

export function RexScriptMediaDetail({
  source,
  onBack,
}: {
  source: RexScriptDetailItem;
  onBack?: () => void;
}) {
  const locale = useAppStore((s) => s.locale);
  const zh = locale === "zh-Hans";
  const scriptLocale = zh ? "zh-CN" : "en";
  const { installId, item: seed } = source;
  const { data: modules } = useRexScriptModules();
  const { data: catalogs } = useCatalogs();
  const module = modules?.find((m) => m.installId === installId && !m.isDisabled);
  const hasDetail = Boolean(module?.metadata.hasLoadDetail || module?.capabilities.includes("detail"));
  const hasStream = Boolean(module?.capabilities.includes("stream"));
  const { data: detail } = useQuery({
    queryKey: ["rexscript", "detail", installId, seed.id, seed.link, scriptLocale],
    enabled: hasDetail,
    retry: false,
    queryFn: () => rexscriptDetail(
      installId,
      seed.link
        ? { abi: "link", link: seed.link }
        : { abi: "parameters", params: { id: seed.id, title: seed.title ?? seed.id } },
      scriptLocale,
    ),
  });
  const [candidates, setCandidates] = useState<StreamCandidateView[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const title = detail?.title || seed.title || seed.id;
  const poster = detail?.detailPoster || detail?.posterPath || detail?.coverUrl ||
    seed.detailPoster || seed.posterPath || seed.coverUrl;
  const backdrop = resolveRexImageUrl(detail?.backdropPath || detail?.backdropPaths?.[0] ||
    seed.backdropPath || seed.backdropPaths?.[0]);
  const year = (detail?.releaseDate || seed.releaseDate)?.match(/^\d{4}/)?.[0];
  const rating = detail?.rating ?? seed.rating;
  const description = detail?.description || seed.description;

  const searchLibrary = () => {
    const search = useSearchStore.getState();
    search.setMode("standard");
    search.resetAllFilters();
    search.setSelectedSourceIds(catalogs?.length
      ? catalogs.map((catalog) => `catalog:${catalog.id}`)
      : ["builtin:local"]);
    search.commitQuery(title);
    useNavStore.getState().navigateRoot("search");
  };

  const play = async (candidateId?: string) => {
    setBusy(true);
    setError(undefined);
    try {
      if (candidateId) {
        await playbackStartModule(candidateId, title);
        setCandidates([]);
        return;
      }
      const link = detail?.link || seed.link;
      const streams = await rexscriptResolveStream(installId, {
        id: seed.id,
        title,
        ...(link ? { link } : {}),
        ...(year ? { year } : {}),
      }, scriptLocale);
      if (streams.length === 1) {
        await playbackStartModule(streams[0].candidateId, title);
      } else {
        setCandidates(streams);
        if (streams.length === 0) {
          setError(zh ? "模块没有返回可播放的片源。" : "The module returned no playable streams.");
        }
      }
    } catch (err) {
      setError(getLocalizedErrorMessage(parseAppError(err), locale));
    } finally {
      setBusy(false);
    }
  };

  return (
    <article className="rex-page-pad relative isolate space-y-4 py-8" data-testid="rexscript-media-detail">
      {backdrop && (
        <div aria-hidden="true" className="pointer-events-none absolute inset-x-0 top-0 -z-10 h-[360px] overflow-hidden">
          <img src={backdrop} alt="" className="h-full w-full object-cover opacity-35" />
          <div className="absolute inset-0 bg-gradient-to-t from-page to-page/25" />
        </div>
      )}
      {onBack && (
        <div className="flex items-center">
          <IconButton
            label={zh ? "返回" : "Back"}
            size="sm"
            variant="surface"
            onClick={onBack}
          >
            <ChevronLeftIcon size={16} />
          </IconButton>
        </div>
      )}
      <div className="flex flex-wrap items-end gap-6">
        <div className="aspect-[2/3] w-36 shrink-0 overflow-hidden rounded-card shadow-lg">
          <RexImage src={poster} alt={title} fallbackTitle={title} className="h-full w-full object-cover" />
        </div>
        <div className="max-w-[640px] flex-1 space-y-3">
          <h1 className="text-[28px] font-bold leading-[34px]">{title}</h1>
          {(year || rating != null) && (
            <p className="text-[14px] text-fg-muted tabular-nums">
              {[year, rating != null && Number.isFinite(rating) ? rating.toFixed(1) : null].filter(Boolean).join(" · ")}
            </p>
          )}
          {description && <p className="whitespace-pre-line text-[14px] leading-[22px]">{description}</p>}
          <div className="flex flex-wrap gap-2">
            <Button variant="secondary" onClick={searchLibrary}>
              {zh ? "在搜索中查找片库资源" : "Search for this title in libraries"}
            </Button>
            {hasStream && (
              <Button variant="primary" loading={busy} onClick={() => void play()}>
                {zh ? "解析片源并播放" : "Resolve streams and play"}
              </Button>
            )}
          </div>
        </div>
      </div>
      {hasStream && candidates.length > 0 && (
        <ul className="flex flex-wrap gap-2">
          {candidates.map((candidate) => (
            <li key={candidate.candidateId}>
              <Button variant="secondary" disabled={busy} onClick={() => void play(candidate.candidateId)}>
                {candidate.name}
              </Button>
            </li>
          ))}
        </ul>
      )}
      {error && <InlineBanner tone="danger">{error}</InlineBanner>}
    </article>
  );
}
