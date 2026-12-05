//! Persistence & secret storage module (`rex.db`, `cache.db`, Windows CredMan/DPAPI, typed settings).

pub mod db;
pub mod playback;
pub mod secrets;

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use crate::error::{require_window_label, AppError, AppResult};
use db::{Db, SettingRecord};

/// Strong-typed allowlisted setting keys (`app_settings`).
/// Zero plaintext secrets are ever permitted here (P4-B2); unknown keys are rejected on write.
pub const ALLOWED_SETTING_KEYS: &[&str] = &[
    // 首组 · Rex PRO
    "pro.bannerDismissed",
    // 首组 · 存储与缓存
    "cache.imageMaxSizeMb",
    "cache.videoCacheMaxSizeMb",
    "cache.autoCleanExpired",
    // 首组 · iCloud / 同步
    "sync.enabled",
    "sync.includeBoards",
    "sync.includeSettings",
    "sync.includeWatchState",
    "sync.lastBackupAt",
    // 播放体验 · 播放
    "player.defaultVolume",
    "player.hwdec",
    "player.autoSkipIntro",
    "player.autoSkipCredits",
    "player.smbDirectUncFallback",
    "player.showStartupSpecHud",
    "player.startupLoadingAnimation",
    "player.showRemainingTime",
    "player.alwaysPlayFromStart",
    "player.demuxerCacheMb",
    "player.preloadDetail",
    "player.preloadNextEpisode",
    "player.exactSeek",
    "player.timelinePreview",
    "player.skipIntroMode",
    "player.skipCreditsMode",
    "player.skipClipsMode",
    "player.skipAutoNotice",
    "player.skipKeepManualAfterCancel",
    "player.skipSourcesOrder",
    "player.skipSourcesEnabled",
    // 播放体验 · 音画
    "video.aspectMode",
    "video.hdrMode",
    "video.sdrToHdr",
    "video.dynamicToneMapping",
    "video.enhancement",
    "audio.engine",
    "audio.spatialAudio",
    "audio.preferredLang",
    "subtitle.preferredLang",
    "subtitle.secondaryLang",
    "subtitle.fontSize",
    "subtitle.color",
    "subtitle.strokeWidth",
    "subtitle.bgOpacity",
    "subtitle.positionY",
    "subtitle.imageScale",
    "subtitle.useEmbeddedStyle",
    "subtitle.hdrSubtitlePeakNits",
    // 播放体验 · 操控
    "controls.seekBackwardSecs",
    "controls.seekForwardSecs",
    "controls.doubleClickFullscreen",
    "controls.defaultRate",
    "controls.longPressRate",
    "controls.shortcuts",
    // 播放体验 · AI 字幕
    "aiSubtitle.asrModel",
    "aiSubtitle.sourceLang",
    "aiSubtitle.targetLang",
    "aiSubtitle.translateMode",
    "aiSubtitle.displayMode",
    "aiSubtitle.bilingualRules",
    // 播放体验 · 弹幕偏好
    "danmu.enabled",
    "danmu.opacity",
    "danmu.maxLines",
    "danmu.lineSpacing",
    "danmu.allowTop",
    "danmu.allowBottom",
    "danmu.allowScroll",
    "danmu.convertFixedToScroll",
    "danmu.keywordFilters",
    // 使用偏好 · 数据与资源
    "library.defaultCatalogId",
    "data.metadataLang",
    "data.posterLang",
    "data.logoLang",
    "data.primarySource",
    "data.aggregationPriority",
    "data.sourceSortOrder",
    "data.useServerThumbnails",
    // 使用偏好 · 外观与交互
    "appearance.theme",
    "appearance.language",
    "interface.restoreLastTab",
    "interface.reducedMotion",
    "interface.reducedTransparency",
    "interface.heroArtworkMode",
    "interface.trailerAutoplay",
    "interface.iconPack",
    "interface.showResourceBadges",
    "interface.lockHomeBoard",
    "interface.sidebarShowSubscription",
    "interface.sidebarShowDownload",
    "interface.activeEnvironmentId",
    // 服务 · 剧集提醒
    "reminders.enabled",
    "reminders.defaultTime",
    "reminders.notifyOnAirDate",
    "reminders.notifyOnLibraryArrival",
    "reminders.advanceMinutes",
    // 服务 · 反向代理
    "proxy.enabled",
    // 应用 · 重新认识 Rex
    "onboarding.completed",
    "onboarding.lastShownVersion",
];

pub const PLAYER_WRITABLE_SETTING_KEYS: &[&str] = &[
    "player.showRemainingTime",
    "player.skipIntroMode",
    "player.skipCreditsMode",
    "player.skipClipsMode",
    "player.skipAutoNotice",
    "player.skipKeepManualAfterCancel",
    "player.skipSourcesOrder",
    "player.skipSourcesEnabled",
    "video.aspectMode",
    "video.hdrMode",
    "video.sdrToHdr",
    "video.dynamicToneMapping",
    "video.enhancement",
    "audio.preferredLang",
    "subtitle.preferredLang",
    "subtitle.secondaryLang",
    "subtitle.fontSize",
    "subtitle.color",
    "subtitle.strokeWidth",
    "subtitle.bgOpacity",
    "subtitle.positionY",
    "subtitle.imageScale",
    "subtitle.useEmbeddedStyle",
    "subtitle.hdrSubtitlePeakNits",
    "controls.defaultRate",
    "danmu.enabled",
    "danmu.opacity",
    "danmu.maxLines",
    "danmu.lineSpacing",
    "danmu.allowTop",
    "danmu.allowBottom",
    "danmu.allowScroll",
    "danmu.convertFixedToScroll",
    "danmu.keywordFilters",
];

const SKIP_SOURCES: &[&str] = &["manual", "emby", "theintrodb", "introdb", "publicmetadb"];
const AGGREGATION_SOURCES: &[&str] = &["drivemby", "tmdb", "rexscript"];
const ALLOWED_DEFAULT_RATES: &[f64] = &[0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];
const RESERVED_SHORTCUTS: &[&str] = &[
    "Escape",
    "Alt+F4",
    "Ctrl+W",
    "Ctrl+Q",
    "Alt+ArrowLeft",
    "Alt+ArrowRight",
    "F11",
    "Tab",
    "Shift+Tab",
    "PrintScreen",
];

