//! Single-owner `mpv-actor` thread and generation-isolated playback state machine.
//!
//! Guardrails enforced per `docs/reviews/phase0-arch-review.md` §2.2–§2.6:
//! - One dedicated OS thread (`mpv-actor`) exclusively owns `*mut MpvHandle`.
//! - UI threads and Tauri commands never call libmpv directly; they send commands over
//!   a `crossbeam-channel` and wake the event loop via a `RwLock`-guarded `WakeHandle`.
//! - `WakeHandle` is invalidated under a write lock BEFORE `mpv_terminate_destroy`,
//!   eliminating any wakeup UAF window.
//! - Every `loadfile` increments `generation` inside the actor and maps `playlist_entry_id -> gen`
//!   so stale property/end-file events never pollute the active session.
//! - Startup HUD triggers at most once per generation (after `file-loaded`, `vo-configured=true`,
//!   and `playback-restart`), never re-triggering on seek.
//! - High-frequency `Tick` updates are throttled to <= 12 Hz; heavy `Snapshot` updates are emitted
//!   only on meaningful state changes.

use std::ffi::CStr;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{unbounded, Receiver, Sender};
use serde_json::Value as JsonValue;
use tauri::ipc::Channel;
use tokio::sync::oneshot;
use tracing::{debug, error, info, trace, warn};

use super::ffi::{
    mpv_node_to_json, redact_display_source, sanitize_log_message, MpvApi, MpvError,
    MpvEventEndFile, MpvEventLogMessage, MpvEventProperty, MpvEventStartFile, MpvHandle,
    ReferencePolicy, MPV_END_FILE_REASON_EOF, MPV_END_FILE_REASON_ERROR,
    MPV_END_FILE_REASON_REDIRECT, MPV_END_FILE_REASON_STOP, MPV_EVENT_END_FILE,
    MPV_EVENT_FILE_LOADED, MPV_EVENT_IDLE, MPV_EVENT_LOG_MESSAGE, MPV_EVENT_NONE,
    MPV_EVENT_PLAYBACK_RESTART, MPV_EVENT_PROPERTY_CHANGE, MPV_EVENT_SEEK, MPV_EVENT_SHUTDOWN,
    MPV_EVENT_START_FILE, MPV_EVENT_VIDEO_RECONFIG, MPV_FORMAT_DOUBLE, MPV_FORMAT_FLAG,
    MPV_FORMAT_NODE, MPV_FORMAT_STRING,
};
use super::{
    ChapterInfo, EventBroadcaster, MediaSpec, PlayerEvent, PlayerPhase, PlayerSnapshot,
    SeekableRange, SelectedTracks, TrackInfo, WindowStatePayload,
};
use crate::sources::smb::{eq_ordinal_ignore_case, is_windows_dos_device_name};

/// Maximum `Tick` broadcast rate (~11.7 Hz, strictly <= 12 Hz).
const TICK_MIN_INTERVAL: Duration = Duration::from_millis(85);
/// Minimum interval for high-churn Snapshot broadcasts (cache ranges / bitrate).
const SNAPSHOT_THROTTLE_INTERVAL: Duration = Duration::from_millis(250);
/// Maximum in-process lifecycle `Progress` emission frequency (<= 1 Hz).
const LIFECYCLE_PROGRESS_MIN_INTERVAL: Duration = Duration::from_secs(1);

/// Observed property userdata IDs.
const PROP_TIME_POS: u64 = 1;
const PROP_DURATION: u64 = 2;
const PROP_PAUSE: u64 = 3;
const PROP_PAUSED_FOR_CACHE: u64 = 4;
const PROP_DEMUXER_CACHE_DURATION: u64 = 5;
const PROP_DEMUXER_CACHE_STATE: u64 = 6;
const PROP_VOLUME: u64 = 7;
const PROP_MUTE: u64 = 8;
const PROP_SPEED: u64 = 9;
const PROP_VO_CONFIGURED: u64 = 10;
const PROP_CURRENT_VO: u64 = 11;
const PROP_HWDEC_CURRENT: u64 = 12;
const PROP_VIDEO_PARAMS: u64 = 13;
const PROP_VIDEO_TARGET_PARAMS: u64 = 14;
const PROP_AUDIO_PARAMS: u64 = 15;
const PROP_TRACK_LIST: u64 = 16;
const PROP_CHAPTER_LIST: u64 = 17;
const PROP_IDLE_ACTIVE: u64 = 18;
const PROP_VIDEO_BITRATE: u64 = 19;
const PROP_EOF_REACHED: u64 = 20;

/// Deterministic baseline options applied BEFORE `mpv_initialize()`.
const REQUIRED_MPV_OPTIONS: &[(&str, &str)] = &[
    ("config", "no"),
    ("load-scripts", "no"),
    ("ytdl", "no"),
    ("osc", "no"),
    ("input-default-bindings", "no"),
    ("input-vo-keyboard", "no"),
    ("input-cursor", "no"),
    ("cursor-autohide", "no"),
    ("terminal", "no"),
    ("idle", "yes"),
    ("keep-open", "yes"),
    ("hr-seek", "yes"),
    ("vo", "gpu-next,gpu"),
    ("gpu-api", "d3d11"),
    ("gpu-context", "d3d11"),
    ("d3d11-flip", "yes"),
    ("target-colorspace-hint", "yes"),
    ("hwdec", "d3d11va,auto-safe"),
    ("hwdec-codecs", "all"),
];

/// Thread-safe handle for waking `mpv_wait_event` without risking UAF on shutdown.
#[derive(Clone)]
pub struct WakeHandle {
    api: &'static MpvApi,
    handle: Arc<RwLock<Option<usize>>>,
}

impl WakeHandle {
    fn new(api: &'static MpvApi, raw: *mut MpvHandle) -> Self {
        Self {
            api,
            handle: Arc::new(RwLock::new(Some(raw as usize))),
        }
    }

    /// Wake the actor thread if the handle has not been invalidated.
    pub fn wakeup(&self) {
        if let Ok(guard) = self.handle.read() {
            if let Some(raw) = *guard {
                unsafe {
                    self.api.wakeup(raw as *mut MpvHandle);
                }
            }
        }
    }

    /// Prevent any future `mpv_wakeup` calls prior to calling `mpv_terminate_destroy`.
    fn invalidate(&self) {
        if let Ok(mut guard) = self.handle.write() {
            *guard = None;
        }
    }
}

/// Provenance of a playback or subtitle target (B3, L4).
/// Intentionally does NOT implement `Deserialize` so untrusted IPC/plugin callers
/// can never forge a privileged origin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaOrigin {
    /// Selected by the user directly (file dialog or manual URL input).
    UserProvided,
    /// Remote HTTP(S) media resolved by Rust from a Drivemby catalog.
    DrivembyRemote { catalog_id: String, allow_http: bool },
    /// Localhost capability URL minted by our `127.0.0.1` loopback Range proxy.
    LocalProxy { port: u16 },
    /// Localhost capability URL minted by RexScript's controlled `127.0.0.1` plugin media proxy (`/v1/p/`).
    PluginProxy { port: u16 },
    /// Local subtitle file downloaded and materialized by Rust inside `rexscript-subtitles/`.
    PluginSubtitle { root_dir: std::path::PathBuf },
    /// Optional diagnostic UNC direct-read for an already-matched local SMB share.
    SmbMatched {
        share_id: String,
        host_norm: String,
        share_norm: String,
    },
    /// Reserved for Phase 3 RexScript plugins (remote http/https only, no loopback/local/UNC).
    Plugin { module_id: String },
    /// Phase 4 explicitly user-authorized local media folder (strictly contained, `access-references=no`).
    LocalFolder {
        folder_id: String,
        canonical_root: std::path::PathBuf,
        app_data_dir: std::path::PathBuf,
    },
}

/// Type-safe wrapper around a validated & trimmed media/subtitle target (L4).
/// `MpvApi::loadfile` ONLY accepts this type, eliminating TOCTOU / trim mismatches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedTarget(String);

impl ValidatedTarget {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Reason a playback generation terminated (B2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    Stop,
    Replaced,
    Eof,
    Error,
    Shutdown,
}

impl EndReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::Replaced => "replaced",
            Self::Eof => "eof",
            Self::Error => "error",
            Self::Shutdown => "shutdown",
        }
    }
}

/// In-process Rust-only lifecycle events pushed by `mpv-actor` to `PlaybackCoordinator` via `try_send` (B2).
#[derive(Debug, Clone)]
pub enum PlayerLifecycle {
    Started {
        gen: u64,
    },
    FileLoaded {
        gen: u64,
        duration: f64,
    },
    Progress {
        gen: u64,
        pos: f64,
        paused: bool,
        playback_restarted: bool,
    },
    Seeked {
        gen: u64,
        pos: f64,
    },
    Ended {
        gen: u64,
        reason: EndReason,
        last_pos: f64,
        duration: f64,
        reached_file_loaded: bool,
        playback_restarted: bool,
        error: Option<String>,
    },
    ActorExited {
        last_gen: u64,
    },
}

/// Error returned when spawning or initializing `mpv-actor` fails (L2).
#[derive(Debug, Clone)]
pub struct SpawnError {
    pub message: String,
    /// `true` ONLY if `mpv_terminate_destroy` confirmed completion (or handle was never created).
    pub terminated: bool,
}

impl std::fmt::Display for SpawnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

/// Commands accepted by the `mpv-actor` thread.
pub enum ActorCommand {
    LoadMedia {
        url: String,
        origin: MediaOrigin,
        title: Option<String>,
        user_agent: Option<String>,
        referrer: Option<String>,
        headers: Vec<(String, String)>,
        start_secs: Option<f64>,
        sub_files: Vec<(String, MediaOrigin)>,
        reply: oneshot::Sender<Result<PlayerSnapshot, String>>,
    },
    TogglePause {
        expected_gen: Option<u64>,
        reply: oneshot::Sender<Result<PlayerSnapshot, String>>,
    },
    Seek {
        expected_gen: Option<u64>,
        position: f64,
        reply: oneshot::Sender<Result<PlayerSnapshot, String>>,
    },
    SetVolume {
        expected_gen: Option<u64>,
        volume: u8,
        reply: oneshot::Sender<Result<PlayerSnapshot, String>>,
    },
    SetRate {
        expected_gen: Option<u64>,
        rate: f64,
        reply: oneshot::Sender<Result<PlayerSnapshot, String>>,
    },
    AddSubtitle {
        expected_gen: u64,
        path: String,
        origin: MediaOrigin,
        title: Option<String>,
        lang: Option<String>,
        reply: oneshot::Sender<Result<(), String>>,
    },
    Stop {
        reply: Option<oneshot::Sender<Result<PlayerSnapshot, String>>>,
    },
    GetSnapshot {
        reply: oneshot::Sender<PlayerSnapshot>,
    },
    Attach {
        channel: Channel<PlayerEvent>,
        window_state: WindowStatePayload,
        reply: oneshot::Sender<PlayerSnapshot>,
    },
    SyncFullscreenFlag {
        fullscreen: bool,
    },
    Shutdown {
        terminated: oneshot::Sender<()>,
    },
    #[cfg(test)]
    ForcePanicForTest,
}

/// Client handle to communicate with the running `mpv-actor` thread.
#[derive(Clone)]
pub struct MpvActorClient {
    tx: Sender<ActorCommand>,
    wake: WakeHandle,
}

impl MpvActorClient {
    pub fn send(&self, cmd: ActorCommand) -> Result<(), String> {
        self.tx
            .send(cmd)
            .map_err(|_| "mpv-actor channel closed".to_string())?;
        self.wake.wakeup();
        Ok(())
    }

    pub fn enqueue<T, F>(&self, build: F) -> Result<oneshot::Receiver<T>, String>
    where
        F: FnOnce(oneshot::Sender<T>) -> ActorCommand,
    {
        let (tx, rx) = oneshot::channel();
        self.send(build(tx))?;
        Ok(rx)
    }

    pub async fn await_reply<T>(rx: oneshot::Receiver<T>) -> Result<T, String> {
        tokio::time::timeout(Duration::from_secs(2), rx)
            .await
            .map_err(|_| "Player command timed out after 2s".to_string())?
            .map_err(|_| "mpv-actor dropped response channel".to_string())
    }

    pub async fn request<T, F>(&self, build: F) -> Result<T, String>
    where
        F: FnOnce(oneshot::Sender<T>) -> ActorCommand,
    {
        Self::await_reply(self.enqueue(build)?).await
    }
}

/// Running `mpv-actor` instance owned by `PlayerCoordinator`.
pub struct MpvActorHandle {
    pub client: MpvActorClient,
    alive: Arc<AtomicBool>,
    terminated: Arc<AtomicBool>,
    terminated_notify: tokio::sync::watch::Receiver<bool>,
    _thread: Option<JoinHandle<()>>,
}

impl MpvActorHandle {
    /// Returns `true` while the actor event loop is still running.
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Returns `true` ONLY after `mpv_terminate_destroy` has completed on the actor thread.
    pub fn is_terminated(&self) -> bool {
        self.terminated.load(Ordering::SeqCst)
    }

    /// Non-polling notification channel that flips to `true` once `mpv_terminate_destroy` finishes (L1).
    pub fn terminated_notify(&self) -> tokio::sync::watch::Receiver<bool> {
        self.terminated_notify.clone()
    }

