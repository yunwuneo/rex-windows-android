//! Header validation and credential redaction shared by the network and player.
#[derive(Debug, thiserror::Error)]
pub enum HeaderError {
    #[error("Invalid HTTP header: {reason}")]
    InvalidHeader { reason: String },
    #[error("Field '{field}' contains an interior NUL")]
    InteriorNul { field: &'static str },
}

pub fn validate_header_pair(key: &str, value: &str) -> Result<String, HeaderError> {
    let trimmed_key = key.trim();
    if trimmed_key.is_empty() {
        return Err(HeaderError::InvalidHeader {
            reason: "header name cannot be empty".to_string(),
        });
    }
    if trimmed_key.contains('\0') || value.contains('\0') {
        return Err(HeaderError::InteriorNul {
            field: "http-header-fields",
        });
    }
    if trimmed_key
        .chars()
        .any(|c| c == '\r' || c == '\n' || c == ':' || c.is_whitespace() || c.is_control())
    {
        return Err(HeaderError::InvalidHeader {
            reason: format!("header name '{trimmed_key}' contains illegal characters"),
        });
    }
    if value.contains('\r') || value.contains('\n') {
        return Err(HeaderError::InvalidHeader {
            reason: format!("header '{trimmed_key}' value contains CR/LF control characters"),
        });
    }
    Ok(format!("{trimmed_key}: {value}"))
}

/// Redact sensitive HTTP values, including mpv request header options.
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

    // 2. Mask everything after the first sensitive mpv option or HTTP header.
    let first_sensitive = [
        "http-header-fields-append",
        "http-header-fields",
        "referrer",
        "setting option 'user-agent'",
        "file-local-options/user-agent",
        "user-agent:",
        "referer:",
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
        "x-update-token:",
        "x-auth-token:",
        "x-access-token:",
    ]
    .into_iter()
    .filter_map(|marker| lower.find(marker).map(|pos| (pos, marker.len())))
    .min_by_key(|&(pos, _)| pos);
    if let Some((pos, len)) = first_sensitive {
        let prefix = &result[..pos + len];
        return format!("{prefix} [REDACTED]");
    }

    // 3. Mask bare `/v1/s/<token>` path fragments even without a scheme prefix (B6).
    result = redact_proxy_token_segments(&result);

    result
}