/// Returns `true` iff the transparent `player` overlay window is permitted to read this setting (§2.1).
pub fn is_player_readable_setting(key: &str) -> bool {
    matches!(
        key,
        "cache.videoCacheMaxSizeMb"
            | "player.defaultVolume"
            | "player.hwdec"
            | "player.autoSkipIntro"
            | "player.autoSkipCredits"
            | "player.showStartupSpecHud"
            | "player.startupLoadingAnimation"
            | "player.showRemainingTime"
            | "player.alwaysPlayFromStart"
            | "player.demuxerCacheMb"
            | "player.preloadNextEpisode"
            | "player.exactSeek"
            | "player.timelinePreview"
            | "player.skipIntroMode"
            | "player.skipCreditsMode"
            | "player.skipClipsMode"
            | "player.skipAutoNotice"
            | "player.skipKeepManualAfterCancel"
            | "player.skipSourcesOrder"
            | "player.skipSourcesEnabled"
            | "video.aspectMode"
            | "video.hdrMode"
            | "video.sdrToHdr"
            | "video.dynamicToneMapping"
            | "video.enhancement"
            | "audio.engine"
            | "audio.spatialAudio"
            | "audio.preferredLang"
            | "subtitle.preferredLang"
            | "subtitle.secondaryLang"
            | "subtitle.fontSize"
            | "subtitle.color"
            | "subtitle.strokeWidth"
            | "subtitle.bgOpacity"
            | "subtitle.positionY"
            | "subtitle.imageScale"
            | "subtitle.useEmbeddedStyle"
            | "subtitle.hdrSubtitlePeakNits"
            | "controls.seekBackwardSecs"
            | "controls.seekForwardSecs"
            | "controls.doubleClickFullscreen"
            | "controls.defaultRate"
            | "controls.longPressRate"
            | "controls.shortcuts"
            | "aiSubtitle.asrModel"
            | "aiSubtitle.sourceLang"
            | "aiSubtitle.targetLang"
            | "aiSubtitle.translateMode"
            | "aiSubtitle.displayMode"
            | "danmu.enabled"
            | "danmu.opacity"
            | "danmu.maxLines"
            | "danmu.lineSpacing"
            | "danmu.allowTop"
            | "danmu.allowBottom"
            | "danmu.allowScroll"
            | "danmu.convertFixedToScroll"
            | "danmu.keywordFilters"
            | "data.useServerThumbnails"
            | "appearance.theme"
            | "appearance.language"
            | "interface.reducedMotion"
            | "interface.reducedTransparency"
            | "interface.showResourceBadges"
    )
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlayerShortcuts {
    pub play_pause: Option<String>,
    pub seek_backward: Option<String>,
    pub seek_forward: Option<String>,
    pub volume_up: Option<String>,
    pub volume_down: Option<String>,
    pub previous_episode: Option<String>,
    pub next_episode: Option<String>,
    pub capture_frame: Option<String>,
}

impl Default for PlayerShortcuts {
    fn default() -> Self {
        Self {
            play_pause: Some("Space".to_string()),
            seek_backward: Some("ArrowLeft".to_string()),
            seek_forward: Some("ArrowRight".to_string()),
            volume_up: Some("ArrowUp".to_string()),
            volume_down: Some("ArrowDown".to_string()),
            previous_episode: None,
            next_episode: None,
            capture_frame: Some("Ctrl+'".to_string()),
        }
    }
}

fn canonicalize_shortcut(raw: &str) -> AppResult<Option<String>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > 32 || trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::invalid_arg(
            "Shortcut binding must be <= 32 printable characters",
        ));
    }

    // Handle trailing literal '+' (e.g., "Ctrl++") cleanly.
    let mut parts: Vec<String> = Vec::new();
    let mut rest = trimmed;
    while !rest.is_empty() {
        if rest == "+" {
            parts.push("+".to_string());
            break;
        }
        if let Some(idx) = rest.find('+') {
            let head = rest[..idx].trim();
            if !head.is_empty() {
                parts.push(head.to_string());
            }
            rest = &rest[idx + 1..];
        } else {
            parts.push(rest.trim().to_string());
            break;
        }
    }

    if parts.is_empty() {
        return Err(AppError::invalid_arg("Invalid empty shortcut binding"));
    }

    let mut has_ctrl = false;
    let mut has_alt = false;
    let mut has_shift = false;
    let mut key_token: Option<String> = None;

    for token in parts {
        let lower = token.to_ascii_lowercase();
        match lower.as_str() {
            "ctrl" | "control" => has_ctrl = true,
            "alt" | "option" => has_alt = true,
            "shift" => has_shift = true,
            "meta" | "cmd" | "command" | "super" | "win" => {
                return Err(AppError::invalid_arg(
                    "Meta/Win/Command modifier is not supported for Windows player shortcuts",
                ));
            }
            _ => {
                if key_token.is_some() {
                    return Err(AppError::invalid_arg(format!(
                        "Shortcut '{raw}' specifies more than one primary key"
                    )));
                }
                key_token = Some(normalize_shortcut_key(&token)?);
            }
        }
    }

    let Some(key) = key_token else {
        return Err(AppError::invalid_arg(format!(
            "Shortcut '{raw}' must include a non-modifier key"
        )));
    };

    let mut out = Vec::new();
    if has_ctrl {
        out.push("Ctrl".to_string());
    }
    if has_alt {
        out.push("Alt".to_string());
    }
    if has_shift {
        out.push("Shift".to_string());
    }
    out.push(key);
    let canonical = out.join("+");
    if canonical.len() > 32 {
        return Err(AppError::invalid_arg(
            "Canonical shortcut binding exceeds 32 characters",
        ));
    }

    if RESERVED_SHORTCUTS
        .iter()
        .any(|reserved| reserved.eq_ignore_ascii_case(&canonical))
    {
        return Err(AppError::new(
            "settings.shortcutReserved",
            format!("Shortcut '{canonical}' is reserved by the application or OS"),
            false,
            Some(serde_json::json!({ "binding": canonical })),
        ));
    }

    Ok(Some(canonical))
}

fn normalize_shortcut_key(raw: &str) -> AppResult<String> {
    let lower = raw.to_ascii_lowercase();
    let mapped = match lower.as_str() {
        "space" | "spacebar" => "Space".to_string(),
        "arrowleft" | "left" => "ArrowLeft".to_string(),
        "arrowright" | "right" => "ArrowRight".to_string(),
        "arrowup" | "up" => "ArrowUp".to_string(),
        "arrowdown" | "down" => "ArrowDown".to_string(),
        "escape" | "esc" => "Escape".to_string(),
        "tab" => "Tab".to_string(),
        "enter" | "return" => "Enter".to_string(),
        "backspace" => "Backspace".to_string(),
        "delete" | "del" => "Delete".to_string(),
        "insert" | "ins" => "Insert".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "pageup" => "PageUp".to_string(),
        "pagedown" => "PageDown".to_string(),
        "printscreen" | "prtsc" => "PrintScreen".to_string(),
        "plus" => "+".to_string(),
        "minus" => "-".to_string(),
        _ if lower.starts_with('f') && lower.len() <= 3 => {
            if let Ok(num) = lower[1..].parse::<u8>() {
                if (1..=24).contains(&num) {
                    format!("F{num}")
                } else {
                    return Err(AppError::invalid_arg(format!("Unsupported key '{raw}'")));
                }
            } else {
                return Err(AppError::invalid_arg(format!("Unsupported key '{raw}'")));
            }
        }
        _ => {
            let chars: Vec<char> = raw.chars().collect();
            if chars.len() == 1 && chars[0].is_ascii_graphic() {
                let c = chars[0];
                if c.is_ascii_alphabetic() {
                    c.to_ascii_uppercase().to_string()
                } else {
                    c.to_string()
                }
            } else {
                return Err(AppError::invalid_arg(format!("Unsupported shortcut key '{raw}'")));
            }
        }
    };
    Ok(mapped)
}

