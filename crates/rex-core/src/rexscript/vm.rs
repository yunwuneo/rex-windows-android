//! Dedicated single-owner QuickJS VM worker thread & probe VM for RexScript v0.0.6 (B1–B3).
//!
//! Architecture per `docs/reviews/phase3-arch-review.md` §B1–B3:
//! - Each active `installId` runs on its own dedicated OS thread owning a sync `rquickjs::Runtime`
//!   and `Context` (`0.14.0`).
//! - Evaluates scripts in classic non-strict mode (`global = true, strict = false`), preserving
//!   script-owned `"use strict"`, `WidgetMetadata = {...}` global assignment, and `module`/`exports`.
//! - Enforces 64 MiB JS heap, 512 KiB JS stack, 2s cumulative JS CPU budget per invocation,
//!   60s total wall-clock deadline, and per-job budget/cancellation checks via `execute_pending_job()`.
//! - Drives `Widget.callSync` synchronously in the JS call stack with bounded SQLite commits
//!   verifying `install_rev` inside the write transaction.
//! - Bridges `Widget.callAsync` (`request`, `tmdb`) to Tokio tasks and resumes JS callbacks safely
//!   on the owning VM thread, discarding stale replies and cancelling pending tasks on teardown.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, Receiver, RecvTimeoutError, Sender};
use rquickjs::context::EvalOptions;
use rquickjs::function::Opt;
use rquickjs::{Context, Ctx, Function, Object, Persistent, Runtime, Value};
use serde_json::Value as JsonValue;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};

use crate::error::{now_unix_ms, AppError, AppResult};
use crate::redact::sanitize_log_message;
use crate::rexscript::bridge_js::{CHEERIO_BUNDLE_JS, HOST_HELPERS_JS, REXSCRIPT_BRIDGE_JS};
use crate::rexscript::net::{PluginHttpRequest, RexNetService};
use crate::rexscript::types::{
    detect_encrypted_envelope, resolve_i18n_lookup, EncryptedEnvelopeKind, RawJsReturn,
    WidgetMetadata,
};
use crate::storage::db::{map_sqlite_err, Db};

pub const DEFAULT_JS_MEMORY_LIMIT: usize = 64 * 1024 * 1024;
pub const DEFAULT_JS_STACK_LIMIT: usize = 1536 * 1024;
pub const DEFAULT_JS_CPU_BUDGET: Duration = Duration::from_secs(2);
pub const DEFAULT_WALL_CLOCK_BUDGET: Duration = Duration::from_secs(60);
pub const DEFAULT_SYNC_KV_TIMEOUT: Duration = Duration::from_millis(1500);
pub const MAX_PENDING_ASYNC_REQUESTS: usize = 32;
pub const MAX_JOBS_PER_SLICE: usize = 256;
pub const MAX_TOTAL_JOBS_PER_INVOCATION: usize = 20_000;
pub const MAX_SCRIPT_SOURCE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_KV_VALUE_BYTES: usize = 512 * 1024;
pub const MAX_KV_KEYS_PER_SCOPE: usize = 1024;
pub const MAX_LOG_LINES_PER_INVOCATION: usize = 128;
pub const MAX_LOG_LINE_CHARS: usize = 1024;
pub const MAX_MAILBOX_CAPACITY: usize = 64;

#[derive(Debug, Clone)]
pub struct VmBudgets {
    pub memory_limit: usize,
    pub stack_limit: usize,
    pub js_cpu_budget: Duration,
    pub wall_clock_budget: Duration,
    pub sync_kv_timeout: Duration,
}

impl Default for VmBudgets {
    fn default() -> Self {
        Self {
            memory_limit: DEFAULT_JS_MEMORY_LIMIT,
            stack_limit: DEFAULT_JS_STACK_LIMIT,
            js_cpu_budget: DEFAULT_JS_CPU_BUDGET,
            wall_clock_budget: DEFAULT_WALL_CLOCK_BUDGET,
            sync_kv_timeout: DEFAULT_SYNC_KV_TIMEOUT,
        }
    }
}

/// Argument encoding passed into a JS entry function.
#[derive(Debug, Clone)]
pub enum InvokeArg {
    None,
    Link(String),
    Params(HashMap<String, String>),
}

/// Captured console log line from a script invocation.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptLogEntry {
    pub level: String,
    pub message: String,
    pub timestamp_ms: i64,
}

/// Outcome of a single JS entry invocation.
#[derive(Debug, Clone)]
pub struct VmInvokeOutcome {
    pub raw: RawJsReturn,
    pub logs: Vec<ScriptLogEntry>,
    pub used_mutable_state: bool,
}

/// Result of probing an untrusted script source before installation/promotion (B7).
#[derive(Debug, Clone)]
pub struct ProbeReport {
    pub metadata: WidgetMetadata,
    pub logs: Vec<ScriptLogEntry>,
}

/// Backing store for synchronous `Widget.storage` and `Widget.sharedCache` bridges.
#[derive(Clone)]
pub enum KvBackend {
    Sqlite {
        db: Db,
        install_id: String,
        install_rev: i64,
        timeout: Duration,
    },
    Ephemeral(Arc<std::sync::Mutex<EphemeralKv>>),
}

#[derive(Default)]
pub struct EphemeralKv {
    storage: HashMap<String, String>,
    shared: HashMap<(String, String), String>,
}

