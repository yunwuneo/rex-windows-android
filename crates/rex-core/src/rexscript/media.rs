//! Controlled plugin media streaming proxy (true streaming Range + strict HLS rewriting),
//! session-bound candidate registries (stream / subtitle / danmu), and subtitle materializer
//! (Blocker 3, High 1, High 3, High 5, High 8, Medium 1).
//!
//! Security guarantees:
//! - Plugin stream URLs, custom headers, and raw danmu composite IDs stay strictly inside Rust;
//!   frontend windows hold only short-lived opaque references bound to `(installId, installRev, generation)`.
//! - Direct media streams (`GET` / `HEAD`) forward chunk-by-chunk via `BoxBody` with NO 16 MiB cap
//!   and true `HEAD` semantics (never downloading upstream body).
//! - Manifest/playlist sniffing uses `String::from_utf8_lossy` on initial bytes (safe for short
//!   playlists & split UTF-8), rewrites ALL HLS `URI="..."` attributes (multi-URI per line,
//!   case-insensitive) and non-comment lines through egress-validated child leases on a shared
//!   `MediaSessionState`, and explicitly rejects unsupported manifest formats (DASH/MPD, PLS, ASX,
//!   XSPF, non-HLS M3U, HTML/XML) with 502 so no unvalidated manifest can ever reach libmpv/FFmpeg.

mod catalog;

pub use catalog::CatalogMediaPolicy;

use std::collections::{BTreeMap, HashMap};
use std::convert::Infallible;
use std::fs;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use bytes::Bytes;
use http::header::{
    HeaderValue, ACCEPT_RANGES, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, HOST,
    ORIGIN, RANGE,
};
use http::{Method, Request, Response, StatusCode};
use http_body_util::{BodyExt, Full};
use hyper::body::{Body, Frame, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, Mutex, Semaphore};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};
use url::Url;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::rexscript::archive::BoundedZipArchive;
use crate::rexscript::net::{
    decode_http_content_encoding, filter_plugin_headers, is_cross_origin_safe_header, same_origin,
    validate_egress_url, RexNetService,
};
use crate::rexscript::types::{
    ArchiveFileEntry, DanmuAnime, DanmuEpisode, NormalizedStreamSource, NormalizedSubtitleCandidate,
};

const CANDIDATE_TTL: Duration = Duration::from_secs(15 * 60);
const MAX_STORED_CANDIDATES: usize = 256;
const MAX_HLS_PLAYLIST_BYTES: usize = 2 * 1024 * 1024;
const MAX_HLS_CHILD_LEASES_PER_SESSION: usize = 2048;
const MAX_SUBTITLE_DOWNLOAD_BYTES: usize = 20 * 1024 * 1024;
const MAX_PROXY_CONNS: usize = 32;

type BoxBody = http_body_util::combinators::BoxBody<Bytes, io::Error>;

/// Sanitized stream candidate DTO returned to frontend (never leaks raw headers or signed tokens).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamCandidateView {
    pub candidate_id: String,
    pub install_id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player_type: Option<String>,
    pub has_custom_headers: bool,
    pub subtitle_count: usize,
}

/// Sanitized subtitle candidate DTO returned to `player` window.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleCandidateView {
    pub candidate_id: String,
    pub install_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    pub is_archive_hint: bool,
}

/// Sanitized Danmu anime candidate DTO returned to `player` window (opaque `animeRef`, H8).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerDanmuAnimeView {
    pub anime_ref: String,
    pub anime_title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anime_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub episodes: Vec<PlayerDanmuEpisodeView>,
}

/// Sanitized Danmu episode candidate DTO returned to `player` window (opaque `episodeRef`, H8).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerDanmuEpisodeView {
    pub episode_ref: String,
    pub episode_title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub episode_number: Option<String>,
}

#[derive(Debug, Clone)]
pub struct StoredStreamCandidate {
    pub install_id: String,
    pub install_rev: i64,
    pub source: NormalizedStreamSource,
    pub expires_at: Instant,
}

#[derive(Debug, Clone)]
pub struct StoredSubtitleCandidate {
    pub install_id: String,
    pub install_rev: i64,
    pub expected_generation: u64,
    pub candidate: NormalizedSubtitleCandidate,
    pub expires_at: Instant,
}

#[derive(Debug, Clone)]
pub struct StoredDanmuAnimeRef {
    pub install_id: String,
    pub install_rev: i64,
    pub expected_generation: u64,
    pub raw_anime_id: String,
    pub expires_at: Instant,
}

#[derive(Debug, Clone)]
pub struct StoredDanmuEpisodeRef {
    pub install_id: String,
    pub install_rev: i64,
    pub expected_generation: u64,
    pub raw_episode_id: String,
    pub expires_at: Instant,
}

#[derive(Default)]
pub struct CandidateRegistry {
    streams: RwLock<HashMap<String, StoredStreamCandidate>>,
    subtitles: RwLock<HashMap<String, StoredSubtitleCandidate>>,
    danmu_animes: RwLock<HashMap<String, StoredDanmuAnimeRef>>,
    danmu_episodes: RwLock<HashMap<String, StoredDanmuEpisodeRef>>,
}

