import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  CheckIcon,
  ChevronDownIcon,
  CompassIcon,
  PuzzleIcon,
  ServerIcon,
} from "@/design-system/icons";
import { StatusPill, type ConnectionStatus } from "@/components/ui/Primitives";
import { dictionaries, fmt } from "@/i18n";
import { useAppStore } from "@/stores/appStore";

export type SearchSourceGroup = "builtin" | "library" | "rexscript";

export interface SearchSourceOption {
  id: string;
  group: SearchSourceGroup;
  label: string;
  sublabel?: string;
  status?: ConnectionStatus;
  statusLabel?: string;
  catalogId?: string;
  installId?: string;
  widgetId?: string;
}

export interface SearchSourcePickerProps {
  sources: SearchSourceOption[];
  allSelected: boolean;
  selectedIds: string[];
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onToggleSource: (sourceId: string) => void;
  onSelectAll: () => void;
  onClearAll: () => void;
  triggerRef?: React.RefObject<HTMLButtonElement | null>;
}

/**
 * Multi-source grouped search picker popover (`.rex-glass` 320px, max-h 360px)
 * per Phase 4 UI/UX Spec §5.3.
 */
export function SearchSourcePicker({
  sources,
  allSelected,
  selectedIds,
  open,
  onOpenChange,
  onToggleSource,
  onSelectAll,
  onClearAll,
  triggerRef: externalRef,
}: SearchSourcePickerProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const internalRef = useRef<HTMLButtonElement | null>(null);
  const triggerRef = externalRef ?? internalRef;
  const popRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState({ left: 16, top: 80 });

  const effectiveSelected = allSelected
    ? new Set(sources.map((s) => s.id))
    : new Set(selectedIds);
  const selectedCount = sources.filter((s) => effectiveSelected.has(s.id)).length;

  useLayoutEffect(() => {
    if (!open || !triggerRef.current) return;
    const rect = triggerRef.current.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const w = 320;
    const h = Math.min(popRef.current?.getBoundingClientRect().height ?? 320, 360);

    let left = rect.left;
    if (left + w > vw - 12) left = Math.max(12, vw - w - 12);
    let top = rect.bottom + 6;
    if (top + h > vh - 12 && rect.top - h - 6 >= 12) {
      top = rect.top - h - 6;
    }
    setPos({ left, top });
  }, [open, sources.length, triggerRef]);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node;
      if (
        popRef.current?.contains(target) ||
        triggerRef.current?.contains(target)
      ) {
        return;
      }
      onOpenChange(false);
    };
    window.addEventListener("mousedown", onPointerDown, true);
    return () => window.removeEventListener("mousedown", onPointerDown, true);
  }, [open, onOpenChange, triggerRef]);

  const groups: Array<{
    id: SearchSourceGroup;
    title: string;
    items: SearchSourceOption[];
    icon: typeof ServerIcon;
  }> = (
    [
      {
        id: "builtin" as const,
        title: t.search.groupBuiltin,
        items: sources.filter((s) => s.group === "builtin"),
        icon: CompassIcon,
      },
      {
        id: "library" as const,
        title: t.search.groupLibrary,
        items: sources.filter((s) => s.group === "library"),
        icon: ServerIcon,
      },
      {
        id: "rexscript" as const,
        title: t.search.groupRexscript,
        items: sources.filter((s) => s.group === "rexscript"),
        icon: PuzzleIcon,
      },
    ] satisfies Array<{
      id: SearchSourceGroup;
      title: string;
      items: SearchSourceOption[];
      icon: typeof ServerIcon;
    }>
  ).filter((g) => g.items.length > 0);

  const buttonLabel =
    selectedCount === sources.length && sources.length > 0
      ? fmt(t.search.sourcesCount, {
          label: t.search.sourcesAll,
          count: selectedCount,
        })
      : selectedCount === 1
        ? (sources.find((s) => effectiveSelected.has(s.id))?.label ??
          t.search.sourcesBtn)
        : fmt(t.search.sourcesCount, {
            label: t.search.sourcesBtn,
            count: selectedCount,
          });

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        data-testid="search-source-btn"
        aria-expanded={open}
        aria-haspopup="dialog"
        onClick={() => onOpenChange(!open)}
        className={`inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-control border px-3 text-[12px] font-medium tabular-nums transition-colors duration-[140ms] ${
          selectedCount === 0
            ? "border-warning bg-warning-soft text-warning"
            : open
              ? "border-accent bg-accent-soft/60 text-accent"
              : "border-line bg-surface text-fg hover:border-line-strong hover:bg-group"
        }`}
      >
        <span className="max-w-[180px] truncate">{buttonLabel}</span>
        <ChevronDownIcon
          size={13}
          className={`shrink-0 transition-transform duration-[160ms] ${
            open ? "rotate-180" : ""
          }`}
        />
      </button>

      {open &&
        createPortal(
          <div
            ref={popRef}
            role="dialog"
            aria-label={t.search.sourcesBtn}
            data-testid="search-source-popover"
            className="rex-glass rex-popover-in fixed z-[75] flex max-h-[360px] w-[320px] flex-col overflow-hidden rounded-card text-fg"
            style={{ left: pos.left, top: pos.top }}
          >
            {/* Top actions bar */}
            <div className="flex shrink-0 items-center justify-between gap-2 border-b border-line px-3 py-2">
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={onSelectAll}
                  className="cursor-pointer rounded-control px-2 py-1 text-[12px] font-medium text-accent transition-colors hover:bg-accent-soft/60"
                >
                  {t.search.selectAll}
                </button>
                <button
                  type="button"
                  onClick={onClearAll}
                  className="cursor-pointer rounded-control px-2 py-1 text-[12px] font-medium text-fg-muted transition-colors hover:bg-group hover:text-fg"
                >
                  {t.search.clearAll}
                </button>
              </div>
              <span className="text-[12px] font-medium text-fg-muted tabular-nums">
                {selectedCount} / {sources.length}
              </span>
            </div>

            {/* Grouped multi-select list */}
            <div className="rex-scroll flex-1 space-y-3 p-2">
              {groups.map((g) => {
                const GroupIcon = g.icon;
                return (
                  <div key={g.id}>
                    <div className="flex items-center gap-1.5 px-2 pb-1 text-[12px] font-medium text-fg-subtle">
                      <GroupIcon size={12} />
                      <span>{g.title}</span>
                    </div>
                    <div className="space-y-0.5">
                      {g.items.map((item) => {
                        const checked = effectiveSelected.has(item.id);
                        return (
                          <button
                            key={item.id}
                            type="button"
                            role="menuitemcheckbox"
                            aria-checked={checked}
                            onClick={() => onToggleSource(item.id)}
                            className={`flex min-h-[34px] w-full cursor-pointer items-center justify-between gap-2 rounded-control px-2 py-1.5 text-left transition-colors ${
                              checked
                                ? "bg-accent-soft/50 text-fg"
                                : "text-fg-muted hover:bg-group hover:text-fg"
                            }`}
                          >
                            <div className="flex min-w-0 items-center gap-2.5">
                              <span
                                className={`flex h-4 w-4 shrink-0 items-center justify-center rounded-[4px] border transition-colors ${
                                  checked
                                    ? "border-accent bg-accent text-on-accent"
                                    : "border-line-strong bg-surface"
                                }`}
                              >
                                {checked && <CheckIcon size={11} strokeWidth={2.5} />}
                              </span>
                              <div className="min-w-0">
                                <div className="truncate text-[14px] font-medium leading-[18px]">
                                  {item.label}
                                </div>
                                {item.sublabel && (
                                  <div className="truncate text-[12px] text-fg-subtle">
                                    {item.sublabel}
                                  </div>
                                )}
                              </div>
                            </div>

                            {item.status &&
                              item.status !== "connected" &&
                              item.statusLabel && (
                                <StatusPill
                                  status={item.status}
                                  label={item.statusLabel}
                                />
                              )}
                          </button>
                        );
                      })}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>,
          document.body,
        )}
    </>
  );
}
