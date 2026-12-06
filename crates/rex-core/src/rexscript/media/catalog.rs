//! HTTP transport for authenticated Emby playback leases.

use super::{
    derive_child_headers, AppError, AppResult, BTreeMap, CancellationToken, Duration, Method, Url,
    MAX_SUBTITLE_DOWNLOAD_BYTES,
};
use crate::rexscript::net::{
    is_credential_header, same_origin, validate_egress_url, ControlledMediaStream,
    ValidatedDnsResolver,
};
use reqwest::{header::HeaderMap, Client, ClientBuilder};
use std::{net::SocketAddr, sync::Arc};
use tokio::{
    net::lookup_host,
    sync::{mpsc, OnceCell},
};

/// Only the configured and authenticated catalog origin may use private addresses or cleartext.
pub struct CatalogMediaPolicy {
    catalog: Url,
    allow_http: bool,
    pinned_client: OnceCell<Client>,
    public_client: Client,
}

impl CatalogMediaPolicy {
    pub fn new(catalog: Url, allow_http: bool) -> AppResult<Arc<Self>> {
        let public_client = client_builder()
            .dns_resolver(Arc::new(ValidatedDnsResolver))
            .build()
            .map_err(|_| proxy_error("Could not initialize the media client"))?;
        Ok(Arc::new(Self {
            catalog,
            allow_http,
            pinned_client: OnceCell::new(),
            public_client,
        }))
    }

    pub(super) fn is_same_origin(&self, url: &Url) -> bool {
        same_origin(&self.catalog, url)
    }

    pub(super) fn validate_target(&self, url: &Url, crossed_origin: bool) -> AppResult<()> {
        if !url.username().is_empty() || url.password().is_some() || url.host().is_none() {
            return Err(proxy_error("Invalid catalog media URL"));
        }
        if !crossed_origin
            && same_origin(&self.catalog, url)
            && (url.scheme() == "https" || self.allow_http && url.scheme() == "http")
        {
            Ok(())
        } else {
            validate_egress_url(url.as_str(), true).map(|_| ())
        }
    }

    async fn client(&self, url: &Url, crossed_origin: bool) -> AppResult<&Client> {
        if crossed_origin || !same_origin(&self.catalog, url) {
            return Ok(&self.public_client);
        }
        self.pinned_client
            .get_or_try_init(|| async {
                let port = self
                    .catalog
                    .port_or_known_default()
                    .ok_or_else(|| proxy_error("Invalid catalog port"))?;
                let builder = match self.catalog.host() {
                    Some(url::Host::Domain(host)) => {
                        let addresses: Vec<SocketAddr> = tokio::time::timeout(
                            Duration::from_secs(10),
                            lookup_host((host, port)),
                        )
                        .await
                        .map_err(|_| proxy_error("Catalog DNS lookup timed out"))?
                        .map_err(|_| proxy_error("Could not resolve the catalog host"))?
                        .collect();
                        if addresses.is_empty() {
                            return Err(proxy_error("Catalog DNS returned no addresses"));
                        }
                        client_builder().resolve_to_addrs(host, &addresses)
                    }
                    Some(_) => client_builder(),
                    None => return Err(proxy_error("Invalid catalog host")),
                };
                builder
                    .build()
                    .map_err(|_| proxy_error("Could not initialize the catalog client"))
            })
            .await
    }