impl CandidateRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_streams(
        &self,
        install_id: &str,
        install_rev: i64,
        sources: Vec<NormalizedStreamSource>,
    ) -> Vec<StreamCandidateView> {
        let now = Instant::now();
        let expires_at = now + CANDIDATE_TTL;
        let mut guard = self.streams.write().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, v| v.expires_at > now);
        if guard.len() > MAX_STORED_CANDIDATES {
            guard.clear();
        }
        let mut views = Vec::with_capacity(sources.len());
        for src in sources {
            let cid = Uuid::new_v4().to_string();
            views.push(StreamCandidateView {
                candidate_id: cid.clone(),
                install_id: install_id.to_string(),
                name: src.name.clone(),
                description: src.description.clone(),
                player_type: src.player_type.clone(),
                has_custom_headers: !src.headers.is_empty(),
                subtitle_count: src.subtitles.len(),
            });
            guard.insert(
                cid,
                StoredStreamCandidate {
                    install_id: install_id.to_string(),
                    install_rev,
                    source: src,
                    expires_at,
                },
            );
        }
        views
    }

    pub fn get_stream(&self, candidate_id: &str) -> AppResult<StoredStreamCandidate> {
        let now = Instant::now();
        let guard = self.streams.read().unwrap_or_else(|e| e.into_inner());
        match guard.get(candidate_id) {
            Some(entry) if entry.expires_at > now => Ok(entry.clone()),
            _ => Err(AppError::non_retryable(
                "rexscript.stream.expiredCandidate",
                "Stream candidate reference is missing or expired",
            )),
        }
    }

    pub fn register_subtitles(
        &self,
        install_id: &str,
        install_rev: i64,
        expected_generation: u64,
        candidates: Vec<NormalizedSubtitleCandidate>,
    ) -> Vec<SubtitleCandidateView> {
        let now = Instant::now();
        let expires_at = now + CANDIDATE_TTL;
        let mut guard = self.subtitles.write().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, v| v.expires_at > now);
        if guard.len() > MAX_STORED_CANDIDATES {
            guard.clear();
        }
        let mut views = Vec::with_capacity(candidates.len());
        for cand in candidates {
            let cid = Uuid::new_v4().to_string();
            let lower_url = cand.url.to_ascii_lowercase();
            let is_archive_hint = lower_url.ends_with(".zip") || !cand.archive_paths.is_empty();
            views.push(SubtitleCandidateView {
                candidate_id: cid.clone(),
                install_id: install_id.to_string(),
                id: cand.id.clone(),
                title: cand.title.clone(),
                language: cand.language.clone(),
                is_archive_hint,
            });
            guard.insert(
                cid,
                StoredSubtitleCandidate {
                    install_id: install_id.to_string(),
                    install_rev,
                    expected_generation,
                    candidate: cand,
                    expires_at,
                },
            );
        }
        views
    }

    pub fn get_subtitle(
        &self,
        candidate_id: &str,
        expected_generation: u64,
    ) -> AppResult<StoredSubtitleCandidate> {
        let now = Instant::now();
        let guard = self.subtitles.read().unwrap_or_else(|e| e.into_inner());
        match guard.get(candidate_id) {
            Some(entry) if entry.expires_at > now => {
                if entry.expected_generation != expected_generation {
                    return Err(AppError::non_retryable(
                        "rexscript.subtitle.staleGeneration",
                        "Subtitle candidate belongs to a previous playback session",
                    ));
                }
                Ok(entry.clone())
            }
            _ => Err(AppError::non_retryable(
                "rexscript.subtitle.expiredCandidate",
                "Subtitle candidate reference is missing or expired",
            )),
        }
    }

    /// Register Stage-1 danmu search results into opaque `(generation, installId, installRev)` refs (H8).
    pub fn register_danmu_animes(
        &self,
        install_id: &str,
        install_rev: i64,
        expected_generation: u64,
        animes: Vec<DanmuAnime>,
    ) -> Vec<PlayerDanmuAnimeView> {
        let now = Instant::now();
        let expires_at = now + CANDIDATE_TTL;
        let mut a_guard = self.danmu_animes.write().unwrap_or_else(|e| e.into_inner());
        let mut e_guard = self
            .danmu_episodes
            .write()
            .unwrap_or_else(|e| e.into_inner());
        a_guard.retain(|_, v| v.expires_at > now);
        e_guard.retain(|_, v| v.expires_at > now);
        if a_guard.len() > MAX_STORED_CANDIDATES {
            a_guard.clear();
        }
        if e_guard.len() > MAX_STORED_CANDIDATES * 4 {
            e_guard.clear();
        }

        let mut views = Vec::with_capacity(animes.len());
        for anime in animes {
            let anime_ref = Uuid::new_v4().to_string();
            a_guard.insert(
                anime_ref.clone(),
                StoredDanmuAnimeRef {
                    install_id: install_id.to_string(),
                    install_rev,
                    expected_generation,
                    raw_anime_id: anime.anime_id,
                    expires_at,
                },
            );
            let mut ep_views = Vec::with_capacity(anime.episodes.len());
            for ep in anime.episodes {
                let ep_ref = Uuid::new_v4().to_string();
                e_guard.insert(
                    ep_ref.clone(),
                    StoredDanmuEpisodeRef {
                        install_id: install_id.to_string(),
                        install_rev,
                        expected_generation,
                        raw_episode_id: ep.episode_id,
                        expires_at,
                    },
                );
                ep_views.push(PlayerDanmuEpisodeView {
                    episode_ref: ep_ref,
                    episode_title: ep.episode_title,
                    episode_number: ep.episode_number,
                });
            }
            views.push(PlayerDanmuAnimeView {
                anime_ref,
                anime_title: anime.anime_title,
                anime_type: anime.anime_type,
                episodes: ep_views,
            });
        }
        views
    }

    pub fn resolve_danmu_anime(
        &self,
        anime_ref: &str,
        install_id: &str,
        expected_generation: u64,
    ) -> AppResult<StoredDanmuAnimeRef> {
        let now = Instant::now();
        let guard = self.danmu_animes.read().unwrap_or_else(|e| e.into_inner());
        match guard.get(anime_ref) {
            Some(entry)
                if entry.expires_at > now
                    && entry.install_id == install_id
                    && entry.expected_generation == expected_generation =>
            {
                Ok(entry.clone())
            }
            _ => Err(AppError::non_retryable(
                "rexscript.danmu.expiredCandidate",
                "Danmu anime reference is missing, expired, or belongs to another playback session",
            )),
        }
    }

    pub fn register_danmu_episodes(
        &self,
        install_id: &str,
        install_rev: i64,
        expected_generation: u64,
        episodes: Vec<DanmuEpisode>,
    ) -> Vec<PlayerDanmuEpisodeView> {
        let now = Instant::now();
        let expires_at = now + CANDIDATE_TTL;
        let mut e_guard = self
            .danmu_episodes
            .write()
            .unwrap_or_else(|e| e.into_inner());
        e_guard.retain(|_, v| v.expires_at > now);
        if e_guard.len() > MAX_STORED_CANDIDATES * 4 {
            e_guard.clear();
        }
        let mut views = Vec::with_capacity(episodes.len());
        for ep in episodes {
            let ep_ref = Uuid::new_v4().to_string();
            e_guard.insert(
                ep_ref.clone(),
                StoredDanmuEpisodeRef {
                    install_id: install_id.to_string(),
                    install_rev,
                    expected_generation,
                    raw_episode_id: ep.episode_id,
                    expires_at,
                },
            );
            views.push(PlayerDanmuEpisodeView {
                episode_ref: ep_ref,
                episode_title: ep.episode_title,
                episode_number: ep.episode_number,
            });
        }
        views
    }

    pub fn resolve_danmu_episode(
        &self,
        episode_ref: &str,
        install_id: &str,
        expected_generation: u64,
    ) -> AppResult<StoredDanmuEpisodeRef> {
        let now = Instant::now();
        let guard = self
            .danmu_episodes
            .read()
            .unwrap_or_else(|e| e.into_inner());
        match guard.get(episode_ref) {
            Some(entry)
                if entry.expires_at > now
                    && entry.install_id == install_id
                    && entry.expected_generation == expected_generation =>
            {
                Ok(entry.clone())
            }
            _ => Err(AppError::non_retryable(
                "rexscript.danmu.expiredCandidate",
                "Danmu episode reference is missing, expired, or belongs to another playback session",
            )),
        }
    }

    pub fn revoke_generation_candidates(&self, generation: u64) {
        if let Ok(mut g) = self.subtitles.write() {
            g.retain(|_, v| v.expected_generation != generation);
        }
        if let Ok(mut g) = self.danmu_animes.write() {
            g.retain(|_, v| v.expected_generation != generation);
        }
        if let Ok(mut g) = self.danmu_episodes.write() {
            g.retain(|_, v| v.expected_generation != generation);
        }
    }

    pub fn revoke_install_candidates(&self, install_id: &str) {
        if let Ok(mut g) = self.streams.write() {
            g.retain(|_, v| v.install_id != install_id);
        }
        if let Ok(mut g) = self.subtitles.write() {
            g.retain(|_, v| v.install_id != install_id);
        }
        if let Ok(mut g) = self.danmu_animes.write() {
            g.retain(|_, v| v.install_id != install_id);
        }
        if let Ok(mut g) = self.danmu_episodes.write() {
            g.retain(|_, v| v.install_id != install_id);
        }
    }
}

// ============================================================================
// Controlled Plugin Media Loopback Proxy (Streaming Range + Strict HLS)
// ============================================================================

/// Shared session state linking a parent plugin playback lease and ALL its HLS child leases (M1).
struct MediaSessionState {
    generation: AtomicU64,
    cancel: CancellationToken,
    /// Deduplicates child URI leases `(url|headers_hash) -> token` and caps total child leases per session.
    child_tokens: std::sync::Mutex<HashMap<String, String>>,
}

