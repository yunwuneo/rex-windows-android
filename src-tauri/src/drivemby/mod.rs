pub mod media_client;
pub mod models;
pub mod sync;

pub use rex_core::drivemby::*;

use crate::error::{require_window_label, AppResult};
use crate::storage::{db::Db, secrets::SecretStore};
use media_client::ProbeResult;
use models::{
    CatalogView, GenreListDto, ItemDto, ItemListDto, ItemsQueryParams, PersonDetailDto,
    PlaybackHistoryDto, PlaybackInfoDto, UpcomingListDto, UserDataDto,
};
use tauri::{AppHandle, State, WebviewWindow};

#[tauri::command]
pub async fn drivemby_probe(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    input: DrivembyProbeInput,
) -> AppResult<ProbeResult> {
    require_window_label(&window, &["main", "settings"], "drivemby_probe")?;
    rex_core::drivemby::api::drivemby_probe(&registry, input).await
}

#[tauri::command]
pub async fn drivemby_catalog_list(
    window: WebviewWindow,
    db: State<'_, Db>,
) -> AppResult<Vec<CatalogView>> {
    require_window_label(&window, &["main", "settings"], "drivemby_catalog_list")?;
    rex_core::drivemby::api::drivemby_catalog_list(&db).await
}

#[tauri::command]
pub async fn drivemby_login(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    registry: State<'_, DrivembyRegistry>,
    sync_worker: State<'_, sync::SyncOutboxWorker>,
    input: DrivembyLoginInput,
) -> AppResult<CatalogView> {
    require_window_label(&window, &["main", "settings"], "drivemby_login")?;
    rex_core::drivemby::api::drivemby_login(
        &crate::events::TauriEventSink::new(app),
        &db,
        &registry,
        &sync_worker,
        input,
    )
    .await
}

#[tauri::command]
pub async fn drivemby_update_password(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    registry: State<'_, DrivembyRegistry>,
    sync_worker: State<'_, sync::SyncOutboxWorker>,
    input: DrivembyUpdatePasswordInput,
) -> AppResult<CatalogView> {
    require_window_label(&window, &["main", "settings"], "drivemby_update_password")?;
    rex_core::drivemby::api::drivemby_update_password(
        &crate::events::TauriEventSink::new(app),
        &db,
        &registry,
        &sync_worker,
        input,
    )
    .await
}

#[tauri::command]
pub async fn drivemby_update_catalog_meta(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    input: DrivembyUpdateCatalogMetaInput,
) -> AppResult<CatalogView> {
    require_window_label(
        &window,
        &["main", "settings"],
        "drivemby_update_catalog_meta",
    )?;
    rex_core::drivemby::api::drivemby_update_catalog_meta(
        &crate::events::TauriEventSink::new(app),
        &db,
        input,
    )
    .await
}

#[tauri::command]
pub async fn drivemby_logout(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
) -> AppResult<()> {
    require_window_label(&window, &["main", "settings"], "drivemby_logout")?;
    rex_core::drivemby::api::drivemby_logout(&registry, catalog_id).await
}

#[tauri::command]
pub async fn drivemby_catalog_delete(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    secrets: State<'_, SecretStore>,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
) -> AppResult<()> {
    require_window_label(&window, &["main", "settings"], "drivemby_catalog_delete")?;
    rex_core::drivemby::api::drivemby_catalog_delete(
        &crate::events::TauriEventSink::new(app),
        &db,
        &secrets,
        &registry,
        catalog_id,
    )
    .await
}

#[tauri::command]
pub async fn drivemby_get_views(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
) -> AppResult<ItemListDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_views")?;
    rex_core::drivemby::api::drivemby_get_views(&registry, catalog_id).await
}

#[tauri::command]
pub async fn drivemby_get_items(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    params: Option<ItemsQueryParams>,
) -> AppResult<ItemListDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_items")?;
    rex_core::drivemby::api::drivemby_get_items(&registry, catalog_id, params).await
}

#[tauri::command]
pub async fn drivemby_get_item(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    item_id: String,
) -> AppResult<ItemDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_item")?;
    rex_core::drivemby::api::drivemby_get_item(&registry, catalog_id, item_id).await
}

#[tauri::command]
pub async fn drivemby_get_latest(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    parent_id: Option<String>,
    limit: Option<u32>,
) -> AppResult<Vec<ItemDto>> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_latest")?;
    rex_core::drivemby::api::drivemby_get_latest(&registry, catalog_id, parent_id, limit).await
}

#[tauri::command]
pub async fn drivemby_get_seasons(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    series_id: String,
) -> AppResult<ItemListDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_seasons")?;
    rex_core::drivemby::api::drivemby_get_seasons(&registry, catalog_id, series_id).await
}

#[tauri::command]
pub async fn drivemby_get_episodes(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    series_id: String,
    params: Option<ItemsQueryParams>,
) -> AppResult<ItemListDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_episodes")?;
    rex_core::drivemby::api::drivemby_get_episodes(&registry, catalog_id, series_id, params).await
}

