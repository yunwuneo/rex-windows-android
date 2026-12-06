//! RexScript v0.0.6 manifest types, version validation, encryption envelope detection,
//! and strongly-typed tolerant result decoders per `docs/specs/02-rexscript-runtime.md`
//! and `docs/reviews/phase3-arch-review.md` §B8.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as JsonValue};

use crate::error::{AppError, AppResult};

/// Engine compatibility version exposed by Rex for Windows (matches Rex 1.0.2 Build 19).
pub const ENGINE_VERSION: (u32, u32, u32) = (0, 0, 6);
pub const ENGINE_VERSION_STR: &str = "0.0.6";

/// Recognized encryption container magic prefixes checked before script evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncryptedEnvelopeKind {
    RexEnc,
    FwEnc,
}

/// Detect whether raw source bytes/text represent a `REXENC` or `FWENC` encrypted script.
pub fn detect_encrypted_envelope(source: &str) -> Option<EncryptedEnvelopeKind> {
    let trimmed = source.trim_start_matches('\u{feff}').trim_start();
    if trimmed.starts_with("REXENC") {
        return Some(EncryptedEnvelopeKind::RexEnc);
    }
    if trimmed.starts_with("FWENC") {
        return Some(EncryptedEnvelopeKind::FwEnc);
    }
    if trimmed.starts_with('{') {
        if let Ok(val) = serde_json::from_str::<JsonValue>(trimmed) {
            if let Some(obj) = val.as_object() {
                if let Some(magic) = obj
                    .get("magic")
                    .or_else(|| obj.get("format"))
                    .or_else(|| obj.get("type"))
                    .and_then(|v| v.as_str())
                {
                    if magic.eq_ignore_ascii_case("REXENC") {
                        return Some(EncryptedEnvelopeKind::RexEnc);
                    }
                    if magic.eq_ignore_ascii_case("FWENC") {
                        return Some(EncryptedEnvelopeKind::FwEnc);
                    }
                }
                // REXENC envelope fields: v, mkv, alg, iv, kb, body
                if obj.contains_key("v")
                    && obj.contains_key("mkv")
                    && obj.contains_key("alg")
                    && obj.contains_key("iv")
                    && obj.contains_key("kb")
                    && obj.contains_key("body")
                {
                    return Some(EncryptedEnvelopeKind::RexEnc);
                }
            }
        }
    }
    None
}

/// Parse a strict three-part numeric version `MAJOR.MINOR.PATCH` and verify it is `<= ENGINE_VERSION`.
/// Separates malformed version syntax from unsupported future versions per B7.
pub fn validate_required_version(raw: &str) -> AppResult<(u32, u32, u32)> {
    let trimmed = raw.trim();
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(AppError::new(
            "rexscript.install.invalidManifest",
            format!("Invalid requiredVersion format '{raw}'; expected MAJOR.MINOR.PATCH"),
            false,
            Some(serde_json::json!({ "field": "requiredVersion", "value": raw })),
        ));
    }
    let major = parts[0].parse::<u32>().map_err(|_| {
        AppError::non_retryable(
            "rexscript.install.invalidManifest",
            format!("requiredVersion major out of range: '{raw}'"),
        )
    })?;
    let minor = parts[1].parse::<u32>().map_err(|_| {
        AppError::non_retryable(
            "rexscript.install.invalidManifest",
            format!("requiredVersion minor out of range: '{raw}'"),
        )
    })?;
    let patch = parts[2].parse::<u32>().map_err(|_| {
        AppError::non_retryable(
            "rexscript.install.invalidManifest",
            format!("requiredVersion patch out of range: '{raw}'"),
        )
    })?;

    let parsed = (major, minor, patch);
    if parsed > ENGINE_VERSION {
        return Err(AppError::new(
            "rexscript.install.engineVersionUnsupported",
            format!(
                "Module requires RexScript {trimmed}, which exceeds supported engine version {ENGINE_VERSION_STR}"
            ),
            false,
            Some(serde_json::json!({
                "requiredVersion": trimmed,
                "engineVersion": ENGINE_VERSION_STR,
            })),
        ));
    }
    Ok(parsed)
}

/// Returns true if a parameter name should be treated as sensitive credential material (B6).
pub fn is_sensitive_param_name(name: &str) -> bool {
    let norm: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    matches!(
        norm.as_str(),
        "apikey"
            | "apitoken"
            | "token"
            | "accesstoken"
            | "refreshtoken"
            | "secret"
            | "secretkey"
            | "clientsecret"
            | "password"
            | "passwd"
            | "pwd"
            | "cookie"
            | "cookies"
            | "authorization"
            | "auth"
            | "authtoken"
            | "bearer"
            | "sessionkey"
            | "privatekey"
    ) || norm.ends_with("apikey")
        || norm.ends_with("secret")
        || norm.ends_with("password")
        || norm.ends_with("token")
}

