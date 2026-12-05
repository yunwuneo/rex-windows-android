use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, State, WebviewWindow};
use tokio::sync::oneshot;

use super::{
    actor::ActorCommand,
    coordinator::PlaybackCoordinator,
    ffi::{MpvApi, MpvHandle},
    local_media::{verify_shader, ScreenshotMode, ScreenshotResultDto, VerifiedShader},
    AspectMode, HdrMode, LoadReason, PlayerSnapshot, PlayerState, TrackInfo, VideoEnhancement,
};
use crate::error::{require_window_label, AppError, AppResult};
use crate::storage::{
    db::{Db, SettingRecord},
    default_setting_value,
    playback::{TrackSelectionPatch, TrackSignature},
    update_player_preferences, validate_setting_value, SetSettingRequest,
};

const KEYS: &[&str] = &[
    "player.defaultVolume",
    "player.demuxerCacheMb",
    "player.exactSeek",
    "player.hwdec",
    "audio.engine",
    "controls.defaultRate",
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
];

#[derive(Debug, Default)]
pub struct LoadOptions {
    pub reason: LoadReason,
    pub tracks: Option<TrackSelectionPatch>,
    pub expected_gen: Option<u64>,
}

pub struct PlayerRuntimePrefs {
    values: HashMap<String, (i64, Value)>,
    session: BTreeMap<String, Value>,
    shaders: [Option<VerifiedShader>; 3],
    rejected_shaders: [bool; 3],
}

impl Default for PlayerRuntimePrefs {
    fn default() -> Self {
        Self {
            values: KEYS
                .iter()
                .map(|&key| {
                    (
                        key.to_string(),
                        (
                            0,
                            default_setting_value(key).expect("runtime's setting has a default"),
                        ),
                    )
                })
                .collect(),
            session: BTreeMap::new(),
            shaders: [None, None, None],
            rejected_shaders: [false; 3],
        }
    }
}

impl PlayerRuntimePrefs {
    pub async fn load(db: &Db) -> AppResult<Self> {
        let mut prefs = Self::default();
        for record in db.list_settings_raw().await? {
            prefs.update(record, false);
        }
        Ok(prefs)
    }

    pub(super) fn prepare_shaders(&mut self, resource_dir: Option<&Path>) {
        let Some(resource_dir) = resource_dir else {
            return;
        };
        let candidates = [
            (
                "cas.glsl",
                "d7869fe353fedf2708896aa71410c75e34bcfc670a2683cd203d72f802949f27",
            ),
            (
                "anime4k-fast.glsl",
                "716e02098a68f0d648761f2b96b4dd139e1cb09b174bb369fca3aa34328fff7e",
            ),
            (
                "anime4k-hq.glsl",
                "db1fedf7be82f6fd9034e6bf39b64daf2b7576988bb584ec38f24f5236b1cd97",
            ),
        ];
        for root in [
            resource_dir.join("resources/shaders"),
            resource_dir.join("shaders"),
        ] {
            for (index, (name, digest)) in candidates.iter().enumerate() {
                if self.shaders[index].is_none() {
                    self.shaders[index] = verify_shader(&root.join(name), digest);
                }
            }
        }
    }

    pub(super) fn session_override(&mut self, key: &str, value: impl Into<Value>) {
        self.session.insert(key.to_owned(), value.into());
    }

    pub(super) fn reject_active_shader(&mut self, snapshot: &mut PlayerSnapshot) {
        if let Some(index) = shader_index(snapshot.active_video_enhancement) {
            let rejected = snapshot.active_video_enhancement;
            self.rejected_shaders[index] = true;
            snapshot
                .capabilities
                .available_enhancements
                .retain(|preset| *preset != rejected);
            snapshot.rejected_video_enhancement = Some(rejected);
            snapshot.video_enhancement = VideoEnhancement::Off;
            snapshot.active_video_enhancement = VideoEnhancement::Off;
        }
    }

