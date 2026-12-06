//! Search history, subscriptions, episode reminders, downloads, feedback records, and local config backup.

use crate::events::EventSink;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use uuid::Uuid;

use crate::error::{now_unix_ms, AppError, AppResult, Bytes};
use crate::sources::smb::validate_smb_segment;
use crate::storage::db::{
    check_safe_rev, map_sqlite_err, Db, SettingRecord, DEFAULT_BOARD_SECTIONS_JSON,
    LATEST_CACHE_SCHEMA_VERSION, LATEST_MAIN_SCHEMA_VERSION,
};
use crate::storage::{
    emit_setting_changed, validate_platform_setting, ALLOWED_SETTING_KEYS, ANDROID_SETTING_KEYS,
};
use crate::workspace::boards::{
    emit_board_changed, redact_board_section_parameters, scan_json_ast_safety, strip_install_ids,
    validate_board_name, validate_board_sections, BoardSection, MAX_BOARD_JSON_DEPTH,
};

use super::environments::{emit_environment_changed, validate_avatar_id, validate_env_name};

pub const MAX_SEARCH_HISTORY_PER_ENV: i64 = 100;
pub const MAX_BACKUP_IMPORT_BYTES: usize = 4 * 1024 * 1024; // 4 MiB

// ============================================================================
// Search History
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHistoryDto {
    pub id: String,
    pub environment_id: String,
    pub query: String,
    pub source_scope: String,
    pub created_at: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHistoryListRequest {
    pub environment_id: String,
    pub limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHistoryAddRequest {
    pub environment_id: String,
    pub query: String,
    pub source_scope: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdOnlyRequest {
    pub id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvIdOnlyRequest {
    pub environment_id: String,
}

pub async fn search_history_add_core(
    db: &Db,
    environment_id: String,
    query: String,
    source_scope: Option<String>,
) -> AppResult<SearchHistoryDto> {
    let trimmed = query.trim().to_string();
    if trimmed.is_empty()
        || trimmed.chars().count() > 200
        || trimmed.chars().any(|c| c.is_control())
    {
        return Err(AppError::invalid_arg(
            "Search query must be 1..=200 printable characters",
        ));
    }
    let query_norm = trimmed.to_lowercase();
    let scope = source_scope
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("all")
        .to_string();
    if scope.len() > 64 || scope.chars().any(|c| c.is_control()) {
        return Err(AppError::invalid_arg("Invalid search sourceScope"));
    }

    let id = Uuid::new_v4().to_string();
    let now = now_unix_ms();

    db.write(move |tx| {
        tx.execute(
            "INSERT INTO search_history (id, environment_id, query, query_norm, source_scope, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(environment_id, query_norm, source_scope) DO UPDATE SET
                 query = excluded.query,
                 created_at = excluded.created_at",
            rusqlite::params![id, environment_id, trimmed, query_norm, scope, now],
        )
        .map_err(map_sqlite_err)?;

        // Prune oldest records beyond per-environment cap (100) in the same transaction (§1.2).
        tx.execute(
            "DELETE FROM search_history
             WHERE environment_id = ?1
               AND id NOT IN (
                   SELECT id FROM search_history
                   WHERE environment_id = ?1
                   ORDER BY created_at DESC, rowid DESC
                   LIMIT ?2
               )",
            rusqlite::params![environment_id, MAX_SEARCH_HISTORY_PER_ENV],
        )
        .map_err(map_sqlite_err)?;

        tx.query_row(
            "SELECT id, environment_id, query, source_scope, created_at
             FROM search_history
             WHERE environment_id = ?1 AND query_norm = ?2 AND source_scope = ?3",
            rusqlite::params![environment_id, query_norm, scope],
            |r| {
                Ok(SearchHistoryDto {
                    id: r.get(0)?,
                    environment_id: r.get(1)?,
                    query: r.get(2)?,
                    source_scope: r.get(3)?,
                    created_at: r.get(4)?,
                })
            },
        )
        .map_err(map_sqlite_err)
    })
    .await
}

pub async fn search_history_list_core(
    db: &Db,
    environment_id: String,
    limit: Option<u32>,
) -> AppResult<Vec<SearchHistoryDto>> {
    let lim = i64::from(limit.unwrap_or(50).clamp(1, 100));
    db.read(move |conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, environment_id, query, source_scope, created_at
                 FROM search_history
                 WHERE environment_id = ?1
                 ORDER BY created_at DESC, rowid DESC
                 LIMIT ?2",
            )
            .map_err(map_sqlite_err)?;
        let rows = stmt
            .query_map(rusqlite::params![environment_id, lim], |r| {
                Ok(SearchHistoryDto {
                    id: r.get(0)?,
                    environment_id: r.get(1)?,
                    query: r.get(2)?,
                    source_scope: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })
            .map_err(map_sqlite_err)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(map_sqlite_err)?);
        }
        Ok(out)
    })
    .await
}

// ============================================================================
// Subscriptions
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionDto {
    pub id: String,
    pub environment_id: String,
    pub source_kind: String,
    pub catalog_id: Option<String>,
    pub install_id: Option<String>,
    pub external_id: String,
    pub media_type: String,
    pub title: String,
    pub poster_url: Option<String>,
    pub tmdb_id: Option<String>,
    pub imdb_id: Option<String>,
    pub status: String,
    pub next_air_date: Option<String>,
    pub next_season: Option<i64>,
    pub next_episode: Option<i64>,
    pub notify_enabled: bool,
    pub metadata: JsonValue,
    pub rev: i64,
    pub created_at: i64,
    pub modified_at: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionListRequest {
    pub environment_id: String,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionUpsertInput {
    pub id: Option<String>,
    pub environment_id: String,
    pub source_kind: String,
    pub catalog_id: Option<String>,
    pub install_id: Option<String>,
    pub external_id: String,
    pub media_type: String,
    pub title: String,
    pub poster_url: Option<String>,
    pub tmdb_id: Option<String>,
    pub imdb_id: Option<String>,
    pub status: Option<String>,
    pub next_air_date: Option<String>,
    pub next_season: Option<i64>,
    pub next_episode: Option<i64>,
    pub notify_enabled: Option<bool>,
    pub metadata: Option<JsonValue>,
    pub expected_rev: Option<i64>,
}

fn validate_safe_poster_url(url: Option<String>) -> AppResult<Option<String>> {
    let Some(raw) = url else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > 2048 || trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::invalid_arg("posterUrl is too long or invalid"));
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("rex-img://")) {
        return Err(AppError::invalid_arg(
            "posterUrl must use https:// or rex-img:// scheme",
        ));
    }
    Ok(Some(trimmed.to_string()))
}

fn map_subscription_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SubscriptionDto> {
    let meta_json: String = row.get(15)?;
    let metadata = serde_json::from_str(&meta_json).unwrap_or_else(|_| serde_json::json!({}));
    Ok(SubscriptionDto {
        id: row.get(0)?,
        environment_id: row.get(1)?,
        source_kind: row.get(2)?,
        catalog_id: row.get(3)?,
        install_id: row.get(4)?,
        external_id: row.get(5)?,
        media_type: row.get(6)?,
        title: row.get(7)?,
        poster_url: row.get(8)?,
        tmdb_id: row.get(9)?,
        imdb_id: row.get(10)?,
        status: row.get(11)?,
        next_air_date: row.get(12)?,
        next_season: row.get(13)?,
        next_episode: row.get(14)?,
        notify_enabled: row.get::<_, i64>(16)? != 0,
        metadata,
        rev: row.get(17)?,
        created_at: row.get(18)?,
        modified_at: row.get(19)?,
    })
}

// ============================================================================
// Episode Reminders
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeReminderDto {
    pub id: String,
    pub subscription_id: Option<String>,
    pub catalog_id: Option<String>,
    pub item_id: Option<String>,
    pub series_title: String,
    pub season_number: Option<i64>,
    pub episode_number: Option<i64>,
    pub air_at: Option<i64>,
    pub remind_offset_min: i64,
    pub trigger_kind: String,
    pub status: String,
    pub notified_at: Option<i64>,
    pub created_at: i64,
    pub modified_at: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderListRequest {
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderUpsertInput {
    pub id: Option<String>,
    pub subscription_id: Option<String>,
    pub catalog_id: Option<String>,
    pub item_id: Option<String>,
    pub series_title: String,
    pub season_number: Option<i64>,
    pub episode_number: Option<i64>,
    pub air_at: Option<i64>,
    pub remind_offset_min: Option<i64>,
    pub trigger_kind: Option<String>,
    pub status: Option<String>,
}

fn map_reminder_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<EpisodeReminderDto> {
    Ok(EpisodeReminderDto {
        id: r.get(0)?,
        subscription_id: r.get(1)?,
        catalog_id: r.get(2)?,
        item_id: r.get(3)?,
        series_title: r.get(4)?,
        season_number: r.get(5)?,
        episode_number: r.get(6)?,
        air_at: r.get(7)?,
        remind_offset_min: r.get(8)?,
        trigger_kind: r.get(9)?,
        status: r.get(10)?,
        notified_at: r.get(11)?,
        created_at: r.get(12)?,
        modified_at: r.get(13)?,
    })
}

// ============================================================================
// Downloads
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadDto {
    pub id: String,
    pub environment_id: Option<String>,
    pub source_kind: String,
    pub catalog_id: Option<String>,
    pub item_id: Option<String>,
    pub media_source_id: Option<String>,
    pub title: String,
    pub subtitle: Option<String>,
    pub poster_url: Option<String>,
    pub local_rel_path: Option<String>,
    pub status: String,
    pub total_bytes: Bytes,
    pub downloaded_bytes: Bytes,
    pub error_message: Option<String>,
    pub created_at: i64,
    pub modified_at: i64,
    pub completed_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadListRequest {
    pub environment_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadDeleteRequest {
    pub id: String,
    pub delete_local_file: bool,
}

fn map_download_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<DownloadDto> {
    let total_raw: i64 = r.get(11)?;
    let dl_raw: i64 = r.get(12)?;
    Ok(DownloadDto {
        id: r.get(0)?,
        environment_id: r.get(1)?,
        source_kind: r.get(2)?,
        catalog_id: r.get(3)?,
        item_id: r.get(4)?,
        media_source_id: r.get(5)?,
        title: r.get(6)?,
        subtitle: r.get(7)?,
        poster_url: r.get(8)?,
        local_rel_path: r.get(9)?,
        status: r.get(10)?,
        total_bytes: Bytes(total_raw.max(0) as u64),
        downloaded_bytes: Bytes(dl_raw.max(0) as u64),
        error_message: r.get(13)?,
        created_at: r.get(14)?,
        modified_at: r.get(15)?,
        completed_at: r.get(16)?,
    })
}

/// Validate a stored relative path under `%LOCALAPPDATA%/downloads/` so it can never escape root.
pub fn resolve_controlled_download_path(data_dir: &Path, rel_path: &str) -> AppResult<PathBuf> {
    let trimmed = rel_path.trim();
    if trimmed.is_empty()
        || trimmed.starts_with(['/', '\\'])
        || trimmed.contains(':')
        || trimmed.contains('\0')
    {
        return Err(AppError::non_retryable(
            "download.outsideRoot",
            "Download relative path escapes controlled downloads directory",
        ));
    }

    let mut segs = Vec::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(os) => {
                let s = os.to_str().ok_or_else(|| {
                    AppError::non_retryable("download.outsideRoot", "Non-UTF-8 download path")
                })?;
                validate_smb_segment(s, false).map_err(|_| {
                    AppError::non_retryable(
                        "download.outsideRoot",
                        "Invalid segment in download path",
                    )
                })?;
                segs.push(s.to_string());
            }
            _ => {
                return Err(AppError::non_retryable(
                    "download.outsideRoot",
                    "Download relative path contains traversal or root component",
                ));
            }
        }
    }
    if segs.is_empty() {
        return Err(AppError::non_retryable(
            "download.outsideRoot",
            "Download relative path is empty",
        ));
    }

    let root = data_dir.join("downloads");
    let mut current = root.clone();
    for seg in &segs {
        current.push(seg);
        if let Ok(meta) = fs::symlink_metadata(&current) {
            if meta.file_type().is_symlink() {
                return Err(AppError::non_retryable(
                    "download.outsideRoot",
                    "Symlink rejected inside downloads directory",
                ));
            }
        }
    }

    if current.exists() && root.exists() {
        let canon_root = fs::canonicalize(&root).map_err(|_| {
            AppError::non_retryable("download.outsideRoot", "Cannot canonicalize downloads root")
        })?;
        let canon_target = fs::canonicalize(&current).map_err(|_| {
            AppError::non_retryable("download.outsideRoot", "Cannot canonicalize download file")
        })?;
        if !canon_target.starts_with(&canon_root) {
            return Err(AppError::non_retryable(
                "download.outsideRoot",
                "Download path resolved outside controlled downloads root",
            ));
        }
    }
    Ok(current)
}

pub async fn delete_download_core(db: &Db, id: &str, delete_local_file: bool) -> AppResult<()> {
    let target_id = id.trim().to_string();
    let row_info: Option<(String, Option<String>)> = db
        .read({
            let tid = target_id.clone();
            move |conn| {
                let mut stmt = conn
                    .prepare("SELECT status, local_rel_path FROM downloads WHERE id = ?1")
                    .map_err(map_sqlite_err)?;
                let mut rows = stmt.query([&tid]).map_err(map_sqlite_err)?;
                if let Some(r) = rows.next().map_err(map_sqlite_err)? {
                    Ok(Some((
                        r.get(0).map_err(map_sqlite_err)?,
                        r.get(1).map_err(map_sqlite_err)?,
                    )))
                } else {
                    Ok(None)
                }
            }
        })
        .await?;

    let Some((status, rel_path)) = row_info else {
        return Ok(());
    };
    if status == "downloading" {
        return Err(AppError::non_retryable(
            "download.activeCannotDelete",
            "Cannot delete an actively downloading item",
        ));
    }

    if delete_local_file {
        if let Some(rel) = rel_path.filter(|s| !s.trim().is_empty()) {
            let safe_path = resolve_controlled_download_path(db.data_dir(), &rel)?;
            let _ = tokio::task::spawn_blocking(move || {
                if let Ok(meta) = fs::symlink_metadata(&safe_path) {
                    if !meta.file_type().is_symlink() && meta.is_file() {
                        let _ = fs::remove_file(&safe_path);
                    }
                }
            })
            .await;
        }
    }

    db.write(move |tx| {
        let cur_status: Option<String> = tx
            .query_row(
                "SELECT status FROM downloads WHERE id = ?1",
                [&target_id],
                |r| r.get(0),
            )
            .ok();
        if cur_status.as_deref() == Some("downloading") {
            return Err(AppError::non_retryable(
                "download.activeCannotDelete",
                "Cannot delete an actively downloading item",
            ));
        }
        tx.execute("DELETE FROM downloads WHERE id = ?1", [&target_id])
            .map_err(map_sqlite_err)?;
        Ok(())
    })
    .await
}

// ============================================================================
// Feedback Records (settings only)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeedbackRecordDto {
    pub id: String,
    pub category: String,
    pub title: String,
    pub content: String,
    pub contact: Option<String>,
    pub attachments: Vec<String>,
    pub diagnostics: Option<JsonValue>,
    pub status: String,
    pub created_at: i64,
    pub modified_at: i64,
}

fn map_feedback_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<FeedbackRecordDto> {
    let att_str: String = r.get(5)?;
    let attachments: Vec<String> = serde_json::from_str(&att_str).unwrap_or_default();
    let diag_str: Option<String> = r.get(6)?;
    let diagnostics = diag_str.and_then(|s| serde_json::from_str(&s).ok());
    Ok(FeedbackRecordDto {
        id: r.get(0)?,
        category: r.get(1)?,
        title: r.get(2)?,
        content: r.get(3)?,
        contact: r.get(4)?,
        attachments,
        diagnostics,
        status: r.get(7)?,
        created_at: r.get(8)?,
        modified_at: r.get(9)?,
    })
}

// ============================================================================
// Local Config Backup Export / Import (settings only, ZERO secrets)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BackupEnvironmentItem {
    pub id: String,
    pub name: String,
    pub avatar_id: String,
    pub active_board_id: Option<String>,
    pub sidebar_config: JsonValue,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BackupBoardItem {
    pub id: String,
    pub environment_id: String,
    pub name: String,
    pub locked: bool,
    pub sections: Vec<BoardSection>,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BackupScopes {
    pub boards: bool,
    pub settings: bool,
    pub watch_state: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BackupWatchState {
    pub catalog_id: String,
    pub item_id: String,
    pub is_favorite: bool,
    pub is_watchlisted: bool,
    pub played: bool,
    pub play_count: i64,
    #[serde(deserialize_with = "deserialize_backup_ticks")]
    pub position_ticks: i64,
    pub last_played_at: Option<i64>,
    pub hidden_from_resume: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RexBackupV1 {
    pub schema_version: i64,
    pub exported_at: i64,
    pub settings: BTreeMap<String, JsonValue>,
    pub environments: Vec<BackupEnvironmentItem>,
    pub home_boards: Vec<BackupBoardItem>,
    #[serde(default)]
    pub watch_state: Vec<BackupWatchState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigBackupExportDto {
    pub schema_version: i64,
    pub exported_at: i64,
    pub raw_json: String,
    pub byte_length: usize,
    pub included_scopes: BackupScopes,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigBackupImportResultDto {
    pub boards_restored: usize,
    pub settings_restored: usize,
    pub environments_restored: usize,
    pub warnings: Vec<String>,
}

pub async fn config_backup_export_core(
    db: &Db,
) -> AppResult<(ConfigBackupExportDto, SettingRecord)> {
    export_for_platform(db, false).await
}

async fn export_for_platform(
    db: &Db,
    android: bool,
) -> AppResult<(ConfigBackupExportDto, SettingRecord)> {
    let now = now_unix_ms();
    let (backup, scopes) = db
        .read(move |conn| {
            let include = |key| -> AppResult<bool> {
                Ok(conn
                    .query_row(
                        "SELECT value_json FROM app_settings WHERE key = ?1",
                        [key],
                        |row| row.get::<_, String>(0),
                    )
                    .optional()
                    .map_err(map_sqlite_err)?
                    .as_deref()
                    != Some("false"))
            };
            let scopes = BackupScopes {
                boards: include("sync.includeBoards")?,
                settings: include("sync.includeSettings")?,
                watch_state: include("sync.includeWatchState")?,
            };

            let mut settings = BTreeMap::new();
            if scopes.settings {
                let mut sstmt = conn
                    .prepare("SELECT key, value_json FROM app_settings ORDER BY key ASC")
                    .map_err(map_sqlite_err)?;
                let srows = sstmt
                    .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                    .map_err(map_sqlite_err)?;
                for item in srows {
                    let (k, vjson) = item.map_err(map_sqlite_err)?;
                    if k != "sync.lastBackupAt"
                        && (ALLOWED_SETTING_KEYS.contains(&k.as_str())
                            || android && ANDROID_SETTING_KEYS.contains(&k.as_str()))
                    {
                        if let Ok(val) = serde_json::from_str::<JsonValue>(&vjson) {
                            settings.insert(k, val);
                        }
                    }
                }
            }

            let (environments, home_boards) = if scopes.boards {
                let mut estmt = conn
                .prepare(
                    "SELECT id, name, avatar_id, active_board_id, sidebar_config_json, sort_order
                     FROM environments ORDER BY sort_order ASC, created_at ASC",
                )
                .map_err(map_sqlite_err)?;
                let environments: Vec<BackupEnvironmentItem> = estmt
                    .query_map([], |r| {
                        let sjson: String = r.get(4)?;
                        Ok(BackupEnvironmentItem {
                            id: r.get(0)?,
                            name: r.get(1)?,
                            avatar_id: r.get(2)?,
                            active_board_id: r.get(3)?,
                            sidebar_config: serde_json::from_str(&sjson)
                                .unwrap_or_else(|_| serde_json::json!({})),
                            sort_order: r.get(5)?,
                        })
                    })
                    .map_err(map_sqlite_err)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(map_sqlite_err)?;

                let mut bstmt = conn
                    .prepare(
                        "SELECT id, environment_id, name, locked, sections_json, sort_order
                     FROM home_boards ORDER BY environment_id ASC, sort_order ASC, created_at ASC",
                    )
                    .map_err(map_sqlite_err)?;
                let home_boards: Vec<BackupBoardItem> = bstmt
                    .query_map([], |r| {
                        let sjson: String = r.get(4)?;
                        let mut sections: Vec<BoardSection> =
                            serde_json::from_str(&sjson).unwrap_or_default();
                        redact_board_section_parameters(conn, &mut sections, false)?;
                        strip_install_ids(&mut sections);
                        Ok(BackupBoardItem {
                            id: r.get(0)?,
                            environment_id: r.get(1)?,
                            name: r.get(2)?,
                            locked: r.get::<_, i64>(3)? != 0,
                            sections,
                            sort_order: r.get(5)?,
                        })
                    })
                    .map_err(map_sqlite_err)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(map_sqlite_err)?;

                (environments, home_boards)
            } else {
                (Vec::new(), Vec::new())
            };

            let watch_state = if scopes.watch_state {
                let mut stmt = conn.prepare(
                    "SELECT catalog_id, item_id, is_favorite, is_watchlisted, played, play_count,
                            position_ticks, last_played_at, hidden_from_resume
                     FROM user_media_state AS state
                     JOIN catalogs AS catalog ON catalog.id = state.catalog_id
                     WHERE catalog.deleted_at IS NULL
                     ORDER BY catalog_id, item_id",
                ).map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map([], |row| {
                        Ok(BackupWatchState {
                            catalog_id: row.get(0)?,
                            item_id: row.get(1)?,
                            is_favorite: row.get(2)?,
                            is_watchlisted: row.get(3)?,
                            played: row.get(4)?,
                            play_count: row.get(5)?,
                            position_ticks: row.get(6)?,
                            last_played_at: row.get(7)?,
                            hidden_from_resume: row.get(8)?,
                        })
                    })
                    .map_err(map_sqlite_err)?;
                rows.collect::<Result<Vec<_>, _>>()
                    .map_err(map_sqlite_err)?
            } else {
                Vec::new()
            };

            Ok((
                RexBackupV1 {
                    schema_version: 1,
                    exported_at: now,
                    settings,
                    environments,
                    home_boards,
                    watch_state,
                },
                scopes,
            ))
        })
        .await?;

    let raw_json = if android {
        let mut wire =
            serde_json::to_value(&backup).map_err(|e| AppError::internal(e.to_string()))?;
        if let Some(watch_state) = wire["watchState"].as_array_mut() {
            for (entry, state) in watch_state.iter_mut().zip(&backup.watch_state) {
                entry["positionTicks"] = JsonValue::String(state.position_ticks.to_string());
            }
        }
        serde_json::to_string_pretty(&wire)
    } else {
        serde_json::to_string_pretty(&backup)
    }
    .map_err(|e| AppError::internal(e.to_string()))?;
    let byte_length = raw_json.len();
    // A successful export must satisfy the same size and schema checks as an import.
    parse_backup(&raw_json, if android { "android" } else { "windows" })?;
    let record = db
        .set_setting_raw("sync.lastBackupAt".to_string(), now.to_string(), None)
        .await?;
    Ok((
        ConfigBackupExportDto {
            schema_version: 1,
            exported_at: now,
            raw_json,
            byte_length,
            included_scopes: scopes,
        },
        record,
    ))
}

fn validate_backup_id(id: &str) -> AppResult<()> {
    if id.is_empty()
        || id.len() > 80
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(AppError::non_retryable(
            "backup.invalidFormat",
            "Invalid environment, board, or catalog ID in backup",
        ));
    }
    Ok(())
}

// Older Windows backups stored ticks as integral JSON values. Accept those exactly on import.
fn deserialize_backup_ticks<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<i64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum WireTicks {
        Legacy(i64),
        Decimal(crate::error::Ticks),
    }
    Ok(match WireTicks::deserialize(deserializer)? {
        WireTicks::Legacy(value) => value,
        WireTicks::Decimal(value) => value.raw(),
    })
}

fn parse_backup(raw_json: &str, platform: &str) -> AppResult<RexBackupV1> {
    if raw_json.len() > MAX_BACKUP_IMPORT_BYTES {
        return Err(AppError::non_retryable(
            "backup.tooLarge",
            "Backup file exceeds 4 MiB maximum size",
        ));
    }
    let ast: JsonValue = serde_json::from_str(raw_json).map_err(|e| {
        AppError::non_retryable("backup.invalidFormat", format!("Invalid backup JSON: {e}"))
    })?;
    scan_json_ast_safety(
        &ast,
        0,
        MAX_BOARD_JSON_DEPTH,
        "backup.invalidFormat",
        "backup.invalidFormat",
    )?;

    let parsed: RexBackupV1 = serde_json::from_value(ast).map_err(|e| {
        AppError::non_retryable(
            "backup.invalidFormat",
            format!("Backup schema validation failed: {e}"),
        )
    })?;
    if parsed.schema_version != 1 {
        return Err(AppError::non_retryable(
            "backup.invalidFormat",
            format!("Unsupported backup schemaVersion {}", parsed.schema_version),
        ));
    }

    if parsed.environments.len() > 100
        || parsed.home_boards.len() > 500
        || parsed.watch_state.len() > 25_000
    {
        return Err(AppError::non_retryable(
            "backup.tooLarge",
            "Backup contains too many environments, boards, or watch entries",
        ));
    }

    let invalid = |err: AppError| AppError::non_retryable("backup.invalidFormat", err.message);
    for env in &parsed.environments {
        validate_backup_id(&env.id)?;
        validate_env_name(&env.name).map_err(invalid)?;
        if env.avatar_id != validate_avatar_id(&env.avatar_id).map_err(invalid)? {
            return Err(AppError::non_retryable(
                "backup.invalidFormat",
                "Invalid avatar ID in backup",
            ));
        }
        if let Some(id) = &env.active_board_id {
            validate_backup_id(id)?;
        }
        if !env.sidebar_config.is_object() || env.sidebar_config.to_string().len() > 64 * 1024 {
            return Err(AppError::non_retryable(
                "backup.invalidFormat",
                "Sidebar config must be an object of at most 64 KiB",
            ));
        }
    }
    for board in &parsed.home_boards {
        validate_backup_id(&board.id)?;
        validate_backup_id(&board.environment_id)?;
        validate_board_name(&board.name).map_err(invalid)?;
        validate_board_sections(&board.sections, false).map_err(invalid)?;
    }
    for state in &parsed.watch_state {
        validate_backup_id(&state.catalog_id)?;
        crate::drivemby::media_client::validate_emby_path_segment("itemId", &state.item_id)
            .map_err(invalid)?;
        if state.play_count < 0
            || state.position_ticks < 0
            || state.last_played_at.is_some_and(|at| at < 0)
        {
            return Err(AppError::non_retryable(
                "backup.invalidFormat",
                "Invalid watch state in backup",
            ));
        }
    }
    for (key, value) in &parsed.settings {
        validate_platform_setting(key, value, platform).map_err(invalid)?;
    }
    Ok(parsed)
}

#[derive(Debug)]
pub struct BackupImportChanges {
    pub result: ConfigBackupImportResultDto,
    pub settings: Vec<SettingRecord>,
    pub environments: Vec<(String, i64)>,
    pub boards: Vec<(String, String, i64)>,
}

pub async fn config_backup_import_core(db: &Db, raw_json: &str) -> AppResult<BackupImportChanges> {
    import_for_platform(db, raw_json, "windows").await
}

async fn import_for_platform(
    db: &Db,
    raw_json: &str,
    platform: &'static str,
) -> AppResult<BackupImportChanges> {
    let parsed = parse_backup(raw_json, platform)?;
    let now = now_unix_ms();
    db.write(move |tx| {
        let mut settings = Vec::new();
        let mut environments = Vec::new();
        let mut boards = Vec::new();
        let mut warnings = Vec::new();
        let mut restored_boards = 0;
        let mut skipped_boards = 0;
        let mut skipped_watch = 0;
        let mut environment_revs = BTreeMap::new();

        for env in &parsed.environments {
            let rev: Option<i64> = tx.query_row(
                "INSERT INTO environments (
                    id, name, avatar_id, custom_avatar_path, active_board_id,
                    sidebar_config_json, last_route_json, sort_order, rev, created_at, modified_at
                 ) VALUES (?1, ?2, ?3, NULL, NULL, ?4, '{\"name\":\"home\"}', ?5, 1, ?6, ?6)
                 ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name, avatar_id = excluded.avatar_id,
                    sidebar_config_json = excluded.sidebar_config_json, sort_order = excluded.sort_order,
                    rev = environments.rev + 1, modified_at = excluded.modified_at
                 WHERE environments.name IS NOT excluded.name
                    OR environments.avatar_id IS NOT excluded.avatar_id
                    OR environments.sidebar_config_json IS NOT excluded.sidebar_config_json
                    OR environments.sort_order IS NOT excluded.sort_order
                 RETURNING rev",
                rusqlite::params![
                    env.id, env.name.trim(), env.avatar_id, env.sidebar_config.to_string(),
                    env.sort_order, now,
                ],
                |row| row.get(0),
            ).optional().map_err(map_sqlite_err)?;
            if let Some(rev) = rev {
                environment_revs.insert(env.id.clone(), rev);
            }
        }

        for mut board in parsed.home_boards {
            let env_exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM environments WHERE id = ?1)",
                [&board.environment_id], |row| row.get(0),
            ).map_err(map_sqlite_err)?;
            if !env_exists {
                skipped_boards += 1;
                continue;
            }
            strip_install_ids(&mut board.sections);
            redact_board_section_parameters(tx, &mut board.sections, false).map_err(map_sqlite_err)?;
            let sections = serde_json::to_string(&board.sections).map_err(|e| AppError::internal(e.to_string()))?;
            let rev: Option<i64> = tx.query_row(
                "INSERT INTO home_boards (
                    id, environment_id, name, source_type, source_url, locked, schema_version,
                    sections_json, last_synced_at, last_sync_error, sort_order, rev, created_at, modified_at
                 ) VALUES (?1, ?2, ?3, 'custom', NULL, ?4, 1, ?5, NULL, NULL, ?6, 1, ?7, ?7)
                 ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name, locked = excluded.locked,
                    sections_json = excluded.sections_json, sort_order = excluded.sort_order,
                    rev = home_boards.rev + 1, modified_at = excluded.modified_at
                 WHERE home_boards.environment_id = excluded.environment_id
                    AND (home_boards.name IS NOT excluded.name OR home_boards.locked IS NOT excluded.locked
                         OR home_boards.sections_json IS NOT excluded.sections_json
                         OR home_boards.sort_order IS NOT excluded.sort_order)
                 RETURNING rev",
                rusqlite::params![
                    board.id, board.environment_id, board.name.trim(), board.locked, sections,
                    board.sort_order, now,
                ],
                |row| row.get(0),
            ).optional().map_err(map_sqlite_err)?;
            if let Some(rev) = rev {
                restored_boards += 1;
                boards.push((board.environment_id, board.id, rev));
            }
        }

        for env in parsed.environments {
            let selected: Option<String> = tx.query_row(
                "SELECT id FROM home_boards WHERE environment_id = ?1
                 ORDER BY (id IS ?2) DESC,
                    (id IS (SELECT active_board_id FROM environments WHERE id = ?1)) DESC,
                    sort_order, created_at, id LIMIT 1",
                rusqlite::params![env.id, env.active_board_id],
                |row| row.get(0),
            ).optional().map_err(map_sqlite_err)?;
            let selected = match selected {
                Some(id) => id,
                None => {
                    let id = format!("board-{}", Uuid::new_v4());
                    tx.execute(
                        "INSERT INTO home_boards (
                            id, environment_id, name, source_type, sections_json, sort_order,
                            rev, created_at, modified_at
                         ) VALUES (?1, ?2, ?3, 'custom', ?4, 0, 1, ?5, ?5)",
                        rusqlite::params![id, env.id, "首页", DEFAULT_BOARD_SECTIONS_JSON, now],
                    ).map_err(map_sqlite_err)?;
                    boards.push((env.id.clone(), id.clone(), 1));
                    id
                }
            };
            let rev: Option<i64> = tx.query_row(
                "UPDATE environments SET active_board_id = ?1, rev = rev + 1, modified_at = ?2
                 WHERE id = ?3 AND active_board_id IS NOT ?1 RETURNING rev",
                rusqlite::params![selected, now, env.id],
                |row| row.get(0),
            ).optional().map_err(map_sqlite_err)?;
            if let Some(rev) = rev {
                environment_revs.insert(env.id, rev);
            }
        }
        environments.extend(environment_revs);

        for (key, value) in parsed.settings {
            if key == "sync.lastBackupAt" {
                continue;
            }
            if key == "interface.activeEnvironmentId" {
                let exists: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM environments WHERE id = ?1)",
                    [value.as_str()], |row| row.get(0),
                ).map_err(map_sqlite_err)?;
                if !exists {
                    continue;
                }
            }
            let encoded = validate_platform_setting(&key, &value, platform)?;
            let rev: Option<i64> = tx.query_row(
                "INSERT INTO app_settings (key, value_json, rev, modified_at)
                 VALUES (?1, ?2, 1, ?3)
                 ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json,
                    rev = rev + 1, modified_at = excluded.modified_at
                 WHERE app_settings.value_json IS NOT excluded.value_json
                 RETURNING rev",
                rusqlite::params![key, encoded, now],
                |row| row.get(0),
            ).optional().map_err(map_sqlite_err)?;
            if let Some(rev) = rev {
                let value = serde_json::from_str(&encoded).map_err(|e| AppError::internal(e.to_string()))?;
                settings.push(SettingRecord { key, value, rev, modified_at: now });
            }
        }

        for state in parsed.watch_state {
            let changed = tx.execute(
                "INSERT INTO user_media_state (
                    catalog_id, item_id, is_favorite, is_watchlisted, played, play_count,
                    position_ticks, last_played_at, hidden_from_resume
                 )
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9
                 WHERE EXISTS(SELECT 1 FROM catalogs WHERE id = ?1 AND deleted_at IS NULL)
                 ON CONFLICT(catalog_id, item_id) DO UPDATE SET
                    is_favorite = excluded.is_favorite, is_watchlisted = excluded.is_watchlisted,
                    played = excluded.played, play_count = excluded.play_count,
                    position_ticks = excluded.position_ticks, last_played_at = excluded.last_played_at,
                    hidden_from_resume = excluded.hidden_from_resume
                 WHERE user_media_state.dirty_mask = 0
                    AND COALESCE(user_media_state.last_played_at, 0) <= COALESCE(excluded.last_played_at, 0)",
                rusqlite::params![
                    state.catalog_id, state.item_id, state.is_favorite, state.is_watchlisted,
                    state.played, state.play_count, state.position_ticks, state.last_played_at,
                    state.hidden_from_resume,
                ],
            ).map_err(map_sqlite_err)?;
            skipped_watch += usize::from(changed == 0);
        }
        if skipped_boards > 0 {
            warnings.push(format!("{skipped_boards} boards reference unavailable environments"));
        }
        if skipped_watch > 0 {
            warnings.push(format!("{skipped_watch} watch entries had unavailable catalogs or newer local state"));
        }

        Ok(BackupImportChanges {
            result: ConfigBackupImportResultDto {
                boards_restored: restored_boards,
                settings_restored: settings.len(),
                environments_restored: environments.len(),
                warnings,
            },
            settings,
            environments,
            boards,
        })
    }).await
}

