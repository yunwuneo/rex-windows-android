pub use rex_core::workspace::boards::*;

use crate::error::{require_window_label, AppResult};
use crate::rexscript::manager::ScriptEngineHub;
use crate::storage::db::Db;
use tauri::{AppHandle, State, WebviewWindow};

#[tauri::command]
pub async fn board_list(
    window: WebviewWindow,
    db: State<'_, Db>,
    environment_id: String,
) -> AppResult<Vec<HomeBoardDto>> {
    require_window_label(&window, &["main", "settings"], "board_list")?;
    rex_core::workspace::boards::api::board_list(&db, environment_id).await
}

#[tauri::command]
pub async fn board_create(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    environment_id: String,
    name: String,
    sections: Option<Vec<BoardSection>>,
) -> AppResult<HomeBoardDto> {
    require_window_label(&window, &["main"], "board_create")?;
    rex_core::workspace::boards::api::board_create(
        &crate::events::TauriEventSink::new(app),
        &db,
        environment_id,
        name,
        sections,
    )
    .await
}

#[tauri::command]
pub async fn board_update(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    board_id: String,
    name: Option<String>,
    locked: Option<bool>,
    sections: Option<Vec<BoardSection>>,
    expected_rev: i64,
) -> AppResult<HomeBoardDto> {
    require_window_label(&window, &["main"], "board_update")?;
    rex_core::workspace::boards::api::board_update(
        &crate::events::TauriEventSink::new(app),
        &db,
        board_id,
        name,
        locked,
        sections,
        expected_rev,
    )
    .await
}

#[tauri::command]
pub async fn board_detach_subscription(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    board_id: String,
    expected_rev: i64,
) -> AppResult<HomeBoardDto> {
    require_window_label(&window, &["main"], "board_detach_subscription")?;
    rex_core::workspace::boards::api::board_detach_subscription(
        &crate::events::TauriEventSink::new(app),
        &db,
        board_id,
        expected_rev,
    )
    .await
}

#[tauri::command]
pub async fn board_delete(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    board_id: String,
) -> AppResult<()> {
    require_window_label(&window, &["main"], "board_delete")?;
    rex_core::workspace::boards::api::board_delete(
        &crate::events::TauriEventSink::new(app),
        &db,
        board_id,
    )
    .await
}

#[tauri::command]
pub async fn board_reorder(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    environment_id: String,
    ordered_ids: Vec<String>,
) -> AppResult<Vec<HomeBoardDto>> {
    require_window_label(&window, &["main"], "board_reorder")?;
    rex_core::workspace::boards::api::board_reorder(
        &crate::events::TauriEventSink::new(app),
        &db,
        environment_id,
        ordered_ids,
    )
    .await
}

#[tauri::command]
pub async fn board_duplicate(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    board_id: String,
    target_environment_id: String,
) -> AppResult<HomeBoardDto> {
    require_window_label(&window, &["main"], "board_duplicate")?;
    rex_core::workspace::boards::api::board_duplicate(
        &crate::events::TauriEventSink::new(app),
        &db,
        board_id,
        target_environment_id,
    )
    .await
}

#[tauri::command]
pub async fn board_export(
    window: WebviewWindow,
    db: State<'_, Db>,
    board_id: String,
) -> AppResult<RexBoardExportV1> {
    require_window_label(&window, &["main"], "board_export")?;
    rex_core::workspace::boards::api::board_export(&db, board_id).await
}

#[tauri::command]
pub async fn board_import_json(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    environment_id: String,
    raw_json: String,
) -> AppResult<HomeBoardDto> {
    require_window_label(&window, &["main"], "board_import_json")?;
    rex_core::workspace::boards::api::board_import_json(
        &crate::events::TauriEventSink::new(app),
        &db,
        environment_id,
        raw_json,
    )
    .await
}

#[tauri::command]
pub async fn board_subscribe_url(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    hub: State<'_, ScriptEngineHub>,
    environment_id: String,
    url: String,
    name: Option<String>,
) -> AppResult<HomeBoardDto> {
    require_window_label(&window, &["main"], "board_subscribe_url")?;
    rex_core::workspace::boards::api::board_subscribe_url(
        &crate::events::TauriEventSink::new(app),
        &db,
        &hub,
        environment_id,
        url,
        name,
    )
    .await
}

#[tauri::command]
pub async fn board_sync_subscribed(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    hub: State<'_, ScriptEngineHub>,
    board_id: String,
) -> AppResult<HomeBoardDto> {
    require_window_label(&window, &["main"], "board_sync_subscribed")?;
    rex_core::workspace::boards::api::board_sync_subscribed(
        &crate::events::TauriEventSink::new(app),
        &db,
        &hub,
        board_id,
    )
    .await
}
