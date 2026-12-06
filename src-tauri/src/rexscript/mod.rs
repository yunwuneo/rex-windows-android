pub mod archive;
pub mod bridge_js;
pub mod manager;
pub mod media;
pub mod net;
#[cfg(test)]
mod tests;
pub mod types;
pub mod vm;

pub use rex_core::rexscript::*;

use crate::error::{require_window_label, AppError, AppResult};
use crate::player::actor::MediaOrigin;
use crate::player::coordinator::{PlaybackCoordinator, StartPlaybackResponse};
use crate::rexscript::manager::{
    InstalledModuleDto, ModuleParamValueDto, ScriptEngineHub, ScriptSourceDto,
    SetTmdbConfigRequest, SourceImportReport, TestInvokeResultDto, TmdbConfigDto,
};
use crate::rexscript::media::{
    PlayerDanmuAnimeView, PlayerDanmuEpisodeView, StreamCandidateView, SubtitleCandidateView,
};
use crate::rexscript::types::{DanmuCommentsResult, MediaItem};
use serde::Serialize;
use std::collections::HashMap;
use tauri::{AppHandle, State, WebviewWindow};
use tokio_util::sync::CancellationToken;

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

#[tauri::command]
pub async fn rexscript_list_modules(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
) -> AppResult<Vec<InstalledModuleDto>> {
    require_window_label(&window, &["main", "settings"], "rexscript_list_modules")?;
    rex_core::rexscript::api::rexscript_list_modules(&hub).await
}

#[tauri::command]
pub async fn rexscript_reorder_modules(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    ordered_install_ids: Vec<String>,
) -> AppResult<Vec<InstalledModuleDto>> {
    require_window_label(&window, &["settings"], "rexscript_reorder_modules")?;
    rex_core::rexscript::api::rexscript_reorder_modules(
        &crate::events::TauriEventSink::new(app),
        &hub,
        ordered_install_ids,
    )
    .await
}

#[tauri::command]
pub async fn rexscript_list_sources(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
) -> AppResult<Vec<ScriptSourceDto>> {
    require_window_label(&window, &["settings"], "rexscript_list_sources")?;
    rex_core::rexscript::api::rexscript_list_sources(&hub).await
}

#[tauri::command]
pub async fn rexscript_import_local(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: ImportLocalScriptRequest,
) -> AppResult<InstalledModuleDto> {
    require_window_label(&window, &["settings"], "rexscript_import_local")?;
    rex_core::rexscript::api::rexscript_import_local(
        &crate::events::TauriEventSink::new(app),
        &hub,
        request,
    )
    .await
}

#[tauri::command]
pub async fn rexscript_import_url(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    url: String,
) -> AppResult<InstalledModuleDto> {
    require_window_label(&window, &["settings"], "rexscript_import_url")?;
    rex_core::rexscript::api::rexscript_import_url(
        &crate::events::TauriEventSink::new(app),
        &hub,
        url,
    )
    .await
}

#[tauri::command]
pub async fn rexscript_import_source(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    url: String,
) -> AppResult<SourceImportReport> {
    require_window_label(&window, &["settings"], "rexscript_import_source")?;
    rex_core::rexscript::api::rexscript_import_source(
        &crate::events::TauriEventSink::new(app),
        &hub,
        url,
    )
    .await
}

#[tauri::command]
pub async fn rexscript_refresh_source(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    source_id: String,
) -> AppResult<SourceImportReport> {
    require_window_label(&window, &["settings"], "rexscript_refresh_source")?;
    rex_core::rexscript::api::rexscript_refresh_source(
        &crate::events::TauriEventSink::new(app),
        &hub,
        source_id,
    )
    .await
}

#[tauri::command]
pub async fn rexscript_remove_source(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: RemoveSourceRequest,
) -> AppResult<()> {
    require_window_label(&window, &["settings"], "rexscript_remove_source")?;
    rex_core::rexscript::api::rexscript_remove_source(
        &crate::events::TauriEventSink::new(app),
        &hub,
        request,
    )
    .await
}

#[tauri::command]
pub async fn rexscript_update_module(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    install_id: String,
) -> AppResult<InstalledModuleDto> {
    require_window_label(&window, &["settings"], "rexscript_update_module")?;
    rex_core::rexscript::api::rexscript_update_module(
        &crate::events::TauriEventSink::new(app),
        &hub,
        install_id,
    )
    .await
}

