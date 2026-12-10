use std::cmp::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use reqwest::header::{HeaderValue, ACCEPT, LOCATION};
use reqwest::{Client, RequestBuilder, Response, StatusCode};
use rex_core::redact::sanitize_log_message;
use rex_core::rexscript::net::{same_origin, validate_egress_url, ValidatedDnsResolver};
use rex_core::storage::db::Db;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{Emitter, Manager, State, WebviewWindow};
use tauri_plugin_updater::UpdaterExt;
use tokio::sync::Mutex;
use url::Url;

use crate::error::{require_window_label, AppError, AppResult};

const UPDATE_PORTAL: &str = "https://updates.neo7.cn/";
const UPDATE_TOKEN_HEADER: &str = "x-update-token";
const CHANNEL_SETTING: &str = "updates.channel";
const PROGRESS_EVENT: &str = "app-updater://progress";
const MAX_MANIFEST_BYTES: usize = 1024 * 1024;
const MAX_INSTALLER_BYTES: usize = 512 * 1024 * 1024;
const MAX_REDIRECTS: usize = 5;

pub struct AppUpdaterState {
    pending: Mutex<Option<PendingUpdate>>,
}

impl AppUpdaterState {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(None),
        }
    }
}

struct PendingUpdate {
    channel: String,
    version: Version,
    signature: String,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum AppUpdateCheckResult {
    UpToDate {
        no_release_in_channel: bool,
    },
    UpdateAvailable {
        latest_version: String,
        notes: Option<String>,
        critical: bool,
    },
    ServerUnsupported {
        latest_version: Option<String>,
        notes: Option<String>,
        critical: bool,
        portal_url: &'static str,
        message: &'static str,
    },
    Unconfigured,
}

enum ReleaseCheck {
    Signed {
        version: Version,
        signature: String,
        notes: Option<String>,
        critical: bool,
        manifest: Value,
    },
    Other(AppUpdateCheckResult),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ReleaseResponse {
    Signed {
        version: String,
        url: Url,
        signature: String,
        notes: Option<String>,
        #[serde(default)]
        critical: bool,
    },
    Manual {
        update_available: bool,
        update_url_exe: Option<String>,
        changelog: Option<String>,
        #[serde(default)]
        critical: bool,
    },
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum ProgressPhase {
    Downloading,
    Verifying,
    Installing,
    Error,
}

#[derive(Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadProgress {
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
}

impl DownloadProgress {
    fn emit(self, window: &WebviewWindow, phase: ProgressPhase, message: Option<&str>) {
        #[derive(Clone, Serialize)]
        #[serde(rename_all = "camelCase")]
        struct ProgressEvent<'a> {
            phase: ProgressPhase,
            #[serde(flatten)]
            progress: DownloadProgress,
            #[serde(skip_serializing_if = "Option::is_none")]
            message: Option<&'a str>,
        }

        let _ = window.emit_to(
            window.label(),
            PROGRESS_EVENT,
            ProgressEvent {
                phase,
                progress: self,
                message,
            },
        );
    }
}

fn update_token() -> Option<&'static str> {
    option_env!("TEAM_UPDATE_TOKEN")
        .map(str::trim)
        .filter(|token| !token.is_empty())
}

fn update_owner() -> &'static str {
    option_env!("REX_UPDATE_OWNER")
        .map(str::trim)
        .filter(|owner| !owner.is_empty())
        .unwrap_or("admin")
}

fn validate_channel(channel: &str) -> AppResult<()> {
    rex_core::storage::validate_setting_value(CHANNEL_SETTING, &Value::from(channel))?;
    Ok(())
}

fn server_arch(arch: &str) -> AppResult<&'static str> {
    match arch {
        "x86_64" => Ok("amd64"),
        "aarch64" => Ok("arm64"),
        _ => Err(AppError::invalid_arg(
            "App updates are unavailable for this architecture.",
        )),
    }
}

fn portal_url() -> Url {
    Url::parse(UPDATE_PORTAL).expect("valid Rex update portal")
}

