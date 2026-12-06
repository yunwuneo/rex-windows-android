use crate::error::{require_window_label, AppResult, Bytes};
use crate::player::coordinator::PlaybackCoordinator;
use crate::rexscript::manager::ScriptEngineHub;
use crate::storage::db::Db;
pub use rex_core::workspace::cache::*;
use std::path::Path;
use tauri::{AppHandle, Emitter, State, WebviewWindow};

#[cfg(windows)]
fn free_disk_space(path: &Path) -> Option<Bytes> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut available = 0;
    // The NUL-terminated buffer and the output pointer are valid for the call.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut available), None, None) }
        .ok()
        .map(|()| Bytes(available))
}

#[cfg(not(windows))]
fn free_disk_space(_path: &Path) -> Option<Bytes> {
    None
}

pub async fn cache_get_stats_core(db: &Db) -> AppResult<CacheStatsDto> {
    rex_core::workspace::cache::cache_get_stats_core(
        db,
        "%LOCALAPPDATA%\\com.rex.windows",
        free_disk_space,
    )
    .await
}

#[tauri::command]
pub async fn cache_get_stats(window: WebviewWindow, db: State<'_, Db>) -> AppResult<CacheStatsDto> {
    require_window_label(&window, &["settings"], "cache_get_stats")?;
    cache_get_stats_core(&db).await
}

#[tauri::command]
pub async fn cache_clear_category(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    hub: State<'_, ScriptEngineHub>,
    coordinator: State<'_, PlaybackCoordinator>,
    maint_lock: State<'_, CacheMaintenanceLock>,
    category: CacheCategory,
) -> AppResult<CacheClearResultDto> {
    require_window_label(&window, &["settings"], "cache_clear_category")?;
    let active_playback = coordinator.has_active_session().await;
    let res = cache_clear_category_core(&db, &hub, &maint_lock, active_playback, category).await?;
    let ev = CacheClearedEvent {
        category: res.category,
        freed_bytes: res.freed_bytes,
    };
    let _ = app.emit_to("main", "cache://cleared", ev.clone());
    let _ = app.emit_to("settings", "cache://cleared", ev);
    Ok(res)
}
