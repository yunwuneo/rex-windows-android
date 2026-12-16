//! UniFFI entry points for the Android host.

mod android_playback;
mod callbacks;
mod drivemby;
mod rexscript;
mod sources;
mod workspace;

use std::{
    collections::HashSet,
    future::Future,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use rex_core::{
    drivemby::{sync::SyncOutboxWorker, ClientIdentity, DrivembyImageProxy, DrivembyRegistry},
    error::{AppError, AppResult},
    events::EventSink,
    rexscript::manager::ScriptEngineHub,
    sources::smb::SmbSessionManager,
    storage::{db::Db, secrets::SecretStore},
    workspace::cache::CacheMaintenanceLock,
};
use serde::{de::DeserializeOwned, Serialize};
use tokio::{runtime::Runtime, sync::OnceCell};
use tokio_util::{
    sync::CancellationToken,
    task::{AbortOnDropHandle, TaskTracker},
};

use callbacks::{AndroidBackend, QueuedEvents};
pub use callbacks::{AndroidSecretBridge, AndroidSecretError, RexEventListener};

uniffi::setup_scaffolding!();

#[derive(Debug, Clone, thiserror::Error, uniffi::Error)]
pub enum RexFfiError {
    #[error("[{code}] {message}")]
    App {
        code: String,
        message: String,
        retryable: bool,
        details_json: Option<String>,
    },
}

impl From<AppError> for RexFfiError {
    fn from(error: AppError) -> Self {
        Self::App {
            code: error.code,
            message: error.message,
            retryable: error.retryable,
            details_json: error.details.map(|value| value.to_string()),
        }
    }
}

type FfiResult<T> = Result<T, RexFfiError>;

fn decode<T: DeserializeOwned>(json: &str) -> AppResult<T> {
    serde_json::from_str(json).map_err(|error| {
        // Avoid including an invalid input value that could itself be a credential.
        AppError::invalid_arg(format!(
            "Invalid JSON request at line {}, column {}",
            error.line(),
            error.column()
        ))
    })
}

fn encode(value: impl Serialize) -> AppResult<String> {
    serde_json::to_string(&value).map_err(|_| AppError::internal("Could not encode response"))
}

struct CoreState {
    db: Db,
    secrets: SecretStore,
    registry: DrivembyRegistry,
    sync_worker: SyncOutboxWorker,
    hub: ScriptEngineHub,
    images: DrivembyImageProxy,
    smb_sessions: SmbSessionManager,
    cache_lock: CacheMaintenanceLock,
    events: Arc<QueuedEvents>,
    identity: ClientIdentity,
    platform: String,
    cancel: CancellationToken,
}

static OPEN_DATA_DIRS: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();

struct DirectoryLease(PathBuf);
impl DirectoryLease {
    fn take(path: &Path) -> AppResult<Self> {
        let mut open = OPEN_DATA_DIRS
            .get_or_init(Mutex::default)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if !open.insert(path.to_owned()) {
            return Err(AppError::non_retryable(
                "core.alreadyOpen",
                "This data directory already has a Rex core handle",
            ));
        }
        Ok(Self(path.to_owned()))
    }
}
impl Drop for DirectoryLease {
    fn drop(&mut self) {
        if let Some(open) = OPEN_DATA_DIRS.get() {
            open.lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&self.0);
        }
    }
}

struct RuntimeOwner(Option<Runtime>);
impl RuntimeOwner {
    fn runtime(&self) -> &Runtime {
        self.0.as_ref().expect("runtime is owned until drop")
    }
}
impl Drop for RuntimeOwner {
    fn drop(&mut self) {
        if let Some(runtime) = self.0.take() {
            std::thread::spawn(move || runtime.shutdown_timeout(Duration::from_secs(2)));
        }
    }
}

/// One handle owns the services and runtime for each Android data directory.
#[derive(uniffi::Object)]
pub struct RexCoreHandle {
    runtime: RuntimeOwner,
    state: Arc<CoreState>,
    accepting: Mutex<bool>,
    tasks: TaskTracker,
    shutdown_result: Arc<OnceCell<()>>,
    directory: Arc<Mutex<Option<DirectoryLease>>>,
}