    /// Spawn the single-owner `mpv-actor` thread bound to `wid` (native Win32 host HWND).
    ///
    /// Wait synchronously (via an internal oneshot channel, called from async/background context)
    /// for `libmpv-2.dll` load + `mpv_initialize()` to succeed or return `SpawnError`.
    pub fn spawn(
        wid: i64,
        resource_dir: Option<PathBuf>,
        broadcaster: Arc<EventBroadcaster>,
        title_callback: Arc<dyn Fn(String) + Send + Sync>,
        lifecycle_tx: Option<tokio::sync::mpsc::Sender<PlayerLifecycle>>,
    ) -> Result<Self, SpawnError> {
        Self::spawn_inner(
            wid,
            resource_dir,
            broadcaster,
            title_callback,
            lifecycle_tx,
            false,
        )
    }

    #[cfg(test)]
    pub fn spawn_with_init_panic_for_test(
        wid: i64,
        resource_dir: Option<PathBuf>,
        broadcaster: Arc<EventBroadcaster>,
        title_callback: Arc<dyn Fn(String) + Send + Sync>,
        lifecycle_tx: Option<tokio::sync::mpsc::Sender<PlayerLifecycle>>,
    ) -> Result<Self, SpawnError> {
        Self::spawn_inner(
            wid,
            resource_dir,
            broadcaster,
            title_callback,
            lifecycle_tx,
            true,
        )
    }

    fn spawn_inner(
        wid: i64,
        resource_dir: Option<PathBuf>,
        broadcaster: Arc<EventBroadcaster>,
        title_callback: Arc<dyn Fn(String) + Send + Sync>,
        lifecycle_tx: Option<tokio::sync::mpsc::Sender<PlayerLifecycle>>,
        inject_init_panic: bool,
    ) -> Result<Self, SpawnError> {
        let (cmd_tx, cmd_rx) = unbounded::<ActorCommand>();
        let (init_tx, init_rx) = crossbeam_channel::bounded::<Result<WakeHandle, SpawnError>>(1);
        let alive = Arc::new(AtomicBool::new(true));
        let terminated = Arc::new(AtomicBool::new(false));
        let (terminated_tx, terminated_rx) = tokio::sync::watch::channel(false);
        let alive_for_thread = alive.clone();
        let terminated_for_thread = terminated.clone();

        let thread = thread::Builder::new()
            .name("mpv-actor".to_string())
            .spawn(move || {
                run_actor_thread(
                    wid,
                    resource_dir,
                    cmd_rx,
                    init_tx,
                    broadcaster,
                    title_callback,
                    lifecycle_tx,
                    alive_for_thread,
                    terminated_for_thread,
                    terminated_tx,
                    inject_init_panic,
                );
            })
            .map_err(|e| SpawnError {
                message: format!("Failed to spawn mpv-actor thread: {e}"),
                terminated: true,
            })?;

        let wake = init_rx
            .recv()
            .map_err(|_| SpawnError {
                message: "mpv-actor exited before completing initialization".to_string(),
                terminated: terminated.load(Ordering::SeqCst),
            })??;

        Ok(Self {
            client: MpvActorClient { tx: cmd_tx, wake },
            alive,
            terminated,
            terminated_notify: terminated_rx,
            _thread: Some(thread),
        })
    }
}

/// Strictly validate `target` against its Rust-only `MediaOrigin` per `phase1-arch-review.md` §6.6 (B3, L4).
pub fn validate_media_target(target: &str, origin: &MediaOrigin) -> Result<ValidatedTarget, String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err("Media URL or local path cannot be empty".into());
    }
    if trimmed.contains('\0') {
        return Err("Media URL or local path contains an interior NUL byte".into());
    }
    if trimmed == "-" {
        return Err("Standard input '-' is disallowed as a media target".into());
    }
    if trimmed.bytes().any(|b| b == b'\r' || b == b'\n') {
        return Err("Media target cannot contain CR/LF control characters".into());
    }

    // Explicit `scheme://` URLs
    if let Some(sep) = trimmed.find("://") {
        let scheme = &trimmed[..sep];
        if !scheme.is_empty()
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        {
            if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
                return Err(format!(
                    "Unsupported or disallowed media protocol '{scheme}://'"
                ));
            }
            let parsed = url::Url::parse(trimmed)
                .map_err(|e| format!("Invalid media URL '{trimmed}': {e}"))?;
            let host = parsed
                .host_str()
                .ok_or_else(|| "Media URL must include a host".to_string())?;
            let is_loopback = is_loopback_or_unspecified_host(&parsed);

            return match origin {
                MediaOrigin::LocalProxy { port } => {
                    if !parsed.scheme().eq_ignore_ascii_case("http") {
                        return Err("LocalProxy target must use http://".into());
                    }
                    if host != "127.0.0.1" {
                        return Err("LocalProxy target host must be 127.0.0.1".into());
                    }
                    if parsed.port() != Some(*port) {
                        return Err(format!(
                            "LocalProxy target port {:?} does not match proxy port {port}",
                            parsed.port()
                        ));
                    }
                    if !parsed.path().starts_with("/v1/s/") {
                        return Err("LocalProxy target path must start with /v1/s/".into());
                    }
                    Ok(ValidatedTarget(trimmed.to_string()))
                }
                MediaOrigin::PluginProxy { port } => {
                    if !parsed.scheme().eq_ignore_ascii_case("http") {
                        return Err("PluginProxy target must use http://".into());
                    }
                    if host != "127.0.0.1" {
                        return Err("PluginProxy target host must be 127.0.0.1".into());
                    }
                    if parsed.port() != Some(*port) {
                        return Err(format!(
                            "PluginProxy target port {:?} does not match plugin proxy port {port}",
                            parsed.port()
                        ));
                    }
                    if !parsed.username().is_empty()
                        || parsed.password().is_some()
                        || parsed.query().is_some()
                        || parsed.fragment().is_some()
                    {
                        return Err(
                            "PluginProxy target must not contain userinfo, query, or fragment".into(),
                        );
                    }
                    if !parsed.path().starts_with("/v1/p/") {
                        return Err("PluginProxy target path must start with /v1/p/".into());
                    }
                    Ok(ValidatedTarget(trimmed.to_string()))
                }
                MediaOrigin::PluginSubtitle { .. } => {
                    Err("PluginSubtitle origin cannot load HTTP/HTTPS URLs".into())
                }
                MediaOrigin::UserProvided => {
                    if is_loopback {
                        return Err(
                            "Loopback / localhost HTTP URLs are disallowed for UserProvided origin"
                                .into(),
                        );
                    }
                    Ok(ValidatedTarget(trimmed.to_string()))
                }
                MediaOrigin::DrivembyRemote { allow_http, .. } => {
                    if is_loopback {
                        return Err("Remote Drivemby target cannot point to loopback/localhost".into());
                    }
                    if parsed.scheme().eq_ignore_ascii_case("http") && !allow_http {
                        return Err(
                            "Plain HTTP remote stream rejected (catalog requires HTTPS)".into(),
                        );
                    }
                    Ok(ValidatedTarget(trimmed.to_string()))
                }
                MediaOrigin::Plugin { .. } => {
                    if is_loopback {
                        return Err("Plugin target cannot point to loopback/localhost".into());
                    }
                    Ok(ValidatedTarget(trimmed.to_string()))
                }
                MediaOrigin::SmbMatched { .. } => {
                    Err("SmbMatched origin cannot load HTTP/HTTPS URLs".into())
                }
                MediaOrigin::LocalFolder { .. } => {
                    Err("LocalFolder origin cannot load HTTP/HTTPS URLs".into())
                }
            };
        }
    }

    // Reject single-colon mpv pseudo-protocols (`edl:...`, `av:...`, `fd:...`, `memory:...`)
    if let Some(colon) = trimmed.find(':') {
        let prefix = &trimmed[..colon];
        let is_windows_drive = prefix.len() == 1
            && prefix.as_bytes()[0].is_ascii_alphabetic()
            && matches!(trimmed.as_bytes().get(colon + 1), Some(b'\\' | b'/'));
        let is_extended_prefix = trimmed.starts_with(r"\\?\");
        if !is_windows_drive
            && !is_extended_prefix
            && !prefix.is_empty()
            && prefix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        {
            return Err(format!(
                "Unsupported or disallowed media target scheme '{prefix}:'"
            ));
        }
    }

    // Only `UserProvided`, `SmbMatched`, `PluginSubtitle`, and `LocalFolder` may load filesystem / UNC paths.
    match origin {
        MediaOrigin::UserProvided
        | MediaOrigin::SmbMatched { .. }
        | MediaOrigin::PluginSubtitle { .. }
        | MediaOrigin::LocalFolder { .. } => {}
        _ => {
            return Err(format!(
                "Origin {origin:?} is not permitted to access local or UNC filesystem paths"
            ));
        }
    }

    // Explicitly reject NT object namespace `\??\`, Win32 device namespace `\\.\`, and `\\?\GLOBALROOT`
    if trimmed.starts_with(r"\??\")
        || trimmed.starts_with("/??/")
        || trimmed.starts_with(r"\\.\")
        || trimmed.starts_with("//./")
    {
        return Err("Device/NT object namespace paths are disallowed".into());
    }

    validate_windows_fs_path(trimmed, origin)?;
    Ok(ValidatedTarget(trimmed.to_string()))
}

fn is_ipv6_unicast_link_local(ip: std::net::Ipv6Addr) -> bool {
    (ip.segments()[0] & 0xffc0) == 0xfe80
}

fn is_loopback_or_unspecified_host(url: &url::Url) -> bool {
    match url.host() {
        Some(url::Host::Ipv4(ip)) => {
            ip.is_loopback() || ip.is_unspecified() || ip.is_link_local()
        }
        Some(url::Host::Ipv6(ip)) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || is_ipv6_unicast_link_local(ip)
                || ip
                    .to_ipv4_mapped()
                    .is_some_and(|v4| v4.is_loopback() || v4.is_unspecified() || v4.is_link_local())
        }
        Some(url::Host::Domain(d)) => {
            let lower = d.trim_end_matches('.').to_ascii_lowercase();
            lower == "localhost" || lower.ends_with(".localhost")
        }
        None => true,
    }
}

fn validate_windows_fs_path(trimmed: &str, origin: &MediaOrigin) -> Result<(), String> {
    use std::path::{Component, Path, Prefix};

    let path = Path::new(trimmed);
    let mut comps = path.components();
    let Some(Component::Prefix(prefix_comp)) = comps.next() else {
        return Err("Relative paths and drive-relative paths are disallowed".into());
    };

    // Must be followed by RootDir (`C:\foo`, not `C:foo`)
    if !matches!(comps.next(), Some(Component::RootDir)) {
        return Err("Drive-relative paths (e.g. C:foo) are disallowed".into());
    }

    match prefix_comp.kind() {
        Prefix::Disk(_) | Prefix::VerbatimDisk(_) => {
            match origin {
                MediaOrigin::UserProvided => {}
                MediaOrigin::PluginSubtitle { root_dir } => {
                    let canon_root = std::fs::canonicalize(root_dir).map_err(|_| {
                        "PluginSubtitle root directory does not exist".to_string()
                    })?;
                    let canon_file = std::fs::canonicalize(path).map_err(|_| {
                        "PluginSubtitle file does not exist".to_string()
                    })?;
                    if !canon_file.starts_with(&canon_root) || !canon_file.is_file() {
                        return Err(
                            "PluginSubtitle path must be a regular file inside the controlled subtitles directory"
                                .into(),
                        );
                    }
                }
                MediaOrigin::LocalFolder { canonical_root, app_data_dir, .. } => {
                    let relative = path.strip_prefix(canonical_root)
                        .map_err(|_| "LocalFolder target must be inside the authorized folder root")?;
                    let segments: Vec<String> = relative.components().map(|component| {
                        component.as_os_str().to_str().map(str::to_owned)
                            .ok_or("LocalFolder target has an invalid path segment")
                    }).collect::<Result<_, _>>()?;
                    crate::sources::raw_files::resolve_local_folder_target(
                        canonical_root, app_data_dir, &segments, false,
                    ).map_err(|err| err.message)?;
                }
                _ => return Err("Only UserProvided, PluginSubtitle, or LocalFolder origin may load local disk paths".into()),
            }
        }
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
            let server_s = server
                .to_str()
                .ok_or_else(|| "UNC host is not valid UTF-8".to_string())?;
            let share_s = share
                .to_str()
                .ok_or_else(|| "UNC share is not valid UTF-8".to_string())?;
            if server_s.is_empty() || share_s.is_empty() {
                return Err("UNC path must specify both host and share".into());
            }
            if server_s.contains('@') || share_s.eq_ignore_ascii_case("IPC$") {
                return Err(
                    "UNC path contains disallowed '@' WebDAV syntax or IPC$ share".into(),
                );
            }
            match origin {
                MediaOrigin::UserProvided => {}
                MediaOrigin::SmbMatched {
                    host_norm,
                    share_norm,
                    ..
                } => {
                    if !eq_ordinal_ignore_case(server_s, host_norm)
                        || !eq_ordinal_ignore_case(share_s, share_norm)
                    {
                        return Err(
                            "UNC host/share does not match the authorized SmbMatched share".into(),
                        );
                    }
                }
                _ => return Err("Origin cannot access UNC paths".into()),
            }
        }
        Prefix::DeviceNS(_) | Prefix::Verbatim(_) => {
            return Err(
                "DeviceNS (\\\\.\\) and non-disk/non-UNC Verbatim (\\\\?\\GLOBALROOT) paths are disallowed"
                    .into(),
            );
        }
    }

    let mut has_leaf = false;
    for comp in comps {
        match comp {
            Component::Normal(os_seg) => {
                has_leaf = true;
                let seg = os_seg
                    .to_str()
                    .ok_or_else(|| "Path component is not valid UTF-8".to_string())?;
                if seg == "." || seg == ".." {
                    return Err("Relative '.' or '..' segment is disallowed in media paths".into());
                }
                if seg.contains(':') {
                    return Err("Alternate data streams (':') are disallowed in media paths".into());
                }
                if is_windows_dos_device_name(seg) {
                    return Err(format!("Reserved Windows device name '{seg}' is disallowed"));
                }
            }
            Component::ParentDir => {
                return Err("Parent directory traversal ('..') is disallowed".into());
            }
            Component::CurDir => {
                return Err("Relative '.' component is disallowed".into());
            }
            Component::RootDir | Component::Prefix(_) => {}
        }
    }

    if !has_leaf {
        return Err("Media path must point to a file".into());
    }
    Ok(())
}