/// Verify inside a SQLite write transaction that the module still exists, matches `expected_rev`,
/// and is enabled (`is_disabled = 0`) (B7, H5).
fn assert_active_module_rev(
    tx: &rusqlite::Transaction<'_>,
    install_id: &str,
    expected_rev: i64,
    op_label: &str,
) -> AppResult<()> {
    let row: Option<(i64, i64)> = tx
        .query_row(
            "SELECT install_rev, is_disabled FROM installed_modules WHERE install_id = ?1",
            [install_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    match row {
        Some((cur_rev, is_disabled)) if cur_rev == expected_rev && is_disabled == 0 => Ok(()),
        _ => Err(AppError::non_retryable(
            "rexscript.vm.staleRevision",
            format!("Module revision changed or disabled; {op_label} rejected"),
        )),
    }
}

impl KvBackend {
    fn storage_get(&self, key: &str) -> AppResult<Option<JsonValue>> {
        match self {
            Self::Sqlite {
                db,
                install_id,
                timeout,
                ..
            } => {
                let iid = install_id.clone();
                let k = key.to_string();
                let raw: Option<String> = db.read_sync_bounded(*timeout, move |conn| {
                    let mut stmt = conn
                        .prepare("SELECT value_json FROM script_storage WHERE install_id = ?1 AND key = ?2")
                        .map_err(map_sqlite_err)?;
                    let mut rows = stmt.query([&iid, &k]).map_err(map_sqlite_err)?;
                    if let Some(row) = rows.next().map_err(map_sqlite_err)? {
                        Ok(Some(row.get(0).map_err(map_sqlite_err)?))
                    } else {
                        Ok(None)
                    }
                })?;
                match raw {
                    Some(s) => Ok(Some(serde_json::from_str(&s).unwrap_or(JsonValue::Null))),
                    None => Ok(None),
                }
            }
            Self::Ephemeral(map) => {
                let g = map.lock().unwrap_or_else(|e| e.into_inner());
                Ok(g.storage
                    .get(key)
                    .and_then(|s| serde_json::from_str(s).ok()))
            }
        }
    }

    fn storage_set(&self, key: &str, value_json: String) -> AppResult<()> {
        if value_json.len() > MAX_KV_VALUE_BYTES {
            return Err(AppError::non_retryable(
                "rexscript.storage.limitExceeded",
                format!("Storage value exceeds maximum size ({MAX_KV_VALUE_BYTES} bytes)"),
            ));
        }
        match self {
            Self::Sqlite {
                db,
                install_id,
                install_rev,
                timeout,
            } => {
                let iid = install_id.clone();
                let expected_rev = *install_rev;
                let k = key.to_string();
                let now = now_unix_ms();
                db.write_sync_bounded(*timeout, move |tx| {
                    assert_active_module_rev(tx, &iid, expected_rev, "storage write")?;
                    let count: i64 = tx
                        .query_row(
                            "SELECT COUNT(*) FROM script_storage WHERE install_id = ?1 AND key != ?2",
                            [&iid, &k],
                            |r| r.get(0),
                        )
                        .map_err(map_sqlite_err)?;
                    if count as usize >= MAX_KV_KEYS_PER_SCOPE {
                        return Err(AppError::non_retryable(
                            "rexscript.storage.limitExceeded",
                            "Module storage key limit reached",
                        ));
                    }
                    tx.execute(
                        "INSERT INTO script_storage (install_id, key, value_json, modified_at)
                         VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT(install_id, key) DO UPDATE SET
                           value_json = excluded.value_json,
                           modified_at = excluded.modified_at",
                        rusqlite::params![iid, k, value_json, now],
                    )
                    .map_err(map_sqlite_err)?;
                    Ok(())
                })
            }
            Self::Ephemeral(map) => {
                let mut g = map.lock().unwrap_or_else(|e| e.into_inner());
                g.storage.insert(key.to_string(), value_json);
                Ok(())
            }
        }
    }

    fn storage_remove(&self, key: &str) -> AppResult<()> {
        match self {
            Self::Sqlite {
                db,
                install_id,
                install_rev,
                timeout,
            } => {
                let iid = install_id.clone();
                let expected_rev = *install_rev;
                let k = key.to_string();
                db.write_sync_bounded(*timeout, move |tx| {
                    assert_active_module_rev(tx, &iid, expected_rev, "storage remove")?;
                    tx.execute(
                        "DELETE FROM script_storage WHERE install_id = ?1 AND key = ?2",
                        [&iid, &k],
                    )
                    .map_err(map_sqlite_err)?;
                    Ok(())
                })
            }
            Self::Ephemeral(map) => {
                let mut g = map.lock().unwrap_or_else(|e| e.into_inner());
                g.storage.remove(key);
                Ok(())
            }
        }
    }

    fn storage_clear(&self) -> AppResult<()> {
        match self {
            Self::Sqlite {
                db,
                install_id,
                install_rev,
                timeout,
            } => {
                let iid = install_id.clone();
                let expected_rev = *install_rev;
                db.write_sync_bounded(*timeout, move |tx| {
                    assert_active_module_rev(tx, &iid, expected_rev, "storage clear")?;
                    tx.execute("DELETE FROM script_storage WHERE install_id = ?1", [&iid])
                        .map_err(map_sqlite_err)?;
                    Ok(())
                })
            }
            Self::Ephemeral(map) => {
                let mut g = map.lock().unwrap_or_else(|e| e.into_inner());
                g.storage.clear();
                Ok(())
            }
        }
    }

    fn storage_keys(&self) -> AppResult<Vec<String>> {
        match self {
            Self::Sqlite {
                db,
                install_id,
                timeout,
                ..
            } => {
                let iid = install_id.clone();
                db.read_sync_bounded(*timeout, move |conn| {
                    let mut stmt = conn
                        .prepare(
                            "SELECT key FROM script_storage WHERE install_id = ?1 ORDER BY key",
                        )
                        .map_err(map_sqlite_err)?;
                    let rows = stmt
                        .query_map([&iid], |r| r.get::<_, String>(0))
                        .map_err(map_sqlite_err)?;
                    let mut out = Vec::new();
                    for r in rows {
                        out.push(r.map_err(map_sqlite_err)?);
                    }
                    Ok(out)
                })
            }
            Self::Ephemeral(map) => {
                let g = map.lock().unwrap_or_else(|e| e.into_inner());
                let mut keys: Vec<String> = g.storage.keys().cloned().collect();
                keys.sort();
                Ok(keys)
            }
        }
    }

    fn shared_get(&self, namespace: &str, key: &str) -> AppResult<Option<JsonValue>> {
        match self {
            Self::Sqlite { db, timeout, .. } => {
                let ns = namespace.to_string();
                let k = key.to_string();
                let raw: Option<String> = db.read_sync_bounded(*timeout, move |conn| {
                    let mut stmt = conn
                        .prepare(
                            "SELECT value_json FROM script_shared_cache WHERE namespace = ?1 AND key = ?2",
                        )
                        .map_err(map_sqlite_err)?;
                    let mut rows = stmt.query([&ns, &k]).map_err(map_sqlite_err)?;
                    if let Some(row) = rows.next().map_err(map_sqlite_err)? {
                        Ok(Some(row.get(0).map_err(map_sqlite_err)?))
                    } else {
                        Ok(None)
                    }
                })?;
                match raw {
                    Some(s) => Ok(Some(serde_json::from_str(&s).unwrap_or(JsonValue::Null))),
                    None => Ok(None),
                }
            }
            Self::Ephemeral(map) => {
                let g = map.lock().unwrap_or_else(|e| e.into_inner());
                Ok(g.shared
                    .get(&(namespace.to_string(), key.to_string()))
                    .and_then(|s| serde_json::from_str(s).ok()))
            }
        }
    }

    fn shared_set(&self, namespace: &str, key: &str, value_json: String) -> AppResult<()> {
        if value_json.len() > MAX_KV_VALUE_BYTES {
            return Err(AppError::non_retryable(
                "rexscript.storage.limitExceeded",
                format!("Shared cache value exceeds maximum size ({MAX_KV_VALUE_BYTES} bytes)"),
            ));
        }
        match self {
            Self::Sqlite {
                db,
                install_id,
                install_rev,
                timeout,
            } => {
                let iid = install_id.clone();
                let expected_rev = *install_rev;
                let ns = namespace.to_string();
                let k = key.to_string();
                let now = now_unix_ms();
                db.write_sync_bounded(*timeout, move |tx| {
                    assert_active_module_rev(tx, &iid, expected_rev, "shared cache write")?;
                    let count: i64 = tx
                        .query_row(
                            "SELECT COUNT(*) FROM script_shared_cache WHERE namespace = ?1 AND key != ?2",
                            [&ns, &k],
                            |r| r.get(0),
                        )
                        .map_err(map_sqlite_err)?;
                    if count as usize >= MAX_KV_KEYS_PER_SCOPE {
                        return Err(AppError::non_retryable(
                            "rexscript.storage.limitExceeded",
                            "Shared cache namespace key limit reached",
                        ));
                    }
                    tx.execute(
                        "INSERT INTO script_shared_cache (namespace, key, value_json, modified_at)
                         VALUES (?1, ?2, ?3, ?4)
                         ON CONFLICT(namespace, key) DO UPDATE SET
                           value_json = excluded.value_json,
                           modified_at = excluded.modified_at",
                        rusqlite::params![ns, k, value_json, now],
                    )
                    .map_err(map_sqlite_err)?;
                    Ok(())
                })
            }
            Self::Ephemeral(map) => {
                let mut g = map.lock().unwrap_or_else(|e| e.into_inner());
                g.shared
                    .insert((namespace.to_string(), key.to_string()), value_json);
                Ok(())
            }
        }
    }

    fn shared_remove(&self, namespace: &str, key: &str) -> AppResult<()> {
        match self {
            Self::Sqlite {
                db,
                install_id,
                install_rev,
                timeout,
            } => {
                let iid = install_id.clone();
                let expected_rev = *install_rev;
                let ns = namespace.to_string();
                let k = key.to_string();
                db.write_sync_bounded(*timeout, move |tx| {
                    assert_active_module_rev(tx, &iid, expected_rev, "shared cache remove")?;
                    tx.execute(
                        "DELETE FROM script_shared_cache WHERE namespace = ?1 AND key = ?2",
                        [&ns, &k],
                    )
                    .map_err(map_sqlite_err)?;
                    Ok(())
                })
            }
            Self::Ephemeral(map) => {
                let mut g = map.lock().unwrap_or_else(|e| e.into_inner());
                g.shared.remove(&(namespace.to_string(), key.to_string()));
                Ok(())
            }
        }
    }

    fn shared_keys(&self, namespace: &str) -> AppResult<Vec<String>> {
        match self {
            Self::Sqlite { db, timeout, .. } => {
                let ns = namespace.to_string();
                db.read_sync_bounded(*timeout, move |conn| {
                    let mut stmt = conn
                        .prepare(
                            "SELECT key FROM script_shared_cache WHERE namespace = ?1 ORDER BY key",
                        )
                        .map_err(map_sqlite_err)?;
                    let rows = stmt
                        .query_map([&ns], |r| r.get::<_, String>(0))
                        .map_err(map_sqlite_err)?;
                    let mut out = Vec::new();
                    for r in rows {
                        out.push(r.map_err(map_sqlite_err)?);
                    }
                    Ok(out)
                })
            }
            Self::Ephemeral(map) => {
                let g = map.lock().unwrap_or_else(|e| e.into_inner());
                let mut keys: Vec<String> = g
                    .shared
                    .keys()
                    .filter(|(ns, _)| ns == namespace)
                    .map(|(_, k)| k.clone())
                    .collect();
                keys.sort();
                Ok(keys)
            }
        }
    }
}

// ============================================================================
// Worker Messages & Handle
// ============================================================================

enum WorkerCommand {
    Invoke {
        invocation_id: u64,
        function_name: String,
        arg: InvokeArg,
        locale: String,
        cancel: CancellationToken,
        reply: oneshot::Sender<AppResult<VmInvokeOutcome>>,
    },
    Shutdown,
}

struct AsyncReplyMsg {
    invocation_id: u64,
    request_id: u64,
    response_json: String,
    http_error: Option<AppError>,
    used_cookie_state: bool,
}

/// Handle to a running dedicated VM worker thread for one `(installId, installRev)`.
pub struct ScriptVmHandle {
    pub install_id: String,
    pub install_rev: i64,
    cmd_tx: Sender<WorkerCommand>,
    shutdown_flag: Arc<AtomicBool>,
    healthy: Arc<AtomicBool>,
    next_invocation_id: AtomicU64,
    last_used: std::sync::Mutex<Instant>,
    join: std::sync::Mutex<Option<JoinHandle<()>>>,
}

impl ScriptVmHandle {
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        install_id: String,
        install_rev: i64,
        source: String,
        i18n: BTreeMap<String, BTreeMap<String, String>>,
        kv: KvBackend,
        net: Arc<RexNetService>,
        tokio_handle: tokio::runtime::Handle,
        budgets: VmBudgets,
    ) -> AppResult<Self> {
        if source.len() > MAX_SCRIPT_SOURCE_BYTES {
            return Err(AppError::non_retryable(
                "rexscript.install.invalidManifest",
                format!(
                    "Script source exceeds maximum allowed size ({MAX_SCRIPT_SOURCE_BYTES} bytes)"
                ),
            ));
        }

        let (cmd_tx, cmd_rx) = bounded::<WorkerCommand>(MAX_MAILBOX_CAPACITY);
        let (init_tx, init_rx) = bounded::<AppResult<()>>(1);
        let shutdown_flag = Arc::new(AtomicBool::new(false));
        let healthy = Arc::new(AtomicBool::new(true));

        let iid = install_id.clone();
        let short_id: String = install_id.chars().take(12).collect();
        let sf = shutdown_flag.clone();
        let hf = healthy.clone();

        let join = thread::Builder::new()
            .name(format!("rex-vm-{short_id}"))
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                run_vm_worker(
                    iid,
                    install_rev,
                    source,
                    i18n,
                    kv,
                    net,
                    tokio_handle,
                    budgets,
                    cmd_rx,
                    init_tx,
                    sf,
                    hf,
                );
            })
            .map_err(|e| AppError::internal(format!("Failed spawning RexScript VM thread: {e}")))?;

        match init_rx.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(())) => Ok(Self {
                install_id,
                install_rev,
                cmd_tx,
                shutdown_flag,
                healthy,
                next_invocation_id: AtomicU64::new(1),
                last_used: std::sync::Mutex::new(Instant::now()),
                join: std::sync::Mutex::new(Some(join)),
            }),
            Ok(Err(err)) => {
                let _ = join.join();
                Err(err)
            }
            Err(_) => {
                shutdown_flag.store(true, Ordering::SeqCst);
                Err(AppError::non_retryable(
                    "rexscript.vm.timeout",
                    "RexScript VM initialization timed out",
                ))
            }
        }
    }

    pub fn is_healthy(&self) -> bool {
        self.healthy.load(Ordering::SeqCst) && !self.shutdown_flag.load(Ordering::SeqCst)
    }

    pub fn last_used_at(&self) -> Instant {
        self.last_used
            .lock()
            .map(|g| *g)
            .unwrap_or_else(|_| Instant::now())
    }

    pub async fn invoke(
        &self,
        function_name: String,
        arg: InvokeArg,
        locale: String,
        cancel: CancellationToken,
    ) -> AppResult<VmInvokeOutcome> {
        if !self.is_healthy() {
            return Err(AppError::retryable(
                "rexscript.vm.busy",
                "Script VM is shutting down or invalidated",
            ));
        }
        if let Ok(mut g) = self.last_used.lock() {
            *g = Instant::now();
        }
        let invocation_id = self.next_invocation_id.fetch_add(1, Ordering::SeqCst);
        let (reply_tx, reply_rx) = oneshot::channel();
        self.cmd_tx
            .try_send(WorkerCommand::Invoke {
                invocation_id,
                function_name,
                arg,
                locale,
                cancel: cancel.clone(),
                reply: reply_tx,
            })
            .map_err(|_| {
                AppError::retryable("rexscript.vm.busy", "Script VM mailbox is full or closed")
            })?;

        tokio::select! {
            _ = cancel.cancelled() => {
                Err(AppError::non_retryable("rexscript.vm.timeout", "Script invocation cancelled"))
            }
            res = reply_rx => {
                res.map_err(|_| {
                    self.healthy.store(false, Ordering::SeqCst);
                    AppError::retryable("rexscript.vm.busy", "Script VM worker terminated unexpectedly")
                })?
            }
        }
    }

    /// Non-blocking signal to wake and stop the worker thread (H7).
    pub fn signal_shutdown(&self) {
        self.shutdown_flag.store(true, Ordering::SeqCst);
        self.healthy.store(false, Ordering::SeqCst);
        let _ = self.cmd_tx.try_send(WorkerCommand::Shutdown);
    }

    /// Join the VM thread until `deadline` expires (enables parallel bounded shutdown across all VMs, H7).
    pub fn join_until(&self, deadline: Instant) {
        let handle = self.join.lock().ok().and_then(|mut g| g.take());
        if let Some(h) = handle {
            while !h.is_finished() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5));
            }
            if h.is_finished() {
                let _ = h.join();
            } else {
                warn!(
                    install_id = %self.install_id,
                    "Script VM thread did not finish within shutdown budget; detaching"
                );
            }
        }
    }

    /// Trigger non-blocking shutdown and optionally join the VM thread within a bounded timeout.
    pub fn shutdown_and_join(&self, join_timeout: Duration) {
        self.signal_shutdown();
        self.join_until(Instant::now() + join_timeout);
    }
}