fn validate_shortcuts(value: &JsonValue) -> AppResult<PlayerShortcuts> {
    let mut parsed: PlayerShortcuts = serde_json::from_value(value.clone()).map_err(|e| {
        AppError::invalid_arg(format!(
            "controls.shortcuts must be an object with only the 8 allowed actions: {e}"
        ))
    })?;

    parsed.play_pause = parsed
        .play_pause
        .as_deref()
        .map(canonicalize_shortcut)
        .transpose()?
        .flatten();
    parsed.seek_backward = parsed
        .seek_backward
        .as_deref()
        .map(canonicalize_shortcut)
        .transpose()?
        .flatten();
    parsed.seek_forward = parsed
        .seek_forward
        .as_deref()
        .map(canonicalize_shortcut)
        .transpose()?
        .flatten();
    parsed.volume_up = parsed
        .volume_up
        .as_deref()
        .map(canonicalize_shortcut)
        .transpose()?
        .flatten();
    parsed.volume_down = parsed
        .volume_down
        .as_deref()
        .map(canonicalize_shortcut)
        .transpose()?
        .flatten();
    parsed.previous_episode = parsed
        .previous_episode
        .as_deref()
        .map(canonicalize_shortcut)
        .transpose()?
        .flatten();
    parsed.next_episode = parsed
        .next_episode
        .as_deref()
        .map(canonicalize_shortcut)
        .transpose()?
        .flatten();
    parsed.capture_frame = parsed
        .capture_frame
        .as_deref()
        .map(canonicalize_shortcut)
        .transpose()?
        .flatten();

    let entries: [(&str, Option<&str>); 8] = [
        ("playPause", parsed.play_pause.as_deref()),
        ("seekBackward", parsed.seek_backward.as_deref()),
        ("seekForward", parsed.seek_forward.as_deref()),
        ("volumeUp", parsed.volume_up.as_deref()),
        ("volumeDown", parsed.volume_down.as_deref()),
        ("previousEpisode", parsed.previous_episode.as_deref()),
        ("nextEpisode", parsed.next_episode.as_deref()),
        ("captureFrame", parsed.capture_frame.as_deref()),
    ];

    let mut seen: HashMap<String, &'static str> = HashMap::new();
    for (action, binding_opt) in entries {
        if let Some(binding) = binding_opt {
            let key_ci = binding.to_ascii_lowercase();
            if let Some(existing_action) = seen.insert(key_ci, action) {
                return Err(AppError::new(
                    "settings.shortcutConflict",
                    format!(
                        "Shortcut '{binding}' conflicts with action '{existing_action}'"
                    ),
                    false,
                    Some(serde_json::json!({
                        "conflictingAction": existing_action,
                        "action": action,
                        "binding": binding,
                    })),
                ));
            }
        }
    }

    Ok(parsed)
}

fn validate_bcp47(key: &str, raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 16
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || trimmed.starts_with('-')
        || trimmed.ends_with('-')
        || trimmed.contains("--")
    {
        return Err(AppError::invalid_arg(format!(
            "{key} must be a non-empty ASCII BCP-47 language tag (<= 16 chars)"
        )));
    }
    Ok(trimmed.to_string())
}

fn validate_enum_str(key: &str, value: &JsonValue, allowed: &[&str]) -> AppResult<String> {
    let s: String = serde_json::from_value(value.clone())
        .map_err(|_| AppError::invalid_arg(format!("{key} must be a string")))?;
    if !allowed.contains(&s.as_str()) {
        return Err(AppError::invalid_arg(format!(
            "{key} must be one of {:?}",
            allowed
        )));
    }
    serde_json::to_string(&s).map_err(|e| AppError::internal(e.to_string()))
}

fn validate_bool(key: &str, value: &JsonValue) -> AppResult<String> {
    let b: bool = serde_json::from_value(value.clone())
        .map_err(|_| AppError::invalid_arg(format!("{key} must be a boolean")))?;
    serde_json::to_string(&b).map_err(|e| AppError::internal(e.to_string()))
}

fn validate_u32_range(key: &str, value: &JsonValue, min: u32, max: u32) -> AppResult<String> {
    let v: u32 = serde_json::from_value(value.clone())
        .map_err(|_| AppError::invalid_arg(format!("{key} must be an integer {min}..={max}")))?;
    if v < min || v > max {
        return Err(AppError::invalid_arg(format!(
            "{key} must be within {min}..={max}"
        )));
    }
    serde_json::to_string(&v).map_err(|e| AppError::internal(e.to_string()))
}

fn validate_f64_range(key: &str, value: &JsonValue, min: f64, max: f64) -> AppResult<String> {
    let v: f64 = serde_json::from_value(value.clone())
        .map_err(|_| AppError::invalid_arg(format!("{key} must be a finite number {min}..={max}")))?;
    if !v.is_finite() || v < min || v > max {
        return Err(AppError::invalid_arg(format!(
            "{key} must be a finite number within {min}..={max}"
        )));
    }
    serde_json::to_string(&v).map_err(|e| AppError::internal(e.to_string()))
}

fn validate_opt_bounded_str(
    key: &str,
    value: &JsonValue,
    max_chars: usize,
) -> AppResult<String> {
    let opt: Option<String> = serde_json::from_value(value.clone())
        .map_err(|_| AppError::invalid_arg(format!("{key} must be a string or null")))?;
    let normalized = match opt {
        Some(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else if trimmed.chars().count() > max_chars || trimmed.chars().any(|c| c.is_control()) {
                return Err(AppError::invalid_arg(format!(
                    "{key} must be <= {max_chars} printable characters"
                )));
            } else {
                Some(trimmed.to_string())
            }
        }
        None => None,
    };
    serde_json::to_string(&normalized).map_err(|e| AppError::internal(e.to_string()))
}

