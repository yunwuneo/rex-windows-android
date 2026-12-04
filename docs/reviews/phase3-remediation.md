# Phase 3 终审整改清单 · RexScript v0.0.6

针对终审报告 [phase3-code-review.md](./phase3-code-review.md) 中的全部 **3 项 Blocker、8 项 High、5 项 Medium、2 项 Low**（共 18 项），已完成全量代码修复、真实 `libmpv-2.dll` 集成回归与自动化测试验证。

## 逐项整改对照

### Blocker（全部清零）

1. **Blocker 1 — 插件播放入口与 `/v1/p/` 令牌脱敏**
   - 在 `src-tauri/src/player/actor.rs` 新增 Rust 私有来源 `MediaOrigin::PluginProxy { port }`，严格校对 `http://127.0.0.1:{port}/v1/p/...`（禁止 userinfo、query、fragment、其他路径与端口）。
   - 在 `src-tauri/src/player/ffi.rs` 新增 `ReferencePolicy::PluginProxyHls`，为 `MediaOrigin::PluginProxy` 设置 `access-references=yes` + `load-unsafe-playlists=no` + `demuxer-lavf-o=protocol_whitelist="http,tcp,crypto,hls"`，使 libmpv 可安全播放受控代理重写后的多级 HLS 清单与分片，同时禁止任何 `file://` / `smb://` / 直连绕过。
   - 在 `src-tauri/src/player/ffi.rs` 的 `redact_proxy_token_segments` 与 `sanitize_single_line` 同步补齐 `/v1/p/<token>` 脱敏并修复二次脱敏幂等性。
2. **Blocker 2 — 字幕物化真实挂载至 libmpv & 流候选外带字幕接入**
   - 在 `src-tauri/src/player/actor.rs` 新增 `MediaOrigin::PluginSubtitle { root_dir }`（强校验规范化后为 `root_dir` 内普通文件）与 `ActorCommand::AddSubtitle`（带 `expected_gen` 强校验并执行 libmpv `sub-add`）。
   - 在 `src-tauri/src/player/mod.rs` / `coordinator.rs` 新增 `add_subtitle_coordinated` / `add_plugin_subtitle`；`rexscript_apply_subtitle` 在返回 `Ok` 前通过 `coordinator.add_plugin_subtitle(...)` 确认 libmpv 挂载成功。
   - `playback_start_module` 通过 `hub.materialize_direct_subtitle(...)` 将流候选自带字幕经受控出口下载并作为 `MediaOrigin::PluginSubtitle` 传入 `start_plugin_stream`。
   - 新增真实 `libmpv-2.dll` + FFmpeg 集成测试 `real_mpv_plays_plugin_proxy_hls_and_attaches_plugin_subtitles`，端到端验证多级 HLS（master -> variant -> `.ts`）、初始外带字幕与动态 `AddSubtitle` 挂载及过期代际/越界路径拒绝。
3. **Blocker 3 — 媒体代理清单嗅探、全属性重写与不支持清单拦截**
   - `src-tauri/src/rexscript/media.rs` 改用 `String::from_utf8_lossy` 做无截断短清单安全嗅探（支持 `< 64B` 清单与多字节边界），对非 HLS 的清单格式（DASH `.mpd`、`.pls`、`.asx`、`.xspf`、普通 `.m3u`、HTML/XML、纯文本 URL 列表）直接返回 HTTP `502` 拒绝透传。
   - 重写器 `rewrite_all_tag_uri_attrs` 改为循环扫描整行、大小写不敏感匹配所有 `URI="..."` 属性，确保同一标签行多个 URI 均经出口校验与子租约重写。

### High（全部清零）

1. **High 1 — 无 16 MiB 上限真流式转发与真 `HEAD` 语义**
   - `src-tauri/src/rexscript/net.rs` 新增 `StreamingHopResponse`、`RawHttpTransport::execute_hop_stream`、`RexNetService::fetch_controlled_media_stream`；`ReqwestEgressTransport` 逐块推送 `Bytes` 至有界 `mpsc` 通道，且 `HEAD` 不下载响应体。
   - `PluginMediaProxy` 使用 `ChannelStreamBody`（`BoxBody`）逐块透传普通二进制媒体（支持 `> 16 MiB` 与即时租约取消），仅对 HLS 清单使用 `2 MiB` 有界缓冲。
