//! Strictly bounded ZIP archive inspector and extractor for `resolveSubtitleArchive` (B8).
//!
//! Security guardrails:
//! - Enforces maximum archive size (20 MiB), entry count (512), and uncompressed entry size (10 MiB).
//! - Rejects path traversal (`..`, absolute paths, drive prefixes, NUL bytes), Unix symlinks
//!   (mode `0o120000`), and Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`).
//! - Matches `{ fileName }` strictly against enumerated safe candidates; rejects ambiguous duplicate
//!   basenames unless matched by exact normalized archive path.
//! - Supports Stored (method 0) and Deflate (method 8) with CRC-32 verification and strict output cap.

use std::io::Read;

use flate2::read::DeflateDecoder;

use crate::error::{AppError, AppResult};
use crate::rexscript::types::ArchiveFileEntry;

pub const MAX_ARCHIVE_BYTES: usize = 20 * 1024 * 1024;
pub const MAX_ARCHIVE_ENTRIES: usize = 512;
pub const MAX_SUBTITLE_UNCOMPRESSED_BYTES: usize = 10 * 1024 * 1024;

const EOCD_SIG: u32 = 0x0605_4b50;
const CD_SIG: u32 = 0x0201_4b50;
const LFH_SIG: u32 = 0x0403_4b50;

const UNIX_SYMLINK_MODE: u16 = 0o120_000;
const UNIX_FILE_TYPE_MASK: u16 = 0o170_000;

#[derive(Debug, Clone)]
pub struct SafeZipEntry {
    pub entry: ArchiveFileEntry,
    raw_name_bytes: Vec<u8>,
    flags: u16,
    method: u16,
    crc32: u32,
    compressed_size: usize,
    uncompressed_size: usize,
    local_header_offset: usize,
}

#[derive(Debug, Clone)]
pub struct BoundedZipArchive {
    raw: Vec<u8>,
    entries: Vec<SafeZipEntry>,
}

