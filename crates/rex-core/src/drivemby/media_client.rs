//! Drivemby Emby-compatible HTTP client, single-flight 401 re-login state machine,
//! backup domain failover, and `rex-img://` token-free image proxy/cache service (B7, B8).

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, RwLock, Weak};
use std::time::{Duration, Instant};

use crate::events::EventSink;
use reqwest::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT, CONTENT_TYPE, LOCATION, RETRY_AFTER,
};
use reqwest::redirect::Policy;
use reqwest::{Client, Method, Response, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use tracing::{debug, info, warn};
use url::Url;
use zeroize::Zeroizing;

use crate::drivemby::models::{
    build_rex_img_url, urls_same_origin, AuthResponseWire, GenreDto, GenreListDto, GenreListWire,
    HistoryEntryDto, ItemDto, ItemListDto, ItemListWire, ItemWire, ItemsQueryParams,
    PersonDetailDto, PersonDetailWire, PlaybackHistoryDto, PlaybackHistoryResponseWire,
    PlaybackInfoResponseWire, PublicServerInfo, ServerDomainsResponse, UpcomingListDto,
    UserDataDto, UserDataWire, PLAYER_UA,
};
use crate::error::{now_unix_ms, AppError, AppResult, Ticks};
use crate::storage::db::{map_sqlite_err, CatalogRow, Db};
use crate::storage::secrets::{SecretError, SecretKind, SecretStore};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const PLAYBACK_INFO_TIMEOUT: Duration = Duration::from_secs(15);
const RELOGIN_CIRCUIT_BREAKER: Duration = Duration::from_secs(30);
const MAX_RETRY_AFTER_SECS: u64 = 10;
const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
const UNTAGGED_IMAGE_TTL_MS: i64 = 10 * 60 * 1000;

/// Event emitted to `["main", "settings"]` whenever a catalog's authentication state changes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStateEvent {
    pub catalog_id: String,
    pub state: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionAuthState {
    LoggedOut,
    Ready,
    PasswordInvalid,
    Offline,
}

impl SessionAuthState {
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Ready => "ok",
            Self::PasswordInvalid => "password_invalid",
            Self::LoggedOut | Self::Offline => "needs_login",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "ok" => Self::Ready,
            "password_invalid" => Self::PasswordInvalid,
            _ => Self::LoggedOut,
        }
    }
}

#[derive(Clone)]
pub struct ClientIdentity {
    pub client_name: String,
    pub app_version: String,
    pub device_name: String,
    pub player_ua: String,
    pub device_id: Option<String>,
}

impl ClientIdentity {
    pub fn windows() -> Self {
        let device_name = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "WindowsPC".to_owned());
        Self {
            client_name: "Rex for Windows".into(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            device_name,
            player_ua: PLAYER_UA.into(),
            device_id: None,
        }
    }

    fn auth_header(&self, device_id: &str, token: Option<&str>) -> String {
        fn safe_field(value: &str) -> String {
            value
                .chars()
                .filter(|c| !matches!(c, '"' | ',') && !c.is_control())
                .take(64)
                .collect::<String>()
                .trim()
                .to_owned()
        }
        let client = safe_field(&self.client_name);
        let version = safe_field(&self.app_version);
        let device = safe_field(&self.device_name);
        let device = if device.is_empty() && self.device_id.is_none() {
            "WindowsPC"
        } else {
            &device
        };
        let mut header = format!(
            r#"MediaBrowser Client="{client}", Device="{device}", DeviceId="{device_id}", Version="{version}""#
        );
        if let Some(token) = token.filter(|t| !t.is_empty()) {
            header.push_str(&format!(r#", Token="{token}""#));
        }
        header
    }
}

/// Validate an Emby/Drivemby URL path segment (`item_id`, `series_id`, `history_id`, `catalog_id`, `user_id`) (M2).
/// Rejects empty values, `/`, `\`, `..`, `?`, `#`, encoded path separators, and control characters.
pub fn validate_emby_path_segment<'a>(label: &str, value: &'a str) -> AppResult<&'a str> {
    if value.is_empty() {
        return Err(AppError::invalid_arg(format!(
            "Emby {label} cannot be empty"
        )));
    }
    if value == "."
        || value == ".."
        || value.contains("..")
        || value
            .chars()
            .any(|c| matches!(c, '/' | '\\' | '?' | '#') || c.is_control())
    {
        return Err(AppError::invalid_arg(format!(
            "Invalid characters in Emby {label}"
        )));
    }
    let lower = value.to_ascii_lowercase();
    if lower.contains("%2f") || lower.contains("%5c") {
        return Err(AppError::invalid_arg(format!(
            "Encoded path separators are not allowed in Emby {label}"
        )));
    }
    Ok(value)
}

pub(super) fn build_anon_client(
    proxy: Option<crate::workspace::service_config::ResolvedProxy>,
) -> AppResult<Client> {
    let mut builder = crate::http_client::builder()
        .no_proxy()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(DEFAULT_REQUEST_TIMEOUT)
        .redirect(Policy::none());
    if let Some(resolved) = proxy {
        builder = builder
            .proxy(resolved.proxy)
            .dns_resolver(Arc::new(
                crate::rexscript::net::ProxyHostExemptDnsResolver::new(&resolved.proxy_host),
            ));
    } else {
        builder = builder.dns_resolver(Arc::new(crate::rexscript::net::ValidatedDnsResolver));
    }
    builder
        .build()
        .map_err(|e| AppError::internal(format!("Failed creating anonymous HTTP client: {e}")))
}

/// Build the reqwest clients per B7 & M1:
/// 1) `api_client`: same-origin redirects ONLY (never leaks `X-Emby-Token` / `X-Emby-Authorization` cross-origin).
/// 2) `anon_https_client`: token-free client for HTTPS-only CDN/image redirects (direct with `ValidatedDnsResolver` and `Policy::none()`).
/// 3) `anon_http_client`: token-free client for catalogs with `allow_http=true` (direct with `ValidatedDnsResolver` and `Policy::none()`).
pub fn build_http_clients() -> AppResult<(Client, Client, Client)> {
    let api_client = build_api_client(None)?;
    let anon_https_client = build_anon_client(None)?;
    let anon_http_client = build_anon_client(None)?;

    Ok((api_client, anon_https_client, anon_http_client))
}

pub(super) fn build_api_client(proxy: Option<reqwest::Proxy>) -> AppResult<Client> {
    let same_origin_policy = Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("too many redirects");
        }
        if let Some(prev) = attempt.previous().last() {
            if urls_same_origin(prev, attempt.url()) {
                return attempt.follow();
            }
        }
        // Stop at cross-origin redirect so sensitive Emby headers are NEVER forwarded.
        attempt.stop()
    });

    let mut builder = crate::http_client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(DEFAULT_REQUEST_TIMEOUT)
        .redirect(same_origin_policy);
    if let Some(proxy) = proxy {
        builder = builder.no_proxy().proxy(proxy);
    }
    builder
        .build()
        .map_err(|e| AppError::internal(format!("Failed creating API HTTP client: {e}")))
}

/// Normalize a user-provided server base URL and enforce HTTPS unless `allow_http` is checked.
pub fn normalize_base_url(raw: &str, allow_http: bool) -> AppResult<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(AppError::invalid_arg("Server URL cannot be empty"));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|e| AppError::invalid_arg(format!("Invalid server URL '{trimmed}': {e}")))?;
    match parsed.scheme() {
        "https" => {}
        "http" if allow_http => {}
        "http" => {
            return Err(AppError::non_retryable(
                "drivemby.httpsRequired",
                "HTTPS is required by default; enable 'Allow LAN HTTP' explicitly to use plain HTTP",
            ));
        }
        other => {
            return Err(AppError::invalid_arg(format!(
                "Unsupported server URL scheme '{other}'"
            )));
        }
    }
    if parsed.host_str().is_none() {
        return Err(AppError::invalid_arg("Server URL must contain a host"));
    }
    Ok(trimmed.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub resolved_base_url: String,
    pub server_id: Option<String>,
    pub server_name: Option<String>,
    pub version: Option<String>,
}

/// Probe `/System/Info/Public` to determine whether the server expects root path or `/emby` prefix.
pub async fn probe_server(
    api_client: &Client,
    raw_url: &str,
    allow_http: bool,
) -> AppResult<ProbeResult> {
    let base = normalize_base_url(raw_url, allow_http)?;
    let fallback = match base.rsplit_once('/') {
        Some((root, segment))
            if segment.eq_ignore_ascii_case("emby") && Url::parse(root).is_ok() =>
        {
            root.to_owned()
        }
        _ => format!("{base}/emby"),
    };

    let mut last_err = None;
    for candidate in [base.clone(), fallback] {
        let probe_url = format!("{candidate}/System/Info/Public");
        match api_client
            .get(&probe_url)
            .header(ACCEPT, "application/json")
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(info) = resp.json::<PublicServerInfo>().await {
                    return Ok(ProbeResult {
                        resolved_base_url: candidate,
                        server_id: info.id,
                        server_name: info.server_name,
                        version: info.version,
                    });
                }
            }
            Ok(resp) => {
                last_err = Some(format!("HTTP {} from {probe_url}", resp.status().as_u16()));
            }
            Err(err) => {
                last_err = Some(err.to_string());
            }
        }
    }

    Err(AppError::retryable(
        "drivemby.probeFailed",
        format!(
            "Unable to reach Emby/Drivemby server at '{base}': {}",
            last_err.unwrap_or_else(|| "unknown error".into())
        ),
    ))
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct AuthRequestBody<'a> {
    username: &'a str,
    pw: &'a str,
}

struct AuthedRequest<'a> {
    method: Method,
    path: &'a str,
    query: &'a [(String, String)],
    json_body: Option<&'a serde_json::Value>,
    timeout: Option<Duration>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct PlaybackReportPayload {
    pub item_id: String,
    pub play_session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_source_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position_ticks: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_paused: Option<bool>,
}

/// Per-catalog Emby/Drivemby session with single-flight 401 re-authentication and backup failover.
pub struct DrivembySession {
    catalog_id: String,
    device_id: String,
    allow_http: bool,
    primary_url: String,
    active_base_url: RwLock<String>,
    backup_urls: RwLock<Vec<String>>,
    user_name: RwLock<String>,
    user_id: RwLock<String>,
    password_ref: RwLock<Option<String>>,
    token_ref: RwLock<Option<String>>,
    token: RwLock<(u64, Zeroizing<String>)>,
    auth_state: RwLock<SessionAuthState>,
    relogin_lock: Mutex<()>,
    last_relogin_failure: RwLock<Option<Instant>>,
    api_client: Client,
    anon_client: Client,
    db: Db,
    secrets: SecretStore,
    app_handle: Option<Arc<dyn EventSink>>,
    identity: ClientIdentity,
}

fn fill_played_percentage(percentage: &mut Option<f64>, position: Ticks, runtime: Option<Ticks>) {
    if percentage.is_none() && position.raw() > 0 {
        if let Some(runtime) = runtime.filter(|ticks| ticks.raw() > 0) {
            let ratio = position.raw() as f64 / runtime.raw() as f64;
            *percentage = Some((ratio * 100.0).clamp(0.0, 100.0));
        }
    }
}

impl DrivembySession {
    pub async fn from_catalog(
        row: &CatalogRow,
        api_client: Client,
        anon_client: Client,
        db: Db,
        secrets: SecretStore,
        app_handle: Option<Arc<dyn EventSink>>,
    ) -> Self {
        Self::from_catalog_with_identity(
            row,
            api_client,
            anon_client,
            db,
            secrets,
            app_handle,
            ClientIdentity::windows(),
        )
        .await
    }

    pub async fn from_catalog_with_identity(
        row: &CatalogRow,
        api_client: Client,
        anon_client: Client,
        db: Db,
        secrets: SecretStore,
        app_handle: Option<Arc<dyn EventSink>>,
        identity: ClientIdentity,
    ) -> Self {
        let initial_token = match row.token_ref.as_deref() {
            Some(tref) => match secrets.get(tref).await {
                Ok(tok) => tok,
                Err(SecretError::NotFound) => Zeroizing::new(String::new()),
                Err(err) => {
                    warn!(catalog_id = %row.id, error = %err, "Failed loading stored Emby token");
                    Zeroizing::new(String::new())
                }
            },
            None => Zeroizing::new(String::new()),
        };

        let mut initial_state = SessionAuthState::from_db_str(&row.auth_state);
        if initial_state == SessionAuthState::Ready && initial_token.is_empty() {
            initial_state = SessionAuthState::LoggedOut;
        }

        Self {
            catalog_id: row.id.clone(),
            device_id: row.device_id.clone(),
            allow_http: row.allow_http,
            primary_url: row.server_url.clone(),
            active_base_url: RwLock::new(row.latest_server_url.clone()),
            backup_urls: RwLock::new(row.backup_urls.clone()),
            user_name: RwLock::new(row.user_name.clone()),
            user_id: RwLock::new(row.user_id.clone()),
            password_ref: RwLock::new(row.password_ref.clone()),
            token_ref: RwLock::new(row.token_ref.clone()),
            token: RwLock::new((1, initial_token)),
            auth_state: RwLock::new(initial_state),
            relogin_lock: Mutex::new(()),
            last_relogin_failure: RwLock::new(None),
            api_client,
            anon_client,
            db,
            secrets,
            app_handle,
            identity,
        }
    }

    pub fn catalog_id(&self) -> &str {
        &self.catalog_id
    }

    pub fn allow_http(&self) -> bool {
        self.allow_http
    }

    pub fn auth_state(&self) -> SessionAuthState {
        *self.auth_state.read().unwrap_or_else(|p| p.into_inner())
    }

    pub fn active_base_url(&self) -> String {
        self.active_base_url
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    pub fn server_domains(&self) -> Vec<String> {
        let mut domains = vec![self.primary_url.clone()];
        domains.extend(
            self.backup_urls
                .read()
                .unwrap_or_else(|p| p.into_inner())
                .iter()
                .cloned(),
        );
        domains
    }

    /// Resolve a configured line for one playback request without mutating the
    /// shared session's current domain before the replacement can play.
    pub fn select_domain_index(&self, index: usize) -> AppResult<Url> {
        let domains = self.server_domains();
        let domain = domains.get(index).ok_or_else(|| {
            AppError::non_retryable(
                "auth.forbiddenTarget",
                "The server line does not belong to this catalog",
            )
        })?;
        let url = Url::parse(domain)
            .map_err(|_| AppError::invalid_arg("Invalid configured server line"))?;
        if !url.username().is_empty()
            || url.password().is_some()
            || url.host_str().is_none()
            || !(url.scheme() == "https" || self.allow_http && url.scheme() == "http")
        {
            return Err(AppError::invalid_arg("Invalid configured server line"));
        }
        Ok(url)
    }

    pub fn user_id(&self) -> String {
        self.user_id
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    pub fn current_token(&self) -> (u64, Zeroizing<String>) {
        self.token.read().unwrap_or_else(|p| p.into_inner()).clone()
    }

    fn emit_auth_state(&self, state: SessionAuthState) {
        if let Some(ref app) = self.app_handle {
            let payload = AuthStateEvent {
                catalog_id: self.catalog_id.clone(),
                state: state.as_db_str().to_string(),
            };
            crate::events::emit_to(
                app.as_ref(),
                &["main", "settings"],
                "drivemby://auth-state",
                payload,
            );
        }
    }

    fn build_auth_headers(&self, token: Option<&str>) -> AppResult<HeaderMap> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

        let auth_val = self.identity.auth_header(
            self.identity
                .device_id
                .as_deref()
                .unwrap_or(&self.device_id),
            token,
        );
        let mut hv = HeaderValue::from_str(&auth_val)
            .map_err(|e| AppError::internal(format!("Invalid X-Emby-Authorization header: {e}")))?;
        hv.set_sensitive(true);
        headers.insert(HeaderName::from_static("x-emby-authorization"), hv);

        if let Some(t) = token.filter(|s| !s.is_empty()) {
            let mut tv = HeaderValue::from_str(t)
                .map_err(|e| AppError::internal(format!("Invalid X-Emby-Token header: {e}")))?;
            tv.set_sensitive(true);
            headers.insert(HeaderName::from_static("x-emby-token"), tv);
        }
        Ok(headers)
    }

    /// Authenticate with `email` and `password`, store secrets in CredMan, fetch backup domains, and mark `Ready`.
    pub async fn authenticate_with_password(
        &self,
        email: &str,
        password: Zeroizing<String>,
        catalog_name: &str,
    ) -> AppResult<AuthResponseWire> {
        let _relogin_guard = self.relogin_lock.lock().await;
        let auth = self.do_authenticate_request(email, &password).await?;

        let access_token = auth
            .access_token
            .clone()
            .filter(|t| !t.is_empty())
            .ok_or_else(|| {
                AppError::non_retryable(
                    "drivemby.authFailed",
                    "Server authentication response did not contain AccessToken",
                )
            })?;
        let user_id = auth.user.as_ref().map(|u| u.id.clone()).unwrap_or_default();
        let server_id = auth.server_id.clone().unwrap_or_default();

        // Store secrets BEFORE committing DB updates (§3).
        let pw_ref = self
            .secrets
            .put(
                SecretKind::DrivembyPassword,
                &self.catalog_id,
                password,
                &format!("Drivemby · {catalog_name}"),
            )
            .await?;
        let tok_ref = self
            .secrets
            .put(
                SecretKind::DrivembyToken,
                &self.catalog_id,
                Zeroizing::new(access_token.clone()),
                &format!("Drivemby Token · {catalog_name}"),
            )
            .await?;

        {
            let mut tok_guard = self.token.write().unwrap_or_else(|p| p.into_inner());
            tok_guard.0 += 1;
            tok_guard.1 = Zeroizing::new(access_token);
        }
        *self.user_name.write().unwrap_or_else(|p| p.into_inner()) = email.to_string();
        *self.user_id.write().unwrap_or_else(|p| p.into_inner()) = user_id.clone();
        *self.password_ref.write().unwrap_or_else(|p| p.into_inner()) = Some(pw_ref.clone());
        *self.token_ref.write().unwrap_or_else(|p| p.into_inner()) = Some(tok_ref.clone());
        *self.auth_state.write().unwrap_or_else(|p| p.into_inner()) = SessionAuthState::Ready;
        *self
            .last_relogin_failure
            .write()
            .unwrap_or_else(|p| p.into_inner()) = None;

        // Best-effort fetch of backup HTTPS domains.
        let backup_urls = self.fetch_server_domains_inner().await.unwrap_or_default();
        if !backup_urls.is_empty() {
            *self.backup_urls.write().unwrap_or_else(|p| p.into_inner()) = backup_urls.clone();
        }
        let latest_url = self.active_base_url();

        self.db
            .update_catalog_auth_fields(
                self.catalog_id.clone(),
                user_id,
                server_id,
                latest_url,
                backup_urls,
                Some(pw_ref),
                Some(tok_ref),
                SessionAuthState::Ready.as_db_str().to_string(),
            )
            .await?;

        self.emit_auth_state(SessionAuthState::Ready);
        Ok(auth)
    }

    async fn do_authenticate_request(
        &self,
        email: &str,
        password: &Zeroizing<String>,
    ) -> AppResult<AuthResponseWire> {
        let base = self.active_base_url();
        let url = format!("{base}/Users/AuthenticateByName");
        let headers = self.build_auth_headers(None)?;
        let body = AuthRequestBody {
            username: email,
            pw: password.as_str(),
        };

        let resp = self
            .api_client
            .post(&url)
            .headers(headers)
            .json(&body)
            .send()
            .await
            .map_err(|e| {
                AppError::retryable(
                    "drivemby.networkError",
                    format!("Network error during Drivemby login: {e}"),
                )
            })?;

        let status = resp.status();
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err(AppError::non_retryable(
                "drivemby.passwordInvalid",
                "Invalid Drivemby email or connection password",
            ));
        }
        if !status.is_success() {
            return Err(AppError::retryable(
                "drivemby.httpError",
                format!("Drivemby login failed with HTTP {}", status.as_u16()),
            ));
        }

        resp.json::<AuthResponseWire>().await.map_err(|e| {
            AppError::non_retryable(
                "drivemby.decodeError",
                format!("Failed decoding Drivemby login response: {e}"),
            )
        })
    }

