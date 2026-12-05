use std::collections::BTreeMap;

use serde_json::Value;
use tokio_util::sync::CancellationToken;

use super::{session::PlayerSessionContextDto, *};
use crate::drivemby::media_client::validate_emby_path_segment;
use crate::drivemby::models::ItemDto;
use crate::player::{ChapterInfo, PlayerPhase};
use crate::rexscript::manager::ScriptEngineHub;
use crate::rexscript::net::{ControlledDownload, RexNetService};
use crate::skip::{
    self, CandidateSegment, ManualChange, ManualKey, ManualScope, SkipAnchor, SkipKind, SkipScope,
    SkipSessionStateDto, PROVIDERS,
};

const PROVIDER_TIMEOUT: Duration = Duration::from_secs(4);
const PROVIDER_BYTES: usize = 256 * 1024;
const HOUR_MS: i64 = 60 * 60 * 1000;

fn manual_scope(ctx: &PlayerSessionContextDto) -> ManualScope {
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

fn chapter_segments(snapshot: &PlayerSnapshot, item: Option<&ItemDto>) -> Vec<CandidateSegment> {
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
        result.extend(skip::from_chapters(&chapters, snapshot.duration));
    }
    let chapters: Vec<_> = snapshot
        .chapters
        .iter()
        .cloned()
        .map(|chapter| (chapter, None))
        .collect();
    result.extend(skip::from_chapters(&chapters, snapshot.duration));
    result
}

