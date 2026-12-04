//! Strict `smb://` parser, local share matcher, Win32 WNet session manager, and `AuthorizedFile` gatekeeper.
//!
//! Security guardrails per `docs/reviews/phase1-arch-review.md` §6.1–§6.3:
//! - Hand-written `smb://` parser (NEVER uses the `url` crate) that rejects `@`, non-ASCII hosts,
//!   bad `%` escapes, empty segments, `.` / `..`, encoded slashes (`%2f`/`%5c`), `:`, control chars,
//!   `*?"<>|`, trailing `.`/space, DOS device names (including Unicode superscript digits), >255-char
//!   segments, and `IPC$`.
//! - Segment-wise case-insensitive prefix matching (`CompareStringOrdinal` on Windows) without DNS resolution.
//! - Win32 `WNetAddConnection2W` with `RESOURCETYPE_DISK`, `lpLocalName=NULL`, `CONNECT_TEMPORARY`,
//!   per-host serialization lock, 15s timeout, ref-counted teardown of ONLY connections created by Rex.
//! - `AuthorizedFile` can ONLY be minted by `SmbResolver::authorize_video` or
//!   `SmbResolver::authorize_sibling_subtitle`, enforcing `FILE_ATTRIBUTE_REPARSE_POINT` rejection
//!   and `GetFinalPathNameByHandleW` share-root containment verification.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tracing::{info, warn};
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};
use crate::storage::db::SmbShareRow;
use crate::storage::secrets::{SecretError, SecretStore};

pub const DEFAULT_SMB_PORT: u16 = 445;
pub const MAX_SUBTITLE_BYTES: u64 = 20 * 1024 * 1024;
const WNET_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

const ALLOWED_SUBTITLE_EXTS: &[&str] = &["srt", "ass", "ssa", "vtt"];

/// Parsed, strictly validated `smb://` URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmbUrl {
    pub host: String,
    pub host_norm: String,
    pub port: u16,
    pub share: String,
    pub share_norm: String,
    pub segments: Vec<String>,
}

impl SmbUrl {
    /// Construct a Windows extended-length UNC path `\\?\UNC\host\share\seg1\seg2...`
    /// purely from pre-validated segments.
    pub fn to_extended_unc(&self) -> String {
        let mut out = format!(r"\\?\UNC\{}\{}", self.host_norm, self.share);
        for seg in &self.segments {
            out.push('\\');
            out.push_str(seg);
        }
        out
    }

    /// Construct a display/WNet remote share path `\\host\share`.
    pub fn remote_share_unc(&self) -> String {
        format!(r"\\{}\{}", self.host_norm, self.share)
    }

    pub fn file_name(&self) -> Option<&str> {
        self.segments.last().map(String::as_str)
    }

    pub fn parent_segments(&self) -> &[String] {
        if self.segments.is_empty() {
            &[]
        } else {
            &self.segments[..self.segments.len() - 1]
        }
    }
}

/// Normalize a host string (ASCII DNS, IPv4, or `[IPv6]`) with strict validation.
pub fn normalize_smb_host(raw: &str) -> AppResult<String> {
    if raw.is_empty() || !raw.is_ascii() {
        return Err(AppError::invalid_arg("SMB host must be non-empty ASCII"));
    }
    if raw.contains('@')
        || raw.contains('/')
        || raw.contains('\\')
        || raw.contains('?')
        || raw.contains('#')
        || raw.bytes().any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
    {
        return Err(AppError::invalid_arg(
            "SMB host contains forbidden characters",
        ));
    }

    if raw.starts_with('[') && raw.ends_with(']') {
        let inner = &raw[1..raw.len() - 1];
        let ip: Ipv6Addr = inner
            .parse()
            .map_err(|_| AppError::invalid_arg("Invalid IPv6 SMB host"))?;
        return Ok(format!("[{}]", ip.to_string().to_ascii_lowercase()));
    }

    if raw.contains(':') {
        return Err(AppError::invalid_arg(
            "Unexpected ':' in SMB host (wrap IPv6 in brackets)",
        ));
    }

    let trimmed = raw.trim_end_matches('.');
    if trimmed.is_empty() || trimmed.len() > 253 {
        return Err(AppError::invalid_arg("Invalid SMB host length"));
    }

    if let Ok(ipv4) = trimmed.parse::<Ipv4Addr>() {
        return Ok(ipv4.to_string());
    }

    for label in trimmed.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(AppError::invalid_arg("Invalid DNS label in SMB host"));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(AppError::invalid_arg(
                "DNS label cannot start or end with '-'",
            ));
        }
        if !label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(AppError::invalid_arg(
                "Invalid character in SMB hostname label",
            ));
        }
    }

    Ok(trimmed.to_ascii_lowercase())
}