/// Validate a setting key against the allowlist and parse its value into its canonical typed JSON.
pub fn validate_setting_value(key: &str, value: &JsonValue) -> AppResult<String> {
    match key {
        // Booleans
        "pro.bannerDismissed"
        | "cache.autoCleanExpired"
        | "sync.enabled"
        | "sync.includeBoards"
        | "sync.includeSettings"
        | "sync.includeWatchState"
        | "player.autoSkipIntro"
        | "player.autoSkipCredits"
        | "player.smbDirectUncFallback"
        | "player.showStartupSpecHud"
        | "player.startupLoadingAnimation"
        | "player.showRemainingTime"
        | "player.alwaysPlayFromStart"
        | "player.preloadDetail"
        | "player.preloadNextEpisode"
        | "player.exactSeek"
        | "player.timelinePreview"
        | "player.skipKeepManualAfterCancel"
        | "video.sdrToHdr"
        | "audio.spatialAudio"
        | "subtitle.useEmbeddedStyle"
        | "controls.doubleClickFullscreen"
        | "danmu.enabled"
        | "danmu.allowTop"
        | "danmu.allowBottom"
        | "danmu.allowScroll"
        | "danmu.convertFixedToScroll"
        | "data.useServerThumbnails"
        | "interface.restoreLastTab"
        | "interface.reducedTransparency"
        | "interface.showResourceBadges"
        | "interface.lockHomeBoard"
        | "reminders.enabled"
        | "reminders.notifyOnAirDate"
        | "reminders.notifyOnLibraryArrival"
        | "proxy.enabled"
        | "onboarding.completed" => validate_bool(key, value),

        // Integer ranges
        "cache.imageMaxSizeMb" => validate_u32_range(key, value, 100, 10_240),
        "cache.videoCacheMaxSizeMb" => validate_u32_range(key, value, 256, 51_200),
        "player.defaultVolume" => validate_u32_range(key, value, 0, 100),
        "player.demuxerCacheMb" => validate_u32_range(key, value, 32, 2048),
        "subtitle.fontSize" => validate_u32_range(key, value, 12, 72),
        "subtitle.positionY" => validate_u32_range(key, value, 0, 100),
        "subtitle.hdrSubtitlePeakNits" => validate_u32_range(key, value, 100, 1000),
        "controls.seekBackwardSecs" => validate_u32_range(key, value, 1, 120),
        "controls.seekForwardSecs" => validate_u32_range(key, value, 1, 120),
        "danmu.maxLines" => validate_u32_range(key, value, 1, 20),
        "danmu.lineSpacing" => validate_u32_range(key, value, 0, 24),
        "reminders.advanceMinutes" => validate_u32_range(key, value, 0, 1440),

        // Option<i64> >= 0
        "sync.lastBackupAt" => {
            let v: Option<i64> = serde_json::from_value(value.clone())
                .map_err(|_| AppError::invalid_arg("sync.lastBackupAt must be an integer >= 0 or null"))?;
            if let Some(ts) = v {
                if ts < 0 {
                    return Err(AppError::invalid_arg("sync.lastBackupAt must be >= 0"));
                }
            }
            serde_json::to_string(&v).map_err(|e| AppError::internal(e.to_string()))
        }

        // Float ranges / enum
        "subtitle.strokeWidth" => validate_f64_range(key, value, 0.0, 6.0),
        "subtitle.bgOpacity" => validate_f64_range(key, value, 0.0, 1.0),
        "subtitle.imageScale" => validate_f64_range(key, value, 0.5, 2.0),
        "controls.longPressRate" => validate_f64_range(key, value, 1.25, 4.0),
        "danmu.opacity" => validate_f64_range(key, value, 0.1, 1.0),
        "controls.defaultRate" => {
            let v: f64 = serde_json::from_value(value.clone())
                .map_err(|_| AppError::invalid_arg("controls.defaultRate must be a number"))?;
            let matched = ALLOWED_DEFAULT_RATES
                .iter()
                .copied()
                .find(|&allowed| (v - allowed).abs() < 1e-9);
            let Some(canonical) = matched else {
                return Err(AppError::invalid_arg(
                    "controls.defaultRate must be one of 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0",
                ));
            };
            serde_json::to_string(&canonical).map_err(|e| AppError::internal(e.to_string()))
        }

        // Enum strings
        "player.hwdec" => validate_enum_str(key, value, &["auto", "d3d11va", "no"]),
        "player.skipIntroMode" | "player.skipCreditsMode" | "player.skipClipsMode" => {
            validate_enum_str(key, value, &["off", "manual", "auto"])
        }
        "player.skipAutoNotice" => validate_enum_str(key, value, &["before", "after", "none"]),
        "video.aspectMode" => {
            validate_enum_str(key, value, &["fit", "fill", "stretch", "original"])
        }
        "video.hdrMode" => {
            validate_enum_str(key, value, &["auto", "force_hdr", "sdr_tonemap"])
        }
        "video.dynamicToneMapping" => validate_enum_str(
            key,
            value,
            &["auto", "bt.2446a", "spline", "reinhard", "hable", "clip"],
        ),
        "video.enhancement" => {
            validate_enum_str(key, value, &["off", "cas", "anime4k_fast", "anime4k_hq"])
        }
        "audio.engine" => {
            validate_enum_str(key, value, &["wasapi", "wasapi_exclusive", "auto"])
        }
        "aiSubtitle.asrModel" => validate_enum_str(
            key,
            value,
            &[
                "none",
                "whisper-tiny",
                "whisper-base",
                "whisper-small",
                "whisper-medium",
                "whisper-large-v3-turbo",
            ],
        ),
        "aiSubtitle.translateMode" => validate_enum_str(key, value, &["off", "system", "ai"]),
        "aiSubtitle.displayMode" => validate_enum_str(
            key,
            value,
            &["translated_only", "orig_plus_trans", "trans_plus_orig"],
        ),
        "data.primarySource" => validate_enum_str(key, value, AGGREGATION_SOURCES),
        "data.sourceSortOrder" => {
            validate_enum_str(key, value, &["quality", "bitrate", "size", "name", "origin"])
        }
        "appearance.theme" => validate_enum_str(key, value, &["system", "dark", "light"]),
        "appearance.language" => validate_enum_str(key, value, &["zh-CN", "zh-Hans", "en"]),
        "interface.reducedMotion" => validate_enum_str(key, value, &["system", "on", "off"]),
        "interface.heroArtworkMode" => {
            validate_enum_str(key, value, &["backdrop", "textless_poster", "auto"])
        }
        "interface.trailerAutoplay" => validate_enum_str(key, value, &["off", "muted", "on"]),
        "interface.iconPack" => validate_enum_str(key, value, &["default", "minimal", "classic"]),
        "interface.sidebarShowSubscription" | "interface.sidebarShowDownload" => {
            validate_enum_str(key, value, &["auto", "show", "hide"])
        }

        // BCP-47 languages
        "audio.preferredLang"
        | "subtitle.preferredLang"
        | "aiSubtitle.targetLang"
        | "data.metadataLang"
        | "data.posterLang"
        | "data.logoLang" => {
            let s: String = serde_json::from_value(value.clone())
                .map_err(|_| AppError::invalid_arg(format!("{key} must be a string")))?;
            let norm = validate_bcp47(key, &s)?;
            serde_json::to_string(&norm).map_err(|e| AppError::internal(e.to_string()))
        }
        "aiSubtitle.sourceLang" => {
            let s: String = serde_json::from_value(value.clone())
                .map_err(|_| AppError::invalid_arg("aiSubtitle.sourceLang must be a string"))?;
            let trimmed = s.trim();
            let norm = if trimmed == "auto" {
                "auto".to_string()
            } else {
                validate_bcp47(key, trimmed)?
            };
            serde_json::to_string(&norm).map_err(|e| AppError::internal(e.to_string()))
        }
        "subtitle.secondaryLang" => {
            let opt: Option<String> = serde_json::from_value(value.clone()).map_err(|_| {
                AppError::invalid_arg("subtitle.secondaryLang must be a string or null")
            })?;
            let norm = match opt {
                Some(s) if !s.trim().is_empty() => Some(validate_bcp47(key, &s)?),
                _ => None,
            };
            serde_json::to_string(&norm).map_err(|e| AppError::internal(e.to_string()))
        }

        // Hex color #RRGGBB
        "subtitle.color" => {
            let s: String = serde_json::from_value(value.clone())
                .map_err(|_| AppError::invalid_arg("subtitle.color must be a #RRGGBB string"))?;
            let trimmed = s.trim();
            let bytes = trimmed.as_bytes();
            if bytes.len() != 7
                || bytes[0] != b'#'
                || !bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
            {
                return Err(AppError::invalid_arg(
                    "subtitle.color must be a strict 7-character #RRGGBB hex color",
                ));
            }
            let upper = trimmed.to_ascii_uppercase();
            serde_json::to_string(&upper).map_err(|e| AppError::internal(e.to_string()))
        }

        // HH:MM
        "reminders.defaultTime" => {
            let s: String = serde_json::from_value(value.clone())
                .map_err(|_| AppError::invalid_arg("reminders.defaultTime must be an HH:MM string"))?;
            let trimmed = s.trim();
            let bytes = trimmed.as_bytes();
            if bytes.len() != 5 || bytes[2] != b':' {
                return Err(AppError::invalid_arg(
                    "reminders.defaultTime must match HH:MM (00:00..=23:59)",
                ));
            }
            let hh = trimmed[0..2].parse::<u8>().ok();
            let mm = trimmed[3..5].parse::<u8>().ok();
            match (hh, mm) {
                (Some(h), Some(m)) if h <= 23 && m <= 59 => {
                    let canonical = format!("{h:02}:{m:02}");
                    serde_json::to_string(&canonical).map_err(|e| AppError::internal(e.to_string()))
                }
                _ => Err(AppError::invalid_arg(
                    "reminders.defaultTime must match HH:MM (00:00..=23:59)",
                )),
            }
        }

        // Optional bounded strings
        "library.defaultCatalogId" | "interface.activeEnvironmentId" => {
            validate_opt_bounded_str(key, value, 64)
        }
        "onboarding.lastShownVersion" => validate_opt_bounded_str(key, value, 32),

        // Bilingual rules (<= 2000 chars, no control chars except newline)
        "aiSubtitle.bilingualRules" => {
            let s: String = serde_json::from_value(value.clone())
                .map_err(|_| AppError::invalid_arg("aiSubtitle.bilingualRules must be a string"))?;
            if s.chars().count() > 2000 || s.chars().any(|c| c.is_control() && c != '\n') {
                return Err(AppError::invalid_arg(
                    "aiSubtitle.bilingualRules must be <= 2000 chars with no control characters",
                ));
            }
            serde_json::to_string(&s).map_err(|e| AppError::internal(e.to_string()))
        }

        // Structured collections
        "player.skipSourcesOrder" => {
            let list: Vec<String> = serde_json::from_value(value.clone()).map_err(|_| {
                AppError::invalid_arg("player.skipSourcesOrder must be an array of skip sources")
            })?;
            let mut dedup = Vec::with_capacity(SKIP_SOURCES.len());
            for item in list {
                if !SKIP_SOURCES.contains(&item.as_str()) {
                    return Err(AppError::invalid_arg(format!(
                        "Unknown skip source '{item}'"
                    )));
                }
                if !dedup.contains(&item) {
                    dedup.push(item);
                }
            }
            serde_json::to_string(&dedup).map_err(|e| AppError::internal(e.to_string()))
        }
        "player.skipSourcesEnabled" => {
            let map: BTreeMap<String, bool> =
                serde_json::from_value(value.clone()).map_err(|_| {
                    AppError::invalid_arg(
                        "player.skipSourcesEnabled must be an object mapping skip sources to booleans",
                    )
                })?;
            for k in map.keys() {
                if !SKIP_SOURCES.contains(&k.as_str()) {
                    return Err(AppError::invalid_arg(format!(
                        "Unknown skip source key '{k}' in player.skipSourcesEnabled"
                    )));
                }
            }
            serde_json::to_string(&map).map_err(|e| AppError::internal(e.to_string()))
        }
        "data.aggregationPriority" => {
            let list: Vec<String> = serde_json::from_value(value.clone()).map_err(|_| {
                AppError::invalid_arg("data.aggregationPriority must be an array of data sources")
            })?;
            if list.len() > AGGREGATION_SOURCES.len() {
                return Err(AppError::invalid_arg(
                    "data.aggregationPriority cannot have more than 3 entries",
                ));
            }
            let mut dedup = Vec::with_capacity(AGGREGATION_SOURCES.len());
            for item in list {
                if !AGGREGATION_SOURCES.contains(&item.as_str()) {
                    return Err(AppError::invalid_arg(format!(
                        "Unknown aggregation source '{item}'"
                    )));
                }
                if !dedup.contains(&item) {
                    dedup.push(item);
                }
            }
            serde_json::to_string(&dedup).map_err(|e| AppError::internal(e.to_string()))
        }
        "danmu.keywordFilters" => {
            let list: Vec<String> = serde_json::from_value(value.clone()).map_err(|_| {
                AppError::invalid_arg("danmu.keywordFilters must be an array of strings")
            })?;
            if list.len() > 200 {
                return Err(AppError::invalid_arg(
                    "danmu.keywordFilters supports at most 200 items",
                ));
            }
            let mut seen = HashSet::new();
            let mut out = Vec::with_capacity(list.len());
            for raw in list {
                let trimmed = raw.trim();
                if trimmed.is_empty()
                    || trimmed.chars().count() > 64
                    || trimmed.chars().any(|c| c.is_control())
                {
                    return Err(AppError::invalid_arg(
                        "Each danmu keyword filter must be 1..=64 printable characters",
                    ));
                }
                if seen.insert(trimmed.to_string()) {
                    out.push(trimmed.to_string());
                }
            }
            serde_json::to_string(&out).map_err(|e| AppError::internal(e.to_string()))
        }
        "controls.shortcuts" => {
            let shortcuts = validate_shortcuts(value)?;
            serde_json::to_string(&shortcuts).map_err(|e| AppError::internal(e.to_string()))
        }

        _ => Err(AppError::non_retryable(
            "settings.unknownKey",
            format!("Setting key '{key}' is not in the allowlist"),
        )),
    }
}

