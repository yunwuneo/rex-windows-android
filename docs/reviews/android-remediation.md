# Android 与 Android TV 整改记录

Phase A6c 对照 [Phase A6b 终审报告](./android-code-review.md)，覆盖 3 项 P0 和 10 项 P1。

| 审查项 | 实现 | 回归验证 |
|---|---|---|
| CR-P0-1 | 移除 `coil-network-okhttp`。Mobile 和 TV 的封面、人物头像、模块图标、取色和时间轴缩略图复用 `normalizeExternalImageUri`，由 `RexImgFetcher` 交给 Rust 的 DNS 钉扎、图片魔数检查与统一缓存。 | `ExternalImageUriTest` 覆盖 HTTPS 参数完整重写、原生路由幂等，以及拒绝 HTTP 回环、`file`、`content`、`javascript` 和 URL 凭据。Windows 外图魔数与格式回归继续通过。 |
| CR-P0-2 | 保留 Android 明文策略，应用仅能直连明文 `127.0.0.1`。已授权的 Emby HTTP 流经 Rust 的 256-bit 回环租约提供给 Media3 和 libmpv。原始请求绑定目录和媒体源。回环校验 `Host` 并拒绝 `Origin` 与 `Sec-Fetch-Site`。OkHttp 钉扎 hop 0 的 DNS 和实际对端地址，跨源检查公网 IP、清除凭据头、拒绝凭据降级。 | `catalog_leases_forward_same_origin_redirects_ranges_and_subtitles` 通过本地 HTTP fixture 验证真实 302、Range/206、字幕鉴权、跨源私网拒绝和租约撤销。`SafeRedirectInterceptorTest` 覆盖 hop 0 钉扎、同源保留鉴权、跨源剥离和跨源私网拒绝。 |
| CR-P0-3 | libmpv 分别尝试 `vo=null`、`wid=0` 和 JNI detach，在 `finally` 复位 `surface` 与 `attached`。 | `LibmpvRemediationTest` 验证前序清理抛错后仍调用 JNI detach 并复位状态。 |
| CR-P1-1 | 同时允许 `cacheDir/image-cache` 与 `filesDir/avatars` 中的图片，按 canonical 路径组件比较。 | `RemediationTest` 覆盖两个根目录、目录本身、`../` 和相似目录名前缀。 |
| CR-P1-2 | API 30+ 从显示器的不同刷新率判断 AFR 能力，TV 设置页通过显示模式变化更新可用状态。 | `LibmpvRemediationTest` 覆盖 API 级别、重复刷新率和分数刷新率。 |
| CR-P1-3 | libmpv 的 Emby 远程外挂字幕使用 Rust 回环租约。目录凭据与请求头按源绑定，单条字幕响应限制 20 MiB，租约随播放结束撤销。libmpv 检查 `sub-add` 返回值并显示加载失败提示。 | Rust 回环集成测试实际读取 SRT。`subtitle_auth_follows_the_catalog_and_source_origins` 验证同源继承和跨源隔离。 |
| CR-P1-4 | Android SMB 地址采用 `/rex-smb/{token}/{encodedFileName}`，Rust 日志掩码覆盖该路径，响应按扩展名设置字幕和视频 MIME。 | `LoopbackServerTest` 检查 Unicode 文件名百分号编码、令牌长度、HEAD 和 MIME。`android_smb_lease_is_redacted` 校验日志掩码。 |
| CR-P1-5 | 两端设置提供硬解和音频输出选项。共享播放请求传递 `player.hwdec` 和 `audio.engine`，libmpv 按白名单应用到本次媒体。 | `LibmpvRemediationTest` 覆盖允许值及旧值回退，FFI 设置测试校验 Android 白名单。 |
| CR-P1-6 | 共享会话保留 `secrets://degraded` 并在 Mobile 和 TV 顶层显示提醒。TV 将两种 `password_invalid` 表记都视为需登录，字幕自动选项提交 `auto`。 | `RemediationTest` 验证晚订阅读取告警。`TvStateTest` 覆盖两种认证状态。FFI 设置测试提交并读取字幕 `auto`。 |
| CR-P1-7 | 两端按可见播放状态控制亮屏，TV 获得 libmpv 平台 `MediaSession`。libmpv 管理音频焦点，输出设备断开时暂停。Mobile Manifest 移除 `MODIFY_AUDIO_SETTINGS`。 | `LibmpvRemediationTest` 覆盖暂停、后台、结束、焦点变化和耳机断开。APK 清单核验权限。 |
| CR-P1-8 | Rust Release 使用 `opt-level = "z"`、Thin LTO、单代码生成单元。Gradle 按构建类型接收 JNI 库，Cargo 保留目标目录的符号表供 UniFFI 生成绑定，打包副本生成后剥离符号。 | 交叉编译检查两种 ABI 的 `PT_LOAD`，四 APK 检查原生库和 ZIP 页对齐。Release APK 中 Rust 库与 Release JNI 编译产物核对。 |
| CR-P1-9 | libmpv 用 `PLAYBACK_RESTART`、视频输出属性和音频轨进度确认首帧。受保护的 `Surface` 无需截取像素。 | `LibmpvRemediationTest` 覆盖视频输出配置、仅音频、暂停就绪和首帧未就绪。 |
| CR-P1-10 | 两端共用 libmpv 2.x、次版本至少 3 的检查。Drivemby 连接页提供双语内置证书根说明。 | `RemediationTest` 覆盖 API 主版本、次版本下限和受支持版本。 |