/// Strictly percent-decode a single raw URL path segment; rejects invalid `%XX` and non-UTF-8.
fn percent_decode_strict(raw: &str) -> AppResult<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(AppError::invalid_arg("Truncated percent-encoding in SMB URL"));
            }
            let hi = hex_val(bytes[i + 1])
                .ok_or_else(|| AppError::invalid_arg("Invalid hex escape in SMB URL"))?;
            let lo = hex_val(bytes[i + 2])
                .ok_or_else(|| AppError::invalid_arg("Invalid hex escape in SMB URL"))?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out)
        .map_err(|_| AppError::invalid_arg("SMB URL path segment is not valid UTF-8"))
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Check if a path component base name is a Windows reserved DOS device name
/// (including Unicode superscript digits `¹²³⁰⁴-⁹` per Windows NT path canonicalization).
pub fn is_windows_dos_device_name(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or(segment);
    let stem_trimmed = stem.trim_end_matches(' ');
    if stem_trimmed.is_empty() {
        return false;
    }

    // Normalize superscript digits to ASCII digits for COM/LPT detection.
    let mut normalized = String::with_capacity(stem_trimmed.len());
    for ch in stem_trimmed.chars() {
        let mapped = match ch {
            '\u{2070}' => '0',
            '\u{00B9}' => '1',
            '\u{00B2}' => '2',
            '\u{00B3}' => '3',
            '\u{2074}' => '4',
            '\u{2075}' => '5',
            '\u{2076}' => '6',
            '\u{2077}' => '7',
            '\u{2078}' => '8',
            '\u{2079}' => '9',
            other => other.to_ascii_uppercase(),
        };
        normalized.push(mapped);
    }

    matches!(
        normalized.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || (normalized.len() == 4
        && (normalized.starts_with("COM") || normalized.starts_with("LPT"))
        && normalized.as_bytes()[3].is_ascii_digit())
}

/// Validate a single decoded SMB share or path segment against all §6.1 rules.
pub fn validate_smb_segment(seg: &str, is_share: bool) -> AppResult<()> {
    if seg.is_empty() {
        return Err(AppError::invalid_arg("Empty segment in SMB path"));
    }
    if seg == "." || seg == ".." {
        return Err(AppError::invalid_arg("Traversal segment '.' or '..' is forbidden"));
    }
    if seg.chars().count() > 255 || seg.encode_utf16().count() > 255 {
        return Err(AppError::invalid_arg("SMB path segment exceeds 255 characters"));
    }
    if seg.ends_with('.') || seg.ends_with(' ') {
        return Err(AppError::invalid_arg(
            "SMB path segment cannot end with '.' or space",
        ));
    }
    for ch in seg.chars() {
        if ch.is_control()
            || matches!(ch, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        {
            return Err(AppError::invalid_arg(format!(
                "SMB path segment contains forbidden character '{ch:?}'"
            )));
        }
    }
    if is_windows_dos_device_name(seg) {
        return Err(AppError::invalid_arg(format!(
            "SMB path segment '{seg}' is a reserved Windows device name"
        )));
    }
    if is_share && seg.eq_ignore_ascii_case("IPC$") {
        return Err(AppError::invalid_arg("SMB share 'IPC$' is forbidden"));
    }
    Ok(())
}

/// Normalize a user-configured `rootPath` (e.g. `"/Video/Movies"` or `""`) into validated segments.
pub fn parse_root_path_segments(raw: &str) -> AppResult<Vec<String>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "/" || trimmed == "\\" {
        return Ok(Vec::new());
    }
    let cleaned = trimmed.trim_start_matches(['/', '\\']).trim_end_matches(['/', '\\']);
    if cleaned.is_empty() {
        return Ok(Vec::new());
    }
    let mut segs = Vec::new();
    for part in cleaned.split(['/', '\\']) {
        validate_smb_segment(part, false)?;
        segs.push(part.to_string());
    }
    Ok(segs)
}

/// Hand-written strict `smb://` parser (NEVER uses the `url` crate).
pub fn parse_smb_url(raw: &str) -> AppResult<SmbUrl> {
    if raw.is_empty() {
        return Err(AppError::invalid_arg("SMB URL cannot be empty"));
    }
    if raw.bytes().any(|b| b == 0 || b.is_ascii_control()) {
        return Err(AppError::invalid_arg("SMB URL contains control characters"));
    }
    if raw != raw.trim() {
        return Err(AppError::invalid_arg(
            "SMB URL must not have leading or trailing whitespace",
        ));
    }

    let Some(scheme_pos) = raw.find("://") else {
        return Err(AppError::invalid_arg("SMB URL missing '://'"));
    };
    let scheme = &raw[..scheme_pos];
    if !scheme.eq_ignore_ascii_case("smb") {
        return Err(AppError::invalid_arg(format!(
            "Expected 'smb://' scheme, got '{scheme}://'"
        )));
    }

    let after_scheme = &raw[scheme_pos + 3..];
    if after_scheme.contains('?') || after_scheme.contains('#') {
        return Err(AppError::invalid_arg(
            "SMB URL must not contain query or fragment",
        ));
    }

    let Some(slash_pos) = after_scheme.find('/') else {
        return Err(AppError::invalid_arg("SMB URL must include a share name"));
    };
    let authority = &after_scheme[..slash_pos];
    let raw_path = &after_scheme[slash_pos + 1..];

    if authority.contains('@') {
        return Err(AppError::invalid_arg(
            "SMB URL authority must not contain '@' (embedded credentials / WebDAV UNC rejected)",
        ));
    }
    if !authority.is_ascii() {
        return Err(AppError::invalid_arg("SMB URL authority must be ASCII"));
    }

    let (raw_host, port) = if authority.starts_with('[') {
        let close = authority
            .find(']')
            .ok_or_else(|| AppError::invalid_arg("Unclosed IPv6 bracket in SMB URL"))?;
        let host_part = &authority[..=close];
        let rest = &authority[close + 1..];
        let port = if rest.is_empty() {
            DEFAULT_SMB_PORT
        } else if let Some(port_str) = rest.strip_prefix(':') {
            parse_port(port_str)?
        } else {
            return Err(AppError::invalid_arg("Invalid authority after IPv6 literal"));
        };
        (host_part, port)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        (h, parse_port(p)?)
    } else {
        (authority, DEFAULT_SMB_PORT)
    };

    let host_norm = normalize_smb_host(raw_host)?;

    // Split on raw '/' BEFORE percent-decoding so `%2f` cannot create extra segments.
    let mut raw_segs: Vec<&str> = raw_path.split('/').collect();
    // Allow a single trailing slash for directory URLs only if there is at least a share before it.
    if raw_segs.len() > 1 && raw_segs.last() == Some(&"") {
        raw_segs.pop();
    }
    if raw_segs.is_empty() || raw_segs[0].is_empty() {
        return Err(AppError::invalid_arg("SMB URL missing share name"));
    }

    let share = percent_decode_strict(raw_segs[0])?;
    validate_smb_segment(&share, true)?;
    let share_norm = share.to_ascii_lowercase();

    let mut segments = Vec::with_capacity(raw_segs.len().saturating_sub(1));
    for raw_seg in &raw_segs[1..] {
        if raw_seg.is_empty() {
            return Err(AppError::invalid_arg("SMB URL contains an empty path segment"));
        }
        let decoded = percent_decode_strict(raw_seg)?;
        validate_smb_segment(&decoded, false)?;
        segments.push(decoded);
    }

    Ok(SmbUrl {
        host: raw_host.to_string(),
        host_norm,
        port,
        share,
        share_norm,
        segments,
    })
}

fn parse_port(raw: &str) -> AppResult<u16> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(AppError::invalid_arg("Invalid SMB port"));
    }
    let port: u16 = raw
        .parse()
        .map_err(|_| AppError::invalid_arg("SMB port out of 1..=65535 range"))?;
    if port == 0 {
        return Err(AppError::invalid_arg("SMB port 0 is invalid"));
    }
    Ok(port)
}

