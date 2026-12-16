pub mod db;
pub mod playback;
pub mod secrets;

pub use rex_core::storage::*;

use self::db::{Db, SettingRecord};
use crate::error::{require_window_label, AppError, AppResult};
use serde_json::Value as JsonValue;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

pub const PLAYER_WRITABLE_SETTING_KEYS: &[&str] = &[
    "player.showRemainingTime",
    "player.skipIntroMode",
    "player.skipCreditsMode",
    "player.skipClipsMode",
    "player.skipAutoNotice",
    "player.skipKeepManualAfterCancel",
    "player.skipSourcesOrder",
    "player.skipSourcesEnabled",
    "video.aspectMode",
    "video.hdrMode",
    "video.sdrToHdr",
    "video.dynamicToneMapping",
    "video.enhancement",
    "audio.preferredLang",
    "subtitle.preferredLang",
    "subtitle.secondaryLang",
    "subtitle.fontSize",
    "subtitle.color",
    "subtitle.strokeWidth",
    "subtitle.bgOpacity",
    "subtitle.positionY",
    "subtitle.imageScale",
    "subtitle.useEmbeddedStyle",
    "subtitle.hdrSubtitlePeakNits",
    "controls.defaultRate",
    "danmu.enabled",
    "danmu.opacity",
    "danmu.maxLines",
    "danmu.lineSpacing",
    "danmu.allowTop",
    "danmu.allowBottom",
    "danmu.allowScroll",
    "danmu.convertFixedToScroll",
    "danmu.keywordFilters",
];

pub fn emit_setting_changed(app: &AppHandle, record: &SettingRecord, source_window: &str) {
    if record.key == "telemetry.enabled" {
        crate::observability::set_telemetry_enabled(record.value.as_bool().unwrap_or(false));
    }
    if record.key == "proxy.enabled" {
        if let Some(registry) = app.try_state::<crate::drivemby::DrivembyRegistry>() {
            registry.invalidate_proxy_sessions(None);
        }
        if let Some(hub) = app.try_state::<crate::rexscript::manager::ScriptEngineHub>() {
            hub.net().invalidate_external_proxy();
        }
    }
    if let Some(player) = app.try_state::<crate::player::PlayerState>() {
        player.apply_runtime_setting(record.clone(), source_window == "player");
    }
    if matches!(
        record.key.as_str(),
        "player.skipSourcesOrder" | "player.skipSourcesEnabled"
    ) {
        if let Some(coordinator) =
            app.try_state::<crate::player::coordinator::PlaybackCoordinator>()
        {
            coordinator.refresh_skip_preferences();
        }
    }
    if record.key == "data.useServerThumbnails" {
        if let Some(coordinator) =
            app.try_state::<crate::player::coordinator::PlaybackCoordinator>()
        {
            coordinator.refresh_thumbnail_preference(record.value.as_bool().unwrap_or(false));
        }
    }
    let payload = SettingChangedEvent {
        key: record.key.clone(),
        value: record.value.clone(),
        rev: record.rev,
        source_window: source_window.to_string(),
    };
    let _ = app.emit_to("main", "settings://changed", payload.clone());
    let _ = app.emit_to("settings", "settings://changed", payload.clone());
    if is_player_readable_setting(&record.key) {
        let _ = app.emit_to("player", "settings://changed", payload);
    }
}

pub(crate) async fn update_player_preferences(
    app: &AppHandle,
    db: &Db,
    items: Vec<SetSettingRequest>,
) -> AppResult<Vec<SettingRecord>> {
    let validated = validate_player_preferences(items)?;
    let records = db.set_settings_batch_raw(validated).await?;
    for record in &records {
        emit_setting_changed(app, record, "player");
    }
    Ok(records)
}

fn validate_player_preferences(
    items: Vec<SetSettingRequest>,
) -> AppResult<Vec<(String, String, Option<i64>)>> {
    if items.is_empty() || items.len() > 16 {
        return Err(AppError::invalid_arg("Expected 1 to 16 player preferences"));
    }
    let mut validated = Vec::with_capacity(items.len());
    for item in items {
        if !PLAYER_WRITABLE_SETTING_KEYS.contains(&item.key.as_str()) {
            return Err(AppError::non_retryable(
                "auth.forbiddenWindow",
                "The player cannot write this setting",
            ));
        }
        let canonical = validate_setting_value(&item.key, &item.value)?;
        validated.push((item.key, canonical, item.expected_rev));
    }
    Ok(validated)
}

