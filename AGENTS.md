# Rex for Windows — 协作与工程规范

本项目为基于 Tauri 2 + React + libmpv（Windows）与 Compose + Media3 + libmpv（Android / Android TV）、三端共享 Rust 核心的媒体客户端。

## 1. 公开开发与协作规范（Online Skills，按需加载）

本项目遵循公开 `skills` 仓库的通用规范，**不要将全文抄录进本文件**，而是在触发对应场景时通过 HTTP 客户端直接拉取原文（Linux/macOS 用 `curl -fsSL`，Windows PowerShell 必须用 `curl.exe -fsSL`；**禁止用网页搜索摘要代替原文**）：

- **多代理协作与模型路由规范**：`https://raw.githubusercontent.com/yunwuneo/skills/refs/heads/main/dev/sub-agents/SKILLS.md`
  - **触发时机**：主会话在首次派发子代理或规划多代理协作前，拉取一次原文并按其角色路由与验收规范执行；若子代理运行在无网络沙箱中，由主会话在任务书中传递所需规则片段。
- **README 撰写与截图验收规范**：`https://raw.githubusercontent.com/yunwuneo/skills/refs/heads/main/dev/readme/SKILLS.md`
  - **触发时机**：仅在编写、重构或审查 `README.md` 及截图时拉取原文。

**优先级与容错**：本文件保留的项目专属技术栈、目录边界、构建命令与安全约定优先级高于通用 Skill；若因网络原因拉取失败，应明确向用户说明，禁止凭记忆臆造路由规则或规范细节。

## 2. 本项目专属架构与协作约定

1. **规格驱动（SSOT）**：所有实现均以 [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) 与 `docs/specs/` 下的三份技术规格书为单一事实源。
2. **高风险边界评审与闭环验收**：
   - 涉及核心架构或高风险平台边界（如 Win32 HWND + libmpv 覆层、RexScript 同步桥、SMB 代理）时，先由架构评审子代理把关，再实施编码；
   - 实现完成后由测试与排错子代理验证编译与测试，再由代码审查子代理做终审。

## 3. 跨服务器运维文档查询（Server Docs API，可选能力）

仅当当前环境配置了 `SERVER_DOCS_API_URL` 与 `SERVER_DOCS_API_TOKEN`（来自系统环境变量或被 `.gitignore` 忽略的本地 `.env`）时，才在开发、部署、联调或排障需要核实服务器架构、端口占用、反代域名、FRP/Tailscale 拓扑或已有服务路径时按需查询运维文档中心，**禁止猜测未核实的服务器配置**。

- **缺省静默跳过（强制）**：
  - 若环境变量与本地 `.env` 中均未同时配置 `SERVER_DOCS_API_URL` 与 `SERVER_DOCS_API_TOKEN`，**直接忽略并静默跳过本能力**，仅基于仓库本地文件工作，不要向协作者或外部用户索要凭据。
  - 仅当用户明确要求针对私有服务器执行部署/运维/发布操作且缺少凭据时，才提示用户补充配置。
- **鉴权与安全红线（强制）**：
  - **严禁**使用文件读取工具（如 `read_file` / `cat`）查看 `.env` 内容并将其输出到上下文或命令行中；
  - 应通过单条命令在进程内部静默加载 `.env` 并传递 `Authorization: Bearer` 请求头（例如使用 `curl.exe` 的临时配置 / stdin `-K -` 或脚本内存变量），**严禁**将 Token 硬编码、写入受版本控制的文件、打印到日志或回复内容中。
  - **只读原则**：该 API 仅用于 `GET` 只读查询（不含任何密钥/凭据），仅获取架构与配置基线。
