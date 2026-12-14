use std::cell::Cell;
use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use rex_core::observability::{
    classify_log_type, normalize_level, sanitize_fields_to_json, sanitize_text_for_export,
    truncate_utf8, OpenObserveConfig, OpenObserveExporter, OpenObserveLogRecord,
};
use serde::Deserialize;
use serde_json::Value;
use tauri::WebviewWindow;
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer};

use crate::error::{require_window_label, AppResult};

static ACTIVE_EXPORTER: OnceLock<Arc<OpenObserveExporter>> = OnceLock::new();
static FRONTEND_RATE_LIMITER: OnceLock<Mutex<VecDeque<Instant>>> = OnceLock::new();

const FRONTEND_RATE_WINDOW: Duration = Duration::from_secs(5);
const FRONTEND_RATE_MAX_EVENTS: usize = 20;
const FRONTEND_MAX_FIELDS: usize = 16;

thread_local! {
    static IN_OPENOBSERVE_LAYER: Cell<bool> = const { Cell::new(false) };
}

struct ReentryGuard;

impl ReentryGuard {
    fn enter() -> Option<Self> {
        IN_OPENOBSERVE_LAYER.with(|flag| {
            if flag.get() {
                None
            } else {
                flag.set(true);
                Some(Self)
            }
        })
    }
}

impl Drop for ReentryGuard {
    fn drop(&mut self) {
        IN_OPENOBSERVE_LAYER.with(|flag| flag.set(false));
    }
}

fn should_capture_target(target: &str) -> bool {
    if target == "log"
        || target.starts_with("rex_core::observability")
        || target.starts_with("rex_windows_lib::observability")
    {
        return false;
    }
    ["rex_windows_lib", "rex_core", "rex_ffi", "libmpv", "tauri"]
        .iter()
        .any(|prefix| {
            target == *prefix
                || target
                    .strip_prefix(prefix)
                    .is_some_and(|rest| rest.starts_with("::"))
        })
}

fn parse_min_level(raw: &str) -> Level {
    match normalize_level(raw) {
        "debug" => Level::DEBUG,
        "warn" => Level::WARN,
        "error" => Level::ERROR,
        _ => Level::INFO,
    }
}

fn level_allows(min_level: Level, level: &str) -> bool {
    let incoming = match normalize_level(level) {
        "debug" => Level::DEBUG,
        "warn" => Level::WARN,
        "error" => Level::ERROR,
        _ => Level::INFO,
    };
    incoming <= min_level
}

struct EventFieldVisitor {
    message: Option<String>,
    trace_id: Option<String>,
    request_id: Option<String>,
    log_type: Option<String>,
    http_method: Option<String>,
    http_status: Option<i64>,
    duration_ms: Option<i64>,
    error_code: Option<String>,
    has_error: bool,
    has_http: bool,
    extra: Vec<(String, Value)>,
}

impl EventFieldVisitor {
    fn new() -> Self {
        Self {
            message: None,
            trace_id: None,
            request_id: None,
            log_type: None,
            http_method: None,
            http_status: None,
            duration_ms: None,
            error_code: None,
            has_error: false,
            has_http: false,
            extra: Vec::new(),
        }
    }

    fn record_value(&mut self, name: &str, value: Value) {
        match name {
            "message" => {
                if let Some(s) = value_as_string(&value) {
                    self.message = Some(s);
                }
            }
            "trace_id" => self.trace_id = value_as_string(&value),
            "request_id" => self.request_id = value_as_string(&value),
            "log_type" => self.log_type = value_as_string(&value),
            "http_method" | "method" => {
                self.has_http = true;
                self.http_method = value_as_string(&value);
            }
            "http_status" | "status" => {
                if let Some(n) = value.as_i64() {
                    self.has_http = true;
                    self.http_status = Some(n);
                } else {
                    if name == "http_status" {
                        self.has_http = true;
                    }
                    self.extra.push((name.to_string(), value));
                }
            }
            "duration_ms" | "elapsed_ms" => {
                if let Some(n) = value.as_i64() {
                    self.duration_ms = Some(n);
                } else {
                    self.extra.push((name.to_string(), value));
                }
            }
            "error_code" | "code" => {
                self.error_code = value_as_string(&value);
            }
            "error" | "err" | "panic" => {
                self.has_error = true;
                self.extra.push((name.to_string(), value));
            }
            _ => {
                if self.extra.len() < 32 {
                    self.extra.push((name.to_string(), value));
                }
            }
        }
    }
}

