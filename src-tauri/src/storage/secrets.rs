//! Windows Credential Manager + DPAPI overflow secret storage (`RexWindows/v1/{kind}/{opaqueId}`).
//!
//! Guardrails per `docs/reviews/phase1-arch-review.md` §3:
//! - Uses Win32 `CredWriteW` / `CredReadW` / `CredDeleteW` / `CredEnumerateW` / `CredFree` directly
//!   (`CRED_TYPE_GENERIC` + `CRED_PERSIST_LOCAL_MACHINE`, never `ENTERPRISE`).
//! - Encodes `[version:u8 = 1][UTF-8 bytes]` with a hard cap of 2048 bytes in CredMan.
//! - Secrets exceeding 2048 bytes overflow automatically into `rex.db::secret_blobs` encrypted via
//!   user-scoped DPAPI (`CryptProtectData` with application + target-specific entropy).
//! - On `Unavailable` (e.g. Win32 1312 `ERROR_NO_SUCH_LOGON_SESSION`), retains secrets strictly in
//!   in-memory `Zeroizing<String>` for the current process run and NEVER writes plaintext to disk.
//! - Startup orphan garbage collection removes stale `RexWindows/v1/*` entries not referenced by DB.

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
const DPAPI_ENTROPY_PREFIX: &[u8] = b"RexWindows/v1/dpapi-entropy:";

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
    namespace_prefix: Arc<String>,
    volatile_fallback: Arc<RwLock<HashMap<String, Zeroizing<String>>>>,
    degraded_to_memory: Arc<AtomicBool>,
    #[cfg(test)]
    _test_cleanup: Option<Arc<TestCredentialCleanup>>,
}

#[cfg(test)]
struct TestCredentialCleanup(String);

#[cfg(test)]
impl Drop for TestCredentialCleanup {
    fn drop(&mut self) {
        if let Ok(targets) = platform::cred_enumerate(&format!("{}*", self.0)) {
            for target in targets {
                if target.starts_with(&self.0) {
                    let _ = platform::cred_delete(&target);
                }
            }
        }
    }
}

impl SecretStore {
    pub fn new(db: Db) -> Self {
        Self {
            db,
            namespace_prefix: Arc::new(SECRET_PREFIX.to_string()),
            volatile_fallback: Arc::new(RwLock::new(HashMap::new())),
            degraded_to_memory: Arc::new(AtomicBool::new(false)),
            #[cfg(test)]
            _test_cleanup: None,
        }
    }

