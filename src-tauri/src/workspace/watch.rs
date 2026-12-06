pub use rex_core::workspace::watch::*;

use crate::error::{require_window_label, AppResult};
use crate::storage::db::Db;
use tauri::{AppHandle, State, WebviewWindow};

#[tauri::command]
pub async fn search_history_list(
    window: WebviewWindow,
    db: State<'_, Db>,
    environment_id: String,
    limit: Option<u32>,
) -> AppResult<Vec<SearchHistoryDto>> {
    require_window_label(&window, &["main"], "search_history_list")?;
    rex_core::workspace::watch::api::search_history_list(&db, environment_id, limit).await
}

#[tauri::command]
pub async fn search_history_add(
    window: WebviewWindow,
    db: State<'_, Db>,
    environment_id: String,
    query: String,
    source_scope: Option<String>,
) -> AppResult<SearchHistoryDto> {
    require_window_label(&window, &["main"], "search_history_add")?;
    rex_core::workspace::watch::api::search_history_add(&db, environment_id, query, source_scope)
        .await
}

#[tauri::command]
pub async fn search_history_delete(
    window: WebviewWindow,
    db: State<'_, Db>,
    id: String,
) -> AppResult<()> {
    require_window_label(&window, &["main"], "search_history_delete")?;
    rex_core::workspace::watch::api::search_history_delete(&db, id).await
}

#[tauri::command]
pub async fn search_history_clear(
    window: WebviewWindow,
    db: State<'_, Db>,
    environment_id: String,
) -> AppResult<()> {
    require_window_label(&window, &["main"], "search_history_clear")?;
    rex_core::workspace::watch::api::search_history_clear(&db, environment_id).await
}

#[tauri::command]
pub async fn subscription_list(
    window: WebviewWindow,
    db: State<'_, Db>,
    environment_id: String,
    status: Option<String>,
) -> AppResult<Vec<SubscriptionDto>> {
    require_window_label(&window, &["main"], "subscription_list")?;
    rex_core::workspace::watch::api::subscription_list(&db, environment_id, status).await
}

#[tauri::command]
pub async fn subscription_upsert(
    window: WebviewWindow,
    db: State<'_, Db>,
    input: SubscriptionUpsertInput,
) -> AppResult<SubscriptionDto> {
    require_window_label(&window, &["main"], "subscription_upsert")?;
    rex_core::workspace::watch::api::subscription_upsert(&db, input).await
}

#[tauri::command]
pub async fn subscription_delete(
    window: WebviewWindow,
    db: State<'_, Db>,
    id: String,
) -> AppResult<()> {
    require_window_label(&window, &["main"], "subscription_delete")?;
    rex_core::workspace::watch::api::subscription_delete(&db, id).await
}

#[tauri::command]
pub async fn reminder_list(
    window: WebviewWindow,
    db: State<'_, Db>,
    status: Option<String>,
) -> AppResult<Vec<EpisodeReminderDto>> {
    require_window_label(&window, &["main", "settings"], "reminder_list")?;
    rex_core::workspace::watch::api::reminder_list(&db, status).await
}

#[tauri::command]
pub async fn reminder_upsert(
    window: WebviewWindow,
    db: State<'_, Db>,
    input: ReminderUpsertInput,
) -> AppResult<EpisodeReminderDto> {
    require_window_label(&window, &["main", "settings"], "reminder_upsert")?;
    rex_core::workspace::watch::api::reminder_upsert(&db, input).await
}

#[tauri::command]
pub async fn reminder_dismiss(
    window: WebviewWindow,
    db: State<'_, Db>,
    id: String,
) -> AppResult<()> {
    require_window_label(&window, &["main", "settings"], "reminder_dismiss")?;
    rex_core::workspace::watch::api::reminder_dismiss(&db, id).await
}

#[tauri::command]
pub async fn download_list(
    window: WebviewWindow,
    db: State<'_, Db>,
    environment_id: Option<String>,
) -> AppResult<Vec<DownloadDto>> {
    require_window_label(&window, &["main"], "download_list")?;
    rex_core::workspace::watch::api::download_list(&db, environment_id).await
}

#[tauri::command]
pub async fn download_delete(
    window: WebviewWindow,
    db: State<'_, Db>,
    id: String,
    delete_local_file: bool,
) -> AppResult<()> {
    require_window_label(&window, &["main"], "download_delete")?;
    rex_core::workspace::watch::api::download_delete(&db, id, delete_local_file).await
}

#[tauri::command]
pub async fn feedback_list(
    window: WebviewWindow,
    db: State<'_, Db>,
) -> AppResult<Vec<FeedbackRecordDto>> {
    require_window_label(&window, &["settings"], "feedback_list")?;
    rex_core::workspace::watch::api::feedback_list(&db).await
}

#[tauri::command]
pub async fn feedback_create(
    window: WebviewWindow,
    db: State<'_, Db>,
    category: String,
    title: String,
    content: String,
    contact: Option<String>,
    include_diagnostics: bool,
) -> AppResult<FeedbackRecordDto> {
    require_window_label(&window, &["settings"], "feedback_create")?;
    rex_core::workspace::watch::api::feedback_create(
        &db,
        category,
        title,
        content,
        contact,
        include_diagnostics,
    )
    .await
}

#[tauri::command]
pub async fn feedback_delete(
    window: WebviewWindow,
    db: State<'_, Db>,
    id: String,
) -> AppResult<()> {
    require_window_label(&window, &["settings"], "feedback_delete")?;
    rex_core::workspace::watch::api::feedback_delete(&db, id).await
}

#[tauri::command]
pub async fn config_backup_export(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
) -> AppResult<ConfigBackupExportDto> {
    require_window_label(&window, &["settings"], "config_backup_export")?;
    rex_core::workspace::watch::api::config_backup_export(
        &crate::events::TauriEventSink::new(app),
        &db,
        window.label(),
    )
    .await
}

#[tauri::command]
pub async fn config_backup_import(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    raw_json: String,
) -> AppResult<ConfigBackupImportResultDto> {
    require_window_label(&window, &["settings"], "config_backup_import")?;
    rex_core::workspace::watch::api::config_backup_import(
        &crate::events::TauriEventSink::new(app),
        &db,
        raw_json,
        window.label(),
    )
    .await
}
