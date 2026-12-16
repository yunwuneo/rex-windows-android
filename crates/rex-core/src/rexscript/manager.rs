//! `ScriptEngineHub` — Module source management, atomic staging/promotion/rollback,
//! active VM worker pool with LRU eviction, parameter assembly, tiered `cache.db` result
//! caching, and typed entry dispatch (B1, B6, B7, B8, B9).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::error::{now_unix_ms, AppError, AppResult};
use crate::redact::sanitize_log_message;
use crate::rexscript::media::{
    download_and_materialize_subtitle, CandidateRegistry, MaterializedSubtitle,
    PlayerDanmuAnimeView, PlayerDanmuEpisodeView, PluginMediaProxy, StreamCandidateView,
    SubtitleCandidateView,
};
use crate::rexscript::net::{
    has_signed_or_credential_url, validate_egress_url, validate_tmdb_base_url, ControlledDownload,
    RexNetService, TmdbRuntimeConfig,
};
use crate::rexscript::types::{
    assemble_params, decode_archive_selection, decode_danmu_comments, decode_danmu_detail,
    decode_danmu_search, decode_media_detail, decode_media_list, decode_stream_result,
    decode_subtitle_result, is_sensitive_param_name, ArchiveFileEntry, DanmuCommentsResult,
    DanmuEpisode, DanmuSearchResult, DetailArgs, MediaItem, MediaSubtitle, ModuleDecl,
    ModuleSourceManifest, NormalizedStreamSource, NormalizedSubtitleCandidate, ParamItem,
    WidgetMetadata,
};
use crate::rexscript::vm::{
    probe_script_source, InvokeArg, KvBackend, ScriptLogEntry, ScriptVmHandle, VmBudgets,
    MAX_SCRIPT_SOURCE_BYTES,
};
use crate::storage::db::{check_safe_rev, map_sqlite_err, Db};
use crate::storage::secrets::{SecretKind, SecretStore};

const MAX_ACTIVE_VMS: usize = 16;
const MAX_SOURCE_MANIFEST_BYTES: usize = 2 * 1024 * 1024;
const CACHE_SCOPE_RESULTS: &str = "results";

