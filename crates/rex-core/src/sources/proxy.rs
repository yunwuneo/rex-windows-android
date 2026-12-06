//! Localhost-only (`127.0.0.1`) HTTP/1.1 Range streaming proxy for authorized SMB files.
//!
//! Security & streaming guardrails per `docs/reviews/phase1-arch-review.md` §6.4:
//! - Created via `socket2` with `SO_EXCLUSIVEADDRUSE` on Windows and bound strictly to `127.0.0.1:0`.
//! - Capability URLs: `http://127.0.0.1:{port}/v1/s/{43-char-base64url-token}/{cosmetic.ext}`.
//! - Strict HTTP validation: only `GET`/`HEAD`, no request body/query/absolute-URI, exact `Host`,
//!   reject `Origin` / non-`none` `Sec-Fetch-Site`, never emit CORS headers, uniform 404 for
//!   unknown or revoked tokens, 8KB header cap / 10s read timeout, <=8 conns/lease & <=64 global.
//! - Complete RFC 9110 single-range (`206`, `416`, `200`, `HEAD`, `ETag`/`If-Range`).
//! - Bounded blocking read pool (`Semaphore(8)`), 512 KiB reads, bounded `mpsc(4)`
//!   backpressure, immediate abrupt disconnect on short read (never zero-fill), and immediate
//!   active connection teardown via `CancellationToken` upon lease revocation.

use std::collections::HashMap;
use std::convert::Infallible;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::pin::Pin;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::task::{Context, Poll};
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use bytes::Bytes;
use http::header::{
    HeaderValue, ACCEPT_RANGES, ALLOW, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE,
    ETAG, HOST, IF_RANGE, ORIGIN, RANGE, TRANSFER_ENCODING,
};
use http::{Method, Request, Response, StatusCode};
use http_body_util::{BodyExt, Full};
use hyper::body::{Body, Frame, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, Mutex, OwnedSemaphorePermit, Semaphore};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

use crate::error::{now_unix_ms, AppError, AppResult};
use crate::sources::smb::AuthorizedFile;

const MAX_GLOBAL_CONNECTIONS: usize = 64;
const MAX_CONNS_PER_LEASE: usize = 8;
const MAX_GLOBAL_LEASES: usize = 64;
const MAX_CONCURRENT_BLOCKING_READS: usize = 8;
const CHUNK_SIZE_BYTES: usize = 512 * 1024;
const STREAM_CHANNEL_CAPACITY: usize = 4;
const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_HEADER_BUF_SIZE: usize = 8 * 1024;
const IDLE_LEASE_TIMEOUT_MS: i64 = 10 * 60 * 1000;

/// Type-erased HTTP response body supporting both small fixed responses and chunked streams.
type BoxBody = http_body_util::combinators::BoxBody<Bytes, io::Error>;

struct Lease {
    file: AuthorizedFile,
    session_uuid: String,
    gen: OnceLock<u64>,
    cancel: CancellationToken,
    conn_permits: Arc<Semaphore>,
    last_access_ms: AtomicI64,
}

impl Lease {
    fn touch(&self) {
        self.last_access_ms.store(now_unix_ms(), Ordering::Relaxed);
    }
}

struct RunningProxy {
    port: u16,
    shutdown_token: CancellationToken,
    leases: Arc<RwLock<HashMap<String, Arc<Lease>>>>,
    global_conns: Arc<Semaphore>,
    io_permits: Arc<Semaphore>,
}

/// Lazily started `127.0.0.1` HTTP/1.1 Range proxy managed as Tauri state.
#[derive(Clone, Default)]
pub struct LoopbackProxy {
    start_lock: Arc<Mutex<()>>,
    running: Arc<RwLock<Option<Arc<RunningProxy>>>>,
}

