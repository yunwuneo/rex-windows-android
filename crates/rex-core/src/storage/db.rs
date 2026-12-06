//! SQLite persistence layer (`rex.db` + independent rebuildable `cache.db`).
//!
//! Connection & concurrency architecture per `docs/reviews/phase1-arch-review.md` §2:
//! - Single dedicated writer thread (`db-writer`) owns the sole read-write connection;
//!   every write runs inside `BEGIN IMMEDIATE` via `crossbeam-channel` + `oneshot`.
//! - Bounded read-only pool (2 connections opened with `SQLITE_OPEN_READ_ONLY` and
//!   `PRAGMA query_only=ON`) dispatched via `tokio::task::spawn_blocking`.
//! - Every connection enforces `foreign_keys=ON`, `busy_timeout=5000`, `synchronous=NORMAL`,
//!   `temp_store=MEMORY`, `trusted_schema=OFF`.
//! - Embedded ordered migrations tracked by `PRAGMA user_version` with downgrade protection
//!   and pre-upgrade `VACUUM INTO 'rex.db.bak-v{n}'` backups.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, unbounded, Receiver, RecvTimeoutError, Sender};
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use tokio::sync::oneshot;
use tracing::{info, warn};

use crate::error::{now_unix_ms, AppError, AppResult, MAX_JS_SAFE_REV};

/// Fixed SQLite `application_id` for `rex.db` ("REX1" = 0x52455831).
pub const MAIN_DB_APPLICATION_ID: i32 = 0x5245_5831;
/// Fixed SQLite `application_id` for `cache.db` ("REXC" = 0x52455843).
pub const CACHE_DB_APPLICATION_ID: i32 = 0x5245_5843;

/// Current schema version for `rex.db`.
pub const LATEST_MAIN_SCHEMA_VERSION: u32 = 5;
/// Current schema version for `cache.db`.
pub const LATEST_CACHE_SCHEMA_VERSION: u32 = 4;

const READ_POOL_SIZE: usize = 2;

pub struct Migration {
    pub version: u32,
    pub sql: &'static str,
}

/// Ordered embedded migrations for `rex.db`. Never edit an already-shipped migration.
pub const MAIN_MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        sql: r#"
CREATE TABLE catalogs (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK(kind IN ('drivemby')),
    name TEXT NOT NULL,
    server_url TEXT NOT NULL,
    latest_server_url TEXT NOT NULL,
    backup_urls_json TEXT NOT NULL DEFAULT '[]',
    allow_http INTEGER NOT NULL DEFAULT 0,
    user_name TEXT NOT NULL,
    user_id TEXT NOT NULL DEFAULT '',
    server_id TEXT NOT NULL DEFAULT '',
    device_id TEXT NOT NULL,
    password_ref TEXT,
    token_ref TEXT,
    auth_state TEXT NOT NULL DEFAULT 'needs_login' CHECK(auth_state IN ('ok','needs_login','password_invalid')),
    prefer_original_strm INTEGER NOT NULL DEFAULT 0,
    rev INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    deleted_at INTEGER
);

CREATE TABLE smb_shares (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    host TEXT NOT NULL,
    host_norm TEXT NOT NULL,
    port INTEGER NOT NULL DEFAULT 445,
    share TEXT NOT NULL,
    share_norm TEXT NOT NULL,
    root_path TEXT NOT NULL DEFAULT '',
    root_path_norm TEXT NOT NULL DEFAULT '',
    auth_mode TEXT NOT NULL CHECK(auth_mode IN ('system','password','guest')),
    user_name TEXT,
    domain TEXT,
    secret_ref TEXT,
    aliases_json TEXT NOT NULL DEFAULT '[]',
    rev INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    UNIQUE(host_norm, port, share_norm, root_path_norm)
);

