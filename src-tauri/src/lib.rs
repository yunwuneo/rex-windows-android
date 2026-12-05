pub mod drivemby;
pub mod error;
pub mod player;
pub mod rexscript;
pub mod skip;
pub mod sources;
pub mod storage;
pub mod workspace;

use tauri::{AppHandle, Manager, WindowEvent};
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;

use crate::drivemby::media_client::validate_emby_path_segment;
use crate::drivemby::sync::SyncOutboxWorker;
use crate::drivemby::{parse_rex_img_uri, DrivembyImageProxy, DrivembyRegistry};
use crate::error::{require_window_label, AppError, AppResult};
use crate::player::coordinator::PlaybackCoordinator;
use crate::player::PlayerState;
use crate::rexscript::manager::ScriptEngineHub;
use crate::sources::proxy::LoopbackProxy;
use crate::sources::smb::SmbSessionManager;
use crate::storage::db::Db;
use crate::storage::secrets::SecretStore;
use crate::workspace::cache::CacheMaintenanceLock;
use crate::workspace::environments::load_avatar_bytes_for_protocol;
use crate::workspace::window::{apply_saved_window_state, WindowGeometryManager};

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
            .ok_or_else(|| AppError::invalid_arg("Missing 'url' query parameter for rex-img ext"))?;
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

