# Rex for Android & Android TV — 技术架构与实施规格书

本文档作为 Rex 跨平台扩展（**Android 手机/平板 + Android TV**）的单一事实源（SSOT），与 [系统总架构](../ARCHITECTURE.md)、[Drivemby 与四大媒体源](./01-drivemby-and-sources.md)、[RexScript 运行时](./02-rexscript-runtime.md)、[UI/UX 与播放器规格](./03-ui-ux-and-player.md) 保持一致。

---

## 1. 核心技术决策（已与用户确认）

1. **共享 Rust 核心 + 原生 Kotlin / Jetpack Compose UI**：
   - 将现有 `src-tauri/src` 中平台无关的业务逻辑抽离为 Cargo Workspace 共享库 **`crates/rex-core`**，Windows 端 `src-tauri` 与 Android 端 **`crates/rex-ffi`**（UniFFI）共同依赖 `rex-core`。
   - Android 端使用 **Kotlin + Jetpack Compose**（Mobile 采用 Material 3 自适应布局，TV 采用 `androidx.tv:tv-material` 10-foot D-Pad 原生焦点框架），避免低内存电视盒子上的 WebView 内存开销与遥控器焦点失控问题。
2. **双播放器内核同时落地（运行时可切换）**：
   - 定义统一播放引擎抽象 **`RexPlayerEngine`**，同步落地两套真实内核：
     - **AndroidX Media3 (`ExoPlayer`)**：默认推荐用于 Android TV 杜比视界 / HDR10+ / 音频直通（TrueHD/DTS-HD/Atmos IEC61937）/ 自动帧率（AFR）/ 低功耗硬解与 MediaSession/PiP。
     - **`libmpv`（JNI + `SurfaceView`）**：与 Windows 端 1:1 对齐，支持完整 `libass` ASS/SSA 特效字幕、双字幕、自定义 GLSL 着色器（Anime4K/CAS）、文件级 HTTP 请求头与任意冷门封装格式。
   - 用户可在「设置 → 播放 / 音画」中设置默认内核（`auto` / `media3` / `libmpv`），并在播放器内即时热切换引擎（保持播放进度、源与字幕/音轨匹配，失败时无损回退）。
3. **独立构建风味（Mobile APK 与 Android TV APK 分别打包）**：
   - 采用单一多模块 Android Gradle 工程（`android/`），通过 `productFlavors` 拆分为 **`mobile`** 与 **`tv`** 两个独立构建风味：
     - `mobile`：`applicationId = "com.rex.android"`，适配手机与平板触控/横竖屏/画中画（PiP），`android.software.leanback` 非必需。
     - `tv`：`applicationId = "com.rex.android.tv"`（或同签名独立风味后缀 `.tv`，支持同设备或跨设备独立分发），声明 `android.hardware.touchscreen required="false"`、`android.software.leanback required="true"`、`LEANBACK_LAUNCHER` 入口与 `320×180` TV Banner，全链路 D-Pad 遥控器焦点优先。

---

## 2. 仓库与 Cargo Workspace 分层架构