2. **High 2 — 凭据外泄封堵（IPC、日志、磁盘缓存）**
   - `MediaItem::contains_credentials_or_signed_urls()` 与 `MediaItem::sanitized_for_ipc()` 剥离 `custom_headers`、字幕 `headers`、敏感 `extra` 键，并对签名/凭据 URL 脱敏；含凭据的结果跳过 `cache.db` 落盘。
   - `vm.rs` 所有 `console.*` 日志经 `sanitize_log_message` 脱敏后再写入 tracing 与日志缓冲；`invoke_test_entry` 对返回 `payload` 做递归脱敏。
3. **High 3 — 本机接口地址阻断与跨源白名单请求头**
   - `net.rs` 新增 `local_interface_ips()` 与统一 `is_allowed_egress_ip(ip)`，在 URL 校验与 DNS 解析校验中同时阻断本机网卡 IP。
   - 跨源重定向与 HLS 跨源子请求均改用严格白名单 `is_cross_origin_safe_header`，不再仅靠黑名单剥离自定义鉴权头。
4. **High 4 — `Widget.callSync` 同步 SQLite 写入最终状态一致性**
   - `src-tauri/src/storage/db.rs` 的 `write_sync_bounded` 通过 `AtomicBool` 区分“尚未开始排队超时”与“事务已开始”，并临时将 SQLite `busy_timeout` 降至 `1000ms`（事务结束后恢复 `5000ms`）；一旦开始执行即等待最终 commit/rollback 回执，杜绝向 JS 误报失败而磁盘已提交。
5. **High 5 — 停用、改参、更新、回滚与卸载的统一失效边界**
   - 所有 `invoke_*` 在查询 `cache.db` 前先执行 `ensure_module_enabled(&row)?`；`write_result_cache` 写入前二次校验 `cache_epoch` 与 `verify_module_rev_active`。
   - `set_module_enabled` 与 `set_module_params` 均递增 `install_rev`、驱逐 VM、吊销候选（`revoke_install_candidates`）并清理结果缓存；`vm.rs` 的 5 类 KV 写操作统一校验 `install_rev == ? AND is_disabled = 0`。
   - `playback_start_module`、`materialize_subtitle_candidate` 与播放器弹幕命令兑换候选前均执行 `verify_module_rev_active`。
6. **High 6 — 安装/更新防复活、源清单 ID 一致性与文件完整性强制校验**
   - `stage_probe_and_commit` 的 `explicit_update` 绑定 `(install_id, install_rev)`，卸载后绝不回退 `INSERT` 复活；`sync_manifest_entries` 传入 `expected_widget_id` 强校验 `WidgetMetadata.id == entry.id`。
   - `get_or_spawn_vm` 强制校验磁盘脚本 SHA-256 与体积上限，失败返回 `rexscript.install.integrityFailed`；`startup_hydrate_and_recover` 发现损坏时自动回滚至已校验的 `prev_file_path`，无可用回滚则置 `is_disabled = 1`。
7. **High 7 — 跨调用微任务收敛与共享预算并行退出**
   - `vm.rs` 每次调用结算后在 20ms / 64 jobs 有界预算内排空尾随微任务；超限则标记 VM 为不可复用，防止污染后续调用。
   - `ScriptEngineHub::shutdown` 先向全部活跃 VM 广播 `signal_shutdown()`，再通过 `std::thread::scope` 在单一共享 `800ms` 截止时间内并行 `join_until(deadline)`。
8. **High 8 — 播放器 IPC 严格会话边界与不透明弹幕引用**
   - 移除 `player` 窗口全部 `extraParams` 自由覆盖字段，改由 Coordinator 注入权威 `title`/`runtime` 并仅接受可选 `keywordOverride`/`languageHint`。
   - 新增 `PlayerDanmuAnimeView` (`animeRef`) 与 `PlayerDanmuEpisodeView` (`episodeRef`)，绑定 `(installId, installRev, expectedGeneration)` 并在会话结束或模块变更时统一撤销，原始复合 ID 不再暴露给前端或允许伪造。

### Medium & Low（全部清零）

