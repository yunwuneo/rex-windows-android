//! Viewing environments CRUD, active switching, custom avatar picker, and route persistence.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use tauri::{AppHandle, Emitter, State, WebviewWindow};
use uuid::Uuid;

use crate::error::{now_unix_ms, require_window_label, AppError, AppResult};
use crate::storage::db::{check_safe_rev, map_sqlite_err, Db, DEFAULT_BOARD_SECTIONS_JSON};
use crate::storage::emit_setting_changed;

/// Hard size limit for custom environment avatars (2 MiB, §0 P4-B5).
pub const MAX_AVATAR_BYTES: usize = 2 * 1024 * 1024;
/// Hard size limit for persisted per-environment route JSON (4 KiB, §4.2).
pub const MAX_ROUTE_JSON_BYTES: usize = 4 * 1024;
/// Hard size limit for sidebar config JSON (16 KiB).
pub const MAX_SIDEBAR_CONFIG_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentDto {
    pub id: String,
    pub name: String,
    pub avatar_id: String,
    pub custom_avatar_path: Option<String>,
    pub custom_avatar_url: Option<String>,
    pub active_board_id: Option<String>,
    pub sidebar_config: JsonValue,
    pub last_route_json: String,
    pub sort_order: i64,
    pub rev: i64,
    pub created_at: i64,
    pub modified_at: i64,
}

#[derive(Debug, Clone)]
pub struct EnvironmentRow {
    pub id: String,
    pub name: String,
    pub avatar_id: String,
    pub custom_avatar_path: Option<String>,
    pub active_board_id: Option<String>,
    pub sidebar_config: JsonValue,
    pub last_route_json: String,
    pub sort_order: i64,
    pub rev: i64,
    pub created_at: i64,
    pub modified_at: i64,
}

impl From<EnvironmentRow> for EnvironmentDto {
    fn from(r: EnvironmentRow) -> Self {
        let custom_avatar_url = r
            .custom_avatar_path
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|_| format!("rex-img://localhost/avatar/{}?v={}", r.id, r.rev));
        Self {
            id: r.id,
            name: r.name,
            avatar_id: r.avatar_id,
            custom_avatar_path: r.custom_avatar_path,
            custom_avatar_url,
            active_board_id: r.active_board_id,
            sidebar_config: r.sidebar_config,
            last_route_json: r.last_route_json,
            sort_order: r.sort_order,
            rev: r.rev,
            created_at: r.created_at,
            modified_at: r.modified_at,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentChangedEvent {
    pub action: String,
    pub environment_id: String,
    pub active_environment_id: Option<String>,
    pub rev: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentCreateRequest {
    pub name: String,
    pub avatar_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentUpdateRequest {
    pub id: String,
    pub name: Option<String>,
    pub avatar_id: Option<String>,
    pub clear_custom_avatar: Option<bool>,
    pub active_board_id: Option<String>,
    pub sidebar_config: Option<JsonValue>,
    pub expected_rev: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentIdRequest {
    pub id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentReorderRequest {
    pub ordered_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentPickAvatarRequest {
    pub environment_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentSaveRouteRequest {
    pub environment_id: String,
    pub route: JsonValue,
}

pub(super) fn validate_env_name(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 64 || raw.chars().any(char::is_control) {
        return Err(AppError::invalid_arg(
            "Environment name must be 1..=64 printable characters",
        ));
    }
    Ok(trimmed.to_string())
}

pub(super) fn validate_avatar_id(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 32
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(AppError::invalid_arg(
            "avatarId must be 1..=32 ASCII [A-Za-z0-9_-] characters",
        ));
    }
    Ok(trimmed.to_string())
}

/// Inspect raster image magic bytes and reject SVG / unknown formats (§0 P4-B5).
/// Returns `(file_extension, content_type)`.
pub fn detect_safe_raster_avatar(bytes: &[u8]) -> AppResult<(&'static str, &'static str)> {
    if bytes.is_empty() || bytes.len() > MAX_AVATAR_BYTES {
        return Err(AppError::non_retryable(
            "environment.avatarInvalid",
            "Avatar image must be non-empty and <= 2 MiB",
        ));
    }
    // Explicitly reject SVG/XML payloads regardless of extension.
    let head_len = bytes.len().min(256);
    let head_lower = String::from_utf8_lossy(&bytes[..head_len]).to_ascii_lowercase();
    if head_lower.contains("<svg")
        || head_lower.contains("<?xml")
        || head_lower.contains("<!doctype")
    {
        return Err(AppError::non_retryable(
            "environment.avatarInvalid",
            "SVG and XML files are forbidden as custom avatars",
        ));
    }

    // PNG: 89 50 4E 47 0D 0A 1A 0A
    if bytes.len() >= 24 && bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Ok(("png", "image/png"));
    }
    // JPEG: FF D8 FF
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Ok(("jpg", "image/jpeg"));
    }
    // WebP: RIFF....WEBP
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Ok(("webp", "image/webp"));
    }

    Err(AppError::non_retryable(
        "environment.avatarInvalid",
        "Avatar must be a valid PNG, JPEG, or WebP raster image",
    ))
}

fn map_env_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<EnvironmentRow> {
    let sidebar_json: String = row.get(5)?;
    let last_route_json: String = row.get(6)?;
    let sidebar_config =
        serde_json::from_str(&sidebar_json).unwrap_or_else(|_| serde_json::json!({}));
    Ok(EnvironmentRow {
        id: row.get(0)?,
        name: row.get(1)?,
        avatar_id: row.get(2)?,
        custom_avatar_path: row.get(3)?,
        active_board_id: row.get(4)?,
        sidebar_config,
        last_route_json,
        sort_order: row.get(7)?,
        rev: row.get(8)?,
        created_at: row.get(9)?,
        modified_at: row.get(10)?,
    })
}

pub async fn list_environments_db(db: &Db) -> AppResult<Vec<EnvironmentRow>> {
    db.read(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, name, avatar_id, custom_avatar_path, active_board_id,
                        sidebar_config_json, last_route_json, sort_order, rev, created_at, modified_at
                 FROM environments
                 ORDER BY sort_order ASC, created_at ASC",
            )
            .map_err(map_sqlite_err)?;
        let rows = stmt
            .query_map([], map_env_row)
            .map_err(map_sqlite_err)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(map_sqlite_err)?);
        }
        Ok(out)
    })
    .await
}

