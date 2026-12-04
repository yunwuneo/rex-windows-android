# Phase 0 代码审查整改记录

对照 `Claude Opus 5.5 (high)` Phase 0 代码终审结果，全部 **2 项 High（H1–H2）** 与 **8 项 Medium（M1–M8）** 及高收益 Low 项均已闭环修复：

| 编号 | 修复内容 | 修改文件 |
|---|---|---|
| **H1** | `mpv-actor` 引入 `MpvLifecycleGuard` RAII Drop 守卫 + `catch_unwind`，保证任何 panic 路径必执行 `WakeHandle::invalidate()` + `mpv_terminate_destroy` 并更新 `alive`/`terminated` 状态；`shutdown_and_exit` 在 `actor` 未确认 `is_terminated()` 时严禁调用 `DestroyWindow(host)`；`ensure_runtime` 自动检测并清理重建已死亡的 runtime | `src-tauri/src/player/actor.rs`, `src-tauri/src/player/mod.rs` |
| **H2** | 新增 `MIN_MPV_API_MINOR = 3`（对应 4 参数 `loadfile` 所需的 mpv 0.38+ / API 2.3+，锁定 DLL 为 API 2.7），不符返回 `IncompatibleApiVersion` | `src-tauri/src/player/ffi.rs` |
| **M1** | 覆层 `WM_DPICHANGED` 使用 `SyncGuard::enter()` 包裹 `DefSubclassProc`，防止 tao 内部 `SetWindowPos` 误触发宿主位移 | `src-tauri/src/player/win32_host.rs` |
| **M2** | `lib.rs` 改用 `.build()?.run(\|app, event\| ...)` 拦截 `RunEvent::ExitRequested`，未进入关闭流程时 `prevent_exit` 并路由至 `shutdown_and_exit` | `src-tauri/src/lib.rs` |
| **M3** | 监听 `eof-reached` 属性，在 `keep-open=yes` 下当前代次正常播完准确切入 `PlayerPhase::Ended` | `src-tauri/src/player/actor.rs` |
| **M4** | `sanitize_log_message` 改为先全量 URL 脱敏（Query 参数默认全掩码、仅放行安全白名单），再对 `http-header-fields*` / `referrer` 选项日志与敏感 Header 脱敏 | `src-tauri/src/player/ffi.rs` |
| **M5** | `scripts/fetch-libmpv.ps1` 增加 SHA-256 校验（`c9df787df3da482524d5156819b5dbd348fc7daa9b93f2d35f5dad234b1eb1ea`），并在 `docs/ARCHITECTURE.md` 记录锁定 DLL 版本、SHA-256 与文件级请求头 ADR | `scripts/fetch-libmpv.ps1`, `docs/ARCHITECTURE.md` |
| **M6** | 新增 `validate_media_target` 协议白名单，仅放行 `http://`、`https://` 及本地/UNC 路径，拒绝 `av://` / `edl://` / `fd://` / `lavf://` / `memory://` 等危险伪协议 | `src-tauri/src/player/actor.rs` |
| **M7** | 为高变动属性（`demuxer-cache-state`、`video-bitrate`）增加 ≥250ms `SNAPSHOT_THROTTLE_INTERVAL` 节流，并对相同 `PlayerSnapshot` 去重 | `src-tauri/src/player/actor.rs`, `src-tauri/src/player/mod.rs` |
| **M8** | 修复位深识别：优先读取 `hw-pixelformat`，忽略 `d3d11` 等硬件包装名，精确匹配 `nv12`（8-bit）/ `p010`（10-bit）等格式 | `src-tauri/src/player/actor.rs` |
| **Low** | `loadfile` 防御性先置空 `http-header-fields`；`reset_and_apply_request_headers` 标记 `#[cfg(test)]`；创建后自检增加 `!WS_EX_LAYERED && !WS_EX_TRANSPARENT`；`WM_APP_OVERLAY_DELTA` 增加 `!IsZoomed`；`hwdec` 更新为 `d3d11va,auto-safe` | `ffi.rs`, `win32_host.rs`, `actor.rs` |
