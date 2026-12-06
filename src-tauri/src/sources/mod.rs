pub mod proxy;
pub mod raw_files;
pub mod smb;

pub use rex_core::sources::*;

use crate::error::{require_window_label, AppResult};
use crate::storage::{db::Db, secrets::SecretStore};
pub use raw_files::{
    local_folder_list, local_folder_pick_and_add, local_folder_remove, playback_start_raw_file,
    raw_files_list,
};
use smb::{SmbSessionManager, SmbTestResult};
use tauri::{AppHandle, State, WebviewWindow};

#[tauri::command]
pub async fn smb_share_list(
    window: WebviewWindow,
    db: State<'_, Db>,
) -> AppResult<Vec<SmbShareView>> {
    require_window_label(&window, &["main", "settings"], "smb_share_list")?;
    rex_core::sources::api::smb_share_list(&db).await
}

#[tauri::command]
pub async fn smb_share_upsert(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    secrets: State<'_, SecretStore>,
    smb_sessions: State<'_, SmbSessionManager>,
    input: SmbShareUpsertInput,
) -> AppResult<SmbShareView> {
    require_window_label(&window, &["main", "settings"], "smb_share_upsert")?;
    rex_core::sources::api::smb_share_upsert(
        &crate::events::TauriEventSink::new(app),
        &db,
        &secrets,
        &smb_sessions,
        input,
    )
    .await
}

#[tauri::command]
pub async fn smb_share_delete(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    secrets: State<'_, SecretStore>,
    smb_sessions: State<'_, SmbSessionManager>,
    share_id: String,
) -> AppResult<()> {
    require_window_label(&window, &["main", "settings"], "smb_share_delete")?;
    rex_core::sources::api::smb_share_delete(
        &crate::events::TauriEventSink::new(app),
        &db,
        &secrets,
        &smb_sessions,
        share_id,
    )
    .await
}

#[tauri::command]
pub async fn smb_share_test(
    window: WebviewWindow,
    db: State<'_, Db>,
    secrets: State<'_, SecretStore>,
    smb_sessions: State<'_, SmbSessionManager>,
    share_id: String,
) -> AppResult<SmbTestResult> {
    require_window_label(&window, &["main", "settings"], "smb_share_test")?;
    rex_core::sources::api::smb_share_test(&db, &secrets, &smb_sessions, share_id).await
}
