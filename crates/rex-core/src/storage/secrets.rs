//! Platform-backed credentials, encrypted SQLite overflow and in-memory fallback.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use thiserror::Error;
use tracing::{info, warn};
use zeroize::Zeroizing;

use crate::error::{now_unix_ms, AppError, AppResult};
use crate::storage::db::{map_sqlite_err, Db};

/// TargetName namespace prefix.
pub const SECRET_PREFIX: &str = "RexWindows/v1/";
/// Payload format version byte.
const PAYLOAD_VERSION: u8 = 1;
/// Hard cap for CredMan blob size (leaving safety headroom below `CRED_MAX_CREDENTIAL_BLOB_SIZE = 2560`).
pub const MAX_CREDMAN_PAYLOAD_BYTES: usize = 2048;
/// Additional DPAPI entropy prefix combined with target_name.
/// Android encrypted payloads use a separate namespace and are capped before callbacks.
pub const ANDROID_SECRET_PREFIX: &str = "RexAndroid/v1/";
pub const MAX_SECRET_PAYLOAD_BYTES: usize = 64 * 1024;

/// Synchronous OS operations. SecretStore schedules them off async workers and holds no locks.
pub trait PlatformSecretBackend: Send + Sync {
    fn namespace(&self) -> &'static str;
    fn external_capacity(&self) -> Option<usize> {
        None
    }
    fn write_external(&self, _: &str, _: &[u8], _: &str) -> Result<(), SecretError> {
        Err(SecretError::NotFound)
    }
    fn read_external(&self, _: &str) -> Result<Zeroizing<Vec<u8>>, SecretError> {
        Err(SecretError::NotFound)
    }
    fn delete_external(&self, _: &str) -> Result<(), SecretError> {
        Ok(())
    }
    fn enumerate_external(&self, _: &str) -> Result<Vec<String>, SecretError> {
        Ok(Vec::new())
    }
    fn encrypt(&self, target: &str, plain: &[u8]) -> Result<Vec<u8>, SecretError>;
    fn decrypt(&self, target: &str, cipher: &[u8]) -> Result<Zeroizing<Vec<u8>>, SecretError>;
}

struct MemoryOnlyBackend;
impl PlatformSecretBackend for MemoryOnlyBackend {
    fn namespace(&self) -> &'static str {
        SECRET_PREFIX
    }
    fn encrypt(&self, _: &str, _: &[u8]) -> Result<Vec<u8>, SecretError> {
        Err(SecretError::PlatformUnavailable)
    }
    fn decrypt(&self, _: &str, _: &[u8]) -> Result<Zeroizing<Vec<u8>>, SecretError> {
        Err(SecretError::PlatformUnavailable)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SecretKind {
    DrivembyPassword,
    DrivembyToken,
    SmbPassword,
    AgentToken,
    Pan115Refresh,
    RexScriptParam,
    TmdbApiKey,
    AiSubtitleApiKey,
    ReverseProxyPassword,
    TraktAccessToken,
    TraktRefreshToken,
    SelfHostedSecret,
    ProLicenseSecret,
}

impl SecretKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DrivembyPassword => "drivemby-password",
            Self::DrivembyToken => "drivemby-token",
            Self::SmbPassword => "smb-password",
            Self::AgentToken => "agent-token",
            Self::Pan115Refresh => "pan115-refresh",
            Self::RexScriptParam => "rexscript-param",
            Self::TmdbApiKey => "tmdb-api-key",
            Self::AiSubtitleApiKey => "ai-subtitle-api-key",
            Self::ReverseProxyPassword => "reverse-proxy-password",
            Self::TraktAccessToken => "trakt-access-token",
            Self::TraktRefreshToken => "trakt-refresh-token",
            Self::SelfHostedSecret => "self-hosted-secret",
            Self::ProLicenseSecret => "pro-license-secret",
        }
    }
}