// ============================================================================
// Worker Thread Core Implementation
// ============================================================================

struct ActiveInterruptState {
    cancelled: Arc<AtomicBool>,
    /// Epoch-relative deadline (nanos since worker start) for current JS execution slice.
    slice_deadline_ns: Arc<AtomicU64>,
    worker_epoch: Instant,
    interrupted_reason: Arc<std::sync::Mutex<Option<&'static str>>>,
}

impl ActiveInterruptState {
    fn new(shutdown_flag: Arc<AtomicBool>) -> Self {
        Self {
            cancelled: shutdown_flag,
            slice_deadline_ns: Arc::new(AtomicU64::new(u64::MAX)),
            worker_epoch: Instant::now(),
            interrupted_reason: Arc::new(std::sync::Mutex::new(None)),
        }
    }

    fn arm(&self, budget: Duration) {
        if let Ok(mut g) = self.interrupted_reason.lock() {
            *g = None;
        }
        let now_ns = self.worker_epoch.elapsed().as_nanos() as u64;
        let deadline = now_ns.saturating_add(budget.as_nanos() as u64);
        self.slice_deadline_ns.store(deadline, Ordering::SeqCst);
    }

    fn disarm(&self) {
        self.slice_deadline_ns.store(u64::MAX, Ordering::SeqCst);
    }

    fn take_reason(&self) -> Option<&'static str> {
        self.interrupted_reason
            .lock()
            .ok()
            .and_then(|mut g| g.take())
    }
}

enum InvocationRejection {
    Script(String),
    Http(AppError),
}

struct InvocationSharedState {
    invocation_id: u64,
    locale: String,
    logs: Vec<ScriptLogEntry>,
    used_mutable_state: bool,
    resolved: Option<Result<String, InvocationRejection>>,
    next_request_id: u64,
    pending_callbacks: HashMap<u64, Persistent<Function<'static>>>,
    pending_cancels: HashMap<u64, CancellationToken>,
    invoke_cancel: CancellationToken,
}

impl InvocationSharedState {
    fn new(invocation_id: u64, locale: String, invoke_cancel: CancellationToken) -> Self {
        Self {
            invocation_id,
            locale,
            logs: Vec::new(),
            used_mutable_state: false,
            resolved: None,
            next_request_id: 1,
            pending_callbacks: HashMap::new(),
            pending_cancels: HashMap::new(),
            invoke_cancel,
        }
    }

    fn cancel_all_async(&mut self) {
        for (_, tok) in self.pending_cancels.drain() {
            tok.cancel();
        }
    }
}

fn classic_eval_options(filename: &str) -> EvalOptions {
    let mut opts = EvalOptions::default();
    opts.global = true;
    opts.strict = false;
    opts.backtrace_barrier = false;
    opts.promise = false;
    opts.filename = Some(filename.to_string());
    opts
}

fn extract_js_exception<'js>(ctx: &Ctx<'js>, err: rquickjs::Error) -> (String, bool) {
    match err {
        rquickjs::Error::Exception => {
            let exc = ctx.catch();
            if exc.is_null() {
                // QuickJS JS_ThrowOutOfMemory throws uncatchable JS_NULL when heap is exhausted.
                return ("InternalError: out of memory".to_string(), true);
            }
            let text = sanitize_log_message(&format_js_value(ctx, exc));
            let lower = text.to_ascii_lowercase();
            let is_oom = lower.contains("out of memory") || lower.contains("memory limit");
            (text, is_oom)
        }
        other => {
            let text = sanitize_log_message(&other.to_string());
            let is_oom = text.to_ascii_lowercase().contains("out of memory");
            (text, is_oom)
        }
    }
}

