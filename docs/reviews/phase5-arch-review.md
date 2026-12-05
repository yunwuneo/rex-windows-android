# Phase 5 编码前架构评审与后端契约：1:1 播放器体验、片段跳过、弹幕层与 Windows 打包验收

**结论：有条件通过（Conditional Approve）。** Phase 5 的全部目标（`mpv-actor` 全功能扩展、双图形字幕冲突拦截、受控截图与本地字幕/弹幕导入、富会话上下文与换源无损回退、多源片段跳过引擎、时间轴缩略图预览、高帧率弹幕 Canvas、起播 HUD 与原创像素恐龙动画、8 项可录制快捷键联动、Windows NSIS/MSI 安装包验收）均可在严守 Phase 0–4 安全隔离与零明文凭据防线的前提下完整落地。开工前必须锁定 **§0 中的 10 项前置架构定案（P5-B1 ~ P5-B10）**，并在实现完成后逐项通过 **§8 的硬约束放行门槛**。

本次为只读架构评审，仅产出本评审文档，未修改任何 `src/` 或 `src-tauri/` 代码。评审依据包括 [ARCHITECTURE.md](../ARCHITECTURE.md)、[03-ui-ux-and-player.md](../specs/03-ui-ux-and-player.md)、[01-drivemby-and-sources.md](../specs/01-drivemby-and-sources.md)、[02-rexscript-runtime.md](../specs/02-rexscript-runtime.md)、[phase0-arch-review.md](./phase0-arch-review.md)、[phase1-arch-review.md](./phase1-arch-review.md)、[phase3-arch-review.md](./phase3-arch-review.md)、[phase4-arch-review.md](./phase4-arch-review.md)，以及当前后端与前端实现（`player/*`、`skip/mod.rs`、`storage/*`、`rexscript/*`、`drivemby/*`、`workspace/*`、`capabilities/*.json`、`tauri.conf.json`、`Cargo.toml`、`src/pages/PlayerWindow.tsx`、`src/types/player.ts`、`src/types/phase4.ts`）。

---

## 0. 开工前必须锁定的 10 项核心定案（P5-B1 ~ P5-B10）

