//! Safe dynamic loading and C ABI bindings for `libmpv-2.dll` (API v2.x).
//!
//! Guardrails enforced per `docs/reviews/phase0-arch-review.md` §2:
//! - Loads `libmpv-2.dll` via `Library::load_with_flags` with an absolute path and
//!   `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS`.
//! - Stores the loaded API table in a `OnceLock<&'static MpvApi>` and intentionally
//!   never unloads the DLL (preventing crashes while mpv worker threads are active).
//! - Resolves all required symbols upfront and verifies `mpv_client_api_version()` major == 2.
//! - Rejects interior NUL bytes in all `CString` conversions (never panics/unwraps).
//! - Sets `http-header-fields` via `MPV_FORMAT_NODE` (`MPV_FORMAT_NODE_ARRAY`) and rejects
//!   CR/LF in header keys/values to prevent header injection.
//! - Resets `user-agent`, `referrer`, and `http-header-fields` on every load to prevent
//!   cross-host credential leaks.
//! - Sanitizes URLs, query tokens, `Authorization`, and `Cookie` values before logging.

use std::ffi::{c_char, c_double, c_int, c_ulong, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Mutex, OnceLock};

use libloading::Library;
use serde_json::{Map as JsonMap, Number as JsonNumber, Value as JsonValue};
use thiserror::Error;
use tracing::{info, warn};

/// Expected `libmpv` client API major version (`mpv_client_api_version() >> 16`).
pub const EXPECTED_MPV_API_MAJOR: u32 = 2;

/// Minimum `libmpv` client API minor version required for 4-argument `loadfile`
/// (`url`, `flags`, `index`, `options` map — introduced in mpv 0.38 / API 2.3).
/// Bundled DLL (`shinchiro` 20261204) reports API 2.7.
pub const MIN_MPV_API_MINOR: u32 = 3;

/// `mpv_format` constants (matching `mpv/client.h` API 2.x).
pub const MPV_FORMAT_NONE: c_int = 0;
pub const MPV_FORMAT_STRING: c_int = 1;
pub const MPV_FORMAT_OSD_STRING: c_int = 2;
pub const MPV_FORMAT_FLAG: c_int = 3;
pub const MPV_FORMAT_INT64: c_int = 4;
pub const MPV_FORMAT_DOUBLE: c_int = 5;
pub const MPV_FORMAT_NODE: c_int = 6;
pub const MPV_FORMAT_NODE_ARRAY: c_int = 7;
pub const MPV_FORMAT_NODE_MAP: c_int = 8;
pub const MPV_FORMAT_BYTE_ARRAY: c_int = 9;

/// Non-contiguous `mpv_event_id` constants (matching `mpv/client.h` API 2.x).
pub const MPV_EVENT_NONE: c_int = 0;
pub const MPV_EVENT_SHUTDOWN: c_int = 1;
pub const MPV_EVENT_LOG_MESSAGE: c_int = 2;
pub const MPV_EVENT_GET_PROPERTY_REPLY: c_int = 3;
pub const MPV_EVENT_SET_PROPERTY_REPLY: c_int = 4;
pub const MPV_EVENT_COMMAND_REPLY: c_int = 5;
pub const MPV_EVENT_START_FILE: c_int = 6;
pub const MPV_EVENT_END_FILE: c_int = 7;
pub const MPV_EVENT_FILE_LOADED: c_int = 8;
pub const MPV_EVENT_IDLE: c_int = 11;
pub const MPV_EVENT_TICK: c_int = 14;
pub const MPV_EVENT_CLIENT_MESSAGE: c_int = 16;
pub const MPV_EVENT_VIDEO_RECONFIG: c_int = 17;
pub const MPV_EVENT_AUDIO_RECONFIG: c_int = 18;
pub const MPV_EVENT_SEEK: c_int = 20;
pub const MPV_EVENT_PLAYBACK_RESTART: c_int = 21;
pub const MPV_EVENT_PROPERTY_CHANGE: c_int = 22;
pub const MPV_EVENT_QUEUE_OVERFLOW: c_int = 24;
pub const MPV_EVENT_HOOK: c_int = 25;

/// `mpv_end_file_reason` constants (matching `mpv/client.h` API 2.x).
pub const MPV_END_FILE_REASON_EOF: c_int = 0;
pub const MPV_END_FILE_REASON_STOP: c_int = 2;
pub const MPV_END_FILE_REASON_QUIT: c_int = 3;
pub const MPV_END_FILE_REASON_ERROR: c_int = 4;
pub const MPV_END_FILE_REASON_REDIRECT: c_int = 5;

/// Common `mpv_error` codes.
pub const MPV_ERROR_PROPERTY_UNAVAILABLE: c_int = -10;

/// Opaque libmpv client handle.
#[repr(C)]
pub struct MpvHandle {
    _private: [u8; 0],
}

#[repr(C)]
pub struct MpvByteArray {
    pub data: *mut c_void,
    pub size: usize,
}

