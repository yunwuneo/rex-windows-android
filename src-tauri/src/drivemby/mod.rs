//! Drivemby Emby-compatible module: session registry, image proxy, sync outbox, and Tauri commands.

pub mod media_client;
pub mod models;
pub mod sync;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use reqwest::Client;
use serde::Deserialize;
use tauri::{AppHandle, State, WebviewWindow};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::error::{now_unix_ms, require_window_label, AppError, AppResult};
use crate::sources::raw_files::emit_library_source_changed;
use crate::storage::db::{CatalogRow, Db};
use crate::storage::secrets::SecretStore;
use crate::workspace::service_config::{
    list_service_configs_db, parse_proxy_url, ReverseProxyConfig,
};
use media_client::{
    build_api_client, build_http_clients, normalize_base_url, probe_server, DrivembySession,
    ProbeResult,
};
use models::{
    CatalogView, GenreListDto, ItemDto, ItemListDto, ItemsQueryParams, MediaSourceDto,
    PersonDetailDto, PlaybackHistoryDto, PlaybackInfoDto, UpcomingListDto, UserDataDto,
};

/// Process-wide registry managing one `DrivembySession` per configured catalog.
#[derive(Clone)]
pub struct DrivembyRegistry {
    db: Db,
    secrets: SecretStore,
    api_client: Client,
    anon_https_client: Client,
    anon_http_client: Client,
    sessions: Arc<RwLock<SessionCache>>,
    app_handle: Option<AppHandle>,
}

#[derive(Default)]
struct SessionCache {
    generation: u64,
    catalogs: HashMap<String, Arc<DrivembySession>>,
}

impl DrivembyRegistry {
    pub fn new(db: Db, secrets: SecretStore, app_handle: Option<AppHandle>) -> AppResult<Self> {
        let (api_client, anon_https_client, anon_http_client) = build_http_clients()?;
        Ok(Self {
            db,
            secrets,
            api_client,
            anon_https_client,
            anon_http_client,
            sessions: Arc::new(RwLock::new(SessionCache::default())),
            app_handle,
        })
    }

    fn anon_client_for(&self, allow_http: bool) -> Client {
        if allow_http {
            self.anon_http_client.clone()
        } else {
            self.anon_https_client.clone()
        }
    }

    pub fn api_client(&self) -> &Client {
        &self.api_client
    }

    /// Return a cached `DrivembySession`, or hydrate it from `rex.db` + `SecretStore`.
    pub async fn get_or_load_session(
        &self,
        catalog_id: &str,
    ) -> AppResult<Option<Arc<DrivembySession>>> {
        loop {
            let generation = {
                let cache = self.sessions.read().unwrap_or_else(|p| p.into_inner());
                if let Some(session) = cache.catalogs.get(catalog_id) {
                    return Ok(Some(session.clone()));
                }
                cache.generation
            };
            let Some(row) = self.db.get_catalog(catalog_id).await? else {
                return Ok(None);
            };
            let session = self.build_ephemeral_session(&row).await;
            let mut cache = self.sessions.write().unwrap_or_else(|p| p.into_inner());
            if generation != cache.generation {
                continue;
            }
            return Ok(Some(
                cache
                    .catalogs
                    .entry(catalog_id.to_string())
                    .or_insert(session?)
                    .clone(),
            ));
        }
    }

    pub async fn require_session(&self, catalog_id: &str) -> AppResult<Arc<DrivembySession>> {
        self.get_or_load_session(catalog_id).await?.ok_or_else(|| {
            AppError::non_retryable(
                "drivemby.catalogNotFound",
                format!("Drivemby catalog '{catalog_id}' not found"),
            )
        })
    }

    pub fn evict_session(&self, catalog_id: &str) {
        let mut cache = self.sessions.write().unwrap_or_else(|p| p.into_inner());
        cache.generation = cache.generation.wrapping_add(1);
        cache.catalogs.remove(catalog_id);
    }

    pub(crate) fn invalidate_proxy_sessions(&self, catalog_ids: Option<&HashSet<String>>) {
        let mut cache = self.sessions.write().unwrap_or_else(|p| p.into_inner());
        cache.generation = cache.generation.wrapping_add(1);
        match catalog_ids {
            Some(ids) => cache.catalogs.retain(|id, _| !ids.contains(id)),
            None => cache.catalogs.clear(),
        }
    }