impl LoopbackProxy {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the listening port if the proxy has been started.
    pub fn port(&self) -> Option<u16> {
        self.running
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|r| r.port))
    }

    /// Lazily start the loopback server on `127.0.0.1:0` with `SO_EXCLUSIVEADDRUSE`.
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
            .map_err(|e| AppError::internal(format!("Failed reading proxy local_addr: {e}")))?
            .port();

        let running = Arc::new(RunningProxy {
            port,
            shutdown_token: CancellationToken::new(),
            leases: Arc::new(RwLock::new(HashMap::new())),
            global_conns: Arc::new(Semaphore::new(MAX_GLOBAL_CONNECTIONS)),
            io_permits: Arc::new(Semaphore::new(MAX_CONCURRENT_BLOCKING_READS)),
        });

        spawn_accept_loop(listener, running.clone());
        spawn_idle_reaper(running.clone());

        if let Ok(mut guard) = self.running.write() {
            *guard = Some(running);
        }
        info!(port, "Started 127.0.0.1 loopback Range proxy");
        Ok(port)
    }

    /// Mint a capability URL lease for an `AuthorizedFile` scoped to `session_uuid`.
    pub async fn create_lease(
        &self,
        file: AuthorizedFile,
        session_uuid: String,
    ) -> AppResult<(String, String)> {
        let port = self.ensure_started().await?;
        let state = self
            .running
            .read()
            .ok()
            .and_then(|g| g.clone())
            .ok_or_else(|| AppError::internal("Loopback proxy not running"))?;

        let mut token_bytes = [0u8; 32];
        getrandom::fill(&mut token_bytes)
            .map_err(|e| AppError::internal(format!("CSPRNG failed: {e}")))?;
        let token = URL_SAFE_NO_PAD.encode(token_bytes);
        debug_assert_eq!(token.len(), 43);

        let cosmetic = sanitize_cosmetic_name(file.cosmetic_name());
        let url = format!("http://127.0.0.1:{port}/v1/s/{token}/{cosmetic}");

        let lease = Arc::new(Lease {
            file,
            session_uuid,
            gen: OnceLock::new(),
            cancel: CancellationToken::new(),
            conn_permits: Arc::new(Semaphore::new(MAX_CONNS_PER_LEASE)),
            last_access_ms: AtomicI64::new(now_unix_ms()),
        });

        let mut map = state.leases.write().unwrap_or_else(|p| p.into_inner());
        if map.len() >= MAX_GLOBAL_LEASES {
            // Attempt opportunistic idle eviction first.
            let cutoff = now_unix_ms() - IDLE_LEASE_TIMEOUT_MS;
            map.retain(|_, l| {
                let keep = l.last_access_ms.load(Ordering::Relaxed) > cutoff;
                if !keep {
                    l.cancel.cancel();
                }
                keep
            });
            if map.len() >= MAX_GLOBAL_LEASES {
                return Err(AppError::retryable(
                    "proxy.tooManyLeases",
                    "Maximum concurrent loopback proxy leases reached (64)",
                ));
            }
        }
        map.insert(token.clone(), lease);
        Ok((token, url))
    }

    /// Associate a playback generation with all leases belonging to `session_uuid`.
    pub fn bind_generation(&self, session_uuid: &str, gen: u64) {
        let Some(state) = self.running.read().ok().and_then(|g| g.clone()) else {
            return;
        };
        if let Ok(map) = state.leases.read() {
            for lease in map.values() {
                if lease.session_uuid == session_uuid {
                    let _ = lease.gen.set(gen);
                }
            }
        };
    }

    /// Revoke all leases (video + sibling subtitles) for `session_uuid` and immediately abort active streams.
    pub fn revoke_session(&self, session_uuid: &str) -> usize {
        let Some(state) = self.running.read().ok().and_then(|g| g.clone()) else {
            return 0;
        };
        let mut removed = Vec::new();
        if let Ok(mut map) = state.leases.write() {
            map.retain(|_, lease| {
                if lease.session_uuid == session_uuid {
                    removed.push(lease.clone());
                    false
                } else {
                    true
                }
            });
        }
        for lease in &removed {
            lease.cancel.cancel();
        }
        if !removed.is_empty() {
            debug!(
                session_uuid,
                count = removed.len(),
                "Revoked loopback proxy leases for session"
            );
        }
        removed.len()
    }

    /// Revoke all leases already bound to a playback generation (`lease.gen.get().is_some()`),
    /// leaving in-flight leases that have not yet been bound untouched.
    ///
    /// Acquires only `LoopbackProxy`'s leaf `std::sync::RwLock` (never awaits or touches
    /// `PlaybackCoordinator::sessions_by_gen`), eliminating any AB-BA lock inversion with
    /// `PlayerState::init_lock` during `hide_and_stop`.
    pub fn revoke_bound_leases(&self) -> usize {
        let Some(state) = self.running.read().ok().and_then(|g| g.clone()) else {
            return 0;
        };
        let mut removed = Vec::new();
        if let Ok(mut map) = state.leases.write() {
            map.retain(|_, lease| {
                if lease.gen.get().is_some() {
                    removed.push(lease.clone());
                    false
                } else {
                    true
                }
            });
        }
        for lease in &removed {
            lease.cancel.cancel();
        }
        if !removed.is_empty() {
            debug!(count = removed.len(), "Revoked bound loopback proxy leases");
        }
        removed.len()
    }

    /// Revoke all active leases (e.g. on actor death or `hide_and_stop`).
    pub fn revoke_all(&self) {
        let Some(state) = self.running.read().ok().and_then(|g| g.clone()) else {
            return;
        };
        if let Ok(mut map) = state.leases.write() {
            for (_, lease) in map.drain() {
                lease.cancel.cancel();
            }
        };
    }

    /// Shut down the loopback proxy listener and cancel all active connections (B9).
    pub fn shutdown(&self) {
        let state = self.running.write().ok().and_then(|mut g| g.take());
        if let Some(running) = state {
            if let Ok(mut map) = running.leases.write() {
                for (_, lease) in map.drain() {
                    lease.cancel.cancel();
                }
            }
            running.shutdown_token.cancel();
            info!(
                port = running.port,
                "Shut down 127.0.0.1 loopback Range proxy"
            );
        }
    }
}