#[repr(C)]
pub struct MpvNodeList {
    pub num: c_int,
    pub values: *mut MpvNode,
    pub keys: *mut *mut c_char,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub union MpvNodeUnion {
    pub string: *mut c_char,
    pub flag: c_int,
    pub int64: i64,
    pub double_: c_double,
    pub list: *mut MpvNodeList,
    pub ba: *mut MpvByteArray,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct MpvNode {
    pub u: MpvNodeUnion,
    pub format: c_int,
}

impl Default for MpvNode {
    fn default() -> Self {
        Self {
            u: MpvNodeUnion { int64: 0 },
            format: MPV_FORMAT_NONE,
        }
    }
}

#[repr(C)]
pub struct MpvEvent {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct MpvEventProperty {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct MpvEventLogMessage {
    pub prefix: *const c_char,
    pub level: *const c_char,
    pub text: *const c_char,
    pub log_level: c_int,
}

#[repr(C)]
pub struct MpvEventStartFile {
    pub playlist_entry_id: i64,
}

#[repr(C)]
pub struct MpvEventEndFile {
    pub reason: c_int,
    pub error: c_int,
    pub playlist_entry_id: i64,
    pub playlist_insert_id: i64,
    pub playlist_insert_num_entries: c_int,
}

#[repr(C)]
pub struct MpvEventCommand {
    pub result: MpvNode,
}

/// Errors produced by `libmpv` loading, validation, and FFI calls.
#[derive(Debug, Error)]
pub enum MpvError {
    #[error("libmpv-2.dll not found in any search path: {searched:?}")]
    DllNotFound { searched: Vec<PathBuf> },

    #[error("REX_LIBMPV_PATH must be an absolute path, got: {0}")]
    RelativeDllPath(PathBuf),

    #[error("Failed to load libmpv-2.dll from '{path}': {reason}")]
    DllLoadFailed { path: PathBuf, reason: String },

    #[error("libmpv-2.dll is missing required symbol '{symbol}': {reason}")]
    MissingSymbol {
        symbol: &'static str,
        reason: String,
    },

    #[error(
        "Incompatible libmpv client API version {found_major}.{found_minor} (expected {expected_major}.>={min_minor})"
    )]
    IncompatibleApiVersion {
        found_major: u32,
        found_minor: u32,
        expected_major: u32,
        min_minor: u32,
    },

    #[error("mpv_create() returned null")]
    CreateFailed,

    #[error("libmpv error in {context} (code {code}): {message}")]
    MpvCode {
        context: &'static str,
        code: c_int,
        message: String,
    },

    #[error("Input field '{field}' contains an interior NUL byte")]
    InteriorNul { field: &'static str },

    #[error("Invalid HTTP header: {reason}")]
    InvalidHeader { reason: String },

    #[error("Media path contains invalid UTF-8")]
    InvalidUtf8Path,

    #[error("libmpv loadfile returned no playlist entry ID")]
    MissingPlaylistEntry,
}

// Raw C function pointer signatures for libmpv.
type FnClientApiVersion = unsafe extern "C" fn() -> c_ulong;
type FnCreate = unsafe extern "C" fn() -> *mut MpvHandle;
type FnInitialize = unsafe extern "C" fn(*mut MpvHandle) -> c_int;
type FnSetOption = unsafe extern "C" fn(*mut MpvHandle, *const c_char, c_int, *mut c_void) -> c_int;
type FnSetOptionString =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
type FnSetProperty =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, c_int, *mut c_void) -> c_int;
type FnSetPropertyString =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
type FnGetProperty =
    unsafe extern "C" fn(*mut MpvHandle, *const c_char, c_int, *mut c_void) -> c_int;
type FnGetPropertyString = unsafe extern "C" fn(*mut MpvHandle, *const c_char) -> *mut c_char;
type FnObserveProperty = unsafe extern "C" fn(*mut MpvHandle, u64, *const c_char, c_int) -> c_int;
type FnCommand = unsafe extern "C" fn(*mut MpvHandle, *const *const c_char) -> c_int;
type FnCommandNode = unsafe extern "C" fn(*mut MpvHandle, *mut MpvNode, *mut MpvNode) -> c_int;
type FnCommandAsync = unsafe extern "C" fn(*mut MpvHandle, u64, *const *const c_char) -> c_int;
type FnWaitEvent = unsafe extern "C" fn(*mut MpvHandle, c_double) -> *const MpvEvent;
type FnWakeup = unsafe extern "C" fn(*mut MpvHandle);
type FnTerminateDestroy = unsafe extern "C" fn(*mut MpvHandle);
type FnFree = unsafe extern "C" fn(*mut c_void);
type FnFreeNodeContents = unsafe extern "C" fn(*mut MpvNode);
type FnErrorString = unsafe extern "C" fn(c_int) -> *const c_char;
type FnRequestLogMessages = unsafe extern "C" fn(*mut MpvHandle, *const c_char) -> c_int;

/// Dynamically loaded `libmpv-2.dll` function table.
///
/// The backing `Library` is stored inside a process-lifetime leaked allocation
/// so `FreeLibrary` is never called while mpv internal threads might still run.
pub struct MpvApi {
    _library: Library,
    loaded_path: PathBuf,
    api_major: u32,
    api_minor: u32,
    mpv_client_api_version: FnClientApiVersion,
    mpv_create: FnCreate,
    mpv_initialize: FnInitialize,
    mpv_set_option: FnSetOption,
    mpv_set_option_string: FnSetOptionString,
    mpv_set_property: FnSetProperty,
    mpv_set_property_string: FnSetPropertyString,
    mpv_get_property: FnGetProperty,
    mpv_get_property_string: FnGetPropertyString,
    mpv_observe_property: FnObserveProperty,
    mpv_command: FnCommand,
    mpv_command_node: FnCommandNode,
    mpv_command_async: FnCommandAsync,
    mpv_wait_event: FnWaitEvent,
    mpv_wakeup: FnWakeup,
    mpv_terminate_destroy: FnTerminateDestroy,
    mpv_free: FnFree,
    mpv_free_node_contents: FnFreeNodeContents,
    mpv_error_string: FnErrorString,
    mpv_request_log_messages: FnRequestLogMessages,
}

// SAFETY: All function pointers live for `'static` in a never-unloaded DLL and are safe to share.
unsafe impl Send for MpvApi {}
unsafe impl Sync for MpvApi {}

static MPV_API_CELL: OnceLock<&'static MpvApi> = OnceLock::new();
static MPV_API_LOAD_LOCK: Mutex<()> = Mutex::new(());

/// Convert a Rust `&str` to `CString`, returning `MpvError::InteriorNul` instead of panicking.
pub fn to_cstring(field: &'static str, value: &str) -> Result<CString, MpvError> {
    CString::new(value).map_err(|_| MpvError::InteriorNul { field })
}

/// Reject CR, LF, or NUL in single-line header values (`user-agent`, `referrer`, etc.).
pub fn validate_single_line_value(field: &'static str, value: &str) -> Result<(), MpvError> {
    if value.contains('\0') {
        return Err(MpvError::InteriorNul { field });
    }
    if value.contains('\r') || value.contains('\n') {
        return Err(MpvError::InvalidHeader {
            reason: format!("field '{field}' contains CR/LF control characters"),
        });
    }
    Ok(())
}

/// Validate an HTTP header `(key, value)` pair against CR/LF/NUL injection and return `"Key: Value"`.
pub fn validate_header_pair(key: &str, value: &str) -> Result<String, MpvError> {
    let trimmed_key = key.trim();
    if trimmed_key.is_empty() {
        return Err(MpvError::InvalidHeader {
            reason: "header name cannot be empty".to_string(),
        });
    }
    if trimmed_key.contains('\0') || value.contains('\0') {
        return Err(MpvError::InteriorNul {
            field: "http-header-fields",
        });
    }
    if trimmed_key
        .chars()
        .any(|c| c == '\r' || c == '\n' || c == ':' || c.is_whitespace() || c.is_control())
    {
        return Err(MpvError::InvalidHeader {
            reason: format!("header name '{trimmed_key}' contains illegal characters"),
        });
    }
    if value.contains('\r') || value.contains('\n') {
        return Err(MpvError::InvalidHeader {
            reason: format!("header '{trimmed_key}' value contains CR/LF control characters"),
        });
    }
    Ok(format!("{trimmed_key}: {value}"))
}

/// Resolve candidate absolute paths for `libmpv-2.dll` according to priority order:
/// 1) `REX_LIBMPV_PATH` (must be absolute if set)
/// 2) Tauri `resource_dir()/resources/libmpv-2.dll` or `resource_dir()/libmpv-2.dll`
/// 3) Dev fallback `CARGO_MANIFEST_DIR/resources/libmpv-2.dll`
/// 4) Current executable sibling `libmpv-2.dll` (or `resources/libmpv-2.dll`)
pub fn resolve_libmpv_path(resource_dir: Option<&Path>) -> Result<PathBuf, MpvError> {
    let mut searched = Vec::new();

    // Priority 1: Explicit environment variable (must be absolute to prevent DLL hijacking).
    if let Ok(env_val) = std::env::var("REX_LIBMPV_PATH") {
        let trimmed = env_val.trim();
        if !trimmed.is_empty() {
            let env_path = PathBuf::from(trimmed);
            if !env_path.is_absolute() {
                return Err(MpvError::RelativeDllPath(env_path));
            }
            if env_path.is_file() {
                return Ok(env_path);
            }
            searched.push(env_path);
        }
    }

    // Priority 2: Tauri resource directory.
    if let Some(res_dir) = resource_dir {
        for rel in ["resources/libmpv-2.dll", "libmpv-2.dll"] {
            let candidate = res_dir.join(rel);
            if candidate.is_file() {
                return Ok(canonicalize_or_keep(candidate));
            }
            searched.push(candidate);
        }
    }

    #[cfg(any(debug_assertions, test))]
    {
        // Priority 3: Development fallback relative to CARGO_MANIFEST_DIR.
        let manifest_candidate = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("libmpv-2.dll");
        if manifest_candidate.is_file() {
            return Ok(canonicalize_or_keep(manifest_candidate));
        }
        searched.push(manifest_candidate);
    }

    // Priority 4: Executable sibling directory.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for rel in ["libmpv-2.dll", "resources/libmpv-2.dll"] {
                let candidate = dir.join(rel);
                if candidate.is_file() {
                    return Ok(canonicalize_or_keep(candidate));
                }
                searched.push(candidate);
            }
        }
    }

    Err(MpvError::DllNotFound { searched })
}

