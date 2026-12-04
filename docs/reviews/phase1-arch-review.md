Requested model claude-opus-5-5; the provider reported running claude-opus-5-5-high.

# Phase 1 编码前架构评审：持久化、凭据库、Drivemby、SMB 回环代理与 Phase 0 L1–L6 加固

**结论：有条件通过（Conditional Approve）。** 五个模块的方向都可以落地。但 §0 里的 9 项会影响后续接口形状，开工前必须先定下来。§1–§7 是每个模块的具体定案和实现边界，§8 是验收清单。

我读了 `docs/ARCHITECTURE.md`、`docs/specs/01-drivemby-and-sources.md`、`docs/reviews/phase0-remediation.md` 和 `src-tauri/src/player/*`。L1–L6 的原始定义来自 [Phase 0 代码复核线程](t3-thread://v2/ea6b3e51-f585-41d1-baff-171612a08201/thread:delegated-task:command%3Amcp%3Ac8678fb3-923d-4137-97be-c83ce9a7f6af%3Adelegate-task%3A40a38e00-e539-477d-bb97-21775cee5a0a)。本次没有修改任何文件。

---

## 0. 开工前必须先定的 9 项

| # | 定案 | 原因 |
|---|---|---|
| B1 | 新增 Rust 侧的 **`PlaybackCoordinator`**。前端只调用 `playback_start_item({catalogId,itemId,mediaSourceId?,startTicks?})`，取 `PlaybackInfo`、选源、申请代理租约、构造 `loadfile` 全在 Rust 完成。现有 `player_load_media(url)` 降级为只处理用户自己选的本地文件（`playback_open_local`）。 | 目前任何窗口都能把任意 URL 交给 mpv（[mod.rs:603](C:/Users/zewen/repos/rex-windows/src-tauri/src/player/mod.rs:603)），这样无法区分来源，也无法把进度上报和代次绑定。 |
| B2 | actor 新增一条**进程内生命周期事件通道**（`PlayerLifecycle`），只发给 Rust 端，不经过前端 Channel。每个代次（gen）只发一次 `Ended`，且必须在 `begin_load` 和 `on_stop_requested` **清空快照之前**发出，带上旧代次的最后位置。 | 现在 `on_stop_requested` 和 `begin_load` 会把 `position` 清零（[actor.rs:372](C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs:372)）。换集或关闭时，旧代次的位置会丢，`Stopped` 也就无从上报。 |
| B3 | `MediaOrigin` 只能在 Rust 里构造，**不实现 `Deserialize`**。它作为 `ActorCommand::LoadMedia` 的必填字段，由 `validate_media_target(target, &origin)` 按 §6.6 的矩阵校验。 | 这是 L4 的核心：前端或插件不能声称自己是“本机来源”，以此防止 NTLM 哈希泄露。 |
| B4 | 凡是 64 位的 ticks 和字节数，跨 IPC 时**一律用十进制字符串**，Rust 端用 newtype 加 serde 自动转换。持久化和上报服务器都用 `i64` ticks；`f64` 秒只给 UI 显示。 | 防止精度丢失，并且和规格 §3.1 一致。 |
| B5 | IPC 错误统一为 `AppError {code, message, retryable, details}`，`code` 用点号分隔的命名空间（如 `library.drivemby.shareMissing`、`drivemby.passwordInvalid`、`smb.credentialConflict`）。不再返回裸 `String`。 | 前端要按错误码给出引导，比如共享缺失时预填表单、密码失效时跳转设置页。 |
| B6 | 回环代理的令牌放在 **URL 路径**里。所以 M4 的 `sanitize_log_message` 要扩展到路径段 `/v1/s/<token>`，以及 `Token="…"` 和 `Pw` 字段。`PlayerSnapshot.source_url` 改为只给出**脱敏后的展示串**。 | 目前快照会把原始 URL 推给覆层 WebView 并写进日志（[actor.rs:381](C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs:381)）。签名的 CDN 链接或代理令牌会因此泄露。 |
| B7 | 访问 Drivemby API 的 reqwest 客户端**不允许跨源跟随重定向**。图片 302 跳到 CDN 时，手动用不带令牌的客户端跟随。 | reqwest 跨源重定向时只剥离 `Authorization`、`Cookie` 等标准头，**不会**剥离 `X-Emby-Token` / `X-Emby-Authorization`。 |
| B8 | 图片经 Tauri 自定义协议（如 `rex-img://{catalog}/{item}/{type}/{idx}?tag=`）由 Rust 取回并缓存。DOM 里**绝不出现**带令牌或 `api_key` 的图片 URL。 | 令牌不能进 WebView、历史记录或开发者工具。 |
| B9 | 应用退出顺序固定为：结束当前播放会话并落库 → 尽力发送 `Stopped`（≤1.5s）→ 关闭代理 → 拆除播放器（≤3s）→ 关闭数据库。总时长受现有 5s 看门狗约束。 | 退出路径会用到 `std::process::exit`，所以这一前置顺序必须明确。 |

---

## 1. 横切架构

```mermaid
flowchart LR
  FE["前端 main / settings / player"] -->|invoke| CMD["Tauri 命令（校验窗口 label）"]
  CMD --> PC["PlaybackCoordinator"]
  CMD --> DM["DrivembyRegistry（每个 catalog 一个会话）"]
  CMD --> ST["Db（写线程 + 只读池）"]
  PC --> DM
  PC --> SMB["SmbResolver + SmbSessionManager"]
  PC --> PX["LoopbackProxy 127.0.0.1"]
  PC -->|"LoadMedia + MediaOrigin"| ACT["mpv-actor"]
  ACT -->|"PlayerLifecycle（进程内）"| PC
  PC --> OB["SyncOutbox worker"]
  OB --> DM
  DM --> SEC["SecretStore（CredMan / DPAPI）"]
  SMB --> SEC
```

- **托管状态**：在 `setup` 里同步打开数据库并跑完迁移（很快）。迁移失败时弹出致命错误对话框，不能静默继续。之后 `.manage()` 依次注册 `Db`、`SecretStore`、`DrivembyRegistry`、`SmbSessionManager`、`LoopbackProxy`（首次 SMB 播放时才启动）和 `PlaybackCoordinator`。
- **命令权限**：Tauri 2 的应用命令默认对所有窗口开放。做法是在 `build.rs` 里用 `AppManifest::commands` 生成权限，再按窗口写 capabilities：`player` 窗口只给播放控制；`secrets_*`、`smb_share_*`、`drivemby_login` 只给 `settings` 和 `main`。命令内部还要像 `player_attach` 一样再检查一次 `window.label()`。
- **类型生成（建议）**：用 `specta` 或 `ts-rs` 从 Rust 生成 TS 类型，在类型上强制标注 ticks 和字节数为 `string`。

---

## 2. SQLite 持久化与配置单一真源（`storage/`）

### 2.1 连接模型（定案）

- **一个专用写线程 `db-writer`**，独占唯一的读写连接。接口是 `db.write(|tx| -> Result<R>).await`：闭包通过 crossbeam 发过去，结果用 oneshot 返回。写事务一律 `BEGIN IMMEDIATE`。
- **只读连接池**：2 个连接，打开方式为 `SQLITE_OPEN_READ_ONLY` 加 `PRAGMA query_only=ON`。接口是 `db.read(|conn| …).await`，内部走 `spawn_blocking`。
- **几条铁律**：
  - 连接不能跨 `.await` 持有。
  - 事务里不能有任何网络 I/O。
  - 闭包必须是 `'static + Send`，内部不调用异步代码。
  - 不使用 `Mutex<Connection>` 共享连接：`Connection` 是 `Send` 但不是 `Sync`，加锁共享会把阻塞带进 async。
- **每个连接都要设置的 PRAGMA**：`foreign_keys=ON`（按连接生效，必须每条都设，且在事务外设）、`busy_timeout=5000`、`synchronous=NORMAL`、`temp_store=MEMORY`、`trusted_schema=OFF`。`journal_mode=WAL` 在建库时设一次，它会持久保存。另设固定的 `application_id`。
- **库文件位置**：`app_local_data_dir()/rex.db`，即 `%LOCALAPPDATA%`，不放漫游目录。WAL 模式加 `synchronous=NORMAL` 时，进程崩溃或 `process::exit` 都不会丢已提交的事务；只有断电才可能丢最近一个事务，这个风险可以接受。
- **建议**：把 `media_items` 和图片索引这类纯缓存放进单独的 `cache.db`。结构变化时直接删库重建，不进入正式迁移，也让主库的 WAL 保持小而稳定。

### 2.2 迁移策略

- 用 `PRAGMA user_version` 记版本，迁移脚本是内嵌的有序 SQL 数组，每个迁移在一个事务里执行。
- 已发布的迁移不再修改。
- 打开时如果发现 `user_version` 比代码支持的最新版本还新，按**降级保护**处理：拒绝写入，并提示用户升级应用。
- 已有库升级前先 `VACUUM INTO 'rex.db.bak-v{n}'` 做备份。
- 测试要求：从 0 一次迁到最新，和逐步迁移得到的结构完全一致（对比 `sqlite_schema`）。

### 2.3 表结构要点

时间统一为 `INTEGER` 类型的 UTC Unix 毫秒，列名以 `_at` 结尾。ticks 列以 `_ticks` 结尾，字节数以 `_bytes` 结尾，类型都是 `INTEGER`。

| 表 | 主键 / 约束 | 关键列 |
|---|---|---|
| `catalogs` | `id TEXT`（UUID） | `kind CHECK('drivemby')`、`name`、`server_url`、`latest_server_url`、`backup_urls_json`、`user_name`（邮箱）、`user_id`、`server_id`、`device_id`（**每个 catalog 一个**，与 Rex `CatalogRecord.deviceID` 一致）、`password_ref`、`token_ref`、`auth_state CHECK('ok','needs_login','password_invalid')`、`prefer_original_strm`、`rev`、`created_at`、`modified_at`、`deleted_at` |
| `smb_shares` | `id`；`UNIQUE(host_norm,port,share_norm,root_path_norm)` | `auth_mode CHECK('system','password','guest')`、`user_name`、`domain`、`secret_ref`、`aliases_json`、`rev` |
| `agent_bindings` | `id`；`agent_id UNIQUE`；外键到 `catalog_id` | `token_ref`、`account_email`、`heartbeat_sec`、`scrape_folders_json`、`sync_state_json`、`rev`。Phase 1 只建表 |
| `agent_nodes` | `(binding_id, ref)` `WITHOUT ROWID`；外键 `ON DELETE CASCADE` | `parent_ref`、`name`、`is_dir`、`size_bytes`、`mtime_s`、`signature` |
| `media_items`（缓存） | `(catalog_id, item_id)` | 常用索引列，加上 `payload_json`（原始响应）和 `fetched_at` |
| `user_media_state` | `(catalog_id, item_id)` | `is_favorite`、`is_watchlisted`、`played`、`play_count`、`position_ticks`、`last_played_at`、`hidden_from_resume`、`server_synced_at`、`dirty_mask` |
| `playback_events` | `id`；`session_uuid UNIQUE` | `media_source_id`、`play_session_id`、`started_at`、`ended_at`、`start_ticks`、`end_ticks`、`runtime_ticks`、`end_reason`、`completed` |
| `sync_outbox`（**新增**） | `id`；`dedupe_key UNIQUE` | `catalog_id`、`kind`（progress / stopped / favorite / played / watchlist / hide_resume）、`item_id`、`payload_json`、`attempts`、`next_attempt_at`、`last_error` |
| `track_selections` | `(catalog_id, item_id, media_source_id)` | 记录语言和名称（**不存 mpv 的 track ID**）、`subtitle_delay_ms` |
| `skip_segments` | `id` | `kind CHECK('intro','credits','clips')`、`anchor CHECK('absolute','fromEnd')`、`start_ticks`、`end_ticks`，以及 `CHECK(start_ticks>=0 AND end_ticks>start_ticks)` |
| `app_settings` | `key TEXT` | `value_json`、`rev`、`modified_at` |

**`rev` 乐观并发**：

- 只用于用户可编辑的配置表（`catalogs`、`smb_shares`、`agent_bindings`、`app_settings`）。
- 更新语句为 `UPDATE … SET …, rev=rev+1 WHERE id=? AND rev=?`；若 `changes()==0`，返回 `AppError{code:"storage.conflict", details:{currentRev}}`。
- 写入成功后 `emit("settings://changed", {key, rev})` 通知**所有窗口**。前端 store 只是镜像，不是真源。
- `app_settings` 的 key 采用**白名单**，每个 key 都有对应的强类型 serde 结构，在 Rust 端校验后才写入。拒绝写入未知 key。

### 2.4 Rust ↔ TS 的 64 位约定

- Rust 端定义 `pub struct Ticks(i64)` 和 `pub struct Bytes(u64)`，serde 序列化成字符串。反序列化**只接受字符串**；IPC 入参如果传来数字，按非法参数拒绝。
- TS 端用 `type TicksStr = string & {__brand:'ticks'}`，换算用 BigInt：`Number(BigInt(t) / 10_000n) / 1000`。
- Emby JSON 是另一个边界，必须宽松：`RunTimeTicks`、`Size` 要同时接受 i64、u64、f64（四舍五入）和字符串。
- `rev` 可以用 number，但 Rust 端要保证它不超过 2^53。
- 所有 ID 在 IPC 中一律是字符串。

---

## 3. Windows 凭据库（`storage/secrets.rs`）

| 项 | 定案 |
|---|---|
| API | 直接调用 Win32（`windows` crate 的 `Win32_Security_Credentials` feature）：`CredWriteW`、`CredReadW`、`CredDeleteW`、`CredEnumerateW`、`CredFree`。**不用 `keyring` crate**：它把密码存成 UTF-16，容量减半，而且 TargetName 格式不受我们控制。 |
| 类型 / 持久化范围 | `CRED_TYPE_GENERIC` 加 `CRED_PERSIST_LOCAL_MACHINE`。这个范围仍是“当前用户、当前机器”，不会随漫游配置文件同步。**不使用 `ENTERPRISE`**。 |
| TargetName 命名 | `RexWindows/v1/{kind}/{opaqueId}`，`kind` 取 `drivemby-password`、`drivemby-token`、`smb-password`，以后再加 `pan115-refresh` 等。`opaqueId` 只用 catalog 或 share 的 UUID，**不放邮箱或主机名**，因为控制面板里可以直接看到 TargetName。`UserName` 填固定的 `rex`。`Comment` 可以写一个不含秘密的友好名，比如“Drivemby · 资源库A”。 |
| 编码与上限 | 凭据内容用 `[version:u8][UTF-8 bytes]` 格式。`CRED_MAX_CREDENTIAL_BLOB_SIZE = 2560`，我们设硬上限 **2048 字节**留余量。超过上限的秘密改用 `CryptProtectData`（用户范围，额外熵为“应用常量 + secret id”）加密后存入 SQLite 的 `secret_blobs` 表。**不要把一个秘密拆成多条凭据**，多条写入无法保证原子性。Emby 令牌和连接密码通常远小于上限；115、光鸭的 JWT 有可能超过。 |
| 和数据库的写入顺序 | 新建时先写凭据、再提交数据库行。删除时先删数据库行、再删凭据。启动时用 `CredEnumerateW("RexWindows/v1/*")` 扫一遍，清理没有被引用的孤儿凭据。轮换令牌时直接用 `CredWriteW` 覆盖同一个 TargetName，单个 target 的覆盖是原子的。 |
| 错误模型 | `SecretError::{NotFound(1168) → 状态改为 needs_login; Unavailable(1312 ERROR_NO_SUCH_LOGON_SESSION 等) ; TooLarge ; Os(u32)}`。遇到 `Unavailable` 时，秘密只在**本次运行的内存**中保留，同时提示用户；**严禁降级写成明文文件**。 |
| 内存卫生 | 秘密用 `Zeroizing<String/Vec<u8>>` 或 `secrecy` 包装，不实现 `Debug` 输出。`CredReadW` 读完立刻复制出来并 `CredFree`。秘密不会经 IPC 回传，前端只拿到 `hasPassword: bool`。密码作为登录入参时，在 Rust 端接收后立即包装成 `Zeroizing`。 |

---

## 4. Drivemby Emby 兼容客户端（`drivemby/`）

### 4.1 HTTP 客户端

- reqwest 配置：`default-features=false`，开启 `rustls-tls`（配合平台证书验证器，以兼容企业根证书）、`json`、`gzip`、`brotli`、`stream`。
- 超时：连接 10s，普通请求 20s，`PlaybackInfo` 15s。
- 系统代理：要实测 reqwest 能否读到 Windows 系统代理，读不到就显式配置。
- 两个客户端：
  - **API 客户端**：重定向策略只允许同源（见 B7），所有令牌头都调用 `HeaderValue::set_sensitive(true)`。
  - **无令牌客户端**：用于跟随图片和 CDN 的重定向。
- 认证头：`X-Emby-Authorization: MediaBrowser Client="Rex for Windows", Device="<净化后的主机名>", DeviceId="<catalog.device_id>", Version="<pkg>", Token="<t>"`，另加 `X-Emby-Token`。Device 字段里的 `"`、`,` 和控制字符要去掉。
- 基址规范化：用户可以填根路径或 `/emby`。先探测 `/System/Info/Public` 确定要不要 `/emby` 前缀。默认要求 HTTPS；只有用户明确勾选“局域网 HTTP”才允许 HTTP。

### 4.2 会话状态机与 401 单飞重登

```mermaid
stateDiagram-v2
  [*] --> LoggedOut
  LoggedOut --> Authenticating: login(email, pw)
  Authenticating --> Ready: 200
  Authenticating --> PasswordInvalid: 401/403
  Authenticating --> Offline: 网络错误
  Ready --> Reauthenticating: 请求收到 401 且 epoch 等于当前值
  Reauthenticating --> Ready: 成功，epoch 加 1
  Reauthenticating --> PasswordInvalid: 401/403
  Offline --> Authenticating: 退避重试
  PasswordInvalid --> Authenticating: 用户更新密码
```

- 每个 catalog 一个 `DrivembySession`，内含 `token: RwLock<(epoch, SecretString)>` 和 `relogin: tokio::Mutex<()>`。
- 每个请求记下自己用的 `epoch`。收到 401 时先拿 `relogin` 锁：如果当前 `epoch` 已经变了，说明别的请求刷新过，直接用新令牌**重试一次**；否则调用 `AuthenticateByName`。
- 每个请求**最多重试一次**。重登成功后立刻又收到 401，按 `drivemby.authLoop` 报错。
- 重登失败后至少等 30s 才能再试（熔断）。
- `PasswordInvalid` 是**粘滞状态**：
  - 该 catalog 的所有请求立即返回 `drivemby.passwordInvalid`；
  - outbox 暂停，但不丢弃；
  - `emit_to(["main","settings"], "drivemby://auth-state", {catalogId,state})`；
  - 一直保持，直到用户更新密码。
- 登出：先 `POST /Sessions/Logout`，再删令牌凭据，`auth_state` 改为 `needs_login`。

### 4.3 接口与容错

- **反序列化**：
  - 所有 `Id`、`ParentId`、`SeriesId`、`SeasonId`、`MediaSource.Id`、`PlaySessionId` 都用 `string_or_number` 转成 `String`。
  - 全字段 `#[serde(default)]`，忽略未知字段。
  - `Type` 解析为 `enum ItemType{…, #[serde(other)] Other}`。
  - **列表逐项解码**：先解成 `Vec<serde_json::Value>`，再一项项尝试，失败的记日志后跳过，不让整页失败。
- **分页**：`Limit` 夹在 200 以内，`StartIndex` 不小于 0。逗号分隔的参数用强类型的 Vec 拼接。429 时遵守 `Retry-After`。
- **备用线路**：登录后拉 `/System/Ext/ServerDomains`，只收 https 地址，存进 `backup_urls_json`。**只在连不上、超时或 502/503/504 时切换**，4xx 不切换。切换成功后写入 `latest_server_url` 并粘住，后台定期再探测主线路。
- **图片缓存键**：`sha256(catalogId/itemId/type/index/tag)`。有 `tag` 的图片长期缓存；没有 `tag` 的只短期缓存（如 10 分钟）。详情接口返回新的 `ImageTag` 时，旧键自然失效。
- **PlaybackInfo**：
  - 用 POST 发 `{UserId, MediaSourceId?}`，并带上 `PlaybackUserAgent = PLAYER_UA`。`PLAYER_UA` 是全局唯一常量，同时作为 `loadfile` 的 `user-agent`。
  - 对响应里的 `ErrorCode` 单独处理。
  - 每个 `MediaSource` 归类为三种之一：`Http{url,headers}`（绝对的 https `DirectStreamUrl` 或 `Path`；相对地址只按可信基址解析，且只接受 http(s)）、`Smb(SmbUrl)`（来自 `Path` 或 `XOriginDirectStreamUrl`）、`Unsupported`。
  - `RequiredHttpHeaders` 先过 `validate_header_pair`，再去掉 `Host`、`Content-Length`、`Connection`、`Transfer-Encoding`。
  - **令牌头只发往和 catalog 同源的 URL。**
- **签名链接失效**：mpv 报加载错误时，用同一个 `PlaySessionId` 只重新取链一次，并从最后位置以新代次续播。

### 4.4 播放进度双向同步（时机与顺序）

| actor 事件 | 本地 | 服务器 |
|---|---|---|
| 当前代次 `FileLoaded` | 插入 `playback_events` | `Sessions/Playing`（PositionTicks 取起播位置） |
| 播放中每 10s | 每 30s 节流写一次 `user_media_state.position_ticks` | `Playing/Progress` |
| 暂停 / 继续 / seek 完成（去抖 500ms–1s） | 立即写本地 | `Progress {IsPaused}` |
| 暂停期间每 60s | — | `Playing/Ping` |
| `Ended{Stop、Replaced、Eof、Error、Shutdown}` | **事务内**同时更新 `user_media_state` 和 `playback_events`，并插入 `sync_outbox(stopped)` | 由 outbox worker 发送 `Stopped` |

- **结束顺序（定案）**：
  1. `Ended` 事件进入 Coordinator 的串行任务；
  2. `db.write(...).await` 提交；
  3. `emit_to("main", "playback://session-ended", {catalogId,itemId,positionTicks:"…",completed})`；
  4. outbox 发送 `Stopped`；
  5. 成功后再发 `library://user-data-changed`（带服务器返回的 `UserData`，因为“已看”由服务器判定），main 收到后重新拉取 Resume。
- **main 只在收到 `session-ended` 时刷新**，不能靠“窗口重新可见”触发。`hide_and_stop` 会先把 main 显示出来，这时还没落库。
- **防止用 0 覆盖已有进度**：从未到达 `FileLoaded` 的会话，所有上报全部跳过。最后位置取 `if playback_restarted { observed } else { start_ticks }`。
- **换集顺序**：旧代次的 `Stopped` 必须先于新代次的 `Playing` 入队，由 Coordinator 的单任务串行保证。
- **outbox 规则**：
  - 同一会话的多条 `progress` 合并为最后一条；
  - 同一 `(catalog,item)` 内保持先进先出；
  - 指数退避，最长 24h；
  - 4xx（401 除外）直接丢弃并记日志；
  - catalog 处于 `PasswordInvalid` 时暂停。
- **多设备合并**：该条目在 outbox 里有待发记录时，以本地为准；否则服务器 `LastPlayedDate` 比本地 `server_synced_at` 新时，以服务器为准。

---

## 5. actor 改造（为 B2 / B3 / L1–L4 服务）

1. `ActorCommand::LoadMedia` 增加字段：`origin: MediaOrigin`、`start_secs: Option<f64>`（通过 `loadfile` 的文件级选项 `start=` 起播，**不在加载后再 seek**）、`sub_files: Vec<(String, MediaOrigin)>`（通过文件级 `sub-files-append`，每一项单独校验）。reply 里要返回 `gen`。
2. 新增 `lifecycle_tx`，用 `try_send` 发出，**永远不能阻塞 actor**。事件有：`Started{gen}`、`FileLoaded{gen,duration}`、`Progress{gen,pos,paused}`（≤1Hz）、`Seeked{gen}`、`Ended{gen,reason,last_pos,duration,reached_file_loaded}`。在 `SessionTracker` 里加 `ended_emitted_for_gen` 标志，保证同一代次只发一次 `Ended`。注意：`Stop` 命令和随后到来的 `END_FILE(STOP)` 会各触发一次，要去重。
3. 新的 `loadfile` 失败时，mpv 还在播旧文件。Coordinator 必须**撤销新会话的代理租约并保留旧会话**，不能误判旧会话已结束。
4. 非 `UserProvided` 来源额外加文件级选项 `access-references=no` 和 `load-unsafe-playlists=no`（显式写出）。这两项需要在锁定的 DLL（API 2.7）上验证可以按文件设置。用 FFmpeg 的 `protocol_whitelist` 限制协议只作为待评估项，避免误伤 HLS。

---

## 6. SMB 匹配、会话与回环 Range 代理（`sources/smb.rs`、`sources/proxy.rs`）

### 6.1 `smb://` 解析（手写严格解析器）

**不要用 `url` crate 解析 `smb://`。** 它按 WHATWG 规则会静默折叠 `..`、`%2e%2e`、`.%2e`，`smb://h/share/../other` 会被悄悄改写成别的共享。

解析步骤：

1. scheme 不区分大小写，必须是 `smb`。authority 里**出现 `@` 一律拒绝**，既不允许 URL 内嵌凭据，也挡住 `host@SSL@443` 这类 WebDAV-UNC 写法。
2. host：小写 ASCII 的 DNS 名、IPv4 或 `[IPv6]`；去掉末尾的点；**拒绝非 ASCII**。port 取 1–65535，默认 445。
3. 在**未解码**的原始字符串上按 `/` 切段，再逐段严格解码百分号编码（非法 `%` 或非 UTF-8 一律拒绝）。解码后的段出现以下任一情况即拒绝：
   - 空段（末尾斜杠除外）、`.`、`..`；
   - 包含 `\`、`/`（即编码过的斜杠）、`:`（会被当作 NTFS 备用数据流）；
   - 包含控制字符或 `*?"<>|`；
   - 以点或空格结尾（Windows 会自动去掉，产生别名）；
   - 是 DOS 设备名（`CON`、`PRN`、`AUX`、`NUL`、`COM0-9`、`LPT0-9`，包括上标数字 `¹²³`，以及 `CONIN$`、`CONOUT$`），带不带扩展名都算；
   - 单段超过 255 字符。
4. share 名使用同样规则，额外**拒绝 `IPC$`**。

### 6.2 匹配与 `shareMissing`

- 比较 `(host_norm|aliases, port, share)` 时不做 DNS 解析。`nas` 和 `192.168.x.x` 是不同主机，需要的话由用户配置别名。
- `rootPath` 按**路径段**比较前缀，不区分大小写（用 `CompareStringOrdinal(..., TRUE)`），避免 `/Video` 误匹配 `/Videos`。
- 没有匹配到时返回 `AppError{code:"library.drivemby.shareMissing", details:{host,port,share,suggestedRootPath}}`，前端据此预填“添加共享”表单。
- 读文件用的 UNC 只由我们自己拼：`\\?\UNC\host\share\seg…`，每一段都来自上面校验过的段。

### 6.3 Windows SMB 会话（`WNetAddConnection2W`）

- **参数**：`RESOURCETYPE_DISK`，`lpLocalName=NULL`（不映射盘符），`lpRemoteName=\\host\share`，flags 用 `0` 或 `CONNECT_TEMPORARY`。**禁止**使用 `CONNECT_UPDATE_PROFILE`、`CONNECT_INTERACTIVE`、`CONNECT_PROMPT`。
- **三种认证模式**：
  - `system`：用户名和密码都传 NULL，用当前登录凭据或系统已存的凭据。
  - `password`：用户名为 `DOMAIN\user` 或 `user`，密码从凭据库读出；用 `Zeroizing<Vec<u16>>` 承载，调用后立即清零。
  - `guest`：作为显式模式尝试。
- **调用方式**：放在单独的阻塞任务里执行，外加超时（约 15s）。同一主机的连接用**每主机一把锁**串行化，避免并发连接自己撞出 1219。用引用计数记录**我们自己建立的**连接，只在应用退出或用户删除配置时对它们调用 `WNetCancelConnection2W(name, 0, FALSE)`。
- **错误映射**：

| 错误码 | AppError 及处理 |
|---|---|
| 1219 `ERROR_SESSION_CREDENTIAL_CONFLICT` | `smb.credentialConflict`。**绝不自动断开不是我们建立的连接**（会打断用户在资源管理器里的会话）。引导用户：改用 system 模式、改用 IP 或主机名别名（Windows 把它们视为不同服务器），或手动断开现有连接。设置页校验时还要强制“同一主机的所有共享使用同一身份”。 |
| 1326 / 86 / 1330 / 1907 / 1909 | `smb.authFailed`，`secret` 标记为失效 |
| 1272 `ERROR_SMB_GUEST_LOGON_BLOCKED` 及签名类错误 | `smb.guestBlocked`，只给出说明，**不修改系统策略** |
| 53 / 67 / 1222 / 1203 | 分别对应 `smb.hostUnreachable` 和 `library.drivemby.shareMissing`，按语义区分 |
| 1208 | 调用 `WNetGetLastErrorW` 取出详细信息并透传 |

- **非 445 端口**：Phase 1 直接返回 `smb.altPortUnsupported`。只有 Win11 24H2 / Server 2025 的 `New-SmbMapping -TcpPort` 才支持替代端口，需要额外权限，放到 Phase 2 再评估。

### 6.4 回环 HTTP Range 代理

- **监听**：用 `socket2` 创建套接字，先设 **`SO_EXCLUSIVEADDRUSE`**（防止其他进程在 Windows 上抢占同一端口），再绑定 `127.0.0.1:0`。绑定 `127.0.0.1` 不会触发防火墙弹窗；**禁止绑定 `0.0.0.0` 或 `localhost`**。服务端用 hyper 1.x，只开 HTTP/1.1。
- **URL 形状**：`http://127.0.0.1:{port}/v1/s/{token}/{cosmetic-name.ext}`。`token` 是 32 字节 OS CSPRNG 随机数做 base64url（43 字符）。文件名段只用于让 FFmpeg 按扩展名探测格式，**服务端忽略它**。
- **请求过滤**：
  - 只允许 `GET` 和 `HEAD`，其他方法返回 405 加 `Allow`。
  - 带请求体、绝对形式的请求目标、带 query 的请求，一律返回 400。
  - `Host` 必须**完全等于** `127.0.0.1:{port}`，用来防 DNS 重绑定。
  - 带 `Origin` 头、或 `Sec-Fetch-Site` 不为 `none` 的请求返回 403。永远不回 CORS 头。
  - 未知令牌和已撤销令牌**统一返回 404**。
  - 请求头上限 8KB，读头超时 10s；单个租约最多 8 个连接，全局最多 64 个。
- **Range 处理**：

| 请求 | 响应 |
|---|---|
| `bytes=a-b`、`bytes=a-`、`bytes=-n` | **206**，`Content-Range: bytes s-e/size`，`Content-Length = e-s+1`，结束位置夹到 `size-1` |
| 不带 Range 的 GET | 200，带 `Content-Length` |
| `bytes=0-` | 回 **206**（FFmpeg 会据此判定可以 seek） |
| 起点 ≥ size、`bytes=-0`、size 为 0 时带 Range | **416**，`Content-Range: bytes */size` |
| 多段 Range 或语法错误 | 按 RFC 9110 忽略 Range，回 200 |

  所有响应都带 `Accept-Ranges: bytes`、`Cache-Control: no-store`、`X-Content-Type-Options: nosniff`。`Content-Type` 按扩展名白名单决定，默认 `application/octet-stream`。可选支持 `ETag`（由 mtime 和 size 生成）和 `If-Range`。播放中如果读到的字节比打开时记录的大小少，**直接断开连接，不补零**。

- **I/O 与取消**：
  - 每个请求单独打开文件，用 `FileExt::seek_read` 加 `FILE_FLAG_SEQUENTIAL_SCAN` 分块读（512KiB）。读取在**专用的、有并发上限的阻塞池**里进行（`Semaphore(8)`），避免卡住的 SMB 读占满 tokio 的阻塞线程。
  - 读出的数据经容量为 2–4 块的有界 mpsc 送进响应体，形成背压。客户端断开时 receiver 被丢弃，读线程在下一次 send 失败时停止。
  - 每个租约一个 `CancellationToken`。撤销时**主动中止活跃连接**，FFmpeg 的读取会立刻返回，这也解开了 mpv 卡在网络 I/O 上的问题。读线程如果卡在 ReadFile，就让它自然结束，结果直接丢弃。用 `CancelSynchronousIo` 或重叠 I/O 主动取消留到 Phase 2。
- **租约生命周期（与代次绑定）**：
  - 结构：`Lease{token, AuthorizedFile{unc,size,mtime,ctype}, session_uuid, gen: OnceLock<u64>, cancel, last_access}`。
  - 租约先按 `session_uuid` 创建，`loadfile` 的 reply 返回后再绑定 gen。**撤销一律按 `session_uuid` 进行**，这样新旧会话交替时不会误伤。
  - 撤销时机：本会话 `Ended`、`loadfile` 失败、`hide_and_stop`、actor 死亡、应用退出（关闭监听）。
  - 兜底：不属于活跃会话且闲置 10 分钟的租约回收；全局最多 64 个租约。**不设短的绝对 TTL**，否则长时间暂停后再 seek 会失败。
- **同目录外挂字幕**：
  - `AuthorizedFile` 只有两个构造入口：`SmbResolver::authorize_video(&SmbUrl,&MatchedShare)` 和 `authorize_sibling_subtitle(&video_lease, &SmbUrl)`。**没有任何接收前端路径的 API。**
  - 字幕必须满足：同 host、port、share，父目录**逐段**与视频相同（不区分大小写），扩展名属于 `{srt,ass,ssa,vtt}`，大小 ≤ 20MB。
  - 打开文件后用 `GetFinalPathNameByHandleW` 复核最终路径仍在共享根之内；遇到 `FILE_ATTRIBUTE_REPARSE_POINT` 直接拒绝。
  - 每个字幕单独发一个令牌。
- **默认模式**：代理是默认方式。UNC 直读只作为用户可选的诊断回退，且只用于已匹配的共享，来源标记为 `SmbMatched`。走代理时 mpv 永远拿不到 UNC，也从根上去掉了 mpv 一侧的 NTLM 泄露面。

### 6.5 Cargo 增量

- `rusqlite{bundled}`、`reqwest{rustls-tls,json,gzip,brotli,stream}`、`hyper 1`、`hyper-util`、`http-body-util`、`socket2`、`tokio-util`（用于 `CancellationToken`）。
- tokio 补上 `net` 和 `io-util` 两个 feature（**现在没有 `net`**）。
- `uuid{v4}`、`getrandom`、`base64`、`zeroize`、`sha2`。
- windows crate 增加 features：`Win32_Security_Credentials`、`Win32_NetworkManagement_WNet`、`Win32_Storage_FileSystem`、`Win32_Security_Cryptography`。

### 6.6 `MediaOrigin` 校验矩阵（L4）

| Origin | 远程 http(s) | `127.0.0.1` | 盘符路径 | UNC | `\\.\` 和 `\\?\GLOBALROOT` 等 |
|---|---|---|---|---|---|
| `UserProvided`（文件对话框或用户手输） | ✓ | ✗ | ✓ | ✓ | ✗ |
| `DrivembyRemote{catalogId}` | ✓（http 只在 catalog 明确允许时） | ✗ | ✗ | ✗ | ✗ |
| `LocalProxy{port}` | ✗ | 只允许 `http://127.0.0.1:{本代理端口}/v1/s/` | ✗ | ✗ | ✗ |
| `SmbMatched{shareId}` | ✗ | ✗ | ✗ | 只允许该共享的 host/share | ✗ |
| `Plugin{moduleId}`（Phase 3 预留） | ✓ | ✗ | ✗ | ✗ | ✗ |

- 远程来源一律拒绝回环和 `localhost` 主机，防 SSRF，也防止猜测我们代理的令牌。
- 路径分类以 `std::path::Path::components()` 的 `Prefix` 为准：允许 `Disk` 和 `VerbatimDisk`；`UNC` 和 `VerbatimUNC` 只给 `UserProvided` 与 `SmbMatched`；**拒绝 `DeviceNS` 和非盘符的 `Verbatim`**。
- 另外显式拒绝：`\??\` 开头的路径、相对路径、`C:foo` 这种盘符相对路径、单独一个 `-`（mpv 会当作 stdin），以及最后一段是设备名或含 `:` 的路径（备用数据流）。
- 单测必须覆盖：`//host/share`、`\\?\UNC\h\s`、`\\.\pipe\x`、`\\?\GLOBALROOT\Device\…`、`\\h@SSL@443\x`、首尾带空白的 URL。

---

## 7. Phase 0 加固项 L1–L6 融入点

| 项 | 落地方式 |
|---|---|
| **L1** 死亡 runtime 的恢复 | `MpvActorHandle` 增加 `terminated_notify: watch<bool>`，`ensure_runtime` **最多等 2s**（不轮询）。已终止：走 `destroy_in_order`。仍未终止：新增 `Win32PlayerWindows::destroy_overlay_only()`，等 `overlay_destroyed_rx` 拿到 `Destroyed` 后释放 `player` 这个 label；宿主 HWND 隐藏后放进 `leaked_hosts`，**永不调用 `DestroyWindow`**；然后创建新的 runtime。actor 死亡时同时通知 Coordinator 以 `Ended{Error}` 结束会话并撤销租约。（[mod.rs:340](C:/Users/zewen/repos/rex-windows/src-tauri/src/player/mod.rs:340)） |
| **L2** 初始化失败路径 | 把 `MpvLifecycleGuard` 的创建**提前到 `mpv_create` 成功之后、`configure_and_initialize` 之前**，并让 `catch_unwind` 覆盖初始化过程。`spawn` 失败时返回 `SpawnError{msg, terminated}`；[mod.rs:400](C:/Users/zewen/repos/rex-windows/src-tauri/src/player/mod.rs:400) 只有在 `terminated` 为真时才 `destroy_in_order`，否则走 L1 的“只销毁覆层”路径。 |
| **L3** 退出码 | [mod.rs:512](C:/Users/zewen/repos/rex-windows/src-tauri/src/player/mod.rs:512) 改为 `exit(2)`（actor 未确认终止），[mod.rs:516](C:/Users/zewen/repos/rex-windows/src-tauri/src/player/mod.rs:516) 改为 `exit(3)`（看门狗超时）。`leaked_hosts` 不为空时也以非 0 退出。强制退出之前必须已经完成 B9 中“会话落库”这一步。 |
| **L4** 媒体目标校验 | `validate_media_target` 返回 `ValidatedTarget(String)`（已 trim 的 newtype），`loadfile` **只接受这个类型**，从类型上杜绝“校验的是一个值、传给 mpv 的是另一个值”。再接上 §6.6 的矩阵，外挂字幕走同一套校验。 |
| **L5** 下载脚本的哈希校验 | `scripts/fetch-libmpv.ps1`：哈希参数为空时直接 `throw`，只有显式传 `-SkipHashCheck` 开关才跳过，并打印警告。 |
| **L6** 补测试 | 补上 `eof-reached` 的状态迁移、生命周期守卫的 panic 路径（用 `#[cfg(test)]` 的命令注入 panic）、快照节流与去重，以及 Phase 1 新增的 `Ended` 单次发出语义（Stop 后又来 END_FILE(STOP)、换集、加载失败）。 |

---

## 8. 验收检查表

**存储**
- [ ] 每个读写连接上 `PRAGMA foreign_keys` 都返回 1；`journal_mode` 为 `wal`。
- [ ] 一次迁移和逐步迁移得到的结构一致；遇到更高的 `user_version` 时拒绝写入；升级前有备份。
- [ ] 带 `rev` 的并发更新：其中一方返回 `storage.conflict`，所有窗口都收到 `settings://changed`。
- [ ] ticks 和字节数取 `2^53+1` 往返 IPC 不丢精度；IPC 传入数字时被拒绝。

**凭据**
- [ ] 2048 字节以内的秘密走 CredMan，超出部分走 DPAPI；读写删全流程通过；启动时孤儿凭据被清理。
- [ ] 日志、IPC 和快照中搜不到密码、令牌、`Token="…"` 或代理令牌。

**Drivemby**
- [ ] 50 个并发请求同时收到 401 时，只触发 **1 次** `AuthenticateByName`。
- [ ] 密码失效后不再重试，outbox 暂停，main 和 settings 都收到状态变化。
- [ ] 跨源 302 时，`X-Emby-Token` 不会被带到 CDN（用本地 mock 两个源来测）。
- [ ] 整数形式的 ID、浮点形式的 `RunTimeTicks`、未知 `Type`、列表里混入的坏项都能正常解码。
- [ ] 换集时旧代次的 `Stopped` 先于新代次的 `Playing`；先落库，再发 `session-ended`；没到首帧就失败时，不会用 0 覆盖进度。
- [ ] 退出时发送 `Stopped` 不超过 1.5s；失败的会在下次启动时补发。

**SMB / 代理**
- [ ] 解析器用 `..`、`%2e%2e`、`%2f`、`%5c`、`:`、设备名、末尾点或空格、`@` 做 fuzz 测试，全部被拒绝。
- [ ] Range 用例全部符合预期：`0-`、`a-b`、`-n`、越界返回 416、空文件、多段、HEAD。
- [ ] 错误令牌、错误 `Host`、带 `Origin`、POST、带 query 全部被拒绝；未知令牌和已撤销令牌都返回 404。
- [ ] 撤销后 1s 内活跃连接被断开，mpv `stop` 不会被卡住。
- [ ] 只能授权同一目录、白名单扩展名的字幕；`GetFinalPathNameByHandle` 越界时被拒绝。
- [ ] 通过回环代理送出一个恶意 m3u/EDL，其中引用 `\\attacker\x`：mpv **不会**展开它（集成测试）。
- [ ] 1219、1326、1272、53/67 都映射到正确的错误码，且不会断开不是我们建立的连接。

**Phase 0 加固**
- [ ] actor 卡在 terminate 时：2s 后只销毁覆层并能重建播放器，宿主 HWND 不被销毁。
- [ ] 往初始化路径注入 panic 后，`terminated` 为真，且不会在未终止时销毁宿主。
- [ ] 异常退出码不是 0；L5 的脚本行为正确；L6 列出的测试都已补上。
- [ ] `cargo clippy --all-targets -- -D warnings` 0 告警；`cargo test` 全部通过（遵守 AGENTS.md，由 Codex 测试子代理执行）。

---

## 9. 需要指挥官确认的问题

1. **`cache.db` 是否独立**：我建议独立，主库因此更稳定。
2. **UNC 直读回退开关**：我建议做成隐藏的诊断设置，默认关闭。
3. **guest 模式在 Win11 24H2 默认要求 SMB 签名时**：是保留为显式模式并配上说明，还是在 Phase 1 直接不提供。