    /// Create an isolated test store using a custom target prefix (never touches production entries).
    #[cfg(test)]
    pub fn new_with_test_prefix(db: Db, prefix: String) -> Self {
        assert!(prefix.starts_with("RexTest") || prefix.starts_with("RexWindowsTest-"));
        assert!(prefix.ends_with("/v1/") && !prefix.contains('*'));
        Self {
            db,
            _test_cleanup: Some(Arc::new(TestCredentialCleanup(prefix.clone()))),
            namespace_prefix: Arc::new(prefix),
            volatile_fallback: Arc::new(RwLock::new(HashMap::new())),
            degraded_to_memory: Arc::new(AtomicBool::new(false)),
        }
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

        if payload.len() <= MAX_CREDMAN_PAYLOAD_BYTES {
            let t_clone = target.clone();
            let comment = friendly_comment.to_string();
            let write_res = tokio::task::spawn_blocking(move || {
                platform::cred_write(&t_clone, &payload, &comment)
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
            let encrypted = tokio::task::spawn_blocking(move || {
                platform::dpapi_protect(&t_clone, &payload)
            })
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
                    let _ = tokio::task::spawn_blocking(move || platform::cred_delete(&t_del)).await;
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
        let cred_res = tokio::task::spawn_blocking(move || platform::cred_read(&t_clone))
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
        let plain = tokio::task::spawn_blocking(move || {
            platform::dpapi_unprotect(&t_unprotect, &cipher_blob)
        })
        .await
        .map_err(|_| SecretError::Os(0))??;

        decode_payload(&plain)
    }

    /// Delete a secret from CredMan, DPAPI overflow table, and volatile memory.
    pub async fn delete(&self, target_name: &str) -> Result<(), SecretError> {
        if let Ok(mut guard) = self.volatile_fallback.write() {
            guard.remove(target_name);
        }
        let t_clone = target_name.to_string();
        let res = tokio::task::spawn_blocking(move || platform::cred_delete(&t_clone))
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
        let cred_targets =
            tokio::task::spawn_blocking(move || platform::cred_enumerate(&filter))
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
                        let _ =
                            tokio::task::spawn_blocking(move || platform::cred_delete(&t_del))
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

#[cfg(target_os = "windows")]
mod platform {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::Mutex;

    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{
        GetLastError, LocalFree, ERROR_ACCESS_DENIED, ERROR_NOT_FOUND, ERROR_NO_SUCH_LOGON_SESSION,
        HLOCAL,
    };
    use windows::Win32::Security::Credentials::{
        CredDeleteW, CredEnumerateW, CredFree, CredReadW, CredWriteW, CREDENTIALW,
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    use zeroize::Zeroizing;

    use super::{SecretError, DPAPI_ENTROPY_PREFIX, MAX_CREDMAN_PAYLOAD_BYTES};

    /// Serialize Win32 Credential Manager vault operations within this process so concurrent
    /// `CredWriteW` / `CredReadW` / `CredDeleteW` / `CredEnumerateW` calls do not race on the
    /// per-user LSASS credential vault file.
    static CREDMAN_LOCK: Mutex<()> = Mutex::new(());

    fn to_wide_nul(s: &str) -> Vec<u16> {
        let mut v: Vec<u16> = s.encode_utf16().collect();
        v.push(0);
        v
    }

    fn map_win32_err(code: u32) -> SecretError {
        if code == ERROR_NOT_FOUND.0 {
            SecretError::NotFound
        } else if code == ERROR_NO_SUCH_LOGON_SESSION.0 || code == ERROR_ACCESS_DENIED.0 {
            SecretError::Unavailable(code)
        } else {
            SecretError::Os(code)
        }
    }

    fn last_err() -> SecretError {
        let code = unsafe { GetLastError().0 };
        map_win32_err(code)
    }

    pub fn cred_write(
        target_name: &str,
        payload: &[u8],
        friendly_comment: &str,
    ) -> Result<(), SecretError> {
        let _guard = CREDMAN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        if payload.len() > MAX_CREDMAN_PAYLOAD_BYTES {
            return Err(SecretError::TooLarge);
        }

        let mut target_w = to_wide_nul(target_name);
        let mut user_w = to_wide_nul("rex");
        let mut comment_w = to_wide_nul(friendly_comment);
        let mut blob = Zeroizing::new(payload.to_vec());

        let cred = CREDENTIALW {
            Flags: windows::Win32::Security::Credentials::CRED_FLAGS(0),
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target_w.as_mut_ptr()),
            Comment: if friendly_comment.is_empty() {
                PWSTR::null()
            } else {
                PWSTR(comment_w.as_mut_ptr())
            },
            LastWritten: Default::default(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: ptr::null_mut(),
            TargetAlias: PWSTR::null(),
            UserName: PWSTR(user_w.as_mut_ptr()),
        };

        let ok = unsafe { CredWriteW(&cred, 0) };
        if ok.is_err() {
            return Err(last_err());
        }
        Ok(())
    }

    pub fn cred_read(target_name: &str) -> Result<Zeroizing<Vec<u8>>, SecretError> {
        let _guard = CREDMAN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let target_w = to_wide_nul(target_name);
        let mut cred_ptr: *mut CREDENTIALW = ptr::null_mut();
        let res = unsafe {
            CredReadW(
                PCWSTR(target_w.as_ptr()),
                CRED_TYPE_GENERIC,
                None,
                &mut cred_ptr,
            )
        };
        if res.is_err() {
            return Err(last_err());
        }
        if cred_ptr.is_null() {
            return Err(SecretError::NotFound);
        }

        let bytes = unsafe {
            let cred = &*cred_ptr;
            let out = if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
                Zeroizing::new(Vec::new())
            } else {
                let slice =
                    std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
                Zeroizing::new(slice.to_vec())
            };
            CredFree(cred_ptr.cast::<c_void>());
            out
        };
        Ok(bytes)
    }

    pub fn cred_delete(target_name: &str) -> Result<(), SecretError> {
        let _guard = CREDMAN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let target_w = to_wide_nul(target_name);
        let res = unsafe { CredDeleteW(PCWSTR(target_w.as_ptr()), CRED_TYPE_GENERIC, None) };
        if res.is_err() {
            return Err(last_err());
        }
        Ok(())
    }

    pub fn cred_enumerate(filter: &str) -> Result<Vec<String>, SecretError> {
        let _guard = CREDMAN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let filter_w = to_wide_nul(filter);
        let mut count: u32 = 0;
        let mut creds_ptr: *mut *mut CREDENTIALW = ptr::null_mut();
        let res = unsafe {
            CredEnumerateW(
                PCWSTR(filter_w.as_ptr()),
                None,
                &mut count,
                &mut creds_ptr,
            )
        };
        if res.is_err() {
            return Err(last_err());
        }
        if creds_ptr.is_null() || count == 0 {
            return Ok(Vec::new());
        }

        let prefix_filter = filter.strip_suffix('*');
        let mut names = Vec::with_capacity(count as usize);
        unsafe {
            let list = std::slice::from_raw_parts(creds_ptr, count as usize);
            for &entry_ptr in list {
                if !entry_ptr.is_null() {
                    let entry = &*entry_ptr;
                    if !entry.TargetName.is_null() {
                        if let Ok(s) = entry.TargetName.to_string() {
                            if prefix_filter.is_none_or(|p| s.starts_with(p)) {
                                names.push(s);
                            }
                        }
                    }
                }
            }
            CredFree(creds_ptr.cast::<c_void>());
        }
        Ok(names)
    }

    fn build_entropy(target_name: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(DPAPI_ENTROPY_PREFIX.len() + target_name.len());
        out.extend_from_slice(DPAPI_ENTROPY_PREFIX);
        out.extend_from_slice(target_name.as_bytes());
        out
    }

    pub fn dpapi_protect(target_name: &str, plain: &[u8]) -> Result<Vec<u8>, SecretError> {
        let mut plain_copy = Zeroizing::new(plain.to_vec());
        let mut entropy_bytes = build_entropy(target_name);

        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: plain_copy.len() as u32,
            pbData: plain_copy.as_mut_ptr(),
        };
        let entropy_blob = CRYPT_INTEGER_BLOB {
            cbData: entropy_bytes.len() as u32,
            pbData: entropy_bytes.as_mut_ptr(),
        };
        let mut out_blob = CRYPT_INTEGER_BLOB::default();

        let res = unsafe {
            CryptProtectData(
                &in_blob,
                PCWSTR::null(),
                Some(&entropy_blob),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if res.is_err() {
            return Err(last_err());
        }

        let cipher = unsafe {
            let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
            let vec = slice.to_vec();
            let _ = LocalFree(Some(HLOCAL(out_blob.pbData.cast::<c_void>())));
            vec
        };
        Ok(cipher)
    }

    pub fn dpapi_unprotect(
        target_name: &str,
        cipher: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, SecretError> {
        let mut cipher_copy = cipher.to_vec();
        let mut entropy_bytes = build_entropy(target_name);

        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: cipher_copy.len() as u32,
            pbData: cipher_copy.as_mut_ptr(),
        };
        let entropy_blob = CRYPT_INTEGER_BLOB {
            cbData: entropy_bytes.len() as u32,
            pbData: entropy_bytes.as_mut_ptr(),
        };
        let mut out_blob = CRYPT_INTEGER_BLOB::default();

        let res = unsafe {
            CryptUnprotectData(
                &in_blob,
                None,
                Some(&entropy_blob),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if res.is_err() {
            return Err(last_err());
        }

        let plain = unsafe {
            let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
            let vec = Zeroizing::new(slice.to_vec());
            // Zero DPAPI output buffer before releasing it.
            ptr::write_bytes(out_blob.pbData, 0, out_blob.cbData as usize);
            let _ = LocalFree(Some(HLOCAL(out_blob.pbData.cast::<c_void>())));
            vec
        };
        Ok(plain)
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::SecretError;
    use zeroize::Zeroizing;

    pub fn cred_write(_: &str, _: &[u8], _: &str) -> Result<(), SecretError> {
        Err(SecretError::Unavailable(0))
    }
    pub fn cred_read(_: &str) -> Result<Zeroizing<Vec<u8>>, SecretError> {
        Err(SecretError::NotFound)
    }
    pub fn cred_delete(_: &str) -> Result<(), SecretError> {
        Ok(())
    }
    pub fn cred_enumerate(_: &str) -> Result<Vec<String>, SecretError> {
        Ok(Vec::new())
    }
    pub fn dpapi_protect(_: &str, _: &[u8]) -> Result<Vec<u8>, SecretError> {
        Err(SecretError::Unavailable(0))
    }
    pub fn dpapi_unprotect(_: &str, _: &[u8]) -> Result<Zeroizing<Vec<u8>>, SecretError> {
        Err(SecretError::Unavailable(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let p = std::env::temp_dir().join(format!(
                "rex-secret-test-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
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

    #[test]
    fn build_target_name_rejects_emails_and_hostnames() {
        assert_eq!(
            build_target_name(SecretKind::DrivembyPassword, "550e8400-e29b-41d4-a716-446655440000")
                .unwrap(),
            "RexWindows/v1/drivemby-password/550e8400-e29b-41d4-a716-446655440000"
        );
        assert!(build_target_name(SecretKind::DrivembyPassword, "user@example.com").is_err());
        assert!(build_target_name(SecretKind::SmbPassword, "nas.local").is_err());
        assert!(build_target_name(SecretKind::SmbPassword, "a/b").is_err());
    }

    #[cfg(target_os = "windows")]
    #[tokio::test]
    async fn credman_small_dpapi_large_and_orphan_cleanup_roundtrip() {
        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let test_prefix = format!("RexWindowsTest-{}/v1/", uuid::Uuid::new_v4().simple());
        let store = SecretStore::new_with_test_prefix(db.clone(), test_prefix);

        // 1. Small secret (<= 2048B) -> CredMan
        let small_id = uuid::Uuid::new_v4().to_string();
        let small_val = Zeroizing::new("A".repeat(MAX_CREDMAN_PAYLOAD_BYTES - 1));
        let small_ref = store
            .put(SecretKind::DrivembyPassword, &small_id, small_val.clone(), "Test Catalog")
            .await
            .unwrap();
        let got_small = store.get(&small_ref).await.unwrap();
        assert_eq!(got_small.as_str(), small_val.as_str());
        assert_eq!(platform::cred_read(&small_ref).unwrap().len(), MAX_CREDMAN_PAYLOAD_BYTES);

        // 2. Large secret (> 2048B) -> DPAPI overflow in `secret_blobs`
        let large_id = uuid::Uuid::new_v4().to_string();
        let large_val = Zeroizing::new("J".repeat(MAX_CREDMAN_PAYLOAD_BYTES));
        let large_ref = store
            .put(SecretKind::Pan115Refresh, &large_id, large_val.clone(), "Large Token")
            .await
            .unwrap();
        let got_large = store.get(&large_ref).await.unwrap();
        assert_eq!(got_large.as_str(), large_val.as_str());
        assert!(matches!(platform::cred_read(&large_ref), Err(SecretError::NotFound)));

        let orphan_ref = store
            .put(SecretKind::SmbPassword, &uuid::Uuid::new_v4().to_string(),
                Zeroizing::new("test orphan".into()), "Test orphan")
            .await
            .unwrap();

        // Verify DPAPI row exists in DB when not degraded to memory
        if !store.is_degraded_to_memory() {
            let count: i64 = db
                .read({
                    let lr = large_ref.clone();
                    move |conn| {
                        conn.query_row(
                            "SELECT COUNT(*) FROM secret_blobs WHERE target_name = ?1",
                            [&lr],
                            |r| r.get(0),
                        )
                        .map_err(map_sqlite_err)
                    }
                })
                .await
                .unwrap();
            assert_eq!(count, 1);
        }

        // 3. Orphan cleanup keeps `small_ref`, removes `large_ref`
        let removed = store
            .cleanup_orphans(std::slice::from_ref(&small_ref))
            .await
            .unwrap();
        assert_eq!(removed, 2);
        assert!(matches!(store.get(&large_ref).await, Err(SecretError::NotFound)));
        assert!(matches!(store.get(&orphan_ref).await, Err(SecretError::NotFound)));
        assert_eq!(store.get(&small_ref).await.unwrap().as_str(), small_val.as_str());

        // Clean up the remaining test credential from Windows CredMan.
        store.delete(&small_ref).await.unwrap();
        assert!(matches!(store.get(&small_ref).await, Err(SecretError::NotFound)));

        db.close().await;
    }
}
