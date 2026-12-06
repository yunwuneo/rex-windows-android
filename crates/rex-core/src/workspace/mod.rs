//! Phase 4 workspace domain modules: viewing environments, home boards, sensitive service configs,
//! search history, subscriptions/reminders/downloads, feedback, local backup, cache management,
//! window geometry persistence, and application info.

pub mod boards;
pub mod cache;
pub mod environments;
pub mod service_config;
pub mod watch;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppResult;
use crate::storage::db::{map_sqlite_err, Db};
use crate::storage::secrets::SecretStore;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AboutInfoDto {
    pub app_name: String,
    pub app_version: String,
    pub tauri_version: String,
    pub webview2_version: Option<String>,
    pub libmpv_api_version: Option<String>,
    pub rex_script_version: String,
    pub platform: String,
    pub arch: String,
    pub device_id: Option<String>,
    pub device_name: Option<String>,
    pub data_dir: Option<String>,
    pub build_channel: Option<String>,
    pub tmdb_key_configured: bool,
    pub self_hosted_sub_active: bool,
}

pub async fn about_info_core(
    db: &Db,
    secrets: &SecretStore,
    platform: PlatformAboutInfo,
) -> AppResult<AboutInfoDto> {
    let (tmdb_ref, device_id) = db
        .write(|tx| {
            let tmdb_ref: Option<String> = tx
                .query_row(
                    "SELECT api_key_ref FROM tmdb_config WHERE id = 1",
                    [],
                    |row| row.get::<_, Option<String>>(0),
                )
                .optional()
                .map_err(map_sqlite_err)?
                .flatten();
            let id_json: Option<String> = tx
                .query_row(
                    "SELECT value_json FROM app_settings WHERE key = 'installation.deviceId'",
                    [],
                    |row| row.get(0),
                )
                .optional()
                .map_err(map_sqlite_err)?;
            let device_id = id_json
                .and_then(|value| serde_json::from_str::<Uuid>(&value).ok())
                .filter(|id| id.get_version() == Some(uuid::Version::Random));
            let device_id = match device_id {
                Some(id) => id,
                None => {
                    let id = Uuid::new_v4();
                    tx.execute(
                        "INSERT INTO app_settings (key, value_json, rev, modified_at)
                     VALUES ('installation.deviceId', ?1, 1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json,
                         rev = rev + 1, modified_at = excluded.modified_at",
                        rusqlite::params![format!("\"{id}\""), crate::error::now_unix_ms()],
                    )
                    .map_err(map_sqlite_err)?;
                    id
                }
            };
            Ok((tmdb_ref, device_id))
        })
        .await?;
    let tmdb_key_configured = match tmdb_ref {
        Some(reference) if !reference.trim().is_empty() => secrets
            .get(&reference)
            .await
            .is_ok_and(|secret| !secret.trim().is_empty()),
        _ => false,
    };
    let self_hosted_sub_active = service_config::get_service_config_db(db, "self_hosted_sub")
        .await?
        .is_some_and(|row| {
            row.service_kind == "self_hosted_sub"
                && service_config::service_is_active(&row.config, row.secret_ref.is_some())
        });
    let build_channel = if cfg!(debug_assertions) {
        "dev"
    } else {
        "release"
    };
    Ok(AboutInfoDto {
        app_name: platform.app_name,
        app_version: platform.app_version,
        tauri_version: platform.ui_version,
        webview2_version: platform.webview_version,
        libmpv_api_version: platform.libmpv_api_version,
        rex_script_version: "0.0.6".to_string(),
        platform: platform.platform,
        arch: std::env::consts::ARCH.to_string(),
        device_id: platform.device_id.or_else(|| Some(device_id.to_string())),
        device_name: platform.device_name,
        data_dir: platform.data_dir,
        build_channel: Some(build_channel.to_string()),
        tmdb_key_configured,
        self_hosted_sub_active,
    })
}

pub struct PlatformAboutInfo {
    pub app_name: String,
    pub app_version: String,
    pub ui_version: String,
    pub webview_version: Option<String>,
    pub libmpv_api_version: Option<String>,
    pub platform: String,
    pub device_id: Option<String>,
    pub device_name: Option<String>,
    pub data_dir: Option<String>,
}
