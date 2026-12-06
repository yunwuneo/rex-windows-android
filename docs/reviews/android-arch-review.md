# Rex for Android & Android TV — 编码前深度架构与安全边界评审报告

**评审结论：有条件通过（Conditional Approve / 附硬性 P0 放行门槛）。**

[04-android-and-tv.md](../specs/04-android-and-tv.md) 所确立的总体路线（「Cargo Workspace 共享 `rex-core` + UniFFI 绑定 + 原生 Kotlin/Jetpack Compose UI + Media3/libmpv 双播放内核 + `mobile`/`tv` 双风味独立打包」）方向正确、与 [ARCHITECTURE.md](../ARCHITECTURE.md) 的规格驱动及最小权限理念一致。

但经逐文件对照现有代码库（`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`、`src-tauri/build.rs`、`src-tauri/tauri.conf.json`、`src-tauri/src/**`、本地 Cargo 依赖缓存与宿主构建环境）进行实测取证后，发现 **10 项 P0 级硬阻塞风险**（含规格书与 `reqwest 0.13.5` 真实特性名冲突、`rquickjs-sys 0.14.0` 缺失 Android 预生成绑定、Android 9+ 回环明文拦截、`rustls-platform-verifier` Android JNI 初始化崩溃、Coil 经 FFI 传大图引发电视盒子 OOM、Media3 跨源重定向漏头、`libmpv` `JNI_OnLoad` / `surfaceDestroyed` 原生崩毁、Android Auto Backup 破坏 Keystore 密文及现有 `workspace/tests.rs` 静态审计回归风险）。

**硬性纪律**：在 Phase A1 编码启动前，必须将本报告 **§0 所列 P0-1 ~ P0-10（A0-B1 ~ A0-B10）** 全部回写锁定进规格书/实施清单；本评审为严格只读审查，未修改任何源代码文件。

---

## 0. 评审结论总览与 P0 / P1 / P2 风险矩阵

### 0.1 P0 级硬阻塞项（开工前必须定案，缺一不可放行）

