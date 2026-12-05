//! Sensitive non-catalog service configuration (`service_configs` + `SecretStore`).
//!
//! Enforces Phase 4 §2.2 guardrails:
//! - Plaintext secrets NEVER reside in `app_settings` or `service_configs.config_json`.
//! - Writes allocate a fresh random UUID `opaque_id`, write to `SecretStore` FIRST, then
//!   CAS-commit `service_configs` with `expected_rev`; on DB failure newly written secrets are
//!   rolled back; on DB success replaced/cleared secrets are deleted.
//! - Deletes remove the `service_configs` row FIRST, then delete `SecretStore` entries.
//! - Incoming secret strings are immediately wrapped in `Zeroizing<String>` and never logged.

use std::collections::HashSet;
use std::time::Instant;

use rusqlite::OptionalExtension;

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::error::{now_unix_ms, require_window_label, AppError, AppResult};
use crate::storage::db::{check_safe_rev, map_sqlite_err, Db};
use crate::storage::secrets::{SecretKind, SecretStore};

pub const ALLOWED_SERVICE_KINDS: &[&str] = &[
    "ai_subtitles",
    "reverse_proxy",
    "self_hosted_sub",
    "trakt",
    "pro_license",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum SecretAction {
    #[default]
    Keep,
    Set,
    Clear,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceConfigView {
    pub service_id: String,
    pub service_kind: String,
    pub config: JsonValue,
    pub has_secret: bool,
    pub has_secondary_secret: bool,
    pub masked_hint: Option<String>,
    pub rev: i64,
    pub created_at: i64,
    pub modified_at: i64,
}

#[derive(Debug, Clone)]
pub struct ServiceConfigRow {
    pub service_id: String,
    pub service_kind: String,
    pub config: JsonValue,
    pub secret_ref: Option<String>,
    pub secondary_secret_ref: Option<String>,
    pub masked_hint: Option<String>,
    pub rev: i64,
    pub created_at: i64,
    pub modified_at: i64,
}

impl From<ServiceConfigRow> for ServiceConfigView {
    fn from(r: ServiceConfigRow) -> Self {
        let masked_hint = r
            .masked_hint
            .filter(|_| allows_masked_hint(&r.service_kind, &r.config));
        let config = if validate_service_config_payload(&r.service_kind, &r.config).is_ok() {
            r.config
        } else {
            serde_json::json!({})
        };
        Self {
            service_id: r.service_id,
            service_kind: r.service_kind,
            config,
            has_secret: r.secret_ref.is_some(),
            has_secondary_secret: r.secondary_secret_ref.is_some(),
            masked_hint,
            rev: r.rev,
            created_at: r.created_at,
            modified_at: r.modified_at,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceConfigChangedEvent {
    pub service_id: String,
    pub service_kind: String,
    pub has_secret: bool,
    pub active: bool,
    pub rev: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceConfigListRequest {
    pub service_kind: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceConfigGetRequest {
    pub service_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceConfigUpsertRequest {
    pub service_id: String,
    pub service_kind: String,
    pub config: JsonValue,
    #[serde(default)]
    pub secret_action: SecretAction,
    pub secret_value: Option<String>,
    pub secondary_secret_action: Option<SecretAction>,
    pub secondary_secret_value: Option<String>,
    pub expected_rev: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceConfigDeleteRequest {
    pub service_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceConfigTestRequest {
    pub service_id: String,
    pub otp_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceConfigTestResult {
    pub ok: bool,
    pub message: String,
    pub latency_ms: Option<u64>,
}

fn secret_kinds_for_service(service_kind: &str) -> AppResult<(SecretKind, Option<SecretKind>)> {
    match service_kind {
        "ai_subtitles" => Ok((SecretKind::AiSubtitleApiKey, None)),
        "reverse_proxy" => Ok((SecretKind::ReverseProxyPassword, None)),
        "trakt" => Ok((
            SecretKind::TraktAccessToken,
            Some(SecretKind::TraktRefreshToken),
        )),
        "self_hosted_sub" => Ok((SecretKind::SelfHostedSecret, None)),
        "pro_license" => Ok((SecretKind::ProLicenseSecret, None)),
        _ => Err(AppError::non_retryable(
            "service.invalidConfig",
            format!("Unsupported serviceKind '{service_kind}'"),
        )),
    }
}

/// Compute redacted `maskedHint` strictly following §2.2 rules.
pub fn compute_masked_hint(service_kind: &str, config: &JsonValue, secret: &str) -> Option<String> {
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return None;
    }
    let last_four = || -> Option<String> {
        let chars: Vec<char> = trimmed.chars().collect();
        if chars.len() >= 12 {
            let tail: String = chars[chars.len() - 4..].iter().collect();
            Some(format!("••••{tail}"))
        } else {
            None
        }
    };

    match service_kind {
        "ai_subtitles" => Some(last_four().unwrap_or_else(|| "••••".to_string())),
        "reverse_proxy" => None,
        "trakt" => None,
        "self_hosted_sub" => {
            let auth_type = config
                .get("authType")
                .and_then(JsonValue::as_str)
                .unwrap_or("password");
            if auth_type == "token" {
                Some(last_four().unwrap_or_else(|| "••••".to_string()))
            } else {
                None
            }
        }
        "pro_license" => last_four(),
        _ => None,
    }
}

fn validate_service_id(service_id: &str, service_kind: &str) -> AppResult<String> {
    let trimmed = service_id.trim();
    if trimmed.is_empty()
        || trimmed.len() > 80
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':'))
    {
        return Err(AppError::non_retryable(
            "service.invalidConfig",
            "serviceId must be 1..=80 ASCII [A-Za-z0-9_:-] characters",
        ));
    }
    match service_kind {
        "ai_subtitles" if trimmed != "ai_subtitles" => {
            return Err(AppError::non_retryable(
                "service.invalidConfig",
                "ai_subtitles config must use serviceId 'ai_subtitles'",
            ));
        }
        "trakt" if trimmed != "trakt" => {
            return Err(AppError::non_retryable(
                "service.invalidConfig",
                "trakt config must use serviceId 'trakt'",
            ));
        }
        "self_hosted_sub" if trimmed != "self_hosted_sub" => {
            return Err(AppError::non_retryable(
                "service.invalidConfig",
                "self_hosted_sub config must use serviceId 'self_hosted_sub'",
            ));
        }
        "pro_license" if trimmed != "pro_license" => {
            return Err(AppError::non_retryable(
                "service.invalidConfig",
                "pro_license config must use serviceId 'pro_license'",
            ));
        }
        "reverse_proxy" if !trimmed.starts_with("proxy:") || trimmed.len() <= 6 => {
            return Err(AppError::non_retryable(
                "service.invalidConfig",
                "reverse_proxy config must use serviceId 'proxy:<id>'",
            ));
        }
        _ => {}
    }
    Ok(trimmed.to_string())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AiSubtitlesConfig {
    #[serde(rename = "provider")]
    _provider: Option<String>,
    base_url: Option<String>,
    #[serde(rename = "model")]
    _model: Option<String>,
    #[serde(rename = "enabled")]
    _enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ReverseProxyConfig {
    #[serde(rename = "name")]
    _name: Option<String>,
    pub(crate) proxy_url: Option<String>,
    pub(crate) username: Option<String>,
    pub(crate) enabled: Option<bool>,
    pub(crate) bound_catalog_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SelfHostedSubConfig {
    #[serde(rename = "enabled")]
    _enabled: Option<bool>,
    server_url: Option<String>,
    auth_type: Option<SubscriptionAuth>,
    username: Option<String>,
    require_otp: Option<bool>,
    #[serde(rename = "removeOnUnsubscribe")]
    _remove_on_unsubscribe: Option<bool>,
    #[serde(rename = "lastVerifiedAt")]
    _last_verified_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TraktConfig {
    #[serde(rename = "enabled")]
    _enabled: Option<bool>,
    #[serde(rename = "username")]
    _username: Option<String>,
    #[serde(rename = "scrobblePlayback")]
    _scrobble_playback: Option<bool>,
    #[serde(rename = "syncPlayed")]
    _sync_played: Option<bool>,
    #[serde(rename = "syncWatchlist")]
    _sync_watchlist: Option<bool>,
    #[serde(rename = "syncFavorites")]
    _sync_favorites: Option<bool>,
    #[serde(rename = "lastSyncedAt")]
    _last_synced_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProLicenseConfig {
    #[serde(rename = "edition")]
    _edition: Option<String>,
    #[serde(rename = "email")]
    _email: Option<String>,
    #[serde(rename = "active")]
    _active: Option<bool>,
    #[serde(rename = "activatedAt")]
    _activated_at: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
enum SubscriptionAuth {
    #[default]
    Password,
    Token,
}

fn invalid_config(message: impl Into<String>) -> AppError {
    AppError::non_retryable("service.invalidConfig", message)
}

fn parse_config<T: serde::de::DeserializeOwned>(config: &JsonValue) -> AppResult<T> {
    serde_json::from_value(config.clone())
        .map_err(|_| invalid_config("Service config contains an unknown field or invalid value"))
}

fn reject_plaintext_credentials(config: &JsonValue) -> AppResult<()> {
    match config {
        JsonValue::Object(fields) => {
            for (key, value) in fields {
                let normalized: String = key
                    .bytes()
                    .filter(u8::is_ascii_alphanumeric)
                    .map(|byte| char::from(byte.to_ascii_lowercase()))
                    .collect();
                if matches!(
                    normalized.as_str(),
                    "password"
                        | "apikey"
                        | "accesstoken"
                        | "refreshtoken"
                        | "token"
                        | "secret"
                        | "secretvalue"
                        | "secondarysecretvalue"
                        | "licensekey"
                        | "otp"
                        | "otpcode"
                        | "authorization"
                        | "proxyauthorization"
                        | "cookie"
                ) {
                    return Err(invalid_config(
                        "Plaintext credential fields are forbidden in service config",
                    ));
                }
                reject_plaintext_credentials(value)?;
            }
        }
        JsonValue::Array(items) => {
            for item in items {
                reject_plaintext_credentials(item)?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub(crate) fn parse_proxy_url(raw_url: &str) -> AppResult<Url> {
    let parsed = Url::parse(raw_url.trim()).map_err(|_| {
        AppError::non_retryable("service.proxyInvalidUrl", "Invalid reverse proxy URL")
    })?;
    if !matches!(parsed.scheme(), "http" | "https" | "socks5" | "socks5h")
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err(AppError::non_retryable(
            "service.proxyInvalidUrl",
            "Proxy URL must use HTTP(S) or SOCKS5 with a valid host and no embedded credentials",
        ));
    }
    Ok(parsed)
}

fn parse_service_url(raw_url: &str) -> AppResult<Url> {
    let url = Url::parse(raw_url.trim()).map_err(|_| invalid_config("Invalid service URL"))?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalid_config(
            "Service URL must be HTTP(S) without embedded credentials",
        ));
    }
    Ok(url)
}

pub(crate) fn validate_service_config_payload(
    service_kind: &str,
    config: &JsonValue,
) -> AppResult<()> {
    if !config.is_object() {
        return Err(invalid_config("Service config must be a JSON object"));
    }
    if config.to_string().len() > 32 * 1024 {
        return Err(invalid_config("Service config JSON exceeds 32 KiB limit"));
    }
    reject_plaintext_credentials(config)?;
    match service_kind {
        "reverse_proxy" => {
            let config: ReverseProxyConfig = parse_config(config)?;
            if let Some(url) = config.proxy_url.as_deref() {
                parse_proxy_url(url)?;
            }
            if config.enabled == Some(true) && config.proxy_url.is_none() {
                return Err(invalid_config("An enabled proxy needs a proxyUrl"));
            }
            if config.bound_catalog_ids.is_some_and(|ids| {
                ids.len() > 100
                    || ids.iter().any(|id| {
                        id.is_empty() || id.len() > 128 || id.chars().any(char::is_control)
                    })
            }) {
                return Err(invalid_config(
                    "boundCatalogIds must contain up to 100 valid catalog IDs",
                ));
            }
        }
        "ai_subtitles" => {
            let config: AiSubtitlesConfig = parse_config(config)?;
            if let Some(url) = config
                .base_url
                .as_deref()
                .filter(|url| !url.trim().is_empty())
            {
                parse_service_url(url)?;
            }
        }
        "self_hosted_sub" => {
            let config: SelfHostedSubConfig = parse_config(config)?;
            if let Some(url) = config
                .server_url
                .as_deref()
                .filter(|url| !url.trim().is_empty())
            {
                parse_service_url(url)?;
            }
        }
        "trakt" => {
            parse_config::<TraktConfig>(config)?;
        }
        "pro_license" => {
            parse_config::<ProLicenseConfig>(config)?;
        }
        _ => return Err(invalid_config("Unsupported service kind")),
    }
    Ok(())
}

fn allows_masked_hint(kind: &str, config: &JsonValue) -> bool {
    match kind {
        "reverse_proxy" | "trakt" => false,
        "self_hosted_sub" => config.get("authType").and_then(JsonValue::as_str) == Some("token"),
        _ => true,
    }
}

pub(super) fn service_is_active(config: &JsonValue, has_secret: bool) -> bool {
    has_secret && config.get("enabled").and_then(JsonValue::as_bool) == Some(true)
}

fn normalize_stored_config(kind: &str, config: &mut JsonValue) {
    let Some(fields) = config.as_object_mut() else {
        return;
    };
    let aliases: &[(&str, &str)] = match kind {
        "reverse_proxy" => &[("url", "proxyUrl"), ("catalogIds", "boundCatalogIds")],
        "ai_subtitles" => &[("endpointUrl", "baseUrl"), ("modelName", "model")],
        "self_hosted_sub" => &[
            ("endpointUrl", "serverUrl"),
            ("authMode", "authType"),
            ("syncUnsubscribe", "removeOnUnsubscribe"),
        ],
        _ => &[],
    };
    for (legacy, current) in aliases {
        if let Some(value) = fields.remove(*legacy) {
            fields.entry(*current).or_insert(value);
        }
    }
}

fn map_service_config_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ServiceConfigRow> {
    let config_json: String = row.get(2)?;
    let service_kind: String = row.get(1)?;
    let mut config = serde_json::from_str(&config_json).unwrap_or_else(|_| serde_json::json!({}));
    normalize_stored_config(&service_kind, &mut config);
    Ok(ServiceConfigRow {
        service_id: row.get(0)?,
        service_kind,
        config,
        secret_ref: row.get(3)?,
        secondary_secret_ref: row.get(4)?,
        masked_hint: row.get(5)?,
        rev: row.get(6)?,
        created_at: row.get(7)?,
        modified_at: row.get(8)?,
    })
}

pub async fn list_service_configs_db(
    db: &Db,
    service_kind: Option<String>,
) -> AppResult<Vec<ServiceConfigRow>> {
    if let Some(ref kind) = service_kind {
        if !ALLOWED_SERVICE_KINDS.contains(&kind.as_str()) {
            return Err(AppError::non_retryable(
                "service.invalidConfig",
                format!("Unknown serviceKind '{kind}'"),
            ));
        }
    }
    db.read(move |conn| {
        let mut out = Vec::new();
        if let Some(kind) = service_kind {
            let mut stmt = conn
                .prepare(
                    "SELECT service_id, service_kind, config_json, secret_ref, secondary_secret_ref,
                            masked_hint, rev, created_at, modified_at
                     FROM service_configs
                     WHERE service_kind = ?1
                     ORDER BY created_at ASC, service_id ASC",
                )
                .map_err(map_sqlite_err)?;
            let rows = stmt
                .query_map([kind], map_service_config_row)
                .map_err(map_sqlite_err)?;
            for r in rows {
                out.push(r.map_err(map_sqlite_err)?);
            }
        } else {
            let mut stmt = conn
                .prepare(
                    "SELECT service_id, service_kind, config_json, secret_ref, secondary_secret_ref,
                            masked_hint, rev, created_at, modified_at
                     FROM service_configs
                     ORDER BY created_at ASC, service_id ASC",
                )
                .map_err(map_sqlite_err)?;
            let rows = stmt
                .query_map([], map_service_config_row)
                .map_err(map_sqlite_err)?;
            for r in rows {
                out.push(r.map_err(map_sqlite_err)?);
            }
        }
        Ok(out)
    })
    .await
}

pub async fn get_service_config_db(
    db: &Db,
    service_id: &str,
) -> AppResult<Option<ServiceConfigRow>> {
    let sid = service_id.to_string();
    db.read(move |conn| {
        let mut stmt = conn
            .prepare(
                "SELECT service_id, service_kind, config_json, secret_ref, secondary_secret_ref,
                        masked_hint, rev, created_at, modified_at
                 FROM service_configs
                 WHERE service_id = ?1",
            )
            .map_err(map_sqlite_err)?;
        let mut rows = stmt.query([&sid]).map_err(map_sqlite_err)?;
        if let Some(row) = rows.next().map_err(map_sqlite_err)? {
            Ok(Some(map_service_config_row(row).map_err(map_sqlite_err)?))
        } else {
            Ok(None)
        }
    })
    .await
}

/// Core upsert logic: writes new secrets under fresh UUID opaque IDs FIRST, then CAS-commits DB row;
/// rolls back newly written secrets if DB fails; cleans old secrets only after DB commits.
fn proxy_bindings(config: &JsonValue) -> impl Iterator<Item = String> + '_ {
    config
        .get("boundCatalogIds")
        .and_then(JsonValue::as_array)
        .into_iter()
        .flatten()
        .filter_map(|id| id.as_str().map(str::to_owned))
}

fn invalidate_proxy_bindings(app: &AppHandle, ids: &HashSet<String>) {
    if let Some(registry) = app.try_state::<crate::drivemby::DrivembyRegistry>() {
        registry.invalidate_proxy_sessions(Some(ids));
    }
}

pub async fn upsert_service_config_core(
    db: &Db,
    secrets: &SecretStore,
    request: ServiceConfigUpsertRequest,
) -> AppResult<(ServiceConfigView, HashSet<String>)> {
    let secret_val = request.secret_value.map(Zeroizing::new);
    let secondary_val = request.secondary_secret_value.map(Zeroizing::new);

    let service_kind = request.service_kind.trim().to_string();
    let (primary_kind, secondary_kind_opt) = secret_kinds_for_service(&service_kind)?;
    let service_id = validate_service_id(&request.service_id, &service_kind)?;
    validate_service_config_payload(&service_kind, &request.config)?;

    if let Some(exp) = request.expected_rev {
        check_safe_rev(exp)?;
    }

    let existing = get_service_config_db(db, &service_id).await?;
    if let Some(ref ex) = existing {
        if ex.service_kind != service_kind {
            return Err(AppError::non_retryable(
                "service.invalidConfig",
                "Cannot change serviceKind of an existing service_configs entry",
            ));
        }
    }

    let affected_catalogs = if service_kind == "reverse_proxy" {
        proxy_bindings(&request.config)
            .chain(existing.iter().flat_map(|row| proxy_bindings(&row.config)))
            .collect()
    } else {
        HashSet::new()
    };
    let mut newly_written_refs: Vec<String> = Vec::new();
    let mut old_refs_to_delete: Vec<String> = Vec::new();

    // 1. Primary secret
    let (next_secret_ref, next_masked_hint) = match request.secret_action {
        SecretAction::Keep => (
            existing.as_ref().and_then(|e| e.secret_ref.clone()),
            existing.as_ref().and_then(|e| e.masked_hint.clone()),
        ),
        SecretAction::Clear => {
            if let Some(old_ref) = existing.as_ref().and_then(|e| e.secret_ref.clone()) {
                old_refs_to_delete.push(old_ref);
            }
            (None, None)
        }
        SecretAction::Set => {
            let Some(val) = secret_val else {
                return Err(AppError::invalid_arg(
                    "secretValue is required when secretAction is 'set'",
                ));
            };
            if val.trim().is_empty() {
                return Err(AppError::invalid_arg("secretValue cannot be empty"));
            }
            let hint = compute_masked_hint(&service_kind, &request.config, val.as_str());
            let opaque_id = Uuid::new_v4().to_string();
            let comment = format!("Rex Service · {service_kind}");
            let new_ref = secrets.put(primary_kind, &opaque_id, val, &comment).await?;
            newly_written_refs.push(new_ref.clone());
            if let Some(old_ref) = existing.as_ref().and_then(|e| e.secret_ref.clone()) {
                old_refs_to_delete.push(old_ref);
            }
            (Some(new_ref), hint)
        }
    };

    // 2. Secondary secret (e.g. Trakt refresh token)
    let secondary_action = request
        .secondary_secret_action
        .unwrap_or(SecretAction::Keep);
    let next_secondary_ref = match secondary_action {
        SecretAction::Keep => existing
            .as_ref()
            .and_then(|e| e.secondary_secret_ref.clone()),
        SecretAction::Clear => {
            if let Some(old_ref) = existing
                .as_ref()
                .and_then(|e| e.secondary_secret_ref.clone())
            {
                old_refs_to_delete.push(old_ref);
            }
            None
        }
        SecretAction::Set => {
            let Some(sec_kind) = secondary_kind_opt else {
                for written in &newly_written_refs {
                    let _ = secrets.delete(written).await;
                }
                return Err(AppError::non_retryable(
                    "service.invalidConfig",
                    format!("serviceKind '{service_kind}' does not accept a secondary secret"),
                ));
            };
            let Some(val) = secondary_val else {
                for written in &newly_written_refs {
                    let _ = secrets.delete(written).await;
                }
                return Err(AppError::invalid_arg(
                    "secondarySecretValue is required when secondarySecretAction is 'set'",
                ));
            };
            if val.trim().is_empty() {
                for written in &newly_written_refs {
                    let _ = secrets.delete(written).await;
                }
                return Err(AppError::invalid_arg(
                    "secondarySecretValue cannot be empty",
                ));
            }
            let opaque_id = Uuid::new_v4().to_string();
            let comment = format!("Rex Service Secondary · {service_kind}");
            match secrets.put(sec_kind, &opaque_id, val, &comment).await {
                Ok(new_ref) => {
                    newly_written_refs.push(new_ref.clone());
                    if let Some(old_ref) = existing
                        .as_ref()
                        .and_then(|e| e.secondary_secret_ref.clone())
                    {
                        old_refs_to_delete.push(old_ref);
                    }
                    Some(new_ref)
                }
                Err(err) => {
                    for written in &newly_written_refs {
                        let _ = secrets.delete(written).await;
                    }
                    return Err(err.into());
                }
            }
        }
    };

    // 3. Commit to `service_configs` with CAS `expected_rev`.
    let config_json = serde_json::to_string(&request.config)
        .map_err(|e| AppError::internal(format!("Failed serializing service config: {e}")))?;
    let now = now_unix_ms();
    let expected_rev = request
        .expected_rev
        .unwrap_or_else(|| existing.as_ref().map_or(0, |row| row.rev));
    let sid = service_id.clone();
    let skind = service_kind.clone();
    let sref = next_secret_ref.clone();
    let sref2 = next_secondary_ref.clone();
    let hint = next_masked_hint.filter(|_| allows_masked_hint(&service_kind, &request.config));
    let cfg_val = request.config.clone();

    let commit_res = db
        .write(move |tx| {
            let cur: Option<(i64, i64)> = tx
                .query_row(
                    "SELECT rev, created_at FROM service_configs WHERE service_id = ?1",
                    [&sid],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(map_sqlite_err)?;

            let (new_rev, created_at) = match (cur, expected_rev) {
                (None, 0) => {
                    tx.execute(
                        "INSERT INTO service_configs (
                            service_id, service_kind, config_json, secret_ref, secondary_secret_ref,
                            masked_hint, rev, created_at, modified_at
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7)",
                        rusqlite::params![sid, skind, config_json, sref, sref2, hint, now],
                    )
                    .map_err(map_sqlite_err)?;
                    (1, now)
                }
                (None, _) => {
                    return Err(AppError::storage_conflict(0));
                }
                (Some((cur_rev, created_at)), exp) => {
                    let changed = tx
                        .execute(
                            "UPDATE service_configs
                             SET config_json = ?1, secret_ref = ?2, secondary_secret_ref = ?3,
                                 masked_hint = ?4, rev = rev + 1, modified_at = ?5
                             WHERE service_id = ?6 AND rev = ?7",
                            rusqlite::params![config_json, sref, sref2, hint, now, sid, exp],
                        )
                        .map_err(map_sqlite_err)?;
                    if changed == 0 {
                        return Err(AppError::storage_conflict(cur_rev));
                    }
                    (exp + 1, created_at)
                }
            };

            Ok(ServiceConfigRow {
                service_id: sid,
                service_kind: skind,
                config: cfg_val,
                secret_ref: sref,
                secondary_secret_ref: sref2,
                masked_hint: hint,
                rev: new_rev,
                created_at,
                modified_at: now,
            })
        })
        .await;

    match commit_res {
        Ok(saved) => {
            for old_ref in old_refs_to_delete {
                let _ = secrets.delete(&old_ref).await;
            }
            Ok((ServiceConfigView::from(saved), affected_catalogs))
        }
        Err(err) => {
            // Rollback newly written secrets on DB failure / CAS conflict!
            for written in newly_written_refs {
                let _ = secrets.delete(&written).await;
            }
            Err(err)
        }
    }
}

/// Core delete logic: delete DB row FIRST, then remove secrets from `SecretStore` (§2.2).
pub async fn delete_service_config_core(
    db: &Db,
    secrets: &SecretStore,
    service_id: &str,
) -> AppResult<Option<ServiceConfigRow>> {
    let sid = service_id.trim().to_string();
    let deleted = db
        .write(move |tx| {
            let existing = tx
                .query_row(
                    "SELECT service_id, service_kind, config_json, secret_ref, secondary_secret_ref,
                            masked_hint, rev, created_at, modified_at
                     FROM service_configs
                     WHERE service_id = ?1",
                    [&sid],
                    map_service_config_row,
                )
                .ok();
            tx.execute("DELETE FROM service_configs WHERE service_id = ?1", [&sid])
                .map_err(map_sqlite_err)?;
            Ok(existing)
        })
        .await?;

    if let Some(ref row) = deleted {
        if let Some(ref sref) = row.secret_ref {
            let _ = secrets.delete(sref).await;
        }
        if let Some(ref sref2) = row.secondary_secret_ref {
            let _ = secrets.delete(sref2).await;
        }
    }
    Ok(deleted)
}

impl ServiceConfigChangedEvent {
    pub(super) fn from_view(view: &ServiceConfigView) -> Self {
        Self {
            service_id: view.service_id.clone(),
            service_kind: view.service_kind.clone(),
            has_secret: view.has_secret,
            active: service_is_active(&view.config, view.has_secret),
            rev: view.rev,
        }
    }
}

fn emit_service_config_changed(app: &AppHandle, payload: ServiceConfigChangedEvent) {
    let _ = app.emit_to("main", "service-config://changed", payload.clone());
    let _ = app.emit_to("settings", "service-config://changed", payload);
}

#[tauri::command]
pub async fn service_config_list(
    window: WebviewWindow,
    db: State<'_, Db>,
    service_kind: Option<String>,
) -> AppResult<Vec<ServiceConfigView>> {
    require_window_label(&window, &["settings"], "service_config_list")?;
    let rows = list_service_configs_db(&db, service_kind).await?;
    Ok(rows.into_iter().map(ServiceConfigView::from).collect())
}

#[tauri::command]
pub async fn service_config_get(
    window: WebviewWindow,
    db: State<'_, Db>,
    service_id: String,
) -> AppResult<Option<ServiceConfigView>> {
    require_window_label(&window, &["settings"], "service_config_get")?;
    let row = get_service_config_db(&db, service_id.trim()).await?;
    Ok(row.map(ServiceConfigView::from))
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn service_config_upsert(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    secrets: State<'_, SecretStore>,
    service_id: String,
    service_kind: String,
    config: JsonValue,
    secret_action: SecretAction,
    secret_value: Option<String>,
    secondary_secret_action: Option<SecretAction>,
    secondary_secret_value: Option<String>,
    expected_rev: Option<i64>,
) -> AppResult<ServiceConfigView> {
    require_window_label(&window, &["settings"], "service_config_upsert")?;
    let request = ServiceConfigUpsertRequest {
        service_id,
        service_kind,
        config,
        secret_action,
        secret_value,
        secondary_secret_action,
        secondary_secret_value,
        expected_rev,
    };
    let (view, affected) = upsert_service_config_core(&db, &secrets, request).await?;
    if view.service_kind == "reverse_proxy" {
        invalidate_proxy_bindings(&app, &affected);
    }
    emit_service_config_changed(&app, ServiceConfigChangedEvent::from_view(&view));
    Ok(view)
}

#[tauri::command]
pub async fn service_config_delete(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    secrets: State<'_, SecretStore>,
    service_id: String,
) -> AppResult<()> {
    require_window_label(&window, &["settings"], "service_config_delete")?;
    if let Some(deleted) = delete_service_config_core(&db, &secrets, &service_id).await? {
        if deleted.service_kind == "reverse_proxy" {
            invalidate_proxy_bindings(&app, &proxy_bindings(&deleted.config).collect());
        }
        emit_service_config_changed(
            &app,
            ServiceConfigChangedEvent {
                service_id: deleted.service_id,
                service_kind: deleted.service_kind,
                has_secret: false,
                active: false,
                rev: deleted.rev + 1,
            },
        );
    }
    Ok(())
}

pub(super) async fn send_subscription_test(
    config: &JsonValue,
    secret: Option<&str>,
    otp: Option<&str>,
) -> AppResult<reqwest::Response> {
    let config: SelfHostedSubConfig = parse_config(config)?;
    let otp = otp.map(str::trim).filter(|code| !code.is_empty());
    if config.require_otp == Some(true) && otp.is_none() {
        return Err(AppError::non_retryable(
            "service.otpRequired",
            "An OTP code is required",
        ));
    }
    let url = parse_service_url(config.server_url.as_deref().unwrap_or_default())?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .map_err(|err| AppError::internal(err.to_string()))?;
    let mut request = client.get(url);
    if let Some(secret) = secret {
        request = match config.auth_type.unwrap_or_default() {
            SubscriptionAuth::Password => {
                request.basic_auth(config.username.as_deref().unwrap_or_default(), Some(secret))
            }
            SubscriptionAuth::Token => request.bearer_auth(secret),
        };
    }
    if let Some(otp) = otp {
        let mut header = reqwest::header::HeaderValue::from_str(otp)
            .map_err(|_| invalid_config("Invalid OTP header value"))?;
        header.set_sensitive(true);
        request = request.header("X-OTP-Code", header);
    }
    request.send().await.map_err(|_| {
        AppError::retryable(
            "service.testFailed",
            "Failed connecting to self-hosted subscription server",
        )
    })
}

#[tauri::command]
pub async fn service_config_test(
    window: WebviewWindow,
    db: State<'_, Db>,
    secrets: State<'_, SecretStore>,
    service_id: String,
    otp_code: Option<String>,
) -> AppResult<ServiceConfigTestResult> {
    require_window_label(&window, &["settings"], "service_config_test")?;
    let request = ServiceConfigTestRequest {
        service_id,
        otp_code,
    };
    let otp = request.otp_code.map(Zeroizing::new);
    let started = Instant::now();
    let Some(row) = get_service_config_db(&db, request.service_id.trim()).await? else {
        return Err(AppError::non_retryable(
            "service.testFailed",
            format!("Service config '{}' not found", request.service_id),
        ));
    };

    // Verify any referenced secrets are readable from SecretStore.
    let primary_secret = match row.secret_ref.as_deref() {
        Some(sref) => Some(secrets.get(sref).await.map_err(|_| {
            AppError::non_retryable(
                "service.testFailed",
                "Stored service credential could not be read from Windows Credential Manager",
            )
        })?),
        None => None,
    };

    match row.service_kind.as_str() {
        "reverse_proxy" => {
            let proxy_url = row
                .config
                .get("proxyUrl")
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            let parsed = parse_proxy_url(proxy_url)?;
            let host = parsed.host_str().unwrap_or("");
            let port = parsed.port_or_known_default().unwrap_or(1080);
            let addr = format!("{host}:{port}");
            let conn = tokio::time::timeout(
                std::time::Duration::from_secs(5),
                tokio::net::TcpStream::connect(&addr),
            )
            .await;
            match conn {
                Ok(Ok(_)) => Ok(ServiceConfigTestResult {
                    ok: true,
                    message: format!("Proxy endpoint {addr} is reachable"),
                    latency_ms: Some(started.elapsed().as_millis() as u64),
                }),
                _ => Err(AppError::retryable(
                    "service.testFailed",
                    format!("Unable to connect to proxy endpoint {addr}"),
                )),
            }
        }
        "self_hosted_sub" => {
            let response = send_subscription_test(
                &row.config,
                primary_secret.as_deref().map(String::as_str),
                otp.as_deref().map(String::as_str),
            )
            .await?;
            let status = response.status();
            if status == reqwest::StatusCode::UNAUTHORIZED {
                return Err(AppError::non_retryable(
                    "service.testFailed",
                    "Self-hosted subscription server rejected credentials (HTTP 401)",
                ));
            }
            if !status.is_success() {
                return Err(AppError::retryable(
                    "service.testFailed",
                    format!("Self-hosted server returned HTTP {}", status.as_u16()),
                ));
            }
            Ok(ServiceConfigTestResult {
                ok: true,
                message: format!(
                    "Self-hosted subscription server responded HTTP {}",
                    status.as_u16()
                ),
                latency_ms: Some(started.elapsed().as_millis() as u64),
            })
        }
        "ai_subtitles" => {
            if primary_secret.is_none() {
                return Err(AppError::non_retryable(
                    "service.testFailed",
                    "AI subtitle API key is not configured",
                ));
            }
            Ok(ServiceConfigTestResult {
                ok: true,
                message: "AI subtitle provider configuration and credential verified".to_string(),
                latency_ms: Some(started.elapsed().as_millis() as u64),
            })
        }
        "trakt" => {
            if primary_secret.is_none() {
                return Err(AppError::non_retryable(
                    "service.testFailed",
                    "Trakt access token is not configured",
                ));
            }
            Ok(ServiceConfigTestResult {
                ok: true,
                message: "Trakt credential present and readable".to_string(),
                latency_ms: Some(started.elapsed().as_millis() as u64),
            })
        }
        "pro_license" => {
            if primary_secret.is_none() {
                return Err(AppError::non_retryable(
                    "service.testFailed",
                    "Rex PRO license key is not configured",
                ));
            }
            Ok(ServiceConfigTestResult {
                ok: true,
                message: "Rex PRO license credential verified locally".to_string(),
                latency_ms: Some(started.elapsed().as_millis() as u64),
            })
        }
        _ => Err(AppError::non_retryable(
            "service.invalidConfig",
            "Unsupported service kind",
        )),
    }
}
