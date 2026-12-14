# Rex for Windows — 多智能体协作与子代理分配规范

本项目采用「指挥官（主代理）+ 专职子代理」协作模式推进所有开发阶段（Phase 0–5 及后续迭代）。所有任务均须遵守以下子代理模型与职责分配规则：

## 1. 子代理角色与模型分配

| 角色 | 适用任务范围 | 指定 Provider / Model / 参数 | 降级策略 |
|---|---|---|---|
| **指挥官（Coordinator）** | 需求对齐、任务拆解、进度统筹、汇总验收、最终决策 | 主会话模型 | — |
| **代码审查 / 架构评审子代理** | 架构方案评审、关键技术选型把关、阶段代码 Review、安全性与边界检查 | **Google Antigravity** / `gemini-4-neon` (`thought_level: "extra"`)  | 当 Gemini 4 Neon 不可用时，降级至 **Google Antigravity** / `gemini-4-hydrogen` (`thought_level: "high"`) |
| **UI/UX 设计子代理** | 全部 UI/UX 视觉设计、布局规范、交互动效、组件设计与界面走查 | **Google Antigravity** / `claude-opus-5-5` (`thought_level: "high"`) | 当 Claude Opus 5.5 不可用时，降级至 **Google Antigravity** / `gemini-4-neon` (`thought_level: "xhigh"`) |
| **测试与排错子代理** | 单元/集成测试编写与执行、构建排错、运行时 Bug 定位与修复验证 | **Google Antigravity** / `gemini-4-hydrogen` (`thought_level: "high"`) | 若目标环境无 `gemini-4-hydrogen`，须先向用户确认替代模型后再派发，不得静默切换 |
| **简单检索与总结子代理** | 文档/依赖/API 资料检索、目录巡检、信息整理与摘要 | **Google Antigravity** / `gemini-4-hydrogen` (`thought_level: "high"`) | — |
| **远程 Mac 逆向分析子代理** | 在 `Neo的MacBook Air`（`/Users/neo/TestReverse`）上遵循 `reverse-engineer-anything` Skill 进行 Rex 静态/反汇编取证 | 远程环境 `Neo的MacBook Air`：**Google Antigravity** / `gemini-4-hydrogen` (`thought_level: "high"`) | — |
| **实现子代理（Implementation）** | 脚手架搭建、Rust 后端模块与 React 前端页面编码 | **Google Antigravity** / `gemini-4-hydrogen` (`thought_level: "high"`) | — |

## 2. 协作纪律

1. **规格驱动**：所有实现均以 [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) 与 `docs/specs/` 下的三份技术规格书为单一事实源（SSOT）。
2. **评审先行 / 闭环验收**：
   - 每个阶段涉及核心架构或高风险平台边界（如 Win32 HWND + libmpv 覆层、RexScript 同步桥、SMB 代理）时，先由架构评审子代理把关，再实施编码；
   - 实现完成后由测试与排错子代理验证编译与测试，再由代码审查子代理做终审。
3. **跨环境只读原则**：调用 `Neo的MacBook Air` 做 Rex 补充逆向时保持只读，不修改原 `/Users/neo/TestReverse` 文件。

## 3. 构建与发布流程（FaynoSync）

当用户要求「构建发布」时，无需重复确认基础配置，默认按以下已验证流程执行（如用户指定单平台、渠道或版本号，则以用户要求覆盖默认值）。

### 3.1 基础配置与产物映射