pub async fn get_environment_db(db: &Db, env_id: &str) -> AppResult<Option<EnvironmentRow>> {
    let id = env_id.to_string();
    db.read(move |conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, name, avatar_id, custom_avatar_path, active_board_id,
                        sidebar_config_json, last_route_json, sort_order, rev, created_at, modified_at
                 FROM environments
                 WHERE id = ?1",
            )
            .map_err(map_sqlite_err)?;
        let mut rows = stmt.query([&id]).map_err(map_sqlite_err)?;
        if let Some(row) = rows.next().map_err(map_sqlite_err)? {
            Ok(Some(map_env_row(row).map_err(map_sqlite_err)?))
        } else {
            Ok(None)
        }
    })
    .await
}

pub async fn get_active_environment_id(db: &Db) -> Option<String> {
    db.get_setting_raw("interface.activeEnvironmentId")
        .await
        .ok()
        .flatten()
        .and_then(|rec| rec.value.as_str().map(ToString::to_string))
}

pub async fn create_environment_core(
    db: &Db,
    name: String,
    avatar_id: Option<String>,
    sidebar_config: Option<JsonValue>,
) -> AppResult<EnvironmentDto> {
    let name = validate_env_name(&name)?;
    let avatar_id = match avatar_id {
        Some(a) => validate_avatar_id(&a)?,
        None => "avatar-1".to_string(),
    };
    let (sidebar_val, sidebar_json) = match sidebar_config {
        Some(val) => {
            if !val.is_object() {
                return Err(AppError::invalid_arg("sidebarConfig must be a JSON object"));
            }
            let s = serde_json::to_string(&val).map_err(|e| AppError::internal(e.to_string()))?;
            if s.len() > MAX_SIDEBAR_CONFIG_BYTES {
                return Err(AppError::invalid_arg("sidebarConfig exceeds 16 KiB limit"));
            }
            (val, s)
        }
        None => (serde_json::json!({}), "{}".to_string()),
    };
    let env_id = format!("env-{}", Uuid::new_v4());
    let board_id = format!("board-{}", Uuid::new_v4());
    let now = now_unix_ms();

    let row = db
        .write(move |tx| {
            let max_sort: i64 = tx
                .query_row(
                    "SELECT COALESCE(MAX(sort_order), -1) FROM environments",
                    [],
                    |r| r.get(0),
                )
                .map_err(map_sqlite_err)?;
            let sort_order = max_sort + 1;

            tx.execute(
                "INSERT INTO environments (
                    id, name, avatar_id, custom_avatar_path, active_board_id,
                    sidebar_config_json, last_route_json, sort_order, rev, created_at, modified_at
                 ) VALUES (?1, ?2, ?3, NULL, ?4, ?5, '{\"name\":\"home\"}', ?6, 1, ?7, ?7)",
                rusqlite::params![env_id, name, avatar_id, board_id, sidebar_json, sort_order, now],
            )
            .map_err(map_sqlite_err)?;

            tx.execute(
                "INSERT INTO home_boards (
                    id, environment_id, name, source_type, source_url, locked, schema_version,
                    sections_json, last_synced_at, last_sync_error, sort_order, rev, created_at, modified_at
                 ) VALUES (?1, ?2, '首页', 'custom', NULL, 0, 1, ?3, NULL, NULL, 0, 1, ?4, ?4)",
                rusqlite::params![board_id, env_id, DEFAULT_BOARD_SECTIONS_JSON, now],
            )
            .map_err(map_sqlite_err)?;

            Ok(EnvironmentRow {
                id: env_id,
                name,
                avatar_id,
                custom_avatar_path: None,
                active_board_id: Some(board_id),
                sidebar_config: sidebar_val,
                last_route_json: "{\"name\":\"home\"}".to_string(),
                sort_order,
                rev: 1,
                created_at: now,
                modified_at: now,
            })
        })
        .await?;

    Ok(EnvironmentDto::from(row))
}