/// Case-insensitive ordinal string comparison matching Windows NTFS/SMB semantics
/// (`CompareStringOrdinal(..., TRUE)` on Windows).
pub fn eq_ordinal_ignore_case(a: &str, b: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Globalization::{CompareStringOrdinal, CSTR_EQUAL};
        let aw: Vec<u16> = a.encode_utf16().collect();
        let bw: Vec<u16> = b.encode_utf16().collect();
        let cmp = unsafe { CompareStringOrdinal(&aw, &bw, true) };
        cmp == CSTR_EQUAL
    }
    #[cfg(not(target_os = "windows"))]
    {
        a.to_lowercase() == b.to_lowercase()
    }
}

/// Check if `path_segs` begins with `prefix_segs` using segment-wise case-insensitive ordinal comparison.
pub fn segments_start_with(path_segs: &[String], prefix_segs: &[String]) -> bool {
    if prefix_segs.len() > path_segs.len() {
        return false;
    }
    path_segs
        .iter()
        .zip(prefix_segs.iter())
        .all(|(a, b)| eq_ordinal_ignore_case(a, b))
}

/// Result of matching an `SmbUrl` against local `smb_shares`.
#[derive(Debug, Clone)]
pub struct MatchedShare {
    pub share: SmbShareRow,
    pub root_segments: Vec<String>,
}

/// Opaque, security-gated file authorization minted exclusively by `SmbResolver`.
/// No public constructor accepts arbitrary frontend paths.
#[derive(Debug, Clone)]
pub struct AuthorizedFile {
    unc_path: PathBuf,
    file: Arc<Mutex<File>>,
    size: u64,
    mtime_ms: i64,
    content_type: String,
    cosmetic_name: String,
    share_id: String,
    host_norm: String,
    port: u16,
    share_norm: String,
    root_segments: Vec<String>,
    parent_segments: Vec<String>,
}

impl AuthorizedFile {
    pub(crate) fn read_at(&self, buf: &mut [u8], offset: u64) -> std::io::Result<usize> {
        use std::io::{Read, Seek, SeekFrom};

        // Read from the exact handle that passed containment, with a private logical
        // offset for each Range stream. An SMB path may change after authorization.
        let mut file = self.file.lock().unwrap_or_else(|err| err.into_inner());
        file.seek(SeekFrom::Start(offset))?;
        file.read(buf)
    }

    pub fn unc_path(&self) -> &PathBuf {
        &self.unc_path
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn mtime_ms(&self) -> i64 {
        self.mtime_ms
    }

    pub fn content_type(&self) -> &str {
        &self.content_type
    }

    pub fn cosmetic_name(&self) -> &str {
        &self.cosmetic_name
    }

    pub fn share_id(&self) -> &str {
        &self.share_id
    }

    pub fn host_norm(&self) -> &str {
        &self.host_norm
    }

    pub fn share_norm(&self) -> &str {
        &self.share_norm
    }

    pub fn etag(&self) -> String {
        format!("\"{:x}-{:x}\"", self.mtime_ms, self.size)
    }

    /// Test-only helper to create an `AuthorizedFile` pointing at a local temp file for proxy tests.
    #[cfg(test)]
    pub fn for_test_local_file(path: PathBuf, content_type: &str) -> Self {
        let file = File::open(&path).expect("test file must exist");
        let meta = file.metadata().expect("read test file metadata");
        let mtime_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("test.bin")
            .to_string();
        Self {
            unc_path: path,
            file: Arc::new(Mutex::new(file)),
            size: meta.len(),
            mtime_ms,
            content_type: content_type.to_string(),
            cosmetic_name: name,
            share_id: "test-share".to_string(),
            host_norm: "test-host".to_string(),
            port: DEFAULT_SMB_PORT,
            share_norm: "test".to_string(),
            root_segments: Vec::new(),
            parent_segments: Vec::new(),
        }
    }
}

/// Content-Type allowlist by file extension (defaults to `application/octet-stream`).
pub fn content_type_for_filename(name: &str) -> &'static str {
    let ext = name
        .rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "mkv" => "video/x-matroska",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "ts" | "m2ts" | "mts" => "video/mp2t",
        "flv" => "video/x-flv",
        "wmv" => "video/x-ms-wmv",
        "mpg" | "mpeg" => "video/mpeg",
        "srt" => "application/x-subrip; charset=utf-8",
        "ass" | "ssa" => "text/x-ssa; charset=utf-8",
        "vtt" => "text/vtt; charset=utf-8",
        _ => "application/octet-stream",
    }
}

pub struct SmbResolver;

impl SmbResolver {
    /// Match an `SmbUrl` against configured `SmbShareRow`s without DNS resolution.
    pub fn match_share(url: &SmbUrl, shares: &[SmbShareRow]) -> AppResult<MatchedShare> {
        if url.port != DEFAULT_SMB_PORT {
            return Err(AppError::new(
                "smb.altPortUnsupported",
                format!(
                    "SMB alternative port {} is not supported in Phase 1 (only TCP 445 is supported)",
                    url.port
                ),
                false,
                Some(serde_json::json!({
                    "host": url.host,
                    "port": url.port,
                    "share": url.share,
                })),
            ));
        }

        let mut best: Option<MatchedShare> = None;

        for share in shares {
            if share.port != url.port {
                continue;
            }
            if !eq_ordinal_ignore_case(&share.share_norm, &url.share_norm) {
                continue;
            }
            let host_matches = eq_ordinal_ignore_case(&share.host_norm, &url.host_norm)
                || share
                    .aliases
                    .iter()
                    .any(|a| normalize_smb_host(a).is_ok_and(|an| eq_ordinal_ignore_case(&an, &url.host_norm)));
            if !host_matches {
                continue;
            }
            let root_segments = parse_root_path_segments(&share.root_path).unwrap_or_default();
            if !segments_start_with(&url.segments, &root_segments) {
                continue;
            }
            let replace = match &best {
                None => true,
                Some(prev) => root_segments.len() > prev.root_segments.len(),
            };
            if replace {
                best = Some(MatchedShare {
                    share: share.clone(),
                    root_segments,
                });
            }
        }

        if let Some(matched) = best {
            return Ok(matched);
        }

        let suggested_root_path = if url.segments.len() > 1 {
            format!("/{}", url.segments[0])
        } else {
            String::new()
        };
        Err(AppError::new(
            "library.drivemby.shareMissing",
            format!(
                "No local SMB share matches //{}:{}/{}",
                url.host, url.port, url.share
            ),
            false,
            Some(serde_json::json!({
                "host": url.host,
                "port": url.port,
                "share": url.share,
                "suggestedRootPath": suggested_root_path,
            })),
        ))
    }

