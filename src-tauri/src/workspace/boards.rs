//! Home boards CRUD, locking, subscription sync, and strict §3.5 import/export validation.

use std::collections::BTreeMap;
use std::time::Duration;

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use tauri::{AppHandle, Emitter, State, WebviewWindow};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::error::{now_unix_ms, require_window_label, AppError, AppResult};
use crate::rexscript::manager::ScriptEngineHub;
use crate::rexscript::net::{
    has_signed_or_credential_url, validate_egress_url, ControlledDownload, RexNetService,
};
use crate::rexscript::types::{is_sensitive_param_name, WidgetMetadata};
use crate::storage::db::{check_safe_rev, map_sqlite_err, Db};

pub const MAX_BOARD_IMPORT_BYTES: usize = 1_048_576; // 1 MiB
pub const MAX_BOARD_JSON_DEPTH: usize = 16;
pub const MAX_BOARD_SECTIONS: usize = 64;
pub const MAX_SECTION_PARAMS: usize = 32;
pub const MAX_PARAM_KEY_CHARS: usize = 64;
pub const MAX_PARAM_VAL_CHARS: usize = 512;
pub const BOARD_SCHEMA_VERSION: i64 = 1;
const BOARD_SUBSCRIBE_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BoardWidgetStyle {
    Banner,
    Stack,
    StackEditorial,
    PosterCollage,
    Cover,
    List,
    ListCompact,
    PosterWall,
    BackdropFeature,
    FullWidthBackdrop,
    FullWidthPoster,
    FullWidthWatchProgress,
    PersonRail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DrivembyBoardPreset {
    Resume,
    NextUp,
    Latest,
    Movies,
    Tvshows,
    Boxsets,
    Watchlist,
    Favorites,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SavedFilterSnapshot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year_preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year_from: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year_to: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genres: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub studio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_order: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyword: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ids: Option<Vec<String>>,
}

/// Strictly tagged section data source supporting both the frontend's `BoardSectionSource`
/// and the §3.5 canonical `dataSource.kind` variants, with `deny_unknown_fields` on every variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
pub enum BoardSectionSource {
    #[serde(rename = "drivemby", rename_all = "camelCase")]
    Drivemby {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        catalog_id: Option<String>,
        preset: DrivembyBoardPreset,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        view_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        genres: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sort_by: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sort_order: Option<String>,
    },
    #[serde(rename = "rexscript", rename_all = "camelCase")]
    Rexscript {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        install_id: Option<String>,
        widget_id: String,
        module_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        function_name: Option<String>,
        #[serde(default)]
        params: BTreeMap<String, String>,
    },
    #[serde(rename = "savedFilter", rename_all = "camelCase")]
    SavedFilter {
        filter_id: String,
        label: String,
        query: Box<SavedFilterSnapshot>,
    },
    #[serde(rename = "local_subscriptions", rename_all = "camelCase")]
    LocalSubscriptions {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        params: BTreeMap<String, String>,
    },
    // §3.5 explicit canonical aliases
    #[serde(rename = "drivemby_resume", rename_all = "camelCase")]
    DrivembyResume {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        catalog_id: Option<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        params: BTreeMap<String, String>,
    },
    #[serde(rename = "drivemby_next_up", rename_all = "camelCase")]
    DrivembyNextUp {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        catalog_id: Option<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        params: BTreeMap<String, String>,
    },
    #[serde(rename = "drivemby_latest", rename_all = "camelCase")]
    DrivembyLatest {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        catalog_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_id: Option<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        params: BTreeMap<String, String>,
    },
    #[serde(rename = "drivemby_items", rename_all = "camelCase")]
    DrivembyItems {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        catalog_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_id: Option<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        params: BTreeMap<String, String>,
    },
    #[serde(rename = "drivemby_watchlist", rename_all = "camelCase")]
    DrivembyWatchlist {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        catalog_id: Option<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        params: BTreeMap<String, String>,
    },
    #[serde(rename = "drivemby_favorites", rename_all = "camelCase")]
    DrivembyFavorites {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        catalog_id: Option<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        params: BTreeMap<String, String>,
    },
    #[serde(rename = "rexscript_module", rename_all = "camelCase")]
    RexscriptModule {
        widget_id: String,
        module_id: String,
        #[serde(default)]
        params: BTreeMap<String, String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoardSection {
    #[serde(alias = "id")]
    pub section_id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    pub style: BoardWidgetStyle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default, alias = "limit", skip_serializing_if = "Option::is_none")]
    pub max_items: Option<u32>,
    #[serde(alias = "dataSource")]
    pub source: BoardSectionSource,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BoardExportBody {
    pub name: String,
    pub sections: Vec<BoardSection>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RexBoardExportV1 {
    pub schema_version: i64,
    #[serde(default)]
    pub exported_at: i64,
    pub board: BoardExportBody,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeBoardDto {
    pub id: String,
    pub environment_id: String,
    pub name: String,
    pub source_type: String,
    pub source_url: Option<String>,
    pub locked: bool,
    pub schema_version: i64,
    pub sections: Vec<BoardSection>,
    pub last_synced_at: Option<i64>,
    pub last_sync_error: Option<String>,
    pub sort_order: i64,
    pub rev: i64,
    pub created_at: i64,
    pub modified_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardChangedEvent {
    pub action: String,
    pub environment_id: String,
    pub board_id: String,
    pub rev: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardUpdateRequest {
    pub board_id: String,
    pub name: Option<String>,
    pub locked: Option<bool>,
    pub sections: Option<Vec<BoardSection>>,
    pub expected_rev: i64,
}

pub(super) fn validate_board_name(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 80 || raw.chars().any(char::is_control) {
        return Err(AppError::non_retryable(
            "board.invalidSchema",
            "Board name must be 1..=80 printable characters",
        ));
    }
    Ok(trimmed.to_string())
}

/// Reject arbitrary URL schemes inside imported/saved board fields (§3.5).
fn contains_active_url_scheme(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    [
        "javascript:",
        "vbscript:",
        "data:",
        "file:",
        "rex-img:",
        "smb:",
    ]
    .iter()
    .any(|scheme| lower.contains(scheme))
}

fn contains_disallowed_url_scheme(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    contains_active_url_scheme(&lower) || lower.contains("http://") || lower.contains("https://")
}

/// Recursively scan a JSON AST for nesting depth <= `max_depth` and prototype-pollution keys.
pub fn scan_json_ast_safety(
    value: &JsonValue,
    depth: usize,
    max_depth: usize,
    pollution_err_code: &'static str,
    depth_err_code: &'static str,
) -> AppResult<()> {
    if depth > max_depth {
        return Err(AppError::non_retryable(
            depth_err_code,
            format!("JSON nesting depth exceeds maximum allowed ({max_depth})"),
        ));
    }
    match value {
        JsonValue::Object(map) => {
            for (k, v) in map {
                if matches!(k.as_str(), "__proto__" | "constructor" | "prototype") {
                    return Err(AppError::non_retryable(
                        pollution_err_code,
                        format!("Forbidden prototype-pollution key '{k}' rejected"),
                    ));
                }
                scan_json_ast_safety(v, depth + 1, max_depth, pollution_err_code, depth_err_code)?;
            }
        }
        JsonValue::Array(arr) => {
            for item in arr {
                scan_json_ast_safety(
                    item,
                    depth + 1,
                    max_depth,
                    pollution_err_code,
                    depth_err_code,
                )?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn allowed_variants_for_style(style: BoardWidgetStyle) -> &'static [&'static str] {
    match style {
        BoardWidgetStyle::Banner => &["carousel", "single", "default", "hero", "compact", "wide"],
        BoardWidgetStyle::Stack => &["2x1", "2x2", "3x2", "4x4", "default", "cards", "wide"],
        BoardWidgetStyle::StackEditorial => &["default", "spotlight", "magazine"],
        BoardWidgetStyle::PosterCollage => &["4x4", "4x2", "default", "grid3", "grid4"],
        BoardWidgetStyle::Cover => &["portrait", "wide", "default", "square"],
        BoardWidgetStyle::List => &["3x3", "4x4", "default", "detailed", "numbered"],
        BoardWidgetStyle::ListCompact => &["1col", "2col", "default", "dense", "minimal"],
        BoardWidgetStyle::PosterWall => &["default", "grid", "shelf"],
        BoardWidgetStyle::BackdropFeature => &["default", "cinematic", "split"],
        BoardWidgetStyle::FullWidthBackdrop => &["default", "tall", "ambient"],
        BoardWidgetStyle::FullWidthPoster => &["standard", "large", "default", "rail"],
        BoardWidgetStyle::FullWidthWatchProgress => &["default", "resume", "compact"],
        BoardWidgetStyle::PersonRail => &["default", "circle", "card"],
    }
}

fn safe_backup_param_value(value: &str) -> bool {
    !contains_active_url_scheme(value)
        && (!contains_disallowed_url_scheme(value) || validate_egress_url(value, true).is_ok())
}

fn validate_params_map(
    idx: usize,
    params: &BTreeMap<String, String>,
    strict_import: bool,
) -> AppResult<()> {
    if params.len() > MAX_SECTION_PARAMS {
        return Err(AppError::non_retryable(
            "board.invalidSchema",
            format!("Section[{idx}] params exceed maximum of {MAX_SECTION_PARAMS} keys"),
        ));
    }
    for (k, v) in params {
        if k.is_empty()
            || k.chars().count() > MAX_PARAM_KEY_CHARS
            || k.chars().any(|c| c.is_control())
            || contains_disallowed_url_scheme(k)
            || matches!(k.as_str(), "__proto__" | "constructor" | "prototype")
        {
            return Err(AppError::non_retryable(
                "board.invalidSchema",
                format!("Section[{idx}] has invalid param key '{k}'"),
            ));
        }
        if v.chars().count() > MAX_PARAM_VAL_CHARS
            || v.chars().any(|c| c.is_control())
            || (strict_import && contains_disallowed_url_scheme(v))
        {
            return Err(AppError::non_retryable(
                "board.invalidSchema",
                format!("Section[{idx}] param '{k}' has invalid value"),
            ));
        }
    }
    Ok(())
}

fn validate_ident_opt(idx: usize, val: Option<&str>) -> AppResult<()> {
    if let Some(s) = val {
        if s.chars().count() > 128
            || s.chars().any(|c| c.is_control())
            || contains_disallowed_url_scheme(s)
        {
            return Err(AppError::non_retryable(
                "board.invalidSchema",
                format!("Section[{idx}] identifier is invalid"),
            ));
        }
    }
    Ok(())
}

fn validate_string_list(idx: usize, values: Option<&[String]>) -> AppResult<()> {
    let values = values.unwrap_or_default();
    if values.len() > 100 {
        return Err(AppError::non_retryable(
            "board.invalidSchema",
            format!("Section[{idx}] list cannot exceed 100 values"),
        ));
    }
    for value in values {
        validate_ident_opt(idx, Some(value))?;
    }
    Ok(())
}

pub fn validate_board_sections(sections: &[BoardSection], strict_import: bool) -> AppResult<()> {
    if sections.len() > MAX_BOARD_SECTIONS {
        return Err(AppError::non_retryable(
            "board.invalidSchema",
            format!("Board cannot exceed {MAX_BOARD_SECTIONS} sections"),
        ));
    }

    for (idx, sec) in sections.iter().enumerate() {
        let id = sec.section_id.trim();
        if id.is_empty()
            || id.len() > 64
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        {
            return Err(AppError::non_retryable(
                "board.invalidSchema",
                format!("Section[{idx}] sectionId must be 1..=64 ASCII [A-Za-z0-9_-] characters"),
            ));
        }
        let title = sec.title.trim();
        if title.is_empty()
            || title.chars().count() > 100
            || sec.title.chars().any(char::is_control)
            || (strict_import && contains_disallowed_url_scheme(title))
        {
            return Err(AppError::non_retryable(
                "board.invalidSchema",
                format!("Section[{idx}] title is invalid"),
            ));
        }
        if let Some(ref sub) = sec.subtitle {
            if sub.chars().count() > 200
                || sub.chars().any(|c| c.is_control())
                || (strict_import && contains_disallowed_url_scheme(sub))
            {
                return Err(AppError::non_retryable(
                    "board.invalidSchema",
                    format!("Section[{idx}] subtitle is invalid"),
                ));
            }
        }
        if let Some(ref variant) = sec.variant {
            let allowed = allowed_variants_for_style(sec.style);
            if !allowed.contains(&variant.as_str()) {
                return Err(AppError::non_retryable(
                    "board.invalidSchema",
                    format!(
                        "Section[{idx}] variant '{variant}' is not allowed for style {:?}",
                        sec.style
                    ),
                ));
            }
        }
        if let Some(limit) = sec.max_items {
            if !(1..=100).contains(&limit) {
                return Err(AppError::non_retryable(
                    "board.invalidSchema",
                    format!("Section[{idx}] maxItems must be within 1..=100"),
                ));
            }
        }

        match &sec.source {
            BoardSectionSource::Drivemby {
                catalog_id,
                view_id,
                genres,
                sort_by,
                sort_order,
                ..
            } => {
                for value in [catalog_id, view_id, sort_order] {
                    validate_ident_opt(idx, value.as_deref())?;
                }
                validate_string_list(idx, genres.as_deref())?;
                validate_string_list(idx, sort_by.as_deref())?;
            }
            BoardSectionSource::Rexscript {
                install_id,
                widget_id,
                module_id,
                function_name,
                params,
            } => {
                if widget_id.trim().is_empty() || module_id.trim().is_empty() {
                    return Err(AppError::non_retryable(
                        "board.invalidSchema",
                        format!(
                            "Section[{idx}] rexscript requires non-empty widgetId and moduleId"
                        ),
                    ));
                }
                validate_ident_opt(idx, install_id.as_deref())?;
                validate_ident_opt(idx, Some(widget_id.as_str()))?;
                validate_ident_opt(idx, Some(module_id.as_str()))?;
                validate_ident_opt(idx, function_name.as_deref())?;
                validate_params_map(idx, params, strict_import)?;
            }
            BoardSectionSource::RexscriptModule {
                widget_id,
                module_id,
                params,
            } => {
                if widget_id.trim().is_empty() || module_id.trim().is_empty() {
                    return Err(AppError::non_retryable(
                        "board.invalidSchema",
                        format!(
                            "Section[{idx}] rexscript_module requires non-empty widgetId and moduleId"
                        ),
                    ));
                }
                validate_ident_opt(idx, Some(widget_id.as_str()))?;
                validate_ident_opt(idx, Some(module_id.as_str()))?;
                validate_params_map(idx, params, strict_import)?;
            }
            BoardSectionSource::SavedFilter {
                filter_id,
                label,
                query,
            } => {
                validate_ident_opt(idx, Some(filter_id.as_str()))?;
                if label.trim().is_empty()
                    || label.chars().count() > 100
                    || label.chars().any(char::is_control)
                    || contains_disallowed_url_scheme(label)
                {
                    return Err(AppError::non_retryable(
                        "board.invalidSchema",
                        format!("Section[{idx}] savedFilter label is invalid"),
                    ));
                }
                for field in [
                    &query.media_type,
                    &query.year_preset,
                    &query.region,
                    &query.language,
                    &query.studio,
                    &query.sort_by,
                    &query.sort_order,
                    &query.custom_id,
                ] {
                    validate_ident_opt(idx, field.as_deref())?;
                }
                if query.keyword.as_deref().is_some_and(|keyword| {
                    keyword.chars().count() > 200
                        || keyword.chars().any(char::is_control)
                        || contains_disallowed_url_scheme(keyword)
                }) {
                    return Err(AppError::non_retryable(
                        "board.invalidSchema",
                        format!("Section[{idx}] savedFilter keyword is invalid"),
                    ));
                }
                validate_string_list(idx, query.genres.as_deref())?;
                validate_string_list(idx, query.source_ids.as_deref())?;
            }
            BoardSectionSource::LocalSubscriptions { status, params } => {
                validate_ident_opt(idx, status.as_deref())?;
                validate_params_map(idx, params, strict_import)?;
                if params
                    .values()
                    .any(|value| contains_active_url_scheme(value))
                {
                    return Err(AppError::non_retryable(
                        "board.invalidSchema",
                        format!(
                            "Section[{idx}] local subscriptions parameter has an unsafe scheme"
                        ),
                    ));
                }
            }
            BoardSectionSource::DrivembyResume { catalog_id, params }
            | BoardSectionSource::DrivembyNextUp { catalog_id, params }
            | BoardSectionSource::DrivembyWatchlist { catalog_id, params }
            | BoardSectionSource::DrivembyFavorites { catalog_id, params } => {
                validate_ident_opt(idx, catalog_id.as_deref())?;
                validate_params_map(idx, params, strict_import)?;
            }
            BoardSectionSource::DrivembyLatest {
                catalog_id,
                parent_id,
                params,
            }
            | BoardSectionSource::DrivembyItems {
                catalog_id,
                parent_id,
                params,
            } => {
                validate_ident_opt(idx, catalog_id.as_deref())?;
                validate_ident_opt(idx, parent_id.as_deref())?;
                validate_params_map(idx, params, strict_import)?;
            }
        }
    }

    Ok(())
}

/// Shared strict validator for both `board_import_json` and `board_sync_subscribed` (§3.5).
pub fn parse_and_validate_board_export(raw_json: &str) -> AppResult<RexBoardExportV1> {
    if raw_json.len() > MAX_BOARD_IMPORT_BYTES {
        return Err(AppError::non_retryable(
            "board.importTooLarge",
            "Board JSON payload exceeds 1 MiB maximum size",
        ));
    }

    let ast: JsonValue = serde_json::from_str(raw_json).map_err(|e| {
        AppError::non_retryable("board.invalidSchema", format!("Invalid JSON syntax: {e}"))
    })?;

    scan_json_ast_safety(
        &ast,
        0,
        MAX_BOARD_JSON_DEPTH,
        "board.prototypePollutionBlocked",
        "board.invalidSchema",
    )?;

    let obj = ast.as_object().ok_or_else(|| {
        AppError::non_retryable(
            "board.invalidSchema",
            "Board export root must be a JSON object",
        )
    })?;
    let version = obj
        .get("schemaVersion")
        .and_then(JsonValue::as_i64)
        .ok_or_else(|| {
            AppError::non_retryable(
                "board.invalidSchema",
                "Missing or invalid integer 'schemaVersion'",
            )
        })?;
    if version != BOARD_SCHEMA_VERSION {
        return Err(AppError::non_retryable(
            "board.unsupportedSchemaVersion",
            format!("Unsupported board schemaVersion {version} (expected {BOARD_SCHEMA_VERSION})"),
        ));
    }

    let mut parsed: RexBoardExportV1 = serde_json::from_value(ast).map_err(|e| {
        AppError::non_retryable(
            "board.invalidSchema",
            format!("Board JSON failed strict schema validation: {e}"),
        )
    })?;

    parsed.board.name = validate_board_name(&parsed.board.name)?;
    if contains_disallowed_url_scheme(&parsed.board.name) {
        return Err(AppError::non_retryable(
            "board.invalidSchema",
            "Board name cannot contain URL schemes",
        ));
    }
    strip_install_ids(&mut parsed.board.sections);
    validate_board_sections(&parsed.board.sections, true)?;
    Ok(parsed)
}

pub(super) fn strip_install_ids(sections: &mut [BoardSection]) {
    for section in sections {
        if let BoardSectionSource::Rexscript { install_id, .. } = &mut section.source {
            *install_id = None;
        }
    }
}

fn strip_local_ids_for_export(section: &mut BoardSection) {
    match &mut section.source {
        BoardSectionSource::Drivemby {
            catalog_id,
            view_id,
            ..
        } => {
            *catalog_id = None;
            *view_id = None;
        }
        BoardSectionSource::Rexscript { install_id, .. } => {
            *install_id = None;
        }
        BoardSectionSource::DrivembyResume { catalog_id, .. }
        | BoardSectionSource::DrivembyNextUp { catalog_id, .. }
        | BoardSectionSource::DrivembyWatchlist { catalog_id, .. }
        | BoardSectionSource::DrivembyFavorites { catalog_id, .. } => {
            *catalog_id = None;
        }
        BoardSectionSource::DrivembyLatest {
            catalog_id,
            parent_id,
            ..
        }
        | BoardSectionSource::DrivembyItems {
            catalog_id,
            parent_id,
            ..
        } => {
            *catalog_id = None;
            *parent_id = None;
        }
        BoardSectionSource::SavedFilter { query, .. } => {
            query.source_ids = None;
        }
        BoardSectionSource::LocalSubscriptions { .. }
        | BoardSectionSource::RexscriptModule { .. } => {}
    }
}

pub(super) fn redact_board_section_parameters(
    conn: &rusqlite::Connection,
    sections: &mut [BoardSection],
    sharing: bool,
) -> rusqlite::Result<()> {
    for section in sections {
        let (install_id, widget_id, module_id, params) = match &mut section.source {
            BoardSectionSource::Rexscript {
                install_id,
                widget_id,
                module_id,
                params,
                ..
            } => (install_id.as_deref(), widget_id, module_id, params),
            BoardSectionSource::RexscriptModule {
                widget_id,
                module_id,
                params,
            } => (None, widget_id, module_id, params),
            BoardSectionSource::LocalSubscriptions { params, .. }
            | BoardSectionSource::DrivembyResume { params, .. }
            | BoardSectionSource::DrivembyNextUp { params, .. }
            | BoardSectionSource::DrivembyLatest { params, .. }
            | BoardSectionSource::DrivembyItems { params, .. }
            | BoardSectionSource::DrivembyWatchlist { params, .. }
            | BoardSectionSource::DrivembyFavorites { params, .. } => {
                params.retain(|name, value| keep_board_param(name, value, sharing));
                continue;
            }
            _ => continue,
        };
        if params.is_empty() {
            continue;
        }

        let metadata: Option<String> = conn
            .prepare_cached(
                "SELECT metadata_json FROM installed_modules
                 WHERE install_id = ?1 OR widget_id = ?2
                 ORDER BY (install_id IS ?1) DESC, is_disabled ASC, sort_order ASC LIMIT 1",
            )?
            .query_row(rusqlite::params![install_id, widget_id.as_str()], |row| {
                row.get(0)
            })
            .optional()?;
        let metadata = metadata
            .as_deref()
            .and_then(|raw| serde_json::from_str::<WidgetMetadata>(raw).ok());
        let declared = metadata.iter().flat_map(|meta| {
            meta.global_params.iter().chain(
                meta.modules
                    .iter()
                    .filter(|module| module.id == *module_id)
                    .flat_map(|module| &module.params),
            )
        });
        let sensitive: std::collections::HashSet<_> = declared
            .filter(|param| param.is_sensitive())
            .map(|param| param.name.as_str())
            .collect();
        params.retain(|name, value| {
            !sensitive.contains(name.as_str()) && keep_board_param(name, value, sharing)
        });
    }
    Ok(())
}

fn keep_board_param(name: &str, value: &str, sharing: bool) -> bool {
    !is_sensitive_param_name(name)
        && !has_signed_or_credential_url(value)
        && if sharing {
            !contains_disallowed_url_scheme(value)
        } else {
            safe_backup_param_value(value)
        }
}

fn map_board_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<HomeBoardDto> {
    let sections_json: String = row.get(7)?;
    let sections: Vec<BoardSection> = serde_json::from_str(&sections_json).unwrap_or_default();
    Ok(HomeBoardDto {
        id: row.get(0)?,
        environment_id: row.get(1)?,
        name: row.get(2)?,
        source_type: row.get(3)?,
        source_url: row.get(4)?,
        locked: row.get::<_, i64>(5)? != 0,
        schema_version: row.get(6)?,
        sections,
        last_synced_at: row.get(8)?,
        last_sync_error: row.get(9)?,
        sort_order: row.get(10)?,
        rev: row.get(11)?,
        created_at: row.get(12)?,
        modified_at: row.get(13)?,
    })
}

pub async fn list_boards_db(db: &Db, environment_id: &str) -> AppResult<Vec<HomeBoardDto>> {
    let env_id = environment_id.to_string();
    db.read(move |conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, environment_id, name, source_type, source_url, locked, schema_version,
                        sections_json, last_synced_at, last_sync_error, sort_order, rev, created_at, modified_at
                 FROM home_boards
                 WHERE environment_id = ?1
                 ORDER BY sort_order ASC, created_at ASC",
            )
            .map_err(map_sqlite_err)?;
        let rows = stmt
            .query_map([&env_id], map_board_row)
            .map_err(map_sqlite_err)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(map_sqlite_err)?);
        }
        Ok(out)
    })
    .await
}

pub async fn get_board_db(db: &Db, board_id: &str) -> AppResult<Option<HomeBoardDto>> {
    let bid = board_id.to_string();
    db.read(move |conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, environment_id, name, source_type, source_url, locked, schema_version,
                        sections_json, last_synced_at, last_sync_error, sort_order, rev, created_at, modified_at
                 FROM home_boards
                 WHERE id = ?1",
            )
            .map_err(map_sqlite_err)?;
        let mut rows = stmt.query([&bid]).map_err(map_sqlite_err)?;
        if let Some(row) = rows.next().map_err(map_sqlite_err)? {
            Ok(Some(map_board_row(row).map_err(map_sqlite_err)?))
        } else {
            Ok(None)
        }
    })
    .await
}

pub async fn create_board_core(
    db: &Db,
    environment_id: String,
    name: String,
    sections: Vec<BoardSection>,
) -> AppResult<HomeBoardDto> {
    let name = validate_board_name(&name)?;
    validate_board_sections(&sections, false)?;
    let sections_json =
        serde_json::to_string(&sections).map_err(|e| AppError::internal(e.to_string()))?;
    let board_id = format!("board-{}", Uuid::new_v4());
    let now = now_unix_ms();

    db.write(move |tx| {
        let env_exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM environments WHERE id = ?1)",
                [&environment_id],
                |r| r.get::<_, i64>(0),
            )
            .map_err(map_sqlite_err)?
            != 0;
        if !env_exists {
            return Err(AppError::non_retryable(
                "environment.notFound",
                format!("Environment '{environment_id}' not found"),
            ));
        }
        let max_sort: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(sort_order), -1) FROM home_boards WHERE environment_id = ?1",
                [&environment_id],
                |r| r.get(0),
            )
            .map_err(map_sqlite_err)?;
        let sort_order = max_sort + 1;

        tx.execute(
            "INSERT INTO home_boards (
                id, environment_id, name, source_type, source_url, locked, schema_version,
                sections_json, last_synced_at, last_sync_error, sort_order, rev, created_at, modified_at
             ) VALUES (?1, ?2, ?3, 'custom', NULL, 0, 1, ?4, NULL, NULL, ?5, 1, ?6, ?6)",
            rusqlite::params![board_id, environment_id, name, sections_json, sort_order, now],
        )
        .map_err(map_sqlite_err)?;

        tx.query_row(
            "SELECT id, environment_id, name, source_type, source_url, locked, schema_version,
                    sections_json, last_synced_at, last_sync_error, sort_order, rev, created_at, modified_at
             FROM home_boards WHERE id = ?1",
            [&board_id],
            map_board_row,
        )
        .map_err(map_sqlite_err)
    })
    .await
}

