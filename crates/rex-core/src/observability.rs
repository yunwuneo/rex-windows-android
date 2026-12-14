//! Structured observability & asynchronous OpenObserve HTTP JSON exporter.
//!
//! All logs (runtime, access, exceptions, audit) are serialized into a consistent
//! schema and delivered asynchronously to a single OpenObserve stream:
//! `POST <endpoint>/api/<org>/<stream>/_json`.

use std::collections::HashMap;
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use base64::Engine as _;
use crossbeam_channel::{Receiver, Sender};
use reqwest::header::{HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use reqwest::{redirect, Client};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;
use url::Url;
use zeroize::Zeroizing;

use crate::redact::{sanitize_log_message, sanitize_user_paths};

const DEFAULT_ORG: &str = "default";
const DEFAULT_STREAM: &str = "rex-windows";
const DEFAULT_SERVICE: &str = "rex-windows";
const DEFAULT_LEVEL: &str = "info";
const MAX_DOTENV_BYTES: usize = 64 * 1024;
const QUEUE_CAPACITY: usize = 2048;
const MAX_BATCH_RECORDS: usize = 50;
const MAX_BATCH_BYTES: usize = 256 * 1024;
const FLUSH_INTERVAL: Duration = Duration::from_secs(2);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_MESSAGE_BYTES: usize = 4096;
const MAX_FIELDS_JSON_BYTES: usize = 8192;
const AUTH_ERROR_BACKOFF: Duration = Duration::from_secs(300);

/// Validated OpenObserve ingestion configuration.
#[derive(Clone)]
pub struct OpenObserveConfig {
    pub enabled: bool,
    pub endpoint: Url,
    pub ingest_url: Url,
    pub org: String,
    pub stream: String,
    pub env: String,
    pub service: String,
    pub level: String,
    pub allow_http: bool,
    username: Zeroizing<String>,
    token: Zeroizing<String>,
    auth_header: Zeroizing<String>,
}

impl fmt::Debug for OpenObserveConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenObserveConfig")
            .field("enabled", &self.enabled)
            .field("endpoint", &self.endpoint.as_str())
            .field("ingest_url", &self.ingest_url.as_str())
            .field("org", &self.org)
            .field("stream", &self.stream)
            .field("env", &self.env)
            .field("service", &self.service)
            .field("level", &self.level)
            .field("allow_http", &self.allow_http)
            .field("username", &"[REDACTED]")
            .field("token", &"[REDACTED]")
            .finish()
    }
}

impl OpenObserveConfig {
    /// Load configuration from process environment variables.
    ///
    /// In debug non-test builds only (`debug_assertions && not(test)`), falls back
    /// to a local `.env` file when process variables are absent. Release builds and
    /// unit tests never auto-load `.env`.
    pub fn from_env() -> Option<Self> {
        #[cfg(all(debug_assertions, not(any(test, feature = "test-support"))))]
        let dotenv_map = load_debug_dotenv_map();
        #[cfg(not(all(debug_assertions, not(any(test, feature = "test-support")))))]
        let dotenv_map: HashMap<String, Zeroizing<String>> = HashMap::new();

        Self::from_lookup(|key| {
            if let Ok(val) = std::env::var(key) {
                return Some(Zeroizing::new(val));
            }
            dotenv_map.get(key).cloned()
        })
    }

    /// Explicitly load configuration from a specific `.env` file (process env overrides).
    pub fn from_dotenv_file(path: &Path) -> Result<Option<Self>, String> {
        let dotenv_map = read_dotenv_file(path)?;
        Ok(Self::from_lookup(|key| {
            if let Ok(val) = std::env::var(key) {
                return Some(Zeroizing::new(val));
            }
            dotenv_map.get(key).cloned()
        }))
    }

    /// Construct a validated configuration directly from parts (used by tests & explicit callers).
    #[allow(clippy::too_many_arguments)]
    pub fn from_parts(
        endpoint: &str,
        org: &str,
        stream: &str,
        env: &str,
        service: &str,
        level: &str,
        username: &str,
        token: &str,
        allow_http: bool,
    ) -> Result<Self, String> {
        let parsed_endpoint = validate_endpoint_url(endpoint, allow_http)?;
        let org_clean = validate_identifier(org, "OPENOBSERVE_ORG")?;
        let stream_clean = validate_identifier(stream, "OPENOBSERVE_STREAM")?;
        let env_clean = non_empty_trimmed(env, default_env_name());
        let service_clean = non_empty_trimmed(service, DEFAULT_SERVICE);
        let level_clean = normalize_level(level);
        let user_clean = username.trim();
        let token_clean = token.trim();
        if token_clean.is_empty() || is_placeholder_value(token_clean) {
            return Err("OPENOBSERVE_TOKEN is missing or placeholder".to_string());
        }
        if is_placeholder_value(user_clean) {
            return Err("OPENOBSERVE_USERNAME is a placeholder".to_string());
        }

        let mut ingest_url = parsed_endpoint.clone();
        {
            let mut segments = ingest_url
                .path_segments_mut()
                .map_err(|_| "OPENOBSERVE_ENDPOINT cannot be a base URL".to_string())?;
            segments.pop_if_empty();
            segments.push("api");
            segments.push(&org_clean);
            segments.push(&stream_clean);
            segments.push("_json");
        }

        let auth_header = build_auth_header(user_clean, token_clean);

        Ok(Self {
            enabled: true,
            endpoint: parsed_endpoint,
            ingest_url,
            org: org_clean,
            stream: stream_clean,
            env: env_clean,
            service: service_clean,
            level: level_clean.to_string(),
            allow_http,
            username: Zeroizing::new(user_clean.to_string()),
            token: Zeroizing::new(token_clean.to_string()),
            auth_header,
        })
    }