- **Medium 1**：`PluginMediaProxy` 引入共享 `MediaSessionState`，跨子清单统一去重与共享 2048 上限，`bind_generation` 与 `revoke_generation` 同步覆盖所有已签发子租约。
- **Medium 2**：`BoundedZipArchive` 增加 Local File Header 与 Central Directory 交叉校验（方法、原始文件名、非 data-descriptor 时的 CRC/压缩前后长度）、实际解压字节数强校验、Windows 上标设备名（`COM¹..³`/`LPT¹..³`）及尾随点/空格段拦截、大小写不敏感路径/文件名重复冲突拒绝。
- **Medium 3**：`HubInner` 新增 `tmdb_lock: Mutex<()>` 串行化 TMDB 配置写入与运行态热重载，在 SQLite 事务内解析 `"keep"` 并返回待清理的旧凭据引用。
- **Medium 4**：`ModulesSettingsPane.tsx` 打开参数编辑器时锁定 `editingParamsRev` 提交 CAS，并按声明渲染 `enumeration`（下拉选择）、`belongTo`（条件显隐）、`constant`（只读值）、`folder`（宿主只读提示）与数值/占位符建议。
- **Medium 5**：`vm.rs` 追踪安装维度 Cookie Jar 状态并置 `used_mutable_state`，`invoke_search` / `invoke_danmu_search` / `invoke_danmu_detail` 均接入分层 TTL 缓存且严格跳过敏感或可变态结果。
- **Low 1**：前端 `handleLocalFileChange` 在调用 `file.text()` 前拦截 `> 4 MiB` 文件；Rust `stage_probe_and_commit` 在写入暂存文件前先校验 `MAX_SCRIPT_SOURCE_BYTES`。
- **Low 2**：`rex_db_v2_to_v3_and_cache_db_v1_to_v2_preserve_existing_data` 补齐 `image_cache` 表既有记录保留断言。


## 第二轮复审缺口定向闭环（针对初轮复审剩余项）

1. **B3（跨块嗅探、无引号 `URI=` 与重写后强校验）**
   - `src-tauri/src/rexscript/media.rs` 改为循环读取至多 `4096 B`（或 EOF）再做清单分类，阻断 `#EXT` + `M3U` / `<M` + `PD` 等跨网络分块绕过，并同步阻断 `# MPV` EDL 与裸 `http://`/`https://`/`file://`/`smb://` 文本列表。
   - `find_next_uri_attr` 支持双引号 `URI="..."`、单引号 `URI='...'` 及 FFmpeg 兼容的无引号 `URI=http://...`（重写后统一加双引号）；重写完成后执行 `verify_no_escaped_urls_in_hls`，强制要求重写结果中所有 `scheme://` 均严格落在本机 `http://127.0.0.1:{port}/v1/p/` 前缀内，否则返回 502。
2. **H1（移除长媒体 30 秒总期限 & 压缩二进制直通）**
   - `ReqwestEgressTransport::execute_hop_stream` 移除会截断长视频的 reqwest 整请求 `.timeout(...)`，改为仅对响应头等待施加 `req.timeout`，响应体流式读取仅受单块空闲超时（60s）与取消令牌约束。
   - `media.rs` 对已知音视频 MIME（`video/*` / `audio/*`，排除播放列表类型）即使携带 `Content-Encoding` 也不进入 2 MiB 清单缓冲，直接流式透传。
3. **H2 & H3（全字段/嵌套 `extra`/异常文本脱敏 + Windows 全网卡 IP 枚举）**
   - `MediaItem::contains_credentials_or_signed_urls()` 与 `sanitized_for_ipc()` 覆盖 `cover_url`、`poster_path`、`detail_poster`、`backdrop_path`、`backdrop_paths`、`video_url`、`preview_url`、`link`、`external_subtitles` 及递归嵌套 `extra` 键与签名 URL。
   - `vm.rs` 所有脚本异常路径（同步抛错、未处理 Promise 异常、异步回调异常、拒绝值）统一经 `sanitize_log_message` 脱敏后再返回 IPC。
   - `net.rs` 在 Windows 上直接调用 Win32 `GetAdaptersAddresses`（`windows 0.62` `Win32_NetworkManagement_IpHelper` + `Win32_Networking_WinSock`）枚举全部网卡（主/次/虚拟/VPN）的所有 IPv4/IPv6 单播地址，避免漏判次要网卡或辅助公网地址。
4. **H4（三态原子 CAS 消除先报错后提交窗口）**
   - `src-tauri/src/storage/db.rs` 的 `write_sync_bounded` 采用 3 态 `AtomicU8` CAS（`PENDING -> STARTED` vs `PENDING -> CANCELLED`）：排队超时仅在成功将任务原子置为 `CANCELLED`（写线程绝不执行 SQL）时立即返回 `storage.busy`；一旦写线程先赢得 `STARTED`，调用方无条件等待 SQLite 事务（内部 `busy_timeout = 1000ms`）的真实 commit/rollback 回执。
