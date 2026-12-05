import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { EnvironmentAvatar, isAvatarPresetId } from "@/design-system/avatars";
import {
  CheckIcon,
  CloudIcon,
  EditIcon,
  LayoutGridIcon,
  LockIcon,
  PlusIcon,
  UploadIcon,
} from "@/design-system/icons";
import { dictionaries } from "@/i18n";
import { buildAvatarImgUrl } from "@/lib/rexImg";
import { useAppStore } from "@/stores/appStore";
import type { EnvironmentDto, HomeBoardDto } from "@/types/phase4";

export interface EnvironmentPopoverProps {
  open: boolean;
  anchorRect: DOMRect | null;
  environments: EnvironmentDto[];
  activeEnvironmentId: string;
  boards: HomeBoardDto[];
  activeBoardId?: string | null;
  onClose: () => void;
  onSelectEnvironment: (env: EnvironmentDto) => void;
  onCreateEnvironment: () => void;
  onEditEnvironment: (env: EnvironmentDto) => void;
  onSelectBoard: (board: HomeBoardDto) => void;
  onEditCurrentBoard?: () => void;
  onManageBoards?: () => void;
  onImportBoard?: () => void;
}

/**
 * Glass popover anchored below the Sidebar environment header (Phase 4 UI/UX Spec §2.2):
 * Width 272px, rounded 14px, lists viewing environments + current home boards + quick actions.
 */
