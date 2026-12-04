pub mod drivemby;
pub mod error;
pub mod player;
pub mod rexscript;
pub mod skip;
pub mod sources;
pub mod storage;

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;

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

static SETTINGS_CREATING: AtomicBool = AtomicBool::new(false);

struct SettingsCreateGuard;

impl Drop for SettingsCreateGuard {
    fn drop(&mut self) {
        SETTINGS_CREATING.store(false, Ordering::SeqCst);
    }
}

/// Open or focus the dedicated singleton `settings` window (1000×720).
/// Protected by an atomic creation guard to prevent duplicate creation on rapid clicks.
#[tauri::command]
async fn open_settings_window(
    app: AppHandle,
    window: tauri::WebviewWindow,
) -> AppResult<()> {
    require_window_label(&window, &["main", "settings", "player"], "open_settings_window")?;
    if let Some(window) = app.get_webview_window("settings") {
        window
            .show()
            .map_err(|e| AppError::non_retryable("window.showFailed", e.to_string()))?;
        window
            .unminimize()
            .map_err(|e| AppError::non_retryable("window.showFailed", e.to_string()))?;
        window
            .set_focus()
            .map_err(|e| AppError::non_retryable("window.focusFailed", e.to_string()))?;
        return Ok(());
    }

    if SETTINGS_CREATING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Ok(());
    }
    let _guard = SettingsCreateGuard;

    // Re-check after acquiring the creation guard.
    if let Some(window) = app.get_webview_window("settings") {
        window
            .show()
            .map_err(|e| AppError::non_retryable("window.showFailed", e.to_string()))?;
        window
            .unminimize()
            .map_err(|e| AppError::non_retryable("window.showFailed", e.to_string()))?;
        window
            .set_focus()
            .map_err(|e| AppError::non_retryable("window.focusFailed", e.to_string()))?;
        return Ok(());
    }

    WebviewWindowBuilder::new(
        &app,
        "settings",
        WebviewUrl::App("index.html?window=settings".into()),
    )
    .title("Rex Settings")
    .inner_size(1000.0, 720.0)
    .min_inner_size(760.0, 540.0)
    .resizable(true)
    .center()
    .build()
    .map_err(|e| AppError::non_retryable("window.createFailed", e.to_string()))?;

    info!("Created settings window (1000x720)");
    Ok(())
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
                let parsed = match parse_rex_img_uri(&uri_str) {
                    Ok(p) => p,
                    Err(err) => {
                        responder.respond(build_error_img_response(
                            http::StatusCode::BAD_REQUEST,
                            &err.message,
                            cors_ref,
                        ));
                        return;
                    }
                };
                let (catalog_id, item_id, image_type, index, tag) = parsed;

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

                let session = match registry.get_or_load_session(&catalog_id).await {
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

                match img_proxy
                    .get_or_fetch(&session, &item_id, &image_type, index, tag.as_deref())
                    .await
                {
                    Ok((bytes, content_type)) => {
                        let cache_hdr = if tag.is_some() {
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

            app.manage(db.clone());
            app.manage(secrets.clone());
            app.manage(registry);
            app.manage(image_proxy);
            app.manage(smb_sessions);
            app.manage(loopback_proxy);
            app.manage(sync_worker);
            app.manage(coordinator);
            app.manage(rexscript_hub.clone());

            // Finish orphan collection & RexScript recovery before commands can run.
            tauri::async_runtime::block_on(async {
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
                let app_handle = app.handle().clone();
                let main_win_clone = main_win.clone();
                main_win.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let state = app_handle.state::<PlayerState>();
                        if state.is_player_visible() {
                            info!("Main window close requested while player is visible; hiding main window");
                            let _ = main_win_clone.hide();
                        } else {
                            let app_for_exit = app_handle.clone();
                            tauri::async_runtime::spawn(async move {
                                let state = app_for_exit.state::<PlayerState>();
                                state.shutdown_and_exit(app_for_exit.clone()).await;
                            });
                        }
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_settings_window,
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