fn sanitize_cosmetic_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "media.bin".to_string()
    } else {
        out
    }
}

fn bind_exclusive_loopback() -> AppResult<TcpListener> {
    let socket = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))
        .map_err(|e| AppError::internal(format!("Failed creating loopback socket: {e}")))?;

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::io::AsRawSocket;
        const SOL_SOCKET: i32 = 0xFFFF;
        const SO_EXCLUSIVEADDRUSE: i32 = !0x0004; // (~SO_REUSEADDR)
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
            let err = io::Error::last_os_error();
            return Err(AppError::internal(format!(
                "Failed setting SO_EXCLUSIVEADDRUSE on loopback socket: {err}"
            )));
        }
    }

    let addr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0));
    socket
        .bind(&addr.into())
        .map_err(|e| AppError::internal(format!("Failed binding 127.0.0.1:0: {e}")))?;
    socket
        .listen(128)
        .map_err(|e| AppError::internal(format!("Failed listening on loopback socket: {e}")))?;
    socket
        .set_nonblocking(true)
        .map_err(|e| AppError::internal(format!("Failed setting nonblocking: {e}")))?;

    let std_listener: std::net::TcpListener = socket.into();
    TcpListener::from_std(std_listener)
        .map_err(|e| AppError::internal(format!("Failed converting TcpListener: {e}")))
}

fn spawn_accept_loop(listener: TcpListener, state: Arc<RunningProxy>) {
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = state.shutdown_token.cancelled() => {
                    break;
                }
                accept_res = listener.accept() => {
                    let (stream, _peer) = match accept_res {
                        Ok(pair) => pair,
                        Err(err) => {
                            warn!(error = %err, "Loopback proxy accept error");
                            continue;
                        }
                    };
                    let Ok(global_permit) = state.global_conns.clone().try_acquire_owned() else {
                        drop(stream);
                        continue;
                    };
                    let _ = stream.set_nodelay(true);
                    let state_conn = state.clone();
                    let shutdown_conn = state.shutdown_token.clone();
                    tokio::spawn(async move {
                        let _permit = global_permit;
                        let io = TokioIo::new(stream);
                        let svc = service_fn(move |req| {
                            handle_request(req, state_conn.clone())
                        });
                        let conn = http1::Builder::new()
                            .timer(TokioTimer::new())
                            .max_buf_size(MAX_HEADER_BUF_SIZE)
                            .header_read_timeout(HEADER_READ_TIMEOUT)
                            .keep_alive(true)
                            .serve_connection(io, svc);
                        tokio::pin!(conn);
                        tokio::select! {
                            _ = shutdown_conn.cancelled() => {}
                            res = &mut conn => {
                                if let Err(err) = res {
                                    debug!(error = %err, "Loopback HTTP connection ended");
                                }
                            }
                        }
                    });
                }
            }
        }
    });
}

