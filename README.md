# Rex

> [!IMPORTANT]
> 原版 **Rex** 是一款 macOS / iOS / Apple TV 应用。本项目是面向 Windows 与 Android（手机、平板与 TV）的独立移植版本，**与原版 Rex 官方没有任何关联，也无意冒充官方版本**；本客户端仅同样接入 Drivemby 服务，并提供与 Rex 一致的使用链路，特此说明以避免不必要的误解或纠纷。

<div align="center">
  <p><strong>在 Windows、Android 手机和平板、Android TV 上浏览媒体库、追剧与播放。</strong></p>
  <p>Windows 使用 Tauri 2、React 和 libmpv，Android 使用 Compose、Media3 和 libmpv，三端共享 Rust 核心。</p>
  <p>
    <img src="https://img.shields.io/badge/源码版本-0.1.1-2563eb?style=flat-square" alt="源码版本 0.1.1">
    <img src="https://img.shields.io/badge/Windows-x64-334155?style=flat-square" alt="Windows x64">
    <img src="https://img.shields.io/badge/Android%20%2F%20TV-8.0%2B-15803d?style=flat-square" alt="Android 和 Android TV 8.0 或以上">
  </p>
  <p><a href="#核心特性">核心特性</a> · <a href="#界面预览">界面预览</a> · <a href="#下载安装">下载安装</a> · <a href="#兼容性">兼容性</a> · <a href="#开发与构建">开发与构建</a></p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./docs/screenshots/windows-home-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="./docs/screenshots/windows-home-light.png">
    <img src="./docs/screenshots/windows-home-light.png" alt="Rex Windows 首页，展示演示媒体库的推荐影片和海报列表" width="1360">
  </picture>
</div>

## 核心特性

<table>
  <tr>
    <td width="50%" valign="top"><strong>媒体库</strong><br>连接 Drivemby 或自定义 Emby 服务器，浏览电影和剧集，查看续播、待看和收藏。</td>
    <td width="50%" valign="top"><strong>首页画板</strong><br>在 Windows 选择栏目来源与布局，自定义海报墙，并导入或导出画板。</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><strong>播放控制</strong><br>切换音轨和字幕，调节倍速和字幕延迟。Android 可在 Media3 与 libmpv 之间切换。</td>
    <td width="50%" valign="top"><strong>RexScript 模块</strong><br>使用兼容模块扩展浏览、搜索、播放资源、字幕与弹幕，具体入口由模块提供。</td>
  </tr>
</table>

## 界面预览

### Windows

<table>
  <tr>
    <td width="50%" valign="top" align="center"><img src="./docs/screenshots/windows-detail.png" alt="Windows 影片详情"><br><strong>影片详情</strong><br><sub>查看影片信息、播放入口和相似作品。</sub></td>
    <td width="50%" valign="top" align="center"><img src="./docs/screenshots/windows-watching.png" alt="Windows 在看页面"><br><strong>在看</strong><br><sub>从上次的播放进度继续观看。</sub></td>
  </tr>
  <tr>
    <td width="50%" valign="top" align="center"><img src="./docs/screenshots/windows-board-editor.png" alt="Windows 首页画板编辑器"><br><strong>首页画板编辑</strong><br><sub>调整栏目布局、顺序和显示状态。</sub></td>
    <td width="50%" valign="top" align="center"><img src="./docs/screenshots/windows-about.png" alt="Windows 关于 Rex 设置页"><br><strong>关于 Rex</strong><br><sub>查看应用版本与运行时信息，选择更新渠道。</sub></td>
  </tr>
</table>

