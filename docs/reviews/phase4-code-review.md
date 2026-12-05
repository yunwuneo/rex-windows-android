# Rex for Windows — Phase 4 终审代码审查报告

- **审查结论（Verdict）**：**`Request Changes`**
- **审查日期**：2026-12-05
- **审查范围**：当前工作区全部 Phase 4 变更（Rust 后端 `src-tauri/`、React 前端 `src/`、能力清单 `src-tauri/capabilities/`、Vitest 与 Rust 测试套件）
- **审查基线（SSOT）**：
  1. [phase4-arch-review.md](file:///C:/Users/zewen/repos/rex-windows/docs/reviews/phase4-arch-review.md)（重点核查 §0 `P4-B1`–`P4-B10` 与 §5 全部 Release Gates）
  2. [phase4-ui-ux-design-spec.md](file:///C:/Users/zewen/repos/rex-windows/docs/design/phase4-ui-ux-design-spec.md)（§0–§10）
  3. [03-ui-ux-and-player.md](file:///C:/Users/zewen/repos/rex-windows/docs/specs/03-ui-ux-and-player.md)
- **只读验证实测结果**：
  - `cargo test --manifest-path src-tauri/Cargo.toml`：**96 passed / 0 failed**（21.67s）
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`：**0 warnings / exit 0**
  - `pnpm test`（Vitest）：**8 files / 67 passed**（7.54s）
  - `pnpm build`（`tsc --noEmit && vite build`）：**exit 0**（3.60s，主包 `819.49 kB` 提示）

---

## 1. 评审总览与缺陷统计

Phase 4 在核心基础设施层完成了大量扎实且高质量的工作：数据库 `rex.db` v3→v4 与 `cache.db` v2→v3 增量迁移严格保持历史迁移不可变；132 个 Tauri 命令在 `build.rs`、`lib.rs`、`capabilities/*.json` 与 `require_window_label` 四处实现 100% 同步且 `player.json` 零扩权；59 个新增前端 `invoke(...)` 封装与 Rust 命令参数名零错配；13 种 `BoardWidgetStyle`、24 枚原生 SVG 头像、零 `lucide-react` 图标体系、`reduced-motion` / `reduced-transparency` 双链均已完整落地。

但经对抗式端到端走查，发现 **3 项阻塞级（P0）** 与 **8 项高危级（P1）** 缺陷，涉及**运行时跨窗口 ACL 崩溃、`service_configs` 前后端契约断裂与密码掩码泄露（违反 `P4-B2`）、RexScript 详情页点击全链路 404、反向代理未接入、桌面端搜索筛选器下拉完全不可用、自定义头像未做 `≤512×512` 重编码（违反 `P4-B5`）、备份导入导出自闭环失效**等问题。在修复全部 P0 与 P1 缺陷并补齐针对性回归测试前，**不建议合并发布**。

| 严重级别 | 数量 | 核心问题摘要 |
|---|---|---|
| **Blocking (P0)** | **3** | `main` 窗口直调 7 个 `settings`-only 命令运行时必被拒；3 个服务设置面板与 Rust `service_config.rs` 键名错配导致校验必败/密码掩码违规/校验绕过；点击 RexScript 卡片直调 Drivemby 详情接口 404 |
| **High (P1)** | **8** | 反代未接入 `DrivembyRegistry`；桌面端 `SearchFilterBar` 下拉菜单被遮挡且点击即关闭；`self_hosted_sub` 联调丢弃 OTP/忽略密码认证/缺 `.no_proxy()`；头像未解码缩放 `≤512×512`；本地备份 4 项闭环缺陷；`SettingsWindow` 漏加载画板导致卸载无确认；本地目录浏览/播放前缺二次 Reparse Point 复核；HTTPS→HTTP 重定向降级 |
| **Medium (P2)** | **11** | 画板导入校验缺口与 `installId` 透传；全局首页锁多入口可绕过；`service_configs` 浅层密钥检测与切换残留掩码；5 处 `DragHandle` 无鼠标拖拽；重新进入引导无效果；跨窗口同步事件与冷启动状态缺口；`picture-sound` 漏重置 `danmu.*`；Drivemby 5xx 不回退缓存；字号越界（13px/11px）与残留原生 `<select>`；`Dialog` `Escape` 劫持嵌套 `Select`；测试盲区 |
| **Low (P3)** | **8** | 磁盘余量/`deviceId`/`webview2Version` 占位 `None`；SMB 原始文件播放未附外挂字幕；外链图片缓存未用 `image/*` 白名单；`ScriptSharedCache` 清理未走 Hub；`resolveRexImageUrl` 直通外链；`SettingsWindow` 栈裁剪/监听取消与弹幕滑块防抖；重复 Toast/禁用模块编辑回退；主包分块优化 |

---

## 2. §0 硬红线（`P4-B1`–`P4-B10`）与 §5 Release Gates 核查矩阵

| 检查项 | 判定 | 实证说明 |
|---|---|---|
| **P4-B1** 历史迁移不可变 & v3→v4 == v0→v4 & `collect_referenced_secret_refs` | **PASS** | `db.rs` 未改动 v1–v3；存在 `rex.db.bak-v3` 备份与 `cache.db` v2→v3 迁移；`ensure_bootstrap_defaults` 幂等；`collect_referenced_secret_refs` 已涵盖 `service_configs.secret_ref` 与 `secondary_secret_ref`（Rust 单测验证通过）。 |
| **P4-B2** `service_configs` 零明文、先写凭据后 CAS、失败回滚、密码 `maskedHint=null` | **FAIL** | 后端核心 CAS/回滚/零明文存储设计正确，但：① `SelfHostedSubPane` 传 `authMode` 而非 `authType`，导致密码模式仍生成非空 `maskedHint` 违规泄露（P0-2）；② `validate_service_config` 明文键检查仅限顶层（P2-3）；③ 切换 `token→password` 且 `keep` 时未清除旧 `masked_hint`（P2-3）。 |
| **P4-B3** `player.json` 零扩权 & 四文件权限 100% 一致 & 窗口隔离 | **FAIL** | Rust/能力清单四处 132 个命令 100% 对齐且 `player.json` 零新增；但前端 `main` 窗口代码（`ModuleDetailPage`/`BoardSection`/`DiscoverPage`）直接调用了 7 个 `settings` 独占命令，运行时必被 ACL 拦截（P0-1）。 |
| **P4-B4** 本地目录受控选择 & 原始文件防穿越/防 Reparse Point/防播放列表/不泄露本机绝对路径 | **PARTIAL** | Win32 `IFileOpenDialog`、盘符根/系统目录/UNC 拦截、视频后缀白名单、`ReferencePolicy::BlockAll`、`RawFilesListResponse` 不泄露本机绝对路径均已实现；但浏览与播放前未对已注册 `canonical_root` 再次检测 Reparse Point（P1-7）。 |
| **P4-B5** `rex-img://localhost/avatar/` & `/ext` 禁 SVG、限体积、SSRF 守卫 & 头像 `≤512×512` 重编码 | **FAIL** | 路由禁 SVG、`nosniff`、2MiB/16MiB 限制、DNS-pinned SSRF 守卫已实现；但 ① 自定义头像保存未解码与缩放至 `≤512×512`（P1-4）；② `/ext` 重定向允许 HTTPS→HTTP 降级（P1-8）；③ `get_or_fetch_external` 缓存落盘前未用 `image/*` 白名单（P3-3）。 |
| **P4-B6** 13 种画板样式、编辑态草稿隔离/撤销重做/取消零写库、区块级错误边界 | **PASS** | 13 种样式几何与响应式降级、草稿隔离、Undo/Redo、取消无写库、`BoardSectionErrorBoundary` 均到位；次要问题为点击 RexScript 卡片进详情失败（P0-3）与全局锁可从侧边栏/命令面板绕过（P2-2）。 |
| **P4-B7** 画板导入/订阅尺寸深度/原型污染/HTTPS 限制/参数脱敏 | **PARTIAL** | 512 KiB 限制、深度 16、原型污染键拦截、导出敏感参数脱敏已实现；但 ① `board_subscribe_url` 重定向允许 HTTPS→HTTP 降级（P1-8）；② `SavedFilterSnapshot` 与 `Drivemby` 数组字段缺校验且未剥离 `installId`（P2-1）。 |
| **P4-B8** 缓存清理守住永久禁区 & 递增 `script_cache_epochs` & 关闭窗口/退出前刷盘 | **PASS** | `allSafe` 保留 `script_storage`、`imported-scripts/`、`avatars/`、`downloads/`，调用 `hub.clear_caches(false)` 递增 epoch；窗口几何跳过最小化 `-32000` 并于关闭及 `shutdown_and_exit`（`db.close()` 之前）刷盘。 |
| **P4-B9** Drivemby 5 端点 404/501 降级 & 人物详情无能力提示 & 7 天缓存 | **PARTIAL** | 404/501 优雅降级、50 项上限、`PersonDetailPage` 退化搜索快捷入口已实现；但 HTTP 5xx 响应未回退 7 天 `api_response_cache` 缓存（P2-8）。 |
| **P4-B10** 视觉设计铁律（零 `lucide-react`、零占位框、零原生 `<select>`、双链降动效/降透明、6 级字号） | **PARTIAL** | 零 `lucide-react`、零硬编码红绿蓝、零占位框、`.rex-glass` 克制使用（未用于侧边栏或列表卡片）、双链降动效/降透明均达标；但 `DrivembyConnectDialog` 仍残留 1 处原生 `<select>` 且 Phase 4 多处存在 `13px`/`11px` 越界字号（P2-9）。 |
| **§5 Release Gate — 反向代理隔离与生效** | **FAIL** | 反代未污染 `RexNetService` 与回环代理，但也完全未接入 `DrivembyRegistry`（P1-1）。 |
| **§5 Release Gate — 构建与自动化测试** | **PASS（覆盖有盲区）** | Rust 96/96、Clippy 0 warnings、Vitest 67/67、Vite Build 全绿；但测试未覆盖窗口 ACL、跨端配置键契约及桌面筛选下拉交互（P2-11）。 |

---

## 3. 详细审查发现（按严重度分级）

### Blocking (P0)

#### [P0-1] `main` 窗口直接调用 7 个 `settings` 独占 Tauri 命令，导致运行时 ACL 拒绝与核心功能失效
- **位置**：
  - [ModuleDetailPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/ModuleDetailPage.tsx#L204)（`rexscriptGetModuleParams`）、[L266](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/ModuleDetailPage.tsx#L266)（`rexscriptSetModuleEnabled`）、[L281](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/ModuleDetailPage.tsx#L281)（`rexscriptUpdateModule`）、[L297](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/ModuleDetailPage.tsx#L297)（`rexscriptRollbackModule`）、[L313](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/ModuleDetailPage.tsx#L313)（`rexscriptUninstallModule`）、[L356](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/ModuleDetailPage.tsx#L356)（`rexscriptSetModuleParams`）
  - [BoardSection.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/board/BoardSection.tsx#L31) / [L162](file:///C:/Users/zewen/repos/rex-windows/src/components/board/BoardSection.tsx#L162)（`rexscriptSetModuleEnabled`）
  - [DiscoverPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/DiscoverPage.tsx#L27) / [L140](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/DiscoverPage.tsx#L140)（`useRexScriptTmdbConfig(true)` → `rexscript_get_tmdb_config`）
  - 对照权限边界：[settings.json](file:///C:/Users/zewen/repos/rex-windows/src-tauri/capabilities/settings.json)、[main.json](file:///C:/Users/zewen/repos/rex-windows/src-tauri/capabilities/main.json)、[rexscript/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/rexscript/mod.rs)
- **复现与影响**：
  上述 7 个命令在 Tauri `capabilities/settings.json` 与 Rust `require_window_label(&window, &["settings"], ...)` 中均被严格限定仅允许 `settings` 窗口调用。在真实 Tauri 运行时中：
  1. 在主窗口打开 `ModuleDetailPage` 时，全局参数加载静默失败；用户点击**启停开关、保存全局参数、检查更新、回滚、卸载**全部触发 Tauri ACL 拒绝或 `auth.forbiddenWindow` 报错；
  2. 首页遇到已停用模块占位卡时，点击「一键启用」必败；
  3. 打开 `DiscoverPage` 时 `rexscript_get_tmdb_config` 必败，`tmdbConfig` 恒为 `undefined`，未配置 TMDB Key 引导横幅永远不会显示。
- **修复建议**：
  严格保持 `P4-B3` 的窗口最小权限隔离原则（**禁止**把安装/卸载/敏感参数读写/TMDB 配置写接口开放给 `main` 窗口）：
  1. `ModuleDetailPage` 中的参数配置、更新、回滚、卸载按钮统一改为调用 `openSettingsWindow("modules")` 引导至受信任的 `settings` 窗口操作（可附加 `installId` 聚焦提示），详情页本身保持只读元数据展示 + 入口数据预览 + 添加到首页；
  2. `BoardSection` 已停用占位卡的「一键启用」改为跳转 `openSettingsWindow("modules")`（或仅经架构评审后再确认是否单独开放无凭据的启停开关，切勿开放参数/更新/卸载/TMDB 凭据接口）；
  3. 为 `DiscoverPage` 新增只读无敏感信息的布尔状态字段（例如在 `app_get_about_info` 或 `rexscript_list_modules` / 专用公开状态命令中返回 `tmdbKeyConfigured: bool`），供 `main` 窗口判断是否展示 TMDB 配置引导横幅。

---

#### [P0-2] `SelfHostedSubPane`、`AiSubtitlesPane`、`ReverseProxyPane` 与 Rust `service_config.rs` 字段名全面错配（自托管测试必败、密码掩码违规泄露、URL 校验绕过）
- **位置**：
  - [SelfHostedSubPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/SelfHostedSubPane.tsx#L61-L85) vs [service_config.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L352-L375)、[L509-L512](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L509-L512)、[L914-L925](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L914-L925)
  - [AiSubtitlesPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/AiSubtitlesPane.tsx#L101-L125) vs [service_config.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L331-L351)
  - [ReverseProxyPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/ReverseProxyPane.tsx#L84-L99)、[L153-L185](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/ReverseProxyPane.tsx#L153-L185) vs [service_config.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L316-L329)
- **复现与影响**：
  前后端 `service_configs.config_json` 键名存在 4 处系统性错配：
  1. **`self_hosted_sub`**：前端写入 `endpointUrl` 与 `authMode`，而 Rust 校验与测试读取的是 `serverUrl` 与 `authType`。直接后果：
     - 保存表单时 `validate_service_config` 找不到 `serverUrl`，**完全绕过** HTTP(S) 与禁内嵌凭据校验；
     - 点击「验证连接」（`service_config_test("self_hosted_sub")`）**100% 失败**，返回 `service.invalidConfig: "serverUrl is required"`；
     - 用户选择「密码认证」时，后端因读取 `authType` 得到 `"token"` 默认值，**违规生成并返回了密码的 `maskedHint`**，直接突破 `P4-B2` 红线（密码的 `maskedHint` 必须恒为 `null`）。
  2. **`ai_subtitles`**：前端写入 `endpointUrl`，而 Rust 校验的是 `baseUrl`，导致非法协议或含 `user:pass@` 的 URL 完整绕过校验落库。
  3. **`reverse_proxy`**：前端读写 `catalogIds`，而 Rust 校验的是 `boundCatalogIds`，绕过数量/类型校验且与后端设计契约脱节。
- **修复建议**：
  在 `service_config.rs` 中为 5 种 `serviceKind` 定义强类型结构体（启用 `#[serde(rename_all = "camelCase", deny_unknown_fields)]`），并在 `src/types/phase4.ts` 与对应 3 个设置面板中统一键名（`serverUrl` + `authType`、`baseUrl`、`boundCatalogIds`），补充共享 JSON 契约单测防止漂移。

---

#### [P0-3] 点击任意 RexScript 媒体卡片均以无效参数进入 Drivemby 详情页，导致全链路 404/报错
- **位置**：
  - [boardActions.ts](file:///C:/Users/zewen/repos/rex-windows/src/components/board/boardActions.ts#L137-L157)
  - [MediaDetailPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/MediaDetailPage.tsx#L149-L155)
- **复现与影响**：
  用户在「发现页」、首页 RexScript 榜单/推荐区块、「模块详情页」在线预览或「搜索/AI 自然语言搜索」结果中点击任意影视卡片时，`handleOpenItem` 构造了：
  ```ts
  const targetCatalogId = catalog?.id ?? `rexscript:${item.source.installId}`;
  push({ name: "detail", catalogId: targetCatalogId, itemId: raw.id });
  ```
  而 `MediaDetailPage` 无条件调用 `useDrivembyItem(catalogId, itemId)`（即 `drivemby_get_item`）。无论用户是否已连接 Drivemby，都会把 TMDB/Bangumi/插件的 `raw.id` 当作 Drivemby `itemId` 发送给服务端（返回 404），或在无片库时以 `"rexscript:<installId>"` 查询 SQLite `catalogs` 表（返回 `storage.notFound`），导致界面直接落入报错空态，且既未展示已有卡片种子信息，也未调用 `rexscript_detail`。
- **修复建议**：
  扩展 `detail` 路由（或增加 `rexscriptDetail` 分支）携带 `rexscriptItem` 种子及 `{ installId, widgetId, link }`：当来源为 RexScript 时，优先渲染种子海报/标题/评分/简介并按模块能力调用 `rexscriptDetail` 补全详情，同时提供「在片库中搜索匹配」及流媒体解析模块入口，切勿将插件 ID 直接喂给 `drivemby_get_item`。

---

### High (P1)

#### [P1-1] 反向代理配置未接入 `DrivembyRegistry`，开关与片库绑定在运行时无任何效果
- **位置**：[drivemby/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/mod.rs#L29-L100)、[ReverseProxyPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/ReverseProxyPane.tsx#L280-L306)
- **机理**：`phase4-arch-review.md §2.2(4)` 要求 `DrivembyRegistry` 仅为 `reverse_proxy` 中显式绑定的 `catalogId` 构建独立代理 `reqwest::Client`。经检索全仓库 Rust 源码，`reverse_proxy`、`proxy.enabled` 与 `boundCatalogIds` 仅出现在 `db.rs` 和 `service_config.rs` 中，`DrivembyRegistry` 始终复用全局 `self.api_client`，从未读取过代理配置或凭据。用户在设置页启用反代并绑定片库后，所有请求依然直连。
- **修复建议**：在 `DrivembyRegistry` 获取片库客户端时读取 `proxy.enabled` 与绑定该 `catalog_id` 的 `reverse_proxy` 记录（从 `SecretStore` 按需取密码），为被绑定片库构建独立带代理的 `reqwest::Client`，并在 `proxy.enabled` 或 `reverse_proxy` 变更时失效缓存客户端；同时严格确保 `RexNetService` 与 `127.0.0.1` 回环代理绝不注入此代理。

---

#### [P1-2] 桌面端 `SearchFilterBar` 玻璃浮层与 `<Select>` 冲突：下拉菜单被 `z-index` 遮挡，且点击即触发取消关闭
- **位置**：
  - [SearchFilterBar.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/search/SearchFilterBar.tsx#L173-L189)、[L558](file:///C:/Users/zewen/repos/rex-windows/src/components/search/SearchFilterBar.tsx#L558)
  - [Select.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/ui/Select.tsx#L293)
- **机理**：
  1. 桌面端筛选浮层使用 `z-[75]`，而 `<Select>` 的 `createPortal` 下拉列表使用 `z-[70]`，导致「类型 / 排序 / 年份 / 地区 / 语言」5 个下拉菜单全部渲染在筛选浮层**背面**；
  2. `SearchFilterBar` 在 `window` 捕获阶段监听 `mousedown` 关闭浮层并回滚草稿，但未像 [ReminderPopover.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/detail/ReminderPopover.tsx#L137) 那样豁免 `[role="listbox"]`。一旦点击下拉选项，`mousedown` 在捕获阶段先执行 `onCancelDraft(); onPanelOpenChange(false);`，导致浮层与选项在 `onClick` 触发前即被卸载。
- **修复建议**：将 `Select.tsx:293` 下拉层提升至 `z-[90]`（高于全部浮层与弹窗），并在 `SearchFilterBar.tsx:177` 外部点击判断中增加 `if ((target as HTMLElement)?.closest?.('[role="listbox"]')) return;`。

---

#### [P1-3] `service_config_test("self_hosted_sub")` 丢弃 `otpCode`、忽略密码认证模式且未禁用系统代理
- **位置**：[service_config.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L895-L964)
- **机理**：
  1. 函数在 L901 校验了 `requireOtp` 与 `otp_code` 非空，但 L929–L937 发起请求时**完全未使用 `otp_code`**；
  2. L934–L936 无条件发送 `bearer_auth(sec)`，忽略 `authType == "password"`（未使用 `username` + `sec` 的 Basic 认证）；
  3. L929 构造的 `reqwest::Client::builder()` 未调用 `.no_proxy()`，在存在系统 HTTP 代理或环境变量时可能将局域网自托管服务的凭据经由第三方代理外发。
- **修复建议**：调用 `.no_proxy()`；根据 `authType` 区分 `basic_auth(username, Some(sec))` 与 `bearer_auth(sec)`；将 `otp_code` 放入约定请求头（如 `X-OTP-Code`）并在发送后用 `Zeroizing` 清零。

---

#### [P1-4] 自定义环境头像仅校验魔数头，未解码与缩放至 `≤512×512`（违反 `P4-B5`）
- **位置**：[environments.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/environments.rs#L540-L603)
- **机理**：`save_custom_avatar_bytes_core` 仅用 `detect_safe_raster_avatar` 检查前 12 字节魔数后便把原始不受信任字节直接落盘到 `avatars/<envId>.<ext>`，未做光栅解码、像素尺寸上限校验或重编码。恶意构造的 `< 2 MiB` 超高分辨率 PNG（解压缩炸弹）或携带 EXIF/尾部多态数据的文件会直接落盘并由 `rex-img://localhost/avatar/` 原样提供给 WebView 渲染。
- **修复建议**：引入 `image` 解码（配置解码内存/尺寸上限），校验图像完整有效，等比缩放至最长边 `≤ 512px`，并以干净 PNG/WebP 重新编码后原子写盘（剥离所有 EXIF/元数据块）。

---

#### [P1-5] 本地配置备份导出/导入 4 项闭环缺陷：自导出无法重导、导出必触假冲突、导入无跨窗同步、范围开关未生效
- **位置**：
  - [watch.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/watch.rs#L1286-L1572)
  - [ICloudPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/ICloudPane.tsx#L44-L116)
- **机理**：
  1. **自导出无法重导**：`watch.rs:1340` 导出画板时传 `sharing = false`（保留非敏感的 `https://` 参数），而 `watch.rs:1446` 导入时传 `strict_import = true`（拒绝 `https://` 参数），导致包含合法 URL 参数区块的备份导出后无法重新导入。
  2. **每次导出必弹冲突警告**：`watch.rs:1364-1366` 导出时直接写库更新 `sync.lastBackupAt`（递增 `rev`）但未广播 `settings://changed`；随后 `ICloudPane.tsx:73` 又以内存中旧 `rev` 调用 `updateSetting("sync.lastBackupAt", dto.exportedAt)`，必然触发 `storage.conflict`，向用户弹出黄色冲突告警。
  3. **导入不发跨窗口同步事件**：`watch.rs:1564-1572` 修改 `app_settings`、`environments`、`home_boards` 后未发射 `settings://changed`、`environment://changed`、`board://changed`，导致 `main` 窗口状态完全滞后直到重启。
  4. **范围开关未生效 & 恢复校验偏弱**：`config_backup_export_core` 忽略 `sync.includeBoards` / `sync.includeSettings` / `sync.includeWatchState` 三个开关；导入时未校验 `env.id`、`env.avatar_id`、`env.sidebar_config`（大小与对象类型）、`board.id` 及名称控制字符；且 L1456 的 `boards_restored` 将 L1511 因 `env_exists == false` 而跳过的画板也计入了成功数。
- **修复建议**：
  - 导出时更新 `sync.lastBackupAt` 后直接由 Rust 发射 `settings://changed`，移除 `ICloudPane.tsx:73` 重复写入；
  - 导出与导入使用一致的画板参数脱敏/校验模式，并遵循 `sync.includeBoards` / `includeSettings`（若暂不备份观影记录，则将 `includeWatchState` 明确标注或按真实数据范围导出）；
  - 导入完成后发射 `settings://changed`、`environment://changed`、`board://changed`；补齐所有字段白名单/长度校验并在实际写入成功后再递增 `boards_restored`。

---

#### [P1-6] `SettingsWindow` 未加载 `boardList`，导致模块管理的"首页引用"与"卸载影响确认弹窗"在设置窗内完全失效
- **位置**：
  - [SettingsWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/SettingsWindow.tsx#L254-L266)
  - [ModulesSettingsPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/ModulesSettingsPane.tsx#L78)、[L137-L162](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/ModulesSettingsPane.tsx#L137-L162)、[L401-L408](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/ModulesSettingsPane.tsx#L401-L408)
- **机理**：`SettingsWindow` 挂载时仅调用了 `settingsGetAll()` 与 `environmentList()`，从未调用 `boardList(env.id)`。因此 `settings` 窗口中 `useEnvironmentStore.boardsByEnv` 始终为空对象 `{}`。`ModulesSettingsPane` 据此计算的 `affectedBoards` 永远为空，卡片永远不显示「首页引用 N」徽章，点击卸载按钮时跳过二次确认对话框直接执行 `rexscriptUninstallModule`！此外 L142 仅匹配 `sec.source.kind === "rexscript"`，遗漏了 `"rexscript_module"`。
- **修复建议**：在 `SettingsWindow` 初始化拉取 `environments` 后并行拉取各环境的 `boardList(env.id)` 并水合至 `useEnvironmentStore`（或由 `ModulesSettingsPane` 挂载时拉取），同时兼容 `"rexscript"` 与 `"rexscript_module"` 两种源类型，并对所有第三方模块卸载均提供确认框。

---

#### [P1-7] 本地目录浏览与播放前未对已注册 `canonical_root` 复核 Reparse Point，存在目录替换 TOCTOU 风险
- **位置**：
  - [raw_files.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/sources/raw_files.rs#L471-L480)（`resolve_local_folder_target`）
  - [player/actor.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs#L705-L713)（`MediaOrigin::LocalFolder`）
- **机理**：`validate_local_folder_root` 仅在首次选择注册目录时校验了 Reparse Point 与禁区目录。后续浏览和播放时，两处代码直接对数据库中取出的 `canonical_root` 调用 `fs::canonicalize(canonical_root)`，未先对其调用 `is_reparse_point_path(canonical_root)`。若该目录在注册后被替换为指向 `C:\Windows\System32` 或 `%LOCALAPPDATA%\Rex` 的符号链接/NTFS 联接点，`canonicalize` 会静默跟随并将 `canon_root` 设为目标敏感目录，进而允许在其下继续浏览或播放。
- **修复建议**：在 `resolve_local_folder_target` 与 `actor.rs` 对 `canonical_root` 调用 `fs::canonicalize` **之前**，逐级或对根目录本身执行 `is_reparse_point_path(canonical_root)` 检查，并在 `canonicalize` 之后再次校验非盘符根、非系统目录、非 `app_local_data_dir`。

---

#### [P1-8] `board_subscribe_url` 与 `rex-img://localhost/ext` 在 3xx 重定向时允许 HTTPS → HTTP 明文降级
- **位置**：
  - [boards.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/boards.rs#L1031-L1043)
  - [media_client.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L2289-L2358)
  - [rexscript/net.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/rexscript/net.rs#L154-L166)、[L1084-L1141](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/rexscript/net.rs#L1084-L1141)
- **机理**：两者在初始请求前均调用了 `validate_egress_url(raw_url, true)` 强制 HTTPS，但随后交给 `RexNetService::fetch_controlled_bytes`。当远端返回 `301/302/307/308` 时，`validate_plugin_redirect` 调用 `validate_egress_url(joined, false)`，并且仅在 `has_credentials == true` 时拒绝 HTTPS→HTTP 降级。因为画板订阅和外链图片代理均传入空请求头（`has_credentials == false`），攻击者可利用 HTTPS 短链或被劫持站点将画板 JSON 订阅或外链图片重定向至明文 `http://`。
- **修复建议**：为 `fetch_controlled_bytes` / `validate_plugin_redirect` 增加 `require_https: bool` 参数，对 `board_subscribe_url`、`board_sync_subscribed`、`get_or_fetch_external` 全程强制每一跳重定向均必须为 `https://`。

---

### Medium (P2)

#### [P2-1] `board_import_json` / `board_subscribe_url` 校验遗漏 `SavedFilterSnapshot` 与 `Drivemby` 数组字段，且未剥离外部 `installId`
- **位置**：[boards.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/boards.rs#L476-L570)
- **机理**：`BoardSectionSource::SavedFilter` 仅校验了 `filter_id`、`label` 和 `query.keyword`，对 `media_type`、`year_preset`、`region`、`language`、`genres`、`studio`、`sort_by`、`sort_order`、`custom_id`、`source_ids` 均未做长度、控制字符或危险 URI Scheme（`javascript:`/`file://`/`data:`）校验；`Drivemby.{genres, sort_by, sort_order}` 与 `LocalSubscriptions.status` 同理；此外导入外部 JSON 时保留了 `kind: "rexscript"` 中的 `install_id`，而不是像 `P4-B7` 规范那样在导入时清空并按 `widgetId` 匹配本机模块。
- **修复建议**：对 `BoardSectionSource` 内所有字符串/数组字段实施统一长度与安全字符校验；在 `board_import_json` / `board_subscribe_url` / `board_sync_subscribed` 中强制清空 `install_id = None`。

#### [P2-2] 全局首页锁定（`interface.lockHomeBoard`）可被多个前端入口及后端 `board_update` 绕过
- **位置**：
  - [boards.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/boards.rs#L889-L895)
  - [Sidebar.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/layout/Sidebar.tsx#L346-L357)、[CommandPalette.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/ui/CommandPalette.tsx#L350-L358)、[MainWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/MainWindow.tsx#L335-L339)
  - [HomeConfigDialogs.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/board/HomeConfigDialogs.tsx#L917-L919)、[L1032-L1038](file:///C:/Users/zewen/repos/rex-windows/src/components/board/HomeConfigDialogs.tsx#L1032-L1038)、[SearchFilterBar.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/search/SearchFilterBar.tsx#L137-L139)
- **机理**：仅 `HomePage.tsx` 校验了 `interface.lockHomeBoard`。通过侧边栏环境弹出层或 `Ctrl+K` 命令面板点击「编辑当前首页」，或者从 Discover/模块详情/搜索筛选器调用「添加到首页」，均可绕过全局锁并成功写入 SQLite（Rust `update_board_core` 也仅检查画板自身的 `existing.locked`）。
- **修复建议**：在 Rust `update_board_core` 内读取 `interface.lockHomeBoard`，为 `true` 时拒绝 `name`/`sections` 变更（返回 `board.locked`）；前端所有编辑/添加区块入口同步读取全局锁并给出前往界面设置解锁的提示。

#### [P2-3] `service_configs` 明文凭据键检查仅覆盖顶层，且密码切换保留旧 `masked_hint`
- **位置**：[service_config.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L255-L273)、[L509-L512](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/service_config.rs#L509-L512)
- **机理**：`obj.contains_key(forbidden)` 仅检查根级对象，嵌套对象（如 `{"auth":{"password":"..."}}`）可绕过拦截；且 `self_hosted_sub` 从 `token` 切为 `password` 同时 `secretAction="keep"` 时，会保留原 `existing.masked_hint` 而不清零。
- **修复建议**：递归遍历整个 `JsonValue` 拦截所有违禁密钥字段名；每当类型为 `reverse_proxy`、`trakt` 或密码模式的 `self_hosted_sub` 时，无条件强制 `masked_hint = None`。

#### [P2-4] 5 处 `DragHandle` 排序列表缺少鼠标指针/HTML5 拖拽实现（仅键盘可用）
- **位置**：
  - [InterfacePane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/InterfacePane.tsx#L347-L356)
  - [PlaybackPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/PlaybackPane.tsx#L370-L379)
  - [AggregatedDataPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/AggregatedDataPane.tsx#L150-L158)
  - [ModulesSettingsPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/ModulesSettingsPane.tsx#L807-L814)
  - [LibrariesPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/LibrariesPage.tsx#L493-L500)、[L593-L600](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/LibrariesPage.tsx#L593-L600)、[L853-L859](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/LibrariesPage.tsx#L853-L859)、[L914-L920](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/LibrariesPage.tsx#L914-L920)、[L997-L1003](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/LibrariesPage.tsx#L997-L1003)
- **机理**：上述 5 处均渲染了视觉上的拖拽手柄 `<DragHandle>`（`cursor-grab`），但未绑定 `draggable` / `onDragStart` / `onDragOver` / `onDrop` 或 `onPointerDragStart`，鼠标拖拽完全无响应，违反设计规格 §1.1 的双模式交互要求。
- **修复建议**：补齐 HTML5 或 Pointer 拖拽逻辑及 `<DropIndicator />` 插入线。

#### [P2-5] `OnboardingPane` 「重新进入引导」未在主窗口实现响应逻辑
- **位置**：[OnboardingPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/OnboardingPane.tsx#L56-L64)、[MainWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/MainWindow.tsx)
- **机理**：点击「重新进入引导」写入 `onboarding.completed = false` 并聚焦主窗口，但主窗口全程未读取 `onboarding.completed`，聚焦后毫无变化，未满足设计规格 §9.2（Pane 17）的承诺。
- **修复建议**：在 `MainWindow.tsx` 监听 `settingsMap["onboarding.completed"]?.value === false`，弹出可跳过/完成的 4 步欢迎引导弹窗（完成后写回 `onboarding.completed = true`，绝不清除已有数据）。

#### [P2-6] 跨窗口同步与冷启动状态缺口（`selfHostedSubConfigured`、`library://sources-changed`、`board_delete`）
- **位置**：
  - [eventBridge.ts](file:///C:/Users/zewen/repos/rex-windows/src/data/eventBridge.ts#L343-L348)
  - [sources/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/sources/mod.rs)、[drivemby/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/mod.rs)
  - [boards.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/boards.rs#L1320-L1330)
- **机理**：
  1. `main` 窗口仅通过实时 `service-config://changed` 更新 `selfHostedSubConfigured = ev.hasSecret`，冷启动时无法读取 `service_configs`（`settings`-only），导致重启应用后该标志恒为 `false`，侧边栏「订阅」在 `auto` 模式下消失且 `SubscriptionPage` 退回未配置态；同时仅看 `hasSecret` 忽略了 `enabled: false`；
  2. `library://sources-changed` 仅在本地目录增删时触发，SMB 共享与 Drivemby 片库增删均未触发，设置窗口内 `ReverseProxyPane` 片库列表不会实时刷新；
  3. `board_delete` 删除当前激活画板时会更新 `environments.active_board_id`，但仅广播 `board://changed` 未广播 `environment://changed`。
- **修复建议**：通过主窗可读的非敏感状态摘要在水合阶段提供 `selfHostedSubActive: bool`（且计算 `enabled && hasSecret`）；在 SMB 与 Drivemby 写命令补发 `library://sources-changed`；在 `board_delete` 变更 `active_board_id` 时同步补发 `environment://changed`。

#### [P2-7] `settings_reset_group("picture-sound")` 漏重置 `danmu.*`，且 `interface` 分组重置不恢复侧边栏配置
- **位置**：
  - [storage/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/mod.rs#L1052-L1058)
  - [PictureSoundPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/PictureSoundPane.tsx#L301-L354)
  - [environmentStore.ts](file:///C:/Users/zewen/repos/rex-windows/src/stores/environmentStore.ts#L180-L198)
- **机理**：`PictureSoundPane` 管理 `danmu.enabled`/`opacity`/`maxLines`，但点击本组「恢复默认」调用 `settings_reset_group("picture-sound")` 时，Rust 仅重置了 `video.*`/`audio.*`/`subtitle.*`，漏掉了 `danmu.*`；另外在 `environmentStore.ts:180-198` 中，`sidebarConfig` 中单项 `visibilityMode !== "auto"` 优先于 `interface.sidebarShowSubscription`/`Download`，导致隐藏后重置 `interface` 分组无法自动恢复显示。
- **修复建议**：将 `k.starts_with("danmu.")` 纳入 `"picture-sound"` 分组；清晰统一侧边栏可见性单一事实源，或在 `InterfacePane` 重置分组时同步复位当前环境的 `sidebarConfig`。

#### [P2-8] Drivemby 5 个增量端点对 HTTP 5xx 未回退 7 天 `api_response_cache` 缓存
- **位置**：[drivemby/media_client.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L1440-L1790)
- **机理**：仅当 `send_authed` 返回传输层 `Err` 时才回退读取 7 天陈旧缓存；若服务端返回 HTTP `500/502/503/504`，`send_authed` 返回 `Ok(resp)` 后经 `parse_json_response` 直接报错退出，跳过离线/故障缓存兜底。
- **修复建议**：当 `resp.status().is_server_error()` 时，优先尝试从 `api_response_cache` 读取 7 天内陈旧缓存返回，无缓存再返回错误。

#### [P2-9] 视觉规格两处偏差：1 处残留原生 `<select>` 与多处 `13px`/`11px` 越界字号
- **位置**：
  - 原生 `<select>`：[DrivembyConnectDialog.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/library/DrivembyConnectDialog.tsx#L434)
  - Phase 4 新增/修改文件中的越界字号（`text-[13px]` / `text-[11px]`）：[AddSectionDialog.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/board/AddSectionDialog.tsx#L349) / [L457](file:///C:/Users/zewen/repos/rex-windows/src/components/board/AddSectionDialog.tsx#L457)、[HomeConfigDialogs.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/board/HomeConfigDialogs.tsx#L1141) / [L1156](file:///C:/Users/zewen/repos/rex-windows/src/components/board/HomeConfigDialogs.tsx#L1156)、[SearchFilterBar.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/search/SearchFilterBar.tsx#L681) / [L695](file:///C:/Users/zewen/repos/rex-windows/src/components/search/SearchFilterBar.tsx#L695)、[SearchSourcePicker.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/search/SearchSourcePicker.tsx#L247)、[SearchPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/SearchPage.tsx#L1108) / [L1208](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/SearchPage.tsx#L1208) / [L1340](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/SearchPage.tsx#L1340)、[ModuleDetailPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/ModuleDetailPage.tsx#L101-L120) / [L660](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/ModuleDetailPage.tsx#L660)、[FeedbackPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/FeedbackPane.tsx#L124) / [L150](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/FeedbackPane.tsx#L150)、[SelfHostedSubPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/SelfHostedSubPane.tsx#L195)、[Sidebar.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/layout/Sidebar.tsx#L802)、[CommandPalette.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/ui/CommandPalette.tsx#L585)、[MainWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/MainWindow.tsx#L383)、[SegmentedControl.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/ui/SegmentedControl.tsx#L126)、[ParamForm.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/board/ParamForm.tsx#L159)、[StackStyle.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/board/styles/StackStyle.tsx#L149)、[FullWidthBackdropStyle.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/board/styles/FullWidthBackdropStyle.tsx#L41)、[styles/types.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/board/styles/types.tsx#L239)、[TrailerRail.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/detail/TrailerRail.tsx#L107)
- **修复建议**：将 `DrivembyConnectDialog.tsx:434` 替换为统一 `<Select>` 组件；将 Phase 4 全部 `13px`/`11px` 收敛回 6 级字阶（`12px`/`14px`）。

#### [P2-10] `Dialog` 捕获阶段 `Escape` 监听器在嵌套 `<Select>` 展开时会直接关闭整个弹窗
- **位置**：[Dialog.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/ui/Dialog.tsx#L33-L54)、[Select.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/ui/Select.tsx#L192-L195)
- **机理**：`Dialog` 在 `window` 捕获阶段注册 `keydown` 监听并拦截 `Escape`，先于 React 的 `Select` `onKeyDown` 触发。用户在 `AddSectionDialog`、`AddToHomeQuickDialog` 或 `ReverseProxyPane` 弹窗内展开 `<Select>` 后按 `Esc` 想关闭下拉列表，结果整个弹窗被直接关闭。
- **修复建议**：`Dialog` 处理 `Escape` 前检查 DOM 中是否存在展开的 `[role="listbox"]`（或由 `Select` 在打开时于 `window` 捕获阶段优先消费 `Escape` 并 `stopImmediatePropagation()`）。

#### [P2-11] 自动化测试套件存在 4 类关键盲区，致使全部 P0/P1 问题在绿灯下逃逸
- **位置**：[tauriMock.ts](file:///C:/Users/zewen/repos/rex-windows/src/test/tauriMock.ts)、[phase4-pages.test.tsx](file:///C:/Users/zewen/repos/rex-windows/src/test/phase4-pages.test.tsx)、[search.test.tsx](file:///C:/Users/zewen/repos/rex-windows/src/test/search.test.tsx)、[settings.test.tsx](file:///C:/Users/zewen/repos/rex-windows/src/test/settings.test.tsx)、[workspace/tests.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/tests.rs)
- **盲区分析**：
  1. `tauriMock.ts` 不校验调用窗口与 `capabilities/{main,settings,player}.json` 的映射，使 `ModuleDetailPage`/`DiscoverPage` 在主窗口调用 `settings` 独占命令时全部通过单测；
  2. `settings.test.tsx` 仅验证 18 个面板可渲染且含控件，未测试 `SelfHostedSubPane`/`AiSubtitlesPane`/`ReverseProxyPane`/`ICloudPane` 的提交载荷与 Rust 契约一致性；
  3. `search.test.tsx` 测试筛选浮层取消时仅输入了 `<input>`（`customId`），未点击任一 `<Select>` 下拉选项，完全错过 P1-2；
  4. Rust 侧 `workspace/tests.rs` 使用手写字段（`serverUrl`/`boundCatalogIds`/`baseUrl`）测试 `service_configs`，未与前端实际表单载荷共享 fixture。
- **修复建议**：在 `tauriMock.ts` 中加载 `capabilities/*.json` 执行窗口权限校验（主窗测试默认 `windowLabel="main"`，设置窗为 `"settings"`）；增加前后端共享 `service_configs` 与 `config_backup` 往返契约测试；在 `search.test.tsx` 增加桌面筛选浮层内点击 `<Select>` 选项并 Apply 的交互用例。

---

### Low (P3)

#### [P3-1] `freeDiskBytes`、`deviceId`、`webview2Version` 仍硬编码 `None` / `"—"`
- **位置**：[cache.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/cache.rs#L284)、[DownloadPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/DownloadPage.tsx#L165)、[workspace/mod.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/mod.rs#L60-L65)、[ProLicensingPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/ProLicensingPane.tsx#L42)、[AboutPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/AboutPane.tsx#L84)
- **建议**：通过 Win32 `GetDiskFreeSpaceExW` 填充 `free_disk_bytes` 并在 `DownloadPage` 消费 `useCacheStats()`；在 `rex.db` 持久化非 PII 本机安装 UUID 作为 `device_id`；通过 `tauri::webview_version()` 读取真实 WebView2 版本号。

#### [P3-2] `start_raw_file_smb` 未加载同目录外挂字幕
- **位置**：[player/coordinator.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/player/coordinator.rs#L626-L753)（传入空 `sub_files: Vec::new()`）
- **说明**：`phase4-arch-review.md §3.2` 提及原始文件播放可加载同目录安全白名单字幕；当前本地目录与 SMB 原始文件均未自动扫描同名外挂字幕（不影响播放主流程，建议后续补齐）。

#### [P3-3] `get_or_fetch_external` 落盘前使用 Content-Type 黑名单而非 `image/*` 白名单
- **位置**：[drivemby/media_client.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/drivemby/media_client.rs#L2360-L2388)
- **说明**：当前仅拒绝 `svg/xml/html`，未在写入 `image-cache/` 前校验 `image/*` 与光栅魔数（虽 `lib.rs:321-327` 在响应层用 `sanitize_image_content_type` + `nosniff` 阻断了 XSS，但仍允许非图片二进制占满缓存目录）。建议在落盘前即调用 `sanitize_image_content_type` 与魔数校验。

#### [P3-4] `cache.rs::CacheCategory::ScriptSharedCache` 直接 `DELETE` 未经 `ScriptEngineHub::clear_caches(true)`
- **位置**：[workspace/cache.rs](file:///C:/Users/zewen/repos/rex-windows/src-tauri/src/workspace/cache.rs#L342-L347)
- **说明**：虽当前仅 `CACHE_SCOPE_RESULTS` 维护内存 epoch，但直接操作表绕过了 `ScriptEngineHub` 封装。建议统一调用 `hub.clear_caches(true).await`。

#### [P3-5] `resolveRexImageUrl` 直通原始 `http://`/`https://` URL，纵深防御依赖调用方先脱敏
- **位置**：[rexImg.ts](file:///C:/Users/zewen/repos/rex-windows/src/lib/rexImg.ts#L28-L38)
- **说明**：当前 `adapters.ts` 已正确将外链转为 `rex-img://localhost/ext?url=...`，但若未来有组件直接把第三方 `https://` 或 `http://` 传给 `<RexImage>` / `resolveRexImageUrl`，将绕过 SSRF 受控代理。建议在 `resolveRexImageUrl` 内部统一拒绝 `http://` 并把 `https://` 自动包装为 `rex-img://localhost/ext?url=...`。

#### [P3-6] `SettingsWindow` 导航栈截断边界与监听卸载保护、弹幕透明度滑块未防抖
- **位置**：[SettingsWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/SettingsWindow.tsx#L182-L183)（`history.length > 40` 时 `slice(-40)` 后 `index` 未同步减去裁剪偏移量）、[L283-L295](file:///C:/Users/zewen/repos/rex-windows/src/pages/SettingsWindow.tsx#L283-L295)（异步 `listenSettingsNavigate` 缺少 `cancelled` 卸载清理保护，StrictMode 双挂载可能泄漏监听）；[PictureSoundPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/panes/PictureSoundPane.tsx#L322-L327)（`danmu.opacity` 每次 `onChange` 均发 IPC，应效仿 `PlaybackPane.tsx:212-215` 仅在松手/失焦提交）。

#### [P3-7] `ModuleDetailPage` 添加首页重复弹窗 Toast、`AddSectionDialog` 编辑禁用模块区块回退、`RawFilesPage` 裸 `BigInt()`
- **位置**：[ModuleDetailPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/ModuleDetailPage.tsx#L750-L757)（与 [HomeConfigDialogs.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/board/HomeConfigDialogs.tsx#L1092-L1095) 重复推两条成功 Toast）；[AddSectionDialog.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/board/AddSectionDialog.tsx#L81-L87)（编辑指向已禁用模块的区块时因 `listModules` 过滤而回退到第一个可用模块）；[RawFilesPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/RawFilesPage.tsx#L141-L142)（建议改用 `parseBigIntSafe`）。

#### [P3-8] 前端生产产物单块 `819.49 kB`（未按窗口懒加载拆包）
- **位置**：[App.tsx](file:///C:/Users/zewen/repos/rex-windows/src/app/App.tsx)
- **说明**：`MainWindow`、`SettingsWindow`、`PlayerWindow` 静态打包在同一 chunk 中，Vite 输出 `> 500 kB` 提示。按窗口级别使用 `React.lazy` 拆分可明显降低独立设置窗与播放器窗冷启动解析耗时。

---

## 4. 已验证的工程亮点（Verified Strengths）

1. **数据库迁移与凭据安全基石扎实**：`rex.db` v1–v3 迁移完全只读，v3→v4 与全量 v0→v4 经自动结构对比一致，带自动 `.bak-v3` 备份与降级阻断；`cache.db` v2→v3 无损保留缓存；`service_configs` 写库前先写 `SecretStore` 并在 CAS 失败时回滚新凭据；删除先删 DB 行再删凭据；`collect_referenced_secret_refs` 覆盖两个凭据引用列，避免孤儿清理误杀。
2. **四文件能力边界 100% 一致与 `player` 零扩权**：经自动化脚本交叉核验，`build.rs`（132 条）、`lib.rs` `generate_handler!`（132 条）、4 份 `capabilities/*.json` 与 Rust `require_window_label` 全部一一对应；`player.json` 零新增命令；`settings_get`/`settings_get_all` 与 `settings://changed` 广播均严格过滤掉非播放器可读键。
3. **59 项 Phase 4 IPC 参数命名零错配**：自动化脚本交叉比对 `src/lib/tauri.ts` 全部 59 个 Phase 4 `invoke()` 实参键与对应 Rust `#[tauri::command]` 形参，错配数为 **0**。
4. **原始文件基础安全模型到位**：Win32 原生 `IFileOpenDialog`、禁用盘符根/系统目录/`app_local_data_dir`/UNC、深度 ≤ 32、编码穿越拦截、严格视频扩展名白名单屏蔽 `.m3u/.m3u8/.edl/.strm/.exe/.ps1`、播放器对 `MediaOrigin::LocalFolder` 强制 `ReferencePolicy::BlockAll`（`access-references=no`、`load-unsafe-playlists=no`）。
5. **缓存永久禁区与窗口几何健壮性**：`cache_clear_category("allSafe")` 严格保护 `script_storage`、`imported-scripts/`、`avatars/`、`downloads/` 且递增 `script_cache_epochs`；`window_states` 正确过滤 `-32000` 最小化坐标、保留最大化前普通矩形、按 Win32 `rcWork` 多显示器钳位，且在 `shutdown_and_exit` 关闭数据库前完成刷盘。
6. **高质量 UI/UX 视觉实现**：主窗与设置窗 100% 摆脱 `lucide-react`；无硬编码红绿蓝；`.rex-glass` 严格限于浮层/弹窗/媒体圆钮，未污染侧边栏或列表卡片；13 种 `BoardWidgetStyle` 几何与响应式降级、24 枚高对比 SVG 头像、手绘 `DayUnderlineSvg`、`data-reduced-motion` / `data-reduced-transparency` 双链均忠实还原设计规格；中英字典键 100% 递归对称。

---

## 5. 整改优先级建议（Remediation Checklist）

建议按以下批次完成修复并提交二次终审：

1. **第一批（解除 P0 阻塞）**：
   - 清理 `ModuleDetailPage` / `BoardSection` / `DiscoverPage` 中 7 处跨窗口调用（P0-1）；
   - 统一 `service_configs` 强类型前后端 Schema，修复 `SelfHostedSubPane`、`AiSubtitlesPane`、`ReverseProxyPane` 键名错配（P0-2）；
   - 补齐 `MediaDetailPage` 对 RexScript 媒体卡片的详情展示/适配链路（P0-3）。
2. **第二批（修复 P1 高危）**：
   - 将 `reverse_proxy` 接入 `DrivembyRegistry` 并保持与 `RexNetService` / 回环代理隔离（P1-1）；
   - 修复 `SearchFilterBar` 与 `Select` 的 z-index 与外部点击拦截，以及 `Dialog` `Escape` 冲突（P1-2, P2-10）；
   - 修复 `self_hosted_sub` 测试请求（`.no_proxy()` + `authType` + `otpCode`）（P1-3）；
   - 自定义头像引入解码与 `≤512×512` 重编码（P1-4）；
   - 闭环修复 `config_backup_export/import` 4 项问题（P1-5）；
   - `SettingsWindow` 水合画板数据以恢复卸载前影响提示（P1-6）；
   - 本地目录浏览/播放前复核根目录 Reparse Point 与禁区（P1-7）；
   - 阻断 `board_subscribe_url` 与 `/ext` 重定向 HTTPS→HTTP 降级（P1-8）。
3. **第三批（补齐 P2 与回归测试）**：
   - 在 `tauriMock.ts` 接入窗口权限矩阵断言，并针对 P0-1~P1-8 全部补写 Rust + Vitest 回归测试（P2-11）；
   - 完成 P2-1 ~ P2-9 各项体验、校验、全局锁与视觉规格收敛。
