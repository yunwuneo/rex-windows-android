//! Durable outbox for Drivemby playback reports and library mutations.
//!
//! Rules enforced per `docs/reviews/phase1-arch-review.md` §4.4:
//! - Multiple `progress` updates for the same playback session coalesce into the latest row (`dedupe_key`).
//! - Strict per-`(catalog_id, item_id)` FIFO ordering: later items for the same media never jump ahead
//!   of an earlier undelivered mutation.
//! - Exponential backoff capped at 24 hours on retryable failures.
//! - Non-401 4xx errors drop the outbox item with a warning log.
//! - Catalogs in sticky `PasswordInvalid` pause delivery without dropping queued items.
//! - Best-effort bounded `flush_stopped_best_effort` for graceful exit (B9, <= 1.5s).

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use crate::events::EventSink;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, Notify};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};
use uuid::Uuid;

use crate::drivemby::media_client::{PlaybackReportPayload, SessionAuthState};
use crate::drivemby::models::UserDataDto;
use crate::drivemby::DrivembyRegistry;
use crate::error::{now_unix_ms, AppError, AppResult};
use crate::storage::db::{map_sqlite_err, Db, SyncOutboxRow};

const BASE_BACKOFF_MS: i64 = 5_000;
const MAX_BACKOFF_MS: i64 = 24 * 60 * 60 * 1_000;
const POLL_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserDataChangedEvent {
    pub catalog_id: String,
    pub item_id: String,
    pub user_data: Option<UserDataDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutboxPlaybackPayload {
    pub play_session_id: String,
    pub media_source_id: Option<String>,
    pub position_ticks: i64,
    pub is_paused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutboxBoolPayload {
    pub value: bool,
}

/// Insert or coalesce an entry into `sync_outbox` inside an existing SQLite write transaction.
pub fn enqueue_outbox_in_tx(
    tx: &rusqlite::Transaction<'_>,
    dedupe_key: &str,
    catalog_id: &str,
    kind: &str,
    item_id: &str,
    payload_json: &str,
) -> AppResult<()> {
    let id = Uuid::new_v4().to_string();
    let now = now_unix_ms();
    tx.execute(
        "INSERT INTO sync_outbox (
            id, dedupe_key, catalog_id, kind, item_id, payload_json, attempts, next_attempt_at, last_error, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, NULL, ?7)
         ON CONFLICT(dedupe_key) DO UPDATE SET
            id = excluded.id,
            payload_json = excluded.payload_json,
            next_attempt_at = excluded.next_attempt_at,
            attempts = 0,
            last_error = NULL",
        rusqlite::params![id, dedupe_key, catalog_id, kind, item_id, payload_json, now],
    )
    .map_err(map_sqlite_err)?;
    Ok(())
}

/// Player transitions use the same durable outbox and local resume state as the desktop player.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackEventKind {
    Playing,
    Progress,
    Stopped,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackEventInput {
    pub kind: PlaybackEventKind,
    pub session_uuid: String,
    pub catalog_id: String,
    pub item_id: String,
    pub media_source_id: Option<String>,
    pub play_session_id: String,
    pub position_ticks: crate::error::Ticks,
    pub runtime_ticks: Option<crate::error::Ticks>,
    #[serde(default)]
    pub is_paused: bool,
    #[serde(default)]
    pub completed: bool,
}

impl SyncOutboxWorker {
    pub async fn report_playback_event(&self, input: PlaybackEventInput) -> AppResult<()> {
        use crate::drivemby::media_client::validate_emby_path_segment;
        for (name, value) in [
            ("session_uuid", input.session_uuid.as_str()),
            ("catalog_id", input.catalog_id.as_str()),
            ("item_id", input.item_id.as_str()),
            ("play_session_id", input.play_session_id.as_str()),
        ] {
            validate_emby_path_segment(name, value)?;
        }
        if let Some(id) = input.media_source_id.as_deref() {
            validate_emby_path_segment("media_source_id", id)?;
        }
        if input.position_ticks.raw() < 0
            || input.runtime_ticks.is_some_and(|ticks| ticks.raw() < 0)
        {
            return Err(AppError::invalid_arg("Playback ticks cannot be negative"));
        }
        let position = input.position_ticks.raw();
        let runtime = input.runtime_ticks.map(|ticks| ticks.raw());
        let kind = match input.kind {
            PlaybackEventKind::Playing => "playing",
            PlaybackEventKind::Progress => "progress",
            PlaybackEventKind::Stopped => "stopped",
        };
        let done = kind == "stopped";
        let completed = done && input.completed;
        let json = serde_json::to_string(&OutboxPlaybackPayload {
            play_session_id: input.play_session_id.clone(),
            media_source_id: input.media_source_id.clone(),
            position_ticks: position,
            is_paused: done || input.is_paused,
        })
        .map_err(|_| AppError::internal("Could not encode playback event"))?;
        self.db.write(move |tx| {
            let now = now_unix_ms();
            let changed = if kind == "playing" {
                tx.execute(
                    "INSERT OR IGNORE INTO playback_events (
                        id, session_uuid, catalog_id, item_id, media_source_id, play_session_id,
                        started_at, start_ticks, end_ticks, runtime_ticks, completed
                     ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8,?9,0)",
                    rusqlite::params![Uuid::new_v4().to_string(), input.session_uuid, input.catalog_id,
                        input.item_id, input.media_source_id, input.play_session_id, now, position, runtime],
                )
            } else {
                tx.execute(
                    "UPDATE playback_events
                     SET end_ticks = ?1, runtime_ticks = COALESCE(?2, runtime_ticks),
                         ended_at = ?3, end_reason = ?4, completed = ?5
                     WHERE session_uuid = ?6 AND catalog_id = ?7 AND item_id = ?8 AND play_session_id = ?9
                         AND ended_at IS NULL",
                    rusqlite::params![position, runtime, done.then_some(now), done.then_some("stopped"), completed,
                        input.session_uuid, input.catalog_id, input.item_id, input.play_session_id],
                )
            }.map_err(map_sqlite_err)?;
            if changed == 0 {
                return Ok(());
            }
            tx.execute(
                "INSERT INTO user_media_state (
                    catalog_id, item_id, is_favorite, is_watchlisted, played, play_count,
                    position_ticks, last_played_at, hidden_from_resume, dirty_mask
                 ) VALUES (?1,?2,0,0,?3,?3,?4,?5,0,1)
                 ON CONFLICT(catalog_id, item_id) DO UPDATE SET
                    played = MAX(user_media_state.played, excluded.played),
                    play_count = user_media_state.play_count + excluded.played,
                    position_ticks = excluded.position_ticks, last_played_at = excluded.last_played_at,
                    hidden_from_resume = 0, dirty_mask = user_media_state.dirty_mask | 1",
                rusqlite::params![input.catalog_id, input.item_id, completed, if completed { 0 } else { position }, now],
            ).map_err(map_sqlite_err)?;
            enqueue_outbox_in_tx(tx, &format!("{kind}:{}", input.session_uuid), &input.catalog_id, kind, &input.item_id, &json)
        }).await?;
        self.wake();
        Ok(())
    }
}

