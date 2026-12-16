//! Controlled HTTP egress, DNS-pinned SSRF guard, per-install CookieJar, in-flight GET
//! coalescing, bounded decompression / GB18030 decoding, and TMDB bridge (B4).
//!
//! Security & compatibility guardrails:
//! - Only absolute `http://` and `https://` URLs with NO userinfo are allowed.
//! - Rejects loopback, private, link-local, CGNAT, multicast, broadcast, unspecified,
//!   reserved, documentation, benchmark, ULA, and IPv4-mapped/compatible IPv6 addresses.
//! - Enforces IP validation inside a custom `reqwest::dns::Resolve` implementation so TLS/SNI
//!   validates the original hostname while TCP connects ONLY to validated public IPs.
//! - Uses an isolated `reqwest::Client` with `.no_proxy()`, `.redirect(Policy::none())`,
//!   and disabled automatic content decompression.
//! - Strips host-internal auth/proxy headers (`X-Emby-Token`, `X-Emby-Authorization`, etc.)
//!   so plugin scripts can never leak or forge Drivemby credentials.
//! - Supports `#[cfg(test)]` injectable `RawHttpTransport` for 100% offline deterministic testing.

use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::future::Future;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use cookie_store::CookieStore;
use flate2::read::{DeflateDecoder, GzDecoder, ZlibDecoder};
use psl::Psl;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use sha2::{Digest, Sha256};
use tokio::sync::{broadcast, Mutex as AsyncMutex};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use url::Url;
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};

pub const DEFAULT_TIMEOUT_SECS: f64 = 20.0;
pub const MIN_TIMEOUT_SECS: f64 = 3.0;
pub const MAX_TIMEOUT_SECS: f64 = 40.0;
pub const MAX_REDIRECT_HOPS: usize = 5;
pub const MAX_RAW_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_DECOMPRESSED_RESPONSE_BYTES: usize = 32 * 1024 * 1024;
pub const DEFAULT_TMDB_BASE_URL: &str = "https://api.themoviedb.org/3";

/// Headers that plugins are NEVER allowed to set (host auth & proxy-routing headers).
const FORBIDDEN_PLUGIN_REQUEST_HEADERS: &[&str] = &[
    "host",
    "content-length",
    "transfer-encoding",
    "connection",
    "proxy-authorization",
    "proxy-connection",
    "x-emby-token",
    "x-emby-authorization",
    "x-mediabrowser-token",
    "x-forwarded-for",
    "x-forwarded-host",
    "x-forwarded-proto",
    "forwarded",
];

/// Strict allowlist of safe, non-credential headers permitted to cross origins on redirect
/// or HLS child resource fetches (H3). All other headers (including custom auth/session headers)
/// are stripped when crossing origins.
pub(super) const CROSS_ORIGIN_SAFE_HEADERS: &[&str] = &[
    "accept",
    "accept-encoding",
    "accept-language",
    "range",
    "user-agent",
    "referer",
    "origin",
    "if-range",
    "if-modified-since",
    "if-none-match",
    "content-type",
];

/// Returns true if a header is safe to forward across origins (strict allowlist, H3).
pub(super) fn is_cross_origin_safe_header(name: &str) -> bool {
    CROSS_ORIGIN_SAFE_HEADERS
        .iter()
        .any(|header| name.eq_ignore_ascii_case(header))
}

/// Returns true if a header may carry credentials (anything NOT in the safe cross-origin allowlist,
/// excluding `content-type`, or explicitly named credential headers).
pub(super) fn is_credential_header(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "authorization"
            | "cookie"
            | "proxy-authorization"
            | "x-api-key"
            | "api-key"
            | "x-auth-token"
            | "x-emby-token"
            | "x-emby-authorization"
            | "x-mediabrowser-token"
    ) || !is_cross_origin_safe_header(name)
}

/// Heuristic detector for URLs carrying signed query tokens or credential parameters (H2).
pub fn has_signed_or_credential_url(raw: &str) -> bool {
    let Ok(u) = Url::parse(raw.trim()) else {
        return false;
    };
    if !u.username().is_empty() || u.password().is_some() {
        return true;
    }
    for (k, _) in u.query_pairs() {
        let lower = k.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "token"
                | "access_token"
                | "auth"
                | "api_key"
                | "apikey"
                | "sig"
                | "signature"
                | "sign"
                | "expires"
                | "expire"
                | "exp"
                | "key"
                | "x-amz-signature"
                | "x-amz-credential"
                | "x-amz-security-token"
                | "ossaccesskeyid"
                | "policy"
                | "hdnts"
                | "st"
                | "e"
        ) || lower.contains("token")
            || lower.contains("secret")
            || lower.contains("signature")
            || lower.contains("auth")
        {
            return true;
        }
    }
    false
}

fn validate_plugin_redirect(
    current_url: &Url,
    location: &str,
    has_credentials: bool,
    require_https: bool,
) -> AppResult<Url> {
    let joined = current_url.join(location).map_err(|_| {
        AppError::non_retryable("rexscript.http.blockedTarget", "Invalid redirect URL")
    })?;
    let next_url = validate_egress_url(joined.as_str(), require_https)?;
    if current_url.scheme() == "https" && next_url.scheme() == "http" && has_credentials {
        return Err(credentialed_downgrade_error());
    }
    Ok(next_url)
}

fn credentialed_downgrade_error() -> AppError {
    AppError::non_retryable(
        "rexscript.http.blockedTarget",
        "Refused HTTPS-to-HTTP redirect downgrade on credentialed request",
    )
}

// ============================================================================
// Egress / SSRF Policy & DNS-Pinning Resolver
// ============================================================================

/// Returns `true` iff `ip` is a globally routable public unicast IP address.
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_ipv4(v4),
        IpAddr::V6(v6) => is_public_ipv6(v6),
    }
}

/// Enumerate ALL local network interface unicast IPv4 & IPv6 addresses on this machine (H3).
/// On Windows, calls Win32 `GetAdaptersAddresses` and FAILS CLOSED (`None`) if enumeration fails,
/// never silently falling back to partial UDP/hostname guesses that could miss secondary NICs.
fn local_interface_ips() -> Option<Vec<IpAddr>> {
    #[cfg(windows)]
    {
        if_addrs::get_if_addrs()
            .ok()
            .map(|interfaces| interfaces.into_iter().map(|i| i.ip()).collect())
    }
    #[cfg(target_os = "android")]
    {
        let mut head = std::ptr::null_mut();
        // Bionic supplies a linked list of all interface addresses, including VPNs.
        if unsafe { libc::getifaddrs(&mut head) } != 0 {
            return None;
        }
        struct Interfaces(*mut libc::ifaddrs);
        impl Drop for Interfaces {
            fn drop(&mut self) {
                unsafe { libc::freeifaddrs(self.0) }
            }
        }
        let interfaces = Interfaces(head);
        let mut addresses = Vec::new();
        let mut next = interfaces.0;
        while let Some(interface) = unsafe { next.as_ref() } {
            next = interface.ifa_next;
            let Some(addr) = (unsafe { interface.ifa_addr.as_ref() }) else {
                continue;
            };
            let address = match i32::from(addr.sa_family) {
                libc::AF_INET => {
                    let v4 = unsafe { &*interface.ifa_addr.cast::<libc::sockaddr_in>() };
                    IpAddr::V4(Ipv4Addr::from(v4.sin_addr.s_addr.to_ne_bytes()))
                }
                libc::AF_INET6 => {
                    let v6 = unsafe { &*interface.ifa_addr.cast::<libc::sockaddr_in6>() };
                    IpAddr::V6(Ipv6Addr::from(v6.sin6_addr.s6_addr))
                }
                _ => continue,
            };
            addresses.push(address);
        }
        (!addresses.is_empty()).then_some(addresses)
    }
    #[cfg(not(any(windows, target_os = "android")))]
    {
        let mut ips = Vec::new();
        for (peer, bind) in [
            ("1.1.1.1:80", "0.0.0.0:0"),
            ("8.8.8.8:80", "0.0.0.0:0"),
            ("[2606:4700:4700::1111]:80", "[::]:0"),
        ] {
            if let Ok(sock) = std::net::UdpSocket::bind(bind) {
                if sock.connect(peer).is_ok() {
                    if let Ok(addr) = sock.local_addr() {
                        ips.push(addr.ip());
                    }
                }
            }
        }
        Some(ips)
    }
}

/// Unified egress IP check: must be globally routable public IP AND not assigned to a local host interface (H3).
/// Fails closed if local interface enumeration fails on Windows.
pub fn is_allowed_egress_ip(ip: IpAddr) -> bool {
    is_public_ip(ip) && is_not_local_interface_ip(ip)
}

fn is_not_local_interface_ip(ip: IpAddr) -> bool {
    let Some(local_ips) = local_interface_ips() else {
        return false;
    };
    let normalized = match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(ip),
        other => other,
    };
    !local_ips.into_iter().any(|local| {
        let local_norm = match local {
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(local),
            other => other,
        };
        local_norm == normalized
    })
}

// Benchmarking addresses are also used by OS TUN Fake-IP DNS.
fn is_benchmark_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => matches!(ip.octets(), [198, 18 | 19, ..]),
        IpAddr::V6(ip) => matches!(ip.segments(), [0x2001, 2, 0, ..]),
    }
}

fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _d] = ip.octets();
    // 0.0.0.0/8 (this network / unspecified)
    if a == 0 {
        return false;
    }
    // 10.0.0.0/8 (RFC 1918)
    if a == 10 {
        return false;
    }
    // 100.64.0.0/10 (RFC 6598 CGNAT)
    if a == 100 && (64..=127).contains(&b) {
        return false;
    }
    // 127.0.0.0/8 (loopback)
    if a == 127 {
        return false;
    }
    // 169.254.0.0/16 (link-local / cloud metadata)
    if a == 169 && b == 254 {
        return false;
    }
    // 172.16.0.0/12 (RFC 1918)
    if a == 172 && (16..=31).contains(&b) {
        return false;
    }
    // 192.0.0.0/24 (IETF protocol assignments)
    if a == 192 && b == 0 && c == 0 {
        return false;
    }
    // 192.0.2.0/24 (TEST-NET-1)
    if a == 192 && b == 0 && c == 2 {
        return false;
    }
    // 192.88.99.0/24 (6to4 relay anycast)
    if a == 192 && b == 88 && c == 99 {
        return false;
    }
    // 192.168.0.0/16 (RFC 1918)
    if a == 192 && b == 168 {
        return false;
    }
    // 198.18.0.0/15 (benchmarking)
    if is_benchmark_ip(ip.into()) {
        return false;
    }
    // 198.51.100.0/24 (TEST-NET-2)
    if a == 198 && b == 51 && c == 100 {
        return false;
    }
    // 203.0.113.0/24 (TEST-NET-3)
    if a == 203 && b == 0 && c == 113 {
        return false;
    }
    // 224.0.0.0/4 (multicast) and 240.0.0.0/4 (reserved + broadcast)
    if a >= 224 {
        return false;
    }
    true
}