fn infer_title_from_url(url: &str) -> String {
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    without_query
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(without_query)
        .to_string()
}

/// Pure, testable session state machine enforcing generation & `playlist_entry_id` isolation,
/// single-fire startup HUD semantics, and exactly-once `Ended` lifecycle emission (B2, B6).
#[derive(Debug, Default)]
pub struct SessionTracker {
    pub snapshot: PlayerSnapshot,
    current_entries: Option<std::ops::RangeInclusive<i64>>,
    active_entry_id: Option<i64>,
    file_loaded_for_gen: bool,
    playback_restarted_for_gen: bool,
    ended_emitted_for_gen: Option<u64>,
    video_params: Option<JsonValue>,
    video_target_params: Option<JsonValue>,
    audio_params: Option<JsonValue>,
    video_bitrate: Option<f64>,
}

impl SessionTracker {
    pub fn accepts_command(&self, expected_gen: Option<u64>) -> bool {
        match expected_gen {
            None => true,
            Some(g) => g == self.snapshot.generation,
        }
    }

    pub fn is_active_gen_current(&self) -> bool {
        self.active_entry_id.is_some()
    }

    /// Emit `PlayerLifecycle::Ended` at most ONCE for the current generation BEFORE state is cleared (B2).
    pub fn take_ended_if_needed(
        &mut self,
        reason: EndReason,
        error: Option<String>,
    ) -> Option<PlayerLifecycle> {
        let gen = self.snapshot.generation;
        if gen == 0 || self.ended_emitted_for_gen == Some(gen) {
            return None;
        }
        self.ended_emitted_for_gen = Some(gen);
        Some(PlayerLifecycle::Ended {
            gen,
            reason,
            last_pos: self.snapshot.position,
            duration: self.snapshot.duration,
            reached_file_loaded: self.file_loaded_for_gen,
            playback_restarted: self.playback_restarted_for_gen,
            error,
        })
    }

    /// Begin tracking a replacement already accepted by libmpv.
    /// Returns `(new_gen, optional_previous_gen_ended_event)` where `Ended` captures the old
    /// generation's final position BEFORE resetting the snapshot (B2).
    pub fn begin_load(
        &mut self,
        url: String,
        title: Option<String>,
        entry_id: i64,
    ) -> (u64, Option<PlayerLifecycle>) {
        let prev_ended = self.take_ended_if_needed(EndReason::Replaced, None);

        self.snapshot.generation += 1;
        let gen = self.snapshot.generation;
        let display_source = redact_display_source(&url);
        let resolved_title = title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| infer_title_from_url(&display_source));

        self.snapshot.media_id = Some(format!("gen-{gen}"));
        self.snapshot.title = Some(resolved_title);
        self.snapshot.source_url = Some(display_source);
        self.snapshot.phase = PlayerPhase::Loading;
        self.snapshot.position = 0.0;
        self.snapshot.duration = 0.0;
        self.snapshot.cache_duration = 0.0;
        self.snapshot.paused = false;
        self.snapshot.paused_for_cache = false;
        self.snapshot.hud_shown = false;
        self.snapshot.vo_configured = false;
        self.snapshot.current_vo = None;
        self.snapshot.hwdec_current = None;
        self.snapshot.seekable_ranges.clear();
        self.snapshot.chapters.clear();
        self.snapshot.tracks.clear();
        self.snapshot.selected_tracks = SelectedTracks::default();
        self.snapshot.media_spec = None;
        self.snapshot.error = None;

        self.active_entry_id = None;
        self.file_loaded_for_gen = false;
        self.playback_restarted_for_gen = false;
        self.ended_emitted_for_gen = None;
        self.current_entries = Some(entry_id..=entry_id);
        self.video_params = None;
        self.video_target_params = None;
        self.audio_params = None;
        self.video_bitrate = None;

        (gen, prev_ended)
    }

    /// Handle a START_FILE event only for entries associated with the latest load.
    pub fn on_start_file(&mut self, playlist_entry_id: i64) -> bool {
        if !self
            .current_entries
            .as_ref()
            .is_some_and(|entries| entries.contains(&playlist_entry_id))
        {
            return false;
        }
        self.active_entry_id = Some(playlist_entry_id);
        self.file_loaded_for_gen = false;
        self.playback_restarted_for_gen = false;
        self.snapshot.phase = PlayerPhase::Loading;
        true
    }

    /// Handle `MPV_EVENT_FILE_LOADED`.
    pub fn on_file_loaded(&mut self) -> bool {
        if !self.is_active_gen_current() {
            return false;
        }
        self.file_loaded_for_gen = true;
        if self.snapshot.paused_for_cache {
            self.snapshot.phase = PlayerPhase::Buffering;
        } else if self.snapshot.paused {
            self.snapshot.phase = PlayerPhase::Paused;
        } else {
            self.snapshot.phase = PlayerPhase::Playing;
        }
        self.maybe_trigger_hud();
        true
    }

    /// Handle `MPV_EVENT_PLAYBACK_RESTART`.
    ///
    /// Returns `true` if `hud_shown` transitioned from `false` -> `true` (or phase updated).
    pub fn on_playback_restart(&mut self) -> bool {
        if !self.is_active_gen_current() || !self.file_loaded_for_gen {
            return false;
        }
        let mut changed = false;
        self.playback_restarted_for_gen = true;
        if self.maybe_trigger_hud() {
            changed = true;
        }
        if !self.snapshot.paused
            && !self.snapshot.paused_for_cache
            && self.snapshot.phase != PlayerPhase::Playing
        {
            self.snapshot.phase = PlayerPhase::Playing;
            changed = true;
        }
        changed
    }

    /// Handle `vo-configured` property updates.
    pub fn on_vo_configured(&mut self, configured: bool) -> bool {
        let mut changed = self.snapshot.vo_configured != configured;
        self.snapshot.vo_configured = configured;
        if configured && self.maybe_trigger_hud() {
            changed = true;
        }
        changed
    }

    /// First-frame HUD condition:
    /// `file_loaded_for_gen && vo_configured && playback_restarted_for_gen && !hud_shown`.
    fn maybe_trigger_hud(&mut self) -> bool {
        if self.is_active_gen_current()
            && self.file_loaded_for_gen
            && self.snapshot.vo_configured
            && self.playback_restarted_for_gen
            && !self.snapshot.hud_shown
        {
            self.snapshot.hud_shown = true;
            return true;
        }
        false
    }

    /// Handle `eof-reached` property updates (`keep-open=yes` normal playback completion, L6).
    pub fn on_eof_reached(&mut self, eof: bool) -> (bool, Option<PlayerLifecycle>) {
        if !self.is_active_gen_current() {
            return (false, None);
        }
        if eof && self.file_loaded_for_gen {
            self.snapshot.phase = PlayerPhase::Ended;
            self.snapshot.paused = true;
            let ended = self.take_ended_if_needed(EndReason::Eof, None);
            (true, ended)
        } else if !eof && self.snapshot.phase == PlayerPhase::Ended {
            self.snapshot.phase = if self.snapshot.paused {
                PlayerPhase::Paused
            } else {
                PlayerPhase::Playing
            };
            (true, None)
        } else {
            (false, None)
        }
    }

    /// Handle `MPV_EVENT_END_FILE`.
    ///
    /// - `STOP` is NEVER an error and NEVER `Ended`.
    /// - `EOF` and `ERROR` only apply if `playlist_entry_id` belongs to the current generation.
    pub fn on_end_file(
        &mut self,
        playlist_entry_id: i64,
        reason: i32,
        error_code: i32,
        error_msg: Option<String>,
    ) -> (bool, Option<PlayerLifecycle>) {
        if self.active_entry_id != Some(playlist_entry_id) {
            return (false, None);
        }
        self.active_entry_id = None;

        if reason == MPV_END_FILE_REASON_STOP {
            let ended = self.on_stop_requested();
            return (true, ended);
        }

        match reason {
            MPV_END_FILE_REASON_EOF => {
                self.snapshot.phase = PlayerPhase::Ended;
                self.snapshot.paused = true;
                self.snapshot.paused_for_cache = false;
                let ended = self.take_ended_if_needed(EndReason::Eof, None);
                (true, ended)
            }
            MPV_END_FILE_REASON_ERROR => {
                let err_str = error_msg
                    .unwrap_or_else(|| format!("Playback failed (code {error_code})"));
                self.snapshot.phase = PlayerPhase::Error;
                self.snapshot.paused = true;
                self.snapshot.paused_for_cache = false;
                self.snapshot.error = Some(err_str.clone());
                let ended = self.take_ended_if_needed(EndReason::Error, Some(err_str));
                (true, ended)
            }
            _ => (false, None),
        }
    }

    /// Reset transient playback state when explicitly stopped (e.g. closing player window).
    /// Captures and returns `PlayerLifecycle::Ended` BEFORE zeroing `position` (B2).
    pub fn on_stop_requested(&mut self) -> Option<PlayerLifecycle> {
        let ended = self.take_ended_if_needed(EndReason::Stop, None);
        self.snapshot.phase = PlayerPhase::Idle;
        self.snapshot.paused = true;
        self.snapshot.paused_for_cache = false;
        self.snapshot.position = 0.0;
        self.snapshot.duration = 0.0;
        self.snapshot.cache_duration = 0.0;
        self.snapshot.hud_shown = false;
        self.snapshot.seekable_ranges.clear();
        self.snapshot.chapters.clear();
        self.snapshot.tracks.clear();
        self.snapshot.selected_tracks = SelectedTracks::default();
        self.snapshot.media_spec = None;
        self.video_params = None;
        self.video_target_params = None;
        self.audio_params = None;
        self.video_bitrate = None;
        self.snapshot.error = None;
        self.active_entry_id = None;
        self.current_entries = None;
        self.file_loaded_for_gen = false;
        self.playback_restarted_for_gen = false;
        ended
    }

    pub fn update_video_params(&mut self, val: Option<JsonValue>) {
        self.video_params = val;
        self.rebuild_media_spec();
    }

    pub fn update_video_target_params(&mut self, val: Option<JsonValue>) {
        self.video_target_params = val;
        self.rebuild_media_spec();
    }

    pub fn update_audio_params(&mut self, val: Option<JsonValue>) {
        self.audio_params = val;
        self.rebuild_media_spec();
    }

    pub fn update_video_bitrate(&mut self, bps: Option<f64>) {
        self.video_bitrate = bps;
        self.rebuild_media_spec();
    }

    pub fn update_hwdec_current(&mut self, hwdec: Option<String>) {
        let normalized = hwdec.filter(|s| !s.is_empty() && s != "no");
        self.snapshot.hwdec_current = normalized;
        self.rebuild_media_spec();
    }

    pub fn update_track_list(&mut self, val: Option<JsonValue>) {
        let mut tracks = Vec::new();
        let mut selected = SelectedTracks::default();

        if let Some(JsonValue::Array(arr)) = val {
            for item in arr {
                let Some(obj) = item.as_object() else {
                    continue;
                };
                let id = obj.get("id").and_then(JsonValue::as_i64).unwrap_or(0);
                let kind = obj
                    .get("type")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("video")
                    .to_string();
                let mapped_kind = match kind.as_str() {
                    "sub" => "subtitle".to_string(),
                    other => other.to_string(),
                };
                let title = obj
                    .get("title")
                    .and_then(JsonValue::as_str)
                    .map(ToString::to_string);
                let lang = obj
                    .get("lang")
                    .and_then(JsonValue::as_str)
                    .map(ToString::to_string);
                let codec = obj
                    .get("codec")
                    .and_then(JsonValue::as_str)
                    .map(ToString::to_string);
                let channels = obj
                    .get("demux-channels")
                    .and_then(JsonValue::as_str)
                    .map(ToString::to_string)
                    .or_else(|| {
                        obj.get("demux-channel-count")
                            .and_then(JsonValue::as_u64)
                            .map(format_channel_count)
                    });
                let is_default = obj
                    .get("default")
                    .and_then(JsonValue::as_bool)
                    .unwrap_or(false);
                let is_external = obj
                    .get("external")
                    .and_then(JsonValue::as_bool)
                    .unwrap_or(false);
                let is_selected = obj
                    .get("selected")
                    .and_then(JsonValue::as_bool)
                    .unwrap_or(false);

                if is_selected {
                    match mapped_kind.as_str() {
                        "video" => selected.video_id = Some(id),
                        "audio" => selected.audio_id = Some(id),
                        "subtitle" => {
                            if selected.primary_subtitle_id.is_none() {
                                selected.primary_subtitle_id = Some(id);
                            } else if selected.secondary_subtitle_id.is_none() {
                                selected.secondary_subtitle_id = Some(id);
                            }
                        }
                        _ => {}
                    }
                }

                tracks.push(TrackInfo {
                    id,
                    kind: mapped_kind,
                    title,
                    lang,
                    codec,
                    channels,
                    is_default,
                    is_external,
                });
            }
        }

        self.snapshot.tracks = tracks;
        self.snapshot.selected_tracks = selected;
        self.rebuild_media_spec();
    }

    pub fn update_chapter_list(&mut self, val: Option<JsonValue>) {
        let mut chapters = Vec::new();
        if let Some(JsonValue::Array(arr)) = val {
            for (idx, item) in arr.iter().enumerate() {
                let Some(obj) = item.as_object() else {
                    continue;
                };
                let start = obj.get("time").and_then(JsonValue::as_f64).unwrap_or(0.0);
                let title = obj
                    .get("title")
                    .and_then(JsonValue::as_str)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| format!("Chapter {}", idx + 1));
                chapters.push(ChapterInfo {
                    id: format!("ch-{idx}"),
                    title,
                    start,
                    end: None,
                });
            }
        }
        for idx in 0..chapters.len().saturating_sub(1) {
            chapters[idx].end = Some(chapters[idx + 1].start);
        }
        self.snapshot.chapters = chapters;
    }

    pub fn update_demuxer_cache_state(&mut self, val: Option<JsonValue>) {
        let mut ranges = Vec::new();
        if let Some(JsonValue::Object(obj)) = val {
            if let Some(JsonValue::Array(arr)) = obj.get("seekable-ranges") {
                for item in arr {
                    if let Some(ro) = item.as_object() {
                        if let (Some(start), Some(end)) = (
                            ro.get("start").and_then(JsonValue::as_f64),
                            ro.get("end").and_then(JsonValue::as_f64),
                        ) {
                            ranges.push(SeekableRange { start, end });
                        }
                    }
                }
            }
            if let Some(dur) = obj.get("cache-duration").and_then(JsonValue::as_f64) {
                if dur.is_finite() && dur >= 0.0 {
                    self.snapshot.cache_duration = dur;
                }
            }
        }
        self.snapshot.seekable_ranges = ranges;
    }

    fn rebuild_media_spec(&mut self) {
        let vp = self.video_params.as_ref().and_then(JsonValue::as_object);
        let vtp = self
            .video_target_params
            .as_ref()
            .and_then(JsonValue::as_object);
        let ap = self.audio_params.as_ref().and_then(JsonValue::as_object);

        if vp.is_none() && ap.is_none() && self.snapshot.tracks.is_empty() {
            self.snapshot.media_spec = None;
            return;
        }

        let width = vp
            .and_then(|m| m.get("w").or_else(|| m.get("dw")))
            .and_then(JsonValue::as_u64)
            .map(|v| v as u32);
        let height = vp
            .and_then(|m| m.get("h").or_else(|| m.get("dh")))
            .and_then(JsonValue::as_u64)
            .map(|v| v as u32);
        let resolution_label = match (width, height) {
            (Some(w), Some(h)) if w >= 3800 || h >= 2000 => Some("4K".to_string()),
            (_, Some(h)) if h >= 1400 => Some("1440p".to_string()),
            (_, Some(h)) if h >= 1000 => Some("1080p".to_string()),
            (_, Some(h)) if h >= 700 => Some("720p".to_string()),
            (_, Some(h)) if h > 0 => Some(format!("{h}p")),
            _ => None,
        };

        let colormatrix = vp
            .and_then(|m| m.get("colormatrix"))
            .and_then(JsonValue::as_str)
            .unwrap_or("");
        let gamma = vp
            .and_then(|m| m.get("gamma"))
            .and_then(JsonValue::as_str)
            .unwrap_or("");
        let target_gamma = vtp
            .and_then(|m| m.get("gamma"))
            .and_then(JsonValue::as_str)
            .unwrap_or("");

        let (dynamic_range, dolby_vision_profile) = if colormatrix
            .eq_ignore_ascii_case("dolbyvision")
        {
            (Some("DV".to_string()), Some("DV".to_string()))
        } else if gamma.eq_ignore_ascii_case("pq") || target_gamma.eq_ignore_ascii_case("pq") {
            (Some("HDR10".to_string()), None)
        } else if gamma.eq_ignore_ascii_case("hlg") || target_gamma.eq_ignore_ascii_case("hlg") {
            (Some("HLG".to_string()), None)
        } else if vp.is_some() {
            (Some("SDR".to_string()), None)
        } else {
            (None, None)
        };

        let selected_video = self.snapshot.selected_tracks.video_id.and_then(|id| {
            self.snapshot
                .tracks
                .iter()
                .find(|t| t.kind == "video" && t.id == id)
        });
        let selected_audio = self.snapshot.selected_tracks.audio_id.and_then(|id| {
            self.snapshot
                .tracks
                .iter()
                .find(|t| t.kind == "audio" && t.id == id)
        });

        let video_codec = selected_video
            .and_then(|t| t.codec.as_deref())
            .map(normalize_codec_label);
        let bit_depth = vp.and_then(|m| {
            let hw_fmt = m.get("hw-pixelformat").and_then(JsonValue::as_str);
            let sw_fmt = m.get("pixelformat").and_then(JsonValue::as_str);
            hw_fmt
                .and_then(infer_bit_depth)
                .or_else(|| sw_fmt.and_then(infer_bit_depth))
        });
        let bitrate_kbps = self
            .video_bitrate
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|bps| (bps / 1000.0).round() as u32);

        let audio_codec = selected_audio
            .and_then(|t| t.codec.as_deref())
            .map(normalize_codec_label);
        let audio_channels = ap
            .and_then(|m| m.get("channels").and_then(JsonValue::as_str))
            .map(ToString::to_string)
            .or_else(|| {
                ap.and_then(|m| m.get("channel-count").and_then(JsonValue::as_u64))
                    .map(format_channel_count)
            })
            .or_else(|| selected_audio.and_then(|t| t.channels.clone()));
        let is_atmos = selected_audio
            .and_then(|t| t.title.as_deref())
            .map(|t| t.to_ascii_lowercase().contains("atmos"))
            .unwrap_or(false);

        self.snapshot.media_spec = Some(MediaSpec {
            resolution_label,
            width,
            height,
            dynamic_range,
            dolby_vision_profile,
            video_codec,
            bit_depth,
            fps: None,
            bitrate_kbps,
            audio_codec,
            audio_channels,
            is_atmos,
            hwdec: self.snapshot.hwdec_current.clone(),
        });
    }
}

