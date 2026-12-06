# Rex for Windows — 多智能体协作与子代理分配规范

本项目采用「指挥官（主代理）+ 专职子代理」协作模式推进所有开发阶段（Phase 0–5 及后续迭代）。所有任务均须遵守以下子代理模型与职责分配规则：

## 1. 子代理角色与模型分配

| 角色 | 适用任务范围 | 指定 Provider / Model / 参数 | 降级策略 |
|---|---|---|---|
| **指挥官（Coordinator）** | 需求对齐、任务拆解、进度统筹、汇总验收、最终决策 | 主会话模型 | — |
| **代码审查 / 架构评审子代理** | 架构方案评审、关键技术选型把关、阶段代码 Review、安全性与边界检查 | **Google Antigravity** / `gemini-4-neon` (`thought_level: "extra"`)  | 当 Gemini 4 Neon 不可用时，降级至 **Codex** / `gpt-6.2-sol` (`thought_level: "high"`) |
| **UI/UX 设计子代理** | 全部 UI/UX 视觉设计、布局规范、交互动效、组件设计与界面走查 | **Google Antigravity** / `claude-opus-5-5` (`thought_level: "high"`) | 当 Claude Opus 5.5 不可用时，降级至 **Google Antigravity** / `gemini-4-neon` (`thought_level: "xhigh"`) |
| **测试与排错子代理** | 单元/集成测试编写与执行、构建排错、运行时 Bug 定位与修复验证 | **Codex** / `gpt-6.2-sol` (`reasoningEffort: "high"`) | 若目标环境无 `gpt-6.2-sol`，须先向用户确认替代模型后再派发，不得静默切换 |
| **简单检索与总结子代理** | 文档/依赖/API 资料检索、目录巡检、信息整理与摘要 | **Google Antigravity** / `gemini-4-hydrogen` (`thought_level: "high"`) | — |
| **远程 Mac 逆向分析子代理** | 在 `Neo的MacBook Air`（`/Users/neo/TestReverse`）上遵循 `reverse-engineer-anything` Skill 进行 Rex 静态/反汇编取证 | 远程环境 `Neo的MacBook Air`：**Codex** / `gpt-6.2-sol` (`reasoningEffort: "high"`) | — |
| **实现子代理（Implementation）** | 脚手架搭建、Rust 后端模块与 React 前端页面编码 | **Codex** / `gpt-6.2-sol` (`reasoningEffort: "xhigh"`)  | — |

## 2. 协作纪律

1. **规格驱动**：所有实现均以 [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) 与 `docs/specs/` 下的三份技术规格书为单一事实源（SSOT）。
2. **评审先行 / 闭环验收**：
   - 每个阶段涉及核心架构或高风险平台边界（如 Win32 HWND + libmpv 覆层、RexScript 同步桥、SMB 代理）时，先由架构评审子代理把关，再实施编码；
   - 实现完成后由测试与排错子代理验证编译与测试，再由代码审查子代理做终审。
3. **跨环境只读原则**：调用 `Neo的MacBook Air` 做 Rex 补充逆向时保持只读，不修改原 `/Users/neo/TestReverse` 文件。