/// Compute exponential backoff delay in milliseconds capped at 24h.
pub fn compute_backoff_ms(attempts: i64) -> i64 {
    let shift = attempts.clamp(0, 20) as u32;
    let delay = BASE_BACKOFF_MS.saturating_mul(1_i64 << shift);
    delay.min(MAX_BACKOFF_MS)
}

/// Background worker that drains `sync_outbox`.
#[derive(Clone)]
pub struct SyncOutboxWorker {
    db: Db,
    registry: DrivembyRegistry,
    notify: Arc<Notify>,
    cancel: CancellationToken,
    dispatch_lock: Arc<Mutex<()>>,
    app_handle: Option<Arc<dyn EventSink>>,
}

impl SyncOutboxWorker {
    pub fn new(db: Db, registry: DrivembyRegistry, app_handle: Option<Arc<dyn EventSink>>) -> Self {
        Self {
            db,
            registry,
            notify: Arc::new(Notify::new()),
            cancel: CancellationToken::new(),
            dispatch_lock: Arc::new(Mutex::new(())),
            app_handle,
        }
    }

    /// Wake the background worker immediately after enqueueing new outbox items.
    pub fn wake(&self) {
        self.notify.notify_one();
    }

    /// Spawn the background loop (call once during app setup).
    pub fn start(&self) {
        let worker = self.clone();
        tokio::spawn(async move {
            info!("Started Drivemby SyncOutbox background worker");
            let mut interval = tokio::time::interval(POLL_INTERVAL);
            loop {
                tokio::select! {
                    _ = worker.cancel.cancelled() => {
                        info!("Stopped Drivemby SyncOutbox background worker");
                        break;
                    }
                    _ = worker.notify.notified() => {}
                    _ = interval.tick() => {}
                }
                tokio::select! {
                    biased;
                    _ = worker.cancel.cancelled() => break,
                    _ = worker.process_due(false) => {}
                }
            }
        });
    }

    /// Stop background polling.
    pub fn stop(&self) {
        self.cancel.cancel();
    }

