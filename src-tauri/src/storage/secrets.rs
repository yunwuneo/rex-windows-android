//! Desktop credential backend using Windows Credential Manager and user-scoped DPAPI.

use crate::storage::db::Db;
pub use rex_core::storage::secrets::*;
use std::sync::Arc;
use zeroize::Zeroizing;

pub fn open_windows_store(db: Db) -> SecretStore {
    SecretStore::with_backend(db, Arc::new(WindowsSecretBackend))
}

#[cfg(test)]
pub fn test_store(db: Db, prefix: String) -> SecretStore {
    SecretStore::with_test_backend(db, prefix, Arc::new(WindowsSecretBackend))
}

struct WindowsSecretBackend;
impl PlatformSecretBackend for WindowsSecretBackend {
    fn namespace(&self) -> &'static str {
        SECRET_PREFIX
    }
    fn external_capacity(&self) -> Option<usize> {
        Some(MAX_CREDMAN_PAYLOAD_BYTES)
    }
    fn write_external(&self, name: &str, plain: &[u8], comment: &str) -> Result<(), SecretError> {
        platform::cred_write(name, plain, comment)
    }
    fn read_external(&self, name: &str) -> Result<Zeroizing<Vec<u8>>, SecretError> {
        platform::cred_read(name)
    }
    fn delete_external(&self, name: &str) -> Result<(), SecretError> {
        platform::cred_delete(name)
    }
    fn enumerate_external(&self, filter: &str) -> Result<Vec<String>, SecretError> {
        platform::cred_enumerate(filter)
    }
    fn encrypt(&self, name: &str, plain: &[u8]) -> Result<Vec<u8>, SecretError> {
        platform::dpapi_protect(name, plain)
    }
    fn decrypt(&self, name: &str, cipher: &[u8]) -> Result<Zeroizing<Vec<u8>>, SecretError> {
        platform::dpapi_unprotect(name, cipher)
    }
}
const DPAPI_ENTROPY_PREFIX: &[u8] = b"RexWindows/v1/dpapi-entropy:";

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
                let slice = std::slice::from_raw_parts(
                    cred.CredentialBlob,
                    cred.CredentialBlobSize as usize,
                );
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
        let res =
            unsafe { CredEnumerateW(PCWSTR(filter_w.as_ptr()), None, &mut count, &mut creds_ptr) };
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
    use crate::storage::db::map_sqlite_err;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;
    use std::sync::atomic::Ordering;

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
            build_target_name(
                SecretKind::DrivembyPassword,
                "550e8400-e29b-41d4-a716-446655440000"
            )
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
        let store = super::test_store(db.clone(), test_prefix);

        // 1. Small secret (<= 2048B) -> CredMan
        let small_id = uuid::Uuid::new_v4().to_string();
        let small_val = Zeroizing::new("A".repeat(MAX_CREDMAN_PAYLOAD_BYTES - 1));
        let small_ref = store
            .put(
                SecretKind::DrivembyPassword,
                &small_id,
                small_val.clone(),
                "Test Catalog",
            )
            .await
            .unwrap();
        let got_small = store.get(&small_ref).await.unwrap();
        assert_eq!(got_small.as_str(), small_val.as_str());
        assert_eq!(
            platform::cred_read(&small_ref).unwrap().len(),
            MAX_CREDMAN_PAYLOAD_BYTES
        );

        // 2. Large secret (> 2048B) -> DPAPI overflow in `secret_blobs`
        let large_id = uuid::Uuid::new_v4().to_string();
        let large_val = Zeroizing::new("J".repeat(MAX_CREDMAN_PAYLOAD_BYTES));
        let large_ref = store
            .put(
                SecretKind::Pan115Refresh,
                &large_id,
                large_val.clone(),
                "Large Token",
            )
            .await
            .unwrap();
        let got_large = store.get(&large_ref).await.unwrap();
        assert_eq!(got_large.as_str(), large_val.as_str());
        assert!(matches!(
            platform::cred_read(&large_ref),
            Err(SecretError::NotFound)
        ));

        let orphan_ref = store
            .put(
                SecretKind::SmbPassword,
                &uuid::Uuid::new_v4().to_string(),
                Zeroizing::new("test orphan".into()),
                "Test orphan",
            )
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
        assert!(matches!(
            store.get(&large_ref).await,
            Err(SecretError::NotFound)
        ));
        assert!(matches!(
            store.get(&orphan_ref).await,
            Err(SecretError::NotFound)
        ));
        assert_eq!(
            store.get(&small_ref).await.unwrap().as_str(),
            small_val.as_str()
        );

        // Clean up the remaining test credential from Windows CredMan.
        store.delete(&small_ref).await.unwrap();
        assert!(matches!(
            store.get(&small_ref).await,
            Err(SecretError::NotFound)
        ));

        db.close().await;
    }
}