fn format_channel_count(count: u64) -> String {
    match count {
        1 => "1.0".to_string(),
        2 => "2.0".to_string(),
        6 => "5.1".to_string(),
        8 => "7.1".to_string(),
        n => format!("{n}ch"),
    }
}

fn normalize_codec_label(raw: &str) -> String {
    match raw.to_ascii_lowercase().as_str() {
        "hevc" | "h265" => "HEVC".to_string(),
        "h264" | "avc" => "H.264".to_string(),
        "av1" => "AV1".to_string(),
        "vp9" => "VP9".to_string(),
        "eac3" => "DD+".to_string(),
        "ac3" => "DD".to_string(),
        "truehd" => "TrueHD".to_string(),
        "dts" => "DTS".to_string(),
        "aac" => "AAC".to_string(),
        "flac" => "FLAC".to_string(),
        "opus" => "Opus".to_string(),
        other => other.to_ascii_uppercase(),
    }
}

fn infer_bit_depth(pixfmt: &str) -> Option<u8> {
    let lower = pixfmt.to_ascii_lowercase();
    // Ignore hardware surface wrappers that do not encode bit depth.
    if matches!(
        lower.as_str(),
        "d3d11" | "dxva2_vld" | "cuda" | "vaapi" | "vulkan" | "videotoolbox" | "drm_prime"
    ) {
        return None;
    }

    // Exact common 8-bit formats first (notably `nv12`, which contains "12" as chroma subsampling, not 12-bit!).
    if matches!(
        lower.as_str(),
        "nv12"
            | "nv21"
            | "yuv420p"
            | "yuvj420p"
            | "yuv422p"
            | "yuvj422p"
            | "yuv444p"
            | "yuvj444p"
            | "uyvy422"
            | "yuyv422"
            | "bgr0"
            | "rgb0"
            | "bgra"
            | "rgba"
            | "rgb24"
            | "bgr24"
    ) {
        return Some(8);
    }

    if lower.starts_with("p010")
        || lower.starts_with("p210")
        || lower.starts_with("y210")
        || lower.starts_with("xv30")
        || lower.contains("p10")
        || lower.ends_with("10le")
        || lower.ends_with("10be")
    {
        return Some(10);
    }

    if lower.starts_with("p012")
        || lower.starts_with("p212")
        || lower.starts_with("y212")
        || lower.contains("p12")
        || lower.ends_with("12le")
        || lower.ends_with("12be")
    {
        return Some(12);
    }

    if lower.starts_with("p016")
        || lower.starts_with("p216")
        || lower.contains("p16")
        || lower.ends_with("16le")
        || lower.ends_with("16be")
    {
        return Some(16);
    }

    None
}

/// Pure snapshot throttling & deduplication gate (extracted for deterministic L6 unit testing).
#[derive(Debug)]
pub struct SnapshotThrottleGate {
    min_interval: Duration,
    last_sent: Instant,
    last_emitted: Option<PlayerSnapshot>,
}

impl SnapshotThrottleGate {
    pub fn new(min_interval: Duration, now: Instant) -> Self {
        Self {
            min_interval,
            last_sent: now - min_interval,
            last_emitted: None,
        }
    }

    pub fn should_emit(
        &mut self,
        now: Instant,
        dirty: bool,
        force_immediate: bool,
        current: &PlayerSnapshot,
    ) -> bool {
        if !dirty {
            return false;
        }
        if !force_immediate && now.saturating_duration_since(self.last_sent) < self.min_interval {
            return false;
        }
        if self.last_emitted.as_ref() == Some(current) {
            return false;
        }
        self.last_sent = now;
        self.last_emitted = Some(current.clone());
        true
    }

    pub fn remaining(&self, now: Instant) -> Duration {
        self.min_interval
            .saturating_sub(now.saturating_duration_since(self.last_sent))
    }
}

fn emit_lifecycle(
    lifecycle_tx: &Option<tokio::sync::mpsc::Sender<PlayerLifecycle>>,
    event: PlayerLifecycle,
) {
    if let Some(tx) = lifecycle_tx {
        // B2: NEVER block the mpv-actor thread.
        if let Err(err) = tx.try_send(event) {
            warn!(error = %err, "Dropped PlayerLifecycle event (coordinator channel full or closed)");
        }
    }
}

/// RAII guard guaranteeing `WakeHandle::invalidate()`, `mpv_terminate_destroy`, and
/// `alive`/`terminated` status updates + watch notification execute even if initialization
/// or the actor loop unwinds via panic (L1, L2).
struct MpvLifecycleGuard {
    api: &'static MpvApi,
    handle: *mut MpvHandle,
    wake: WakeHandle,
    alive: Arc<AtomicBool>,
    terminated: Arc<AtomicBool>,
    terminated_tx: tokio::sync::watch::Sender<bool>,
}

impl Drop for MpvLifecycleGuard {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::SeqCst);
        self.wake.invalidate();
        info!("Invalidated WakeHandle; calling mpv_terminate_destroy on mpv-actor thread");
        unsafe {
            self.api.terminate_destroy(self.handle);
        }
        self.terminated.store(true, Ordering::SeqCst);
        let _ = self.terminated_tx.send(true);
        info!("mpv_terminate_destroy completed cleanly");
    }
}

/// Core `mpv-actor` thread entry point.
#[allow(clippy::too_many_arguments)]
fn run_actor_thread(
    wid: i64,
    resource_dir: Option<PathBuf>,
    cmd_rx: Receiver<ActorCommand>,
    init_tx: crossbeam_channel::Sender<Result<WakeHandle, SpawnError>>,
    broadcaster: Arc<EventBroadcaster>,
    title_callback: Arc<dyn Fn(String) + Send + Sync>,
    lifecycle_tx: Option<tokio::sync::mpsc::Sender<PlayerLifecycle>>,
    alive: Arc<AtomicBool>,
    terminated: Arc<AtomicBool>,
    terminated_tx: tokio::sync::watch::Sender<bool>,
    inject_init_panic: bool,
) {
    let api = match MpvApi::load(resource_dir.as_deref()) {
        Ok(api) => api,
        Err(err) => {
            alive.store(false, Ordering::SeqCst);
            terminated.store(true, Ordering::SeqCst);
            let _ = terminated_tx.send(true);
            error!(error = %err, "Failed to load libmpv-2.dll");
            let _ = init_tx.send(Err(SpawnError {
                message: err.to_string(),
                terminated: true,
            }));
            return;
        }
    };

    let handle = match api.create() {
        Ok(h) => h,
        Err(err) => {
            alive.store(false, Ordering::SeqCst);
            terminated.store(true, Ordering::SeqCst);
            let _ = terminated_tx.send(true);
            error!(error = %err, "mpv_create failed");
            let _ = init_tx.send(Err(SpawnError {
                message: err.to_string(),
                terminated: true,
            }));
            return;
        }
    };

    // L2: Create MpvLifecycleGuard IMMEDIATELY after `mpv_create`, BEFORE `configure_and_initialize`,
    // and wrap initialization in `catch_unwind` so panics still guarantee `mpv_terminate_destroy`.
    let wake = WakeHandle::new(api, handle);
    let lifecycle_guard = MpvLifecycleGuard {
        api,
        handle,
        wake: wake.clone(),
        alive: alive.clone(),
        terminated: terminated.clone(),
        terminated_tx: terminated_tx.clone(),
    };

    let init_res = catch_unwind(AssertUnwindSafe(|| {
        if inject_init_panic {
            panic!("injected mpv initialization panic (L2 test)");
        }
        configure_and_initialize(api, handle, wid)
    }));

    match init_res {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            error!(error = %err, "mpv initialization failed; dropping lifecycle guard");
            drop(lifecycle_guard);
            let _ = init_tx.send(Err(SpawnError {
                message: err.to_string(),
                terminated: terminated.load(Ordering::SeqCst),
            }));
            return;
        }
        Err(_) => {
            error!("Panic caught during mpv initialization; dropping lifecycle guard");
            drop(lifecycle_guard);
            let _ = init_tx.send(Err(SpawnError {
                message: "Panic occurred during mpv initialization".to_string(),
                terminated: terminated.load(Ordering::SeqCst),
            }));
            return;
        }
    }

    if init_tx.send(Ok(wake)).is_err() {
        drop(lifecycle_guard);
        return;
    }

    let mut shutdown_reply: Option<oneshot::Sender<()>> = None;
    let mut tracker = SessionTracker::default();

    let loop_res = catch_unwind(AssertUnwindSafe(|| {
        run_actor_event_loop(
            api,
            handle,
            wid,
            &cmd_rx,
            &broadcaster,
            &title_callback,
            &lifecycle_tx,
            &mut tracker,
            &mut shutdown_reply,
        );
    }));

    let panicked = loop_res.is_err();
    if panicked {
        error!("Panic caught inside mpv-actor loop; running guaranteed mpv_terminate_destroy teardown");
    }

    // Emit final `Ended` for any active generation on shutdown or abnormal exit (B2).
    let final_reason = if panicked {
        EndReason::Error
    } else {
        EndReason::Shutdown
    };
    let final_err = if panicked {
        Some("mpv-actor thread panicked".to_string())
    } else {
        None
    };
    if let Some(ended) = tracker.take_ended_if_needed(final_reason, final_err) {
        emit_lifecycle(&lifecycle_tx, ended);
    }
    emit_lifecycle(
        &lifecycle_tx,
        PlayerLifecycle::ActorExited {
            last_gen: tracker.snapshot.generation,
        },
    );

    // Guaranteed teardown via RAII drop BEFORE signalling shutdown completion.
    drop(lifecycle_guard);

    if let Some(tx) = shutdown_reply {
        let _ = tx.send(());
    }
}

