use super::{decode, encode, FfiResult, RexCoreHandle};
use rex_core::drivemby::{
    models::ItemsQueryParams, DrivembyHistoryQuery, DrivembyLoginInput, DrivembyProbeInput,
    DrivembyUpdateCatalogMetaInput, DrivembyUpdatePasswordInput,
};

#[uniffi::export]
impl RexCoreHandle {
    pub async fn drivemby_probe(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let input: DrivembyProbeInput = decode(&request_json)?;
            encode(rex_core::drivemby::api::drivemby_probe(&state.registry, input).await?)
        })
        .await
    }

    pub async fn drivemby_catalog_list(&self) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::drivemby::api::drivemby_catalog_list(&state.db).await?)
        })
        .await
    }

    pub async fn drivemby_login(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let input: DrivembyLoginInput = decode(&request_json)?;
            encode(
                rex_core::drivemby::api::drivemby_login(
                    state.events.as_ref(),
                    &state.db,
                    &state.registry,
                    &state.sync_worker,
                    input,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_update_password(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let input: DrivembyUpdatePasswordInput = decode(&request_json)?;
            encode(
                rex_core::drivemby::api::drivemby_update_password(
                    state.events.as_ref(),
                    &state.db,
                    &state.registry,
                    &state.sync_worker,
                    input,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_update_catalog_meta(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let input: DrivembyUpdateCatalogMetaInput = decode(&request_json)?;
            encode(
                rex_core::drivemby::api::drivemby_update_catalog_meta(
                    state.events.as_ref(),
                    &state.db,
                    input,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_logout(&self, catalog_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::drivemby::api::drivemby_logout(&state.registry, catalog_id).await?)
        })
        .await
    }

    pub async fn drivemby_catalog_delete(&self, catalog_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_catalog_delete(
                    state.events.as_ref(),
                    &state.db,
                    &state.secrets,
                    &state.registry,
                    catalog_id,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_get_views(&self, catalog_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::drivemby::api::drivemby_get_views(&state.registry, catalog_id).await?)
        })
        .await
    }

    pub async fn drivemby_get_items(
        &self,
        catalog_id: String,
        request_json: String,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let params: Option<ItemsQueryParams> = decode(&request_json)?;
            encode(
                rex_core::drivemby::api::drivemby_get_items(&state.registry, catalog_id, params)
                    .await?,
            )
        })
        .await
    }

    pub async fn drivemby_get_item(
        &self,
        catalog_id: String,
        item_id: String,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_get_item(&state.registry, catalog_id, item_id)
                    .await?,
            )
        })
        .await
    }

    pub async fn drivemby_get_latest(
        &self,
        catalog_id: String,
        parent_id: Option<String>,
        limit: Option<u32>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_get_latest(
                    &state.registry,
                    catalog_id,
                    parent_id,
                    limit,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_get_seasons(
        &self,
        catalog_id: String,
        series_id: String,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_get_seasons(
                    &state.registry,
                    catalog_id,
                    series_id,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_get_episodes(
        &self,
        catalog_id: String,
        series_id: String,
        request_json: String,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let params: Option<ItemsQueryParams> = decode(&request_json)?;
            encode(
                rex_core::drivemby::api::drivemby_get_episodes(
                    &state.registry,
                    catalog_id,
                    series_id,
                    params,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_get_next_up(
        &self,
        catalog_id: String,
        series_id: Option<String>,
        limit: Option<u32>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_get_next_up(
                    &state.registry,
                    catalog_id,
                    series_id,
                    limit,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_get_resume(
        &self,
        catalog_id: String,
        start_index: Option<i64>,
        limit: Option<u32>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_get_resume(
                    &state.registry,
                    catalog_id,
                    start_index,
                    limit,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_hide_from_resume(
        &self,
        catalog_id: String,
        item_id: String,
        hide: bool,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_hide_from_resume(
                    &state.registry,
                    catalog_id,
                    item_id,
                    hide,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_set_favorite(
        &self,
        catalog_id: String,
        item_id: String,
        favorite: bool,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_set_favorite(
                    &state.registry,
                    catalog_id,
                    item_id,
                    favorite,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_set_played(
        &self,
        catalog_id: String,
        item_id: String,
        played: bool,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_set_played(
                    &state.registry,
                    catalog_id,
                    item_id,
                    played,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_set_watchlist(
        &self,
        catalog_id: String,
        item_id: String,
        watchlisted: bool,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_set_watchlist(
                    &state.registry,
                    catalog_id,
                    item_id,
                    watchlisted,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_get_watchlist(
        &self,
        catalog_id: String,
        request_json: String,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let params: Option<ItemsQueryParams> = decode(&request_json)?;
            encode(
                rex_core::drivemby::api::drivemby_get_watchlist(
                    &state.registry,
                    catalog_id,
                    params,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_get_playback_history(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let query: DrivembyHistoryQuery = decode(&request_json)?;
            encode(
                rex_core::drivemby::api::drivemby_get_playback_history(&state.registry, query)
                    .await?,
            )
        })
        .await
    }

    pub async fn drivemby_delete_playback_history(
        &self,
        catalog_id: String,
        history_id: String,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_delete_playback_history(
                    &state.registry,
                    catalog_id,
                    history_id,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_clear_playback_history(
        &self,
        catalog_id: String,
        before: Option<String>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_clear_playback_history(
                    &state.registry,
                    catalog_id,
                    before,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_get_playback_info(
        &self,
        catalog_id: String,
        item_id: String,
        media_source_id: Option<String>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_get_playback_info(
                    &state.registry,
                    catalog_id,
                    item_id,
                    media_source_id,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_get_similar(
        &self,
        catalog_id: String,
        item_id: String,
        limit: Option<u32>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_get_similar(
                    &state.registry,
                    catalog_id,
                    item_id,
                    limit,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_get_person_detail(
        &self,
        catalog_id: String,
        person_id: String,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_get_person_detail(
                    &state.registry,
                    catalog_id,
                    person_id,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_get_person_items(
        &self,
        catalog_id: String,
        person_id: String,
        request_json: String,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let params: Option<ItemsQueryParams> = decode(&request_json)?;
            encode(
                rex_core::drivemby::api::drivemby_get_person_items(
                    &state.registry,
                    catalog_id,
                    person_id,
                    params,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_get_upcoming(
        &self,
        catalog_id: String,
        start_index: Option<i64>,
        limit: Option<u32>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_get_upcoming(
                    &state.registry,
                    catalog_id,
                    start_index,
                    limit,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn drivemby_get_genres(
        &self,
        catalog_id: String,
        parent_id: Option<String>,
        start_index: Option<i64>,
        limit: Option<u32>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::drivemby::api::drivemby_get_genres(
                    &state.registry,
                    catalog_id,
                    parent_id,
                    start_index,
                    limit,
                )
                .await?,
            )
        })
        .await
    }
}

#[derive(uniffi::Record)]
pub struct RexImgFileResult {
    pub file_path: String,
    pub content_type: String,
    pub is_immutable: bool,
}

#[uniffi::export]
impl RexCoreHandle {
    pub async fn drivemby_report_playback_event(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            state
                .sync_worker
                .report_playback_event(decode(&request_json)?)
                .await?;
            encode(())
        })
        .await
    }

    pub async fn fetch_rex_img_file(&self, uri: String) -> FfiResult<RexImgFileResult> {
        self.run_on_rt(move |state| async move {
            let route = rex_core::drivemby::image_route::parse_rex_img_route(&uri)?;
            let (path, content_type, is_immutable) = state
                .images
                .fetch_file(&state.registry, state.hub.net(), route)
                .await?;
            Ok(RexImgFileResult {
                file_path: path
                    .into_os_string()
                    .into_string()
                    .map_err(|_| rex_core::error::AppError::internal("Image path is not UTF-8"))?,
                content_type,
                is_immutable,
            })
        })
        .await
    }
}