#[derive(Clone)]
struct PluginMediaLease {
    upstream_url: Url,
    headers: BTreeMap<String, String>,
    session: Arc<MediaSessionState>,
    catalog: Option<Arc<CatalogMediaPolicy>>,
    subtitle: bool,
    expires_at: Instant,
}

struct RunningMediaProxy {
    port: u16,
    net: Arc<RexNetService>,
    leases: Arc<RwLock<HashMap<String, PluginMediaLease>>>,
    shutdown: CancellationToken,
    conn_sem: Arc<Semaphore>,
}

/// Dedicated `127.0.0.1` loopback proxy for egress-validated plugin HTTP media & HLS streams.
#[derive(Clone)]
pub struct PluginMediaProxy {
    net: Arc<RexNetService>,
    start_lock: Arc<Mutex<()>>,
    running: Arc<RwLock<Option<Arc<RunningMediaProxy>>>>,
}

impl PluginMediaProxy {
    pub fn new(net: Arc<RexNetService>) -> Self {
        Self {
            net,
            start_lock: Arc::new(Mutex::new(())),
            running: Arc::new(RwLock::new(None)),
        }
    }

    pub async fn ensure_started(&self) -> AppResult<u16> {
        if let Some(p) = self.port() {
            return Ok(p);
        }
        let _guard = self.start_lock.lock().await;
        if let Some(p) = self.port() {
            return Ok(p);
        }

        let listener = bind_exclusive_loopback()?;
        let port = listener
            .local_addr()
            .map_err(|e| AppError::internal(format!("Plugin media proxy addr error: {e}")))?
            .port();

        let running = Arc::new(RunningMediaProxy {
            port,
            net: self.net.clone(),
            leases: Arc::new(RwLock::new(HashMap::new())),
            shutdown: CancellationToken::new(),
            conn_sem: Arc::new(Semaphore::new(MAX_PROXY_CONNS)),
        });

        let r_clone = running.clone();
        tokio::spawn(async move {
            accept_loop(listener, r_clone).await;
        });

        *self.running.write().unwrap_or_else(|e| e.into_inner()) = Some(running);
        info!(
            port,
            "Started controlled RexScript plugin media loopback proxy"
        );
        Ok(port)
    }

    pub fn port(&self) -> Option<u16> {
        self.running
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|r| r.port))
    }

    /// Mint a capability URL for an egress-validated plugin media URL.
    /// Call `bind_generation(token, gen)` once the player assigns the real generation.
    pub async fn mint_lease(
        &self,
        upstream_url: &str,
        raw_headers: &BTreeMap<String, String>,
        generation: u64,
    ) -> AppResult<(String, String)> {
        let validated = validate_egress_url(upstream_url, false)?;
        self.mint_validated_lease(
            validated,
            filter_plugin_headers(raw_headers),
            generation,
            None,
            false,
        )
        .await
    }

    /// Only call with media and headers derived from an authenticated catalog's PlaybackInfo.
    pub async fn mint_catalog_lease(
        &self,
        upstream: Url,
        headers: BTreeMap<String, String>,
        generation: u64,
        policy: Arc<CatalogMediaPolicy>,
        subtitle: bool,
    ) -> AppResult<String> {
        policy.validate_target(&upstream, !policy.is_same_origin(&upstream))?;
        self.mint_validated_lease(upstream, headers, generation, Some(policy), subtitle)
            .await
            .map(|(_, url)| url)
    }

    async fn mint_validated_lease(
        &self,
        validated: Url,
        headers: BTreeMap<String, String>,
        generation: u64,
        catalog: Option<Arc<CatalogMediaPolicy>>,
        subtitle: bool,
    ) -> AppResult<(String, String)> {
        let port = self.ensure_started().await?;

        let running = self
            .running
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| AppError::internal("Plugin media proxy unavailable"))?;

        let token = generate_token()?;
        let ext = if subtitle {
            catalog::subtitle_extension(&validated)
        } else {
            guess_media_ext(&validated)
        };
        let session = Arc::new(MediaSessionState {
            generation: AtomicU64::new(generation),
            cancel: CancellationToken::new(),
            child_tokens: std::sync::Mutex::new(HashMap::new()),
        });
        let lease = PluginMediaLease {
            upstream_url: validated,
            headers,
            session,
            expires_at: Instant::now()
                + Duration::from_secs(if catalog.is_some() {
                    4 * 60 * 60
                } else {
                    60 * 60
                }),
            catalog,
            subtitle,
        };

        {
            let mut map = running.leases.write().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            map.retain(|_, l| l.expires_at > now && !l.session.cancel.is_cancelled());
            map.insert(token.clone(), lease);
        }

        let url = format!("http://127.0.0.1:{port}/v1/p/{token}/stream.{ext}");
        Ok((token, url))
    }

    pub fn bind_generation(&self, token: &str, generation: u64) {
        if let Some(running) = self.running.read().ok().and_then(|g| g.clone()) {
            if let Ok(map) = running.leases.read() {
                if let Some(lease) = map.get(token) {
                    // Updates parent AND every child lease sharing `lease.session` atomically (M1).
                    lease.session.generation.store(generation, Ordering::SeqCst);
                }
            }
        }
    }

    pub fn revoke_token(&self, token: &str) {
        if let Some(running) = self.running.read().ok().and_then(|g| g.clone()) {
            let session_to_cancel = {
                let mut map = running.leases.write().unwrap_or_else(|e| e.into_inner());
                let removed = map.remove(token);
                if let Some(ref lease) = removed {
                    lease.session.cancel.cancel();
                    let target = lease.session.clone();
                    map.retain(|_, other| !Arc::ptr_eq(&other.session, &target));
                }
                removed.map(|l| l.session)
            };
            if let Some(s) = session_to_cancel {
                s.cancel.cancel();
            }
        }
    }

    pub fn revoke_generation(&self, generation: u64) {
        if let Some(running) = self.running.read().ok().and_then(|g| g.clone()) {
            if let Ok(mut map) = running.leases.write() {
                map.retain(|_, lease| {
                    if lease.session.generation.load(Ordering::SeqCst) == generation {
                        lease.session.cancel.cancel();
                        false
                    } else {
                        true
                    }
                });
            }
        }
    }

    pub fn shutdown(&self) {
        if let Some(running) = self.running.write().ok().and_then(|mut g| g.take()) {
            running.shutdown.cancel();
            if let Ok(mut map) = running.leases.write() {
                for (_, lease) in map.drain() {
                    lease.session.cancel.cancel();
                }
            }
        }
    }
}

fn generate_token() -> AppResult<String> {
    let mut raw = [0u8; 32];
    getrandom::fill(&mut raw)
        .map_err(|e| AppError::internal(format!("Media proxy randomness failed: {e}")))?;
    Ok(URL_SAFE_NO_PAD.encode(raw))
}

fn guess_media_ext(url: &Url) -> &'static str {
    let path = url.path().to_ascii_lowercase();
    if path.ends_with(".m3u8") {
        "m3u8"
    } else if path.ends_with(".mp4") {
        "mp4"
    } else if path.ends_with(".mkv") {
        "mkv"
    } else if path.ends_with(".ts") {
        "ts"
    } else if path.ends_with(".webm") {
        "webm"
    } else {
        "bin"
    }
}