#[allow(clippy::too_many_arguments)]
fn run_actor_event_loop(
    api: &'static MpvApi,
    handle: *mut MpvHandle,
    wid: i64,
    cmd_rx: &Receiver<ActorCommand>,
    broadcaster: &Arc<EventBroadcaster>,
    title_callback: &Arc<dyn Fn(String) + Send + Sync>,
    lifecycle_tx: &Option<tokio::sync::mpsc::Sender<PlayerLifecycle>>,
    tracker: &mut SessionTracker,
    shutdown_reply: &mut Option<oneshot::Sender<()>>,
) {
    let now = Instant::now();
    let mut last_tick_sent = now - TICK_MIN_INTERVAL;
    let mut last_lifecycle_progress_sent = now - LIFECYCLE_PROGRESS_MIN_INTERVAL;
    let mut snapshot_gate = SnapshotThrottleGate::new(SNAPSHOT_THROTTLE_INTERVAL, now);
    let mut tick_dirty = false;
    let mut tick_force_immediate = false;
    let mut snapshot_dirty = false;
    let mut snapshot_force_immediate = false;
    let mut lifecycle_progress_dirty = false;
    let mut lifecycle_progress_immediate = false;
    let mut should_exit = false;

    info!(wid, "mpv-actor loop started");

    while !should_exit {
        // 1. Drain all queued commands before sleeping in mpv_wait_event.
        loop {
            let cmd = match cmd_rx.try_recv() {
                Ok(cmd) => cmd,
                Err(crossbeam_channel::TryRecvError::Empty) => break,
                Err(crossbeam_channel::TryRecvError::Disconnected) => {
                    should_exit = true;
                    break;
                }
            };
            match cmd {
                ActorCommand::LoadMedia {
                    url,
                    origin,
                    title,
                    user_agent,
                    referrer,
                    headers,
                    start_secs,
                    sub_files,
                    reply,
                } => {
                    let validated_main = match validate_media_target(&url, &origin) {
                        Ok(v) => v,
                        Err(err) => {
                            let _ = reply.send(Err(err));
                            continue;
                        }
                    };
                    let mut validated_subs = Vec::with_capacity(sub_files.len());
                    let mut sub_err = None;
                    for (sub_raw, sub_origin) in &sub_files {
                        match validate_media_target(sub_raw, sub_origin) {
                            Ok(v) => validated_subs.push(v),
                            Err(err) => {
                                sub_err = Some(err);
                                break;
                            }
                        }
                    }
                    if let Some(err) = sub_err {
                        let _ = reply.send(Err(err));
                        continue;
                    }

                    let ref_policy = match origin {
                        MediaOrigin::UserProvided => ReferencePolicy::AllowAll,
                        MediaOrigin::PluginProxy { .. } => ReferencePolicy::PluginProxyHls,
                        _ => ReferencePolicy::BlockAll,
                    };
                    let load_result = unsafe {
                        api.loadfile(
                            handle,
                            &validated_main,
                            user_agent.as_deref(),
                            referrer.as_deref(),
                            &headers,
                            start_secs,
                            &validated_subs,
                            ref_policy,
                        )
                    };
                    match load_result {
                        Ok(entry_id) => {
                            let (gen, prev_ended) = tracker.begin_load(
                                validated_main.as_str().to_string(),
                                title,
                                entry_id,
                            );
                            if let Some(ended) = prev_ended {
                                emit_lifecycle(lifecycle_tx, ended);
                            }
                            emit_lifecycle(lifecycle_tx, PlayerLifecycle::Started { gen });

                            // A player held open at EOF must resume when a new file is loaded.
                            let _ = unsafe { api.set_property_flag(handle, "pause", false) };
                            if let Some(t) = tracker.snapshot.title.clone() {
                                title_callback(t);
                            }
                            info!(
                                gen,
                                url = %sanitize_log_message(validated_main.as_str()),
                                "Dispatched loadfile to libmpv"
                            );
                            snapshot_dirty = true;
                            snapshot_force_immediate = true;
                            let _ = reply.send(Ok(tracker.snapshot.clone()));
                        }
                        Err(err) => {
                            // §5.3: Load failure preserves the existing generation intact.
                            let _ = reply.send(Err(err.to_string()));
                        }
                    }
                }
                ActorCommand::TogglePause {
                    expected_gen,
                    reply,
                } => {
                    if !tracker.accepts_command(expected_gen) {
                        debug!(
                            expected = ?expected_gen,
                            current = tracker.snapshot.generation,
                            "Dropped stale TogglePause command"
                        );
                        let _ = reply.send(Ok(tracker.snapshot.clone()));
                        continue;
                    }
                    if tracker.snapshot.phase == PlayerPhase::Idle {
                        let _ = reply.send(Ok(tracker.snapshot.clone()));
                        continue;
                    }
                    let next_paused = !tracker.snapshot.paused;
                    match unsafe { api.set_property_flag(handle, "pause", next_paused) } {
                        Ok(()) => {
                            tracker.snapshot.paused = next_paused;
                            if tracker.file_loaded_for_gen && !tracker.snapshot.paused_for_cache {
                                tracker.snapshot.phase = if next_paused {
                                    PlayerPhase::Paused
                                } else {
                                    PlayerPhase::Playing
                                };
                            }
                            tick_dirty = true;
                            tick_force_immediate = true;
                            snapshot_dirty = true;
                            snapshot_force_immediate = true;
                            lifecycle_progress_dirty = true;
                            lifecycle_progress_immediate = true;
                            let _ = reply.send(Ok(tracker.snapshot.clone()));
                        }
                        Err(err) => {
                            let _ = reply.send(Err(err.to_string()));
                        }
                    }
                }
                ActorCommand::Seek {
                    expected_gen,
                    position,
                    reply,
                } => {
                    if !tracker.accepts_command(expected_gen) {
                        debug!(
                            expected = ?expected_gen,
                            current = tracker.snapshot.generation,
                            "Dropped stale Seek command"
                        );
                        let _ = reply.send(Ok(tracker.snapshot.clone()));
                        continue;
                    }
                    if !tracker.file_loaded_for_gen {
                        let _ = reply.send(Err("Media is not ready to seek".into()));
                        continue;
                    }
                    let clamped = if tracker.snapshot.duration > 0.0 {
                        position.clamp(0.0, tracker.snapshot.duration)
                    } else {
                        position.max(0.0)
                    };
                    let pos_str = format!("{clamped:.3}");
                    match unsafe { api.command(handle, &["seek", &pos_str, "absolute"]) } {
                        Ok(()) => {
                            tracker.snapshot.position = clamped;
                            tick_dirty = true;
                            tick_force_immediate = true;
                            emit_lifecycle(
                                lifecycle_tx,
                                PlayerLifecycle::Seeked {
                                    gen: tracker.snapshot.generation,
                                    pos: clamped,
                                },
                            );
                            let _ = reply.send(Ok(tracker.snapshot.clone()));
                        }
                        Err(err) => {
                            let _ = reply.send(Err(err.to_string()));
                        }
                    }
                }
                ActorCommand::SetVolume {
                    expected_gen,
                    volume,
                    reply,
                } => {
                    if !tracker.accepts_command(expected_gen) {
                        let _ = reply.send(Ok(tracker.snapshot.clone()));
                        continue;
                    }
                    let clamped = volume.min(100);
                    let res = unsafe { api.set_property_f64(handle, "volume", f64::from(clamped)) };
                    match res {
                        Ok(()) => {
                            tracker.snapshot.volume = clamped;
                            tracker.snapshot.muted = clamped == 0;
                            let _ = unsafe { api.set_property_flag(handle, "mute", clamped == 0) };
                            snapshot_dirty = true;
                            snapshot_force_immediate = true;
                            let _ = reply.send(Ok(tracker.snapshot.clone()));
                        }
                        Err(err) => {
                            let _ = reply.send(Err(err.to_string()));
                        }
                    }
                }
                ActorCommand::SetRate {
                    expected_gen,
                    rate,
                    reply,
                } => {
                    if !tracker.accepts_command(expected_gen) {
                        let _ = reply.send(Ok(tracker.snapshot.clone()));
                        continue;
                    }
                    let clamped = rate.clamp(0.25, 4.0);
                    match unsafe { api.set_property_f64(handle, "speed", clamped) } {
                        Ok(()) => {
                            tracker.snapshot.rate = clamped;
                            snapshot_dirty = true;
                            snapshot_force_immediate = true;
                            let _ = reply.send(Ok(tracker.snapshot.clone()));
                        }
                        Err(err) => {
                            let _ = reply.send(Err(err.to_string()));
                        }
                    }
                }
                ActorCommand::AddSubtitle {
                    expected_gen,
                    path,
                    origin,
                    title,
                    lang,
                    reply,
                } => {
                    if tracker.snapshot.generation != expected_gen || tracker.snapshot.phase == PlayerPhase::Idle {
                        let _ = reply.send(Err(
                            "Playback generation changed before subtitle could be attached".into(),
                        ));
                        continue;
                    }
                    let validated = match validate_media_target(&path, &origin) {
                        Ok(v) => v,
                        Err(e) => {
                            let _ = reply.send(Err(e));
                            continue;
                        }
                    };
                    let title_s = title.unwrap_or_default();
                    let lang_s = lang.unwrap_or_default();
                    let mut args: Vec<&str> = vec!["sub-add", validated.as_str(), "select"];
                    if !title_s.is_empty() || !lang_s.is_empty() {
                        args.push(title_s.as_str());
                    }
                    if !lang_s.is_empty() {
                        args.push(lang_s.as_str());
                    }
                    let res = unsafe { api.command(handle, &args) }
                        .map_err(|e| format!("libmpv sub-add failed: {e}"));
                    let _ = reply.send(res);
                }
                ActorCommand::Stop { reply } => {
                    let res = unsafe { api.command(handle, &["stop"]) };
                    // B2: Emit `Ended(Stop)` with final position BEFORE zeroing snapshot!
                    if let Some(ended) = tracker.on_stop_requested() {
                        emit_lifecycle(lifecycle_tx, ended);
                    }
                    snapshot_dirty = true;
                    snapshot_force_immediate = true;
                    if let Some(tx) = reply {
                        match res {
                            Ok(()) => {
                                let _ = tx.send(Ok(tracker.snapshot.clone()));
                            }
                            Err(err) => {
                                let _ = tx.send(Err(err.to_string()));
                            }
                        }
                    }
                }
                ActorCommand::GetSnapshot { reply } => {
                    let _ = reply.send(tracker.snapshot.clone());
                }
                ActorCommand::Attach {
                    channel,
                    window_state,
                    reply,
                } => {
                    broadcaster.subscribe(channel, tracker.snapshot.clone(), window_state);
                    let _ = reply.send(tracker.snapshot.clone());
                }
                ActorCommand::SyncFullscreenFlag { fullscreen } => {
                    if tracker.snapshot.fullscreen != fullscreen {
                        tracker.snapshot.fullscreen = fullscreen;
                        snapshot_dirty = true;
                        snapshot_force_immediate = true;
                    }
                }
                ActorCommand::Shutdown { terminated } => {
                    info!("mpv-actor received Shutdown command");
                    *shutdown_reply = Some(terminated);
                    should_exit = true;
                    break;
                }
                #[cfg(test)]
                ActorCommand::ForcePanicForTest => {
                    panic!("injected mpv-actor event-loop panic (L6 test)");
                }
            }
        }

        if should_exit {
            break;
        }

        // 2. Emit coalesced/throttled Snapshot, Tick, and <=1Hz Lifecycle Progress events.
        let now = Instant::now();
        if snapshot_dirty {
            let emitted = snapshot_gate.should_emit(
                now,
                true,
                snapshot_force_immediate,
                &tracker.snapshot,
            );
            if emitted || snapshot_force_immediate || snapshot_gate.remaining(now).is_zero() {
                snapshot_dirty = false;
                snapshot_force_immediate = false;
            }
            if emitted {
                let seq = broadcaster.next_seq();
                broadcaster.broadcast(PlayerEvent::Snapshot {
                    gen: tracker.snapshot.generation,
                    seq,
                    snapshot: Box::new(tracker.snapshot.clone()),
                });
            }
        }

        if tick_dirty && (tick_force_immediate || last_tick_sent.elapsed() >= TICK_MIN_INTERVAL) {
            tick_dirty = false;
            tick_force_immediate = false;
            last_tick_sent = Instant::now();
            let seq = broadcaster.next_seq();
            broadcaster.broadcast(PlayerEvent::Tick {
                gen: tracker.snapshot.generation,
                seq,
                position: tracker.snapshot.position,
                duration: tracker.snapshot.duration,
                paused: tracker.snapshot.paused,
                paused_for_cache: tracker.snapshot.paused_for_cache,
                cache_duration: tracker.snapshot.cache_duration,
            });
        }

        if lifecycle_progress_dirty
            && tracker.file_loaded_for_gen
            && (lifecycle_progress_immediate
                || last_lifecycle_progress_sent.elapsed() >= LIFECYCLE_PROGRESS_MIN_INTERVAL)
        {
            lifecycle_progress_dirty = false;
            lifecycle_progress_immediate = false;
            last_lifecycle_progress_sent = Instant::now();
            emit_lifecycle(
                lifecycle_tx,
                PlayerLifecycle::Progress {
                    gen: tracker.snapshot.generation,
                    pos: tracker.snapshot.position,
                    paused: tracker.snapshot.paused,
                    playback_restarted: tracker.playback_restarted_for_gen,
                },
            );
        }

        // 3. Wait for next libmpv event (woken immediately by WakeHandle when commands arrive).
        let mut wait_timeout = 0.25_f64;
        if tick_dirty {
            wait_timeout = wait_timeout.min(
                TICK_MIN_INTERVAL
                    .saturating_sub(last_tick_sent.elapsed())
                    .as_secs_f64()
                    .max(0.005),
            );
        }
        if snapshot_dirty {
            wait_timeout = wait_timeout.min(
                snapshot_gate
                    .remaining(Instant::now())
                    .as_secs_f64()
                    .max(0.01),
            );
        }

        let ev_ptr = unsafe { api.wait_event(handle, wait_timeout) };
        if ev_ptr.is_null() {
            continue;
        }

        // Process this event and drain any immediately queued mpv events without blocking.
        let mut current_ev_ptr = ev_ptr;
        loop {
            let ev = unsafe { &*current_ev_ptr };
            match ev.event_id {
                MPV_EVENT_NONE => break,
                MPV_EVENT_SHUTDOWN => {
                    info!("Received MPV_EVENT_SHUTDOWN");
                    should_exit = true;
                    break;
                }
                MPV_EVENT_LOG_MESSAGE => {
                    if !ev.data.is_null() {
                        handle_log_message(unsafe { &*(ev.data.cast::<MpvEventLogMessage>()) });
                    }
                }
                MPV_EVENT_START_FILE => {
                    if !ev.data.is_null() {
                        let start = unsafe { &*(ev.data.cast::<MpvEventStartFile>()) };
                        if tracker.on_start_file(start.playlist_entry_id) {
                            snapshot_dirty = true;
                            snapshot_force_immediate = true;
                        }
                    }
                }
                MPV_EVENT_FILE_LOADED => {
                    if tracker.on_file_loaded() {
                        // Observers need not notify again when a replacement has equal metadata.
                        if let Ok(Some(duration)) =
                            unsafe { api.get_property_node_json(handle, "duration") }
                        {
                            tracker.snapshot.duration = duration.as_f64().unwrap_or(0.0).max(0.0);
                        }
                        if let Ok(tracks) =
                            unsafe { api.get_property_node_json(handle, "track-list") }
                        {
                            tracker.update_track_list(tracks);
                        }
                        if let Ok(Some(configured)) =
                            unsafe { api.get_property_node_json(handle, "vo-configured") }
                        {
                            tracker.on_vo_configured(configured.as_bool().unwrap_or(false));
                        }
                        // Refresh real measured capabilities after file load.
                        if let Ok(vo) = unsafe { api.get_property_string(handle, "current-vo") } {
                            tracker.snapshot.current_vo = vo.filter(|s| !s.is_empty());
                        }
                        if let Ok(hw) = unsafe { api.get_property_string(handle, "hwdec-current") }
                        {
                            tracker.update_hwdec_current(hw);
                        }
                        if let Ok(vp) =
                            unsafe { api.get_property_node_json(handle, "video-params") }
                        {
                            tracker.update_video_params(vp);
                        }
                        if let Ok(vtp) =
                            unsafe { api.get_property_node_json(handle, "video-target-params") }
                        {
                            tracker.update_video_target_params(vtp);
                        }
                        if let Ok(ap) =
                            unsafe { api.get_property_node_json(handle, "audio-params") }
                        {
                            tracker.update_audio_params(ap);
                        }
                        emit_lifecycle(
                            lifecycle_tx,
                            PlayerLifecycle::FileLoaded {
                                gen: tracker.snapshot.generation,
                                duration: tracker.snapshot.duration,
                            },
                        );
                        snapshot_dirty = true;
                        snapshot_force_immediate = true;
                    }
                }
                MPV_EVENT_PLAYBACK_RESTART => {
                    if tracker.on_playback_restart() {
                        snapshot_dirty = true;
                        snapshot_force_immediate = true;
                    }
                    tick_dirty = true;
                    tick_force_immediate = true;
                    lifecycle_progress_dirty = true;
                }
                MPV_EVENT_VIDEO_RECONFIG => {
                    if tracker.is_active_gen_current() {
                        if let Ok(vo) = unsafe { api.get_property_string(handle, "current-vo") } {
                            tracker.snapshot.current_vo = vo.filter(|s| !s.is_empty());
                        }
                        if let Ok(hw) = unsafe { api.get_property_string(handle, "hwdec-current") }
                        {
                            tracker.update_hwdec_current(hw);
                        }
                        snapshot_dirty = true;
                        snapshot_force_immediate = true;
                    }
                }
                MPV_EVENT_SEEK => {
                    tick_dirty = true;
                    if tracker.file_loaded_for_gen {
                        emit_lifecycle(
                            lifecycle_tx,
                            PlayerLifecycle::Seeked {
                                gen: tracker.snapshot.generation,
                                pos: tracker.snapshot.position,
                            },
                        );
                    }
                }
                MPV_EVENT_END_FILE => {
                    if !ev.data.is_null() {
                        let end = unsafe { &*(ev.data.cast::<MpvEventEndFile>()) };
                        let err_msg = if end.error < 0 {
                            Some(api.error_string(end.error))
                        } else {
                            None
                        };
                        if tracker.active_entry_id == Some(end.playlist_entry_id)
                            && end.reason == MPV_END_FILE_REASON_REDIRECT
                            && end.playlist_insert_num_entries > 0
                        {
                            let last = end.playlist_insert_id
                                + i64::from(end.playlist_insert_num_entries)
                                - 1;
                            tracker.current_entries = Some(end.playlist_insert_id..=last);
                        }
                        let (changed, maybe_ended) = tracker.on_end_file(
                            end.playlist_entry_id,
                            end.reason,
                            end.error,
                            err_msg,
                        );
                        if let Some(ended) = maybe_ended {
                            emit_lifecycle(lifecycle_tx, ended);
                        }
                        if changed {
                            snapshot_dirty = true;
                            snapshot_force_immediate = true;
                        }
                    }
                }
                MPV_EVENT_IDLE => {
                    if tracker.snapshot.phase != PlayerPhase::Error
                        && tracker.snapshot.phase != PlayerPhase::Ended
                        && tracker.snapshot.phase != PlayerPhase::Loading
                    {
                        tracker.snapshot.phase = PlayerPhase::Idle;
                        snapshot_dirty = true;
                        snapshot_force_immediate = true;
                    }
                }
                MPV_EVENT_PROPERTY_CHANGE if !ev.data.is_null() => {
                    let prop = unsafe { &*(ev.data.cast::<MpvEventProperty>()) };
                    handle_property_change(
                        ev.reply_userdata,
                        prop,
                        tracker,
                        lifecycle_tx,
                        &mut tick_dirty,
                        &mut tick_force_immediate,
                        &mut snapshot_dirty,
                        &mut snapshot_force_immediate,
                        &mut lifecycle_progress_dirty,
                        &mut lifecycle_progress_immediate,
                    );
                }
                _ => {}
            }

            // Poll next queued event with timeout=0.
            current_ev_ptr = unsafe { api.wait_event(handle, 0.0) };
            if current_ev_ptr.is_null() {
                break;
            }
        }
    }
}