    async fn api_client_for(&self, catalog_id: &str) -> AppResult<Client> {
        let enabled = self
            .db
            .get_setting_raw("proxy.enabled")
            .await?
            .is_some_and(|record| record.value.as_bool() == Some(true));
        if !enabled {
            return Ok(self.api_client.clone());
        }
        for row in list_service_configs_db(&self.db, Some("reverse_proxy".into())).await? {
            let Ok(config) = serde_json::from_value::<ReverseProxyConfig>(row.config) else {
                continue;
            };
            if config.enabled != Some(true)
                || !config
                    .bound_catalog_ids
                    .is_some_and(|ids| ids.iter().any(|id| id == catalog_id))
            {
                continue;
            }
            let url = parse_proxy_url(config.proxy_url.as_deref().unwrap_or_default())?;
            let mut proxy = reqwest::Proxy::all(url)
                .map_err(|_| {
                    AppError::non_retryable("service.proxyInvalidUrl", "Invalid catalog proxy URL")
                })?
                .no_proxy(reqwest::NoProxy::from_string("localhost,127.0.0.0/8,::1"));
            if let Some(reference) = row.secret_ref {
                let password = self.secrets.get(&reference).await?;
                proxy = proxy.basic_auth(
                    config.username.as_deref().unwrap_or_default(),
                    password.as_str(),
                );
            }
            return build_api_client(Some(proxy));
        }
        Ok(self.api_client.clone())
    }

    async fn build_ephemeral_session(&self, row: &CatalogRow) -> AppResult<Arc<DrivembySession>> {
        let client = self.api_client_for(&row.id).await?;
        Ok(Arc::new(
            DrivembySession::from_catalog(
                row,
                client,
                self.anon_client_for(row.allow_http),
                self.db.clone(),
                self.secrets.clone(),
                self.app_handle.clone(),
            )
            .await,
        ))
    }
}

