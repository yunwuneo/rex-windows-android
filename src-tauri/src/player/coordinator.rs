//! Rust-side `PlaybackCoordinator` (B1, B2, B9):
//! - Resolves Drivemby `PlaybackInfo`, selects media source, authorizes SMB video + sibling subtitles,
//!   mints `127.0.0.1` loopback proxy leases (or diagnostic UNC fallback), and dispatches `loadfile`
//!   with Rust-only `MediaOrigin` and file-local `start=` / `sub-files-append`.
//! - Consumes the in-process `PlayerLifecycle` channel on a single serialized async task so that:
//!   - Episode switches ALWAYS enqueue old `Stopped` BEFORE new `Playing`.
//!   - `Ended` ALWAYS commits `user_media_state` + `playback_events` + `sync_outbox(stopped)` in one
//!     SQLite transaction BEFORE emitting `playback://session-ended` to `main`.
//!   - Sessions that never reached `FileLoaded` NEVER overwrite existing progress with 0.
//!   - Signed CDN link failures retry `PlaybackInfo` at most ONCE with the same `PlaySessionId`.
//! - Orchestrates B9 shutdown preparation (stop -> persist -> flush Stopped <= 1.5s -> close proxy & SMB).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tokio::sync::{mpsc, oneshot, Mutex};
use tracing::{debug, info, warn};
use url::Url;
use uuid::Uuid;

use crate::drivemby::media_client::DrivembySession;
use crate::drivemby::models::{classify_media_source, ClassifiedMediaSource, PLAYER_UA};
use crate::drivemby::sync::{enqueue_outbox_in_tx, OutboxPlaybackPayload, SyncOutboxWorker};
use crate::drivemby::DrivembyRegistry;
use crate::error::{now_unix_ms, require_window_label, AppError, AppResult, Ticks};
use crate::player::actor::{validate_media_target, EndReason, MediaOrigin, PlayerLifecycle};
use crate::player::{PlayerSnapshot, PlayerState};
use crate::sources::proxy::LoopbackProxy;
use crate::sources::smb::{SmbResolver, SmbSessionManager};
use crate::storage::db::{map_sqlite_err, Db};
use crate::storage::is_smb_direct_unc_fallback_enabled;
use crate::storage::secrets::SecretStore;

pub mod segments;
pub mod session;

use self::session::{
    display_metadata, file_key, hash_prefix, server_lines, source_dto, LastAuthorizedPlayback,
    PlaybackSessionContext, StartOptions,
};
use super::{tuning, LoadReason};
use crate::drivemby::models::MediaSourceDto;
use crate::storage::playback::TrackSelectionKey;