fn value_as_string(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

impl Visit for EventFieldVisitor {
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.record_value(field.name(), Value::Number(value.into()));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        if let Ok(signed) = i64::try_from(value) {
            self.record_value(field.name(), Value::Number(signed.into()));
        } else {
            self.record_value(field.name(), Value::String(value.to_string()));
        }
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.record_value(field.name(), Value::Bool(value));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.record_value(field.name(), Value::String(value.to_string()));
    }

    fn record_error(&mut self, field: &Field, value: &(dyn std::error::Error + 'static)) {
        self.has_error = true;
        self.record_value(field.name(), Value::String(value.to_string()));
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.record_value(field.name(), Value::String(format!("{value:?}")));
    }
}

struct OpenObserveLayer {
    exporter: Arc<OpenObserveExporter>,
    env: String,
    service: String,
}

impl<S> Layer<S> for OpenObserveLayer
where
    S: Subscriber,
{
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        if !self.exporter.is_enabled() {
            return;
        }
        let Some(_guard) = ReentryGuard::enter() else {
            return;
        };
        let meta = event.metadata();
        if *meta.level() == Level::TRACE || !should_capture_target(meta.target()) {
            return;
        }

        let mut visitor = EventFieldVisitor::new();
        event.record(&mut visitor);

        let level = match *meta.level() {
            Level::ERROR => "error",
            Level::WARN => "warn",
            Level::INFO => "info",
            Level::DEBUG | Level::TRACE => "debug",
        };
        let module = meta.target();
        let log_type = classify_log_type(
            visitor.log_type.as_deref(),
            level,
            module,
            visitor.has_error,
            visitor.has_http,
        );

        let secrets = self.exporter.config().redaction_secrets();
        let raw_message = visitor
            .message
            .or_else(|| {
                visitor
                    .extra
                    .iter()
                    .find(|(k, _)| k == "error" || k == "err")
                    .and_then(|(_, v)| value_as_string(v))
            })
            .unwrap_or_else(|| meta.name().to_string());

        let message = sanitize_text_for_export(&raw_message, &secrets, 4096);
        let trace_id = visitor
            .trace_id
            .map(|s| sanitize_text_for_export(&s, &secrets, 128));
        let request_id = visitor
            .request_id
            .map(|s| sanitize_text_for_export(&s, &secrets, 128));
        let http_method = visitor
            .http_method
            .map(|s| truncate_utf8(s.trim(), 16).to_ascii_uppercase());
        let error_code = visitor
            .error_code
            .map(|s| sanitize_text_for_export(&s, &secrets, 128));
        let fields_json = sanitize_fields_to_json(&visitor.extra, &secrets);

        let record = OpenObserveLogRecord {
            timestamp: OpenObserveLogRecord::now_timestamp_rfc3339(),
            level: level.to_string(),
            log_type: log_type.to_string(),
            env: self.env.clone(),
            service: self.service.clone(),
            module: truncate_utf8(module, 256),
            message,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            platform: std::env::consts::OS.to_string(),
            trace_id,
            request_id,
            http_method,
            http_status: visitor.http_status,
            duration_ms: visitor.duration_ms,
            error_code,
            fields_json,
        };

        let _ = self.exporter.try_record(record);
    }
}

/// Initialize global tracing subscriber with console fmt + optional OpenObserve layer.
pub fn init_tracing() {
    let env_filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("rex_windows_lib=info,rex_core=info,libmpv=info,tauri=info"));

    let fmt_layer = tracing_subscriber::fmt::layer().with_filter(env_filter);

    if ACTIVE_EXPORTER.get().is_none() {
        if let Some(cfg) = OpenObserveConfig::from_env() {
            let min_level = parse_min_level(&cfg.level);
            let exporter = Arc::new(OpenObserveExporter::start_paused(cfg.clone()));
            let oo_layer = OpenObserveLayer {
                exporter: Arc::clone(&exporter),
                env: cfg.env.clone(),
                service: cfg.service.clone(),
            }
            .with_filter(filter_fn(move |meta| {
                *meta.level() != Level::TRACE
                    && *meta.level() <= min_level
                    && should_capture_target(meta.target())
            }));

            if tracing_subscriber::registry()
                .with(fmt_layer)
                .with(oo_layer)
                .try_init()
                .is_ok()
            {
                if ACTIVE_EXPORTER.set(exporter.clone()).is_err() {
                    exporter.flush_and_shutdown(Duration::from_millis(200));
                }
            } else {
                exporter.flush_and_shutdown(Duration::from_millis(200));
            }
            return;
        }
    }

    let _ = tracing_subscriber::registry().with(fmt_layer).try_init();
}

/// Enable or disable runtime telemetry export dynamically (default: false).
pub fn set_telemetry_enabled(enabled: bool) {
    if let Some(exporter) = ACTIVE_EXPORTER.get() {
        exporter.set_enabled(enabled);
    }
}

/// Returns whether runtime telemetry export is currently enabled.
pub fn is_telemetry_enabled() -> bool {
    ACTIVE_EXPORTER
        .get()
        .is_some_and(|exporter| exporter.is_enabled())
}

/// Flush pending logs and shut down the OpenObserve exporter within `timeout` (idempotent).
pub fn flush_observability_on_exit(timeout: Duration) {
    if let Some(exporter) = ACTIVE_EXPORTER.get() {
        exporter.flush_and_shutdown(timeout);
    }
}