fn third_party_url(provider: &str, context: &PlayerSessionContextDto) -> Option<Url> {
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
    let media_type = match context.item_type {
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

async fn fetch_third_party(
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

impl PlaybackCoordinator {
    pub fn refresh_skip_preferences(&self) {
        let coordinator = self.clone();
        tauri::async_runtime::spawn(async move {
            let generation = coordinator
                .inner
                .context
                .lock()
                .await
                .as_ref()
                .map(|c| c.dto.generation);
            if let Some(generation) = generation {
                coordinator.schedule_segments(generation, true);
            }
        });
    }

    pub(super) fn schedule_segments(&self, generation: u64, fetch_remote: bool) {
        let coordinator = self.clone();
        tauri::async_runtime::spawn(async move {
            let _ = coordinator.refresh_segments(generation, fetch_remote).await;
        });
    }

    async fn source_order(&self) -> AppResult<Vec<String>> {
        let load = |key: &'static str| async move {
            Ok::<_, AppError>(
                self.inner
                    .db
                    .get_setting_raw(key)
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

    async fn refresh_segments(
        &self,
        generation: u64,
        fetch_remote: bool,
    ) -> AppResult<SkipSessionStateDto> {
        let snapshot = self.snapshot(generation).await?;
        let (context, item, existing_remote, revision, cancel) = {
            let mut guard = self.inner.context.lock().await;
            let ctx = guard
                .as_mut()
                .filter(|c| c.dto.generation == generation && !c.cancel.is_cancelled())
                .ok_or_else(tuning::stale_generation)?;
            if fetch_remote {
                ctx.refresh_token.cancel();
                ctx.refresh_token = ctx.cancel.child_token();
                ctx.segment_refresh += 1;
            }
            (
                ctx.dto.clone(),
                ctx.item.clone(),
                ctx.remote_segments.clone(),
                ctx.segment_refresh,
                ctx.refresh_token.clone(),
            )
        };
        let (order, manual_records) = tokio::try_join!(
            self.source_order(),
            self.inner.db.list_manual_segments(manual_scope(&context)),
        )?;
        let mut fast: Vec<_> = manual_records.iter().map(CandidateSegment::from).collect();
        if order.iter().any(|source| source == "emby") {
            fast.extend(chapter_segments(&snapshot, item.as_ref()));
        }
        let mut combined = fast;
        combined.extend(existing_remote);
        let segments = skip::merge_segments(&combined, &order, snapshot.duration);
        {
            let guard = self.inner.context.lock().await;
            let valid = guard.as_ref().is_some_and(|ctx| {
                ctx.dto.generation == generation && ctx.segment_refresh == revision
            });
            if !valid || cancel.is_cancelled() {
                return Err(tuning::stale_generation());
            }
            self.set_segments(generation, segments.clone()).await;
        }
        if fetch_remote && snapshot.duration > 0.0 {
            let futures = order.iter().filter(|source| source.as_str() != "manual").map(|provider| {
                let coordinator = self.clone();
                let dto = context.clone();
                let cancel = cancel.child_token();
                let provider = provider.clone();
                async move {
                    tokio::select! {
                        _ = cancel.cancelled() => Vec::new(),
                        result = tokio::time::timeout(PROVIDER_TIMEOUT, coordinator.remote_segments(&provider, &dto, cancel.clone())) => {
                            result.ok().and_then(Result::ok).unwrap_or_default()
                        }
                    }
                }
            });
            let mut workers = tokio::task::JoinSet::new();
            for job in futures {
                workers.spawn(job);
            }
            let mut remote = Vec::new();
            while let Some(result) = workers.join_next().await {
                if let Ok(segments) = result {
                    remote.extend(segments);
                }
            }
            // A stale provider invocation cannot replace a newer session or refresh.
            if !cancel.is_cancelled() {
                {
                    let mut guard = self.inner.context.lock().await;
                    if let Some(ctx) = guard
                        .as_mut()
                        .filter(|c| c.dto.generation == generation && c.segment_refresh == revision)
                    {
                        ctx.remote_segments = remote;
                    }
                }
                self.schedule_segments(generation, false);
            }
        }
        Ok(SkipSessionStateDto {
            segments,
            manual_records,
        })
    }

    async fn remote_segments(
        &self,
        provider: &str,
        ctx: &PlayerSessionContextDto,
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
        let cached = self.inner.db.cache_read(move |conn| {
            let result = conn.query_row(
                "SELECT payload_json FROM skip_provider_cache WHERE cache_key = ?1 AND expires_at > ?2",
                rusqlite::params![lookup, now_unix_ms()], |row| row.get::<_, String>(0),
            );
            use rusqlite::OptionalExtension;
            result.optional().map_err(map_sqlite_err)
        }).await?;
        if let Some(cached) = cached {
            if let Ok(segments) = serde_json::from_str(&cached) {
                return Ok(segments);
            }
        }
        let (status, body) = if let Some(url) = url {
            let app = self.app()?;
            let hub = app.state::<ScriptEngineHub>();
            let result = fetch_third_party(hub.net(), &url, cancel.clone()).await?;
            (result.status, result.body)
        } else {
            let catalog_id = ctx.catalog_id.as_deref().ok_or_else(session::forbidden)?;
            let item_id = ctx.item_id.as_deref().ok_or_else(session::forbidden)?;
            validate_emby_path_segment("item_id", item_id)?;
            let session = self.inner.registry.require_session(catalog_id).await?;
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
            200 => skip::parse_provider_payload(provider, &body)?,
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
            let _ = self.inner.db.cache_write(move |tx| {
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
}

#[tauri::command]
pub async fn player_skip_list(
    window: WebviewWindow,
    coordinator: State<'_, PlaybackCoordinator>,
    expected_gen: u64,
) -> AppResult<SkipSessionStateDto> {
    require_window_label(&window, &["player"], "player_skip_list")?;
    coordinator.refresh_segments(expected_gen, false).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn player_skip_upsert_manual(
    window: WebviewWindow,
    coordinator: State<'_, PlaybackCoordinator>,
    expected_gen: u64,
    id: Option<String>,
    kind: SkipKind,
    anchor: SkipAnchor,
    start_sec: f64,
    end_sec: f64,
    scope: SkipScope,
    title: Option<String>,
) -> AppResult<SkipSessionStateDto> {
    require_window_label(&window, &["player"], "player_skip_upsert_manual")?;
    let sessions = coordinator.inner.sessions_by_gen.lock().await;
    if sessions.keys().copied().max() != Some(expected_gen) {
        return Err(tuning::stale_generation());
    }
    let ctx = coordinator.active_player_context(expected_gen).await?;
    let snapshot = coordinator.snapshot(expected_gen).await?;
    if matches!(snapshot.phase, PlayerPhase::Loading | PlayerPhase::Error)
        || !skip::resolve_interval(start_sec, end_sec, snapshot.duration, anchor)
            .is_some_and(|(start, end)| end - start >= 2.0)
    {
        return Err(AppError::invalid_arg(
            "The skip interval must be at least two seconds and within the media duration",
        ));
    }
    let keys = manual_scope(&ctx);
    let key = match scope {
        SkipScope::Episode => keys.episode_key.clone(),
        SkipScope::Season => keys.season_key.clone().ok_or_else(session::forbidden)?,
    };
    let title = title.map(|title| {
        title
            .trim()
            .chars()
            .filter(|ch| !ch.is_control())
            .take(160)
            .collect()
    });
    coordinator
        .inner
        .db
        .upsert_manual_segment(
            keys,
            key,
            ManualChange {
                id,
                kind,
                anchor,
                start: start_sec,
                end: end_sec,
                title,
            },
        )
        .await?;
    drop(sessions);
    coordinator.refresh_segments(expected_gen, false).await
}

#[tauri::command]
pub async fn player_skip_delete_manual(
    window: WebviewWindow,
    coordinator: State<'_, PlaybackCoordinator>,
    expected_gen: u64,
    segment_id: String,
) -> AppResult<SkipSessionStateDto> {
    require_window_label(&window, &["player"], "player_skip_delete_manual")?;
    let sessions = coordinator.inner.sessions_by_gen.lock().await;
    if sessions.keys().copied().max() != Some(expected_gen) {
        return Err(tuning::stale_generation());
    }
    let ctx = coordinator.active_player_context(expected_gen).await?;
    coordinator
        .inner
        .db
        .delete_manual_segment(manual_scope(&ctx), segment_id)
        .await?;
    drop(sessions);
    coordinator.refresh_segments(expected_gen, false).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rexscript::net::{HopFuture, RawHttpTransport, SingleHopRequest, SingleHopResponse};
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct MockSkipTransport {
        calls: Arc<AtomicUsize>,
        path: &'static str,
    }

    impl RawHttpTransport for MockSkipTransport {
        fn execute_hop(&self, req: SingleHopRequest, _: CancellationToken) -> HopFuture {
            assert!(req.timeout <= PROVIDER_TIMEOUT);
            assert!(req
                .headers
                .iter()
                .all(|(name, _)| name.eq_ignore_ascii_case("user-agent")));
            self.calls.fetch_add(1, Ordering::SeqCst);
            let path = self.path;
            Box::pin(async move {
                if path == "timeout" {
                    return Err(AppError::retryable(
                        "rexscript.http.timeout",
                        "Mock provider timed out",
                    ));
                }
                let (status, body) = if path == "oversize" {
                    (200, vec![0; PROVIDER_BYTES + 1])
                } else {
                    (404, Vec::new())
                };
                Ok(SingleHopResponse {
                    status,
                    headers: Vec::new(),
                    body,
                })
            })
        }
    }

    #[tokio::test]
    async fn provider_egress_has_no_credentials_and_bounds_timeout_and_body() {
        let calls = Arc::new(AtomicUsize::new(0));
        let net = |path| {
            RexNetService::with_transport(Arc::new(MockSkipTransport {
                calls: calls.clone(),
                path,
            }))
        };
        assert!(fetch_third_party(
            &net("empty"),
            &Url::parse("https://127.0.0.1/").unwrap(),
            CancellationToken::new()
        )
        .await
        .is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let trusted = Url::parse("https://api.theintrodb.org/v1/media?tmdb_id=42").unwrap();
        assert_eq!(
            fetch_third_party(&net("empty"), &trusted, CancellationToken::new())
                .await
                .unwrap()
                .status,
            404
        );
        assert!(
            matches!(fetch_third_party(&net("timeout"), &trusted, CancellationToken::new()).await,
            Err(error) if error.code == "rexscript.http.timeout")
        );
        assert!(
            matches!(fetch_third_party(&net("oversize"), &trusted, CancellationToken::new()).await,
            Err(error) if error.code == "rexscript.http.decodeFailed")
        );
    }
}