#[derive(Debug, Error)]
pub enum SecretError {
    #[error("Secret not found")]
    NotFound,
    #[error("Windows Credential Manager unavailable (code {0})")]
    Unavailable(u32),
    #[error("Platform credential protection is unavailable")]
    PlatformUnavailable,
    #[error("Secret exceeds maximum allowed size")]
    TooLarge,
    #[error("OS credential API error (code {0})")]
    Os(u32),
    #[error("Stored secret payload is corrupted")]
    Corrupt,
    #[error("Database error: {0}")]
    Db(#[from] AppError),
}

impl From<SecretError> for AppError {
    fn from(value: SecretError) -> Self {
        match value {
            SecretError::NotFound => AppError::non_retryable("secrets.notFound", "Secret not found"),
            SecretError::Unavailable(code) => AppError::new(
                "secrets.unavailable",
                format!("Windows Credential Manager is unavailable (OS error {code}); secret kept in memory only"),
                false,
                Some(serde_json::json!({ "osCode": code })),
            ),
            SecretError::PlatformUnavailable => AppError::non_retryable(
                "secrets.unavailable", "Platform credential protection is unavailable",
            ),
            SecretError::TooLarge => {
                AppError::non_retryable("secrets.tooLarge", "Secret exceeds maximum size")
            }
            SecretError::Os(code) => AppError::new(
                "secrets.osError",
                format!("Windows Credential Manager error (OS error {code})"),
                false,
                Some(serde_json::json!({ "osCode": code })),
            ),
            SecretError::Corrupt => {
                AppError::non_retryable("secrets.corrupt", "Stored secret payload is corrupted")
            }
            SecretError::Db(err) => err,
        }
    }
}

/// Build a canonical target name `RexWindows/v1/{kind}/{opaqueId}`.
/// Rejects anything outside `[A-Za-z0-9_-]` in `opaque_id` so emails/hostnames can never leak into CredMan UI.
pub fn build_target_name(kind: SecretKind, opaque_id: &str) -> AppResult<String> {
    if opaque_id.is_empty()
        || opaque_id.len() > 64
        || !opaque_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(AppError::invalid_arg(
            "Secret opaqueId must be 1..=64 ASCII [A-Za-z0-9_-] characters",
        ));
    }
    Ok(format!("{SECRET_PREFIX}{}/{opaque_id}", kind.as_str()))
}

fn encode_payload(secret: &str) -> Zeroizing<Vec<u8>> {
    let bytes = secret.as_bytes();
    let mut out = Zeroizing::new(Vec::with_capacity(1 + bytes.len()));
    out.push(PAYLOAD_VERSION);
    out.extend_from_slice(bytes);
    out
}

fn decode_payload(raw: &[u8]) -> Result<Zeroizing<String>, SecretError> {
    if raw.is_empty() || raw[0] != PAYLOAD_VERSION {
        return Err(SecretError::Corrupt);
    }
    let text = std::str::from_utf8(&raw[1..]).map_err(|_| SecretError::Corrupt)?;
    Ok(Zeroizing::new(text.to_owned()))
}

/// Process-wide secret store backed by Win32 CredMan + DPAPI (`secret_blobs`) + volatile memory fallback.
#[derive(Clone)]
pub struct SecretStore {
    db: Db,
    backend: Arc<dyn PlatformSecretBackend>,
    namespace_prefix: Arc<String>,
    volatile_fallback: Arc<RwLock<HashMap<String, Zeroizing<String>>>>,
    degraded_to_memory: Arc<AtomicBool>,
    _test_cleanup: Option<Arc<TestCredentialCleanup>>,
}

struct TestCredentialCleanup(String, Arc<dyn PlatformSecretBackend>);

impl Drop for TestCredentialCleanup {
    fn drop(&mut self) {
        if let Ok(targets) = self.1.enumerate_external(&format!("{}*", self.0)) {
            for target in targets {
                if target.starts_with(&self.0) {
                    let _ = self.1.delete_external(&target);
                }
            }
        }
    }
}

impl SecretStore {
    /// Volatile store used by hosts without credential protection and by tests.
    pub fn new(db: Db) -> Self {
        Self::with_backend(db, Arc::new(MemoryOnlyBackend))
    }