    async fn request(
        &self,
        method: Method,
        source: &Url,
        fixed_headers: &BTreeMap<String, String>,
    ) -> AppResult<(reqwest::Response, bool)> {
        let mut url = source.clone();
        let mut crossed_origin = !same_origin(&self.catalog, source);
        let mut headers = fixed_headers.clone();
        let credentialed = headers.keys().any(|name| is_credential_header(name));
        for hop in 0..=5 {
            self.validate_target(&url, crossed_origin)?;
            let mut wire = HeaderMap::new();
            for (name, value) in &headers {
                let name = reqwest::header::HeaderName::from_bytes(name.as_bytes())
                    .map_err(|_| proxy_error("Invalid media request header"))?;
                if matches!(
                    name.as_str(),
                    "accept-encoding"
                        | "host"
                        | "connection"
                        | "content-length"
                        | "transfer-encoding"
                        | "upgrade"
                        | "te"
                        | "trailer"
                        | "proxy-authorization"
                ) {
                    continue;
                }
                let value = reqwest::header::HeaderValue::from_str(value)
                    .map_err(|_| proxy_error("Invalid media request header value"))?;
                wire.insert(name, value);
            }
            wire.insert(
                reqwest::header::ACCEPT_ENCODING,
                reqwest::header::HeaderValue::from_static("identity"),
            );
            let response = self
                .client(&url, crossed_origin)
                .await?
                .request(method.clone(), url.clone())
                .headers(wire)
                .send()
                .await
                .map_err(|_| proxy_error("Catalog media request failed"))?;
            let location = response.headers().get(reqwest::header::LOCATION);
            if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308)
                || location.is_none()
            {
                return Ok((response, crossed_origin));
            }
            if hop == 5 {
                return Err(proxy_error("Catalog media redirect limit exceeded"));
            }
            let next = location
                .and_then(|value| value.to_str().ok())
                .and_then(|value| url.join(value).ok())
                .ok_or_else(|| proxy_error("Invalid catalog media redirect"))?;
            if credentialed && url.scheme() == "https" && next.scheme() == "http" {
                return Err(proxy_error(
                    "Credentialed media cannot redirect to cleartext",
                ));
            }
            crossed_origin |= !same_origin(&url, &next);
            headers = derive_child_headers(&url, &next, &headers);
            url = next;
        }
        unreachable!()
    }

    pub(super) async fn fetch(
        &self,
        method: Method,
        source: &Url,
        headers: &BTreeMap<String, String>,
        subtitle: bool,
        cancel: CancellationToken,
    ) -> AppResult<ControlledMediaStream> {
        let (mut response, crossed_origin) = tokio::select! {
            _ = cancel.cancelled() => return Err(proxy_error("Media lease expired")),
            result = self.request(method.clone(), source, headers) => result?,
        };
        if subtitle
            && (response
                .content_length()
                .is_some_and(|length| length > MAX_SUBTITLE_DOWNLOAD_BYTES as u64)
                || response
                    .headers()
                    .get_all(reqwest::header::CONTENT_ENCODING)
                    .iter()
                    .any(|v| !v.to_str().is_ok_and(|s| s.trim().eq_ignore_ascii_case("identity"))))
        {
            return Err(proxy_error(
                "External subtitle exceeds the supported response limits",
            ));
        }
        let status = response.status().as_u16();
        let final_url = response.url().clone();
        let mut response_headers: Vec<_> = response
            .headers()
            .iter()
            .filter_map(|(k, v)| Some((k.to_string(), v.to_str().ok()?.to_owned())))
            .collect();
        if subtitle {
            let mime = crate::sources::smb::content_type_for_filename(source.path());
            if mime != "application/octet-stream"
                && !response_headers.iter().any(|(k, _)| k == "content-type")
            {
                response_headers.push(("content-type".into(), mime.into()));
            }
        }
        let (tx, body_rx) = mpsc::channel(4);
        if method != Method::HEAD {
            tokio::spawn(async move {
                let mut size = 0usize;
                loop {
                    let chunk = tokio::select! {
                        _ = cancel.cancelled() => break,
                        _ = tx.closed() => break,
                        chunk = response.chunk() => chunk,
                    };
                    let result = match chunk {
                        Ok(Some(bytes)) => {
                            if subtitle {
                                size = size.saturating_add(bytes.len());
                                if size > MAX_SUBTITLE_DOWNLOAD_BYTES {
                                    let _ = tx
                                        .send(Err(proxy_error("External subtitle is too large")))
                                        .await;
                                    break;
                                }
                            }
                            Ok(bytes)
                        }
                        Ok(None) => break,
                        Err(_) => Err(proxy_error("Catalog media stream interrupted")),
                    };
                    let failed = result.is_err();
                    if tx.send(result).await.is_err() || failed {
                        break;
                    }
                }
            });
        }
        Ok(ControlledMediaStream {
            status,
            headers: response_headers,
            final_url,
            crossed_origin,
            body_rx,
        })
    }
}