const SERVER_PROGRESS_INTERVAL: Duration = Duration::from_secs(10);
const LOCAL_PROGRESS_INTERVAL: Duration = Duration::from_secs(30);
const PAUSE_PING_INTERVAL: Duration = Duration::from_secs(60);
const SEEK_DEBOUNCE_INTERVAL: Duration = Duration::from_millis(600);
const SHUTDOWN_STOPPED_FLUSH_BUDGET: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionEndedEvent {
    pub catalog_id: Option<String>,
    pub item_id: Option<String>,
    pub session_uuid: String,
    pub position_ticks: Ticks,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_ticks: Option<Ticks>,
    pub completed: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartItemRequest {
    pub catalog_id: String,
    pub item_id: String,
    pub media_source_id: Option<String>,
    pub start_ticks: Option<Ticks>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenLocalRequest {
    pub path: String,
    pub title: Option<String>,
    pub start_ticks: Option<Ticks>,
}

#[derive(Debug, Clone)]
pub struct ActiveMediaContext {
    pub generation: u64,
    pub title: Option<String>,
    pub catalog_id: Option<String>,
    pub item_id: Option<String>,
    pub runtime_secs: Option<i64>,
    pub tmdb_id: Option<String>,
    pub item_type: Option<&'static str>,
    pub series_name: Option<String>,
    pub episode_name: Option<String>,
    pub season: Option<i32>,
    pub episode: Option<i32>,
    pub premiere_date: Option<String>,
    pub cancel: tokio_util::sync::CancellationToken,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartPlaybackResponse {
    pub session_uuid: String,
    pub generation: u64,
    pub play_session_id: Option<String>,
    pub media_source_id: Option<String>,
    pub transport: String,
    pub snapshot: PlayerSnapshot,
}

#[derive(Debug, Clone)]
struct ActivePlaybackSession {
    session_uuid: String,
    catalog_id: Option<String>,
    item_id: Option<String>,
    media_source_id: Option<String>,
    play_session_id: Option<String>,
    title: Option<String>,
    is_drivemby_http: bool,
    retried_signed_url: bool,
    started_at: i64,
    start_ticks: i64,
    last_pos_ticks: i64,
    runtime_ticks: i64,
    reached_file_loaded: bool,
    playback_restarted: bool,
    paused: bool,
    last_server_progress: Instant,
    last_local_persist: Instant,
    last_pause_ping: Instant,
    pending_seek_since: Option<Instant>,
}

#[derive(Clone)]
pub struct PlaybackCoordinator {
    inner: Arc<CoordinatorInner>,
}

struct CoordinatorInner {
    db: Db,
    secrets: SecretStore,
    registry: DrivembyRegistry,
    smb_sessions: SmbSessionManager,
    proxy: LoopbackProxy,
    sync_worker: SyncOutboxWorker,
    app_handle: Option<AppHandle>,
    sessions_by_gen: Mutex<HashMap<u64, ActivePlaybackSession>>,
    context: Mutex<Option<PlaybackSessionContext>>,
    shutdown_ended_waiter: Mutex<Option<oneshot::Sender<()>>>,
    #[cfg(test)]
    session_ended_hook: Mutex<Option<mpsc::UnboundedSender<SessionEndedEvent>>>,
}

impl PlaybackCoordinator {
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        app_handle: AppHandle,
        db: Db,
        secrets: SecretStore,
        registry: DrivembyRegistry,
        smb_sessions: SmbSessionManager,
        proxy: LoopbackProxy,
        sync_worker: SyncOutboxWorker,
    ) -> Self {
        let (tx, rx) = mpsc::channel::<PlayerLifecycle>(256);
        let player_state = app_handle.state::<PlayerState>();
        player_state.set_lifecycle_sender(tx);

        let coord = Self {
            inner: Arc::new(CoordinatorInner {
                db,
                secrets,
                registry,
                smb_sessions,
                proxy,
                sync_worker,
                app_handle: Some(app_handle),
                sessions_by_gen: Mutex::new(HashMap::new()),
                context: Mutex::new(None),
                shutdown_ended_waiter: Mutex::new(None),
                #[cfg(test)]
                session_ended_hook: Mutex::new(None),
            }),
        };

        let loop_coord = coord.clone();
        tauri::async_runtime::spawn(async move {
            loop_coord.run_lifecycle_loop(rx).await;
        });

        coord
    }

    /// Start playback of a Drivemby item entirely orchestrated in Rust (B1).
    pub async fn start_item(&self, req: StartItemRequest) -> AppResult<StartPlaybackResponse> {
        self.start_item_internal(req, StartOptions::default()).await
    }

    async fn resolve_resume_ticks(&self, req: &StartItemRequest, session: &DrivembySession) -> i64 {
        if self.setting_bool("player.alwaysPlayFromStart").await {
            return 0;
        }

        let local_state = self
            .inner
            .db
            .get_user_media_state(&req.catalog_id, &req.item_id)
            .await
            .ok()
            .flatten();
        let local_ticks = local_state.as_ref().map_or(0, |s| s.position_ticks.max(0));
        if local_state.is_some_and(|s| s.dirty_mask != 0) {
            return local_ticks;
        }

        // A positive server position can also represent an in-progress rewatch.
        session
            .get_item(&req.item_id)
            .await
            .ok()
            .and_then(|item| item.user_data)
            .map_or(local_ticks, |ud| ud.playback_position_ticks.raw().max(0))
    }

    async fn start_item_internal(
        &self,
        req: StartItemRequest,
        mut options: StartOptions,
    ) -> AppResult<StartPlaybackResponse> {
        let session = self.inner.registry.require_session(&req.catalog_id).await?;
        let prefetched = options.prefetched.take();
        let (epoch, token) = session.current_token();
        let warmed = prefetched
            .as_ref()
            .filter(|prefetch| {
                prefetch.line == options.line
                    && prefetch.token_epoch == epoch
                    && !token.is_empty()
                    && prefetch
                        .server
                        .upgrade()
                        .is_some_and(|server| Arc::ptr_eq(&server, &session))
            })
            .and_then(|prefetch| prefetch.playback.clone());
        drop(token);
        let (playback_info, trusted_base) = match warmed {
            Some(playback) => playback,
            None => {
                session
                    .get_playback_info_on_line(
                        &req.item_id,
                        req.media_source_id.as_deref(),
                        options.line,
                    )
                    .await?
            }
        };
        let selected_source = match req.media_source_id.as_deref() {
            Some(id) => playback_info
                .media_sources
                .iter()
                .find(|source| source.id == id),
            None => playback_info.media_sources.first(),
        }
        .ok_or_else(|| {
            AppError::non_retryable(
                "playback.noMediaSources",
                "The requested playable media source is unavailable",
            )
        })?;

        let (_, token) = session.current_token();
        let classified = classify_media_source(
            selected_source,
            &trusted_base,
            session.allow_http(),
            if token.is_empty() {
                None
            } else {
                Some(token.as_str())
            },
        );

        let session_uuid = Uuid::new_v4().to_string();
        let play_session_id = options
            .reuse_play_session_id
            .take()
            .or(playback_info.play_session_id)
            .unwrap_or_else(|| Uuid::new_v4().to_string());

        let (
            target_url,
            origin,
            headers,
            user_agent,
            sub_files,
            media_source_id,
            runtime_ticks,
            transport,
            is_drivemby_http,
        ) = match classified {
            ClassifiedMediaSource::Http {
                source_id,
                url,
                headers,
                external_subtitles,
                runtime_ticks,
                ..
            } => {
                let origin = MediaOrigin::DrivembyRemote {
                    catalog_id: req.catalog_id.clone(),
                    allow_http: session.allow_http(),
                };
                let subs = external_subtitles
                    .into_iter()
                    .map(|u| (u, origin.clone()))
                    .collect();
                (
                    url,
                    origin,
                    headers,
                    Some(PLAYER_UA.to_string()),
                    subs,
                    source_id,
                    runtime_ticks.unwrap_or(0),
                    "http".to_string(),
                    true,
                )
            }
            ClassifiedMediaSource::Smb {
                source_id,
                smb_url,
                external_subtitles,
                runtime_ticks,
                ..
            } => {
                let shares = self.inner.db.list_smb_shares().await?;
                let matched = SmbResolver::match_share(&smb_url, &shares)?;
                self.inner
                    .smb_sessions
                    .ensure_connected(&matched.share, &self.inner.secrets)
                    .await?;

                let smb_url_clone = smb_url.clone();
                let matched_clone = matched.clone();
                let auth_video = tokio::task::spawn_blocking(move || {
                    SmbResolver::authorize_video(&smb_url_clone, &matched_clone)
                })
                .await
                .map_err(|e| AppError::internal(format!("SMB authorize task panicked: {e}")))??;

                // Authorize eligible sibling subtitles on the same SMB share.
                let mut auth_subs = Vec::new();
                for sub_url in external_subtitles {
                    let v_clone = auth_video.clone();
                    let aliases = matched.share.aliases.clone();
                    let sub_res = tokio::task::spawn_blocking(move || {
                        SmbResolver::authorize_sibling_subtitle(&v_clone, &sub_url, &aliases)
                    })
                    .await;
                    match sub_res {
                        Ok(Ok(auth_sub)) => auth_subs.push(auth_sub),
                        Ok(Err(err)) => {
                            warn!(error = %err, "Skipped unauthorized external SMB subtitle");
                        }
                        Err(_) => {}
                    }
                }

                let direct_unc = is_smb_direct_unc_fallback_enabled(&self.inner.db).await;
                if direct_unc {
                    let origin = MediaOrigin::SmbMatched {
                        share_id: matched.share.id.clone(),
                        host_norm: matched.share.host_norm.clone(),
                        share_norm: matched.share.share_norm.clone(),
                    };
                    let subs = auth_subs
                        .into_iter()
                        .map(|s| (s.unc_path().to_string_lossy().into_owned(), origin.clone()))
                        .collect();
                    (
                        auth_video.unc_path().to_string_lossy().into_owned(),
                        origin,
                        Vec::new(),
                        None,
                        subs,
                        source_id,
                        runtime_ticks.unwrap_or(0),
                        "smb-direct-unc".to_string(),
                        false,
                    )
                } else {
                    // Default architecture decision #2: 127.0.0.1 loopback HTTP Range proxy.
                    let (_, video_proxy_url) = self
                        .inner
                        .proxy
                        .create_lease(auth_video, session_uuid.clone())
                        .await?;
                    let port = self
                        .inner
                        .proxy
                        .port()
                        .ok_or_else(|| AppError::internal("Loopback proxy port missing"))?;
                    let origin = MediaOrigin::LocalProxy { port };

                    let mut subs = Vec::with_capacity(auth_subs.len());
                    for auth_sub in auth_subs {
                        if let Ok((_, sub_url)) = self
                            .inner
                            .proxy
                            .create_lease(auth_sub, session_uuid.clone())
                            .await
                        {
                            subs.push((sub_url, origin.clone()));
                        }
                    }

                    (
                        video_proxy_url,
                        origin,
                        Vec::new(),
                        None,
                        subs,
                        source_id,
                        runtime_ticks.unwrap_or(0),
                        "smb-proxy".to_string(),
                        false,
                    )
                }
            }
            ClassifiedMediaSource::Unsupported { reason, .. } => {
                return Err(AppError::non_retryable(
                    "playback.unsupportedSource",
                    format!("MediaSource cannot be played: {reason}"),
                ));
            }
        };

        // Resolve the resume position after network and SMB preparation.
        let start_ticks = match (options.reason, options.expected_gen, req.start_ticks) {
            (LoadReason::SourceSwitch, Some(gen), Some(prior)) => self
                .snapshot(gen)
                .await
                .ok()
                .filter(|s| s.position > 0.0)
                .map(|s| Ticks::from_secs_f64(s.position).raw())
                .unwrap_or(prior.raw()),
            (_, _, Some(ticks)) => ticks.raw().max(0),
            (_, _, None) => self.resolve_resume_ticks(&req, &session).await,
        };
        if let Some(fallback) = &mut options.fallback {
            fallback.request.start_ticks = Some(Ticks(start_ticks));
        }
        let start_secs = (start_ticks > 0).then(|| Ticks(start_ticks).as_secs_f64());
        let remembered = self
            .inner
            .db
            .get_track_selection(TrackSelectionKey {
                catalog_id: req.catalog_id.clone(),
                item_id: req.item_id.clone(),
                media_source_id: media_source_id.clone(),
            })
            .await
            .unwrap_or_default();

        let resolved_title = req
            .title
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| display_metadata(selected_source.name.clone()));

        // The actor can emit FileLoaded or Ended before its load reply is
        // handled here. Keep lifecycle handling behind session registration.
        let app_handle = self
            .inner
            .app_handle
            .as_ref()
            .ok_or_else(|| AppError::internal("AppHandle unavailable in PlaybackCoordinator"))?;
        let mut sessions = self.inner.sessions_by_gen.lock().await;
        let player_state = app_handle.state::<PlayerState>();
        let load_res = player_state
            .load_coordinated(
                app_handle,
                target_url,
                origin,
                resolved_title.clone(),
                user_agent,
                None,
                headers,
                start_secs,
                sub_files,
                tuning::LoadOptions {
                    reason: options.reason,
                    tracks: remembered,
                    expected_gen: options.expected_gen,
                },
            )
            .await;

        let snapshot = match load_res {
            Ok(snap) => snap,
            Err(err) => {
                // §5.3: Load failed -> revoke ONLY the newly minted lease and keep any existing session intact!
                self.inner.proxy.revoke_session(&session_uuid);
                return Err(AppError::non_retryable(
                    "playback.loadFailed",
                    format!("Failed loading media into player: {err}"),
                ));
            }
        };

        let gen = snapshot.generation;
        self.inner.proxy.bind_generation(&session_uuid, gen);

        let lines = server_lines(&session, &trusted_base);
        let line = lines
            .iter()
            .find(|line| line.is_active)
            .map(|line| line.index);
        let media_key = format!("drivemby:{}:item:{}", req.catalog_id, req.item_id);
        let target = LastAuthorizedPlayback::Drivemby {
            request: StartItemRequest {
                media_source_id: Some(media_source_id.clone()),
                start_ticks: Some(Ticks(start_ticks)),
                title: resolved_title.clone(),
                ..req.clone()
            },
            line,
        };
        let mut context =
            PlaybackSessionContext::new(&snapshot, "drivemby", media_key, &transport, target);
        context.dto.catalog_id = Some(req.catalog_id.clone());
        context.dto.item_id = Some(req.item_id.clone());
        context.dto.current_media_source_id = Some(media_source_id.clone());
        context.dto.media_sources = playback_info
            .media_sources
            .into_iter()
            .filter(|source| {
                crate::drivemby::media_client::validate_emby_path_segment(
                    "media_source_id",
                    &source.id,
                )
                .is_ok()
            })
            .map(|source| {
                source_dto(
                    MediaSourceDto::from(source),
                    &media_source_id,
                    options.failed_source.as_deref(),
                )
            })
            .collect();
        context.dto.server_lines = lines;
        context.fallback = options.fallback;
        context.failed_source = options.failed_source;
        context.fallback_notice = options.fallback_notice;
        let cancel = context.cancel.clone();
        let item_id = req.item_id.clone();

        let now_inst = Instant::now();
        let active = ActivePlaybackSession {
            session_uuid: session_uuid.clone(),
            catalog_id: Some(req.catalog_id),
            item_id: Some(req.item_id),
            media_source_id: Some(media_source_id.clone()),
            play_session_id: Some(play_session_id.clone()),
            title: resolved_title,
            is_drivemby_http,
            retried_signed_url: options.reason == LoadReason::Relink
                || options.reason == LoadReason::SourceSwitch,
            started_at: now_unix_ms(),
            start_ticks,
            last_pos_ticks: start_ticks,
            runtime_ticks,
            reached_file_loaded: false,
            playback_restarted: false,
            paused: false,
            last_server_progress: now_inst,
            last_local_persist: now_inst,
            last_pause_ping: now_inst,
            pending_seek_since: None,
        };
        sessions.insert(gen, active);
        self.install_context(context).await;
        drop(sessions);
        tauri::async_runtime::spawn(self.clone().hydrate(
            gen,
            session,
            item_id,
            cancel,
            prefetched.map(|prefetch| prefetch.item.clone()),
        ));

        Ok(StartPlaybackResponse {
            session_uuid,
            generation: gen,
            play_session_id: Some(play_session_id),
            media_source_id: Some(media_source_id),
            transport,
            snapshot,
        })
    }

    /// Open a user-selected local disk file (and in `debug_assertions` builds, optional remote HTTP(S) test URL) (H2).
    pub async fn open_local(&self, req: OpenLocalRequest) -> AppResult<StartPlaybackResponse> {
        self.open_local_inner(req, None).await
    }

    async fn open_local_inner(
        &self,
        req: OpenLocalRequest,
        expected_gen: Option<u64>,
    ) -> AppResult<StartPlaybackResponse> {
        let validated_path = validate_open_local_target(&req.path, cfg!(debug_assertions))?;
        let identity = std::fs::canonicalize(&validated_path)
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|_| validated_path.clone());
        let media_key = file_key(&identity);
        let target = LastAuthorizedPlayback::Local(req.clone());
        let start_ticks = req.start_ticks.map(|t| t.raw().max(0)).unwrap_or(0);
        let start_secs = if start_ticks > 0 {
            Some(Ticks(start_ticks).as_secs_f64())
        } else {
            None
        };
        let session_uuid = Uuid::new_v4().to_string();

        let app_handle = self
            .inner
            .app_handle
            .as_ref()
            .ok_or_else(|| AppError::internal("AppHandle unavailable in PlaybackCoordinator"))?;
        let mut sessions = self.inner.sessions_by_gen.lock().await;
        let player_state = app_handle.state::<PlayerState>();
        let snapshot = player_state
            .load_coordinated(
                app_handle,
                validated_path,
                MediaOrigin::UserProvided,
                req.title.clone(),
                None,
                None,
                Vec::new(),
                start_secs,
                Vec::new(),
                tuning::LoadOptions {
                    expected_gen,
                    ..Default::default()
                },
            )
            .await
            .map_err(|e| AppError::non_retryable("playback.loadFailed", e))?;

        let gen = snapshot.generation;
        let now_inst = Instant::now();
        let active = ActivePlaybackSession {
            session_uuid: session_uuid.clone(),
            catalog_id: None,
            item_id: None,
            media_source_id: None,
            play_session_id: None,
            title: req.title,
            is_drivemby_http: false,
            retried_signed_url: false,
            started_at: now_unix_ms(),
            start_ticks,
            last_pos_ticks: start_ticks,
            runtime_ticks: 0,
            reached_file_loaded: false,
            playback_restarted: false,
            paused: false,
            last_server_progress: now_inst,
            last_local_persist: now_inst,
            last_pause_ping: now_inst,
            pending_seek_since: None,
        };
        sessions.insert(gen, active);
        self.install_context(PlaybackSessionContext::new(
            &snapshot, "local", media_key, "local", target,
        ))
        .await;

        Ok(StartPlaybackResponse {
            session_uuid,
            generation: gen,
            play_session_id: None,
            media_source_id: None,
            transport: "local".to_string(),
            snapshot,
        })
    }

    /// Returns `true` if there is currently an active tracked playback session.
    pub async fn has_active_session(&self) -> bool {
        !self.inner.sessions_by_gen.lock().await.is_empty()
    }

    /// Start controlled playback of a validated video inside a registered `local_folders` root (§3.2).
    pub async fn start_raw_file_local(
        &self,
        folder_id: String,
        canonical_root: std::path::PathBuf,
        file_path: std::path::PathBuf,
        title: Option<String>,
        start_ticks: Option<Ticks>,
    ) -> AppResult<StartPlaybackResponse> {
        self.start_raw_file_local_inner(
            folder_id,
            canonical_root,
            file_path,
            title,
            start_ticks,
            None,
        )
        .await
    }

    async fn start_raw_file_local_inner(
        &self,
        folder_id: String,
        canonical_root: std::path::PathBuf,
        file_path: std::path::PathBuf,
        title: Option<String>,
        start_ticks: Option<Ticks>,
        expected_gen: Option<u64>,
    ) -> AppResult<StartPlaybackResponse> {
        let target = LastAuthorizedPlayback::RawLocal {
            folder_id: folder_id.clone(),
            root: canonical_root.clone(),
            file: file_path.clone(),
            title: title.clone(),
            start: start_ticks,
        };
        let media_key = file_key(&file_path.to_string_lossy());
        let start_ticks_raw = start_ticks.map(|t| t.raw().max(0)).unwrap_or(0);
        let start_secs = if start_ticks_raw > 0 {
            Some(Ticks(start_ticks_raw).as_secs_f64())
        } else {
            None
        };
        let session_uuid = Uuid::new_v4().to_string();
        let origin = MediaOrigin::LocalFolder {
            folder_id,
            canonical_root,
            app_data_dir: self.inner.db.data_dir().to_path_buf(),
        };
        let target_str = file_path.to_string_lossy().into_owned();
        // Pre-validate before locking coordinator/launching window.
        validate_media_target(&target_str, &origin)
            .map_err(|e| AppError::non_retryable("rawFiles.outsideRoot", e))?;

        let app_handle = self
            .inner
            .app_handle
            .as_ref()
            .ok_or_else(|| AppError::internal("AppHandle unavailable in PlaybackCoordinator"))?;
        let mut sessions = self.inner.sessions_by_gen.lock().await;
        let player_state = app_handle.state::<PlayerState>();
        let snapshot = player_state
            .load_coordinated(
                app_handle,
                target_str,
                origin,
                title.clone(),
                None,
                None,
                Vec::new(),
                start_secs,
                Vec::new(),
                tuning::LoadOptions {
                    expected_gen,
                    ..Default::default()
                },
            )
            .await
            .map_err(|e| AppError::non_retryable("playback.loadFailed", e))?;

        let gen = snapshot.generation;
        let now_inst = Instant::now();
        sessions.insert(
            gen,
            ActivePlaybackSession {
                session_uuid: session_uuid.clone(),
                catalog_id: None,
                item_id: None,
                media_source_id: None,
                play_session_id: None,
                title,
                is_drivemby_http: false,
                retried_signed_url: false,
                started_at: now_unix_ms(),
                start_ticks: start_ticks_raw,
                last_pos_ticks: start_ticks_raw,
                runtime_ticks: 0,
                reached_file_loaded: false,
                playback_restarted: false,
                paused: false,
                last_server_progress: now_inst,
                last_local_persist: now_inst,
                last_pause_ping: now_inst,
                pending_seek_since: None,
            },
        );

        self.install_context(PlaybackSessionContext::new(
            &snapshot,
            "raw_local",
            media_key,
            "local-folder",
            target,
        ))
        .await;

        Ok(StartPlaybackResponse {
            session_uuid,
            generation: gen,
            play_session_id: None,
            media_source_id: None,
            transport: "local-folder".to_string(),
            snapshot,
        })
    }

    /// Start controlled playback of a raw SMB video via `SmbResolver::authorize_video` + `127.0.0.1` LoopbackProxy (§3.2).
    pub async fn start_raw_file_smb(
        &self,
        smb_url: crate::sources::smb::SmbUrl,
        title: Option<String>,
        start_ticks: Option<Ticks>,
    ) -> AppResult<StartPlaybackResponse> {
        self.start_raw_file_smb_inner(smb_url, title, start_ticks, None)
            .await
    }

    async fn start_raw_file_smb_inner(
        &self,
        smb_url: crate::sources::smb::SmbUrl,
        title: Option<String>,
        start_ticks: Option<Ticks>,
        expected_gen: Option<u64>,
    ) -> AppResult<StartPlaybackResponse> {
        let target = LastAuthorizedPlayback::RawSmb {
            url: smb_url.clone(),
            title: title.clone(),
            start: start_ticks,
        };
        let shares = self.inner.db.list_smb_shares().await?;
        let matched = SmbResolver::match_share(&smb_url, &shares)?;
        self.inner
            .smb_sessions
            .ensure_connected(&matched.share, &self.inner.secrets)
            .await?;

        let smb_url_clone = smb_url.clone();
        let matched_clone = matched.clone();
        let auth_video = tokio::task::spawn_blocking(move || {
            SmbResolver::authorize_video(&smb_url_clone, &matched_clone)
        })
        .await
        .map_err(|e| AppError::internal(format!("SMB authorize task panicked: {e}")))??;

        let media_key = file_key(&auth_video.unc_path().to_string_lossy());
        let session_uuid = Uuid::new_v4().to_string();
        let direct_unc = is_smb_direct_unc_fallback_enabled(&self.inner.db).await;
        let (target_url, origin, transport) = if direct_unc {
            let origin = MediaOrigin::SmbMatched {
                share_id: matched.share.id.clone(),
                host_norm: matched.share.host_norm.clone(),
                share_norm: matched.share.share_norm.clone(),
            };
            (
                auth_video.unc_path().to_string_lossy().into_owned(),
                origin,
                "smb-direct-unc".to_string(),
            )
        } else {
            let (_, video_proxy_url) = self
                .inner
                .proxy
                .create_lease(auth_video, session_uuid.clone())
                .await?;
            let port = self
                .inner
                .proxy
                .port()
                .ok_or_else(|| AppError::internal("Loopback proxy port missing"))?;
            (
                video_proxy_url,
                MediaOrigin::LocalProxy { port },
                "smb-proxy".to_string(),
            )
        };

        let start_ticks_raw = start_ticks.map(|t| t.raw().max(0)).unwrap_or(0);
        let start_secs = if start_ticks_raw > 0 {
            Some(Ticks(start_ticks_raw).as_secs_f64())
        } else {
            None
        };

        let app_handle = self
            .inner
            .app_handle
            .as_ref()
            .ok_or_else(|| AppError::internal("AppHandle unavailable in PlaybackCoordinator"))?;
        let mut sessions = self.inner.sessions_by_gen.lock().await;
        let player_state = app_handle.state::<PlayerState>();
        let load_res = player_state
            .load_coordinated(
                app_handle,
                target_url,
                origin,
                title.clone(),
                None,
                None,
                Vec::new(),
                start_secs,
                Vec::new(),
                tuning::LoadOptions {
                    expected_gen,
                    ..Default::default()
                },
            )
            .await;

        let snapshot = match load_res {
            Ok(snap) => snap,
            Err(err) => {
                self.inner.proxy.revoke_session(&session_uuid);
                return Err(AppError::non_retryable(
                    "playback.loadFailed",
                    format!("Failed loading SMB raw file: {err}"),
                ));
            }
        };

        let gen = snapshot.generation;
        self.inner.proxy.bind_generation(&session_uuid, gen);
        let now_inst = Instant::now();
        sessions.insert(
            gen,
            ActivePlaybackSession {
                session_uuid: session_uuid.clone(),
                catalog_id: None,
                item_id: None,
                media_source_id: None,
                play_session_id: None,
                title,
                is_drivemby_http: false,
                retried_signed_url: false,
                started_at: now_unix_ms(),
                start_ticks: start_ticks_raw,
                last_pos_ticks: start_ticks_raw,
                runtime_ticks: 0,
                reached_file_loaded: false,
                playback_restarted: false,
                paused: false,
                last_server_progress: now_inst,
                last_local_persist: now_inst,
                last_pause_ping: now_inst,
                pending_seek_since: None,
            },
        );

        self.install_context(PlaybackSessionContext::new(
            &snapshot, "raw_smb", media_key, &transport, target,
        ))
        .await;

        Ok(StartPlaybackResponse {
            session_uuid,
            generation: gen,
            play_session_id: None,
            media_source_id: None,
            transport,
            snapshot,
        })
    }

    /// Verify that `expected_generation` is currently active and return Rust-owned media context (B9).
    pub async fn active_session_context(
        &self,
        expected_generation: u64,
    ) -> AppResult<ActiveMediaContext> {
        let sessions = self.inner.sessions_by_gen.lock().await;
        let active_gen = sessions.keys().copied().max();
        if active_gen != Some(expected_generation) {
            return Err(AppError::non_retryable(
                "rexscript.player.staleGeneration",
                "Requested playback generation is no longer active",
            ));
        }
        let sess = sessions.get(&expected_generation).ok_or_else(|| {
            AppError::non_retryable(
                "rexscript.player.staleGeneration",
                "Requested playback generation is no longer active",
            )
        })?;
        let runtime_secs = if sess.runtime_ticks > 0 {
            Some(sess.runtime_ticks / crate::error::TICKS_PER_SECOND)
        } else {
            None
        };
        let guard = self.inner.context.lock().await;
        let context = guard
            .as_ref()
            .filter(|context| context.dto.generation == expected_generation);
        let dto = context.map(|context| &context.dto);
        Ok(ActiveMediaContext {
            generation: expected_generation,
            title: dto
                .map(|dto| dto.title.clone())
                .or_else(|| sess.title.clone()),
            catalog_id: sess.catalog_id.clone(),
            item_id: sess.item_id.clone(),
            runtime_secs,
            tmdb_id: dto.and_then(|dto| dto.tmdb_id.clone()),
            item_type: dto.and_then(|dto| dto.item_type),
            series_name: dto.and_then(|dto| dto.series_name.clone()),
            episode_name: dto
                .filter(|dto| dto.item_type == Some("Episode"))
                .map(|dto| dto.title.clone()),
            season: dto.and_then(|dto| dto.season_number),
            episode: dto.and_then(|dto| dto.episode_number),
            premiere_date: dto.and_then(|dto| dto.premiere_date.clone()),
            cancel: context
                .map(|ctx| ctx.cancel.child_token())
                .unwrap_or_default(),
        })
    }

    /// Start playback for a controlled `127.0.0.1` RexScript plugin media proxy lease (B4, B9, M1).
    /// Binds `lease_token` to the newly minted playback generation BEFORE releasing `sessions_by_gen`,
    /// guaranteeing `bind_generation` strictly happens-before any `Ended` event's `revoke_generation`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn start_plugin_stream(
        &self,
        lease_token: &str,
        proxy_url: String,
        proxy_port: u16,
        title: Option<String>,
        start_ticks: Option<Ticks>,
        sub_files: Vec<(String, MediaOrigin)>,
        target: LastAuthorizedPlayback,
        expected_gen: Option<u64>,
    ) -> AppResult<StartPlaybackResponse> {
        let start_ticks_raw = start_ticks.map(|t| t.raw().max(0)).unwrap_or(0);
        let start_secs = if start_ticks_raw > 0 {
            Some(Ticks(start_ticks_raw).as_secs_f64())
        } else {
            None
        };
        let session_uuid = Uuid::new_v4().to_string();

        let app_handle = self
            .inner
            .app_handle
            .as_ref()
            .ok_or_else(|| AppError::internal("AppHandle unavailable in PlaybackCoordinator"))?;
        let origin = MediaOrigin::PluginProxy { port: proxy_port };

        let mut sessions = self.inner.sessions_by_gen.lock().await;
        let player_state = app_handle.state::<PlayerState>();
        let snapshot = player_state
            .load_coordinated(
                app_handle,
                proxy_url,
                origin,
                title.clone(),
                None,
                None,
                Vec::new(),
                start_secs,
                sub_files,
                tuning::LoadOptions {
                    expected_gen,
                    ..Default::default()
                },
            )
            .await
            .map_err(|e| AppError::non_retryable("playback.loadFailed", e))?;

        let gen = snapshot.generation;
        if let Some(hub) = app_handle.try_state::<crate::rexscript::manager::ScriptEngineHub>() {
            hub.media_proxy().bind_generation(lease_token, gen);
        }
        let now_inst = Instant::now();
        let active = ActivePlaybackSession {
            session_uuid: session_uuid.clone(),
            catalog_id: None,
            item_id: None,
            media_source_id: None,
            play_session_id: None,
            title,
            is_drivemby_http: false,
            retried_signed_url: false,
            started_at: now_unix_ms(),
            start_ticks: start_ticks_raw,
            last_pos_ticks: start_ticks_raw,
            runtime_ticks: 0,
            reached_file_loaded: false,
            playback_restarted: false,
            paused: false,
            last_server_progress: now_inst,
            last_local_persist: now_inst,
            last_pause_ping: now_inst,
            pending_seek_since: None,
        };
        sessions.insert(gen, active);
        let install_id = match &target {
            LastAuthorizedPlayback::Plugin { install_id, .. } => install_id,
            _ => unreachable!(),
        };
        let media_key = format!(
            "plugin:{install_id}:{}",
            hash_prefix(snapshot.title.as_deref().unwrap_or_default())
        );
        self.install_context(PlaybackSessionContext::new(
            &snapshot,
            "rexscript",
            media_key,
            "rexscript-proxy",
            target,
        ))
        .await;

        Ok(StartPlaybackResponse {
            session_uuid,
            generation: gen,
            play_session_id: None,
            media_source_id: None,
            transport: "rexscript-proxy".to_string(),
            snapshot,
        })
    }

    /// Deliver a materialized plugin subtitle into libmpv (`sub-add`) for `expected_generation` (Blocker 2).
    pub async fn add_plugin_subtitle(
        &self,
        expected_generation: u64,
        local_path: std::path::PathBuf,
        subtitles_root: std::path::PathBuf,
        title: Option<String>,
        lang: Option<String>,
        select_primary: bool,
    ) -> AppResult<super::SubtitleAttachment> {
        self.active_session_context(expected_generation).await?;
        let app_handle = self
            .inner
            .app_handle
            .as_ref()
            .ok_or_else(|| AppError::internal("AppHandle unavailable in PlaybackCoordinator"))?;
        let player_state = app_handle.state::<PlayerState>();
        player_state
            .add_subtitle_coordinated(
                expected_generation,
                local_path.to_string_lossy().into_owned(),
                MediaOrigin::PluginSubtitle {
                    root_dir: subtitles_root,
                },
                title,
                lang,
                select_primary,
            )
            .await
            .map_err(|error| {
                if error.code == "player.staleGeneration" {
                    error
                } else {
                    AppError::non_retryable("rexscript.subtitle.attachFailed", error.message)
                }
            })
    }

    /// Immediately revoke all generation-bound proxy leases without acquiring `sessions_by_gen`.
    /// Prevents a stalled SMB stream from blocking `mpv stop` during `hide_and_stop` while
    /// avoiding AB-BA lock inversion with `PlayerState::init_lock` and preserving in-flight loads.
    pub fn revoke_active_proxy_leases(&self) -> usize {
        self.inner.proxy.revoke_bound_leases()
    }

    /// B9 pre-teardown step:
    /// 1. Stop active playback and wait briefly for `Ended` to persist to SQLite.
    /// 2. Best-effort flush `Stopped` to Drivemby (<= 1.5s).
    /// 3. Stop outbox worker, shut down loopback proxy, and disconnect Rex-owned SMB sessions.
    pub async fn prepare_for_shutdown(&self) {
        let has_active = !self.inner.sessions_by_gen.lock().await.is_empty();
        if has_active {
            if let Some(ref app_handle) = self.inner.app_handle {
                let (tx, rx) = oneshot::channel();
                *self.inner.shutdown_ended_waiter.lock().await = Some(tx);
                let player_state = app_handle.state::<PlayerState>();
                player_state.stop_playback_only().await;
                let _ = tokio::time::timeout(Duration::from_millis(800), rx).await;
            }
        }

        // Cancel background delivery before the bounded drain so a stalled
        // request cannot keep the shutdown flush waiting for the dispatch lock.
        self.inner.sync_worker.stop();
        self.inner
            .sync_worker
            .flush_stopped_best_effort(SHUTDOWN_STOPPED_FLUSH_BUDGET)
            .await;

        self.inner.proxy.shutdown();
        self.inner.smb_sessions.disconnect_all_owned().await;
        info!("PlaybackCoordinator completed B9 shutdown preparation");
    }

    /// Single serialized lifecycle event loop guaranteeing strict ordering (B2, §4.4):
    /// Old generation `Ended` + `Stopped` outbox enqueue ALWAYS precedes new generation `Playing`.
    async fn run_lifecycle_loop(self, mut rx: mpsc::Receiver<PlayerLifecycle>) {
        let mut tick = tokio::time::interval(Duration::from_millis(500));
        loop {
            tokio::select! {
                maybe_ev = rx.recv() => {
                    let Some(ev) = maybe_ev else {
                        break;
                    };
                    self.handle_lifecycle_event(ev).await;
                }
                _ = tick.tick() => {
                    self.handle_periodic_timers().await;
                }
            }
        }
    }

    async fn handle_lifecycle_event(&self, event: PlayerLifecycle) {
        match event {
            PlayerLifecycle::Started { gen } => {
                debug!(gen, "Coordinator observed Started");
            }
            PlayerLifecycle::FileLoaded { gen, duration } => {
                let dur_ticks = Ticks::from_secs_f64(duration).raw();
                let snapshot_sess = {
                    let mut guard = self.inner.sessions_by_gen.lock().await;
                    let Some(sess) = guard.get_mut(&gen) else {
                        return;
                    };
                    sess.reached_file_loaded = true;
                    if dur_ticks > 0 {
                        sess.runtime_ticks = dur_ticks;
                    }
                    sess.clone()
                };

                // Persist the initial event and Playing together. The outbox
                // sends an older episode's Stopped before this Playing.
                self.schedule_segments(gen, true);
                self.finish_source_restore(gen).await;
                let ev_id = Uuid::new_v4().to_string();
                let write_res = self
                    .inner
                    .db
                    .write(move |tx| {
                        tx.execute(
                            "INSERT OR IGNORE INTO playback_events (
                                id, session_uuid, catalog_id, item_id, media_source_id, play_session_id,
                                started_at, ended_at, start_ticks, end_ticks, runtime_ticks, end_reason, completed
                             ) VALUES (?1,?2,?3,?4,?5,?6,?7,NULL,?8,?8,?9,NULL,0)",
                            rusqlite::params![
                                ev_id,
                                snapshot_sess.session_uuid,
                                snapshot_sess.catalog_id,
                                snapshot_sess.item_id,
                                snapshot_sess.media_source_id,
                                snapshot_sess.play_session_id,
                                snapshot_sess.started_at,
                                snapshot_sess.start_ticks,
                                snapshot_sess.runtime_ticks,
                            ],
                        )
                        .map_err(map_sqlite_err)?;
                        if let (Some(cid), Some(iid), Some(psid)) = (
                            snapshot_sess.catalog_id.as_deref(),
                            snapshot_sess.item_id.as_deref(),
                            snapshot_sess.play_session_id,
                        ) {
                            let payload = OutboxPlaybackPayload {
                                play_session_id: psid,
                                media_source_id: snapshot_sess.media_source_id,
                                position_ticks: snapshot_sess.start_ticks,
                                is_paused: false,
                            };
                            let payload_json = serde_json::to_string(&payload)
                                .map_err(|e| AppError::internal(e.to_string()))?;
                            enqueue_outbox_in_tx(
                                tx,
                                &format!("playing:{}", snapshot_sess.session_uuid),
                                cid,
                                "playing",
                                iid,
                                &payload_json,
                            )?;
                        }
                        Ok(())
                    })
                    .await;

                if let Err(err) = write_res {
                    warn!(error = %err, "Failed persisting FileLoaded playback session to SQLite");
                } else {
                    self.inner.sync_worker.wake();
                }
            }
            PlayerLifecycle::TimelineChanged {
                gen,
                duration_became_known,
                duration,
            } => {
                self.schedule_segments(gen, duration_became_known);
                if !duration_became_known {
                    return;
                }
                let runtime_ticks = Ticks::from_secs_f64(duration).raw();
                if runtime_ticks <= 0 {
                    return;
                }
                let session_uuid = {
                    let mut sessions = self.inner.sessions_by_gen.lock().await;
                    let Some(sess) = sessions.get_mut(&gen) else {
                        return;
                    };
                    if sess.runtime_ticks <= 0 {
                        sess.runtime_ticks = runtime_ticks;
                    }
                    sess.session_uuid.clone()
                };
                let write_res = self
                    .inner
                    .db
                    .write(move |tx| {
                        tx.execute(
                            "UPDATE playback_events SET runtime_ticks = ?1
                             WHERE session_uuid = ?2 AND runtime_ticks <= 0",
                            rusqlite::params![runtime_ticks, session_uuid],
                        )
                        .map_err(map_sqlite_err)?;
                        Ok(())
                    })
                    .await;
                if let Err(err) = write_res {
                    warn!(gen, error = %err, "Failed saving playback duration to SQLite");
                }
            }
            PlayerLifecycle::Progress {
                gen,
                pos,
                paused,
                playback_restarted,
            } => {
                let pos_ticks = Ticks::from_secs_f64(pos).raw();
                let mut persist_local = false;
                let mut report_progress = false;
                let sess_copy = {
                    let mut guard = self.inner.sessions_by_gen.lock().await;
                    let Some(sess) = guard.get_mut(&gen) else {
                        return;
                    };
                    if !sess.reached_file_loaded {
                        return;
                    }
                    let pause_toggled = sess.paused != paused;
                    sess.paused = paused;
                    if playback_restarted {
                        sess.playback_restarted = true;
                    }
                    if sess.playback_restarted {
                        sess.last_pos_ticks = pos_ticks;
                    }

                    let now = Instant::now();
                    if pause_toggled {
                        persist_local = true;
                        report_progress = true;
                        sess.last_local_persist = now;
                        sess.last_server_progress = now;
                    } else if !paused {
                        if now.duration_since(sess.last_local_persist) >= LOCAL_PROGRESS_INTERVAL {
                            persist_local = true;
                            sess.last_local_persist = now;
                        }
                        if now.duration_since(sess.last_server_progress) >= SERVER_PROGRESS_INTERVAL {
                            report_progress = true;
                            sess.last_server_progress = now;
                        }
                    }
                    sess.clone()
                };

                if persist_local {
                    self.persist_local_position(&sess_copy).await;
                }
                if report_progress {
                    self.enqueue_server_progress(&sess_copy).await;
                }
            }
            PlayerLifecycle::Seeked { gen, pos } => {
                let pos_ticks = Ticks::from_secs_f64(pos).raw();
                let mut guard = self.inner.sessions_by_gen.lock().await;
                if let Some(sess) = guard.get_mut(&gen) {
                    if sess.reached_file_loaded {
                        sess.last_pos_ticks = pos_ticks;
                        sess.playback_restarted = true;
                        sess.pending_seek_since = Some(Instant::now());
                    }
                }
            }
            PlayerLifecycle::Ended {
                gen,
                reason,
                last_pos,
                duration,
                reached_file_loaded,
                playback_restarted,
                error,
            } => {
                let sess = self.inner.sessions_by_gen.lock().await.remove(&gen);
                let Some(mut sess) = sess else {
                    return;
                };

                let (fallback, line) = {
                    let mut guard = self.inner.context.lock().await;
                    if let Some(ctx) = guard.as_mut().filter(|ctx| ctx.dto.generation == gen) {
                        ctx.cancel.cancel();
                        let line = ctx
                            .dto
                            .server_lines
                            .iter()
                            .find(|line| line.is_active)
                            .map(|line| line.index);
                        let fallback = ctx.take_source_fallback(
                            reason,
                            playback_restarted || sess.playback_restarted,
                        );
                        (fallback, line)
                    } else {
                        (None, None)
                    }
                };

                // Immediately revoke proxy leases for this session_uuid and any plugin leases for `gen`.
                self.inner.proxy.revoke_session(&sess.session_uuid);
                if let Some(ref app_handle) = self.inner.app_handle {
                    if let Some(hub) = app_handle.try_state::<crate::rexscript::manager::ScriptEngineHub>() {
                        hub.media_proxy().revoke_generation(gen);
                        hub.candidates().revoke_generation_candidates(gen);
                    }
                }

                let actually_loaded = reached_file_loaded || sess.reached_file_loaded;
                let actually_restarted = playback_restarted || sess.playback_restarted;

                // §4.3: Signed CDN URL expiry retry ONCE with same PlaySessionId before giving up.
                if reason == EndReason::Error
                    && fallback.is_none()
                    && !actually_loaded
                    && sess.is_drivemby_http
                    && !sess.retried_signed_url
                {
                    if let (Some(cid), Some(iid)) = (sess.catalog_id.clone(), sess.item_id.clone())
                    {
                        warn!(
                            gen,
                            catalog_id = %cid,
                            item_id = %iid,
                            error = ?error,
                            "Drivemby HTTP stream failed before FileLoaded; refreshing PlaybackInfo once"
                        );
                        let retry_req = StartItemRequest {
                            catalog_id: cid,
                            item_id: iid,
                            media_source_id: sess.media_source_id.clone(),
                            start_ticks: Some(Ticks(sess.start_ticks)),
                            title: sess.title.clone(),
                        };
                        let retry_psid = sess.play_session_id.clone();
                        let coord_retry = self.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Err(err) = coord_retry
                                .start_item_internal(
                                    retry_req,
                                    StartOptions {
                                        reason: LoadReason::Relink,
                                        expected_gen: Some(gen),
                                        line,
                                        reuse_play_session_id: retry_psid,
                                        ..Default::default()
                                    },
                                )
                                .await
                            {
                                warn!(error = %err, "Signed URL retry failed");
                            }
                        });
                        return;
                    }
                }

                // §4.4: NEVER overwrite existing progress with 0 if playback never reached FileLoaded!
                if !actually_loaded {
                    debug!(
                        gen,
                        reason = reason.as_str(),
                        "Skipping progress persistence and Stopped report because session never reached FileLoaded"
                    );
                    if let Some(fallback) = fallback {
                        self.restore_source(gen, fallback);
                    }
                    self.notify_shutdown_ended_waiter().await;
                    return;
                }

                let final_ticks = if actually_restarted {
                    Ticks::from_secs_f64(last_pos).raw()
                } else {
                    sess.start_ticks
                };
                if duration > 0.0 {
                    sess.runtime_ticks = Ticks::from_secs_f64(duration).raw();
                }
                let completed = reason == EndReason::Eof
                    || (sess.runtime_ticks > 0
                        && i128::from(final_ticks) * 10 >= i128::from(sess.runtime_ticks) * 9);
                let ended_at = now_unix_ms();

                // 1. Atomic SQLite write transaction: update `user_media_state`, `playback_events`,
                //    and enqueue `sync_outbox(stopped)` BEFORE emitting `playback://session-ended`!
                let sess_db = sess.clone();
                let reason_str = reason.as_str().to_string();
                let write_res = self
                    .inner
                    .db
                    .write(move |tx| {
                        tx.execute(
                            "UPDATE playback_events
                             SET ended_at = ?1, end_ticks = ?2, runtime_ticks = ?3, end_reason = ?4, completed = ?5
                             WHERE session_uuid = ?6",
                            rusqlite::params![
                                ended_at,
                                final_ticks,
                                sess_db.runtime_ticks,
                                &reason_str,
                                i32::from(completed),
                                &sess_db.session_uuid,
                            ],
                        )
                        .map_err(map_sqlite_err)?;

                        if let (Some(ref cid), Some(ref iid)) =
                            (&sess_db.catalog_id, &sess_db.item_id)
                        {
                            let resume_pos = if completed { 0 } else { final_ticks };
                            tx.execute(
                                "INSERT INTO user_media_state (
                                    catalog_id, item_id, is_favorite, is_watchlisted, played, play_count,
                                    position_ticks, last_played_at, hidden_from_resume, server_synced_at, dirty_mask
                                 ) VALUES (?1, ?2, 0, 0, ?3, ?3, ?4, ?5, 0, NULL, 1)
                                 ON CONFLICT(catalog_id, item_id) DO UPDATE SET
                                    played = CASE WHEN excluded.played = 1 THEN 1 ELSE user_media_state.played END,
                                    play_count = user_media_state.play_count + excluded.played,
                                    position_ticks = excluded.position_ticks,
                                    last_played_at = excluded.last_played_at,
                                    hidden_from_resume = 0,
                                    dirty_mask = user_media_state.dirty_mask | 1",
                                rusqlite::params![
                                    cid,
                                    iid,
                                    i32::from(completed),
                                    resume_pos,
                                    ended_at,
                                ],
                            )
                            .map_err(map_sqlite_err)?;

                            if let Some(ref psid) = sess_db.play_session_id {
                                let payload = OutboxPlaybackPayload {
                                    play_session_id: psid.clone(),
                                    media_source_id: sess_db.media_source_id.clone(),
                                    position_ticks: final_ticks,
                                    is_paused: true,
                                };
                                let payload_json = serde_json::to_string(&payload)
                                    .map_err(|e| AppError::internal(e.to_string()))?;
                                let dedupe_key = format!("stopped:{}", sess_db.session_uuid);
                                enqueue_outbox_in_tx(
                                    tx,
                                    &dedupe_key,
                                    cid,
                                    "stopped",
                                    iid,
                                    &payload_json,
                                )?;
                            }
                        }
                        Ok(())
                    })
                    .await;

                if let Err(err) = write_res {
                    warn!(error = %err, "Failed persisting Ended playback session to SQLite");
                    self.notify_shutdown_ended_waiter().await;
                    return;
                }

                // 2. Emit `playback://session-ended` to `main` ONLY AFTER SQLite commit (§4.4).
                let ended_ev = SessionEndedEvent {
                    catalog_id: sess.catalog_id.clone(),
                    item_id: sess.item_id.clone(),
                    session_uuid: sess.session_uuid.clone(),
                    position_ticks: Ticks(final_ticks),
                    runtime_ticks: (sess.runtime_ticks > 0).then_some(Ticks(sess.runtime_ticks)),
                    completed,
                    reason: reason.as_str().to_string(),
                };
                if let Some(ref app_handle) = self.inner.app_handle {
                    let _ = app_handle.emit_to("main", "playback://session-ended", ended_ev.clone());
                }
                #[cfg(test)]
                if let Some(ref hook) = *self.inner.session_ended_hook.lock().await {
                    let _ = hook.send(ended_ev);
                }

                // 3. Wake outbox worker to send `Stopped` (which will emit `library://user-data-changed`).
                self.inner.sync_worker.wake();
                if let Some(fallback) = fallback {
                    self.restore_source(gen, fallback);
                }
                self.notify_shutdown_ended_waiter().await;
            }
            PlayerLifecycle::ActorExited { .. } => {
                self.inner.sessions_by_gen.lock().await.clear();
                if let Some(ctx) = self.inner.context.lock().await.as_ref() {
                    ctx.cancel.cancel();
                }
                self.inner.proxy.revoke_all();
                self.notify_shutdown_ended_waiter().await;
            }
        }
    }

    async fn handle_periodic_timers(&self) {
        let now = Instant::now();
        let mut seek_flushes = Vec::new();
        let mut pause_pings = Vec::new();

        {
            let mut guard = self.inner.sessions_by_gen.lock().await;
            for sess in guard.values_mut() {
                if !sess.reached_file_loaded {
                    continue;
                }
                if let Some(since) = sess.pending_seek_since {
                    if now.duration_since(since) >= SEEK_DEBOUNCE_INTERVAL {
                        sess.pending_seek_since = None;
                        sess.last_local_persist = now;
                        sess.last_server_progress = now;
                        seek_flushes.push(sess.clone());
                    }
                }
                if sess.paused && now.duration_since(sess.last_pause_ping) >= PAUSE_PING_INTERVAL {
                    sess.last_pause_ping = now;
                    if let (Some(cid), Some(psid)) =
                        (sess.catalog_id.clone(), sess.play_session_id.clone())
                    {
                        pause_pings.push((cid, psid));
                    }
                }
            }
        }

        for sess in seek_flushes {
            self.persist_local_position(&sess).await;
            self.enqueue_server_progress(&sess).await;
        }
        for (cid, psid) in pause_pings {
            if let Ok(Some(dm)) = self.inner.registry.get_or_load_session(&cid).await {
                let _ = dm.report_ping(&psid).await;
            }
        }
    }

    async fn persist_local_position(&self, sess: &ActivePlaybackSession) {
        let (Some(cid), Some(iid)) = (sess.catalog_id.clone(), sess.item_id.clone()) else {
            return;
        };
        let pos_ticks = sess.last_pos_ticks;
        let now = now_unix_ms();
        let _ = self
            .inner
            .db
            .write(move |tx| {
                tx.execute(
                    "INSERT INTO user_media_state (
                        catalog_id, item_id, is_favorite, is_watchlisted, played, play_count,
                        position_ticks, last_played_at, hidden_from_resume, server_synced_at, dirty_mask
                     ) VALUES (?1, ?2, 0, 0, 0, 0, ?3, ?4, 0, NULL, 1)
                     ON CONFLICT(catalog_id, item_id) DO UPDATE SET
                        position_ticks = excluded.position_ticks,
                        last_played_at = excluded.last_played_at,
                        dirty_mask = user_media_state.dirty_mask | 1",
                    rusqlite::params![cid, iid, pos_ticks, now],
                )
                .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await;
    }

    async fn enqueue_server_progress(&self, sess: &ActivePlaybackSession) {
        let (Some(cid), Some(iid), Some(psid)) = (
            sess.catalog_id.clone(),
            sess.item_id.clone(),
            sess.play_session_id.clone(),
        ) else {
            return;
        };
        let _ = self
            .inner
            .sync_worker
            .enqueue_progress(
                cid,
                iid,
                sess.session_uuid.clone(),
                OutboxPlaybackPayload {
                    play_session_id: psid,
                    media_source_id: sess.media_source_id.clone(),
                    position_ticks: sess.last_pos_ticks,
                    is_paused: sess.paused,
                },
            )
            .await;
    }

    async fn notify_shutdown_ended_waiter(&self) {
        if let Some(tx) = self.inner.shutdown_ended_waiter.lock().await.take() {
            let _ = tx.send(());
        }
    }
}