fn check_url(current: &Version, channel: &str, arch: &str, owner: &str) -> Url {
    let mut url = portal_url();
    url.set_path("/checkVersion");
    url.query_pairs_mut()
        .append_pair("app_name", "Rex")
        .append_pair("version", &current.to_string())
        .append_pair("channel", channel)
        .append_pair("platform", "windows")
        .append_pair("arch", arch)
        .append_pair("updater", "tauri")
        .append_pair("owner", owner);
    url
}

fn updater_client() -> AppResult<Client> {
    Client::builder()
        .https_only(true)
        .http1_only() // HTTP/2 frame diagnostics can include signed request paths.
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy() // The validated resolver must handle every destination.
        .dns_resolver(Arc::new(ValidatedDnsResolver))
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| AppError::internal("Could not initialize the updater connection."))
}

fn update_request(
    client: &Client,
    url: Url,
    token: &str,
    allow_token: bool,
) -> AppResult<RequestBuilder> {
    validate_download_url(&url)?;
    let send_token = allow_token && same_origin(&url, &portal_url());
    let request = client.get(url);
    if send_token {
        let mut header = HeaderValue::from_str(token)
            .map_err(|_| AppError::internal("This build has an invalid update token."))?;
        header.set_sensitive(true);
        Ok(request.header(UPDATE_TOKEN_HEADER, header))
    } else {
        Ok(request)
    }
}

fn validate_download_url(url: &Url) -> AppResult<()> {
    validate_egress_url(url.as_str(), true).map(|_| ()).map_err(|_| {
        AppError::non_retryable(
            "update.invalidUrl",
            "The update server provided an unsafe download address.",
        )
    })
}

fn redirect_url(current: &Url, location: Option<&HeaderValue>) -> AppResult<Url> {
    let next = location
        .and_then(|value| value.to_str().ok())
        .and_then(|value| current.join(value).ok())
        .ok_or_else(|| {
            AppError::non_retryable("update.invalidUrl", "The updater redirect is invalid.")
        })?;
    validate_download_url(&next)?;
    Ok(next)
}

fn redact_update_text(text: &str, token: &str) -> String {
    if token.is_empty() {
        sanitize_log_message(text)
    } else {
        sanitize_log_message(&text.replace(token, "[REDACTED]"))
    }
}

fn manual_version(raw: &str) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    let filename = url.path_segments()?.next_back()?;
    let version = filename.strip_prefix("Rex-")?.strip_suffix(".exe")?;
    Version::parse(version)
        .ok()
        .map(|version| version.to_string())
}

fn up_to_date(no_release_in_channel: bool) -> ReleaseCheck {
    ReleaseCheck::Other(AppUpdateCheckResult::UpToDate {
        no_release_in_channel,
    })
}

fn invalid_manifest() -> AppError {
    AppError::retryable(
        "update.invalidManifest",
        "The update server returned invalid release data.",
    )
}

fn http_error(status: StatusCode) -> AppError {
    AppError::retryable(
        "update.httpError",
        format!("The update server returned HTTP {}.", status.as_u16()),
    )
}

