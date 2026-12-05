import { useEffect, useState } from "react";
import {
  AVATAR_PRESETS,
  EnvironmentAvatar,
  isAvatarPresetId,
  isStampAvatar,
} from "@/design-system/avatars";
import { TrashIcon, UploadIcon } from "@/design-system/icons";
import { Dialog } from "@/components/ui/Dialog";
import { Button, TextField } from "@/components/ui/Primitives";
import { SegmentedControl } from "@/components/ui/SegmentedControl";
import { Select } from "@/components/ui/Select";
import { dictionaries, fmt } from "@/i18n";
import { getLocalizedErrorMessage, parseAppError } from "@/lib/errors";
import { buildAvatarImgUrl } from "@/lib/rexImg";
import {
  boardList,
  environmentCreate,
  environmentDelete,
  environmentPickCustomAvatar,
  environmentUpdate,
  isTauriRuntime,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useEnvironmentStore } from "@/stores/environmentStore";
import { useNavStore } from "@/stores/navStore";
import { useToastStore } from "@/stores/toastStore";
import type { AvatarPresetId, EnvironmentDto } from "@/types/phase4";

export interface EnvironmentDialogProps {
  open: boolean;
  mode: "create" | "edit";
  environment?: EnvironmentDto | null;
  onClose: () => void;
}

/**
 * Create / Edit / Delete Viewing Environment Dialog (Phase 4 UI/UX Spec §2.2):
 * - 64x64 live avatar preview + Preset / Custom Image SegmentedControl
 * - 6x4 grid of all 24 original SVG presets (`avatar-1..24`)
 * - Optional 1-2 char custom glyph for stamp avatars (`avatar-19..24`)
 * - Controlled custom avatar picker via `environment_pick_custom_avatar` (P4-B5)
 * - Default Home Board Select (edit mode) + Delete with last-environment guard
 */
