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

use crate::events::EventSink;

pub mod archive;
pub mod bridge_js;
pub mod manager;
pub mod media;
pub mod net;
pub mod types;
pub mod vm;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult, Ticks};
use crate::rexscript::manager::{
    InstalledModuleDto, ModuleParamValueDto, ModuleParamWriteItem, ScriptEngineHub,
    ScriptSourceDto, SetTmdbConfigRequest, SourceImportReport, TestInvokeResultDto, TmdbConfigDto,
};
use crate::rexscript::media::StreamCandidateView;
use crate::rexscript::types::{DetailArgs, MediaItem};
use std::collections::HashMap;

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
    app: &dyn EventSink,
    action: &str,
    install_id: Option<String>,
    source_id: Option<String>,
) {
    crate::events::broadcast(
        app,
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

// ============================================================================
// Tauri IPC Commands — Strictly Partitioned by Window Label (B9)
// ============================================================================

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

pub mod api {
    use super::*;

    pub async fn rexscript_list_modules(
        hub: &ScriptEngineHub,
    ) -> AppResult<Vec<InstalledModuleDto>> {
        hub.list_modules().await
    }

    pub async fn rexscript_reorder_modules(
        app: &dyn EventSink,
        hub: &ScriptEngineHub,
        ordered_install_ids: Vec<String>,
    ) -> AppResult<Vec<InstalledModuleDto>> {
        let modules = hub.reorder_modules(ordered_install_ids).await?;
        emit_modules_changed(app, "reorder_modules", None, None);
        Ok(modules)
    }

    pub async fn rexscript_list_sources(hub: &ScriptEngineHub) -> AppResult<Vec<ScriptSourceDto>> {
        hub.list_sources().await
    }

    pub async fn rexscript_import_local(
        app: &dyn EventSink,
        hub: &ScriptEngineHub,
        request: ImportLocalScriptRequest,
    ) -> AppResult<InstalledModuleDto> {
        let file_name = request.file_name.trim();
        if file_name.is_empty()
            || file_name.len() > 200
            || !file_name.to_ascii_lowercase().ends_with(".js")
        {
            return Err(AppError::invalid_arg(
                "Local script import requires a .js file name",
            ));
        }
        let dto = hub
            .import_local_source_text(file_name, &request.content)
            .await?;
        emit_modules_changed(
            app,
            "import_local",
            Some(dto.install_id.clone()),
            dto.source_id.clone(),
        );
        Ok(dto)
    }

    pub async fn rexscript_import_url(
        app: &dyn EventSink,
        hub: &ScriptEngineHub,
        url: String,
    ) -> AppResult<InstalledModuleDto> {
        let dto = hub.import_single_url(&url).await?;
        emit_modules_changed(
            app,
            "import_url",
            Some(dto.install_id.clone()),
            dto.source_id.clone(),
        );
        Ok(dto)
    }

    pub async fn rexscript_import_source(
        app: &dyn EventSink,
        hub: &ScriptEngineHub,
        url: String,
    ) -> AppResult<SourceImportReport> {
        let report = hub.import_source_manifest(&url).await?;
        emit_modules_changed(app, "import_source", None, Some(report.source.id.clone()));
        Ok(report)
    }

    pub async fn rexscript_refresh_source(
        app: &dyn EventSink,
        hub: &ScriptEngineHub,
        source_id: String,
    ) -> AppResult<SourceImportReport> {
        let report = hub.refresh_source(&source_id).await?;
        emit_modules_changed(app, "refresh_source", None, Some(source_id));
        Ok(report)
    }

    pub async fn rexscript_remove_source(
        app: &dyn EventSink,
        hub: &ScriptEngineHub,
        request: RemoveSourceRequest,
    ) -> AppResult<()> {
        hub.remove_source(&request.source_id, request.uninstall_modules)
            .await?;
        emit_modules_changed(app, "remove_source", None, Some(request.source_id));
        Ok(())
    }

    pub async fn rexscript_update_module(
        app: &dyn EventSink,
        hub: &ScriptEngineHub,
        install_id: String,
    ) -> AppResult<InstalledModuleDto> {
        let dto = hub.update_module(&install_id).await?;
        emit_modules_changed(
            app,
            "update_module",
            Some(dto.install_id.clone()),
            dto.source_id.clone(),
        );
        Ok(dto)
    }

    pub async fn rexscript_rollback_module(
        app: &dyn EventSink,
        hub: &ScriptEngineHub,
        install_id: String,
    ) -> AppResult<InstalledModuleDto> {
        let dto = hub.rollback_module(&install_id).await?;
        emit_modules_changed(
            app,
            "rollback_module",
            Some(dto.install_id.clone()),
            dto.source_id.clone(),
        );
        Ok(dto)
    }

    pub async fn rexscript_set_module_enabled(
        app: &dyn EventSink,
        hub: &ScriptEngineHub,
        request: SetModuleEnabledRequest,
    ) -> AppResult<InstalledModuleDto> {
        let dto = hub
            .set_module_enabled(&request.install_id, request.enabled, request.expected_rev)
            .await?;
        emit_modules_changed(
            app,
            "set_enabled",
            Some(dto.install_id.clone()),
            dto.source_id.clone(),
        );
        Ok(dto)
    }

    pub async fn rexscript_uninstall_module(
        app: &dyn EventSink,
        hub: &ScriptEngineHub,
        install_id: String,
    ) -> AppResult<()> {
        hub.uninstall_module(&install_id).await?;
        emit_modules_changed(app, "uninstall", Some(install_id), None);
        Ok(())
    }

    pub async fn rexscript_get_module_params(
        hub: &ScriptEngineHub,
        install_id: String,
    ) -> AppResult<Vec<ModuleParamValueDto>> {
        hub.get_module_params(&install_id).await
    }

    pub async fn rexscript_set_module_params(
        app: &dyn EventSink,
        hub: &ScriptEngineHub,
        request: SetModuleParamsRequest,
    ) -> AppResult<Vec<ModuleParamValueDto>> {
        let params = hub
            .set_module_params(&request.install_id, request.items, request.expected_rev)
            .await?;
        emit_modules_changed(app, "set_params", Some(request.install_id), None);
        Ok(params)
    }

    pub async fn rexscript_clear_caches(
        hub: &ScriptEngineHub,
        request: ClearCachesRequest,
    ) -> AppResult<()> {
        hub.clear_caches(request.include_shared_cache).await
    }

    pub async fn rexscript_get_tmdb_config(hub: &ScriptEngineHub) -> AppResult<TmdbConfigDto> {
        hub.get_tmdb_config().await
    }

    pub async fn rexscript_set_tmdb_config(
        app: &dyn EventSink,
        hub: &ScriptEngineHub,
        request: SetTmdbConfigRequest,
    ) -> AppResult<TmdbConfigDto> {
        let dto = hub.set_tmdb_config(request).await?;
        crate::events::broadcast(
            app,
            "rexscript://tmdb-changed",
            TmdbChangedEvent {
                api_key_is_set: dto.api_key_is_set,
                rev: dto.rev,
            },
        );
        Ok(dto)
    }

    pub async fn rexscript_test_invoke(
        hub: &ScriptEngineHub,
        request: TestInvokeEntryRequest,
    ) -> AppResult<TestInvokeResultDto> {
        hub.invoke_test_entry(
            &request.install_id,
            &request.function_name,
            request.params,
            crate::request::token(),
        )
        .await
    }

    pub async fn rexscript_list(
        hub: &ScriptEngineHub,
        request: InvokeListRequest,
    ) -> AppResult<Vec<MediaItem>> {
        hub.invoke_list(
            &request.install_id,
            &request.module_id,
            request.params,
            request.locale,
            crate::request::token(),
        )
        .await
    }

    pub async fn rexscript_search(
        hub: &ScriptEngineHub,
        request: InvokeSearchRequest,
    ) -> AppResult<Vec<MediaItem>> {
        hub.invoke_search(
            &request.install_id,
            &request.keyword,
            request.params,
            request.locale,
            crate::request::token(),
        )
        .await
    }

    pub async fn rexscript_detail(
        hub: &ScriptEngineHub,
        request: InvokeDetailRequest,
    ) -> AppResult<MediaItem> {
        hub.invoke_detail(
            &request.install_id,
            request.args,
            request.locale,
            crate::request::token(),
        )
        .await
    }

    pub async fn rexscript_resolve_stream(
        hub: &ScriptEngineHub,
        request: InvokeStreamRequest,
    ) -> AppResult<Vec<StreamCandidateView>> {
        let (_, views) = hub
            .invoke_stream(
                &request.install_id,
                request.params,
                request.locale,
                crate::request::token(),
            )
            .await?;
        Ok(views)
    }
}
