//! Loose Emby/Drivemby wire models, IPC DTOs (strict 64-bit string ticks/bytes), and MediaSource classifier.

use std::collections::HashMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value as JsonValue;
use tracing::warn;
use url::Url;

use crate::error::loose_serde::{
    de_opt_i64_loose, de_opt_string_or_number, de_opt_u64_loose, de_string_or_number,
};
use crate::error::{Bytes, Ticks};
use crate::redact::validate_header_pair;
use crate::sources::smb::{parse_smb_url, SmbUrl};
use crate::storage::db::CatalogRow;

/// Single source of truth for player User-Agent sent to `PlaybackInfo` and `libmpv loadfile`.
pub const PLAYER_UA: &str = "RexWindows/0.1 (libmpv)";

/// Hop-by-hop / unsafe headers stripped from server-supplied `RequiredHttpHeaders`.
const STRIPPED_REQUIRED_HEADERS: &[&str] =
    &["host", "content-length", "connection", "transfer-encoding"];

/// Emby item type enum preserving unknown variants safely in `Other`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemType {
    CollectionFolder,
    Movie,
    BoxSet,
    Series,
    Season,
    Episode,
    Video,
    Folder,
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PublicServerInfo {
    #[serde(deserialize_with = "de_opt_string_or_number")]
    pub id: Option<String>,
    pub server_name: Option<String>,
    pub version: Option<String>,
    pub local_address: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct ServerDomain {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ServerDomainsResponse {
    pub ok: bool,
    pub data: Vec<ServerDomain>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AuthUserWire {
    #[serde(deserialize_with = "de_string_or_number")]
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AuthResponseWire {
    pub user: Option<AuthUserWire>,
    pub access_token: Option<String>,
    #[serde(deserialize_with = "de_opt_string_or_number")]
    pub server_id: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct UserDataWire {
    pub key: Option<String>,
    pub is_favorite: bool,
    pub is_watchlisted: bool,
    pub played: bool,
    #[serde(deserialize_with = "de_opt_i64_loose")]
    pub playback_position_ticks: Option<i64>,
    #[serde(deserialize_with = "de_opt_i64_loose")]
    pub play_count: Option<i64>,
    pub last_played_date: Option<String>,
    pub played_percentage: Option<f64>,
    #[serde(deserialize_with = "de_opt_i64_loose")]
    pub unplayed_item_count: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ImageInfoWire {
    pub image_type: String,
    pub image_index: Option<u32>,
    pub image_tag: Option<String>,
    pub path: Option<String>,
    pub url: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub language: Option<String>,
    pub is_textless: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PersonWire {
    #[serde(deserialize_with = "de_opt_string_or_number")]
    pub id: Option<String>,
    pub name: String,
    pub role: Option<String>,
    #[serde(rename = "Type")]
    pub kind: Option<String>,
    pub primary_image_tag: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ChapterWire {
    #[serde(deserialize_with = "de_opt_i64_loose")]
    pub start_position_ticks: Option<i64>,
    pub name: Option<String>,
    pub marker_type: Option<String>,
    pub image_tag: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct TrickplayInfoWire {
    pub width: u32,
    pub height: u32,
    pub tile_width: u32,
    pub tile_height: u32,
    pub thumbnail_count: u32,
    pub interval: u32,
}

fn deserialize_trickplay<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<HashMap<String, HashMap<String, TrickplayInfoWire>>, D::Error> {
    let raw = JsonValue::deserialize(d)?;
    Ok(raw
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(source, widths)| {
            let widths = widths
                .as_object()?
                .iter()
                .filter_map(|(width, value)| {
                    serde_json::from_value(value.clone())
                        .ok()
                        .map(|info| (width.clone(), info))
                })
                .collect();
            Some((source.clone(), widths))
        })
        .collect())
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MediaStreamWire {
    pub index: Option<i32>,
    #[serde(rename = "Type")]
    pub kind: Option<String>,
    pub codec: Option<String>,
    pub path: Option<String>,
    pub delivery_url: Option<String>,
    pub is_external: Option<bool>,
    pub is_external_url: Option<bool>,
    pub is_text_subtitle_stream: Option<bool>,
    pub display_title: Option<String>,
    pub language: Option<String>,
    pub is_default: Option<bool>,
    #[serde(deserialize_with = "de_opt_u64_loose")]
    pub bit_rate: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub channels: Option<u32>,
    pub channel_layout: Option<String>,
    pub sample_rate: Option<u32>,
    pub video_range: Option<String>,
    pub video_range_type: Option<String>,
    pub profile: Option<String>,
    pub real_frame_rate: Option<f64>,
    pub color_space: Option<String>,
    pub color_primaries: Option<String>,
    pub bit_depth: Option<u32>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MediaSourceOriginWire {
    pub drive: Option<String>,
    pub directory: Option<String>,
    pub file_name: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MediaSourceWire {
    #[serde(deserialize_with = "de_string_or_number")]
    pub id: String,
    pub name: Option<String>,
    #[serde(rename = "Type")]
    pub source_type: Option<String>,
    pub protocol: Option<String>,
    pub is_remote: Option<bool>,
    pub container: Option<String>,
    #[serde(deserialize_with = "de_opt_u64_loose")]
    pub size: Option<u64>,
    #[serde(deserialize_with = "de_opt_i64_loose")]
    pub run_time_ticks: Option<i64>,
    pub path: Option<String>,
    pub direct_stream_url: Option<String>,
    #[serde(rename = "XOriginDirectStreamUrl")]
    pub x_origin_direct_stream_url: Option<String>,
    pub required_http_headers: Option<HashMap<String, String>>,
    pub supports_direct_play: Option<bool>,
    pub supports_direct_stream: Option<bool>,
    pub supports_transcoding: Option<bool>,
    pub media_streams: Vec<MediaStreamWire>,
    pub origin: Option<MediaSourceOriginWire>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct NamedEntityWire {
    #[serde(deserialize_with = "de_opt_string_or_number")]
    pub id: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ItemWire {
    #[serde(deserialize_with = "de_string_or_number")]
    pub id: String,
    pub name: String,
    #[serde(rename = "Type")]
    pub item_type: ItemType,
    pub is_folder: Option<bool>,
    #[serde(deserialize_with = "de_opt_string_or_number")]
    pub server_id: Option<String>,
    #[serde(deserialize_with = "de_opt_string_or_number")]
    pub parent_id: Option<String>,
    pub collection_type: Option<String>,
    pub sort_name: Option<String>,
    pub overview: Option<String>,
    pub production_year: Option<i32>,
    pub premiere_date: Option<String>,
    pub date_created: Option<String>,
    #[serde(deserialize_with = "de_opt_i64_loose")]
    pub run_time_ticks: Option<i64>,
    pub provider_ids: HashMap<String, String>,
    pub genres: Vec<String>,
    pub studios: Vec<NamedEntityWire>,
    pub image_tags: HashMap<String, String>,
    pub backdrop_image_tags: Vec<String>,
    #[serde(deserialize_with = "de_opt_string_or_number")]
    pub parent_backdrop_item_id: Option<String>,
    pub parent_backdrop_image_tags: Option<Vec<String>>,
    #[serde(deserialize_with = "de_opt_string_or_number")]
    pub parent_logo_item_id: Option<String>,
    pub parent_logo_image_tag: Option<String>,
    #[serde(deserialize_with = "de_opt_string_or_number")]
    pub parent_thumb_item_id: Option<String>,
    pub parent_thumb_image_tag: Option<String>,
    pub series_primary_image_tag: Option<String>,
    pub images: Vec<ImageInfoWire>,
    pub user_data: Option<UserDataWire>,
    pub media_sources: Vec<MediaSourceWire>,
    #[serde(deserialize_with = "de_opt_string_or_number")]
    pub series_id: Option<String>,
    pub series_name: Option<String>,
    #[serde(deserialize_with = "de_opt_string_or_number")]
    pub season_id: Option<String>,
    pub season_name: Option<String>,
    pub parent_index_number: Option<i32>,
    pub index_number: Option<i32>,
    pub index_number_end: Option<i32>,
    pub child_count: Option<i32>,
    pub community_rating: Option<f64>,
    pub people: Vec<PersonWire>,
    pub chapters: Vec<ChapterWire>,
    #[serde(deserialize_with = "deserialize_trickplay")]
    pub trickplay: HashMap<String, HashMap<String, TrickplayInfoWire>>,
}

/// Decode a JSON array item-by-item, logging and skipping malformed entries instead of failing the page.
pub fn deserialize_lossy_vec<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let raw: Option<Vec<JsonValue>> = Option::deserialize(deserializer)?;
    let Some(values) = raw else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(values.len());
    for (idx, val) in values.into_iter().enumerate() {
        match serde_json::from_value::<T>(val) {
            Ok(item) => out.push(item),
            Err(err) => {
                warn!(index = idx, error = %err, "Skipping malformed item in Emby list response");
            }
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PersonDetailWire {
    #[serde(deserialize_with = "de_string_or_number")]
    pub id: String,
    pub name: String,
    pub overview: Option<String>,
    pub premiere_date: Option<String>,
    pub production_locations: Vec<String>,
    pub image_tags: HashMap<String, String>,
    pub provider_ids: HashMap<String, String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct GenreWire {
    #[serde(deserialize_with = "de_string_or_number")]
    pub id: String,
    pub name: String,
    #[serde(deserialize_with = "de_opt_i64_loose")]
    pub child_count: Option<i64>,
    #[serde(deserialize_with = "de_opt_i64_loose")]
    pub item_count: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct GenreListWire {
    #[serde(deserialize_with = "deserialize_lossy_vec")]
    pub items: Vec<GenreWire>,
    pub total_record_count: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ItemListWire {
    #[serde(deserialize_with = "deserialize_lossy_vec")]
    pub items: Vec<ItemWire>,
    pub total_record_count: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PlaybackInfoResponseWire {
    #[serde(deserialize_with = "deserialize_lossy_vec")]
    pub media_sources: Vec<MediaSourceWire>,
    #[serde(deserialize_with = "de_opt_string_or_number")]
    pub play_session_id: Option<String>,
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct HistoryEntryWire {
    #[serde(deserialize_with = "de_string_or_number")]
    pub id: String,
    #[serde(deserialize_with = "de_string_or_number")]
    pub item_id: String,
    pub name: String,
    #[serde(deserialize_with = "de_opt_string_or_number")]
    pub media_source_id: Option<String>,
    pub source_name: Option<String>,
    pub client: Option<String>,
    pub device_name: Option<String>,
    pub started_at: Option<String>,
    pub stopped_at: Option<String>,
    #[serde(deserialize_with = "de_opt_i64_loose")]
    pub playback_position_ticks: Option<i64>,
    #[serde(deserialize_with = "de_opt_i64_loose")]
    pub run_time_ticks: Option<i64>,
    pub completed: bool,
    pub played_percentage: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PlaybackHistoryResponseWire {
    #[serde(deserialize_with = "deserialize_lossy_vec")]
    pub items: Vec<HistoryEntryWire>,
    pub total_record_count: Option<i64>,
    pub next_cursor: Option<String>,
}

// ---------------------------------------------------------------------------
// IPC DTOs (strict 64-bit string ticks/bytes per B4, token-free image URIs per B8)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogView {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub server_url: String,
    pub latest_server_url: String,
    pub backup_urls: Vec<String>,
    pub allow_http: bool,
    pub user_name: String,
    pub user_id: String,
    pub server_id: String,
    pub device_id: String,
    pub has_password: bool,
    pub has_token: bool,
    pub auth_state: String,
    pub prefer_original_strm: bool,
    pub rev: i64,
    pub created_at: i64,
    pub modified_at: i64,
}

impl From<CatalogRow> for CatalogView {
    fn from(r: CatalogRow) -> Self {
        Self {
            id: r.id,
            kind: r.kind,
            name: r.name,
            server_url: r.server_url,
            latest_server_url: r.latest_server_url,
            backup_urls: r.backup_urls,
            allow_http: r.allow_http,
            user_name: r.user_name,
            user_id: r.user_id,
            server_id: r.server_id,
            device_id: r.device_id,
            has_password: r.password_ref.is_some(),
            has_token: r.token_ref.is_some(),
            auth_state: r.auth_state,
            prefer_original_strm: r.prefer_original_strm,
            rev: r.rev,
            created_at: r.created_at,
            modified_at: r.modified_at,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserDataDto {
    pub key: Option<String>,
    pub is_favorite: bool,
    pub is_watchlisted: bool,
    pub played: bool,
    pub playback_position_ticks: Ticks,
    pub play_count: i64,
    pub last_played_date: Option<String>,
    pub played_percentage: Option<f64>,
    pub unplayed_item_count: Option<i64>,
}

impl From<UserDataWire> for UserDataDto {
    fn from(w: UserDataWire) -> Self {
        Self {
            key: w.key,
            is_favorite: w.is_favorite,
            is_watchlisted: w.is_watchlisted,
            played: w.played,
            playback_position_ticks: Ticks(w.playback_position_ticks.unwrap_or(0)),
            play_count: w.play_count.unwrap_or(0),
            last_played_date: w.last_played_date,
            played_percentage: w.played_percentage,
            unplayed_item_count: w.unplayed_item_count,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaStreamDto {
    pub index: Option<i32>,
    pub kind: Option<String>,
    pub codec: Option<String>,
    pub is_external: bool,
    pub is_text_subtitle_stream: bool,
    pub display_title: Option<String>,
    pub language: Option<String>,
    pub is_default: bool,
    pub bit_rate: Option<Bytes>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub channels: Option<u32>,
    pub channel_layout: Option<String>,
    pub sample_rate: Option<u32>,
    pub video_range: Option<String>,
    pub video_range_type: Option<String>,
    pub profile: Option<String>,
    pub real_frame_rate: Option<f64>,
    pub color_space: Option<String>,
    pub color_primaries: Option<String>,
    pub bit_depth: Option<u32>,
}

impl From<MediaStreamWire> for MediaStreamDto {
    fn from(w: MediaStreamWire) -> Self {
        Self {
            index: w.index,
            kind: w.kind,
            codec: w.codec,
            is_external: w.is_external.unwrap_or(false),
            is_text_subtitle_stream: w.is_text_subtitle_stream.unwrap_or(false),
            display_title: w.display_title,
            language: w.language,
            is_default: w.is_default.unwrap_or(false),
            bit_rate: w.bit_rate.map(Bytes),
            width: w.width,
            height: w.height,
            channels: w.channels,
            channel_layout: w.channel_layout,
            sample_rate: w.sample_rate,
            video_range: w.video_range,
            video_range_type: w.video_range_type,
            profile: w.profile,
            real_frame_rate: w.real_frame_rate,
            color_space: w.color_space,
            color_primaries: w.color_primaries,
            bit_depth: w.bit_depth,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSourceDto {
    pub id: String,
    pub name: Option<String>,
    pub container: Option<String>,
    pub size: Option<Bytes>,
    pub run_time_ticks: Option<Ticks>,
    pub protocol: Option<String>,
    pub is_smb: bool,
    pub origin_drive: Option<String>,
    pub origin_directory: Option<String>,
    pub origin_file_name: Option<String>,
    pub media_streams: Vec<MediaStreamDto>,
}

impl From<MediaSourceWire> for MediaSourceDto {
    fn from(w: MediaSourceWire) -> Self {
        let is_smb = w
            .path
            .as_deref()
            .is_some_and(|p| p.to_ascii_lowercase().starts_with("smb://"))
            || w.x_origin_direct_stream_url
                .as_deref()
                .is_some_and(|p| p.to_ascii_lowercase().starts_with("smb://"));
        let (origin_drive, origin_directory, origin_file_name) = match w.origin {
            Some(o) => (o.drive, o.directory, o.file_name),
            None => (None, None, None),
        };
        Self {
            id: w.id,
            name: w.name,
            container: w.container,
            size: w.size.map(Bytes),
            run_time_ticks: w.run_time_ticks.map(Ticks),
            protocol: w.protocol,
            is_smb,
            origin_drive,
            origin_directory,
            origin_file_name,
            media_streams: w
                .media_streams
                .into_iter()
                .map(MediaStreamDto::from)
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonDto {
    pub id: Option<String>,
    pub name: String,
    pub role: Option<String>,
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonDetailDto {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birth_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birth_place: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_url: Option<String>,
    pub provider_ids: HashMap<String, String>,
    pub capability_supported: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpcomingListDto {
    pub items: Vec<ItemDto>,
    pub total_record_count: i64,
    pub capability_supported: bool,
    pub from_cache: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenreDto {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_count: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenreListDto {
    pub items: Vec<GenreDto>,
    pub total_record_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterDto {
    pub start_position_ticks: Ticks,
    pub name: Option<String>,
    pub marker_type: Option<String>,
    #[serde(default)]
    pub image_tag: Option<String>,
}

/// Token-free image URLs using the custom `rex-img://` Tauri protocol (B8).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemImagesDto {
    pub primary_url: Option<String>,
    pub backdrop_url: Option<String>,
    pub logo_url: Option<String>,
}

/// Build a token-free `rex-img://` URL for WebView consumption (B8).
pub fn build_rex_img_url(
    catalog_id: &str,
    item_id: &str,
    image_type: &str,
    index: u32,
    tag: Option<&str>,
) -> String {
    let base = format!("rex-img://localhost/{catalog_id}/{item_id}/{image_type}/{index}");
    match tag.filter(|t| !t.is_empty()) {
        Some(tag) => {
            let query = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("tag", tag)
                .finish();
            format!("{base}?{query}")
        }
        None => base,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDto {
    pub id: String,
    pub catalog_id: String,
    pub name: String,
    pub item_type: ItemType,
    pub is_folder: bool,
    pub server_id: Option<String>,
    pub parent_id: Option<String>,
    pub collection_type: Option<String>,
    pub sort_name: Option<String>,
    pub overview: Option<String>,
    pub production_year: Option<i32>,
    pub premiere_date: Option<String>,
    pub date_created: Option<String>,
    pub run_time_ticks: Option<Ticks>,
    pub provider_ids: HashMap<String, String>,
    pub genres: Vec<String>,
    pub studios: Vec<String>,
    pub images: ItemImagesDto,
    pub user_data: Option<UserDataDto>,
    pub media_sources: Vec<MediaSourceDto>,
    pub series_id: Option<String>,
    pub series_name: Option<String>,
    pub season_id: Option<String>,
    pub season_name: Option<String>,
    pub parent_index_number: Option<i32>,
    pub index_number: Option<i32>,
    pub index_number_end: Option<i32>,
    pub child_count: Option<i32>,
    pub community_rating: Option<f64>,
    pub people: Vec<PersonDto>,
    pub chapters: Vec<ChapterDto>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub trickplay: HashMap<String, HashMap<String, TrickplayInfoWire>>,
}

impl ItemDto {
    pub fn from_wire(catalog_id: &str, w: ItemWire) -> Self {
        let primary_tag = w.image_tags.get("Primary").cloned().or_else(|| {
            w.images
                .iter()
                .find(|i| i.image_type.eq_ignore_ascii_case("Primary"))
                .and_then(|i| i.image_tag.clone())
        });
        let backdrop_tag = w.backdrop_image_tags.first().cloned().or_else(|| {
            w.images
                .iter()
                .find(|i| i.image_type.eq_ignore_ascii_case("Backdrop"))
                .and_then(|i| i.image_tag.clone())
        });
        let logo_tag = w.image_tags.get("Logo").cloned().or_else(|| {
            w.images
                .iter()
                .find(|i| i.image_type.eq_ignore_ascii_case("Logo"))
                .and_then(|i| i.image_tag.clone())
        });

        let series_id = w.series_id.as_deref().filter(|id| !id.is_empty());
        let image_url = |id: Option<&str>, kind: &str, tag: Option<&str>| {
            let tag = tag.filter(|tag| !tag.is_empty())?;
            Some(build_rex_img_url(catalog_id, id?, kind, 0, Some(tag)))
        };
        let parent_image_url = |id: Option<&str>, kind: &str, tag: Option<&str>| {
            image_url(id.filter(|id| !id.is_empty()).or(series_id), kind, tag)
        };
        let images = ItemImagesDto {
            primary_url: image_url(Some(&w.id), "Primary", primary_tag.as_deref()).or_else(|| {
                if w.item_type == ItemType::Season {
                    image_url(series_id, "Primary", w.series_primary_image_tag.as_deref())
                } else {
                    None
                }
            }),
            backdrop_url: image_url(Some(&w.id), "Backdrop", backdrop_tag.as_deref())
                .or_else(|| {
                    parent_image_url(
                        w.parent_backdrop_item_id.as_deref(),
                        "Backdrop",
                        w.parent_backdrop_image_tags
                            .as_ref()?
                            .first()
                            .map(String::as_str),
                    )
                })
                .or_else(|| {
                    parent_image_url(
                        w.parent_thumb_item_id.as_deref(),
                        "Thumb",
                        w.parent_thumb_image_tag.as_deref(),
                    )
                }),
            logo_url: image_url(Some(&w.id), "Logo", logo_tag.as_deref()).or_else(|| {
                parent_image_url(
                    w.parent_logo_item_id.as_deref(),
                    "Logo",
                    w.parent_logo_image_tag.as_deref(),
                )
            }),
        };

        Self {
            id: w.id,
            catalog_id: catalog_id.to_string(),
            name: w.name,
            item_type: w.item_type,
            is_folder: w.is_folder.unwrap_or(false),
            server_id: w.server_id,
            parent_id: w.parent_id,
            collection_type: w.collection_type,
            sort_name: w.sort_name,
            overview: w.overview,
            production_year: w.production_year,
            premiere_date: w.premiere_date,
            date_created: w.date_created,
            run_time_ticks: w.run_time_ticks.map(Ticks),
            provider_ids: w.provider_ids,
            genres: w.genres,
            studios: w.studios.into_iter().map(|s| s.name).collect(),
            images,
            user_data: w.user_data.map(UserDataDto::from),
            media_sources: w
                .media_sources
                .into_iter()
                .map(MediaSourceDto::from)
                .collect(),
            series_id: w.series_id,
            series_name: w.series_name,
            season_id: w.season_id,
            season_name: w.season_name,
            parent_index_number: w.parent_index_number,
            index_number: w.index_number,
            index_number_end: w.index_number_end,
            child_count: w.child_count,
            community_rating: w.community_rating,
            people: w
                .people
                .into_iter()
                .map(|p| {
                    let primary_url = match (
                        p.id.as_deref().filter(|s| !s.is_empty()),
                        p.primary_image_tag.as_deref().filter(|s| !s.is_empty()),
                    ) {
                        (Some(pid), Some(tag)) => {
                            Some(build_rex_img_url(catalog_id, pid, "Primary", 0, Some(tag)))
                        }
                        _ => None,
                    };
                    PersonDto {
                        id: p.id,
                        name: p.name,
                        role: p.role,
                        kind: p.kind,
                        primary_url,
                    }
                })
                .collect(),
            trickplay: w.trickplay,
            chapters: w
                .chapters
                .into_iter()
                .map(|c| ChapterDto {
                    start_position_ticks: Ticks(c.start_position_ticks.unwrap_or(0)),
                    name: c.name,
                    marker_type: c.marker_type,
                    image_tag: c.image_tag,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemListDto {
    pub items: Vec<ItemDto>,
    pub total_record_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackInfoDto {
    pub media_sources: Vec<MediaSourceDto>,
    pub play_session_id: Option<String>,
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntryDto {
    pub id: String,
    pub item_id: String,
    pub name: String,
    pub media_source_id: Option<String>,
    pub source_name: Option<String>,
    pub client: Option<String>,
    pub device_name: Option<String>,
    pub started_at: Option<String>,
    pub stopped_at: Option<String>,
    pub playback_position_ticks: Ticks,
    pub run_time_ticks: Option<Ticks>,
    pub completed: bool,
    pub played_percentage: Option<f64>,
}

impl From<HistoryEntryWire> for HistoryEntryDto {
    fn from(w: HistoryEntryWire) -> Self {
        Self {
            id: w.id,
            item_id: w.item_id,
            name: w.name,
            media_source_id: w.media_source_id,
            source_name: w.source_name,
            client: w.client,
            device_name: w.device_name,
            started_at: w.started_at,
            stopped_at: w.stopped_at,
            playback_position_ticks: Ticks(w.playback_position_ticks.unwrap_or(0)),
            run_time_ticks: w.run_time_ticks.map(Ticks),
            completed: w.completed,
            played_percentage: w.played_percentage,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackHistoryDto {
    pub items: Vec<HistoryEntryDto>,
    pub total_record_count: i64,
    pub next_cursor: Option<String>,
}

/// Strongly typed Emby universal list query parameters (spec §3).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemsQueryParams {
    pub parent_id: Option<String>,
    pub recursive: Option<bool>,
    pub include_item_types: Option<Vec<String>>,
    pub search_term: Option<String>,
    pub ids: Option<Vec<String>>,
    pub any_provider_id_equals: Option<Vec<String>>,
    pub is_played: Option<bool>,
    pub is_favorite: Option<bool>,
    pub is_watchlisted: Option<bool>,
    pub filters: Option<Vec<String>>,
    pub sort_by: Option<Vec<String>>,
    pub sort_order: Option<String>,
    pub group_items_into_collections: Option<bool>,
    pub genres: Option<Vec<String>>,
    pub studios: Option<Vec<String>>,
    pub person_ids: Option<Vec<String>>,
    pub years: Option<Vec<i32>>,
    pub official_ratings: Option<Vec<String>>,
    pub start_item_id: Option<String>,
    pub start_index: Option<i64>,
    pub limit: Option<u32>,
    pub season_id: Option<String>,
    pub season: Option<i32>,
}

impl ItemsQueryParams {
    pub fn to_query_pairs(&self) -> Vec<(String, String)> {
        let mut pairs = Vec::new();
        if let Some(ref v) = self.parent_id {
            if !v.is_empty() {
                pairs.push(("ParentId".into(), v.clone()));
            }
        }
        if let Some(v) = self.recursive {
            pairs.push(("Recursive".into(), v.to_string()));
        }
        if let Some(ref v) = self.include_item_types {
            if !v.is_empty() {
                pairs.push(("IncludeItemTypes".into(), v.join(",")));
            }
        }
        if let Some(ref v) = self.search_term {
            if !v.trim().is_empty() {
                pairs.push(("SearchTerm".into(), v.clone()));
            }
        }
        if let Some(ref v) = self.ids {
            if !v.is_empty() {
                pairs.push(("Ids".into(), v.join(",")));
            }
        }
        if let Some(ref v) = self.any_provider_id_equals {
            if !v.is_empty() {
                let capped: Vec<&str> = v.iter().take(100).map(String::as_str).collect();
                pairs.push(("AnyProviderIdEquals".into(), capped.join(",")));
            }
        }
        if let Some(v) = self.is_played {
            pairs.push(("IsPlayed".into(), v.to_string()));
        }
        if let Some(v) = self.is_favorite {
            pairs.push(("IsFavorite".into(), v.to_string()));
        }
        if let Some(v) = self.is_watchlisted {
            pairs.push(("IsWatchlisted".into(), v.to_string()));
        }
        if let Some(ref v) = self.filters {
            if !v.is_empty() {
                pairs.push(("Filters".into(), v.join(",")));
            }
        }
        if let Some(ref v) = self.sort_by {
            if !v.is_empty() {
                pairs.push(("SortBy".into(), v.join(",")));
            }
        }
        if let Some(ref v) = self.sort_order {
            if matches!(v.as_str(), "Ascending" | "Descending") {
                pairs.push(("SortOrder".into(), v.clone()));
            }
        }
        if let Some(v) = self.group_items_into_collections {
            pairs.push(("GroupItemsIntoCollections".into(), v.to_string()));
        }
        if let Some(ref v) = self.genres {
            if !v.is_empty() {
                pairs.push(("Genres".into(), v.join(",")));
            }
        }
        if let Some(ref v) = self.studios {
            if !v.is_empty() {
                pairs.push(("Studios".into(), v.join(",")));
            }
        }
        if let Some(ref v) = self.person_ids {
            if !v.is_empty() {
                let capped: Vec<&str> = v
                    .iter()
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .take(50)
                    .collect();
                if !capped.is_empty() {
                    pairs.push(("PersonIds".into(), capped.join(",")));
                }
            }
        }
        if let Some(ref v) = self.years {
            if !v.is_empty() {
                let capped: Vec<String> = v.iter().take(50).map(|y| y.to_string()).collect();
                pairs.push(("Years".into(), capped.join(",")));
            }
        }
        if let Some(ref v) = self.official_ratings {
            if !v.is_empty() {
                let capped: Vec<&str> = v
                    .iter()
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .take(50)
                    .collect();
                if !capped.is_empty() {
                    pairs.push(("OfficialRatings".into(), capped.join(",")));
                }
            }
        }
        if let Some(ref v) = self.start_item_id {
            if !v.is_empty() {
                pairs.push(("StartItemId".into(), v.clone()));
            }
        }
        if let Some(ref v) = self.season_id {
            if !v.is_empty() {
                pairs.push(("SeasonId".into(), v.clone()));
            }
        }
        if let Some(v) = self.season {
            pairs.push(("Season".into(), v.to_string()));
        }

        let start_index = self.start_index.unwrap_or(0).max(0);
        let limit = self.limit.unwrap_or(50).clamp(1, 200);
        pairs.push(("StartIndex".into(), start_index.to_string()));
        pairs.push(("Limit".into(), limit.to_string()));
        pairs
    }
}

// ---------------------------------------------------------------------------
// PlaybackInfo MediaSource classification & header sanitization (§4.3)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum ClassifiedMediaSource {
    Http {
        source_id: String,
        name: String,
        url: String,
        headers: Vec<(String, String)>,
        is_same_origin: bool,
        external_subtitles: Vec<String>,
        runtime_ticks: Option<i64>,
    },
    Smb {
        source_id: String,
        name: String,
        smb_url: SmbUrl,
        external_subtitles: Vec<SmbUrl>,
        runtime_ticks: Option<i64>,
    },
    Unsupported {
        source_id: String,
        name: String,
        reason: String,
    },
}

pub fn urls_same_origin(a: &Url, b: &Url) -> bool {
    a.scheme().eq_ignore_ascii_case(b.scheme())
        && a.host_str()
            .zip(b.host_str())
            .is_some_and(|(ha, hb)| ha.eq_ignore_ascii_case(hb))
        && a.port_or_known_default() == b.port_or_known_default()
}

/// Classify a `MediaSourceWire` into `Http`, `Smb`, or `Unsupported` per §4.3.
pub fn classify_media_source(
    source: &MediaSourceWire,
    trusted_base: &Url,
    allow_http: bool,
    emby_token: Option<&str>,
) -> ClassifiedMediaSource {
    let source_id = source.id.clone();
    let name = source.name.clone().unwrap_or_else(|| source_id.clone());

    // 1. Check SMB sources first (`XOriginDirectStreamUrl` or `Path` starting with `smb://`).
    let smb_candidate = source
        .x_origin_direct_stream_url
        .as_deref()
        .filter(|s| s.to_ascii_lowercase().starts_with("smb://"))
        .or_else(|| {
            source
                .path
                .as_deref()
                .filter(|s| s.to_ascii_lowercase().starts_with("smb://"))
        });

    if let Some(raw_smb) = smb_candidate {
        match parse_smb_url(raw_smb) {
            Ok(smb_url) => {
                let mut subs = Vec::new();
                for stream in &source.media_streams {
                    let is_sub = stream
                        .kind
                        .as_deref()
                        .is_some_and(|k| k.eq_ignore_ascii_case("Subtitle"));
                    if is_sub && stream.is_external.unwrap_or(false) {
                        if let Some(ref sub_path) = stream.path {
                            if let Ok(parsed_sub) = parse_smb_url(sub_path) {
                                subs.push(parsed_sub);
                            }
                        }
                    }
                }
                return ClassifiedMediaSource::Smb {
                    source_id,
                    name,
                    smb_url,
                    external_subtitles: subs,
                    runtime_ticks: source.run_time_ticks,
                };
            }
            Err(err) => {
                return ClassifiedMediaSource::Unsupported {
                    source_id,
                    name,
                    reason: format!("Invalid SMB URL in MediaSource: {err}"),
                };
            }
        }
    }

    // 2. HTTP/HTTPS direct stream URL (or relative path resolved against trusted_base).
    let raw_http = source
        .direct_stream_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| source.path.as_deref().filter(|s| !s.trim().is_empty()));

    let Some(raw_http) = raw_http else {
        return ClassifiedMediaSource::Unsupported {
            source_id,
            name,
            reason: "MediaSource has no DirectStreamUrl or Path".to_string(),
        };
    };

    let parsed = match Url::parse(raw_http) {
        Ok(u) => u,
        Err(url::ParseError::RelativeUrlWithoutBase) => match trusted_base.join(raw_http) {
            Ok(u) => u,
            Err(err) => {
                return ClassifiedMediaSource::Unsupported {
                    source_id,
                    name,
                    reason: format!("Cannot resolve relative URL: {err}"),
                };
            }
        },
        Err(err) => {
            return ClassifiedMediaSource::Unsupported {
                source_id,
                name,
                reason: format!("Unsupported URL format: {err}"),
            };
        }
    };

    let scheme_ok = match parsed.scheme() {
        "https" => true,
        "http" => allow_http,
        _ => false,
    };
    if !scheme_ok {
        return ClassifiedMediaSource::Unsupported {
            source_id,
            name,
            reason: format!("Disallowed URL scheme '{}'", parsed.scheme()),
        };
    }

    let is_same_origin = urls_same_origin(&parsed, trusted_base);

    // Validate & sanitize server-supplied `RequiredHttpHeaders`.
    let mut headers = Vec::new();
    if let Some(ref req_headers) = source.required_http_headers {
        for (k, v) in req_headers {
            let k_lower = k.trim().to_ascii_lowercase();
            if STRIPPED_REQUIRED_HEADERS.contains(&k_lower.as_str()) {
                continue;
            }
            if validate_header_pair(k, v).is_ok() {
                headers.push((k.trim().to_string(), v.clone()));
            } else {
                warn!(header = %k, "Dropped invalid RequiredHttpHeader from MediaSource");
            }
        }
    }

    // Attach Emby token ONLY when the stream URL is strictly same-origin with the catalog server.
    if is_same_origin {
        if let Some(token) = emby_token {
            let already_has_token = headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("x-emby-token"));
            if !already_has_token && validate_header_pair("X-Emby-Token", token).is_ok() {
                headers.push(("X-Emby-Token".to_string(), token.to_string()));
            }
        }
    }

    // Collect external HTTP subtitles (strictly http/https).
    let mut external_subtitles = Vec::new();
    for stream in &source.media_streams {
        let is_sub = stream
            .kind
            .as_deref()
            .is_some_and(|k| k.eq_ignore_ascii_case("Subtitle"));
        if is_sub && stream.is_external.unwrap_or(false) {
            if let Some(ref deliv) = stream.delivery_url {
                if let Ok(sub_url) = Url::parse(deliv).or_else(|_| trusted_base.join(deliv)) {
                    if sub_url.scheme() == "https" || (allow_http && sub_url.scheme() == "http") {
                        external_subtitles.push(sub_url.to_string());
                    }
                }
            }
        }
    }

    ClassifiedMediaSource::Http {
        source_id,
        name,
        url: parsed.to_string(),
        headers,
        is_same_origin,
        external_subtitles,
        runtime_ticks: source.run_time_ticks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lossy_item_list_decodes_int_ids_float_ticks_unknown_types_and_skips_bad_entries() {
        let raw = r#"{
            "TotalRecordCount": 3,
            "Items": [
                {
                    "Id": 1001,
                    "Name": "Valid Movie",
                    "Type": "Movie",
                    "RunTimeTicks": 54000000000.4,
                    "ParentId": 99,
                    "UserData": {
                        "UnplayedItemCount": 7,
                        "PlaybackPositionTicks": 120000000.2
                    },
                    "MediaSources": [
                        {"Id": 55, "Size": 9007199254740993}
                    ]
                },
                {
                    "Id": "weird-1",
                    "Name": "Future Entity",
                    "Type": "UnknownBrandNewType2027"
                },
                "completely_broken_non_object_entry"
            ]
        }"#;

        let list: ItemListWire = serde_json::from_str(raw).unwrap();
        assert_eq!(list.items.len(), 2);
        assert_eq!(list.items[0].id, "1001");
        assert_eq!(list.items[0].parent_id.as_deref(), Some("99"));
        assert_eq!(list.items[0].run_time_ticks, Some(54_000_000_000));
        assert_eq!(list.items[0].media_sources[0].id, "55");
        assert_eq!(
            list.items[0].media_sources[0].size,
            Some(9_007_199_254_740_993)
        );
        assert_eq!(list.items[1].item_type, ItemType::Other);

        // Verify DTO serializes 64-bit ticks & size as strings and never exposes tokens in images.
        let dto = ItemDto::from_wire("cat-1", list.items[0].clone());
        let val = serde_json::to_value(&dto).unwrap();
        assert_eq!(val["runTimeTicks"], "54000000000");
        assert_eq!(val["mediaSources"][0]["size"], "9007199254740993");
        assert_eq!(val["userData"]["unplayedItemCount"], 7);
        assert_eq!(val["userData"]["playbackPositionTicks"], "120000000");
    }

    #[test]
    fn episode_uses_own_primary_and_inherits_backdrop_and_logo() {
        let mut wire: ItemWire = serde_json::from_value(serde_json::json!({
            "Id": "episode",
            "Type": "Episode",
            "SeriesId": 100,
            "SeriesPrimaryImageTag": "series-primary",
            "BackdropImageTags": [],
            "ParentBackdropItemId": 101,
            "ParentBackdropImageTags": ["parent-backdrop", "second-backdrop"],
            "ParentLogoItemId": 102,
            "ParentLogoImageTag": "parent-logo",
            "ParentThumbItemId": 103,
            "ParentThumbImageTag": "parent-thumb"
        }))
        .unwrap();
        let images = ItemDto::from_wire("cat", wire.clone()).images;
        assert_eq!(images.primary_url, None);
        assert_eq!(
            images.backdrop_url.as_deref(),
            Some("rex-img://localhost/cat/101/Backdrop/0?tag=parent-backdrop")
        );
        assert_eq!(
            images.logo_url.as_deref(),
            Some("rex-img://localhost/cat/102/Logo/0?tag=parent-logo")
        );

        wire.image_tags
            .insert("Primary".into(), "episode-still".into());
        let with_still = ItemDto::from_wire("cat", wire).images;
        assert_eq!(
            with_still.primary_url.as_deref(),
            Some("rex-img://localhost/cat/episode/Primary/0?tag=episode-still")
        );
        assert_eq!(with_still.backdrop_url, images.backdrop_url);
        assert_eq!(with_still.logo_url, images.logo_url);
    }

    #[test]
    fn season_prefers_own_artwork_and_can_fall_back_to_series_artwork() {
        let mut wire: ItemWire = serde_json::from_value(serde_json::json!({
            "Id": "season",
            "Type": "Season",
            "SeriesId": "series",
            "ImageTags": {"Primary": "own-primary", "Logo": "own-logo"},
            "BackdropImageTags": ["own-backdrop"],
            "ParentBackdropImageTags": null,
            "ParentLogoImageTag": "series-logo",
            "ParentThumbImageTag": "series-thumb",
            "SeriesPrimaryImageTag": "series-primary"
        }))
        .unwrap();

        let own = ItemDto::from_wire("cat", wire.clone()).images;
        assert_eq!(
            own.primary_url.as_deref(),
            Some("rex-img://localhost/cat/season/Primary/0?tag=own-primary")
        );
        assert_eq!(
            own.backdrop_url.as_deref(),
            Some("rex-img://localhost/cat/season/Backdrop/0?tag=own-backdrop")
        );
        assert_eq!(
            own.logo_url.as_deref(),
            Some("rex-img://localhost/cat/season/Logo/0?tag=own-logo")
        );

        wire.backdrop_image_tags.clear();
        wire.image_tags.clear();
        let inherited = ItemDto::from_wire("cat", wire).images;
        assert_eq!(
            inherited.primary_url.as_deref(),
            Some("rex-img://localhost/cat/series/Primary/0?tag=series-primary")
        );
        assert_eq!(
            inherited.backdrop_url.as_deref(),
            Some("rex-img://localhost/cat/series/Thumb/0?tag=series-thumb")
        );
        assert_eq!(
            inherited.logo_url.as_deref(),
            Some("rex-img://localhost/cat/series/Logo/0?tag=series-logo")
        );
    }

    #[test]
    fn classify_media_source_scopes_token_to_same_origin_and_strips_unsafe_headers() {
        let base = Url::parse("https://drivemby.com/emby").unwrap();
        let mut req_headers = HashMap::new();
        req_headers.insert("Host".into(), "evil.host".into());
        req_headers.insert("Content-Length".into(), "999".into());
        req_headers.insert("Connection".into(), "close".into());
        req_headers.insert("Transfer-Encoding".into(), "chunked".into());
        req_headers.insert("X-Bad".into(), "ok\r\nEvil: 1".into());
        req_headers.insert("Referer".into(), "https://pan.example.com/".into());

        // Cross-origin CDN source: must NOT attach X-Emby-Token
        let cdn_src = MediaSourceWire {
            id: "s1".into(),
            direct_stream_url: Some("https://cdn.example.net/video.mkv".into()),
            required_http_headers: Some(req_headers.clone()),
            ..Default::default()
        };
        match classify_media_source(&cdn_src, &base, false, Some("secret-tok")) {
            ClassifiedMediaSource::Http {
                headers,
                is_same_origin,
                ..
            } => {
                assert!(!is_same_origin);
                assert_eq!(
                    headers,
                    vec![("Referer".into(), "https://pan.example.com/".into())]
                );
            }
            other => panic!("expected Http, got {other:?}"),
        }

        // Same-origin relative URL: MUST attach X-Emby-Token
        let local_src = MediaSourceWire {
            id: "s2".into(),
            direct_stream_url: Some("/emby/Videos/1/stream".into()),
            ..Default::default()
        };
        match classify_media_source(&local_src, &base, false, Some("secret-tok")) {
            ClassifiedMediaSource::Http {
                url,
                headers,
                is_same_origin,
                ..
            } => {
                assert!(is_same_origin);
                assert_eq!(url, "https://drivemby.com/emby/Videos/1/stream");
                assert!(headers
                    .iter()
                    .any(|(k, v)| k == "X-Emby-Token" && v == "secret-tok"));
            }
            other => panic!("expected Http, got {other:?}"),
        }
    }
}
