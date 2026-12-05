import { homeBoardLockBlocksEdit } from "@/components/board/homeBoardLock";
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  CloudIcon,
  EditIcon,
  LayoutGridIcon,
  LockIcon,
  PlusIcon,
  SettingsIcon,
  UnlockIcon,
  UploadIcon,
} from "@/design-system/icons";
import { AddSectionDialog } from "@/components/board/AddSectionDialog";
import { BoardSection } from "@/components/board/BoardSection";
import {
  CopySectionToBoardDialog,
  DetachSubscriptionDialog,
  ImportBoardDialog,
  ManageBoardsDialog,
} from "@/components/board/HomeConfigDialogs";
import { HomeEditorBar } from "@/components/board/HomeEditorBar";
import { useBoardItemActions } from "@/components/board/boardActions";
import { DropIndicator } from "@/components/ui/DragHandle";
import {
  Button,
  EmptyState,
  InlineBanner,
  SpecBadge,
} from "@/components/ui/Primitives";
import { OnboardingCard } from "@/components/watch/OnboardingCard";
import {
  useBoards,
  useEnvironments,
  usePrimaryCatalog,
  useRexScriptModules,
  useSmbShares,
} from "@/data/hooks";
import { dictionaries } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import {
  boardUpdate,
  environmentUpdate,
  isTauriRuntime,
  openSettingsWindow,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { useToastStore } from "@/stores/toastStore";
import type { CatalogView } from "@/types/phase1";
import type { BoardSectionConfig, HomeBoardDto } from "@/types/phase4";

export interface HomePageProps {
  onConnectDrivemby: () => void;
  onManageDrivemby: (catalog: CatalogView) => void;
  onAddSmb: () => void;
  getScrollTop: () => number;
}

export function HomePage({
  onConnectDrivemby,
  onManageDrivemby,
  onAddSmb,
  getScrollTop,
}: HomePageProps) {
  const locale = useAppStore((s) => s.locale);
  const settingsMap = useAppStore((s) => s.settingsMap);
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);

  // Hydrate environments & boards from Tauri backend
  useEnvironments();
  const activeEnvId = useEnvironmentStore((s) => s.activeEnvironmentId);
  const environments = useEnvironmentStore((s) => s.environments);
  const boardsByEnv = useEnvironmentStore((s) => s.boardsByEnv);
  const boardEditor = useEnvironmentStore((s) => s.boardEditor);
  const upsertEnvLocal = useEnvironmentStore((s) => s.upsertEnvironmentLocal);
  const upsertBoardLocal = useEnvironmentStore((s) => s.upsertBoardLocal);
  const enterBoardEditor = useEnvironmentStore((s) => s.enterBoardEditor);
  const updateDraftBoard = useEnvironmentStore((s) => s.updateDraftBoard);
  const undoDraft = useEnvironmentStore((s) => s.undoDraft);
  const redoDraft = useEnvironmentStore((s) => s.redoDraft);
  const resetDraftToOriginal = useEnvironmentStore(
    (s) => s.resetDraftToOriginal,
  );
  const exitBoardEditor = useEnvironmentStore((s) => s.exitBoardEditor);

  useBoards(activeEnvId);

  const { catalog, isLoading: catalogLoading } = usePrimaryCatalog();
  const { data: smbShares = [] } = useSmbShares();
  const { data: modules = [] } = useRexScriptModules();

  const activeEnv =
    environments.find((e) => e.id === activeEnvId) ?? environments[0];
  const boards = boardsByEnv[activeEnvId] ?? [];
  const activeBoard: HomeBoardDto | undefined =
    boards.find((b) => b.id === activeEnv?.activeBoardId) ?? boards[0];

  const isGlobalLocked = settingsMap["interface.lockHomeBoard"]?.value === true;
  const isBoardLocked = Boolean(activeBoard?.locked) || isGlobalLocked;
  const isSubscribed = activeBoard?.sourceType === "subscribed";

  const isEditing =
    !isBoardLocked && boardEditor.active &&
    Boolean(boardEditor.draft) &&
    boardEditor.boardId === activeBoard?.id;
  const renderedBoard = isEditing ? boardEditor.draft! : activeBoard;

  // Dialog & popover states
  const [addDialogOpen, setAddDialogOpen] = useState(false);
  const [editingSection, setEditingSection] =
    useState<BoardSectionConfig | null>(null);
  const [manageDialogOpen, setManageDialogOpen] = useState(false);
  const [importDialogOpen, setImportDialogOpen] = useState(false);
  const [detachDialogOpen, setDetachDialogOpen] = useState(false);
  const [copySectionTarget, setCopySectionTarget] =
    useState<BoardSectionConfig | null>(null);
  const [savingBoard, setSavingBoard] = useState(false);

  // Locked badge explanation popover
  const lockBadgeRef = useRef<HTMLButtonElement | null>(null);
  const lockPopRef = useRef<HTMLDivElement | null>(null);
  const [lockPopOpen, setLockPopOpen] = useState(false);
  const [lockPopRect, setLockPopRect] = useState<DOMRect | null>(null);

  // Drag-and-drop section reordering state
  const [dragSectionId, setDragSectionId] = useState<string | null>(null);
  const [dropSectionTarget, setDropSectionTarget] = useState<{
    id: string;
    position: "before" | "after";
  } | null>(null);

  useEffect(() => {
    if (!lockPopOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (
        lockPopRef.current?.contains(e.target as Node) ||
        lockBadgeRef.current?.contains(e.target as Node)
      ) {
        return;
      }
      setLockPopOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setLockPopOpen(false);
    };
    window.addEventListener("mousedown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("mousedown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [lockPopOpen]);

  const actions = useBoardItemActions(getScrollTop);

  const isAuthExpired =
    Boolean(catalog) &&
    (catalog?.authState === "password_invalid" ||
      catalog?.authState === "needs_login");

  const hasEnabledRexScript = useMemo(
    () => modules.some((m) => !m.isDisabled),
    [modules],
  );
  const boardHasNonDrivemby = useMemo(
    () =>
      (renderedBoard?.sections ?? []).some(
        (s) => s.visible && s.source.kind !== "drivemby",
      ),
    [renderedBoard?.sections],
  );

  // Switch active board inside current environment
  const handleSelectBoard = (board: HomeBoardDto) => {
    if (!activeEnv || board.id === activeBoard?.id) return;
    if (isEditing) exitBoardEditor();
    upsertEnvLocal({ ...activeEnv, activeBoardId: board.id });
    if (isTauriRuntime()) {
      void environmentUpdate({
        id: activeEnv.id,
        activeBoardId: board.id,
        expectedRev: activeEnv.rev,
      })
        .then((updated) => upsertEnvLocal(updated))
        .catch(() => {});
    }
  };

  const handleStartEdit = () => {
    if (homeBoardLockBlocksEdit()) return;
    if (!activeBoard) return;
    if (isSubscribed) {
      setDetachDialogOpen(true);
      return;
    }
    if (isBoardLocked) {
      setLockPopRect(lockBadgeRef.current?.getBoundingClientRect() ?? null);
      setLockPopOpen(true);
      return;
    }
    enterBoardEditor(activeBoard);
  };

  const handleUnlockBoardTemp = async () => {
    if (homeBoardLockBlocksEdit()) return;
    setLockPopOpen(false);
    if (!activeBoard || !activeBoard.locked) return;
    try {
      const updated = await boardUpdate({
        boardId: activeBoard.id,
        locked: false,
        expectedRev: activeBoard.rev,
      });
      upsertBoardLocal({ ...activeBoard, ...updated, locked: false });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    }
  };

  const handleSaveDraft = async () => {
    if (homeBoardLockBlocksEdit()) return;
    if (!boardEditor.draft || !activeBoard) return;
    setSavingBoard(true);
    try {
      const updated = await boardUpdate({
        boardId: boardEditor.draft.id,
        name: boardEditor.draft.name,
        sections: boardEditor.draft.sections,
        expectedRev: activeBoard.rev,
      });
      upsertBoardLocal({
        ...boardEditor.draft,
        ...updated,
        name: boardEditor.draft.name,
        sections: boardEditor.draft.sections,
      });
      exitBoardEditor();
      pushToast({ message: t.board.editor.savedToast, tone: "success" });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setSavingBoard(false);
    }
  };

  // Draft section mutations
  const handleUpdateSection = (
    sectionId: string,
    patch: Partial<BoardSectionConfig>,
  ) => {
    updateDraftBoard((draft) => ({
      ...draft,
      sections: draft.sections.map((s) =>
        s.sectionId === sectionId ? { ...s, ...patch } : s,
      ),
    }));
  };

  const handleAddOrUpdateSection = (sec: BoardSectionConfig) => {
    updateDraftBoard((draft) => {
      const exists = draft.sections.some((s) => s.sectionId === sec.sectionId);
      return {
        ...draft,
        sections: exists
          ? draft.sections.map((s) => (s.sectionId === sec.sectionId ? sec : s))
          : [...draft.sections, sec],
      };
    });
  };

  const handleDuplicateSection = (sec: BoardSectionConfig) => {
    const clone: BoardSectionConfig = {
      ...JSON.parse(JSON.stringify(sec)),
      sectionId: `sec-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
      title: `${sec.title} (2)`,
    };
    updateDraftBoard((draft) => {
      const idx = draft.sections.findIndex((s) => s.sectionId === sec.sectionId);
      const next = [...draft.sections];
      next.splice(idx >= 0 ? idx + 1 : next.length, 0, clone);
      return { ...draft, sections: next };
    });
  };

  const handleDeleteSection = (sectionId: string) => {
    updateDraftBoard((draft) => ({
      ...draft,
      sections: draft.sections.filter((s) => s.sectionId !== sectionId),
    }));
  };

  const handleMoveSection = (sectionId: string, delta: -1 | 1) => {
    updateDraftBoard((draft) => {
      const idx = draft.sections.findIndex((s) => s.sectionId === sectionId);
      const target = idx + delta;
      if (idx < 0 || target < 0 || target >= draft.sections.length) return draft;
      const next = [...draft.sections];
      const [moved] = next.splice(idx, 1);
      next.splice(target, 0, moved);
      return { ...draft, sections: next };
    });
  };

  const handleReorderDrop = (
    dragId: string,
    overId: string,
    position: "before" | "after",
  ) => {
    if (dragId === overId) return;
    updateDraftBoard((draft) => {
      const next = [...draft.sections];
      const fromIdx = next.findIndex((s) => s.sectionId === dragId);
      if (fromIdx < 0) return draft;
      const [moved] = next.splice(fromIdx, 1);
      const toIdx = next.findIndex((s) => s.sectionId === overId);
      if (toIdx < 0) return draft;
      next.splice(position === "after" ? toIdx + 1 : toIdx, 0, moved);
      return { ...draft, sections: next };
    });
  };

  // No catalog AND no plugin data -> preserve Onboarding Hero Card (§6.2)
  const showFullOnboarding =
    !catalogLoading &&
    !catalog &&
    !hasEnabledRexScript &&
    !boardHasNonDrivemby &&
    !isEditing;

  if (showFullOnboarding) {
    return (
      <div className="rex-page-pad mx-auto max-w-[1160px] py-6">
        <OnboardingCard
          hasSmbOnly={smbShares.length > 0}
          onConnectDrivemby={onConnectDrivemby}
          onAddSmb={onAddSmb}
        />
      </div>
    );
  }

  const sections = renderedBoard?.sections ?? [];

  return (
    <div className="pb-10">
      {/* Sticky 52px Draft Editor Bar when editing */}
      {isEditing && boardEditor.draft ? (
        <HomeEditorBar
          boardName={boardEditor.draft.name}
          dirty={boardEditor.dirty}
          canUndo={boardEditor.undoStack.length > 0}
          canRedo={boardEditor.redoStack.length > 0}
          saving={savingBoard}
          onRename={(nextName) =>
            updateDraftBoard((d) => ({ ...d, name: nextName }))
          }
          onAddSection={() => {
            setEditingSection(null);
            setAddDialogOpen(true);
          }}
          onUndo={undoDraft}
          onRedo={redoDraft}
          onResetOriginal={resetDraftToOriginal}
          onCancel={exitBoardEditor}
          onSave={() => void handleSaveDraft()}
        />
      ) : (
        /* Normal mode Home Board Multi-Config Bar (§3.2) */
        <div
          data-testid="home-board-bar"
          className="rex-page-pad flex flex-wrap items-center justify-between gap-3 pt-5 pb-2"
        >
          {/* Left: Board switcher pills */}
          <div className="flex min-w-0 flex-wrap items-center gap-1.5">
            {boards.map((board) => {
              const active = board.id === activeBoard?.id;
              return (
                <button
                  key={board.id}
                  type="button"
                  data-testid={`home-board-pill-${board.id}`}
                  onClick={() => handleSelectBoard(board)}
                  className={`inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-full px-3.5 text-[14px] font-medium transition-colors duration-[140ms] ${
                    active
                      ? "bg-accent-soft text-accent font-semibold"
                      : "border border-line bg-surface text-fg-muted hover:border-line-strong hover:text-fg"
                  }`}
                >
                  <span className="max-w-[160px] truncate">{board.name}</span>
                  {board.sourceType === "subscribed" && (
                    <CloudIcon size={13} className="shrink-0 opacity-80" />
                  )}
                  {(board.locked || isGlobalLocked) && (
                    <LockIcon size={12} className="shrink-0 opacity-80" />
                  )}
                </button>
              );
            })}
          </div>

          {/* Right: Lock / Subscribed / Edit / Manage / Import controls */}
          <div className="flex shrink-0 flex-wrap items-center gap-2">
            {isSubscribed && (
              <>
                <SpecBadge tone="accent">
                  <CloudIcon size={11} className="mr-1" />
                  {t.board.editor.subscribedBadge}
                </SpecBadge>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => setDetachDialogOpen(true)}
                  data-testid="home-detach-sub-btn"
                >
                  {t.board.editor.detachBtn}
                </Button>
              </>
            )}

            {!isSubscribed && isBoardLocked && (
              <button
                ref={lockBadgeRef}
                type="button"
                data-testid="home-locked-badge"
                onClick={() => {
                  setLockPopRect(
                    lockBadgeRef.current?.getBoundingClientRect() ?? null,
                  );
                  setLockPopOpen((v) => !v);
                }}
                className="inline-flex h-8 cursor-pointer items-center gap-1.5 rounded-control border border-line bg-surface px-2.5 text-[12px] font-medium text-fg-muted transition-colors hover:border-line-strong hover:text-fg"
              >
                <LockIcon size={13} />
                <span>{t.board.editor.lockedBadge}</span>
              </button>
            )}

            {!isSubscribed && !isBoardLocked && (
              <Button
                variant="secondary"
                size="sm"
                leftIcon={<EditIcon size={14} />}
                onClick={handleStartEdit}
                data-testid="home-edit-btn"
              >
                {t.board.editor.editHome}
              </Button>
            )}

            <Button
              variant="ghost"
              size="sm"
              leftIcon={<LayoutGridIcon size={14} />}
              onClick={() => setManageDialogOpen(true)}
              data-testid="home-manage-boards-btn"
            >
              {t.board.editor.manageConfigs}
            </Button>

            <Button
              variant="ghost"
              size="sm"
              leftIcon={<UploadIcon size={14} />}
              onClick={() => setImportDialogOpen(true)}
              data-testid="home-import-board-btn"
            >
              {t.environment.importConfig}
            </Button>
          </div>
        </div>
      )}

      {/* Auth expired banner */}
      {isAuthExpired && catalog && (
        <div className="rex-page-pad mt-4">
          <InlineBanner
            tone="danger"
            action={
              <Button
                variant="primary"
                size="sm"
                onClick={() => onManageDrivemby(catalog)}
              >
                {t.library.drivemby.reauth}
              </Button>
            }
          >
            {t.library.drivemby.authExpiredBanner}
          </InlineBanner>
        </div>
      )}

      {/* Compact Connect Drivemby banner if plugins exist without Drivemby */}
      {!catalogLoading && !catalog && (hasEnabledRexScript || boardHasNonDrivemby) && (
        <div className="rex-page-pad mt-4">
          <InlineBanner
            tone="info"
            action={
              <Button variant="primary" size="sm" onClick={onConnectDrivemby}>
                {t.home.onboarding.cta}
              </Button>
            }
          >
            {t.home.onboarding.desc}
          </InlineBanner>
        </div>
      )}

      {/* Board Sections List (32px vertical spacing, §3.1) */}
      <div className="mt-4 space-y-8">
        {sections.length === 0 ? (
          <div className="rex-page-pad py-10">
            <EmptyState
              title={t.board.editor.emptySection}
              description={t.board.addDialog.title}
              actions={
                <Button
                  variant="primary"
                  size="sm"
                  leftIcon={<PlusIcon size={14} />}
                  onClick={() => {
                    if (!isEditing && activeBoard && !isBoardLocked && !isSubscribed) {
                      enterBoardEditor(activeBoard);
                    }
                    setEditingSection(null);
                    setAddDialogOpen(true);
                  }}
                >
                  {t.board.editor.addSection}
                </Button>
              }
            />
          </div>
        ) : (
          sections.map((section) => {
            const isDragging = dragSectionId === section.sectionId;
            const showBefore =
              dropSectionTarget?.id === section.sectionId &&
              dropSectionTarget.position === "before";
            const showAfter =
              dropSectionTarget?.id === section.sectionId &&
              dropSectionTarget.position === "after";

            return (
              <div key={section.sectionId}>
                {showBefore && <DropIndicator className="mx-5" />}
                <BoardSection
                  section={section}
                  editMode={isEditing}
                  isDragging={isDragging}
                  busyItemId={actions.busyItemId}
                  onOpenItem={actions.handleOpenItem}
                  onPlayItem={(it, fromStart) =>
                    void actions.handlePlayItem(it, fromStart)
                  }
                  onOpenSectionAll={actions.handleOpenSectionAll}
                  onHideFromResume={actions.handleHideFromResume}
                  onMarkPlayed={actions.handleMarkPlayed}
                  onToggleWatchlist={actions.handleToggleWatchlist}
                  onToggleFavorite={actions.handleToggleFavorite}
                  onUpdateSection={(patch) =>
                    handleUpdateSection(section.sectionId, patch)
                  }
                  onConfigureSource={(sec) => {
                    setEditingSection(sec);
                    setAddDialogOpen(true);
                  }}
                  onDuplicateSection={handleDuplicateSection}
                  onCopyToOtherBoard={(sec) => setCopySectionTarget(sec)}
                  onDeleteSection={handleDeleteSection}
                  onKeyboardMove={(d) =>
                    handleMoveSection(section.sectionId, d)
                  }
                  onDragStart={(e) => {
                    setDragSectionId(section.sectionId);
                    e.dataTransfer.effectAllowed = "move";
                    e.dataTransfer.setData("text/plain", section.sectionId);
                  }}
                  onDragOver={(e) => {
                    if (
                      !dragSectionId ||
                      dragSectionId === section.sectionId
                    ) {
                      return;
                    }
                    e.preventDefault();
                    const rect = (
                      e.currentTarget as HTMLElement
                    ).getBoundingClientRect();
                    const position =
                      e.clientY < rect.top + rect.height / 2
                        ? "before"
                        : "after";
                    setDropSectionTarget({ id: section.sectionId, position });
                  }}
                  onDrop={(e) => {
                    e.preventDefault();
                    if (dragSectionId && dragSectionId !== section.sectionId) {
                      const pos =
                        dropSectionTarget?.id === section.sectionId
                          ? dropSectionTarget.position
                          : "before";
                      handleReorderDrop(dragSectionId, section.sectionId, pos);
                    }
                    setDragSectionId(null);
                    setDropSectionTarget(null);
                  }}
                  onDragEnd={() => {
                    setDragSectionId(null);
                    setDropSectionTarget(null);
                  }}
                />
                {showAfter && <DropIndicator className="mx-5" />}
              </div>
            );
          })
        )}
      </div>

      {/* Locked Popover (§3.2) */}
      {lockPopOpen &&
        lockPopRect &&
        createPortal(
          <div
            ref={lockPopRef}
            role="dialog"
            className="rex-glass rex-popover-in fixed z-[75] w-[264px] rounded-card p-3.5 text-fg"
            style={{
              left: Math.min(
                window.innerWidth - 280,
                Math.max(12, lockPopRect.right - 264),
              ),
              top: lockPopRect.bottom + 8,
            }}
          >
            <div className="text-[14px] font-semibold text-fg">
              {t.board.editor.lockedBadge}
            </div>
            <p className="mt-1 text-[12px] leading-[18px] text-fg-muted">
              {t.board.editor.lockedHint}
            </p>
            <div className="mt-3 flex flex-col gap-1.5">
              {!isGlobalLocked && activeBoard?.locked && (
                <Button
                  variant="primary"
                  size="sm"
                  leftIcon={<UnlockIcon size={14} />}
                  onClick={() => void handleUnlockBoardTemp()}
                >
                  {t.board.editor.unlockTemp}
                </Button>
              )}
              <Button
                variant="secondary"
                size="sm"
                leftIcon={<SettingsIcon size={14} />}
                onClick={() => {
                  setLockPopOpen(false);
                  void openSettingsWindow("interface");
                }}
              >
                {t.board.editor.gotoInterfaceUnlock}
              </Button>
            </div>
          </div>,
          document.body,
        )}

      {/* Dialogs */}
      <AddSectionDialog
        open={addDialogOpen && !isBoardLocked}
        editingSection={editingSection}
        onClose={() => {
          setAddDialogOpen(false);
          setEditingSection(null);
        }}
        onConfirm={handleAddOrUpdateSection}
      />

      <ManageBoardsDialog
        open={manageDialogOpen}
        onClose={() => setManageDialogOpen(false)}
        onOpenImport={() => setImportDialogOpen(true)}
      />

      <ImportBoardDialog
        open={importDialogOpen}
        onClose={() => setImportDialogOpen(false)}
      />

      <DetachSubscriptionDialog
        open={detachDialogOpen}
        board={activeBoard ?? null}
        onClose={() => setDetachDialogOpen(false)}
        onDetached={(detached) => enterBoardEditor(detached)}
      />

      <CopySectionToBoardDialog
        open={Boolean(copySectionTarget)}
        section={copySectionTarget}
        currentBoardId={activeBoard?.id ?? ""}
        onClose={() => setCopySectionTarget(null)}
      />
    </div>
  );
}
