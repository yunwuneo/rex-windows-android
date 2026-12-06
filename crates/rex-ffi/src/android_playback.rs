use super::{encode, CoreState, FfiResult, RexCoreHandle};
use rex_core::{
    drivemby::models::{classify_media_source, ClassifiedMediaSource},
    error::{AppError, AppResult, Ticks},
    rexscript::{
        media::{CatalogMediaPolicy, PluginMediaProxy},
        net::{same_origin, validate_egress_url},
    },
    sources::smb::SmbUrl,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write;
use url::Url;
use zeroize::Zeroizing;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PlaybackTarget {
    media_source_id: String,
    play_session_id: Option<String>,
    uri: String,
    headers: BTreeMap<String, String>,
    subtitles: Vec<String>,
    allow_http: bool,
    allow_private_source: bool,
    run_time_ticks: Option<Ticks>,
    subtitle_failures: usize,
}

#[uniffi::export]
impl RexCoreHandle {
    pub async fn drivemby_resolve_playback(
        &self,
        catalog_id: String,
        item_id: String,
        media_source_id: Option<String>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let (target, _, _, _) =
                resolve_target(&state, &catalog_id, &item_id, media_source_id).await?;
            encode(target)
        })
        .await
    }

    /// The client supplies only catalog/item/source identifiers. Upstream URLs and credentials are
    /// resolved again from the authenticated catalog and stay bound to this generation's leases.
    pub async fn drivemby_open_playback_proxy(
        &self,
        catalog_id: String,
        item_id: String,
        media_source_id: Option<String>,
        generation: u64,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let (mut target, base, catalog_token, allow_http) =
                resolve_target(&state, &catalog_id, &item_id, media_source_id).await?;
            let video = Url::parse(&target.uri)
                .ok()
                .filter(|url| matches!(url.scheme(), "http" | "https"))
                .ok_or_else(|| AppError::invalid_arg("The catalog source is not HTTP media"))?;
            let policy = CatalogMediaPolicy::new(base.clone(), allow_http)?;
            let proxy = state.hub.media_proxy();
            let mut rollback = RevokeOnDrop {
                proxy,
                generation,
                committed: false,
            };
            target.uri = proxy
                .mint_catalog_lease(
                    video.clone(),
                    target.headers.clone(),
                    generation,
                    policy.clone(),
                    false,
                )
                .await?;
            let mut subtitles = Vec::new();
            for subtitle in &target.subtitles {
                let Ok(url) = Url::parse(subtitle) else {
                    target.subtitle_failures += 1;
                    continue;
                };
                let headers =
                    subtitle_headers(&base, &video, &url, &target.headers, &catalog_token);
                match proxy
                    .mint_catalog_lease(url, headers, generation, policy.clone(), true)
                    .await
                {
                    Ok(lease) => subtitles.push(lease),
                    Err(_) => target.subtitle_failures += 1,
                }
            }
            target.subtitles = subtitles;
            target.headers.clear();
            target.allow_http = false;
            target.allow_private_source = false;
            let result = encode(target)?;
            rollback.committed = true;
            Ok(result)
        })
        .await
    }

    pub async fn drivemby_release_playback_proxy(&self, generation: u64) -> FfiResult<()> {
        self.run_on_rt(move |state| async move {
            state.hub.media_proxy().revoke_generation(generation);
            Ok(())
        })
        .await
    }
}

struct RevokeOnDrop<'a> {
    proxy: &'a PluginMediaProxy,
    generation: u64,
    committed: bool,
}

impl Drop for RevokeOnDrop<'_> {
    fn drop(&mut self) {
        if !self.committed {
            self.proxy.revoke_generation(self.generation);
        }
    }
}

fn subtitle_headers(
    base: &Url,
    video: &Url,
    subtitle: &Url,
    headers: &BTreeMap<String, String>,
    catalog_token: &str,
) -> BTreeMap<String, String> {
    let mut result = if same_origin(video, subtitle) {
        headers.clone()
    } else {
        BTreeMap::new()
    };
    if same_origin(base, subtitle)
        && !result
            .keys()
            .any(|k| k.eq_ignore_ascii_case("x-emby-token"))
    {
        result.insert("X-Emby-Token".into(), catalog_token.to_owned());
    }
    result
}

