# Phase 4 编码前架构评审与后端契约：1:1 主界面、多环境首页画板与 18 页设置

**结论：有条件通过（Conditional Approve）。** Phase 4 的全部功能（多观影环境、13 种首页画板与可视化编辑器、多源搜索、原始文件浏览、追剧 6 子页、6 分组 18 设置页）均可在不破坏 Phase 0–3 安全边界的前提下平滑落地。但开工前必须先锁定 **§0 中的 10 项前置架构定案（P4-B1 ~ P4-B10）**，并在实现完成后逐项满足 **§5 的硬约束与放行门槛**。

本次为只读架构评审，未修改任何 `src/` 或 `src-tauri/` 代码。评审依据包括 [ARCHITECTURE.md](../ARCHITECTURE.md)、[03-ui-ux-and-player.md](../specs/03-ui-ux-and-player.md)、[01-drivemby-and-sources.md](../specs/01-drivemby-and-sources.md)、[phase1-arch-review.md](./phase1-arch-review.md)、[phase3-arch-review.md](./phase3-arch-review.md)，以及当前后端与前端实现（`lib.rs`、`storage/*`、`drivemby/*`、`sources/*`、`rexscript/*`、`player/*`、`capabilities/*.json`、`src/stores/*`、`src/data/eventBridge.ts`）。

---

## 0. 开工前必须锁定的 10 项核心定案（P4-B1 ~ P4-B10）

