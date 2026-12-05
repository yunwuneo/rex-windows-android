//! Cache statistics and safe category clearing (§3.3, P4-B8).
//!
//! Permanent forbidden zones (NEVER touched by any cache clear operation, including `allSafe`):
//! - `rex.db::script_storage` (`Widget.storage`)
//! - `%LOCALAPPDATA%/imported-scripts/`
//! - `%LOCALAPPDATA%/avatars/`
//! - User business tables (`catalogs`, `environments`, `home_boards`, `user_media_state`, `playback_events`, `service_configs`, etc.)

use std::fs;
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State, WebviewWindow};
use tokio::sync::Mutex;

use crate::error::{now_unix_ms, require_window_label, AppError, AppResult, Bytes};
use crate::player::coordinator::PlaybackCoordinator;
use crate::rexscript::manager::ScriptEngineHub;
use crate::storage::db::{map_sqlite_err, Db};
use crate::workspace::watch::resolve_controlled_download_path;

#[derive(Clone, Default)]
pub struct CacheMaintenanceLock {
    lock: Arc<Mutex<()>>,
}

impl CacheMaintenanceLock {
    pub fn new() -> Self {
        Self::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CacheCategory {
    Images,
    ScriptResults,
    ScriptSharedCache,
    MediaMetadata,
    TempSubtitles,
    VideoCache,
    Downloads,
    Models,
    AllSafe,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheCategoryStatDto {
    pub category: CacheCategory,
    pub size_bytes: Bytes,
    pub item_count: i64,
    pub safe_to_auto_clear: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheStatsDto {
    pub data_dir_display: String,
    pub total_bytes: Bytes,
    pub free_disk_bytes: Option<Bytes>,
    pub categories: Vec<CacheCategoryStatDto>,
    pub measured_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheClearResultDto {
    pub category: CacheCategory,
    pub freed_bytes: Bytes,
    pub skipped_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheClearedEvent {
    pub category: CacheCategory,
    pub freed_bytes: Bytes,
}

/// Recursively measure regular file bytes & count inside `dir` (never following symlinks).
fn measure_dir_safe(dir: &Path) -> (u64, i64) {
    let Ok(meta) = fs::symlink_metadata(dir) else {
        return (0, 0);
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return (0, 0);
    }
    let mut total_bytes: u64 = 0;
    let mut total_count: i64 = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let Ok(m) = fs::symlink_metadata(&p) else {
                continue;
            };
            if m.file_type().is_symlink() {
                continue;
            }
            if m.is_dir() {
                stack.push(p);
            } else if m.is_file() {
                total_bytes = total_bytes.saturating_add(m.len());
                total_count += 1;
            }
        }
    }
    (total_bytes, total_count)
}

/// Remove regular files inside `dir` without following symlinks; skips locked files.
/// Returns `(freed_bytes, skipped_count)`.
fn clear_dir_files_safe(dir: &Path) -> (u64, usize) {
    let Ok(meta) = fs::symlink_metadata(dir) else {
        return (0, 0);
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return (0, 0);
    }
    let mut freed: u64 = 0;
    let mut skipped: usize = 0;
    let Ok(entries) = fs::read_dir(dir) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(m) = fs::symlink_metadata(&p) else {
            continue;
        };
        if m.file_type().is_symlink() {
            skipped += 1;
            continue;
        }
        if m.is_dir() {
            let (sub_freed, sub_skipped) = clear_dir_files_safe(&p);
            freed = freed.saturating_add(sub_freed);
            skipped += sub_skipped;
            let _ = fs::remove_dir(&p);
        } else if m.is_file() {
            let len = m.len();
            match fs::remove_file(&p) {
                Ok(()) => freed = freed.saturating_add(len),
                Err(_) => skipped += 1,
            }
        }
    }
    (freed, skipped)
}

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
    let data_dir = db.data_dir().to_path_buf();

    // 1. Disk directory measurements on blocking thread.
    let dir_for_scan = data_dir.clone();
    let (img_disk, sub_disk, vid_disk, dl_disk, mod_disk, free_disk_bytes) =
        tokio::task::spawn_blocking(move || {
            (
                measure_dir_safe(&dir_for_scan.join("image-cache")),
                measure_dir_safe(&dir_for_scan.join("rexscript-subtitles")),
                measure_dir_safe(&dir_for_scan.join("video-cache")),
                measure_dir_safe(&dir_for_scan.join("downloads")),
                measure_dir_safe(&dir_for_scan.join("models")),
                free_disk_space(&dir_for_scan),
            )
        })
        .await
        .map_err(|e| AppError::internal(format!("Cache stat scan panicked: {e}")))?;

    // 2. cache.db measurements.
    let (img_rows, script_res_bytes, script_res_rows, meta_bytes, meta_rows) = db
        .cache_read(|conn| {
            let img_rows: i64 = conn
                .query_row("SELECT COUNT(*) FROM image_cache", [], |r| r.get(0))
                .unwrap_or(0);
            let (sr_b, sr_c): (i64, i64) = conn
                .query_row(
                    "SELECT COALESCE(SUM(length(CAST(payload_json AS BLOB))), 0), COUNT(*) FROM script_results",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap_or((0, 0));
            let (mi_b, mi_c): (i64, i64) = conn
                .query_row(
                    "SELECT COALESCE(SUM(length(CAST(payload_json AS BLOB))), 0), COUNT(*) FROM media_items",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap_or((0, 0));
            let (api_b, api_c): (i64, i64) = conn
                .query_row(
                    "SELECT COALESCE(SUM(length(CAST(payload_json AS BLOB))), 0), COUNT(*) FROM api_response_cache",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap_or((0, 0));
            Ok((
                img_rows,
                sr_b.max(0) as u64,
                sr_c,
                mi_b.max(0) as u64 + api_b.max(0) as u64,
                mi_c + api_c,
            ))
        })
        .await?;

    // 3. rex.db measurements (script_shared_cache + downloads count; NEVER script_storage).
    let (shared_bytes, shared_rows, dl_rows) = db
        .read(|conn| {
            let (sh_b, sh_c): (i64, i64) = conn
                .query_row(
                    "SELECT COALESCE(SUM(length(CAST(value_json AS BLOB))), 0), COUNT(*) FROM script_shared_cache",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap_or((0, 0));
            let dl_c: i64 = conn
                .query_row("SELECT COUNT(*) FROM downloads", [], |r| r.get(0))
                .unwrap_or(0);
            Ok((sh_b.max(0) as u64, sh_c, dl_c))
        })
        .await?;

    let categories = vec![
        CacheCategoryStatDto {
            category: CacheCategory::Images,
            size_bytes: Bytes(img_disk.0),
            item_count: img_rows.max(img_disk.1),
            safe_to_auto_clear: true,
        },
        CacheCategoryStatDto {
            category: CacheCategory::ScriptResults,
            size_bytes: Bytes(script_res_bytes),
            item_count: script_res_rows,
            safe_to_auto_clear: true,
        },
        CacheCategoryStatDto {
            category: CacheCategory::ScriptSharedCache,
            size_bytes: Bytes(shared_bytes),
            item_count: shared_rows,
            safe_to_auto_clear: false,
        },
        CacheCategoryStatDto {
            category: CacheCategory::MediaMetadata,
            size_bytes: Bytes(meta_bytes),
            item_count: meta_rows,
            safe_to_auto_clear: true,
        },
        CacheCategoryStatDto {
            category: CacheCategory::TempSubtitles,
            size_bytes: Bytes(sub_disk.0),
            item_count: sub_disk.1,
            safe_to_auto_clear: true,
        },
        CacheCategoryStatDto {
            category: CacheCategory::VideoCache,
            size_bytes: Bytes(vid_disk.0),
            item_count: vid_disk.1,
            safe_to_auto_clear: true,
        },
        CacheCategoryStatDto {
            category: CacheCategory::Downloads,
            size_bytes: Bytes(dl_disk.0),
            item_count: dl_rows.max(dl_disk.1),
            safe_to_auto_clear: false,
        },
        CacheCategoryStatDto {
            category: CacheCategory::Models,
            size_bytes: Bytes(mod_disk.0),
            item_count: mod_disk.1,
            safe_to_auto_clear: false,
        },
    ];

    let total: u64 = categories
        .iter()
        .fold(0u64, |acc, c| acc.saturating_add(c.size_bytes.raw()));

    Ok(CacheStatsDto {
        data_dir_display: "%LOCALAPPDATA%\\com.rex.windows".to_string(),
        total_bytes: Bytes(total),
        free_disk_bytes,
        categories,
        measured_at: now_unix_ms(),
    })
}

async fn clear_single_category_locked(
    db: &Db,
    hub: &ScriptEngineHub,
    has_active_playback: bool,
    category: CacheCategory,
) -> AppResult<(u64, usize)> {
    let data_dir = db.data_dir().to_path_buf();
    match category {
        CacheCategory::Images => {
            db.cache_write(|tx| {
                tx.execute("DELETE FROM image_cache", [])
                    .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await?;
            let dir = data_dir.join("image-cache");
            let (freed, skipped) = tokio::task::spawn_blocking(move || clear_dir_files_safe(&dir))
                .await
                .map_err(|e| AppError::non_retryable("cache.clearFailed", e.to_string()))?;
            Ok((freed, skipped))
        }
        CacheCategory::ScriptResults => {
            let before_bytes: u64 = db
                .cache_read(|conn| {
                    let b: i64 = conn
                        .query_row(
                            "SELECT COALESCE(SUM(length(CAST(payload_json AS BLOB))), 0) FROM script_results",
                            [],
                            |r| r.get(0),
                        )
                        .unwrap_or(0);
                    Ok(b.max(0) as u64)
                })
                .await?;
            // Hard rule (P4-B8): MUST go through ScriptEngineHub::clear_caches(false) to bump epoch FIRST!
            hub.clear_caches(false).await?;
            Ok((before_bytes, 0))
        }
        CacheCategory::ScriptSharedCache => Ok((hub.clear_shared_cache_only().await?, 0)),
        CacheCategory::MediaMetadata => {
            let freed: u64 = db
                .cache_write(|tx| {
                    let mi_b: i64 = tx
                        .query_row(
                            "SELECT COALESCE(SUM(length(CAST(payload_json AS BLOB))), 0) FROM media_items",
                            [],
                            |r| r.get(0),
                        )
                        .unwrap_or(0);
                    let api_b: i64 = tx
                        .query_row(
                            "SELECT COALESCE(SUM(length(CAST(payload_json AS BLOB))), 0) FROM api_response_cache",
                            [],
                            |r| r.get(0),
                        )
                        .unwrap_or(0);
                    tx.execute("DELETE FROM media_items", [])
                        .map_err(map_sqlite_err)?;
                    tx.execute("DELETE FROM api_response_cache", [])
                        .map_err(map_sqlite_err)?;
                    Ok(mi_b.max(0) as u64 + api_b.max(0) as u64)
                })
                .await?;
            Ok((freed, 0))
        }
        CacheCategory::TempSubtitles => {
            if has_active_playback {
                // Do not disrupt active playback session subtitles (§3.3).
                let dir = data_dir.join("rexscript-subtitles");
                let (_, count) = tokio::task::spawn_blocking(move || measure_dir_safe(&dir))
                    .await
                    .unwrap_or((0, 0));
                return Ok((0, count.max(0) as usize));
            }
            let dir = data_dir.join("rexscript-subtitles");
            let (freed, skipped) = tokio::task::spawn_blocking(move || clear_dir_files_safe(&dir))
                .await
                .map_err(|e| AppError::non_retryable("cache.clearFailed", e.to_string()))?;
            Ok((freed, skipped))
        }
        CacheCategory::VideoCache => {
            let dir = data_dir.join("video-cache");
            let (freed, skipped) = tokio::task::spawn_blocking(move || clear_dir_files_safe(&dir))
                .await
                .map_err(|e| AppError::non_retryable("cache.clearFailed", e.to_string()))?;
            Ok((freed, skipped))
        }
        CacheCategory::Downloads => {
            let (active_count, rel_paths): (i64, Vec<String>) = db
                .read(|conn| {
                    let active: i64 = conn
                        .query_row(
                            "SELECT COUNT(*) FROM downloads WHERE status = 'downloading'",
                            [],
                            |r| r.get(0),
                        )
                        .map_err(map_sqlite_err)?;
                    let mut stmt = conn
                        .prepare(
                            "SELECT local_rel_path FROM downloads WHERE local_rel_path IS NOT NULL",
                        )
                        .map_err(map_sqlite_err)?;
                    let paths: Vec<String> = stmt
                        .query_map([], |r| r.get(0))
                        .map_err(map_sqlite_err)?
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(map_sqlite_err)?;
                    Ok((active, paths))
                })
                .await?;

            if active_count > 0 {
                return Err(AppError::non_retryable(
                    "download.activeCannotDelete",
                    "Cannot clear downloads while a download is actively in progress",
                ));
            }

            let mut freed: u64 = 0;
            let mut skipped: usize = 0;
            for rel in rel_paths {
                if let Ok(safe_path) = resolve_controlled_download_path(&data_dir, &rel) {
                    if let Ok(meta) = fs::symlink_metadata(&safe_path) {
                        if !meta.file_type().is_symlink() && meta.is_file() {
                            let len = meta.len();
                            if fs::remove_file(&safe_path).is_ok() {
                                freed = freed.saturating_add(len);
                            } else {
                                skipped += 1;
                            }
                        }
                    }
                }
            }
            let dl_dir = data_dir.join("downloads");
            let (extra_freed, extra_skipped) =
                tokio::task::spawn_blocking(move || clear_dir_files_safe(&dl_dir))
                    .await
                    .unwrap_or((0, 0));
            freed = freed.saturating_add(extra_freed);
            skipped += extra_skipped;

            db.write(|tx| {
                tx.execute("DELETE FROM downloads WHERE status != 'downloading'", [])
                    .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await?;
            Ok((freed, skipped))
        }
        CacheCategory::Models => {
            let dir = data_dir.join("models");
            let (freed, skipped) = tokio::task::spawn_blocking(move || clear_dir_files_safe(&dir))
                .await
                .map_err(|e| AppError::non_retryable("cache.clearFailed", e.to_string()))?;
            Ok((freed, skipped))
        }
        CacheCategory::AllSafe => {
            let mut total_freed: u64 = 0;
            let mut total_skipped: usize = 0;
            for cat in [
                CacheCategory::Images,
                CacheCategory::ScriptResults,
                CacheCategory::MediaMetadata,
                CacheCategory::TempSubtitles,
                CacheCategory::VideoCache,
            ] {
                let (f, s) = Box::pin(clear_single_category_locked(
                    db,
                    hub,
                    has_active_playback,
                    cat,
                ))
                .await?;
                total_freed = total_freed.saturating_add(f);
                total_skipped += s;
            }
            Ok((total_freed, total_skipped))
        }
    }
}

pub async fn cache_clear_category_core(
    db: &Db,
    hub: &ScriptEngineHub,
    maint_lock: &CacheMaintenanceLock,
    has_active_playback: bool,
    category: CacheCategory,
) -> AppResult<CacheClearResultDto> {
    let _guard = maint_lock.lock.try_lock().map_err(|_| {
        AppError::retryable(
            "cache.busy",
            "Another cache cleanup operation is already running",
        )
    })?;

    let (freed_bytes, skipped_count) =
        clear_single_category_locked(db, hub, has_active_playback, category).await?;

    // Non-blocking passive WAL checkpoint after cleanup (§3.3).
    let _ = db.wal_checkpoint_passive().await;

    Ok(CacheClearResultDto {
        category,
        freed_bytes: Bytes(freed_bytes),
        skipped_count,
    })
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