    pub(super) fn apply_enhancement(&self, mpv: &MpvProperties<'_>, snapshot: &mut PlayerSnapshot) {
        let gpu = matches!(snapshot.current_vo.as_deref(), Some("gpu-next" | "gpu"));
        let built_in_sharpen = snapshot.current_vo.as_deref() == Some("gpu");
        if shader_index(snapshot.video_enhancement).is_some_and(|i| self.rejected_shaders[i]) {
            snapshot.rejected_video_enhancement = Some(snapshot.video_enhancement);
            snapshot.video_enhancement = VideoEnhancement::Off;
        }
        let paths = shader_index(snapshot.video_enhancement)
            .filter(|_| gpu)
            .and_then(|i| self.shaders[i].as_ref())
            .map(|shader| vec![shader.path.clone()])
            .unwrap_or_default();
        let requested = serde_json::json!(paths);
        let current = mpv
            .value("glsl-shaders")
            .unwrap_or_else(|| serde_json::json!([]));
        let applied = current == requested
            || unsafe {
                mpv.api
                    .set_property_string_array(mpv.handle, "glsl-shaders", &paths)
            }
            .is_ok();
        let cas = snapshot.video_enhancement == VideoEnhancement::Cas
            && built_in_sharpen
            && paths.is_empty();
        let sharpness: f64 = if cas { 0.35 } else { 0.0 };
        let current_sharpness = mpv.value("sharpen").and_then(|v| v.as_f64());
        let sharpen_available = current_sharpness.is_some_and(|v| (v - sharpness).abs() < 0.001)
            || mpv.set("sharpen", &sharpness.to_string());
        let shaders_active =
            applied && !paths.is_empty() && mpv.value("glsl-shaders").as_ref() == Some(&requested);
        let cas_active = cas
            && sharpen_available
            && mpv
                .value("sharpen")
                .and_then(|v| v.as_f64())
                .is_some_and(|v| (v - sharpness).abs() < 0.001);
        snapshot.active_video_enhancement = if cas_active || shaders_active {
            snapshot.video_enhancement
        } else {
            VideoEnhancement::Off
        };
        snapshot.capabilities.supports_gpu_shaders = gpu;
        let mut available = vec![VideoEnhancement::Off];
        if gpu {
            for preset in [
                VideoEnhancement::Cas,
                VideoEnhancement::Anime4kFast,
                VideoEnhancement::Anime4kHq,
            ] {
                let index = shader_index(preset).expect("known shader preset");
                let shader_available = self.shaders[index].is_some()
                    && !self.rejected_shaders[index]
                    && (preset != snapshot.video_enhancement || shaders_active);
                let can_sharpen = preset == VideoEnhancement::Cas
                    && !self.rejected_shaders[index]
                    && built_in_sharpen
                    && sharpen_available;
                if shader_available || can_sharpen {
                    available.push(preset);
                }
            }
        }
        snapshot.capabilities.available_enhancements = available;
    }

    pub fn update(&mut self, record: SettingRecord, force: bool) -> bool {
        let Some((rev, value)) = self.values.get_mut(&record.key) else {
            return false;
        };
        if record.rev < *rev {
            return false;
        }
        *rev = record.rev;
        *value = record.value;
        if force {
            self.session.remove(&record.key);
        }
        !self.session.contains_key(&record.key)
    }

    pub fn session_patch(&mut self, patch: BTreeMap<String, Value>) {
        self.session.extend(patch);
    }

    pub fn clear_session(&mut self) -> BTreeMap<String, Value> {
        std::mem::take(&mut self.session)
    }

    fn value(&self, key: &str) -> &Value {
        self.session.get(key).unwrap_or(&self.values[key].1)
    }

    fn primary_uses_bitmap(snapshot: &PlayerSnapshot) -> bool {
        let primary = snapshot.selected_tracks.primary_subtitle_id;
        snapshot
            .tracks
            .iter()
            .any(|t| t.kind == "subtitle" && Some(t.id) == primary && t.is_image)
    }

    pub(super) fn image_scale(&self, snapshot: &PlayerSnapshot) -> f64 {
        if Self::primary_uses_bitmap(snapshot) {
            self.value("subtitle.imageScale").as_f64().unwrap_or(1.0)
        } else {
            1.0
        }
    }

    pub(super) fn apply_all(
        &self,
        mpv: &MpvProperties<'_>,
        snapshot: &mut PlayerSnapshot,
        headless: bool,
    ) {
        for &key in KEYS {
            if !headless || !matches!(key, "audio.engine" | "player.hwdec") {
                self.apply(key, mpv, snapshot);
            }
        }
    }

