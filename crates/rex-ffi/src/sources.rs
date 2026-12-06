use super::{decode, encode, FfiResult, RexCoreHandle};
use rex_core::sources::{raw_files::RawFilesListRequest, SmbShareUpsertInput};

#[uniffi::export]
impl RexCoreHandle {
    pub async fn smb_share_list(&self) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::sources::api::smb_share_list(&state.db).await?)
        })
        .await
    }

    pub async fn smb_share_upsert(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let input: SmbShareUpsertInput = decode(&request_json)?;
            encode(
                rex_core::sources::api::smb_share_upsert(
                    state.events.as_ref(),
                    &state.db,
                    &state.secrets,
                    &state.smb_sessions,
                    input,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn smb_share_delete(&self, share_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::sources::api::smb_share_delete(
                    state.events.as_ref(),
                    &state.db,
                    &state.secrets,
                    &state.smb_sessions,
                    share_id,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn local_folder_list(&self) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::sources::raw_files::api::local_folder_list(&state.db).await?)
        })
        .await
    }

    pub async fn local_folder_remove(&self, folder_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::sources::raw_files::api::local_folder_remove(
                    state.events.as_ref(),
                    &state.db,
                    folder_id,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn raw_files_list(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let request: RawFilesListRequest = decode(&request_json)?;
            encode(
                rex_core::sources::raw_files::api::raw_files_list(
                    &state.db,
                    &state.secrets,
                    &state.smb_sessions,
                    request,
                )
                .await?,
            )
        })
        .await
    }
}

/// The JVM SMB client uses these validated components without parsing the user URI.
#[derive(uniffi::Record)]
pub struct SmbResolvedUrl {
    pub share_id: String,
    pub host: String,
    pub port: u16,
    pub share: String,
    pub root_segments: Vec<String>,
    pub path_segments: Vec<String>,
    pub auth_mode: String,
    pub user_name: Option<String>,
    pub domain: Option<String>,
    pub password: Option<Vec<u8>>,
}

#[uniffi::export]
impl RexCoreHandle {
    pub async fn smb_resolve_subtitle_url(
        &self,
        video_uri: String,
        subtitle_uri: String,
    ) -> FfiResult<SmbResolvedUrl> {
        self.run_on_rt(move |state| async move {
            use rex_core::sources::smb::{parse_smb_url, validate_sibling_subtitle, SmbResolver};
            let video = parse_smb_url(&video_uri)?;
            let subtitle = parse_smb_url(&subtitle_uri)?;
            let shares = state.db.list_smb_shares().await?;
            let matched = SmbResolver::match_share(&video, &shares)?;
            // Accept either the configured host or the originally resolved alias for the same session.
            let mut aliases = matched.share.aliases.clone();
            aliases.push(video.host_norm.clone());
            validate_sibling_subtitle(
                video.port,
                &matched.share.host_norm,
                &matched.share.share_norm,
                video.parent_segments(),
                &subtitle,
                &aliases,
            )?;
            resolve_share(&state.secrets, matched, subtitle.segments).await
        })
        .await
    }

    pub async fn smb_resolve_url(&self, uri: String) -> FfiResult<SmbResolvedUrl> {
        self.run_on_rt(move |state| async move {
            use rex_core::sources::smb::{parse_smb_url, SmbResolver};
            let url = parse_smb_url(&uri)?;
            let shares = state.db.list_smb_shares().await?;
            let matched = SmbResolver::match_share(&url, &shares)?;
            resolve_share(&state.secrets, matched, url.segments).await
        })
        .await
    }
}

async fn resolve_share(
    secrets: &rex_core::storage::secrets::SecretStore,
    matched: rex_core::sources::smb::MatchedShare,
    path_segments: Vec<String>,
) -> rex_core::error::AppResult<SmbResolvedUrl> {
    use rex_core::error::AppError;
    let share = matched.share;
    let (auth_mode, password) = match share.auth_mode.as_str() {
        "password" => {
            let reference = share.secret_ref.as_deref().ok_or_else(|| {
                AppError::non_retryable(
                    "smb.credentialsRequired",
                    "Stored SMB credentials are missing",
                )
            })?;
            let secret = secrets.get(reference).await.map_err(|_| {
                AppError::non_retryable(
                    "smb.credentialsRequired",
                    "Re-enter the SMB share password",
                )
            })?;
            ("password", Some(secret.as_bytes().to_vec()))
        }
        "guest" => ("guest", None),
        "system" => {
            return Err(AppError::non_retryable(
                "smb.credentialsRequired",
                "Choose guest access or enter SMB credentials on Android",
            ));
        }
        _ => {
            return Err(AppError::invalid_arg(
                "Invalid stored SMB authentication mode",
            ))
        }
    };
    Ok(SmbResolvedUrl {
        share_id: share.id,
        host: share.host,
        port: share.port,
        share: share.share,
        root_segments: matched.root_segments,
        path_segments,
        auth_mode: auth_mode.into(),
        user_name: share.user_name,
        domain: share.domain,
        password,
    })
}
