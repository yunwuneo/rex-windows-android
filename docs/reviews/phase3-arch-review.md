# Phase 3 编码前架构评审 · RexScript v0.0.6

**结论：有条件通过。** Phase 3 采用每个安装实例独立的 QuickJS VM、专用执行线程、同步 SQLite 提交和 Tokio 异步传输。编码前需要锁定三项接口：VM 如何逐步推进 Promise jobs，安装提交如何阻止旧 VM 写入，以及插件提供的媒体 URL 如何经过受控网络出口。现有 `MediaOrigin::Plugin` 能做播放器入口校验，仍需补齐实际连接、重定向和播放子资源的检查。 [系统架构 §2.3](/C:/Users/zewen/repos/rex-windows/docs/ARCHITECTURE.md:80) · [RexScript 规格 §5](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:463) · [播放器目标校验](/C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs:446)

本次为只读评审，工作区无变更。依赖结论来自发布包和现有锁文件的静态核对。Windows 编译、打包和运行验收尚未执行。下文的预算、缓存默认值、Cookie 隔离和参数优先级是 **Windows 移植约定**。

## 1. 开工前定案

### B1 · VM 所有权、并发和回收

- `ScriptEngineHub` 以稳定的 `installId` 路由，按安装修订按需启动 worker。每个活跃安装实例独占一个 OS 线程、一对 `Runtime` / `Context` 和自己的全局变量。同一实例一次执行一个宿主入口，入口内部可并发发起 HTTP。不同实例可并行，worker 数、邮箱、待处理请求和网络并发均有上限，空闲 VM 按 LRU 回收。Rust 跨线程传输自有 DTO、请求 ID 和取消信号。所有 JS 值及 `Persistent` 句柄在所属线程创建、使用和销毁。
- 用 `eval_with_options` 显式设置 `global = true`、`strict = false`，保留脚本自己的 `"use strict"`。先注入 `module`、`exports`、`Widget`、`console` 和桥，再读取全局 `WidgetMetadata`、解析已声明的全局函数。保留 `module.exports` 与 `exports` 的初始引用关系。按规格保留 `URL` 缺失的分支，生产环境仅暴露约定的全局。翻译、序列化和桥分发所需的宿主函数在初始化时留存引用。 [脚本加载合同](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:10) · [Web 全局边界](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:387)
- 选用同步 `Runtime`，由 worker 逐个推进 Promise job。`AsyncRuntime` 可以驱动 Rust future，但同步桥仍需要独立处理阻塞、VM 所有权和调度预算。初始验收预算可设为每 VM 64 MiB JS 堆、512 KiB JS 栈、每次入口累计 2 秒 JS 执行预算、60 秒总墙钟截止；网络等待另受每请求 3–40 秒约束。对顶层求值、函数、序列化和 job 一并设中断检查，逐 job 检查取消及预算，覆盖短微任务不断自排队的情况。源码、Rust 持有的字节、解压、日志和输出各自限额。 [rquickjs 运行时 API](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:465) · [rquickjs 0.14 Runtime](https://docs.rs/rquickjs/0.14.0/rquickjs/struct.Runtime.html)
- JS 普通异常结束本次调用。中断、VM OOM 或 worker 故障使该 VM 失效，取消其网络任务，丢弃迟到回包，先释放回调和 Promise 句柄再销毁 VM。下次调用再建 VM，连续失败做退避。关闭或升级时先停止接单、撤销任务，再回收 worker。把引擎停止接单放在现有退出序列起点，有限等待 worker 回收后再关闭 DB，沿用 5 秒总看门狗。进程内线程提供 JS 执行隔离，QuickJS 原生故障和卡死的 native 调用属于进程级风险，线程回收不能强制终止此类调用。 [现有退出路径](/C:/Users/zewen/repos/rex-windows/src-tauri/src/player/mod.rs:613)

### B2 · 同步桥与 SQLite 提交

| 接口 | 执行与返回 |
|---|---|
| `Widget.callSync` | 在 JS 调用栈内按固定方法表分发 `ping`、`i18n`、`storage.*` 和 `sharedCache.*`。`ping` 返回 `"pong"`。未知方法抛受控 JS 错误。 |
| `Widget.storage` | 以 `installId` 隔离。`get`、`keys` 同步读取，`set`、`remove`、`clear` 提交成功后返回 `undefined`。缺键以 `null` 作为 Windows 基线，允许 JSON 值。更新和禁用保留普通存储，卸载删除该安装实例的存储。 |
| `Widget.sharedCache` | 以 `(namespace, key)` 跨安装共享，默认持久化、无 TTL。提交后其他实例可立即读到。模块缓存清理可删除共享缓存。该接口没有私密命名空间。 |
| `Widget.i18n` | 在 worker 内使用语言和清单快照同步查表。Windows 回退顺序为完整语言标签、基础语言、原文。非字符串原样返回。 |
| `Widget.html.load` | 在所属上下文同步加载 Cheerio 并返回可调用选择函数，加载和解析异常沿 JS 栈传播。 |

沿用 `Db` 的单写线程、只读连接池和 `BEGIN IMMEDIATE`。为脚本 KV 增加**有界的同步提交入口**，专项 SQL 仍走原 `db-writer`，worker 通过阻塞回复等待提交结果。读可从同一写线程读取已提交值，减少新增连接和一致性路径。只有 VM worker 能等待同步回复，持有安装管理锁、播放器锁或 DB 事务的代码均不得回调 JS。超期未开始的写由 writer 丢弃，已开始的写以 commit 或 rollback 为准，避免出现 JS 收到失败、数据随后却写入的情况。为同步 KV 限定队列、单值和总量，并采用比现有 5 秒 `busy_timeout` 更短的操作级等待预算。初版直接读提交后的值，避免维护可能失步的共享缓存镜像。 [同步桥规范](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:324) · [数据库接口](/C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/db.rs:498) · [Phase 1 连接模型](/C:/Users/zewen/repos/rex-windows/docs/reviews/phase1-arch-review.md:54)

### B3 · Promise 与 Tokio 的交接

1. JS `Widget.callAsync(method, params)` 创建 Promise。宿主分发只接收固定方法和有界 DTO，在 worker 保存回调，派发任务时携带 `installId`、安装修订、`invocationId`、`requestId` 和截止时间。队列已满时按正常 Promise 失败路径返回。
2. Tokio 完成 HTTP/TMDB 后将结果送回原 worker。worker 校验修订与请求仍有效，恢复 JS 回调，只完成一次。JS 包装器对字符串先尝试 `JSON.parse`，解析失败保留原串，解码结果含真值 `error` 时以 `new Error(decoded.error)` 拒绝。同步完成的入口和返回 Promise 的入口走同套结果归一化。
3. worker 在入口执行后及每次交付回调后推进 jobs，到达单轮配额、为空或超预算时交还调度。队列为空而入口仍在等待网络时，阻塞等邮箱或截止时间。入口结束后取消其未完成任务。遇到无宿主任务、无 job 的悬空 Promise 时，以截止时间收束。`Promise::finish()` 单独使用无法推进 Tokio I/O，也无法提供逐 job 的配额。 [异步桥线合同](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:326) · [rquickjs Promise API](https://docs.rs/rquickjs/0.14.0/rquickjs/promise/struct.Promise.html)

### B4 · HTTP 线合同、Cookie 和安全出口

| 项目 | Windows 行为 |
|---|---|
| 便捷包装器 | 保留 JS 的 `options.decodable \|\| true`，传 `false` 仍按 `true`。仅 GET、POST 转发 `zlibMode`，四个便捷方法均丢弃 `timeout`。通用 `request` 保留显式 `decodable:false`，默认 GET、跟随跳转、解码 JSON、`base64Data:false`。 |
| 请求 | 通用请求的有限数值超时按秒处理，默认 20 秒，钳位 3–40 秒。一个预算覆盖排队、DNS、跳转与读体。`params` 合并进原 query，保留 `Referer`、`User-Agent`、`Content-Type` 等合法头。支持 POST、PUT、PATCH 的 JSON、表单及显式文本请求体。Windows 首版固定标量 query、数组重复键和嵌套值 JSON 编码，作为可对照的约定。 |
| Cookie Jar | 每个安装实例一个内存 jar，VM 空闲回收时保留，进程退出及安装修订替换时释放。按 URL 的域、路径、`Secure`、过期时间与公共后缀规则匹配。显式 `Cookie` 按大小写无关的头名识别，覆盖该跳自动 jar 值；响应中的每条 `Set-Cookie` 按响应 URL 分别入 jar。跨源跳转清除显式 Cookie，按目标 URL 重新取 jar。 |
| GET 合并 | 只合并同安装、同修订、无请求体的在途 GET。键覆盖最终发送的首跳 URL、有效请求头、实际发送的 Cookie、jar 修订、超时、跳转和解码选项。凭据相关组成使用有密钥摘要且仅驻内存。每个等待者可独立取消，最后一个取消时撤销底层请求。 |
| 重定向 | 关闭 reqwest 自动跳转，由传输层逐跳检查。`allow_redirects:false` 保留首跳 3xx 状态和头，按失败合同拒绝 Promise。同意跳转时仍有跳数上限，301/302 对 POST、303 对非 HEAD 转 GET，307/308 保留方法和请求体。跨源剥离鉴权、显式 Cookie 和其他敏感自定义头；带凭据的 HTTPS 请求拒绝降级。 |
| 字节到 JS | 关闭 reqwest 自动内容解压，传输层按 HTTP `Content-Encoding` 解码一次。`zlibMode` 用于无 HTTP 内容编码的压缩负载，识别 gzip 和合法 zlib 头，其余尝试 raw deflate；格式已识别但损坏时报告解压错误。压缩前后均限额。`base64Data:true` 将解码后的字节直接编码成标准 base64。文本先严格 UTF-8，失败转严格 GB18030。`decodable:true` 时尝试 JSON，合法标量、数组、对象和 `null` 均保留 JSON 类型，解析失败回退文本。 |
| 错误 | 成功返回 `{statusCode,headers,data}`。非 2xx 保留状态和头，在内部回调对象填入有界、脱敏的 `error`，由 `callAsync` 拒绝。DNS、超时和非法 URL 等传输错误不伪造 HTTP 状态。IPC 错误留状态码和失败阶段，省略原始响应体和带签名的 URL。 |

包装器、HTTP 状态与回调形状按已恢复合同实现。显式 Cookie 优先级、压缩与 base64 组合、空响应体、双重压缩和畸形字符集列入原版对照，测试需锁定上述 Windows 行为。 [HTTP 线合同](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:343)

**出口约束是发布门槛。** 插件 HTTP、远程导入、TMDB 反代及由插件驱动的媒体下载采用受控传输。仅接受绝对 HTTP(S) URL，拒绝 URL userinfo、非公共地址、回环、本机接口地址、私网、链路本地、保留地址及 IPv4 映射 IPv6 的等价形式。域名检查必须接入连接器：校验实际使用的 DNS 结果，只连接已通过策略的地址，保留原主机名供 TLS/SNI 验证。每次跳转同样校验。为插件客户端显式 `.no_proxy()`，避免沿用现有 Cargo 启用的系统代理能力。测试使用编译期注入的解析器和传输夹具，生产客户端没有本机豁免。 [现有网络依赖](/C:/Users/zewen/repos/rex-windows/src-tauri/Cargo.toml:25) · [Phase 1 鉴权及回环约束](/C:/Users/zewen/repos/rex-windows/docs/reviews/phase1-arch-review.md:11)

- 插件客户端、TMDB 客户端、Drivemby 会话及媒体代理分别持有客户端和凭据。插件侧剥离宿主专用鉴权头及可改写代理/请求目标的头。模块自有鉴权仅按本模块和请求源使用。JS 桥拿不到 Drivemby Token、账户身份、凭据引用或 SMB 租约。日志也不记录完整插件请求头、URL query 或代理令牌。 [Phase 1 B6–B8](/C:/Users/zewen/repos/rex-windows/docs/reviews/phase1-arch-review.md:20)
- TMDB 的 `api` 只接受相对 API 路径，拒绝会改变 origin 或逃出配置路径前缀的输入。用户在 Settings 明确配置 HTTPS 反代后，该反代成为单一受信 origin；Key 由 Rust 在检查目标后附加，插件参数不能覆盖，带 Key 的跳转仅限同源。未配置返回 `TMDB 桥未配置`。配置页应明确反代会接收请求凭据。 [TMDB 桥合同](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:335)
- **播放和字幕须复用出口策略。** 当前 actor 校验输入 URL，再把目标交给 mpv，且架构已记录 FFmpeg 跨域跳转携带自定义头的边界。插件流应由 Rust 播放适配器持有上游 URL 和请求头，只向 mpv 交付绑定播放代次的受控媒体租约。直链需支持 Range，HLS 等清单流的子清单、分片和密钥请求也必须通过同一检查。无法受控解析的清单返回明确错误。字幕由 Rust 下载并验证后，通过受控文件句柄或 Rust 私有来源交给播放器。租约和缓存文件由 Rust 构造，前端及脚本无法自报 `MediaOrigin` 或把 URL 转交给 `playback_open_local`。插件图片、预告等会触发请求的返回字段也需经过受控获取；元数据和错误文本按普通文本渲染。 [播放器文件级请求头 ADR](/C:/Users/zewen/repos/rex-windows/docs/ARCHITECTURE.md:49) · [Phase 1 来源矩阵](/C:/Users/zewen/repos/rex-windows/docs/reviews/phase1-arch-review.md:312) · [现有 actor 播放入口](/C:/Users/zewen/repos/rex-windows/src-tauri/src/player/actor.rs:1629) · [当前 WebView 安全配置](/C:/Users/zewen/repos/rex-windows/src-tauri/tauri.conf.json:26)

### B5 · Cheerio 离线包

锁定 MIT `cheerio` 和打包器版本，从包内 `dist/browser/index.js` 构建 classic IIFE，导出全局 `cheerio.load`、`contains`、`merge`。已核对 Cheerio `1.2.0` 的 browser 入口包含 parse5 和 htmlparser2 路径。显式选该入口，避免解析到含 Node 网络接口的默认 ESM 入口。以可复现的 pnpm 构建产出 `src-tauri/resources/cheerio.bundle.js`，保留对应许可证及第三方归属，开发和发行均使用同一文件。以 `include_str!` 嵌入 Rust 二进制，Cargo/Tauri 打包可离线完成。`_loadCheerio()` 每 VM 首次调用时同步求值，验证 `load` 后标记成功。用无 `window`、`document` 和 `URL` 的上下文跑片单、片段解析、选择器、迭代和 `.attr()` 夹具。 [原版 Cheerio 合同](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:307) · [现有 Tauri 资源配置](/C:/Users/zewen/repos/rex-windows/src-tauri/tauri.conf.json:33) · [Cheerio 1.2.0 发布包](https://www.npmjs.com/package/cheerio/v/1.2.0)

### B6 · 持久化、参数与缓存生命周期

`rex.db` 目前为 v2，追加 v3 迁移，沿用 `BEGIN IMMEDIATE`、`user_version`、升级前 `rex.db.bak-v2` 和降级拒绝。`cache.db` 目前为 v1，升 v2，优先在现有缓存库上事务追加结果表，保留 Phase 1 媒体及图片索引。若需走可重建路径，要同步处理对应图片文件索引。缓存重建限于确认可重建的情况，遇到忙锁或访问错误应保留原文件并报错。 [数据库迁移与缓存初始化](/C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/db.rs:598) · [Phase 1 迁移约定](/C:/Users/zewen/repos/rex-windows/docs/reviews/phase1-arch-review.md:67)

| 位置 | 数据与约束 |
|---|---|
| `rex.db` v3 | `script_sources` 保存源类型、规范化来源、刷新状态与 `rev`。`installed_modules` 保存 `installId`、`sourceId`、`widgetId`、版本、元数据、源码位置、内容哈希、启停状态、安装修订和配置 `rev`。模块源身份、安装实例身份与脚本声明 ID 各自独立。 |
| `rex.db` v3 | `module_global_params(install_id, name, value, secret_ref, rev)`，普通值与 `secret_ref` 互斥。`script_storage(install_id,key,value_json)` 保留稳定安装身份，`script_shared_cache(namespace,key,value_json)` 跨模块。模块结果缓存清理操作不得删除普通存储。 |
| `cache.db` v2 | 若干独立的结果类型，可用同一 `script_results` 表按 `kind` 建索引。记录缓存键、规范化负载、存入时间、到期时间及缓存代次。列表/搜索、详情、播放、弹幕三阶段独立设置 TTL。 |

按规格支持所有 `ParamItem` 类型和单对象 `belongTo`，参数组装为每次独立的 `Map<String,String>`。先取声明默认值，再填用户配置，入口配置覆盖同名全局值，最后应用受宿主控制的分页、播放上下文、语言、时区和身份字段。`constant` 始终取声明值。`userId` 使用本应用独立身份，`configId` 来自本地配置，`folder` 使用用户选择的宿主引用，不由插件取得任意文件系统通道。模块 `apiKey`、`token`、`secret`、`password` 等按规范化名称及显式标记识别为敏感字段。仅按声明注入所属模块，独立的 TMDB Key 始终留在 Rust。 [参数线格式与移植约定](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:40)

凭据复用 `SecretStore` 的 CredMan、DPAPI 和易失回退。新增 `RexScriptParam`、`TmdbApiKey`，opaque ID 使用随机值。先写新凭据，再以 `expectedRev` 提交引用，失败清理未引用的新值，成功后才回收旧值。**两个引用来源必须同时加入启动孤儿收集**，否则下次启动会清理有效凭据。IPC 只回 `isSet` 和存储状态。脚本收到自己的全局秘密后具备读写它的能力，因此含敏感参数的调用结果默认仅驻内存，模块设置页应说明外部脚本需要受信。 [SecretStore 实现](/C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/secrets.rs:34) · [现有孤儿引用扫描](/C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/db.rs:828) · [启动清理顺序](/C:/Users/zewen/repos/rex-windows/src-tauri/src/lib.rs:386)

| 生命周期 | 命中与失效 |
|---|---|
| 下载与 VM | 源码按内容哈希存放，加载和刷新按来源单飞。启停、更新、回滚、运行相关配置变化或卸载使旧 VM 失效。 |
| 首页及搜索 | 键覆盖安装修订、入口、有效参数、配置修订、时间及语言等会影响结果的环境。遵守声明 TTL，包括 AI Discover 的 `3600`。缺省或非正 TTL 初版只做在途合并。 |
| 详情、播放与弹幕 | 详情键含安装身份、修订、`cardId`、`link` 与 ABI，使用 `detailCacheDuration`。播放缓存使用短 TTL 和链接到期时间的较小者。含凭据头、Cookie 或到期未知的签名链接仅驻内存。弹幕各阶段使用自身的上下文和完整复合 ID 作键，`comments:[]` 是成功结果，初版不持久化空弹幕。 |
| 脚本 KV | 普通存储随安装生命周期，跨脚本共享缓存无 TTL。清理模块结果缓存时可独立清理共享缓存。读取易变 KV、jar 或其他状态的入口应按依赖修订缓存，无法可靠追踪时跳过结果缓存。 |

结果键包含持久化的清理代次及安装修订，摘要不使用凭据明文。旧修订和旧清理代次即使异步物理删除失败，也无法再次命中。结果发布前再检查代次，直接丢弃已失效调用的回包。 [四组缓存生命周期](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:81)

### B7 · 暂存、升级与回滚

1. 单 JS URL、本地 `.js`、模块源 JSON 分别解析为同一暂存流程。按源类型保存来源 URL 或原始文件名。清单保留 `widgets[]` 的发布信息，每个下载项再与实际 `WidgetMetadata` 对验。重复来源的相同内容幂等处理，跨来源同 `widgetId` 不能隐式覆盖现有安装。
2. 下载到同卷 `imported-scripts-staging`。用受限探测 VM 验证语法、`WidgetMetadata`、必填/可选字段、图标别名、三段数值 `requiredVersion <= 0.0.6`、入口唯一性及所有已声明函数可调用。探测使用临时存储和诊断环境，真实外部副作用从激活后开始。版本格式非法和版本超限分开报告。识别 `REXENC` 和 `FWENC` 并报告对应不支持原因，授权 key session 是加密模块支持的前置条件。
3. 将验证后的文件 flush、关闭后原子移到 `imported-scripts/<installId>/<hash>.js`，保留旧版路径。每个安装实例串行提交，以一个 `rex.db` CAS 事务更新活跃文件指针和修订。提交前暂停新调用，事务失败恢复旧版接单。提交后发布新修订并取消旧调用。旧 VM 的 KV 写操作在**写事务内**校验调用修订，保证提交分界之后的旧任务无法再写。
4. 文件发布和 SQLite 提交有明确的崩溃恢复顺序：DB 指针是活跃版本真源，启动清理无引用暂存或候选文件，并校验指针目标和哈希。保留上一个有效版本用于恢复。执行回滚时以新修订重新指向已验证旧文件，继续沿用稳定安装身份和设置。源集合刷新逐模块提交，报告各项成败，刷新失败保留已有安装。 [导入、更新与加密格式](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:71) · [模块记录和缓存失效](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:88)

### B8 · 强类型入口及错误模型

入口边界先区分 JS `null`/`undefined`、原样字符串和 `JSON.stringify` 的结果，再按具体入口解析，附带结构错误的字段路径。对已证实的别名用显式解析器做合并，Windows 优先级为规范键、规格列举的别名顺序。合法整数 ID 归一为十进制字符串，已有字符串保留前导零及复合格式。`type` 和 `mediaType` 分开；IPC 的 64 位 ticks、字节数复用现有字符串类型。播放和字幕安全相关字段强校验，未知扩展字段可留在 Rust DTO 中。 [返回 Schema 与别名](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:110) · [现有 IPC 类型](/C:/Users/zewen/repos/rex-windows/src-tauri/src/error.rs:115)

| 入口 | ABI 与归一化 |
|---|---|
| List / Search | 普通 `modules[]` 项产出 `MediaItem[]`，空列表与末页接受 `[]`。搜索优先顶层 `search`，再找 `type:"search"`，按约定填 `keyword` 及需要的 `query` 别名。 |
| Detail | 保留 `DetailArgs::Link(String)` 和 `DetailArgs::Parameters(Map)`。路线在调用前选定 ABI，失败直接透出，避免重调造成副作用。首版确认单 `MediaItem`，保留子项、分集、关联项和字幕。其他路由的数组形态待原版对照。 |
| Stream | 识别 `type:"stream"`、`id == "loadResource"` 或 `functionName == "loadResource"`。接受单项或数组，逐项解析 `StreamSource` 或含有效 `videoUrl` 的 `MediaItem`。归一化 `sourceDescription`、请求头和外挂字幕，进入 B4 的播放器适配器。 |
| Subtitle | 根据 `loadSubtitle(params)` 解码 `SubtitleCandidate[]`，保留 `lang`、头和归档线索。Windows 合并请求头时按 ASCII 不区分大小写，优先 `behaviorHints.proxyHeaders.request`、`headers`、`customHeaders`，再过 B4 的头过滤。字幕头仅用于对应的字幕下载。 |
| Subtitle archive | Rust 对有界归档枚举实际条目，将 `files` 作为 JSON 字符串传入，逐项含 `path/name/fileExtension/size?`。`{fileName}` 必须唯一匹配实际的合法候选。排除越界路径、设备名、链接和超额归档，校验后才提取所选条目。遇到重名按完整候选路径匹配或报告歧义。 |
| Danmu | 按方法 ID `searchDanmu → getDetail → getComments` 找声明并调用其 `functionName`，分别解码 `{animes:[…]}`、分集数组、`{comments:[…]}` 或无 ID 时的 `null`。将原始 `animeId` 和 `episodeId` 分别传给后两阶段，保留 `__REX_DANMU_SERVER__`、旧式前缀及 `match-*`，禁止从复合 ID 直接派生宿主网络请求。评论 `p` 原样交下游解析器，`m` 原样作为显示文本。 |

`mediaHook` 可识别为分类。其生产消费链和私有异步 `player` 合同待实测，未知调用返回受控的 `rexscript.bridge.unsupportedMethod`。IPC 沿用 `AppError {code,message,retryable,details}`。以下命名可以直接固化为测试断言。 [功能入口规格](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:94) · [统一 AppError](/C:/Users/zewen/repos/rex-windows/src-tauri/src/error.rs:19)

- 安装使用 `rexscript.install.invalidManifest`、`rexscript.install.engineVersionUnsupported`、`rexscript.install.entryMissing`。
- 调用使用 `rexscript.vm.timeout`、`rexscript.vm.memoryLimit`、`rexscript.vm.busy`、`rexscript.invoke.scriptException`、`rexscript.decode.invalidResult`。
- 传输与适配使用 `rexscript.http.blockedTarget`、`rexscript.http.timeout`、`rexscript.http.status`、`rexscript.http.decodeFailed`、`rexscript.tmdb.notConfigured`、`rexscript.subtitle.invalidArchiveSelection`。
- 窗口权限、配置并发和凭据故障沿用 `auth.forbiddenWindow`、`storage.conflict` 和 `secrets.*`。只将瞬态连接故障、超时及忙队列标为可重试，含副作用的入口不因该标记自动重放。

### B9 · Tauri IPC、窗口权限与 Modules 页面

在 `setup` 完成 DB 迁移、装载配置与修复引用后托管引擎状态。每个 IPC 命令同时登记 `build.rs` 的 `AppManifest::commands`、`lib.rs` 的 `generate_handler!` 和对应 `allow-*`，处理器再次调用 `require_window_label`。当前 `main-settings` capability 同时匹配两个窗口，设置专用权限宜放在只匹配 `settings` 的增量 capability。 [应用命令清单](/C:/Users/zewen/repos/rex-windows/src-tauri/build.rs:1) · [命令注册](/C:/Users/zewen/repos/rex-windows/src-tauri/src/lib.rs:418) · [窗口校验函数](/C:/Users/zewen/repos/rex-windows/src-tauri/src/error.rs:91) · [现有窗口权限](/C:/Users/zewen/repos/rex-windows/src-tauri/capabilities/main-settings.json:1) · [播放器权限](/C:/Users/zewen/repos/rex-windows/src-tauri/capabilities/player.json:1)

| 窗口 | 命令与数据 |
|---|---|
| `main`、`settings` | `rexscript_list_modules` 获取脱敏清单。`main` 可用 `rexscript_list`、`rexscript_search`、`rexscript_detail`、`rexscript_resolve_stream` 和 `playback_start_module`。`settings` 的模块验证通过固定的模块、入口和参数 DTO 接入。播放候选返回展示字段与短期内部引用。 |
| `settings` | `rexscript_list_sources`、`rexscript_import_local`、`rexscript_import_url`、`rexscript_import_source`、`rexscript_refresh_source`、`rexscript_remove_source`、`rexscript_update_module`、`rexscript_rollback_module`、`rexscript_set_module_enabled`、`rexscript_uninstall_module`、`rexscript_get_module_params`、`rexscript_set_module_params`、`rexscript_clear_caches`、`rexscript_get_tmdb_config`、`rexscript_set_tmdb_config`。本地导入由原生文件选择器选取 `.js`，命令约束体积。 |
| `player` | `rexscript_search_danmu`、`rexscript_get_danmu_detail`、`rexscript_get_danmu_comments`、`rexscript_list_subtitles`、`rexscript_apply_subtitle`。只接收当前播放 `expectedGeneration` 及当前会话的候选引用，Rust 从 Coordinator 注入实际媒体上下文。换集后拒绝旧请求和迟到结果。归档解析由 `apply_subtitle` 内部调度。 |

设置页最小契约覆盖三种导入方式、源刷新、模块启停和更新、声明驱动的参数表单，以及 TMDB Key 设置、替换和清除。读 DTO 包含 `installId`、`sourceId`、名称、版本、能力、状态、`rev`，敏感值只返回 `isSet`。写 DTO 用 `expectedRev`，秘密操作区分保留、设置、清除；成功后发送仅含受影响 ID、修订和状态的事件。**TMDB 和模块凭据配置使用专用 DTO。** 当前 `settings_get_all` 可由播放器调用，而且 `settings://changed` 广播完整 `value`，因此凭据及反代配置应走设置专用接口。现有 Modules 导航项可直接接入页面。 [设置读取与广播](/C:/Users/zewen/repos/rex-windows/src-tauri/src/storage/mod.rs:153) · [Modules 导航项](/C:/Users/zewen/repos/rex-windows/src/pages/SettingsWindow.tsx:75)

## 2. 依赖选型

| 依赖 | 定案与 Windows 注意事项 |
|---|---|
| `rquickjs` | 首版锁定 **`0.14.0`** 做 MSVC 门禁，按默认 `std` 构建。已核对该版公开 `Runtime::execute_pending_job()`，可逐步执行并拿到 job 异常。`0.15.0` 的公开 `Ctx::drain_jobs()` 会一直推进到队列为空，升级前需验证能继续实现逐 job 预算和取消。两版默认求值均是 strict，必须显式覆盖。 |
| `rquickjs-sys` | `0.14.0` 发布包已有 `x86_64-pc-windows-msvc` 和 `aarch64-pc-windows-msvc` 绑定。首版关闭 `bindgen`，在原生 x64 MSVC 上验证 VS Build Tools、Windows SDK、`cl.exe` 的 C11 与 C11 atomics 支持。该版 Windows 构建脚本会设置 `CFLAGS`，需在干净环境验收。目标无预生成绑定且确需 `bindgen` 时，再配置匹配目标的 LLVM/libclang 与 SDK，单独验收该构建。 |
| QuickJS features | 关闭 `loader`、`dyn-load`、`futures`、`parallel` 和自定义 allocator features。宿主调度、classic 脚本及线程所有权直接实现。默认 allocator 支持 `set_memory_limit`，自定义 allocator 下该 API 可能不生效。 |
| `reqwest` / `cookie_store` | 复用锁定的 `reqwest 0.13.5` 传输依赖，使用独立客户端和显式出口配置。把已有传递依赖 `cookie_store 0.22.1` 提为直接依赖，由宿主按跳读取和更新，并配置公共后缀数据。域、路径、过期和 Secure 等规则交给现有库。 |
| `encoding_rs` / `flate2` | 采用锁文件已有的 `encoding_rs 0.8.44` 做严格 GB18030 回退，`flate2 1.1.11` 的纯 Rust 后端处理有界 raw deflate、zlib 和 gzip。复用现有 `base64`、`url`、`serde_json`、`zeroize` 和 `sha2`。 |

依赖门禁至少包含干净的 `x86_64-pc-windows-msvc` 编译与打包，以及 classic 顶层赋值、逐 job 推进、同步写后即读和无 DOM Cheerio 四个冒烟用例。编译通过后再锁定发行构建。 [Cargo.toml](/C:/Users/zewen/repos/rex-windows/src-tauri/Cargo.toml:15) · [Cargo.lock](/C:/Users/zewen/repos/rex-windows/src-tauri/Cargo.lock:405) · [rquickjs 0.14 Runtime](https://docs.rs/rquickjs/0.14.0/rquickjs/struct.Runtime.html) · [rquickjs 0.15 Ctx](https://docs.rs/rquickjs/0.15.0/rquickjs/struct.Ctx.html)

## 3. Phase 3 验收清单

| 规格 §5 条目 | Windows 通过条件 |
|---|---|
| **安装与调度** | 本地 JS、单 URL、模块源清单三条入口通过。用授权取得的四个官方模块在干净 VM 登记，验证 TMDB **12** 项、Bangumi **5** 项、弹幕 **3** 阶段及 AI **双入口**可调用。覆盖同版本重复导入、坏语法、超版本、缺函数、文件发布/DB 提交各阶段故障、失败保留旧安装、成功更新取消旧 VM 与结果、回滚后保持安装 ID 和设置。 |
| **JS 桥** | 对同一响应，便捷方法的 `decodable:false` 仍解析 JSON，通用 `request` 保留文本。验证回调 JSON 字符串、普通字符串、真值 `error`，以及 `ping`、存储同步写后即读、跨脚本隔离和显式共享。用上游 Cheerio 构建包跑官方 TMDB 片单和去重。含无限循环、短 job 自排队、OOM、挂起 Promise、迟到网络回包及其他模块仍能运行的夹具。 |
| **传输** | 模拟 JSON、HTML、GB18030、base64、raw deflate、zlib、gzip、解压损坏及超限。验证默认 20 秒、3–40 秒钳位、便捷方法丢弃超时、跳转拒绝、同源/跨源、Cookie 显式覆盖及不同 Cookie 状态的 GET 合并。比较 2xx、4xx、5xx 和传输失败的回调与 Promise。验证实际连接和每一跳均拦截非公共目标，插件及跨源请求中均无 Drivemby 鉴权。 |
| **播放、字幕** | 独立夹具覆盖 stream 单对象与数组、文件级头部映射、详情 `link` 与对象 ABI、字幕候选数组、`files` 的 JSON 字符串以及 `{fileName}`。覆盖归档重名及越界、插件媒体跳转和清单子资源、过期租约、播放器换集后的迟到响应。弹幕用两个来源返回相同数字 ID，三阶段保持完整复合身份，第三阶段命中绑定来源。 |
| **原版待对照** | 记录并精确复测详情路线及返回形状、清单与 TTL 默认值、参数同名优先级、Cookie 生命周期及显式头合并、各类特殊响应体、字幕附加文件提示和私有 `player` 合同。另保留 Bangumi 归档失败触发 `ReferenceError`、弹幕无 `URL` 和无 `commentId`、AI 服务错误三组回归。 |

另有三项发行门槛：`rex.db` 从 v0 新建和 v2 升级得出等价 schema，保留现有数据并有效备份；CredMan/DPAPI 引用在重启后保留，同时完成孤儿回收；三个窗口做 IPC 正负权限测试，确认播放器无法导入、改配置、读秘密或派发任意 URL。最终运行 Windows `cargo test`、`cargo clippy --all-targets -- -D warnings`、前端构建及 Tauri 打包验证。 [RexScript §5 验收矩阵](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:475) · [官方模块夹具要求](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:395) · [Phase 1 横切验收](/C:/Users/zewen/repos/rex-windows/docs/reviews/phase1-arch-review.md:342)

当前检出的仓库未包含四个官方 JS 夹具。可以先行实现并用规格夹具验证 Windows 合同，**官方模块兼容验收须待授权脚本到位后，在 Windows 运行时执行**。规格中已有的 8 项 Node 离线结果作为对照基线。 [现有 RexScript 骨架](/C:/Users/zewen/repos/rex-windows/src-tauri/src/rexscript/mod.rs:1) · [规格证据范围](/C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md:1)