/// Focus or restore the primary `main` window.
#[tauri::command]
async fn focus_main_window(
    app: AppHandle,
    window: tauri::WebviewWindow,
) -> AppResult<()> {
    require_window_label(&window, &["main", "settings", "player"], "focus_main_window")?;
    if let Some(window) = app.get_webview_window("main") {
        window
            .show()
            .map_err(|e| AppError::non_retryable("window.showFailed", e.to_string()))?;
        window
            .unminimize()
            .map_err(|e| AppError::non_retryable("window.showFailed", e.to_string()))?;
        window
            .set_focus()
            .map_err(|e| AppError::non_retryable("window.focusFailed", e.to_string()))?;
    }
    Ok(())
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("rex_windows_lib=info,libmpv=info,tauri=info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

/// Show a native Win32 fatal error dialog when database initialization/migration fails (§1).
fn show_fatal_startup_dialog(title: &str, message: &str) {
    error!(title, message, "Fatal startup error");
    #[cfg(target_os = "windows")]
    {
        use windows::core::PCWSTR;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let mut t: Vec<u16> = title.encode_utf16().collect();
        t.push(0);
        let mut m: Vec<u16> = message.encode_utf16().collect();
        m.push(0);
        unsafe {
            let _ = MessageBoxW(
                None,
                PCWSTR(m.as_ptr()),
                PCWSTR(t.as_ptr()),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

fn allowed_rex_img_cors_origin(origin: &str) -> bool {
    let normalized = origin.trim();
    if matches!(
        normalized,
        "http://tauri.localhost" | "https://tauri.localhost" | "tauri://localhost"
    ) {
        return true;
    }
    #[cfg(debug_assertions)]
    if matches!(normalized, "http://localhost:1420" | "http://127.0.0.1:1420") {
        return true;
    }
    false
}

fn sanitize_image_content_type(raw: &str) -> String {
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

fn apply_rex_img_cors_headers(
    mut builder: http::response::Builder,
    cors_origin: Option<&str>,
) -> http::response::Builder {
    if let Some(origin) = cors_origin {
        if allowed_rex_img_cors_origin(origin) {
            builder = builder
                .header("access-control-allow-origin", origin)
                .header("vary", "Origin");
        }
    }
    builder
}

fn build_error_img_response(
    status: http::StatusCode,
    msg: &str,
    cors_origin: Option<&str>,
) -> http::Response<Vec<u8>> {
    apply_rex_img_cors_headers(
        http::Response::builder()
            .status(status)
            .header("content-type", "text/plain; charset=utf-8")
            .header("x-content-type-options", "nosniff"),
        cors_origin,
    )
    .body(msg.as_bytes().to_vec())
    .unwrap_or_else(|_| http::Response::new(Vec::new()))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_tracing();

    let app = tauri::Builder::default()
        .manage(PlayerState::default())
        .register_asynchronous_uri_scheme_protocol("rex-img", |ctx, request, responder| {
            let app_handle = ctx.app_handle().clone();
            let method = request.method().clone();
            let uri_str = request.uri().to_string();
            let cors_origin = request
                .headers()
                .get(http::header::ORIGIN)
                .and_then(|v| v.to_str().ok())
                .map(ToString::to_string);

            tauri::async_runtime::spawn(async move {
                let cors_ref = cors_origin.as_deref();
                if method != http::Method::GET {
                    responder.respond(build_error_img_response(
                        http::StatusCode::METHOD_NOT_ALLOWED,
                        "Method Not Allowed",
                        cors_ref,
                    ));
                    return;
                }
                let route = match parse_rex_img_route(&uri_str) {
                    Ok(r) => r,
                    Err(err) => {
                        responder.respond(build_error_img_response(
                            http::StatusCode::BAD_REQUEST,
                            &err.message,
                            cors_ref,
                        ));
                        return;
                    }
                };

                match route {
                    RexImgRoute::Avatar { env_id, version } => {
                        let Some(db) = app_handle.try_state::<Db>() else {
                            responder.respond(build_error_img_response(
                                http::StatusCode::SERVICE_UNAVAILABLE,
                                "Database unavailable",
                                cors_ref,
                            ));
                            return;
                        };
                        match load_avatar_bytes_for_protocol(&db, &env_id).await {
                            Ok((bytes, content_type)) => {
                                let cache_hdr = if version.is_some() {
                                    "private, max-age=31536000, immutable"
                                } else {
                                    "private, max-age=60"
                                };
                                let safe_ct = sanitize_image_content_type(content_type);
                                let resp = apply_rex_img_cors_headers(
                                    http::Response::builder()
                                        .status(http::StatusCode::OK)
                                        .header("content-type", safe_ct)
                                        .header("cache-control", cache_hdr)
                                        .header("x-content-type-options", "nosniff"),
                                    cors_ref,
                                )
                                .body(bytes)
                                .unwrap_or_else(|_| http::Response::new(Vec::new()));
                                responder.respond(resp);
                            }
                            Err(err) => {
                                responder.respond(build_error_img_response(
                                    http::StatusCode::NOT_FOUND,
                                    &err.message,
                                    cors_ref,
                                ));
                            }
                        }
                    }
                    RexImgRoute::External { url } => {
                        let (Some(hub), Some(img_proxy)) = (
                            app_handle.try_state::<ScriptEngineHub>(),
                            app_handle.try_state::<DrivembyImageProxy>(),
                        ) else {
                            responder.respond(build_error_img_response(
                                http::StatusCode::SERVICE_UNAVAILABLE,
                                "External image proxy unavailable",
                                cors_ref,
                            ));
                            return;
                        };
                        match img_proxy.get_or_fetch_external(hub.net(), &url).await {
                            Ok((bytes, content_type)) => {
                                let safe_ct = sanitize_image_content_type(&content_type);
                                let resp = apply_rex_img_cors_headers(
                                    http::Response::builder()
                                        .status(http::StatusCode::OK)
                                        .header("content-type", safe_ct)
                                        .header("cache-control", "private, max-age=86400")
                                        .header("x-content-type-options", "nosniff"),
                                    cors_ref,
                                )
                                .body(bytes)
                                .unwrap_or_else(|_| http::Response::new(Vec::new()));
                                responder.respond(resp);
                            }
                            Err(err) => {
                                let status = if err.code == "rexscript.http.blockedTarget"
                                    || err.code == "drivemby.imageBlockedType"
                                {
                                    http::StatusCode::FORBIDDEN
                                } else {
                                    http::StatusCode::BAD_GATEWAY
                                };
                                responder.respond(build_error_img_response(
                                    status,
                                    &err.message,
                                    cors_ref,
                                ));
                            }
                        }
                    }
                    route @ (RexImgRoute::Catalog { .. } | RexImgRoute::Trickplay { .. }) => {
                        let catalog_id = match &route {
                            RexImgRoute::Catalog { catalog_id, .. } | RexImgRoute::Trickplay { catalog_id, .. } => catalog_id,
                            _ => unreachable!(),
                        };
                        let (Some(registry), Some(img_proxy)) = (
                            app_handle.try_state::<DrivembyRegistry>(),
                            app_handle.try_state::<DrivembyImageProxy>(),
                        ) else {
                            responder.respond(build_error_img_response(
                                http::StatusCode::SERVICE_UNAVAILABLE,
                                "Image proxy unavailable",
                                cors_ref,
                            ));
                            return;
                        };

                        let session = match registry.get_or_load_session(catalog_id).await {
                            Ok(Some(s)) => s,
                            Ok(None) => {
                                responder.respond(build_error_img_response(
                                    http::StatusCode::NOT_FOUND,
                                    "Catalog not found",
                                    cors_ref,
                                ));
                                return;
                            }
                            Err(err) => {
                                responder.respond(build_error_img_response(
                                    http::StatusCode::BAD_GATEWAY,
                                    &err.message,
                                    cors_ref,
                                ));
                                return;
                            }
                        };

                        let (fetch, immutable) = match route {
                            RexImgRoute::Catalog { item_id, image_type, index, tag, .. } => (
                                img_proxy.get_or_fetch(&session, &item_id, &image_type, index, tag.as_deref()).await,
                                tag.is_some(),
                            ),
                            RexImgRoute::Trickplay { item_id, width, tile_index, media_source_id, .. } => (
                                img_proxy.get_or_fetch_trickplay(&session, &item_id, width, tile_index, media_source_id.as_deref()).await,
                                false,
                            ),
                            _ => unreachable!(),
                        };
                        match fetch {
                            Ok((bytes, content_type)) => {
                                let cache_hdr = if immutable {
                                    "private, max-age=31536000, immutable"
                                } else {
                                    "private, max-age=600"
                                };
                                let safe_ct = sanitize_image_content_type(&content_type);
                                let resp = apply_rex_img_cors_headers(
                                    http::Response::builder()
                                        .status(http::StatusCode::OK)
                                        .header("content-type", safe_ct)
                                        .header("cache-control", cache_hdr)
                                        .header("x-content-type-options", "nosniff"),
                                    cors_ref,
                                )
                                .body(bytes)
                                .unwrap_or_else(|_| http::Response::new(Vec::new()));
                                responder.respond(resp);
                            }
                            Err(err) => {
                                responder.respond(build_error_img_response(
                                    http::StatusCode::NOT_FOUND,
                                    &err.message,
                                    cors_ref,
                                ));
                            }
                        }
                    }
                }
            });
        })
        .setup(|app| {
            // 1. Synchronously open & migrate `rex.db` + `cache.db` in `%LOCALAPPDATA%` (§1, §2).
            let data_dir = match app.path().app_local_data_dir() {
                Ok(dir) => dir,
                Err(err) => {
                    let msg = format!("Failed to resolve local application data directory: {err}");
                    show_fatal_startup_dialog("Rex for Windows - Startup Error", &msg);
                    return Err(msg.into());
                }
            };

            let db = match Db::open_in_dir(&data_dir) {
                Ok(db) => db,
                Err(err) => {
                    show_fatal_startup_dialog(
                        "Rex for Windows - Database Initialization Failed",
                        &err.message,
                    );
                    return Err(err.message.into());
                }
            };

            let secrets = SecretStore::new(db.clone());
            let registry = match DrivembyRegistry::new(
                db.clone(),
                secrets.clone(),
                Some(app.handle().clone()),
            ) {
                Ok(r) => r,
                Err(err) => {
                    show_fatal_startup_dialog(
                        "Rex for Windows - Network Initialization Failed",
                        &err.message,
                    );
                    return Err(err.message.into());
                }
            };
            let image_proxy = DrivembyImageProxy::new(db.clone());
            let smb_sessions = SmbSessionManager::new();
            let loopback_proxy = LoopbackProxy::new();
            let sync_worker = SyncOutboxWorker::new(
                db.clone(),
                registry.clone(),
                Some(app.handle().clone()),
            );
            sync_worker.start();

            let coordinator = PlaybackCoordinator::start(
                app.handle().clone(),
                db.clone(),
                secrets.clone(),
                registry.clone(),
                smb_sessions.clone(),
                loopback_proxy.clone(),
                sync_worker.clone(),
            );

            let rexscript_hub = match ScriptEngineHub::new(db.clone(), secrets.clone()) {
                Ok(h) => h,
                Err(err) => {
                    show_fatal_startup_dialog(
                        "Rex for Windows - RexScript Engine Initialization Failed",
                        &err.message,
                    );
                    return Err(err.message.into());
                }
            };

            let cache_lock = CacheMaintenanceLock::new();
            let window_geom = WindowGeometryManager::new(db.clone());

            app.manage(db.clone());
            app.manage(secrets.clone());
            app.manage(registry);
            app.manage(image_proxy);
            app.manage(smb_sessions);
            app.manage(loopback_proxy);
            app.manage(sync_worker);
            app.manage(coordinator);
            app.manage(rexscript_hub.clone());
            app.manage(cache_lock);
            app.manage(window_geom.clone());

            // Finish bootstrap defaults, orphan collection & RexScript recovery before showing windows.
            tauri::async_runtime::block_on(async {
                if let Err(err) = db.ensure_bootstrap_defaults().await {
                    warn!(error = %err, "Startup bootstrap defaults warning");
                }
                if let Err(err) = rexscript_hub.startup_hydrate_and_recover().await {
                    warn!(error = %err, "RexScript startup recovery warning");
                }
                match db.collect_referenced_secret_refs().await {
                    Ok(live_refs) => {
                        if let Err(err) = secrets.cleanup_orphans(&live_refs).await {
                            warn!(error = %err, "Startup secret orphan GC failed");
                        }
                    }
                    Err(err) => warn!(error = %err, "Failed collecting live secret refs for GC"),
                }
            });

            if let Some(main_win) = app.get_webview_window("main") {
                tauri::async_runtime::block_on(apply_saved_window_state(&db, &main_win));
                let app_handle = app.handle().clone();
                let main_win_clone = main_win.clone();
                let geom_for_main = window_geom;
                main_win.on_window_event(move |event| match event {
                    WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                        geom_for_main.record_window_geometry(&main_win_clone);
                    }
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        let g = geom_for_main.clone();
                        let state = app_handle.state::<PlayerState>();
                        if state.is_player_visible() {
                            info!("Main window close requested while player is visible; hiding main window");
                            tauri::async_runtime::spawn(async move {
                                g.flush_window("main").await;
                            });
                            let _ = main_win_clone.hide();
                        } else {
                            let app_for_exit = app_handle.clone();
                            tauri::async_runtime::spawn(async move {
                                g.flush_all().await;
                                let state = app_for_exit.state::<PlayerState>();
                                state.shutdown_and_exit(app_for_exit.clone()).await;
                            });
                        }
                    }
                    _ => {}
                });
                let _ = main_win.show();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            workspace::window::open_settings_window,
            focus_main_window,
            // Phase 0 compatible player_* commands
            player::player_attach,
            player::player_overlay_ready,
            player::player_open_window,
            player::player_close_window,
            player::player_toggle_pause,
            player::player_seek,
            player::player_set_volume,
            player::player_set_rate,
            player::player_toggle_fullscreen,
            player::player_set_topmost,
            player::player_get_status,
            player::tuning::player_set_tracks,
            player::tuning::player_set_audio_delay,
            player::tuning::player_set_sub_delay,
            player::tuning::player_apply_subtitle_style,
            player::tuning::player_set_video_tuning,
            player::tuning::player_capture_screenshot,
            player::local_media::player_pick_and_add_subtitle,
            player::local_media::player_import_local_danmu,
            player::coordinator::session::player_get_session_context,
            player::coordinator::session::player_list_season_episodes,
            player::coordinator::session::player_switch_source,
            player::coordinator::session::player_switch_episode,
            player::coordinator::session::player_retry_current,
            player::coordinator::segments::player_skip_list,
            player::coordinator::segments::player_skip_upsert_manual,
            player::coordinator::segments::player_skip_delete_manual,
            rexscript::player_list_media_modules,
            storage::player_update_preference,
            storage::player_update_preferences,
            // Phase 1 PlaybackCoordinator commands (B1)
            player::coordinator::playback_start_item,
            player::coordinator::playback_open_local,
            // Phase 1 typed settings commands (§2.3)
            storage::settings_get,
            storage::settings_get_all,
            storage::settings_set,
            // Phase 1 SMB share commands (§6)
            sources::smb_share_list,
            sources::smb_share_upsert,
            sources::smb_share_delete,
            sources::smb_share_test,
            // Phase 1 Drivemby Emby-compatible commands (§4)
            drivemby::drivemby_probe,
            drivemby::drivemby_catalog_list,
            drivemby::drivemby_login,
            drivemby::drivemby_update_password,
            drivemby::drivemby_update_catalog_meta,
            drivemby::drivemby_logout,
            drivemby::drivemby_catalog_delete,
            drivemby::drivemby_get_views,
            drivemby::drivemby_get_items,
            drivemby::drivemby_get_item,
            drivemby::drivemby_get_latest,
            drivemby::drivemby_get_seasons,
            drivemby::drivemby_get_episodes,
            drivemby::drivemby_get_next_up,
            drivemby::drivemby_get_resume,
            drivemby::drivemby_hide_from_resume,
            drivemby::drivemby_set_favorite,
            drivemby::drivemby_set_played,
            drivemby::drivemby_set_watchlist,
            drivemby::drivemby_get_watchlist,
            drivemby::drivemby_get_playback_history,
            drivemby::drivemby_delete_playback_history,
            drivemby::drivemby_clear_playback_history,
            drivemby::drivemby_get_playback_info,
            // Phase 3 RexScript v0.0.6 commands (B9)
            rexscript::rexscript_list_modules,
            rexscript::rexscript_list_sources,
            rexscript::rexscript_import_local,
            rexscript::rexscript_import_url,
            rexscript::rexscript_import_source,
            rexscript::rexscript_refresh_source,
            rexscript::rexscript_remove_source,
            rexscript::rexscript_update_module,
            rexscript::rexscript_rollback_module,
            rexscript::rexscript_set_module_enabled,
            rexscript::rexscript_uninstall_module,
            rexscript::rexscript_get_module_params,
            rexscript::rexscript_set_module_params,
            rexscript::rexscript_clear_caches,
            rexscript::rexscript_get_tmdb_config,
            rexscript::rexscript_set_tmdb_config,
            rexscript::rexscript_test_invoke,
            rexscript::rexscript_list,
            rexscript::rexscript_search,
            rexscript::rexscript_detail,
            rexscript::rexscript_resolve_stream,
            rexscript::playback_start_module,
            rexscript::rexscript_search_danmu,
            rexscript::rexscript_get_danmu_detail,
            rexscript::rexscript_get_danmu_comments,
            rexscript::rexscript_list_subtitles,
            rexscript::rexscript_apply_subtitle,
            // Phase 4 Window, About & Settings batch/reset
            workspace::window::window_get_state,
            workspace::window::window_save_settings_pane,
            workspace::app_get_about_info,
            storage::settings_set_batch,
            storage::settings_reset_group,
            // Phase 4 Sensitive service configs
            workspace::service_config::service_config_list,
            workspace::service_config::service_config_get,
            workspace::service_config::service_config_upsert,
            workspace::service_config::service_config_delete,
            workspace::service_config::service_config_test,
            // Phase 4 Viewing environments & Home boards
            workspace::environments::environment_list,
            workspace::environments::environment_create,
            workspace::environments::environment_update,
            workspace::environments::environment_delete,
            workspace::environments::environment_set_active,
            workspace::environments::environment_reorder,
            workspace::environments::environment_pick_custom_avatar,
            workspace::environments::environment_save_route,
            workspace::boards::board_list,
            workspace::boards::board_create,
            workspace::boards::board_update,
            workspace::boards::board_detach_subscription,
            workspace::boards::board_delete,
            workspace::boards::board_reorder,
            workspace::boards::board_duplicate,
            workspace::boards::board_export,
            workspace::boards::board_import_json,
            workspace::boards::board_subscribe_url,
            workspace::boards::board_sync_subscribed,
            // Phase 4 Search history, Subscriptions, Reminders, Downloads, Feedback, Backup
            workspace::watch::search_history_list,
            workspace::watch::search_history_add,
            workspace::watch::search_history_delete,
            workspace::watch::search_history_clear,
            workspace::watch::subscription_list,
            workspace::watch::subscription_upsert,
            workspace::watch::subscription_delete,
            workspace::watch::reminder_list,
            workspace::watch::reminder_upsert,
            workspace::watch::reminder_dismiss,
            workspace::watch::download_list,
            workspace::watch::download_delete,
            workspace::watch::feedback_list,
            workspace::watch::feedback_create,
            workspace::watch::feedback_delete,
            workspace::watch::config_backup_export,
            workspace::watch::config_backup_import,
            // Phase 4 Local folders & Raw files browser
            sources::raw_files::local_folder_list,
            sources::raw_files::local_folder_pick_and_add,
            sources::raw_files::local_folder_remove,
            sources::raw_files::raw_files_list,
            sources::raw_files::playback_start_raw_file,
            // Phase 4 Cache stats & clearing
            workspace::cache::cache_get_stats,
            workspace::cache::cache_clear_category,
            // Phase 4 RexScript module reorder
            rexscript::rexscript_reorder_modules,
            // Phase 4 Drivemby incremental queries
            drivemby::drivemby_get_similar,
            drivemby::drivemby_get_person_detail,
            drivemby::drivemby_get_person_items,
            drivemby::drivemby_get_upcoming,
            drivemby::drivemby_get_genres,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Rex for Windows");

    app.run(|app_handle, event| {
        if let tauri::RunEvent::ExitRequested { api, .. } = event {
            let state = app_handle.state::<PlayerState>();
            if !state.is_shutting_down() {
                api.prevent_exit();
                let app_for_exit = app_handle.clone();
                tauri::async_runtime::spawn(async move {
                    let state = app_for_exit.state::<PlayerState>();
                    state.shutdown_and_exit(app_for_exit.clone()).await;
                });
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rex_img_cors_allows_only_local_tauri_origins() {
        assert!(allowed_rex_img_cors_origin("http://tauri.localhost"));
        assert!(allowed_rex_img_cors_origin("https://tauri.localhost"));
        assert!(allowed_rex_img_cors_origin("tauri://localhost"));
        #[cfg(debug_assertions)]
        {
            assert!(allowed_rex_img_cors_origin("http://localhost:1420"));
            assert!(allowed_rex_img_cors_origin("http://127.0.0.1:1420"));
        }
        assert!(!allowed_rex_img_cors_origin("*"));
        assert!(!allowed_rex_img_cors_origin("https://evil.example"));
        assert!(!allowed_rex_img_cors_origin("http://tauri.localhost.evil.example"));
        assert!(!allowed_rex_img_cors_origin("null"));
    }

    #[test]
    fn rex_img_cors_headers_only_echo_allowed_origin() {
        let ok_resp = apply_rex_img_cors_headers(
            http::Response::builder().status(http::StatusCode::OK),
            Some("http://tauri.localhost"),
        )
        .body(Vec::<u8>::new())
        .unwrap();
        assert_eq!(
            ok_resp
                .headers()
                .get("access-control-allow-origin")
                .and_then(|v| v.to_str().ok()),
            Some("http://tauri.localhost")
        );
        assert_eq!(
            ok_resp
                .headers()
                .get("vary")
                .and_then(|v| v.to_str().ok()),
            Some("Origin")
        );

        let blocked_resp = apply_rex_img_cors_headers(
            http::Response::builder().status(http::StatusCode::OK),
            Some("https://attacker.invalid"),
        )
        .body(Vec::<u8>::new())
        .unwrap();
        assert!(blocked_resp
            .headers()
            .get("access-control-allow-origin")
            .is_none());
    }

    #[test]
    fn sanitize_image_content_type_rejects_non_image_or_malformed_headers() {
        for allowed in [
            "image/jpeg",
            "image/png",
            "image/webp",
            "image/gif",
            "image/avif",
            "image/bmp",
            "image/x-icon",
        ] {
            assert_eq!(sanitize_image_content_type(allowed), allowed);
        }
        assert_eq!(
            sanitize_image_content_type("image/png; charset=binary"),
            "image/png; charset=binary"
        );
        // Active SVG content must be rejected and fall back to image/jpeg (M1).
        assert_eq!(sanitize_image_content_type("image/svg+xml"), "image/jpeg");
        assert_eq!(
            sanitize_image_content_type("image/svg+xml; charset=utf-8"),
            "image/jpeg"
        );
        assert_eq!(sanitize_image_content_type("text/html"), "image/jpeg");
        assert_eq!(
            sanitize_image_content_type("image/png\r\nX-Injected: 1"),
            "image/jpeg"
        );
    }
}

#[cfg(test)]
#[test]
fn thumbnail_routes_validate_tile_bounds_and_identifiers() {
    assert!(matches!(
        parse_rex_img_route("https://rex-img.localhost/trickplay/cat/item/320/7?msid=source"),
        Ok(RexImgRoute::Trickplay {
            width: 320,
            tile_index: 7,
            ..
        })
    ));
    assert!(matches!(
        parse_rex_img_route("rex-img://localhost/cat/item/Chapter/2?tag=abc"),
        Ok(RexImgRoute::Catalog { image_type, index: 2, .. }) if image_type == "Chapter"
    ));
    for path in [
        "320/10001",
        "63/0",
        "1921/0",
        "320/0?msid=bad%2Fsegment",
        "320/0?unexpected=value",
    ] {
        assert!(
            parse_rex_img_route(&format!("rex-img://localhost/trickplay/cat/item/{path}")).is_err()
        );
    }
}
