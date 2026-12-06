//! Phase 4 workspace domain modules: viewing environments, home boards, sensitive service configs,
//! search history, subscriptions/reminders/downloads, feedback, local backup, cache management,
//! window geometry persistence, and application info.

pub mod boards;
pub mod cache;
pub mod environments;
pub mod service_config;
pub mod watch;
pub mod window;

#[cfg(test)]
mod tests;

use crate::error::{require_window_label, AppResult};
use crate::storage::{db::Db, secrets::SecretStore};
pub use rex_core::workspace::AboutInfoDto;
use rex_core::workspace::PlatformAboutInfo;
use tauri::{State, WebviewWindow};

/// Read-only application diagnostics & version info (`main` and `settings` windows only).
#[tauri::command]
pub async fn app_get_about_info(
    window: WebviewWindow,
    db: State<'_, Db>,
    secrets: State<'_, SecretStore>,
) -> AppResult<AboutInfoDto> {
    require_window_label(&window, &["main", "settings"], "app_get_about_info")?;
    about_info_core(&db, &secrets).await
}

async fn about_info_core(db: &Db, secrets: &SecretStore) -> AppResult<AboutInfoDto> {
    rex_core::workspace::about_info_core(
        db,
        secrets,
        PlatformAboutInfo {
            app_name: "Rex for Windows".into(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            ui_version: tauri::VERSION.into(),
            webview_version: tauri::webview_version().ok(),
            libmpv_api_version: Some("2.x".into()),
            platform: std::env::consts::OS.into(),
            device_id: None,
            device_name: None,
            data_dir: db
                .data_dir()
                .file_name()
                .and_then(|s| s.to_str())
                .map(|name| format!("%LOCALAPPDATA%\\{name}")),
        },
    )
    .await
}
