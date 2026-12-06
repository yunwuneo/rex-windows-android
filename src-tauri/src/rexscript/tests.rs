//! Comprehensive offline compatibility, security, transport, VM isolation, and lifecycle tests
//! for Phase 3 RexScript v0.0.6 runtime (`docs/specs/02-rexscript-runtime.md` §5 &
//! `docs/reviews/phase3-arch-review.md` §3).

use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flate2::write::{DeflateEncoder, GzEncoder, ZlibEncoder};
use flate2::Compression;
use serde_json::json;
use tokio_util::sync::CancellationToken;
use url::Url;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::rexscript::archive::BoundedZipArchive;
use crate::rexscript::manager::{
    ModuleParamWriteItem, ScriptEngineHub, SetTmdbConfigRequest,
};
use crate::rexscript::media::{rewrite_hls_playlist_with_mint, PluginMediaProxy};
use crate::rexscript::net::{
    build_tmdb_target_url, clamp_timeout_secs, filter_plugin_headers, is_public_ip,
    validate_egress_url, HopFuture, PluginHttpRequest, RawHttpTransport, RexNetService,
    SingleHopRequest, SingleHopResponse,
};
use crate::rexscript::types::{
    detect_encrypted_envelope, validate_required_version, DetailArgs, EncryptedEnvelopeKind,
};
use crate::rexscript::vm::{probe_script_source, InvokeArg, KvBackend, ScriptVmHandle, VmBudgets};
use crate::storage::db::{map_sqlite_err, Db};
use crate::storage::secrets::{SecretStore, MAX_CREDMAN_PAYLOAD_BYTES};

struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new(label: &str) -> Self {
        let p = std::env::temp_dir().join(format!("rex-p3-{label}-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

type MockHandler = Arc<dyn Fn(SingleHopRequest) -> AppResult<SingleHopResponse> + Send + Sync>;

struct MockTransport {
    handler: MockHandler,
    calls: Arc<AtomicUsize>,
    recorded: Arc<Mutex<Vec<SingleHopRequest>>>,
    delay: Duration,
}

impl MockTransport {
    fn new<F>(f: F) -> Arc<Self>
    where
        F: Fn(SingleHopRequest) -> AppResult<SingleHopResponse> + Send + Sync + 'static,
    {
        Arc::new(Self {
            handler: Arc::new(f),
            calls: Arc::new(AtomicUsize::new(0)),
            recorded: Arc::new(Mutex::new(Vec::new())),
            delay: Duration::ZERO,
        })
    }

    fn with_delay<F>(delay: Duration, f: F) -> Arc<Self>
    where
        F: Fn(SingleHopRequest) -> AppResult<SingleHopResponse> + Send + Sync + 'static,
    {
        Arc::new(Self {
            handler: Arc::new(f),
            calls: Arc::new(AtomicUsize::new(0)),
            recorded: Arc::new(Mutex::new(Vec::new())),
            delay,
        })
    }

    fn call_count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl RawHttpTransport for MockTransport {
    fn execute_hop(&self, req: SingleHopRequest, cancel: CancellationToken) -> HopFuture {
        let handler = self.handler.clone();
        let calls = self.calls.clone();
        let recorded = self.recorded.clone();
        let delay = self.delay;
        Box::pin(async move {
            calls.fetch_add(1, Ordering::SeqCst);
            recorded.lock().unwrap().push(req.clone());
            if !delay.is_zero() {
                tokio::select! {
                    _ = cancel.cancelled() => {
                        return Err(AppError::non_retryable("rexscript.http.cancelled", "cancelled"));
                    }
                    _ = tokio::time::sleep(delay) => {}
                }
            }
            handler(req)
        })
    }
}

fn json_resp(status: u16, val: serde_json::Value) -> AppResult<SingleHopResponse> {
    Ok(SingleHopResponse {
        status,
        headers: vec![("content-type".to_string(), "application/json".to_string())],
        body: serde_json::to_vec(&val).unwrap(),
    })
}

fn text_resp(status: u16, ct: &str, body: &[u8]) -> AppResult<SingleHopResponse> {
    Ok(SingleHopResponse {
        status,
        headers: vec![("content-type".to_string(), ct.to_string())],
        body: body.to_vec(),
    })
}

fn make_test_hub(
    dir: &TempDir,
    transport: Arc<dyn RawHttpTransport>,
    budgets: VmBudgets,
) -> (Db, SecretStore, ScriptEngineHub) {
    let db = Db::open_in_dir(&dir.0).unwrap();
    let prefix = format!("RexTest-{}/v1/", Uuid::new_v4().simple());
    let secrets = crate::storage::secrets::test_store(db.clone(), prefix);
    let net = Arc::new(RexNetService::with_transport(transport));
    let hub = ScriptEngineHub::with_net(db.clone(), secrets.clone(), net, budgets).unwrap();
    (db, secrets, hub)
}

#[test]
fn rexscript_ipc_permissions_follow_the_three_window_allowlists() {
    use tauri::ipc::Origin;

    let mut context: tauri::Context<tauri::Wry> = tauri::generate_context!();
    let acl = context.runtime_authority_mut();
    let groups: &[(&[&str], &[&str])] = &[
        (&["main", "settings"], &["rexscript_list_modules"]),
        (
            &["main"],
            &[
                "rexscript_list",
                "rexscript_search",
                "rexscript_detail",
                "rexscript_resolve_stream",
                "playback_start_module",
            ],
        ),
        (
            &["settings"],
            &[
                "rexscript_list_sources",
                "rexscript_import_local",
                "rexscript_import_url",
                "rexscript_import_source",
                "rexscript_refresh_source",
                "rexscript_remove_source",
                "rexscript_update_module",
                "rexscript_rollback_module",
                "rexscript_set_module_enabled",
                "rexscript_uninstall_module",
                "rexscript_get_module_params",
                "rexscript_set_module_params",
                "rexscript_clear_caches",
                "rexscript_get_tmdb_config",
                "rexscript_set_tmdb_config",
                "rexscript_test_invoke",
            ],
        ),
        (
            &["player"],
            &[
                "rexscript_search_danmu",
                "rexscript_get_danmu_detail",
                "rexscript_get_danmu_comments",
                "rexscript_list_subtitles",
                "rexscript_apply_subtitle",
            ],
        ),
    ];
    let remote = Origin::Remote {
        url: Url::parse("https://webview.example.com").unwrap(),
    };
    for &(allowed_windows, commands) in groups {
        for &command in commands {
            for window in ["main", "settings", "player", "unrelated"] {
                assert_eq!(
                    acl.resolve_access(command, window, window, &Origin::Local).is_some(),
                    allowed_windows.contains(&window),
                    "local ACL for {window} and {command}"
                );
                assert!(
                    acl.resolve_access(command, window, window, &remote).is_none(),
                    "remote ACL for {window} and {command}"
                );
            }
        }
    }

    for command in ["playback_open_local", "settings_set", "drivemby_login"] {
        assert!(acl.resolve_access(command, "player", "player", &Origin::Local).is_none());
    }
}

#[tokio::test]
async fn stale_vm_cannot_mutate_private_storage_or_shared_cache_after_revision_commit() {
    let dir = TempDir::new("stale-vm-storage");
    let transport = MockTransport::new(|_| panic!("storage fixture must stay offline"));
    let (db, _secrets, hub) = make_test_hub(&dir, transport.clone(), VmBudgets::default());
    let source = r#"
WidgetMetadata = {
  id: "test.stale.storage", title: "Storage", version: "1.0.0", requiredVersion: "0.0.6",
  modules: [{ id: "seed", title: "Seed", functionName: "seed" }]
};
function seed() {
  Widget.storage.set("keep", "private");
  Widget.sharedCache.set("revision-test", "keep", "shared");
  return [];
}
function mutate() {
  const mutations = [
    () => Widget.storage.set("keep", "stale"),
    () => Widget.storage.remove("keep"),
    () => Widget.storage.clear(),
    () => Widget.sharedCache.set("revision-test", "keep", "stale"),
    () => Widget.sharedCache.remove("revision-test", "keep")
  ];
  const errors = mutations.map(write => {
    try { write(); return null; } catch (err) { return String(err).split("]")[0] + "]"; }
  });
  return { errors, private: Widget.storage.get("keep"), shared: Widget.sharedCache.get("revision-test", "keep") };
}
"#;
    let installed = hub.import_local_source_text("storage.js", source).await.unwrap();
    let budgets = VmBudgets::default();
    // Keep a worker alive across a real update to exercise the DB guard independently of eviction.
    let old_worker = ScriptVmHandle::spawn(
        installed.install_id.clone(),
        installed.install_rev,
        source.to_string(),
        BTreeMap::new(),
        KvBackend::Sqlite {
            db: db.clone(),
            install_id: installed.install_id.clone(),
            install_rev: installed.install_rev,
            timeout: budgets.sync_kv_timeout,
        },
        Arc::new(RexNetService::with_transport(transport)),
        tokio::runtime::Handle::current(),
        budgets,
    )
    .unwrap();
    old_worker
        .invoke("seed".into(), InvokeArg::None, "en".into(), CancellationToken::new())
        .await
        .unwrap();
    let updated = hub
        .import_local_source_text("storage.js", &source.replace("1.0.0", "2.0.0"))
        .await
        .unwrap();
    assert_eq!(updated.install_id, installed.install_id);
    assert_eq!(updated.install_rev, installed.install_rev + 1);
    let after = old_worker
        .invoke("mutate".into(), InvokeArg::None, "en".into(), CancellationToken::new())
        .await
        .unwrap()
        .raw
        .into_json("mutate")
        .unwrap();
    old_worker.shutdown_and_join(Duration::from_secs(1));
    assert_eq!(
        after,
        json!({
            "errors": vec!["[rexscript.vm.staleRevision]"; 5],
            "private": "private",
            "shared": "shared"
        })
    );
    hub.shutdown().await;
    db.close().await;
}

#[tokio::test]
async fn tmdb_bridge_rejects_missing_key_and_ignores_plugin_key_overrides() {
    let dir = TempDir::new("tmdb-credential");
    let transport = MockTransport::new(|_| json_resp(200, json!({"results": []})));
    let (db, _secrets, hub) = make_test_hub(&dir, transport.clone(), VmBudgets::default());
    let source = r#"
WidgetMetadata = {
  id: "test.tmdb.config", title: "TMDB config", version: "1.0.0", requiredVersion: "0.0.6",
  modules: [{ id: "check", title: "Check", functionName: "check" }]
};
async function check() {
  try {
    return await Widget.tmdb.get("discover/movie?API%5FKEY=from-path&language=zh-CN", {
      params: { api_key: "from-params", Api_Key: ["first", "second"], page: 2 }
    });
  } catch (err) {
    return { message: err.message };
  }
}
"#;
    let module = hub.import_local_source_text("tmdb.js", source).await.unwrap();
    let invoke = || hub.invoke_test_entry(
        &module.install_id, "check", HashMap::new(), CancellationToken::new()
    );
    let missing = invoke().await.unwrap();
    assert_eq!(missing.payload, json!({ "message": "TMDB 桥未配置" }));
    assert_eq!(transport.call_count(), 0);
    let configured = hub.set_tmdb_config(SetTmdbConfigRequest {
        api_key_action: "set".into(),
        api_key: Some("configured-test-key".into()),
        proxy_base_url: Some("https://tmdb.example.com/rex/3".into()),
        expected_rev: None,
    }).await.unwrap();
    assert_eq!(invoke().await.unwrap().payload, json!({"results": []}));

    let calls = transport.recorded.lock().unwrap().clone();
    let [call] = calls.as_slice() else { panic!("expected exactly one TMDB request"); };
    assert_eq!(call.url.host_str(), Some("tmdb.example.com"));
    assert_eq!(call.url.path(), "/rex/3/discover/movie");
    let mut query: Vec<_> = call.url.query_pairs().into_owned().collect();
    query.sort();
    assert_eq!(query, [
        ("api_key".into(), "configured-test-key".into()),
        ("language".into(), "zh-CN".into()),
        ("page".into(), "2".into()),
    ]);
    hub.set_tmdb_config(SetTmdbConfigRequest {
        api_key_action: "clear".into(),
        api_key: None,
        proxy_base_url: None,
        expected_rev: Some(configured.rev),
    }).await.unwrap();
    hub.shutdown().await;
    db.close().await;
}

#[tokio::test]
async fn redirects_307_and_308_preserve_post_body_and_content_type() {
    let transport = MockTransport::new(|request| match request.url.path() {
        "/start" => Ok(SingleHopResponse {
            status: 307,
            headers: vec![("location".into(), "/next".into())],
            body: Vec::new(),
        }),
        "/next" => Ok(SingleHopResponse {
            status: 308,
            headers: vec![("location".into(), "/finish".into())],
            body: Vec::new(),
        }),
        "/finish" => json_resp(200, json!({"ok": true})),
        path => panic!("unexpected POST hop {path}"),
    });
    let net = RexNetService::with_transport(transport.clone());
    let request = serde_json::from_value(json!({
        "url": "https://a.example.com/start",
        "method": "POST",
        "data": { "title": "Rex" }
    }))
    .unwrap();
    let response = net
        .execute_plugin_http("install", 1, request, CancellationToken::new())
        .await;
    assert_eq!(response.status_code, Some(200));
    assert_eq!(response.data, Some(json!({"ok": true})));

    let calls = transport.recorded.lock().unwrap();
    assert_eq!(calls.len(), 3);
    for (call, path) in calls.iter().zip(["/start", "/next", "/finish"]) {
        assert_eq!(call.url.path(), path);
        assert_eq!(call.method, http::Method::POST);
        assert_eq!(call.body.as_deref(), Some(br#"{"title":"Rex"}"#.as_slice()));
        assert!(call.headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("content-type") && value == "application/json"
        }));
    }
}

#[tokio::test]
async fn https_downgrades_stop_before_sending_a_credentialed_redirect() {
    let transport = MockTransport::new(|request| match request.url.path() {
        "/cookie" => Ok(SingleHopResponse {
            status: 200,
            headers: vec![("set-cookie".into(), "session=fixture; Path=/".into())],
            body: Vec::new(),
        }),
        "/redirect" => Ok(SingleHopResponse {
            status: 302,
            headers: vec![("location".into(), "http://a.example.com/finish".into())],
            body: Vec::new(),
        }),
        "/redirect-with-cookie" => Ok(SingleHopResponse {
            status: 302,
            headers: vec![
                ("location".into(), "http://a.example.com/finish".into()),
                ("set-cookie".into(), "session=fresh; Path=/".into()),
            ],
            body: Vec::new(),
        }),
        "/finish" => json_resp(200, json!({"ok": true})),
        path => panic!("unexpected downgrade hop {path}"),
    });
    let net = RexNetService::with_transport(transport.clone());
    let fetch = |install, path, headers| {
        let request = serde_json::from_value(json!({
            "url": format!("https://a.example.com/{path}"),
            "headers": headers
        }))
        .unwrap();
        net.execute_plugin_http(install, 1, request, CancellationToken::new())
    };
    assert_eq!(fetch("cookie-jar", "cookie", json!({})).await.status_code, Some(200));
    for (install, headers) in [
        ("explicit-header", json!({"Authorization": "Bearer fixture"})),
        ("custom-header", json!({"X-AuTh-ToKeN": "fixture"})),
        ("explicit-cookie", json!({"cOoKiE": "session=explicit"})),
        ("cookie-jar", json!({})),
    ] {
        let before = transport.call_count();
        let result = fetch(install, "redirect", headers).await;
        assert_eq!(result.status_code, None);
        assert!(result.error.unwrap().message.contains("Refused HTTPS-to-HTTP"));
        assert_eq!(transport.call_count(), before + 1);
    }
    let before = transport.call_count();
    let err = net
        .fetch_controlled_bytes(
            "https://a.example.com/redirect",
            &BTreeMap::from([("X-Auth-Token".into(), "fixture".into())]),
            Duration::from_secs(3),
            1024,
            false,
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(err.code, "rexscript.http.blockedTarget");
    assert_eq!(transport.call_count(), before + 1);

    let before = transport.call_count();
    let result = fetch("new-cookie", "redirect-with-cookie", json!({})).await;
    assert!(result.error.unwrap().message.contains("Refused HTTPS-to-HTTP"));
    assert_eq!(transport.call_count(), before + 1);

    let before = transport.call_count();
    assert_eq!(fetch("anonymous", "redirect", json!({})).await.status_code, Some(200));
    assert_eq!(transport.call_count(), before + 2);
}

#[tokio::test]
async fn media_proxy_resolves_redirected_hls_and_revokes_child_leases() {
    let transport = MockTransport::new(|request| match request.url.path() {
        "/entry/master.m3u8" => Ok(SingleHopResponse {
            status: 302,
            headers: vec![("location".into(), "https://cdn.example.com/live/playlist".into())],
            body: Vec::new(),
        }),
        "/live/playlist" => text_resp(200, "application/x-mpegURL", b"#EXTM3U\nsegment.ts\n"),
        "/live/segment.ts" => Ok(SingleHopResponse {
            status: 206,
            headers: vec![
                ("content-type".into(), "video/mp2t".into()),
                ("content-range".into(), "bytes 0-2/10".into()),
            ],
            body: b"seg".to_vec(),
        }),
        _ => text_resp(404, "text/plain", b"wrong upstream path"),
    });
    let net = Arc::new(RexNetService::with_transport(transport.clone()));
    let proxy = PluginMediaProxy::new(net);
    let (_, playlist_url) = proxy
        .mint_lease(
            "https://origin.example.com/entry/master.m3u8",
            &BTreeMap::from([("X-Auth-Token".into(), "fixture".into())]),
            42,
        )
        .await
        .unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let playlist = client.get(&playlist_url).send().await.unwrap();
    assert_eq!(playlist.status(), http::StatusCode::OK);
    let playlist = playlist.text().await.unwrap();
    let child_url = playlist.lines().nth(1).unwrap();
    assert_eq!(Url::parse(child_url).unwrap().host_str(), Some("127.0.0.1"));
    let segment = client
        .get(child_url)
        .header("Range", "bytes=0-2")
        .send()
        .await
        .unwrap();
    assert_eq!(segment.status(), http::StatusCode::PARTIAL_CONTENT);
    assert_eq!(segment.headers()["content-range"], "bytes 0-2/10");
    assert_eq!(segment.bytes().await.unwrap().as_ref(), b"seg");

    let requests = transport.recorded.lock().unwrap().clone();
    assert_eq!(requests.len(), 3);
    let has_auth = |request: &SingleHopRequest| {
        request.headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("x-auth-token"))
    };
    assert!(has_auth(&requests[0]));
    assert!(!has_auth(&requests[1]));
    assert!(!has_auth(&requests[2]));
    assert_eq!(requests[2].url.as_str(), "https://cdn.example.com/live/segment.ts");
    assert!(requests[2].headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("range") && value == "bytes=0-2"
    }));

    proxy.revoke_generation(42);
    for url in [playlist_url.as_str(), child_url] {
        let response = client.get(url).send().await.unwrap();
        assert_eq!(response.status(), http::StatusCode::NOT_FOUND);
    }
    assert_eq!(transport.call_count(), 3);
    proxy.shutdown();
}

/// Helper to create a valid ZIP archive in memory (stored or deflate entries).
fn build_test_zip(entries: &[(&str, &[u8], bool, Option<u16>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central_dir = Vec::new();

    for &(name, data, use_deflate, unix_mode) in entries {
        let local_offset = out.len() as u32;
        let crc = crc32fast::hash(data);
        let (method, payload): (u16, Vec<u8>) = if use_deflate {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            enc.write_all(data).unwrap();
            (8, enc.finish().unwrap())
        } else {
            (0, data.to_vec())
        };
        let name_bytes = name.as_bytes();

        // Local File Header
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version
        out.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&payload);

        // Central Directory Header
        let version_made_by: u16 = if unix_mode.is_some() { (3 << 8) | 20 } else { 20 };
        let ext_attrs: u32 = unix_mode.map(|m| (m as u32) << 16).unwrap_or(0);
        central_dir.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central_dir.extend_from_slice(&version_made_by.to_le_bytes());
        central_dir.extend_from_slice(&20u16.to_le_bytes());
        central_dir.extend_from_slice(&0x0800u16.to_le_bytes());
        central_dir.extend_from_slice(&method.to_le_bytes());
        central_dir.extend_from_slice(&0u16.to_le_bytes());
        central_dir.extend_from_slice(&0u16.to_le_bytes());
        central_dir.extend_from_slice(&crc.to_le_bytes());
        central_dir.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        central_dir.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central_dir.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central_dir.extend_from_slice(&0u16.to_le_bytes());
        central_dir.extend_from_slice(&0u16.to_le_bytes());
        central_dir.extend_from_slice(&0u16.to_le_bytes());
        central_dir.extend_from_slice(&0u16.to_le_bytes());
        central_dir.extend_from_slice(&ext_attrs.to_le_bytes());
        central_dir.extend_from_slice(&local_offset.to_le_bytes());
        central_dir.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central_dir.len() as u32;
    out.extend_from_slice(&central_dir);

    // End of Central Directory
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

// ============================================================================
// 1. Official Module Contract Fixtures (TMDB 12, Bangumi 5, Danmu 3, nlsearch 2)
// ============================================================================

const FIXTURE_TMDB_JS: &str = r#"
WidgetMetadata = {
  id: "rex.tmdb",
  title: "TMDB",
  version: "1.2.4",
  requiredVersion: "0.0.1",
  author: "Rex",
  site: "https://rexnow.tv",
  iconurl: "https://rexnow.tv/icon.png",
  i18n: {
    "en": { "热门电影": "Trending Movies" },
    "zh": { "热门电影": "中文热门电影" },
    "zh-Hant": { "热门电影": "熱門電影" }
  },
  modules: [
    { id: "nowPlaying", title: "Now Playing", functionName: "nowPlaying", params: [{ name: "type", title: "Type", type: "enumeration", value: "movie" }, { name: "page", title: "Page", type: "page", startPage: 1 }, { name: "language", title: "Lang", type: "language" }] },
    { id: "trending", title: "Trending", functionName: "trending", params: [{ name: "time_window", title: "Window", type: "enumeration", value: "day" }, { name: "language", title: "Lang", type: "language" }] },
    { id: "popular", title: "Popular", functionName: "popular", params: [{ name: "type", title: "Type", type: "enumeration", value: "movie" }, { name: "page", title: "Page", type: "page" }] },
    { id: "topRated", title: "Top Rated", functionName: "topRated", params: [{ name: "type", title: "Type", type: "enumeration", value: "tv" }, { name: "page", title: "Page", type: "page" }] },
    { id: "categories", title: "Categories", functionName: "categories", params: [{ name: "type", title: "Type", type: "enumeration", value: "movie" }, { name: "with_genres", title: "Genres", type: "enumeration", belongTo: { paramName: "type", value: ["movie", "tv"] } }] },
    { id: "networks", title: "Networks", functionName: "networks", params: [{ name: "with_networks", title: "Network", type: "enumeration", value: "213" }, { name: "type", title: "Type", type: "enumeration", value: "tv" }] },
    { id: "companies", title: "Companies", functionName: "companies", params: [{ name: "with_companies", title: "Company", type: "enumeration", value: "420" }] },
    { id: "list", title: "TMDB List", functionName: "list", params: [{ name: "url", title: "URL", type: "input" }] },
    { id: "regionalSeries", title: "Regional Series", functionName: "regionalSeries", params: [{ name: "region", title: "Region", type: "enumeration", value: "us" }] },
    { id: "regionalVariety", title: "Regional Variety", functionName: "regionalVariety", params: [{ name: "region", title: "Region", type: "enumeration", value: "cn" }] },
    { id: "trendingMovies", title: "Trending Movies", functionName: "trendingMovies", params: [] },
    { id: "latestMovies", title: "Latest Movies", functionName: "latestMovies", params: [] }
  ]
};

function mapTmdb(results, forcedMediaType) {
  return (results || []).filter(function (it) {
    var mt = forcedMediaType || it.media_type;
    return mt === "movie" || mt === "tv";
  }).map(function (it) {
    var mt = forcedMediaType || it.media_type;
    return {
      id: it.id,
      type: "tmdb",
      mediaType: mt,
      title: it.title || it.name,
      description: it.overview || "",
      releaseDate: it.release_date || it.first_air_date || null,
      posterPath: it.poster_path || null,
      backdropPath: it.backdrop_path || null,
      rating: it.vote_average || 0,
      genreTitle: Widget.i18n("热门电影")
    };
  });
}

async function nowPlaying(params) {
  var isMovie = params.type === "movie";
  var res = await Widget.tmdb.get(isMovie ? "movie/now_playing" : "tv/on_the_air", { params: params });
  return mapTmdb(res.results, isMovie ? "movie" : "tv");
}

async function trending(params) {
  var win = params.time_window || "day";
  delete params.time_window;
  var res = await Widget.tmdb.get("trending/all/" + win, { params: params });
  return mapTmdb(res.results, null);
}

async function popular(params) {
  var mt = params.type === "tv" ? "tv" : "movie";
  delete params.type;
  var res = await Widget.tmdb.get(mt + "/popular", { params: params });
  return mapTmdb(res.results, mt);
}

async function topRated(params) {
  var mt = params.type === "tv" ? "tv" : "movie";
  delete params.type;
  var res = await Widget.tmdb.get(mt + "/top_rated", { params: params });
  return mapTmdb(res.results, mt);
}

async function categories(params) {
  var mt = params.type === "tv" ? "tv" : "movie";
  delete params.type;
  var res = await Widget.tmdb.get("discover/" + mt, { params: params });
  return mapTmdb(res.results, mt);
}

async function networks(params) {
  var mt = params.type === "movie" ? "movie" : "tv";
  delete params.type;
  if (mt === "movie") {
    params.with_watch_providers = params.with_networks;
    params.watch_region = "US";
    delete params.with_networks;
  }
  var res = await Widget.tmdb.get("discover/" + mt, { params: params });
  return mapTmdb(res.results, mt);
}

async function companies(params) {
  var res = await Widget.tmdb.get("discover/movie", { params: params });
  return mapTmdb(res.results, "movie");
}

async function list(params) {
  var url = params.url;
  var sep = url.indexOf("?") >= 0 ? "&" : "?";
  var resp = await Widget.http.get(url + sep + "view=grid", {
    headers: {
      "Referer": "https://www.themoviedb.org/",
      "User-Agent": "RexWidgets/1.0.0"
    }
  });
  var $ = Widget.html.load(resp.data);
  var seen = {};
  var out = [];
  $("[data-id][data-media-type]").each(function (_, el) {
    var id = $(el).attr("data-id");
    var mt = $(el).attr("data-media-type");
    var key = mt + "." + id;
    if (id && (mt === "movie" || mt === "tv") && !seen[key]) {
      seen[key] = true;
      out.push({ id: key, type: "tmdb" });
    }
  });
  $("a[href]").each(function (_, el) {
    var href = $(el).attr("href") || "";
    var m = href.match(/^\/(movie|tv)\/(\d+)/);
    if (m) {
      var key = m[1] + "." + m[2];
      if (!seen[key]) {
        seen[key] = true;
        out.push({ id: key, type: "tmdb" });
      }
    }
  });
  return out;
}

async function regionalSeries(params) {
  var resp = await Widget.http.get("https://cdn.rexnow.tv/scripts/datas/rex/regional-tv/latest.json");
  return (resp.data.items || []).map(function (it) {
    return { id: it.id, type: "tmdb", mediaType: "tv", title: it.title };
  });
}

async function regionalVariety(params) {
  var resp = await Widget.http.get("https://cdn.rexnow.tv/scripts/datas/rex/regional-tv/latest_variety.json");
  return (resp.data.items || []).map(function (it) {
    return { id: it.id, type: "tmdb", mediaType: "tv", title: it.title };
  });
}

async function trendingMovies(params) {
  var resp = await Widget.http.get("https://cdn.rexnow.tv/scripts/datas/rex/douban/latest_trending.json");
  return (resp.data || []).map(function (entry) {
    var t = entry.tmdb_info || entry;
    return { id: t.id, type: "tmdb", mediaType: "movie", title: t.title };
  });
}

async function latestMovies(params) {
  var resp = await Widget.http.get("https://cdn.rexnow.tv/scripts/datas/rex/douban/latest_latest.json");
  return (resp.data || []).map(function (entry) {
    var t = entry.tmdb_info || entry;
    return { id: t.id, type: "tmdb", mediaType: "movie", title: t.title };
  });
}
"#;

const FIXTURE_BANGUMI_JS: &str = r#"
WidgetMetadata = {
  id: "rex.bangumi",
  title: "Bangumi",
  version: "1.0.1",
  requiredVersion: "0.0.1",
  author: "Rex",
  site: "https://rexnow.tv",
  iconurl: "https://rexnow.tv/icon.png",
  modules: [
    { id: "dailySchedule", title: "Daily Schedule", functionName: "dailySchedule", params: [{ name: "day", title: "Day", type: "enumeration", value: "星期一" }] },
    { id: "trending", title: "Trending", functionName: "trending" },
    { id: "ranking", title: "Ranking", functionName: "ranking" },
    { id: "seasonal", title: "Seasonal", functionName: "seasonal" },
    { id: "category", title: "Category", functionName: "category", params: [{ name: "cat", title: "Category", type: "enumeration", value: "tv" }] }
  ]
};

function mapBangumi(items, includeRank) {
  return (items || []).filter(function (it) {
    return it && it.bangumi_name && it.bangumi_url && it.tmdb_info && it.tmdb_info.id;
  }).map(function (it) {
    var out = {
      id: it.tmdb_info.id,
      type: "tmdb",
      mediaType: it.tmdb_info.media_type || "tv",
      title: it.tmdb_info.title || it.bangumi_name,
      bangumiUrl: it.bangumi_url,
      hasTmdb: true
    };
    if (includeRank) {
      out.bangumiRating = it.rating;
      out.bangumiRank = it.rank;
    }
    return out;
  });
}

async function dailySchedule(params) {
  var day = params.day || "星期一";
  var maxItems = parseInt(params.maxItems || "50", 10);
  try {
    var resp = await Widget.http.get("https://cdn.rexnow.tv/scripts/datas/rex/anime/latest.json");
    return mapBangumi(resp.data[day] || [], false).slice(0, maxItems);
  } catch (e) {
    // Reproduces original bangumi.js quirk (`const dateStr` scoped inside try, referenced in catch)
    try {
      const dateStr = "20261204";
      var fb = await Widget.http.get("https://cdn.rexnow.tv/scripts/datas/rex/anime/bangumi_enriched_" + dateStr + ".json");
      return mapBangumi(fb.data[day] || [], false).slice(0, maxItems);
    } catch (err) {
      console.error("Archive failed for", dateStr);
      return [];
    }
  }
}

async function trending() {
  var r = await Widget.http.get("https://cdn.rexnow.tv/scripts/datas/rex/anime/latest_bangumi_trending.json");
  return mapBangumi(r.data, true);
}

async function ranking() {
  var r = await Widget.http.get("https://cdn.rexnow.tv/scripts/datas/rex/anime/latest_bangumi_rank.json");
  return mapBangumi(r.data, true);
}

async function seasonal() {
  var r = await Widget.http.get("https://cdn.rexnow.tv/scripts/datas/rex/anime/latest_bangumi_seasonal.json");
  return mapBangumi(r.data, true);
}

async function category(params) {
  var cat = params.cat || "tv";
  var r = await Widget.http.get("https://cdn.rexnow.tv/scripts/datas/rex/anime/latest_bangumi_cat_" + cat + ".json");
  return mapBangumi(r.data, true);
}
"#;

const FIXTURE_DANMU_JS: &str = r#"
WidgetMetadata = {
  id: "rex.danmu",
  title: "Danmu",
  version: "1.0.2",
  requiredVersion: "0.0.2",
  author: "Rex",
  site: "https://rexnow.tv",
  iconurl: "https://rexnow.tv/icon.png",
  globalParams: [
    { name: "server", title: "Danmu Servers", type: "input", value: "https://api.dandanplay.net" }
  ],
  modules: [
    { id: "searchDanmu", title: "Search Danmu", type: "danmu", functionName: "searchDanmu" },
    { id: "getDetail", title: "Get Detail", type: "danmu", functionName: "getDetailById" },
    { id: "getComments", title: "Get Comments", type: "danmu", functionName: "getCommentsById" }
  ]
};

var SEP = "__REX_DANMU_SERVER__";

function parseServers(raw) {
  var text = (raw || "https://api.dandanplay.net").trim();
  return text.split(/\r?\n/).map(function (line) {
    var trimmed = line.trim();
    if (!trimmed) return null;
    var parts = trimmed.split(/[,，]/);
    var title, server;
    if (parts.length >= 2) {
      title = parts[0].trim();
      server = parts[1].trim().replace(/\/+$/, "");
    } else {
      server = trimmed.replace(/\/+$/, "");
      try {
        title = new URL(server).host;
      } catch (_) {
        title = server;
      }
    }
    return { title: title, server: server };
  }).filter(Boolean);
}

function bindId(src, rawId) {
  return encodeURIComponent(JSON.stringify({ title: src.title, server: src.server })) + SEP + String(rawId);
}

function unbindId(bound) {
  var idx = String(bound).indexOf(SEP);
  if (idx < 0) return { meta: null, rawId: String(bound) };
  var prefix = decodeURIComponent(String(bound).slice(0, idx));
  var rawId = String(bound).slice(idx + SEP.length);
  try {
    return { meta: JSON.parse(prefix), rawId: rawId };
  } catch (_) {
    return { meta: { server: prefix, title: prefix }, rawId: rawId };
  }
}

async function searchDanmu(params) {
  var servers = parseServers(params.server);
  var out = [];
  for (var i = 0; i < servers.length; i++) {
    var s = servers[i];
    var resp = await Widget.http.get(s.server + "/api/v2/search/anime", {
      params: { keyword: params.title || "" },
      headers: { "Content-Type": "application/json", "User-Agent": "RexWidgets/1.0.0" }
    });
    var list = (resp.data && resp.data.animes) || [];
    for (var j = 0; j < list.length; j++) {
      var a = list[j];
      var baseId = a.bangumiId || a.animeId;
      out.push({
        animeId: bindId(s, baseId),
        animeTitle: "[" + s.title + "] " + a.animeTitle,
        type: a.type || "tvseries"
      });
    }
  }
  return { animes: out };
}

async function getDetailById(params) {
  var parsed = unbindId(params.animeId);
  var server = parsed.meta ? parsed.meta.server : parseServers(params.server)[0].server;
  var resp = await Widget.http.get(server + "/api/v2/bangumi/" + parsed.rawId);
  var eps = (resp.data && resp.data.bangumi && resp.data.bangumi.episodes) || [];
  return eps.map(function (ep) {
    return {
      episodeId: parsed.meta ? bindId(parsed.meta, ep.episodeId) : String(ep.episodeId),
      episodeTitle: ep.episodeTitle,
      episodeNumber: ep.episodeNumber
    };
  });
}

async function getCommentsById(params) {
  if (!params.commentId) return null;
  var parsed = unbindId(params.commentId);
  var server = parsed.meta ? parsed.meta.server : parseServers(params.server)[0].server;
  var resp = await Widget.http.request({
    url: server + "/api/v2/comment/" + parsed.rawId + "?async=1&withRelated=true&chConvert=1",
    method: "GET"
  });
  if ((!resp.statusCode || (resp.statusCode >= 200 && resp.statusCode < 300)) && resp.data && Array.isArray(resp.data.comments)) {
    return resp.data;
  }
  throw new Error("Danmu comments unavailable");
}
"#;

const FIXTURE_NLSEARCH_JS: &str = r#"
WidgetMetadata = {
  id: "rex.nlsearch",
  title: "AI Search",
  version: "1.0.1",
  requiredVersion: "0.0.1",
  author: "Rex",
  site: "https://rexnow.tv",
  iconurl: "https://rexnow.tv/icon.png",
  modules: [
    {
      id: "aiDiscover",
      title: "AI Discover",
      functionName: "nlSearch",
      cacheDuration: 3600,
      params: [
        { name: "keyword", title: "Keyword", type: "input", value: "随便推荐一点" },
        { name: "language", title: "Language", type: "language", value: "zh-CN" },
        { name: "userId", title: "User ID", type: "userId" }
      ]
    }
  ],
  search: {
    title: "AI Search",
    functionName: "nlSearch",
    params: [
      { name: "language", title: "Language", type: "language", value: "zh-CN" },
      { name: "userId", title: "User ID", type: "userId" }
    ]
  }
};

async function nlSearch(params) {
  params = params || {};
  var q = (params.keyword || params.query || "").trim();
  if (!q) {
    throw new Error("请输入搜索描述");
  }
  try {
    var resp = await Widget.http.post("https://api.rexnow.tv/api/discovery/ai-search/search", {
      query: q,
      userId: params.userId,
      language: params.language || "zh-CN"
    });
    if (!resp.data || !resp.data.success) {
      throw new Error("upstream failed");
    }
    return resp.data.data || [];
  } catch (e) {
    throw new Error("AI 搜索服务暂时不可用，请稍后再试");
  }
}
"#;

#[tokio::test]
async fn official_tmdb_all_12_entries_and_cheerio_list_dedupe() {
    let dir = TempDir::new("official-tmdb");
    let transport = MockTransport::new(|req| {
        let url_str = req.url.as_str();
        if url_str.contains("api.themoviedb.org/3/trending/all/week") {
            // Confirm `time_window` was deleted from query params and `api_key` injected by Rust
            assert!(!url_str.contains("time_window="));
            assert!(url_str.contains("api_key=test_v3_key_123456"));
            return json_resp(
                200,
                json!({
                    "results": [
                        { "id": 603, "media_type": "movie", "title": "The Matrix", "vote_average": 8.7 },
                        { "id": 999, "media_type": "person", "name": "Keanu Reeves" },
                        { "id": 1399, "media_type": "tv", "name": "Game of Thrones", "vote_average": 8.4 }
                    ]
                }),
            );
        }
        if url_str.contains("api.themoviedb.org/3/discover/movie") && url_str.contains("with_watch_providers=213") {
            assert!(url_str.contains("watch_region=US"));
            assert!(!url_str.contains("with_networks="));
            return json_resp(200, json!({ "results": [{ "id": 42, "title": "Netflix Film" }] }));
        }
        if url_str.contains("api.themoviedb.org/3/") {
            return json_resp(200, json!({ "results": [{ "id": 100, "title": "Item 100", "name": "Show 100" }] }));
        }
        if url_str.contains("www.themoviedb.org/list/1234") {
            assert!(url_str.contains("view=grid"));
            let has_ref = req
                .headers
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case("referer") && v == "https://www.themoviedb.org/");
            assert!(has_ref, "TMDB list must send Referer header");
            let html = r#"
                <html><body>
                  <div class="card" data-id="603" data-media-type="movie"><a href="/movie/603">The Matrix</a></div>
                  <div class="card" data-id="603" data-media-type="movie"><a href="/movie/603">Duplicate</a></div>
                  <div class="card"><a href="/tv/1399-game-of-thrones">GoT</a></div>
                </body></html>
            "#;
            return text_resp(200, "text/html; charset=utf-8", html.as_bytes());
        }
        if url_str.contains("cdn.rexnow.tv/scripts/datas/rex/regional-tv/") {
            return json_resp(200, json!({ "schemaVersion": 1, "items": [{ "id": 501, "title": "Regional Show" }] }));
        }
        if url_str.contains("cdn.rexnow.tv/scripts/datas/rex/douban/") {
            return json_resp(200, json!([{ "douban_info": { "id": "d1" }, "tmdb_info": { "id": 777, "title": "Douban Film" } }]));
        }
        json_resp(404, json!({ "error": "not found" }))
    });

    let (db, _secrets, hub) = make_test_hub(&dir, transport, VmBudgets::default());
    hub.set_tmdb_config(SetTmdbConfigRequest {
        api_key_action: "set".to_string(),
        api_key: Some("test_v3_key_123456".to_string()),
        proxy_base_url: None,
        expected_rev: None,
    })
    .await
    .unwrap();

    let installed = hub
        .import_local_source_text("rex-tmdb.js", FIXTURE_TMDB_JS)
        .await
        .unwrap();
    assert_eq!(installed.widget_id, "rex.tmdb");
    assert_eq!(installed.metadata.modules.len(), 12);

    // 1. trending: filters out `person`, translates i18n with zh-Hant
    let mut p = HashMap::new();
    p.insert("time_window".to_string(), "week".to_string());
    let items = hub
        .invoke_list(
            &installed.install_id,
            "trending",
            p,
            Some("zh-Hant".to_string()),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].id, "603");
    assert_eq!(items[0].item_type, "tmdb");
    assert_eq!(items[0].media_type.as_deref(), Some("movie"));
    assert_eq!(items[0].genre_title.as_deref(), Some("熱門電影"));
    assert_eq!(items[1].id, "1399");
    assert_eq!(items[1].media_type.as_deref(), Some("tv"));

    // 2. list with real bundled Cheerio IIFE deduping [data-id][data-media-type] + a[href]
    let mut lp = HashMap::new();
    lp.insert("url".to_string(), "https://www.themoviedb.org/list/1234".to_string());
    let list_items = hub
        .invoke_list(&installed.install_id, "list", lp, None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(list_items.len(), 2);
    assert_eq!(list_items[0].id, "movie.603");
    assert_eq!(list_items[1].id, "tv.1399");

    // 3. networks movie watch_provider transform
    let mut np = HashMap::new();
    np.insert("type".to_string(), "movie".to_string());
    np.insert("with_networks".to_string(), "213".to_string());
    let net_items = hub
        .invoke_list(&installed.install_id, "networks", np, None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(net_items[0].id, "42");

    // 4. All remaining 9 TMDB entries execute cleanly
    for entry_id in [
        "nowPlaying",
        "popular",
        "topRated",
        "categories",
        "companies",
        "regionalSeries",
        "regionalVariety",
        "trendingMovies",
        "latestMovies",
    ] {
        let res = hub
            .invoke_list(
                &installed.install_id,
                entry_id,
                HashMap::new(),
                None,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(!res.is_empty(), "TMDB entry '{entry_id}' must return items");
    }

    hub.shutdown().await;
    db.close().await;
}

#[tokio::test]
async fn official_bangumi_all_5_entries_and_reference_error_regression() {
    let dir = TempDir::new("official-bangumi");
    let fail_archive = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let fail_flag = fail_archive.clone();
    let transport = MockTransport::new(move |req| {
        let u = req.url.as_str();
        if u.ends_with("/latest.json") {
            if fail_flag.load(Ordering::SeqCst) {
                return json_resp(503, json!({ "error": "down" }));
            }
            return json_resp(
                200,
                json!({
                    "星期一": [
                        { "bangumi_name": "Frieren", "bangumi_url": "https://bgm.tv/subject/1", "tmdb_info": { "id": 209867, "title": "葬送的芙莉莲" } },
                        { "bangumi_name": "No TMDB", "bangumi_url": "https://bgm.tv/subject/2", "tmdb_info": {} }
                    ]
                }),
            );
        }
        if u.contains("bangumi_enriched_") {
            return json_resp(500, json!({ "error": "archive failed" }));
        }
        json_resp(
            200,
            json!([{
                "bangumi_name": "Steins;Gate",
                "bangumi_url": "https://bgm.tv/subject/10380",
                "rating": 9.1,
                "rank": 1,
                "tmdb_info": { "id": 42509, "title": "命运石之门" }
            }]),
        )
    });

    let (db, _secrets, hub) = make_test_hub(&dir, transport, VmBudgets::default());
    let installed = hub
        .import_local_source_text("bangumi.js", FIXTURE_BANGUMI_JS)
        .await
        .unwrap();

    // Daily schedule filters out entries lacking tmdb_info.id
    let daily = hub
        .invoke_list(
            &installed.install_id,
            "dailySchedule",
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(daily.len(), 1);
    assert_eq!(daily[0].id, "209867");
    assert_eq!(daily[0].media_type.as_deref(), Some("tv"));
    assert_eq!(
        daily[0].extra.get("bangumiUrl").and_then(|v| v.as_str()),
        Some("https://bgm.tv/subject/1")
    );

    // Other 4 entries work & retain bangumiRank/bangumiRating
    for entry in ["trending", "ranking", "seasonal", "category"] {
        let items = hub
            .invoke_list(
                &installed.install_id,
                entry,
                HashMap::new(),
                None,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].extra.get("bangumiRank").and_then(|v| v.as_i64()), Some(1));
    }

    // Reproduce bangumi.js `const dateStr` catch-block ReferenceError regression
    fail_archive.store(true, Ordering::SeqCst);
    let err = hub
        .invoke_list(
            &installed.install_id,
            "dailySchedule",
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(err.code, "rexscript.invoke.scriptException");
    assert!(
        err.message.contains("ReferenceError") || err.message.contains("dateStr"),
        "Expected ReferenceError on dateStr, got: {}",
        err.message
    );

    hub.shutdown().await;
    db.close().await;
}

#[tokio::test]
async fn official_danmu_multi_server_composite_id_roundtrip_and_no_empty_cache() {
    let dir = TempDir::new("official-danmu");
    let comment_hits_server_a = Arc::new(AtomicUsize::new(0));
    let comment_hits_server_b = Arc::new(AtomicUsize::new(0));
    let a_hits = comment_hits_server_a.clone();
    let b_hits = comment_hits_server_b.clone();

    let transport = MockTransport::new(move |req| {
        let u = req.url.as_str();
        if u.starts_with("https://danmu-a.example/api/v2/search/anime") {
            return json_resp(200, json!({ "animes": [{ "animeId": 1001, "animeTitle": "Attack on Titan" }] }));
        }
        if u.starts_with("https://danmu-b.example/api/v2/search/anime") {
            return json_resp(200, json!({ "animes": [{ "animeId": 1001, "animeTitle": "Attack on Titan" }] }));
        }
        if u.starts_with("https://danmu-b.example/api/v2/bangumi/1001") {
            return json_resp(
                200,
                json!({ "bangumi": { "episodes": [
                    { "episodeId": 9001, "episodeTitle": "EP1", "episodeNumber": "1" },
                    { "episodeId": 9002, "episodeTitle": "EP2-Empty", "episodeNumber": "2" }
                ] } }),
            );
        }
        if u.starts_with("https://danmu-a.example/api/v2/comment/") {
            a_hits.fetch_add(1, Ordering::SeqCst);
            return json_resp(200, json!({ "comments": [{ "p": "1,1,16777215", "m": "wrong-server" }] }));
        }
        if u.starts_with("https://danmu-b.example/api/v2/comment/9001") {
            b_hits.fetch_add(1, Ordering::SeqCst);
            return json_resp(200, json!({ "comments": [{ "p": "12.5,1,16777215", "m": "bound-to-B" }] }));
        }
        if u.starts_with("https://danmu-b.example/api/v2/comment/9002") {
            b_hits.fetch_add(1, Ordering::SeqCst);
            return json_resp(200, json!({ "comments": [] }));
        }
        json_resp(404, json!({}))
    });

    let (db, _secrets, hub) = make_test_hub(&dir, transport, VmBudgets::default());
    let installed = hub
        .import_local_source_text("danmu.js", FIXTURE_DANMU_JS)
        .await
        .unwrap();

    // Configure two servers returning identical numeric ID 1001; one unnamed (tests missing global `URL` fallback!)
    hub.set_module_params(
        &installed.install_id,
        vec![ModuleParamWriteItem {
            name: "server".to_string(),
            action: "set".to_string(),
            value: Some("ServerA,https://danmu-a.example\nhttps://danmu-b.example".to_string()),
        }],
        Some(installed.rev),
    )
    .await
    .unwrap();

    // Stage 1: searchDanmu
    let mut sp = HashMap::new();
    sp.insert("title".to_string(), "Attack on Titan".to_string());
    let search = hub
        .invoke_danmu_search(&installed.install_id, sp, None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(search.animes.len(), 2);
    assert!(search.animes[0].anime_id.contains("__REX_DANMU_SERVER__"));
    assert!(search.animes[1].anime_id.contains("__REX_DANMU_SERVER__"));
    // Second server had no explicit name and no global `URL`, so title falls back to full server URL
    assert!(search.animes[1].anime_title.contains("https://danmu-b.example"));

    // Stage 2: getDetail using Server B's bound animeId
    let episodes = hub
        .invoke_danmu_detail(
            &installed.install_id,
            &search.animes[1].anime_id,
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(episodes.len(), 2);
    assert!(episodes[0].episode_id.contains("__REX_DANMU_SERVER__"));

    // Stage 3: getComments hits ONLY Server B, NEVER Server A
    let comments = hub
        .invoke_danmu_comments(
            &installed.install_id,
            Some(&episodes[0].episode_id),
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("comments must be present");
    assert_eq!(comments.comments.len(), 1);
    assert_eq!(comments.comments[0].m, "bound-to-B");
    assert_eq!(comment_hits_server_a.load(Ordering::SeqCst), 0);
    assert_eq!(comment_hits_server_b.load(Ordering::SeqCst), 1);

    // Stage 3 without commentId returns None (`null`)
    let none_res = hub
        .invoke_danmu_comments(
            &installed.install_id,
            None,
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(none_res.is_none());

    // Stage 3 with `comments: []` is valid AND must NOT be persisted to disk cache (2 calls -> 2 server hits)
    let empty1 = hub
        .invoke_danmu_comments(
            &installed.install_id,
            Some(&episodes[1].episode_id),
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
    assert!(empty1.comments.is_empty());
    let empty2 = hub
        .invoke_danmu_comments(
            &installed.install_id,
            Some(&episodes[1].episode_id),
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
    assert!(empty2.comments.is_empty());
    assert_eq!(comment_hits_server_b.load(Ordering::SeqCst), 3);

    hub.shutdown().await;
    db.close().await;
}

#[tokio::test]
async fn official_nlsearch_discover_cache_and_search_validation() {
    let dir = TempDir::new("official-nlsearch");
    let transport = MockTransport::new(|req| {
        assert_eq!(req.method, http::Method::POST);
        let body: serde_json::Value = serde_json::from_slice(req.body.as_deref().unwrap()).unwrap();
        let query = body["query"].as_str().unwrap();
        assert!(body["userId"].as_str().unwrap().starts_with("rex-win-"));
        if query == "trigger-error" {
            return json_resp(500, json!({ "success": false }));
        }
        json_resp(
            200,
            json!({
                "success": true,
                "data": [{ "id": 603, "type": "tmdb", "mediaType": "movie", "title": format!("Result for {query}") }]
            }),
        )
    });

    let (db, _secrets, hub) = make_test_hub(&dir, transport.clone(), VmBudgets::default());
    let installed = hub
        .import_local_source_text("nlsearch.js", FIXTURE_NLSEARCH_JS)
        .await
        .unwrap();

    // 1. aiDiscover uses default keyword & caches for 3600s (2nd call hits cache.db -> still 1 HTTP call!)
    let d1 = hub
        .invoke_list(
            &installed.install_id,
            "aiDiscover",
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(d1[0].title.as_deref(), Some("Result for 随便推荐一点"));
    let d2 = hub
        .invoke_list(
            &installed.install_id,
            "aiDiscover",
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(d2[0].title, d1[0].title);
    assert_eq!(transport.call_count(), 1);

    // 2. Top-level search trims keyword
    let s1 = hub
        .invoke_search(
            &installed.install_id,
            "  sci-fi noir  ",
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(s1[0].title.as_deref(), Some("Result for sci-fi noir"));

    // 3. Empty keyword throws "请输入搜索描述"
    let empty_err = hub
        .invoke_search(
            &installed.install_id,
            "   ",
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(empty_err.code, "rexscript.invoke.scriptException");
    assert!(empty_err.message.contains("请输入搜索描述"));

    // 4. Service failure maps cleanly in JS
    let svc_err = hub
        .invoke_search(
            &installed.install_id,
            "trigger-error",
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert!(svc_err.message.contains("AI 搜索服务暂时不可用"));

    hub.shutdown().await;
    db.close().await;
}

// ============================================================================
// 2. JS Bridge, Sync Storage, SharedCache, Decodable Difference & Fault Isolation
// ============================================================================

#[tokio::test]
async fn js_bridge_decodable_difference_sync_storage_shared_cache_and_isolation() {
    let dir = TempDir::new("bridge-semantics");
    let transport = MockTransport::new(|_req| {
        text_resp(200, "application/json", br#"{"hello":"world","n":7}"#)
    });
    let (db, _secrets, hub) = make_test_hub(&dir, transport, VmBudgets::default());

    let script_a = r#"
WidgetMetadata = {
  id: "test.bridge.a",
  title: "Bridge A",
  version: "1.0.0",
  requiredVersion: "0.0.1",
  modules: [
    { id: "checkBridge", title: "Check", functionName: "checkBridge" }
  ]
};
async function checkBridge() {
  var ping = Widget.callSync("ping");
  var missing = Widget.storage.get("nonexistent");
  var setRet = Widget.storage.set("k1", { nested: 42 });
  var readBack = Widget.storage.get("k1");
  var keys = Widget.storage.keys();
  var scRet = Widget.sharedCache.set("shared_ns", "token", "abc123");
  var scRead = Widget.sharedCache.get("shared_ns", "token");

  // Convenience method `decodable: false` MUST still decode JSON (`options.decodable || true`)
  var conv = await Widget.http.get("https://api.example.com/json", { decodable: false });
  // Generic `request` with `decodable: false` MUST keep raw text string!
  var raw = await Widget.http.request({ url: "https://api.example.com/json", decodable: false });

  var unknownSyncErr = null;
  try { Widget.callSync("doesNotExist"); } catch (e) { unknownSyncErr = String(e); }

  return {
    ping: ping,
    missing: missing,
    setRetUndefined: typeof setRet === "undefined",
    readBack: readBack,
    keys: keys,
    scRetUndefined: typeof scRet === "undefined",
    scRead: scRead,
    convType: typeof conv.data,
    convHello: conv.data && conv.data.hello,
    rawType: typeof raw.data,
    rawText: raw.data,
    unknownSyncErr: unknownSyncErr
  };
}
"#;

    let script_b = r#"
WidgetMetadata = {
  id: "test.bridge.b",
  title: "Bridge B",
  version: "1.0.0",
  requiredVersion: "0.0.1",
  modules: [
    { id: "checkIsolation", title: "Check B", functionName: "checkIsolation" }
  ]
};
function checkIsolation() {
  var val = Widget.sharedCache.get("shared_ns", "token");
  return {
    ownK1: Widget.storage.get("k1"),
    sharedVal: val,
    sharedToken: val
  };
}
"#;

    let mod_a = hub.import_local_source_text("a.js", script_a).await.unwrap();
    let mod_b = hub.import_local_source_text("b.js", script_b).await.unwrap();

    let res_a = hub
        .invoke_test_entry(&mod_a.install_id, "checkBridge", HashMap::new(), CancellationToken::new())
        .await
        .unwrap();
    let p = &res_a.payload;
    assert_eq!(p["ping"], "pong");
    assert!(p["missing"].is_null());
    assert_eq!(p["setRetUndefined"], true);
    assert_eq!(p["readBack"]["nested"], 42);
    assert_eq!(p["keys"], json!(["k1"]));
    assert_eq!(p["scRetUndefined"], true);
    assert_eq!(p["scRead"], "abc123");
    assert_eq!(p["convType"], "object", "Widget.http.get must preserve `options.decodable || true`");
    assert_eq!(p["convHello"], "world");
    assert_eq!(p["rawType"], "string", "Widget.http.request must honor explicit `decodable: false`");
    assert_eq!(p["rawText"], r#"{"hello":"world","n":7}"#);
    assert!(p["unknownSyncErr"].as_str().unwrap().contains("unsupportedMethod"));

    // Module B cannot see Module A's private storage, CAN immediately read sharedCache!
    // Sensitive key names (`sharedToken`) are redacted in `invoke_test_entry` IPC output (High 2).
    let res_b = hub
        .invoke_test_entry(&mod_b.install_id, "checkIsolation", HashMap::new(), CancellationToken::new())
        .await
        .unwrap();
    assert!(res_b.payload["ownK1"].is_null());
    assert_eq!(res_b.payload["sharedVal"], "abc123");
    assert_eq!(res_b.payload["sharedToken"], "<redacted>");

    // Clear caches WITH sharedCache=true clears sharedCache but preserves Module A's private storage!
    hub.clear_caches(true).await.unwrap();
    let res_b2 = hub
        .invoke_test_entry(&mod_b.install_id, "checkIsolation", HashMap::new(), CancellationToken::new())
        .await
        .unwrap();
    assert!(res_b2.payload["sharedVal"].is_null());

    // Confirm Module A's private storage survived cache clear
    let res_a2 = hub
        .invoke_test_entry(&mod_a.install_id, "checkBridge", HashMap::new(), CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(res_a2.payload["readBack"]["nested"], 42);

    hub.shutdown().await;
    db.close().await;
}

#[tokio::test]
async fn vm_fault_isolation_infinite_loop_microtask_loop_oom_dangling_promise() {
    let dir = TempDir::new("vm-faults");
    let transport = MockTransport::new(|_| json_resp(200, json!({})));
    let tight_budgets = VmBudgets {
        memory_limit: 8 * 1024 * 1024,
        stack_limit: 1536 * 1024,
        js_cpu_budget: Duration::from_millis(250),
        wall_clock_budget: Duration::from_millis(500),
        sync_kv_timeout: Duration::from_millis(500),
    };
    let (db, _secrets, hub) = make_test_hub(&dir, transport, tight_budgets);

    let bad_script = r#"
WidgetMetadata = {
  id: "test.faults",
  title: "Faults",
  version: "1.0.0",
  requiredVersion: "0.0.1",
  modules: [
    { id: "inf", title: "Inf", functionName: "infLoop" },
    { id: "micro", title: "Micro", functionName: "microLoop" },
    { id: "oom", title: "OOM", functionName: "boomOom" },
    { id: "hang", title: "Hang", functionName: "hangPromise" }
  ]
};
function infLoop() { while (true) {} }
function microLoop() {
  return new Promise(function () {
    function tick() { Promise.resolve().then(tick); }
    tick();
  });
}
function boomOom() {
  var chunks = [];
  for (var i = 0; i < 32; i++) { chunks.push(new Uint8Array(1024 * 1024)); }
  return chunks.length;
}
function hangPromise() { return new Promise(function () {}); }
"#;
    let good_script = r#"
WidgetMetadata = {
  id: "test.healthy",
  title: "Healthy",
  version: "1.0.0",
  requiredVersion: "0.0.1",
  modules: [{ id: "ok", title: "OK", functionName: "ok" }]
};
function ok() { return [{ id: "1", type: "custom", title: "still alive" }]; }
"#;

    let bad = hub.import_local_source_text("bad.js", bad_script).await.unwrap();
    let good = hub.import_local_source_text("good.js", good_script).await.unwrap();

    let e_inf = hub
        .invoke_test_entry(&bad.install_id, "infLoop", HashMap::new(), CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(e_inf.code, "rexscript.vm.timeout");

    let e_micro = hub
        .invoke_test_entry(&bad.install_id, "microLoop", HashMap::new(), CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(e_micro.code, "rexscript.vm.timeout");

    let e_oom = hub
        .invoke_test_entry(&bad.install_id, "boomOom", HashMap::new(), CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(e_oom.code, "rexscript.vm.memoryLimit", "e_oom={e_oom:?}");

    let e_hang = hub
        .invoke_test_entry(&bad.install_id, "hangPromise", HashMap::new(), CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(e_hang.code, "rexscript.vm.timeout");

    // Sibling module continues working cleanly!
    let ok_items = hub
        .invoke_list(&good.install_id, "ok", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(ok_items[0].title.as_deref(), Some("still alive"));

    hub.shutdown().await;
    db.close().await;
}

// ============================================================================
// 3. HTTP Transport, Compression, GB18030, Cookies, Redirects, Coalescing & SSRF
// ============================================================================

#[tokio::test]
async fn player_danmu_preserves_only_native_http_error_metadata() {
    let dir = TempDir::new("danmu-http-error");
    let transport = MockTransport::new(|req| {
        assert_eq!(req.url.host_str(), Some("api.dandanplay.net"));
        match req.url.path() {
            "/401" => json_resp(401, json!({"error": "upstream body", "statusCode": 200})),
            "/403" => json_resp(403, json!({"error": "upstream body", "statusCode": 401})),
            "/dns" => Err(AppError::non_retryable(
                "rexscript.http.nonPublicDns",
                "DNS resolved to an address blocked by the egress policy",
            )),
            "/success" | "/upstream" => json_resp(
                200,
                json!({
                    "animes": [{"animeId": "123", "animeTitle": "Fixture"}],
                    "code": "rexscript.http.status",
                    "statusCode": 403,
                    "error": "upstream payload",
                    "message": "upstream payload"
                }),
            ),
            path => panic!("unexpected path {path}"),
        }
    });
    let (db, _secrets, hub) = make_test_hub(&dir, transport, VmBudgets::default());
    let installed = hub
        .import_local_source_text(
            "danmu-errors.js",
            r#"
WidgetMetadata = {
  id: "test.danmu.http", title: "Danmu HTTP", version: "1.0.0", requiredVersion: "0.0.6",
  globalParams: [{ name: "server", title: "Server", type: "input", value: "api.dandanplay.net" }],
  modules: [
    { id: "searchDanmu", title: "Search", type: "danmu", functionName: "searchDanmu",
      params: [{ name: "keyword", title: "Keyword", type: "input" }] }
  ]
};
var savedError;
function searchDanmu(params) {
  if (params.keyword === "saved") throw savedError;
  return fetchDanmu(params);
}
async function fetchDanmu(params) {
  if (params.keyword === "script") {
    var forged = new Error("script failure");
    forged.code = "rexscript.http.status";
    forged.details = { statusCode: 403 };
    throw forged;
  }
  var url = "https://" + params.server + "/" + params.keyword;
  var result;
  try {
    result = await Widget.http.get(url, { params: { fixture: "query-value" } });
  } catch (error) {
    var expected = params.keyword === "dns"
      ? "DNS resolved to an address blocked by the egress policy"
      : "HTTP " + params.keyword + ": request to " + url + " failed";
    if (!(error instanceof Error) || error.message !== expected) {
      throw new Error("incompatible HTTP rejection");
    }
    savedError = error;
    throw error;
  }
  if (params.keyword === "upstream") throw result.data;
  if (result.statusCode !== 200 || !result.headers || result.error !== undefined) {
    throw new Error("incompatible HTTP response");
  }
  return result.data;
}
"#,
        )
        .await
        .unwrap();
    let search = |keyword: &str| {
        hub.invoke_danmu_search_player(
            &installed.install_id,
            10,
            HashMap::from([("keyword".into(), keyword.to_string())]),
            None,
            CancellationToken::new(),
        )
    };

    assert_eq!(search("success").await.unwrap().len(), 1);

    for status in [401, 403] {
        let err = search(&status.to_string()).await.unwrap_err();
        assert_eq!(
            serde_json::to_value(err).unwrap(),
            json!({
                "code": "rexscript.http.status",
                "message": format!("HTTP {status}: request to https://api.dandanplay.net/{status} failed"),
                "retryable": false,
                "details": { "statusCode": status }
            })
        );
    }
    let saved = search("saved").await.unwrap_err();
    assert_eq!(saved.code, "rexscript.http.status");
    assert_eq!(saved.details, Some(json!({"statusCode": 403})));

    let dns = search("dns").await.unwrap_err();
    assert_eq!(dns.code, "rexscript.http.nonPublicDns");
    assert_eq!(dns.details, None);

    let script = search("script").await.unwrap_err();
    assert_eq!(script.code, "rexscript.invoke.scriptException");
    assert_eq!(script.details, None);
    assert!(script.message.contains("Error: script failure"));
    assert!(script.message.contains("at fetchDanmu"));

    let upstream = search("upstream").await.unwrap_err();
    assert_eq!(upstream.code, "rexscript.invoke.scriptException");
    assert_eq!(upstream.details, None);
    assert!(upstream.message.contains("upstream payload"));

    hub.shutdown().await;
    db.close().await;
}

#[tokio::test]
async fn http_transport_compression_gb18030_base64_cookies_redirects_and_coalescing() {
    // 1. Timeout clamping
    assert_eq!(clamp_timeout_secs(None), 20.0);
    assert_eq!(clamp_timeout_secs(Some(0.2)), 3.0);
    assert_eq!(clamp_timeout_secs(Some(120.0)), 40.0);
    assert_eq!(clamp_timeout_secs(Some(f64::NAN)), 20.0);
    assert_eq!(clamp_timeout_secs(Some(15.0)), 15.0);

    // 2. SSRF / Egress policy
    assert!(!is_public_ip(IpAddr::V4(Ipv4Addr::LOCALHOST)));
    assert!(!is_public_ip(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1))));
    assert!(!is_public_ip(IpAddr::V4(Ipv4Addr::new(172, 16, 5, 1))));
    assert!(!is_public_ip(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1))));
    assert!(!is_public_ip(IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254))));
    assert!(!is_public_ip(IpAddr::V4(Ipv4Addr::new(100, 64, 0, 1))));
    assert!(!is_public_ip(IpAddr::V6(Ipv6Addr::LOCALHOST)));
    assert!(!is_public_ip(IpAddr::V6("::ffff:127.0.0.1".parse().unwrap())));
    assert!(!is_public_ip(IpAddr::V6("fe80::1".parse().unwrap())));
    assert!(!is_public_ip(IpAddr::V6("fc00::1".parse().unwrap())));
    assert!(is_public_ip(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1))));

    for blocked in [
        "http://127.0.0.1:8080/v1/s/tok/file.mkv",
        "http://localhost/test",
        "http://[::1]/test",
        "http://[::ffff:127.0.0.1]/test",
        "http://169.254.169.254/latest/meta-data",
        "https://user:pass@example.com/secret",
        "file:///C:/Windows/win.ini",
    ] {
        assert_eq!(
            validate_egress_url(blocked, false).unwrap_err().code,
            "rexscript.http.blockedTarget",
            "Must block {blocked}"
        );
    }

    // Host auth headers stripped from plugin requests
    let mut raw_h = BTreeMap::new();
    raw_h.insert("X-Emby-Token".to_string(), "leaked".to_string());
    raw_h.insert("X-Emby-Authorization".to_string(), "leaked".to_string());
    raw_h.insert("Referer".to_string(), "https://example.com".to_string());
    let filtered = filter_plugin_headers(&raw_h);
    assert!(!filtered.contains_key("X-Emby-Token"));
    assert!(!filtered.contains_key("X-Emby-Authorization"));
    assert_eq!(filtered.get("Referer").map(String::as_str), Some("https://example.com"));

    // TMDB relative path checks
    let tmdb_base = Url::parse("https://api.themoviedb.org/3").unwrap();
    assert!(build_tmdb_target_url(&tmdb_base, "discover/movie").is_ok());
    assert!(build_tmdb_target_url(&tmdb_base, "https://evil.example/x").is_err());
    assert!(build_tmdb_target_url(&tmdb_base, "//evil.example/x").is_err());
    assert!(build_tmdb_target_url(&tmdb_base, "../4/list").is_err());

    // 3. Compression, GB18030, base64, cookies, redirects, and GET coalescing
    let transport = MockTransport::with_delay(Duration::from_millis(40), |req| {
        let p = req.url.path();
        match p {
            "/gbk" => {
                let (gb_bytes, _, _) = encoding_rs::GB18030.encode("中文GB18030内容");
                text_resp(200, "text/plain; charset=gb18030", &gb_bytes)
            }
            "/zlib-raw" => {
                let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
                enc.write_all(br#"{"kind":"raw"}"#).unwrap();
                text_resp(200, "application/octet-stream", &enc.finish().unwrap())
            }
            "/zlib-rfc1950" => {
                let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
                enc.write_all(br#"{"kind":"zlib"}"#).unwrap();
                text_resp(200, "application/octet-stream", &enc.finish().unwrap())
            }
            "/zlib-gzip" => {
                let mut enc = GzEncoder::new(Vec::new(), Compression::default());
                enc.write_all(br#"{"kind":"gzip"}"#).unwrap();
                text_resp(200, "application/octet-stream", &enc.finish().unwrap())
            }
            "/zlib-corrupt" => text_resp(200, "application/octet-stream", &[0x1f, 0x8b, 0xff, 0x00]),
            "/binary" => text_resp(200, "application/octet-stream", &[0xde, 0xad, 0xbe, 0xef]),
            "/set-cookie" => Ok(SingleHopResponse {
                status: 200,
                headers: vec![
                    ("set-cookie".to_string(), "sid=jar123; Path=/".to_string()),
                    // Public suffix cookie must be rejected!
                    ("set-cookie".to_string(), "evil=1; Domain=com; Path=/".to_string()),
                ],
                body: br#"{"ok":true}"#.to_vec(),
            }),
            "/echo-cookie" => {
                let cookie = req
                    .headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("cookie"))
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default();
                json_resp(200, json!({ "cookie": cookie }))
            }
            "/redir-xorigin" => Ok(SingleHopResponse {
                status: 302,
                headers: vec![("location".to_string(), "https://other.example.com/landed".to_string())],
                body: Vec::new(),
            }),
            "/landed" => {
                let auth = req.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("authorization"));
                let cookie = req.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("cookie"));
                json_resp(200, json!({ "method": req.method.as_str(), "hasAuth": auth, "hasCookie": cookie }))
            }
            "/coalesce" => json_resp(200, json!({ "ok": 1 })),
            _ => json_resp(404, json!({ "err": "nope" })),
        }
    });

    let net = Arc::new(RexNetService::with_transport(transport.clone()));

    // GB18030 fallback
    let r_gbk = net
        .execute_plugin_http(
            "inst1",
            1,
            PluginHttpRequest {
                url: "https://a.example.com/gbk".to_string(),
                method: Some("GET".to_string()),
                headers: None,
                params: None,
                data: None,
                allow_redirects: Some(true),
                decodable: Some(true),
                base64_data: Some(false),
                zlib_mode: Some(false),
                timeout: None,
            },
            CancellationToken::new(),
        )
        .await;
    assert!(r_gbk.error.is_none());
    assert_eq!(r_gbk.data, Some(json!("中文GB18030内容")));

    // zlibMode: raw deflate, zlib, gzip, corrupt
    for (path, expected) in [
        ("/zlib-raw", "raw"),
        ("/zlib-rfc1950", "zlib"),
        ("/zlib-gzip", "gzip"),
    ] {
        let r = net
            .execute_plugin_http(
                "inst1",
                1,
                PluginHttpRequest {
                    url: format!("https://a.example.com{path}"),
                    method: Some("GET".to_string()),
                    headers: None,
                    params: None,
                    data: None,
                    allow_redirects: Some(true),
                    decodable: Some(true),
                    base64_data: Some(false),
                    zlib_mode: Some(true),
                    timeout: None,
                },
                CancellationToken::new(),
            )
            .await;
        assert!(r.error.is_none(), "{path} failed: {:?}", r.error);
        assert_eq!(r.data.unwrap()["kind"], expected);
    }

    let r_corrupt = net
        .execute_plugin_http(
            "inst1",
            1,
            PluginHttpRequest {
                url: "https://a.example.com/zlib-corrupt".to_string(),
                method: Some("GET".to_string()),
                headers: None,
                params: None,
                data: None,
                allow_redirects: Some(true),
                decodable: Some(true),
                base64_data: Some(false),
                zlib_mode: Some(true),
                timeout: None,
            },
            CancellationToken::new(),
        )
        .await;
    assert!(r_corrupt.error.is_some());

    // base64Data: true
    let r_b64 = net
        .execute_plugin_http(
            "inst1",
            1,
            PluginHttpRequest {
                url: "https://a.example.com/binary".to_string(),
                method: Some("GET".to_string()),
                headers: None,
                params: None,
                data: None,
                allow_redirects: Some(true),
                decodable: Some(true),
                base64_data: Some(true),
                zlib_mode: Some(false),
                timeout: None,
            },
            CancellationToken::new(),
        )
        .await;
    assert_eq!(r_b64.data, Some(json!("3q2+7w==")));

    // Cookies: store from Set-Cookie, send automatically, override with explicit Cookie
    let _ = net
        .execute_plugin_http(
            "inst1",
            1,
            PluginHttpRequest {
                url: "https://a.example.com/set-cookie".to_string(),
                method: Some("GET".to_string()),
                headers: None,
                params: None,
                data: None,
                allow_redirects: Some(true),
                decodable: Some(true),
                base64_data: Some(false),
                zlib_mode: Some(false),
                timeout: None,
            },
            CancellationToken::new(),
        )
        .await;
    let r_auto_cookie = net
        .execute_plugin_http(
            "inst1",
            1,
            PluginHttpRequest {
                url: "https://a.example.com/echo-cookie".to_string(),
                method: Some("GET".to_string()),
                headers: None,
                params: None,
                data: None,
                allow_redirects: Some(true),
                decodable: Some(true),
                base64_data: Some(false),
                zlib_mode: Some(false),
                timeout: None,
            },
            CancellationToken::new(),
        )
        .await;
    assert_eq!(r_auto_cookie.data.unwrap()["cookie"], "sid=jar123");

    let mut explicit_h = BTreeMap::new();
    explicit_h.insert("cookie".to_string(), "sid=explicit999".to_string());
    let r_explicit_cookie = net
        .execute_plugin_http(
            "inst1",
            1,
            PluginHttpRequest {
                url: "https://a.example.com/echo-cookie".to_string(),
                method: Some("GET".to_string()),
                headers: Some(explicit_h),
                params: None,
                data: None,
                allow_redirects: Some(true),
                decodable: Some(true),
                base64_data: Some(false),
                zlib_mode: Some(false),
                timeout: None,
            },
            CancellationToken::new(),
        )
        .await;
    assert_eq!(r_explicit_cookie.data.unwrap()["cookie"], "sid=explicit999");

    // Redirect rejected when allow_redirects: false
    let r_no_redir = net
        .execute_plugin_http(
            "inst1",
            1,
            PluginHttpRequest {
                url: "https://a.example.com/redir-xorigin".to_string(),
                method: Some("GET".to_string()),
                headers: None,
                params: None,
                data: None,
                allow_redirects: Some(false),
                decodable: Some(true),
                base64_data: Some(false),
                zlib_mode: Some(false),
                timeout: None,
            },
            CancellationToken::new(),
        )
        .await;
    assert_eq!(r_no_redir.status_code, Some(302));
    assert!(r_no_redir.error.is_some());

    // Cross-origin 302 strips Authorization & Cookie and converts POST -> GET
    let mut auth_h = BTreeMap::new();
    auth_h.insert("Authorization".to_string(), "Bearer secret".to_string());
    auth_h.insert("Cookie".to_string(), "sid=secret".to_string());
    let r_xorigin = net
        .execute_plugin_http(
            "inst1",
            1,
            PluginHttpRequest {
                url: "https://a.example.com/redir-xorigin".to_string(),
                method: Some("POST".to_string()),
                headers: Some(auth_h),
                params: None,
                data: Some(json!({"x":1})),
                allow_redirects: Some(true),
                decodable: Some(true),
                base64_data: Some(false),
                zlib_mode: Some(false),
                timeout: None,
            },
            CancellationToken::new(),
        )
        .await;
    let landed = r_xorigin.data.unwrap();
    assert_eq!(landed["method"], "GET");
    assert_eq!(landed["hasAuth"], false);
    assert_eq!(landed["hasCookie"], false);

    // In-flight GET coalescing: 2 identical concurrent GETs -> 1 transport call; different Cookie -> 2 calls
    let before = transport.call_count();
    let req_same = || PluginHttpRequest {
        url: "https://a.example.com/coalesce".to_string(),
        method: Some("GET".to_string()),
        headers: None,
        params: None,
        data: None,
        allow_redirects: Some(true),
        decodable: Some(true),
        base64_data: Some(false),
        zlib_mode: Some(false),
        timeout: None,
    };
    let (c1, c2) = tokio::join!(
        net.execute_plugin_http("inst1", 1, req_same(), CancellationToken::new()),
        net.execute_plugin_http("inst1", 1, req_same(), CancellationToken::new()),
    );
    assert!(c1.error.is_none() && c2.error.is_none());
    assert_eq!(transport.call_count() - before, 1, "Identical concurrent GETs must coalesce");

    let before2 = transport.call_count();
    let mut h_diff = BTreeMap::new();
    h_diff.insert("Cookie".to_string(), "other=1".to_string());
    let req_diff = PluginHttpRequest {
        headers: Some(h_diff),
        ..req_same()
    };
    let (d1, d2) = tokio::join!(
        net.execute_plugin_http("inst1", 1, req_same(), CancellationToken::new()),
        net.execute_plugin_http("inst1", 1, req_diff, CancellationToken::new()),
    );
    assert!(d1.error.is_none() && d2.error.is_none());
    assert_eq!(transport.call_count() - before2, 2, "Different Cookie states must NOT coalesce");
}

// ============================================================================
// 4. Stream, Detail Dual ABI, Subtitle Archive & HLS Rewriting
// ============================================================================

#[tokio::test]
async fn extended_capabilities_detail_dual_abi_stream_subtitle_archive_and_hls() {
    let dir = TempDir::new("extended-caps");
    let zip_bytes = build_test_zip(&[
        ("subs/ep1.zh.ass", b"[Script Info]\nTitle: ZH", true, Some(0o100644)),
        ("dup/sub.srt", b"1\n00:00:01,000 --> 00:00:02,000\nA", false, None),
        ("other/sub.srt", b"1\n00:00:01,000 --> 00:00:02,000\nB", false, None),
        ("../evil.srt", b"escape", false, None),
        ("CON.srt", b"device", false, None),
        ("link.srt", b"/etc/passwd", false, Some(0o120777)), // Unix symlink
    ]);
    let zip_for_mock = zip_bytes.clone();

    let transport = MockTransport::new(move |req| {
        if req.url.as_str() == "https://subs.example.com/pack.zip" {
            // Confirm header precedence: behaviorHints.proxyHeaders.request > headers > customHeaders
            let ua = req
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
                .map(|(_, v)| v.as_str());
            assert_eq!(ua, Some("ProxyHintUA"));
            return text_resp(200, "application/zip", &zip_for_mock);
        }
        json_resp(404, json!({}))
    });

    let (db, _secrets, hub) = make_test_hub(&dir, transport, VmBudgets::default());

    let ext_script = r#"
WidgetMetadata = {
  id: "test.ext",
  title: "Extended",
  version: "1.0.0",
  requiredVersion: "0.0.1",
  detailCacheDuration: 600,
  modules: [
    { id: "loadResource", title: "Streams", type: "stream", functionName: "loadResource" },
    { id: "loadSubtitle", title: "Subtitles", type: "subtitle", functionName: "loadSubtitle" }
  ]
};

function loadDetail(arg) {
  if (typeof arg === "string") {
    return { id: "link-1", type: "link", title: "From Link: " + arg, link: arg, posterUrl: "/p.jpg" };
  }
  return {
    id: arg.id || "param-1",
    type: "custom",
    name: "Alias Title",
    seasonNumber: 2,
    episodeItems: [{ id: "ep-1", type: "custom", title: "Episode 1" }]
  };
}

function loadResource(params) {
  if (params.mode === "single") {
    return {
      name: "Single 4K",
      url: "https://cdn.example.com/movie.m3u8",
      sourceDescription: "HEVC HDR",
      headers: { "Referer": "https://cdn.example.com/" }
    };
  }
  return [
    { name: "Line A", url: "https://cdn.example.com/a.mp4", sourceDescription: "1080p" },
    { id: "m1", type: "url", title: "Line B MediaItem", videoUrl: "https://cdn.example.com/b.mp4", customHeaders: { "X-Test": "1" } }
  ];
}

function loadSubtitle(params) {
  return [{
    id: 55,
    url: "https://subs.example.com/pack.zip",
    lang: "zh-CN",
    title: "Pack",
    customHeaders: { "User-Agent": "CustomUA" },
    headers: { "User-Agent": "HeadersUA" },
    behaviorHints: { proxyHeaders: { request: { "User-Agent": "ProxyHintUA" } } }
  }];
}

function resolveSubtitleArchive(params) {
  if (typeof params.files !== "string") {
    throw new Error("files MUST be a JSON string!");
  }
  var list = JSON.parse(params.files);
  for (var i = 0; i < list.length; i++) {
    if (list[i].fileExtension === "ass") {
      return { fileName: list[i].path };
    }
  }
  return { fileName: list[0].path };
}
"#;

    let installed = hub.import_local_source_text("ext.js", ext_script).await.unwrap();
    assert!(installed.metadata.has_load_detail);
    assert!(installed.metadata.has_resolve_subtitle_archive);

    // 1. Detail Link ABI
    let d_link = hub
        .invoke_detail(
            &installed.install_id,
            DetailArgs::Link {
                link: "https://example.com/item/1".to_string(),
            },
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(d_link.title.as_deref(), Some("From Link: https://example.com/item/1"));
    assert_eq!(d_link.poster_path.as_deref(), Some("/p.jpg"));

    // 2. Detail Parameters ABI with aliases
    let mut dp = BTreeMap::new();
    dp.insert("id".to_string(), "007".to_string());
    let d_params = hub
        .invoke_detail(
            &installed.install_id,
            DetailArgs::Parameters { params: dp },
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(d_params.id, "007", "Leading zeros must be preserved in string IDs");
    assert_eq!(d_params.title.as_deref(), Some("Alias Title"));
    assert_eq!(d_params.season, Some(2));
    assert_eq!(d_params.episode_items.len(), 1);

    // 3. Stream single object & mixed array
    let mut sp_single = HashMap::new();
    sp_single.insert("mode".to_string(), "single".to_string());
    let (s_single, views_single) = hub
        .invoke_stream(&installed.install_id, sp_single, None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(s_single.len(), 1);
    assert_eq!(s_single[0].description.as_deref(), Some("HEVC HDR"));
    assert!(views_single[0].has_custom_headers);

    let (s_arr, _) = hub
        .invoke_stream(&installed.install_id, HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(s_arr.len(), 2);
    assert_eq!(s_arr[1].url, "https://cdn.example.com/b.mp4");
    assert_eq!(s_arr[1].headers.get("X-Test").map(String::as_str), Some("1"));

    // 4. Subtitle candidate + ZIP archive safety + resolveSubtitleArchive
    let (subs, sub_views) = hub
        .invoke_subtitles(&installed.install_id, 7, HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(subs[0].language.as_deref(), Some("zh-CN"));
    assert_eq!(subs[0].headers.get("User-Agent").map(String::as_str), Some("ProxyHintUA"));

    // Verify stale generation rejection
    let stale_err = hub
        .materialize_subtitle_candidate(&sub_views[0].candidate_id, 8, HashMap::new(), CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(stale_err.code, "rexscript.subtitle.staleGeneration");

    // Materialize for active generation 7 -> extracts subs/ep1.zh.ass safely!
    let mat = hub
        .materialize_subtitle_candidate(&sub_views[0].candidate_id, 7, HashMap::new(), CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(mat.display_name, "ep1.zh.ass");
    assert_eq!(std::fs::read(&mat.local_path).unwrap(), b"[Script Info]\nTitle: ZH");

    // Direct BoundedZipArchive checks: unsafe entries filtered, duplicate basename rejected as ambiguous
    let archive = BoundedZipArchive::parse(zip_bytes).unwrap();
    let names: Vec<String> = archive.candidates().into_iter().map(|c| c.path).collect();
    assert!(!names.iter().any(|n| n.contains("evil") || n.contains("CON") || n.contains("link")));
    assert_eq!(
        archive.resolve_and_extract("sub.srt").unwrap_err().code,
        "rexscript.subtitle.invalidArchiveSelection"
    );
    assert_eq!(
        archive.resolve_and_extract("../evil.srt").unwrap_err().code,
        "rexscript.subtitle.invalidArchiveSelection"
    );
    let (_, exact) = archive.resolve_and_extract("other/sub.srt").unwrap();
    assert!(exact.ends_with(b"B"));

    // 5. HLS playlist rewriting + cross-origin header stripping + SSRF rejection
    let hls_base = Url::parse("https://cdn.example.com/hls/master.m3u8").unwrap();
    let mut parent_h = BTreeMap::new();
    parent_h.insert("Authorization".to_string(), "Bearer tok".to_string());
    parent_h.insert("X-Auth-Token".to_string(), "fixture".to_string());
    parent_h.insert("Referer".to_string(), "https://cdn.example.com/".to_string());
    let playlist = "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"key.bin\"\nseg1.ts\nhttps://other.example.com/seg2.ts\n";
    let mut minted = Vec::new();
    let rewritten = rewrite_hls_playlist_with_mint(playlist, &hls_base, &parent_h, |u, h| {
        let idx = minted.len();
        minted.push((u.to_string(), h));
        Ok(format!("http://127.0.0.1:9999/v1/p/tok{idx}/seg.ts"))
    })
    .unwrap();
    assert!(rewritten.contains("URI=\"http://127.0.0.1:9999/v1/p/tok0/seg.ts\""));
    assert!(minted[0].1.contains_key("Authorization")); // same origin keeps auth
    assert!(!minted[2].1.contains_key("Authorization")); // cross origin strips auth
    assert!(minted[0].1.contains_key("X-Auth-Token"));
    assert!(!minted[2].1.contains_key("X-Auth-Token"));

    let bad_hls = "#EXTM3U\nhttp://127.0.0.1:1234/steal.ts\n";
    assert_eq!(
        rewrite_hls_playlist_with_mint(bad_hls, &hls_base, &parent_h, |_, _| Ok(String::new()))
            .unwrap_err()
            .code,
        "rexscript.http.blockedTarget"
    );

    hub.shutdown().await;
    db.close().await;
}

// ============================================================================
// 5. Staging, Version/Encryption Checks, Source Sync, Update, Rollback & Secrets GC
// ============================================================================

#[tokio::test]
async fn install_update_rollback_encryption_and_secrets_orphan_gc() {
    // Version & encryption envelope validation
    assert!(validate_required_version("0.0.6").is_ok());
    assert_eq!(
        validate_required_version("0.0.7").unwrap_err().code,
        "rexscript.install.engineVersionUnsupported"
    );
    assert_eq!(
        validate_required_version("0.1").unwrap_err().code,
        "rexscript.install.invalidManifest"
    );
    assert_eq!(
        detect_encrypted_envelope("REXENC\x00abc"),
        Some(EncryptedEnvelopeKind::RexEnc)
    );
    assert_eq!(
        detect_encrypted_envelope("FWENC1234"),
        Some(EncryptedEnvelopeKind::FwEnc)
    );
    assert_eq!(
        probe_script_source("REXENCpayload").unwrap_err().code,
        "rexscript.install.encryptedUnsupported"
    );
    assert_eq!(
        probe_script_source("WidgetMetadata = { id:'x', title:'X', version:'1.0.0', requiredVersion:'0.0.1', modules:[{id:'m',title:'M',functionName:'missingFn'}] };")
            .unwrap_err()
            .code,
        "rexscript.install.entryMissing"
    );

    let dir = TempDir::new("lifecycle");
    let v_toggle = Arc::new(AtomicUsize::new(1));
    let vt = v_toggle.clone();

    let transport = MockTransport::new(move |req| {
        let u = req.url.as_str();
        if u == "https://repo.example.com/source.json" {
            return json_resp(
                200,
                json!({
                    "title": "Demo Source",
                    "widgets": [
                        { "id": "demo.mod", "title": "Demo", "description": "d", "requiredVersion": "0.0.1", "version": "1.0.0", "author": "A", "url": "https://repo.example.com/demo.js" },
                        { "id": "broken.mod", "title": "Broken", "description": "b", "requiredVersion": "0.0.1", "version": "1.0.0", "author": "A", "url": "https://repo.example.com/broken.js" }
                    ]
                }),
            );
        }
        if u == "https://repo.example.com/demo.js" {
            let ver = vt.load(Ordering::SeqCst);
            if ver == 99 {
                return text_resp(200, "application/javascript", b"this is invalid {{{ syntax");
            }
            let src = format!(
                r#"WidgetMetadata = {{
                  id: "demo.mod", title: "Demo v{ver}", version: "{ver}.0.0", requiredVersion: "0.0.1",
                  globalParams: [{{ name: "apiKey", title: "API Key", type: "input" }}],
                  modules: [{{ id: "ping", title: "Ping", functionName: "ping", cacheDuration: 3600 }}]
                }};
                function ping(params) {{ return [{{ id: "v{ver}", type: "custom", title: "v{ver}:" + (params.apiKey || "") }}]; }}"#
            );
            return text_resp(200, "application/javascript", src.as_bytes());
        }
        if u == "https://repo.example.com/broken.js" {
            return text_resp(200, "application/javascript", b"syntax error {{{");
        }
        json_resp(404, json!({}))
    });

    let prefix = format!("RexTest-{}/v1/", Uuid::new_v4().simple());
    let open_hub = || {
        let db = Db::open_in_dir(&dir.0).unwrap();
        let secrets = crate::storage::secrets::test_store(db.clone(), prefix.clone());
        let net = Arc::new(RexNetService::with_transport(transport.clone()));
        let hub = ScriptEngineHub::with_net(db.clone(), secrets.clone(), net, VmBudgets::default()).unwrap();
        (db, secrets, hub)
    };
    let (db, secrets, hub) = open_hub();

    // 1. Source JSON import: 1 succeeds, 1 reports failure cleanly
    let report = hub
        .import_source_manifest("https://repo.example.com/source.json")
        .await
        .unwrap();
    assert_eq!(report.installed.len(), 1);
    assert_eq!(report.failures.len(), 1);
    let m1 = &report.installed[0];
    assert_eq!(m1.version, "1.0.0");

    let script_url = "https://repo.example.com/demo.js";
    let direct = hub.import_single_url(script_url).await.unwrap();
    let repeated = hub.import_single_url(script_url).await.unwrap();
    assert_ne!(direct.install_id, m1.install_id);
    assert_eq!(direct.install_id, repeated.install_id);
    assert_eq!(direct.install_rev, repeated.install_rev);

    // Set sensitive `apiKey` global param + TMDB key -> both must survive startup orphan GC!
    let p_after = hub
        .set_module_params(
            &m1.install_id,
            vec![ModuleParamWriteItem {
                name: "apiKey".to_string(),
                action: "set".to_string(),
                value: Some("super-secret-key".to_string()),
            }],
            Some(m1.rev),
        )
        .await
        .unwrap();
    assert!(p_after[0].is_sensitive);
    assert!(p_after[0].is_set);
    assert!(p_after[0].value.is_none(), "Sensitive param value must NEVER return over IPC");

    hub.set_tmdb_config(SetTmdbConfigRequest {
        api_key_action: "set".to_string(),
        api_key: Some("k".repeat(MAX_CREDMAN_PAYLOAD_BYTES)),
        proxy_base_url: None,
        expected_rev: None,
    })
    .await
    .unwrap();

    // Verify orphan GC preserves both RexScriptParam and TmdbApiKey
    let live_refs = db.collect_referenced_secret_refs().await.unwrap();
    assert_eq!(live_refs.len(), 2);
    let removed = secrets.cleanup_orphans(&live_refs).await.unwrap();
    assert_eq!(removed, 0);

    // Invoke v1 and confirm secret was injected into JS
    let out1 = hub
        .invoke_list(&m1.install_id, "ping", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out1[0].title.as_deref(), Some("v1:super-secret-key"));

    // 2. Failed update (bad syntax) MUST preserve v1 intact!
    v_toggle.store(99, Ordering::SeqCst);
    assert!(hub.update_module(&m1.install_id).await.is_err());
    let still_v1 = hub
        .invoke_list(&m1.install_id, "ping", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(still_v1[0].id, "v1");

    // 3. Valid update to v2: bumps install_rev (set_module_params bumped +1, update bumped +1), invalidates old VM & cache, keeps install_id & apiKey
    v_toggle.store(2, Ordering::SeqCst);
    let m2 = hub.update_module(&m1.install_id).await.unwrap();
    assert_eq!(m2.install_id, m1.install_id);
    assert_eq!(m2.version, "2.0.0");
    assert!(m2.has_previous_version);
    assert_eq!(m2.install_rev, m1.install_rev + 2);
    let out2 = hub
        .invoke_list(&m2.install_id, "ping", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out2[0].title.as_deref(), Some("v2:super-secret-key"));

    // A failed re-import of the previous version must preserve both published files.
    db.write(|tx| {
        tx.execute_batch(
            "CREATE TRIGGER reject_phase3_test_update BEFORE UPDATE OF active_file_path ON installed_modules
             BEGIN SELECT RAISE(ABORT, 'phase3 fixture commit failure'); END;",
        )
        .map_err(map_sqlite_err)
    })
    .await
    .unwrap();
    v_toggle.store(1, Ordering::SeqCst);
    assert!(hub.update_module(&m1.install_id).await.is_err());
    let after_commit_failure = hub
        .invoke_list(&m1.install_id, "ping", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(after_commit_failure[0].id, "v2");
    db.write(|tx| tx.execute_batch("DROP TRIGGER reject_phase3_test_update").map_err(map_sqlite_err))
        .await
        .unwrap();

    // 4. Rollback restores v1 while keeping install_id & apiKey!
    let rolled = hub.rollback_module(&m2.install_id).await.unwrap();
    assert_eq!(rolled.install_id, m1.install_id);
    assert_eq!(rolled.version, "1.0.0");
    let out_rb = hub
        .invoke_list(&rolled.install_id, "ping", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(out_rb[0].title.as_deref(), Some("v1:super-secret-key"));

    hub.shutdown().await;
    db.close().await;
    // Keep the test namespace cleanup guard alive while a fresh store reads the credentials.
    let _credential_cleanup = secrets;
    drop((hub, db));
    let (db, secrets, hub) = open_hub();
    hub.startup_hydrate_and_recover().await.unwrap();
    assert_eq!(secrets.cleanup_orphans(&live_refs).await.unwrap(), 0);
    assert!(hub.net().has_tmdb_api_key());
    let after_restart = hub
        .invoke_list(&m1.install_id, "ping", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(after_restart[0].title.as_deref(), Some("v1:super-secret-key"));

    // 5. Cross-source import with same widget_id MUST create a distinct install_id (never silently overwrite!)
    let local_dup = hub
        .import_local_source_text(
            "local-demo.js",
            r#"WidgetMetadata = { id: "demo.mod", title: "Local Copy", version: "9.0.0", requiredVersion: "0.0.1", modules: [{ id: "ping", title: "Ping", functionName: "ping" }] }; function ping() { return []; }"#,
        )
        .await
        .unwrap();
    assert_ne!(local_dup.install_id, m1.install_id);

    // 6. Uninstall removes module, its storage & its secrets
    hub.uninstall_module(&m1.install_id).await.unwrap();
    let refs_after = db.collect_referenced_secret_refs().await.unwrap();
    assert_eq!(refs_after.len(), 1, "Only TMDB key should remain referenced after uninstall");
    hub.set_tmdb_config(SetTmdbConfigRequest {
        api_key_action: "clear".into(),
        api_key: None,
        proxy_base_url: None,
        expected_rev: None,
    })
    .await
    .unwrap();
    assert!(db.collect_referenced_secret_refs().await.unwrap().is_empty());

    hub.shutdown().await;
    db.close().await;
}

// ============================================================================
// 6. Code Review Remediation Regression Tests (Blocker 3, High 1-8, Med 1-5, Low 1)
// ============================================================================

#[tokio::test]
async fn remediation_media_proxy_short_hls_multi_uri_unsupported_manifest_head_streaming_and_session_dedupe()
{
    use bytes::Bytes;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use crate::rexscript::net::{StreamHopFuture, StreamingHopResponse};

    let head_body_downloaded = Arc::new(AtomicUsize::new(0));
    let hbd = head_body_downloaded.clone();

    struct StreamingTestTransport {
        head_body_downloaded: Arc<AtomicUsize>,
    }

    impl RawHttpTransport for StreamingTestTransport {
        fn execute_hop(&self, _req: SingleHopRequest, _cancel: CancellationToken) -> HopFuture {
            Box::pin(async {
                Ok(SingleHopResponse {
                    status: 404,
                    headers: Vec::new(),
                    body: Vec::new(),
                })
            })
        }

        fn execute_hop_stream(
            &self,
            req: SingleHopRequest,
            _cancel: CancellationToken,
        ) -> StreamHopFuture {
            let hbd = self.head_body_downloaded.clone();
            Box::pin(async move {
                let (tx, rx) = tokio::sync::mpsc::channel(4);
                match req.url.path() {
                    "/short.m3u8" => {
                        let _ = tx.send(Ok(Bytes::from_static(b"#EXTM3U\ns.ts\n"))).await;
                        Ok(StreamingHopResponse {
                            status: 200,
                            headers: vec![("content-type".into(), "application/vnd.apple.mpegurl".into())],
                            body_rx: rx,
                        })
                    }
                    "/s.ts" => {
                        let _ = tx.send(Ok(Bytes::from_static(b"TSDATA"))).await;
                        Ok(StreamingHopResponse {
                            status: 200,
                            headers: vec![("content-type".into(), "video/mp2t".into())],
                            body_rx: rx,
                        })
                    }
                    "/multi.m3u8" => {
                        let body = b"#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,URI=\"a.m3u8\",uri=\"b.m3u8\"\nhttps://other.example.com/seg.ts\n";
                        let _ = tx.send(Ok(Bytes::from_static(body))).await;
                        Ok(StreamingHopResponse {
                            status: 200,
                            headers: vec![("content-type".into(), "application/vnd.apple.mpegurl".into())],
                            body_rx: rx,
                        })
                    }
                    "/dash.mpd" => {
                        let _ = tx
                            .send(Ok(Bytes::from_static(
                                b"<?xml version=\"1.0\"?><MPD><Period/></MPD>",
                            )))
                            .await;
                        Ok(StreamingHopResponse {
                            status: 200,
                            headers: vec![("content-type".into(), "application/dash+xml".into())],
                            body_rx: rx,
                        })
                    }
                    "/trap.pls" => {
                        let _ = tx
                            .send(Ok(Bytes::from_static(b"[playlist]\nFile1=http://127.0.0.1/x\n")))
                            .await;
                        Ok(StreamingHopResponse {
                            status: 200,
                            headers: vec![("content-type".into(), "audio/x-scpls".into())],
                            body_rx: rx,
                        })
                    }
                    "/big.mp4" => {
                        let total_len: usize = 18 * 1024 * 1024; // > 16 MiB!
                        if req.method == http::Method::HEAD {
                            // True HEAD: do not send body chunks!
                            drop(tx);
                            return Ok(StreamingHopResponse {
                                status: 200,
                                headers: vec![
                                    ("content-type".into(), "video/mp4".into()),
                                    ("content-length".into(), total_len.to_string()),
                                    ("accept-ranges".into(), "bytes".into()),
                                ],
                                body_rx: rx,
                            });
                        }
                        hbd.fetch_add(1, Ordering::SeqCst);
                        tokio::spawn(async move {
                            let chunk = Bytes::from(vec![0x5a_u8; 256 * 1024]);
                            for _ in 0..(total_len / (256 * 1024)) {
                                if tx.send(Ok(chunk.clone())).await.is_err() {
                                    break;
                                }
                            }
                        });
                        Ok(StreamingHopResponse {
                            status: 200,
                            headers: vec![
                                ("content-type".into(), "video/mp4".into()),
                                ("content-length".into(), total_len.to_string()),
                                ("accept-ranges".into(), "bytes".into()),
                            ],
                            body_rx: rx,
                        })
                    }
                    _ => Ok(StreamingHopResponse {
                        status: 404,
                        headers: Vec::new(),
                        body_rx: rx,
                    }),
                }
            })
        }
    }

    // 1. Multi-URI & cross-origin strict header allowlist unit verification (Blocker 3, High 3)
    let hls_base = Url::parse("https://cdn.example.com/hls/multi.m3u8").unwrap();
    let mut parent_h = BTreeMap::new();
    parent_h.insert("Authorization".into(), "Bearer secret".into());
    parent_h.insert("X-Custom-Secret".into(), "top-secret".into());
    parent_h.insert("User-Agent".into(), "RexTest/1.0".into());
    let multi = "#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,URI=\"a.m3u8\",uri=\"https://other.example.com/b.m3u8\"\n";
    let mut seen: Vec<(String, BTreeMap<String, String>)> = Vec::new();
    let rewritten = rewrite_hls_playlist_with_mint(multi, &hls_base, &parent_h, |u, h| {
        let i = seen.len();
        seen.push((u.to_string(), h));
        Ok(format!("http://127.0.0.1:9999/v1/p/t{i}/p.m3u8"))
    })
    .unwrap();
    assert_eq!(seen.len(), 2, "Both URI attributes on the same line must be rewritten");
    assert!(rewritten.contains("URI=\"http://127.0.0.1:9999/v1/p/t0/p.m3u8\""));
    assert!(rewritten.contains("uri=\"http://127.0.0.1:9999/v1/p/t1/p.m3u8\""));
    assert!(seen[0].1.contains_key("X-Custom-Secret"));
    assert!(
        !seen[1].1.contains_key("X-Custom-Secret") && !seen[1].1.contains_key("Authorization"),
        "Cross-origin HLS child must strip arbitrary custom headers via strict allowlist"
    );
    assert_eq!(
        seen[1].1.get("User-Agent").map(String::as_str),
        Some("RexTest/1.0")
    );

    // 2. Live PluginMediaProxy checks: short <64B HLS, session dedupe + bind_generation, 502 on DASH/PLS, true HEAD, >16MiB stream
    let net = Arc::new(RexNetService::with_transport(Arc::new(StreamingTestTransport {
        head_body_downloaded: hbd,
    })));
    let proxy = PluginMediaProxy::new(net);

    async fn send_raw(port: u16, method: &str, path: &str) -> (String, Vec<u8>) {
        let mut s = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        let req = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
        s.write_all(req.as_bytes()).await.unwrap();
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).await.unwrap();
        let split = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&buf[..split]).to_string();
        let raw_body = &buf[split + 4..];
        let body = if head.to_ascii_lowercase().contains("transfer-encoding: chunked") {
            let mut decoded = Vec::new();
            let mut pos = 0;
            while pos < raw_body.len() {
                let crlf = raw_body[pos..]
                    .windows(2)
                    .position(|w| w == b"\r\n")
                    .unwrap();
                let sz_str = std::str::from_utf8(&raw_body[pos..pos + crlf]).unwrap().trim();
                let sz = usize::from_str_radix(sz_str, 16).unwrap();
                pos += crlf + 2;
                if sz == 0 {
                    break;
                }
                decoded.extend_from_slice(&raw_body[pos..pos + sz]);
                pos += sz + 2;
            }
            decoded
        } else {
            raw_body.to_vec()
        };
        (head, body)
    }

    // Short (<64B) HLS + child dedupe + late bind_generation revocation (Blocker 3, Medium 1)
    let (short_tok, short_url) = proxy
        .mint_lease("https://cdn.example.com/short.m3u8", &BTreeMap::new(), 0)
        .await
        .unwrap();
    let port = proxy.port().unwrap();
    let short_path = Url::parse(&short_url).unwrap().path().to_string();
    let (h1, b1) = send_raw(port, "GET", &short_path).await;
    assert!(h1.starts_with("HTTP/1.1 200"));
    let body1 = String::from_utf8(b1).unwrap();
    let child_url_1 = body1.lines().find(|l| l.starts_with("http://127.0.0.1:")).unwrap().to_string();
    let (_, b2) = send_raw(port, "GET", &short_path).await;
    let body2 = String::from_utf8(b2).unwrap();
    let child_url_2 = body2.lines().find(|l| l.starts_with("http://127.0.0.1:")).unwrap().to_string();
    assert_eq!(child_url_1, child_url_2, "Repeated playlist fetch must deduplicate child leases");

    // Bind generation AFTER child lease was already minted, then revoke generation -> child MUST return 404!
    proxy.bind_generation(&short_tok, 77);
    let child_path = Url::parse(&child_url_1).unwrap().path().to_string();
    let (hc_ok, bc_ok) = send_raw(port, "GET", &child_path).await;
    assert!(hc_ok.starts_with("HTTP/1.1 200"));
    assert_eq!(bc_ok, b"TSDATA");
    proxy.revoke_generation(77);
    let (hc_revoked, _) = send_raw(port, "GET", &child_path).await;
    assert!(hc_revoked.starts_with("HTTP/1.1 404"), "bind_generation must propagate to pre-existing child leases");

    // Unsupported manifests (DASH .mpd and .pls) MUST return 502 (Blocker 3)
    for bad_path in ["https://cdn.example.com/dash.mpd", "https://cdn.example.com/trap.pls"] {
        let (_, bad_url) = proxy.mint_lease(bad_path, &BTreeMap::new(), 0).await.unwrap();
        let p = Url::parse(&bad_url).unwrap().path().to_string();
        let (hdr, _) = send_raw(port, "GET", &p).await;
        assert!(
            hdr.starts_with("HTTP/1.1 502"),
            "Unsupported manifest {bad_path} must be rejected with 502, got: {hdr}"
        );
    }

    // True HEAD + >16 MiB streaming binary response (High 1)
    let (_, big_url) = proxy
        .mint_lease("https://cdn.example.com/big.mp4", &BTreeMap::new(), 0)
        .await
        .unwrap();
    let big_path = Url::parse(&big_url).unwrap().path().to_string();
    let (head_hdr, head_body) = send_raw(port, "HEAD", &big_path).await;
    assert!(head_hdr.starts_with("HTTP/1.1 200"));
    assert!(head_body.is_empty());
    assert_eq!(
        head_body_downloaded.load(Ordering::SeqCst),
        0,
        "HEAD request must not download upstream body"
    );

    let (get_hdr, get_body) = send_raw(port, "GET", &big_path).await;
    assert!(get_hdr.starts_with("HTTP/1.1 200"));
    assert_eq!(
        get_body.len(),
        18 * 1024 * 1024,
        "Streaming response >16 MiB must succeed without hitting buffer cap"
    );

    proxy.shutdown();
}

#[tokio::test]
async fn remediation_credentials_redaction_cache_skip_cookie_state_and_disabled_rev_guards() {
    let dir = TempDir::new("remediation-creds-cache");
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_c = hits.clone();
    let transport = MockTransport::new(move |req| {
        hits_c.fetch_add(1, Ordering::SeqCst);
        match req.url.path() {
            "/cookie" => Ok(SingleHopResponse {
                status: 200,
                headers: vec![("set-cookie".into(), "sid=abc; Path=/".into())],
                body: br#"{"ok":true}"#.to_vec(),
            }),
            _ => json_resp(200, json!({ "n": hits_c.load(Ordering::SeqCst) })),
        }
    });
    let (db, _secrets, hub) = make_test_hub(&dir, transport, VmBudgets::default());

    let script = r#"
WidgetMetadata = {
  id: "test.creds.guard",
  title: "Creds Guard",
  version: "1.0.0",
  requiredVersion: "0.0.1",
  modules: [
    { id: "leaky", title: "Leaky", functionName: "leakyList", cacheDuration: 3600 },
    { id: "clean", title: "Clean", functionName: "cleanList", cacheDuration: 3600 },
    { id: "cookieMod", title: "CookieMod", functionName: "cookieList", cacheDuration: 3600 },
    { id: "stream", title: "Stream", type: "stream", functionName: "loadResource" }
  ],
  search: { id: "search", title: "Search", functionName: "searchItems", cacheDuration: 3600 }
};
async function leakyList() {
  console.log("Authorization: Bearer leaked_bearer_999 api_key=leaked_api_888 /v1/p/leaked_tok_777/x.m3u8");
  await Widget.http.get("https://api.example.com/leaky");
  return [{
    id: "1", type: "custom", title: "Movie",
    videoUrl: "https://cdn.example.com/video.mp4?token=secret_sig_123",
    headers: { "Authorization": "Bearer hdr_secret" },
    subtitles: [{ url: "https://cdn.example.com/sub.srt?sig=sub_secret", headers: { "Cookie": "c=1" } }],
    apiKey: "extra_secret"
  }];
}
async function cleanList() {
  var r = await Widget.http.get("https://api.example.com/clean");
  return [{ id: String(r.data.n), type: "custom", title: "Clean " + r.data.n }];
}
async function cookieList() {
  await Widget.http.get("https://api.example.com/cookie");
  return [{ id: "c", type: "custom", title: "CookieResult" }];
}
async function searchItems(params) {
  var r = await Widget.http.get("https://search.example.com/search?q=" + encodeURIComponent(params.keyword || ""));
  return [{ id: String(r.data.n), type: "custom", title: "Found " + r.data.n }];
}
function loadResource() {
  return [{ name: "HD", url: "https://cdn.example.com/stream.m3u8" }];
}
"#;

    let installed = hub.import_local_source_text("creds.js", script).await.unwrap();

    // 1. Leaky MediaItem: sanitized before IPC return AND never cached to disk (High 2)
    let leaked_1 = hub
        .invoke_list(&installed.install_id, "leaky", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert!(
        !leaked_1[0].video_url.as_deref().unwrap_or_default().contains("secret_sig_123"),
        "Signed videoUrl query token must be redacted from MediaItem IPC: {:?}",
        leaked_1[0].video_url
    );
    assert!(leaked_1[0].custom_headers.is_empty(), "Raw customHeaders must be stripped from MediaItem IPC");
    assert!(
        leaked_1[0]
            .external_subtitles
            .iter()
            .all(|s| s.headers.is_empty() && !s.url.contains("sub_secret")),
        "Subtitle headers and signed tokens must be stripped: {:?}",
        leaked_1[0].external_subtitles
    );
    assert!(!leaked_1[0].extra.contains_key("apiKey"), "Sensitive extra keys must be stripped");
    let hits_after_1 = hits.load(Ordering::SeqCst);
    let _leaked_2 = hub
        .invoke_list(&installed.install_id, "leaky", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(
        hits.load(Ordering::SeqCst),
        hits_after_1 + 1,
        "Credentialed response must NOT be cached to disk"
    );

    // Console log redaction in test invoke (High 2)
    let test_out = hub
        .invoke_test_entry(&installed.install_id, "leakyList", HashMap::new(), CancellationToken::new())
        .await
        .unwrap();
    let log_text = test_out.logs.iter().map(|l| l.message.as_str()).collect::<Vec<_>>().join(" ");
    assert!(!log_text.contains("leaked_bearer_999"), "Bearer token leaked in console logs: {log_text}");
    assert!(!log_text.contains("leaked_api_888"), "api_key leaked in console logs: {log_text}");
    assert!(!log_text.contains("leaked_tok_777"), "proxy token leaked in console logs: {log_text}");

    // 2. `invoke_search` caches clean results when `cacheDuration > 0` and jar is empty (Medium 5)
    let hits_before_search = hits.load(Ordering::SeqCst);
    let s1 = hub
        .invoke_search(&installed.install_id, "dune", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    let s2 = hub
        .invoke_search(&installed.install_id, "dune", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(s1[0].id, s2[0].id);
    assert_eq!(hits.load(Ordering::SeqCst), hits_before_search + 1);

    // 3. Cookie Jar mutation marks `used_mutable_state` and skips disk cache (Medium 5)
    let hits_before_cookie = hits.load(Ordering::SeqCst);
    let _ = hub
        .invoke_list(&installed.install_id, "cookieMod", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    let _ = hub
        .invoke_list(&installed.install_id, "cookieMod", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(
        hits.load(Ordering::SeqCst),
        hits_before_cookie + 2,
        "Cookie-mutating invocation must skip disk cache"
    );

    // 4. Clean cached list + stream candidate, then DISABLE module -> cache hit MUST fail & candidate MUST be revoked (High 5)
    let _ = hub
        .invoke_list(&installed.install_id, "clean", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    let (_, stream_views) = hub
        .invoke_stream(&installed.install_id, HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(stream_views.len(), 1);

    let disabled = hub
        .set_module_enabled(&installed.install_id, false, Some(installed.rev))
        .await
        .unwrap();
    assert!(disabled.is_disabled);
    assert_eq!(disabled.install_rev, installed.install_rev + 1);

    let err_disabled = hub
        .invoke_list(&installed.install_id, "clean", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(err_disabled.code, "rexscript.module.disabled");
    assert!(
        hub.candidates().get_stream(&stream_views[0].candidate_id).is_err(),
        "Disabling module must immediately revoke issued stream candidates"
    );
    assert_eq!(
        hub.verify_module_rev_active(&installed.install_id, installed.install_rev)
            .await
            .unwrap_err()
            .code,
        "rexscript.module.disabled"
    );

    hub.shutdown().await;
    db.close().await;
}

#[tokio::test]
async fn remediation_install_integrity_no_resurrection_manifest_id_and_size_gate() {
    let dir = TempDir::new("remediation-install");
    let v_num = Arc::new(AtomicUsize::new(1));
    let vn = v_num.clone();
    let transport = MockTransport::new(move |req| {
        match req.url.as_str() {
            "https://repo.example.com/mismatch.json" => json_resp(
                200,
                json!({
                    "title": "Mismatch",
                    "widgets": [{
                        "id": "expected.widget.id",
                        "title": "M",
                        "description": "d",
                        "requiredVersion": "0.0.1",
                        "version": "1.0.0",
                        "author": "A",
                        "url": "https://repo.example.com/other.js"
                    }]
                }),
            ),
            "https://repo.example.com/other.js" => text_resp(
                200,
                "application/javascript",
                br#"WidgetMetadata={id:"different.widget.id",title:"O",version:"1.0.0",requiredVersion:"0.0.1",modules:[{id:"m",title:"M",functionName:"m"}]};function m(){return [];}"#,
            ),
            "https://repo.example.com/mod.js" => {
                let v = vn.load(Ordering::SeqCst);
                let src = format!(
                    r#"WidgetMetadata={{id:"int.mod",title:"Int v{v}",version:"{v}.0.0",requiredVersion:"0.0.1",modules:[{{id:"m",title:"M",functionName:"m"}}]}};function m(){{return [{{id:"v{v}",type:"custom",title:"v{v}"}}];}}"#
                );
                text_resp(200, "application/javascript", src.as_bytes())
            }
            _ => json_resp(404, json!({})),
        }
    });
    let (db, _secrets, hub) = make_test_hub(&dir, transport, VmBudgets::default());

    // 1. Oversized local source rejected BEFORE staging (Low 1)
    let huge = "a".repeat(crate::rexscript::vm::MAX_SCRIPT_SOURCE_BYTES + 16);
    let size_err = hub
        .import_local_source_text("huge.js", &huge)
        .await
        .unwrap_err();
    assert_eq!(size_err.code, "rexscript.install.invalidManifest");
    let staged_count = std::fs::read_dir(dir.0.join("imported-scripts-staging"))
        .unwrap()
        .count();
    assert_eq!(staged_count, 0, "Oversized import must not write a staging file");

    // 2. Manifest entry.id != WidgetMetadata.id rejected (High 6)
    let rep = hub
        .import_source_manifest("https://repo.example.com/mismatch.json")
        .await
        .unwrap();
    assert!(rep.installed.is_empty());
    assert_eq!(rep.failures.len(), 1);
    assert_eq!(rep.failures[0].code, "rexscript.install.invalidManifest");

    // 3. Install v1 -> update to v2 -> tamper v2 active file -> get_or_spawn_vm refuses -> startup auto-restores v1 (High 6)
    let m1 = hub.import_single_url("https://repo.example.com/mod.js").await.unwrap();
    v_num.store(2, Ordering::SeqCst);
    let m2 = hub.update_module(&m1.install_id).await.unwrap();
    assert_eq!(m2.version, "2.0.0");

    // Locate active file on disk and tamper it
    let active_path: String = db
        .read({
            let iid = m2.install_id.clone();
            move |conn| {
                conn.query_row(
                    "SELECT active_file_path FROM installed_modules WHERE install_id = ?1",
                    [&iid],
                    |r| r.get(0),
                )
                .map_err(map_sqlite_err)
            }
        })
        .await
        .unwrap();
    std::fs::write(&active_path, b"// tampered!").unwrap();

    let tamper_err = hub
        .invoke_list(&m2.install_id, "m", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(tamper_err.code, "rexscript.install.integrityFailed");

    // Startup recovery auto-restores verified v1!
    hub.startup_hydrate_and_recover().await.unwrap();
    let recovered = hub
        .invoke_list(&m2.install_id, "m", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(recovered[0].id, "v1");

    // Now tamper the ONLY remaining active file (prev is now NULL) -> startup disables it!
    let active_path_2: String = db
        .read({
            let iid = m2.install_id.clone();
            move |conn| {
                conn.query_row(
                    "SELECT active_file_path FROM installed_modules WHERE install_id = ?1",
                    [&iid],
                    |r| r.get(0),
                )
                .map_err(map_sqlite_err)
            }
        })
        .await
        .unwrap();
    std::fs::write(&active_path_2, b"// corrupted again").unwrap();
    hub.startup_hydrate_and_recover().await.unwrap();
    let mods_after = hub.list_modules().await.unwrap();
    assert!(mods_after.iter().find(|m| m.install_id == m2.install_id).unwrap().is_disabled);

    // 4. Uninstall then update_module MUST fail and NOT resurrect (High 6)
    hub.uninstall_module(&m2.install_id).await.unwrap();
    assert!(hub.update_module(&m2.install_id).await.is_err());
    assert!(hub.list_modules().await.unwrap().is_empty());

    hub.shutdown().await;
    db.close().await;
}

#[tokio::test]
async fn remediation_vm_trailing_microtasks_parallel_shutdown_and_tmdb_serialization() {
    let dir = TempDir::new("remediation-vm-tmdb");
    let transport = MockTransport::new(|_| json_resp(200, json!({})));
    let budgets = VmBudgets {
        memory_limit: 16 * 1024 * 1024,
        stack_limit: 1536 * 1024,
        js_cpu_budget: Duration::from_secs(2),
        wall_clock_budget: Duration::from_secs(2),
        sync_kv_timeout: Duration::from_millis(500),
    };
    let (db, _secrets, hub) = make_test_hub(&dir, transport, budgets);

    // 1. Trailing infinite microtask after promise settlement marks VM dirty so next call gets a clean VM (High 7)
    let dirty_script = r#"
WidgetMetadata = {
  id: "test.trailing.micro",
  title: "Trailing",
  version: "1.0.0",
  requiredVersion: "0.0.1",
  modules: [
    { id: "dirty", title: "Dirty", functionName: "dirty" },
    { id: "ping", title: "Ping", functionName: "ping" }
  ]
};
var count = 0;
function dirty() {
  count++;
  function spin() { Promise.resolve().then(spin); }
  Promise.resolve().then(spin);
  return [{ id: "1", type: "custom", title: "count=" + count }];
}
function ping() {
  count++;
  return [{ id: "2", type: "custom", title: "count=" + count }];
}
"#;
    let d_mod = hub.import_local_source_text("dirty.js", dirty_script).await.unwrap();
    let r1 = hub
        .invoke_list(&d_mod.install_id, "dirty", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(r1[0].title.as_deref(), Some("count=1"));
    // Because trailing microtask spin exceeded drain cap, VM was recycled -> count resets to 1!
    let r2 = hub
        .invoke_list(&d_mod.install_id, "ping", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(r2[0].title.as_deref(), Some("count=1"));

    // 2. Concurrent `set_tmdb_config` with `"keep"` preserves secret safely (Medium 3)
    hub.set_tmdb_config(SetTmdbConfigRequest {
        api_key_action: "set".into(),
        api_key: Some("tmdb_live_secret_123".into()),
        proxy_base_url: None,
        expected_rev: None,
    })
    .await
    .unwrap();
    let h1 = hub.clone();
    let h2 = hub.clone();
    let (t1, t2) = tokio::join!(
        h1.set_tmdb_config(SetTmdbConfigRequest {
            api_key_action: "keep".into(),
            api_key: None,
            proxy_base_url: Some("https://proxy-a.example.com/3".into()),
            expected_rev: None,
        }),
        h2.set_tmdb_config(SetTmdbConfigRequest {
            api_key_action: "keep".into(),
            api_key: None,
            proxy_base_url: Some("https://proxy-b.example.com/3".into()),
            expected_rev: None,
        })
    );
    assert!(t1.is_ok() && t2.is_ok());
    let final_tmdb = hub.get_tmdb_config().await.unwrap();
    assert!(final_tmdb.api_key_is_set, "Serialized TMDB keep must never drop live API key");
    assert!(hub.net().has_tmdb_api_key());

    // 3. Parallel shutdown across multiple active VMs completes within shared budget (High 7)
    for i in 0..4 {
        let s = format!(
            r#"WidgetMetadata={{id:"test.par.{i}",title:"P{i}",version:"1.0.0",requiredVersion:"0.0.1",modules:[{{id:"m",title:"M",functionName:"m"}}]}};function m(){{return [{{id:"{i}",type:"custom",title:"ok"}}];}}"#
        );
        let m = hub.import_local_source_text(&format!("p{i}.js"), &s).await.unwrap();
        let _ = hub.invoke_list(&m.install_id, "m", HashMap::new(), None, CancellationToken::new()).await.unwrap();
    }
    let started = std::time::Instant::now();
    hub.shutdown().await;
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "Parallel shutdown must finish well within shared budget"
    );

    hub.set_tmdb_config(SetTmdbConfigRequest {
        api_key_action: "clear".into(),
        api_key: None,
        proxy_base_url: None,
        expected_rev: None,
    })
    .await
    .unwrap();
    db.close().await;
}

#[tokio::test]
async fn remediation_player_danmu_opaque_refs_and_zip_hardening() {
    let dir = TempDir::new("remediation-danmu-zip");
    let transport = MockTransport::new(|_| json_resp(200, json!({})));
    let (db, _secrets, hub) = make_test_hub(&dir, transport, VmBudgets::default());

    let danmu_script = r#"
WidgetMetadata = {
  id: "test.danmu.refs",
  title: "Danmu Refs",
  version: "1.0.0",
  requiredVersion: "0.0.1",
  modules: [
    { id: "searchDanmu", title: "S", functionName: "searchDanmu" },
    { id: "getDetail", title: "D", functionName: "getDetailById" },
    { id: "getComments", title: "C", functionName: "getCommentsById" }
  ]
};
function searchDanmu() {
  return { animes: [{ animeId: "__REX_DANMU_SERVER__:1:999", animeTitle: "Show A" }] };
}
function getDetailById(params) {
  return [{ episodeId: params.animeId + ":ep1", episodeTitle: "Ep 1" }];
}
function getCommentsById(params) {
  return { comments: [{ p: "1.0,1,25,16777215", m: "from:" + params.commentId }] };
}
"#;
    let m = hub.import_local_source_text("danmu.js", danmu_script).await.unwrap();

    // High 8: Player danmu flow uses opaque refs bound to (install_id, install_rev, generation)
    let animes = hub
        .invoke_danmu_search_player(&m.install_id, 10, HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(animes.len(), 1);
    assert!(
        !animes[0].anime_ref.contains("__REX_DANMU_SERVER__"),
        "Raw composite animeId must never leak as animeRef"
    );

    // Forged raw ID or wrong generation MUST be rejected
    assert_eq!(
        hub.invoke_danmu_detail_player(
            &m.install_id,
            10,
            "__REX_DANMU_SERVER__:1:999",
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap_err()
        .code,
        "rexscript.danmu.expiredCandidate"
    );
    assert_eq!(
        hub.invoke_danmu_detail_player(
            &m.install_id,
            999,
            &animes[0].anime_ref,
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap_err()
        .code,
        "rexscript.danmu.expiredCandidate"
    );

    // Valid opaque animeRef -> episodes with opaque episodeRef -> comments preserving exact raw composite ID!
    let eps = hub
        .invoke_danmu_detail_player(
            &m.install_id,
            10,
            &animes[0].anime_ref,
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(eps.len(), 1);
    assert!(!eps[0].episode_ref.contains("__REX_DANMU_SERVER__"));

    let comments = hub
        .invoke_danmu_comments_player(
            &m.install_id,
            10,
            Some(&eps[0].episode_ref),
            HashMap::new(),
            None,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(comments.comments[0].m, "from:__REX_DANMU_SERVER__:1:999:ep1");

    // Medium 2: ZIP hardening — superscript device names, trailing dot, case-insensitive duplicates, and LFH mismatch
    let mixed_zip = build_test_zip(&[
        ("COM\u{00B9}.srt", b"device", false, None),
        ("trailing.srt.", b"dot", false, None),
        ("Sub.srt", b"upper", false, None),
        ("sub.srt", b"lower", false, None),
        ("safe.srt", b"ok-sub", false, None),
    ]);
    let parsed = BoundedZipArchive::parse(mixed_zip).unwrap();
    let paths: Vec<String> = parsed.candidates().into_iter().map(|c| c.path).collect();
    assert!(!paths.iter().any(|p| p.contains("COM")), "Superscript Windows device name must be filtered");
    assert!(!paths.iter().any(|p| p.ends_with('.')), "Trailing dot filename must be filtered");
    assert!(paths.iter().any(|p| p == "safe.srt"));
    // Case-insensitive duplicate (`Sub.srt` vs `sub.srt`) must be rejected as ambiguous on Windows!
    assert_eq!(
        parsed.resolve_and_extract("sub.srt").unwrap_err().code,
        "rexscript.subtitle.invalidArchiveSelection"
    );

    // Tamper Local File Header filename byte in a valid ZIP -> must be rejected!
    let mut lfh_tampered = build_test_zip(&[("good.srt", b"hello", false, None)]);
    // LFH filename starts at offset 30 ("good.srt")
    lfh_tampered[30] = b'X';
    let parsed_bad = BoundedZipArchive::parse(lfh_tampered).unwrap();
    let lfh_err = parsed_bad.resolve_and_extract("good.srt").unwrap_err();
    assert_eq!(lfh_err.code, "rexscript.subtitle.invalidArchiveSelection");
    assert!(
        lfh_err.message.contains("Local File Header"),
        "Expected LFH mismatch error, got: {}",
        lfh_err.message
    );

    hub.shutdown().await;
    db.close().await;
}

#[tokio::test]
async fn remediation_round2_hls_unquoted_split_chunks_extra_redaction_and_zip_flags() {
    use bytes::Bytes;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use crate::rexscript::net::{StreamHopFuture, StreamingHopResponse};

    struct Round2Transport;

    impl RawHttpTransport for Round2Transport {
        fn execute_hop(&self, _req: SingleHopRequest, _cancel: CancellationToken) -> HopFuture {
            Box::pin(async {
                Ok(SingleHopResponse {
                    status: 404,
                    headers: Vec::new(),
                    body: Vec::new(),
                })
            })
        }

        fn execute_hop_stream(
            &self,
            req: SingleHopRequest,
            _cancel: CancellationToken,
        ) -> StreamHopFuture {
            Box::pin(async move {
                let (tx, rx) = tokio::sync::mpsc::channel(8);
                match req.url.path() {
                    // Split `#EXTM3U` across multiple tiny chunks (B3)
                    "/split.m3u8" => {
                        tokio::spawn(async move {
                            let _ = tx.send(Ok(Bytes::from_static(b"#EX"))).await;
                            let _ = tx.send(Ok(Bytes::from_static(b"TM3U\n"))).await;
                            let _ = tx
                                .send(Ok(Bytes::from_static(
                                    b"#EXT-X-KEY:METHOD=AES-128,URI=https://cdn.example.com/k.bin\ns.ts\n",
                                )))
                                .await;
                        });
                        Ok(StreamingHopResponse {
                            status: 200,
                            headers: vec![("content-type".into(), "application/octet-stream".into())],
                            body_rx: rx,
                        })
                    }
                    // Split `<MPD` across chunks (B3)
                    "/split-dash" => {
                        tokio::spawn(async move {
                            let _ = tx.send(Ok(Bytes::from_static(b"<M"))).await;
                            let _ = tx.send(Ok(Bytes::from_static(b"PD><Period/></MPD>"))).await;
                        });
                        Ok(StreamingHopResponse {
                            status: 200,
                            headers: vec![("content-type".into(), "application/octet-stream".into())],
                            body_rx: rx,
                        })
                    }
                    // Unknown tag containing unrewritten external URL (B3 post-rewrite check)
                    "/escaped.m3u8" => {
                        let _ = tx
                            .send(Ok(Bytes::from_static(
                                b"#EXTM3U\n#EXT-X-CUSTOM:LINK=https://evil.example.com/x\ns.ts\n",
                            )))
                            .await;
                        Ok(StreamingHopResponse {
                            status: 200,
                            headers: vec![("content-type".into(), "application/vnd.apple.mpegurl".into())],
                            body_rx: rx,
                        })
                    }
                    // Partial fail playlist (line 1 valid, line 2 loopback SSRF -> M1 atomic rollback)
                    "/partial-fail.m3u8" => {
                        let _ = tx
                            .send(Ok(Bytes::from_static(
                                b"#EXTM3U\nok.ts\nhttp://127.0.0.1:80/ssrf.ts\n",
                            )))
                            .await;
                        Ok(StreamingHopResponse {
                            status: 200,
                            headers: vec![("content-type".into(), "application/vnd.apple.mpegurl".into())],
                            body_rx: rx,
                        })
                    }
                    // Real gzip-compressed binary `video/mp4` > 2 MiB (B3 + H1: decompressed & streamed unbounded)
                    "/gzip-video.mp4" => {
                        let plain_total = 3 * 1024 * 1024;
                        tokio::spawn(async move {
                            let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
                            enc.write_all(&vec![0x33_u8; plain_total]).unwrap();
                            let gz = enc.finish().unwrap();
                            for part in gz.chunks(64 * 1024) {
                                if tx.send(Ok(Bytes::copy_from_slice(part))).await.is_err() {
                                    break;
                                }
                            }
                        });
                        Ok(StreamingHopResponse {
                            status: 200,
                            headers: vec![
                                ("content-type".into(), "video/mp4".into()),
                                ("content-encoding".into(), "gzip".into()),
                            ],
                            body_rx: rx,
                        })
                    }
                    // Gzipped DASH manifest disguised as `video/mp4` MUST be decompressed, classified, and rejected with 502 (B3)!
                    "/gzip-disguised-dash.mp4" => {
                        let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
                        enc.write_all(b"<?xml version=\"1.0\"?><MPD><Period/></MPD>").unwrap();
                        let gz = enc.finish().unwrap();
                        let _ = tx.send(Ok(Bytes::from(gz))).await;
                        Ok(StreamingHopResponse {
                            status: 200,
                            headers: vec![
                                ("content-type".into(), "video/mp4".into()),
                                ("content-encoding".into(), "gzip".into()),
                            ],
                            body_rx: rx,
                        })
                    }
                    // Multi-header `Content-Encoding: identity` followed by `Content-Encoding: gzip` disguised as video/mp4 (B3)
                    "/identity-then-gzip-dash.mp4" => {
                        let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
                        enc.write_all(b"<?xml version=\"1.0\"?><MPD><Period/></MPD>").unwrap();
                        let gz = enc.finish().unwrap();
                        let _ = tx.send(Ok(Bytes::from(gz))).await;
                        Ok(StreamingHopResponse {
                            status: 200,
                            headers: vec![
                                ("content-type".into(), "video/mp4".into()),
                                ("content-encoding".into(), "identity".into()),
                                ("content-encoding".into(), "gzip".into()),
                            ],
                            body_rx: rx,
                        })
                    }
                    // Stacked multi-layer `Content-Encoding: gzip, deflate` MUST be rejected with 502 (B3)
                    "/stacked-encoding.mp4" => {
                        let _ = tx.send(Ok(Bytes::from_static(b"stacked"))).await;
                        Ok(StreamingHopResponse {
                            status: 200,
                            headers: vec![
                                ("content-type".into(), "video/mp4".into()),
                                ("content-encoding".into(), "gzip, deflate".into()),
                            ],
                            body_rx: rx,
                        })
                    }
                    // Unknown uninspectable Content-Encoding (`br`) MUST be rejected with 502 (B3)
                    "/br-video.mp4" => {
                        let _ = tx.send(Ok(Bytes::from_static(b"opaque-br-bytes"))).await;
                        Ok(StreamingHopResponse {
                            status: 200,
                            headers: vec![
                                ("content-type".into(), "video/mp4".into()),
                                ("content-encoding".into(), "br".into()),
                            ],
                            body_rx: rx,
                        })
                    }
                    _ => Ok(StreamingHopResponse {
                        status: 404,
                        headers: Vec::new(),
                        body_rx: rx,
                    }),
                }
            })
        }
    }

    async fn raw_get(port: u16, path: &str) -> (String, Vec<u8>) {
        let mut s = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
        s.write_all(req.as_bytes()).await.unwrap();
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).await.unwrap();
        let split = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&buf[..split]).to_string();
        let raw_body = &buf[split + 4..];
        let body = if head.to_ascii_lowercase().contains("transfer-encoding: chunked") {
            let mut decoded = Vec::new();
            let mut pos = 0;
            while pos < raw_body.len() {
                let crlf = raw_body[pos..]
                    .windows(2)
                    .position(|w| w == b"\r\n")
                    .unwrap();
                let sz_str = std::str::from_utf8(&raw_body[pos..pos + crlf]).unwrap().trim();
                let sz = usize::from_str_radix(sz_str, 16).unwrap();
                pos += crlf + 2;
                if sz == 0 {
                    break;
                }
                decoded.extend_from_slice(&raw_body[pos..pos + sz]);
                pos += sz + 2;
            }
            decoded
        } else {
            raw_body.to_vec()
        };
        (head, body)
    }

    let net = Arc::new(RexNetService::with_transport(Arc::new(Round2Transport)));
    let proxy = PluginMediaProxy::new(net);

    // 1. Split-chunk HLS with UNQUOTED URI= must be detected & rewritten into quoted loopback URI (B3)
    let (_, split_url) = proxy
        .mint_lease("https://cdn.example.com/split.m3u8", &BTreeMap::new(), 0)
        .await
        .unwrap();
    let port = proxy.port().unwrap();
    let (h_split, b_split) = raw_get(port, Url::parse(&split_url).unwrap().path()).await;
    assert!(h_split.starts_with("HTTP/1.1 200"));
    let body_str = String::from_utf8_lossy(&b_split);
    assert!(
        body_str.contains(&format!("URI=\"http://127.0.0.1:{port}/v1/p/")),
        "Unquoted URI= must be rewritten to quoted loopback proxy URI: {body_str}"
    );
    assert!(!body_str.contains("https://cdn.example.com/k.bin"));

    // 2. Split-chunk DASH, escaped URL, partial fail, gzipped DASH disguised as video/mp4, and uninspectable `br` -> all 502 (B3)
    for target in [
        "https://cdn.example.com/split-dash",
        "https://cdn.example.com/escaped.m3u8",
        "https://cdn.example.com/partial-fail.m3u8",
        "https://cdn.example.com/gzip-disguised-dash.mp4",
        "https://cdn.example.com/identity-then-gzip-dash.mp4",
        "https://cdn.example.com/stacked-encoding.mp4",
        "https://cdn.example.com/br-video.mp4",
    ] {
        let (_, u) = proxy.mint_lease(target, &BTreeMap::new(), 0).await.unwrap();
        let (h, _) = raw_get(port, Url::parse(&u).unwrap().path()).await;
        assert!(h.starts_with("HTTP/1.1 502"), "Expected 502 for {target}, got: {h}");
    }

    // 3. Real gzipped `video/mp4` > 2 MiB is streaming-decompressed, classified as binary, and streamed without Content-Encoding (B3, H1)
    let (_, gz_url) = proxy
        .mint_lease("https://cdn.example.com/gzip-video.mp4", &BTreeMap::new(), 0)
        .await
        .unwrap();
    let (h_gz, b_gz) = raw_get(port, Url::parse(&gz_url).unwrap().path()).await;
    assert!(h_gz.starts_with("HTTP/1.1 200"));
    assert!(!h_gz.to_ascii_lowercase().contains("content-encoding:"));
    assert_eq!(b_gz.len(), 3 * 1024 * 1024);
    proxy.shutdown();

    // 4. H2 (cover/backdrop/nested extra + exception redaction), H7 (early throw trailing microtask), M5 (cookie invalidates cache + clean stream short cache)
    let dir = TempDir::new("remediation-r2");
    let hits = Arc::new(AtomicUsize::new(0));
    let hc = hits.clone();
    let transport = MockTransport::new(move |req| {
        hc.fetch_add(1, Ordering::SeqCst);
        if req.url.path() == "/setcookie" {
            return Ok(SingleHopResponse {
                status: 200,
                headers: vec![("set-cookie".into(), "s=1; Path=/".into())],
                body: br#"{"ok":true}"#.to_vec(),
            });
        }
        json_resp(200, json!({ "n": hc.load(Ordering::SeqCst) }))
    });
    let (db, _secrets, hub) = make_test_hub(&dir, transport, VmBudgets::default());

    let script = r#"
WidgetMetadata = {
  id: "test.r2",
  title: "R2",
  version: "1.0.0",
  requiredVersion: "0.0.1",
  modules: [
    { id: "cover", title: "Cover", functionName: "coverLeak", cacheDuration: 3600 },
    { id: "throwSecret", title: "Throw", functionName: "throwSecret" },
    { id: "throwDirty", title: "ThrowDirty", functionName: "throwDirty" },
    { id: "counter", title: "Counter", functionName: "getCounter" },
    { id: "cached", title: "Cached", functionName: "cachedList", cacheDuration: 3600 },
    { id: "setCookie", title: "SetCookie", functionName: "setCookie" },
    { id: "stream", title: "Stream", type: "stream", functionName: "loadResource", cacheDuration: 60 }
  ]
};
var vmRunCount = 0;
function coverLeak() {
  return [{
    id: "1", type: "custom", title: "Art",
    coverUrl: "https://img.example.com/c.jpg?token=cover_sec_111",
    backdropPaths: ["https://img.example.com/b.jpg?api_key=bd_sec_222"],
    peoples: [{ title: "Actor", avatar: "https://img.example.com/a.jpg?token=avatar_sec_444" }],
    trailers: [{ videoUrl: "https://cdn.example.com/t.mp4?sig=trv_sec_555", coverUrl: "https://img.example.com/tc.jpg?token=trc_sec_666" }],
    trailerUrls: ["https://cdn.example.com/tu.mp4?api_key=tru_sec_777"],
    nestedMeta: { preview: "https://cdn.example.com/p.mp4?sig=nested_sec_333", headers: { Authorization: "Bearer nested_hdr" } }
  }];
}
function throwSecret() {
  throw new Error("Boom https://[2001:db8::1]:8443/v?token=ipv6_sec_111 https://example.com/中文?token=utf8_sec_000 Authorization: Bearer exc_secret_999 http://127.0.0.1:4321/v1/p/tok_exc_888/a.m3u8");
}
function throwDirty() {
  vmRunCount++;
  function spin() { Promise.resolve().then(spin); }
  Promise.resolve().then(spin);
  throw new Error("early sync throw");
}
function getCounter() {
  vmRunCount++;
  return [{ id: "c", type: "custom", title: "vm=" + vmRunCount }];
}
async function cachedList() {
  var r = await Widget.http.get("https://api.example.com/cached");
  return [{ id: String(r.data.n), type: "custom", title: "n=" + r.data.n }];
}
async function setCookie() {
  await Widget.http.get("https://api.example.com/setcookie");
  return [{ id: "ck", type: "custom", title: "ck" }];
}
async function loadResource() {
  var r = await Widget.http.get("https://stream.example.com/res");
  return [{ name: "Clean " + r.data.n, url: "https://cdn.example.com/clean.m3u8" }];
}
"#;
    let m = hub.import_local_source_text("r2.js", script).await.unwrap();

    // H2: cover_url, backdrop_paths, peoples[].avatar, trailers, trailer_urls, and nested extra redacted
    let items = hub
        .invoke_list(&m.install_id, "cover", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    let all_json = serde_json::to_string(&items[0]).unwrap();
    for secret in [
        "cover_sec_111",
        "bd_sec_222",
        "nested_sec_333",
        "nested_hdr",
        "avatar_sec_444",
        "trv_sec_555",
        "trc_sec_666",
        "tru_sec_777",
    ] {
        assert!(!all_json.contains(secret), "Secret {secret} leaked in MediaItem IPC: {all_json}");
    }

    // H2: script exception with IPv6 bracket host & non-ASCII UTF-8 URL sanitized cleanly without panic
    let exc = hub
        .invoke_list(&m.install_id, "throwSecret", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap_err();
    assert!(!exc.message.contains("ipv6_sec_111"), "IPv6 URL query secret leaked: {}", exc.message);
    assert!(!exc.message.contains("utf8_sec_000"), "UTF-8 URL secret leaked: {}", exc.message);
    assert!(!exc.message.contains("exc_secret_999"), "Secret leaked in exception: {}", exc.message);
    assert!(!exc.message.contains("tok_exc_888"), "Proxy token leaked in exception: {}", exc.message);

    // H7: early sync throw with trailing microtask loop recycles VM so `vmRunCount` resets to 1
    assert!(hub
        .invoke_list(&m.install_id, "throwDirty", HashMap::new(), None, CancellationToken::new())
        .await
        .is_err());
    let cnt = hub
        .invoke_list(&m.install_id, "counter", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(cnt[0].title.as_deref(), Some("vm=1"));

    // M5: clean stream resolution hits short TTL cache before cookies are set
    let h0 = hits.load(Ordering::SeqCst);
    let (st1, _) = hub
        .invoke_stream(&m.install_id, HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    let (st2, _) = hub
        .invoke_stream(&m.install_id, HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(st1[0].name, st2[0].name);
    assert_eq!(hits.load(Ordering::SeqCst), h0 + 1);

    // M5: pre-cookie cached list is NOT served after cookie jar mutates (`jar_rev` > 0)
    let c1 = hub
        .invoke_list(&m.install_id, "cached", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    let c2 = hub
        .invoke_list(&m.install_id, "cached", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(c1[0].id, c2[0].id);
    let _ = hub
        .invoke_list(&m.install_id, "setCookie", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    let c3 = hub
        .invoke_list(&m.install_id, "cached", HashMap::new(), None, CancellationToken::new())
        .await
        .unwrap();
    assert_ne!(c3[0].id, c1[0].id, "Pre-cookie disk cache must NOT be served after Cookie Jar mutates");

    // M2: ZIP LFH vs CD bit-3 flag mismatch rejected
    let mut flag_tampered = build_test_zip(&[("good.srt", b"hello", false, None)]);
    flag_tampered[6] |= 0x08; // set bit 3 in LFH flags only while CD bit 3 remains 0
    let parsed_flag = BoundedZipArchive::parse(flag_tampered).unwrap();
    let flag_err = parsed_flag.resolve_and_extract("good.srt").unwrap_err();
    assert_eq!(flag_err.code, "rexscript.subtitle.invalidArchiveSelection");
    assert!(flag_err.message.contains("data-descriptor flag"));

    hub.shutdown().await;
    db.close().await;
}

#[tokio::test]
async fn secure_download_rejects_anonymous_downgrade_after_https_redirect() {
    let transport = MockTransport::new(|request| {
        let location = match request.url.path() {
            "/initial" => "https://cdn.example.com/next",
            "/next" => "http://cdn.example.com/cleartext",
            _ => panic!("Unexpected request to {}", request.url),
        };
        Ok(SingleHopResponse {
            status: 302,
            headers: vec![("location".into(), location.into())],
            body: Vec::new(),
        })
    });
    let net = RexNetService::with_transport(transport.clone());
    let err = net
        .fetch_controlled_bytes(
            "https://a.example.com/initial",
            &BTreeMap::new(),
            Duration::from_secs(3),
            1024,
            true,
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(err.code, "rexscript.http.blockedTarget");
    assert_eq!(transport.call_count(), 2);
}

#[tokio::test]
async fn external_image_cache_rejects_nonraster_or_mismatched_responses_before_writing() {
    let transport = MockTransport::new(|request| match request.url.path() {
        "/wrong-type" => text_resp(200, "application/octet-stream", b"GIF89a"),
        "/wrong-bytes" => text_resp(200, "image/png", b"<svg xmlns='https://example.com'/>"),
        "/svg" => text_resp(200, "image/svg+xml", b"<svg/>"),
        "/poster" => text_resp(200, "image/gif", b"GIF89a-fixture"),
        _ => panic!("Unexpected request to {}", request.url),
    });
    let net = RexNetService::with_transport(transport.clone());
    let temp = TempDir::new("external-raster");
    let db = Db::open_in_dir(&temp.0).unwrap();
    let images = crate::drivemby::media_client::ImageProxyService::new(db.clone());
    for path in ["wrong-type", "wrong-bytes", "svg"] {
        let error = images
            .get_or_fetch_external(&net, &format!("https://media.example.com/{path}"))
            .await
            .unwrap_err();
        assert_eq!(error.code, "drivemby.imageBlockedType");
    }
    assert!(std::fs::read_dir(db.data_dir().join("image-cache"))
        .unwrap()
        .next()
        .is_none());

    let url = "https://media.example.com/poster";
    assert_eq!(
        images.get_or_fetch_external(&net, url).await.unwrap().1,
        "image/gif"
    );
    assert_eq!(
        images.get_or_fetch_external(&net, url).await.unwrap().0,
        b"GIF89a-fixture"
    );
    assert_eq!(transport.call_count(), 4);
    db.close().await;
}