    /// Enqueue a coalesced progress update for `session_uuid`.
    pub async fn enqueue_progress(
        &self,
        catalog_id: String,
        item_id: String,
        session_uuid: String,
        payload: OutboxPlaybackPayload,
    ) -> AppResult<()> {
        let dedupe_key = format!("progress:{session_uuid}");
        let payload_json =
            serde_json::to_string(&payload).map_err(|e| AppError::internal(e.to_string()))?;
        self.db
            .write(move |tx| {
                enqueue_outbox_in_tx(
                    tx,
                    &dedupe_key,
                    &catalog_id,
                    "progress",
                    &item_id,
                    &payload_json,
                )
            })
            .await?;
        self.wake();
        Ok(())
    }

    /// Enqueue a boolean library mutation (`favorite`, `played`, `watchlist`, `hide_resume`).
    pub async fn enqueue_flag_mutation(
        &self,
        catalog_id: String,
        kind: &'static str,
        item_id: String,
        value: bool,
    ) -> AppResult<()> {
        let dedupe_key = format!("{kind}:{catalog_id}:{item_id}:{}", Uuid::new_v4());
        let payload_json = serde_json::to_string(&OutboxBoolPayload { value })
            .map_err(|e| AppError::internal(e.to_string()))?;
        self.db
            .write(move |tx| {
                enqueue_outbox_in_tx(tx, &dedupe_key, &catalog_id, kind, &item_id, &payload_json)
            })
            .await?;
        self.wake();
        Ok(())
    }

    /// Best-effort bounded flush of pending `stopped` events during app exit (B9, <= 1.5s).
    pub async fn flush_stopped_best_effort(&self, max_wait: Duration) {
        let _ = tokio::time::timeout(max_wait, self.process_due(true)).await;
    }

    /// Drain due rows in strict per-`(catalog_id, item_id)` FIFO order.
    pub async fn process_due(&self, stopped_only: bool) -> AppResult<usize> {
        let _dispatch = self.dispatch_lock.lock().await;
        let now = now_unix_ms();
        let rows: Vec<SyncOutboxRow> = self
            .db
            .read(move |conn| {
                let sql = "SELECT id, dedupe_key, catalog_id, kind, item_id, payload_json, attempts,
                                  next_attempt_at, last_error, created_at
                           FROM sync_outbox AS pending
                           WHERE NOT ?1 OR EXISTS (
                               SELECT 1 FROM sync_outbox AS stop
                               WHERE stop.kind = 'stopped'
                                 AND stop.catalog_id = pending.catalog_id
                                 AND stop.rowid >= pending.rowid
                                 AND (stop.item_id = pending.item_id OR pending.kind IN ('playing','stopped'))
                           )
                           ORDER BY rowid";
                let mut stmt = conn.prepare(sql).map_err(map_sqlite_err)?;
                let mapped = stmt
                    .query_map([stopped_only], |r| {
                        Ok(SyncOutboxRow {
                            id: r.get(0)?,
                            dedupe_key: r.get(1)?,
                            catalog_id: r.get(2)?,
                            kind: r.get(3)?,
                            item_id: r.get(4)?,
                            payload_json: r.get(5)?,
                            attempts: r.get(6)?,
                            next_attempt_at: r.get(7)?,
                            last_error: r.get(8)?,
                            created_at: r.get(9)?,
                        })
                    })
                    .map_err(map_sqlite_err)?;
                let mut out = Vec::new();
                for row in mapped {
                    out.push(row.map_err(map_sqlite_err)?);
                }
                Ok(out)
            })
            .await?;

        let mut delivered = 0usize;
        let mut blocked_items: HashSet<(String, String)> = HashSet::new();
        let mut blocked_playback_catalogs = HashSet::new();

        for row in rows {
            let item_key = (row.catalog_id.clone(), row.item_id.clone());
            let playback_transition = matches!(row.kind.as_str(), "playing" | "stopped");
            let blocked_playback = blocked_playback_catalogs.contains(&row.catalog_id)
                && (playback_transition || row.kind == "progress");
            let blocked = blocked_items.contains(&item_key) || blocked_playback;
            let mut block_followers = || {
                blocked_items.insert(item_key.clone());
                if playback_transition {
                    blocked_playback_catalogs.insert(row.catalog_id.clone());
                }
            };
            if blocked {
                // Preserve strict FIFO per (catalog, item).
                block_followers();
                continue;
            }
            if row.next_attempt_at > now && !(stopped_only && row.kind == "stopped") {
                // Head of queue for this (catalog, item) is backing off -> keep later items behind it.
                block_followers();
                continue;
            }

            let session = match self.registry.get_or_load_session(&row.catalog_id).await {
                Ok(Some(s)) => s,
                Ok(None) => {
                    // Catalog was deleted -> discard orphaned outbox item.
                    self.delete_row(row.id).await?;
                    continue;
                }
                Err(err) => {
                    warn!(catalog_id = %row.catalog_id, error = %err, "Failed loading session for outbox");
                    block_followers();
                    continue;
                }
            };

            if session.auth_state() != SessionAuthState::Ready {
                // Any non-Ready state (LoggedOut / PasswordInvalid / Offline) pauses outbox
                // without dropping or incrementing attempts (H1).
                block_followers();
                continue;
            }

            let dispatch_res = self.dispatch_row(&session, &row).await;
            match dispatch_res {
                Ok(maybe_user_data) => {
                    if !self.delete_row(row.id.clone()).await? {
                        // Coalescing replaced the row while its older payload was in flight.
                        block_followers();
                        continue;
                    }
                    delivered += 1;

                    if row.kind == "stopped" || maybe_user_data.is_some() {
                        if let Some(ref ud) = maybe_user_data {
                            let _ = self
                                .apply_server_user_data(&row.catalog_id, &row.item_id, ud)
                                .await;
                        }
                        if let Some(ref app) = self.app_handle {
                            crate::events::emit_to(
                                app.as_ref(),
                                &["main"],
                                "library://user-data-changed",
                                UserDataChangedEvent {
                                    catalog_id: row.catalog_id.clone(),
                                    item_id: row.item_id.clone(),
                                    user_data: maybe_user_data,
                                },
                            );
                        }
                    }
                }
                Err(err) => {
                    if err.code == "drivemby.passwordInvalid" || err.code == "drivemby.needsLogin" {
                        // Pause without dropping.
                        block_followers();
                        continue;
                    }
                    let is_permanent_4xx = is_drop_4xx_error(&err);
                    if is_permanent_4xx {
                        warn!(
                            outbox_id = %row.id,
                            kind = %row.kind,
                            item_id = %row.item_id,
                            error = %err,
                            "Dropping outbox item after permanent 4xx error"
                        );
                        if !self.delete_row(row.id.clone()).await? {
                            block_followers();
                        }
                    } else {
                        let next_attempts = row.attempts + 1;
                        let delay_ms = compute_backoff_ms(next_attempts);
                        let next_at = now_unix_ms() + delay_ms;
                        let err_msg = err.to_string();
                        debug!(
                            outbox_id = %row.id,
                            attempts = next_attempts,
                            delay_ms,
                            error = %err_msg,
                            "Scheduling exponential backoff for outbox item"
                        );
                        self.mark_retry(row.id.clone(), next_attempts, next_at, err_msg)
                            .await?;
                        block_followers();
                    }
                }
            }
        }

        Ok(delivered)
    }

