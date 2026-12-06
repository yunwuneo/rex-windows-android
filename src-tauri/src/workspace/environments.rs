pub use rex_core::workspace::environments::*;

use crate::error::{require_window_label, AppError, AppResult};
use crate::storage::db::Db;
use serde_json::Value as JsonValue;
use std::{fs, path::PathBuf};
use tauri::{AppHandle, State, WebviewWindow};

#[tauri::command]
pub async fn environment_list(
    window: WebviewWindow,
    db: State<'_, Db>,
) -> AppResult<Vec<EnvironmentDto>> {
    require_window_label(&window, &["main", "settings"], "environment_list")?;
    rex_core::workspace::environments::api::environment_list(&db).await
}

#[tauri::command]
pub async fn environment_create(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    name: String,
    avatar_id: Option<String>,
    sidebar_config: Option<JsonValue>,
) -> AppResult<EnvironmentDto> {
    require_window_label(&window, &["main", "settings"], "environment_create")?;
    rex_core::workspace::environments::api::environment_create(
        &crate::events::TauriEventSink::new(app),
        &db,
        name,
        avatar_id,
        sidebar_config,
    )
    .await
}

#[tauri::command]
pub async fn environment_update(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    id: String,
    name: Option<String>,
    avatar_id: Option<String>,
    clear_custom_avatar: Option<bool>,
    active_board_id: Option<String>,
    sidebar_config: Option<JsonValue>,
    expected_rev: i64,
) -> AppResult<EnvironmentDto> {
    require_window_label(&window, &["main", "settings"], "environment_update")?;
    rex_core::workspace::environments::api::environment_update(
        &crate::events::TauriEventSink::new(app),
        &db,
        id,
        name,
        avatar_id,
        clear_custom_avatar,
        active_board_id,
        sidebar_config,
        expected_rev,
    )
    .await
}

#[tauri::command]
pub async fn environment_delete(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    id: String,
) -> AppResult<()> {
    require_window_label(&window, &["main", "settings"], "environment_delete")?;
    rex_core::workspace::environments::api::environment_delete(
        &crate::events::TauriEventSink::new(app),
        &db,
        id,
    )
    .await
}

#[tauri::command]
pub async fn environment_set_active(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    id: String,
) -> AppResult<EnvironmentDto> {
    require_window_label(&window, &["main", "settings"], "environment_set_active")?;
    rex_core::workspace::environments::api::environment_set_active(
        &crate::events::TauriEventSink::new(app),
        &db,
        id,
        window.label(),
    )
    .await
}

#[tauri::command]
pub async fn environment_reorder(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    ordered_ids: Vec<String>,
) -> AppResult<Vec<EnvironmentDto>> {
    require_window_label(&window, &["main", "settings"], "environment_reorder")?;
    rex_core::workspace::environments::api::environment_reorder(
        &crate::events::TauriEventSink::new(app),
        &db,
        ordered_ids,
    )
    .await
}