/// Default JSON value for an allowlisted setting key when unset in DB.
pub fn default_setting_value(key: &str) -> AppResult<JsonValue> {
    let val = match key {
        "pro.bannerDismissed" => JsonValue::Bool(false),
        "cache.imageMaxSizeMb" => serde_json::json!(1024),
        "cache.videoCacheMaxSizeMb" => serde_json::json!(2048),
        "cache.autoCleanExpired" => JsonValue::Bool(true),
        "sync.enabled" => JsonValue::Bool(false),
        "sync.includeBoards" => JsonValue::Bool(true),
        "sync.includeSettings" => JsonValue::Bool(true),
        "sync.includeWatchState" => JsonValue::Bool(true),
        "sync.lastBackupAt" => JsonValue::Null,
        "player.defaultVolume" => serde_json::json!(80),
        "player.hwdec" => JsonValue::String("auto".into()),
        "player.autoSkipIntro" => JsonValue::Bool(false),
        "player.autoSkipCredits" => JsonValue::Bool(false),
        "player.smbDirectUncFallback" => JsonValue::Bool(false),
        "player.showStartupSpecHud" => JsonValue::Bool(true),
        "player.startupLoadingAnimation" => JsonValue::Bool(true),
        "player.showRemainingTime" => JsonValue::Bool(false),
        "player.alwaysPlayFromStart" => JsonValue::Bool(false),
        "player.demuxerCacheMb" => serde_json::json!(256),
        "player.preloadDetail" => JsonValue::Bool(true),
        "player.preloadNextEpisode" => JsonValue::Bool(true),
        "player.exactSeek" => JsonValue::Bool(true),
        "player.timelinePreview" => JsonValue::Bool(true),
        "player.skipIntroMode" => JsonValue::String("manual".into()),
        "player.skipCreditsMode" => JsonValue::String("manual".into()),
        "player.skipClipsMode" => JsonValue::String("off".into()),
        "player.skipAutoNotice" => JsonValue::String("before".into()),
        "player.skipKeepManualAfterCancel" => JsonValue::Bool(true),
        "player.skipSourcesOrder" => serde_json::json!([
            "manual",
            "emby",
            "theintrodb",
            "introdb",
            "publicmetadb"
        ]),
        "player.skipSourcesEnabled" => serde_json::json!({
            "manual": true,
            "emby": true,
            "theintrodb": true,
            "introdb": true,
            "publicmetadb": true
        }),
        "video.aspectMode" => JsonValue::String("fit".into()),
        "video.hdrMode" => JsonValue::String("auto".into()),
        "video.sdrToHdr" => JsonValue::Bool(false),
        "video.dynamicToneMapping" => JsonValue::String("auto".into()),
        "video.enhancement" => JsonValue::String("off".into()),
        "audio.engine" => JsonValue::String("wasapi".into()),
        "audio.spatialAudio" => JsonValue::Bool(false),
        "audio.preferredLang" => JsonValue::String("zh-CN".into()),
        "subtitle.preferredLang" => JsonValue::String("zh-CN".into()),
        "subtitle.secondaryLang" => JsonValue::Null,
        "subtitle.fontSize" => serde_json::json!(36),
        "subtitle.color" => JsonValue::String("#FFFFFF".into()),
        "subtitle.strokeWidth" => serde_json::json!(1.5),
        "subtitle.bgOpacity" => serde_json::json!(0.45),
        "subtitle.positionY" => serde_json::json!(90),
        "subtitle.imageScale" => serde_json::json!(1.0),
        "subtitle.useEmbeddedStyle" => JsonValue::Bool(true),
        "subtitle.hdrSubtitlePeakNits" => serde_json::json!(203),
        "controls.seekBackwardSecs" => serde_json::json!(10),
        "controls.seekForwardSecs" => serde_json::json!(15),
        "controls.doubleClickFullscreen" => JsonValue::Bool(true),
        "controls.defaultRate" => serde_json::json!(1.0),
        "controls.longPressRate" => serde_json::json!(2.0),
        "controls.shortcuts" => serde_json::to_value(PlayerShortcuts::default())
            .map_err(|e| AppError::internal(e.to_string()))?,
        "aiSubtitle.asrModel" => JsonValue::String("none".into()),
        "aiSubtitle.sourceLang" => JsonValue::String("auto".into()),
        "aiSubtitle.targetLang" => JsonValue::String("zh-CN".into()),
        "aiSubtitle.translateMode" => JsonValue::String("off".into()),
        "aiSubtitle.displayMode" => JsonValue::String("orig_plus_trans".into()),
        "aiSubtitle.bilingualRules" => JsonValue::String(String::new()),
        "danmu.enabled" => JsonValue::Bool(true),
        "danmu.opacity" => serde_json::json!(0.85),
        "danmu.maxLines" => serde_json::json!(8),
        "danmu.lineSpacing" => serde_json::json!(6),
        "danmu.allowTop" => JsonValue::Bool(true),
        "danmu.allowBottom" => JsonValue::Bool(true),
        "danmu.allowScroll" => JsonValue::Bool(true),
        "danmu.convertFixedToScroll" => JsonValue::Bool(false),
        "danmu.keywordFilters" => serde_json::json!([]),
        "library.defaultCatalogId" => JsonValue::Null,
        "data.metadataLang" => JsonValue::String("zh-CN".into()),
        "data.posterLang" => JsonValue::String("zh-CN".into()),
        "data.logoLang" => JsonValue::String("zh-CN".into()),
        "data.primarySource" => JsonValue::String("drivemby".into()),
        "data.aggregationPriority" => serde_json::json!(["drivemby", "tmdb", "rexscript"]),
        "data.sourceSortOrder" => JsonValue::String("quality".into()),
        "data.useServerThumbnails" => JsonValue::Bool(true),
        "appearance.theme" => JsonValue::String("dark".into()),
        "appearance.language" => JsonValue::String("zh-CN".into()),
        "interface.restoreLastTab" => JsonValue::Bool(true),
        "interface.reducedMotion" => JsonValue::String("system".into()),
        "interface.reducedTransparency" => JsonValue::Bool(false),
        "interface.heroArtworkMode" => JsonValue::String("auto".into()),
        "interface.trailerAutoplay" => JsonValue::String("off".into()),
        "interface.iconPack" => JsonValue::String("default".into()),
        "interface.showResourceBadges" => JsonValue::Bool(true),
        "interface.lockHomeBoard" => JsonValue::Bool(false),
        "interface.sidebarShowSubscription" => JsonValue::String("auto".into()),
        "interface.sidebarShowDownload" => JsonValue::String("auto".into()),
        "interface.activeEnvironmentId" => JsonValue::Null,
        "reminders.enabled" => JsonValue::Bool(false),
        "reminders.defaultTime" => JsonValue::String("20:00".into()),
        "reminders.notifyOnAirDate" => JsonValue::Bool(true),
        "reminders.notifyOnLibraryArrival" => JsonValue::Bool(true),
        "reminders.advanceMinutes" => serde_json::json!(0),
        "proxy.enabled" => JsonValue::Bool(false),
        "onboarding.completed" => JsonValue::Bool(false),
        "onboarding.lastShownVersion" => JsonValue::Null,
        _ => {
            return Err(AppError::non_retryable(
                "settings.unknownKey",
                format!("Setting key '{key}' is not in the allowlist"),
            ));
        }
    };
    Ok(val)
}