fn configure_and_initialize(
    api: &MpvApi,
    handle: *mut MpvHandle,
    wid: i64,
) -> Result<(), MpvError> {
    unsafe {
        for &(name, value) in REQUIRED_MPV_OPTIONS {
            api.set_option_string(handle, name, value)?;
        }
        if wid != 0 {
            api.set_option_i64(handle, "wid", wid)?;
        }
        #[cfg(test)]
        if wid == 0 {
            api.set_option_string(handle, "vo", "null")?;
            api.set_option_string(handle, "ao", "null")?;
            api.set_option_string(handle, "hwdec", "no")?;
        }
        api.initialize(handle)?;
        api.request_log_messages(handle, "info")?;

        // Observe playback, buffering, capability, and track properties.
        api.observe_property(handle, PROP_TIME_POS, "time-pos", MPV_FORMAT_DOUBLE)?;
        api.observe_property(handle, PROP_DURATION, "duration", MPV_FORMAT_DOUBLE)?;
        api.observe_property(handle, PROP_PAUSE, "pause", MPV_FORMAT_FLAG)?;
        api.observe_property(
            handle,
            PROP_PAUSED_FOR_CACHE,
            "paused-for-cache",
            MPV_FORMAT_FLAG,
        )?;
        api.observe_property(
            handle,
            PROP_DEMUXER_CACHE_DURATION,
            "demuxer-cache-duration",
            MPV_FORMAT_DOUBLE,
        )?;
        api.observe_property(
            handle,
            PROP_DEMUXER_CACHE_STATE,
            "demuxer-cache-state",
            MPV_FORMAT_NODE,
        )?;
        api.observe_property(handle, PROP_VOLUME, "volume", MPV_FORMAT_DOUBLE)?;
        api.observe_property(handle, PROP_MUTE, "mute", MPV_FORMAT_FLAG)?;
        api.observe_property(handle, PROP_SPEED, "speed", MPV_FORMAT_DOUBLE)?;
        api.observe_property(handle, PROP_VO_CONFIGURED, "vo-configured", MPV_FORMAT_FLAG)?;
        api.observe_property(handle, PROP_CURRENT_VO, "current-vo", MPV_FORMAT_STRING)?;
        api.observe_property(
            handle,
            PROP_HWDEC_CURRENT,
            "hwdec-current",
            MPV_FORMAT_STRING,
        )?;
        api.observe_property(handle, PROP_VIDEO_PARAMS, "video-params", MPV_FORMAT_NODE)?;
        api.observe_property(
            handle,
            PROP_VIDEO_TARGET_PARAMS,
            "video-target-params",
            MPV_FORMAT_NODE,
        )?;
        api.observe_property(handle, PROP_AUDIO_PARAMS, "audio-params", MPV_FORMAT_NODE)?;
        api.observe_property(handle, PROP_TRACK_LIST, "track-list", MPV_FORMAT_NODE)?;
        api.observe_property(handle, PROP_CHAPTER_LIST, "chapter-list", MPV_FORMAT_NODE)?;
        api.observe_property(handle, PROP_IDLE_ACTIVE, "idle-active", MPV_FORMAT_FLAG)?;
        api.observe_property(
            handle,
            PROP_VIDEO_BITRATE,
            "video-bitrate",
            MPV_FORMAT_DOUBLE,
        )?;
        api.observe_property(handle, PROP_EOF_REACHED, "eof-reached", MPV_FORMAT_FLAG)?;

        // Default initial volume 80% matching snapshot contract.
        let _ = api.set_property_f64(handle, "volume", 80.0);
    }
    Ok(())
}

fn handle_log_message(msg: &MpvEventLogMessage) {
    let prefix = if msg.prefix.is_null() {
        "mpv"
    } else {
        unsafe { CStr::from_ptr(msg.prefix) }
            .to_str()
            .unwrap_or("mpv")
    };
    let level = if msg.level.is_null() {
        "info"
    } else {
        unsafe { CStr::from_ptr(msg.level) }
            .to_str()
            .unwrap_or("info")
    };
    let raw_text = if msg.text.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(msg.text) }
            .to_string_lossy()
            .trim_end()
            .to_string()
    };
    if raw_text.is_empty() {
        return;
    }

    let safe_text = sanitize_log_message(&raw_text);
    match level {
        "fatal" | "error" => error!(target: "libmpv", prefix, "{safe_text}"),
        "warn" => warn!(target: "libmpv", prefix, "{safe_text}"),
        "info" => info!(target: "libmpv", prefix, "{safe_text}"),
        "v" | "debug" => debug!(target: "libmpv", prefix, "{safe_text}"),
        _ => trace!(target: "libmpv", prefix, "{safe_text}"),
    }
}