    pub fn with_backend(db: Db, backend: Arc<dyn PlatformSecretBackend>) -> Self {
        Self {
            db,
            namespace_prefix: Arc::new(backend.namespace().to_string()),
            backend,
            volatile_fallback: Arc::new(RwLock::new(HashMap::new())),
            degraded_to_memory: Arc::new(AtomicBool::new(false)),
            _test_cleanup: None,
        }
    }

    #[cfg(test)]
    pub fn new_with_test_prefix(db: Db, prefix: String) -> Self {
        Self::with_test_backend(db, prefix, Arc::new(MemoryOnlyBackend))
    }

    #[doc(hidden)]
    pub fn with_test_backend(
        db: Db,
        prefix: String,
        backend: Arc<dyn PlatformSecretBackend>,
    ) -> Self {
        assert!(prefix.starts_with("RexTest") || prefix.starts_with("RexWindowsTest-"));
        assert!(prefix.ends_with("/v1/") && !prefix.contains('*'));
        let mut store = Self::with_backend(db, backend.clone());
        store._test_cleanup = Some(Arc::new(TestCredentialCleanup(prefix.clone(), backend)));
        store.namespace_prefix = Arc::new(prefix);
        store
    }

    pub fn is_degraded_to_memory(&self) -> bool {
        self.degraded_to_memory.load(Ordering::SeqCst)
    }