fn canonicalize_or_keep(path: PathBuf) -> PathBuf {
    // Strip extended-length verbatim prefix if canonicalize adds `\\?\`, while keeping absolute path.
    match path.canonicalize() {
        Ok(canon) => {
            #[cfg(windows)]
            {
                if let Some(s) = canon.to_str() {
                    if let Some(stripped) = s.strip_prefix(r"\\?\") {
                        if !stripped.starts_with("UNC\\") {
                            return PathBuf::from(stripped);
                        }
                    }
                }
            }
            canon
        }
        Err(_) => path,
    }
}

unsafe fn load_symbol<T: Copy>(
    lib: &Library,
    name: &'static [u8],
    display: &'static str,
) -> Result<T, MpvError> {
    lib.get::<T>(name)
        .map(|sym| *sym)
        .map_err(|err| MpvError::MissingSymbol {
            symbol: display,
            reason: err.to_string(),
        })
}

fn load_library_safe(abs_path: &Path) -> Result<Library, MpvError> {
    if !abs_path.is_absolute() {
        return Err(MpvError::RelativeDllPath(abs_path.to_path_buf()));
    }

    #[cfg(windows)]
    {
        use libloading::os::windows::{
            Library as WinLibrary, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR,
        };
        let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS;
        let win_lib = unsafe { WinLibrary::load_with_flags(abs_path, flags) }.map_err(|err| {
            MpvError::DllLoadFailed {
                path: abs_path.to_path_buf(),
                reason: err.to_string(),
            }
        })?;
        Ok(Library::from(win_lib))
    }

    #[cfg(not(windows))]
    {
        unsafe { Library::new(abs_path) }.map_err(|err| MpvError::DllLoadFailed {
            path: abs_path.to_path_buf(),
            reason: err.to_string(),
        })
    }
}

/// Reference/playlist access policy passed as file-local options to libmpv `loadfile`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferencePolicy {
    /// Local user-chosen files (`MediaOrigin::UserProvided`).
    AllowAll,
    /// Untrusted remote / SMB / direct origins: block all external references and unsafe playlists.
    BlockAll,
    /// Controlled `PluginMediaProxy` origin: allow FFmpeg/HLS demuxer to follow Rust-rewritten
    /// loopback HTTP segment/sub-playlist/AES-key URIs while locking lavf to `http,tcp,crypto,hls`
    /// and keeping `load-unsafe-playlists=no`.
    PluginProxyHls,
}

impl MpvApi {
    /// Load `libmpv-2.dll` (or return the cached process-global instance).
    pub fn load(resource_dir: Option<&Path>) -> Result<&'static Self, MpvError> {
        if let Some(api) = MPV_API_CELL.get() {
            return Ok(api);
        }

        let _guard = MPV_API_LOAD_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(api) = MPV_API_CELL.get() {
            return Ok(api);
        }

