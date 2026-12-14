//! Player engine coordinator: `libmpv-2.dll` FFI + single-owner `mpv-actor` + Win32 Plan A host/overlay.
//!
//! All Tauri commands exposed by this module are `async fn` so the tao UI main thread
//! never blocks waiting on `libmpv` or IPC round-trips.

pub mod actor;
pub mod coordinator;
pub mod ffi;
pub mod local_media;
pub mod tuning;
pub mod win32_host;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use tokio::sync::oneshot;
use tracing::{error, info, warn};

use crate::error::{require_window_label, AppError, AppResult};
use actor::{ActorCommand, MediaOrigin, MpvActorHandle, PlayerLifecycle, SpawnError};
use win32_host::Win32PlayerWindows;

/// Lifecycle state of the media player session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlayerPhase {
    Idle,
    Loading,
    Buffering,
    Playing,
    Paused,
    Ended,
    Error,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AspectMode {
    #[default]
    Fit,
    Fill,
    Stretch,
    Original,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HdrMode {
    #[default]
    Auto,
    ForceHdr,
    SdrTonemap,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoEnhancement {
    #[default]
    Off,
    Cas,
    Anime4kFast,
    Anime4kHq,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LoadReason {
    #[default]
    Initial,
    EpisodeSwitch,
    SourceSwitch,
    Relink,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerCapabilities {
    pub supports_gpu_shaders: bool,
    pub supports_hdr_hint: bool,
    pub hdr_output_active: bool,
    pub supports_inverse_tone_mapping: bool,
    pub supports_secondary_sub: bool,
    pub audio_exclusive_active: bool,
    pub current_ao: Option<String>,
    pub available_enhancements: Vec<VideoEnhancement>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleConflictInfo {
    pub kind: String,
    pub primary_track_id: i64,
    pub secondary_track_id: i64,
    pub primary_codec: Option<String>,
    pub secondary_codec: Option<String>,
}

/// Technical media specification displayed in the Startup Spec HUD & info drawer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSpec {
    pub resolution_label: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub dynamic_range: Option<String>,
    pub dolby_vision_profile: Option<String>,
    pub video_codec: Option<String>,
    pub bit_depth: Option<u8>,
    pub fps: Option<f64>,
    pub bitrate_kbps: Option<u32>,
    pub audio_codec: Option<String>,
    pub audio_channels: Option<String>,
    pub is_atmos: bool,
    pub hwdec: Option<String>,
    pub container: Option<String>,
    pub pixel_format: Option<String>,
    pub color_primaries: Option<String>,
    pub color_transfer: Option<String>,
    pub target_transfer: Option<String>,
    pub hdr_output_active: bool,
    pub tone_mapping_active: Option<String>,
    pub audio_sample_rate: Option<u32>,
    pub audio_channel_layout: Option<String>,
    pub audio_bitrate_kbps: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeekableRange {
    pub start: f64,
    pub end: f64,
}

pub use rex_core::skip::{ChapterInfo, SegmentInfo};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackInfo {
    pub id: i64,
    pub kind: String,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub codec: Option<String>,
    pub channels: Option<String>,
    pub is_default: bool,
    pub is_external: bool,
    pub is_forced: bool,
    pub is_image: bool,
    pub sample_rate: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectedTracks {
    pub video_id: Option<i64>,
    pub audio_id: Option<i64>,
    pub primary_subtitle_id: Option<i64>,
    pub secondary_subtitle_id: Option<i64>,
}

/// Unified player state snapshot shared between Rust and the transparent Player WebView.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerSnapshot {
    pub generation: u64,
    pub media_id: Option<String>,
    pub title: Option<String>,
    pub source_url: Option<String>,
    pub phase: PlayerPhase,
    pub position: f64,
    pub duration: f64,
    pub cache_duration: f64,
    pub paused: bool,
    pub volume: u8,
    pub muted: bool,
    pub fullscreen: bool,
    pub paused_for_cache: bool,
    pub vo_configured: bool,
    pub hud_shown: bool,
    pub current_vo: Option<String>,
    pub hwdec_current: Option<String>,
    pub seekable_ranges: Vec<SeekableRange>,
    pub chapters: Vec<ChapterInfo>,
    pub segments: Vec<SegmentInfo>,
    pub tracks: Vec<TrackInfo>,
    pub selected_tracks: SelectedTracks,
    pub rate: f64,
    pub media_spec: Option<MediaSpec>,
    pub error: Option<String>,
    pub load_reason: LoadReason,
    pub suppress_startup_feedback: bool,
    pub audio_delay_sec: f64,
    pub sub_delay_sec: f64,
    pub aspect_mode: AspectMode,
    pub hdr_mode: HdrMode,
    pub sdr_to_hdr: bool,
    pub tone_mapping: String,
    pub video_enhancement: VideoEnhancement,
    pub active_video_enhancement: VideoEnhancement,
    #[serde(default)]
    pub rejected_video_enhancement: Option<VideoEnhancement>,
    pub cache_speed_kbps: Option<u32>,
    pub demuxer_cache_bytes: Option<crate::error::Bytes>,
    pub capabilities: PlayerCapabilities,
    pub subtitle_conflict: Option<SubtitleConflictInfo>,
}

impl Default for PlayerSnapshot {
    fn default() -> Self {
        Self {
            generation: 0,
            media_id: None,
            title: None,
            source_url: None,
            phase: PlayerPhase::Idle,
            position: 0.0,
            duration: 0.0,
            cache_duration: 0.0,
            paused: true,
            volume: 80,
            muted: false,
            fullscreen: false,
            paused_for_cache: false,
            vo_configured: false,
            hud_shown: false,
            current_vo: None,
            hwdec_current: None,
            seekable_ranges: Vec::new(),
            chapters: Vec::new(),
            segments: Vec::new(),
            tracks: Vec::new(),
            selected_tracks: SelectedTracks::default(),
            rate: 1.0,
            media_spec: None,
            error: None,
            load_reason: LoadReason::Initial,
            suppress_startup_feedback: false,
            audio_delay_sec: 0.0,
            sub_delay_sec: 0.0,
            aspect_mode: AspectMode::Fit,
            hdr_mode: HdrMode::Auto,
            sdr_to_hdr: false,
            tone_mapping: "auto".into(),
            video_enhancement: VideoEnhancement::Off,
            active_video_enhancement: VideoEnhancement::Off,
            rejected_video_enhancement: None,
            cache_speed_kbps: None,
            demuxer_cache_bytes: None,
            capabilities: PlayerCapabilities::default(),
            subtitle_conflict: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleAttachment {
    pub track_id: i64,
    pub snapshot: PlayerSnapshot,
}

/// Host window state pushed to the overlay frontend.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowStatePayload {
    pub fullscreen: bool,
    pub fullscreen_phase: Option<String>,
    pub minimized: bool,
    pub topmost: bool,
    pub dpi: u32,
    pub live_resizing: bool,
}

impl Default for WindowStatePayload {
    fn default() -> Self {
        Self {
            fullscreen: false,
            fullscreen_phase: None,
            minimized: false,
            topmost: false,
            dpi: 96,
            live_resizing: false,
        }
    }
}

/// High-frequency and low-frequency events pushed over `tauri::ipc::Channel<PlayerEvent>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PlayerEvent {
    #[serde(rename_all = "camelCase")]
    Tick {
        gen: u64,
        seq: u64,
        position: f64,
        duration: f64,
        paused: bool,
        paused_for_cache: bool,
        cache_duration: f64,
        cache_speed_kbps: Option<u32>,
    },
    #[serde(rename_all = "camelCase")]
    Snapshot {
        gen: u64,
        seq: u64,
        snapshot: Box<PlayerSnapshot>,
    },
    #[serde(rename_all = "camelCase")]
    WindowState {
        fullscreen: bool,
        fullscreen_phase: Option<String>,
        minimized: bool,
        topmost: bool,
        dpi: u32,
        live_resizing: bool,
    },
}

/// Channel for the current player overlay. Replaced on each WebView attachment.
pub struct EventBroadcaster {
    subscriber: Mutex<Option<Channel<PlayerEvent>>>,
    seq: AtomicU64,
}

impl Default for EventBroadcaster {
    fn default() -> Self {
        Self {
            subscriber: Mutex::new(None),
            seq: AtomicU64::new(0),
        }
    }
}

impl EventBroadcaster {
    pub fn next_seq(&self) -> u64 {
        self.seq.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn subscribe(
        &self,
        channel: Channel<PlayerEvent>,
        initial_snapshot: PlayerSnapshot,
        initial_window_state: WindowStatePayload,
    ) {
        let seq = self.next_seq();
        let snap_ev = PlayerEvent::Snapshot {
            gen: initial_snapshot.generation,
            seq,
            snapshot: Box::new(initial_snapshot),
        };
        let win_ev = PlayerEvent::WindowState {
            fullscreen: initial_window_state.fullscreen,
            fullscreen_phase: initial_window_state.fullscreen_phase,
            minimized: initial_window_state.minimized,
            topmost: initial_window_state.topmost,
            dpi: initial_window_state.dpi,
            live_resizing: initial_window_state.live_resizing,
        };

        if let Ok(mut subscriber) = self.subscriber.lock() {
            if channel.send(snap_ev).is_ok() && channel.send(win_ev).is_ok() {
                *subscriber = Some(channel);
            }
        }
    }

    pub fn broadcast(&self, event: PlayerEvent) {
        if let Ok(mut subscriber) = self.subscriber.lock() {
            if let Some(channel) = subscriber.as_ref() {
                if channel.send(event).is_err() {
                    warn!("Pruning disconnected player Channel subscriber");
                    *subscriber = None;
                }
            }
        }
    }
}

struct ActiveRuntime {
    windows: Arc<Win32PlayerWindows>,
    actor: MpvActorHandle,
}

/// Tauri-managed player coordinator (`Uninit -> Creating -> Ready -> Closing`).
pub struct PlayerState {
    broadcaster: Arc<EventBroadcaster>,
    init_lock: tokio::sync::Mutex<()>,
    dialog_lock: Arc<tokio::sync::Mutex<()>>,
    runtime: RwLock<Option<Arc<ActiveRuntime>>>,
    lifecycle_tx: RwLock<Option<tokio::sync::mpsc::Sender<PlayerLifecycle>>>,
    /// Host HWNDs leaked intentionally when an abnormal actor failed to confirm `mpv_terminate_destroy` (L1/L2).
    leaked_hosts: Mutex<Vec<usize>>,
    shutting_down: AtomicBool,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            broadcaster: Arc::new(EventBroadcaster::default()),
            init_lock: tokio::sync::Mutex::new(()),
            dialog_lock: Arc::new(tokio::sync::Mutex::new(())),
            runtime: RwLock::new(None),
            lifecycle_tx: RwLock::new(None),
            leaked_hosts: Mutex::new(Vec::new()),
            shutting_down: AtomicBool::new(false),
        }
    }
}

impl PlayerState {
    pub fn set_lifecycle_sender(&self, tx: tokio::sync::mpsc::Sender<PlayerLifecycle>) {
        if let Ok(mut guard) = self.lifecycle_tx.write() {
            *guard = Some(tx);
        }
    }

    pub fn has_leaked_hosts(&self) -> bool {
        self.leaked_hosts
            .lock()
            .map(|g| !g.is_empty())
            .unwrap_or(false)
    }

    fn record_leaked_host(&self, hwnd_raw: usize) {
        if hwnd_raw != 0 {
            if let Ok(mut guard) = self.leaked_hosts.lock() {
                guard.push(hwnd_raw);
            }
        }
    }

    fn get_runtime(&self) -> Option<Arc<ActiveRuntime>> {
        self.runtime.read().ok().and_then(|g| g.clone())
    }

    /// Returns true if the persistent player host window is currently visible.
    pub fn is_player_visible(&self) -> bool {
        self.get_runtime()
            .map(|rt| rt.actor.is_alive() && rt.windows.is_visible())
            .unwrap_or(false)
    }

    /// Returns true once application shutdown has started.
    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::SeqCst)
    }

    /// Send `Stop` without destroying the runtime (used by B9 exit sequence before flushing `Stopped`).
    pub async fn stop_playback_only(&self) {
        if let Some(rt) = self.get_runtime() {
            if rt.actor.is_alive() {
                let _ = rt
                    .actor
                    .client
                    .request(|reply| ActorCommand::Stop { reply: Some(reply) })
                    .await;
            }
        }
    }

    /// Ensure the Win32 host + owned transparent overlay + `mpv-actor` are initialized.
    /// Implements L1 dead-runtime recovery (up to 2s non-polling wait on `terminated_notify`;
    /// on timeout destroys overlay only and leaks hidden host HWND so the `player` label is recycled)
    /// and L2 init-failure cleanup (respecting `SpawnError.terminated`).
    async fn ensure_runtime(&self, app: &AppHandle) -> Result<Arc<ActiveRuntime>, String> {
        if self.shutting_down.load(Ordering::SeqCst) {
            return Err("Application is shutting down".to_string());
        }
        if let Some(rt) = self.get_runtime() {
            if rt.actor.is_alive() {
                return Ok(rt);
            }
        }

        let _init_guard = self.init_lock.lock().await;
        if self.shutting_down.load(Ordering::SeqCst) {
            return Err("Application is shutting down".to_string());
        }
        if let Some(rt) = self.get_runtime() {
            if rt.actor.is_alive() {
                return Ok(rt);
            }
            warn!("Detected dead mpv-actor runtime; retiring before recreating (L1)");
            let dead = self.runtime.write().ok().and_then(|mut g| g.take());
            if let Some(dead_rt) = dead {
                let _ = dead_rt.windows.hide_both(app).await;
                let mut term_rx = dead_rt.actor.terminated_notify();
                let confirmed = if dead_rt.actor.is_terminated() {
                    true
                } else {
                    tokio::time::timeout(Duration::from_secs(2), term_rx.wait_for(|&t| t))
                        .await
                        .is_ok_and(|res| res.is_ok())
                        || dead_rt.actor.is_terminated()
                };

                if confirmed {
                    dead_rt.windows.destroy_in_order(app).await;
                } else {
                    error!(
                        "Dead mpv-actor did not confirm mpv_terminate_destroy within 2s; destroying overlay only and leaking hidden host HWND (L1)"
                    );
                    dead_rt.windows.destroy_overlay_only(app).await;
                    self.record_leaked_host(dead_rt.windows.host_hwnd_raw());
                }
            }
        }

        let app_for_close = app.clone();
        let on_close_requested: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            let app_inner = app_for_close.clone();
            tauri::async_runtime::spawn(async move {
                let state = app_inner.state::<PlayerState>();
                if let Err(err) = state.hide_and_stop(&app_inner).await {
                    warn!(error = %err, "hide_and_stop encountered an error");
                }
            });
        });

        let prefs = match app.try_state::<crate::storage::db::Db>() {
            Some(db) => tuning::PlayerRuntimePrefs::load(&db)
                .await
                .map_err(|err| err.message)?,
            None => tuning::PlayerRuntimePrefs::default(),
        };
        let resource_dir = app.path().resource_dir().ok();

        // Step 1 & 2: Create host + owned overlay on tao main thread (both hidden).
        let windows = Arc::new(
            Win32PlayerWindows::create_on_main_thread(
                app,
                self.broadcaster.clone(),
                on_close_requested,
            )
            .await?,
        );

        let wid = windows.host_wid();
        let broadcaster = self.broadcaster.clone();
        let lifecycle_tx = self.lifecycle_tx.read().ok().and_then(|g| g.clone());

        let windows_for_title = windows.clone();
        let app_for_title = app.clone();
        let title_cb: Arc<dyn Fn(String) + Send + Sync> = Arc::new(move |title| {
            windows_for_title.set_title_nonblocking(&app_for_title, title);
        });

        // Step 3: Spawn mpv-actor off the UI thread so DLL load & mpv_initialize never block tao.
        let actor_res = tokio::task::spawn_blocking(move || {
            MpvActorHandle::spawn_with_prefs(
                wid,
                resource_dir,
                broadcaster,
                title_cb,
                lifecycle_tx,
                prefs,
            )
        })
        .await
        .unwrap_or_else(|e| {
            Err(SpawnError {
                message: format!("Failed joining mpv-actor spawn task: {e}"),
                terminated: false,
            })
        });

        let actor = match actor_res {
            Ok(actor) => actor,
            Err(err) => {
                // L2: Only destroy host HWND if `mpv_terminate_destroy` confirmed completion.
                if err.terminated {
                    windows.destroy_in_order(app).await;
                } else {
                    error!(
                        error = %err.message,
                        "mpv-actor init failed without confirming termination; destroying overlay only and leaking host HWND (L2)"
                    );
                    windows.destroy_overlay_only(app).await;
                    self.record_leaked_host(windows.host_hwnd_raw());
                }
                return Err(err.message);
            }
        };

        let runtime = Arc::new(ActiveRuntime { windows, actor });
        if let Ok(mut guard) = self.runtime.write() {
            *guard = Some(runtime.clone());
        }
        info!("Player runtime initialized (RexVideoHost + owned overlay + mpv-actor)");
        Ok(runtime)
    }

    /// Persistent-reuse close path: hide overlay first, then hide host, then stop mpv.
    pub async fn hide_and_stop(&self, app: &AppHandle) -> Result<(), String> {
        let _guard = self.init_lock.lock().await;
        if self.shutting_down.load(Ordering::SeqCst) {
            return Ok(());
        }
        let Some(rt) = self.get_runtime() else {
            return Ok(());
        };
        rt.windows.hide_both(app).await?;
        let _ = rt
            .actor
            .client
            .send(ActorCommand::SyncFullscreenFlag { fullscreen: false });
        // Immediately revoke bound loopback proxy leases synchronously (no sessions_by_gen lock -> no AB-BA deadlock).
        if let Some(coord) = app.try_state::<coordinator::PlaybackCoordinator>() {
            coord.revoke_active_proxy_leases();
        }
        let _ = rt.actor.client.send(ActorCommand::Stop { reply: None });
        if let Some(main) = app.get_webview_window("main") {
            if !main.is_visible().map_err(|e| e.to_string())? {
                main.show().map_err(|e| e.to_string())?;
                main.set_focus().map_err(|e| e.to_string())?;
            }
        }
        info!("Player hidden and stopped (persistent reuse)");
        Ok(())
    }

    /// Coordinated load entry point used by `PlaybackCoordinator` (with Rust-only `MediaOrigin`).
    #[allow(clippy::too_many_arguments)]
    pub async fn load_coordinated(
        &self,
        app: &AppHandle,
        url: String,
        origin: MediaOrigin,
        title: Option<String>,
        user_agent: Option<String>,
        referrer: Option<String>,
        headers: Vec<(String, String)>,
        start_secs: Option<f64>,
        sub_files: Vec<(String, MediaOrigin)>,
        options: tuning::LoadOptions,
    ) -> Result<PlayerSnapshot, String> {
        let rt = self.ensure_runtime(app).await?;
        let guard = self.init_lock.lock().await;
        if self.shutting_down.load(Ordering::SeqCst) {
            return Err("Application is shutting down".into());
        }
        rt.windows.show(app).await?;
        let reply = rt.actor.client.enqueue(|reply| ActorCommand::LoadMedia {
            url,
            origin,
            title,
            user_agent,
            referrer,
            headers,
            start_secs,
            sub_files,
            options: Box::new(options),
            reply,
        })?;
        drop(guard);
        actor::MpvActorClient::await_reply(reply).await?
    }

    /// Attach a validated external subtitle to the active `expected_gen` playback session via `sub-add`.
    pub async fn add_subtitle_coordinated(
        &self,
        expected_gen: u64,
        path: String,
        origin: MediaOrigin,
        title: Option<String>,
        lang: Option<String>,
        select_primary: bool,
    ) -> AppResult<SubtitleAttachment> {
        let guard = self.init_lock.lock().await;
        if self.shutting_down.load(Ordering::SeqCst) {
            return Err(AppError::non_retryable(
                "player.notReady",
                "Application is shutting down",
            ));
        }
        let rt = self.get_runtime().ok_or_else(|| {
            AppError::non_retryable("player.notReady", "Player runtime is not active")
        })?;
        let reply = rt
            .actor
            .client
            .enqueue(|reply| ActorCommand::AddSubtitle {
                expected_gen,
                path,
                origin,
                title,
                lang,
                select_primary,
                reply,
            })
            .map_err(AppError::internal)?;
        drop(guard);
        actor::MpvActorClient::await_reply(reply)
            .await
            .map_err(AppError::internal)?
    }

    async fn show_window(&self, app: &AppHandle) -> Result<PlayerSnapshot, String> {
        let rt = self.ensure_runtime(app).await?;
        let guard = self.init_lock.lock().await;
        if self.shutting_down.load(Ordering::SeqCst) {
            return Err("Application is shutting down".into());
        }
        rt.windows.show(app).await?;
        drop(guard);
        rt.actor
            .client
            .request(|reply| ActorCommand::GetSnapshot { reply })
            .await
    }

    /// Tear down the player actor and windows within `budget` (<= 3s).
    /// Returns exit code: `0` (clean), `2` (actor not terminated / leaked hosts), `3` (timeout).
    pub async fn teardown_player(&self, app: &AppHandle, budget: Duration) -> i32 {
        let res = tokio::time::timeout(budget, async {
            let _guard = self.init_lock.lock().await;
            let runtime = self.runtime.write().ok().and_then(|mut g| g.take());
            if let Some(rt) = runtime {
                let _ = rt.windows.hide_both(app).await;
                let (tx, rx) = oneshot::channel();
                match rt.actor.client.send(ActorCommand::Shutdown { terminated: tx }) {
                    Ok(()) => {
                        if rx.await.is_err() && !rt.actor.is_terminated() {
                            return Err("mpv-actor exited without confirming mpv_terminate_destroy; skipping host destroy");
                        }
                    }
                    Err(_) => {
                        if !rt.actor.is_terminated() {
                            return Err("mpv-actor channel closed before mpv_terminate_destroy confirmed; skipping host destroy");
                        }
                    }
                }
                rt.windows.destroy_in_order(app).await;
            }
            Ok::<(), &str>(())
        })
        .await;

        match res {
            Ok(Ok(())) => {
                if self.has_leaked_hosts() {
                    warn!("Exiting with code 2 because leaked host HWNDs exist from prior actor failure (L3)");
                    2
                } else {
                    0
                }
            }
            Ok(Err(err)) => {
                error!("{err} (L3 exit code 2)");
                2
            }
            Err(_) => {
                error!("Player teardown exceeded timeout (L3 exit code 3)");
                3
            }
        }
    }

    /// Full application exit sequence implementing B9 + L3 within the 5s watchdog:
    /// 1. End current playback session & persist to SQLite
    /// 2. Best-effort flush `Stopped` to Drivemby (<= 1.5s)
    /// 3. Shut down loopback proxy & owned SMB sessions
    /// 4. Tear down player runtime (<= 3s)
    /// 5. Close SQLite database writers
    pub async fn shutdown_and_exit(&self, app: AppHandle) {
        if self.shutting_down.swap(true, Ordering::SeqCst) {
            return;
        }
        info!("Starting graceful application exit sequence (B9 + L3)");

        let exit_res = tokio::time::timeout(Duration::from_secs(5), async {
            // Step 0 (Phase 3 B1): Stop RexScript admissions, close plugin media proxy, and join VMs.
            if let Some(hub) = app.try_state::<crate::rexscript::manager::ScriptEngineHub>() {
                hub.shutdown().await;
            }

            // Steps 1–3: Coordinator persists active session, flushes Stopped (<=1.5s), closes proxy & SMB.
            if let Some(coord) = app.try_state::<coordinator::PlaybackCoordinator>() {
                coord.prepare_for_shutdown().await;
            }

            // Step 4: Tear down mpv-actor + Win32 windows (<=3s).
            let code = self.teardown_player(&app, Duration::from_secs(3)).await;

            // Step 4.5 (Phase 4 §3.6): Flush debounced window geometry BEFORE closing DB.
            if let Some(geom) = app.try_state::<crate::workspace::window::WindowGeometryManager>() {
                geom.flush_all().await;
            }

            // Step 5: Checkpoint and close SQLite database writers.
            if let Some(db) = app.try_state::<crate::storage::db::Db>() {
                db.close().await;
            }

            code
        })
        .await;

        match exit_res {
            Ok(0) => {
                let _ = tokio::task::spawn_blocking(|| {
                    crate::observability::flush_observability_on_exit(Duration::from_millis(800));
                })
                .await;
                app.exit(0);
            }
            Ok(non_zero) => {
                error!(exit_code = non_zero, "Forcing non-zero process exit (L3)");
                let _ = tokio::task::spawn_blocking(|| {
                    crate::observability::flush_observability_on_exit(Duration::from_millis(800));
                })
                .await;
                std::process::exit(non_zero);
            }
            Err(_) => {
                error!("Application shutdown exceeded 5s watchdog; forcing process exit(3) (L3)");
                let _ = tokio::task::spawn_blocking(|| {
                    crate::observability::flush_observability_on_exit(Duration::from_millis(800));
                })
                .await;
                std::process::exit(3);
            }
        }
    }
}

/// Attach a frontend `Channel<PlayerEvent>` subscriber and immediately send full Snapshot + WindowState.
#[tauri::command]
pub async fn player_attach(
    window: tauri::WebviewWindow,
    state: State<'_, PlayerState>,
    on_event: Channel<PlayerEvent>,
) -> AppResult<PlayerSnapshot> {
    require_window_label(&window, &["player"], "player_attach")?;
    let guard = state.init_lock.lock().await;
    let rt = state.get_runtime().ok_or_else(|| {
        AppError::non_retryable("player.unavailable", "Player runtime unavailable")
    })?;
    let reply = rt
        .actor
        .client
        .enqueue(|reply| ActorCommand::Attach {
            channel: on_event,
            window_state: rt.windows.current_window_state(),
            reply,
        })
        .map_err(|e| AppError::non_retryable("player.attachFailed", e))?;
    drop(guard);
    actor::MpvActorClient::await_reply(reply)
        .await
        .map_err(|e| AppError::non_retryable("player.attachFailed", e))
}

/// Notify Rust that the transparent overlay WebView has painted its first frame (`rAF`).
#[tauri::command]
pub async fn player_overlay_ready(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, PlayerState>,
) -> AppResult<()> {
    require_window_label(&window, &["player"], "player_overlay_ready")?;
    let _guard = state.init_lock.lock().await;
    if let Some(rt) = state.get_runtime() {
        rt.windows
            .mark_overlay_ready(&app)
            .await
            .map_err(|e| AppError::non_retryable("player.overlayFailed", e))?;
    }
    Ok(())
}

#[tauri::command]
pub async fn player_get_status(
    window: tauri::WebviewWindow,
    state: State<'_, PlayerState>,
) -> AppResult<PlayerSnapshot> {
    require_window_label(
        &window,
        &["main", "settings", "player"],
        "player_get_status",
    )?;
    if let Some(rt) = state.get_runtime() {
        rt.actor
            .client
            .request(|reply| ActorCommand::GetSnapshot { reply })
            .await
            .map_err(|e| AppError::non_retryable("player.statusFailed", e))
    } else {
        Ok(PlayerSnapshot::default())
    }
}

/// Open, show, and focus the dedicated player window (no media loading parameters, H2).
#[tauri::command]
pub async fn player_open_window(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, PlayerState>,
) -> AppResult<PlayerSnapshot> {
    require_window_label(&window, &["main", "settings"], "player_open_window")?;
    state
        .show_window(&app)
        .await
        .map_err(|e| AppError::non_retryable("player.openWindowFailed", e))
}

#[tauri::command]
pub async fn player_close_window(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, PlayerState>,
) -> AppResult<()> {
    require_window_label(
        &window,
        &["main", "settings", "player"],
        "player_close_window",
    )?;
    state
        .hide_and_stop(&app)
        .await
        .map_err(|e| AppError::non_retryable("player.closeWindowFailed", e))
}

#[tauri::command]
pub async fn player_toggle_pause(
    window: tauri::WebviewWindow,
    state: State<'_, PlayerState>,
    gen: Option<u64>,
) -> AppResult<PlayerSnapshot> {
    require_window_label(
        &window,
        &["main", "settings", "player"],
        "player_toggle_pause",
    )?;
    let Some(rt) = state.get_runtime() else {
        return Ok(PlayerSnapshot::default());
    };
    rt.actor
        .client
        .request(|reply| ActorCommand::TogglePause {
            expected_gen: gen,
            reply,
        })
        .await
        .map_err(|e| AppError::non_retryable("player.controlFailed", e))?
        .map_err(|e| AppError::non_retryable("player.controlFailed", e))
}

#[tauri::command]
pub async fn player_seek(
    window: tauri::WebviewWindow,
    state: State<'_, PlayerState>,
    position: f64,
    gen: Option<u64>,
) -> AppResult<PlayerSnapshot> {
    require_window_label(&window, &["main", "settings", "player"], "player_seek")?;
    let Some(rt) = state.get_runtime() else {
        return Ok(PlayerSnapshot::default());
    };
    rt.actor
        .client
        .request(|reply| ActorCommand::Seek {
            expected_gen: gen,
            position,
            reply,
        })
        .await
        .map_err(|e| AppError::non_retryable("player.controlFailed", e))?
        .map_err(|e| AppError::non_retryable("player.controlFailed", e))
}

#[tauri::command]
pub async fn player_set_volume(
    window: tauri::WebviewWindow,
    state: State<'_, PlayerState>,
    volume: u8,
    gen: Option<u64>,
) -> AppResult<PlayerSnapshot> {
    require_window_label(
        &window,
        &["main", "settings", "player"],
        "player_set_volume",
    )?;
    let Some(rt) = state.get_runtime() else {
        return Ok(PlayerSnapshot::default());
    };
    rt.actor
        .client
        .request(|reply| ActorCommand::SetVolume {
            expected_gen: gen,
            volume,
            reply,
        })
        .await
        .map_err(|e| AppError::non_retryable("player.controlFailed", e))?
        .map_err(|e| AppError::non_retryable("player.controlFailed", e))
}

#[tauri::command]
pub async fn player_set_rate(
    window: tauri::WebviewWindow,
    state: State<'_, PlayerState>,
    rate: f64,
    gen: Option<u64>,
) -> AppResult<PlayerSnapshot> {
    require_window_label(&window, &["main", "settings", "player"], "player_set_rate")?;
    let Some(rt) = state.get_runtime() else {
        return Ok(PlayerSnapshot::default());
    };
    rt.actor
        .client
        .request(|reply| ActorCommand::SetRate {
            expected_gen: gen,
            rate,
            reply,
        })
        .await
        .map_err(|e| AppError::non_retryable("player.controlFailed", e))?
        .map_err(|e| AppError::non_retryable("player.controlFailed", e))
}

#[tauri::command]
pub async fn player_toggle_fullscreen(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, PlayerState>,
    fullscreen: Option<bool>,
) -> AppResult<PlayerSnapshot> {
    require_window_label(
        &window,
        &["main", "settings", "player"],
        "player_toggle_fullscreen",
    )?;
    let Some(rt) = state.get_runtime() else {
        return Ok(PlayerSnapshot::default());
    };
    let next_fs = rt
        .windows
        .set_fullscreen(&app, fullscreen)
        .await
        .map_err(|e| AppError::non_retryable("player.windowFailed", e))?;
    let _ = rt.actor.client.send(ActorCommand::SyncFullscreenFlag {
        fullscreen: next_fs,
    });
    rt.actor
        .client
        .request(|reply| ActorCommand::GetSnapshot { reply })
        .await
        .map_err(|e| AppError::non_retryable("player.statusFailed", e))
}

#[tauri::command]
pub async fn player_set_topmost(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, PlayerState>,
    topmost: bool,
) -> AppResult<WindowStatePayload> {
    require_window_label(
        &window,
        &["main", "settings", "player"],
        "player_set_topmost",
    )?;
    let Some(rt) = state.get_runtime() else {
        return Ok(WindowStatePayload::default());
    };
    let _ = rt
        .windows
        .set_topmost(&app, topmost)
        .await
        .map_err(|e| AppError::non_retryable("player.windowFailed", e))?;
    Ok(rt.windows.current_window_state())
}
