use super::{decode, encode, FfiResult, RexCoreHandle};
use rex_core::rexscript::{
    manager::SetTmdbConfigRequest, ClearCachesRequest, ImportLocalScriptRequest,
    InvokeDetailRequest, InvokeListRequest, InvokeSearchRequest, InvokeStreamRequest,
    RemoveSourceRequest, SetModuleEnabledRequest, SetModuleParamsRequest,
};

#[uniffi::export]
impl RexCoreHandle {
    pub async fn rexscript_list_modules(&self) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::rexscript::api::rexscript_list_modules(&state.hub).await?)
        })
        .await
    }

    pub async fn rexscript_reorder_modules(
        &self,
        ordered_install_ids: Vec<String>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::rexscript::api::rexscript_reorder_modules(
                    state.events.as_ref(),
                    &state.hub,
                    ordered_install_ids,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn rexscript_list_sources(&self) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::rexscript::api::rexscript_list_sources(&state.hub).await?)
        })
        .await
    }

    pub async fn rexscript_import_local_source_text(
        &self,
        request_json: String,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let request: ImportLocalScriptRequest = decode(&request_json)?;
            encode(
                rex_core::rexscript::api::rexscript_import_local(
                    state.events.as_ref(),
                    &state.hub,
                    request,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn rexscript_import_url(&self, url: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::rexscript::api::rexscript_import_url(
                    state.events.as_ref(),
                    &state.hub,
                    url,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn rexscript_import_source(&self, url: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::rexscript::api::rexscript_import_source(
                    state.events.as_ref(),
                    &state.hub,
                    url,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn rexscript_refresh_source(&self, source_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::rexscript::api::rexscript_refresh_source(
                    state.events.as_ref(),
                    &state.hub,
                    source_id,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn rexscript_remove_source(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let request: RemoveSourceRequest = decode(&request_json)?;
            encode(
                rex_core::rexscript::api::rexscript_remove_source(
                    state.events.as_ref(),
                    &state.hub,
                    request,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn rexscript_update_module(&self, install_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::rexscript::api::rexscript_update_module(
                    state.events.as_ref(),
                    &state.hub,
                    install_id,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn rexscript_rollback_module(&self, install_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::rexscript::api::rexscript_rollback_module(
                    state.events.as_ref(),
                    &state.hub,
                    install_id,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn rexscript_set_module_enabled(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let request: SetModuleEnabledRequest = decode(&request_json)?;
            encode(
                rex_core::rexscript::api::rexscript_set_module_enabled(
                    state.events.as_ref(),
                    &state.hub,
                    request,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn rexscript_uninstall_module(&self, install_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::rexscript::api::rexscript_uninstall_module(
                    state.events.as_ref(),
                    &state.hub,
                    install_id,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn rexscript_get_module_params(&self, install_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::rexscript::api::rexscript_get_module_params(&state.hub, install_id)
                    .await?,
            )
        })
        .await
    }

    pub async fn rexscript_set_module_params(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let request: SetModuleParamsRequest = decode(&request_json)?;
            encode(
                rex_core::rexscript::api::rexscript_set_module_params(
                    state.events.as_ref(),
                    &state.hub,
                    request,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn rexscript_clear_caches(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let request: ClearCachesRequest = decode(&request_json)?;
            encode(rex_core::rexscript::api::rexscript_clear_caches(&state.hub, request).await?)
        })
        .await
    }

    pub async fn rexscript_get_tmdb_config(&self) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::rexscript::api::rexscript_get_tmdb_config(&state.hub).await?)
        })
        .await
    }

    pub async fn rexscript_set_tmdb_config(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let request: SetTmdbConfigRequest = decode(&request_json)?;
            encode(
                rex_core::rexscript::api::rexscript_set_tmdb_config(
                    state.events.as_ref(),
                    &state.hub,
                    request,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn rexscript_list(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let request: InvokeListRequest = decode(&request_json)?;
            encode(rex_core::rexscript::api::rexscript_list(&state.hub, request).await?)
        })
        .await
    }

    pub async fn rexscript_search(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let request: InvokeSearchRequest = decode(&request_json)?;
            encode(rex_core::rexscript::api::rexscript_search(&state.hub, request).await?)
        })
        .await
    }

    pub async fn rexscript_detail(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let request: InvokeDetailRequest = decode(&request_json)?;
            encode(rex_core::rexscript::api::rexscript_detail(&state.hub, request).await?)
        })
        .await
    }

    pub async fn rexscript_resolve_stream(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let request: InvokeStreamRequest = decode(&request_json)?;
            encode(rex_core::rexscript::api::rexscript_resolve_stream(&state.hub, request).await?)
        })
        .await
    }
}

type MediaParams = std::collections::HashMap<String, String>;

#[derive(uniffi::Record)]
pub struct RexSubtitleFile {
    pub file_path: String,
    pub display_name: String,
    pub language: Option<String>,
}

#[uniffi::export]
impl RexCoreHandle {
    pub async fn rexscript_search_danmu(
        &self,
        install_id: String,
        generation: u64,
        params_json: String,
        locale: Option<String>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let params: MediaParams = decode(&params_json)?;
            encode(
                state
                    .hub
                    .invoke_danmu_search_player(
                        &install_id,
                        generation,
                        params,
                        locale,
                        rex_core::request::token(),
                    )
                    .await?,
            )
        })
        .await
    }

    pub async fn rexscript_get_danmu_detail(
        &self,
        install_id: String,
        generation: u64,
        anime_ref: String,
        params_json: String,
        locale: Option<String>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                state
                    .hub
                    .invoke_danmu_detail_player(
                        &install_id,
                        generation,
                        &anime_ref,
                        decode(&params_json)?,
                        locale,
                        rex_core::request::token(),
                    )
                    .await?,
            )
        })
        .await
    }

    pub async fn rexscript_get_danmu_comments(
        &self,
        install_id: String,
        generation: u64,
        episode_ref: Option<String>,
        params_json: String,
        locale: Option<String>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                state
                    .hub
                    .invoke_danmu_comments_player(
                        &install_id,
                        generation,
                        episode_ref.as_deref(),
                        decode(&params_json)?,
                        locale,
                        rex_core::request::token(),
                    )
                    .await?,
            )
        })
        .await
    }

    pub async fn rexscript_list_subtitles(
        &self,
        install_id: String,
        generation: u64,
        params_json: String,
        locale: Option<String>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let (_, views) = state
                .hub
                .invoke_subtitles(
                    &install_id,
                    generation,
                    decode(&params_json)?,
                    locale,
                    rex_core::request::token(),
                )
                .await?;
            encode(views)
        })
        .await
    }

    pub async fn rexscript_resolve_subtitle_file(
        &self,
        candidate_id: String,
        generation: u64,
        params_json: String,
    ) -> FfiResult<RexSubtitleFile> {
        self.run_on_rt(move |state| async move {
            let file = state
                .hub
                .materialize_subtitle_candidate(
                    &candidate_id,
                    generation,
                    decode(&params_json)?,
                    rex_core::request::token(),
                )
                .await?;
            Ok(RexSubtitleFile {
                file_path: file
                    .local_path
                    .into_os_string()
                    .into_string()
                    .map_err(|_| {
                        rex_core::error::AppError::internal("Subtitle path is not UTF-8")
                    })?,
                display_name: file.display_name,
                language: file.language,
            })
        })
        .await
    }

    /// Exchange a short-lived candidate for an authenticated loopback URL.
    pub async fn rexscript_open_stream(
        &self,
        candidate_id: String,
        generation: u64,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let candidate = state.hub.candidates().get_stream(&candidate_id)?;
            let _install_guard = state.hub.lock_install(&candidate.install_id).await;
            state
                .hub
                .verify_module_rev_active(&candidate.install_id, candidate.install_rev)
                .await?;
            let (_, url) = state
                .hub
                .media_proxy()
                .mint_lease(&candidate.source.url, &candidate.source.headers, generation)
                .await?;
            Ok(url)
        })
        .await
    }

    pub async fn rexscript_release_generation(&self, generation: u64) -> FfiResult<()> {
        self.run_on_rt(move |state| async move {
            state.hub.media_proxy().revoke_generation(generation);
            state
                .hub
                .candidates()
                .revoke_generation_candidates(generation);
            Ok(())
        })
        .await
    }
}