- **更新源 / 门户地址**：`https://updates.neo7.cn`（下载门户：`https://updates.neo7.cn/`）
- **应用名称（`app_name`）**：`Rex`（**严格区分大小写**，小写 `rex` 会返回 `HTTP 403`）
- **所有者（`owner`）**：`admin`（`GET /checkVersion` 必填，缺省会返回 `HTTP 400 wrong name of channel`；构建期可通过 `REX_UPDATE_OWNER` 覆盖）
- **默认发布渠道（`channel`）**：`beta`（服务端可选：`beta` / `stable`；构建期可通过 `REX_UPDATE_CHANNEL` 覆盖，App 内设置 → 关于支持随时切换并持久化至 `updates.channel`）
- **版本号来源**：发布前核对以下 6 处配置文件纯 SemVer（不带 `v`）一致（[scripts/publish-faynosync.ps1](./scripts/publish-faynosync.ps1) 会自动校验）：
  - `package.json`（`version`）
  - `src-tauri/Cargo.toml`（`version`）
  - `src-tauri/tauri.conf.json`（`version`）
  - `crates/rex-core/Cargo.toml`（`version`）
  - `crates/rex-ffi/Cargo.toml`（`version`）
  - `android/app/build.gradle.kts`（`versionName` 与递增的 `versionCode`）
