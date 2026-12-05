import { dictionaries } from "@/i18n";
import { openSettingsWindow } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import { useToastStore } from "@/stores/toastStore";

export function homeBoardLockBlocksEdit(): boolean {
  const { locale, settingsMap } = useAppStore.getState();
  if (settingsMap["interface.lockHomeBoard"]?.value !== true) return false;

  const t = dictionaries[locale];
  useToastStore.getState().push({
    message: t.board.editor.lockedHint,
    tone: "warning",
    actionLabel: t.board.editor.gotoInterfaceUnlock,
    onAction: () => { void openSettingsWindow("interface"); },
  });
  return true;
}