    /// Logout: `POST /Sessions/Logout`, delete stored token and password credentials, set `LoggedOut` (`needs_login`) (H1).
    pub async fn logout(&self) -> AppResult<()> {
        let (_, tok) = self.current_token();
        if !tok.is_empty() {
            let base = self.active_base_url();
            let url = format!("{base}/Sessions/Logout");
            if let Ok(headers) = self.build_auth_headers(Some(tok.as_str())) {
                let _ = self.api_client.post(&url).headers(headers).send().await;
            }
        }

        // Acquire relogin_lock so logout cannot race with an in-flight single_flight_relogin (H1).
        let _relogin_guard = self.relogin_lock.lock().await;

        let old_token_ref = self
            .token_ref
            .write()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        let old_password_ref = self
            .password_ref
            .write()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        {
            let mut tok_guard = self.token.write().unwrap_or_else(|p| p.into_inner());
            tok_guard.0 += 1;
            tok_guard.1 = Zeroizing::new(String::new());
        }
        *self.auth_state.write().unwrap_or_else(|p| p.into_inner()) = SessionAuthState::LoggedOut;
        *self
            .last_relogin_failure
            .write()
            .unwrap_or_else(|p| p.into_inner()) = None;

        self.db
            .update_catalog_state_only(
                self.catalog_id.clone(),
                SessionAuthState::LoggedOut.as_db_str().to_string(),
                true,
                true,
            )
            .await?;
        if let Some(tref) = old_token_ref {
            let _ = self.secrets.delete(&tref).await;
        }
        if let Some(pref) = old_password_ref {
            let _ = self.secrets.delete(&pref).await;
        }
        self.emit_auth_state(SessionAuthState::LoggedOut);
        Ok(())
    }

    async fn fetch_server_domains_inner(&self) -> AppResult<Vec<String>> {
        let (_, tok) = self.current_token();
        if tok.is_empty() {
            return Ok(Vec::new());
        }
        let base = self.active_base_url();
        let url = format!("{base}/System/Ext/ServerDomains");
        let headers = self.build_auth_headers(Some(tok.as_str()))?;
        let resp = self
            .api_client
            .get(&url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| AppError::retryable("drivemby.networkError", e.to_string()))?;
        if !resp.status().is_success() {
            return Ok(Vec::new());
        }
        let parsed: ServerDomainsResponse = resp.json().await.unwrap_or_default();
        // Only accept HTTPS backup URLs per §4.3.
        let mut urls = Vec::new();
        for domain in parsed.data {
            let trimmed = domain.url.trim().trim_end_matches('/');
            if let Ok(u) = Url::parse(trimmed) {
                if u.scheme() == "https"
                    && u.host_str().is_some()
                    && !urls.contains(&trimmed.to_string())
                {
                    urls.push(trimmed.to_string());
                }
            }
        }
        Ok(urls)
    }

    /// Execute an authenticated API request with:
    /// - Sticky `PasswordInvalid` short-circuit;
    /// - Single-flight 401 re-authentication (max 1 retry per request, 30s circuit breaker, `authLoop` guard);
    /// - Backup HTTPS domain failover ONLY on network/timeout/502/503/504 (NEVER on 4xx);
    /// - 429 `Retry-After` handling.
    pub async fn send_authed(
        &self,
        method: Method,
        path: &str,
        query: &[(String, String)],
        json_body: Option<&serde_json::Value>,
        timeout_override: Option<Duration>,
    ) -> AppResult<Response> {
        self.send_authed_on_base(
            AuthedRequest {
                method,
                path,
                query,
                json_body,
                timeout: timeout_override,
            },
            None,
        )
        .await
    }