fn is_public_ipv6(ip: Ipv6Addr) -> bool {
    if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() {
        return false;
    }
    // IPv4-mapped ::ffff:a.b.c.d
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_ipv4(v4);
    }
    // Deprecated IPv4-compatible ::a.b.c.d
    if let Some(v4) = ip.to_ipv4() {
        return is_public_ipv4(v4);
    }
    let segs = ip.segments();
    // NAT64 well-known prefix 64:ff9b::/96 and local 64:ff9b:1::/48
    if segs[0] == 0x0064 && segs[1] == 0xff9b {
        if segs[2] == 0 && segs[3] == 0 && segs[4] == 0 && segs[5] == 0 {
            let v4 = Ipv4Addr::new(
                (segs[6] >> 8) as u8,
                (segs[6] & 0xff) as u8,
                (segs[7] >> 8) as u8,
                (segs[7] & 0xff) as u8,
            );
            return is_public_ipv4(v4);
        }
        return false;
    }
    // Unique local fc00::/7
    if (segs[0] & 0xfe00) == 0xfc00 {
        return false;
    }
    // Link-local fe80::/10
    if (segs[0] & 0xffc0) == 0xfe80 {
        return false;
    }
    // Site-local deprecated fec0::/10
    if (segs[0] & 0xffc0) == 0xfec0 {
        return false;
    }
    // Documentation 2001:db8::/32
    if segs[0] == 0x2001 && segs[1] == 0x0db8 {
        return false;
    }
    // Benchmarking 2001:2::/48
    if is_benchmark_ip(ip.into()) {
        return false;
    }
    // Discard 100::/64
    if segs[0] == 0x0100 && segs[1] == 0 && segs[2] == 0 && segs[3] == 0 {
        return false;
    }
    // Teredo 2001::/32
    if segs[0] == 0x2001 && segs[1] == 0x0000 {
        return false;
    }
    // 6to4 2002::/16 — check embedded IPv4
    if segs[0] == 0x2002 {
        let v4 = Ipv4Addr::new(
            (segs[1] >> 8) as u8,
            (segs[1] & 0xff) as u8,
            (segs[2] >> 8) as u8,
            (segs[2] & 0xff) as u8,
        );
        return is_public_ipv4(v4);
    }
    true
}

/// Validate a URL statically before sending (scheme, userinfo, host syntax, literal IP).
pub fn validate_egress_url(raw: &str, require_https: bool) -> AppResult<Url> {
    let url = Url::parse(raw.trim()).map_err(|_| {
        AppError::non_retryable("rexscript.http.blockedTarget", "Target URL is malformed")
    })?;

    match url.scheme() {
        "https" => {}
        "http" if !require_https => {}
        "http" => {
            return Err(AppError::non_retryable(
                "rexscript.http.blockedTarget",
                "Target URL must use HTTPS",
            ))
        }
        other => {
            return Err(AppError::non_retryable(
                "rexscript.http.blockedTarget",
                format!("Unsupported URL scheme '{other}'"),
            ))
        }
    }

    if !url.username().is_empty() || url.password().is_some() {
        return Err(AppError::non_retryable(
            "rexscript.http.blockedTarget",
            "URL userinfo is not allowed",
        ));
    }

    let host = url.host().ok_or_else(|| {
        AppError::non_retryable("rexscript.http.blockedTarget", "URL missing host")
    })?;

    match host {
        url::Host::Ipv4(v4) => {
            if !is_allowed_egress_ip(IpAddr::V4(v4)) {
                return Err(AppError::non_retryable(
                    "rexscript.http.blockedTarget",
                    "Target IPv4 address is not publicly routable or is a local interface",
                ));
            }
        }
        url::Host::Ipv6(v6) => {
            if !is_allowed_egress_ip(IpAddr::V6(v6)) {
                return Err(AppError::non_retryable(
                    "rexscript.http.blockedTarget",
                    "Target IPv6 address is not publicly routable or is a local interface",
                ));
            }
        }
        url::Host::Domain(dom) => {
            let lower = dom.trim_end_matches('.').to_ascii_lowercase();
            if lower.is_empty()
                || lower == "localhost"
                || lower.ends_with(".localhost")
                || lower.ends_with(".local")
                || lower.ends_with(".internal")
            {
                return Err(AppError::non_retryable(
                    "rexscript.http.blockedTarget",
                    "Localhost / local domain targets are blocked",
                ));
            }
        }
    }

    Ok(url)
}

fn normalize_proxy_host(host: &str) -> String {
    let trimmed = host.trim().trim_end_matches('.');
    trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed)
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

/// Validates every OS DNS answer before TCP connect (B4), including TUN Fake-IP answers.
#[derive(Debug, Default)]
pub struct ValidatedDnsResolver;

/// DNS resolver for proxied egress clients: exempts the configured `proxy_host` so local/LAN
/// proxies remain reachable, while strictly enforcing `validate_dns_addresses` on all other hosts.
#[derive(Debug, Clone)]
pub struct ProxyHostExemptDnsResolver {
    proxy_host: String,
}

impl ProxyHostExemptDnsResolver {
    pub fn new(proxy_host: &str) -> Self {
        Self {
            proxy_host: normalize_proxy_host(proxy_host),
        }
    }

    pub(crate) fn validate_resolved_addrs(
        &self,
        host: &str,
        resolved: impl IntoIterator<Item = SocketAddr>,
    ) -> Result<Addrs, DnsResolutionError> {
        if !self.proxy_host.is_empty() && normalize_proxy_host(host) == self.proxy_host {
            let addrs: Vec<SocketAddr> = resolved.into_iter().collect();
            if addrs.is_empty() {
                return Err(DnsResolutionError::NoAddresses);
            }
            return Ok(Box::new(addrs.into_iter()));
        }
        validate_dns_addresses(resolved)
    }
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum DnsResolutionError {
    #[error("DNS resolved to an address blocked by the egress policy")]
    BlockedAddress,
    #[error("DNS returned no addresses")]
    NoAddresses,
}

pub(crate) fn is_blocked_dns_error(err: &reqwest::Error) -> bool {
    let mut source = err.source();
    while let Some(cause) = source {
        if matches!(
            cause.downcast_ref::<DnsResolutionError>(),
            Some(DnsResolutionError::BlockedAddress)
        ) {
            return true;
        }
        source = cause.source();
    }
    false
}

fn validate_dns_addresses(
    resolved: impl IntoIterator<Item = SocketAddr>,
) -> Result<Addrs, DnsResolutionError> {
    let mut allowed = Vec::new();
    for addr in resolved {
        let ip = addr.ip();
        if !(is_public_ip(ip) || is_benchmark_ip(ip)) || !is_not_local_interface_ip(ip) {
            return Err(DnsResolutionError::BlockedAddress);
        }
        allowed.push(addr);
    }
    if allowed.is_empty() {
        return Err(DnsResolutionError::NoAddresses);
    }
    Ok(Box::new(allowed.into_iter()))
}

impl Resolve for ValidatedDnsResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let resolved = tokio::net::lookup_host((host.as_str(), 0)).await?;
            Ok(validate_dns_addresses(resolved)?)
        })
    }
}

impl Resolve for ProxyHostExemptDnsResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        let resolver = self.clone();
        Box::pin(async move {
            let resolved = tokio::net::lookup_host((host.as_str(), 0)).await?;
            Ok(resolver.validate_resolved_addrs(&host, resolved)?)
        })
    }
}

/// Filter plugin-supplied headers to drop forbidden host/proxy headers and invalid header values.
pub fn filter_plugin_headers(headers: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (k, v) in headers {
        let trimmed_k = k.trim();
        let lower = trimmed_k.to_ascii_lowercase();
        if trimmed_k.is_empty() || FORBIDDEN_PLUGIN_REQUEST_HEADERS.contains(&lower.as_str()) {
            continue;
        }
        if HeaderName::from_bytes(trimmed_k.as_bytes()).is_err() {
            continue;
        }
        if HeaderValue::from_str(v).is_err() {
            continue;
        }
        out.insert(trimmed_k.to_string(), v.clone());
    }
    out
}

/// Sanitize a URL for logs / error messages by removing query string, fragment, and userinfo.
pub fn sanitize_url_for_log(raw: &str) -> String {
    match Url::parse(raw) {
        Ok(mut u) => {
            let _ = u.set_username("");
            let _ = u.set_password(None);
            u.set_query(None);
            u.set_fragment(None);
            u.to_string()
        }
        Err(_) => "<invalid-url>".to_string(),
    }
}

/// Check if two URLs share exact `(scheme, host, effective_port)` origin.
pub fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme().eq_ignore_ascii_case(b.scheme())
        && a.host_str().map(|s| s.to_ascii_lowercase())
            == b.host_str().map(|s| s.to_ascii_lowercase())
        && a.port_or_known_default() == b.port_or_known_default()
}

// ============================================================================
// Wire Request & Response DTOs
// ============================================================================

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginHttpRequest {
    pub url: String,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub headers: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub params: Option<JsonValue>,
    #[serde(default)]
    pub data: Option<JsonValue>,
    #[serde(default, alias = "allow_redirects")]
    pub allow_redirects: Option<bool>,
    #[serde(default)]
    pub decodable: Option<bool>,
    #[serde(default)]
    pub base64_data: Option<bool>,
    #[serde(default)]
    pub zlib_mode: Option<bool>,
    #[serde(default)]
    pub timeout: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginHttpResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_code: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<JsonValue>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "serialize_http_error_message"
    )]
    pub error: Option<AppError>,
}

fn serialize_http_error_message<S>(
    error: &Option<AppError>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    error
        .as_ref()
        .map(|err| err.message.as_str())
        .serialize(serializer)
}

/// Low-level single-hop HTTP request/response abstraction enabling offline deterministic tests.
#[derive(Debug, Clone)]
pub struct SingleHopRequest {
    pub url: Url,
    pub method: http::Method,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub timeout: Duration,
}

#[derive(Debug, Clone)]
pub struct SingleHopResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

#[derive(Debug)]
pub struct ControlledDownload {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub final_url: Url,
    pub crossed_origin: bool,
}

#[derive(Debug)]
pub struct StreamingHopResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body_rx: tokio::sync::mpsc::Receiver<AppResult<bytes::Bytes>>,
}

#[derive(Debug)]
pub struct ControlledMediaStream {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub final_url: Url,
    pub crossed_origin: bool,
    pub body_rx: tokio::sync::mpsc::Receiver<AppResult<bytes::Bytes>>,
}

pub type HopFuture = Pin<Box<dyn Future<Output = AppResult<SingleHopResponse>> + Send>>;
pub type StreamHopFuture = Pin<Box<dyn Future<Output = AppResult<StreamingHopResponse>> + Send>>;

pub trait RawHttpTransport: Send + Sync + 'static {
    fn execute_hop(&self, req: SingleHopRequest, cancel: CancellationToken) -> HopFuture;

    fn execute_hop_bounded(
        &self,
        req: SingleHopRequest,
        cancel: CancellationToken,
        max_bytes: usize,
    ) -> HopFuture {
        let hop = self.execute_hop(req, cancel);
        Box::pin(async move {
            let response = hop.await?;
            if response.body.len() > max_bytes {
                return Err(AppError::non_retryable(
                    "rexscript.http.decodeFailed",
                    "HTTP response exceeds the configured size limit",
                ));
            }
            Ok(response)
        })
    }

    /// Streaming hop used by `PluginMediaProxy` so large video responses stream without a 16 MiB cap
    /// and `HEAD` requests never download the response body (H1).
    fn execute_hop_stream(
        &self,
        req: SingleHopRequest,
        cancel: CancellationToken,
    ) -> StreamHopFuture {
        let fut = self.execute_hop(req, cancel);
        Box::pin(async move {
            let resp = fut.await?;
            let (tx, rx) = tokio::sync::mpsc::channel(2);
            if !resp.body.is_empty() {
                let _ = tx.send(Ok(bytes::Bytes::from(resp.body))).await;
            }
            Ok(StreamingHopResponse {
                status: resp.status,
                headers: resp.headers,
                body_rx: rx,
            })
        })
    }
}