/// Resolve the setting keys belonging to a named settings group for `settings_reset_group`.
pub fn setting_keys_for_group(group: &str) -> AppResult<Vec<&'static str>> {
    let keys: Vec<&'static str> = match group {
        "pro" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| k.starts_with("pro."))
            .collect(),
        "cache" | "storage" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| k.starts_with("cache."))
            .collect(),
        "sync" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| k.starts_with("sync."))
            .collect(),
        "player" | "playback" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| k.starts_with("player."))
            .collect(),
        "audioVideo" | "audio_video" | "picture-sound" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| {
                k.starts_with("video.")
                    || k.starts_with("audio.")
                    || k.starts_with("subtitle.")
                    || k.starts_with("danmu.")
            })
            .collect(),
        "video" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| k.starts_with("video."))
            .collect(),
        "audio" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| k.starts_with("audio."))
            .collect(),
        "subtitle" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| k.starts_with("subtitle."))
            .collect(),
        "controls" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| k.starts_with("controls."))
            .collect(),
        "aiSubtitle" | "ai_subtitle" | "ai-subtitles" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| k.starts_with("aiSubtitle."))
            .collect(),
        "danmu" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| k.starts_with("danmu."))
            .collect(),
        "data" | "library" | "aggregated-data" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| k.starts_with("data.") || k.starts_with("library."))
            .collect(),
        "appearance" | "interface" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| {
                (k.starts_with("appearance.") || k.starts_with("interface."))
                    && *k != "interface.activeEnvironmentId"
            })
            .collect(),
        "reminders" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| k.starts_with("reminders."))
            .collect(),
        "proxy" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| k.starts_with("proxy."))
            .collect(),
        "onboarding" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| k.starts_with("onboarding."))
            .collect(),
        "all" => ALLOWED_SETTING_KEYS
            .iter()
            .copied()
            .filter(|k| *k != "interface.activeEnvironmentId")
            .collect(),
        _ => {
            return Err(AppError::invalid_arg(format!(
                "Unknown settings group '{group}'"
            )));
        }
    };
    Ok(keys)
}