// ---------------------------------------------------------------------------
// Tauri Commands
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrivembyProbeInput {
    pub server_url: String,
    pub allow_http: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrivembyLoginInput {
    pub catalog_id: Option<String>,
    pub name: Option<String>,
    pub server_url: String,
    pub allow_http: Option<bool>,
    pub email: String,
    pub password: String,
    pub prefer_original_strm: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrivembyUpdatePasswordInput {
    pub catalog_id: String,
    pub password: String,
    pub name: Option<String>,
    pub prefer_original_strm: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrivembyUpdateCatalogMetaInput {
    pub catalog_id: String,
    pub name: Option<String>,
    pub prefer_original_strm: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrivembyHistoryQuery {
    pub catalog_id: String,
    pub cursor: Option<String>,
    pub start_index: Option<i64>,
    pub limit: Option<u32>,
    pub search_term: Option<String>,
    pub item_id: Option<String>,
}

/// Probe a Drivemby/Emby server URL to verify connectivity and resolve `/emby` prefix.
#[tauri::command]
pub async fn drivemby_probe(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    input: DrivembyProbeInput,
) -> AppResult<ProbeResult> {
    require_window_label(&window, &["main", "settings"], "drivemby_probe")?;
    probe_server(
        registry.api_client(),
        &input.server_url,
        input.allow_http.unwrap_or(false),
    )
    .await
}

/// List all configured Drivemby catalogs (redacted, no secrets).
#[tauri::command]
pub async fn drivemby_catalog_list(
    window: WebviewWindow,
    db: State<'_, Db>,
) -> AppResult<Vec<CatalogView>> {
    require_window_label(&window, &["main", "settings"], "drivemby_catalog_list")?;
    let rows = db.list_catalogs().await?;
    Ok(rows.into_iter().map(CatalogView::from).collect())
}

/// Create or authenticate a Drivemby catalog with email + connection password.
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

    // Immediately wrap incoming plaintext password in `Zeroizing` (§3).
    let password = Zeroizing::new(input.password);
    let email = input.email.trim().to_string();
    if email.is_empty() {
        return Err(AppError::invalid_arg(
            "Email and connection password cannot be empty",
        ));
    }

    let allow_http = input.allow_http.unwrap_or(false);

    if let Some(existing_id) = input.catalog_id.as_deref().filter(|s| !s.trim().is_empty()) {
        let existing = db.get_catalog(existing_id).await?.ok_or_else(|| {
            AppError::non_retryable("drivemby.catalogNotFound", "Catalog not found")
        })?;
        let updated_name = input
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&existing.name)
            .to_string();
        let updated_prefer_strm = input
            .prefer_original_strm
            .unwrap_or(existing.prefer_original_strm);

        // Manage mode with empty password: allow saving metadata when endpoint, email, and auth state are unchanged (M7).
        if password.is_empty() {
            let normalized_input_url = normalize_base_url(&input.server_url, allow_http)?;
            let same_url = normalized_input_url == existing.server_url
                || normalized_input_url == existing.latest_server_url;
            let same_email = email == existing.user_name;
            let same_http = allow_http == existing.allow_http;
            if same_url && same_email && same_http && existing.auth_state == "ok" {
                db.update_catalog_meta(existing.id.clone(), updated_name, updated_prefer_strm)
                    .await?;
                let updated = db
                    .get_catalog(&existing.id)
                    .await?
                    .ok_or_else(|| AppError::internal("Catalog missing after metadata update"))?;
                emit_library_source_changed(&app, "catalog", "updated", updated.id.clone());
                return Ok(CatalogView::from(updated));
            }
            return Err(AppError::invalid_arg(
                "Connection password is required when signing in or changing server/account",
            ));
        }

        let resolved_url = match probe_server(
            &registry.api_client_for(existing_id).await?,
            &input.server_url,
            allow_http,
        )
        .await
        {
            Ok(p) => p.resolved_base_url,
            Err(_) => normalize_base_url(&input.server_url, allow_http)?,
        };

        let mut provisional = existing.clone();
        provisional.name = updated_name.clone();
        provisional.server_url = resolved_url.clone();
        provisional.latest_server_url = resolved_url.clone();
        provisional.allow_http = allow_http;
        provisional.user_name = email.clone();
        provisional.prefer_original_strm = updated_prefer_strm;

        // Authenticate against the updated endpoint first; if auth fails, existing DB row & session stay intact.
        let session = registry.build_ephemeral_session(&provisional).await?;
        session
            .authenticate_with_password(&email, password, &updated_name)
            .await?;

        db.update_catalog_connection_fields(
            existing.id.clone(),
            updated_name,
            resolved_url.clone(),
            session.active_base_url(),
            allow_http,
            email,
            updated_prefer_strm,
        )
        .await?;
        registry.evict_session(&existing.id);
        sync_worker.wake();

        let updated = db
            .get_catalog(&existing.id)
            .await?
            .ok_or_else(|| AppError::internal("Catalog missing after login"))?;
        emit_library_source_changed(&app, "catalog", "updated", updated.id.clone());
        return Ok(CatalogView::from(updated));
    }

    if password.is_empty() {
        return Err(AppError::invalid_arg(
            "Email and connection password cannot be empty",
        ));
    }

    let resolved_url =
        match probe_server(registry.api_client(), &input.server_url, allow_http).await {
            Ok(p) => p.resolved_base_url,
            Err(_) => normalize_base_url(&input.server_url, allow_http)?,
        };

    let catalog_id = Uuid::new_v4().to_string();
    let catalog_name = input
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Drivemby")
        .to_string();
    let now = now_unix_ms();
    let row = CatalogRow {
        id: catalog_id.clone(),
        kind: "drivemby".to_string(),
        name: catalog_name.clone(),
        server_url: resolved_url.clone(),
        latest_server_url: resolved_url,
        backup_urls: Vec::new(),
        allow_http,
        user_name: email.clone(),
        user_id: String::new(),
        server_id: String::new(),
        device_id: Uuid::new_v4().to_string(),
        password_ref: None,
        token_ref: None,
        auth_state: "needs_login".to_string(),
        prefer_original_strm: input.prefer_original_strm.unwrap_or(false),
        rev: 1,
        created_at: now,
        modified_at: now,
        deleted_at: None,
    };
    db.insert_catalog(row).await?;

    let session = registry.require_session(&catalog_id).await?;
    if let Err(err) = session
        .authenticate_with_password(&email, password, &catalog_name)
        .await
    {
        // Brand-new catalog failed initial login -> clean up the stub row.
        registry.evict_session(&catalog_id);
        let _ = db.delete_catalog(catalog_id).await;
        return Err(err);
    }

    sync_worker.wake();
    let updated = db
        .get_catalog(&catalog_id)
        .await?
        .ok_or_else(|| AppError::internal("Catalog missing after login"))?;
    emit_library_source_changed(&app, "catalog", "created", updated.id.clone());
    Ok(CatalogView::from(updated))
}

/// Update password for an existing catalog (clears sticky `PasswordInvalid` state).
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
    let password = Zeroizing::new(input.password);
    if password.is_empty() {
        return Err(AppError::invalid_arg("Password cannot be empty"));
    }
    let row = db
        .get_catalog(&input.catalog_id)
        .await?
        .ok_or_else(|| AppError::non_retryable("drivemby.catalogNotFound", "Catalog not found"))?;
    let updated_name = input
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&row.name)
        .to_string();
    let updated_prefer_strm = input
        .prefer_original_strm
        .unwrap_or(row.prefer_original_strm);
    let session = registry.require_session(&input.catalog_id).await?;
    session
        .authenticate_with_password(&row.user_name, password, &updated_name)
        .await?;
    if updated_name != row.name || updated_prefer_strm != row.prefer_original_strm {
        db.update_catalog_meta(row.id.clone(), updated_name, updated_prefer_strm)
            .await?;
    }
    sync_worker.wake();
    let updated = db
        .get_catalog(&input.catalog_id)
        .await?
        .ok_or_else(|| AppError::internal("Catalog missing after password update"))?;
    emit_library_source_changed(&app, "catalog", "updated", updated.id.clone());
    Ok(CatalogView::from(updated))
}