## 复验

- `cargo test` 通过 `rex-core` 44 项和 Windows 100 项，含 `checked == 98` 的命令权限审计。
- `cargo test -p rex-ffi --locked` 通过 7 项。
- `pnpm test` 通过 11 个测试文件、131 项。`pnpm build` 的 TypeScript 检查和 Vite 生产构建通过。
- `scripts/build-android-rust.ps1 -Profile release` 生成 arm64-v8a 的 12,660,344 字节和 x86_64 的 15,119,224 字节 `librex_ffi.so`，两个 ABI 的 4 个 `PT_LOAD` 均为 `0x4000`。
- Gradle 在同一次运行通过 `testMobileDebugUnitTest`、`testTvDebugUnitTest`、`assembleMobileDebug`、`assembleTvDebug`、`assembleMobileRelease` 和 `assembleTvRelease`。Android 12 个测试类共 49 项，失败、错误和跳过各 0 项。
- `verify-native.ps1` 与 `zipalign -c -P 16 -v 4` 通过全部 4 个 APK。两个 Debug APK 各有 26 个对齐的原生库，两个 Release APK 各有 13 个。APK 清单复查了音频权限，两个 Release 运行时依赖图复查了 Coil 网络模块，R8 映射复查了 Mobile/TV 隔离。

## Release 产物

| 产物 | 整改前 | 整改后 | 降幅 |
|---|---:|---:|---:|
| [Mobile Release APK](../../android/app/build/outputs/apk/mobile/release/app-mobile-release-unsigned.apk) | 88,165,390 B | 62,348,176 B | 29.28% |
| [TV Release APK](../../android/app/build/outputs/apk/tv/release/app-tv-release-unsigned.apk) | 87,890,702 B | 62,090,922 B | 29.35% |
| APK 内 arm64-v8a `librex_ffi.so` | 38,482,360 B | 12,660,344 B | 67.10% |

两个未签名 Release APK 内的 arm64-v8a `librex_ffi.so` 与 Release 交叉编译打包副本 SHA-256 一致，均为 `2ad90b26f5c8d3288469f0f9dabf947cfa850d5a747acd6dcacaada7d08ad28e`。Debug APK 同时打包 arm64-v8a 与 x86_64。

本轮复验覆盖 JVM 和 Rust 测试、本地 HTTP fixture 与 APK 静态校验。Android 真机及模拟器上的播放、HDMI 刷新率和音频路由验收待执行。Rust 回环视频代理覆盖渐进式 HTTP 和受控 HLS，对其他清单格式会返回错误。

---

## Round 2 复核闭环整改（CR-R2-1 / CR-R2-2 / P2 清理）

| 编号 | 整改内容 | 验证 |
|---|---|---|
| **CR-R2-1** | `crates/rex-core/src/rexscript/media.rs` 拆分 `classify_media_kind_for(..., is_subtitle)`：当 `lease.subtitle == true` 时保留 `#EXTM3U`/`mpegurl`/`dash+xml`/`text/html`/`<HTML`/`<MPD`/`[PLAYLIST]`/`<ASX` 与行首 URI 拒绝，跳过 `text/*` 全文 URL 子串嗅探，使 Aegisub `.ass`（`; http://www.aegisub.org/`）、`.vtt` 与 `.srt` 正常返回 200；同步在 `catalog.rs` 改为大小写无关 `identity` 检查。 | `rex-core` 集成测试覆盖 `.ass`（`text/x-ssa`）、`.vtt`（`Content-Encoding: IDENTITY`）与伪装 `text/html` 502。 |
| **CR-R2-2** | 1) `crates/rex-ffi/src/android_playback.rs` 对 `!is_same_origin` 的主视频 URL 执行 `validate_egress_url(&url, true)?`，并新增 `PlaybackTarget.allow_private_source = is_same_origin` 透传至 Android `SafeRedirectInterceptor`、`Media3Engine` 与 `GuardedMediaProxy`；2) `CatalogMediaPolicy::request` 以 `!same_origin(&self.catalog, source)` 初始化单调 `crossed_origin`，跨源后 `validate_target`/`client` 强制公网 HTTPS，且 `media.rs` 在 HLS 跨源时剥离 `catalog: None`；3) `SafeRedirectInterceptor` 引入单调 `crossedOrigin` 标志与 `allowPrivateSource` 守卫，彻底阻断非授权私有源直连与跨源后回跳私有源。 | `rex-core` 44/44、`rex-ffi` 7/7、`SafeRedirectInterceptorTest` 新增私有源直连与跨源回跳拦截单测全绿。 |
| **P2 清理** | 移除残留的 `android/core/native/src/main/jniLibs/`（~153 MB）；`ExternalImageUri.kt` 改为 `lowercase(Locale.ROOT)`；`RexCoreRepository.kt` `authorizedImageFile` 增加 `runCatching` 兜底。 | Debug & Release `librex_ffi.so` 重新交叉编译并校验 `PT_LOAD 0x4000`；4 个 APK 重打并通过 `verify-native.ps1` 与 `zipalign -c -P 16 4`（Release Mobile `62,348,176 B` / Release TV `62,074,538 B`）。 |