/// Helper to query whether hidden diagnostic UNC direct-read fallback is enabled (default: false).
pub async fn is_smb_direct_unc_fallback_enabled(db: &Db) -> bool {
    db.get_setting_raw("player.smbDirectUncFallback")
        .await
        .ok()
        .flatten()
        .and_then(|r| r.value.as_bool())
        .unwrap_or(false)
}

fn legacy_skip_setting(key: &str) -> Option<&'static str> {
    match key {
        "player.skipIntroMode" => Some("player.autoSkipIntro"),
        "player.skipCreditsMode" => Some("player.autoSkipCredits"),
        _ => None,
    }
}

fn default_setting_record(
    key: &str,
    value: JsonValue,
    legacy: Option<&SettingRecord>,
) -> SettingRecord {
    let value = if legacy.is_some_and(|record| record.value.as_bool() == Some(true)) {
        JsonValue::String("auto".into())
    } else {
        value
    };
    SettingRecord {
        key: key.to_string(),
        value,
        rev: 0,
        modified_at: 0,
    }
}

/// Core window-scoped single setting reader (testable without a Tauri WebviewWindow).
pub async fn get_setting_for_window(
    db: &Db,
    window_label: &str,
    key: &str,
) -> AppResult<SettingRecord> {
    let default_val = default_setting_value(key)?;
    if window_label == "player" && !is_player_readable_setting(key) {
        return Err(AppError::forbidden_window(window_label, "settings_get"));
    }
    if let Some(rec) = db.get_setting_raw(key).await? {
        Ok(rec)
    } else {
        let legacy = match legacy_skip_setting(key) {
            Some(legacy) => db.get_setting_raw(legacy).await?,
            None => None,
        };
        Ok(default_setting_record(key, default_val, legacy.as_ref()))
    }
}