fn spawn_idle_reaper(state: Arc<RunningProxy>) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        loop {
            tokio::select! {
                _ = state.shutdown_token.cancelled() => break,
                _ = interval.tick() => {
                    let cutoff = now_unix_ms() - IDLE_LEASE_TIMEOUT_MS;
                    if let Ok(mut map) = state.leases.write() {
                        map.retain(|_, lease| {
                            // Only reap leases that have no active connections and have been idle >= 10 min.
                            let has_active_conn = lease.conn_permits.available_permits() < MAX_CONNS_PER_LEASE;
                            let recent = lease.last_access_ms.load(Ordering::Relaxed) > cutoff;
                            let keep = has_active_conn || recent;
                            if !keep {
                                lease.cancel.cancel();
                            }
                            keep
                        });
                    }
                }
            }
        }
    });
}

fn empty_body() -> BoxBody {
    Full::new(Bytes::new())
        .map_err(|never| match never {})
        .boxed()
}

fn status_response(status: StatusCode) -> Response<BoxBody> {
    let mut resp = Response::new(empty_body());
    *resp.status_mut() = status;
    let headers = resp.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    resp
}

async fn handle_request(
    req: Request<Incoming>,
    state: Arc<RunningProxy>,
) -> Result<Response<BoxBody>, Infallible> {
    // 1. Method allowlist: only GET and HEAD.
    let method = req.method().clone();
    if method != Method::GET && method != Method::HEAD {
        let mut resp = status_response(StatusCode::METHOD_NOT_ALLOWED);
        resp.headers_mut()
            .insert(ALLOW, HeaderValue::from_static("GET, HEAD"));
        return Ok(resp);
    }

    // 2. Reject absolute-form request target or query strings.
    let uri = req.uri();
    if uri.scheme().is_some() || uri.authority().is_some() || uri.query().is_some() {
        return Ok(status_response(StatusCode::BAD_REQUEST));
    }

    // 3. Reject requests carrying a body (Content-Length > 0, Transfer-Encoding, or actual body data).
    let headers = req.headers();
    if headers.contains_key(TRANSFER_ENCODING) {
        return Ok(status_response(StatusCode::BAD_REQUEST));
    }
    if let Some(cl) = headers.get(CONTENT_LENGTH) {
        let parsed = cl.to_str().ok().and_then(|s| s.trim().parse::<u64>().ok());
        if parsed != Some(0) {
            return Ok(status_response(StatusCode::BAD_REQUEST));
        }
    }
    if !req.body().is_end_stream() {
        return Ok(status_response(StatusCode::BAD_REQUEST));
    }

    // 4. Exact `Host: 127.0.0.1:{port}` check (DNS rebinding protection).
    let expected_host = format!("127.0.0.1:{}", state.port);
    let host_ok = headers
        .get(HOST)
        .and_then(|h| h.to_str().ok())
        .is_some_and(|h| h == expected_host);
    if !host_ok {
        return Ok(status_response(StatusCode::BAD_REQUEST));
    }

    // 5. Reject browser cross-origin / fetch requests (`Origin` or `Sec-Fetch-Site != none`).
    if headers.contains_key(ORIGIN) {
        return Ok(status_response(StatusCode::FORBIDDEN));
    }
    if let Some(sfs) = headers.get("sec-fetch-site") {
        if sfs.to_str().ok() != Some("none") {
            return Ok(status_response(StatusCode::FORBIDDEN));
        }
    }

    // 6. Parse `/v1/s/{43char_token}/{cosmetic}` (cosmetic name ignored).
    let Some(token) = extract_token_from_path(uri.path()) else {
        return Ok(status_response(StatusCode::NOT_FOUND));
    };

    // 7. Lookup lease (unknown or revoked uniformly return 404).
    let lease = state
        .leases
        .read()
        .ok()
        .and_then(|map| map.get(token).cloned());
    let Some(lease) = lease else {
        return Ok(status_response(StatusCode::NOT_FOUND));
    };
    if lease.cancel.is_cancelled() {
        return Ok(status_response(StatusCode::NOT_FOUND));
    }
    lease.touch();

    // 8. Enforce per-lease connection limit (<= 8).
    let Ok(lease_permit) = lease.conn_permits.clone().try_acquire_owned() else {
        return Ok(status_response(StatusCode::SERVICE_UNAVAILABLE));
    };

    let size = lease.file.size();
    let etag = lease.file.etag();

    // 9. Handle optional `If-Range` and `Range` header per RFC 9110.
    let if_range_matches = match headers.get(IF_RANGE).and_then(|v| v.to_str().ok()) {
        None => true,
        Some(raw_ir) => raw_ir.trim() == etag,
    };

    let range_decision = if if_range_matches {
        match headers.get(RANGE).and_then(|v| v.to_str().ok()) {
            None => RangeDecision::Full,
            Some(raw_range) => parse_single_byte_range(raw_range, size),
        }
    } else {
        RangeDecision::Full
    };

    let (status, start, len) = match range_decision {
        RangeDecision::Full => (StatusCode::OK, 0u64, size),
        RangeDecision::Partial { start, end } => {
            (StatusCode::PARTIAL_CONTENT, start, end - start + 1)
        }
        RangeDecision::Unsatisfiable => {
            let mut resp = status_response(StatusCode::RANGE_NOT_SATISFIABLE);
            let h = resp.headers_mut();
            h.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
            if let Ok(cr) = HeaderValue::from_str(&format!("bytes */{size}")) {
                h.insert(CONTENT_RANGE, cr);
            }
            h.insert(CONTENT_LENGTH, HeaderValue::from_static("0"));
            return Ok(resp);
        }
    };

    let body = if method == Method::HEAD || len == 0 {
        drop(lease_permit);
        empty_body()
    } else {
        spawn_file_stream(
            lease.clone(),
            state.io_permits.clone(),
            lease_permit,
            start,
            len,
        )
    };

    let mut resp = Response::new(body);
    *resp.status_mut() = status;
    let resp_headers = resp.headers_mut();
    resp_headers.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    resp_headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp_headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    if let Ok(ct) = HeaderValue::from_str(lease.file.content_type()) {
        resp_headers.insert(CONTENT_TYPE, ct);
    }
    if let Ok(et) = HeaderValue::from_str(&etag) {
        resp_headers.insert(ETAG, et);
    }
    if let Ok(cl) = HeaderValue::from_str(&len.to_string()) {
        resp_headers.insert(CONTENT_LENGTH, cl);
    }
    if status == StatusCode::PARTIAL_CONTENT {
        let end = start + len - 1;
        if let Ok(cr) = HeaderValue::from_str(&format!("bytes {start}-{end}/{size}")) {
            resp_headers.insert(CONTENT_RANGE, cr);
        }
    }

    Ok(resp)
}