fn read_prop_f64(prop: &MpvEventProperty) -> Option<f64> {
    if prop.format == MPV_FORMAT_DOUBLE && !prop.data.is_null() {
        let v = unsafe { *(prop.data.cast::<f64>()) };
        if v.is_finite() {
            return Some(v);
        }
    }
    None
}

fn read_prop_flag(prop: &MpvEventProperty) -> Option<bool> {
    if prop.format == MPV_FORMAT_FLAG && !prop.data.is_null() {
        let v = unsafe { *(prop.data.cast::<std::ffi::c_int>()) };
        return Some(v != 0);
    }
    None
}

fn read_prop_string(prop: &MpvEventProperty) -> Option<String> {
    if prop.format == MPV_FORMAT_STRING && !prop.data.is_null() {
        let ptr = unsafe { *(prop.data.cast::<*const std::ffi::c_char>()) };
        if !ptr.is_null() {
            return Some(
                unsafe { CStr::from_ptr(ptr) }
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
    None
}

fn read_prop_node(prop: &MpvEventProperty) -> Option<JsonValue> {
    if prop.format == MPV_FORMAT_NODE && !prop.data.is_null() {
        let node = unsafe { &*(prop.data.cast::<super::ffi::MpvNode>()) };
        return Some(unsafe { mpv_node_to_json(node) });
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn handle_property_change(
    prop_id: u64,
    prop: &MpvEventProperty,
    tracker: &mut SessionTracker,
    lifecycle_tx: &Option<tokio::sync::mpsc::Sender<PlayerLifecycle>>,
    tick_dirty: &mut bool,
    tick_force_immediate: &mut bool,
    snapshot_dirty: &mut bool,
    snapshot_force_immediate: &mut bool,
    lifecycle_progress_dirty: &mut bool,
    lifecycle_progress_immediate: &mut bool,
) {
    // Global properties that remain valid even between files.
    match prop_id {
        PROP_VOLUME => {
            if let Some(v) = read_prop_f64(prop) {
                let vol = v.round().clamp(0.0, 100.0) as u8;
                if tracker.snapshot.volume != vol {
                    tracker.snapshot.volume = vol;
                    *snapshot_dirty = true;
                    *snapshot_force_immediate = true;
                }
            }
            return;
        }
        PROP_MUTE => {
            if let Some(m) = read_prop_flag(prop) {
                if tracker.snapshot.muted != m {
                    tracker.snapshot.muted = m;
                    *snapshot_dirty = true;
                    *snapshot_force_immediate = true;
                }
            }
            return;
        }
        PROP_SPEED => {
            if let Some(s) = read_prop_f64(prop) {
                if (tracker.snapshot.rate - s).abs() > 0.001 {
                    tracker.snapshot.rate = s;
                    *snapshot_dirty = true;
                    *snapshot_force_immediate = true;
                }
            }
            return;
        }
        PROP_VO_CONFIGURED => {
            if let Some(configured) = read_prop_flag(prop) {
                if tracker.on_vo_configured(configured) {
                    *snapshot_dirty = true;
                    *snapshot_force_immediate = true;
                }
            }
            return;
        }
        PROP_CURRENT_VO => {
            let vo = read_prop_string(prop).filter(|s| !s.is_empty());
            if tracker.snapshot.current_vo != vo {
                tracker.snapshot.current_vo = vo;
                *snapshot_dirty = true;
                *snapshot_force_immediate = true;
            }
            return;
        }
        PROP_HWDEC_CURRENT => {
            let hw = read_prop_string(prop);
            let normalized = hw.filter(|s| !s.is_empty() && s != "no");
            if tracker.snapshot.hwdec_current != normalized {
                tracker.update_hwdec_current(normalized);
                *snapshot_dirty = true;
                *snapshot_force_immediate = true;
            }
            return;
        }
        PROP_IDLE_ACTIVE => {
            if let Some(true) = read_prop_flag(prop) {
                if tracker.snapshot.phase != PlayerPhase::Error
                    && tracker.snapshot.phase != PlayerPhase::Ended
                    && tracker.snapshot.phase != PlayerPhase::Loading
                {
                    tracker.snapshot.phase = PlayerPhase::Idle;
                    *snapshot_dirty = true;
                    *snapshot_force_immediate = true;
                }
            }
            return;
        }
        _ => {}
    }

    // Per-file properties: discard any events arriving before the current generation's START_FILE.
    if !tracker.is_active_gen_current() {
        return;
    }

    match prop_id {
        PROP_TIME_POS => {
            if let Some(pos) = read_prop_f64(prop) {
                tracker.snapshot.position = pos.max(0.0);
                *tick_dirty = true;
                *lifecycle_progress_dirty = true;
            }
        }
        PROP_DURATION => {
            if let Some(dur) = read_prop_f64(prop) {
                tracker.snapshot.duration = dur.max(0.0);
                *tick_dirty = true;
                *snapshot_dirty = true;
                *snapshot_force_immediate = true;
            }
        }
        PROP_PAUSE => {
            if let Some(paused) = read_prop_flag(prop) {
                let changed = tracker.snapshot.paused != paused;
                tracker.snapshot.paused = paused;
                if tracker.file_loaded_for_gen
                    && !tracker.snapshot.paused_for_cache
                    && tracker.snapshot.phase != PlayerPhase::Ended
                {
                    tracker.snapshot.phase = if paused {
                        PlayerPhase::Paused
                    } else {
                        PlayerPhase::Playing
                    };
                }
                *tick_dirty = true;
                *tick_force_immediate = true;
                *snapshot_dirty = true;
                *snapshot_force_immediate = true;
                if changed {
                    *lifecycle_progress_dirty = true;
                    *lifecycle_progress_immediate = true;
                }
            }
        }
        PROP_PAUSED_FOR_CACHE => {
            if let Some(buffering) = read_prop_flag(prop) {
                tracker.snapshot.paused_for_cache = buffering;
                if tracker.file_loaded_for_gen && tracker.snapshot.phase != PlayerPhase::Ended {
                    tracker.snapshot.phase = if buffering {
                        PlayerPhase::Buffering
                    } else if tracker.snapshot.paused {
                        PlayerPhase::Paused
                    } else {
                        PlayerPhase::Playing
                    };
                }
                *tick_dirty = true;
                *tick_force_immediate = true;
                *snapshot_dirty = true;
                *snapshot_force_immediate = true;
            }
        }
        PROP_EOF_REACHED => {
            if let Some(eof) = read_prop_flag(prop) {
                let (changed, maybe_ended) = tracker.on_eof_reached(eof);
                if let Some(ended) = maybe_ended {
                    emit_lifecycle(lifecycle_tx, ended);
                }
                if changed {
                    *tick_dirty = true;
                    *tick_force_immediate = true;
                    *snapshot_dirty = true;
                    *snapshot_force_immediate = true;
                }
            }
        }
        PROP_DEMUXER_CACHE_DURATION => {
            if let Some(cache_dur) = read_prop_f64(prop) {
                tracker.snapshot.cache_duration = cache_dur.max(0.0);
                *tick_dirty = true;
            }
        }
        PROP_DEMUXER_CACHE_STATE => {
            // High-churn property during network streaming: throttled via SNAPSHOT_THROTTLE_INTERVAL.
            tracker.update_demuxer_cache_state(read_prop_node(prop));
            *snapshot_dirty = true;
        }
        PROP_VIDEO_PARAMS => {
            tracker.update_video_params(read_prop_node(prop));
            *snapshot_dirty = true;
            *snapshot_force_immediate = true;
        }
        PROP_VIDEO_TARGET_PARAMS => {
            tracker.update_video_target_params(read_prop_node(prop));
            *snapshot_dirty = true;
            *snapshot_force_immediate = true;
        }
        PROP_AUDIO_PARAMS => {
            tracker.update_audio_params(read_prop_node(prop));
            *snapshot_dirty = true;
            *snapshot_force_immediate = true;
        }
        PROP_TRACK_LIST => {
            tracker.update_track_list(read_prop_node(prop));
            *snapshot_dirty = true;
            *snapshot_force_immediate = true;
        }
        PROP_CHAPTER_LIST => {
            tracker.update_chapter_list(read_prop_node(prop));
            *snapshot_dirty = true;
            *snapshot_force_immediate = true;
        }
        PROP_VIDEO_BITRATE => {
            // High-churn property during playback: throttled via SNAPSHOT_THROTTLE_INTERVAL.
            tracker.update_video_bitrate(read_prop_f64(prop));
            *snapshot_dirty = true;
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generation_isolation_and_end_file_semantics() {
        let mut tracker = SessionTracker::default();

        // Generation 1 starts.
        let (gen1, prev) = tracker.begin_load("https://a.test/1.mkv".into(), Some("Ep 1".into()), 101);
        assert_eq!(gen1, 1);
        assert!(prev.is_none());
        assert!(tracker.accepts_command(Some(1)));
        assert!(!tracker.accepts_command(Some(99)));
        assert!(tracker.accepts_command(None));

        assert!(tracker.on_start_file(101));
        assert!(tracker.is_active_gen_current());
        tracker.on_file_loaded();
        tracker.snapshot.position = 42.5;

        // Rapidly switch to Generation 2: Ended(Replaced) MUST carry gen 1's last position 42.5 (B2)!
        let (gen2, prev_ended) =
            tracker.begin_load("https://b.test/2.mkv".into(), Some("Ep 2".into()), 202);
        assert_eq!(gen2, 2);
        match prev_ended {
            Some(PlayerLifecycle::Ended {
                gen,
                reason,
                last_pos,
                reached_file_loaded,
                ..
            }) => {
                assert_eq!(gen, 1);
                assert_eq!(reason, EndReason::Replaced);
                assert!((last_pos - 42.5).abs() < 0.001);
                assert!(reached_file_loaded);
            }
            other => panic!("Expected Ended(Replaced) for gen 1, got {other:?}"),
        }
        assert!(!tracker.accepts_command(Some(1)));
        assert!(tracker.accepts_command(Some(2)));
        // Before Gen 2 START_FILE arrives, active gen is NOT current.
        assert!(!tracker.is_active_gen_current());

        // Old entry 101 ends with STOP -> must NOT be treated as error or emit duplicate Ended.
        assert!(!tracker.on_end_file(101, MPV_END_FILE_REASON_STOP, 0, None).0);
        assert_eq!(tracker.snapshot.phase, PlayerPhase::Loading);
        assert!(tracker.snapshot.error.is_none());

        // Even if old entry 101 reported ERROR, it belongs to gen 1, so gen 2 ignores it.
        assert!(!tracker.on_start_file(101));
        assert!(
            !tracker
                .on_end_file(
                    101,
                    MPV_END_FILE_REASON_ERROR,
                    -13,
                    Some("network error".into())
                )
                .0
        );
        assert_eq!(tracker.snapshot.phase, PlayerPhase::Loading);
        assert!(tracker.snapshot.error.is_none());

        // Gen 2 starts and later hits real ERROR -> applies to gen 2 and emits Ended(Error) once.
        assert!(tracker.on_start_file(202));
        assert!(tracker.is_active_gen_current());
        let (changed, ended2) = tracker.on_end_file(
            202,
            MPV_END_FILE_REASON_ERROR,
            -13,
            Some("loading failed".into()),
        );
        assert!(changed);
        assert!(matches!(
            ended2,
            Some(PlayerLifecycle::Ended {
                gen: 2,
                reason: EndReason::Error,
                ..
            })
        ));
        assert_eq!(tracker.snapshot.phase, PlayerPhase::Error);
        assert_eq!(tracker.snapshot.error.as_deref(), Some("loading failed"));

        // Subsequent Stop must NOT emit a duplicate Ended for gen 2 (B2, L6).
        assert!(tracker.on_stop_requested().is_none());
    }

    #[test]
    fn test_eof_reached_state_transitions_and_single_ended_emission() {
        let mut tracker = SessionTracker::default();
        tracker.begin_load(r"C:\Videos\demo.mkv".into(), None, 10);
        tracker.on_start_file(10);
        tracker.on_file_loaded();
        tracker.snapshot.duration = 120.0;
        tracker.snapshot.position = 119.8;

        // L6: eof-reached=true transitions phase to Ended, paused=true, and emits Ended(Eof) once.
        let (changed, ended) = tracker.on_eof_reached(true);
        assert!(changed);
        assert_eq!(tracker.snapshot.phase, PlayerPhase::Ended);
        assert!(tracker.snapshot.paused);
        match ended {
            Some(PlayerLifecycle::Ended {
                gen: 1,
                reason: EndReason::Eof,
                last_pos,
                ..
            }) => assert!((last_pos - 119.8).abs() < 0.01),
            other => panic!("Expected Ended(Eof), got {other:?}"),
        }

        // Seeking back sets eof-reached=false -> returns to Paused/Playing without re-emitting Ended.
        let (changed2, ended2) = tracker.on_eof_reached(false);
        assert!(changed2);
        assert!(ended2.is_none());
        assert_eq!(tracker.snapshot.phase, PlayerPhase::Paused);

        // Stop after EOF already emitted Ended must NOT emit a duplicate Ended.
        assert!(tracker.on_stop_requested().is_none());
    }

    #[test]
    fn test_snapshot_throttle_and_deduplication_gate() {
        let t0 = Instant::now();
        let mut gate = SnapshotThrottleGate::new(Duration::from_millis(250), t0);
        let mut snap = PlayerSnapshot {
            generation: 1,
            ..Default::default()
        };

        // First emit succeeds.
        assert!(gate.should_emit(t0, true, false, &snap));
        // Duplicate identical snapshot even with force_immediate is deduplicated.
        assert!(!gate.should_emit(t0 + Duration::from_millis(300), true, true, &snap));

        // Mutated snapshot within throttle interval is suppressed when !force_immediate.
        snap.cache_duration = 5.0;
        assert!(!gate.should_emit(t0 + Duration::from_millis(50), true, false, &snap));
        // Emits once throttle window elapses.
        assert!(gate.should_emit(t0 + Duration::from_millis(260), true, false, &snap));
        // Immediate emit bypasses interval when snapshot actually changed.
        snap.phase = PlayerPhase::Paused;
        assert!(gate.should_emit(t0 + Duration::from_millis(270), true, true, &snap));
    }

    #[test]
    fn test_startup_hud_deduplication_across_seeks_and_generations() {
        let mut tracker = SessionTracker::default();
        tracker.begin_load(r"C:\Videos\demo.mkv".into(), None, 10);
        tracker.on_start_file(10);

        // playback-restart before file-loaded must NOT trigger HUD.
        assert!(!tracker.on_playback_restart());
        assert!(!tracker.snapshot.hud_shown);

        // file-loaded before vo-configured -> still false.
        assert!(tracker.on_file_loaded());
        assert!(!tracker.snapshot.hud_shown);

        // vo-configured=true + first playback-restart -> triggers HUD once.
        tracker.on_vo_configured(true);
        assert!(!tracker.snapshot.hud_shown);
        assert!(tracker.on_playback_restart());
        assert!(tracker.snapshot.hud_shown);

        // Subsequent playback-restart (e.g. after seek) must NOT re-trigger HUD.
        assert!(!tracker.on_playback_restart());
        assert!(tracker.snapshot.hud_shown);

        // New generation resets hud_shown and fires once again.
        tracker.begin_load(r"C:\Videos\demo2.mkv".into(), None, 20);
        assert!(!tracker.snapshot.hud_shown);
        tracker.on_start_file(20);
        tracker.on_file_loaded();
        tracker.on_vo_configured(true);
        assert!(tracker.on_playback_restart());
        assert!(tracker.snapshot.hud_shown);
    }

    #[test]
    fn test_required_mpv_options_accepted_by_bundled_dll() {
        let api = MpvApi::load(None).expect("Bundled libmpv-2.dll must load");
        let handle = api.create().expect("mpv_create must succeed");
        unsafe {
            for &(name, value) in REQUIRED_MPV_OPTIONS {
                api.set_option_string(handle, name, value)
                    .unwrap_or_else(|e| panic!("Required option {name}={value} rejected: {e}"));
            }
            api.initialize(handle)
                .expect("mpv_initialize with REQUIRED_MPV_OPTIONS must succeed");
            api.terminate_destroy(handle);
        }
    }

    #[test]
    fn test_validate_media_target_origin_matrix_and_security_vectors() {
        let user = MediaOrigin::UserProvided;
        let remote_https = MediaOrigin::DrivembyRemote {
            catalog_id: "c1".into(),
            allow_http: false,
        };
        let remote_http = MediaOrigin::DrivembyRemote {
            catalog_id: "c1".into(),
            allow_http: true,
        };
        let proxy = MediaOrigin::LocalProxy { port: 45123 };
        let smb = MediaOrigin::SmbMatched {
            share_id: "s1".into(),
            host_norm: "nas.local".into(),
            share_norm: "media".into(),
        };
        let plugin = MediaOrigin::Plugin {
            module_id: "m1".into(),
        };

        // UserProvided: remote http(s), disk, UNC allowed; loopback & device namespaces rejected.
        assert_eq!(
            validate_media_target("  https://cdn.example.com/movie.mkv  ", &user)
                .unwrap()
                .as_str(),
            "https://cdn.example.com/movie.mkv"
        );
        assert!(validate_media_target(r"C:\Videos\测试 电影.mkv", &user).is_ok());
        assert!(validate_media_target(r"\\nas\share\movie.mkv", &user).is_ok());
        assert!(validate_media_target(r"\\?\UNC\nas\share\movie.mkv", &user).is_ok());
        assert!(validate_media_target(r"\\?\C:\very\long\path.mkv", &user).is_ok());
        assert!(validate_media_target("http://127.0.0.1:8080/stream", &user).is_err());
        assert!(validate_media_target("http://localhost:8080/stream", &user).is_err());

        // DrivembyRemote: HTTPS only unless allow_http; no loopback, no disk, no UNC.
        assert!(validate_media_target("https://cdn.example.com/a.mkv", &remote_https).is_ok());
        assert!(validate_media_target("http://lan.example.com/a.mkv", &remote_https).is_err());
        assert!(validate_media_target("http://lan.example.com/a.mkv", &remote_http).is_ok());
        assert!(validate_media_target("http://127.0.0.1:45123/v1/s/tok/a.mkv", &remote_http).is_err());
        assert!(validate_media_target(r"C:\Videos\a.mkv", &remote_http).is_err());
        assert!(validate_media_target(r"\\nas\share\a.mkv", &remote_http).is_err());

        // LocalProxy: ONLY exact `http://127.0.0.1:{port}/v1/s/...`
        assert!(validate_media_target("http://127.0.0.1:45123/v1/s/abc/movie.mkv", &proxy).is_ok());
        assert!(validate_media_target("http://127.0.0.1:9999/v1/s/abc/movie.mkv", &proxy).is_err());
        assert!(validate_media_target("http://127.0.0.1:45123/other/movie.mkv", &proxy).is_err());
        assert!(validate_media_target("https://cdn.example.com/movie.mkv", &proxy).is_err());
        assert!(validate_media_target(r"C:\Videos\a.mkv", &proxy).is_err());

        // SmbMatched: ONLY UNC matching host/share
        assert!(validate_media_target(r"\\?\UNC\nas.local\Media\movie.mkv", &smb).is_ok());
        assert!(validate_media_target(r"\\nas.local\media\movie.mkv", &smb).is_ok());
        assert!(validate_media_target(r"\\other.local\media\movie.mkv", &smb).is_err());
        assert!(validate_media_target(r"\\nas.local\other\movie.mkv", &smb).is_err());
        assert!(validate_media_target(r"C:\Videos\a.mkv", &smb).is_err());
        assert!(validate_media_target("https://cdn.example.com/a.mkv", &smb).is_err());

        // Plugin: remote http(s) only, no loopback/local/UNC
        assert!(validate_media_target("https://stream.example.com/a.m3u8", &plugin).is_ok());
        assert!(validate_media_target("http://127.0.0.1:45123/v1/s/x/a.mkv", &plugin).is_err());
        assert!(validate_media_target(r"C:\Videos\a.mkv", &plugin).is_err());

        // §6.6 explicit rejection vectors across origins:
        let universally_rejected = [
            "",
            "-",
            "av://dshow:video=Camera",
            "edl://foo",
            "edl:foo",
            "fd://0",
            "lavf://foo",
            "memory://abc",
            "https://example.com/a\0b.mp4",
            r"\\.\pipe\x",
            r"\\?\GLOBALROOT\Device\HarddiskVolume1\a.mkv",
            r"\??\C:\Videos\a.mkv",
            r"\\h@SSL@443\share\a.mkv",
            r"C:relative.mkv",
            r"relative\movie.mkv",
            r"C:\Videos\CON.mkv",
            r"C:\Videos\movie.mkv:ads",
            r"C:\Videos\..\secret.mkv",
            "//evil/share/a.mkv",
        ];
        for bad in universally_rejected {
            // Note: `//evil/share/a.mkv` is UNC on Windows -> must be rejected by non-UNC origins
            // and rejected if host has `@`; check remote & proxy always reject it.
            assert!(
                validate_media_target(bad, &remote_http).is_err(),
                "DrivembyRemote must reject: {bad:?}"
            );
            assert!(
                validate_media_target(bad, &proxy).is_err(),
                "LocalProxy must reject: {bad:?}"
            );
            if bad != "//evil/share/a.mkv" {
                assert!(
                    validate_media_target(bad, &user).is_err(),
                    "UserProvided must reject: {bad:?}"
                );
            }
        }
    }

    #[test]
    fn test_infer_bit_depth_hardware_and_software_formats() {
        assert_eq!(infer_bit_depth("d3d11"), None);
        assert_eq!(infer_bit_depth("nv12"), Some(8));
        assert_eq!(infer_bit_depth("yuv420p"), Some(8));
        assert_eq!(infer_bit_depth("p010"), Some(10));
        assert_eq!(infer_bit_depth("yuv420p10le"), Some(10));
        assert_eq!(infer_bit_depth("p012"), Some(12));
        assert_eq!(infer_bit_depth("yuv420p12le"), Some(12));
        assert_eq!(infer_bit_depth("p016"), Some(16));

        let mut tracker = SessionTracker::default();
        tracker.begin_load("https://a.test/hdr.mkv".into(), None, 1);
        tracker.on_start_file(1);
        tracker.update_video_params(Some(serde_json::json!({
            "w": 3840,
            "h": 2160,
            "pixelformat": "d3d11",
            "hw-pixelformat": "p010"
        })));
        assert_eq!(
            tracker.snapshot.media_spec.as_ref().and_then(|s| s.bit_depth),
            Some(10)
        );
    }

    #[test]
    fn validate_media_target_blocks_ipv4_mapped_ipv6_link_local_and_verbatim_traversal() {
        let user = MediaOrigin::UserProvided;
        let remote_http = MediaOrigin::DrivembyRemote {
            catalog_id: "c1".into(),
            allow_http: true,
        };
        let plugin = MediaOrigin::Plugin {
            module_id: "p1".into(),
        };
        let smb = MediaOrigin::SmbMatched {
            share_id: "s1".into(),
            host_norm: "nas.local".into(),
            share_norm: "media".into(),
        };

        for bad_url in [
            "http://[::ffff:127.0.0.1]:8080/a.mkv",
            "https://[::ffff:127.0.0.1]/a.mkv",
            "http://[::ffff:0.0.0.0]:8080/a.mkv",
            "http://169.254.169.254/latest/meta-data/",
            "https://169.254.1.2/a.mkv",
            "http://[fe80::1]/a.mkv",
            "https://[::ffff:169.254.169.254]/a.mkv",
        ] {
            assert!(
                validate_media_target(bad_url, &user).is_err(),
                "UserProvided must reject {bad_url}"
            );
            assert!(
                validate_media_target(bad_url, &remote_http).is_err(),
                "DrivembyRemote must reject {bad_url}"
            );
            assert!(
                validate_media_target(bad_url, &plugin).is_err(),
                "Plugin must reject {bad_url}"
            );
        }

        // Verbatim paths yield `.` and `..` as Component::Normal on Windows; must be rejected!
        for bad_verbatim in [
            r"\\?\C:\Videos\..\secret.mkv",
            r"\\?\C:\Videos\.\secret.mkv",
            r"\\?\C:\..\secret.mkv",
        ] {
            assert!(
                validate_media_target(bad_verbatim, &user).is_err(),
                "UserProvided must reject verbatim traversal {bad_verbatim}"
            );
        }
        assert!(
            validate_media_target(r"\\?\UNC\nas.local\media\..\other\secret.mkv", &smb).is_err(),
            "SmbMatched must reject verbatim UNC '..' traversal"
        );
        assert!(
            validate_media_target(r"\\?\UNC\nas.local\media\.\movie.mkv", &smb).is_err(),
            "SmbMatched must reject verbatim UNC '.' segment"
        );
    }

    #[test]
    fn validate_media_target_enforces_plugin_proxy_and_plugin_subtitle_boundaries() {
        let pp = MediaOrigin::PluginProxy { port: 45123 };
        assert!(validate_media_target("http://127.0.0.1:45123/v1/p/tok_abc/stream.m3u8", &pp).is_ok());
        assert!(validate_media_target("http://127.0.0.1:45123/v1/s/tok_abc/stream.m3u8", &pp).is_err());
        assert!(validate_media_target("http://127.0.0.1:9999/v1/p/tok_abc/stream.m3u8", &pp).is_err());
        assert!(validate_media_target("http://127.0.0.1:45123/v1/p/tok_abc/stream.m3u8?x=1", &pp).is_err());
        assert!(validate_media_target("http://u:p@127.0.0.1:45123/v1/p/tok_abc/stream.m3u8", &pp).is_err());
        assert!(validate_media_target("https://127.0.0.1:45123/v1/p/tok_abc/stream.m3u8", &pp).is_err());
        assert!(validate_media_target(r"C:\Temp\sub.srt", &pp).is_err());

        // PluginSubtitle only permits canonicalized regular files strictly inside root_dir
        let tmp = std::env::temp_dir().join(format!("rex-sub-origin-{}", uuid::Uuid::new_v4()));
        let sub_dir = tmp.join("subs");
        let outside = tmp.join("outside.srt");
        std::fs::create_dir_all(&sub_dir).unwrap();
        let inside = sub_dir.join("ok.srt");
        std::fs::write(&inside, b"1\n00:00:00,000 --> 00:00:01,000\nhi\n").unwrap();
        std::fs::write(&outside, b"1\n00:00:00,000 --> 00:00:01,000\nno\n").unwrap();

        let sub_origin = MediaOrigin::PluginSubtitle {
            root_dir: sub_dir.clone(),
        };
        assert!(validate_media_target(inside.to_str().unwrap(), &sub_origin).is_ok());
        assert!(validate_media_target(outside.to_str().unwrap(), &sub_origin).is_err());
        assert!(validate_media_target("http://127.0.0.1:45123/v1/p/tok/sub.srt", &sub_origin).is_err());
        assert!(validate_media_target(sub_dir.to_str().unwrap(), &sub_origin).is_err());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}

#[cfg(all(test, target_os = "windows"))]
#[path = "actor_integration_tests.rs"]
mod integration_tests;
