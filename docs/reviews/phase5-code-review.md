# Rex for Windows — Phase 5 终审代码审查报告

- **审查结论（Verdict）**：**需整改（`REQUEST CHANGES`）**
- **审查日期**：2026-12-05
- **审查范围**：当前工作区全部 Phase 5 变更（Rust 后端 `src-tauri/`、React 前端 `src/`、能力清单 `src-tauri/capabilities/`、资源与打包配置 `src-tauri/{tauri.conf.json,build.rs,rex.manifest,resources/,icons/}`、Rust 与 Vitest 测试套件）
- **审查基线（SSOT）**：
  1. [phase5-arch-review.md](file:///C:/Users/zewen/repos/rex-windows/docs/reviews/phase5-arch-review.md)（逐条核验 **P5-B1 ~ P5-B10** 及 §8 Release Gates）
  2. [phase5-ui-ux-design-spec.md](file:///C:/Users/zewen/repos/rex-windows/docs/design/phase5-ui-ux-design-spec.md)（Cinema-Dark 隔离视觉材质、6 级字号、`tabular-nums`、7 大抽屉、弹幕、像素恐龙、时间轴、8 项快捷键与手势）
  3. [ARCHITECTURE.md](file:///C:/Users/zewen/repos/rex-windows/docs/ARCHITECTURE.md) 与 [03-ui-ux-and-player.md](file:///C:/Users/zewen/repos/rex-windows/docs/specs/03-ui-ux-and-player.md)
- **只读工具链实测结果**：
  - `cargo test --manifest-path src-tauri/Cargo.toml`：**126 passed / 0 failed**（22.96s，含真实 `libmpv-2.dll` 集成测试）
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`：**0 warnings / exit 0**（1.06s）
  - `pnpm exec tsc --noEmit`：**0 errors / exit 0**
  - `pnpm test`（Vitest）：**10 files / 117 passed / 0 failed**（10.63s）
  - 资源哈希与打包产物核验：
    - `cas.glsl`、`anime4k-fast.glsl`、`anime4k-hq.glsl` SHA-256 与 [tuning.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/tuning.rs#L98-L111) 100% 一致；
    - `libmpv-2.dll` SHA-256（`c9df787df3da482524d5156819b5dbd348fc7daa9b93f2d35f5dad234b1eb1ea`）与 [libmpv.LICENSE.txt](file:///C:/Users/zewen/repos/rex-windows/src-tauri/resources/libmpv.LICENSE.txt#L14) 100% 一致；
    - [icon.ico](file:///C:/Users/zewen/repos/rex-windows/src-tauri/icons/icon.ico) 内嵌 5 层 32bpp 图像（`16/32/48/128/256px`）；
    - 已产出 NSIS 安装包 `Rex_0.1.0_x64-setup.exe`（44,199,683 B ≈ 42.15 MiB）与 MSI 安装包 `Rex_0.1.0_x64_en-US.msi`（60,989,440 B ≈ 58.16 MiB）。

---

## 1. 评审总览与缺陷统计

Phase 5 整体工程完成度高，**安全边界与底层架构基本功非常扎实**，**未发现阻塞级安全漏洞或越权问题（P0 = 0）**：

- **零越权与零路径防线严密**：19 个 Phase 5 命令在 `build.rs`、`lib.rs`、`capabilities/player.json`、`require_window_label` 四处 100% 同步；前端 `src/lib/tauri.ts` 所有封装参数名与 Rust 签名零错配；`PLAYER_WRITABLE_SETTING_KEYS` 严格限定为 34 个非敏感键且彻底封堵 `proxy.*`/`smbDirectUncFallback`/`controls.shortcuts`/`cache.*`/`player.hwdec` 等高危键；`local_media.rs` 对截图、外挂字幕、本地弹幕、着色器均通过 `lock_parent_chain`（无 `FILE_SHARE_DELETE` 锁目录链）+ `FILE_FLAG_OPEN_REPARSE_POINT` + `GetDriveTypeW` 消除 UNC 与 TOCTOU 风险，`MediaOrigin::UserExternalSubtitle` 不派生 `Deserialize`。
- **核心引擎与协议质量过硬**：主副字幕槽位直连 `aid`/`sid`/`secondary-sid` 并拦截双图形字幕与图形副字幕冲突；`subtitle.hdrSubtitlePeakNits` 仅写 `sub-hdr-peak` 不改 `target-peak`；`subtitle.imageScale` 仅缩放图形主字幕不放大文本字幕；换源保留当前位置并在首帧前 `END_FILE(ERROR)` 执行单次无循环回退且不泄露代理租约；选集严守 `authorized_episode_ids`；`rex.db` v4→v5 与 `cache.db` v3→v4 无损迁移且 `allSafe` 清理不触碰 `rex.db::skip_segments`；第三方跳过源严守 HTTPS、4s 超时、256 KiB 体积上限与零 Drivemby 凭证；`rex-img://` Trickplay/Chapter 路由严格防路径穿越、防 SVG 与 `nosniff`；本地弹幕 XML/JSON 拒绝 XXE 且正确映射 Bilibili `p[3] → p[2]` 颜色。
- **UI/UX 与打包规范落实到位**：全仓零 `lucide-react`；`html.window-player` 独立 Cinema-Dark 令牌与三档玻璃材质、降透明纯色降级、降动效双链、`StartupSpecHud`、`PixelDinoLoader` 原创 32×32 画布、`PlayerTimeline` 6 层轨道、8 项快捷键/IME 守卫与分级 `Esc` 消费、`Select` 捕获阶段拦截 `Esc`、生产 CSP 与 `rex.manifest`（`PerMonitorV2` + `longPathAware`）全部到位。

但经逐文件实证走查，仍发现 **5 项重要功能/规格缺陷（P1）** 与 **7 项健壮性/细节优化项（P2）**，涉及：**在线弹幕跨代次重放已吊销的一次性 `episodeRef` UUID 必报错、Win32 文件选择弹窗缺失全屏态让渡、弹幕暂停超过 1.2s 后继续播放清空已冻结弹幕、跳过编辑器重复选中当前锚点破坏区间、外挂/在线字幕导入后 `track-list` 刷新竞态导致副字幕槽与插件标记错乱**。请修复全部 5 项 P1 并补齐回归测试后重新送审放行。

| 严重级别 | 数量 | 核心问题摘要 |
|---|---:|---|
| **P0（阻塞/高危安全）** | **0** | 无阻塞级安全漏洞、越权或构建失败 |
| **P1（重要缺陷/规格偏差）** | **5** | 在线弹幕持久化代次句柄 `episodeRef` 导致重播/换源必报 `expiredCandidate`；`pick_local_file` 仅处理 `topmost` 忽略 `fullscreen` 让渡；`DanmuCanvas` 暂停 >1.2s 恢复清空冻结弹幕；`SkipEditorPanel` 重选当前锚点破坏区间且 `fromEnd` 微调反向；`AddSubtitle` 未同步刷新轨道导致副字幕槽与插件标记竞态 |
| **P2（优化/非阻塞）** | **7** | `get_all_settings_for_window` 漏接 `legacy_skip_setting`；「保存为默认」未按 16 项上限分批；着色器运行时降级未同步 UI 回显；`on_stop_requested` 残留部分 Phase 5 字段；`player_retry_current` 回到初始 `start_ticks`；指定线路 `get_playback_info_on_line` 绕过 401 单次重登；季作用域禁用条件/删除提示文案/字幕错误码映射/角标 10px 细节 |

---

## 2. P5-B1 ~ P5-B10 与 §8 Release Gates 核查矩阵

| 门禁项 | 判定 | 实证说明（文件与行号） |
|---|---|---|
| **P5-B1** `mpv-actor` 轨道槽位、实测能力、`MediaSpec` 遥测、HDR 字幕峰值、`imageScale`、着色器白名单 | **PARTIAL** | `aid`/`sid`/`secondary-sid` 槽位观察（[actor.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs#L97-L109), [L1591-L1613](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs#L1591-L1613)）、`sub-hdr-peak` 隔离（[tuning.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/tuning.rs#L332-L334)）、`imageScale` 仅作用于图形主字幕（[tuning.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/tuning.rs#L234-L240), [L314-L331](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/tuning.rs#L314-L331)）、3 个 SHA-256 校验着色器（[tuning.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/tuning.rs#L94-L122)）与 `cacheSpeedKbps`/`demuxerCacheBytes` 遥测均达标；**扣分项**：`AddSubtitle` 执行 `sub-add` 后未同步刷新 `track-list` 与槽位导致前端竞态（**P1-5**）；运行时着色器被拒绝后 UI 仍回显失败预设（**P2-3**）。 |
| **P5-B2** 双图形字幕冲突、零路径截图/字幕/弹幕、TOCTOU/Reparse 拦截、弹窗置顶与全屏焦点让渡 | **PARTIAL** | 双图形字幕/图形副字幕冲突拦截（[actor.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs#L1701-L1722)）、零前端路径签名（[tuning.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/tuning.rs#L914-L932), [local_media.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/local_media.rs#L354-L388), [L711-L749](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/local_media.rs#L711-L749)）、`lock_parent_chain` + `FILE_FLAG_OPEN_REPARSE_POINT` + `GetDriveTypeW` + `MediaOrigin::UserExternalSubtitle` 无 `Deserialize` 与 PNG 句柄原地校验（[local_media.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/local_media.rs#L30-L128), [L858-L883](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/local_media.rs#L858-L883)）均严密到位；**扣分项**：`pick_local_file` 仅临时解除/恢复 `topmost`，**未处理 `fullscreen` 全屏态让渡**（**P1-2**）。 |
| **P5-B3** 会话上下文、换源保位与单次回退、选集授权边界、旧代次 `Ended→DB→Stopped` 串行 | **PASS** | 换源实时读取位置（[coordinator.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator.rs#L413-L435)）、前置失败仅吊销新租约并保留原会话（[coordinator.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator.rs#L483-L490)）、首帧前 `EndReason::Error` 通过 `Option::take()` 严格单次回退原线路并发射 `player://source-fallback`（[coordinator.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator.rs#L1374-L1378), [L1449-L1451](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator.rs#L1449-L1451); [session.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator/session.rs#L1256-L1274)）、选集严守 `authorized_episode_ids`（[session.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator/session.rs#L973), [L1277-L1295](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator/session.rs#L1277-L1295)）、旧代次串行 `Ended→DB→Stopped` 通过真实单测验证。次要优化见 **P2-5 / P2-6**。 |
| **P5-B4** 四文件权限同步、`player_update_preference(s)` 34 键白名单零越权、`player.json` 最小权限 | **PASS** | 19 个 Phase 5 命令在 [build.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/build.rs)、[lib.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/lib.rs)、[player.json](file:///C:/Users/zewen/repos/rex-windows/src-tauri/capabilities/player.json) 与各命令 `require_window_label` 100% 同步；[PLAYER_WRITABLE_SETTING_KEYS](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/mod.rs#L132-L167) 严格限定 34 键且由前后端交叉测试锁死（[phase5-units.test.ts](file:///C:/Users/zewen/repos/rex-windows/src/test/phase5-units.test.ts#L116-L118)）；[player.json](file:///C:/Users/zewen/repos/rex-windows/src-tauri/capabilities/player.json) 无 `settings_set`/`rexscript_list_modules`/`drivemby_*` 越权项。次要优化见 **P2-1 / P2-2**。 |
| **P5-B5** `rex.db` v4→v5 与 `cache.db` v3→v4 无损迁移、降级拦截、`allSafe` 清理禁区 | **PASS** | `rex.db` 纯 DDL 升 v5（含 `rex.db.bak-v4` 备份与降级拦截）、`cache.db` 原地升 v4 新增 `skip_provider_cache`；[cache.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/cache.rs) 仅在 `MediaMetadata`/`AllSafe` 清理 `skip_provider_cache` 且绝不触碰 `rex.db::skip_segments`；`fromEnd` 锚点公式与表 `CHECK` 约束严格自洽，单测全绿。 |
| **P5-B6** 5 源跳过引擎、SSRF/凭证隔离、手动标记 CRUD 与去重状态机 | **PARTIAL** | 后端 5 源优先级合并（[skip/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/skip/mod.rs)）、第三方源走 `RexNetService::fetch_controlled_bytes`（HTTPS、4s 超时、256 KiB 上限、零 Drivemby 令牌，[segments.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator/segments.rs#L544-L577)）、手动标记绑定当前会话 `media_key`、`skipStateMachine.ts` 去重状态机均正确；**扣分项**：前端 [SkipEditorPanel.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/player/panels/SkipEditorPanel.tsx#L50-L73) 重选当前锚点会破坏区间，且 `fromEnd` 下 `±1s` 方向反向（**P1-4**）；次要细节见 **P2-7**。 |
| **P5-B7** `rex-img://` Trickplay/Chapter 缩略图代理、匿名重定向、SVG 拦截与前端降级 | **PASS** | `parse_rex_img_route` 严验宽 `64..=1920` 与 tile `<=10_000`（[lib.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/lib.rs#L878-L902)）；`validate_external_image` 魔数+白名单拦 SVG 并返回 `nosniff`；`PlayerTimeline` 实现 60ms 节流、换代取消、连续 2 次 404 熔断降级与纯时间气泡（[phase5-player.test.tsx](file:///C:/Users/zewen/repos/rex-windows/src/test/phase5-player.test.tsx#L238-L271)）。 |
| **P5-B8** 弹幕本地安全解析（零 XXE / 颜色映射 / 截断）、插件上下文注入、`DanmuCanvas` 渲染 | **FAIL** | 后端 XML/JSON 零 XXE、`<=16 MiB`、`<=50,000` 截断、Bilibili `p[3]→p[2]` 颜色映射（[local_media.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/local_media.rs#L401-L709), [L890-L923](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/local_media.rs#L890-L923)）与插件参数注入及空闲零 `rAF` 达标；**失败项**：① `useDanmuSource.ts` 持久化代次句柄 `episodeRef` 并在新代次重放，导致重播/换源必然报 `rexscript.danmu.expiredCandidate`（**P1-1**）；② `DanmuCanvas.tsx` 暂停超 1.2s 后继续播放会清空屏幕已冻结弹幕（**P1-3**）。 |
| **P5-B9** 前端视觉/交互体验、7 大抽屉、8 项快捷键/手势、`RexVideoHost` 几何持久化 | **PARTIAL** | Cinema-Dark 隔离、`StartupSpecHud`、`PixelDinoLoader`、`PlayerTimeline`、8 项快捷键与 IME/编辑框守卫、分级 `Esc`、长按临时倍速防污染、`RexVideoHost` 多屏 `rcWork` 钳位持久化（[win32_host.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/win32_host.rs#L132-L138), [L560-L565](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/win32_host.rs#L560-L565), [L1045-L1052](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/win32_host.rs#L1045-L1052)）与双语键一致性全部达标；受 **P1-1 / P1-3 / P1-4 / P1-5** 影响暂判 `PARTIAL`。 |
| **P5-B10** 生产 CSP、`rex.manifest`、NSIS/MSI 打包、资源归属与工具链验收 | **PASS（需补真机安装验收）** | 生产 CSP、`targets: ["nsis", "msi"]`、NSIS `currentUser`/`lzma`/中英双语、`downloadBootstrapper`、`PerMonitorV2` + `longPathAware`、5 层 `icon.ico`、着色器与 `libmpv-2.dll` 哈希及许可归属全部验证通过；`cargo test` / `clippy` / `tsc` / `vitest` 全绿且已生成 NSIS/MSI 安装包。**注意**：P1 整改并重新打包后，仍须按 §7.2(4) 完成脱离源码目录与中文路径的真实安装/播放/升级/卸载人工签收（且对外公开发布前留意 `libmpv.LICENSE.txt` 的 GPL/LGPL 合规切换）。 |

---

## 3. 详细审查发现（按严重度分级）

### P0（阻塞 / 高危安全）

本次终审**未发现 P0 级问题**。

---

### P1（重要缺陷 / 规格偏差）

#### [P1-1] 在线弹幕将代次绑定的一次性 `episodeRef` UUID 持久化到 `localStorage` 并跨代次重放，导致重播、重启或换源后必然报 `rexscript.danmu.expiredCandidate`
- **归属门禁**：`P5-B8` / `P5-B9`
- **位置**：
  - [useDanmuSource.ts](file:///C:/Users/zewen/repos/rex-windows/src/components/player/useDanmuSource.ts#L8-L70)（重点见 `L8`、`L30`、`L36`、`L47-L53`、`L66-L68`）
  - 后端契约：[media.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/rexscript/media.rs#L322-L338)、[L388-L441](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/rexscript/media.rs#L388-L441)、[manager.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/rexscript/manager.rs#L3531-L3551)、[coordinator.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator.rs#L1389)
- **根因与复现路径**：
  1. Rust 端 `CandidateRegistry` 出于安全隔离设计（H8），在 `register_danmu_animes` / `register_danmu_episodes` 时为每集生成一个随机 `Uuid::new_v4()` 作为不透明句柄 `episodeRef`，绑定内存态 `expected_generation` 与 `CANDIDATE_TTL`；当旧代次 `Ended` 时，`coordinator.rs:1389` 立即调用 `revoke_generation_candidates(gen)` 吊销该代次全部弹幕句柄；`resolve_danmu_episode` 只要发现句柄缺失、过期或 `expected_generation` 不匹配，即返回 `rexscript.danmu.expiredCandidate`。
  2. 但前端 `useDanmuSource.ts:30` 在首次加载在线弹幕成功后将 `{ installId, episodeRef, title }` 写入 `localStorage`（键 `rex.player.danmu.v1.${mediaKey}`），并在 `L47-L53` 监听 `[generation, mediaKey]`，一旦进入新代次（关闭后重播同一影片、重启应用、或在片源抽屉切换线路/版本触发 `generation` 自增）就自动拿出旧 `episodeRef` 调用 `rexscriptGetDanmuComments(saved.installId, generation, saved.episodeRef)`。
  3. 该调用在真实 Rust 后端**100% 失败**并返回 `rexscript.danmu.expiredCandidate`；且 `L36` 仅静默忽略 `player.dialogCancelled` 与 `player.staleGeneration`，既不清理已失效的 `localStorage` 记录，也直接把错误文案暴露在弹幕面板顶部，导致此后每次打开该影片都会反复弹出失败横幅。同代次内若 `CANDIDATE_TTL` 过期后点击「重新加载」（`L66-L68`）同样必然失败。
  4. 现有单测 [phase5-player.test.tsx](file:///C:/Users/zewen/repos/rex-windows/src/test/phase5-player.test.tsx#L570-L599) 使用静态 stub 未模拟 `expectedGeneration` 校验与代次吊销，因此漏检。
- **修复建议**：
  - 停止将一次性代次句柄 `episodeRef` 持久化到 `localStorage`。
  - 方案 A（纯前端最小改动）：仅在当前代次内存中保留 `episodeRef`；若需记住用户上次使用的弹幕插件偏好，仅持久化 `{ installId, title }` 作为默认选中模块，或在触发 `rexscript.danmu.expiredCandidate` 时自动清除失效缓存并引导用户重新检索/自动通过当前 `generation` 的 `rexscriptSearchDanmu` + `rexscriptGetDanmuDetail` 重新获取新代次句柄。
  - 方案 B（完整跨会话自动重绑）：若产品需要跨会话自动加载已绑定在线弹幕，应在 Rust 端维护按 `(media_key)` 受控持久化的弹幕绑定记录（不向前端暴露原始上游 ID，由 Rust 在新代次直接调用 `invoke_danmu_comments`），而非让前端缓存随机 UUID。
  - 补充测试：在 `phase5-player.test.tsx` 中模拟跨 `generation` 返回 `rexscript.danmu.expiredCandidate`，验证不会遗留死缓存或挂出无意义的持久化错误。

---

#### [P1-2] Win32 原生文件选择器仅临时解除 `topmost`，未处理 `fullscreen` 全屏态焦点/Z-order 让渡，违反 `phase5-arch-review.md §1.4(2) & §5.2`
- **归属门禁**：`P5-B2`
- **位置**：
  - [local_media.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/local_media.rs#L317-L352)
  - 全屏窗口实现参照：[win32_host.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/win32_host.rs#L613), [L856-L927](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/win32_host.rs#L856-L927)
  - 架构基线：[phase5-arch-review.md](file:///C:/Users/zewen/repos/rex-windows/docs/reviews/phase5-arch-review.md#L121-L125), [L453-L455](file:///C:/Users/zewen/repos/rex-windows/docs/reviews/phase5-arch-review.md#L453-L455)
- **根因与风险**：
  1. 架构评审 §1.4(2) 与 §5.2 明确要求：在弹出模态 Win32 `IFileOpenDialog`（导入外挂字幕或本地弹幕）前，若窗口处于 **`topmost` 或 `fullscreen` 态**，必须先临时解除/让渡焦点并在弹窗结束后安全恢复。
  2. `pick_local_file`（`local_media.rs:326-347`）仅检查并恢复 `restore_topmost`，完全未检查 `current_window_state().fullscreen`。
  3. 在 Plan A 双窗口架构下，全屏态通过 `ITaskbarList2::MarkFullscreenWindow(overlay_hwnd, TRUE)` 将无边框透明覆层标为全屏窗口，且 `overlay_hwnd` 是 `host_hwnd` 的 owned 顶层窗口。调用 `dialog.Show(Some(host_hwnd))` 时，Win32 模态循环仅禁用 `host_hwnd` 而不会禁用同级 owned 的 `overlay_hwnd`；全屏时覆层与全屏标记极易遮挡文件对话框或导致用户点击覆层后将模态框压入底层，造成窗口看似“卡死”。
- **修复建议**：
  - 在 `pick_local_file` 中同时读取 `let state_before = rt.windows.current_window_state();`，若 `state_before.fullscreen` 为 `true`，在显示文件对话框前先调用 `rt.windows.set_fullscreen(app, Some(false)).await`（或至少临时解除 `MarkFullscreenWindow` 并对 `overlay_hwnd` 执行 `EnableWindow(overlay, FALSE)` 防止抢焦点），并在对话框退出后（无论成功/取消/异常）在异步收尾逻辑中统一恢复 `fullscreen` 与 `topmost`，同时向 `mpv-actor` 补发 `ActorCommand::SyncFullscreenFlag`。

---

#### [P1-3] `DanmuCanvas` 在暂停超过 1.2 秒后继续播放会误判为 Seek 跳变，清空屏幕上原本已冻结的弹幕，违反 UI/UX 规格 §6.4
- **归属门禁**：`P5-B8` / `P5-B9`
- **位置**：[DanmuCanvas.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/player/DanmuCanvas.tsx#L138-L143)
- **根因与复现路径**：
  ```ts
  useLayoutEffect(() => {
    const now = performance.now();
    const predicted = clock.current.position + (paused ? 0 : (now - clock.current.stamp) / 1000 * rate);
    if (Math.abs(position - predicted) > 1.2 || position < clock.current.position - 0.1) reset();
    clock.current = { position, stamp: now };
  }, [position, paused, rate]);
  ```
  1. `predicted` 使用了**本次变更后的新 `paused`（与新 `rate`）**来推算「上一次同步 `clock.current.stamp` 到当前 `now` 之间」的预期进度，而不是使用该时间段内实际生效的旧 `paused`/`rate`。
  2. 复现：视频播放到 `00:10` 时屏幕上正飘着若干弹幕，用户按空格暂停 `2` 秒（此时弹幕正确冻结在原位），随后再按空格恢复播放。恢复瞬间 `paused` 变为 `false`、`position` 仍为 `10.0`，但 `now - clock.current.stamp ≈ 2000ms`，于是 `predicted ≈ 12.0`，`|10.0 - 12.0| = 2.0 > 1.2`，立即调用 `reset()` 清空整个画布上的所有冻结弹幕！
  3. 违反 [phase5-ui-ux-design-spec.md](file:///C:/Users/zewen/repos/rex-windows/docs/design/phase5-ui-ux-design-spec.md#L646-L654) §6.4（「暂停时冻结在当前位置，恢复播放后从原位顺滑继续」）。同样，刚切换播放倍速时也会用新 `rate` 错算上一段间隔。
- **修复建议**：
  - 将 `clock.current` 扩展为 `{ position, stamp, paused, rate }`，在 `useLayoutEffect` 中依据**上一段状态** `clock.current.paused` 与 `clock.current.rate` 计算 `predicted`，然后再把最新的 `{ position, stamp: now, paused, rate }` 写入 `clock.current`（且在 `reset()` 中同样保存当前 `paused` 与 `rate`）。
  - 在 `phase5-player.test.tsx` 补充用例：暂停并推进模拟时钟 `2500ms` 后恢复播放，断言原屏幕弹幕保留且未调用清屏重置。

---

#### [P1-4] 跳过编辑器重复选择当前锚点会无条件反转并破坏 `[startSec, endSec]` 区间；`fromEnd` 模式下 `−1s / +1s` 按钮调整方向与时间轴相反
- **归属门禁**：`P5-B6` / `P5-B9`
- **位置**：
  - [SkipEditorPanel.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/player/panels/SkipEditorPanel.tsx#L50-L73)
  - 关联组件：[Select.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/ui/Select.tsx#L123-L128)
- **根因与复现路径**：
  1. `Select.tsx:123-128` 在用户点击任意选项（含当前已选中选项）时都会触发 `onChange(opt.value)`。
  2. `SkipEditorPanel.tsx:70-72` 的锚点切换回调未校验 `anchor === marker.anchor`，直接无条件将时间翻转：
     ```tsx
     onChange={(anchor) => setMarker({ ...marker, anchor, startSec: Math.max(0, duration - marker.endSec), endSec: Math.max(0, duration - marker.startSec) })}
     ```
     **复现**：总时长 `200s` 时，用户在默认的「从片头计算（`absolute`）」模式下设好 `30s ~ 90s`，若打开锚点下拉框又点击「从片头计算」，`marker` 会保持 `anchor: "absolute"` 但区间被悄悄篡改为 `110s ~ 170s`！
  3. 同时，当 `anchor === "fromEnd"` 时，`L52` 将第一行（「开始时间」）绑定至 `endSec`（距片尾较大偏移），但 `L58-L59` 对 `marker[field]` 直接 `- 1` / `+ 1`：点击「开始时间 `+1s`」反而使 `endSec` 增大 1 秒，即把时间轴上的起点向片头**提前** 1 秒；且数值框旁缺少「距片尾（秒）」说明，极易让用户误操作。
- **修复建议**：
  - 在 `SkipEditorPanel.tsx:72` 增加 `if (anchor === marker.anchor) return;` 守卫，并对换算结果做两位小数四舍五入（`Math.round(... * 100) / 100`），避免 IEEE-754 浮点尾数。
  - 在 `fromEnd` 模式下将 `−1s / +1s` 统一按真实时间轴方向映射（时间轴前进 `+1s` 对应距片尾偏移 `-1`），并在标签上明确提示当前数值单位为「距片尾秒数」（或统一按绝对时间戳编辑，仅在保存时换算为 `fromEnd` 偏移）。

---

#### [P1-5] `ActorCommand::AddSubtitle` 未在返回前同步刷新 `track-list` 与槽位，与 `SubtitlesPanel.attach()` 存在竞态，导致副字幕槽分配与插件标记错乱
- **归属门禁**：`P5-B1` / `P5-B2` / `P5-B9`
- **位置**：
  - [actor.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs#L2449-L2459)
  - [SubtitlesPanel.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/player/panels/SubtitlesPanel.tsx#L44-L57)
- **根因与复现路径**：
  1. `actor.rs:2456-2458` 调用 `api.command(handle, &["sub-add", validated.as_str(), "select", ...])` 后立即 `reply.send(res)`，**没有**同步读取 `track-list`、`sid`、`secondary-sid` 并更新 `tracker.snapshot`，也没有重新应用 `subtitle.imageScale`。在 libmpv 中，`PROP_TRACK_LIST` / `PROP_SID` 属性变更通知是异步排入事件循环的。
  2. 前端 `SubtitlesPanel.tsx:44-57` 在 `playerPickAndAddSubtitle` 或 `rexscriptApplySubtitle` 返回后，立即发起 `await playerGetStatus()`（对应 `ActorCommand::GetSnapshot`），试图找出新增加的外挂字幕轨 ID（`next.tracks.find(... && !previous.has(track.id))?.id ?? next.selectedTracks.primarySubtitleId`），随后：① 标记为插件字幕（`onPluginTrack(addedId)`）；② 若当前选中的是「副字幕槽」，再调用 `playerSetTracks(gen, { primarySubtitleId: primary?.id, secondarySubtitleId: addedId })` 把新字幕挪到副字幕槽并恢复原主字幕。
  3. 在真实 libmpv 运行时，`GetSnapshot` 很可能先于 `PROP_TRACK_LIST` 被 actor 消费，导致 `next.tracks` 仍是旧轨道列表，`addedId` 错误回退为**原有的主字幕 ID**，最终引发双重故障：
     - 旧的内置主字幕被错误打上「插件字幕」分组标签；
     - 在「副字幕槽」导入本地或在线字幕时，因 `primary?.id !== addedId` 为 `false`，新字幕不会被移至副字幕槽，反而因 `sub-add ... select` 静默顶替了原本的主字幕！
  4. 现有前端测试 [phase5-player.test.tsx](file:///C:/Users/zewen/repos/rex-windows/src/test/phase5-player.test.tsx#L558-L565) 手工 mock 了 `player_get_status` 立即返回新轨 `id: 19`，未能覆盖真实 libmpv 异步属性时序。
- **修复建议**：
  - 在 `actor.rs:2456` `sub-add` 成功后，同步执行 `tracker.update_track_list(mpv.value("track-list"))`、`tracker.refresh_track_slots(&mpv)`、`prefs.apply("subtitle.imageScale", &mpv, &mut tracker.snapshot)`，并设置 `snapshot_dirty = true; snapshot_force_immediate = true;`。
  - 更佳实践：若 `sub-add` 支持直接指定目标槽位或在命令返回体中直接携带更新后的 `PlayerSnapshot`（及新添加的 `trackId`），可彻底消除前端二次 `playerGetStatus()` 轮询竞态，并补充 libmpv 真实集成测试验证 `AddSubtitle` 后立即可见新外挂字幕轨。

---

### P2（优化 / 非阻塞）

#### [P2-1] `get_all_settings_for_window` 漏接 `legacy_skip_setting` 兼容推导，与 `get_setting_for_window` 语义不一致
- **位置**：[storage/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/mod.rs#L1203-L1211) vs [L1235-L1244](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/mod.rs#L1235-L1244)
- **说明**：当数据库仅有旧键 `player.autoSkipIntro = true` / `player.autoSkipCredits = true` 而未写入新键 `player.skipIntroMode` / `player.skipCreditsMode` 时，`settings_get` 会将其推导为 `"auto"`，但 `settings_get_all` 直接返回默认值 `"manual"`。虽然播放窗口在 `skipStateMachine.ts:22-27` 做了前端补偿，但依赖 `settings_get_all` 初始化的设置窗口或其他消费者仍会拿到 `"manual"`。
- **建议**：在 `get_all_settings_for_window` 的未命中分支复用 `legacy_skip_setting` 逻辑，保持单键与全量查询严格一致。

#### [P2-2] 「保存为默认」批量提交未按后端 16 项上限分片
- **位置**：[usePlayerPreferences.ts](file:///C:/Users/zewen/repos/rex-windows/src/components/player/usePlayerPreferences.ts#L22-L38) vs [storage/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/mod.rs#L1406-L1411)
- **说明**：单次会话在字幕（8 键）、弹幕（9 键）、视频（5 键）、倍速/剩余时间（2 键）中最多可同时改动 24 个白名单键；后端 `validate_player_preferences` 硬限制单批 `<= 16` 项，超过时整批失败报 `validation.invalidArg`。
- **建议**：前端 `save()` 按每批 `<= 16` 项顺序分片提交，或将后端批量上限放宽至 `PLAYER_WRITABLE_SETTING_KEYS.len()`（34）。

#### [P2-3] 运行时着色器被 libmpv 拒绝降级后，信息与调校面板仍显示失败预设且可被「保存为默认」
- **位置**：[tuning.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/tuning.rs#L128-L137)、[VideoPanels.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/player/panels/VideoPanels.tsx#L98-L100)、[PlayerWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/PlayerWindow.tsx#L204-L212)
- **说明**：`reject_active_shader` 仅重置 `active_video_enhancement = Off` 并从 `available_enhancements` 移除该预设，但未同步回落 `video_enhancement`；前端 `InfoTuningPanel` 绑定 `snapshot.videoEnhancement` 且未在 `activeVideoEnhancement !== videoEnhancement` 时展示降级提示，用户还可能误把失败预设保存为默认。
- **建议**：在 `reject_active_shader` 同步置 `snapshot.video_enhancement = VideoEnhancement::Off`，或在 `InfoTuningPanel` 中展示「着色器加载失败，已自动回退关闭」横幅并以 `activeVideoEnhancement` 作为实际选中态。

#### [P2-4] `on_stop_requested` 进入 `Idle` 时未清空部分 Phase 5 会话态字段
- **位置**：[actor.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs#L1174-L1198)
- **说明**：停止播放后未重置 `segments`、`subtitle_conflict`、`cache_speed_kbps`、`demuxer_cache_bytes`、`audio_delay_sec`、`sub_delay_sec`（下次 `begin_load` 会覆盖，但 `Idle` 期状态快照会残留上一会话信息）。
- **建议**：在 `on_stop_requested` 中一并清空上述字段。

#### [P2-5] `player_retry_current` 在播放中途出错后重试时回到开播初始位置而非最近进度
- **位置**：[session.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator/session.rs#L1034-L1038)、[coordinator.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator.rs#L502-L509)
- **说明**：`LastAuthorizedPlayback::Drivemby` 固定记录了首次启动时的 `start_ticks`。若播放中途断网进入 `Error` 态（此时 `Ended(Error)` 已将最新进度写入 `user_media_state`），点击「重试」仍会从最初起播点重播。
- **建议**：对于已到达 `FileLoaded` 后的 `Drivemby` 重试，将 `request.start_ticks` 设为 `None` 以自动复用最新 `user_media_state` 进度（或读取最后一次 `last_pos_ticks`）。

#### [P2-6] 指定备用服务器线路的 `get_playback_info_on_line(Some(idx))` 绕过了 401 单次自动重登
- **位置**：[media_client.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L2020-L2048)
- **说明**：`Some(idx)` 分支直接调用 `self.api_client.post(...)` 而未走 `send_authed`，若切换线路瞬间恰好令牌失效返回 `401`，将直接报错而非触发一次静默重登。
- **建议**：抽象带显式 `base_url` 参数的内部 `send_authed_on_base`，使备用线路同样具备 401 单次防抖重登能力。

#### [P2-7] 若干边界交互、提示文案与微标字号细节
- **跳过编辑器「当前季」作用域禁用条件与后端不一致**：[SkipEditorPanel.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/player/panels/SkipEditorPanel.tsx#L67-L68) 仅检查 `!context?.seasonId`，而后端 [segments.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator/segments.rs#L28-L38) 要求 `series_id && catalog_id && season_number` 均存在才生成 `season_key`；建议前端改为 `!(context?.seriesId && context?.catalogId && context?.seasonNumber != null)`。
- **删除手动片段误弹「已保存手动片段」提示**：[PlayerWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/PlayerWindow.tsx#L470-L475) 中 `onSegments` 同时服务保存与删除，删除时仍弹出 `t.skip.savedToast`；建议区分动作文案。
- **外挂字幕导入吞掉 `staleGeneration` 错误码**：[local_media.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/local_media.rs#L387) 将 `add_subtitle_coordinated` 所有错误一律映射为 `player.subtitleInvalid`，建议在检测到 `staleGeneration` 时透传原错误码以便前端静默忽略。
- **角标微字号与 6 级字号表差 1px**：[player.css](file:///C:/Users/zewen/repos/rex-windows/src/pages/player.css#L67-L70) 中 `.player-corner-badge` 使用 `font-size: 10px`，与 [phase5-ui-ux-design-spec.md](file:///C:/Users/zewen/repos/rex-windows/docs/design/phase5-ui-ux-design-spec.md#L120-L132) 最小 11px 规范微差，建议调整为 `11px`（同时适当加宽 `min-width: 15px; height: 15px`）。

---

## 4. 整改复审清单（放行前置条件）

请按以下顺序完成整改并补充对应自动化测试后提请复审：

1. **修复 P1-1（`useDanmuSource.ts`）**：移除对代次句柄 `episodeRef` 的 `localStorage` 持久化与跨代次重放，妥善处理 `rexscript.danmu.expiredCandidate`，并补充跨代次/过期单测。
2. **修复 P1-2（`local_media.rs`）**：在 `pick_local_file` 弹出 Win32 模态文件框前同步处理并收尾恢复 `fullscreen`（与 `topmost`）及 `SyncFullscreenFlag`。
3. **修复 P1-3（`DanmuCanvas.tsx`）**：基于上一段时钟的 `paused`/`rate` 计算 `predicted`，保证暂停 >1.2s 恢复后冻结弹幕原位继续移动，并补充 Vitest 回归测试。
4. **修复 P1-4（`SkipEditorPanel.tsx`）**：增加 `if (anchor === marker.anchor) return;` 守卫、浮点两位舍入，并修正 `fromEnd` 模式下 `−1s / +1s` 方向与单位提示。
5. **修复 P1-5（`actor.rs` + `SubtitlesPanel.tsx`）**：在 `AddSubtitle` 成功后同步刷新 `track-list`、轨道槽位与 `imageScale`（或直接返回更新后的快照/轨 ID），消除副字幕槽与插件标记竞态，并补充 libmpv 集成测试。
6. **建议顺带处理 P2-1 ~ P2-7**，并在最终版本重新运行 `cargo test`、`cargo clippy --all-targets -- -D warnings`、`pnpm test`、`pnpm build`、`pnpm tauri build --bundles nsis,msi` 及 §7.2(4) 中文安装路径真机冒烟签收。
