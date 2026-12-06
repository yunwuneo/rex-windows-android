use tokio_util::sync::CancellationToken;

use super::{session::PlayerSessionContextDto, *};
use crate::player::PlayerPhase;
use crate::rexscript::manager::ScriptEngineHub;
use crate::skip::{
    self, providers, CandidateSegment, ManualChange, ManualScope, SkipAnchor, SkipKind, SkipScope,
    SkipSessionStateDto,
};

use providers::PROVIDER_TIMEOUT;

fn skip_context(ctx: &PlayerSessionContextDto) -> providers::SkipMediaContext {
    providers::SkipMediaContext {
        media_key: ctx.media_key.clone(),
        catalog_id: ctx.catalog_id.clone(),
        item_id: ctx.item_id.clone(),
        item_type: ctx.item_type.map(str::to_owned),
        series_id: ctx.series_id.clone(),
        season_number: ctx.season_number,
        episode_number: ctx.episode_number,
        tmdb_id: ctx.tmdb_id.clone(),
        imdb_id: ctx.imdb_id.clone(),
    }
}

fn manual_scope(ctx: &PlayerSessionContextDto) -> ManualScope {
    providers::manual_scope(&skip_context(ctx))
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
            providers::source_order(&self.inner.db),
            self.inner.db.list_manual_segments(manual_scope(&context)),
        )?;
        let mut fast: Vec<_> = manual_records.iter().map(CandidateSegment::from).collect();
        if order.iter().any(|source| source == "emby") {
            fast.extend(providers::chapter_segments(
                &snapshot.chapters,
                snapshot.duration,
                item.as_ref(),
            ));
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
        let app = self.app()?;
        let hub = app.state::<ScriptEngineHub>();
        providers::remote_segments(
            &self.inner.db,
            &self.inner.registry,
            hub.net(),
            provider,
            &skip_context(ctx),
            cancel,
        )
        .await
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
    use crate::rexscript::net::RexNetService;
    use crate::rexscript::net::{HopFuture, RawHttpTransport, SingleHopRequest, SingleHopResponse};
    use providers::{fetch_third_party, PROVIDER_BYTES};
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
