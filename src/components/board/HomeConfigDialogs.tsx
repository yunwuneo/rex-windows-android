import { homeBoardLockBlocksEdit } from "@/components/board/homeBoardLock";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangleIcon,
  CloudIcon,
  CopyIcon,
  EditIcon,
  FileJsonIcon,
  LayoutGridIcon,
  LockIcon,
  PlusIcon,
  RefreshIcon,
  TrashIcon,
  UnlockIcon,
  UploadIcon,
} from "@/design-system/icons";
import {
  BOARD_STYLE_VARIANTS,
  getDefaultVariantForStyle,
} from "@/components/board/adapters";
import {
  buildInitialParamValues,
  ParamForm,
} from "@/components/board/ParamForm";
import { Dialog } from "@/components/ui/Dialog";
import { DragHandle } from "@/components/ui/DragHandle";
import {
  Button,
  IconButton,
  InlineBanner,
  SegmentedControl,
  SpecBadge,
  TextField,
} from "@/components/ui/Primitives";
import { Select } from "@/components/ui/Select";
import { useRexScriptModules } from "@/data/hooks";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import {
  boardCreate,
  boardDelete,
  boardDetachSubscription,
  boardDuplicate,
  boardExport,
  boardImportJson,
  boardReorder,
  boardSubscribeUrl,
  boardSyncSubscribed,
  boardUpdate,
  isTauriRuntime,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import {
  createDefaultBoardSections,
  useEnvironmentStore,
} from "@/stores/environmentStore";
import { useToastStore } from "@/stores/toastStore";
import {
  ALL_BOARD_WIDGET_STYLES,
  type BoardSectionConfig,
  type BoardWidgetStyle,
  type HomeBoardDto,
  type RexBoardExportV1,
} from "@/types/phase4";
import type { ParamItemDto } from "@/types/rexscript";

// ============================================================================
// 1. Manage Home Boards Dialog (600px, Spec §3.2)
// ============================================================================

export function ManageBoardsDialog({
  open,
  onClose,
  onOpenImport,
}: {
  open: boolean;
  onClose: () => void;
  onOpenImport?: () => void;
}) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);

  const activeEnvId = useEnvironmentStore((s) => s.activeEnvironmentId);
  const boardsByEnv = useEnvironmentStore((s) => s.boardsByEnv);
  const upsertBoardLocal = useEnvironmentStore((s) => s.upsertBoardLocal);
  const removeBoardLocal = useEnvironmentStore((s) => s.removeBoardLocal);
  const reorderBoardsLocal = useEnvironmentStore((s) => s.reorderBoardsLocal);

  const boards = boardsByEnv[activeEnvId] ?? [];

  const [busyId, setBusyId] = useState<string | null>(null);
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameText, setRenameText] = useState("");
  const [dragId, setDragId] = useState<string | null>(null);

  const triggerDownload = (filename: string, data: RexBoardExportV1) => {
    const blob = new Blob([JSON.stringify(data, null, 2)], {
      type: "application/json",
    });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
  };

  const handleCreate = async (withDefault: boolean) => {
    if (homeBoardLockBlocksEdit()) return;
    setBusyId("create");
    try {
      const name = `${t.nav.home} ${boards.length + 1}`;
      const sections = withDefault ? createDefaultBoardSections() : [];
      const created = await boardCreate({
        environmentId: activeEnvId,
        name,
        sections,
      });
      upsertBoardLocal(created);
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusyId(null);
    }
  };

  const handleCommitRename = async (board: HomeBoardDto) => {
    if (homeBoardLockBlocksEdit()) return;
    const trimmed = renameText.trim();
    setRenamingId(null);
    if (!trimmed || trimmed === board.name) return;
    setBusyId(board.id);
    try {
      const updated = await boardUpdate({
        boardId: board.id,
        name: trimmed,
        expectedRev: board.rev,
      });
      upsertBoardLocal({ ...board, ...updated, name: trimmed });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusyId(null);
    }
  };

  const handleToggleLock = async (board: HomeBoardDto) => {
    if (homeBoardLockBlocksEdit()) return;
    setBusyId(board.id);
    try {
      const updated = await boardUpdate({
        boardId: board.id,
        locked: !board.locked,
        expectedRev: board.rev,
      });
      upsertBoardLocal({ ...board, ...updated, locked: !board.locked });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusyId(null);
    }
  };

  const handleDuplicate = async (board: HomeBoardDto) => {
    if (homeBoardLockBlocksEdit()) return;
    setBusyId(board.id);
    try {
      if (isTauriRuntime()) {
        const dup = await boardDuplicate(board.id, activeEnvId);
        upsertBoardLocal(dup);
      } else {
        const dup = await boardCreate({
          environmentId: activeEnvId,
          name: `${board.name} (Copy)`,
          sections: JSON.parse(JSON.stringify(board.sections)),
        });
        upsertBoardLocal(dup);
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

  const handleExport = async (board: HomeBoardDto) => {
    setBusyId(board.id);
    try {
      const payload: RexBoardExportV1 = isTauriRuntime()
        ? await boardExport(board.id)
        : {
            schemaVersion: 1,
            exportedAt: Date.now(),
            board: {
              name: board.name,
              sections: board.sections,
            },
          };
      const safeName = board.name.replace(/[\\/:*?"<>|]+/g, "_") || "home";
      triggerDownload(`${safeName}.rex-home.json`, payload);
      pushToast({ message: t.board.manageDialog.exportedToast, tone: "success" });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusyId(null);
    }
  };

  const handleSync = async (board: HomeBoardDto) => {
    if (homeBoardLockBlocksEdit()) return;
    setBusyId(board.id);
    try {
      const synced = await boardSyncSubscribed(board.id);
      upsertBoardLocal(synced);
      pushToast({ message: t.board.manageDialog.syncedToast, tone: "success" });
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusyId(null);
    }
  };

  const handleDelete = async (board: HomeBoardDto) => {
    if (homeBoardLockBlocksEdit()) return;
    if (boards.length <= 1) return;
    setBusyId(board.id);
    try {
      await boardDelete(board.id);
      removeBoardLocal(activeEnvId, board.id);
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusyId(null);
    }
  };

  const commitOrder = (orderedIds: string[]) => {
    if (homeBoardLockBlocksEdit()) return;
    reorderBoardsLocal(activeEnvId, orderedIds);
    void boardReorder(activeEnvId, orderedIds).catch(() => {});
  };

  const moveBoard = (boardId: string, delta: -1 | 1) => {
    const idx = boards.findIndex((b) => b.id === boardId);
    const target = idx + delta;
    if (idx < 0 || target < 0 || target >= boards.length) return;
    const ids = boards.map((b) => b.id);
    const [moved] = ids.splice(idx, 1);
    ids.splice(target, 0, moved);
    commitOrder(ids);
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      title={t.board.manageDialog.title}
      width={600}
      footer={
        <>
          <div className="flex flex-wrap items-center gap-2">
            <Button
              variant="secondary"
              size="sm"
              leftIcon={<PlusIcon size={14} />}
              loading={busyId === "create"}
              onClick={() => void handleCreate(true)}
            >
              {t.board.manageDialog.newDefault}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              loading={busyId === "create"}
              onClick={() => void handleCreate(false)}
            >
              {t.board.manageDialog.newBlank}
            </Button>
            {onOpenImport && (
              <Button
                variant="ghost"
                size="sm"
                leftIcon={<UploadIcon size={14} />}
                onClick={() => {
                  onClose();
                  onOpenImport();
                }}
              >
                {t.environment.importConfig}
              </Button>
            )}
          </div>
          <Button variant="primary" size="sm" onClick={onClose}>
            {t.common.done}
          </Button>
        </>
      }
    >
      <div className="space-y-2">
        {boards.map((board) => {
          const isSub = board.sourceType === "subscribed";
          const isRenaming = renamingId === board.id;
          return (
            <div
              key={board.id}
              draggable
              onDragStart={() => setDragId(board.id)}
              onDragOver={(e) => {
                if (dragId && dragId !== board.id) e.preventDefault();
              }}
              onDrop={(e) => {
                e.preventDefault();
                if (!dragId || dragId === board.id) return;
                const ids = boards.map((b) => b.id);
                const from = ids.indexOf(dragId);
                const to = ids.indexOf(board.id);
                if (from >= 0 && to >= 0) {
                  const [moved] = ids.splice(from, 1);
                  ids.splice(to, 0, moved);
                  commitOrder(ids);
                }
                setDragId(null);
              }}
              onDragEnd={() => setDragId(null)}
              className="flex items-center justify-between gap-3 rounded-card border border-line bg-surface px-3 py-2.5"
            >
              <div className="flex min-w-0 flex-1 items-center gap-2.5">
                <DragHandle
                  itemLabel={board.name}
                  announcements={t.sidebar.dragAnnouncements}
                  onKeyboardMove={(d) => moveBoard(board.id, d)}
                />

                <div className="min-w-0 flex-1">
                  {isRenaming ? (
                    <input
                      type="text"
                      value={renameText}
                      autoFocus
                      onChange={(e) => setRenameText(e.target.value)}
                      onBlur={() => void handleCommitRename(board)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") void handleCommitRename(board);
                        else if (e.key === "Escape") setRenamingId(null);
                      }}
                      className="h-7 w-full rounded-control border border-accent bg-page px-2 text-[14px] font-semibold text-fg focus:outline-none"
                    />
                  ) : (
                    <div className="flex items-center gap-2">
                      <span className="truncate text-[14px] font-semibold text-fg">
                        {board.name}
                      </span>
                      {isSub && (
                        <SpecBadge tone="accent">
                          <CloudIcon size={11} className="mr-1" />
                          {t.board.editor.subscribedBadge}
                        </SpecBadge>
                      )}
                      {board.locked && (
                        <SpecBadge>{t.board.editor.lockedBadge}</SpecBadge>
                      )}
                    </div>
                  )}
                  <div className="mt-0.5 text-[12px] text-fg-muted tabular-nums">
                    {fmt(t.board.manageDialog.sectionsCount, {
                      count: board.sections.length,
                    })}
                  </div>
                </div>
              </div>

              <div className="flex shrink-0 items-center gap-1">
                {isSub && (
                  <IconButton
                    label={t.board.manageDialog.syncNow}
                    size="sm"
                    disabled={busyId === board.id}
                    onClick={() => void handleSync(board)}
                  >
                    <RefreshIcon size={14} />
                  </IconButton>
                )}
                <IconButton
                  label={t.board.manageDialog.rename}
                  size="sm"
                  disabled={busyId === board.id || isSub}
                  onClick={() => {
                    setRenamingId(board.id);
                    setRenameText(board.name);
                  }}
                >
                  <EditIcon size={14} />
                </IconButton>
                <IconButton
                  label={t.board.manageDialog.duplicate}
                  size="sm"
                  disabled={busyId === board.id}
                  onClick={() => void handleDuplicate(board)}
                >
                  <CopyIcon size={14} />
                </IconButton>
                <IconButton
                  label={
                    board.locked
                      ? t.board.manageDialog.unlock
                      : t.board.manageDialog.lock
                  }
                  size="sm"
                  disabled={busyId === board.id || isSub}
                  onClick={() => void handleToggleLock(board)}
                >
                  {board.locked ? (
                    <UnlockIcon size={14} />
                  ) : (
                    <LockIcon size={14} />
                  )}
                </IconButton>
                <IconButton
                  label={t.board.manageDialog.exportJson}
                  size="sm"
                  disabled={busyId === board.id}
                  onClick={() => void handleExport(board)}
                >
                  <FileJsonIcon size={14} />
                </IconButton>
                <IconButton
                  label={
                    boards.length <= 1
                      ? t.board.manageDialog.cannotDeleteLast
                      : t.board.manageDialog.delete
                  }
                  size="sm"
                  disabled={busyId === board.id || boards.length <= 1}
                  onClick={() => void handleDelete(board)}
                >
                  <TrashIcon size={14} className="text-danger" />
                </IconButton>
              </div>
            </div>
          );
        })}
      </div>
    </Dialog>
  );
}

// ============================================================================
// 2. Import Home Board Dialog (520px, JSON + Remote Subscription URL, §3.2)
// ============================================================================

interface JsonValidationResult {
  valid: boolean;
  error?: string;
  boardName?: string;
  sections?: BoardSectionConfig[];
  missingWidgets: string[];
}

function validateBoardJson(
  raw: string,
  installedWidgetIds: Set<string>,
  errorsExtra: (typeof dictionaries)["zh-Hans"]["errorsExtra"],
): JsonValidationResult {
  if (!raw.trim()) {
    return { valid: false, missingWidgets: [] };
  }
  if (raw.length > 512 * 1024) {
    return {
      valid: false,
      error: errorsExtra.boardImportTooLarge,
      missingWidgets: [],
    };
  }
  if (raw.includes("__proto__") || raw.includes("constructor")) {
    return {
      valid: false,
      error: errorsExtra.boardPrototypePollution,
      missingWidgets: [],
    };
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch (e) {
    return {
      valid: false,
      error: e instanceof Error ? e.message : errorsExtra.boardInvalidSchema,
      missingWidgets: [],
    };
  }

  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    return {
      valid: false,
      error: errorsExtra.boardInvalidSchema,
      missingWidgets: [],
    };
  }
  const obj = parsed as Record<string, unknown>;
  if (obj.schemaVersion !== undefined && obj.schemaVersion !== 1) {
    return {
      valid: false,
      error: errorsExtra.boardUnsupportedVersion,
      missingWidgets: [],
    };
  }

  const boardObj =
    obj.board && typeof obj.board === "object"
      ? (obj.board as Record<string, unknown>)
      : obj;
  const sectionsRaw = boardObj.sections;
  if (!Array.isArray(sectionsRaw)) {
    return {
      valid: false,
      error: errorsExtra.boardInvalidSchema,
      missingWidgets: [],
    };
  }

  const validStyles = new Set<string>(ALL_BOARD_WIDGET_STYLES);
  const missing = new Set<string>();
  const sections: BoardSectionConfig[] = [];

  for (let i = 0; i < sectionsRaw.length; i++) {
    const s = sectionsRaw[i] as Record<string, unknown> | null;
    if (
      !s ||
      typeof s !== "object" ||
      typeof s.title !== "string" ||
      typeof s.style !== "string" ||
      !validStyles.has(s.style) ||
      !s.source ||
      typeof s.source !== "object"
    ) {
      return {
        valid: false,
        error: `${errorsExtra.boardInvalidSchema} (sections[${i}])`,
        missingWidgets: [],
      };
    }
    const src = s.source as Record<string, unknown>;
    if (src.kind === "rexscript" && typeof src.widgetId === "string") {
      if (!installedWidgetIds.has(src.widgetId)) {
        missing.add(src.widgetId);
      }
    }
    sections.push(s as unknown as BoardSectionConfig);
  }

  return {
    valid: true,
    boardName: typeof boardObj.name === "string" ? boardObj.name : "Imported",
    sections,
    missingWidgets: Array.from(missing),
  };
}

export function ImportBoardDialog({
  open,
  onClose,
}: {
  open: boolean;
  onClose: () => void;
}) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);

  const activeEnvId = useEnvironmentStore((s) => s.activeEnvironmentId);
  const upsertBoardLocal = useEnvironmentStore((s) => s.upsertBoardLocal);
  const { data: modules = [] } = useRexScriptModules();

  const [tab, setTab] = useState<"json" | "url">("json");
  const [rawJson, setRawJson] = useState("");
  const [url, setUrl] = useState("");
  const [subName, setSubName] = useState("");
  const [busy, setBusy] = useState(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (open) {
      setRawJson("");
      setUrl("");
      setSubName("");
      setTab("json");
    }
  }, [open]);

  const installedWidgetIds = useMemo(
    () => new Set(modules.map((m) => m.widgetId)),
    [modules],
  );

  const validation = useMemo(
    () => validateBoardJson(rawJson, installedWidgetIds, t.errorsExtra),
    [rawJson, installedWidgetIds, t.errorsExtra],
  );

  const urlValid = useMemo(() => {
    try {
      const parsed = new URL(url.trim());
      return parsed.protocol === "https:";
    } catch {
      return false;
    }
  }, [url]);

  const handleImportJson = async () => {
    if (homeBoardLockBlocksEdit()) return;
    if (!validation.valid) return;
    setBusy(true);
    try {
      const imported = isTauriRuntime()
        ? await boardImportJson(activeEnvId, rawJson)
        : await boardCreate({
            environmentId: activeEnvId,
            name: validation.boardName || "Imported",
            sections: validation.sections ?? [],
          });
      upsertBoardLocal(imported);
      pushToast({ message: t.board.importDialog.importSuccess, tone: "success" });
      onClose();
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusy(false);
    }
  };

  const handleSubscribeUrl = async () => {
    if (homeBoardLockBlocksEdit()) return;
    if (!urlValid) return;
    setBusy(true);
    try {
      const imported = await boardSubscribeUrl(
        activeEnvId,
        url.trim(),
        subName.trim() || undefined,
      );
      upsertBoardLocal(imported);
      pushToast({ message: t.board.importDialog.importSuccess, tone: "success" });
      onClose();
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      title={t.board.importDialog.title}
      width={520}
      busy={busy}
      footer={
        <>
          <Button variant="ghost" size="sm" disabled={busy} onClick={onClose}>
            {t.common.cancel}
          </Button>
          {tab === "json" ? (
            <Button
              variant="primary"
              size="sm"
              loading={busy}
              disabled={!validation.valid}
              onClick={() => void handleImportJson()}
              data-testid="import-board-submit"
            >
              {validation.missingWidgets.length > 0
                ? t.board.importDialog.importAnyway
                : t.board.importDialog.importButton}
            </Button>
          ) : (
            <Button
              variant="primary"
              size="sm"
              loading={busy}
              disabled={!urlValid}
              onClick={() => void handleSubscribeUrl()}
            >
              {t.board.importDialog.subscribeButton}
            </Button>
          )}
        </>
      }
    >
      <div className="space-y-4">
        <SegmentedControl<"json" | "url">
          fullWidth
          value={tab}
          onChange={setTab}
          options={[
            { value: "json", label: t.board.importDialog.tabJson },
            { value: "url", label: t.board.importDialog.tabUrl },
          ]}
        />

        {tab === "json" ? (
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <input
                ref={fileInputRef}
                type="file"
                accept=".json,.rex-home.json,application/json"
                className="hidden"
                onChange={(e) => {
                  const file = e.target.files?.[0];
                  if (!file) return;
                  const reader = new FileReader();
                  reader.onload = () => {
                    if (typeof reader.result === "string") {
                      setRawJson(reader.result);
                    }
                  };
                  reader.readAsText(file);
                }}
              />
              <Button
                variant="secondary"
                size="sm"
                leftIcon={<FileJsonIcon size={14} />}
                onClick={() => fileInputRef.current?.click()}
              >
                {t.board.importDialog.selectFile}
              </Button>
              {validation.valid && validation.sections && (
                <span className="text-[12px] text-fg-muted tabular-nums">
                  {validation.boardName} ·{" "}
                  {fmt(t.board.manageDialog.sectionsCount, {
                    count: validation.sections.length,
                  })}
                </span>
              )}
            </div>

            <textarea
              value={rawJson}
              onChange={(e) => setRawJson(e.target.value)}
              placeholder={t.board.importDialog.jsonPlaceholder}
              rows={8}
              className="w-full rounded-control border border-line bg-surface p-3 font-mono-code text-[12px] leading-[18px] text-fg placeholder:text-fg-subtle focus:border-accent focus:outline-none"
            />

            {validation.error && (
              <InlineBanner tone="danger">{validation.error}</InlineBanner>
            )}

            {validation.valid && validation.missingWidgets.length > 0 && (
              <InlineBanner
                tone="warning"
                icon={<AlertTriangleIcon size={16} />}
              >
                <div className="space-y-1">
                  <div>
                    {fmt(t.board.importDialog.missingModulesWarning, {
                      count: validation.missingWidgets.length,
                    })}
                  </div>
                  <div className="flex flex-wrap gap-1">
                    {validation.missingWidgets.map((wid) => (
                      <SpecBadge key={wid} tone="warning">
                        {wid}
                      </SpecBadge>
                    ))}
                  </div>
                </div>
              </InlineBanner>
            )}
          </div>
        ) : (
          <div className="space-y-3">
            <TextField
              label={t.board.importDialog.urlLabel}
              value={url}
              placeholder={t.board.importDialog.urlPlaceholder}
              onChange={(e) => setUrl(e.target.value)}
            />
            <TextField
              label={t.board.importDialog.nameLabel}
              value={subName}
              placeholder={t.board.importDialog.namePlaceholder}
              onChange={(e) => setSubName(e.target.value)}
            />
          </div>
        )}
      </div>
    </Dialog>
  );
}

// ============================================================================
// 3. Detach Subscribed Board Confirmation Dialog (440px, Spec §3.2)
// ============================================================================

export function DetachSubscriptionDialog({
  open,
  board,
  onClose,
  onDetached,
}: {
  open: boolean;
  board: HomeBoardDto | null;
  onClose: () => void;
  onDetached: (detached: HomeBoardDto) => void;
}) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);
  const upsertBoardLocal = useEnvironmentStore((s) => s.upsertBoardLocal);
  const [busy, setBusy] = useState(false);

  const handleConfirm = async () => {
    if (homeBoardLockBlocksEdit()) return;
    if (!board) return;
    setBusy(true);
    try {
      const detached: HomeBoardDto = isTauriRuntime()
        ? await boardDetachSubscription(board.id, board.rev)
        : {
            ...board,
            sourceType: "custom",
            sourceUrl: null,
            rev: board.rev + 1,
          };
      upsertBoardLocal(detached);
      onClose();
      onDetached(detached);
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open && Boolean(board)}
      onClose={onClose}
      title={t.board.editor.detachTitle}
      subtitle={t.board.editor.detachDesc}
      width={440}
      busy={busy}
      footer={
        <>
          <Button variant="ghost" size="sm" disabled={busy} onClick={onClose}>
            {t.common.cancel}
          </Button>
          <Button
            variant="primary"
            size="sm"
            loading={busy}
            onClick={() => void handleConfirm()}
            data-testid="detach-subscription-confirm"
          >
            {t.board.editor.detachConfirm}
          </Button>
        </>
      }
    >
      {board?.sourceUrl && (
        <div className="truncate rounded-control border border-line bg-group/60 px-3 py-2 font-mono-code text-[12px] text-fg-muted">
          {board.sourceUrl}
        </div>
      )}
    </Dialog>
  );
}