pub async fn update_environment_core(
    db: &Db,
    request: EnvironmentUpdateRequest,
) -> AppResult<(EnvironmentDto, Option<String>)> {
    check_safe_rev(request.expected_rev)?;
    let new_name = request.name.as_deref().map(validate_env_name).transpose()?;
    let new_avatar = request
        .avatar_id
        .as_deref()
        .map(validate_avatar_id)
        .transpose()?;
    let new_sidebar_json = match request.sidebar_config {
        Some(ref val) => {
            if !val.is_object() {
                return Err(AppError::invalid_arg("sidebarConfig must be a JSON object"));
            }
            let s = serde_json::to_string(val).map_err(|e| AppError::internal(e.to_string()))?;
            if s.len() > MAX_SIDEBAR_CONFIG_BYTES {
                return Err(AppError::invalid_arg("sidebarConfig exceeds 16 KiB limit"));
            }
            Some(s)
        }
        None => None,
    };

    let env_id = request.id.trim().to_string();
    let expected_rev = request.expected_rev;
    let clear_custom = request.clear_custom_avatar.unwrap_or(false);
    let next_active_board = request.active_board_id;
    let now = now_unix_ms();

    let (updated, removed_avatar_file) = db
        .write(move |tx| {
            let existing = tx
                .query_row(
                    "SELECT id, name, avatar_id, custom_avatar_path, active_board_id,
                            sidebar_config_json, last_route_json, sort_order, rev, created_at, modified_at
                     FROM environments WHERE id = ?1",
                    [&env_id],
                    map_env_row,
                )
                .map_err(|_| {
                    AppError::non_retryable(
                        "environment.notFound",
                        format!("Environment '{env_id}' not found"),
                    )
                })?;

            if existing.rev != expected_rev {
                return Err(AppError::storage_conflict(existing.rev));
            }

            if let Some(ref bid) = next_active_board {
                let exists: bool = tx
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM home_boards WHERE id = ?1 AND environment_id = ?2)",
                        rusqlite::params![bid, &env_id],
                        |r| r.get::<_, i64>(0),
                    )
                    .map_err(map_sqlite_err)?
                    != 0;
                if !exists {
                    return Err(AppError::non_retryable(
                        "board.notFound",
                        format!("Home board '{bid}' not found in environment '{env_id}'"),
                    ));
                }
            }

            let final_name = new_name.unwrap_or(existing.name);
            let final_avatar = new_avatar.unwrap_or(existing.avatar_id);
            let removed_avatar = if clear_custom {
                existing.custom_avatar_path.clone()
            } else {
                None
            };
            let final_custom_avatar = if clear_custom {
                None
            } else {
                existing.custom_avatar_path
            };
            let final_active_board = next_active_board.or(existing.active_board_id);
            let final_sidebar_json = new_sidebar_json.unwrap_or_else(|| {
                serde_json::to_string(&existing.sidebar_config).unwrap_or_else(|_| "{}".to_string())
            });

            let changed = tx
                .execute(
                    "UPDATE environments
                     SET name = ?1, avatar_id = ?2, custom_avatar_path = ?3, active_board_id = ?4,
                         sidebar_config_json = ?5, rev = rev + 1, modified_at = ?6
                     WHERE id = ?7 AND rev = ?8",
                    rusqlite::params![
                        final_name,
                        final_avatar,
                        final_custom_avatar,
                        final_active_board,
                        final_sidebar_json,
                        now,
                        env_id,
                        expected_rev,
                    ],
                )
                .map_err(map_sqlite_err)?;
            if changed == 0 {
                return Err(AppError::storage_conflict(existing.rev));
            }

            let row = tx
                .query_row(
                    "SELECT id, name, avatar_id, custom_avatar_path, active_board_id,
                            sidebar_config_json, last_route_json, sort_order, rev, created_at, modified_at
                     FROM environments WHERE id = ?1",
                    [&env_id],
                    map_env_row,
                )
                .map_err(map_sqlite_err)?;
            Ok((row, removed_avatar))
        })
        .await?;

    if let Some(ref fname) = removed_avatar_file {
        let _ = remove_controlled_avatar_file(db.data_dir(), fname);
    }

    Ok((EnvironmentDto::from(updated), removed_avatar_file))
}