/// Mask `Token="..."`, `"Pw": "..."`, `"Password": "..."`, and `Pw="..."` inline fields (B6, M6).
/// Advances a cursor so multiple occurrences on the same line are all redacted, and handles
/// optional whitespace after `:` in JSON payloads.
#[doc(hidden)]
pub fn redact_inline_tokens_and_passwords(input: &str) -> String {
    let mut out = input.to_string();

    // 1. Key-equals-quoted patterns: `token="..."`, `pw="..."`, `proxy_auth="..."`, `api_key="..."`
    for needle in [
        "token=\"",
        "secret=\"",
        "passcode=\"",
        "pw=\"",
        "proxy_auth=\"",
        "api_key=\"",
        "apikey=\"",
    ] {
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
        "\"token\"",
        "\"secret\"",
        "\"passcode\"",
        "\"authorization\"",
        "\"openobserve_token\"",
        "\"x-update-token\"",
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

    // 3. Bare `Bearer <token>` / `Basic <base64>` credentials.
    out = redact_bare_auth_schemes(&out);

    out
}

fn redact_bare_auth_schemes(input: &str) -> String {
    let mut out = input.to_string();
    for scheme in ["bearer ", "basic "] {
        let mut cursor = 0usize;
        while cursor < out.len() {
            let lower = out[cursor..].to_ascii_lowercase();
            let Some(rel) = lower.find(scheme) else {
                break;
            };
            let abs_start = cursor + rel;
            if abs_start > 0 {
                let prev = out[..abs_start].chars().next_back().unwrap_or(' ');
                if prev.is_ascii_alphanumeric() || prev == '_' {
                    cursor = abs_start + scheme.len();
                    continue;
                }
            }
            let mut val_start = abs_start + scheme.len();
            while val_start < out.len() && out.as_bytes()[val_start] == b' ' {
                val_start += 1;
            }
            if out[val_start..].starts_with("[REDACTED]") {
                cursor = val_start + "[REDACTED]".len();
                continue;
            }
            let val_end = out[val_start..]
                .find(|c: char| {
                    c.is_ascii_whitespace()
                        || matches!(c, '"' | '\'' | ',' | ';' | ')' | ']' | '}')
                })
                .map(|r| val_start + r)
                .unwrap_or(out.len());
            let candidate = &out[val_start..val_end];
            let looks_like_token = candidate.len() >= 8
                && candidate.bytes().all(|b| {
                    b.is_ascii_alphanumeric()
                        || matches!(b, b'.' | b'_' | b'-' | b'+' | b'/' | b'=' | b'~')
                });
            if looks_like_token {
                out.replace_range(val_start..val_end, "[REDACTED]");
                cursor = (val_start + "[REDACTED]".len()).min(out.len());
            } else {
                cursor = val_end.max(val_start + 1).min(out.len());
            }
        }
    }
    out
}

/// Mask local OS user home directory names (e.g. `C:\Users\<user>\`, `C:\\Users\\<user>\\`, `/Users/<user>/`, `/home/<user>/`).
pub fn sanitize_user_paths(input: &str) -> String {
    let mut out = input.to_string();
    for marker in [":\\\\Users\\\\", ":\\Users\\", ":/Users/", "/Users/", "/home/"] {
        let mut cursor = 0usize;
        while cursor < out.len() {
            let lower = out[cursor..].to_ascii_lowercase();
            let marker_lower = marker.to_ascii_lowercase();
            let Some(rel) = lower.find(&marker_lower) else {
                break;
            };
            let abs_marker = cursor + rel;
            if marker.starts_with(":\\") || marker.starts_with(":/") {
                let valid_drive = abs_marker >= 1
                    && out.as_bytes()[abs_marker - 1].is_ascii_alphabetic()
                    && (abs_marker == 1
                        || !out[..abs_marker - 1]
                            .chars()
                            .next_back()
                            .is_some_and(|c| c.is_ascii_alphanumeric()));
                if !valid_drive {
                    cursor = abs_marker + marker.len();
                    continue;
                }
            } else if abs_marker > 0 {
                let prev = out[..abs_marker].chars().next_back().unwrap_or(' ');
                if prev.is_ascii_alphanumeric() || prev == ':' {
                    cursor = abs_marker + marker.len();
                    continue;
                }
            }
            let name_start = abs_marker + marker.len();
            if out[name_start..].starts_with("[REDACTED]") {
                cursor = name_start + "[REDACTED]".len();
                continue;
            }
            let name_end = out[name_start..]
                .find(|c: char| {
                    c == '\\'
                        || c == '/'
                        || c.is_ascii_whitespace()
                        || matches!(c, '"' | '\'' | '<' | '>' | ')' | ']')
                })
                .map(|r| name_start + r)
                .unwrap_or(out.len());
            if name_end > name_start {
                out.replace_range(name_start..name_end, "[REDACTED]");
                cursor = (name_start + "[REDACTED]".len()).min(out.len());
            } else {
                cursor = name_start;
            }
        }
    }
    out
}

/// Mask loopback capability path tokens anywhere in a string (B6, idempotent).
fn redact_proxy_token_segments(input: &str) -> String {
    let mut cur = input.to_string();
    for prefix in ["/v1/s/", "/v1/p/", "/rex-smb/"] {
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

#[cfg(test)]
#[test]
fn source_headers_and_mpv_options_are_redacted() {
    for (line, prefix) in [
        (
            "Setting option 'user-agent' = 'private-ua'",
            "Setting option 'user-agent'",
        ),
        (
            "Set file-local-options/user-agent=private-ua",
            "Set file-local-options/user-agent",
        ),
        ("Request USER-AGENT: private-ua", "Request USER-AGENT:"),
        ("Referer: https://example.com/private", "Referer:"),
        ("Set referrer=https://example.com/private", "Set referrer"),
        (
            "User-Agent: private-ua referrer=private-referrer",
            "User-Agent:",
        ),
        (
            "Authorization: private-token file-local-options/user-agent=private-ua",
            "Authorization:",
        ),
    ] {
        assert_eq!(sanitize_log_message(line), format!("{prefix} [REDACTED]"));
    }
}

#[cfg(test)]
#[test]
fn android_smb_lease_is_redacted() {
    let token = "A".repeat(43);
    let message = format!("Source http://127.0.0.1:8765/rex-smb/{token}/test%20movie.mkv");
    let output = sanitize_log_message(&message);
    assert!(!output.contains(&token));
    assert!(output.contains("test%20movie.mkv"));
}

#[cfg(test)]
#[test]
fn extra_tokens_json_keys_and_user_paths_are_redacted() {
    let raw = r#"{"token":"secret12345","passcode":"o2oi_abcd1234","ok":"keep"} X-Update-Token: topsecret Bearer abcdefgh123456 Basic dXNlcjpwYXNz"#;
    let sanitized = sanitize_log_message(raw);
    assert!(!sanitized.contains("secret12345"));
    assert!(!sanitized.contains("o2oi_abcd1234"));
    assert!(!sanitized.contains("topsecret"));
    assert!(!sanitized.contains("abcdefgh123456"));
    assert!(!sanitized.contains("dXNlcjpwYXNz"));
    assert!(sanitized.contains("\"ok\":\"keep\""));

    let msg_basic = sanitize_log_message("Basic auth failed");
    assert_eq!(msg_basic, "Basic auth failed");

    let path_win = sanitize_user_paths(r"Failed opening C:\Users\alice\AppData\Local\Rex\rex.db");
    assert_eq!(path_win, r"Failed opening C:\Users\[REDACTED]\AppData\Local\Rex\rex.db");

    let path_win_escaped = sanitize_user_paths(r#"Debug("C:\\Users\\alice\\rex.db")"#);
    assert_eq!(path_win_escaped, r#"Debug("C:\\Users\\[REDACTED]\\rex.db")"#);

    let path_mac = sanitize_user_paths("File /Users/bob/Movies/demo.mkv and /home/carol/.env");
    assert_eq!(path_mac, "File /Users/[REDACTED]/Movies/demo.mkv and /home/[REDACTED]/.env");
}