pub async fn update_board_core(db: &Db, req: BoardUpdateRequest) -> AppResult<HomeBoardDto> {
    check_safe_rev(req.expected_rev)?;
    let new_name = req.name.as_deref().map(validate_board_name).transpose()?;
    if let Some(ref secs) = req.sections {
        validate_board_sections(secs, false)?;
    }
    let sections_json = req
        .sections
        .as_ref()
        .map(|s| serde_json::to_string(s).map_err(|e| AppError::internal(e.to_string())))
        .transpose()?;

    let bid = req.board_id.trim().to_string();
    let exp = req.expected_rev;
    let new_locked = req.locked;
    let now = now_unix_ms();

    db.write(move |tx| {
        let existing = tx
            .query_row(
                "SELECT id, environment_id, name, source_type, source_url, locked, schema_version,
                        sections_json, last_synced_at, last_sync_error, sort_order, rev, created_at, modified_at
                 FROM home_boards WHERE id = ?1",
                [&bid],
                map_board_row,
            )
            .map_err(|_| {
                AppError::non_retryable("board.notFound", format!("Board '{bid}' not found"))
            })?;

        if existing.rev != exp {
            return Err(AppError::storage_conflict(existing.rev));
        }

        let editing_content = new_name.is_some() || sections_json.is_some();
        if editing_content {
            let global_lock: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM app_settings WHERE key = 'interface.lockHomeBoard' AND value_json = 'true')",
                [],
                |row| row.get(0),
            ).map_err(map_sqlite_err)?;
            if global_lock {
                return Err(AppError::non_retryable("board.locked", "Home board editing is disabled in settings"));
            }
        }
        if existing.source_type == "subscribed" && sections_json.is_some() {
            return Err(AppError::non_retryable(
                "board.subscribedReadOnly",
                "Subscribed home boards are read-only; detach subscription before editing sections",
            ));
        }
        let target_locked = new_locked.unwrap_or(existing.locked);
        if existing.locked && target_locked && editing_content {
            return Err(AppError::non_retryable(
                "board.locked",
                "Home board is locked; unlock it before editing",
            ));
        }

        let final_name = new_name.unwrap_or(existing.name);
        let final_sections = sections_json.unwrap_or_else(|| {
            serde_json::to_string(&existing.sections).unwrap_or_else(|_| "[]".to_string())
        });

        let changed = tx
            .execute(
                "UPDATE home_boards
                 SET name = ?1, locked = ?2, sections_json = ?3, rev = rev + 1, modified_at = ?4
                 WHERE id = ?5 AND rev = ?6",
                rusqlite::params![
                    final_name,
                    i32::from(target_locked),
                    final_sections,
                    now,
                    bid,
                    exp,
                ],
            )
            .map_err(map_sqlite_err)?;
        if changed == 0 {
            return Err(AppError::storage_conflict(existing.rev));
        }

        tx.query_row(
            "SELECT id, environment_id, name, source_type, source_url, locked, schema_version,
                    sections_json, last_synced_at, last_sync_error, sort_order, rev, created_at, modified_at
             FROM home_boards WHERE id = ?1",
            [&bid],
            map_board_row,
        )
        .map_err(map_sqlite_err)
    })
    .await
}