fn parse_release(
    status: StatusCode,
    body: &[u8],
    current: &Version,
    token: &str,
) -> AppResult<ReleaseCheck> {
    match status {
        StatusCode::NO_CONTENT => return Ok(up_to_date(false)),
        StatusCode::BAD_REQUEST => {
            let error: Value = serde_json::from_slice(body).unwrap_or_default();
            return if error["error"].as_str().is_some_and(|message| {
                message
                    .to_ascii_lowercase()
                    .contains("no matching documents found")
            }) {
                Ok(up_to_date(true))
            } else {
                Err(http_error(status))
            };
        }
        StatusCode::OK => {}
        _ => return Err(http_error(status)),
    }

    let raw_manifest: Value = serde_json::from_slice(body).map_err(|_| invalid_manifest())?;
    let release = serde_json::from_value(raw_manifest).map_err(|_| invalid_manifest())?;
    match release {
        ReleaseResponse::Signed {
            version,
            url,
            signature,
            notes,
            critical,
        } => {
            let version = Version::parse(version.strip_prefix('v').unwrap_or(&version))
                .map_err(|_| invalid_manifest())?;
            if version.cmp_precedence(current) != Ordering::Greater {
                return Ok(up_to_date(false));
            }
            validate_download_url(&url)?;
            let signature = signature.trim().to_owned();
            if signature.is_empty() {
                return Err(invalid_manifest());
            }
            // Normalize strictly to the pinned fields so extra keys (`platforms`, invalid `pub_date`)
            // cannot override `pending.signature` or fail late inside `Updater::restore_update`.
            let manifest = json!({
                "version": version.to_string(),
                "url": url.as_str(),
                "signature": signature,
            });
            Ok(ReleaseCheck::Signed {
                version,
                signature,
                notes: notes.map(|notes| redact_update_text(&notes, token)),
                critical,
                manifest,
            })
        }
        ReleaseResponse::Manual {
            update_available: true,
            update_url_exe,
            changelog,
            critical,
        } => Ok(ReleaseCheck::Other(AppUpdateCheckResult::ServerUnsupported {
            latest_version: update_url_exe.as_deref().and_then(manual_version),
            notes: changelog.map(|notes| redact_update_text(&notes, token)),
            critical,
            portal_url: UPDATE_PORTAL,
            message: "In-app installation requires the Windows Tauri updater and a signed installer. Download the update from the portal.",
        })),
        ReleaseResponse::Manual { .. } => Ok(up_to_date(false)),
    }
}

async fn read_body(
    mut response: Response,
    limit: usize,
    mut on_bytes: impl FnMut(u64),
) -> AppResult<Vec<u8>> {
    let too_large = || {
        AppError::non_retryable(
            "update.responseTooLarge",
            "The update server response is too large.",
        )
    };
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| {
        AppError::retryable(
            "update.connection",
            "The updater could not read the server response.",
        )
    })? {
        if chunk.len() > limit - bytes.len() {
            return Err(too_large());
        }
        bytes.extend_from_slice(&chunk);
        on_bytes(bytes.len() as u64);
    }
    Ok(bytes)
}

async fn fetch_release(
    client: &Client,
    current: &Version,
    channel: &str,
    token: &str,
) -> AppResult<ReleaseCheck> {
    let arch = server_arch(std::env::consts::ARCH)?;
    let url = check_url(current, channel, arch, update_owner());
    let response = update_request(client, url, token, true)?
        .header(ACCEPT, "application/json")
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|_| {
            AppError::retryable("update.connection", "Could not contact the update server.")
        })?;
    let status = response.status();
    let body = match status {
        StatusCode::OK | StatusCode::BAD_REQUEST => {
            read_body(response, MAX_MANIFEST_BYTES, |_| {}).await?
        }
        _ => Vec::new(),
    };
    parse_release(status, &body, current, token)
}

async fn get_installer(client: &Client, mut url: Url, token: &str) -> AppResult<Response> {
    let origin = portal_url();
    let mut allow_token = same_origin(&url, &origin);
    for _ in 0..=MAX_REDIRECTS {
        let response = update_request(client, url.clone(), token, allow_token)?
            .send()
            .await
            .map_err(|_| {
                AppError::retryable("update.connection", "Could not download the update.")
            })?;
        match response.status() {
            StatusCode::OK => return Ok(response),
            StatusCode::MOVED_PERMANENTLY
            | StatusCode::FOUND
            | StatusCode::SEE_OTHER
            | StatusCode::TEMPORARY_REDIRECT
            | StatusCode::PERMANENT_REDIRECT => {
                url = redirect_url(&url, response.headers().get(LOCATION))?;
                // Monotonic: once redirected off-origin, never re-attach X-Update-Token.
                allow_token = allow_token && same_origin(&url, &origin);
            }
            status => return Err(http_error(status)),
        }
    }
    Err(AppError::retryable(
        "update.redirectLimit",
        "The installer download redirected too many times.",
    ))
}