fn format_js_value<'js>(ctx: &Ctx<'js>, val: Value<'js>) -> String {
    if let Ok(s) = val.get::<String>() {
        return s;
    }
    if let Some(obj) = val.as_object() {
        let name = obj.get::<_, String>("name").ok();
        let msg = obj.get::<_, String>("message").ok();
        let stack = obj.get::<_, String>("stack").ok();
        if let Some(m) = msg {
            let prefix = name.unwrap_or_else(|| "Error".to_string());
            if let Some(st) = stack {
                if !st.trim().is_empty() {
                    return format!("{prefix}: {m}\n{st}");
                }
            }
            return format!("{prefix}: {m}");
        }
    }
    ctx.json_stringify(val)
        .ok()
        .flatten()
        .and_then(|s| s.to_string().ok())
        .unwrap_or_else(|| "JavaScript exception".to_string())
}

#[allow(clippy::too_many_arguments)]
fn run_vm_worker(
    install_id: String,
    install_rev: i64,
    source: String,
    i18n: BTreeMap<String, BTreeMap<String, String>>,
    kv: KvBackend,
    net: Arc<RexNetService>,
    tokio_handle: tokio::runtime::Handle,
    budgets: VmBudgets,
    cmd_rx: Receiver<WorkerCommand>,
    init_tx: Sender<AppResult<()>>,
    shutdown_flag: Arc<AtomicBool>,
    healthy: Arc<AtomicBool>,
) {
    let rt = match Runtime::new() {
        Ok(rt) => rt,
        Err(e) => {
            let _ = init_tx.send(Err(AppError::internal(format!(
                "Failed creating QuickJS runtime: {e}"
            ))));
            healthy.store(false, Ordering::SeqCst);
            return;
        }
    };
    rt.set_memory_limit(budgets.memory_limit);
    rt.set_max_stack_size(budgets.stack_limit);

    let interrupt_state = ActiveInterruptState::new(shutdown_flag.clone());
    let irq_cancelled = interrupt_state.cancelled.clone();
    let irq_deadline = interrupt_state.slice_deadline_ns.clone();
    let irq_epoch = interrupt_state.worker_epoch;
    let irq_reason = interrupt_state.interrupted_reason.clone();
    let active_invoke_cancel: Arc<std::sync::Mutex<Option<CancellationToken>>> =
        Arc::new(std::sync::Mutex::new(None));
    let irq_invoke_cancel = active_invoke_cancel.clone();

    rt.set_interrupt_handler(Some(Box::new(move || {
        if irq_cancelled.load(Ordering::Relaxed) {
            if let Ok(mut g) = irq_reason.lock() {
                *g = Some("shutdown");
            }
            return true;
        }
        if let Ok(g) = irq_invoke_cancel.lock() {
            if g.as_ref().is_some_and(|t| t.is_cancelled()) {
                if let Ok(mut rg) = irq_reason.lock() {
                    *rg = Some("cancelled");
                }
                return true;
            }
        }
        let dl = irq_deadline.load(Ordering::Relaxed);
        if dl != u64::MAX && (irq_epoch.elapsed().as_nanos() as u64) >= dl {
            if let Ok(mut g) = irq_reason.lock() {
                *g = Some("cpu_budget");
            }
            return true;
        }
        false
    })));

    let ctx = match Context::full(&rt) {
        Ok(ctx) => ctx,
        Err(e) => {
            let _ = init_tx.send(Err(AppError::internal(format!(
                "Failed creating QuickJS context: {e}"
            ))));
            healthy.store(false, Ordering::SeqCst);
            return;
        }
    };

    let (async_tx, async_rx) = bounded::<AsyncReplyMsg>(MAX_PENDING_ASYNC_REQUESTS * 2);
    let current_state: Rc<RefCell<Option<InvocationSharedState>>> = Rc::new(RefCell::new(None));
    let cheerio_loaded = Rc::new(RefCell::new(false));
    let i18n_arc = Arc::new(i18n);

    // Install native bridge globals & evaluate bridge + host helpers + user script
    interrupt_state.arm(budgets.js_cpu_budget);
    let init_res: AppResult<Persistent<Object<'static>>> = ctx.with(|ctx| {
        install_native_globals(
            &ctx,
            install_id.clone(),
            install_rev,
            i18n_arc.clone(),
            kv.clone(),
            Some((net.clone(), tokio_handle.clone(), async_tx.clone())),
            current_state.clone(),
            cheerio_loaded.clone(),
        )?;

        ctx.eval_with_options::<Value, _>(
            REXSCRIPT_BRIDGE_JS,
            classic_eval_options("rexscript-bridge.js"),
        )
        .map_err(|e| {
            let (msg, _) = extract_js_exception(&ctx, e);
            AppError::internal(format!("Failed evaluating RexScript bridge: {msg}"))
        })?;

        let helpers_obj: Object = ctx
            .eval_with_options(
                HOST_HELPERS_JS,
                classic_eval_options("rexscript-helpers.js"),
            )
            .map_err(|e| {
                let (msg, _) = extract_js_exception(&ctx, e);
                AppError::internal(format!("Failed evaluating RexScript helpers: {msg}"))
            })?;
        let helpers_persist = Persistent::save(&ctx, helpers_obj);

        ctx.eval_with_options::<Value, _>(
            source.as_str(),
            classic_eval_options(&format!("module-{install_id}.js")),
        )
        .map_err(|e| {
            let (msg, is_oom) = extract_js_exception(&ctx, e);
            if is_oom {
                AppError::non_retryable("rexscript.vm.memoryLimit", msg)
            } else if interrupt_state.take_reason().is_some() {
                AppError::non_retryable(
                    "rexscript.vm.timeout",
                    "Script top-level evaluation exceeded CPU budget",
                )
            } else {
                AppError::non_retryable("rexscript.invoke.scriptException", msg)
            }
        })?;

        Ok(helpers_persist)
    });
    interrupt_state.disarm();

    let helpers_persist = match init_res {
        Ok(h) => {
            let _ = init_tx.send(Ok(()));
            h
        }
        Err(err) => {
            let _ = init_tx.send(Err(err));
            healthy.store(false, Ordering::SeqCst);
            return;
        }
    };

    // Main mailbox loop: process one invocation at a time while driving async callbacks + jobs.
    let mut fatal_vm_error = false;
    while !shutdown_flag.load(Ordering::SeqCst) && !fatal_vm_error {
        match cmd_rx.recv() {
            Ok(WorkerCommand::Shutdown) | Err(_) => break,
            Ok(WorkerCommand::Invoke {
                invocation_id,
                function_name,
                arg,
                locale,
                cancel,
                reply,
            }) => {
                if let Ok(mut g) = active_invoke_cancel.lock() {
                    *g = Some(cancel.clone());
                }

                let (outcome, is_fatal) = execute_single_invocation(
                    &rt,
                    &ctx,
                    &helpers_persist,
                    &current_state,
                    &async_rx,
                    &interrupt_state,
                    &budgets,
                    invocation_id,
                    &function_name,
                    &arg,
                    locale,
                    cancel,
                );

                if let Ok(mut g) = active_invoke_cancel.lock() {
                    *g = None;
                }

                // Clean up pending callbacks & tasks before replying.
                if let Some(mut st) = current_state.borrow_mut().take() {
                    st.cancel_all_async();
                    ctx.with(|ctx| {
                        for (_, cb) in st.pending_callbacks.drain() {
                            let _ = cb.restore(&ctx);
                        }
                    });
                }
                // Drain any late async replies belonging to completed invocation
                while async_rx.try_recv().is_ok() {}

                let _ = reply.send(outcome);

                if is_fatal {
                    fatal_vm_error = true;
                    healthy.store(false, Ordering::SeqCst);
                }
            }
        }
    }

    // Explicit teardown order (B1): release persistent handles inside context before dropping Context & Runtime.
    if let Some(mut st) = current_state.borrow_mut().take() {
        st.cancel_all_async();
        ctx.with(|ctx| {
            for (_, cb) in st.pending_callbacks.drain() {
                let _ = cb.restore(&ctx);
            }
        });
    }
    ctx.with(|ctx| {
        let _ = helpers_persist.restore(&ctx);
    });
    drop(ctx);
    drop(rt);
    healthy.store(false, Ordering::SeqCst);
}