```text
rex-windows/
├── Cargo.toml                        # Cargo Workspace 根配置
├── crates/
│   ├── rex-core/                     # 100% 平台无关的共享 Rust 业务核心
│   │   ├── resources/cheerio.bundle.js
│   │   └── src/
│   │       ├── error.rs              # AppError, AppResult, Ticks, Bytes, loose_serde
│   │       ├── events.rs             # EventSink trait + CoreEvent 枚举（替代直接依赖 tauri::AppHandle）
│   │       ├── storage/              # SQLite (rusqlite bundled), migrations, settings, playback, SecretStore(PlatformSecretBackend)
│   │       ├── drivemby/             # Emby Client, Registry, ImageProxy, SyncOutboxWorker, Models
│   │       ├── rexscript/            # rquickjs VM, Widget.* 桥, Cheerio IIFE, Archive, Manager, Media
│   │       ├── sources/              # SmbUrl 严格解析, LoopbackProxy (Range/Subtitle), RawFiles 安全校验
│   │       ├── skip/                 # 5 源片段跳过聚合引擎 (Manual/Emby/IntroDB/TheIntroDB/PublicMetaDB)
│   │       └── workspace/            # Environments, 13 种 Board 配置, ServiceConfig, Watch/History/Backup, Cache
│   └── rex-ffi/                      # Android UniFFI 绑定层 (cdylib: librex_ffi.so)
│       ├── Cargo.toml                # uniffi + tokio runtime + rex-core (rustls-tls)
│       └── src/
│           ├── lib.rs                # RexCoreClient UniFFI Object + async methods + JSON/Typed DTOs
│           ├── callbacks.rs          # AndroidSecretBridge, RexEventListener, AndroidSmbBridge
│           └── image_bridge.rs       # 供 Coil Custom Fetcher 调用的 rex-img 代理字节读取接口
├── src-tauri/                        # Windows 桌面端（依赖 rex-core，保留全部现有 Tauri Commands 与 Win32+libmpv）
├── src/                              # Windows 桌面端 React 19 前端（零破坏）
├── android/                          # Android & Android TV 多模块 Gradle 工程
│   ├── settings.gradle.kts
│   ├── build.gradle.kts
│   ├── gradle/libs.versions.toml
│   ├── app/                          # 应用壳模块（定义 mobile / tv productFlavors、DI、导航入口）
│   │   ├── src/main/                 # 共享 Application、Coil ImageLoader、Service 绑定
│   │   ├── src/mobile/               # MobileActivity、MobileNavHost、AndroidManifest.xml (触控/PiP)
│   │   └── src/tv/                   # TvActivity、TvNavHost、AndroidManifest.xml (Leanback/Banner)
│   ├── core/
│   │   ├── model/                    # 共享 Kotlin 领域模型（与 rex-core 契约严格对齐）
│   │   ├── native/                   # UniFFI 生成代码、librex_ffi.so (jniLibs)、AndroidKeystoreSecretBridge、RexCoreRepository
│   │   ├── designsystem/             # Rex 色彩 Token、排版、连续圆角、动态海报取色、原创 Vector 图标、像素恐龙资产
│   │   ├── network/                  # Coil RexImgFetcher (rex-img:// 路由)、Android SMB Loopback Proxy (smbj)
│   │   └── player/                   # RexPlayerEngine 抽象 + Media3Engine + LibmpvEngine(JNI) + Danmu/Skip/HUD/Dino
│   └── feature/
│       ├── shared/                   # ViewModels（Home/Discover/Search/Detail/Library/Watching/Settings/Player）与 UiState
│       ├── mobile/                   # Mobile Compose UI（Material 3 + 13 种画板 + 详情票根 + 6 组设置 + 触控播放器）
│       └── tv/                       # TV Compose UI（androidx.tv + 10-foot 抽屉 + 13 种画板 TV 适配 + 遥控器播放器）
└── scripts/
    └── build-android-rust.ps1        # 一键交叉编译 librex_ffi.so 并生成 UniFFI Kotlin 绑定
```

---

## 3. 关键跨平台架构边界设计

### 3.1 `rex-core` 抽离与零回归约束（锁定评审 P0-1 ~ P0-4）

1. **薄适配层模式（Thin Tauri Adapter）保障零回归**：
   - `rex-core` **禁止**依赖 `tauri` 或 `windows` crate（`SecretStore` 的 Win32 CredMan+DPAPI 后端留在 `src-tauri` 并通过 `PlatformSecretBackend` trait 注入，Windows 默认装配原实现，零行为变更）。
   - `src-tauri/src/` 中被 `workspace/tests.rs` `include_str!` 静态审计的 17 个文件与 `build.rs` 注释锚点**全部保留在原路径**，保留 `#[tauri::command]` 签名与 `require_window_label` 守卫，内部委托 `rex_core::*`，确保 `checked == 98` 与全部 Windows 单测 100% 通过。
   - 根 `Cargo.toml` 强制 `resolver = "2"`、`members = ["crates/rex-core", "crates/rex-ffi", "src-tauri"]`、`default-members = ["crates/rex-core", "src-tauri"]`，并将原 `src-tauri/Cargo.lock` 迁移至根路径保持依赖锁不漂移。
   - **当前工作树保护**：抽离以当前工作树（含现有 24 个未提交修改）为唯一基线，严禁从 `HEAD` 拷贝或回退任何未提交改动。
   - **7 处隐藏耦合下沉**：将 `validate_header_pair`/`sanitize_log_message`、`parse_rex_img_route`/`sanitize_image_content_type`、`skip` 5 源网络查询与 `skip_provider_cache`、`ClientIdentity` 注入、`SyncOutboxWorker` 的 `tokio::spawn`、`AboutInfo` 平台结构及 `rexscript/net.rs` Android `libc::getifaddrs` fail-closed 网卡枚举统一收拢至 `rex-core`。
   - **目录分离**：`Db` 新增 `open_with_dirs(data_dir, cache_dir)`（保留 `open_in_dir(dir)` 供 Windows 零回归），Android 将 `rex.db` 落盘 `filesDir`、`cache.db` 与图片/字幕缓存落盘 `cacheDir`。