#[cfg(test)]
#[test]
fn player_write_allowlist_excludes_high_impact_settings() {
    assert_eq!(PLAYER_WRITABLE_SETTING_KEYS.len(), 34);
    assert!(PLAYER_WRITABLE_SETTING_KEYS
        .iter()
        .all(|key| is_player_readable_setting(key)));
    assert!(PLAYER_WRITABLE_SETTING_KEYS.contains(&"subtitle.color"));
    let item = |key: &str, value| SetSettingRequest {
        key: key.to_owned(),
        value,
        expected_rev: Some(0),
    };
    let validated =
        validate_player_preferences(vec![item("subtitle.color", serde_json::json!("#abcdef"))])
            .unwrap();
    assert_eq!(
        validated[0],
        ("subtitle.color".into(), "\"#ABCDEF\"".into(), Some(0))
    );
    assert!(
        validate_player_preferences(vec![item("subtitle.fontSize", serde_json::json!(200))])
            .is_err()
    );
    for key in [
        "proxy.enabled",
        "player.smbDirectUncFallback",
        "controls.shortcuts",
        "cache.videoCacheMaxSizeMb",
        "player.hwdec",
        "audio.engine",
    ] {
        assert!(!PLAYER_WRITABLE_SETTING_KEYS.contains(&key));
        let request = vec![
            item("subtitle.color", serde_json::json!("#ffffff")),
            item(key, serde_json::json!(true)),
        ];
        assert_eq!(
            validate_player_preferences(request).unwrap_err().code,
            "auth.forbiddenWindow"
        );
    }
}

#[tauri::command]
pub async fn settings_get(
    window: WebviewWindow,
    db: State<'_, Db>,
    key: String,
) -> AppResult<SettingRecord> {
    require_window_label(&window, &["main", "settings", "player"], "settings_get")?;
    rex_core::storage::api::settings_get(&db, key, window.label()).await
}

#[tauri::command]
pub async fn settings_get_all(
    window: WebviewWindow,
    db: State<'_, Db>,
) -> AppResult<Vec<SettingRecord>> {
    require_window_label(&window, &["main", "settings", "player"], "settings_get_all")?;
    rex_core::storage::api::settings_get_all(&db, window.label()).await
}

#[tauri::command]
pub async fn settings_set(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    request: SetSettingRequest,
) -> AppResult<SettingRecord> {
    require_window_label(&window, &["main", "settings"], "settings_set")?;
    rex_core::storage::api::settings_set(
        &crate::events::TauriEventSink::new(app),
        &db,
        request,
        window.label(),
    )
    .await
}

#[tauri::command]
pub async fn settings_set_batch(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    items: Vec<SetSettingRequest>,
) -> AppResult<Vec<SettingRecord>> {
    require_window_label(&window, &["main", "settings"], "settings_set_batch")?;
    rex_core::storage::api::settings_set_batch(
        &crate::events::TauriEventSink::new(app),
        &db,
        items,
        window.label(),
    )
    .await
}

#[tauri::command]
pub async fn settings_reset_group(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    group: String,
) -> AppResult<Vec<SettingRecord>> {
    require_window_label(&window, &["settings"], "settings_reset_group")?;
    rex_core::storage::api::settings_reset_group(
        &crate::events::TauriEventSink::new(app),
        &db,
        group,
        window.label(),
    )
    .await
}

#[tauri::command]
pub async fn player_update_preference(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    key: String,
    value: JsonValue,
    expected_rev: Option<i64>,
) -> AppResult<SettingRecord> {
    require_window_label(&window, &["player"], "player_update_preference")?;
    update_player_preferences(
        &app,
        &db,
        vec![SetSettingRequest {
            key,
            value,
            expected_rev,
        }],
    )
    .await?
    .pop()
    .ok_or_else(|| AppError::internal("Missing updated player preference"))
}

#[tauri::command]
pub async fn player_update_preferences(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    items: Vec<SetSettingRequest>,
) -> AppResult<Vec<SettingRecord>> {
    require_window_label(&window, &["player"], "player_update_preferences")?;
    update_player_preferences(&app, &db, items).await
}