/// Flush pending logs without shutting down (used for fatal startup dialogs).
pub fn flush_observability_best_effort(timeout: Duration) {
    if let Some(exporter) = ACTIVE_EXPORTER.get() {
        exporter.flush(timeout);
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontendTelemetryEvent {
    #[serde(default)]
    pub level: String,
    #[serde(default)]
    pub log_type: String,
    #[serde(default)]
    pub module: String,
    pub message: String,
    #[serde(default)]
    pub error_code: Option<String>,
    #[serde(default)]
    pub trace_id: Option<String>,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub fields: Option<serde_json::Map<String, Value>>,
}

fn allow_frontend_event(now: Instant) -> bool {
    let lock = FRONTEND_RATE_LIMITER.get_or_init(|| Mutex::new(VecDeque::new()));
    let Ok(mut deque) = lock.lock() else {
        return false;
    };
    while let Some(&front) = deque.front() {
        if now.duration_since(front) > FRONTEND_RATE_WINDOW {
            deque.pop_front();
        } else {
            break;
        }
    }
    if deque.len() >= FRONTEND_RATE_MAX_EVENTS {
        return false;
    }
    deque.push_back(now);
    true
}

/// Accept bounded frontend runtime/exception logs from allowed windows into the shared stream.
#[tauri::command]
pub async fn telemetry_log(
    window: WebviewWindow,
    payload: FrontendTelemetryEvent,
) -> AppResult<()> {
    require_window_label(&window, &["main", "settings", "player"], "telemetry_log")?;

    let Some(exporter) = ACTIVE_EXPORTER.get() else {
        return Ok(());
    };
    if !exporter.is_enabled() {
        return Ok(());
    }
    if !allow_frontend_event(Instant::now()) {
        return Ok(());
    }

    let level = normalize_level(&payload.level);
    let cfg = exporter.config();
    if !level_allows(parse_min_level(&cfg.level), level) {
        return Ok(());
    }
    let log_type = classify_log_type(
        if payload.log_type.trim().is_empty() {
            None
        } else {
            Some(payload.log_type.as_str())
        },
        level,
        &payload.module,
        level == "error",
        false,
    );

    let secrets = cfg.redaction_secrets();
    let message = sanitize_text_for_export(&payload.message, &secrets, 4096);
    if message.trim().is_empty() {
        return Ok(());
    }

    let module = if payload.module.trim().is_empty() {
        "rex_frontend".to_string()
    } else {
        truncate_utf8(payload.module.trim(), 128)
    };

    let mut extra: Vec<(String, Value)> = Vec::new();
    if let Some(fields) = payload.fields {
        for (k, v) in fields.into_iter().take(FRONTEND_MAX_FIELDS) {
            extra.push((truncate_utf8(&k, 64), v));
        }
    }
    extra.push((
        "window_label".to_string(),
        Value::String(window.label().to_string()),
    ));

    let record = OpenObserveLogRecord {
        timestamp: OpenObserveLogRecord::now_timestamp_rfc3339(),
        level: level.to_string(),
        log_type: log_type.to_string(),
        env: cfg.env.clone(),
        service: "rex-frontend".to_string(),
        module,
        message,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        platform: std::env::consts::OS.to_string(),
        trace_id: payload
            .trace_id
            .map(|s| sanitize_text_for_export(&s, &secrets, 128)),
        request_id: payload
            .request_id
            .map(|s| sanitize_text_for_export(&s, &secrets, 128)),
        http_method: None,
        http_status: None,
        duration_ms: None,
        error_code: payload
            .error_code
            .map(|s| sanitize_text_for_export(&s, &secrets, 128)),
        fields_json: sanitize_fields_to_json(&extra, &secrets),
    };

    let _ = exporter.try_record(record);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_filter_blocks_recursion_sources_and_allows_app_modules() {
        assert!(should_capture_target("rex_windows_lib::player::actor"));
        assert!(should_capture_target("rex_core::drivemby::sync"));
        assert!(should_capture_target("rex_ffi"));
        assert!(should_capture_target("libmpv"));
        assert!(should_capture_target("tauri::app"));

        assert!(!should_capture_target("log"));
        assert!(!should_capture_target("rex_core::observability"));
        assert!(!should_capture_target("rex_core::observability::tests"));
        assert!(!should_capture_target("rex_windows_lib::observability"));
        assert!(!should_capture_target("reqwest::connect"));
        assert!(!should_capture_target("hyper_util::client"));
        assert!(!should_capture_target("tokio::runtime"));
    }

    #[test]
    fn reentry_guard_prevents_nested_capture() {
        let g1 = ReentryGuard::enter();
        assert!(g1.is_some());
        assert!(ReentryGuard::enter().is_none());
        drop(g1);
        assert!(ReentryGuard::enter().is_some());
    }
}