// ============================================================================
// WidgetMetadata & Module Source Manifest
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamOption {
    pub title: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BelongTo {
    pub param_name: String,
    #[serde(default)]
    pub value: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamItem {
    pub name: String,
    pub title: String,
    #[serde(rename = "type")]
    pub param_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub placeholders: Vec<ParamOption>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enum_options: Vec<ParamOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub belong_to: Option<BelongTo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_page: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sensitive: Option<bool>,
}

impl ParamItem {
    pub fn is_sensitive(&self) -> bool {
        self.sensitive.unwrap_or(false) || is_sensitive_param_name(&self.name)
    }
}

pub const ALLOWED_PARAM_TYPES: &[&str] = &[
    "input",
    "count",
    "page",
    "offset",
    "constant",
    "enumeration",
    "language",
    "timezone",
    "folder",
    "userId",
    "configId",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleDecl {
    #[serde(default)]
    pub id: String,
    pub title: String,
    pub function_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub module_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<ParamItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetMetadata {
    pub id: String,
    pub title: String,
    pub version: String,
    pub required_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub global_params: Vec<ParamItem>,
    #[serde(default)]
    pub modules: Vec<ModuleDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<ModuleDecl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_cache_duration: Option<f64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub i18n: BTreeMap<String, BTreeMap<String, String>>,
    /// Whether global `loadDetail` function was discovered during probe.
    #[serde(default)]
    pub has_load_detail: bool,
    /// Whether global `resolveSubtitleArchive` function was discovered during probe.
    #[serde(default)]
    pub has_resolve_subtitle_archive: bool,
}

impl WidgetMetadata {
    /// Parse raw JSON value exported from JS global `WidgetMetadata`, normalizing icon aliases
    /// (`iconurl` / `iconUrl` / `iconURL`), validating required fields, param types, and uniqueness.
    pub fn parse_and_validate(raw: &JsonValue) -> AppResult<Self> {
        let obj = raw.as_object().ok_or_else(|| {
            AppError::non_retryable(
                "rexscript.install.invalidManifest",
                "WidgetMetadata must be a JSON object",
            )
        })?;

        let id = req_non_empty_str(obj, "id", "WidgetMetadata.id")?;
        let title = req_non_empty_str(obj, "title", "WidgetMetadata.title")?;
        let version = req_non_empty_str(obj, "version", "WidgetMetadata.version")?;
        let required_version =
            req_non_empty_str(obj, "requiredVersion", "WidgetMetadata.requiredVersion")?;
        validate_required_version(&required_version)?;

        let description = opt_str(obj, "description");
        let author = opt_str(obj, "author");
        let site = opt_str(obj, "site");
        let icon_url = pick_icon_url(obj);
        let detail_cache_duration = obj
            .get("detailCacheDuration")
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite());

        let global_params = match obj.get("globalParams") {
            None | Some(JsonValue::Null) => Vec::new(),
            Some(JsonValue::Array(arr)) => parse_param_items(arr, "WidgetMetadata.globalParams")?,
            Some(_) => {
                return Err(AppError::non_retryable(
                    "rexscript.install.invalidManifest",
                    "WidgetMetadata.globalParams must be an array",
                ))
            }
        };

        let mut modules = Vec::new();
        let mut seen_module_ids = HashSet::new();
        if let Some(val) = obj.get("modules") {
            let arr = val.as_array().ok_or_else(|| {
                AppError::non_retryable(
                    "rexscript.install.invalidManifest",
                    "WidgetMetadata.modules must be an array",
                )
            })?;
            for (idx, item) in arr.iter().enumerate() {
                let path = format!("WidgetMetadata.modules[{idx}]");
                let m = parse_module_decl(item, &path, false)?;
                if !seen_module_ids.insert(m.id.clone()) {
                    return Err(AppError::new(
                        "rexscript.install.invalidManifest",
                        format!("Duplicate module id '{}' in WidgetMetadata.modules", m.id),
                        false,
                        Some(serde_json::json!({ "field": path, "id": m.id })),
                    ));
                }
                modules.push(m);
            }
        }

        let search = match obj.get("search") {
            None | Some(JsonValue::Null) => None,
            Some(val) => Some(parse_module_decl(val, "WidgetMetadata.search", true)?),
        };

        let i18n = parse_i18n(obj.get("i18n"))?;

        Ok(Self {
            id,
            title,
            version,
            required_version,
            description,
            author,
            site,
            icon_url,
            global_params,
            modules,
            search,
            detail_cache_duration,
            i18n,
            has_load_detail: false,
            has_resolve_subtitle_archive: false,
        })
    }

    /// Collect all function names declared by `modules[]` and `search`.
    pub fn declared_function_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut seen = HashSet::new();
        for m in &self.modules {
            if seen.insert(m.function_name.clone()) {
                names.push(m.function_name.clone());
            }
        }
        if let Some(s) = &self.search {
            if seen.insert(s.function_name.clone()) {
                names.push(s.function_name.clone());
            }
        }
        names
    }

    /// Derive capability tags for UI & discovery routing.
    pub fn capabilities(&self) -> Vec<String> {
        let mut caps = Vec::new();
        let mut push_unique = |tag: &str| {
            if !caps.iter().any(|c| c == tag) {
                caps.push(tag.to_string());
            }
        };
        if self.search.is_some()
            || self
                .modules
                .iter()
                .any(|m| m.module_type.as_deref() == Some("search"))
        {
            push_unique("search");
        }
        if self.has_load_detail {
            push_unique("detail");
        }
        for m in &self.modules {
            match m.module_type.as_deref() {
                Some("stream") => push_unique("stream"),
                Some("subtitle") => push_unique("subtitle"),
                Some("danmu") => push_unique("danmu"),
                Some("mediaHook") => push_unique("mediaHook"),
                Some("search") => push_unique("search"),
                _ => {
                    if m.id == "loadResource" || m.function_name == "loadResource" {
                        push_unique("stream");
                    } else if m.id == "loadSubtitle" || m.function_name == "loadSubtitle" {
                        push_unique("subtitle");
                    } else if matches!(m.id.as_str(), "searchDanmu" | "getDetail" | "getComments") {
                        push_unique("danmu");
                    } else {
                        push_unique("list");
                    }
                }
            }
        }
        caps
    }
}

fn req_non_empty_str(obj: &Map<String, JsonValue>, key: &str, path: &str) -> AppResult<String> {
    let val = obj
        .get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::new(
                "rexscript.install.invalidManifest",
                format!("Missing or empty required string field '{path}'"),
                false,
                Some(serde_json::json!({ "field": path })),
            )
        })?;
    Ok(val.to_string())
}

fn opt_str(obj: &Map<String, JsonValue>, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(|v| v.as_str())
        .map(ToString::to_string)
}