fn client_builder() -> ClientBuilder {
    crate::http_client::builder()
        .no_proxy()
        .no_gzip()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
}

fn proxy_error(message: &str) -> AppError {
    AppError::non_retryable("playback.mediaProxy", message)
}

pub(super) fn subtitle_extension(url: &Url) -> &'static str {
    let path = url.path().to_ascii_lowercase();
    ["srt", "ass", "ssa", "vtt", "sub", "sup", "idx"]
        .into_iter()
        .find(|extension| {
            path.rsplit_once('.')
                .is_some_and(|(_, ext)| ext == *extension)
        })
        .unwrap_or("bin")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rexscript::media::PluginMediaProxy;
    use crate::rexscript::net::RexNetService;
    use bytes::Bytes;
    use http::{Response, StatusCode};
    use http_body_util::Full;
    use hyper::{server::conn::http1, service::service_fn};
    use hyper_util::rt::TokioIo;
    use std::convert::Infallible;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn catalog_leases_forward_same_origin_redirects_ranges_and_subtitles() {
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = Url::parse(&format!(
            "http://localhost:{}/",
            server.local_addr().unwrap().port()
        ))
        .unwrap();
        let upstream = tokio::spawn(async move {
            while let Ok((socket, _)) = server.accept().await {
                tokio::spawn(async move {
                    let service = service_fn(|req: http::Request<_>| async move {
                        assert_eq!(req.headers().get("x-emby-token").unwrap(), "fixture");
                        let response = match req.uri().path() {
                            "/start" => Response::builder()
                                .status(302)
                                .header("Location", "/stream.mp4")
                                .body(Full::new(Bytes::new())),
                            "/stream.mp4" => {
                                assert_eq!(req.headers().get("range").unwrap(), "bytes=2-4");
                                Response::builder()
                                    .status(206)
                                    .header("Content-Type", "video/mp4")
                                    .header("Content-Range", "bytes 2-4/8")
                                    .header("Content-Length", "3")
                                    .body(Full::new(Bytes::from_static(b"abc")))
                            }
                            "/en.srt" => Response::builder()
                                .header("Content-Type", "application/x-subrip")
                                .body(Full::new(Bytes::from_static(
                                    b"1\n00:00:01,000 --> 00:00:02,000\nSubtitle\n",
                                ))),
                            "/styled.ass" => Response::builder()
                                .header("Content-Type", "text/x-ssa; charset=utf-8")
                                .body(Full::new(Bytes::from_static(
                                    b"[Script Info]\n; Script generated by Aegisub\n; http://www.aegisub.org/\nTitle: Demo\n",
                                ))),
                            "/web.vtt" => Response::builder()
                                .header("Content-Type", "text/vtt")
                                .header("Content-Encoding", "IDENTITY")
                                .body(Full::new(Bytes::from_static(
                                    b"WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nSee https://example.com/notes\n",
                                ))),
                            "/fake-sub.html" => Response::builder()
                                .header("Content-Type", "text/html")
                                .body(Full::new(Bytes::from_static(b"<html><body>nope</body></html>"))),
                            "/blocked" => Response::builder()
                                .status(302)
                                .header("Location", "https://127.0.0.1/private")
                                .body(Full::new(Bytes::new())),
                            _ => panic!("unexpected upstream path"),
                        }
                        .unwrap();
                        Ok::<_, Infallible>(response)
                    });
                    let _ = http1::Builder::new()
                        .serve_connection(TokioIo::new(socket), service)
                        .await;
                });
            }
        });
        let proxy = PluginMediaProxy::new(Arc::new(RexNetService::new().unwrap()));
        let policy = CatalogMediaPolicy::new(base.clone(), true).unwrap();
        let headers = BTreeMap::from([("X-Emby-Token".to_owned(), "fixture".to_owned())]);
        let video = proxy
            .mint_catalog_lease(
                base.join("start").unwrap(),
                headers.clone(),
                1,
                policy.clone(),
                false,
            )
            .await
            .unwrap();
        let subtitle = proxy
            .mint_catalog_lease(
                base.join("en.srt").unwrap(),
                headers.clone(),
                1,
                policy.clone(),
                true,
            )
            .await
            .unwrap();
        let ass_subtitle = proxy
            .mint_catalog_lease(
                base.join("styled.ass").unwrap(),
                headers.clone(),
                1,
                policy.clone(),
                true,
            )
            .await
            .unwrap();
        let vtt_subtitle = proxy
            .mint_catalog_lease(
                base.join("web.vtt").unwrap(),
                headers.clone(),
                1,
                policy.clone(),
                true,
            )
            .await
            .unwrap();
        let fake_subtitle = proxy
            .mint_catalog_lease(
                base.join("fake-sub.html").unwrap(),
                headers.clone(),
                1,
                policy.clone(),
                true,
            )
            .await
            .unwrap();
        let blocked = proxy
            .mint_catalog_lease(base.join("blocked").unwrap(), headers, 1, policy, false)
            .await
            .unwrap();
        assert_eq!(
            Url::parse(&video)
                .unwrap()
                .path()
                .split('/')
                .nth(3)
                .unwrap()
                .len(),
            43
        );
        assert!(subtitle.ends_with(".srt"));
        let client = crate::http_client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        for (name, header) in [
            ("Host", "localhost"),
            ("Origin", "https://test.example"),
            ("Sec-Fetch-Site", "none"),
        ] {
            assert_eq!(
                client
                    .get(&video)
                    .header(name, header)
                    .send()
                    .await
                    .unwrap()
                    .status(),
                StatusCode::FORBIDDEN
            );
        }
        let res = client
            .get(&video)
            .header("Range", "bytes=2-4")
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(res.headers()["content-range"], "bytes 2-4/8");
        assert_eq!(res.headers()["cache-control"], "no-store");
        assert_eq!(res.text().await.unwrap(), "abc");
        assert!(client
            .get(&subtitle)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap()
            .contains("Subtitle"));
        let ass_res = client.get(&ass_subtitle).send().await.unwrap();
        assert_eq!(ass_res.status(), StatusCode::OK);
        assert!(ass_res.text().await.unwrap().contains("aegisub.org"));
        let vtt_res = client.get(&vtt_subtitle).send().await.unwrap();
        assert_eq!(vtt_res.status(), StatusCode::OK);
        assert!(vtt_res.text().await.unwrap().contains("WEBVTT"));
        assert_eq!(
            client.get(&fake_subtitle).send().await.unwrap().status(),
            StatusCode::BAD_GATEWAY
        );
        assert_eq!(
            client.get(&blocked).send().await.unwrap().status(),
            StatusCode::BAD_GATEWAY
        );
        proxy.revoke_generation(1);
        assert_eq!(
            client.get(&video).send().await.unwrap().status(),
            StatusCode::NOT_FOUND
        );
        proxy.shutdown();
        upstream.abort();
    }

    #[test]
    fn allows_cleartext_only_on_the_configured_catalog_origin() {
        let base = Url::parse("http://192.168.0.2:8096/emby").unwrap();
        let allowed = CatalogMediaPolicy::new(base.clone(), true).unwrap();
        let denied = CatalogMediaPolicy::new(base.clone(), false).unwrap();
        assert!(allowed
            .validate_target(&base.join("/video.mp4").unwrap(), false)
            .is_ok());
        assert!(allowed
            .validate_target(&base.join("/video.mp4").unwrap(), true)
            .is_err());
        assert!(denied.validate_target(&base, false).is_err());
        for raw in [
            "http://192.168.0.2:9096/video.mp4",
            "https://192.168.0.2:8096/video.mp4",
            "http://192.168.0.3:8096/video.mp4",
        ] {
            assert!(allowed
                .validate_target(&Url::parse(raw).unwrap(), false)
                .is_err());
        }
    }
}