    async fn send_authed_on_base(
        &self,
        request: AuthedRequest<'_>,
        base: Option<&str>,
    ) -> AppResult<Response> {
        match self.auth_state() {
            SessionAuthState::PasswordInvalid => {
                return Err(AppError::non_retryable(
                    "drivemby.passwordInvalid",
                    "Drivemby password is invalid; please update credentials in Settings",
                ));
            }
            SessionAuthState::LoggedOut => {
                return Err(AppError::non_retryable(
                    "drivemby.needsLogin",
                    "Drivemby session is logged out; please sign in again",
                ));
            }
            SessionAuthState::Ready | SessionAuthState::Offline => {}
        }

        let mut retried_after_401 = false;
        let mut retried_429 = false;

        loop {
            let (used_epoch, token) = self.current_token();
            if token.is_empty() {
                if !retried_after_401 {
                    self.single_flight_relogin(used_epoch).await?;
                    retried_after_401 = true;
                    continue;
                }
                return Err(AppError::non_retryable(
                    "drivemby.needsLogin",
                    "Drivemby session is not logged in",
                ));
            }

            let resp = self
                .send_with_failover(&request, base, token.as_str())
                .await?;

            let status = resp.status();
            if status == StatusCode::UNAUTHORIZED {
                if retried_after_401 {
                    return Err(AppError::non_retryable(
                        "drivemby.authLoop",
                        "Server returned 401 immediately after re-authentication",
                    ));
                }
                self.single_flight_relogin(used_epoch).await?;
                retried_after_401 = true;
                continue;
            }

            if status == StatusCode::TOO_MANY_REQUESTS && !retried_429 {
                let wait_secs = resp
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok())
                    .unwrap_or(2)
                    .min(MAX_RETRY_AFTER_SECS);
                warn!(
                    catalog_id = %self.catalog_id,
                    wait_secs,
                    "Drivemby rate-limited (429); respecting Retry-After"
                );
                tokio::time::sleep(Duration::from_secs(wait_secs)).await;
                retried_429 = true;
                continue;
            }

            return Ok(resp);
        }
    }

    async fn send_with_failover(
        &self,
        request: &AuthedRequest<'_>,
        explicit_base: Option<&str>,
        token: &str,
    ) -> AppResult<Response> {
        let candidates = if let Some(base) = explicit_base {
            vec![base.to_owned()]
        } else {
            let active = self.active_base_url();
            let mut candidates = vec![active.clone()];
            if self.primary_url != active {
                candidates.push(self.primary_url.clone());
            }
            for backup in self
                .backup_urls
                .read()
                .unwrap_or_else(|p| p.into_inner())
                .iter()
            {
                if !candidates.contains(backup) {
                    candidates.push(backup.clone());
                }
            }
            candidates
        };

        let headers = self.build_auth_headers(Some(token))?;
        let mut last_err: Option<AppError> = None;

        for (idx, base) in candidates.iter().enumerate() {
            let raw_url = format!("{base}{}", request.path);
            let full_url = if request.query.is_empty() {
                raw_url
            } else {
                Url::parse_with_params(&raw_url, request.query)
                    .map(|u| u.to_string())
                    .map_err(|e| AppError::invalid_arg(format!("Invalid request URL: {e}")))?
            };
            let mut req = self
                .api_client
                .request(request.method.clone(), &full_url)
                .headers(headers.clone());
            if let Some(body) = request.json_body {
                req = req.header(CONTENT_TYPE, "application/json").json(body);
            }
            if let Some(t) = request.timeout {
                req = req.timeout(t);
            }

            match req.send().await {
                Ok(resp) => {
                    let status = resp.status();
                    let is_gateway_fail = matches!(
                        status,
                        StatusCode::BAD_GATEWAY
                            | StatusCode::SERVICE_UNAVAILABLE
                            | StatusCode::GATEWAY_TIMEOUT
                    );
                    if is_gateway_fail && idx + 1 < candidates.len() {
                        warn!(
                            catalog_id = %self.catalog_id,
                            base = %base,
                            status = status.as_u16(),
                            "Gateway failure on Drivemby domain; trying backup domain"
                        );
                        last_err = Some(AppError::retryable(
                            "drivemby.gatewayError",
                            format!("HTTP {} from {base}", status.as_u16()),
                        ));
                        continue;
                    }

                    // Persist failover switch if we succeeded on a different domain.
                    if idx > 0 && !is_gateway_fail {
                        *self
                            .active_base_url
                            .write()
                            .unwrap_or_else(|p| p.into_inner()) = base.clone();
                        let _ = self
                            .db
                            .update_catalog_latest_url(self.catalog_id.clone(), base.clone(), None)
                            .await;
                        info!(
                            catalog_id = %self.catalog_id,
                            new_base = %base,
                            "Switched Drivemby active domain to backup"
                        );
                    }
                    return Ok(resp);
                }
                Err(err) => {
                    if explicit_base.is_some() {
                        return Err(AppError::retryable(
                            "drivemby.networkError",
                            "The selected server line is unavailable",
                        ));
                    }
                    warn!(
                        catalog_id = %self.catalog_id,
                        base = %base,
                        error = %err,
                        "Network error on Drivemby domain"
                    );
                    last_err = Some(AppError::retryable(
                        "drivemby.networkError",
                        format!("Drivemby request failed: {err}"),
                    ));
                    // Failover to next backup candidate on connect/timeout error.
                    continue;
                }
            }
        }

        Err(last_err.unwrap_or_else(|| {
            AppError::retryable("drivemby.networkError", "All Drivemby endpoints failed")
        }))
    }

    async fn single_flight_relogin(&self, failed_epoch: u64) -> AppResult<()> {
        let _guard = self.relogin_lock.lock().await;

        match self.auth_state() {
            SessionAuthState::PasswordInvalid => {
                return Err(AppError::non_retryable(
                    "drivemby.passwordInvalid",
                    "Drivemby password is invalid; please update credentials in Settings",
                ));
            }
            SessionAuthState::LoggedOut => {
                return Err(AppError::non_retryable(
                    "drivemby.needsLogin",
                    "Drivemby session is logged out; please sign in again",
                ));
            }
            SessionAuthState::Ready | SessionAuthState::Offline => {}
        }

        // Another in-flight request already refreshed the token -> reuse it immediately!
        let (cur_epoch, cur_tok) = self.current_token();
        if cur_epoch > failed_epoch && !cur_tok.is_empty() {
            return Ok(());
        }

        // 30-second failure circuit breaker.
        if let Some(last_fail) = *self
            .last_relogin_failure
            .read()
            .unwrap_or_else(|p| p.into_inner())
        {
            if last_fail.elapsed() < RELOGIN_CIRCUIT_BREAKER {
                return Err(AppError::retryable(
                    "drivemby.reloginCooldown",
                    "Recent Drivemby re-login failed; waiting before retrying",
                ));
            }
        }

        let pw_ref = self
            .password_ref
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let Some(pw_ref) = pw_ref else {
            self.mark_password_invalid().await;
            return Err(AppError::non_retryable(
                "drivemby.passwordInvalid",
                "No stored Drivemby connection password available",
            ));
        };

        let password = match self.secrets.get(&pw_ref).await {
            Ok(pw) => pw,
            Err(SecretError::NotFound | SecretError::Corrupt) => {
                *self.auth_state.write().unwrap_or_else(|p| p.into_inner()) =
                    SessionAuthState::LoggedOut;
                let _ = self
                    .db
                    .update_catalog_state_only(
                        self.catalog_id.clone(),
                        SessionAuthState::LoggedOut.as_db_str().to_string(),
                        false,
                        false,
                    )
                    .await;
                self.emit_auth_state(SessionAuthState::LoggedOut);
                return Err(AppError::non_retryable(
                    "drivemby.needsLogin",
                    "Stored Drivemby password was removed; please sign in again",
                ));
            }
            Err(err) => return Err(err.into()),
        };

        let email = self
            .user_name
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone();

        match self.do_authenticate_request(&email, &password).await {
            Ok(auth) => {
                let new_token = auth.access_token.filter(|t| !t.is_empty()).ok_or_else(|| {
                    AppError::non_retryable(
                        "drivemby.authFailed",
                        "Re-authentication returned empty AccessToken",
                    )
                })?;

                let tok_ref = self
                    .secrets
                    .put(
                        SecretKind::DrivembyToken,
                        &self.catalog_id,
                        Zeroizing::new(new_token.clone()),
                        "Drivemby Token",
                    )
                    .await?;

                {
                    let mut tok_guard = self.token.write().unwrap_or_else(|p| p.into_inner());
                    tok_guard.0 += 1;
                    tok_guard.1 = Zeroizing::new(new_token);
                }
                *self.token_ref.write().unwrap_or_else(|p| p.into_inner()) = Some(tok_ref.clone());
                *self.auth_state.write().unwrap_or_else(|p| p.into_inner()) =
                    SessionAuthState::Ready;
                *self
                    .last_relogin_failure
                    .write()
                    .unwrap_or_else(|p| p.into_inner()) = None;

                let uid = auth.user.map(|u| u.id).unwrap_or_else(|| self.user_id());
                *self.user_id.write().unwrap_or_else(|p| p.into_inner()) = uid.clone();

                let backups_snapshot = self
                    .backup_urls
                    .read()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone();
                let _ = self
                    .db
                    .update_catalog_auth_fields(
                        self.catalog_id.clone(),
                        uid,
                        auth.server_id.unwrap_or_default(),
                        self.active_base_url(),
                        backups_snapshot,
                        None,
                        Some(tok_ref),
                        SessionAuthState::Ready.as_db_str().to_string(),
                    )
                    .await;
                self.emit_auth_state(SessionAuthState::Ready);
                Ok(())
            }
            Err(err) if err.code == "drivemby.passwordInvalid" => {
                self.mark_password_invalid().await;
                Err(err)
            }
            Err(err) => {
                *self
                    .last_relogin_failure
                    .write()
                    .unwrap_or_else(|p| p.into_inner()) = Some(Instant::now());
                Err(err)
            }
        }
    }

    async fn mark_password_invalid(&self) {
        *self.auth_state.write().unwrap_or_else(|p| p.into_inner()) =
            SessionAuthState::PasswordInvalid;
        let _ = self
            .db
            .update_catalog_state_only(
                self.catalog_id.clone(),
                SessionAuthState::PasswordInvalid.as_db_str().to_string(),
                false,
                false,
            )
            .await;
        self.emit_auth_state(SessionAuthState::PasswordInvalid);
    }

    fn require_user_id(&self) -> AppResult<String> {
        let uid = self.user_id();
        if uid.is_empty() {
            Err(AppError::non_retryable(
                "drivemby.needsLogin",
                "Catalog has no authenticated UserId; please sign in",
            ))
        } else {
            validate_emby_path_segment("user_id", &uid)?;
            Ok(uid)
        }
    }

    async fn parse_json_response<T: serde::de::DeserializeOwned>(
        resp: Response,
        context: &str,
    ) -> AppResult<T> {
        let status = resp.status();
        if !status.is_success() {
            let retryable = status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS;
            return Err(AppError::new(
                "drivemby.httpError",
                format!("{context} failed with HTTP {}", status.as_u16()),
                retryable,
                Some(serde_json::json!({ "status": status.as_u16() })),
            ));
        }
        resp.json::<T>().await.map_err(|e| {
            AppError::non_retryable(
                "drivemby.decodeError",
                format!("Failed decoding {context} response: {e}"),
            )
        })
    }

    // -----------------------------------------------------------------------
    // Emby Library & Playback APIs (§3 & §4.3)
    // -----------------------------------------------------------------------

    async fn known_runtime_ticks(&self, item_ids: &[String]) -> HashMap<String, i64> {
        if item_ids.is_empty() {
            return HashMap::new();
        }
        match self
            .db
            .get_known_runtime_ticks_map(&self.catalog_id, item_ids)
            .await
        {
            Ok(runtimes) => runtimes,
            Err(err) => {
                warn!(catalog_id = %self.catalog_id, error = %err, "Failed reading local playback durations");
                HashMap::new()
            }
        }
    }

    async fn enrich_items_runtime(&self, items: &mut [ItemDto]) {
        let mut missing_ids = Vec::new();
        for item in items.iter_mut() {
            if item.run_time_ticks.is_some_and(|ticks| ticks.raw() > 0) {
                continue;
            }
            if let Some(runtime) = item
                .media_sources
                .iter()
                .filter_map(|source| source.run_time_ticks)
                .find(|ticks| ticks.raw() > 0)
            {
                item.run_time_ticks = Some(runtime);
            } else {
                missing_ids.push(item.id.clone());
            }
        }

        let runtimes = self.known_runtime_ticks(&missing_ids).await;
        for item in items {
            if item.run_time_ticks.is_none_or(|ticks| ticks.raw() <= 0) {
                item.run_time_ticks = runtimes.get(&item.id).copied().map(Ticks);
            }
            if let Some(data) = item.user_data.as_mut() {
                fill_played_percentage(
                    &mut data.played_percentage,
                    data.playback_position_ticks,
                    item.run_time_ticks,
                );
            }
        }
    }

    async fn with_items_runtime(&self, mut list: ItemListDto) -> ItemListDto {
        self.enrich_items_runtime(&mut list.items).await;
        list
    }

    async fn enrich_history_runtime(&self, entries: &mut [HistoryEntryDto]) {
        let missing_ids: Vec<_> = entries
            .iter()
            .filter(|entry| entry.run_time_ticks.is_none_or(|ticks| ticks.raw() <= 0))
            .map(|entry| entry.item_id.clone())
            .collect();
        let runtimes = self.known_runtime_ticks(&missing_ids).await;
        for entry in entries {
            if entry.run_time_ticks.is_none_or(|ticks| ticks.raw() <= 0) {
                entry.run_time_ticks = runtimes.get(&entry.item_id).copied().map(Ticks);
            }
            fill_played_percentage(
                &mut entry.played_percentage,
                entry.playback_position_ticks,
                entry.run_time_ticks,
            );
        }
    }

    pub async fn get_views(&self) -> AppResult<ItemListDto> {
        let uid = self.require_user_id()?;
        let resp = self
            .send_authed(Method::GET, &format!("/Users/{uid}/Views"), &[], None, None)
            .await?;
        let wire: ItemListWire = Self::parse_json_response(resp, "Views").await?;
        Ok(self.with_items_runtime(self.wire_list_to_dto(wire)).await)
    }

    pub async fn get_items(&self, params: &ItemsQueryParams) -> AppResult<ItemListDto> {
        let uid = self.require_user_id()?;
        let mut query = params.to_query_pairs();
        query.push((
            "Fields".into(),
            "Overview,ProductionYear,PremiereDate,DateCreated,ProviderIds,Genres,Studios,People,Chapters,MediaSources,UserData".into(),
        ));
        let resp = self
            .send_authed(
                Method::GET,
                &format!("/Users/{uid}/Items"),
                &query,
                None,
                None,
            )
            .await?;
        let wire: ItemListWire = Self::parse_json_response(resp, "Items").await?;
        Ok(self.with_items_runtime(self.wire_list_to_dto(wire)).await)
    }

    pub async fn get_item(&self, item_id: &str) -> AppResult<ItemDto> {
        let uid = self.require_user_id()?;
        validate_emby_path_segment("item_id", item_id)?;
        let resp = self
            .send_authed(
                Method::GET,
                &format!("/Users/{uid}/Items/{item_id}"),
                &[],
                None,
                None,
            )
            .await?;
        let wire: ItemWire = Self::parse_json_response(resp, "Item detail").await?;
        let mut item = ItemDto::from_wire(&self.catalog_id, wire);
        self.enrich_items_runtime(std::slice::from_mut(&mut item))
            .await;
        Ok(item)
    }

    pub async fn get_latest(
        &self,
        parent_id: Option<&str>,
        limit: Option<u32>,
    ) -> AppResult<Vec<ItemDto>> {
        let uid = self.require_user_id()?;
        let mut query = vec![(
            "Limit".into(),
            limit.unwrap_or(20).clamp(1, 200).to_string(),
        )];
        if let Some(pid) = parent_id.filter(|s| !s.is_empty()) {
            query.push(("ParentId".into(), pid.to_string()));
        }
        let resp = self
            .send_authed(
                Method::GET,
                &format!("/Users/{uid}/Items/Latest"),
                &query,
                None,
                None,
            )
            .await?;
        let status = resp.status();
        if !status.is_success() {
            return Err(AppError::new(
                "drivemby.httpError",
                format!("Items/Latest failed with HTTP {}", status.as_u16()),
                status.is_server_error(),
                Some(serde_json::json!({ "status": status.as_u16() })),
            ));
        }
        let raw_vals: Vec<serde_json::Value> = resp.json().await.unwrap_or_default();
        let mut out = Vec::with_capacity(raw_vals.len());
        for val in raw_vals {
            if let Ok(item) = serde_json::from_value::<ItemWire>(val) {
                out.push(ItemDto::from_wire(&self.catalog_id, item));
            }
        }
        self.enrich_items_runtime(&mut out).await;
        Ok(out)
    }

    pub async fn get_seasons(&self, series_id: &str) -> AppResult<ItemListDto> {
        let uid = self.require_user_id()?;
        validate_emby_path_segment("series_id", series_id)?;
        let query = vec![("UserId".into(), uid)];
        let resp = self
            .send_authed(
                Method::GET,
                &format!("/Shows/{series_id}/Seasons"),
                &query,
                None,
                None,
            )
            .await?;
        let wire: ItemListWire = Self::parse_json_response(resp, "Seasons").await?;
        Ok(self.with_items_runtime(self.wire_list_to_dto(wire)).await)
    }

    pub async fn get_episodes(
        &self,
        series_id: &str,
        params: &ItemsQueryParams,
    ) -> AppResult<ItemListDto> {
        let uid = self.require_user_id()?;
        validate_emby_path_segment("series_id", series_id)?;
        let mut query = params.to_query_pairs();
        query.push(("UserId".into(), uid));
        query.push((
            "Fields".into(),
            "Overview,MediaSources,UserData,Chapters".into(),
        ));
        let resp = self
            .send_authed(
                Method::GET,
                &format!("/Shows/{series_id}/Episodes"),
                &query,
                None,
                None,
            )
            .await?;
        let wire: ItemListWire = Self::parse_json_response(resp, "Episodes").await?;
        Ok(self.with_items_runtime(self.wire_list_to_dto(wire)).await)
    }

    pub async fn get_next_up(
        &self,
        series_id: Option<&str>,
        limit: Option<u32>,
    ) -> AppResult<ItemListDto> {
        let uid = self.require_user_id()?;
        let mut query = vec![
            ("UserId".into(), uid),
            (
                "Limit".into(),
                limit.unwrap_or(20).clamp(1, 200).to_string(),
            ),
        ];
        if let Some(sid) = series_id.filter(|s| !s.is_empty()) {
            query.push(("SeriesId".into(), sid.to_string()));
        }
        let resp = self
            .send_authed(Method::GET, "/Shows/NextUp", &query, None, None)
            .await?;
        let wire: ItemListWire = Self::parse_json_response(resp, "NextUp").await?;
        Ok(self.with_items_runtime(self.wire_list_to_dto(wire)).await)
    }

    pub async fn get_resume(
        &self,
        start_index: Option<i64>,
        limit: Option<u32>,
    ) -> AppResult<ItemListDto> {
        let uid = self.require_user_id()?;
        let query = vec![
            (
                "StartIndex".into(),
                start_index.unwrap_or(0).max(0).to_string(),
            ),
            (
                "Limit".into(),
                limit.unwrap_or(50).clamp(1, 200).to_string(),
            ),
        ];
        let resp = self
            .send_authed(
                Method::GET,
                &format!("/Users/{uid}/Items/Resume"),
                &query,
                None,
                None,
            )
            .await?;
        let wire: ItemListWire = Self::parse_json_response(resp, "Resume").await?;
        Ok(self.with_items_runtime(self.wire_list_to_dto(wire)).await)
    }

    pub async fn hide_from_resume(&self, item_id: &str, hide: bool) -> AppResult<UserDataDto> {
        let uid = self.require_user_id()?;
        validate_emby_path_segment("item_id", item_id)?;
        let query = vec![("Hide".into(), hide.to_string())];
        let resp = self
            .send_authed(
                Method::POST,
                &format!("/Users/{uid}/Items/{item_id}/HideFromResume"),
                &query,
                Some(&serde_json::json!({})),
                None,
            )
            .await?;
        let wire: UserDataWire = Self::parse_json_response(resp, "HideFromResume").await?;
        Ok(UserDataDto::from(wire))
    }

    pub async fn set_favorite(&self, item_id: &str, favorite: bool) -> AppResult<UserDataDto> {
        let uid = self.require_user_id()?;
        validate_emby_path_segment("item_id", item_id)?;
        let method = if favorite {
            Method::POST
        } else {
            Method::DELETE
        };
        let body = if favorite {
            Some(serde_json::json!({}))
        } else {
            None
        };
        let resp = self
            .send_authed(
                method,
                &format!("/Users/{uid}/FavoriteItems/{item_id}"),
                &[],
                body.as_ref(),
                None,
            )
            .await?;
        let wire: UserDataWire = Self::parse_json_response(resp, "FavoriteItems").await?;
        Ok(UserDataDto::from(wire))
    }

    pub async fn set_played(&self, item_id: &str, played: bool) -> AppResult<UserDataDto> {
        let uid = self.require_user_id()?;
        validate_emby_path_segment("item_id", item_id)?;
        let method = if played { Method::POST } else { Method::DELETE };
        let body = if played {
            Some(serde_json::json!({}))
        } else {
            None
        };
        let resp = self
            .send_authed(
                method,
                &format!("/Users/{uid}/PlayedItems/{item_id}"),
                &[],
                body.as_ref(),
                None,
            )
            .await?;
        let wire: UserDataWire = Self::parse_json_response(resp, "PlayedItems").await?;
        Ok(UserDataDto::from(wire))
    }

    pub async fn set_watchlist(&self, item_id: &str, watchlisted: bool) -> AppResult<UserDataDto> {
        let uid = self.require_user_id()?;
        validate_emby_path_segment("item_id", item_id)?;
        let method = if watchlisted {
            Method::POST
        } else {
            Method::DELETE
        };
        let body = if watchlisted {
            Some(serde_json::json!({}))
        } else {
            None
        };
        let resp = self
            .send_authed(
                method,
                &format!("/Users/{uid}/WatchlistItems/{item_id}"),
                &[],
                body.as_ref(),
                None,
            )
            .await?;
        let wire: UserDataWire = Self::parse_json_response(resp, "WatchlistItems").await?;
        Ok(UserDataDto::from(wire))
    }

    pub async fn get_watchlist(&self, params: &ItemsQueryParams) -> AppResult<ItemListDto> {
        let uid = self.require_user_id()?;
        let query = params.to_query_pairs();
        let resp = self
            .send_authed(
                Method::GET,
                &format!("/Users/{uid}/Watchlist"),
                &query,
                None,
                None,
            )
            .await?;
        let wire: ItemListWire = Self::parse_json_response(resp, "Watchlist").await?;
        Ok(self.with_items_runtime(self.wire_list_to_dto(wire)).await)
    }

    // -----------------------------------------------------------------------
    // Phase 4 Incremental Queries with `api_response_cache` & graceful degradation (§3.4)
    // -----------------------------------------------------------------------

    async fn read_api_cache<T: serde::de::DeserializeOwned>(
        &self,
        cache_key: &str,
        allow_stale_ms: i64,
    ) -> Option<(T, bool)> {
        let now = now_unix_ms();
        let key = cache_key.to_string();
        let row: Option<(String, i64, i64)> = self
            .db
            .cache_read(move |conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT payload_json, stored_at, expires_at FROM api_response_cache WHERE cache_key = ?1",
                    )
                    .map_err(map_sqlite_err)?;
                let mut rows = stmt.query([&key]).map_err(map_sqlite_err)?;
                if let Some(r) = rows.next().map_err(map_sqlite_err)? {
                    Ok(Some((
                        r.get(0).map_err(map_sqlite_err)?,
                        r.get(1).map_err(map_sqlite_err)?,
                        r.get(2).map_err(map_sqlite_err)?,
                    )))
                } else {
                    Ok(None)
                }
            })
            .await
            .ok()
            .flatten();

        let (payload_json, stored_at, expires_at) = row?;
        let is_fresh = expires_at > now;
        let within_grace = allow_stale_ms > 0 && now.saturating_sub(stored_at) <= allow_stale_ms;
        if !is_fresh && !within_grace {
            return None;
        }
        let parsed = serde_json::from_str::<T>(&payload_json).ok()?;
        Some((parsed, is_fresh))
    }

    async fn write_api_cache<T: serde::Serialize>(
        &self,
        cache_key: &str,
        endpoint_kind: &str,
        value: &T,
        ttl_ms: i64,
    ) {
        let Ok(payload_json) = serde_json::to_string(value) else {
            return;
        };
        let now = now_unix_ms();
        let expires_at = now.saturating_add(ttl_ms);
        let key = cache_key.to_string();
        let cid = self.catalog_id.clone();
        let kind = endpoint_kind.to_string();
        let _ = self
            .db
            .cache_write(move |tx| {
                tx.execute(
                    "INSERT INTO api_response_cache (cache_key, catalog_id, endpoint_kind, payload_json, stored_at, expires_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT(cache_key) DO UPDATE SET
                         payload_json = excluded.payload_json,
                         stored_at = excluded.stored_at,
                         expires_at = excluded.expires_at",
                    rusqlite::params![key, cid, kind, payload_json, now, expires_at],
                )
                .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await;
    }

    pub async fn get_similar(&self, item_id: &str, limit: Option<u32>) -> AppResult<ItemListDto> {
        const TTL_MS: i64 = 30 * 60 * 1000;
        const STALE_GRACE_MS: i64 = 7 * 24 * 60 * 60 * 1000;

        let uid = self.require_user_id()?;
        validate_emby_path_segment("item_id", item_id)?;
        let clamped_limit = limit.unwrap_or(20).clamp(1, 50);
        let cache_key = format!("similar:{}:{}:{}", self.catalog_id, item_id, clamped_limit);

        if let Some((cached, true)) = self.read_api_cache::<ItemListDto>(&cache_key, 0).await {
            return Ok(self.with_items_runtime(cached).await);
        }

        let query = vec![
            ("UserId".into(), uid),
            ("Limit".into(), clamped_limit.to_string()),
            (
                "Fields".into(),
                "Overview,ProductionYear,Genres,MediaSources,UserData".into(),
            ),
        ];
        match self
            .send_authed(
                Method::GET,
                &format!("/Items/{item_id}/Similar"),
                &query,
                None,
                None,
            )
            .await
        {
            Ok(resp) => {
                let status = resp.status();
                if status.is_server_error() {
                    if let Some((cached, _)) = self
                        .read_api_cache::<ItemListDto>(&cache_key, STALE_GRACE_MS)
                        .await
                    {
                        return Ok(self.with_items_runtime(cached).await);
                    }
                }
                if matches!(
                    status,
                    StatusCode::NOT_FOUND
                        | StatusCode::METHOD_NOT_ALLOWED
                        | StatusCode::NOT_IMPLEMENTED
                ) {
                    return Ok(ItemListDto {
                        items: Vec::new(),
                        total_record_count: 0,
                    });
                }
                let wire: ItemListWire = Self::parse_json_response(resp, "Similar").await?;
                let dto = self.wire_list_to_dto(wire);
                self.write_api_cache(&cache_key, "similar", &dto, TTL_MS)
                    .await;
                Ok(self.with_items_runtime(dto).await)
            }
            Err(_) => {
                if let Some((stale, _)) = self
                    .read_api_cache::<ItemListDto>(&cache_key, STALE_GRACE_MS)
                    .await
                {
                    return Ok(self.with_items_runtime(stale).await);
                }
                Ok(ItemListDto {
                    items: Vec::new(),
                    total_record_count: 0,
                })
            }
        }
    }

    pub async fn get_person_detail(&self, person_id: &str) -> AppResult<PersonDetailDto> {
        const TTL_MS: i64 = 6 * 60 * 60 * 1000;
        const STALE_GRACE_MS: i64 = 7 * 24 * 60 * 60 * 1000;

        let uid = self.require_user_id()?;
        validate_emby_path_segment("person_id", person_id)?;
        let cache_key = format!("person_detail:{}:{}", self.catalog_id, person_id);

        if let Some((cached, true)) = self.read_api_cache::<PersonDetailDto>(&cache_key, 0).await {
            return Ok(cached);
        }

        let unsupported_placeholder = || PersonDetailDto {
            id: person_id.to_string(),
            name: String::new(),
            overview: None,
            birth_date: None,
            birth_place: None,
            primary_url: None,
            provider_ids: std::collections::HashMap::new(),
            capability_supported: false,
        };

        match self
            .send_authed(
                Method::GET,
                &format!("/Users/{uid}/Items/{person_id}"),
                &[],
                None,
                None,
            )
            .await
        {
            Ok(resp) => {
                let status = resp.status();
                if status.is_server_error() {
                    if let Some((cached, _)) = self
                        .read_api_cache::<PersonDetailDto>(&cache_key, STALE_GRACE_MS)
                        .await
                    {
                        return Ok(cached);
                    }
                }
                if matches!(
                    status,
                    StatusCode::BAD_REQUEST
                        | StatusCode::NOT_FOUND
                        | StatusCode::METHOD_NOT_ALLOWED
                        | StatusCode::NOT_IMPLEMENTED
                ) {
                    return Ok(unsupported_placeholder());
                }
                let wire: PersonDetailWire =
                    Self::parse_json_response(resp, "Person detail").await?;
                let primary_url = wire
                    .image_tags
                    .get("Primary")
                    .filter(|t| !t.is_empty())
                    .map(|tag| {
                        build_rex_img_url(&self.catalog_id, &wire.id, "Primary", 0, Some(tag))
                    });
                let dto = PersonDetailDto {
                    id: if wire.id.is_empty() {
                        person_id.to_string()
                    } else {
                        wire.id
                    },
                    name: wire.name,
                    overview: wire.overview,
                    birth_date: wire.premiere_date,
                    birth_place: wire.production_locations.into_iter().next(),
                    primary_url,
                    provider_ids: wire.provider_ids,
                    capability_supported: true,
                };
                self.write_api_cache(&cache_key, "person_detail", &dto, TTL_MS)
                    .await;
                Ok(dto)
            }
            Err(_) => {
                if let Some((stale, _)) = self
                    .read_api_cache::<PersonDetailDto>(&cache_key, STALE_GRACE_MS)
                    .await
                {
                    return Ok(stale);
                }
                Ok(unsupported_placeholder())
            }
        }
    }

    pub async fn get_person_items(
        &self,
        person_id: &str,
        params: &ItemsQueryParams,
    ) -> AppResult<ItemListDto> {
        const TTL_MS: i64 = 15 * 60 * 1000;
        const STALE_GRACE_MS: i64 = 7 * 24 * 60 * 60 * 1000;

        let uid = self.require_user_id()?;
        validate_emby_path_segment("person_id", person_id)?;

        let mut merged = params.clone();
        merged.recursive = Some(merged.recursive.unwrap_or(true));
        if merged.include_item_types.is_none() {
            merged.include_item_types = Some(vec!["Movie".into(), "Series".into()]);
        }
        merged.person_ids = Some(vec![person_id.to_string()]);
        let mut query = merged.to_query_pairs();
        query.push((
            "Fields".into(),
            "Overview,ProductionYear,Genres,MediaSources,UserData".into(),
        ));

        let encoded_query = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(&query)
            .finish();
        let cache_key = format!(
            "person_items:{}:{:x}",
            self.catalog_id,
            Sha256::digest(encoded_query.as_bytes())
        );
        if let Some((cached, true)) = self.read_api_cache::<ItemListDto>(&cache_key, 0).await {
            return Ok(self.with_items_runtime(cached).await);
        }

        match self
            .send_authed(
                Method::GET,
                &format!("/Users/{uid}/Items"),
                &query,
                None,
                None,
            )
            .await
        {
            Ok(resp) => {
                let status = resp.status();
                if status.is_server_error() {
                    if let Some((cached, _)) = self
                        .read_api_cache::<ItemListDto>(&cache_key, STALE_GRACE_MS)
                        .await
                    {
                        return Ok(self.with_items_runtime(cached).await);
                    }
                }
                if matches!(
                    status,
                    StatusCode::NOT_FOUND
                        | StatusCode::METHOD_NOT_ALLOWED
                        | StatusCode::NOT_IMPLEMENTED
                ) {
                    return Ok(ItemListDto {
                        items: Vec::new(),
                        total_record_count: 0,
                    });
                }
                let wire: ItemListWire = Self::parse_json_response(resp, "Person items").await?;
                let dto = self.wire_list_to_dto(wire);
                self.write_api_cache(&cache_key, "person_items", &dto, TTL_MS)
                    .await;
                Ok(self.with_items_runtime(dto).await)
            }
            Err(_) => {
                if let Some((stale, _)) = self
                    .read_api_cache::<ItemListDto>(&cache_key, STALE_GRACE_MS)
                    .await
                {
                    return Ok(self.with_items_runtime(stale).await);
                }
                Ok(ItemListDto {
                    items: Vec::new(),
                    total_record_count: 0,
                })
            }
        }
    }

    pub async fn get_upcoming(
        &self,
        start_index: Option<i64>,
        limit: Option<u32>,
    ) -> AppResult<UpcomingListDto> {
        const TTL_MS: i64 = 30 * 60 * 1000;
        const STALE_GRACE_MS: i64 = 7 * 24 * 60 * 60 * 1000;

        let uid = self.require_user_id()?;
        let start = start_index.unwrap_or(0).max(0);
        let lim = limit.unwrap_or(50).clamp(1, 200);
        let cache_key = format!("upcoming:{}:{}:{}", self.catalog_id, start, lim);

        if let Some((mut cached, true)) =
            self.read_api_cache::<UpcomingListDto>(&cache_key, 0).await
        {
            cached.from_cache = true;
            self.enrich_items_runtime(&mut cached.items).await;
            return Ok(cached);
        }

        let query = vec![
            ("UserId".into(), uid),
            ("StartIndex".into(), start.to_string()),
            ("Limit".into(), lim.to_string()),
            ("Fields".into(), "Overview,PremiereDate,UserData".into()),
        ];

        match self
            .send_authed(Method::GET, "/Shows/Upcoming", &query, None, None)
            .await
        {
            Ok(resp) => {
                let status = resp.status();
                if status.is_server_error() {
                    if let Some((mut cached, _)) = self
                        .read_api_cache::<UpcomingListDto>(&cache_key, STALE_GRACE_MS)
                        .await
                    {
                        cached.from_cache = true;
                        self.enrich_items_runtime(&mut cached.items).await;
                        return Ok(cached);
                    }
                }
                if matches!(
                    status,
                    StatusCode::NOT_FOUND
                        | StatusCode::METHOD_NOT_ALLOWED
                        | StatusCode::NOT_IMPLEMENTED
                ) {
                    return Ok(UpcomingListDto {
                        items: Vec::new(),
                        total_record_count: 0,
                        capability_supported: false,
                        from_cache: false,
                    });
                }
                let wire: ItemListWire = Self::parse_json_response(resp, "Shows/Upcoming").await?;
                let list = self.wire_list_to_dto(wire);
                let mut dto = UpcomingListDto {
                    items: list.items,
                    total_record_count: list.total_record_count,
                    capability_supported: true,
                    from_cache: false,
                };
                self.write_api_cache(&cache_key, "upcoming", &dto, TTL_MS)
                    .await;
                self.enrich_items_runtime(&mut dto.items).await;
                Ok(dto)
            }
            Err(_) => {
                if let Some((mut stale, _)) = self
                    .read_api_cache::<UpcomingListDto>(&cache_key, STALE_GRACE_MS)
                    .await
                {
                    stale.from_cache = true;
                    self.enrich_items_runtime(&mut stale.items).await;
                    return Ok(stale);
                }
                Ok(UpcomingListDto {
                    items: Vec::new(),
                    total_record_count: 0,
                    capability_supported: false,
                    from_cache: false,
                })
            }
        }
    }

    pub async fn get_genres(
        &self,
        parent_id: Option<&str>,
        start_index: Option<i64>,
        limit: Option<u32>,
    ) -> AppResult<GenreListDto> {
        const TTL_MS: i64 = 60 * 60 * 1000;
        const STALE_GRACE_MS: i64 = 7 * 24 * 60 * 60 * 1000;

        let uid = self.require_user_id()?;
        let start = start_index.unwrap_or(0).max(0);
        let lim = limit.unwrap_or(100).clamp(1, 200);
        let parent_clean = parent_id.filter(|s| !s.is_empty());
        let cache_key = format!(
            "genres:{}:{}:{}:{}",
            self.catalog_id,
            parent_clean.unwrap_or("*"),
            start,
            lim
        );

        if let Some((cached, true)) = self.read_api_cache::<GenreListDto>(&cache_key, 0).await {
            return Ok(cached);
        }

        let mut query = vec![
            ("UserId".into(), uid),
            ("StartIndex".into(), start.to_string()),
            ("Limit".into(), lim.to_string()),
        ];
        if let Some(pid) = parent_clean {
            query.push(("ParentId".into(), pid.to_string()));
        }

        match self
            .send_authed(Method::GET, "/Genres", &query, None, None)
            .await
        {
            Ok(resp) => {
                let status = resp.status();
                if status.is_server_error() {
                    if let Some((cached, _)) = self
                        .read_api_cache::<GenreListDto>(&cache_key, STALE_GRACE_MS)
                        .await
                    {
                        return Ok(cached);
                    }
                }
                if matches!(
                    status,
                    StatusCode::NOT_FOUND
                        | StatusCode::METHOD_NOT_ALLOWED
                        | StatusCode::NOT_IMPLEMENTED
                ) {
                    return Ok(GenreListDto {
                        items: Vec::new(),
                        total_record_count: 0,
                    });
                }
                let wire: GenreListWire = Self::parse_json_response(resp, "Genres").await?;
                let total = wire.total_record_count.unwrap_or(wire.items.len() as i64);
                let items = wire
                    .items
                    .into_iter()
                    .map(|g| GenreDto {
                        id: g.id,
                        name: g.name,
                        item_count: g.item_count.or(g.child_count),
                    })
                    .collect();
                let dto = GenreListDto {
                    items,
                    total_record_count: total,
                };
                self.write_api_cache(&cache_key, "genres", &dto, TTL_MS)
                    .await;
                Ok(dto)
            }
            Err(_) => {
                if let Some((stale, _)) = self
                    .read_api_cache::<GenreListDto>(&cache_key, STALE_GRACE_MS)
                    .await
                {
                    return Ok(stale);
                }
                Ok(GenreListDto {
                    items: Vec::new(),
                    total_record_count: 0,
                })
            }
        }
    }

    pub async fn get_playback_history(
        &self,
        cursor: Option<&str>,
        start_index: Option<i64>,
        limit: Option<u32>,
        search_term: Option<&str>,
        item_id: Option<&str>,
    ) -> AppResult<PlaybackHistoryDto> {
        let uid = self.require_user_id()?;
        let mut query = Vec::new();
        if let Some(c) = cursor.filter(|s| !s.is_empty()) {
            query.push(("Cursor".into(), c.to_string()));
        } else if let Some(idx) = start_index {
            query.push(("StartIndex".into(), idx.max(0).to_string()));
        }
        query.push((
            "Limit".into(),
            limit.unwrap_or(50).clamp(1, 200).to_string(),
        ));
        if let Some(st) = search_term.filter(|s| !s.trim().is_empty()) {
            query.push(("SearchTerm".into(), st.to_string()));
        }
        if let Some(iid) = item_id.filter(|s| !s.is_empty()) {
            query.push(("ItemId".into(), iid.to_string()));
        }
        let resp = self
            .send_authed(
                Method::GET,
                &format!("/Users/{uid}/PlaybackHistory"),
                &query,
                None,
                None,
            )
            .await?;
        let wire: PlaybackHistoryResponseWire =
            Self::parse_json_response(resp, "PlaybackHistory").await?;
        let total = wire.total_record_count.unwrap_or(wire.items.len() as i64);
        let mut items: Vec<_> = wire.items.into_iter().map(HistoryEntryDto::from).collect();
        self.enrich_history_runtime(&mut items).await;
        Ok(PlaybackHistoryDto {
            items,
            total_record_count: total,
            next_cursor: wire.next_cursor,
        })
    }

    pub async fn delete_playback_history(&self, history_id: &str) -> AppResult<()> {
        let uid = self.require_user_id()?;
        validate_emby_path_segment("history_id", history_id)?;
        let resp = self
            .send_authed(
                Method::DELETE,
                &format!("/Users/{uid}/PlaybackHistory/{history_id}"),
                &[],
                None,
                None,
            )
            .await?;
        if !resp.status().is_success() {
            return Err(AppError::new(
                "drivemby.httpError",
                format!(
                    "Delete playback history failed with HTTP {}",
                    resp.status().as_u16()
                ),
                resp.status().is_server_error(),
                None,
            ));
        }
        Ok(())
    }

    pub async fn clear_playback_history(&self, before: Option<&str>) -> AppResult<()> {
        let uid = self.require_user_id()?;
        let body = match before.filter(|s| !s.is_empty()) {
            Some(b) => serde_json::json!({ "Before": b }),
            None => serde_json::json!({}),
        };
        let resp = self
            .send_authed(
                Method::POST,
                &format!("/Users/{uid}/PlaybackHistory/Clear"),
                &[],
                Some(&body),
                None,
            )
            .await?;
        if !resp.status().is_success() {
            return Err(AppError::new(
                "drivemby.httpError",
                format!(
                    "Clear playback history failed with HTTP {}",
                    resp.status().as_u16()
                ),
                resp.status().is_server_error(),
                None,
            ));
        }
        Ok(())
    }

    /// Fetch `POST /Items/{id}/PlaybackInfo` with canonical `PLAYER_UA` (15s timeout).
    pub async fn get_playback_info(
        &self,
        item_id: &str,
        media_source_id: Option<&str>,
    ) -> AppResult<PlaybackInfoResponseWire> {
        self.get_playback_info_on_line(item_id, media_source_id, None)
            .await
            .map(|(wire, _)| wire)
    }

    pub async fn get_playback_info_on_line(
        &self,
        item_id: &str,
        media_source_id: Option<&str>,
        line_index: Option<usize>,
    ) -> AppResult<(PlaybackInfoResponseWire, Url)> {
        let uid = self.require_user_id()?;
        validate_emby_path_segment("item_id", item_id)?;
        let mut body = serde_json::json!({
            "UserId": uid,
            "PlaybackUserAgent": self.identity.player_ua,
        });
        if let Some(msid) = media_source_id.filter(|s| !s.is_empty()) {
            body["MediaSourceId"] = serde_json::Value::String(msid.to_string());
        }
        let path = format!("/Items/{item_id}/PlaybackInfo");
        let (resp, base) = if let Some(index) = line_index {
            let base = self.select_domain_index(index)?;
            let resp = self
                .send_authed_on_base(
                    AuthedRequest {
                        method: Method::POST,
                        path: &path,
                        query: &[],
                        json_body: Some(&body),
                        timeout: Some(PLAYBACK_INFO_TIMEOUT),
                    },
                    Some(base.as_str().trim_end_matches('/')),
                )
                .await?;
            (resp, base)
        } else {
            let resp = self
                .send_authed(
                    Method::POST,
                    &path,
                    &[],
                    Some(&body),
                    Some(PLAYBACK_INFO_TIMEOUT),
                )
                .await?;
            let base = Url::parse(&self.active_base_url())
                .map_err(|_| AppError::internal("Invalid catalog domain"))?;
            (resp, base)
        };
        let wire: PlaybackInfoResponseWire =
            Self::parse_json_response(resp, "PlaybackInfo").await?;
        if let Some(ref err_code) = wire.error_code {
            if !err_code.is_empty() {
                return Err(AppError::new(
                    format!("drivemby.playback.{err_code}"),
                    format!("Drivemby PlaybackInfo returned ErrorCode '{err_code}'"),
                    false,
                    Some(serde_json::json!({ "errorCode": err_code })),
                ));
            }
        }
        Ok((wire, base))
    }

    pub async fn report_playing(&self, payload: &PlaybackReportPayload) -> AppResult<()> {
        let body = serde_json::to_value(payload).map_err(|e| AppError::internal(e.to_string()))?;
        let resp = self
            .send_authed(Method::POST, "/Sessions/Playing", &[], Some(&body), None)
            .await?;
        Self::check_empty_ok(resp, "Sessions/Playing")
    }

    pub async fn report_progress(&self, payload: &PlaybackReportPayload) -> AppResult<()> {
        let body = serde_json::to_value(payload).map_err(|e| AppError::internal(e.to_string()))?;
        let resp = self
            .send_authed(
                Method::POST,
                "/Sessions/Playing/Progress",
                &[],
                Some(&body),
                None,
            )
            .await?;
        Self::check_empty_ok(resp, "Sessions/Playing/Progress")
    }

    pub async fn report_stopped(
        &self,
        payload: &PlaybackReportPayload,
    ) -> AppResult<Option<UserDataDto>> {
        let body = serde_json::to_value(payload).map_err(|e| AppError::internal(e.to_string()))?;
        let resp = self
            .send_authed(
                Method::POST,
                "/Sessions/Playing/Stopped",
                &[],
                Some(&body),
                None,
            )
            .await?;
        let status = resp.status();
        if !status.is_success() {
            return Err(AppError::new(
                "drivemby.httpError",
                format!(
                    "Sessions/Playing/Stopped failed with HTTP {}",
                    status.as_u16()
                ),
                status.is_server_error(),
                Some(serde_json::json!({ "status": status.as_u16() })),
            ));
        }
        // Some Emby servers return 204 No Content, others return updated UserData JSON.
        let text = resp.text().await.unwrap_or_default();
        if text.trim().is_empty() {
            return Ok(None);
        }
        Ok(serde_json::from_str::<UserDataWire>(&text)
            .ok()
            .map(UserDataDto::from))
    }

    pub async fn report_ping(&self, play_session_id: &str) -> AppResult<()> {
        let body = serde_json::json!({ "PlaySessionId": play_session_id });
        let resp = self
            .send_authed(
                Method::POST,
                "/Sessions/Playing/Ping",
                &[],
                Some(&body),
                None,
            )
            .await?;
        Self::check_empty_ok(resp, "Sessions/Playing/Ping")
    }

    fn check_empty_ok(resp: Response, context: &str) -> AppResult<()> {
        let status = resp.status();
        if status.is_success() {
            Ok(())
        } else {
            Err(AppError::new(
                "drivemby.httpError",
                format!("{context} failed with HTTP {}", status.as_u16()),
                status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS,
                Some(serde_json::json!({ "status": status.as_u16() })),
            ))
        }
    }

    fn wire_list_to_dto(&self, wire: ItemListWire) -> ItemListDto {
        let total = wire.total_record_count.unwrap_or(wire.items.len() as i64);
        let items = wire
            .items
            .into_iter()
            .map(|item| ItemDto::from_wire(&self.catalog_id, item))
            .collect();
        ItemListDto {
            items,
            total_record_count: total,
        }
    }

    /// Fetch an image via the same-origin API client; if the server returns a cross-origin 3xx
    /// redirect (e.g. to a CDN), follow `Location` manually using the **token-free** `anon_client` (B7).
    pub async fn fetch_image_bytes(
        &self,
        item_id: &str,
        image_type: &str,
        index: u32,
        tag: Option<&str>,
    ) -> AppResult<(Vec<u8>, String)> {
        validate_emby_path_segment("item_id", item_id)?;
        validate_emby_path_segment("image_type", image_type)?;
        let mut query = Vec::new();
        if let Some(t) = tag.filter(|s| !s.is_empty()) {
            query.push(("tag".into(), t.to_string()));
        }
        // The image proxy supplies only an optional cache tag; add one size per image type.
        let sizing: &[(&str, &str)] = match image_type {
            "Primary" | "Thumb" | "Banner" => &[("maxWidth", "600"), ("quality", "90")],
            "Backdrop" => &[("maxWidth", "1280"), ("quality", "88")],
            "Logo" => &[("maxWidth", "600")],
            "Chapter" => &[("maxWidth", "480"), ("quality", "85")],
            _ => &[],
        };
        query.extend(
            sizing
                .iter()
                .map(|&(key, value)| (key.into(), value.into())),
        );
        let path = format!("/Items/{item_id}/Images/{image_type}/{index}");
        let (bytes, content_type) = self.fetch_raster(&path, &query).await?;
        let content_type = if image_type == "Chapter" {
            validate_external_image(&content_type, &bytes)?
        } else {
            content_type
        };
        Ok((bytes, content_type))
    }

    async fn fetch_raster(
        &self,
        path: &str,
        query: &[(String, String)],
    ) -> AppResult<(Vec<u8>, String)> {
        const MAX_IMAGE_RETRIES: usize = 2;
        let cancel = crate::request::token();
        for attempt in 0..=MAX_IMAGE_RETRIES {
            match self.fetch_raster_once(path, query, &cancel).await {
                Ok(ok) => return Ok(ok),
                Err(RasterAttemptError::Cancelled) => {
                    return Err(AppError::non_retryable(
                        "drivemby.imageCancelled",
                        "Image fetch cancelled",
                    ));
                }
                Err(RasterAttemptError::Fatal(err)) => return Err(err),
                Err(RasterAttemptError::Retryable { err, retry_after }) => {
                    if attempt >= MAX_IMAGE_RETRIES {
                        return Err(err);
                    }
                    let backoff = retry_after.unwrap_or_else(|| match attempt {
                        0 => Duration::from_millis(250),
                        _ => Duration::from_millis(750),
                    });
                    tokio::select! {
                        _ = cancel.cancelled() => {
                            return Err(AppError::non_retryable(
                                "drivemby.imageCancelled",
                                "Image fetch cancelled",
                            ));
                        }
                        _ = tokio::time::sleep(backoff) => {}
                    }
                }
            }
        }
        unreachable!("fetch_raster retry loop always returns")
    }

    async fn fetch_raster_once(
        &self,
        path: &str,
        query: &[(String, String)],
        cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<(Vec<u8>, String), RasterAttemptError> {
        if cancel.is_cancelled() {
            return Err(RasterAttemptError::Cancelled);
        }
        let mut resp = tokio::select! {
            _ = cancel.cancelled() => return Err(RasterAttemptError::Cancelled),
            res = self.send_authed(Method::GET, path, query, None, None) => {
                match res {
                    Ok(r) => r,
                    Err(err) if err.retryable => {
                        let sanitized = if err.code == "drivemby.networkError" {
                            AppError::retryable(
                                "drivemby.networkError",
                                "Drivemby image request failed due to network error",
                            )
                        } else {
                            err
                        };
                        return Err(RasterAttemptError::Retryable {
                            err: sanitized,
                            retry_after: None,
                        });
                    }
                    Err(err) => return Err(RasterAttemptError::Fatal(err)),
                }
            }
        };

        let mut current_url = resp.url().clone();
        let mut hop = 0usize;
        while resp.status().is_redirection() {
            if hop >= 5 {
                return Err(RasterAttemptError::Fatal(AppError::non_retryable(
                    "drivemby.imageRedirectBlocked",
                    "Too many image redirects",
                )));
            }
            let location = resp
                .headers()
                .get(LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| {
                    RasterAttemptError::Fatal(AppError::non_retryable(
                        "drivemby.imageRedirectMissing",
                        "Image 3xx response missing Location header",
                    ))
                })?;
            let next_url = current_url.join(location).map_err(|_| {
                RasterAttemptError::Fatal(AppError::non_retryable(
                    "drivemby.imageRedirectBlocked",
                    "Invalid image redirect URL",
                ))
            })?;

            // Block SSRF targets on every hop. Only unit tests hosting both mock origin
            // and mock CDN on 127.0.0.1 bypass the loopback check on hop 0.
            let allow_test_loopback = cfg!(test)
                && hop == 0
                && self.allow_http
                && matches!(current_url.host(), Some(url::Host::Ipv4(ip)) if ip.is_loopback())
                && matches!(next_url.host(), Some(url::Host::Ipv4(ip)) if ip.is_loopback())
                && matches!(next_url.scheme(), "http" | "https")
                && next_url.username().is_empty()
                && next_url.password().is_none();

            if !allow_test_loopback {
                crate::rexscript::net::validate_egress_url(next_url.as_str(), !self.allow_http)
                    .map_err(|err| {
                        RasterAttemptError::Fatal(AppError::non_retryable(
                            "drivemby.imageRedirectBlocked",
                            err.message,
                        ))
                    })?;
            }

            current_url = next_url.clone();
            hop += 1;

            // Follow cross-origin CDN redirects using the token-free `anon_client`.
            resp = tokio::select! {
                _ = cancel.cancelled() => return Err(RasterAttemptError::Cancelled),
                res = self.anon_client.get(next_url).send() => {
                    res.map_err(map_raster_reqwest_err)?
                }
            };
        }

        let status = resp.status();
        if !status.is_success() {
            let code = status.as_u16();
            let retry_after = if status == StatusCode::TOO_MANY_REQUESTS {
                parse_retry_after_capped(resp.headers())
            } else {
                None
            };
            let err = AppError::new(
                "drivemby.imageHttpError",
                format!("Image fetch returned HTTP {code}"),
                status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS,
                Some(serde_json::json!({ "status": code })),
            );
            if matches!(code, 429 | 502 | 503 | 504) {
                return Err(RasterAttemptError::Retryable { err, retry_after });
            }
            return Err(RasterAttemptError::Fatal(err));
        }

        let content_type = resp
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(ToString::to_string)
            .unwrap_or_else(|| "image/jpeg".to_string());

        let mut bytes = Vec::new();
        loop {
            let next_chunk = tokio::select! {
                _ = cancel.cancelled() => return Err(RasterAttemptError::Cancelled),
                chunk = resp.chunk() => {
                    chunk.map_err(|_| RasterAttemptError::Retryable {
                        err: AppError::retryable("drivemby.imageReadError", "Could not read image data"),
                        retry_after: None,
                    })?
                }
            };
            let Some(chunk) = next_chunk else { break };
            if bytes.len().saturating_add(chunk.len()) > MAX_IMAGE_BYTES {
                return Err(RasterAttemptError::Fatal(AppError::non_retryable(
                    "drivemby.imageTooLarge",
                    "Image exceeds 16 MiB maximum size",
                )));
            }
            bytes.extend_from_slice(&chunk);
        }

        Ok((bytes, content_type))
    }
}

enum RasterAttemptError {
    Cancelled,
    Fatal(AppError),
    Retryable {
        err: AppError,
        retry_after: Option<Duration>,
    },
}

fn parse_retry_after_capped(headers: &HeaderMap) -> Option<Duration> {
    headers
        .get(RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(|secs| Duration::from_secs(secs).min(Duration::from_secs(3)))
}

fn map_raster_reqwest_err(err: reqwest::Error) -> RasterAttemptError {
    if crate::rexscript::net::is_blocked_dns_error(&err) {
        return RasterAttemptError::Fatal(AppError::non_retryable(
            "drivemby.imageRedirectBlocked",
            "Image request blocked by DNS egress policy",
        ));
    }
    if err.is_timeout() {
        return RasterAttemptError::Retryable {
            err: AppError::retryable("drivemby.imageTimeout", "Image request timed out"),
            retry_after: None,
        };
    }
    if err.is_connect() {
        return RasterAttemptError::Retryable {
            err: AppError::retryable(
                "drivemby.imageNetworkError",
                "Failed connecting to image host",
            ),
            retry_after: None,
        };
    }
    RasterAttemptError::Retryable {
        err: AppError::retryable("drivemby.imageNetworkError", "Image network request failed"),
        retry_after: None,
    }
}

fn is_avif_magic(bytes: &[u8]) -> bool {
    let Some(header) = bytes.first_chunk::<8>() else {
        return false;
    };
    let box_size = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
    if &header[4..] != b"ftyp" || !(16..=bytes.len()).contains(&box_size) {
        return false;
    }
    matches!(&bytes[8..12], b"avif" | b"avis")
        || bytes[16..box_size]
            .as_chunks::<4>()
            .0
            .iter()
            .any(|brand| matches!(brand, b"avif" | b"avis"))
}

fn validate_external_image(raw_type: &str, bytes: &[u8]) -> AppResult<String> {
    let content_type = super::image_route::sanitize_image_content_type(raw_type);
    let declared_type = raw_type.split(';').next().unwrap_or_default().trim();
    let matches_magic = match content_type.as_str() {
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => bytes.starts_with(b"\xff\xd8\xff"),
        "image/webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        "image/gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "image/avif" => is_avif_magic(bytes),
        _ => false,
    };
    if bytes.len() <= MAX_IMAGE_BYTES
        && declared_type.eq_ignore_ascii_case(&content_type)
        && !raw_type.chars().any(char::is_control)
        && matches_magic
    {
        return Ok(content_type);
    }
    Err(AppError::non_retryable(
        "drivemby.imageBlockedType",
        "External image has an unsupported or mismatched raster format",
    ))
}

/// Disk + `cache.db` backed image proxy service for `rex-img://` custom protocol (B8).
#[derive(Clone)]
pub struct ImageProxyService {
    db: Db,
    cache_dir: PathBuf,
    in_flight: Arc<std::sync::Mutex<HashMap<String, Weak<ImageFlight>>>>,
    fetch_permits: Arc<tokio::sync::Semaphore>,
}

type ImageBytes = (Vec<u8>, String);
type ImageFlight = tokio::sync::OnceCell<AppResult<CachedImage>>;

#[derive(Clone)]
struct CachedImage {
    path: Option<PathBuf>,
    bytes: Option<Arc<Vec<u8>>>,
    content_type: String,
    is_immutable: bool,
}

impl CachedImage {
    async fn into_bytes(self) -> AppResult<ImageBytes> {
        let bytes = if let Some(bytes) = self.bytes {
            Arc::unwrap_or_clone(bytes)
        } else {
            let path = self
                .path
                .ok_or_else(|| AppError::internal("Missing cached image path"))?;
            tokio::fs::read(path).await.map_err(|e| {
                AppError::retryable("storage.io", format!("Could not read cached image: {e}"))
            })?
        };
        Ok((bytes, self.content_type))
    }

    fn into_file(self) -> AppResult<(PathBuf, String, bool)> {
        let path = self.path.ok_or_else(|| {
            AppError::retryable("storage.io", "Image could not be written to the cache")
        })?;
        Ok((
            path,
            super::image_route::sanitize_image_content_type(&self.content_type),
            self.is_immutable,
        ))
    }
}

struct ImageRequest<'a> {
    catalog: &'a str,
    item: &'a str,
    kind: &'a str,
    index: u32,
    tag: Option<&'a str>,
}

impl ImageProxyService {
    pub fn new(db: Db) -> Self {
        let cache_dir = db.cache_dir().join("image-cache");
        let _ = fs::create_dir_all(&cache_dir);
        Self {
            db,
            cache_dir,
            in_flight: Arc::new(std::sync::Mutex::new(HashMap::new())),
            fetch_permits: Arc::new(tokio::sync::Semaphore::new(8)),
        }
    }

    pub fn compute_cache_key(
        catalog_id: &str,
        item_id: &str,
        image_type: &str,
        index: u32,
        tag: Option<&str>,
    ) -> String {
        let mut hasher = Sha256::new();
        hasher.update(catalog_id.as_bytes());
        hasher.update(b"/");
        hasher.update(item_id.as_bytes());
        hasher.update(b"/");
        hasher.update(image_type.as_bytes());
        hasher.update(b"/");
        hasher.update(index.to_string().as_bytes());
        hasher.update(b"/");
        hasher.update(tag.unwrap_or("").as_bytes());
        let digest = hasher.finalize();
        let mut hex = String::with_capacity(digest.len() * 2);
        for b in digest {
            use std::fmt::Write;
            let _ = write!(&mut hex, "{b:02x}");
        }
        hex
    }

    /// Retrieve an image from the shared cache for the Windows protocol response.
    pub async fn get_or_fetch(
        &self,
        session: &DrivembySession,
        item_id: &str,
        image_type: &str,
        index: u32,
        tag: Option<&str>,
    ) -> AppResult<ImageBytes> {
        self.load_catalog_image(session, item_id, image_type, index, tag)
            .await?
            .into_bytes()
            .await
    }

    pub async fn get_or_fetch_trickplay(
        &self,
        session: &DrivembySession,
        item_id: &str,
        width: u32,
        tile_index: u32,
        media_source_id: Option<&str>,
    ) -> AppResult<ImageBytes> {
        self.load_trickplay_image(session, item_id, width, tile_index, media_source_id)
            .await?
            .into_bytes()
            .await
    }

    pub async fn get_or_fetch_external(
        &self,
        net: &crate::rexscript::net::RexNetService,
        raw_url: &str,
    ) -> AppResult<ImageBytes> {
        self.load_external_image(net, raw_url)
            .await?
            .into_bytes()
            .await
    }

    async fn load_catalog_image(
        &self,
        session: &DrivembySession,
        item_id: &str,
        image_type: &str,
        index: u32,
        tag: Option<&str>,
    ) -> AppResult<CachedImage> {
        self.get_or_fetch_image(
            ImageRequest {
                catalog: session.catalog_id(),
                item: item_id,
                kind: image_type,
                index,
                tag,
            },
            session.fetch_image_bytes(item_id, image_type, index, tag),
        )
        .await
    }

    async fn load_trickplay_image(
        &self,
        session: &DrivembySession,
        item_id: &str,
        width: u32,
        tile_index: u32,
        media_source_id: Option<&str>,
    ) -> AppResult<CachedImage> {
        validate_emby_path_segment("item_id", item_id)?;
        if !(64..=1920).contains(&width) || tile_index > 10_000 {
            return Err(AppError::invalid_arg(
                "Invalid Trickplay dimensions or tile index",
            ));
        }
        let query = if let Some(id) = media_source_id {
            validate_emby_path_segment("media_source_id", id)?;
            vec![("MediaSourceId".into(), id.to_string())]
        } else {
            Vec::new()
        };
        let path = format!("/Videos/{item_id}/Trickplay/{width}/{tile_index}.jpg");
        self.get_or_fetch_image(
            ImageRequest {
                catalog: session.catalog_id(),
                item: item_id,
                kind: &format!("Trickplay-{width}"),
                index: tile_index,
                tag: media_source_id,
            },
            async {
                let (bytes, content_type) = session.fetch_raster(&path, &query).await?;
                let content_type = validate_external_image(&content_type, &bytes)?;
                Ok((bytes, content_type))
            },
        )
        .await
    }

    /// Fetch a public HTTPS image with the same credentials and redirect policy as RexScript.
    async fn load_external_image(
        &self,
        net: &crate::rexscript::net::RexNetService,
        raw_url: &str,
    ) -> AppResult<CachedImage> {
        let norm_url = crate::rexscript::net::validate_egress_url(raw_url, true)?.to_string();
        self.get_or_fetch_image(
            ImageRequest {
                catalog: "__ext__",
                item: &norm_url,
                kind: "External",
                index: 0,
                tag: None,
            },
            async {
                let dl = net
                    .fetch_controlled_bytes(
                        &norm_url,
                        &std::collections::BTreeMap::new(),
                        Duration::from_secs(15),
                        MAX_IMAGE_BYTES,
                        true,
                        crate::request::token(),
                    )
                    .await?;
                if !(200..300).contains(&dl.status) {
                    return Err(AppError::new(
                        "drivemby.imageHttpError",
                        format!("External image fetch returned HTTP {}", dl.status),
                        dl.status >= 500,
                        Some(serde_json::json!({ "status": dl.status })),
                    ));
                }

                let raw_ct = dl
                    .headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
                    .map(|(_, v)| v.as_str())
                    .unwrap_or_default();
                let content_type = validate_external_image(raw_ct, &dl.body)?;
                Ok((dl.body, content_type))
            },
        )
        .await
    }

    async fn get_or_fetch_image(
        &self,
        request: ImageRequest<'_>,
        fetch: impl std::future::Future<Output = AppResult<ImageBytes>>,
    ) -> AppResult<CachedImage> {
        let key = Self::compute_cache_key(
            request.catalog,
            request.item,
            request.kind,
            request.index,
            request.tag,
        );
        self.single_flight(&key, self.load_image(request, &key, fetch))
            .await
    }

    async fn load_image(
        &self,
        image: ImageRequest<'_>,
        key: &str,
        fetch: impl std::future::Future<Output = AppResult<ImageBytes>>,
    ) -> AppResult<CachedImage> {
        let now = now_unix_ms();
        let rel_path = format!("{}/{key}", &key[..2]);
        let path = self.cache_dir.join(&rel_path);
        let external = image.catalog == "__ext__";
        let lookup = key.to_owned();
        let cached: Option<(String, Option<i64>)> = self
            .db
            .cache_read(move |conn| {
                use rusqlite::OptionalExtension;
                conn.query_row(
                    "SELECT content_type, expires_at FROM image_cache WHERE cache_key = ?1",
                    [&lookup],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(map_sqlite_err)
            })
            .await?;
        if let Some((content_type, expiry)) = cached {
            if expiry.is_none_or(|expiry| expiry > now)
                && tokio::fs::symlink_metadata(&path)
                    .await
                    .is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_IMAGE_BYTES as u64)
            {
                let content_type = if external {
                    tokio::fs::read(&path)
                        .await
                        .ok()
                        .and_then(|bytes| validate_external_image(&content_type, &bytes).ok())
                } else {
                    Some(content_type)
                };
                if let Some(content_type) = content_type {
                    let accessed = key.to_owned();
                    let _ = self
                        .db
                        .cache_write(move |tx| {
                            tx.execute(
                                "UPDATE image_cache SET last_accessed_at = ?1 WHERE cache_key = ?2",
                                rusqlite::params![now, accessed],
                            )
                            .map_err(map_sqlite_err)?;
                            Ok(())
                        })
                        .await;
                    return Ok(CachedImage {
                        path: Some(path),
                        bytes: None,
                        content_type,
                        is_immutable: expiry.is_none(),
                    });
                }
            }
        }

        let _permit = self
            .fetch_permits
            .acquire()
            .await
            .map_err(|_| AppError::internal("Image proxy is closed"))?;
        let (bytes, content_type) = fetch.await?;
        let is_immutable = !external
            && !image.kind.starts_with("Trickplay-")
            && image.tag.is_some_and(|tag| !tag.is_empty());
        let expires_at = if is_immutable {
            None
        } else if external {
            Some(now.saturating_add(24 * 60 * 60 * 1000))
        } else {
            Some(now.saturating_add(UNTAGGED_IMAGE_TTL_MS))
        };
        let bytes = Arc::new(bytes);
        let saved = atomic_write_image(path.clone(), bytes.clone())
            .await
            .is_ok();
        if saved {
            let key = key.to_owned();
            let catalog = image.catalog.to_owned();
            let item = if external {
                key.clone()
            } else {
                image.item.to_owned()
            };
            let kind = image.kind.to_owned();
            let index = i64::from(image.index);
            let tag = image.tag.map(str::to_owned);
            let mime = content_type.clone();
            let size = bytes.len() as i64;
            let _ = self.db.cache_write(move |tx| {
                tx.execute(
                    "INSERT INTO image_cache (
                        cache_key, catalog_id, item_id, image_type, image_index, tag,
                        content_type, file_path, size_bytes, fetched_at, expires_at, last_accessed_at
                    ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?10)
                    ON CONFLICT(cache_key) DO UPDATE SET content_type=excluded.content_type,
                        file_path=excluded.file_path, size_bytes=excluded.size_bytes,
                        fetched_at=excluded.fetched_at, expires_at=excluded.expires_at,
                        last_accessed_at=excluded.last_accessed_at",
                    rusqlite::params![key, catalog, item, kind, index, tag, mime, rel_path, size, now, expires_at],
                ).map_err(map_sqlite_err)?;
                Ok(())
            }).await;
        }
        Ok(CachedImage {
            path: saved.then_some(path),
            bytes: Some(bytes),
            content_type,
            is_immutable,
        })
    }

    async fn single_flight(
        &self,
        key: &str,
        work: impl std::future::Future<Output = AppResult<CachedImage>>,
    ) -> AppResult<CachedImage> {
        let flight = {
            let mut flights = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
            flights.retain(|_, weak| weak.strong_count() > 0);
            if let Some(flight) = flights.get(key).and_then(Weak::upgrade) {
                flight
            } else {
                let flight = Arc::new(ImageFlight::new());
                flights.insert(key.to_owned(), Arc::downgrade(&flight));
                flight
            }
        };
        flight.get_or_init(|| work).await.clone()
    }

    /// Resolve a route to a controlled file path for Android.
    pub async fn fetch_file(
        &self,
        registry: &super::DrivembyRegistry,
        net: &crate::rexscript::net::RexNetService,
        route: super::image_route::RexImgRoute,
    ) -> AppResult<(PathBuf, String, bool)> {
        use super::image_route::{sanitize_image_content_type, RexImgRoute};
        let fetched = match route {
            RexImgRoute::Avatar { env_id, version } => {
                let (path, _, content_type) =
                    crate::workspace::environments::read_avatar_file(&self.db, &env_id).await?;
                return Ok((
                    path,
                    sanitize_image_content_type(content_type),
                    version.is_some(),
                ));
            }
            RexImgRoute::Catalog {
                catalog_id,
                item_id,
                image_type,
                index,
                tag,
            } => {
                let session = registry.require_session(&catalog_id).await?;
                self.load_catalog_image(&session, &item_id, &image_type, index, tag.as_deref())
                    .await?
            }
            RexImgRoute::Trickplay {
                catalog_id,
                item_id,
                width,
                tile_index,
                media_source_id,
            } => {
                let session = registry.require_session(&catalog_id).await?;
                self.load_trickplay_image(
                    &session,
                    &item_id,
                    width,
                    tile_index,
                    media_source_id.as_deref(),
                )
                .await?
            }
            RexImgRoute::External { url } => self.load_external_image(net, &url).await?,
        };
        fetched.into_file()
    }
}

async fn atomic_write_image(path: PathBuf, bytes: Arc<Vec<u8>>) -> std::io::Result<()> {
    // Keep temp-file cleanup with the blocking write, even if the async caller is cancelled.
    tokio::task::spawn_blocking(move || {
        let parent = path
            .parent()
            .ok_or_else(|| std::io::Error::other("Image cache has no parent directory"))?;
        fs::create_dir_all(parent)?;
        let temporary = path.with_file_name(format!(".tmp-{}", uuid::Uuid::new_v4()));
        let result =
            fs::write(&temporary, bytes.as_slice()).and_then(|()| fs::rename(&temporary, path));
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result
    })
    .await
    .map_err(std::io::Error::other)?
}

/// Parse a `rex-img://` URI into `(catalog_id, item_id, image_type, index, tag)`.
/// Supports `rex-img://localhost/{catalog}/{item}/{type}/{index}?tag=...`,
/// `rex-img://{catalog}/{item}/{type}/{index}?tag=...`, and Windows WebView2's
/// rewritten `http(s)://rex-img.localhost/{catalog}/{item}/{type}/{index}?tag=...`.
pub fn parse_rex_img_uri(raw: &str) -> AppResult<(String, String, String, u32, Option<String>)> {
    let url =
        Url::parse(raw).map_err(|e| AppError::invalid_arg(format!("Invalid rex-img URI: {e}")))?;

    let is_webview2_rewrite = matches!(url.scheme(), "http" | "https")
        && url
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case("rex-img.localhost"));
    if url.scheme() != "rex-img" && !is_webview2_rewrite {
        return Err(AppError::invalid_arg("Expected rex-img:// scheme"));
    }

    let mut segs: Vec<String> = Vec::new();
    if !is_webview2_rewrite {
        if let Some(host) = url.host_str() {
            if !host.eq_ignore_ascii_case("localhost") && !host.is_empty() {
                segs.push(host.to_string());
            }
        }
    }
    if let Some(path_segs) = url.path_segments() {
        for s in path_segs {
            if !s.is_empty() {
                segs.push(s.to_string());
            }
        }
    }

    if segs.len() < 3 || segs.len() > 4 {
        return Err(AppError::invalid_arg(
            "rex-img URI must have format rex-img://localhost/{catalog}/{item}/{type}[/{index}]",
        ));
    }

    let catalog_id = segs[0].clone();
    let item_id = segs[1].clone();
    let image_type = segs[2].clone();
    validate_emby_path_segment("catalog_id", &catalog_id)?;
    validate_emby_path_segment("item_id", &item_id)?;
    if !matches!(
        image_type.as_str(),
        "Primary" | "Backdrop" | "Logo" | "Thumb" | "Banner" | "Chapter"
    ) {
        return Err(AppError::invalid_arg("Unsupported image type"));
    }
    let index = if segs.len() == 4 {
        segs[3]
            .parse::<u32>()
            .map_err(|_| AppError::invalid_arg("Invalid image index"))?
    } else {
        0
    };

    let tag = url
        .query_pairs()
        .find(|(k, _)| k == "tag")
        .map(|(_, v)| v.into_owned())
        .filter(|s| !s.is_empty());

    debug!(
        catalog_id,
        item_id, image_type, index, "Parsed rex-img request"
    );
    Ok((catalog_id, item_id, image_type, index, tag))
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::Full;
    use hyper::body::Incoming;
    use hyper::server::conn::http1;
    use hyper::service::service_fn;
    use hyper_util::rt::TokioIo;
    use std::convert::Infallible;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use tokio::net::TcpListener;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            static CTR: AtomicUsize = AtomicUsize::new(0);
            let p = std::env::temp_dir().join(format!(
                "rex-drivemby-test-{}-{}",
                std::process::id(),
                CTR.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn enrich_playback_runtime_uses_sources_and_local_events_and_preserves_server_values() {
        use crate::drivemby::models::HistoryEntryWire;

        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        db.write(|tx| {
            tx.execute_batch(
                "INSERT INTO catalogs (id, kind, name, server_url, latest_server_url, user_name, device_id, created_at, modified_at)
                 VALUES ('cat', 'drivemby', 'Catalog', 'https://example.invalid', 'https://example.invalid', '', 'device', 1, 1);
                 INSERT INTO playback_events (id, session_uuid, catalog_id, item_id, started_at, runtime_ticks)
                 VALUES ('1', '1', 'cat', 'source', 10, 500),
                        ('2', '2', 'cat', 'local', 10, 100),
                        ('3', '3', 'cat', 'server', 10, 500);",
            )
            .map_err(map_sqlite_err)
        })
        .await
        .unwrap();
        let row = db.get_catalog("cat").await.unwrap().unwrap();
        let client = Client::new();
        let session = DrivembySession::from_catalog(
            &row,
            client.clone(),
            client,
            db.clone(),
            SecretStore::new(db.clone()),
            None,
        )
        .await;

        let wire: Vec<ItemWire> = serde_json::from_value(serde_json::json!([
            {
                "Id": "source", "RunTimeTicks": -1,
                "MediaSources": [
                    { "Id": "empty", "RunTimeTicks": 0 },
                    { "Id": "positive", "RunTimeTicks": 200 },
                    { "Id": "alternate", "RunTimeTicks": 300 }
                ],
                "UserData": { "PlaybackPositionTicks": 80 }
            },
            { "Id": "local", "UserData": { "PlaybackPositionTicks": 25 } },
            {
                "Id": "server", "RunTimeTicks": 400,
                "MediaSources": [{ "Id": "alternate", "RunTimeTicks": 200 }],
                "UserData": { "PlaybackPositionTicks": 100, "PlayedPercentage": 0.0 }
            },
            { "Id": "trusted-runtime", "RunTimeTicks": 200, "UserData": { "PlaybackPositionTicks": 50 } },
            { "Id": "unknown", "UserData": { "PlaybackPositionTicks": 30 } }
        ]))
        .unwrap();
        let mut items: Vec<_> = wire
            .into_iter()
            .map(|item| ItemDto::from_wire(&row.id, item))
            .collect();
        session.enrich_items_runtime(&mut items).await;
        let results: Vec<_> = items
            .iter()
            .map(|item| {
                (
                    item.run_time_ticks,
                    item.user_data.as_ref().unwrap().played_percentage,
                )
            })
            .collect();
        assert_eq!(
            results,
            [
                (Some(Ticks(200)), Some(40.0)),
                (Some(Ticks(100)), Some(25.0)),
                (Some(Ticks(400)), Some(0.0)),
                (Some(Ticks(200)), Some(25.0)),
                (None, None),
            ]
        );

        let wire: Vec<HistoryEntryWire> = serde_json::from_value(serde_json::json!([
            { "Id": "history-1", "ItemId": "local", "RunTimeTicks": 0, "PlaybackPositionTicks": 40 },
            { "Id": "history-2", "ItemId": "local", "PlaybackPositionTicks": 120 },
            { "Id": "history-3", "ItemId": "server", "RunTimeTicks": 400, "PlaybackPositionTicks": 80, "PlayedPercentage": 7.0 },
            { "Id": "history-4", "ItemId": "unknown", "PlaybackPositionTicks": 30 }
        ]))
        .unwrap();
        let mut history: Vec<_> = wire.into_iter().map(HistoryEntryDto::from).collect();
        session.enrich_history_runtime(&mut history).await;
        let results: Vec<_> = history
            .iter()
            .map(|entry| (entry.run_time_ticks, entry.played_percentage))
            .collect();
        assert_eq!(
            results,
            [
                (Some(Ticks(100)), Some(40.0)),
                (Some(Ticks(100)), Some(100.0)),
                (Some(Ticks(400)), Some(7.0)),
                (None, None),
            ]
        );
        db.close().await;
    }

    #[tokio::test]
    async fn image_file_requests_coalesce_and_persist_only_the_final_path() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let dir = TempDir::new();
        let cache_dir = dir.0.join("separate-cache");
        let db = Db::open_with_dirs(&dir.0, &cache_dir).unwrap();
        let images = ImageProxyService::new(db.clone());
        let calls = AtomicUsize::new(0);
        let fetch = || async {
            calls.fetch_add(1, Ordering::Relaxed);
            tokio::time::sleep(Duration::from_millis(10)).await;
            Ok((vec![0xff, 0xd8, 0xff], "image/jpeg".into()))
        };
        let request = || ImageRequest {
            catalog: "catalog",
            item: "item",
            kind: "Primary",
            index: 0,
            tag: Some("rev1"),
        };
        let (first, second) = tokio::join!(
            images.get_or_fetch_image(request(), fetch()),
            images.get_or_fetch_image(request(), fetch()),
        );
        let first = first.unwrap().into_file().unwrap();
        let second = second.unwrap().into_file().unwrap();
        assert_eq!(first, second);
        assert!(first.0.starts_with(cache_dir.join("image-cache")));
        assert_eq!(fs::read(&first.0).unwrap(), [0xff, 0xd8, 0xff]);
        assert_eq!(first.1, "image/jpeg");
        assert!(first.2);
        let hit = images.get_or_fetch_image(request(), fetch()).await.unwrap();
        assert!(hit.bytes.is_none());
        assert_eq!(hit.into_file().unwrap(), first);
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert_eq!(fs::read_dir(first.0.parent().unwrap()).unwrap().count(), 1);
        db.close().await;
    }

    async fn start_mock_http<F, Fut>(handler: F) -> (u16, tokio::task::JoinHandle<()>)
    where
        F: Fn(http::Request<Incoming>) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = http::Response<Full<bytes::Bytes>>> + Send + 'static,
    {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handler = Arc::new(handler);
        let task = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let h = handler.clone();
                tokio::spawn(async move {
                    let io = TokioIo::new(stream);
                    let svc = service_fn(move |req| {
                        let h = h.clone();
                        async move { Ok::<_, Infallible>(h(req).await) }
                    });
                    let _ = http1::Builder::new().serve_connection(io, svc).await;
                });
            }
        });
        (port, task)
    }

    #[tokio::test]
    async fn probe_server_falls_back_to_root_from_emby_prefix() {
        let (port, server) = start_mock_http(|req| async move {
            let (status, body) = match req.uri().path() {
                "/System/Info/Public" => (200, r#"{"Id":"root-only"}"#),
                _ => (404, ""),
            };
            http::Response::builder()
                .status(status)
                .body(Full::new(bytes::Bytes::from_static(body.as_bytes())))
                .unwrap()
        })
        .await;

        let root = format!("http://127.0.0.1:{port}");
        let client = crate::http_client::builder().no_proxy().build().unwrap();
        let probe = probe_server(&client, &format!("{root}/emby/"), true)
            .await
            .unwrap();
        assert_eq!(probe.resolved_base_url, root);
        assert_eq!(probe.server_id.as_deref(), Some("root-only"));
        server.abort();
    }

    #[tokio::test]
    async fn fifty_concurrent_401_requests_trigger_exactly_one_relogin() {
        let login_calls = Arc::new(AtomicUsize::new(0));
        let login_calls_srv = login_calls.clone();

        let (port, srv) = start_mock_http(move |req| {
            let login_calls = login_calls_srv.clone();
            async move {
                let path = req.uri().path().to_string();
                if path == "/emby/Users/AuthenticateByName" {
                    let count = login_calls.fetch_add(1, Ordering::SeqCst) + 1;
                    // Small delay so all 50 concurrent tasks queue behind the single-flight lock.
                    tokio::time::sleep(Duration::from_millis(60)).await;
                    let body = serde_json::json!({
                        "User": { "Id": "u1", "Name": "alice@example.com" },
                        "AccessToken": format!("fresh-token-{count}"),
                        "ServerId": "srv-1"
                    })
                    .to_string();
                    return http::Response::builder()
                        .status(200)
                        .header("content-type", "application/json")
                        .body(Full::new(bytes::Bytes::from(body)))
                        .unwrap();
                }

                let tok = req
                    .headers()
                    .get("x-emby-token")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if tok != "fresh-token-1" {
                    return http::Response::builder()
                        .status(401)
                        .body(Full::new(bytes::Bytes::new()))
                        .unwrap();
                }

                let body = r#"{"Items":[],"TotalRecordCount":0}"#;
                http::Response::builder()
                    .status(200)
                    .header("content-type", "application/json")
                    .body(Full::new(bytes::Bytes::from_static(body.as_bytes())))
                    .unwrap()
            }
        })
        .await;

        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let test_prefix = format!("RexWindowsTest-401-{}/v1/", uuid::Uuid::new_v4().simple());
        let secrets = SecretStore::new_with_test_prefix(db.clone(), test_prefix);

        let cat_id = uuid::Uuid::new_v4().to_string();
        let pw_ref = secrets
            .put(
                SecretKind::DrivembyPassword,
                &cat_id,
                Zeroizing::new("valid-pass".into()),
                "test",
            )
            .await
            .unwrap();
        let tok_ref = secrets
            .put(
                SecretKind::DrivembyToken,
                &cat_id,
                Zeroizing::new("expired-token".into()),
                "test",
            )
            .await
            .unwrap();

        let base = format!("http://127.0.0.1:{port}/emby");
        let row = CatalogRow {
            id: cat_id.clone(),
            kind: "drivemby".into(),
            name: "Test".into(),
            server_url: base.clone(),
            latest_server_url: base,
            backup_urls: Vec::new(),
            allow_http: true,
            user_name: "alice@example.com".into(),
            user_id: "u1".into(),
            server_id: "srv-1".into(),
            device_id: "dev-1".into(),
            password_ref: Some(pw_ref.clone()),
            token_ref: Some(tok_ref.clone()),
            auth_state: "ok".into(),
            prefer_original_strm: false,
            rev: 1,
            created_at: now_unix_ms(),
            modified_at: now_unix_ms(),
            deleted_at: None,
        };
        db.insert_catalog(row.clone()).await.unwrap();

        let (api_client, _anon_https, anon_http) = build_http_clients().unwrap();
        let session = Arc::new(
            DrivembySession::from_catalog(
                &row,
                api_client,
                anon_http,
                db.clone(),
                secrets.clone(),
                None,
            )
            .await,
        );

        let mut handles = Vec::new();
        for _ in 0..50 {
            let s = session.clone();
            handles.push(tokio::spawn(async move { s.get_views().await }));
        }
        for h in handles {
            let res = h.await.unwrap();
            assert!(res.is_ok(), "Request failed: {res:?}");
        }

        assert_eq!(
            login_calls.load(Ordering::SeqCst),
            1,
            "50 concurrent 401 requests must trigger exactly 1 AuthenticateByName"
        );

        // Cleanup test credentials
        let _ = secrets.delete(&pw_ref).await;
        let _ = secrets.delete(&tok_ref).await;
        srv.abort();
        db.close().await;
    }

    #[tokio::test]
    async fn selected_playback_line_relogs_once_and_retries_on_the_same_line() {
        let logins = Arc::new(AtomicUsize::new(0));
        let playback_requests = Arc::new(AtomicUsize::new(0));
        let server_logins = logins.clone();
        let server_requests = playback_requests.clone();
        let (port, server) = start_mock_http(move |request| {
            let logins = server_logins.clone();
            let requests = server_requests.clone();
            async move {
                let (status, body) = match request.uri().path() {
                    "/emby/Users/AuthenticateByName" => {
                        logins.fetch_add(1, Ordering::SeqCst);
                        (
                            200,
                            r#"{"User":{"Id":"u1"},"AccessToken":"fresh","ServerId":"server"}"#,
                        )
                    }
                    "/backup/emby/Items/item/PlaybackInfo" => {
                        let attempt = requests.fetch_add(1, Ordering::SeqCst);
                        match request
                            .headers()
                            .get("x-emby-token")
                            .and_then(|v| v.to_str().ok())
                        {
                            Some("expired") if attempt == 0 => (401, ""),
                            Some("fresh") if attempt == 1 => (
                                200,
                                r#"{"MediaSources":[],"PlaySessionId":"backup-session"}"#,
                            ),
                            _ => (500, ""),
                        }
                    }
                    _ => (404, ""),
                };
                http::Response::builder()
                    .status(status)
                    .header("content-type", "application/json")
                    .body(Full::new(bytes::Bytes::from_static(body.as_bytes())))
                    .unwrap()
            }
        })
        .await;

        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        let secrets =
            SecretStore::new_with_test_prefix(db.clone(), format!("RexWindowsTest-Line-{id}/v1/"));
        let pw_ref = secrets
            .put(
                SecretKind::DrivembyPassword,
                &id,
                Zeroizing::new("test-password".into()),
                "test",
            )
            .await
            .unwrap();
        let tok_ref = secrets
            .put(
                SecretKind::DrivembyToken,
                &id,
                Zeroizing::new("expired".into()),
                "test",
            )
            .await
            .unwrap();
        let primary = format!("http://127.0.0.1:{port}/emby");
        let backup = format!("http://127.0.0.1:{port}/backup/emby");
        let row = CatalogRow {
            id,
            kind: "drivemby".into(),
            name: "Test".into(),
            server_url: primary.clone(),
            latest_server_url: primary.clone(),
            backup_urls: vec![backup.clone()],
            allow_http: true,
            user_name: "alice@example.com".into(),
            user_id: "u1".into(),
            server_id: "server".into(),
            device_id: "device".into(),
            password_ref: Some(pw_ref.clone()),
            token_ref: Some(tok_ref.clone()),
            auth_state: "ok".into(),
            prefer_original_strm: false,
            rev: 1,
            created_at: now_unix_ms(),
            modified_at: now_unix_ms(),
            deleted_at: None,
        };
        db.insert_catalog(row.clone()).await.unwrap();
        let (api, _, anon) = build_http_clients().unwrap();
        let session =
            DrivembySession::from_catalog(&row, api, anon, db.clone(), secrets.clone(), None).await;

        let (info, used_base) = session
            .get_playback_info_on_line("item", None, Some(1))
            .await
            .unwrap();
        assert_eq!(info.play_session_id.as_deref(), Some("backup-session"));
        assert_eq!(used_base.as_str(), backup);
        assert_eq!(session.active_base_url(), primary);
        assert_eq!(logins.load(Ordering::SeqCst), 1);
        assert_eq!(playback_requests.load(Ordering::SeqCst), 2);

        let _ = secrets.delete(&pw_ref).await;
        let _ = secrets.delete(&tok_ref).await;
        server.abort();
        db.close().await;
    }

    #[tokio::test]
    async fn cross_origin_image_redirect_never_leaks_emby_token() {
        let leaked_token = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let leaked_srv = leaked_token.clone();
        let cdn_requests = Arc::new(AtomicUsize::new(0));
        let hits = cdn_requests.clone();

        // Second origin: CDN server that fails the test if X-Emby-Token or X-Emby-Authorization arrives.
        let (cdn_port, cdn_srv) = start_mock_http(move |req| {
            let leaked = leaked_srv.clone();
            hits.fetch_add(1, Ordering::SeqCst);
            async move {
                if req.headers().contains_key("x-emby-token")
                    || req.headers().contains_key("x-emby-authorization")
                {
                    leaked.store(true, Ordering::SeqCst);
                }
                let (content_type, data): (&str, &[u8]) =
                    if req.uri().path().ends_with("poster.svg") {
                        ("image/svg+xml", b"<svg />")
                    } else {
                        ("image/png", b"\x89PNG\r\n\x1a\n")
                    };
                http::Response::builder()
                    .status(200)
                    .header("content-type", content_type)
                    .body(Full::new(bytes::Bytes::from_static(data)))
                    .unwrap()
            }
        })
        .await;

        // First origin: Emby server returning 302 to CDN origin.
        let (api_port, api_srv) = start_mock_http(move |req| async move {
            assert!(req.headers().contains_key("x-emby-token"));
            match req.uri().path() {
                "/emby/Items/item-1/Images/Primary/0" => {
                    assert_eq!(req.uri().query(), Some("tag=tag1&maxWidth=600&quality=90"));
                }
                "/emby/Items/item-1/Images/Chapter/0" => {
                    assert_eq!(req.uri().query(), Some("tag=ch&maxWidth=480&quality=85"));
                }
                _ => {}
            }
            let filename = if req.uri().path().ends_with("/Chapter/9") {
                "poster.svg"
            } else {
                "poster.png"
            };
            let loc = format!("http://127.0.0.1:{cdn_port}/{filename}");
            http::Response::builder()
                .status(302)
                .header("location", loc)
                .body(Full::new(bytes::Bytes::new()))
                .unwrap()
        })
        .await;

        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let test_prefix = format!("RexWindowsTest-Cdn-{}/v1/", uuid::Uuid::new_v4().simple());
        let secrets = SecretStore::new_with_test_prefix(db.clone(), test_prefix);

        let cat_id = uuid::Uuid::new_v4().to_string();
        let tok_ref = secrets
            .put(
                SecretKind::DrivembyToken,
                &cat_id,
                Zeroizing::new("super-secret-token".into()),
                "test",
            )
            .await
            .unwrap();

        let base = format!("http://127.0.0.1:{api_port}/emby");
        let row = CatalogRow {
            id: cat_id.clone(),
            kind: "drivemby".into(),
            name: "CDN Test".into(),
            server_url: base.clone(),
            latest_server_url: base,
            backup_urls: Vec::new(),
            allow_http: true,
            user_name: "u@test.com".into(),
            user_id: "u1".into(),
            server_id: "srv-1".into(),
            device_id: "dev-1".into(),
            password_ref: None,
            token_ref: Some(tok_ref.clone()),
            auth_state: "ok".into(),
            prefer_original_strm: false,
            rev: 1,
            created_at: now_unix_ms(),
            modified_at: now_unix_ms(),
            deleted_at: None,
        };
        db.insert_catalog(row.clone()).await.unwrap();

        let (api_client, _anon_https, anon_http) = build_http_clients().unwrap();
        let session = DrivembySession::from_catalog(
            &row,
            api_client,
            anon_http,
            db.clone(),
            secrets.clone(),
            None,
        )
        .await;

        let proxy = ImageProxyService::new(db.clone());
        let (catalog, item, image_type, index, tag) = parse_rex_img_uri(&format!(
            "http://rex-img.localhost/{cat_id}/item-1/Primary/0?tag=tag1"
        ))
        .unwrap();
        assert_eq!(catalog, cat_id);
        let (bytes, ct) = proxy
            .get_or_fetch(&session, &item, &image_type, index, tag.as_deref())
            .await
            .unwrap();
        assert_eq!(ct, "image/png");
        assert!(bytes.starts_with(b"\x89PNG"));
        assert!(
            !leaked_token.load(Ordering::SeqCst),
            "X-Emby-Token / X-Emby-Authorization leaked across origins on 302 redirect!"
        );
        assert_eq!(cdn_requests.load(Ordering::SeqCst), 1);
        assert!(session.select_domain_index(0).is_ok());
        assert_eq!(
            session.select_domain_index(1).unwrap_err().code,
            "auth.forbiddenTarget"
        );
        assert_eq!(
            proxy
                .get_or_fetch(&session, &item, "Chapter", 0, Some("ch"))
                .await
                .unwrap()
                .1,
            "image/png"
        );
        assert_eq!(
            proxy
                .get_or_fetch_trickplay(&session, &item, 320, 1, Some("ms"))
                .await
                .unwrap()
                .1,
            "image/png"
        );
        assert_eq!(
            proxy
                .get_or_fetch(&session, &item, "Chapter", 9, Some("bad"))
                .await
                .unwrap_err()
                .code,
            "drivemby.imageBlockedType"
        );
        assert!(!leaked_token.load(Ordering::SeqCst));
        assert_eq!(cdn_requests.load(Ordering::SeqCst), 4);
        cdn_srv.abort();
        api_srv.abort();
        let cached = proxy
            .get_or_fetch(&session, &item, &image_type, index, tag.as_deref())
            .await
            .unwrap();
        assert_eq!(cached, (bytes, ct));
        assert_eq!(
            proxy
                .get_or_fetch_trickplay(&session, &item, 320, 1, Some("ms"))
                .await
                .unwrap()
                .1,
            "image/png"
        );
        assert_eq!(cdn_requests.load(Ordering::SeqCst), 4);

        let _ = secrets.delete(&tok_ref).await;
        db.close().await;
    }

    #[tokio::test]
    async fn sticky_password_invalid_blocks_subsequent_calls_without_retrying() {
        let login_calls = Arc::new(AtomicUsize::new(0));
        let lc_srv = login_calls.clone();

        let (port, srv) = start_mock_http(move |req| {
            let lc = lc_srv.clone();
            async move {
                if req.uri().path() == "/emby/Users/AuthenticateByName" {
                    lc.fetch_add(1, Ordering::SeqCst);
                    return http::Response::builder()
                        .status(401)
                        .body(Full::new(bytes::Bytes::new()))
                        .unwrap();
                }
                http::Response::builder()
                    .status(401)
                    .body(Full::new(bytes::Bytes::new()))
                    .unwrap()
            }
        })
        .await;

        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let test_prefix = format!(
            "RexWindowsTest-Sticky-{}/v1/",
            uuid::Uuid::new_v4().simple()
        );
        let secrets = SecretStore::new_with_test_prefix(db.clone(), test_prefix);

        let cat_id = uuid::Uuid::new_v4().to_string();
        let pw_ref = secrets
            .put(
                SecretKind::DrivembyPassword,
                &cat_id,
                Zeroizing::new("wrong-pass".into()),
                "test",
            )
            .await
            .unwrap();
        let tok_ref = secrets
            .put(
                SecretKind::DrivembyToken,
                &cat_id,
                Zeroizing::new("old-tok".into()),
                "test",
            )
            .await
            .unwrap();

        let base = format!("http://127.0.0.1:{port}/emby");
        let row = CatalogRow {
            id: cat_id.clone(),
            kind: "drivemby".into(),
            name: "Sticky".into(),
            server_url: base.clone(),
            latest_server_url: base,
            backup_urls: Vec::new(),
            allow_http: true,
            user_name: "u@test.com".into(),
            user_id: "u1".into(),
            server_id: "srv-1".into(),
            device_id: "dev-1".into(),
            password_ref: Some(pw_ref.clone()),
            token_ref: Some(tok_ref.clone()),
            auth_state: "ok".into(),
            prefer_original_strm: false,
            rev: 1,
            created_at: now_unix_ms(),
            modified_at: now_unix_ms(),
            deleted_at: None,
        };
        db.insert_catalog(row.clone()).await.unwrap();

        let (api_client, _anon_https, anon_http) = build_http_clients().unwrap();
        let session = DrivembySession::from_catalog(
            &row,
            api_client,
            anon_http,
            db.clone(),
            secrets.clone(),
            None,
        )
        .await;

        let err1 = session.get_views().await.unwrap_err();
        assert_eq!(err1.code, "drivemby.passwordInvalid");
        assert_eq!(session.auth_state(), SessionAuthState::PasswordInvalid);

        // Second call must short-circuit immediately without hitting AuthenticateByName again.
        let err2 = session.get_views().await.unwrap_err();
        assert_eq!(err2.code, "drivemby.passwordInvalid");
        assert_eq!(login_calls.load(Ordering::SeqCst), 1);

        let _ = secrets.delete(&pw_ref).await;
        let _ = secrets.delete(&tok_ref).await;
        srv.abort();
        db.close().await;
    }

    #[tokio::test]
    async fn logout_clears_credentials_and_blocks_silent_relogin() {
        let login_calls = Arc::new(AtomicUsize::new(0));
        let lc_srv = login_calls.clone();

        let (port, srv) = start_mock_http(move |req| {
            let lc = lc_srv.clone();
            async move {
                let path = req.uri().path().to_string();
                if path == "/emby/Users/AuthenticateByName" {
                    lc.fetch_add(1, Ordering::SeqCst);
                    let body = serde_json::json!({
                        "User": { "Id": "u1", "Name": "u@test.com" },
                        "AccessToken": "should-never-relogin",
                        "ServerId": "srv-1"
                    })
                    .to_string();
                    return http::Response::builder()
                        .status(200)
                        .header("content-type", "application/json")
                        .body(Full::new(bytes::Bytes::from(body)))
                        .unwrap();
                }
                http::Response::builder()
                    .status(204)
                    .body(Full::new(bytes::Bytes::new()))
                    .unwrap()
            }
        })
        .await;

        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let test_prefix = format!(
            "RexWindowsTest-Logout-{}/v1/",
            uuid::Uuid::new_v4().simple()
        );
        let secrets = SecretStore::new_with_test_prefix(db.clone(), test_prefix);

        let cat_id = uuid::Uuid::new_v4().to_string();
        let pw_ref = secrets
            .put(
                SecretKind::DrivembyPassword,
                &cat_id,
                Zeroizing::new("valid-pass".into()),
                "test",
            )
            .await
            .unwrap();
        let tok_ref = secrets
            .put(
                SecretKind::DrivembyToken,
                &cat_id,
                Zeroizing::new("active-token".into()),
                "test",
            )
            .await
            .unwrap();

        let base = format!("http://127.0.0.1:{port}/emby");
        let row = CatalogRow {
            id: cat_id.clone(),
            kind: "drivemby".into(),
            name: "LogoutTest".into(),
            server_url: base.clone(),
            latest_server_url: base,
            backup_urls: Vec::new(),
            allow_http: true,
            user_name: "u@test.com".into(),
            user_id: "u1".into(),
            server_id: "srv-1".into(),
            device_id: "dev-1".into(),
            password_ref: Some(pw_ref.clone()),
            token_ref: Some(tok_ref.clone()),
            auth_state: "ok".into(),
            prefer_original_strm: false,
            rev: 1,
            created_at: now_unix_ms(),
            modified_at: now_unix_ms(),
            deleted_at: None,
        };
        db.insert_catalog(row.clone()).await.unwrap();

        let (api_client, _anon_https, anon_http) = build_http_clients().unwrap();
        let session = DrivembySession::from_catalog(
            &row,
            api_client,
            anon_http,
            db.clone(),
            secrets.clone(),
            None,
        )
        .await;

        session.logout().await.unwrap();
        assert_eq!(session.auth_state(), SessionAuthState::LoggedOut);

        let db_row = db.get_catalog(&cat_id).await.unwrap().unwrap();
        assert_eq!(db_row.auth_state, "needs_login");
        assert!(db_row.token_ref.is_none(), "logout must clear DB token_ref");
        assert!(
            db_row.password_ref.is_none(),
            "logout must clear DB password_ref"
        );
        assert!(
            matches!(secrets.get(&tok_ref).await, Err(SecretError::NotFound)),
            "logout must delete stored token secret"
        );
        assert!(
            matches!(secrets.get(&pw_ref).await, Err(SecretError::NotFound)),
            "logout must delete stored password secret"
        );

        let err = session.get_views().await.unwrap_err();
        assert_eq!(err.code, "drivemby.needsLogin");
        assert_eq!(
            login_calls.load(Ordering::SeqCst),
            0,
            "send_authed after logout must NEVER trigger AuthenticateByName"
        );
        assert_eq!(session.auth_state(), SessionAuthState::LoggedOut);

        srv.abort();
        db.close().await;
    }

    #[test]
    fn anon_redirect_policy_blocks_http_downgrade_and_ssrf_hosts() {
        assert!(
            crate::rexscript::net::validate_egress_url("https://cdn.example.com/poster.jpg", true)
                .is_ok()
        );
        assert!(
            crate::rexscript::net::validate_egress_url("http://cdn.example.com/poster.jpg", true)
                .is_err()
        );
        assert!(
            crate::rexscript::net::validate_egress_url("http://cdn.example.com/poster.jpg", false)
                .is_ok()
        );
        for blocked in [
            "https://127.0.0.1/a.jpg",
            "http://127.0.0.1:8080/a.jpg",
            "https://localhost/a.jpg",
            "https://sub.localhost/a.jpg",
            "https://0.0.0.0/a.jpg",
            "https://10.0.0.1/a.jpg",
            "https://192.168.1.1/a.jpg",
            "https://100.100.100.200/latest/meta-data/",
            "https://169.254.169.254/latest/meta-data/",
            "http://169.254.169.254/latest/meta-data/",
            "https://[::1]/a.jpg",
            "https://[::]/a.jpg",
            "https://[fe80::1]/a.jpg",
            "https://[fc00::1]/a.jpg",
            "https://[::ffff:127.0.0.1]/a.jpg",
            "https://[::ffff:169.254.169.254]/a.jpg",
            "https://[::ffff:0.0.0.0]/a.jpg",
            "https://user:pass@cdn.example.com/a.jpg",
            "https://foo.local/a.jpg",
            "https://meta.internal/a.jpg",
            "ftp://cdn.example.com/a.jpg",
        ] {
            assert!(
                crate::rexscript::net::validate_egress_url(blocked, false).is_err(),
                "Expected redirect target to be blocked: {blocked}"
            );
        }
    }

    #[tokio::test]
    async fn anon_client_blocks_second_hop_redirect_to_loopback() {
        let hit_target = Arc::new(AtomicUsize::new(0));
        let hit_srv = hit_target.clone();
        let (target_port, target_srv) = start_mock_http(move |_req| {
            hit_srv.fetch_add(1, Ordering::SeqCst);
            async move {
                http::Response::builder()
                    .status(200)
                    .body(Full::new(bytes::Bytes::from_static(b"secret")))
                    .unwrap()
            }
        })
        .await;

        let (hop_port, hop_srv) = start_mock_http(move |_req| async move {
            let loc = format!("http://127.0.0.1:{target_port}/internal");
            http::Response::builder()
                .status(302)
                .header("location", loc)
                .body(Full::new(bytes::Bytes::new()))
                .unwrap()
        })
        .await;

        let (api_port, api_srv) = start_mock_http(move |_req| async move {
            let loc = format!("http://127.0.0.1:{hop_port}/start");
            http::Response::builder()
                .status(302)
                .header("location", loc)
                .body(Full::new(bytes::Bytes::new()))
                .unwrap()
        })
        .await;

        // 1. Raw anon_client uses Policy::none() and never auto-follows redirects.
        let (api_client, _, anon_http) = build_http_clients().unwrap();
        let raw_resp = anon_http
            .get(format!("http://127.0.0.1:{hop_port}/start"))
            .send()
            .await
            .unwrap();
        assert_eq!(raw_resp.status(), 302);
        assert_eq!(hit_target.load(Ordering::SeqCst), 0);

        // 2. fetch_raster enforces validate_egress_url on hop >= 1 and blocks 2nd-hop loopback.
        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let secrets = SecretStore::new_with_test_prefix(
            db.clone(),
            format!("RexTest-Hop2-{}/v1/", uuid::Uuid::new_v4().simple()),
        );
        let cat_id = uuid::Uuid::new_v4().to_string();
        let tok_ref = secrets
            .put(
                SecretKind::DrivembyToken,
                &cat_id,
                Zeroizing::new("tok".into()),
                "test",
            )
            .await
            .unwrap();
        let base = format!("http://127.0.0.1:{api_port}/emby");
        let row = CatalogRow {
            id: cat_id,
            kind: "drivemby".into(),
            name: "Hop2".into(),
            server_url: base.clone(),
            latest_server_url: base,
            backup_urls: Vec::new(),
            allow_http: true,
            user_name: "u@test.com".into(),
            user_id: "u1".into(),
            server_id: "srv-1".into(),
            device_id: "dev-1".into(),
            password_ref: None,
            token_ref: Some(tok_ref.clone()),
            auth_state: "ok".into(),
            prefer_original_strm: false,
            rev: 1,
            created_at: now_unix_ms(),
            modified_at: now_unix_ms(),
            deleted_at: None,
        };
        db.insert_catalog(row.clone()).await.unwrap();
        let session =
            DrivembySession::from_catalog(&row, api_client, anon_http, db.clone(), secrets.clone(), None)
                .await;
        let err = session
            .fetch_image_bytes("item-1", "Primary", 0, None)
            .await
            .unwrap_err();
        assert_eq!(err.code, "drivemby.imageRedirectBlocked");
        assert_eq!(hit_target.load(Ordering::SeqCst), 0);

        let _ = secrets.delete(&tok_ref).await;
        api_srv.abort();
        hop_srv.abort();
        target_srv.abort();
        db.close().await;
    }

    #[test]
    fn emby_path_segment_validation_rejects_traversal_and_injections() {
        assert!(validate_emby_path_segment("item_id", "abc123-_.").is_ok());
        for bad in [
            "",
            ".",
            "..",
            "../admin",
            "a/b",
            r"a\b",
            "item?foo=bar",
            "item#frag",
            "item\nheader",
            "item%2fother",
            "item%5Cother",
        ] {
            assert!(
                validate_emby_path_segment("item_id", bad).is_err(),
                "Expected invalid Emby path segment to be rejected: {bad:?}"
            );
        }

        assert!(parse_rex_img_uri("rex-img://localhost/cat-1/item-1/Primary/0?tag=t1").is_ok());
        assert!(parse_rex_img_uri("rex-img://localhost/cat-1/item..1/Primary/0").is_err());
        assert!(parse_rex_img_uri("rex-img://localhost/cat-1/item%2f1/Primary/0").is_err());
    }

    #[tokio::test]
    async fn fetch_raster_retries_transient_errors_respects_cancel_and_redacts_urls() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let attempts_srv = attempts.clone();
        let (cdn_port, cdn_srv) = start_mock_http(move |req| {
            let n = attempts_srv.fetch_add(1, Ordering::SeqCst);
            async move {
                match req.uri().path() {
                    "/retry-ok" => match n {
                        0 => http::Response::builder()
                            .status(503)
                            .body(Full::new(bytes::Bytes::new()))
                            .unwrap(),
                        1 => http::Response::builder()
                            .status(429)
                            .header("retry-after", "0")
                            .body(Full::new(bytes::Bytes::new()))
                            .unwrap(),
                        _ => http::Response::builder()
                            .status(200)
                            .header("content-type", "image/png")
                            .body(Full::new(bytes::Bytes::from_static(b"\x89PNG\r\n\x1a\n")))
                            .unwrap(),
                    },
                    "/not-found" => http::Response::builder()
                        .status(404)
                        .body(Full::new(bytes::Bytes::new()))
                        .unwrap(),
                    "/slow" => {
                        tokio::time::sleep(Duration::from_secs(5)).await;
                        http::Response::builder()
                            .status(200)
                            .body(Full::new(bytes::Bytes::from_static(b"\x89PNG\r\n\x1a\n")))
                            .unwrap()
                    }
                    "/rel-ssrf" => http::Response::builder()
                        .status(302)
                        .header("location", "/next-hop")
                        .body(Full::new(bytes::Bytes::new()))
                        .unwrap(),
                    "/next-hop" => http::Response::builder()
                        .status(302)
                        .header("location", "http://169.254.169.254/latest/meta-data/")
                        .body(Full::new(bytes::Bytes::new()))
                        .unwrap(),
                    _ => http::Response::builder()
                        .status(400)
                        .body(Full::new(bytes::Bytes::new()))
                        .unwrap(),
                }
            }
        })
        .await;

        let (api_port, api_srv) = start_mock_http(move |req| async move {
            let target = match req.uri().path() {
                "/emby/Items/ok/Images/Primary/0" => format!("http://127.0.0.1:{cdn_port}/retry-ok"),
                "/emby/Items/nf/Images/Primary/0" => format!("http://127.0.0.1:{cdn_port}/not-found"),
                "/emby/Items/slow/Images/Primary/0" => format!("http://127.0.0.1:{cdn_port}/slow"),
                "/emby/Items/relssrf/Images/Primary/0" => {
                    format!("http://127.0.0.1:{cdn_port}/rel-ssrf")
                }
                _ => "https://cdn.example.invalid/signed?token=SUPER_SECRET_SIG".to_string(),
            };
            http::Response::builder()
                .status(302)
                .header("location", target)
                .body(Full::new(bytes::Bytes::new()))
                .unwrap()
        })
        .await;

        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let secrets = SecretStore::new_with_test_prefix(
            db.clone(),
            format!("RexTest-Raster-{}/v1/", uuid::Uuid::new_v4().simple()),
        );
        let cat_id = uuid::Uuid::new_v4().to_string();
        let tok_ref = secrets
            .put(
                SecretKind::DrivembyToken,
                &cat_id,
                Zeroizing::new("tok".into()),
                "test",
            )
            .await
            .unwrap();
        let base = format!("http://127.0.0.1:{api_port}/emby");
        let row = CatalogRow {
            id: cat_id,
            kind: "drivemby".into(),
            name: "Raster".into(),
            server_url: base.clone(),
            latest_server_url: base,
            backup_urls: Vec::new(),
            allow_http: true,
            user_name: "u@test.com".into(),
            user_id: "u1".into(),
            server_id: "srv-1".into(),
            device_id: "dev-1".into(),
            password_ref: None,
            token_ref: Some(tok_ref.clone()),
            auth_state: "ok".into(),
            prefer_original_strm: false,
            rev: 1,
            created_at: now_unix_ms(),
            modified_at: now_unix_ms(),
            deleted_at: None,
        };
        db.insert_catalog(row.clone()).await.unwrap();
        let (api_client, _, anon_http) = build_http_clients().unwrap();
        let session =
            DrivembySession::from_catalog(&row, api_client, anon_http, db.clone(), secrets.clone(), None)
                .await;

        // 1. 503 -> 429 -> 200 succeeds after 3 attempts.
        let (bytes, ct) = session
            .fetch_image_bytes("ok", "Primary", 0, None)
            .await
            .unwrap();
        assert_eq!(ct, "image/png");
        assert!(bytes.starts_with(b"\x89PNG"));
        assert_eq!(attempts.load(Ordering::SeqCst), 3);

        // 2. 404 is NEVER retried (exactly 1 attempt).
        attempts.store(0, Ordering::SeqCst);
        let err_404 = session
            .fetch_image_bytes("nf", "Primary", 0, None)
            .await
            .unwrap_err();
        assert_eq!(err_404.code, "drivemby.imageHttpError");
        assert_eq!(attempts.load(Ordering::SeqCst), 1);

        // 3. Relative redirect + SSRF on hop 2 is blocked without retrying.
        attempts.store(0, Ordering::SeqCst);
        let err_ssrf = session
            .fetch_image_bytes("relssrf", "Primary", 0, None)
            .await
            .unwrap_err();
        assert_eq!(err_ssrf.code, "drivemby.imageRedirectBlocked");
        assert_eq!(attempts.load(Ordering::SeqCst), 1); // /rel-ssrf -> /next-hop blocked on hop 1

        // 4. Network error message is sanitized (never contains signed query token).
        let err_net = session
            .fetch_image_bytes("leak", "Primary", 0, None)
            .await
            .unwrap_err();
        assert!(!err_net.message.contains("SUPER_SECRET_SIG"));
        assert!(!err_net.message.contains("cdn.example.invalid"));

        // 5. Cancellation aborts immediately and releases ImageProxyService permit.
        let proxy = ImageProxyService::new(db.clone());
        let cancel = tokio_util::sync::CancellationToken::new();
        let cancel_trigger = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            cancel_trigger.cancel();
        });
        let started = Instant::now();
        let cancel_err = crate::request::scope(cancel, proxy.get_or_fetch(&session, "slow", "Primary", 0, None))
            .await
            .unwrap_err();
        assert_eq!(cancel_err.code, "drivemby.imageCancelled");
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(proxy.fetch_permits.available_permits(), 8);

        let _ = secrets.delete(&tok_ref).await;
        api_srv.abort();
        cdn_srv.abort();
        db.close().await;
    }
}