2. **TLS 与网络层 Android 兼容（`reqwest 0.13.5` 锁定方案 B）**：
   - `rex-core` 通过 Cargo features 切换 `reqwest 0.13.5` TLS 后端：
     - `tls-native`（Windows `src-tauri` 默认启用）：保留 `native-tls`（兼容 Windows 系统证书库与企业代理）。
     - `tls-rustls`（Android `rex-ffi` 默认启用）：使用 `reqwest` 的 **`rustls-no-provider`** + **`rustls` (`ring`)** + **`webpki-roots`**（`ClientBuilder::tls_certs_only(...)`），进程启动一次性安装 `rustls::crypto::ring::default_provider().install_default()`，彻底规避 `aws-lc-sys` 交叉编译依赖与 `rustls-platform-verifier` 未初始化 JNI 崩溃风险（局限：不支持系统私有自签 CA，局域网 HTTP 源走 `allow_http`）。
   - `ClientBuilder` 使用显式后端分支，防止 `--all-features` 特性冲突。
3. **内置资源、C 依赖与 16 KB 页对齐**：
   - `cheerio.bundle.js` 通过 `include_str!` 编译进 `rex-core`，Android 端无需额外打包 JS 资源即可 100% 运行 RexScript `Widget.html.load`。
   - `rusqlite`（`bundled`）使用预编译绑定由 NDK `clang` 直接交叉编译；`rquickjs =0.14.0` 无 Android 预生成绑定，仅对 `[target.'cfg(target_os = "android")'.dependencies]` 开启 `bindgen` 特性，并配合 `cargo-ndk --platform 26` + 宿主 `LIBCLANG_PATH` + `BINDGEN_EXTRA_CLANG_ARGS_<target>` 指向 NDK sysroot 与目标三元组。
   - 全量 Android `.so` 链接时强制附加 `-C link-arg=-Wl,-z,max-page-size=16384`，满足 Android 15 (API 35) 16 KB 页对齐要求。

### 3.2 UniFFI 边界与凭据安全（锁定评审 P0-5 ~ P0-7）

1. **UniFFI 接口设计（`crates/rex-ffi`）**：
   - 使用 `uniffi`（v0.28+ proc-macro 模式）导出单例对象 `RexCoreHandle` 与结构化错误 `RexFfiError::App { code, message, retryable, details_json }`：
     - 初始化接收 `dataDir`、`cacheDir`、`deviceId`、`deviceName`、`clientPlatform`（`"android-mobile"` / `"android-tv"`）、`secretBridge: AndroidSecretBridge`、`eventListener: RexEventListener`。
     - 内部持有受控有界 `tokio::runtime::Runtime`（`2..=4` worker），**所有导出 `async fn` 统一经 `self.runtime.spawn(...)` 转发执行并捕获 `JoinError`**（避免 UniFFI 默认 `futures` 执行器无 Tokio reactor 导致 Panic）；提供显式 `shutdown()` 顺序停机避免 `Drop` Panic。
     - `AndroidSecretBridge` 通过 `spawn_blocking` 调用且严禁持 Rust 锁跨 FFI；`RexEventListener` 严格 fire-and-forget（`tryEmit` + `runCatching`）。
     - 64 位 `Ticks` / `Bytes` 跨边界保持严格十进制字符串序列化，大 JSON 反序列化放 `Dispatchers.Default`。
2. **Android Keystore `SecretStore` 后端**：
   - Kotlin 侧 `AndroidKeystoreSecretBridge` 实现 `PlatformSecretBackend` 回调接口：
     - 使用 Android Keystore 生成不可导出的 `AES-256-GCM` 主密钥（`KeyGenParameterSpec`, `PURPOSE_ENCRYPT | PURPOSE_DECRYPT`, `BLOCK_MODE_GCM`, `PADDING_NONE`, `setRandomizedEncryptionRequired(true)`）。**严禁**设置 `setUserAuthenticationRequired(true)` 或 `setUnlockedDeviceRequired(true)`（兼容无锁屏 Android TV）。API 28+ 优先尝试 StrongBox 并捕获异常自动回退 TEE。
     - 密文格式 `[ver=0x02][iv_len=12][iv:12][ciphertext+tag]`，**AAD 绑定 `ver + target_name`**，直接持久化在 `rex.db::secret_blobs`（由 `rex-core` 统一管理与启动孤儿 GC）。
     - Manifest 强制 `android:allowBackup="false"` 及 API 31+ `dataExtractionRules` 排除 DB，防止密钥不可迁移造成全量解密失败；不可用时严格零明文落盘。