fn bind_exclusive_loopback() -> AppResult<TcpListener> {
    let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))
        .map_err(|e| AppError::internal(format!("Failed creating loopback socket: {e}")))?;
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::io::AsRawSocket;
        const SOL_SOCKET: i32 = 0xFFFF;
        const SO_EXCLUSIVEADDRUSE: i32 = !0x0004;
        #[link(name = "ws2_32")]
        extern "system" {
            fn setsockopt(
                s: usize,
                level: i32,
                optname: i32,
                optval: *const i32,
                optlen: i32,
            ) -> i32;
        }
        let val: i32 = 1;
        let rc = unsafe {
            setsockopt(
                socket.as_raw_socket() as usize,
                SOL_SOCKET,
                SO_EXCLUSIVEADDRUSE,
                &val,
                std::mem::size_of::<i32>() as i32,
            )
        };
        if rc != 0 {
            warn!("SO_EXCLUSIVEADDRUSE failed on plugin media proxy socket");
        }
    }
    let addr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0));
    socket
        .bind(&addr.into())
        .map_err(|e| AppError::internal(format!("Failed binding plugin media proxy: {e}")))?;
    socket
        .listen(64)
        .map_err(|e| AppError::internal(format!("Failed listening plugin media proxy: {e}")))?;
    socket
        .set_nonblocking(true)
        .map_err(|e| AppError::internal(format!("Failed setting nonblocking: {e}")))?;
    let std_listener: std::net::TcpListener = socket.into();
    TcpListener::from_std(std_listener)
        .map_err(|e| AppError::internal(format!("Failed adopting tokio TcpListener: {e}")))
}

async fn accept_loop(listener: TcpListener, running: Arc<RunningMediaProxy>) {
    loop {
        tokio::select! {
            _ = running.shutdown.cancelled() => break,
            accepted = listener.accept() => {
                let Ok((stream, _)) = accepted else { continue };
                let Ok(permit) = running.conn_sem.clone().try_acquire_owned() else {
                    drop(stream);
                    continue;
                };
                let r = running.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    let io = TokioIo::new(stream);
                    let svc = service_fn(move |req| handle_media_proxy_request(req, r.clone()));
                    let conn = http1::Builder::new()
                        .timer(TokioTimer::new())
                        .header_read_timeout(Duration::from_secs(10))
                        .serve_connection(io, svc);
                    if let Err(err) = conn.await {
                        debug!(error = %err, "Plugin media proxy connection closed");
                    }
                });
            }
        }
    }
}

/// Hyper Body adapter forwarding a `tokio::sync::mpsc` chunk stream with immediate cancel abort (H1).
struct ChannelStreamBody {
    first: Option<Bytes>,
    rx: mpsc::Receiver<AppResult<Bytes>>,
    cancel: CancellationToken,
}