    fn from_lookup<F>(lookup: F) -> Option<Self>
    where
        F: Fn(&str) -> Option<Zeroizing<String>>,
    {
        let enabled_raw = lookup("OPENOBSERVE_ENABLED")?;
        if !parse_bool_flag(&enabled_raw) {
            return None;
        }

        let endpoint = lookup("OPENOBSERVE_ENDPOINT")?;
        let token = lookup("OPENOBSERVE_TOKEN")?;
        let username = lookup("OPENOBSERVE_USERNAME").unwrap_or_else(|| Zeroizing::new(String::new()));
        let org = lookup("OPENOBSERVE_ORG").unwrap_or_else(|| Zeroizing::new(DEFAULT_ORG.to_string()));
        let stream =
            lookup("OPENOBSERVE_STREAM").unwrap_or_else(|| Zeroizing::new(DEFAULT_STREAM.to_string()));
        let env_val =
            lookup("OPENOBSERVE_ENV").unwrap_or_else(|| Zeroizing::new(default_env_name().to_string()));
        let service = lookup("OPENOBSERVE_SERVICE")
            .unwrap_or_else(|| Zeroizing::new(DEFAULT_SERVICE.to_string()));
        let level =
            lookup("OPENOBSERVE_LEVEL").unwrap_or_else(|| Zeroizing::new(DEFAULT_LEVEL.to_string()));

        let allow_http = cfg!(debug_assertions) && is_loopback_http(&endpoint);
        Self::from_parts(
            &endpoint,
            &org,
            &stream,
            &env_val,
            &service,
            &level,
            &username,
            &token,
            allow_http,
        )
        .ok()
    }

    /// Return sensitive secrets held by this config for last-mile scrubbing.
    pub fn redaction_secrets(&self) -> [&str; 2] {
        [self.token.as_str(), self.auth_header.as_str()]
    }

    pub fn token_for_scrubbing(&self) -> &str {
        self.token.as_str()
    }

    pub fn username_is_set(&self) -> bool {
        !self.username.is_empty()
    }
}

fn default_env_name() -> &'static str {
    if cfg!(debug_assertions) {
        "development"
    } else {
        "production"
    }
}

fn parse_bool_flag(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn non_empty_trimmed(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

fn is_placeholder_value(val: &str) -> bool {
    let t = val.trim();
    t.starts_with('<') && t.ends_with('>')
}

fn is_loopback_http(raw: &str) -> bool {
    let Ok(url) = Url::parse(raw.trim()) else {
        return false;
    };
    if url.scheme() != "http" {
        return false;
    }
    match url.host() {
        Some(url::Host::Domain(host)) => host.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

fn validate_endpoint_url(raw: &str, allow_http: bool) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("OPENOBSERVE_ENDPOINT is empty".to_string());
    }
    let url = Url::parse(trimmed).map_err(|e| format!("Invalid OPENOBSERVE_ENDPOINT: {e}"))?;
    match url.scheme() {
        "https" => {}
        "http" if allow_http => {}
        "http" => {
            return Err("OPENOBSERVE_ENDPOINT must use https://".to_string());
        }
        other => {
            return Err(format!("Unsupported OPENOBSERVE_ENDPOINT scheme: {other}"));
        }
    }
    if url.host_str().is_none() {
        return Err("OPENOBSERVE_ENDPOINT missing host".to_string());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("OPENOBSERVE_ENDPOINT must not embed credentials".to_string());
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err("OPENOBSERVE_ENDPOINT must not contain query or fragment".to_string());
    }
    Ok(url)
}

fn validate_identifier(raw: &str, name: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err(format!("{name} length must be 1..=128"));
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        || trimmed == "."
        || trimmed == ".."
    {
        return Err(format!("{name} contains illegal characters"));
    }
    Ok(trimmed.to_string())
}

fn build_auth_header(username: &str, token: &str) -> Zeroizing<String> {
    if !username.is_empty() {
        let mut raw = Zeroizing::new(format!("{username}:{token}"));
        let encoded = base64::engine::general_purpose::STANDARD.encode(raw.as_bytes());
        zeroize::Zeroize::zeroize(&mut *raw);
        Zeroizing::new(format!("Basic {encoded}"))
    } else if token.starts_with("Basic ") || token.starts_with("Bearer ") {
        Zeroizing::new(token.to_string())
    } else {
        Zeroizing::new(format!("Bearer {token}"))
    }
}

#[cfg(all(debug_assertions, not(any(test, feature = "test-support"))))]
fn load_debug_dotenv_map() -> HashMap<String, Zeroizing<String>> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join(".env"));
    }
    if let Some(workspace_root) = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
    {
        let root_env = workspace_root.join(".env");
        if !candidates.iter().any(|p| p == &root_env) {
            candidates.push(root_env);
        }
    }
    for candidate in candidates {
        if candidate.is_file() {
            if let Ok(map) = read_dotenv_file(&candidate) {
                return map;
            }
        }
    }
    HashMap::new()
}