fn build_reqwest_egress_client(
    proxy: Option<crate::workspace::service_config::ResolvedProxy>,
) -> AppResult<reqwest::Client> {
    let mut builder = crate::http_client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .connect_timeout(Duration::from_secs(15))
        .pool_idle_timeout(Duration::from_secs(30));
    if let Some(resolved) = proxy {
        builder = builder
            .proxy(resolved.proxy)
            .dns_resolver(Arc::new(ProxyHostExemptDnsResolver::new(&resolved.proxy_host)));
    } else {
        builder = builder.dns_resolver(Arc::new(ValidatedDnsResolver));
    }
    builder
        .build()
        .map_err(|e| AppError::internal(format!("Failed constructing RexScript HTTP client: {e}")))
}

fn execute_client_hop_bounded(
    client: reqwest::Client,
    req: SingleHopRequest,
    cancel: CancellationToken,
    max_bytes: usize,
) -> HopFuture {
    let max_bytes = max_bytes.min(MAX_RAW_RESPONSE_BYTES);
    Box::pin(async move {
        let mut hmap = HeaderMap::new();
        for (k, v) in req.headers {
            if let (Ok(hn), Ok(hv)) = (
                HeaderName::from_bytes(k.as_bytes()),
                HeaderValue::from_str(&v),
            ) {
                hmap.append(hn, hv);
            }
        }

        let mut rb = client
            .request(req.method, req.url)
            .headers(hmap)
            .timeout(req.timeout);
        if let Some(body) = req.body {
            rb = rb.body(body);
        }

        let send_fut = rb.send();
        let mut resp = tokio::select! {
            _ = cancel.cancelled() => {
                return Err(AppError::non_retryable("rexscript.http.cancelled", "HTTP request cancelled"));
            }
            res = send_fut => {
                res.map_err(map_reqwest_err)?
            }
        };

        let status = resp.status().as_u16();
        let headers = collect_response_headers(resp.headers())?;

        let mut body = Vec::new();
        loop {
            let next_chunk = tokio::select! {
                _ = cancel.cancelled() => {
                    return Err(AppError::non_retryable("rexscript.http.cancelled", "HTTP response read cancelled"));
                }
                chunk = resp.chunk() => {
                    chunk.map_err(map_reqwest_err)?
                }
            };
            match next_chunk {
                Some(bytes) => {
                    if body.len().saturating_add(bytes.len()) > max_bytes {
                        return Err(AppError::non_retryable(
                            "rexscript.http.decodeFailed",
                            format!("HTTP response exceeds maximum allowed size ({max_bytes} bytes)"),
                        ));
                    }
                    body.extend_from_slice(&bytes);
                }
                None => break,
            }
        }

        Ok(SingleHopResponse {
            status,
            headers,
            body,
        })
    })
}

fn execute_client_hop_stream(
    client: reqwest::Client,
    req: SingleHopRequest,
    cancel: CancellationToken,
) -> StreamHopFuture {
    Box::pin(async move {
        let is_head = req.method == http::Method::HEAD;
        let mut hmap = HeaderMap::new();
        for (k, v) in req.headers {
            if let (Ok(hn), Ok(hv)) = (
                HeaderName::from_bytes(k.as_bytes()),
                HeaderValue::from_str(&v),
            ) {
                hmap.append(hn, hv);
            }
        }

        // H1: Do NOT apply reqwest's total-request `.timeout(req.timeout)` to streaming media,
        // which would abort long movies after 30s! Apply `req.timeout` ONLY to response headers,
        // and use a per-chunk idle timeout + cancellation token while streaming the body.
        let mut rb = client.request(req.method, req.url).headers(hmap);
        if let Some(body) = req.body {
            rb = rb.body(body);
        }

        let mut resp = tokio::select! {
            _ = cancel.cancelled() => {
                return Err(AppError::non_retryable("rexscript.http.cancelled", "HTTP stream cancelled"));
            }
            res = tokio::time::timeout(req.timeout, rb.send()) => {
                match res {
                    Ok(inner) => inner.map_err(map_reqwest_err)?,
                    Err(_) => {
                        return Err(AppError::retryable(
                            "rexscript.http.timeout",
                            "HTTP media stream timed out waiting for response headers",
                        ));
                    }
                }
            }
        };

        let status = resp.status().as_u16();
        let headers = collect_response_headers(resp.headers())?;

        let (tx, rx) = tokio::sync::mpsc::channel(8);
        if !is_head && !is_redirect_status(status) {
            let chunk_idle_timeout = Duration::from_secs(60);
            tokio::spawn(async move {
                loop {
                    let next_chunk = tokio::select! {
                        _ = cancel.cancelled() => break,
                        chunk = tokio::time::timeout(chunk_idle_timeout, resp.chunk()) => chunk,
                    };
                    match next_chunk {
                        Ok(Ok(Some(bytes))) => {
                            // H1: Also select on cancellation while waiting for channel capacity
                            // so backpressured/stalled consumers drop upstream immediately on revoke!
                            tokio::select! {
                                _ = cancel.cancelled() => break,
                                sent = tx.send(Ok(bytes)) => {
                                    if sent.is_err() {
                                        break;
                                    }
                                }
                            }
                        }
                        Ok(Ok(None)) => break,
                        Ok(Err(err)) => {
                            tokio::select! {
                                _ = cancel.cancelled() => {}
                                _ = tx.send(Err(map_reqwest_err(err))) => {}
                            }
                            break;
                        }
                        Err(_) => {
                            tokio::select! {
                                _ = cancel.cancelled() => {}
                                _ = tx.send(Err(AppError::retryable(
                                    "rexscript.http.timeout",
                                    "HTTP media stream timed out waiting for next chunk",
                                ))) => {}
                            }
                            break;
                        }
                    }
                }
            });
        }

        Ok(StreamingHopResponse {
            status,
            headers,
            body_rx: rx,
        })
    })
}

/// Production reqwest-backed transport using `ValidatedDnsResolver`, `.no_proxy()`,
/// `.redirect(Policy::none())`, and disabled auto-decompression.
pub struct ReqwestEgressTransport {
    client: reqwest::Client,
}

impl ReqwestEgressTransport {
    pub fn new() -> AppResult<Self> {
        let client = build_reqwest_egress_client(None)?;
        Ok(Self { client })
    }
}

impl RawHttpTransport for ReqwestEgressTransport {
    fn execute_hop(&self, req: SingleHopRequest, cancel: CancellationToken) -> HopFuture {
        self.execute_hop_bounded(req, cancel, MAX_RAW_RESPONSE_BYTES)
    }

    fn execute_hop_bounded(
        &self,
        req: SingleHopRequest,
        cancel: CancellationToken,
        max_bytes: usize,
    ) -> HopFuture {
        execute_client_hop_bounded(self.client.clone(), req, cancel, max_bytes)
    }

    fn execute_hop_stream(
        &self,
        req: SingleHopRequest,
        cancel: CancellationToken,
    ) -> StreamHopFuture {
        execute_client_hop_stream(self.client.clone(), req, cancel)
    }
}

#[derive(Default)]
struct ProxyClientCache {
    generation: u64,
    loaded_generation: Option<u64>,
    client: Option<reqwest::Client>,
}

struct DynamicEgressTransportInner {
    direct_client: reqwest::Client,
    store: Option<(crate::storage::db::Db, crate::storage::secrets::SecretStore)>,
    cache: RwLock<ProxyClientCache>,
    reload_lock: AsyncMutex<()>,
}

/// External-egress transport supporting synchronous cache invalidation and single-flight
/// generation-checked lazy reloading of the global external reverse proxy.
#[derive(Clone)]
pub struct DynamicEgressTransport {
    inner: Arc<DynamicEgressTransportInner>,
}

impl DynamicEgressTransport {
    pub fn without_store() -> AppResult<Self> {
        let direct_client = build_reqwest_egress_client(None)?;
        Ok(Self {
            inner: Arc::new(DynamicEgressTransportInner {
                direct_client,
                store: None,
                cache: RwLock::new(ProxyClientCache {
                    generation: 0,
                    loaded_generation: Some(0),
                    client: None,
                }),
                reload_lock: AsyncMutex::new(()),
            }),
        })
    }

    pub fn with_store(
        db: crate::storage::db::Db,
        secrets: crate::storage::secrets::SecretStore,
    ) -> AppResult<Self> {
        let direct_client = build_reqwest_egress_client(None)?;
        Ok(Self {
            inner: Arc::new(DynamicEgressTransportInner {
                direct_client,
                store: Some((db, secrets)),
                cache: RwLock::new(ProxyClientCache::default()),
                reload_lock: AsyncMutex::new(()),
            }),
        })
    }

    pub fn invalidate(&self) {
        let mut guard = self.inner.cache.write().unwrap_or_else(|e| e.into_inner());
        guard.generation = guard.generation.wrapping_add(1);
        guard.loaded_generation = None;
        guard.client = None;
    }

    pub fn generation(&self) -> u64 {
        self.inner
            .cache
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .generation
    }

    async fn resolve_client(&self, cancel: &CancellationToken) -> AppResult<reqwest::Client> {
        {
            let guard = self.inner.cache.read().unwrap_or_else(|e| e.into_inner());
            if guard.loaded_generation == Some(guard.generation) {
                return Ok(guard
                    .client
                    .clone()
                    .unwrap_or_else(|| self.inner.direct_client.clone()));
            }
        }
        let Some((ref db, ref secrets)) = self.inner.store else {
            return Ok(self.inner.direct_client.clone());
        };

        let _reload_guard = tokio::select! {
            _ = cancel.cancelled() => {
                return Err(AppError::non_retryable("rexscript.http.cancelled", "HTTP request cancelled"));
            }
            guard = self.inner.reload_lock.lock() => guard,
        };

        loop {
            let gen = {
                let guard = self.inner.cache.read().unwrap_or_else(|e| e.into_inner());
                if guard.loaded_generation == Some(guard.generation) {
                    return Ok(guard
                        .client
                        .clone()
                        .unwrap_or_else(|| self.inner.direct_client.clone()));
                }
                guard.generation
            };

            let resolved = tokio::select! {
                _ = cancel.cancelled() => {
                    return Err(AppError::non_retryable("rexscript.http.cancelled", "HTTP request cancelled"));
                }
                res = crate::workspace::service_config::resolve_external_proxy(db, secrets) => res?,
            };
            let client = match resolved {
                Some(proxy) => Some(build_reqwest_egress_client(Some(proxy))?),
                None => None,
            };

            let mut guard = self.inner.cache.write().unwrap_or_else(|e| e.into_inner());
            if guard.generation != gen {
                continue;
            }
            guard.loaded_generation = Some(gen);
            guard.client = client.clone();
            return Ok(client.unwrap_or_else(|| self.inner.direct_client.clone()));
        }
    }
}

impl RawHttpTransport for DynamicEgressTransport {
    fn execute_hop(&self, req: SingleHopRequest, cancel: CancellationToken) -> HopFuture {
        self.execute_hop_bounded(req, cancel, MAX_RAW_RESPONSE_BYTES)
    }