#[allow(clippy::too_many_arguments)]
fn execute_single_invocation(
    rt: &Runtime,
    ctx: &Context,
    helpers_persist: &Persistent<Object<'static>>,
    current_state: &Rc<RefCell<Option<InvocationSharedState>>>,
    async_rx: &Receiver<AsyncReplyMsg>,
    interrupt_state: &ActiveInterruptState,
    budgets: &VmBudgets,
    invocation_id: u64,
    function_name: &str,
    arg: &InvokeArg,
    locale: String,
    cancel: CancellationToken,
) -> (AppResult<VmInvokeOutcome>, bool) {
    *current_state.borrow_mut() = Some(InvocationSharedState::new(
        invocation_id,
        locale,
        cancel.clone(),
    ));

    let wall_deadline = Instant::now() + budgets.wall_clock_budget;
    let mut cpu_used = Duration::ZERO;
    let mut total_jobs_executed: usize = 0;

    let (arg_kind, arg_payload) = match arg {
        InvokeArg::None => ("none", String::new()),
        InvokeArg::Link(link) => ("link", link.clone()),
        InvokeArg::Params(map) => (
            "params",
            serde_json::to_string(map).unwrap_or_else(|_| "{}".to_string()),
        ),
    };

    // 1. Start JS entry invocation
    let remaining_cpu = budgets.js_cpu_budget.saturating_sub(cpu_used);
    let slice_start = Instant::now();
    interrupt_state.arm(remaining_cpu);
    let start_res = ctx.with(|ctx| -> AppResult<()> {
        let helpers = helpers_persist
            .clone()
            .restore(&ctx)
            .map_err(|e| AppError::internal(format!("Failed restoring host helpers: {e}")))?;
        let invoke_fn: Function = helpers
            .get("invokeEntry")
            .map_err(|e| AppError::internal(format!("Host helper invokeEntry missing: {e}")))?;

        let st_res = current_state.clone();
        let on_resolve = Function::new(ctx.clone(), move |serialized: String| {
            if let Some(st) = st_res.borrow_mut().as_mut() {
                if st.resolved.is_none() {
                    st.resolved = Some(Ok(serialized));
                }
            }
        })
        .map_err(|e| AppError::internal(format!("Failed creating onResolve callback: {e}")))?;

        let st_rej = current_state.clone();
        let on_reject = Function::new(
            ctx.clone(),
            move |err_text: String, Opt(http_error): Opt<String>| {
                if let Some(st) = st_rej.borrow_mut().as_mut() {
                    if st.resolved.is_none() {
                        let rejection = match http_error {
                            Some(metadata) => {
                                // Only the hidden host helpers can supply this argument.
                                let error = serde_json::from_str(&metadata).unwrap_or_else(|_| {
                                    AppError::internal("Failed decoding host HTTP error")
                                });
                                InvocationRejection::Http(error)
                            }
                            None => InvocationRejection::Script(err_text),
                        };
                        st.resolved = Some(Err(rejection));
                    }
                }
            },
        )
        .map_err(|e| AppError::internal(format!("Failed creating onReject callback: {e}")))?;

        let call_res: rquickjs::Result<()> =
            invoke_fn.call((function_name, arg_kind, arg_payload, on_resolve, on_reject));
        if let Err(err) = call_res {
            let (msg, is_oom) = extract_js_exception(&ctx, err);
            if is_oom {
                return Err(AppError::non_retryable("rexscript.vm.memoryLimit", msg));
            }
            if let Some(reason) = interrupt_state.take_reason() {
                return Err(map_interrupt_error(reason));
            }
            return Err(AppError::non_retryable(
                "rexscript.invoke.scriptException",
                sanitize_log_message(&msg),
            ));
        }
        Ok(())
    });
    interrupt_state.disarm();
    cpu_used = cpu_used.saturating_add(slice_start.elapsed());

    if let Some(reason) = interrupt_state.take_reason() {
        return (Err(map_interrupt_error(reason)), true);
    }
    if let Err(err) = start_res {
        // H7: Always drain trailing microtasks even on early synchronous/entry exception exits!
        let trailing_dirty = drain_trailing_microtasks(rt, interrupt_state);
        let fatal = is_fatal_vm_error(&err) || trailing_dirty;
        return (Err(err), fatal);
    }

    // 2. Drive Promise jobs & async Tokio completions until settled or budget exceeded.
    let mut job_exception_occurred = false;
    loop {
        // Run pending JS microtask jobs step-by-step with CPU & job-count budgets.
        let mut jobs_this_slice = 0usize;
        while rt.is_job_pending() {
            if cancel.is_cancelled() {
                return (
                    Err(AppError::non_retryable(
                        "rexscript.vm.timeout",
                        "Script invocation cancelled",
                    )),
                    true,
                );
            }
            if cpu_used >= budgets.js_cpu_budget {
                return (
                    Err(AppError::non_retryable(
                        "rexscript.vm.timeout",
                        "Script exceeded JS CPU execution budget",
                    )),
                    true,
                );
            }
            if Instant::now() >= wall_deadline {
                return (
                    Err(AppError::non_retryable(
                        "rexscript.vm.timeout",
                        "Script exceeded wall-clock execution deadline",
                    )),
                    true,
                );
            }
            if total_jobs_executed >= MAX_TOTAL_JOBS_PER_INVOCATION {
                return (
                    Err(AppError::non_retryable(
                        "rexscript.vm.timeout",
                        "Script exceeded microtask job budget (possible self-requeueing microtask loop)",
                    )),
                    true,
                );
            }

            let rem_cpu = budgets.js_cpu_budget.saturating_sub(cpu_used);
            let job_start = Instant::now();
            interrupt_state.arm(rem_cpu);
            let job_res = rt.execute_pending_job();
            interrupt_state.disarm();
            cpu_used = cpu_used.saturating_add(job_start.elapsed());
            total_jobs_executed += 1;
            jobs_this_slice += 1;

            if let Some(reason) = interrupt_state.take_reason() {
                return (Err(map_interrupt_error(reason)), true);
            }

            match job_res {
                Ok(_) => {}
                Err(job_err) => {
                    let msg = format!("{job_err:?}");
                    let lower = msg.to_ascii_lowercase();
                    let is_oom = lower.contains("out of memory")
                        || ctx.with(|ctx| {
                            if ctx.has_exception() {
                                let (_, oom) =
                                    extract_js_exception(&ctx, rquickjs::Error::Exception);
                                oom
                            } else {
                                false
                            }
                        });
                    if is_oom {
                        return (
                            Err(AppError::non_retryable(
                                "rexscript.vm.memoryLimit",
                                "Promise job exceeded JS memory limit",
                            )),
                            true,
                        );
                    }
                    if let Some(reason) = interrupt_state.take_reason() {
                        return (Err(map_interrupt_error(reason)), true);
                    }
                    // H7: Even if invocation is already settled, record that an unhandled job exception
                    // occurred so the VM is ALWAYS marked dirty/fatal and never reused!
                    job_exception_occurred = true;
                    let settled = current_state
                        .borrow()
                        .as_ref()
                        .is_some_and(|s| s.resolved.is_some());
                    if !settled {
                        let _ = drain_trailing_microtasks(rt, interrupt_state);
                        return (
                            Err(AppError::non_retryable(
                                "rexscript.invoke.scriptException",
                                sanitize_log_message(&format!(
                                    "Unhandled Promise job exception: {msg}"
                                )),
                            )),
                            true,
                        );
                    }
                }
            }

            // Check settlement early
            if current_state
                .borrow()
                .as_ref()
                .is_some_and(|s| s.resolved.is_some())
            {
                break;
            }
            if jobs_this_slice >= MAX_JOBS_PER_SLICE {
                break;
            }
        }

        // Check if invocation resolved or rejected
        let resolved_result = current_state
            .borrow_mut()
            .as_mut()
            .and_then(|st| st.resolved.take());

        if let Some(result) = resolved_result {
            // H7 & M5: Drain trailing microtasks BEFORE reading `used_mutable_state` and `logs`
            // so any KV/storage writes inside trailing microtasks are reflected in `used_mutable_state`!
            let trailing_dirty =
                drain_trailing_microtasks(rt, interrupt_state) || job_exception_occurred;
            let (logs, used_mutable_state) = current_state
                .borrow()
                .as_ref()
                .map(|st| (st.logs.clone(), st.used_mutable_state))
                .unwrap_or_default();

            match result {
                Ok(serialized) => {
                    let raw: RawJsReturn = match serde_json::from_str(&serialized) {
                        Ok(r) => r,
                        Err(e) => {
                            return (
                                Err(AppError::non_retryable(
                                    "rexscript.decode.invalidResult",
                                    format!("Failed decoding JS return envelope: {e}"),
                                )),
                                trailing_dirty,
                            )
                        }
                    };
                    return (
                        Ok(VmInvokeOutcome {
                            raw,
                            logs,
                            used_mutable_state,
                        }),
                        trailing_dirty,
                    );
                }
                Err(rejection) => {
                    if let Some(reason) = interrupt_state.take_reason() {
                        return (Err(map_interrupt_error(reason)), true);
                    }
                    let err_msg = match rejection {
                        InvocationRejection::Script(text) => text,
                        InvocationRejection::Http(mut error) => {
                            error.message = sanitize_log_message(&error.message);
                            return (Err(error), trailing_dirty);
                        }
                    };
                    let lower = err_msg.to_ascii_lowercase();
                    if lower.contains("out of memory") {
                        return (
                            Err(AppError::non_retryable(
                                "rexscript.vm.memoryLimit",
                                sanitize_log_message(&err_msg),
                            )),
                            true,
                        );
                    }
                    if lower.contains("interrupted") {
                        return (
                            Err(AppError::non_retryable(
                                "rexscript.vm.timeout",
                                "Script execution interrupted by CPU budget",
                            )),
                            true,
                        );
                    }
                    return (
                        Err(AppError::non_retryable(
                            "rexscript.invoke.scriptException",
                            sanitize_log_message(&err_msg),
                        )),
                        trailing_dirty,
                    );
                }
            }
        }

        // If jobs still remain (we only yielded at slice limit), loop immediately
        if rt.is_job_pending() {
            continue;
        }

        // Wait for next async completion or wall-clock deadline (including dangling-promise timeout!)
        let has_pending_async = current_state
            .borrow()
            .as_ref()
            .is_some_and(|st| !st.pending_callbacks.is_empty());

        let now = Instant::now();
        if now >= wall_deadline {
            return (
                Err(AppError::non_retryable(
                    "rexscript.vm.timeout",
                    if has_pending_async {
                        "Script timed out waiting for async bridge completion"
                    } else {
                        "Script returned an unsettled Promise that never resolved"
                    },
                )),
                true,
            );
        }

        if interrupt_state.cancelled.load(Ordering::SeqCst) {
            return (
                Err(AppError::non_retryable(
                    "rexscript.vm.busy",
                    "Script VM was shut down",
                )),
                true,
            );
        }

        let wait_step = wall_deadline
            .saturating_duration_since(now)
            .min(Duration::from_millis(25));

        match async_rx.recv_timeout(wait_step) {
            Ok(msg) => {
                // Discard stale async replies from earlier invocations (B1/B3)
                if msg.invocation_id != invocation_id {
                    continue;
                }
                let callback_opt = current_state.borrow_mut().as_mut().and_then(|st| {
                    if msg.used_cookie_state {
                        st.used_mutable_state = true;
                    }
                    st.pending_cancels.remove(&msg.request_id);
                    st.pending_callbacks.remove(&msg.request_id)
                });
                let Some(cb_persist) = callback_opt else {
                    continue;
                };

                let rem_cpu = budgets.js_cpu_budget.saturating_sub(cpu_used);
                let cb_start = Instant::now();
                interrupt_state.arm(rem_cpu);
                let cb_res = ctx.with(|ctx| -> AppResult<()> {
                    let cb = cb_persist.restore(&ctx).map_err(|e| {
                        AppError::internal(format!("Failed restoring async callback: {e}"))
                    })?;
                    let error_metadata = msg
                        .http_error
                        .as_ref()
                        .map(serde_json::to_string)
                        .transpose()
                        .map_err(|e| {
                            AppError::internal(format!("Failed encoding host HTTP error: {e}"))
                        })?;
                    let callback_result: rquickjs::Result<()> = (|| {
                        if let (Some(error), Some(metadata)) = (msg.http_error, error_metadata) {
                            let helpers = helpers_persist.clone().restore(&ctx)?;
                            let make_http_error: Function = helpers.get("makeHttpError")?;
                            let js_error: Object =
                                make_http_error.call((error.message, metadata))?;
                            cb.call((msg.response_json, js_error))
                        } else {
                            cb.call((msg.response_json,))
                        }
                    })();
                    if let Err(err) = callback_result {
                        let (txt, is_oom) = extract_js_exception(&ctx, err);
                        if is_oom {
                            return Err(AppError::non_retryable("rexscript.vm.memoryLimit", txt));
                        }
                        if let Some(reason) = interrupt_state.take_reason() {
                            return Err(map_interrupt_error(reason));
                        }
                        return Err(AppError::non_retryable(
                            "rexscript.invoke.scriptException",
                            sanitize_log_message(&txt),
                        ));
                    }
                    Ok(())
                });
                interrupt_state.disarm();
                cpu_used = cpu_used.saturating_add(cb_start.elapsed());

                if let Err(err) = cb_res {
                    let trailing_dirty = drain_trailing_microtasks(rt, interrupt_state);
                    let fatal = is_fatal_vm_error(&err) || trailing_dirty;
                    return (Err(err), fatal);
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if interrupt_state.cancelled.load(Ordering::SeqCst) {
                    return (
                        Err(AppError::non_retryable(
                            "rexscript.vm.busy",
                            "Script VM was shut down",
                        )),
                        true,
                    );
                }
                if cancel.is_cancelled() {
                    return (
                        Err(AppError::non_retryable(
                            "rexscript.vm.timeout",
                            "Script invocation cancelled",
                        )),
                        true,
                    );
                }
                // Continue polling until wall_deadline (ensures dangling promises time out cleanly)
            }
            Err(RecvTimeoutError::Disconnected) => {
                return (
                    Err(AppError::internal("Async bridge channel disconnected")),
                    true,
                );
            }
        }
    }
}

fn map_interrupt_error(reason: &str) -> AppError {
    match reason {
        "cpu_budget" => AppError::non_retryable(
            "rexscript.vm.timeout",
            "Script exceeded JS CPU execution budget",
        ),
        "cancelled" => {
            AppError::non_retryable("rexscript.vm.timeout", "Script invocation cancelled")
        }
        _ => AppError::non_retryable("rexscript.vm.busy", "Script VM was shut down"),
    }
}

/// H7: Drain bounded trailing microtasks (<= 64 jobs within 20ms) on every exit path from a VM
/// invocation. Returns `true` if residual jobs remain or error, signalling the VM must be discarded.
fn drain_trailing_microtasks(rt: &Runtime, interrupt_state: &ActiveInterruptState) -> bool {
    if !rt.is_job_pending() {
        return false;
    }
    let drain_deadline = Instant::now() + Duration::from_millis(20);
    let mut drained = 0usize;
    while rt.is_job_pending() && drained < 64 && Instant::now() < drain_deadline {
        if interrupt_state.cancelled.load(Ordering::SeqCst) {
            return true;
        }
        interrupt_state.arm(Duration::from_millis(10));
        let jr = rt.execute_pending_job();
        interrupt_state.disarm();
        drained += 1;
        if jr.is_err() || interrupt_state.take_reason().is_some() {
            return true;
        }
    }
    rt.is_job_pending()
}

fn is_fatal_vm_error(err: &AppError) -> bool {
    matches!(
        err.code.as_str(),
        "rexscript.vm.timeout" | "rexscript.vm.memoryLimit" | "rexscript.vm.busy"
    )
}

#[allow(clippy::too_many_arguments)]
fn install_native_globals<'js>(
    ctx: &Ctx<'js>,
    install_id: String,
    install_rev: i64,
    i18n: Arc<BTreeMap<String, BTreeMap<String, String>>>,
    kv: KvBackend,
    async_bridge: Option<(
        Arc<RexNetService>,
        tokio::runtime::Handle,
        Sender<AsyncReplyMsg>,
    )>,
    current_state: Rc<RefCell<Option<InvocationSharedState>>>,
    cheerio_loaded: Rc<RefCell<bool>>,
) -> AppResult<()> {
    let globals = ctx.globals();

    // 1. `_nativeLog(level, message)` — sanitized BEFORE tracing & test log capture (H2)
    {
        let st_log = current_state.clone();
        let iid = install_id.clone();
        let log_fn = Function::new(ctx.clone(), move |level: String, message: String| {
            let sanitized = crate::redact::sanitize_log_message(&message);
            let truncated = if sanitized.chars().count() > MAX_LOG_LINE_CHARS {
                let s: String = sanitized.chars().take(MAX_LOG_LINE_CHARS).collect();
                format!("{s}…")
            } else {
                sanitized
            };
            debug!(install_id = %iid, level = %level, msg = %truncated, "RexScript console");
            if let Some(st) = st_log.borrow_mut().as_mut() {
                if st.logs.len() < MAX_LOG_LINES_PER_INVOCATION {
                    st.logs.push(ScriptLogEntry {
                        level,
                        message: truncated,
                        timestamp_ms: now_unix_ms(),
                    });
                }
            }
        })
        .map_err(|e| AppError::internal(format!("Failed binding _nativeLog: {e}")))?;
        globals
            .set("_nativeLog", log_fn)
            .map_err(|e| AppError::internal(format!("Failed setting _nativeLog: {e}")))?;
    }

    // 2. `_loadCheerio()` — lazily evaluates bundled Cheerio IIFE once per VM (B5)
    {
        let loaded_flag = cheerio_loaded.clone();
        let load_cheerio_fn = Function::new(ctx.clone(), move |ctx: Ctx<'_>| -> rquickjs::Result<()> {
            if *loaded_flag.borrow() {
                return Ok(());
            }
            ctx.eval_with_options::<Value, _>(
                CHEERIO_BUNDLE_JS,
                classic_eval_options("cheerio.bundle.js"),
            )?;
            let has_load: bool = ctx
                .eval_with_options(
                    "typeof cheerio === 'object' && cheerio !== null && typeof cheerio.load === 'function'",
                    classic_eval_options("cheerio-check.js"),
                )
                .unwrap_or(false);
            if !has_load {
                return Err(ctx.throw(Value::from_string(
                    rquickjs::String::from_str(ctx.clone(), "Cheerio bundle did not export cheerio.load")?,
                )));
            }
            *loaded_flag.borrow_mut() = true;
            Ok(())
        })
        .map_err(|e| AppError::internal(format!("Failed binding _loadCheerio: {e}")))?;
        globals
            .set("_loadCheerio", load_cheerio_fn)
            .map_err(|e| AppError::internal(format!("Failed setting _loadCheerio: {e}")))?;
    }

    // 3. `callSwiftSync(methodName, paramsJson)` (B2)
    {
        let kv_sync = kv.clone();
        let i18n_sync = i18n.clone();
        let st_sync = current_state.clone();
        let sync_fn = Function::new(
            ctx.clone(),
            move |ctx: Ctx<'_>, method: String, params_json: String| -> rquickjs::Result<String> {
                let params: JsonValue = serde_json::from_str(&params_json)
                    .unwrap_or(JsonValue::Object(Default::default()));
                let result: AppResult<JsonValue> = (|| -> AppResult<JsonValue> {
                    match method.as_str() {
                        "ping" => Ok(JsonValue::String("pong".to_string())),
                        "i18n" => {
                            let raw_val =
                                params.get("value").and_then(|v| v.as_str()).unwrap_or("");
                            let locale = st_sync
                                .borrow()
                                .as_ref()
                                .map(|s| s.locale.clone())
                                .unwrap_or_else(|| "zh-CN".to_string());
                            Ok(JsonValue::String(resolve_i18n_lookup(
                                &i18n_sync, &locale, raw_val,
                            )))
                        }
                        "storage.getItem" => {
                            if let Some(st) = st_sync.borrow_mut().as_mut() {
                                st.used_mutable_state = true;
                            }
                            let key = params.get("key").and_then(|v| v.as_str()).unwrap_or("");
                            Ok(kv_sync.storage_get(key)?.unwrap_or(JsonValue::Null))
                        }
                        "storage.setItem" => {
                            if let Some(st) = st_sync.borrow_mut().as_mut() {
                                st.used_mutable_state = true;
                            }
                            let key = params.get("key").and_then(|v| v.as_str()).unwrap_or("");
                            let val = params.get("value").cloned().unwrap_or(JsonValue::Null);
                            let encoded = serde_json::to_string(&val)
                                .map_err(|e| AppError::internal(e.to_string()))?;
                            kv_sync.storage_set(key, encoded)?;
                            Ok(JsonValue::Null)
                        }
                        "storage.removeItem" => {
                            if let Some(st) = st_sync.borrow_mut().as_mut() {
                                st.used_mutable_state = true;
                            }
                            let key = params.get("key").and_then(|v| v.as_str()).unwrap_or("");
                            kv_sync.storage_remove(key)?;
                            Ok(JsonValue::Null)
                        }
                        "storage.clear" => {
                            if let Some(st) = st_sync.borrow_mut().as_mut() {
                                st.used_mutable_state = true;
                            }
                            kv_sync.storage_clear()?;
                            Ok(JsonValue::Null)
                        }
                        "storage.keys" => {
                            if let Some(st) = st_sync.borrow_mut().as_mut() {
                                st.used_mutable_state = true;
                            }
                            let keys = kv_sync.storage_keys()?;
                            Ok(JsonValue::Array(
                                keys.into_iter().map(JsonValue::String).collect(),
                            ))
                        }
                        "sharedCache.getItem" => {
                            if let Some(st) = st_sync.borrow_mut().as_mut() {
                                st.used_mutable_state = true;
                            }
                            let ns = params
                                .get("namespace")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            let key = params.get("key").and_then(|v| v.as_str()).unwrap_or("");
                            Ok(kv_sync.shared_get(ns, key)?.unwrap_or(JsonValue::Null))
                        }
                        "sharedCache.setItem" => {
                            if let Some(st) = st_sync.borrow_mut().as_mut() {
                                st.used_mutable_state = true;
                            }
                            let ns = params
                                .get("namespace")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            let key = params.get("key").and_then(|v| v.as_str()).unwrap_or("");
                            let val = params.get("value").cloned().unwrap_or(JsonValue::Null);
                            let encoded = serde_json::to_string(&val)
                                .map_err(|e| AppError::internal(e.to_string()))?;
                            kv_sync.shared_set(ns, key, encoded)?;
                            Ok(JsonValue::Null)
                        }
                        "sharedCache.removeItem" => {
                            if let Some(st) = st_sync.borrow_mut().as_mut() {
                                st.used_mutable_state = true;
                            }
                            let ns = params
                                .get("namespace")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            let key = params.get("key").and_then(|v| v.as_str()).unwrap_or("");
                            kv_sync.shared_remove(ns, key)?;
                            Ok(JsonValue::Null)
                        }
                        "sharedCache.keys" => {
                            if let Some(st) = st_sync.borrow_mut().as_mut() {
                                st.used_mutable_state = true;
                            }
                            let ns = params
                                .get("namespace")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            let keys = kv_sync.shared_keys(ns)?;
                            Ok(JsonValue::Array(
                                keys.into_iter().map(JsonValue::String).collect(),
                            ))
                        }
                        unknown => Err(AppError::non_retryable(
                            "rexscript.bridge.unsupportedMethod",
                            format!("Unsupported synchronous bridge method '{unknown}'"),
                        )),
                    }
                })();

                match result {
                    Ok(val) => {
                        Ok(serde_json::to_string(&val).unwrap_or_else(|_| "null".to_string()))
                    }
                    Err(err) => {
                        let js_str = rquickjs::String::from_str(
                            ctx.clone(),
                            &format!("[{}] {}", err.code, err.message),
                        )?;
                        Err(ctx.throw(Value::from_string(js_str)))
                    }
                }
            },
        )
        .map_err(|e| AppError::internal(format!("Failed binding callSwiftSync: {e}")))?;
        globals
            .set("callSwiftSync", sync_fn)
            .map_err(|e| AppError::internal(format!("Failed setting callSwiftSync: {e}")))?;
    }

    // 4. `callSwiftAsync(methodName, paramsJson, callback)` (B3)
    {
        let st_async = current_state.clone();
        let iid = install_id.clone();
        let async_fn = Function::new(
            ctx.clone(),
            move |ctx: Ctx<'js>,
                  method: String,
                  params_json: String,
                  callback: Function<'js>|
                  -> rquickjs::Result<()> {
                let Some((ref net, ref rt_handle, ref reply_tx)) = async_bridge else {
                    let err_json = serde_json::json!({
                        "error": "Async network bridge is disabled during script probe"
                    })
                    .to_string();
                    let _ = callback.call::<_, ()>((err_json,));
                    return Ok(());
                };

                let mut st_ref = st_async.borrow_mut();
                let Some(st) = st_ref.as_mut() else {
                    let err_json = serde_json::json!({
                        "error": "Async bridge called outside an active invocation"
                    })
                    .to_string();
                    let _ = callback.call::<_, ()>((err_json,));
                    return Ok(());
                };

                if st.pending_callbacks.len() >= MAX_PENDING_ASYNC_REQUESTS {
                    let err_json = serde_json::json!({
                        "error": "Too many concurrent async bridge requests"
                    })
                    .to_string();
                    drop(st_ref);
                    let _ = callback.call::<_, ()>((err_json,));
                    return Ok(());
                }

                let invocation_id = st.invocation_id;
                let request_id = st.next_request_id;
                st.next_request_id = st.next_request_id.wrapping_add(1);

                let req_cancel = st.invoke_cancel.child_token();
                let persisted_cb = Persistent::save(&ctx, callback);
                st.pending_callbacks.insert(request_id, persisted_cb);
                st.pending_cancels.insert(request_id, req_cancel.clone());
                drop(st_ref);

                let net_clone = net.clone();
                let tx_clone = reply_tx.clone();
                let install_id_task = iid.clone();
                rt_handle.spawn(async move {
                    let mut used_cookie_state = false;
                    let mut http_error = None;
                    let response_json = match method.as_str() {
                        "request" => match serde_json::from_str::<PluginHttpRequest>(&params_json) {
                            Ok(http_req) => {
                                let jar_before = net_clone.cookie_jars().jar_rev(&install_id_task);
                                let has_explicit_cookie = http_req
                                    .headers
                                    .as_ref()
                                    .is_some_and(|h| h.keys().any(|k| k.eq_ignore_ascii_case("cookie")));
                                let resp = net_clone
                                    .execute_plugin_http(
                                        &install_id_task,
                                        install_rev,
                                        http_req,
                                        req_cancel,
                                    )
                                    .await;
                                let jar_after = net_clone.cookie_jars().jar_rev(&install_id_task);
                                if jar_before > 0 || jar_after != jar_before || has_explicit_cookie {
                                    used_cookie_state = true;
                                }
                                let response_json = serde_json::to_string(&resp).unwrap_or_else(|_| {
                                    r#"{"error":"Failed to serialize HTTP response"}"#.to_string()
                                });
                                http_error = resp.error;
                                response_json
                            }
                            Err(e) => {
                                let error = AppError::non_retryable(
                                    "rexscript.http.transport",
                                    format!("Invalid HTTP request options: {e}"),
                                );
                                let response_json = serde_json::json!({ "error": error.message }).to_string();
                                http_error = Some(error);
                                response_json
                            }
                        },
                        "tmdb" => {
                            let parsed: JsonValue = serde_json::from_str(&params_json)
                                .unwrap_or(JsonValue::Object(Default::default()));
                            let api = parsed
                                .get("api")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let params = parsed.get("params").cloned();
                            match net_clone.execute_tmdb(&api, params, req_cancel).await {
                                Ok(val) => serde_json::to_string(&val).unwrap_or_else(|_| "{}".to_string()),
                                Err(err) => serde_json::json!({ "error": err.message }).to_string(),
                            }
                        }
                        "player" => serde_json::json!({
                            "error": "[rexscript.bridge.unsupportedMethod] Private async player bridge is not supported in this build"
                        })
                        .to_string(),
                        other => serde_json::json!({
                            "error": format!("[rexscript.bridge.unsupportedMethod] Unsupported async bridge method '{other}'")
                        })
                        .to_string(),
                    };

                    let _ = tx_clone.send(AsyncReplyMsg {
                        invocation_id,
                        request_id,
                        response_json,
                        http_error,
                        used_cookie_state,
                    });
                });

                Ok(())
            },
        )
        .map_err(|e| AppError::internal(format!("Failed binding callSwiftAsync: {e}")))?;
        globals
            .set("callSwiftAsync", async_fn)
            .map_err(|e| AppError::internal(format!("Failed setting callSwiftAsync: {e}")))?;
    }

    Ok(())
}