    async fn dispatch_row(
        &self,
        session: &crate::drivemby::media_client::DrivembySession,
        row: &SyncOutboxRow,
    ) -> AppResult<Option<UserDataDto>> {
        match row.kind.as_str() {
            "playing" | "progress" => {
                let p: OutboxPlaybackPayload = serde_json::from_str(&row.payload_json)
                    .map_err(|e| AppError::invalid_arg(format!("Bad playback payload: {e}")))?;
                let report = PlaybackReportPayload {
                    item_id: row.item_id.clone(),
                    play_session_id: p.play_session_id,
                    media_source_id: p.media_source_id,
                    position_ticks: Some(p.position_ticks),
                    is_paused: Some(p.is_paused),
                };
                if row.kind == "playing" {
                    session.report_playing(&report).await?;
                } else {
                    session.report_progress(&report).await?;
                }
                Ok(None)
            }
            "stopped" => {
                let p: OutboxPlaybackPayload = serde_json::from_str(&row.payload_json)
                    .map_err(|e| AppError::invalid_arg(format!("Bad stopped payload: {e}")))?;
                let ud = session
                    .report_stopped(&PlaybackReportPayload {
                        item_id: row.item_id.clone(),
                        play_session_id: p.play_session_id,
                        media_source_id: p.media_source_id,
                        position_ticks: Some(p.position_ticks),
                        is_paused: None,
                    })
                    .await?;
                Ok(ud)
            }
            "favorite" => {
                let p: OutboxBoolPayload = serde_json::from_str(&row.payload_json)
                    .map_err(|e| AppError::invalid_arg(format!("Bad favorite payload: {e}")))?;
                let ud = session.set_favorite(&row.item_id, p.value).await?;
                Ok(Some(ud))
            }
            "played" => {
                let p: OutboxBoolPayload = serde_json::from_str(&row.payload_json)
                    .map_err(|e| AppError::invalid_arg(format!("Bad played payload: {e}")))?;
                let ud = session.set_played(&row.item_id, p.value).await?;
                Ok(Some(ud))
            }
            "watchlist" => {
                let p: OutboxBoolPayload = serde_json::from_str(&row.payload_json)
                    .map_err(|e| AppError::invalid_arg(format!("Bad watchlist payload: {e}")))?;
                let ud = session.set_watchlist(&row.item_id, p.value).await?;
                Ok(Some(ud))
            }
            "hide_resume" => {
                let p: OutboxBoolPayload = serde_json::from_str(&row.payload_json)
                    .map_err(|e| AppError::invalid_arg(format!("Bad hide_resume payload: {e}")))?;
                let ud = session.hide_from_resume(&row.item_id, p.value).await?;
                Ok(Some(ud))
            }
            other => Err(AppError::invalid_arg(format!(
                "Unknown sync_outbox kind '{other}'"
            ))),
        }
    }