/// Read and parse a `.env` file into memory without modifying process env vars.
pub fn read_dotenv_file(path: &Path) -> Result<HashMap<String, Zeroizing<String>>, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Failed reading metadata: {e}"))?;
    if meta.len() as usize > MAX_DOTENV_BYTES {
        return Err(format!(".env file exceeds {MAX_DOTENV_BYTES} bytes limit"));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Failed reading .env: {e}"))?;
    if bytes.len() > MAX_DOTENV_BYTES {
        return Err(format!(".env file exceeds {MAX_DOTENV_BYTES} bytes limit"));
    }
    let text = String::from_utf8(bytes).map_err(|_| ".env file is not valid UTF-8".to_string())?;
    Ok(parse_dotenv_str(&text))
}

/// Parse `.env` contents (supports UTF-8 BOM, CRLF, quoted values, and `#` inside passcodes).
pub fn parse_dotenv_str(content: &str) -> HashMap<String, Zeroizing<String>> {
    let mut map = HashMap::new();
    let stripped_bom = content.strip_prefix('\u{feff}').unwrap_or(content);
    for raw_line in stripped_bom.lines() {
        let line = raw_line.trim_end_matches('\r').trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").map(str::trim_start).unwrap_or(line);
        let Some((raw_key, raw_val)) = line.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        if key.is_empty()
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            continue;
        }
        let val = raw_val.trim();
        let unquoted = if val.len() >= 2
            && ((val.starts_with('"') && val.ends_with('"'))
                || (val.starts_with('\'') && val.ends_with('\'')))
        {
            &val[1..val.len() - 1]
        } else {
            val
        };
        map.insert(key.to_string(), Zeroizing::new(unquoted.to_string()));
    }
    map
}

/// Normalize level strictly into `debug | info | warn | error`.
pub fn normalize_level(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "trace" | "debug" => "debug",
        "warn" | "warning" => "warn",
        "error" | "fatal" => "error",
        _ => "info",
    }
}

/// Classify `log_type` strictly into `runtime | access | exception | audit`.
pub fn classify_log_type(
    explicit: Option<&str>,
    level: &str,
    module: &str,
    has_error: bool,
    has_http: bool,
) -> &'static str {
    if let Some(exp) = explicit {
        match exp.trim().to_ascii_lowercase().as_str() {
            "runtime" => return "runtime",
            "access" => return "access",
            "exception" => return "exception",
            "audit" => return "audit",
            _ => {}
        }
    }
    if level == "error" || has_error {
        return "exception";
    }
    let m = module.to_ascii_lowercase();
    if has_http
        || m.contains("media_client")
        || m.contains("sources::proxy")
        || m.contains("::http")
        || m.contains("rexscript::net")
    {
        return "access";
    }
    if m.contains("secrets") || m.contains("auth") || m.contains("login") || m.contains("logout") {
        return "audit";
    }
    "runtime"
}

/// Canonical OpenObserve JSON log event with uniform field types across the stream.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OpenObserveLogRecord {
    pub timestamp: String,
    pub level: String,
    pub log_type: String,
    pub env: String,
    pub service: String,
    pub module: String,
    pub message: String,
    pub app_version: String,
    pub platform: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_method: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http_status: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields_json: Option<String>,
}

impl OpenObserveLogRecord {
    pub fn now_timestamp_rfc3339() -> String {
        OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .unwrap_or_else(|_| "1970-01-01T00:00:00Z".to_string())
    }
}

/// Truncate UTF-8 text cleanly on a character boundary within `max_bytes`.
pub fn truncate_utf8(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_string();
    }
    if max_bytes <= 3 {
        let mut end = max_bytes;
        while end > 0 && !input.is_char_boundary(end) {
            end -= 1;
        }
        return input[..end].to_string();
    }
    let mut end = max_bytes - 3;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = String::with_capacity(end + 3);
    out.push_str(&input[..end]);
    out.push_str("...");
    out
}