    pub(super) fn apply(&self, key: &str, mpv: &MpvProperties<'_>, snapshot: &mut PlayerSnapshot) {
        let v = self.value(key);
        let str = v.as_str().unwrap_or_default();
        let num = v.as_f64().unwrap_or_default();
        let flag = v.as_bool().unwrap_or_default();
        let yes_no = if flag { "yes" } else { "no" };
        match key {
            "player.defaultVolume" => {
                mpv.number("volume", num);
                snapshot.volume = num as u8;
            }
            "player.demuxerCacheMb" => {
                let mb = v.as_u64().unwrap_or(256);
                mpv.set("demuxer-max-bytes", &format!("{mb}MiB"));
                mpv.set(
                    "demuxer-max-back-bytes",
                    &format!("{}MiB", (mb / 4).max(16)),
                );
            }
            "player.exactSeek" => {
                mpv.set("hr-seek", yes_no);
            }
            "player.hwdec" => {
                mpv.set(
                    "hwdec",
                    if str == "auto" {
                        "d3d11va,auto-safe"
                    } else {
                        str
                    },
                );
            }
            "audio.engine" => {
                if str == "wasapi_exclusive" {
                    mpv.set("ao", "wasapi");
                    mpv.set("audio-exclusive", "yes");
                } else {
                    mpv.set("audio-exclusive", "no");
                    mpv.set("ao", if str == "wasapi" { "wasapi" } else { "" });
                }
            }
            "controls.defaultRate" => {
                mpv.number("speed", num);
                snapshot.rate = num;
            }
            "subtitle.fontSize" => mpv.number("sub-font-size", (num * 1.5).round()),
            "subtitle.color" => {
                mpv.set("sub-color", &format!("#FF{}", str.trim_start_matches('#')));
            }
            "subtitle.strokeWidth" => mpv.number("sub-border-size", num * 1.5),
            "subtitle.bgOpacity" => {
                mpv.set(
                    "sub-back-color",
                    &format!("#{:02X}000000", (num * 255.0).round() as u8),
                );
            }
            "subtitle.positionY" => {
                mpv.set("sub-pos", &num.to_string());
            }
            "subtitle.imageScale" | "subtitle.useEmbeddedStyle" => {
                let embedded = self
                    .value("subtitle.useEmbeddedStyle")
                    .as_bool()
                    .unwrap_or(true);
                let text_override = if embedded { "no" } else { "force" };
                // mpv gates bitmap scaling on its ASS override flag. "scale"
                // enables the bitmap transform without overriding text styling.
                let primary_override = if embedded && Self::primary_uses_bitmap(snapshot) {
                    "scale"
                } else {
                    text_override
                };
                mpv.set("sub-ass-override", primary_override);
                mpv.set("secondary-sub-ass-override", text_override);
                mpv.number("sub-scale", self.image_scale(snapshot));
                mpv.number("secondary-sub-scale", 1.0);
            }
            "subtitle.hdrSubtitlePeakNits" => {
                mpv.set("sub-hdr-peak", &num.to_string());
            }
            "video.aspectMode" => {
                let mode: AspectMode = serde_json::from_value(v.clone()).unwrap_or_default();
                mpv.set(
                    "keepaspect",
                    if mode == AspectMode::Stretch {
                        "no"
                    } else {
                        "yes"
                    },
                );
                mpv.number("panscan", if mode == AspectMode::Fill { 1.0 } else { 0.0 });
                mpv.set(
                    "video-unscaled",
                    if mode == AspectMode::Original {
                        "yes"
                    } else {
                        "no"
                    },
                );
                mpv.set("video-aspect-override", "-1");
                snapshot.aspect_mode = mode;
            }
            "video.hdrMode" => {
                let mode: HdrMode = serde_json::from_value(v.clone()).unwrap_or_default();
                mpv.set(
                    "target-colorspace-hint",
                    if mode == HdrMode::SdrTonemap {
                        "no"
                    } else {
                        "yes"
                    },
                );
                mpv.set(
                    "target-trc",
                    if mode == HdrMode::ForceHdr {
                        "pq"
                    } else {
                        "auto"
                    },
                );
                mpv.set(
                    "target-prim",
                    if mode == HdrMode::ForceHdr {
                        "bt.2020"
                    } else {
                        "auto"
                    },
                );
                if mode != HdrMode::SdrTonemap {
                    mpv.set("hdr-compute-peak", "yes");
                }
                snapshot.hdr_mode = mode;
            }
            "video.sdrToHdr" => {
                let accepted = mpv.set("inverse-tone-mapping", yes_no);
                snapshot.sdr_to_hdr = flag;
                snapshot.capabilities.supports_inverse_tone_mapping =
                    accepted && snapshot.current_vo.as_deref() == Some("gpu-next");
            }
            "video.dynamicToneMapping" => {
                mpv.set("tone-mapping", str);
                snapshot.tone_mapping = str.to_string();
            }
            "video.enhancement" => {
                snapshot.rejected_video_enhancement = None;
                snapshot.video_enhancement = serde_json::from_value(v.clone()).unwrap_or_default();
                self.apply_enhancement(mpv, snapshot);
            }
            _ => {}
        }
    }

