//! User-authorized local media folders and controlled Raw Files browser & playback (§3.2).
//!
//! Security boundaries (P4-B4):
//! - Frontend NEVER passes arbitrary filesystem paths or `smb://` strings; only `(rootKind, rootId, relSegments[])`.
//! - Local folders are registered exclusively via Win32 native `IFileOpenDialog` (`FOS_PICKFOLDERS`),
//!   rejecting UNC/device prefixes, drive roots, system directories, `app_local_data_dir`, and Reparse Points.
//! - Directory browsing enforces depth <= 32, `validate_smb_segment` + encoded-traversal rejection,
//!   reparse-point rejection, root containment verification, 15s timeout, 5,000-entry scan cap,
//!   and NEVER exposes host OS absolute paths or UNC paths in returned DTOs.
//! - Video playback enforces a strict video extension allowlist (blocking `.m3u/.m3u8/.pls/.edl/.strm/.lnk/.exe` etc.).

use std::fs;
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::{Duration, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State, WebviewWindow};
use uuid::Uuid;

use crate::error::{now_unix_ms, require_window_label, AppError, AppResult, Bytes, Ticks};
use crate::player::coordinator::{PlaybackCoordinator, StartPlaybackResponse};
use crate::sources::smb::{
    eq_ordinal_ignore_case, parse_root_path_segments, validate_smb_segment,
    verify_final_path_within_share, SmbSessionManager, SmbUrl,
};
use crate::storage::db::{map_sqlite_err, Db};
use crate::storage::secrets::SecretStore;

pub const MAX_RAW_FILES_DEPTH: usize = 32;
pub const MAX_RAW_FILES_SCAN: usize = 5_000;
const RAW_FILES_TIMEOUT: Duration = Duration::from_secs(15);

/// Strict playable video extension allowlist (§3.2).
/// Explicitly excludes playlists & executables (`.m3u`, `.m3u8`, `.pls`, `.edl`, `.strm`, `.lnk`, `.url`, `.exe`, `.bat`, `.ps1`).
pub const ALLOWED_VIDEO_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "m4v", "mov", "webm", "avi", "ts", "m2ts", "mts", "flv", "wmv", "mpg", "mpeg",
    "rmvb", "vob", "ogm", "3gp",
];

const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "sup"];
const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "gif"];
const AUDIO_EXTENSIONS: &[&str] = &["flac", "mp3", "aac", "m4a", "ogg", "opus", "wav", "alac"];