pub mod api {
    use super::*;

    pub async fn search_history_list(
        db: &Db,
        environment_id: String,
        limit: Option<u32>,
    ) -> AppResult<Vec<SearchHistoryDto>> {
        search_history_list_core(&db, environment_id, limit).await
    }

    pub async fn search_history_add(
        db: &Db,
        environment_id: String,
        query: String,
        source_scope: Option<String>,
    ) -> AppResult<SearchHistoryDto> {
        search_history_add_core(&db, environment_id, query, source_scope).await
    }

    pub async fn search_history_delete(db: &Db, id: String) -> AppResult<()> {
        db.write(move |tx| {
            tx.execute("DELETE FROM search_history WHERE id = ?1", [&id])
                .map_err(map_sqlite_err)?;
            Ok(())
        })
        .await
    }

    pub async fn search_history_clear(db: &Db, environment_id: String) -> AppResult<()> {
        db.write(move |tx| {
            tx.execute(
                "DELETE FROM search_history WHERE environment_id = ?1",
                [&environment_id],
            )
            .map_err(map_sqlite_err)?;
            Ok(())
        })
        .await
    }

    pub async fn subscription_list(
        db: &Db,
        environment_id: String,
        status: Option<String>,
    ) -> AppResult<Vec<SubscriptionDto>> {
        let env_id = environment_id;
        if let Some(ref st) = status {
            if !matches!(
                st.as_str(),
                "watching" | "upcoming" | "completed" | "paused"
            ) {
                return Err(AppError::invalid_arg("Invalid subscription status filter"));
            }
        }
        db.read(move |conn| {
            let mut out = Vec::new();
            if let Some(st) = status {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, environment_id, source_kind, catalog_id, install_id, external_id,
                                media_type, title, poster_url, tmdb_id, imdb_id, status, next_air_date,
                                next_season, next_episode, metadata_json, notify_enabled, rev, created_at, modified_at
                         FROM subscriptions
                         WHERE environment_id = ?1 AND status = ?2
                         ORDER BY next_air_date ASC, modified_at DESC",
                    )
                    .map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map(rusqlite::params![env_id, st], map_subscription_row)
                    .map_err(map_sqlite_err)?;
                for r in rows {
                    out.push(r.map_err(map_sqlite_err)?);
                }
            } else {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, environment_id, source_kind, catalog_id, install_id, external_id,
                                media_type, title, poster_url, tmdb_id, imdb_id, status, next_air_date,
                                next_season, next_episode, metadata_json, notify_enabled, rev, created_at, modified_at
                         FROM subscriptions
                         WHERE environment_id = ?1
                         ORDER BY next_air_date ASC, modified_at DESC",
                    )
                    .map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map([env_id], map_subscription_row)
                    .map_err(map_sqlite_err)?;
                for r in rows {
                    out.push(r.map_err(map_sqlite_err)?);
                }
            }
            Ok(out)
        })
        .await
    }

    pub async fn subscription_upsert(
        db: &Db,
        input: SubscriptionUpsertInput,
    ) -> AppResult<SubscriptionDto> {
        if !matches!(
            input.source_kind.as_str(),
            "drivemby" | "rexscript" | "tmdb" | "self_hosted"
        ) {
            return Err(AppError::invalid_arg("Invalid subscription sourceKind"));
        }
        if !matches!(
            input.media_type.as_str(),
            "movie" | "tv" | "anime" | "other"
        ) {
            return Err(AppError::invalid_arg("Invalid subscription mediaType"));
        }
        let status = input.status.unwrap_or_else(|| "watching".to_string());
        if !matches!(
            status.as_str(),
            "watching" | "upcoming" | "completed" | "paused"
        ) {
            return Err(AppError::invalid_arg("Invalid subscription status"));
        }
        let title = input.title.trim().to_string();
        if title.is_empty() || title.chars().count() > 200 || title.chars().any(|c| c.is_control())
        {
            return Err(AppError::invalid_arg(
                "Subscription title must be 1..=200 chars",
            ));
        }
        let external_id = input.external_id.trim().to_string();
        if external_id.is_empty() || external_id.len() > 200 {
            return Err(AppError::invalid_arg("externalId must be 1..=200 chars"));
        }
        let poster_url = validate_safe_poster_url(input.poster_url)?;
        if let Some(exp) = input.expected_rev {
            check_safe_rev(exp)?;
        }
        let meta_val = input.metadata.unwrap_or_else(|| serde_json::json!({}));
        let meta_json =
            serde_json::to_string(&meta_val).map_err(|e| AppError::internal(e.to_string()))?;
        if meta_json.len() > 32 * 1024 {
            return Err(AppError::invalid_arg(
                "Subscription metadata exceeds 32 KiB",
            ));
        }

        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let notify = input.notify_enabled.unwrap_or(true);
        let expected_rev = input.expected_rev;
        let now = now_unix_ms();

        db.write(move |tx| {
            let existing_rev: Option<i64> = tx
                .query_row("SELECT rev FROM subscriptions WHERE id = ?1", [&id], |r| {
                    r.get(0)
                })
                .ok();

            match existing_rev {
                None => {
                    if let Some(exp) = expected_rev {
                        if exp != 0 {
                            return Err(AppError::storage_conflict(0));
                        }
                    }
                    tx.execute(
                        "INSERT INTO subscriptions (
                            id, environment_id, source_kind, catalog_id, install_id, external_id,
                            media_type, title, poster_url, tmdb_id, imdb_id, status, next_air_date,
                            next_season, next_episode, notify_enabled, metadata_json, rev, created_at, modified_at
                         ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,1,?18,?18)
                         ON CONFLICT(environment_id, source_kind, external_id) DO UPDATE SET
                            catalog_id = excluded.catalog_id,
                            install_id = excluded.install_id,
                            media_type = excluded.media_type,
                            title = excluded.title,
                            poster_url = excluded.poster_url,
                            tmdb_id = excluded.tmdb_id,
                            imdb_id = excluded.imdb_id,
                            status = excluded.status,
                            next_air_date = excluded.next_air_date,
                            next_season = excluded.next_season,
                            next_episode = excluded.next_episode,
                            notify_enabled = excluded.notify_enabled,
                            metadata_json = excluded.metadata_json,
                            rev = subscriptions.rev + 1,
                            modified_at = excluded.modified_at",
                        rusqlite::params![
                            id,
                            input.environment_id,
                            input.source_kind,
                            input.catalog_id,
                            input.install_id,
                            external_id,
                            input.media_type,
                            title,
                            poster_url,
                            input.tmdb_id,
                            input.imdb_id,
                            status,
                            input.next_air_date,
                            input.next_season,
                            input.next_episode,
                            i32::from(notify),
                            meta_json,
                            now,
                        ],
                    )
                    .map_err(map_sqlite_err)?;
                    tx.query_row(
                        "SELECT id, environment_id, source_kind, catalog_id, install_id, external_id,
                                media_type, title, poster_url, tmdb_id, imdb_id, status, next_air_date,
                                next_season, next_episode, metadata_json, notify_enabled, rev, created_at, modified_at
                         FROM subscriptions
                         WHERE environment_id = ?1 AND source_kind = ?2 AND external_id = ?3",
                        rusqlite::params![input.environment_id, input.source_kind, external_id],
                        map_subscription_row,
                    )
                    .map_err(map_sqlite_err)
                }
                Some(cur_rev) => {
                    let exp = expected_rev.unwrap_or(cur_rev);
                    let changed = tx
                        .execute(
                            "UPDATE subscriptions
                             SET catalog_id = ?1, install_id = ?2, media_type = ?3, title = ?4,
                                 poster_url = ?5, tmdb_id = ?6, imdb_id = ?7, status = ?8,
                                 next_air_date = ?9, next_season = ?10, next_episode = ?11,
                                 notify_enabled = ?12, metadata_json = ?13, rev = rev + 1, modified_at = ?14
                             WHERE id = ?15 AND rev = ?16",
                            rusqlite::params![
                                input.catalog_id,
                                input.install_id,
                                input.media_type,
                                title,
                                poster_url,
                                input.tmdb_id,
                                input.imdb_id,
                                status,
                                input.next_air_date,
                                input.next_season,
                                input.next_episode,
                                i32::from(notify),
                                meta_json,
                                now,
                                id,
                                exp,
                            ],
                        )
                        .map_err(map_sqlite_err)?;
                    if changed == 0 {
                        return Err(AppError::storage_conflict(cur_rev));
                    }
                    tx.query_row(
                        "SELECT id, environment_id, source_kind, catalog_id, install_id, external_id,
                                media_type, title, poster_url, tmdb_id, imdb_id, status, next_air_date,
                                next_season, next_episode, metadata_json, notify_enabled, rev, created_at, modified_at
                         FROM subscriptions WHERE id = ?1",
                        [&id],
                        map_subscription_row,
                    )
                    .map_err(map_sqlite_err)
                }
            }
        })
        .await
    }

    pub async fn subscription_delete(db: &Db, id: String) -> AppResult<()> {
        db.write(move |tx| {
            tx.execute("DELETE FROM subscriptions WHERE id = ?1", [&id])
                .map_err(map_sqlite_err)?;
            Ok(())
        })
        .await
    }

    pub async fn reminder_list(
        db: &Db,
        status: Option<String>,
    ) -> AppResult<Vec<EpisodeReminderDto>> {
        if let Some(ref st) = status {
            if !matches!(
                st.as_str(),
                "pending" | "notified" | "dismissed" | "snoozed"
            ) {
                return Err(AppError::invalid_arg("Invalid reminder status filter"));
            }
        }
        db.read(move |conn| {
            let mut out = Vec::new();
            if let Some(st) = status {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, subscription_id, catalog_id, item_id, series_title, season_number,
                                episode_number, air_at, remind_offset_min, trigger_kind, status,
                                notified_at, created_at, modified_at
                         FROM episode_reminders
                         WHERE status = ?1
                         ORDER BY air_at ASC, created_at DESC",
                    )
                    .map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map([st], map_reminder_row)
                    .map_err(map_sqlite_err)?;
                for r in rows {
                    out.push(r.map_err(map_sqlite_err)?);
                }
            } else {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, subscription_id, catalog_id, item_id, series_title, season_number,
                                episode_number, air_at, remind_offset_min, trigger_kind, status,
                                notified_at, created_at, modified_at
                         FROM episode_reminders
                         ORDER BY air_at ASC, created_at DESC",
                    )
                    .map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map([], map_reminder_row)
                    .map_err(map_sqlite_err)?;
                for r in rows {
                    out.push(r.map_err(map_sqlite_err)?);
                }
            }
            Ok(out)
        })
        .await
    }

    pub async fn reminder_upsert(
        db: &Db,
        input: ReminderUpsertInput,
    ) -> AppResult<EpisodeReminderDto> {
        let title = input.series_title.trim().to_string();
        if title.is_empty() || title.chars().count() > 200 || title.chars().any(|c| c.is_control())
        {
            return Err(AppError::invalid_arg("seriesTitle must be 1..=200 chars"));
        }
        let offset = input.remind_offset_min.unwrap_or(0);
        if !(-1440..=1440).contains(&offset) {
            return Err(AppError::invalid_arg(
                "remindOffsetMin must be within -1440..=1440",
            ));
        }
        let trigger_kind = input.trigger_kind.unwrap_or_else(|| "air_date".to_string());
        if !matches!(
            trigger_kind.as_str(),
            "air_date" | "library_arrival" | "both"
        ) {
            return Err(AppError::invalid_arg("Invalid triggerKind"));
        }
        let status = input.status.unwrap_or_else(|| "pending".to_string());
        if !matches!(
            status.as_str(),
            "pending" | "notified" | "dismissed" | "snoozed"
        ) {
            return Err(AppError::invalid_arg("Invalid reminder status"));
        }

        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let now = now_unix_ms();

        db.write(move |tx| {
            tx.execute(
                "INSERT INTO episode_reminders (
                    id, subscription_id, catalog_id, item_id, series_title, season_number,
                    episode_number, air_at, remind_offset_min, trigger_kind, status, notified_at,
                    created_at, modified_at
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,NULL,?12,?12)
                 ON CONFLICT(id) DO UPDATE SET
                    subscription_id = excluded.subscription_id,
                    catalog_id = excluded.catalog_id,
                    item_id = excluded.item_id,
                    series_title = excluded.series_title,
                    season_number = excluded.season_number,
                    episode_number = excluded.episode_number,
                    air_at = excluded.air_at,
                    remind_offset_min = excluded.remind_offset_min,
                    trigger_kind = excluded.trigger_kind,
                    status = excluded.status,
                    modified_at = excluded.modified_at",
                rusqlite::params![
                    id,
                    input.subscription_id,
                    input.catalog_id,
                    input.item_id,
                    title,
                    input.season_number,
                    input.episode_number,
                    input.air_at,
                    offset,
                    trigger_kind,
                    status,
                    now,
                ],
            )
            .map_err(map_sqlite_err)?;

            tx.query_row(
                "SELECT id, subscription_id, catalog_id, item_id, series_title, season_number,
                        episode_number, air_at, remind_offset_min, trigger_kind, status,
                        notified_at, created_at, modified_at
                 FROM episode_reminders WHERE id = ?1",
                [&id],
                map_reminder_row,
            )
            .map_err(map_sqlite_err)
        })
        .await
    }

    pub async fn reminder_dismiss(db: &Db, id: String) -> AppResult<()> {
        let now = now_unix_ms();
        db.write(move |tx| {
            tx.execute(
                "UPDATE episode_reminders SET status = 'dismissed', modified_at = ?1 WHERE id = ?2",
                rusqlite::params![now, id],
            )
            .map_err(map_sqlite_err)?;
            Ok(())
        })
        .await
    }

    pub async fn download_list(
        db: &Db,
        environment_id: Option<String>,
    ) -> AppResult<Vec<DownloadDto>> {
        let env_id = environment_id;
        db.read(move |conn| {
            let mut out = Vec::new();
            if let Some(eid) = env_id {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, environment_id, source_kind, catalog_id, item_id, media_source_id,
                                title, subtitle, poster_url, local_rel_path, status, total_bytes, downloaded_bytes,
                                error_message, created_at, modified_at, completed_at
                         FROM downloads
                         WHERE environment_id = ?1
                         ORDER BY created_at DESC",
                    )
                    .map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map([eid], map_download_row)
                    .map_err(map_sqlite_err)?;
                for r in rows {
                    out.push(r.map_err(map_sqlite_err)?);
                }
            } else {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, environment_id, source_kind, catalog_id, item_id, media_source_id,
                                title, subtitle, poster_url, local_rel_path, status, total_bytes, downloaded_bytes,
                                error_message, created_at, modified_at, completed_at
                         FROM downloads
                         ORDER BY created_at DESC",
                    )
                    .map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map([], map_download_row)
                    .map_err(map_sqlite_err)?;
                for r in rows {
                    out.push(r.map_err(map_sqlite_err)?);
                }
            }
            Ok(out)
        })
        .await
    }

    pub async fn download_delete(db: &Db, id: String, delete_local_file: bool) -> AppResult<()> {
        delete_download_core(&db, &id, delete_local_file).await
    }

    pub async fn feedback_list(db: &Db) -> AppResult<Vec<FeedbackRecordDto>> {
        db.read(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, category, title, content, contact, attachments_json, diagnostics_json, status, created_at, modified_at
                     FROM feedback_records
                     ORDER BY created_at DESC",
                )
                .map_err(map_sqlite_err)?;
            let rows = stmt
                .query_map([], map_feedback_row)
                .map_err(map_sqlite_err)?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r.map_err(map_sqlite_err)?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn feedback_create(
        db: &Db,
        category: String,
        title: String,
        content: String,
        contact: Option<String>,
        include_diagnostics: bool,
    ) -> AppResult<FeedbackRecordDto> {
        if !matches!(
            category.as_str(),
            "bug" | "feature" | "playback" | "ui" | "other"
        ) {
            return Err(AppError::invalid_arg("Invalid feedback category"));
        }
        let title = title.trim().to_string();
        if title.is_empty() || title.chars().count() > 120 || title.chars().any(|c| c.is_control())
        {
            return Err(AppError::invalid_arg(
                "Feedback title must be 1..=120 chars",
            ));
        }
        let content = content.trim().to_string();
        if content.is_empty() || content.chars().count() > 8000 {
            return Err(AppError::invalid_arg(
                "Feedback content must be 1..=8000 chars",
            ));
        }
        let contact = contact
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(ref c) = contact {
            if c.chars().count() > 200 || c.chars().any(|ch| ch.is_control()) {
                return Err(AppError::invalid_arg(
                    "Feedback contact must be <= 200 chars",
                ));
            }
        }

        let diagnostics_json = if include_diagnostics {
            let (catalogs_cnt, modules_cnt, envs_cnt): (i64, i64, i64) = db
                .read(|conn| {
                    let c: i64 = conn
                        .query_row(
                            "SELECT COUNT(*) FROM catalogs WHERE deleted_at IS NULL",
                            [],
                            |r| r.get(0),
                        )
                        .unwrap_or(0);
                    let m: i64 = conn
                        .query_row("SELECT COUNT(*) FROM installed_modules", [], |r| r.get(0))
                        .unwrap_or(0);
                    let e: i64 = conn
                        .query_row("SELECT COUNT(*) FROM environments", [], |r| r.get(0))
                        .unwrap_or(0);
                    Ok((c, m, e))
                })
                .await
                .unwrap_or((0, 0, 0));
            let diag = serde_json::json!({
                "appVersion": env!("CARGO_PKG_VERSION"),
                "os": std::env::consts::OS,
                "arch": std::env::consts::ARCH,
                "mainSchemaVersion": LATEST_MAIN_SCHEMA_VERSION,
                "cacheSchemaVersion": LATEST_CACHE_SCHEMA_VERSION,
                "catalogCount": catalogs_cnt,
                "moduleCount": modules_cnt,
                "environmentCount": envs_cnt,
            });
            Some(serde_json::to_string(&diag).map_err(|e| AppError::internal(e.to_string()))?)
        } else {
            None
        };

        let id = Uuid::new_v4().to_string();
        let now = now_unix_ms();

        db.write(move |tx| {
            tx.execute(
                "INSERT INTO feedback_records (
                    id, category, title, content, contact, attachments_json, diagnostics_json, status, created_at, modified_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, '[]', ?6, 'saved_local', ?7, ?7)",
                rusqlite::params![id, category, title, content, contact, diagnostics_json, now],
            )
            .map_err(map_sqlite_err)?;

            tx.query_row(
                "SELECT id, category, title, content, contact, attachments_json, diagnostics_json, status, created_at, modified_at
                 FROM feedback_records WHERE id = ?1",
                [&id],
                map_feedback_row,
            )
            .map_err(map_sqlite_err)
        })
        .await
    }

    pub async fn feedback_delete(db: &Db, id: String) -> AppResult<()> {
        db.write(move |tx| {
            tx.execute("DELETE FROM feedback_records WHERE id = ?1", [&id])
                .map_err(map_sqlite_err)?;
            Ok(())
        })
        .await
    }

    pub async fn config_backup_export(
        app: &dyn EventSink,
        db: &Db,
        source_window: &str,
    ) -> AppResult<ConfigBackupExportDto> {
        let (dto, record) = export_for_platform(db, source_window == "android").await?;
        emit_setting_changed(app, &record, source_window);
        Ok(dto)
    }

    pub async fn config_backup_import(
        app: &dyn EventSink,
        db: &Db,
        raw_json: String,
        source_window: &str,
    ) -> AppResult<ConfigBackupImportResultDto> {
        let platform = if source_window == "android" {
            "android"
        } else {
            "windows"
        };
        let changes = import_for_platform(db, &raw_json, platform).await?;
        for setting in changes.settings {
            emit_setting_changed(app, &setting, source_window);
        }
        for (id, rev) in changes.environments {
            emit_environment_changed(app, "updated", id, None, rev);
        }
        for (environment_id, id, rev) in changes.boards {
            emit_board_changed(app, "updated", environment_id, id, rev);
        }
        Ok(changes.result)
    }
}