    pub fn automatic_tracks(
        &self,
        snapshot: &PlayerSnapshot,
        memory: Option<&TrackSelectionPatch>,
    ) -> TrackPatch {
        let empty = TrackSelectionPatch::default();
        let memory = memory.unwrap_or(&empty);
        let choose = |kind: &str,
                      key: &str,
                      stored: Option<&TrackSignature>,
                      exclude: Option<i64>,
                      text_only: bool| {
            if stored.is_some_and(TrackSignature::is_off) {
                return TrackChoice::Off;
            }
            let tracks = || {
                snapshot.tracks.iter().filter(|t| {
                    t.kind == kind && Some(t.id) != exclude && (!text_only || !t.is_image)
                })
            };
            if let Some(id) = stored
                .and_then(|signature| tracks().find(|t| signature_matches(signature, t)))
                .map(|t| t.id)
            {
                return TrackChoice::Id(id);
            }
            let wanted = self.value(key).as_str().unwrap_or_default();
            tracks()
                .filter_map(|track| language_score(wanted, track).map(|score| (score, track.id)))
                .max_by_key(|&(score, id)| (score, std::cmp::Reverse(id)))
                .map_or(TrackChoice::Unchanged, |(_, id)| TrackChoice::Id(id))
        };
        let audio = choose(
            "audio",
            "audio.preferredLang",
            memory.audio.as_ref(),
            None,
            false,
        );
        let primary = choose(
            "subtitle",
            "subtitle.preferredLang",
            memory.primary.as_ref(),
            None,
            false,
        );
        let primary_id = primary.resolve(snapshot.selected_tracks.primary_subtitle_id);
        let primary_text = primary_id.is_some_and(|id| {
            snapshot
                .tracks
                .iter()
                .any(|t| t.kind == "subtitle" && t.id == id && !t.is_image)
        });
        let secondary = if primary_text {
            choose(
                "subtitle",
                "subtitle.secondaryLang",
                memory.secondary.as_ref(),
                primary_id,
                true,
            )
        } else {
            TrackChoice::Off
        };
        TrackPatch {
            audio,
            primary,
            secondary,
        }
    }
}

fn base_language(lang: &str) -> &str {
    match lang.split('-').next().unwrap_or_default() {
        "chi" | "zho" | "chs" | "sc" | "cht" | "tc" | "cmn" => "zh",
        "eng" => "en",
        "jpn" => "ja",
        "kor" => "ko",
        "spa" => "es",
        "fra" | "fre" => "fr",
        "deu" | "ger" => "de",
        "por" => "pt",
        "rus" => "ru",
        "ita" => "it",
        "ara" => "ar",
        lang => lang,
    }
}

fn normalized(value: &str) -> String {
    value.trim().to_lowercase().replace('_', "-")
}