const IGNORED_ENTRY_NAMES: &[&str] = &[
    "@eadir",
    ".ds_store",
    "thumbs.db",
    "desktop.ini",
    "$recycle.bin",
    "system volume information",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFolderView {
    pub id: String,
    pub name: String,
    pub root_path: String,
    pub sort_order: i64,
    pub rev: i64,
    pub created_at: i64,
    pub modified_at: i64,
}

#[derive(Debug, Clone)]
pub struct LocalFolderRow {
    pub id: String,
    pub name: String,
    pub root_path: String,
    pub sort_order: i64,
    pub rev: i64,
    pub created_at: i64,
    pub modified_at: i64,
}

impl From<LocalFolderRow> for LocalFolderView {
    fn from(r: LocalFolderRow) -> Self {
        Self {
            id: r.id,
            name: r.name,
            root_path: r.root_path,
            sort_order: r.sort_order,
            rev: r.rev,
            created_at: r.created_at,
            modified_at: r.modified_at,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySourceChangedEvent {
    pub kind: String,
    pub action: String,
    pub id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFolderPickRequest {
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFolderRemoveRequest {
    pub folder_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RawRootKind {
    SmbShare,
    LocalFolder,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawFilesListRequest {
    pub root_kind: RawRootKind,
    pub root_id: String,
    #[serde(default)]
    pub rel_segments: Vec<String>,
    pub sort_by: Option<String>,
    pub sort_order: Option<String>,
    pub filter: Option<String>,
    pub offset: Option<usize>,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawFileEntryDto {
    pub name: String,
    pub rel_segments: Vec<String>,
    pub is_dir: bool,
    pub size_bytes: Bytes,
    pub modified_at: i64,
    pub media_kind: String,
    pub playable: bool,
    pub navigable: bool,
    pub extension: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawFilesListResponse {
    pub root_kind: RawRootKind,
    pub root_id: String,
    pub root_name: String,
    pub rel_segments: Vec<String>,
    pub entries: Vec<RawFileEntryDto>,
    pub total_count: usize,
    pub truncated: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartRawFilePlaybackRequest {
    pub root_kind: RawRootKind,
    pub root_id: String,
    pub rel_segments: Vec<String>,
    pub title: Option<String>,
    pub start_ticks: Option<Ticks>,
}

/// Strip Windows verbatim prefix (`\\?\C:\...` -> `C:\...`) for consistent component comparison.
fn strip_verbatim_disk_prefix(p: &Path) -> PathBuf {
    if let Some(s) = p.to_str() {
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            if !rest.to_ascii_uppercase().starts_with("UNC\\") {
                return PathBuf::from(rest);
            }
        }
    }
    p.to_path_buf()
}

/// Check whether `candidate` is equal to or strictly inside `root` using Windows ordinal case-insensitive comparison.
pub fn path_within_root_ci(candidate: &Path, root: &Path) -> bool {
    let cand_norm = strip_verbatim_disk_prefix(candidate);
    let root_norm = strip_verbatim_disk_prefix(root);
    let cand_comps: Vec<Component<'_>> = cand_norm.components().collect();
    let root_comps: Vec<Component<'_>> = root_norm.components().collect();
    if cand_comps.len() < root_comps.len() || root_comps.is_empty() {
        return false;
    }
    for (c, r) in cand_comps.iter().zip(root_comps.iter()) {
        match (c, r) {
            (Component::Prefix(cp), Component::Prefix(rp)) => {
                let cs = cp.as_os_str().to_string_lossy();
                let rs = rp.as_os_str().to_string_lossy();
                if !eq_ordinal_ignore_case(&cs, &rs) {
                    return false;
                }
            }
            (Component::RootDir, Component::RootDir) => {}
            (Component::Normal(cn), Component::Normal(rn)) => {
                let cs = cn.to_string_lossy();
                let rs = rn.to_string_lossy();
                if !eq_ordinal_ignore_case(&cs, &rs) {
                    return false;
                }
            }
            _ => return false,
        }
    }
    true
}

fn is_reparse_point_path(path: &Path) -> AppResult<bool> {
    let meta = fs::symlink_metadata(path).map_err(|e| {
        AppError::non_retryable(
            "rawFiles.ioError",
            format!("Path metadata check failed: {e}"),
        )
    })?;
    if meta.file_type().is_symlink() {
        return Ok(true);
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::MetadataExt;
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Validate a single relative path segment for Raw Files browsing / playback (§3.2, §5.2).
pub fn validate_raw_segment(seg: &str) -> AppResult<()> {
    let lower = seg.to_ascii_lowercase();
    if lower.contains("%2e") || lower.contains("%2f") || lower.contains("%5c") {
        return Err(AppError::invalid_arg(
            "Percent-encoded traversal or separator sequence is forbidden",
        ));
    }
    validate_smb_segment(seg, false)
}

pub fn validate_rel_segments(rel_segments: &[String]) -> AppResult<()> {
    if rel_segments.len() > MAX_RAW_FILES_DEPTH {
        return Err(AppError::non_retryable(
            "rawFiles.depthExceeded",
            format!("Path depth exceeds maximum allowed ({MAX_RAW_FILES_DEPTH})"),
        ));
    }
    for seg in rel_segments {
        validate_raw_segment(seg)?;
    }
    Ok(())
}

/// Classify a file name into `(mediaKind, playable)` using the strict video extension allowlist.
pub fn classify_raw_file(name: &str) -> (&'static str, bool) {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    match ext.as_deref() {
        Some(e) if ALLOWED_VIDEO_EXTENSIONS.contains(&e) => ("video", true),
        Some(e) if SUBTITLE_EXTENSIONS.contains(&e) => ("subtitle", false),
        Some(e) if IMAGE_EXTENSIONS.contains(&e) => ("image", false),
        Some(e) if AUDIO_EXTENSIONS.contains(&e) => ("audio", false),
        _ => ("other", false),
    }
}

/// Validate a user-selected directory before persisting into `local_folders` (§3.2).
pub fn validate_local_folder_candidate(raw_path: &Path, app_data_dir: &Path) -> AppResult<PathBuf> {
    let mut comps = raw_path.components();
    let Some(Component::Prefix(prefix)) = comps.next() else {
        return Err(AppError::invalid_arg(
            "Local folder must be an absolute local disk path",
        ));
    };
    match prefix.kind() {
        Prefix::Disk(_) | Prefix::VerbatimDisk(_) => {}
        _ => {
            return Err(AppError::invalid_arg(
                "UNC and device paths cannot be registered as local folders",
            ));
        }
    }
    if !matches!(comps.next(), Some(Component::RootDir)) {
        return Err(AppError::invalid_arg("Drive-relative paths are disallowed"));
    }

    let mut normal_count = 0usize;
    let mut running = PathBuf::new();
    running.push(Component::Prefix(prefix));
    running.push(Component::RootDir);
    for comp in comps {
        match comp {
            Component::Normal(s) => {
                normal_count += 1;
                running.push(s);
                if is_reparse_point_path(&running)? {
                    return Err(AppError::non_retryable(
                        "localFolder.reparsePointRejected",
                        "Symlinks, junctions, and reparse points cannot be added as local folders",
                    ));
                }
            }
            Component::CurDir | Component::ParentDir => {
                return Err(AppError::invalid_arg(
                    "Path traversal segments are disallowed",
                ));
            }
            _ => {}
        }
    }

    if normal_count == 0 {
        return Err(AppError::non_retryable(
            "localFolder.driveRootForbidden",
            "Drive root directories (such as C:\\ or D:\\) cannot be added as local folders",
        ));
    }

    let meta = fs::symlink_metadata(raw_path).map_err(|e| {
        AppError::invalid_arg(format!("Selected directory cannot be accessed: {e}"))
    })?;
    if !meta.is_dir() {
        return Err(AppError::invalid_arg("Selected path is not a directory"));
    }

    let canon = fs::canonicalize(raw_path).map_err(|e| {
        AppError::invalid_arg(format!("Failed canonicalizing local folder path: {e}"))
    })?;

    validate_canonical_local_root(&canon, app_data_dir)?;
    Ok(strip_verbatim_disk_prefix(&canon))
}

fn validate_canonical_local_root(canon: &Path, app_data_dir: &Path) -> AppResult<()> {
    let mut parts = canon.components();
    if !matches!(parts.next(), Some(Component::Prefix(prefix))
        if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        || parts.next() != Some(Component::RootDir)
        || parts.next().is_none()
    {
        return Err(AppError::non_retryable(
            "localFolder.driveRootForbidden",
            "Local folder must remain below a local disk root",
        ));
    }

    // Check forbidden system directories and Rex's own `app_local_data_dir`.
    let mut forbidden_dirs: Vec<PathBuf> = Vec::new();
    for var in [
        "SystemRoot",
        "WINDIR",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
    ] {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                let p = PathBuf::from(trimmed);
                let cp = fs::canonicalize(&p).unwrap_or(p);
                forbidden_dirs.push(cp);
            }
        }
    }
    let canon_app_data =
        fs::canonicalize(app_data_dir).unwrap_or_else(|_| app_data_dir.to_path_buf());

    for sys_dir in &forbidden_dirs {
        if path_within_root_ci(canon, sys_dir) || path_within_root_ci(sys_dir, canon) {
            return Err(AppError::non_retryable(
                "localFolder.systemDirForbidden",
                "System and program directories cannot be registered as local media folders",
            ));
        }
    }
    if path_within_root_ci(canon, &canon_app_data) || path_within_root_ci(&canon_app_data, canon) {
        return Err(AppError::non_retryable(
            "localFolder.systemDirForbidden",
            "Rex application data directory and its ancestors cannot be registered as local media folders",
        ));
    }

    Ok(())
}

fn map_local_folder_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<LocalFolderRow> {
    Ok(LocalFolderRow {
        id: r.get(0)?,
        name: r.get(1)?,
        root_path: r.get(2)?,
        sort_order: r.get(3)?,
        rev: r.get(4)?,
        created_at: r.get(5)?,
        modified_at: r.get(6)?,
    })
}

pub async fn list_local_folders_db(db: &Db) -> AppResult<Vec<LocalFolderRow>> {
    db.read(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, name, root_path, sort_order, rev, created_at, modified_at
                 FROM local_folders
                 ORDER BY sort_order ASC, created_at ASC",
            )
            .map_err(map_sqlite_err)?;
        let rows = stmt
            .query_map([], map_local_folder_row)
            .map_err(map_sqlite_err)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(map_sqlite_err)?);
        }
        Ok(out)
    })
    .await
}

pub async fn get_local_folder_db(db: &Db, folder_id: &str) -> AppResult<Option<LocalFolderRow>> {
    let fid = folder_id.to_string();
    db.read(move |conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, name, root_path, sort_order, rev, created_at, modified_at
                 FROM local_folders
                 WHERE id = ?1",
            )
            .map_err(map_sqlite_err)?;
        let mut rows = stmt.query([&fid]).map_err(map_sqlite_err)?;
        if let Some(r) = rows.next().map_err(map_sqlite_err)? {
            Ok(Some(map_local_folder_row(r).map_err(map_sqlite_err)?))
        } else {
            Ok(None)
        }
    })
    .await
}

pub async fn register_local_folder_core(
    db: &Db,
    raw_path: &Path,
    name_override: Option<String>,
) -> AppResult<LocalFolderView> {
    let validated = validate_local_folder_candidate(raw_path, db.data_dir())?;
    let fallback_name = validated
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Local Folder")
        .to_string();
    let name = name_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&fallback_name)
        .to_string();
    if name.chars().count() > 100 || name.chars().any(|c| c.is_control()) {
        return Err(AppError::invalid_arg(
            "Local folder name must be 1..=100 printable characters",
        ));
    }

    let root_path_str = validated.to_string_lossy().into_owned();
    let id = format!("folder-{}", Uuid::new_v4());
    let now = now_unix_ms();

    let row = db
        .write(move |tx| {
            let max_sort: i64 = tx
                .query_row(
                    "SELECT COALESCE(MAX(sort_order), -1) FROM local_folders",
                    [],
                    |r| r.get(0),
                )
                .map_err(map_sqlite_err)?;
            tx.execute(
                "INSERT INTO local_folders (id, name, root_path, sort_order, rev, created_at, modified_at)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5, ?5)",
                rusqlite::params![id, name, root_path_str, max_sort + 1, now],
            )
            .map_err(map_sqlite_err)?;

            tx.query_row(
                "SELECT id, name, root_path, sort_order, rev, created_at, modified_at
                 FROM local_folders WHERE id = ?1",
                [&id],
                map_local_folder_row,
            )
            .map_err(map_sqlite_err)
        })
        .await?;

    Ok(LocalFolderView::from(row))
}

pub(crate) fn revalidate_local_folder_root(root: &Path, app_data_dir: &Path) -> AppResult<PathBuf> {
    if is_reparse_point_path(root)? {
        return Err(AppError::non_retryable(
            "rawFiles.reparsePointRejected",
            "Registered root is now a reparse point",
        ));
    }
    let canonical = validate_local_folder_candidate(root, app_data_dir)?;
    // The registered root is already canonical. An unexpected resolution indicates
    // that the path or one of its ancestors changed.
    if !path_within_root_ci(&canonical, root) || !path_within_root_ci(root, &canonical) {
        return Err(AppError::non_retryable(
            "rawFiles.outsideRoot",
            "Registered local folder root changed",
        ));
    }
    Ok(canonical)
}

/// Resolve and verify a target inside a registered local folder without following reparse points.
pub fn resolve_local_folder_target(
    canonical_root: &Path,
    app_data_dir: &Path,
    rel_segments: &[String],
    expect_dir: bool,
) -> AppResult<PathBuf> {
    validate_rel_segments(rel_segments)?;
    let canon_root = revalidate_local_folder_root(canonical_root, app_data_dir)?;

    let mut cur = canon_root.clone();
    for seg in rel_segments {
        cur.push(seg);
        if is_reparse_point_path(&cur)? {
            return Err(AppError::non_retryable(
                "rawFiles.reparsePointRejected",
                "Symlinks and reparse points are rejected in raw file browsing",
            ));
        }
    }

    let canon_target = fs::canonicalize(&cur).map_err(|e| {
        AppError::non_retryable("rawFiles.notFound", format!("Target path not found: {e}"))
    })?;
    if !path_within_root_ci(&canon_target, &canon_root) {
        return Err(AppError::non_retryable(
            "rawFiles.outsideRoot",
            "Target resolved outside authorized local folder root",
        ));
    }

    let meta = fs::symlink_metadata(&canon_target).map_err(|e| {
        AppError::non_retryable("rawFiles.ioError", format!("Failed reading metadata: {e}"))
    })?;
    if expect_dir && !meta.is_dir() {
        return Err(AppError::invalid_arg("Target path is not a directory"));
    }
    if !expect_dir && !meta.is_file() {
        return Err(AppError::invalid_arg("Target path is not a regular file"));
    }

    Ok(strip_verbatim_disk_prefix(&canon_target))
}

#[allow(clippy::too_many_arguments)]
fn enumerate_dir_entries(
    root_kind: RawRootKind,
    root_id: String,
    root_name: String,
    dir_path: &Path,
    rel_segments: &[String],
    sort_by: Option<&str>,
    sort_order: Option<&str>,
    filter: Option<&str>,
    offset: usize,
    limit: usize,
) -> AppResult<RawFilesListResponse> {
    let read_dir = fs::read_dir(dir_path).map_err(|e| {
        AppError::non_retryable("rawFiles.ioError", format!("Failed reading directory: {e}"))
    })?;

    let filter_lower = filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);

    let mut all_entries: Vec<RawFileEntryDto> = Vec::new();
    let mut truncated = false;

    for (scanned, entry_res) in read_dir.enumerate() {
        if scanned >= MAX_RAW_FILES_SCAN {
            truncated = true;
            break;
        }
        let Ok(entry) = entry_res else {
            continue;
        };
        let os_name = entry.file_name();
        let Some(name) = os_name.to_str() else {
            continue;
        };
        if name.is_empty()
            || IGNORED_ENTRY_NAMES
                .iter()
                .any(|ign| ign.eq_ignore_ascii_case(name))
        {
            continue;
        }
        if validate_raw_segment(name).is_err() {
            continue;
        }
        if let Some(ref f) = filter_lower {
            if !name.to_ascii_lowercase().contains(f) {
                continue;
            }
        }
        let full_entry = entry.path();
        let Ok(meta) = fs::symlink_metadata(&full_entry) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::fs::MetadataExt;
            use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
            if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0 {
                continue;
            }
        }

        let is_dir = meta.is_dir();
        let size_bytes = if is_dir {
            Bytes::ZERO
        } else {
            Bytes(meta.len())
        };
        let modified_at = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let (media_kind, playable) = if is_dir {
            ("directory", false)
        } else {
            classify_raw_file(name)
        };
        let extension = if is_dir {
            None
        } else {
            Path::new(name)
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
        };
        let mut child_segs = rel_segments.to_vec();
        child_segs.push(name.to_string());

        all_entries.push(RawFileEntryDto {
            name: name.to_string(),
            rel_segments: child_segs,
            is_dir,
            size_bytes,
            modified_at,
            media_kind: media_kind.to_string(),
            playable,
            navigable: is_dir,
            extension,
        });
    }

    let descending = sort_order.is_some_and(|s| s.eq_ignore_ascii_case("desc"));
    all_entries.sort_by(|a, b| {
        let dir_ord = b.is_dir.cmp(&a.is_dir);
        if dir_ord != std::cmp::Ordering::Equal {
            return dir_ord;
        }
        let ord = match sort_by.unwrap_or("name") {
            "modifiedAt" => a.modified_at.cmp(&b.modified_at),
            "size" => a.size_bytes.cmp(&b.size_bytes),
            _ => a
                .name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase()),
        };
        if descending {
            ord.reverse()
        } else {
            ord
        }
    });

    let total_count = all_entries.len();
    let clamped_limit = limit.clamp(1, 500);
    let paged = all_entries
        .into_iter()
        .skip(offset)
        .take(clamped_limit)
        .collect();

    Ok(RawFilesListResponse {
        root_kind,
        root_id,
        root_name,
        rel_segments: rel_segments.to_vec(),
        entries: paged,
        total_count,
        truncated,
    })
}