#[uniffi::export]
impl RexCoreHandle {
    #[uniffi::constructor]
    pub fn new(
        data_dir: String,
        cache_dir: String,
        device_id: String,
        device_name: String,
        client_platform: String,
        secret_bridge: Box<dyn AndroidSecretBridge>,
        event_listener: Box<dyn RexEventListener>,
    ) -> FfiResult<Arc<Self>> {
        let client_name = match client_platform.as_str() {
            "android-mobile" => "Rex for Android",
            "android-tv" => "Rex for Android TV",
            _ => return Err(AppError::invalid_arg("Expected android-mobile or android-tv").into()),
        };
        if device_id.is_empty()
            || device_id.len() > 128
            || !device_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(AppError::invalid_arg("Invalid device ID").into());
        }
        let prepare_dir = |path: String| -> AppResult<PathBuf> {
            let path = PathBuf::from(path);
            if !path.is_absolute() {
                return Err(AppError::invalid_arg(
                    "Rex requires absolute data and cache directories",
                ));
            }
            std::fs::create_dir_all(&path)
                .and_then(|()| path.canonicalize())
                .map_err(|error| AppError::retryable("storage.io", error.to_string()))
        };
        let data_dir = prepare_dir(data_dir)?;
        let cache_dir = prepare_dir(cache_dir)?;
        let lease = DirectoryLease::take(&data_dir)?;
        let runtime = RuntimeOwner(Some(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .max_blocking_threads(16)
                .thread_name("rex-core")
                .enable_all()
                .build()
                .map_err(|error| {
                    AppError::internal(format!("Could not start Rex runtime: {error}"))
                })?,
        ));
        let identity = ClientIdentity {
            client_name: client_name.into(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            device_name,
            player_ua: format!("RexAndroid/{}", env!("CARGO_PKG_VERSION")),
            device_id: Some(device_id),
        };
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        runtime.runtime().spawn(async move {
            let result = CoreState::open(
                data_dir,
                cache_dir,
                identity,
                client_platform,
                secret_bridge,
                event_listener,
            )
            .await;
            let _ = sender.send(result);
        });
        let state = receiver
            .recv()
            .map_err(|_| AppError::internal("Rex initialization task failed"))??;
        Ok(Arc::new(Self {
            runtime,
            state: Arc::new(state),
            accepting: Mutex::new(true),
            tasks: TaskTracker::new(),
            shutdown_result: Arc::new(OnceCell::new()),
            directory: Arc::new(Mutex::new(Some(lease))),
        }))
    }

    pub async fn shutdown(&self) -> FfiResult<()> {
        {
            let mut accepting = self.accepting.lock().unwrap_or_else(|e| e.into_inner());
            *accepting = false;
            self.tasks.close();
            self.state.cancel.cancel();
        }
        let tasks = self.tasks.clone();
        let state = self.state.clone();
        let result = self.shutdown_result.clone();
        let directory = self.directory.clone();
        self.runtime
            .runtime()
            .spawn(async move {
                result
                    .get_or_init(|| async move {
                        tasks.wait().await;
                        state.close().await;
                        directory.lock().unwrap_or_else(|e| e.into_inner()).take();
                    })
                    .await;
            })
            .await
            .map_err(task_error)
    }
}

impl CoreState {
    pub(crate) fn invalidate_all_proxies(&self) {
        self.registry.invalidate_proxy_sessions(None);
        self.hub.net().invalidate_external_proxy();
    }

    async fn close(&self) {
        self.sync_worker.stop();
        self.sync_worker
            .flush_stopped_best_effort(Duration::from_millis(1500))
            .await;
        self.hub.media_proxy().shutdown();
        self.hub.shutdown().await;
        self.db.close().await;
    }