        let dll_path = resolve_libmpv_path(resource_dir)?;
        let api = Self::load_uncached(&dll_path)?;
        let leaked: &'static Self = Box::leak(Box::new(api));
        let _ = MPV_API_CELL.set(leaked);
        Ok(leaked)
    }

    /// Load and validate all symbols from a specific absolute DLL path without touching the cache
    /// unless the global cache is empty.
    fn load_uncached(abs_path: &Path) -> Result<Self, MpvError> {
        let lib = load_library_safe(abs_path)?;

        // Resolve required symbols upfront.
        let api = unsafe {
            let mpv_client_api_version: FnClientApiVersion =
                load_symbol(&lib, b"mpv_client_api_version\0", "mpv_client_api_version")?;
            let raw_ver = mpv_client_api_version();
            let api_major = ((raw_ver >> 16) & 0xFFFF) as u32;
            let api_minor = (raw_ver & 0xFFFF) as u32;

            if api_major != EXPECTED_MPV_API_MAJOR || api_minor < MIN_MPV_API_MINOR {
                return Err(MpvError::IncompatibleApiVersion {
                    found_major: api_major,
                    found_minor: api_minor,
                    expected_major: EXPECTED_MPV_API_MAJOR,
                    min_minor: MIN_MPV_API_MINOR,
                });
            }

            let mpv_create: FnCreate = load_symbol(&lib, b"mpv_create\0", "mpv_create")?;
            let mpv_initialize: FnInitialize =
                load_symbol(&lib, b"mpv_initialize\0", "mpv_initialize")?;
            let mpv_set_option: FnSetOption =
                load_symbol(&lib, b"mpv_set_option\0", "mpv_set_option")?;
            let mpv_set_option_string: FnSetOptionString =
                load_symbol(&lib, b"mpv_set_option_string\0", "mpv_set_option_string")?;
            let mpv_set_property: FnSetProperty =
                load_symbol(&lib, b"mpv_set_property\0", "mpv_set_property")?;
            let mpv_set_property_string: FnSetPropertyString = load_symbol(
                &lib,
                b"mpv_set_property_string\0",
                "mpv_set_property_string",
            )?;
            let mpv_get_property: FnGetProperty =
                load_symbol(&lib, b"mpv_get_property\0", "mpv_get_property")?;
            let mpv_get_property_string: FnGetPropertyString = load_symbol(
                &lib,
                b"mpv_get_property_string\0",
                "mpv_get_property_string",
            )?;
            let mpv_observe_property: FnObserveProperty =
                load_symbol(&lib, b"mpv_observe_property\0", "mpv_observe_property")?;
            let mpv_command: FnCommand = load_symbol(&lib, b"mpv_command\0", "mpv_command")?;
            let mpv_command_node: FnCommandNode =
                load_symbol(&lib, b"mpv_command_node\0", "mpv_command_node")?;
            let mpv_command_async: FnCommandAsync =
                load_symbol(&lib, b"mpv_command_async\0", "mpv_command_async")?;
            let mpv_wait_event: FnWaitEvent =
                load_symbol(&lib, b"mpv_wait_event\0", "mpv_wait_event")?;
            let mpv_wakeup: FnWakeup = load_symbol(&lib, b"mpv_wakeup\0", "mpv_wakeup")?;
            let mpv_terminate_destroy: FnTerminateDestroy =
                load_symbol(&lib, b"mpv_terminate_destroy\0", "mpv_terminate_destroy")?;
            let mpv_free: FnFree = load_symbol(&lib, b"mpv_free\0", "mpv_free")?;
            let mpv_free_node_contents: FnFreeNodeContents =
                load_symbol(&lib, b"mpv_free_node_contents\0", "mpv_free_node_contents")?;
            let mpv_error_string: FnErrorString =
                load_symbol(&lib, b"mpv_error_string\0", "mpv_error_string")?;
            let mpv_request_log_messages: FnRequestLogMessages = load_symbol(
                &lib,
                b"mpv_request_log_messages\0",
                "mpv_request_log_messages",
            )?;

            Self {
                _library: lib,
                loaded_path: abs_path.to_path_buf(),
                api_major,
                api_minor,
                mpv_client_api_version,
                mpv_create,
                mpv_initialize,
                mpv_set_option,
                mpv_set_option_string,
                mpv_set_property,
                mpv_set_property_string,
                mpv_get_property,
                mpv_get_property_string,
                mpv_observe_property,
                mpv_command,
                mpv_command_node,
                mpv_command_async,
                mpv_wait_event,
                mpv_wakeup,
                mpv_terminate_destroy,
                mpv_free,
                mpv_free_node_contents,
                mpv_error_string,
                mpv_request_log_messages,
            }
        };

        info!(
            path = %api.loaded_path.display(),
            api_major = api.api_major,
            api_minor = api.api_minor,
            "Loaded libmpv-2.dll successfully"
        );
        Ok(api)
    }

    pub fn loaded_path(&self) -> &Path {
        &self.loaded_path
    }

    pub fn api_version(&self) -> (u32, u32) {
        (self.api_major, self.api_minor)
    }

    pub fn raw_client_api_version(&self) -> c_ulong {
        unsafe { (self.mpv_client_api_version)() }
    }

    pub fn error_string(&self, code: c_int) -> String {
        unsafe {
            let ptr = (self.mpv_error_string)(code);
            if ptr.is_null() {
                format!("unknown mpv error {code}")
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }

    fn check(&self, context: &'static str, code: c_int) -> Result<(), MpvError> {
        if code >= 0 {
            Ok(())
        } else {
            Err(MpvError::MpvCode {
                context,
                code,
                message: self.error_string(code),
            })
        }
    }

    pub fn create(&self) -> Result<*mut MpvHandle, MpvError> {
        let handle = unsafe { (self.mpv_create)() };
        if handle.is_null() {
            Err(MpvError::CreateFailed)
        } else {
            Ok(handle)
        }
    }

    /// # Safety
    /// The handle must be live, created by this API, and not previously initialized.
    pub unsafe fn initialize(&self, handle: *mut MpvHandle) -> Result<(), MpvError> {
        let rc = (self.mpv_initialize)(handle);
        self.check("mpv_initialize", rc)
    }

    /// # Safety
    /// The handle must be live and created by this API. The option must be settable in its current state.
    pub unsafe fn set_option_string(
        &self,
        handle: *mut MpvHandle,
        name: &str,
        value: &str,
    ) -> Result<(), MpvError> {
        let c_name = to_cstring("option_name", name)?;
        let c_val = to_cstring("option_value", value)?;
        let rc = (self.mpv_set_option_string)(handle, c_name.as_ptr(), c_val.as_ptr());
        self.check("mpv_set_option_string", rc)
    }

    /// # Safety
    /// The handle must be live and created by this API. The option must be settable in its current state.
    pub unsafe fn set_option_i64(
        &self,
        handle: *mut MpvHandle,
        name: &str,
        mut value: i64,
    ) -> Result<(), MpvError> {
        let c_name = to_cstring("option_name", name)?;
        let rc = (self.mpv_set_option)(
            handle,
            c_name.as_ptr(),
            MPV_FORMAT_INT64,
            (&mut value as *mut i64).cast::<c_void>(),
        );
        self.check("mpv_set_option(int64)", rc)
    }

    /// # Safety
    /// The handle must be live and initialized.
    pub unsafe fn set_property_string(
        &self,
        handle: *mut MpvHandle,
        name: &str,
        value: &str,
    ) -> Result<(), MpvError> {
        let c_name = to_cstring("property_name", name)?;
        let c_val = to_cstring("property_value", value)?;
        let rc = (self.mpv_set_property_string)(handle, c_name.as_ptr(), c_val.as_ptr());
        self.check("mpv_set_property_string", rc)
    }

    /// # Safety
    /// The handle must be live and initialized.
    pub unsafe fn set_property_flag(
        &self,
        handle: *mut MpvHandle,
        name: &str,
        value: bool,
    ) -> Result<(), MpvError> {
        let c_name = to_cstring("property_name", name)?;
        let mut flag: c_int = if value { 1 } else { 0 };
        let rc = (self.mpv_set_property)(
            handle,
            c_name.as_ptr(),
            MPV_FORMAT_FLAG,
            (&mut flag as *mut c_int).cast::<c_void>(),
        );
        self.check("mpv_set_property(flag)", rc)
    }

    /// # Safety
    /// The handle must be live and initialized.
    pub unsafe fn set_property_f64(
        &self,
        handle: *mut MpvHandle,
        name: &str,
        mut value: f64,
    ) -> Result<(), MpvError> {
        let c_name = to_cstring("property_name", name)?;
        let rc = (self.mpv_set_property)(
            handle,
            c_name.as_ptr(),
            MPV_FORMAT_DOUBLE,
            (&mut value as *mut f64).cast::<c_void>(),
        );
        self.check("mpv_set_property(double)", rc)
    }

    /// Set a string-list property via `MPV_FORMAT_NODE` (`MPV_FORMAT_NODE_ARRAY`).
    ///
    /// This preserves commas inside values (e.g. `Cookie` or `Accept` headers),
    /// unlike `mpv_set_property_string` which splits on commas.
    ///
    /// # Safety
    /// The handle must be live and initialized.
    pub unsafe fn set_property_string_array(
        &self,
        handle: *mut MpvHandle,
        name: &str,
        items: &[String],
    ) -> Result<(), MpvError> {
        let c_name = to_cstring("property_name", name)?;

        // Keep CStrings and node buffer alive for the entire duration of the FFI call.
        let c_items: Vec<CString> = items
            .iter()
            .map(|s| to_cstring("http-header-fields", s))
            .collect::<Result<Vec<_>, _>>()?;

        let mut nodes: Vec<MpvNode> = c_items
            .iter()
            .map(|cs| MpvNode {
                u: MpvNodeUnion {
                    string: cs.as_ptr().cast_mut(),
                },
                format: MPV_FORMAT_STRING,
            })
            .collect();

        let mut list = MpvNodeList {
            num: nodes.len() as c_int,
            values: if nodes.is_empty() {
                ptr::null_mut()
            } else {
                nodes.as_mut_ptr()
            },
            keys: ptr::null_mut(),
        };

        let mut root = MpvNode {
            u: MpvNodeUnion {
                list: &mut list as *mut MpvNodeList,
            },
            format: MPV_FORMAT_NODE_ARRAY,
        };

        let rc = (self.mpv_set_property)(
            handle,
            c_name.as_ptr(),
            MPV_FORMAT_NODE,
            (&mut root as *mut MpvNode).cast::<c_void>(),
        );

        // Explicitly anchor lifetimes past the FFI call.
        drop(nodes);
        drop(c_items);

        self.check("mpv_set_property(node_array)", rc)
    }

    /// Reset and apply per-load HTTP request headers (`user-agent`, `referrer`, `http-header-fields`).
    ///
    /// Overwrites all three global properties. Playback uses file-local options via loadfile instead.
    ///
    /// # Safety
    /// The handle must be live and initialized. The caller must serialize mutations of these options.
    #[cfg(test)]
    pub unsafe fn reset_and_apply_request_headers(
        &self,
        handle: *mut MpvHandle,
        user_agent: Option<&str>,
        referrer: Option<&str>,
        headers: &[(String, String)],
    ) -> Result<(), MpvError> {
        let ua = user_agent.unwrap_or("");
        let ref_val = referrer.unwrap_or("");
        validate_single_line_value("user-agent", ua)?;
        validate_single_line_value("referrer", ref_val)?;

        let mut formatted_headers = Vec::with_capacity(headers.len());
        for (k, v) in headers {
            formatted_headers.push(validate_header_pair(k, v)?);
        }

        self.set_property_string(handle, "user-agent", ua)?;
        self.set_property_string(handle, "referrer", ref_val)?;
        self.set_property_string_array(handle, "http-header-fields", &formatted_headers)?;
        Ok(())
    }

    /// # Safety
    /// The handle must be live and initialized.
    pub unsafe fn get_property_string(
        &self,
        handle: *mut MpvHandle,
        name: &str,
    ) -> Result<Option<String>, MpvError> {
        let c_name = to_cstring("property_name", name)?;
        let raw = (self.mpv_get_property_string)(handle, c_name.as_ptr());
        if raw.is_null() {
            return Ok(None);
        }
        let val = CStr::from_ptr(raw).to_string_lossy().into_owned();
        (self.mpv_free)(raw.cast::<c_void>());
        Ok(Some(val))
    }

    /// # Safety
    /// The handle must be live and initialized.
    pub unsafe fn get_property_node_json(
        &self,
        handle: *mut MpvHandle,
        name: &str,
    ) -> Result<Option<JsonValue>, MpvError> {
        let c_name = to_cstring("property_name", name)?;
        let mut node = MpvNode::default();
        let rc = (self.mpv_get_property)(
            handle,
            c_name.as_ptr(),
            MPV_FORMAT_NODE,
            (&mut node as *mut MpvNode).cast::<c_void>(),
        );
        if rc == MPV_ERROR_PROPERTY_UNAVAILABLE {
            return Ok(None);
        }
        if rc < 0 {
            return Err(MpvError::MpvCode {
                context: "mpv_get_property(node)",
                code: rc,
                message: self.error_string(rc),
            });
        }
        let json = mpv_node_to_json(&node);
        (self.mpv_free_node_contents)(&mut node);
        Ok(Some(json))
    }

    /// # Safety
    /// The handle must be live and initialized, and format must be a valid observation format.
    pub unsafe fn observe_property(
        &self,
        handle: *mut MpvHandle,
        reply_userdata: u64,
        name: &str,
        format: c_int,
    ) -> Result<(), MpvError> {
        let c_name = to_cstring("observe_property", name)?;
        let rc = (self.mpv_observe_property)(handle, reply_userdata, c_name.as_ptr(), format);
        self.check("mpv_observe_property", rc)
    }

    /// # Safety
    /// The handle must be live and initialized.
    pub unsafe fn command(&self, handle: *mut MpvHandle, args: &[&str]) -> Result<(), MpvError> {
        let c_args: Vec<CString> = args
            .iter()
            .map(|a| to_cstring("command_arg", a))
            .collect::<Result<Vec<_>, _>>()?;
        let mut ptrs: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(ptr::null());

        let rc = (self.mpv_command)(handle, ptrs.as_ptr());
        drop(ptrs);
        drop(c_args);
        self.check("mpv_command", rc)
    }

    /// Replace the playlist and return the new entry's ID. File-local options follow the entry
    /// and mpv restores them at the end of playback.
    ///
    /// Security & Phase 1 options (B3, L4, §5):
    /// - Only accepts a pre-validated `ValidatedTarget` (never raw untrusted `&str`).
    /// - Sets `start=<secs>` at load time instead of post-load seek.
    /// - Clears `sub-files` and appends each validated external subtitle via `sub-files-append`.
    /// - For non-`UserProvided` origins, explicitly enforces `access-references=no` and
    ///   `load-unsafe-playlists=no` so malicious playlists/EDLs cannot pull arbitrary local/UNC paths.
    ///
    /// # Safety
    /// `handle` must be a live, initialized libmpv handle.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn loadfile(
        &self,
        handle: *mut MpvHandle,
        target: &super::actor::ValidatedTarget,
        user_agent: Option<&str>,
        referrer: Option<&str>,
        headers: &[(String, String)],
        start_secs: Option<f64>,
        sub_files: &[super::actor::ValidatedTarget],
        ref_policy: ReferencePolicy,
    ) -> Result<i64, MpvError> {
        fn string_node(value: &CString) -> MpvNode {
            MpvNode {
                u: MpvNodeUnion {
                    string: value.as_ptr().cast_mut(),
                },
                format: MPV_FORMAT_STRING,
            }
        }

        let mut options = Vec::new();
        for (name, value) in [("user-agent", user_agent), ("referrer", referrer)] {
            if let Some(value) = value {
                validate_single_line_value(name, value)?;
                options.push((name, value.to_owned()));
            }
        }
        // Defensively clear any pre-existing global `http-header-fields` before appending per-file headers.
        options.push(("http-header-fields", String::new()));
        for (key, value) in headers {
            // mpv applies each per-file option in order, including repeated append keys.
            // A single append preserves commas and backslashes in the header value.
            options.push((
                "http-header-fields-append",
                validate_header_pair(key, value)?,
            ));
        }
        if let Some(secs) = start_secs {
            if secs.is_finite() && secs > 0.0 {
                options.push(("start", format!("{secs:.3}")));
            }
        }
        options.push(("sub-files", String::new()));
        for sub in sub_files {
            options.push(("sub-files-append", sub.as_str().to_owned()));
        }
        match ref_policy {
            ReferencePolicy::AllowAll => {}
            ReferencePolicy::BlockAll => {
                options.push(("access-references", "no".to_owned()));
                options.push(("load-unsafe-playlists", "no".to_owned()));
            }
            ReferencePolicy::PluginProxyHls => {
                options.push(("access-references", "yes".to_owned()));
                options.push(("load-unsafe-playlists", "no".to_owned()));
                options.push((
                    "demuxer-lavf-o",
                    "protocol_whitelist=\"http,tcp,crypto,hls\"".to_owned(),
                ));
            }
        }
        let c_options: Vec<(CString, CString)> = options
            .iter()
            .map(|(key, value)| Ok((to_cstring("option", key)?, to_cstring("option", value)?)))
            .collect::<Result<_, MpvError>>()?;
        let mut keys: Vec<_> = c_options
            .iter()
            .map(|(k, _)| k.as_ptr().cast_mut())
            .collect();
        let mut values: Vec<_> = c_options.iter().map(|(_, v)| string_node(v)).collect();
        let mut options_node = MpvNodeList {
            num: values.len() as c_int,
            values: values.as_mut_ptr(),
            keys: keys.as_mut_ptr(),
        };
        let command = to_cstring("command", "loadfile")?;
        let path = to_cstring("media path", target.as_str())?;
        let replace = to_cstring("loadfile mode", "replace")?;
        let mut args = [
            string_node(&command),
            string_node(&path),
            string_node(&replace),
            MpvNode {
                u: MpvNodeUnion { int64: -1 },
                format: MPV_FORMAT_INT64,
            },
            MpvNode {
                u: MpvNodeUnion {
                    list: &mut options_node,
                },
                format: MPV_FORMAT_NODE_MAP,
            },
        ];
        let mut args_list = MpvNodeList {
            num: args.len() as c_int,
            values: args.as_mut_ptr(),
            keys: ptr::null_mut(),
        };
        let mut input = MpvNode {
            u: MpvNodeUnion {
                list: &mut args_list,
            },
            format: MPV_FORMAT_NODE_ARRAY,
        };
        let mut output = MpvNode::default();
        let rc = (self.mpv_command_node)(handle, &mut input, &mut output);
        self.check("loadfile", rc)?;
        let id = mpv_node_to_json(&output)
            .get("playlist_entry_id")
            .and_then(JsonValue::as_i64);
        (self.mpv_free_node_contents)(&mut output);
        id.ok_or(MpvError::MissingPlaylistEntry)
    }

    /// # Safety
    /// The handle must be live and initialized.
    pub unsafe fn command_async(
        &self,
        handle: *mut MpvHandle,
        reply_userdata: u64,
        args: &[&str],
    ) -> Result<(), MpvError> {
        let c_args: Vec<CString> = args
            .iter()
            .map(|a| to_cstring("command_async_arg", a))
            .collect::<Result<Vec<_>, _>>()?;
        let mut ptrs: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(ptr::null());

        let rc = (self.mpv_command_async)(handle, reply_userdata, ptrs.as_ptr());
        drop(ptrs);
        drop(c_args);
        self.check("mpv_command_async", rc)
    }

    /// # Safety
    /// The handle must be live and initialized. Only one thread may wait on it, and the returned event is valid until the next wait or destruction.
    pub unsafe fn wait_event(&self, handle: *mut MpvHandle, timeout: f64) -> *const MpvEvent {
        (self.mpv_wait_event)(handle, timeout)
    }

    /// # Safety
    /// The handle must remain live until the call returns, including if another thread can destroy it.
    pub unsafe fn wakeup(&self, handle: *mut MpvHandle) {
        (self.mpv_wakeup)(handle);
    }

    /// # Safety
    /// The handle must be live and there must be no concurrent or subsequent calls using it.
    pub unsafe fn terminate_destroy(&self, handle: *mut MpvHandle) {
        (self.mpv_terminate_destroy)(handle);
    }

    /// # Safety
    /// The handle must be live and initialized.
    pub unsafe fn request_log_messages(
        &self,
        handle: *mut MpvHandle,
        min_level: &str,
    ) -> Result<(), MpvError> {
        let c_level = to_cstring("log_level", min_level)?;
        let rc = (self.mpv_request_log_messages)(handle, c_level.as_ptr());
        self.check("mpv_request_log_messages", rc)
    }
}