    fn execute_hop_bounded(
        &self,
        req: SingleHopRequest,
        cancel: CancellationToken,
        max_bytes: usize,
    ) -> HopFuture {
        let this = self.clone();
        Box::pin(async move {
            let client = this.resolve_client(&cancel).await?;
            execute_client_hop_bounded(client, req, cancel, max_bytes).await
        })
    }

    fn execute_hop_stream(
        &self,
        req: SingleHopRequest,
        cancel: CancellationToken,
    ) -> StreamHopFuture {
        let this = self.clone();
        Box::pin(async move {
            let client = this.resolve_client(&cancel).await?;
            execute_client_hop_stream(client, req, cancel).await
        })
    }
}

fn collect_response_headers(map: &HeaderMap) -> AppResult<Vec<(String, String)>> {
    let mut headers = Vec::with_capacity(map.len());
    for (k, v) in map {
        match v.to_str() {
            Ok(s) => headers.push((k.as_str().to_string(), s.to_string())),
            Err(_) if k.as_str().eq_ignore_ascii_case("content-encoding") => {
                return Err(AppError::non_retryable(
                    "rexscript.http.decodeFailed",
                    "Upstream returned invalid non-ASCII Content-Encoding header",
                ));
            }
            Err(_) => {}
        }
    }
    Ok(headers)
}

fn map_reqwest_err(err: reqwest::Error) -> AppError {
    if err.is_timeout() {
        return AppError::retryable("rexscript.http.timeout", "HTTP request timed out");
    }
    let mut source = err.source();
    while let Some(cause) = source {
        if let Some(blocked @ DnsResolutionError::BlockedAddress) =
            cause.downcast_ref::<DnsResolutionError>()
        {
            return AppError::non_retryable("rexscript.http.nonPublicDns", blocked.to_string());
        }
        source = cause.source();
    }
    if err.is_connect() {
        return AppError::retryable("rexscript.http.connect", "HTTP connection failed");
    }
    AppError::retryable("rexscript.http.transport", "HTTP transport error")
}

// ============================================================================
// Per-Install Cookie Jar & In-Flight GET Coalescing
// ============================================================================

struct InstallJarEntry {
    store: CookieStore,
    rev: u64,
}

#[derive(Default)]
pub struct CookieJarRegistry {
    jars: Mutex<HashMap<String, InstallJarEntry>>,
}

impl CookieJarRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Snapshot cookie header value and current jar revision for `install_id` + `url`.
    pub fn cookie_header_and_rev(&self, install_id: &str, url: &Url) -> (Option<String>, u64) {
        let guard = self.jars.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entry) = guard.get(install_id) else {
            return (None, 0);
        };
        let pairs: Vec<String> = entry
            .store
            .get_request_values(url)
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        if pairs.is_empty() {
            (None, entry.rev)
        } else {
            (Some(pairs.join("; ")), entry.rev)
        }
    }

    /// Ingest `Set-Cookie` headers for `install_id` + `response_url`, enforcing public suffix rules.
    pub fn ingest_set_cookies(&self, install_id: &str, response_url: &Url, set_cookies: &[String]) {
        if set_cookies.is_empty() {
            return;
        }
        let mut guard = self.jars.lock().unwrap_or_else(|e| e.into_inner());
        let entry = guard
            .entry(install_id.to_string())
            .or_insert_with(|| InstallJarEntry {
                store: CookieStore::new(),
                rev: 0,
            });
        let mut changed = false;
        for raw in set_cookies {
            // Enforce public suffix rejection on explicit Domain attribute using `psl`.
            if let Ok(parsed) = cookie_store::RawCookie::parse(raw.as_str()) {
                if let Some(domain) = parsed.domain() {
                    let clean = domain.trim_start_matches('.').to_ascii_lowercase();
                    if is_public_suffix_domain(&clean) {
                        continue;
                    }
                }
            }
            if entry.store.parse(raw, response_url).is_ok() {
                changed = true;
            }
        }
        if changed {
            entry.rev = entry.rev.wrapping_add(1);
        }
    }

    /// Current jar revision for `install_id` (0 if no cookies have been stored).
    pub fn jar_rev(&self, install_id: &str) -> u64 {
        self.jars
            .lock()
            .ok()
            .and_then(|g| g.get(install_id).map(|e| e.rev))
            .unwrap_or(0)
    }

    /// Clear jar on install revision replacement or uninstall (B4).
    pub fn clear_install(&self, install_id: &str) {
        if let Ok(mut guard) = self.jars.lock() {
            guard.remove(install_id);
        }
    }
}

fn is_public_suffix_domain(domain: &str) -> bool {
    if domain.is_empty() {
        return true;
    }
    match psl::List.suffix(domain.as_bytes()) {
        Some(suffix) => suffix.as_bytes().eq_ignore_ascii_case(domain.as_bytes()),
        None => false,
    }
}

struct InFlightGet {
    tx: broadcast::Sender<AppResult<PluginHttpResponse>>,
    waiters: AtomicU64,
    cancel: CancellationToken,
}

// ============================================================================
// Plugin Network Service (HTTP + TMDB)
// ============================================================================

#[derive(Debug, Clone, Default)]
pub struct TmdbRuntimeConfig {
    pub api_key: Option<Zeroizing<String>>,
    pub proxy_base_url: Option<String>,
}

pub struct RexNetService {
    transport: Arc<dyn RawHttpTransport>,
    media_transport: Arc<dyn RawHttpTransport>,
    dynamic_transport: Option<DynamicEgressTransport>,
    fallback_generation: AtomicU64,
    jars: Arc<CookieJarRegistry>,
    in_flight_gets: Arc<AsyncMutex<HashMap<String, Arc<InFlightGet>>>>,
    coalesce_secret: [u8; 32],
    tmdb_config: Arc<RwLock<TmdbRuntimeConfig>>,
}

impl RexNetService {
    pub fn new() -> AppResult<Self> {
        let media_transport = Arc::new(ReqwestEgressTransport::new()?);
        let dynamic = DynamicEgressTransport::without_store()?;
        Ok(Self::from_transports(
            Arc::new(dynamic.clone()),
            media_transport,
            Some(dynamic),
        ))
    }

    pub fn with_store(
        db: crate::storage::db::Db,
        secrets: crate::storage::secrets::SecretStore,
    ) -> AppResult<Self> {
        let media_transport = Arc::new(ReqwestEgressTransport::new()?);
        let dynamic = DynamicEgressTransport::with_store(db, secrets)?;
        Ok(Self::from_transports(
            Arc::new(dynamic.clone()),
            media_transport,
            Some(dynamic),
        ))
    }

    pub fn with_transport(transport: Arc<dyn RawHttpTransport>) -> Self {
        Self::from_transports(transport.clone(), transport, None)
    }

    fn from_transports(
        transport: Arc<dyn RawHttpTransport>,
        media_transport: Arc<dyn RawHttpTransport>,
        dynamic_transport: Option<DynamicEgressTransport>,
    ) -> Self {
        let mut secret = [0u8; 32];
        let _ = getrandom::fill(&mut secret);
        Self {
            transport,
            media_transport,
            dynamic_transport,
            fallback_generation: AtomicU64::new(0),
            jars: Arc::new(CookieJarRegistry::new()),
            in_flight_gets: Arc::new(AsyncMutex::new(HashMap::new())),
            coalesce_secret: secret,
            tmdb_config: Arc::new(RwLock::new(TmdbRuntimeConfig::default())),
        }
    }

    pub fn invalidate_external_proxy(&self) {
        if let Some(ref dyn_transport) = self.dynamic_transport {
            dyn_transport.invalidate();
        } else {
            self.fallback_generation.fetch_add(1, Ordering::SeqCst);
        }
    }

    pub fn proxy_generation(&self) -> u64 {
        if let Some(ref dyn_transport) = self.dynamic_transport {
            dyn_transport.generation()
        } else {
            self.fallback_generation.load(Ordering::SeqCst)
        }
    }

    pub fn cookie_jars(&self) -> Arc<CookieJarRegistry> {
        self.jars.clone()
    }

    pub fn clear_install_cookies(&self, install_id: &str) {
        self.jars.clear_install(install_id);
    }

    pub fn set_tmdb_config(&self, cfg: TmdbRuntimeConfig) {
        if let Ok(mut g) = self.tmdb_config.write() {
            *g = cfg;
        }
    }

    pub fn get_tmdb_proxy_base_url(&self) -> Option<String> {
        self.tmdb_config
            .read()
            .ok()
            .and_then(|g| g.proxy_base_url.clone())
    }

    pub fn has_tmdb_api_key(&self) -> bool {
        self.tmdb_config
            .read()
            .ok()
            .map(|g| g.api_key.as_ref().is_some_and(|k| !k.trim().is_empty()))
            .unwrap_or(false)
    }

    /// Download raw text (e.g. script source or module source JSON) via controlled egress.
    pub async fn fetch_controlled_bytes(
        &self,
        raw_url: &str,
        extra_headers: &BTreeMap<String, String>,
        timeout: Duration,
        max_bytes: usize,
        require_https: bool,
        cancel: CancellationToken,
    ) -> AppResult<ControlledDownload> {
        let mut url = validate_egress_url(raw_url, require_https)?;
        let filtered_headers = filter_plugin_headers(extra_headers);
        let deadline = Instant::now() + timeout;
        let mut headers = filtered_headers;
        let mut crossed_origin = false;

        for hop in 0..=MAX_REDIRECT_HOPS {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| {
                    AppError::retryable("rexscript.http.timeout", "Download timed out")
                })?;
            let mut req_headers: Vec<(String, String)> = headers
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            if !req_headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
            {
                req_headers.push(("User-Agent".to_string(), "RexWidgets/1.0.0".to_string()));
            }
            let hop_req = SingleHopRequest {
                url: url.clone(),
                method: http::Method::GET,
                headers: req_headers,
                body: None,
                timeout: remaining,
            };
            let resp = self
                .transport
                .execute_hop_bounded(hop_req, cancel.clone(), max_bytes)
                .await?;
            if is_redirect_status(resp.status) {
                if hop >= MAX_REDIRECT_HOPS {
                    return Err(AppError::non_retryable(
                        "rexscript.http.status",
                        "Too many HTTP redirects",
                    ));
                }
                let loc = find_header_ci(&resp.headers, "location").ok_or_else(|| {
                    AppError::non_retryable(
                        "rexscript.http.status",
                        "Redirect missing Location header",
                    )
                })?;
                let next_url = validate_plugin_redirect(
                    &url,
                    loc,
                    headers.keys().any(|name| is_credential_header(name)),
                    require_https,
                )?;
                if !same_origin(&url, &next_url) {
                    crossed_origin = true;
                    headers.retain(|name, _| is_cross_origin_safe_header(name));
                }
                url = next_url;
                continue;
            }
            let decoded = decode_http_content_encoding(&resp.headers, &resp.body, max_bytes)?;
            if decoded.len() > max_bytes {
                return Err(AppError::non_retryable(
                    "rexscript.http.decodeFailed",
                    format!("Downloaded payload exceeds maximum allowed size ({max_bytes} bytes)"),
                ));
            }
            return Ok(ControlledDownload {
                status: resp.status,
                headers: resp.headers,
                body: decoded,
                final_url: url,
                crossed_origin,
            });
        }