    pub fn target_name(&self, kind: SecretKind, opaque_id: &str) -> AppResult<String> {
        if opaque_id.is_empty()
            || opaque_id.len() > 64
            || !opaque_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(AppError::invalid_arg(
                "Secret opaqueId must be 1..=64 ASCII [A-Za-z0-9_-] characters",
            ));
        }
        Ok(format!(
            "{}{}/{opaque_id}",
            self.namespace_prefix,
            kind.as_str()
        ))
    }

    /// Store or atomically rotate a secret. Returns the opaque `target_name` reference to persist in DB.
    pub async fn put(
        &self,
        kind: SecretKind,
        opaque_id: &str,
        secret: Zeroizing<String>,
        friendly_comment: &str,
    ) -> Result<String, SecretError> {
        let target = self.target_name(kind, opaque_id)?;
        let payload = encode_payload(&secret);

        if self.namespace_prefix.as_str() == ANDROID_SECRET_PREFIX
            && payload.len() > MAX_SECRET_PAYLOAD_BYTES
        {
            return Err(SecretError::TooLarge);
        }

        if self
            .backend
            .external_capacity()
            .is_some_and(|limit| payload.len() <= limit)
        {
            let backend = self.backend.clone();
            let t_clone = target.clone();
            let comment = friendly_comment.to_string();
            let write_res = tokio::task::spawn_blocking(move || {
                backend.write_external(&t_clone, &payload, &comment)
            })
            .await
            .map_err(|_| SecretError::Os(0))?;

            match write_res {
                Ok(()) => {
                    // Clean up any stale overflow or volatile copy.
                    let _ = self.delete_dpapi_blob(&target).await;
                    if let Ok(mut guard) = self.volatile_fallback.write() {
                        guard.remove(&target);
                    }
                    Ok(target)
                }
                Err(SecretError::Unavailable(code)) => {
                    self.degraded_to_memory.store(true, Ordering::SeqCst);
                    warn!(
                        os_code = code,
                        "Windows Credential Manager unavailable; retaining secret in process memory only (never written to disk in plaintext)"
                    );
                    if let Ok(mut guard) = self.volatile_fallback.write() {
                        guard.insert(target.clone(), secret);
                    }
                    Ok(target)
                }
                Err(err) => Err(err),
            }
        } else {
            // Overflow > 2048 bytes -> user-scoped DPAPI encrypted blob in `rex.db::secret_blobs`.
            let t_clone = target.clone();
            let backend = self.backend.clone();
            let encrypted =
                tokio::task::spawn_blocking(move || backend.encrypt(&t_clone, &payload))
                    .await
                    .map_err(|_| SecretError::Os(0))?;

            match encrypted {
                Ok(cipher_blob) => {
                    let now = now_unix_ms();
                    let target_for_db = target.clone();
                    let kind_str = kind.as_str().to_string();
                    let oid = opaque_id.to_string();
                    self.db
                        .write(move |tx| {
                            tx.execute(
                                "INSERT INTO secret_blobs (target_name, kind, opaque_id, cipher_blob, created_at, modified_at)
                                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)
                                 ON CONFLICT(target_name) DO UPDATE SET
                                     cipher_blob = excluded.cipher_blob,
                                     modified_at = excluded.modified_at",
                                rusqlite::params![target_for_db, kind_str, oid, cipher_blob, now],
                            )
                            .map_err(map_sqlite_err)?;
                            Ok(())
                        })
                        .await?;
                    // Ensure no older small CredMan entry lingers.
                    let t_del = target.clone();
                    let backend = self.backend.clone();
                    let _ =
                        tokio::task::spawn_blocking(move || backend.delete_external(&t_del)).await;
                    if let Ok(mut guard) = self.volatile_fallback.write() {
                        guard.remove(&target);
                    }
                    Ok(target)
                }
                Err(SecretError::Unavailable(code)) => {
                    self.degraded_to_memory.store(true, Ordering::SeqCst);
                    warn!(
                        os_code = code,
                        "DPAPI unavailable; retaining oversized secret in process memory only"
                    );
                    if let Ok(mut guard) = self.volatile_fallback.write() {
                        guard.insert(target.clone(), secret);
                    }
                    Ok(target)
                }
                Err(SecretError::PlatformUnavailable) => {
                    self.degraded_to_memory.store(true, Ordering::SeqCst);
                    if let Ok(mut guard) = self.volatile_fallback.write() {
                        guard.insert(target.clone(), secret);
                    }
                    Ok(target)
                }
                Err(err) => Err(err),
            }
        }
    }

    /// Retrieve a secret by its `target_name` reference.
    pub async fn get(&self, target_name: &str) -> Result<Zeroizing<String>, SecretError> {
        if let Ok(guard) = self.volatile_fallback.read() {
            if let Some(secret) = guard.get(target_name) {
                return Ok(secret.clone());
            }
        }

        let t_clone = target_name.to_string();
        let backend = self.backend.clone();
        let cred_res = tokio::task::spawn_blocking(move || backend.read_external(&t_clone))
            .await
            .map_err(|_| SecretError::Os(0))?;

        match cred_res {
            Ok(raw) => return decode_payload(&raw),
            Err(SecretError::NotFound) => {}
            Err(SecretError::Unavailable(code)) => {
                self.degraded_to_memory.store(true, Ordering::SeqCst);
                return Err(SecretError::Unavailable(code));
            }
            Err(err) => return Err(err),
        }

        // Check DPAPI overflow table `secret_blobs`.
        let t_for_db = target_name.to_string();
        let blob: Option<Vec<u8>> = self
            .db
            .read(move |conn| {
                let mut stmt = conn
                    .prepare("SELECT cipher_blob FROM secret_blobs WHERE target_name = ?1")
                    .map_err(map_sqlite_err)?;
                let mut rows = stmt.query([&t_for_db]).map_err(map_sqlite_err)?;
                if let Some(row) = rows.next().map_err(map_sqlite_err)? {
                    Ok(Some(row.get(0).map_err(map_sqlite_err)?))
                } else {
                    Ok(None)
                }
            })
            .await?;

        let Some(cipher_blob) = blob else {
            return Err(SecretError::NotFound);
        };

        let t_unprotect = target_name.to_string();
        let backend = self.backend.clone();
        let plain =
            tokio::task::spawn_blocking(move || backend.decrypt(&t_unprotect, &cipher_blob))
                .await
                .map_err(|_| SecretError::Os(0))?;
        if matches!(
            plain,
            Err(SecretError::Unavailable(_) | SecretError::PlatformUnavailable)
        ) {
            self.degraded_to_memory.store(true, Ordering::SeqCst);
        }
        let plain = plain?;

        decode_payload(&plain)
    }

    /// Delete a secret from CredMan, DPAPI overflow table, and volatile memory.
    pub async fn delete(&self, target_name: &str) -> Result<(), SecretError> {
        if let Ok(mut guard) = self.volatile_fallback.write() {
            guard.remove(target_name);
        }
        let t_clone = target_name.to_string();
        let backend = self.backend.clone();
        let res = tokio::task::spawn_blocking(move || backend.delete_external(&t_clone))
            .await
            .map_err(|_| SecretError::Os(0))?;
        if let Err(err) = res {
            if !matches!(err, SecretError::NotFound | SecretError::Unavailable(_)) {
                return Err(err);
            }
        }
        self.delete_dpapi_blob(target_name).await?;
        Ok(())
    }

    async fn delete_dpapi_blob(&self, target_name: &str) -> Result<(), SecretError> {
        let t = target_name.to_string();
        self.db
            .write(move |tx| {
                tx.execute("DELETE FROM secret_blobs WHERE target_name = ?1", [&t])
                    .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await?;
        Ok(())
    }

    /// Startup orphan garbage collection: delete any CredMan or DPAPI entries under our namespace
    /// that are no longer referenced by any live DB row.
    pub async fn cleanup_orphans(&self, live_refs: &[String]) -> AppResult<usize> {
        let live_set: HashSet<&str> = live_refs.iter().map(String::as_str).collect();
        let mut removed = 0usize;

        // 1. Scan CredMan targets under `{namespace_prefix}*`.
        let filter = format!("{}*", self.namespace_prefix);
        let backend = self.backend.clone();
        let cred_targets = tokio::task::spawn_blocking(move || backend.enumerate_external(&filter))
            .await
            .map_err(|e| AppError::internal(format!("CredEnumerate join error: {e}")))?;

        match cred_targets {
            Ok(targets) => {
                for target in targets {
                    if !target.starts_with(self.namespace_prefix.as_str()) {
                        continue;
                    }
                    if !live_set.contains(target.as_str()) {
                        let t_del = target.clone();
                        let backend = self.backend.clone();
                        let _ =
                            tokio::task::spawn_blocking(move || backend.delete_external(&t_del))
                                .await;
                        removed += 1;
                    }
                }
            }
            Err(SecretError::NotFound) => {}
            Err(SecretError::Unavailable(code)) => {
                self.degraded_to_memory.store(true, Ordering::SeqCst);
                warn!(os_code = code, "Skipping CredMan orphan scan (unavailable)");
            }
            Err(err) => {
                warn!(error = %err, "CredMan orphan enumeration failed");
            }
        }

        // 2. Scan `secret_blobs` DPAPI overflow table under our namespace prefix.
        let prefix = (*self.namespace_prefix).clone();
        let db_targets: Vec<String> = self
            .db
            .read(move |conn| {
                let mut stmt = conn
                    .prepare("SELECT target_name FROM secret_blobs")
                    .map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map([], |r| r.get::<_, String>(0))
                    .map_err(map_sqlite_err)?;
                let mut out = Vec::new();
                for r in rows {
                    let t = r.map_err(map_sqlite_err)?;
                    if t.starts_with(&prefix) {
                        out.push(t);
                    }
                }
                Ok(out)
            })
            .await?;

        let orphan_blobs: Vec<String> = db_targets
            .into_iter()
            .filter(|t| !live_set.contains(t.as_str()))
            .collect();

        if !orphan_blobs.is_empty() {
            let count = orphan_blobs.len();
            self.db
                .write(move |tx| {
                    for t in &orphan_blobs {
                        tx.execute("DELETE FROM secret_blobs WHERE target_name = ?1", [t])
                            .map_err(map_sqlite_err)?;
                    }
                    Ok(())
                })
                .await?;
            removed += count;
        }

        if removed > 0 {
            info!(removed, "Cleaned up orphaned secret entries on startup");
        }
        Ok(removed)
    }
}
