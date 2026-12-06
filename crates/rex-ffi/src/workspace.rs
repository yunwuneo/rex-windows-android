use super::{decode, encode, FfiResult, RexCoreHandle};
use rex_core::{
    storage::SetSettingRequest,
    workspace::{
        boards::BoardSection,
        service_config::SecretAction,
        watch::{ReminderUpsertInput, SubscriptionUpsertInput},
    },
};
use serde_json::Value as JsonValue;

#[uniffi::export]
impl RexCoreHandle {
    pub async fn settings_get(&self, key: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::storage::api::settings_get(&state.db, key, "android").await?)
        })
        .await
    }

    pub async fn settings_get_all(&self) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::storage::api::settings_get_all(&state.db, "android").await?)
        })
        .await
    }

    pub async fn settings_set(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let request: SetSettingRequest = decode(&request_json)?;
            let response = rex_core::storage::api::settings_set(
                state.events.as_ref(),
                &state.db,
                request,
                "android",
            )
            .await?;
            if response.key == "proxy.enabled" {
                state.registry.invalidate_proxy_sessions(None);
            }
            encode(response)
        })
        .await
    }

    pub async fn settings_set_batch(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let items: Vec<SetSettingRequest> = decode(&request_json)?;
            let response = rex_core::storage::api::settings_set_batch(
                state.events.as_ref(),
                &state.db,
                items,
                "android",
            )
            .await?;
            if response.iter().any(|record| record.key == "proxy.enabled") {
                state.registry.invalidate_proxy_sessions(None);
            }
            encode(response)
        })
        .await
    }

    pub async fn settings_reset_group(&self, group: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let response = rex_core::storage::api::settings_reset_group(
                state.events.as_ref(),
                &state.db,
                group,
                "android",
            )
            .await?;
            if response.iter().any(|record| record.key == "proxy.enabled") {
                state.registry.invalidate_proxy_sessions(None);
            }
            encode(response)
        })
        .await
    }

    pub async fn board_list(&self, environment_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::workspace::boards::api::board_list(&state.db, environment_id).await?)
        })
        .await
    }

    pub async fn board_create(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Request {
                environment_id: String,
                name: String,
                sections: Option<Vec<BoardSection>>,
            }
            let Request {
                environment_id,
                name,
                sections,
            } = decode(&request_json)?;
            encode(
                rex_core::workspace::boards::api::board_create(
                    state.events.as_ref(),
                    &state.db,
                    environment_id,
                    name,
                    sections,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn board_update(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Request {
                board_id: String,
                name: Option<String>,
                locked: Option<bool>,
                sections: Option<Vec<BoardSection>>,
                expected_rev: i64,
            }
            let Request {
                board_id,
                name,
                locked,
                sections,
                expected_rev,
            } = decode(&request_json)?;
            encode(
                rex_core::workspace::boards::api::board_update(
                    state.events.as_ref(),
                    &state.db,
                    board_id,
                    name,
                    locked,
                    sections,
                    expected_rev,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn board_detach_subscription(
        &self,
        board_id: String,
        expected_rev: i64,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::boards::api::board_detach_subscription(
                    state.events.as_ref(),
                    &state.db,
                    board_id,
                    expected_rev,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn board_delete(&self, board_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::boards::api::board_delete(
                    state.events.as_ref(),
                    &state.db,
                    board_id,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn board_reorder(
        &self,
        environment_id: String,
        ordered_ids: Vec<String>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::boards::api::board_reorder(
                    state.events.as_ref(),
                    &state.db,
                    environment_id,
                    ordered_ids,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn board_duplicate(
        &self,
        board_id: String,
        target_environment_id: String,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::boards::api::board_duplicate(
                    state.events.as_ref(),
                    &state.db,
                    board_id,
                    target_environment_id,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn board_export(&self, board_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::workspace::boards::api::board_export(&state.db, board_id).await?)
        })
        .await
    }

    pub async fn board_import_json(
        &self,
        environment_id: String,
        raw_json: String,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::boards::api::board_import_json(
                    state.events.as_ref(),
                    &state.db,
                    environment_id,
                    raw_json,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn board_subscribe_url(
        &self,
        environment_id: String,
        url: String,
        name: Option<String>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::boards::api::board_subscribe_url(
                    state.events.as_ref(),
                    &state.db,
                    &state.hub,
                    environment_id,
                    url,
                    name,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn board_sync_subscribed(&self, board_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::boards::api::board_sync_subscribed(
                    state.events.as_ref(),
                    &state.db,
                    &state.hub,
                    board_id,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn environment_list(&self) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::workspace::environments::api::environment_list(&state.db).await?)
        })
        .await
    }

    pub async fn environment_create(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Request {
                name: String,
                avatar_id: Option<String>,
                sidebar_config: Option<JsonValue>,
            }
            let Request {
                name,
                avatar_id,
                sidebar_config,
            } = decode(&request_json)?;
            encode(
                rex_core::workspace::environments::api::environment_create(
                    state.events.as_ref(),
                    &state.db,
                    name,
                    avatar_id,
                    sidebar_config,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn environment_update(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Request {
                id: String,
                name: Option<String>,
                avatar_id: Option<String>,
                clear_custom_avatar: Option<bool>,
                active_board_id: Option<String>,
                sidebar_config: Option<JsonValue>,
                expected_rev: i64,
            }
            let Request {
                id,
                name,
                avatar_id,
                clear_custom_avatar,
                active_board_id,
                sidebar_config,
                expected_rev,
            } = decode(&request_json)?;
            encode(
                rex_core::workspace::environments::api::environment_update(
                    state.events.as_ref(),
                    &state.db,
                    id,
                    name,
                    avatar_id,
                    clear_custom_avatar,
                    active_board_id,
                    sidebar_config,
                    expected_rev,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn environment_delete(&self, id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::environments::api::environment_delete(
                    state.events.as_ref(),
                    &state.db,
                    id,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn environment_set_active(&self, id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::environments::api::environment_set_active(
                    state.events.as_ref(),
                    &state.db,
                    id,
                    "android",
                )
                .await?,
            )
        })
        .await
    }

    pub async fn environment_reorder(&self, ordered_ids: Vec<String>) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::environments::api::environment_reorder(
                    state.events.as_ref(),
                    &state.db,
                    ordered_ids,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn environment_save_route(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Request {
                environment_id: String,
                route: JsonValue,
            }
            let Request {
                environment_id,
                route,
            } = decode(&request_json)?;
            encode(
                rex_core::workspace::environments::api::environment_save_route(
                    &state.db,
                    environment_id,
                    route,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn service_config_list(&self, service_kind: Option<String>) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::service_config::api::service_config_list(
                    &state.db,
                    service_kind,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn service_config_get(&self, service_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::service_config::api::service_config_get(&state.db, service_id)
                    .await?,
            )
        })
        .await
    }

    pub async fn service_config_upsert(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Request {
                service_id: String,
                service_kind: String,
                config: JsonValue,
                secret_action: SecretAction,
                secret_value: Option<String>,
                secondary_secret_action: Option<SecretAction>,
                secondary_secret_value: Option<String>,
                expected_rev: Option<i64>,
            }
            let Request {
                service_id,
                service_kind,
                config,
                secret_action,
                secret_value,
                secondary_secret_action,
                secondary_secret_value,
                expected_rev,
            } = decode(&request_json)?;
            let response = rex_core::workspace::service_config::api::service_config_upsert(
                state.events.as_ref(),
                &state.db,
                &state.secrets,
                service_id,
                service_kind,
                config,
                secret_action,
                secret_value,
                secondary_secret_action,
                secondary_secret_value,
                expected_rev,
            )
            .await?;
            state.registry.invalidate_proxy_sessions(None);
            encode(response)
        })
        .await
    }

    pub async fn service_config_delete(&self, service_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let response = rex_core::workspace::service_config::api::service_config_delete(
                state.events.as_ref(),
                &state.db,
                &state.secrets,
                service_id,
            )
            .await?;
            state.registry.invalidate_proxy_sessions(None);
            encode(response)
        })
        .await
    }

    pub async fn service_config_test(
        &self,
        service_id: String,
        otp_code: Option<String>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::service_config::api::service_config_test(
                    &state.db,
                    &state.secrets,
                    service_id,
                    otp_code,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn search_history_list(
        &self,
        environment_id: String,
        limit: Option<u32>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::watch::api::search_history_list(
                    &state.db,
                    environment_id,
                    limit,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn search_history_add(
        &self,
        environment_id: String,
        query: String,
        source_scope: Option<String>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::watch::api::search_history_add(
                    &state.db,
                    environment_id,
                    query,
                    source_scope,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn search_history_delete(&self, id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::workspace::watch::api::search_history_delete(&state.db, id).await?)
        })
        .await
    }

    pub async fn search_history_clear(&self, environment_id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::watch::api::search_history_clear(&state.db, environment_id)
                    .await?,
            )
        })
        .await
    }

    pub async fn subscription_list(
        &self,
        environment_id: String,
        status: Option<String>,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::watch::api::subscription_list(
                    &state.db,
                    environment_id,
                    status,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn subscription_upsert(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let input: SubscriptionUpsertInput = decode(&request_json)?;
            encode(rex_core::workspace::watch::api::subscription_upsert(&state.db, input).await?)
        })
        .await
    }

    pub async fn subscription_delete(&self, id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::workspace::watch::api::subscription_delete(&state.db, id).await?)
        })
        .await
    }

    pub async fn reminder_list(&self, status: Option<String>) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::workspace::watch::api::reminder_list(&state.db, status).await?)
        })
        .await
    }

    pub async fn reminder_upsert(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let input: ReminderUpsertInput = decode(&request_json)?;
            encode(rex_core::workspace::watch::api::reminder_upsert(&state.db, input).await?)
        })
        .await
    }

    pub async fn reminder_dismiss(&self, id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::workspace::watch::api::reminder_dismiss(&state.db, id).await?)
        })
        .await
    }

    pub async fn download_list(&self, environment_id: Option<String>) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::workspace::watch::api::download_list(&state.db, environment_id).await?)
        })
        .await
    }

    pub async fn download_delete(&self, id: String, delete_local_file: bool) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::watch::api::download_delete(&state.db, id, delete_local_file)
                    .await?,
            )
        })
        .await
    }

    pub async fn feedback_list(&self) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::workspace::watch::api::feedback_list(&state.db).await?)
        })
        .await
    }

    pub async fn feedback_create(
        &self,
        category: String,
        title: String,
        content: String,
        contact: Option<String>,
        include_diagnostics: bool,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::watch::api::feedback_create(
                    &state.db,
                    category,
                    title,
                    content,
                    contact,
                    include_diagnostics,
                )
                .await?,
            )
        })
        .await
    }

    pub async fn feedback_delete(&self, id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::workspace::watch::api::feedback_delete(&state.db, id).await?)
        })
        .await
    }

    pub async fn config_backup_export(&self) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::watch::api::config_backup_export(
                    state.events.as_ref(),
                    &state.db,
                    "android",
                )
                .await?,
            )
        })
        .await
    }

    pub async fn config_backup_import(&self, raw_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let response = rex_core::workspace::watch::api::config_backup_import(
                state.events.as_ref(),
                &state.db,
                raw_json,
                "android",
            )
            .await?;
            state.registry.invalidate_proxy_sessions(None);
            encode(response)
        })
        .await
    }
}