    /// Authorize a video file under a matched share.
    /// Verifies non-reparse-point and `GetFinalPathNameByHandleW` containment inside the share root.
    pub fn authorize_video(url: &SmbUrl, matched: &MatchedShare) -> AppResult<AuthorizedFile> {
        if url.segments.is_empty() {
            return Err(AppError::invalid_arg("SMB video URL must point to a file"));
        }
        if !segments_start_with(&url.segments, &matched.root_segments) {
            return Err(AppError::non_retryable(
                "smb.outsideRoot",
                "SMB video path is outside the matched share root",
            ));
        }

        // Use the matched share's configured host_norm so aliases map to the session host consistently.
        let effective_url = SmbUrl {
            host: matched.share.host.clone(),
            host_norm: matched.share.host_norm.clone(),
            port: matched.share.port,
            share: matched.share.share.clone(),
            share_norm: matched.share.share_norm.clone(),
            segments: url.segments.clone(),
        };

        let unc = PathBuf::from(effective_url.to_extended_unc());
        let (file, size, mtime_ms) = open_and_verify_containment(
            &unc,
            &matched.share.host_norm,
            &matched.share.share_norm,
            &matched.root_segments,
            None,
        )?;

        let cosmetic_name = effective_url
            .file_name()
            .unwrap_or("video.mkv")
            .to_string();
        let content_type = content_type_for_filename(&cosmetic_name).to_string();

        Ok(AuthorizedFile {
            unc_path: unc,
            file: Arc::new(Mutex::new(file)),
            size,
            mtime_ms,
            content_type,
            cosmetic_name,
            share_id: matched.share.id.clone(),
            host_norm: matched.share.host_norm.clone(),
            port: matched.share.port,
            share_norm: matched.share.share_norm.clone(),
            root_segments: matched.root_segments.clone(),
            parent_segments: effective_url.parent_segments().to_vec(),
        })
    }

    /// Authorize a sibling external subtitle next to an already-authorized video file.
    /// Enforces:
    /// - Same host, port, and share;
    /// - Exact same parent directory segments (case-insensitive ordinal);
    /// - Extension allowlist `{srt, ass, ssa, vtt}`;
    /// - File size <= 20 MB;
    /// - Not a reparse point + `GetFinalPathNameByHandleW` containment check.
    pub fn authorize_sibling_subtitle(
        video: &AuthorizedFile,
        sub_url: &SmbUrl,
        host_aliases: &[String],
    ) -> AppResult<AuthorizedFile> {
        if sub_url.port != video.port {
            return Err(AppError::non_retryable(
                "smb.subtitleForbidden",
                "Subtitle SMB port does not match video port",
            ));
        }
        let host_ok = eq_ordinal_ignore_case(&sub_url.host_norm, &video.host_norm)
            || host_aliases
                .iter()
                .any(|a| normalize_smb_host(a).is_ok_and(|an| eq_ordinal_ignore_case(&an, &sub_url.host_norm)));
        if !host_ok || !eq_ordinal_ignore_case(&sub_url.share_norm, &video.share_norm) {
            return Err(AppError::non_retryable(
                "smb.subtitleForbidden",
                "Subtitle must reside on the same SMB host and share as the video",
            ));
        }
        if sub_url.segments.is_empty() {
            return Err(AppError::invalid_arg("Subtitle URL must point to a file"));
        }
        let sub_parent = sub_url.parent_segments();
        if sub_parent.len() != video.parent_segments.len()
            || !segments_start_with(sub_parent, &video.parent_segments)
        {
            return Err(AppError::non_retryable(
                "smb.subtitleForbidden",
                "Subtitle must be in the exact same directory as the video",
            ));
        }

        let file_name = sub_url
            .file_name()
            .ok_or_else(|| AppError::invalid_arg("Subtitle missing filename"))?;
        let ext = file_name
            .rsplit('.')
            .next()
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !ALLOWED_SUBTITLE_EXTS.contains(&ext.as_str()) {
            return Err(AppError::non_retryable(
                "smb.subtitleForbidden",
                format!("Subtitle extension '.{ext}' is not in allowlist {{srt, ass, ssa, vtt}}"),
            ));
        }

        let effective_url = SmbUrl {
            host: video.host_norm.clone(),
            host_norm: video.host_norm.clone(),
            port: video.port,
            share: sub_url.share.clone(),
            share_norm: video.share_norm.clone(),
            segments: sub_url.segments.clone(),
        };
        let unc = PathBuf::from(effective_url.to_extended_unc());

        let (file, size, mtime_ms) = open_and_verify_containment(
            &unc,
            &video.host_norm,
            &video.share_norm,
            &video.root_segments,
            Some(MAX_SUBTITLE_BYTES),
        )?;

        let content_type = content_type_for_filename(file_name).to_string();
        Ok(AuthorizedFile {
            unc_path: unc,
            file: Arc::new(Mutex::new(file)),
            size,
            mtime_ms,
            content_type,
            cosmetic_name: file_name.to_string(),
            share_id: video.share_id.clone(),
            host_norm: video.host_norm.clone(),
            port: video.port,
            share_norm: video.share_norm.clone(),
            root_segments: video.root_segments.clone(),
            parent_segments: video.parent_segments.clone(),
        })
    }
}