/// Delete an environment while enforcing the minimum-1-environment invariant (§1.2).
/// Returns `(deleted_rev, next_active_env_id)`.
pub async fn delete_environment_core(db: &Db, env_id: &str) -> AppResult<(i64, String)> {
    let target_id = env_id.trim().to_string();
    let now = now_unix_ms();

    let (deleted_rev, old_avatar, next_active) = db
        .write(move |tx| {
            let count: i64 = tx
                .query_row("SELECT COUNT(*) FROM environments", [], |r| r.get(0))
                .map_err(map_sqlite_err)?;
            if count <= 1 {
                return Err(AppError::non_retryable(
                    "environment.cannotDeleteLast",
                    "Cannot delete the last remaining viewing environment",
                ));
            }

            let existing = tx
                .query_row(
                    "SELECT id, name, avatar_id, custom_avatar_path, active_board_id,
                            sidebar_config_json, last_route_json, sort_order, rev, created_at, modified_at
                     FROM environments WHERE id = ?1",
                    [&target_id],
                    map_env_row,
                )
                .map_err(|_| {
                    AppError::non_retryable(
                        "environment.notFound",
                        format!("Environment '{target_id}' not found"),
                    )
                })?;

            // Clear active_board_id first, then delete environment (cascades home_boards, search_history, subscriptions).
            tx.execute(
                "UPDATE environments SET active_board_id = NULL WHERE id = ?1",
                [&target_id],
            )
            .map_err(map_sqlite_err)?;
            tx.execute("DELETE FROM environments WHERE id = ?1", [&target_id])
                .map_err(map_sqlite_err)?;

            let fallback_env_id: String = tx
                .query_row(
                    "SELECT id FROM environments ORDER BY sort_order ASC, created_at ASC LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .map_err(map_sqlite_err)?;

            let cur_active: Option<String> = tx
                .query_row(
                    "SELECT value_json FROM app_settings WHERE key = 'interface.activeEnvironmentId'",
                    [],
                    |r| r.get(0),
                )
                .ok()
                .and_then(|s: String| serde_json::from_str::<Option<String>>(&s).ok().flatten());

            let active_id = if cur_active.as_deref() == Some(target_id.as_str()) || cur_active.is_none() {
                let encoded = serde_json::to_string(&fallback_env_id)
                    .map_err(|e| AppError::internal(e.to_string()))?;
                tx.execute(
                    "INSERT INTO app_settings (key, value_json, rev, modified_at)
                     VALUES ('interface.activeEnvironmentId', ?1, 1, ?2)
                     ON CONFLICT(key) DO UPDATE SET
                         value_json = excluded.value_json,
                         rev = rev + 1,
                         modified_at = excluded.modified_at",
                    rusqlite::params![encoded, now],
                )
                .map_err(map_sqlite_err)?;
                fallback_env_id
            } else {
                cur_active.unwrap_or(fallback_env_id)
            };

            Ok((existing.rev + 1, existing.custom_avatar_path, active_id))
        })
        .await?;

    if let Some(fname) = old_avatar {
        let _ = remove_controlled_avatar_file(db.data_dir(), &fname);
    }

    Ok((deleted_rev, next_active))
}

/// Validate and persist custom avatar bytes for `environment_id` into `%LOCALAPPDATA%/avatars/<envId>.<ext>`.
fn reencode_avatar(bytes: &[u8]) -> AppResult<Vec<u8>> {
    use image::{ImageDecoder, ImageFormat, ImageReader, Limits};
    use std::io::Cursor;

    let (extension, _) = detect_safe_raster_avatar(bytes)?;
    let format = ImageFormat::from_extension(extension)
        .ok_or_else(|| AppError::internal("Unsupported avatar encoder input"))?;
    let invalid = |err: image::ImageError| {
        AppError::non_retryable(
            "environment.avatarInvalid",
            format!("Invalid raster avatar: {err}"),
        )
    };
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(256 * 1024 * 1024);
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits.clone());
    let decoder = reader.into_decoder().map_err(invalid)?;
    let (width, height) = decoder.dimensions();
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || u64::from(width) * u64::from(height) > 33_000_000
        || limits
            .max_alloc
            .is_some_and(|max| decoder.total_bytes() > max)
    {
        return Err(AppError::non_retryable(
            "environment.avatarInvalid",
            "Avatar exceeds raster size limits",
        ));
    }
    let mut image = image::DynamicImage::from_decoder(decoder).map_err(invalid)?;
    if width > 512 || height > 512 {
        image = image.resize(512, 512, image::imageops::FilterType::Triangle);
    }
    let mut encoded = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image.into_rgba8())
        .write_to(&mut encoded, ImageFormat::Png)
        .map_err(invalid)?;
    Ok(encoded.into_inner())
}