    async fn apply_server_user_data(
        &self,
        catalog_id: &str,
        item_id: &str,
        ud: &UserDataDto,
    ) -> AppResult<()> {
        let cid = catalog_id.to_string();
        let iid = item_id.to_string();
        let is_fav = i32::from(ud.is_favorite);
        let is_wl = i32::from(ud.is_watchlisted);
        let played = i32::from(ud.played);
        let play_count = ud.play_count;
        let pos_ticks = ud.playback_position_ticks.raw();
        let now = now_unix_ms();

        self.db
            .write(move |tx| {
                tx.execute(
                    "INSERT INTO user_media_state (
                        catalog_id, item_id, is_favorite, is_watchlisted, played, play_count,
                        position_ticks, last_played_at, hidden_from_resume, server_synced_at, dirty_mask
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, ?8, 0)
                     ON CONFLICT(catalog_id, item_id) DO UPDATE SET
                        is_favorite = excluded.is_favorite,
                        is_watchlisted = excluded.is_watchlisted,
                        played = excluded.played,
                        play_count = excluded.play_count,
                        position_ticks = excluded.position_ticks,
                        server_synced_at = excluded.server_synced_at,
                        dirty_mask = 0",
                    rusqlite::params![cid, iid, is_fav, is_wl, played, play_count, pos_ticks, now],
                )
                .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await
    }

    async fn delete_row(&self, id: String) -> AppResult<bool> {
        self.db
            .write(move |tx| {
                tx.execute("DELETE FROM sync_outbox WHERE id = ?1", [&id])
                    .map(|count| count != 0)
                    .map_err(map_sqlite_err)
            })
            .await
    }

    async fn mark_retry(
        &self,
        id: String,
        attempts: i64,
        next_attempt_at: i64,
        last_error: String,
    ) -> AppResult<()> {
        self.db
            .write(move |tx| {
                tx.execute(
                    "UPDATE sync_outbox SET attempts = ?1, next_attempt_at = ?2, last_error = ?3 WHERE id = ?4",
                    rusqlite::params![attempts, next_attempt_at, last_error, id],
                )
                .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await
    }
}

fn is_drop_4xx_error(err: &AppError) -> bool {
    if err.code == "validation.invalidArg" {
        return true;
    }
    if err.code == "drivemby.httpError" {
        if let Some(status) = err
            .details
            .as_ref()
            .and_then(|d| d.get("status"))
            .and_then(|v| v.as_u64())
        {
            return (400..500).contains(&status) && status != 401 && status != 429;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::Infallible;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use http_body_util::{BodyExt, Full};
    use hyper::body::Incoming;
    use hyper::server::conn::http1;
    use hyper::service::service_fn;
    use hyper_util::rt::TokioIo;
    use tokio::net::TcpListener;
    use zeroize::Zeroizing;

    use crate::storage::db::CatalogRow;
    use crate::storage::secrets::{SecretKind, SecretStore};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            static CTR: AtomicUsize = AtomicUsize::new(0);
            let p = std::env::temp_dir().join(format!(
                "rex-sync-test-{}-{}",
                std::process::id(),
                CTR.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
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

    async fn seed_catalog(
        db: &Db,
        secrets: &SecretStore,
        port: u16,
        auth_state: &str,
    ) -> (String, String) {
        let cat_id = Uuid::new_v4().to_string();
        let tok_ref = secrets
            .put(
                SecretKind::DrivembyToken,
                &cat_id,
                Zeroizing::new("valid-token".into()),
                "sync test",
            )
            .await
            .unwrap();
        let base = format!("http://127.0.0.1:{port}/emby");
        let now = now_unix_ms();
        db.insert_catalog(CatalogRow {
            id: cat_id.clone(),
            kind: "drivemby".into(),
            name: "SyncTest".into(),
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
            auth_state: auth_state.into(),
            prefer_original_strm: false,
            rev: 1,
            created_at: now,
            modified_at: now,
            deleted_at: None,
        })
        .await
        .unwrap();
        (cat_id, tok_ref)
    }

    #[test]
    fn compute_backoff_grows_exponentially_and_caps_at_24h() {
        assert_eq!(compute_backoff_ms(0), BASE_BACKOFF_MS);
        assert_eq!(compute_backoff_ms(1), BASE_BACKOFF_MS * 2);
        assert_eq!(compute_backoff_ms(2), BASE_BACKOFF_MS * 4);
        assert_eq!(compute_backoff_ms(20), MAX_BACKOFF_MS);
        assert_eq!(compute_backoff_ms(99), MAX_BACKOFF_MS);
    }

    #[tokio::test]
    async fn outbox_coalesces_progress_enforces_fifo_drops_4xx_and_pauses_on_password_invalid() {
        let recorded = Arc::new(std::sync::Mutex::new(
            Vec::<(String, serde_json::Value)>::new(),
        ));
        let fail_first_stop = Arc::new(AtomicBool::new(true));
        let rec_srv = recorded.clone();
        let fail_srv = fail_first_stop.clone();

        let (port, srv) = start_mock_http(move |req| {
            let rec = rec_srv.clone();
            let fail = fail_srv.clone();
            async move {
                let path = req.uri().path().to_string();
                let body_bytes = req
                    .into_body()
                    .collect()
                    .await
                    .map(|c| c.to_bytes())
                    .unwrap_or_default();
                let json: serde_json::Value =
                    serde_json::from_slice(&body_bytes).unwrap_or(serde_json::Value::Null);

                // Permanent 404 on item-drop to test non-401 4xx dropping
                if path.contains("item-drop") {
                    return http::Response::builder()
                        .status(404)
                        .body(Full::new(bytes::Bytes::new()))
                        .unwrap();
                }

                // First Stopped call returns 500 to verify retry + FIFO blocking of subsequent Playing
                if path.ends_with("/Sessions/Playing/Stopped") && fail.swap(false, Ordering::SeqCst)
                {
                    return http::Response::builder()
                        .status(500)
                        .body(Full::new(bytes::Bytes::new()))
                        .unwrap();
                }

                rec.lock().unwrap().push((path, json));
                http::Response::builder()
                    .status(204)
                    .body(Full::new(bytes::Bytes::new()))
                    .unwrap()
            }
        })
        .await;

        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let test_prefix = format!("RexWindowsTest-{}/v1/", Uuid::new_v4().simple());
        let secrets = SecretStore::new_with_test_prefix(db.clone(), test_prefix);
        let (cat_id, tok_ref) = seed_catalog(&db, &secrets, port, "ok").await;

        let registry = DrivembyRegistry::new(db.clone(), secrets.clone(), None).unwrap();
        let worker = SyncOutboxWorker::new(db.clone(), registry, None);

        // 1. Multiple progress updates for the same session coalesce into a single row with latest position.
        for ticks in [10_000_000_i64, 25_000_000, 99_000_000] {
            worker
                .enqueue_progress(
                    cat_id.clone(),
                    "item-coalesce".into(),
                    "sess-1".into(),
                    OutboxPlaybackPayload {
                        play_session_id: "ps-1".into(),
                        media_source_id: Some("ms-1".into()),
                        position_ticks: ticks,
                        is_paused: false,
                    },
                )
                .await
                .unwrap();
        }
        let progress_count: i64 = db
            .read(|conn| {
                conn.query_row(
                    "SELECT COUNT(*) FROM sync_outbox WHERE dedupe_key = 'progress:sess-1'",
                    [],
                    |r| r.get(0),
                )
                .map_err(map_sqlite_err)
            })
            .await
            .unwrap();
        assert_eq!(
            progress_count, 1,
            "Progress updates for same session must coalesce"
        );

        // 2. Enqueue permanent 404 item, plus episode-switch sequence: stopped(ep1) -> playing(ep2).
        worker
            .enqueue_flag_mutation(cat_id.clone(), "favorite", "item-drop".into(), true)
            .await
            .unwrap();
        let cid_clone = cat_id.clone();
        db.write(move |tx| {
            let stop_json = serde_json::to_string(&OutboxPlaybackPayload {
                play_session_id: "ps-ep1".into(),
                media_source_id: None,
                position_ticks: 500_000_000,
                is_paused: true,
            })
            .unwrap();
            enqueue_outbox_in_tx(
                tx,
                "stopped:s-ep1",
                &cid_clone,
                "stopped",
                "ep-1",
                &stop_json,
            )?;

            let play_json = serde_json::to_string(&OutboxPlaybackPayload {
                play_session_id: "ps-ep2".into(),
                media_source_id: None,
                position_ticks: 0,
                is_paused: false,
            })
            .unwrap();
            enqueue_outbox_in_tx(
                tx,
                "playing:s-ep2",
                &cid_clone,
                "playing",
                "ep-2",
                &play_json,
            )?;
            Ok(())
        })
        .await
        .unwrap();

        // First pass: progress(99M) succeeds, item-drop(404) is dropped, stopped(ep-1) gets 500 and
        // MUST block playing(ep-2) from jumping ahead!
        let delivered_1 = worker.process_due(false).await.unwrap();
        assert_eq!(delivered_1, 1);

        let remaining: Vec<(String, String, i64)> = db
            .read(|conn| {
                let mut stmt = conn
                    .prepare("SELECT kind, item_id, attempts FROM sync_outbox ORDER BY rowid")
                    .map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .map_err(map_sqlite_err)?;
                let mut out = Vec::new();
                for r in rows {
                    out.push(r.map_err(map_sqlite_err)?);
                }
                Ok(out)
            })
            .await
            .unwrap();
        assert_eq!(
            remaining,
            vec![
                ("stopped".to_string(), "ep-1".to_string(), 1),
                ("playing".to_string(), "ep-2".to_string(), 0),
            ],
            "404 item must be dropped; 500 on stopped(ep-1) must keep playing(ep-2) queued behind it"
        );

        // Reset next_attempt_at so retry runs immediately, then drain again.
        db.write(|tx| {
            tx.execute("UPDATE sync_outbox SET next_attempt_at = 0", [])
                .map_err(map_sqlite_err)?;
            Ok(())
        })
        .await
        .unwrap();

        let delivered_2 = worker.process_due(false).await.unwrap();
        assert_eq!(delivered_2, 2);

        let calls = recorded.lock().unwrap().clone();
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[0].0, "/emby/Sessions/Playing/Progress");
        assert_eq!(calls[0].1["PositionTicks"], 99_000_000);
        assert_eq!(calls[1].0, "/emby/Sessions/Playing/Stopped");
        assert_eq!(calls[1].1["ItemId"], "ep-1");
        assert_eq!(calls[2].0, "/emby/Sessions/Playing");
        assert_eq!(calls[2].1["ItemId"], "ep-2");

        // 3. Sticky PasswordInvalid catalog pauses outbox without dropping or incrementing attempts.
        let (invalid_cat_id, invalid_tok_ref) =
            seed_catalog(&db, &secrets, port, "password_invalid").await;
        worker
            .enqueue_flag_mutation(
                invalid_cat_id.clone(),
                "favorite",
                "item-paused".into(),
                true,
            )
            .await
            .unwrap();
        let delivered_3 = worker.process_due(false).await.unwrap();
        assert_eq!(delivered_3, 0);
        let paused_attempts: i64 = db
            .read(move |conn| {
                conn.query_row(
                    "SELECT attempts FROM sync_outbox WHERE catalog_id = ?1",
                    [&invalid_cat_id],
                    |r| r.get(0),
                )
                .map_err(map_sqlite_err)
            })
            .await
            .unwrap();
        assert_eq!(
            paused_attempts, 0,
            "PasswordInvalid catalog must pause outbox without dropping or incrementing attempts"
        );

        let _ = secrets.delete(&tok_ref).await;
        let _ = secrets.delete(&invalid_tok_ref).await;
        srv.abort();
        db.close().await;
    }

    #[tokio::test]
    async fn flush_stopped_best_effort_respects_budget_and_preserves_unsent_rows() {
        let (port, srv) = start_mock_http(|_req| async move {
            // Stall longer than shutdown flush budget
            tokio::time::sleep(Duration::from_secs(5)).await;
            http::Response::builder()
                .status(204)
                .body(Full::new(bytes::Bytes::new()))
                .unwrap()
        })
        .await;

        let dir = TempDir::new();
        let db = Db::open_in_dir(&dir.0).unwrap();
        let test_prefix = format!("RexWindowsTest-{}/v1/", Uuid::new_v4().simple());
        let secrets = SecretStore::new_with_test_prefix(db.clone(), test_prefix);
        let (cat_id, tok_ref) = seed_catalog(&db, &secrets, port, "ok").await;

        let cid_clone = cat_id.clone();
        db.write(move |tx| {
            let stop_json = serde_json::to_string(&OutboxPlaybackPayload {
                play_session_id: "ps-exit".into(),
                media_source_id: None,
                position_ticks: 123_000_000,
                is_paused: true,
            })
            .unwrap();
            enqueue_outbox_in_tx(
                tx,
                "stopped:s-exit",
                &cid_clone,
                "stopped",
                "ep-exit",
                &stop_json,
            )
        })
        .await
        .unwrap();

        let registry = DrivembyRegistry::new(db.clone(), secrets.clone(), None).unwrap();
        let worker = SyncOutboxWorker::new(db.clone(), registry, None);

        let started = std::time::Instant::now();
        worker
            .flush_stopped_best_effort(Duration::from_millis(150))
            .await;
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "flush_stopped_best_effort must respect bounded shutdown budget"
        );

        let still_queued = db
            .has_pending_outbox_for_item(&cat_id, "ep-exit")
            .await
            .unwrap();
        assert!(
            still_queued,
            "Unsent Stopped event must remain in sync_outbox for next startup replay"
        );

        let _ = secrets.delete(&tok_ref).await;
        srv.abort();
        db.close().await;
    }

    #[tokio::test]
    async fn outbox_pauses_after_logout_without_triggering_relogin() {
        let auth_calls = Arc::new(AtomicUsize::new(0));
        let mutation_calls = Arc::new(AtomicUsize::new(0));
        let auth_srv = auth_calls.clone();
        let mut_srv = mutation_calls.clone();

        let (port, srv) = start_mock_http(move |req| {
            let ac = auth_srv.clone();
            let mc = mut_srv.clone();
            async move {
                let path = req.uri().path().to_string();
                if path == "/emby/Users/AuthenticateByName" {
                    ac.fetch_add(1, Ordering::SeqCst);
                    let body = serde_json::json!({
                        "User": { "Id": "u1", "Name": "u@test.com" },
                        "AccessToken": "relogged-in-tok",
                        "ServerId": "srv-1"
                    })
                    .to_string();
                    return http::Response::builder()
                        .status(200)
                        .header("content-type", "application/json")
                        .body(Full::new(bytes::Bytes::from(body)))
                        .unwrap();
                }
                if path != "/emby/Sessions/Logout" {
                    mc.fetch_add(1, Ordering::SeqCst);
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
            "RexWindowsTest-OutboxLogout-{}/v1/",
            Uuid::new_v4().simple()
        );
        let secrets = SecretStore::new_with_test_prefix(db.clone(), test_prefix);

        let cat_id = Uuid::new_v4().to_string();
        let pw_ref = secrets
            .put(
                SecretKind::DrivembyPassword,
                &cat_id,
                Zeroizing::new("valid-pw".into()),
                "sync logout test",
            )
            .await
            .unwrap();
        let tok_ref = secrets
            .put(
                SecretKind::DrivembyToken,
                &cat_id,
                Zeroizing::new("valid-token".into()),
                "sync logout test",
            )
            .await
            .unwrap();
        let base = format!("http://127.0.0.1:{port}/emby");
        let now = now_unix_ms();
        db.insert_catalog(CatalogRow {
            id: cat_id.clone(),
            kind: "drivemby".into(),
            name: "SyncLogout".into(),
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
            created_at: now,
            modified_at: now,
            deleted_at: None,
        })
        .await
        .unwrap();

        let registry = DrivembyRegistry::new(db.clone(), secrets.clone(), None).unwrap();
        let worker = SyncOutboxWorker::new(db.clone(), registry.clone(), None);

        worker
            .enqueue_flag_mutation(cat_id.clone(), "favorite", "item-after-logout".into(), true)
            .await
            .unwrap();

        let session = registry.require_session(&cat_id).await.unwrap();
        session.logout().await.unwrap();
        assert_eq!(session.auth_state(), SessionAuthState::LoggedOut);

        let delivered = worker.process_due(false).await.unwrap();
        assert_eq!(delivered, 0);
        assert_eq!(
            auth_calls.load(Ordering::SeqCst),
            0,
            "SyncOutboxWorker tick after logout must NEVER trigger AuthenticateByName"
        );
        assert_eq!(mutation_calls.load(Ordering::SeqCst), 0);
        assert_eq!(session.auth_state(), SessionAuthState::LoggedOut);

        let cid_check = cat_id.clone();
        let attempts: i64 = db
            .read(move |conn| {
                conn.query_row(
                    "SELECT attempts FROM sync_outbox WHERE catalog_id = ?1",
                    [&cid_check],
                    |r| r.get(0),
                )
                .map_err(map_sqlite_err)
            })
            .await
            .unwrap();
        assert_eq!(
            attempts, 0,
            "LoggedOut catalog must pause outbox without dropping or incrementing attempts"
        );

        let _ = secrets.delete(&pw_ref).await;
        let _ = secrets.delete(&tok_ref).await;
        srv.abort();
        db.close().await;
    }
}
