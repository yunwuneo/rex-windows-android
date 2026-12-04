//! Persistence & secret storage module (`rex.db`, `cache.db`, Windows CredMan/DPAPI, typed settings).

pub mod db;
pub mod secrets;

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use tauri::{AppHandle, Emitter, State, WebviewWindow};

use crate::error::{require_window_label, AppError, AppResult};
use db::{Db, SettingRecord};

/// Strong-typed allowlisted setting keys (`app_settings`).
/// Unknown keys are rejected on write.
pub const ALLOWED_SETTING_KEYS: &[&str] = &[
    "appearance.theme",
    "appearance.language",
    "player.defaultVolume",
    "player.hwdec",
    "player.autoSkipIntro",
    "player.autoSkipCredits",
    "player.smbDirectUncFallback",
    "library.defaultCatalogId",
];

/// Validate a setting key against the allowlist and parse its value into its canonical typed JSON.
pub fn validate_setting_value(key: &str, value: &JsonValue) -> AppResult<String> {
    match key {
        "appearance.theme" => {
            let s: String = serde_json::from_value(value.clone())
                .map_err(|_| AppError::invalid_arg("appearance.theme must be a string"))?;
            if !matches!(s.as_str(), "system" | "dark" | "light") {
                return Err(AppError::invalid_arg(
                    "appearance.theme must be one of 'system', 'dark', 'light'",
                ));
            }
            serde_json::to_string(&s).map_err(|e| AppError::internal(e.to_string()))
        }
        "appearance.language" => {
            let s: String = serde_json::from_value(value.clone())
                .map_err(|_| AppError::invalid_arg("appearance.language must be a string"))?;
            let trimmed = s.trim();
            if trimmed.is_empty() || trimmed.len() > 16 {
                return Err(AppError::invalid_arg(
                    "appearance.language must be a non-empty locale code (<= 16 chars)",
                ));
            }
            serde_json::to_string(trimmed).map_err(|e| AppError::internal(e.to_string()))
        }
        "player.defaultVolume" => {
            let v: u8 = serde_json::from_value(value.clone())
                .map_err(|_| AppError::invalid_arg("player.defaultVolume must be an integer 0..=100"))?;
            if v > 100 {
                return Err(AppError::invalid_arg("player.defaultVolume must be <= 100"));
            }
            serde_json::to_string(&v).map_err(|e| AppError::internal(e.to_string()))
        }
        "player.hwdec" => {
            let s: String = serde_json::from_value(value.clone())
                .map_err(|_| AppError::invalid_arg("player.hwdec must be a string"))?;
            if !matches!(s.as_str(), "auto" | "d3d11va" | "no") {
                return Err(AppError::invalid_arg(
                    "player.hwdec must be one of 'auto', 'd3d11va', 'no'",
                ));
            }
            serde_json::to_string(&s).map_err(|e| AppError::internal(e.to_string()))
        }
        "player.autoSkipIntro" | "player.autoSkipCredits" | "player.smbDirectUncFallback" => {
            let b: bool = serde_json::from_value(value.clone())
                .map_err(|_| AppError::invalid_arg(format!("{key} must be a boolean")))?;
            serde_json::to_string(&b).map_err(|e| AppError::internal(e.to_string()))
        }
        "library.defaultCatalogId" => {
            let id: Option<String> = serde_json::from_value(value.clone()).map_err(|_| {
                AppError::invalid_arg("library.defaultCatalogId must be a string or null")
            })?;
            serde_json::to_string(&id).map_err(|e| AppError::internal(e.to_string()))
        }
        _ => Err(AppError::non_retryable(
            "settings.unknownKey",
            format!("Setting key '{key}' is not in the allowlist"),
        )),
    }
}

/// Default JSON value for an allowlisted setting key when unset in DB.
pub fn default_setting_value(key: &str) -> AppResult<JsonValue> {
    match key {
        "appearance.theme" => Ok(JsonValue::String("dark".into())),
        "appearance.language" => Ok(JsonValue::String("zh-CN".into())),
        "player.defaultVolume" => Ok(serde_json::json!(80)),
        "player.hwdec" => Ok(JsonValue::String("auto".into())),
        "player.autoSkipIntro" => Ok(JsonValue::Bool(false)),
        "player.autoSkipCredits" => Ok(JsonValue::Bool(false)),
        "player.smbDirectUncFallback" => Ok(JsonValue::Bool(false)),
        "library.defaultCatalogId" => Ok(JsonValue::Null),
        _ => Err(AppError::non_retryable(
            "settings.unknownKey",
            format!("Setting key '{key}' is not in the allowlist"),
        )),
    }
}

/// Helper to query whether hidden diagnostic UNC direct-read fallback is enabled (default: false).
pub async fn is_smb_direct_unc_fallback_enabled(db: &Db) -> bool {
    db.get_setting_raw("player.smbDirectUncFallback")
        .await
        .ok()
        .flatten()
        .and_then(|r| r.value.as_bool())
        .unwrap_or(false)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingChangedEvent {
    pub key: String,
    pub value: JsonValue,
    pub rev: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetSettingRequest {
    pub key: String,
    pub value: JsonValue,
    pub expected_rev: Option<i64>,
}

/// Get a single allowlisted setting (returns default with `rev: 0` if not yet written).
#[tauri::command]
pub async fn settings_get(
    window: WebviewWindow,
    db: State<'_, Db>,
    key: String,
) -> AppResult<SettingRecord> {
    require_window_label(&window, &["main", "settings", "player"], "settings_get")?;
    let default_val = default_setting_value(&key)?;
    if let Some(rec) = db.get_setting_raw(&key).await? {
        Ok(rec)
    } else {
        Ok(SettingRecord {
            key,
            value: default_val,
            rev: 0,
            modified_at: 0,
        })
    }
}

/// Get all allowlisted settings merged with defaults.
#[tauri::command]
pub async fn settings_get_all(
    window: WebviewWindow,
    db: State<'_, Db>,
) -> AppResult<Vec<SettingRecord>> {
    require_window_label(&window, &["main", "settings", "player"], "settings_get_all")?;
    let stored = db.list_settings_raw().await?;
    let mut by_key: std::collections::HashMap<String, SettingRecord> =
        stored.into_iter().map(|r| (r.key.clone(), r)).collect();

    let mut out = Vec::with_capacity(ALLOWED_SETTING_KEYS.len());
    for &key in ALLOWED_SETTING_KEYS {
        if let Some(rec) = by_key.remove(key) {
            out.push(rec);
        } else {
            out.push(SettingRecord {
                key: key.to_string(),
                value: default_setting_value(key)?,
                rev: 0,
                modified_at: 0,
            });
        }
    }
    Ok(out)
}

/// Update an allowlisted setting with optimistic concurrency (`rev`) and broadcast `settings://changed`.
#[tauri::command]
pub async fn settings_set(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    request: SetSettingRequest,
) -> AppResult<SettingRecord> {
    require_window_label(&window, &["main", "settings"], "settings_set")?;
    let canonical_json = validate_setting_value(&request.key, &request.value)?;
    let record = db
        .set_setting_raw(request.key, canonical_json, request.expected_rev)
        .await?;

    let _ = app.emit(
        "settings://changed",
        SettingChangedEvent {
            key: record.key.clone(),
            value: record.value.clone(),
            rev: record.rev,
        },
    );
    Ok(record)
}