pub async fn delete_board_core(db: &Db, board_id: &str) -> AppResult<(String, i64, Option<i64>)> {
    let bid = board_id.trim().to_string();
    let now = now_unix_ms();

    db.write(move |tx| {
        let existing = tx
            .query_row(
                "SELECT id, environment_id, name, source_type, source_url, locked, schema_version,
                        sections_json, last_synced_at, last_sync_error, sort_order, rev, created_at, modified_at
                 FROM home_boards WHERE id = ?1",
                [&bid],
                map_board_row,
            )
            .map_err(|_| {
                AppError::non_retryable("board.notFound", format!("Board '{bid}' not found"))
            })?;

        let count: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM home_boards WHERE environment_id = ?1",
                [&existing.environment_id],
                |r| r.get(0),
            )
            .map_err(map_sqlite_err)?;
        if count <= 1 {
            return Err(AppError::non_retryable(
                "board.cannotDeleteLast",
                "Cannot delete the last remaining home board in an environment",
            ));
        }

        tx.execute("DELETE FROM home_boards WHERE id = ?1", [&bid])
            .map_err(map_sqlite_err)?;

        let active_bid: Option<String> = tx
            .query_row(
                "SELECT active_board_id FROM environments WHERE id = ?1",
                [&existing.environment_id],
                |r| r.get(0),
            )
            .ok()
            .flatten();

        let environment_rev = if active_bid.as_deref() == Some(bid.as_str()) {
            let next_board: String = tx
                .query_row(
                    "SELECT id FROM home_boards WHERE environment_id = ?1 ORDER BY sort_order ASC, created_at ASC LIMIT 1",
                    [&existing.environment_id],
                    |r| r.get(0),
                )
                .map_err(map_sqlite_err)?;
            let rev = tx.query_row(
                "UPDATE environments SET active_board_id = ?1, rev = rev + 1, modified_at = ?2 WHERE id = ?3 RETURNING rev",
                rusqlite::params![next_board, now, &existing.environment_id],
                |row| row.get(0),
            )
            .map_err(map_sqlite_err)?;
            Some(rev)
        } else {
            None
        };

        Ok((existing.environment_id, existing.rev + 1, environment_rev))
    })
    .await
}