| # | 定案 | 原因与风险规避 |
|---|---|---|
| **P4-B1** | **`rex.db` 升级 v3 → v4 仅追加纯 DDL 迁移**；默认观影环境与默认首页由启动期幂等引导函数 `ensure_bootstrap_defaults()` 写入，不写死时间戳进 SQL 迁移；`cache.db` 原地无损升 v2 → v3（仅增索引与 `api_response_cache`）。 | 保证 `v0→v4` 与 `v3→v4` 的 `sqlite_schema` 严格一致，触发升级前 `rex.db.bak-v3` 备份，保留全部 Phase 1/3 数据，且删除保护在启动与运行时统一兜底。 |
| **P4-B2** | **敏感配置零明文 & 物理分表**：`app_settings`（及 `settings_get*` / `settings://changed`）严禁存放任何 API Key、Proxy 密码、Trakt Token、自建服务密码/Token 或授权密钥；全部迁入 `service_configs` 表 + `SecretStore`（CredMan / DPAPI），并**同步注册进启动孤儿回收 `collect_referenced_secret_refs()`**。 | 当前 `player` 窗口拥有 `settings_get_all` 读权限（[storage/mod.rs:157](../../src-tauri/src/storage/mod.rs#L157)），且 `settings://changed` 全窗口广播完整 `value`。物理分表 + 窗口隔离才能守住零凭据外泄底线；漏登孤儿 GC 会导致重启后凭据被自动清空。 |
| **P4-B3** | **`capabilities/player.json` 零扩权**：Phase 4 不向 `player` 窗口新增任何写权限或浏览/设置管理命令；敏感服务配置、缓存清理、反馈记录、本地配置备份全部收敛至 `settings.json`；浏览/画板/搜索/原始文件全部收敛至 `main.json`。 | 维持 Phase 0/1/3 确立的「透明播放覆层最小权限隔离」防线，防止播放器窗口被用来读写配置或枚举本机磁盘。 |
| **P4-B4** | **原始文件浏览禁止前端传任意路径**：`raw_files_list` 与 `playback_start_raw_file` 仅接受 `(rootKind, rootId, relSegments[])`，其中 `rootId` 必须指向已登记的 `smb_shares` 或经 Win32 原生对话框挑选并校验的 `local_folders`；逐段复用 `validate_smb_segment`，拒绝 Reparse Point 与根外逃逸，返回 DTO 绝不暴露本机绝对路径或 UNC。 | 阻断路径穿越、UNC 注入（NTLM 哈希泄露）、NTFS ADS（`:`）、DOS 设备名、系统盘根目录遍历以及恶意 `.m3u/.edl` 播放展开。 |
| **P4-B5** | **自定义头像与插件外部图统一走受控 `rex-img://`**：环境自定义头像由 Rust 校验栅格魔数（禁 SVG、≤2 MiB、缩放 ≤512×512）后存入受控 `%LOCALAPPDATA%/avatars/<envId>.<ext>`，通过 `rex-img://localhost/avatar/<envId>` 提供；插件外部海报建议经 `rex-img://localhost/ext` 复用 `RexNetService` DNS-pinned SSRF 守卫与 `image_cache`。 | 消除 `custom_avatar_path` 任意本地文件读取风险，同时闭合 Phase 3 B4 遗留的「插件返回私网/回环图片 URL 触发 WebView2 旁路请求」缺口。 |
| **P4-B6** | **窗口几何由 Rust 原生事件权威采集，物理像素持久化 + 多显示器工作区钳位**：最小化（`IsIconic`）跳过写入；最大化（`IsZoomed`）仅更新标志不覆盖常规矩形；恢复时检查当前显示器 `rcWork` 可见交集，原副屏拔出后自动居中回主屏。 | 防止 Windows 最小化坐标 `(-32000, -32000)` 写坏数据库、防止副屏断开后窗口飘出屏幕不可见、规避混合 DPI 逻辑坐标跳变。 |
| **P4-B7** | **首页配置导入导出与订阅严格白名单校验**：导入 JSON 硬上限 `1 MiB`、嵌套深度 `≤16`、区块 `≤64`、明确 `schemaVersion: 1`、拒绝 `__proto__`/`constructor`/`prototype`、禁止通过导入配置安装脚本或注入代码/URL；订阅拉取强制经由 `RexNetService`（HTTPS、`.no_proxy()`、DNS-pinned SSRF 守卫）。 | 防止恶意分享配置导致原型污染、XSS/SSRF、OOM 或绕过模块审核链路执行脚本。 |
| **P4-B8** | **分类缓存清理严守「禁区」**：任何缓存清理（含 `allSafe`）**绝对不得触碰** `rex.db::script_storage`（`Widget.storage`）、`imported-scripts/`、`avatars/`、活跃播放会话的临时字幕及用户业务表；`scriptResults` 清理必须先递增 `script_cache_epochs`。 | 遵守 Phase 3 B2/B6 持久存储语义，避免在途调用回写脏缓存或误删已安装插件与用户数据。 |
| **P4-B9** | **Drivemby 增量查询接口必须具备协议缺口降级能力**：`get_similar`、`get_person_detail`、`get_person_items`、`get_upcoming`、`get_genres` 全部使用宽松逐项解码 + `api_response_cache` 离线缓存；`404/405/501` 降级为空结果与 `capabilitySupported: false`，绝不阻塞详情页/人物页/日历页渲染；`PersonDto` 增量补齐 `primaryUrl`。 | 依据 [01-drivemby-and-sources.md §3.1](../specs/01-drivemby-and-sources.md#L104)，Drivemby 公开契约未承诺独立人物端点与 `/Shows/Upcoming`，必须把降级当成正常路径设计。 |
| **P4-B10** | **跨窗口同步以 Rust + 单调 `rev` 为唯一真源（防回环）**：前端 Store 仅为只读投影，事件监听按 `ev.rev <= localRev` 丢弃重复/乱序回包，严禁在事件回调或 `useEffect` 中回写后端；搜索强制引入单调 `RequestSeq` + Windows IME 组合守卫；补齐 Vitest + jsdom 前端测试基线。 | 彻底杜绝双窗口（`main` / `settings`）并发改写死循环、中文输入法回车误提交、慢插件搜索覆盖快结果等高频 UI 缺陷。 |

---

## 1. SQLite Schema 演进（`rex.db` v3 → v4，`cache.db` v2 → v3）

沿用 Phase 1 连接与事务铁律（[db.rs](../../src-tauri/src/storage/db.rs#L1-L39)）：单写线程 `db-writer` + `BEGIN IMMEDIATE`、2 连接只读池 `query_only=ON`、每连接 `foreign_keys=ON` / `trusted_schema=OFF` / `busy_timeout=5000`；**严禁修改已发布的 v1/v2/v3 迁移 SQL**，升级前自动执行 `VACUUM INTO 'rex.db.bak-v3'`，高版本数据库触发 `storage.downgradeBlocked`。

所有时间戳统一为 UTC Unix 毫秒 `INTEGER`（`*_at`）；所有 64 位 ticks / 字节数在 IPC 边界继续强制使用 [error.rs](../../src-tauri/src/error.rs#L116-L273) 中的 `Ticks` / `Bytes` 十进制字符串 newtype（B4）；所有可编辑配置表的 `rev` 必须经 `check_safe_rev()` 保持在 `0..=2^53-1` 内。

### 1.1 `rex.db` Migration v4 完整 DDL

在 `src-tauri/src/storage/db.rs` 中将 `LATEST_MAIN_SCHEMA_VERSION` 升至 `4`，向 `MAIN_MIGRATIONS` 追加 `Migration { version: 4, sql: ... }`：

```sql
-- ============================================================================
-- rex.db v4: Environments, Home Boards, Search History, Watch/Downloads,
--            Window States, Feedback, Local Folders, and Service Configs
-- ============================================================================

CREATE TABLE environments (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL CHECK(length(trim(name)) > 0 AND length(name) <= 64),
    avatar_id TEXT NOT NULL DEFAULT 'avatar-1',
    -- Controlled relative filename inside `%LOCALAPPDATA%/avatars/` ONLY (NEVER an arbitrary OS path).
    custom_avatar_path TEXT,
    -- Nullable to break the FK cycle with home_boards; cleared before deleting an environment.
    active_board_id TEXT,
    sidebar_config_json TEXT NOT NULL DEFAULT '{}',
    last_route_json TEXT NOT NULL DEFAULT '{"name":"home"}',
    sort_order INTEGER NOT NULL DEFAULT 0,
    rev INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE INDEX idx_environments_sort
    ON environments(sort_order, created_at);

CREATE TABLE home_boards (
    id TEXT PRIMARY KEY,
    environment_id TEXT NOT NULL REFERENCES environments(id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK(length(trim(name)) > 0 AND length(name) <= 80),
    source_type TEXT NOT NULL DEFAULT 'custom' CHECK(source_type IN ('custom','subscribed')),
    source_url TEXT,
    locked INTEGER NOT NULL DEFAULT 0 CHECK(locked IN (0, 1)),
    schema_version INTEGER NOT NULL DEFAULT 1,
    sections_json TEXT NOT NULL DEFAULT '[]',
    last_synced_at INTEGER,
    last_sync_error TEXT,
    sort_order INTEGER NOT NULL DEFAULT 0,
    rev INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    CHECK(
        (source_type = 'custom' AND source_url IS NULL)
        OR (source_type = 'subscribed' AND source_url IS NOT NULL AND length(trim(source_url)) > 0)
    )
);

CREATE INDEX idx_home_boards_env_sort
    ON home_boards(environment_id, sort_order, created_at);

CREATE TABLE search_history (
    id TEXT PRIMARY KEY,
    environment_id TEXT NOT NULL REFERENCES environments(id) ON DELETE CASCADE,
    query TEXT NOT NULL CHECK(length(trim(query)) > 0 AND length(query) <= 200),
    query_norm TEXT NOT NULL,
    source_scope TEXT NOT NULL DEFAULT 'all',
    created_at INTEGER NOT NULL,
    UNIQUE(environment_id, query_norm, source_scope)
);

CREATE INDEX idx_search_history_env_recent
    ON search_history(environment_id, created_at DESC);

CREATE TABLE subscriptions (
    id TEXT PRIMARY KEY,
    environment_id TEXT NOT NULL REFERENCES environments(id) ON DELETE CASCADE,
    source_kind TEXT NOT NULL CHECK(source_kind IN ('drivemby','rexscript','tmdb','self_hosted')),
    catalog_id TEXT REFERENCES catalogs(id) ON DELETE SET NULL,
    install_id TEXT REFERENCES installed_modules(install_id) ON DELETE SET NULL,
    external_id TEXT NOT NULL,
    media_type TEXT NOT NULL CHECK(media_type IN ('movie','tv','anime','other')),
    title TEXT NOT NULL CHECK(length(trim(title)) > 0 AND length(title) <= 200),
    poster_url TEXT,
    tmdb_id TEXT,
    imdb_id TEXT,
    status TEXT NOT NULL DEFAULT 'watching' CHECK(status IN ('watching','upcoming','completed','paused')),
    next_air_date TEXT,
    next_season INTEGER,
    next_episode INTEGER,
    notify_enabled INTEGER NOT NULL DEFAULT 1 CHECK(notify_enabled IN (0, 1)),
    metadata_json TEXT NOT NULL DEFAULT '{}',
    rev INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    UNIQUE(environment_id, source_kind, external_id)
);

CREATE INDEX idx_subscriptions_env_status
    ON subscriptions(environment_id, status, next_air_date);

CREATE TABLE episode_reminders (
    id TEXT PRIMARY KEY,
    subscription_id TEXT REFERENCES subscriptions(id) ON DELETE CASCADE,
    catalog_id TEXT REFERENCES catalogs(id) ON DELETE SET NULL,
    item_id TEXT,
    series_title TEXT NOT NULL CHECK(length(trim(series_title)) > 0 AND length(series_title) <= 200),
    season_number INTEGER,
    episode_number INTEGER,
    air_at INTEGER,
    remind_offset_min INTEGER NOT NULL DEFAULT 0 CHECK(remind_offset_min >= -1440 AND remind_offset_min <= 1440),
    trigger_kind TEXT NOT NULL DEFAULT 'air_date' CHECK(trigger_kind IN ('air_date','library_arrival','both')),
    status TEXT NOT NULL DEFAULT 'pending' CHECK(status IN ('pending','notified','dismissed','snoozed')),
    notified_at INTEGER,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE INDEX idx_episode_reminders_due
    ON episode_reminders(status, air_at);

CREATE TABLE downloads (
    id TEXT PRIMARY KEY,
    environment_id TEXT REFERENCES environments(id) ON DELETE SET NULL,
    source_kind TEXT NOT NULL CHECK(source_kind IN ('drivemby','smb','local','rexscript')),
    catalog_id TEXT REFERENCES catalogs(id) ON DELETE SET NULL,
    item_id TEXT,
    media_source_id TEXT,
    title TEXT NOT NULL CHECK(length(trim(title)) > 0 AND length(title) <= 240),
    subtitle TEXT,
    poster_url TEXT,
    -- Relative path under controlled downloads root ONLY (never arbitrary OS path).
    local_rel_path TEXT,
    status TEXT NOT NULL DEFAULT 'queued' CHECK(status IN ('queued','downloading','paused','completed','failed','cancelled')),
    total_bytes INTEGER NOT NULL DEFAULT 0 CHECK(total_bytes >= 0),
    downloaded_bytes INTEGER NOT NULL DEFAULT 0 CHECK(downloaded_bytes >= 0),
    error_message TEXT,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    completed_at INTEGER
);

CREATE INDEX idx_downloads_status
    ON downloads(status, created_at DESC);

CREATE TABLE window_states (
    window_label TEXT PRIMARY KEY CHECK(window_label IN ('main','settings','player')),
    x INTEGER,
    y INTEGER,
    width INTEGER NOT NULL CHECK(width > 0),
    height INTEGER NOT NULL CHECK(height > 0),
    maximized INTEGER NOT NULL DEFAULT 0 CHECK(maximized IN (0, 1)),
    last_settings_pane TEXT,
    scale_factor_milli INTEGER NOT NULL DEFAULT 1000 CHECK(scale_factor_milli >= 500 AND scale_factor_milli <= 8000),
    updated_at INTEGER NOT NULL
);

CREATE TABLE feedback_records (
    id TEXT PRIMARY KEY,
    category TEXT NOT NULL CHECK(category IN ('bug','feature','playback','ui','other')),
    title TEXT NOT NULL CHECK(length(trim(title)) > 0 AND length(title) <= 120),
    content TEXT NOT NULL CHECK(length(trim(content)) > 0 AND length(content) <= 8000),
    contact TEXT,
    attachments_json TEXT NOT NULL DEFAULT '[]',
    diagnostics_json TEXT,
    status TEXT NOT NULL DEFAULT 'saved_local' CHECK(status IN ('draft','saved_local','submitted','closed')),
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE INDEX idx_feedback_records_created
    ON feedback_records(created_at DESC);

-- Explicit user-authorized local media folders for Raw Files browser & Libraries.
CREATE TABLE local_folders (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL CHECK(length(trim(name)) > 0 AND length(name) <= 100),
    root_path TEXT NOT NULL UNIQUE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    rev INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE INDEX idx_local_folders_sort
    ON local_folders(sort_order, created_at);

-- Non-catalog sensitive service configurations (AI Subtitles, Reverse Proxy,
-- Self-hosted Subscriptions, Trakt, PRO License). Plaintext secrets NEVER live here;
-- secret_ref / secondary_secret_ref point to Windows CredMan / DPAPI SecretStore.
CREATE TABLE service_configs (
    service_id TEXT PRIMARY KEY,
    service_kind TEXT NOT NULL CHECK(service_kind IN ('ai_subtitles','reverse_proxy','self_hosted_sub','trakt','pro_license')),
    config_json TEXT NOT NULL DEFAULT '{}',
    secret_ref TEXT,
    secondary_secret_ref TEXT,
    masked_hint TEXT,
    rev INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL
);

CREATE INDEX idx_service_configs_kind
    ON service_configs(service_kind);
```

### 1.2 表间不变量与启动期维护

1. **避免双向外键死锁**：`home_boards.environment_id` 引用 `environments(id) ON DELETE CASCADE`；`environments.active_board_id` 不设硬外键（避免 SQLite 循环 FK 阻断插入/删除），改由写事务强制维护：
   - 切换或删除画板时，在同一 `BEGIN IMMEDIATE` 事务中检查 `active_board_id` 是否指向被删画板，若是则自动切向同环境下 `sort_order` 最小的剩余画板。
   - **最少保留不变量**：禁止删除最后一个环境（返回 `environment.cannotDeleteLast`）；禁止删除某环境下的最后一个画板（返回 `board.cannotDeleteLast`）。
2. **幂等启动引导（`db.ensure_bootstrap_defaults()`）**：在 `lib.rs::setup` 完成 DB 打开迁移后、窗口展示前执行：
   - 若 `environments` 表为空，创建默认观影环境（`id = "env-default"`, `name = "默认环境"`, `avatar_id = "avatar-1"`）与默认首页画板（`id = "board-default"`, `name = "首页"`, 预设核心区块：`fullWidthWatchProgress` 继续观看 + `fullWidthPoster` 最近添加 + `posterWall` 电影/剧集），并回填 `active_board_id = "board-default"` 与 `app_settings["interface.activeEnvironmentId"]`。
   - 若某环境存在但 `home_boards` 为空或 `active_board_id` 失效，自动修复指向该环境首个画板（或补建默认画板）。
3. **搜索历史去重与上限裁剪**：
   - `query_norm = query.trim().to_lowercase()`。
   - 写入采用 `INSERT ... ON CONFLICT(environment_id, query_norm, source_scope) DO UPDATE SET query = excluded.query, created_at = excluded.created_at`，紧接着在同一事务中裁剪超出每环境上限 **100 条** 的最旧记录。
4. **启动孤儿回收必扩项（Hard Gate）**：
   - `Db::collect_referenced_secret_refs()`（[db.rs:1138](../../src-tauri/src/storage/db.rs#L1138)）**必须新增以下两条查询**，否则重启时 `SecretStore::cleanup_orphans` 会误删 Phase 4 凭据：
     - `SELECT secret_ref FROM service_configs WHERE secret_ref IS NOT NULL`
     - `SELECT secondary_secret_ref FROM service_configs WHERE secondary_secret_ref IS NOT NULL`
   - 启动时同步扫描 `%LOCALAPPDATA%/avatars/`，删除未被任何 `environments.custom_avatar_path` 引用的孤儿头像文件。

### 1.3 `cache.db` 增量演进（v2 → v3）

保持 `cache.db` 的独立可重建特性，新增原地无损升级分支（`current_version == 2 → 3`，完整保留 `media_items`、`image_cache`、`script_results`）：

```sql
CREATE INDEX IF NOT EXISTS idx_cache_image_lru
    ON image_cache(last_accessed_at);

CREATE INDEX IF NOT EXISTS idx_cache_image_exp
    ON image_cache(expires_at);

CREATE TABLE IF NOT EXISTS api_response_cache (
    cache_key TEXT PRIMARY KEY,
    catalog_id TEXT NOT NULL,
    endpoint_kind TEXT NOT NULL CHECK(endpoint_kind IN ('similar','person_detail','person_items','upcoming','genres')),
    payload_json TEXT NOT NULL,
    stored_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_api_response_cache_cat_exp
    ON api_response_cache(catalog_id, expires_at);
```

- **重建联动约束**：当 `open_or_rebuild_cache` 因损坏触发重建时，同步清理 `%LOCALAPPDATA%/image-cache/` 孤儿文件；遇到 `storage.busy` 或权限拒绝时**禁止删库重建**，直接上报错误（沿用 Phase 3 B6）。

---

## 2. 设置系统扩展、白名单治理与敏感凭据边界

### 2.1 `app_settings` 白名单全量映射（覆盖 6 分组 18 设置页）

将 [storage/mod.rs](../../src-tauri/src/storage/mod.rs#L15-L24) 中原有的 8 个键位保留向后兼容，按强类型校验矩阵扩展。**所有写入均须经过 Rust 侧 `validate_setting_value()` 规范化序列化后才落库**，拒绝未知键（`settings.unknownKey`）与非法类型/越界值（`validation.invalidArg`）。

| 所属分组与设置页 | Key（`ALLOWED_SETTING_KEYS`） | 类型与强校验规则 | 默认值 | `player` 可读 |
|---|---|---|---|---|
| **首组 · Rex PRO** | `pro.bannerDismissed` | `bool` | `false` | 否 |
| **首组 · 存储与缓存** | `cache.imageMaxSizeMb` | `u32` (`100..=10240`) | `1024` | 否 |
| | `cache.videoCacheMaxSizeMb` | `u32` (`256..=51200`) | `2048` | 是 |
| | `cache.autoCleanExpired` | `bool` | `true` | 否 |
| **首组 · iCloud / 同步** | `sync.enabled` | `bool`（Windows 标注为本地快照备份开关） | `false` | 否 |
| | `sync.includeBoards` | `bool` | `true` | 否 |
| | `sync.includeSettings` | `bool` | `true` | 否 |
| | `sync.includeWatchState` | `bool` | `true` | 否 |
| | `sync.lastBackupAt` | `Option<i64>` (`>= 0`) | `null` | 否 |
| **首组 · Trakt** | *(全部配置与 Token 走 `service_configs('trakt')`)* | 见 §2.2 | — | 否 |
| **播放体验 · 播放** | `player.defaultVolume` *(既有)* | `u8` (`0..=100`) | `80` | 是 |
| | `player.hwdec` *(既有)* | `"auto" \| "d3d11va" \| "no"` | `"auto"` | 是 |
| | `player.autoSkipIntro` *(既有，兼容)* | `bool` | `false` | 是 |
| | `player.autoSkipCredits` *(既有，兼容)* | `bool` | `false` | 是 |
| | `player.smbDirectUncFallback` *(既有，诊断)* | `bool` | `false` | 否 |
| | `player.showStartupSpecHud` | `bool` | `true` | 是 |
| | `player.startupLoadingAnimation` | `bool` | `true` | 是 |
| | `player.showRemainingTime` | `bool` | `false` | 是 |
| | `player.alwaysPlayFromStart` | `bool` | `false` | 是 |
| | `player.demuxerCacheMb` | `u32` (`32..=2048`) | `256` | 是 |
| | `player.preloadDetail` | `bool` | `true` | 否 |
| | `player.preloadNextEpisode` | `bool` | `true` | 是 |
| | `player.exactSeek` | `bool` | `true` | 是 |
| | `player.timelinePreview` | `bool` | `true` | 是 |
| | `player.skipIntroMode` | `"off" \| "manual" \| "auto"` | `"manual"` | 是 |
| | `player.skipCreditsMode` | `"off" \| "manual" \| "auto"` | `"manual"` | 是 |
| | `player.skipClipsMode` | `"off" \| "manual" \| "auto"` | `"off"` | 是 |
| | `player.skipAutoNotice` | `"before" \| "after" \| "none"` | `"before"` | 是 |
| | `player.skipKeepManualAfterCancel` | `bool` | `true` | 是 |
| | `player.skipSourcesOrder` | `Vec<SkipSource>`（去重、仅允许 `manual\|emby\|theintrodb\|introdb\|publicmetadb`） | 5 项默认序 | 是 |
| | `player.skipSourcesEnabled` | `Map<SkipSource, bool>`（严格键白名单） | 全 `true` | 是 |
| **播放体验 · 音画** | `video.aspectMode` | `"fit" \| "fill" \| "stretch" \| "original"` | `"fit"` | 是 |
| | `video.hdrMode` | `"auto" \| "force_hdr" \| "sdr_tonemap"` | `"auto"` | 是 |
| | `video.sdrToHdr` | `bool` | `false` | 是 |
| | `video.dynamicToneMapping` | `"auto" \| "bt.2446a" \| "spline" \| "reinhard" \| "hable" \| "clip"` | `"auto"` | 是 |
| | `video.enhancement` | `"off" \| "cas" \| "anime4k_fast" \| "anime4k_hq"` | `"off"` | 是 |
| | `audio.engine` | `"wasapi" \| "wasapi_exclusive" \| "auto"` | `"wasapi"` | 是 |
| | `audio.spatialAudio` | `bool` | `false` | 是 |
| | `audio.preferredLang` | `String`（非空、≤16 ASCII BCP-47） | `"zh-CN"` | 是 |
| | `subtitle.preferredLang` | `String`（非空、≤16 ASCII BCP-47） | `"zh-CN"` | 是 |
| | `subtitle.secondaryLang` | `Option<String>`（≤16 ASCII BCP-47） | `null` | 是 |
| | `subtitle.fontSize` | `u16` (`12..=72`) | `36` | 是 |
| | `subtitle.color` | `#RRGGBB`（严格 7 字符十六进制） | `"#FFFFFF"` | 是 |
| | `subtitle.strokeWidth` | `f64`（有限数 `0.0..=6.0`） | `1.5` | 是 |
| | `subtitle.bgOpacity` | `f64`（有限数 `0.0..=1.0`） | `0.45` | 是 |
| | `subtitle.positionY` | `u8` (`0..=100`) | `90` | 是 |
| | `subtitle.imageScale` | `f64`（有限数 `0.5..=2.0`） | `1.0` | 是 |
| | `subtitle.useEmbeddedStyle` | `bool` | `true` | 是 |
| | `subtitle.hdrSubtitlePeakNits` | `u16` (`100..=1000`) | `203` | 是 |
| **播放体验 · 操控** | `controls.seekBackwardSecs` | `u16` (`1..=120`) | `10` | 是 |
| | `controls.seekForwardSecs` | `u16` (`1..=120`) | `15` | 是 |
| | `controls.doubleClickFullscreen` | `bool` | `true` | 是 |
| | `controls.defaultRate` | 枚举 `{0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0}` | `1.0` | 是 |
| | `controls.longPressRate` | `f64`（有限数 `1.25..=4.0`） | `2.0` | 是 |
| | `controls.shortcuts` | **8 项可录制动作强类型对象**（校验见下方） | 见下方 | 是 |
| **播放体验 · AI 字幕** | `aiSubtitle.asrModel` | `"none" \| "whisper-tiny" \| "whisper-base" \| "whisper-small" \| "whisper-medium" \| "whisper-large-v3-turbo"` | `"none"` | 是 |
| | `aiSubtitle.sourceLang` | `String`（`"auto"` 或 ≤16 BCP-47） | `"auto"` | 是 |
| | `aiSubtitle.targetLang` | `String`（≤16 BCP-47） | `"zh-CN"` | 是 |
| | `aiSubtitle.translateMode` | `"off" \| "system" \| "ai"` | `"off"` | 是 |
| | `aiSubtitle.displayMode` | `"translated_only" \| "orig_plus_trans" \| "trans_plus_orig"` | `"orig_plus_trans"` | 是 |
| | `aiSubtitle.bilingualRules` | `String`（≤2000 字符，禁止控制符） | `""` | 否 |
| | *(服务商 URL / 模型 / API Key 走 `service_configs('ai_subtitles')`)* | 见 §2.2 | — | 否 |
| **播放体验 · 弹幕偏好** *(跨页共享)* | `danmu.enabled` | `bool` | `true` | 是 |
| | `danmu.opacity` | `f64` (`0.1..=1.0`) | `0.85` | 是 |
| | `danmu.maxLines` | `u8` (`1..=20`) | `8` | 是 |
| | `danmu.lineSpacing` | `u8` (`0..=24`) | `6` | 是 |
| | `danmu.allowTop` / `allowBottom` / `allowScroll` / `convertFixedToScroll` | `bool` | `true/true/true/false` | 是 |
| | `danmu.keywordFilters` | `Vec<String>`（≤200 项，单项非空 ≤64 字符） | `[]` | 是 |
| **使用偏好 · 数据与资源** | `library.defaultCatalogId` *(既有)* | `Option<String>`（≤64 字符） | `null` | 否 |
| | `data.metadataLang` / `posterLang` / `logoLang` | `String`（≤16 BCP-47） | `"zh-CN"` | 否 |
| | `data.primarySource` | `"drivemby" \| "tmdb" \| "rexscript"` | `"drivemby"` | 否 |
| | `data.aggregationPriority` | `Vec<"drivemby" \| "tmdb" \| "rexscript">`（去重 ≤3） | `["drivemby","tmdb","rexscript"]` | 否 |
| | `data.sourceSortOrder` | `"quality" \| "bitrate" \| "size" \| "name" \| "origin"` | `"quality"` | 否 |
| | `data.useServerThumbnails` | `bool` | `true` | 是 |
| **使用偏好 · 模块** | *(既有 Phase 3 `installed_modules` / `script_sources` / `tmdb_config`)* | 另增 `rexscript_reorder_modules` | — | 否 |
| **使用偏好 · 外观与交互** | `appearance.theme` *(既有)* | `"system" \| "dark" \| "light"` | `"dark"` | 是 |
| | `appearance.language` *(既有)* | `"zh-CN" \| "zh-Hans" \| "en"`（≤16 字符） | `"zh-CN"` | 是 |
| | `interface.restoreLastTab` | `bool` | `true` | 否 |
| | `interface.reducedMotion` | `"system" \| "on" \| "off"` | `"system"` | 是 |
| | `interface.reducedTransparency` | `bool` | `false` | 是 |
| | `interface.heroArtworkMode` | `"backdrop" \| "textless_poster" \| "auto"` | `"auto"` | 否 |
| | `interface.trailerAutoplay` | `"off" \| "muted" \| "on"` | `"off"` | 否 |
| | `interface.iconPack` | `"default" \| "minimal" \| "classic"` | `"default"` | 否 |
| | `interface.showResourceBadges` | `bool` | `true` | 是 |
| | `interface.lockHomeBoard` | `bool` | `false` | 否 |
| | `interface.sidebarShowSubscription` | `"auto" \| "show" \| "hide"` | `"auto"` | 否 |
| | `interface.sidebarShowDownload` | `"auto" \| "show" \| "hide"` | `"auto"` | 否 |
| | `interface.activeEnvironmentId` | `Option<String>`（≤64 字符） | `null` | 否 |
| **服务 · 剧集提醒** | `reminders.enabled` | `bool` | `false` | 否 |
| | `reminders.defaultTime` | `"HH:MM"`（严格 `00:00..=23:59`） | `"20:00"` | 否 |
| | `reminders.notifyOnAirDate` / `notifyOnLibraryArrival` | `bool` | `true` / `true` | 否 |
| | `reminders.advanceMinutes` | `u16` (`0..=1440`) | `0` | 否 |
| **服务 · 反向代理** | `proxy.enabled` *(总开关；规则与密码走 `service_configs`)* | `bool` | `false` | 否 |
| **服务 · 自建服务订阅** | *(走 `service_configs('self_hosted_sub')`)* | 见 §2.2 | — | 否 |
| **应用 · PRO 与授权** | *(走 `service_configs('pro_license')`)* | 见 §2.2 | — | 否 |
| **应用 · 反馈与改进** | *(走 `feedback_records` 表)* | 见 §1.1 / §3.1 | — | 否 |
| **应用 · 重新认识 Rex** | `onboarding.completed` | `bool` | `false` | 否 |
| | `onboarding.lastShownVersion` | `Option<String>`（≤32 字符） | `null` | 否 |
| **关于 · 关于 Rex** | *(只读 `app_get_about_info`)* | 见 §3.1 | — | 否 |

**`controls.shortcuts` 专项校验约束**：
- 结构体使用 `#[serde(deny_unknown_fields)]`，仅允许 8 个固定动作键（对齐 [03-ui-ux-and-player.md §5](../specs/03-ui-ux-and-player.md#L168)）：
  - `playPause`: `"Space"`，`seekBackward`: `"ArrowLeft"`，`seekForward`: `"ArrowRight"`，`volumeUp`: `"ArrowUp"`，`volumeDown`: `"ArrowDown"`，`previousEpisode`: `null`，`nextEpisode`: `null`，`captureFrame`: `"Ctrl+'"`（Windows 适配 macOS `⌘'`）。
- 规范化修饰键顺序为 `Ctrl+Alt+Shift+<Key>`；单键长度 `≤32` 字符。
- **保留键拒绝**（`settings.shortcutReserved`）：禁止绑定 `Escape`、`Alt+F4`、`Ctrl+W`、`Ctrl+Q`、`Alt+ArrowLeft`、`Alt+ArrowRight`、`F11`、`Tab`、`Shift+Tab`、`PrintScreen`。
- **动作冲突拒绝**（`settings.shortcutConflict`，附 `details: { conflictingAction }`）：同一非空键位不得同时映射到两个动作；前端提示用户确认替换后，将冲突项置 `null` 再一次性提交。

**`player` 窗口读取裁剪**：
- `settings_get` / `settings_get_all` 对 `window.label() == "player"` 仅返回上表标记为 **`player` 可读 = 是** 的白名单子集；其余设置键对 `player` 返回 `auth.forbiddenWindow`（`settings_get`）或在 `settings_get_all` 中过滤剔除。
- `settings_set` 广播 `settings://changed` 时：若该键标记为 `player` 不可读，则**仅 `emit_to("main", ...)` 与 `emit_to("settings", ...)`**，不向 `player` 广播。

### 2.2 敏感凭据边界（`SecretStore` + `service_configs`）

在 [storage/secrets.rs](../../src-tauri/src/storage/secrets.rs#L34-L56) 扩展 `SecretKind`：

| `SecretKind` 枚举变体 | CredMan TargetName 段 | 所属 `service_configs` | 脱敏提示（`maskedHint`）规则 |
|---|---|---|---|
| `AiSubtitleApiKey` | `ai-subtitle-api-key` | `service_id = "ai_subtitles"` | 长度 ≥12 时 `••••` + 末 4 位；否则 `••••` |
| `ReverseProxyPassword` | `reverse-proxy-password` | `service_id = "proxy:<uuid>"` | **恒为 `null`（绝不展示密码前后缀）** |
| `TraktAccessToken` | `trakt-access-token` | `service_id = "trakt"` (`secret_ref`) | 恒为 `null`（仅返回 `hasSecret: bool`） |
| `TraktRefreshToken` | `trakt-refresh-token` | `service_id = "trakt"` (`secondary_secret_ref`) | 恒为 `null` |
| `SelfHostedSecret` | `self-hosted-secret` | `service_id = "self_hosted_sub"` | API Token 末 4 位；密码恒为 `null` |
| `ProLicenseSecret` | `pro-license-secret` | `service_id = "pro_license"` | 末 4 位或 `null` |

**硬约束**：
1. 写入顺序严格遵循 Phase 1 §3：**先用新随机 `opaqueId`（UUID）写入 `SecretStore`（CredMan / DPAPI 溢出，绝不落明文文件）→ 再在 `BEGIN IMMEDIATE` 中以 `expectedRev` CAS 更新 `service_configs` → 事务成功后删除旧 `secret_ref`；若事务失败则回滚清理新写入的凭据**。
2. 删除顺序相反：**先删 `service_configs` 行 → 再调用 `SecretStore::delete`**。
3. 接收前端传入凭据后立即包裹 `Zeroizing<String>`，全链路禁止 `Debug` 打印或写日志；`sanitize_log_message` 同步覆盖 `Authorization:`、`X-API-Key:`、`proxy_auth` 等常见头与 URL userinfo。
4. **反向代理隔离原则**：`reverse_proxy` 配置仅作用于用户显式绑定的 `catalogId` 列表（`DrivembyRegistry` 为绑定了代理的目录构造独立 `reqwest::Client`）。**绝不将反向代理注入 `RexNetService`（Phase 3 RexScript 客户端保持 `.no_proxy()`）或 `127.0.0.1` 本地回环代理。**

### 2.3 跨窗口事件同步与防回环契约

| 事件名 | 目标窗口 | 载荷结构（均不含明文凭据） | 触发源与消费动作 |
|---|---|---|---|
| `settings://changed` | `main`, `settings`（仅 `player` 可读键额外发 `player`） | `{ key, value, rev, sourceWindow }` | `settings_set` / `settings_set_batch` / `settings_reset_group` 提交后发射；前端按 `ev.rev > localRev` 幂等合并进 `appStore.settingsMap` |
| `service-config://changed` | `main`, `settings` | `{ serviceId, serviceKind, hasSecret, rev }` | `service_config_upsert/delete` 后发射；触发 Settings/Sidebar 订阅可见性及状态刷新 |
| `environment://changed` | `main`, `settings` | `{ action, environmentId, activeEnvironmentId, rev }` | `environment_*` 变更后发射；`main` 刷新环境列表与侧栏配置 |
| `board://changed` | `main`, `settings` | `{ action, environmentId, boardId, rev }` | `board_*` 变更后发射；`main` 使 React Query `["boards", envId]` 失效重拉 |
| `rexscript://modules-changed` *(既有)* | `main`, `settings` | `{ action, installId?, sourceId? }` | Phase 4 在 `main` 的 `eventBridge.ts` 新增监听，使模块列表、发现页、搜索源与首页脚本区块同步刷新 |
| `cache://cleared` | `main`, `settings` | `{ category, freedBytes }` | `cache_clear_category` 后发射；`main` 按分类清理 React Query 对应缓存并刷新图片 |
| `library://sources-changed` | `main`, `settings` | `{ kind: "catalog"\|"smb"\|"local_folder", action, id }` | 目录/SMB/本地文件夹变更后发射，双窗口同步刷新列表 |
| `settings://navigate` | `settings` | `{ pane }` | `open_settings_window(pane)` 在设置窗已打开时发射，切换目标设置页 |

**防回环四项规则**：
1. Rust 是唯一真源；所有写命令返回提交后的最新记录（含新 `rev`），前端用返回值直接更新镜像。
2. 前端所有 `apply*Event` 均为纯内存投影（严禁再触发任何 `invoke` 写命令）。
3. 前端在应用 `settings://changed`、`environment://changed`、`board://changed` 时执行 **单调 `rev` 守卫**（`if (ev.rev <= currentRev) return;`），防止自己发出的写入回声覆盖更新的本地状态或引发重渲染抖动。
4. 遇到 `storage.conflict` 时，统一重新拉取权威快照覆盖前端状态并提示用户（沿用 [SettingsWindow.tsx:145](../../src/pages/SettingsWindow.tsx#L145) 范式）。

---

## 3. 新增 Tauri Commands 契约与 `capabilities/*.json` 最小权限边界

### 3.1 完整命令清单、错误码与四文件权限矩阵

每新增一个命令，**必须四处同步登记**：① `src-tauri/build.rs`（`AppManifest::commands`）、② `src-tauri/src/lib.rs`（`generate_handler!`）、③ 对应 `src-tauri/capabilities/*.json`、④ 命令体首行调用 `require_window_label(&window, ...)`。

| 权限文件 (`windows`) | 新增 / 变更命令签名（`camelCase` IPC 入参） | 核心校验与专属错误码 |
|---|---|---|
| **`player.json`** (`["player"]`) | **无新增命令**（`open_settings_window` 仅允许无参或白名单 `pane` 跳转；`settings_get*` 按 §2.1 裁剪） | 严格零扩权；调用任何非允许命令返回 `auth.forbiddenWindow` |
| **`main-settings.json`** (`["main", "settings"]`) | `open_settings_window(pane?: SettingsPaneId)` *(向后兼容扩展)*<br>`window_get_state()`<br>`app_get_about_info()`<br>`settings_set_batch({ items })`<br>`environment_list()`<br>`environment_create({ name, avatarId? })`<br>`environment_update({ id, name?, avatarId?, sidebarConfig?, expectedRev })`<br>`environment_delete({ id })`<br>`environment_set_active({ id })`<br>`environment_reorder({ orderedIds })`<br>`environment_pick_custom_avatar({ environmentId })`<br>`board_list({ environmentId })`<br>`local_folder_list()`<br>`local_folder_pick_and_add({ name? })`<br>`local_folder_remove({ folderId })`<br>`reminder_list({ status? })`<br>`reminder_upsert(input)`<br>`reminder_dismiss({ id })` | `settings.unknownKey`, `settings.shortcutReserved`, `settings.shortcutConflict`<br>`environment.notFound`, `environment.cannotDeleteLast`, `environment.avatarInvalid`<br>`localFolder.driveRootForbidden`, `localFolder.systemDirForbidden`, `localFolder.reparsePointRejected`, `localFolder.cancelled`<br>`storage.conflict` |
| **`settings.json`** (`["settings"]`) | `window_save_settings_pane({ pane })`<br>`settings_reset_group({ group })`<br>`service_config_list({ serviceKind? })`<br>`service_config_get({ serviceId })`<br>`service_config_upsert({ serviceId, serviceKind, config, secretAction, secretValue?, secondarySecretAction?, secondarySecretValue?, expectedRev? })`<br>`service_config_delete({ serviceId })`<br>`service_config_test({ serviceId, otpCode? })`<br>`cache_get_stats()`<br>`cache_clear_category({ category })`<br>`feedback_list()`<br>`feedback_create({ category, title, content, contact?, includeDiagnostics })`<br>`feedback_delete({ id })`<br>`config_backup_export()`<br>`config_backup_import({ rawJson })`<br>`rexscript_reorder_modules({ orderedInstallIds })` | `service.invalidConfig`, `service.proxyInvalidUrl`, `service.testFailed`, `service.otpRequired`<br>`cache.clearFailed`, `cache.busy`<br>`backup.invalidFormat`, `backup.tooLarge`<br>`secrets.*`, `storage.conflict` |
| **`main.json`** (`["main"]`) | `environment_save_route({ environmentId, route })`<br>`board_create({ environmentId, name, sections? })`<br>`board_update({ boardId, name?, locked?, sections?, expectedRev })`<br>`board_detach_subscription({ boardId, expectedRev })`<br>`board_delete({ boardId })`<br>`board_reorder({ environmentId, orderedIds })`<br>`board_duplicate({ boardId, targetEnvironmentId })`<br>`board_export({ boardId })`<br>`board_import_json({ environmentId, rawJson })`<br>`board_subscribe_url({ environmentId, url, name? })`<br>`board_sync_subscribed({ boardId })`<br>`search_history_list({ environmentId, limit? })`<br>`search_history_add({ environmentId, query, sourceScope? })`<br>`search_history_delete({ id })`<br>`search_history_clear({ environmentId })`<br>`subscription_list({ environmentId, status? })`<br>`subscription_upsert(input)`<br>`subscription_delete({ id })`<br>`download_list({ environmentId? })`<br>`download_delete({ id, deleteLocalFile })`<br>`raw_files_list(RawFilesListRequest)`<br>`playback_start_raw_file(StartRawFilePlaybackRequest)`<br>`drivemby_get_similar({ catalogId, itemId, limit? })`<br>`drivemby_get_person_detail({ catalogId, personId })`<br>`drivemby_get_person_items({ catalogId, personId, params? })`<br>`drivemby_get_upcoming({ catalogId, startIndex?, limit? })`<br>`drivemby_get_genres({ catalogId, parentId?, startIndex?, limit? })` | `board.notFound`, `board.locked`, `board.subscribedReadOnly`, `board.cannotDeleteLast`, `board.importTooLarge`, `board.invalidSchema`, `board.unsupportedSchemaVersion`, `board.prototypePollutionBlocked`<br>`rawFiles.rootNotFound`, `rawFiles.outsideRoot`, `rawFiles.reparsePointRejected`, `rawFiles.unsupportedMediaType`, `rawFiles.depthExceeded`<br>`download.activeCannotDelete`, `download.outsideRoot`<br>`drivemby.*`, `rexscript.http.blockedTarget` |

### 3.2 原始文件浏览（`raw_files_list`）与本地媒体目录安全边界

```mermaid
flowchart LR
  FE["main 窗口\n{rootKind, rootId, relSegments[]}"] -->|invoke| CMD["raw_files_list / playback_start_raw_file"]
  CMD --> SEG["逐段校验 validate_smb_segment\n深度≤32, 禁 .. / : / 设备名 / 控制符"]
  SEG -->|SmbShare| SMB["查 smb_shares + WNet ensure_connected\n拼 \\?\UNC\host\share\root\segs\n验无 ReparsePoint + GetFinalPathNameByHandleW"]
  SEG -->|LocalFolder| LOC["查 local_folders\n拼 canonical_root + segs\n验无 ReparsePoint + canonicalize starts_with root"]
  SMB -->|播放| PX["SmbResolver::authorize_video\n-> 127.0.0.1 LoopbackProxy 租约\n-> MediaOrigin::LocalProxy"]
  LOC -->|播放| PC["视频扩展名白名单校验\n-> MediaOrigin::LocalFolder{folder_id, canonical_root}\n-> PlaybackCoordinator"]
```

1. **禁止任意路径入参**：前端只传 `rootKind: "smb_share" | "local_folder"`、`rootId: String`、`relSegments: Vec<String>`（空数组表示浏览已注册根目录）。不接受任何原始磁盘路径字符串或 `smb://` 字符串。
2. **本地目录仅由原生对话框登记（`local_folder_pick_and_add`）**：
   - Rust 直接调用 Win32 `IFileOpenDialog`（`FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST`，使用 `windows` crate 已启用的 `Win32_UI_Shell` + `Win32_System_Com`，无需给前端暴露通用 `tauri-plugin-dialog`）。
   - 校验所选目录：① `Path::components()` 首段必为 `Prefix::Disk` / `Prefix::VerbatimDisk`（拒绝 UNC 与设备命名空间）；② 拒绝盘符根目录（如 `C:\`、`D:\`，返回 `localFolder.driveRootForbidden`）；③ 拒绝系统与敏感目录（`%SystemRoot%`、`%ProgramFiles%`、`%ProgramFiles(x86)%`、`%ProgramData%` 以及 Rex 自身 `app_local_data_dir()`，返回 `localFolder.systemDirForbidden`）；④ 拒绝 `FILE_ATTRIBUTE_REPARSE_POINT`；⑤ `fs::canonicalize()` 后写入 `local_folders`。
3. **浏览期防穿越与防 DoS**：
   - `relSegments.len() <= 32`，每段通过 [sources/smb.rs:210](../../src-tauri/src/sources/smb.rs#L210) 的 `validate_smb_segment(seg, false)`（拒绝空段、`.`、`..`、`/`、`\`、`:`、`*?"<>|`、末尾点/空格、控制符、DOS 设备名含上标数字、超 255 字符）。
   - 打开目标目录句柄并核验无 `FILE_ATTRIBUTE_REPARSE_POINT` 且 `GetFinalPathNameByHandleW` 仍在已登记根之内（SMB 复用 `verify_final_path_within_share`，本地用盘符 + 逐段 `eq_ordinal_ignore_case` 前缀校验）。
   - 枚举运行在有界阻塞池（与 SMB 共享 15s 超时），单目录上限扫描 `5,000` 项，分页 `limit` 钳位 `1..=500`；过滤 `@eaDir`、`.DS_Store`、`Thumbs.db`、`desktop.ini`、`$RECYCLE.BIN`、`System Volume Information`；条目若是符号链接/联接点（`FILE_ATTRIBUTE_REPARSE_POINT`）直接跳过或标为 `navigable: false, playable: false`。
   - 返回的 `RawFileEntryDto` 仅含 `{ name, relSegments, isDir, sizeBytes: Bytes, modifiedAt, mediaKind, playable }`，**绝不回传宿主绝对路径或 UNC**。
4. **受控播放（`playback_start_raw_file`）**：
   - **允许播放的视频扩展名白名单**：`mkv, mp4, m4v, mov, webm, avi, ts, m2ts, mts, flv, wmv, mpg, mpeg, rmvb, vob, ogm, 3gp`。**显式拒绝播放列表与可执行后缀**（`.m3u`, `.m3u8`, `.pls`, `.edl`, `.strm`, `.lnk`, `.url`, `.exe`, `.bat`, `.ps1`），防止 mpv 展开外部引用。
   - **SMB 文件**：经 `SmbResolver::authorize_video` + `authorize_sibling_subtitle` 走既有 `127.0.0.1` `LoopbackProxy`（或诊断 UNC 回退），完全不扩大攻击面。
   - **本地媒体目录文件**：在 [player/actor.rs](../../src-tauri/src/player/actor.rs#L459) 新增 Rust 专有（不实现 `Deserialize`）的 `MediaOrigin::LocalFolder { folder_id: String, canonical_root: PathBuf }`，`validate_media_target` 校验 `canon_file.starts_with(&canonical_root)` 且为常规非重解析点文件，并**附加文件级选项 `access-references=no` 与 `load-unsafe-playlists=no`**（与非 `UserProvided` 来源同等加固）。

### 3.3 缓存分类统计与安全清理（`cache_get_stats` / `cache_clear_category`）

| 分类 ID（`CacheCategory`） | 覆盖存储位置 | 统计方式（返回 `Bytes` 字符串） | 清理动作与安全边界 | 含入 `allSafe` |
|---|---|---|---|---|
| `images` | `%LOCALAPPDATA%/image-cache/` + `cache.db::image_cache` | 目录文件字节和 + `image_cache` 行数 | 持 `CacheMaintenanceLock`，事务清空 `image_cache` 后遍历删文件（不跟随符号链接，跳过正占用文件） | 是 |
| `scriptResults` | `cache.db::script_results` | `SUM(length(CAST(payload_json AS BLOB)))` + 行数 | **必须调用 `ScriptEngineHub::clear_caches(false)`**：先递增 `script_cache_epochs('results')` 再 `DELETE FROM script_results` | 是 |
| `scriptSharedCache` | `rex.db::script_shared_cache` | `SUM(length(CAST(value_json AS BLOB)))` + 行数 | 调用 `ScriptEngineHub::clear_caches(true)` 的共享缓存分支；界面独立开关提示 | **否** |
| `mediaMetadata` | `cache.db::media_items` + `cache.db::api_response_cache` | 两表 `payload_json` 字节和 + 行数 | 事务清空两表；不影响 `user_media_state` 或 `playback_events` | 是 |
| `tempSubtitles` | `%LOCALAPPDATA%/rexscript-subtitles/` | 目录下文件字节和 | 若当前无活跃播放会话则全清，否则跳过被锁文件 | 是 |
| `videoCache` | `%LOCALAPPDATA%/video-cache/` | 目录下文件字节和 | 仅清理空闲缓存文件，跳过播放中锁定文件 | 是 |
| `downloads` | `%LOCALAPPDATA%/downloads/` + `rex.db::downloads` | 目录实测字节 + 记录数 | 存在 `status = 'downloading'` 时返回 `download.activeCannotDelete`；仅删已校验位于受控目录内的文件；UI 须二次确认 | **否** |
| `models` | `%LOCALAPPDATA%/models/` | 目录下模型权重字节和 | 仅当无 AI 识别任务运行时清理；UI 须二次确认 | **否** |
| **永久禁区** | `rex.db::script_storage`、`imported-scripts/`、`avatars/`、`rex.db` 用户表 | 不计入可清理缓存 | **任何清理指令均严禁触碰** | **禁止** |

清理完成后执行非阻塞 `PRAGMA wal_checkpoint(PASSIVE)`（不执行可能长时间锁表的 `VACUUM`）并向 `main`、`settings` 发射 `cache://cleared`。

### 3.4 Drivemby 补充查询接口与离线/失败降级策略

在 `src-tauri/src/drivemby/media_client.rs` 与 `models.rs` 中做最小增量扩展（全部复用 `send_authed`、401 单飞重登、备用域名切换、路径段 `validate_emby_path_segment` 与 `deserialize_lossy_vec`）：

1. **`PersonDto` 增量补齐头像 URI**：[models.rs:511](../../src-tauri/src/drivemby/models.rs#L511) 中 `PersonWire` 已解码 `primary_image_tag`，但 `PersonDto` 遗漏了头像字段；在 `PersonDto` 新增 `pub primary_url: Option<String>`，当 `id` 与 `primary_image_tag` 均非空时用 `build_rex_img_url(catalog_id, &id, "Primary", 0, Some(&tag))` 生成无令牌 URI（向后兼容）。
2. **`ItemsQueryParams` 增量筛选字段**：补充强类型 `person_ids: Option<Vec<String>>`、`years: Option<Vec<i32>>`、`official_ratings: Option<Vec<String>>`（各自上限 50 项、逗号拼接）。
3. **4 组新增接口契约与降级**：

| 方法与 Emby 路径 | 返回 DTO | 缓存 TTL（`api_response_cache`） | 失败 / 端点不支持（404/405/501）降级策略 |
|---|---|---|---|
| `get_similar(item_id, limit)`<br>`GET /Items/{item_id}/Similar` | `ItemListDto` (`limit` 钳位 `1..=50`，默认 20) | 30 分钟 | `404/405/501` 返回空 `ItemListDto`；网络离线优先返回未过旧缓存（可宽限 7 天只读回退），否则返回空并附降级提示，不阻断详情页 |
| `get_person_detail(person_id)`<br>`GET /Users/{uid}/Items/{person_id}` | `PersonDetailDto { id, name, overview?, birthDate?, birthPlace?, primaryUrl?, providerIds, capabilitySupported }` | 6 小时 | Drivemby 公开契约未承诺此端点：`404/400/501` 返回 `capabilitySupported: false` 的占位结构；前端优先展示导航传入的 `PersonDto` 种子信息，并自动尝试从已启用的 TMDB RexScript 模块补齐简介与头像 |
| `get_person_items(person_id, params)`<br>`GET /Users/{uid}/Items?PersonIds={person_id}` | `ItemListDto` (`Recursive=true`, `IncludeItemTypes=Movie,Series`) | 15 分钟 | 服务端不支持 `PersonIds` 或返回空时，前端可提供「按姓名在片库中搜索」回退 |
| `get_upcoming(start_index, limit)`<br>`GET /Shows/Upcoming` | `UpcomingListDto { items: Vec<ItemDto>, totalRecordCount, capabilitySupported, fromCache }` | 30 分钟 | `404/405/501` 返回 `items: [], capabilitySupported: false`；日历页自动聚合本地 `subscriptions`/`episode_reminders` + `drivemby_get_next_up` + 已启用番剧/TMDB 模块 |
| `get_genres(parent_id?, start_index?, limit?)`<br>`GET /Genres` | `GenreListDto { items: Vec<GenreDto>, totalRecordCount }` | 60 分钟 | 网络失败回退缓存；无缓存时返回空列表，搜索/发现筛选器自动隐藏类型芯片组 |

### 3.5 首页画板配置导入导出与远程订阅安全契约

1. **导出格式（`RexBoardExportV1`）**：
   - 包含 `schemaVersion: 1`、`exportedAt`、`board: { name, sections: BoardSectionExport[] }`。
   - **剥离本地私有字段**：不导出内部 `environmentId`、`boardId`、本地文件路径、账号邮箱、目录凭据或任何模块敏感参数。
2. **导入硬约束（`board_import_json` & `board_sync_subscribed` 共用同一 Rust 校验器）**：
   - **体积上限**：原始字节 `<= 1 MiB`（`1_048_576` 字节），在反序列化前检查，超限返回 `board.importTooLarge`。
   - **结构与复杂度上限**：JSON 嵌套深度 `<= 16`；`sections.len() <= 64`；每区块 `params` 键数 `<= 32`（键 `<= 64` 字符，值 `<= 512` 字符）；`title <= 100` 字符、`subtitle <= 200` 字符。
   - **严格字段白名单**：所有导入结构体标注 `#[serde(deny_unknown_fields)]`，且要求 `schemaVersion == 1`（否则 `board.unsupportedSchemaVersion`）；`style` 严格匹配 13 个 `BoardWidgetStyle` 枚举；`variant` 按样式白名单校验；`dataSource.kind` 仅允许固定枚举（`drivemby_resume | drivemby_next_up | drivemby_latest | drivemby_items | drivemby_watchlist | drivemby_favorites | rexscript_module | local_subscriptions`）。
   - **防原型污染**：递归扫描所有 JSON Object 键，发现 `"__proto__"`、`"constructor"`、`"prototype"` 立即拒绝（`board.prototypePollutionBlocked`）。
   - **禁止注入脚本或绕过校验**：导入配置中 `rexscript_module` 仅能引用 `{ widgetId, moduleId, params }`，**绝不包含 JS 源码或下载 URL**；未安装的 `widgetId` 在 UI 中渲染只读缺模块占位卡，不自动下载或执行。不允许在导入 JSON 中携带任意 URL（如 `javascript:`、`data:`、`file://`、`rex-img://`）。
   - **远程订阅拉取**：`board_subscribe_url` / `board_sync_subscribed` 强制使用 Phase 3 的 `RexNetService` 受控出口（仅 `https://`、无 userinfo、`.no_proxy()`、DNS-pinned 禁止回环/私网/链路本地、最多 5 跳、15s 超时、1 MiB 响应体上限）。

### 3.6 `rex-img://` 协议增量扩展与窗口几何安全恢复

1. **`rex-img://` 两条增量安全路由**（[lib.rs:221](../../src-tauri/src/lib.rs#L221)）：
   - `rex-img://localhost/avatar/{envId}?v={rev}`：读取 `%LOCALAPPDATA%/avatars/{envId}.{ext}`（`envId` 经 `validate_emby_path_segment` 校验），强制走 `sanitize_image_content_type`（拒绝 SVG，仅放行 PNG/JPEG/WebP），响应头带 `X-Content-Type-Options: nosniff` + 仅回显白名单 CORS Origin。
   - `rex-img://localhost/ext?url={encodedHttpsUrl}`：供 RexScript 模块返回的外部海报/剧照使用，由 Rust 经 `RexNetService` DNS-pinned 出口获取（仅 HTTPS、禁私网/回环、不带任何 Cookie/Emby 头、限 16 MiB、`sanitize_image_content_type` 禁 SVG），缓存至 `image-cache/` + `cache.db::image_cache`（`catalog_id = "__ext__"`）。
2. **窗口几何持久化与多显示器越界安全钳位**（`window_states`）：
   - **采集**：在 Rust `on_window_event` 监听 `main` 与 `settings` 的 `Moved` / `Resized`（400ms 防抖写入，关闭与退出 Step 5 `db.close()` 前同步刷盘）。当 `window.is_minimized()` 为真时**跳过保存**（避免写入 `-32000`）；当 `window.is_maximized()` 为真时**仅更新 `maximized = 1`，保留上次非最大化矩形**。
   - **恢复与钳位**：读取 `window_states` 后，枚举当前所有显示器工作区（Win32 `MonitorFromRect` / Tauri `available_monitors()` 物理工作区 `rcWork`，排除任务栏）：
     - 校验保存矩形与任一显示器工作区存在安全可见交集：`intersect_w >= 200` 且 `intersect_h >= 48` 且顶部 `y >= work.top`。
     - 尺寸钳位：`min_px <= width <= work.width`、`min_px <= height <= work.height`（`main` 最小 `900×620` 逻辑像素按目标屏 DPI 换算，`settings` 最小 `760×540`）。
     - 无有效交集（如外接显示器已断开）时，回退主显示器工作区居中 + 钳位默认尺寸（`main`: `1360×880`，`settings`: `1000×720`）。
   - **无闪烁展示**：建议 `tauri.conf.json` 中 `main` 初始 `visible: false`，在 `setup` 完成 `apply_saved_window_state(&main_win)` 后调用 `main_win.show()`；`settings` 在 `open_settings_window` 构建后先应用钳位几何再显示。

---

## 4. 前端架构、状态边界与测试基线建议

### 4.1 `AppShell` 窗口状态恢复与无障碍偏好同步

- **分层边界**：`AppShell`（`MainWindow.tsx` 重构而来）不再承担直接管理物理几何的职责，仅在启动时读取已恢复的 `environments` + `app_settings` + `home_boards` 完成界面水合；`SettingsWindow.tsx` 挂载时读取 `window_get_state()` 恢复 `lastSettingsPane`（若由 `open_settings_window(pane)` 显式指定则以入参优先），切换页签时调用 `window_save_settings_pane`。
- **全局视觉与动效属性**：在 `src/app/App.tsx` 根据 `interface.reducedMotion`（`"system"` 订阅 `matchMedia('(prefers-reduced-motion: reduce)')`）与 `interface.reducedTransparency` 动态在 `<html>` 上设置 `data-reduced-motion="true"` / `data-reduced-transparency="true"`，在 [tokens.css](../../src/design-system/tokens.css#L489) 复用并扩展降级规则（禁用位移/弹簧/毛玻璃模糊，退回实色半透明面）。
- **侧栏条件与顺序保留**：按 [03-ui-ux-and-player.md §1](../specs/03-ui-ux-and-player.md#L22)，`environments.sidebar_config_json` 同时保存完整有序的 `watchOrder` 数组与独立的 `hiddenIds` 集合。当「订阅」或「下载」处于 `auto` 隐藏模式或被用户右键隐藏时，**保留其在 `watchOrder` 中的索引位置**，重新显示时精准复位；同时提供「前往 › 打开」命令面板入口可直达被隐藏的页面。

### 4.2 `navStore` 按观影环境隔离路由

将现有全局单栈 [navStore.ts](../../src/stores/navStore.ts) 升级为**按环境分桶的路由状态**：

- 状态结构：`activeEnvId: string` + `stacksByEnv: Record<string, { stack: StackFrame[]; index: number }>`。
- 扩展 `RootRouteName` 补齐 `"subscription"`、`"download"`，扩展 `RouteEntry` 补齐 `"person"`、`"rawFiles"`、`"moduleBrowse"`、`"moduleDetail"`、`"boardEditor"`、`"sectionAll"`。
- **环境切换流程**：切换前将当前 `scrollTop` 写回旧环境帧，并将**剥离 `seedItem` 后的精简路由快照**（≤4 KiB）经 `environment_save_route` 持久化；切入新环境时优先恢复内存栈，若首次进入且 `interface.restoreLastTab === true` 则经防御性类型守卫 `parsePersistedRoute(env.lastRouteJson)` 还原（校验失败回退 `{ name: "home" }`）。

### 4.3 13 种 `BoardWidgetStyle` 与 `BoardItem` 统一适配器

在 `src/types/board.ts` 与 `src/components/board/adapters.ts` 建立统一数据适配层，使 13 种画板组件与数据源完全解耦：

- **统一 `BoardItem` 模型**：包含稳定 `key`、规范化展示字段（`title`、`subtitle`、`overview`、`year`、`rating`、`rank`、`mediaKind`、`posterUrl`、`backdropUrl`、`logoUrl`、`progress`、`badges`、`sourceLabel`）以及判别联合 `source: { kind: "drivemby" | "rexscript" | "person" | "subscription", ... }`。
- **适配器职责**：
  - `adaptDrivembyItem(item: ItemDto, ...)`：直接映射 `rex-img://` 图片与 `TicksStr` 进度计算，提取纯文本规格徽标（从 `mediaSources[0].mediaStreams` 推导 `4K / DV / HDR10+ / Atmos / HEVC`）。
  - `adaptRexMediaItem(item: RexMediaItem, mod: InstalledModuleDto, ...)`：统一收口 `posterPath / coverUrl / detailPoster / backdropPath / backdropPaths[0]`，**过滤所有非 `https://` URL**，并将合法外部图片映射至受控 `rex-img://localhost/ext?url=...`。
  - `adaptPersonDto(person: PersonDto, catalogId)`：供 `personRail` 统一渲染圆形头像与身份/代表作。
- **渲染器与容错隔离**：
  - 以 `Record<BoardWidgetStyle, ComponentType<BoardWidgetProps>>` 注册全部 13 种画板组件（`banner`、`stack`、`stackEditorial`、`posterCollage`、`cover`、`list`、`listCompact`、`posterWall`、`backdropFeature`、`fullWidthBackdrop`、`fullWidthPoster`、`fullWidthWatchProgress`、`personRail`）。
  - 每个区块外包独立 `BoardSectionErrorBoundary` + 独立 React Query，实现单区块加载失败、缺模块、空列表、导入配置失效的局部降级与重试，绝不牵连整页崩溃。
  - **首页可视化编辑器草稿边界**：编辑器打开时克隆当前 `board.sections` 到内存 `boardEditorStore`（维护最多 50 步 Undo/Redo 栈）；所有增删、拖排、样式切换、变体预览均只改草稿，仅在点击「保存」时以 `expectedRev` 调用 `board_update` 提交；锁定画板或未脱离的订阅画板禁止直接修改区块（提供显式「解锁」或「转为可编辑副本」按钮）。

### 4.4 多源搜索防竞态与 Windows IME 守卫

- **Windows WebView2 IME 守卫**：
  - 搜索框同时维护 `isComposingRef`（`onCompositionStart` / `onCompositionEnd`）并在 `onKeyDown` 中检查 `if (e.nativeEvent.isComposing || isComposingRef.current || e.keyCode === 229) return;`；仅在非组合态下响应 `Enter` 提交。
  - `Esc` 分层响应：弹层打开 → 先关弹层；输入非空 → 清空输入；输入为空 → 失焦。
  - `ArrowDown` / `ArrowUp` 操控历史与推荐弹层并维护 `aria-activedescendant`。
- **多源并发防竞态（`RequestSeq` + `AbortController`）**：
  - 搜索页维护单调递增值 `requestSeqRef.current`；每次提交搜索、点击历史、应用筛选或**切换搜索来源勾选**时立即递增 `requestSeq` 并中止上一轮 `AbortController`。
  - 多来源（Drivemby 各目录 + 已启用 RexScript 搜索模块 + 官方 `nlsearch` AI 搜索）按独立子任务扇出，回调写入前强制校验 `if (seq !== requestSeqRef.current) return;`。
  - 各来源独立维护 `{ status, items, error }`，快源先行渲染、慢源局部骨架、失败源内联重试。
  - **筛选草稿分离**：`draftFilters` 与 `committedFilters` 独立存放，「应用」提交并递增 `requestSeq`，「取消」回滚草稿，「重置」清空草稿，且支持将当前 `committedFilters` 一键保存为首页画板区块。

### 4.5 前端单元测试架构建议（Vitest + jsdom + Testing Library）

当前 `package.json` 尚未引入前端单测框架；Phase 4 建议补齐最小零冗余测试基线：

- **依赖**：`vitest`、`jsdom`、`@testing-library/react`（React 19 兼容 v16+）、`@testing-library/jest-dom`、`@testing-library/user-event`；在 `package.json` 增加 `"test": "vitest run"` 与 `"test:watch": "vitest"`。
- **Tauri IPC 离线测试桩（`src/test/tauriMock.ts`）**：统一拦截 `@tauri-apps/api/core::invoke` 与 `@tauri-apps/api/event::listen`，提供内存事件总线与命令桩注册器，支持在无 WebView2 的 CI / 本地命令行下快速跑完状态、并发、事件防回环与交互测试。
- **核心覆盖面**：
  1. `adapters.test.ts`：Drivemby/RexScript 统一适配、恶意协议（`javascript:` / `file:` / `data:`）剥离、规格徽标推导；
  2. `board.test.tsx`：13 种 `BoardWidgetStyle` 正常/空态/缺模块/错误重试渲染，首页编辑器草稿/撤销/取消/锁定拦截；
  3. `search.test.tsx`：IME 组合态回车拦截、`Esc` 分层关闭、慢源乱序返回被 `RequestSeq` 丢弃、切换来源取消旧请求、筛选草稿与提交分离；
  4. `navigation.test.ts`：多环境路由栈隔离、异常 `lastRouteJson` 回退、侧栏隐藏项顺序保留；
  5. `settings.test.tsx`：6 分组 18 页切换与前进后退、8 项快捷键录制（清除/取消/保留键拒绝/冲突替换）、`storage.conflict` 重载恢复、`settings://changed` 单调 `rev` 防回环；
  6. `i18n.test.ts`：`zh-Hans` 与 `en` 字典键全集一致性校验。

---

## 5. Phase 4 放行条件与硬约束清单（Release Gates）

编码实施完成后，须经 Codex 测试与排错子代理执行验证，并经代码审查子代理终审，全部勾选方可通过 Phase 4 验收：

### 5.1 存储与迁移门禁
- [ ] `rex.db` 升至 v4：从 `v0→v4` 与从 `v3→v4` 产出的 `sqlite_schema` 完全一致；升级前生成 `rex.db.bak-v3`；原有 `catalogs`、`smb_shares`、`installed_modules`、`tmdb_config`、`app_settings` 数据 100% 保留；旧版本打开 v4 库触发 `storage.downgradeBlocked`。
- [ ] `cache.db` 原地无损升至 v3，保留既有 `media_items`、`image_cache`、`script_results` 数据。
- [ ] `environments` / `home_boards` 满足最少保留不变量（删除最后一个环境或画板被拒）；`search_history` 同环境同 scope 去重并裁剪至 ≤100 条。
- [ ] `downloads.total_bytes` / `downloaded_bytes` 与 `cache_get_stats` 全部字节字段跨 IPC 严格以 `Bytes` 十进制字符串往返（测试 `2^53 + 1` 不丢精度，传数字被拒）。

### 5.2 凭据、权限与安全门禁
- [ ] **零明文凭据**：单元测试断言 `ALLOWED_SETTING_KEYS` 不含任何密码/Token/API Key；`service_configs` 仅存 `secret_ref` / `masked_hint`；重启后 `cleanup_orphans` **保留**全部有效 `service_configs` 凭据并正确清理已删服务的孤儿凭据。
- [ ] **四文件权限同步与正负向测试**：`build.rs`、`lib.rs`、`capabilities/*.json`、`require_window_label` 一一对应；`player.json` 零扩权，验证 `player` 窗口调用任何设置写/服务配置/画板/原始文件/缓存清理命令全部返回 `auth.forbiddenWindow`；`main` 窗口调用 `settings` 独占命令全部被拒。
- [ ] **原始文件安全单测**：`raw_files_list` 与 `playback_start_raw_file` 拒绝 `..`、`%2e%2e`、`:`、DOS 设备名、系统目录、盘符根、Reparse Point、超深度路径（>32）、以及 `.m3u/.edl/.strm/.exe` 播放；SMB 原始文件播放经由 `127.0.0.1` 回环代理，返回 DTO 不含本机绝对路径或 UNC。
- [ ] **首页导入导出与订阅安全单测**：超 1 MiB 拒绝、嵌套超 16 层拒绝、未知字段拒绝、`__proto__`/`constructor`/`prototype` 拒绝、非法 `schemaVersion` 拒绝、未安装模块仅展示占位不执行脚本；订阅 URL 拒绝 HTTP 及回环/私网地址。
- [ ] **缓存清理边界单测**：执行 `cache_clear_category("allSafe")` 后，`rex.db::script_storage`（`Widget.storage`）、`imported-scripts/`、`avatars/` 与 `downloads/` 完好无损；`scriptResults` 清理后 `script_cache_epochs` 递增且旧结果不再命中。
- [ ] **窗口几何安全钳位单测**：最小化坐标 `(-32000, -32000)` 不会被持久化；已断开副屏的越界坐标恢复时自动钳位并居中回主屏工作区。

### 5.3 功能对齐与工程工具链门禁
- [ ] 13 种 `BoardWidgetStyle`、18 个设置页（6 分组）、追剧 6 子页（在看/日历/待看/收藏/订阅/下载）、详情页动态取色与待看票根动效、中英双语（`zh-Hans` / `en`）与深浅主题全量齐备，且减弱动态效果开关生效。
- [ ] Drivemby 增量接口 `get_similar` / `get_person_detail` / `get_person_items` / `get_upcoming` / `get_genres` 在 `200`、`404/501` 协议不支持、以及网络离线三种场景下均有自动化测试覆盖。
- [ ] `cargo test` 全部通过、`cargo clippy --all-targets -- -D warnings` 零告警；`pnpm build`（`tsc --noEmit && vite build`）零错误；`pnpm test`（Vitest 前端单测套件）全部通过。