/// Verify an SMB directory has no reparse point and its `GetFinalPathNameByHandleW` remains inside share root.
fn verify_smb_dir_containment(
    unc_dir: &Path,
    host_norm: &str,
    share_norm: &str,
    root_segments: &[String],
) -> AppResult<()> {
    if is_reparse_point_path(unc_dir)? {
        return Err(AppError::non_retryable(
            "rawFiles.reparsePointRejected",
            "Symlinks and reparse points are rejected in SMB directory browsing",
        ));
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::Storage::FileSystem::{
            CreateFileW, GetFinalPathNameByHandleW, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_NAME_NORMALIZED, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
            GETFINALPATHNAMEBYHANDLE_FLAGS, OPEN_EXISTING, VOLUME_NAME_DOS,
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
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (host_norm, share_norm, root_segments);
    }

    Ok(())
}

/// Core `raw_files_list` implementation (testable directly without Tauri window handles).
pub async fn list_raw_files_core(
    db: &Db,
    secrets: &SecretStore,
    smb_sessions: &SmbSessionManager,
    req: RawFilesListRequest,
) -> AppResult<RawFilesListResponse> {
    validate_rel_segments(&req.rel_segments)?;
    let offset = req.offset.unwrap_or(0);
    let limit = req.limit.unwrap_or(200).clamp(1, 500);

    match req.root_kind {
        RawRootKind::LocalFolder => {
            let folder = get_local_folder_db(db, req.root_id.trim())
                .await?
                .ok_or_else(|| {
                    AppError::non_retryable(
                        "rawFiles.rootNotFound",
                        format!("Local folder '{}' not found", req.root_id),
                    )
                })?;
            let root = PathBuf::from(folder.root_path);
            let app_data_dir = db.data_dir().to_path_buf();
            let segs = req.rel_segments;
            let root_id = folder.id;
            let root_name = folder.name;
            let sort_by = req.sort_by;
            let sort_order = req.sort_order;
            let filter = req.filter;
            tokio::time::timeout(
                RAW_FILES_TIMEOUT,
                tokio::task::spawn_blocking(move || {
                    let target_dir =
                        resolve_local_folder_target(&root, &app_data_dir, &segs, true)?;
                    enumerate_dir_entries(
                        RawRootKind::LocalFolder,
                        root_id,
                        root_name,
                        &target_dir,
                        &segs,
                        sort_by.as_deref(),
                        sort_order.as_deref(),
                        filter.as_deref(),
                        offset,
                        limit,
                    )
                }),
            )
            .await
            .map_err(|_| {
                AppError::retryable("rawFiles.timeout", "Directory listing timed out after 15s")
            })?
            .map_err(|e| AppError::internal(format!("Raw files task panicked: {e}")))?
        }
        RawRootKind::SmbShare => {
            let share = db.get_smb_share(req.root_id.trim()).await?.ok_or_else(|| {
                AppError::non_retryable(
                    "rawFiles.rootNotFound",
                    format!("SMB share '{}' not found", req.root_id),
                )
            })?;
            smb_sessions.ensure_connected(&share, secrets).await?;
            let root_segs = parse_root_path_segments(&share.root_path)?;
            let mut full_segs = root_segs.clone();
            full_segs.extend(req.rel_segments.clone());
            let smb_url = SmbUrl {
                host: share.host.clone(),
                host_norm: share.host_norm.clone(),
                port: share.port,
                share: share.share.clone(),
                share_norm: share.share_norm.clone(),
                segments: full_segs,
            };
            let unc_dir = PathBuf::from(smb_url.to_extended_unc());
            let host_norm = share.host_norm.clone();
            let share_norm = share.share_norm.clone();
            let rel_segs = req.rel_segments;
            let root_id = share.id;
            let root_name = share.name;
            let sort_by = req.sort_by;
            let sort_order = req.sort_order;
            let filter = req.filter;

            tokio::time::timeout(
                RAW_FILES_TIMEOUT,
                tokio::task::spawn_blocking(move || {
                    verify_smb_dir_containment(&unc_dir, &host_norm, &share_norm, &root_segs)?;
                    enumerate_dir_entries(
                        RawRootKind::SmbShare,
                        root_id,
                        root_name,
                        &unc_dir,
                        &rel_segs,
                        sort_by.as_deref(),
                        sort_order.as_deref(),
                        filter.as_deref(),
                        offset,
                        limit,
                    )
                }),
            )
            .await
            .map_err(|_| {
                AppError::retryable(
                    "rawFiles.timeout",
                    "SMB directory listing timed out after 15s",
                )
            })?
            .map_err(|e| AppError::internal(format!("SMB raw files task panicked: {e}")))?
        }
    }
}

/// Validate a raw file playback request (depth, segments, video extension allowlist) before launching playback.
pub fn validate_raw_file_playback_segments(rel_segments: &[String]) -> AppResult<String> {
    if rel_segments.is_empty() {
        return Err(AppError::invalid_arg(
            "relSegments must specify a video file inside the root",
        ));
    }
    validate_rel_segments(rel_segments)?;
    let leaf = rel_segments.last().map(String::as_str).unwrap_or("");
    let (_, playable) = classify_raw_file(leaf);
    if !playable {
        return Err(AppError::non_retryable(
            "rawFiles.unsupportedMediaType",
            format!("File '{leaf}' is not an allowed playable video format"),
        ));
    }
    Ok(leaf.to_string())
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

pub(crate) fn emit_library_source_changed(app: &AppHandle, kind: &str, action: &str, id: String) {
    let payload = LibrarySourceChangedEvent {
        kind: kind.to_string(),
        action: action.to_string(),
        id,
    };
    let _ = app.emit_to("main", "library://sources-changed", payload.clone());
    let _ = app.emit_to("settings", "library://sources-changed", payload);
}

#[tauri::command]
pub async fn local_folder_list(
    window: WebviewWindow,
    db: State<'_, Db>,
) -> AppResult<Vec<LocalFolderView>> {
    require_window_label(&window, &["main", "settings"], "local_folder_list")?;
    let rows = list_local_folders_db(&db).await?;
    Ok(rows.into_iter().map(LocalFolderView::from).collect())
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
    emit_library_source_changed(&app, "local_folder", "added", view.id.clone());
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
    let fid = folder_id.trim().to_string();
    let fid_del = fid.clone();
    db.write(move |tx| {
        tx.execute("DELETE FROM local_folders WHERE id = ?1", [&fid_del])
            .map_err(map_sqlite_err)?;
        Ok(())
    })
    .await?;
    emit_library_source_changed(&app, "local_folder", "removed", fid);
    Ok(())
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
    list_raw_files_core(&db, &secrets, &smb_sessions, request).await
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