/// Identify field keys whose values must always be replaced with `[REDACTED]`.
pub fn is_sensitive_field_key(key: &str) -> bool {
    let lower = key.trim().to_ascii_lowercase();
    lower == "pw"
        || lower.ends_with("_pw")
        || [
            "token",
            "password",
            "passwd",
            "secret",
            "authorization",
            "cookie",
            "api_key",
            "apikey",
            "proxy_auth",
            "proxyauth",
            "passcode",
            "credential",
            "private_key",
            "signature",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
}

fn scrub_extra_secrets(input: &str, extra_secrets: &[&str]) -> String {
    let mut cur = input.to_string();
    for secret in extra_secrets {
        if !secret.is_empty() && cur.contains(secret) {
            cur = cur.replace(secret, "[REDACTED]");
        }
    }
    cur
}

/// Sanitize and bound a text value before export.
pub fn sanitize_text_for_export(raw: &str, extra_secrets: &[&str], max_bytes: usize) -> String {
    let scrubbed = scrub_extra_secrets(raw, extra_secrets);
    let redacted = sanitize_log_message(&scrubbed);
    let path_masked = sanitize_user_paths(&redacted);
    let final_scrub = scrub_extra_secrets(&path_masked, extra_secrets);
    truncate_utf8(&final_scrub, max_bytes)
}

fn sanitize_json_value(value: Value, extra_secrets: &[&str]) -> Value {
    match value {
        Value::String(s) => Value::String(sanitize_text_for_export(&s, extra_secrets, MAX_MESSAGE_BYTES)),
        Value::Array(arr) => Value::Array(
            arr.into_iter()
                .map(|item| sanitize_json_value(item, extra_secrets))
                .collect(),
        ),
        Value::Object(obj) => {
            let mut clean = Map::new();
            for (k, v) in obj {
                if is_sensitive_field_key(&k) {
                    clean.insert(k, Value::String("[REDACTED]".to_string()));
                } else {
                    clean.insert(k, sanitize_json_value(v, extra_secrets));
                }
            }
            Value::Object(clean)
        }
        other => other,
    }
}

/// Sanitize structured key/value fields first, then serialize as bounded valid JSON.
pub fn sanitize_fields_to_json(
    fields: &[(String, Value)],
    extra_secrets: &[&str],
) -> Option<String> {
    if fields.is_empty() {
        return None;
    }
    let mut map = Map::new();
    for (k, v) in fields {
        if is_sensitive_field_key(k) {
            map.insert(k.clone(), Value::String("[REDACTED]".to_string()));
        } else {
            map.insert(k.clone(), sanitize_json_value(v.clone(), extra_secrets));
        }
    }
    let serialized = serde_json::to_string(&map).ok()?;
    if serialized.len() <= MAX_FIELDS_JSON_BYTES {
        return Some(serialized);
    }

    // Keep JSON syntactically valid even if oversized by fitting whole entries up to budget.
    let mut bounded = Map::new();
    bounded.insert("_truncated".to_string(), Value::Bool(true));
    for (k, v) in map {
        bounded.insert(k.clone(), v);
        if let Ok(candidate) = serde_json::to_string(&bounded) {
            if candidate.len() > MAX_FIELDS_JSON_BYTES {
                bounded.remove(&k);
                break;
            }
        }
    }
    serde_json::to_string(&bounded).ok()
}

enum ControlMsg {
    Flush(Sender<()>),
    Shutdown {
        ack: Sender<()>,
        deadline: Instant,
    },
}

/// Export diagnostics for tests and internal metrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExporterStats {
    pub dropped_count: u64,
    pub sent_batches: u64,
    pub failed_batches: u64,
}

/// Non-blocking, bounded asynchronous OpenObserve batch exporter.
pub struct OpenObserveExporter {
    config: OpenObserveConfig,
    enabled: Arc<AtomicBool>,
    tx: Sender<OpenObserveLogRecord>,
    ctrl_tx: Sender<ControlMsg>,
    worker: Mutex<Option<JoinHandle<()>>>,
    shutdown_once: AtomicBool,
    dropped_count: Arc<AtomicU64>,
    sent_batches: Arc<AtomicU64>,
    failed_batches: Arc<AtomicU64>,
}

impl fmt::Debug for OpenObserveExporter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenObserveExporter")
            .field("config", &self.config)
            .field("enabled", &self.is_enabled())
            .field("stats", &self.stats())
            .finish()
    }
}

impl OpenObserveExporter {
    /// Start the dedicated background exporter thread with recording enabled.
    pub fn start(config: OpenObserveConfig) -> Self {
        Self::start_with_enabled(config, true)
    }

    /// Start the dedicated background exporter thread in paused/off state (default for app boot).
    pub fn start_paused(config: OpenObserveConfig) -> Self {
        Self::start_with_enabled(config, false)
    }