/// Core window-scoped full settings reader (filters non-player-readable keys for `player`).
pub async fn get_all_settings_for_window(
    db: &Db,
    window_label: &str,
) -> AppResult<Vec<SettingRecord>> {
    let stored = db.list_settings_raw().await?;
    let by_key: HashMap<String, SettingRecord> =
        stored.into_iter().map(|r| (r.key.clone(), r)).collect();

    let mut out = Vec::with_capacity(ALLOWED_SETTING_KEYS.len());
    for &key in ALLOWED_SETTING_KEYS {
        if window_label == "player" && !is_player_readable_setting(key) {
            continue;
        }
        if let Some(rec) = by_key.get(key) {
            out.push(rec.clone());
        } else {
            let legacy = legacy_skip_setting(key).and_then(|legacy| by_key.get(legacy));
            out.push(default_setting_record(
                key,
                default_setting_value(key)?,
                legacy,
            ));
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingChangedEvent {
    pub key: String,
    pub value: JsonValue,
    pub rev: i64,
    pub source_window: String,
}

/// Emit `settings://changed` respecting `player` readability isolation (§2.1, §2.3).
pub fn emit_setting_changed(app: &AppHandle, record: &SettingRecord, source_window: &str) {
    if record.key == "proxy.enabled" {
        if let Some(registry) = app.try_state::<crate::drivemby::DrivembyRegistry>() {
            registry.invalidate_proxy_sessions(None);
        }
    }
    if let Some(player) = app.try_state::<crate::player::PlayerState>() {
        player.apply_runtime_setting(record.clone(), source_window == "player");
    }
    if matches!(
        record.key.as_str(),
        "player.skipSourcesOrder" | "player.skipSourcesEnabled"
    ) {
        if let Some(coordinator) =
            app.try_state::<crate::player::coordinator::PlaybackCoordinator>()
        {
            coordinator.refresh_skip_preferences();
        }
    }
    if record.key == "data.useServerThumbnails" {
        if let Some(coordinator) =
            app.try_state::<crate::player::coordinator::PlaybackCoordinator>()
        {
            coordinator.refresh_thumbnail_preference(record.value.as_bool().unwrap_or(false));
        }
    }
    let payload = SettingChangedEvent {
        key: record.key.clone(),
        value: record.value.clone(),
        rev: record.rev,
        source_window: source_window.to_string(),
    };
    let _ = app.emit_to("main", "settings://changed", payload.clone());
    let _ = app.emit_to("settings", "settings://changed", payload.clone());
    if is_player_readable_setting(&record.key) {
        let _ = app.emit_to("player", "settings://changed", payload);
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetSettingRequest {
    pub key: String,
    pub value: JsonValue,
    pub expected_rev: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetSettingsBatchRequest {
    pub items: Vec<SetSettingRequest>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetSettingGroupRequest {
    pub group: String,
}

/// Get a single allowlisted setting (returns default with `rev: 0` if not yet written).
/// For the `player` window, non-player-readable keys return `auth.forbiddenWindow`.
#[tauri::command]
pub async fn settings_get(
    window: WebviewWindow,
    db: State<'_, Db>,
    key: String,
) -> AppResult<SettingRecord> {
    require_window_label(&window, &["main", "settings", "player"], "settings_get")?;
    get_setting_for_window(&db, window.label(), &key).await
}

/// Get all allowlisted settings merged with defaults (pruned to player-readable subset for `player`).
#[tauri::command]
pub async fn settings_get_all(
    window: WebviewWindow,
    db: State<'_, Db>,
) -> AppResult<Vec<SettingRecord>> {
    require_window_label(&window, &["main", "settings", "player"], "settings_get_all")?;
    get_all_settings_for_window(&db, window.label()).await
}

/// Update an allowlisted setting with optimistic concurrency (`rev`) and broadcast `settings://changed`.
#[tauri::command]
pub async fn settings_set(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    request: SetSettingRequest,
) -> AppResult<SettingRecord> {
    require_window_label(&window, &["main", "settings"], "settings_set")?;
    let canonical_json = validate_setting_value(&request.key, &request.value)?;
    let record = db
        .set_setting_raw(request.key, canonical_json, request.expected_rev)
        .await?;
    emit_setting_changed(&app, &record, window.label());
    Ok(record)
}

/// Atomically update a batch of allowlisted settings and broadcast `settings://changed` for each.
#[tauri::command]
pub async fn settings_set_batch(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    items: Vec<SetSettingRequest>,
) -> AppResult<Vec<SettingRecord>> {
    require_window_label(&window, &["main", "settings"], "settings_set_batch")?;
    if items.len() > ALLOWED_SETTING_KEYS.len() {
        return Err(AppError::invalid_arg(
            "settings_set_batch item count exceeds allowlist size",
        ));
    }
    let mut validated = Vec::with_capacity(items.len());
    for item in items {
        let canonical = validate_setting_value(&item.key, &item.value)?;
        validated.push((item.key, canonical, item.expected_rev));
    }
    let records = db.set_settings_batch_raw(validated).await?;
    for rec in &records {
        emit_setting_changed(&app, rec, window.label());
    }
    Ok(records)
}

/// Reset all settings in a named group to their default values (`settings` window only).
#[tauri::command]
pub async fn settings_reset_group(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    group: String,
) -> AppResult<Vec<SettingRecord>> {
    require_window_label(&window, &["settings"], "settings_reset_group")?;
    let keys = setting_keys_for_group(group.trim())?;
    let mut batch = Vec::with_capacity(keys.len());
    for key in keys {
        let def = default_setting_value(key)?;
        let canonical = validate_setting_value(key, &def)?;
        batch.push((key.to_string(), canonical, None));
    }
    let records = db.set_settings_batch_raw(batch).await?;
    for rec in &records {
        emit_setting_changed(&app, rec, window.label());
    }
    Ok(records)
}

fn validate_player_preferences(
    items: Vec<SetSettingRequest>,
) -> AppResult<Vec<(String, String, Option<i64>)>> {
    if items.is_empty() || items.len() > 16 {
        return Err(AppError::invalid_arg("Expected 1 to 16 player preferences"));
    }
    let mut validated = Vec::with_capacity(items.len());
    for item in items {
        if !PLAYER_WRITABLE_SETTING_KEYS.contains(&item.key.as_str()) {
            return Err(AppError::non_retryable(
                "auth.forbiddenWindow",
                "The player cannot write this setting",
            ));
        }
        let canonical = validate_setting_value(&item.key, &item.value)?;
        validated.push((item.key, canonical, item.expected_rev));
    }
    Ok(validated)
}

pub(crate) async fn update_player_preferences(
    app: &AppHandle,
    db: &Db,
    items: Vec<SetSettingRequest>,
) -> AppResult<Vec<SettingRecord>> {
    let validated = validate_player_preferences(items)?;
    let records = db.set_settings_batch_raw(validated).await?;
    for record in &records {
        emit_setting_changed(app, record, "player");
    }
    Ok(records)
}

#[tauri::command]
pub async fn player_update_preference(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    key: String,
    value: JsonValue,
    expected_rev: Option<i64>,
) -> AppResult<SettingRecord> {
    require_window_label(&window, &["player"], "player_update_preference")?;
    update_player_preferences(
        &app,
        &db,
        vec![SetSettingRequest {
            key,
            value,
            expected_rev,
        }],
    )
    .await?
    .pop()
    .ok_or_else(|| AppError::internal("Missing updated player preference"))
}

#[tauri::command]
pub async fn player_update_preferences(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    items: Vec<SetSettingRequest>,
) -> AppResult<Vec<SettingRecord>> {
    require_window_label(&window, &["player"], "player_update_preferences")?;
    update_player_preferences(&app, &db, items).await
}

#[cfg(test)]
#[test]
fn player_write_allowlist_excludes_high_impact_settings() {
    assert!(PLAYER_WRITABLE_SETTING_KEYS
        .iter()
        .all(|key| is_player_readable_setting(key)));
    assert!(PLAYER_WRITABLE_SETTING_KEYS.contains(&"subtitle.color"));
    let item = |key: &str, value| SetSettingRequest {
        key: key.to_owned(),
        value,
        expected_rev: Some(0),
    };
    let validated =
        validate_player_preferences(vec![item("subtitle.color", serde_json::json!("#abcdef"))])
            .unwrap();
    assert_eq!(
        validated[0],
        ("subtitle.color".into(), "\"#ABCDEF\"".into(), Some(0))
    );
    assert!(
        validate_player_preferences(vec![item("subtitle.fontSize", serde_json::json!(200))])
            .is_err()
    );
    for key in [
        "proxy.enabled",
        "player.smbDirectUncFallback",
        "controls.shortcuts",
        "cache.videoCacheMaxSizeMb",
        "player.hwdec",
        "audio.engine",
    ] {
        assert!(!PLAYER_WRITABLE_SETTING_KEYS.contains(&key));
        let request = vec![
            item("subtitle.color", serde_json::json!("#ffffff")),
            item(key, serde_json::json!(true)),
        ];
        assert_eq!(
            validate_player_preferences(request).unwrap_err().code,
            "auth.forbiddenWindow"
        );
    }
}