fn language_score(wanted: &str, track: &TrackInfo) -> Option<u8> {
    let wanted = normalized(wanted);
    let actual = normalized(track.lang.as_deref()?);
    if wanted.is_empty() || base_language(&wanted) != base_language(&actual) {
        return None;
    }
    let script = |lang: &str, title: &str| {
        if matches!(lang, "zh-cn" | "zh-sg" | "zh-hans" | "sc" | "chs")
            || title.contains('\u{7b80}')
            || title
                .split(|c: char| !c.is_alphanumeric())
                .any(|t| matches!(t, "sc" | "chs"))
        {
            return Some(false);
        }
        if matches!(lang, "zh-tw" | "zh-hk" | "zh-hant" | "tc" | "cht")
            || title.contains('\u{7e41}')
            || title
                .split(|c: char| !c.is_alphanumeric())
                .any(|t| matches!(t, "tc" | "cht"))
        {
            return Some(true);
        }
        None
    };
    if base_language(&wanted) == "zh" {
        if let Some(wanted_script) = script(&wanted, "") {
            let title = normalized(track.title.as_deref().unwrap_or_default());
            return match script(&actual, &title) {
                Some(actual_script) if actual_script == wanted_script => Some(3),
                Some(_) => None,
                None => Some(1),
            };
        }
    }
    Some(if wanted == actual { 3 } else { 1 })
}

fn signature_matches(signature: &TrackSignature, track: &TrackInfo) -> bool {
    let lang = |s: Option<&str>| s.map(normalized).filter(|s| !s.is_empty());
    let title = |s: Option<&str>| s.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    lang(signature.lang.as_deref()) == lang(track.lang.as_deref())
        && title(signature.title.as_deref()) == title(track.title.as_deref())
}

pub(super) struct MpvProperties<'a> {
    api: &'a MpvApi,
    handle: *mut MpvHandle,
}

impl<'a> MpvProperties<'a> {
    pub fn new(api: &'a MpvApi, handle: *mut MpvHandle) -> Self {
        Self { api, handle }
    }

    pub fn string(&self, name: &str) -> Option<String> {
        unsafe { self.api.get_property_string(self.handle, name) }
            .ok()
            .flatten()
    }

    pub fn value(&self, name: &str) -> Option<Value> {
        unsafe { self.api.get_property_node_json(self.handle, name) }
            .ok()
            .flatten()
    }

    pub fn set(&self, name: &str, value: &str) -> bool {
        match unsafe { self.api.set_property_string(self.handle, name, value) } {
            Ok(()) => true,
            Err(err) => {
                tracing::debug!(property = name, error = %err, "mpv property unavailable");
                false
            }
        }
    }

    pub fn number(&self, name: &str, value: f64) {
        if let Err(err) = unsafe { self.api.set_property_f64(self.handle, name, value) } {
            tracing::debug!(property = name, error = %err, "mpv property unavailable");
        }
    }
}