fn pick_icon_url(obj: &Map<String, JsonValue>) -> Option<String> {
    for key in ["iconurl", "iconUrl", "iconURL"] {
        if let Some(s) = obj.get(key).and_then(|v| v.as_str()) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn parse_module_decl(val: &JsonValue, path: &str, is_search: bool) -> AppResult<ModuleDecl> {
    let obj = val.as_object().ok_or_else(|| {
        AppError::non_retryable(
            "rexscript.install.invalidManifest",
            format!("{path} must be an object"),
        )
    })?;
    let id = match opt_str(obj, "id").map(|s| s.trim().to_string()) {
        Some(s) if !s.is_empty() => s,
        _ if is_search => "search".to_string(),
        _ => {
            return Err(AppError::new(
                "rexscript.install.invalidManifest",
                format!("Missing required '{path}.id'"),
                false,
                Some(serde_json::json!({ "field": format!("{path}.id") })),
            ))
        }
    };
    let title = req_non_empty_str(obj, "title", &format!("{path}.title"))?;
    let function_name = req_non_empty_str(obj, "functionName", &format!("{path}.functionName"))?;
    let subtitle = opt_str(obj, "subtitle");
    let module_type = opt_str(obj, "type");
    let cache_duration = obj
        .get("cacheDuration")
        .and_then(|v| v.as_f64())
        .filter(|v| v.is_finite());
    let icon_url = pick_icon_url(obj);
    let params = match obj.get("params") {
        None | Some(JsonValue::Null) => Vec::new(),
        Some(JsonValue::Array(arr)) => parse_param_items(arr, &format!("{path}.params"))?,
        Some(_) => {
            return Err(AppError::non_retryable(
                "rexscript.install.invalidManifest",
                format!("{path}.params must be an array"),
            ))
        }
    };

    Ok(ModuleDecl {
        id,
        title,
        function_name,
        subtitle,
        module_type,
        params,
        cache_duration,
        icon_url,
    })
}

fn parse_param_items(arr: &[JsonValue], path: &str) -> AppResult<Vec<ParamItem>> {
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let p = format!("{path}[{idx}]");
        let obj = item.as_object().ok_or_else(|| {
            AppError::non_retryable(
                "rexscript.install.invalidManifest",
                format!("{p} must be an object"),
            )
        })?;
        let name = req_non_empty_str(obj, "name", &format!("{p}.name"))?;
        let title = opt_str(obj, "title").unwrap_or_else(|| name.clone());
        let param_type = req_non_empty_str(obj, "type", &format!("{p}.type"))?;
        if !ALLOWED_PARAM_TYPES.contains(&param_type.as_str()) {
            return Err(AppError::new(
                "rexscript.install.invalidManifest",
                format!("Unsupported param type '{param_type}' at {p}.type"),
                false,
                Some(serde_json::json!({ "field": format!("{p}.type"), "type": param_type })),
            ));
        }
        let value = obj.get("value").and_then(json_scalar_to_string);
        let description = opt_str(obj, "description");
        let placeholders =
            parse_param_options(obj.get("placeholders"), &format!("{p}.placeholders"))?;
        let enum_options =
            parse_param_options(obj.get("enumOptions"), &format!("{p}.enumOptions"))?;
        let belong_to = match obj.get("belongTo") {
            None | Some(JsonValue::Null) => None,
            Some(JsonValue::Object(bobj)) => {
                let param_name =
                    req_non_empty_str(bobj, "paramName", &format!("{p}.belongTo.paramName"))?;
                let values = match bobj.get("value") {
                    Some(JsonValue::Array(vals)) => {
                        vals.iter().filter_map(json_scalar_to_string).collect()
                    }
                    Some(v) => json_scalar_to_string(v).into_iter().collect(),
                    None => Vec::new(),
                };
                Some(BelongTo {
                    param_name,
                    value: values,
                })
            }
            Some(_) => {
                return Err(AppError::non_retryable(
                    "rexscript.install.invalidManifest",
                    format!("{p}.belongTo must be an object"),
                ))
            }
        };
        let start_page = obj.get("startPage").and_then(|v| v.as_i64());
        let sensitive = obj.get("sensitive").and_then(|v| v.as_bool());

        out.push(ParamItem {
            name,
            title,
            param_type,
            value,
            description,
            placeholders,
            enum_options,
            belong_to,
            start_page,
            sensitive,
        });
    }
    Ok(out)
}

fn parse_param_options(val: Option<&JsonValue>, path: &str) -> AppResult<Vec<ParamOption>> {
    let Some(val) = val else {
        return Ok(Vec::new());
    };
    if val.is_null() {
        return Ok(Vec::new());
    }
    let arr = val.as_array().ok_or_else(|| {
        AppError::non_retryable(
            "rexscript.install.invalidManifest",
            format!("{path} must be an array"),
        )
    })?;
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let obj = item.as_object().ok_or_else(|| {
            AppError::non_retryable(
                "rexscript.install.invalidManifest",
                format!("{path}[{idx}] must be an object"),
            )
        })?;
        let title = obj
            .get("title")
            .and_then(json_scalar_to_string)
            .unwrap_or_default();
        let value = obj
            .get("value")
            .and_then(json_scalar_to_string)
            .unwrap_or_default();
        out.push(ParamOption { title, value });
    }
    Ok(out)
}

fn parse_i18n(val: Option<&JsonValue>) -> AppResult<BTreeMap<String, BTreeMap<String, String>>> {
    let mut out = BTreeMap::new();
    let Some(JsonValue::Object(langs)) = val else {
        return Ok(out);
    };
    for (lang, table) in langs {
        if let Some(entries) = table.as_object() {
            let mut map = BTreeMap::new();
            for (k, v) in entries {
                if let Some(s) = v.as_str() {
                    map.insert(k.clone(), s.to_string());
                }
            }
            out.insert(lang.clone(), map);
        }
    }
    Ok(out)
}

/// Module source JSON manifest (`{ title?, description?, icon?, widgets: Entry[] }`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleSourceManifest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    pub widgets: Vec<ModuleSourceEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleSourceEntry {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub required_version: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    pub url: String,
    #[serde(default)]
    pub i18n: BTreeMap<String, BTreeMap<String, String>>,
}

// ============================================================================
// Strongly-typed Decoders for Entry Return Payloads (B8)
// ============================================================================

/// Wire result returned from JS serialization helper before entry-specific decoding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RawJsReturn {
    Null,
    String { value: String },
    Json { value: String },
}

impl RawJsReturn {
    /// Convert raw JS return to a `serde_json::Value`.
    /// For `String`, attempts JSON parsing when `parse_string_as_json` is true; otherwise returns JSON string.
    pub fn into_json(self, entry_name: &str) -> AppResult<JsonValue> {
        match self {
            Self::Null => Ok(JsonValue::Null),
            Self::String { value } => serde_json::from_str::<JsonValue>(&value).map_err(|e| {
                AppError::new(
                    "rexscript.decode.invalidResult",
                    format!("Entry '{entry_name}' returned non-JSON string: {e}"),
                    false,
                    Some(serde_json::json!({ "entry": entry_name })),
                )
            }),
            Self::Json { value } => serde_json::from_str::<JsonValue>(&value).map_err(|e| {
                AppError::new(
                    "rexscript.decode.invalidResult",
                    format!("Entry '{entry_name}' returned malformed JSON payload: {e}"),
                    false,
                    Some(serde_json::json!({ "entry": entry_name })),
                )
            }),
        }
    }
}