pub async fn save_custom_avatar_bytes_core(
    db: &Db,
    environment_id: &str,
    bytes: &[u8],
) -> AppResult<EnvironmentDto> {
    detect_safe_raster_avatar(bytes)?;
    let env_id = environment_id.trim().to_string();
    crate::drivemby::media_client::validate_emby_path_segment("environment_id", &env_id)?;

    let avatars_dir = db.data_dir().join("avatars");
    // Each upload owns its file until the database publishes the new filename.
    let filename = format!("{env_id}-{}.png", Uuid::new_v4());
    let dest_path = avatars_dir.join(&filename);
    let tmp_path = dest_path.with_extension("tmp");
    let data = bytes.to_vec();

    tokio::task::spawn_blocking(move || -> AppResult<()> {
        let data = reencode_avatar(&data)?;
        fs::create_dir_all(&avatars_dir).map_err(|e| {
            AppError::non_retryable("storage.io", format!("Failed creating avatars dir: {e}"))
        })?;
        fs::write(&tmp_path, &data).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            AppError::non_retryable(
                "storage.io",
                format!("Failed writing avatar temp file: {e}"),
            )
        })?;
        fs::rename(&tmp_path, &dest_path).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            AppError::non_retryable("storage.io", format!("Failed committing avatar file: {e}"))
        })?;
        Ok(())
    })
    .await
    .map_err(|e| AppError::internal(format!("Avatar save task panicked: {e}")))??;

    let now = now_unix_ms();
    let fname_db = filename.clone();
    let eid_db = env_id.clone();

    let updated = db
        .write(move |tx| {
            let old_file: Option<String> = tx.query_row(
                "SELECT custom_avatar_path FROM environments WHERE id = ?1",
                [&eid_db],
                |row| row.get(0),
            ).optional().map_err(map_sqlite_err)?.ok_or_else(|| {
                AppError::non_retryable("environment.notFound", "Environment not found")
            })?;
            let changed = tx
                .execute(
                    "UPDATE environments
                     SET custom_avatar_path = ?1, rev = rev + 1, modified_at = ?2
                     WHERE id = ?3",
                    rusqlite::params![fname_db, now, eid_db],
                )
                .map_err(map_sqlite_err)?;
            if changed == 0 {
                return Err(AppError::non_retryable(
                    "environment.notFound",
                    format!("Environment '{eid_db}' not found"),
                ));
            }
            let updated = tx.query_row(
                "SELECT id, name, avatar_id, custom_avatar_path, active_board_id,
                        sidebar_config_json, last_route_json, sort_order, rev, created_at, modified_at
                 FROM environments WHERE id = ?1",
                [&eid_db],
                map_env_row,
            )
            .map_err(map_sqlite_err)?;
            Ok((updated, old_file))
        })
        .await;
    let (updated, old_file) = updated.inspect_err(|_| {
        let _ = remove_controlled_avatar_file(db.data_dir(), &filename);
    })?;

    if let Some(old) = old_file {
        if old != filename {
            let _ = remove_controlled_avatar_file(db.data_dir(), &old);
        }
    }

    Ok(EnvironmentDto::from(updated))
}

