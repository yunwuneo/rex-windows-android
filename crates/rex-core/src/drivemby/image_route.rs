use crate::drivemby::media_client::{parse_rex_img_uri, validate_emby_path_segment};
use crate::error::{AppError, AppResult};

/// Parsed `rex-img://` custom protocol routes (§3.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RexImgRoute {
    Avatar {
        env_id: String,
        version: Option<String>,
    },
    External {
        url: String,
    },
    Trickplay {
        catalog_id: String,
        item_id: String,
        width: u32,
        tile_index: u32,
        media_source_id: Option<String>,
    },
    Catalog {
        catalog_id: String,
        item_id: String,
        image_type: String,
        index: u32,
        tag: Option<String>,
    },
}

/// Parse `rex-img://` (and Windows WebView2's `http(s)://rex-img.localhost/...`) into typed routes.
pub fn parse_rex_img_route(raw: &str) -> AppResult<RexImgRoute> {
    let url = url::Url::parse(raw)
        .map_err(|e| AppError::invalid_arg(format!("Invalid rex-img URI: {e}")))?;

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

    // Route 1: rex-img://localhost/avatar/{envId}?v={rev}
    if segs.len() == 2 && segs[0] == "avatar" {
        let env_id = segs[1].clone();
        validate_emby_path_segment("environment_id", &env_id)?;
        let version = url
            .query_pairs()
            .find(|(k, _)| k == "v")
            .map(|(_, v)| v.into_owned())
            .filter(|s| !s.is_empty());
        return Ok(RexImgRoute::Avatar { env_id, version });
    }

    // Route 2: rex-img://localhost/ext?url={encodedHttpsUrl}
    if segs.len() == 1 && segs[0] == "ext" {
        let ext_url = url
            .query_pairs()
            .find(|(k, _)| k == "url")
            .map(|(_, v)| v.into_owned())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| {
                AppError::invalid_arg("Missing 'url' query parameter for rex-img ext")
            })?;
        return Ok(RexImgRoute::External { url: ext_url });
    }

    if segs.first().is_some_and(|segment| segment == "trickplay") && segs.len() == 5 {
        let [_, catalog_id, item_id, width, tile_index] = segs.as_slice() else {
            unreachable!()
        };
        validate_emby_path_segment("catalog_id", catalog_id)?;
        validate_emby_path_segment("item_id", item_id)?;
        let width = width
            .parse::<u32>()
            .ok()
            .filter(|n| (64..=1920).contains(n))
            .ok_or_else(|| AppError::invalid_arg("Invalid Trickplay width"))?;
        let tile_index = tile_index
            .parse::<u32>()
            .ok()
            .filter(|n| *n <= 10_000)
            .ok_or_else(|| AppError::invalid_arg("Invalid Trickplay tile index"))?;
        let mut media_source_id = None;
        for (key, value) in url.query_pairs() {
            if key != "msid" || media_source_id.is_some() {
                return Err(AppError::invalid_arg("Invalid Trickplay query"));
            }
            validate_emby_path_segment("media_source_id", &value)?;
            media_source_id = Some(value.into_owned());
        }
        return Ok(RexImgRoute::Trickplay {
            catalog_id: catalog_id.clone(),
            item_id: item_id.clone(),
            width,
            tile_index,
            media_source_id,
        });
    }

    // Route 3: Existing Drivemby catalog image proxy
    let (catalog_id, item_id, image_type, index, tag) = parse_rex_img_uri(raw)?;
    Ok(RexImgRoute::Catalog {
        catalog_id,
        item_id,
        image_type,
        index,
        tag,
    })
}

pub fn sanitize_image_content_type(raw: &str) -> String {
    let trimmed = raw.trim();
    let media_type = trimmed
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let allowed = matches!(
        media_type.as_str(),
        "image/jpeg"
            | "image/png"
            | "image/webp"
            | "image/gif"
            | "image/avif"
            | "image/bmp"
            | "image/x-icon"
    );
    if allowed && http::HeaderValue::from_str(trimmed).is_ok() {
        trimmed.to_string()
    } else {
        "image/jpeg".to_string()
    }
}