export function EnvironmentDialog({
  open,
  mode,
  environment,
  onClose,
}: EnvironmentDialogProps) {
  const locale = useAppStore((s) => s.locale);
  const t = dictionaries[locale];
  const pushToast = useToastStore((s) => s.push);

  const environments = useEnvironmentStore((s) => s.environments);
  const boardsByEnv = useEnvironmentStore((s) => s.boardsByEnv);
  const upsertEnvironmentLocal = useEnvironmentStore(
    (s) => s.upsertEnvironmentLocal,
  );
  const removeEnvironmentLocal = useEnvironmentStore(
    (s) => s.removeEnvironmentLocal,
  );
  const hydrateBoards = useEnvironmentStore((s) => s.hydrateBoards);
  const dropEnvBucket = useNavStore((s) => s.dropEnvironmentBucket);

  const [name, setName] = useState("");
  const [nameError, setNameError] = useState<string | null>(null);
  const [avatarTab, setAvatarTab] = useState<"preset" | "custom">("preset");
  const [presetId, setPresetId] = useState<AvatarPresetId>("avatar-1");
  const [customGlyph, setCustomGlyph] = useState("");
  const [customAvatarUrl, setCustomAvatarUrl] = useState<string | null>(null);
  const [clearCustomAvatar, setClearCustomAvatar] = useState(false);
  const [activeBoardId, setActiveBoardId] = useState<string>("");
  const [busy, setBusy] = useState(false);
  const [confirmDeleteOpen, setConfirmDeleteOpen] = useState(false);

  const envBoards =
    mode === "edit" && environment ? (boardsByEnv[environment.id] ?? []) : [];

  useEffect(() => {
    if (!open) return;
    setNameError(null);
    setConfirmDeleteOpen(false);
    setClearCustomAvatar(false);

    if (mode === "edit" && environment) {
      setName(environment.name);
      const validPreset = isAvatarPresetId(environment.avatarId)
        ? environment.avatarId
        : "avatar-1";
      setPresetId(validPreset);
      setCustomGlyph(environment.sidebarConfig?.customGlyph ?? "");
      const url =
        environment.customAvatarUrl ??
        (environment.customAvatarPath
          ? buildAvatarImgUrl(environment.id, environment.rev)
          : null);
      setCustomAvatarUrl(url);
      setAvatarTab(url ? "custom" : "preset");
      setActiveBoardId(
        environment.activeBoardId ?? envBoards[0]?.id ?? "",
      );
    } else {
      setName("");
      setPresetId("avatar-1");
      setCustomGlyph("");
      setCustomAvatarUrl(null);
      setAvatarTab("preset");
      setActiveBoardId("");
    }
  }, [open, mode, environment]);

  const canDelete = environments.length > 1;

  const handlePickCustomAvatar = async () => {
    if (mode !== "edit" || !environment) return;
    setBusy(true);
    try {
      const updated = await environmentPickCustomAvatar(environment.id);
      if (updated) {
        upsertEnvironmentLocal(updated);
        const url =
          updated.customAvatarUrl ??
          buildAvatarImgUrl(updated.id, updated.rev);
        setCustomAvatarUrl(url);
        setClearCustomAvatar(false);
      }
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusy(false);
    }
  };

  const handleSubmit = async () => {
    const trimmed = name.trim();
    if (!trimmed) {
      setNameError(t.environment.nameRequired);
      return;
    }
    setBusy(true);
    try {
      if (mode === "create") {
        const created = await environmentCreate({
          name: trimmed,
          avatarId: presetId,
          sidebarConfig: {
            customGlyph: isStampAvatar(presetId)
              ? customGlyph.trim().slice(0, 2) || null
              : null,
          },
        });
        upsertEnvironmentLocal(created);
        if (isTauriRuntime()) {
          void boardList(created.id)
            .then((b) => {
              if (b.length > 0) hydrateBoards(created.id, b);
            })
            .catch(() => {});
        }
        pushToast({
          message: fmt(t.environment.createdToast, { name: created.name }),
          tone: "success",
        });
        onClose();
      } else if (environment) {
        const nextSidebarConfig = {
          ...environment.sidebarConfig,
          customGlyph: isStampAvatar(presetId)
            ? customGlyph.trim().slice(0, 2) || null
            : null,
        };
        const updated = await environmentUpdate({
          id: environment.id,
          name: trimmed,
          avatarId: presetId,
          clearCustomAvatar: clearCustomAvatar || undefined,
          activeBoardId: activeBoardId || environment.activeBoardId || null,
          sidebarConfig: nextSidebarConfig,
          expectedRev: environment.rev,
        });
        upsertEnvironmentLocal({
          ...environment,
          ...updated,
          sidebarConfig: nextSidebarConfig,
          customAvatarPath: clearCustomAvatar
            ? null
            : updated.customAvatarPath,
          customAvatarUrl: clearCustomAvatar ? null : updated.customAvatarUrl,
        });
        pushToast({
          message: t.environment.updatedToast,
          tone: "success",
        });
        onClose();
      }
    } catch (err) {
      pushToast({
        message: getLocalizedErrorMessage(parseAppError(err), locale),
        tone: "danger",
      });
    } finally {
      setBusy(false);
    }
  };

  const handleDelete = async () => {
    if (!environment || !canDelete) return;
    setBusy(true);
    try {
      await environmentDelete(environment.id);
      removeEnvironmentLocal(environment.id);
      dropEnvBucket(environment.id);
      pushToast({
        message: t.environment.deletedToast,
        tone: "info",
      });
      setConfirmDeleteOpen(false);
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
    <>
      <Dialog
        open={open}
        onClose={onClose}
        title={
          mode === "create" ? t.environment.newEnv : t.environment.editEnv
        }
        width={480}
        busy={busy}
        footer={
          <>
            <div>
              {mode === "edit" && environment && (
                <Button
                  variant="danger"
                  size="sm"
                  disabled={!canDelete || busy}
                  title={!canDelete ? t.environment.cannotDeleteLast : undefined}
                  leftIcon={<TrashIcon size={14} />}
                  onClick={() => setConfirmDeleteOpen(true)}
                >
                  {t.environment.deleteEnv}
                </Button>
              )}
            </div>
            <div className="flex items-center gap-2">
              <Button
                variant="ghost"
                size="sm"
                disabled={busy}
                onClick={onClose}
              >
                {t.common.cancel}
              </Button>
              <Button
                variant="primary"
                size="sm"
                loading={busy}
                onClick={() => void handleSubmit()}
              >
                {t.common.save}
              </Button>
            </div>
          </>
        }
      >
        <div className="space-y-5">
          {/* Avatar preview + mode switcher */}
          <div className="flex items-center gap-4">
            <EnvironmentAvatar
              avatar={{
                presetId,
                customAvatarUrl:
                  avatarTab === "custom" && !clearCustomAvatar
                    ? customAvatarUrl
                    : null,
                customGlyph,
              }}
              size={64}
              fallbackLabel={name || "R"}
            />
            <div className="flex-1 space-y-2">
              <SegmentedControl
                size="sm"
                fullWidth
                value={avatarTab}
                onChange={(v) => setAvatarTab(v)}
                options={[
                  { value: "preset", label: t.environment.avatarTabPreset },
                  {
                    value: "custom",
                    label: t.environment.avatarTabCustom,
                    disabled: mode === "create",
                  },
                ]}
              />
              {mode === "create" && (
                <div className="text-[12px] text-fg-subtle">
                  {t.environment.customAvatarHint}
                </div>
              )}
            </div>
          </div>

          {avatarTab === "preset" ? (
            <div className="space-y-3">
              {/* 6x4 Grid of 24 original SVG avatars */}
              <div className="grid grid-cols-6 gap-2">
                {AVATAR_PRESETS.map((preset) => {
                  const selected = preset.id === presetId;
                  return (
                    <button
                      key={preset.id}
                      type="button"
                      data-testid={`avatar-preset-${preset.id}`}
                      aria-label={preset.id}
                      aria-pressed={selected}
                      onClick={() => {
                        setPresetId(preset.id);
                        setClearCustomAvatar(true);
                      }}
                      className={`flex h-11 w-11 cursor-pointer items-center justify-center rounded-[10px] transition-all duration-[140ms] ${
                        selected
                          ? "ring-2 ring-accent ring-offset-2 ring-offset-[var(--surface)]"
                          : "hover:scale-105"
                      }`}
                    >
                      <EnvironmentAvatar
                        avatar={{
                          presetId: preset.id,
                          customGlyph:
                            preset.id === presetId ? customGlyph : undefined,
                        }}
                        size={40}
                      />
                    </button>
                  );
                })}
              </div>

              {/* Optional 1-2 char custom glyph for stamp avatars (avatar-19..24) */}
              {isStampAvatar(presetId) && (
                <TextField
                  label={t.environment.customGlyphLabel}
                  placeholder={t.environment.customGlyphPlaceholder}
                  value={customGlyph}
                  maxLength={2}
                  onChange={(e) => setCustomGlyph(e.target.value.slice(0, 2))}
                />
              )}
            </div>
          ) : (
            <div className="space-y-3 rounded-card border border-line bg-group/50 p-4">
              <p className="text-[12px] leading-[18px] text-fg-muted">
                {t.environment.customAvatarHint}
              </p>
              <div className="flex flex-wrap items-center gap-2">
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={busy || mode !== "edit"}
                  leftIcon={<UploadIcon size={14} />}
                  onClick={() => void handlePickCustomAvatar()}
                >
                  {t.environment.pickCustomAvatar}
                </Button>
                {customAvatarUrl && !clearCustomAvatar && (
                  <Button
                    size="sm"
                    variant="ghost"
                    disabled={busy}
                    onClick={() => {
                      setClearCustomAvatar(true);
                      setCustomAvatarUrl(null);
                    }}
                  >
                    {t.environment.clearCustomAvatar}
                  </Button>
                )}
              </div>
            </div>
          )}

          {/* Environment Name */}
          <TextField
            label={t.environment.nameLabel}
            placeholder={t.environment.namePlaceholder}
            value={name}
            maxLength={64}
            error={nameError}
            onChange={(e) => {
              setName(e.target.value);
              if (nameError) setNameError(null);
            }}
          />

          {/* Default Home Board (Edit mode when boards exist) */}
          {mode === "edit" && envBoards.length > 0 && (
            <div className="space-y-1.5">
              <label className="text-[12px] font-medium text-fg">
                {t.environment.defaultBoardLabel}
              </label>
              <Select
                className="w-full"
                value={activeBoardId || envBoards[0].id}
                onChange={setActiveBoardId}
                options={envBoards.map((b) => ({
                  value: b.id,
                  label: b.name,
                }))}
              />
            </div>
          )}
        </div>
      </Dialog>

      {/* Delete Confirmation Dialog */}
      <Dialog
        open={confirmDeleteOpen}
        onClose={() => setConfirmDeleteOpen(false)}
        title={fmt(t.environment.deleteConfirmTitle, {
          name: environment?.name ?? "",
        })}
        subtitle={t.environment.deleteConfirmDesc}
        width={420}
        busy={busy}
        footer={
          <>
            <Button
              variant="ghost"
              size="sm"
              disabled={busy}
              onClick={() => setConfirmDeleteOpen(false)}
            >
              {t.common.cancel}
            </Button>
            <Button
              variant="danger"
              size="sm"
              loading={busy}
              onClick={() => void handleDelete()}
            >
              {t.common.delete}
            </Button>
          </>
        }
      >
        <div />
      </Dialog>
    </>
  );
}