impl BoundedZipArchive {
    /// Parse a ZIP buffer with strict bounds and path/symlink/device-name filtering.
    pub fn parse(raw: Vec<u8>) -> AppResult<Self> {
        if raw.len() > MAX_ARCHIVE_BYTES {
            return Err(AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                format!(
                    "Subtitle archive exceeds maximum allowed size ({} > {MAX_ARCHIVE_BYTES} bytes)",
                    raw.len()
                ),
            ));
        }
        if raw.len() < 22 {
            return Err(AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                "Subtitle archive is too small to be a valid ZIP file",
            ));
        }

        // Locate End of Central Directory (EOCD) scanning backwards up to 65557 bytes.
        let min_pos = raw.len().saturating_sub(65_557);
        let mut eocd_pos = None;
        let mut pos = raw.len() - 22;
        loop {
            if read_u32_le(&raw, pos) == Some(EOCD_SIG) {
                let comment_len = read_u16_le(&raw, pos + 20).unwrap_or(0) as usize;
                if pos + 22 + comment_len == raw.len() {
                    eocd_pos = Some(pos);
                    break;
                }
            }
            if pos == min_pos {
                break;
            }
            pos -= 1;
        }

        let eocd = eocd_pos.ok_or_else(|| {
            AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                "ZIP End of Central Directory record not found",
            )
        })?;

        let total_entries = read_u16_le(&raw, eocd + 10).unwrap_or(0) as usize;
        if total_entries > MAX_ARCHIVE_ENTRIES {
            return Err(AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                format!(
                    "Subtitle archive contains too many entries ({total_entries} > {MAX_ARCHIVE_ENTRIES})"
                ),
            ));
        }

        let cd_size = read_u32_le(&raw, eocd + 12).unwrap_or(0) as usize;
        let cd_offset = read_u32_le(&raw, eocd + 16).unwrap_or(0) as usize;
        let cd_end = cd_offset.checked_add(cd_size).ok_or_else(|| {
            AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                "ZIP Central Directory offset overflow",
            )
        })?;
        if cd_end > eocd || cd_end > raw.len() {
            return Err(AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                "ZIP Central Directory extends out of bounds",
            ));
        }

        let mut cursor = cd_offset;
        let mut entries = Vec::new();
        for _ in 0..total_entries {
            if cursor + 46 > cd_end {
                return Err(AppError::non_retryable(
                    "rexscript.subtitle.invalidArchiveSelection",
                    "Truncated ZIP Central Directory entry",
                ));
            }
            if read_u32_le(&raw, cursor) != Some(CD_SIG) {
                return Err(AppError::non_retryable(
                    "rexscript.subtitle.invalidArchiveSelection",
                    "Invalid ZIP Central Directory signature",
                ));
            }

            let version_made_by = read_u16_le(&raw, cursor + 4).unwrap_or(0);
            let flags = read_u16_le(&raw, cursor + 8).unwrap_or(0);
            let method = read_u16_le(&raw, cursor + 10).unwrap_or(0);
            let crc32 = read_u32_le(&raw, cursor + 16).unwrap_or(0);
            let compressed_size = read_u32_le(&raw, cursor + 20).unwrap_or(0) as usize;
            let uncompressed_size = read_u32_le(&raw, cursor + 24).unwrap_or(0) as usize;
            let name_len = read_u16_le(&raw, cursor + 28).unwrap_or(0) as usize;
            let extra_len = read_u16_le(&raw, cursor + 30).unwrap_or(0) as usize;
            let comment_len = read_u16_le(&raw, cursor + 32).unwrap_or(0) as usize;
            let external_attrs = read_u32_le(&raw, cursor + 38).unwrap_or(0);
            let local_header_offset = read_u32_le(&raw, cursor + 42).unwrap_or(0) as usize;

            let name_start = cursor + 46;
            let name_end = name_start + name_len;
            let next_cursor = name_end + extra_len + comment_len;
            if next_cursor > cd_end {
                return Err(AppError::non_retryable(
                    "rexscript.subtitle.invalidArchiveSelection",
                    "ZIP Central Directory entry extends beyond directory",
                ));
            }
            cursor = next_cursor;

            // Skip encrypted entries (bit 0) and unsupported compression methods.
            if (flags & 0x0001) != 0 {
                continue;
            }
            if method != 0 && method != 8 {
                continue;
            }

            // Reject Unix symlinks (host OS = Unix (3) and mode == 0o120000).
            let host_os = (version_made_by >> 8) as u8;
            if host_os == 3 {
                let unix_mode = (external_attrs >> 16) as u16;
                if (unix_mode & UNIX_FILE_TYPE_MASK) == UNIX_SYMLINK_MODE {
                    continue;
                }
            }

            let name_bytes = &raw[name_start..name_end];
            let raw_name = match std::str::from_utf8(name_bytes) {
                Ok(s) => s.to_string(),
                Err(_) => {
                    let (cow, _, _) = encoding_rs::GB18030.decode(name_bytes);
                    cow.into_owned()
                }
            };

            // Skip directory entries
            if raw_name.ends_with('/') || raw_name.ends_with('\\') {
                continue;
            }

            // Skip oversized entries
            if uncompressed_size > MAX_SUBTITLE_UNCOMPRESSED_BYTES {
                continue;
            }

            let Some(norm_path) = sanitize_archive_entry_path(&raw_name) else {
                continue;
            };

            let file_name = norm_path
                .rsplit('/')
                .next()
                .unwrap_or(&norm_path)
                .to_string();
            let file_extension = file_name
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_ascii_lowercase())
                .unwrap_or_default();

            entries.push(SafeZipEntry {
                entry: ArchiveFileEntry {
                    path: norm_path,
                    name: file_name,
                    file_extension,
                    size: Some(uncompressed_size as u64),
                },
                raw_name_bytes: name_bytes.to_vec(),
                flags,
                method,
                crc32,
                compressed_size,
                uncompressed_size,
                local_header_offset,
            });
        }

        Ok(Self { raw, entries })
    }

    /// Safe candidate descriptors ready to serialize as the `files` JSON string for `resolveSubtitleArchive`.
    pub fn candidates(&self) -> Vec<ArchiveFileEntry> {
        self.entries.iter().map(|e| e.entry.clone()).collect()
    }

    /// Resolve a `fileName` returned by `resolveSubtitleArchive` strictly against safe candidates,
    /// rejecting missing, out-of-bounds, or ambiguous duplicate basenames (B8).
    pub fn resolve_and_extract(&self, requested: &str) -> AppResult<(ArchiveFileEntry, Vec<u8>)> {
        let Some(norm_req) = sanitize_archive_entry_path(requested) else {
            return Err(AppError::new(
                "rexscript.subtitle.invalidArchiveSelection",
                format!("Rejected unsafe archive selection '{requested}'"),
                false,
                Some(serde_json::json!({ "fileName": requested })),
            ));
        };

        // 1. Prefer exact case-insensitive normalized path match (rejecting case-collision duplicates on Windows).
        let exact_matches: Vec<&SafeZipEntry> = self
            .entries
            .iter()
            .filter(|e| e.entry.path.eq_ignore_ascii_case(&norm_req))
            .collect();
        let chosen = if exact_matches.len() == 1 {
            exact_matches[0]
        } else if exact_matches.len() > 1 {
            return Err(AppError::new(
                "rexscript.subtitle.invalidArchiveSelection",
                format!("Ambiguous duplicate archive path '{norm_req}'"),
                false,
                Some(serde_json::json!({ "fileName": requested })),
            ));
        } else {
            // 2. Fall back to case-insensitive basename match only if strictly unique across the archive.
            let name_matches: Vec<&SafeZipEntry> = self
                .entries
                .iter()
                .filter(|e| e.entry.name.eq_ignore_ascii_case(&norm_req))
                .collect();
            match name_matches.len() {
                1 => name_matches[0],
                0 => {
                    return Err(AppError::new(
                        "rexscript.subtitle.invalidArchiveSelection",
                        format!("Selected archive entry '{requested}' not found in candidates"),
                        false,
                        Some(serde_json::json!({ "fileName": requested })),
                    ))
                }
                _ => {
                    return Err(AppError::new(
                        "rexscript.subtitle.invalidArchiveSelection",
                        format!(
                            "Ambiguous archive selection '{requested}' matches {} files; full path required",
                            name_matches.len()
                        ),
                        false,
                        Some(serde_json::json!({ "fileName": requested })),
                    ))
                }
            }
        };

        let bytes = self.extract_entry(chosen)?;
        Ok((chosen.entry.clone(), bytes))
    }

    fn extract_entry(&self, item: &SafeZipEntry) -> AppResult<Vec<u8>> {
        let lfh = item.local_header_offset;
        if lfh + 30 > self.raw.len() || read_u32_le(&self.raw, lfh) != Some(LFH_SIG) {
            return Err(AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                "Invalid ZIP Local File Header",
            ));
        }
        // Cross-check Local File Header against Central Directory identity (M2)
        let lfh_flags = read_u16_le(&self.raw, lfh + 6).unwrap_or(0);
        let lfh_method = read_u16_le(&self.raw, lfh + 8).unwrap_or(0);
        let lfh_crc = read_u32_le(&self.raw, lfh + 14).unwrap_or(0);
        let lfh_comp = read_u32_le(&self.raw, lfh + 18).unwrap_or(0) as usize;
        let lfh_uncomp = read_u32_le(&self.raw, lfh + 22).unwrap_or(0) as usize;
        let name_len = read_u16_le(&self.raw, lfh + 26).unwrap_or(0) as usize;
        let extra_len = read_u16_le(&self.raw, lfh + 28).unwrap_or(0) as usize;

        if lfh_method != item.method {
            return Err(AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                "ZIP Local File Header compression method mismatches Central Directory",
            ));
        }
        if (lfh_flags & 0x0008) != (item.flags & 0x0008) {
            return Err(AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                "ZIP Local File Header data-descriptor flag mismatches Central Directory",
            ));
        }
        // When bit 3 (data descriptor) is not set, sizes and CRC in LFH must match CD.
        if (lfh_flags & 0x0008) == 0
            && (lfh_crc != item.crc32
                || lfh_comp != item.compressed_size
                || lfh_uncomp != item.uncompressed_size)
        {
            return Err(AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                "ZIP Local File Header metadata mismatches Central Directory",
            ));
        }

        let name_start = lfh + 30;
        let name_end = name_start.checked_add(name_len).ok_or_else(|| {
            AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                "ZIP local header name overflow",
            )
        })?;
        if name_end > self.raw.len() || self.raw[name_start..name_end] != item.raw_name_bytes[..] {
            return Err(AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                "ZIP Local File Header entry name mismatches Central Directory",
            ));
        }

        let data_start = name_end.checked_add(extra_len).ok_or_else(|| {
            AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                "ZIP local header overflow",
            )
        })?;
        let data_end = data_start
            .checked_add(item.compressed_size)
            .ok_or_else(|| {
                AppError::non_retryable(
                    "rexscript.subtitle.invalidArchiveSelection",
                    "ZIP compressed data overflow",
                )
            })?;
        if data_end > self.raw.len() {
            return Err(AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                "ZIP entry payload extends beyond archive",
            ));
        }

        let compressed = &self.raw[data_start..data_end];
        let limit = item.uncompressed_size.min(MAX_SUBTITLE_UNCOMPRESSED_BYTES);
        let out = match item.method {
            0 => {
                if compressed.len() > MAX_SUBTITLE_UNCOMPRESSED_BYTES {
                    return Err(AppError::non_retryable(
                        "rexscript.subtitle.invalidArchiveSelection",
                        "Stored ZIP entry exceeds maximum subtitle size",
                    ));
                }
                compressed.to_vec()
            }
            8 => {
                let mut decoder = DeflateDecoder::new(compressed);
                let mut buf = Vec::with_capacity(limit.min(64 * 1024));
                let mut limited = (&mut decoder).take((MAX_SUBTITLE_UNCOMPRESSED_BYTES as u64) + 1);
                limited.read_to_end(&mut buf).map_err(|e| {
                    AppError::non_retryable(
                        "rexscript.subtitle.invalidArchiveSelection",
                        format!("Failed to inflate ZIP entry: {e}"),
                    )
                })?;
                if buf.len() > MAX_SUBTITLE_UNCOMPRESSED_BYTES {
                    return Err(AppError::non_retryable(
                        "rexscript.subtitle.invalidArchiveSelection",
                        "Decompressed ZIP entry exceeds maximum subtitle size",
                    ));
                }
                buf
            }
            _ => {
                return Err(AppError::non_retryable(
                    "rexscript.subtitle.invalidArchiveSelection",
                    format!("Unsupported ZIP compression method {}", item.method),
                ))
            }
        };

        if out.len() != item.uncompressed_size {
            return Err(AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                "ZIP entry decompressed size does not match declared uncompressed size",
            ));
        }

        let actual_crc = crc32fast::hash(&out);
        if actual_crc != item.crc32 {
            return Err(AppError::non_retryable(
                "rexscript.subtitle.invalidArchiveSelection",
                "ZIP entry CRC-32 verification failed",
            ));
        }

        Ok(out)
    }
}

