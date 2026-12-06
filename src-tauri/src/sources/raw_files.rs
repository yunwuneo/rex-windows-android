pub use rex_core::sources::raw_files::*;

use crate::error::{require_window_label, AppError, AppResult};
use crate::player::coordinator::{PlaybackCoordinator, StartPlaybackResponse};
use crate::sources::smb::{
    parse_root_path_segments, verify_final_path_within_share, SmbSessionManager, SmbUrl,
};
use crate::storage::{db::Db, secrets::SecretStore};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State, WebviewWindow};

#[tauri::command]
pub async fn local_folder_list(
    window: WebviewWindow,
    db: State<'_, Db>,
) -> AppResult<Vec<LocalFolderView>> {
    require_window_label(&window, &["main", "settings"], "local_folder_list")?;
    rex_core::sources::raw_files::api::local_folder_list(&db).await
}

#[tauri::command]
pub async fn local_folder_pick_and_add(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    name: Option<String>,
) -> AppResult<LocalFolderView> {
    require_window_label(&window, &["main", "settings"], "local_folder_pick_and_add")?;
    let picked = tokio::task::spawn_blocking(pick_folder_win32)
        .await
        .map_err(|e| AppError::internal(format!("Folder picker task panicked: {e}")))??;
    let Some(path) = picked else {
        return Err(AppError::non_retryable(
            "localFolder.cancelled",
            "User cancelled folder selection",
        ));
    };
    let view = register_local_folder_core(&db, &path, name).await?;
    emit_library_source_changed(
        &crate::events::TauriEventSink::new(app),
        "local_folder",
        "added",
        view.id.clone(),
    );
    Ok(view)
}

#[tauri::command]
pub async fn local_folder_remove(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    folder_id: String,
) -> AppResult<()> {
    require_window_label(&window, &["main", "settings"], "local_folder_remove")?;
    rex_core::sources::raw_files::api::local_folder_remove(
        &crate::events::TauriEventSink::new(app),
        &db,
        folder_id,
    )
    .await
}

#[tauri::command]
pub async fn raw_files_list(
    window: WebviewWindow,
    db: State<'_, Db>,
    secrets: State<'_, SecretStore>,
    smb_sessions: State<'_, SmbSessionManager>,
    request: RawFilesListRequest,
) -> AppResult<RawFilesListResponse> {
    require_window_label(&window, &["main"], "raw_files_list")?;
    rex_core::sources::raw_files::api::raw_files_list(&db, &secrets, &smb_sessions, request).await
}

#[tauri::command]
pub async fn playback_start_raw_file(
    window: WebviewWindow,
    db: State<'_, Db>,
    coordinator: State<'_, PlaybackCoordinator>,
    request: StartRawFilePlaybackRequest,
) -> AppResult<StartPlaybackResponse> {
    require_window_label(&window, &["main"], "playback_start_raw_file")?;
    let leaf_name = validate_raw_file_playback_segments(&request.rel_segments)?;
    let title = request
        .title
        .filter(|s| !s.trim().is_empty())
        .or(Some(leaf_name));

    match request.root_kind {
        RawRootKind::LocalFolder => {
            let folder = get_local_folder_db(&db, request.root_id.trim())
                .await?
                .ok_or_else(|| {
                    AppError::non_retryable(
                        "rawFiles.rootNotFound",
                        format!("Local folder '{}' not found", request.root_id),
                    )
                })?;
            let root = PathBuf::from(&folder.root_path);
            let app_data_dir = db.data_dir().to_path_buf();
            let segs = request.rel_segments;
            let file_path = tokio::task::spawn_blocking(move || {
                resolve_local_folder_target(&root, &app_data_dir, &segs, false)
            })
            .await
            .map_err(|e| AppError::internal(format!("Local folder resolve panicked: {e}")))??;

            coordinator
                .start_raw_file_local(
                    folder.id,
                    PathBuf::from(folder.root_path),
                    file_path,
                    title,
                    request.start_ticks,
                )
                .await
        }
        RawRootKind::SmbShare => {
            let share = db
                .get_smb_share(request.root_id.trim())
                .await?
                .ok_or_else(|| {
                    AppError::non_retryable(
                        "rawFiles.rootNotFound",
                        format!("SMB share '{}' not found", request.root_id),
                    )
                })?;
            let mut full_segs = parse_root_path_segments(&share.root_path)?;
            full_segs.extend(request.rel_segments);
            let smb_url = SmbUrl {
                host: share.host,
                host_norm: share.host_norm,
                port: share.port,
                share: share.share,
                share_norm: share.share_norm,
                segments: full_segs,
            };
            coordinator
                .start_raw_file_smb(smb_url, title, request.start_ticks)
                .await
        }
    }
}