#[tauri::command]
pub async fn app_check_update(
    window: WebviewWindow,
    db: State<'_, Db>,
    state: State<'_, AppUpdaterState>,
    channel: Option<String>,
) -> AppResult<AppUpdateCheckResult> {
    require_window_label(&window, &["settings"], "app_check_update")?;
    let mut pending = state.pending.try_lock().map_err(|_| update_busy())?;
    *pending = None;
    let channel = match channel {
        Some(channel) => channel,
        None => {
            let setting =
                rex_core::storage::get_setting_for_window(&db, window.label(), CHANNEL_SETTING)
                    .await?;
            setting
                .value
                .as_str()
                .unwrap_or(rex_core::default_update_channel())
                .to_owned()
        }
    };
    validate_channel(&channel)?;
    let Some(token) = update_token() else {
        return Ok(AppUpdateCheckResult::Unconfigured);
    };
    if !cfg!(windows) {
        return Err(AppError::invalid_arg("This updater requires Windows."));
    }
    let current = &window.package_info().version;
    match fetch_release(&updater_client()?, current, &channel, token).await? {
        ReleaseCheck::Signed {
            version,
            signature,
            notes,
            critical,
            ..
        } => {
            let latest_version = version.to_string();
            *pending = Some(PendingUpdate {
                channel,
                version,
                signature,
            });
            Ok(AppUpdateCheckResult::UpdateAvailable {
                latest_version,
                notes,
                critical,
            })
        }
        ReleaseCheck::Other(result) => Ok(result),
    }
}

fn update_busy() -> AppError {
    AppError::retryable("update.busy", "An update operation is already in progress.")
}

fn check_again() -> AppError {
    AppError::retryable(
        "update.checkAgain",
        "Check for updates again to confirm the release.",
    )
}

async fn install_update(
    window: &WebviewWindow,
    pending: PendingUpdate,
    progress: &mut DownloadProgress,
) -> AppResult<()> {
    let token = update_token().ok_or_else(check_again)?;
    let client = updater_client()?;
    let current = &window.package_info().version;

    // Renew the short-lived download URL while keeping the version and signature the user saw.
    let ReleaseCheck::Signed {
        version,
        signature,
        manifest,
        ..
    } = fetch_release(&client, current, &pending.channel, token).await?
    else {
        return Err(check_again());
    };
    if version != pending.version || signature != pending.signature {
        return Err(check_again());
    }
    let update = window
        .updater()
        .map_err(|_| AppError::internal("Could not initialize the installer."))?
        .restore_update(manifest)
        .map_err(|_| invalid_manifest())?
        .ok_or_else(check_again)?;

    let response = get_installer(&client, update.download_url.clone(), token).await?;
    progress.total_bytes = response.content_length().filter(|&length| length > 0);
    progress.emit(window, ProgressPhase::Downloading, None);
    let mut last_event = Instant::now();
    let bytes = read_body(response, MAX_INSTALLER_BYTES, |downloaded_bytes| {
        progress.downloaded_bytes = downloaded_bytes;
        if last_event.elapsed() >= Duration::from_millis(100) {
            progress.emit(window, ProgressPhase::Downloading, None);
            last_event = Instant::now();
        }
    })
    .await?;

    progress.emit(window, ProgressPhase::Verifying, None);
    let finished = *progress;
    let window = window.clone();
    tokio::task::spawn_blocking(move || {
        update.verify(&bytes).map_err(|_| {
            AppError::non_retryable(
                "update.invalidSignature",
                "The installer signature could not be verified.",
            )
        })?;
        finished.emit(&window, ProgressPhase::Installing, None);
        update.install(&bytes).map_err(|_| {
            AppError::retryable(
                "update.installFailed",
                "Could not launch the verified installer.",
            )
        })
    })
    .await
    .map_err(|_| AppError::internal("The installer task could not finish."))?
}