/// Validate `playback_open_local` target paths (H2):
/// - Release builds (`allow_debug_http == false`): strictly local Windows disk paths (`Prefix::Disk` / `Prefix::VerbatimDisk`),
///   rejecting remote UNC shares (`\\server\share`) and HTTP(S) URLs.
/// - Debug builds (`allow_debug_http == true`): additionally allows non-loopback HTTP(S) test URLs.
pub fn validate_open_local_target(raw: &str, allow_debug_http: bool) -> AppResult<String> {
    use std::path::{Component, Path, Prefix};

    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::invalid_arg("Media path cannot be empty"));
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        if !allow_debug_http {
            return Err(AppError::non_retryable(
                "playback.localPathOnly",
                "Only local disk file paths are permitted in release builds",
            ));
        }
        let validated = validate_media_target(trimmed, &MediaOrigin::UserProvided)
            .map_err(AppError::invalid_arg)?;
        return Ok(validated.as_str().to_string());
    }

    let mut comps = Path::new(trimmed).components();
    let Some(Component::Prefix(prefix_comp)) = comps.next() else {
        return Err(AppError::non_retryable(
            "playback.localPathOnly",
            "Only absolute local disk paths (e.g. C:\\...) are permitted",
        ));
    };
    if !matches!(
        prefix_comp.kind(),
        Prefix::Disk(_) | Prefix::VerbatimDisk(_)
    ) {
        return Err(AppError::non_retryable(
            "playback.localPathOnly",
            "Remote UNC and device namespace paths are disallowed in playback_open_local",
        ));
    }
    if !matches!(comps.next(), Some(Component::RootDir)) {
        return Err(AppError::invalid_arg(
            "Drive-relative paths are disallowed",
        ));
    }

    let validated = validate_media_target(trimmed, &MediaOrigin::UserProvided)
        .map_err(AppError::invalid_arg)?;
    Ok(validated.as_str().to_string())
}

