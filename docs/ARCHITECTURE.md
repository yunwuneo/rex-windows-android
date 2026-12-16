# Rex for Windows — 系统架构与分阶段实施蓝图

本文档整合以下三份基于 Rex 1.0.2 (Build 19, macOS ARM64) 逆向提取的技术规格书，定义 Windows 版 Rex（**Tauri 2 + Rust + React/TS + libmpv**）的总体架构、关键技术方案与分阶段里程碑：

- [Drivemby 与四大媒体源协议规格](./specs/01-drivemby-and-sources.md)
- [RexScript 插件运行时与官方模块规格](./specs/02-rexscript-runtime.md)
- [UI/UX 与播放器界面规格](./specs/03-ui-ux-and-player.md)
- [Android 与 Android TV 跨平台架构规格](./specs/04-android-and-tv.md)
- [多智能体协作与子代理分配规范](../AGENTS.md)

---

## 1. 总体技术栈与分层架构

```mermaid
flowchart TB
    subgraph UI["Frontend — Tauri 2 WebView2 (React 19 + TypeScript + Tailwind CSS v4)"]
        WinMain["Main Window\n侧栏 / 13种首页画板 / 发现与搜索 / 媒体库 / 影视详情"]
        WinSettings["Settings Window\n6分组 18页配置 / 模块管理 / Drivemby & 媒体源配置"]
        WinPlayer["Player Overlay Window (Transparent)\n顶底栏 / 时间轴 / 起播规格HUD / 像素恐龙动画 / 弹幕Canvas / 抽屉面板"]
    end

    subgraph IPC["Tauri 2 IPC (Commands + High-Freq Channel)"]
        Cmds["Invoke Commands"]
        Chan["Tauri Channels (Player Snapshot / Sync Progress)"]
    end

    subgraph Core["Backend — Rust (src-tauri)"]
        Player["Player Engine\nlibmpv-2.dll (libloading)\nD3D11/Vulkan 硬解 + HDR/DV + 字幕轨道"]
        Drivemby["Drivemby Core\nEmby-compat Media Client\nAgent Sync Client (Snapshot/Changes)\ndmb-tls-relay-v1 Tunnel"]
        Sources["Media Sources\nBaiduYun / Pan115 (Native QR+OpenAPI)\nGuangyaPan / SMB (UNC + 127.0.0.1 Range Proxy)"]
        RexScript["RexScript Runtime (v0.0.6)\nrquickjs 独立经典上下文\nWidget.* 同步/异步桥 + Cheerio + Cookie Jar"]
        Store["Persistence & Secrets\nSQLite (rusqlite) + Windows Credential Manager"]
    end

    UI <--> IPC <--> Core
    Player --- Sources
    Drivemby --- Sources
    RexScript --- Store
    Drivemby --- Store
```

---

## 2. 关键架构决策

### 2.1 Windows 上 `Tauri 2 + libmpv` 透明覆层与渲染方案（已通过架构评审定案）

Windows 桌面端集成 `libmpv` 与 Web UI 的最大难点在于 Win32 窗口合成、DPI、全屏焦点与生命周期时序。经架构评审（[phase0-arch-review.md](./reviews/phase0-arch-review.md)）定案如下：

1. **动态加载 `libmpv-2.dll`**：
   - 使用 `libloading::os::windows::Library::load_with_flags` + 绝对路径 + `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS` 加载 `libmpv-2.dll`（当前锁定开发基线：`shinchiro/mpv-winbuild-cmake` `20261204` 通用 x86_64，API `2.7`，SHA-256 `c9df787df3da482524d5156819b5dbd348fc7daa9b93f2d35f5dad234b1eb1ea`，由 `scripts/fetch-libmpv.ps1` 校验；公开发布时按需切换 LGPL 构建或遵守 GPL 许可），启动校验 `mpv_client_api_version()` 为 `2.>=3`（满足 4 参数 `loadfile`），句柄放进 `OnceLock` 永不卸载。
   - 初始化前强制禁用用户配置与内建界面（`config=no`、`load-scripts=no`、`ytdl=no`、`osc=no`、`input-default-bindings=no`、`input-vo-keyboard=no`、`input-cursor=no`、`idle=yes`、`keep-open=yes`、`hr-seek=yes`）。
   - **ADR（文件级请求头隔离）**：播放请求头（`user-agent`、`referrer`、`http-header-fields`）通过 `mpv_command_node` 的 `loadfile` 4 参数文件级选项（`MPV_FORMAT_NODE_MAP` + `http-header-fields-append`）绑定到各自条目，消除快速换源跨条目污染；已知边界：① mpv 自身展开的 `REDIRECT` 子条目不继承父条目文件级选项（HLS 由 FFmpeg 处理不受影响）；② FFmpeg 跟随跨域重定向时会携带自定义请求头，高敏跨源重定向场景后续统一走本地回环代理隔离。
   - 视频渲染采用 `vo=gpu-next,gpu`、`gpu-api=d3d11`、`gpu-context=d3d11`、`d3d11-flip=yes`、`target-colorspace-hint=yes`、`hwdec=d3d11va,auto-safe`。注：Windows 不支持杜比视界信令直出，DV P5/P8 由 libplacebo 解析 RPU 输出 HDR10/PQ（需系统开启 Windows HDR）或色调映射为 SDR；所有能力均读回 `current-vo`/`hwdec-current`/`video-target-params` 实测上报。