        Err(AppError::non_retryable(
            "rexscript.http.status",
            "Too many HTTP redirects",
        ))
    }

    /// Controlled streaming fetch for `PluginMediaProxy`: supports true `HEAD`, streaming Range `206`/`200`
    /// with NO 16 MiB body cap, per-hop egress checks, and strict cross-origin header allowlisting (H1, H3).
    pub async fn fetch_controlled_media_stream(
        &self,
        method: http::Method,
        raw_url: &str,
        extra_headers: &BTreeMap<String, String>,
        timeout: Duration,
        cancel: CancellationToken,
    ) -> AppResult<ControlledMediaStream> {
        let mut url = validate_egress_url(raw_url, false)?;
        let mut headers = filter_plugin_headers(extra_headers);
        let deadline = Instant::now() + timeout;
        let mut crossed_origin = false;

        for hop in 0..=MAX_REDIRECT_HOPS {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| {
                    AppError::retryable("rexscript.http.timeout", "Media stream timed out")
                })?;
            let mut req_headers: Vec<(String, String)> = headers
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            if !req_headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
            {
                req_headers.push(("User-Agent".to_string(), "RexWidgets/1.0.0".to_string()));
            }
            let hop_req = SingleHopRequest {
                url: url.clone(),
                method: method.clone(),
                headers: req_headers,
                body: None,
                timeout: remaining,
            };
            let resp = self
                .media_transport
                .execute_hop_stream(hop_req, cancel.clone())
                .await?;
            if is_redirect_status(resp.status) {
                if hop >= MAX_REDIRECT_HOPS {
                    return Err(AppError::non_retryable(
                        "rexscript.http.status",
                        "Too many HTTP redirects",
                    ));
                }
                let loc = find_header_ci(&resp.headers, "location").ok_or_else(|| {
                    AppError::non_retryable(
                        "rexscript.http.status",
                        "Redirect missing Location header",
                    )
                })?;
                let next_url = validate_plugin_redirect(
                    &url,
                    loc,
                    headers.keys().any(|name| is_credential_header(name)),
                    false,
                )?;
                if !same_origin(&url, &next_url) {
                    crossed_origin = true;
                    headers.retain(|name, _| is_cross_origin_safe_header(name));
                }
                url = next_url;
                continue;
            }
            return Ok(ControlledMediaStream {
                status: resp.status,
                headers: resp.headers,
                final_url: url,
                crossed_origin,
                body_rx: resp.body_rx,
            });
        }

        Err(AppError::non_retryable(
            "rexscript.http.status",
            "Too many HTTP redirects",
        ))
    }

    /// Execute `Widget.http.*` request following B4 wire contract, Cookie Jar, and GET coalescing.
    pub async fn execute_plugin_http(
        &self,
        install_id: &str,
        install_rev: i64,
        req: PluginHttpRequest,
        cancel: CancellationToken,
    ) -> PluginHttpResponse {
        match self
            .execute_plugin_http_inner(install_id, install_rev, req, cancel)
            .await
        {
            Ok(resp) => resp,
            Err(err) => PluginHttpResponse {
                status_code: None,
                headers: None,
                data: None,
                error: Some(err),
            },
        }
    }

    async fn execute_plugin_http_inner(
        &self,
        install_id: &str,
        install_rev: i64,
        req: PluginHttpRequest,
        cancel: CancellationToken,
    ) -> AppResult<PluginHttpResponse> {
        let method_str = req
            .method
            .as_deref()
            .unwrap_or("GET")
            .trim()
            .to_ascii_uppercase();
        let method = http::Method::from_bytes(method_str.as_bytes()).map_err(|_| {
            AppError::non_retryable("rexscript.http.transport", "Invalid HTTP method")
        })?;
        if !matches!(
            method,
            http::Method::GET
                | http::Method::POST
                | http::Method::PUT
                | http::Method::DELETE
                | http::Method::PATCH
                | http::Method::HEAD
        ) {
            return Err(AppError::non_retryable(
                "rexscript.http.transport",
                format!("Unsupported HTTP method '{method}'"),
            ));
        }

        let mut initial_url = validate_egress_url(&req.url, false)?;
        if let Some(params) = &req.params {
            append_query_params(&mut initial_url, params);
        }

        let timeout_secs = clamp_timeout_secs(req.timeout);
        let timeout = Duration::from_secs_f64(timeout_secs);
        let allow_redirects = req.allow_redirects.unwrap_or(true);
        let decodable = req.decodable.unwrap_or(true);
        let base64_data = req.base64_data.unwrap_or(false);
        let zlib_mode = req.zlib_mode.unwrap_or(false);

        let raw_headers = req.headers.unwrap_or_default();
        let filtered_headers = filter_plugin_headers(&raw_headers);

        // Identify case-insensitive explicit Cookie header
        let explicit_cookie = filtered_headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("cookie"))
            .map(|(_, v)| v.clone());
        let (jar_cookie, jar_rev) = self.jars.cookie_header_and_rev(install_id, &initial_url);
        let effective_first_hop_cookie = explicit_cookie.clone().or(jar_cookie);

        // Serialize request body for POST/PUT/PATCH (and DELETE if explicitly given)
        let (body_bytes, inferred_ct) =
            encode_request_body(&method, req.data.as_ref(), &filtered_headers)?;

        // Coalesce in-flight bodyless GET requests (B4)
        let can_coalesce = method == http::Method::GET && body_bytes.is_none();
        if can_coalesce {
            let coalesce_key = self.build_coalesce_key(
                install_id,
                install_rev,
                initial_url.as_str(),
                &filtered_headers,
                effective_first_hop_cookie.as_deref(),
                jar_rev,
                timeout_secs,
                allow_redirects,
                decodable,
                base64_data,
                zlib_mode,
            );
            return self
                .execute_coalesced_get(
                    coalesce_key,
                    install_id.to_string(),
                    initial_url,
                    filtered_headers,
                    explicit_cookie,
                    timeout,
                    allow_redirects,
                    decodable,
                    base64_data,
                    zlib_mode,
                    cancel,
                )
                .await;
        }

        self.execute_http_hops(
            install_id,
            initial_url,
            method,
            filtered_headers,
            explicit_cookie,
            body_bytes,
            inferred_ct,
            timeout,
            allow_redirects,
            decodable,
            base64_data,
            zlib_mode,
            cancel,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    fn build_coalesce_key(
        &self,
        install_id: &str,
        install_rev: i64,
        url: &str,
        headers: &BTreeMap<String, String>,
        effective_cookie: Option<&str>,
        jar_rev: u64,
        timeout_secs: f64,
        allow_redirects: bool,
        decodable: bool,
        base64_data: bool,
        zlib_mode: bool,
    ) -> String {
        let mut hasher = Sha256::new();
        hasher.update(self.coalesce_secret);
        hasher.update(install_id.as_bytes());
        hasher.update(b"\0");
        hasher.update(install_rev.to_le_bytes());
        hasher.update(b"\0");
        hasher.update(url.as_bytes());
        hasher.update(b"\0");
        for (k, v) in headers {
            if k.eq_ignore_ascii_case("cookie") {
                continue;
            }
            hasher.update(k.to_ascii_lowercase().as_bytes());
            hasher.update(b":");
            hasher.update(v.as_bytes());
            hasher.update(b"\n");
        }
        hasher.update(b"\0cookie:");
        if let Some(c) = effective_cookie {
            hasher.update(c.as_bytes());
        }
        hasher.update(b"\0jar:");
        hasher.update(jar_rev.to_le_bytes());
        hasher.update(b"\0proxy:");
        hasher.update(self.proxy_generation().to_le_bytes());
        hasher.update(b"\0opts:");
        hasher.update(timeout_secs.to_bits().to_le_bytes());
        hasher.update([
            u8::from(allow_redirects),
            u8::from(decodable),
            u8::from(base64_data),
            u8::from(zlib_mode),
        ]);
        format!("{:x}", hasher.finalize())
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_coalesced_get(
        &self,
        key: String,
        install_id: String,
        initial_url: Url,
        filtered_headers: BTreeMap<String, String>,
        explicit_cookie: Option<String>,
        timeout: Duration,
        allow_redirects: bool,
        decodable: bool,
        base64_data: bool,
        zlib_mode: bool,
        cancel: CancellationToken,
    ) -> AppResult<PluginHttpResponse> {
        let (flight, mut rx, is_leader) = {
            let mut map = self.in_flight_gets.lock().await;
            if let Some(existing) = map.get(&key) {
                existing.waiters.fetch_add(1, Ordering::SeqCst);
                let rx = existing.tx.subscribe();
                (existing.clone(), rx, false)
            } else {
                let (tx, rx) = broadcast::channel(1);
                let entry = Arc::new(InFlightGet {
                    tx,
                    waiters: AtomicU64::new(1),
                    cancel: CancellationToken::new(),
                });
                map.insert(key.clone(), entry.clone());
                (entry, rx, true)
            }
        };

        if is_leader {
            let transport = self.transport.clone();
            let jars = self.jars.clone();
            let in_flight_map = self.in_flight_gets.clone();
            let flight_clone = flight.clone();
            let key_clone = key.clone();
            let underlying_cancel = flight.cancel.clone();

            tokio::spawn(async move {
                let res = execute_http_hops_standalone(
                    &transport,
                    &jars,
                    &install_id,
                    initial_url,
                    http::Method::GET,
                    filtered_headers,
                    explicit_cookie,
                    None,
                    None,
                    timeout,
                    allow_redirects,
                    decodable,
                    base64_data,
                    zlib_mode,
                    underlying_cancel,
                )
                .await;
                {
                    let mut map = in_flight_map.lock().await;
                    map.remove(&key_clone);
                }
                let _ = flight_clone.tx.send(res);
            });
        }

        let result = tokio::select! {
            _ = cancel.cancelled() => {
                Err(AppError::non_retryable("rexscript.http.cancelled", "HTTP request cancelled"))
            }
            recv = rx.recv() => {
                match recv {
                    Ok(res) => res,
                    Err(_) => Err(AppError::retryable("rexscript.http.transport", "Coalesced HTTP task terminated")),
                }
            }
        };

        // Decrement waiter count; if last waiter cancelled, abort underlying transport task.
        let prev = flight.waiters.fetch_sub(1, Ordering::SeqCst);
        if prev == 1 && cancel.is_cancelled() {
            flight.cancel.cancel();
            let mut map = self.in_flight_gets.lock().await;
            if let Some(cur) = map.get(&key) {
                if Arc::ptr_eq(cur, &flight) {
                    map.remove(&key);
                }
            }
        }

        result
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_http_hops(
        &self,
        install_id: &str,
        initial_url: Url,
        method: http::Method,
        filtered_headers: BTreeMap<String, String>,
        explicit_cookie: Option<String>,
        body_bytes: Option<Vec<u8>>,
        inferred_ct: Option<&'static str>,
        timeout: Duration,
        allow_redirects: bool,
        decodable: bool,
        base64_data: bool,
        zlib_mode: bool,
        cancel: CancellationToken,
    ) -> AppResult<PluginHttpResponse> {
        execute_http_hops_standalone(
            &self.transport,
            &self.jars,
            install_id,
            initial_url,
            method,
            filtered_headers,
            explicit_cookie,
            body_bytes,
            inferred_ct,
            timeout,
            allow_redirects,
            decodable,
            base64_data,
            zlib_mode,
            cancel,
        )
        .await
    }

    /// Execute `Widget.tmdb.get(api, { params })` with strict relative-path validation,
    /// non-overwriteable API key injection, and single trusted HTTPS proxy origin (B4).
    pub async fn execute_tmdb(
        &self,
        api: &str,
        params: Option<JsonValue>,
        cancel: CancellationToken,
    ) -> AppResult<JsonValue> {
        let cfg = self
            .tmdb_config
            .read()
            .map_err(|_| AppError::internal("TMDB config lock poisoned"))?
            .clone();

        let api_key = cfg
            .api_key
            .filter(|k| !k.trim().is_empty())
            .ok_or_else(|| {
                AppError::non_retryable("rexscript.tmdb.notConfigured", "TMDB 桥未配置")
            })?;

        let base_str = cfg
            .proxy_base_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_TMDB_BASE_URL);
        let base_url = validate_tmdb_base_url(base_str)?;
        let mut target_url = build_tmdb_target_url(&base_url, api)?;

        // Append caller params EXCEPT api_key (plugin params cannot override credential).
        if let Some(JsonValue::Object(map)) = params {
            let mut filtered = serde_json::Map::new();
            for (k, v) in map {
                if k.eq_ignore_ascii_case("api_key") {
                    continue;
                }
                filtered.insert(k, v);
            }
            append_query_params(&mut target_url, &JsonValue::Object(filtered));
        }

        let mut headers: Vec<(String, String)> = vec![
            ("Accept".to_string(), "application/json".to_string()),
            ("User-Agent".to_string(), "RexWidgets/1.0.0".to_string()),
        ];

        // Support both TMDB v4 Bearer JWT tokens (contain dots) and v3 API keys (query `api_key`).
        let key_trimmed = api_key.trim();
        if key_trimmed.contains('.') && key_trimmed.len() > 60 {
            headers.push(("Authorization".to_string(), format!("Bearer {key_trimmed}")));
        } else {
            target_url
                .query_pairs_mut()
                .append_pair("api_key", key_trimmed);
        }

        let deadline = Instant::now() + Duration::from_secs_f64(DEFAULT_TIMEOUT_SECS);
        let mut current_url = target_url;

        for hop in 0..=MAX_REDIRECT_HOPS {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| {
                    AppError::retryable("rexscript.http.timeout", "TMDB request timed out")
                })?;
            let resp = self
                .transport
                .execute_hop(
                    SingleHopRequest {
                        url: current_url.clone(),
                        method: http::Method::GET,
                        headers: headers.clone(),
                        body: None,
                        timeout: remaining,
                    },
                    cancel.clone(),
                )
                .await?;

            if is_redirect_status(resp.status) {
                if hop >= MAX_REDIRECT_HOPS {
                    return Err(AppError::non_retryable(
                        "rexscript.http.status",
                        "TMDB redirect limit exceeded",
                    ));
                }
                let loc = find_header_ci(&resp.headers, "location").ok_or_else(|| {
                    AppError::non_retryable(
                        "rexscript.http.status",
                        "TMDB redirect missing Location",
                    )
                })?;
                let next_url = current_url.join(loc).map_err(|_| {
                    AppError::non_retryable(
                        "rexscript.http.blockedTarget",
                        "Invalid TMDB redirect URL",
                    )
                })?;
                let next_url = validate_egress_url(next_url.as_str(), true)?;
                // Credentials attached -> strictly same-origin redirects only (B4).
                if !same_origin(&base_url, &next_url) {
                    return Err(AppError::non_retryable(
                        "rexscript.http.blockedTarget",
                        "Blocked cross-origin redirect on credentialed TMDB request",
                    ));
                }
                current_url = next_url;
                continue;
            }

            let bytes = decode_http_content_encoding(
                &resp.headers,
                &resp.body,
                MAX_DECOMPRESSED_RESPONSE_BYTES,
            )?;
            if !(200..300).contains(&resp.status) {
                return Err(http_status_error(
                    resp.status,
                    format!("HTTP {}: TMDB request failed", resp.status),
                ));
            }
            let text = std::str::from_utf8(&bytes).map_err(|_| {
                AppError::non_retryable(
                    "rexscript.http.decodeFailed",
                    "TMDB response is not valid UTF-8",
                )
            })?;
            let parsed: JsonValue = serde_json::from_str(text).map_err(|_| {
                AppError::non_retryable(
                    "rexscript.http.decodeFailed",
                    "TMDB response is not valid JSON",
                )
            })?;
            return Ok(parsed);
        }

        Err(AppError::non_retryable(
            "rexscript.http.status",
            "TMDB redirect limit exceeded",
        ))
    }
}