// ============================================================================
// Restricted Probe VM for Staging / Pre-Install Validation (B7)
// ============================================================================

/// Validate raw script source inside a fresh, isolated, no-network probe VM:
/// - Detects `REXENC` / `FWENC` encrypted envelopes before JS evaluation
/// - Evaluates in classic non-strict mode under tight memory (32 MiB) & CPU (1.5s) limits
/// - Parses & validates `WidgetMetadata`, `requiredVersion <= 0.0.6`, and unique module IDs
/// - Verifies every declared `functionName` is a callable global function
/// - Records presence of optional global `loadDetail` and `resolveSubtitleArchive`.
pub fn probe_script_source(source: &str) -> AppResult<ProbeReport> {
    if source.len() > MAX_SCRIPT_SOURCE_BYTES {
        return Err(AppError::non_retryable(
            "rexscript.install.invalidManifest",
            format!("Script source exceeds maximum allowed size ({MAX_SCRIPT_SOURCE_BYTES} bytes)"),
        ));
    }

    if let Some(enc) = detect_encrypted_envelope(source) {
        return Err(match enc {
            EncryptedEnvelopeKind::RexEnc => AppError::new(
                "rexscript.install.encryptedUnsupported",
                "Encrypted REXENC modules require an authorized Rex key session and are not supported offline",
                false,
                Some(serde_json::json!({ "envelope": "REXENC" })),
            ),
            EncryptedEnvelopeKind::FwEnc => AppError::new(
                "rexscript.install.encryptedUnsupported",
                "Legacy FWENC encrypted modules are rejected by RexScript v0.0.6",
                false,
                Some(serde_json::json!({ "envelope": "FWENC" })),
            ),
        });
    }

    let src = source.to_string();
    // Run probe on a dedicated thread with clean stack and tight budgets.
    let handle = thread::Builder::new()
        .name("rex-vm-probe".to_string())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || run_probe_on_thread(&src))
        .map_err(|e| AppError::internal(format!("Failed spawning probe VM thread: {e}")))?;

    handle
        .join()
        .map_err(|_| AppError::internal("Probe VM thread panicked"))?
}