CREATE TABLE agent_bindings (
    id TEXT PRIMARY KEY,
    catalog_id TEXT NOT NULL REFERENCES catalogs(id) ON DELETE CASCADE,
    agent_id TEXT NOT NULL UNIQUE,
    token_ref TEXT,
    account_email TEXT NOT NULL DEFAULT '',
    heartbeat_sec INTEGER NOT NULL DEFAULT 60,
    scrape_folders_json TEXT NOT NULL DEFAULT '[]',
    sync_state_json TEXT NOT NULL DEFAULT '{}',
    rev INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE TABLE agent_nodes (
    binding_id TEXT NOT NULL REFERENCES agent_bindings(id) ON DELETE CASCADE,
    ref TEXT NOT NULL,
    parent_ref TEXT NOT NULL,
    name TEXT NOT NULL,
    is_dir INTEGER NOT NULL,
    size_bytes INTEGER,
    mtime_s INTEGER,
    signature TEXT,
    PRIMARY KEY (binding_id, ref)
) WITHOUT ROWID;

CREATE TABLE user_media_state (
    catalog_id TEXT NOT NULL REFERENCES catalogs(id) ON DELETE CASCADE,
    item_id TEXT NOT NULL,
    is_favorite INTEGER NOT NULL DEFAULT 0,
    is_watchlisted INTEGER NOT NULL DEFAULT 0,
    played INTEGER NOT NULL DEFAULT 0,
    play_count INTEGER NOT NULL DEFAULT 0,
    position_ticks INTEGER NOT NULL DEFAULT 0,
    last_played_at INTEGER,
    hidden_from_resume INTEGER NOT NULL DEFAULT 0,
    server_synced_at INTEGER,
    dirty_mask INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (catalog_id, item_id)
);

CREATE INDEX idx_user_media_state_resume
    ON user_media_state(catalog_id, hidden_from_resume, position_ticks, last_played_at);

CREATE TABLE playback_events (
    id TEXT PRIMARY KEY,
    session_uuid TEXT NOT NULL UNIQUE,
    catalog_id TEXT REFERENCES catalogs(id) ON DELETE SET NULL,
    item_id TEXT,
    media_source_id TEXT,
    play_session_id TEXT,
    started_at INTEGER NOT NULL,
    ended_at INTEGER,
    start_ticks INTEGER NOT NULL DEFAULT 0,
    end_ticks INTEGER NOT NULL DEFAULT 0,
    runtime_ticks INTEGER NOT NULL DEFAULT 0,
    end_reason TEXT,
    completed INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_playback_events_item
    ON playback_events(catalog_id, item_id, started_at);

CREATE TABLE sync_outbox (
    id TEXT PRIMARY KEY,
    dedupe_key TEXT NOT NULL UNIQUE,
    catalog_id TEXT NOT NULL REFERENCES catalogs(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK(kind IN ('progress','stopped','favorite','played','watchlist','hide_resume')),
    item_id TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    next_attempt_at INTEGER NOT NULL,
    last_error TEXT,
    created_at INTEGER NOT NULL
);

CREATE INDEX idx_sync_outbox_due
    ON sync_outbox(next_attempt_at, created_at);

CREATE INDEX idx_sync_outbox_catalog_item
    ON sync_outbox(catalog_id, item_id, created_at);

CREATE TABLE track_selections (
    catalog_id TEXT NOT NULL REFERENCES catalogs(id) ON DELETE CASCADE,
    item_id TEXT NOT NULL,
    media_source_id TEXT NOT NULL,
    audio_lang TEXT,
    audio_title TEXT,
    subtitle_lang TEXT,
    subtitle_title TEXT,
    secondary_subtitle_lang TEXT,
    secondary_subtitle_title TEXT,
    subtitle_delay_ms INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (catalog_id, item_id, media_source_id)
);

CREATE TABLE skip_segments (
    id TEXT PRIMARY KEY,
    catalog_id TEXT REFERENCES catalogs(id) ON DELETE CASCADE,
    media_key TEXT NOT NULL,
    season INTEGER,
    kind TEXT NOT NULL CHECK(kind IN ('intro','credits','clips')),
    anchor TEXT NOT NULL CHECK(anchor IN ('absolute','fromEnd')),
    start_ticks INTEGER NOT NULL,
    end_ticks INTEGER NOT NULL,
    title TEXT,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    CHECK(start_ticks >= 0 AND end_ticks > start_ticks)
);

CREATE INDEX idx_skip_segments_lookup
    ON skip_segments(catalog_id, media_key, season);

CREATE TABLE app_settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    rev INTEGER NOT NULL DEFAULT 1,
    modified_at INTEGER NOT NULL
);

CREATE TABLE secret_blobs (
    target_name TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    opaque_id TEXT NOT NULL,
    cipher_blob BLOB NOT NULL,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);
"#,
    },
    Migration {
        version: 2,
        sql: r#"
ALTER TABLE sync_outbox RENAME TO sync_outbox_v1;

CREATE TABLE sync_outbox (
    id TEXT PRIMARY KEY,
    dedupe_key TEXT NOT NULL UNIQUE,
    catalog_id TEXT NOT NULL REFERENCES catalogs(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK(kind IN ('playing','progress','stopped','favorite','played','watchlist','hide_resume')),
    item_id TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    next_attempt_at INTEGER NOT NULL,
    last_error TEXT,
    created_at INTEGER NOT NULL
);

INSERT INTO sync_outbox
SELECT * FROM sync_outbox_v1 ORDER BY rowid;
DROP TABLE sync_outbox_v1;

CREATE INDEX idx_sync_outbox_due
    ON sync_outbox(next_attempt_at, created_at);
CREATE INDEX idx_sync_outbox_catalog_item
    ON sync_outbox(catalog_id, item_id, created_at);
"#,
    },
    Migration {
        version: 3,
        sql: r#"
CREATE TABLE script_sources (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK(kind IN ('local','single_url','source_json','bundled')),
    normalized_uri TEXT NOT NULL UNIQUE,
    title TEXT,
    description TEXT,
    icon_url TEXT,
    last_refresh_at INTEGER,
    last_error TEXT,
    rev INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE TABLE installed_modules (
    install_id TEXT PRIMARY KEY,
    source_id TEXT REFERENCES script_sources(id) ON DELETE SET NULL,
    widget_id TEXT NOT NULL,
    title TEXT NOT NULL,
    version TEXT NOT NULL,
    required_version TEXT NOT NULL,
    description TEXT,
    author TEXT,
    site TEXT,
    icon_url TEXT,
    metadata_json TEXT NOT NULL,
    location_kind TEXT NOT NULL CHECK(location_kind IN ('local','remote','bundled')),
    source_url TEXT,
    original_file_name TEXT,
    active_file_path TEXT NOT NULL,
    active_sha256 TEXT NOT NULL,
    prev_file_path TEXT,
    prev_sha256 TEXT,
    is_disabled INTEGER NOT NULL DEFAULT 0,
    sort_order INTEGER NOT NULL DEFAULT 0,
    install_rev INTEGER NOT NULL DEFAULT 1,
    rev INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE INDEX idx_installed_modules_widget
    ON installed_modules(widget_id);
CREATE INDEX idx_installed_modules_source
    ON installed_modules(source_id);

CREATE TABLE module_global_params (
    install_id TEXT NOT NULL REFERENCES installed_modules(install_id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    value_text TEXT,
    secret_ref TEXT,
    is_sensitive INTEGER NOT NULL DEFAULT 0,
    rev INTEGER NOT NULL DEFAULT 1,
    modified_at INTEGER NOT NULL,
    PRIMARY KEY (install_id, name),
    CHECK(NOT (value_text IS NOT NULL AND secret_ref IS NOT NULL))
);

CREATE TABLE script_storage (
    install_id TEXT NOT NULL REFERENCES installed_modules(install_id) ON DELETE CASCADE,
    key TEXT NOT NULL,
    value_json TEXT NOT NULL,
    modified_at INTEGER NOT NULL,
    PRIMARY KEY (install_id, key)
) WITHOUT ROWID;

CREATE TABLE script_shared_cache (
    namespace TEXT NOT NULL,
    key TEXT NOT NULL,
    value_json TEXT NOT NULL,
    modified_at INTEGER NOT NULL,
    PRIMARY KEY (namespace, key)
) WITHOUT ROWID;

CREATE TABLE script_cache_epochs (
    scope TEXT PRIMARY KEY,
    epoch INTEGER NOT NULL DEFAULT 1,
    updated_at INTEGER NOT NULL
);

CREATE TABLE tmdb_config (
    id INTEGER PRIMARY KEY CHECK(id = 1),
    api_key_ref TEXT,
    proxy_base_url TEXT,
    rev INTEGER NOT NULL DEFAULT 1,
    modified_at INTEGER NOT NULL
);
"#,
    },
    Migration {
        version: 4,
        sql: r#"
CREATE TABLE environments (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL CHECK(length(trim(name)) > 0 AND length(name) <= 64),
    avatar_id TEXT NOT NULL DEFAULT 'avatar-1',
    custom_avatar_path TEXT,
    active_board_id TEXT,
    sidebar_config_json TEXT NOT NULL DEFAULT '{}',
    last_route_json TEXT NOT NULL DEFAULT '{"name":"home"}',
    sort_order INTEGER NOT NULL DEFAULT 0,
    rev INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE INDEX idx_environments_sort
    ON environments(sort_order, created_at);

CREATE TABLE home_boards (
    id TEXT PRIMARY KEY,
    environment_id TEXT NOT NULL REFERENCES environments(id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK(length(trim(name)) > 0 AND length(name) <= 80),
    source_type TEXT NOT NULL DEFAULT 'custom' CHECK(source_type IN ('custom','subscribed')),
    source_url TEXT,
    locked INTEGER NOT NULL DEFAULT 0 CHECK(locked IN (0, 1)),
    schema_version INTEGER NOT NULL DEFAULT 1,
    sections_json TEXT NOT NULL DEFAULT '[]',
    last_synced_at INTEGER,
    last_sync_error TEXT,
    sort_order INTEGER NOT NULL DEFAULT 0,
    rev INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    CHECK(
        (source_type = 'custom' AND source_url IS NULL)
        OR (source_type = 'subscribed' AND source_url IS NOT NULL AND length(trim(source_url)) > 0)
    )
);

CREATE INDEX idx_home_boards_env_sort
    ON home_boards(environment_id, sort_order, created_at);

CREATE TABLE search_history (
    id TEXT PRIMARY KEY,
    environment_id TEXT NOT NULL REFERENCES environments(id) ON DELETE CASCADE,
    query TEXT NOT NULL CHECK(length(trim(query)) > 0 AND length(query) <= 200),
    query_norm TEXT NOT NULL,
    source_scope TEXT NOT NULL DEFAULT 'all',
    created_at INTEGER NOT NULL,
    UNIQUE(environment_id, query_norm, source_scope)
);

CREATE INDEX idx_search_history_env_recent
    ON search_history(environment_id, created_at DESC);

CREATE TABLE subscriptions (
    id TEXT PRIMARY KEY,
    environment_id TEXT NOT NULL REFERENCES environments(id) ON DELETE CASCADE,
    source_kind TEXT NOT NULL CHECK(source_kind IN ('drivemby','rexscript','tmdb','self_hosted')),
    catalog_id TEXT REFERENCES catalogs(id) ON DELETE SET NULL,
    install_id TEXT REFERENCES installed_modules(install_id) ON DELETE SET NULL,
    external_id TEXT NOT NULL,
    media_type TEXT NOT NULL CHECK(media_type IN ('movie','tv','anime','other')),
    title TEXT NOT NULL CHECK(length(trim(title)) > 0 AND length(title) <= 200),
    poster_url TEXT,
    tmdb_id TEXT,
    imdb_id TEXT,
    status TEXT NOT NULL DEFAULT 'watching' CHECK(status IN ('watching','upcoming','completed','paused')),
    next_air_date TEXT,
    next_season INTEGER,
    next_episode INTEGER,
    notify_enabled INTEGER NOT NULL DEFAULT 1 CHECK(notify_enabled IN (0, 1)),
    metadata_json TEXT NOT NULL DEFAULT '{}',
    rev INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    UNIQUE(environment_id, source_kind, external_id)
);

CREATE INDEX idx_subscriptions_env_status
    ON subscriptions(environment_id, status, next_air_date);

CREATE TABLE episode_reminders (
    id TEXT PRIMARY KEY,
    subscription_id TEXT REFERENCES subscriptions(id) ON DELETE CASCADE,
    catalog_id TEXT REFERENCES catalogs(id) ON DELETE SET NULL,
    item_id TEXT,
    series_title TEXT NOT NULL CHECK(length(trim(series_title)) > 0 AND length(series_title) <= 200),
    season_number INTEGER,
    episode_number INTEGER,
    air_at INTEGER,
    remind_offset_min INTEGER NOT NULL DEFAULT 0 CHECK(remind_offset_min >= -1440 AND remind_offset_min <= 1440),
    trigger_kind TEXT NOT NULL DEFAULT 'air_date' CHECK(trigger_kind IN ('air_date','library_arrival','both')),
    status TEXT NOT NULL DEFAULT 'pending' CHECK(status IN ('pending','notified','dismissed','snoozed')),
    notified_at INTEGER,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE INDEX idx_episode_reminders_due
    ON episode_reminders(status, air_at);

CREATE TABLE downloads (
    id TEXT PRIMARY KEY,
    environment_id TEXT REFERENCES environments(id) ON DELETE SET NULL,
    source_kind TEXT NOT NULL CHECK(source_kind IN ('drivemby','smb','local','rexscript')),
    catalog_id TEXT REFERENCES catalogs(id) ON DELETE SET NULL,
    item_id TEXT,
    media_source_id TEXT,
    title TEXT NOT NULL CHECK(length(trim(title)) > 0 AND length(title) <= 240),
    subtitle TEXT,
    poster_url TEXT,
    local_rel_path TEXT,
    status TEXT NOT NULL DEFAULT 'queued' CHECK(status IN ('queued','downloading','paused','completed','failed','cancelled')),
    total_bytes INTEGER NOT NULL DEFAULT 0 CHECK(total_bytes >= 0),
    downloaded_bytes INTEGER NOT NULL DEFAULT 0 CHECK(downloaded_bytes >= 0),
    error_message TEXT,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    completed_at INTEGER
);

CREATE INDEX idx_downloads_status
    ON downloads(status, created_at DESC);

CREATE TABLE window_states (
    window_label TEXT PRIMARY KEY CHECK(window_label IN ('main','settings','player')),
    x INTEGER,
    y INTEGER,
    width INTEGER NOT NULL CHECK(width > 0),
    height INTEGER NOT NULL CHECK(height > 0),
    maximized INTEGER NOT NULL DEFAULT 0 CHECK(maximized IN (0, 1)),
    last_settings_pane TEXT,
    scale_factor_milli INTEGER NOT NULL DEFAULT 1000 CHECK(scale_factor_milli >= 500 AND scale_factor_milli <= 8000),
    updated_at INTEGER NOT NULL
);

CREATE TABLE feedback_records (
    id TEXT PRIMARY KEY,
    category TEXT NOT NULL CHECK(category IN ('bug','feature','playback','ui','other')),
    title TEXT NOT NULL CHECK(length(trim(title)) > 0 AND length(title) <= 120),
    content TEXT NOT NULL CHECK(length(trim(content)) > 0 AND length(content) <= 8000),
    contact TEXT,
    attachments_json TEXT NOT NULL DEFAULT '[]',
    diagnostics_json TEXT,
    status TEXT NOT NULL DEFAULT 'saved_local' CHECK(status IN ('draft','saved_local','submitted','closed')),
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE INDEX idx_feedback_records_created
    ON feedback_records(created_at DESC);

CREATE TABLE local_folders (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL CHECK(length(trim(name)) > 0 AND length(name) <= 100),
    root_path TEXT NOT NULL UNIQUE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    rev INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE INDEX idx_local_folders_sort
    ON local_folders(sort_order, created_at);

CREATE TABLE service_configs (
    service_id TEXT PRIMARY KEY,
    service_kind TEXT NOT NULL CHECK(service_kind IN ('ai_subtitles','reverse_proxy','self_hosted_sub','trakt','pro_license')),
    config_json TEXT NOT NULL DEFAULT '{}',
    secret_ref TEXT,
    secondary_secret_ref TEXT,
    masked_hint TEXT,
    rev INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE INDEX idx_service_configs_kind
    ON service_configs(service_kind);
"#,
    },
    Migration {
        version: 5,
        sql: r#"
ALTER TABLE track_selections ADD COLUMN audio_delay_ms INTEGER NOT NULL DEFAULT 0;

ALTER TABLE skip_segments RENAME TO skip_segments_v4;

CREATE TABLE skip_segments (
    id TEXT PRIMARY KEY,
    catalog_id TEXT REFERENCES catalogs(id) ON DELETE CASCADE,
    media_key TEXT NOT NULL CHECK(length(trim(media_key)) > 0 AND length(media_key) <= 256),
    season INTEGER,
    episode INTEGER,
    kind TEXT NOT NULL CHECK(kind IN ('intro','credits','recap','preview','clips','custom')),
    anchor TEXT NOT NULL DEFAULT 'absolute' CHECK(anchor IN ('absolute','fromEnd')),
    start_ticks INTEGER NOT NULL,
    end_ticks INTEGER NOT NULL,
    source TEXT NOT NULL DEFAULT 'manual' CHECK(source = 'manual'),
    title TEXT,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    CHECK(start_ticks >= 0 AND end_ticks > start_ticks)
);

INSERT INTO skip_segments (
    id, catalog_id, media_key, season, episode, kind, anchor,
    start_ticks, end_ticks, source, title, created_at, modified_at
)
SELECT id, catalog_id, media_key, season, NULL, kind, anchor,
       start_ticks, end_ticks, 'manual', title, created_at, modified_at
FROM skip_segments_v4;

DROP TABLE skip_segments_v4;

CREATE INDEX idx_skip_segments_lookup ON skip_segments(catalog_id, media_key, season, episode);
CREATE INDEX idx_skip_segments_media_key ON skip_segments(media_key, season, episode);
"#,
    },
];

const CACHE_V4_MIGRATION_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS skip_provider_cache (
    cache_key TEXT PRIMARY KEY,
    provider TEXT NOT NULL CHECK(provider IN ('emby','theintrodb','introdb','publicmetadb')),
    media_key TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    stored_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_skip_provider_cache_exp ON skip_provider_cache(expires_at);
"#;

const CACHE_V3_MIGRATION_SQL: &str = r#"
CREATE INDEX IF NOT EXISTS idx_cache_image_lru
    ON image_cache(last_accessed_at);

CREATE INDEX IF NOT EXISTS idx_cache_image_exp
    ON image_cache(expires_at);

CREATE TABLE IF NOT EXISTS api_response_cache (
    cache_key TEXT PRIMARY KEY,
    catalog_id TEXT NOT NULL,
    endpoint_kind TEXT NOT NULL CHECK(endpoint_kind IN ('similar','person_detail','person_items','upcoming','genres')),
    payload_json TEXT NOT NULL,
    stored_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_api_response_cache_cat_exp
    ON api_response_cache(catalog_id, expires_at);
"#;

const CACHE_V2_MIGRATION_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS script_results (
    cache_key TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    install_id TEXT NOT NULL,
    install_rev INTEGER NOT NULL,
    cache_epoch INTEGER NOT NULL,
    payload_json TEXT NOT NULL,
    stored_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_script_results_install
    ON script_results(install_id, install_rev);

CREATE INDEX IF NOT EXISTS idx_script_results_kind_exp
    ON script_results(kind, expires_at);
"#;

const CACHE_SCHEMA_SQL: &str = r#"
CREATE TABLE media_items (
    catalog_id TEXT NOT NULL,
    item_id TEXT NOT NULL,
    parent_id TEXT,
    item_type TEXT NOT NULL,
    name TEXT NOT NULL,
    sort_name TEXT,
    production_year INTEGER,
    series_id TEXT,
    season_id TEXT,
    payload_json TEXT NOT NULL,
    fetched_at INTEGER NOT NULL,
    PRIMARY KEY (catalog_id, item_id)
);

CREATE INDEX idx_cache_media_items_parent
    ON media_items(catalog_id, parent_id, item_type);

CREATE TABLE image_cache (
    cache_key TEXT PRIMARY KEY,
    catalog_id TEXT NOT NULL,
    item_id TEXT NOT NULL,
    image_type TEXT NOT NULL,
    image_index INTEGER NOT NULL,
    tag TEXT,
    content_type TEXT NOT NULL,
    file_path TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    fetched_at INTEGER NOT NULL,
    expires_at INTEGER,
    last_accessed_at INTEGER NOT NULL
);

CREATE INDEX idx_cache_image_lookup
    ON image_cache(catalog_id, item_id, image_type, image_index);
"#;

type WriteTask = Box<dyn FnOnce(&mut Connection) + Send + 'static>;

enum WriterMessage {
    Execute(WriteTask),
    ExecuteBounded {
        deadline: Instant,
        task: WriteTask,
        on_expired: Box<dyn FnOnce() + Send + 'static>,
    },
    Shutdown(oneshot::Sender<()>),
}

struct ReadConnGuard {
    conn: Option<Connection>,
    tx: Sender<Connection>,
}

impl Drop for ReadConnGuard {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            let _ = self.tx.send(conn);
        }
    }
}

struct ReadPool {
    tx: Sender<Connection>,
    rx: Receiver<Connection>,
}

impl ReadPool {
    fn open(path: &Path, size: usize) -> AppResult<Self> {
        let (tx, rx) = bounded(size);
        for _ in 0..size {
            let conn = open_readonly_connection(path)?;
            tx.send(conn)
                .map_err(|_| AppError::internal("Failed populating SQLite read pool"))?;
        }
        Ok(Self { tx, rx })
    }

    async fn read<F, R>(&self, f: F) -> AppResult<R>
    where
        F: FnOnce(&Connection) -> AppResult<R> + Send + 'static,
        R: Send + 'static,
    {
        let rx = self.rx.clone();
        let tx = self.tx.clone();
        tokio::task::spawn_blocking(move || {
            let conn = rx
                .recv()
                .map_err(|_| AppError::internal("SQLite read pool unavailable"))?;
            let guard = ReadConnGuard {
                conn: Some(conn),
                tx,
            };
            f(guard
                .conn
                .as_ref()
                .expect("SQLite read connection guard must hold connection"))
        })
        .await
        .map_err(|e| AppError::internal(format!("SQLite read task failed: {e}")))?
    }
}

struct WriterHandle {
    tx: Sender<WriterMessage>,
    thread: std::sync::Mutex<Option<JoinHandle<()>>>,
}

impl WriterHandle {
    fn spawn(thread_name: &'static str, conn: Connection) -> AppResult<Self> {
        let (tx, rx) = unbounded::<WriterMessage>();
        let handle = thread::Builder::new()
            .name(thread_name.to_string())
            .spawn(move || {
                let mut conn = conn;
                while let Ok(msg) = rx.recv() {
                    match msg {
                        WriterMessage::Execute(task) => task(&mut conn),
                        WriterMessage::ExecuteBounded {
                            deadline,
                            task,
                            on_expired,
                        } => {
                            if Instant::now() > deadline {
                                on_expired();
                            } else {
                                task(&mut conn);
                            }
                        }
                        WriterMessage::Shutdown(ack) => {
                            let _ = conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
                            drop(conn);
                            let _ = ack.send(());
                            return;
                        }
                    }
                }
                let _ = conn.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
            })
            .map_err(|e| AppError::internal(format!("Failed spawning {thread_name}: {e}")))?;

        Ok(Self {
            tx,
            thread: std::sync::Mutex::new(Some(handle)),
        })
    }

    async fn write<F, R>(&self, f: F) -> AppResult<R>
    where
        F: FnOnce(&Transaction<'_>) -> AppResult<R> + Send + 'static,
        R: Send + 'static,
    {
        let (reply_tx, reply_rx) = oneshot::channel::<AppResult<R>>();
        let task: WriteTask = Box::new(move |conn: &mut Connection| {
            let res = (|| -> AppResult<R> {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(map_sqlite_err)?;
                let value = f(&tx)?;
                tx.commit().map_err(map_sqlite_err)?;
                Ok(value)
            })();
            let _ = reply_tx.send(res);
        });
        self.tx
            .send(WriterMessage::Execute(task))
            .map_err(|_| AppError::internal("SQLite writer thread is closed"))?;
        reply_rx
            .await
            .map_err(|_| AppError::internal("SQLite writer thread dropped reply channel"))?
    }

    /// Bounded synchronous write on the dedicated writer thread (used strictly by RexScript VM workers).
    /// Uses a 3-state atomic CAS (`PENDING -> STARTED` vs `PENDING -> CANCELLED`) so it is
    /// mathematically impossible to report failure on a transaction that later commits (H4):
    /// - If the caller times out while the task is still queued (`PENDING -> CANCELLED`), the writer
    ///   thread drops the task without executing any SQL statement.
    /// - If the writer thread has already claimed the task (`PENDING -> STARTED`), the caller waits
    ///   unconditionally for the exact ground-truth commit/rollback receipt (bounded internally by `busy_timeout = 1000`).
    fn write_sync_bounded<F, R>(&self, timeout: Duration, f: F) -> AppResult<R>
    where
        F: FnOnce(&Transaction<'_>) -> AppResult<R> + Send + 'static,
        R: Send + 'static,
    {
        const STATE_PENDING: u8 = 0;
        const STATE_STARTED: u8 = 1;
        const STATE_CANCELLED: u8 = 2;

        let queue_deadline = Instant::now() + timeout;
        let state = Arc::new(AtomicU8::new(STATE_PENDING));
        let state_worker = state.clone();
        let (reply_tx, reply_rx) = bounded::<AppResult<R>>(1);
        let reply_tx_exp = reply_tx.clone();
        let task: WriteTask = Box::new(move |conn: &mut Connection| {
            // Atomically claim execution; if caller already timed out and set CANCELLED, do NOT run!
            if state_worker
                .compare_exchange(
                    STATE_PENDING,
                    STATE_STARTED,
                    Ordering::SeqCst,
                    Ordering::SeqCst,
                )
                .is_err()
            {
                return;
            }
            let _ = conn.execute_batch("PRAGMA busy_timeout = 1000;");
            let res = (|| -> AppResult<R> {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(map_sqlite_err)?;
                let value = f(&tx)?;
                tx.commit().map_err(map_sqlite_err)?;
                Ok(value)
            })();
            let _ = conn.execute_batch("PRAGMA busy_timeout = 5000;");
            let _ = reply_tx.send(res);
        });
        let on_expired = Box::new(move || {
            let _ = reply_tx_exp.send(Err(AppError::retryable(
                "storage.busy",
                "Synchronous SQLite write queue budget expired before transaction start",
            )));
        });
        self.tx
            .send(WriterMessage::ExecuteBounded {
                deadline: queue_deadline,
                task,
                on_expired,
            })
            .map_err(|_| AppError::internal("SQLite writer thread is closed"))?;
        match reply_rx.recv_timeout(timeout) {
            Ok(res) => res,
            Err(RecvTimeoutError::Timeout) => {
                // Attempt to cancel BEFORE writer starts the transaction
                if state
                    .compare_exchange(
                        STATE_PENDING,
                        STATE_CANCELLED,
                        Ordering::SeqCst,
                        Ordering::SeqCst,
                    )
                    .is_ok()
                {
                    return Err(AppError::retryable(
                        "storage.busy",
                        "Synchronous SQLite write timed out before transaction start",
                    ));
                }
                // Writer already claimed STATE_STARTED: wait unconditionally for exact commit/rollback receipt!
                reply_rx.recv().map_err(|_| {
                    AppError::internal("SQLite writer thread dropped synchronous reply channel")
                })?
            }
            Err(RecvTimeoutError::Disconnected) => Err(AppError::internal(
                "SQLite writer thread dropped synchronous reply channel",
            )),
        }
    }

    /// Bounded synchronous read on the dedicated writer thread to guarantee read-your-own-writes
    /// immediately after `write_sync_bounded` in RexScript VM workers.
    fn read_sync_bounded<F, R>(&self, timeout: Duration, f: F) -> AppResult<R>
    where
        F: FnOnce(&Connection) -> AppResult<R> + Send + 'static,
        R: Send + 'static,
    {
        let deadline = Instant::now() + timeout;
        let (reply_tx, reply_rx) = bounded::<AppResult<R>>(1);
        let reply_tx_exp = reply_tx.clone();
        let task: WriteTask = Box::new(move |conn: &mut Connection| {
            let _ = conn.execute_batch("PRAGMA busy_timeout = 1000;");
            let res = f(conn);
            let _ = conn.execute_batch("PRAGMA busy_timeout = 5000;");
            let _ = reply_tx.send(res);
        });
        let on_expired = Box::new(move || {
            let _ = reply_tx_exp.send(Err(AppError::retryable(
                "storage.busy",
                "Synchronous SQLite read budget expired",
            )));
        });
        self.tx
            .send(WriterMessage::ExecuteBounded {
                deadline,
                task,
                on_expired,
            })
            .map_err(|_| AppError::internal("SQLite writer thread is closed"))?;
        match reply_rx.recv_timeout(timeout) {
            Ok(res) => res,
            Err(RecvTimeoutError::Timeout) => Err(AppError::retryable(
                "storage.busy",
                "Synchronous SQLite read timed out",
            )),
            Err(RecvTimeoutError::Disconnected) => Err(AppError::internal(
                "SQLite writer thread dropped synchronous reply channel",
            )),
        }
    }

    async fn shutdown(&self) {
        let (tx, rx) = oneshot::channel();
        if self.tx.send(WriterMessage::Shutdown(tx)).is_ok() {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(2), rx).await;
        }
        let handle = self.thread.lock().ok().and_then(|mut g| g.take());
        if let Some(handle) = handle {
            let _ = tokio::task::spawn_blocking(move || {
                let _ = handle.join();
            })
            .await;
        }
    }
}

/// Unified persistence manager holding `rex.db` (strict migrations) and `cache.db` (rebuildable).
#[derive(Clone)]
pub struct Db {
    inner: Arc<DbInner>,
}

struct DbInner {
    data_dir: PathBuf,
    main_path: PathBuf,
    cache_path: PathBuf,
    main_writer: WriterHandle,
    main_readers: ReadPool,
    cache_writer: WriterHandle,
    cache_readers: ReadPool,
    closed: AtomicBool,
}

impl Db {
    /// Open (or initialize & migrate) `rex.db` and `cache.db` inside `data_dir`.
    /// Intended to be called synchronously during Tauri `setup`.
    pub fn open_in_dir(data_dir: &Path) -> AppResult<Self> {
        Self::open_with_dirs(data_dir, data_dir)
    }

    pub fn open_with_dirs(data_dir: &Path, cache_dir: &Path) -> AppResult<Self> {
        fs::create_dir_all(data_dir).map_err(|e| {
            AppError::non_retryable(
                "storage.io",
                format!(
                    "Failed to create local data directory '{}': {e}",
                    data_dir.display()
                ),
            )
        })?;

        let main_path = data_dir.join("rex.db");
        fs::create_dir_all(cache_dir).map_err(|e| {
            AppError::non_retryable(
                "storage.io",
                format!("Failed to create cache directory: {e}"),
            )
        })?;
        let cache_path = cache_dir.join("cache.db");

        let main_conn = open_and_migrate_main(&main_path, MAIN_MIGRATIONS)?;
        let main_readers = ReadPool::open(&main_path, READ_POOL_SIZE)?;
        let main_writer = WriterHandle::spawn("db-writer", main_conn)?;

        let cache_conn = open_or_rebuild_cache(&cache_path)?;
        let cache_readers = ReadPool::open(&cache_path, READ_POOL_SIZE)?;
        let cache_writer = WriterHandle::spawn("cache-db-writer", cache_conn)?;

        info!(
            main_db = %main_path.display(),
            cache_db = %cache_path.display(),
            "Initialized SQLite persistence (rex.db + cache.db)"
        );

        Ok(Self {
            inner: Arc::new(DbInner {
                data_dir: data_dir.to_path_buf(),
                main_path,
                cache_path,
                main_writer,
                main_readers,
                cache_writer,
                cache_readers,
                closed: AtomicBool::new(false),
            }),
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.inner.data_dir
    }

    pub fn main_db_path(&self) -> &Path {
        &self.inner.main_path
    }

    pub fn cache_dir(&self) -> &Path {
        self.inner
            .cache_path
            .parent()
            .expect("cache DB has a parent")
    }

    pub fn cache_db_path(&self) -> &Path {
        &self.inner.cache_path
    }

    /// Execute a write transaction (`BEGIN IMMEDIATE`) on `rex.db`.
    pub async fn write<F, R>(&self, f: F) -> AppResult<R>
    where
        F: FnOnce(&Transaction<'_>) -> AppResult<R> + Send + 'static,
        R: Send + 'static,
    {
        if self.inner.closed.load(Ordering::SeqCst) {
            return Err(AppError::non_retryable(
                "storage.closed",
                "Database is closed",
            ));
        }
        self.inner.main_writer.write(f).await
    }

    /// Execute a read-only query on `rex.db` via the bounded read pool.
    pub async fn read<F, R>(&self, f: F) -> AppResult<R>
    where
        F: FnOnce(&Connection) -> AppResult<R> + Send + 'static,
        R: Send + 'static,
    {
        if self.inner.closed.load(Ordering::SeqCst) {
            return Err(AppError::non_retryable(
                "storage.closed",
                "Database is closed",
            ));
        }
        self.inner.main_readers.read(f).await
    }

    /// Bounded synchronous write on `rex.db` for RexScript VM worker threads (B2).
    pub fn write_sync_bounded<F, R>(&self, timeout: Duration, f: F) -> AppResult<R>
    where
        F: FnOnce(&Transaction<'_>) -> AppResult<R> + Send + 'static,
        R: Send + 'static,
    {
        if self.inner.closed.load(Ordering::SeqCst) {
            return Err(AppError::non_retryable(
                "storage.closed",
                "Database is closed",
            ));
        }
        self.inner.main_writer.write_sync_bounded(timeout, f)
    }

    /// Bounded synchronous read on `rex.db` writer thread for read-after-write consistency (B2).
    pub fn read_sync_bounded<F, R>(&self, timeout: Duration, f: F) -> AppResult<R>
    where
        F: FnOnce(&Connection) -> AppResult<R> + Send + 'static,
        R: Send + 'static,
    {
        if self.inner.closed.load(Ordering::SeqCst) {
            return Err(AppError::non_retryable(
                "storage.closed",
                "Database is closed",
            ));
        }
        self.inner.main_writer.read_sync_bounded(timeout, f)
    }

    /// Execute a write transaction (`BEGIN IMMEDIATE`) on `cache.db`.
    pub async fn cache_write<F, R>(&self, f: F) -> AppResult<R>
    where
        F: FnOnce(&Transaction<'_>) -> AppResult<R> + Send + 'static,
        R: Send + 'static,
    {
        if self.inner.closed.load(Ordering::SeqCst) {
            return Err(AppError::non_retryable(
                "storage.closed",
                "Database is closed",
            ));
        }
        self.inner.cache_writer.write(f).await
    }

    /// Execute a read-only query on `cache.db`.
    pub async fn cache_read<F, R>(&self, f: F) -> AppResult<R>
    where
        F: FnOnce(&Connection) -> AppResult<R> + Send + 'static,
        R: Send + 'static,
    {
        if self.inner.closed.load(Ordering::SeqCst) {
            return Err(AppError::non_retryable(
                "storage.closed",
                "Database is closed",
            ));
        }
        self.inner.cache_readers.read(f).await
    }

    /// Non-blocking passive WAL checkpoint for both `rex.db` and `cache.db` (Phase 4 §3.3).
    pub async fn wal_checkpoint_passive(&self) -> AppResult<()> {
        if self.inner.closed.load(Ordering::SeqCst) {
            return Ok(());
        }
        let _ = self
            .write(|tx| {
                let _ = tx.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
                Ok(())
            })
            .await;
        let _ = self
            .cache_write(|tx| {
                let _ = tx.execute_batch("PRAGMA wal_checkpoint(PASSIVE);");
                Ok(())
            })
            .await;
        Ok(())
    }

    /// Gracefully checkpoint and close writers during app shutdown (B9).
    pub async fn close(&self) {
        if self.inner.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        self.inner.cache_writer.shutdown().await;
        self.inner.main_writer.shutdown().await;
        info!("Closed SQLite writer threads cleanly");
    }
}

pub fn map_sqlite_err(err: rusqlite::Error) -> AppError {
    match &err {
        rusqlite::Error::SqliteFailure(ffi_err, _) => {
            use rusqlite::ErrorCode;
            match ffi_err.code {
                ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => {
                    AppError::retryable("storage.busy", format!("Database busy: {err}"))
                }
                ErrorCode::ConstraintViolation => AppError::non_retryable(
                    "storage.constraint",
                    format!("Constraint error: {err}"),
                ),
                _ => AppError::non_retryable("storage.sqlite", format!("SQLite error: {err}")),
            }
        }
        rusqlite::Error::QueryReturnedNoRows => {
            AppError::non_retryable("storage.notFound", "Requested record not found")
        }
        _ => AppError::non_retryable("storage.sqlite", format!("SQLite error: {err}")),
    }
}

fn apply_common_pragmas(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;
         PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;
         PRAGMA trusted_schema = OFF;",
    )
    .map_err(map_sqlite_err)?;
    Ok(())
}

fn open_readonly_connection(path: &Path) -> AppResult<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(path, flags).map_err(map_sqlite_err)?;
    apply_common_pragmas(&conn)?;
    conn.execute_batch("PRAGMA query_only = ON;")
        .map_err(map_sqlite_err)?;
    Ok(conn)
}

fn open_and_migrate_main(path: &Path, migrations: &[Migration]) -> AppResult<Connection> {
    let existed = path.exists();
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut conn = Connection::open_with_flags(path, flags).map_err(map_sqlite_err)?;
    apply_common_pragmas(&conn)?;
    let latest_version = migrations.last().map(|m| m.version).unwrap_or(0);
    let current_version: u32 = conn
        .query_row("PRAGMA user_version;", [], |row| row.get(0))
        .map_err(map_sqlite_err)?;

    if current_version > latest_version {
        return Err(AppError::new(
            "storage.downgradeBlocked",
            format!(
                "Database schema version v{current_version} is newer than this application supports (v{latest_version}). Please upgrade Rex for Windows."
            ),
            false,
            Some(serde_json::json!({
                "dbVersion": current_version,
                "supportedVersion": latest_version,
            })),
        ));
    }

    conn.execute_batch(&format!(
        "PRAGMA journal_mode = WAL;
         PRAGMA application_id = {MAIN_DB_APPLICATION_ID};"
    ))
    .map_err(map_sqlite_err)?;

    if current_version < latest_version {
        if existed && current_version > 0 {
            backup_before_upgrade(&conn, path, current_version)?;
        }
        for migration in migrations.iter().filter(|m| m.version > current_version) {
            info!(
                version = migration.version,
                "Applying rex.db SQLite migration"
            );
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(map_sqlite_err)?;
            tx.execute_batch(migration.sql).map_err(map_sqlite_err)?;
            tx.execute_batch(&format!("PRAGMA user_version = {};", migration.version))
                .map_err(map_sqlite_err)?;
            tx.commit().map_err(map_sqlite_err)?;
        }
    }

    Ok(conn)
}

fn backup_before_upgrade(conn: &Connection, db_path: &Path, from_version: u32) -> AppResult<()> {
    let parent = db_path.parent().unwrap_or_else(|| Path::new("."));
    let backup_path = parent.join(format!("rex.db.bak-v{from_version}"));
    if backup_path.exists() {
        let _ = fs::remove_file(&backup_path);
    }
    let backup_str = backup_path.to_string_lossy().replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{backup_str}';"))
        .map_err(|e| {
            AppError::non_retryable(
                "storage.backupFailed",
                format!(
                    "Failed to create pre-upgrade backup '{}': {e}",
                    backup_path.display()
                ),
            )
        })?;
    info!(backup = %backup_path.display(), from_version, "Created pre-upgrade SQLite backup");
    Ok(())
}

fn open_or_rebuild_cache(path: &Path) -> AppResult<Connection> {
    match try_open_cache(path) {
        Ok(conn) => Ok(conn),
        Err(err) if is_rebuildable_cache_error(&err) => {
            warn!(error = %err, path = %path.display(), "Rebuilding cache.db from scratch");
            remove_sqlite_files(path);
            if let Some(parent) = path.parent() {
                cleanup_image_cache_dir_best_effort(&parent.join("image-cache"));
            }
            try_open_cache(path)
        }
        Err(err) => Err(err),
    }
}

fn cleanup_image_cache_dir_best_effort(dir: &Path) {
    let Ok(meta) = fs::symlink_metadata(dir) else {
        return;
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(m) = fs::symlink_metadata(&p) else {
            continue;
        };
        if m.file_type().is_symlink() {
            continue;
        }
        if m.is_dir() {
            cleanup_image_cache_dir_best_effort(&p);
            let _ = fs::remove_dir(&p);
        } else if m.is_file() {
            let _ = fs::remove_file(&p);
        }
    }
}

fn is_rebuildable_cache_error(err: &AppError) -> bool {
    if err.code == "storage.cacheVersionMismatch" {
        return true;
    }
    if err.code == "storage.sqlite" {
        let lower = err.message.to_ascii_lowercase();
        return lower.contains("not a database")
            || lower.contains("malformed")
            || lower.contains("corrupt");
    }
    false
}

fn remove_sqlite_files(path: &Path) {
    let _ = fs::remove_file(path);
    let wal = PathBuf::from(format!("{}-wal", path.display()));
    let shm = PathBuf::from(format!("{}-shm", path.display()));
    let _ = fs::remove_file(wal);
    let _ = fs::remove_file(shm);
}

fn try_open_cache(path: &Path) -> AppResult<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let mut conn = Connection::open_with_flags(path, flags).map_err(map_sqlite_err)?;
    apply_common_pragmas(&conn)?;
    conn.execute_batch(&format!(
        "PRAGMA journal_mode = WAL;
         PRAGMA application_id = {CACHE_DB_APPLICATION_ID};"
    ))
    .map_err(map_sqlite_err)?;

    let current_version: u32 = conn
        .query_row("PRAGMA user_version;", [], |row| row.get(0))
        .map_err(map_sqlite_err)?;

    if current_version == LATEST_CACHE_SCHEMA_VERSION {
        return Ok(conn);
    }
    if current_version > LATEST_CACHE_SCHEMA_VERSION {
        return Err(AppError::non_retryable(
            "storage.cacheVersionMismatch",
            format!("cache.db version v{current_version} != v{LATEST_CACHE_SCHEMA_VERSION}"),
        ));
    }

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(map_sqlite_err)?;
    for (version, sql) in [
        (1, CACHE_SCHEMA_SQL),
        (2, CACHE_V2_MIGRATION_SQL),
        (3, CACHE_V3_MIGRATION_SQL),
        (4, CACHE_V4_MIGRATION_SQL),
    ] {
        if current_version < version {
            tx.execute_batch(sql).map_err(map_sqlite_err)?;
        }
    }
    tx.execute_batch(&format!(
        "PRAGMA user_version = {LATEST_CACHE_SCHEMA_VERSION};"
    ))
    .map_err(map_sqlite_err)?;
    tx.commit().map_err(map_sqlite_err)?;
    Ok(conn)
}

/// Stored catalog configuration row (no plaintext secrets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogRow {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub server_url: String,
    pub latest_server_url: String,
    pub backup_urls: Vec<String>,
    pub allow_http: bool,
    pub user_name: String,
    pub user_id: String,
    pub server_id: String,
    pub device_id: String,
    pub password_ref: Option<String>,
    pub token_ref: Option<String>,
    pub auth_state: String,
    pub prefer_original_strm: bool,
    pub rev: i64,
    pub created_at: i64,
    pub modified_at: i64,
    pub deleted_at: Option<i64>,
}

/// Stored SMB share configuration row (no plaintext secrets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmbShareRow {
    pub id: String,
    pub name: String,
    pub host: String,
    pub host_norm: String,
    pub port: u16,
    pub share: String,
    pub share_norm: String,
    pub root_path: String,
    pub root_path_norm: String,
    pub auth_mode: String,
    pub user_name: Option<String>,
    pub domain: Option<String>,
    pub secret_ref: Option<String>,
    pub aliases: Vec<String>,
    pub rev: i64,
    pub created_at: i64,
    pub modified_at: i64,
}

/// Stored user media state projection row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserMediaStateRow {
    pub catalog_id: String,
    pub item_id: String,
    pub is_favorite: bool,
    pub is_watchlisted: bool,
    pub played: bool,
    pub play_count: i64,
    pub position_ticks: i64,
    pub last_played_at: Option<i64>,
    pub hidden_from_resume: bool,
    pub server_synced_at: Option<i64>,
    pub dirty_mask: i64,
}

/// Outbox entry for resilient server sync.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncOutboxRow {
    pub id: String,
    pub dedupe_key: String,
    pub catalog_id: String,
    pub kind: String,
    pub item_id: String,
    pub payload_json: String,
    pub attempts: i64,
    pub next_attempt_at: i64,
    pub last_error: Option<String>,
    pub created_at: i64,
}

/// Setting entry returned from `app_settings`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingRecord {
    pub key: String,
    pub value: serde_json::Value,
    pub rev: i64,
    pub modified_at: i64,
}

/// Ensure a revision stays within JS safe integer range (`<= 2^53 - 1`).
pub fn check_safe_rev(rev: i64) -> AppResult<i64> {
    if !(0..=MAX_JS_SAFE_REV).contains(&rev) {
        return Err(AppError::invalid_arg(format!(
            "Revision {rev} is outside JS safe integer range"
        )));
    }
    Ok(rev)
}

/// Default sections JSON seeded for bootstrap home boards (§1.2).
pub const DEFAULT_BOARD_SECTIONS_JSON: &str = r#"[{"sectionId":"sec-resume","title":"继续观看","style":"fullWidthWatchProgress","visible":true,"maxItems":20,"source":{"kind":"drivemby","preset":"resume"}},{"sectionId":"sec-latest","title":"最近添加","style":"fullWidthPoster","visible":true,"maxItems":20,"source":{"kind":"drivemby","preset":"latest"}},{"sectionId":"sec-library","title":"电影与剧集","style":"posterWall","visible":true,"maxItems":30,"source":{"kind":"drivemby","preset":"movies"}}]"#;

impl Db {
    /// Idempotent startup bootstrap (§1.2):
    /// - Ensures at least one environment (`env-default`) and one home board (`board-default`) exist.
    /// - Repairs missing `active_board_id` or `interface.activeEnvironmentId`.
    /// - Cleans up orphaned avatar files inside `%LOCALAPPDATA%/avatars/`.
    pub async fn ensure_bootstrap_defaults(&self) -> AppResult<()> {
        let now = now_unix_ms();
        let live_avatars: Vec<String> = self
            .write(move |tx| {
                let mut stmt = tx
                    .prepare("SELECT id, active_board_id FROM environments ORDER BY sort_order ASC, created_at ASC")
                    .map_err(map_sqlite_err)?;
                let mut envs: Vec<(String, Option<String>)> = stmt
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                    .map_err(map_sqlite_err)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(map_sqlite_err)?;
                drop(stmt);

                if envs.is_empty() {
                    tx.execute(
                        "INSERT INTO environments (
                            id, name, avatar_id, custom_avatar_path, active_board_id,
                            sidebar_config_json, last_route_json, sort_order, rev, created_at, modified_at
                         ) VALUES ('env-default', '默认环境', 'avatar-1', NULL, 'board-default', '{}', '{\"name\":\"home\"}', 0, 1, ?1, ?1)",
                        rusqlite::params![now],
                    )
                    .map_err(map_sqlite_err)?;
                    tx.execute(
                        "INSERT INTO home_boards (
                            id, environment_id, name, source_type, source_url, locked, schema_version,
                            sections_json, last_synced_at, last_sync_error, sort_order, rev, created_at, modified_at
                         ) VALUES ('board-default', 'env-default', '首页', 'custom', NULL, 0, 1, ?1, NULL, NULL, 0, 1, ?2, ?2)",
                        rusqlite::params![DEFAULT_BOARD_SECTIONS_JSON, now],
                    )
                    .map_err(map_sqlite_err)?;
                    envs.push(("env-default".to_string(), Some("board-default".to_string())));
                } else {
                    for (env_id, active_board_id) in &envs {
                        let mut bstmt = tx
                            .prepare("SELECT id FROM home_boards WHERE environment_id = ?1 ORDER BY sort_order ASC, created_at ASC")
                            .map_err(map_sqlite_err)?;
                        let board_ids: Vec<String> = bstmt
                            .query_map([env_id], |r| r.get(0))
                            .map_err(map_sqlite_err)?
                            .collect::<Result<Vec<_>, _>>()
                            .map_err(map_sqlite_err)?;
                        drop(bstmt);

                        if board_ids.is_empty() {
                            let board_default_taken: bool = tx
                                .query_row(
                                    "SELECT EXISTS(SELECT 1 FROM home_boards WHERE id = 'board-default')",
                                    [],
                                    |r| r.get::<_, i64>(0),
                                )
                                .map_err(map_sqlite_err)?
                                != 0;
                            let new_board_id = if env_id == "env-default" && !board_default_taken {
                                "board-default".to_string()
                            } else {
                                format!("board-{}", uuid::Uuid::new_v4())
                            };
                            tx.execute(
                                "INSERT INTO home_boards (
                                    id, environment_id, name, source_type, source_url, locked, schema_version,
                                    sections_json, last_synced_at, last_sync_error, sort_order, rev, created_at, modified_at
                                 ) VALUES (?1, ?2, '首页', 'custom', NULL, 0, 1, ?3, NULL, NULL, 0, 1, ?4, ?4)",
                                rusqlite::params![new_board_id, env_id, DEFAULT_BOARD_SECTIONS_JSON, now],
                            )
                            .map_err(map_sqlite_err)?;
                            tx.execute(
                                "UPDATE environments SET active_board_id = ?1, modified_at = ?2 WHERE id = ?3",
                                rusqlite::params![new_board_id, now, env_id],
                            )
                            .map_err(map_sqlite_err)?;
                        } else {
                            let valid = active_board_id
                                .as_deref()
                                .is_some_and(|bid| board_ids.iter().any(|x| x == bid));
                            if !valid {
                                tx.execute(
                                    "UPDATE environments SET active_board_id = ?1, modified_at = ?2 WHERE id = ?3",
                                    rusqlite::params![&board_ids[0], now, env_id],
                                )
                                .map_err(map_sqlite_err)?;
                            }
                        }
                    }
                }

                // Ensure `app_settings["interface.activeEnvironmentId"]` points to an existing environment.
                let first_env_id = envs[0].0.clone();
                let cur_active_json: Option<String> = tx
                    .query_row(
                        "SELECT value_json FROM app_settings WHERE key = 'interface.activeEnvironmentId'",
                        [],
                        |r| r.get(0),
                    )
                    .ok();
                let active_valid = cur_active_json
                    .as_deref()
                    .and_then(|s| serde_json::from_str::<Option<String>>(s).ok().flatten())
                    .is_some_and(|eid| envs.iter().any(|(id, _)| id == &eid));
                if !active_valid {
                    let encoded = serde_json::to_string(&first_env_id)
                        .map_err(|e| AppError::internal(e.to_string()))?;
                    tx.execute(
                        "INSERT INTO app_settings (key, value_json, rev, modified_at)
                         VALUES ('interface.activeEnvironmentId', ?1, 1, ?2)
                         ON CONFLICT(key) DO UPDATE SET
                             value_json = excluded.value_json,
                             rev = rev + 1,
                             modified_at = excluded.modified_at",
                        rusqlite::params![encoded, now],
                    )
                    .map_err(map_sqlite_err)?;
                }

                let mut astmt = tx
                    .prepare("SELECT custom_avatar_path FROM environments WHERE custom_avatar_path IS NOT NULL")
                    .map_err(map_sqlite_err)?;
                let avatars: Vec<String> = astmt
                    .query_map([], |r| r.get(0))
                    .map_err(map_sqlite_err)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(map_sqlite_err)?;
                Ok(avatars)
            })
            .await?;

        // Clean orphan avatar files in `%LOCALAPPDATA%/avatars/` (never follow symlinks).
        let avatars_dir = self.data_dir().join("avatars");
        tokio::task::spawn_blocking(move || {
            let Ok(meta) = fs::symlink_metadata(&avatars_dir) else {
                return;
            };
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return;
            }
            let live_set: std::collections::HashSet<String> = live_avatars.into_iter().collect();
            let Ok(entries) = fs::read_dir(&avatars_dir) else {
                return;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                let Ok(m) = fs::symlink_metadata(&p) else {
                    continue;
                };
                if m.file_type().is_symlink() || !m.is_file() {
                    continue;
                }
                if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                    if !live_set.contains(fname) {
                        let _ = fs::remove_file(&p);
                    }
                }
            }
        })
        .await
        .map_err(|e| AppError::internal(format!("Avatar GC task failed: {e}")))?;

        Ok(())
    }

    /// Collect all live secret references currently referenced in `rex.db` for orphan GC.
    pub async fn collect_referenced_secret_refs(&self) -> AppResult<Vec<String>> {
        self.read(|conn| {
            let mut refs = Vec::new();
            let queries = [
                "SELECT password_ref FROM catalogs WHERE password_ref IS NOT NULL AND deleted_at IS NULL",
                "SELECT token_ref FROM catalogs WHERE token_ref IS NOT NULL AND deleted_at IS NULL",
                "SELECT secret_ref FROM smb_shares WHERE secret_ref IS NOT NULL",
                "SELECT token_ref FROM agent_bindings WHERE token_ref IS NOT NULL",
                "SELECT secret_ref FROM module_global_params WHERE secret_ref IS NOT NULL",
                "SELECT api_key_ref FROM tmdb_config WHERE api_key_ref IS NOT NULL",
                "SELECT secret_ref FROM service_configs WHERE secret_ref IS NOT NULL",
                "SELECT secondary_secret_ref FROM service_configs WHERE secondary_secret_ref IS NOT NULL",
            ];
            for sql in queries {
                let mut stmt = conn.prepare(sql).map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map([], |row| row.get::<_, String>(0))
                    .map_err(map_sqlite_err)?;
                for row in rows {
                    refs.push(row.map_err(map_sqlite_err)?);
                }
            }
            Ok(refs)
        })
        .await
    }

    pub async fn get_setting_raw(&self, key: &str) -> AppResult<Option<SettingRecord>> {
        let key = key.to_string();
        self.read(move |conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT key, value_json, rev, modified_at FROM app_settings WHERE key = ?1",
                )
                .map_err(map_sqlite_err)?;
            let mut rows = stmt.query([&key]).map_err(map_sqlite_err)?;
            if let Some(row) = rows.next().map_err(map_sqlite_err)? {
                let value_json: String = row.get(1).map_err(map_sqlite_err)?;
                let value = serde_json::from_str(&value_json).map_err(|e| {
                    AppError::non_retryable(
                        "storage.corruptJson",
                        format!("Invalid setting JSON: {e}"),
                    )
                })?;
                Ok(Some(SettingRecord {
                    key: row.get(0).map_err(map_sqlite_err)?,
                    value,
                    rev: row.get(2).map_err(map_sqlite_err)?,
                    modified_at: row.get(3).map_err(map_sqlite_err)?,
                }))
            } else {
                Ok(None)
            }
        })
        .await
    }

    pub async fn list_settings_raw(&self) -> AppResult<Vec<SettingRecord>> {
        self.read(|conn| {
            let mut stmt = conn
                .prepare("SELECT key, value_json, rev, modified_at FROM app_settings ORDER BY key")
                .map_err(map_sqlite_err)?;
            let rows = stmt
                .query_map([], |row| {
                    let key: String = row.get(0)?;
                    let value_json: String = row.get(1)?;
                    let rev: i64 = row.get(2)?;
                    let modified_at: i64 = row.get(3)?;
                    Ok((key, value_json, rev, modified_at))
                })
                .map_err(map_sqlite_err)?;
            let mut out = Vec::new();
            for item in rows {
                let (key, value_json, rev, modified_at) = item.map_err(map_sqlite_err)?;
                let value = serde_json::from_str(&value_json).unwrap_or(serde_json::Value::Null);
                out.push(SettingRecord {
                    key,
                    value,
                    rev,
                    modified_at,
                });
            }
            Ok(out)
        })
        .await
    }

    /// Optimistic-concurrency upsert for `app_settings`.
    /// When `expected_rev` is `None` or `0`, inserts if absent; otherwise requires matching `rev`.
    pub async fn set_setting_raw(
        &self,
        key: String,
        value_json: String,
        expected_rev: Option<i64>,
    ) -> AppResult<SettingRecord> {
        if let Some(rev) = expected_rev {
            check_safe_rev(rev)?;
        }
        let now = now_unix_ms();
        self.write(move |tx| {
            let existing: Option<i64> = tx
                .query_row(
                    "SELECT rev FROM app_settings WHERE key = ?1",
                    [&key],
                    |r| r.get(0),
                )
                .ok();

            let next_rev = match (existing, expected_rev) {
                (None, None | Some(0)) => {
                    tx.execute(
                        "INSERT INTO app_settings (key, value_json, rev, modified_at) VALUES (?1, ?2, 1, ?3)",
                        rusqlite::params![&key, &value_json, now],
                    )
                    .map_err(map_sqlite_err)?;
                    1
                }
                (None, Some(_)) => {
                    return Err(AppError::storage_conflict(0));
                }
                (Some(cur), Some(exp)) => {
                    if cur >= MAX_JS_SAFE_REV {
                        return Err(AppError::internal("Setting revision overflow"));
                    }
                    let changed = tx
                        .execute(
                            "UPDATE app_settings SET value_json = ?1, rev = rev + 1, modified_at = ?2 WHERE key = ?3 AND rev = ?4",
                            rusqlite::params![&value_json, now, &key, exp],
                        )
                        .map_err(map_sqlite_err)?;
                    if changed == 0 {
                        let current_rev: i64 = tx
                            .query_row(
                                "SELECT rev FROM app_settings WHERE key = ?1",
                                [&key],
                                |r| r.get(0),
                            )
                            .unwrap_or(cur);
                        return Err(AppError::storage_conflict(current_rev));
                    }
                    exp + 1
                }
                (Some(cur), None) => {
                    if cur >= MAX_JS_SAFE_REV {
                        return Err(AppError::internal("Setting revision overflow"));
                    }
                    tx.execute(
                        "UPDATE app_settings SET value_json = ?1, rev = rev + 1, modified_at = ?2 WHERE key = ?3",
                        rusqlite::params![&value_json, now, &key],
                    )
                    .map_err(map_sqlite_err)?;
                    cur + 1
                }
            };

            let value = serde_json::from_str(&value_json).unwrap_or(serde_json::Value::Null);
            Ok(SettingRecord {
                key,
                value,
                rev: next_rev,
                modified_at: now,
            })
        })
        .await
    }

    /// Atomically upsert a batch of settings in a single `BEGIN IMMEDIATE` transaction.
    /// Each tuple is `(key, canonical_value_json, expected_rev)`.
    pub async fn set_settings_batch_raw(
        &self,
        items: Vec<(String, String, Option<i64>)>,
    ) -> AppResult<Vec<SettingRecord>> {
        for (_, _, expected_rev) in &items {
            if let Some(rev) = *expected_rev {
                check_safe_rev(rev)?;
            }
        }
        let now = now_unix_ms();
        self.write(move |tx| {
            let mut results = Vec::with_capacity(items.len());
            for (key, value_json, expected_rev) in items {
                let existing: Option<i64> = tx
                    .query_row(
                        "SELECT rev FROM app_settings WHERE key = ?1",
                        [&key],
                        |r| r.get(0),
                    )
                    .ok();

                let next_rev = match (existing, expected_rev) {
                    (None, None | Some(0)) => {
                        tx.execute(
                            "INSERT INTO app_settings (key, value_json, rev, modified_at) VALUES (?1, ?2, 1, ?3)",
                            rusqlite::params![&key, &value_json, now],
                        )
                        .map_err(map_sqlite_err)?;
                        1
                    }
                    (None, Some(_)) => {
                        return Err(AppError::storage_conflict(0));
                    }
                    (Some(cur), Some(exp)) => {
                        if cur >= MAX_JS_SAFE_REV {
                            return Err(AppError::internal("Setting revision overflow"));
                        }
                        let changed = tx
                            .execute(
                                "UPDATE app_settings SET value_json = ?1, rev = rev + 1, modified_at = ?2 WHERE key = ?3 AND rev = ?4",
                                rusqlite::params![&value_json, now, &key, exp],
                            )
                            .map_err(map_sqlite_err)?;
                        if changed == 0 {
                            let current_rev: i64 = tx
                                .query_row(
                                    "SELECT rev FROM app_settings WHERE key = ?1",
                                    [&key],
                                    |r| r.get(0),
                                )
                                .unwrap_or(cur);
                            return Err(AppError::storage_conflict(current_rev));
                        }
                        exp + 1
                    }
                    (Some(cur), None) => {
                        if cur >= MAX_JS_SAFE_REV {
                            return Err(AppError::internal("Setting revision overflow"));
                        }
                        tx.execute(
                            "UPDATE app_settings SET value_json = ?1, rev = rev + 1, modified_at = ?2 WHERE key = ?3",
                            rusqlite::params![&value_json, now, &key],
                        )
                        .map_err(map_sqlite_err)?;
                        cur + 1
                    }
                };

                let value = serde_json::from_str(&value_json).unwrap_or(serde_json::Value::Null);
                results.push(SettingRecord {
                    key,
                    value,
                    rev: next_rev,
                    modified_at: now,
                });
            }
            Ok(results)
        })
        .await
    }

    /// List all non-deleted catalogs.
    pub async fn list_catalogs(&self) -> AppResult<Vec<CatalogRow>> {
        self.read(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, kind, name, server_url, latest_server_url, backup_urls_json, allow_http,
                            user_name, user_id, server_id, device_id, password_ref, token_ref, auth_state,
                            prefer_original_strm, rev, created_at, modified_at, deleted_at
                     FROM catalogs
                     WHERE deleted_at IS NULL
                     ORDER BY created_at ASC",
                )
                .map_err(map_sqlite_err)?;
            let rows = stmt.query_map([], map_catalog_row).map_err(map_sqlite_err)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(map_sqlite_err)?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn get_catalog(&self, catalog_id: &str) -> AppResult<Option<CatalogRow>> {
        let id = catalog_id.to_string();
        self.read(move |conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, kind, name, server_url, latest_server_url, backup_urls_json, allow_http,
                            user_name, user_id, server_id, device_id, password_ref, token_ref, auth_state,
                            prefer_original_strm, rev, created_at, modified_at, deleted_at
                     FROM catalogs
                     WHERE id = ?1 AND deleted_at IS NULL",
                )
                .map_err(map_sqlite_err)?;
            let mut rows = stmt.query([&id]).map_err(map_sqlite_err)?;
            if let Some(row) = rows.next().map_err(map_sqlite_err)? {
                Ok(Some(map_catalog_row(row).map_err(map_sqlite_err)?))
            } else {
                Ok(None)
            }
        })
        .await
    }

    pub async fn insert_catalog(&self, row: CatalogRow) -> AppResult<CatalogRow> {
        let backup_json = serde_json::to_string(&row.backup_urls)
            .map_err(|e| AppError::internal(format!("Failed serializing backup URLs: {e}")))?;
        let out = row.clone();
        self.write(move |tx| {
            tx.execute(
                "INSERT INTO catalogs (
                    id, kind, name, server_url, latest_server_url, backup_urls_json, allow_http,
                    user_name, user_id, server_id, device_id, password_ref, token_ref, auth_state,
                    prefer_original_strm, rev, created_at, modified_at, deleted_at
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",
                rusqlite::params![
                    row.id,
                    row.kind,
                    row.name,
                    row.server_url,
                    row.latest_server_url,
                    backup_json,
                    i32::from(row.allow_http),
                    row.user_name,
                    row.user_id,
                    row.server_id,
                    row.device_id,
                    row.password_ref,
                    row.token_ref,
                    row.auth_state,
                    i32::from(row.prefer_original_strm),
                    row.rev,
                    row.created_at,
                    row.modified_at,
                    row.deleted_at,
                ],
            )
            .map_err(map_sqlite_err)?;
            Ok(out)
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn update_catalog_auth_fields(
        &self,
        catalog_id: String,
        user_id: String,
        server_id: String,
        latest_server_url: String,
        backup_urls: Vec<String>,
        password_ref: Option<String>,
        token_ref: Option<String>,
        auth_state: String,
    ) -> AppResult<()> {
        let backup_json = serde_json::to_string(&backup_urls)
            .map_err(|e| AppError::internal(format!("Failed serializing backup URLs: {e}")))?;
        let now = now_unix_ms();
        self.write(move |tx| {
            tx.execute(
                "UPDATE catalogs
                 SET user_id = ?1, server_id = ?2, latest_server_url = ?3, backup_urls_json = ?4,
                     password_ref = COALESCE(?5, password_ref), token_ref = ?6, auth_state = ?7,
                     rev = rev + 1, modified_at = ?8
                 WHERE id = ?9",
                rusqlite::params![
                    user_id,
                    server_id,
                    latest_server_url,
                    backup_json,
                    password_ref,
                    token_ref,
                    auth_state,
                    now,
                    catalog_id,
                ],
            )
            .map_err(map_sqlite_err)?;
            Ok(())
        })
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn update_catalog_connection_fields(
        &self,
        catalog_id: String,
        name: String,
        server_url: String,
        latest_server_url: String,
        allow_http: bool,
        user_name: String,
        prefer_original_strm: bool,
    ) -> AppResult<()> {
        let now = now_unix_ms();
        self.write(move |tx| {
            tx.execute(
                "UPDATE catalogs
                 SET name = ?1, server_url = ?2, latest_server_url = ?3, allow_http = ?4,
                     user_name = ?5, prefer_original_strm = ?6, rev = rev + 1, modified_at = ?7
                 WHERE id = ?8",
                rusqlite::params![
                    name,
                    server_url,
                    latest_server_url,
                    i32::from(allow_http),
                    user_name,
                    i32::from(prefer_original_strm),
                    now,
                    catalog_id,
                ],
            )
            .map_err(map_sqlite_err)?;
            Ok(())
        })
        .await
    }

    pub async fn update_catalog_meta(
        &self,
        catalog_id: String,
        name: String,
        prefer_original_strm: bool,
    ) -> AppResult<()> {
        let now = now_unix_ms();
        self.write(move |tx| {
            tx.execute(
                "UPDATE catalogs
                 SET name = ?1, prefer_original_strm = ?2, rev = rev + 1, modified_at = ?3
                 WHERE id = ?4 AND deleted_at IS NULL",
                rusqlite::params![name, i32::from(prefer_original_strm), now, catalog_id],
            )
            .map_err(map_sqlite_err)?;
            Ok(())
        })
        .await
    }

    pub async fn update_catalog_state_only(
        &self,
        catalog_id: String,
        auth_state: String,
        clear_token_ref: bool,
        clear_password_ref: bool,
    ) -> AppResult<()> {
        let now = now_unix_ms();
        self.write(move |tx| {
            match (clear_token_ref, clear_password_ref) {
                (true, true) => {
                    tx.execute(
                        "UPDATE catalogs SET auth_state = ?1, token_ref = NULL, password_ref = NULL, rev = rev + 1, modified_at = ?2 WHERE id = ?3",
                        rusqlite::params![auth_state, now, catalog_id],
                    )
                    .map_err(map_sqlite_err)?;
                }
                (true, false) => {
                    tx.execute(
                        "UPDATE catalogs SET auth_state = ?1, token_ref = NULL, rev = rev + 1, modified_at = ?2 WHERE id = ?3",
                        rusqlite::params![auth_state, now, catalog_id],
                    )
                    .map_err(map_sqlite_err)?;
                }
                (false, true) => {
                    tx.execute(
                        "UPDATE catalogs SET auth_state = ?1, password_ref = NULL, rev = rev + 1, modified_at = ?2 WHERE id = ?3",
                        rusqlite::params![auth_state, now, catalog_id],
                    )
                    .map_err(map_sqlite_err)?;
                }
                (false, false) => {
                    tx.execute(
                        "UPDATE catalogs SET auth_state = ?1, rev = rev + 1, modified_at = ?2 WHERE id = ?3",
                        rusqlite::params![auth_state, now, catalog_id],
                    )
                    .map_err(map_sqlite_err)?;
                }
            }
            Ok(())
        })
        .await
    }

    pub async fn update_catalog_latest_url(
        &self,
        catalog_id: String,
        latest_server_url: String,
        backup_urls: Option<Vec<String>>,
    ) -> AppResult<()> {
        let backup_json = backup_urls
            .map(|urls| serde_json::to_string(&urls))
            .transpose()
            .map_err(|e| AppError::internal(format!("Failed serializing backup URLs: {e}")))?;
        let now = now_unix_ms();
        self.write(move |tx| {
            tx.execute(
                "UPDATE catalogs
                 SET latest_server_url = ?1,
                     backup_urls_json = COALESCE(?2, backup_urls_json),
                     modified_at = ?3
                 WHERE id = ?4",
                rusqlite::params![latest_server_url, backup_json, now, catalog_id],
            )
            .map_err(map_sqlite_err)?;
            Ok(())
        })
        .await
    }

    pub async fn delete_catalog(&self, catalog_id: String) -> AppResult<Option<CatalogRow>> {
        self.write(move |tx| {
            let existing = tx
                .query_row(
                    "SELECT id, kind, name, server_url, latest_server_url, backup_urls_json, allow_http,
                            user_name, user_id, server_id, device_id, password_ref, token_ref, auth_state,
                            prefer_original_strm, rev, created_at, modified_at, deleted_at
                     FROM catalogs WHERE id = ?1",
                    [&catalog_id],
                    map_catalog_row,
                )
                .ok();
            tx.execute("DELETE FROM catalogs WHERE id = ?1", [&catalog_id])
                .map_err(map_sqlite_err)?;
            Ok(existing)
        })
        .await
    }

    /// List all SMB shares.
    pub async fn list_smb_shares(&self) -> AppResult<Vec<SmbShareRow>> {
        self.read(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, name, host, host_norm, port, share, share_norm, root_path, root_path_norm,
                            auth_mode, user_name, domain, secret_ref, aliases_json, rev, created_at, modified_at
                     FROM smb_shares
                     ORDER BY created_at ASC",
                )
                .map_err(map_sqlite_err)?;
            let rows = stmt.query_map([], map_smb_share_row).map_err(map_sqlite_err)?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(map_sqlite_err)?);
            }
            Ok(out)
        })
        .await
    }

    pub async fn get_smb_share(&self, share_id: &str) -> AppResult<Option<SmbShareRow>> {
        let id = share_id.to_string();
        self.read(move |conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, name, host, host_norm, port, share, share_norm, root_path, root_path_norm,
                            auth_mode, user_name, domain, secret_ref, aliases_json, rev, created_at, modified_at
                     FROM smb_shares
                     WHERE id = ?1",
                )
                .map_err(map_sqlite_err)?;
            let mut rows = stmt.query([&id]).map_err(map_sqlite_err)?;
            if let Some(row) = rows.next().map_err(map_sqlite_err)? {
                Ok(Some(map_smb_share_row(row).map_err(map_sqlite_err)?))
            } else {
                Ok(None)
            }
        })
        .await
    }

    /// Insert or update an SMB share with `rev` optimistic locking on update.
    pub async fn upsert_smb_share(
        &self,
        mut row: SmbShareRow,
        expected_rev: Option<i64>,
    ) -> AppResult<SmbShareRow> {
        if let Some(rev) = expected_rev {
            check_safe_rev(rev)?;
        }
        let aliases_json = serde_json::to_string(&row.aliases)
            .map_err(|e| AppError::internal(format!("Failed serializing aliases: {e}")))?;
        let now = now_unix_ms();

        self.write(move |tx| {
            let existing_rev: Option<i64> = tx
                .query_row("SELECT rev FROM smb_shares WHERE id = ?1", [&row.id], |r| {
                    r.get(0)
                })
                .ok();

            match existing_rev {
                None => {
                    if let Some(exp) = expected_rev {
                        if exp != 0 {
                            return Err(AppError::storage_conflict(0));
                        }
                    }
                    row.rev = 1;
                    row.created_at = now;
                    row.modified_at = now;
                    tx.execute(
                        "INSERT INTO smb_shares (
                            id, name, host, host_norm, port, share, share_norm, root_path, root_path_norm,
                            auth_mode, user_name, domain, secret_ref, aliases_json, rev, created_at, modified_at
                         ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
                        rusqlite::params![
                            row.id,
                            row.name,
                            row.host,
                            row.host_norm,
                            i64::from(row.port),
                            row.share,
                            row.share_norm,
                            row.root_path,
                            row.root_path_norm,
                            row.auth_mode,
                            row.user_name,
                            row.domain,
                            row.secret_ref,
                            aliases_json,
                            row.rev,
                            row.created_at,
                            row.modified_at,
                        ],
                    )
                    .map_err(map_sqlite_err)?;
                    Ok(row)
                }
                Some(cur_rev) => {
                    let exp = expected_rev.unwrap_or(cur_rev);
                    let changed = tx
                        .execute(
                            "UPDATE smb_shares
                             SET name = ?1, host = ?2, host_norm = ?3, port = ?4, share = ?5, share_norm = ?6,
                                 root_path = ?7, root_path_norm = ?8, auth_mode = ?9, user_name = ?10,
                                 domain = ?11, secret_ref = ?12, aliases_json = ?13,
                                 rev = rev + 1, modified_at = ?14
                             WHERE id = ?15 AND rev = ?16",
                            rusqlite::params![
                                row.name,
                                row.host,
                                row.host_norm,
                                i64::from(row.port),
                                row.share,
                                row.share_norm,
                                row.root_path,
                                row.root_path_norm,
                                row.auth_mode,
                                row.user_name,
                                row.domain,
                                row.secret_ref,
                                aliases_json,
                                now,
                                row.id,
                                exp,
                            ],
                        )
                        .map_err(map_sqlite_err)?;
                    if changed == 0 {
                        let latest: i64 = tx
                            .query_row(
                                "SELECT rev FROM smb_shares WHERE id = ?1",
                                [&row.id],
                                |r| r.get(0),
                            )
                            .unwrap_or(cur_rev);
                        return Err(AppError::storage_conflict(latest));
                    }
                    row.rev = exp + 1;
                    row.modified_at = now;
                    Ok(row)
                }
            }
        })
        .await
    }

    pub async fn delete_smb_share(&self, share_id: String) -> AppResult<Option<SmbShareRow>> {
        self.write(move |tx| {
            let existing = tx
                .query_row(
                    "SELECT id, name, host, host_norm, port, share, share_norm, root_path, root_path_norm,
                            auth_mode, user_name, domain, secret_ref, aliases_json, rev, created_at, modified_at
                     FROM smb_shares WHERE id = ?1",
                    [&share_id],
                    map_smb_share_row,
                )
                .ok();
            tx.execute("DELETE FROM smb_shares WHERE id = ?1", [&share_id])
                .map_err(map_sqlite_err)?;
            Ok(existing)
        })
        .await
    }

    pub async fn has_pending_outbox_for_item(
        &self,
        catalog_id: &str,
        item_id: &str,
    ) -> AppResult<bool> {
        let cid = catalog_id.to_string();
        let iid = item_id.to_string();
        self.read(move |conn| {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sync_outbox WHERE catalog_id = ?1 AND item_id = ?2",
                    rusqlite::params![cid, iid],
                    |r| r.get(0),
                )
                .map_err(map_sqlite_err)?;
            Ok(count > 0)
        })
        .await
    }

    /// Return the most recent positive playback duration for each requested item.
    pub async fn get_known_runtime_ticks_map(
        &self,
        catalog_id: &str,
        item_ids: &[String],
    ) -> AppResult<HashMap<String, i64>> {
        const ITEMS_PER_QUERY: usize = 200;

        let mut ids: Vec<_> = item_ids.iter().filter(|id| !id.is_empty()).collect();
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        ids.sort_unstable();
        ids.dedup();
        let ids: Vec<_> = ids.into_iter().cloned().collect();
        let catalog_id = catalog_id.to_owned();

        self.read(move |conn| {
            let mut runtimes = HashMap::new();
            for chunk in ids.chunks(ITEMS_PER_QUERY) {
                let placeholders = vec!["?"; chunk.len()].join(", ");
                let sql = format!(
                    "SELECT item_id, runtime_ticks FROM playback_events
                     WHERE catalog_id = ?1 AND runtime_ticks > 0 AND item_id IN ({placeholders})
                     ORDER BY started_at DESC, rowid DESC"
                );
                let params =
                    std::iter::once(catalog_id.as_str()).chain(chunk.iter().map(String::as_str));
                let mut stmt = conn.prepare(&sql).map_err(map_sqlite_err)?;
                let rows = stmt
                    .query_map(rusqlite::params_from_iter(params), |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                    })
                    .map_err(map_sqlite_err)?;
                for row in rows {
                    let (item_id, runtime_ticks) = row.map_err(map_sqlite_err)?;
                    runtimes.entry(item_id).or_insert(runtime_ticks);
                }
            }
            Ok(runtimes)
        })
        .await
    }

    pub async fn get_user_media_state(
        &self,
        catalog_id: &str,
        item_id: &str,
    ) -> AppResult<Option<UserMediaStateRow>> {
        let cid = catalog_id.to_string();
        let iid = item_id.to_string();
        self.read(move |conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT catalog_id, item_id, is_favorite, is_watchlisted, played, play_count,
                            position_ticks, last_played_at, hidden_from_resume, server_synced_at, dirty_mask
                     FROM user_media_state
                     WHERE catalog_id = ?1 AND item_id = ?2",
                )
                .map_err(map_sqlite_err)?;
            let mut rows = stmt.query(rusqlite::params![cid, iid]).map_err(map_sqlite_err)?;
            if let Some(r) = rows.next().map_err(map_sqlite_err)? {
                Ok(Some(UserMediaStateRow {
                    catalog_id: r.get(0).map_err(map_sqlite_err)?,
                    item_id: r.get(1).map_err(map_sqlite_err)?,
                    is_favorite: r.get::<_, i64>(2).map_err(map_sqlite_err)? != 0,
                    is_watchlisted: r.get::<_, i64>(3).map_err(map_sqlite_err)? != 0,
                    played: r.get::<_, i64>(4).map_err(map_sqlite_err)? != 0,
                    play_count: r.get(5).map_err(map_sqlite_err)?,
                    position_ticks: r.get(6).map_err(map_sqlite_err)?,
                    last_played_at: r.get(7).map_err(map_sqlite_err)?,
                    hidden_from_resume: r.get::<_, i64>(8).map_err(map_sqlite_err)? != 0,
                    server_synced_at: r.get(9).map_err(map_sqlite_err)?,
                    dirty_mask: r.get(10).map_err(map_sqlite_err)?,
                }))
            } else {
                Ok(None)
            }
        })
        .await
    }
}