async fn resolve_target(
    state: &CoreState,
    catalog_id: &str,
    item_id: &str,
    media_source_id: Option<String>,
) -> AppResult<(PlaybackTarget, Url, Zeroizing<String>, bool)> {
    let session = state.registry.require_session(catalog_id).await?;
    let (info, base) = session
        .get_playback_info_on_line(item_id, media_source_id.as_deref(), None)
        .await?;
    let selected = match &media_source_id {
        Some(id) => info.media_sources.iter().find(|source| &source.id == id),
        None => info.media_sources.first(),
    }
    .ok_or_else(|| {
        AppError::non_retryable(
            "playback.noMediaSources",
            "The requested playable media source is unavailable",
        )
    })?;
    let (_, token) = session.current_token();
    let allow_http = session.allow_http();
    let classified = classify_media_source(selected, &base, allow_http, Some(token.as_str()));
    let target = match classified {
        ClassifiedMediaSource::Http {
            source_id,
            url,
            headers,
            is_same_origin,
            external_subtitles,
            runtime_ticks,
            ..
        } => {
            if !is_same_origin {
                validate_egress_url(&url, true)?;
            }
            let total = external_subtitles.len();
            let subtitles: Vec<_> = external_subtitles
                .into_iter()
                .filter(|raw| {
                    Url::parse(raw).is_ok_and(|sub| {
                        sub.username().is_empty()
                            && sub.password().is_none()
                            && (same_origin(&sub, &base) || validate_egress_url(raw, true).is_ok())
                    })
                })
                .collect();
            PlaybackTarget {
                media_source_id: source_id,
                play_session_id: info.play_session_id,
                uri: url,
                headers: headers.into_iter().collect(),
                subtitle_failures: total - subtitles.len(),
                subtitles,
                allow_http: is_same_origin && allow_http,
                allow_private_source: is_same_origin,
                run_time_ticks: runtime_ticks.map(Ticks),
            }
        }
        ClassifiedMediaSource::Smb {
            source_id,
            smb_url,
            external_subtitles,
            runtime_ticks,
            ..
        } => PlaybackTarget {
            media_source_id: source_id,
            play_session_id: info.play_session_id,
            uri: smb_uri(&smb_url),
            headers: BTreeMap::new(),
            subtitles: external_subtitles.iter().map(smb_uri).collect(),
            allow_http: false,
            allow_private_source: false,
            run_time_ticks: runtime_ticks.map(Ticks),
            subtitle_failures: 0,
        },
        ClassifiedMediaSource::Unsupported { .. } => {
            return Err(AppError::non_retryable(
                "playback.sourceUnsupported",
                "The selected media source is unsupported",
            ))
        }
    };
    Ok((target, base, token, allow_http))
}

fn smb_uri(url: &SmbUrl) -> String {
    let mut result = format!("smb://{}:{}", url.host_norm, url.port);
    for segment in std::iter::once(&url.share).chain(&url.segments) {
        result.push('/');
        for byte in segment.bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                result.push(char::from(byte));
            } else {
                let _ = write!(result, "%{byte:02X}");
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use rex_core::sources::smb::parse_smb_url;

    #[test]
    fn subtitle_auth_follows_the_catalog_and_source_origins() {
        let base = Url::parse("http://192.168.0.2:8096/emby").unwrap();
        let video = base.join("/video.mp4").unwrap();
        let subtitle = base.join("/subtitle.srt").unwrap();
        let public = Url::parse("https://cdn.example.com/subtitle.vtt").unwrap();
        let headers = BTreeMap::from([("X-Media-Header".into(), "source".into())]);
        let same = subtitle_headers(&base, &video, &subtitle, &headers, "catalog-token");
        assert_eq!(same["X-Emby-Token"], "catalog-token");
        assert_eq!(same["X-Media-Header"], "source");
        assert!(subtitle_headers(&base, &video, &public, &headers, "catalog-token").is_empty());
        assert_eq!(
            subtitle_headers(&base, &public, &subtitle, &headers, "catalog-token"),
            BTreeMap::from([("X-Emby-Token".into(), "catalog-token".into())])
        );
    }

    #[test]
    fn smb_uri_round_trips_authorized_components() {
        let original = parse_smb_url("smb://[fe80::1]:1445/Media/My%20Film/%E7%89%87.mkv").unwrap();
        let roundtrip = parse_smb_url(&smb_uri(&original)).unwrap();
        assert_eq!(roundtrip.host_norm, original.host_norm);
        assert_eq!(roundtrip.port, original.port);
        assert_eq!(roundtrip.share, original.share);
        assert_eq!(roundtrip.segments, original.segments);
    }
}