/// Normalize and strictly validate a relative archive entry path.
/// Rejects path traversal, absolute paths, drive letters, NUL/control characters,
/// and Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`..`COM9`, `LPT1`..`LPT9`).
pub fn sanitize_archive_entry_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return None;
    }
    if trimmed.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return None;
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') {
        return None;
    }
    if trimmed.contains(':') {
        return None;
    }

    let replaced = trimmed.replace('\\', "/");
    let mut clean_parts = Vec::new();
    for seg in replaced.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return None;
        }
        // Reject Windows trailing dots/spaces on path segments (causes path normalization ambiguity)
        if seg.ends_with('.') || seg.ends_with(' ') {
            return None;
        }
        if is_windows_reserved_device_name(seg) {
            return None;
        }
        clean_parts.push(seg);
    }
    if clean_parts.is_empty() {
        return None;
    }
    Some(clean_parts.join("/"))
}

fn is_windows_reserved_device_name(segment: &str) -> bool {
    let stem = segment
        .split('.')
        .next()
        .unwrap_or(segment)
        .trim_end_matches([' ', '.'])
        .to_uppercase();
    matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM0"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "COM¹"
            | "COM²"
            | "COM³"
            | "LPT0"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
            | "LPT¹"
            | "LPT²"
            | "LPT³"
    )
}

fn read_u16_le(buf: &[u8], offset: usize) -> Option<u16> {
    let slice = buf.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(buf: &[u8], offset: usize) -> Option<u32> {
    let slice = buf.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}