/// Update catalog display metadata (`name`, `preferOriginalStrm`) without forcing re-login (M7).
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
    let existing = db
        .get_catalog(&input.catalog_id)
        .await?
        .ok_or_else(|| AppError::non_retryable("drivemby.catalogNotFound", "Catalog not found"))?;
    let updated_name = input
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&existing.name)
        .to_string();
    let updated_prefer_strm = input
        .prefer_original_strm
        .unwrap_or(existing.prefer_original_strm);
    db.update_catalog_meta(existing.id.clone(), updated_name, updated_prefer_strm)
        .await?;
    let updated = db
        .get_catalog(&existing.id)
        .await?
        .ok_or_else(|| AppError::internal("Catalog missing after metadata update"))?;
    emit_library_source_changed(&app, "catalog", "updated", updated.id.clone());
    Ok(CatalogView::from(updated))
}

/// Logout from a Drivemby catalog (`POST /Sessions/Logout` + clear token).
#[tauri::command]
pub async fn drivemby_logout(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
) -> AppResult<()> {
    require_window_label(&window, &["main", "settings"], "drivemby_logout")?;
    let session = registry.require_session(&catalog_id).await?;
    session.logout().await
}

/// Delete a catalog: remove DB row FIRST, then delete CredMan password/token credentials (§3).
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
    if let Ok(Some(session)) = registry.get_or_load_session(&catalog_id).await {
        let _ = session.logout().await;
    }
    registry.evict_session(&catalog_id);
    if let Some(deleted) = db.delete_catalog(catalog_id.clone()).await? {
        registry.evict_session(&catalog_id);
        emit_library_source_changed(&app, "catalog", "deleted", catalog_id);
        if let Some(pw_ref) = deleted.password_ref {
            let _ = secrets.delete(&pw_ref).await;
        }
        if let Some(tok_ref) = deleted.token_ref {
            let _ = secrets.delete(&tok_ref).await;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn drivemby_get_views(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
) -> AppResult<ItemListDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_views")?;
    let session = registry.require_session(&catalog_id).await?;
    session.get_views().await
}

#[tauri::command]
pub async fn drivemby_get_items(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    params: Option<ItemsQueryParams>,
) -> AppResult<ItemListDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_items")?;
    let session = registry.require_session(&catalog_id).await?;
    session.get_items(&params.unwrap_or_default()).await
}