/// Dual ABI for `loadDetail` per `02-rexscript-runtime.md` §2 and B8.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "abi", rename_all = "camelCase")]
pub enum DetailArgs {
    Link { link: String },
    Parameters { params: BTreeMap<String, String> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSubtitle {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedId {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrailerItem {
    pub video_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    pub id: String,
    #[serde(rename = "type")]
    pub item_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_ratio: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poster_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_poster: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop_path: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub backdrop_paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genre_title: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub genre_items: Vec<NamedId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub peoples: Vec<PersonItem>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub custom_headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_text: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trailers: Vec<TrailerItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trailer_urls: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub external_subtitles: Vec<MediaSubtitle>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub child_items: Vec<MediaItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub episode_items: Vec<MediaItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related_items: Vec<MediaItem>,
    /// Preserves unknown extension fields (e.g. `bangumiUrl`, `bangumiRank`, `tmdbInfo`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, JsonValue>,
}

impl MediaItem {
    /// Returns true if this item (or any child / nested `extra`) contains custom headers or
    /// signed/credentialed URLs on ANY URL field (H2).
    pub fn contains_credentials_or_signed_urls(&self) -> bool {
        if !self.custom_headers.is_empty() {
            return true;
        }
        if self.external_subtitles.iter().any(|s| {
            !s.headers.is_empty() || crate::rexscript::net::has_signed_or_credential_url(&s.url)
        }) {
            return true;
        }
        for u in [
            self.cover_url.as_deref(),
            self.poster_path.as_deref(),
            self.detail_poster.as_deref(),
            self.backdrop_path.as_deref(),
            self.video_url.as_deref(),
            self.preview_url.as_deref(),
            self.link.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if crate::rexscript::net::has_signed_or_credential_url(u) {
                return true;
            }
        }
        if self
            .backdrop_paths
            .iter()
            .chain(self.trailer_urls.iter())
            .any(|u| crate::rexscript::net::has_signed_or_credential_url(u))
        {
            return true;
        }
        if self.peoples.iter().any(|p| {
            p.avatar
                .as_deref()
                .is_some_and(crate::rexscript::net::has_signed_or_credential_url)
        }) {
            return true;
        }
        if self.trailers.iter().any(|t| {
            crate::rexscript::net::has_signed_or_credential_url(&t.video_url)
                || t.cover_url
                    .as_deref()
                    .is_some_and(crate::rexscript::net::has_signed_or_credential_url)
        }) {
            return true;
        }
        if self.extra.iter().any(|(k, v)| {
            is_sensitive_media_extra_key(k) || json_contains_credentials_or_signed_url(v)
        }) {
            return true;
        }
        self.child_items
            .iter()
            .chain(self.episode_items.iter())
            .chain(self.related_items.iter())
            .any(|c| c.contains_credentials_or_signed_urls())
    }

    /// Return a sanitized copy safe for IPC display and disk caching (strips custom/subtitle headers,
    /// sensitive nested extra keys, and signed URL query params on all URL fields) (H2).
    pub fn sanitized_for_ipc(&self) -> Self {
        let mut copy = self.clone();
        copy.sanitize_in_place();
        copy
    }

    fn sanitize_in_place(&mut self) {
        self.custom_headers.clear();
        for sub in &mut self.external_subtitles {
            sub.headers.clear();
            if crate::rexscript::net::has_signed_or_credential_url(&sub.url) {
                sub.url = crate::rexscript::net::sanitize_url_for_log(&sub.url);
            }
        }
        for u in [
            self.cover_url.as_mut(),
            self.poster_path.as_mut(),
            self.detail_poster.as_mut(),
            self.backdrop_path.as_mut(),
            self.video_url.as_mut(),
            self.preview_url.as_mut(),
            self.link.as_mut(),
        ]
        .into_iter()
        .flatten()
        {
            if crate::rexscript::net::has_signed_or_credential_url(u) {
                *u = crate::rexscript::net::sanitize_url_for_log(u);
            }
        }
        for u in self
            .backdrop_paths
            .iter_mut()
            .chain(self.trailer_urls.iter_mut())
        {
            if crate::rexscript::net::has_signed_or_credential_url(u) {
                *u = crate::rexscript::net::sanitize_url_for_log(u);
            }
        }
        for person in &mut self.peoples {
            if let Some(ref mut av) = person.avatar {
                if crate::rexscript::net::has_signed_or_credential_url(av) {
                    *av = crate::rexscript::net::sanitize_url_for_log(av);
                }
            }
        }
        for trailer in &mut self.trailers {
            if crate::rexscript::net::has_signed_or_credential_url(&trailer.video_url) {
                trailer.video_url = crate::rexscript::net::sanitize_url_for_log(&trailer.video_url);
            }
            if let Some(ref mut c) = trailer.cover_url {
                if crate::rexscript::net::has_signed_or_credential_url(c) {
                    *c = crate::rexscript::net::sanitize_url_for_log(c);
                }
            }
        }
        self.extra.retain(|k, _| !is_sensitive_media_extra_key(k));
        for v in self.extra.values_mut() {
            sanitize_media_extra_json_in_place(v);
        }
        for child in &mut self.child_items {
            child.sanitize_in_place();
        }
        for ep in &mut self.episode_items {
            ep.sanitize_in_place();
        }
        for rel in &mut self.related_items {
            rel.sanitize_in_place();
        }
    }
}

fn is_sensitive_media_extra_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower == "headers"
        || lower == "customheaders"
        || lower == "custom_headers"
        || lower == "authorization"
        || lower == "proxy-authorization"
        || lower == "cookie"
        || lower == "set-cookie"
        || lower == "x-auth-token"
        || lower == "x-api-key"
        || is_sensitive_param_name(&lower)
}

fn json_contains_credentials_or_signed_url(val: &JsonValue) -> bool {
    match val {
        JsonValue::String(s) => crate::rexscript::net::has_signed_or_credential_url(s),
        JsonValue::Array(arr) => arr.iter().any(json_contains_credentials_or_signed_url),
        JsonValue::Object(map) => map.iter().any(|(k, v)| {
            is_sensitive_media_extra_key(k) || json_contains_credentials_or_signed_url(v)
        }),
        _ => false,
    }
}

fn sanitize_media_extra_json_in_place(val: &mut JsonValue) {
    match val {
        JsonValue::String(s) => {
            if crate::rexscript::net::has_signed_or_credential_url(s) {
                *s = crate::rexscript::net::sanitize_url_for_log(s);
            }
        }
        JsonValue::Array(arr) => {
            for item in arr {
                sanitize_media_extra_json_in_place(item);
            }
        }
        JsonValue::Object(map) => {
            map.retain(|k, _| !is_sensitive_media_extra_key(k));
            for v in map.values_mut() {
                sanitize_media_extra_json_in_place(v);
            }
        }
        _ => {}
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedStreamSource {
    pub name: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtitles: Vec<MediaSubtitle>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedSubtitleCandidate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub archive_paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveFileEntry {
    pub path: String,
    pub name: String,
    pub file_extension: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveSelection {
    pub file_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DanmuEpisode {
    pub episode_id: String,
    pub episode_title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episode_number: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DanmuAnime {
    pub anime_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bangumi_id: Option<String>,
    pub anime_title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anime_type: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub episodes: Vec<DanmuEpisode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DanmuSearchResult {
    pub animes: Vec<DanmuAnime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DanmuComment {
    pub p: String,
    pub m: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DanmuCommentsResult {
    pub comments: Vec<DanmuComment>,
}

// ============================================================================
// Decoding Functions
// ============================================================================

fn decode_err(path: &str, msg: impl Into<String>) -> AppError {
    AppError::new(
        "rexscript.decode.invalidResult",
        format!("Invalid RexScript result at '{path}': {}", msg.into()),
        false,
        Some(serde_json::json!({ "path": path })),
    )
}

fn json_scalar_to_string(v: &JsonValue) -> Option<String> {
    match v {
        JsonValue::String(s) => Some(s.clone()),
        JsonValue::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(i.to_string())
            } else if let Some(u) = n.as_u64() {
                Some(u.to_string())
            } else {
                n.as_f64().filter(|f| f.is_finite()).map(|f| {
                    if f.fract() == 0.0 && f >= (i64::MIN as f64) && f <= (i64::MAX as f64) {
                        (f as i64).to_string()
                    } else {
                        f.to_string()
                    }
                })
            }
        }
        JsonValue::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn decode_id(v: Option<&JsonValue>, path: &str) -> AppResult<String> {
    match v {
        Some(JsonValue::String(s)) if !s.is_empty() => Ok(s.clone()),
        Some(JsonValue::Number(n)) => {
            if let Some(i) = n.as_i64() {
                Ok(i.to_string())
            } else if let Some(u) = n.as_u64() {
                Ok(u.to_string())
            } else if let Some(f) = n.as_f64() {
                if f.is_finite()
                    && f.fract() == 0.0
                    && f >= (i64::MIN as f64)
                    && f <= (i64::MAX as f64)
                {
                    Ok((f as i64).to_string())
                } else {
                    Err(decode_err(path, "ID must be a string or integer"))
                }
            } else {
                Err(decode_err(path, "ID must be a string or integer"))
            }
        }
        _ => Err(decode_err(path, "missing required string or integer ID")),
    }
}

fn decode_opt_id(v: Option<&JsonValue>) -> Option<String> {
    match v {
        Some(JsonValue::String(s)) if !s.is_empty() => Some(s.clone()),
        Some(JsonValue::Number(n)) => n
            .as_i64()
            .map(|i| i.to_string())
            .or_else(|| n.as_u64().map(|u| u.to_string())),
        _ => None,
    }
}

fn pick_str(obj: &Map<String, JsonValue>, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(|v| v.as_str()) {
            return Some(s.to_string());
        }
    }
    None
}

fn pick_f64(obj: &Map<String, JsonValue>, keys: &[&str]) -> Option<f64> {
    for k in keys {
        if let Some(v) = obj.get(*k) {
            if let Some(f) = v.as_f64().filter(|f| f.is_finite()) {
                return Some(f);
            }
            if let Some(s) = v.as_str() {
                if let Ok(f) = s.trim().parse::<f64>() {
                    if f.is_finite() {
                        return Some(f);
                    }
                }
            }
        }
    }
    None
}

fn pick_i64(obj: &Map<String, JsonValue>, keys: &[&str]) -> Option<i64> {
    for k in keys {
        if let Some(v) = obj.get(*k) {
            if let Some(i) = v.as_i64() {
                return Some(i);
            }
            if let Some(s) = v.as_str() {
                if let Ok(i) = s.trim().parse::<i64>() {
                    return Some(i);
                }
            }
        }
    }
    None
}

fn decode_headers_map(val: Option<&JsonValue>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(JsonValue::Object(map)) = val else {
        return out;
    };
    for (k, v) in map {
        if let Some(s) = json_scalar_to_string(v) {
            out.insert(k.clone(), s);
        }
    }
    out
}

/// Merge multiple header maps in priority order (first slice item wins) using ASCII case-insensitive keys.
pub fn merge_headers_ci(maps: &[BTreeMap<String, String>]) -> BTreeMap<String, String> {
    let mut seen_lower: HashSet<String> = HashSet::new();
    let mut out = BTreeMap::new();
    for map in maps {
        for (k, v) in map {
            let lower = k.to_ascii_lowercase();
            if seen_lower.insert(lower) {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    out
}

fn decode_media_subtitles(obj: &Map<String, JsonValue>) -> Vec<MediaSubtitle> {
    let mut out = Vec::new();
    for key in ["externalSubtitles", "subtitleTracks", "subtitles"] {
        if let Some(JsonValue::Array(arr)) = obj.get(key) {
            for item in arr {
                if let Some(sobj) = item.as_object() {
                    if let Some(url) = pick_str(sobj, &["url"]) {
                        if !url.trim().is_empty() {
                            out.push(MediaSubtitle {
                                url,
                                name: pick_str(sobj, &["name", "title"]),
                                language: pick_str(sobj, &["language", "lang"]),
                                headers: merge_headers_ci(&[
                                    decode_headers_map(sobj.get("headers")),
                                    decode_headers_map(sobj.get("customHeaders")),
                                ]),
                                is_default: sobj
                                    .get("isDefault")
                                    .and_then(|v| v.as_bool())
                                    .unwrap_or(false),
                            });
                        }
                    }
                }
            }
            if !out.is_empty() {
                break;
            }
        }
    }
    out
}

pub fn decode_media_list(raw: RawJsReturn, entry_name: &str) -> AppResult<Vec<MediaItem>> {
    let val = raw.into_json(entry_name)?;
    let arr = val
        .as_array()
        .ok_or_else(|| decode_err("$", "expected MediaItem[] array"))?;
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        out.push(decode_media_item_value(item, &format!("$[{idx}]"), 0)?);
    }
    Ok(out)
}

pub fn decode_media_detail(raw: RawJsReturn, entry_name: &str) -> AppResult<MediaItem> {
    let val = raw.into_json(entry_name)?;
    decode_media_item_value(&val, "$", 0)
}

const MAX_MEDIA_RECURSION_DEPTH: usize = 4;

pub fn decode_media_item_value(val: &JsonValue, path: &str, depth: usize) -> AppResult<MediaItem> {
    let obj = val
        .as_object()
        .ok_or_else(|| decode_err(path, "expected MediaItem object"))?;

    let id = decode_id(obj.get("id"), &format!("{path}.id"))?;
    let item_type = obj
        .get("type")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| decode_err(&format!("{path}.type"), "missing required string type"))?
        .to_string();

    let title = pick_str(obj, &["title", "name"]);
    let description = pick_str(obj, &["description", "overview"]);
    let cover_url = pick_str(obj, &["coverUrl"]);
    let cover_ratio = pick_f64(obj, &["coverRatio"]);
    let poster_path = pick_str(
        obj,
        &[
            "posterPath",
            "posterUrl",
            "posterURL",
            "posterurl",
            "poster_url",
        ],
    );
    let detail_poster = pick_str(
        obj,
        &[
            "detailPoster",
            "detailPosterPath",
            "detailPosterUrl",
            "detailPosterURL",
            "detail_poster",
            "detail_poster_path",
        ],
    );
    let backdrop_path = pick_str(obj, &["backdropPath"]);
    let mut backdrop_paths = Vec::new();
    for key in ["backdropPaths", "backdropImageUrls"] {
        if let Some(JsonValue::Array(arr)) = obj.get(key) {
            backdrop_paths = arr
                .iter()
                .filter_map(|v| v.as_str().map(ToString::to_string))
                .collect();
            break;
        }
    }
    let release_date = pick_str(obj, &["releaseDate", "release_date"]);
    let media_type = pick_str(obj, &["mediaType", "media_type"]);
    let rating = pick_f64(obj, &["rating"]);
    let genre_title = pick_str(obj, &["genreTitle"]);

    let mut genre_items = Vec::new();
    for key in ["genreItems", "genres", "categories"] {
        if let Some(JsonValue::Array(arr)) = obj.get(key) {
            for item in arr {
                if let Some(gobj) = item.as_object() {
                    if let (Some(gid), Some(gtitle)) = (
                        decode_opt_id(gobj.get("id")),
                        pick_str(gobj, &["title", "name"]),
                    ) {
                        genre_items.push(NamedId {
                            id: gid,
                            title: gtitle,
                        });
                    }
                } else if let Some(s) = item.as_str() {
                    genre_items.push(NamedId {
                        id: s.to_string(),
                        title: s.to_string(),
                    });
                }
            }
            if !genre_items.is_empty() {
                break;
            }
        }
    }

    let mut peoples = Vec::new();
    for key in ["peoples", "people", "actors", "cast"] {
        if let Some(JsonValue::Array(arr)) = obj.get(key) {
            for item in arr {
                if let Some(pobj) = item.as_object() {
                    if let Some(ptitle) = pick_str(pobj, &["title", "name"]) {
                        peoples.push(PersonItem {
                            id: decode_opt_id(pobj.get("id")),
                            title: ptitle,
                            avatar: pick_str(
                                pobj,
                                &["avatar", "avatarUrl", "avatarURL", "profilePath", "image"],
                            ),
                            role: pick_str(pobj, &["role", "character", "job"]),
                        });
                    }
                }
            }
            if !peoples.is_empty() {
                break;
            }
        }
    }

    let custom_headers = merge_headers_ci(&[
        decode_headers_map(obj.get("customHeaders")),
        decode_headers_map(obj.get("headers")),
    ]);
    let language = pick_str(obj, &["language"]);
    let duration = pick_f64(obj, &["duration"]);
    let duration_text = pick_str(obj, &["durationText"]);

    let mut trailers = Vec::new();
    for key in ["trailers", "trailerItems", "remoteTrailers"] {
        if let Some(JsonValue::Array(arr)) = obj.get(key) {
            for item in arr {
                if let Some(tobj) = item.as_object() {
                    if let Some(vurl) = pick_str(tobj, &["videoUrl", "url"]) {
                        trailers.push(TrailerItem {
                            video_url: vurl,
                            cover_url: pick_str(tobj, &["coverUrl", "thumbUrl"]),
                        });
                    }
                }
            }
            if !trailers.is_empty() {
                break;
            }
        }
    }
    let mut trailer_urls: Vec<String> = obj
        .get("trailerUrls")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_default();
    if let Some(single_trailer) = pick_str(obj, &["trailerUrl"]) {
        if !trailer_urls.contains(&single_trailer) {
            trailer_urls.push(single_trailer);
        }
    }

    let preview_url = pick_str(obj, &["previewUrl"]);
    let video_url = pick_str(obj, &["videoUrl"]);
    let link = pick_str(obj, &["link"]);
    let season = pick_i64(obj, &["season", "seasonIndex", "seasonNumber"]);
    let episode = pick_i64(obj, &["episode", "episodeIndex", "episodeNumber"]);
    let player_type = pick_str(obj, &["playerType"]);
    let external_subtitles = decode_media_subtitles(obj);

    let decode_nested = |field: &str| -> AppResult<Vec<MediaItem>> {
        if depth >= MAX_MEDIA_RECURSION_DEPTH {
            return Ok(Vec::new());
        }
        let Some(JsonValue::Array(arr)) = obj.get(field) else {
            return Ok(Vec::new());
        };
        let mut res = Vec::with_capacity(arr.len());
        for (idx, child) in arr.iter().enumerate() {
            res.push(decode_media_item_value(
                child,
                &format!("{path}.{field}[{idx}]"),
                depth + 1,
            )?);
        }
        Ok(res)
    };

    let child_items = decode_nested("childItems")?;
    let episode_items = decode_nested("episodeItems")?;
    let related_items = decode_nested("relatedItems")?;

    const KNOWN_KEYS: &[&str] = &[
        "id",
        "type",
        "title",
        "name",
        "description",
        "overview",
        "coverUrl",
        "coverRatio",
        "posterPath",
        "posterUrl",
        "posterURL",
        "posterurl",
        "poster_url",
        "detailPoster",
        "detailPosterPath",
        "detailPosterUrl",
        "detailPosterURL",
        "detail_poster",
        "detail_poster_path",
        "backdropPath",
        "backdropPaths",
        "backdropImageUrls",
        "releaseDate",
        "release_date",
        "mediaType",
        "media_type",
        "rating",
        "genreTitle",
        "genreItems",
        "genres",
        "categories",
        "peoples",
        "people",
        "actors",
        "cast",
        "customHeaders",
        "headers",
        "language",
        "duration",
        "durationText",
        "trailers",
        "trailerItems",
        "remoteTrailers",
        "trailerUrls",
        "trailerUrl",
        "previewUrl",
        "videoUrl",
        "link",
        "season",
        "seasonIndex",
        "seasonNumber",
        "episode",
        "episodeIndex",
        "episodeNumber",
        "playerType",
        "externalSubtitles",
        "subtitleTracks",
        "subtitles",
        "childItems",
        "episodeItems",
        "relatedItems",
    ];
    let mut extra = BTreeMap::new();
    for (k, v) in obj {
        if !KNOWN_KEYS.contains(&k.as_str()) {
            extra.insert(k.clone(), v.clone());
        }
    }

    Ok(MediaItem {
        id,
        item_type,
        title,
        description,
        cover_url,
        cover_ratio,
        poster_path,
        detail_poster,
        backdrop_path,
        backdrop_paths,
        release_date,
        media_type,
        rating,
        genre_title,
        genre_items,
        peoples,
        custom_headers,
        language,
        duration,
        duration_text,
        trailers,
        trailer_urls,
        preview_url,
        video_url,
        link,
        season,
        episode,
        player_type,
        external_subtitles,
        child_items,
        episode_items,
        related_items,
        extra,
    })
}

/// Decode `loadResource` / `type:"stream"` single object or array into normalized stream sources.
pub fn decode_stream_result(
    raw: RawJsReturn,
    entry_name: &str,
) -> AppResult<Vec<NormalizedStreamSource>> {
    let val = raw.into_json(entry_name)?;
    let entries: Vec<&JsonValue> = match &val {
        JsonValue::Array(arr) => arr.iter().collect(),
        JsonValue::Object(_) => vec![&val],
        JsonValue::Null => return Ok(Vec::new()),
        _ => {
            return Err(decode_err(
                "$",
                "expected StreamSource/MediaItem object or array",
            ))
        }
    };

    let mut out = Vec::with_capacity(entries.len());
    for (idx, item) in entries.iter().enumerate() {
        let path = format!("$[{idx}]");
        let obj = item
            .as_object()
            .ok_or_else(|| decode_err(&path, "stream entry must be an object"))?;

        // Branch 1: StreamSource (`name` + `url`)
        if let Some(url) = pick_str(obj, &["url"]).filter(|s| !s.trim().is_empty()) {
            let name = pick_str(obj, &["name", "title"])
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| decode_err(&format!("{path}.name"), "StreamSource requires name"))?;
            let description = pick_str(obj, &["sourceDescription", "description"]);
            let headers = merge_headers_ci(&[
                decode_headers_map(obj.get("headers")),
                decode_headers_map(obj.get("customHeaders")),
            ]);
            let player_type = pick_str(obj, &["playerType"]);
            let subtitles = decode_media_subtitles(obj);
            out.push(NormalizedStreamSource {
                name,
                url,
                description,
                headers,
                player_type,
                subtitles,
            });
            continue;
        }

        // Branch 2: MediaItem with `videoUrl`
        if let Some(video_url) = pick_str(obj, &["videoUrl"]).filter(|s| !s.trim().is_empty()) {
            let name = pick_str(obj, &["title", "name"])
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Source {}", idx + 1));
            let description = pick_str(obj, &["description", "sourceDescription"]);
            let headers = merge_headers_ci(&[
                decode_headers_map(obj.get("customHeaders")),
                decode_headers_map(obj.get("headers")),
            ]);
            let player_type = pick_str(obj, &["playerType"]);
            let subtitles = decode_media_subtitles(obj);
            out.push(NormalizedStreamSource {
                name,
                url: video_url,
                description,
                headers,
                player_type,
                subtitles,
            });
            continue;
        }

        return Err(decode_err(
            &path,
            "stream entry must contain either `url` (StreamSource) or `videoUrl` (MediaItem)",
        ));
    }
    Ok(out)
}

/// Decode `loadSubtitle` array (`SubtitleCandidate[]`) with B8 header precedence:
/// `behaviorHints.proxyHeaders.request` > `headers` > `customHeaders`.
pub fn decode_subtitle_result(
    raw: RawJsReturn,
    entry_name: &str,
) -> AppResult<Vec<NormalizedSubtitleCandidate>> {
    let val = raw.into_json(entry_name)?;
    let arr = val
        .as_array()
        .ok_or_else(|| decode_err("$", "expected SubtitleCandidate[] array"))?;

    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let path = format!("$[{idx}]");
        let obj = item
            .as_object()
            .ok_or_else(|| decode_err(&path, "subtitle candidate must be an object"))?;
        let url = pick_str(obj, &["url"])
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| decode_err(&format!("{path}.url"), "subtitle candidate requires url"))?;

        let proxy_req_headers = obj
            .get("behaviorHints")
            .and_then(|v| v.as_object())
            .and_then(|bh| bh.get("proxyHeaders"))
            .and_then(|v| v.as_object())
            .and_then(|ph| ph.get("request"))
            .map(|v| decode_headers_map(Some(v)))
            .unwrap_or_default();
        let headers = merge_headers_ci(&[
            proxy_req_headers,
            decode_headers_map(obj.get("headers")),
            decode_headers_map(obj.get("customHeaders")),
        ]);

        let mut archive_paths = Vec::new();
        if let Some(JsonValue::Array(ap)) = obj.get("archivePaths") {
            for p in ap {
                if let Some(s) = p.as_str() {
                    archive_paths.push(s.to_string());
                }
            }
        }
        for key in [
            "path",
            "relativePath",
            "filePath",
            "archivePath",
            "archiveFilePath",
        ] {
            if let Some(s) = obj.get(key).and_then(|v| v.as_str()) {
                if !s.trim().is_empty() && !archive_paths.iter().any(|p| p == s) {
                    archive_paths.push(s.to_string());
                }
            }
        }
        if let Some(JsonValue::Array(files)) = obj.get("files") {
            for f in files {
                if let Some(s) = f.as_str() {
                    if !archive_paths.iter().any(|p| p == s) {
                        archive_paths.push(s.to_string());
                    }
                } else if let Some(fobj) = f.as_object() {
                    for k in [
                        "path",
                        "relativePath",
                        "filePath",
                        "archivePath",
                        "archiveFilePath",
                        "name",
                    ] {
                        if let Some(s) = fobj.get(k).and_then(|v| v.as_str()) {
                            if !s.trim().is_empty() && !archive_paths.iter().any(|p| p == s) {
                                archive_paths.push(s.to_string());
                            }
                        }
                    }
                }
            }
        }

        out.push(NormalizedSubtitleCandidate {
            id: decode_opt_id(obj.get("id")),
            url,
            language: pick_str(obj, &["lang", "language"]),
            title: pick_str(obj, &["title", "name"]),
            headers,
            archive_paths,
        });
    }
    Ok(out)
}

/// Decode `resolveSubtitleArchive` result `{ fileName: string }`.
pub fn decode_archive_selection(raw: RawJsReturn, entry_name: &str) -> AppResult<ArchiveSelection> {
    let val = raw.into_json(entry_name)?;
    let obj = val
        .as_object()
        .ok_or_else(|| decode_err("$", "expected ArchiveSelection object"))?;
    let file_name = pick_str(obj, &["fileName"])
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| decode_err("$.fileName", "missing required non-empty fileName"))?;
    Ok(ArchiveSelection { file_name })
}

/// Decode `searchDanmu` result `{ animes: [...] }`, preserving exact string composite IDs.
pub fn decode_danmu_search(raw: RawJsReturn, entry_name: &str) -> AppResult<DanmuSearchResult> {
    let val = raw.into_json(entry_name)?;
    let obj = val
        .as_object()
        .ok_or_else(|| decode_err("$", "expected DanmuSearch object"))?;
    let arr = obj
        .get("animes")
        .and_then(|v| v.as_array())
        .ok_or_else(|| decode_err("$.animes", "expected animes array"))?;

    let mut animes = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let path = format!("$.animes[{idx}]");
        let aobj = item
            .as_object()
            .ok_or_else(|| decode_err(&path, "anime entry must be an object"))?;
        let anime_id = decode_id(aobj.get("animeId"), &format!("{path}.animeId"))?;
        let anime_title = pick_str(aobj, &["animeTitle"])
            .ok_or_else(|| decode_err(&format!("{path}.animeTitle"), "missing animeTitle"))?;
        let bangumi_id = decode_opt_id(aobj.get("bangumiId"));
        let anime_type = pick_str(aobj, &["type"]);
        let episodes = match aobj.get("episodes") {
            Some(JsonValue::Array(earr)) => {
                decode_danmu_episode_array(earr, &format!("{path}.episodes"))?
            }
            _ => Vec::new(),
        };
        animes.push(DanmuAnime {
            anime_id,
            bangumi_id,
            anime_title,
            anime_type,
            episodes,
        });
    }
    Ok(DanmuSearchResult { animes })
}

/// Decode `getDetail` (danmu stage 2) episode array.
pub fn decode_danmu_detail(raw: RawJsReturn, entry_name: &str) -> AppResult<Vec<DanmuEpisode>> {
    let val = raw.into_json(entry_name)?;
    let arr = val
        .as_array()
        .ok_or_else(|| decode_err("$", "expected DanmuEpisode[] array"))?;
    decode_danmu_episode_array(arr, "$")
}

fn decode_danmu_episode_array(arr: &[JsonValue], path: &str) -> AppResult<Vec<DanmuEpisode>> {
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let p = format!("{path}[{idx}]");
        let obj = item
            .as_object()
            .ok_or_else(|| decode_err(&p, "danmu episode must be an object"))?;
        let episode_id = decode_id(obj.get("episodeId"), &format!("{p}.episodeId"))?;
        let episode_title = pick_str(obj, &["episodeTitle"])
            .ok_or_else(|| decode_err(&format!("{p}.episodeTitle"), "missing episodeTitle"))?;
        let episode_number = decode_opt_id(obj.get("episodeNumber"));
        let mut extra = BTreeMap::new();
        for (k, v) in obj {
            if !matches!(k.as_str(), "episodeId" | "episodeTitle" | "episodeNumber") {
                extra.insert(k.clone(), v.clone());
            }
        }
        out.push(DanmuEpisode {
            episode_id,
            episode_title,
            episode_number,
            extra,
        });
    }
    Ok(out)
}

/// Decode `getComments` (danmu stage 3): `{ comments: [{ p, m }] }` or `null`.
pub fn decode_danmu_comments(
    raw: RawJsReturn,
    entry_name: &str,
) -> AppResult<Option<DanmuCommentsResult>> {
    let val = raw.into_json(entry_name)?;
    if val.is_null() {
        return Ok(None);
    }
    let obj = val
        .as_object()
        .ok_or_else(|| decode_err("$", "expected DanmuComments object or null"))?;
    let arr = obj
        .get("comments")
        .and_then(|v| v.as_array())
        .ok_or_else(|| decode_err("$.comments", "expected comments array"))?;
    let mut comments = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let path = format!("$.comments[{idx}]");
        let cobj = item
            .as_object()
            .ok_or_else(|| decode_err(&path, "comment must be an object"))?;
        let p = cobj
            .get("p")
            .and_then(|v| v.as_str())
            .ok_or_else(|| decode_err(&format!("{path}.p"), "missing string p"))?
            .to_string();
        let m = cobj
            .get("m")
            .and_then(|v| v.as_str())
            .ok_or_else(|| decode_err(&format!("{path}.m"), "missing string m"))?
            .to_string();
        comments.push(DanmuComment { p, m });
    }
    Ok(Some(DanmuCommentsResult { comments }))
}

/// Resolve an i18n key from `WidgetMetadata.i18n` with Windows fallback order (B2):
/// exact language tag -> base language tag (e.g. `zh-Hans` -> `zh`) -> original value.
pub fn resolve_i18n_lookup(
    i18n: &BTreeMap<String, BTreeMap<String, String>>,
    locale: &str,
    value: &str,
) -> String {
    let trimmed = locale.trim();
    if !trimmed.is_empty() {
        // 1. Exact case-sensitive or case-insensitive tag match
        if let Some(table) = i18n.get(trimmed) {
            if let Some(found) = table.get(value) {
                return found.clone();
            }
        }
        let lower = trimmed.to_ascii_lowercase();
        for (k, table) in i18n {
            if k.to_ascii_lowercase() == lower {
                if let Some(found) = table.get(value) {
                    return found.clone();
                }
            }
        }
        // 2. Base language fallback (e.g. `en-US` -> `en`, `zh-CN` -> `zh`)
        if let Some(base) = trimmed.split(['-', '_']).next() {
            if base != trimmed && !base.is_empty() {
                let base_lower = base.to_ascii_lowercase();
                if let Some(table) = i18n.get(base) {
                    if let Some(found) = table.get(value) {
                        return found.clone();
                    }
                }
                for (k, table) in i18n {
                    if k.to_ascii_lowercase() == base_lower {
                        if let Some(found) = table.get(value) {
                            return found.clone();
                        }
                    }
                }
            }
        }
    }
    value.to_string()
}

/// Helper to assemble an isolated invocation parameter object (`HashMap<String, String>`)
/// following B6 precedence:
/// 1. Declared defaults (`ParamItem.value`)
/// 2. Stored global params (including decrypted secrets)
/// 3. Caller / entry overrides
/// 4. Host-controlled pagination, playback context, language, timezone, `userId`, `configId`
/// 5. `constant` params ALWAYS take their declared value.
pub fn assemble_params(
    global_decls: &[ParamItem],
    entry_decls: &[ParamItem],
    stored_globals: &HashMap<String, String>,
    entry_overrides: &HashMap<String, String>,
    host_env: &HashMap<String, String>,
) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();

    // 1. Declared defaults (global first, then entry)
    for decl in global_decls.iter().chain(entry_decls.iter()) {
        if let Some(v) = &decl.value {
            out.insert(decl.name.clone(), v.clone());
        }
    }

    // 2. Stored user global values
    for (k, v) in stored_globals {
        out.insert(k.clone(), v.clone());
    }

    // 3. Entry / caller explicit overrides
    for (k, v) in entry_overrides {
        out.insert(k.clone(), v.clone());
    }

    // 4. Host-controlled environment & runtime fields
    for (k, v) in host_env {
        out.insert(k.clone(), v.clone());
    }
    // Also map typed host params if declared with custom names (language/timezone/userId/configId)
    for decl in global_decls.iter().chain(entry_decls.iter()) {
        match decl.param_type.as_str() {
            "language" => {
                if !out.contains_key(&decl.name) {
                    if let Some(lang) = host_env.get("language") {
                        out.insert(decl.name.clone(), lang.clone());
                    }
                }
            }
            "timezone" => {
                if !out.contains_key(&decl.name) {
                    if let Some(tz) = host_env.get("timezone") {
                        out.insert(decl.name.clone(), tz.clone());
                    }
                }
            }
            "userId" => {
                if let Some(uid) = host_env.get("userId") {
                    out.insert(decl.name.clone(), uid.clone());
                }
            }
            "configId" => {
                if let Some(cid) = host_env.get("configId") {
                    out.insert(decl.name.clone(), cid.clone());
                }
            }
            "page" if !out.contains_key(&decl.name) => {
                let start = decl.start_page.unwrap_or(1);
                out.insert(decl.name.clone(), start.to_string());
            }
            _ => {}
        }
    }

    // 5. `constant` parameters ALWAYS enforce their declared value
    for decl in global_decls.iter().chain(entry_decls.iter()) {
        if decl.param_type == "constant" {
            if let Some(v) = &decl.value {
                out.insert(decl.name.clone(), v.clone());
            }
        }
    }

    out
}