#[allow(clippy::too_many_arguments)]
async fn execute_http_hops_standalone(
    transport: &Arc<dyn RawHttpTransport>,
    jars: &Arc<CookieJarRegistry>,
    install_id: &str,
    mut current_url: Url,
    mut current_method: http::Method,
    mut current_headers: BTreeMap<String, String>,
    mut explicit_cookie: Option<String>,
    mut current_body: Option<Vec<u8>>,
    inferred_ct: Option<&'static str>,
    timeout: Duration,
    allow_redirects: bool,
    decodable: bool,
    base64_data: bool,
    zlib_mode: bool,
    cancel: CancellationToken,
) -> AppResult<PluginHttpResponse> {
    let deadline = Instant::now() + timeout;
    let mut downgraded_from_https = false;

    if let Some(ct) = inferred_ct {
        if !current_headers
            .keys()
            .any(|k| k.eq_ignore_ascii_case("content-type"))
        {
            current_headers.insert("Content-Type".to_string(), ct.to_string());
        }
    }

    for hop in 0..=MAX_REDIRECT_HOPS {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .ok_or_else(|| {
                AppError::retryable("rexscript.http.timeout", "HTTP request timed out")
            })?;

        let mut req_headers: Vec<(String, String)> = current_headers
            .iter()
            .filter(|(k, _)| !k.eq_ignore_ascii_case("cookie"))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();

        // Explicit Cookie header overrides jar on this hop; otherwise read from per-install jar.
        let hop_cookie = explicit_cookie
            .clone()
            .or_else(|| jars.cookie_header_and_rev(install_id, &current_url).0);
        if let Some(cookie_val) = hop_cookie {
            if HeaderValue::from_str(&cookie_val).is_ok() {
                req_headers.push(("Cookie".to_string(), cookie_val));
            }
        }

        let has_credentials = req_headers
            .iter()
            .any(|(name, _)| is_credential_header(name));
        // A redirect response can set a cookie for the destination before the next hop.
        if downgraded_from_https && has_credentials {
            return Err(credentialed_downgrade_error());
        }
        let resp = transport
            .execute_hop(
                SingleHopRequest {
                    url: current_url.clone(),
                    method: current_method.clone(),
                    headers: req_headers,
                    body: current_body.clone(),
                    timeout: remaining,
                },
                cancel.clone(),
            )
            .await?;

        // Ingest every Set-Cookie header against the response URL.
        let set_cookies: Vec<String> = resp
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
            .map(|(_, v)| v.clone())
            .collect();
        jars.ingest_set_cookies(install_id, &current_url, &set_cookies);

        if is_redirect_status(resp.status) {
            if !allow_redirects {
                let header_map = collapse_response_headers(&resp.headers);
                return Ok(PluginHttpResponse {
                    status_code: Some(resp.status),
                    headers: Some(header_map),
                    data: None,
                    error: Some(http_status_error(
                        resp.status,
                        format!("HTTP {}: redirect not followed", resp.status),
                    )),
                });
            }
            if hop >= MAX_REDIRECT_HOPS {
                return Err(AppError::non_retryable(
                    "rexscript.http.status",
                    "Too many HTTP redirects",
                ));
            }
            let Some(loc) = find_header_ci(&resp.headers, "location") else {
                let header_map = collapse_response_headers(&resp.headers);
                return Ok(PluginHttpResponse {
                    status_code: Some(resp.status),
                    headers: Some(header_map),
                    data: None,
                    error: Some(http_status_error(
                        resp.status,
                        format!("HTTP {}: redirect missing Location header", resp.status),
                    )),
                });
            };
            let next_url = validate_plugin_redirect(&current_url, loc, has_credentials, false)?;
            downgraded_from_https = current_url.scheme() == "https" && next_url.scheme() == "http";
            if !same_origin(&current_url, &next_url) {
                explicit_cookie = None;
                current_headers.retain(|name, _| is_cross_origin_safe_header(name));
            }

            match resp.status {
                301 | 302 => {
                    if current_method == http::Method::POST {
                        current_method = http::Method::GET;
                        current_body = None;
                        current_headers.retain(|k, _| !k.eq_ignore_ascii_case("content-type"));
                    }
                }
                303 => {
                    if current_method != http::Method::HEAD {
                        current_method = http::Method::GET;
                        current_body = None;
                        current_headers.retain(|k, _| !k.eq_ignore_ascii_case("content-type"));
                    }
                }
                307 | 308 => {
                    // Preserve method and request body.
                }
                _ => {}
            }

            current_url = next_url;
            continue;
        }

        // Non-redirect response: decode body according to Content-Encoding, zlibMode, base64Data, decodable.
        let header_map = collapse_response_headers(&resp.headers);
        let has_http_encoding = find_header_ci(&resp.headers, "content-encoding")
            .map(|s| {
                let l = s.trim().to_ascii_lowercase();
                !l.is_empty() && l != "identity"
            })
            .unwrap_or(false);

        let decoded_bytes = if has_http_encoding {
            decode_http_content_encoding(
                &resp.headers,
                &resp.body,
                MAX_DECOMPRESSED_RESPONSE_BYTES,
            )?
        } else if zlib_mode && !resp.body.is_empty() {
            decode_zlib_mode_payload(&resp.body, MAX_DECOMPRESSED_RESPONSE_BYTES)?
        } else {
            resp.body.clone()
        };

        let data_value = bytes_to_js_data(&decoded_bytes, base64_data, decodable)?;

        if !(200..300).contains(&resp.status) {
            return Ok(PluginHttpResponse {
                status_code: Some(resp.status),
                headers: Some(header_map),
                data: Some(data_value),
                error: Some(http_status_error(
                    resp.status,
                    format!(
                        "HTTP {}: request to {} failed",
                        resp.status,
                        sanitize_url_for_log(current_url.as_str())
                    ),
                )),
            });
        }

        return Ok(PluginHttpResponse {
            status_code: Some(resp.status),
            headers: Some(header_map),
            data: Some(data_value),
            error: None,
        });
    }

    Err(AppError::non_retryable(
        "rexscript.http.status",
        "Too many HTTP redirects",
    ))
}

fn http_status_error(status: u16, message: String) -> AppError {
    AppError::new(
        "rexscript.http.status",
        message,
        status >= 500 || status == 429,
        Some(serde_json::json!({ "statusCode": status })),
    )
}

// ============================================================================
// Pure Encoding / Decoding / Validation Helpers
// ============================================================================

/// Clamp timeout seconds per B4: default 20s, finite numeric clamped to 3..=40s.
pub fn clamp_timeout_secs(raw: Option<f64>) -> f64 {
    match raw {
        Some(v) if v.is_finite() => v.clamp(MIN_TIMEOUT_SECS, MAX_TIMEOUT_SECS),
        _ => DEFAULT_TIMEOUT_SECS,
    }
}

