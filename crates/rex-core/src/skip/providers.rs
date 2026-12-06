use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};
use tokio_util::sync::CancellationToken;
use url::Url;

use super::{CandidateSegment, ChapterInfo, ManualKey, ManualScope, PROVIDERS};
use crate::drivemby::{
    media_client::validate_emby_path_segment, models::ItemDto, DrivembyRegistry,
};
use crate::error::{now_unix_ms, AppError, AppResult};
use crate::rexscript::net::{ControlledDownload, RexNetService};
use crate::storage::db::{map_sqlite_err, Db};

pub const PROVIDER_TIMEOUT: Duration = Duration::from_secs(4);
pub const PROVIDER_BYTES: usize = 256 * 1024;
const HOUR_MS: i64 = 60 * 60 * 1000;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkipMediaContext {
    pub media_key: String,
    pub catalog_id: Option<String>,
    pub item_id: Option<String>,
    pub item_type: Option<String>,
    pub series_id: Option<String>,
    pub season_number: Option<i32>,
    pub episode_number: Option<i32>,
    pub tmdb_id: Option<String>,
    pub imdb_id: Option<String>,
}

pub fn manual_scope(ctx: &SkipMediaContext) -> ManualScope {
    let episode_key = ManualKey {
        catalog_id: ctx.catalog_id.clone(),
        media_key: ctx.media_key.clone(),
        season: ctx.season_number,
        episode: ctx.episode_number,
    };
    let season_key = ctx
        .series_id
        .as_ref()
        .zip(ctx.catalog_id.as_ref())
        .zip(ctx.season_number)
        .map(|((series, catalog), season)| ManualKey {
            catalog_id: Some(catalog.clone()),
            media_key: format!("drivemby:{catalog}:series:{series}"),
            season: Some(season),
            episode: None,
        });
    let legacy_key = ctx.episode_number.map(|_| ManualKey {
        episode: None,
        ..episode_key.clone()
    });
    ManualScope {
        episode_key,
        season_key,
        legacy_key,
    }
}

pub fn chapter_segments(
    chapters: &[ChapterInfo],
    duration: f64,
    item: Option<&ItemDto>,
) -> Vec<CandidateSegment> {
    let mut result = Vec::new();
    if let Some(item) = item {
        let mut chapters: Vec<_> = item
            .chapters
            .iter()
            .enumerate()
            .map(|(i, chapter)| {
                (
                    ChapterInfo {
                        id: i.to_string(),
                        title: chapter.name.clone().unwrap_or_default(),
                        start: chapter.start_position_ticks.as_secs_f64(),
                        end: None,
                    },
                    chapter.marker_type.clone(),
                )
            })
            .collect();
        chapters.sort_by(|(a, _), (b, _)| a.start.total_cmp(&b.start));
        result.extend(super::from_chapters(&chapters, duration));
    }
    let chapters: Vec<_> = chapters
        .iter()
        .cloned()
        .map(|chapter| (chapter, None))
        .collect();
    result.extend(super::from_chapters(&chapters, duration));
    result
}

fn third_party_url(provider: &str, context: &SkipMediaContext) -> Option<Url> {
    let endpoint = match provider {
        "theintrodb" => "https://api.theintrodb.org/v1/media",
        "introdb" => "https://api.introdb.app/segments",
        "publicmetadb" => "https://publicmetadb.com/api/external/skips",
        _ => return None,
    };
    let tmdb = context
        .tmdb_id
        .as_deref()
        .filter(|s| !s.is_empty() && s.len() < 20 && s.bytes().all(|b| b.is_ascii_digit()));
    let imdb = context.imdb_id.as_deref().filter(|s| {
        s.strip_prefix("tt").is_some_and(|id| {
            !id.is_empty() && id.len() < 20 && id.bytes().all(|b| b.is_ascii_digit())
        })
    });
    let media_type = match context.item_type.as_deref() {
        Some("Episode") => "tv",
        Some("Movie") => "movie",
        _ => return None,
    };
    let mut url = Url::parse(endpoint).ok()?;
    {
        let mut query = url.query_pairs_mut();
        match provider {
            "theintrodb" => {
                query
                    .append_pair("tmdb_id", tmdb?)
                    .append_pair("type", media_type);
            }
            "introdb" => {
                if let Some(imdb) = imdb {
                    query.append_pair("imdb_id", imdb);
                } else {
                    query.append_pair("tmdb_id", tmdb?);
                }
            }
            "publicmetadb" => {
                if let Some(tmdb) = tmdb {
                    query.append_pair("tmdbId", tmdb);
                } else {
                    query.append_pair("imdbId", imdb?);
                }
                query.append_pair("type", media_type);
            }
            _ => return None,
        }
        if media_type == "tv" {
            query
                .append_pair("season", &context.season_number?.to_string())
                .append_pair("episode", &context.episode_number?.to_string());
        }
    }
    Some(url)
}