fn remove_controlled_avatar_file(data_dir: &Path, filename: &str) -> std::io::Result<()> {
    if filename.contains(['/', '\\', ':']) || filename == "." || filename == ".." {
        return Ok(());
    }
    let p = data_dir.join("avatars").join(filename);
    if let Ok(meta) = fs::symlink_metadata(&p) {
        if !meta.file_type().is_symlink() && meta.is_file() {
            fs::remove_file(p)?;
        }
    }
    Ok(())
}

/// Resolve and load an environment's custom avatar bytes for `rex-img://localhost/avatar/{envId}`.
pub async fn load_avatar_bytes_for_protocol(
    db: &Db,
    env_id: &str,
) -> AppResult<(Vec<u8>, &'static str)> {
    crate::drivemby::media_client::validate_emby_path_segment("environment_id", env_id)?;
    let Some(env_row) = get_environment_db(db, env_id).await? else {
        return Err(AppError::non_retryable(
            "environment.notFound",
            "Environment not found",
        ));
    };
    let Some(fname) = env_row.custom_avatar_path.filter(|s| !s.is_empty()) else {
        return Err(AppError::non_retryable(
            "environment.avatarNotFound",
            "Environment has no custom avatar",
        ));
    };
    if fname.contains(['/', '\\', ':']) || fname == "." || fname == ".." {
        return Err(AppError::non_retryable(
            "environment.avatarInvalid",
            "Invalid stored avatar filename",
        ));
    }
    let full = db.data_dir().join("avatars").join(&fname);
    let bytes = tokio::task::spawn_blocking(move || -> AppResult<Vec<u8>> {
        let meta = fs::symlink_metadata(&full).map_err(|_| {
            AppError::non_retryable("environment.avatarNotFound", "Avatar file not found")
        })?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(AppError::non_retryable(
                "environment.avatarInvalid",
                "Avatar target is not a regular file",
            ));
        }
        if meta.len() > MAX_AVATAR_BYTES as u64 {
            return Err(AppError::non_retryable(
                "environment.avatarInvalid",
                "Avatar file exceeds 2 MiB limit",
            ));
        }
        fs::read(&full).map_err(|e| {
            AppError::non_retryable(
                "environment.avatarNotFound",
                format!("Avatar read error: {e}"),
            )
        })
    })
    .await
    .map_err(|e| AppError::internal(format!("Avatar load task failed: {e}")))??;

    let (_ext, content_type) = detect_safe_raster_avatar(&bytes)?;
    Ok((bytes, content_type))
}

/// Native Win32 file picker for custom raster avatar images (PNG/JPEG/WebP).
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

pub(super) fn emit_environment_changed(
    app: &AppHandle,
    action: &str,
    environment_id: String,
    active_environment_id: Option<String>,
    rev: i64,
) {
    let payload = EnvironmentChangedEvent {
        action: action.to_string(),
        environment_id,
        active_environment_id,
        rev,
    };
    let _ = app.emit_to("main", "environment://changed", payload.clone());
    let _ = app.emit_to("settings", "environment://changed", payload);
}

#[tauri::command]
pub async fn environment_list(
    window: WebviewWindow,
    db: State<'_, Db>,
) -> AppResult<Vec<EnvironmentDto>> {
    require_window_label(&window, &["main", "settings"], "environment_list")?;
    let rows = list_environments_db(&db).await?;
    Ok(rows.into_iter().map(EnvironmentDto::from).collect())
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
    let dto = create_environment_core(&db, name, avatar_id, sidebar_config).await?;
    let active = get_active_environment_id(&db).await;
    emit_environment_changed(&app, "created", dto.id.clone(), active, dto.rev);
    Ok(dto)
}

