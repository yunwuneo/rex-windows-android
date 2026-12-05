//! RexScript v0.0.6 plugin runtime (Phase 3).
//!
//! Architecture per `docs/specs/02-rexscript-runtime.md` and `docs/reviews/phase3-arch-review.md`:
//! - `types`: Manifest parsing, semver & encryption envelope checks, tolerant typed result decoders.
//! - `bridge_js`: Classic-script `Widget.*` bridge & offline MIT Cheerio 1.2.0 IIFE bundle.
//! - `net`: DNS-pinned SSRF/egress guard, per-install CookieJar, in-flight GET coalescing,
//!   bounded `Content-Encoding`/`zlibMode`/`GB18030`/`base64Data`, and TMDB bridge.
//! - `vm`: Dedicated OS thread per active `installId` owning sync `rquickjs 0.14.0` Runtime/Context
//!   with step-by-step Promise job budgets, CPU/memory/wall-clock caps, and probe VM.
//! - `archive`: Bounded ZIP inspector & extractor for `resolveSubtitleArchive`.
//! - `media`: Controlled `127.0.0.1` plugin media/HLS proxy & subtitle materializer.
//! - `manager`: `ScriptEngineHub` managing sources, staging/promotion/rollback, VM pool, and caches.

pub mod archive;
pub mod bridge_js;
pub mod manager;
pub mod media;
pub mod net;
pub mod types;
pub mod vm;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State, WebviewWindow};
use tokio_util::sync::CancellationToken;

