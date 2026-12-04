# Phase 1 代码终审整改记录

对照 [phase1-code-review.md](./phase1-code-review.md) 与增量复核意见，全部 **High（H1、H2 及 M5 AB-BA 死锁）**、**Medium（M1–M8、M10）** 与关键 Low 卫生项均已闭环修复并补齐回归测试：

| 编号 | 修复内容 | 修改文件 |
|---|---|---|
| **H1** | `DrivembySession::logout` 持 `relogin_lock` 同步清除 DB `token_ref`/`password_ref` 与 CredMan 密码；`send_authed` 与 `single_flight_relogin` 短路 `LoggedOut` 返回 `drivemby.needsLogin`；`SyncOutboxWorker` 对 `auth_state() != Ready` 统一暂停投递 | `src-tauri/src/drivemby/{media_client.rs, sync.rs}`, `src-tauri/src/storage/db.rs` |
| **H2** | 彻底移除 `player_load_media`；剥离 `player_open_window` 加载参数；收紧 `capabilities/player.json`；全量 `player_*` 与窗口命令补齐 `require_window_label` + `AppResult<T>`；`playback_open_local` 在 release 下严格仅允许本地盘符路径（`Prefix::Disk` / `VerbatimDisk`） | `src-tauri/src/player/{mod.rs, coordinator.rs}`, `src-tauri/src/lib.rs`, `src-tauri/build.rs`, `src-tauri/capabilities/*.json`, `src/lib/tauri.ts` |
| **M1** | `anon_https_client` / `anon_http_client` 每跳自定义重定向校验防 HTTP 降级与 SSRF（loopback / unspecified / link-local / IPv4-mapped IPv6）；`sanitize_image_content_type` 收窄为 7 种光栅图白名单拒绝 SVG | `src-tauri/src/drivemby/media_client.rs`, `src-tauri/src/lib.rs` |
| **M2** | 新增 `validate_emby_path_segment` 校验全部 Emby 路径拼接与 `parse_rex_img_uri` | `src-tauri/src/drivemby/media_client.rs` |
| **M3** | `is_loopback_or_unspecified_host` 补判 IPv4-mapped IPv6 与 link-local；`validate_windows_fs_path` 对 Verbatim `Component::Normal` 显式拒绝 `.` / `..` | `src-tauri/src/player/actor.rs` |
| **M4** | `SmbSessionManager` 按 share ID 维护引用计数，编辑凭据时立即失效旧自建 WNet 会话 | `src-tauri/src/sources/{smb.rs, mod.rs}` |
| **M5（含 AB-BA 死锁修复）** | `LoopbackProxy::revoke_bound_leases()` 仅持叶子 `RwLock` 同步撤销所有已绑定 generation 的租约（保留在途未绑定租约、不触碰 `sessions_by_gen`）；`hide_and_stop` 同步调用彻底消除与 `PlayerState::init_lock` ↔ `sessions_by_gen` 的 AB-BA 死锁 | `src-tauri/src/sources/proxy.rs`, `src-tauri/src/player/{coordinator.rs, mod.rs}` |
| **M6** | `ffi.rs` 游标推进脱敏多处内联 token/pw 与带空格 JSON 字段；`AuthRequestBody` 去 `Debug`；`ReadConnGuard` RAII 归还只读连接；`ActorExited` 清 `sessions_by_gen` | `ffi.rs`, `media_client.rs`, `db.rs`, `coordinator.rs` |
| **M7** | 新增 `drivemby_update_catalog_meta`，`DrivembyConnectDialog` 管理模式支持密码留空保存名称与偏好 | `drivemby/mod.rs`, `DrivembyConnectDialog.tsx`, `MainWindow.tsx` |
| **M8** | `PlayerWindow` 移除常驻调试入口、使用 `localeRef` 防重建 Channel、错误卡片本地化与重试事件（含失败 Toast 提示）；`PlayerTimeline` `ArrowLeft`/`ArrowRight` 补 `stopPropagation()` 与 CSS token | `PlayerWindow.tsx`, `PlayerTimeline.tsx`, `HistoryPage.tsx`, `eventBridge.ts` |
| **M10** | `useTogglePlayed` 保存完整 `UserDataDto` 快照回滚；`HistoryPage` 改用本地时区按天分组并同步 `setActivePlayback`；`MediaDetailPage` 标题 Logo 失败回退文字标题 | `hooks.ts`, `HistoryPage.tsx`, `MediaDetailPage.tsx`, `WatchCollectionPages.tsx` |
