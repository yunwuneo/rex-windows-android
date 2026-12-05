import { useEffect, useMemo, useRef, useState } from "react";
import { playerImportLocalDanmu, rexscriptGetDanmuComments } from "@/lib/tauri";
import { parseAppError } from "@/lib/errors";
import type { DanmuCommentDto } from "@/types/rexscript";
import { keywordMatcher, parseDanmu, type DanmuSettings } from "./DanmuCanvas";
import type { DanmuPanelState } from "./panels/DanmuPanel";

type Binding = { installId: string; episodeRef: string; title: string };
type Source = { label: string; comments: DanmuCommentDto[]; binding?: Binding; truncated?: boolean };
const noComments: DanmuCommentDto[] = [];

export function useDanmuSource(generation: number, mediaKey: string, settings: DanmuSettings, describe: (error: unknown) => string) {
  const [source, setSource] = useState<Source | null>(null);
  const [session, setSession] = useState({ generation, mediaKey });
  const [operation, setOperation] = useState({ busy: false, error: "", expiredRequest: null as number | null });
  const active = useRef({ generation, mediaKey, id: 0, mounted: true });
  if (session.generation !== generation || session.mediaKey !== mediaKey) {
    setSession({ generation, mediaKey });
    if (source?.binding || session.mediaKey !== mediaKey) setSource(null);
    setOperation({ busy: false, error: "", expiredRequest: null });
  }
  active.current = { ...active.current, generation, mediaKey };
  useEffect(() => {
    active.current.mounted = true;
    // Remove handles persisted by older builds. They expire with the originating player session.
    try {
      for (let i = localStorage.length - 1; i >= 0; i--) {
        const key = localStorage.key(i);
        if (key?.startsWith("rex.player.danmu.v1.")) localStorage.removeItem(key);
      }
    } catch { /* Storage may be disabled. */ }
    return () => { active.current.mounted = false; active.current.id++; };
  }, []);
  const selected = source;
  const run = async (load: () => Promise<Source>, binding?: Binding) => {
    const id = ++active.current.id;
    const valid = () => active.current.mounted && active.current.generation === generation && active.current.mediaKey === mediaKey && active.current.id === id;
    setOperation({ busy: true, error: "", expiredRequest: null });
    try {
      const result = await load();
      if (!valid()) return;
      setSource(result);
      setOperation({ busy: false, error: "", expiredRequest: null });
    } catch (error) {
      if (!valid()) return;
      const code = parseAppError(error).code;
      const expired = code === "rexscript.danmu.expiredCandidate";
      if (expired && binding) setSource((current) => current?.binding?.episodeRef === binding.episodeRef ? null : current);
      const silent = expired || code === "player.dialogCancelled" || code === "player.staleGeneration";
      setOperation({ busy: false, error: silent ? "" : describe(error), expiredRequest: expired ? id : null });
    }
  };
  const online = (binding: Binding) => run(async () => ({
    binding, label: binding.title,
    comments: (await rexscriptGetDanmuComments(binding.installId, generation, binding.episodeRef))?.comments ?? [],
  }), binding);
  const importLocal = () => run(async () => {
    const file = await playerImportLocalDanmu(generation);
    return { label: file.fileName, truncated: file.truncated, comments: file.comments };
  });
  const raw = selected?.comments ?? noComments;
  const parsed = useMemo(() => parseDanmu(raw), [raw]);
  const comments = useMemo(() => {
    const blocked = keywordMatcher(settings.keywordFilters);
    return parsed.filter((item) => !blocked(item));
  }, [parsed, settings.keywordFilters]);
  const view: DanmuPanelState = {
    label: selected?.label ?? "", count: parsed.length, filtered: parsed.length - comments.length,
    busy: operation.busy,
    error: operation.error,
    expiredRequest: operation.expiredRequest,
    truncated: Boolean(selected?.truncated),
    importLocal: () => void importLocal(),
    reload: () => {
      if (selected?.binding) void online(selected.binding);
      else if (selected) setSource({ ...selected, comments: [...selected.comments] });
    },
    load: (installId, episodeRef, title) => void online({ installId, episodeRef, title }),
  };
  return { comments, view };
}