use rex_core::{
    error::{AppError, Bytes},
    skip::{
        self, providers, CandidateSegment, ChapterInfo, ManualChange, SkipAnchor, SkipKind,
        SkipScope, SkipSessionStateDto,
    },
    workspace::{
        cache::{self, CacheCategory, CacheClearedEvent},
        PlatformAboutInfo,
    },
};

fn cache_disk_space(path: &std::path::Path) -> Option<Bytes> {
    #[cfg(target_os = "android")]
    {
        cache::android_free_disk_space(path)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = path;
        None
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SkipListInput {
    context: providers::SkipMediaContext,
    duration: f64,
    #[serde(default)]
    chapters: Vec<ChapterInfo>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManualSkipInput {
    context: providers::SkipMediaContext,
    id: Option<String>,
    kind: SkipKind,
    anchor: SkipAnchor,
    scope: SkipScope,
    start_sec: f64,
    end_sec: f64,
    duration: f64,
    title: Option<String>,
}

#[uniffi::export]
impl RexCoreHandle {
    pub async fn environment_get(&self, id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            use rex_core::workspace::environments::{get_environment_db, EnvironmentDto};
            encode(
                get_environment_db(&state.db, &id)
                    .await?
                    .map(EnvironmentDto::from),
            )
        })
        .await
    }

    pub async fn environment_get_active(&self) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            use rex_core::workspace::environments::{
                get_active_environment_id, get_environment_db, EnvironmentDto,
            };
            let row = match get_active_environment_id(&state.db).await {
                Some(id) => get_environment_db(&state.db, &id).await?,
                None => None,
            };
            encode(row.map(EnvironmentDto::from))
        })
        .await
    }

    pub async fn board_get(&self, id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(rex_core::workspace::boards::get_board_db(&state.db, &id).await?)
        })
        .await
    }

    pub async fn about_info(&self) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(
                rex_core::workspace::about_info_core(
                    &state.db,
                    &state.secrets,
                    PlatformAboutInfo {
                        app_name: state.identity.client_name.clone(),
                        app_version: state.identity.app_version.clone(),
                        ui_version: String::new(),
                        webview_version: None,
                        libmpv_api_version: None,
                        platform: state.platform.clone(),
                        device_id: state.identity.device_id.clone(),
                        device_name: Some(state.identity.device_name.clone()),
                        data_dir: Some("filesDir".into()),
                    },
                )
                .await?,
            )
        })
        .await
    }

    pub async fn cache_get_stats(&self) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            encode(cache::cache_get_stats_core(&state.db, "filesDir", cache_disk_space).await?)
        })
        .await
    }

    pub async fn cache_clear_category(
        &self,
        category: String,
        is_playing: bool,
    ) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let category: CacheCategory = decode(&serde_json::Value::String(category).to_string())?;
            let result = cache::cache_clear_category_core(
                &state.db,
                &state.hub,
                &state.cache_lock,
                is_playing,
                category,
            )
            .await?;
            rex_core::events::broadcast(
                state.events.as_ref(),
                "cache://cleared",
                CacheClearedEvent {
                    category: result.category,
                    freed_bytes: result.freed_bytes,
                },
            );
            encode(result)
        })
        .await
    }

    pub async fn skip_list_segments(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let SkipListInput {
                context,
                duration,
                chapters,
            } = decode(&request_json)?;
            validate_skip_context(&context)?;
            if !duration.is_finite() || duration < 0.0 {
                return Err(AppError::invalid_arg("Invalid media duration"));
            }
            let (order, manual_records) = tokio::try_join!(
                providers::source_order(&state.db),
                state
                    .db
                    .list_manual_segments(providers::manual_scope(&context)),
            )?;
            let mut candidates: Vec<_> =
                manual_records.iter().map(CandidateSegment::from).collect();
            if order.iter().any(|provider| provider == "emby") {
                candidates.extend(providers::chapter_segments(&chapters, duration, None));
            }
            let mut jobs = tokio::task::JoinSet::new();
            if duration > 0.0 {
                for provider in order
                    .iter()
                    .filter(|provider| provider.as_str() != "manual")
                {
                    let provider = provider.clone();
                    let context = context.clone();
                    let state = state.clone();
                    let token = rex_core::request::token();
                    jobs.spawn(async move {
                        tokio::time::timeout(
                            providers::PROVIDER_TIMEOUT,
                            providers::remote_segments(
                                &state.db,
                                &state.registry,
                                state.hub.net(),
                                &provider,
                                &context,
                                token,
                            ),
                        )
                        .await
                        .ok()
                        .and_then(Result::ok)
                        .unwrap_or_default()
                    });
                }
            }
            while let Some(job) = jobs.join_next().await {
                if let Ok(segments) = job {
                    candidates.extend(segments);
                }
            }
            encode(SkipSessionStateDto {
                segments: skip::merge_segments(&candidates, &order, duration),
                manual_records,
            })
        })
        .await
    }

    pub async fn skip_upsert_manual(&self, request_json: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let input: ManualSkipInput = decode(&request_json)?;
            validate_skip_context(&input.context)?;
            if input.duration <= 0.0
                || skip::resolve_interval(
                    input.start_sec,
                    input.end_sec,
                    input.duration,
                    input.anchor,
                )
                .is_none_or(|(start, end)| end - start < 2.0)
            {
                return Err(AppError::invalid_arg("Invalid manual skip interval"));
            }
            let scope = providers::manual_scope(&input.context);
            let key = match input.scope {
                SkipScope::Episode => scope.episode_key.clone(),
                SkipScope::Season => scope
                    .season_key
                    .clone()
                    .ok_or_else(|| AppError::invalid_arg("Media has no season scope"))?,
            };
            let title = input
                .title
                .map(|title| title.trim().chars().take(80).collect())
                .filter(|title: &String| !title.is_empty());
            state
                .db
                .upsert_manual_segment(
                    scope.clone(),
                    key,
                    ManualChange {
                        id: input.id,
                        kind: input.kind,
                        anchor: input.anchor,
                        start: input.start_sec,
                        end: input.end_sec,
                        title,
                    },
                )
                .await?;
            encode(state.db.list_manual_segments(scope).await?)
        })
        .await
    }

    pub async fn skip_delete_manual(&self, context_json: String, id: String) -> FfiResult<String> {
        self.run_on_rt(move |state| async move {
            let context = decode(&context_json)?;
            validate_skip_context(&context)?;
            let scope = providers::manual_scope(&context);
            state.db.delete_manual_segment(scope.clone(), id).await?;
            encode(state.db.list_manual_segments(scope).await?)
        })
        .await
    }
}

fn validate_skip_context(context: &providers::SkipMediaContext) -> rex_core::error::AppResult<()> {
    use rex_core::drivemby::media_client::validate_emby_path_segment;
    if context.media_key.trim().is_empty()
        || context.media_key.len() > 512
        || context.media_key.chars().any(char::is_control)
    {
        return Err(AppError::invalid_arg("Invalid skip media key"));
    }
    for (name, value) in [
        ("catalog_id", &context.catalog_id),
        ("item_id", &context.item_id),
        ("series_id", &context.series_id),
    ] {
        if let Some(value) = value {
            validate_emby_path_segment(name, value)?;
        }
    }
    Ok(())
}