#[tauri::command]
pub async fn environment_pick_custom_avatar(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    environment_id: String,
) -> AppResult<EnvironmentDto> {
    require_window_label(
        &window,
        &["main", "settings"],
        "environment_pick_custom_avatar",
    )?;
    let env_id = environment_id.trim().to_string();
    if get_environment_db(&db, &env_id).await?.is_none() {
        return Err(AppError::non_retryable(
            "environment.notFound",
            format!("Environment '{env_id}' not found"),
        ));
    }

    let picked = tokio::task::spawn_blocking(pick_avatar_file_win32)
        .await
        .map_err(|e| AppError::internal(format!("Avatar picker task panicked: {e}")))??;
    let Some(path) = picked else {
        return Err(AppError::non_retryable(
            "environment.cancelled",
            "User cancelled avatar selection",
        ));
    };

    let bytes = tokio::task::spawn_blocking(move || -> AppResult<Vec<u8>> {
        let meta = fs::symlink_metadata(&path).map_err(|e| {
            AppError::non_retryable(
                "environment.avatarInvalid",
                format!("Cannot read file: {e}"),
            )
        })?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(AppError::non_retryable(
                "environment.avatarInvalid",
                "Selected avatar must be a regular file",
            ));
        }
        if meta.len() > MAX_AVATAR_BYTES as u64 {
            return Err(AppError::non_retryable(
                "environment.avatarInvalid",
                "Avatar image exceeds 2 MiB maximum size",
            ));
        }
        fs::read(&path).map_err(|e| {
            AppError::non_retryable(
                "environment.avatarInvalid",
                format!("Failed reading file: {e}"),
            )
        })
    })
    .await
    .map_err(|e| AppError::internal(format!("Avatar read task panicked: {e}")))??;

    let dto = save_custom_avatar_bytes_core(&db, &env_id, &bytes).await?;
    let active = get_active_environment_id(&db).await;
    emit_environment_changed(
        &crate::events::TauriEventSink::new(app),
        "avatarUpdated",
        dto.id.clone(),
        active,
        dto.rev,
    );
    Ok(dto)
}

#[tauri::command]
pub async fn environment_save_route(
    window: WebviewWindow,
    db: State<'_, Db>,
    environment_id: String,
    route: JsonValue,
) -> AppResult<()> {
    require_window_label(&window, &["main"], "environment_save_route")?;
    rex_core::workspace::environments::api::environment_save_route(&db, environment_id, route).await
}

#[cfg(target_os = "windows")]
fn pick_avatar_file_win32() -> AppResult<Option<PathBuf>> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::ERROR_CANCELLED;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST,
        SIGDN_FILESYSPATH,
    };

    fn wide_nul(s: &str) -> Vec<u16> {
        let mut v: Vec<u16> = s.encode_utf16().collect();
        v.push(0);
        v
    }

    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr.is_ok();
        let res = (|| -> AppResult<Option<PathBuf>> {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(|e| {
                    AppError::non_retryable(
                        "environment.dialogFailed",
                        format!("Dialog init failed: {e}"),
                    )
                })?;

            let opts = dialog.GetOptions().unwrap_or_default();
            let _ = dialog
                .SetOptions(opts | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST);
            let title = wide_nul("选择自定义头像");
            let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));

            let label = wide_nul("图片文件 (PNG, JPEG, WebP)");
            let spec = wide_nul("*.png;*.jpg;*.jpeg;*.webp");
            let filters = [COMDLG_FILTERSPEC {
                pszName: PCWSTR(label.as_ptr()),
                pszSpec: PCWSTR(spec.as_ptr()),
            }];
            let _ = dialog.SetFileTypes(&filters);

            match dialog.Show(None) {
                Ok(()) => {}
                Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
                Err(e) => {
                    return Err(AppError::non_retryable(
                        "environment.dialogFailed",
                        format!("Avatar dialog error: {e}"),
                    ));
                }
            }

            let item = dialog.GetResult().map_err(|e| {
                AppError::non_retryable(
                    "environment.dialogFailed",
                    format!("Dialog result error: {e}"),
                )
            })?;
            let raw_path: PWSTR = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(|e| {
                AppError::non_retryable("environment.dialogFailed", format!("Path read error: {e}"))
            })?;
            let path_str = raw_path.to_string().unwrap_or_default();
            CoTaskMemFree(Some(raw_path.0.cast()));
            if path_str.is_empty() {
                Ok(None)
            } else {
                Ok(Some(PathBuf::from(path_str)))
            }
        })();
        if should_uninit {
            CoUninitialize();
        }
        res
    }
}

#[cfg(not(target_os = "windows"))]
fn pick_avatar_file_win32() -> AppResult<Option<PathBuf>> {
    Err(AppError::non_retryable(
        "environment.dialogFailed",
        "Native avatar picker is only supported on Windows",
    ))
}