// ============================================================================
// 4. Copy Section to Another Local Board Dialog (440px, Spec §3.2)
// ============================================================================

export function CopySectionToBoardDialog({
  open,
  section,
  currentBoardId,
  onClose,
}: {
  open: boolean;
  section: BoardSectionConfig | null;
  currentBoardId: string;
  onClose: () => void;
}) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);

  const activeEnvId = useEnvironmentStore((s) => s.activeEnvironmentId);
  const boardsByEnv = useEnvironmentStore((s) => s.boardsByEnv);
  const upsertBoardLocal = useEnvironmentStore((s) => s.upsertBoardLocal);

  const candidates = (boardsByEnv[activeEnvId] ?? []).filter(
    (b) => b.id !== currentBoardId && b.sourceType === "custom" && !b.locked,
  );
  const [busyId, setBusyId] = useState<string | null>(null);

  const handleCopy = async (target: HomeBoardDto) => {
    if (homeBoardLockBlocksEdit()) return;
    if (!section) return;
    setBusyId(target.id);
    try {
      const cloned: BoardSectionConfig = {
        ...JSON.parse(JSON.stringify(section)),
        sectionId: `sec-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
      };
      const nextSections = [...target.sections, cloned];
      const updated = await boardUpdate({
        boardId: target.id,
        sections: nextSections,
        expectedRev: target.rev,
      });
      upsertBoardLocal({ ...target, ...updated, sections: nextSections });
      pushToast({
        message: fmt(t.board.editor.copiedToBoard, { name: target.name }),
        tone: "success",
      });
      onClose();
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
    <Dialog
      open={open && Boolean(section)}
      onClose={onClose}
      title={t.board.editor.copyToOtherBoard}
      width={440}
      footer={
        <div className="ml-auto">
          <Button variant="ghost" size="sm" onClick={onClose}>
            {t.common.cancel}
          </Button>
        </div>
      }
    >
      {candidates.length === 0 ? (
        <div className="rounded-card border border-line bg-group/50 p-5 text-center text-[14px] text-fg-muted">
          {t.board.manageDialog.newDefault}
        </div>
      ) : (
        <div className="space-y-2">
          {candidates.map((b) => (
            <button
              key={b.id}
              type="button"
              disabled={busyId === b.id}
              onClick={() => void handleCopy(b)}
              className="flex w-full cursor-pointer items-center justify-between gap-3 rounded-card border border-line bg-surface px-3.5 py-2.5 text-left transition-colors hover:border-accent hover:bg-accent-soft/40 disabled:opacity-50"
            >
              <span className="flex min-w-0 items-center gap-2">
                <LayoutGridIcon size={15} className="shrink-0 text-accent" />
                <span className="truncate text-[14px] font-semibold text-fg">
                  {b.name}
                </span>
              </span>
              <span className="shrink-0 text-[12px] text-fg-muted tabular-nums">
                {fmt(t.board.manageDialog.sectionsCount, {
                  count: b.sections.length,
                })}
              </span>
            </button>
          ))}
        </div>
      )}
    </Dialog>
  );
}

// ============================================================================
// 5. Shared Quick "Add to Home Board" Dialog (Discover / ModuleDetail / Search)
// ============================================================================

export function AddToHomeQuickDialog({
  open,
  defaultTitle,
  defaultStyle = "fullWidthPoster",
  defaultVariant,
  paramsSchema,
  initialParams,
  onClose,
  onBuildSource,
  onAdded,
}: {
  open: boolean;
  defaultTitle: string;
  defaultStyle?: BoardWidgetStyle;
  defaultVariant?: string;
  paramsSchema?: ParamItemDto[];
  initialParams?: Record<string, string>;
  onClose: () => void;
  onBuildSource: (params: Record<string, string>) => BoardSectionConfig["source"];
  onAdded?: (board: HomeBoardDto) => void;
}) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);

  const activeEnvId = useEnvironmentStore((s) => s.activeEnvironmentId);
  const boardsByEnv = useEnvironmentStore((s) => s.boardsByEnv);
  const upsertBoardLocal = useEnvironmentStore((s) => s.upsertBoardLocal);

  const editableBoards = useMemo(
    () =>
      (boardsByEnv[activeEnvId] ?? []).filter(
        (b) => b.sourceType === "custom" && !b.locked,
      ),
    [boardsByEnv, activeEnvId],
  );

  const [targetBoardId, setTargetBoardId] = useState("");
  const [title, setTitle] = useState(defaultTitle);
  const [style, setStyle] = useState<BoardWidgetStyle>(defaultStyle);
  const [variant, setVariant] = useState<string | undefined>(
    defaultVariant ?? getDefaultVariantForStyle(defaultStyle),
  );
  const [paramValues, setParamValues] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    setTitle(defaultTitle);
    setStyle(defaultStyle);
    setVariant(defaultVariant ?? getDefaultVariantForStyle(defaultStyle));
    setParamValues(buildInitialParamValues(paramsSchema, initialParams));
    setTargetBoardId(editableBoards[0]?.id ?? "");
  }, [
    open,
    defaultTitle,
    defaultStyle,
    defaultVariant,
    paramsSchema,
    initialParams,
    editableBoards,
  ]);

  const variantMeta = BOARD_STYLE_VARIANTS[style];

  const handleConfirm = async () => {
    if (homeBoardLockBlocksEdit()) return;
    const target =
      editableBoards.find((b) => b.id === targetBoardId) ?? editableBoards[0];
    if (!target) return;

    setBusy(true);
    try {
      const newSec: BoardSectionConfig = {
        sectionId: `sec-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
        title: title.trim() || defaultTitle,
        style,
        variant: variant ?? getDefaultVariantForStyle(style),
        visible: true,
        maxItems: 24,
        source: onBuildSource(paramValues),
      };
      const nextSections = [...target.sections, newSec];
      const updated = await boardUpdate({
        boardId: target.id,
        sections: nextSections,
        expectedRev: target.rev,
      });
      const merged = { ...target, ...updated, sections: nextSections };
      upsertBoardLocal(merged);
      pushToast({
        message: fmt(t.discover.addedToHome, { name: target.name }),
        tone: "success",
      });
      onAdded?.(merged);
      onClose();
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      title={t.discover.detail.addToHomeTitle}
      width={480}
      busy={busy}
      footer={
        <>
          <Button variant="ghost" size="sm" disabled={busy} onClick={onClose}>
            {t.common.cancel}
          </Button>
          <Button
            variant="primary"
            size="sm"
            loading={busy}
            disabled={editableBoards.length === 0}
            onClick={() => void handleConfirm()}
            data-testid="add-to-home-confirm"
          >
            {t.board.addDialog.addButton}
          </Button>
        </>
      }
    >
      <div className="space-y-4">
        <TextField
          label={t.board.addDialog.sectionTitleLabel}
          value={title}
          onChange={(e) => setTitle(e.target.value)}
        />

        <div className="space-y-1.5">
          <label className="text-[14px] font-medium text-fg">
            {t.discover.detail.targetBoardLabel}
          </label>
          <Select
            value={targetBoardId}
            onChange={setTargetBoardId}
            className="w-full"
            options={editableBoards.map((b) => ({
              value: b.id,
              label: b.name,
            }))}
          />
        </div>

        <div className="space-y-1.5">
          <label className="text-[14px] font-medium text-fg">
            {t.board.addDialog.styleLabel}
          </label>
          <Select<BoardWidgetStyle>
            value={style}
            onChange={(nextStyle) => {
              setStyle(nextStyle);
              setVariant(getDefaultVariantForStyle(nextStyle));
            }}
            className="w-full"
            options={ALL_BOARD_WIDGET_STYLES.map((st) => ({
              value: st,
              label: t.board.styles[st].label,
            }))}
          />
        </div>

        {variantMeta.options.length > 0 && (
          <div className="space-y-1.5">
            <label className="text-[12px] font-medium text-fg-muted">
              {t.board.editor.variantLabel}
            </label>
            <div className="flex flex-wrap gap-1.5">
              {variantMeta.options.map((opt) => {
                const active =
                  (variant ?? variantMeta.defaultVariant) === opt.value;
                return (
                  <button
                    key={opt.value}
                    type="button"
                    onClick={() => setVariant(opt.value)}
                    className={`h-7 cursor-pointer rounded-full px-3 text-[12px] font-medium tabular-nums transition-colors ${
                      active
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

        {paramsSchema && paramsSchema.length > 0 && (
          <div className="rounded-card border border-line bg-surface p-3">
            <ParamForm
              compact
              params={paramsSchema}
              values={paramValues}
              onChange={setParamValues}
            />
          </div>
        )}
      </div>
    </Dialog>
  );
}