2. **双层原生窗口合成（方案 A：独立 Win32 视频宿主 + Owned 透明 WebView2 覆层）**：
   - **宿主窗口 (`RexVideoHost`)**：在 tao 主线程创建原生 Win32 顶层窗口（`WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN`、`BLACK_BRUSH`），负责任务栏、Alt+Tab、置顶、无边框全屏与几何真源，`libmpv` 通过 `--wid=<hwnd>` 在其下渲染 D3D11 视频流（不使用不支持 D3D11 的 `mpv_render_context`）。
   - **覆层窗口 (`player`)**：Tauri `WebviewWindow` 通过 `owner_raw(host_hwnd)` 设为宿主 Owned 窗口，配置 `transparent(true)`、`decorations(false)`、`shadow(false)`、`skip_taskbar(true)`，禁用 `WS_EX_LAYERED`/`WS_EX_TRANSPARENT`；通过宿主 `WM_WINDOWPOSCHANGED` 同线程同步物理像素客户区几何，覆层挂 `SetWindowSubclass` 拦截异常移动/系统命令并回传宿主。
   - **材质平台边界**：CSS `backdrop-filter` 无法跨窗口采样底层视频，视频上方覆层面板采用不透明度 `0.86–0.90` 的半透明着色底 + `1px` 内高光描边（主窗口与设置页内部弹层仍保留毛玻璃效果）。
3. **单所有者 mpv Actor 线程与常驻复用**：
   - 单独 `mpv-actor` 线程独占 `mpv_handle`（`mpv_wait_event` + `crossbeam` 命令通道 + `RwLock<Option<*mut mpv_handle>>` 保护的 `WakeHandle`）。UI 线程与同步 Tauri 命令禁止触碰任何 libmpv API；全部播放器命令为 `async fn` 并携带 `generation` 代次号。
   - 经 Tauri `Channel` 区分高频 `Tick`（≤12Hz）与低频 `Snapshot` 推送，通过 `playlist_entry_id → gen` 映射隔离旧文件事件。
   - 播放器采用**常驻复用**：用户关闭播放器仅执行 `stop` + 隐藏（先隐藏覆层再隐藏宿主）；仅在应用退出时于 actor 线程调用 `mpv_terminate_destroy`，随后主线程先 `overlay.destroy()` 再 `DestroyWindow(host)`（附 5s 退出看门狗）。
   - **Capabilities 隔离**：`player` 窗口不授予前端直接修改尺寸/位置/全屏/置顶权限，全部经由 Rust 命令统一仲裁。

### 2.2 Drivemby 核心与四大媒体源统一抽象

- **Drivemby 媒体库主链路**（`https://drivemby.com/emby`）：
  - 支持控制台「邮箱 + 连接密码」直接登录（`POST /emby/Users/AuthenticateByName`），以及合作方票据兑换接口预留。
  - 完整实现 Views / Items / Latest / Seasons / Episodes / NextUp / Resume / Watchlist / Favorites / Played / PlaybackHistory / PlaybackInfo / Sessions Playing·Progress·Stopped。