fn run_probe_on_thread(source: &str) -> AppResult<ProbeReport> {
    let rt = Runtime::new()
        .map_err(|e| AppError::internal(format!("Failed creating probe QuickJS runtime: {e}")))?;
    rt.set_memory_limit(32 * 1024 * 1024);
    rt.set_max_stack_size(DEFAULT_JS_STACK_LIMIT);

    let shutdown = Arc::new(AtomicBool::new(false));
    let irq = ActiveInterruptState::new(shutdown);
    let irq_deadline = irq.slice_deadline_ns.clone();
    let irq_epoch = irq.worker_epoch;
    let irq_reason = irq.interrupted_reason.clone();
    rt.set_interrupt_handler(Some(Box::new(move || {
        let dl = irq_deadline.load(Ordering::Relaxed);
        if dl != u64::MAX && (irq_epoch.elapsed().as_nanos() as u64) >= dl {
            if let Ok(mut g) = irq_reason.lock() {
                *g = Some("cpu_budget");
            }
            return true;
        }
        false
    })));

    let ctx = Context::full(&rt)
        .map_err(|e| AppError::internal(format!("Failed creating probe QuickJS context: {e}")))?;

    let current_state: Rc<RefCell<Option<InvocationSharedState>>> = Rc::new(RefCell::new(Some(
        InvocationSharedState::new(0, "zh-CN".to_string(), CancellationToken::new()),
    )));
    let cheerio_loaded = Rc::new(RefCell::new(false));
    let ephemeral_kv =
        KvBackend::Ephemeral(Arc::new(std::sync::Mutex::new(EphemeralKv::default())));

    irq.arm(Duration::from_millis(1500));
    let probe_res = ctx.with(|ctx| -> AppResult<WidgetMetadata> {
        install_native_globals(
            &ctx,
            "probe".to_string(),
            0,
            Arc::new(BTreeMap::new()),
            ephemeral_kv,
            None, // No network access during probe!
            current_state.clone(),
            cheerio_loaded,
        )?;

        ctx.eval_with_options::<Value, _>(
            REXSCRIPT_BRIDGE_JS,
            classic_eval_options("rexscript-bridge.js"),
        )
        .map_err(|e| {
            let (msg, _) = extract_js_exception(&ctx, e);
            AppError::internal(format!("Probe bridge eval failed: {msg}"))
        })?;

        let helpers: Object = ctx
            .eval_with_options(
                HOST_HELPERS_JS,
                classic_eval_options("rexscript-helpers.js"),
            )
            .map_err(|e| {
                let (msg, _) = extract_js_exception(&ctx, e);
                AppError::internal(format!("Probe helpers eval failed: {msg}"))
            })?;

        ctx.eval_with_options::<Value, _>(source, classic_eval_options("probe-script.js"))
            .map_err(|e| {
                let (msg, is_oom) = extract_js_exception(&ctx, e);
                if is_oom {
                    AppError::non_retryable("rexscript.vm.memoryLimit", msg)
                } else if irq.take_reason().is_some() {
                    AppError::non_retryable(
                        "rexscript.vm.timeout",
                        "Script top-level evaluation exceeded probe CPU budget",
                    )
                } else {
                    AppError::non_retryable(
                        "rexscript.install.invalidManifest",
                        format!("Script syntax or top-level evaluation error: {msg}"),
                    )
                }
            })?;

        let get_meta_fn: Function = helpers
            .get("getMetadataJson")
            .map_err(|e| AppError::internal(e.to_string()))?;
        let meta_json: String = get_meta_fn.call(()).map_err(|e| {
            let (msg, _) = extract_js_exception(&ctx, e);
            AppError::non_retryable(
                "rexscript.install.invalidManifest",
                format!("Failed serializing WidgetMetadata: {msg}"),
            )
        })?;

        if meta_json.trim().is_empty() {
            return Err(AppError::non_retryable(
                "rexscript.install.invalidManifest",
                "Script did not define global WidgetMetadata",
            ));
        }

        let raw_meta: JsonValue = serde_json::from_str(&meta_json).map_err(|e| {
            AppError::non_retryable(
                "rexscript.install.invalidManifest",
                format!("WidgetMetadata is not valid JSON: {e}"),
            )
        })?;

        let mut metadata = WidgetMetadata::parse_and_validate(&raw_meta)?;

        let is_fn: Function = helpers
            .get("isFunction")
            .map_err(|e| AppError::internal(e.to_string()))?;

        for fn_name in metadata.declared_function_names() {
            let callable: bool = is_fn.call((fn_name.as_str(),)).unwrap_or(false);
            if !callable {
                return Err(AppError::new(
                    "rexscript.install.entryMissing",
                    format!("Declared entry function '{fn_name}' is missing or not callable"),
                    false,
                    Some(serde_json::json!({ "functionName": fn_name })),
                ));
            }
        }

        metadata.has_load_detail = is_fn.call(("loadDetail",)).unwrap_or(false);
        metadata.has_resolve_subtitle_archive =
            is_fn.call(("resolveSubtitleArchive",)).unwrap_or(false);

        Ok(metadata)
    });
    irq.disarm();

    let logs = current_state
        .borrow_mut()
        .take()
        .map(|s| s.logs)
        .unwrap_or_default();

    let metadata = probe_res?;
    Ok(ProbeReport { metadata, logs })
}