// ============================================================================
// Public DTOs (Sanitized for IPC)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptSourceDto {
    pub id: String,
    pub kind: String,
    pub normalized_uri: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_refresh_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    pub rev: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledModuleDto {
    pub install_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    pub widget_id: String,
    pub title: String,
    pub version: String,
    pub required_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    pub location_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_file_name: Option<String>,
    pub is_disabled: bool,
    pub has_previous_version: bool,
    pub install_rev: i64,
    pub rev: i64,
    pub capabilities: Vec<String>,
    pub metadata: WidgetMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleParamValueDto {
    pub name: String,
    pub title: String,
    #[serde(rename = "type")]
    pub param_type: String,
    pub is_sensitive: bool,
    pub is_set: bool,
    /// Non-sensitive current value; always `None` when `is_sensitive` is true!
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub rev: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleParamWriteItem {
    pub name: String,
    /// "keep" | "set" | "clear"
    pub action: String,
    #[serde(default)]
    pub value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceImportReport {
    pub source: ScriptSourceDto,
    pub installed: Vec<InstalledModuleDto>,
    pub failures: Vec<SourceEntryFailure>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceEntryFailure {
    pub widget_id: String,
    pub url: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TmdbConfigDto {
    pub api_key_is_set: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy_base_url: Option<String>,
    pub storage_degraded: bool,
    pub rev: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetTmdbConfigRequest {
    /// "keep" | "set" | "clear"
    pub api_key_action: String,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub proxy_base_url: Option<String>,
    #[serde(default)]
    pub expected_rev: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestInvokeResultDto {
    pub install_id: String,
    pub function_name: String,
    pub duration_ms: i64,
    pub payload: JsonValue,
    pub logs: Vec<ScriptLogEntry>,
}

#[derive(Debug, Clone)]
struct InstalledModuleRow {
    install_id: String,
    source_id: Option<String>,
    widget_id: String,
    title: String,
    version: String,
    required_version: String,
    description: Option<String>,
    author: Option<String>,
    site: Option<String>,
    icon_url: Option<String>,
    metadata: WidgetMetadata,
    location_kind: String,
    source_url: Option<String>,
    original_file_name: Option<String>,
    active_file_path: String,
    active_sha256: String,
    prev_file_path: Option<String>,
    prev_sha256: Option<String>,
    is_disabled: bool,
    install_rev: i64,
    rev: i64,
}

impl InstalledModuleRow {
    fn to_dto(&self) -> InstalledModuleDto {
        InstalledModuleDto {
            install_id: self.install_id.clone(),
            source_id: self.source_id.clone(),
            widget_id: self.widget_id.clone(),
            title: self.title.clone(),
            version: self.version.clone(),
            required_version: self.required_version.clone(),
            description: self.description.clone(),
            author: self.author.clone(),
            site: self.site.clone(),
            icon_url: self.icon_url.clone(),
            location_kind: self.location_kind.clone(),
            source_url: self.source_url.clone(),
            original_file_name: self.original_file_name.clone(),
            is_disabled: self.is_disabled,
            has_previous_version: self.prev_file_path.is_some() && self.prev_sha256.is_some(),
            install_rev: self.install_rev,
            rev: self.rev,
            capabilities: self.metadata.capabilities(),
            metadata: self.metadata.clone(),
        }
    }
}

// ============================================================================
// ScriptEngineHub
// ============================================================================

#[derive(Clone)]
pub struct ScriptEngineHub {
    inner: Arc<HubInner>,
}

struct HubInner {
    db: Db,
    secrets: SecretStore,
    net: Arc<RexNetService>,
    media_proxy: PluginMediaProxy,
    candidates: Arc<CandidateRegistry>,
    staging_dir: PathBuf,
    scripts_dir: PathBuf,
    subtitles_dir: PathBuf,
    budgets: VmBudgets,
    shutting_down: AtomicBool,
    vms: Mutex<HashMap<String, Arc<ScriptVmHandle>>>,
    install_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    source_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    tmdb_lock: Mutex<()>,
    app_user_id: String,
}

impl ScriptEngineHub {
    pub fn new(db: Db, secrets: SecretStore) -> AppResult<Self> {
        let net = Arc::new(RexNetService::with_store(db.clone(), secrets.clone())?);
        Self::with_net(db, secrets, net, VmBudgets::default())
    }

    pub fn with_net(
        db: Db,
        secrets: SecretStore,
        net: Arc<RexNetService>,
        budgets: VmBudgets,
    ) -> AppResult<Self> {
        let base = db.data_dir().to_path_buf();
        let staging_dir = base.join("imported-scripts-staging");
        let scripts_dir = base.join("imported-scripts");
        let subtitles_dir = db.cache_dir().join("rexscript-subtitles");
        fs::create_dir_all(&staging_dir)
            .map_err(|e| AppError::internal(format!("Failed creating staging dir: {e}")))?;
        fs::create_dir_all(&scripts_dir)
            .map_err(|e| AppError::internal(format!("Failed creating scripts dir: {e}")))?;
        fs::create_dir_all(&subtitles_dir)
            .map_err(|e| AppError::internal(format!("Failed creating subtitles dir: {e}")))?;

        let media_proxy = PluginMediaProxy::new(net.clone());

        Ok(Self {
            inner: Arc::new(HubInner {
                db,
                secrets,
                net,
                media_proxy,
                candidates: Arc::new(CandidateRegistry::new()),
                staging_dir,
                scripts_dir,
                subtitles_dir,
                budgets,
                shutting_down: AtomicBool::new(false),
                vms: Mutex::new(HashMap::new()),
                install_locks: Mutex::new(HashMap::new()),
                source_locks: Mutex::new(HashMap::new()),
                tmdb_lock: Mutex::new(()),
                app_user_id: format!("rex-win-{}", Uuid::new_v4().simple()),
            }),
        })
    }

    pub fn net(&self) -> &Arc<RexNetService> {
        &self.inner.net
    }

    pub fn media_proxy(&self) -> &PluginMediaProxy {
        &self.inner.media_proxy
    }

    pub fn candidates(&self) -> &Arc<CandidateRegistry> {
        &self.inner.candidates
    }

    pub fn subtitles_dir(&self) -> PathBuf {
        self.inner.subtitles_dir.clone()
    }

    /// Acquire the per-install mutation mutex so playback/subtitle activation can atomically
    /// verify active revision and commit to libmpv without racing a concurrent disable/update/uninstall (H5).
    pub async fn lock_install(&self, install_id: &str) -> tokio::sync::OwnedMutexGuard<()> {
        let lock = self.install_lock(install_id).await;
        lock.lock_owned().await
    }

    /// Verify that an installed module still exists, is enabled, and matches `expected_install_rev` (High 5).
    pub async fn verify_module_rev_active(
        &self,
        install_id: &str,
        expected_install_rev: i64,
    ) -> AppResult<()> {
        let iid = install_id.to_string();
        let state: Option<(bool, i64)> = self
            .inner
            .db
            .read(move |conn| {
                let res = conn.query_row(
                    "SELECT is_disabled, install_rev FROM installed_modules WHERE install_id = ?1",
                    [&iid],
                    |r| Ok((r.get::<_, i64>(0)? != 0, r.get::<_, i64>(1)?)),
                );
                match res {
                    Ok(v) => Ok(Some(v)),
                    Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                    Err(e) => Err(map_sqlite_err(e)),
                }
            })
            .await?;

        match state {
            None => Err(AppError::non_retryable(
                "rexscript.module.disabled",
                "Module has been uninstalled",
            )),
            Some((true, _)) => Err(AppError::non_retryable(
                "rexscript.module.disabled",
                "Module has been disabled",
            )),
            Some((false, cur_rev)) if cur_rev != expected_install_rev => {
                Err(AppError::non_retryable(
                    "rexscript.module.staleRevision",
                    "Module was updated or reconfigured; please refresh candidates",
                ))
            }
            Some((false, _)) => Ok(()),
        }
    }

    /// Download and materialize a direct subtitle attached to a stream candidate (Blocker 2).
    pub async fn materialize_direct_subtitle(
        &self,
        sub: &MediaSubtitle,
        cancel: CancellationToken,
    ) -> AppResult<MaterializedSubtitle> {
        let cand = NormalizedSubtitleCandidate {
            id: None,
            title: sub.name.clone(),
            url: sub.url.clone(),
            language: sub.language.clone(),
            headers: sub.headers.clone(),
            archive_paths: Vec::new(),
        };
        download_and_materialize_subtitle(
            &self.inner.net,
            &self.inner.subtitles_dir,
            &cand,
            cancel,
            |_archive_name, entries| async move {
                entries
                    .iter()
                    .find(|e| {
                        matches!(
                            e.file_extension.as_str(),
                            "ass" | "ssa" | "srt" | "vtt" | "sub" | "sup"
                        )
                    })
                    .or_else(|| entries.first())
                    .map(|e| e.path.clone())
                    .ok_or_else(|| {
                        AppError::non_retryable(
                            "rexscript.subtitle.invalidArchiveSelection",
                            "No subtitle entry found in archive",
                        )
                    })
            },
        )
        .await
    }

    /// Startup initialization: hydrate TMDB config, clean orphaned staging & subtitle files,
    /// verify installed script files against DB SHA-256 (auto-restoring verified `prev_file_path`
    /// or disabling corrupted installs, High 6), and prune unreferenced files (B7).
    pub async fn startup_hydrate_and_recover(&self) -> AppResult<()> {
        // 1. Hydrate TMDB config into RexNetService under serialized lock
        self.reload_tmdb_runtime_config().await?;

        // 2. Clean transient staging and subtitle temp directories
        clear_directory_contents(&self.inner.staging_dir);
        clear_directory_contents(&self.inner.subtitles_dir);

        // 3. Verify active script files against DB SHA-256 and recover/disable corrupted ones
        let rows = self.load_all_module_rows().await?;
        let mut live_paths: HashSet<PathBuf> = HashSet::new();
        for row in &rows {
            let active = PathBuf::from(&row.active_file_path);
            let active_valid = active.is_file()
                && fs::read(&active).ok().is_some_and(|b| {
                    b.len() <= MAX_SCRIPT_SOURCE_BYTES && sha256_hex(&b) == row.active_sha256
                });

            if active_valid {
                live_paths.insert(active);
                if let Some(prev) = &row.prev_file_path {
                    live_paths.insert(PathBuf::from(prev));
                }
                continue;
            }

            warn!(
                install_id = %row.install_id,
                "Installed script missing or SHA-256 mismatch on startup; attempting recovery"
            );

            // Attempt automatic rollback to verified `prev_file_path`
            let mut recovered = false;
            if let (Some(prev_path_str), Some(prev_hash)) =
                (row.prev_file_path.as_ref(), row.prev_sha256.as_ref())
            {
                let prev_path = PathBuf::from(prev_path_str);
                if let Ok(bytes) = fs::read(&prev_path) {
                    if bytes.len() <= MAX_SCRIPT_SOURCE_BYTES && sha256_hex(&bytes) == *prev_hash {
                        if let Ok(src_text) = String::from_utf8(bytes) {
                            if let Ok(probe) = probe_script_source(&src_text) {
                                if let Ok(meta_json) = serde_json::to_string(&probe.metadata) {
                                    let iid = row.install_id.clone();
                                    let expected_rev = row.install_rev;
                                    let now = now_unix_ms();
                                    let meta = probe.metadata;
                                    let p_str = prev_path_str.clone();
                                    let p_hash = prev_hash.clone();
                                    let res = self
                                        .inner
                                        .db
                                        .write(move |tx| {
                                            tx.execute(
                                                "UPDATE installed_modules
                                                 SET title = ?1, version = ?2, required_version = ?3,
                                                     description = ?4, author = ?5, site = ?6,
                                                     icon_url = ?7, metadata_json = ?8,
                                                     active_file_path = ?9, active_sha256 = ?10,
                                                     prev_file_path = NULL, prev_sha256 = NULL,
                                                     install_rev = install_rev + 1, rev = rev + 1,
                                                     modified_at = ?11
                                                 WHERE install_id = ?12 AND install_rev = ?13",
                                                rusqlite::params![
                                                    meta.title,
                                                    meta.version,
                                                    meta.required_version,
                                                    meta.description,
                                                    meta.author,
                                                    meta.site,
                                                    meta.icon_url,
                                                    meta_json,
                                                    p_str,
                                                    p_hash,
                                                    now,
                                                    iid,
                                                    expected_rev,
                                                ],
                                            )
                                            .map_err(map_sqlite_err)?;
                                            Ok(())
                                        })
                                        .await;
                                    if res.is_ok() {
                                        warn!(
                                            install_id = %row.install_id,
                                            "Auto-restored verified previous script revision on startup"
                                        );
                                        live_paths.insert(prev_path);
                                        recovered = true;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if !recovered && !row.is_disabled {
                let iid = row.install_id.clone();
                let now = now_unix_ms();
                let _ = self
                    .inner
                    .db
                    .write(move |tx| {
                        tx.execute(
                            "UPDATE installed_modules
                             SET is_disabled = 1, install_rev = install_rev + 1, rev = rev + 1, modified_at = ?1
                             WHERE install_id = ?2",
                            rusqlite::params![now, iid],
                        )
                        .map_err(map_sqlite_err)?;
                        Ok(())
                    })
                    .await;
                warn!(
                    install_id = %row.install_id,
                    "Disabled corrupted module on startup (no verified rollback available)"
                );
            }
        }
        cleanup_unreferenced_script_files(&self.inner.scripts_dir, &live_paths);

        Ok(())
    }

    /// Stop admitting new calls, shut down media proxy, and join active VMs in parallel
    /// under one shared 800ms budget (High 7, B1).
    pub async fn shutdown(&self) {
        if self.inner.shutting_down.swap(true, Ordering::SeqCst) {
            return;
        }
        info!("Shutting down RexScript engine hub");
        self.inner.media_proxy.shutdown();
        let active: Vec<Arc<ScriptVmHandle>> = {
            let mut map = self.inner.vms.lock().await;
            map.drain().map(|(_, v)| v).collect()
        };
        if !active.is_empty() {
            let _ = tokio::task::spawn_blocking(move || {
                for vm in &active {
                    vm.signal_shutdown();
                }
                let deadline = Instant::now() + Duration::from_millis(800);
                std::thread::scope(|scope| {
                    for vm in active {
                        scope.spawn(move || {
                            vm.join_until(deadline);
                        });
                    }
                });
            })
            .await;
        }
    }

    fn ensure_not_shutting_down(&self) -> AppResult<()> {
        if self.inner.shutting_down.load(Ordering::SeqCst) {
            return Err(AppError::non_retryable(
                "rexscript.vm.busy",
                "RexScript engine is shutting down",
            ));
        }
        Ok(())
    }

    async fn install_lock(&self, install_id: &str) -> Arc<Mutex<()>> {
        let mut map = self.inner.install_locks.lock().await;
        map.entry(install_id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    async fn source_lock(&self, key: &str) -> Arc<Mutex<()>> {
        let mut map = self.inner.source_locks.lock().await;
        map.entry(key.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    // ========================================================================
    // TMDB Configuration (Dedicated Settings Interface, B9)
    // ========================================================================

    pub async fn get_tmdb_config(&self) -> AppResult<TmdbConfigDto> {
        let row: Option<(Option<String>, Option<String>, i64)> = self
            .inner
            .db
            .read(|conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT api_key_ref, proxy_base_url, rev FROM tmdb_config WHERE id = 1",
                    )
                    .map_err(map_sqlite_err)?;
                let mut rows = stmt.query([]).map_err(map_sqlite_err)?;
                if let Some(r) = rows.next().map_err(map_sqlite_err)? {
                    Ok(Some((
                        r.get(0).map_err(map_sqlite_err)?,
                        r.get(1).map_err(map_sqlite_err)?,
                        r.get(2).map_err(map_sqlite_err)?,
                    )))
                } else {
                    Ok(None)
                }
            })
            .await?;

        let (api_key_ref, proxy_base_url, rev) = row.unwrap_or((None, None, 0));
        let api_key_is_set = if let Some(ref target) = api_key_ref {
            self.inner.secrets.get(target).await.is_ok()
        } else {
            false
        };

        Ok(TmdbConfigDto {
            api_key_is_set,
            proxy_base_url,
            storage_degraded: self.inner.secrets.is_degraded_to_memory(),
            rev,
        })
    }

    pub async fn set_tmdb_config(&self, req: SetTmdbConfigRequest) -> AppResult<TmdbConfigDto> {
        if let Some(rev) = req.expected_rev {
            check_safe_rev(rev)?;
        }

        // Validate proxy base URL if non-empty
        let cleaned_proxy = match req.proxy_base_url.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => {
                let valid = validate_tmdb_base_url(s)?;
                Some(valid.to_string())
            }
            _ => None,
        };

        // Serialize TMDB config mutations & runtime reload to prevent stale keep/hot-reload races (Medium 3)
        let _tmdb_guard = self.inner.tmdb_lock.lock().await;

        let mut newly_written_ref: Option<String> = None;
        enum KeyAction {
            Keep,
            Clear,
            Set(String),
        }
        let key_action = match req.api_key_action.as_str() {
            "keep" => KeyAction::Keep,
            "clear" => KeyAction::Clear,
            "set" => {
                let raw_key = req
                    .api_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| AppError::invalid_arg("TMDB API key cannot be empty"))?;
                let opaque = Uuid::new_v4().simple().to_string();
                let target = self
                    .inner
                    .secrets
                    .put(
                        SecretKind::TmdbApiKey,
                        &opaque,
                        Zeroizing::new(raw_key.to_string()),
                        "RexScript · TMDB API Key",
                    )
                    .await
                    .map_err(AppError::from)?;
                newly_written_ref = Some(target.clone());
                KeyAction::Set(target)
            }
            other => {
                return Err(AppError::invalid_arg(format!(
                    "Invalid apiKeyAction '{other}'; expected keep, set, or clear"
                )))
            }
        };

        let now = now_unix_ms();
        let proxy_for_db = cleaned_proxy.clone();
        let expected_rev = req.expected_rev;
        let write_res: AppResult<Option<String>> = self
            .inner
            .db
            .write(move |tx| {
                let cur: Option<(Option<String>, i64)> = tx
                    .query_row(
                        "SELECT api_key_ref, rev FROM tmdb_config WHERE id = 1",
                        [],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .ok();
                let cur_ref = cur.as_ref().and_then(|(r, _)| r.clone());
                let cur_rev_opt = cur.as_ref().map(|(_, rev)| *rev);
                let next_ref = match key_action {
                    KeyAction::Keep => cur_ref.clone(),
                    KeyAction::Clear => None,
                    KeyAction::Set(target) => Some(target),
                };

                match (cur_rev_opt, expected_rev) {
                    (None, None | Some(0)) => {
                        tx.execute(
                            "INSERT INTO tmdb_config (id, api_key_ref, proxy_base_url, rev, modified_at)
                             VALUES (1, ?1, ?2, 1, ?3)",
                            rusqlite::params![next_ref, proxy_for_db, now],
                        )
                        .map_err(map_sqlite_err)?;
                    }
                    (None, Some(_)) => return Err(AppError::storage_conflict(0)),
                    (Some(cur_rev), Some(exp)) if cur_rev != exp => {
                        return Err(AppError::storage_conflict(cur_rev))
                    }
                    (Some(cur_rev), _) => {
                        let next_rev = check_safe_rev(cur_rev + 1)?;
                        tx.execute(
                            "UPDATE tmdb_config SET api_key_ref = ?1, proxy_base_url = ?2, rev = ?3, modified_at = ?4 WHERE id = 1",
                            rusqlite::params![next_ref, proxy_for_db, next_rev, now],
                        )
                        .map_err(map_sqlite_err)?;
                    }
                }

                let replaced_old = cur_ref.filter(|old| next_ref.as_deref() != Some(old.as_str()));
                Ok(replaced_old)
            })
            .await;

        match write_res {
            Ok(replaced_old) => {
                if let Some(old) = replaced_old {
                    let _ = self.inner.secrets.delete(&old).await;
                }
                self.reload_tmdb_runtime_config_locked().await?;
                self.bump_cache_epoch(CACHE_SCOPE_RESULTS).await?;
                self.get_tmdb_config().await
            }
            Err(err) => {
                if let Some(orphan) = newly_written_ref {
                    let _ = self.inner.secrets.delete(&orphan).await;
                }
                Err(err)
            }
        }
    }

    async fn reload_tmdb_runtime_config(&self) -> AppResult<()> {
        let _tmdb_guard = self.inner.tmdb_lock.lock().await;
        self.reload_tmdb_runtime_config_locked().await
    }

    async fn reload_tmdb_runtime_config_locked(&self) -> AppResult<()> {
        let row: Option<(Option<String>, Option<String>)> = self
            .inner
            .db
            .read(|conn| {
                let mut stmt = conn
                    .prepare("SELECT api_key_ref, proxy_base_url FROM tmdb_config WHERE id = 1")
                    .map_err(map_sqlite_err)?;
                let mut rows = stmt.query([]).map_err(map_sqlite_err)?;
                if let Some(r) = rows.next().map_err(map_sqlite_err)? {
                    Ok(Some((
                        r.get(0).map_err(map_sqlite_err)?,
                        r.get(1).map_err(map_sqlite_err)?,
                    )))
                } else {
                    Ok(None)
                }
            })
            .await?;

        let (api_key_ref, proxy_base_url) = row.unwrap_or((None, None));
        let api_key = match api_key_ref {
            Some(ref target) => self.inner.secrets.get(target).await.ok(),
            None => None,
        };
        self.inner.net.set_tmdb_config(TmdbRuntimeConfig {
            api_key,
            proxy_base_url,
        });
        Ok(())
    }

    // ========================================================================
    // Sources & Module Installation / Update / Rollback / Uninstall (B7)
    // ========================================================================

    pub async fn list_sources(&self) -> AppResult<Vec<ScriptSourceDto>> {
        self.inner
            .db
            .read(|conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, kind, normalized_uri, title, description, icon_url, last_refresh_at, last_error, rev
                         FROM script_sources ORDER BY created_at DESC",
                    )
                    .map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map([], |r| {
                        Ok(ScriptSourceDto {
                            id: r.get(0)?,
                            kind: r.get(1)?,
                            normalized_uri: r.get(2)?,
                            title: r.get(3)?,
                            description: r.get(4)?,
                            icon_url: r.get(5)?,
                            last_refresh_at: r.get(6)?,
                            last_error: r.get(7)?,
                            rev: r.get(8)?,
                        })
                    })
                    .map_err(map_sqlite_err)?;
                let mut out = Vec::new();
                for r in rows {
                    out.push(r.map_err(map_sqlite_err)?);
                }
                Ok(out)
            })
            .await
    }

    pub async fn list_modules(&self) -> AppResult<Vec<InstalledModuleDto>> {
        let rows = self.load_all_module_rows().await?;
        Ok(rows.into_iter().map(|r| r.to_dto()).collect())
    }

    /// Reorder installed modules by updating `sort_order` inside one transaction (Phase 4 §3.1).
    pub async fn reorder_modules(
        &self,
        ordered_install_ids: Vec<String>,
    ) -> AppResult<Vec<InstalledModuleDto>> {
        self.ensure_not_shutting_down()?;
        if ordered_install_ids.len() > 500 {
            return Err(AppError::invalid_arg("Too many module installIds"));
        }
        let now = now_unix_ms();
        self.inner
            .db
            .write(move |tx| {
                for (idx, iid) in ordered_install_ids.iter().enumerate() {
                    tx.execute(
                        "UPDATE installed_modules
                         SET sort_order = ?1, rev = rev + 1, modified_at = ?2
                         WHERE install_id = ?3",
                        rusqlite::params![idx as i64, now, iid],
                    )
                    .map_err(map_sqlite_err)?;
                }
                Ok(())
            })
            .await?;
        self.list_modules().await
    }

    /// Import a local `.js` script file (validated via staging + probe VM + atomic promotion).
    pub async fn import_local_file(&self, file_path: &Path) -> AppResult<InstalledModuleDto> {
        self.ensure_not_shutting_down()?;
        let meta = fs::metadata(file_path).map_err(|e| {
            AppError::non_retryable(
                "rexscript.install.io",
                format!("Cannot read local script '{}': {e}", file_path.display()),
            )
        })?;
        if meta.len() as usize > MAX_SCRIPT_SOURCE_BYTES {
            return Err(AppError::non_retryable(
                "rexscript.install.invalidManifest",
                format!("Local script exceeds maximum size ({MAX_SCRIPT_SOURCE_BYTES} bytes)"),
            ));
        }
        let bytes = fs::read(file_path).map_err(|e| {
            AppError::non_retryable(
                "rexscript.install.io",
                format!("Failed reading local script: {e}"),
            )
        })?;
        let source_text = String::from_utf8(bytes).map_err(|_| {
            AppError::non_retryable(
                "rexscript.install.invalidManifest",
                "Local script file must be valid UTF-8",
            )
        })?;
        let original_name = file_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("module.js")
            .to_string();

        self.import_local_source_text(&original_name, &source_text)
            .await
    }

    /// Import raw UTF-8 JS source text as a `local` module (used by both file picker and tests).
    pub async fn import_local_source_text(
        &self,
        original_file_name: &str,
        source_text: &str,
    ) -> AppResult<InstalledModuleDto> {
        self.ensure_not_shutting_down()?;
        let norm_uri = format!("local://{}", original_file_name.trim());
        let source_id = self
            .upsert_source("local", &norm_uri, Some(original_file_name), None, None)
            .await?;

        let row = self
            .stage_probe_and_commit(
                source_text,
                Some(source_id),
                "local",
                None,
                Some(original_file_name.to_string()),
                None,
                None,
            )
            .await?;
        Ok(row.to_dto())
    }

    /// Import a single remote `.js` script URL via controlled egress.
    pub async fn import_single_url(&self, raw_url: &str) -> AppResult<InstalledModuleDto> {
        self.ensure_not_shutting_down()?;
        let validated = validate_egress_url(raw_url, false)?;
        let norm_url = validated.to_string();
        let lock = self.source_lock(&norm_url).await;
        let _guard = lock.lock().await;

        let ControlledDownload {
            status,
            body: bytes,
            ..
        } = self
            .inner
            .net
            .fetch_controlled_bytes(
                &norm_url,
                &BTreeMap::new(),
                Duration::from_secs(20),
                MAX_SCRIPT_SOURCE_BYTES,
                false,
                CancellationToken::new(),
            )
            .await?;
        if !(200..300).contains(&status) {
            return Err(AppError::new(
                "rexscript.http.status",
                format!("Failed downloading module script: HTTP {status}"),
                status >= 500 || status == 429,
                Some(serde_json::json!({ "statusCode": status })),
            ));
        }
        let source_text = String::from_utf8(bytes).map_err(|_| {
            AppError::non_retryable(
                "rexscript.install.invalidManifest",
                "Remote script payload is not valid UTF-8",
            )
        })?;

        let source_id = self
            .upsert_source("single_url", &norm_url, None, None, None)
            .await?;

        let row = self
            .stage_probe_and_commit(
                &source_text,
                Some(source_id.clone()),
                "remote",
                Some(norm_url),
                None,
                None,
                None,
            )
            .await?;

        let _ = self
            .mark_source_refreshed(&source_id, Some(&row.title), None, None)
            .await;
        Ok(row.to_dto())
    }

    /// Import a module source JSON manifest (`{ title?, description?, icon?, widgets: Entry[] }`).
    /// Commits each module independently and reports per-entry failures without rolling back others (B7).
    pub async fn import_source_manifest(&self, raw_url: &str) -> AppResult<SourceImportReport> {
        self.ensure_not_shutting_down()?;
        let validated = validate_egress_url(raw_url, false)?;
        let norm_url = validated.to_string();
        let lock = self.source_lock(&norm_url).await;
        let _guard = lock.lock().await;

        // H6: Snapshot any pre-existing installs for this source URL BEFORE downloading manifest JSON
        // so a concurrent uninstall during manifest or entry download can never resurrect a module!
        let pre_existing = self.snapshot_installs_for_source_uri(&norm_url).await?;

        let ControlledDownload {
            status,
            body: bytes,
            ..
        } = self
            .inner
            .net
            .fetch_controlled_bytes(
                &norm_url,
                &BTreeMap::new(),
                Duration::from_secs(20),
                MAX_SOURCE_MANIFEST_BYTES,
                false,
                CancellationToken::new(),
            )
            .await?;
        if !(200..300).contains(&status) {
            return Err(AppError::new(
                "rexscript.http.status",
                format!("Failed downloading module source manifest: HTTP {status}"),
                status >= 500 || status == 429,
                Some(serde_json::json!({ "statusCode": status })),
            ));
        }

        let manifest: ModuleSourceManifest = serde_json::from_slice(&bytes).map_err(|e| {
            AppError::non_retryable(
                "rexscript.install.invalidManifest",
                format!("Invalid module source JSON manifest: {e}"),
            )
        })?;

        let source_id = self
            .upsert_source(
                "source_json",
                &norm_url,
                manifest.title.as_deref(),
                manifest.description.as_deref(),
                manifest.icon.as_deref(),
            )
            .await?;

        self.sync_manifest_entries(&source_id, &validated, &manifest, &pre_existing)
            .await
    }

    /// Refresh an existing remote source (`single_url` or `source_json`). Failed refresh preserves old installs (B7).
    pub async fn refresh_source(&self, source_id: &str) -> AppResult<SourceImportReport> {
        self.ensure_not_shutting_down()?;
        let source = self.get_source_by_id(source_id).await?;
        let lock = self.source_lock(&source.normalized_uri).await;
        let _guard = lock.lock().await;

        match source.kind.as_str() {
            "single_url" => {
                let res = self.fetch_and_update_single_source(&source).await;
                match res {
                    Ok(dto) => {
                        self.mark_source_refreshed(&source.id, Some(&dto.title), None, None)
                            .await?;
                        let updated_source = self.get_source_by_id(&source.id).await?;
                        Ok(SourceImportReport {
                            source: updated_source,
                            installed: vec![dto],
                            failures: Vec::new(),
                        })
                    }
                    Err(err) => {
                        let _ = self
                            .mark_source_refreshed(&source.id, None, None, Some(&err.message))
                            .await;
                        Err(err)
                    }
                }
            }
            "source_json" => {
                // H6: Snapshot ALL pre-existing installs for this source BEFORE downloading the manifest
                // so a module uninstalled during manifest download or an earlier widget's download is NEVER resurrected!
                let pre_existing = self.snapshot_installs_for_source_id(&source.id).await?;
                let validated = validate_egress_url(&source.normalized_uri, false)?;
                let fetched = self
                    .inner
                    .net
                    .fetch_controlled_bytes(
                        validated.as_str(),
                        &BTreeMap::new(),
                        Duration::from_secs(20),
                        MAX_SOURCE_MANIFEST_BYTES,
                        false,
                        CancellationToken::new(),
                    )
                    .await;
                let ControlledDownload {
                    status,
                    body: bytes,
                    ..
                } = match fetched {
                    Ok(v) => v,
                    Err(err) => {
                        let _ = self
                            .mark_source_refreshed(&source.id, None, None, Some(&err.message))
                            .await;
                        return Err(err);
                    }
                };
                if !(200..300).contains(&status) {
                    let err = AppError::new(
                        "rexscript.http.status",
                        format!("Refresh failed with HTTP {status}"),
                        status >= 500 || status == 429,
                        Some(serde_json::json!({ "statusCode": status })),
                    );
                    let _ = self
                        .mark_source_refreshed(&source.id, None, None, Some(&err.message))
                        .await;
                    return Err(err);
                }
                let manifest: ModuleSourceManifest = match serde_json::from_slice(&bytes) {
                    Ok(m) => m,
                    Err(e) => {
                        let err = AppError::non_retryable(
                            "rexscript.install.invalidManifest",
                            format!("Invalid module source JSON manifest: {e}"),
                        );
                        let _ = self
                            .mark_source_refreshed(&source.id, None, None, Some(&err.message))
                            .await;
                        return Err(err);
                    }
                };
                self.sync_manifest_entries(&source.id, &validated, &manifest, &pre_existing)
                    .await
            }
            other => Err(AppError::invalid_arg(format!(
                "Source kind '{other}' does not support remote refresh"
            ))),
        }
    }

    async fn fetch_and_update_single_source(
        &self,
        source: &ScriptSourceDto,
    ) -> AppResult<InstalledModuleDto> {
        // H6: Capture existing install identity & revision BEFORE network download so a concurrent
        // uninstall during download is NEVER treated as a fresh INSERT resurrection!
        let existing_install = self
            .find_install_by_source_and_url(&source.id, &source.normalized_uri)
            .await?;
        let explicit_update = if let Some(ref iid) = existing_install {
            let row = self.load_module_row(iid).await?;
            Some((row.install_id, row.install_rev))
        } else {
            None
        };

        let ControlledDownload {
            status,
            body: bytes,
            ..
        } = self
            .inner
            .net
            .fetch_controlled_bytes(
                &source.normalized_uri,
                &BTreeMap::new(),
                Duration::from_secs(20),
                MAX_SCRIPT_SOURCE_BYTES,
                false,
                CancellationToken::new(),
            )
            .await?;
        if !(200..300).contains(&status) {
            return Err(AppError::new(
                "rexscript.http.status",
                format!("Script refresh failed with HTTP {status}"),
                status >= 500 || status == 429,
                Some(serde_json::json!({ "statusCode": status })),
            ));
        }
        let text = String::from_utf8(bytes).map_err(|_| {
            AppError::non_retryable(
                "rexscript.install.invalidManifest",
                "Refreshed script is not valid UTF-8",
            )
        })?;
        let row = self
            .stage_probe_and_commit(
                &text,
                Some(source.id.clone()),
                "remote",
                Some(source.normalized_uri.clone()),
                None,
                explicit_update,
                None,
            )
            .await?;
        Ok(row.to_dto())
    }

    async fn sync_manifest_entries(
        &self,
        source_id: &str,
        base_url: &Url,
        manifest: &ModuleSourceManifest,
        pre_existing: &HashMap<String, (String, i64)>,
    ) -> AppResult<SourceImportReport> {
        let mut installed = Vec::new();
        let mut failures = Vec::new();

        for entry in &manifest.widgets {
            let entry_url = match base_url
                .join(entry.url.trim())
                .ok()
                .and_then(|u| validate_egress_url(u.as_str(), false).ok())
            {
                Some(u) => u.to_string(),
                None => {
                    failures.push(SourceEntryFailure {
                        widget_id: entry.id.clone(),
                        url: entry.url.clone(),
                        code: "rexscript.http.blockedTarget".to_string(),
                        message: "Entry URL is invalid or blocked by egress policy".to_string(),
                    });
                    continue;
                }
            };

            // H6: Prefer the snapshot captured BEFORE manifest download; fall back to live lookup
            // only for brand-new widget IDs not present when sync began.
            let explicit_update = if let Some(pair) = pre_existing.get(&entry.id) {
                Some(pair.clone())
            } else {
                let existing = match self
                    .find_install_by_source_and_widget(source_id, &entry.id)
                    .await
                {
                    Ok(v) => v,
                    Err(err) => {
                        failures.push(SourceEntryFailure {
                            widget_id: entry.id.clone(),
                            url: entry_url,
                            code: err.code,
                            message: err.message,
                        });
                        continue;
                    }
                };
                if let Some(ref iid) = existing {
                    match self.load_module_row(iid).await {
                        Ok(r) => Some((r.install_id, r.install_rev)),
                        Err(err) => {
                            failures.push(SourceEntryFailure {
                                widget_id: entry.id.clone(),
                                url: entry_url,
                                code: err.code,
                                message: err.message,
                            });
                            continue;
                        }
                    }
                } else {
                    None
                }
            };

            let fetched = self
                .inner
                .net
                .fetch_controlled_bytes(
                    &entry_url,
                    &BTreeMap::new(),
                    Duration::from_secs(20),
                    MAX_SCRIPT_SOURCE_BYTES,
                    false,
                    CancellationToken::new(),
                )
                .await;

            let ControlledDownload {
                status,
                body: bytes,
                ..
            } = match fetched {
                Ok(v) => v,
                Err(err) => {
                    failures.push(SourceEntryFailure {
                        widget_id: entry.id.clone(),
                        url: entry_url,
                        code: err.code,
                        message: err.message,
                    });
                    continue;
                }
            };

            if !(200..300).contains(&status) {
                failures.push(SourceEntryFailure {
                    widget_id: entry.id.clone(),
                    url: entry_url,
                    code: "rexscript.http.status".to_string(),
                    message: format!("HTTP {status}"),
                });
                continue;
            }

            let Ok(text) = String::from_utf8(bytes) else {
                failures.push(SourceEntryFailure {
                    widget_id: entry.id.clone(),
                    url: entry_url,
                    code: "rexscript.install.invalidManifest".to_string(),
                    message: "Script is not valid UTF-8".to_string(),
                });
                continue;
            };

            match self
                .stage_probe_and_commit(
                    &text,
                    Some(source_id.to_string()),
                    "remote",
                    Some(entry_url.clone()),
                    None,
                    explicit_update,
                    Some(entry.id.as_str()),
                )
                .await
            {
                Ok(row) => installed.push(row.to_dto()),
                Err(err) => failures.push(SourceEntryFailure {
                    widget_id: entry.id.clone(),
                    url: entry_url,
                    code: err.code,
                    message: err.message,
                }),
            }
        }

        let err_summary = if failures.is_empty() {
            None
        } else {
            Some(format!("{} module(s) failed during sync", failures.len()))
        };
        let _ = self
            .mark_source_refreshed(
                source_id,
                manifest.title.as_deref(),
                manifest.description.as_deref(),
                err_summary.as_deref(),
            )
            .await;

        let source = self.get_source_by_id(source_id).await?;
        Ok(SourceImportReport {
            source,
            installed,
            failures,
        })
    }

    /// Update a single remote module from its `source_url` (preserving `install_id`, storage & params).
    pub async fn update_module(&self, install_id: &str) -> AppResult<InstalledModuleDto> {
        self.ensure_not_shutting_down()?;
        let row = self.load_module_row(install_id).await?;
        let Some(url) = row.source_url.clone() else {
            return Err(AppError::invalid_arg(
                "Local modules cannot be updated from a remote URL",
            ));
        };

        let ControlledDownload {
            status,
            body: bytes,
            ..
        } = self
            .inner
            .net
            .fetch_controlled_bytes(
                &url,
                &BTreeMap::new(),
                Duration::from_secs(20),
                MAX_SCRIPT_SOURCE_BYTES,
                false,
                CancellationToken::new(),
            )
            .await?;
        if !(200..300).contains(&status) {
            return Err(AppError::new(
                "rexscript.http.status",
                format!("Module update failed with HTTP {status}"),
                status >= 500 || status == 429,
                Some(serde_json::json!({ "statusCode": status })),
            ));
        }
        let text = String::from_utf8(bytes).map_err(|_| {
            AppError::non_retryable(
                "rexscript.install.invalidManifest",
                "Updated script is not valid UTF-8",
            )
        })?;

        let updated = self
            .stage_probe_and_commit(
                &text,
                row.source_id.clone(),
                &row.location_kind,
                Some(url),
                row.original_file_name.clone(),
                Some((row.install_id, row.install_rev)),
                None,
            )
            .await?;
        Ok(updated.to_dto())
    }

    /// Roll back an updated module to its verified `prev_file_path`, keeping `install_id` and user params (B7).
    pub async fn rollback_module(&self, install_id: &str) -> AppResult<InstalledModuleDto> {
        self.ensure_not_shutting_down()?;
        let lock = self.install_lock(install_id).await;
        let _guard = lock.lock().await;

        let row = self.load_module_row(install_id).await?;
        let (Some(prev_path), Some(prev_hash)) =
            (row.prev_file_path.clone(), row.prev_sha256.clone())
        else {
            return Err(AppError::non_retryable(
                "rexscript.install.noRollback",
                "No previous version is available for rollback",
            ));
        };

        let bytes = fs::read(&prev_path).map_err(|e| {
            AppError::non_retryable(
                "rexscript.install.noRollback",
                format!("Previous script file is missing or unreadable: {e}"),
            )
        })?;
        if sha256_hex(&bytes) != prev_hash {
            return Err(AppError::non_retryable(
                "rexscript.install.noRollback",
                "Previous script file integrity check failed",
            ));
        }
        let source_text = String::from_utf8(bytes).map_err(|_| {
            AppError::non_retryable(
                "rexscript.install.invalidManifest",
                "Previous script file is not valid UTF-8",
            )
        })?;
        let probe = probe_script_source(&source_text)?;
        let meta_json = serde_json::to_string(&probe.metadata)
            .map_err(|e| AppError::internal(e.to_string()))?;

        // Invalidate live VM, candidates & cookies before committing rollback
        self.evict_vm(install_id).await;
        self.inner.candidates.revoke_install_candidates(install_id);
        self.inner.net.clear_install_cookies(install_id);

        let iid = install_id.to_string();
        let expected_install_rev = row.install_rev;
        let now = now_unix_ms();
        let meta_clone = probe.metadata.clone();
        let prev_path_for_db = prev_path.clone();
        let prev_hash_for_db = prev_hash.clone();
        let cur_path_as_prev = row.active_file_path.clone();
        let cur_hash_as_prev = row.active_sha256.clone();

        self.inner
            .db
            .write(move |tx| {
                let changed = tx
                    .execute(
                        "UPDATE installed_modules
                         SET title = ?1, version = ?2, required_version = ?3, description = ?4,
                             author = ?5, site = ?6, icon_url = ?7, metadata_json = ?8,
                             active_file_path = ?9, active_sha256 = ?10,
                             prev_file_path = ?11, prev_sha256 = ?12,
                             install_rev = install_rev + 1, rev = rev + 1, modified_at = ?13
                         WHERE install_id = ?14 AND install_rev = ?15",
                        rusqlite::params![
                            meta_clone.title,
                            meta_clone.version,
                            meta_clone.required_version,
                            meta_clone.description,
                            meta_clone.author,
                            meta_clone.site,
                            meta_clone.icon_url,
                            meta_json,
                            prev_path_for_db,
                            prev_hash_for_db,
                            cur_path_as_prev,
                            cur_hash_as_prev,
                            now,
                            iid,
                            expected_install_rev,
                        ],
                    )
                    .map_err(map_sqlite_err)?;
                if changed == 0 {
                    return Err(AppError::storage_conflict(expected_install_rev));
                }
                Ok(())
            })
            .await?;

        self.purge_module_result_cache(install_id).await;
        let updated = self.load_module_row(install_id).await?;
        Ok(updated.to_dto())
    }

    /// Core atomic staging -> probe -> file promote -> CAS DB commit pipeline (B7, High 6, Low 1).
    #[allow(clippy::too_many_arguments)]
    async fn stage_probe_and_commit(
        &self,
        source_text: &str,
        source_id: Option<String>,
        location_kind: &str,
        source_url: Option<String>,
        original_file_name: Option<String>,
        explicit_update: Option<(String, i64)>,
        expected_widget_id: Option<&str>,
    ) -> AppResult<InstalledModuleRow> {
        // 0. Check source size BEFORE creating any staging file on disk (Low 1)
        if source_text.len() > MAX_SCRIPT_SOURCE_BYTES {
            return Err(AppError::non_retryable(
                "rexscript.install.invalidManifest",
                format!("Script source exceeds maximum size ({MAX_SCRIPT_SOURCE_BYTES} bytes)"),
            ));
        }

        // 1. Write to staging file first (same volume) and flush
        let stage_path = self
            .inner
            .staging_dir
            .join(format!("{}.js.stage", Uuid::new_v4()));
        {
            let mut file = fs::File::create(&stage_path)
                .map_err(|e| AppError::internal(format!("Failed creating staging script: {e}")))?;
            file.write_all(source_text.as_bytes())
                .map_err(|e| AppError::internal(format!("Failed writing staging script: {e}")))?;
            file.sync_all()
                .map_err(|e| AppError::internal(format!("Failed flushing staging script: {e}")))?;
        }

        // 2. Probe in restricted no-network VM
        let probe_res = probe_script_source(source_text);
        let probe = match probe_res {
            Ok(p) => p,
            Err(err) => {
                let _ = fs::remove_file(&stage_path);
                return Err(err);
            }
        };

        // Verify manifest entry.id matches probed WidgetMetadata.id (High 6)
        if let Some(exp_wid) = expected_widget_id {
            if !exp_wid.trim().is_empty() && probe.metadata.id != exp_wid.trim() {
                let _ = fs::remove_file(&stage_path);
                return Err(AppError::non_retryable(
                    "rexscript.install.invalidManifest",
                    format!(
                        "Manifest entry id '{}' does not match script WidgetMetadata.id '{}'",
                        exp_wid.trim(),
                        probe.metadata.id
                    ),
                ));
            }
        }

        let new_hash = sha256_hex(source_text.as_bytes());
        let meta_json = match serde_json::to_string(&probe.metadata) {
            Ok(s) => s,
            Err(e) => {
                let _ = fs::remove_file(&stage_path);
                return Err(AppError::internal(e.to_string()));
            }
        };

        // Determine whether this is an explicit update, same-source update, or brand-new install (B7, High 6)
        let explicit_update_expected_rev = explicit_update.as_ref().map(|(_, rev)| *rev);
        let target_install_id = if let Some((explicit_id, _)) = explicit_update {
            Some(explicit_id)
        } else if let Some(ref sid) = source_id {
            self.find_install_by_source_and_widget(sid, &probe.metadata.id)
                .await?
        } else {
            None
        };

        let install_id = target_install_id
            .clone()
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let lock = self.install_lock(&install_id).await;
        let _guard = lock.lock().await;

        let existing = if target_install_id.is_some() {
            self.load_module_row(&install_id).await.ok()
        } else {
            None
        };

        // Explicit update MUST NOT resurrect an uninstalled module or overwrite a concurrent update (High 6)
        if let Some(expected_rev) = explicit_update_expected_rev {
            let Some(ref ex) = existing else {
                let _ = fs::remove_file(&stage_path);
                return Err(AppError::non_retryable(
                    "storage.notFound",
                    format!("Installed module '{install_id}' no longer exists"),
                ));
            };
            if ex.install_rev != expected_rev {
                let _ = fs::remove_file(&stage_path);
                return Err(AppError::storage_conflict(ex.install_rev));
            }
        }

        // Idempotent re-import of identical content from the same source -> return existing record cleanly!
        if let Some(ref ex) = existing {
            if ex.active_sha256 == new_hash && Path::new(&ex.active_file_path).is_file() {
                let _ = fs::remove_file(&stage_path);
                return Ok(ex.clone());
            }
        }

        // 3. Promote staged file into `imported-scripts/<installId>/<sha256>.js`
        let mod_dir = self.inner.scripts_dir.join(&install_id);
        if let Err(e) = fs::create_dir_all(&mod_dir) {
            let _ = fs::remove_file(&stage_path);
            return Err(AppError::internal(format!(
                "Failed creating module directory: {e}"
            )));
        }
        let dest_path = mod_dir.join(format!("{new_hash}.js"));
        let promoted = !dest_path.exists();
        if promoted {
            if let Err(e) = fs::rename(&stage_path, &dest_path) {
                let _ = fs::remove_file(&stage_path);
                return Err(AppError::internal(format!(
                    "Failed promoting staged script atomically: {e}"
                )));
            }
        } else {
            let _ = fs::remove_file(&stage_path);
        }

        // 4. Pause/evict old VM, revoke candidates & clear cookies if updating
        if existing.is_some() {
            self.evict_vm(&install_id).await;
            self.inner.candidates.revoke_install_candidates(&install_id);
            self.inner.net.clear_install_cookies(&install_id);
        }

        // 5. Commit in a single SQLite CAS transaction
        let now = now_unix_ms();
        let dest_str = dest_path.to_string_lossy().to_string();
        let iid_db = install_id.clone();
        let meta_db = probe.metadata.clone();
        let loc_kind = location_kind.to_string();
        let ex_opt = existing.clone();

        let db_res = self
            .inner
            .db
            .write(move |tx| {
                if let Some(ex) = ex_opt {
                    let changed = tx
                        .execute(
                            "UPDATE installed_modules
                             SET widget_id = ?1, title = ?2, version = ?3, required_version = ?4,
                                 description = ?5, author = ?6, site = ?7, icon_url = ?8,
                                 metadata_json = ?9, source_url = COALESCE(?10, source_url),
                                 original_file_name = COALESCE(?11, original_file_name),
                                 active_file_path = ?12, active_sha256 = ?13,
                                 prev_file_path = ?14, prev_sha256 = ?15,
                                 install_rev = install_rev + 1, rev = rev + 1, modified_at = ?16
                             WHERE install_id = ?17 AND install_rev = ?18",
                            rusqlite::params![
                                meta_db.id,
                                meta_db.title,
                                meta_db.version,
                                meta_db.required_version,
                                meta_db.description,
                                meta_db.author,
                                meta_db.site,
                                meta_db.icon_url,
                                meta_json,
                                source_url,
                                original_file_name,
                                dest_str,
                                new_hash,
                                ex.active_file_path,
                                ex.active_sha256,
                                now,
                                iid_db,
                                ex.install_rev,
                            ],
                        )
                        .map_err(map_sqlite_err)?;
                    if changed == 0 {
                        return Err(AppError::storage_conflict(ex.install_rev));
                    }
                } else {
                    tx.execute(
                        "INSERT INTO installed_modules (
                            install_id, source_id, widget_id, title, version, required_version,
                            description, author, site, icon_url, metadata_json, location_kind,
                            source_url, original_file_name, active_file_path, active_sha256,
                            is_disabled, sort_order, install_rev, rev, created_at, modified_at
                         ) VALUES (
                            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                            ?13, ?14, ?15, ?16, 0, 0, 1, 1, ?17, ?17
                         )",
                        rusqlite::params![
                            iid_db,
                            source_id,
                            meta_db.id,
                            meta_db.title,
                            meta_db.version,
                            meta_db.required_version,
                            meta_db.description,
                            meta_db.author,
                            meta_db.site,
                            meta_db.icon_url,
                            meta_json,
                            loc_kind,
                            source_url,
                            original_file_name,
                            dest_str,
                            new_hash,
                            now,
                        ],
                    )
                    .map_err(map_sqlite_err)?;
                }
                Ok(())
            })
            .await;

        if let Err(err) = db_res {
            // DB commit failed: remove newly promoted file if it wasn't previously referenced
            if promoted
                && existing
                    .as_ref()
                    .is_none_or(|ex| ex.active_file_path != dest_path.to_string_lossy())
            {
                let _ = fs::remove_file(&dest_path);
            }
            return Err(err);
        }

        if existing.is_some() {
            self.purge_module_result_cache(&install_id).await;
        }

        self.load_module_row(&install_id).await
    }

    pub async fn set_module_enabled(
        &self,
        install_id: &str,
        enabled: bool,
        expected_rev: Option<i64>,
    ) -> AppResult<InstalledModuleDto> {
        if let Some(rev) = expected_rev {
            check_safe_rev(rev)?;
        }
        let lock = self.install_lock(install_id).await;
        let _guard = lock.lock().await;

        let iid = install_id.to_string();
        let is_disabled = if enabled { 0_i64 } else { 1_i64 };
        let now = now_unix_ms();

        self.inner
            .db
            .write(move |tx| {
                let cur: i64 = tx
                    .query_row(
                        "SELECT rev FROM installed_modules WHERE install_id = ?1",
                        [&iid],
                        |r| r.get(0),
                    )
                    .map_err(map_sqlite_err)?;
                if let Some(exp) = expected_rev {
                    if cur != exp {
                        return Err(AppError::storage_conflict(cur));
                    }
                }
                let next_rev = check_safe_rev(cur + 1)?;
                tx.execute(
                    "UPDATE installed_modules
                     SET is_disabled = ?1, install_rev = install_rev + 1, rev = ?2, modified_at = ?3
                     WHERE install_id = ?4",
                    rusqlite::params![is_disabled, next_rev, now, iid],
                )
                .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await?;

        // Evict live VM, revoke candidates & purge result cache whenever enabled/disabled changes (High 5, B6)
        self.evict_vm(install_id).await;
        self.inner.candidates.revoke_install_candidates(install_id);
        self.purge_module_result_cache(install_id).await;
        let row = self.load_module_row(install_id).await?;
        Ok(row.to_dto())
    }

    /// Uninstall a module: evicts VM, revokes candidates, deletes DB row (cascades `script_storage`
    /// & `module_global_params`), deletes secrets, clears cookies & result caches, and removes files on disk (B2, B6).
    pub async fn uninstall_module(&self, install_id: &str) -> AppResult<()> {
        let lock = self.install_lock(install_id).await;
        let _guard = lock.lock().await;

        self.evict_vm(install_id).await;
        self.inner.candidates.revoke_install_candidates(install_id);
        self.inner.net.clear_install_cookies(install_id);

        // Collect secret refs before deleting DB row
        let iid = install_id.to_string();
        let secret_refs: Vec<String> = self
            .inner
            .db
            .read(move |conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT secret_ref FROM module_global_params WHERE install_id = ?1 AND secret_ref IS NOT NULL",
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
            .await?;

        let iid_del = install_id.to_string();
        self.inner
            .db
            .write(move |tx| {
                tx.execute(
                    "DELETE FROM installed_modules WHERE install_id = ?1",
                    [&iid_del],
                )
                .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await?;

        for target in secret_refs {
            let _ = self.inner.secrets.delete(&target).await;
        }
        self.purge_module_result_cache(install_id).await;
        let mod_dir = self.inner.scripts_dir.join(install_id);
        let _ = fs::remove_dir_all(&mod_dir);
        Ok(())
    }

    pub async fn remove_source(&self, source_id: &str, uninstall_modules: bool) -> AppResult<()> {
        if uninstall_modules {
            let sid = source_id.to_string();
            let ids: Vec<String> = self
                .inner
                .db
                .read(move |conn| {
                    let mut stmt = conn
                        .prepare("SELECT install_id FROM installed_modules WHERE source_id = ?1")
                        .map_err(map_sqlite_err)?;
                    let rows = stmt
                        .query_map([&sid], |r| r.get::<_, String>(0))
                        .map_err(map_sqlite_err)?;
                    let mut out = Vec::new();
                    for r in rows {
                        out.push(r.map_err(map_sqlite_err)?);
                    }
                    Ok(out)
                })
                .await?;
            for iid in ids {
                self.uninstall_module(&iid).await?;
            }
        }
        let sid_del = source_id.to_string();
        self.inner
            .db
            .write(move |tx| {
                tx.execute("DELETE FROM script_sources WHERE id = ?1", [&sid_del])
                    .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await?;
        Ok(())
    }

    // ========================================================================
    // Global Parameters (with SecretStore separation, B6 & B9)
    // ========================================================================

    pub async fn get_module_params(&self, install_id: &str) -> AppResult<Vec<ModuleParamValueDto>> {
        let row = self.load_module_row(install_id).await?;
        let iid = install_id.to_string();
        let stored: HashMap<String, (Option<String>, Option<String>, bool, i64)> = self
            .inner
            .db
            .read(move |conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT name, value_text, secret_ref, is_sensitive, rev
                         FROM module_global_params WHERE install_id = ?1",
                    )
                    .map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map([&iid], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, Option<String>>(1)?,
                            r.get::<_, Option<String>>(2)?,
                            r.get::<_, i64>(3)? != 0,
                            r.get::<_, i64>(4)?,
                        ))
                    })
                    .map_err(map_sqlite_err)?;
                let mut map = HashMap::new();
                for r in rows {
                    let (name, val, sref, sens, rev) = r.map_err(map_sqlite_err)?;
                    map.insert(name, (val, sref, sens, rev));
                }
                Ok(map)
            })
            .await?;

        let mut out = Vec::new();
        for decl in &row.metadata.global_params {
            let sens = decl.is_sensitive();
            if let Some((val, sref, _, rev)) = stored.get(&decl.name) {
                let is_set = if sens {
                    if let Some(ref target) = sref {
                        self.inner.secrets.get(target).await.is_ok()
                    } else {
                        false
                    }
                } else {
                    val.is_some()
                };
                out.push(ModuleParamValueDto {
                    name: decl.name.clone(),
                    title: decl.title.clone(),
                    param_type: decl.param_type.clone(),
                    is_sensitive: sens,
                    is_set,
                    value: if sens { None } else { val.clone() },
                    default_value: if sens { None } else { decl.value.clone() },
                    description: decl.description.clone(),
                    rev: *rev,
                });
            } else {
                out.push(ModuleParamValueDto {
                    name: decl.name.clone(),
                    title: decl.title.clone(),
                    param_type: decl.param_type.clone(),
                    is_sensitive: sens,
                    is_set: false,
                    value: None,
                    default_value: if sens { None } else { decl.value.clone() },
                    description: decl.description.clone(),
                    rev: 0,
                });
            }
        }
        Ok(out)
    }

    pub async fn set_module_params(
        &self,
        install_id: &str,
        items: Vec<ModuleParamWriteItem>,
        expected_module_rev: Option<i64>,
    ) -> AppResult<Vec<ModuleParamValueDto>> {
        if let Some(rev) = expected_module_rev {
            check_safe_rev(rev)?;
        }
        let lock = self.install_lock(install_id).await;
        let _guard = lock.lock().await;

        let row = self.load_module_row(install_id).await?;
        if let Some(exp) = expected_module_rev {
            if row.rev != exp {
                return Err(AppError::storage_conflict(row.rev));
            }
        }

        // Load existing secret refs so we can clean up replaced secrets after commit.
        let iid_r = install_id.to_string();
        let existing_secrets: HashMap<String, String> = self
            .inner
            .db
            .read(move |conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT name, secret_ref FROM module_global_params
                         WHERE install_id = ?1 AND secret_ref IS NOT NULL",
                    )
                    .map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map([&iid_r], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                    })
                    .map_err(map_sqlite_err)?;
                let mut map = HashMap::new();
                for r in rows {
                    let (k, v) = r.map_err(map_sqlite_err)?;
                    map.insert(k, v);
                }
                Ok(map)
            })
            .await?;

        let decl_by_name: HashMap<&str, bool> = row
            .metadata
            .global_params
            .iter()
            .map(|p| (p.name.as_str(), p.is_sensitive()))
            .collect();

        enum PendingWrite {
            SetPlain { name: String, value: String },
            SetSecret { name: String, secret_ref: String },
            Clear { name: String },
        }

        let mut writes = Vec::new();
        let mut new_secret_refs = Vec::new();
        let mut secrets_to_delete_after_commit = Vec::new();

        for item in items {
            let is_sensitive = decl_by_name
                .get(item.name.as_str())
                .copied()
                .unwrap_or_else(|| is_sensitive_param_name(&item.name));
            match item.action.as_str() {
                "keep" => {}
                "clear" => {
                    if let Some(old_ref) = existing_secrets.get(&item.name) {
                        secrets_to_delete_after_commit.push(old_ref.clone());
                    }
                    writes.push(PendingWrite::Clear { name: item.name });
                }
                "set" => {
                    let val = item.value.unwrap_or_default();
                    if is_sensitive {
                        let opaque = Uuid::new_v4().simple().to_string();
                        let comment = format!("RexScript · {} · {}", row.title, item.name);
                        let target = self
                            .inner
                            .secrets
                            .put(
                                SecretKind::RexScriptParam,
                                &opaque,
                                Zeroizing::new(val),
                                &comment,
                            )
                            .await
                            .map_err(AppError::from)?;
                        new_secret_refs.push(target.clone());
                        if let Some(old_ref) = existing_secrets.get(&item.name) {
                            secrets_to_delete_after_commit.push(old_ref.clone());
                        }
                        writes.push(PendingWrite::SetSecret {
                            name: item.name,
                            secret_ref: target,
                        });
                    } else {
                        writes.push(PendingWrite::SetPlain {
                            name: item.name,
                            value: val,
                        });
                    }
                }
                other => {
                    for sref in new_secret_refs {
                        let _ = self.inner.secrets.delete(&sref).await;
                    }
                    return Err(AppError::invalid_arg(format!(
                        "Invalid param action '{other}'"
                    )));
                }
            }
        }

        let iid_w = install_id.to_string();
        let now = now_unix_ms();
        let expected_rev = expected_module_rev;

        let commit_res = self
            .inner
            .db
            .write(move |tx| {
                let cur_rev: i64 = tx
                    .query_row(
                        "SELECT rev FROM installed_modules WHERE install_id = ?1",
                        [&iid_w],
                        |r| r.get(0),
                    )
                    .map_err(map_sqlite_err)?;
                if let Some(exp) = expected_rev {
                    if cur_rev != exp {
                        return Err(AppError::storage_conflict(cur_rev));
                    }
                }
                for w in writes {
                    match w {
                        PendingWrite::Clear { name } => {
                            tx.execute(
                                "DELETE FROM module_global_params WHERE install_id = ?1 AND name = ?2",
                                rusqlite::params![iid_w, name],
                            )
                            .map_err(map_sqlite_err)?;
                        }
                        PendingWrite::SetPlain { name, value } => {
                            tx.execute(
                                "INSERT INTO module_global_params (install_id, name, value_text, secret_ref, is_sensitive, rev, modified_at)
                                 VALUES (?1, ?2, ?3, NULL, 0, 1, ?4)
                                 ON CONFLICT(install_id, name) DO UPDATE SET
                                   value_text = excluded.value_text,
                                   secret_ref = NULL,
                                   is_sensitive = 0,
                                   rev = rev + 1,
                                   modified_at = excluded.modified_at",
                                rusqlite::params![iid_w, name, value, now],
                            )
                            .map_err(map_sqlite_err)?;
                        }
                        PendingWrite::SetSecret { name, secret_ref } => {
                            tx.execute(
                                "INSERT INTO module_global_params (install_id, name, value_text, secret_ref, is_sensitive, rev, modified_at)
                                 VALUES (?1, ?2, NULL, ?3, 1, 1, ?4)
                                 ON CONFLICT(install_id, name) DO UPDATE SET
                                   value_text = NULL,
                                   secret_ref = excluded.secret_ref,
                                   is_sensitive = 1,
                                   rev = rev + 1,
                                   modified_at = excluded.modified_at",
                                rusqlite::params![iid_w, name, secret_ref, now],
                            )
                            .map_err(map_sqlite_err)?;
                        }
                    }
                }
                let next_rev = check_safe_rev(cur_rev + 1)?;
                tx.execute(
                    "UPDATE installed_modules
                     SET install_rev = install_rev + 1, rev = ?1, modified_at = ?2
                     WHERE install_id = ?3",
                    rusqlite::params![next_rev, now, iid_w],
                )
                .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await;

        match commit_res {
            Ok(()) => {
                for old in secrets_to_delete_after_commit {
                    let _ = self.inner.secrets.delete(&old).await;
                }
                self.evict_vm(install_id).await;
                self.inner.candidates.revoke_install_candidates(install_id);
                self.inner.net.clear_install_cookies(install_id);
                self.purge_module_result_cache(install_id).await;
                self.get_module_params(install_id).await
            }
            Err(err) => {
                for orphan in new_secret_refs {
                    let _ = self.inner.secrets.delete(&orphan).await;
                }
                Err(err)
            }
        }
    }

    async fn resolve_stored_globals(
        &self,
        install_id: &str,
    ) -> AppResult<(HashMap<String, String>, bool)> {
        let iid = install_id.to_string();
        let rows: Vec<(String, Option<String>, Option<String>, bool)> = self
            .inner
            .db
            .read(move |conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT name, value_text, secret_ref, is_sensitive
                         FROM module_global_params WHERE install_id = ?1",
                    )
                    .map_err(map_sqlite_err)?;
                let iter = stmt
                    .query_map([&iid], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, Option<String>>(1)?,
                            r.get::<_, Option<String>>(2)?,
                            r.get::<_, i64>(3)? != 0,
                        ))
                    })
                    .map_err(map_sqlite_err)?;
                let mut out = Vec::new();
                for r in iter {
                    out.push(r.map_err(map_sqlite_err)?);
                }
                Ok(out)
            })
            .await?;

        let mut map = HashMap::new();
        let mut has_sensitive = false;
        for (name, val, sref, sens) in rows {
            if let Some(target) = sref {
                if let Ok(secret) = self.inner.secrets.get(&target).await {
                    map.insert(name, (*secret).clone());
                    has_sensitive = true;
                }
            } else if let Some(v) = val {
                if sens {
                    has_sensitive = true;
                }
                map.insert(name, v);
            }
        }
        Ok((map, has_sensitive))
    }

    // ========================================================================
    // Cache Lifecycle & Clearing (B6)
    // ========================================================================

    /// Clear module result caches (and optionally `Widget.sharedCache`), NEVER touching `Widget.storage` (B2, B6).
    pub async fn clear_caches(&self, include_shared_cache: bool) -> AppResult<()> {
        self.bump_cache_epoch(CACHE_SCOPE_RESULTS).await?;
        let _ = self
            .inner
            .db
            .cache_write(|tx| {
                tx.execute("DELETE FROM script_results", [])
                    .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await;

        if include_shared_cache {
            self.clear_shared_cache_only().await?;
        }
        Ok(())
    }

    pub async fn clear_shared_cache_only(&self) -> AppResult<u64> {
        self.inner.db.write(|tx| {
            let bytes: i64 = tx.query_row(
                "SELECT COALESCE(SUM(length(CAST(value_json AS BLOB))), 0) FROM script_shared_cache",
                [],
                |row| row.get(0),
            ).map_err(map_sqlite_err)?;
            tx.execute("DELETE FROM script_shared_cache", []).map_err(map_sqlite_err)?;
            Ok(bytes.max(0) as u64)
        }).await
    }

    async fn get_cache_epoch(&self, scope: &str) -> i64 {
        let sc = scope.to_string();
        self.inner
            .db
            .read(move |conn| {
                let res: Option<i64> = conn
                    .query_row(
                        "SELECT epoch FROM script_cache_epochs WHERE scope = ?1",
                        [&sc],
                        |r| r.get(0),
                    )
                    .ok();
                Ok(res.unwrap_or(1))
            })
            .await
            .unwrap_or(1)
    }

    async fn bump_cache_epoch(&self, scope: &str) -> AppResult<i64> {
        let sc = scope.to_string();
        let now = now_unix_ms();
        self.inner
            .db
            .write(move |tx| {
                tx.execute(
                    "INSERT INTO script_cache_epochs (scope, epoch, updated_at)
                     VALUES (?1, 2, ?2)
                     ON CONFLICT(scope) DO UPDATE SET epoch = epoch + 1, updated_at = excluded.updated_at",
                    rusqlite::params![sc, now],
                )
                .map_err(map_sqlite_err)?;
                let epoch: i64 = tx
                    .query_row(
                        "SELECT epoch FROM script_cache_epochs WHERE scope = ?1",
                        [&sc],
                        |r| r.get(0),
                    )
                    .map_err(map_sqlite_err)?;
                Ok(epoch)
            })
            .await
    }

    async fn purge_module_result_cache(&self, install_id: &str) {
        let iid = install_id.to_string();
        let _ = self
            .inner
            .db
            .cache_write(move |tx| {
                tx.execute("DELETE FROM script_results WHERE install_id = ?1", [&iid])
                    .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await;
    }

    async fn read_result_cache(
        &self,
        cache_key: &str,
        install_id: &str,
        install_rev: i64,
        expected_epoch: i64,
    ) -> AppResult<Option<String>> {
        // M5: Never serve disk cache when this install's Cookie Jar has accumulated cookie state.
        if self.inner.net.cookie_jars().jar_rev(install_id) > 0 {
            return Ok(None);
        }
        let key = cache_key.to_string();
        let now = now_unix_ms();
        let hit = self
            .inner
            .db
            .cache_read(move |conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT payload_json FROM script_results
                         WHERE cache_key = ?1 AND cache_epoch = ?2 AND expires_at > ?3",
                    )
                    .map_err(map_sqlite_err)?;
                let mut rows = stmt
                    .query(rusqlite::params![key, expected_epoch, now])
                    .map_err(map_sqlite_err)?;
                if let Some(r) = rows.next().map_err(map_sqlite_err)? {
                    Ok(Some(r.get::<_, String>(0).map_err(map_sqlite_err)?))
                } else {
                    Ok(None)
                }
            })
            .await
            .ok()
            .flatten();

        if let Some(payload) = hit {
            // H5: Verify `(is_disabled, install_rev, cache_epoch)` atomically in ONE SQLite read!
            let iid = install_id.to_string();
            let scope = CACHE_SCOPE_RESULTS.to_string();
            let state: Option<(bool, i64, i64)> = self
                .inner
                .db
                .read(move |conn| {
                    let res = conn.query_row(
                        "SELECT m.is_disabled, m.install_rev,
                                COALESCE((SELECT epoch FROM script_cache_epochs WHERE scope = ?1), 1)
                         FROM installed_modules m WHERE m.install_id = ?2",
                        rusqlite::params![scope, iid],
                        |r| Ok((r.get::<_, i64>(0)? != 0, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)),
                    );
                    match res {
                        Ok(v) => Ok(Some(v)),
                        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                        Err(e) => Err(map_sqlite_err(e)),
                    }
                })
                .await?;
            match state {
                None | Some((true, _, _)) => {
                    return Err(AppError::non_retryable(
                        "rexscript.module.disabled",
                        "Module has been disabled or uninstalled",
                    ));
                }
                Some((false, cur_rev, _)) if cur_rev != install_rev => {
                    return Err(AppError::non_retryable(
                        "rexscript.module.staleRevision",
                        "Module was updated or reconfigured",
                    ));
                }
                Some((false, _, cur_epoch)) if cur_epoch != expected_epoch => {
                    return Ok(None);
                }
                Some((false, _, _)) => {}
            }
            if self.inner.net.cookie_jars().jar_rev(install_id) > 0 {
                return Ok(None);
            }
            return Ok(Some(payload));
        }
        Ok(None)
    }

    #[allow(clippy::too_many_arguments)]
    async fn write_result_cache(
        &self,
        cache_key: String,
        kind: &str,
        install_id: &str,
        install_rev: i64,
        cache_epoch: i64,
        payload_json: String,
        ttl_secs: f64,
    ) {
        if !ttl_secs.is_finite() || ttl_secs <= 0.0 {
            return;
        }
        // Check that cache epoch has not moved AND module is still enabled at the same install_rev (High 5)
        if self.get_cache_epoch(CACHE_SCOPE_RESULTS).await != cache_epoch {
            return;
        }
        if self
            .verify_module_rev_active(install_id, install_rev)
            .await
            .is_err()
        {
            return;
        }
        let now = now_unix_ms();
        let expires_at = now.saturating_add((ttl_secs * 1000.0) as i64);
        let k = kind.to_string();
        let iid = install_id.to_string();
        let _ = self
            .inner
            .db
            .cache_write(move |tx| {
                tx.execute(
                    "INSERT INTO script_results (
                        cache_key, kind, install_id, install_rev, cache_epoch, payload_json, stored_at, expires_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT(cache_key) DO UPDATE SET
                        install_rev = excluded.install_rev,
                        cache_epoch = excluded.cache_epoch,
                        payload_json = excluded.payload_json,
                        stored_at = excluded.stored_at,
                        expires_at = excluded.expires_at",
                    rusqlite::params![cache_key, k, iid, install_rev, cache_epoch, payload_json, now, expires_at],
                )
                .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await;
    }

    // ========================================================================
    // Active VM Pool & Typed Entry Invocations (B1, B8)
    // ========================================================================

    async fn get_or_spawn_vm(&self, row: &InstalledModuleRow) -> AppResult<Arc<ScriptVmHandle>> {
        self.ensure_not_shutting_down()?;
        if row.is_disabled {
            return Err(AppError::non_retryable(
                "rexscript.module.disabled",
                format!("Module '{}' is currently disabled", row.title),
            ));
        }

        let mut map = self.inner.vms.lock().await;
        if let Some(existing) = map.get(&row.install_id) {
            if existing.install_rev == row.install_rev && existing.is_healthy() {
                return Ok(existing.clone());
            }
            if let Some(old) = map.remove(&row.install_id) {
                tokio::task::spawn_blocking(move || {
                    old.shutdown_and_join(Duration::from_millis(300))
                });
            }
        }

        // LRU eviction if pool is at capacity
        if map.len() >= MAX_ACTIVE_VMS {
            if let Some(lru_key) = map
                .iter()
                .min_by_key(|(_, vm)| vm.last_used_at())
                .map(|(k, _)| k.clone())
            {
                if let Some(evicted) = map.remove(&lru_key) {
                    tokio::task::spawn_blocking(move || {
                        evicted.shutdown_and_join(Duration::from_millis(300));
                    });
                }
            }
        }

        let bytes = fs::read(&row.active_file_path).map_err(|e| {
            AppError::non_retryable(
                "rexscript.install.io",
                format!("Failed reading active script file: {e}"),
            )
        })?;
        if bytes.len() > MAX_SCRIPT_SOURCE_BYTES || sha256_hex(&bytes) != row.active_sha256 {
            return Err(AppError::non_retryable(
                "rexscript.install.integrityFailed",
                format!(
                    "Script integrity check failed for '{}' (SHA-256 mismatch or size violation)",
                    row.title
                ),
            ));
        }
        let source = String::from_utf8(bytes).map_err(|_| {
            AppError::non_retryable(
                "rexscript.install.integrityFailed",
                format!("Active script file for '{}' is not valid UTF-8", row.title),
            )
        })?;
        let kv = KvBackend::Sqlite {
            db: self.inner.db.clone(),
            install_id: row.install_id.clone(),
            install_rev: row.install_rev,
            timeout: self.inner.budgets.sync_kv_timeout,
        };
        let vm = Arc::new(ScriptVmHandle::spawn(
            row.install_id.clone(),
            row.install_rev,
            source,
            row.metadata.i18n.clone(),
            kv,
            self.inner.net.clone(),
            tokio::runtime::Handle::current(),
            self.inner.budgets.clone(),
        )?);
        map.insert(row.install_id.clone(), vm.clone());
        Ok(vm)
    }

    async fn evict_vm(&self, install_id: &str) {
        let removed = {
            let mut map = self.inner.vms.lock().await;
            map.remove(install_id)
        };
        if let Some(vm) = removed {
            let _ = tokio::task::spawn_blocking(move || {
                vm.shutdown_and_join(Duration::from_millis(400));
            })
            .await;
        }
    }

    async fn build_host_env(&self, locale: Option<&str>) -> HashMap<String, String> {
        let lang = if let Some(l) = locale.filter(|s| !s.trim().is_empty()) {
            l.to_string()
        } else {
            self.inner
                .db
                .get_setting_raw("appearance.language")
                .await
                .ok()
                .flatten()
                .and_then(|r| r.value.as_str().map(ToString::to_string))
                .unwrap_or_else(|| "zh-CN".to_string())
        };
        let mut env = HashMap::new();
        env.insert("language".to_string(), lang);
        env.insert("timezone".to_string(), "Asia/Shanghai".to_string());
        env.insert("userId".to_string(), self.inner.app_user_id.clone());
        env
    }

    /// Invoke a normal list/board module entry (`modules[].id`) returning sanitized `MediaItem[]`.
    pub async fn invoke_list(
        &self,
        install_id: &str,
        module_id: &str,
        params: HashMap<String, String>,
        locale: Option<String>,
        cancel: CancellationToken,
    ) -> AppResult<Vec<MediaItem>> {
        let row = self.load_module_row(install_id).await?;
        ensure_module_enabled(&row)?;
        let decl = row
            .metadata
            .modules
            .iter()
            .find(|m| m.id == module_id)
            .ok_or_else(|| {
                AppError::non_retryable(
                    "rexscript.install.entryMissing",
                    format!("Module entry '{module_id}' not found in '{}'", row.title),
                )
            })?
            .clone();

        let (stored_globals, stored_sensitive) = self.resolve_stored_globals(install_id).await?;
        let any_sensitive = has_any_sensitive_input(
            &row.metadata.global_params,
            &decl.params,
            stored_sensitive,
            &params,
        );
        let host_env = self.build_host_env(locale.as_deref()).await;
        let lang = host_env
            .get("language")
            .cloned()
            .unwrap_or_else(|| "zh-CN".to_string());
        let assembled = assemble_params(
            &row.metadata.global_params,
            &decl.params,
            &stored_globals,
            &params,
            &host_env,
        );

        let ttl = decl.cache_duration.unwrap_or(0.0);
        let epoch = self.get_cache_epoch(CACHE_SCOPE_RESULTS).await;
        let jar_rev = self.inner.net.cookie_jars().jar_rev(&row.install_id);
        let cache_key = if ttl > 0.0 && !any_sensitive && jar_rev == 0 {
            Some(compute_result_cache_key(
                "list",
                &row,
                &decl.function_name,
                &assembled,
                &lang,
                epoch,
                jar_rev,
            ))
        } else {
            None
        };

        if let Some(ref ck) = cache_key {
            if let Some(hit) = self
                .read_result_cache(ck, &row.install_id, row.install_rev, epoch)
                .await?
            {
                if let Ok(items) = serde_json::from_str::<Vec<MediaItem>>(&hit) {
                    return Ok(items);
                }
            }
        }

        let vm = self.get_or_spawn_vm(&row).await?;
        let outcome = vm
            .invoke(
                decl.function_name.clone(),
                InvokeArg::Params(assembled),
                lang,
                cancel,
            )
            .await?;
        let raw_items = decode_media_list(outcome.raw, &decl.function_name)?;
        let has_creds = raw_items
            .iter()
            .any(MediaItem::contains_credentials_or_signed_urls);
        let items: Vec<MediaItem> = raw_items
            .into_iter()
            .map(|it| it.sanitized_for_ipc())
            .collect();

        if let Some(ck) = cache_key {
            if !outcome.used_mutable_state && !has_creds {
                if let Ok(json) = serde_json::to_string(&items) {
                    self.write_result_cache(
                        ck,
                        "list",
                        &row.install_id,
                        row.install_rev,
                        epoch,
                        json,
                        ttl,
                    )
                    .await;
                }
            }
        }

        Ok(items)
    }

    /// Invoke module search entry (preferring top-level `WidgetMetadata.search`, falling back to `modules[].type == "search"`).
    pub async fn invoke_search(
        &self,
        install_id: &str,
        keyword: &str,
        extra_params: HashMap<String, String>,
        locale: Option<String>,
        cancel: CancellationToken,
    ) -> AppResult<Vec<MediaItem>> {
        let row = self.load_module_row(install_id).await?;
        ensure_module_enabled(&row)?;
        let decl: ModuleDecl = row
            .metadata
            .search
            .clone()
            .or_else(|| {
                row.metadata
                    .modules
                    .iter()
                    .find(|m| m.module_type.as_deref() == Some("search"))
                    .cloned()
            })
            .ok_or_else(|| {
                AppError::non_retryable(
                    "rexscript.install.entryMissing",
                    format!("Module '{}' does not declare a search entry", row.title),
                )
            })?;

        let (stored_globals, stored_sensitive) = self.resolve_stored_globals(install_id).await?;
        let any_sensitive = has_any_sensitive_input(
            &row.metadata.global_params,
            &decl.params,
            stored_sensitive,
            &extra_params,
        );
        let mut host_env = self.build_host_env(locale.as_deref()).await;
        let lang = host_env
            .get("language")
            .cloned()
            .unwrap_or_else(|| "zh-CN".to_string());
        host_env.insert("keyword".to_string(), keyword.to_string());
        host_env.insert("query".to_string(), keyword.to_string());
        let assembled = assemble_params(
            &row.metadata.global_params,
            &decl.params,
            &stored_globals,
            &extra_params,
            &host_env,
        );

        let ttl = decl.cache_duration.unwrap_or(0.0);
        let epoch = self.get_cache_epoch(CACHE_SCOPE_RESULTS).await;
        let jar_rev = self.inner.net.cookie_jars().jar_rev(&row.install_id);
        let cache_key = if ttl > 0.0 && !any_sensitive && jar_rev == 0 {
            Some(compute_result_cache_key(
                "search",
                &row,
                &decl.function_name,
                &assembled,
                &lang,
                epoch,
                jar_rev,
            ))
        } else {
            None
        };

        if let Some(ref ck) = cache_key {
            if let Some(hit) = self
                .read_result_cache(ck, &row.install_id, row.install_rev, epoch)
                .await?
            {
                if let Ok(items) = serde_json::from_str::<Vec<MediaItem>>(&hit) {
                    return Ok(items);
                }
            }
        }

        let vm = self.get_or_spawn_vm(&row).await?;
        let outcome = vm
            .invoke(
                decl.function_name.clone(),
                InvokeArg::Params(assembled),
                lang,
                cancel,
            )
            .await?;
        let raw_items = decode_media_list(outcome.raw, &decl.function_name)?;
        let has_creds = raw_items
            .iter()
            .any(MediaItem::contains_credentials_or_signed_urls);
        let items: Vec<MediaItem> = raw_items
            .into_iter()
            .map(|it| it.sanitized_for_ipc())
            .collect();

        if let Some(ck) = cache_key {
            if !outcome.used_mutable_state && !has_creds {
                if let Ok(json) = serde_json::to_string(&items) {
                    self.write_result_cache(
                        ck,
                        "search",
                        &row.install_id,
                        row.install_rev,
                        epoch,
                        json,
                        ttl,
                    )
                    .await;
                }
            }
        }

        Ok(items)
    }

    /// Invoke global `loadDetail` supporting both `Link(String)` and `Parameters(Map)` ABIs (B8).
    pub async fn invoke_detail(
        &self,
        install_id: &str,
        args: DetailArgs,
        locale: Option<String>,
        cancel: CancellationToken,
    ) -> AppResult<MediaItem> {
        let row = self.load_module_row(install_id).await?;
        ensure_module_enabled(&row)?;
        if !row.metadata.has_load_detail {
            return Err(AppError::non_retryable(
                "rexscript.install.entryMissing",
                format!("Module '{}' does not export global loadDetail", row.title),
            ));
        }
        let (stored_globals, stored_sensitive) = self.resolve_stored_globals(install_id).await?;
        let host_env = self.build_host_env(locale.as_deref()).await;
        let lang = host_env
            .get("language")
            .cloned()
            .unwrap_or_else(|| "zh-CN".to_string());

        let (vm_arg, cache_params, any_sensitive) = match args {
            DetailArgs::Link { link } => {
                let mut m = HashMap::new();
                m.insert("__abi".to_string(), "link".to_string());
                m.insert("link".to_string(), link.clone());
                let sens = stored_sensitive
                    || has_signed_or_credential_url(&link)
                    || has_any_sensitive_input(
                        &row.metadata.global_params,
                        &[],
                        false,
                        &HashMap::new(),
                    );
                (InvokeArg::Link(link), m, sens)
            }
            DetailArgs::Parameters { params } => {
                let overrides: HashMap<String, String> = params.into_iter().collect();
                let sens = has_any_sensitive_input(
                    &row.metadata.global_params,
                    &[],
                    stored_sensitive,
                    &overrides,
                );
                let assembled = assemble_params(
                    &row.metadata.global_params,
                    &[],
                    &stored_globals,
                    &overrides,
                    &host_env,
                );
                let mut cm = assembled.clone();
                cm.insert("__abi".to_string(), "params".to_string());
                (InvokeArg::Params(assembled), cm, sens)
            }
        };

        let ttl = row.metadata.detail_cache_duration.unwrap_or(0.0);
        let epoch = self.get_cache_epoch(CACHE_SCOPE_RESULTS).await;
        let jar_rev = self.inner.net.cookie_jars().jar_rev(&row.install_id);
        let cache_key = if ttl > 0.0 && !any_sensitive && jar_rev == 0 {
            Some(compute_result_cache_key(
                "detail",
                &row,
                "loadDetail",
                &cache_params,
                &lang,
                epoch,
                jar_rev,
            ))
        } else {
            None
        };

        if let Some(ref ck) = cache_key {
            if let Some(hit) = self
                .read_result_cache(ck, &row.install_id, row.install_rev, epoch)
                .await?
            {
                if let Ok(item) = serde_json::from_str::<MediaItem>(&hit) {
                    return Ok(item);
                }
            }
        }

        let vm = self.get_or_spawn_vm(&row).await?;
        let outcome = vm
            .invoke("loadDetail".to_string(), vm_arg, lang, cancel)
            .await?;
        let raw_item = decode_media_detail(outcome.raw, "loadDetail")?;
        let has_creds = raw_item.contains_credentials_or_signed_urls();
        let item = raw_item.sanitized_for_ipc();

        if let Some(ck) = cache_key {
            if !outcome.used_mutable_state && !has_creds {
                if let Ok(json) = serde_json::to_string(&item) {
                    self.write_result_cache(
                        ck,
                        "detail",
                        &row.install_id,
                        row.install_rev,
                        epoch,
                        json,
                        ttl,
                    )
                    .await;
                }
            }
        }

        Ok(item)
    }

    /// Invoke stream resolver (`type == "stream"` / `id == "loadResource"` / `functionName == "loadResource"`).
    /// Returns normalized stream sources (for backend/tests) and registers short-lived opaque candidates.
    pub async fn invoke_stream(
        &self,
        install_id: &str,
        params: HashMap<String, String>,
        locale: Option<String>,
        cancel: CancellationToken,
    ) -> AppResult<(Vec<NormalizedStreamSource>, Vec<StreamCandidateView>)> {
        let row = self.load_module_row(install_id).await?;
        ensure_module_enabled(&row)?;
        let decl = row
            .metadata
            .modules
            .iter()
            .find(|m| {
                m.module_type.as_deref() == Some("stream")
                    || m.id == "loadResource"
                    || m.function_name == "loadResource"
            })
            .cloned()
            .ok_or_else(|| {
                AppError::non_retryable(
                    "rexscript.install.entryMissing",
                    format!("Module '{}' does not declare a stream entry", row.title),
                )
            })?;

        let (stored_globals, stored_sensitive) = self.resolve_stored_globals(install_id).await?;
        let any_sensitive = has_any_sensitive_input(
            &row.metadata.global_params,
            &decl.params,
            stored_sensitive,
            &params,
        );
        let host_env = self.build_host_env(locale.as_deref()).await;
        let lang = host_env
            .get("language")
            .cloned()
            .unwrap_or_else(|| "zh-CN".to_string());
        let assembled = assemble_params(
            &row.metadata.global_params,
            &decl.params,
            &stored_globals,
            &params,
            &host_env,
        );

        // M5: Short TTL cache (capped <= 120s) for clean, non-credentialed stream resolutions only.
        let ttl = decl.cache_duration.unwrap_or(60.0).min(120.0);
        let epoch = self.get_cache_epoch(CACHE_SCOPE_RESULTS).await;
        let jar_rev = self.inner.net.cookie_jars().jar_rev(&row.install_id);
        let cache_key = if ttl > 0.0 && !any_sensitive && jar_rev == 0 {
            Some(compute_result_cache_key(
                "stream",
                &row,
                &decl.function_name,
                &assembled,
                &lang,
                epoch,
                jar_rev,
            ))
        } else {
            None
        };

        if let Some(ref ck) = cache_key {
            if let Some(hit) = self
                .read_result_cache(ck, &row.install_id, row.install_rev, epoch)
                .await?
            {
                if let Ok(sources) = serde_json::from_str::<Vec<NormalizedStreamSource>>(&hit) {
                    let views = self.inner.candidates.register_streams(
                        install_id,
                        row.install_rev,
                        sources.clone(),
                    );
                    return Ok((sources, views));
                }
            }
        }

        let vm = self.get_or_spawn_vm(&row).await?;
        let outcome = vm
            .invoke(
                decl.function_name.clone(),
                InvokeArg::Params(assembled),
                lang,
                cancel,
            )
            .await?;
        let sources = decode_stream_result(outcome.raw, &decl.function_name)?;
        self.verify_module_rev_active(&row.install_id, row.install_rev)
            .await?;

        let has_creds = sources.iter().any(|s| {
            !s.headers.is_empty()
                || has_signed_or_credential_url(&s.url)
                || s.subtitles
                    .iter()
                    .any(|sub| !sub.headers.is_empty() || has_signed_or_credential_url(&sub.url))
        });
        if let Some(ck) = cache_key {
            if !sources.is_empty() && !outcome.used_mutable_state && !has_creds {
                if let Ok(json) = serde_json::to_string(&sources) {
                    self.write_result_cache(
                        ck,
                        "stream",
                        &row.install_id,
                        row.install_rev,
                        epoch,
                        json,
                        ttl,
                    )
                    .await;
                }
            }
        }

        let views =
            self.inner
                .candidates
                .register_streams(install_id, row.install_rev, sources.clone());
        Ok((sources, views))
    }

    /// Invoke subtitle entry (`loadSubtitle`) and register generation-scoped opaque candidates.
    pub async fn invoke_subtitles(
        &self,
        install_id: &str,
        expected_generation: u64,
        params: HashMap<String, String>,
        locale: Option<String>,
        cancel: CancellationToken,
    ) -> AppResult<(Vec<NormalizedSubtitleCandidate>, Vec<SubtitleCandidateView>)> {
        let row = self.load_module_row(install_id).await?;
        ensure_module_enabled(&row)?;
        let decl = row
            .metadata
            .modules
            .iter()
            .find(|m| {
                m.module_type.as_deref() == Some("subtitle")
                    || m.id == "loadSubtitle"
                    || m.function_name == "loadSubtitle"
            })
            .cloned()
            .ok_or_else(|| {
                AppError::non_retryable(
                    "rexscript.install.entryMissing",
                    format!("Module '{}' does not declare a subtitle entry", row.title),
                )
            })?;

        let (stored_globals, _) = self.resolve_stored_globals(install_id).await?;
        let host_env = self.build_host_env(locale.as_deref()).await;
        let lang = host_env
            .get("language")
            .cloned()
            .unwrap_or_else(|| "zh-CN".to_string());
        let assembled = assemble_params(
            &row.metadata.global_params,
            &decl.params,
            &stored_globals,
            &params,
            &host_env,
        );

        let vm = self.get_or_spawn_vm(&row).await?;
        let outcome = vm
            .invoke(
                decl.function_name.clone(),
                InvokeArg::Params(assembled),
                lang,
                cancel,
            )
            .await?;
        let candidates = decode_subtitle_result(outcome.raw, &decl.function_name)?;
        let views = self.inner.candidates.register_subtitles(
            install_id,
            row.install_rev,
            expected_generation,
            candidates.clone(),
        );
        Ok((candidates, views))
    }

    /// Invoke `resolveSubtitleArchive(params)` where `files` is strictly passed as a JSON string (B8).
    pub async fn invoke_resolve_subtitle_archive(
        &self,
        install_id: &str,
        mut context_params: HashMap<String, String>,
        archive_name: &str,
        files: &[ArchiveFileEntry],
        locale: Option<String>,
        cancel: CancellationToken,
    ) -> AppResult<String> {
        let row = self.load_module_row(install_id).await?;
        ensure_module_enabled(&row)?;
        if !row.metadata.has_resolve_subtitle_archive {
            return Err(AppError::non_retryable(
                "rexscript.install.entryMissing",
                format!(
                    "Module '{}' does not export resolveSubtitleArchive",
                    row.title
                ),
            ));
        }

        let files_json =
            serde_json::to_string(files).map_err(|e| AppError::internal(e.to_string()))?;
        context_params.insert("archiveName".to_string(), archive_name.to_string());
        context_params.insert("files".to_string(), files_json);

        let (stored_globals, _) = self.resolve_stored_globals(install_id).await?;
        let host_env = self.build_host_env(locale.as_deref()).await;
        let lang = host_env
            .get("language")
            .cloned()
            .unwrap_or_else(|| "zh-CN".to_string());
        let assembled = assemble_params(
            &row.metadata.global_params,
            &[],
            &stored_globals,
            &context_params,
            &host_env,
        );

        let vm = self.get_or_spawn_vm(&row).await?;
        let outcome = vm
            .invoke(
                "resolveSubtitleArchive".to_string(),
                InvokeArg::Params(assembled),
                lang,
                cancel,
            )
            .await?;
        let selection = decode_archive_selection(outcome.raw, "resolveSubtitleArchive")?;
        Ok(selection.file_name)
    }

    /// Download, safely unpack (calling `resolveSubtitleArchive` if ZIP), and materialize a subtitle candidate.
    pub async fn materialize_subtitle_candidate(
        &self,
        candidate_id: &str,
        expected_generation: u64,
        context_params: HashMap<String, String>,
        cancel: CancellationToken,
    ) -> AppResult<MaterializedSubtitle> {
        let stored = self
            .inner
            .candidates
            .get_subtitle(candidate_id, expected_generation)?;
        self.verify_module_rev_active(&stored.install_id, stored.install_rev)
            .await?;
        let row = self.load_module_row(&stored.install_id).await?;
        ensure_module_enabled(&row)?;
        let hub = self.clone();
        let iid = stored.install_id.clone();
        let has_resolver = row.metadata.has_resolve_subtitle_archive;
        let archive_hints = stored.candidate.archive_paths.clone();
        let sub_cancel = cancel.clone();

        download_and_materialize_subtitle(
            &self.inner.net,
            &self.inner.subtitles_dir,
            &stored.candidate,
            cancel,
            move |archive_name, entries| async move {
                if has_resolver {
                    hub.invoke_resolve_subtitle_archive(
                        &iid,
                        context_params,
                        &archive_name,
                        &entries,
                        None,
                        sub_cancel,
                    )
                    .await
                } else if let Some(hint) = archive_hints.first() {
                    Ok(hint.clone())
                } else {
                    // Pick first subtitle-extension entry, otherwise first entry
                    entries
                        .iter()
                        .find(|e| {
                            matches!(
                                e.file_extension.as_str(),
                                "ass" | "ssa" | "srt" | "vtt" | "sub" | "sup"
                            )
                        })
                        .or_else(|| entries.first())
                        .map(|e| e.path.clone())
                        .ok_or_else(|| {
                            AppError::non_retryable(
                                "rexscript.subtitle.invalidArchiveSelection",
                                "No subtitle entry found in archive",
                            )
                        })
                }
            },
        )
        .await
    }

    /// Danmu Stage 1: `searchDanmu` -> `{ animes: [...] }` (preserving raw composite IDs).
    pub async fn invoke_danmu_search(
        &self,
        install_id: &str,
        params: HashMap<String, String>,
        locale: Option<String>,
        cancel: CancellationToken,
    ) -> AppResult<DanmuSearchResult> {
        let row = self.load_module_row(install_id).await?;
        ensure_module_enabled(&row)?;
        let decl = find_danmu_decl(&row.metadata, "searchDanmu")?;
        let (stored_globals, stored_sensitive) = self.resolve_stored_globals(install_id).await?;
        let any_sensitive = has_any_sensitive_input(
            &row.metadata.global_params,
            &decl.params,
            stored_sensitive,
            &params,
        );
        let host_env = self.build_host_env(locale.as_deref()).await;
        let lang = host_env
            .get("language")
            .cloned()
            .unwrap_or_else(|| "zh-CN".to_string());
        let assembled = assemble_params(
            &row.metadata.global_params,
            &decl.params,
            &stored_globals,
            &params,
            &host_env,
        );

        let ttl = decl.cache_duration.unwrap_or(300.0);
        let epoch = self.get_cache_epoch(CACHE_SCOPE_RESULTS).await;
        let jar_rev = self.inner.net.cookie_jars().jar_rev(&row.install_id);
        let cache_key = if ttl > 0.0 && !any_sensitive && jar_rev == 0 {
            Some(compute_result_cache_key(
                "danmu_search",
                &row,
                &decl.function_name,
                &assembled,
                &lang,
                epoch,
                jar_rev,
            ))
        } else {
            None
        };

        if let Some(ref ck) = cache_key {
            if let Some(hit) = self
                .read_result_cache(ck, &row.install_id, row.install_rev, epoch)
                .await?
            {
                if let Ok(parsed) = serde_json::from_str::<DanmuSearchResult>(&hit) {
                    return Ok(parsed);
                }
            }
        }

        let vm = self.get_or_spawn_vm(&row).await?;
        let outcome = vm
            .invoke(
                decl.function_name.clone(),
                InvokeArg::Params(assembled),
                lang,
                cancel,
            )
            .await?;
        let res = decode_danmu_search(outcome.raw, &decl.function_name)?;

        if let Some(ck) = cache_key {
            if !res.animes.is_empty() && !outcome.used_mutable_state {
                if let Ok(json) = serde_json::to_string(&res) {
                    self.write_result_cache(
                        ck,
                        "danmu_search",
                        &row.install_id,
                        row.install_rev,
                        epoch,
                        json,
                        ttl,
                    )
                    .await;
                }
            }
        }

        Ok(res)
    }

    /// Player-window Stage 1 Danmu search returning session-bound opaque `animeRef` / `episodeRef` views (High 8).
    pub async fn invoke_danmu_search_player(
        &self,
        install_id: &str,
        expected_generation: u64,
        params: HashMap<String, String>,
        locale: Option<String>,
        cancel: CancellationToken,
    ) -> AppResult<Vec<PlayerDanmuAnimeView>> {
        let row = self.load_module_row(install_id).await?;
        ensure_module_enabled(&row)?;
        let res = self
            .invoke_danmu_search(install_id, params, locale, cancel)
            .await?;
        self.verify_module_rev_active(install_id, row.install_rev)
            .await?;
        Ok(self.inner.candidates.register_danmu_animes(
            install_id,
            row.install_rev,
            expected_generation,
            res.animes,
        ))
    }

    /// Danmu Stage 2: `getDetail` (maps to e.g. `getDetailById`) -> `DanmuEpisode[]`.
    /// Passes raw `animeId` verbatim without numeric parsing or prefix stripping!
    pub async fn invoke_danmu_detail(
        &self,
        install_id: &str,
        anime_id: &str,
        mut params: HashMap<String, String>,
        locale: Option<String>,
        cancel: CancellationToken,
    ) -> AppResult<Vec<DanmuEpisode>> {
        let row = self.load_module_row(install_id).await?;
        ensure_module_enabled(&row)?;
        let decl = find_danmu_decl(&row.metadata, "getDetail")?;
        params.insert("animeId".to_string(), anime_id.to_string());

        let (stored_globals, stored_sensitive) = self.resolve_stored_globals(install_id).await?;
        let any_sensitive = has_any_sensitive_input(
            &row.metadata.global_params,
            &decl.params,
            stored_sensitive,
            &params,
        );
        let host_env = self.build_host_env(locale.as_deref()).await;
        let lang = host_env
            .get("language")
            .cloned()
            .unwrap_or_else(|| "zh-CN".to_string());
        let assembled = assemble_params(
            &row.metadata.global_params,
            &decl.params,
            &stored_globals,
            &params,
            &host_env,
        );

        let ttl = decl.cache_duration.unwrap_or(300.0);
        let epoch = self.get_cache_epoch(CACHE_SCOPE_RESULTS).await;
        let jar_rev = self.inner.net.cookie_jars().jar_rev(&row.install_id);
        let cache_key = if ttl > 0.0 && !any_sensitive && jar_rev == 0 {
            Some(compute_result_cache_key(
                "danmu_detail",
                &row,
                &decl.function_name,
                &assembled,
                &lang,
                epoch,
                jar_rev,
            ))
        } else {
            None
        };

        if let Some(ref ck) = cache_key {
            if let Some(hit) = self
                .read_result_cache(ck, &row.install_id, row.install_rev, epoch)
                .await?
            {
                if let Ok(parsed) = serde_json::from_str::<Vec<DanmuEpisode>>(&hit) {
                    return Ok(parsed);
                }
            }
        }

        let vm = self.get_or_spawn_vm(&row).await?;
        let outcome = vm
            .invoke(
                decl.function_name.clone(),
                InvokeArg::Params(assembled),
                lang,
                cancel,
            )
            .await?;
        let episodes = decode_danmu_detail(outcome.raw, &decl.function_name)?;

        if let Some(ck) = cache_key {
            if !episodes.is_empty() && !outcome.used_mutable_state {
                if let Ok(json) = serde_json::to_string(&episodes) {
                    self.write_result_cache(
                        ck,
                        "danmu_detail",
                        &row.install_id,
                        row.install_rev,
                        epoch,
                        json,
                        ttl,
                    )
                    .await;
                }
            }
        }

        Ok(episodes)
    }

    /// Player-window Stage 2 Danmu detail resolving an opaque `animeRef` and returning opaque `episodeRef` views (High 8).
    pub async fn invoke_danmu_detail_player(
        &self,
        install_id: &str,
        expected_generation: u64,
        anime_ref: &str,
        params: HashMap<String, String>,
        locale: Option<String>,
        cancel: CancellationToken,
    ) -> AppResult<Vec<PlayerDanmuEpisodeView>> {
        let stored = self.inner.candidates.resolve_danmu_anime(
            anime_ref,
            install_id,
            expected_generation,
        )?;
        self.verify_module_rev_active(&stored.install_id, stored.install_rev)
            .await?;
        let episodes = self
            .invoke_danmu_detail(
                &stored.install_id,
                &stored.raw_anime_id,
                params,
                locale,
                cancel,
            )
            .await?;
        self.verify_module_rev_active(&stored.install_id, stored.install_rev)
            .await?;
        Ok(self.inner.candidates.register_danmu_episodes(
            &stored.install_id,
            stored.install_rev,
            expected_generation,
            episodes,
        ))
    }

    /// Danmu Stage 3: `getComments` (maps to e.g. `getCommentsById`) -> `Option<{ comments: [{p,m}] }>`.
    /// Never persists empty danmu (`comments: []`) to disk cache (B6).
    pub async fn invoke_danmu_comments(
        &self,
        install_id: &str,
        comment_id: Option<&str>,
        mut params: HashMap<String, String>,
        locale: Option<String>,
        cancel: CancellationToken,
    ) -> AppResult<Option<DanmuCommentsResult>> {
        let row = self.load_module_row(install_id).await?;
        ensure_module_enabled(&row)?;
        let decl = find_danmu_decl(&row.metadata, "getComments")?;
        if let Some(cid) = comment_id {
            params.insert("commentId".to_string(), cid.to_string());
        } else {
            params.remove("commentId");
        }

        let (stored_globals, stored_sensitive) = self.resolve_stored_globals(install_id).await?;
        let any_sensitive = has_any_sensitive_input(
            &row.metadata.global_params,
            &decl.params,
            stored_sensitive,
            &params,
        );
        let host_env = self.build_host_env(locale.as_deref()).await;
        let lang = host_env
            .get("language")
            .cloned()
            .unwrap_or_else(|| "zh-CN".to_string());
        let assembled = assemble_params(
            &row.metadata.global_params,
            &decl.params,
            &stored_globals,
            &params,
            &host_env,
        );

        let epoch = self.get_cache_epoch(CACHE_SCOPE_RESULTS).await;
        let jar_rev = self.inner.net.cookie_jars().jar_rev(&row.install_id);
        let cache_key = if !any_sensitive && comment_id.is_some() && jar_rev == 0 {
            Some(compute_result_cache_key(
                "danmu_comments",
                &row,
                &decl.function_name,
                &assembled,
                &lang,
                epoch,
                jar_rev,
            ))
        } else {
            None
        };

        if let Some(ref ck) = cache_key {
            if let Some(hit) = self
                .read_result_cache(ck, &row.install_id, row.install_rev, epoch)
                .await?
            {
                if let Ok(parsed) = serde_json::from_str::<DanmuCommentsResult>(&hit) {
                    return Ok(Some(parsed));
                }
            }
        }

        let vm = self.get_or_spawn_vm(&row).await?;
        let outcome = vm
            .invoke(
                decl.function_name.clone(),
                InvokeArg::Params(assembled),
                lang,
                cancel,
            )
            .await?;
        let result = decode_danmu_comments(outcome.raw, &decl.function_name)?;

        // B6: `comments: []` is a valid success result, NEVER persisted to disk cache.
        if let (Some(ck), Some(ref data)) = (cache_key, &result) {
            if !data.comments.is_empty() && !outcome.used_mutable_state {
                let ttl = decl.cache_duration.unwrap_or(1800.0);
                if let Ok(json) = serde_json::to_string(data) {
                    self.write_result_cache(
                        ck,
                        "danmu_comments",
                        &row.install_id,
                        row.install_rev,
                        epoch,
                        json,
                        ttl,
                    )
                    .await;
                }
            }
        }

        Ok(result)
    }

    /// Player-window Stage 3 Danmu comments resolving an optional opaque `episodeRef` (High 8).
    pub async fn invoke_danmu_comments_player(
        &self,
        install_id: &str,
        expected_generation: u64,
        episode_ref: Option<&str>,
        params: HashMap<String, String>,
        locale: Option<String>,
        cancel: CancellationToken,
    ) -> AppResult<Option<DanmuCommentsResult>> {
        let raw_comment_id = if let Some(eref) = episode_ref {
            let stored = self.inner.candidates.resolve_danmu_episode(
                eref,
                install_id,
                expected_generation,
            )?;
            self.verify_module_rev_active(&stored.install_id, stored.install_rev)
                .await?;
            Some(stored.raw_episode_id)
        } else {
            None
        };
        self.invoke_danmu_comments(
            install_id,
            raw_comment_id.as_deref(),
            params,
            locale,
            cancel,
        )
        .await
    }

    /// Settings-window test runner: invokes a declared module entry with fixed DTO & returns sanitized JSON + logs (High 2, B9).
    pub async fn invoke_test_entry(
        &self,
        install_id: &str,
        function_name: &str,
        params: HashMap<String, String>,
        cancel: CancellationToken,
    ) -> AppResult<TestInvokeResultDto> {
        let row = self.load_module_row(install_id).await?;
        ensure_module_enabled(&row)?;
        let declared_fns = row.metadata.declared_function_names();
        let allowed = declared_fns.iter().any(|f| f == function_name)
            || (function_name == "loadDetail" && row.metadata.has_load_detail)
            || (function_name == "resolveSubtitleArchive"
                && row.metadata.has_resolve_subtitle_archive);
        if !allowed {
            return Err(AppError::non_retryable(
                "rexscript.install.entryMissing",
                format!(
                    "Function '{function_name}' is not declared by '{}'",
                    row.title
                ),
            ));
        }

        let entry_decls = row
            .metadata
            .modules
            .iter()
            .find(|m| m.function_name == function_name)
            .map(|m| m.params.as_slice())
            .or_else(|| {
                row.metadata
                    .search
                    .as_ref()
                    .filter(|s| s.function_name == function_name)
                    .map(|s| s.params.as_slice())
            })
            .unwrap_or(&[]);

        let (stored_globals, _) = self.resolve_stored_globals(install_id).await?;
        let host_env = self.build_host_env(None).await;
        let lang = host_env
            .get("language")
            .cloned()
            .unwrap_or_else(|| "zh-CN".to_string());
        let assembled = assemble_params(
            &row.metadata.global_params,
            entry_decls,
            &stored_globals,
            &params,
            &host_env,
        );

        let started = now_unix_ms();
        let vm = self.get_or_spawn_vm(&row).await?;
        let outcome = vm
            .invoke(
                function_name.to_string(),
                InvokeArg::Params(assembled),
                lang,
                cancel,
            )
            .await?;
        let duration_ms = (now_unix_ms() - started).max(0);
        let raw_payload = match outcome.raw {
            crate::rexscript::types::RawJsReturn::Null => JsonValue::Null,
            crate::rexscript::types::RawJsReturn::String { value } => {
                serde_json::from_str(&value).unwrap_or(JsonValue::String(value))
            }
            crate::rexscript::types::RawJsReturn::Json { value } => {
                serde_json::from_str(&value).unwrap_or(JsonValue::String(value))
            }
        };
        let payload = sanitize_json_value_for_ipc(raw_payload);

        Ok(TestInvokeResultDto {
            install_id: install_id.to_string(),
            function_name: function_name.to_string(),
            duration_ms,
            payload,
            logs: outcome.logs,
        })
    }

    // ========================================================================
    // Internal SQLite Helpers
    // ========================================================================

    async fn upsert_source(
        &self,
        kind: &str,
        normalized_uri: &str,
        title: Option<&str>,
        description: Option<&str>,
        icon_url: Option<&str>,
    ) -> AppResult<String> {
        let kind_s = kind.to_string();
        let uri_s = normalized_uri.to_string();
        let title_s = title.map(ToString::to_string);
        let desc_s = description.map(ToString::to_string);
        let icon_s = icon_url.map(ToString::to_string);
        let now = now_unix_ms();
        let new_id = Uuid::new_v4().to_string();

        self.inner
            .db
            .write(move |tx| {
                let existing: Option<String> = tx
                    .query_row(
                        "SELECT id FROM script_sources WHERE normalized_uri = ?1",
                        [&uri_s],
                        |r| r.get(0),
                    )
                    .ok();
                if let Some(id) = existing {
                    tx.execute(
                        "UPDATE script_sources
                         SET title = COALESCE(?1, title),
                             description = COALESCE(?2, description),
                             icon_url = COALESCE(?3, icon_url),
                             rev = rev + 1,
                             modified_at = ?4
                         WHERE id = ?5",
                        rusqlite::params![title_s, desc_s, icon_s, now, id],
                    )
                    .map_err(map_sqlite_err)?;
                    Ok(id)
                } else {
                    tx.execute(
                        "INSERT INTO script_sources (
                            id, kind, normalized_uri, title, description, icon_url,
                            rev, created_at, modified_at
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
                        rusqlite::params![new_id, kind_s, uri_s, title_s, desc_s, icon_s, now],
                    )
                    .map_err(map_sqlite_err)?;
                    Ok(new_id)
                }
            })
            .await
    }

    async fn mark_source_refreshed(
        &self,
        source_id: &str,
        title: Option<&str>,
        description: Option<&str>,
        last_error: Option<&str>,
    ) -> AppResult<()> {
        let sid = source_id.to_string();
        let t = title.map(ToString::to_string);
        let d = description.map(ToString::to_string);
        let err = last_error.map(ToString::to_string);
        let now = now_unix_ms();
        self.inner
            .db
            .write(move |tx| {
                tx.execute(
                    "UPDATE script_sources
                     SET title = COALESCE(?1, title),
                         description = COALESCE(?2, description),
                         last_refresh_at = ?3,
                         last_error = ?4,
                         rev = rev + 1,
                         modified_at = ?3
                     WHERE id = ?5",
                    rusqlite::params![t, d, now, err, sid],
                )
                .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await
    }

    async fn get_source_by_id(&self, source_id: &str) -> AppResult<ScriptSourceDto> {
        let sid = source_id.to_string();
        self.inner
            .db
            .read(move |conn| {
                conn.query_row(
                    "SELECT id, kind, normalized_uri, title, description, icon_url, last_refresh_at, last_error, rev
                     FROM script_sources WHERE id = ?1",
                    [&sid],
                    |r| {
                        Ok(ScriptSourceDto {
                            id: r.get(0)?,
                            kind: r.get(1)?,
                            normalized_uri: r.get(2)?,
                            title: r.get(3)?,
                            description: r.get(4)?,
                            icon_url: r.get(5)?,
                            last_refresh_at: r.get(6)?,
                            last_error: r.get(7)?,
                            rev: r.get(8)?,
                        })
                    },
                )
                .map_err(map_sqlite_err)
            })
            .await
    }

    async fn snapshot_installs_for_source_id(
        &self,
        source_id: &str,
    ) -> AppResult<HashMap<String, (String, i64)>> {
        let sid = source_id.to_string();
        self.inner
            .db
            .read(move |conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT widget_id, install_id, install_rev
                         FROM installed_modules WHERE source_id = ?1",
                    )
                    .map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map([&sid], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, i64>(2)?,
                        ))
                    })
                    .map_err(map_sqlite_err)?;
                let mut map = HashMap::new();
                for r in rows {
                    let (wid, iid, rev) = r.map_err(map_sqlite_err)?;
                    map.insert(wid, (iid, rev));
                }
                Ok(map)
            })
            .await
    }

    async fn snapshot_installs_for_source_uri(
        &self,
        normalized_uri: &str,
    ) -> AppResult<HashMap<String, (String, i64)>> {
        let uri = normalized_uri.to_string();
        let sid_opt: Option<String> = self
            .inner
            .db
            .read(move |conn| {
                Ok(conn
                    .query_row(
                        "SELECT id FROM script_sources WHERE normalized_uri = ?1",
                        [&uri],
                        |r| r.get(0),
                    )
                    .ok())
            })
            .await?;
        if let Some(sid) = sid_opt {
            self.snapshot_installs_for_source_id(&sid).await
        } else {
            Ok(HashMap::new())
        }
    }

    async fn find_install_by_source_and_widget(
        &self,
        source_id: &str,
        widget_id: &str,
    ) -> AppResult<Option<String>> {
        let sid = source_id.to_string();
        let wid = widget_id.to_string();
        self.inner
            .db
            .read(move |conn| {
                Ok(conn
                    .query_row(
                        "SELECT install_id FROM installed_modules WHERE source_id = ?1 AND widget_id = ?2",
                        [&sid, &wid],
                        |r| r.get(0),
                    )
                    .ok())
            })
            .await
    }

    async fn find_install_by_source_and_url(
        &self,
        source_id: &str,
        source_url: &str,
    ) -> AppResult<Option<String>> {
        let sid = source_id.to_string();
        let url = source_url.to_string();
        self.inner
            .db
            .read(move |conn| {
                Ok(conn
                    .query_row(
                        "SELECT install_id FROM installed_modules WHERE source_id = ?1 AND source_url = ?2",
                        [&sid, &url],
                        |r| r.get(0),
                    )
                    .ok())
            })
            .await
    }

    async fn load_module_row(&self, install_id: &str) -> AppResult<InstalledModuleRow> {
        let iid = install_id.to_string();
        self.inner
            .db
            .read(move |conn| {
                conn.query_row(
                    "SELECT install_id, source_id, widget_id, title, version, required_version,
                            description, author, site, icon_url, metadata_json, location_kind,
                            source_url, original_file_name, active_file_path, active_sha256,
                            prev_file_path, prev_sha256, is_disabled, install_rev, rev
                     FROM installed_modules WHERE install_id = ?1",
                    [&iid],
                    row_to_installed_module,
                )
                .map_err(map_sqlite_err)
            })
            .await
    }

    async fn load_all_module_rows(&self) -> AppResult<Vec<InstalledModuleRow>> {
        self.inner
            .db
            .read(|conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT install_id, source_id, widget_id, title, version, required_version,
                                description, author, site, icon_url, metadata_json, location_kind,
                                source_url, original_file_name, active_file_path, active_sha256,
                                prev_file_path, prev_sha256, is_disabled, install_rev, rev
                         FROM installed_modules ORDER BY sort_order ASC, created_at DESC",
                    )
                    .map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map([], row_to_installed_module)
                    .map_err(map_sqlite_err)?;
                let mut out = Vec::new();
                for r in rows {
                    out.push(r.map_err(map_sqlite_err)?);
                }
                Ok(out)
            })
            .await
    }
}

fn row_to_installed_module(r: &rusqlite::Row<'_>) -> rusqlite::Result<InstalledModuleRow> {
    let meta_json: String = r.get(10)?;
    let metadata: WidgetMetadata = serde_json::from_str(&meta_json).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(10, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok(InstalledModuleRow {
        install_id: r.get(0)?,
        source_id: r.get(1)?,
        widget_id: r.get(2)?,
        title: r.get(3)?,
        version: r.get(4)?,
        required_version: r.get(5)?,
        description: r.get(6)?,
        author: r.get(7)?,
        site: r.get(8)?,
        icon_url: r.get(9)?,
        metadata,
        location_kind: r.get(11)?,
        source_url: r.get(12)?,
        original_file_name: r.get(13)?,
        active_file_path: r.get(14)?,
        active_sha256: r.get(15)?,
        prev_file_path: r.get(16)?,
        prev_sha256: r.get(17)?,
        is_disabled: r.get::<_, i64>(18)? != 0,
        install_rev: r.get(19)?,
        rev: r.get(20)?,
    })
}

fn ensure_module_enabled(row: &InstalledModuleRow) -> AppResult<()> {
    if row.is_disabled {
        return Err(AppError::non_retryable(
            "rexscript.module.disabled",
            format!("Module '{}' is currently disabled", row.title),
        ));
    }
    Ok(())
}

fn has_any_sensitive_input(
    global_decls: &[ParamItem],
    entry_decls: &[ParamItem],
    stored_has_sensitive: bool,
    caller_params: &HashMap<String, String>,
) -> bool {
    if stored_has_sensitive {
        return true;
    }
    let declared_sensitive_default = global_decls
        .iter()
        .chain(entry_decls.iter())
        .any(|p| p.is_sensitive() && p.value.as_deref().is_some_and(|v| !v.is_empty()));
    if declared_sensitive_default {
        return true;
    }
    let sensitive_names: HashSet<&str> = global_decls
        .iter()
        .chain(entry_decls.iter())
        .filter(|p| p.is_sensitive())
        .map(|p| p.name.as_str())
        .collect();
    caller_params.iter().any(|(k, v)| {
        !v.is_empty()
            && (sensitive_names.contains(k.as_str())
                || is_sensitive_param_name(k)
                || has_signed_or_credential_url(v))
    })
}

fn is_sensitive_json_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower == "headers"
        || lower == "customheaders"
        || lower == "custom_headers"
        || lower == "authorization"
        || lower == "proxy-authorization"
        || lower == "cookie"
        || lower == "set-cookie"
        || lower == "x-auth-token"
        || lower == "x-api-key"
        || is_sensitive_param_name(&lower)
}

fn sanitize_json_value_for_ipc(val: JsonValue) -> JsonValue {
    match val {
        JsonValue::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                if is_sensitive_json_key(&k) {
                    out.insert(k, JsonValue::String("<redacted>".to_string()));
                } else {
                    out.insert(k, sanitize_json_value_for_ipc(v));
                }
            }
            JsonValue::Object(out)
        }
        JsonValue::Array(arr) => {
            JsonValue::Array(arr.into_iter().map(sanitize_json_value_for_ipc).collect())
        }
        JsonValue::String(s) => {
            if has_signed_or_credential_url(&s) {
                JsonValue::String("<redacted-url>".to_string())
            } else {
                JsonValue::String(sanitize_log_message(&s))
            }
        }
        other => other,
    }
}

fn find_danmu_decl<'a>(meta: &'a WidgetMetadata, method_id: &str) -> AppResult<&'a ModuleDecl> {
    meta.modules
        .iter()
        .find(|m| m.id == method_id)
        .ok_or_else(|| {
            AppError::non_retryable(
                "rexscript.install.entryMissing",
                format!(
                    "Danmu module '{}' missing entry id '{method_id}'",
                    meta.title
                ),
            )
        })
}

#[allow(clippy::too_many_arguments)]
fn compute_result_cache_key(
    kind: &str,
    row: &InstalledModuleRow,
    function_name: &str,
    params: &HashMap<String, String>,
    locale: &str,
    epoch: i64,
    jar_rev: u64,
) -> String {
    let mut sorted: BTreeMap<&str, &str> = BTreeMap::new();
    for (k, v) in params {
        if !is_sensitive_param_name(k) {
            sorted.insert(k.as_str(), v.as_str());
        }
    }
    let mut hasher = Sha256::new();
    hasher.update(kind.as_bytes());
    hasher.update(b"|");
    hasher.update(row.install_id.as_bytes());
    hasher.update(b"|");
    hasher.update(row.install_rev.to_le_bytes());
    hasher.update(b"|");
    hasher.update(row.rev.to_le_bytes());
    hasher.update(b"|");
    hasher.update(epoch.to_le_bytes());
    hasher.update(b"|");
    hasher.update(jar_rev.to_le_bytes());
    hasher.update(b"|");
    hasher.update(function_name.as_bytes());
    hasher.update(b"|");
    hasher.update(locale.as_bytes());
    hasher.update(b"|");
    for (k, v) in sorted {
        hasher.update(k.as_bytes());
        hasher.update(b"=");
        hasher.update(v.as_bytes());
        hasher.update(b"&");
    }
    format!("{:x}", hasher.finalize())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

fn clear_directory_contents(dir: &Path) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let _ = fs::remove_dir_all(&p);
            } else {
                let _ = fs::remove_file(&p);
            }
        }
    }
}

fn cleanup_unreferenced_script_files(scripts_dir: &Path, live_paths: &HashSet<PathBuf>) {
    let Ok(mod_dirs) = fs::read_dir(scripts_dir) else {
        return;
    };
    for dir_entry in mod_dirs.flatten() {
        let dir_path = dir_entry.path();
        if !dir_path.is_dir() {
            let _ = fs::remove_file(&dir_path);
            continue;
        }
        let mut kept_any = false;
        if let Ok(files) = fs::read_dir(&dir_path) {
            for f in files.flatten() {
                let fp = f.path();
                if live_paths.contains(&fp) {
                    kept_any = true;
                } else {
                    let _ = fs::remove_file(&fp);
                }
            }
        }
        if !kept_any {
            let _ = fs::remove_dir_all(&dir_path);
        }
    }
}