- **百度网盘（`baiduyun`）& 光鸭云盘（`guangyapan`）**：
  - 优先经 Drivemby 统一扫描刮削、海报墙展示与 `PlaybackInfo` 取链播放（自动透传 `RequiredHttpHeaders` 至 `libmpv`）。
  - 光鸭同步预留 `dmb-tls-relay-v1` WebSocket + TCP 二进制中继客户端，当服务端能力声明启用时无缝接管取链；同时按模块接口预留百度/光鸭独立 OpenAPI Provider。
- **115 网盘（`pan115`）**：
  - 同时支持 **Drivemby 统一路径** 与 **Rex 原生扫码 OpenAPI 路径**（`authDeviceCode → status → deviceCodeToToken → ufile/files → ufile/downurl`），严格遵循单账户串行刷新与 429 退避策略。
- **SMB（`smb`）**：
  - 本地保存 `host / port / share / rootPath / authMode (system | password | guest)`，凭据存入 Windows Credential Manager。
  - 支持向 Drivemby Agent（`/agent/v1/heartbeat`、`snapshot/*`、`changes`、`status`）上报目录索引（支持 gzip、5000 节点分批、过滤 `@eadir`、区分空目录与断网错误）。
  - 播放时匹配 Drivemby 返回的 `smb://` 路径到本机共享，通过 **`127.0.0.1` 回环 HTTP Range 代理**（支持 `GET/HEAD/206/416`、随机短期句柄与同目录外挂字幕）或 UNC 直读喂给 `libmpv`。

### 2.3 RexScript（v0.0.6）高兼容插件运行时

- **引擎**：Rust 内嵌 **`rquickjs`**（QuickJS），为每个插件创建独立经典脚本上下文（非 ESM、不强制 `"use strict"`），保证顶层 `WidgetMetadata = {...}` 与全局函数声明 100% 兼容。
- **同步桥保真**：`Widget.callSync`、`Widget.storage.*`、`Widget.sharedCache.*`、`Widget.i18n`、`Widget.html.load`（内嵌 Cheerio）在 JS 调用栈内严格保持同步语义。
- **异步网络与 TMDB 桥**：
  - `Widget.http.{get,post,put,delete,request}` 严格复刻 Rex 行为细节（便捷方法 `decodable || true`、超时默认 20s 钳位 3–40s、Cookie Jar、重定向控制、GB18030 解码回退、zlib 解压、base64）。
  - `Widget.tmdb.get` 由 Rust 提供（支持用户配置 TMDB API Key 与可选外网反向代理出口）。
- **完整功能面**：首页/分类列表、搜索、详情（`loadDetail`）、流媒体（`loadResource`）、字幕（`loadSubtitle` + `resolveSubtitleArchive`）、弹幕（`searchDanmu` / `getDetail` / `getComments`，保留跨来源 `__REX_DANMU_SERVER__` ID 绑定）。
- **离线验收基线**：以 `rex-tmdb`、`bangumi`、`danmu`、`nlsearch` 四类官方模块契约为自动化测试夹具。

### 2.4 UI/UX 复刻与窗口生命周期架构

- **复刻口径**：交互流程、页面结构、13 种画板布局、信息层级与氛围体验 1:1 对齐 Rex，所有图形图标与动效使用原创高清 SVG / Canvas 实现，不拷贝原 App 受版权保护的二进制资源。
- **三窗口体系与关闭策略**：
  - `main`（初始 `1360×880`，min `900×620`，可折叠双栏侧栏 `248px / 64px`）：关闭时若播放器正在可见播放则仅隐藏 `main`，否则走优雅退出销毁播放器并调用 `app.exit(0)`。
  - `settings`（初始 `1000×720`，6 分组 18 项设置页）：单例由 Rust 命令加互斥创建，关闭时销毁窗口并保留路由栈。
  - `player`（原生 `RexVideoHost` 宿主 + 透明 Owned 覆层，初始 `1120×700`）：常驻复用，关闭仅执行 `stop` + 隐藏（先藏覆层再藏宿主），应用退出时执行完整销毁。