fn map_catalog_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CatalogRow> {
    let backup_json: String = row.get(5)?;
    let backup_urls: Vec<String> = serde_json::from_str(&backup_json).unwrap_or_default();
    Ok(CatalogRow {
        id: row.get(0)?,
        kind: row.get(1)?,
        name: row.get(2)?,
        server_url: row.get(3)?,
        latest_server_url: row.get(4)?,
        backup_urls,
        allow_http: row.get::<_, i64>(6)? != 0,
        user_name: row.get(7)?,
        user_id: row.get(8)?,
        server_id: row.get(9)?,
        device_id: row.get(10)?,
        password_ref: row.get(11)?,
        token_ref: row.get(12)?,
        auth_state: row.get(13)?,
        prefer_original_strm: row.get::<_, i64>(14)? != 0,
        rev: row.get(15)?,
        created_at: row.get(16)?,
        modified_at: row.get(17)?,
        deleted_at: row.get(18)?,
    })
}

fn map_smb_share_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SmbShareRow> {
    let aliases_json: String = row.get(13)?;
    let aliases: Vec<String> = serde_json::from_str(&aliases_json).unwrap_or_default();
    Ok(SmbShareRow {
        id: row.get(0)?,
        name: row.get(1)?,
        host: row.get(2)?,
        host_norm: row.get(3)?,
        port: row.get::<_, i64>(4)? as u16,
        share: row.get(5)?,
        share_norm: row.get(6)?,
        root_path: row.get(7)?,
        root_path_norm: row.get(8)?,
        auth_mode: row.get(9)?,
        user_name: row.get(10)?,
        domain: row.get(11)?,
        secret_ref: row.get(12)?,
        aliases,
        rev: row.get(14)?,
        created_at: row.get(15)?,
        modified_at: row.get(16)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(prefix: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let p = std::env::temp_dir().join(format!(
                "rex-db-test-{prefix}-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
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
    async fn known_runtime_lookup_skips_empty_input() {
        let dir = TempDir::new("runtime-empty");
        let db = Db::open_in_dir(&dir.0).unwrap();
        db.close().await;

        for ids in [vec![], vec![String::new()]] {
            assert!(db
                .get_known_runtime_ticks_map("cat", &ids)
                .await
                .unwrap()
                .is_empty());
        }
    }

    #[tokio::test]
    async fn known_runtime_lookup_selects_latest_positive_duration_in_catalog() {
        let dir = TempDir::new("runtime-latest");
        let db = Db::open_in_dir(&dir.0).unwrap();
        db.write(|tx| {
            tx.execute_batch(
                "INSERT INTO catalogs (id, kind, name, server_url, latest_server_url, user_name, device_id, created_at, modified_at)
                 VALUES ('cat-a', 'drivemby', 'A', '', '', '', 'a', 1, 1),
                        ('cat-b', 'drivemby', 'B', '', '', '', 'b', 1, 1);
                 INSERT INTO playback_events (id, session_uuid, catalog_id, item_id, started_at, runtime_ticks)
                 VALUES ('1', '1', 'cat-a', 'item', 10, 100),
                        ('2', '2', 'cat-a', 'item', 20, 200),
                        ('3', '3', 'cat-a', 'item', 20, 250),
                        ('4', '4', 'cat-a', 'item', 30, 0),
                        ('5', '5', 'cat-a', 'item', 40, -10),
                        ('6', '6', 'cat-a', 'item', 5, 500),
                        ('7', '7', 'cat-b', 'item', 50, 900),
                        ('8', '8', 'cat-b', 'other', 60, 800),
                        ('9', '9', 'cat-a', '', 70, 700),
                        ('10', '10', 'cat-a', 'zero', 80, 0);",
            )
            .map_err(map_sqlite_err)
        })
        .await
        .unwrap();

        let ids = ["item", "item", "other", "zero", ""].map(String::from);
        let runtimes = db.get_known_runtime_ticks_map("cat-a", &ids).await.unwrap();
        assert_eq!(runtimes, HashMap::from([("item".into(), 250)]));
        db.close().await;
    }

    #[tokio::test]
    async fn known_runtime_lookup_returns_items_across_chunks() {
        let dir = TempDir::new("runtime-chunks");
        let db = Db::open_in_dir(&dir.0).unwrap();
        db.write(|tx| {
            tx.execute_batch(
                "INSERT INTO catalogs (id, kind, name, server_url, latest_server_url, user_name, device_id, created_at, modified_at)
                 VALUES ('cat', 'drivemby', 'Catalog', '', '', '', 'device', 1, 1);",
            )
            .map_err(map_sqlite_err)?;
            let mut stmt = tx
                .prepare(
                    "INSERT INTO playback_events (id, session_uuid, catalog_id, item_id, started_at, runtime_ticks)
                     VALUES (?1, ?1, 'cat', ?1, 1, ?2)",
                )
                .map_err(map_sqlite_err)?;
            for index in 0..450 {
                stmt.execute(rusqlite::params![format!("item-{index:03}"), 100 + index])
                    .map_err(map_sqlite_err)?;
            }
            Ok(())
        })
        .await
        .unwrap();

        let ids: Vec<_> = (0..450).map(|index| format!("item-{index:03}")).collect();
        let runtimes = db.get_known_runtime_ticks_map("cat", &ids).await.unwrap();
        assert_eq!(runtimes.len(), ids.len());
        for (index, id) in ids.iter().enumerate() {
            assert_eq!(runtimes.get(id), Some(&(100 + index as i64)));
        }
        db.close().await;
    }

    #[tokio::test]
    async fn pragmas_wal_and_foreign_keys_verified_on_all_connections() {
        let dir = TempDir::new("pragmas");
        let db = Db::open_in_dir(&dir.0).unwrap();

        let (fk_w, jm_w, app_id): (i64, String, i32) = db
            .write(|tx| {
                let fk: i64 = tx
                    .query_row("PRAGMA foreign_keys;", [], |r| r.get(0))
                    .unwrap();
                let jm: String = tx
                    .query_row("PRAGMA journal_mode;", [], |r| r.get(0))
                    .unwrap();
                let app_id: i32 = tx
                    .query_row("PRAGMA application_id;", [], |r| r.get(0))
                    .unwrap();
                Ok((fk, jm, app_id))
            })
            .await
            .unwrap();
        assert_eq!(fk_w, 1);
        assert_eq!(jm_w.to_ascii_lowercase(), "wal");
        assert_eq!(app_id, MAIN_DB_APPLICATION_ID);

        // Verify both read connections enforce foreign_keys=1 and query_only=1.
        for _ in 0..4 {
            let (fk_r, qo_r): (i64, i64) = db
                .read(|conn| {
                    let fk: i64 = conn
                        .query_row("PRAGMA foreign_keys;", [], |r| r.get(0))
                        .unwrap();
                    let qo: i64 = conn
                        .query_row("PRAGMA query_only;", [], |r| r.get(0))
                        .unwrap();
                    Ok((fk, qo))
                })
                .await
                .unwrap();
            assert_eq!(fk_r, 1);
            assert_eq!(qo_r, 1);
        }

        // Verify foreign key enforcement actually blocks orphan user_media_state.
        let fk_err = db
            .write(|tx| {
                tx.execute(
                    "INSERT INTO user_media_state (catalog_id, item_id) VALUES ('missing-cat', 'item-1')",
                    [],
                )
                .map_err(map_sqlite_err)?;
                Ok(())
            })
            .await
            .unwrap_err();
        assert_eq!(fk_err.code, "storage.constraint");

        db.close().await;
    }

    #[test]
    fn phase5_upgrades_v4_business_data_and_v3_cache_in_place() {
        let dir = TempDir::new("phase5-v4");
        let main = dir.0.join("rex.db");
        let fresh = dir.0.join("fresh.db");
        let old = open_and_migrate_main(&main, &MAIN_MIGRATIONS[..4]).unwrap();
        old.execute_batch(
            "INSERT INTO catalogs (id, kind, name, server_url, latest_server_url, user_name, device_id, created_at, modified_at)
             VALUES ('cat', 'drivemby', 'Catalog', 'https://example.invalid', 'https://example.invalid', 'user', 'device', 1, 1);
             INSERT INTO skip_segments VALUES ('intro', 'cat', 'drivemby:cat:item:1', 1, 'intro', 'fromEnd', 0, 30000000, 'Intro', 10, 20);
             INSERT INTO track_selections (catalog_id, item_id, media_source_id, audio_lang, subtitle_delay_ms, updated_at)
             VALUES ('cat', '1', 'source', 'zho', -400, 20);",
        ).unwrap();
        drop(old);
        let db = open_and_migrate_main(&main, MAIN_MIGRATIONS).unwrap();
        let new = open_and_migrate_main(&fresh, MAIN_MIGRATIONS).unwrap();
        let schema = |conn: &Connection| {
            let mut stmt = conn
                .prepare("SELECT type, name, tbl_name, sql FROM sqlite_schema ORDER BY type, name")
                .unwrap();
            stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
        };
        assert_eq!(schema(&db), schema(&new));
        let backup = open_readonly_connection(&dir.0.join("rex.db.bak-v4")).unwrap();
        assert_eq!(
            backup
                .query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0))
                .unwrap(),
            4
        );
        let segment = db.query_row("SELECT source, episode, anchor, start_ticks, end_ticks, title, modified_at FROM skip_segments", [], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<i32>>(1)?, r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?, r.get::<_, i64>(4)?, r.get::<_, String>(5)?, r.get::<_, i64>(6)?))
        }).unwrap();
        assert_eq!(
            segment,
            (
                "manual".into(),
                None,
                "fromEnd".into(),
                0,
                30000000,
                "Intro".into(),
                20
            )
        );
        assert_eq!(
            db.query_row(
                "SELECT audio_delay_ms, subtitle_delay_ms FROM track_selections",
                [],
                |r| { Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)) }
            )
            .unwrap(),
            (0, -400)
        );
        db.execute(
            "UPDATE skip_segments SET kind = 'recap', episode = 2 WHERE id = 'intro'",
            [],
        )
        .unwrap();
        assert!(db
            .execute("UPDATE skip_segments SET source = 'emby'", [])
            .is_err());

        let cache = dir.0.join("cache.db");
        let old = Connection::open(&cache).unwrap();
        for sql in [
            CACHE_SCHEMA_SQL,
            CACHE_V2_MIGRATION_SQL,
            CACHE_V3_MIGRATION_SQL,
            "PRAGMA user_version = 3;
             INSERT INTO api_response_cache VALUES ('key', 'cat', 'genres', '{}', 100, 200);",
        ] {
            old.execute_batch(sql).unwrap();
        }
        drop(old);
        let db = try_open_cache(&cache).unwrap();
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))
                .unwrap(),
            4
        );
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM api_response_cache", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM skip_provider_cache", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }

    #[test]
    fn incremental_and_fresh_migrations_produce_identical_schema_and_backup_and_block_downgrade() {
        let dir = TempDir::new("migrations");
        let fresh_path = dir.0.join("fresh.db");
        let step_path = dir.0.join("step.db");

        let two_step = MAIN_MIGRATIONS;
        assert_eq!(two_step.last().unwrap().version, LATEST_MAIN_SCHEMA_VERSION);

        // Fresh 0 -> 2
        let fresh_conn = open_and_migrate_main(&fresh_path, two_step).unwrap();
        // Stepwise 0 -> 1 then 1 -> 2 (must create rex.db.bak-v1)
        let step_conn_v1 = open_and_migrate_main(&step_path, &two_step[..1]).unwrap();
        step_conn_v1.execute_batch(
            "PRAGMA application_id = 1;
             INSERT INTO catalogs (id, kind, name, server_url, latest_server_url, user_name, device_id, created_at, modified_at)
             VALUES ('cat', 'drivemby', 'Catalog', 'https://example.invalid', 'https://example.invalid', 'user', 'device', 1, 1);
             INSERT INTO sync_outbox (id, dedupe_key, catalog_id, kind, item_id, payload_json,
                                      attempts, next_attempt_at, created_at)
             VALUES ('stop', 'stop', 'cat', 'stopped', 'item', '{}', 4, 12, 1),
                    ('progress', 'progress', 'cat', 'progress', 'item', '{}', 1, 13, 1);",
        ).unwrap();
        drop(step_conn_v1);
        let step_conn_v2 = open_and_migrate_main(&step_path, two_step).unwrap();

        assert!(
            dir.0.join("rex.db.bak-v1").is_file(),
            "Upgrade from v1 to v2 must create rex.db.bak-v1 via VACUUM INTO"
        );
        for conn in [
            &step_conn_v2,
            &open_readonly_connection(&dir.0.join("rex.db.bak-v1")).unwrap(),
        ] {
            let rows = conn.query_row(
                "SELECT group_concat(id || ':' || attempts) FROM (SELECT * FROM sync_outbox ORDER BY rowid)",
                [],
                |row| row.get::<_, String>(0),
            ).unwrap();
            assert_eq!(rows, "stop:4,progress:1");
        }

        let dump_schema = |c: &Connection| -> Vec<(String, String, Option<String>)> {
            let mut stmt = c
                .prepare("SELECT type, name, sql FROM sqlite_schema ORDER BY type, name")
                .unwrap();
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        };
        assert_eq!(dump_schema(&fresh_conn), dump_schema(&step_conn_v2));
        drop(fresh_conn);
        drop(step_conn_v2);

        // Downgrade protection: opening v2 DB with v1 code must fail with storage.downgradeBlocked.
        let newer = Connection::open(&step_path).unwrap();
        newer
            .execute_batch("PRAGMA application_id = 112233; PRAGMA journal_mode = DELETE;")
            .unwrap();
        drop(newer);
        let err = open_and_migrate_main(&step_path, &two_step[..1]).unwrap_err();
        assert_eq!(err.code, "storage.downgradeBlocked");
        let newer = Connection::open(&step_path).unwrap();
        assert_eq!(
            newer
                .pragma_query_value(None, "application_id", |r| r.get::<_, i64>(0))
                .unwrap(),
            112233
        );
        assert_eq!(
            newer
                .pragma_query_value(None, "journal_mode", |r| r.get::<_, String>(0))
                .unwrap(),
            "delete"
        );
    }

    #[tokio::test]
    async fn optimistic_concurrency_conflict_returns_current_rev() {
        let dir = TempDir::new("rev");
        let db = Db::open_in_dir(&dir.0).unwrap();

        let created = db
            .set_setting_raw("player.defaultVolume".into(), "80".into(), None)
            .await
            .unwrap();
        assert_eq!(created.rev, 1);

        let updated = db
            .set_setting_raw("player.defaultVolume".into(), "90".into(), Some(1))
            .await
            .unwrap();
        assert_eq!(updated.rev, 2);

        // Stale writer using rev=1 must fail with storage.conflict & currentRev=2.
        let conflict = db
            .set_setting_raw("player.defaultVolume".into(), "50".into(), Some(1))
            .await
            .unwrap_err();
        assert_eq!(conflict.code, "storage.conflict");
        assert_eq!(
            conflict
                .details
                .as_ref()
                .and_then(|d| d.get("currentRev"))
                .and_then(|v| v.as_i64()),
            Some(2)
        );

        db.close().await;
    }

    #[tokio::test]
    async fn read_pool_returns_connection_even_when_closure_panics() {
        let dir = TempDir::new("read-pool-panic");
        let db = Db::open_in_dir(&dir.0).unwrap();

        // Trigger more panics than READ_POOL_SIZE (2) to prove connections are returned via Drop guard.
        for _ in 0..(READ_POOL_SIZE + 2) {
            let err = db
                .read(|_conn| -> AppResult<i64> { panic!("simulated read closure panic") })
                .await
                .unwrap_err();
            assert_eq!(err.code, "internal.error");
        }

        let val: i64 = db
            .read(|conn| {
                conn.query_row("SELECT 42", [], |r| r.get(0))
                    .map_err(map_sqlite_err)
            })
            .await
            .expect("read pool must remain usable after panics");
        assert_eq!(val, 42);
        db.close().await;
    }

    #[test]
    fn rex_db_v2_to_v3_and_cache_db_v1_to_v2_preserve_existing_data() {
        let dir = TempDir::new("phase3-migrations");
        let v2_path = dir.0.join("v2_to_v3.db");
        let fresh_path = dir.0.join("fresh_v3.db");

        // Build v2 DB and insert existing Phase 1 data
        let conn_v2 = open_and_migrate_main(&v2_path, &MAIN_MIGRATIONS[..2]).unwrap();
        conn_v2
            .execute(
                "INSERT INTO catalogs (id, kind, name, server_url, latest_server_url, user_name, device_id, created_at, modified_at)
                 VALUES ('cat-p1', 'drivemby', 'P1 Lib', 'https://drivemby.com/emby', 'https://drivemby.com/emby', 'u@e.com', 'dev1', 1, 1)",
                [],
            )
            .unwrap();
        drop(conn_v2);

        // Upgrade v2 -> v3: must create rex.db.bak-v2 and match fresh v0 -> v3 schema
        let upgraded = open_and_migrate_main(&v2_path, MAIN_MIGRATIONS).unwrap();
        let fresh = open_and_migrate_main(&fresh_path, MAIN_MIGRATIONS).unwrap();
        assert!(dir.0.join("rex.db.bak-v2").is_file());

        let preserved: String = upgraded
            .query_row("SELECT name FROM catalogs WHERE id = 'cat-p1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(preserved, "P1 Lib");

        let dump = |c: &Connection| -> Vec<(String, String, Option<String>)> {
            let mut stmt = c
                .prepare("SELECT type, name, sql FROM sqlite_schema ORDER BY type, name")
                .unwrap();
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        };
        assert_eq!(dump(&upgraded), dump(&fresh));

        // Build cache.db v1 with existing media_items & image_cache rows
        let cache_path = dir.0.join("cache.db");
        {
            let c1 = Connection::open(&cache_path).unwrap();
            c1.execute_batch(CACHE_SCHEMA_SQL).unwrap();
            c1.execute_batch("PRAGMA user_version = 1;").unwrap();
            c1.execute(
                "INSERT INTO media_items (catalog_id, item_id, item_type, name, payload_json, fetched_at)
                 VALUES ('cat-p1', 'item-1', 'Movie', 'Matrix', '{}', 100)",
                [],
            )
            .unwrap();
            c1.execute(
                "INSERT INTO image_cache (cache_key, catalog_id, item_id, image_type, image_index, tag, content_type, file_path, size_bytes, fetched_at, last_accessed_at)
                 VALUES ('img-k1', 'cat-p1', 'item-1', 'Primary', 0, 'tag1', 'image/jpeg', 'cache/p1.jpg', 1234, 100, 100)",
                [],
            )
            .unwrap();
        }

        // Open with v2 logic -> must upgrade IN PLACE and preserve `media_items` AND `image_cache`!
        let c2 = open_or_rebuild_cache(&cache_path).unwrap();
        let ver: u32 = c2
            .query_row("PRAGMA user_version;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, LATEST_CACHE_SCHEMA_VERSION);
        let item_name: String = c2
            .query_row(
                "SELECT name FROM media_items WHERE catalog_id = 'cat-p1' AND item_id = 'item-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(item_name, "Matrix");
        let img_path: String = c2
            .query_row(
                "SELECT file_path FROM image_cache WHERE cache_key = 'img-k1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(img_path, "cache/p1.jpg");
        let results_table: i64 = c2
            .query_row(
                "SELECT COUNT(*) FROM sqlite_schema WHERE type = 'table' AND name = 'script_results'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(results_table, 1);
    }
}