impl Body for ChannelStreamBody {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        if self.cancel.is_cancelled() {
            return Poll::Ready(Some(Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "Plugin media lease cancelled",
            ))));
        }
        if let Some(chunk) = self.first.take() {
            if !chunk.is_empty() {
                return Poll::Ready(Some(Ok(Frame::data(chunk))));
            }
        }
        match self.rx.poll_recv(cx) {
            Poll::Ready(Some(Ok(bytes))) => Poll::Ready(Some(Ok(Frame::data(bytes)))),
            Poll::Ready(Some(Err(err))) => Poll::Ready(Some(Err(io::Error::other(err.message)))),
            Poll::Ready(None) => Poll::Ready(None),
            Poll::Pending => Poll::Pending,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MediaKind {
    HlsPlaylist,
    UnsupportedManifest,
    BinaryMedia,
}

async fn handle_media_proxy_request(
    req: Request<Incoming>,
    running: Arc<RunningMediaProxy>,
) -> Result<Response<BoxBody>, Infallible> {
    let method = req.method().clone();
    if method != Method::GET && method != Method::HEAD {
        return Ok(empty_status(StatusCode::METHOD_NOT_ALLOWED));
    }
    if req.headers().contains_key(ORIGIN) || req.headers().contains_key("sec-fetch-site") {
        return Ok(empty_status(StatusCode::FORBIDDEN));
    }
    if req.uri().authority().is_some() || req.uri().query().is_some() {
        return Ok(empty_status(StatusCode::BAD_REQUEST));
    }
    let expected_host = format!("127.0.0.1:{}", running.port);
    let host_ok = req.headers().get_all(HOST).iter().count() == 1
        && req
            .headers()
            .get(HOST)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|h| h.eq_ignore_ascii_case(&expected_host));
    if !host_ok {
        return Ok(empty_status(StatusCode::FORBIDDEN));
    }

    let path = req.uri().path();
    let Some(rest) = path.strip_prefix("/v1/p/") else {
        return Ok(empty_status(StatusCode::NOT_FOUND));
    };
    let Some((token, _)) = rest.split_once('/') else {
        return Ok(empty_status(StatusCode::NOT_FOUND));
    };

    let lease = {
        let map = running.leases.read().unwrap_or_else(|e| e.into_inner());
        match map.get(token) {
            Some(l) if l.expires_at > Instant::now() && !l.session.cancel.is_cancelled() => {
                l.clone()
            }
            _ => return Ok(empty_status(StatusCode::NOT_FOUND)),
        }
    };

    let mut upstream_headers = lease.headers.clone();
    // B3: Request uncompressed media so binary streams can be sniffed & streamed without compression ambiguity.
    upstream_headers.insert("Accept-Encoding".to_string(), "identity".to_string());
    if let Some(range_hdr) = req.headers().get(RANGE).and_then(|v| v.to_str().ok()) {
        upstream_headers.insert("Range".to_string(), range_hdr.to_string());
    }

    let stream_res = if let Some(policy) = &lease.catalog {
        policy
            .fetch(
                method.clone(),
                &lease.upstream_url,
                &upstream_headers,
                lease.subtitle,
                lease.session.cancel.clone(),
            )
            .await
    } else {
        running
            .net
            .fetch_controlled_media_stream(
                method.clone(),
                lease.upstream_url.as_str(),
                &upstream_headers,
                Duration::from_secs(30),
                lease.session.cancel.clone(),
            )
            .await
    };

    let mut media_stream = match stream_res {
        Ok(res) => res,
        Err(err) => {
            warn!(code = %err.code, "Controlled plugin media fetch failed");
            return Ok(empty_status(StatusCode::BAD_GATEWAY));
        }
    };

    let content_type = media_stream
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.clone())
        .unwrap_or_else(|| "application/octet-stream".to_string());

    // True HEAD support without downloading upstream body (H1)
    if method == Method::HEAD {
        if classify_media_kind_for(&media_stream.final_url, &content_type, &[], lease.subtitle)
            == MediaKind::UnsupportedManifest
        {
            return Ok(empty_status(StatusCode::BAD_GATEWAY));
        }
        let http_status =
            StatusCode::from_u16(media_stream.status).unwrap_or(StatusCode::BAD_GATEWAY);
        let mut builder = Response::builder()
            .status(http_status)
            .header(CONTENT_TYPE, content_type)
            .header(CACHE_CONTROL, "no-store")
            .header("X-Content-Type-Options", "nosniff");
        for hdr in ["content-length", "accept-ranges", "content-range"] {
            if let Some((_, val)) = media_stream
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(hdr))
            {
                if let Ok(hv) = HeaderValue::from_str(val) {
                    builder = builder.header(hdr, hv);
                }
            }
        }
        return Ok(builder
            .body(
                Full::new(Bytes::new())
                    .map_err(|never| match never {})
                    .boxed(),
            )
            .unwrap_or_else(|_| empty_status(StatusCode::INTERNAL_SERVER_ERROR)));
    }

    // B3: Inspect ALL `Content-Encoding` header occurrences & comma-separated tokens!
    // Never ignore a subsequent encoding after `identity` (e.g. `Content-Encoding: identity` + `Content-Encoding: gzip`).
    // Streaming-decompress a single `gzip`/`deflate` layer into plaintext before sniffing; reject stacked or unknown encodings with 502.
    let content_encodings: Vec<String> = media_stream
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("content-encoding"))
        .flat_map(|(_, v)| v.split(','))
        .map(|tok| tok.trim().to_ascii_lowercase())
        .filter(|tok| !tok.is_empty() && tok != "identity")
        .collect();

    let mut was_decompressed = false;
    if content_encodings.len() > 1 {
        warn!(encodings = ?content_encodings, "Rejected multi-layer Content-Encoding in PluginMediaProxy");
        return Ok(empty_status(StatusCode::BAD_GATEWAY));
    } else if let Some(enc) = content_encodings.first() {
        match spawn_streaming_decompressor(enc, media_stream.body_rx, lease.session.cancel.clone())
        {
            Ok(decoded_rx) => {
                media_stream.body_rx = decoded_rx;
                media_stream.headers.retain(|(k, _)| {
                    !k.eq_ignore_ascii_case("content-encoding")
                        && !k.eq_ignore_ascii_case("content-length")
                });
                was_decompressed = true;
            }
            Err(_) => {
                warn!(encoding = %enc, "Rejected uninspectable Content-Encoding in PluginMediaProxy");
                return Ok(empty_status(StatusCode::BAD_GATEWAY));
            }
        }
    }

    // Accumulate up to 4 KiB across chunks before sniffing so markers split across chunk
    // boundaries (`#EXT` + `M3U`, `<?x` + `ml`, leading whitespace > 512 B, etc.) can NEVER slip past (Blocker 3).
    const SNIFF_PREFIX_BYTES: usize = 4096;
    let mut prefix_buf: Vec<u8> = Vec::new();
    let mut body_eof = false;
    while prefix_buf.len() < SNIFF_PREFIX_BYTES {
        match media_stream.body_rx.recv().await {
            Some(Ok(b)) => {
                if !b.is_empty() {
                    prefix_buf.extend_from_slice(&b);
                }
            }
            Some(Err(_)) => return Ok(empty_status(StatusCode::BAD_GATEWAY)),
            None => {
                body_eof = true;
                break;
            }
        }
    }
    let first_chunk = Bytes::from(prefix_buf);

    let initial_kind = classify_media_kind_for(
        &media_stream.final_url,
        &content_type,
        &first_chunk,
        lease.subtitle,
    );

    if initial_kind == MediaKind::UnsupportedManifest {
        warn!("Rejected unsupported/unvalidated manifest format in PluginMediaProxy");
        return Ok(empty_status(StatusCode::BAD_GATEWAY));
    }

    if lease.subtitle && initial_kind != MediaKind::BinaryMedia {
        return Ok(empty_status(StatusCode::BAD_GATEWAY));
    }

    if initial_kind == MediaKind::HlsPlaylist && (200..300).contains(&media_stream.status) {
        let mut raw_buf = Vec::from(first_chunk.as_ref());
        if !body_eof {
            while let Some(next) = media_stream.body_rx.recv().await {
                let chunk = match next {
                    Ok(c) => c,
                    Err(_) => return Ok(empty_status(StatusCode::BAD_GATEWAY)),
                };
                if raw_buf.len().saturating_add(chunk.len()) > MAX_HLS_PLAYLIST_BYTES {
                    return Ok(empty_status(StatusCode::BAD_GATEWAY));
                }
                raw_buf.extend_from_slice(&chunk);
            }
        }

        let decoded = if was_decompressed {
            raw_buf
        } else {
            match decode_http_content_encoding(
                &media_stream.headers,
                &raw_buf,
                MAX_HLS_PLAYLIST_BYTES,
            ) {
                Ok(d) => d,
                Err(_) => return Ok(empty_status(StatusCode::BAD_GATEWAY)),
            }
        };

        let post_kind = classify_media_kind(&media_stream.final_url, &content_type, &decoded);
        if post_kind == MediaKind::UnsupportedManifest {
            return Ok(empty_status(StatusCode::BAD_GATEWAY));
        }

        let final_body = if post_kind == MediaKind::HlsPlaylist {
            let Ok(text) = std::str::from_utf8(&decoded) else {
                return Ok(empty_status(StatusCode::BAD_GATEWAY));
            };
            let effective_headers = if media_stream.crossed_origin {
                lease
                    .headers
                    .iter()
                    .filter(|(k, _)| is_cross_origin_safe_header(k))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            } else {
                lease.headers.clone()
            };
            match rewrite_hls_playlist(
                text,
                &media_stream.final_url,
                &effective_headers,
                &lease,
                &running,
            ) {
                Ok(rewritten) => rewritten.into_bytes(),
                Err(err) => {
                    warn!(code = %err.code, msg = %err.message, "Rejected unsafe HLS playlist");
                    return Ok(empty_status(StatusCode::BAD_GATEWAY));
                }
            }
        } else {
            decoded
        };

        let http_status =
            StatusCode::from_u16(media_stream.status).unwrap_or(StatusCode::BAD_GATEWAY);
        return Ok(Response::builder()
            .status(http_status)
            .header(CONTENT_TYPE, content_type)
            .header(CACHE_CONTROL, "no-store")
            .header("X-Content-Type-Options", "nosniff")
            .header(CONTENT_LENGTH, final_body.len().to_string())
            .body(
                Full::new(Bytes::from(final_body))
                    .map_err(|never| match never {})
                    .boxed(),
            )
            .unwrap_or_else(|_| empty_status(StatusCode::INTERNAL_SERVER_ERROR)));
    }

    // Binary media: stream directly chunk-by-chunk with NO 16 MiB cap (H1)!
    let http_status = StatusCode::from_u16(media_stream.status).unwrap_or(StatusCode::BAD_GATEWAY);
    let mut builder = Response::builder()
        .status(http_status)
        .header(CONTENT_TYPE, content_type)
        .header(CACHE_CONTROL, "no-store")
        .header("X-Content-Type-Options", "nosniff");

    for (hdr, name) in [
        ("content-length", CONTENT_LENGTH),
        ("accept-ranges", ACCEPT_RANGES),
        ("content-range", CONTENT_RANGE),
    ] {
        if let Some((_, val)) = media_stream
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(hdr))
        {
            if let Ok(hv) = HeaderValue::from_str(val) {
                builder = builder.header(name, hv);
            }
        }
    }

    let body: BoxBody = ChannelStreamBody {
        first: if first_chunk.is_empty() {
            None
        } else {
            Some(first_chunk)
        },
        rx: media_stream.body_rx,
        cancel: lease.session.cancel.clone(),
    }
    .boxed();

    Ok(builder
        .body(body)
        .unwrap_or_else(|_| empty_status(StatusCode::INTERNAL_SERVER_ERROR)))
}

fn empty_status(status: StatusCode) -> Response<BoxBody> {
    Response::builder()
        .status(status)
        .header(CACHE_CONTROL, "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .body(
            Full::new(Bytes::new())
                .map_err(|never| match never {})
                .boxed(),
        )
        .unwrap()
}

/// Classify response as HLS playlist, unsupported manifest (must reject!), or binary media (Blocker 3).
/// Inspects the ENTIRE accumulated prefix sample (up to 4 KiB) safely via `from_utf8_lossy`.
fn classify_media_kind(url: &Url, content_type: &str, sample: &[u8]) -> MediaKind {
    classify_media_kind_for(url, content_type, sample, false)
}