#[tauri::command]
pub async fn drivemby_get_item(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    item_id: String,
) -> AppResult<ItemDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_item")?;
    let session = registry.require_session(&catalog_id).await?;
    session.get_item(&item_id).await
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
    let session = registry.require_session(&catalog_id).await?;
    session.get_latest(parent_id.as_deref(), limit).await
}

#[tauri::command]
pub async fn drivemby_get_seasons(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    series_id: String,
) -> AppResult<ItemListDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_seasons")?;
    let session = registry.require_session(&catalog_id).await?;
    session.get_seasons(&series_id).await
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
    let session = registry.require_session(&catalog_id).await?;
    session
        .get_episodes(&series_id, &params.unwrap_or_default())
        .await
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
    let session = registry.require_session(&catalog_id).await?;
    session.get_next_up(series_id.as_deref(), limit).await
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
    let session = registry.require_session(&catalog_id).await?;
    session.get_resume(start_index, limit).await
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
    let session = registry.require_session(&catalog_id).await?;
    session.hide_from_resume(&item_id, hide).await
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
    let session = registry.require_session(&catalog_id).await?;
    session.set_favorite(&item_id, favorite).await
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
    let session = registry.require_session(&catalog_id).await?;
    session.set_played(&item_id, played).await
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
    let session = registry.require_session(&catalog_id).await?;
    session.set_watchlist(&item_id, watchlisted).await
}

#[tauri::command]
pub async fn drivemby_get_watchlist(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    params: Option<ItemsQueryParams>,
) -> AppResult<ItemListDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_watchlist")?;
    let session = registry.require_session(&catalog_id).await?;
    session.get_watchlist(&params.unwrap_or_default()).await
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
    let session = registry.require_session(&query.catalog_id).await?;
    session
        .get_playback_history(
            query.cursor.as_deref(),
            query.start_index,
            query.limit,
            query.search_term.as_deref(),
            query.item_id.as_deref(),
        )
        .await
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
    let session = registry.require_session(&catalog_id).await?;
    session.delete_playback_history(&history_id).await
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
    let session = registry.require_session(&catalog_id).await?;
    session.clear_playback_history(before.as_deref()).await
}

/// Inspect available media sources for an item (redacted DTO without raw stream URLs/tokens).
#[tauri::command]
pub async fn drivemby_get_playback_info(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    item_id: String,
    media_source_id: Option<String>,
) -> AppResult<PlaybackInfoDto> {
    require_window_label(&window, &["main", "settings"], "drivemby_get_playback_info")?;
    let session = registry.require_session(&catalog_id).await?;
    let wire = session
        .get_playback_info(&item_id, media_source_id.as_deref())
        .await?;
    Ok(PlaybackInfoDto {
        media_sources: wire
            .media_sources
            .into_iter()
            .map(MediaSourceDto::from)
            .collect(),
        play_session_id: wire.play_session_id,
        error_code: wire.error_code,
    })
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
    let session = registry.require_session(&catalog_id).await?;
    session.get_similar(&item_id, limit).await
}

#[tauri::command]
pub async fn drivemby_get_person_detail(
    window: WebviewWindow,
    registry: State<'_, DrivembyRegistry>,
    catalog_id: String,
    person_id: String,
) -> AppResult<PersonDetailDto> {
    require_window_label(&window, &["main"], "drivemby_get_person_detail")?;
    let session = registry.require_session(&catalog_id).await?;
    session.get_person_detail(&person_id).await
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
    let session = registry.require_session(&catalog_id).await?;
    session
        .get_person_items(&person_id, &params.unwrap_or_default())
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
    let session = registry.require_session(&catalog_id).await?;
    session.get_upcoming(start_index, limit).await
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
    let session = registry.require_session(&catalog_id).await?;
    session
        .get_genres(parent_id.as_deref(), start_index, limit)
        .await
}

/// Re-export `ImageProxyService` for `rex-img://` protocol handler registration in `lib.rs`.
pub use media_client::parse_rex_img_uri;
pub use media_client::ImageProxyService as DrivembyImageProxy;
