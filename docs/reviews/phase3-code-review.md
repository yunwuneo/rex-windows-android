# Phase 3 终审代码审查 · RexScript v0.0.6

> 评审模型：Codex GPT 6.2 Sol (`reasoningEffort: high`)  
> 评审线程：[Phase 3 Final Code Review](t3-thread://v2/ea6b3e51-f585-41d1-baff-171612a08201/thread:delegated-task:command%3Amcp%3A2ecb9c1d-dcfe-4670-ad02-ac654cc86000%3Adelegate-task%3Ae45fca2e-ecbb-4dd6-9e94-e60f5b69682d)

## 终审结论 · Request Changes

Phase 3 有三项发布阻断。插件播放在进入 libmpv 前会被拒绝，字幕命令写完文件就返回成功，媒体代理还会把未经检查的清单引用交给播放器。SQLite 同步提交、模块修订失效和凭据输出也需要修复。

### Blocker

1. **插件播放入口拒绝自己签发的 URL**：`PluginMediaProxy` 生成 `/v1/p/`，协调器标为 `MediaOrigin::LocalProxy`，actor 只接受 `/v1/s/`；且日志脱敏只识别 `/v1/s/`。
2. **应用字幕返回成功时，播放器尚未收到字幕**：`rexscript_apply_subtitle` 未将物化后的字幕经 actor `sub-add` 挂载到 libmpv；`playback_start_module` 丢弃了流候选自带的字幕。
3. **媒体代理会放行未验证的清单内容**：HLS 探测依赖 64 字节 UTF-8 前缀，重写器只处理每行首个 `URI="..."`，且其他清单格式未拒绝直接透传。

### High

1. **普通视频响应受 16 MiB 整体读入上限约束**，且 HEAD 会下载上游响应体。
2. **凭据能经结果、日志和缓存离开模块**（`MediaItem` 返回原始头/签名 URL、缓存跳过条件不足、测试日志与 tracing 未脱敏）。
3. **地址和跨源凭据策略缺口**：缺少本机接口地址检查；跨源重定向与 HLS 子引用应改为白名单转发兼容头。
4. **`Widget.callSync` 可先报告写入失败再实际提交**：需区分排队超时与已开始事务，并以短锁等待后的最终 commit/rollback 回执为准。
5. **停用、改参和更新缺少统一的调用失效边界**（缓存命中前未校验启用态、KV 写未校验启用态、候选兑换未校验修订）。
6. **安装更新可复活已卸载模块、源刷新未核对 manifest.id 与 script.id、启动/加载未强制阻断 SHA-256 校验失败文件**。
7. **VM 存在跨调用微任务泄漏与串行退出耗尽 5s 看门狗风险**。
8. **播放器 IPC 参数授权越过 B9 会话边界**（`extraParams` 可覆盖宿主上下文、可直接提交任意弹幕原始 ID）。

### Medium

1. **HLS 子租约总量与生命周期缺少共享会话约束与去重**。
2. **ZIP 校验需核对本地头、实际输出长度、Windows 上标设备名及大小写/尾随点空格路径歧义**。
3. **TMDB 配置热加载需串行化或按 `rev` 单调更新，事务内解析 `keep`**。
4. **前端参数编辑需锁定打开时的 `rev`，并按声明渲染 `enumeration`/`belongTo`/`constant`/`folder`**。
5. **结果缓存需补齐 Cookie Jar 可变态标记与各入口缓存策略**。

### Low

1. **本地导入需在前端读取及 Rust 暂存前先做体积检查**。
2. **`cache.db` v1→v2 迁移测试需补验 `image_cache` 保留**。