/// Export a board into `RexBoardExportV1` stripping local/private identifiers (§3.5).
pub async fn export_board_core(db: &Db, board_id: &str) -> AppResult<RexBoardExportV1> {
    let mut board = get_board_db(db, board_id.trim()).await?.ok_or_else(|| {
        AppError::non_retryable("board.notFound", format!("Board '{board_id}' not found"))
    })?;
    board.sections = db
        .read(move |conn| {
            redact_board_section_parameters(conn, &mut board.sections, true)
                .map_err(map_sqlite_err)?;
            Ok(board.sections)
        })
        .await?;
    for sec in &mut board.sections {
        strip_local_ids_for_export(sec);
    }
    Ok(RexBoardExportV1 {
        schema_version: BOARD_SCHEMA_VERSION,
        exported_at: now_unix_ms(),
        board: BoardExportBody {
            name: board.name,
            sections: board.sections,
        },
    })
}

pub async fn import_board_json_core(
    db: &Db,
    environment_id: String,
    raw_json: &str,
) -> AppResult<HomeBoardDto> {
    let parsed = parse_and_validate_board_export(raw_json)?;
    create_board_core(db, environment_id, parsed.board.name, parsed.board.sections).await
}

async fn fetch_remote_board_export(
    net: &RexNetService,
    raw_url: &str,
) -> AppResult<(String, RexBoardExportV1)> {
    let validated = validate_egress_url(raw_url, true)?;
    let norm_url = validated.to_string();
    let ControlledDownload { status, body, .. } = net
        .fetch_controlled_bytes(
            &norm_url,
            &BTreeMap::new(),
            BOARD_SUBSCRIBE_TIMEOUT,
            MAX_BOARD_IMPORT_BYTES,
            true,
            CancellationToken::new(),
        )
        .await?;
    if !(200..300).contains(&status) {
        return Err(AppError::new(
            "rexscript.http.status",
            format!("Board subscription fetch failed with HTTP {status}"),
            status >= 500 || status == 429,
            Some(serde_json::json!({ "statusCode": status })),
        ));
    }
    let text = String::from_utf8(body).map_err(|_| {
        AppError::non_retryable(
            "board.invalidSchema",
            "Board subscription payload is not UTF-8",
        )
    })?;
    let parsed = parse_and_validate_board_export(&text)?;
    Ok((norm_url, parsed))
}