#[cfg(target_os = "windows")]
fn pick_folder_win32() -> AppResult<Option<PathBuf>> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::ERROR_CANCELLED;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS,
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
                        "localFolder.dialogFailed",
                        format!("Folder dialog init failed: {e}"),
                    )
                })?;
            let opts = dialog.GetOptions().unwrap_or_default();
            let _ =
                dialog.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST);
            let title = wide_nul("选择本地媒体文件夹");
            let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));

            match dialog.Show(None) {
                Ok(()) => {}
                Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
                Err(e) => {
                    return Err(AppError::non_retryable(
                        "localFolder.dialogFailed",
                        format!("Folder dialog failed: {e}"),
                    ));
                }
            }

            let item = dialog.GetResult().map_err(|e| {
                AppError::non_retryable(
                    "localFolder.dialogFailed",
                    format!("Dialog result failed: {e}"),
                )
            })?;
            let raw_path: PWSTR = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(|e| {
                AppError::non_retryable(
                    "localFolder.dialogFailed",
                    format!("Path read failed: {e}"),
                )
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
fn pick_folder_win32() -> AppResult<Option<PathBuf>> {
    Err(AppError::non_retryable(
        "localFolder.dialogFailed",
        "Native folder picker is only supported on Windows",
    ))
}

#[cfg(windows)]
pub(crate) fn verify_smb_dir_windows(
    unc_dir: &Path,
    host_norm: &str,
    share_norm: &str,
    root_segments: &[String],
) -> AppResult<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, GetFinalPathNameByHandleW, FILE_FLAG_BACKUP_SEMANTICS, FILE_NAME_NORMALIZED,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GETFINALPATHNAMEBYHANDLE_FLAGS,
        OPEN_EXISTING, VOLUME_NAME_DOS,
    };

    let mut wide: Vec<u16> = unc_dir.as_os_str().encode_wide().collect();
    wide.push(0);
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    }
    .map_err(|e| {
        AppError::non_retryable("rawFiles.ioError", format!("Failed opening SMB dir: {e}"))
    })?;

    let flags = GETFINALPATHNAMEBYHANDLE_FLAGS(FILE_NAME_NORMALIZED.0 | VOLUME_NAME_DOS.0);
    let needed = unsafe { GetFinalPathNameByHandleW(handle, &mut [], flags) };
    if needed == 0 {
        unsafe {
            let _ = CloseHandle(handle);
        }
        return Err(AppError::non_retryable(
            "rawFiles.outsideRoot",
            "Unable to resolve canonical SMB directory path",
        ));
    }
    let mut buf = vec![0u16; needed as usize + 1];
    let written = unsafe { GetFinalPathNameByHandleW(handle, &mut buf, flags) };
    unsafe {
        let _ = CloseHandle(handle);
    }
    if written == 0 || written as usize >= buf.len() {
        return Err(AppError::non_retryable(
            "rawFiles.outsideRoot",
            "Failed reading canonical SMB directory path",
        ));
    }
    let final_path = String::from_utf16_lossy(&buf[..written as usize]);
    verify_final_path_within_share(&final_path, host_norm, share_norm, root_segments).map_err(
        |_| {
            AppError::non_retryable(
                "rawFiles.outsideRoot",
                "SMB directory resolved outside authorized share root",
            )
        },
    )?;
    Ok(())
}