- **按需检索方式（避免全量拉取，对参数做 URL 编码）**：
  - Windows PowerShell 注意使用 `curl.exe`（不要用 PowerShell 的 `curl` 别名），且不要使用 bash 风格的行尾 `\` 续行。
  1. **定位文件列表**（可选 `prefix` 过滤，如 `servers/`、`docs/`）：

     `GET <SERVER_DOCS_API_URL>/files?prefix=servers/`
  2. **关键词检索**（查询端口、域名、服务名等，支持 `prefix` 与 `limit`）：

     `GET <SERVER_DOCS_API_URL>/search?q=<keyword>`
  3. **读取指定文档**（加 `raw=true` 直接获取 Markdown 原文）：

     `GET <SERVER_DOCS_API_URL>/file?path=docs/topology.md&raw=true`
- **常用入口索引**：
  - `README.md`：全量服务器资产总表与导航
  - `docs/topology.md`：跨主机网络与流量拓扑（Tailscale/Headscale、FRP、反代）
  - `docs/conventions.md`：目录规范、端口规划与安全约定
  - `servers/<host>/`：单机基线、服务端口清单（`services.md`）与入口路由（`ingress.md`）

## 4. 构建与发布流程（FaynoSync）

当用户要求「构建发布」时，无需重复确认基础配置，默认按以下已验证流程执行（如用户指定单平台、渠道或版本号，则以用户要求覆盖默认值）。发布服务地址与门户地址如需核实，按需通过 Server Docs API 查询或由脚本参数/环境变量传入。

### 4.1 基础配置与产物映射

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
  - `TEAM_UPDATE_TOKEN`：**客户端只读更新令牌**（`X-Update-Token: <token>`），仅在 Release 构建期注入（Windows 通过 Rust `option_env!`；Android 通过 `BuildConfig`，也可放在 gitignore 的 `android/local.properties` `team.update.token`），跨源 `302` 跳转对象存储时自动剥离。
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

### 4.2 标准执行步骤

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
4. **使用版本化脚本直传产物**（若本机已安装 `faynoSync-cli` 也可使用）：
   - 预检（不发网络请求）：`& .\scripts\publish-faynosync.ps1 -DryRun`
   - **正式上传并自检**（优先 Presigned URL 三步直传：`POST /upload/init` `multipart/form-data` → `PUT` 直传对象存储并校验 `ETag == MD5` → `POST /upload/complete`；Windows 默认以 `updater=tauri` 强制校验 `.sig` 中 `trusted comment` 绑定 `version:<ver>` 并上传 `data.signature`）：
     ```powershell
     & .\scripts\publish-faynosync.ps1 `
       -Channel beta `
       -ChangelogFile <utf8-changelog.md> `
       -TokenFile <secret-file-if-env-unset> `
       -VerifyDownload
     ```
     - 单平台发布可传 `-Targets windows` / `-Targets android,android-tv`；服务端 `windows` 尚未开启 `tauri` updater 时可传 `-WindowsUpdater manual`。
5. **发布后自检与汇报**：
   - `publish-faynosync.ps1` 会自动调用 `GET <FaynoSync_API>/search?app_name=Rex`（UTF-8 解码）确认版本 `Published: true` 及各目标产物入库；加 `-VerifyDownload` 时会跟随 `302`（不转发 `Authorization`）抽检 `Range: bytes=0-1` 总字节数与 `ETag`。（注：若阿里云 OSS 仍走默认 `*.aliyuncs.com` 公网域名，`.apk` 下载会返回 `HTTP 400 ApkDownloadForbidden`，需在 OSS 绑定自定义 CNAME 域名解决。）
   - 向用户汇报：版本号、渠道、各平台/架构产物链接、文件大小、MD5/ETag 与 SHA-256 校验结果、Windows `.sig` 状态、APK 对齐与签名结果，以及下载门户地址。

### 4.3 App 内自动更新要点

- **Windows（Tauri 2）**：位于 `src-tauri/src/updater.rs` 与 `src/components/settings/panes/AboutPane.tsx`；Rust 侧用 `X-Update-Token` 请求 `/checkVersion?...&arch=amd64&updater=tauri&owner=admin`，跨源 `302` 单调剥离令牌，通过 `validate_egress_url` + `ValidatedDnsResolver` 防 SSRF（直连/TUN 代理可用，显式 HTTP/SOCKS 系统代理环境可改从门户手动下载），下载后规范化 manifest 并调用 `tauri-plugin-updater` 验证 Minisign 签名与版本号再以 NSIS `passive` 模式安装。空渠道返回 `HTTP 400 no matching documents found` 时按「已是最新」处理；遇到未签名 `manual` 响应时仅提示门户链接、拒绝安装。
- **Android（Mobile + TV）**：位于 `android/core/network/.../AppUpdateClient.kt`、`android/app/.../AndroidAppUpdater.kt`、`ApkUpdateVerifier.kt` 与双端关于页；按次创建 `SafeRedirectInterceptor` 客户端避免 DNS 永久缓存并跨源 `302` 剥离 `X-Update-Token`、流式计算 SHA-256（支持 `ATOMIC_MOVE` 降级）、安装前校验 `packageName` / 宣告 `versionName` 绑定 / SemVer 防降级 / 活跃签名证书 SHA-256 指纹，并通过 `REQUEST_INSTALL_PACKAGES` + `FileProvider`（`cacheDir/updates/`）拉起系统安装器。