pub async fn subscribe_board_url_core(
    db: &Db,
    net: &RexNetService,
    environment_id: String,
    url: &str,
    name_override: Option<String>,
) -> AppResult<HomeBoardDto> {
    let (norm_url, parsed) = fetch_remote_board_export(net, url).await?;
    let final_name = match name_override {
        Some(n) if !n.trim().is_empty() => validate_board_name(&n)?,
        _ => parsed.board.name,
    };
    let sections_json = serde_json::to_string(&parsed.board.sections)
        .map_err(|e| AppError::internal(e.to_string()))?;
    let board_id = format!("board-{}", Uuid::new_v4());
    let now = now_unix_ms();

    db.write(move |tx| {
        let env_exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM environments WHERE id = ?1)",
                [&environment_id],
                |r| r.get::<_, i64>(0),
            )
            .map_err(map_sqlite_err)?
            != 0;
        if !env_exists {
            return Err(AppError::non_retryable(
                "environment.notFound",
                format!("Environment '{environment_id}' not found"),
            ));
        }
        let max_sort: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(sort_order), -1) FROM home_boards WHERE environment_id = ?1",
                [&environment_id],
                |r| r.get(0),
            )
            .map_err(map_sqlite_err)?;
        tx.execute(
            "INSERT INTO home_boards (
                id, environment_id, name, source_type, source_url, locked, schema_version,
                sections_json, last_synced_at, last_sync_error, sort_order, rev, created_at, modified_at
             ) VALUES (?1, ?2, ?3, 'subscribed', ?4, 0, 1, ?5, ?6, NULL, ?7, 1, ?6, ?6)",
            rusqlite::params![
                board_id,
                environment_id,
                final_name,
                norm_url,
                sections_json,
                now,
                max_sort + 1,
            ],
        )
        .map_err(map_sqlite_err)?;

        tx.query_row(
            "SELECT id, environment_id, name, source_type, source_url, locked, schema_version,
                    sections_json, last_synced_at, last_sync_error, sort_order, rev, created_at, modified_at
             FROM home_boards WHERE id = ?1",
            [&board_id],
            map_board_row,
        )
        .map_err(map_sqlite_err)
    })
    .await
}