fn classify_media_kind_for(
    url: &Url,
    content_type: &str,
    sample: &[u8],
    is_subtitle: bool,
) -> MediaKind {
    let ct = content_type.trim().to_ascii_lowercase();
    let path = url.path().to_ascii_lowercase();
    let sniff_slice = &sample[..sample.len().min(4096)];
    let sniff_cow = String::from_utf8_lossy(sniff_slice);
    let sniff_trimmed = sniff_cow.trim_start_matches('\u{feff}').trim_start();
    let sniff_upper = sniff_trimmed.to_ascii_uppercase();

    // 1. HLS playlist detection (extension, MIME, or #EXTM3U header even when < 64 bytes)
    if sniff_upper.starts_with("#EXTM3U") || ct.contains("mpegurl") || path.ends_with(".m3u8") {
        return MediaKind::HlsPlaylist;
    }

    // 2. Explicitly reject unsupported manifest/playlist/text-redirect formats so FFmpeg/mpv
    // can NEVER follow unvalidated external references (Blocker 3).
    if path.ends_with(".mpd")
        || path.ends_with(".pls")
        || path.ends_with(".asx")
        || path.ends_with(".xspf")
        || path.ends_with(".m3u")
        || path.ends_with(".smil")
        || ct.contains("dash+xml")
        || ct.contains("x-scpls")
        || ct.contains("xspf+xml")
        || ct.contains("text/html")
        || ct.contains("application/xml")
        || ct.contains("text/xml")
        || sniff_upper.starts_with("<MPD")
        || sniff_upper.starts_with("<?XML")
        || sniff_upper.starts_with("[PLAYLIST]")
        || sniff_upper.starts_with("<ASX")
        || sniff_upper.starts_with("<!DOCTYPE HTML")
        || sniff_upper.starts_with("<HTML")
        || sniff_upper.starts_with("#EXT")
        || sniff_upper.starts_with("# MPV")
        || sniff_upper.starts_with("HTTP://")
        || sniff_upper.starts_with("HTTPS://")
        || sniff_upper.starts_with("FILE://")
        || sniff_upper.starts_with("SMB://")
    {
        return MediaKind::UnsupportedManifest;
    }

    // Plain-text responses containing URLs (e.g., raw .m3u without #EXTM3U) must also be rejected
    // for media streams; subtitle files (e.g. Aegisub .ass / .vtt / .srt) legitimately contain URLs.
    if !is_subtitle
        && ct.starts_with("text/")
        && (sniff_upper.contains("HTTP://")
            || sniff_upper.contains("HTTPS://")
            || sniff_upper.contains("FILE://")
            || sniff_upper.contains("SMB://"))
    {
        return MediaKind::UnsupportedManifest;
    }

    MediaKind::BinaryMedia
}

/// Rewrite EVERY segment, variant playlist, key, map, and rendition URI in an HLS M3U8 playlist
/// into controlled `127.0.0.1` child leases after validating each target against `EgressPolicy`.
/// Handles MULTIPLE `URI="..."` attributes on the same tag line case-insensitively (Blocker 3).
pub fn rewrite_hls_playlist_with_mint<F>(
    playlist: &str,
    base_url: &Url,
    parent_headers: &BTreeMap<String, String>,
    mint_child: F,
) -> AppResult<String>
where
    F: FnMut(Url, BTreeMap<String, String>) -> AppResult<String>,
{
    rewrite_hls_with_policy(
        playlist,
        base_url,
        parent_headers,
        |url| validate_egress_url(url.as_str(), false).map(|_| ()),
        mint_child,
    )
}

fn rewrite_hls_with_policy<F>(
    playlist: &str,
    base_url: &Url,
    parent_headers: &BTreeMap<String, String>,
    validate: impl Fn(&Url) -> AppResult<()>,
    mut mint_child: F,
) -> AppResult<String>
where
    F: FnMut(Url, BTreeMap<String, String>) -> AppResult<String>,
{
    let mut out = String::with_capacity(playlist.len() + 256);
    for raw_line in playlist.lines() {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() {
            out.push('\n');
            continue;
        }
        if trimmed.starts_with('#') {
            let rewritten = rewrite_all_tag_uri_attrs(
                line,
                base_url,
                parent_headers,
                &validate,
                &mut mint_child,
            )?;
            out.push_str(&rewritten);
            out.push('\n');
            continue;
        }

        // Non-comment line is a segment or variant playlist URI
        let joined = base_url.join(trimmed).map_err(|_| {
            AppError::non_retryable(
                "rexscript.http.blockedTarget",
                "HLS playlist contains malformed URI",
            )
        })?;
        validate(&joined)?;
        let child_headers = derive_child_headers(base_url, &joined, parent_headers);
        let proxied = mint_child(joined, child_headers)?;
        out.push_str(&proxied);
        out.push('\n');
    }
    Ok(out)
}

/// Loop across an entire HLS tag line rewriting EVERY `URI=...` attribute — quoted (`"..."`, `'...'`)
/// AND unquoted (`URI=http://...`) as accepted by FFmpeg's attribute parser (Blocker 3).
fn rewrite_all_tag_uri_attrs<F>(
    line: &str,
    base_url: &Url,
    parent_headers: &BTreeMap<String, String>,
    validate: &impl Fn(&Url) -> AppResult<()>,
    mint_child: &mut F,
) -> AppResult<String>
where
    F: FnMut(Url, BTreeMap<String, String>) -> AppResult<String>,
{
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len() + 64);
    let mut cursor = 0usize;

    while cursor < bytes.len() {
        let Some(span) = find_next_uri_attr(line, cursor)? else {
            out.push_str(&line[cursor..]);
            break;
        };
        out.push_str(&line[cursor..span.replace_start]);
        let raw_uri = line[span.val_start..span.val_end].trim();
        if raw_uri.is_empty() {
            return Err(AppError::non_retryable(
                "rexscript.http.blockedTarget",
                "HLS tag contains empty URI attribute",
            ));
        }
        let joined = base_url.join(raw_uri).map_err(|_| {
            AppError::non_retryable(
                "rexscript.http.blockedTarget",
                "HLS tag contains malformed URI attribute",
            )
        })?;
        validate(&joined)?;
        let child_headers = derive_child_headers(base_url, &joined, parent_headers);
        let proxied = mint_child(joined, child_headers)?;
        if span.wrap_in_quotes {
            out.push('"');
            out.push_str(&proxied);
            out.push('"');
        } else {
            out.push_str(&proxied);
        }
        cursor = span.replace_end;
    }

    Ok(out)
}

struct UriAttrSpan {
    replace_start: usize,
    replace_end: usize,
    val_start: usize,
    val_end: usize,
    wrap_in_quotes: bool,
}