pub async fn fetch_third_party(
    net: &RexNetService,
    url: &Url,
    cancel: CancellationToken,
) -> AppResult<ControlledDownload> {
    net.fetch_controlled_bytes(
        url.as_str(),
        &BTreeMap::new(),
        PROVIDER_TIMEOUT,
        PROVIDER_BYTES,
        true,
        cancel,
    )
    .await
}

pub async fn source_order(db: &Db) -> AppResult<Vec<String>> {
    let load = |key: &'static str| async move {
        Ok::<_, AppError>(
            db.get_setting_raw(key)
                .await?
                .map(|record| record.value)
                .unwrap_or(crate::storage::default_setting_value(key)?),
        )
    };
    let (order, enabled) = tokio::try_join!(
        load("player.skipSourcesOrder"),
        load("player.skipSourcesEnabled")
    )?;
    Ok(order
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|provider| {
            PROVIDERS.contains(provider) && enabled[*provider].as_bool().unwrap_or(false)
        })
        .map(str::to_owned)
        .collect())
}

pub async fn remote_segments(
    db: &Db,
    registry: &DrivembyRegistry,
    net: &RexNetService,
    provider: &str,
    ctx: &SkipMediaContext,
    cancel: CancellationToken,
) -> AppResult<Vec<CandidateSegment>> {
    let url = if provider == "emby" {
        if ctx.catalog_id.is_none() || ctx.item_id.is_none() {
            return Ok(Vec::new());
        }
        None
    } else {
        let Some(url) = third_party_url(provider, ctx) else {
            return Ok(Vec::new());
        };
        Some(url)
    };
    let cache_key = format!(
        "{provider}:{}:{}",
        ctx.media_key,
        url.as_ref().map(Url::as_str).unwrap_or_default()
    );
    let lookup = cache_key.clone();
    let cached = db
        .cache_read(move |conn| {
            let result = conn.query_row(
            "SELECT payload_json FROM skip_provider_cache WHERE cache_key = ?1 AND expires_at > ?2",
            rusqlite::params![lookup, now_unix_ms()], |row| row.get::<_, String>(0),
        );
            use rusqlite::OptionalExtension;
            result.optional().map_err(map_sqlite_err)
        })
        .await?;
    if let Some(cached) = cached {
        if let Ok(segments) = serde_json::from_str(&cached) {
            return Ok(segments);
        }
    }
    let (status, body) = if let Some(url) = url {
        let result = fetch_third_party(net, &url, cancel.clone()).await?;
        (result.status, result.body)
    } else {
        let catalog_id = ctx
            .catalog_id
            .as_deref()
            .ok_or_else(|| AppError::invalid_arg("Missing Emby segment item identity"))?;
        let item_id = ctx
            .item_id
            .as_deref()
            .ok_or_else(|| AppError::invalid_arg("Missing Emby segment item identity"))?;
        validate_emby_path_segment("item_id", item_id)?;
        let session = registry.require_session(catalog_id).await?;
        let mut response = session
            .send_authed(
                reqwest::Method::GET,
                &format!("/MediaSegments/{item_id}"),
                &[],
                None,
                Some(PROVIDER_TIMEOUT),
            )
            .await?;
        let status = response.status().as_u16();
        let mut body = Vec::new();
        if status == 200 {
            while let Some(chunk) = response.chunk().await.map_err(|_| {
                AppError::retryable(
                    "skip.networkFailed",
                    "Could not read segment provider response",
                )
            })? {
                if body.len() + chunk.len() > PROVIDER_BYTES {
                    return Err(AppError::non_retryable(
                        "skip.invalidResponse",
                        "Skip provider response is too large",
                    ));
                }
                body.extend_from_slice(&chunk);
            }
        }
        (status, body)
    };
    let segments = match status {
        200 => super::parse_provider_payload(provider, &body)?,
        404 => Vec::new(),
        405 | 501 if provider == "emby" => Vec::new(),
        _ => return Ok(Vec::new()),
    };
    if !cancel.is_cancelled() {
        let ttl = if provider == "emby" {
            if segments.is_empty() {
                HOUR_MS / 2
            } else {
                6 * HOUR_MS
            }
        } else if segments.is_empty() {
            6 * HOUR_MS
        } else {
            24 * HOUR_MS
        };
        let media_key = ctx.media_key.clone();
        let provider = provider.to_string();
        let payload = serde_json::to_string(&segments)
            .map_err(|_| AppError::internal("Could not encode provider segments"))?;
        let _ = db.cache_write(move |tx| {
            let now = now_unix_ms();
            tx.execute("DELETE FROM skip_provider_cache WHERE expires_at <= ?1", [now]).map_err(map_sqlite_err)?;
            tx.execute(
                "INSERT INTO skip_provider_cache (cache_key, provider, media_key, payload_json, stored_at, expires_at)
                 VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT(cache_key) DO UPDATE SET
                 payload_json = excluded.payload_json, stored_at = excluded.stored_at, expires_at = excluded.expires_at",
                rusqlite::params![cache_key, provider, media_key, payload, now, now + ttl],
            ).map_err(map_sqlite_err)?;
            Ok(())
        }).await;
    }
    Ok(segments)
}