/// Convert a borrowed `MpvNode` into an owned `serde_json::Value` (deep copy).
///
/// # Safety
/// The node and all nested pointers must be valid for the duration of this call.
pub unsafe fn mpv_node_to_json(node: &MpvNode) -> JsonValue {
    match node.format {
        MPV_FORMAT_NONE => JsonValue::Null,
        MPV_FORMAT_STRING | MPV_FORMAT_OSD_STRING => {
            let ptr = node.u.string;
            if ptr.is_null() {
                JsonValue::Null
            } else {
                JsonValue::String(CStr::from_ptr(ptr).to_string_lossy().into_owned())
            }
        }
        MPV_FORMAT_FLAG => JsonValue::Bool(node.u.flag != 0),
        MPV_FORMAT_INT64 => JsonValue::Number(JsonNumber::from(node.u.int64)),
        MPV_FORMAT_DOUBLE => JsonNumber::from_f64(node.u.double_)
            .map(JsonValue::Number)
            .unwrap_or(JsonValue::Null),
        MPV_FORMAT_NODE_ARRAY => {
            let list_ptr = node.u.list;
            if list_ptr.is_null() {
                return JsonValue::Array(Vec::new());
            }
            let list = &*list_ptr;
            let count = list.num.max(0) as usize;
            if count == 0 || list.values.is_null() {
                return JsonValue::Array(Vec::new());
            }
            let mut out = Vec::with_capacity(count);
            for idx in 0..count {
                let item = &*list.values.add(idx);
                out.push(mpv_node_to_json(item));
            }
            JsonValue::Array(out)
        }
        MPV_FORMAT_NODE_MAP => {
            let list_ptr = node.u.list;
            if list_ptr.is_null() {
                return JsonValue::Object(JsonMap::new());
            }
            let list = &*list_ptr;
            let count = list.num.max(0) as usize;
            if count == 0 || list.values.is_null() || list.keys.is_null() {
                return JsonValue::Object(JsonMap::new());
            }
            let mut map = JsonMap::with_capacity(count);
            for idx in 0..count {
                let key_ptr = *list.keys.add(idx);
                if key_ptr.is_null() {
                    continue;
                }
                let key = CStr::from_ptr(key_ptr).to_string_lossy().into_owned();
                let val = mpv_node_to_json(&*list.values.add(idx));
                map.insert(key, val);
            }
            JsonValue::Object(map)
        }
        MPV_FORMAT_BYTE_ARRAY => JsonValue::String("<byte-array>".to_string()),
        other => {
            warn!(format = other, "Encountered unknown mpv_node format");
            JsonValue::Null
        }
    }
}