- **设计系统**：严格对齐 Rex 的语义色板（浅色/深色）、主窗口与设置页玻璃毛玻璃浮层（播放器视频上方采用 `0.86–0.90` 半透明着色面板 + `1px` 高光描边）、连续圆角、`tabular-nums` 等宽数字、海报动态取色氛围（48×48 采样 + 对比度自适应遮罩）。
- **特色交互**：
  - 全部 **13 种 `BoardWidgetStyle`** 首页画板布局 + 可视化首页编辑器（增删、拖排、样式切换、显隐、导入导出）。
  - 影视详情页 Hero 动态取色 + **待看票根（Watchlist Ticket-Stub）** 弹出动效与撤销反馈。
  - 播放器 **左上角起播规格 HUD**（4K / DV / HDR10+ / Atmos / 编码徽标，单代次去重，仅在 `file-loaded` + `vo-configured` + `playback-restart` 首帧触发一次）、**像素恐龙起播缓冲动画**（Canvas 分层帧动画 + 可开关回退）、时间轴缩略图预览与片段跳过（片头/片尾自动与手动模式）、弹幕高帧率渲染层、可录制快捷键系统。

### 2.5 统一 App 内外网代理作用域与安全隔离边界

三端（Windows / Android Mobile / Android TV）共用 Rust 核心 `service_configs`（`service_kind = "reverse_proxy"`、`service_id = "proxy:<id>"`）与全局总开关 `proxy.enabled`，协议支持 `http://`、`https://`、`socks5://`、`socks5h://`（禁止内嵌凭据、query、fragment 与端口 `0`，推荐 `http://` 或 `socks5h://`；支持本机 `127.0.0.1` 与局域网代理）。

1. **双作用域划分（`boundCatalogIds` vs `applyToExternal`）**：
   - **`boundCatalogIds`（同源媒体库代理）**：仅作用于显式绑定的 Drivemby / Emby 实例 API 会话（`DrivembyRegistry` 为绑定目录构建独立代理客户端）。
   - **`applyToExternal`（全局唯一外网代理出口）**：当任意 `reverse_proxy` 保存 `applyToExternal: true` 时，后端在同一事务内自动将其他 `reverse_proxy` 的 `applyToExternal` 置为 `false` 并递增其 `rev`。在 `proxy.enabled = true` 且存在启用中的 `applyToExternal` 节点时，外网出口统一覆盖：外部图片（`rex-img://localhost/ext`）、Drivemby 图片 `302` 跳转、TMDB API、第三方片段跳过源（TheIntroDB / IntroDB / PublicMetaDB）及 RexScript 插件常规外网请求（`Widget.http.*` / `Widget.tmdb.get`）。
2. **严格直连隔离（永不接入用户代理）**：
   - 媒体直连 CDN / 视频流播放（Windows `libmpv`、Android `Media3` / `libmpv`）、RexScript 插件大流量视频流、`127.0.0.1` 本地 SMB 回环代理、App 自动更新器（FaynoSync / OSS）与匿名遥测始终保持直连隔离，确保高带宽媒体流与基础更新链路不受代理影响。
3. **`ProxyHostExemptDnsResolver` 与 Fail-Closed 安全原则**：
   - 启用代理时，仅对配置解析出的代理宿主地址通过 `ProxyHostExemptDnsResolver` 豁免本机/局域网连通限制，所有目标请求 URL 仍受严格 SSRF 与本机网卡枚举校验约束（Windows `GetAdaptersAddresses` / Android `libc::getifaddrs` 枚举失败即 Fail-Closed 拒绝）。
   - 当 `proxy.enabled` 与 `applyToExternal` 开启但代理 URL 无效、缺失或客户端构造失败时，执行 **Fail-Closed** 策略拒绝请求而不静默降级为直连；代理凭据仅存 `SecretStore` 恒不回显，跨源重定向严格剥离认证请求头。

---

## 3. 目录结构规划