    fn start_with_enabled(config: OpenObserveConfig, initial_enabled: bool) -> Self {
        let (tx, rx) = crossbeam_channel::bounded::<OpenObserveLogRecord>(QUEUE_CAPACITY);
        let (ctrl_tx, ctrl_rx) = crossbeam_channel::bounded::<ControlMsg>(16);
        let enabled = Arc::new(AtomicBool::new(initial_enabled));
        let dropped_count = Arc::new(AtomicU64::new(0));
        let sent_batches = Arc::new(AtomicU64::new(0));
        let failed_batches = Arc::new(AtomicU64::new(0));

        let cfg_clone = config.clone();
        let dropped_clone = Arc::clone(&dropped_count);
        let sent_clone = Arc::clone(&sent_batches);
        let failed_clone = Arc::clone(&failed_batches);

        let handle = thread::Builder::new()
            .name("rex-openobserve".to_string())
            .spawn(move || {
                run_exporter_worker(
                    cfg_clone,
                    rx,
                    ctrl_rx,
                    dropped_clone,
                    sent_clone,
                    failed_clone,
                );
            })
            .ok();

        Self {
            config,
            enabled,
            tx,
            ctrl_tx,
            worker: Mutex::new(handle),
            shutdown_once: AtomicBool::new(false),
            dropped_count,
            sent_batches,
            failed_batches,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn config(&self) -> &OpenObserveConfig {
        &self.config
    }

    pub fn stats(&self) -> ExporterStats {
        ExporterStats {
            dropped_count: self.dropped_count.load(Ordering::Relaxed),
            sent_batches: self.sent_batches.load(Ordering::Relaxed),
            failed_batches: self.failed_batches.load(Ordering::Relaxed),
        }
    }

    /// Enqueue a log record without blocking. Drops and counts on queue saturation.
    pub fn try_record(&self, mut record: OpenObserveLogRecord) -> bool {
        if !self.is_enabled() {
            return false;
        }
        if self.shutdown_once.load(Ordering::Acquire) {
            self.dropped_count.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let secrets = self.config.redaction_secrets();
        record.level = normalize_level(&record.level).to_string();
        record.log_type = classify_log_type(
            Some(&record.log_type),
            &record.level,
            &record.module,
            false,
            false,
        )
        .to_string();
        record.message = sanitize_text_for_export(&record.message, &secrets, MAX_MESSAGE_BYTES);
        if let Some(code) = record.error_code.take() {
            record.error_code = Some(sanitize_text_for_export(&code, &secrets, 128));
        }
        if let Some(fields_json) = record.fields_json.take() {
            let scrubbed = scrub_extra_secrets(&fields_json, &secrets);
            record.fields_json = if scrubbed.len() <= MAX_FIELDS_JSON_BYTES {
                Some(scrubbed)
            } else {
                Some(r#"{"_truncated":true}"#.to_string())
            };
        }

        match self.tx.try_send(record) {
            Ok(()) => true,
            Err(_) => {
                self.dropped_count.fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }

    /// Flush queued events up to `timeout` (non-terminating).
    pub fn flush(&self, timeout: Duration) {
        if self.shutdown_once.load(Ordering::Acquire) {
            return;
        }
        let (ack_tx, ack_rx) = crossbeam_channel::bounded(1);
        if self.ctrl_tx.try_send(ControlMsg::Flush(ack_tx)).is_ok() {
            let _ = ack_rx.recv_timeout(timeout);
        }
    }

    /// Idempotently flush queued events and stop the background worker within `timeout`.
    pub fn flush_and_shutdown(&self, timeout: Duration) {
        if self.shutdown_once.swap(true, Ordering::SeqCst) {
            return;
        }
        let deadline = Instant::now() + timeout;
        let (ack_tx, ack_rx) = crossbeam_channel::bounded(1);
        let _ = self.ctrl_tx.send_timeout(
            ControlMsg::Shutdown { ack: ack_tx, deadline },
            Duration::from_millis(50),
        );
        let remaining = deadline.saturating_duration_since(Instant::now());
        let _ = ack_rx.recv_timeout(remaining);

        if let Ok(mut guard) = self.worker.lock() {
            if let Some(handle) = guard.take() {
                if Instant::now() <= deadline {
                    let _ = handle.join();
                }
            }
        }
    }
}

impl Drop for OpenObserveExporter {
    fn drop(&mut self) {
        self.flush_and_shutdown(Duration::from_millis(300));
    }
}

struct WorkerTransport {
    client: Client,
    ingest_url: Url,
    auth_header: HeaderValue,
    backoff_until: Option<Instant>,
    consecutive_failures: u32,
}

impl WorkerTransport {
    fn new(config: &OpenObserveConfig) -> Option<Self> {
        let mut builder = crate::http_client::builder()
            .redirect(redirect::Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .http1_only()
            .pool_max_idle_per_host(1);

        #[cfg(any(feature = "tls-native", feature = "tls-rustls"))]
        {
            builder = builder.https_only(!config.allow_http);
        }

        let client = builder.build().ok()?;
        let mut auth_header = HeaderValue::from_str(&config.auth_header).ok()?;
        auth_header.set_sensitive(true);

        Some(Self {
            client,
            ingest_url: config.ingest_url.clone(),
            auth_header,
            backoff_until: None,
            consecutive_failures: 0,
        })
    }

    async fn send_batch(
        &mut self,
        batch: &[OpenObserveLogRecord],
        timeout: Duration,
        sent_batches: &AtomicU64,
        failed_batches: &AtomicU64,
        dropped_count: &AtomicU64,
    ) {
        if batch.is_empty() {
            return;
        }
        let now = Instant::now();
        if let Some(until) = self.backoff_until {
            if now < until {
                dropped_count.fetch_add(batch.len() as u64, Ordering::Relaxed);
                return;
            }
        }

        let Ok(payload) = serde_json::to_vec(batch) else {
            failed_batches.fetch_add(1, Ordering::Relaxed);
            dropped_count.fetch_add(batch.len() as u64, Ordering::Relaxed);
            return;
        };

        let result = self
            .client
            .post(self.ingest_url.clone())
            .header(CONTENT_TYPE, "application/json")
            .header(AUTHORIZATION, self.auth_header.clone())
            .timeout(timeout)
            .body(payload)
            .send()
            .await;

        match result {
            Ok(resp) if resp.status().is_success() => {
                self.consecutive_failures = 0;
                self.backoff_until = None;
                sent_batches.fetch_add(1, Ordering::Relaxed);
            }
            Ok(resp) if resp.status().as_u16() == 401 || resp.status().as_u16() == 403 => {
                self.consecutive_failures = self.consecutive_failures.saturating_add(1);
                self.backoff_until = Some(Instant::now() + AUTH_ERROR_BACKOFF);
                failed_batches.fetch_add(1, Ordering::Relaxed);
                dropped_count.fetch_add(batch.len() as u64, Ordering::Relaxed);
            }
            Ok(_) | Err(_) => {
                self.consecutive_failures = self.consecutive_failures.saturating_add(1);
                let shift = self.consecutive_failures.saturating_sub(1).min(5);
                let delay_secs = (2u64 << shift).min(60);
                self.backoff_until = Some(Instant::now() + Duration::from_secs(delay_secs));
                failed_batches.fetch_add(1, Ordering::Relaxed);
                dropped_count.fetch_add(batch.len() as u64, Ordering::Relaxed);
            }
        }
    }
}

fn run_exporter_worker(
    config: OpenObserveConfig,
    rx: Receiver<OpenObserveLogRecord>,
    ctrl_rx: Receiver<ControlMsg>,
    dropped_count: Arc<AtomicU64>,
    sent_batches: Arc<AtomicU64>,
    failed_batches: Arc<AtomicU64>,
) {
    // Defense-in-depth Layer 1: ensure this worker thread never routes tracing back into layers.
    let _no_trace = tracing::subscriber::set_default(tracing::subscriber::NoSubscriber::default());

    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };

    let Some(mut transport) = WorkerTransport::new(&config) else {
        return;
    };

    let mut batch: Vec<OpenObserveLogRecord> = Vec::with_capacity(MAX_BATCH_RECORDS);
    let mut batch_bytes: usize = 2; // `[]`
    let mut next_flush = Instant::now() + FLUSH_INTERVAL;

    loop {
        let wait_dur = next_flush.saturating_duration_since(Instant::now());
        crossbeam_channel::select_biased! {
            recv(ctrl_rx) -> msg => {
                match msg {
                    Ok(ControlMsg::Flush(ack)) => {
                        drain_into_batches(
                            &rt,
                            &mut transport,
                            &rx,
                            &mut batch,
                            &mut batch_bytes,
                            Instant::now() + REQUEST_TIMEOUT,
                            &sent_batches,
                            &failed_batches,
                            &dropped_count,
                        );
                        next_flush = Instant::now() + FLUSH_INTERVAL;
                        let _ = ack.send(());
                    }
                    Ok(ControlMsg::Shutdown { ack, deadline }) => {
                        drain_into_batches(
                            &rt,
                            &mut transport,
                            &rx,
                            &mut batch,
                            &mut batch_bytes,
                            deadline,
                            &sent_batches,
                            &failed_batches,
                            &dropped_count,
                        );
                        let _ = ack.send(());
                        break;
                    }
                    Err(_) => break,
                }
            }
            recv(rx) -> item => {
                match item {
                    Ok(rec) => {
                        let est = estimate_record_bytes(&rec);
                        if !batch.is_empty() && (batch.len() >= MAX_BATCH_RECORDS || batch_bytes + est > MAX_BATCH_BYTES) {
                            rt.block_on(transport.send_batch(&batch, REQUEST_TIMEOUT, &sent_batches, &failed_batches, &dropped_count));
                            batch.clear();
                            batch_bytes = 2;
                            next_flush = Instant::now() + FLUSH_INTERVAL;
                        }
                        batch_bytes += est;
                        batch.push(rec);
                        while batch.len() < MAX_BATCH_RECORDS && batch_bytes < MAX_BATCH_BYTES {
                            let Ok(more) = rx.try_recv() else {
                                break;
                            };
                            let more_est = estimate_record_bytes(&more);
                            if batch_bytes + more_est > MAX_BATCH_BYTES {
                                rt.block_on(transport.send_batch(&batch, REQUEST_TIMEOUT, &sent_batches, &failed_batches, &dropped_count));
                                batch.clear();
                                batch_bytes = 2;
                                next_flush = Instant::now() + FLUSH_INTERVAL;
                            }
                            batch_bytes += more_est;
                            batch.push(more);
                        }
                        if batch.len() >= MAX_BATCH_RECORDS || batch_bytes >= MAX_BATCH_BYTES {
                            rt.block_on(transport.send_batch(&batch, REQUEST_TIMEOUT, &sent_batches, &failed_batches, &dropped_count));
                            batch.clear();
                            batch_bytes = 2;
                            next_flush = Instant::now() + FLUSH_INTERVAL;
                        }
                    }
                    Err(_) => {
                        if !batch.is_empty() {
                            rt.block_on(transport.send_batch(&batch, REQUEST_TIMEOUT, &sent_batches, &failed_batches, &dropped_count));
                            batch.clear();
                        }
                        break;
                    }
                }
            }
            default(wait_dur) => {
                if !batch.is_empty() {
                    rt.block_on(transport.send_batch(&batch, REQUEST_TIMEOUT, &sent_batches, &failed_batches, &dropped_count));
                    batch.clear();
                    batch_bytes = 2;
                }
                next_flush = Instant::now() + FLUSH_INTERVAL;
            }
        }
    }

    drop(transport);
    rt.shutdown_timeout(Duration::from_millis(200));
}

#[allow(clippy::too_many_arguments)]
fn drain_into_batches(
    rt: &tokio::runtime::Runtime,
    transport: &mut WorkerTransport,
    rx: &Receiver<OpenObserveLogRecord>,
    batch: &mut Vec<OpenObserveLogRecord>,
    batch_bytes: &mut usize,
    deadline: Instant,
    sent_batches: &AtomicU64,
    failed_batches: &AtomicU64,
    dropped_count: &AtomicU64,
) {
    let mut drained = 0usize;
    while drained < QUEUE_CAPACITY {
        let Ok(rec) = rx.try_recv() else {
            break;
        };
        drained += 1;
        let est = estimate_record_bytes(&rec);
        if !batch.is_empty() && (batch.len() >= MAX_BATCH_RECORDS || *batch_bytes + est > MAX_BATCH_BYTES) {
            let now = Instant::now();
            if now >= deadline {
                dropped_count.fetch_add(batch.len() as u64 + 1, Ordering::Relaxed);
                batch.clear();
                *batch_bytes = 2;
                break;
            }
            let req_timeout = deadline
                .saturating_duration_since(now)
                .clamp(Duration::from_millis(50), REQUEST_TIMEOUT);
            rt.block_on(transport.send_batch(batch, req_timeout, sent_batches, failed_batches, dropped_count));
            batch.clear();
            *batch_bytes = 2;
        }
        *batch_bytes += est;
        batch.push(rec);
    }

    if !batch.is_empty() {
        let now = Instant::now();
        if now >= deadline {
            dropped_count.fetch_add(batch.len() as u64, Ordering::Relaxed);
            batch.clear();
            *batch_bytes = 2;
            return;
        }
        let req_timeout = deadline
            .saturating_duration_since(now)
            .clamp(Duration::from_millis(50), REQUEST_TIMEOUT);
        rt.block_on(transport.send_batch(batch, req_timeout, sent_batches, failed_batches, dropped_count));
        batch.clear();
        *batch_bytes = 2;
    }
}

fn estimate_record_bytes(rec: &OpenObserveLogRecord) -> usize {
    256 + rec.message.len()
        + rec.module.len()
        + rec.fields_json.as_ref().map_or(0, String::len)
        + rec.trace_id.as_ref().map_or(0, String::len)
        + rec.request_id.as_ref().map_or(0, String::len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn sample_record(msg: &str) -> OpenObserveLogRecord {
        OpenObserveLogRecord {
            timestamp: OpenObserveLogRecord::now_timestamp_rfc3339(),
            level: "info".to_string(),
            log_type: "runtime".to_string(),
            env: "test".to_string(),
            service: "rex-windows".to_string(),
            module: "rex_core::observability::tests".to_string(),
            message: msg.to_string(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            platform: std::env::consts::OS.to_string(),
            trace_id: Some("trace-1".to_string()),
            request_id: Some("req-1".to_string()),
            http_method: Some("GET".to_string()),
            http_status: Some(200),
            duration_ms: Some(12),
            error_code: None,
            fields_json: None,
        }
    }

    #[test]
    fn dotenv_parser_handles_bom_crlf_quotes_and_hash_in_token() {
        let raw = "\u{feff}# comment\r\nOPENOBSERVE_ENABLED=true\r\nexport OPENOBSERVE_USERNAME = \"svc.default@sa.internal\"\r\nOPENOBSERVE_TOKEN='o2oi_abc#def=123'\r\n";
        let parsed = parse_dotenv_str(raw);
        assert_eq!(parsed.get("OPENOBSERVE_ENABLED").map(|s| s.as_str()), Some("true"));
        assert_eq!(
            parsed.get("OPENOBSERVE_USERNAME").map(|s| s.as_str()),
            Some("svc.default@sa.internal")
        );
        assert_eq!(
            parsed.get("OPENOBSERVE_TOKEN").map(|s| s.as_str()),
            Some("o2oi_abc#def=123")
        );
    }

    #[test]
    fn config_rejects_placeholders_and_invalid_endpoints_and_redacts_debug() {
        let err_http = OpenObserveConfig::from_parts(
            "http://ingest.example.com",
            "default",
            "rex-windows",
            "production",
            "rex-windows",
            "info",
            "user",
            "secret-tok",
            false,
        );
        assert!(err_http.is_err());

        let err_placeholder = OpenObserveConfig::from_parts(
            "https://ingest.neo7.cn",
            "default",
            "rex-windows",
            "production",
            "rex-windows",
            "info",
            "user",
            "<your-token>",
            false,
        );
        assert!(err_placeholder.is_err());

        let err_traversal = OpenObserveConfig::from_parts(
            "https://ingest.neo7.cn",
            "default",
            "../evil",
            "production",
            "rex-windows",
            "info",
            "user",
            "real-secret-token",
            false,
        );
        assert!(err_traversal.is_err());

        let ok_cfg = OpenObserveConfig::from_parts(
            "https://ingest.neo7.cn",
            "default",
            "rex-windows",
            "production",
            "rex-windows",
            "warn",
            "sa.default@sa.internal",
            "super-secret-value",
            false,
        )
        .unwrap();
        assert_eq!(
            ok_cfg.ingest_url.as_str(),
            "https://ingest.neo7.cn/api/default/rex-windows/_json"
        );
        let debug_str = format!("{ok_cfg:?}");
        assert!(!debug_str.contains("super-secret-value"));
        assert!(!debug_str.contains("sa.default@sa.internal"));

        assert!(is_loopback_http("http://127.0.0.1:5080"));
        assert!(is_loopback_http("http://localhost:5080"));
        assert!(is_loopback_http("http://[::1]:5080"));
        assert!(!is_loopback_http("http://ingest.neo7.cn"));
    }

    #[test]
    fn fields_sanitization_preserves_valid_json_and_masks_secrets() {
        let fields = vec![
            ("token".to_string(), Value::String("raw-tok".to_string())),
            (
                "detail".to_string(),
                Value::String(r#"Failed https://user:pw@host/v1/s/abc123?auth=1 C:\Users\alice\file.txt"#.to_string()),
            ),
            ("count".to_string(), Value::Number(42.into())),
        ];
        let json_str = sanitize_fields_to_json(&fields, &["extra-secret"]).unwrap();
        let parsed: Map<String, Value> = serde_json::from_str(&json_str).unwrap();
        assert_eq!(parsed.get("token").and_then(Value::as_str), Some("[REDACTED]"));
        let detail = parsed.get("detail").and_then(Value::as_str).unwrap();
        assert!(!detail.contains("pw"));
        assert!(!detail.contains("abc123"));
        assert!(!detail.contains("alice"));
        assert_eq!(parsed.get("count").and_then(Value::as_i64), Some(42));
    }

    #[test]
    fn mock_http_batch_delivery_and_basic_auth() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();

        let (addr, rx_req) = rt.block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let (tx_req, rx_req) = tokio::sync::oneshot::channel::<String>();
            tokio::spawn(async move {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = vec![0u8; 8192];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req_text = String::from_utf8_lossy(&buf[..n]).to_string();
                    let _ = tx_req.send(req_text);
                    let resp = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
                    let _ = sock.write_all(resp.as_bytes()).await;
                }
            });
            (addr, rx_req)
        });

        let cfg = OpenObserveConfig::from_parts(
            &format!("http://{addr}"),
            "default",
            "rex-windows",
            "test",
            "rex-windows",
            "info",
            "testuser",
            "testpass",
            true,
        )
        .unwrap();

        let exporter = Arc::new(OpenObserveExporter::start(cfg));
        let mut rec = sample_record("hello testpass Bearer secret123456");
        rec.fields_json = sanitize_fields_to_json(
            &[("api_key".to_string(), Value::String("secret".to_string()))],
            exporter.config().redaction_secrets().as_slice(),
        );
        assert!(exporter.try_record(rec));

        let exp_for_flush = Arc::clone(&exporter);
        let raw_req = rt.block_on(async move {
            tokio::task::spawn_blocking(move || {
                exp_for_flush.flush_and_shutdown(Duration::from_secs(2));
            })
            .await
            .unwrap();
            rx_req.await.unwrap()
        });
        let stats = exporter.stats();

        assert_eq!(stats.sent_batches, 1);
        assert_eq!(stats.failed_batches, 0);
        assert!(raw_req.starts_with("POST /api/default/rex-windows/_json HTTP/1.1"));
        let expected_auth = format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode("testuser:testpass")
        );
        assert!(raw_req.to_ascii_lowercase().contains(&expected_auth.to_ascii_lowercase()));
        assert!(!raw_req.contains("testpass"));
        assert!(!raw_req.contains("secret123456"));
        let (_, body) = raw_req.split_once("\r\n\r\n").unwrap();
        let arr: Vec<OpenObserveLogRecord> = serde_json::from_str(body).unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0].log_type, "runtime");
        assert_eq!(arr[0].http_status, Some(200));
    }

    #[test]
    fn exporter_rejects_302_redirect_and_never_forwards_auth() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();

        let (addr1, rx_hits2) = rt.block_on(async {
            let l1 = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let l2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let a1 = l1.local_addr().unwrap();
            let a2 = l2.local_addr().unwrap();
            let (tx2, rx2) = tokio::sync::oneshot::channel::<bool>();

            tokio::spawn(async move {
                if let Ok((mut sock, _)) = l1.accept().await {
                    let mut buf = [0u8; 4096];
                    let _ = sock.read(&mut buf).await;
                    let resp = format!(
                        "HTTP/1.1 302 Found\r\nLocation: http://{a2}/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                }
            });
            tokio::spawn(async move {
                let hit = tokio::time::timeout(Duration::from_millis(400), l2.accept())
                    .await
                    .is_ok();
                let _ = tx2.send(hit);
            });
            (a1, rx2)
        });

        let cfg = OpenObserveConfig::from_parts(
            &format!("http://{addr1}"),
            "default",
            "rex-windows",
            "test",
            "rex-windows",
            "info",
            "u",
            "p",
            true,
        )
        .unwrap();
        let exporter = Arc::new(OpenObserveExporter::start(cfg));
        assert!(exporter.try_record(sample_record("redirect test")));
        let exp_for_flush = Arc::clone(&exporter);
        let hit_redirect_target = rt.block_on(async move {
            tokio::task::spawn_blocking(move || {
                exp_for_flush.flush_and_shutdown(Duration::from_secs(2));
            })
            .await
            .unwrap();
            rx_hits2.await.unwrap()
        });

        assert_eq!(exporter.stats().failed_batches, 1);
        assert_eq!(exporter.stats().sent_batches, 0);
        assert!(!hit_redirect_target);
    }

    #[test]
    fn full_queue_drops_non_blocking_and_shutdown_respects_timeout() {
        let cfg = OpenObserveConfig::from_parts(
            "http://127.0.0.1:9",
            "default",
            "rex-windows",
            "test",
            "rex-windows",
            "info",
            "u",
            "p",
            true,
        )
        .unwrap();
        let exporter = OpenObserveExporter::start(cfg);
        for i in 0..(QUEUE_CAPACITY + 200) {
            exporter.try_record(sample_record(&format!("msg-{i}")));
        }
        assert!(exporter.stats().dropped_count >= 1);

        let start = Instant::now();
        exporter.flush_and_shutdown(Duration::from_millis(250));
        assert!(start.elapsed() < Duration::from_millis(900));
    }

    #[test]
    fn paused_exporter_defaults_to_disabled_until_toggled() {
        let cfg = OpenObserveConfig::from_parts(
            "http://127.0.0.1:9",
            "default",
            "rex-windows",
            "test",
            "rex-windows",
            "info",
            "u",
            "p",
            true,
        )
        .unwrap();
        let exporter = OpenObserveExporter::start_paused(cfg);
        assert!(!exporter.is_enabled());
        assert!(!exporter.try_record(sample_record("ignored while disabled")));
        assert_eq!(exporter.stats().dropped_count, 0);

        exporter.set_enabled(true);
        assert!(exporter.is_enabled());
        assert!(exporter.try_record(sample_record("accepted once enabled")));
        exporter.flush_and_shutdown(Duration::from_millis(150));
    }
}