    async fn open(
        data_dir: PathBuf,
        cache_dir: PathBuf,
        identity: ClientIdentity,
        platform: String,
        secret_bridge: Box<dyn AndroidSecretBridge>,
        event_listener: Box<dyn RexEventListener>,
    ) -> AppResult<Self> {
        let db = tokio::task::spawn_blocking(move || Db::open_with_dirs(&data_dir, &cache_dir))
            .await
            .map_err(|_| AppError::internal("Database initialization task failed"))??;
        db.ensure_bootstrap_defaults().await?;
        let cancel = CancellationToken::new();
        let events = Arc::new(QueuedEvents::new(event_listener, cancel.clone()));
        let secrets = SecretStore::with_backend(
            db.clone(),
            Arc::new(AndroidBackend::new(secret_bridge, &events)),
        );
        let live = db.collect_referenced_secret_refs().await?;
        secrets.cleanup_orphans(&live).await?;
        for catalog in db
            .list_catalogs()
            .await?
            .into_iter()
            .filter(|entry| entry.auth_state == "ok")
        {
            let invalid_token = match catalog.token_ref.as_deref() {
                Some(reference) => matches!(
                    secrets.get(reference).await,
                    Err(rex_core::storage::secrets::SecretError::Corrupt
                        | rex_core::storage::secrets::SecretError::NotFound)
                ),
                None => true,
            };
            if invalid_token {
                db.update_catalog_state_only(catalog.id, "needs_login".into(), false, false)
                    .await?;
            }
        }
        let sink: Arc<dyn EventSink> = events.clone();
        let registry = DrivembyRegistry::with_identity(
            db.clone(),
            secrets.clone(),
            Some(sink.clone()),
            identity.clone(),
        )?;
        let hub = ScriptEngineHub::new(db.clone(), secrets.clone())?;
        hub.startup_hydrate_and_recover().await?;
        let images = DrivembyImageProxy::new(db.clone());
        let sync_worker = SyncOutboxWorker::new(db.clone(), registry.clone(), Some(sink));
        sync_worker.start();
        Ok(Self {
            db,
            secrets,
            registry,
            sync_worker,
            hub,
            images,
            events,
            identity,
            platform,
            cancel,
            smb_sessions: SmbSessionManager::new(),
            cache_lock: CacheMaintenanceLock::default(),
        })
    }
}

impl RexCoreHandle {
    async fn run_on_rt<T, F, Fut>(&self, operation: F) -> FfiResult<T>
    where
        T: Send + 'static,
        F: FnOnce(Arc<CoreState>) -> Fut + Send + 'static,
        Fut: Future<Output = AppResult<T>> + Send + 'static,
    {
        let request = self.state.cancel.child_token();
        let _request_guard = request.clone().drop_guard();
        let handle = {
            let accepting = self.accepting.lock().unwrap_or_else(|e| e.into_inner());
            if !*accepting {
                return Err(AppError::non_retryable("core.closed", "Rex Core is shut down").into());
            }
            let state = self.state.clone();
            let cancel = state.cancel.clone();
            self.runtime.runtime().spawn(self.tasks.track_future(async move {
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => Err(AppError::non_retryable("core.closed", "Rex Core is shutting down")),
                    value = rex_core::request::scope(request, operation(state)) => value,
                }
            }))
        };
        AbortOnDropHandle::new(handle)
            .await
            .map_err(task_error)?
            .map_err(Into::into)
    }
}

fn task_error(error: tokio::task::JoinError) -> RexFfiError {
    let (code, message) = if error.is_panic() {
        ("internal.taskPanicked", "A Rex Core task panicked")
    } else {
        ("internal.taskCancelled", "A Rex Core task was cancelled")
    };
    AppError::non_retryable(code, message).into()
}

impl Drop for RexCoreHandle {
    fn drop(&mut self) {
        self.state.cancel.cancel();
        self.tasks.close();
        if let Some(runtime) = self.runtime.0.take() {
            let state = self.state.clone();
            let tasks = self.tasks.clone();
            let result = self.shutdown_result.clone();
            // Keep directory ownership until SQLite writers and the runtime have shut down.
            let directory = self.directory.clone();
            std::thread::spawn(move || {
                runtime.block_on(result.get_or_init(|| async {
                    tasks.wait().await;
                    state.close().await;
                }));
                runtime.shutdown_timeout(Duration::from_secs(2));
                drop(directory);
            });
        }
    }
}

#[cfg(test)]
mod tests;