fn extract_token_from_path(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("/v1/s/")?;
    let (token, tail) = match rest.split_once('/') {
        Some((t, cosmetic)) => {
            // Only one cosmetic filename segment is expected (no nested slashes).
            if cosmetic.contains('/') {
                return None;
            }
            (t, Some(cosmetic))
        }
        None => (rest, None),
    };
    let _ = tail;
    if token.len() == 43
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        Some(token)
    } else {
        None
    }
}

#[derive(Debug, PartialEq, Eq)]
enum RangeDecision {
    Full,
    Partial { start: u64, end: u64 },
    Unsatisfiable,
}

/// Parse a single RFC 9110 byte-range (`bytes=a-b`, `bytes=a-`, `bytes=-n`, `bytes=0-`).
/// Multi-range or syntactically invalid values return `RangeDecision::Full` (200 OK).
fn parse_single_byte_range(header: &str, size: u64) -> RangeDecision {
    let trimmed = header.trim();
    let Some(spec) = trimmed
        .strip_prefix("bytes=")
        .or_else(|| trimmed.strip_prefix("BYTES="))
    else {
        return RangeDecision::Full;
    };
    let spec = spec.trim();
    if spec.is_empty() || spec.contains(',') {
        // Multi-range or empty -> RFC 9110 allows returning 200 full representation.
        return RangeDecision::Full;
    }
    let Some((start_str, end_str)) = spec.split_once('-') else {
        return RangeDecision::Full;
    };
    let start_str = start_str.trim();
    let end_str = end_str.trim();

    if start_str.is_empty() && end_str.is_empty() {
        return RangeDecision::Full;
    }

    if start_str.is_empty() {
        // Suffix range `bytes=-N`
        let Ok(suffix) = end_str.parse::<u64>() else {
            return RangeDecision::Full;
        };
        if suffix == 0 || size == 0 {
            return RangeDecision::Unsatisfiable;
        }
        let start = size.saturating_sub(suffix);
        return RangeDecision::Partial {
            start,
            end: size - 1,
        };
    }

    let Ok(start) = start_str.parse::<u64>() else {
        return RangeDecision::Full;
    };

    if end_str.is_empty() {
        // Open-ended range `bytes=a-` (including `bytes=0-` -> 206!)
        if size == 0 || start >= size {
            return RangeDecision::Unsatisfiable;
        }
        return RangeDecision::Partial {
            start,
            end: size - 1,
        };
    }

    let Ok(end_req) = end_str.parse::<u64>() else {
        return RangeDecision::Full;
    };
    if end_req < start {
        // Syntactically invalid range (`a > b`): ignore Range per RFC 9110.
        return RangeDecision::Full;
    }
    if size == 0 || start >= size {
        return RangeDecision::Unsatisfiable;
    }
    let end = end_req.min(size - 1);
    RangeDecision::Partial { start, end }
}