fn find_next_uri_attr(line: &str, from: usize) -> AppResult<Option<UriAttrSpan>> {
    let bytes = line.as_bytes();
    let mut i = from;
    while i + 4 <= bytes.len() {
        let boundary_ok = i == 0 || matches!(bytes[i - 1], b',' | b':' | b' ' | b'\t');
        if boundary_ok
            && bytes[i].eq_ignore_ascii_case(&b'u')
            && bytes[i + 1].eq_ignore_ascii_case(&b'r')
            && bytes[i + 2].eq_ignore_ascii_case(&b'i')
        {
            // Allow optional ASCII whitespace around `=` (defensive against lenient parsers)
            let mut eq_idx = i + 3;
            while eq_idx < bytes.len() && matches!(bytes[eq_idx], b' ' | b'\t') {
                eq_idx += 1;
            }
            if eq_idx >= bytes.len() || bytes[eq_idx] != b'=' {
                i += 1;
                continue;
            }
            let mut val_pos = eq_idx + 1;
            while val_pos < bytes.len() && matches!(bytes[val_pos], b' ' | b'\t') {
                val_pos += 1;
            }
            if val_pos >= bytes.len() {
                return Err(AppError::non_retryable(
                    "rexscript.http.blockedTarget",
                    "Malformed empty URI attribute in HLS tag",
                ));
            }
            let quote = bytes[val_pos];
            if quote == b'"' || quote == b'\'' {
                let val_start = val_pos + 1;
                let Some(rel_end) = line[val_start..].find(quote as char) else {
                    return Err(AppError::non_retryable(
                        "rexscript.http.blockedTarget",
                        "Malformed unterminated quoted URI attribute in HLS tag",
                    ));
                };
                let val_end = val_start + rel_end;
                return Ok(Some(UriAttrSpan {
                    replace_start: val_start,
                    replace_end: val_end,
                    val_start,
                    val_end,
                    wrap_in_quotes: false,
                }));
            } else {
                // Unquoted URI value (accepted by FFmpeg attribute parser!): ends at `,` or whitespace or EOL
                let mut val_end = val_pos;
                while val_end < bytes.len()
                    && !matches!(bytes[val_end], b',' | b' ' | b'\t' | b'\r' | b'\n')
                {
                    val_end += 1;
                }
                return Ok(Some(UriAttrSpan {
                    replace_start: val_pos,
                    replace_end: val_end,
                    val_start: val_pos,
                    val_end,
                    wrap_in_quotes: true,
                }));
            }
        }
        i += 1;
    }
    Ok(None)
}