pub fn validate_tmdb_base_url(raw: &str) -> AppResult<Url> {
    let mut url = validate_egress_url(raw, true)?;
    if url.query().is_some() || url.fragment().is_some() {
        return Err(AppError::non_retryable(
            "rexscript.http.blockedTarget",
            "TMDB proxy base URL must not contain query or fragment",
        ));
    }
    // Ensure trailing slash normalization is predictable
    let trimmed = url.path().trim_end_matches('/').to_string();
    url.set_path(&trimmed);
    Ok(url)
}

/// Build a TMDB endpoint URL from a validated base URL and relative `api` path,
/// strictly blocking origin escapes, `..` traversal, scheme injection, and control chars (B4).
pub fn build_tmdb_target_url(base: &Url, api: &str) -> AppResult<Url> {
    let trimmed = api.trim();
    if trimmed.is_empty()
        || trimmed.contains("://")
        || trimmed.starts_with("//")
        || trimmed.contains('@')
        || trimmed.contains('\\')
        || trimmed.contains('#')
        || trimmed.bytes().any(|b| b < 0x20 || b == 0x7f)
    {
        return Err(AppError::non_retryable(
            "rexscript.http.blockedTarget",
            "TMDB api must be a relative API path",
        ));
    }

    // Separate optional query portion in `api`
    let (raw_path, raw_query) = match trimmed.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (trimmed, None),
    };
    let rel_path = raw_path.trim_start_matches('/');
    if rel_path.is_empty() {
        return Err(AppError::non_retryable(
            "rexscript.http.blockedTarget",
            "TMDB api path cannot be empty",
        ));
    }
    for seg in rel_path.split('/') {
        if seg.is_empty()
            || seg == "."
            || seg == ".."
            || seg.contains('%') && seg.to_ascii_lowercase().contains("%2e")
        {
            return Err(AppError::non_retryable(
                "rexscript.http.blockedTarget",
                "TMDB api path contains invalid traversal segment",
            ));
        }
    }

    let base_prefix = base.path().trim_end_matches('/');
    let full_path = if base_prefix.is_empty() {
        format!("/{rel_path}")
    } else {
        format!("{base_prefix}/{rel_path}")
    };

    let mut target = base.clone();
    target.set_path(&full_path);
    if let Some(q) = raw_query {
        // Re-append query pairs excluding api_key
        for (k, v) in url::form_urlencoded::parse(q.as_bytes()) {
            if k.eq_ignore_ascii_case("api_key") {
                continue;
            }
            target.query_pairs_mut().append_pair(&k, &v);
        }
    }

    if !same_origin(base, &target) || !target.path().starts_with(base_prefix) {
        return Err(AppError::non_retryable(
            "rexscript.http.blockedTarget",
            "TMDB api path escaped configured base origin/prefix",
        ));
    }

    Ok(target)
}

fn append_query_params(url: &mut Url, params: &JsonValue) {
    let Some(obj) = params.as_object() else {
        return;
    };
    let mut pairs = url.query_pairs_mut();
    for (k, v) in obj {
        match v {
            JsonValue::Null => {}
            JsonValue::String(s) => {
                pairs.append_pair(k, s);
            }
            JsonValue::Bool(b) => {
                pairs.append_pair(k, if *b { "true" } else { "false" });
            }
            JsonValue::Number(n) => {
                pairs.append_pair(k, &n.to_string());
            }
            JsonValue::Array(arr) => {
                for item in arr {
                    match item {
                        JsonValue::Null => {}
                        JsonValue::String(s) => {
                            pairs.append_pair(k, s);
                        }
                        JsonValue::Bool(b) => {
                            pairs.append_pair(k, if *b { "true" } else { "false" });
                        }
                        JsonValue::Number(n) => {
                            pairs.append_pair(k, &n.to_string());
                        }
                        other => {
                            if let Ok(s) = serde_json::to_string(other) {
                                pairs.append_pair(k, &s);
                            }
                        }
                    }
                }
            }
            JsonValue::Object(_) => {
                if let Ok(s) = serde_json::to_string(v) {
                    pairs.append_pair(k, &s);
                }
            }
        }
    }
}

fn encode_request_body(
    method: &http::Method,
    data: Option<&JsonValue>,
    headers: &BTreeMap<String, String>,
) -> AppResult<(Option<Vec<u8>>, Option<&'static str>)> {
    let Some(val) = data else {
        return Ok((None, None));
    };
    if val.is_null() || *method == http::Method::GET || *method == http::Method::HEAD {
        return Ok((None, None));
    }

    let existing_ct = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.to_ascii_lowercase());

    if let Some(s) = val.as_str() {
        return Ok((Some(s.as_bytes().to_vec()), None));
    }

    if existing_ct
        .as_deref()
        .is_some_and(|ct| ct.contains("application/x-www-form-urlencoded"))
    {
        if let Some(obj) = val.as_object() {
            let mut ser = url::form_urlencoded::Serializer::new(String::new());
            for (k, v) in obj {
                match v {
                    JsonValue::Null => {}
                    JsonValue::String(s) => {
                        ser.append_pair(k, s);
                    }
                    JsonValue::Bool(b) => {
                        ser.append_pair(k, if *b { "true" } else { "false" });
                    }
                    JsonValue::Number(n) => {
                        ser.append_pair(k, &n.to_string());
                    }
                    other => {
                        if let Ok(encoded) = serde_json::to_string(other) {
                            ser.append_pair(k, &encoded);
                        }
                    }
                }
            }
            return Ok((Some(ser.finish().into_bytes()), None));
        }
    }

    let bytes = serde_json::to_vec(val).map_err(|e| {
        AppError::non_retryable(
            "rexscript.http.transport",
            format!("Failed to serialize JSON request body: {e}"),
        )
    })?;
    Ok((Some(bytes), Some("application/json")))
}