#[allow(clippy::too_many_arguments)]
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
    let request = EnvironmentUpdateRequest {
        id,
        name,
        avatar_id,
        clear_custom_avatar,
        active_board_id,
        sidebar_config,
        expected_rev,
    };
    let (dto, _) = update_environment_core(&db, request).await?;
    let active = get_active_environment_id(&db).await;
    emit_environment_changed(&app, "updated", dto.id.clone(), active, dto.rev);
    Ok(dto)
}

#[tauri::command]
pub async fn environment_delete(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    id: String,
) -> AppResult<()> {
    require_window_label(&window, &["main", "settings"], "environment_delete")?;
    let (rev, active) = delete_environment_core(&db, &id).await?;
    emit_environment_changed(&app, "deleted", id, Some(active), rev);
    Ok(())
}

#[tauri::command]
pub async fn environment_set_active(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    id: String,
) -> AppResult<EnvironmentDto> {
    require_window_label(&window, &["main", "settings"], "environment_set_active")?;
    let env_id = id.trim().to_string();
    let env_row = get_environment_db(&db, &env_id).await?.ok_or_else(|| {
        AppError::non_retryable(
            "environment.notFound",
            format!("Environment '{env_id}' not found"),
        )
    })?;
    let canonical =
        serde_json::to_string(&env_id).map_err(|e| AppError::internal(e.to_string()))?;
    let rec = db
        .set_setting_raw("interface.activeEnvironmentId".to_string(), canonical, None)
        .await?;
    emit_setting_changed(&app, &rec, window.label());
    let dto = EnvironmentDto::from(env_row);
    emit_environment_changed(
        &app,
        "activated",
        dto.id.clone(),
        Some(dto.id.clone()),
        rec.rev,
    );
    Ok(dto)
}

#[tauri::command]
pub async fn environment_reorder(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    ordered_ids: Vec<String>,
) -> AppResult<Vec<EnvironmentDto>> {
    require_window_label(&window, &["main", "settings"], "environment_reorder")?;
    let ordered = ordered_ids;
    if ordered.len() > 200 {
        return Err(AppError::invalid_arg("Too many environment IDs"));
    }
    let now = now_unix_ms();
    db.write(move |tx| {
        for (idx, eid) in ordered.iter().enumerate() {
            tx.execute(
                "UPDATE environments SET sort_order = ?1, rev = rev + 1, modified_at = ?2 WHERE id = ?3",
                rusqlite::params![idx as i64, now, eid],
            )
            .map_err(map_sqlite_err)?;
        }
        Ok(())
    })
    .await?;

    let rows = list_environments_db(&db).await?;
    let max_rev = rows.iter().map(|r| r.rev).max().unwrap_or(1);
    let active = get_active_environment_id(&db).await;
    emit_environment_changed(&app, "reordered", String::new(), active, max_rev);
    Ok(rows.into_iter().map(EnvironmentDto::from).collect())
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
    emit_environment_changed(&app, "avatarUpdated", dto.id.clone(), active, dto.rev);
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
    let serialized = match &route {
        JsonValue::String(s) => {
            if s.len() > MAX_ROUTE_JSON_BYTES {
                return Err(AppError::invalid_arg(
                    "Serialized route exceeds 4 KiB limit",
                ));
            }
            let parsed: JsonValue = serde_json::from_str(s).map_err(|_| {
                AppError::invalid_arg("route JSON string must be a valid JSON object")
            })?;
            if !parsed.is_object() {
                return Err(AppError::invalid_arg("route must be a JSON object"));
            }
            s.clone()
        }
        JsonValue::Object(_) => {
            let s = serde_json::to_string(&route).map_err(|e| AppError::internal(e.to_string()))?;
            if s.len() > MAX_ROUTE_JSON_BYTES {
                return Err(AppError::invalid_arg(
                    "Serialized route exceeds 4 KiB limit",
                ));
            }
            s
        }
        _ => {
            return Err(AppError::invalid_arg(
                "route must be a JSON object or JSON object string",
            ));
        }
    };
    let env_id = environment_id.trim().to_string();
    let now = now_unix_ms();
    db.write(move |tx| {
        let changed = tx
            .execute(
                "UPDATE environments SET last_route_json = ?1, modified_at = ?2 WHERE id = ?3",
                rusqlite::params![serialized, now, env_id],
            )
            .map_err(map_sqlite_err)?;
        if changed == 0 {
            return Err(AppError::non_retryable(
                "environment.notFound",
                format!("Environment '{env_id}' not found"),
            ));
        }
        Ok(())
    })
    .await
}