#[tauri::command]
pub async fn app_install_update(
    window: WebviewWindow,
    state: State<'_, AppUpdaterState>,
) -> AppResult<()> {
    require_window_label(&window, &["settings"], "app_install_update")?;
    let mut pending = state.pending.try_lock().map_err(|_| update_busy())?;
    let update = pending.take().ok_or_else(check_again)?;
    let mut progress = DownloadProgress::default();
    progress.emit(&window, ProgressPhase::Downloading, None);
    let result = install_update(&window, update, &mut progress).await;
    if let Err(error) = &result {
        progress.emit(&window, ProgressPhase::Error, Some(&error.message));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;

    fn installed() -> Version {
        Version::new(1, 2, 3)
    }

    fn unsigned_response(status: StatusCode, body: &[u8]) -> AppUpdateCheckResult {
        match parse_release(status, body, &installed(), "").unwrap() {
            ReleaseCheck::Other(result) => result,
            ReleaseCheck::Signed { .. } => panic!("unexpected installable release"),
        }
    }

    fn signed_manifest(version: &str) -> Value {
        json!({
            "version": version,
            "url": "https://updates.neo7.cn/artifacts/Rex-1.3.0.exe?exp=1&sig=example",
            "signature": "example-signature",
            "notes": "Release notes",
            "critical": true,
            "pub_date": "2026-12-07T08:00:00Z"
        })
    }

    #[test]
    fn check_url_uses_faynosync_names_and_encodes_query_values() {
        for (channel, arch, expected_arch, owner) in [
            ("beta", "x86_64", "amd64", "admin"),
            ("stable", "aarch64", "arm64", "release team + ops"),
        ] {
            validate_channel(channel).unwrap();
            let url = check_url(&installed(), channel, server_arch(arch).unwrap(), owner);
            assert!(same_origin(&url, &portal_url()));
            assert_eq!(url.path(), "/checkVersion");
            let query: BTreeMap<_, _> = url.query_pairs().into_owned().collect();
            for (key, value) in [
                ("app_name", "Rex"),
                ("version", "1.2.3"),
                ("channel", channel),
                ("platform", "windows"),
                ("arch", expected_arch),
                ("updater", "tauri"),
                ("owner", owner),
            ] {
                assert_eq!(query[key], value);
            }
        }
        assert!(validate_channel("dev").is_err());
        assert!(server_arch("x86").is_err());
    }

    #[test]
    fn no_content_and_empty_channels_are_up_to_date() {
        assert_eq!(
            unsigned_response(StatusCode::NO_CONTENT, b""),
            AppUpdateCheckResult::UpToDate {
                no_release_in_channel: false
            }
        );
        assert_eq!(
            unsigned_response(
                StatusCode::BAD_REQUEST,
                br#"{"error":"no matching documents found for app_name: Rex"}"#,
            ),
            AppUpdateCheckResult::UpToDate {
                no_release_in_channel: true
            }
        );
    }

    #[test]
    fn signed_release_carries_only_safe_metadata_into_check_result() {
        let mut raw = signed_manifest("v1.3.0");
        raw["platforms"] = json!({
            "windows-x86_64": {
                "url": "https://evil.example/override.exe",
                "signature": "override-signature"
            }
        });
        raw["pub_date"] = json!("not-rfc3339");
        let ReleaseCheck::Signed {
            version,
            signature,
            notes,
            critical,
            manifest,
        } = parse_release(StatusCode::OK, raw.to_string().as_bytes(), &installed(), "").unwrap()
        else {
            panic!("expected an installable release");
        };
        assert_eq!(version, Version::new(1, 3, 0));
        assert_eq!(signature, "example-signature");
        assert_eq!(
            manifest,
            json!({
                "version": "1.3.0",
                "url": "https://updates.neo7.cn/artifacts/Rex-1.3.0.exe?exp=1&sig=example",
                "signature": "example-signature"
            })
        );
        let public = serde_json::to_value(AppUpdateCheckResult::UpdateAvailable {
            latest_version: version.to_string(),
            notes,
            critical,
        })
        .unwrap();
        assert_eq!(
            public,
            json!({
                "status": "update_available",
                "latestVersion": "1.3.0",
                "notes": "Release notes",
                "critical": true
            })
        );
    }

    #[test]
    fn equal_older_and_lower_precedence_versions_are_up_to_date() {
        for version in ["1.2.3", "1.2.2", "1.2.3-beta.1", "1.2.3+rebuild"] {
            assert_eq!(
                unsigned_response(
                    StatusCode::OK,
                    signed_manifest(version).to_string().as_bytes()
                ),
                AppUpdateCheckResult::UpToDate {
                    no_release_in_channel: false
                },
            );
        }
        let invalid = parse_release(
            StatusCode::OK,
            signed_manifest("1.3").to_string().as_bytes(),
            &installed(),
            "",
        );
        assert!(matches!(invalid, Err(error) if error.code == "update.invalidManifest"));
    }

    #[test]
    fn manual_release_is_unsupported_and_exposes_only_the_portal() {
        let result = unsigned_response(
            StatusCode::OK,
            br#"{
                "update_available": true,
                "update_url_exe": "https://updates.neo7.cn/artifacts/Rex-1.3.0-beta.2.exe?sig=example",
                "changelog": "Manual release",
                "critical": true
            }"#,
        );
        let result = serde_json::to_value(result).unwrap();
        assert_eq!(result["status"], "server_unsupported");
        assert_eq!(result["latestVersion"], "1.3.0-beta.2");
        assert_eq!(result["notes"], "Manual release");
        assert_eq!(result["critical"], true);
        assert_eq!(result["portalUrl"], UPDATE_PORTAL);
        assert!(result["message"].as_str().unwrap().contains("Tauri"));
        assert!(!result.to_string().contains("sig="));
        assert_eq!(
            unsigned_response(StatusCode::OK, br#"{"update_available": false}"#),
            AppUpdateCheckResult::UpToDate {
                no_release_in_channel: false
            }
        );
    }

    #[test]
    fn redirect_requests_preserve_the_token_only_for_the_update_origin() {
        let client = updater_client().unwrap();
        let initial = portal_url().join("/file?sig=example").unwrap();
        for (location, expects_token) in [
            ("/another?sig=example", true),
            ("https://updates.neo7.cn:443/file", true),
            ("https://updates.neo7.cn:8443/file", false),
            ("https://updates.neo7.cn.example/file", false),
            (
                "https://bucket.oss-cn-example.aliyuncs.com/file?Signature=example",
                false,
            ),
        ] {
            let destination =
                redirect_url(&initial, Some(&HeaderValue::from_static(location))).unwrap();
            let request = update_request(&client, destination.clone(), "synthetic-test-value", true)
                .unwrap()
                .build()
                .unwrap();
            let header = request.headers().get(UPDATE_TOKEN_HEADER);
            assert_eq!(header.is_some(), expects_token, "{location}");
            if let Some(value) = header {
                assert!(value.is_sensitive());
            }
            assert!(!request
                .headers()
                .contains_key(reqwest::header::AUTHORIZATION));
            assert!(!request.headers().contains_key(reqwest::header::REFERER));

            // Once redirected off-origin (allow_token = false), even bouncing back must not attach token.
            let bounced = update_request(&client, destination, "synthetic-test-value", false)
                .unwrap()
                .build()
                .unwrap();
            assert!(bounced.headers().get(UPDATE_TOKEN_HEADER).is_none());
        }
    }

    #[test]
    fn redirects_reject_http_userinfo_and_private_ip_addresses() {
        let initial = portal_url();
        for location in [
            "http://updates.neo7.cn/file",
            "https://user:password@updates.neo7.cn/file",
            "https://127.0.0.1/file",
            "https://192.168.0.1/file",
            "https://[::1]/file",
            "https://localhost/file",
            "https://foo.localhost/file",
            "https://nas.local/file",
            "https://metadata.internal/file",
        ] {
            let result = redirect_url(&initial, Some(&HeaderValue::from_static(location)));
            assert!(matches!(result, Err(error) if error.code == "update.invalidUrl"));
        }
    }

    #[test]
    fn sensitive_query_values_and_echoed_credentials_are_redacted() {
        let raw = concat!(
            "Download failed https://updates.neo7.cn/file?",
            "sig=example-a&Signature=example-b&token=example-c&",
            "X-Amz-Signature=example-d&OSSAccessKeyId=example-e. ",
            "Echoed credential: example-f"
        );
        let redacted = redact_update_text(raw, "example-f");
        assert!(!redacted.contains("example-"));
        assert_eq!(redacted.matches("[REDACTED]").count(), 6);

        let error_body = json!({ "error": raw }).to_string();
        let parsed = parse_release(
            StatusCode::BAD_REQUEST,
            error_body.as_bytes(),
            &installed(),
            "example-f",
        );
        assert!(
            matches!(parsed, Err(error) if error.message == "The update server returned HTTP 400.")
        );
    }
}