fn is_redirect_status(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

fn find_header_ci<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

fn collapse_response_headers(headers: &[(String, String)]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for (k, v) in headers {
        let key = k.to_ascii_lowercase();
        map.entry(key)
            .and_modify(|existing: &mut String| {
                existing.push_str(", ");
                existing.push_str(v);
            })
            .or_insert_with(|| v.clone());
    }
    map
}

/// Decode single-pass HTTP `Content-Encoding` (`gzip`, `deflate`, `identity`) with strict size cap.
pub fn decode_http_content_encoding(
    headers: &[(String, String)],
    body: &[u8],
    max_bytes: usize,
) -> AppResult<Vec<u8>> {
    let Some(enc_raw) = find_header_ci(headers, "content-encoding") else {
        return Ok(body.to_vec());
    };
    let enc = enc_raw.trim().to_ascii_lowercase();
    if enc.is_empty() || enc == "identity" || body.is_empty() {
        return Ok(body.to_vec());
    }
    match enc.as_str() {
        "gzip" | "x-gzip" => read_bounded(GzDecoder::new(body), max_bytes, "gzip"),
        "deflate" => {
            // RFC 9110 says zlib-wrapped, but servers occasionally send raw deflate.
            if has_valid_zlib_header(body) {
                read_bounded(ZlibDecoder::new(body), max_bytes, "zlib deflate")
            } else {
                read_bounded(DeflateDecoder::new(body), max_bytes, "raw deflate")
            }
        }
        other => Err(AppError::non_retryable(
            "rexscript.http.decodeFailed",
            format!("Unsupported Content-Encoding '{other}'"),
        )),
    }
}

/// Decode `zlibMode: true` payload (when no HTTP Content-Encoding was applied):
/// - gzip magic (`1f 8b`) -> gzip
/// - valid RFC 1950 zlib header -> zlib
/// - otherwise -> raw deflate
pub fn decode_zlib_mode_payload(body: &[u8], max_bytes: usize) -> AppResult<Vec<u8>> {
    if body.len() >= 2 && body[0] == 0x1f && body[1] == 0x8b {
        return read_bounded(GzDecoder::new(body), max_bytes, "zlibMode gzip");
    }
    if has_valid_zlib_header(body) {
        return read_bounded(ZlibDecoder::new(body), max_bytes, "zlibMode zlib");
    }
    read_bounded(DeflateDecoder::new(body), max_bytes, "zlibMode raw deflate")
}

fn has_valid_zlib_header(bytes: &[u8]) -> bool {
    if bytes.len() < 2 {
        return false;
    }
    let cmf = bytes[0];
    let flg = bytes[1];
    let cm = cmf & 0x0f;
    let cinfo = cmf >> 4;
    if cm != 8 || cinfo > 7 {
        return false;
    }
    let header_val = ((cmf as u16) << 8) | (flg as u16);
    header_val.is_multiple_of(31)
}

fn read_bounded<R: Read>(mut reader: R, max_bytes: usize, label: &str) -> AppResult<Vec<u8>> {
    let mut out = Vec::new();
    let mut limited = (&mut reader).take((max_bytes as u64) + 1);
    limited.read_to_end(&mut out).map_err(|e| {
        AppError::non_retryable(
            "rexscript.http.decodeFailed",
            format!("Failed to decompress {label} payload: {e}"),
        )
    })?;
    if out.len() > max_bytes {
        return Err(AppError::non_retryable(
            "rexscript.http.decodeFailed",
            format!(
                "Decompressed {label} payload exceeds maximum allowed size ({max_bytes} bytes)"
            ),
        ));
    }
    Ok(out)
}

/// Convert decoded response bytes into the JS `response.data` JSON value per B4:
/// - `base64Data: true` -> standard base64 string
/// - Otherwise strict UTF-8 -> fallback strict GB18030
/// - If `decodable: true`, attempt `serde_json::from_str` (preserving JSON types including scalars/null)
///   and fall back to raw string on non-JSON text.
pub fn bytes_to_js_data(bytes: &[u8], base64_data: bool, decodable: bool) -> AppResult<JsonValue> {
    if base64_data {
        return Ok(JsonValue::String(BASE64_STANDARD.encode(bytes)));
    }

    let text = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => {
            let decoded =
                encoding_rs::GB18030.decode_without_bom_handling_and_without_replacement(bytes);
            match decoded {
                Some(cow) => cow.into_owned(),
                None => {
                    return Err(AppError::non_retryable(
                        "rexscript.http.decodeFailed",
                        "Response body is neither valid UTF-8 nor valid GB18030",
                    ))
                }
            }
        }
    };

    if decodable {
        if let Ok(parsed) = serde_json::from_str::<JsonValue>(&text) {
            return Ok(parsed);
        }
    }

    Ok(JsonValue::String(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dns_accepts_tun_fake_ips_but_literal_urls_reject_them() {
        validate_egress_url("https://cdn.example.com/", true).unwrap();
        let answers = ["198.18.0.44:0", "[2001:2::26]:0"].map(|addr| addr.parse().unwrap());
        let resolved: Vec<_> = validate_dns_addresses(answers).unwrap().collect();
        assert_eq!(resolved, answers);

        for url in ["http://198.18.0.1/", "http://[2001:2::1]/"] {
            assert_eq!(
                validate_egress_url(url, false).unwrap_err().code,
                "rexscript.http.blockedTarget"
            );
        }
    }

    #[test]
    fn dns_rejects_mixed_answers_with_private_or_reserved_addresses() {
        let fake_ip = "198.18.0.44:0".parse().unwrap();
        for address in [
            "0.0.0.0:0",
            "10.0.0.1:0",
            "100.64.0.1:0",
            "127.0.0.1:0",
            "169.254.169.254:0",
            "172.16.0.1:0",
            "192.168.0.1:0",
            "192.0.2.1:0",
            "198.51.100.1:0",
            "203.0.113.1:0",
            "224.0.0.1:0",
            "[::]:0",
            "[::1]:0",
            "[fc00::1]:0",
            "[fe80::1]:0",
            "[ff02::1]:0",
            "[2001:db8::1]:0",
            "[::ffff:127.0.0.1]:0",
            "[::169.254.169.254]:0",
            "[::ffff:198.18.0.44]:0",
        ] {
            assert!(
                matches!(
                    validate_dns_addresses([fake_ip, address.parse().unwrap()]),
                    Err(DnsResolutionError::BlockedAddress)
                ),
                "{address}"
            );
        }
    }

    #[tokio::test]
    async fn reqwest_preserves_typed_dns_egress_rejection() {
        struct FixtureResolver(Option<SocketAddr>);

        impl Resolve for FixtureResolver {
            fn resolve(&self, _: Name) -> Resolving {
                let answer = self.0;
                Box::pin(async move { Ok(validate_dns_addresses(answer)?) })
            }
        }

        for (answer, code) in [
            (Some("10.0.0.1:0"), "rexscript.http.nonPublicDns"),
            (Some("127.0.0.1:0"), "rexscript.http.nonPublicDns"),
            (Some("169.254.169.254:0"), "rexscript.http.nonPublicDns"),
            (None, "rexscript.http.connect"),
        ] {
            let resolver = Arc::new(FixtureResolver(answer.map(|addr| addr.parse().unwrap())));
            let client = crate::http_client::builder()
                .no_proxy()
                .dns_resolver(resolver)
                .build()
                .unwrap();
            let err = client
                .get("http://dns-fixture.invalid/")
                .send()
                .await
                .unwrap_err();
            let error = map_reqwest_err(err);
            assert_eq!(error.code, code, "{answer:?}");
            assert_eq!(error.retryable, answer.is_none());
            assert_eq!(error.details, None);
        }
    }

    #[test]
    fn proxy_host_exempt_dns_resolver_only_exempts_configured_proxy_host() {
        let resolver = ProxyHostExemptDnsResolver::new("[::1]");
        let loopback_v6: SocketAddr = "[::1]:0".parse().unwrap();
        assert!(resolver
            .validate_resolved_addrs("::1", [loopback_v6])
            .is_ok());

        let lan_resolver = ProxyHostExemptDnsResolver::new("Proxy.Local.");
        let lan_addr: SocketAddr = "192.168.1.50:0".parse().unwrap();
        assert!(lan_resolver
            .validate_resolved_addrs("proxy.local", [lan_addr])
            .is_ok());

        for non_proxy_host in ["evil.com", "localhost", "127.0.0.1", "other.local"] {
            for blocked_ip in [
                "127.0.0.1:0",
                "10.0.0.1:0",
                "192.168.1.1:0",
                "169.254.169.254:0",
                "[::1]:0",
            ] {
                assert!(
                    matches!(
                        lan_resolver
                            .validate_resolved_addrs(non_proxy_host, [blocked_ip.parse().unwrap()]),
                        Err(DnsResolutionError::BlockedAddress)
                    ),
                    "host={non_proxy_host} ip={blocked_ip}"
                );
            }
        }
    }

    #[tokio::test]
    async fn invalidate_external_proxy_isolates_coalesce_keys_and_in_flight_gets() {
        use std::sync::atomic::AtomicUsize;

        struct GateTransport {
            calls: AtomicUsize,
            first_started: tokio::sync::Notify,
        }

        impl RawHttpTransport for GateTransport {
            fn execute_hop(&self, _req: SingleHopRequest, cancel: CancellationToken) -> HopFuture {
                let n = self.calls.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    self.first_started.notify_one();
                }
                let raw = format!("{{\"attempt\":{n}}}");
                Box::pin(async move {
                    if n == 0 {
                        // Wait until caller triggers invalidation + second flight
                        tokio::select! {
                            _ = cancel.cancelled() => {
                                return Err(AppError::non_retryable("rexscript.http.cancelled", "cancelled"));
                            }
                            _ = tokio::time::sleep(Duration::from_millis(80)) => {}
                        }
                    }
                    Ok(SingleHopResponse {
                        status: 200,
                        headers: vec![("content-type".into(), "application/json".into())],
                        body: raw.into_bytes(),
                    })
                })
            }
        }

        let transport = Arc::new(GateTransport {
            calls: AtomicUsize::new(0),
            first_started: tokio::sync::Notify::new(),
        });
        let net = Arc::new(RexNetService::with_transport(transport.clone()));
        let key_before = net.build_coalesce_key(
            "inst",
            1,
            "https://api.example.com/data",
            &BTreeMap::new(),
            None,
            0,
            20.0,
            true,
            true,
            false,
            false,
        );

        let net1 = net.clone();
        let req = PluginHttpRequest {
            url: "https://api.example.com/data".into(),
            method: Some("GET".into()),
            headers: None,
            params: None,
            data: None,
            allow_redirects: Some(true),
            decodable: Some(true),
            base64_data: Some(false),
            zlib_mode: Some(false),
            timeout: None,
        };
        let req1 = req.clone();
        let fut1 = tokio::spawn(async move {
            net1.execute_plugin_http("inst", 1, req1, CancellationToken::new())
                .await
        });
        transport.first_started.notified().await;

        net.invalidate_external_proxy();
        assert_eq!(net.proxy_generation(), 1);
        let key_after = net.build_coalesce_key(
            "inst",
            1,
            "https://api.example.com/data",
            &BTreeMap::new(),
            None,
            0,
            20.0,
            true,
            true,
            false,
            false,
        );
        assert_ne!(key_before, key_after);

        let resp2 = net
            .execute_plugin_http("inst", 1, req, CancellationToken::new())
            .await;
        let resp1 = fut1.await.unwrap();
        assert_eq!(transport.calls.load(Ordering::SeqCst), 2);
        assert_eq!(resp1.data.unwrap()["attempt"], 0);
        assert_eq!(resp2.data.unwrap()["attempt"], 1);
    }

    #[tokio::test]
    async fn dynamic_egress_transport_reloads_routes_through_proxy_and_fails_closed() {
        use crate::storage::db::Db;
        use crate::storage::secrets::{SecretKind, SecretStore};
        use crate::workspace::service_config::{
            upsert_service_config_core, SecretAction, ServiceConfigUpsertRequest,
        };
        use http_body_util::Full;
        use hyper::service::service_fn;
        use hyper_util::rt::TokioIo;
        use std::sync::atomic::AtomicUsize;

        let dir_path = std::env::temp_dir().join(format!(
            "rex-net-dyn-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir_path).unwrap();
        let db = Db::open_in_dir(&dir_path).unwrap();
        let secrets = SecretStore::new_with_test_prefix(
            db.clone(),
            format!("RexTest-NetDyn-{}/v1/", uuid::Uuid::new_v4().simple()),
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy_port = listener.local_addr().unwrap().port();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_srv = hits.clone();
        let srv = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let hits_conn = hits_srv.clone();
                tokio::spawn(async move {
                    let svc = service_fn(move |req: hyper::Request<hyper::body::Incoming>| {
                        let hits_req = hits_conn.clone();
                        async move {
                            hits_req.fetch_add(1, Ordering::SeqCst);
                            assert_eq!(req.uri().host(), Some("fixture.invalid"));
                            assert_eq!(
                                req.headers()["proxy-authorization"],
                                "Basic ZGVtbzpmaXh0dXJl"
                            );
                            Ok::<_, std::convert::Infallible>(hyper::Response::new(Full::new(
                                bytes::Bytes::from_static(br#"{"ok":true}"#),
                            )))
                        }
                    });
                    let _ = hyper::server::conn::http1::Builder::new()
                        .keep_alive(false)
                        .serve_connection(TokioIo::new(stream), svc)
                        .await;
                });
            }
        });

        db.set_setting_raw("proxy.enabled".into(), "true".into(), None)
            .await
            .unwrap();
        upsert_service_config_core(
            &db,
            &secrets,
            ServiceConfigUpsertRequest {
                service_id: "proxy:ext".into(),
                service_kind: "reverse_proxy".into(),
                config: serde_json::json!({
                    "proxyUrl": format!("http://127.0.0.1:{proxy_port}"),
                    "username": "demo",
                    "enabled": true,
                    "applyToExternal": true
                }),
                secret_action: SecretAction::Set,
                secret_value: Some("fixture".into()),
                secondary_secret_action: None,
                secondary_secret_value: None,
                expected_rev: None,
            },
        )
        .await
        .unwrap();

        let net = RexNetService::with_store(db.clone(), secrets.clone()).unwrap();
        let dl = net
            .fetch_controlled_bytes(
                "http://fixture.invalid/hello",
                &BTreeMap::new(),
                Duration::from_secs(5),
                1024 * 1024,
                false,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(dl.status, 200);
        assert_eq!(dl.body, br#"{"ok":true}"#);
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // Fail-closed: delete the secret, invalidate, and verify outbound fails without hitting proxy/direct.
        let rows = crate::workspace::service_config::list_service_configs_db(
            &db,
            Some("reverse_proxy".into()),
        )
        .await
        .unwrap();
        let sref = rows[0].secret_ref.clone().unwrap();
        secrets.delete(&sref).await.unwrap();
        net.invalidate_external_proxy();

        let err = net
            .fetch_controlled_bytes(
                "http://fixture.invalid/fail-closed",
                &BTreeMap::new(),
                Duration::from_secs(5),
                1024 * 1024,
                false,
                CancellationToken::new(),
            )
            .await
            .unwrap_err();
        assert_ne!(err.code, "rexscript.http.connect");
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // Media transport stays direct (does NOT consult external proxy config even when broken/enabled).
        let media_err = net
            .fetch_controlled_media_stream(
                http::Method::GET,
                "http://fixture.invalid/video.mp4",
                &BTreeMap::new(),
                Duration::from_secs(3),
                CancellationToken::new(),
            )
            .await
            .unwrap_err();
        // Direct transport fails at DNS/connect, NOT at SecretStore proxy resolution!
        assert_ne!(media_err.code, "secrets.notFound");

        // Restore secret -> invalidate -> hot-reloads cleanly.
        let _ = secrets
            .put(
                SecretKind::ReverseProxyPassword,
                "restored",
                Zeroizing::new("fixture".into()),
                "test",
            )
            .await;
        upsert_service_config_core(
            &db,
            &secrets,
            ServiceConfigUpsertRequest {
                service_id: "proxy:ext".into(),
                service_kind: "reverse_proxy".into(),
                config: serde_json::json!({
                    "proxyUrl": format!("http://127.0.0.1:{proxy_port}"),
                    "username": "demo",
                    "enabled": true,
                    "applyToExternal": true
                }),
                secret_action: SecretAction::Set,
                secret_value: Some("fixture".into()),
                secondary_secret_action: None,
                secondary_secret_value: None,
                expected_rev: Some(1),
            },
        )
        .await
        .unwrap();
        net.invalidate_external_proxy();
        let dl2 = net
            .fetch_controlled_bytes(
                "http://fixture.invalid/after-reload",
                &BTreeMap::new(),
                Duration::from_secs(5),
                1024 * 1024,
                false,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(dl2.status, 200);
        assert_eq!(hits.load(Ordering::SeqCst), 2);

        srv.abort();
        db.close().await;
        let _ = std::fs::remove_dir_all(&dir_path);
    }
}