```text
rex-windows/
├── docs/
│   ├── ARCHITECTURE.md
│   └── specs/
│       ├── 01-drivemby-and-sources.md
│       ├── 02-rexscript-runtime.md
│       └── 03-ui-ux-and-player.md
├── src/                          # React 19 + TS + Tailwind v4 前端
│   ├── app/                      # 路由、窗口入口 (main / settings / player)
│   ├── design-system/            # 色彩 Token、玻璃材质、徽标、动态取色、动效组件
│   ├── components/
│   │   ├── layout/               # AppShell、可定制 Sidebar、顶部工具栏
│   │   ├── board/                # 13 种 BoardWidgetStyle 卡片与首页编辑器
│   │   ├── detail/               # Hero、片源卡、分集、票根动效
│   │   └── player/               # 覆层控条、时间轴、起播HUD、像素恐龙、弹幕Canvas、侧边抽屉
│   ├── pages/                    # Home / Discover / Search / Watch / Library / Detail / Settings
│   ├── stores/                   # Zustand 状态管理
│   └── i18n/                     # zh-Hans / en 本地化
└── src-tauri/                    # Rust 后端
    ├── resources/                # libmpv-2.dll、cheerio.bundle.js、内置模块模板
    └── src/
        ├── main.rs / lib.rs      # Tauri 2 初始化、三窗口管理、Commands 注册
        ├── player/               # libmpv 动态绑定、Win32 HWND 同步、状态快照 Channel
        ├── drivemby/             # Emby Client、Agent Sync、dmb-tls-relay-v1 Tunnel
        ├── sources/              # baiduyun / pan115 / guangyapan / smb + Loopback Range Proxy
        ├── rexscript/            # rquickjs 引擎、Widget.* 桥、模块管理与分层缓存
        ├── skip/                 # 片段跳过引擎 (Manual/Emby/IntroDB/PublicMetaDB)
        └── storage/              # SQLite schema & migrations + Credential Manager
```

---

## 4. 分阶段实施路线图

| 阶段 | 状态 | 核心目标 | 关键交付与验收标准 |
|---|---|---|---|
| **Phase 0：工程骨架与高风险验证** | ✅ 已完成 | Tauri 2 初始化 + `libmpv` 透明覆层原型验证 | `pnpm tauri dev` 正常启动；三窗口框架就绪；`libmpv-2.dll` 动态加载成功，验证 D3D11 硬解、透明 WebView2 覆层、全屏、缩放与焦点无异常 |
| **Phase 1：数据层与 Drivemby 核心打通** | ✅ 已完成 | SQLite 持久化 + Drivemby Emby 全套接口 + SMB 回环代理 | 可登录 Drivemby，拉取 Views/Items/Seasons/Episodes/Resume/Watchlist/Favorites，调用 `PlaybackInfo` 直接播放百度/光鸭/115 云盘片源，SMB 本机共享匹配与 Range 拖动播放打通，播放进度双向同步 |
| **Phase 2：四大媒体源深化（115 原生 + SMB Agent + 光鸭中继）** | ⏸️ 暂缓（按需启用） | 补齐 115 扫码直连、SMB 目录扫描与 Agent 上报、光鸭 `dmb-tls-relay-v1` | 经 Drivemby 统一接入已可覆盖日常片库与直连播放，本阶段按后续需求随时启动 |
| **Phase 3：RexScript（v0.0.6）插件引擎** | ✅ 已完成 | `rquickjs` 运行时 + 完整 `Widget.*` 桥 + 模块管理 | 支持单 URL / 模块源 JSON / 本地 `.js` 导入；完整通过 `rex-tmdb`、`bangumi`、`danmu`、`nlsearch` 兼容夹具及 `stream` / `subtitle` / 真实 `libmpv` HLS 播放与 `sub-add` 挂载验证 |
| **Phase 4：1:1 UI/UX 主界面与设置页复刻** | ✅ 已完成 | 双栏侧栏 + 13 种首页布局 + 详情页 + 媒体库 + 18 页设置 | 13 种 `BoardWidgetStyle` 与可视化首页编辑器、可定制双栏侧栏与观影环境、发现/模块浏览/统一搜索与 AI 搜索、详情页动态取色与待看票根/演职员/人物页、追剧 6 子页、原始文件安全浏览、6 分组 18 设置页与敏感服务凭据隔离、中英双语与深浅主题及减弱动效全量对齐并经终审放行 |
| **Phase 5：1:1 播放器体验与打磨** | ✅ 已完成 | 起播 HUD + 像素恐龙动画 + 弹幕层 + 字幕/音轨/跳过/快捷键 | 左上角单代次起播规格 HUD、原创 32×32 分层 Canvas 像素恐龙加载动画、6 层时间轴（章节/片段/Trickplay 缩略图与降级）、高帧率弹幕 Canvas 与本地 XML/JSON 零 XXE 导入、5 源片段跳过引擎与手动编辑器、右侧 `320px`（窄窗转底部）7 大播放抽屉（含双图形字幕冲突拦截与音画调校）、8 项可录制快捷键与长按倍速、换源保位无损回退、受控 34 键白名单偏好写与 NSIS/MSI Windows 双安装包构建并经终审放行 |