use crate::error::{require_window_label, AppError, AppResult, Ticks};
use crate::player::actor::MediaOrigin;
use crate::player::coordinator::{PlaybackCoordinator, StartPlaybackResponse};
use crate::rexscript::manager::{
    InstalledModuleDto, ModuleParamValueDto, ModuleParamWriteItem, ScriptEngineHub,
    ScriptSourceDto, SetTmdbConfigRequest, SourceImportReport, TestInvokeResultDto, TmdbConfigDto,
};
use crate::rexscript::media::{
    PlayerDanmuAnimeView, PlayerDanmuEpisodeView, StreamCandidateView, SubtitleCandidateView,
};
use crate::rexscript::types::{DanmuCommentsResult, DetailArgs, MediaItem};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModulesChangedEvent {
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TmdbChangedEvent {
    pub api_key_is_set: bool,
    pub rev: i64,
}

fn emit_modules_changed(
    app: &AppHandle,
    action: &str,
    install_id: Option<String>,
    source_id: Option<String>,
) {
    let _ = app.emit(
        "rexscript://modules-changed",
        ModulesChangedEvent {
            action: action.to_string(),
            install_id,
            source_id,
        },
    );
}

// ============================================================================
// IPC Request Payloads
// ============================================================================

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportLocalScriptRequest {
    pub file_name: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReorderModulesRequest {
    pub ordered_install_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetModuleEnabledRequest {
    pub install_id: String,
    pub enabled: bool,
    #[serde(default)]
    pub expected_rev: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetModuleParamsRequest {
    pub install_id: String,
    pub items: Vec<ModuleParamWriteItem>,
    #[serde(default)]
    pub expected_rev: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveSourceRequest {
    pub source_id: String,
    #[serde(default)]
    pub uninstall_modules: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearCachesRequest {
    #[serde(default)]
    pub include_shared_cache: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvokeListRequest {
    pub install_id: String,
    pub module_id: String,
    #[serde(default)]
    pub params: HashMap<String, String>,
    #[serde(default)]
    pub locale: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvokeSearchRequest {
    pub install_id: String,
    pub keyword: String,
    #[serde(default)]
    pub params: HashMap<String, String>,
    #[serde(default)]
    pub locale: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvokeDetailRequest {
    pub install_id: String,
    pub args: DetailArgs,
    #[serde(default)]
    pub locale: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvokeStreamRequest {
    pub install_id: String,
    #[serde(default)]
    pub params: HashMap<String, String>,
    #[serde(default)]
    pub locale: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartModulePlaybackRequest {
    pub candidate_id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub start_ticks: Option<Ticks>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestInvokeEntryRequest {
    pub install_id: String,
    pub function_name: String,
    #[serde(default)]
    pub params: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerDanmuSearchRequest {
    pub install_id: String,
    pub expected_generation: u64,
    /// Optional explicit user keyword override (authoritative host context still injected from Coordinator).
    #[serde(default)]
    pub keyword_override: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerDanmuDetailRequest {
    pub install_id: String,
    pub expected_generation: u64,
    /// Opaque session-bound anime reference issued by `rexscript_search_danmu` (High 8).
    pub anime_ref: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerDanmuCommentsRequest {
    pub install_id: String,
    pub expected_generation: u64,
    /// Opaque session-bound episode reference issued by `rexscript_search_danmu` / `rexscript_get_danmu_detail` (High 8).
    #[serde(default)]
    pub episode_ref: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerListSubtitlesRequest {
    pub install_id: String,
    pub expected_generation: u64,
    #[serde(default)]
    pub language_hint: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerApplySubtitleRequest {
    pub candidate_id: String,
    pub expected_generation: u64,
    #[serde(default)]
    pub language_hint: Option<String>,
    pub select_primary: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedSubtitleResponse {
    pub display_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    pub generation: u64,
    #[serde(flatten)]
    pub attachment: crate::player::SubtitleAttachment,
}

// ============================================================================
// Tauri IPC Commands — Strictly Partitioned by Window Label (B9)
// ============================================================================

/// Read sanitized list of installed modules (`main` and `settings` only).
#[tauri::command]
pub async fn rexscript_list_modules(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
) -> AppResult<Vec<InstalledModuleDto>> {
    require_window_label(&window, &["main", "settings"], "rexscript_list_modules")?;
    hub.list_modules().await
}

/// Settings-only: reorder installed modules (`sort_order`).
#[tauri::command]
pub async fn rexscript_reorder_modules(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    ordered_install_ids: Vec<String>,
) -> AppResult<Vec<InstalledModuleDto>> {
    require_window_label(&window, &["settings"], "rexscript_reorder_modules")?;
    let modules = hub.reorder_modules(ordered_install_ids).await?;
    emit_modules_changed(&app, "reorder_modules", None, None);
    Ok(modules)
}

/// Settings-only: list configured script sources.
#[tauri::command]
pub async fn rexscript_list_sources(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
) -> AppResult<Vec<ScriptSourceDto>> {
    require_window_label(&window, &["settings"], "rexscript_list_sources")?;
    hub.list_sources().await
}

/// Settings-only: import a local `.js` script payload (filename + UTF-8 source text).
#[tauri::command]
pub async fn rexscript_import_local(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: ImportLocalScriptRequest,
) -> AppResult<InstalledModuleDto> {
    require_window_label(&window, &["settings"], "rexscript_import_local")?;
    let file_name = request.file_name.trim();
    if file_name.is_empty() || file_name.len() > 200 || !file_name.to_ascii_lowercase().ends_with(".js") {
        return Err(AppError::invalid_arg(
            "Local script import requires a .js file name",
        ));
    }
    let dto = hub
        .import_local_source_text(file_name, &request.content)
        .await?;
    emit_modules_changed(&app, "import_local", Some(dto.install_id.clone()), dto.source_id.clone());
    Ok(dto)
}

/// Settings-only: import a single remote `.js` script URL.
#[tauri::command]
pub async fn rexscript_import_url(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    url: String,
) -> AppResult<InstalledModuleDto> {
    require_window_label(&window, &["settings"], "rexscript_import_url")?;
    let dto = hub.import_single_url(&url).await?;
    emit_modules_changed(&app, "import_url", Some(dto.install_id.clone()), dto.source_id.clone());
    Ok(dto)
}

/// Settings-only: import a module source JSON URL (`{ widgets: [...] }`).
#[tauri::command]
pub async fn rexscript_import_source(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    url: String,
) -> AppResult<SourceImportReport> {
    require_window_label(&window, &["settings"], "rexscript_import_source")?;
    let report = hub.import_source_manifest(&url).await?;
    emit_modules_changed(&app, "import_source", None, Some(report.source.id.clone()));
    Ok(report)
}

/// Settings-only: refresh a remote source.
#[tauri::command]
pub async fn rexscript_refresh_source(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    source_id: String,
) -> AppResult<SourceImportReport> {
    require_window_label(&window, &["settings"], "rexscript_refresh_source")?;
    let report = hub.refresh_source(&source_id).await?;
    emit_modules_changed(&app, "refresh_source", None, Some(source_id));
    Ok(report)
}

/// Settings-only: remove a source (optionally uninstalling its modules).
#[tauri::command]
pub async fn rexscript_remove_source(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: RemoveSourceRequest,
) -> AppResult<()> {
    require_window_label(&window, &["settings"], "rexscript_remove_source")?;
    hub.remove_source(&request.source_id, request.uninstall_modules)
        .await?;
    emit_modules_changed(&app, "remove_source", None, Some(request.source_id));
    Ok(())
}

/// Settings-only: update an installed remote module.
#[tauri::command]
pub async fn rexscript_update_module(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    install_id: String,
) -> AppResult<InstalledModuleDto> {
    require_window_label(&window, &["settings"], "rexscript_update_module")?;
    let dto = hub.update_module(&install_id).await?;
    emit_modules_changed(&app, "update_module", Some(dto.install_id.clone()), dto.source_id.clone());
    Ok(dto)
}

/// Settings-only: rollback an updated module to its verified previous file.
#[tauri::command]
pub async fn rexscript_rollback_module(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    install_id: String,
) -> AppResult<InstalledModuleDto> {
    require_window_label(&window, &["settings"], "rexscript_rollback_module")?;
    let dto = hub.rollback_module(&install_id).await?;
    emit_modules_changed(&app, "rollback_module", Some(dto.install_id.clone()), dto.source_id.clone());
    Ok(dto)
}

/// Settings-only: enable or disable an installed module.
#[tauri::command]
pub async fn rexscript_set_module_enabled(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: SetModuleEnabledRequest,
) -> AppResult<InstalledModuleDto> {
    require_window_label(&window, &["settings"], "rexscript_set_module_enabled")?;
    let dto = hub
        .set_module_enabled(&request.install_id, request.enabled, request.expected_rev)
        .await?;
    emit_modules_changed(&app, "set_enabled", Some(dto.install_id.clone()), dto.source_id.clone());
    Ok(dto)
}

/// Settings-only: uninstall a module and remove its storage & secrets.
#[tauri::command]
pub async fn rexscript_uninstall_module(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    install_id: String,
) -> AppResult<()> {
    require_window_label(&window, &["settings"], "rexscript_uninstall_module")?;
    hub.uninstall_module(&install_id).await?;
    emit_modules_changed(&app, "uninstall", Some(install_id), None);
    Ok(())
}

/// Settings-only: read global parameter declarations & sanitized values (sensitive fields return `isSet` only).
#[tauri::command]
pub async fn rexscript_get_module_params(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    install_id: String,
) -> AppResult<Vec<ModuleParamValueDto>> {
    require_window_label(&window, &["settings"], "rexscript_get_module_params")?;
    hub.get_module_params(&install_id).await
}

/// Settings-only: update module global parameters with optimistic `rev`.
#[tauri::command]
pub async fn rexscript_set_module_params(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: SetModuleParamsRequest,
) -> AppResult<Vec<ModuleParamValueDto>> {
    require_window_label(&window, &["settings"], "rexscript_set_module_params")?;
    let params = hub
        .set_module_params(&request.install_id, request.items, request.expected_rev)
        .await?;
    emit_modules_changed(&app, "set_params", Some(request.install_id), None);
    Ok(params)
}

/// Settings-only: clear module result caches (and optionally `Widget.sharedCache`).
#[tauri::command]
pub async fn rexscript_clear_caches(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: ClearCachesRequest,
) -> AppResult<()> {
    require_window_label(&window, &["settings"], "rexscript_clear_caches")?;
    hub.clear_caches(request.include_shared_cache).await
}

/// Settings-only: read sanitized TMDB bridge configuration.
#[tauri::command]
pub async fn rexscript_get_tmdb_config(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
) -> AppResult<TmdbConfigDto> {
    require_window_label(&window, &["settings"], "rexscript_get_tmdb_config")?;
    hub.get_tmdb_config().await
}

/// Settings-only: update TMDB API key & optional HTTPS reverse proxy base URL.
#[tauri::command]
pub async fn rexscript_set_tmdb_config(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: SetTmdbConfigRequest,
) -> AppResult<TmdbConfigDto> {
    require_window_label(&window, &["settings"], "rexscript_set_tmdb_config")?;
    let dto = hub.set_tmdb_config(request).await?;
    let _ = app.emit(
        "rexscript://tmdb-changed",
        TmdbChangedEvent {
            api_key_is_set: dto.api_key_is_set,
            rev: dto.rev,
        },
    );
    Ok(dto)
}

/// Settings-only: test-run a declared module entry and inspect payload + console logs.
#[tauri::command]
pub async fn rexscript_test_invoke(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: TestInvokeEntryRequest,
) -> AppResult<TestInvokeResultDto> {
    require_window_label(&window, &["settings"], "rexscript_test_invoke")?;
    hub.invoke_test_entry(
        &request.install_id,
        &request.function_name,
        request.params,
        CancellationToken::new(),
    )
    .await
}

/// Main-window: invoke list/board module entry.
#[tauri::command]
pub async fn rexscript_list(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: InvokeListRequest,
) -> AppResult<Vec<MediaItem>> {
    require_window_label(&window, &["main"], "rexscript_list")?;
    hub.invoke_list(
        &request.install_id,
        &request.module_id,
        request.params,
        request.locale,
        CancellationToken::new(),
    )
    .await
}

/// Main-window: invoke module search entry.
#[tauri::command]
pub async fn rexscript_search(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: InvokeSearchRequest,
) -> AppResult<Vec<MediaItem>> {
    require_window_label(&window, &["main"], "rexscript_search")?;
    hub.invoke_search(
        &request.install_id,
        &request.keyword,
        request.params,
        request.locale,
        CancellationToken::new(),
    )
    .await
}

/// Main-window: invoke `loadDetail` with explicit `Link` or `Parameters` ABI.
#[tauri::command]
pub async fn rexscript_detail(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: InvokeDetailRequest,
) -> AppResult<MediaItem> {
    require_window_label(&window, &["main"], "rexscript_detail")?;
    hub.invoke_detail(
        &request.install_id,
        request.args,
        request.locale,
        CancellationToken::new(),
    )
    .await
}

/// Main-window: resolve plugin stream sources, returning sanitized short-lived `candidateId` views.
#[tauri::command]
pub async fn rexscript_resolve_stream(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: InvokeStreamRequest,
) -> AppResult<Vec<StreamCandidateView>> {
    require_window_label(&window, &["main"], "rexscript_resolve_stream")?;
    let (_, views) = hub
        .invoke_stream(
            &request.install_id,
            request.params,
            request.locale,
            CancellationToken::new(),
        )
        .await?;
    Ok(views)
}

/// Main-window: start controlled playback for a short-lived plugin stream `candidateId` via `PluginMediaProxy` (Blocker 1 & 2, High 5, B4, B9).
#[tauri::command]
pub async fn playback_start_module(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    coordinator: State<'_, PlaybackCoordinator>,
    request: StartModulePlaybackRequest,
) -> AppResult<StartPlaybackResponse> {
    require_window_label(&window, &["main"], "playback_start_module")?;
    let stored = hub.candidates().get_stream(&request.candidate_id)?;
    hub.verify_module_rev_active(&stored.install_id, stored.install_rev)
        .await?;

    // Download & materialize any stream-attached subtitles through controlled egress (Blocker 2)
    let sub_root = hub.subtitles_dir();
    let mut sub_files: Vec<(String, MediaOrigin)> = Vec::new();
    for sub in &stored.source.subtitles {
        match hub
            .materialize_direct_subtitle(sub, CancellationToken::new())
            .await
        {
            Ok(mat) => {
                sub_files.push((
                    mat.local_path.to_string_lossy().into_owned(),
                    MediaOrigin::PluginSubtitle {
                        root_dir: sub_root.clone(),
                    },
                ));
            }
            Err(err) => {
                tracing::warn!(
                    code = %err.code,
                    "Skipping stream-attached subtitle that failed controlled download"
                );
            }
        }
    }

    // H5: Hold per-install mutex across final active-rev verification, lease minting, and
    // playback dispatch so a concurrent disable/update/uninstall cannot interleave before load!
    let _install_guard = hub.lock_install(&stored.install_id).await;
    hub.verify_module_rev_active(&stored.install_id, stored.install_rev)
        .await?;

    let (lease_token, proxy_url) = hub
        .media_proxy()
        .mint_lease(&stored.source.url, &stored.source.headers, 0)
        .await?;
    let port = hub
        .media_proxy()
        .port()
        .ok_or_else(|| AppError::internal("Plugin media proxy port unavailable"))?;
    let title = request
        .title
        .or_else(|| Some(stored.source.name.clone()));

    let authorization = crate::player::coordinator::session::LastAuthorizedPlayback::Plugin {
        install_id: stored.install_id.clone(),
        install_rev: stored.install_rev,
        url: stored.source.url.clone(),
        headers: stored.source.headers.clone(),
        title: title.clone(),
        start: request.start_ticks,
        subtitles: sub_files.clone(),
    };
    match coordinator
        .start_plugin_stream(
            &lease_token,
            proxy_url,
            port,
            title,
            request.start_ticks,
            sub_files,
            authorization,
            None,
        )
        .await
    {
        Ok(resp) => Ok(resp),
        Err(err) => {
            hub.media_proxy().revoke_token(&lease_token);
            Err(err)
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerModuleCapability {
    Danmu,
    Subtitle,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerMediaModuleView {
    pub install_id: String,
    pub widget_id: String,
    pub title: String,
    pub version: String,
}

#[tauri::command]
pub async fn player_list_media_modules(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    capability: PlayerModuleCapability,
) -> AppResult<Vec<PlayerMediaModuleView>> {
    require_window_label(&window, &["player"], "player_list_media_modules")?;
    let capability = match capability {
        PlayerModuleCapability::Danmu => "danmu",
        PlayerModuleCapability::Subtitle => "subtitle",
    };
    Ok(hub
        .list_modules()
        .await?
        .into_iter()
        .filter(|module| {
            !module.is_disabled && module.capabilities.iter().any(|value| value == capability)
        })
        .map(|module| PlayerMediaModuleView {
            install_id: module.install_id,
            widget_id: module.widget_id,
            title: module.title,
            version: module.version,
        })
        .collect())
}

fn player_media_params(
    ctx: &crate::player::coordinator::ActiveMediaContext,
) -> HashMap<String, String> {
    [
        ("title", ctx.title.clone()),
        ("seriesName", ctx.series_name.clone()),
        ("episodeName", ctx.episode_name.clone()),
        (
            "type",
            ctx.item_type
                .and_then(|kind| match kind {
                    "Movie" => Some("movie"),
                    "Episode" => Some("tv"),
                    _ => None,
                })
                .map(str::to_owned),
        ),
        ("tmdbId", ctx.tmdb_id.clone()),
        ("season", ctx.season.map(|n| n.to_string())),
        ("episode", ctx.episode.map(|n| n.to_string())),
        ("premiereDate", ctx.premiere_date.clone()),
        ("runtime", ctx.runtime_secs.map(|n| n.to_string())),
    ]
    .into_iter()
    .filter_map(|(key, value)| value.map(|value| (key.to_string(), value)))
    .collect()
}

/// Player-window: search danmu for the active playback generation (Rust injects authoritative context & issues opaque `animeRef`s, High 8, B9).
#[tauri::command]
pub async fn rexscript_search_danmu(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    coordinator: State<'_, PlaybackCoordinator>,
    request: PlayerDanmuSearchRequest,
) -> AppResult<Vec<PlayerDanmuAnimeView>> {
    require_window_label(&window, &["player"], "rexscript_search_danmu")?;
    let ctx = coordinator
        .active_session_context(request.expected_generation)
        .await?;
    let mut params = player_media_params(&ctx);
    // H8: `keywordOverride` ONLY populates `keyword` (never overwrites Coordinator's authoritative `title`!)
    if let Some(kw) = request
        .keyword_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        params.insert("keyword".to_string(), kw.to_string());
    }
    let result = hub
        .invoke_danmu_search_player(
            &request.install_id,
            request.expected_generation,
            params,
            None,
            ctx.cancel,
        )
        .await?;
    // Re-check generation to discard stale responses after episode switch (B9)
    coordinator
        .active_session_context(request.expected_generation)
        .await?;
    Ok(result)
}

/// Player-window: fetch danmu episodes for a session-bound `animeRef`, returning opaque `episodeRef`s (High 8).
#[tauri::command]
pub async fn rexscript_get_danmu_detail(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    coordinator: State<'_, PlaybackCoordinator>,
    request: PlayerDanmuDetailRequest,
) -> AppResult<Vec<PlayerDanmuEpisodeView>> {
    require_window_label(&window, &["player"], "rexscript_get_danmu_detail")?;
    let ctx = coordinator
        .active_session_context(request.expected_generation)
        .await?;
    let mut params = HashMap::new();
    if let Some(title) = ctx.title {
        params.insert("title".to_string(), title);
    }
    let result = hub
        .invoke_danmu_detail_player(
            &request.install_id,
            request.expected_generation,
            &request.anime_ref,
            params,
            None,
            CancellationToken::new(),
        )
        .await?;
    coordinator
        .active_session_context(request.expected_generation)
        .await?;
    Ok(result)
}

/// Player-window: fetch danmu comments for a session-bound `episodeRef` (High 8).
#[tauri::command]
pub async fn rexscript_get_danmu_comments(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    coordinator: State<'_, PlaybackCoordinator>,
    request: PlayerDanmuCommentsRequest,
) -> AppResult<Option<DanmuCommentsResult>> {
    require_window_label(&window, &["player"], "rexscript_get_danmu_comments")?;
    let ctx = coordinator
        .active_session_context(request.expected_generation)
        .await?;
    let mut params = HashMap::new();
    if let Some(title) = ctx.title {
        params.insert("title".to_string(), title);
    }
    let result = hub
        .invoke_danmu_comments_player(
            &request.install_id,
            request.expected_generation,
            request.episode_ref.as_deref(),
            params,
            None,
            CancellationToken::new(),
        )
        .await?;
    coordinator
        .active_session_context(request.expected_generation)
        .await?;
    Ok(result)
}

/// Player-window: list subtitle candidates for the active playback generation (Rust injects authoritative context, High 8).
#[tauri::command]
pub async fn rexscript_list_subtitles(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    coordinator: State<'_, PlaybackCoordinator>,
    request: PlayerListSubtitlesRequest,
) -> AppResult<Vec<SubtitleCandidateView>> {
    require_window_label(&window, &["player"], "rexscript_list_subtitles")?;
    let ctx = coordinator
        .active_session_context(request.expected_generation)
        .await?;
    let mut params = player_media_params(&ctx);
    if let Some(lang) = request
        .language_hint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        params.insert("language".to_string(), lang.to_string());
    }
    let (_, views) = hub
        .invoke_subtitles(
            &request.install_id,
            request.expected_generation,
            params,
            None,
            ctx.cancel,
        )
        .await?;
    coordinator
        .active_session_context(request.expected_generation)
        .await?;
    Ok(views)
}

/// Player-window: download, safely unpack (invoking `resolveSubtitleArchive` if ZIP), and attach subtitle to libmpv via `sub-add` (Blocker 2, High 5, High 8).
#[tauri::command]
pub async fn rexscript_apply_subtitle(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    coordinator: State<'_, PlaybackCoordinator>,
    request: PlayerApplySubtitleRequest,
) -> AppResult<AppliedSubtitleResponse> {
    require_window_label(&window, &["player"], "rexscript_apply_subtitle")?;
    let ctx = coordinator
        .active_session_context(request.expected_generation)
        .await?;
    let mut params = HashMap::new();
    if let Some(title) = ctx.title {
        params.insert("title".to_string(), title);
    }
    if let Some(lang) = request
        .language_hint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        params.insert("language".to_string(), lang.to_string());
    }
    let stored_sub = hub
        .candidates()
        .get_subtitle(&request.candidate_id, request.expected_generation)?;
    let materialized = hub
        .materialize_subtitle_candidate(
            &request.candidate_id,
            request.expected_generation,
            params,
            CancellationToken::new(),
        )
        .await?;

    // H5: Hold per-install mutex across final active-rev verification and libmpv `sub-add`
    // so a concurrent disable/update/uninstall cannot interleave before subtitle attachment!
    let _install_guard = hub.lock_install(&stored_sub.install_id).await;
    hub.verify_module_rev_active(&stored_sub.install_id, stored_sub.install_rev)
        .await?;

    // Deliver the materialized subtitle to libmpv (`sub-add`) with generation guard BEFORE returning Ok (Blocker 2)!
    let attachment = coordinator
        .add_plugin_subtitle(
            request.expected_generation,
            materialized.local_path,
            hub.subtitles_dir(),
            Some(materialized.display_name.clone()),
            materialized.language.clone(),
            request.select_primary.unwrap_or(true),
        )
        .await?;

    Ok(AppliedSubtitleResponse {
        display_name: materialized.display_name,
        language: materialized.language,
        generation: request.expected_generation,
        attachment,
    })
}
