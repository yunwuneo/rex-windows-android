pub use rex_core::sources::smb::*;

#[cfg(windows)]
pub(crate) fn install_platform() {
    use crate::error::{AppError, AppResult};
    use std::{fs::File, path::PathBuf, time::UNIX_EPOCH};
    use tracing::warn;
    use zeroize::Zeroizing;
    fn eq_ordinal_ignore_case(a: &str, b: &str) -> bool {
        use windows::Win32::Globalization::{CompareStringOrdinal, CSTR_EQUAL};
        let aw: Vec<u16> = a.encode_utf16().collect();
        let bw: Vec<u16> = b.encode_utf16().collect();
        let cmp = unsafe { CompareStringOrdinal(&aw, &bw, true) };
        cmp == CSTR_EQUAL
    }

    fn open_and_verify_containment(
        unc_path: &PathBuf,
        expected_host_norm: &str,
        expected_share_norm: &str,
        root_segments: &[String],
        max_size: Option<u64>,
    ) -> AppResult<(File, u64, i64)> {
        use std::os::windows::ffi::OsStrExt;
        use std::os::windows::fs::MetadataExt;
        use std::os::windows::io::AsRawHandle;
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::Storage::FileSystem::{
            GetFileAttributesW, GetFinalPathNameByHandleW, FILE_ATTRIBUTE_DIRECTORY,
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_NAME_NORMALIZED, GETFINALPATHNAMEBYHANDLE_FLAGS,
            INVALID_FILE_ATTRIBUTES, VOLUME_NAME_DOS,
        };

        let mut wide: Vec<u16> = unc_path.as_os_str().encode_wide().collect();
        wide.push(0);
        let attrs = unsafe { GetFileAttributesW(PCWSTR(wide.as_ptr())) };
        if attrs == INVALID_FILE_ATTRIBUTES {
            let err = std::io::Error::last_os_error();
            return Err(map_smb_io_error(&err));
        }
        if (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0 {
            return Err(AppError::non_retryable(
                "smb.reparsePointRejected",
                "Symlinks and reparse points are rejected for SMB media files",
            ));
        }
        if (attrs & FILE_ATTRIBUTE_DIRECTORY.0) != 0 {
            return Err(AppError::invalid_arg(
                "SMB target is a directory, not a file",
            ));
        }

        let file = File::open(unc_path).map_err(|e| map_smb_io_error(&e))?;
        let meta = file.metadata().map_err(|e| map_smb_io_error(&e))?;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0 {
            return Err(AppError::non_retryable(
                "smb.reparsePointRejected",
                "Symlinks and reparse points are rejected for SMB media files",
            ));
        }
        let size = meta.len();
        if let Some(limit) = max_size {
            if size > limit {
                return Err(AppError::non_retryable(
                    "smb.fileTooLarge",
                    format!("File size {size} exceeds maximum allowed {limit} bytes"),
                ));
            }
        }

        let handle = HANDLE(file.as_raw_handle());
        let flags = GETFINALPATHNAMEBYHANDLE_FLAGS(FILE_NAME_NORMALIZED.0 | VOLUME_NAME_DOS.0);
        let needed = unsafe { GetFinalPathNameByHandleW(handle, &mut [], flags) };
        if needed == 0 {
            let err = std::io::Error::last_os_error();
            return Err(map_smb_io_error(&err));
        }
        let mut buf = vec![0u16; needed as usize + 1];
        let written = unsafe { GetFinalPathNameByHandleW(handle, &mut buf, flags) };
        if written == 0 || written as usize >= buf.len() {
            let err = std::io::Error::last_os_error();
            return Err(map_smb_io_error(&err));
        }
        let final_path = String::from_utf16_lossy(&buf[..written as usize]);
        verify_final_path_within_share(
            &final_path,
            expected_host_norm,
            expected_share_norm,
            root_segments,
        )?;

        let mtime_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        Ok((file, size, mtime_ms))
    }

    fn wnet_add_connection(
        remote_name: &str,
        auth_mode: &str,
        user_name: Option<&str>,
        domain: Option<&str>,
        password: Option<Zeroizing<String>>,
    ) -> AppResult<bool> {
        use windows::core::{PCWSTR, PWSTR};
        use windows::Win32::Foundation::{ERROR_ALREADY_ASSIGNED, ERROR_SUCCESS};
        use windows::Win32::NetworkManagement::WNet::{
            WNetAddConnection2W, WNetGetLastErrorW, CONNECT_TEMPORARY, NETRESOURCEW,
            RESOURCETYPE_DISK,
        };

        let mut remote_w: Vec<u16> = remote_name.encode_utf16().collect();
        remote_w.push(0);

        let net_res = NETRESOURCEW {
            dwType: RESOURCETYPE_DISK,
            lpLocalName: PWSTR::null(),
            lpRemoteName: PWSTR(remote_w.as_mut_ptr()),
            lpProvider: PWSTR::null(),
            ..Default::default()
        };

        let (user_w, pass_w): (Option<Vec<u16>>, Option<Zeroizing<Vec<u16>>>) = match auth_mode {
            "system" => (None, None),
            "guest" => {
                let mut u: Vec<u16> = "Guest".encode_utf16().collect();
                u.push(0);
                let p = Zeroizing::new(vec![0u16]);
                (Some(u), Some(p))
            }
            "password" => {
                let combined_user = match (
                    domain.map(str::trim).filter(|s| !s.is_empty()),
                    user_name.map(str::trim).filter(|s| !s.is_empty()),
                ) {
                    (Some(d), Some(u)) => Some(format!(r"{d}\{u}")),
                    (None, Some(u)) => Some(u.to_string()),
                    _ => None,
                };
                let u_w = combined_user.map(|u| {
                    let mut v: Vec<u16> = u.encode_utf16().collect();
                    v.push(0);
                    v
                });
                let p_w = password.map(|pw| {
                    let mut v: Vec<u16> = pw.encode_utf16().collect();
                    v.push(0);
                    Zeroizing::new(v)
                });
                (u_w, p_w)
            }
            other => {
                return Err(AppError::invalid_arg(format!(
                    "Unsupported SMB auth_mode '{other}'"
                )));
            }
        };

        let user_pcw = user_w
            .as_ref()
            .map(|v| PCWSTR(v.as_ptr()))
            .unwrap_or(PCWSTR::null());
        let pass_pcw = pass_w
            .as_ref()
            .map(|v| PCWSTR(v.as_ptr()))
            .unwrap_or(PCWSTR::null());

        let rc = unsafe { WNetAddConnection2W(&net_res, pass_pcw, user_pcw, CONNECT_TEMPORARY) };

        // Explicitly drop zeroizing password buffer immediately after API call.
        drop(pass_w);

        if rc == ERROR_SUCCESS {
            return Ok(true);
        }
        if rc == ERROR_ALREADY_ASSIGNED {
            // Session already existed (not created by us; do not cancel it on exit).
            return Ok(false);
        }

        let extended = if rc.0 == 1208 {
            let mut ext_code: u32 = 0;
            let mut err_buf = vec![0u16; 512];
            let mut name_buf = vec![0u16; 128];
            let _ = unsafe { WNetGetLastErrorW(&mut ext_code, &mut err_buf, &mut name_buf) };
            let err_str = utf16_nul_to_string(&err_buf);
            let prov_str = utf16_nul_to_string(&name_buf);
            Some(format!(
                "Extended SMB error ({ext_code}) from {prov_str}: {err_str}"
            ))
        } else {
            None
        };

        Err(map_win32_smb_error(rc.0, extended))
    }

    fn utf16_nul_to_string(buf: &[u16]) -> String {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }

    fn wnet_cancel_connection(remote_name: &str) {
        use windows::core::PCWSTR;
        use windows::Win32::NetworkManagement::WNet::{WNetCancelConnection2W, NET_CONNECT_FLAGS};
        let mut remote_w: Vec<u16> = remote_name.encode_utf16().collect();
        remote_w.push(0);
        let rc = unsafe {
            WNetCancelConnection2W(PCWSTR(remote_w.as_ptr()), NET_CONNECT_FLAGS(0), false)
        };
        if rc.0 != 0 {
            warn!(remote = %remote_name, code = rc.0, "WNetCancelConnection2W returned non-zero");
        }
    }

    set_smb_platform(SmbPlatform {
        ordinal_eq: eq_ordinal_ignore_case,
        open_file: open_and_verify_containment,
        verify_dir: super::raw_files::verify_smb_dir_windows,
        connect: wnet_add_connection,
        disconnect: wnet_cancel_connection,
    });
}