/// Verify that `unc_path` is a regular non-reparse-point file whose final canonical path
/// (via `GetFinalPathNameByHandleW`) stays strictly within `\\?\UNC\{host}\{share}\{root_segments}`.
pub fn verify_final_path_within_share(
    final_path: &str,
    expected_host_norm: &str,
    expected_share_norm: &str,
    root_segments: &[String],
) -> AppResult<()> {
    let rest = final_path
        .strip_prefix(r"\\?\UNC\")
        .or_else(|| final_path.strip_prefix(r"\\?\unc\"))
        .or_else(|| final_path.strip_prefix(r"\\"))
        .ok_or_else(|| {
            AppError::non_retryable(
                "smb.outsideRoot",
                "Final resolved file path is not a UNC path",
            )
        })?;

    let parts: Vec<&str> = rest.split('\\').filter(|s| !s.is_empty()).collect();
    if parts.len() < 2 {
        return Err(AppError::non_retryable(
            "smb.outsideRoot",
            "Final resolved UNC path missing host or share",
        ));
    }
    let resolved_host = parts[0];
    let resolved_share = parts[1];
    if !eq_ordinal_ignore_case(resolved_host, expected_host_norm)
        || !eq_ordinal_ignore_case(resolved_share, expected_share_norm)
    {
        return Err(AppError::non_retryable(
            "smb.outsideRoot",
            "Final resolved path escaped the authorized SMB host/share",
        ));
    }

    let resolved_segs: Vec<String> = parts[2..].iter().map(|s| (*s).to_string()).collect();
    if !segments_start_with(&resolved_segs, root_segments) {
        return Err(AppError::non_retryable(
            "smb.outsideRoot",
            "Final resolved path escaped the authorized SMB share root",
        ));
    }
    Ok(())
}

fn open_and_verify_containment(
    unc_path: &PathBuf,
    expected_host_norm: &str,
    expected_share_norm: &str,
    root_segments: &[String],
    max_size: Option<u64>,
) -> AppResult<(File, u64, i64)> {
    #[cfg(target_os = "windows")]
    {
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
            return Err(AppError::invalid_arg("SMB target is a directory, not a file"));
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

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (expected_host_norm, expected_share_norm, root_segments);
        let file = File::open(unc_path).map_err(|e| AppError::internal(e.to_string()))?;
        let meta = file.metadata().map_err(|e| AppError::internal(e.to_string()))?;
        let size = meta.len();
        if let Some(limit) = max_size {
            if size > limit {
                return Err(AppError::non_retryable("smb.fileTooLarge", "File too large"));
            }
        }
        let mtime_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        Ok((file, size, mtime_ms))
    }
}

fn map_smb_io_error(err: &std::io::Error) -> AppError {
    if let Some(code) = err.raw_os_error() {
        return map_win32_smb_error(code as u32, None);
    }
    AppError::retryable("smb.ioError", format!("SMB file I/O error: {err}"))
}

/// Map Win32 WNet / SMB error codes to structured `AppError` per §6.3.
pub fn map_win32_smb_error(code: u32, extended_detail: Option<String>) -> AppError {
    match code {
        1219 => AppError::new(
            "smb.credentialConflict",
            "Windows already has an active SMB session to this host with different credentials (error 1219). Switch this share to 'system' mode, use an alias/IP address, or disconnect the existing Explorer session manually.",
            false,
            Some(serde_json::json!({ "osCode": 1219 })),
        ),
        1326 | 86 | 1330 | 1907 | 1909 => AppError::new(
            "smb.authFailed",
            format!("SMB authentication failed (OS error {code}). Please verify username/password."),
            false,
            Some(serde_json::json!({ "osCode": code })),
        ),
        1272 | 1311 | 1396 | 0x8009_0322 => AppError::new(
            "smb.guestBlocked",
            format!(
                "Windows blocked insecure SMB guest logon or signing check failed (OS error {code}). Rex never modifies system security policies; please configure a username/password or enable authenticated access on your NAS."
            ),
            false,
            Some(serde_json::json!({ "osCode": code })),
        ),
        53 | 1222 | 1203 => AppError::new(
            "smb.hostUnreachable",
            format!("SMB host is unreachable or network path was not found (OS error {code})"),
            true,
            Some(serde_json::json!({ "osCode": code })),
        ),
        67 => AppError::new(
            "library.drivemby.shareMissing",
            "SMB network share name was not found on the remote host (OS error 67)",
            false,
            Some(serde_json::json!({ "osCode": 67 })),
        ),
        1208 => AppError::new(
            "smb.extendedError",
            extended_detail.unwrap_or_else(|| "Windows extended network error (1208)".to_string()),
            true,
            Some(serde_json::json!({ "osCode": 1208 })),
        ),
        2 | 3 => AppError::new(
            "smb.fileNotFound",
            format!("SMB file or directory not found (OS error {code})"),
            false,
            Some(serde_json::json!({ "osCode": code })),
        ),
        5 => AppError::new(
            "smb.accessDenied",
            "Access denied to SMB file or share (OS error 5)",
            false,
            Some(serde_json::json!({ "osCode": 5 })),
        ),
        other => AppError::new(
            "smb.osError",
            format!("SMB operation failed (OS error {other})"),
            true,
            Some(serde_json::json!({ "osCode": other })),
        ),
    }
}

/// Validates that all SMB shares targeting the same normalized host share identical identity
/// (`auth_mode`, `domain`, `user_name`) to prevent Win32 error 1219 conflicts.
pub fn validate_same_host_identity(
    candidate: &SmbShareRow,
    existing_shares: &[SmbShareRow],
) -> AppResult<()> {
    for other in existing_shares {
        if other.id == candidate.id {
            continue;
        }
        if !eq_ordinal_ignore_case(&other.host_norm, &candidate.host_norm) {
            continue;
        }
        let same_mode = other.auth_mode == candidate.auth_mode;
        let same_user = other
            .user_name
            .as_deref()
            .unwrap_or("")
            .eq_ignore_ascii_case(candidate.user_name.as_deref().unwrap_or(""));
        let same_domain = other
            .domain
            .as_deref()
            .unwrap_or("")
            .eq_ignore_ascii_case(candidate.domain.as_deref().unwrap_or(""));
        if !(same_mode && same_user && same_domain) {
            return Err(AppError::new(
                "smb.credentialConflict",
                format!(
                    "All SMB shares on host '{}' must use the same authentication mode and user identity on Windows",
                    candidate.host
                ),
                false,
                Some(serde_json::json!({
                    "host": candidate.host,
                    "conflictingShareId": other.id,
                    "conflictingShareName": other.name,
                })),
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmbTestResult {
    pub ok: bool,
    pub message: String,
    pub entries_sampled: usize,
}

/// Manages Win32 SMB sessions (`WNetAddConnection2W`) with per-host locks and ref-counted owned-connection tracking (M4).
#[derive(Clone, Default)]
pub struct SmbSessionManager {
    host_locks: Arc<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>>,
    /// Tracks ONLY remote names (`\\host\share`) that Rex itself connected via `WNetAddConnection2W`,
    /// ref-counted by distinct configured `SmbShareRow.id`s sharing the same `\\host\share`.
    owned_connections: Arc<RwLock<HashMap<String, usize>>>,
    /// Distinct share IDs currently holding a reference to each owned `\\host\share` key.
    owned_share_ids: Arc<RwLock<HashMap<String, HashSet<String>>>>,
}

impl SmbSessionManager {
    pub fn new() -> Self {
        Self::default()
    }

    fn record_owned_share(&self, key: &str, share_id: &str) -> usize {
        let mut ids_guard = self
            .owned_share_ids
            .write()
            .unwrap_or_else(|p| p.into_inner());
        let set = ids_guard.entry(key.to_string()).or_default();
        set.insert(share_id.to_string());
        let count = set.len();
        drop(ids_guard);
        if let Ok(mut conn_guard) = self.owned_connections.write() {
            conn_guard.insert(key.to_string(), count);
        }
        count
    }

    fn release_owned_share(&self, key: &str, share_id: &str) -> bool {
        let mut ids_guard = self
            .owned_share_ids
            .write()
            .unwrap_or_else(|p| p.into_inner());
        let mut conn_guard = self
            .owned_connections
            .write()
            .unwrap_or_else(|p| p.into_inner());

        if let Some(set) = ids_guard.get_mut(key) {
            set.remove(share_id);
            if set.is_empty() {
                ids_guard.remove(key);
                return conn_guard.remove(key).is_some();
            }
            conn_guard.insert(key.to_string(), set.len());
            return false;
        }

        if let Some(count) = conn_guard.get_mut(key) {
            if *count <= 1 {
                conn_guard.remove(key);
                return true;
            }
            *count -= 1;
            return false;
        }
        false
    }

    fn invalidate_owned_key(&self, key: &str) -> bool {
        if let Ok(mut ids_guard) = self.owned_share_ids.write() {
            ids_guard.remove(key);
        }
        if let Ok(mut conn_guard) = self.owned_connections.write() {
            conn_guard.remove(key).is_some()
        } else {
            false
        }
    }

    fn host_lock(&self, host_norm: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut map = self
            .host_locks
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        map.entry(host_norm.to_ascii_lowercase())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    /// Ensure an active Windows SMB session exists for `share`.
    pub async fn ensure_connected(
        &self,
        share: &SmbShareRow,
        secrets: &SecretStore,
    ) -> AppResult<()> {
        if share.port != DEFAULT_SMB_PORT {
            return Err(AppError::non_retryable(
                "smb.altPortUnsupported",
                format!("SMB port {} is not supported in Phase 1", share.port),
            ));
        }

        let lock = self.host_lock(&share.host_norm);
        let _guard = lock.lock().await;

        let remote_name = format!(r"\\{}\{}", share.host_norm, share.share);
        let key = remote_name.to_ascii_lowercase();

        // Already connected by us? Increment distinct-share refcount and reuse.
        if self
            .owned_connections
            .read()
            .map(|g| g.contains_key(&key))
            .unwrap_or(false)
        {
            self.record_owned_share(&key, &share.id);
            return Ok(());
        }

        let password: Option<Zeroizing<String>> = if share.auth_mode == "password" {
            let Some(ref secret_ref) = share.secret_ref else {
                return Err(AppError::non_retryable(
                    "smb.authFailed",
                    "SMB password share has no stored credential",
                ));
            };
            match secrets.get(secret_ref).await {
                Ok(pw) => Some(pw),
                Err(SecretError::NotFound) => {
                    return Err(AppError::non_retryable(
                        "smb.authFailed",
                        "Stored SMB password not found; please re-enter credentials",
                    ));
                }
                Err(err) => return Err(err.into()),
            }
        } else {
            None
        };

        let auth_mode = share.auth_mode.clone();
        let user_name = share.user_name.clone();
        let domain = share.domain.clone();
        let remote_for_wnet = remote_name.clone();

        let connect_res = tokio::time::timeout(
            WNET_CONNECT_TIMEOUT,
            tokio::task::spawn_blocking(move || {
                wnet_add_connection(&remote_for_wnet, &auth_mode, user_name.as_deref(), domain.as_deref(), password)
            }),
        )
        .await
        .map_err(|_| {
            AppError::retryable(
                "smb.timeout",
                format!("Timed out connecting to SMB share {remote_name} after 15s"),
            )
        })?
        .map_err(|e| AppError::internal(format!("SMB connect task panicked: {e}")))?;

        let created_by_us = connect_res?;
        if created_by_us {
            self.record_owned_share(&key, &share.id);
            info!(remote = %remote_name, "Established temporary Win32 SMB session");
        }
        Ok(())
    }

    /// Test connectivity and directory readability for an SMB share configuration.
    pub async fn test_share(
        &self,
        share: &SmbShareRow,
        secrets: &SecretStore,
    ) -> AppResult<SmbTestResult> {
        self.ensure_connected(share, secrets).await?;

        let root_segs = parse_root_path_segments(&share.root_path)?;
        let mut target_unc = format!(r"\\?\UNC\{}\{}", share.host_norm, share.share);
        for seg in &root_segs {
            target_unc.push('\\');
            target_unc.push_str(seg);
        }

        let target_clone = target_unc.clone();
        let sampled = tokio::time::timeout(
            WNET_CONNECT_TIMEOUT,
            tokio::task::spawn_blocking(move || -> AppResult<usize> {
                let rd = fs::read_dir(&target_clone).map_err(|e| map_smb_io_error(&e))?;
                let mut count = 0usize;
                for entry in rd.take(10) {
                    if entry.is_ok() {
                        count += 1;
                    }
                }
                Ok(count)
            }),
        )
        .await
        .map_err(|_| AppError::retryable("smb.timeout", "Timed out listing SMB directory"))?
        .map_err(|e| AppError::internal(format!("SMB directory test failed: {e}")))??;

        Ok(SmbTestResult {
            ok: true,
            message: format!("Connected to \\\\{}\\{}", share.host, share.share),
            entries_sampled: sampled,
        })
    }

    /// Decrement refcount for `share_id` on `\\host_norm\share`; cancels WNet connection ONLY when
    /// Rex created it AND no other configured share still references the same `\\host\share` (M4).
    pub async fn disconnect_share_if_owned(&self, share_id: &str, host_norm: &str, share: &str) {
        let lock = self.host_lock(host_norm);
        let _guard = lock.lock().await;
        let remote_name = format!(r"\\{host_norm}\{share}");
        let key = remote_name.to_ascii_lowercase();
        let should_cancel = self.release_owned_share(&key, share_id);
        if should_cancel {
            let _ = tokio::task::spawn_blocking(move || wnet_cancel_connection(&remote_name)).await;
        }
    }

    /// Force-invalidate and disconnect a cached Rex-owned WNet session for `\\host_norm\share`
    /// (called when credentials / `auth_mode` / user / domain are edited, M4).
    pub async fn invalidate_share_connection(&self, host_norm: &str, share: &str) {
        let lock = self.host_lock(host_norm);
        let _guard = lock.lock().await;
        let remote_name = format!(r"\\{host_norm}\{share}");
        let key = remote_name.to_ascii_lowercase();
        if self.invalidate_owned_key(&key) {
            let _ = tokio::task::spawn_blocking(move || wnet_cancel_connection(&remote_name)).await;
        }
    }

    /// Cleanly cancel all SMB sessions established by Rex (called on app exit).
    pub async fn disconnect_all_owned(&self) {
        if let Ok(mut ids_guard) = self.owned_share_ids.write() {
            ids_guard.clear();
        }
        let names: Vec<String> = if let Ok(mut guard) = self.owned_connections.write() {
            guard.drain().map(|(k, _)| k).collect()
        } else {
            Vec::new()
        };
        for name in names {
            let _ = tokio::task::spawn_blocking(move || wnet_cancel_connection(&name)).await;
        }
    }
}

#[cfg(target_os = "windows")]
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
        Some(format!("Extended SMB error ({ext_code}) from {prov_str}: {err_str}"))
    } else {
        None
    };

    Err(map_win32_smb_error(rc.0, extended))
}

#[cfg(target_os = "windows")]
fn utf16_nul_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

#[cfg(target_os = "windows")]
fn wnet_cancel_connection(remote_name: &str) {
    use windows::core::PCWSTR;
    use windows::Win32::NetworkManagement::WNet::{WNetCancelConnection2W, NET_CONNECT_FLAGS};
    let mut remote_w: Vec<u16> = remote_name.encode_utf16().collect();
    remote_w.push(0);
    let rc = unsafe { WNetCancelConnection2W(PCWSTR(remote_w.as_ptr()), NET_CONNECT_FLAGS(0), false) };
    if rc.0 != 0 {
        warn!(remote = %remote_name, code = rc.0, "WNetCancelConnection2W returned non-zero");
    }
}

#[cfg(not(target_os = "windows"))]
fn wnet_add_connection(
    _remote_name: &str,
    _auth_mode: &str,
    _user_name: Option<&str>,
    _domain: Option<&str>,
    _password: Option<Zeroizing<String>>,
) -> AppResult<bool> {
    Err(AppError::non_retryable(
        "smb.unsupportedPlatform",
        "Win32 SMB sessions are only supported on Windows",
    ))
}

#[cfg(not(target_os = "windows"))]
fn wnet_cancel_connection(_remote_name: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_smb_url_accepts_valid_paths_and_normalizes_host() {
        let u = parse_smb_url("SMB://NAS.Local./Media/Movies/Test%20Movie%20%E4%B8%AD%E6%96%87.mkv")
            .unwrap();
        assert_eq!(u.host_norm, "nas.local");
        assert_eq!(u.port, 445);
        assert_eq!(u.share, "Media");
        assert_eq!(u.share_norm, "media");
        assert_eq!(u.segments, vec!["Movies", "Test Movie 中文.mkv"]);
        assert_eq!(
            u.to_extended_unc(),
            r"\\?\UNC\nas.local\Media\Movies\Test Movie 中文.mkv"
        );

        let v6 = parse_smb_url("smb://[fe80::1]:445/share/a.mp4").unwrap();
        assert_eq!(v6.host_norm, "[fe80::1]");
        assert_eq!(v6.port, 445);
    }

    #[test]
    fn parse_smb_url_fuzz_rejects_all_attack_vectors() {
        let bad_cases = [
            "",
            "http://nas/share/a.mkv",
            "smb://user:pass@nas/share/a.mkv",
            "smb://host@SSL@443/share/a.mkv",
            "smb://测试.local/share/a.mkv",
            "smb://nas/share/../other/a.mkv",
            "smb://nas/share/%2e%2e/other/a.mkv",
            "smb://nas/share/.%2e/a.mkv",
            "smb://nas/share/./a.mkv",
            "smb://nas/share/a%2fb.mkv",
            "smb://nas/share/a%5cb.mkv",
            "smb://nas/share/a\\b.mkv",
            "smb://nas/share/a//b.mkv",
            "smb://nas/share/movie.mkv:Zone.Identifier",
            "smb://nas/share/movie.mkv%3a$DATA",
            "smb://nas/share/CON/a.mkv",
            "smb://nas/share/con.txt",
            "smb://nas/share/LPT1.mkv",
            "smb://nas/share/COM\u{00B9}.mkv", // COM¹ superscript
            "smb://nas/share/LPT\u{00B2}.mkv", // LPT² superscript
            "smb://nas/share/CONIN$.mkv",
            "smb://nas/share/NUL",
            "smb://nas/share/trailing./a.mkv",
            "smb://nas/share/trailing /a.mkv",
            "smb://nas/share/bad*name.mkv",
            "smb://nas/share/bad?name.mkv",
            "smb://nas/share/bad<name>.mkv",
            "smb://nas/share/bad|name.mkv",
            "smb://nas/share/%ZZ/a.mkv",
            "smb://nas/share/%FF/a.mkv",
            "smb://nas/IPC$/a.mkv",
            "smb://nas/ipc$/a.mkv",
            " smb://nas/share/a.mkv",
            "smb://nas/share/a.mkv ",
            "smb://nas:0/share/a.mkv",
            "smb://nas:99999/share/a.mkv",
            "smb://nas/share/a\x01b.mkv",
        ];
        for case in bad_cases {
            assert!(
                parse_smb_url(case).is_err(),
                "Expected SMB parser to reject malicious input: {case:?}"
            );
        }

        // > 255 char segment must be rejected
        let long_seg = format!("smb://nas/share/{}.mkv", "a".repeat(255));
        assert!(parse_smb_url(&long_seg).is_err());
    }

    #[test]
    fn share_matching_is_segment_wise_and_returns_share_missing_and_alt_port() {
        let share = SmbShareRow {
            id: "s1".into(),
            name: "NAS Video".into(),
            host: "nas.local".into(),
            host_norm: "nas.local".into(),
            port: 445,
            share: "Media".into(),
            share_norm: "media".into(),
            root_path: "/Video".into(),
            root_path_norm: "/video".into(),
            auth_mode: "system".into(),
            user_name: None,
            domain: None,
            secret_ref: None,
            aliases: vec!["192.168.1.50".into()],
            rev: 1,
            created_at: 0,
            modified_at: 0,
        };

        // Exact segment prefix match (case-insensitive) via alias
        let u_ok = parse_smb_url("smb://192.168.1.50/MEDIA/video/Movie.mkv").unwrap();
        let matched = SmbResolver::match_share(&u_ok, std::slice::from_ref(&share)).unwrap();
        assert_eq!(matched.share.id, "s1");

        // `/Videos` must NOT match `/Video`!
        let u_sibling = parse_smb_url("smb://nas.local/Media/Videos/Movie.mkv").unwrap();
        let err = SmbResolver::match_share(&u_sibling, std::slice::from_ref(&share)).unwrap_err();
        assert_eq!(err.code, "library.drivemby.shareMissing");
        assert_eq!(
            err.details.as_ref().and_then(|d| d.get("suggestedRootPath")).and_then(|v| v.as_str()),
            Some("/Videos")
        );

        // Non-445 port returns smb.altPortUnsupported
        let u_alt = parse_smb_url("smb://nas.local:1445/Media/Video/Movie.mkv").unwrap();
        let alt_err = SmbResolver::match_share(&u_alt, std::slice::from_ref(&share)).unwrap_err();
        assert_eq!(alt_err.code, "smb.altPortUnsupported");
    }

    #[test]
    fn final_path_containment_rejects_escaped_paths() {
        let root = vec!["Video".to_string()];
        assert!(verify_final_path_within_share(
            r"\\?\UNC\nas.local\Media\VIDEO\Sub\movie.mkv",
            "nas.local",
            "media",
            &root
        )
        .is_ok());

        // Escaped to sibling folder `/Videos`
        assert!(verify_final_path_within_share(
            r"\\?\UNC\nas.local\Media\Videos\movie.mkv",
            "nas.local",
            "media",
            &root
        )
        .is_err());

        // Escaped to another share
        assert!(verify_final_path_within_share(
            r"\\?\UNC\nas.local\Secrets\Video\movie.mkv",
            "nas.local",
            "media",
            &root
        )
        .is_err());

        // Escaped to local disk
        assert!(verify_final_path_within_share(
            r"\\?\C:\Windows\System32\cmd.exe",
            "nas.local",
            "media",
            &root
        )
        .is_err());
    }

    #[test]
    fn win32_smb_error_code_mapping_matches_spec() {
        assert_eq!(map_win32_smb_error(1219, None).code, "smb.credentialConflict");
        assert_eq!(map_win32_smb_error(1326, None).code, "smb.authFailed");
        assert_eq!(map_win32_smb_error(1272, None).code, "smb.guestBlocked");
        assert_eq!(map_win32_smb_error(53, None).code, "smb.hostUnreachable");
        assert_eq!(
            map_win32_smb_error(67, None).code,
            "library.drivemby.shareMissing"
        );
        assert_eq!(
            map_win32_smb_error(1208, Some("extended".into())).code,
            "smb.extendedError"
        );
    }

    #[test]
    fn owned_connections_refcounts_multiple_shares_and_invalidates_on_cred_change() {
        let mgr = SmbSessionManager::new();
        let key = r"\\nas.local\media";

        // Share A connects repeatedly -> distinct share refcount stays 1.
        assert_eq!(mgr.record_owned_share(key, "share-a"), 1);
        assert_eq!(mgr.record_owned_share(key, "share-a"), 1);
        assert_eq!(mgr.owned_connections.read().unwrap().get(key), Some(&1));

        // Share B (same \\nas.local\media, different root_path) connects -> refcount becomes 2.
        assert_eq!(mgr.record_owned_share(key, "share-b"), 2);
        assert_eq!(mgr.owned_connections.read().unwrap().get(key), Some(&2));

        // Deleting Share A decrements to 1 and MUST NOT cancel the shared WNet connection!
        assert!(!mgr.release_owned_share(key, "share-a"));
        assert_eq!(mgr.owned_connections.read().unwrap().get(key), Some(&1));

        // Deleting Share B drops refcount to 0 and triggers WNet cancel.
        assert!(mgr.release_owned_share(key, "share-b"));
        assert!(!mgr.owned_connections.read().unwrap().contains_key(key));

        // Credential edit invalidation immediately drops cached connection even with multiple shares.
        assert_eq!(mgr.record_owned_share(key, "share-a"), 1);
        assert_eq!(mgr.record_owned_share(key, "share-b"), 2);
        assert!(mgr.invalidate_owned_key(key));
        assert!(!mgr.owned_connections.read().unwrap().contains_key(key));
        assert!(!mgr.invalidate_owned_key(key));
    }
}