| 编号 | 领域 | 阻塞问题（实测证据） | 强制护栏（Go/No-Go 门槛） |
|---|---|---|---|
| **P0-1** | Workspace 抽离 & 零回归 | [workspace/tests.rs:1648-1834](../../src-tauri/src/workspace/tests.rs#L1648-L1834) 以 `include_str!` 硬编码审计 **17 个 `src-tauri/src/*.rs` 源码文件**、`build.rs` 注释锚点及 4 份 `capabilities/*.json`（硬断言 `checked == 98`）；[rexscript/tests.rs:142](../../src-tauri/src/rexscript/tests.rs#L142) 调用 `tauri::generate_context!()`。直接搬移文件会瞬间破坏全部静态安全测试。 | 采用**薄适配层模式（Thin Tauri Adapter）**：17 个 `src-tauri/src/` 文件原路径保留，保留全部 `#[tauri::command]` 函数签名与 `require_window_label(...)` 守卫，内部委托 `rex_core::*`；根 `Cargo.toml` 强制 `resolver = "2"`、`default-members = ["crates/rex-core", "src-tauri"]`；迁移锁定 `Cargo.lock` 至仓库根。 |
| **P0-2** | `reqwest 0.13.5` TLS 实测冲突与 Android 运行时崩溃 | 规格书 §2/§3.1 指定的 `rustls-tls` 在本地锁定的 **`reqwest 0.13.5` 中已不存在**（会直接编译失败）；默认 `rustls` 特性拉取 `aws-lc-sys 0.47.0`（Windows 交叉编译需宿主未安装的 `cmake`/`nasm`/`perl`）；且 `reqwest 0.13.5` (`async_impl/client.rs:759`) 默认走 `rustls_platform_verifier::Verifier::new`，在 Android 上**未经 JNI 初始化必崩**。 | Android 改用 `reqwest` **`rustls-no-provider`** + **`rustls` (`ring`)**，启动时安装 `rustls::crypto::ring::default_provider().install_default()`；并二选一明确锁定证书校验器：**方案 A（推荐）** 引入 `rustls-platform-verifier` Android Maven 组件并在首次网络前调用 `init_hosted(&mut env, app_context)`；或 **方案 B（零 JNI）** 显式以 `webpki-roots` + `tls_certs_only` 接管。 |
| **P0-3** | `rquickjs 0.14.0` 缺失 Android 预生成绑定 | 实测 Cargo 缓存 `rquickjs-sys-0.14.0/src/bindings/` 仅含 Linux glibc/musl/macOS/Windows/WASM，**无任何 `*-linux-android.rs`**。不启用 `bindgen` 必然在 `build.rs` 直接 `panic`。 | 仅对 `[target.'cfg(target_os = "android")'.dependencies]` 开启 `rquickjs` 的 `bindgen` 特性（Windows 保持关闭）；构建脚本锁定 `cargo-ndk --platform 26` + 宿主 `LIBCLANG_PATH` + 每目标 `BINDGEN_EXTRA_CLANG_ARGS_<target>` 指向 NDK sysroot 与目标三元组；全量 `.so` 附加 `-Wl,-z,max-page-size=16384`（API 35 16 KB 页对齐）。 |
| **P0-4** | 工作区 24 个未提交修改保护 & 隐藏跨模块耦合 | 当前工作树含 **24 个未提交修改**（含 `media_client.rs`、`db.rs`、`rexscript/*`、`player/*` 共 9 个 Rust 核心文件）+ 2 个未追踪文件；另查出 **7 处隐藏耦合**（如 `skip` 第三方拉取在 `player/coordinator/segments.rs`、`drivemby` 硬编码 `"Rex for Windows"`/`WindowsPC`、`SyncOutboxWorker::start` 直接调 `tauri::async_runtime::spawn`）。 | 抽离**必须以当前工作树（含全部 24 处修改）为唯一基线**，严禁 `git checkout`/`reset` 或从 `HEAD` 拷贝；抽离前逐项解耦 §1.4 所列 7 处跨模块依赖（含下沉 `parse_rex_img_route`、`sanitize_log_message`、`validate_header_pair`、`skip` 5 源网络层、注入 `ClientIdentity`）。 |
| **P0-5** | UniFFI Async Tokio 上下文 Panic 与回调死锁 | UniFFI `async fn` 默认使用 `futures` 执行器，不会自动进入自建 `tokio::runtime::Runtime`，直接 `.await` `reqwest`/`tokio` 会触发 **`no reactor running` Panic**；在 `Drop` 中直接关闭 Runtime 或持锁回调 Kotlin Foreign Interface 易引发死锁/Abort。 | 所有导出 `async fn` 经 `self.runtime.spawn(...)` 转发至受控有界 Tokio Runtime（`2..=4` worker，处理 `JoinError` 防 Panic 越界）或绑定 `#[uniffi::export(async_runtime = "tokio")]`；`AndroidSecretBridge` 经 `spawn_blocking` 调用且严禁持 Rust 锁跨 FFI；`RexEventListener` 必须 fire-and-forget + `tryEmit` + `runCatching`；暴露显式 `shutdown()` 顺序停机。 |
| **P0-6** | `rex-img://` Coil 3 经 FFI 传大图 OOM 与双份缓存 | `DrivembyImageProxy` 单图上限 16 MiB；若经 UniFFI 返回 `Vec<u8>`，每张图产生 **3 份完整内存拷贝**（Rust → RustBuffer → JVM `ByteArray`），TV 盒子海报墙极易 OOM；且当前代理缺少 single-flight 去重与并发限流。 | `image_bridge` 改为**原子落盘（`tmp -> rename`）+ 仅跨 FFI 返回本地只读路径 `{ filePath, contentType, isImmutable }`**，Coil 3 用 `ImageSource(file)` 流式下采样解码并**禁用 Coil 自身 `diskCachePolicy`**；`rex-core` 补齐按 `cache_key` 的 single-flight 去重与 `Semaphore(8)` 并发上限；`Db` 分离 `data_dir` 与 `cache_dir`。 |
| **P0-7** | Android Keystore：TV 无锁屏红线 & Auto Backup 破坏密文 | Android TV 普遍无 PIN/锁屏，误设 `setUserAuthenticationRequired(true)` 或 `setUnlockedDeviceRequired(true)` 会导致全部凭据读写失败；Android 默认 `allowBackup="true"` 会把 `rex.db::secret_blobs` 备份至新设备而硬件密钥无法迁移，导致全量 `AEADBadTagException`。 | 严禁设置用户认证/解锁要求；StrongBox 仅 API 28+ 尝试并捕获 `StrongBoxUnavailableException`/`ProviderException` 自动回退 TEE；密文格式 `[ver=0x02][iv_len=12][iv:12][ct+tag]` + **AAD 绑定 `ver + target_name`** + `setRandomizedEncryptionRequired(true)`；Manifest 强制 `android:allowBackup="false"` 及 API 31+ `dataExtractionRules` 排除 DB；降级绝不写明文。 |
| **P0-8** | Android SMB 回环代理 Cleartext 拦截与符号链接/CSRF 防线 | Target SDK 35 (Android 9+) 默认拦截 `http://127.0.0.1`，Media3 播放本地代理会直接报 `CleartextNotPermittedException`；若 Kotlin 另写 `smb://` 解析或忽略 `smbj` 重解析点/DFS，会造成路径穿越、软链逃逸与 NTLM 凭据泄露。 | `network_security_config.xml` 保持全局 `cleartextTrafficPermitted="false"`，**仅放行 `127.0.0.1`**；URL 解析/Share 匹配/同目录字幕规则 100% 复用 `rex-core::sources::smb`；Kotlin 回环代理 1:1 复刻 `sources/proxy.rs`（256-bit Token、`Host` 精确匹配、拒 `Origin`/`Sec-Fetch-Site`、无 CORS、单租约≤8 连接、短读即断）；`smbj` 禁 SMBv1、关 DFS、拦截 `FILE_ATTRIBUTE_REPARSE_POINT`。 |
| **P0-9** | 双播放器热切 Surface 冲突、`libmpv` `JNI_OnLoad` 与 `surfaceDestroyed` Native Crash | 低端 TV 盒通常仅 1 路 4K60 MediaCodec 实例，且单个 `Surface` 不可同时被 MediaCodec 与 EGL 绑定；`libmpv` 若未在 `JNI_OnLoad` 调用 `av_jni_set_java_vm` 则硬解静默退化为软解；`surfaceDestroyed` 若异步解绑 `wid` 或提前 `DeleteGlobalRef` 会立即 `SIGSEGV`。 | 热切强制串行状态机：`gen++` → 旧引擎完整 `stop + clearVideoSurface + release` / 同步 `vo=null + wid=0`（3s 看门狗）→ Compose `key(engineKind, switchEpoch)` **重建全新 `SurfaceView`** → `surfaceCreated` 后再 `load` → 失败单次回退防乒乓；`libmpv` 默认 `vo=gpu`（非写死 `gpu-next`）+ `hwdec=mediacodec-copy,mediacodec` + `JNI_OnLoad` 注册 `JavaVM` + `surfaceDestroyed` 同步置空 `wid=0` 后才释放 `GlobalRef`。 |
| **P0-10** | Media3 跨源重定向 HTTP 头泄露 & SSRF | Media3 `DefaultHttpDataSource` 跟随跨源重定向时会把 `Authorization`/`Cookie`/`X-Emby-Token` 转发给第三方域名，且不拦私有/回环 IP 重定向。 | Media3 改用 `OkHttpDataSource` + 自定义手动重定向拦截器（`followRedirects(false)`，最多 5 跳）：跨源严格按 `CROSS_ORIGIN_SAFE_HEADERS` 白名单剥离凭据头、禁凭据 HTTPS→HTTP 降级、拦私有/回环/link-local 目标；每次 `load` 独立 `DataSource.Factory`；高敏插件流统一经 `rex-core::rexscript::media::PluginMediaProxy`。 |

### 0.2 P1 级高风险护栏（实现阶段必须落实并由单测/走查验收）

| 编号 | 领域 | 风险点 | 强制实现要求 |
|---|---|---|---|
| **P1-1** | 能力探测真实性 | 规格书 §3.4 将 Media3 的 `supportsDolbyVisionDirect`/`supportsAudioPassthrough`/`supportsAutoFrameRate` 写成静态 `true`，违背“实测上报”原则。 | 动态结合 `Display.hdrCapabilities`、`MediaCodecList`、`AudioCapabilitiesReceiver`（监听 HDMI 热插拔）及 API 30+ `Surface.setFrameRate` 能力实测上报；AFR 提供 `off / seamless / always` 开关，默认 `seamless` 防非无缝黑屏。 |
| **P1-2** | 64 位精度 & `AppError` 透传 | JSON 经浮点反序列化会丢失 `> 2^53` 的 `Ticks`/`Bytes` 精度；错误字符串化会破坏 `passwordInvalid`/`shareMissing`/`storage.conflict` 等分支逻辑。 | 导出结构化 `RexFfiError::App { code, message, retryable, details_json }`；Kotlin 采用严格十进制字符串 `Ticks`/`Bytes` 序列化器（拒浮点与科学计数法）；大 JSON 反序列化强制切 `Dispatchers.Default`。 |
| **P1-3** | `rexscript/net.rs` Android SSRF 本地网卡防线 | [rexscript/net.rs:198-219](../../src-tauri/src/rexscript/net.rs#L198-L219) 非 Windows 分支仅做 3 个 UDP 路由探测，会漏检 Android 副网卡（Wi-Fi+蜂窝/热点/VPN），违背 fail-closed 要求。 | 在 `#[cfg(target_os = "android")]` 使用 `libc::getifaddrs` 完整枚举全部单播 IPv4/IPv6 并与 Windows 一致地 **fail-closed**。 |
| **P1-4** | `ALLOWED_SETTING_KEYS` 跨平台演进 | [storage/mod.rs:18-167](../../src-tauri/src/storage/mod.rs#L18-L167) 尚无 `player.engine`/`player.autoFrameRate`/`audio.passthrough`，且 `player.hwdec` 与 `audio.engine` 枚举强绑定 Windows（`d3d11va`/`wasapi`）。 | 明确增量白名单键与默认值（如 `player.androidEngine`、`player.autoFrameRate`、`audio.passthrough`），扩展 `player.hwdec`/`audio.engine` 校验同时保证 Windows `PLAYER_WRITABLE_SETTING_KEYS` 最小权限与 `workspace/tests.rs` 全绿。 |
| **P1-5** | `mobile` / `tv` Manifest、SAF 与 ABI 隔离 | TV 端误引入隐式硬件需求会被商店过滤；未声明 `configChanges` 旋转/插拔遥控器会重建 Activity 炸毁播放器；`mobile` 与 `tv` 源码若混打进通用 APK 且含 `x86_64` 会令安装包超 100 MB。 | 零存储权限（全量用 SAF，TV 优雅探测 `DocumentsUI` 缺失）；`tvRelease` 仅保留 `LEANBACK_LAUNCHER`（`CATEGORY_LAUNCHER` 仅限 `tvDebug`）；`:feature:mobile`/`:feature:tv` 严格分风味依赖；Release 启用 ABI Split 剔除 `x86_64`；补齐 R8/ProGuard keep 规则。 |
| **P1-6** | `smbj` 连接池、会话泄漏与 `authMode="system"` | 家用 NAS（群晖/极空间）限制单 IP SMB 会话数；半死连接复用会令播放器卡死；Android 无 Windows 域登录态。 | 配置 `timeout=15s`/`soTimeout=20s`、空闲 60s 关闭 `Connection`/`Session`、`TransportException` 立即驱逐连接、并发 Range 独立偏移读取 + `Semaphore(8)`；`authMode="system"` 在 Android 上显式映射为匿名/提示补充凭据而非崩溃。 |

### 0.3 P2 级工程治理与优化建议

| 编号 | 领域 | 建议内容 |
|---|---|---|
| **P2-1** | `.gitignore` 与构建目录卫生 | 当前 [.gitignore](../../.gitignore#L11) 仅忽略 `src-tauri/target/`，建立根 Cargo Workspace 后 Cargo 会输出到仓库根 `/target/`；须补充 `/target/`、`android/.gradle/`、`android/**/build/`、`android/local.properties`、`*.apk`、`*.aab` 及预编译 `jniLibs/**/*.so` 策略（配 SHA-256 校验脚本与许可文件）。 |
| **P2-2** | Android 系统代理同步 | `reqwest` 的 `system-proxy` 特性在 Android 上仅读环境变量，不自动感知 Wi-Fi 代理；可在 Kotlin `Application` 初始化与 `ConnectivityManager.NetworkCallback` 中同步当前系统代理至 `rex-core`。 |
| **P2-3** | 原生库体积与崩溃符号化 | Release Profile 对 `rex-ffi` 启用 `opt-level = "z"`、`lto = "thin"`、`codegen-units = 1`、`strip = "symbols"`，并单独归档未裁剪 `.so` 供 `ndk-stack` 排查线上崩溃；同步记录 `libmpv.so` 的 GPL/LGPL 许可边界与可控内置 GLSL 着色器（仅 4 项枚举白名单，禁止任意路径）。 |
| **P2-4** | `rexscript/media.rs` 随机数错误处理 | [rexscript/media.rs:646](../../src-tauri/src/rexscript/media.rs#L646) `let _ = getrandom::fill(&mut raw);` 静默忽略了 CSPRNG 错误，建议在抽离至 `rex-core` 时对齐 [sources/proxy.rs:151](../../src-tauri/src/sources/proxy.rs#L151) 显式返回 `AppResult`。 |

---

## 1. 维度一：Cargo Workspace 抽离（`crates/rex-core` + `crates/rex-ffi` + `src-tauri`）

### 1.1 `workspace/tests.rs` 静态审计测试与 Tauri Capability 零回归方案（P0-1）

经逐行检查，当前 `src-tauri` 包含以下与文件路径、代码字面量强绑定的自动化安全审计测试：

1. **[src-tauri/src/workspace/tests.rs:1648-1834](../../src-tauri/src/workspace/tests.rs#L1648-L1834)** (`phase4_and_player_commands_match_their_build_invoke_and_window_partitions`)：
   - 通过 `include_str!("../../build.rs")` 解析命令清单，并硬编码按 `// Phase 5 Player` 与 `// Phase 4 Window` 两处注释做 `split_once`；
   - 通过 `include_str!("../lib.rs")` 验证所有命令已在 `tauri::generate_handler![...]` 注册；
   - 通过 `include_str!` 硬编码读取 **17 个相对源码路径**：`boards.rs`、`cache.rs`、`environments.rs`、`mod.rs`、`service_config.rs`、`watch.rs`、`window.rs`、`../lib.rs`、`../drivemby/mod.rs`、`../rexscript/mod.rs`、`../sources/raw_files.rs`、`../player/mod.rs`、`../player/tuning.rs`、`../player/local_media.rs`、`../player/coordinator/session.rs`、`../player/coordinator/segments.rs`、`../storage/mod.rs`；
   - 在上述文件中精确查找 `fn {cmd}(` 与 `require_window_label(&[...], "{cmd}")`，与 4 份 `capabilities/*.json` 逐项比对并硬断言 `assert_eq!(checked, 98)` 及 `player.json` 的精确权限集合。
2. **[src-tauri/src/workspace/tests.rs:75](../../src-tauri/src/workspace/tests.rs#L75)**：通过 `include_str!("../../../src/test/phase4-ipc.json")` 验证全量 IPC Wire DTO（含 `Bytes((1 << 53) + 1)` 拒绝 JSON number 的断言）。
3. **[src-tauri/src/workspace/tests.rs:1904](../../src-tauri/src/workspace/tests.rs#L1904)**：断言 `about_info_core` 返回的 `webview2_version == tauri::webview_version().ok()`。
4. **[src-tauri/src/rexscript/tests.rs:142-180](../../src-tauri/src/rexscript/tests.rs#L142-L180)**：通过 `tauri::generate_context!()` 检查三窗口对 RexScript 命令的运行时 ACL。

**强制落地架构（Thin Tauri Adapter Pattern）**：
- **目录与入口不搬空**：全部平台无关领域模型与业务实现迁移至 `crates/rex-core/src/`，但 `src-tauri/src/` 中上述 17 个文件**全部保留在原路径**作为 Tauri 壳层薄适配模块，保留全部 `#[tauri::command]` 函数体、窗口标签守卫 `require_window_label(...)`、`TauriEventSink` 发射逻辑，并通过 `pub use rex_core::...` 重导出核心类型与 `*_core` 函数。
- **严禁破坏 `build.rs` 注释锚点**：保持 [src-tauri/build.rs:76](../../src-tauri/build.rs#L76) 与 [src-tauri/build.rs:96](../../src-tauri/build.rs#L96) 原注释与命令分组不动。
- **根 `Cargo.toml` 强制配置**：
  ```toml
  [workspace]
  resolver = "2"
  members = ["crates/rex-core", "crates/rex-ffi", "src-tauri"]
  default-members = ["crates/rex-core", "src-tauri"]
  ```
  - 必须显式指定 `resolver = "2"`，阻断 Cargo v1 将 dev/target 依赖特性跨成员污染（例如把 `rex-ffi` 的 `tls-rustls` 污染到 Windows `src-tauri`）。
  - `default-members` 排除 `crates/rex-ffi`，保证 Windows 日常 `cargo test` 零干扰；`crates/rex-ffi` 在宿主侧可通过 `cargo check -p rex-ffi` 或交叉编译脚本验证。
  - **锁定依赖迁移**：建立根 Workspace 后，Cargo 只认仓库根 `Cargo.lock`（忽略 `src-tauri/Cargo.lock`）。必须将现有 `src-tauri/Cargo.lock` 迁移合并至根目录并验证关键 crate 版本不漂移（`reqwest 0.13.5`、`rquickjs =0.14.0`、`rusqlite 0.43.0`）。

### 1.2 `reqwest 0.13.5` TLS 后端切换与 Android 证书校验陷阱（P0-2）

核对本地 Cargo 缓存中的 `reqwest-0.13.5/Cargo.toml` 与 `reqwest-0.13.5/src/async_impl/client.rs`：

1. **规格书勘误（必须修订）**：
   - `04-android-and-tv.md` §2（L42）与 §3.1（L84）均写为 `rustls-tls`。该特性名属于 `reqwest 0.12`，在当前锁定的 **`reqwest 0.13.5` 中已不存在**。
   - `reqwest 0.13.5` 实际提供的 TLS 特性为：
     - `native-tls`（Windows 桌面端保持使用）
     - `rustls`（等价 `["__rustls-aws-lc-rs", "dep:rustls-platform-verifier", "__rustls"]`）
     - `rustls-no-provider`（等价 `["dep:rustls-platform-verifier", "__rustls"]`）
2. **规避 `aws-lc-sys` 交叉编译噩梦**：
   - 本地环境巡检确认当前 Windows 宿主机未安装 `cmake`、`nasm`、`perl`。若 `rex-core`/`rex-ffi` 启用 `reqwest/rustls`，`aws-lc-sys 0.47.0` 在交叉编译 Android `aarch64` / `x86_64` 时将强依赖 CMake + NDK Toolchain + NASM/Perl。
   - **定案**：Android 端统一采用 **`reqwest` 的 `rustls-no-provider` 特性 + `rustls`（`ring` feature）**，在 `rex-ffi` 启动入口（`Once::call_once`）安装加密提供者：
     ```rust
     let _ = rustls::crypto::ring::default_provider().install_default();
     ```
     `ring` 仅需 Android NDK 自带 `clang` + `llvm-ar`，编译链路零外部工具链负担。
3. **Android 证书校验器运行时崩溃陷阱（极高危）**：
   - 在 `reqwest-0.13.5/src/async_impl/client.rs:758-760` 中，未调用 `.tls_certs_only(...)` 时会直接调用 `rustls_platform_verifier::Verifier::new(provider)`。
   - 在 `target_os = "android"` 上，`rustls-platform-verifier` **依赖配套 Android Maven 库与 JNI 上下文初始化**；若直接发 HTTPS 请求而未初始化 Android Context，运行时必然报错失败！
   - **开工前必须二选一明确锁定并在代码落盘**：
     - **方案 A（推荐，支持 Android 系统 CA + 用户自签 CA / 代理抓包证书）**：
       1. 在 `android/core/native/build.gradle.kts` 声明 `rustls-platform-verifier` Android Maven 依赖及对应 ProGuard/R8 keep 规则；
       2. 在 `crates/rex-ffi` 暴露一个轻薄 JNI 引导函数（或在 `JNI_OnLoad` / `RexCoreNative.initTlsContext(context)`），于创建任何 `DrivembyRegistry`/`RexNetService` 前调用 `rustls_platform_verifier::android::init_hosted(&mut env, context)`。
     - **方案 B（纯 Rust 零 JNI 兜底）**：
       1. `rex-core` 在 `tls-rustls` 路径下使用 `webpki-roots` 构造 `RootCertStore` 并显式调用 `ClientBuilder::tls_certs_only(...)`（或 `tls_backend_preconfigured`），完全绕开 `rustls-platform-verifier` JNI 依赖。
       2. 须在文档与设置页明示局限：不支持信任用户在 Android 系统中手动安装的私有自签 CA（局域网自签 HTTPS Emby 用户将受限）。
4. **Workspace 双特性并存防护**：
   - 即使 `resolver = "2"`，开发者在根 Workspace 运行 `cargo check --workspace --all-features` 时仍可能同时激活 `tls-native` 与 `tls-rustls`。因此 `rex-core` 的 `ClientBuilder` 必须使用显式后端方法选择：
     - `#[cfg(all(feature = "tls-rustls", any(target_os = "android", not(feature = "tls-native"))))]` → `.tls_backend_rustls()`；
     - `#[cfg(all(feature = "tls-native", not(target_os = "android")))]` → `.tls_backend_native_tls()`。

### 1.3 `rquickjs 0.14.0` 与 `rusqlite 0.43 bundled` Android NDK 交叉编译硬坑（P0-3）

1. **`rquickjs 0.14.0` / `rquickjs-sys 0.14.0`（硬阻塞实测）**：
   - 经检查 `rquickjs-sys-0.14.0/src/bindings/`（以及缓存中的 `0.15.0`），其内置预生成绑定列表**完全不包含任何 `*-linux-android.rs` 文件**。
   - 若直接交叉编译 `aarch64-linux-android` 或 `x86_64-linux-android`，`rquickjs-sys/build.rs` 会在第 450+ 行直接 `panic!("missing prebuilt bindings for platform aarch64-linux-android")`。
   - **强制配置**：
     - 在 `crates/rex-core/Cargo.toml` 中按目标平台分离特性，**绝不在 Windows 宿主开启 `bindgen`**：
       ```toml
       [target.'cfg(not(target_os = "android"))'.dependencies]
       rquickjs = { version = "=0.14.0", default-features = false, features = ["std"] }

       [target.'cfg(target_os = "android")'.dependencies]
       rquickjs = { version = "=0.14.0", default-features = false, features = ["std", "bindgen"] }
       ```
     - **Phase A0 工具链准入**：
       - 使用 **`cargo-ndk`**（如 `cargo ndk -t arm64-v8a -t x86_64 --platform 26 -o android/core/native/src/main/jniLibs build --release -p rex-ffi`）自动配置 `CC_<target>`、`AR_<target>`、`CARGO_TARGET_<TARGET>_LINKER`，避免手动配置 `.cmd` 包装脚本在 Windows 下产生路径转义或 `cc` 识别失败；
       - 安装 **NDK r27c+**（支持 API 35 与 16 KB 页对齐）；
       - 为 `bindgen 0.72` 准备可用的宿主 `libclang.dll`（注意 NDK r26+ Windows 工具链通常不自带 `libclang.dll`，须在 Phase A0 安装 LLVM for Windows 并设置 `LIBCLANG_PATH`）；
       - 为每个目标显式设置 `BINDGEN_EXTRA_CLANG_ARGS_<target_underscored>`（例如 `--sysroot=<NDK_SYSROOT> --target=aarch64-linux-android26`），严防 `bindgen` 误读宿主 Windows MSVC 头文件导致 `JSValue` / `size_t` ABI 错位！
2. **`rusqlite 0.43` / `libsqlite3-sys 0.40.0` (`bundled`)**：
   - 实测 `libsqlite3-sys-0.40.0/build.rs` 已对 `android_target()` 自动注入 `-DSQLITE_TEMP_STORE=3`（使用内存临时存储避免 Android 沙盒 `/tmp` 无权限）并直接使用预编译 `bindgen_bundled_version.rs`，不需要 `buildtime_bindgen`，由 `cargo-ndk` 注入的 NDK `clang` 即可编通。
   - **目录分离改造**：现有 [storage/db.rs:953](../../src-tauri/src/storage/db.rs#L953) `Db::open_in_dir(data_dir)` 将 `rex.db` 与 `cache.db` 放在同一目录。在 Android 上应新增 `Db::open_with_dirs(data_dir: &Path, cache_dir: &Path)`（保留 `Db::open_in_dir(dir)` 调用 `open_with_dirs(dir, dir)` 保持 Windows 零回归），使 `rex.db` / `imported-scripts/` / `avatars/` 落盘 `context.filesDir`，而 `cache.db` / `image-cache/` / `rexscript-subtitles/` / `video-cache/` 落盘 `context.cacheDir`，防止用户执行系统“清除缓存”时误伤用户数据或使缓存无法被系统识别回收。
3. **Android 15（API 35）16 KB ELF 页对齐硬门槛**：
   - 对 `aarch64-linux-android` 与 `x86_64-linux-android` 必须在构建脚本或 `.cargo/config.toml` 中传递 `-C link-arg=-Wl,-z,max-page-size=16384`，并在构建后用 NDK `llvm-readelf -l librex_ffi.so` 验证所有 `PT_LOAD` 段对齐为 `0x4000`（16384）。

### 1.4 隐藏跨模块耦合实测清单（P0-4 / P1-3 / P1-4）

全仓库扫描查出 **7 处规格书尚未明确拆解的跨模块耦合**，Phase A1 抽离前须逐项清理：

| # | 位置 | 耦合事实 | 抽离方案 |
|---|---|---|---|
| 1 | [drivemby/models.rs:14](../../src-tauri/src/drivemby/models.rs#L14)、[rexscript/vm.rs:33](../../src-tauri/src/rexscript/vm.rs#L33)、[rexscript/manager.rs:24](../../src-tauri/src/rexscript/manager.rs#L24) | 依赖 `crate::player::ffi::{validate_header_pair, sanitize_log_message}` | 下沉至 `rex_core::redact` / `rex_core::http_safety`，`src-tauri/src/player/ffi.rs` 原位 `pub use` 保持导出不变。 |
| 2 | [skip/mod.rs:8](../../src-tauri/src/skip/mod.rs#L8) 与 [player/coordinator/segments.rs:82-406](../../src-tauri/src/player/coordinator/segments.rs#L82-L406) | `skip/mod.rs` 依赖 `crate::player::{ChapterInfo, SegmentInfo}`，且 **5 源跳过引擎的远程拉取与 `skip_provider_cache` 逻辑写在 `player/coordinator/segments.rs` 而非 `skip/mod.rs`**！ | 将 `ChapterInfo`/`SegmentInfo`（纯 DTO）与 `third_party_url`、Emby `/MediaSegments`、3 源第三方查询（经 `RexNetService`）及 `skip_provider_cache` 全部收拢至 `rex_core::skip`，让 Windows 与 Android 100% 复用完整 5 源跳过逻辑。 |
| 3 | [drivemby/media_client.rs:75-103](../../src-tauri/src/drivemby/media_client.rs#L75-L103) 与 [drivemby/models.rs:19](../../src-tauri/src/drivemby/models.rs#L19) | `build_emby_auth_header` 硬编码 `Client="Rex for Windows"` 及 `COMPUTERNAME`/`"WindowsPC"`；`PLAYER_UA` 硬编码 `"RexWindows/0.1 (libmpv)"`。 | 引入 `ClientIdentity { client_name, app_version, device_name, player_ua }` 注入 `DrivembyRegistry`（Windows 默认保持原字面量；Android 传入 `"Rex for Android"` / `"Rex for Android TV"` + `Build.MODEL`）。 |
| 4 | [drivemby/sync.rs:121](../../src-tauri/src/drivemby/sync.rs#L121) | `SyncOutboxWorker::start()` 直接调用 `tauri::async_runtime::spawn(...)`。 | 改为 `tokio::spawn(...)` 或接受 `tokio::runtime::Handle`，彻底解耦 Tauri。 |
| 5 | [src-tauri/src/lib.rs:30-238](../../src-tauri/src/lib.rs#L30-L238) | `RexImgRoute`、`parse_rex_img_route` 与 `sanitize_image_content_type` 定义在 `src-tauri/src/lib.rs`。 | 移入 `rex_core::drivemby::image_route`，`src-tauri/src/lib.rs` 做 `pub use`（维持 `workspace/tests.rs` 对 `crate::parse_rex_img_route` 的直接导入）。 |
| 6 | [rexscript/net.rs:193-219](../../src-tauri/src/rexscript/net.rs#L193-L219) | 非 Windows 分支 `local_interface_ips()` 仅做 3 个 UDP 探测，无法覆盖多网卡/VPN/热点，违背 fail-closed 安全基线。 | `#[cfg(target_os = "android")]` 改用 `libc::getifaddrs`（API 24+ 内置，满足 API 26）枚举全部单播 IPv4/IPv6，调用失败直接返回 `None`（fail-closed）。 |
| 7 | [workspace/mod.rs:120-134](../../src-tauri/src/workspace/mod.rs#L120-L134)、[workspace/cache.rs:155-172](../../src-tauri/src/workspace/cache.rs#L155-L172)、[storage/mod.rs:18-753](../../src-tauri/src/storage/mod.rs#L18-L753) | `AboutInfoDto` 直调 `tauri::VERSION` / `tauri::webview_version()`；`cache.rs` 依赖 `PlaybackCoordinator` 仅取 `is_playing`；`storage/mod.rs` 白名单缺少 Android 播放引擎/AFR/直通键。 | `about_info_core` 改为接收 `PlatformAboutInfo` 结构体；`cache_clear_category_core` 已有 `is_playing: bool` 参数直接保留；`storage/mod.rs` 增量扩展 Android 设置键并同步保证 Windows `PLAYER_WRITABLE_SETTING_KEYS` 34 键受控白名单及既有测试全部通过；注意 `workspace/tests.rs:2531-2534` 对非 Windows `free_disk_bytes.is_none()` 的断言，Android `statvfs` 实现用 `#[cfg(target_os = "android")]` 精准限定。 |

### 1.5 当前 24 个未提交工作区修改文件的保护纪律（P0-4）

经 `git status --short` 与 `git diff --stat` 核实，工作区当前存在 **24 个已修改未提交文件（+1045/-187 行）** 与 **2 个未追踪文件**（`docs/specs/04-android-and-tv.md`、`src/test/playback-progress.test.tsx`）。其中 **9 个 Rust 文件正位于本次抽离的核心路径上**：

- `src-tauri/src/drivemby/media_client.rs`（+233/-：含本地播放时长回填 `enrich_items_runtime` / `fill_played_percentage` 等）
- `src-tauri/src/storage/db.rs`（+126：含 `get_known_runtime_ticks_map` 等）
- `src-tauri/src/rexscript/{bridge_js.rs, net.rs, tests.rs, vm.rs}`（共 +393/-）
- `src-tauri/src/player/{actor.rs, coordinator.rs, coordinator/session.rs}`（共 +109/-）

**不可违背的工程护栏**：
1. 任何子代理或脚本在 Phase A1 实施期间，**绝对禁止**执行 `git checkout --`、`git restore`、`git reset --hard` 或从 `HEAD` 检出旧文件复制到 `crates/rex-core`；
2. 迁移至 `crates/rex-core` 的代码**必须完整继承当前工作树的全部修改**，且 `src/` 侧 14 个前端修改文件与 `src/test/playback-progress.test.tsx` 保持零触碰；
3. **强烈建议**：在正式启动 Phase A1 前，由指挥官请用户确认是否先将当前这批 Windows 端已有修复独立提交为一个基线 commit（或打安全备份分支），再在干净工作树上做 Workspace 抽离，彻底杜绝误覆盖与 diff 混淆。

---

## 2. 维度二：UniFFI 边界与线程 / 内存安全

### 2.1 UniFFI 异步方法 + 独立 Tokio Runtime 生命周期与防死锁（P0-5）

1. **防 `"no reactor running"` Panic**：
   - UniFFI（v0.28+）导出的 `async fn` 默认在 UniFFI 自己的 `futures` executor 上 poll，**不会自动进入自定义 `tokio::runtime::Runtime` 上下文**。若 `RexCoreHandle` 仅在 struct 中保存 `Runtime` 而在 `async fn` 里直接 `.await` 内部 Tokio/reqwest/SQLite 操作，首次调用即触发 Panic。
   - **强制模式**：`RexCoreHandle` 内部持有 `runtime: Arc<tokio::runtime::Runtime>`（配置 `worker_threads` 上限 `2..=4`、`max_blocking_threads(16)`，控制 1.5–2 GB 电视盒内存开销），所有导出 `async fn` 统一经辅助函数转发：
     ```rust
     async fn run_on_rt<T: Send + 'static>(
         &self,
         fut: impl Future<Output = Result<T, RexFfiError>> + Send + 'static,
     ) -> Result<T, RexFfiError> {
         if self.closed.load(Ordering::Acquire) {
             return Err(RexFfiError::app("core.closed", "RexCoreHandle is shut down", false, None));
         }
         self.runtime
             .spawn(fut)
             .await
             .map_err(|e| RexFfiError::app("internal.taskPanicked", format!("Core task failed: {e}"), false, None))?
     }
     ```
     - 额外好处：**天然将 Rust 内部 Panic 捕获为 `JoinError` 并转化为结构化 `RexFfiError`**，杜绝 Panic 跨越 C ABI 触发整个 Android 进程 `SIGABRT`！
     - 针对长耗时网络/RexScript 调用，结合 `CancellationToken` 或 `DropGuard`：当 Kotlin 协程被取消（例如用户离开详情页）导致 UniFFI Future 被 Drop 时，立即触发内部 `CancellationToken::cancel()`，中止后台 HTTP/QuickJS 执行。
2. **优雅停机与防 `Drop` Runtime Panic**：
   - Tokio 严禁在 Tokio 自身异步上下文线程中 `drop(Runtime)`（会直接 Panic）。
   - 必须提供显式 `async fn shutdown(&self)`（在 `Application` 退出或测试 `tearDown` 调用），严格按序执行：
     1. 置 `closed = true` 拒绝新请求；
     2. `sync_worker.stop()` + `sync_worker.flush_stopped_best_effort(Duration::from_millis(1500)).await`；
     3. `plugin_media_proxy.shutdown()`；
     4. `rexscript_hub.shutdown().await`；
     5. `db.close().await`；
     6. `Drop for RexCoreHandle` 若检测到仍有独占 `Arc<Runtime>`，通过 `std::thread::spawn(move || rt.shutdown_timeout(Duration::from_secs(2)))` 移交非 Tokio 线程收尾，绝不在主线程或 Tokio 线程阻塞/Panic。
3. **Foreign Callback 线程安全边界**：
   - `AndroidSecretBridge`（Keystore IPC，耗时数 ms 至数十 ms）在 Rust 侧**必须包裹在 `tokio::task::spawn_blocking`** 中调用，严禁阻塞 Tokio async worker 线程；
   - **锁序铁律**：Rust 侧调用任何 Kotlin Foreign Interface（`AndroidSecretBridge`、`RexEventListener`）前，必须先释放全部 `std::sync::Mutex`/`RwLock`；Kotlin 侧回调实现**严禁反向同步调用 `RexCoreHandle`**；
   - `RexEventListener::onEvent(event)` 在 Kotlin 侧必须使用 `MutableSharedFlow<RexCoreEvent>(extraBufferCapacity = 64, onBufferOverflow = BufferOverflow.DROP_OLDEST)` 的非阻塞 `tryEmit`，外层包裹 `runCatching`，绝不让 JVM 异常跨越 JNI 撕毁 Rust 后台线程。

### 2.2 `rex-img://` Coil 3 Fetcher 内存拷贝与并发控制（P0-6）

现有 [drivemby/media_client.rs:37,2565-2710](../../src-tauri/src/drivemby/media_client.rs#L37) 允许单图最大 **16 MiB**，并将缓存图片持久化到 `image-cache/{sub_dir}/{sha256}`。

- **原规格隐患**：通过 `RexCoreHandle.fetchRexImg(uri)` 跨 UniFFI 返回 `Vec<u8>`（Kotlin `ByteArray`）会导致每张图经过 **Rust 堆 → UniFFI RustBuffer → JVM `ByteArray` → Skia/Bitmap** 共 3–4 次整块内存拷贝，在 1.5 GB RAM 的 Android TV 盒子快速滑动 13 种画板海报墙时极易触发 `OutOfMemoryError` 与 GC 掉帧；同时现有 `DrivembyImageProxy` 缺少同键并发去重（single-flight）与并发上限控制。
- **强制优化方案（文件路径零拷贝交付）**：
  1. `image_bridge` 导出 `async fn resolve_rex_img(&self, uri: String) -> Result<RexImgFile, RexFfiError>`，返回：
     ```rust
     #[derive(uniffi::Record)]
     pub struct RexImgFile {
         pub file_path: String,      // 位于受控 cacheDir/image-cache 或 filesDir/avatars 内的原子落盘路径
         pub content_type: String,   // 经 sanitize_image_content_type 清洗后的安全 MIME
         pub is_immutable: bool,
     }
     ```
  2. **原子落盘**：`DrivembyImageProxy` 写盘改为先写同目录 `.tmp-{uuid}` 再 `fs::rename` 原子替换（修复现有直接 `tokio::fs::write` 可能被并发读到半截损坏图的隐患）；
  3. **单飞去重 + 并发限流**：在 `DrivembyImageProxy` 内增加 `in_flight: Mutex<HashMap<String, Arc<Notify>>>`（或 `broadcast`）合并同 URI 并发请求，并增加 `fetch_permits: Semaphore(8)` 限制远程图片并发拉取数；
  4. **Coil 3 零拷贝 + 禁用双份磁盘缓存**：
     - `RexImgFetcher` 收到 `RexImgFile` 后直接构造 `SourceFetchResult(source = ImageSource(file = filePath.toPath(), fileSystem = FileSystem.SYSTEM), mimeType = contentType, dataSource = DataSource.DISK)`，Coil 根据目标组件尺寸流式解码并下采样，**FFI 侧零大图字节搬运**；
     - 对 `rex-img://` 请求强制配置 `diskCachePolicy(CachePolicy.DISABLED)`，由 `rex-core::image_cache` 充当唯一磁盘缓存真源，消除 TV 闪存双份占用，确保「设置 → 清除图片缓存」100% 彻底回收。

### 2.3 64 位 `Ticks` / `Bytes` 精度保护与 `AppError` 透传契约（P1-2）

1. **64 位整数零精度损失**：
   - `rex-core` 中 [error.rs:116-273](../../src-tauri/src/error.rs#L116-L273) 的 `Ticks(i64)` / `Bytes(u64)` 在 JSON Envelope 中严格以 ASCII 十进制字符串传输（拒绝 JSON number）；
   - Kotlin `:core:model` 必须定义 `@Serializable(with = TicksSerializer::class) @JvmInline value class Ticks(val raw: Long)` 与 `@Serializable(with = BytesSerializer::class) @JvmInline value class Bytes(val raw: ULong)`，严格校验正则 `^-?\d+$` / `^\d+$` 并 `toLong()`/`toULong()`，禁止任何经 `Double` 的中间转换；UniFFI Typed Record 字段直接使用 `i64`/`u64`（Kotlin `Long`/`ULong`）。
2. **结构化 `AppError` 透传**：
   - 严禁把 `AppError` 合并成 `String`；UniFFI Error 定义必须保留全部 4 个字段：
     ```rust
     #[derive(Debug, thiserror::Error, uniffi::Error)]
     pub enum RexFfiError {
         #[error("[{code}] {message}")]
         App {
             code: String,
             message: String,
             retryable: bool,
             details_json: Option<String>,
         },
     }
     ```
   - Kotlin `Repository` 层对所有大列表 JSON（`getItems`、`getEpisodes`、`getDanmuComments`、`rawFilesList`）必须在 `withContext(Dispatchers.Default)` 中执行 `Json.decodeFromString`，严禁在主线程反序列化阻塞 UI/动画帧。

---

## 3. 维度三：Android Keystore `SecretStore` 后端

### 3.1 `PlatformSecretBackend` Trait 与 `secret_blobs` 加密格式（P0-7）

现有 [storage/secrets.rs](../../src-tauri/src/storage/secrets.rs) 已经拥有 `rex.db::secret_blobs(target_name, kind, opaque_id, cipher_blob, created_at, modified_at)` 表结构与完整的孤儿清理和降级状态机，**无需任何 SQLite Schema 迁移即可承载 Android 密文**。

1. **平台抽象边界**：
   - 在 `rex-core::storage::secrets` 定义 `PlatformSecretBackend: Send + Sync` Trait：
     - Windows（`src-tauri` 注入）：保持现有 Win32 CredMan（`<= 2048B`）+ DPAPI 溢出到 `secret_blobs` 的 `RexWindows/v1/` 实现，零行为变更；
     - Android（`rex-ffi` 注入）：命名空间前缀固定为 `"RexAndroid/v1/"`（避免与 Windows 备份/迁移混淆），全部密文统一落盘 `rex.db::secret_blobs`，通过 `AndroidKeystoreSecretBridge` 加解密。
2. **密文二进制格式与 AAD 强绑定（强制锁定）**：
   - `rex-core` 侧先将明文编码为统一载荷 `[payload_ver: 1 = 0x01][UTF-8 bytes]`（硬上限 `64 KiB`），以 `Vec<u8>`（而非 `String`）跨 FFI 传给 Kotlin，避免不可变 JVM `String` 驻留内存无法擦除。
   - Kotlin 侧 `AndroidKeystoreSecretBridge` 加密输出二进制信封：
     ```text
     [blob_version: 1 byte = 0x02]
     [iv_len:       1 byte = 12]
     [iv:           12 bytes (必须由 Keystore Cipher.getIV() 内部 CSPRNG 生成)]
     [ciphertext + 16-byte GCM Auth Tag (128-bit)]
     ```
   - **AAD 强绑定**：加密与解密均在 `doFinal` 前调用：
     ```kotlin
     val aad = ("RexAndroid/v1/secret_blob:v2:$targetName").toByteArray(Charsets.UTF_8)
     cipher.updateAAD(aad)
     ```
     绑定版本字节与 `target_name`，彻底杜绝攻击者（或 Bug）把某条目的 `cipher_blob` 复制到另一 `target_name` 行的密文替换攻击。
   - **随机 IV 与线程安全**：
     - `KeyGenParameterSpec` 强制 `.setRandomizedEncryptionRequired(true)`；加密调用 `cipher.init(Cipher.ENCRYPT_MODE, secretKey)` **严禁手动传入固定/外部 IV**；
     - 使用 `ReentrantLock` 保护密钥存在性检查与生成（double-checked），每次加解密均独立实例化 `Cipher.getInstance("AES/GCM/NoPadding")`，并在 `finally` 中立即 `plainBytes.fill(0)` 清零临时明文数组。

### 3.2 Android TV 无锁屏设备行为红线与 StrongBox 降级（P0-7）

- **硬性红线（Android TV 必踩坑）**：绝大多数 Android TV / 电视盒子**未设置 PIN/图案/密码锁屏**！
  - `KeyGenParameterSpec.Builder("com.rex.android.secret_master_key.v1", PURPOSE_ENCRYPT or PURPOSE_DECRYPT)`：
    - **绝对禁止**调用 `.setUserAuthenticationRequired(true)`；
    - **绝对禁止**调用 `.setUnlockedDeviceRequired(true)`（API 28+）；
    - **绝对禁止**调用 `.setInvalidatedByBiometricEnrollment(true)`（防止用户增删指纹导致全部媒体库凭据失效）。
- **StrongBox 优雅降级**：
  - 仅在 `Build.VERSION.SDK_INT >= Build.VERSION_CODES.P` 且 `packageManager.hasSystemFeature(PackageManager.FEATURE_STRONGBOX_KEYSTORE)` 时先尝试 `.setIsStrongBoxBacked(true)`；
  - 捕获 `StrongBoxUnavailableException`、`ProviderException`、`InvalidAlgorithmParameterException` 后立即回退 `.setIsStrongBoxBacked(false)` 使用 TEE/系统 Keystore，绝不崩溃。

### 3.3 密钥失效/恢复、禁用 Auto Backup 与零明文回退护栏（P0-7）

1. **必须禁用 Android Auto Backup**：
   - Android 默认 `android:allowBackup="true"` 会把 `rex.db` 备份到云端并在新设备自动恢复，而硬件 Keystore 密钥永不导出，导致新设备首启全量 `AEADBadTagException` 且暴露用户隐私元数据。
   - **强制要求**：`app/src/main/AndroidManifest.xml` 设置 `android:allowBackup="false"`，同时配置 API 31+ `android:dataExtractionRules="@xml/data_extraction_rules"` 与 `android:fullBackupContent="@xml/backup_rules"` 显式排除 `rex.db*`、`cache.db*` 及 `imported-scripts/`。
2. **错误分级与零明文底线**：
   - `KeyStore` 服务异常 / OEM 固件异常 → 返回 `SecretBridgeError::Unavailable` → `rex-core` 置 `degraded_to_memory = true`，仅保存在进程内存 `Zeroizing<String>` 中并向 UI 广播退化告警，**绝不写入明文、Base64、SharedPreferences 或硬编码软密钥到磁盘**；
   - 密钥丢失 / `KeyPermanentlyInvalidatedException` / `UnrecoverableKeyException` / `AEADBadTagException` → 返回 `SecretBridgeError::Corrupt` / `KeyInvalidated` → 对应 catalog 自动转为 `needs_login` 提示重新登录；仅在用户重新写入凭据且确认旧主密钥永久失效时，允许删除并重建主密钥，同时清理旧的不可解密 `secret_blobs` 并将其关联 catalog 标为 `needs_login`。
3. **孤儿 GC**：直接复用 `rex-core` 的 `db.collect_referenced_secret_refs()` + `secrets.cleanup_orphans(&live_refs)`，按 `"RexAndroid/v1/"` 前缀清理 `secret_blobs` 孤儿行。

---

## 4. 维度四：Android SMB 回环代理安全边界

### 4.1 Rust 与 Kotlin 职责边界（P0-8）

规格书同时列出 `crates/rex-ffi/src/callbacks.rs` 的 `AndroidSmbBridge` 与 `android/core/network/` 的 `Android SMB Loopback Proxy (smbj)`，必须先锁定单一数据流架构，**严禁让 4K 高码率视频流（80–120 Mbps）每 512 KiB 跨越 UniFFI/JNI 来回拷贝**：

- **`rex-core`（唯一授权与解析真源）**：
  - 独占 `parse_smb_url`（手写严格解析器，禁 `url` crate）、`SmbResolver::match_share`、`validate_smb_segment`、同目录字幕白名单校验逻辑、`smb_shares` CRUD 与凭据 `SecretStore` 存取；
  - 对 Android 暴露 `authorizeSmbTarget(smbUrl)` / `authorizeSmbSiblingSubtitle(sessionContext, subUrl)`，返回经严格校验后的结构化 `SmbAuthorizedSpec { hostNorm, port, shareName, pathSegments[], shareId, authMode, username, domain, secretTargetRef }`。
- **Kotlin `:core:network`（`smbj` + `127.0.0.1` HTTP/1.1 Range 代理）**：
  - 按需向 `rex-core` 索取单次连接所需凭据（用完立即 `Arrays.fill(0)` 擦除，绝不传给 UI/ViewModel 或打印日志）；
  - 使用 `com.hierynomus:smbj` 打开文件并直接通过本机 `127.0.0.1` HTTP Range 代理向 Media3 / libmpv 喂流。

### 4.2 `127.0.0.1` 回环代理强制安全护栏（1:1 对齐 `sources/proxy.rs`，P0-8）

Kotlin 回环代理**必须逐条落实** [src-tauri/src/sources/proxy.rs](../../src-tauri/src/sources/proxy.rs) 的全部安全不变量，并在 `:core:network` 编写完整单测覆盖：

1. **纯回环监听**：`ServerSocket(0, 64, InetAddress.getByName("127.0.0.1"))`（随机临时端口，严禁 `0.0.0.0`/`::`），`accept()` 后二次校验 `socket.inetAddress.isLoopbackAddress`。
2. **Android 9+ Cleartext 策略（P0 必配）**：
   - `res/xml/network_security_config.xml` 保持 `<base-config cleartextTrafficPermitted="false">`，**仅精确放行本机回环**：
     ```xml
     <network-security-config>
         <base-config cleartextTrafficPermitted="false">
             <trust-anchors>
                 <certificates src="system" />
                 <certificates src="user" />
             </trust-anchors>
         </base-config>
         <domain-config cleartextTrafficPermitted="true">
             <domain includeSubdomains="false">127.0.0.1</domain>
         </domain-config>
     </network-security-config>
     ```
   - 否则 Media3（`HttpURLConnection`）访问 `http://127.0.0.1:<port>/v1/s/...` 或 `rex-core` 的 `PluginMediaProxy` 将直接抛出 `CleartextNotPermittedException`！
   - 若用户对局域网 Emby 明确勾选了 `allow_http = true`，**严禁**放宽 Manifest 全局 cleartext；改在 Media3 `OkHttpDataSource` 按单次播放会话的 `allowHttp` 显式放行（仅当目标与已授权 catalog 的 `allow_http = true` 匹配时启用 `ConnectionSpec.CLEARTEXT`）。
3. **能力令牌 URL 与 HTTP 严格清洗**：
   - Token 使用 `java.security.SecureRandom` 生成 **32 字节（256-bit）** → Base64URL-no-pad（43 字符），路径固定 `/v1/s/{43-char-token}/{sanitized_cosmetic}`；
   - 仅允许 `GET` / `HEAD`（其余 `405` + `Allow: GET, HEAD`）；
   - 拒绝 absolute-form URI、查询串 `?`、非零 `Content-Length` 与 `Transfer-Encoding`（`400`）；
   - **DNS Rebinding 防护**：强制校验 `Host` 头**严格等于** `"127.0.0.1:$port"`（不匹配返回 `400`）；
   - **跨源/CSRF 拦截**：存在 `Origin` 头或 `Sec-Fetch-Site != "none"` 返回 `403`；**永不输出任何 CORS 响应头**；全部响应附带 `Cache-Control: no-store` 与 `X-Content-Type-Options: nosniff`；
   - 未知或已吊销 Token **统一返回 `404 Not Found`**；
   - 资源限额：请求头上限 `8 KiB`、读头超时 `10s`、单租约并发连接 `<= 8`、全局连接 `<= 64`、全局租约 `<= 64`、空闲租约 `10 分钟` 回收。
4. **RFC 9110 Range 与防短读补零**：
   - 完整实现 `bytes=a-b`、`bytes=a-`、`bytes=-n`、`If-Range`/`ETag`、`200`/`206`/`416`（含 `Content-Range: bytes */{size}`）；
   - 底层 `smbj` 读到 EOF 小于预期长度或抛出 IO 错误时**立刻中断 TCP 连接**，绝不补零！

### 4.3 `smbj` 路径穿越、重解析点、字幕授权与连接治理（P0-8 / P1-6）

1. **重解析点 / 符号链接逃逸防护**：
   - 路径仅由 `rex-core` 校验通过的 `pathSegments` 用 `\` 拼接而成，严禁拼入用户输入原始串或访问 `IPC$`；
   - `smbj` 打开文件时携带 `SMB2CreateOptions.FILE_OPEN_REPARSE_POINT`（或在打开后立即检查 `FileBasicInformation.fileAttributes`），若包含 `FileAttributes.FILE_ATTRIBUTE_REPARSE_POINT`，立即关闭句柄并拒绝授权（返回 `smb.reparsePointRejected`），防止 NAS 共享内软链指向越界目录。
2. **同目录外挂字幕授权**：
   - 必须依托已授权视频租约校验同一 `(hostNorm, port, shareNorm, parentSegments)`、扩展名白名单 `{srt, ass, ssa, vtt}`、体积 `<= 20 MiB`、非重解析点，并绑定同一 `sessionUuid`；换片或退出播放器时 `revokeSession(sessionUuid)` 同步吊销视频与全部外挂字幕租约并立即取消活跃流。
3. **`smbj` 配置与防 NAS 连接耗尽**：
   - `SmbConfig` 强制配置：`withTimeout(15, SECONDS)`、`withSoTimeout(20, SECONDS)`、`withMultiProtocolNegotiate(true)`、`withDialects(SMB_3_1_1, SMB_3_0_2, SMB_3_0, SMB_2_1, SMB_2_0_2)`（禁 SMBv1）、**`withDfsEnabled(false)`**（防止恶意 SMB 服务器利用 DFS Referral 诱导客户端向第三方主机发 NTLM 认证！）；
   - 连接池按 `(hostNorm, port, shareNorm, authFingerprint)` 复用，全部租约释放后 **60s 空闲超时自动 `close()`** 防止占满群晖/极空间每 IP 会话上限；遇 `TransportException` 或网络切换立即驱逐坏连接；
   - 并发 Range 请求（如 MKV 同时读头部与尾部 SeekHead）严禁共享同一流指针，使用 `File.read(buf, fileOffset, ...)` 显式偏移读取并由 `Semaphore(8)` 与 `512 KiB` 缓冲上限控内存；
   - Windows 遗留 `authMode = "system"` 在 Android 无对应 OS 凭据：明确降级为匿名尝试或返回明确错误码引导用户补填凭据，不可静默报错崩溃。

---

## 5. 维度五：双播放器内核（Media3 + libmpv）架构与热切风险

### 5.1 `SurfaceView` 热切状态机与双解码器冲突防护（P0-9）

Android TV 盒子与中端手机往往仅有 **1 路 4K60 硬件 MediaCodec 实例**，且单个 `Surface` 底层 `BufferQueue` 同一时刻仅允许连接 1 个生产者（MediaCodec 或 EGLSurface）；此外许多 GPU 驱动在 EGL 断开后会在 `Surface` 上残留 HDR/Dataspace 脏状态。

**强制热切串行协议（严禁跨引擎复用同一个 `SurfaceView` 实例）**：

```mermaid
sequenceDiagram
    participant Coord as AndroidPlaybackCoordinator
    participant Old as 旧引擎 (Media3 / libmpv)
    participant UI as Compose PlayerSurface
    participant New as 新引擎 (libmpv / Media3)

    Coord->>Coord: 1. generation++，快照 position/paused/rate/tracks/delays
    Coord->>Old: 2. 串行停机 + 解绑 Surface (3s Watchdog)
    Note over Old: Media3: stop() -> clearVideoSurface() -> release()<br/>libmpv: 同步 vo=null & wid=0 -> DeleteGlobalRef -> destroy
    Old-->>Coord: 硬解实例与 AudioTrack 已完全归还
    Coord->>UI: 3. 递增 surfaceEpoch，Compose key(engineKind, surfaceEpoch) 重建新 SurfaceView
    UI-->>Coord: 4. 新 SurfaceHolder.surfaceCreated + surfaceChanged 就绪
    Coord->>New: 5. attachSurface(newSurface) + load(startPosition = savedPos)
    alt 10s 内首帧渲染成功
        New-->>Coord: firstFrameRendered -> 恢复 rate / tracks / delays
    else 首帧失败或超时（且 !fallbackAttempted）
        Coord->>New: 6. 串行销毁新引擎 + 标记 fallbackAttempted=true
        Coord->>Old: 7. 重建原引擎并恢复 savedPos（单次回退防乒乓）
    end
```

- **前台/后台与 PiP 边界**：
  - 始终坚持使用 **`SurfaceView`**（`TextureView` 无法承载 Dolby Vision 与零拷贝 HDR 路径）；
  - 非 PiP 切后台（`onStop`）自动暂停并同步解绑 Surface；Mobile 进入 PiP 时维持 `SurfaceView` 存活并隐藏所有 Compose 覆层控件；
  - 热切过程保留当前帧占位/加载态，确保旧代次任何残留 `onPlaybackStateChanged` / `END_FILE` 均被 `generation` 过滤，**且热切期间不得误发 `Stopped` 结束后端会话**。

### 5.2 `libmpv` Android 原生库加载、JNI 桥与 `surfaceDestroyed` 防崩（P0-9）

1. **必备 `JNI_OnLoad` MediaCodec 注册（极易遗漏）**：
   - `libmpv` 依赖 FFmpeg `mediacodec` 解码器，后者通过 JNI 访问 Android `MediaCodec`。在 `librex_mpv_jni.so`（或 `libmpv.so` 入口）的 `JNI_OnLoad(JavaVM *vm, void *)` 中**必须调用 `av_jni_set_java_vm(vm, NULL)`**；否则 `hwdec=mediacodec` / `mediacodec-copy` 会全部静默失败退化为纯 CPU 软解！
2. **Android 端安全且稳定的 mpv 选项基线**：
   - 沿用 Windows 零用户配置红线：`config=no`、`load-scripts=no`、`ytdl=no`、`osc=no`、`input-default-bindings=no`、`idle=yes`、`keep-open=yes`、`hr-seek=yes`；
   - 视频渲染默认 **`vo=gpu`** + `gpu-context=android` + `opengl-es=yes`（`gpu-next` 在大量老旧 TV 盒子 Mali/PowerVR Vulkan 驱动上兼容性差，仅作为高级可选实验开关并带失败回退，**不可写死 `gpu-next`**）；
   - 硬解默认 **`hwdec=mediacodec-copy,mediacodec`**（`mediacodec-copy` 优先，兼容 `libass` 矢量渲染、CAS/Anime4K 着色器、画质调校与截图；提供切换为 `no` 纯软解选项）；
   - 音频默认 **`ao=audiotrack,opensles`**（兼容 API 26+ 与 `audio-delay`，避开部分 TV 盒 `aaudio` 多声道 PCM 故障）；
   - 在 `SurfaceHolder.Callback.surfaceChanged(w, h)` 时同步更新 **`android-surface-size = "${w}x${h}"`**，防止旋转屏幕或 PiP 尺寸变化导致画面拉伸/黑边。
3. **`--wid` 传递 `Surface` 全局引用与 `surfaceDestroyed` 同步置空（防 `SIGSEGV` 红线）**：
   - Android `gpu-context=android` 下的 `wid`（`MPV_FORMAT_INT64`）接收的是 **`env->NewGlobalRef(surface)` 的 `jobject` 指针值**（非 `ANativeWindow*`）。
   - `surfaceDestroyed()` 返回后 Android 立即回收底层 GraphicBuffer；若 mpv 仍在渲染或仅异步发送 `wid=0`，将立刻触发原生 `SIGSEGV`！
   - **强制同步协议**（由 C/C++ JNI 层单一 `std::mutex surface_mtx` 保护）：
     1. 切后台/停止前先发非阻塞 `stop` 打断可能阻塞的网络解复用；
     2. 在 `surfaceDestroyed` 同步持锁执行：`mpv_set_property_string(ctx, "vo", "null")` → `int64_t zero = 0; mpv_set_property(ctx, "wid", MPV_FORMAT_INT64, &zero)`，**等待 `mpv_set_property` 同步返回**确认 VO 线程已脱离 Surface；
     3. 仅在 `wid=0` 返回后才调用 `env->DeleteGlobalRef(global_surface_ref)` 并置 `nullptr`；
     4. `destroy()` 时必须先调用 `mpv_wakeup` + 置退出标志并 `join` 事件循环线程，再调用 `mpv_terminate_destroy(ctx)`，彻底消除事件线程 UAF。
4. **内置着色器白名单 & 无 `libmpv.so` 优雅降级**：
   - 复用 Windows 端 3 份内置着色器（`cas.glsl`、`anime4k-fast.glsl`、`anime4k-hq.glsl`），打包于 APK `assets/shaders/` 并校验释放至私有 `filesDir/shaders/`，**仅接受 4 值枚举（`off`/`cas`/`anime4k_fast`/`anime4k_hq`）**，严禁外部输入任意路径给 `glsl-shaders`；
   - `LibmpvLoader` 在 `try/catch (UnsatisfiedLinkError | SecurityException)` 中加载 `mpv` 与 `rex_mpv_jni`，并校验 `mpv_client_api_version() >= (2 << 16 | 3)`（满足 4 参数 `loadfile`）；任何缺失或版本不符均记录 `LibmpvAvailability.Unavailable(reason)`，自动无感退回 `Media3Engine` 并在设置页显示清晰不可用说明，**绝不崩溃**；
   - 预编译 `libmpv.so` 须配备校验脚本（固定构建版本 + SHA-256 + 16 KB 页对齐检查 + GPL/LGPL 许可声明文件）。

### 5.3 跨源重定向 HTTP 请求头隔离（P0-10）

1. **Media3 侧（修复 `DefaultHttpDataSource` 漏头缺陷）**：
   - AndroidX Media3 默认 `DefaultHttpDataSource` 跟随跨源重定向时会原样携带 `defaultRequestProperties`，易将 `X-Emby-Token` / `Authorization` / `Cookie` 泄露至 CDN 或第三方域名。
   - **强制方案**：改用 **`OkHttpDataSource.Factory`**，构造单次会话独立的 `OkHttpClient`（`followRedirects(false)`、`followSslRedirects(false)`）配自定义重定向拦截器（最多 5 跳）：
     - 同源重定向：允许保留原头；
     - 跨源重定向：严格对齐 [rexscript/net.rs:73-85](../../src-tauri/src/rexscript/net.rs#L73-L85) `CROSS_ORIGIN_SAFE_HEADERS` 白名单，**剥离一切凭据与非白名单自定义头**；
     - **禁止降级与 SSRF**：带凭据请求禁止 HTTPS → HTTP 降级；对重定向目标做 DNS/IP 检查，阻断跳转至回环/私有/link-local 地址（防止远程流重定向探测 `127.0.0.1` 本地代理或局域网设备）；
     - 严禁跨播放会话复用 `DataSource.Factory` 实例。
2. **libmpv 侧**：
   - 沿用 Windows ADR：通过 `mpv_command_node` 的 4 参数 `loadfile`（`MPV_FORMAT_NODE_MAP` + `http-header-fields-append` + `user-agent` + `referrer`）绑定单条目，调用前严检 CR/LF/NUL 注入；
   - RexScript 插件流及高敏跨源重定向媒体统一经 `rex-core::rexscript::media::PluginMediaProxy`（`127.0.0.1` 回环代理）完成 HLS 重写与头隔离，与 Windows 完全一致。

### 5.4 HDR/DV、音频直通与 AFR 实测能力探测（P1-1）

纠正规格书 §3.4 中将 Media3 能力静态硬编码为 `true` 的写法，所有 `EngineCapabilities` 必须基于设备实测并动态更新：

- **HDR / Dolby Vision**：组合探测 `Display.hdrCapabilities.supportedHdrTypes`（`HDR_TYPE_DOLBY_VISION` / `HDR10` / `HDR10_PLUS` / `HLG`）与 `MediaCodecList(REGULAR_CODECS)` 是否存在 `video/dolby-vision` 解码器；针对不支持 DV Profile 7 的电视/盒子提供 Media3 DV → HEVC HDR10 回退策略；
- **音频直通（IEC61937）**：通过 Media3 `AudioCapabilitiesReceiver` 监听 HDMI / eARC / Soundbar 热插拔，实测 `ENCODING_AC3`、`ENCODING_E_AC3`、`ENCODING_E_AC3_JOC`（Atmos）、`ENCODING_DTS`、`ENCODING_DTS_HD`、`ENCODING_DOLBY_TRUEHD`、`ENCODING_IEC61937` 支持状态，按实测开放直通开关；
- **自动帧率（AFR）**：API 30+ 使用 `Surface.setFrameRate` / Media3 `VIDEO_CHANGE_FRAME_RATE_STRATEGY_ONLY_IF_SEAMLESS`，默认 `seamless`（避免非无缝模式切 HDMI 分辨率造成 1–2 秒黑屏），允许在 TV 音画设置切为 `off` 或 `always`；
- **音频焦点与媒体会话**：接入 `AudioManager.requestAudioFocus`、`ACTION_AUDIO_BECOMING_NOISY` 与 Media3 `MediaSession`（支持手机锁屏控条、蓝牙耳机、TV 遥控器硬件媒体键与 HDMI-CEC）。

---

## 6. 维度六：`mobile` vs `tv` 独立构建风味边界

### 6.1 `AndroidManifest.xml` 差异、权限最小化与 Leanback 合规（P1-5）

| 配置项 | `src/main`（共享基线） | `src/mobile`（`com.rex.android`） | `src/tv`（`com.rex.android.tv`） |
|---|---|---|---|
| **网络与存储权限** | 仅 `INTERNET`、`ACCESS_NETWORK_STATE`；**严禁申请** `READ/WRITE/MANAGE_EXTERNAL_STORAGE`、定位、相机、录音、悬浮窗 | 本地文件夹/外挂字幕/本地弹幕/头像全部走 Android **SAF**（`ACTION_OPEN_DOCUMENT` / `ACTION_OPEN_DOCUMENT_TREE`） | 同步走 SAF，但须 `resolveActivity != null` 探测精简 TV 系统缺失 DocumentsUI 时优雅引导使用 SMB / Drivemby |
| **安全基线属性** | `allowBackup="false"`、`dataExtractionRules` 排库、`networkSecurityConfig` 仅放行 `127.0.0.1`、非入口组件 `exported="false"` | 继承基线 | 继承基线 |
| **硬件特性声明** | — | `android.software.leanback required="false"` | **`android.hardware.touchscreen required="false"`**、**`android.hardware.faketouch required="false"`**、**`android.software.leanback required="true"`**；清理一切三方库隐式带入的相机/GPS/蓝牙特性 |
| **Launcher 入口** | 无 | `MobileActivity`: `MAIN` + `CATEGORY_LAUNCHER` | **`tvRelease` 仅保留 `MAIN` + `CATEGORY_LEANBACK_LAUNCHER`**；`CATEGORY_LAUNCHER` 仅允许放在 `src/tvDebug/AndroidManifest.xml` 供本地非 Leanback 模拟器调试；必须配置 `android:banner="@drawable/tv_banner"`（`320×180` xhdpi） |
| **Activity 生命周期与窗口** | — | `supportsPictureInPicture="true"`、`resizeableActivity="true"`、`configChanges="orientation\|screenSize\|screenLayout\|smallestScreenSize\|uiMode\|keyboard\|keyboardHidden"`（防旋转销毁播放器） | `screenOrientation="landscape"`、`configChanges="keyboard\|keyboardHidden\|navigation\|orientation\|screenSize\|screenLayout\|smallestScreenSize\|uiMode"`（防连接蓝牙遥控器/切分辨率重建 Activity 打断播放） |

### 6.2 Min/Target SDK、16 KB 页对齐与 ABI / 体积 / R8 打包策略（P1-5 / P2-3）

1. **SDK 边界（Min 26 / Target 35）**：
   - **Target 35（Android 15）**：① Mobile 强制 Edge-to-Edge，所有 Compose 页面必须正确消费 `WindowInsets.safeDrawing`；TV 严守 10-foot 过扫描安全区（`48dp` 水平 / `27dp` 垂直）；② 所有 `.so` 强制 16 KB ELF 页对齐且 `packaging { jniLibs { useLegacyPackaging = false } }`；
   - **Min 26（Android 8.0）**：开启 `coreLibraryDesugaringEnabled = true`；StrongBox（28+）、`Surface.setFrameRate`（30+）、`WindowMetrics`（30+）、预测返回 `OnBackInvokedCallback`（33+）全部加 `SDK_INT` 门控与低版本回退。
2. **源码与体积严格隔离**：
   - `app/build.gradle.kts` 中使用 **`mobileImplementation(project(":feature:mobile"))`** 与 **`tvImplementation(project(":feature:tv"))`**，严禁将另一风味的 UI 模块打入 APK；
   - **ABI 打包策略**：
     - Debug：`abiFilters("arm64-v8a", "x86_64")` 便于真机与模拟器调试；
     - Release 直装 APK：开启 Gradle `splits { abi { enable = true; include("arm64-v8a", "armeabi-v7a"); universalApk = false } }`（按需为老旧 32 位电视盒独立打 `tv` `armeabi-v7a` 包，**严禁将 `x86_64` 打进 Release**，避免叠加 `librex_ffi.so` + `libmpv.so` 突破 100 MB）；商店分发走 **AAB**。
3. **R8 / ProGuard 强制 Keep 清单**：
   - Release 开启 `isMinifyEnabled = true` 与 `isShrinkResources = true` 时，必须在 `proguard-rules.pro` 保留：
     - UniFFI / JNA 绑定类（`com.sun.jna.**`、`uniffi.**`）；
     - `com.hierynomus.smbj.**` 及依赖的加密 Provider 反射类；
     - `org.rustls.platformverifier.**`（若采用方案 A）；
     - `LibmpvJni` 所有 `@Keep` 标注的 JNI 回调方法与 `Surface` 桥接签名。

---

## 7. 分阶段放行门槛（Go / No-Go Release Gates）

每一阶段必须满足以下全部硬指标，方可进入下一阶段：

| 阶段 | 强制验收门槛（必须实测通过，严禁口头跳过） |
|---|---|
| **Phase A0（工具链与规格定案）** | 1. 将本报告 P0-1 ~ P0-10 回写同步至 `docs/specs/04-android-and-tv.md`（修正 `reqwest` `rustls-no-provider` + `ring`、`rquickjs` `bindgen`、证书校验方案 A/B、`image_bridge` 路径交付、热切状态机与 `network_security_config`）；<br>2. 宿主机补齐 Android SDK (`platforms;android-35`, `build-tools;35.0.0`, `ndk` r27c+)、`cargo-ndk` 及 `LIBCLANG_PATH`（LLVM Windows）；<br>3. 确认 24 个现有未提交工作区文件的保护策略（基线 commit 或备份分支）。 |
| **Phase A1（Workspace 抽离与 UniFFI 核心）** | 1. Windows 端 **`cargo test`、`pnpm test`、`pnpm build` 100% 零回归**（特别确认 `workspace/tests.rs` `checked == 98` 与 `rexscript/tests.rs` 全绿，24 处既有修改零丢失）；<br>2. 成功交叉编译 `aarch64-linux-android` 与 `x86_64-linux-android` 产出 `librex_ffi.so`，经 `llvm-readelf -l` 验证 `PT_LOAD` 对齐 `0x4000`（16 KB）；<br>3. `rex-core` 与 `rex-ffi` 单元测试验证：`Ticks`/`Bytes` `> 2^53` 精度、`AppError` 透传、UniFFI async 无 `no reactor running` Panic、显式 `shutdown()` 无 Panic。 |
| **Phase A2（Android 骨架与数据/安全层）** | 1. `./gradlew testMobileDebugUnitTest testTvDebugUnitTest assembleMobileDebug assembleTvDebug` 全部通过；<br>2. 实测 Android Keystore 单元测试/仪器测试：AAD 篡改拒绝、无锁屏 TV 模拟器正常加解密、StrongBox 降级、密钥失效走 `needs_login` 且磁盘零明文；<br>3. 实测 Android SMB 回环代理单测：`Host` 伪造 `400`、`Origin`/`Sec-Fetch-Site` `403`、无 CORS、256-bit Token `404`、RFC 9110 `206`/`416`、短读断连、重解析点拒绝、`127.0.0.1` Cleartext 仅限回环；<br>4. 实测 `RexImgFetcher` 零字节拷贝落盘 + Coil 禁用二次磁盘缓存。 |
| **Phase A3（双引擎播放器落地）** | 1. `Media3Engine` 与 `LibmpvEngine` 均实现真机/模拟器可播验证，且缺失 `libmpv.so` 时优雅降级 Media3 零崩溃；<br>2. 连续 10 次 Media3 ↔ libmpv 热切压测无黑屏、无 `EGL_BAD_ALLOC`/双解码器冲突、进度误差 `< 1.5s`，模拟新引擎起播失败自动单次回退不乒乓；<br>3. Activity 切后台/旋转/销毁触发 `surfaceDestroyed` 同步置空 `wid=0` 零 `SIGSEGV`；<br>4. 跨源重定向拦截单测验证 Media3 剥离 `Authorization`/`Cookie`/`X-Emby-Token` 且拦截私有/回环跳转。 |
| **Phase A4–A6（UI 落地与终审）** | 1. Mobile 13 种画板、Edge-to-Edge、SAF 文件选择、PiP 全通；TV 10-foot 焦点树全链路 D-Pad 可达无焦点黑洞、符合 Leanback 清单检查；<br>2. Release 产物经 `aapt2 dump badging` 核查双风味权限、`uses-feature`、`tv_banner` 及 R8 混淆后 UniFFI/SMB/libmpv 全链路烟测；<br>3. Windows 与 Android 双端全量测试通过并经代码审查子代理终审签发。 |