/// Safe non-sensitive query parameter keys allowed through unmasked in diagnostic logs.
/// All other query parameter values are masked by default to prevent leaking signed CDN tokens
/// (`auth_key`, `X-Amz-Signature`, `Policy`, `Key-Pair-Id`, `X-Plex-Token`, etc.).
const SAFE_LOG_QUERY_KEYS: &[&str] = &[
    "quality",
    "format",
    "res",
    "resolution",
    "type",
    "lang",
    "language",
    "page",
    "limit",
    "offset",
    "start",
    "end",
    "range",
    "codec",
    "container",
    "v",
];

/// Mask sensitive credentials in mpv log lines before emitting them to `tracing`:
/// - Embedded `user:pass@host` URL credentials and non-allowlisted query parameter values
/// - `Authorization`, `Cookie`, `Set-Cookie`, `X-Emby-Token`, `X-Plex-Token` header values
/// - mpv verbose option-setting lines for `http-header-fields*` and `referrer`
pub fn sanitize_log_message(input: &str) -> String {
    let mut lines_out = Vec::new();
    for line in input.lines() {
        lines_out.push(sanitize_single_line(line));
    }
    lines_out.join("\n")
}

fn sanitize_single_line(line: &str) -> String {
    // 1. Always sanitize URLs first so earlier URLs on the same line are never skipped
    //    when a header/option redaction rule also matches later on the line.
    let mut result = String::with_capacity(line.len());
    let mut cursor = 0;
    let bytes = line.as_bytes();

    while cursor < bytes.len() {
        let rest = &line[cursor..];
        let scheme_pos = find_url_scheme(rest);
        let Some(rel_start) = scheme_pos else {
            result.push_str(rest);
            break;
        };

        let abs_start = cursor + rel_start;
        result.push_str(&line[cursor..abs_start]);

        // Advance to end of URL token (whitespace or closing quotes/brackets),
        // stepping strictly on UTF-8 char boundaries, preserving IPv6 `[...]` hosts, and
        // skipping literal `[REDACTED]` placeholders so non-ASCII & IPv6 URLs never panic or truncate (H2).
        let scheme_end = line[abs_start..]
            .find("://")
            .map(|rel| abs_start + rel + 3)
            .unwrap_or(abs_start);
        let mut abs_end = abs_start;
        let mut in_ipv6_host = false;
        while abs_end < line.len() {
            let tail = &line[abs_end..];
            if tail.starts_with("[REDACTED]") {
                abs_end += "[REDACTED]".len();
                continue;
            }
            let Some(ch) = tail.chars().next() else {
                break;
            };
            if abs_end == scheme_end && ch == '[' {
                in_ipv6_host = true;
                abs_end += 1;
                continue;
            }
            if in_ipv6_host && ch == ']' {
                in_ipv6_host = false;
                abs_end += 1;
                continue;
            }
            if ch.is_ascii_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | ')' | ']') {
                break;
            }
            abs_end += ch.len_utf8();
        }

        let url_slice = &line[abs_start..abs_end];
        result.push_str(&sanitize_url(url_slice));
        cursor = abs_end;
    }

    let mut result = redact_inline_tokens_and_passwords(&result);
    let lower = result.to_ascii_lowercase();

    // 2. Mask verbose mpv option-setting lines that may contain custom auth headers or referrers.
    for opt in ["http-header-fields-append", "http-header-fields", "referrer"] {
        if let Some(pos) = lower.find(opt) {
            let prefix = &result[..pos + opt.len()];
            return format!("{prefix} [REDACTED]");
        }
    }

    // 3. Mask sensitive HTTP headers anywhere on the line.
    for header in [
        "authorization:",
        "proxy-authorization:",
        "x-emby-authorization:",
        "x-api-key:",
        "api-key:",
        "proxy_auth:",
        "proxy-auth:",
        "cookie:",
        "set-cookie:",
        "x-emby-token:",
        "x-mediabrowser-token:",
        "x-plex-token:",
    ] {
        if let Some(pos) = lower.find(header) {
            let prefix = &result[..pos + header.len()];
            return format!("{prefix} [REDACTED]");
        }
    }

    // 4. Mask bare `/v1/s/<token>` path fragments even without a scheme prefix (B6).
    result = redact_proxy_token_segments(&result);

    result
}