5. **H5 & H6（异步终点修订复核 & 源刷新防并发卸载复活）**
   - `playback_start_module` 在完成外带字幕下载后、签发租约与启动播放前二次调用 `verify_module_rev_active`；`rexscript_apply_subtitle` 在字幕下载解包完成后、`add_plugin_subtitle` 挂载前二次调用 `verify_module_rev_active`。
   - `read_result_cache` 命中时统一二次校验 `verify_module_rev_active`、`cache_epoch` 与 `jar_rev == 0`。
   - `fetch_and_update_single_source` 与 `sync_manifest_entries` 查到旧安装后不再用 `.ok()` 吞掉 `load_module_row` 失败，防止并发卸载后回退为 `INSERT` 复活模块。
6. **H7（全部提前异常出口排空尾随微任务）**
   - 抽取 `drain_trailing_microtasks(rt, interrupt_state)`，覆盖正常结算、同步入口抛错、未处理 Promise 作业异常与异步回调抛错的全部退出路径，残留或失败时标记 VM 为不可复用。
7. **H8（`keywordOverride` 不覆写权威 `title`）**
   - `rexscript_search_danmu` 中 `keywordOverride` 仅写入 `keyword`，保留 Coordinator 注入的权威 `title`。
8. **M1（子令牌原子提交 & `sessions_by_gen` 锁内绑定代际）**
   - `rewrite_hls_playlist` 先在局部暂存新子令牌，仅在整个清单重写与安全复核全部通过后一次性提交至 `child_tokens` 与 `running.leases`。
   - `PlaybackCoordinator::start_plugin_stream` 在持有 `sessions_by_gen` 互斥锁期间即完成 `hub.media_proxy().bind_generation(lease_token, gen)`，保证 `bind_generation` 严格 happens-before 任意 `Ended` 事件的 `revoke_generation`。
9. **M2 & M5（ZIP bit-3 标志一致性 & Cookie Jar 缓存隔离 + `invoke_stream` 短 TTL 缓存）**
   - `BoundedZipArchive::extract_entry` 强校验 `(lfh_flags & 0x0008) == (item.flags & 0x0008)`，防止仅在单侧伪造 data-descriptor 标志绕过 CRC/长度核对。
   - `compute_result_cache_key` 纳入 `jar_rev`，且 `read_result_cache` 在 `jar_rev > 0` 时直接跳过磁盘缓存；`invoke_stream` 为无敏感入参、无自定义头、无签名 URL 的纯净流解析接入短 TTL 缓存（上限 120s）。


## 第三轮复审残项闭环

1. **B3（全 4 KiB 分类 + 压缩响应统一流式解压后再分类）**
   - `PluginMediaProxy` 上游请求显式携带 `Accept-Encoding: identity`；若上游仍返回压缩流，仅允许可检验的 `gzip`/`deflate` 通过 `spawn_streaming_decompressor` 流式解压为明文（并剥离 `Content-Encoding`/`Content-Length`），未知压缩（如 `br`）直接返回 502。
   - `classify_media_kind` 检查完整累积的 4096 B 前缀（不再截断至 512 B），确保伪装为 `video/mp4` 的压缩清单（如 gzipped DASH/HLS）在进入播放器前被完整分类并拦截或重写，同时真实大体积压缩 MP4 仍无 2 MiB 上限流式转发。
2. **H1（通道背压时响应取消）**
   - `ReqwestEgressTransport::execute_hop_stream` 的泵送任务在 `tx.send(...)` 上同样 `tokio::select!` 监听 `cancel.cancelled()`，租约吊销时即使下游通道满也立即释放上游连接。
3. **H2（完整 `MediaItem` URL 覆盖、全 VM 异常脱敏 & UTF-8 切分安全）**
   - `MediaItem::contains_credentials_or_signed_urls()` 与 `sanitized_for_ipc()` 补齐 `peoples[].avatar`、`trailers[].video_url`、`trailers[].cover_url` 与 `trailer_urls[]`。
   - `vm.rs` 在 `extract_js_exception` 统一经 `sanitize_log_message` 脱敏，覆盖顶层 eval、安装 probe 及所有回调/作业异常。
   - `ffi.rs::sanitize_single_line` 改为按 UTF-8 字符边界（`chars().next()` / `ch.len_utf8()`）推进，杜绝含非 ASCII 字符的 URL 触发切片 panic。
4. **H3（Windows 网卡枚举失败 fail-closed）**
   - `net.rs::local_interface_ips()` 在 Windows 上直接返回 `enumerate_windows_adapter_ips()` 的 `Option<Vec<IpAddr>>`，若 `GetAdaptersAddresses` 失败则返回 `None`，`is_allowed_egress_ip` 直接 fail-closed 返回 `false`，不再静默退回 UDP/主机名猜测。