/// Stream adapter wrapping an mpsc receiver + cancellation token + per-lease connection permit.
struct CancellableChunkStream {
    rx: mpsc::Receiver<Result<Frame<Bytes>, io::Error>>,
    cancel: CancellationToken,
    _lease_permit: OwnedSemaphorePermit,
}

impl Body for CancellableChunkStream {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        if self.cancel.is_cancelled() {
            return Poll::Ready(Some(Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "Proxy lease revoked",
            ))));
        }
        self.rx.poll_recv(cx)
    }
}

fn spawn_file_stream(
    lease: Arc<Lease>,
    io_permits: Arc<Semaphore>,
    lease_permit: OwnedSemaphorePermit,
    start_offset: u64,
    total_len: u64,
) -> BoxBody {
    let (tx, rx) = mpsc::channel::<Result<Frame<Bytes>, io::Error>>(STREAM_CHANNEL_CAPACITY);
    let cancel = lease.cancel.clone();

    tokio::spawn(async move {
        let permit = tokio::select! {
            _ = lease.cancel.cancelled() => return,
            res = io_permits.acquire_owned() => match res {
                Ok(p) => p,
                Err(_) => return,
            }
        };

        let cancel_reader = lease.cancel.clone();
        let lease_touch = lease.clone();
        let tx_reader = tx.clone();

        let read_fut = tokio::task::spawn_blocking(move || {
            let _io_permit = permit;
            let mut offset = start_offset;
            let mut remaining = total_len;
            let mut buf = vec![0u8; CHUNK_SIZE_BYTES];

            while remaining > 0 {
                if cancel_reader.is_cancelled() {
                    let _ = tx_reader.blocking_send(Err(io::Error::new(
                        io::ErrorKind::ConnectionAborted,
                        "Proxy lease revoked",
                    )));
                    return;
                }

                let want = remaining.min(buf.len() as u64) as usize;
                match lease_touch.file.read_at(&mut buf[..want], offset) {
                    Ok(0) => {
                        // File shrank or ended early: disconnect abruptly, NEVER zero-fill!
                        let _ = tx_reader.blocking_send(Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "Underlying SMB file returned fewer bytes than expected",
                        )));
                        return;
                    }
                    Ok(n) => {
                        lease_touch.touch();
                        offset += n as u64;
                        remaining -= n as u64;
                        let chunk = Bytes::copy_from_slice(&buf[..n]);
                        if tx_reader.blocking_send(Ok(Frame::data(chunk))).is_err() {
                            // Client disconnected -> receiver dropped -> stop immediately.
                            return;
                        }
                    }
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                    Err(err) => {
                        let _ = tx_reader.blocking_send(Err(err));
                        return;
                    }
                }
            }
        });

        tokio::select! {
            _ = lease.cancel.cancelled() => {
                // Signal immediate abort; if blocking ReadFile is still in flight it will drop its result.
                let _ = tx.try_send(Err(io::Error::new(
                    io::ErrorKind::ConnectionAborted,
                    "Proxy lease revoked",
                )));
            }
            _ = read_fut => {}
        }
    });

    let stream = CancellableChunkStream {
        rx,
        cancel,
        _lease_permit: lease_permit,
    };
    stream.boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    struct TempFile {
        path: PathBuf,
    }
    impl TempFile {
        fn new(content: &[u8], name: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "rex-proxy-test-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join(name);
            let mut f = std::fs::File::create(&path).unwrap();
            f.write_all(content).unwrap();
            f.flush().unwrap();
            Self { path }
        }
    }
    impl Drop for TempFile {
        fn drop(&mut self) {
            if let Some(p) = self.path.parent() {
                let _ = std::fs::remove_dir_all(p);
            }
        }
    }

    async fn raw_http(port: u16, raw_req: &str) -> (String, Vec<u8>) {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        stream.write_all(raw_req.as_bytes()).await.unwrap();
        let mut resp = Vec::new();
        stream.read_to_end(&mut resp).await.unwrap();
        let split = resp
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("valid HTTP response");
        let head = String::from_utf8_lossy(&resp[..split]).into_owned();
        let body = resp[split + 4..].to_vec();
        (head, body)
    }

    #[tokio::test]
    async fn proxy_range_security_headers_and_revocation() {
        let payload: Vec<u8> = (0u8..=255).cycle().take(1024 * 64 + 13).collect();
        let tf = TempFile::new(&payload, "sample.mkv");
        let empty_tf = TempFile::new(&[], "empty.mkv");

        let proxy = LoopbackProxy::new();
        let file = AuthorizedFile::for_test_local_file(tf.path.clone(), "video/x-matroska");
        let (token, url) = proxy.create_lease(file, "sess-1".into()).await.unwrap();
        let port = proxy.port().unwrap();
        assert!(url.starts_with(&format!("http://127.0.0.1:{port}/v1/s/{token}/")));
        let path = format!("/v1/s/{token}/sample.mkv");

        // 1. Full GET -> 200
        let (head, body) = raw_http(
            port,
            &format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
        assert!(head.to_ascii_lowercase().contains("accept-ranges: bytes"));
        assert!(head
            .to_ascii_lowercase()
            .contains("cache-control: no-store"));
        assert!(head
            .to_ascii_lowercase()
            .contains("x-content-type-options: nosniff"));
        assert!(!head
            .to_ascii_lowercase()
            .contains("access-control-allow-origin"));
        assert_eq!(body, payload);

        // 2. bytes=0- -> 206 (critical for FFmpeg seekability detection)
        let (head, body) = raw_http(
            port,
            &format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nRange: bytes=0-\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(head.starts_with("HTTP/1.1 206 Partial Content"), "{head}");
        assert_eq!(body, payload);

        // 3. bytes=10-25 -> 206 exact slice
        let (head, body) = raw_http(
            port,
            &format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nRange: bytes=10-25\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(head.starts_with("HTTP/1.1 206 Partial Content"), "{head}");
        assert!(head.contains(&format!("content-range: bytes 10-25/{}", payload.len())));
        assert_eq!(body, &payload[10..=25]);

        // 4. Suffix bytes=-16 -> 206 last 16 bytes
        let (head, body) = raw_http(
            port,
            &format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nRange: bytes=-16\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(head.starts_with("HTTP/1.1 206 Partial Content"), "{head}");
        assert_eq!(body, &payload[payload.len() - 16..]);

        // 5. Out-of-bounds Range -> 416
        let (head, body) = raw_http(
            port,
            &format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nRange: bytes=9999999-\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(head.starts_with("HTTP/1.1 416"), "{head}");
        assert!(head.contains(&format!("content-range: bytes */{}", payload.len())));
        assert!(body.is_empty());

        // 6. Multi-range -> 200 full
        let (head, body) = raw_http(
            port,
            &format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nRange: bytes=0-1, 4-5\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
        assert_eq!(body.len(), payload.len());

        // 7. HEAD -> 200 with zero body and real Content-Length
        let (head, body) = raw_http(
            port,
            &format!("HEAD {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
        assert!(head.contains(&format!("content-length: {}", payload.len())));
        assert!(body.is_empty());

        // 8. Empty file with Range -> 416
        let empty_auth =
            AuthorizedFile::for_test_local_file(empty_tf.path.clone(), "video/x-matroska");
        let (empty_tok, _) = proxy
            .create_lease(empty_auth, "sess-empty".into())
            .await
            .unwrap();
        let (head, _) = raw_http(
            port,
            &format!(
                "GET /v1/s/{empty_tok}/empty.mkv HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nRange: bytes=0-\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(head.starts_with("HTTP/1.1 416"), "{head}");

        // 9. Security rejections: wrong Host, Origin, POST, query, unknown token
        let (head, _) = raw_http(
            port,
            &format!("GET {path} HTTP/1.1\r\nHost: evil.local:{port}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert!(head.starts_with("HTTP/1.1 400"), "{head}");

        let (head, _) = raw_http(
            port,
            &format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: https://evil.test\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(head.starts_with("HTTP/1.1 403"), "{head}");

        let (head, _) = raw_http(
            port,
            &format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert!(head.starts_with("HTTP/1.1 405"), "{head}");

        let (head, _) = raw_http(
            port,
            &format!(
                "GET {path}?foo=1 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
            ),
        )
        .await;
        assert!(head.starts_with("HTTP/1.1 400"), "{head}");

        let fake_tok = "A".repeat(43);
        let (head, _) = raw_http(
            port,
            &format!("GET /v1/s/{fake_tok}/x.mkv HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert!(head.starts_with("HTTP/1.1 404"), "{head}");

        // 10. Revoked lease also returns 404
        assert_eq!(proxy.revoke_session("sess-1"), 1);
        let (head, _) = raw_http(
            port,
            &format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert!(head.starts_with("HTTP/1.1 404"), "{head}");

        proxy.shutdown();
    }

    #[tokio::test]
    async fn proxy_revocation_aborts_active_stream_within_1s() {
        // 8 MiB file so streaming takes multiple chunks unless client stops reading.
        let payload = vec![0xABu8; 8 * 1024 * 1024];
        let tf = TempFile::new(&payload, "big.mkv");
        let proxy = LoopbackProxy::new();
        let file = AuthorizedFile::for_test_local_file(tf.path.clone(), "video/x-matroska");
        let (token, _) = proxy.create_lease(file, "sess-abort".into()).await.unwrap();
        let port = proxy.port().unwrap();

        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let req = format!(
            "GET /v1/s/{token}/big.mkv HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(req.as_bytes()).await.unwrap();

        // Read headers + first small chunk so streaming is actively in progress.
        let mut first_buf = [0u8; 512];
        let n = stream.read(&mut first_buf).await.unwrap();
        assert!(n > 0);

        // Revoke session and verify the TCP stream terminates well within 1s without receiving the full 8 MiB.
        let started = std::time::Instant::now();
        proxy.revoke_session("sess-abort");
        let mut drained = Vec::new();
        let res =
            tokio::time::timeout(Duration::from_secs(1), stream.read_to_end(&mut drained)).await;
        assert!(
            res.is_ok(),
            "Active stream did not terminate within 1s after revocation"
        );
        assert!(started.elapsed() < Duration::from_secs(1));
        assert!(
            drained.len() < payload.len(),
            "Revoked stream should abort early rather than delivering full file"
        );

        proxy.shutdown();
    }
}
