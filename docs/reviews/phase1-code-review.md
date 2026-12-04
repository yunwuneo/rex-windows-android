Requested model gemini-4-neon; the provider reported running gemini-4-neon-xhigh.

# Phase 1 最终只读代码审查报告

本次审查对照 [phase1-arch-review.md](file:///C:/Users/zewen/repos/rex-windows/docs/reviews/phase1-arch-review.md)（B1–B9、§1–§8、L1–L6）与 [phase1-ui-ux-design-spec.md](file:///C:/Users/zewen/repos/rex-windows/docs/design/phase1-ui-ux-design-spec.md)，全量走查了 Phase 1 Rust 后端、Tauri Capabilities 与 React/TS 前端代码（只读，未修改任何文件）。

总体而言，**存储架构、凭据库、Drivemby 重定向防泄漏、SMB 路径解析与回环代理、B2/B4/B6/B8/B9 及 Phase 0 L1–L6 加固的工程落地质量非常高**，测试覆盖扎实；但仍存在 **2 项 High 级安全/状态机缺陷**，违反 B1/B3/§1 与 §4.2 强约束，建议修复并补测后再正式放行 Phase 1。

---

## 一、Blocker / High（必须修复才能放行 Phase 1）

### H1. 退出登录后会触发静默自动重登，违反 §4.2 `LoggedOut` 状态机约束
- **涉及位置**：
  - [media_client.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L517-L551)（`DrivembySession::logout`）
  - [media_client.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L590-L620)（`DrivembySession::send_authed`）
  - [sync.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/sync.rs#L283-L287)（`SyncOutboxWorker::process_due`）
- **问题描述**：
  1. `DrivembySession::logout()` 清空了 `token` 与 `token_ref`，并将状态切换为 `SessionAuthState::LoggedOut`（DB 写入 `auth_state='needs_login'`），但**保留了内存和 CredMan 中的 `password_ref`**。
  2. `send_authed()` 仅对 `SessionAuthState::PasswordInvalid` 短路，**未拦截 `SessionAuthState::LoggedOut`**。由于退出后 `token.is_empty()`，逻辑落入第 610–615 行，无条件调用 `self.single_flight_relogin(used_epoch)`，从残留的 `password_ref` 读取密码重新执行 `AuthenticateByName`，并把 `auth_state` 翻回 `Ready`（`"ok"`）。
  3. 同时 `SyncOutboxWorker::process_due()` 也只暂停 `PasswordInvalid`，未暂停 `LoggedOut`。只要退出后 5s 内存在待投递 outbox、或在途 React Query / `rex-img://` 请求落入，**已退出账号会被静默重新登录**。
- **修复建议**：
  1. 在 `send_authed()` 入口增加 `SessionAuthState::LoggedOut` 短路，直接返回 `AppError::non_retryable("drivemby.needsLogin", ...)`；
  2. `SyncOutboxWorker::process_due()` 对 `session.auth_state() != SessionAuthState::Ready` 统一暂停投递（不丢弃、不递增 `attempts`）；
  3. 明确 `logout()` 是否同时删除 `password_ref`（建议同步清除 DB `password_ref` 与 CredMan 密码条目，确保显式退出不保留持久登录凭据），并补充单测验证「`logout()` 后调用 `send_authed` / outbox tick 不会触发 `AuthenticateByName`」。

### H2. 遗留 `player_load_media` / `player_open_window` 与 `player` 窗口 Capabilities 越权，破坏 B1 / B3 / §1 边界
- **涉及位置**：
  - [player/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/mod.rs#L719-L769)（`player_open_window`, `player_load_media`）
  - [capabilities/player.json](file:///C:/Users/zewen/repos/rex-windows/src-tauri/capabilities/player.json#L8-L25)
  - [capabilities/main-settings.json](file:///C:/Users/zewen/repos/rex-windows/src-tauri/capabilities/main-settings.json#L20-L22)
  - [coordinator.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator.rs#L460-L490)、[coordinator.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator.rs#L1007-L1025)（`playback_start_item`, `playback_open_local`）
  - [actor.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs#L500-L508)、[actor.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs#L603-L639)（`MediaOrigin::UserProvided`）
- **问题描述**：
  1. **绕过 B1 / B3**：Phase 0 遗留的 `player_load_media(url, user_agent, referrer, headers)` 与带 `url`/`headers` 参数的 `player_open_window` 仍然注册并暴露给**所有窗口（含 `player` 覆层）**，且无 `require_window_label` 校验、完全绕过 `PlaybackCoordinator`。任意窗口均可直接注入任意 URL、自定义 HTTP 头、任意本地磁盘路径或任意远程 UNC 路径（如 `\\attacker\share\x.mp4`），并以 `MediaOrigin::UserProvided`（`restrict_references = false`，不限制 `access-references` / `load-unsafe-playlists`）传入 mpv，重新打开了 §6.6 / B3 试图封堵的 **NTLM 哈希外泄与任意请求头注入通道**。
  2. **违反 §1 最小权限**：[capabilities/player.json](file:///C:/Users/zewen/repos/rex-windows/src-tauri/capabilities/player.json#L12-L23) 向 `player` 覆层窗口授予了 `allow-player-load-media`、`allow-player-open-window`、`allow-playback-open-local` 与 `allow-playback-start-item`；同时 `player_close_window`、`player_toggle_pause`、`player_seek`、`player_set_volume`、`player_set_rate`、`player_toggle_fullscreen`、`player_set_topmost`、`player_get_status`、`open_settings_window`、`focus_main_window` 均缺少命令内 `require_window_label` 纵深校验（且仍返回 `Result<_, String>` 而非 B5 规定的 `AppError`）。
  3. **`playback_open_local` 过于宽松**：`playback_open_local` 允许 `player` 窗口调用且直接映射为 `MediaOrigin::UserProvided`（接受任意 UNC 与 HTTP(S) URL），与 B1「只处理用户自选本地文件」定案不符。
- **修复建议**：
  1. 删除 `player_load_media` 命令（以及前端未使用的 `playerLoadMedia` 封装），并移除 `player_open_window` 的 `url`/`user_agent`/`referrer`/`headers` 参数（仅做显示/聚焦播放器窗口，限 `main`/`settings` 调用）；
  2. 收紧 [capabilities/player.json](file:///C:/Users/zewen/repos/rex-windows/src-tauri/capabilities/player.json) 与命令内 `require_window_label`：移除 `allow-player-load-media`、`allow-player-open-window`、`allow-playback-open-local`（以及非必需的 `allow-playback-start-item`）；为其余 `player_*` 与窗口切换命令补齐 `require_window_label` 防御，并统一返回 `AppResult<T>`（B5）；
  3. 收紧 `playback_open_local`：生产构建仅允许本机盘符路径（`Prefix::Disk` / `Prefix::VerbatimDisk`），禁止经由无约束 IPC 字符串加载任意远程 UNC 或网络 URL（若开发调试需要加载测试 HTTP 流，仅在 `#[cfg(debug_assertions)]` 下放行）。

---

## 二、Medium / Low（建议优化或纳入 Phase 2）

### 后端安全与健壮性

1. **[MEDIUM] `fetch_image_bytes` 跨源重定向链缺少 SSRF / HTTPS 降级校验与 SVG 过滤**
   - [media_client.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L106-L135)、[media_client.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L1459-L1498)：首跳 3xx 校验 scheme 后交给 `anon_client`（`Policy::limited(5)`），后续跳未限制 `https`（即使 `allow_http == false`）也未拦截回环/内网地址（如 `127.0.0.1`、`169.254.169.254`）。建议为 `anon_client` 配置自定义重定向策略：每跳校验 scheme 与禁止 loopback/link-local。
   - [lib.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/lib.rs#L132-L142)：`sanitize_image_content_type` 放行任意 `image/*`（包含可含脚本的 `image/svg+xml`，且 [tauri.conf.json](file:///C:/Users/zewen/repos/rex-windows/src-tauri/tauri.conf.json#L27) 当前 `"csp": null`）。建议收窄为光栅图白名单（`image/jpeg`、`image/png`、`image/webp`、`image/gif`、`image/avif`、`image/bmp`、`image/x-icon`）。

2. **[MEDIUM] 未校验的 Emby ID 直接拼接进 API URL 路径**
   - [media_client.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L1002-L1330)、[media_client.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L1454)、[media_client.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L1730-L1755)：`item_id`、`series_id`、`history_id` 以及 `parse_rex_img_uri` 提取的 `item_id` 直接 `format!` 拼入请求路径，未拒绝 `/`、`..`、`?`、`#` 或做 path-segment 编码。建议统一做路径段合法性校验。

3. **[MEDIUM] `is_loopback_or_unspecified_host` 遗漏 IPv4-mapped IPv6，且 Verbatim 路径未显式拦截 `.` / `..`**
   - [actor.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs#L576-L586)：`Ipv6Addr::is_loopback()` 对 `::ffff:127.0.0.1` / `::ffff:0.0.0.0` 返回 `false`，建议补判 `ip.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback() || v4.is_unspecified())`。
   - [actor.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs#L650-L672)：对于 `\\?\C:\...` / `\\?\UNC\...` 等 Verbatim 路径，Rust `Path::components()` 会将 `..` 产出为 `Component::Normal("..")` 而非 `Component::ParentDir`。建议在 `Component::Normal` 分支显式拒绝 `seg == "." || seg == ".."`。

4. **[MEDIUM] `smb_share_upsert` 修改凭据后未失效已缓存的 `WNet` 会话；同 `\\host\share` 多共享引用计数未递增**
   - [sources/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/sources/mod.rs#L184-L213) 与 [smb.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/sources/smb.rs#L1076-L1188)：编辑已有共享切换 `auth_mode`/密码时，`SmbSessionManager::owned_connections` 仍命中旧连接缓存而直接返回 `Ok(())`；此外两个 `root_path` 不同但 `\\host\share` 相同的共享不会递增 `owned_connections` 计数，删除其一会过早取消另一共享的连接。另 [smb.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/sources/smb.rs#L50-L57) 的 `to_extended_unc()` 对 IPv6 字面量直接拼 `[fe80::1]`，Windows UNC 需转为 `.ipv6-literal.net` 形式（可记入 Phase 2）。

5. **[MEDIUM] `hide_and_stop` 依赖 `mpv-actor` 正常响应才撤销 `LoopbackProxy` 租约**
   - [player/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/mod.rs#L482-L504)：按 §6.4，用户关闭播放器窗口时若 SMB 读取卡死，应主动撤销当前租约以立刻中断代理流，避免 `mpv stop` 阻塞；当前实现仅在 actor 发回 `PlayerLifecycle::Ended` 后才由 Coordinator 撤销租约。建议在 `hide_and_stop` 发出 `ActorCommand::Stop` 时同步通知 `PlaybackCoordinator` 撤销当前会话代理租约。

6. **[LOW] 日志脱敏正则/循环与若干边缘健壮性细节**
   - [ffi.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/ffi.rs#L1212-L1232)：`redact_inline_tokens_and_passwords` 内层循环每次从索引 0 查找并在首个 `[REDACTED]` 处 `break`，同一行若出现第二个 `token="..."` / `"pw":"..."` 不会被脱敏，且未覆盖 `"Pw": "..."`（带空格）格式。
   - [db.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/db.rs#L319-L325)：只读池租借连接若闭包 panic，连接未通过 RAII `Drop` 归还至容量为 2 的通道，极端情况下会导致只读池耗尽。
   - [media_client.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L224)：`AuthRequestBody` 含明文 `pw: &'a str` 却派生了 `Debug`（虽未被打印，按 §3 卫生建议移除 `Debug`）。
   - [coordinator.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator.rs#L893)：`ActorExited` 撤销了租约但未清理 `sessions_by_gen` 残留项，退出时可能触发无意义的 800ms 等待。
   - [Cargo.toml](file:///C:/Users/zewen/repos/rex-windows/src-tauri/Cargo.toml#L27)：`reqwest` 选用 `native-tls` + `gzip`（未启用 `brotli`），与 §4.1 提到的 `rustls-tls` + `brotli` 略有差异；在 Windows 上 `native-tls`（Schannel）可兼容企业根证书，但可考虑补齐 `brotli` 并移除未使用的 `cookies` 特性。

### 前端实现与设计规格一致性

7. **[MEDIUM] `DrivembyConnectDialog` 管理模式表单逻辑冲突，且无法仅修改名称或免密保存**
   - [DrivembyConnectDialog.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/library/DrivembyConnectDialog.tsx#L222-L251)、[DrivembyConnectDialog.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/library/DrivembyConnectDialog.tsx#L490-L494)：密码框占位符提示 `"已保存（不修改请留空）"`，但 `handleSubmit` 始终调用 `validateFields(true)` 强制校验密码非空；更进一步，当 `mode === "manage"` 且 URL 与邮箱未变时，`isUpdateOnly` 走 `drivembyUpdatePassword`，导致用户编辑的 `name` 变更被忽略。

8. **[MEDIUM] `PlayerWindow` 调试加载入口未按设计规格 §7 隐藏在 `DEV` 模式，且存在键盘双击 seek 与语言切换重连问题**
   - [PlayerWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/PlayerWindow.tsx#L90-L92)、[PlayerWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/PlayerWindow.tsx#L562-L570)、[PlayerWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/PlayerWindow.tsx#L672-L678)：顶部「调试加载」按钮及预填 `BigBuckBunny.mp4` 的加载 Dock 未用 `import.meta.env.DEV` 门控（设计规格 §7 明确要求生产环境移除常驻调试加载入口）；且错误卡片缺少「重试」按钮、回退显示未本地化的原始 `snapshot.error`。
   - [PlayerTimeline.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/player/PlayerTimeline.tsx#L85-L94) 与 [PlayerWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/PlayerWindow.tsx#L417-L424)：时间轴滑块聚焦时按 `ArrowLeft`/`ArrowRight` 未调用 `e.stopPropagation()`，会同时触发滑块的 ±5s 与窗口全局的 ±10s 两次并发 `playerSeek`。
   - [PlayerWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/PlayerWindow.tsx#L122-L203)：`useEffect` 依赖 `[locale]`，切换语言时会重建 Tauri `Channel` 并重新触发 `playerOverlayReady()`；建议用 `localeRef` 避免重建。

9. **[MEDIUM] `MediaDetailPage` 的 SMB 预检与关联徽章在存在其他共享时显示不准确**
   - [MediaDetailPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/MediaDetailPage.tsx#L316-L331)、[MediaDetailPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/MediaDetailPage.tsx#L1084-L1092)：因为 `MediaSourceDto` 刻意隐藏了原始 SMB 路径，前端仅以 `smbShares.length === 0` 判断缺失（并填入占位的 `nas.local`），当用户已配置其它 SMB 共享但未配置当前影片所需共享时，会误显示第一个共享的名称为「已关联」，直到点击播放收到后端 `library.drivemby.shareMissing` 后才弹出准确预填弹窗。建议后端在 `MediaSourceDto` 中附带一个已脱敏的 `smbMatchStatus` / `matchedShareName` 布尔/名称字段。

10. **[MEDIUM] `useTogglePlayed` 乐观更新失败回滚不完整，以及 `HistoryPage` 按 UTC 分组**
    - [hooks.ts](file:///C:/Users/zewen/repos/rex-windows/src/data/hooks.ts#L349-L362)：标记已看时乐观更新清空了 `playbackPositionTicks` 并将 `playedPercentage` 置 `100`，但 `onError` 仅翻转 `played`，未恢复先前的进度快照。
    - [HistoryPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/HistoryPage.tsx#L129)：使用 `iso.slice(0, 10)`（UTC 日期）分组，而标题渲染用本地时区，跨零点记录可能归入错误日期分组。

11. **[LOW] 设计规格交互增强项（可顺延至 Phase 2）**
    - [LibrariesPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/LibrariesPage.tsx#L356)：SMB 共享卡片初始硬编码 `status = "connected"`（未实测前）；Drivemby 卡片缺少资源库条数统计、排序、线路切换子菜单与直接「退出登录」菜单项。
    - [DrivembyConnectDialog.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/library/DrivembyConnectDialog.tsx) / [SmbShareDialog.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/library/SmbShareDialog.tsx#L312)：Drivemby 弹窗尚无备用线路拉取/测速；SMB 新增模式无独立「测试连接」按钮（仅编辑模式显示）。
    - [eventBridge.ts](file:///C:/Users/zewen/repos/rex-windows/src/data/eventBridge.ts#L217-L227)、[eventBridge.ts](file:///C:/Users/zewen/repos/rex-windows/src/data/eventBridge.ts#L278)：`playback://session-ended` 仍本地推定 `played: ev.completed ? true : prev.played`（规格 §6.3 建议等待 Step 2 服务端回执）；窗口 focus 时也会对未登录 catalog 发起 `invalidateQueries`。
    - [LibraryBrowsePage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/LibraryBrowsePage.tsx)：暂无类型（Genre）筛选弹窗；返回恢复了滚动与焦点，但筛选/搜索词未写入 `navStore` 帧 `viewState`。
    - [WatchCollectionPages.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/WatchCollectionPages.tsx#L161)：存在冗余空操作 `const mutation = ...; void mutation;`；[MediaDetailPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/MediaDetailPage.tsx#L667-L678) 标题 Logo 图片加载失败时未回退为文字标题 `<h1>`；[PlayerTimeline.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/player/PlayerTimeline.tsx#L130) 进度条填充色直接写死 `#9ab5ff`（建议走 CSS token）。

---

## 三、核心护栏通过项确认与放行结论

### 已验证通过的核心架构护栏

| 护栏 / 章节 | 验证结果 | 关键代码依据 |
|---|---|---|
| **B4 64 位整数安全** | **通过** | [error.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/error.rs#L140-L246)（`Ticks`/`Bytes` 严格只接受 ASCII 十进制字符串，拒绝 JSON 数字与溢出）；[format.ts](file:///C:/Users/zewen/repos/rex-windows/src/lib/format.ts#L1-L110) 全程 `BigInt` 换算 |
| **B5 统一 `AppError`** | **通过**（Phase 1 新命令） | [error.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/error.rs#L17-L88) 与 [errors.ts](file:///C:/Users/zewen/repos/rex-windows/src/lib/errors.ts#L1-L165) 完整映射 `shareMissing`、`passwordInvalid`、`storage.conflict` 等（遗留 `player_*` 命令见 H2） |
| **B6 代理令牌与敏感日志脱敏** | **通过** | [ffi.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/ffi.rs#L1185-L1255)、[actor.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs#L700-L735)（`/v1/s/<token>`、`source_url` 展示脱敏，并有真实 libmpv 集成测试验证） |
| **B7 同源重定向防令牌外泄** | **通过** | [media_client.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L72-L135)、[media_client.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L1440-L1515)（`api_client` 同源重定向策略 + `set_sensitive(true)` + 跨源图片切换 `anon_client`，含双源 mock 测试） |
| **B8 `rex-img://` 协议与缓存** | **通过** | [lib.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/lib.rs#L117-L277)、[rexImg.ts](file:///C:/Users/zewen/repos/rex-windows/src/lib/rexImg.ts)（DOM 零 `api_key`/令牌；CORS 白名单 + `Vary: Origin` + `nosniff` + `cache.db`/磁盘 SHA-256 缓存） |
| **B2 `PlayerLifecycle` 单次 `Ended` 与顺序保证** | **通过** | [actor.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs) 与 [coordinator.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator.rs#L555-L895)（进程内非阻塞通道、每代严格单次 `Ended`、换集旧 `Stopped` 严先于新 `Playing`、先原子落库再发 `playback://session-ended`、首帧前失败不归零进度） |
| **B9 退出顺序与预算** | **通过** | [player/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/mod.rs#L625-L670) 与 [coordinator.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator.rs#L530-L553)（5s 看门狗内严格按 停止落库 800ms → 停 worker + 尽力刷 `Stopped` 1.5s → 关代理与自有 SMB → 拆播放器 3s → 关库） |
| **§2 SQLite 持久化与配置单一真源** | **通过** | [db.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/db.rs) 与 [storage/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/mod.rs)（单写线程 `BEGIN IMMEDIATE` + 2 连接只读池 `query_only=ON`、5 项 PRAGMA、`user_version` 降级拒绝、`VACUUM INTO` 升级备份、独立 `cache.db`、白名单强类型 `app_settings` + `rev` 乐观锁 + `settings://changed` 广播） |
| **§3 Windows 凭据库与内存卫生** | **通过** | [secrets.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/secrets.rs)（`CRED_TYPE_GENERIC` + `LOCAL_MACHINE`、UUID 匿名 `TargetName`、≤2048B CredMan + >2048B 用户域 DPAPI 溢出、`Zeroizing` + `LocalFree` 前清零、`Unavailable` 仅内存回退、精确前缀启动孤儿 GC、全量锁串行化） |
| **§4.2–4.4 401 单飞 / 粘滞密码失效 / Outbox** | **部分通过** | 401 单飞重登、30s 熔断、`authLoop`、`PasswordInvalid` 粘滞与宽容 JSON 解码均完备；唯独 **`LoggedOut` 未拦截自动重登（见 H1）** |
| **§6 SMB 路径安全与回环代理** | **通过** | [smb.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/sources/smb.rs) 与 [proxy.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/sources/proxy.rs)（手写防遍历/编码斜杠/DOS 设备名解析器、`AuthorizedFile` 持有已校验句柄防 TOCTOU + 重解析点与 `GetFinalPathNameByHandleW` 校验、同目录白名单字幕 ≤20MB、`127.0.0.1:0` + `SO_EXCLUSIVEADDRUSE` + 43 字符 CSPRNG 令牌 + 严格 `Host`/`Origin`/方法/Range 校验 + 租约撤销 <1s 断流 + 恶意 M3U 实测不外联） |
| **§7 Phase 0 L1–L6 加固** | **通过** | L1 `terminated_notify` 2s 恢复 + `destroy_overlay_only` + `leaked_hosts`；L2 `MpvLifecycleGuard` 提前创建 + `catch_unwind`；L3 异常退出码 2/3；L4 `ValidatedTarget` + `MediaOrigin` 无 `Deserialize`；L5 [fetch-libmpv.ps1](file:///C:/Users/zewen/repos/rex-windows/scripts/fetch-libmpv.ps1) 空哈希强制抛错；L6 补全测试均到位 |
| **UI/UX 视觉令牌与覆层性能边界** | **通过** | [tokens.css](file:///C:/Users/zewen/repos/rex-windows/src/design-system/tokens.css) 已修复 `--on-accent` 暗色对比度，前端无 `bg-accent` + `text-white` 硬编码；`PlayerWindow` / `PlayerTimeline` / `StartupSpecHud` 零 `backdrop-filter`；`@container/main` 与 `prefers-reduced-motion`、两步无闪烁进度刷新均已落地 |

---

### 放行结论：**Request Changes（需修复 H1、H2 后再放行）**

**放行前最小闭环清单**：
1. 修复 **H1**（`send_authed` 与 `SyncOutboxWorker` 严格短路 `SessionAuthState::LoggedOut`，`logout` 策略收口 + 单测防回归）；
2. 修复 **H2**（移除或仅 `debug_assertions` 保留 `player_load_media`，剥离 `player_open_window` 的 URL/头参数，收紧 [capabilities/player.json](file:///C:/Users/zewen/repos/rex-windows/src-tauri/capabilities/player.json) 与各 `player_*` 命令的 `require_window_label`，并将 `playback_open_local` 生产环境限制为本机磁盘路径）；
3. （强烈建议一并顺手修复的 3 项小改动）：`DrivembyConnectDialog` 管理模式免密保存与改名（M7）、`PlayerWindow` 调试入口加 `import.meta.env.DEV` 门控与时间轴 `stopPropagation()`（M8）、`is_loopback_or_unspecified_host` 补齐 IPv4-mapped IPv6 与 Verbatim `..` 检查（M3）。

修复完成后经测试子代理重跑全栈回归并做一次增量复核，即可 **Approve** 放行 Phase 1。