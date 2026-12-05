import { useState } from "react";
import {
  PlusIcon,
  RedoIcon,
  RotateCcwIcon,
  UndoIcon,
} from "@/design-system/icons";
import { Dialog } from "@/components/ui/Dialog";
import { Button, IconButton } from "@/components/ui/Primitives";
import { dictionaries, fmt } from "@/i18n";
import { useAppStore } from "@/stores/appStore";

export interface HomeEditorBarProps {
  boardName: string;
  dirty: boolean;
  canUndo: boolean;
  canRedo: boolean;
  saving?: boolean;
  onRename: (nextName: string) => void;
  onAddSection: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onResetOriginal: () => void;
  onCancel: () => void;
  onSave: () => void;
}

/**
 * 52px sticky Home Board draft editor control bar (Phase 4 UI/UX Spec §3.2):
 * Inline board rename, unsaved dot, Add Section, Undo/Redo, Reset Original,
 * Cancel (with discard confirm when dirty), and Save (atomic `boardUpdate`).
 */
export function HomeEditorBar({
  boardName,
  dirty,
  canUndo,
  canRedo,
  saving = false,
  onRename,
  onAddSection,
  onUndo,
  onRedo,
  onResetOriginal,
  onCancel,
  onSave,
}: HomeEditorBarProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];

  const [editingName, setEditingName] = useState(false);
  const [nameInput, setNameInput] = useState(boardName);
  const [discardDialogOpen, setDiscardDialogOpen] = useState(false);

  const commitName = () => {
    const trimmed = nameInput.trim();
    if (trimmed && trimmed !== boardName) {
      onRename(trimmed);
    } else {
      setNameInput(boardName);
    }
    setEditingName(false);
  };

  return (
    <>
      <div
        data-testid="home-editor-bar"
        className="sticky top-0 z-30 flex min-h-[52px] flex-wrap items-center justify-between gap-3 border-b border-accent/40 bg-surface px-5 py-2"
      >
        {/* Left: inline editable board name + unsaved dot */}
        <div className="flex min-w-0 items-center gap-2.5">
          {editingName ? (
            <input
              type="text"
              value={nameInput}
              autoFocus
              maxLength={40}
              onChange={(e) => setNameInput(e.target.value)}
              onBlur={commitName}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  commitName();
                } else if (e.key === "Escape") {
                  e.preventDefault();
                  setNameInput(boardName);
                  setEditingName(false);
                }
              }}
              className="h-8 w-[200px] rounded-control border border-accent bg-page px-2.5 text-[14px] font-semibold text-fg focus:outline-none"
            />
          ) : (
            <button
              type="button"
              onClick={() => {
                setNameInput(boardName);
                setEditingName(true);
              }}
              title={t.common.edit}
              className="max-w-[260px] cursor-pointer truncate rounded-control px-1.5 py-1 text-left text-[14px] font-semibold text-fg transition-colors hover:bg-group"
            >
              {fmt(t.board.editor.editingTitle, { name: boardName })}
            </button>
          )}

          {dirty && (
            <span
              data-testid="home-editor-dirty-dot"
              className="inline-flex items-center gap-1.5 rounded-full bg-warning-soft px-2 py-0.5 text-[12px] font-medium text-warning"
            >
              <span className="h-1.5 w-1.5 rounded-full bg-warning" />
              <span>{t.board.editor.unsavedDot}</span>
            </span>
          )}
        </div>

        {/* Right: Actions */}
        <div className="flex flex-wrap items-center gap-1.5">
          <Button
            variant="primary"
            size="sm"
            leftIcon={<PlusIcon size={14} />}
            onClick={onAddSection}
            data-testid="home-editor-add-section"
          >
            {t.board.editor.addSection}
          </Button>

          <div className="mx-1 h-4 w-[1px] bg-line" />

          <IconButton
            label={t.board.editor.undo}
            size="sm"
            variant="ghost"
            disabled={!canUndo || saving}
            onClick={onUndo}
            data-testid="home-editor-undo"
          >
            <UndoIcon size={15} />
          </IconButton>

          <IconButton
            label={t.board.editor.redo}
            size="sm"
            variant="ghost"
            disabled={!canRedo || saving}
            onClick={onRedo}
            data-testid="home-editor-redo"
          >
            <RedoIcon size={15} />
          </IconButton>

          <Button
            variant="ghost"
            size="sm"
            leftIcon={<RotateCcwIcon size={14} />}
            disabled={!dirty || saving}
            onClick={onResetOriginal}
          >
            {t.board.editor.resetOriginal}
          </Button>

          <Button
            variant="ghost"
            size="sm"
            disabled={saving}
            onClick={() => {
              if (dirty) {
                setDiscardDialogOpen(true);
              } else {
                onCancel();
              }
            }}
            data-testid="home-editor-cancel"
          >
            {t.common.cancel}
          </Button>

          <Button
            variant="primary"
            size="sm"
            loading={saving}
            onClick={onSave}
            data-testid="home-editor-save"
          >
            {t.board.editor.saveChanges}
          </Button>
        </div>
      </div>

      {/* Discard unsaved changes confirmation */}
      <Dialog
        open={discardDialogOpen}
        onClose={() => setDiscardDialogOpen(false)}
        title={t.board.editor.discardTitle}
        subtitle={t.board.editor.discardDesc}
        width={420}
        footer={
          <>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => setDiscardDialogOpen(false)}
            >
              {t.common.cancel}
            </Button>
            <Button
              variant="danger"
              size="sm"
              onClick={() => {
                setDiscardDialogOpen(false);
                onCancel();
              }}
              data-testid="home-editor-discard-confirm"
            >
              {t.board.editor.discardConfirm}
            </Button>
          </>
        }
      >
        <div className="text-[12px] text-fg-muted">
          {fmt(t.board.editor.editingTitle, { name: boardName })}
        </div>
      </Dialog>
    </>
  );
}