/// Streaming decompressor for `gzip` / `deflate` upstream media responses (B3, H1).
/// Ensures compressed payloads are ALWAYS decompressed and classified before reaching libmpv,
/// while still supporting arbitrarily large streaming binary media without a 2 MiB cap.
fn spawn_streaming_decompressor(
    encoding: &str,
    mut raw_rx: mpsc::Receiver<AppResult<Bytes>>,
    cancel: CancellationToken,
) -> AppResult<mpsc::Receiver<AppResult<Bytes>>> {
    enum Mode {
        Gzip,
        Deflate,
    }
    let mode = match encoding {
        "gzip" | "x-gzip" => Mode::Gzip,
        "deflate" => Mode::Deflate,
        _ => {
            return Err(AppError::non_retryable(
                "rexscript.http.decodeFailed",
                format!("Unsupported streaming Content-Encoding '{encoding}'"),
            ));
        }
    };
    let (out_tx, out_rx) = mpsc::channel(8);
    tokio::spawn(async move {
        use std::io::Write;
        enum Dec {
            Gzip(flate2::write::GzDecoder<Vec<u8>>),
            Deflate(flate2::write::ZlibDecoder<Vec<u8>>),
        }
        impl Dec {
            fn write_chunk(&mut self, data: &[u8]) -> io::Result<Vec<u8>> {
                match self {
                    Dec::Gzip(d) => {
                        d.write_all(data)?;
                        d.flush()?;
                        Ok(std::mem::take(d.get_mut()))
                    }
                    Dec::Deflate(d) => {
                        d.write_all(data)?;
                        d.flush()?;
                        Ok(std::mem::take(d.get_mut()))
                    }
                }
            }
            fn finish(self) -> io::Result<Vec<u8>> {
                match self {
                    Dec::Gzip(d) => d.finish(),
                    Dec::Deflate(d) => d.finish(),
                }
            }
        }
        let mut dec = match mode {
            Mode::Gzip => Dec::Gzip(flate2::write::GzDecoder::new(Vec::new())),
            Mode::Deflate => Dec::Deflate(flate2::write::ZlibDecoder::new(Vec::new())),
        };
        loop {
            let next = tokio::select! {
                _ = cancel.cancelled() => return,
                item = raw_rx.recv() => item,
            };
            match next {
                Some(Ok(chunk)) => match dec.write_chunk(&chunk) {
                    Ok(plain) => {
                        if !plain.is_empty() {
                            tokio::select! {
                                _ = cancel.cancelled() => return,
                                sent = out_tx.send(Ok(Bytes::from(plain))) => {
                                    if sent.is_err() {
                                        return;
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => {
                        let _ = out_tx
                            .send(Err(AppError::non_retryable(
                                "rexscript.http.decodeFailed",
                                format!("Failed decompressing streamed media: {e}"),
                            )))
                            .await;
                        return;
                    }
                },
                Some(Err(err)) => {
                    let _ = out_tx.send(Err(err)).await;
                    return;
                }
                None => {
                    match dec.finish() {
                        Ok(tail) if !tail.is_empty() => {
                            let _ = out_tx.send(Ok(Bytes::from(tail))).await;
                        }
                        Ok(_) => {}
                        Err(e) => {
                            let _ = out_tx
                                .send(Err(AppError::non_retryable(
                                    "rexscript.http.decodeFailed",
                                    format!("Corrupt compressed media stream: {e}"),
                                )))
                                .await;
                        }
                    }
                    return;
                }
            }
        }
    });
    Ok(out_rx)
}

/// Defense-in-depth post-rewrite verification: every `scheme://` URL remaining in a rewritten
/// playlist MUST point strictly to our own `http://127.0.0.1:{port}/v1/p/` prefix (Blocker 3).
fn verify_no_escaped_urls_in_hls(rewritten: &str, expected_prefix: &str) -> AppResult<()> {
    for line in rewritten.lines() {
        let mut cursor = 0usize;
        while let Some(rel) = line[cursor..].find("://") {
            let sep_idx = cursor + rel;
            // Walk back to start of scheme token
            let bytes = line.as_bytes();
            let mut start = sep_idx;
            while start > 0
                && (bytes[start - 1].is_ascii_alphanumeric()
                    || matches!(bytes[start - 1], b'+' | b'-' | b'.'))
            {
                start -= 1;
            }
            if !line[start..].starts_with(expected_prefix) {
                return Err(AppError::non_retryable(
                    "rexscript.http.blockedTarget",
                    "HLS playlist contains an unrewritten external URI reference",
                ));
            }
            cursor = sep_idx + 3;
        }
    }
    Ok(())
}

/// Strict allowlist for cross-origin HLS child headers (High 3).
fn derive_child_headers(
    parent_url: &Url,
    child_url: &Url,
    parent_headers: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    if same_origin(parent_url, child_url) {
        parent_headers.clone()
    } else {
        parent_headers
            .iter()
            .filter(|(k, _)| is_cross_origin_safe_header(k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }
}

fn child_dedupe_key(url: &Url, headers: &BTreeMap<String, String>) -> String {
    let mut hasher = Sha256::new();
    hasher.update(url.as_str().as_bytes());
    hasher.update(b"\0");
    for (k, v) in headers {
        hasher.update(k.to_ascii_lowercase().as_bytes());
        hasher.update(b":");
        hasher.update(v.as_bytes());
        hasher.update(b"\n");
    }
    format!("{:x}", hasher.finalize())
}

fn rewrite_hls_playlist(
    playlist: &str,
    base_url: &Url,
    parent_headers: &BTreeMap<String, String>,
    parent_lease: &PluginMediaLease,
    running: &RunningMediaProxy,
) -> AppResult<String> {
    let port = running.port;
    let expected_prefix = format!("http://127.0.0.1:{port}/v1/p/");
    let mut staged_keys: HashMap<String, String> = HashMap::new();
    let mut new_child_leases: Vec<(String, PluginMediaLease)> = Vec::new();
    let mut child_map = parent_lease
        .session
        .child_tokens
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    let parent_crossed = parent_lease
        .catalog
        .as_ref()
        .is_some_and(|policy| !policy.is_same_origin(base_url));

    // M1: Stage all child tokens locally first; commit into `child_tokens` AND `running.leases`
    // ONLY after the entire playlist rewrite & post-rewrite verification succeed!
    let rewritten = rewrite_hls_with_policy(
        playlist,
        base_url,
        parent_headers,
        |url| match &parent_lease.catalog {
            Some(policy) => policy.validate_target(url, parent_crossed),
            None => validate_egress_url(url.as_str(), false).map(|_| ()),
        },
        |validated_url, child_headers| {
            let dkey = child_dedupe_key(&validated_url, &child_headers);
            let ext = guess_media_ext(&validated_url);
            if let Some(existing_tok) = child_map.get(&dkey).or_else(|| staged_keys.get(&dkey)) {
                return Ok(format!("{expected_prefix}{existing_tok}/seg.{ext}"));
            }
            if child_map.len().saturating_add(staged_keys.len()) >= MAX_HLS_CHILD_LEASES_PER_SESSION
            {
                return Err(AppError::non_retryable(
                    "rexscript.http.decodeFailed",
                    "HLS session exceeded maximum child URI lease limit",
                ));
            }
            let tok = generate_token()?;
            staged_keys.insert(dkey, tok.clone());
            let child_catalog = parent_lease.catalog.as_ref().and_then(|policy| {
                if !parent_crossed && policy.is_same_origin(&validated_url) {
                    Some(policy.clone())
                } else {
                    None
                }
            });
            new_child_leases.push((
                tok.clone(),
                PluginMediaLease {
                    upstream_url: validated_url,
                    headers: child_headers,
                    session: parent_lease.session.clone(),
                    catalog: child_catalog,
                    subtitle: false,
                    expires_at: parent_lease.expires_at,
                },
            ));
            Ok(format!("{expected_prefix}{tok}/seg.{ext}"))
        },
    )?;

    verify_no_escaped_urls_in_hls(&rewritten, &expected_prefix)?;

    if !new_child_leases.is_empty() {
        let mut map = running.leases.write().unwrap_or_else(|e| e.into_inner());
        // M1: Re-check session cancel under `running.leases` write lock so concurrent revocation
        // can never be raced by newly inserted child leases!
        if parent_lease.session.cancel.is_cancelled() {
            return Err(AppError::non_retryable(
                "rexscript.http.cancelled",
                "Plugin media session was revoked during playlist rewrite",
            ));
        }
        for (tok, lease) in new_child_leases {
            map.insert(tok, lease);
        }
        drop(map);
        for (dkey, tok) in staged_keys {
            child_map.insert(dkey, tok);
        }
    }
    drop(child_map);
    Ok(rewritten)
}

// ============================================================================
// Controlled Subtitle Downloader & Archive Materializer
// ============================================================================

#[derive(Debug, Clone)]
pub struct MaterializedSubtitle {
    pub local_path: PathBuf,
    pub display_name: String,
    pub language: Option<String>,
}

/// Download a subtitle candidate via controlled egress; if it is a ZIP archive, inspect it safely,
/// optionally invoke `resolve_archive_fn` with the enumerated candidate list, validate the selection,
/// and write the verified subtitle bytes into a scoped temp file inside `subtitles_dir`.
pub async fn download_and_materialize_subtitle<F, Fut>(
    net: &RexNetService,
    subtitles_dir: &Path,
    candidate: &NormalizedSubtitleCandidate,
    cancel: CancellationToken,
    resolve_archive_fn: F,
) -> AppResult<MaterializedSubtitle>
where
    F: FnOnce(String, Vec<ArchiveFileEntry>) -> Fut,
    Fut: std::future::Future<Output = AppResult<String>>,
{
    let download = net
        .fetch_controlled_bytes(
            &candidate.url,
            &candidate.headers,
            Duration::from_secs(20),
            MAX_SUBTITLE_DOWNLOAD_BYTES,
            false,
            cancel,
        )
        .await?;
    let status = download.status;
    let resp_headers = download.headers;
    let bytes = download.body;

    if !(200..300).contains(&status) {
        return Err(AppError::new(
            "rexscript.http.status",
            format!("Subtitle download failed with HTTP {status}"),
            status >= 500 || status == 429,
            Some(serde_json::json!({ "statusCode": status })),
        ));
    }

    let is_zip = bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04])
        || candidate.url.to_ascii_lowercase().ends_with(".zip")
        || resp_headers.iter().any(|(k, v)| {
            k.eq_ignore_ascii_case("content-type") && v.to_ascii_lowercase().contains("zip")
        });

    let (final_bytes, display_name, ext) = if is_zip {
        let archive = BoundedZipArchive::parse(bytes)?;
        let entries = archive.candidates();
        if entries.is_empty() {
            return Err(AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                "Subtitle archive contains no valid files",
            ));
        }
        let archive_name = Url::parse(&candidate.url)
            .ok()
            .and_then(|u| {
                u.path_segments()
                    .and_then(|mut s| s.next_back().map(ToString::to_string))
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "subtitle.zip".to_string());

        let selected_name = resolve_archive_fn(archive_name, entries).await?;
        let (chosen, extracted) = archive.resolve_and_extract(&selected_name)?;
        let ext = sanitize_subtitle_ext(&chosen.file_extension);
        (extracted, chosen.name, ext)
    } else {
        let ext = guess_subtitle_ext(&candidate.url, &resp_headers);
        let name = candidate
            .title
            .clone()
            .unwrap_or_else(|| format!("subtitle.{ext}"));
        (bytes, name, ext)
    };

    fs::create_dir_all(subtitles_dir).map_err(|e| {
        AppError::internal(format!(
            "Failed creating rexscript subtitles directory '{}': {e}",
            subtitles_dir.display()
        ))
    })?;
    let local_path = subtitles_dir.join(format!("{}.{ext}", Uuid::new_v4()));
    fs::write(&local_path, &final_bytes).map_err(|e| {
        AppError::internal(format!(
            "Failed writing materialized subtitle '{}': {e}",
            local_path.display()
        ))
    })?;

    Ok(MaterializedSubtitle {
        local_path,
        display_name,
        language: candidate.language.clone(),
    })
}

fn sanitize_subtitle_ext(ext: &str) -> String {
    let lower = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    match lower.as_str() {
        "srt" | "ass" | "ssa" | "vtt" | "sub" | "sup" | "smi" | "lrc" | "ttml" | "xml" => lower,
        _ => "srt".to_string(),
    }
}

fn guess_subtitle_ext(url: &str, headers: &[(String, String)]) -> String {
    if let Ok(parsed) = Url::parse(url) {
        if let Some(last) = parsed.path_segments().and_then(|mut s| s.next_back()) {
            if let Some((_, ext)) = last.rsplit_once('.') {
                let s = sanitize_subtitle_ext(ext);
                if s != "srt" || ext.eq_ignore_ascii_case("srt") {
                    return s;
                }
            }
        }
    }
    if let Some((_, ct)) = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
    {
        let lower = ct.to_ascii_lowercase();
        if lower.contains("vtt") {
            return "vtt".to_string();
        }
        if lower.contains("ass") || lower.contains("ssa") {
            return "ass".to_string();
        }
    }
    "srt".to_string()
}