### 3.3 图片加载与 SMB 媒体源（锁定评审 P0-6、P0-8）

1. **`rex-img://` 零拷贝路径交付**：
   - 禁止跨 UniFFI 传输大图 `Vec<u8>`（避免 TV 盒 3 份拷贝引发 OOM）。`RexCoreHandle.fetchRexImgFile(uri)` 将图片经 `DrivembyImageProxy`（补齐 `cache_key` single-flight 去重与 `Semaphore(8)` 限流）原子写盘（`tmp -> rename`）至 `cacheDir/image-cache/`，**仅返回只读路径 `{ filePath, contentType, isImmutable }`**。
   - Android 端 Coil 3 自定义 `Fetcher` 直接以 `ImageSource(file)` 流式下采样解码，并对 `rex-img://` 禁用 Coil 二次磁盘缓存。
2. **Android SMB 回环代理与 Cleartext 防线**：
   - `smb://` 解析、共享匹配与同目录字幕规则 **100% 复用 `rex-core::sources::smb`**（禁止 Kotlin 重写解析器）。
   - Android 端在 `:core:network` 使用纯 JVM `com.hierynomus:smbj`（禁 SMBv1、关 DFS、拦 `FILE_ATTRIBUTE_REPARSE_POINT`、`15s/20s` 超时、空闲 60s 释放、`TransportException` 即时驱逐）配合 `127.0.0.1` 回环 HTTP Range 代理（1:1 复刻 `sources/proxy.rs`：256-bit 随机 Token、`Host` 精确匹配、拒 `Origin`/`Sec-Fetch-Site`、无 CORS、RFC 9110 Range、单租约 ≤8 并发、短读断连）。
   - `network_security_config.xml` 保持全局 `cleartextTrafficPermitted="false"`，**仅显式放行 `127.0.0.1`**。

### 3.4 双引擎播放器架构（`:core:player`，锁定评审 P0-9、P0-10、P1-1）

```mermaid
flowchart TB
    UI["Player UI (Mobile Touch / TV D-Pad)\nHUD / PixelDino / Timeline / Danmu / Skip / Drawers"]
    Coord["AndroidPlaybackCoordinator\n会话管理 · 代次号(generation) · 进度同步 · 换源/切集 · 串行引擎热切"]
    Iface["RexPlayerEngine (统一接口)\nload / play / pause / seek / rate / tracks / delays / subStyle / videoTuning / stateFlow"]
    M3["Media3Engine (ExoPlayer)\nOkHttp手动重定向去头 · 实测HDR/DV/直通/AFR · MediaSession"]
    MPV["LibmpvEngine (JNI + SurfaceView)\nJNI_OnLoad JavaVM · vo=gpu · hwdec=mediacodec-copy · 同步surfaceDestroyed"]

    UI <--> Coord
    Coord --> Iface
    Iface --> M3
    Iface --> MPV
```

1. **统一接口、请求头隔离与真实能力探测**：
   - 暴露低频 `StateFlow<PlayerSnapshot>` 与高频 `StateFlow<PlaybackTick>`（≤12Hz），全命令携带单调 `generation: Long`。
   - **Media3 跨源去头（P0-10）**：禁用 `DefaultHttpDataSource` 跨源漏头，改用单次会话独立的 `OkHttpDataSource` + 自定义手动重定向拦截器（`followRedirects(false)`，最多 5 跳），跨源按安全头白名单剥离 `Authorization`/`Cookie`/`X-Emby-Token`、禁凭据 HTTPS→HTTP 降级并拦私有/回环跳转；高敏插件流统一经 `PluginMediaProxy`。
   - **libmpv 原生安全（P0-9）**：`JNI_OnLoad` 调用 `av_jni_set_java_vm` 激活硬解，默认 `vo=gpu` + `hwdec=mediacodec-copy,mediacodec` + `ao=audiotrack,opensles`；4 参数 `loadfile` 文件级 `http-header-fields-append` 隔离；`surfaceDestroyed` 必须同步置 `vo=null` + `wid=0` 返回后再 `DeleteGlobalRef`。若设备缺失 `libmpv.so` 或初始化失败，优雅降级并自动切换至 `Media3Engine`。
   - **真实能力探测（P1-1）**：禁止静态写死支持 DV/直通/AFR，动态由 `Display.hdrCapabilities`、`MediaCodecList`、`AudioCapabilitiesReceiver`（监听 HDMI 热插拔）及 API 30+ `Surface.setFrameRate`（`off / seamless / always`，默认 `seamless`）实测上报。