#[tauri::command]
pub async fn rexscript_rollback_module(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    install_id: String,
) -> AppResult<InstalledModuleDto> {
    require_window_label(&window, &["settings"], "rexscript_rollback_module")?;
    rex_core::rexscript::api::rexscript_rollback_module(
        &crate::events::TauriEventSink::new(app),
        &hub,
        install_id,
    )
    .await
}

#[tauri::command]
pub async fn rexscript_set_module_enabled(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: SetModuleEnabledRequest,
) -> AppResult<InstalledModuleDto> {
    require_window_label(&window, &["settings"], "rexscript_set_module_enabled")?;
    rex_core::rexscript::api::rexscript_set_module_enabled(
        &crate::events::TauriEventSink::new(app),
        &hub,
        request,
    )
    .await
}

#[tauri::command]
pub async fn rexscript_uninstall_module(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    install_id: String,
) -> AppResult<()> {
    require_window_label(&window, &["settings"], "rexscript_uninstall_module")?;
    rex_core::rexscript::api::rexscript_uninstall_module(
        &crate::events::TauriEventSink::new(app),
        &hub,
        install_id,
    )
    .await
}

#[tauri::command]
pub async fn rexscript_get_module_params(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    install_id: String,
) -> AppResult<Vec<ModuleParamValueDto>> {
    require_window_label(&window, &["settings"], "rexscript_get_module_params")?;
    rex_core::rexscript::api::rexscript_get_module_params(&hub, install_id).await
}

#[tauri::command]
pub async fn rexscript_set_module_params(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: SetModuleParamsRequest,
) -> AppResult<Vec<ModuleParamValueDto>> {
    require_window_label(&window, &["settings"], "rexscript_set_module_params")?;
    rex_core::rexscript::api::rexscript_set_module_params(
        &crate::events::TauriEventSink::new(app),
        &hub,
        request,
    )
    .await
}

#[tauri::command]
pub async fn rexscript_clear_caches(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: ClearCachesRequest,
) -> AppResult<()> {
    require_window_label(&window, &["settings"], "rexscript_clear_caches")?;
    rex_core::rexscript::api::rexscript_clear_caches(&hub, request).await
}

#[tauri::command]
pub async fn rexscript_get_tmdb_config(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
) -> AppResult<TmdbConfigDto> {
    require_window_label(&window, &["settings"], "rexscript_get_tmdb_config")?;
    rex_core::rexscript::api::rexscript_get_tmdb_config(&hub).await
}

#[tauri::command]
pub async fn rexscript_set_tmdb_config(
    app: AppHandle,
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: SetTmdbConfigRequest,
) -> AppResult<TmdbConfigDto> {
    require_window_label(&window, &["settings"], "rexscript_set_tmdb_config")?;
    rex_core::rexscript::api::rexscript_set_tmdb_config(
        &crate::events::TauriEventSink::new(app),
        &hub,
        request,
    )
    .await
}

#[tauri::command]
pub async fn rexscript_test_invoke(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: TestInvokeEntryRequest,
) -> AppResult<TestInvokeResultDto> {
    require_window_label(&window, &["settings"], "rexscript_test_invoke")?;
    rex_core::rexscript::api::rexscript_test_invoke(&hub, request).await
}

#[tauri::command]
pub async fn rexscript_list(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: InvokeListRequest,
) -> AppResult<Vec<MediaItem>> {
    require_window_label(&window, &["main"], "rexscript_list")?;
    rex_core::rexscript::api::rexscript_list(&hub, request).await
}

#[tauri::command]
pub async fn rexscript_search(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: InvokeSearchRequest,
) -> AppResult<Vec<MediaItem>> {
    require_window_label(&window, &["main"], "rexscript_search")?;
    rex_core::rexscript::api::rexscript_search(&hub, request).await
}

#[tauri::command]
pub async fn rexscript_detail(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: InvokeDetailRequest,
) -> AppResult<MediaItem> {
    require_window_label(&window, &["main"], "rexscript_detail")?;
    rex_core::rexscript::api::rexscript_detail(&hub, request).await
}

#[tauri::command]
pub async fn rexscript_resolve_stream(
    window: WebviewWindow,
    hub: State<'_, ScriptEngineHub>,
    request: InvokeStreamRequest,
) -> AppResult<Vec<StreamCandidateView>> {
    require_window_label(&window, &["main"], "rexscript_resolve_stream")?;
    rex_core::rexscript::api::rexscript_resolve_stream(&hub, request).await
}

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
    let title = request.title.or_else(|| Some(stored.source.name.clone()));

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