/// Mask `Token="..."`, `"Pw": "..."`, `"Password": "..."`, and `Pw="..."` inline fields (B6, M6).
/// Advances a cursor so multiple occurrences on the same line are all redacted, and handles
/// optional whitespace after `:` in JSON payloads.
fn redact_inline_tokens_and_passwords(input: &str) -> String {
    let mut out = input.to_string();

    // 1. Key-equals-quoted patterns: `token="..."`, `pw="..."`, `proxy_auth="..."`, `api_key="..."`
    for needle in ["token=\"", "pw=\"", "proxy_auth=\"", "api_key=\"", "apikey=\""] {
        let mut cursor = 0usize;
        while cursor < out.len() {
            let lower = out[cursor..].to_ascii_lowercase();
            let Some(rel) = lower.find(needle) else {
                break;
            };
            let val_start = cursor + rel + needle.len();
            let val_end = out[val_start..]
                .find('"')
                .map(|r| val_start + r)
                .unwrap_or(out.len());
            out.replace_range(val_start..val_end, "[REDACTED]");
            cursor = (val_start + "[REDACTED]".len() + 1).min(out.len());
        }
    }

    // 2. JSON string-key patterns: `"pw": "..."`, `"password": "..."`, etc. (matched against lowercase)
    for key in [
        "\"pw\"",
        "\"password\"",
        "\"proxy_auth\"",
        "\"proxyauth\"",
        "\"api_key\"",
        "\"apikey\"",
        "\"access_token\"",
        "\"accesstoken\"",
        "\"refresh_token\"",
        "\"refreshtoken\"",
        "\"secretvalue\"",
        "\"secondarysecretvalue\"",
    ] {
        let mut cursor = 0usize;
        while cursor < out.len() {
            let lower = out[cursor..].to_ascii_lowercase();
            let Some(rel) = lower.find(key) else {
                break;
            };
            let after_key = cursor + rel + key.len();
            let bytes = out.as_bytes();
            let mut idx = after_key;
            while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
                idx += 1;
            }
            if idx >= bytes.len() || bytes[idx] != b':' {
                cursor = after_key;
                continue;
            }
            idx += 1;
            while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
                idx += 1;
            }
            if idx >= bytes.len() || bytes[idx] != b'"' {
                cursor = idx;
                continue;
            }
            let val_start = idx + 1;
            let val_end = out[val_start..]
                .find('"')
                .map(|r| val_start + r)
                .unwrap_or(out.len());
            out.replace_range(val_start..val_end, "[REDACTED]");
            cursor = (val_start + "[REDACTED]".len() + 1).min(out.len());
        }
    }

    out
}

/// Mask `/v1/s/<token>` and `/v1/p/<token>` path tokens anywhere in a string (B6, idempotent).
fn redact_proxy_token_segments(input: &str) -> String {
    let mut cur = input.to_string();
    for prefix in ["/v1/s/", "/v1/p/"] {
        let mut out = String::with_capacity(cur.len());
        let mut rest = cur.as_str();
        while let Some(pos) = rest.find(prefix) {
            out.push_str(&rest[..pos + prefix.len()]);
            let after = &rest[pos + prefix.len()..];
            if let Some(after_redacted) = after.strip_prefix("[REDACTED]") {
                out.push_str("[REDACTED]");
                rest = after_redacted;
                continue;
            }
            let tok_end = after
                .find(|c: char| {
                    c == '/'
                        || c == '?'
                        || c == '#'
                        || c.is_ascii_whitespace()
                        || matches!(c, '"' | '\'' | '<' | '>' | ')' | ']')
                })
                .unwrap_or(after.len());
            out.push_str("[REDACTED]");
            rest = &after[tok_end..];
        }
        out.push_str(rest);
        cur = out;
    }
    cur
}

/// Produce a safe display string for `PlayerSnapshot.source_url` (never exposes proxy tokens or signed query strings, B6).
pub fn redact_display_source(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.contains("://") {
        sanitize_url(trimmed)
    } else {
        redact_proxy_token_segments(trimmed)
    }
}

fn find_url_scheme(text: &str) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    let schemes = ["https://", "http://", "smb://", "rtsp://", "rtmp://"];
    schemes.iter().filter_map(|s| lower.find(s)).min()
}