// ---------------------------------------------------------------------------
// Tauri Commands (B1)
// ---------------------------------------------------------------------------

/// Start playback of a Drivemby library item (fetches `PlaybackInfo`, selects source,
/// authorizes SMB + sibling subtitles, mints loopback proxy leases, and loads into mpv).
#[tauri::command]
pub async fn playback_start_item(
    window: WebviewWindow,
    coordinator: State<'_, PlaybackCoordinator>,
    request: StartItemRequest,
) -> AppResult<StartPlaybackResponse> {
    require_window_label(&window, &["main", "settings"], "playback_start_item")?;
    coordinator.start_item(request).await
}

/// Open a user-selected local disk file (debug builds also allow test HTTP(S) URLs) (H2).
#[tauri::command]
pub async fn playback_open_local(
    window: WebviewWindow,
    coordinator: State<'_, PlaybackCoordinator>,
    request: OpenLocalRequest,
) -> AppResult<StartPlaybackResponse> {
    require_window_label(&window, &["main", "settings"], "playback_open_local")?;
    coordinator.open_local(request).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::Infallible;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use http_body_util::{BodyExt, Full};
    use hyper::body::Incoming;
    use hyper::server::conn::http1;
    use hyper::service::service_fn;
    use hyper_util::rt::TokioIo;
    use tokio::net::TcpListener;
    use zeroize::Zeroizing;

    use crate::storage::db::CatalogRow;
    use crate::storage::secrets::SecretKind;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            static CTR: AtomicUsize = AtomicUsize::new(0);
            let p = std::env::temp_dir().join(format!(
                "rex-coord-test-{}-{}",
                std::process::id(),
                CTR.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    async fn start_mock_http<F, Fut>(handler: F) -> (u16, tokio::task::JoinHandle<()>)
    where
        F: Fn(http::Request<Incoming>) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = http::Response<Full<bytes::Bytes>>> + Send + 'static,
    {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handler = Arc::new(handler);
        let task = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let h = handler.clone();
                tokio::spawn(async move {
                    let io = TokioIo::new(stream);
                    let svc = service_fn(move |req| {
                        let h = h.clone();
                        async move { Ok::<_, Infallible>(h(req).await) }
                    });
                    let _ = http1::Builder::new().serve_connection(io, svc).await;
                });
            }
        });
        (port, task)
    }

    fn build_test_coordinator(
        db: Db,
        secrets: SecretStore,
        registry: DrivembyRegistry,
        sync_worker: SyncOutboxWorker,
    ) -> (PlaybackCoordinator, mpsc::UnboundedReceiver<SessionEndedEvent>) {
        let (ended_tx, ended_rx) = mpsc::unbounded_channel();
        let coord = PlaybackCoordinator {
            inner: Arc::new(CoordinatorInner {
                db,
                secrets,
                registry,
                smb_sessions: SmbSessionManager::new(),
                proxy: LoopbackProxy::new(),
                sync_worker,
                app_handle: None,
                sessions_by_gen: Mutex::new(HashMap::new()),
                context: Mutex::new(None),
                shutdown_ended_waiter: Mutex::new(None),
                session_ended_hook: Mutex::new(Some(ended_tx)),
            }),
        };
        (coord, ended_rx)
    }

    #[allow(clippy::too_many_arguments)]
    async fn register_session(
        coord: &PlaybackCoordinator,
        gen: u64,
        catalog_id: &str,
        item_id: &str,
        session_uuid: &str,
        play_session_id: &str,
        start_ticks: i64,
        runtime_ticks: i64,
    ) {
        let now = Instant::now();
        coord.inner.sessions_by_gen.lock().await.insert(
            gen,
            ActivePlaybackSession {
                session_uuid: session_uuid.to_string(),
                catalog_id: Some(catalog_id.to_string()),
                item_id: Some(item_id.to_string()),
                media_source_id: Some(format!("ms-{item_id}")),
                play_session_id: Some(play_session_id.to_string()),
                title: Some(format!("Title {item_id}")),
                is_drivemby_http: false,
                retried_signed_url: false,
                started_at: now_unix_ms(),
                start_ticks,
                last_pos_ticks: start_ticks,
                runtime_ticks,
                reached_file_loaded: false,
                playback_restarted: false,
                paused: false,
                last_server_progress: now,
                last_local_persist: now,
                last_pause_ping: now,
                pending_seek_since: None,
            },
        );
    }

    async fn seed_test_catalog(db: &Db, secrets: &SecretStore, port: u16) -> (String, String) {
        let cat_id = Uuid::new_v4().to_string();
        let tok_ref = secrets
            .put(
                SecretKind::DrivembyToken,
                &cat_id,
                Zeroizing::new("coord-token".into()),
                "coord test",
            )
            .await
            .unwrap();
        let base = format!("http://127.0.0.1:{port}/emby");
        let now = now_unix_ms();
        db.insert_catalog(CatalogRow {
            id: cat_id.clone(),
            kind: "drivemby".into(),
            name: "CoordTest".into(),
            server_url: base.clone(),
            latest_server_url: base,
            backup_urls: Vec::new(),
            allow_http: true,
            user_name: "u@test.com".into(),
            user_id: "u1".into(),
            server_id: "srv-1".into(),
            device_id: "dev-1".into(),
            password_ref: None,
            token_ref: Some(tok_ref.clone()),
            auth_state: "ok".into(),
            prefer_original_strm: false,
            rev: 1,
            created_at: now,
            modified_at: now,
            deleted_at: None,
        })
        .await
        .unwrap();
        (cat_id, tok_ref)
    }

    #[tokio::test]
    async fn resume_refreshes_synced_progress_and_preserves_offline_progress() {
        let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
        let server_requests = requests.clone();
        let (port, srv) = start_mock_http(move |req| {
            let requests = server_requests.clone();
            async move {
                let path = req.uri().path().to_owned();
                requests.lock().unwrap().push(path.clone());
                let (item_id, played, ticks) = match path.as_str() {
                    "/emby/Users/u1/Items/updated" => ("updated", false, 900_000_000),
                    "/emby/Users/u1/Items/completed" => ("completed", true, 0),
                    "/emby/Users/u1/Items/rewatch" => ("rewatch", true, 700_000_000),
                    _ => {
                        return http::Response::builder()
                            .status(404)
                            .body(Full::new(bytes::Bytes::new()))
                            .unwrap();
                    }
                };
                let body = serde_json::json!({
                    "Id": item_id,
                    "Type": "Movie",
                    "RunTimeTicks": 1_000_000_000,
                    "UserData": { "Played": played, "PlaybackPositionTicks": ticks }
                });
                http::Response::builder()
                    .header("content-type", "application/json")
                    .body(Full::new(bytes::Bytes::from(body.to_string())))
                    .unwrap()
            }
        })
        .await;

        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let test_prefix = format!("RexWindowsTest-{}/v1/", Uuid::new_v4().simple());
        let secrets = crate::storage::secrets::test_store(db.clone(), test_prefix);
        let (cat_id, tok_ref) = seed_test_catalog(&db, &secrets, port).await;
        let seed_cat = cat_id.clone();
        db.write(move |tx| {
            tx.execute(
                "INSERT INTO user_media_state (catalog_id, item_id, position_ticks, dirty_mask)
                 VALUES (?1, 'updated', 300000000, 0), (?1, 'completed', 300000000, 0),
                        (?1, 'rewatch', 300000000, 0), (?1, 'offline', 300000000, 0),
                        (?1, 'dirty', 500000000, 1)",
                [&seed_cat],
            )
            .map_err(map_sqlite_err)?;
            Ok(())
        })
        .await
        .unwrap();

        let registry = DrivembyRegistry::new(db.clone(), secrets.clone(), None).unwrap();
        let session = registry.require_session(&cat_id).await.unwrap();
        let sync_worker = SyncOutboxWorker::new(db.clone(), registry.clone(), None);
        let (coord, _) = build_test_coordinator(db.clone(), secrets.clone(), registry, sync_worker);
        let request = |item_id: &str| StartItemRequest {
            catalog_id: cat_id.clone(),
            item_id: item_id.into(),
            media_source_id: None,
            start_ticks: None,
            title: None,
        };
        for (item_id, expected) in [
            ("updated", 900_000_000),
            ("completed", 0),
            ("rewatch", 700_000_000),
            ("offline", 300_000_000),
            ("dirty", 500_000_000),
        ] {
            assert_eq!(
                coord
                    .resolve_resume_ticks(&request(item_id), &session)
                    .await,
                expected,
                "{item_id}"
            );
        }
        db.set_setting_raw("player.alwaysPlayFromStart".into(), "true".into(), None)
            .await
            .unwrap();
        assert_eq!(
            coord
                .resolve_resume_ticks(&request("updated"), &session)
                .await,
            0
        );
        assert_eq!(
            *requests.lock().unwrap(),
            [
                "/emby/Users/u1/Items/updated",
                "/emby/Users/u1/Items/completed",
                "/emby/Users/u1/Items/rewatch",
                "/emby/Users/u1/Items/offline"
            ]
        );

        let _ = secrets.delete(&tok_ref).await;
        srv.abort();
        db.close().await;
    }

    #[tokio::test]
    async fn episode_switch_enqueues_old_stopped_strictly_before_new_playing_and_persists_before_event() {
        let server_calls = Arc::new(std::sync::Mutex::new(Vec::<(String, serde_json::Value)>::new()));
        let calls_srv = server_calls.clone();

        let (port, srv) = start_mock_http(move |req| {
            let calls = calls_srv.clone();
            async move {
                let path = req.uri().path().to_string();
                let body = req
                    .into_body()
                    .collect()
                    .await
                    .map(|c| c.to_bytes())
                    .unwrap_or_default();
                let json: serde_json::Value =
                    serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
                calls.lock().unwrap().push((path, json));
                http::Response::builder()
                    .status(204)
                    .body(Full::new(bytes::Bytes::new()))
                    .unwrap()
            }
        })
        .await;

        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let test_prefix = format!("RexWindowsTest-{}/v1/", Uuid::new_v4().simple());
        let secrets = crate::storage::secrets::test_store(db.clone(), test_prefix);
        let (cat_id, tok_ref) = seed_test_catalog(&db, &secrets, port).await;

        let registry = DrivembyRegistry::new(db.clone(), secrets.clone(), None).unwrap();
        let sync_worker = SyncOutboxWorker::new(db.clone(), registry.clone(), None);
        let (coord, mut ended_rx) =
            build_test_coordinator(db.clone(), secrets.clone(), registry, sync_worker.clone());

        // Gen 1 (Episode 1) starts and reaches FileLoaded + PlaybackRestarted
        register_session(&coord, 1, &cat_id, "ep-1", "sess-1", "ps-1", 0, 1_000_000_000).await;
        coord
            .handle_lifecycle_event(PlayerLifecycle::FileLoaded {
                gen: 1,
                duration: 100.0,
            })
            .await;
        coord
            .handle_lifecycle_event(PlayerLifecycle::Progress {
                gen: 1,
                pos: 42.0,
                paused: false,
                playback_restarted: true,
            })
            .await;

        // Episode switch to Gen 2 (Episode 2):
        // Actor emits Ended(gen=1, Replaced) BEFORE Started/FileLoaded(gen=2).
        register_session(&coord, 2, &cat_id, "ep-2", "sess-2", "ps-2", 0, 1_000_000_000).await;
        coord
            .handle_lifecycle_event(PlayerLifecycle::Ended {
                gen: 1,
                reason: EndReason::Replaced,
                last_pos: 42.5,
                duration: 100.0,
                reached_file_loaded: true,
                playback_restarted: true,
                error: None,
            })
            .await;

        // Immediately upon receiving `playback://session-ended`, SQLite must ALREADY be committed!
        let ended_ev = ended_rx.try_recv().expect("session-ended must be emitted");
        assert_eq!(ended_ev.catalog_id.as_deref(), Some(cat_id.as_str()));
        assert_eq!(ended_ev.item_id.as_deref(), Some("ep-1"));
        assert_eq!(ended_ev.position_ticks, Ticks(425_000_000));
        assert_eq!(ended_ev.runtime_ticks, Some(Ticks(1_000_000_000)));
        assert!(!ended_ev.completed);
        let persisted = db
            .get_user_media_state(&cat_id, "ep-1")
            .await
            .unwrap()
            .expect("user_media_state must be committed before session-ended event");
        assert_eq!(persisted.position_ticks, 425_000_000);

        // Now Gen 2 reaches FileLoaded -> enqueues Playing(ep-2) AFTER Stopped(ep-1).
        coord
            .handle_lifecycle_event(PlayerLifecycle::FileLoaded {
                gen: 2,
                duration: 100.0,
            })
            .await;

        let outbox_order: Vec<(String, String)> = db
            .read(|conn| {
                let mut stmt = conn
                    .prepare("SELECT kind, item_id FROM sync_outbox ORDER BY rowid")
                    .map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                    .map_err(map_sqlite_err)?;
                let mut out = Vec::new();
                for r in rows {
                    out.push(r.map_err(map_sqlite_err)?);
                }
                Ok(out)
            })
            .await
            .unwrap();
        assert_eq!(
            outbox_order,
            vec![
                ("playing".to_string(), "ep-1".to_string()),
                ("stopped".to_string(), "ep-1".to_string()),
                ("playing".to_string(), "ep-2".to_string()),
            ],
            "Old generation Stopped MUST be enqueued strictly before new generation Playing"
        );

        // Drain via SyncOutboxWorker and verify HTTP delivery order matches strictly.
        let delivered = sync_worker.process_due(false).await.unwrap();
        assert_eq!(delivered, 3);
        let calls = server_calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[0].0, "/emby/Sessions/Playing");
        assert_eq!(calls[0].1["ItemId"], "ep-1");
        assert_eq!(calls[1].0, "/emby/Sessions/Playing/Stopped");
        assert_eq!(calls[1].1["ItemId"], "ep-1");
        assert_eq!(calls[1].1["PositionTicks"], 425_000_000);
        assert_eq!(calls[2].0, "/emby/Sessions/Playing");
        assert_eq!(calls[2].1["ItemId"], "ep-2");

        let _ = secrets.delete(&tok_ref).await;
        srv.abort();
        db.close().await;
    }

    #[tokio::test]
    async fn failure_before_file_loaded_never_overwrites_existing_progress_with_zero() {
        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let test_prefix = format!("RexWindowsTest-{}/v1/", Uuid::new_v4().simple());
        let secrets = crate::storage::secrets::test_store(db.clone(), test_prefix);
        let (cat_id, tok_ref) = seed_test_catalog(&db, &secrets, 1).await;

        // Pre-seed an existing resume position of 123 seconds (1_230_000_000 ticks).
        let cid_seed = cat_id.clone();
        db.write(move |tx| {
            tx.execute(
                "INSERT INTO user_media_state (
                    catalog_id, item_id, is_favorite, is_watchlisted, played, play_count,
                    position_ticks, last_played_at, hidden_from_resume, server_synced_at, dirty_mask
                 ) VALUES (?1, 'movie-1', 0, 0, 0, 0, 1230000000, 1000, 0, 1000, 0)",
                [&cid_seed],
            )
            .map_err(map_sqlite_err)?;
            Ok(())
        })
        .await
        .unwrap();

        let registry = DrivembyRegistry::new(db.clone(), secrets.clone(), None).unwrap();
        let sync_worker = SyncOutboxWorker::new(db.clone(), registry.clone(), None);
        let (coord, mut ended_rx) =
            build_test_coordinator(db.clone(), secrets.clone(), registry, sync_worker);

        // Case A: Session fails BEFORE reaching FileLoaded with last_pos = 0.0
        register_session(
            &coord,
            1,
            &cat_id,
            "movie-1",
            "sess-fail",
            "ps-fail",
            1_230_000_000,
            7_200_000_000,
        )
        .await;
        coord
            .handle_lifecycle_event(PlayerLifecycle::Ended {
                gen: 1,
                reason: EndReason::Error,
                last_pos: 0.0,
                duration: 0.0,
                reached_file_loaded: false,
                playback_restarted: false,
                error: Some("network failure".into()),
            })
            .await;

        let state_after_fail = db.get_user_media_state(&cat_id, "movie-1").await.unwrap().unwrap();
        assert_eq!(
            state_after_fail.position_ticks, 1_230_000_000,
            "Failure before FileLoaded must NEVER overwrite existing progress with 0"
        );
        assert!(
            !db.has_pending_outbox_for_item(&cat_id, "movie-1").await.unwrap(),
            "Failure before FileLoaded must NOT enqueue a Stopped report"
        );
        assert!(
            ended_rx.try_recv().is_err(),
            "Failure before FileLoaded must NOT emit session-ended"
        );

        // Case B: Reached FileLoaded, stopped BEFORE PlaybackRestarted with last_pos = 0.0 ->
        // must preserve `start_ticks` (1_230_000_000), NOT overwrite with 0!
        register_session(
            &coord,
            2,
            &cat_id,
            "movie-1",
            "sess-early-stop",
            "ps-early-stop",
            1_230_000_000,
            7_200_000_000,
        )
        .await;
        coord
            .handle_lifecycle_event(PlayerLifecycle::FileLoaded {
                gen: 2,
                duration: 720.0,
            })
            .await;
        coord
            .handle_lifecycle_event(PlayerLifecycle::Ended {
                gen: 2,
                reason: EndReason::Stop,
                last_pos: 0.0,
                duration: 720.0,
                reached_file_loaded: true,
                playback_restarted: false,
                error: None,
            })
            .await;

        let ended_ev = ended_rx.try_recv().expect("session-ended must fire after FileLoaded");
        assert_eq!(
            ended_ev.position_ticks,
            Ticks(1_230_000_000),
            "Stopping before playback_restarted must preserve start_ticks instead of 0"
        );
        let state_after_early_stop = db.get_user_media_state(&cat_id, "movie-1").await.unwrap().unwrap();
        assert_eq!(state_after_early_stop.position_ticks, 1_230_000_000);

        let _ = secrets.delete(&tok_ref).await;
        db.close().await;
    }

    #[test]
    fn open_local_target_enforces_local_disk_only_in_release_and_allows_remote_http_in_debug() {
        // Local disk paths accepted in both release & debug
        assert!(validate_open_local_target(r"C:\Videos\movie.mkv", false).is_ok());
        assert!(validate_open_local_target(r"\\?\D:\Media\clip.mp4", false).is_ok());
        assert!(validate_open_local_target(r"C:\Videos\movie.mkv", true).is_ok());

        // Remote UNC paths rejected in BOTH release & debug
        assert_eq!(
            validate_open_local_target(r"\\attacker\share\evil.mkv", false)
                .unwrap_err()
                .code,
            "playback.localPathOnly"
        );
        assert_eq!(
            validate_open_local_target(r"\\attacker\share\evil.mkv", true)
                .unwrap_err()
                .code,
            "playback.localPathOnly"
        );
        assert!(validate_open_local_target(r"\\?\UNC\nas\share\a.mkv", false).is_err());
        assert!(validate_open_local_target(r"\\?\UNC\nas\share\a.mkv", true).is_err());

        // HTTP(S) URLs rejected in release, allowed (non-loopback) in debug
        assert_eq!(
            validate_open_local_target("https://example.com/sample.mp4", false)
                .unwrap_err()
                .code,
            "playback.localPathOnly"
        );
        assert!(validate_open_local_target("https://example.com/sample.mp4", true).is_ok());
        // Loopback HTTP still rejected even in debug
        assert!(validate_open_local_target("http://127.0.0.1:8080/x.mp4", true).is_err());
        assert!(validate_open_local_target("http://[::ffff:127.0.0.1]:8080/x.mp4", true).is_err());
        // Verbatim traversal rejected
        assert!(validate_open_local_target(r"\\?\C:\Videos\..\secret.mkv", false).is_err());
    }

    #[tokio::test]
    async fn actor_exited_clears_remaining_sessions_by_gen() {
        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let test_prefix = format!("RexWindowsTest-CoordExit-{}/v1/", Uuid::new_v4().simple());
        let secrets = crate::storage::secrets::test_store(db.clone(), test_prefix);
        let registry = DrivembyRegistry::new(db.clone(), secrets.clone(), None).unwrap();
        let sync_worker = SyncOutboxWorker::new(db.clone(), registry.clone(), None);
        let (coord, _ended_rx) = build_test_coordinator(db.clone(), secrets, registry, sync_worker);

        register_session(&coord, 7, "cat-1", "item-1", "sess-7", "ps-7", 0, 1000).await;
        assert!(!coord.inner.sessions_by_gen.lock().await.is_empty());

        coord
            .handle_lifecycle_event(PlayerLifecycle::ActorExited { last_gen: 7 })
            .await;
        assert!(
            coord.inner.sessions_by_gen.lock().await.is_empty(),
            "ActorExited must clear sessions_by_gen so shutdown does not stall waiting on dead sessions"
        );

        db.close().await;
    }

    #[tokio::test]
    async fn revoke_active_proxy_leases_never_deadlocks_while_sessions_by_gen_is_held() {
        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let test_prefix = format!("RexWindowsTest-RevokeBound-{}/v1/", Uuid::new_v4().simple());
        let secrets = crate::storage::secrets::test_store(db.clone(), test_prefix);
        let registry = DrivembyRegistry::new(db.clone(), secrets.clone(), None).unwrap();
        let sync_worker = SyncOutboxWorker::new(db.clone(), registry.clone(), None);
        let (coord, _ended_rx) = build_test_coordinator(db.clone(), secrets, registry, sync_worker);

        let f1 = dir.0.join("bound.mp4");
        let f2 = dir.0.join("inflight.mp4");
        std::fs::write(&f1, b"bound-video-bytes").unwrap();
        std::fs::write(&f2, b"inflight-video-bytes").unwrap();

        let (_bound_tok, bound_url) = coord
            .inner
            .proxy
            .create_lease(
                crate::sources::smb::AuthorizedFile::for_test_local_file(f1, "video/mp4"),
                "sess-bound".to_string(),
            )
            .await
            .unwrap();
        coord.inner.proxy.bind_generation("sess-bound", 42);

        let (_inflight_tok, inflight_url) = coord
            .inner
            .proxy
            .create_lease(
                crate::sources::smb::AuthorizedFile::for_test_local_file(f2, "video/mp4"),
                "sess-inflight".to_string(),
            )
            .await
            .unwrap();

        // Hold `sessions_by_gen` to simulate concurrent `start_item_internal` / `open_local`,
        // then call `revoke_active_proxy_leases()` (as `hide_and_stop` does while holding `init_lock`).
        let _sessions_guard = coord.inner.sessions_by_gen.lock().await;
        let revoked = coord.revoke_active_proxy_leases();
        drop(_sessions_guard);

        assert_eq!(revoked, 1, "Only generation-bound lease should be revoked");

        let client = reqwest::Client::new();
        let r_bound = client.get(&bound_url).send().await.unwrap();
        assert_eq!(r_bound.status(), reqwest::StatusCode::NOT_FOUND);
        let r_inflight = client.get(&inflight_url).send().await.unwrap();
        assert_eq!(r_inflight.status(), reqwest::StatusCode::OK);

        coord.inner.proxy.shutdown();
        db.close().await;
    }

    #[tokio::test]
    async fn timeline_changed_persists_late_duration_before_session_ends() {
        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let test_prefix = format!("RexWindowsTest-TimelineDur-{}/v1/", Uuid::new_v4().simple());
        let secrets = crate::storage::secrets::test_store(db.clone(), test_prefix);
        let (cat_id, tok_ref) = seed_test_catalog(&db, &secrets, 9).await;
        let registry = DrivembyRegistry::new(db.clone(), secrets.clone(), None).unwrap();
        let sync_worker = SyncOutboxWorker::new(db.clone(), registry.clone(), None);
        let (coord, mut ended_rx) =
            build_test_coordinator(db.clone(), secrets.clone(), registry, sync_worker);

        register_session(&coord, 1, &cat_id, "ep-late", "sess-late", "ps-late", 0, 0).await;
        coord
            .handle_lifecycle_event(PlayerLifecycle::FileLoaded {
                gen: 1,
                duration: 0.0,
            })
            .await;
        assert!(db
            .get_known_runtime_ticks_map(&cat_id, &["ep-late".to_string()])
            .await
            .unwrap()
            .is_empty());

        coord
            .handle_lifecycle_event(PlayerLifecycle::TimelineChanged {
                gen: 1,
                duration_became_known: true,
                duration: 2700.0,
            })
            .await;

        let known = db
            .get_known_runtime_ticks_map(&cat_id, &["ep-late".to_string()])
            .await
            .unwrap();
        assert_eq!(known.get("ep-late"), Some(&27_000_000_000));

        coord
            .handle_lifecycle_event(PlayerLifecycle::Ended {
                gen: 1,
                reason: EndReason::Stop,
                last_pos: 300.0,
                duration: 0.0,
                reached_file_loaded: true,
                playback_restarted: true,
                error: None,
            })
            .await;

        let ended_ev = ended_rx.try_recv().expect("session-ended must be emitted");
        assert_eq!(ended_ev.runtime_ticks, Some(Ticks(27_000_000_000)));
        assert!(!ended_ev.completed);

        let _ = secrets.delete(&tok_ref).await;
        coord.inner.proxy.shutdown();
        db.close().await;
    }
}