- **环境变量与密钥纪律**（**严禁**写入仓库、作为子进程命令行参数传入、暴露到前端 JS bundle 或打印到日志；预签名 OSS URL 的查询参数亦不得输出到日志）：
  - `FAYNOSYNC_TOKEN`：**仅用于发布上传**（`Authorization: Bearer <token>`）；未配置时须通过 T3 Code `request_secret`（`delivery: "file"`）获取。**严禁**注入客户端。
  - `TEAM_UPDATE_TOKEN`：**客户端只读更新令牌**（`X-Update-Token: <token>`），仅在 Release 构建期注入（Windows 通过 Rust `option_env!`；Android 通过 `BuildConfig`，也可放在 gitignore 的 `android/local.properties` `team.update.token`），跨源 `302` 跳转阿里云 OSS 时自动剥离。
  - `TAURI_SIGNING_PRIVATE_KEY`（及可选 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`）：Windows Tauri Minisign 私钥路径或内容（默认本机仓库外路径 `%USERPROFILE%\.tauri\rex-updater.key`，空密码）；对应公钥已写入 `src-tauri/tauri.conf.json` 的 `plugins.updater.pubkey`。

| 目标端 | `platform` | `arch` | Updater | 默认发布产物路径 | 说明 |
|---|---|---|---|---|---|
| Windows 桌面端 | `windows` | `amd64` | `tauri`（默认，可显式传 `-WindowsUpdater manual`） | `target/release/bundle/nsis/Rex_<ver>_x64-setup.exe`（附 `.sig`） | 仅 NSIS `.exe`；带 `TAURI_SIGNING_PRIVATE_KEY` 构建时自动生成 `.sig` 并校验 `version:` |
| Android 移动端 | `android` | `arm64` | `manual` | `android/app/build/outputs/apk/mobile/release/app-mobile-release.apk` | `com.rex.android`（`arm64-v8a`） |
| Android TV 端 | `android-tv` | `arm64` | `manual` | `android/app/build/outputs/apk/tv/release/app-tv-release.apk` | `com.rex.android.tv`（`arm64-v8a`） |

> 注：
> - FaynoSync 无 `x86_64` 架构（返回 `HTTP 400 invalid arch parameter`），Windows 64 位客户端统一上报 `arch=amd64`（不使用 Tauri `{{arch}}` 占位符）。
> - `manual` updater 会将同一 `(app, version, platform, arch)` 下的对象统一重命名为 `Rex-<version><ext>`，且不允许同一扩展名（`.apk` 等，除 `nupkg`/`delta`/`blockmap`）重复；因此 Android Mobile 与 TV 分别挂在 `android` 与 `android-tv` 两个平台下，重复发布同一版本号会触发冲突。
> - Windows 启用 `updater=tauri` 上传前，需确保 FaynoSync 后台 `windows` 平台已添加 `tauri` 类型 updater；若后台暂仅启用 `manual`，可向 `publish-faynosync.ps1` 传 `-WindowsUpdater manual` 过渡（此时 Windows App 内会提示前往门户手动下载，拒绝安装未签名包）。

### 3.2 标准执行步骤

1. **构建 Windows NSIS Release 与 `.sig` 更新签名**（与 Android Rust 编译串行执行，避免争抢 Cargo `target/` 锁）：
   - 校验 `libmpv-2.dll`：`powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\fetch-libmpv.ps1`
   - 在当前会话内存中注入 `TEAM_UPDATE_TOKEN`、`TAURI_SIGNING_PRIVATE_KEY`（如 `Join-Path $env:USERPROFILE '.tauri\rex-updater.key'`）、`TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""`（及可选 `REX_UPDATE_CHANNEL`、`REX_UPDATE_OWNER`），执行：
     `pnpm tauri build --bundles nsis`
   - 确认同时生成 `Rex_<ver>_x64-setup.exe` 与 `Rex_<ver>_x64-setup.exe.sig`，且前端 `dist/` 中不含 `TEAM_UPDATE_TOKEN`。构建完成后立即清理会话环境变量。
2. **构建并校验 Android Mobile & TV Release**：
   - 编译 `rex-ffi` 与 UniFFI 绑定：`powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-android-rust.ps1 -Profile release`（自动检查 16 KB `0x4000` `PT_LOAD` 对齐）
   - 在当前会话内存中注入 `TEAM_UPDATE_TOKEN`（及可选 `REX_UPDATE_CHANNEL`、`REX_UPDATE_OWNER`），在 `android/` 下执行 `.\gradlew.bat assembleMobileRelease assembleTvRelease`（依赖本地忽略的 `android/keystore.properties`），完成后清理会话环境变量。
   - 原生库与 zipalign 校验（**在 PowerShell 会话内以数组传参**，勿用 `powershell -File ... -Apk a, b` 以免逗号后被当作 `-MpvAar`）：
     ```powershell
     & .\android\scripts\verify-native.ps1 -Apk @(
       'android\app\build\outputs\apk\mobile\release\app-mobile-release.apk',
       'android\app\build\outputs\apk\tv\release\app-tv-release.apk'
     )
     ```
   - 签名校验：使用 `$env:ANDROID_HOME\build-tools\<version>\apksigner.bat verify <apk>` 验证两个 APK 均返回 0。
3. **整理中文更新日志（`changelog`）**：
   - 基于最近一次 Git tag 之后的 commit（若尚无 tag 则基于全部提交）生成简明中文 Markdown 更新日志（保存为 UTF-8 无 BOM 临时文件）；若本次包含未提交工作区改动，须在日志中明确说明且不得擅自提交或打 tag。
4. **使用版本化脚本直传产物到 `https://updates.neo7.cn`**（若本机已安装 `faynoSync-cli` 也可使用）：
   - 预检（不发网络请求）：`& .\scripts\publish-faynosync.ps1 -DryRun`
   - **正式上传并自检**（优先 Presigned URL 三步直传：`POST /upload/init` `multipart/form-data` → `PUT` 直传阿里云 OSS 并校验 `ETag == MD5` → `POST /upload/complete`；Windows 默认以 `updater=tauri` 强制校验 `.sig` 中 `trusted comment` 绑定 `version:<ver>` 并上传 `data.signature`）：
     ```powershell
     & .\scripts\publish-faynosync.ps1 `
       -Channel beta `
       -ChangelogFile <utf8-changelog.md> `
       -TokenFile <secret-file-if-env-unset> `
       -VerifyDownload
     ```
     - 单平台发布可传 `-Targets windows` / `-Targets android,android-tv`；服务端 `windows` 尚未开启 `tauri` updater 时可传 `-WindowsUpdater manual`。
