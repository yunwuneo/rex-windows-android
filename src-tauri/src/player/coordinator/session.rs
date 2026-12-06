use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use super::*;
use crate::drivemby::media_client::{validate_emby_path_segment, DrivembySession};
use crate::drivemby::models::{
    build_rex_img_url, ItemDto, ItemType, ItemsQueryParams, MediaSourceDto,
    PlaybackInfoResponseWire,
};
use crate::error::Bytes;
use crate::player::{actor::ActorCommand, tuning, LoadReason, PlayerPhase};
use crate::sources::smb::SmbUrl;
use crate::storage::playback::TrackSelectionKey;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerMediaSourceItem {
    pub id: String,
    pub name: String,
    pub container: Option<String>,
    pub size: Option<Bytes>,
    pub bitrate_kbps: Option<u32>,
    pub resolution_label: Option<String>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub dynamic_range: Option<String>,
    pub is_smb: bool,
    pub origin_drive: Option<String>,
    pub origin_file_name: Option<String>,
    pub status: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerServerLineItem {
    pub index: usize,
    pub label: String,
    pub is_active: bool,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerSeasonSummary {
    pub id: String,
    pub name: String,
    pub season_number: i32,
    pub episode_count: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerEpisodeSummary {
    pub item_id: String,
    pub name: String,
    pub season_number: Option<i32>,
    pub episode_number: Option<i32>,
    pub overview: Option<String>,
    pub runtime_ticks: Option<Ticks>,
    pub position_ticks: Ticks,
    pub played: bool,
    pub played_percentage: Option<f64>,
    pub thumb_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrickplaySpecDto {
    pub width: u32,
    pub height: u32,
    pub tile_width: u32,
    pub tile_height: u32,
    pub thumbnail_count: u32,
    pub interval_ms: u32,
    pub tile_url_template: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterThumbDto {
    pub index: u32,
    pub start_sec: f64,
    pub title: String,
    pub image_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailCapabilityDto {
    pub mode: &'static str,
    pub trickplay: Option<TrickplaySpecDto>,
    pub chapter_thumbs: Vec<ChapterThumbDto>,
}

impl Default for ThumbnailCapabilityDto {
    fn default() -> Self {
        Self {
            mode: "none",
            trickplay: None,
            chapter_thumbs: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerSessionContextDto {
    pub generation: u64,
    pub source_kind: &'static str,
    pub media_key: String,
    pub catalog_id: Option<String>,
    pub item_id: Option<String>,
    pub item_type: Option<&'static str>,
    pub title: String,
    pub subtitle_label: Option<String>,
    pub series_id: Option<String>,
    pub series_name: Option<String>,
    pub season_id: Option<String>,
    pub season_number: Option<i32>,
    pub episode_number: Option<i32>,
    pub tmdb_id: Option<String>,
    pub imdb_id: Option<String>,
    pub premiere_date: Option<String>,
    pub poster_url: Option<String>,
    pub current_media_source_id: Option<String>,
    pub current_transport: String,
    pub media_sources: Vec<PlayerMediaSourceItem>,
    pub server_lines: Vec<PlayerServerLineItem>,
    pub seasons: Vec<PlayerSeasonSummary>,
    pub current_season_id: Option<String>,
    pub episodes: Vec<PlayerEpisodeSummary>,
    pub previous_episode: Option<PlayerEpisodeSummary>,
    pub next_episode: Option<PlayerEpisodeSummary>,
    pub thumbnails: ThumbnailCapabilityDto,
}

#[derive(Clone)]
pub(crate) enum LastAuthorizedPlayback {
    Drivemby {
        request: StartItemRequest,
        line: Option<usize>,
    },
    Local(OpenLocalRequest),
    RawLocal {
        folder_id: String,
        root: PathBuf,
        file: PathBuf,
        title: Option<String>,
        start: Option<Ticks>,
    },
    RawSmb {
        url: SmbUrl,
        title: Option<String>,
        start: Option<Ticks>,
    },
    Plugin {
        install_id: String,
        install_rev: i64,
        url: String,
        headers: std::collections::BTreeMap<String, String>,
        title: Option<String>,
        start: Option<Ticks>,
        subtitles: Vec<(String, MediaOrigin)>,
    },
}

#[derive(Clone)]
pub(super) struct SourceFallback {
    pub request: StartItemRequest,
    pub line: Option<usize>,
    pub failed_source: String,
}

pub(super) struct PrefetchedEpisode {
    pub item: ItemDto,
    pub playback: Option<(PlaybackInfoResponseWire, Url)>,
    pub line: Option<usize>,
    pub fetched: Instant,
    pub server: std::sync::Weak<DrivembySession>,
    pub token_epoch: u64,
}

#[derive(Clone, Default)]
pub(super) struct StartOptions {
    pub reason: LoadReason,
    pub expected_gen: Option<u64>,
    pub line: Option<usize>,
    pub fallback: Option<SourceFallback>,
    pub failed_source: Option<String>,
    pub fallback_notice: Option<String>,
    pub reuse_play_session_id: Option<String>,
    pub prefetched: Option<Arc<PrefetchedEpisode>>,
}

pub(super) struct PlaybackSessionContext {
    pub dto: PlayerSessionContextDto,
    pub cancel: CancellationToken,
    pub target: LastAuthorizedPlayback,
    pub fallback: Option<SourceFallback>,
    pub failed_source: Option<String>,
    pub fallback_notice: Option<String>,
    pub item: Option<ItemDto>,
    pub prefetched: Option<Arc<PrefetchedEpisode>>,
    pub episodes_by_season: HashMap<String, Vec<PlayerEpisodeSummary>>,
    pub authorized_episode_ids: HashSet<String>,
    pub remote_segments: Vec<crate::skip::CandidateSegment>,
    pub segment_refresh: u64,
    pub refresh_token: CancellationToken,
}

impl PlaybackSessionContext {
    pub(super) fn take_source_fallback(
        &mut self,
        reason: EndReason,
        presented_frame: bool,
    ) -> Option<SourceFallback> {
        let fallback = self.fallback.take();
        if reason == EndReason::Error && !presented_frame {
            fallback
        } else {
            None
        }
    }

    fn require_episode(&self, item_id: &str) -> AppResult<()> {
        if self.authorized_episode_ids.contains(item_id) {
            Ok(())
        } else {
            Err(forbidden())
        }
    }

    pub fn new(
        snapshot: &PlayerSnapshot,
        source_kind: &'static str,
        media_key: String,
        transport: &str,
        target: LastAuthorizedPlayback,
    ) -> Self {
        let cancel = CancellationToken::new();
        Self {
            dto: PlayerSessionContextDto {
                generation: snapshot.generation,
                source_kind,
                media_key,
                catalog_id: None,
                item_id: None,
                item_type: None,
                title: snapshot.title.clone().unwrap_or_default(),
                subtitle_label: None,
                series_id: None,
                series_name: None,
                season_id: None,
                season_number: None,
                episode_number: None,
                tmdb_id: None,
                imdb_id: None,
                premiere_date: None,
                poster_url: None,
                current_media_source_id: None,
                current_transport: transport.into(),
                media_sources: Vec::new(),
                server_lines: Vec::new(),
                seasons: Vec::new(),
                current_season_id: None,
                episodes: Vec::new(),
                previous_episode: None,
                next_episode: None,
                thumbnails: Default::default(),
            },
            refresh_token: cancel.child_token(),
            cancel,
            target,
            fallback: None,
            failed_source: None,
            fallback_notice: None,
            item: None,
            prefetched: None,
            episodes_by_season: HashMap::new(),
            authorized_episode_ids: HashSet::new(),
            remote_segments: Vec::new(),
            segment_refresh: 0,
        }
    }
}

pub(super) fn file_key(identity: &str) -> String {
    format!("file:{}", hash_prefix(identity))
}

pub(super) fn hash_prefix(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))[..16].to_string()
}

pub(super) fn server_lines(session: &DrivembySession, active: &Url) -> Vec<PlayerServerLineItem> {
    session
        .server_domains()
        .into_iter()
        .enumerate()
        .map(|(index, domain)| {
            let parsed = Url::parse(&domain).ok();
            let label = parsed
                .as_ref()
                .and_then(Url::host_str)
                .map_or_else(|| format!("Server {}", index + 1), str::to_owned);
            PlayerServerLineItem {
                index,
                label,
                is_active: parsed.as_ref() == Some(active),
                is_primary: index == 0,
            }
        })
        .collect()
}

pub(super) fn display_metadata(text: Option<String>) -> Option<String> {
    text.filter(|text| {
        !text.is_empty() && !text.contains(['\\', '/']) && !text.chars().any(char::is_control)
    })
}

pub(super) fn source_dto(
    source: MediaSourceDto,
    active: &str,
    failed: Option<&str>,
) -> PlayerMediaSourceItem {
    let video = source
        .media_streams
        .iter()
        .find(|t| t.kind.as_deref() == Some("Video"));
    let audio = source
        .media_streams
        .iter()
        .find(|t| t.kind.as_deref() == Some("Audio"));
    let bitrate = source
        .media_streams
        .iter()
        .filter_map(|t| t.bit_rate.as_ref().map(|b| b.0))
        .fold(0u64, u64::saturating_add);
    let resolution_label = video.and_then(|t| match (t.width, t.height) {
        (Some(w), _) if w >= 3800 => Some("4K".into()),
        (_, Some(h)) => Some(format!("{h}p")),
        _ => None,
    });
    PlayerMediaSourceItem {
        name: display_metadata(source.name).unwrap_or_else(|| source.id.clone()),
        container: source.container,
        size: source.size,
        bitrate_kbps: u32::try_from(bitrate / 1000).ok().filter(|n| *n > 0),
        resolution_label,
        video_codec: video.and_then(|t| t.codec.clone()),
        audio_codec: audio.and_then(|t| t.codec.clone()),
        dynamic_range: video
            .and_then(|t| t.video_range_type.clone().or_else(|| t.video_range.clone())),
        is_smb: source.is_smb,
        origin_drive: display_metadata(source.origin_drive),
        origin_file_name: display_metadata(source.origin_file_name),
        status: if source.id == active {
            "active"
        } else if failed == Some(&source.id) {
            "failed"
        } else {
            "available"
        },
        id: source.id,
    }
}

fn episode(item: ItemDto) -> PlayerEpisodeSummary {
    let state = item.user_data.unwrap_or_default();
    let played_percentage = state.played_percentage.or_else(|| {
        let position = state.playback_position_ticks.raw();
        let runtime = item.run_time_ticks?.raw();
        (position > 0 && runtime > 0)
            .then(|| ((position as f64 / runtime as f64) * 100.0).clamp(0.0, 100.0))
    });
    PlayerEpisodeSummary {
        item_id: item.id,
        name: item.name,
        season_number: item.parent_index_number,
        episode_number: item.index_number,
        overview: item.overview,
        runtime_ticks: item.run_time_ticks,
        position_ticks: state.playback_position_ticks,
        played: state.played,
        played_percentage,
        thumb_url: item.images.primary_url.or(item.images.backdrop_url),
    }
}

fn thumbnails(item: &ItemDto, source: Option<&str>, enabled: bool) -> ThumbnailCapabilityDto {
    if !enabled {
        return ThumbnailCapabilityDto::default();
    }
    let chapter_thumbs: Vec<_> = item
        .chapters
        .iter()
        .enumerate()
        .filter_map(|(index, chapter)| {
            Some(ChapterThumbDto {
                index: index.try_into().ok()?,
                start_sec: chapter.start_position_ticks.as_secs_f64(),
                title: chapter.name.clone().unwrap_or_default(),
                image_url: build_rex_img_url(
                    &item.catalog_id,
                    &item.id,
                    "Chapter",
                    index.try_into().ok()?,
                    Some(chapter.image_tag.as_deref()?),
                ),
            })
        })
        .collect();
    let trickplay = source.and_then(|source| {
        validate_emby_path_segment("media_source_id", source).ok()?;
        let widths = item.trickplay.get(source)?;
        let (width, spec) = widths
            .iter()
            .filter_map(|(width, spec)| {
                let width = width.parse::<u32>().ok()?;
                let tile = spec.tile_width.checked_mul(spec.tile_height)?;
                (spec.height > 0
                    && spec.interval > 0
                    && spec.thumbnail_count > 0
                    && tile > 0
                    && (64..=1920).contains(&width)
                    && (spec.thumbnail_count - 1) / tile <= 10_000)
                    .then_some((width, spec))
            })
            .min_by_key(|(width, _)| (width.abs_diff(320), *width))?;
        Some(TrickplaySpecDto {
            width,
            height: spec.height,
            tile_width: spec.tile_width,
            tile_height: spec.tile_height,
            thumbnail_count: spec.thumbnail_count,
            interval_ms: spec.interval,
            tile_url_template: format!(
                "rex-img://localhost/trickplay/{}/{}/{width}/{{tileIndex}}?msid={source}",
                item.catalog_id, item.id
            ),
        })
    });
    let mode = if trickplay.is_some() {
        "trickplay"
    } else if !chapter_thumbs.is_empty() {
        "chapters"
    } else {
        "none"
    };
    ThumbnailCapabilityDto {
        mode,
        trickplay,
        chapter_thumbs,
    }
}

pub(super) fn forbidden() -> AppError {
    AppError::non_retryable(
        "auth.forbiddenTarget",
        "The target does not belong to the current playback session",
    )
}

fn install_item_metadata(
    context: &mut PlaybackSessionContext,
    item: &ItemDto,
    thumbnails_enabled: bool,
) {
    let dto = &mut context.dto;
    let id = |name: &str| {
        item.provider_ids
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, id)| id.clone())
    };
    dto.item_type = match item.item_type {
        ItemType::Episode => Some("Episode"),
        ItemType::Movie => Some("Movie"),
        ItemType::Video => Some("Video"),
        _ => None,
    };
    dto.title = item.name.clone();
    dto.tmdb_id = id("tmdb");
    dto.imdb_id = id("imdb");
    dto.premiere_date = item.premiere_date.clone();
    dto.poster_url = item.images.primary_url.clone();
    dto.series_id = item.series_id.clone();
    dto.series_name = item.series_name.clone();
    dto.season_id = item.season_id.clone();
    dto.current_season_id = item.season_id.clone();
    dto.season_number = item.parent_index_number;
    dto.episode_number = item.index_number;
    dto.subtitle_label = dto
        .season_number
        .zip(dto.episode_number)
        .map(|(s, e)| format!("S{s:02}E{e:02} \u{00B7} {}", item.name));
    dto.thumbnails = thumbnails(
        item,
        dto.current_media_source_id.as_deref(),
        thumbnails_enabled,
    );
    if let Some(active) = dto.current_media_source_id.as_deref() {
        for source in item.media_sources.iter().cloned() {
            if validate_emby_path_segment("media_source_id", &source.id).is_ok()
                && !dto.media_sources.iter().any(|known| known.id == source.id)
            {
                dto.media_sources.push(source_dto(
                    source,
                    active,
                    context.failed_source.as_deref(),
                ));
            }
        }
    }
    context.item = Some(item.clone());
}

impl PlaybackCoordinator {
    pub(super) fn restore_source(&self, generation: u64, fallback: SourceFallback) {
        let coordinator = self.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(err) = coordinator
                .start_item_internal(
                    fallback.request,
                    StartOptions {
                        expected_gen: Some(generation),
                        line: fallback.line,
                        reason: LoadReason::Relink,
                        failed_source: Some(fallback.failed_source.clone()),
                        fallback_notice: Some(fallback.failed_source),
                        ..Default::default()
                    },
                )
                .await
            {
                debug!(code = %err.code, "Could not restore the previously authorized playback source");
            }
        });
    }

    pub(super) async fn finish_source_restore(&self, generation: u64) {
        let mut guard = self.inner.context.lock().await;
        let Some(ctx) = guard
            .as_mut()
            .filter(|ctx| ctx.dto.generation == generation)
        else {
            return;
        };
        if let (Some(failed_id), Ok(app)) = (ctx.fallback_notice.take(), self.app()) {
            let _ = app.emit_to("player", "player://source-fallback", serde_json::json!({
                "failedSourceId": failed_id, "restoredSourceId": ctx.dto.current_media_source_id,
                "reason": "playback.loadFailed",
            }));
        }
    }

    pub(super) async fn install_context(&self, ctx: PlaybackSessionContext) {
        let mut current = self.inner.context.lock().await;
        if let Some(old) = current.replace(ctx) {
            old.cancel.cancel();
        }
        if let Some(context) = current.as_ref() {
            self.emit_context(&context.dto);
        }
    }

    pub fn refresh_thumbnail_preference(&self, enabled: bool) {
        let coordinator = self.clone();
        tauri::async_runtime::spawn(async move {
            let mut guard = coordinator.inner.context.lock().await;
            if let Some(ctx) = guard.as_mut() {
                if let Some(item) = &ctx.item {
                    ctx.dto.thumbnails =
                        thumbnails(item, ctx.dto.current_media_source_id.as_deref(), enabled);
                    coordinator.emit_context(&ctx.dto);
                }
            }
        });
    }

    pub(super) fn emit_context(&self, dto: &PlayerSessionContextDto) {
        if let Some(app) = self.inner.app_handle.as_ref() {
            let _ = app.emit_to("player", "player://context-changed", dto);
        }
    }

    pub(super) async fn setting_bool(&self, key: &str) -> bool {
        self.inner
            .db
            .get_setting_raw(key)
            .await
            .ok()
            .flatten()
            .map(|record| record.value)
            .or_else(|| crate::storage::default_setting_value(key).ok())
            .and_then(|v| v.as_bool())
            .unwrap_or_default()
    }

    pub(super) fn app(&self) -> AppResult<&AppHandle> {
        self.inner
            .app_handle
            .as_ref()
            .ok_or_else(|| AppError::internal("Player application is unavailable"))
    }

    pub(super) async fn snapshot(&self, expected_gen: u64) -> AppResult<PlayerSnapshot> {
        self.app()?
            .state::<PlayerState>()
            .snapshot_for_generation(expected_gen)
            .await
    }

    pub async fn active_player_context(
        &self,
        expected_gen: u64,
    ) -> AppResult<PlayerSessionContextDto> {
        let snapshot = self.snapshot(expected_gen).await?;
        if matches!(snapshot.phase, PlayerPhase::Idle) {
            return Err(tuning::stale_generation());
        }
        let current = self.inner.context.lock().await;
        current
            .as_ref()
            .filter(|ctx| ctx.dto.generation == expected_gen)
            .map(|ctx| ctx.dto.clone())
            .ok_or_else(tuning::stale_generation)
    }

    pub async fn track_key(&self, expected_gen: u64) -> AppResult<Option<TrackSelectionKey>> {
        let ctx = self.active_player_context(expected_gen).await?;
        Ok(ctx
            .catalog_id
            .zip(ctx.item_id)
            .zip(ctx.current_media_source_id)
            .map(
                |((catalog_id, item_id), media_source_id)| TrackSelectionKey {
                    catalog_id,
                    item_id,
                    media_source_id,
                },
            ))
    }

    pub(super) async fn hydrate(
        self,
        generation: u64,
        session: Arc<DrivembySession>,
        item_id: String,
        cancel: CancellationToken,
        prefetched: Option<ItemDto>,
    ) {
        let work = async {
            let item = match prefetched {
                Some(item) => item,
                None => match session.get_item(&item_id).await {
                    Ok(item) => item,
                    Err(_) => return,
                },
            };
            if item.id != item_id {
                return;
            }
            let thumbnails_enabled = self.setting_bool("data.useServerThumbnails").await;
            {
                let mut guard = self.inner.context.lock().await;
                let Some(ctx) = guard
                    .as_mut()
                    .filter(|ctx| ctx.dto.generation == generation && !ctx.cancel.is_cancelled())
                else {
                    return;
                };
                install_item_metadata(ctx, &item, thumbnails_enabled);
                self.emit_context(&ctx.dto);
            }
            self.schedule_segments(generation, true);
            let Some((series_id, season_id)) =
                item.series_id.as_deref().zip(item.season_id.as_deref())
            else {
                return;
            };
            let (seasons, episodes) = tokio::join!(
                session.get_seasons(series_id),
                fetch_episodes(&session, series_id, season_id),
            );
            let neighbors = {
                let mut guard = self.inner.context.lock().await;
                let Some(ctx) = guard
                    .as_mut()
                    .filter(|ctx| ctx.dto.generation == generation && !ctx.cancel.is_cancelled())
                else {
                    return;
                };
                if let Ok(seasons) = seasons {
                    ctx.dto.seasons = seasons
                        .items
                        .into_iter()
                        .filter(|season| {
                            season.item_type == ItemType::Season
                                && validate_emby_path_segment("season_id", &season.id).is_ok()
                        })
                        .map(|s| PlayerSeasonSummary {
                            id: s.id,
                            name: s.name,
                            season_number: s.index_number.unwrap_or_default(),
                            episode_count: s.child_count,
                        })
                        .collect();
                }
                if !ctx.dto.seasons.iter().any(|season| season.id == season_id) {
                    ctx.dto.seasons.push(PlayerSeasonSummary {
                        id: season_id.to_string(),
                        name: item.season_name.clone().unwrap_or_default(),
                        season_number: item.parent_index_number.unwrap_or_default(),
                        episode_count: None,
                    });
                }
                if let Ok(episodes) = episodes {
                    ctx.authorized_episode_ids
                        .extend(episodes.iter().map(|e| e.item_id.clone()));
                    ctx.episodes_by_season
                        .insert(season_id.to_string(), episodes.clone());
                    if let Some(index) = episodes.iter().position(|e| e.item_id == item_id) {
                        ctx.dto.previous_episode =
                            index.checked_sub(1).and_then(|i| episodes.get(i)).cloned();
                        ctx.dto.next_episode = episodes.get(index + 1).cloned();
                    }
                    ctx.dto.episodes = episodes;
                }
                ctx.dto.seasons.sort_by_key(|season| season.season_number);
                let adjacent = ctx
                    .dto
                    .seasons
                    .iter()
                    .position(|season| season.id == season_id)
                    .map(|index| {
                        let previous = index.checked_sub(1).and_then(|i| ctx.dto.seasons.get(i));
                        let next = ctx.dto.seasons.get(index + 1);
                        (previous, next)
                    })
                    .unwrap_or_default();
                let mut neighbors = Vec::new();
                if ctx.dto.previous_episode.is_none() && !ctx.dto.episodes.is_empty() {
                    neighbors.extend(adjacent.0.map(|season| (season.id.clone(), false)));
                }
                if ctx.dto.next_episode.is_none() && !ctx.dto.episodes.is_empty() {
                    neighbors.extend(adjacent.1.map(|season| (season.id.clone(), true)));
                }
                self.emit_context(&ctx.dto);
                neighbors
            };
            for (season, next) in neighbors {
                if let Ok(episodes) = fetch_episodes(&session, series_id, &season).await {
                    let mut guard = self.inner.context.lock().await;
                    let Some(ctx) = guard.as_mut().filter(|ctx| {
                        ctx.dto.generation == generation && !ctx.cancel.is_cancelled()
                    }) else {
                        return;
                    };
                    ctx.authorized_episode_ids
                        .extend(episodes.iter().map(|episode| episode.item_id.clone()));
                    if next {
                        ctx.dto.next_episode = episodes.first().cloned();
                    } else {
                        ctx.dto.previous_episode = episodes.last().cloned();
                    }
                    ctx.episodes_by_season.insert(season, episodes);
                    self.emit_context(&ctx.dto);
                }
            }
            if self.setting_bool("player.preloadNextEpisode").await {
                let chosen = {
                    let guard = self.inner.context.lock().await;
                    guard
                        .as_ref()
                        .filter(|ctx| ctx.dto.generation == generation)
                        .and_then(|ctx| {
                            let line = ctx
                                .dto
                                .server_lines
                                .iter()
                                .find(|line| line.is_active)
                                .map(|line| line.index);
                            ctx.dto
                                .next_episode
                                .as_ref()
                                .map(|next| (next.item_id.clone(), line))
                        })
                };
                if let Some((id, line)) = chosen {
                    let (token_epoch, _) = session.current_token();
                    let (item, playback) = tokio::join!(
                        session.get_item(&id),
                        session.get_playback_info_on_line(&id, None, line)
                    );
                    if let Ok(item) = item {
                        let mut guard = self.inner.context.lock().await;
                        if let Some(ctx) = guard.as_mut().filter(|ctx| {
                            ctx.dto.generation == generation && !ctx.cancel.is_cancelled()
                        }) {
                            if item.id == id {
                                ctx.prefetched = Some(Arc::new(PrefetchedEpisode {
                                    item,
                                    playback: playback.ok(),
                                    line,
                                    fetched: Instant::now(),
                                    server: Arc::downgrade(&session),
                                    token_epoch,
                                }));
                            }
                        }
                    }
                }
            }
        };
        tokio::select! { _ = cancel.cancelled() => {}, _ = work => {} }
    }

    pub(super) async fn set_segments(
        &self,
        generation: u64,
        segments: Vec<crate::player::SegmentInfo>,
    ) {
        if let Ok(app) = self.app() {
            if let Some(runtime) = app.state::<PlayerState>().get_runtime() {
                let _ = runtime.actor.client.send(ActorCommand::SetSegments {
                    expected_gen: generation,
                    segments,
                });
            }
        }
    }

    async fn list_season(
        &self,
        generation: u64,
        season_id: String,
    ) -> AppResult<Vec<PlayerEpisodeSummary>> {
        self.active_player_context(generation).await?;
        let (catalog, series, cancel) = {
            let guard = self.inner.context.lock().await;
            let ctx = guard
                .as_ref()
                .filter(|ctx| ctx.dto.generation == generation)
                .ok_or_else(tuning::stale_generation)?;
            if !ctx.dto.seasons.iter().any(|season| season.id == season_id) {
                return Err(forbidden());
            }
            if let Some(episodes) = ctx.episodes_by_season.get(&season_id) {
                return Ok(episodes.clone());
            }
            (
                ctx.dto.catalog_id.clone().ok_or_else(forbidden)?,
                ctx.dto.series_id.clone().ok_or_else(forbidden)?,
                ctx.cancel.clone(),
            )
        };
        let session = self.inner.registry.require_session(&catalog).await?;
        let episodes = tokio::select! {
            _ = cancel.cancelled() => return Err(tuning::stale_generation()),
            result = fetch_episodes(&session, &series, &season_id) => result?,
        };
        let mut guard = self.inner.context.lock().await;
        let ctx = guard
            .as_mut()
            .filter(|ctx| ctx.dto.generation == generation)
            .ok_or_else(tuning::stale_generation)?;
        ctx.authorized_episode_ids
            .extend(episodes.iter().map(|e| e.item_id.clone()));
        ctx.episodes_by_season.insert(season_id, episodes.clone());
        Ok(episodes)
    }

    async fn switch_source(
        &self,
        generation: u64,
        wanted: Option<String>,
        server_line: Option<usize>,
    ) -> AppResult<StartPlaybackResponse> {
        let mut snapshot = self.snapshot(generation).await?;
        let dto = self.active_player_context(generation).await?;
        let old = dto.current_media_source_id.clone().ok_or_else(forbidden)?;
        let source = wanted.unwrap_or_else(|| old.clone());
        if !dto.media_sources.iter().any(|entry| entry.id == source)
            || server_line
                .is_some_and(|index| !dto.server_lines.iter().any(|line| line.index == index))
        {
            return Err(forbidden());
        }
        let line = dto
            .server_lines
            .iter()
            .find(|line| line.is_active)
            .map(|line| line.index);
        let mut request = StartItemRequest {
            catalog_id: dto.catalog_id.ok_or_else(forbidden)?,
            item_id: dto.item_id.ok_or_else(forbidden)?,
            media_source_id: Some(source.clone()),
            title: Some(dto.title),
            start_ticks: None,
        };
        if snapshot.position <= 0.0 {
            if let Some(session) = self.inner.sessions_by_gen.lock().await.get(&generation) {
                snapshot.position = Ticks(session.last_pos_ticks).as_secs_f64();
            }
        }
        request.start_ticks = Some(Ticks::from_secs_f64(snapshot.position));
        let fallback = SourceFallback {
            request: StartItemRequest {
                media_source_id: Some(old),
                ..request.clone()
            },
            line,
            failed_source: source.clone(),
        };
        let result = self
            .start_item_internal(
                request,
                StartOptions {
                    reason: LoadReason::SourceSwitch,
                    expected_gen: Some(generation),
                    line: server_line.or(line),
                    fallback: Some(fallback),
                    ..Default::default()
                },
            )
            .await;
        if result.is_err() {
            let mut guard = self.inner.context.lock().await;
            if let Some(ctx) = guard
                .as_mut()
                .filter(|ctx| ctx.dto.generation == generation)
            {
                if let Some(failed) = ctx
                    .dto
                    .media_sources
                    .iter_mut()
                    .find(|entry| entry.id == source && entry.status != "active")
                {
                    failed.status = "failed";
                    self.emit_context(&ctx.dto);
                }
            }
        }
        result
    }

    async fn switch_episode(
        &self,
        generation: u64,
        direction: Option<EpisodeDirection>,
        target: Option<String>,
        auto_play: bool,
    ) -> AppResult<StartPlaybackResponse> {
        let dto = self.active_player_context(generation).await?;
        let target = match (direction, target) {
            (Some(EpisodeDirection::Previous), None) => {
                dto.previous_episode.map(|episode| episode.item_id)
            }
            (Some(EpisodeDirection::Next), None) => dto.next_episode.map(|episode| episode.item_id),
            (None, Some(target)) => Some(target),
            _ => {
                return Err(AppError::invalid_arg(
                    "Specify one episode target or direction",
                ))
            }
        }
        .ok_or_else(forbidden)?;
        let prefetched = {
            let current = self.inner.context.lock().await;
            let ctx = current
                .as_ref()
                .filter(|ctx| ctx.dto.generation == generation)
                .ok_or_else(tuning::stale_generation)?;
            ctx.require_episode(&target)?;
            ctx.prefetched
                .as_ref()
                .filter(|prefetch| {
                    prefetch.item.id == target
                        && prefetch.fetched.elapsed() < Duration::from_secs(15)
                })
                .cloned()
        };
        let start = if auto_play || self.setting_bool("player.alwaysPlayFromStart").await {
            Some(Ticks(0))
        } else {
            None
        };
        self.start_item_internal(
            StartItemRequest {
                catalog_id: dto.catalog_id.ok_or_else(forbidden)?,
                item_id: target,
                start_ticks: start,
                media_source_id: None,
                title: None,
            },
            StartOptions {
                reason: LoadReason::EpisodeSwitch,
                expected_gen: Some(generation),
                line: dto
                    .server_lines
                    .iter()
                    .find(|line| line.is_active)
                    .map(|line| line.index),
                prefetched,
                ..Default::default()
            },
        )
        .await
    }

    async fn retry_current(&self, expected_gen: Option<u64>) -> AppResult<StartPlaybackResponse> {
        let (generation, target) = {
            let guard = self.inner.context.lock().await;
            let context = guard.as_ref().ok_or_else(|| {
                AppError::non_retryable(
                    "player.noLastSession",
                    "There is no authorized playback to retry",
                )
            })?;
            (context.dto.generation, context.target.clone())
        };
        if expected_gen.is_some_and(|expected| expected != generation) {
            return Err(tuning::stale_generation());
        }
        let retry_position = self
            .app()?
            .state::<PlayerState>()
            .phase5_request(|reply| ActorCommand::GetRetryPosition {
                expected_gen: generation,
                reply,
            })
            .await?;
        let options = StartOptions {
            expected_gen: Some(generation),
            ..Default::default()
        };
        match target {
            LastAuthorizedPlayback::Drivemby { mut request, line } => {
                request.start_ticks = retry_position.or(request.start_ticks);
                self.start_item_internal(request, StartOptions { line, ..options })
                    .await
            }
            LastAuthorizedPlayback::Local(request) => {
                self.open_local_inner(request, Some(generation)).await
            }
            LastAuthorizedPlayback::RawLocal {
                folder_id,
                root,
                file,
                title,
                start,
            } => {
                let folder =
                    crate::sources::raw_files::get_local_folder_db(&self.inner.db, &folder_id)
                        .await?
                        .ok_or_else(forbidden)?;
                let configured = PathBuf::from(folder.root_path);
                let canonical = tokio::fs::canonicalize(&configured)
                    .await
                    .map_err(|_| forbidden())?;
                if canonical != root {
                    return Err(forbidden());
                }
                self.start_raw_file_local_inner(
                    folder_id,
                    root,
                    file,
                    title,
                    start,
                    Some(generation),
                )
                .await
            }
            LastAuthorizedPlayback::RawSmb { url, title, start } => {
                self.start_raw_file_smb_inner(url, title, start, Some(generation))
                    .await
            }
            LastAuthorizedPlayback::Plugin {
                install_id,
                install_rev,
                url,
                headers,
                title,
                start,
                subtitles,
            } => {
                let app = self.app()?;
                let hub = app.state::<crate::rexscript::manager::ScriptEngineHub>();
                let _install = hub.lock_install(&install_id).await;
                hub.verify_module_rev_active(&install_id, install_rev)
                    .await?;
                let port = hub
                    .media_proxy()
                    .port()
                    .ok_or_else(|| AppError::internal("Media proxy unavailable"))?;
                let (lease, proxy) = hub.media_proxy().mint_lease(&url, &headers, 0).await?;
                let authorization = LastAuthorizedPlayback::Plugin {
                    install_id,
                    install_rev,
                    url,
                    headers,
                    title: title.clone(),
                    start,
                    subtitles: subtitles.clone(),
                };
                let result = self
                    .start_plugin_stream(
                        &lease,
                        proxy,
                        port,
                        title,
                        start,
                        subtitles,
                        authorization,
                        Some(generation),
                    )
                    .await;
                if result.is_err() {
                    hub.media_proxy().revoke_token(&lease);
                }
                result
            }
        }
    }
}

async fn fetch_episodes(
    session: &DrivembySession,
    series_id: &str,
    season_id: &str,
) -> AppResult<Vec<PlayerEpisodeSummary>> {
    validate_emby_path_segment("season_id", season_id)?;
    let mut episodes: Vec<_> = session
        .get_episodes(
            series_id,
            &ItemsQueryParams {
                season_id: Some(season_id.to_string()),
                ..Default::default()
            },
        )
        .await?
        .items
        .into_iter()
        .filter(|item| {
            item.item_type == ItemType::Episode
                && item.series_id.as_deref() == Some(series_id)
                && item.season_id.as_deref() == Some(season_id)
                && validate_emby_path_segment("episode_id", &item.id).is_ok()
        })
        .map(episode)
        .collect();
    episodes.sort_by_key(|item| item.episode_number);
    Ok(episodes)
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpisodeDirection {
    Previous,
    Next,
}

#[tauri::command]
pub async fn player_get_session_context(
    window: WebviewWindow,
    coordinator: State<'_, PlaybackCoordinator>,
    expected_gen: u64,
) -> AppResult<PlayerSessionContextDto> {
    require_window_label(&window, &["player", "main"], "player_get_session_context")?;
    coordinator.active_player_context(expected_gen).await
}

#[tauri::command]
pub async fn player_list_season_episodes(
    window: WebviewWindow,
    coordinator: State<'_, PlaybackCoordinator>,
    expected_gen: u64,
    season_id: String,
) -> AppResult<Vec<PlayerEpisodeSummary>> {
    require_window_label(&window, &["player"], "player_list_season_episodes")?;
    coordinator.list_season(expected_gen, season_id).await
}

#[tauri::command]
pub async fn player_switch_source(
    window: WebviewWindow,
    coordinator: State<'_, PlaybackCoordinator>,
    expected_gen: u64,
    media_source_id: Option<String>,
    server_line_index: Option<usize>,
) -> AppResult<StartPlaybackResponse> {
    require_window_label(&window, &["player"], "player_switch_source")?;
    coordinator
        .switch_source(expected_gen, media_source_id, server_line_index)
        .await
}

#[tauri::command]
pub async fn player_switch_episode(
    window: WebviewWindow,
    coordinator: State<'_, PlaybackCoordinator>,
    expected_gen: u64,
    direction: Option<EpisodeDirection>,
    target_item_id: Option<String>,
    auto_play: Option<bool>,
) -> AppResult<StartPlaybackResponse> {
    require_window_label(&window, &["player"], "player_switch_episode")?;
    coordinator
        .switch_episode(
            expected_gen,
            direction,
            target_item_id,
            auto_play.unwrap_or_default(),
        )
        .await
}

#[tauri::command]
pub async fn player_retry_current(
    window: WebviewWindow,
    coordinator: State<'_, PlaybackCoordinator>,
    expected_gen: Option<u64>,
) -> AppResult<StartPlaybackResponse> {
    require_window_label(&window, &["player"], "player_retry_current")?;
    coordinator.retry_current(expected_gen).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_context() -> PlaybackSessionContext {
        let request = StartItemRequest {
            catalog_id: "catalog".into(),
            item_id: "episode1".into(),
            media_source_id: Some("old".into()),
            title: None,
            start_ticks: Some(Ticks(420000000)),
        };
        let target = LastAuthorizedPlayback::Drivemby {
            request: request.clone(),
            line: Some(0),
        };
        let mut context = PlaybackSessionContext::new(
            &PlayerSnapshot::default(),
            "drivemby",
            "drivemby:catalog:item:episode1".into(),
            "http",
            target,
        );
        context.fallback = Some(SourceFallback {
            request,
            line: Some(0),
            failed_source: "new".into(),
        });
        context
    }

    #[test]
    fn source_error_can_restore_exactly_once_before_first_frame() {
        let mut context = test_context();
        let fallback = context
            .take_source_fallback(EndReason::Error, false)
            .unwrap();
        assert_eq!(fallback.request.media_source_id.as_deref(), Some("old"));
        assert_eq!(fallback.request.start_ticks, Some(Ticks(420000000)));
        assert_eq!(fallback.line, Some(0));
        assert!(context
            .take_source_fallback(EndReason::Error, false)
            .is_none());
        let mut context = test_context();
        assert!(context
            .take_source_fallback(EndReason::Error, true)
            .is_none());
        assert!(context
            .take_source_fallback(EndReason::Error, false)
            .is_none());
    }

    #[test]
    fn episode_scope_requires_a_server_authorized_item_id() {
        let mut context = test_context();
        context.authorized_episode_ids.insert("episode2".into());
        assert!(context.require_episode("episode2").is_ok());
        assert_eq!(
            context
                .require_episode("different-series")
                .unwrap_err()
                .code,
            "auth.forbiddenTarget"
        );
        assert_eq!(
            context
                .require_episode("different-catalog")
                .unwrap_err()
                .code,
            "auth.forbiddenTarget"
        );
    }
}