#[tauri::command]
pub async fn drivemby_get_next_up(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    series_id: Option<String>,
    limit: Option<u32>,
) -> AppResult<ItemListDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_next_up")?;
    rex_core::drivemby::api::drivemby_get_next_up(&registry, catalog_id, series_id, limit).await
}

#[tauri::command]
pub async fn drivemby_get_resume(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    start_index: Option<i64>,
    limit: Option<u32>,
) -> AppResult<ItemListDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_resume")?;
    rex_core::drivemby::api::drivemby_get_resume(&registry, catalog_id, start_index, limit).await
}

#[tauri::command]
pub async fn drivemby_hide_from_resume(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    item_id: String,
    hide: bool,
) -> AppResult<UserDataDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_hide_from_resume")?;
    rex_core::drivemby::api::drivemby_hide_from_resume(&registry, catalog_id, item_id, hide).await
}

#[tauri::command]
pub async fn drivemby_set_favorite(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    item_id: String,
    favorite: bool,
) -> AppResult<UserDataDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_set_favorite")?;
    rex_core::drivemby::api::drivemby_set_favorite(&registry, catalog_id, item_id, favorite).await
}

#[tauri::command]
pub async fn drivemby_set_played(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    item_id: String,
    played: bool,
) -> AppResult<UserDataDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_set_played")?;
    rex_core::drivemby::api::drivemby_set_played(&registry, catalog_id, item_id, played).await
}

#[tauri::command]
pub async fn drivemby_set_watchlist(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    item_id: String,
    watchlisted: bool,
) -> AppResult<UserDataDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_set_watchlist")?;
    rex_core::drivemby::api::drivemby_set_watchlist(&registry, catalog_id, item_id, watchlisted)
        .await
}

#[tauri::command]
pub async fn drivemby_get_watchlist(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    params: Option<ItemsQueryParams>,
) -> AppResult<ItemListDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_watchlist")?;
    rex_core::drivemby::api::drivemby_get_watchlist(&registry, catalog_id, params).await
}

#[tauri::command]
pub async fn drivemby_get_playback_history(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    query: DrivembyHistoryQuery,
) -> AppResult<PlaybackHistoryDto> {
    require_window_label(
        &window,
        &["main", "settings"],
        "drivemby_get_playback_history",
    )?;
    rex_core::drivemby::api::drivemby_get_playback_history(&registry, query).await
}

#[tauri::command]
pub async fn drivemby_delete_playback_history(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    history_id: String,
) -> AppResult<()> {
    require_window_label(
        &window,
        &["main", "settings"],
        "drivemby_delete_playback_history",
    )?;
    rex_core::drivemby::api::drivemby_delete_playback_history(&registry, catalog_id, history_id)
        .await
}

#[tauri::command]
pub async fn drivemby_clear_playback_history(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    before: Option<String>,
) -> AppResult<()> {
    require_window_label(
        &window,
        &["main", "settings"],
        "drivemby_clear_playback_history",
    )?;
    rex_core::drivemby::api::drivemby_clear_playback_history(&registry, catalog_id, before).await
}

#[tauri::command]
pub async fn drivemby_get_playback_info(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    item_id: String,
    media_source_id: Option<String>,
) -> AppResult<PlaybackInfoDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_playback_info")?;
    rex_core::drivemby::api::drivemby_get_playback_info(
        &registry,
        catalog_id,
        item_id,
        media_source_id,
    )
    .await
}

#[tauri::command]
pub async fn drivemby_get_similar(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    item_id: String,
    limit: Option<u32>,
) -> AppResult<ItemListDto> {
    require_window_label(&window, &["main"], "drivemby_get_similar")?;
    rex_core::drivemby::api::drivemby_get_similar(&registry, catalog_id, item_id, limit).await
}

#[tauri::command]
pub async fn drivemby_get_person_detail(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    person_id: String,
) -> AppResult<PersonDetailDto> {
    require_window_label(&window, &["main"], "drivemby_get_person_detail")?;
    rex_core::drivemby::api::drivemby_get_person_detail(&registry, catalog_id, person_id).await
}

#[tauri::command]
pub async fn drivemby_get_person_items(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    person_id: String,
    params: Option<ItemsQueryParams>,
) -> AppResult<ItemListDto> {
    require_window_label(&window, &["main"], "drivemby_get_person_items")?;
    rex_core::drivemby::api::drivemby_get_person_items(&registry, catalog_id, person_id, params)
        .await
}

#[tauri::command]
pub async fn drivemby_get_upcoming(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    start_index: Option<i64>,
    limit: Option<u32>,
) -> AppResult<UpcomingListDto> {
    require_window_label(&window, &["main"], "drivemby_get_upcoming")?;
    rex_core::drivemby::api::drivemby_get_upcoming(&registry, catalog_id, start_index, limit).await
}

#[tauri::command]
pub async fn drivemby_get_genres(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    parent_id: Option<String>,
    start_index: Option<i64>,
    limit: Option<u32>,
) -> AppResult<GenreListDto> {
    require_window_label(&window, &["main"], "drivemby_get_genres")?;
    rex_core::drivemby::api::drivemby_get_genres(
        &registry,
        catalog_id,
        parent_id,
        start_index,
        limit,
    )
    .await
}
