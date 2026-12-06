pub use rex_core::workspace::service_config::*;

use crate::error::{require_window_label, AppResult};
use crate::storage::{db::Db, secrets::SecretStore};
use serde_json::Value as JsonValue;
use tauri::{AppHandle, State, WebviewWindow};

#[tauri::command]
pub async fn service_config_list(
    window: WebviewWindow,
    db: State<'_, Db>,
    service_kind: Option<String>,
) -> AppResult<Vec<ServiceConfigView>> {
    require_window_label(&window, &["settings"], "service_config_list")?;
    rex_core::workspace::service_config::api::service_config_list(&db, service_kind).await
}

#[tauri::command]
pub async fn service_config_get(
    window: WebviewWindow,
    db: State<'_, Db>,
    service_id: String,
) -> AppResult<Option<ServiceConfigView>> {
    require_window_label(&window, &["settings"], "service_config_get")?;
    rex_core::workspace::service_config::api::service_config_get(&db, service_id).await
}

#[tauri::command]
pub async fn service_config_upsert(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    secrets: State<'_, SecretStore>,
    service_id: String,
    service_kind: String,
    config: JsonValue,
    secret_action: SecretAction,
    secret_value: Option<String>,
    secondary_secret_action: Option<SecretAction>,
    secondary_secret_value: Option<String>,
    expected_rev: Option<i64>,
) -> AppResult<ServiceConfigView> {
    require_window_label(&window, &["settings"], "service_config_upsert")?;
    rex_core::workspace::service_config::api::service_config_upsert(
        &crate::events::TauriEventSink::new(app),
        &db,
        &secrets,
        service_id,
        service_kind,
        config,
        secret_action,
        secret_value,
        secondary_secret_action,
        secondary_secret_value,
        expected_rev,
    )
    .await
}

#[tauri::command]
pub async fn service_config_delete(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    secrets: State<'_, SecretStore>,
    service_id: String,
) -> AppResult<()> {
    require_window_label(&window, &["settings"], "service_config_delete")?;
    rex_core::workspace::service_config::api::service_config_delete(
        &crate::events::TauriEventSink::new(app),
        &db,
        &secrets,
        service_id,
    )
    .await
}

#[tauri::command]
pub async fn service_config_test(
    window: WebviewWindow,
    db: State<'_, Db>,
    secrets: State<'_, SecretStore>,
    service_id: String,
    otp_code: Option<String>,
) -> AppResult<ServiceConfigTestResult> {
    require_window_label(&window, &["settings"], "service_config_test")?;
    rex_core::workspace::service_config::api::service_config_test(
        &db, &secrets, service_id, otp_code,
    )
    .await
}
