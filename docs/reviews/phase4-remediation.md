# Rex for Windows — Phase 4 整改复核与终审归档报告

- **最终审查结论（Final Verdict）**：**`Approve`**
- **复核日期**：2026-12-05
- **审查性质**：只读终审复核（未修改任何 `src/` 或 `src-tauri/` 源码）
- **复核基线（SSOT）**：
  1. [phase4-code-review.md](file:///C:/Users/zewen/repos/rex-windows/docs/reviews/phase4-code-review.md)（初审发现清单：3 P0 + 8 P1 + 11 P2 + 8 P3）
  2. [phase4-arch-review.md](file:///C:/Users/zewen/repos/rex-windows/docs/reviews/phase4-arch-review.md)（§0 `P4-B1`–`P4-B10` 硬红线与 §5 Release Gates）
  3. [phase4-ui-ux-design-spec.md](file:///C:/Users/zewen/repos/rex-windows/docs/design/phase4-ui-ux-design-spec.md)

---

## 1. 复核结论总览与四项工程门禁实测

初审报告列出的 **3 项 Blocking (P0)**、**8 项 High (P1)**、**11 项 Medium (P2)** 及 **7 项已处理 Low (P3)** 均已完成代码级只读逐项核验并全部闭环（**Verified**）。§0 全部 10 条架构硬红线（`P4-B1`–`P4-B10`）与 §5 放行门禁全部转为 **PASS**，未发现任何新引入的 P0/P1 缺陷。

| 级别 | 初审数量 | 本轮复核通过 (`Verified`) | 遗留/延后 (`Residual`) | 说明 |
|---|---:|---:|---:|---|
| **Blocking (P0)** | 3 | **3** | 0 | 全部彻底闭环，含针对性自动化回归测试 |
| **High (P1)** | 8 | **8** | 0 | 全部彻底闭环，含跨进程/NTFS 联接点/重定向降级/代理隔离实测 |
| **Medium (P2)** | 11 | **11** | 0 | 全部彻底闭环，4 类测试盲区均已补齐 |
| **Low (P3)** | 8 | **7** | 1 (+1 新增微瑕) | `P3-2`（原始文件同目录外挂字幕）按计划延后；新发现 1 项低优先级 UX 细节（`RexScriptMediaDetail` 未渲染返回按钮，见 §6） |

### 四项工程门禁只读实测结果

| 门禁命令 | 实测结果 | 耗时 / 关键指标 |
|---|---|---|
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | **PASS**（exit 0，0 warnings） | 0.90s |
| `cargo test --manifest-path src-tauri/Cargo.toml` | **PASS**（**110 passed / 0 failed / 0 ignored**，较初审 96 例新增 +14 例） | 22.05s |
| `pnpm test`（Vitest） | **PASS**（**8 files / 88 passed / 0 failed**，较初审 67 例新增 +21 例） | 8.59s |
| `pnpm build`（`tsc --noEmit && vite build`） | **PASS**（exit 0，0 `>500 kB` 分块告警） | 3.60s；按窗口拆包：`MainWindow` `423.72 kB`（gzip `106.69 kB`）、`SettingsWindow` `103.55 kB`（gzip `27.79 kB`）、`PlayerWindow` `25.00 kB`（gzip `7.16 kB`） |

### 四文件权限矩阵交叉审计结果
经只读脚本全量比对：`build.rs`（132 条命令）== `lib.rs::generate_handler!`（132 条命令）== 4 份 `capabilities/*.json` 权限并集（132 条命令），差异数为 **0**；`capabilities/player.json` 严格锁定在 **19 条** 命令（零扩权）；Rust 单测 `every_phase4_command_uses_the_same_build_invoke_capability_and_window_partitions` 对全部 59 个 Phase 4 命令同步校验四处边界。

---

## 2. §0 硬红线（`P4-B1`–`P4-B10`）终审状态矩阵

| 硬红线 | 初审状态 | 终审状态 | 复核摘要 |
|---|---|---|---|
| **P4-B1** 数据库增量迁移与孤儿凭据回收 | PASS | **PASS** | 保持无回归，`rex.db` v3→v4 与 v0→v4 一致，`collect_referenced_secret_refs` 覆盖双凭据列。 |
| **P4-B2** `service_configs` 零明文、CAS 回滚、密码掩码恒为 `null` | FAIL | **PASS** | 5 种配置强类型 `deny_unknown_fields`、递归禁密键、写入与读取双层清理密码 `maskedHint`（含 `secretAction="keep"`）。 |
| **P4-B3** `player.json` 零扩权与窗口最小权限隔离 | FAIL | **PASS** | `main` 窗口全量清除对 31 个 `settings`-only 命令的直接调用；`tauriMock.ts` 加载真实 4 份能力清单执行拦截。 |
| **P4-B4** 本地目录受控选择与原始文件安全边界 | PARTIAL | **PASS** | 浏览与播放前均在 `fs::canonicalize` 之前先验 Reparse Point、之后复核禁区与规范路径一致性，NTFS Junction 实测拦截。 |
| **P4-B5** 受控 `rex-img://` 与头像 `≤512×512` 重编码 | FAIL | **PASS** | 头像完整解码限内存缩放至 `≤512px` 干净 PNG 重编码去 EXIF；`/ext` 强制 `image/*` 魔数白名单且全程禁止 HTTPS→HTTP 降级。 |
| **P4-B6** 13 种画板样式、编辑态隔离与窗口几何钳位 | PASS | **PASS** | RexScript 详情链路已闭环，全局首页锁全入口前后端拦截，无回归。 |
| **P4-B7** 画板导入/订阅白名单校验与 HTTPS 强制 | PARTIAL | **PASS** | `SavedFilterSnapshot`/Drivemby/LocalSubscriptions 全字段校验、外部 `installId` 强制剥离、订阅 3xx 重定向全程强制 HTTPS。 |
| **P4-B8** 缓存清理永久禁区与 `script_cache_epochs` | PASS | **PASS** | `ScriptSharedCache` 改走 `ScriptEngineHub::clear_shared_cache_only`，永久禁区与 epoch 递增完好。 |
| **P4-B9** Drivemby 5 端点降级与 7 天离线/故障缓存 | PARTIAL | **PASS** | 5 个端点均补齐 HTTP 5xx 回退 7 天 `api_response_cache` 逻辑并通过 503 单测验证。 |
| **P4-B10** 视觉铁律与跨窗口同步防回环 | PARTIAL | **PASS** | 全仓零原生 `<select>`、Phase 4 越界字号清零、冷启动 `selfHostedSubActive` 与 `library://sources-changed` / `environment://changed` 全部补齐。 |

---

## 3. Blocking (P0) 逐项复核清单（3 / 3 Verified）

### [P0-1] `main` 窗口跨权限调用清理、公开布尔状态与 Mock ACL 拦截 — **`Verified`**
- **核查依据**：
  - [ModuleDetailPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/ModuleDetailPage.tsx#L1-L484)：彻底移除对 `rexscriptGetModuleParams`、`rexscriptSetModuleEnabled`、`rexscriptUpdateModule`、`rexscriptRollbackModule`、`rexscriptUninstallModule`、`rexscriptSetModuleParams` 6 个 `settings`-only 命令的调用，改为只读参数表 `EntryParamTable` + 「在设置中管理」按钮（调用 `openSettingsWindow("modules")`）。
  - [BoardSection.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/board/BoardSection.tsx#L272-L279)：已移除 `rexscriptSetModuleEnabled`，禁用/缺失模块卡片统一通过 `openSettingsWindow("modules")` 跳转受信任设置窗。
  - [DiscoverPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/DiscoverPage.tsx#L28) / [L141](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/DiscoverPage.tsx#L141)：已移除 `useRexScriptTmdbConfig`，改为读取 `useAboutInfo().data?.tmdbKeyConfigured`。
  - **全仓扫描验证**：扫描除 `src/components/settings/`、`SettingsWindow.tsx`、`src/lib/tauri.ts`、`src/data/hooks.ts`、`src/test/` 外的所有前端文件，对全部 31 个 `settings`-only 命令及其封装 Hook 的调用数为 **0**（`DownloadPage.tsx` 亦未误调 `useCacheStats`）。
  - [workspace/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/mod.rs#L39-L40) / [L95-L107](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/mod.rs#L95-L107)：`AboutInfoDto` 仅暴露非敏感布尔值 `tmdbKeyConfigured` 与 `selfHostedSubActive`，不返回任何凭据引用或掩码。
  - [tauriMock.ts](file:///C:/Users/zewen/repos/rex-windows/src/test/tauriMock.ts#L1-L28)：静态导入全部 4 份 `src-tauri/capabilities/{main,settings,main-settings,player}.json`，每次 `invoke` 真实匹配 `allow-<kebab-cmd>` 与当前 `windowLabel`，越权即抛出 `auth.forbiddenWindow`。
- **回归测试**：[phase4-ipc.test.ts:10-18](file:///C:/Users/zewen/repos/rex-windows/src/test/phase4-ipc.test.ts#L10-L18)、[phase4-pages.test.tsx:49-81](file:///C:/Users/zewen/repos/rex-windows/src/test/phase4-pages.test.tsx#L49-L81)、Rust `password_mode_keep_clears_stored_hint_and_about_reports_public_status`。

### [P0-2] `service_configs` 强类型前后端契约对齐与密码掩码恒为 `null` — **`Verified`**
- **核查依据**：
  - [service_config.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L254-L330)：为全部 5 类服务定义 `#[serde(rename_all = "camelCase", deny_unknown_fields)]` 强类型结构体（`AiSubtitlesConfig`、`ReverseProxyConfig`、`SelfHostedSubConfig`、`TraktConfig`、`ProLicenseConfig`），并在 [L489-L508](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L489-L508) 提供历史旧键名读时规范化（`normalize_stored_config`）。
  - 前端类型定义 [phase4.ts:145-223](file:///C:/Users/zewen/repos/rex-windows/src/types/phase4.ts#L145-L223) 与全部 5 个面板载荷 100% 匹配：
    - [SelfHostedSubPane.tsx:78-86](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/SelfHostedSubPane.tsx#L78-L86)：提交 `enabled`、`serverUrl`、`authType`、`username`、`removeOnUnsubscribe`、`requireOtp`、`lastVerifiedAt`；
    - [AiSubtitlesPane.tsx:118-123](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/AiSubtitlesPane.tsx#L118-L123)：提交 `provider`、`enabled`、`baseUrl`、`model`；
    - [ReverseProxyPane.tsx:88-94](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/ReverseProxyPane.tsx#L88-L94) / [L174-L180](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/ReverseProxyPane.tsx#L174-L180)：提交 `name`、`proxyUrl`、`enabled`、`username`、`boundCatalogIds`；
    - [TraktPane.tsx:73-81](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/TraktPane.tsx#L73-L81) 与 [ProLicensingPane.tsx:53](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/ProLicensingPane.tsx#L53) 亦严格匹配。
  - **密码掩码双保险**：[service_config.rs:185-202](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L185-L202)（`compute_masked_hint` 默认 `password` 返回 `None`）、[L477-L483](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L477-L483)（`allows_masked_hint`），在写入落库 [L767](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L767)（覆盖 `secretAction = "keep"` 从 `token` 切回 `password` 的场景，主动写回 `NULL`）与读取映射 [L73-L75](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L73-L75) 双层过滤，确保密码模式 `maskedHint` 恒为 `null`。
- **回归测试**：Rust `service_config_strict_shapes_and_recursive_credentials`、`password_mode_keep_clears_stored_hint_and_about_reports_public_status`；Vitest [settings.test.tsx:86-135](file:///C:/Users/zewen/repos/rex-windows/src/test/settings.test.tsx#L86-L135)、[phase4-ipc.test.ts:86-96](file:///C:/Users/zewen/repos/rex-windows/src/test/phase4-ipc.test.ts#L86-L96)。

### [P0-3] RexScript 媒体卡片与最近打开进入模块详情链路 — **`Verified`**
- **核查依据**：
  - [boardActions.ts:110-161](file:///C:/Users/zewen/repos/rex-windows/src/components/board/boardActions.ts#L110-L161)：点击 RexScript 非人物卡片时，构造 `rexscriptItem: { installId, widgetId, item: raw }` 并以 `{ name: "detail", itemId: raw.id, rexscriptItem }` 入栈，绝不拼造 `rexscript:<installId>` 伪 `catalogId`。
  - [SearchPage.tsx:1159-1183](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/SearchPage.tsx#L1159-L1183) 与 [searchStore.ts:67](file:///C:/Users/zewen/repos/rex-windows/src/stores/searchStore.ts#L67)：点击最近打开记录时优先识别 `item.installId && item.itemId` 进入 `rexscriptItem` 详情（应用重启后 `localStorage` 已剥离临时载荷，自动以标题/封面/年份重建最小种子），且对 Drivemby 分支显式拦截 `!item.catalogId.startsWith("rexscript:")`；[navStore.ts:85-93, 118-121, 262-277](file:///C:/Users/zewen/repos/rex-windows/src/stores/navStore.ts#L85-L93) 在路由联合类型、序列化与反序列化三处同步兜底。
  - [MediaDetailPage.tsx:128-142](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/MediaDetailPage.tsx#L128-L142)：存在 `props.rexscriptItem` 时直接短路渲染 `<RexScriptMediaDetail>`，不挂载 `DrivembyMediaDetail`，彻底杜绝将插件 ID 传给 `drivemby_get_item`。
  - [RexScriptMediaDetail.tsx:1-137](file:///C:/Users/zewen/repos/rex-windows/src/components/detail/RexScriptMediaDetail.tsx#L1-L137)：先渲染种子海报/背景（均走受控 `resolveRexImageUrl`）/标题/年份/评分/简介；按 `hasLoadDetail || capabilities.includes("detail")` 调用 `rexscriptDetail` 补全详情；提供「在搜索中查找片库资源」按钮（跳转后 [SearchPage.tsx:574-587](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/SearchPage.tsx#L574-L587) 自动触发查询）；按 `capabilities.includes("stream")` 调用 `rexscriptResolveStream` 与 `playbackStartModule` 支持单源直播与多候选片源选择。
- **回归测试**：Vitest [phase4-pages.test.tsx:83-126](file:///C:/Users/zewen/repos/rex-windows/src/test/phase4-pages.test.tsx#L83-L126)（断言种子渲染、详情补全、片源播放、片库搜索、最近打开重进，且 `drivemby_get_item` 调用次数为 0）。
- **备注**：附带发现 1 项低优先级非阻塞 UX 微瑕（`RexScriptMediaDetail` 未渲染顶部返回按钮，详见 §6 `P3-9`）。

---

## 4. High (P1) 逐项复核清单（8 / 8 Verified）

### [P1-1] `DrivembyRegistry` 按绑定目录接入反向代理与会话缓存失效 — **`Verified`**
- **核查依据**：
  - [drivemby/mod.rs:131-167](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/mod.rs#L131-L167)：`api_client_for` 读取 `proxy.enabled` 与 `reverse_proxy` 配置，仅对 `config.enabled == Some(true)` 且 `boundCatalogIds` 包含目标 `catalog_id` 的目录构建独立代理客户端；调用 `reqwest::Proxy::all(url)?.no_proxy(NoProxy::from_string("localhost,127.0.0.0/8,::1"))` 并在有凭据时按需从 `SecretStore` 读取密码设置 `basic_auth`，最终经 `build_api_client(Some(proxy))`（[media_client.rs:216-218](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L216-L218) `.no_proxy().proxy(proxy)`）隔离创建。
  - **代际防并发脏缓存与精确失效**：`SessionCache` 引入 `generation: u64`（[drivemby/mod.rs:45-105, 122-129](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/mod.rs#L45-L105)），在途构建遇到失效会自动重试；`proxy.enabled` 变更在 [storage/mod.rs:1205-1209](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/mod.rs#L1205-L1209) 全量失效缓存（同时覆盖手动设置、分组重置与备份导入）；`reverse_proxy` 增改删在 [service_config.rs:647-653, 947-949, 964-966](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L647-L653) 计算新旧 `boundCatalogIds` 并集精确失效受影响目录会话。
  - **隔离验证**：`RexNetService` 仍保持 `.no_proxy()` 无代理注入，`127.0.0.1` 回环代理亦受 `NoProxy` 豁免。
- **回归测试**：Rust `bound_proxy_is_used_only_for_its_catalog_and_binding_changes_evict_sessions`（真实本地 HTTP 代理监听验证 `Proxy-Authorization`、未绑定目录 `Arc::ptr_eq` 不受影响、变更后精准驱逐）。

### [P1-2] 桌面端 `SearchFilterBar` 与 `<Select>` 层级遮挡及点击即关闭修复 — **`Verified`**
- **核查依据**：
  - [Select.tsx:299](file:///C:/Users/zewen/repos/rex-windows/src/components/ui/Select.tsx#L299)：Portal 下拉列表层级已提升至 `z-[90]`（高于 `SearchFilterBar` 的 `z-[75]` 及 `Dialog` 的 `z-50`）。
  - [SearchFilterBar.tsx:178](file:///C:/Users/zewen/repos/rex-windows/src/components/search/SearchFilterBar.tsx#L178)：捕获阶段 `mousedown` 处理器已添加 `if (target?.closest?.('[role="listbox"]')) return;`，点击下拉选项不再提前触发 `onCancelDraft` 与卸载浮层。
- **回归测试**：Vitest [search.test.tsx:137-149](file:///C:/Users/zewen/repos/rex-windows/src/test/search.test.tsx#L137-L149)（真实打开桌面筛选浮层、展开 `<Select>`、断言 `z-[90]`、点击选项并 Apply）。

### [P1-3] `service_config_test("self_hosted_sub")` `.no_proxy()` + Basic/Bearer + `X-OTP-Code` — **`Verified`**
- **核查依据**：
  - [service_config.rs:981-1022, 1037, 1085-1113](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L981-L1022)：使用 `.no_proxy()` 与 `redirect::Policy::none()` 构建客户端；`otp_code` 以 `Zeroizing::new` 包装并在 `require_otp == Some(true)` 时校验非空；按 `SubscriptionAuth::Password` 走 `basic_auth(username, Some(secret))`、按 `SubscriptionAuth::Token` 走 `bearer_auth(secret)`；非空 OTP 以 `set_sensitive(true)` 请求头 `X-OTP-Code` 发送。
- **回归测试**：Rust `subscription_test_sends_basic_or_bearer_auth_and_optional_otp`（本地 TCP 服务端精确断言 `Authorization: Basic ...` / `Bearer ...` 与 `X-OTP-Code` 头以及空 OTP 触发 `service.otpRequired`）。

### [P1-4] 自定义环境头像解码、分辨率/内存上限、等比缩放 `≤512px` 与干净 PNG 重编码 — **`Verified`**
- **核查依据**：
  - [Cargo.toml:48](file:///C:/Users/zewen/repos/rex-windows/src-tauri/Cargo.toml#L48)：引入最小特性集 `image = { version = "0.25", default-features = false, features = ["png", "jpeg", "webp"] }`。
  - [environments.rs:562-694](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/environments.rs#L562-L694)：`reencode_avatar` 先验魔数与 2 MiB 上限，设置 `Limits { max_image_width: Some(8192), max_image_height: Some(8192), max_alloc: Some(256 MiB) }` 并校验像素总量 `≤ 33_000_000`，完整解码后对 `width > 512 || height > 512` 等比缩放（`FilterType::Triangle`），转 `ImageRgba8` 重编码为干净 PNG（彻底剥离 EXIF 与尾部多态数据），经 `.tmp` 原子重命名为唯一 `{envId}-{uuid}.png` 写盘，数据库失败自动清理新文件、提交成功后删除旧文件。
- **回归测试**：Rust `avatar_reencodes_large_jpeg_as_png_without_exif_or_trailer`（实测 1024×256 含 APP1 EXIF 与尾部垃圾字节的 JPEG → 重编码为 512×128 PNG 且无 EXIF/尾部字节，拒绝坏头与 `8193×1` 超限图）。

### [P1-5] 本地配置备份导出/导入 4 项闭环缺陷修复 — **`Verified`**
- **核查依据**：
  - **自导出可重导**：[watch.rs:1415-1416, 1483, 1579](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/watch.rs#L1415-L1416) 导出时用 `redact_board_section_parameters(..., false)` + `strip_install_ids` 并立即经 `parse_backup(&raw_json)?` 自检，与导入的 `validate_board_sections(..., false)` 严格对称（保留合法 HTTPS 参数、剥离凭据/签名/危险 Scheme）。
  - **遵守三项范围开关**：[watch.rs:1344-1463](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/watch.rs#L1344-L1463) 严格读取 `sync.includeBoards`、`sync.includeSettings`、`sync.includeWatchState`（且完整实现 `user_media_state` 导出与带 `dirty_mask = 0` / 时间戳保护的恢复）。
  - **消除假冲突**：[watch.rs:1484-1486, 1806-1808](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/watch.rs#L1484-L1486) 导出更新 `sync.lastBackupAt` 后由 Rust 直接广播 `settings://changed`；[ICloudPane.tsx:53-76](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/ICloudPane.tsx#L53-L76) 移除重复 `updateSetting` 写入，不再触发 `storage.conflict`。
  - **导入广播与精确校验/计数**：[watch.rs:1555-1598](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/watch.rs#L1555-L1598) 校验全部环境/画板/观影状态/设置字段与 `sidebar_config`（对象且 `≤64 KiB`）；仅对实际变更提交的记录递增 `restored_boards` / `environments_restored` / `settings_restored`（跳过无效 `environment_id` 画板并写入 `warnings`）；[L1820-L1828](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/watch.rs#L1820-L1828) 广播 `settings://changed`、`environment://changed`、`board://changed`。
- **回归测试**：Rust `backup_roundtrip_keeps_safe_https_and_reports_only_committed_changes`；Vitest [settings.test.tsx:137-158](file:///C:/Users/zewen/repos/rex-windows/src/test/settings.test.tsx#L137-L158)。

### [P1-6] `SettingsWindow` 全环境水合 `boardList` 与模块引用计数/卸载确认 — **`Verified`**
- **核查依据**：
  - [SettingsWindow.tsx:278-301](file:///C:/Users/zewen/repos/rex-windows/src/pages/SettingsWindow.tsx#L278-L301)：拉取 `environmentList()` 后并行调用所有环境的 `boardList(env.id)` 水合至 `useEnvironmentStore`，并监听 `board://changed` 与 `environment://changed` 实时刷新（附单调请求号防异步乱序覆盖）。
  - [ModulesSettingsPane.tsx:138-162, 403-405, 1283-1334](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/ModulesSettingsPane.tsx#L138-L162)：跨全部环境聚合统计同时兼容 `"rexscript"` 与 `"rexscript_module"` 两种数据源，按 `installId` 与 `widgetId` 去重计数；所有模块点击卸载均弹出二次确认框并列出全部受影响画板。
- **回归测试**：Vitest [settings.test.tsx:160-202](file:///C:/Users/zewen/repos/rex-windows/src/test/settings.test.tsx#L160-L202)。

### [P1-7] 本地目录浏览与播放前二次 Reparse Point 与禁区复核 — **`Verified`**
- **核查依据**：
  - [raw_files.rs:499-560](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/sources/raw_files.rs#L499-L560)：新增 `revalidate_local_folder_root`，在 `fs::canonicalize` **之前**调用 `is_reparse_point_path(root)` 并经 `validate_local_folder_candidate` 逐段检查全部祖先 Reparse Point；在 `fs::canonicalize` **之后**复核盘符根、系统目录与 `app_data_dir` 禁区，并双向断言 `path_within_root_ci` 确认根目录规范身份未发生漂移。`resolve_local_folder_target` 在浏览与播放解析入口首步即调用该函数。
  - [player/actor.rs:688-698](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs#L688-L698)：`MediaOrigin::LocalFolder` 携带 `app_data_dir`，从 `canonical_root` 剥离相对段后直接复用 `resolve_local_folder_target(canonical_root, app_data_dir, &segments, false)`，与浏览路径共享同一强安全边界。
- **回归测试**：Rust Windows 实测 `replaced_local_root_junction_is_rejected_by_browse_and_player`（创建真实 NTFS `/J` 联接点替换已注册根目录，验证浏览返回 `rawFiles.reparsePointRejected` 且播放器拒绝加载）。

### [P1-8] `board_subscribe_url`、`board_sync_subscribed` 与 `/ext` 3xx 重定向全程强制 HTTPS — **`Verified`**
- **核查依据**：
  - [rexscript/net.rs:154-168, 1085-1137](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/rexscript/net.rs#L154-L168)：`fetch_controlled_bytes` 与 `validate_plugin_redirect` 增加 `require_https: bool` 参数，每一跳重定向均调用 `validate_egress_url(joined.as_str(), require_https)?`，不再受 `has_credentials` 条件豁免。
  - [boards.rs:1142-1151](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/boards.rs#L1142-L1151)（`fetch_remote_board_export`，由 `subscribe_board_url_core` 与 `sync_subscribed_board_core` 共用）与 [drivemby/media_client.rs:2451-2460](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L2451-L2460)（`get_or_fetch_external`）均显式传入 `require_https = true`。
- **回归测试**：Rust `secure_download_rejects_anonymous_downgrade_after_https_redirect`（验证匿名请求在第二跳 `https → http` 时即被阻断为 `rexscript.http.blockedTarget`）。

---

## 5. Medium (P2) 与 Low (P3) 逐项复核清单

### Medium (P2) — 11 / 11 Verified

| 编号 | 复核判定 | 核查位置与实证摘要 |
|---|---|---|
| **P2-1** 画板导入全字段校验与剥离 `installId` | **`Verified`** | [boards.rs:400-697](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/boards.rs#L400-L697)：对 `SavedFilterSnapshot` 全部 10 个字符串/数组字段、`Drivemby.{genres, sort_by, sort_order}` 及 `LocalSubscriptions.{status, params}` 均实施长度/控制符/危险 Scheme 校验；`parse_and_validate_board_export` 强制调用 `strip_install_ids` 清空外部 `installId`。单测 `board_string_validation_and_external_install_id_stripping` 通过。 |
| **P2-2** 全局 `lockHomeBoard` 前后端全入口拦截 | **`Verified`** | Rust [boards.rs:974-984](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/boards.rs#L974-L984) 在 `update_board_core` 内读取 `interface.lockHomeBoard` 拒绝 `name`/`sections` 修改（返回 `board.locked`）；前端统一通过 [homeBoardLock.ts](file:///C:/Users/zewen/repos/rex-windows/src/components/board/homeBoardLock.ts) 拦截 `HomePage`、`Sidebar`、`CommandPalette`、`HomeConfigDialogs`（12 处入口）、`DiscoverPage`、`ModuleDetailPage`、`SearchFilterBar` 并弹提示引导至界面设置解锁。Rust + Vitest 双测覆盖。 |
| **P2-3** 递归禁密键与切换密码清旧掩码 | **`Verified`** | [service_config.rs:341-382](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L341-L382) 递归扫描嵌套 Object/Array 拦截规范化违禁密钥字段名；[L75, L767](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L767) 在读写双端清除密码模式旧 `masked_hint`。Rust 双单测通过。 |
| **P2-4** 5 处 `DragHandle` 鼠标拖拽补齐 | **`Verified`** | [DragHandle.tsx:169-232](file:///C:/Users/zewen/repos/rex-windows/src/components/ui/DragHandle.tsx#L169-L232) 实现通用 `useListDrag`（HTML5 拖拽 + `<DropIndicator />`），全部接入 [InterfacePane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/InterfacePane.tsx#L136-L146)、[PlaybackPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/PlaybackPane.tsx#L372-L384)、[AggregatedDataPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/AggregatedDataPane.tsx#L78)、[ModulesSettingsPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/ModulesSettingsPane.tsx#L804-L813) 及 [LibrariesPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/LibrariesPage.tsx#L732-L740) 全部 5 处列表/卡片。Vitest 覆盖拖拽持久化断言。 |
| **P2-5** 主窗 4 步欢迎引导弹窗 | **`Verified`** | [MainWindow.tsx:51, 432](file:///C:/Users/zewen/repos/rex-windows/src/pages/MainWindow.tsx#L51) 监听 `settingsMap["onboarding.completed"]?.value === false` 挂载 [OnboardingDialog.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/layout/OnboardingDialog.tsx)（4 步进度、上/下一步、跳过/完成写回 `onboarding.completed = true` 且不清空用户数据）。Vitest 覆盖全流程及重进跳过。 |
| **P2-6** 跨窗事件广播与冷启动状态同步 | **`Verified`** | ① [eventBridge.ts:206-213, 355-362](file:///C:/Users/zewen/repos/rex-windows/src/data/eventBridge.ts#L206-L213) 冷启动拉取 `appGetAboutInfo().selfHostedSubActive`，实时事件携带 `active = enabled && hasSecret`；② [drivemby/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/mod.rs#L315) 与 [sources/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/sources/mod.rs#L244-L266) 全部增改删均补发 `library://sources-changed`（双窗监听）；③ [boards.rs:1441-1449](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/boards.rs#L1441-L1449) 删除当前激活画板时同步广播 `environment://changed`。 |
| **P2-7** `danmu.*` 分组重置与侧栏重置联动 | **`Verified`** | [storage/mod.rs:1052-1061](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/mod.rs#L1052-L1061) 将 `danmu.*` 纳入 `"picture-sound"` 分组；[InterfacePane.tsx:414-417](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/InterfacePane.tsx#L414-L417) 在 `"interface"` 重置成功后同步复位当前环境 `sidebarConfig` 至默认状态。Rust + Vitest 双测通过。 |
| **P2-8** Drivemby 5 端点 HTTP 5xx 回退 7 天缓存 | **`Verified`** | [drivemby/media_client.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L1459-L1809) 5 个方法（`get_similar`、`get_person_detail`、`get_person_items`、`get_upcoming`、`get_genres`）在 `status.is_server_error()` 时均先读取 `STALE_GRACE_MS`（7 天）缓存回退。Rust 503 单测覆盖全部 5 个端点。 |
| **P2-9** 消除原生 `<select>` 与 Phase 4 字号收敛 | **`Verified`** | [DrivembyConnectDialog.tsx:435](file:///C:/Users/zewen/repos/rex-windows/src/components/library/DrivembyConnectDialog.tsx#L435) 已替换为 `<Select>`，全仓原生 `<select>` 为 **0**；全部 Phase 4 新增/修改文件中 `text-[13px]` / `text-[11px]` 为 **0**（仅既有 Phase 1–3 组件未改动，符合范围约定）。 |
| **P2-10** `Dialog` vs `Select` `Escape` 优先级 | **`Verified`** | [Dialog.tsx:35](file:///C:/Users/zewen/repos/rex-windows/src/components/ui/Dialog.tsx#L35) 检测到 `[role="listbox"]` 时放行 `Escape`，[Select.tsx:163-170](file:///C:/Users/zewen/repos/rex-windows/src/components/ui/Select.tsx#L163-L170) 在捕获阶段优先关闭下拉并 `stopImmediatePropagation()` 恢复触发器焦点。Vitest 双击 `Escape` 顺序验证通过。 |
| **P2-11** 4 类自动化测试盲区补齐 | **`Verified`** | ① `tauriMock.ts` 接入 4 份真实 `capabilities/*.json`；② Rust/Vitest 共享 [phase4-ipc.json](file:///C:/Users/zewen/repos/rex-windows/src/test/phase4-ipc.json) 契约 fixture（`phase4_ipc_dtos_match_shared_frontend_wire_fixtures` + `phase4-ipc.test.ts`）；③ `settings.test.tsx` 实测 4 个敏感/备份面板提交载荷与模块卸载引用确认；④ `search.test.tsx` 实测桌面筛选浮层 `<Select>` 交互。测试总数增长至 Rust 110 + Vitest 88。 |

### Low (P3) — 7 Verified / 1 Deferred (`Residual`)

| 编号 | 复核判定 | 核查位置与实证摘要 |
|---|---|---|
| **P3-1** `freeDiskBytes` / `deviceId` / `webview2Version` 实值化 | **`Verified`** | [cache.rs:155-167](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/cache.rs#L155-L167) 通过 Win32 `GetDiskFreeSpaceExW` 返回真实可用磁盘空间并在 [CachePane.tsx:172-176](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/CachePane.tsx#L172-L176) 展示（`DownloadPage` 合理保持不跨窗调 `cache_get_stats`）；[workspace/mod.rs:66-91, 123, 128](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/mod.rs#L66-L91) 持久化非 PII 随机 UUIDv4 `deviceId` 并读取 `tauri::webview_version()`（且 `installation.deviceId` 未加入 `ALLOWED_SETTING_KEYS`，不向 `player` 或备份泄漏）。 |
| **P3-2** 原始文件播放自动加载同目录外挂字幕 | **`Residual`** *(低优延后)* | [player/coordinator.rs:582, 701](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator.rs#L582) 仍传空 `sub_files`，不影响播放主流程，按计划纳入 Phase 5 体验增强。 |
| **P3-3** 外链图片缓存落盘前 `image/*` 魔数白名单 | **`Verified`** | [drivemby/media_client.rs:2201-2223, 2431, 2476](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L2201-L2223) `validate_external_image` 在落盘前与命中缓存读取时均强制校验 `sanitize_image_content_type` 白名单 + 声明类型一致 + 无控制符 + 精确光栅魔数。单测 `external_image_cache_rejects_nonraster_or_mismatched_responses_before_writing` 通过。 |
| **P3-4** `ScriptSharedCache` 清理统一经由 `ScriptEngineHub` | **`Verified`** | [workspace/cache.rs:349](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/cache.rs#L349) 改为调用 `hub.clear_shared_cache_only().await?`（[rexscript/manager.rs:2229](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/rexscript/manager.rs#L2229)），单测 `clearing_shared_cache_keeps_script_results_and_epoch` 验证不影响 `script_results` 与 `epoch`。 |
| **P3-5** `resolveRexImageUrl` 统一收敛外链纵深防御 | **`Verified`** | [rexImg.ts:22-24](file:///C:/Users/zewen/repos/rex-windows/src/lib/rexImg.ts#L22-L24) 自动将 `https://` 包装为 `rex-img://localhost/ext?url=...` 并拒绝 `http://`（除 `http://rex-img.localhost/`）与协议相对 `//`。Vitest [adapters.test.ts:10-21](file:///C:/Users/zewen/repos/rex-windows/src/test/adapters.test.ts#L10-L21) 验证通过。 |
| **P3-6** `SettingsWindow` 栈裁剪/卸载清理 & 弹幕滑块防抖 | **`Verified`** | [SettingsWindow.tsx:182-186](file:///C:/Users/zewen/repos/rex-windows/src/pages/SettingsWindow.tsx#L182-L186) 裁剪 40 条历史时同步校正 `index - start`；[L265-L326](file:///C:/Users/zewen/repos/rex-windows/src/pages/SettingsWindow.tsx#L265-L326) 以 `cancelled` 保护全部异步事件监听卸载；[PictureSoundPane.tsx:83-96](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/PictureSoundPane.tsx#L83-L96) 对 `danmu.opacity` 滑块增加 300ms 防抖。 |
| **P3-7** 重复 Toast / 禁用模块编辑回退 / 裸 `BigInt()` | **`Verified`** | [ModuleDetailPage.tsx:467-481](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/ModuleDetailPage.tsx#L467-L481) 消除重复 Toast；[AddSectionDialog.tsx:99, 130-143, 225-229](file:///C:/Users/zewen/repos/rex-windows/src/components/board/AddSectionDialog.tsx#L99) 保留被禁用/缺失模块的原始源配置（Vitest 覆盖）；[RawFilesPage.tsx:141-142](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/RawFilesPage.tsx#L141-L142) 改用 `parseBigIntSafe`。 |
| **P3-8** 按窗口 `React.lazy` 懒加载拆包 | **`Verified`** | [App.tsx:8-10, 104-106](file:///C:/Users/zewen/repos/rex-windows/src/app/App.tsx#L8-L10) 将 `MainWindow`、`SettingsWindow`、`PlayerWindow` 拆分为独立 chunk，`pnpm build` 零超限告警。 |

---

## 6. 本轮复核新发现的非阻塞观察（Non-Blocking Low / Phase 5 Follow-up）

未发现任何新的 P0/P1/P2 问题，仅记录 1 项低优先级 UI 交互微瑕供 Phase 5 顺手打磨：

- **[P3-9 / Residual] `RexScriptMediaDetail` 缺少顶部可见「返回」按钮**
  - **位置**：[MainWindow.tsx:164, 346](file:///C:/Users/zewen/repos/rex-windows/src/pages/MainWindow.tsx#L164)、[MediaDetailPage.tsx:128-142](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/MediaDetailPage.tsx#L128-L142)、[RexScriptMediaDetail.tsx:15-137](file:///C:/Users/zewen/repos/rex-windows/src/components/detail/RexScriptMediaDetail.tsx#L15-L137)
  - **现象**：`MainWindow` 对所有 `route.name === "detail"` 隐藏常规 52px 顶栏（假设详情页自行渲染透明 Hero 返回按钮）；`DrivembyMediaDetail` 消费 `onBack` 渲染了返回按钮（[MediaDetailPage.tsx:970-977](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/MediaDetailPage.tsx#L970-L977)），但 `MediaDetailPage` 未将 `onBack` 透传给 `RexScriptMediaDetail`，后者界面无返回按钮（用户仍可通过侧边栏、`Alt+Left`、`Backspace` 或鼠标侧键返回，不阻塞核心功能）。
  - **建议**：在 Phase 5 迭代中向 `RexScriptMediaDetail` 透传 `onBack` 并在左上角渲染统一的 `<IconButton>` 返回按钮（或仅对 Drivemby 详情隐藏常规顶栏）。

---

## 7. 最终放行决定

- **Verdict**：**`Approve`**
- **放行理由**：初审全部 3 项 P0、8 项 P1、11 项 P2 缺陷以及 7 项 P3 优化均经源码逐条核验闭合；§0 `P4-B1`–`P4-B10` 与 §5 Release Gates 100% 达标；4 项工程门禁（`cargo clippy --all-targets -- -D warnings`、`cargo test` 110/110、`pnpm test` 88/88、`pnpm build` 独立窗口分块）全部零错误零告警通过。Phase 4 满足合并与验收标准。
