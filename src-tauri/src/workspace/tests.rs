//! Comprehensive Phase 4 Rust unit tests covering all §5 release gates and security boundaries.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::Connection;

use crate::drivemby::media_client::{build_http_clients, DrivembySession};
use crate::drivemby::models::{ItemDto, ItemWire, ItemsQueryParams};
use crate::error::Bytes;
use crate::parse_rex_img_route;
use crate::player::actor::{validate_media_target, MediaOrigin};
use crate::player::ffi::sanitize_log_message;
use crate::rexscript::manager::ScriptEngineHub;
use crate::rexscript::net::RexNetService;
use crate::sources::raw_files::{
    list_raw_files_core, register_local_folder_core, validate_local_folder_candidate,
    validate_raw_file_playback_segments, validate_raw_segment, RawFilesListRequest, RawRootKind,
};
use crate::sources::smb::SmbSessionManager;
use crate::storage::db::{
    CatalogRow, Db, LATEST_CACHE_SCHEMA_VERSION, LATEST_MAIN_SCHEMA_VERSION, MAIN_MIGRATIONS,
};
use crate::storage::secrets::{SecretKind, SecretStore};
use crate::storage::{
    default_setting_value, get_all_settings_for_window, get_setting_for_window,
    is_player_readable_setting, validate_setting_value, ALLOWED_SETTING_KEYS,
};
use crate::workspace::boards::{
    create_board_core, delete_board_core, export_board_core, import_board_json_core,
    parse_and_validate_board_export, subscribe_board_url_core, update_board_core, BoardSection,
    BoardSectionSource, BoardUpdateRequest, BoardWidgetStyle, DrivembyBoardPreset,
};
use crate::workspace::cache::{
    cache_clear_category_core, cache_get_stats_core, CacheCategory, CacheMaintenanceLock,
};
use crate::workspace::environments::{
    create_environment_core, delete_environment_core, detect_safe_raster_avatar,
    list_environments_db, save_custom_avatar_bytes_core,
};
use crate::workspace::service_config::{
    compute_masked_hint, delete_service_config_core, upsert_service_config_core, SecretAction,
    ServiceConfigUpsertRequest,
};
use crate::workspace::watch::{
    config_backup_export_core, config_backup_import_core, delete_download_core,
    resolve_controlled_download_path, search_history_add_core, search_history_list_core,
};
use crate::workspace::window::{
    clamp_window_rect_to_monitors, get_window_state_db, is_minimized_sentinel_rect,
    persist_window_geometry_db, MonitorWorkArea, SavedWindowRect,
};
use crate::RexImgRoute;

struct TempDir(PathBuf);