5. **发布后自检与汇报**：
   - `publish-faynosync.ps1` 会自动调用 `GET https://updates.neo7.cn/search?app_name=Rex`（UTF-8 解码）确认版本 `Published: true` 及各目标产物入库；加 `-VerifyDownload` 时会跟随 `302`（不转发 `Authorization`）抽检 `Range: bytes=0-1` 总字节数与 `ETag`。（注：若阿里云 OSS 仍走默认 `*.aliyuncs.com` 公网域名，`.apk` 下载会返回 `HTTP 400 ApkDownloadForbidden`，需在 OSS 绑定自定义 CNAME 域名解决。）
   - 向用户汇报：版本号、渠道、各平台/架构产物链接、文件大小、MD5/ETag 与 SHA-256 校验结果、Windows `.sig` 状态、APK 对齐与签名结果，以及下载门户地址 `https://updates.neo7.cn/`。

### 3.3 App 内自动更新要点

- **Windows（Tauri 2）**：位于 `src-tauri/src/updater.rs` 与 `src/components/settings/panes/AboutPane.tsx`；Rust 侧用 `X-Update-Token` 请求 `/checkVersion?...&arch=amd64&updater=tauri&owner=admin`，跨源 `302` 单调剥离令牌，通过 `validate_egress_url` + `ValidatedDnsResolver` 防 SSRF（直连/TUN 代理可用，显式 HTTP/SOCKS 系统代理环境可改从门户手动下载），下载后规范化 manifest 并调用 `tauri-plugin-updater` 验证 Minisign 签名与版本号再以 NSIS `passive` 模式安装。空渠道返回 `HTTP 400 no matching documents found` 时按「已是最新」处理；遇到未签名 `manual` 响应时仅提示门户链接、拒绝安装。
- **Android（Mobile + TV）**：位于 `android/core/network/.../AppUpdateClient.kt`、`android/app/.../AndroidAppUpdater.kt`、`ApkUpdateVerifier.kt` 与双端关于页；按次创建 `SafeRedirectInterceptor` 客户端避免 DNS 永久缓存并跨源 `302` 剥离 `X-Update-Token`、流式计算 SHA-256（支持 `ATOMIC_MOVE` 降级）、安装前校验 `packageName` / 宣告 `versionName` 绑定 / SemVer 防降级 / 活跃签名证书 SHA-256 指纹，并通过 `REQUEST_INSTALL_PACKAGES` + `FileProvider`（`cacheDir/updates/`）拉起系统安装器。

## 4. README 撰写与维护

新增或更新根目录 README.md 时，遵循 [README Polish & Visual Showcase Workflow](https://raw.githubusercontent.com/yunwuneo/skills/refs/heads/main/dev/readme/SKILLS.md)。

1. **以现状为准。** 从源码、版本配置、构建脚本和已有 CI 核对版本、支持平台、协议、功能边界与产物名称。区分源码版本和已发布版本，注明仍有限制的能力。下载区只使用已核验的公开入口。
2. **保留声明。** 现有法律声明、商标说明和警告原文及位置保持不变。已有置顶声明时，简介、徽章、导航和截图均放在其后。
3. **优先呈现用户需要的信息。** 用一句话说明用途，配 3–5 个统一的 `flat-square` 徽章及一行导航。用简短的特性表、界面截图、安装步骤和兼容性表组织内容，将开发、构建与测试命令放入 `<details>`。
4. **截图须可复核。** 用当前版本界面和脱敏演示数据采集截图，统一同组的主题与界面状态。深浅色主图采用相同数据和布局，通过 `<picture>` 随阅读主题切换。桌面截图采用两列，手机竖图采用三列并限制展示宽度。截图保存到 `docs/screenshots/`。采集时避免错误横幅、更新提示与个人通知，保持生产源码原样。README 和截图均不得包含内部更新接口、私有地址、令牌、真实账号凭据或个人路径。
5. **提交前核对 GitHub 渲染。** 检查相对路径、段落锚点、图片、表格列数、HTML 闭合及 `<details>` 空行。逐张检查截图并清理临时工具和文件，同时保留工作区原有改动。
