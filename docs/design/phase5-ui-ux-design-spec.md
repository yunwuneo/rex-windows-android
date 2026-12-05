# Rex for Windows · Phase 5 UI/UX 设计规格（1:1 播放器体验与打磨）

> **范围**：Win32 透明覆层视觉与材质边界、`54px` 顶栏与可编辑状态工具栏、`96px` 底栏与增强型时间轴、左上角起播规格 HUD、100% 原创 Canvas 像素恐龙起播动画与再缓冲/错误态、高帧率弹幕 Canvas 渲染层、片段跳过交互层与手动标记编辑器、右侧停驻 `320px`（窄窗转底部）7 大播放抽屉面板、8 项可录制快捷键与手势状态机、双语文案结构与 Vitest 自动化验收矩阵。
> **交付对象**：前端实现子代理（React 19 + TypeScript + Tailwind CSS v4 + Zustand + Tauri 2）及后端协同接口对齐参考。
> **依据（SSOT）**：[ARCHITECTURE.md](file:///C:/Users/zewen/repos/rex-windows/docs/ARCHITECTURE.md) · [02-rexscript-runtime.md](file:///C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md) · [03-ui-ux-and-player.md](file:///C:/Users/zewen/repos/rex-windows/docs/specs/03-ui-ux-and-player.md) · [phase1-ui-ux-design-spec.md](file:///C:/Users/zewen/repos/rex-windows/docs/design/phase1-ui-ux-design-spec.md) · [phase4-ui-ux-design-spec.md](file:///C:/Users/zewen/repos/rex-windows/docs/design/phase4-ui-ux-design-spec.md)
> **本文性质**：纯 UI/UX 设计规格，不修改任何 `src/` 或 `src-tauri/` 代码。

---

## 1. 播放器视觉语言、材质平台边界与存量清理

### 1.1 Win32 透明 Owned WebView2 覆层材质边界【SSOT】

根据 [ARCHITECTURE.md §2.1](file:///C:/Users/zewen/repos/rex-windows/docs/ARCHITECTURE.md#L55-L58)，Windows 播放器采用双层原生窗口合成（方案 A）：独立 Win32 视频宿主（`RexVideoHost`）通过 `--wid=<hwnd>` 由 `libmpv` 渲染 D3D11 视频流，Tauri `player` 窗口作为透明 Owned WebView2 覆层叠加其上。

1. **禁止跨窗口 `backdrop-filter`**：WebView2 的 CSS `backdrop-filter` 无法采样底层另一个 Win32 宿主窗口的 D3D11 表面。播放器内**所有**浮层、按钮、HUD、气泡、抽屉与下拉菜单一律使用 **`.rex-player-glass`** 体系，严禁依赖实时背景模糊。
2. **三档着色不透明度阶梯（`0.86–0.90`）**：

| 表面层级 | 适用组件 | 背景着色底 | 边框与内高光 | 阴影 |
|---|---|---|---|---|
| **Tier 1 · 轻浮层（`0.86`）** | 缩略图时间气泡、右上再缓冲胶囊、顶部回显气泡、Tooltip | `rgba(18, 23, 35, 0.86)` | `1px solid rgba(255, 255, 255, 0.14)` + `inset 0 1px 0 rgba(255, 255, 255, 0.12)` | `0 8px 24px rgba(0, 0, 0, 0.42)` |
| **Tier 2 · 标准覆层（`0.88`）** | `.rex-player-glass` 默认：顶底栏胶囊按钮、起播规格 HUD、跳过片段胶囊、起播恐龙卡 | `rgba(18, 23, 35, 0.88)` | `1px solid rgba(255, 255, 255, 0.14)` + `inset 0 1px 0 rgba(255, 255, 255, 0.12)` | `0 12px 32px rgba(0, 0, 0, 0.45)` |
| **Tier 3 · 高对比面板（`0.90`）** | 右侧停驻抽屉 / 窄窗底部抽屉、居中错误卡、定制工具栏 Popover、抽屉内 `Select` 弹层 | `rgba(18, 23, 35, 0.90)` | `1px solid rgba(255, 255, 255, 0.16)` + `inset 0 1px 0 rgba(255, 255, 255, 0.14)` | `0 16px 40px rgba(0, 0, 0, 0.56)` |

3. **Cinema-Dark 独立色域隔离（防止浅色全局主题漏白底）**：
   - 无论主窗口/设置页处于 `light` 还是 `dark` 主题，播放器覆层始终维持暗影院语义色域，确保视频前方文字对比度 ≥ `7:1`（次文字 ≥ `4.5:1`）。
   - 在 [tokens.css](file:///C:/Users/zewen/repos/rex-windows/src/design-system/tokens.css) 中为 `html.window-player` 声明独立语义变量覆写，使复用自 Phase 4 的 `Switch`、`Select`、`SegmentedControl`、`InlineBanner`、`Chip`、`TextField`、`SpecBadge`（含其 Portal 弹层）在播放器内自动切换为暗色高对比表面，绝不渲染浅色白底：

```css
/* Player overlay always uses cinema-dark tokens even when global theme is light */
html.window-player {
  color-scheme: dark;
  --page: #0d111a;
  --surface: rgba(18, 23, 35, 0.90);
  --group: rgba(255, 255, 255, 0.08);
  --text: #f2f5fa;
  --text-muted: rgba(242, 245, 250, 0.74);
  --text-subtle: rgba(242, 245, 250, 0.56);
  --accent: var(--player-accent);        /* #9ab5ff */
  --accent-soft: rgb(154 181 255 / 0.18);
  --on-accent: #0e1a3a;
  --line: rgba(255, 255, 255, 0.14);
  --line-strong: rgba(255, 255, 255, 0.24);
  --success: #6fd69a;
  --success-soft: rgb(111 214 154 / 0.16);
  --warning: #f2b866;
  --warning-soft: rgb(242 184 102 / 0.16);
  --danger: #ff8a80;
  --danger-soft: rgb(255 138 128 / 0.16);
  --focus-ring: 0 0 0 2px #0d111a, 0 0 0 4px var(--player-accent);
}

/* Any shared popover using .rex-glass inside PlayerWindow maps cleanly to .rex-player-glass */
html.window-player .rex-glass {
  backdrop-filter: none !important;
  -webkit-backdrop-filter: none !important;
  background-color: rgba(18, 23, 35, 0.90);
  border: 1px solid rgba(255, 255, 255, 0.16);
  box-shadow:
    inset 0 1px 0 0 rgba(255, 255, 255, 0.14),
    0 16px 40px rgba(0, 0, 0, 0.56);
}

.rex-player-glass-soft {
  background-color: rgba(18, 23, 35, 0.86);
  border: 1px solid rgba(255, 255, 255, 0.14);
  box-shadow:
    inset 0 1px 0 0 rgba(255, 255, 255, 0.12),
    0 8px 24px rgba(0, 0, 0, 0.42);
}

.rex-player-glass-panel {
  background-color: rgba(18, 23, 35, 0.90);
  border: 1px solid rgba(255, 255, 255, 0.16);
  box-shadow:
    inset 0 1px 0 0 rgba(255, 255, 255, 0.14),
    0 16px 40px rgba(0, 0, 0, 0.56);
}
```

4. **`interface.reducedTransparency` 实色降级（补齐 `tokens.css` 缺口）**：
   - 当 `:root[data-reduced-transparency="true"]` 激活时，所有 `.rex-player-glass` / `.rex-player-glass-soft` / `.rex-player-glass-panel` 及 `html.window-player .rex-glass` 降级为不透明实色：

```css
:root[data-reduced-transparency="true"] .rex-player-glass,
:root[data-reduced-transparency="true"] .rex-player-glass-soft,
:root[data-reduced-transparency="true"] .rex-player-glass-panel,
:root[data-reduced-transparency="true"].window-player .rex-glass {
  background-color: #141a27 !important;
  border-color: rgba(255, 255, 255, 0.24) !important;
}
```

5. **`interface.reducedMotion` / `prefers-reduced-motion` 双联动降级**：
   - 继承 [App.tsx](file:///C:/Users/zewen/repos/rex-windows/src/app/App.tsx#L43-L54) 已同步至 `player` 窗口的 `data-reduced-motion="true"` 与 `useReducedMotion()` Hook：
   - 顶底控条、HUD、跳过胶囊、顶部回显气泡、右侧/底部抽屉**禁用位移/缩放过渡**（`transform: none`），仅保留 `100ms` 纯透明度显隐；
   - `PixelDinoLoader` 停止步态/呼吸/雨丝循环帧，渲染静态像素恐龙（详见 §5.3）；
   - `DanmuCanvas` 自动将滚动弹幕降速至 `0.6×` 并提示用户可切为固定模式（详见 §6.4）；
   - 主播放圆钮取消 `hover:scale-105`，改为纯明度反馈；再缓冲图标改用静态图标替代旋转 `SpinnerIcon`。

### 1.2 严格 6 级字号体系与 `.tabular-nums` 规范

清理现有 [PlayerWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/PlayerWindow.tsx) 中的 `13px`（准备中/错误正文）与 `15px`（错误标题），全部收敛至设计系统 6 级字号：

| 用途 | 规范字号 / 行高 / 字重 | 典型应用位置 |
|---|---|---|
| **Micro Badge（特例）** | `11px / 14px` `600` | `20–22px` 高的规格徽标（`4K`/`DV`/`Atmos`）、快退快进秒数微角标、双字幕 `2` 计数徽标、DEV 诊断胶囊 |
| **Caption** | `12px / 16px` `400 / 500` | 顶栏副标题与传输摘要、当前/总时长/剩余时长、拖动时间、HUD 次行技术参数、抽屉说明文字与技术明细表、音量百分比、倍速胶囊、跳过倒计时副文 |
| **Body** | `14px / 20px` `400 / 600` | 顶栏片名（`600`）、错误详情正文、跳过胶囊主文（`600`）、抽屉列表项与设置行标题、顶部回显气泡文案、起播加载提示文案 |
| **Emphasis** | `16px / 22px` `600` | 抽屉顶部面板标题、居中错误卡标题、片段编辑器实时当前时间大读数 |
| **Section** | `20px / 28px` `600` | 全屏/强强调状态大号数值（如大号中心延迟校准读数，按需） |

**强制 `.tabular-nums` 清单**：当前播放时间、总时长/剩余时长、拖动悬停时间、视频分辨率、帧率（`fps`）、码率（`Mbps`）、位深（`bit`）、缓存秒数、下载速度、音量百分比、倍速数值、音轨/字幕延迟秒数、弹幕总条数/屏蔽数、片段起止点与倒计时秒数、代次号（`#gen`）与 DPI。

### 1.3 覆层 Z-Index 严密层级栈

| 层级 | `z-index` | 组件与交互属性 |
|---|---|---|
| L0 透明舞台热区 | `z-0` | 点击显隐 / 双击全屏 / 长按临时加速手势捕获区 |
| L1 弹幕渲染画布 | `z-10` | `DanmuCanvas`（恒为 `pointer-events-none`，不拦截舞台手势） |
| L2 播放状态浮层 | `z-20` | `PixelDinoLoader`（`pointer-events-none`）、右上再缓冲胶囊（`pointer-events-none`）、居中错误卡（`pointer-events-auto`） |
| L3 起播规格 HUD | `z-25` | `StartupSpecHud`（左上角，默认 `pointer-events-none`，避免误截点击） |
| L4 片段跳过胶囊 | `z-30` | `SkipOverlay`（右下角安全区，`pointer-events-auto`） |
| L5 顶底控条 | `z-40` | 顶栏 `54px` + 底栏 `96px`（隐藏态切 `pointer-events-none`） |
| L6 顶部回显气泡 | `z-45` | `PlayerEchoToast`（顶部居中单槽位，`pointer-events-none`） |
| L7 停驻抽屉 | `z-50` | `PlayerDrawer`（右停驻 `320px` 或 `<720px` 底部抽屉） |
| L8 二级弹层与弹窗 | `z-60` | 定制工具栏 Popover、更多菜单、抽屉内 `Select` Portal 列表、二次确认 Dialog |

### 1.4 清理 `lucide-react` 与新增原创 SVG 播放器图标清单

Phase 5 必须彻底移除 [PlayerWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/PlayerWindow.tsx#L2-L17) 全部 14 个 `lucide-react` 导入，实现全仓零第三方图标库依赖。

#### 存量 14 项替换映射

| 原 `lucide-react` 导入 | 目标 `@/design-system/icons` 组件 | 状态 |
|---|---|---|
| `ArrowLeft` | `ArrowLeftIcon` | **需新增** |
| `Eye` / `EyeOff` | `EyeIcon` / `EyeOffIcon` | 已有 |
| `Maximize` / `Minimize` | `FullscreenEnterIcon` / `FullscreenExitIcon` | **需新增** |
| `Pause` / `Play` | `PauseIcon` / `PlayFillIcon` | 已有 |
| `Pin` / `PinOff` | `PinIcon` / `PinOffIcon` | `PinIcon` 已有；`PinOffIcon` **需新增** |
| `RotateCcw` / `RotateCw` | `SeekBackwardIcon` / `SeekForwardIcon` | **需新增** |
| `Volume2` / `VolumeX` | `VolumeHighIcon` / `VolumeMuteIcon` | **需新增**（同步补 `VolumeLowIcon`） |
| `X` | `CloseIcon` | 已有 |

#### Phase 5 需补充至 `src/design-system/icons/index.tsx` 的全部原创 SVG 清单

全部遵循既有规范：`viewBox="0 0 24 24"`、`stroke="currentColor"`、`strokeWidth={1.75}`、`strokeLinecap="round"`、`strokeLinejoin="round"`、`aria-hidden="true"`：

| 分组 | 新增组件名 | 原创矢量构形要点 |
|---|---|---|
| **窗口与传输** | `ArrowLeftIcon` | 左指向箭头（`M19 12H5` + `m11 6-6 6 6 6`） |
| | `PinOffIcon` | 复用 `PinIcon` 图钉轮廓 + 左上至右下斜杠（`M3.5 3.5 20.5 20.5`） |
| | `PrevEpisodeIcon` | 与既有 `NextEpisodeIcon` 镜像：左竖线 `M6.5 6.5v11` + 左指实心三角 |
| | `SeekBackwardIcon` | 逆时针 270° 圆弧箭头（支持可选 `seconds?: number` 中心微字或在按钮角落叠标） |
| | `SeekForwardIcon` | 顺时针 270° 圆弧箭头（与 `SeekBackwardIcon` 严格对称） |
| | `VolumeHighIcon` | 扬声器梯形 + 内外双声波弧 |
| | `VolumeLowIcon` | 扬声器梯形 + 单内声波弧 |
| | `VolumeMuteIcon` | 扬声器梯形 + 右侧 `×` 交叉线 |
| | `FullscreenEnterIcon` | 四角外扩直角括号（`4.5..9` 与 `15..19.5`） |
| | `FullscreenExitIcon` | 四角内收直角括号 |
| **覆层与面板** | `DanmuIcon` | 圆角屏幕框 + 三条长短错落的水平弹幕流线（含 1 条短强调条） |
| | `DanmuOffIcon` | `DanmuIcon` + 斜穿禁用线 |
| | `SubtitlesOffIcon` | 复用 `SubtitlesIcon` 轮廓 + 斜穿禁用线 |
| | `SkipForwardIcon` | 双右指三角（快进感）+ 末端竖停线，表达“跳过片段” |
| | `AudioTrackIcon` | 五柱对称音频频谱波形（区别于音量扬声器，明确语义为多音轨） |
| | `GaugeSpeedIcon` | 开放半圆刻度表盘 + 指针 + 圆心轴点 |
| | `AspectRatioIcon` | `16:9` 外框 + 对角伸缩双角标 |
| | `ListEpisodesIcon` | 三行媒体分集列表 + 首行迷你播放三角 |
| | `SourceSwitchIcon` | 双反向节点流转箭头 + 源端小圆点（区分多版本/线路切换） |
| | `CameraCaptureIcon` | 极简取景框 + 中央镜头圆环（截图动作） |
| | `FlagMarkerIcon` | 竖杆 + 圆角三角旗标（用于手动标记片段起点/终点） |
| | `ToolbarCustomizeIcon` | 顶部细条 + 下方三枚滑块/格块（定制状态工具栏） |
| | `FastForwardPulseIcon` | 双右指实心小三角（用于长按临时倍速顶部常驻胶囊） |

---

## 2. 顶栏（`54px`）与可编辑状态工具栏

### 2.1 几何布局与结构线框

```text
┌─────────────────────────────────────────────────────────────────────────────────────────────────┐
│ [← 返回主窗口]  沙丘：第二部 · S1E3 沙漠之子         [💬 字幕] [弹 弹幕] [⏭ 片段] │ [👁] [ⓘ] [📌] [⋯] [×] │ 54px
│                SMB 安全代理 · 4K · DV · HEVC                                                     │
└─────────────────────────────────────────────────────────────────────────────────────────────────┘
  ◀──── 左侧：导航 + 双行标题摘要（min-w-0 flex-1） ────▶  ◀── 可编辑状态工具栏 ──▶  ◀── 固定操作组 ──▶
```

- **容器**：高度严格 `var(--player-topbar)`（`54px`），内边距 `px-4`，渐层托底 `linear-gradient(180deg, rgb(0 0 0 / 0.78) 0%, rgb(0 0 0 / 0.34) 62%, rgb(0 0 0 / 0) 100%)`；当右侧停驻抽屉打开（`≥720px`）时，顶栏右侧自动收缩 `padding-right: 336px`（或容器整体设为 `right: 320px`）避免被抽屉遮盖。
- **左侧区块**（`flex min-w-0 flex-1 items-center gap-2.5`）：
  1. **返回主窗口**：`h-8 rounded-control .rex-player-glass px-2.5 gap-1.5 text-[12px] font-medium`（`< 680px` 收缩为 `32×32` 仅 `ArrowLeftIcon 14px` + Tooltip）；点击调用 `focusMainWindow()`。
  2. **片名与季集副标题**（`min-w-0`）：
     - 行 1：`14px/20px font-semibold text-white truncate drop-shadow`——电影显示片名；剧集显示 `{seriesTitle} · S{season}E{episode} {episodeTitle}`（缺项优雅省略）。
     - 行 2：`12px/16px text-white/70 truncate tabular-nums`——传输方式（`HTTP 直链` / `SMB 安全代理` / `SMB UNC 直读` / `本地文件` / `插件流`）` · ` 精简规格（`4K · DV · HEVC`，缺失项省略）。
  3. **DEV 诊断胶囊**（仅 `import.meta.env.DEV` 且视口 `≥ 1120px` 渲染）：`11px tabular-nums` 显示 `phase · #gen · vo · hwdec · dpi`。
- **右侧区块**（`flex shrink-0 items-center gap-1.5`）：
  1. **可编辑状态工具栏**（与固定操作组之间用 `1px × 16px bg-white/15` 竖分隔线隔开，当可见状态项为 0 时隐藏分隔线）：
     - 支持 3 项可配置状态按钮：`subtitles`（字幕）、`danmu`（弹幕）、`skip`（片段跳过）。
     - 单个状态按钮规格：`h-8 rounded-control .rex-player-glass px-2.5 gap-1.5 text-[12px] font-medium`；
       - **字幕按钮**：当存在激活主字幕时，图标与边框高亮 `border-accent/55 text-accent`，副字幕同时激活时右上附 `14×14px` 微角标 `2`；点击打开抽屉至 `subtitles` 面板（`Alt+Click` 快捷切换字幕开关）。
       - **弹幕按钮**：弹幕开启且已加载评论时，高亮 `border-accent/55 text-accent`，文案显示 `弹幕`（或有数据时附紧凑计数点）；点击打开抽屉至 `danmu` 面板（`Alt+Click` 快捷开关 `danmu.enabled`）。
       - **片段跳过按钮**：当当前媒体存在任意片段（或处于片段内）时，图标旁显示 `6px` 琥珀/蓝提示点；点击打开抽屉至 `skip` 片段编辑器视图。
  2. **固定操作组**（顺序固定，不可移除）：
     - **起播 HUD 开关**：`32×32`（`≥ 1040px` 可展示短标签 `规格`），`EyeIcon` / `EyeOffIcon 15px`，开启时高亮 `border-accent/60 text-accent`；点击切换手动显示/隐藏 `StartupSpecHud`。
     - **信息面板按钮**：`32×32`，`InfoIcon 15px`，点击切换右侧抽屉 `infoTuning` 面板（已打开该面板时高亮 `bg-accent-soft text-accent border-accent/55`）。
     - **置顶按钮**：`32×32`，`PinIcon` / `PinOffIcon 15px`，`windowState.topmost === true` 时高亮 `border-accent/70 text-accent bg-accent-soft`。
     - **更多菜单按钮**：`32×32`，`MoreHorizontalIcon 16px`；点击弹出 `.rex-player-glass-panel` 菜单（宽 `224px`，圆角 `14px`）：
       - 若存在因宽度不足被折叠的状态工具栏项，置顶展示于第一分区并带当前激活态指示；
       - 「定制工具栏…」（打开 §2.2 定制 Popover）
       - 「画面截图」（附当前快捷键提示如 `Ctrl+'`）
       - 「打开播放器设置…」（调用 `openSettingsWindow("playback")`）
       - 仅 DEV 构建：「调试加载…」
     - **关闭按钮**：`32×32`，`CloseIcon 15px`，悬停切 `bg-danger/85 border-danger/60 text-white`；点击调用 `playerCloseWindow()` 执行 `stop + hide` 复用回收。

### 2.2 可编辑状态工具栏数据模型、定制与宽度折叠策略

```ts
export type PlayerToolbarItemId = "subtitles" | "danmu" | "skip";

export interface PlayerToolbarConfig {
  /** 绝对顺序（含隐藏项，保持重新启用时还原原位） */
  order: PlayerToolbarItemId[];
  /** 显示开关，默认三项均为 true */
  visible: Record<PlayerToolbarItemId, boolean>;
}

export const DEFAULT_PLAYER_TOOLBAR: PlayerToolbarConfig = {
  order: ["subtitles", "danmu", "skip"],
  visible: { subtitles: true, danmu: true, skip: true },
};
```

- **持久化**：存入 `localStorage["rex.player.toolbar.v1"]`（并在设置变更/多会话复用间保持一致）。
- **定制交互（`ToolbarCustomizePopover`）**：
  - 触发方式：① 点击「更多 `⋯`」→「定制工具栏…」；② 右键顶栏右侧工具栏空白/按钮区。
  - 外观：宽 `268px`，`.rex-player-glass-panel`，圆角 `14px`，内边距 `12px`，锚定于「更多」按钮下方右对齐。
  - 内容：标题 `14px font-semibold`「定制顶栏工具栏」+ 副文 `12px text-white/60`「拖拽调整顺序，或开启/隐藏快捷入口」+ 3 行可拖排列表（复用 Phase 4 `DragHandle` 支持指针拖拽及 `Space + ↑/↓` 键盘排序 + 图标 + 名称 + `Switch` 开关）+ 底部「恢复默认」与「完成」。
- **宽度自适应响应规则**（基于 `ResizeObserver` 监测播放器覆层可用宽度 `availableWidth = viewportWidth - (drawerDocked ? 320 : 0)`）：
  - `availableWidth ≥ 900px`：状态工具栏展示「图标 + 文案」全尺寸按钮；
  - `660px ≤ availableWidth < 900px`：状态工具栏按钮自动切换为 `32×32` 纯图标模式（保留状态圆点与 Tooltip）；
  - `availableWidth < 660px`：状态工具栏全部折叠进「更多 `⋯`」菜单第一分区，「更多」按钮右上显示数量小点，确保左侧片名至少保留 `200px` 可读宽度。

### 2.3 控条显隐策略与 `Esc` 逐层关闭栈【SSOT】

```mermaid
flowchart TD
    A["Esc 按下"] --> B{"焦点在输入框/可编辑节点?"}
    B -- 是 --> B1["target.blur() 并终止"]
    B -- 否 --> C{"存在顶层 Popover/菜单/Select/Dialog?"}
    C -- 是 --> C1["关闭最上层弹层并还原触发器焦点"]
    C -- 否 --> D{"正在拖动时间轴?"}
    D -- 是 --> D1["取消未提交拖动 (不触发 seek)"]
    D -- 否 --> E{"右侧/底部停驻抽屉已打开?"}
    E -- 是 --> E1["关闭抽屉并重新触发 2400ms 计时"]
    E -- 否 --> F{"处于全屏模式?"}
    F -- 是 --> F1["退出全屏 playerToggleFullscreen(false)"]
    F -- 否 --> G["切换顶底控条显隐 (controlsVisible = !controlsVisible)"]
```

- **常驻保持可见（Pin Open）条件**：以下任一为真时，暂停/取消 `2400ms` 自动隐藏定时器并保持顶底栏可见：
  1. `snapshot.paused === true` 或 `snapshot.phase ∈ {"idle", "ended", "error"}`；
  2. 指针正停留在顶栏、底栏或跳过胶囊热区内（`pointerInChromeRef.current === true`）；
  3. 正在拖动时间轴或音量滑块；
  4. 停驻抽屉已打开（`activeDrawerTab !== null`）；
  5. 任意 Popover / 菜单 / Dialog 打开；
  6. 键盘焦点（`:focus-visible`）停留在顶底栏任意交互控件内。
- **自动隐藏条件**：仅当 `snapshot.phase === "playing" && !snapshot.paused` 且不满足上述任意常驻条件时，自最后一次指针移动、键盘唤醒或鼠标离开控条起计 **`2400ms`**，平滑淡出顶底栏（`150ms`），同步将舞台光标切换为 `cursor: none`。
- **`suppressChrome` 严格屏蔽期**：当 `windowState.liveResizing === true` 或 `windowState.fullscreenPhase === "entering" || windowState.fullscreenPhase === "exiting"` 时，强制隐藏顶底栏、HUD、像素恐龙、缓冲气泡与错误卡（避免 Win32 缩放同步瞬间闪烁或残影）；过渡结束收到新 `windowState` 后立即恢复。

---

## 3. 底栏（`96px`）、增强型时间轴与顶部回显气泡

### 3.1 底栏（`96px`）双行结构

```text
┌─────────────────────────────────────────────────────────────────────────────────────────────────┐
│  00:42:18  ━━━━━━━━━━━━━━━●▓▓▓▓▓▓▓▓▓░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░  -01:23:42   │ 行 1: 28px
│            ↑ 已播放      ↑ 片段彩色区间     ↑ 章节节点          ↑ 缓冲段      ↑ 剩余/总时长点击切 │
│                                                                                                 │
│  [⏮] ( ▶ ) [↺10] [↻15] [⏭]              [🔊 ━━━●━━ 80%] [1.25×] [选集][片源][字幕][音轨][弹幕][⛶] │ 行 2: 40px
└─────────────────────────────────────────────────────────────────────────────────────────────────┘
```

- **容器**：高度严格 `var(--player-bottombar)`（`96px`），内边距 `px-5 pb-3 pt-2`，托底渐层 `linear-gradient(0deg, rgb(0 0 0 / 0.84) 0%, rgb(0 0 0 / 0.44) 64%, rgb(0 0 0 / 0) 100%)`；右侧停驻抽屉展开时同步避让 `320px`。
- **行 1 · 时间与时间轴行（`h-7 flex items-center gap-3`）**：
  - 左当前时间：`min-w-[54px] text-right text-[12px] font-medium text-white/95 tabular-nums`（拖动时间轴时实时映射 `draggingValue`）。
  - 中央 `PlayerTimeline`（`flex-1`）。
  - 右总时长 / 剩余时长按钮：`min-w-[62px] text-left text-[12px] font-medium text-white/75 hover:text-white tabular-nums cursor-pointer`；
    - **初始状态**：读取 `settingsMap["player.showRemainingTime"]?.value ?? false`（随 `settings://changed` 同步）；
    - **点击切换**：在 `02:06:00` 与 `-01:23:42` 之间切换本次播放显示状态，附 `aria-label` 说明当前模式。
- **行 2 · 传输与控制行（`h-10 flex items-center justify-between gap-3`）**：
  - **左侧传输组（`flex items-center gap-1.5`）**：
    1. **上一集**：`32×32 rounded-control hover:bg-white/12`，`PrevEpisodeIcon 16px`；仅剧集上下文显示，无上一集时 `disabled opacity-35`；Tooltip 含上一集名与快捷键。
    2. **播放 / 暂停主圆钮**：`36×36 rounded-full bg-white text-[#121723]`（悬停 `hover:scale-105`，减弱动效禁用缩放仅 `hover:brightness-95`），`PlayFillIcon` / `PauseIcon 16px`。
    3. **快退按钮**：`32×32`，`SeekBackwardIcon 18px` + 右下 `11px` 微角标显示动态步进秒数（读取 `controls.seekBackwardSecs`，默认 `10`），Tooltip `快退 {n} 秒`。
    4. **快进按钮**：`32×32`，`SeekForwardIcon 18px` + 动态秒数角标（读取 `controls.seekForwardSecs`，默认 `15`），Tooltip `快进 {n} 秒`。
    5. **下一集**：`32×32`，`NextEpisodeIcon 16px`；仅剧集上下文显示，无下一集时禁用；Tooltip 含下一集标题与快捷键。
  - **右侧控制组（`flex items-center gap-1.5`）**：
    1. **音量区**：
       - 静音切换按钮（`32×32`）：`volume === 0 || muted` → `VolumeMuteIcon`；`1–49` → `VolumeLowIcon`；`≥ 50` → `VolumeHighIcon`；静音前记住 `lastNonZeroVolume`（默认 `80`），取消静音自动还原。
       - 水平音量滑块（`availableWidth ≥ 760px` 常驻展示，宽 `76px`，高 `20px` 命中区 / `4px` 视觉轨，填充 `--player-accent`；`< 760px` 收拢为点击/悬停音量按钮向上弹出的竖向 `.rex-player-glass` 音量 Popover）。
       - 音量百分比：`w-8 text-[12px] text-white/75 tabular-nums`（`< 900px` 隐藏数字节省空间）。
    2. **倍速胶囊按钮**：
       - 常规态：`.rex-player-glass h-8 px-2.5 rounded-control text-[12px] font-medium tabular-nums`，持久倍速 `≠ 1×` 时文字与边框着 `--player-accent`；
       - **长按临时倍速角标态**：当手势长按激活临时倍速时，胶囊立即切换为 `border-accent bg-accent-soft text-accent`，显示 `{longPressRate}×` + 紧凑微徽标 `临时`（en: `HOLD`），清晰区别于持久倍速；
       - 左键点击打开/切至右侧抽屉「倍速与画面」面板；右键点击在 `0.5 / 0.75 / 1 / 1.25 / 1.5 / 1.75 / 2×` 间快速循环。
    3. **播放面板快捷按钮组**（各 `32×32 rounded-control`，对应抽屉打开时高亮 `bg-accent-soft text-accent border border-accent/45`）：
       - `选集`（`ListEpisodesIcon`，仅剧集显示）
       - `片源`（`SourceSwitchIcon`，多源时带微计数提示）
       - `字幕`（`SubtitlesIcon`，双字幕激活时右下附 `11px` 角标 `2`）
       - `音轨`（`AudioTrackIcon`，`< 840px` 折叠至下方「更多面板」或由抽屉顶 Tab 进入）
       - `弹幕`（`DanmuIcon` / `DanmuOffIcon`，`< 780px` 折叠）
       - `更多面板`（`SlidersIcon`，点击打开抽屉并维持上次 Tab 或默认 `speedVideo`）
    4. **全屏按钮**：`h-8 rounded-control px-2.5 gap-1.5 text-[12px] font-medium hover:bg-white/12`，`FullscreenEnterIcon` / `FullscreenExitIcon 16px`（`< 880px` 隐藏文字仅留图标）。

### 3.2 增强型时间轴（`PlayerTimeline`）精确分层与交互契约

```text
                  ┌──────────────────────┐
                  │   [160×90 缩略图]     │ ← 悬停/拖动浮框（边界钳位，无图时降级纯时间气泡）
                  │   00:18:42 · 片头     │
                  └──────────┬───────────┘
                             ▼
   Hitbox 24px ── ╭─────────────────────────────────────────────────────────────╮
   Track 4→6px ── │███████████●▓▓▓▓▓▓▓│░░░░░░░●░░░░░░░░░░░░░░░░░░░░░░▓▓▓▓▓░░░░░│
                  ╰─────────────────────────────────────────────────────────────╯
                   L3 已播   L5 Thumb  L2 片头 L4 章节圆点  L1 缓冲段   L2 片尾
```

1. **几何与分层绘制（自底向上 6 层）**：
   - 命中区高度严格 **`24px`**，视觉轨高度 **`4px`**，悬停 / 拖动 / 键盘聚焦时过渡 `140ms` 展开至 **`6px`**（圆角 `999px`）。
   - **L0 底轨**：`rgba(255, 255, 255, 0.20)`。
   - **L1 缓冲段（`seekableRanges`）**：`rgba(255, 255, 255, 0.34)`，支持多段离散缓冲区间精确绘制。
   - **L2 可跳片段彩色区间（`segments`）**：按 `SegmentInfo.kind` 映射色带，不透明度 `0.82`（位于底轨与缓冲之上、已播之下或叠混合，保证已播过后仍可辨识区间边界）：

| 片段类型 `kind` | 中文 / 英文名 | 区间色值 | 悬停标签色 |
|---|---|---|---|
| `intro` | 片头 / Intro | `#F5B942`（琥珀金） | `text-[#FFD57A]` |
| `outro` | 片尾 / Credits | `#8B7CFF`（薰衣紫） | `text-[#BEB4FF]` |
| `recap` | 前情回顾 / Recap | `#4CC9F0`（天青） | `text-[#8FE3FC]` |
| `preview` | 预告 / Preview | `#6FD69A`（薄荷绿） | `text-[#9CE8BC]` |
| `intermission` | 插曲 / Intermission | `#F48FB1`（柔粉） | `text-[#F9BBD0]` |

   - **L3 已播放段**：`var(--player-accent)`（`#9AB5FF`），宽 `${playedPct}%`；当与 L2 片段重叠时，在已播区之上保留 `2px` 顶部片段色边线，用户仍能清晰辨认片头/片尾边界。
   - **L4 章节节点（`chapters`）**：在每个有效章节起点（`0 < chapter.start < duration`）绘制章节标记：
     - 常态（`4px` 轨）：`2px × 4px` 暗色切缝 `rgba(13, 17, 26, 0.85)`；
     - 展开态（`6px` 轨）：切缝之上居中叠加 `5px` 白色高光圆点（若相邻两章节水平间距 `< 12px`，省略圆点仅保留切缝避免挤碰）。
   - **L5 拖动圆钮 Thumb**：`12px` 白色实心圆（拖动中 `14px` + `0 0 0 4px rgba(154, 181, 255, 0.30)` 光环），默认 `opacity-0`，悬停/拖动/聚焦时 `opacity-100`。

2. **缩略图预览框（`160×90px`）与边界钳位 / 降级规则**：
   - 仅当 `duration > 0 && (hoverTime !== null || draggingValue !== null)` 时展示，位置紧贴时间轴上方 `bottom: 28px`。
   - **有可用缩略图且 `player.timelinePreview === true`**（优先读取服务端预处理缩略图 `data.useServerThumbnails`，其次本地帧预览）：
     - 卡片宽 `168px`，内边距 `4px`，圆角 `10px`，`.rex-player-glass-soft`；
     - 画框严格 **`160×90px`**（`16:9`，圆角 `6px`，`object-cover bg-[#0D111A]`）；
     - 画框下信息行（`mt-1 px-1 text-center`）：时间 `12px font-semibold text-white tabular-nums`；若命中章节或片段，下方紧跟单行截断文案 `12px text-white/75 truncate`（优先显示章节名，若同时命中可跳片段则在右侧附彩色小点 + 片段类型）。
   - **缩略图不可用 / 请求超时 / `player.timelinePreview === false` 降级**：
     - **严禁展示空白 `160×90` 黑框或破图图标**；自动退化为紧凑纯文本气泡（`.rex-player-glass-soft rounded-[8px] px-2.5 py-1`），仅展示时间（`12px font-semibold tabular-nums`）与命中的章节名/片段标签。
   - **边界钳位公式**：记预览框半宽 `halfW`（缩略图态 `84px`，纯气泡态动态测量或默认 `52px`），定位 `left: clamp(${halfW}px, ${previewPct}%, calc(100% - ${halfW}px))`，配合 `-translate-x-1/2` 保证绝对不溢出窗口左右边。

3. **本地预览态、提交与失焦取消契约**：
   - `onPointerDown`：调用 `setPointerCapture`，记录本地 `draggingValue`，**不立即发送 `player_seek`**，拖动过程中实时更新左侧当前时间、已播段长度与预览框。
   - `onPointerUp`：释放捕获，清除 `draggingValue`，一次性触发 `onSeekCommit(targetTime)`。
   - **窗口失焦 / 指针中断取消**：监听 `window` `blur` 事件、`onPointerCancel` 以及拖动期间按 `Esc` → 立即重置 `draggingValue = null`，**绝不触发 `onSeekCommit`**，已播段平滑回弹至真实 `snapshot.position`。
   - **键盘操作**：`role="slider"`、`tabIndex={0}`、`aria-valuemin={0}`、`aria-valuemax={Math.floor(duration)}`、`aria-valuenow={Math.floor(displayedPos)}`、`aria-valuetext`（如 `42分18秒 · 第 3 章`）；聚焦时 `←`/`→` 步进 `±5s`（`Shift + ←/→` 步进 `±30s`），`Home`/`End` 跳起止，并调用 `e.stopPropagation()` 防止触发全局快捷键。

### 3.3 顶部居中短暂回显气泡（`PlayerEchoToast`）

- **位置与外观**：`top: 66px`（顶栏下方 `12px`），水平居中，`z-45`，`pointer-events-none`；`.rex-player-glass-soft rounded-full h-9 px-4 flex items-center gap-2 text-[14px] font-medium text-white tabular-nums`。
- **单槽位覆写策略**：同时最多展示 1 条回显；连续触发同类动作（如连按音量上键或连按快进）直接原地刷新文本/数值并重置计时器，避免多个气泡重叠或闪烁。

| 触发事件 | 图标与内容格式 | 持续时长 | 特殊表现 |
|---|---|---|---|
| 音量调节 | `VolumeHighIcon` / `VolumeMuteIcon` + `音量 85%`（静音显示 `已静音`）+ `48×3px` 迷你进度条 | `1200ms` | 连续调节平滑刷新条宽 |
| 持久倍速切换 | `GaugeSpeedIcon` + `倍速 1.5×` | `1200ms` | 非 `1×` 数值着 `--player-accent` |
| **长按临时加速** | `FastForwardPulseIcon`（`text-accent`）+ `{rate}× 加速中` | **按住常驻**，松开即淡出（`140ms`） | 优先级最高，长按期间常驻；减弱动效下图标静止不闪烁 |
| 快退 / 快进 | `SeekBackwardIcon` / `SeekForwardIcon` + `-10s · 00:42:08` / `+15s · 00:42:33` | `1000ms` | 连续快进可累加显示区间或最新时间 |
| 截图结果 | 成功：`CameraCaptureIcon` + `CheckIcon text-success` + `已保存截图`；失败：`AlertCircleIcon text-danger` + 原因 | `2000ms` | 保留文件保存反馈 |
| 上一集 / 下一集边界 | `InfoIcon` + `已是第一集` / `已是最后一集` | `1400ms` | 仅在触发快捷键且无目标集时提示 |

---

## 4. 左上角起播规格 HUD（`StartupSpecHud`）

### 4.1 定位与双行精炼视觉结构

严格对齐 [ARCHITECTURE.md §2.4](file:///C:/Users/zewen/repos/rex-windows/docs/ARCHITECTURE.md#L101) 与 [PlayerWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/PlayerWindow.tsx#L574-L589)，固定位于舞台**左上角（`left-4 top-2`）**，即使顶栏隐藏也保持清晰、不跳动位置。

```text
┌────────────────────────────────────────────────────────┐ ← 宽 260–340px，圆角 14px，.rex-player-glass
│  [4K]  [DV P8.1]  [Atmos]  [TrueHD]                    │ ← 首行：高质感规格徽标（22px 高，11px 半粗）
│  HEVC 10-bit · 23.976 fps · 48.2 Mbps · 7.1 · d3d11va  │ ← 次行：精简技术参数（12px tabular-nums，缺项省略）
└────────────────────────────────────────────────────────┘
```

- **容器几何**：`min-w-[260px] max-w-[340px] rounded-[14px] px-3.5 py-2.5 .rex-player-glass`；`role="status" aria-live="polite"`。
- **首行（高质感徽标行）**：`flex flex-wrap items-center gap-1.5`
  - 严格按「画质分辨率 → 动态范围 / DV Profile → 空间音频 / 无损音频」顺序生成（缺失项跳过，SDR 省略）：
    - **高强调徽标**（`4K`、`DV` / `DV P5` / `DV P8.1`、`HDR10+`、`HDR10`、`HLG`、`Atmos`、`DTS:X`）：`h-[22px] rounded-[6px] border border-accent/45 bg-accent-soft px-2 text-[11px] font-semibold tracking-wide text-[#CFE0FF] tabular-nums`；
    - **标准规格徽标**（`1080p`、`720p`、`TrueHD`、`DTS-HD MA`、`DD+`、`DD`、`FLAC`）：`h-[22px] rounded-[6px] border border-white/18 bg-white/10 px-2 text-[11px] font-semibold tracking-wide text-white/95 tabular-nums`。
- **次行（精简技术参数行）**：`mt-2 truncate text-[12px] leading-[16px] text-white/75 tabular-nums`
  - 组装顺序（每项仅在值有效且 `> 0` / 非空时加入，以 ` · ` 连接）：
    1. 编码与位深：`{videoCodec} {bitDepth}-bit`（无位深仅 `{videoCodec}`）
    2. 帧率：`{fps}` 最多 3 位小数去尾零 + ` fps`（如 `23.976 fps`、`60 fps`）
    3. 码率：`{(bitrateKbps / 1000).toFixed(1)} Mbps`（`< 1000 kbps` 时显示 `{bitrateKbps} kbps`）
    4. 声道：`{audioChannels}`（如 `7.1`、`5.1`、`2.0`）
    5. 硬件解码 / 输出：`{hwdecCurrent}/{currentVo}`（仅一方存在时显示单侧，如 `d3d11va/gpu-next`）。
- **无数据空态**（仅用户手动点击顶栏「规格 HUD」切换按钮且当前未加载媒体时渲染）：单行 `12px text-white/65` 显示 `player.hudEmpty`。正式态隐藏 `gen #N` 调试字样（仅在 `import.meta.env.DEV` 右上角以 `11px text-white/40` 附注）。

### 4.2 单代次（`generation`）去重与精确动效时间轴

1. **触发条件**（四条件同时成立）：
   - 全局偏好 `settingsMap["player.showStartupSpecHud"]?.value !== false`；
   - Rust 确认首帧达成：`snapshot.hudShown === true`（来自 `file-loaded && vo-configured && playback-restart`）；
   - `snapshot.generation > 0 && lastAutoHudGenRef.current !== snapshot.generation`；
   - 存在至少 1 枚首行徽标或 1 项次行参数（若全部缺失则不弹空白条）。
2. **Seek 免疫**：同一 `generation` 内任何 Seek 触发的 `playback-restart` 绝不重置 `lastAutoHudGenRef`，保证单代次**至多自动出现一次**。
3. **时间轴**（[03-ui-ux-and-player.md §5](file:///C:/Users/zewen/repos/rex-windows/docs/specs/03-ui-ux-and-player.md#L145)）：
   - **入场 `160ms`**（`var(--ease-standard)`）：`opacity: 0 → 1`，`translateY(-6px) → 0`（减弱动效取消位移）；
   - **停留 `2600ms`**；
   - **退场 `180ms`**（`var(--ease-standard)`）：`opacity: 1 → 0`，`translateY(0 → -4px)`。
4. **手动查看**：点击顶栏「规格 HUD」按钮进入 `manualPinned = true` 态，立即常驻显示（不走 `2600ms` 自动隐藏），再次点击或切至新 `generation` 时解除手动固定。

---

## 5. 原创像素恐龙起播加载动画（`PixelDinoLoader`）与再缓冲 / 错误态

### 5.1 100% 原创 Canvas 分层像素恐龙规范

> **版权红线**：严禁引用、拷贝或转换原 macOS Rex 安装包中 `RexDinoCore` 的 `rex-layers.json`。本组件使用 100% 原创 **`32×32`** 像素矩阵在前端 `<canvas>` 动态分层绘制。

- **画布尺寸与锐利缩放**：
  - 逻辑场景画布：`160×108px`（CSS px），物理像素乘以 `window.devicePixelRatio`，渲染上下文强制设置 `ctx.imageSmoothingEnabled = false`。
  - 恐龙像素网格：**`32×32`**，单逻辑像素映射为 `3×3` CSS px（即恐龙主体渲染为 `96×96px`，水平居中于场景画布下方基线 `y = 98px`）。
- **原创调色板（对齐 Rex 影院深蓝与 `--player-accent` 语义）**：

| 符号 | 含义 | 色值 |
|---|---|---|
| `.` | 透明 | `transparent` |
| `O` | 深轮廓 / 阴影描边 | `#1E2B4A` |
| `B` | 恐龙身体主色（矢车菊蓝） | `#7DA2FF` |
| `L` | 身体顶部受光高光 | `#B8CEFF` |
| `S` | 身体下缘 / 尾巴暗部 | `#5376D6` |
| `C` | 背脊几何像素棘 | `#3E5EC0` |
| `U` | 腹部柔和浅米蓝 | `#E4ECFF` |
| `E` | 眼白 / 瞳孔高光 | `#FFFFFF` |
| `K` | 瞳孔深点 | `#0E1629` |
| `A` | 影院胶片围巾点缀（暖琥珀） | `#F5B942` |

- **4 图层分层合成管线（`rAF` 驱动，约 12fps 逻辑帧率步进，避免高频重绘耗电）**：
  1. **Layer 0 · 氛围微场景（3 种低干扰影院主题，按系统小时自动映射或优雅轮换：`cinema` 影院放映光束 / `night` 静夜微星 / `rain` 雨夜窗丝）**：
     - `cinema`（默认）：顶部左侧发出 `10%` 不透明度暖白斜向像素放映光束 + 底部 1px 地平线 `rgba(255,255,255,0.12)`；
     - `night`（22:00–05:00）：4 颗单像素星点以 `1.8s` 周期交替明暗（`0.18 ↔ 0.45`）+ 弯月 5×5 像素剪影；
     - `rain`：4 条低对比斜向 3px 雨滴以 `60px/s` 柔和飘落（`opacity: 0.20`）。
  2. **Layer 1 · 恐龙躯干 + 尾部呼吸层（2 帧循环，每帧 `420ms`）**：
     - 头部圆润方形轮廓（宽 12px × 高 9px）+ 短吻部 + 颈部暖琥珀围巾（`A`）+ 3 枚背脊棘（`C`）+ 翘起微摇短尾。
     - Frame A（基准）：躯干标准高度；Frame B（吸气）：头与上背整体上移 `1px`，尾巴尖端上翘 `1px`。
  3. **Layer 2 · 脚步循环层（4 帧步态，每帧 `160ms`）**：
     - Frame 0：双脚落地；Frame 1：左脚上抬 `2px`、地面椭圆阴影左缩；Frame 2：双脚落地；Frame 3：右脚上抬 `2px`、阴影右缩。
  4. **Layer 3 · 眼神与眨眼层**：
     - 常态：3×3 像素眼眶（`K` 瞳孔 + 左上 1px `E` 高光）；
     - 眨眼事件：每 `2400–4200ms` 随机触发一次，切为 `3×1` 横线像素（`K`）持续 `140ms` 后恢复。

```text
原创 32×32 像素恐龙基础轮廓示意（供前端矩阵常量落码参考，1 字符 = 1 像素）:
Row 06: ...........OOOOOO...............
Row 07: ..........OLLLLLLO..............
Row 08: .........OLBBBBBBBO.............
Row 09: ........OLBBKEBBBBBO............  ← K=瞳孔 E=高光（眨眼帧改 KKK）
Row 10: ........OBBBKKBBBBBO............
Row 11: .......OCBBBBBBBBBO.............
Row 12: ........OOBBBBBBBO..............
Row 13: .......OC.OAAAAAO...............  ← A=暖琥珀影院围巾
Row 14: ......OCBBOBBBBBO...............
Row 15: .....OCBBBBBUUUBBO..............
Row 16: ....OCBBBBBUUUUBBO..............
Row 17: ..OOOBBBBBBUUUUBBO..............
Row 18: .OBBBBBBBBBUUUUBSO..............
Row 19: .OSBBBBBBBBBUUUSO...............
Row 20: ..OOSBBBBBBBBBSSO...............
Row 21: ....OOSBBBBBBSSO................
Row 22: ......OOBBO.OBBO................  ← 脚步层 4 帧动态替换 Row 22–26
Row 23: ......OBBO..OBBO................
Row 24: ......OSSO..OSSO................
Row 25: ......OOOO..OOOO................
```

### 5.2 起播等待状态机与精确延时

```mermaid
stateDiagram-v2
    [*] --> hidden
    hidden --> pending300ms: phase == "loading" && !voConfigured
    pending300ms --> hidden: 首帧在 <=300ms 内就绪 (零闪烁)
    pending300ms --> loading: 满 300ms 仍未出首帧 (160ms 淡入)
    loading --> finishing: voConfigured == true || phase == "playing"
    finishing --> hidden: 120ms 淡出退场
    loading --> hidden: phase == "error" || phase == "idle"
```

- **卡片外观**：居中（`z-20`，`pointer-events-none`），`.rex-player-glass`（`0.88`），圆角 `16px`，宽 `224px`，内边距 `16px 16px 14px`：
  - 上部：`PixelDinoLoader` Canvas（`160×108px`，圆角 `10px`，底色 `rgba(9, 13, 22, 0.55)`）；
  - 下部：`14px font-medium text-white`「正在准备播放…」+ 次行 `12px text-white/65 truncate`（展示当前传输来源或片名摘要，缺失时省略）。

### 5.3 关闭动画与减弱动效降级

| 条件 | 视觉表现 |
|---|---|
| `player.startupLoadingAnimation === false` | 不渲染像素恐龙 Canvas；展示紧凑 `.rex-player-glass` 卡片（`px-5 py-4 rounded-[14px]`），内含 `SpinnerIcon 28px text-accent`（若同时开启减弱动效，改用静态 `FilmIcon 24px text-accent`）+ `14px font-medium`「正在准备播放…」。 |
| `player.startupLoadingAnimation === true` 且 `useReducedMotion() === true` | 绘制单帧**静态**像素恐龙（呼吸 Frame A + 落地步态 Frame 0 + 静态 `cinema` 光束），**不启动 `requestAnimationFrame` 循环**；淡入/退场收敛为 `100ms` 纯透明切换。 |

### 5.4 首帧后中途再缓冲与错误态

1. **中途再缓冲（右上角轻量胶囊，不遮挡中心画面）**：
   - 条件：`snapshot.voConfigured && snapshot.pausedForCache && !suppressChrome`。
   - 位置：`right-4 top-2`（右侧停驻抽屉打开时自动左移至 `right-[336px]`），`z-20`，`pointer-events-none`。
   - 样式：`.rex-player-glass-soft rounded-[10px] px-3 py-1.5 flex items-center gap-2 text-[12px] font-medium text-white/90 tabular-nums`；左侧 `SpinnerIcon 14px text-accent`（减弱动效下用 `ClockIcon 14px`），文案 `缓冲中… · {cacheDuration.toFixed(1)}s`（有实时码率/网速时附加 `· {speed}`）。
2. **错误态居中卡片（三操作闭环）**：
   - 条件：`(snapshot.phase === "error" || Boolean(statusMessage)) && !suppressChrome`。
   - 样式：居中 `w-full max-w-[360px] rounded-[14px] p-5 .rex-player-glass-panel text-white`（`pointer-events-auto`，阻止冒泡到舞台）。
   - 内容：
     - 标题行：`AlertTriangleIcon 18px text-danger` + `16px font-semibold`「播放中断」；
     - 说明正文：`14px/20px text-white/80` 本地化错误说明（`import.meta.env.DEV` 下附单行 `11px font-mono-code text-white/50 break-all` 原始错误）；
     - **底部三操作按钮**（`flex flex-wrap justify-end gap-2 pt-2`）：
       1. `返回主窗口`（ghost：`border border-white/18 hover:bg-white/10`，调用 `focusMainWindow()`）
       2. `切换片源`（secondary：`.rex-player-glass hover:bg-white/15`，点击打开右侧抽屉并聚焦 `sources` 面板；当确认为单源无其他源且错误码为 `share_missing` 时，改为「在主窗口中绑定」触发主窗 SMB 绑定流）
       3. `重试`（primary：`bg-accent text-on-accent font-semibold`，触发当前源重载）。

---

## 6. 高帧率弹幕 Canvas 渲染层（`DanmuCanvas`）

### 6.1 画布架构与安全区隔离

- **DOM 位置**：覆盖视频舞台的独立 `<canvas data-testid="player-danmu-canvas">`，样式 `pointer-events-none absolute inset-0 z-10 h-full w-full`。
- **安全区保护**：
  - 顶部保留 `14px` 安全边距，避免贴边裁切；
  - 底部默认保留 **`20%`** 视口高度（至少 `112px`）作为字幕与底栏避让区，弹幕仅渲染于上部可用高度内（`usableHeight = Math.max(120, canvasH * 0.78 - 14)`）。
- **DPR 与窗口缩放自适应**：
  - 监听舞台 `ResizeObserver` 与 `windowState.dpi` 变更；按 `Math.min(window.devicePixelRatio || 1, 2)` 设置画布物理宽高并 `ctx.setTransform(dpr, 0, 0, dpr, 0, 0)`；
  - 尺寸改变时**不清空在屏弹幕**：按新旧宽度比 `newW / oldW` 等比映射在屏滚动弹幕 `x`，并按新高度重新钳位轨道索引（超出新 `maxLines` 的离屏项自然过滤）。

### 6.2 数据解析与过滤管线

兼容 Phase 3 RexScript 标准返回 [DanmuCommentsResultDto](file:///C:/Users/zewen/repos/rex-windows/src/types/rexscript.ts#L214-L221)（`{ comments: [{ p, m }] }`）以及用户本地导入的 Bilibili `.xml` / `.json` 文件：

```ts
export interface ParsedDanmuItem {
  id: string;
  time: number;                        // 秒（浮点）
  mode: "scroll" | "top" | "bottom";   // p[1]: 1/2/3 -> scroll, 4 -> bottom, 5 -> top
  color: string;                       // "#RRGGBB"（十进制色值转换）
  text: string;
  strokeColor: string;                 // 默认 "#000000"，极暗字色自动切 "#FFFFFF"
}
```

- **解析规则**：
  - 按 `time` 升序预排序，过滤空白文本与无效时间戳；
  - `danmu.convertFixedToScroll === true` 时，发射阶段将 `top`/`bottom` 实时映射为 `scroll` 轨道；
  - `danmu.keywordFilters: string[]` 过滤：若词条以 `/` 开头且含闭合 `/`（如 `/剧透|广告/i`），用 `try/catch` 安全编译正则（限制长度 ≤ 128 防止 ReDoS，失败降级为忽略大小写子串包含匹配），否则执行大小写不敏感子串过滤；同时维护 `filteredCount` 供弹幕面板展示。

### 6.3 滚动防重叠调度与 `requestAnimationFrame` 循环

- **字号与轨道几何**：
  - 基础字号：`fontSize = Math.round(clamp(canvasH * 0.034, 18, 26))`；
  - 单轨行高：`laneHeight = Math.round(fontSize * danmu.lineSpacing)`（`lineSpacing` 范围 `1.1–1.6`，默认 `1.25`）；
  - 有效最大轨道数：`laneCount = Math.min(danmu.maxLines, Math.max(1, Math.floor(usableHeight / laneHeight)))`。
- **滚动弹幕防重叠 / 防追尾算法**：
  - 每条滚动弹幕基准跨越时长 `baseDuration = 7.5s`（在长屏幕下确保阅读舒适），其初始速度 `v = (canvasW + textWidth) / baseDuration`；
  - 遍历轨道 `lane = 0 .. laneCount - 1`，检查该轨道当前最后进入的弹幕 `prev`：
    1. **尾部完全进屏检查**：`prev.x + prev.width + 28 <= canvasW`；
    2. **防追尾检查**：若 `v > prev.v`，需保证 `prev` 离开左边界所需时间 `tLeave = (prev.x + prev.width) / prev.v` 小于新弹幕追上其尾部所需时间 `tCatch = (canvasW - (prev.x + prev.width) - 28) / (v - prev.v)`；
    3. 选择首个满足两条件的轨道；若全轨道满载，本条弹幕优雅丢弃（绝不重叠糊屏）。
- **顶部 / 底部固定弹幕**：各维护 `laneCount` 槽位（存活 `4.0s`），顶部从 `lane 0` 向下、底部从可用区底缘向上找空槽，水平居中绘制。
- **渲染样式**：`ctx.globalAlpha = danmu.opacity`，`font = 600 ${fontSize}px system-ui, "PingFang SC", "Microsoft YaHei UI", sans-serif`，`lineWidth = 2.5`、`lineJoin = "round"` 描边后再填充正文，确保亮白与暗黑视频画面均有清晰边缘。

### 6.4 暂停冻结、Seek 重置与减弱动效规则

| 场景 | 必须遵守的运行时行为 |
|---|---|
| **播放暂停 / 缓冲暂停** | `snapshot.paused || snapshot.pausedForCache || snapshot.phase !== "playing"` 时停止推进所有在屏弹幕位移与剩余寿命，**保留当前画面冻结帧**并停止 `rAF` 调度（零空闲 CPU 占用）；恢复播放时以新 `performance.now()` 作为基准续跑，避免产生巨大 `dt` 瞬移。 |
| **Seek / 切集 / 换源** | 当检测到时间跳变 `Math.abs(position - lastTimelinePos) > 1.2` 或 `generation` 变更时：**立即清空全部在屏滚动/固定弹幕数组**，通过二分查找将发射游标 `cursorIndex` 重置至 `position`（允许 `0.25s` 窗口内触发），并清空旧轨道占用表。 |
| **倍速联动** | 每帧实际时间增量 `dtScaled = dt * effectiveRate`（含长按临时倍速），使弹幕节奏与视频语速精确同步。 |
| **减弱动效（`useReducedMotion()`）** | 滚动速度自动乘以 `0.6` 降速因子，同时在弹幕面板顶部展示 info 提示「减弱动画已开启：滚动弹幕已降速」，用户可一键关闭 `allowScroll` 仅保留静态固定弹幕。 |
| **总开关关闭（`danmu.enabled === false`）** | 立即清空画布并停止 `rAF`，但保留已加载弹幕缓存，再次打开时按当前播放时间重新定位游标恢复渲染。 |

---

## 7. 片段跳过交互层与手动标记编辑器（`SkipOverlay` & `SkipEditor`）

### 7.1 片段来源合并优先级与单次去重机制

- **来源合并**：读取 `player.skipSourcesOrder`（默认 `["manual", "emby", "theintrodb", "introdb", "publicmetadb"]`）与 `player.skipSourcesEnabled`：
  - 过滤禁用来源的片段；
  - 同类型重叠区间按顺序优先级保留高优先级条目（`manual` 永远可覆盖外部自动识别的错位片段）；
  - 全部有效片段同时供时间轴 L2 彩色区间、`SkipOverlay` 触发引擎与 `SkipEditor` 列表消费。
- **策略路由**：
  - `intro` → `player.skipIntroMode`（默认 `"manual"`）；
  - `outro` → `player.skipCreditsMode`（默认 `"manual"`）；
  - `recap | preview | intermission` → `player.skipClipsMode`（默认 `"off"`）。
- **单次进入去重契约**：
  - 以 `segmentKey = ${generation}:${mediaId ?? "local"}:${segment.id}` 维护会话内状态 `handledMap: Map<string, "skipped" | "cancelled">`：
    - 进入区间（`segment.start <= position < segment.end - 0.5`）且未在 `handledMap` 中记录时触发；
    - 取消或跳过后立即写入 `handledMap`，彻底防止同一次进入区间内反复触发或无限跳转；
    - 若用户主动将进度条拖回 `segment.start - 2` 之前，仅清除 `"skipped"` 态允许重新触发，而 `"cancelled"` 态在该代次内保持尊重用户取消意图（按 `player.skipKeepManualAfterCancel` 决定是否继续展示手动按钮）。

### 7.2 右下角交互浮层（`SkipOverlay`，`z-30`）

- **定位**：右下角安全区——底栏可见时 `bottom: 108px`（底栏 `96px + 12px`），底栏隐藏时平滑沉降至 `bottom: 24px`；距右缘 `20px`（右侧停驻抽屉展开时自动左移至 `right: 340px`）。
- **三种呈现形态**：

```text
① 手动模式胶囊（manual / 取消自动后保留）:
┌────────────────────────────────────┐
│  ⏭  跳过片头         01:30 · Enter │  ← 高 40px，全圆角，.rex-player-glass
└────────────────────────────────────┘

② 自动模式 · 跳前 3s 倒计时（auto + skipAutoNotice="before"）:
┌───────────────────────────────────────────┐
│  ⏭  3s 后跳过片头       [ 立即 ]  [ 取消 ] │  ← 高 44px，圆角 12px
│  ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓░░░░░░░░░░░░░░░░░░░░░░░░  │  ← 贴底 2px 递减倒计时条（--player-accent）
└───────────────────────────────────────────┘

③ 自动模式 · 跳后轻提示（auto + skipAutoNotice="after"）:
┌───────────────────────────────────────────┐
│  ✓  已自动跳过片头           [ 撤销跳回 ]  │  ← 高 40px，停留 4000ms
└───────────────────────────────────────────┘
```

- **交互细节**：
  - **手动模式**：点击整个胶囊直接 `onSeekCommit(segment.end)`；若当前无输入框/抽屉聚焦且按 `Enter`，支持快捷触发当前可见的手动跳过按钮。
  - **自动 `before` 模式**：进入区间即启动 `3000ms` 倒计时（读数每秒更新 `3s → 2s → 1s`，底部 `2px` 进度条线性递减；暂停播放时同步暂停倒计时）；
    - 点击「立即」：立刻跳至 `segment.end`；
    - 点击「取消」：中止倒计时并将该片段标记为 `cancelled`——若 `player.skipKeepManualAfterCancel === true`，原地平滑切换为形态 ① 的手动「跳过片头」胶囊；若为 `false`，直接隐藏不再打扰。
  - **自动 `after` 模式**：进入区间记录 `returnPos = position` 并立即 seek 至 `segment.end`，浮出形态 ③ 轻提示 `4000ms`；点击「撤销跳回」立即 `onSeekCommit(returnPos)` 并将该片段标记为 `cancelled`，防止跳回后又被立刻自动跳过。
  - **自动 `none` 模式**：静默 seek 至 `segment.end`，无浮层。

### 7.3 手动片段标记编辑器（`SkipEditor`）

内嵌于右侧停驻抽屉（宽 `320px`，窄窗自动转底部抽屉），可由顶栏状态工具栏「片段跳过」按钮直接打开（头部附返回 7 面板切换或独立 Tab 栏）。

1. **顶部快捷打点区（`.rex-card` 暗色子卡 `bg-white/6 border border-white/12 rounded-[12px] p-3`）**：
   - 实时播放位置行：`当前位置` + `16px font-semibold text-white tabular-nums`（如 `00:01:42`）；
   - 双行打点控件：
     - **开始点**：输入框/时间展示（`01:30` `tabular-nums`）+ `[-1s]` `[+1s]` 微调 + primary-soft 按钮 **「标记开始」**（`FlagMarkerIcon 13px`，点击抓取当前 `position`）；
     - **结束点**：输入框/时间展示（`03:00` `tabular-nums`）+ `[-1s]` `[+1s]` 微调 + **「标记结束」**；
   - **类型选择器**：5 枚紧凑单选胶囊（每枚带对应时间轴色点）：`片头` / `片尾` / `回顾` / `预告` / `插曲`；
   - **校验与提交**：校验 `end > start + 1`（不满足时展示行内 `12px text-warning`「结束时间需晚于开始时间至少 1 秒」）；按钮组「清空」+「保存手动片段」（保存后写入持久化并立即更新 `segments` 与时间轴彩色条，弹出轻反馈）。
2. **当前媒体全部片段清单**：
   - 按 `start` 升序排列；无片段时展示简洁空提示「暂无跳过片段，可使用上方工具手动标记」。
   - 单条片段行规格（`min-h-[48px] px-3 py-2 rounded-[10px] bg-white/5 border border-white/10 flex items-center justify-between gap-2`）：
     - 左：对应类型 `8px` 色点 + 类型名（`14px font-medium`）+ 来源 `SpecBadge`（`手动` accent / `Emby` / `TheIntroDB` / `IntroDB` / `PublicMetaDB` default）；第二行 `12px text-white/70 tabular-nums` 显示 `{start} – {end}`（及长度 `{len}s`）；
     - 右：跳转起点 `IconButton(size="sm")`（`PlayFillIcon 12px`，Tooltip「跳转到起点」）+ 删除按钮（仅 `source === "manual"` 渲染 `TrashIcon 13px hover:text-danger`；外部来源片段隐藏删除按钮并带只读 Tooltip）。
3. **快速策略区（本次播放覆盖）**：
   - 紧凑展示片头 / 片尾 / 中间片段本次播放模式（`跟随默认` / `自动` / `手动` / `关闭`）+ 「本次播放」作用域标 + 底部「在设置中管理片段来源优先级…」（跳转 `openSettingsWindow("playback")`）。

---

## 8. 右侧停驻 `320px` 播放抽屉 —— 7 大完整面板

### 8.1 抽屉外壳、响应式底部抽屉与「本次 / 默认」双作用域契约

```text
宽窗（viewport >= 720px）：右侧全高停驻 320px          窄窗（viewport < 720px）：底部抽屉
┌──────────────────────────────┬────────────────┐    ┌──────────────────────────────┐
│ 顶栏 (自动避让 right:320px)   │ 字幕  [本次] [×]│    │          透明视频舞台         │
│                              ├────────────────┤    │    （点击空白区可关闭抽屉）    │
│          透明视频舞台         │[源][集][音][字]│    ├──────────────────────────────┤
│                              │[弹][速][讯]    │    │          ─── (手柄)          │
│                     [跳过片头]├────────────────┤    │ 字幕  [本次]             [×] │
│                              │  面板滚动内容   │    │ [源][集][音][字][弹][速][讯]  │
│ 底栏 (自动避让 right:320px)   ├────────────────┤    │       面板滚动内容            │
└──────────────────────────────┴────────────────┘    │ [已针对本次调整] [保存为默认]  │
                                                     └──────────────────────────────┘
```

- **宽窗形态（`≥ 720px`）**：`fixed inset-y-0 right-0 z-50 w-[320px] flex flex-col .rex-player-glass-panel border-l border-white/16`；入场 `180ms var(--ease-standard)`（`translateX(24px) opacity: 0 → 0 / 1`，减弱动效取消位移仅 `100ms` 淡入）。
- **窄窗形态（`< 720px`）**：`fixed inset-x-0 bottom-0 z-50 h-[min(62vh,440px)] flex flex-col rounded-t-[20px] .rex-player-glass-panel border-t border-white/16`；顶部居中 `36×4px rounded-full bg-white/25` 视觉指示条；上方视频区叠加极浅点击捕获层（点击即关闭抽屉）。
- **头部导航**：
  - 行 1（`h-11 px-4 flex items-center justify-between border-b border-white/10`）：当前面板名称（`16px font-semibold`）+ 关闭按钮（`CloseIcon 15px`）。
  - 行 2（`px-2.5 py-2 border-b border-white/10`）：横向可滚动 `role="tablist"`（隐藏滚动条，支持 `←`/`→` 切换）：`片源` / `选集`（仅剧集上下文显示） / `音轨` / `字幕` / `弹幕` / `倍速` / `信息`（若由顶栏打开 `skip` 片段编辑器，此处额外显示 `片段` 激活 Tab）。
- **「本次播放」vs「持久默认偏好」明确视觉区分【SSOT】**：
  1. 每个面板内按分区头部标注作用域胶囊：
     - **`本次播放`**（`bg-white/10 text-white/75 border border-white/12 text-[11px] px-1.5 h-5 rounded-[5px]`，Tooltip「仅影响当前播放，关闭播放器后恢复默认」）；
     - **`持久默认`**（`bg-accent-soft text-accent border border-accent/35 text-[11px] px-1.5 h-5 rounded-[5px]`，Tooltip「已同步至全局设置，对后续播放生效」）。
  2. **未固化改动吸底提示条（`SaveAsDefaultBar`）**：当用户在抽屉中改动了具有对应设置键的本次参数（例如字幕字号/颜色/位置、弹幕不透明度/行数、持久倍速、画面适配、HDR/增强模式）且与当前 `settingsMap` 默认值不同时，抽屉底部自动显现 `44px` 吸底操作条：
     - 左：`12px text-white/75`「已仅应用于本次播放」
     - 右：`恢复默认`（ghost sm）+ **`保存为默认`**（secondary sm，点击经 `settings_set` 持久化并切回「已保存为默认偏好」成功轻反馈）。

### 8.2 全部 7 大面板精确规格明细

#### 面板 1：片源与版本（`SourcesPanel`）
- **作用域**：顶部标 `本次播放`（勾选「为此作品记住默认片源」可持久化该作品片源偏好）。
- **分区构成**：
  1. **当前播放源高亮卡**：`rounded-[12px] border border-accent/55 bg-accent-soft/35 p-3`；左侧 `SourceMonogram(size="sm")` + 来源名 + 文件/版本名（中间截断保留扩展名）+ 下行规格 `SpecBadge`（`4K`/`DV`/`HEVC`/`Atmos`/码率/大小）+ 传输状态胶囊（`HTTP 直链` / `SMB 安全代理` / `插件流`）。
  2. **其他版本与服务器线路列表**（按来源分组：`Drivemby 多版本`、`备用服务器线路`、`RexScript 在线流候选`）：
     - 每行高 `64px`，`rounded-[10px] border border-white/10 bg-white/4 hover:bg-white/10 p-2.5`；展示版本名、规格徽标、预加载徽标（`已预加载` success，若存在）或 `需绑定 SMB` warning 徽标。
  3. **无缝切换与失败自动保留原线路**：
     - 点击其他源 → 该行呈现 `SpinnerIcon 14px` + 「切换中…」并禁用重复点击；请求传入当前 `position` 保留目标进度；
     - **失败回退**：若新源取链或起播失败，**绝不中断原播放**，取消切换中态并在面板顶部插入 `InlineBanner(tone="warning")`：「切换至「{name}」失败（{reason}），已保留原线路继续播放」，支持关闭或重试。

#### 面板 2：选集（`EpisodesPanel`）
- **显隐规则**：仅当前媒体属于剧集（存在 `seriesId` 或多集列表）时显示此 Tab；无剧集上下文时自动隐藏。
- **分区构成**：
  1. **季选择胶囊条**：横向可滚 `Chip` 列表（`第 1 季`、`第 2 季`…、`特别篇` 排最后）；正在播放的季右侧带 `6px bg-accent` 小圆点。
  2. **集列表（`.rex-scroll`）**：
     - 每行 `grid-cols-[96px_1fr] gap-2.5 p-2 rounded-[10px]`，当前正在播放集高亮 `border border-accent/55 bg-accent-soft/35`：
     - 左：`96×54px` `16:9` 剧照缩略图（圆角 `6px`，无图回退集号深色占位），右上已看勾（`16px bg-accent`）、右下进度条（`3px`）、正在播放时左下角叠加 3 柱 `.rex-eq-bar` 律动标（减弱动效静态显示）；
     - 右：顶行 `E03 · 47m`（`12px text-white/65 tabular-nums`）+ 右侧 `正在播放` 微胶囊；次行集标题（`14px font-medium text-white line-clamp-2`）；未播出集 `opacity-45 cursor-not-allowed`。
  3. **自动滚动定位**：面板打开或切回当前季时，自动 `scrollIntoView({ block: "center", behavior: reducedMotion ? "auto" : "smooth" })` 居中定位至当前播放集。

#### 面板 3：音轨（`AudioTrackPanel`）
- **分区 1 · 音轨选择（`本次播放`）**：
  - 遍历 `snapshot.tracks.filter(t => t.kind === "audio")`；
  - 单行规格：`min-h-[48px] px-3 py-2 rounded-[10px]`，选中态 `border border-accent/55 bg-accent-soft/35` + 右侧 `CheckIcon 15px text-accent`；
  - 展示：主标题（语言映射名 + 轨道标题，如 `英语 · English Commentary`），次行 `SpecBadge`（编码 `TrueHD`/`DD+`/`AAC` + 声道 `7.1`/`5.1` + `默认` 标 + `外挂` 标）；
  - 空态：无可选音轨时显示「此媒体仅包含默认音频流或无音轨」。
- **分区 2 · 音频延迟微调（`本次播放`）**：
  - 范围 **`-5.00s ~ +5.00s`**，步进 **`0.05s`**；
  - 顶部显示 `音频延迟` + 居中大字 `tabular-nums`（如 `+0.15s`，非零着 `--player-accent`）+ 非零时显示「归零」ghost 小按钮；
  - 中部 `-0.05s` 按钮 + 范围滑块 + `+0.05s` 按钮（支持按住连发，实时下发 `audio-delay`）。
- **页脚快捷跳转**：`首选音轨语言：{lang}` + 「在音画设置中修改 ↗」（`openSettingsWindow("picture-sound")`）。

#### 面板 4：字幕（`SubtitlesPanel`）
- **分区 1 · 主 / 副字幕双槽选择器（`本次播放`）**：
  - 顶部两枚可点击槽位状态卡（`grid-cols-2 gap-2`），兼作 `SegmentedControl` 决定下方列表点选指派给「主字幕」还是「副字幕」：
    - 槽位 1 **主字幕**：显示当前轨道名或「已关闭」；
    - 槽位 2 **副字幕**：显示当前轨道名或「已关闭」（未选主字幕时提示「请先选择主字幕」）。
  - **⚠️ 双图形字幕冲突告警横幅（强制展示）**：
    - 判定逻辑：当 `primaryTrack && secondaryTrack` 且两者皆判定为位图图形字幕（`codec` 匹配 `/pgs|vobsub|dvd_sub|dvb_sub|xsub|hdmv/i` 或后端字段 `isBitmap === true`）时：
    - 立即在槽位卡正下方渲染 `InlineBanner(tone="warning")`（`data-testid="dual-bitmap-subtitle-warning"`）：
      - 文案：「主副字幕均为图形字幕（如 PGS / VobSub），无法自由排版定位，画面可能互相覆盖重叠。」
      - 操作按钮：「关闭副字幕」（一键将 `secondarySubtitleId` 设为 `null`）。
- **分区 2 · 轨道分组与加载入口**：
  - 快捷操作双按钮行：**「导入本地字幕…」**（`UploadIcon 13px`，支持 `.srt/.ass/.ssa/.vtt/.sub/.sup`）+ **「在线搜字幕」**（`SearchIcon 13px`，展开内联搜索子视图：列出已启用含 `subtitle` 能力的 RexScript 模块，调用 `rexscript_list_subtitles(installId, generation, langHint)` 展示候选列表含语言与压缩包标 `ZIP/RAR`，点击条目调用 `rexscript_apply_subtitle(candidateId, generation)` 自动下载挂载并立即设为当前槽位字幕）。
  - 列表首项固定为「关闭当前槽位字幕」；随后分 3 组展示：**内封字幕** / **外挂与本地字幕** / **插件已挂载字幕**。
  - 每行显示：标题 + 语言 + 编码 `SpecBadge`（`ASS` / `SRT` / `PGS 图形`）+ `主` / `副` 选中徽标。
- **分区 3 · 字幕延迟微调（`本次播放`）**：
  - 范围 **`-10.0s ~ +10.0s`**，步进 **`0.1s`**，`-0.1s` / 滑块 / `+0.1s` + `归零`（`tabular-nums`）。
- **分区 4 · AI 字幕状态指示卡**：
  - 紧凑展示当前 `aiSubtitle.translateMode`（`关闭` / `系统翻译` / `AI 翻译`）与 `aiSubtitle.displayMode`（三态 `SegmentedControl(size="sm")`：`仅译文` / `原+译` / `译+原`），右侧附「设置 ↗」（跳转 `openSettingsWindow("ai-subtitles")`）。
- **分区 5 · 字幕外观样式（`本次播放` → 可一键「保存为默认」）**：
  - **字号**：`20–64 px` 滑块 + `tabular-nums`（映射 `subtitle.fontSize`）
  - **字体颜色**：6 枚高可读色板圆钮（`22×22px`，选中加白色双环）：`#FFFFFF`（纯白）、`#FFE47A`（暖黄）、`#9EF0FF`（冰青）、`#B7F7C8`（薄荷）、`#D6C2FF`（淡紫）、`#D4DAE6`（柔灰）（映射 `subtitle.color`）
  - **描边宽度**：`0–4 px`（步进 `0.5`）（映射 `subtitle.strokeWidth`）
  - **背景不透明度**：`0%–100%`（步进 `5%`）（映射 `subtitle.bgOpacity`）
  - **纵向位置**：`0%–100%`（自底向上百分比）（映射 `subtitle.positionY`）
  - **图形字幕缩放**：`50%–150%`（步进 `5%`）（映射 `subtitle.imageScale`）
  - **使用内嵌样式**：`Switch`（映射 `subtitle.useEmbeddedStyle`，开启时在字号/颜色区附轻注释「ASS 特效字幕将优先保留内嵌样式」）
  - **HDR 字幕峰值亮度**：`Select(size="sm")`（`100 / 203 / 300 / 400 / 600 / 800 nits`，映射 `subtitle.hdrSubtitlePeakNits`，HDR 播放中标「推荐 203 nits」）。

#### 面板 5：弹幕（`DanmuPanel`）
- **分区 1 · 总开关与弹幕源状态**：
  - 首行：`弹幕显示` `Switch`（映射 `danmu.enabled`，与顶栏/底栏弹幕图标实时联动）+ 状态徽标（加载中 `SpinnerIcon` / `已加载 3,420 条` `tabular-nums` / `未绑定弹幕源` / 加载失败 warning）；
  - 操作行（3 枚紧凑按钮）：
    - **搜索弹幕**：展开内联搜索子区——顶部关键词输入框（默认预填当前片名）+ 模块选择（筛选含 `danmu` 能力的已启用 RexScript 模块）+ 「搜索」按钮调用 `rexscript_search_danmu` → 展示匹配的 `PlayerDanmuAnimeView` 列表 → 点击展开剧集列表（`rexscript_get_danmu_detail`）→ 点击目标分集调用 `rexscript_get_danmu_comments` 绑定并开始渲染（自动记住跨源 `__REX_DANMU_SERVER__` 绑定标识）；
    - **导入本地**：文件选择器导入 `.xml` / `.json` 弹幕；
    - **重新加载**：重新拉取当前绑定源并按当前 `position` 重置发送游标。
- **分区 2 · 渲染与排版设置（实时生效，支持「保存为默认」）**：
  - **不透明度**：`10%–100%` 滑块（`danmu.opacity`）
  - **最大行数**：`4–16 行` 步进 / `Select`（`danmu.maxLines`）
  - **行距**：`1.1×–1.6×` 滑块（步进 `0.05`，`danmu.lineSpacing`）
  - **显示区域开关**：4 行紧凑 `Switch`——`滚动弹幕`（`danmu.allowScroll`）、`顶部固定`（`danmu.allowTop`）、`底部固定`（`danmu.allowBottom`）、`固定转滚动`（`danmu.convertFixedToScroll`）。
  - 减弱动效开启时于分区顶部展示 info 提示条（见 §6.4）。
- **分区 3 · 关键词过滤（`danmu.keywordFilters`）**：
  - 输入框（占位「输入关键词或 /正则/…」）+ 「添加」小按钮（支持 `Enter` 提交，含 IME 组合守卫，重复词去重）；
  - 已过滤词以紧凑可删除 `Chip` 胶囊呈现（最多 50 项），标题旁显示当前已屏蔽弹幕数 `已过滤 {n} 条` `tabular-nums` 与「清空」ghost 按钮。

#### 面板 6：倍速与画面（`SpeedVideoPanel`）
- **分区 1 · 播放倍速（`本次播放` → 可「保存为默认」）**：
  - 7 档预设网格（`grid-cols-4 gap-1.5`）：`0.5×`、`0.75×`、`1×`、`1.25×`、`1.5×`、`1.75×`、`2×`（每枚高 `34px`，`rounded-[8px]`，`text-[12px] font-semibold tabular-nums`；当前持久倍速为 `bg-accent text-on-accent`，其余 `.rex-player-glass hover:bg-white/15`）。
- **分区 2 · 长按临时倍速（`持久默认`）**：
  - 紧凑说明卡（`bg-white/5 border border-white/10 rounded-[10px] p-3`）：
    - 文案：「长按视频画面左键或右键，临时加速播放，松开立即恢复持久倍速。」
    - 档位选择：`SegmentedControl(size="sm")` 或胶囊组（`1.5×` / `2×` / `2.5×` / `3×` / `4×`，直写 `controls.longPressRate`）。
- **分区 3 · 画面适配模式（`本次播放` → 可「保存为默认」）**：
  - `2×2` 原创画幅示意选择卡（映射 `video.aspectMode`）：
    - **`适应 (fit)`**：SVG 外框内嵌居中 16:9 画面 + 上下留白示意；
    - **`填满裁剪 (fill)`**：SVG 铺满外框 + 两侧裁切虚线示意；
    - **`拉伸 (stretch)`**：SVG 四向拉伸箭头示意；
    - **`原始比例 (original)`**：SVG `1:1` 像素框示意。
  - 选中态 `border-accent bg-accent-soft/40 text-white`。

#### 面板 7：信息与调校（`InfoTuningPanel`）
- **分区 1 · 实时媒体技术明细表（只读）**：
  - 顶部右侧提供「复制技术信息」小按钮（`CopyIcon 13px`，复制纯文本诊断摘要，不含敏感 Token/签名 URL）。
  - 紧凑双列 `<dl>`（`grid-cols-[96px_1fr] gap-y-2 text-[12px] tabular-nums`），完整覆盖 15 项字段（缺项渲染 `—`）：
    1. `当前源`（脱敏文件名/线路）
    2. `传输方式`（HTTP 直链 / SMB 代理 / SMB UNC / 本地 / 插件）
    3. `容器格式`（MKV / MP4 / TS 等）
    4. `渲染后端 (VO)`（`snapshot.currentVo`）
    5. `硬件解码`（`snapshot.hwdecCurrent`）
    6. `分辨率`（`3840 × 2160 · 4K`）
    7. `帧率`（`23.976 fps`）
    8. `位深`（`10-bit`）
    9. `动态范围`（`DV P8.1 → HDR10` / `HDR10+` / `SDR`）
    10. `视频编码`（`HEVC / Main 10`）
    11. `音频编码`（`TrueHD Atmos`）
    12. `声道 / 采样率`（`7.1 · 48.0 kHz`）
    13. `平均码率`（`48.2 Mbps`）
    14. `缓冲时长`（`12.4 s`，如有下载速度附 `· 6.2 MB/s`）
    15. `播放状态`（`播放中 · #3`）
- **分区 2 · 实时画质调校（受后端能力声明门控）**：
  - 顶部诚实状态说明条：根据后端实测上报显示当前 Windows HDR 与渲染管线状态（如「当前显示器处于 SDR 模式，DV/HDR 视频正由 libplacebo 动态色调映射输出」或「Windows HDR 已启用，经 `gpu-next + d3d11` 输出 HDR10/PQ」）。
  - 3 组实时调校控件（修改即时生效，附「保存为默认」条）：
    1. **HDR 模式**（`Select`：`自动` / `强制 HDR` / `色调映射为 SDR`，`video.hdrMode`）
    2. **动态色调映射**（`Select`：`Auto` / `BT.2446a` / `Spline` / `Reinhard` / `Hable` / `Clip`，`video.dynamicToneMapping`）
    3. **画质增强**（`Select`：`关闭` / `锐化 (CAS)` / `Anime4K 快速` / `Anime4K 高画质`，`video.enhancement`）
  - **能力不可用灰显契约**：

```ts
export interface PlayerVideoCapabilities {
  hdrAvailable: boolean;
  hdrUnavailableReason?: string | null;
  toneMappingAvailable: boolean;
  toneMappingUnavailableReason?: string | null;
  enhancementAvailable: boolean;
  enhancementUnavailableReason?: string | null;
  windowsHdrActive?: boolean;
}
```

  当某项 `*Available === false` 时，对应控件设为 `disabled`（`opacity-45`），并在该行正下方以 `12px text-warning` 显式展示后端给出的原因（例如「当前渲染后端 `gpu` 不支持 Anime4K 着色器，需启用 `gpu-next`」），绝不让用户误以为选项已生效。

---

## 9. 8 项可录制快捷键与交互手势映射

### 9.1 8 项快捷键实时同步与统一分发

播放器窗口直接订阅 `useAppStore((s) => s.settingsMap["controls.shortcuts"])`（已由 [eventBridge.ts](file:///C:/Users/zewen/repos/rex-windows/src/data/eventBridge.ts#L321-L329) 监听 `settings://changed` 跨窗口实时同步），并与 [DEFAULT_PLAYER_SHORTCUTS](file:///C:/Users/zewen/repos/rex-windows/src/types/phase4.ts#L117-L126) 合并。键盘事件统一通过 [normalizeKeyboardShortcut](file:///C:/Users/zewen/repos/rex-windows/src/components/ui/ShortcutRecorder.tsx#L16-L39) 归一化为 `Ctrl+Alt+Shift+<Key>` 后匹配分发：

| # | `PlayerShortcutAction` | 出厂默认（Windows） | 执行行为与 UI 反馈 |
|---|---|---|---|
| 1 | `playPause` | `Space` | 切换播放/暂停，唤醒控条 |
| 2 | `seekBackward` | `ArrowLeft` | 定位至 `max(0, pos - controls.seekBackwardSecs)`，顶部回显 `-Ns · HH:MM:SS` |
| 3 | `seekForward` | `ArrowRight` | 定位至 `min(duration, pos + controls.seekForwardSecs)`，顶部回显 `+Ns · HH:MM:SS` |
| 4 | `volumeUp` | `ArrowUp` | 音量 `+5%`（上限 `100%`），取消静音，顶部回显音量胶囊 |
| 5 | `volumeDown` | `ArrowDown` | 音量 `-5%`（下限 `0%`），顶部回显音量胶囊 |
| 6 | `previousEpisode` | `null`（未设置） | 存在上一集时切换播放；无上一集时顶部回显「已是第一集」 |
| 7 | `nextEpisode` | `null`（未设置） | 存在下一集时切换播放；无下一集时顶部回显「已是最后一集」 |
| 8 | `captureFrame` | `Ctrl+'` | 调用后端帧截图命令，顶部回显成功/失败反馈 |

> 注：`Escape` 与 `F11` 属于 [RESERVED_SHORTCUTS](file:///C:/Users/zewen/repos/rex-windows/src/types/phase4.ts#L128-L139) 不可被录制覆盖；`Escape` 固定执行 §2.3 逐层关闭栈，`F11` 可直接作为辅助全屏切换键。

### 9.2 舞台指针与手势仲裁状态机

```mermaid
stateDiagram-v2
    [*] --> idle
    idle --> pressingLeft: 舞台左键 pointerDown
    idle --> pressingRight: 舞台右键 pointerDown
    pressingLeft --> tempSpeed: 按住 >= 260ms 且位移 <= 8px && playing
    pressingRight --> tempSpeed: 按住 >= 220ms 且位移 <= 8px && playing
    pressingLeft --> idle: pointerUp (<260ms) → 进入单击/双击仲裁
    pressingRight --> idle: pointerUp (<220ms) → 正常放行/无操作
    tempSpeed --> idle: pointerUp / pointerCancel / blur → 恢复持久倍速并吞掉本次 click/contextmenu
```

1. **长按临时加速**：
   - 支持**舞台左键长按 `≥ 260ms`** 或 **舞台右键长按 `≥ 220ms`**；仅在 `snapshot.phase === "playing" && !snapshot.paused` 时激活；
   - 激活瞬间缓存 `savedPersistentRate`，调用 `playerSetRate(controls.longPressRate)`（默认 `2.0×`），底栏倍速按钮切换至「临时」角标态，顶部常驻显示「`2× 加速中`」胶囊；
   - 任何结束路径（`pointerUp`、`pointerCancel`、`window.blur`、组件卸载）均**保证原子恢复** `playerSetRate(savedPersistentRate)`；
   - 若本次按下已进入 `tempSpeed`，抬起时强制置位 `suppressNextClickRef = true`（左键）或拦截一次 `onContextMenu`（右键），绝不误切控条显隐或弹出菜单。
2. **单击与双击仲裁**：
   - 当 `controls.doubleClickFullscreen === true`（默认）：左键短按启动 `180ms` 延迟定时器，期满切换控条显隐；`180ms` 内二次点击取消定时器并调用 `handleToggleFullscreen()`；
   - 当 `controls.doubleClickFullscreen === false`：左键短按**立即零延迟**切换控条显隐，双击不再触发全屏。

### 9.3 完整焦点守卫规则矩阵

在 `window.keydown` 监听器入口处严格按以下优先级执行焦点守卫：

| 当前焦点 / 活跃态 | 允许全局 8 项快捷键？ | 特殊放行 / 独占行为 |
|---|---|---|
| `<input>` / `<textarea>` / `<select>` / `[contenteditable="true"]` | **禁止** | 仅 `Escape` 执行 `target.blur()` |
| 输入法组合态（`e.isComposing \|\| e.keyCode === 229`） | **禁止** | 全部交由 IME |
| 顶层 Popover / `Select` 列表 / `Dialog` 打开 | **禁止** | 方向键/Enter/Space 交给弹层；`Escape` 仅关闭最上层弹层 |
| `PlayerTimeline`（`[role="slider"]`）聚焦 | **部分禁止** | `ArrowLeft`/`ArrowRight`/`Home`/`End` 由时间轴独占；`Space`/`ArrowUp`/`ArrowDown` 及其他快捷键正常放行 |
| 音量 `<input type="range">` 聚焦 | **部分禁止** | 方向键由滑块消费；`Space` 仍可切换播放/暂停（但若按钮聚焦除外） |
| 停驻抽屉内交互元素（`button` / `tab` / `switch` / 列表项）聚焦 | **部分禁止** | 若快捷键与原生控件激活键冲突（`Space` / `Enter` / 方向键），交由聚焦控件执行；带修饰键的组合快捷键（如 `Ctrl+'` 截图）仍可全局触发；`Escape` 关闭抽屉 |
| 舞台或无焦点（`document.body`） | **全部放行** | 全量响应 8 项录制快捷键 + `Escape` + 可选手动跳过 `Enter` |

---

## 10. 双语文案结构（`zh-Hans` / `en`）与 Vitest 自动化验收矩阵

### 10.1 双语文案扩展结构（建议落地 `src/i18n/phase5.ts` 并合入 `Dictionary["player"]`）

延续 [src/i18n/phase4.ts](file:///C:/Users/zewen/repos/rex-windows/src/i18n/phase4.ts) 的独立拆分规范，在现有 `player` 命名空间下按模块扩展子键（保留全部已有 Phase 0–1 键不破坏兼容）：

| 键路径（`player.*`） | `zh-Hans` | `en` |
|---|---|---|
| **顶栏与可编辑工具栏** | | |
| `toolbar.subtitles` | 字幕 | Subtitles |
| `toolbar.danmu` | 弹幕 | Danmu |
| `toolbar.skip` | 片段跳过 | Skip Segments |
| `toolbar.info` | 信息与调校 | Info & Tuning |
| `toolbar.more` | 更多操作 | More Actions |
| `toolbar.customize` | 定制工具栏… | Customize Toolbar… |
| `toolbar.customizeTitle` | 定制顶栏工具栏 | Customize Top Toolbar |
| `toolbar.customizeDesc` | 拖拽排序，或开关常用快捷入口 | Drag to reorder or toggle quick buttons |
| `toolbar.resetDefault` | 恢复默认 | Reset Default |
| `toolbar.openSettings` | 打开播放器设置… | Player Settings… |
| `toolbar.captureFrame` | 画面截图 | Capture Frame |
| `toolbar.transportPlugin` | 插件流 | Module Stream |
| **底栏与时间轴** | | |
| `controls.prevEpisode` | 上一集 | Previous Episode |
| `controls.nextEpisode` | 下一集 | Next Episode |
| `controls.seekBackSecs` | 快退 {secs} 秒 | Back {secs}s |
| `controls.seekForwardSecs` | 快进 {secs} 秒 | Forward {secs}s |
| `controls.mute` | 静音 | Mute |
| `controls.unmute` | 取消静音 | Unmute |
| `controls.remainingToggle` | 切换总时长 / 剩余时长 | Toggle total / remaining time |
| `controls.tempRateBadge` | 临时 | HOLD |
| `controls.morePanels` | 播放面板 | Player Panels |
| `timeline.ariaLabel` | 播放进度条 | Playback timeline |
| `timeline.chapterPrefix` | 章节 | Chapter |
| **顶部回显气泡** | | |
| `echo.volume` | 音量 {value}% | Volume {value}% |
| `echo.muted` | 已静音 | Muted |
| `echo.rate` | 倍速 {rate}× | Speed {rate}× |
| `echo.tempSpeed` | {rate}× 加速中 | {rate}× Fast Forward |
| `echo.seekBack` | -{secs}s · {time} | -{secs}s · {time} |
| `echo.seekForward` | +{secs}s · {time} | +{secs}s · {time} |
| `echo.captureSaved` | 已保存截图 | Frame captured |
| `echo.captureFailed` | 截图失败：{reason} | Capture failed: {reason} |
| `echo.noPrevEpisode` | 已是第一集 | Already on first episode |
| `echo.noNextEpisode` | 已是最后一集 | Already on last episode |
| **片段跳过与编辑器** | | |
| `skip.kind.intro` | 片头 | Intro |
| `skip.kind.outro` | 片尾 | Credits |
| `skip.kind.recap` | 前情回顾 | Recap |
| `skip.kind.preview` | 预告 | Preview |
| `skip.kind.intermission` | 插曲 | Intermission |
| `skip.actionManual` | 跳过{kind} | Skip {kind} |
| `skip.countdownAuto` | {secs}s 后跳过{kind} | Skipping {kind} in {secs}s |
| `skip.skipNow` | 立即 | Now |
| `skip.autoSkipped` | 已自动跳过{kind} | Skipped {kind} |
| `skip.undoJump` | 撤销跳回 | Undo |
| `skip.editorTitle` | 片段跳过与标记 | Skip Segments & Markers |
| `skip.currentPosition` | 当前播放位置 | Current Position |
| `skip.markStart` | 标记开始 | Mark Start |
| `skip.markEnd` | 标记结束 | Mark End |
| `skip.startLabel` | 开始 | Start |
| `skip.endLabel` | 结束 | End |
| `skip.invalidRange` | 结束时间需晚于开始时间至少 1 秒 | End time must be at least 1s after start |
| `skip.saveMarker` | 保存手动片段 | Save Marker |
| `skip.savedToast` | 已保存手动片段 | Marker saved |
| `skip.allSegments` | 当前媒体片段（{count}） | Segments ({count}) |
| `skip.emptySegments` | 暂无片段，可使用上方工具手动标记 | No segments yet. Mark one above. |
| `skip.jumpToStart` | 跳转到起点 | Jump to start |
| `skip.sourceManual` | 手动 | Manual |
| `skip.manageSources` | 在播放设置中管理片段来源优先级… | Manage skip source priority in Settings… |
| **抽屉通用与作用域** | | |
| `drawer.scopeSession` | 本次播放 | This Session |
| `drawer.scopeDefault` | 持久默认 | Default |
| `drawer.sessionDirtyHint` | 已仅应用于本次播放 | Applied to this session only |
| `drawer.saveAsDefault` | 保存为默认 | Save as Default |
| `drawer.savedDefaultToast` | 已保存为默认偏好 | Saved as default preference |
| `drawer.restoreDefault` | 恢复默认 | Reset |
| `drawer.tabs.sources` | 片源 | Sources |
| `drawer.tabs.episodes` | 选集 | Episodes |
| `drawer.tabs.audio` | 音轨 | Audio |
| `drawer.tabs.subtitles` | 字幕 | Subtitles |
| `drawer.tabs.danmu` | 弹幕 | Danmu |
| `drawer.tabs.speedVideo` | 倍速 | Speed |
| `drawer.tabs.infoTuning` | 信息 | Info |
| `drawer.tabs.skip` | 片段 | Skip |
| **7 大面板专有文案** | | |
| `sources.current` | 当前片源 | Current Source |
| `sources.alternatives` | 其他版本与线路 | Other Versions & Lines |
| `sources.switching` | 切换中… | Switching… |
| `sources.switchFailedKept` | 切换失败，已保留原线路继续播放：{reason} | Switch failed, kept current source: {reason} |
| `sources.rememberChoice` | 为此作品记住片源选择 | Remember source for this title |
| `sources.preloaded` | 已预加载 | Preloaded |
| `episodes.nowPlaying` | 正在播放 | Playing |
| `episodes.empty` | 本季暂无剧集 | No episodes in this season |
| `audio.tracks` | 可用音轨 | Audio Tracks |
| `audio.defaultTag` | 默认 | Default |
| `audio.externalTag` | 外挂 | External |
| `audio.delay` | 音频延迟 | Audio Delay |
| `audio.resetDelay` | 归零 | Reset |
| `audio.noTracks` | 暂无可切换音轨 | No selectable audio tracks |
| `audio.openLangSettings` | 在音画设置中修改首选语言… | Change preferred language in Settings… |
| `subtitles.primarySlot` | 主字幕 | Primary |
| `subtitles.secondarySlot` | 副字幕 | Secondary |
| `subtitles.off` | 关闭字幕 | Off |
| `subtitles.groupEmbedded` | 内封字幕 | Embedded |
| `subtitles.groupExternal` | 外挂与本地 | External & Local |
| `subtitles.groupPlugin` | 插件字幕 | Module Subtitles |
| `subtitles.bitmapTag` | 图形 | Bitmap |
| `subtitles.dualBitmapWarning` | 当前主副字幕均为图形字幕，无法自由定位，画面可能互相覆盖重叠。建议改选文本字幕作为副字幕。 | Both primary and secondary subtitles are bitmap tracks and may overlap on screen. Consider using a text track as secondary. |
| `subtitles.disableSecondary` | 关闭副字幕 | Disable Secondary |
| `subtitles.importLocal` | 导入本地字幕… | Import Local… |
| `subtitles.searchOnline` | 在线搜字幕 | Search Online |
| `subtitles.searching` | 正在搜索在线字幕… | Searching subtitles… |
| `subtitles.noPluginModules` | 未启用支持字幕搜索的 RexScript 模块 | No enabled RexScript subtitle modules |
| `subtitles.delay` | 字幕延迟 | Subtitle Delay |
| `subtitles.aiStatus` | AI 字幕状态 | AI Subtitles |
| `subtitles.appearance` | 字幕外观 | Appearance |
| `subtitles.hdrPeakRecommended` | HDR 推荐 203 nits | 203 nits recommended for HDR |
| `danmu.masterToggle` | 开启弹幕 | Show Danmu |
| `danmu.loadedCount` | 已加载 {count} 条 | {count} comments |
| `danmu.filteredCount` | 已过滤 {count} 条 | {count} filtered |
| `danmu.unbound` | 未绑定弹幕源 | No danmu source bound |
| `danmu.searchSource` | 搜索弹幕 | Search Danmu |
| `danmu.importLocal` | 导入本地 | Import File |
| `danmu.reload` | 重新加载 | Reload |
| `danmu.searchPlaceholder` | 输入剧名搜索弹幕… | Search title for danmu… |
| `danmu.selectEpisode` | 选择对应分集 | Select Episode |
| `danmu.displaySection` | 显示与轨道 | Display & Lanes |
| `danmu.keywordSection` | 关键词过滤 | Keyword Filters |
| `danmu.keywordPlaceholder` | 输入屏蔽词或 /正则/… | Add keyword or /regex/… |
| `danmu.reducedMotionNotice` | 已开启减弱动画：滚动弹幕已自动降速 | Reduced motion active: scrolling danmu slowed |
| `speedVideo.rateSection` | 播放倍速 | Playback Speed |
| `speedVideo.longPressSection` | 长按临时加速 | Hold to Fast-Forward |
| `speedVideo.longPressHint` | 长按视频画面左键或右键以临时倍速播放，松开恢复原倍速 | Hold left or right mouse button on video to boost speed; release to restore |
| `speedVideo.aspectSection` | 画面适配 | Aspect Ratio |
| `infoTuning.techSpecs` | 媒体技术明细 | Technical Details |
| `infoTuning.copySpecs` | 复制技术信息 | Copy Details |
| `infoTuning.tuningSection` | 实时画质调校 | Live Video Tuning |
| `infoTuning.windowsHdrOn` | Windows HDR 已启用 · 经 libplacebo 输出 PQ/HDR10 | Windows HDR active · PQ/HDR10 via libplacebo |
| `infoTuning.windowsHdrOff` | 当前处于 SDR 输出 · HDR/DV 视频自动色调映射 | SDR display mode · HDR/DV tone-mapped |
| `infoTuning.fields.source` | 当前片源 | Source |
| `infoTuning.fields.transport` | 传输方式 | Transport |
| `infoTuning.fields.container` | 封装容器 | Container |
| `infoTuning.fields.vo` | 渲染后端 | Video Output |
| `infoTuning.fields.hwdec` | 硬件解码 | HW Decoder |
| `infoTuning.fields.resolution` | 分辨率 | Resolution |
| `infoTuning.fields.fps` | 帧率 | Frame Rate |
| `infoTuning.fields.bitDepth` | 色深 | Bit Depth |
| `infoTuning.fields.dynamicRange` | 动态范围 | Dynamic Range |
| `infoTuning.fields.videoCodec` | 视频编码 | Video Codec |
| `infoTuning.fields.audioCodec` | 音频编码 | Audio Codec |
| `infoTuning.fields.audioChannels` | 声道 / 采样率 | Channels / Rate |
| `infoTuning.fields.bitrate` | 平均码率 | Bitrate |
| `infoTuning.fields.cache` | 缓存时长 | Cache |
| `infoTuning.fields.status` | 播放状态 | State |

### 10.2 Vitest 自动化验收矩阵与 `data-testid` 契约

所有 Phase 5 组件均须挂载稳定 `data-testid` 与 ARIA 语义，供前端单元与集成测试（Vitest + Testing Library + jsdom/Canvas Mock）完整覆盖：

| # | 验收模块 | 建议测试文件 | 关键 `data-testid` / 标识 | 自动化可断言条件 |
|---|---|---|---|---|
| **1** | **材质边界与存量图标清理** | `player-surface.test.tsx` | `player-root`、`player-drawer`、`player-topbar`、`player-bottombar` | ① 源码/依赖断言 `PlayerWindow` 及 `src/components/player/**` 零 `lucide-react` 导入；② 覆层面板全部使用 `.rex-player-glass*` 且无跨窗 `backdrop-filter`；③ `reducedTransparency=true` 时根元素具 `data-reduced-transparency="true"`；④ 浅色全局主题下播放器覆层保持暗影院变量作用域。 |
| **2** | **左上角起播规格 HUD** | `startup-spec-hud.test.tsx` | `startup-spec-hud`、`startup-spec-badges`、`startup-spec-secondary` | ① 定位于左上角容器；② 同一 `generation` 内 `hudShown=true` 仅触发 1 次，后续 Seek 不重复触发；③ 新 `generation` 首帧再次触发；④ `player.showStartupSpecHud=false` 时不自动弹出，但顶栏手动切换按钮仍可主动查看；⑤ 计时严格为 `160ms` 淡入 / `2600ms` 停留 / `180ms` 淡出（使用 fake timers 断言）；⑥ 缺失字段不渲染 `null`/`undefined`/多余分隔符。 |
| **3** | **像素恐龙起播动画与降级** | `pixel-dino-loader.test.tsx` | `pixel-dino-loader`、`pixel-dino-canvas`、`player-spinner-fallback`、`player-rebuffering-pill`、`player-error-card` | ① `phase="loading" && !voConfigured` 持续 `<300ms` 时不渲染加载卡（零闪烁）；② 满 `300ms` 后渲染 `pixel-dino-canvas`；③ `voConfigured=true` 后在 `120ms` 内退场；④ `player.startupLoadingAnimation=false` 时渲染简洁旋转圈回退且不挂恐龙 Canvas；⑤ `reducedMotion=true` 时仅静态绘制一帧且不注册连续 `rAF`；⑥ 首帧后 `pausedForCache=true` 仅在右上角渲染 `player-rebuffering-pill` 不渲染中心恐龙；⑦ 错误态卡提供「重试」「切换片源」「返回主窗口」三按钮且「切换片源」打开抽屉 `sources`。 |
| **4** | **增强型时间轴** | `player-timeline.test.tsx` | `player-timeline`、`timeline-segment-{id}`、`timeline-chapter-{id}`、`timeline-preview`、`timeline-preview-thumb` | ① 渲染底轨、缓冲段、已播段、章节节点、5 类颜色片段区间；② 悬停且提供缩略图 URL 时渲染 `160×90` 预览框并对左右边界做 `clamp`；③ 缩略图不可用或 `player.timelinePreview=false` 时降级为纯时间/章节气泡（不渲染空 `160×90` 图像容器）；④ `pointerDown` → `pointerMove` 仅更新本地预览不调用 `onSeekCommit`，`pointerUp` 才提交 1 次；⑤ 拖动中触发 `window.blur` 或按 `Esc` 取消未提交拖动且不调用 `onSeekCommit`；⑥ 键盘 `ArrowLeft`/`ArrowRight` 可操作且阻止冒泡。 |
| **5** | **片段跳过引擎与编辑器** | `skip-overlay-editor.test.tsx` | `skip-overlay-manual`、`skip-overlay-countdown`、`skip-overlay-undo`、`skip-editor`、`skip-mark-start`、`skip-mark-end` | ① `manual` 模式进入 `intro` 浮出「跳过片头」胶囊，点击 seek 至 `segment.end`；② `auto` + `before` 模式启动 `3s` 倒计时，点击「取消」中止自动跳转并写入去重集：当 `skipKeepManualAfterCancel=true` 切为手动胶囊，为 `false` 直接隐藏；③ `auto` + `after` 立即跳至 `end` 并显示「撤销跳回」，点击跳回进入前位置且不再死循环重跳；④ 编辑器点击「标记开始」「标记结束」选类型保存后新手动片段立即写入列表并标 `手动` 徽章，支持跳起点与删除（外部来源无删除按钮）。 |
| **6** | **高帧率弹幕 Canvas** | `danmu-canvas.test.tsx` | `player-danmu-canvas`、`danmu-panel` | ① 正确解析 `DanmuCommentsResultDto` 的 `p/m` 字段与颜色；② 两条紧邻滚动弹幕分配至不同轨道无重叠；③ `convertFixedToScroll=true` 将顶/底弹幕转入滚动轨道；④ `keywordFilters`（字面与正则）准确屏蔽对应弹幕；⑤ `paused=true` 冻结坐标且停止后续 `rAF`；⑥ Seek 跳变 `>1.2s` 立即清屏并重置游标至新时间；⑦ 窗口尺寸变化更新 Canvas DPR 尺寸；⑧ `reducedMotion=true` 应用降速因子并显示面板提示条。 |
| **7** | **双图形字幕冲突告警与字幕面板** | `subtitles-panel.test.tsx` | `drawer-panel-subtitles`、`dual-bitmap-subtitle-warning`、`subtitles-disable-secondary-btn` | ① 主字幕为 PGS 且副字幕为 VobSub 时渲染 `dual-bitmap-subtitle-warning` 横幅；② 点击「关闭副字幕」后清除副字幕且告警消失；③ 主 PGS + 副 SRT 时不触发冲突告警；④ 字幕延迟 `±0.1s` 步进与归零准确；⑤ 在线搜索字幕调用 `rexscript_list_subtitles` / `rexscript_apply_subtitle` 闭环可用。 |
| **8** | **8 项快捷键、手势与焦点守卫** | `player-shortcuts-gestures.test.tsx` | `player-stage`、`player-echo-toast`、`player-rate-btn` | ① 读取并响应 `controls.shortcuts` 全部 8 项动作（含设置变更后实时生效）；② 快退/快进使用 `controls.seekBackwardSecs` / `seekForwardSecs` 并在顶部回显；③ 输入框聚焦或抽屉内输入时按 `Space`/`Arrow*` 不误触播放控制；④ 长按舞台左键 `≥260ms` 或右键 `≥220ms` 激活 `controls.longPressRate`（显示「`2× 加速中`」与底栏 `临时` 角标），松开或 `window.blur` 立即恢复原持久倍速且不触发单击切显隐；⑤ `doubleClickFullscreen=false` 时双击不切全屏、单击即时切显隐；⑥ `Esc` 严格按「输入框 → 顶层弹层 → 抽屉 → 全屏 → 控条」顺序逐层关闭。 |
| **9** | **7 大停驻抽屉、顶栏可编辑与窄屏响应** | `player-drawer-toolbar.test.tsx` | `player-drawer`、`drawer-tab-{id}`、`toolbar-customize-popover`、`drawer-save-default-bar` | ① 7 大面板逐一切换渲染完整控件；② 片源切换失败保留原线路并弹出 warning 横幅；③ 选集打开自动 `scrollIntoView` 至当前集；④ 调整本次参数显现 `drawer-save-default-bar`，点击「保存为默认」调用 `settings_set`；⑤ 画质调校能力不可用时控件 `disabled` 并渲染原因；⑥ 视口 `<720px` 抽屉自动切为 `data-layout="bottom"` 底部抽屉；⑦ 顶栏定制弹窗可开关并重排字幕/弹幕/片段按钮，窄屏 `<660px` 自动折叠进「更多」菜单；⑧ `zh-Hans` / `en` 双语全覆盖无缺键。 |

---

## 11. 前端组件拆分建议与 Phase 5 后端协同契约清单

### 11.1 前端目录落地规划（`src/components/player/`）

```text
src/
├── design-system/
│   ├── icons/index.tsx                       # 补齐 §1.4 全部原创播放器 SVG 图标
│   └── tokens.css                            # 补齐 §1.1 Cinema-Dark 隔离与 reducedTransparency 实色降级
├── i18n/
│   ├── phase5.ts                             # §10.1 双语文案扩展并合并至 dictionaries[locale].player
│   └── index.ts                              # 合入 Phase 5 player 扩展键
├── pages/
│   └── PlayerWindow.tsx                      # 覆层总装：状态机、2400ms 显隐、Esc 栈、手势、快捷键调度
└── components/player/
    ├── PlayerTopBar.tsx                      # 54px 顶栏 + 可编辑状态工具栏 + 宽度折叠 + ToolbarCustomizePopover
    ├── PlayerBottomBar.tsx                   # 96px 底栏：时间切换、传输组、音量、倍速临时/持久态、面板入口
    ├── PlayerTimeline.tsx                    # 增强时间轴：6 层绘制、章节、5 色片段、160×90 缩略图与降级、失焦取消
    ├── PlayerEchoToast.tsx                   # 顶部居中单槽回显气泡（音量/倍速/长按加速/快退快进/截图）
    ├── StartupSpecHud.tsx                    # 左上角两行精炼规格条 + 单代次去重（160/2600/180ms）
    ├── PixelDinoLoader.tsx                   # 100% 原创 32×32 Canvas 分层像素恐龙 + >300ms 延时 + 降级回退
    ├── DanmuCanvas.tsx                       # 高帧率 rAF 弹幕层：解析、防重叠轨道、Seek 重置、暂停冻结、DPR
    ├── SkipOverlay.tsx                       # 右下角跳过交互层（手动 / 自动跳前倒计时 / 自动跳后撤销跳回）
    ├── PlayerDrawer.tsx                      # 右停驻 320px / 窄窗底部抽屉外壳 + 7 Tab 导航 + SaveAsDefaultBar
    ├── usePlayerShortcuts.ts                 # 8 项快捷键实时同步 + 焦点守卫 + 舞台单击/双击/长按手势 Hook
    ├── useSkipEngine.ts                      # 片段优先级合并、单次进入去重、取消与保留手动状态机
    └── panels/
        ├── SourcesPanel.tsx                  # 面板 1：片源与版本切换 + 失败保留原线路
        ├── EpisodesPanel.tsx                 # 面板 2：分季选集 + 自动定位当前集
        ├── AudioTrackPanel.tsx               # 面板 3：音轨列表 + ±5s 延迟微调
        ├── SubtitlesPanel.tsx                # 面板 4：双字幕 + 双图形告警 + 本地/RexScript 字幕 + AI 指示 + 外观
        ├── DanmuPanel.tsx                    # 面板 5：弹幕总控 + RexScript 搜索绑定 + 本地导入 + 排版 + 过滤
        ├── SpeedVideoPanel.tsx               # 面板 6：7 档倍速 + 长按倍速 + 4 种画面适配示意卡
        ├── InfoTuningPanel.tsx               # 面板 7：15 项媒体技术明细 + 能力门控实时画质调校
        └── SkipEditorPanel.tsx               # 附加子面板：手动片段标记编辑器与全部片段管理
```

### 11.2 后端协同扩展契约（供 Rust 侧 Phase 5 并行对齐）

| 类别 | 已有能力（直接复用） | Phase 5 建议增补契约（前端对缺失能力优雅降级） |
|---|---|---|
| **播放控制** | `player_toggle_pause`、`player_seek`、`player_set_volume`、`player_set_rate`、`player_toggle_fullscreen`、`player_set_topmost`、`player_close_window` | `player_capture_frame(gen)`（保存截图并返回路径/状态）、`player_set_aspect_mode(mode, gen)`、`player_set_audio_delay(secs, gen)`、`player_set_subtitle_delay(secs, gen)`、`player_select_tracks({ audioId, primarySubtitleId, secondarySubtitleId }, gen)`、`player_add_local_subtitle(gen)`、`player_set_subtitle_style(style, gen)`、`player_set_video_tuning(tuning, gen)` |
| **快照与能力** | `PlayerSnapshot`（含 `generation`、`chapters`、`segments`、`tracks`、`selectedTracks`、`seekableRanges`、`mediaSpec`、`voConfigured`、`hudShown`、`currentVo`、`hwdecCurrent`） | `TrackInfo` 增补 `isBitmap?: boolean` / `sourceKind?: "embedded" \| "external" \| "plugin"`；`MediaSpec` 增补 `container?` / `audioSampleRateHz?` / `downloadSpeedKbps?`；`PlayerSnapshot` 增补 `capabilities?: PlayerVideoCapabilities`、`audioDelaySecs?`、`subtitleDelaySecs?`、`aspectMode?`、`playbackContext?: { catalogId?, itemId?, seriesId?, seasonId?, mediaSourceId?, episodeLabel? }` |
| **片段与缩略图** | `PlayerSnapshot.segments`、设置键 `player.skip*` | `skip_list_segments(mediaKey)`、`skip_upsert_manual_segment(input)`、`skip_delete_manual_segment(id)`；时间轴缩略图：`player_get_thumbnail_manifest(gen)` 或 Emby Trickplay/BIF URL（不可用时前端按 §3.2 无缝降级） |
| **RexScript 插件** | `rexscript_list_subtitles`、`rexscript_apply_subtitle`、`rexscript_search_danmu`、`rexscript_get_danmu_detail`、`rexscript_get_danmu_comments`、`rexscript_resolve_stream`、`playback_start_module` | 前端直接复用 Phase 3 既有全部命令，无需修改协议签名 |