#[test]
fn phase4_ipc_dtos_match_shared_frontend_wire_fixtures() {
    use crate::drivemby::models::{GenreListDto, PersonDetailDto, UpcomingListDto};
    use crate::sources::raw_files::RawFilesListResponse;
    use crate::workspace::boards::HomeBoardDto;
    use crate::workspace::cache::{CacheClearResultDto, CacheStatsDto};
    use crate::workspace::environments::EnvironmentDto;
    use crate::workspace::service_config::{ServiceConfigTestResult, ServiceConfigView};
    use crate::workspace::watch::{
        ConfigBackupExportDto, ConfigBackupImportResultDto, DownloadDto, EpisodeReminderDto,
        FeedbackRecordDto, SubscriptionDto,
    };
    use crate::workspace::window::WindowStateDto;
    use crate::workspace::AboutInfoDto;

    let mut fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../../src/test/phase4-ipc.json")).unwrap();
    fixture["about"]["tmdbKeyConfigured"] = serde_json::json!(true);
    fixture["about"]["selfHostedSubActive"] = serde_json::json!(false);
    fixture["backup"]["includedScopes"] = serde_json::json!({
        "boards": true, "settings": true, "watchState": false,
    });
    macro_rules! check_wire {
        ($key:literal, $dto:ty) => {{
            let expected = &fixture[$key];
            let dto: $dto = serde_json::from_value(expected.clone()).unwrap();
            assert_eq!(&serde_json::to_value(&dto).unwrap(), expected, "{}", $key);
            dto
        }};
    }

    let cache = check_wire!("cacheStats", CacheStatsDto);
    let cleared = check_wire!("cacheClear", CacheClearResultDto);
    let download = check_wire!("download", DownloadDto);
    assert_eq!(cache.total_bytes, Bytes((1 << 53) + 1));
    assert_eq!(cache.free_disk_bytes, Some(cache.total_bytes));
    assert_eq!(cache.categories[0].size_bytes, cache.total_bytes);
    assert_eq!(cleared.freed_bytes, cache.total_bytes);
    assert_eq!(download.total_bytes, cache.total_bytes);
    assert_eq!(download.downloaded_bytes, cache.total_bytes);

    let mut invalid = fixture["download"].clone();
    invalid["downloadedBytes"] = serde_json::json!((1_u64 << 53) + 1);
    assert!(serde_json::from_value::<DownloadDto>(invalid).is_err());
    let mut invalid = fixture["cacheStats"].clone();
    invalid["categories"][0]["sizeBytes"] = serde_json::json!((1_u64 << 53) + 1);
    assert!(serde_json::from_value::<CacheStatsDto>(invalid).is_err());

    check_wire!("about", AboutInfoDto);
    check_wire!("window", WindowStateDto);
    check_wire!("environment", EnvironmentDto);
    let board = check_wire!("board", HomeBoardDto);
    let exposed_variants = [
        (BoardWidgetStyle::Banner, &["carousel", "single"][..]),
        (BoardWidgetStyle::Stack, &["2x1", "2x2", "3x2", "4x4"][..]),
        (BoardWidgetStyle::PosterCollage, &["4x4", "4x2"][..]),
        (BoardWidgetStyle::Cover, &["portrait", "wide"][..]),
        (BoardWidgetStyle::List, &["3x3", "4x4"][..]),
        (BoardWidgetStyle::ListCompact, &["1col", "2col"][..]),
        (
            BoardWidgetStyle::FullWidthPoster,
            &["standard", "large"][..],
        ),
    ];
    for (style, variants) in exposed_variants {
        let mut section = board
            .sections
            .iter()
            .find(|section| section.style == style)
            .unwrap()
            .clone();
        for variant in variants {
            section.variant = Some((*variant).into());
            super::boards::validate_board_sections(std::slice::from_ref(&section), true).unwrap();
        }
        section.variant = Some("unknown".into());
        assert!(super::boards::validate_board_sections(&[section], true).is_err());
    }
    check_wire!("service", ServiceConfigView);
    check_wire!("serviceTest", ServiceConfigTestResult);
    let raw: RawFilesListRequest = serde_json::from_value(fixture["rawRequest"].clone()).unwrap();
    assert_eq!(raw.root_kind, RawRootKind::LocalFolder);
    assert_eq!(raw.root_id, "folder");
    assert_eq!(raw.rel_segments, ["Movies"]);
    assert_eq!(raw.sort_by.as_deref(), Some("modifiedAt"));
    assert_eq!(raw.sort_order.as_deref(), Some("desc"));
    assert_eq!(raw.filter, None);
    assert_eq!(raw.offset, Some(0));
    assert_eq!(raw.limit, Some(100));
    check_wire!("rawResponse", RawFilesListResponse);
    check_wire!("subscription", SubscriptionDto);
    check_wire!("reminder", EpisodeReminderDto);
    check_wire!("feedback", FeedbackRecordDto);
    check_wire!("backup", ConfigBackupExportDto);
    check_wire!("backupImport", ConfigBackupImportResultDto);
    check_wire!("person", PersonDetailDto);
    check_wire!("upcoming", UpcomingListDto);
    check_wire!("genres", GenreListDto);
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let p = std::env::temp_dir().join(format!(
            "rex-p4-test-{prefix}-{}-{}",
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

fn new_test_secrets(db: Db, tag: &str) -> SecretStore {
    let prefix = format!("RexWindowsTest-{tag}-{}/v1/", uuid::Uuid::new_v4().simple());
    crate::storage::secrets::test_store(db, prefix)
}

// ============================================================================
// 1. SQLite Schema Migration (v0->v4 == v3->v4, backup, downgrade, cache v2->v3)
// ============================================================================

#[tokio::test]
async fn rex_db_v3_to_v4_matches_fresh_v0_to_v4_preserves_data_and_cache_v2_to_v3() {
    let dir = TempDir::new("mig-v4");
    let v3_dir = dir.0.join("v3_upgrade");
    let fresh_dir = dir.0.join("fresh");
    fs::create_dir_all(&v3_dir).unwrap();
    fs::create_dir_all(&fresh_dir).unwrap();

    // Build a v3 rex.db manually with Phase 1 + Phase 3 data.
    let v3_db_path = v3_dir.join("rex.db");
    {
        let conn = Connection::open(&v3_db_path).unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        for mig in &MAIN_MIGRATIONS[..3] {
            conn.execute_batch(mig.sql).unwrap();
            conn.execute_batch(&format!("PRAGMA user_version = {};", mig.version))
                .unwrap();
        }
        conn.execute(
            "INSERT INTO catalogs (id, kind, name, server_url, latest_server_url, user_name, device_id, created_at, modified_at)
             VALUES ('cat-1', 'drivemby', 'MyLib', 'https://a.invalid', 'https://a.invalid', 'u@e.com', 'dev', 1, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO app_settings (key, value_json, rev, modified_at) VALUES ('player.defaultVolume', '75', 2, 100)",
            [],
        )
        .unwrap();
    }

    // Build a v2 cache.db manually with existing media_items, image_cache, script_results.
    let cache_path = v3_dir.join("cache.db");
    {
        let c = Connection::open(&cache_path).unwrap();
        c.execute_batch(
            "CREATE TABLE media_items (
                catalog_id TEXT NOT NULL, item_id TEXT NOT NULL, parent_id TEXT, item_type TEXT NOT NULL,
                name TEXT NOT NULL, sort_name TEXT, production_year INTEGER, series_id TEXT, season_id TEXT,
                payload_json TEXT NOT NULL, fetched_at INTEGER NOT NULL, PRIMARY KEY (catalog_id, item_id)
            );
            CREATE INDEX idx_cache_media_items_parent ON media_items(catalog_id, parent_id, item_type);
            CREATE TABLE image_cache (
                cache_key TEXT PRIMARY KEY, catalog_id TEXT NOT NULL, item_id TEXT NOT NULL,
                image_type TEXT NOT NULL, image_index INTEGER NOT NULL, tag TEXT, content_type TEXT NOT NULL,
                file_path TEXT NOT NULL, size_bytes INTEGER NOT NULL, fetched_at INTEGER NOT NULL,
                expires_at INTEGER, last_accessed_at INTEGER NOT NULL
            );
            CREATE INDEX idx_cache_image_lookup ON image_cache(catalog_id, item_id, image_type, image_index);
            CREATE TABLE script_results (
                cache_key TEXT PRIMARY KEY, kind TEXT NOT NULL, install_id TEXT NOT NULL,
                install_rev INTEGER NOT NULL, cache_epoch INTEGER NOT NULL, payload_json TEXT NOT NULL,
                stored_at INTEGER NOT NULL, expires_at INTEGER NOT NULL
            );
            CREATE INDEX idx_script_results_install ON script_results(install_id, install_rev);
            CREATE INDEX idx_script_results_kind_exp ON script_results(kind, expires_at);
            PRAGMA user_version = 2;
            INSERT INTO media_items (catalog_id, item_id, item_type, name, payload_json, fetched_at)
            VALUES ('cat-1', 'm1', 'Movie', 'Inception', '{}', 100);
            INSERT INTO script_results (cache_key, kind, install_id, install_rev, cache_epoch, payload_json, stored_at, expires_at)
            VALUES ('sr-1', 'list', 'inst-1', 1, 1, '[]', 100, 9999999999999);",
        )
        .unwrap();
    }

    let upgraded = Db::open_in_dir(&v3_dir).unwrap();
    let fresh = Db::open_in_dir(&fresh_dir).unwrap();

    // Backup rex.db.bak-v3 must exist.
    assert!(v3_dir.join("rex.db.bak-v3").is_file());

    // Schema dump must be identical between v3->v4 and v0->v4.
    let dump_schema = |db: &Db| {
        let p = db.main_db_path().to_path_buf();
        let conn = Connection::open(p).unwrap();
        let mut stmt = conn
            .prepare("SELECT type, name, sql FROM sqlite_schema ORDER BY type, name")
            .unwrap();
        let rows: Vec<(String, String, Option<String>)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        rows
    };
    assert_eq!(dump_schema(&upgraded), dump_schema(&fresh));

    // Existing Phase 1/3 data preserved.
    let preserved_cat = upgraded.get_catalog("cat-1").await.unwrap().unwrap();
    assert_eq!(preserved_cat.name, "MyLib");
    let vol = upgraded
        .get_setting_raw("player.defaultVolume")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(vol.value, serde_json::json!(75));

    // cache.db upgraded in-place to v3 preserving media_items & script_results and adding api_response_cache.
    let (cache_ver, media_cnt, sr_cnt, api_table_cnt): (u32, i64, i64, i64) = upgraded
        .cache_read(|conn| {
            let v: u32 = conn.query_row("PRAGMA user_version;", [], |r| r.get(0)).unwrap();
            let m: i64 = conn.query_row("SELECT COUNT(*) FROM media_items", [], |r| r.get(0)).unwrap();
            let s: i64 = conn.query_row("SELECT COUNT(*) FROM script_results", [], |r| r.get(0)).unwrap();
            let a: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_schema WHERE type = 'table' AND name = 'api_response_cache'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            Ok((v, m, s, a))
        })
        .await
        .unwrap();
    assert_eq!(cache_ver, LATEST_CACHE_SCHEMA_VERSION);
    assert_eq!(media_cnt, 1);
    assert_eq!(sr_cnt, 1);
    assert_eq!(api_table_cnt, 1);

    // Bootstrap defaults idempotent + orphan avatar cleanup.
    fs::create_dir_all(fresh.data_dir().join("avatars")).unwrap();
    fs::write(fresh.data_dir().join("avatars/orphan.png"), b"stale").unwrap();
    fresh.ensure_bootstrap_defaults().await.unwrap();
    fresh.ensure_bootstrap_defaults().await.unwrap();
    let envs = list_environments_db(&fresh).await.unwrap();
    assert_eq!(envs.len(), 1);
    assert_eq!(envs[0].id, "env-default");
    assert!(!fresh.data_dir().join("avatars/orphan.png").exists());

    upgraded.close().await;
    fresh.close().await;

    // Downgrade check: bump user_version > LATEST and reopen -> storage.downgradeBlocked.
    {
        let conn = Connection::open(fresh_dir.join("rex.db")).unwrap();
        conn.execute_batch(&format!(
            "PRAGMA user_version = {};",
            LATEST_MAIN_SCHEMA_VERSION + 1
        ))
        .unwrap();
    }
    let err = Db::open_in_dir(&fresh_dir).err().unwrap();
    assert_eq!(err.code, "storage.downgradeBlocked");
}

// ============================================================================
// 2. Service Configs, Zero-Plaintext Boundary & Secret Orphan GC
// ============================================================================

#[tokio::test]
async fn service_configs_masking_cas_rollback_and_orphan_gc_preservation() {
    let dir = TempDir::new("svc-cfg");
    let db = Db::open_in_dir(&dir.0).unwrap();
    let secrets = new_test_secrets(db.clone(), "svc");

    // Verify ALLOWED_SETTING_KEYS contains zero plaintext secret/password/token/apikey keys.
    for key in ALLOWED_SETTING_KEYS {
        let lower = key.to_ascii_lowercase();
        assert!(
            !lower.contains("password"),
            "secret key in allowlist: {key}"
        );
        assert!(!lower.contains("apikey"), "secret key in allowlist: {key}");
        assert!(!lower.contains("token"), "secret key in allowlist: {key}");
        assert!(!lower.contains("secret"), "secret key in allowlist: {key}");
    }

    // Reject plaintext secrets smuggled into config_json.
    let smuggled = upsert_service_config_core(
        &db,
        &secrets,
        ServiceConfigUpsertRequest {
            service_id: "ai_subtitles".into(),
            service_kind: "ai_subtitles".into(),
            config: serde_json::json!({ "apiKey": "sk-leaked-1234567890" }),
            secret_action: SecretAction::Keep,
            secret_value: None,
            secondary_secret_action: None,
            secondary_secret_value: None,
            expected_rev: None,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(smuggled.code, "service.invalidConfig");

    // Masked hint rules (§2.2).
    assert_eq!(
        compute_masked_hint("ai_subtitles", &serde_json::json!({}), "sk-1234567890abcd"),
        Some("••••abcd".to_string())
    );
    assert_eq!(
        compute_masked_hint("ai_subtitles", &serde_json::json!({}), "short"),
        Some("••••".to_string())
    );
    assert_eq!(
        compute_masked_hint(
            "reverse_proxy",
            &serde_json::json!({}),
            "supersecretpassword"
        ),
        None
    );
    assert_eq!(
        compute_masked_hint("trakt", &serde_json::json!({}), "trakt_access_12345678"),
        None
    );

    // Upsert Trakt with BOTH primary & secondary secrets.
    let (saved, _) = upsert_service_config_core(
        &db,
        &secrets,
        ServiceConfigUpsertRequest {
            service_id: "trakt".into(),
            service_kind: "trakt".into(),
            config: serde_json::json!({ "username": "alice" }),
            secret_action: SecretAction::Set,
            secret_value: Some("trakt-access-secret-1111".into()),
            secondary_secret_action: Some(SecretAction::Set),
            secondary_secret_value: Some("trakt-refresh-secret-2222".into()),
            expected_rev: Some(0),
        },
    )
    .await
    .unwrap();
    assert!(saved.has_secret);
    assert!(saved.has_secondary_secret);
    assert_eq!(saved.masked_hint, None);
    assert_eq!(saved.rev, 1);

    // Also store an orphaned secret not referenced by any DB row.
    let orphan_ref = secrets
        .put(
            SecretKind::AiSubtitleApiKey,
            "orphan-unit-test",
            zeroize::Zeroizing::new("stale-secret".into()),
            "Orphan test",
        )
        .await
        .unwrap();

    // Hard Gate: collect_referenced_secret_refs MUST include service_configs secret_ref & secondary_secret_ref.
    let live_refs = db.collect_referenced_secret_refs().await.unwrap();
    assert_eq!(live_refs.len(), 2);
    let removed = secrets.cleanup_orphans(&live_refs).await.unwrap();
    assert!(removed >= 1);
    assert!(secrets.get(&orphan_ref).await.is_err());
    for live in &live_refs {
        assert!(
            secrets.get(live).await.is_ok(),
            "live secret was wrongly GC'd!"
        );
    }

    // CAS conflict must rollback newly written secret!
    let conflict = upsert_service_config_core(
        &db,
        &secrets,
        ServiceConfigUpsertRequest {
            service_id: "trakt".into(),
            service_kind: "trakt".into(),
            config: serde_json::json!({ "username": "bob" }),
            secret_action: SecretAction::Set,
            secret_value: Some("should-be-rolled-back".into()),
            secondary_secret_action: None,
            secondary_secret_value: None,
            expected_rev: Some(99),
        },
    )
    .await
    .unwrap_err();
    assert_eq!(conflict.code, "storage.conflict");

    // Delete removes DB row first then both secrets.
    let deleted = delete_service_config_core(&db, &secrets, "trakt")
        .await
        .unwrap()
        .unwrap();
    assert!(secrets
        .get(deleted.secret_ref.as_deref().unwrap())
        .await
        .is_err());
    assert!(secrets
        .get(deleted.secondary_secret_ref.as_deref().unwrap())
        .await
        .is_err());

    // Log redaction covers new Phase 4 headers/fields.
    let redacted = sanitize_log_message(
        "X-API-Key: sk-secret-123\n{\"proxyAuth\": \"p@ss\", \"apiKey\": \"k123\"}\nhttps://user:pass@proxy.example/path",
    );
    assert!(!redacted.contains("sk-secret-123"));
    assert!(!redacted.contains("p@ss"));
    assert!(!redacted.contains("k123"));
    assert!(!redacted.contains("user:pass"));

    db.close().await;
}

// ============================================================================
// 3. Settings Allowlist, Shortcuts Validation & Player Window Pruning
// ============================================================================

#[tokio::test]
async fn single_and_bulk_setting_reads_apply_the_same_legacy_skip_modes() {
    let dir = TempDir::new("legacy-skip-settings");
    let db = Db::open_in_dir(&dir.0).unwrap();
    for key in ["player.autoSkipIntro", "player.autoSkipCredits"] {
        db.set_setting_raw(key.into(), "true".into(), None)
            .await
            .unwrap();
    }
    for expected_intro in ["auto", "off"] {
        for window in ["settings", "player"] {
            let all = get_all_settings_for_window(&db, window).await.unwrap();
            for (key, expected) in [
                ("player.skipIntroMode", expected_intro),
                ("player.skipCreditsMode", "auto"),
            ] {
                let single = get_setting_for_window(&db, window, key).await.unwrap();
                let bulk = all.iter().find(|setting| setting.key == key).unwrap();
                assert_eq!(single.value, expected);
                assert_eq!(
                    serde_json::to_value(single).unwrap(),
                    serde_json::to_value(bulk).unwrap()
                );
            }
        }
        if expected_intro == "auto" {
            db.set_setting_raw("player.skipIntroMode".into(), "\"off\"".into(), None)
                .await
                .unwrap();
        }
    }
    db.close().await;
}

#[tokio::test]
async fn settings_allowlist_shortcuts_validation_and_player_pruning() {
    let dir = TempDir::new("settings");
    let db = Db::open_in_dir(&dir.0).unwrap();

    // Every allowlisted key must have a valid default that passes validate_setting_value.
    for &key in ALLOWED_SETTING_KEYS {
        let def = default_setting_value(key).unwrap();
        let canonical = validate_setting_value(key, &def)
            .unwrap_or_else(|e| panic!("Default for '{key}' failed validation: {e}"));
        assert!(!canonical.is_empty());
    }

    let update_channel = get_setting_for_window(&db, "settings", "updates.channel")
        .await
        .unwrap();
    assert_eq!(update_channel.value, rex_core::default_update_channel());
    assert!(!is_player_readable_setting("updates.channel"));
    assert_eq!(
        rex_core::storage::setting_keys_for_group("updates").unwrap(),
        ["updates.channel"]
    );

    // Unknown key rejected.
    let err = validate_setting_value("secret.apiKey", &serde_json::json!("x")).unwrap_err();
    assert_eq!(err.code, "settings.unknownKey");

    // Shortcut modifier normalization (`shift+ctrl+a` -> `Ctrl+Shift+A`).
    let normalized = validate_setting_value(
        "controls.shortcuts",
        &serde_json::json!({
            "playPause": "Space",
            "seekBackward": "ArrowLeft",
            "seekForward": "ArrowRight",
            "volumeUp": "ArrowUp",
            "volumeDown": "ArrowDown",
            "previousEpisode": "shift+ctrl+a",
            "nextEpisode": null,
            "captureFrame": "Ctrl+'"
        }),
    )
    .unwrap();
    assert!(normalized.contains("\"Ctrl+Shift+A\""));

    // Reserved shortcuts rejected with `settings.shortcutReserved`.
    for reserved in [
        "Escape",
        "Alt+F4",
        "Ctrl+W",
        "Ctrl+Q",
        "Alt+ArrowLeft",
        "Alt+ArrowRight",
        "F11",
        "Tab",
        "Shift+Tab",
        "PrintScreen",
    ] {
        let res = validate_setting_value(
            "controls.shortcuts",
            &serde_json::json!({
                "playPause": reserved,
                "seekBackward": null,
                "seekForward": null,
                "volumeUp": null,
                "volumeDown": null,
                "previousEpisode": null,
                "nextEpisode": null,
                "captureFrame": null
            }),
        )
        .unwrap_err();
        assert_eq!(
            res.code, "settings.shortcutReserved",
            "failed for {reserved}"
        );
    }

    // Conflicting bindings rejected with `settings.shortcutConflict` + `conflictingAction`.
    let conflict = validate_setting_value(
        "controls.shortcuts",
        &serde_json::json!({
            "playPause": "Space",
            "seekBackward": "space",
            "seekForward": null,
            "volumeUp": null,
            "volumeDown": null,
            "previousEpisode": null,
            "nextEpisode": null,
            "captureFrame": null
        }),
    )
    .unwrap_err();
    assert_eq!(conflict.code, "settings.shortcutConflict");
    assert_eq!(
        conflict
            .details
            .as_ref()
            .and_then(|d| d.get("conflictingAction"))
            .and_then(|v| v.as_str()),
        Some("playPause")
    );

    // Player window pruning: non-player-readable keys blocked on single get and excluded from get_all.
    let player_blocked = get_setting_for_window(&db, "player", "proxy.enabled")
        .await
        .unwrap_err();
    assert_eq!(player_blocked.code, "auth.forbiddenWindow");

    let player_ok = get_setting_for_window(&db, "player", "player.defaultVolume")
        .await
        .unwrap();
    assert_eq!(player_ok.value, serde_json::json!(80));

    let player_all = get_all_settings_for_window(&db, "player").await.unwrap();
    assert!(!player_all.is_empty());
    assert!(player_all.len() < ALLOWED_SETTING_KEYS.len());
    for rec in &player_all {
        assert!(
            is_player_readable_setting(&rec.key),
            "Non-player setting leaked to player: {}",
            rec.key
        );
    }

    db.close().await;
}

// ============================================================================
// 4. Environments, Home Boards, Search History, Downloads & Backup
// ============================================================================

#[tokio::test]
async fn environments_boards_import_security_search_history_and_downloads() {
    let dir = TempDir::new("workspace-crud");
    let db = Db::open_in_dir(&dir.0).unwrap();
    db.ensure_bootstrap_defaults().await.unwrap();

    // Cannot delete the last remaining environment.
    let err = delete_environment_core(&db, "env-default")
        .await
        .unwrap_err();
    assert_eq!(err.code, "environment.cannotDeleteLast");

    // Cannot delete the last remaining board.
    let err = delete_board_core(&db, "board-default").await.unwrap_err();
    assert_eq!(err.code, "board.cannotDeleteLast");

    // Create second env, then delete it cleanly.
    let env2 = create_environment_core(&db, "Kids".into(), Some("avatar-2".into()), None)
        .await
        .unwrap();
    delete_environment_core(&db, &env2.id).await.unwrap();

    // Avatar magic bytes: accept PNG, reject SVG & >2 MiB.
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(1, 1)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let png_bytes = png.into_inner();
    assert_eq!(detect_safe_raster_avatar(&png_bytes).unwrap().0, "png");
    let updated_env = save_custom_avatar_bytes_core(&db, "env-default", &png_bytes)
        .await
        .unwrap();
    assert!(updated_env
        .custom_avatar_url
        .as_deref()
        .unwrap()
        .starts_with("rex-img://localhost/avatar/env-default"));
    assert_eq!(
        detect_safe_raster_avatar(b"<svg xmlns='http://www.w3.org/2000/svg'></svg>")
            .unwrap_err()
            .code,
        "environment.avatarInvalid"
    );

    // Locked board cannot be edited until unlocked.
    let board2 = create_board_core(&db, "env-default".into(), "Cinema".into(), vec![])
        .await
        .unwrap();
    let locked_board = update_board_core(
        &db,
        BoardUpdateRequest {
            board_id: board2.id.clone(),
            name: None,
            locked: Some(true),
            sections: None,
            expected_rev: board2.rev,
        },
    )
    .await
    .unwrap();
    let locked_err = update_board_core(
        &db,
        BoardUpdateRequest {
            board_id: locked_board.id.clone(),
            name: Some("Renamed".into()),
            locked: None,
            sections: None,
            expected_rev: locked_board.rev,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(locked_err.code, "board.locked");

    // Board import security checks (§3.5).
    let oversized = " ".repeat(1_048_577);
    assert_eq!(
        parse_and_validate_board_export(&oversized)
            .unwrap_err()
            .code,
        "board.importTooLarge"
    );

    let proto_pollution =
        r#"{"schemaVersion":1,"board":{"name":"Bad","__proto__":{"polluted":true},"sections":[]}}"#;
    assert_eq!(
        parse_and_validate_board_export(proto_pollution)
            .unwrap_err()
            .code,
        "board.prototypePollutionBlocked"
    );

    let wrong_ver = r#"{"schemaVersion":2,"board":{"name":"Future","sections":[]}}"#;
    assert_eq!(
        parse_and_validate_board_export(wrong_ver).unwrap_err().code,
        "board.unsupportedSchemaVersion"
    );

    let unknown_field = r#"{"schemaVersion":1,"evilField":1,"board":{"name":"Bad","sections":[]}}"#;
    assert_eq!(
        parse_and_validate_board_export(unknown_field)
            .unwrap_err()
            .code,
        "board.invalidSchema"
    );

    // Deep nesting > 16 rejected.
    let deep = format!("{}{}", "[".repeat(18), "]".repeat(18));
    assert_eq!(
        parse_and_validate_board_export(&deep).unwrap_err().code,
        "board.invalidSchema"
    );

    // Disallowed URL schemes inside imported section params rejected.
    let js_url = r#"{"schemaVersion":1,"board":{"name":"Bad","sections":[{"sectionId":"s1","title":"javascript:alert(1)","style":"posterWall","visible":true,"source":{"kind":"drivemby","preset":"movies"}}]}}"#;
    assert_eq!(
        parse_and_validate_board_export(js_url).unwrap_err().code,
        "board.invalidSchema"
    );

    // Subscription URL rejects HTTP and loopback/private targets.
    let net = RexNetService::new().unwrap();
    for blocked in [
        "http://example.com/board.json",
        "https://127.0.0.1/board.json",
        "https://192.168.1.10/board.json",
    ] {
        let err = subscribe_board_url_core(&db, &net, "env-default".into(), blocked, None)
            .await
            .unwrap_err();
        assert_eq!(
            err.code, "rexscript.http.blockedTarget",
            "failed for {blocked}"
        );
    }

    // Valid board export -> import roundtrip strips catalogId.
    let with_sec = create_board_core(
        &db,
        "env-default".into(),
        "Custom".into(),
        vec![BoardSection {
            section_id: "sec1".into(),
            title: "Movies".into(),
            subtitle: None,
            style: BoardWidgetStyle::PosterWall,
            variant: Some("grid".into()),
            visible: true,
            max_items: Some(20),
            source: BoardSectionSource::Drivemby {
                catalog_id: Some("private-cat-id".into()),
                preset: DrivembyBoardPreset::Movies,
                view_id: None,
                genres: None,
                sort_by: None,
                sort_order: None,
            },
        }],
    )
    .await
    .unwrap();
    let exported = export_board_core(&db, &with_sec.id).await.unwrap();
    let exported_json = serde_json::to_string(&exported).unwrap();
    assert!(!exported_json.contains("private-cat-id"));
    let imported = import_board_json_core(&db, "env-default".into(), &exported_json)
        .await
        .unwrap();
    assert_eq!(imported.sections.len(), 1);

    // Search history dedup + cap at 100 per environment.
    for i in 0..105 {
        search_history_add_core(&db, "env-default".into(), format!("query-{i}"), None)
            .await
            .unwrap();
    }
    search_history_add_core(&db, "env-default".into(), "QUERY-104".into(), None)
        .await
        .unwrap();
    let hist = search_history_list_core(&db, "env-default".into(), Some(100))
        .await
        .unwrap();
    assert_eq!(hist.len(), 100);
    assert_eq!(hist[0].query, "QUERY-104");

    // Download active protection & path traversal rejection.
    assert_eq!(
        resolve_controlled_download_path(db.data_dir(), "../rex.db")
            .unwrap_err()
            .code,
        "download.outsideRoot"
    );
    db.write(|tx| {
        tx.execute(
            "INSERT INTO downloads (id, environment_id, source_kind, title, status, total_bytes, downloaded_bytes, created_at, modified_at)
             VALUES ('dl-active', 'env-default', 'drivemby', 'Movie', 'downloading', 9007199254740993, 100, 1, 1)",
            [],
        )
        .unwrap();
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(
        delete_download_core(&db, "dl-active", true)
            .await
            .unwrap_err()
            .code,
        "download.activeCannotDelete"
    );

    // Local config backup export -> import roundtrip.
    let (backup, record) = config_backup_export_core(&db).await.unwrap();
    assert_eq!(record.key, "sync.lastBackupAt");
    let res = config_backup_import_core(&db, &backup.raw_json)
        .await
        .unwrap();
    assert_eq!(res.result.environments_restored, 0);
    assert_eq!(res.result.boards_restored, 0);

    db.close().await;
}

// ============================================================================
// 5. Raw Files & Local Media Folders Security
// ============================================================================

#[tokio::test]
async fn raw_files_and_local_folder_security_boundaries() {
    let dir = TempDir::new("raw-files");
    let data_dir = dir.0.join("app-data");
    let media_dir = dir.0.join("media-lib");
    fs::create_dir_all(&data_dir).unwrap();
    fs::create_dir_all(media_dir.join("Movies")).unwrap();
    fs::write(media_dir.join("Movies/sample.mkv"), b"fake-video").unwrap();
    fs::write(media_dir.join("Movies/evil.m3u8"), b"#EXTM3U").unwrap();
    fs::write(media_dir.join("Movies/Thumbs.db"), b"ignored").unwrap();

    let db = Db::open_in_dir(&data_dir).unwrap();
    let secrets = new_test_secrets(db.clone(), "raw");
    let smb_sessions = SmbSessionManager::new();

    // Reject drive root (C:\).
    assert_eq!(
        validate_local_folder_candidate(PathBuf::from(r"C:\").as_path(), &data_dir)
            .unwrap_err()
            .code,
        "localFolder.driveRootForbidden"
    );

    // Reject system dirs & Rex app_local_data_dir.
    if let Ok(sys_root) = std::env::var("SystemRoot") {
        assert_eq!(
            validate_local_folder_candidate(PathBuf::from(sys_root).as_path(), &data_dir)
                .unwrap_err()
                .code,
            "localFolder.systemDirForbidden"
        );
    }
    assert_eq!(
        validate_local_folder_candidate(&data_dir, &data_dir)
            .unwrap_err()
            .code,
        "localFolder.systemDirForbidden"
    );

    // Reject traversal, percent-encoded traversal, ADS ':', DOS device names.
    for bad in ["..", ".", "%2e%2e", "a:b", "CON", "COM1", "LPT\u{00B9}"] {
        assert!(validate_raw_segment(bad).is_err(), "should reject '{bad}'");
    }

    // Reject depth > 32.
    let too_deep: Vec<String> = (0..33).map(|i| format!("d{i}")).collect();
    assert_eq!(
        validate_raw_file_playback_segments(&too_deep)
            .unwrap_err()
            .code,
        "rawFiles.depthExceeded"
    );

    // Reject playlists & executables for playback; accept mkv/mp4.
    for blocked_ext in [
        "evil.m3u",
        "evil.m3u8",
        "evil.pls",
        "evil.edl",
        "evil.strm",
        "evil.lnk",
        "evil.exe",
        "evil.ps1",
    ] {
        assert_eq!(
            validate_raw_file_playback_segments(&[blocked_ext.to_string()])
                .unwrap_err()
                .code,
            "rawFiles.unsupportedMediaType",
            "should block {blocked_ext}"
        );
    }
    assert!(validate_raw_file_playback_segments(&["movie.mkv".into()]).is_ok());

    // Register valid media folder & list contents: ignored files excluded, DTO has no absolute OS path.
    let folder = register_local_folder_core(&db, &media_dir, Some("My Media".into()))
        .await
        .unwrap();
    let list = list_raw_files_core(
        &db,
        &secrets,
        &smb_sessions,
        RawFilesListRequest {
            root_kind: RawRootKind::LocalFolder,
            root_id: folder.id.clone(),
            rel_segments: vec!["Movies".into()],
            sort_by: None,
            sort_order: None,
            filter: None,
            offset: None,
            limit: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(list.entries.len(), 2);
    let json_dump = serde_json::to_string(&list).unwrap();
    assert!(!json_dump.contains(&media_dir.to_string_lossy().to_string()));
    assert!(list
        .entries
        .iter()
        .any(|e| e.name == "sample.mkv" && e.playable));
    assert!(list
        .entries
        .iter()
        .any(|e| e.name == "evil.m3u8" && !e.playable));

    // MediaOrigin::LocalFolder validation: allows contained regular file, blocks outside & HTTP.
    let origin = MediaOrigin::LocalFolder {
        folder_id: folder.id.clone(),
        canonical_root: media_dir.clone(),
        app_data_dir: data_dir.clone(),
    };
    let good_file = media_dir.join("Movies/sample.mkv");
    assert!(validate_media_target(&good_file.to_string_lossy(), &origin).is_ok());
    let outside_file = data_dir.join("rex.db");
    assert!(validate_media_target(&outside_file.to_string_lossy(), &origin).is_err());
    assert!(validate_media_target("https://example.com/a.mkv", &origin).is_err());

    db.close().await;
}

// ============================================================================
// 6. Cache Stats & Safe Clearing Forbidden Zones
// ============================================================================

#[tokio::test]
async fn cache_clear_all_safe_preserves_forbidden_zones_and_bumps_epoch() {
    let dir = TempDir::new("cache-clear");
    let db = Db::open_in_dir(&dir.0).unwrap();
    let secrets = new_test_secrets(db.clone(), "cache");
    let hub = ScriptEngineHub::new(db.clone(), secrets).unwrap();
    let maint_lock = CacheMaintenanceLock::new();

    // Seed cacheable files & forbidden zones.
    fs::create_dir_all(db.data_dir().join("image-cache/ab")).unwrap();
    fs::write(db.data_dir().join("image-cache/ab/img1"), b"1234567890").unwrap();
    fs::create_dir_all(db.data_dir().join("imported-scripts")).unwrap();
    fs::write(db.data_dir().join("imported-scripts/plugin.js"), b"// keep").unwrap();
    fs::create_dir_all(db.data_dir().join("avatars")).unwrap();
    fs::write(
        db.data_dir().join("avatars/env-default.png"),
        b"keep-avatar",
    )
    .unwrap();
    fs::create_dir_all(db.data_dir().join("downloads")).unwrap();
    fs::write(db.data_dir().join("downloads/movie.mkv"), b"keep-download").unwrap();

    // Seed script_storage (FORBIDDEN!) and script_results (CLEARABLE) and media_items (CLEARABLE).
    db.write(|tx| {
        tx.execute(
            "INSERT INTO installed_modules (
                install_id, widget_id, title, version, required_version, metadata_json,
                location_kind, active_file_path, active_sha256, created_at, modified_at
             ) VALUES ('mod-1', 'w1', 'M1', '1.0.0', '0.0.1', '{}', 'local', 'imported-scripts/plugin.js', 'abc', 1, 1)",
            [],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO script_storage (install_id, key, value_json, modified_at)
             VALUES ('mod-1', 'user_pref', '\"keep_me\"', 1)",
            [],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO script_cache_epochs (scope, epoch, updated_at) VALUES ('results', 1, 1)",
            [],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO skip_segments (id, media_key, kind, start_ticks, end_ticks, created_at, modified_at)
             VALUES ('manual', 'file:demo', 'intro', 0, 30000000, 1, 1)", [],
        ).unwrap();
        Ok(())
    })
    .await
    .unwrap();

    db.cache_write(|tx| {
        tx.execute(
            "INSERT INTO script_results (cache_key, kind, install_id, install_rev, cache_epoch, payload_json, stored_at, expires_at)
             VALUES ('k1', 'list', 'mod-1', 1, 1, '{\"ok\":true}', 1, 9999999999999)",
            [],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO api_response_cache (cache_key, catalog_id, endpoint_kind, payload_json, stored_at, expires_at)
             VALUES ('a1', 'cat-1', 'genres', '{\"items\":[]}', 1, 9999999999999)",
            [],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO skip_provider_cache VALUES ('skip1', 'emby', 'file:demo', '[]', 1, 9999999999999)", [],
        ).unwrap();
        Ok(())
    })
    .await
    .unwrap();

    let stats_before = cache_get_stats_core(&db).await.unwrap();
    assert_eq!(stats_before.categories.len(), 8);
    // Verify Bytes serialization uses base-10 string.
    let stats_json = serde_json::to_string(&stats_before).unwrap();
    assert!(stats_json.contains("\"sizeBytes\":\""));

    let cleared = cache_clear_category_core(&db, &hub, &maint_lock, false, CacheCategory::AllSafe)
        .await
        .unwrap();
    assert!(cleared.freed_bytes >= Bytes(10));

    assert_eq!(
        stats_before
            .categories
            .iter()
            .find(|c| c.category == CacheCategory::MediaMetadata)
            .unwrap()
            .item_count,
        2
    );
    assert_eq!(
        db.read(|conn| Ok(conn
            .query_row("SELECT COUNT(*) FROM skip_segments", [], |r| r
                .get::<_, i64>(0))
            .unwrap()))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        db.cache_read(|conn| Ok(conn
            .query_row("SELECT COUNT(*) FROM skip_provider_cache", [], |r| r
                .get::<_, i64>(0))
            .unwrap()))
            .await
            .unwrap(),
        0
    );

    // Forbidden zones MUST remain intact!
    assert!(db.data_dir().join("imported-scripts/plugin.js").is_file());
    assert!(db.data_dir().join("avatars/env-default.png").is_file());
    assert!(db.data_dir().join("downloads/movie.mkv").is_file());

    let (storage_cnt, epoch_after): (i64, i64) = db
        .read(|conn| {
            let sc: i64 = conn
                .query_row("SELECT COUNT(*) FROM script_storage", [], |r| r.get(0))
                .unwrap();
            let ep: i64 = conn
                .query_row(
                    "SELECT epoch FROM script_cache_epochs WHERE scope = 'results'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            Ok((sc, ep))
        })
        .await
        .unwrap();
    assert_eq!(
        storage_cnt, 1,
        "script_storage MUST NOT be touched by cache clear!"
    );
    assert!(
        epoch_after > 1,
        "script_cache_epochs must increment on scriptResults clear!"
    );

    let (sr_left, api_left): (i64, i64) = db
        .cache_read(|conn| {
            let sr: i64 = conn
                .query_row("SELECT COUNT(*) FROM script_results", [], |r| r.get(0))
                .unwrap();
            let api: i64 = conn
                .query_row("SELECT COUNT(*) FROM api_response_cache", [], |r| r.get(0))
                .unwrap();
            Ok((sr, api))
        })
        .await
        .unwrap();
    assert_eq!(sr_left, 0);
    assert_eq!(api_left, 0);

    hub.shutdown().await;
    db.close().await;
}

// ============================================================================
// 7. Window Geometry Clamping & `rex-img://` Incremental Routes
// ============================================================================

#[tokio::test]
async fn window_geometry_ignores_minimized_preserves_maximized_and_clamps_disconnected_monitor() {
    let dir = TempDir::new("win-geom");
    let db = Db::open_in_dir(&dir.0).unwrap();

    // Minimized sentinel (-32000, -32000) must be ignored.
    assert!(is_minimized_sentinel_rect(-32000, -32000));
    persist_window_geometry_db(&db, "main", Some((-32000, -32000, 1360, 880)), false, 1000)
        .await
        .unwrap();
    assert!(get_window_state_db(&db, "main").await.unwrap().is_none());

    // Normal save, then maximized update preserves normal rect.
    persist_window_geometry_db(&db, "main", Some((120, 80, 1400, 900)), false, 1250)
        .await
        .unwrap();
    persist_window_geometry_db(&db, "main", None, true, 1250)
        .await
        .unwrap();
    let saved = get_window_state_db(&db, "main").await.unwrap().unwrap();
    assert_eq!(saved.x, Some(120));
    assert_eq!(saved.y, Some(80));
    assert_eq!(saved.width, 1400);
    assert_eq!(saved.height, 900);
    assert!(saved.maximized);

    // Off-screen secondary monitor coordinates clamp & re-center on primary work area.
    let primary_only = vec![MonitorWorkArea {
        left: 0,
        top: 0,
        width: 1920,
        height: 1040,
        scale_factor: 1.0,
        is_primary: true,
    }];
    let offscreen = SavedWindowRect {
        x: Some(2500),
        y: Some(100),
        width: 1360,
        height: 880,
        maximized: false,
    };
    let clamped = clamp_window_rect_to_monitors("main", Some(&offscreen), &primary_only).unwrap();
    assert_eq!(clamped.width, 1360);
    assert_eq!(clamped.height, 880);
    assert_eq!(clamped.x, (1920 - 1360) / 2);
    assert_eq!(clamped.y, (1040 - 880) / 2);

    // rex-img:// incremental routes.
    assert_eq!(
        parse_rex_img_route("rex-img://localhost/avatar/env-default?v=3").unwrap(),
        RexImgRoute::Avatar {
            env_id: "env-default".into(),
            version: Some("3".into()),
        }
    );
    assert_eq!(
        parse_rex_img_route(
            "https://rex-img.localhost/ext?url=https%3A%2F%2Fimage.tmdb.org%2Fp.jpg"
        )
        .unwrap(),
        RexImgRoute::External {
            url: "https://image.tmdb.org/p.jpg".into(),
        }
    );
    assert!(parse_rex_img_route("rex-img://localhost/avatar/..").is_err());

    db.close().await;
}

// ============================================================================
// 8. Drivemby Incremental Queries (200, 404/501 & Offline Cache Fallback)
// ============================================================================

#[tokio::test]
async fn drivemby_incremental_endpoints_200_404_501_and_offline_cache_degradation() {
    use http_body_util::Full;
    use hyper::body::Bytes as HyperBytes;
    use hyper::service::service_fn;
    use hyper::{Request, Response, StatusCode};
    use hyper_util::rt::TokioIo;
    use tokio::net::TcpListener;

    // 1. Verify PersonDto.primary_url & ItemsQueryParams extensions.
    let wire: ItemWire = serde_json::from_value(serde_json::json!({
        "Id": "item-1",
        "Name": "Dune",
        "Type": "Movie",
        "People": [
            { "Id": "p-1", "Name": "Denis", "Role": "Director", "Type": "Director", "PrimaryImageTag": "tag-p1" }
        ]
    }))
    .unwrap();
    let dto = ItemDto::from_wire("cat-1", wire);
    assert_eq!(
        dto.people[0].primary_url.as_deref(),
        Some("rex-img://localhost/cat-1/p-1/Primary/0?tag=tag-p1")
    );
    let qp = ItemsQueryParams {
        person_ids: Some(vec!["p-1".into()]),
        years: Some(vec![2024, 2025]),
        official_ratings: Some(vec!["PG-13".into()]),
        ..Default::default()
    };
    let pairs = qp.to_query_pairs();
    assert!(pairs.contains(&("PersonIds".into(), "p-1".into())));
    assert!(pairs.contains(&("Years".into(), "2024,2025".into())));
    assert!(pairs.contains(&("OfficialRatings".into(), "PG-13".into())));

    // 2. Spin up local mock HTTP Emby server returning 200 for some endpoints & 404/501 for others.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_status = std::sync::Arc::new(AtomicU64::new(200));
    let response_status = server_status.clone();
    let server_task = tokio::spawn(async move {
        let mut connections = tokio::task::JoinSet::new();
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let response_status = response_status.clone();
            connections.spawn(async move {
                let svc = service_fn(|req: Request<hyper::body::Incoming>| {
                    let response_status = response_status.load(Ordering::Relaxed);
                    async move {
                    let path = req.uri().path().to_string();
                    let query = req.uri().query().unwrap_or_default();
                    let (status, body) = if response_status == 503 {
                        (StatusCode::SERVICE_UNAVAILABLE, "Unavailable")
                    } else if path == "/Items/m1/Similar" {
                        (
                            StatusCode::OK,
                            r#"{"Items":[{"Id":"m2","Name":"Arrival","Type":"Movie"}],"TotalRecordCount":1}"#,
                        )
                    } else if path == "/Items/m501/Similar" {
                        (StatusCode::NOT_IMPLEMENTED, "Not Implemented")
                    } else if path == "/Items/m404/Similar" || path == "/Users/u1/Items/p404" {
                        (StatusCode::NOT_FOUND, "Not Found")
                    } else if path == "/Users/u1/Items/p-ok" {
                        (
                            StatusCode::OK,
                            r#"{"Id":"p-ok","Name":"Denis Villeneuve","Overview":"Director","PremiereDate":"1967-10-03","ProductionLocations":["Quebec"],"ImageTags":{"Primary":"ptag"},"ProviderIds":{"Tmdb":"137427"}}"#,
                        )
                    } else if path == "/Users/u1/Items/p-missing"
                        || (path == "/Users/u1/Items" && query.contains("PersonIds=p501"))
                    {
                        (StatusCode::NOT_IMPLEMENTED, "Not Implemented")
                    } else if path == "/Users/u1/Items" && query.contains("PersonIds=p404") {
                        (StatusCode::NOT_FOUND, "Not Found")
                    } else if path == "/Users/u1/Items" && query.contains("SearchTerm=alien") {
                        (
                            StatusCode::OK,
                            r#"{"Items":[{"Id":"m4","Name":"Alien","Type":"Movie"}],"TotalRecordCount":1}"#,
                        )
                    } else if path == "/Users/u1/Items" && query.contains("PersonIds=p-ok") {
                        (
                            StatusCode::OK,
                            r#"{"Items":[{"Id":"m3","Name":"Blade Runner 2049","Type":"Movie"}],"TotalRecordCount":1}"#,
                        )
                    } else if path == "/Shows/Upcoming" && query.contains("StartIndex=0&") {
                        (
                            StatusCode::OK,
                            r#"{"Items":[{"Id":"up1","Name":"Premiere","Type":"Episode"}],"TotalRecordCount":1}"#,
                        )
                    } else if (path == "/Shows/Upcoming" || path == "/Genres")
                        && query.contains("StartIndex=501&")
                    {
                        (StatusCode::NOT_IMPLEMENTED, "Not Implemented")
                    } else if path == "/Shows/Upcoming"
                        || (path == "/Genres" && query.contains("StartIndex=404&"))
                    {
                        (StatusCode::NOT_FOUND, "Not Found")
                    } else if path == "/Genres" {
                        (
                            StatusCode::OK,
                            r#"{"Items":[{"Id":"g1","Name":"Sci-Fi","ChildCount":12}],"TotalRecordCount":1}"#,
                        )
                    } else {
                        (StatusCode::NOT_FOUND, "")
                    };
                    Ok::<_, std::convert::Infallible>(
                        Response::builder()
                            .status(status)
                            .header("content-type", "application/json")
                            .body(Full::new(HyperBytes::from(body)))
                            .unwrap(),
                    )
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(TokioIo::new(stream), svc)
                    .await;
            });
        }
    });

    let dir = TempDir::new("drivemby-p4");
    let db = Db::open_in_dir(&dir.0).unwrap();
    let secrets = new_test_secrets(db.clone(), "dm4");
    let tok_ref = secrets
        .put(
            SecretKind::DrivembyToken,
            "cat-mock",
            zeroize::Zeroizing::new("mock-token".into()),
            "Mock token",
        )
        .await
        .unwrap();
    let row = CatalogRow {
        id: "cat-mock".into(),
        kind: "drivemby".into(),
        name: "Mock".into(),
        server_url: format!("http://{addr}"),
        latest_server_url: format!("http://{addr}"),
        backup_urls: vec![],
        allow_http: true,
        user_name: "u@e.com".into(),
        user_id: "u1".into(),
        server_id: "srv1".into(),
        device_id: "dev1".into(),
        password_ref: None,
        token_ref: Some(tok_ref),
        auth_state: "ok".into(),
        prefer_original_strm: false,
        rev: 1,
        created_at: 1,
        modified_at: 1,
        deleted_at: None,
    };
    let (api_client, _, anon_http) = build_http_clients().unwrap();
    let session =
        DrivembySession::from_catalog(&row, api_client, anon_http, db.clone(), secrets, None).await;

    // 200 OK cases.
    let sim = session.get_similar("m1", Some(10)).await.unwrap();
    assert_eq!(sim.items.len(), 1);
    assert_eq!(sim.items[0].name, "Arrival");

    let person_ok = session.get_person_detail("p-ok").await.unwrap();
    assert!(person_ok.capability_supported);
    assert_eq!(person_ok.name, "Denis Villeneuve");
    assert_eq!(person_ok.birth_place.as_deref(), Some("Quebec"));

    let p_items = session
        .get_person_items("p-ok", &ItemsQueryParams::default())
        .await
        .unwrap();
    assert_eq!(p_items.items.len(), 1);
    assert_eq!(p_items.items[0].name, "Blade Runner 2049");
    let filtered_params = ItemsQueryParams {
        search_term: Some("alien".into()),
        ..Default::default()
    };
    let filtered = session
        .get_person_items("p-ok", &filtered_params)
        .await
        .unwrap();
    assert_eq!(filtered.items[0].name, "Alien");

    let upcoming = session.get_upcoming(None, None).await.unwrap();
    assert_eq!(upcoming.items[0].name, "Premiere");
    assert!(upcoming.capability_supported);
    assert!(!upcoming.from_cache);

    let genres = session.get_genres(None, None, None).await.unwrap();
    assert_eq!(genres.items.len(), 1);
    assert_eq!(genres.items[0].name, "Sci-Fi");

    // 404 / 501 graceful degradation.
    let sim_404 = session.get_similar("m404", Some(10)).await.unwrap();
    assert!(sim_404.items.is_empty());
    assert!(session
        .get_similar("m501", None)
        .await
        .unwrap()
        .items
        .is_empty());

    let person_501 = session.get_person_detail("p-missing").await.unwrap();
    assert!(!person_501.capability_supported);
    assert!(
        !session
            .get_person_detail("p404")
            .await
            .unwrap()
            .capability_supported
    );

    for status in [404, 501] {
        let pid = format!("p{status}");
        assert!(session
            .get_person_items(&pid, &ItemsQueryParams::default())
            .await
            .unwrap()
            .items
            .is_empty());
        let upcoming = session.get_upcoming(Some(status), None).await.unwrap();
        assert!(!upcoming.capability_supported);
        assert!(upcoming.items.is_empty());
        assert!(session
            .get_genres(None, Some(status), None)
            .await
            .unwrap()
            .items
            .is_empty());
    }

    // Offline degradation: stop server, expire fresh TTL -> stale cache fallback serves cached genres & uncached returns empty!
    db.cache_write(|tx| {
        tx.execute("UPDATE api_response_cache SET expires_at = 1", [])
            .unwrap();
        Ok(())
    })
    .await
    .unwrap();
    server_status.store(503, Ordering::Relaxed);
    assert_eq!(
        session.get_similar("m1", Some(10)).await.unwrap().items[0].name,
        "Arrival"
    );
    assert_eq!(
        session.get_person_detail("p-ok").await.unwrap().name,
        "Denis Villeneuve"
    );
    assert_eq!(
        session
            .get_person_items("p-ok", &filtered_params)
            .await
            .unwrap()
            .items[0]
            .name,
        "Alien"
    );
    let upcoming = session.get_upcoming(None, None).await.unwrap();
    assert_eq!(upcoming.items[0].name, "Premiere");
    assert!(upcoming.from_cache);
    assert_eq!(
        session.get_genres(None, None, None).await.unwrap().items[0].name,
        "Sci-Fi"
    );
    assert!(session.get_genres(None, Some(1), None).await.is_err());

    server_task.abort();
    assert!(server_task.await.unwrap_err().is_cancelled());
    db.cache_write(|tx| {
        tx.execute("UPDATE api_response_cache SET expires_at = 1", [])
            .unwrap();
        Ok(())
    })
    .await
    .unwrap();
    let genres_offline = session.get_genres(None, None, None).await.unwrap();
    assert_eq!(genres_offline.items.len(), 1);
    assert!(session
        .get_genres(None, Some(1), None)
        .await
        .unwrap()
        .items
        .is_empty());
    assert_eq!(
        session.get_similar("m1", Some(10)).await.unwrap().items[0].name,
        "Arrival"
    );
    let sim_uncached_offline = session
        .get_similar("m-never-cached", Some(5))
        .await
        .unwrap();
    assert!(sim_uncached_offline.items.is_empty());
    assert!(
        session
            .get_person_detail("p-ok")
            .await
            .unwrap()
            .capability_supported
    );
    assert!(
        !session
            .get_person_detail("p-offline")
            .await
            .unwrap()
            .capability_supported
    );
    assert_eq!(
        session
            .get_person_items("p-ok", &filtered_params)
            .await
            .unwrap()
            .items[0]
            .name,
        "Alien"
    );
    assert!(session
        .get_person_items("p-offline", &ItemsQueryParams::default())
        .await
        .unwrap()
        .items
        .is_empty());
    let upcoming_offline = session.get_upcoming(None, None).await.unwrap();
    assert!(upcoming_offline.capability_supported && upcoming_offline.from_cache);
    assert_eq!(upcoming_offline.items[0].name, "Premiere");
    let uncached = session.get_upcoming(Some(1), None).await.unwrap();
    assert!(!uncached.capability_supported && !uncached.from_cache && uncached.items.is_empty());

    db.close().await;
}

// ============================================================================
// 9. Four-File Capability Permission Matrix Verification (§5.2)
// ============================================================================

#[test]
fn capabilities_zero_expansion_for_player_and_strict_partitioning() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let read_perms = |file: &str| -> HashSet<String> {
        let content = fs::read_to_string(manifest_dir.join("capabilities").join(file)).unwrap();
        let val: serde_json::Value = serde_json::from_str(&content).unwrap();
        val["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str().map(ToString::to_string))
            .collect()
    };

    let player_perms = read_perms("player.json");
    let main_perms = read_perms("main.json");
    let settings_perms = read_perms("settings.json");
    let main_settings_perms = read_perms("main-settings.json");

    // Hard Gate P4-B3: player.json MUST NOT contain any Phase 4 write/settings/board/raw-file/cache permissions.
    for forbidden in [
        "allow-settings-set",
        "allow-settings-set-batch",
        "allow-settings-reset-group",
        "allow-service-config-list",
        "allow-service-config-upsert",
        "allow-board-create",
        "allow-board-import-json",
        "allow-raw-files-list",
        "allow-playback-start-raw-file",
        "allow-local-folder-pick-and-add",
        "allow-cache-clear-category",
        "allow-config-backup-export",
    ] {
        assert!(
            !player_perms.contains(forbidden),
            "player.json must NEVER include {forbidden}"
        );
    }

    // Settings-only commands MUST NOT appear in main.json or main-settings.json.
    for settings_only in [
        "allow-settings-reset-group",
        "allow-service-config-list",
        "allow-service-config-upsert",
        "allow-service-config-delete",
        "allow-cache-get-stats",
        "allow-cache-clear-category",
        "allow-feedback-create",
        "allow-config-backup-export",
        "allow-config-backup-import",
        "allow-rexscript-reorder-modules",
        "allow-window-save-settings-pane",
        "allow-app-check-update",
        "allow-app-install-update",
    ] {
        assert!(settings_perms.contains(settings_only));
        assert!(!main_perms.contains(settings_only));
        assert!(!main_settings_perms.contains(settings_only));
    }

    // Main-only commands MUST NOT appear in settings.json.
    for main_only in [
        "allow-board-create",
        "allow-board-update",
        "allow-board-import-json",
        "allow-raw-files-list",
        "allow-playback-start-raw-file",
        "allow-drivemby-get-similar",
        "allow-drivemby-get-person-detail",
        "allow-drivemby-get-upcoming",
        "allow-drivemby-get-genres",
    ] {
        assert!(main_perms.contains(main_only));
        assert!(!settings_perms.contains(main_only));
    }
}

#[test]
fn phase4_and_player_commands_match_their_build_invoke_and_window_partitions() {
    let build = include_str!("../../build.rs");
    let registered = include_str!("../lib.rs")
        .split_once("tauri::generate_handler![")
        .unwrap()
        .1
        .split_once("])")
        .unwrap()
        .0;
    let (legacy, added) = build.split_once("// Phase 5 Player").unwrap();
    let (phase5, phase4) = added.split_once("// Phase 4 Window").unwrap();
    let companion_commands = [
        "open_settings_window",
        "focus_main_window",
        "telemetry_log",
        "settings_get",
        "settings_get_all",
        "rexscript_search_danmu",
        "rexscript_get_danmu_detail",
        "rexscript_get_danmu_comments",
        "rexscript_list_subtitles",
        "rexscript_apply_subtitle",
    ];
    fn build_commands(section: &str) -> impl Iterator<Item = &str> {
        section
            .lines()
            .filter_map(|line| line.trim().strip_prefix('"')?.strip_suffix("\","))
    }
    let commands = build_commands(legacy)
        .filter(|cmd| cmd.starts_with("player_") || companion_commands.contains(cmd))
        .map(|cmd| (cmd, cmd != "player_open_window"))
        .chain(build_commands(phase5).map(|cmd| (cmd, true)))
        .chain(build_commands(phase4).map(|cmd| (cmd, false)));
    let sources = [
        include_str!("boards.rs"),
        include_str!("cache.rs"),
        include_str!("environments.rs"),
        include_str!("mod.rs"),
        include_str!("service_config.rs"),
        include_str!("watch.rs"),
        include_str!("window.rs"),
        include_str!("../lib.rs"),
        include_str!("../observability.rs"),
        include_str!("../updater.rs"),
        include_str!("../drivemby/mod.rs"),
        include_str!("../rexscript/mod.rs"),
        include_str!("../sources/raw_files.rs"),
        include_str!("../player/mod.rs"),
        include_str!("../player/tuning.rs"),
        include_str!("../player/local_media.rs"),
        include_str!("../player/coordinator/session.rs"),
        include_str!("../player/coordinator/segments.rs"),
        include_str!("../storage/mod.rs"),
    ];
    let caps: Vec<serde_json::Value> = [
        include_str!("../../capabilities/main.json"),
        include_str!("../../capabilities/settings.json"),
        include_str!("../../capabilities/main-settings.json"),
        include_str!("../../capabilities/player.json"),
    ]
    .iter()
    .map(|raw| serde_json::from_str(raw).unwrap())
    .collect();

    let mut checked = 0;
    let mut expected_player_permissions = HashSet::from(["core:default".to_string()]);
    for (cmd, player_allowed) in commands {
        assert!(
            registered
                .lines()
                .any(|line| { line.trim().trim_end_matches(',').rsplit("::").next() == Some(cmd) }),
            "{cmd} must be registered in generate_handler"
        );
        let signature = format!("fn {cmd}(");
        let function = sources
            .iter()
            .find_map(|source| source.split_once(&signature).map(|(_, function)| function))
            .unwrap_or_else(|| panic!("missing handler for {cmd}"));
        let function = function.split_once("\n}").unwrap().0;
        let (_, guard) = function
            .split_once("require_window_label(")
            .unwrap_or_else(|| panic!("missing runtime window guard for {cmd}"));
        let (_, guard) = guard.split_once("&[").unwrap();
        let (labels, command_arg) = guard.split_once(']').unwrap();
        assert_eq!(command_arg.split('"').nth(1), Some(cmd));
        let allowed: HashSet<&str> = labels.split('"').skip(1).step_by(2).collect();
        let permission = format!("allow-{}", cmd.replace('_', "-"));
        let granted: HashSet<&str> = caps
            .iter()
            .filter(|cap| {
                cap["permissions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|value| value == &permission)
            })
            .flat_map(|cap| {
                cap["windows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|value| value.as_str().unwrap())
            })
            .collect();
        assert_eq!(
            allowed, granted,
            "runtime and capabilities differ for {cmd}"
        );
        assert_eq!(
            allowed.contains("player"),
            player_allowed,
            "invalid player scope: {cmd}"
        );
        if player_allowed {
            expected_player_permissions.insert(permission);
        }
        if build_commands(phase5).any(|name| name == cmd) {
            assert_eq!(
                allowed.contains("main"),
                cmd == "player_get_session_context"
            );
            assert!(!allowed.contains("settings"));
        }
        checked += 1;
    }
    assert_eq!(checked, 101);
    let player = caps
        .iter()
        .find(|cap| cap["identifier"] == "player")
        .unwrap();
    assert_eq!(player["windows"], serde_json::json!(["player"]));
    let actual_player_permissions: HashSet<_> = player["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap().to_string())
        .collect();
    assert_eq!(actual_player_permissions, expected_player_permissions);

    let player: HashSet<&str> = caps[3]["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    assert_eq!(
        player,
        HashSet::from([
            "core:default",
            "allow-focus-main-window",
            "allow-open-settings-window",
            "allow-telemetry-log",
            "allow-player-attach",
            "allow-player-overlay-ready",
            "allow-player-close-window",
            "allow-player-toggle-pause",
            "allow-player-seek",
            "allow-player-set-volume",
            "allow-player-set-rate",
            "allow-player-toggle-fullscreen",
            "allow-player-set-topmost",
            "allow-player-set-tracks",
            "allow-player-set-audio-delay",
            "allow-player-set-sub-delay",
            "allow-player-apply-subtitle-style",
            "allow-player-set-video-tuning",
            "allow-player-capture-screenshot",
            "allow-player-pick-and-add-subtitle",
            "allow-player-import-local-danmu",
            "allow-player-get-session-context",
            "allow-player-list-season-episodes",
            "allow-player-switch-source",
            "allow-player-switch-episode",
            "allow-player-retry-current",
            "allow-player-skip-list",
            "allow-player-skip-upsert-manual",
            "allow-player-skip-delete-manual",
            "allow-player-list-media-modules",
            "allow-player-update-preference",
            "allow-player-update-preferences",
            "allow-player-get-status",
            "allow-settings-get",
            "allow-settings-get-all",
            "allow-rexscript-search-danmu",
            "allow-rexscript-get-danmu-detail",
            "allow-rexscript-get-danmu-comments",
            "allow-rexscript-list-subtitles",
            "allow-rexscript-apply-subtitle",
        ])
    );
}

#[test]
fn service_config_strict_shapes_and_recursive_credentials() {
    use super::service_config::validate_service_config_payload;
    use serde_json::json;

    for (kind, config, wrong_types) in [
        (
            "ai_subtitles",
            json!({"provider": "openai", "baseUrl": "https://api.example.com", "model": "small", "enabled": true}),
            json!({"enabled": "true"}),
        ),
        (
            "reverse_proxy",
            json!({"name": "proxy", "proxyUrl": "socks5h://proxy.example.com:1080", "username": "demo", "enabled": true, "boundCatalogIds": ["cat"]}),
            json!({"boundCatalogIds": [1]}),
        ),
        (
            "self_hosted_sub",
            json!({"enabled": true, "serverUrl": "https://sub.example.com", "authType": "password", "username": "demo", "requireOtp": true, "removeOnUnsubscribe": true, "lastVerifiedAt": 1}),
            json!({"authType": "Bearer"}),
        ),
        (
            "trakt",
            json!({"enabled": true, "username": "demo", "scrobblePlayback": true, "syncPlayed": true, "syncWatchlist": true, "syncFavorites": true, "lastSyncedAt": 1}),
            json!({"lastSyncedAt": "1"}),
        ),
        (
            "pro_license",
            json!({"edition": "pro", "email": "demo@example.com", "active": true, "activatedAt": 1}),
            json!({"active": 1}),
        ),
    ] {
        validate_service_config_payload(kind, &json!({})).unwrap();
        validate_service_config_payload(kind, &config).unwrap();
        assert!(validate_service_config_payload(kind, &wrong_types).is_err());
        assert!(validate_service_config_payload(kind, &json!({"unexpected": true})).is_err());
        let nested = json!({"extra": [{"nested": [{"Refresh_Token": "test"}]}]});
        assert!(validate_service_config_payload(kind, &nested)
            .unwrap_err()
            .message
            .contains("Plaintext credential"));
    }
    assert!(
        validate_service_config_payload("self_hosted_sub", &json!({"authMode": "password"}))
            .is_err()
    );
    assert!(validate_service_config_payload(
        "reverse_proxy",
        &json!({"proxyUrl": "https://u:p@example.com"})
    )
    .is_err());
}

#[tokio::test]
async fn password_mode_keep_clears_stored_hint_and_about_reports_public_status() {
    use super::service_config::get_service_config_db;
    use serde_json::json;

    let dir = TempDir::new("service-status");
    let db = Db::open_in_dir(&dir.0).unwrap();
    let secrets = new_test_secrets(db.clone(), "about");
    let initial = super::about_info_core(&db, &secrets).await.unwrap();
    let id = initial.device_id.unwrap();
    assert_eq!(
        uuid::Uuid::parse_str(&id).unwrap().get_version(),
        Some(uuid::Version::Random)
    );
    assert!(!initial.tmdb_key_configured && !initial.self_hosted_sub_active);
    assert_eq!(initial.webview2_version, tauri::webview_version().ok());

    let (token_view, _) = upsert_service_config_core(
        &db,
        &secrets,
        ServiceConfigUpsertRequest {
            service_id: "self_hosted_sub".into(),
            service_kind: "self_hosted_sub".into(),
            config: json!({"enabled": true, "authType": "token"}),
            secret_action: SecretAction::Set,
            secret_value: Some("test-credential".into()),
            secondary_secret_action: None,
            secondary_secret_value: None,
            expected_rev: None,
        },
    )
    .await
    .unwrap();
    assert!(token_view.masked_hint.is_some());
    let (password_view, _) = upsert_service_config_core(
        &db,
        &secrets,
        ServiceConfigUpsertRequest {
            service_id: "self_hosted_sub".into(),
            service_kind: "self_hosted_sub".into(),
            config: json!({"enabled": true, "authType": "password", "username": "demo"}),
            secret_action: SecretAction::Keep,
            secret_value: None,
            secondary_secret_action: None,
            secondary_secret_value: None,
            expected_rev: Some(token_view.rev),
        },
    )
    .await
    .unwrap();
    let row = get_service_config_db(&db, "self_hosted_sub")
        .await
        .unwrap()
        .unwrap();
    assert!(password_view.has_secret && password_view.masked_hint.is_none());
    assert!(row.masked_hint.is_none());
    let event = super::service_config::ServiceConfigChangedEvent::from_view(&password_view);
    let event_json = serde_json::to_value(event).unwrap();
    assert_eq!(event_json["active"], true);
    assert_eq!(event_json["hasSecret"], true);
    assert!(event_json.get("config").is_none());
    assert!(event_json.get("secretRef").is_none());
    assert!(!super::service_config::service_is_active(
        &json!({"enabled": false}),
        true
    ));

    let tmdb = secrets
        .put(
            SecretKind::TmdbApiKey,
            "tmdb",
            zeroize::Zeroizing::new("tmdb-fixture".into()),
            "Test key",
        )
        .await
        .unwrap();
    let reference = tmdb.clone();
    db.write(move |tx| {
        tx.execute(
            "INSERT OR REPLACE INTO tmdb_config (id, api_key_ref, rev, modified_at) VALUES (1, ?1, 1, 1)",
            [reference],
        ).unwrap();
        Ok(())
    }).await.unwrap();
    let configured = super::about_info_core(&db, &secrets).await.unwrap();
    assert_eq!(configured.device_id.as_deref(), Some(id.as_str()));
    assert!(configured.tmdb_key_configured && configured.self_hosted_sub_active);
    let wire = serde_json::to_string(&configured).unwrap();
    assert!(!wire.contains(&tmdb) && !wire.contains("test-credential"));

    secrets.delete(&tmdb).await.unwrap();
    delete_service_config_core(&db, &secrets, "self_hosted_sub")
        .await
        .unwrap();
    db.close().await;
    let reopened = Db::open_in_dir(&dir.0).unwrap();
    let info = super::about_info_core(&reopened, &secrets).await.unwrap();
    assert_eq!(info.device_id.as_deref(), Some(id.as_str()));
    assert!(!info.tmdb_key_configured && !info.self_hosted_sub_active);
    reopened.close().await;
}

#[tokio::test]
async fn subscription_test_sends_basic_or_bearer_auth_and_optional_otp() {
    use super::service_config::send_subscription_test;
    use serde_json::json;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        for (auth, otp) in [
            ("Basic ZGVtbzpmaXh0dXJl", Some("123456")),
            ("Bearer fixture", None),
        ] {
            let (stream, _) = listener.accept().await.unwrap();
            let mut reader = BufReader::new(stream);
            let mut headers = std::collections::BTreeMap::new();
            let mut line = String::new();
            loop {
                line.clear();
                assert_ne!(reader.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                if let Some((name, value)) = line.split_once(':') {
                    headers.insert(name.to_ascii_lowercase(), value.trim().to_string());
                }
            }
            assert_eq!(headers.get("authorization").map(String::as_str), Some(auth));
            assert_eq!(headers.get("x-otp-code").map(String::as_str), otp);
            reader
                .get_mut()
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
        }
    });

    let url = format!("http://{addr}");
    let basic =
        json!({"serverUrl": url, "authType": "password", "username": "demo", "requireOtp": true});
    assert_eq!(
        send_subscription_test(&basic, Some("fixture"), Some(" "))
            .await
            .unwrap_err()
            .code,
        "service.otpRequired"
    );
    assert!(
        send_subscription_test(&basic, Some("fixture"), Some(" 123456 "))
            .await
            .unwrap()
            .status()
            .is_success()
    );
    let token = json!({"serverUrl": url, "authType": "token"});
    assert!(send_subscription_test(&token, Some("fixture"), None)
        .await
        .unwrap()
        .status()
        .is_success());
    server.await.unwrap();
}

#[tokio::test]
async fn avatar_reencodes_large_jpeg_as_png_without_exif_or_trailer() {
    use image::{DynamicImage, GenericImageView, ImageFormat};
    use std::io::Cursor;

    let dir = TempDir::new("avatar-exif");
    let db = Db::open_in_dir(&dir.0).unwrap();
    db.ensure_bootstrap_defaults().await.unwrap();
    let mut jpeg = Cursor::new(Vec::new());
    DynamicImage::new_rgb8(1024, 256)
        .write_to(&mut jpeg, ImageFormat::Jpeg)
        .unwrap();
    let mut jpeg = jpeg.into_inner();
    // APP1 Exif with a little-endian TIFF header and empty IFD.
    let exif = b"Exif\0\0II\x2a\0\x08\0\0\0\0\0\0\0\0\0";
    let mut app1 = vec![0xff, 0xe1];
    app1.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
    app1.extend_from_slice(exif);
    jpeg.splice(2..2, app1);
    jpeg.extend_from_slice(b"private-trailing-metadata");

    save_custom_avatar_bytes_core(&db, "env-default", &jpeg)
        .await
        .unwrap();
    let (encoded, content_type) =
        super::environments::load_avatar_bytes_for_protocol(&db, "env-default")
            .await
            .unwrap();
    assert_eq!(content_type, "image/png");
    assert_eq!(
        image::load_from_memory(&encoded).unwrap().dimensions(),
        (512, 128)
    );
    assert!(!encoded
        .windows(4)
        .any(|chunk| chunk == b"Exif" || chunk == b"eXIf"));
    assert!(!encoded.windows(8).any(|chunk| chunk == b"private-"));
    assert!(
        save_custom_avatar_bytes_core(&db, "env-default", b"\xff\xd8\xffbad")
            .await
            .is_err()
    );
    let mut oversize = Cursor::new(Vec::new());
    DynamicImage::new_rgb8(8193, 1)
        .write_to(&mut oversize, ImageFormat::Png)
        .unwrap();
    assert!(
        save_custom_avatar_bytes_core(&db, "env-default", oversize.get_ref())
            .await
            .is_err()
    );
    db.close().await;
}

#[tokio::test]
async fn global_board_lock_blocks_name_and_sections_even_if_unlocked() {
    let dir = TempDir::new("board-global-lock");
    let db = Db::open_in_dir(&dir.0).unwrap();
    db.ensure_bootstrap_defaults().await.unwrap();
    let board = super::boards::get_board_db(&db, "board-default")
        .await
        .unwrap()
        .unwrap();
    db.set_setting_raw("interface.lockHomeBoard".into(), "true".into(), None)
        .await
        .unwrap();
    for (name, sections) in [(Some("New name".into()), None), (None, Some(Vec::new()))] {
        let result = update_board_core(
            &db,
            BoardUpdateRequest {
                board_id: board.id.clone(),
                name,
                locked: Some(false),
                sections,
                expected_rev: board.rev,
            },
        )
        .await;
        assert_eq!(result.unwrap_err().code, "board.locked");
    }
    assert_eq!(
        super::boards::get_board_db(&db, &board.id)
            .await
            .unwrap()
            .unwrap()
            .rev,
        board.rev
    );
    db.close().await;
}

#[test]
fn board_string_validation_and_external_install_id_stripping() {
    use serde_json::json;
    let mut doc = json!({"schemaVersion": 1, "board": {"name": "Example", "sections": [{
        "sectionId": "s1", "title": "Example", "style": "list", "source": {
            "kind": "rexscript", "widgetId": "widget", "moduleId": "module", "installId": "untrusted-id"
        }
    }]}});
    let board = parse_and_validate_board_export(&doc.to_string()).unwrap();
    assert!(matches!(
        board.board.sections[0].source,
        BoardSectionSource::Rexscript {
            install_id: None,
            ..
        }
    ));
    for source in [
        json!({"kind": "savedFilter", "filterId": "id", "label": "label", "query": {"sourceIds": ["file://local"]}}),
        json!({"kind": "savedFilter", "filterId": "id", "label": "label", "query": {"studio": "x".repeat(129)}}),
        json!({"kind": "savedFilter", "filterId": "id", "label": "label", "query": {"keyword": "with\ncontrol"}}),
        json!({"kind": "drivemby", "preset": "movies", "genres": vec!["genre"; 101]}),
        json!({"kind": "drivemby", "preset": "movies", "sortBy": ["javascript:invalid"]}),
        json!({"kind": "local_subscriptions", "status": "data:invalid"}),
        json!({"kind": "local_subscriptions", "params": {"file://forbidden": "value"}}),
    ] {
        doc["board"]["sections"][0]["source"] = source;
        assert!(
            parse_and_validate_board_export(&doc.to_string()).is_err(),
            "{doc}"
        );
    }
}

#[cfg(windows)]
#[tokio::test]
async fn replaced_local_root_junction_is_rejected_by_browse_and_player() {
    use crate::sources::raw_files::resolve_local_folder_target;
    let dir = TempDir::new("replaced-root");
    let app_data = dir.0.join("app-data");
    let db = Db::open_in_dir(&app_data).unwrap();
    let root = dir.0.join("media");
    let replacement = dir.0.join("replacement");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&replacement).unwrap();
    fs::write(replacement.join("movie.mkv"), []).unwrap();
    let folder = register_local_folder_core(&db, &root, None).await.unwrap();
    fs::remove_dir(&root).unwrap();
    let junction = std::process::Command::new("cmd")
        .args(["/D", "/C", "mklink", "/J"])
        .arg(&root)
        .arg(&replacement)
        .output()
        .unwrap();
    assert!(junction.status.success(), "{junction:?}");

    let browse = resolve_local_folder_target(&root, &app_data, &[], true).unwrap_err();
    let playback = validate_media_target(
        &root.join("movie.mkv").to_string_lossy(),
        &MediaOrigin::LocalFolder {
            folder_id: folder.id,
            canonical_root: root.clone(),
            app_data_dir: app_data.clone(),
        },
    );
    fs::remove_dir(&root).unwrap();
    assert_eq!(browse.code, "rawFiles.reparsePointRejected");
    assert!(playback.unwrap_err().contains("reparse point"));
    assert!(resolve_local_folder_target(&app_data, &app_data, &[], true).is_err());
    db.close().await;
}

#[test]
fn picture_sound_group_includes_danmu_settings() {
    let keys = crate::storage::setting_keys_for_group("picture-sound").unwrap();
    for key in ALLOWED_SETTING_KEYS
        .iter()
        .filter(|key| key.starts_with("danmu."))
    {
        assert!(keys.contains(key), "{key}");
    }
}

fn backup_catalog(id: &str, token_ref: Option<String>) -> CatalogRow {
    CatalogRow {
        id: id.into(),
        kind: "drivemby".into(),
        name: "Fixture".into(),
        server_url: "http://fixture.invalid".into(),
        latest_server_url: "http://fixture.invalid".into(),
        backup_urls: Vec::new(),
        allow_http: true,
        user_name: "fixture".into(),
        user_id: "u1".into(),
        server_id: "s1".into(),
        device_id: "test-device".into(),
        password_ref: None,
        token_ref,
        auth_state: "ok".into(),
        prefer_original_strm: false,
        rev: 1,
        created_at: 1,
        modified_at: 1,
        deleted_at: None,
    }
}

#[tokio::test]
async fn bound_proxy_is_used_only_for_its_catalog_and_binding_changes_evict_sessions() {
    use crate::drivemby::DrivembyRegistry;
    use http_body_util::Full;
    use hyper::service::service_fn;
    use hyper_util::rt::TokioIo;
    use serde_json::json;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_url = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let svc = service_fn(|req: hyper::Request<hyper::body::Incoming>| async move {
            assert_eq!(req.uri().host(), Some("fixture.invalid"));
            assert_eq!(
                req.headers()["proxy-authorization"],
                "Basic ZGVtbzpmaXh0dXJl"
            );
            Ok::<_, std::convert::Infallible>(hyper::Response::new(Full::new(bytes::Bytes::from_static(
                br#"{"Items":[{"Id":"view1","Name":"From proxy","Type":"CollectionFolder"}],"TotalRecordCount":1}"#,
            ))))
        });
        hyper::server::conn::http1::Builder::new()
            .keep_alive(false)
            .serve_connection(TokioIo::new(stream), svc)
            .await
            .unwrap();
    });
    let dir = TempDir::new("bound-proxy");
    let db = Db::open_in_dir(&dir.0).unwrap();
    let secrets = new_test_secrets(db.clone(), "proxy");
    let token = secrets
        .put(
            SecretKind::DrivembyToken,
            "cat-bound",
            zeroize::Zeroizing::new("test-token".into()),
            "Test token",
        )
        .await
        .unwrap();
    db.insert_catalog(backup_catalog("cat-bound", Some(token.clone())))
        .await
        .unwrap();
    db.insert_catalog(backup_catalog("cat-unbound", None))
        .await
        .unwrap();
    let registry = DrivembyRegistry::new(db.clone(), secrets.clone(), None).unwrap();
    let original = registry.require_session("cat-bound").await.unwrap();

    let update = |enabled| ServiceConfigUpsertRequest {
        service_id: "proxy:test".into(),
        service_kind: "reverse_proxy".into(),
        config: json!({"proxyUrl": proxy_url, "username": "demo", "enabled": enabled, "boundCatalogIds": ["cat-bound"]}),
        secret_action: if enabled {
            SecretAction::Set
        } else {
            SecretAction::Keep
        },
        secret_value: enabled.then(|| "fixture".into()),
        secondary_secret_action: None,
        secondary_secret_value: None,
        expected_rev: None,
    };
    let (_, affected) = upsert_service_config_core(&db, &secrets, update(true))
        .await
        .unwrap();
    assert_eq!(affected, HashSet::from(["cat-bound".to_string()]));
    db.set_setting_raw("proxy.enabled".into(), "true".into(), None)
        .await
        .unwrap();
    registry.invalidate_proxy_sessions(None);

    let unaffected = registry.require_session("cat-unbound").await.unwrap();
    let proxied = registry.require_session("cat-bound").await.unwrap();
    assert!(!std::sync::Arc::ptr_eq(&original, &proxied));
    assert_eq!(
        proxied.get_views().await.unwrap().items[0].name,
        "From proxy"
    );
    server.await.unwrap();

    let (_, affected) = upsert_service_config_core(&db, &secrets, update(false))
        .await
        .unwrap();
    registry.invalidate_proxy_sessions(Some(&affected));
    assert!(std::sync::Arc::ptr_eq(
        &unaffected,
        &registry.require_session("cat-unbound").await.unwrap()
    ));
    assert!(!std::sync::Arc::ptr_eq(
        &proxied,
        &registry.require_session("cat-bound").await.unwrap()
    ));
    delete_service_config_core(&db, &secrets, "proxy:test")
        .await
        .unwrap();
    secrets.delete(&token).await.unwrap();
    db.close().await;
}

#[tokio::test]
async fn backup_roundtrip_keeps_safe_https_and_reports_only_committed_changes() {
    use serde_json::{json, Value};
    let dir = TempDir::new("backup-roundtrip");
    let db = Db::open_in_dir(&dir.0).unwrap();
    db.ensure_bootstrap_defaults().await.unwrap();
    db.insert_catalog(backup_catalog("cat-test", None))
        .await
        .unwrap();
    let board = super::boards::get_board_db(&db, "board-default")
        .await
        .unwrap()
        .unwrap();
    let sections = serde_json::from_value(json!([{
        "sectionId": "p4", "style": "list", "title": "External catalog", "source": {
            "kind":"rexscript", "widgetId":"test", "moduleId":"test", "installId":"private-install",
            "params": {"feed": "https://example.com/feed", "password": "plaintext-fixture",
                       "signed": "https://example.com/feed?token=credential"}
        }
    }]))
    .unwrap();
    update_board_core(
        &db,
        BoardUpdateRequest {
            board_id: board.id,
            name: Some("Restored board".into()),
            locked: None,
            sections: Some(sections),
            expected_rev: board.rev,
        },
    )
    .await
    .unwrap();
    db.set_setting_raw("player.defaultVolume".into(), "60".into(), None)
        .await
        .unwrap();
    db.write(|tx| {
        tx.execute(
            "INSERT INTO user_media_state (catalog_id, item_id, played, position_ticks) VALUES ('cat-test', 'movie', 1, 123)",
            [],
        ).unwrap();
        Ok(())
    }).await.unwrap();

    let (backup, last_export) = config_backup_export_core(&db).await.unwrap();
    assert_eq!(last_export.key, "sync.lastBackupAt");
    assert_eq!(last_export.value, json!(backup.exported_at));
    assert!(backup.raw_json.contains("https://example.com/feed"));
    assert!(!backup.raw_json.contains("plaintext-fixture"));
    assert!(!backup.raw_json.contains("token=credential"));
    assert!(!backup.raw_json.contains("private-install"));
    let mut doc: Value = serde_json::from_str(&backup.raw_json).unwrap();
    assert_eq!(doc["watchState"][0]["positionTicks"], 123);

    db.write(|tx| {
        tx.execute(
            "UPDATE environments SET name = 'Changed' WHERE id = 'env-default'",
            [],
        )
        .unwrap();
        tx.execute(
            "UPDATE home_boards SET name = 'Changed' WHERE id = 'board-default'",
            [],
        )
        .unwrap();
        tx.execute("DELETE FROM user_media_state", []).unwrap();
        Ok(())
    })
    .await
    .unwrap();
    db.set_setting_raw("player.defaultVolume".into(), "50".into(), None)
        .await
        .unwrap();
    doc["homeBoards"].as_array_mut().unwrap().push(json!({
        "id": "missing-board", "environmentId": "missing-env", "name": "Skipped", "locked": false,
        "sections": [], "sortOrder": 0
    }));
    let restored = config_backup_import_core(&db, &doc.to_string())
        .await
        .unwrap();
    assert_eq!(restored.result.boards_restored, 1);
    assert_eq!(restored.result.settings_restored, 1);
    assert_eq!(restored.result.environments_restored, 1);
    assert_eq!(restored.settings[0].key, "player.defaultVolume");
    assert_eq!(restored.environments[0].0, "env-default");
    assert_eq!(restored.boards[0].1, "board-default");
    assert_eq!(
        db.get_user_media_state("cat-test", "movie")
            .await
            .unwrap()
            .unwrap()
            .position_ticks,
        123
    );
    let unchanged = config_backup_import_core(&db, &backup.raw_json)
        .await
        .unwrap();
    assert!(
        unchanged.boards.is_empty()
            && unchanged.settings.is_empty()
            && unchanged.environments.is_empty()
    );

    for (section, field, invalid) in [
        ("environments", "id", json!("../env")),
        ("environments", "name", json!("Environment\r")),
        ("environments", "avatarId", json!("file:///avatar")),
        ("environments", "sidebarConfig", json!(["wrong"])),
        (
            "environments",
            "sidebarConfig",
            json!({"oversize": "x".repeat(65_537)}),
        ),
        ("homeBoards", "id", json!("invalid?id")),
        ("homeBoards", "name", json!("Board\n")),
    ] {
        let mut invalid_doc = doc.clone();
        invalid_doc[section][0][field] = invalid;
        assert_eq!(
            config_backup_import_core(&db, &invalid_doc.to_string())
                .await
                .unwrap_err()
                .code,
            "backup.invalidFormat"
        );
    }

    for key in [
        "sync.includeBoards",
        "sync.includeSettings",
        "sync.includeWatchState",
    ] {
        db.set_setting_raw(key.into(), "false".into(), None)
            .await
            .unwrap();
    }
    let (empty, _) = config_backup_export_core(&db).await.unwrap();
    assert!(
        !empty.included_scopes.boards
            && !empty.included_scopes.settings
            && !empty.included_scopes.watch_state
    );
    let empty: Value = serde_json::from_str(&empty.raw_json).unwrap();
    assert_eq!(empty["settings"], json!({}));
    for scope in ["environments", "homeBoards", "watchState"] {
        assert_eq!(empty[scope], json!([]));
    }
    db.close().await;
}

#[tokio::test]
async fn deleting_active_board_returns_updated_environment_revision() {
    let dir = TempDir::new("board-delete-event");
    let db = Db::open_in_dir(&dir.0).unwrap();
    db.ensure_bootstrap_defaults().await.unwrap();
    let backup = create_board_core(&db, "env-default".into(), "Alternative".into(), Vec::new())
        .await
        .unwrap();
    let (env_id, _, env_rev) = delete_board_core(&db, "board-default").await.unwrap();
    let environment = super::environments::get_environment_db(&db, &env_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        environment.active_board_id.as_deref(),
        Some(backup.id.as_str())
    );
    assert_eq!(env_rev, Some(environment.rev));
    db.close().await;
}

#[tokio::test]
async fn clearing_shared_cache_keeps_script_results_and_epoch() {
    let dir = TempDir::new("shared-cache");
    let db = Db::open_in_dir(&dir.0).unwrap();
    let secrets = new_test_secrets(db.clone(), "shared-cache");
    let hub = ScriptEngineHub::new(db.clone(), secrets).unwrap();
    let lock = CacheMaintenanceLock::new();
    let stats = cache_get_stats_core(&db).await.unwrap();
    #[cfg(windows)]
    assert!(stats.free_disk_bytes.is_some());
    #[cfg(not(windows))]
    assert!(stats.free_disk_bytes.is_none());

    db.write(|tx| {
        tx.execute(
            "INSERT INTO script_shared_cache VALUES ('fixture', 'key', 'true', 1)",
            [],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO script_cache_epochs VALUES ('results', 7, 1)",
            [],
        )
        .unwrap();
        Ok(())
    })
    .await
    .unwrap();
    db.cache_write(|tx| {
        tx.execute(
            "INSERT INTO script_results (cache_key, kind, install_id, install_rev, cache_epoch, payload_json, stored_at, expires_at)
             VALUES ('fixture', 'list', 'fixture', 1, 7, '{}', 1, 2)", [],
        ).unwrap();
        Ok(())
    }).await.unwrap();

    let cleared =
        cache_clear_category_core(&db, &hub, &lock, false, CacheCategory::ScriptSharedCache)
            .await
            .unwrap();
    assert_eq!(cleared.freed_bytes, Bytes(4));
    db.read(|conn| {
        let entries: i64 = conn
            .query_row("SELECT COUNT(*) FROM script_shared_cache", [], |row| {
                row.get(0)
            })
            .unwrap();
        let epoch: i64 = conn
            .query_row(
                "SELECT epoch FROM script_cache_epochs WHERE scope = 'results'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!((entries, epoch), (0, 7));
        Ok(())
    })
    .await
    .unwrap();
    db.cache_read(|conn| {
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM script_results", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rows, 1);
        Ok(())
    })
    .await
    .unwrap();
    hub.shutdown().await;
    db.close().await;
}