5. **H5（播放/字幕挂载加装每模块互斥锁 & 缓存命中单事务原子核验）**
   - `ScriptEngineHub::lock_install` 暴露每模块安装锁，`playback_start_module` 与 `rexscript_apply_subtitle` 在完成下载解包后持锁完成 `verify_module_rev_active` 至 `start_plugin_stream` / `add_plugin_subtitle` 提交，消除并发停用/更新的 TOCTOU 窗口。
   - `read_result_cache` 命中时在单条 SQLite 查询内原子核验 `(is_disabled, install_rev, cache_epoch)`。
6. **H6（下载前锁定旧安装身份防卸载复活）**
   - `fetch_and_update_single_source` 与 `sync_manifest_entries` 均在 `fetch_controlled_bytes` 之前查询 `existing` 及其 `install_rev`，确保下载期间并发卸载不会回退到 `INSERT` 复活模块。
7. **H7 & M5（已结算后的作业异常强制淘汰 VM + 排空微任务后再读取 `used_mutable_state`）**
   - `vm.rs` 记录 `job_exception_occurred` 并在结算退出时合并到 `trailing_dirty`，确保已结算后发生的 Promise 作业异常绝不继续复用 VM。
   - `vm.rs` 先执行 `drain_trailing_microtasks` 再从 `current_state` 读取 `used_mutable_state` 与 `logs`，保证尾随微任务触发的 KV 访问准确阻断缓存写入。
8. **M1（子租约提交前持锁复核取消态）**
   - `rewrite_hls_playlist` 在持有 `running.leases.write()` 锁时二次检查 `parent_lease.session.cancel.is_cancelled()`，避免并发撤销后残留已失效子租约。


## 第四轮最终残项闭环（B3、H2、H6 最后三处边界）

1. **B3（全 `Content-Encoding` 头部聚合 + 跨源保留 `Accept-Encoding`）**
   - `media.rs` 聚合全部 `Content-Encoding` 头部并拆分逗号分隔令牌（跳过 `identity`）：多层叠加编码或未知编码直接 502，单层 `gzip`/`deflate` 统一流式解压后再进入 4 KiB 分类；`net.rs` 的 `collect_response_headers` 拒绝无法转为有效 ASCII 文本的 `Content-Encoding` 头部（返回 `rexscript.http.decodeFailed` 并在媒体代理映射为 502），绝不静默丢弃。
   - `net.rs` 将 `accept-encoding` 纳入 `CROSS_ORIGIN_SAFE_HEADERS`，确保跨源重定向继续携带 `Accept-Encoding: identity`。
2. **H2（IPv6 `[...]` 主机 URL 扫描不断裂）**
   - `ffi.rs::sanitize_single_line` 识别 `://[` 后的 IPv6 主机字面量并在闭合 `]` 后继续扫描完整路径与查询参数，确保 `https://[2001:db8::1]:8443/v?token=...` 中的敏感查询参数完整脱敏。
3. **H6（源清单下载前全量快照旧安装身份）**
   - `manager.rs` 在 `refresh_source` 与 `import_source_manifest` 下载清单 JSON 之前即通过 `snapshot_installs_for_source_id` / `snapshot_installs_for_source_uri` 快照该源下全部 `(widget_id -> (install_id, install_rev))`，确保在清单下载或前序条目下载期间被卸载的模块轮到时走显式更新分支并返回不存在错误，绝不回退 `INSERT` 复活。


---

## 终审复审结论 · Approve

- 复审模型：Codex `gpt-6.2-sol` (`reasoningEffort: high`)
- 最终批准线程：[Phase 3 Final Code Re-review (Round 5)](t3-thread://v2/ea6b3e51-f585-41d1-baff-171612a08201/thread:delegated-task:command%3Amcp%3A2ecb9c1d-dcfe-4670-ad02-ac654cc86000%3Adelegate-task%3A5029f87c-d960-4012-bfb4-2204577a1c68)
- 全部 18 项问题（Blocker 1–3、High 1–8、Medium 1–5、Low 1–2）已全量闭环；`cargo clippy --all-targets -- -D warnings` 0 告警，`cargo test` 85/85 通过（含真实 `libmpv-2.dll` + FFmpeg 多级 HLS 播放与字幕挂载集成测试），`pnpm build` 通过。