fn sanitize_url(url: &str) -> String {
    let Some(scheme_sep) = url.find("://") else {
        return url.to_string();
    };
    let after_scheme = &url[scheme_sep + 3..];
    let authority_end = after_scheme
        .find(['/', '?', '#'])
        .unwrap_or(after_scheme.len());
    let authority = &after_scheme[..authority_end];
    let remainder = &after_scheme[authority_end..];

    // Mask user:pass@host if present in authority.
    let sanitized_authority = if let Some(at_idx) = authority.rfind('@') {
        format!("[REDACTED]@{}", &authority[at_idx + 1..])
    } else {
        authority.to_string()
    };

    // Mask loopback proxy path tokens `/v1/s/<token>` before query masking (B6).
    let remainder = redact_proxy_token_segments(remainder);

    // Mask sensitive query parameters.
    let sanitized_remainder = if let Some(q_idx) = remainder.find('?') {
        let path_part = &remainder[..q_idx];
        let after_q = &remainder[q_idx + 1..];
        let (query_part, frag_part) = match after_q.find('#') {
            Some(f_idx) => (&after_q[..f_idx], &after_q[f_idx..]),
            None => (after_q, ""),
        };

        let masked_params: Vec<String> = query_part
            .split('&')
            .map(|pair| {
                if let Some((k, _v)) = pair.split_once('=') {
                    let k_lower = k.to_ascii_lowercase();
                    if !SAFE_LOG_QUERY_KEYS.contains(&k_lower.as_str()) {
                        return format!("{k}=[REDACTED]");
                    }
                }
                pair.to_string()
            })
            .collect();

        format!("{path_part}?{}{frag_part}", masked_params.join("&"))
    } else {
        remainder
    };

    format!(
        "{}://{}{}",
        &url[..scheme_sep],
        sanitized_authority,
        sanitized_remainder
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_to_cstring_rejects_interior_nul() {
        assert!(to_cstring("url", "https://example.com/a.mp4").is_ok());
        let err = to_cstring("url", "https://example.com/a\0b.mp4").unwrap_err();
        assert!(matches!(err, MpvError::InteriorNul { field: "url" }));
    }

    #[test]
    fn test_validate_header_rejects_crlf_and_nul() {
        let ok = validate_header_pair("Cookie", "a=1, b=2; c=3").unwrap();
        assert_eq!(ok, "Cookie: a=1, b=2; c=3");

        assert!(matches!(
            validate_header_pair("X-Test", "val\r\nInjected: 1"),
            Err(MpvError::InvalidHeader { .. })
        ));
        assert!(matches!(
            validate_header_pair("X-Test", "val\nInjected: 1"),
            Err(MpvError::InvalidHeader { .. })
        ));
        assert!(matches!(
            validate_header_pair("X-Bad\r\nKey", "val"),
            Err(MpvError::InvalidHeader { .. })
        ));
        assert!(matches!(
            validate_header_pair("X-Bad:Key", "val"),
            Err(MpvError::InvalidHeader { .. })
        ));
        assert!(matches!(
            validate_header_pair("X-Null", "abc\0def"),
            Err(MpvError::InteriorNul { .. })
        ));
        assert!(matches!(
            validate_single_line_value("user-agent", "Rex/1.0\r\nEvil: 1"),
            Err(MpvError::InvalidHeader { .. })
        ));
    }

    #[test]
    fn test_sanitize_log_message_masks_sensitive_data() {
        let line1 = "Opening https://user:secretpass@cdn.example.com/video.mkv?token=abc123&quality=4k&X-Emby-Token=xyz999&auth_key=k99&X-Amz-Signature=deadbeef#frag";
        let clean1 = sanitize_log_message(line1);
        assert!(!clean1.contains("secretpass"));
        assert!(!clean1.contains("abc123"));
        assert!(!clean1.contains("xyz999"));
        assert!(!clean1.contains("k99"));
        assert!(!clean1.contains("deadbeef"));
        assert!(clean1.contains("quality=4k"));
        assert!(clean1.contains("token=[REDACTED]"));
        assert!(clean1.contains("X-Emby-Token=[REDACTED]"));
        assert!(clean1.contains("auth_key=[REDACTED]"));
        assert!(clean1.contains("X-Amz-Signature=[REDACTED]"));
        assert!(clean1.contains("[REDACTED]@cdn.example.com"));

        let line2 = "Authorization: Bearer super_secret_jwt_token";
        assert_eq!(sanitize_log_message(line2), "Authorization: [REDACTED]");

        let line3 = "  Cookie: session=abcd1234; path=/";
        assert_eq!(sanitize_log_message(line3), "  Cookie: [REDACTED]");

        // Same line containing BOTH a signed URL and a sensitive header must redact both.
        let line4 = "Request https://cdn.example.com/a.ts?Policy=secretpol Authorization: Bearer tok999";
        let clean4 = sanitize_log_message(line4);
        assert!(!clean4.contains("secretpol"));
        assert!(!clean4.contains("tok999"));
        assert!(clean4.contains("Policy=[REDACTED]"));
        assert!(clean4.ends_with("Authorization: [REDACTED]"));

        // Verbose mpv option logs for http-header-fields* and referrer must be masked.
        let line5 = "Setting option 'http-header-fields-append' = 'X-Custom-Token: supersecret'";
        let clean5 = sanitize_log_message(line5);
        assert!(!clean5.contains("supersecret"));
        assert!(clean5.contains("[REDACTED]"));

        // B6: Loopback proxy token path segment, Token="...", and "Pw":"..." must be masked.
        let line6 = "Opening http://127.0.0.1:51234/v1/s/AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-abcde/movie.mkv";
        let clean6 = sanitize_log_message(line6);
        assert!(!clean6.contains("AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-abcde"));
        assert!(clean6.contains("/v1/s/[REDACTED]/movie.mkv"));

        let line7 = r#"MediaBrowser Client="Rex", Token="emby_secret_tok" body={"Username":"a","Pw":"my_pass_123"}"#;
        let clean7 = sanitize_log_message(line7);
        assert!(!clean7.contains("emby_secret_tok"));
        assert!(!clean7.contains("my_pass_123"));
        assert!(clean7.contains("Token=\"[REDACTED]\""));
        assert!(clean7.contains("\"Pw\":\"[REDACTED]\""));
    }

    #[test]
    fn test_load_bundled_libmpv_and_verify_api_v2() {
        let api = MpvApi::load(None).expect("Bundled src-tauri/resources/libmpv-2.dll must load");
        let (major, minor) = api.api_version();
        assert_eq!(major, EXPECTED_MPV_API_MAJOR, "libmpv major API must be 2");
        assert!(
            minor >= MIN_MPV_API_MINOR,
            "libmpv minor API expected >= {MIN_MPV_API_MINOR}, got {minor}"
        );
        assert_eq!(api.error_string(0), "success");
    }

    #[test]
    fn test_libmpv_node_array_headers_preserve_commas_and_reset_cleanly() {
        let api = MpvApi::load(None).expect("Bundled libmpv-2.dll must load");
        let handle = api.create().expect("mpv_create must succeed");

        unsafe {
            api.set_option_string(handle, "config", "no").unwrap();
            api.set_option_string(handle, "load-scripts", "no").unwrap();
            api.set_option_string(handle, "ytdl", "no").unwrap();
            api.set_option_string(handle, "osc", "no").unwrap();
            api.set_option_string(handle, "vo", "null").unwrap();
            api.set_option_string(handle, "ao", "null").unwrap();
            api.set_option_string(handle, "idle", "yes").unwrap();
            api.initialize(handle).expect("mpv_initialize must succeed");

            // Apply headers including a comma-containing Cookie value via MPV_FORMAT_NODE_ARRAY.
            let headers = vec![
                (
                    "Cookie".to_string(),
                    "sid=abc, theme=dark; pref=1".to_string(),
                ),
                ("Authorization".to_string(), "Bearer tok123".to_string()),
            ];
            api.reset_and_apply_request_headers(
                handle,
                Some("RexWindows/0.1"),
                Some("https://drivemby.com/"),
                &headers,
            )
            .expect("apply request headers must succeed");

            assert_eq!(
                api.get_property_string(handle, "user-agent")
                    .unwrap()
                    .as_deref(),
                Some("RexWindows/0.1")
            );
            assert_eq!(
                api.get_property_string(handle, "referrer")
                    .unwrap()
                    .as_deref(),
                Some("https://drivemby.com/")
            );
            let fields = api
                .get_property_node_json(handle, "http-header-fields")
                .unwrap()
                .expect("http-header-fields must be readable");
            let arr = fields
                .as_array()
                .expect("http-header-fields must be an array");
            assert_eq!(arr.len(), 2, "Cookie value with comma must NOT be split");
            assert_eq!(arr[0].as_str(), Some("Cookie: sid=abc, theme=dark; pref=1"));
            assert_eq!(arr[1].as_str(), Some("Authorization: Bearer tok123"));

            // Reset with empty values to verify zero cross-host credential leak.
            api.reset_and_apply_request_headers(handle, None, None, &[])
                .expect("reset headers must succeed");
            assert_eq!(
                api.get_property_string(handle, "user-agent")
                    .unwrap()
                    .as_deref(),
                Some("")
            );
            assert_eq!(
                api.get_property_string(handle, "referrer")
                    .unwrap()
                    .as_deref(),
                Some("")
            );
            let cleared = api
                .get_property_node_json(handle, "http-header-fields")
                .unwrap()
                .expect("cleared http-header-fields must be readable");
            assert_eq!(cleared.as_array().map(Vec::len), Some(0));

            // Reject CR/LF header injection without panicking.
            let bad = vec![("X-Evil".to_string(), "ok\r\nX-Injected: bad".to_string())];
            assert!(api
                .reset_and_apply_request_headers(handle, None, None, &bad)
                .is_err());

            api.terminate_destroy(handle);
        }
    }

    #[test]
    fn redact_inline_redacts_multiple_occurrences_and_json_whitespace() {
        let line = r#"Token="tok-one", Token="tok-two", {"Pw": "pass1", "Password":   "pass2", "pw":"pass3"} pw="pass4""#;
        let redacted = redact_inline_tokens_and_passwords(line);
        for secret in ["tok-one", "tok-two", "pass1", "pass2", "pass3", "pass4"] {
            assert!(
                !redacted.contains(secret),
                "Secret {secret:?} leaked in redacted line: {redacted}"
            );
        }
        // Idempotent on second pass.
        assert_eq!(redact_inline_tokens_and_passwords(&redacted), redacted);
    }

    #[test]
    fn sanitize_and_redact_display_source_masks_plugin_proxy_tokens() {
        let raw_url = "http://127.0.0.1:41234/v1/p/secret_plugin_tok_987654/stream.m3u8";
        let display = redact_display_source(raw_url);
        assert!(
            !display.contains("secret_plugin_tok_987654"),
            "Plugin proxy token leaked in display source: {display}"
        );
        assert!(display.contains("/v1/p/[REDACTED]/stream.m3u8"));

        let log_line = format!("Opening {raw_url} and /v1/s/smb_tok_1234/movie.mkv");
        let sanitized = sanitize_log_message(&log_line);
        assert!(!sanitized.contains("secret_plugin_tok_987654"));
        assert!(!sanitized.contains("smb_tok_1234"));
        assert!(sanitized.contains("/v1/p/[REDACTED]/stream.m3u8"));
        assert!(sanitized.contains("/v1/s/[REDACTED]/movie.mkv"));
        assert_eq!(sanitize_log_message(&sanitized), sanitized);
    }
}