Windows 截图使用演示媒体库，影片为虚构示例，配图来自 [Unsplash](https://unsplash.com/)。

## 下载安装

| 平台 | 架构 | 本地构建产物 |
| --- | --- | --- |
| Windows | x64 | `Rex_0.1.1_x64-setup.exe`（NSIS 安装程序） |
| Android 手机和平板 | arm64-v8a | `app-mobile-release.apk` |
| Android TV | arm64-v8a | `app-tv-release.apk` |

安装包可从项目分发方提供的入口获取，也可按下文从源码构建。

1. 安装适合设备的版本。Android TV 请选择 TV 版，可用遥控器方向键操作。
2. 在「资源库」添加 Drivemby 或自定义 Emby 服务器，并使用对应账号登录。也可添加 SMB 共享来浏览 NAS 上的文件。
3. 打开一个媒体条目开始播放。Windows 版还可以在「资源库」添加本地文件夹。

> [!NOTE]
> 本地构建 Android Release APK 时需配置签名才能安装。Windows 随更新包生成的 `.sig` 用于应用内更新校验。

## 兼容性

| 能力 | 支持范围 |
| --- | --- |
| 媒体源 | 三端可连接 Drivemby、自定义 Emby 和 SMB 共享。Windows 可添加本地文件夹。 |
| Android 安装 | Android 与 Android TV 最低要求 Android 8.0（API 26）。Release APK 面向 arm64-v8a。Debug APK 也支持 x86_64。 |
| 播放引擎 | Windows 使用 libmpv，Android 手机和平板及 TV 提供 Media3 和 libmpv。硬解、HDR 与音频直通取决于引擎、设备及片源。 |
| RexScript | 兼容目标为引擎 API `0.0.6`。加密的 `REXENC` 模块和私有播放器桥当前不可用。 |

## 开发与构建

<details>
<summary>Windows 桌面端</summary>

准备 Node.js、pnpm、Rust MSVC 工具链、Visual Studio C++ Build Tools 和 WebView2 Runtime。在仓库根目录执行以下命令。

```powershell
pnpm install --frozen-lockfile
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\fetch-libmpv.ps1
pnpm tauri dev
```

构建 NSIS 安装程序。使用当前更新签名配置生成 Release 时，需提供对应的 Tauri 更新签名私钥。

```powershell
pnpm tauri build --bundles nsis
```

</details>

<details>
<summary>Android 手机、平板与 TV</summary>

以下命令在 Windows 上运行。准备 JDK 17、Android SDK 36、NDK `27.2.12479018`、Rust、`cargo-ndk` 和主机 LLVM。若 LLVM 位于非默认路径，将 `LIBCLANG_PATH` 指向包含 `libclang.dll` 的目录。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-android-rust.ps1 -Profile debug
Set-Location android
.\gradlew.bat assembleMobileDebug assembleTvDebug
```

构建 Release 时，在仓库根目录用 `-Profile release` 生成 Rust 库，再在 `android/` 下配置本地 `keystore.properties` 并运行 `.\gradlew.bat assembleMobileRelease assembleTvRelease`。

</details>

<details>
<summary>本地测试</summary>

在仓库根目录执行以下命令。

```powershell
pnpm test
pnpm build
cargo test --workspace
```

生成 Debug Rust 库和 UniFFI 绑定后，在 `android/` 下执行以下命令。

```powershell
.\gradlew.bat testMobileDebugUnitTest testTvDebugUnitTest
```

</details>

- [系统架构](./docs/ARCHITECTURE.md)
- [媒体源规格](./docs/specs/01-drivemby-and-sources.md) · [RexScript 规格](./docs/specs/02-rexscript-runtime.md) · [播放器规格](./docs/specs/03-ui-ux-and-player.md) · [Android 与 TV 规格](./docs/specs/04-android-and-tv.md)

## 第三方许可与声明

本产品使用 TMDB API，但未经 TMDB 认可或认证（This product uses the TMDB API but is not endorsed or certified by TMDB）。

本项目为独立的 Windows 与 Android 移植版本，与原版 macOS / iOS / Apple TV 端 Rex 应用及官方团队无任何关联，亦无意冒充官方版本，仅以兼容方式连接 Drivemby 服务并提供一致的使用链路。

- [libmpv](./src-tauri/resources/libmpv.LICENSE.txt)
- [Cheerio](./src-tauri/resources/cheerio.LICENSE.txt)
- [Anime4K](./src-tauri/resources/shaders/Anime4K.LICENSE.txt)