pub async fn sync_subscribed_board_core(
    db: &Db,
    net: &RexNetService,
    board_id: &str,
) -> AppResult<HomeBoardDto> {
    let bid = board_id.trim().to_string();
    let existing = get_board_db(db, &bid).await?.ok_or_else(|| {
        AppError::non_retryable("board.notFound", format!("Board '{bid}' not found"))
    })?;
    if existing.source_type != "subscribed" {
        return Err(AppError::invalid_arg(
            "Only subscribed home boards can be synced",
        ));
    }
    let Some(ref url) = existing.source_url else {
        return Err(AppError::invalid_arg("Subscribed board has no sourceUrl"));
    };

    match fetch_remote_board_export(net, url).await {
        Ok((_, parsed)) => {
            let sections_json = serde_json::to_string(&parsed.board.sections)
                .map_err(|e| AppError::internal(e.to_string()))?;
            let now = now_unix_ms();
            db.write(move |tx| {
                tx.execute(
                    "UPDATE home_boards
                     SET sections_json = ?1, last_synced_at = ?2, last_sync_error = NULL,
                         rev = rev + 1, modified_at = ?2
                     WHERE id = ?3",
                    rusqlite::params![sections_json, now, bid],
                )
                .map_err(map_sqlite_err)?;
                tx.query_row(
                    "SELECT id, environment_id, name, source_type, source_url, locked, schema_version,
                            sections_json, last_synced_at, last_sync_error, sort_order, rev, created_at, modified_at
                     FROM home_boards WHERE id = ?1",
                    [&bid],
                    map_board_row,
                )
                .map_err(map_sqlite_err)
            })
            .await
        }
        Err(err) => {
            let msg = err.message.clone();
            let now = now_unix_ms();
            let _ = db
                .write(move |tx| {
                    tx.execute(
                        "UPDATE home_boards SET last_sync_error = ?1, modified_at = ?2 WHERE id = ?3",
                        rusqlite::params![msg, now, bid],
                    )
                    .map_err(map_sqlite_err)?;
                    Ok(())
                })
                .await;
            Err(err)
        }
    }
}

