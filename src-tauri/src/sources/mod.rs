//! Media source adapters & local `127.0.0.1` loopback Range proxy.

pub mod proxy;
pub mod raw_files;
pub mod smb;

pub use raw_files::{
    local_folder_list, local_folder_pick_and_add, local_folder_remove, playback_start_raw_file,
    raw_files_list,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State, WebviewWindow};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::error::{now_unix_ms, require_window_label, AppError, AppResult};
use crate::storage::db::{Db, SmbShareRow};
use crate::storage::secrets::{SecretKind, SecretStore};
use smb::{
    normalize_smb_host, parse_root_path_segments, validate_same_host_identity, validate_smb_segment,
    SmbSessionManager, SmbTestResult, DEFAULT_SMB_PORT,
};

/// Frontend-safe view of an SMB share (never includes plaintext password).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmbShareView {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub share: String,
    pub root_path: String,
    pub auth_mode: String,
    pub user_name: Option<String>,
    pub domain: Option<String>,
    pub has_password: bool,
    pub aliases: Vec<String>,
    pub rev: i64,
    pub created_at: i64,
    pub modified_at: i64,
}

impl From<SmbShareRow> for SmbShareView {
    fn from(r: SmbShareRow) -> Self {
        Self {
            id: r.id,
            name: r.name,
            host: r.host,
            port: r.port,
            share: r.share,
            root_path: r.root_path,
            auth_mode: r.auth_mode,
            user_name: r.user_name,
            domain: r.domain,
            has_password: r.secret_ref.is_some(),
            aliases: r.aliases,
            rev: r.rev,
            created_at: r.created_at,
            modified_at: r.modified_at,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmbShareUpsertInput {
    pub id: Option<String>,
    pub name: String,
    pub host: String,
    pub port: Option<u16>,
    pub share: String,
    pub root_path: Option<String>,
    pub auth_mode: String,
    pub user_name: Option<String>,
    pub domain: Option<String>,
    pub password: Option<String>,
    pub aliases: Option<Vec<String>>,
    pub expected_rev: Option<i64>,
}

/// List all configured local SMB shares (redacted, no plaintext secrets).
#[tauri::command]
pub async fn smb_share_list(
    window: WebviewWindow,
    db: State<'_, Db>,
) -> AppResult<Vec<SmbShareView>> {
    require_window_label(&window, &["main", "settings"], "smb_share_list")?;
    let rows = db.list_smb_shares().await?;
    Ok(rows.into_iter().map(SmbShareView::from).collect())
}

/// Create or update an SMB share configuration with `rev` optimistic locking and Credential Manager storage.
#[tauri::command]
pub async fn smb_share_upsert(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    secrets: State<'_, SecretStore>,
    smb_sessions: State<'_, SmbSessionManager>,
    input: SmbShareUpsertInput,
) -> AppResult<SmbShareView> {
    require_window_label(&window, &["main", "settings"], "smb_share_upsert")?;

    let password_zero = input.password.map(Zeroizing::new);
    let port = input.port.unwrap_or(DEFAULT_SMB_PORT);
    if port != DEFAULT_SMB_PORT {
        return Err(AppError::non_retryable(
            "smb.altPortUnsupported",
            format!("SMB port {port} is not supported in Phase 1 (only TCP 445 is supported)"),
        ));
    }

    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::invalid_arg("SMB share name cannot be empty"));
    }

    let host_trimmed = input.host.trim().to_string();
    let host_norm = normalize_smb_host(&host_trimmed)?;

    let share_trimmed = input.share.trim().to_string();
    validate_smb_segment(&share_trimmed, true)?;
    let share_norm = share_trimmed.to_ascii_lowercase();

    let root_raw = input.root_path.unwrap_or_default();
    let root_segs = parse_root_path_segments(&root_raw)?;
    let root_path = if root_segs.is_empty() {
        String::new()
    } else {
        format!("/{}", root_segs.join("/"))
    };
    let root_path_norm = root_path.to_ascii_lowercase();

    let auth_mode = input.auth_mode.trim().to_ascii_lowercase();
    if !matches!(auth_mode.as_str(), "system" | "password" | "guest") {
        return Err(AppError::invalid_arg(
            "authMode must be one of 'system', 'password', 'guest'",
        ));
    }

    let mut aliases = Vec::new();
    for raw_alias in input.aliases.unwrap_or_default() {
        let trimmed = raw_alias.trim();
        if !trimmed.is_empty() {
            let norm = normalize_smb_host(trimmed)?;
            if !aliases.contains(&norm) {
                aliases.push(norm);
            }
        }
    }

    let share_id = input
        .id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let existing = db.get_smb_share(&share_id).await?;
    let user_name = input
        .user_name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let domain = input
        .domain
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    // Enforce same-host identity constraint across all configured shares.
    let all_shares = db.list_smb_shares().await?;
    let provisional = SmbShareRow {
        id: share_id.clone(),
        name: name.clone(),
        host: host_trimmed.clone(),
        host_norm: host_norm.clone(),
        port,
        share: share_trimmed.clone(),
        share_norm: share_norm.clone(),
        root_path: root_path.clone(),
        root_path_norm: root_path_norm.clone(),
        auth_mode: auth_mode.clone(),
        user_name: user_name.clone(),
        domain: domain.clone(),
        secret_ref: existing.as_ref().and_then(|e| e.secret_ref.clone()),
        aliases: aliases.clone(),
        rev: existing.as_ref().map(|e| e.rev).unwrap_or(1),
        created_at: existing
            .as_ref()
            .map(|e| e.created_at)
            .unwrap_or_else(now_unix_ms),
        modified_at: now_unix_ms(),
    };
    validate_same_host_identity(&provisional, &all_shares)?;

    // Write secret BEFORE committing DB row (per §3 ordering).
    let mut secret_ref = existing.as_ref().and_then(|e| e.secret_ref.clone());
    let mut old_secret_to_delete: Option<String> = None;
    let password_updated = auth_mode == "password" && password_zero.is_some();
    if auth_mode == "password" {
        if let Some(pw) = password_zero {
            let comment = format!("SMB · {name}");
            let sref = secrets
                .put(SecretKind::SmbPassword, &share_id, pw, &comment)
                .await?;
            secret_ref = Some(sref);
        } else if secret_ref.is_none() {
            return Err(AppError::invalid_arg(
                "Password is required when authMode is 'password'",
            ));
        }
    } else if let Some(prev_ref) = secret_ref.take() {
        old_secret_to_delete = Some(prev_ref);
    }

    let mut row = provisional;
    row.secret_ref = secret_ref;

    let saved = db.upsert_smb_share(row, input.expected_rev).await?;

    if let Some(old_ref) = old_secret_to_delete {
        let _ = secrets.delete(&old_ref).await;
    }

    // M4: Invalidate cached Rex-owned WNet session when credentials or target share changed.
    if let Some(prev) = existing {
        let target_changed =
            prev.host_norm != saved.host_norm || prev.share_norm != saved.share_norm;
        let creds_changed = prev.auth_mode != saved.auth_mode
            || prev.user_name != saved.user_name
            || prev.domain != saved.domain
            || password_updated;
        if target_changed {
            smb_sessions
                .disconnect_share_if_owned(&prev.id, &prev.host_norm, &prev.share)
                .await;
        }
        if creds_changed {
            smb_sessions
                .invalidate_share_connection(&saved.host_norm, &saved.share)
                .await;
        }
    }

    raw_files::emit_library_source_changed(
        &app,
        "smb",
        if saved.rev == 1 { "created" } else { "updated" },
        saved.id.clone(),
    );
    Ok(SmbShareView::from(saved))
}

/// Delete an SMB share: delete DB row FIRST, then cancel owned WNet session & delete CredMan secret.
#[tauri::command]
pub async fn smb_share_delete(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    secrets: State<'_, SecretStore>,
    smb_sessions: State<'_, SmbSessionManager>,
    share_id: String,
) -> AppResult<()> {
    require_window_label(&window, &["main", "settings"], "smb_share_delete")?;
    let deleted = db.delete_smb_share(share_id).await?;
    if let Some(row) = deleted {
        raw_files::emit_library_source_changed(&app, "smb", "deleted", row.id.clone());
        smb_sessions
            .disconnect_share_if_owned(&row.id, &row.host_norm, &row.share)
            .await;
        if let Some(secret_ref) = row.secret_ref {
            let _ = secrets.delete(&secret_ref).await;
        }
    }
    Ok(())
}

/// Test connectivity and directory listing for a stored SMB share.
#[tauri::command]
pub async fn smb_share_test(
    window: WebviewWindow,
    db: State<'_, Db>,
    secrets: State<'_, SecretStore>,
    smb_sessions: State<'_, SmbSessionManager>,
    share_id: String,
) -> AppResult<SmbTestResult> {
    require_window_label(&window, &["main", "settings"], "smb_share_test")?;
    let share = db
        .get_smb_share(&share_id)
        .await?
        .ok_or_else(|| AppError::non_retryable("smb.shareNotFound", "SMB share not found"))?;
    smb_sessions.test_share(&share, &secrets).await
}