fn shader_index(preset: VideoEnhancement) -> Option<usize> {
    match preset {
        VideoEnhancement::Cas => Some(0),
        VideoEnhancement::Anime4kFast => Some(1),
        VideoEnhancement::Anime4kHq => Some(2),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(untagged)]
pub enum TrackChoice {
    #[default]
    Unchanged,
    Id(i64),
    Named(TrackChoiceName),
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackChoiceName {
    Off,
    Unchanged,
}

impl TrackChoice {
    #[allow(non_upper_case_globals)]
    pub const Off: Self = Self::Named(TrackChoiceName::Off);

    pub fn resolve(self, current: Option<i64>) -> Option<i64> {
        match self {
            Self::Id(id) => Some(id),
            Self::Named(TrackChoiceName::Off) => None,
            _ => current,
        }
    }

    pub fn changes(self) -> bool {
        matches!(self, Self::Id(_) | Self::Named(TrackChoiceName::Off))
    }
}

#[derive(Debug, Default)]
pub struct TrackPatch {
    pub audio: TrackChoice,
    pub primary: TrackChoice,
    pub secondary: TrackChoice,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SubtitleStylePatch {
    pub font_size: Option<u16>,
    pub color: Option<String>,
    pub stroke_width: Option<f64>,
    pub bg_opacity: Option<f64>,
    pub position_y: Option<u8>,
    pub image_scale: Option<f64>,
    pub use_embedded_style: Option<bool>,
    pub hdr_subtitle_peak_nits: Option<u16>,
}

fn canonical_patch(prefix: &str, patch: impl Serialize) -> AppResult<BTreeMap<String, Value>> {
    let patch = serde_json::to_value(patch)
        .map_err(|_| AppError::invalid_arg("Invalid player preference values"))?;
    patch
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, value)| !value.is_null())
        .map(|(name, value)| {
            let key = format!("{prefix}.{name}");
            let json = validate_setting_value(&key, value)?;
            let normalized = serde_json::from_str(&json)
                .map_err(|_| AppError::internal("Could not read the validated preference"))?;
            Ok((key, normalized))
        })
        .collect()
}

impl PlayerState {
    pub(super) async fn phase5_request<T: Send>(
        &self,
        build: impl FnOnce(oneshot::Sender<AppResult<T>>) -> ActorCommand + Send,
    ) -> AppResult<T> {
        let rt = self.get_runtime().ok_or_else(|| {
            AppError::non_retryable("player.notReady", "Player runtime unavailable")
        })?;
        rt.actor.client.request(build).await.map_err(|_| {
            AppError::non_retryable("player.controlFailed", "The player is unavailable")
        })?
    }

    pub fn apply_runtime_setting(&self, record: SettingRecord, force: bool) {
        if KEYS.contains(&record.key.as_str()) {
            if let Some(rt) = self.get_runtime() {
                let _ = rt
                    .actor
                    .client
                    .send(ActorCommand::ApplyRuntimePrefs { record, force });
            }
        }
    }

    pub(super) async fn snapshot_for_generation(
        &self,
        expected_gen: u64,
    ) -> AppResult<PlayerSnapshot> {
        let rt = self.get_runtime().ok_or_else(stale_generation)?;
        let snapshot = rt
            .actor
            .client
            .request(|reply| ActorCommand::GetSnapshot { reply })
            .await
            .map_err(|_| stale_generation())?;
        if snapshot.generation != expected_gen {
            return Err(stale_generation());
        }
        Ok(snapshot)
    }
}

pub(super) fn stale_generation() -> AppError {
    AppError::non_retryable("player.staleGeneration", "The playback generation changed")
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn player_set_tracks(
    window: WebviewWindow,
    state: State<'_, PlayerState>,
    coordinator: State<'_, PlaybackCoordinator>,
    db: State<'_, Db>,
    expected_gen: u64,
    audio_id: Option<TrackChoice>,
    primary_subtitle_id: Option<TrackChoice>,
    secondary_subtitle_id: Option<TrackChoice>,
) -> AppResult<PlayerSnapshot> {
    require_window_label(&window, &["player"], "player_set_tracks")?;
    let key = coordinator.track_key(expected_gen).await?;
    let patch = TrackPatch {
        audio: audio_id.unwrap_or_default(),
        primary: primary_subtitle_id.unwrap_or_default(),
        secondary: secondary_subtitle_id.unwrap_or_default(),
    };
    let (snapshot, remembered) = state
        .phase5_request(|reply| ActorCommand::SetTracks {
            expected_gen,
            patch,
            reply,
        })
        .await?;
    if let Some(key) = key {
        db.patch_track_selection(key, remembered).await?;
    }
    Ok(snapshot)
}

async fn set_delay(
    state: &PlayerState,
    coordinator: &PlaybackCoordinator,
    db: &Db,
    expected_gen: u64,
    delay: f64,
    audio: bool,
) -> AppResult<PlayerSnapshot> {
    if !delay.is_finite() {
        return Err(AppError::invalid_arg("Delay must be finite"));
    }
    let key = coordinator.track_key(expected_gen).await?;
    let limit = if audio { 10.0 } else { 30.0 };
    let delay = delay.clamp(-limit, limit);
    let snapshot = state
        .phase5_request(|reply| {
            if audio {
                ActorCommand::SetAudioDelay {
                    expected_gen,
                    delay,
                    reply,
                }
            } else {
                ActorCommand::SetSubDelay {
                    expected_gen,
                    delay,
                    reply,
                }
            }
        })
        .await?;
    if let Some(key) = key {
        let millis = Some((delay * 1000.0).round() as i64);
        db.patch_track_selection(
            key,
            TrackSelectionPatch {
                audio_delay_ms: if audio { millis } else { None },
                subtitle_delay_ms: if audio { None } else { millis },
                ..Default::default()
            },
        )
        .await?;
    }
    Ok(snapshot)
}

#[tauri::command]
pub async fn player_set_audio_delay(
    window: WebviewWindow,
    state: State<'_, PlayerState>,
    coordinator: State<'_, PlaybackCoordinator>,
    db: State<'_, Db>,
    expected_gen: u64,
    delay_sec: f64,
) -> AppResult<PlayerSnapshot> {
    require_window_label(&window, &["player"], "player_set_audio_delay")?;
    set_delay(&state, &coordinator, &db, expected_gen, delay_sec, true).await
}

#[tauri::command]
pub async fn player_set_sub_delay(
    window: WebviewWindow,
    state: State<'_, PlayerState>,
    coordinator: State<'_, PlaybackCoordinator>,
    db: State<'_, Db>,
    expected_gen: u64,
    delay_sec: f64,
) -> AppResult<PlayerSnapshot> {
    require_window_label(&window, &["player"], "player_set_sub_delay")?;
    set_delay(&state, &coordinator, &db, expected_gen, delay_sec, false).await
}

async fn apply_patch(
    app: &AppHandle,
    db: &Db,
    state: &PlayerState,
    expected_gen: u64,
    patch: BTreeMap<String, Value>,
    persist: bool,
    video: bool,
) -> AppResult<PlayerSnapshot> {
    let persisted = persist.then(|| {
        patch
            .iter()
            .map(|(key, value)| SetSettingRequest {
                key: key.clone(),
                value: value.clone(),
                expected_rev: None,
            })
            .collect::<Vec<_>>()
    });
    let snapshot = state
        .phase5_request(|reply| {
            if video {
                ActorCommand::SetVideoTuning {
                    expected_gen,
                    patch,
                    reply,
                }
            } else {
                ActorCommand::ApplySubtitleStyle {
                    expected_gen,
                    patch,
                    reply,
                }
            }
        })
        .await?;
    if let Some(items) = persisted.filter(|items| !items.is_empty()) {
        update_player_preferences(app, db, items).await?;
    }
    Ok(snapshot)
}

#[tauri::command]
pub async fn player_apply_subtitle_style(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    state: State<'_, PlayerState>,
    expected_gen: u64,
    style: SubtitleStylePatch,
    persist: Option<bool>,
) -> AppResult<PlayerSnapshot> {
    require_window_label(&window, &["player"], "player_apply_subtitle_style")?;
    let patch = canonical_patch("subtitle", style)?;
    apply_patch(
        &app,
        &db,
        &state,
        expected_gen,
        patch,
        persist.unwrap_or(false),
        false,
    )
    .await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn player_set_video_tuning(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    state: State<'_, PlayerState>,
    expected_gen: u64,
    aspect_mode: Option<AspectMode>,
    hdr_mode: Option<HdrMode>,
    sdr_to_hdr: Option<bool>,
    tone_mapping: Option<String>,
    enhancement: Option<VideoEnhancement>,
    persist: Option<bool>,
) -> AppResult<PlayerSnapshot> {
    require_window_label(&window, &["player"], "player_set_video_tuning")?;
    let patch = canonical_patch(
        "video",
        serde_json::json!({
            "aspectMode": aspect_mode, "hdrMode": hdr_mode, "sdrToHdr": sdr_to_hdr,
            "dynamicToneMapping": tone_mapping, "enhancement": enhancement,
        }),
    )?;
    apply_patch(
        &app,
        &db,
        &state,
        expected_gen,
        patch,
        persist.unwrap_or(false),
        true,
    )
    .await
}

#[tauri::command]
pub async fn player_capture_screenshot(
    window: WebviewWindow,
    db: State<'_, Db>,
    state: State<'_, PlayerState>,
    expected_gen: u64,
    mode: Option<ScreenshotMode>,
) -> AppResult<ScreenshotResultDto> {
    require_window_label(&window, &["player"], "player_capture_screenshot")?;
    let data_dir = db.data_dir().to_path_buf();
    state
        .phase5_request(|reply| ActorCommand::Screenshot {
            expected_gen,
            data_dir,
            mode: mode.unwrap_or_default(),
            reply,
        })
        .await
}