export function EnvironmentPopover({
  open,
  anchorRect,
  environments,
  activeEnvironmentId,
  boards,
  activeBoardId,
  onClose,
  onSelectEnvironment,
  onCreateEnvironment,
  onEditEnvironment,
  onSelectBoard,
  onEditCurrentBoard,
  onManageBoards,
  onImportBoard,
}: EnvironmentPopoverProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const popRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState({ left: 12, top: 56 });

  useLayoutEffect(() => {
    if (!open || !anchorRect) return;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const w = 272;
    const h = popRef.current?.getBoundingClientRect().height ?? 320;

    let left = anchorRect.left;
    let top = anchorRect.bottom + 6;
    if (left + w > vw - 12) left = Math.max(12, vw - w - 12);
    if (top + h > vh - 12) top = Math.max(12, vh - h - 12);
    setPos({ left, top });
  }, [open, anchorRect, environments.length, boards.length]);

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

  return createPortal(
    <div
      ref={popRef}
      role="dialog"
      aria-label={t.environment.sectionTitle}
      data-testid="environment-popover"
      className="rex-glass rex-popover-in fixed z-[70] w-[272px] rounded-card p-2 text-fg"
      style={{ left: pos.left, top: pos.top }}
    >
      {/* Viewing Environments Section */}
      <div className="px-2 pb-1 pt-0.5 text-[12px] font-medium text-fg-subtle">
        {t.environment.sectionTitle}
      </div>
      <div className="rex-scroll max-h-[200px] space-y-0.5">
        {environments.map((env) => {
          const isCurrent = env.id === activeEnvironmentId;
          const customUrl =
            env.customAvatarUrl ??
            (env.customAvatarPath ? buildAvatarImgUrl(env.id, env.rev) : null);
          return (
            <div
              key={env.id}
              className={`group flex h-[44px] items-center justify-between gap-2 rounded-control px-2 transition-colors ${
                isCurrent ? "bg-accent-soft/70" : "hover:bg-group"
              }`}
            >
              <button
                type="button"
                onClick={() => {
                  onSelectEnvironment(env);
                  onClose();
                }}
                className="flex min-w-0 flex-1 cursor-pointer items-center gap-2.5 text-left"
              >
                <EnvironmentAvatar
                  avatar={{
                    presetId: isAvatarPresetId(env.avatarId)
                      ? env.avatarId
                      : "avatar-1",
                    customAvatarUrl: customUrl,
                    customGlyph: env.sidebarConfig?.customGlyph,
                  }}
                  size={28}
                  fallbackLabel={env.name}
                />
                <span
                  className={`truncate text-[14px] font-medium ${
                    isCurrent ? "text-accent" : "text-fg"
                  }`}
                >
                  {env.name}
                </span>
              </button>

              <div className="flex shrink-0 items-center gap-1">
                {isCurrent && (
                  <CheckIcon size={14} className="text-accent" />
                )}
                <button
                  type="button"
                  aria-label={t.environment.editEnv}
                  title={t.environment.editEnv}
                  onClick={(e) => {
                    e.stopPropagation();
                    onClose();
                    onEditEnvironment(env);
                  }}
                  className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-control text-fg-muted opacity-0 transition-opacity hover:bg-surface hover:text-fg group-hover:opacity-100 focus-visible:opacity-100"
                >
                  <EditIcon size={14} />
                </button>
              </div>
            </div>
          );
        })}
      </div>

      <button
        type="button"
        onClick={() => {
          onClose();
          onCreateEnvironment();
        }}
        className="mt-1 flex h-[34px] w-full cursor-pointer items-center gap-2 rounded-control px-2 text-left text-[14px] font-medium text-accent transition-colors hover:bg-accent-soft/60"
      >
        <PlusIcon size={15} />
        <span>{t.environment.newEnv}</span>
      </button>

      {/* Divider */}
      <div className="my-2 border-t border-line" />

      {/* Current Environment Home Boards */}
      <div className="px-2 pb-1 text-[12px] font-medium text-fg-subtle">
        {t.environment.boardsSectionTitle}
      </div>
      <div className="rex-scroll max-h-[160px] space-y-0.5">
        {boards.map((board) => {
          const isCurrent =
            board.id === activeBoardId ||
            (!activeBoardId && board.id === boards[0]?.id);
          return (
            <button
              key={board.id}
              type="button"
              onClick={() => {
                onSelectBoard(board);
                onClose();
              }}
              className={`flex h-[34px] w-full cursor-pointer items-center justify-between gap-2 rounded-control px-2 text-left text-[14px] transition-colors ${
                isCurrent
                  ? "bg-accent-soft/70 font-medium text-accent"
                  : "text-fg hover:bg-group"
              }`}
            >
              <span className="flex min-w-0 items-center gap-2 truncate">
                <LayoutGridIcon size={14} className="shrink-0 opacity-75" />
                <span className="truncate">{board.name}</span>
              </span>
              <span className="flex shrink-0 items-center gap-1.5 text-fg-subtle">
                {board.sourceType === "subscribed" && <CloudIcon size={13} />}
                {board.locked && <LockIcon size={13} />}
                {isCurrent && <CheckIcon size={14} className="text-accent" />}
              </span>
            </button>
          );
        })}
      </div>

      {/* Footer Quick Board Actions */}
      <div className="mt-2 space-y-0.5 border-t border-line pt-2">
        <button
          type="button"
          onClick={() => {
            onClose();
            onEditCurrentBoard?.();
          }}
          className="flex h-[32px] w-full cursor-pointer items-center gap-2 rounded-control px-2 text-left text-[12px] font-medium text-fg transition-colors hover:bg-group"
        >
          <EditIcon size={14} className="text-fg-muted" />
          <span>{t.environment.editCurrentHome}</span>
        </button>
        <div className="grid grid-cols-2 gap-1">
          <button
            type="button"
            onClick={() => {
              onClose();
              onManageBoards?.();
            }}
            className="flex h-[30px] cursor-pointer items-center justify-center gap-1.5 rounded-control bg-group/70 px-2 text-[12px] font-medium text-fg-muted transition-colors hover:bg-group hover:text-fg"
          >
            <LayoutGridIcon size={13} />
            <span className="truncate">{t.environment.manageConfigs}</span>
          </button>
          <button
            type="button"
            onClick={() => {
              onClose();
              onImportBoard?.();
            }}
            className="flex h-[30px] cursor-pointer items-center justify-center gap-1.5 rounded-control bg-group/70 px-2 text-[12px] font-medium text-fg-muted transition-colors hover:bg-group hover:text-fg"
          >
            <UploadIcon size={13} />
            <span className="truncate">{t.environment.importConfig}</span>
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