| # | 定案 | 原因与风险规避 |
|---|---|---|
| **P5-B1** | **`mpv-actor` 增量契约与真实能力读回**：补齐 `MediaSpec`/`PlayerSnapshot`/`TrackInfo` 缺失字段（容器、帧率 `fps`、采样率、声道布局、音字延迟、画面比例、HDR/色调映射/增强实测状态、`cacheSpeedKbps`、`demuxerCacheBytes`）；**修复既有 `update_track_list` 主/副字幕槽位反转缺陷**（改为直接观察 `aid`/`sid`/`secondary-sid` 与 `main-selection`）；HDR 字幕亮度严格使用 `sub-hdr-peak`（严禁改写 `target-peak`）；`subtitle.imageScale` 仅缩放图形字幕，避免连带放大文本字幕；画质增强仅接受 4 项枚举并受控加载内置着色器。 | 现有 [actor.rs:1144](../../src-tauri/src/player/actor.rs#L1144) 按轨道数组顺序填 `primary`/`secondary`，当主字幕 ID 大于副字幕 ID 时会错位；现有 [actor.rs:1334](../../src-tauri/src/player/actor.rs#L1334) 将 `fps` 硬编码为 `None`；误用 `target-peak` 会压暗整帧 HDR 视频；自由传入 `vf`/`glsl-shaders` 路径存在任意文件读取与命令注入风险。 |
| **P5-B2** | **双图形字幕冲突拦截 + 截图/外挂字幕零路径入参**：Rust 按编解码器/扩展名判定 `TrackInfo.isImage`，禁止同时启用双图形字幕或将图形字幕作为 `secondary-sid`（libmpv 副字幕不支持图形位图独立排布）；`player_capture_screenshot` 仅由 Rust 生成 `%USERPROFILE%\Pictures\Rex`（回退 `%LOCALAPPDATA%\...\screenshots`）受控文件名；`player_pick_and_add_subtitle` 仅由 Rust Win32 `IFileOpenDialog` 挑文件、校验扩展名/体积/非重解析点，并以 Rust 专有（不实现 `Deserialize`）的 `MediaOrigin::UserExternalSubtitle` 注入 `sub-add`，弹窗关闭后二次核验 `expectedGen`。 | 彻底杜绝 `player` 覆层向后端注入任意 OS 路径或 UNC 路径（防 NTLM 哈希泄露、防任意写盘覆盖），并避免换集期间误把外挂字幕挂到新剧集。 |
| **P5-B3** | **`PlaybackCoordinator` 富会话上下文 + 换源自动回退 + 选集授权边界**：为每个活跃代次维护 `PlaybackSessionContext`（含 `tmdbId`/`imdbId`/季集列表/当前片源列表/备用线路/缩略图能力）；`player_switch_source` 保留当前进度并在**换源失败（含 `loadfile` 后首帧前 `END_FILE(ERROR)`）时自动单次回退至原线路**；`player_switch_episode` 与 `player_list_season_episodes` 仅允许在当前已授权剧集的季集白名单内切换；新增 `player_retry_current` 消除 `player` 对 `main` 窗口存活的重试依赖。 | 保障「换源失败不毁当前播放会话」，同时阻止 `player` 窗口越权枚举其他媒体库、剧集或凭据，且严格保持旧代次 `Ended → DB → Stopped` 先于新代次 `Playing` 的串行不变量。 |
| **P5-B4** | **`capabilities/player.json` 最小权限 + 受控 `player_update_preference` 白名单**：**严禁向 `player` 开放 `settings_set`、`settings_set_batch` 或 `rexscript_list_modules`**；仅新增受控 `player_update_preference`（编译期 `PLAYER_WRITABLE_SETTING_KEYS` 白名单，只放行非敏感播放/弹幕/字幕/音画键，明确排除 `proxy.*`/`smbDirectUncFallback`/`cache.*`/`sync.*`/`controls.shortcuts`/`aiSubtitle.*`/`audio.engine`/`player.hwdec`/`interface.*`）与最小化 `player_list_media_modules({ capability })`（只回 `{ installId, widgetId, title, version }`）。 | 既满足播放器抽屉“设为默认偏好”与发现弹幕/字幕插件的闭环需求（补齐 Phase 3 `player.json` 缺少模块发现入口的缺口），又完整守住 P4-B2/P4-B3 最小权限红线。 |
| **P5-B5** | **SQLite 演进：`rex.db` v4 → v5 纯 DDL 迁移，`cache.db` v3 → v4 原地无损升级**：演化既有 `rex.db::skip_segments`（保留 v1–v4 全部行，扩展 `kind` 覆盖 `intro/credits/recap/preview/clips/custom`，新增 `episode`、`source='manual'` 与索引）与 `track_selections`（补齐 `audio_delay_ms`），明确定义 `fromEnd` 锚点区间公式以兼容 `CHECK(start_ticks >= 0 AND end_ticks > start_ticks)`；`cache.db` 原地新增 `skip_provider_cache` 并纳入 `CacheCategory::MediaMetadata` 清理范围（`rex.db::skip_segments` 归入永久禁区）。 | 避免新建冗余 `media_segments` 表造成与既有 `skip_segments` 割裂；保证 `v0→v5` 与 `v4→v5` 的 `sqlite_schema` 完全一致并触发 `rex.db.bak-v4` 备份；确保缓存清理永不误删用户手动跳过标记。 |
| **P5-B6** | **片段跳过多源聚合与 `(generation, mediaKey, segmentId)` 去重状态机**：严格遵循 `player.skipSourcesOrder` / `player.skipSourcesEnabled` 聚合 `manual`、`emby`（`/MediaSegments` + 章节启发）、`theintrodb`、`introdb`、`publicmetadb`；异步后台加载、绑定代次 `CancellationToken`、不阻塞起播；第三方跳过库全部经由 `RexNetService`（HTTPS、`.no_proxy()`、DNS-pinned SSRF 守卫、4s 超时、256 KiB 上限、零 Drivemby 凭据）；前端/Rust 共享确定性去重状态机，精准落实 `skipAutoNotice` 与 `skipKeepManualAfterCancel`。 | 阻断第三方跳过源 SSRF、慢响应拖死起播与同区间死循环连跳，并统一 `credits/outro` 与 `clips/recap/preview` 枚举口径。 |
| **P5-B7** | **时间轴缩略图预览走 token-free `rex-img://` 与无错降级**：扩展 `rex-img://` 支持 `Chapter` 图与 `rex-img://localhost/trickplay/{cid}/{iid}/{width}/{tileIndex}?msid=...`（复用 `DrivembySession` 同源鉴权 + 匿名重定向 + `image_cache` + `nosniff`）；优先级固定为「服务端 Trickplay 雪碧图 → 服务端章节图 → 纯时间戳气泡」；**禁止对云盘/远程流启动第二路 `ffmpeg`/`mpv` 抽帧**；换代立即取消旧加载，单代次连续 2 次 404 自动降级防请求风暴。 | 严格维持 Phase 1 B8（WebView DOM 零令牌）与云盘防限流防线，且缺失缩略图时交互零报错。 |
| **P5-B8** | **弹幕上下文补强 + 本地 XML/JSON 安全导入 + 高帧率 Canvas 零空转**：扩充 `ActiveMediaContext` 使 `rexscript_search_danmu` / `rexscript_list_subtitles` 自动注入 `tmdbId/type/seriesName/season/episode/premiereDate`（保持 `__REX_DANMU_SERVER__` 复合 ID 绑定留在 Rust）；新增 `player_import_local_danmu`（Win32 对话框、`<= 16 MiB`、零 DTD/XXE 解析器、最多 50,000 条、**自动将 Bilibili XML `p[3]` 颜色归一化至 Dandanplay 规范 `p[2]` 颜色**）；Canvas 在关闭/暂停/最小化时彻底停止 `rAF`（0% 空载 CPU）。 | 规避 Bilibili XML 与 Dandanplay `p` 字段列索引错位导致的弹幕颜色全黑/深蓝缺陷，阻断 XML XXE 与超大文件 OOM，满足 Phase 0 §4 D 性能基线。 |
| **P5-B9** | **1:1 播放器体验定案（左上角 HUD、原创像素恐龙、8 项快捷键、长按倍速与窗口几何）**：统一锁定起播规格 HUD 位于**左上角**（每代次首帧单次触发，自动续链 `relink` 静默不重播）；原创高 DPI Canvas 分层像素恐龙缓冲动画（`>300ms` 出现、`120ms` 退场，尊重 `startupLoadingAnimation` 与 `reducedMotion`）；8 项快捷键与 `controls.shortcuts` 规范化完全同构，输入/IME/时间轴聚焦自动让渡，长按 `→` 临时 `longPressRate` 与持久倍速分离；`RexVideoHost` 接入 `window_states('player')` 多屏 `rcWork` 钳位。 | 消除 Phase 0 E2 遗留的 HUD 方位歧义，保证中文输入法与抽屉输入无快捷键抢占，保证播放器窗口跨屏/重启几何可靠。 |
| **P5-B10** | **Windows 安装包与发布基线（NSIS + MSI + CSP + LongPath + 许可合规）**：补全 `tauri.conf.json` 的 `bundle.windows`（`targets: ["nsis", "msi"]`、NSIS `currentUser` + `lzma` 压缩 123MB `libmpv-2.dll` + 中英语言、`downloadBootstrapper` WebView2 策略）、生产 CSP（放行 `rex-img:`/`blob:`/`data:`，禁远程脚本）、`build.rs` 显式声明 `<longPathAware>true</longPathAware>`、核验多分辨率 `icon.ico` 与 `libmpv` GPL/LGPL 许可声明，并完成脱离 `CARGO_MANIFEST_DIR` 及含中文路径的真实安装包烟测。 | 防止打包产物丢失 `libmpv-2.dll` 或体积膨胀超 130MB，闭合长路径与安装目录非 ASCII 风险，明确公开发布前 GPL/LGPL 法律门槛。 |

---

## 1. 播放器扩展能力与 `mpv-actor` 契约

### 1.1 `PlayerSnapshot`、`MediaSpec`、`TrackInfo` 与 `PlayerEvent` 增量扩展

保持现有 camelCase 字段完全向后兼容，在 [player/mod.rs](../../src-tauri/src/player/mod.rs) 与 [src/types/player.ts](../../src/types/player.ts) 做如下增量扩展（所有 64 位字节数继续使用 [error.rs](../../src-tauri/src/error.rs#L116) 的 `Bytes` 十进制字符串 newtype）：

#### Rust 核心数据结构增量

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AspectMode {
    #[default]
    Fit,
    Fill,
    Stretch,
    Original,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HdrMode {
    #[default]
    Auto,
    ForceHdr,
    SdrTonemap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoEnhancement {
    #[default]
    Off,
    Cas,
    Anime4kFast,
    Anime4kHq,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LoadReason {
    #[default]
    Initial,
    EpisodeSwitch,
    SourceSwitch,
    Relink,
}

/// Real measured backend capability telemetry (NEVER mirrors desired config blindly).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerCapabilities {
    pub supports_gpu_shaders: bool,       // true iff current-vo in {"gpu-next", "gpu"}
    pub supports_hdr_hint: bool,          // true iff vo supports target-colorspace-hint
    pub hdr_output_active: bool,          // true iff video-target-params.gamma in {"pq", "hlg"}
    pub supports_inverse_tone_mapping: bool,
    pub supports_secondary_sub: bool,     // true for text secondary subtitles
    pub audio_exclusive_active: bool,     // measured audio-exclusive state
    pub current_ao: Option<String>,       // measured `current-ao` (e.g. "wasapi")
    pub available_enhancements: Vec<VideoEnhancement>, // e.g. [Off, Cas, ...] based on VO & bundled shaders
}

/// Subtitle conflict descriptor surfaced when dual-image / bitmap-secondary selection is attempted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtitleConflictInfo {
    /// `"dual_image_overlap"` | `"secondary_image_unsupported"`
    pub kind: String,
    pub primary_track_id: i64,
    pub secondary_track_id: i64,
    pub primary_codec: Option<String>,
    pub secondary_codec: Option<String>,
}

/// Incremental fields on `MediaSpec` (keep all existing Phase 0 fields intact):
pub struct MediaSpec {
    // --- Existing Phase 0 fields ---
    pub resolution_label: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub dynamic_range: Option<String>,
    pub dolby_vision_profile: Option<String>,
    pub video_codec: Option<String>,
    pub bit_depth: Option<u8>,
    pub fps: Option<f64>,                   // FIXED: populated from `container-fps` / `estimated-vf-fps`
    pub bitrate_kbps: Option<u32>,
    pub audio_codec: Option<String>,
    pub audio_channels: Option<String>,
    pub is_atmos: bool,
    pub hwdec: Option<String>,
    // --- Phase 5 incremental fields ---
    pub container: Option<String>,          // normalized `file-format` ("MKV", "MP4", "TS", "HLS", ...)
    pub pixel_format: Option<String>,       // `hw-pixelformat` or `pixelformat`
    pub color_primaries: Option<String>,    // source `video-params.primaries`
    pub color_transfer: Option<String>,     // source `video-params.gamma`
    pub target_transfer: Option<String>,    // measured `video-target-params.gamma`
    pub hdr_output_active: bool,            // measured `target_transfer` in {"pq", "hlg"}
    pub tone_mapping_active: Option<String>,// effective tone-mapping algorithm when mapping HDR->SDR
    pub audio_sample_rate: Option<u32>,     // Hz from `audio-params.samplerate` or track `demux-samplerate`
    pub audio_channel_layout: Option<String>,// full layout e.g. "5.1(side)", "stereo"
    pub audio_bitrate_kbps: Option<u32>,    // from `audio-bitrate`
}

/// Incremental fields on `TrackInfo`:
pub struct TrackInfo {
    // --- Existing ---
    pub id: i64,
    pub kind: String,                       // "video" | "audio" | "subtitle"
    pub title: Option<String>,
    pub lang: Option<String>,
    pub codec: Option<String>,
    pub channels: Option<String>,
    pub is_default: bool,
    pub is_external: bool,
    // --- Phase 5 ---
    pub is_forced: bool,                    // `track-list[].forced`
    pub is_image: bool,                     // true for PGS/DVDSub/DVBSub/VobSub/XSUB bitmap subtitles
    pub sample_rate: Option<u32>,           // audio `demux-samplerate`
}

/// Incremental fields on `PlayerSnapshot` (keep all existing Phase 0 fields intact):
pub struct PlayerSnapshot {
    // ... existing fields ...
    pub load_reason: LoadReason,
    pub suppress_startup_feedback: bool,    // true on silent `Relink`
    pub audio_delay_sec: f64,               // observed `audio-delay` (-10.0..=10.0)
    pub sub_delay_sec: f64,                 // observed `sub-delay` (-30.0..=30.0)
    pub aspect_mode: AspectMode,
    pub hdr_mode: HdrMode,
    pub sdr_to_hdr: bool,
    pub tone_mapping: String,               // "auto"|"bt.2446a"|"spline"|"reinhard"|"hable"|"clip"
    pub video_enhancement: VideoEnhancement,// requested preset
    pub active_video_enhancement: VideoEnhancement, // actual active preset after VO/shader check
    pub cache_speed_kbps: Option<u32>,      // measured `cache-speed` / 1024 (KB/s)
    pub demuxer_cache_bytes: Option<crate::error::Bytes>, // `demuxer-cache-state.fw-bytes` (B4 string)
    pub capabilities: PlayerCapabilities,
    pub subtitle_conflict: Option<SubtitleConflictInfo>,
}
```

- **`PlayerEvent::Tick` 增量字段**：补充 `cache_speed_kbps: Option<u32>`（≤12Hz 随心跳同步给缓冲提示与信息抽屉，避免因 `cache-speed` 高频抖动触发重型 `Snapshot` 推送）。
- **新增 libmpv 观察属性（`actor.rs`）**：
  - `PROP_AID` (`"aid"`, `STRING`)、`PROP_SID` (`"sid"`, `STRING`)、`PROP_SECONDARY_SID` (`"secondary-sid"`, `STRING`) — **彻底修复主/副字幕槽位识别**：解析 `"no"`→`None`、数字→`Some(id)`，并与 `track-list[].main-selection` 交叉校验，杜绝主字幕 ID > 副字幕 ID 时发生反转。
  - `PROP_AUDIO_DELAY` (`"audio-delay"`, `DOUBLE`)、`PROP_SUB_DELAY` (`"sub-delay"`, `DOUBLE`)
  - `PROP_FILE_FORMAT` (`"file-format"`, `STRING`)、`PROP_CONTAINER_FPS` (`"container-fps"`, `DOUBLE`)
  - `PROP_AUDIO_BITRATE` (`"audio-bitrate"`, `DOUBLE`)、`PROP_CACHE_SPEED` (`"cache-speed"`, `INT64` — 注意高抖动仅标记 `tick_dirty = true`，不触发立即 `Snapshot`)
  - `PROP_CURRENT_AO` (`"current-ao"`, `STRING`)

### 1.2 图形字幕判定与双图形字幕冲突规则（P5-B2）

在 `actor.rs` 中固化纯函数 `is_image_subtitle_codec(codec: Option<&str>, external_path: Option<&str>) -> bool`：
- 命中以下编解码器（忽略大小写）一律判为 `is_image = true`：
  `hdmv_pgs_subtitle`、`pgssub`、`pgs`、`dvd_subtitle`、`dvdsub`、`vobsub`、`dvb_subtitle`、`dvbsub`、`xsub`、`hdmv_pgs`。
- 若编解码器暂未知且为外挂字幕，扩展名为 `.sup`（蓝光 PGS）或 `.idx`（VobSub）判为 `is_image = true`；纯文本 `.srt/.ass/.ssa/.vtt` 为 `false`（`.sub` 若为 MicroDVD 文本由 mpv `codec` 上报 `subrip`/`microdvd` 纠偏为 `false`，若为 VobSub 则 mpv 上报 `dvd_subtitle` 判为 `true`）。
- **冲突裁决规则**：
  1. 当用户调用 `player_set_tracks` 同时指定主字幕与副字幕时：
     - 若 `primary.is_image && secondary.is_image`：拒绝写入 `secondary-sid`，返回 `AppError { code: "player.dualImageSubConflict", details: { primaryId, secondaryId, primaryCodec, secondaryCodec } }`，同时在 `PlayerSnapshot.subtitle_conflict` 记录冲突状态供 UI 展示「无法同时定位双图形字幕，是否改为设为主字幕？」。
     - 若 `!primary.is_image && secondary.is_image`：libmpv 的 `secondary-sid` 仅支持文本/ASS 副字幕，同样拒绝写入并返回 `player.secondaryImageSubUnsupported`，引导用户将其设为主字幕或改选文本副字幕。
  2. 当用户将**主字幕**切换为图形字幕，且当前已存在一个图形副字幕（或反之）时：先自动关闭不兼容的 `secondary-sid = "no"`，并置位 `subtitle_conflict` 提示用户已自动清除冲突副字幕。
  3. 自动选轨逻辑（见 §1.5）仅在候选主/副字幕均为 `!is_image` 时自动启用 `secondary-sid`。

### 1.3 新增 `mpv-actor` 命令清单与精确属性映射

所有命令均为 **`async fn`**，进入 `mpv-actor` 单所有者线程后执行，带 `expectedGen` 代次校验（不匹配直接返回 `player.staleGeneration` 或静默丢弃过期控制）：

| Tauri Command（`player` 窗口） | `ActorCommand` 变体 | 核心入参 & 校验 | libmpv 操作与契约 |
|---|---|---|---|
| `player_set_tracks` | `SetTracks` | `{ expectedGen, audioId?, primarySubtitleId?, secondarySubtitleId? }`（三态：`unchanged` / `off` / `id(i64)`） | 校验轨道存在且 `kind` 匹配；执行 §1.2 双图形冲突检查；写 `aid` / `sid` / `secondary-sid`；若为 Drivemby 条目，**按 `(lang, title)` 持久化至 `rex.db::track_selections`**（绝不存原始 mpv track ID）。 |
| `player_set_audio_delay` | `SetAudioDelay` | `{ expectedGen, delaySec: f64 }`（有限数，钳位 `-10.0..=10.0`） | `set_property_f64("audio-delay", clamped)`；同步写入 `track_selections.audio_delay_ms`。 |
| `player_set_sub_delay` | `SetSubDelay` | `{ expectedGen, delaySec: f64 }`（有限数，钳位 `-30.0..=30.0`） | `set_property_f64("sub-delay", clamped)`；同步写入 `track_selections.subtitle_delay_ms`。 |
| `player_apply_subtitle_style` | `ApplySubtitleStyle` | `{ expectedGen, style: SubtitleStylePatch, persist?: bool }`（会话临时覆盖，若 `persist=true` 同步经 `player_update_preference` 落库） | 映射规则见下表；所有数值复用 `storage::validate_setting_value` 同口径钳位。 |
| `player_set_video_tuning` | `SetVideoTuning` | `{ expectedGen, aspectMode?, hdrMode?, sdrToHdr?, toneMapping?, enhancement?, persist?: bool }` | 映射规则见下表；设置后立即读回 `video-target-params`/`current-vo`/`hwdec-current` 刷新 `PlayerCapabilities`。 |
| `player_capture_screenshot` | `Screenshot` | `{ expectedGen, mode?: "subtitles" \| "video" }`（**禁止传路径！**） | 要求 `file_loaded_for_gen && vo_configured`；Rust 生成受控 PNG 路径并调用 `command(["screenshot-to-file", abs_path, mode])`；返回 `{ fileName, folderLabel, width, height, positionSec }`。 |
| `player_pick_and_add_subtitle` | `AddSubtitle`（复用） | `{ expectedGen }`（**禁止传路径！**） | Rust STA 线程弹 Win32 `IFileOpenDialog`（见 §1.4）→ 校验扩展名/体积/非重解析点 → **二次校验 `expectedGen`** → 以 `MediaOrigin::UserExternalSubtitle` 调用 `sub-add <path> select`。 |

#### 字幕样式与音画调校的 libmpv 精确属性映射表

| 配置项 | 输入范围 / 枚举 | libmpv 精确属性映射 | 平台与边界说明 |
|---|---|---|---|
| `subtitle.fontSize` | `u16` (`12..=72`, 默认 `36`) | `sub-font-size = (fontSize as f64 * 1.5).round()`（即 `18..=108`，默认 `54` 对齐 mpv 标准 `55`） | 仅作用于文本/ASS 字幕。 |
| `subtitle.color` | `#RRGGBB` | `sub-color = "#FF{RRGGBB}"` | 严格 7 字符十六进制校验。 |
| `subtitle.strokeWidth` | `f64` (`0.0..=6.0`, 默认 `1.5`) | `sub-border-size = strokeWidth * 1.5`（默认 `2.25`） | `0.0` 关闭描边。 |
| `subtitle.bgOpacity` | `f64` (`0.0..=1.0`, 默认 `0.45`) | `sub-back-color = "#{AA:02X}000000"`（`AA = round(bgOpacity * 255)`） | `0.0` 时写 `#00000000` 全透明底。 |
| `subtitle.positionY` | `u8` (`0..=100`, 默认 `90`) | `sub-pos = positionY as i64` | `0` 顶部，`100` 底部。 |
| `subtitle.imageScale` | `f64` (`0.5..=2.0`, 默认 `1.0`) | 主字幕为 `is_image` 时设 `sub-scale = imageScale`；主字幕为文本时保持 `sub-scale = 1.0` | **关键隔离**：防止 `sub-scale` 二次乘算 `sub-font-size` 导致文本字幕失控放大；切轨时由 actor 自动重算。 |
| `subtitle.useEmbeddedStyle` | `bool`（默认 `true`） | `sub-ass-override = if true { "no" } else { "force" }` | `false` 时强制覆盖 ASS 内嵌字体/颜色/位置。 |
| `subtitle.hdrSubtitlePeakNits` | `u16` (`100..=1000`, 默认 `203`) | `sub-hdr-peak = nits.to_string()` | **严禁改写 `target-peak`**；若低版本 VO 拒绝 `sub-hdr-peak`，记录 debug 日志并继续，不中断其他样式应用。 |
| `video.aspectMode` | `fit` / `fill` / `stretch` / `original` | `fit`: `keepaspect=yes, panscan=0.0, video-unscaled=no, video-aspect-override=-1`<br>`fill`: `keepaspect=yes, panscan=1.0, video-unscaled=no, video-aspect-override=-1`<br>`stretch`: `keepaspect=no, panscan=0.0, video-unscaled=no, video-aspect-override=-1`<br>`original`: `keepaspect=yes, panscan=0.0, video-unscaled=yes, video-aspect-override=-1` | 切模式立即触发重排，无需重新加载文件。 |
| `video.hdrMode` | `auto` / `force_hdr` / `sdr_tonemap` | `auto`: `target-colorspace-hint=yes, target-trc=auto, target-prim=auto, hdr-compute-peak=yes`<br>`force_hdr`: `target-colorspace-hint=yes, target-trc=pq, target-prim=bt.2020, hdr-compute-peak=yes`<br>`sdr_tonemap`: `target-colorspace-hint=no, target-trc=auto, target-prim=auto` | 实际是否 HDR 输出以读回 `video-target-params.gamma` 为唯一事实源。 |
| `video.sdrToHdr` | `bool` | `inverse-tone-mapping = if true { "yes" } else { "no" }` | 仅 `vo=gpu-next` 且 HDR 输出时生效；mpv 返回错误时设 `capabilities.supports_inverse_tone_mapping = false` 并优雅降级。 |
| `video.dynamicToneMapping` | `auto` / `bt.2446a` / `spline` / `reinhard` / `hable` / `clip` | `tone-mapping = mode` | 仅在 HDR→SDR 色调映射激活时上报 `mediaSpec.toneMappingActive`。 |
| `video.enhancement` | `off` / `cas` / `anime4k_fast` / `anime4k_hq` | `off`: `glsl-shaders=[]`, `sharpen=0.0`<br>`cas`: 若存在受控 `resources/shaders/cas.glsl` 则挂入，否则退化为 `vo=gpu-next` 内建 `sharpen=0.35`<br>`anime4k_fast` / `anime4k_hq`: 仅加载经 SHA-256 校验的 `resources/shaders/anime4k-*.glsl`（`set_property_string_array("glsl-shaders", &paths)`） | 仅 `current-vo` 为 `gpu-next`/`gpu` 时启用；着色器文件未打包或加载失败时回退 `active_video_enhancement = Off` 并在 `capabilities.available_enhancements` 中剔除，严禁静默谎报生效。 |

### 1.4 受控截图目录与本地外挂字幕安全路径（P5-B2）

1. **截图（`player_capture_screenshot`）**：
   - 目标目录解析：优先通过 Win32 `SHGetKnownFolderPath(&FOLDERID_Pictures, ...)` 得到 `%USERPROFILE%\Pictures\Rex`；失败时回退 `db.data_dir().join("screenshots")`（即 `%LOCALAPPDATA%\com.rex.windows\screenshots`）。
   - 安全校验：检查目标目录及父节点非符号链接/重解析点（`FILE_ATTRIBUTE_REPARSE_POINT`），随后 `create_dir_all`。
   - 文件名格式：`Rex_{safe_title}_{YYYYMMDD_HHMMSS}_{pos_sec}s_{rand4}.png`（标题仅保留字母/数字/CJK/空格/连字符并截断 ≤ 40 字符，过滤 `\/:*?"<>|`、控制符及 Windows DOS 设备名）。
   - 返回 DTO：`ScreenshotResultDto { file_name: String, folder_label: String, width: Option<u32>, height: Option<u32>, position_sec: f64 }`（不暴露敏感系统路径，若需打开目录可后续由用户通过资源管理器前往 `图片\Rex`）。
2. **外挂字幕导入（`player_pick_and_add_subtitle`）**：
   - 在独立阻塞线程初始化 `COINIT_APARTMENTTHREADED` 调用 Win32 `IFileOpenDialog`（复用 [workspace/environments.rs:766](../../src-tauri/src/workspace/environments.rs#L766) 范式），标志 `FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST`，过滤器 `*.srt;*.ass;*.ssa;*.vtt;*.sub;*.sup`。
   - **置顶/全屏焦点兼容**：若宿主当前为 `topmost` 或 `fullscreen`，弹对话框前临时撤销 `HWND_TOPMOST`（若全屏则自动退出或确保对话框置前），弹窗关闭后恢复原状态，防止模态对话框被覆层压住导致假死。
   - **严格文件校验**：
     - `Path::components()` 首段必为 `Prefix::Disk` / `Prefix::VerbatimDisk`（拒绝 UNC / `\\.\` / `\??\`）。
     - 拒绝 `FILE_ATTRIBUTE_REPARSE_POINT` / symlink，必须为常规文件。
     - 扩展名白名单：`srt | ass | ssa | vtt`（体积 `1 B ..= 20 MiB`）或 `sub | sup`（体积 `1 B ..= 64 MiB`）。
   - **新增 Rust 专有 `MediaOrigin` 变体**（`actor.rs`，**不实现 `Deserialize`**）：
     ```rust
     MediaOrigin::UserExternalSubtitle {
         canonical_path: std::path::PathBuf,
     }
     ```
     `validate_media_target` 仅放行与 `canonical_path` 经 `fs::canonicalize()` 完全一致、非重解析点且扩展名在白名单内的常规文件。
   - 弹窗返回后必须再次调用 `coordinator.active_session_context(expected_gen)` 校验代次未变，再经 `player_state.add_subtitle_coordinated(...)` 执行 `sub-add`。

### 1.5 用户偏好实时同步与自动选轨算法

1. **`PlayerRuntimePrefs` 水合与实时推送**：
   - 在 `MpvActorHandle::spawn` 时从 `Db` 预读当前全部播放器可读设置构成 `PlayerRuntimePrefs`，在 `mpv_initialize` 后立即应用：
     - `player.defaultVolume` → 初始 `volume`（替代当前硬编码 `80.0`）
     - `player.demuxerCacheMb` → `demuxer-max-bytes = "{mb}MiB"`、`demuxer-max-back-bytes = "{(mb / 4).max(16)}MiB"`
     - `player.exactSeek` → `hr-seek = "yes" | "no"`
     - `player.hwdec` → `hwdec = "d3d11va,auto-safe" | "d3d11va" | "no"`
     - `audio.engine` → `ao = "wasapi" | ""`, `audio-exclusive = "yes" | "no"`（若独占打开失败，自动回退共享模式并上报 `capabilities.audio_exclusive_active = false`）
     - `video.*`、`subtitle.*`、`controls.defaultRate`
   - 在 [storage/mod.rs:1204](../../src-tauri/src/storage/mod.rs#L1204) `emit_setting_changed` 中增加钩子：若变更键属于播放器运行时偏好，异步投递 `ActorCommand::ApplyRuntimePrefs`（不覆盖当前会话中用户已手动临时覆盖的项，除非该变更明确来自 `player_update_preference` 的当前会话写回）。
2. **切源/启播自动选轨优先级（在 `FileLoaded` 读取 `track-list` 后每代次执行一次）**：
   1. **单媒体历史记忆（`rex.db::track_selections`）**：
      - 先查精确 `(catalog_id, item_id, media_source_id)`；若换源后无精确匹配，回退查同 `(catalog_id, item_id)` 最近修改的记录。
      - 按归一化 `(lang, title)` 匹配当前 `track-list` 中的轨道（严禁跨源复用 mpv 数字 ID），同时恢复 `subtitle_delay_ms` 与 `audio_delay_ms`。
   2. **首选语言偏好匹配（`audio.preferredLang`、`subtitle.preferredLang`、`subtitle.secondaryLang`）**：
      - 内置 BCP-47 ↔ ISO-639-2/3 归一化映射表（例如 `zh-CN`/`zh-Hans` → 匹配 `zh-cn`/`zh-hans`/`chs`/`sc`/`chi`/`zho`/`zh` 且优先标题含 `简`/`CHS`/`SC` 避开 `繁`/`CHT`；`zh-TW`/`zh-Hant` → 匹配 `zh-tw`/`zh-hant`/`cht`/`tc`；`en` → `eng`/`en`；`ja` → `jpn`/`ja`；`ko` → `kor`/`ko`）。
      - 副字幕自动选中前提：用户配置了非空 `subtitle.secondaryLang`，且选出的主字幕与候选副字幕**均为文本字幕（`!is_image`）**且 `secondary.id != primary.id`。
   3. **默认轨道兜底**：保留 mpv 依据容器 `default` 标志选出的轨道。

---

## 2. 会话上下文、片源/线路切换与选集/连播切换

### 2.1 `PlaybackCoordinator` 富会话上下文模型（P5-B3）

在 [player/coordinator.rs](../../src-tauri/src/player/coordinator.rs) 中扩展 `ActivePlaybackSession` 与 `ActiveMediaContext`，使其持有完整的 Rust 权威会话上下文：

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerMediaSourceItem {
    pub id: String,
    pub name: String,
    pub container: Option<String>,
    pub size: Option<crate::error::Bytes>,
    pub bitrate_kbps: Option<u32>,
    pub resolution_label: Option<String>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub dynamic_range: Option<String>,
    pub is_smb: bool,
    pub origin_drive: Option<String>,
    pub origin_file_name: Option<String>,
    /// `"active"` | `"available"` | `"failed"`
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerServerLineItem {
    pub index: usize,
    pub label: String,       // 脱敏域名展示（如 "drivemby.com" / "备用线路 1"），绝不含 token
    pub is_active: bool,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerSeasonSummary {
    pub id: String,
    pub name: String,
    pub season_number: i32,
    pub episode_count: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerEpisodeSummary {
    pub item_id: String,
    pub name: String,
    pub season_number: Option<i32>,
    pub episode_number: Option<i32>,
    pub overview: Option<String>,
    pub runtime_ticks: Option<crate::error::Ticks>,
    pub position_ticks: crate::error::Ticks,
    pub played: bool,
    pub played_percentage: Option<f64>,
    pub thumb_url: Option<String>, // token-free `rex-img://...`
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerSessionContextDto {
    pub generation: u64,
    /// `"drivemby"` | `"local"` | `"raw_local"` | `"raw_smb"` | `"rexscript"`
    pub source_kind: String,
    pub media_key: String,          // 统一稳定媒体键（供跳过片段与去重状态机使用）
    pub catalog_id: Option<String>,
    pub item_id: Option<String>,
    pub item_type: Option<String>,  // "Movie" | "Episode" | "Video"
    pub title: String,
    pub subtitle_label: Option<String>, // 如 "S01E05 · 分集标题"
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
```

**非阻塞上下文水合流程**：
- `start_item` 在完成 `PlaybackInfo` 与 `loadfile` 后**立刻返回**，保证起播首帧延迟零增加。
- 同时派生绑定该代次 `CancellationToken` 的后台水合任务：拉取 `session.get_item(&item_id)`（拿 `provider_ids`、`chapters`、`trickplay`、`series_id`、`season_id`）→ 若为剧集则并行拉取 `get_seasons(series_id)` 与当前季 `get_episodes(series_id, season_id)` → 计算 `previous_episode` / `next_episode` → 更新上下文并向 `player` 发射 `player://context-changed` 事件；同时触发片段跳过引擎（§3）与（若 `player.preloadNextEpisode == true`）下一集元数据/片源预热。

### 2.2 同项目换源/换线路与失败无损回退状态机

```mermaid
stateDiagram-v2
    [*] --> ActiveGenA: 正在播放 (source S1, line L1)
    ActiveGenA --> ResolvingS2: player_switch_source(S2 / L2, preservePosition=true)
    ResolvingS2 --> ActiveGenA: PlaybackInfo/SMB 失败 -> 报错，原 Gen A 继续无损播放
    ResolvingS2 --> LoadingGenB: 校验通过，记录 fallback=(S1, L1, pos) -> loadfile(start=pos)
    LoadingGenB --> ActiveGenA: loadfile 直接失败 -> 撤销新租约，原 Gen A 不受影响
    LoadingGenB --> ActiveGenB: FileLoaded(Gen B) -> 清除 fallback，切换成功
    LoadingGenB --> RollingBack: END_FILE(ERROR) 且 !reached_file_loaded 且 fallback 未尝试
    RollingBack --> ActiveGenC_Restored: 自动以 (S1, L1, pos) 重建播放 + 发射 player://source-fallback
    RollingBack --> ErrorState: 回退也失败 -> 展示清晰错误卡（含重试/换源）
```

1. **受控校验**：`mediaSourceId` 必须命中当前活跃条目的 `mediaSources` 列表；`serverLineIndex` 必须落在该目录的 `[primary_url, ...backup_urls]` 范围内（`DrivembySession` 新增受控 `select_domain_index(idx)` 方法，不接受前端传入任意 URL）。
2. **位置保留**：从 `mpv-actor` 实时读取当前位置 `pos`（或会话 `last_pos_ticks`），以 `loadfile` 文件级选项 `start={pos}` 起播，避免加载后二次 seek 闪跳。
3. **两阶段失败回退**：
   - **前置失败**（网络/401/SMB 未匹配/`loadfile` 拒绝）：不中断正在播放的旧代次，原租约完好保留，标记目标片源 `status = "failed"` 并返回 `AppError`。
   - **首帧前异步失败**（`loadfile` 已接受但新 CDN/线路返回 403/502/超时导致 `Ended { reason: Error, reached_file_loaded: false }`）：`PlaybackCoordinator` 在生命周期循环中检测到 `fallback_on_load_error` 尚未尝试时，自动单次回退原线路与原片源（同 `start_ticks`，`LoadReason::Relink` 静默恢复），同时将失败片源标为 `"failed"` 并向 `player` 发射 `player://source-fallback { failedSourceId, restoredSourceId, reason }` 提示用户。

### 2.3 选集、上一集/下一集与连播切换

- **`player_list_season_episodes({ expectedGen, seasonId })`**：校验 `expectedGen` 活跃且 `seasonId` 位于活跃会话的 `seasons` 集合内；拉取该季分集后缓存至 `Coordinator` 授权集集合（`authorized_episode_ids: HashSet<String>`），返回 `Vec<PlayerEpisodeSummary>`。
- **`player_switch_episode({ expectedGen, direction?, targetItemId?, autoPlay? })`**：
  - 按 `direction: "previous" | "next"` 解析 `previous_episode` / `next_episode`，或校验 `targetItemId` 位于当前剧集的 `authorized_episode_ids` 内（跨剧集/跨目录 ID 一律返回 `auth.forbiddenTarget`）。
  - 确定起播位置：`autoPlay == true` 或 `player.alwaysPlayFromStart == true` 时传 `start_ticks = Some(Ticks(0))`；否则按 `user_media_state` 续播。
  - **跨代次串行保证**：沿用 Coordinator 既有单任务生命周期循环，旧集 `Ended(Replaced)` 事务落库并入队 `Stopped` 必然先于新集 `Playing`，旧集的 `CancellationToken`、SMB/插件代理租约、弹幕/字幕候选引用、片段跳过任务全部自动撤销。
- **自动连播策略**：当 `PlayerSnapshot.phase == Ended`（`eof-reached`）且 `next_episode.is_some()` 时，前端弹出 5 秒「即将播放下一集 · 立即播放 / 取消」浮层，倒计时结束调用 `player_switch_episode({ expectedGen, direction: "next", autoPlay: true })`；用户若手动回拖进度条则立即取消连播倒计时。
- **重试自闭环（`player_retry_current`）**：`Coordinator` 保留最近一次由 `main` 授权启动的 `LastAuthorizedPlayback` 描述符（Drivemby `catalogId + itemId + mediaSourceId` / RawFile `rootKind + rootId + relSegments` / Local / Plugin），允许 `player` 在 `Error` 状态直接原地重试当前会话，无需依赖 `main` 窗口在线转发事件。

---

## 3. 片段跳过引擎（`src-tauri/src/skip/`）与数据库演进

### 3.1 SQLite Schema 演进（P5-B5）

#### `rex.db` Migration v4 → v5（纯 DDL，升级前自动 `VACUUM INTO 'rex.db.bak-v4'`）

不新建冗余 `media_segments` 表，而是对 `rex.db` v1 起即已预留的 `skip_segments` 与 `track_selections` 做向后兼容演进（保持 `v0→v5` 与 `v4→v5` 的 `sqlite_schema` 严格一致）：

```sql
-- ============================================================================
-- rex.db v5: Audio delay persistence & manual skip segments schema alignment
-- ============================================================================

ALTER TABLE track_selections
    ADD COLUMN audio_delay_ms INTEGER NOT NULL DEFAULT 0;

ALTER TABLE skip_segments RENAME TO skip_segments_v4;

CREATE TABLE skip_segments (
    id TEXT PRIMARY KEY,
    catalog_id TEXT REFERENCES catalogs(id) ON DELETE CASCADE,
    media_key TEXT NOT NULL CHECK(length(trim(media_key)) > 0 AND length(media_key) <= 256),
    season INTEGER,
    episode INTEGER,
    kind TEXT NOT NULL CHECK(kind IN ('intro','credits','recap','preview','clips','custom')),
    anchor TEXT NOT NULL DEFAULT 'absolute' CHECK(anchor IN ('absolute','fromEnd')),
    start_ticks INTEGER NOT NULL,
    end_ticks INTEGER NOT NULL,
    source TEXT NOT NULL DEFAULT 'manual' CHECK(source IN ('manual')),
    title TEXT,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    CHECK(start_ticks >= 0 AND end_ticks > start_ticks)
);

INSERT INTO skip_segments (
    id, catalog_id, media_key, season, episode, kind, anchor,
    start_ticks, end_ticks, source, title, created_at, modified_at
)
SELECT
    id, catalog_id, media_key, season, NULL, kind, anchor,
    start_ticks, end_ticks, 'manual', title, created_at, modified_at
FROM skip_segments_v4;

DROP TABLE skip_segments_v4;

CREATE INDEX idx_skip_segments_lookup
    ON skip_segments(catalog_id, media_key, season, episode);

CREATE INDEX idx_skip_segments_media_key
    ON skip_segments(media_key, season, episode);
```

- **`fromEnd` 锚点精确定义（防 `CHECK` 约束冲突）**：
  - `anchor = 'absolute'`：片段绝对区间为 `[start_ticks, end_ticks]`（`0 <= start_ticks < end_ticks <= duration_ticks`）。
  - `anchor = 'fromEnd'`：`start_ticks` 表示**片段终点距片尾的偏移**（例如 `0` = 片尾最后一秒），`end_ticks` 表示**片段起点距片尾的偏移**（例如 `90s = 900_000_000` ticks），恒满足 `0 <= start_ticks < end_ticks`；解析为绝对秒数区间：`resolved_start = duration - end_sec`、`resolved_end = duration - start_sec`，并校验 `0.0 <= resolved_start < resolved_end <= duration`。
- **统一 `media_key` 生成规范**：
  - Drivemby 剧集单集：`drivemby:{catalogId}:item:{itemId}`（另配季级匹配键 `drivemby:{catalogId}:series:{seriesId}` 或 `tmdb:tv:{tmdbId}`，当用户选择“应用到本季”保存 `episode = NULL` 时可跨集复用！）。
  - Drivemby 电影：`drivemby:{catalogId}:item:{itemId}`（辅键 `tmdb:movie:{tmdbId}`）。
  - 本地/SMB 原始文件：`file:{sha256_16(canonical_identity)}`（仅存哈希前缀，不落盘原始绝对路径）。
  - RexScript 插件流：`plugin:{installId}:{sha256_16(title)}`。

#### `cache.db` 原地无损升级 v3 → v4

在 [storage/db.rs](../../src-tauri/src/storage/db.rs#L1236) 追加 `CACHE_V4_MIGRATION_SQL`（原地升级 `v1/v2/v3 → v4`，100% 保留 `media_items`、`image_cache`、`script_results`、`api_response_cache`）：

```sql
CREATE TABLE IF NOT EXISTS skip_provider_cache (
    cache_key TEXT PRIMARY KEY,
    provider TEXT NOT NULL CHECK(provider IN ('emby','theintrodb','introdb','publicmetadb')),
    media_key TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    stored_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_skip_provider_cache_exp
    ON skip_provider_cache(expires_at);
```

- **缓存清理对齐 P4-B8**：[workspace/cache.rs](../../src-tauri/src/workspace/cache.rs) 的 `CacheCategory::MediaMetadata` 统计与清理同步纳入 `cache.db::skip_provider_cache`；`rex.db::skip_segments` 属于用户手动业务数据，归入**永久禁区**，任何缓存清理不得触碰。

### 3.2 多源片段聚合器（`src-tauri/src/skip/`，P5-B6）

1. **统一片段种类枚举（消除 `player.ts` 与 `db.rs` 命名分歧）**：
   - 规范 `SkipSegmentKind`：`"intro" | "credits" | "recap" | "preview" | "clips" | "custom"`（将 Emby/旧版 `outro` 统一归一为 `"credits"`，与 `player.skipIntroMode` / `player.skipCreditsMode` / `player.skipClipsMode` 三组设置一一对应：`intro → skipIntroMode`、`credits → skipCreditsMode`、`recap/preview/clips/custom → skipClipsMode`）。
2. **五源数据适配器与安全护栏**：

| 来源 ID | 触发条件与接口 | 缓存 TTL（`skip_provider_cache`） | 安全与降级约束 |
|---|---|---|---|
| `manual` | 查 `rex.db::skip_segments`（单集精确键 + 同季模板 `episode IS NULL`） | 本地真源，无 TTL | 最高同步速度（<5ms），编辑/删除立即刷新。 |
| `emby` | ① `GET /MediaSegments/{itemId}`（Jellyfin/Emby 插件端点，404/405/501 静默降级）；② 从 `Item.chapters` 的 `MarkerType`（`IntroStart`/`IntroEnd`/`CreditsStart`）及中英标题正则（`片头/Opening/OP/Intro`、`前情回顾/Recap`、`片尾/Ending/ED/Credits`、`预告/Preview`）推导，并融合 libmpv `chapter-list` | 6 小时（负缓存 30 分钟） | 走 `DrivembySession::send_authed`，不阻塞起播。 |
| `theintrodb` | `GET https://api.theintrodb.org/v1/media`（query: `tmdb_id`, `type`, `season?`, `episode?`） | 命中 24h / 404 空结果 6h | **强制走 `RexNetService::fetch_controlled_bytes`**（HTTPS、`.no_proxy()`、DNS-pinned SSRF 守卫、**4s 超时**、**256 KiB 上限**、**绝不附带任何 Drivemby 凭据或 Cookie**）。 |
| `introdb` | `GET https://api.introdb.app/segments`（query: `imdb_id` 或 `tmdb_id`, `season?`, `episode?`） | 命中 24h / 404 空结果 6h | 同上：仅走 `RexNetService`，缺外部 ID 时直接跳过不发请求。 |
| `publicmetadb` | `GET https://publicmetadb.com/api/external/skips`（query: `tmdbId` / `imdbId`, `type`, `season?`, `episode?`，证据见 [01 §8](../specs/01-drivemby-and-sources.md#L219)） | 命中 24h / 404 空结果 6h | 同上：仅走 `RexNetService`，解析容错逐项解码。 |

3. **优先级合并与区间合法性过滤**：
   - 读取 `player.skipSourcesOrder` 与 `player.skipSourcesEnabled`，仅保留启用来源并按序遍历。
   - 对每条候选片段解析 `anchor` 后校验：`0.0 <= start < end <= duration`、`end - start >= 2.0`；非 `manual` 来源额外校验 `end - start <= duration * 0.55`（防止畸形远程数据把整集跳过）。
   - **冲突消解**：同 `kind` 且时间区间重叠（`a.start < b.end && b.start < a.end`）时，高优先级来源覆盖低优先级来源；不同 `kind` 或互不重叠区间全部保留；最终按 `start` 升序排列并通过 `ActorCommand::SetSegments { expected_gen, segments }` 写入 `PlayerSnapshot.segments`。
   - **两阶段交付**：`FileLoaded` 获知 `duration` 后，先同步下发 `manual + emby(chapters)`（首帧即用），远程源并发聚合完毕（≤4s）且 `expected_gen` 仍活跃且未取消时增量下发最终合并结果。

### 3.3 片段跳过与取消去重状态机

每个播放代次在前端（由纯函数模块 `src/components/player/skipStateMachine.ts` 实现，便于 Vitest 100% 单测）维护按 **`key = "${generation}:${mediaKey}:${segment.id}"`** 索引的状态表：

| 状态 | 触发条件与行为 | 重入区间判定（用户回拖再次进入 `[start, end]`） |
|---|---|---|
| `pending` | 初始态；播放位置进入 `[start, end - 0.5)` 且未暂停、未拖动时间轴 | 按该片段类型对应的模式（`off` / `manual` / `auto`）分支处理：• `off`：无动作；• `manual`：展示右下角「跳过片头 / 片尾」按钮；• `auto` + `notice="before"` → 转入 `countdown`（3s 倒计时提示，含「立即跳过」与「取消」）；• `auto` + `notice="after"` / `"none"` → 立即 `player_seek(segment.end)`，转入 `auto_skipped`（`notice="after"` 时展示 4s「已自动跳过 · 撤销」提示）。 |
| `countdown` | 自动跳前倒计时中 | 倒计时结束 → `player_seek(segment.end)` 并转 `auto_skipped`；用户点「立即跳过」→ 同上；用户点「取消」→ 转 `cancelled`；用户手动拖出区间 → 重置回 `pending` 取消倒计时。 |
| `auto_skipped` | 已完成自动跳过 | **永不再自动触发跳过**；若用户在 4s 跳后提示内点击「撤销」，`player_seek(preSkipPos)` 并转 `cancelled`；若用户之后手动拖回区间内，仅当 `skipKeepManualAfterCancel == true` 时展示手动按钮，绝不再次自动跳。 |
| `cancelled` | 用户取消了跳前倒计时或撤销了跳后跳转 | **永不再自动触发跳过**；在 `[start, end)` 内是否保留手动「跳过」按钮**严格由 `player.skipKeepManualAfterCancel` 决定**（`true` 保留手动按钮，`false` 隐藏按钮直至切换代次）。 |
| `manual_skipped` | 用户手动点击跳过 | **永不再自动触发跳过**；回拖进入仍可由用户手动再次点击跳过。 |

- **手动编辑重置规则**：用户通过 `player_skip_upsert_manual` 修改某片段时间后，清除该 `segment.id` 在当前代次的去重状态，便于用户即时试跳验证。
- **旧键兼容规则**：若 `player.skipIntroMode` / `player.skipCreditsMode` 的 `rev == 0`（未显式写过）且旧键 `player.autoSkipIntro == true` / `player.autoSkipCredits == true`，前端/后端统一按 `"auto"` 兼容解释。

### 3.4 手动片段 CRUD 命令契约（仅限活跃代次）

- `player_skip_list({ expectedGen }) -> SkipSessionStateDto`（返回合并后的 `segments: Vec<SegmentInfo>` 与当前媒体的 `manualRecords: Vec<ManualSkipSegmentDto>`）。
- `player_skip_upsert_manual({ expectedGen, id?, kind, anchor, startSec, endSec, scope: "episode" | "season", title? }) -> SkipSessionStateDto`（Rust 从 `PlaybackCoordinator` 派生 `catalog_id`/`media_key`/`season`/`episode`，校验 `0 <= startSec < endSec <= duration`、每媒体上限 ≤ 32 条，写入 `rex.db::skip_segments` 后立即重跑聚合更新 `PlayerSnapshot.segments`）。
- `player_skip_delete_manual({ expectedGen, segmentId }) -> SkipSessionStateDto`（仅允许删除归属于当前活跃会话 `media_key` 或其所属 `season` 键的手动记录，禁止跨媒体删除！）。

---

## 4. 时间轴缩略图预览方案（P5-B7）

### 4.1 多层能力模型与降级策略

```rust
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrickplaySpecDto {
    pub width: u32,                // 单帧宽度（如 320）
    pub height: u32,               // 单帧高度（如 180）
    pub tile_width: u32,           // 每张雪碧图列数（如 10）
    pub tile_height: u32,          // 每张雪碧图行数（如 10）
    pub thumbnail_count: u32,
    pub interval_ms: u32,          // 帧间隔毫秒（如 10000）
    pub tile_url_template: String, // "rex-img://localhost/trickplay/{cid}/{iid}/{w}/{tileIndex}?msid={msid}"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterThumbDto {
    pub index: u32,
    pub start_sec: f64,
    pub title: String,
    pub image_url: String,         // "rex-img://localhost/{cid}/{iid}/Chapter/{index}?tag={tag}"
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailCapabilityDto {
    /// `"trickplay"` | `"chapters"` | `"none"`
    pub mode: String,
    pub trickplay: Option<TrickplaySpecDto>,
    pub chapter_thumbs: Vec<ChapterThumbDto>,
}
```

1. **优先级 1 — Emby/Jellyfin 服务端 Trickplay 雪碧图**（仅当 `data.useServerThumbnails == true` 且 `ItemWire.trickplay` 存在有效配置）：
   - 选择最接近预览框 `160×90px`（`2× DPI = 320px`）的宽度档位。
   - 前端悬停时间 `t`（秒）计算：
     - `frameIdx = clamp(floor((t * 1000) / intervalMs), 0, thumbnailCount - 1)`
     - `framesPerTile = tileWidth * tileHeight`
     - `tileIndex = floor(frameIdx / framesPerTile)`、`localIdx = frameIdx % framesPerTile`
     - `col = localIdx % tileWidth`、`row = floor(localIdx / tileWidth)`
   - 前端用 `160×90px` 容器渲染单张雪碧图的 CSS `background-position` 切片，零额外解码开销。
2. **优先级 2 — Emby 服务端章节图**（`ItemWire.chapters[].image_tag` 非空）：
   - 悬停时间 `t` 匹配所属章节 `chapter`，展示对应 `Chapter` 图与章节标题。
3. **优先级 3 — 无错降级**：
   - 本地文件、SMB、RexScript 插件流、无预处理缩略图的 Drivemby 影片，或 `data.useServerThumbnails == false` 时，`mode = "none"`。
   - **明确不采用本地第二路 `ffmpeg`/`mpv` 抽帧**：避免在 115/百度云盘直链触发并发限流/403，也避免在 Windows 进程内引入第二份 libmpv 解码竞争。
   - 前端无缝降级为纯时间（+ 章节名）气泡，绝不显示破图占位或错误提示。

### 4.2 `rex-img://` 协议扩展与代次取消

- 在 [drivemby/models.rs](../../src-tauri/src/drivemby/models.rs#L131) 中为 `ChapterWire` 增量补齐 `pub image_tag: Option<String>`，为 `ItemWire` 补齐宽松 `pub trickplay: HashMap<String, HashMap<String, TrickplayInfoWire>>`。
- 在 [drivemby/media_client.rs:2563](../../src-tauri/src/drivemby/media_client.rs#L2563) 将 `parse_rex_img_uri` 的图片类型白名单扩展为 `"Primary" | "Backdrop" | "Logo" | "Thumb" | "Banner" | "Chapter"`。
- 在 [lib.rs:31](../../src-tauri/src/lib.rs#L31) 的 `RexImgRoute` 新增分支：
  ```rust
  RexImgRoute::Trickplay {
      catalog_id: String,
      item_id: String,
      width: u32,
      tile_index: u32,
      media_source_id: Option<String>,
  }
  ```
  - 路由格式：`rex-img://localhost/trickplay/{catalogId}/{itemId}/{width}/{tileIndex}?msid={mediaSourceId}`。
  - 校验：`catalogId`/`itemId`/`msid` 均经 `validate_emby_path_segment`，`width` 钳位 `64..=1920`，`tile_index <= 10_000`。
  - Rust 调用 `DrivembySession` 代理 `GET /Videos/{itemId}/Trickplay/{width}/{tileIndex}.jpg`（同源令牌 + 匿名 CDN 重定向 + `sanitize_image_content_type` 禁 SVG + `X-Content-Type-Options: nosniff` + 写入 `image_cache` 磁盘缓存）。
- **前端代次取消与熔断**：
  - 悬停触发缩略图预取前加 `60ms` 节流；记录请求启动时的 `generation`，`generation` 变化或面板关闭时清空 `Image.src` 并丢弃迟到回调。
  - 若同一 `generation` 内连续 `2` 张 Trickplay 雪碧图加载失败（如服务端未生成文件返回 404），前端立即将该代次降级为 `chapters` 或 `none`，避免鼠标滑动持续打 404。

---

## 5. 弹幕数据管线、本地导入与 `player` 偏好写边界

### 5.1 复用 Phase 3 弹幕管线与上下文补强（P5-B8）

1. **只读插件发现接口（补齐 `player` 权限缺口）**：
   - 新增 `player_list_media_modules({ capability: "danmu" | "subtitle" }) -> Vec<PlayerMediaModuleView>`（仅限 `["player"]`）：
     ```rust
     #[derive(Debug, Clone, Serialize)]
     #[serde(rename_all = "camelCase")]
     pub struct PlayerMediaModuleView {
         pub install_id: String,
         pub widget_id: String,
         pub title: String,
         pub version: String,
     }
     ```
     仅返回已启用（`is_disabled == 0`）且声明对应能力的模块最小展示信息，绝不暴露 `sourceUrl`、全局参数、脚本源码或路径。
2. **扩充 `PlaybackCoordinator::active_session_context` 注入上下文**：
   - 在 [rexscript/mod.rs:651](../../src-tauri/src/rexscript/mod.rs#L651) 的 `rexscript_search_danmu` / `rexscript_list_subtitles` 中，从扩展后的 `ActiveMediaContext` 自动补齐权威参数：`title`、`seriesName`、`episodeName`、`type`（`"movie"` / `"tv"`）、`tmdbId`、`season`、`episode`、`premiereDate`、`runtime`。
   - **完整保留跨来源 `__REX_DANMU_SERVER__` 绑定**：沿用 Phase 3 High 8 的不透明 `animeRef` / `episodeRef` 机制，原始复合 ID 仅存于 Rust `CandidateRegistry`，`player` 窗口只持短期随机 UUID 引用，换代（`Ended`）自动清空。

### 5.2 本地弹幕文件安全导入（`player_import_local_danmu`）

- **命令签名**：`player_import_local_danmu({ expectedGen: u64 }) -> LocalDanmuImportResultDto`（窗口白名单：`["player"]`，**禁止前端传路径**）。
- **Win32 原生对话框与校验**：
  - 复用 STA `IFileOpenDialog`（过滤器 `弹幕文件 (*.xml;*.json)`），处理置顶/全屏焦点让渡。
  - 校验磁盘前缀、非重解析点、常规文件、扩展名白名单 `{xml, json}`、文件体积 `1 B ..= 16 MiB`（超限返回 `danmu.fileTooLarge`）。
  - 弹窗关闭后二次校验 `expectedGen` 仍为当前活跃代次。
- **零 XXE 解析与字段列对齐（关键缺陷预防）**：
  - **编码解码**：优先严格 UTF-8（剥离 UTF-8 BOM），失败时复用 Cargo 已引入的 `encoding_rs` 尝试 GB18030 解码。
  - **Bilibili XML 解析**（无 DTD/外部实体解析，直接拒收含 `<!ENTITY` 声明的文件）：
    - 扫描 `<d p="...">...</d>`，仅解码 5 种标准 XML 实体（`&lt; &gt; &amp; &quot; &apos;`）与合法 Unicode 数值引用。
    - **核心列映射修正**：Bilibili XML 的 `p` 为 `time,mode,fontSize,color,timestamp,pool,userHash,rowId`（**颜色在索引 `[3]`**），而 `danmu.js` / Dandanplay 规范的 `p` 为 `time,mode,color,user`（**颜色在索引 `[2]`**）。Rust 导入器必须归一化输出标准 `DanmuComment { p: format!("{time:.3},{norm_mode},{color}"), m: clean_text }`，其中 `norm_mode` 将 Bilibili `1/2/3` 归一为 `1`（滚动）、`4` 保持底部、`5` 保持顶部，非法颜色默认 `16777215`（白）。
  - **JSON 解析**：兼容 Dandanplay `{ comments: [{ p, m }] }` 及通用数组 `[{ time, mode?, color?, text }]`，均归一化为标准 `DanmuComment`（剥离控制符，单条文本截断 ≤ 200 字符）。
  - **上限与排序**：单次导入上限 **`50,000` 条**（超出时按时间均匀抽样或截断并置 `truncated: true`），按出现时间升序排列返回：
    ```rust
    #[derive(Debug, Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct LocalDanmuImportResultDto {
        pub file_name: String,
        pub format: String, // "bilibili_xml" | "dandanplay_json" | "generic_json"
        pub total_count: usize,
        pub truncated: bool,
        pub generation: u64,
        pub comments: Vec<crate::rexscript::types::DanmuComment>,
    }
    ```

### 5.3 `player` 窗口偏好读写边界定案（P5-B4）

- **明确决策**：**开放受控白名单命令 `player_update_preference`（及单次 ≤ 16 项的 `player_update_preferences`），绝不向 `player` 开放 `settings_set` 或 `settings_set_batch`**。
- **编译期白名单 `PLAYER_WRITABLE_SETTING_KEYS`**（严格子集于 `is_player_readable_setting`）：
  - 播放界面与跳过（8 键）：`player.showRemainingTime`、`player.skipIntroMode`、`player.skipCreditsMode`、`player.skipClipsMode`、`player.skipAutoNotice`、`player.skipKeepManualAfterCancel`、`player.skipSourcesOrder`、`player.skipSourcesEnabled`
  - 音画与字幕偏好（15 键）：`video.aspectMode`、`video.hdrMode`、`video.sdrToHdr`、`video.dynamicToneMapping`、`video.enhancement`、`audio.preferredLang`、`subtitle.preferredLang`、`subtitle.secondaryLang`、`subtitle.fontSize`、`subtitle.color`、`subtitle.strokeWidth`、`subtitle.bgOpacity`、`subtitle.positionY`、`subtitle.imageScale`、`subtitle.useEmbeddedStyle`、`subtitle.hdrSubtitlePeakNits`
  - 倍速（1 键）：`controls.defaultRate`
  - 弹幕偏好（9 键）：`danmu.enabled`、`danmu.opacity`、`danmu.maxLines`、`danmu.lineSpacing`、`danmu.allowTop`、`danmu.allowBottom`、`danmu.allowScroll`、`danmu.convertFixedToScroll`、`danmu.keywordFilters`
- **显式禁止由 `player` 写入的键（调用一律返回 `auth.forbiddenWindow`）**：
  - 全部凭据/网络/缓存/系统键：`proxy.enabled`、`player.smbDirectUncFallback`、`cache.*`、`sync.*`、`library.*`、`data.*`、`reminders.*`、`onboarding.*`、`pro.*`、`appearance.*`、`interface.*`
  - 全部高影响配置（收敛在 `settings` 窗口修改）：`controls.shortcuts`、`controls.seekBackwardSecs`、`controls.seekForwardSecs`、`controls.doubleClickFullscreen`、`controls.longPressRate`、`aiSubtitle.*`、`audio.engine`、`player.hwdec`、`player.demuxerCacheMb`、`player.defaultVolume`
- **提交与同步闭环**：`player_update_preference` 内部复用 `storage::validate_setting_value` → `db.set_setting_raw(..., expected_rev)` → `emit_setting_changed(&app, &record, "player")`（双向同步至 `main`/`settings`/`player`，前端按 `ev.rev <= localRev` 防回环）→ 通知 `PlayerState` 实时同步 `mpv-actor` 运行时参数。

---

## 6. 权限矩阵（四文件同步登记）与前端体验架构

### 6.1 Phase 5 新增命令与 `capabilities/player.json` 最小权限矩阵

每新增一个命令必须同步更新：① [src-tauri/build.rs](../../src-tauri/build.rs)、② [src-tauri/src/lib.rs](../../src-tauri/src/lib.rs)、③ [src-tauri/capabilities/player.json](../../src-tauri/capabilities/player.json)（及如需的 `main-settings.json`）、④ 命令首行 `require_window_label`。

| 命令名 | 允许窗口 | 核心权限与校验护栏 | 典型错误码 |
|---|---|---|---|
| `player_get_session_context` | `player`, `main` | 校验 `expectedGen` 匹配活跃代次；仅回当前已授权会话的脱敏上下文 | `player.staleGeneration` |
| `player_list_season_episodes` | `player` | 校验 `expectedGen` 且 `seasonId` 属于活跃剧集 `seasons` | `player.staleGeneration`, `auth.forbiddenTarget` |
| `player_switch_source` | `player` | 校验 `mediaSourceId` / `serverLineIndex` 属于当前已授权项目；保留进度 + 首帧前失败自动回退 | `player.staleGeneration`, `auth.forbiddenTarget`, `playback.loadFailed` |
| `player_switch_episode` | `player` | 校验目标集属于当前已授权剧集 `authorized_episode_ids` | `player.staleGeneration`, `auth.forbiddenTarget` |
| `player_retry_current` | `player` | 仅重放 `Coordinator` 记录的最近一次已授权会话，无外部目标入参 | `player.noLastSession`, `playback.loadFailed` |
| `player_set_tracks` | `player` | `expectedGen` + 轨道存在性 + 双图形字幕冲突拒绝；按 `(lang, title)` 写 `track_selections` | `player.dualImageSubConflict`, `player.secondaryImageSubUnsupported` |
| `player_set_audio_delay` | `player` | `expectedGen` + 钳位 `-10.0..=10.0` | `validation.invalidArg` |
| `player_set_sub_delay` | `player` | `expectedGen` + 钳位 `-30.0..=30.0` | `validation.invalidArg` |
| `player_apply_subtitle_style` | `player` | `expectedGen` + 同口径样式校验；`persist=true` 仅写 `subtitle.*` 白名单 | `validation.invalidArg` |
| `player_set_video_tuning` | `player` | `expectedGen` + 枚举白名单；绝不接收原始 `vf`/`glsl-shaders` 路径 | `validation.invalidArg` |
| `player_capture_screenshot` | `player` | `expectedGen` + 零路径入参；仅写受控截图目录 PNG | `player.notReady`, `player.screenshotFailed` |
| `player_pick_and_add_subtitle` | `player` | 零路径入参；Win32 对话框 + 扩展名/体积/非重解析点 + 弹窗后复核 `expectedGen` + `MediaOrigin::UserExternalSubtitle` | `player.dialogCancelled`, `player.subtitleInvalid`, `player.staleGeneration` |
| `player_skip_list` | `player` | `expectedGen`；仅查当前会话跳过片段 | `player.staleGeneration` |
| `player_skip_upsert_manual` | `player` | `expectedGen`；Rust 派生 `media_key`；区间合法性 & 每媒体 ≤ 32 条 | `validation.invalidArg`, `skip.limitExceeded` |
| `player_skip_delete_manual` | `player` | `expectedGen`；仅允许删除归属当前 `media_key`/季的记录 | `skip.notFound`, `auth.forbiddenTarget` |
| `player_list_media_modules` | `player` | 仅接受 `capability: "danmu" \| "subtitle"`；返回 4 字段最小视图 | `validation.invalidArg` |
| `player_import_local_danmu` | `player` | 零路径入参；Win32 对话框 + `<= 16 MiB` + 零 XXE + `<= 50,000` 条归一化 | `player.dialogCancelled`, `danmu.fileTooLarge`, `danmu.parseFailed` |
| `player_update_preference` / `player_update_preferences` | `player` | 编译期 `PLAYER_WRITABLE_SETTING_KEYS` 严格白名单 + `expectedRev` 乐观锁 | `auth.forbiddenWindow`, `storage.conflict`, `validation.invalidArg` |

- **负向权限红线**：`player` 窗口仍严格禁止调用 `settings_set`、`settings_set_batch`、`settings_reset_group`、`service_config_*`、`rexscript_list_modules`、`rexscript_import_*`、`drivemby_*`、`smb_share_*`、`raw_files_*`、`playback_start_*`、`playback_open_local`、`cache_*`、`board_*`、`environment_*`、`core:window:allow-set-{fullscreen,size,position,always-on-top}`。

### 6.2 播放器前端体验与交互定案（P5-B9）

1. **视觉材质边界**：严格遵守 Phase 0 §1.6（CSS `backdrop-filter` 无法跨窗口采样底层 D3D11 视频），视频上方控制栏、HUD、恐龙浮层与 `320px` 右侧抽屉（窄窗 `< 720px` 自动切为底部抽屉）采用不透明度 `0.86–0.90` 的半透明着色底 + `1px` 内高光描边（复用 `.rex-player-glass`）。
2. **左上角起播规格 HUD（`StartupSpecHud`）**：
   - 统一锁定在**左上角**（顶部控制栏下方 `left-4 top-2`），`220–320px` 两行结构（首行分辨率 + 动态范围/DV + Atmos；次行视频编码/位深/帧率/码率 + 音频编码/声道 + 实测 `hwdec`/`vo`），缺失值省略。
   - 触发条件：`player.showStartupSpecHud == true && snapshot.hudShown && !snapshot.suppressStartupFeedback`，严格按 `generation` 去重；动画 `160ms` 淡入、`2600ms` 停留、`180ms` 淡出；减弱动态效果开启时取消位移过渡。
3. **原创像素恐龙缓冲动画（`PixelDinoLoader`）**：
   - 使用原创多图层像素网格矩阵（静止/呼吸/奔跑/眨眼）在独立 `<canvas>` 绘制，严禁拷贝原 Rex macOS 二进制资源。
   - 状态机：`hidden` → 加载态持续 `> 300ms` 且 `!voConfigured && !suppressStartupFeedback` → `loading` → 首帧到达后 `120ms` `finishing` 退场 → `hidden`。
   - 当 `player.startupLoadingAnimation == false` 或 `reducedMotion == true` 时切换为简洁旋转/静态指示器；首帧后再缓冲（`pausedForCache == true`）使用右上角轻量缓冲胶囊（展示缓冲秒数与 `cacheSpeedKbps` 下载速率）。
4. **高帧率弹幕渲染层（`DanmuCanvas`）**：
   - 位于中心舞台最底层（`pointer-events-none`），通过 `ResizeObserver` + `windowState.dpi` + `matchMedia('(resolution: ...dppx)')` 动态重建后备像素缓冲，不缓存陈旧 DPR。
   - 弹幕数组按 `timeSec` 预排序，seek / 换代时二分定位游标；按 `snapshot.rate` 缩放滚动速度；轨道分配器强制遵守 `danmu.maxLines`、`lineSpacing`、`opacity`、`allowTop/Bottom/Scroll`、`convertFixedToScroll` 与 `keywordFilters`。
   - **空闲零消耗**：当 `!danmu.enabled || snapshot.paused || windowState.minimized || comments.length === 0` 时立即 `cancelAnimationFrame`，保证关闭弹幕时覆层 CPU 占用 `≤ 1%`。
5. **8 项可录制快捷键引擎 + 长按临时倍速**：
   - 统一由 `src/components/player/playerShortcuts.ts` 读取 `appStore.settingsMap["controls.shortcuts"]` 并按与 Rust [storage/mod.rs:246](../../src-tauri/src/storage/mod.rs#L246) 完全同构的键位规范化规则匹配 `KeyboardEvent`。
   - 响应动作：`playPause`、`seekBackward`（按 `controls.seekBackwardSecs`）、`seekForward`（按 `controls.seekForwardSecs`）、`volumeUp`（`+5`）、`volumeDown`（`-5`）、`previousEpisode`、`nextEpisode`、`captureFrame`（调用 `player_capture_screenshot`）。
   - **焦点与 IME 守卫**：`e.isComposing || e.keyCode === 229` 或焦点在 `<input>` / `<textarea>` / `<select>` / `[contenteditable]` 时不触发；焦点在时间轴滑块时将 `←/→` 交由时间轴处理；`Esc` 严格按「最上层抽屉/弹层 → 取消未提交拖动 → 退出全屏 → 切换控条显隐」分层消费。
   - **长按临时倍速**：按住 `→` 超过 `350ms` 切换至 `controls.longPressRate`（顶部居中展示 `2.0× 倍速播放中` 胶囊），松开立即还原按下前的会话倍速，**绝不写入 `controls.defaultRate`**；短按 `→` 松开时执行常规快进。
   - **双击全屏**：受 `controls.doubleClickFullscreen` 开关控制。
6. **`RexVideoHost` 窗口几何持久化**：
   - 将 [player/win32_host.rs](../../src-tauri/src/player/win32_host.rs) 接入既有 `window_states('player')` 表与 [workspace/window.rs:145](../../src-tauri/src/workspace/window.rs#L145) 的多显示器 `rcWork` 安全钳位：首次创建宿主时读取并钳位恢复位置/尺寸（缺省 `1120×700`）；仅在非全屏、非最小化且 `WM_EXITSIZEMOVE` / `hide_and_stop` / 退出前保存常规矩形，避免全屏或最小化坐标污染。

---

## 7. Windows 安装包构建、安全加固与打包验收规范（P5-B10）

### 7.1 `tauri.conf.json`、`build.rs` 与资源核查结果

对当前仓库打包基线核查发现以下 **6 项必须在 Phase 5 补齐/确认的配置项**：

| 核查项 | 当前仓库现状 | Phase 5 架构定案 |
|---|---|---|
| **打包目标与 NSIS/MSI 配置** | [tauri.conf.json:33](../../src-tauri/tauri.conf.json#L33) 仅写 `"targets": "all"`，缺少 `bundle.windows` 节点 | 显式声明 `"targets": ["nsis", "msi"]`；配置 `bundle.windows.nsis`: `installMode: "currentUser"`、`compression: "lzma"`（将 123MB `libmpv-2.dll` 压至 ~40MB）、`languages: ["SimpChinese", "English"]`、`displayLanguageSelector: true`、`installerIcon: "icons/icon.ico"`；配置 `bundle.windows.wix`: `language: ["en-US"]`（若启用 `zh-CN` 须验证 WiX UTF-8/codepage 编码无乱码）。 |
| **WebView2 引导策略** | 未显式配置（依赖 Tauri 默认） | 显式配置 `bundle.windows.webviewInstallMode: { "type": "downloadBootstrapper", "silent": true }`（Win11 内置 Evergreen WebView2 零开销，Win10 自动静默引导下载，避免安装包暴涨 +150MB；离线发行渠道可另行切换 `offlineInstaller`）。 |
| **`libmpv-2.dll` 与扩展资源** | `src-tauri/resources/libmpv-2.dll` 已就位（123,031,552 B，SHA-256 锁定于 [fetch-libmpv.ps1](../../scripts/fetch-libmpv.ps1)）；`cheerio.bundle.js` 已由 `include_str!` 编入二进制 | 确认 `bundle.resources` 含 `"resources/libmpv-2.dll"`、可选内置 MIT 着色器 `"resources/shaders/*"` 与第三方归属声明 `"resources/cheerio.LICENSE.txt"`；核验打包后 `resolve_libmpv_path` 命中 `<install_dir>/resources/libmpv-2.dll`（而非 `CARGO_MANIFEST_DIR`）。**法务提醒（Phase 0 E6）**：当前开发基线 DLL 为 shinchiro GPL 构建，对外公开发布前须切换 LGPL 构建（`-Dgpl=false`）或随包附完整 GPL 许可与源码获取说明。 |
| **应用图标（`icons/`）** | 存在 `32x32.png`、`128x128.png`、`128x128@2x.png`、`icon.ico`（6.5 KB） | 验证 `icon.ico` 内嵌 `16/32/48/256px` 多分辨率图层，确保任务栏、Alt+Tab、卸载列表与 `RexVideoHost`（`LoadIconW(..., 32512)`）均清晰无锯齿。 |
| **长路径清单（`longPathAware`）** | [src-tauri/build.rs](../../src-tauri/build.rs) 当前未配置自定义 `WindowsAttributes::app_manifest` | 在 `build.rs` 通过 `tauri_build::WindowsAttributes::new().app_manifest(...)` 保留 Per-Monitor DPI v2 与 Common Controls v6，并补充 `<longPathAware>true</longPathAware>`，满足 Phase 0 §2.4 长路径与深层 UNC 播放要求。 |
| **生产 WebView CSP** | [tauri.conf.json:28](../../src-tauri/tauri.conf.json#L28) 当前为 `"csp": null` | Phase 5 生产构建收紧为显式 CSP（允许 `default-src 'self'`、`img-src 'self' rex-img: http://rex-img.localhost https://rex-img.localhost data: blob:`、`style-src 'self' 'unsafe-inline'`、`font-src 'self' data:`、`connect-src 'self' ipc: http://ipc.localhost https://ipc.localhost rex-img: http://rex-img.localhost`、`script-src 'self'`），开发模式仍由 Tauri 自动放宽 HMR。 |

### 7.2 打包产物验收流程

1. 校验 `libmpv-2.dll` SHA-256：`pwsh -File scripts/fetch-libmpv.ps1` 返回哈希匹配。
2. 构建前端与安装包：`pnpm build` → `pnpm tauri build --bundles nsis,msi`。
3. 校验产物存在且体积合理：
   - `src-tauri/target/release/bundle/nsis/Rex_0.1.0_x64-setup.exe`
   - `src-tauri/target/release/bundle/msi/Rex_0.1.0_x64_*.msi`
4. 干净路径与非 ASCII 路径实测：
   - 将 NSIS 安装至含空格及中文的路径（如 `C:\Users\<user>\AppData\Local\Programs\Rex 测试`），在**无源码仓库环境**下启动 `Rex.exe`：
     - 验证 `libmpv-2.dll` 从安装目录 `resources/libmpv-2.dll` 成功加载且 `mpv_client_api_version() >= 2.3`；
     - 验证播放、透明覆层、全屏/置顶、截图写入 `Pictures\Rex`、外挂字幕与本地弹幕导入、片段跳过与双语主题全部正常；
     - 验证覆盖升级安装后 `%LOCALAPPDATA%\com.rex.windows\rex.db` 用户数据 100% 保留；
     - 验证卸载干净移除安装目录与快捷方式。

---

## 8. Phase 5 硬约束清单与最终放行门槛（Release Gates）

编码实施完成后，须经 Codex 测试与排错子代理逐项执行验证，并经代码审查子代理终审，全部勾选方可通过 Phase 5 放行：

### 8.1 播放器引擎、轨道与安全门禁（Rust 单测 + libmpv 集成测试）
- [ ] **P5-B1 主/副字幕槽位与实测能力**：单测验证主字幕 ID 大于副字幕 ID 时 `selectedTracks.primarySubtitleId` 与 `secondarySubtitleId` 不发生反转；验证 `MediaSpec` 正确填充 `container`、`fps`、`audioSampleRate`、`audioChannelLayout`、`hdrOutputActive`、`cacheSpeedKbps` 与 `demuxerCacheBytes`（`Bytes` 字符串）；验证 `subtitle.imageScale` 不影响文本字幕字号、`subtitle.hdrSubtitlePeakNits` 仅写 `sub-hdr-peak` 不改 `target-peak`。
- [ ] **P5-B2 双图形字幕冲突与零路径安全**：单测验证同时选择双 PGS/VobSub 字幕返回 `player.dualImageSubConflict`，选图形字幕为副字幕返回 `player.secondaryImageSubUnsupported`；验证 `player_capture_screenshot` 仅写受控截图目录、拒绝重解析点且过滤非法标题字符；验证 `MediaOrigin::UserExternalSubtitle` 拒绝越界/重解析点/非白名单扩展名及过时 `expectedGen`。
- [ ] **P5-B3 会话上下文、换源回退与选集隔离**：测试覆盖换源保留当前位置、换源前置失败保持原线路播放、换源 `loadfile` 后首帧前 `END_FILE(ERROR)` 自动单次回退原线路并发射 `player://source-fallback`；测试验证 `player_switch_episode` 拒绝非当前剧集的 `targetItemId`，且换集严格保持旧代次 `Ended → DB → Stopped` 先于新代次 `Playing`。
- [ ] **P5-B4 四文件权限同步与正负向测试**：`build.rs`、`lib.rs`、`capabilities/player.json`、`require_window_label` 一一对应；正向验证 `player_update_preference` 允许写入 `PLAYER_WRITABLE_SETTING_KEYS` 并触发 `settings://changed` + `mpv-actor` 同步；负向验证 `player` 尝试写入 `proxy.enabled`、`player.smbDirectUncFallback`、`controls.shortcuts`、`cache.*`、`player.hwdec` 或调用 `settings_set`、`rexscript_list_modules`、`drivemby_*` 全部返回 `auth.forbiddenWindow`。

### 8.2 数据库、跳过引擎、缩略图与弹幕门禁
- [ ] **P5-B5 迁移与缓存禁区**：`rex.db` 从 `v0→v5` 与 `v4→v5` 产出的 `sqlite_schema` 完全一致；升级前生成 `rex.db.bak-v4`；原有 Phase 1/3/4 数据及已有 `skip_segments`/`track_selections` 100% 保留；高版本打开触发 `storage.downgradeBlocked`；`fromEnd` 锚点解析边界单测通过；`cache.db` 无损升 v4，执行 `cache_clear_category("allSafe")` 清理 `skip_provider_cache` 但不触碰 `rex.db::skip_segments`。
- [ ] **P5-B6 片段跳过多源与 SSRF 护栏**：离线 mock 测试覆盖 5 源按 `skipSourcesOrder` / `skipSourcesEnabled` 优先级合并、同 `kind` 重叠覆盖、非法/超长区间过滤、远程 404/超时（4s）优雅降级、第三方请求拒绝内网/回环地址且不携带 Drivemby 令牌、手动标记 CRUD 仅限活跃会话 `media_key`；Vitest 覆盖去重状态机全部转移（`before`/`after`/`none` 提示、取消后 `skipKeepManualAfterCancel=true/false`、回拖不重复自动跳）。
- [ ] **P5-B7 缩略图代理与降级**：测试覆盖 `rex-img://localhost/trickplay/...` 与 `Chapter` 路由鉴权/匿名重定向/SVG 拦截/`nosniff` 与缓存命中；Vitest 覆盖雪碧图坐标计算、换代取消旧回调、连续 2 次 404 降级为纯时间气泡。
- [ ] **P5-B8 弹幕与本地安全导入**：单测验证 Bilibili XML 解析正确将 `p[3]` 颜色映射至标准 `p[2]`、拒绝含 `<!ENTITY` 的 XXE 载荷、超 `16 MiB` 拒绝、超 `50,000` 条有序截断，并兼容 Dandanplay/通用 JSON；验证 `rexscript_search_danmu` 自动注入完整剧集上下文并保持 `__REX_DANMU_SERVER__` 复合 ID 透传；Vitest 覆盖 `DanmuCanvas` 关键词屏蔽、固定转滚动、seek 游标重置与暂停/关闭停止 `rAF`。

### 8.3 前端测试、编译质量与打包验收门禁
- [ ] **P5-B9 前端 Vitest 回归套件**：覆盖 `StartupSpecHud`（左上角、单代次去重、`relink` 静默）、`PixelDinoLoader`（`>300ms` 延迟、开关与减弱动效降级）、8 项可录制快捷键（与 `controls.shortcuts` 同步、IME/输入聚焦让渡、`Esc` 分层关闭、长按 `→` 临时倍速不污染 `defaultRate`）、6 大播放抽屉（片源/选集/音轨/字幕/弹幕/信息与调校）及中英双语键一致性。
- [ ] **P5-B10 工具链与真实安装包验收**：
  - `cargo test`（含 libmpv 真实 DLL 集成测试）全部通过；
  - `cargo clippy --all-targets -- -D warnings` 零告警；
  - `pnpm build`（`tsc --noEmit && vite build`）零错误；
  - `pnpm test`（Vitest 前端单测套件）全部通过；
  - `pnpm tauri build --bundles nsis,msi` 成功产出安装包，并完成脱离源码目录及中文安装路径的启动/播放/升级/卸载验收。