pub(super) fn emit_board_changed(
    app: &AppHandle,
    action: &str,
    environment_id: String,
    board_id: String,
    rev: i64,
) {
    let payload = BoardChangedEvent {
        action: action.to_string(),
        environment_id,
        board_id,
        rev,
    };
    let _ = app.emit_to("main", "board://changed", payload.clone());
    let _ = app.emit_to("settings", "board://changed", payload);
}

#[tauri::command]
pub async fn board_list(
    window: WebviewWindow,
    db: State<'_, Db>,
    environment_id: String,
) -> AppResult<Vec<HomeBoardDto>> {
    require_window_label(&window, &["main", "settings"], "board_list")?;
    list_boards_db(&db, environment_id.trim()).await
}

#[tauri::command]
pub async fn board_create(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    environment_id: String,
    name: String,
    sections: Option<Vec<BoardSection>>,
) -> AppResult<HomeBoardDto> {
    require_window_label(&window, &["main"], "board_create")?;
    let dto = create_board_core(&db, environment_id, name, sections.unwrap_or_default()).await?;
    emit_board_changed(
        &app,
        "created",
        dto.environment_id.clone(),
        dto.id.clone(),
        dto.rev,
    );
    Ok(dto)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn board_update(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    board_id: String,
    name: Option<String>,
    locked: Option<bool>,
    sections: Option<Vec<BoardSection>>,
    expected_rev: i64,
) -> AppResult<HomeBoardDto> {
    require_window_label(&window, &["main"], "board_update")?;
    let request = BoardUpdateRequest {
        board_id,
        name,
        locked,
        sections,
        expected_rev,
    };
    let dto = update_board_core(&db, request).await?;
    emit_board_changed(
        &app,
        "updated",
        dto.environment_id.clone(),
        dto.id.clone(),
        dto.rev,
    );
    Ok(dto)
}

#[tauri::command]
pub async fn board_detach_subscription(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    board_id: String,
    expected_rev: i64,
) -> AppResult<HomeBoardDto> {
    require_window_label(&window, &["main"], "board_detach_subscription")?;
    check_safe_rev(expected_rev)?;
    let bid = board_id.trim().to_string();
    let now = now_unix_ms();

    let dto = db
        .write(move |tx| {
            let cur_rev: i64 = tx
                .query_row("SELECT rev FROM home_boards WHERE id = ?1", [&bid], |r| {
                    r.get(0)
                })
                .map_err(|_| {
                    AppError::non_retryable("board.notFound", format!("Board '{bid}' not found"))
                })?;
            if cur_rev != expected_rev {
                return Err(AppError::storage_conflict(cur_rev));
            }
            tx.execute(
                "UPDATE home_boards
                 SET source_type = 'custom', source_url = NULL, last_synced_at = NULL,
                     last_sync_error = NULL, rev = rev + 1, modified_at = ?1
                 WHERE id = ?2 AND rev = ?3",
                rusqlite::params![now, bid, expected_rev],
            )
            .map_err(map_sqlite_err)?;
            tx.query_row(
                "SELECT id, environment_id, name, source_type, source_url, locked, schema_version,
                        sections_json, last_synced_at, last_sync_error, sort_order, rev, created_at, modified_at
                 FROM home_boards WHERE id = ?1",
                [&bid],
                map_board_row,
            )
            .map_err(map_sqlite_err)
        })
        .await?;

    emit_board_changed(
        &app,
        "detached",
        dto.environment_id.clone(),
        dto.id.clone(),
        dto.rev,
    );
    Ok(dto)
}

#[tauri::command]
pub async fn board_delete(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    board_id: String,
) -> AppResult<()> {
    require_window_label(&window, &["main"], "board_delete")?;
    let (env_id, rev, env_rev) = delete_board_core(&db, &board_id).await?;
    if let Some(env_rev) = env_rev {
        super::environments::emit_environment_changed(
            &app,
            "updated",
            env_id.clone(),
            None,
            env_rev,
        );
    }
    emit_board_changed(&app, "deleted", env_id, board_id, rev);
    Ok(())
}

#[tauri::command]
pub async fn board_reorder(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    environment_id: String,
    ordered_ids: Vec<String>,
) -> AppResult<Vec<HomeBoardDto>> {
    require_window_label(&window, &["main"], "board_reorder")?;
    if ordered_ids.len() > 200 {
        return Err(AppError::invalid_arg("Too many board IDs"));
    }
    let env_id = environment_id.trim().to_string();
    let now = now_unix_ms();
    let env_for_tx = env_id.clone();
    db.write(move |tx| {
        for (idx, bid) in ordered_ids.iter().enumerate() {
            tx.execute(
                "UPDATE home_boards
                 SET sort_order = ?1, rev = rev + 1, modified_at = ?2
                 WHERE id = ?3 AND environment_id = ?4",
                rusqlite::params![idx as i64, now, bid, env_for_tx],
            )
            .map_err(map_sqlite_err)?;
        }
        Ok(())
    })
    .await?;

    let boards = list_boards_db(&db, &env_id).await?;
    let max_rev = boards.iter().map(|b| b.rev).max().unwrap_or(1);
    emit_board_changed(&app, "reordered", env_id, String::new(), max_rev);
    Ok(boards)
}

#[tauri::command]
pub async fn board_duplicate(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    board_id: String,
    target_environment_id: String,
) -> AppResult<HomeBoardDto> {
    require_window_label(&window, &["main"], "board_duplicate")?;
    let src = get_board_db(&db, board_id.trim()).await?.ok_or_else(|| {
        AppError::non_retryable("board.notFound", format!("Board '{board_id}' not found"))
    })?;
    let mut copy_name = format!("{} (副本)", src.name);
    if copy_name.chars().count() > 80 {
        copy_name = copy_name.chars().take(80).collect();
    }
    let dto = create_board_core(
        &db,
        target_environment_id.trim().to_string(),
        copy_name,
        src.sections,
    )
    .await?;
    emit_board_changed(
        &app,
        "duplicated",
        dto.environment_id.clone(),
        dto.id.clone(),
        dto.rev,
    );
    Ok(dto)
}

#[tauri::command]
pub async fn board_export(
    window: WebviewWindow,
    db: State<'_, Db>,
    board_id: String,
) -> AppResult<RexBoardExportV1> {
    require_window_label(&window, &["main"], "board_export")?;
    export_board_core(&db, &board_id).await
}

#[tauri::command]
pub async fn board_import_json(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    environment_id: String,
    raw_json: String,
) -> AppResult<HomeBoardDto> {
    require_window_label(&window, &["main"], "board_import_json")?;
    let dto = import_board_json_core(&db, environment_id, &raw_json).await?;
    emit_board_changed(
        &app,
        "imported",
        dto.environment_id.clone(),
        dto.id.clone(),
        dto.rev,
    );
    Ok(dto)
}

#[tauri::command]
pub async fn board_subscribe_url(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    hub: State<'_, ScriptEngineHub>,
    environment_id: String,
    url: String,
    name: Option<String>,
) -> AppResult<HomeBoardDto> {
    require_window_label(&window, &["main"], "board_subscribe_url")?;
    let dto = subscribe_board_url_core(&db, hub.net(), environment_id, &url, name).await?;
    emit_board_changed(
        &app,
        "subscribed",
        dto.environment_id.clone(),
        dto.id.clone(),
        dto.rev,
    );
    Ok(dto)
}

#[tauri::command]
pub async fn board_sync_subscribed(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    hub: State<'_, ScriptEngineHub>,
    board_id: String,
) -> AppResult<HomeBoardDto> {
    require_window_label(&window, &["main"], "board_sync_subscribed")?;
    let dto = sync_subscribed_board_core(&db, hub.net(), &board_id).await?;
    emit_board_changed(
        &app,
        "synced",
        dto.environment_id.clone(),
        dto.id.clone(),
        dto.rev,
    );
    Ok(dto)
}