2. **串行热切换引擎状态机（P0-9）**：
   - `gen++` → 旧引擎完整 `stop + clearVideoSurface + release`（libmpv 同步 `vo=null + wid=0`，附 3s 看门狗）→ Compose 通过 `key(engineKind, switchEpoch)` **重建全新 `SurfaceView`** → 等待 `surfaceCreated` 后再在新引擎执行 `load(startPosition = savedPos)` → 恢复倍速与音轨/字幕偏好；10s 未出首帧单次回退原引擎并防止乒乓循环。
3. **播放器特色体验 1:1 对齐**：
   - **起播规格 HUD**（单代次首帧触发一次）、**32×32 像素恐龙 Canvas 加载**（延迟 300ms、支持开关与减弱动效）、**高帧率弹幕 Canvas**、**5 源片段跳过**（100% 复用 `rex-core::skip`）与 **10s/暂停/停止双向进度同步**。

---

## 4. Mobile 与 Android TV 独立构建风味规格

| 维度 | `mobile` 风味 | `tv` 风味 |
|---|---|---|
| Application ID | `com.rex.android` | `com.rex.android.tv` |
| Min / Target SDK | API 26 (Android 8.0) / API 35 | API 26 (Android 8.0) / API 35 |
| Launcher Intent | `CATEGORY_LAUNCHER` | `CATEGORY_LEANBACK_LAUNCHER` (+ `CATEGORY_LAUNCHER` debug 方便调试) |
| 硬件声明 | 默认触控 | `android.hardware.touchscreen` `required="false"`，`android.software.leanback` `required="true"` |
| 默认播放器内核 | `auto`（常规优先 Media3，检测到 ASS/双字幕可一键切 libmpv） | `auto`（TV 默认 Media3 启用 HDR/DV/AFR/直通，可切 libmpv） |
| 导航框架 | Phone: 底部导航栏 + 侧滑环境切换；Tablet: 自适应 NavigationRail | TV `NavigationDrawer` 左侧焦点展开抽屉，全局 D-Pad 焦点树与焦点记忆 |
| 交互特性 | 触控手势（左亮度/右音量/横滑进度/长按2×）、横竖屏切换、画中画 PiP、系统媒体通知 | 遥控器按键映射（D-Pad/OK/Back/Menu/Media Keys）、10-foot 安全区（48dp/27dp）、焦点放大与高亮描边 |

---

## 5. 分阶段实施里程碑

- **Phase A0（架构评审、UI/UX 规格与工具链就绪）**：完成架构评审与 Android/TV UI/UX 设计规格；补齐本地 Android SDK（`cmdline-tools`, `platforms;android-35`, `build-tools;35.0.0`, `ndk`）并验证 NDK 环境。
- **Phase A1（Cargo Workspace 抽离与 UniFFI 核心）**：拆分 `crates/rex-core` 与 `crates/rex-ffi`，保证 Windows `cargo test` + `pnpm test` + `pnpm build` 100% 通过，并完成 `aarch64-linux-android` 与 `x86_64-linux-android` 交叉编译与 UniFFI Kotlin 绑定生成。
- **Phase A2（Android 多模块骨架与核心数据层）**：建立 `android/` Gradle 工程（`mobile` / `tv` 双风味）、接入 `librex_ffi.so`、Android Keystore `SecretBridge`、Coil `RexImgFetcher`、Android SMB Loopback Proxy，跑通基础单测与双风味 APK 构建。
- **Phase A3（双引擎播放器落地）**：实现 `:core:player`（`Media3Engine` + `LibmpvEngine` JNI 桥 + 引擎热切换 + 起播 HUD + 像素恐龙 + 弹幕 Canvas + 5 源跳过 + 时间轴与 Trickplay）。
- **Phase A4（Mobile 完整 UI）**：落地全部 13 种首页画板与编辑器、发现/模块/搜索、影视详情与待看票根动效、追剧/资源库/原始文件、6 分组设置与触控播放器。
- **Phase A5（Android TV 完整 UI）**：落地 Leanback 抽屉导航、13 种画板 TV 焦点适配、10-foot 影视详情、TV 搜索与设置、遥控器 OSD/抽屉播放器。
- **Phase A6（全链路测试、排错与终审）**：Windows 与 Android 双端回归验证（`cargo test`、`pnpm test`、`./gradlew testMobileDebugUnitTest testTvDebugUnitTest assembleMobileDebug assembleTvDebug`），并通过代码审查子代理终审放行。
