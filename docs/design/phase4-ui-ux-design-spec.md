# Rex for Windows · Phase 4 UI/UX 设计规格

> **范围**：Design System 增量原语、可定制双栏侧栏与观影环境、13 种 `BoardWidgetStyle` 画板与可视化首页编辑器、发现页与模块浏览、统一搜索与 AI 搜索、影视详情补齐与人物详情页、追剧 6 子页、资源库/原始文件/`MyPage`、6 分组 18 设置页全量界面、自动化验收矩阵。
> **交付对象**：前端实现子代理（React 19 + TypeScript + Tailwind CSS v4 + Zustand + TanStack Query v5 + Tauri 2）。
> **依据（SSOT）**：[ARCHITECTURE.md](file:///C:/Users/zewen/repos/rex-windows/docs/ARCHITECTURE.md) · [01-drivemby-and-sources.md](file:///C:/Users/zewen/repos/rex-windows/docs/specs/01-drivemby-and-sources.md) · [02-rexscript-runtime.md](file:///C:/Users/zewen/repos/rex-windows/docs/specs/02-rexscript-runtime.md) · [03-ui-ux-and-player.md](file:///C:/Users/zewen/repos/rex-windows/docs/specs/03-ui-ux-and-player.md) · [phase1-ui-ux-design-spec.md](file:///C:/Users/zewen/repos/rex-windows/docs/design/phase1-ui-ux-design-spec.md) · [phase4-arch-review.md](file:///C:/Users/zewen/repos/rex-windows/docs/reviews/phase4-arch-review.md)
> **本文性质**：纯 UI/UX 设计规格，不修改任何 `src/` 或 `src-tauri/` 代码。

---

## 0. 全局视觉硬约束与存量清理

所有 Phase 4 新增及改造页面**无条件**继承 Phase 1 视觉口径：

1. **语义色板（严禁硬编码）**：全部颜色仅取 [tokens.css](file:///C:/Users/zewen/repos/rex-windows/src/design-system/tokens.css) 浅/深双色语义变量（`--page`、`--surface`、`--group`、`--text`、`--text-muted`、`--text-subtle`、`--accent`、`--accent-soft`、`--on-accent`、`--line`、`--line-strong`、`--success/warning/danger` 及其 `-soft`、`--scrim`、`--media-scrim`）。
2. **原创图形资产**：全部图标、插画、24 套环境头像、手绘日历下划线、品牌标均使用原创矢量 SVG，不拷贝原 App 二进制资源，不使用第三方云盘或流媒体官方 Logo。
3. **严格 6 级字号体系**：仅允许 `12 / 14 / 16 / 20 / 28 / 40px`（`11px` 仅限 `20px` 高的 `SpecBadge` 与角标胶囊）。
   - `12/16` Caption · `14/22` Body · `14/20 600` Body Strong · `16/22 600` Emphasis · `20/28 600` Section · `28/34 700` Page · `40/44 700 (-0.01em)` Hero。
4. **等宽数字**：所有时间、时长、日期、计数、排名、评分、码率、文件大小、缓存体积、延迟、版本号、快捷键与 `rev` 一律附加 `.tabular-nums`。
5. **材质边界**：侧栏、顶栏、页面卡片一律使用实色（`--surface` / `--group`）；`.rex-glass`（`blur(14px) saturate(120%)`，浅 `.86` / 深 `.84`，`1px` 顶部内高光，`0 12px 32px rgb(0 0 0 / .22)`）**仅用于弹层**（Dialog、Popover、FloatingMenu、ContextMenu、Toast、CommandPalette、媒体卡片悬浮圆钮）。
6. **Phase 0/3 存量技术债清理（Phase 4 顺带完成）**：
   - 将 [Sidebar.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/layout/Sidebar.tsx)、[MainWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/MainWindow.tsx)、[SettingsWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/SettingsWindow.tsx)、[ModulesSettingsPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/ModulesSettingsPane.tsx) 中残留的 `lucide-react` 图标全部迁移至 `@/design-system/icons`。
   - 修复 [ModulesSettingsPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/ModulesSettingsPane.tsx) 中 `bg-accent text-white` → `bg-accent text-on-accent`，`text-red-400` / `border-red-500` → `text-danger` / `border-danger`。
   - 收敛 `13px` / `15px` / `24px` / `32px` 偏移字号至标准 6 级（例如设置页大标题统一 `28px`，卡片标题 `16px` 或 `14px`，常规正文 `14px`，辅助信息 `12px`）。

---

## 1. Design System 增量原语

### 1.1 增量交互原语（`src/components/ui/`）

| 组件 | 几何尺寸与视觉结构 | 状态、键盘与可访问性契约 |
|---|---|---|
| **`Switch`** | 轨道 `38×22px`，圆角 `999px`；滑块 `18×18px` 圆形，内边距 `2px`（关 `translateX(0)` / 开 `translateX(16px)`）。关：`bg-line-strong` + 滑块 `bg-surface`；开：`bg-accent` + 滑块 `bg-on-accent`。行级模式：`flex justify-between gap-4`，左标题 `14px` 中粗 + 可选 `12px` `text-fg-muted` 说明。 | `role="switch"`、`aria-checked`、`aria-labelledby`。`Space`/`Enter` 切换；过渡 `160ms var(--ease-standard)`；`disabled` 透明度 `.45`；`loading` 时滑块内显示 `10px` 旋圈并阻止重复提交。 |
| **`Select`** | 触发器：高 `36px`（`size="sm"` `32px`），圆角 `8px`，`bg-surface border border-line`，内边距 `0 10px 0 12px`，`14px`（`sm` `12px`），右置 `ChevronDownIcon 14px`（展开旋转 `180°`）。弹层：`.rex-glass`，圆角 `14px`，内边距 `6px`，`min-width: triggerWidth`，`max-height: 280px`（`.rex-scroll`），选项高 `32px` 圆角 `8px`，选中项右侧 `CheckIcon 14px`（`text-accent`）。支持分组标题（`12px` `text-fg-subtle`）与副文案/图标。 | `role="combobox"` + `aria-expanded` + `aria-controls` + `role="listbox"` / `role="option"`。支持 `↑`/`↓`/`Home`/`End`/`Enter`/`Esc` 及首字母键入跳转；弹层自动避让视口上下边缘（翻转）；禁止使用浏览器原生 `<select>`。 |
| **`SegmentedControl`**（增强） | 继承 [Primitives.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/ui/Primitives.tsx)，新增：`size="md"`（容器 `36px` / 项 `30px` / `14px`）与 `size="sm"`（容器 `32px` / 项 `26px` / `12px`）；选项支持可选 `icon?: ReactNode`（`14px`）与 `badge?: number`；支持 `fullWidth?: boolean`。 | `role="radiogroup"` + roving `tabIndex`（仅选中项为 `0`，切换时同步 `.focus()`）；支持 `←`/`→`/`Home`/`End`；滑块胶囊 `bg-surface` 阴影 `0 1px 2px rgb(0 0 0 / .12)`，过渡 `180ms`。 |
| **`DragHandle`** | 视觉图标 `GripIcon 16px`，命中按钮 `28×28px` 圆角 `8px`，默认 `text-fg-subtle`，悬停 `bg-group text-fg`，光标 `grab` / 拖拽中 `grabbing`。拖拽中：被拖项提升阴影 `0 8px 24px rgb(0 0 0 / .24)` + `scale(1.01)`；原位留 `opacity: .35` 虚线框；落点显示 `2px` `--accent` 指示线（左端 `6px` 实心圆点）。 | **键盘重排闭环**：聚焦手柄按 `Space` 进入抓取态（外框 `2px solid var(--accent)` + `aria-live="assertive"` 播报「已抓取，按上下键移动，回车确认，Esc 取消」）；`↑`/`↓`（横向轨道用 `←`/`→`）即时换位；`Space`/`Enter` 提交；`Esc` 恢复原序。 |

### 1.2 24 套原创 SVG 几何/字符环境头像（`avatar-1..24` + 自定义图片回退）

存放于 `src/design-system/avatars/index.tsx`，导出 `EnvironmentAvatar`（props：`avatar: EnvironmentAvatarSpec`、`size: 24 | 32 | 40 | 64 | 88`、`shape?: "squircle" | "circle"` 默认 `"squircle"` 圆角 `28%`、`fallbackLabel?: string`）。

```ts
export type AvatarPresetId = `avatar-${1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20 | 21 | 22 | 23 | 24}`;

export interface EnvironmentAvatarSpec {
  presetId: AvatarPresetId;          // 默认 "avatar-1"
  /** 受控头像 URL：`rex-img://localhost/avatar/<envId>`（由 Rust `environment_pick_custom_avatar` 校验栅格图 ≤2 MiB、禁 SVG 后存入受控目录，绝不直接读任意 OS 路径，对齐 P4-B5） */
  customAvatarUrl?: string | null;
  customGlyph?: string | null;       // 仅 avatar-19..24 可选覆写 1–2 字符
}
```

**回退链**：`customAvatarUrl`（`object-cover`；`onError` 自动降级）→ `presetId` 对应原创 `32×32 viewBox` 矢量 SVG → 若 `presetId` 非法回退至 `avatar-1`（或 `fallbackLabel` 首字符单色块）。

| 编号区间 | 分类 | 6 套原创 SVG 图案明细（纯几何构建，浅/深主题自动调和饱和度） | 主色调色系（底色 / 前景，满足 ≥ 4.5:1 对比） |
|---|---|---|---|
| `avatar-1..6` | **影院几何** | `1` 胶片同心环 · `2` 弧光银幕 · `3` 折射双棱镜 · `4` 声波三柱 · `5` 光圈六叶 · `6` 画幅分屏格 | 钴蓝 · 琥珀 · 翠绿 · 绯红 · 靛紫 · 青碧 |
| `avatar-7..12` | **氛围意象** | `7` 新月云层 · `8` 落日地平线 · `9` 几何双峰 · `10` 雨滴涟漪 · `11` 极光折带 · `12` 星轨圆环 | 深海蓝 · 暖橘 · 苔藓绿 · 雾灰蓝 · 紫罗兰 · 暖金 |
| `avatar-13..18` | **几何徽章** | `13` 6×6 极简几何恐龙剪影（原创致敬） · `14` 几何猫耳 · `15` 双目放映机 · `16` 宇航面罩 · `17` 经典手摇摄影机 · `18` 几何爆米花筒 | 钴蓝 · 珊瑚红 · 靛蓝 · 暖黄 · 森林绿 · 梅红 |
| `avatar-19..24` | **字符印章** | 等宽粗体单字/符号居中：`19` `R` · `20` `★` · `21` `▶` · `22` `∞` · `23` `影` · `24` `剧`（支持 `customGlyph` 覆盖） | 6 组低饱和莫兰迪双色（浅色淡底深字，深色暗底亮字） |

### 1.3 应用内减弱动画、降低透明度与 `prefers-reduced-motion` 双联动

1. **状态判定**（对齐后端键 `interface.reducedMotion: "system" | "on" | "off"`，默认 `"system"`）：
   - `useReducedMotion()`：`mode === "on" || (mode === "system" && window.matchMedia("(prefers-reduced-motion: reduce)").matches)`。
   - 同步监听 `interface.reducedTransparency: boolean`（默认 `false`），开启时为 `:root` 设 `data-reduced-transparency="true"`，使 `.rex-glass` 取消 `backdrop-filter` 并降级为实色 `--surface` + `--line-strong` 描边。
2. **DOM 挂载**：[App.tsx](file:///C:/Users/zewen/repos/rex-windows/src/app/App.tsx) 在三窗口（`main` / `settings` / `player`）挂载时同步维护 `document.documentElement.dataset.reducedMotion = reduced ? "true" : "false"` 与 `dataset.reducedTransparency`。
3. **CSS 规则**（合并替换 [tokens.css](file:///C:/Users/zewen/repos/rex-windows/src/design-system/tokens.css#L489-L508) 末尾区块）：

```css
/* 应用内开关：data-reduced-motion="true"（与下方 @media 规则保持逐条等价） */
:root[data-reduced-motion="true"] *,
:root[data-reduced-motion="true"] *::before,
:root[data-reduced-motion="true"] *::after {
  animation-duration: 0.01ms !important;
  animation-iteration-count: 1 !important;
  transition-duration: 100ms !important;
  scroll-behavior: auto !important;
}

:root[data-reduced-motion="true"] .rex-skeleton,
:root[data-reduced-motion="true"] .rex-cloud-float,
:root[data-reduced-motion="true"] .rex-eq-bar {
  animation: none !important;
}

:root[data-reduced-motion="true"] .rex-poster-card:hover,
:root[data-reduced-motion="true"] .rex-poster-card:focus-visible,
:root[data-reduced-motion="true"] .rex-card:hover,
:root[data-reduced-motion="true"] .rex-popover-in {
  transform: none !important;
}

:root[data-reduced-transparency="true"] .rex-glass {
  backdrop-filter: none !important;
  -webkit-backdrop-filter: none !important;
  background-color: var(--surface) !important;
  border-color: var(--line-strong) !important;
}

@media (prefers-reduced-motion: reduce) {
  *, *::before, *::after {
    animation-duration: 0.01ms !important;
    animation-iteration-count: 1 !important;
    transition-duration: 100ms !important;
    scroll-behavior: auto !important;
  }
  .rex-skeleton, .rex-cloud-float, .rex-eq-bar { animation: none !important; }
  .rex-poster-card:hover, .rex-poster-card:focus-visible, .rex-card:hover, .rex-popover-in {
    transform: none !important;
  }
}
```

**可执行降级清单**（同时写入 `@media (prefers-reduced-motion: reduce)` 与 `:root[data-reduced-motion="true"]`）：
- `animation-duration: 0.01ms !important; animation-iteration-count: 1 !important;`
- `transition-duration: 100ms !important;` 且禁止位置/缩放过渡（`transform: none !important` 于 `.rex-poster-card:hover`、`.rex-card:hover`、`.rex-popover-in`）。
- 停止所有循环动画：`.rex-skeleton`（静态 `--skeleton` 底）、`.rex-cloud-float`、`.rex-eq-bar`（静态三柱）、`banner` 画板自动轮播暂停。
- `scroll-behavior: auto !important`；待看票根降级为 `tone="ticket"` 静态 Toast；日历手绘下划线直接全显不做描边动画。

### 1.4 容器查询 `@container/main` 四档断点细化

| 容器宽度断点 | 页边距 `.rex-page-pad` | 通用海报网格列数（`minmax(148px, 1fr)`） | 页面与画板关键响应规则 |
|---|---|---|---|
| **`< 660px`**（如窗口 900px + 展开侧栏 248px = 652px） | `20px` | 3–4 列 | 搜索高级筛选折叠进「筛选」抽屉；`MediaDetail` Hero 文案落到图下；`PersonDetail` 头部纵向居中堆叠；`EpisodeRow` 缩略图缩至 `128px`；`posterCollage` 降至 `3×3`；`list` 降至 2 列；`RawFiles` 列表隐藏类型与修改时间列；`MyPage` 统计卡 `2×2` |
| **`660–919px`** | `28px` | 4–5 列 | 详情 Hero 文案叠加左侧；`banner` 为单图左文布局；`fullWidthBackdrop` 展示约 2.2 张（露出下一卡）；`MyPage` 统计卡 `2×2` |
| **`920–1219px`** | `28px` | 5–7 列 | 标准桌面态；`fullWidthBackdrop` 展示约 3 张；`stackEditorial` 保持 `2:1` 面板；`MyPage` 统计卡 4 列 |
| **`≥ 1220px`** | `36px` | 7+ 列 | 宽屏态；页边距扩展至 `36px`；首页内容区不强行限窄，设置/资源库/历史/我的保持阅读最大宽（`1040–1120px`） |

### 1.5 新增原创图标清单（补齐 `src/design-system/icons/index.tsx`）

统一 `24×24 viewBox`、`strokeWidth=1.75`、`strokeLinecap="round"`、`strokeLinejoin="round"`：
- **导航与全局**：`HomeIcon`、`CompassIcon`、`CalendarIcon`、`BellIcon`、`BellFillIcon`、`DownloadIcon`、`FolderKanbanIcon`、`UserIcon`、`SettingsIcon`、`PanelLeftCloseIcon`、`PanelLeftOpenIcon`、`SunIcon`、`MoonIcon`、`MonitorIcon`、`GlobeIcon`、`CommandIcon`、`SparkleIcon`、`UpdateArrowIcon`、`RexMark`（品牌标）。
- **编辑与画板**：`EditIcon`、`LayoutGridIcon`、`LayoutListIcon`、`ColumnsIcon`、`CopyPlusIcon`、`UploadIcon`、`FileJsonIcon`、`UndoIcon`、`RedoIcon`、`UnlockIcon`、`PinIcon`、`DragDropIcon`。
- **模块与设置**：`PuzzleIcon`、`CrownIcon`、`HardDriveIcon`、`SlidersIcon`、`KeyboardIcon`、`SubtitlesIcon`、`DatabaseIcon`、`MessageSquareIcon`、`InfoIcon`、`RotateCcwIcon`、`TerminalIcon`、`ShieldIcon`。
- **原始文件类型**：`FolderIcon`、`FileVideoIcon`、`FileSubtitleIcon`、`FileImageIcon`、`FileAudioIcon`、`FileTextIcon`、`FileGenericIcon`。

---

## 2. 可定制双栏侧栏与观影环境

### 2.1 侧栏几何与结构（`248px / 64px`）

```text
展开态 248px                                折叠态 64px
┌─────────────────────────────┐             ┌────────┐
│ [32 Ava] 默认环境 ▾    [⇤]  │ ← 52px      │[32 Ava]│ ← Tooltip「默认环境 · 默认首页」
├─────────────────────────────┤             ├────────┤
│ ┃ ⌂  首页                   │ ← 38px/行   │ ┃  ⌂   │
│   🧭 发现                   │             │    🧭  │
│   🔍 搜索                   │             │    🔍  │
│                             │             │  ────  │
│ 追剧                         │ ← 12px      │    🎬  │
│   🎬 在看                   │             │    📅  │
│   📅 日历                   │             │    🔖  │
│   🔖 待看                   │             │    ♥   │
│   ♥  收藏                   │             │  ────  │
│   🔔 订阅 (有数据/配置时)     │             │    🗂  │
│   ⬇  下载 (有记录时)         │             │    👤  │
│                             │             ├────────┤
│ 管理                         │             │   [⇥]  │
│   🗂 资源库                  │             │   [☀]  │
│   👤 我的                   │             │   [🌐] │
├─────────────────────────────┤             │   [⚙]  │
│ [ ☀ 浅色 ]   [ 🌐 中文 ]     │             └────────┘
│   ⚙  设置                   │
│   ⬆  更新可用 v1.x (条件)    │
└─────────────────────────────┘
```

- 实色栏 `bg-surface border-r border-line`，宽度过渡 `160ms var(--ease-standard)`；导航区 `.rex-scroll` 独立滚动，不随主内容区滚动。
- 选中态：`bg-accent-soft text-accent`，左缘贴边竖向指示条 `3px × 16px` 圆角右端 `bg-accent`；行高 `38px`，图标 `18px`，文案 `14px` 中粗。
- **折叠状态持久化**：随当前环境的 `sidebar_config_json.collapsed` 持久化（并镜像 `localStorage["rex.sidebar.collapsed"]` 防止启动闪烁）；折叠态每个按钮挂载延迟 `500ms` 的右侧 `Tooltip`（`.rex-glass`，偏移 `8px`）。

### 2.2 观影环境切换器与管理

**数据模型**（按环境隔离首页、侧栏顺序和上次路由）：

```ts
export interface ViewingEnvironment {
  id: string;
  name: string;                        // 1–24 字符
  avatar: EnvironmentAvatarSpec;       // avatar-1..24 或 customImageUrl
  activeHomeConfigId: string;
  homeConfigIds: string[];             // 首页切换器显示顺序
  sidebar: SidebarConfig;
  lastRootRoute?: RootRouteName;
}
```

- **点击顶部头像区**：弹出 `.rex-glass` `EnvironmentPopover`（宽 `272px`，圆角 `14px`，内边距 `8px`）：
  1. **观影环境区**：列表展示全部环境（行高 `44px`，`28px` `EnvironmentAvatar` + 环境名 `14px` 中粗 + 当前选中 `CheckIcon`；悬停右侧显示 `EditIcon` 28px 按钮）；末尾项 `+ 新建观影环境`。
  2. 分隔线 `border-line`。
  3. **当前首页配置区**：列出当前环境关联的全部 `HomeConfig`（行高 `34px`，选中蓝勾，订阅源右侧小云标，锁定态右侧小锁标）；底部双动作：`编辑当前首页`（锁定/订阅时按 §3.2 引导）、`管理配置…`、`导入配置…`。
- **新建 / 编辑环境 Dialog（宽 `480px`）**：
  - 顶部居中 `64×64` 头像预览 + 右侧切换 `SegmentedControl`（`预设头像` | `自定义图片`）；
  - `预设头像` 视图：`6×4` 网格展示全部 `avatar-1..24`（每格 `44×44` 圆角 `10px`，选中态 `2px solid var(--accent)` + 外环 `--accent-soft`）；选中 `avatar-19..24` 时下方额外显现「自定义印章字符（1–2 字）」小输入框；
  - `自定义图片` 视图：点击「选择本地图片」调用 Rust 命令 `environment_pick_custom_avatar`（仅接受 PNG/JPEG/WebP 栅格图 ≤ 2 MiB，拒绝 SVG，经 Rust 缩放至 ≤512×512 后以 `rex-img://localhost/avatar/<envId>` 渲染），附「清除自定义图片」按钮；
  - `环境名称` `TextField`（必填）；`默认首页配置` `Select`；
  - 编辑模式下页脚左侧显示 danger 按钮 `删除环境`（若只剩 1 个环境则禁用并提示「至少保留 1 个观影环境」；删除前二次确认）。

### 2.3 侧栏项拖排、条件隐藏与顺序保留算法【SSOT】

```ts
export type SidebarGroupId = "primary" | "watch" | "manage";
export type SidebarItemId =
  | "home" | "discover" | "search"
  | "watching" | "calendar" | "watchlist" | "favorites" | "subscription" | "download"
  | "libraries" | "my";

export interface SidebarItemState {
  id: SidebarItemId;
  group: SidebarGroupId;
  /** home 恒为 true 不可隐藏；subscription / download 默认 mode = "auto" */
  visibilityMode: "show" | "hide" | "auto";
}
```

1. **条件自动隐藏规则**：
   - `subscription`（默认 `auto`）：当「自建订阅服务未启用/未配置 **且** 本地已订阅剧集数 `=== 0`」时自动隐藏；一旦满足任一条件即自动显现。
   - `download`（默认 `auto`）：当「活跃下载任务数 `=== 0` **且** 已完成离线记录数 `=== 0`」时自动隐藏。
   - 用户在「设置 › 外观与交互 › 侧栏配置」中可将两项显式设为 `show`（始终显示）或 `hide`（始终隐藏）。
2. **隐藏项存储顺序保真算法**：
   - 底层持久数组 `items: SidebarItemState[]` 永远保存**全量项的绝对顺序**（不因隐藏而剔除）。
   - 渲染时按 `isVisible(item)` 过滤展示。
   - 拖拽仅限同 `group` 内重排：将可见项 `dragId` 放到目标可见项 `overId` 之前/之后时，在完整底层数组 `items` 中查找到 `overId` 的真实索引，仅移除 `dragId` 并插入至该相对位置，**所有隐藏项的相对索引原地不动**。当某隐藏项重新变为可见时，自动还原到它原来的前后位置。
3. **右键菜单与排序模式**：
   - 右键任意侧栏项弹出 `ContextMenu`：`打开` / `隐藏此项`（`home` 禁用）/ `上移` / `下移` / 分隔线 / `重新排列侧栏` / `侧栏设置…`。
   - 进入「重新排列侧栏」模式后，侧栏顶部出现紧凑提示条（`36px`，含「完成」「恢复默认」），所有可排序项左侧浮现 `DragHandle`（支持指针拖拽与键盘 `Space + ↑/↓` 移动）。

### 2.4 「前往 › 打开 / Go › Open」快捷面板（`Ctrl+K`）

- **触发入口**：① 顶栏右侧「前往 ▾」按钮（返回/前进旁或搜索按钮左侧，带 `CommandIcon 14px` + `Ctrl+K` 键帽提示）；② 全局快捷键 `Ctrl+K`（焦点不在快捷键录制框内时响应）。
- **弹层规格**：居中偏上 `14vh`，宽 `min(540px, 100vw - 32px)`，最大高 `480px`，`.rex-glass`，圆角 `20px`，背景遮罩 `--scrim`。
- **结构**：
  - 顶部 `48px` 过滤输入框（`autoFocus`，IME 组合期不提交），右侧 `Esc` 键帽提示；
  - 下方分组列表（`.rex-scroll`，每项高 `38px`，圆角 `8px`，键盘 `↑`/`↓` 循环选中，`Enter` 立即执行）：
    1. **前往页面**（**全量列出全部主路由与二级路由**，包括在侧栏被隐藏的 `订阅`、`下载`、`日历`、`发现`、`播放历史`、`资源库`、`我的`；当前被隐藏的页面右侧标注 `SpecBadge`「已隐藏」）；
    2. **切换首页配置**（当前环境全部首页，点击即切换并导航至 `home`）；
    3. **切换观影环境**；
    4. **快捷动作**：`快捷播放本地文件 / 链接…`（打开播放输入 Dialog 调用 `playbackOpenLocal`）、`编辑当前首页`、`管理首页配置`、`导入首页配置`、`打开设置窗口`、`切换浅色/深色主题`、`切换中/英文`。

---

## 3. 13 种 `BoardWidgetStyle` 画板布局与可视化首页编辑器

### 3.1 全部 13 种 `BoardWidgetStyle` 精确视觉与交互规格

所有画板区块共用标准区块外壳 `BoardSectionShell`：
- 区块垂直间距 `32px`；区块头（可选隐藏仅 `banner` 默认无头）高 `28px`，`mb-3`，左为 `20px` 半粗标题（点击集合型标题可进集合详情）+ 可选副标签（`12px` `text-fg-subtle`），右为「查看全部 ›」ghost 按钮（有更多数据时显示）。
- **所有横向轨道（Rail）统一交互**：`scroll-snap-type: x proximity`，左右边缘按可滚动方向渲染 `24px` 渐隐 `mask-image` 与 `32px` `.rex-glass` 圆形箭头（悬停/焦点淡入 `140ms`）；垂直滚轮不劫持页面滚动，`Shift + 滚轮` 与触控板横向手势横向滚动；键盘 `←`/`→` 移动卡片焦点。
- **角标精简原则【SSOT】**：无数据时省略角标；评分、年份、季集与名次全部 `tabular-nums`；片源规格徽标不铺在首页海报上（集中在详情片源卡）。

| # | `BoardWidgetStyle` | 显示名（中 / 英） | 精确尺寸、网格公式与 `variant` | 卡片构成与交互态 | 窄屏降级（`<660px` / `660–919px`） |
|---|---|---|---|---|---|
| 1 | **`banner`** | 焦点推荐 - 横幅<br>Featured - Banner | 全栏容器内 `aspect-ratio: 2.8 / 1`（`min-height: 240px; max-height: 400px`），圆角 `20px`，`overflow: hidden`。`variant`: `single`（单焦点）/ `carousel`（默认，最多 6 帧）。 | 右侧/背景 `backdrop` 图 + 左侧渐层遮罩（保证正文 ≥ 4.5:1）；左下方放标题（`28px` 粗体，最多 2 行）、`年份 · 类型 · ★评分`、2 行简介与 primary 按钮「查看详情」。左右切换圆钮（`36px` `.rex-glass`）键盘可聚焦；底右圆点指示器；自动轮播间隔 `6500ms`，**悬停、按钮聚焦或减弱动效时暂停**。 | `<660px`：比例改 `16 / 9`，隐藏简介仅留标题/年份与「查看详情」，圆角 `14px`。 |
| 2 | **`stack`** | 堆叠列表<br>Stacked List | 可配置 `variant` 网格：`2x1`（2 列×1 行）、`2x2`（2×2，默认）、`3x2`（3×2）、`4x4`（4×4），单卡内为多张 `2:3` 竖海报小图网格拼接成一张「专题合集卡」（外框 `bg-surface border-line rounded-card p-3`），多张卡按横向轨道或自适应网格排列（桌面 `minmax(240px, 1fr)` gap `16px`）。 | 上部按 `variant` 展示 `2 / 4 / 6 / 16` 张微缩 `2:3` 海报（圆角 `6px`，间距 `4px`）；底部单行共用：**左标题 `14px` 半粗 + 右条目数胶囊**（如 `24 部` `tabular-nums`）。整卡点击打开整组列表视图；悬停描边 `--line-strong` 并微浮 `-2px`。 | `<660px`：`4x4` 内缩略格降至 `3x3`（9 张）以保持单图可读；外层网格单列或双列 `minmax(200px, 1fr)`。 |
| 3 | **`stackEditorial`** | 专题组合<br>Curated Collection | 外层网格 `repeat(auto-fill, minmax(380px, 1fr))` gap `16px`；单卡为 `2:1` 面板（`aspect-ratio: 2 / 1`，最小高 `200px`，圆角 `14px`，内边距 `10px`，`bg-surface border-line`）：CSS Grid `grid-template-columns: 1.35fr 1fr; grid-template-rows: 1fr 1fr; gap: 8px`。 | 左侧主图占 2 行（`grid-row: span 2`，配底部渐变托底 + 片名 `14px` 白字）；右侧上下两张辅图各占 1 格。**三张图各自独立点击进对应作品详情**（独立 `:focus-visible` 与 `brightness(1.05)` 悬停），卡顶/卡底专题标题栏点击进入整组集合。 | `<660px`：外层单列整宽，面板改 `aspect-ratio: 16 / 10`，左右比 `1.2fr 1fr`。 |
| 4 | **`posterCollage`** | 海报拼贴 - 超大<br>Poster Collage - Extra Large | 整栏拼贴网格：`grid-template-columns: repeat(4, minmax(0, 1fr))`，`gap: 12px`，最多展示 `16` 张 `2:3` 海报（`4×4`）；`variant`: `4x4`（默认） / `4x2`（紧凑 8 张）。 | 每格为纯净 `2:3` 圆角 `14px` 海报，图内底部轻渐变浮现单行片名 + 评分（无多余副行）；悬停以 `2px` `--accent` 描边提示可点范围（不上浮以免邻格遮挡）。区块头右侧固定保留「查看全部 ›」。 | `<660px`：严格降级为 **`3×3`**（`repeat(3, 1fr)`，最多 9 张，其余由「查看全部」进入）。`660–919px` 保持 `4×4` 或 `gap: 10px`。 |
| 5 | **`cover`** | 内容封面<br>Content Cover | 单专题/频道封面卡轨道或网格；`variant`: `portrait`（竖版 `2:3`，卡宽 `168px`）/ `wide`（宽版 `16:9`，卡宽 `280px`），间距 `16px`。 | 纯净封面图圆角 `14px` + `1px border-line`；**图外下方**显示 2 行：标题 `14px` 半粗 + 来源名 `12px` `text-fg-muted`。悬停**不上浮、不缩放**，仅提升边框至 `--line-strong` 与标题明度（切为 `text-accent`）【SSOT】。 | `<660px`：`wide` 卡宽收敛为 `min(78cqw, 260px)`，保证右侧露出下一卡。 |
| 6 | **`list`** | 排行列表<br>Rankings | 分栏排行网格：`variant`: `3x3`（3 列×3 行 = 9 条，默认）/ `4x4`（4 列×4 行 = 16 条），列间距 `20px`，行间距 `10px`。每条为 `grid-template-columns: 28px 44px 1fr`（名次 + `44×66px` 竖缩略图 + 文字区）。 | 左列名次 `16px` 粗体 `tabular-nums`（Top 3 着 `--accent`，其余 `text-fg-subtle`）；中列 `44×66px` 圆角 `6px` 海报；右列片名 `14px` 半粗（单行截断）+ 副行 `★评分 · 年份 · 类型`（`12px` `text-fg-muted` `tabular-nums`）。整行高 `74px` 圆角 `10px`，悬停 `bg-group/70`。 | `<660px`：**降级为 2 列**（`grid-template-columns: repeat(2, 1fr)`，最多 8 条）；`660–919px` 最多 2–3 列。 |
| 7 | **`listCompact`** | 排行榜 - 紧凑<br>Rankings - Compact | 单列容器（`≥920px` 可选 `variant: "1col" | "2col"`，默认 1 列卡片容器 `.rex-card divide-y divide-line`），每行严格固定高 **`56px`**，内边距 `0 16px`，网格 `36px 1fr auto`。 | 左端名次（`16px` 粗体 `tabular-nums`，Top 3 `--accent`）；中间片名（`14px` 半粗）+ 同行弱化年份（`12px` `text-fg-subtle`）；右端评分（`★ 8.6` `tabular-nums`）+ **悬停/聚焦显隐的「详情 ›」ghost 小按钮**。 | `<660px`：强制单列，隐藏同行年份，仅留名次 + 片名 + 评分。 |
| 8 | **`posterWall`** | 海报墙 - 双排<br>Poster Wall - Two Rows | **两排横向按列滚动**：`display: grid; grid-auto-flow: column; grid-template-rows: repeat(2, auto); gap: 16px;` 单卡固定宽 **`142px`**，海报尺寸严格 **`142×213px`**（`2:3`）。 | 复用 `PosterCard(width={142})`，标题（`14px` 半粗）与年份/评分（`12px`）均在图片下方。左右 `.rex-glass` 滚动箭头垂直居中于双排中线，按可滚动方向显隐【SSOT】。 | `<660px`：保持两排横向按列滚（卡宽仍 `142px`），页边距缩至 `20px`，触控/滚轮流畅横滑。 |
| 9 | **`backdropFeature`** | 横图焦点<br>Featured Backdrop | 横向大卡轨道，单卡宽 **`min(66cqw, 560px)`**，顶部为 `16:9` 横图（圆角 `14px`，`border-line`），卡间距 `16px`。 | 图下方外置文案区（上距 `10px`）：标题 `16px` 半粗 + 右侧年份/评分 `tabular-nums`；下方 2 行摘要 `14px` `text-fg-muted`。悬停边框高光 + 轻上浮 `-2px`。 | `<660px`：宽 `min(84cqw, 420px)` 保证右侧露出一截下一卡，摘要缩为 1 行。 |
| 10 | **`fullWidthBackdrop`** | 全宽横图轨道<br>Full-width Backdrops | 占整栏宽度的横向 `16:9` 轨道。卡片宽计算：桌面（`≥920px`）`calc((100cqw - 2 * pad - 32px) / 3)`（约展示 **3 张**，最小 `260px`）。 | `16:9` 剧照圆角 `14px` + 右下可选时长/集数角标（`--media-scrim`）；图下显示片名 `14px` 半粗 + 副行（年份 · 评分/来源）。 | `660–919px`：约展示 `2.2` 张；`<660px`：单卡宽 `78cqw` 保留右侧下一张露出【SSOT】。 |
| 11 | **`fullWidthPoster`** | 全宽海报轨道<br>Full-width Posters | 占整栏宽度的单排横向 `2:3` 海报轨道，复用 `Rail` + `PosterCard`，单卡宽 `148px`（`variant: "standard"` 148px / `"large"` 172px），间距 `16px`。 | 图下展示标题（`14px` 半粗）、年份、评分及可选来源名称标签（当区块混合多来源时显示来源缩写，否则省略）。支持右键菜单与悬停快播。 | `<660px`：卡宽 `136px`，页边距 `20px`，单排平滑横滑。 |
| 12 | **`fullWidthWatchProgress`** | 观看进度 - 全宽<br>Viewing Progress - Full Width | 占整栏横向轨道，复用 `Rail` + `ProgressThumbCard(width={240})`，缩略图严格 **`240×135px`**（`16:9`），间距 `16px`。 | 显示季集号、剧名/片名、左下剩余时长（`tabular-nums`）、贴底 `4px` 进度条、悬停中心 `44px` `.rex-glass` 继续播放按钮。点击图片一键续播，点击标题进详情；**右键菜单支持「从继续观看中隐藏」（乐观移除 + 撤销）**【SSOT】。 | `<660px`：卡宽 `224px`（`16:9`），保持横滚；无数据时**整块自动隐藏**。 |
| 13 | **`personRail`** | 热门人物 - 横向<br>Popular People - Horizontal | 横向轨道，单卡宽 `104px`（间距 `16px`），顶部 **`88×88px` 圆形头像**（居中，圆角 `999px`，`border border-line bg-group`）。 | 头像无图回退至双色人物剪影+姓名首字；下方居中 2 行：姓名 `14px` 半粗（单行截断）+ 代表作或身份（`12px` `text-fg-muted`，单行截断）。点击入栈 `PersonDetailPage`。 | `<660px`：单卡宽 `92px`，头像 `76px`，保留横向轨道滚动。 |

**区块 5 态统一契约**：
- **首次加载**：骨架屏严格复刻对应 `style + variant` 的真实几何形状（例如 `posterWall` 两排 `142×213` 骨架、`personRail` 一排 `88px` 圆形骨架、`listCompact` 5 条 `56px` 骨架），延迟 `150ms` 淡入。
- **单区块加载失败**：区块内渲染高 `120px` 圆角 `14px` 实色卡片（`AlertCircleIcon` + 区块标题 + 简明错误文案 + 「重试」secondary 按钮），**绝不影响同页其他区块渲染**。
- **模块缺失 / 已停用**（当首页配置引用了未安装或已停用的 RexScript 模块）：区块内渲染 warning 语气卡片，说明「模块 `{widgetId}` 未安装或已停用」，提供「前往模块管理」（已安装停用时「一键启用」）及「编辑/移除此区块」按钮。
- **空列表**：`fullWidthWatchProgress` 自动整块隐藏；其余区块在常规浏览模式下按区块属性决定隐藏或显示轻量 `88px` 空条（「暂无内容 · 刷新」），在**编辑模式下始终可见**以便操作。
- **离线缓存**：有缓存时照常展示缓存数据，区块标题旁附 `SpecBadge(tone="warning")`「缓存」。

### 3.2 多首页配置与可视化首页编辑器

**核心持久化数据结构**：

```ts
export type BoardWidgetStyle =
  | "banner" | "stack" | "stackEditorial" | "posterCollage" | "cover"
  | "list" | "listCompact" | "posterWall" | "backdropFeature"
  | "fullWidthBackdrop" | "fullWidthPoster" | "fullWidthWatchProgress" | "personRail";

export type BoardSectionSource =
  | { kind: "drivemby"; catalogId?: string; preset: "resume" | "nextUp" | "latest" | "movies" | "tvshows" | "boxsets" | "watchlist" | "favorites"; viewId?: string }
  | { kind: "rexscript"; installId: string; widgetId: string; moduleId: string; functionName: string; params: Record<string, string> }
  | { kind: "savedFilter"; filterId: string; label: string; query: SavedFilterSnapshot };

export interface BoardSectionConfig {
  sectionId: string;           // 稳定 UUID
  title: string;
  subtitle?: string;
  style: BoardWidgetStyle;
  variant?: string;            // 与 style 独立保存【SSOT】
  visible: boolean;
  maxItems?: number;
  source: BoardSectionSource;
}

export interface HomeConfig {
  id: string;
  name: string;
  origin: "local" | "subscribed";
  subscriptionUrl?: string;
  subscriptionUpdatedAt?: number;
  locked: boolean;
  sections: BoardSectionConfig[];
  updatedAt: number;
}
```

**首页顶栏与状态控制**：
- 顶栏标题处为**首页切换下拉按钮**（显示当前首页名 + `ChevronDownIcon`，多首页时直接切换，附锁定/订阅小图标）；右侧放置 `编辑首页` 按钮（secondary 小按钮，`EditIcon`）与 `管理配置` 入口。
- **首页锁定态**（全局 `interface.lockHomeBoard === true` 或 `homeConfig.locked === true`）：顶栏显示 `LockIcon` 只读徽标，隐藏「编辑首页」按钮；点击锁标弹出轻 Popover 提示原因并提供「前往外观设置解锁」或「临时解锁此首页」。
- **订阅首页转可编辑【SSOT】**：对 `origin === "subscribed"` 的首页，顶栏显示「订阅配置（只读）」胶囊与「转为可编辑」按钮；点击弹出确认 Dialog（宽 `440px`），明确说明「转为可编辑后将停止接收来自原订阅地址的自动更新」，确认后转为 `origin: "local"` 并直接进入编辑模式。

**可视化编辑器交互（草稿隔离模式）**：
1. **进入编辑态**：深拷贝当前 `HomeConfig` 为 `draftConfig`，页面滚动顶部吸顶展示 `52px` 编辑控制条（`bg-surface border-b border-accent/40`）：
   - 左侧：`正在编辑「{首页名}」`（点击可内联重命名）+ 未保存圆点提示；
   - 右侧：`+ 添加区块`（primary sm） · `恢复原状`（ghost sm，有改动时启用，还原至编辑前快照） · `取消`（ghost sm，有未保存改动时弹轻确认「放弃修改？」） · `完成`（primary sm，原子提交 `draftConfig` 并退出编辑态）。
2. **画板内实时编辑包裹层**：每个区块包裹虚线描边框（悬停/选中切 `2px solid var(--accent)`），区块顶部显示编辑操作栏：
   - `DragHandle`（支持拖拽排序与键盘 `Space + ↑/↓`）
   - 内联标题输入 + 数据源徽标（`Drivemby` / `RexScript` / `已保存筛选`）
   - **样式与变体选择器**：点击按钮弹出 `.rex-glass` `StylePickerPopover`（宽 `440px`），上部 `3` 列展示全部 13 种样式的原创新线稿缩略图与名称，下部根据选中样式动态展示可用 `variant` 胶囊（如 `stack` 的 `2×1 / 2×2 / 3×2 / 4×4`、`cover` 的 `竖版 2:3 / 宽版 16:9`、`list` 的 `3×3 / 4×4`）。**切换瞬间在画板内即时预览真实渲染效果**。
   - 显隐 `Switch`（关闭后该区块折叠为高 `48px` 半透明单行条，保持可拖拽与随时重新开启）。
   - 更多菜单：`配置数据源参数…` / `复制此区块` / **`复制到其他首页…`**（弹出环境内其他本地首页列表，点击立即追加副本并 Toast 反馈）/ `删除区块`。
3. **添加区块 Dialog（宽 `640px`，三 Tab `SegmentedControl`）**：
   - **Tab 1 · Drivemby 媒体库**：预设磁贴（继续观看、下一集、最新入库、电影库、剧集库、合集、待看、收藏），选中自动推荐默认 `style`（如继续观看 → `fullWidthWatchProgress`，最新入库 → `posterWall`）。
   - **Tab 2 · RexScript 模块**：左侧模块列表（仅显示已启用且含列表入口的模块），右侧入口函数卡片；选中入口后按 `ParamItemDto`（支持 `enumeration`、`input`、`belongTo` 条件联动）渲染参数表单 + 样式下拉。
   - **Tab 3 · 已保存筛选**：列出搜索页保存的筛选方案，一键添加。
4. **管理配置 Dialog（宽 `600px`）与导入/导出 JSON**：
   - 列表展示当前环境全部 `HomeConfig`：支持 `DragHandle` 排切换顺序、新建空白/默认模板首页、重命名、复制、锁定切换、**导出 JSON**（下载规范化 `.rex-home.json`，剔除敏感凭据）、删除（最后一个首页禁止删除）。
   - **导入配置 Dialog（宽 `520px`）**：双 Tab「本地 JSON 文件」/「远程订阅 URL」；解析校验版本号与 `sections[]` 结构；若引用了未安装的 `widgetId`，以 warning 清单列出缺失模块，允许用户选择「仍导入（缺失区块显示占位引导）」；JSON 非法时给出具体字段校验错误，不污染现有配置。

---

## 4. 发现页（Discover）与模块浏览（Module Browser）

### 4.1 发现页（`DiscoverPage`）

- **顶栏**：标题「发现」，右侧按钮：`模块浏览`（secondary sm，入栈 `moduleBrowser`）、`管理模块`（ghost sm，打开设置窗口直达 `modules`）、`刷新`（IconButton 32）。
- **页面结构**（垂直间距 `32px`）：
  1. **分类导航条**：横向可滚 `Chip` 胶囊（`精选`、`电影`、`剧集`、`动漫`、`趋势榜单`、`AI 发现`），选中切换下方聚焦视图。
  2. **趋势精选区**：优先使用已启用的 `rex.tmdb`（`trending` / `nowPlaying`）或 `rex.bangumi`（`trending`），以 `banner` 或 `backdropFeature` 呈现；右上角提供「+ 添加到首页」快捷图标按钮。
  3. **官方与推荐模块卡片轨**：展示 4 个官方随包/契约模块（`rex.tmdb`、`rex.bangumi`、`rex.danmu`、`rex.nlsearch`）及用户已安装模块摘要卡（宽 `260px` 横向轨道，显示图标、名称、版本、能力胶囊、启用态），点击入栈 `ModuleDetailPage`。
  4. **按能力自动聚合的发现频道轨**：遍历已启用模块中具备列表能力的代表性入口（如 TMDB 热门电影/区域剧集、Bangumi 每日放送/本季新番），每条轨道右侧均提供「查看全部」与「添加到首页」动作。
- **无模块 / 未配置 TMDB Key 降级**：若 TMDB 模块已安装但未配置 TMDB Key，顶部插入 info/warning `InlineBanner`（「配置 TMDB API Key 后即可解锁发现榜单」+「去配置」按钮直达设置 `modules`）；若零模块安装，展示 `EmptyState` 引导前往模块浏览或导入模块。

### 4.2 模块浏览（`ModuleBrowserPage`）与模块详情（`ModuleDetailPage`）

- **路由扩展**：`{ name: "moduleBrowser" }`、`{ name: "moduleDetail"; installId?: string; widgetId: string }`。
- **模块浏览工具栏**（Sticky，行 1 + 行 2）：
  - 行 1：`SearchField`（宽 `min(100%, 340px)`，实时过滤名称/`widgetId`/描述/作者）+ 来源筛选 `SegmentedControl`（`全部` / `官方内置` / `远程源` / `本地脚本`）+ 右侧 primary sm 按钮 `+ 导入模块`（打开设置 `modules` 导入区或复用导入 Dialog）。
  - 行 2：能力筛选 `Chip` 组（`全部能力`、`列表`、`搜索`、`详情`、`片源`、`字幕`、`弹幕`、`AI 搜索`）+ 计数 `tabular-nums`。
- **模块卡片网格**：`repeat(auto-fill, minmax(280px, 1fr))`，gap `16px`，`.rex-card p-4`：
  - 顶行：`40×40` 圆角 `10px` 图标（加载失败回退原创 `PuzzleIcon` 色块）+ 标题 `14px` 半粗 + `v{version}` `SpecBadge` + 右侧状态胶囊（`已启用` success / `已停用` muted / `可更新` accent）。
  - 中部：2 行截断描述 `12px` `text-fg-muted`。
  - 底行：作者名 + 能力 `SpecBadge` 列表（最多 4 枚，超出 `+N`）+ 入口数量（`{n} 个入口` `tabular-nums`）。
- **模块详情页（`ModuleDetailPage`）**：
  - **顶部信息卡**：`56×56` 图标、名称 `28px` 粗体、元信息行（`{widgetId} · v{version} · 引擎 ≥ {requiredVersion} · 作者 {author}` + 可选站点外链）、右侧操作组（`Switch` 启停、`配置全局参数`、`更新`、`回滚`、`卸载`）。
  - **全局参数摘要卡**（仅 `globalParams.length > 0` 显示）：展示已配置/敏感项状态，一键打开参数编辑弹窗（完整保留 `belongTo` 依赖与敏感项掩码）。
  - **入口函数清单**（分「列表入口」「搜索入口」「功能能力」三组卡片）：
    - 每张入口卡展示：入口标题 `14px` 半粗、`functionName`（`font-mono`）、`cacheDuration` 胶囊；
    - 参数表格（参数名、类型、默认值、枚举选项预览、`belongTo` 条件说明）；
    - 操作按钮：**「添加到首页」**（仅列表入口可用；弹出精简 Dialog：选目标首页 + 配置该入口参数 + 选 `BoardWidgetStyle` 与 `variant`，确认后写入首页并 Toast 附「前往查看」按钮）+ **「预览数据」**（调用 `rexscript_list` 现场展开前 12 条结果海报预览或原始错误提示）。

---

## 5. 统一搜索页（Search）与自然语言 AI 搜索

### 5.1 搜索栏、模式切换与键盘/IME 规则【SSOT】

```text
                ┌────────────────────────────────────────────────────┐
                │          [ 标准搜索  |  ✦ AI 搜索 ]                 │ ← SegmentedControl sm
                │ ┌────────────────────────────────────────────────┐ │
                │ │ 🔍 搜索影片、剧集、人物或标签…           [×] [搜索]│ │ ← 高 40px，宽 min(100%, 640px)
                │ └────────────────────────────────────────────────┘ │
                │ [来源：全部 (4) ▾]   [筛选 ▾]   [保存筛选为首页模块] │ ← 控制行
                └────────────────────────────────────────────────────┘
```

- **搜索框**：高度严格 **`40px`**，宽度 **`min(100%, 640px)`**，居中；圆角 `10px`，`bg-surface border-line`，聚焦 `border-accent` + `0 0 0 3px var(--accent-soft)`。
- **IME 与键盘铁律**：
  1. 绑定 `onCompositionStart` / `onCompositionEnd` 并双重检查 `e.nativeEvent.isComposing || e.keyCode === 229`：**中文/日文输入法组合期间按 `Enter` 绝不触发搜索提交或选择建议项**。
  2. `Esc` 分层响应：① 若建议下拉/来源弹层/筛选抽屉打开 → 先关闭最上层弹层；② 弹层均关闭且有输入 → 清空输入回归空查询态；③ 输入为空 → 失焦。
  3. 建议/历史弹层打开时，`↑`/`↓` 移动高亮项（`aria-activedescendant`），`Enter` 填入并提交；标准模式输入停顿 `300ms` 拉取轻量联想（可关闭），回车立即执行全源提交；AI 模式**仅单次显式提交**（`Enter` 或点「发送」按钮，不做输入防抖自动请求）。

### 5.2 空查询态（Zero-Query View）

输入为空且无已提交筛选时展示三块内容（最大宽 `1120px` 居中）：
1. **搜索历史**：胶囊列表（最多 20 条，持久 `localStorage["rex.search.history"]`），单颗胶囊点击即搜，右侧 `×` 按钮单项删除；区块头右侧「清空历史」（即时清空 + 4s 撤销 Toast）。
2. **最近打开**：最多 10 条最近访问的影视/人物紧凑横向卡（`112×168` 小海报或 `64px` 人物圆像），点击直达详情，右键可单条移除。
3. **热门与趋势**：标题栏带 `SegmentedControl(size="sm")`「本日 / 本周」切换，拉取已启用的趋势模块（`rex.tmdb` `trending` 或 Drivemby 最新入库回退），展示 12–18 张标准 `PosterCard`。

### 5.3 多来源分组选择器与竞态取消【SSOT】

- 点击「来源」按钮弹出 `.rex-glass` 多选 Popover（宽 `320px`，最大高 `360px`）：
  - 顶部操作栏：`全选` / `取消全选` 两个 ghost 小按钮 + 已选计数 `tabular-nums`。
  - **三分组结构**：
    1. **内置来源**（本地/聚合发现）
    2. **媒体库**（已连接 Drivemby 账号，离线或过期时标注状态胶囊）
    3. **RexScript 脚本**（全部已启用且声明 `search` 入口的模块）
  - 取消全选后尝试提交，展示行内 warning 提示「请至少选择 1 个搜索来源」并聚焦来源按钮。
- **前序查询取消契约**：每次提交或切换来源/搜索模式时，递增 `queryTokenRef.current` 并中止挂起的 `AbortController`；异步返回时若 `token !== queryTokenRef.current` 立即丢弃结果与错误，彻底杜绝旧来源慢响应覆盖新结果。

### 5.4 高级筛选条/抽屉、草稿隔离与「保存筛选为首页模块」【SSOT】

- **响应式布局**：`@min-[660px]/main` 展开紧凑筛选行（类型、年份、地区、排序下拉 + 「更多筛选」Popover + 「重置」）；`<660px` 收拢为单按钮「筛选 (`N`)」点击弹出右侧/底部抽屉。
- **完整筛选维度**（按所选来源能力开放，不支持项显示为禁用并带 Tooltip 说明）：
  - `类型`（全部 / 电影 / 剧集） · `年份`（快捷段 + 自定义范围） · `地区` · `语言` · `分类（多选）` · `平台 / 公司` · `排序`（热度 / 评分 / 票数 / 发行日 / 票房[仅电影]） · `关键词 / 自定义 ID`（如 `tmdb:603`）。
- **草稿隔离**：面板内改动仅更新 `draftFilters`；底部固定三按钮：**`重置`**（恢复默认草稿）、**`取消`**（丢弃草稿关闭面板）、**`应用`**（提交 `committedFilters` 并触发查询）。
- **保存筛选为首页模块**：有活跃筛选条件时，右侧显现「保存为首页模块」按钮；点击打开精简 Dialog（区块名称 + 目标首页 `Select` + 画板样式 `Select` 默认 `fullWidthPoster`），保存后写入对应首页配置（`source.kind = "savedFilter"`）。

### 5.5 搜索结果展示与自然语言 AI 搜索模式

- **标准结果呈现**：
  - 结果页顶行显示结果汇总与视图切换（`按来源分组` | `按类型分组：影片 / 剧集 / 人物`）。
  - 影片/剧集以 `PosterCard` 呈现（分组预览模式每组最多 12 张并带「查看全部 ›」展开全量分页）；人物以 `88px` 圆形头像卡 + 姓名 + 代表作呈现（点击进 `PersonDetailPage`）。
  - 单来源失败仅在该来源分组内显示局部重试条，不阻断其他已成功来源。
- **AI 搜索模式（兼容 `rex.nlsearch`）**：
  - 检测已启用模块中 `widgetId === "rex.nlsearch"`（或 `capabilities` 含 `nlsearch`）的模块。
  - **可用态**：
    - 空查询时展示 6 条可点击**示例提示词胶囊卡**（如「类似《银翼杀手 2049》的赛博朋克科幻片」「豆瓣 8.5 分以上的悬疑迷你剧」「轻松下饭的日本日常番」），点击即填入并执行单次 `rexscript_search` 调用（透传 `keyword / language / userId`）。
    - 查询中展示单行分析进度条与「取消」按钮；返回条目复用标准海报网格渲染，卡片底部可附加 1 行 AI 推荐理由摘要（取 `item.description`）。
  - **缺失 / 停用 / 服务不可用降级**：
    - 未安装或已停用 `rex.nlsearch` 时，展示清晰引导卡（说明 AI 搜索依赖官方 `rex.nlsearch` 模块，提供「前往模块管理启用/导入」与「切回标准搜索」双按钮）。
    - 调用报错（网络或服务端返回「AI 搜索服务暂时不可用」）时，展示 `InlineBanner(tone="warning")` + 「重试」 + 「使用相同描述尝试标准搜索」。

---

## 6. 影视详情页补齐与人物详情页（`PersonDetailPage`）

### 6.1 `MediaDetailPage` 增量补齐（延续 [MediaDetailPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/MediaDetailPage.tsx)）

保留既有 5 层 Hero 动态取色、`clamp(300px, 43cqw, 520px)`、自适应对比度遮罩、滚动实色顶栏、播放拆分主按钮、片源卡、`shareMissing` 引导、待看票根与分季分集，按以下顺序补齐：

1. **多来源评分条**（Hero 元数据行下方，紧邻简介上方）：
   - 仅渲染有有效数值（`> 0`）的评分来源，单枚评分项高 `26px`、圆角 `8px`、`bg-group/85 border border-line px-2.5`，内含简明来源缩写（`TMDB`、`IMDb`、`豆瓣`、`Bangumi`、`评分`）+ `StarFillIcon 11px` + `tabular-nums` 一位小数分值（如 `8.6`）；**无数据时整条省略**。
2. **简介两行展开（溢出精准检测）**：
   - 使用 `ResizeObserver` 比较 `el.scrollHeight > el.clientHeight + 1` 判断是否需要「展开 / 收起」按钮（替换原先 `length > 110` 估算），避免短文本误显或长英文漏显。
3. **操作行补齐「订阅」与「剧集提醒」**：
   - 紧接 `播放拆分主按钮`、`待看`、`收藏`、`已看` 之后（仅剧集/番剧或模块条目适用时渲染）：
     - **订阅按钮**：`IconButton(size="lg", variant="surface")`（`RssIcon` / `BellIcon`），已订阅时 `active` 高亮 `--accent`，点击切换订阅状态（写入本地订阅列表并按配置同步自建服务，附 Toast + 撤销）。
     - **剧集提醒按钮**：仅连载中/存在未播出集的剧集显示；点击弹出轻量 `.rex-glass` Popover（宽 `260px`），含「开启此剧开播提醒」`Switch`、提醒时机 `Select`（继承全局默认 / 播出当天 / 提前 1 小时）与「入库时提醒」`Switch`。
4. **演职员横向轨（Cast & Crew）**：
   - 位于分集区块（剧集）或片源卡（电影）下方，`mt-8`；复用 `personRail`（`88px` 圆形头像，最多展示 24 位，导演/主创优先在前）。点击任意头像入栈 `PersonDetailPage`。无演职员数据时整块省略。
5. **预告与特辑区块（Trailers & Extras）**：
   - 仅当 `trailers / remoteTrailers` 非空时渲染；横向 `Rail`，单卡宽 `240px`，`16:9` 缩略图圆角 `14px`，中心常驻/悬停 `36px` `.rex-glass` 播放圆钮，右下角标（`预告片` / `特辑` + 时长 `tabular-nums`），图下显示单行标题；点击直播预告流。
6. **所属合集条**（可选，当条目属于 BoxSet 时显示紧凑单行卡片，点击入栈合集子视图）。
7. **相关推荐 & 相似作品**：
   - 复用 `fullWidthPoster` 轨道（`142×213px`），顺序为「相关推荐」（若有）→「相似作品」（Drivemby `GET /Items/{id}/Similar` 或模块 `relatedItems`）；数据为空时各自省略。

### 6.2 独立人物详情页（`PersonDetailPage`）

- **路由入栈**：`{ name: "person"; personId: string; name: string; catalogId?: string; installId?: string; roleHint?: string; avatarUrl?: string }`。
- **页面结构**（最大宽 `1280px` 居中，垂直间距 `32px`）：
  1. **人物头部区**：
     - `@min-[660px]/main`：`grid-cols-[136px_1fr] gap-6 items-start`；`<660px`：纵向居中堆叠（头像 `104px`）。
     - 圆形头像（`border-2 border-line bg-group`，无图回退原创人物剪影 + 首字母双色圆）；
     - 姓名 `28px` 粗体 + 别名/原名 `14px` `text-fg-muted`；
     - 身份胶囊（如 `演员`、`导演`、`编剧`）+ 出生日期/出生地（有数据时显示，`tabular-nums`）；
     - 人物传记（默认 `line-clamp-3`，溢出时提供「展开 / 收起」）。
  2. **代表作轨道（Known For）**：最多 8 部高分/高热度作品，`Rail` + `PosterCard(width={142})`，副行显示年份与角色；无数据时省略。
  3. **参演作品网格（Filmography）**：
     - 顶部工具栏：`SegmentedControl`（`全部` / `电影` / `剧集`）+ 职位 `Chip`（全部 / 演员 / 导演与幕后）+ 排序下拉（年份降序 / 评分 / 片名）+ 作品总数 `tabular-nums`；
     - 标准海报网格 `repeat(auto-fill, minmax(148px, 1fr))` gap `16px`，卡片副行展示 `{年份} · {角色}`。
  4. **数据源边界回退**：Drivemby 公开契约无独立人物传记端点（见 `01-drivemby-and-sources.md` §3.1），前端优先聚合已连接片库内含该人物的全部条目，并在已配置 TMDB 桥时异步补全高清头像、传记与代表作；若均无外部传记则静默省略传记区，仅展示片库内关联作品。

---

## 7. 追剧 6 子页完整形态（及播放历史）

严格遵循 `03-ui-ux-and-player.md` §1 追剧分区 6 子页顺序：`Watching` → `Calendar` → `WatchList` → `Favorites` → `Subscription` → `Download`（外加由 `Watching` 顶栏和 `MyPage` 入栈的 `History`）。

| 子页 | 路由 ID | Phase 4 交付范围与视觉规格 |
|---|---|---|
| **在看** | `watching` | 延续 Phase 1 既有双区布局（继续观看 `240×135` 网格 + 下一集 + 顶栏「播放历史」入口与刷新）；替换全部图标至自有 SVG。 |
| **待看** | `watchlist` | 延续 Phase 1 海报墙 + `SegmentedControl` 类型筛选 + 排序 + 乐观移除与撤销。 |
| **收藏** | `favorites` | 同上。 |
| **历史** | `history` | 延续 Phase 1 吸顶日期分组时间线 + `112×63` 缩略图 + 4s 延迟提交删除 + 4 档范围清空弹窗。 |
| **日历** | `calendar` | **Phase 4 完整实现**（详见 §7.1）。 |
| **订阅** | `subscription` | **Phase 4 完整实现**（详见 §7.2，默认按条件自动隐藏）。 |
| **下载** | `download` | **Phase 4 完整实现**（详见 §7.3，默认按条件自动隐藏）。 |

### 7.1 `CalendarPage`（播出日历 + 手绘风日期下划线 SVG）

- **顶部控制行**（高 `56px`，支持 `<660px` 自动换行）：
  - 左：页标题 `28px` 粗体 + 视图切换 `SegmentedControl(size="sm")`（`周视图` | `日程列表`）；
  - 中：周步进器（`‹` IconButton + 日期区间文案如 `12月1日 – 12月7日` `tabular-nums` + `今天` ghost sm + `›` IconButton）；
  - 右：来源筛选 `Chip`（`全部` / `追更与待看` / `番剧表`）+ 刷新按钮。
- **7 日历头条**（`grid-cols-7 gap-2`，`<660px` 横向可滚每格最小宽 `56px`）：
  - 每格高 `68px`，圆角 `14px`，垂直居中展示：星期简写（`12px` `text-fg-subtle`）、日期数字（`20px` 半粗 `tabular-nums`）、底部更新指示小圆点（最多 3 颗 `4px` 圆点，`bg-accent`）。
  - **原创手绘风日期高亮下划线 SVG（`DayUnderline`）**：位于「今天」与选中日期数字正下方（`44×8px`），原创非对称轻弧手绘笔触：
    ```html
    <svg width="44" height="8" viewBox="0 0 44 8" fill="none" aria-hidden="true">
      <path d="M3 5.8C12.5 2.4 28.5 1.8 41 4.6" stroke="var(--accent)" stroke-width="2.4" stroke-linecap="round" />
    </svg>
    ```
    切换选中日期时通过 `stroke-dasharray / stroke-dashoffset` 执行 `180ms var(--ease-standard)` 描边动画（减弱动效时直接显示）。
- **日程内容区**：
  - **日程列表模式**按日分组（今天带 `--accent-soft` 胶囊）；**周视图模式**高亮展示所选日全部更新并在下方顺序展示本周剩余日。
  - **单条日程卡**（高 `84px`，`.rex-card px-3 py-2.5`，网格 `112px 1fr auto` gap `16px`）：
    - 左：`112×63` `16:9` 剧照/封面（无剧照回退剧集 Backdrop + 集号）；
    - 中：剧名 `14px` 半粗 + 集号与集名 `S2 · E8 · {title}`（`12px` `text-fg-muted` `tabular-nums`）+ 播出时间/状态胶囊（如 `22:00 播出` / `已更新` success / `预告`）；
    - 右：提醒开关 `IconButton(size="sm")`（`BellIcon` / `BellFillIcon text-accent`）+ `ChevronRightIcon`；整卡点击入栈对应剧集详情（自动定位当前季）。
- **数据来源与空态**：聚合 Drivemby 追剧/待看中的剧集未来集 `premiereDate`、本地订阅剧集与已启用 `rex.bangumi` (`dailySchedule`)；全周无日程时展示原创日历线稿 `EmptyState`（含「切换到本周全部番剧」或「前往发现页」按钮）。

### 7.2 `SubscriptionPage`（订阅管理）

- **顶栏**：标题「订阅」，右侧 `刷新全部`（显示上次刷新时间 `tabular-nums`）+ `配置自建服务`（打开设置窗口直达 `self-hosted-subscriptions`）。
- **自建服务状态概览卡**：
  - 已配置自建服务时：`.rex-card p-4`，展示服务名与域名（`font-mono`）、`StatusPill`（已连接/未验证/离线）、已同步条数、上次同步时间、右侧 `立即同步` 与 `管理服务` 按钮；
  - 未配置自建服务时：可关闭的轻量 `InlineBanner(tone="info")`（说明可仅管理本地追更订阅，或在设置中绑定自建订阅服务）。
- **列表与交互**：
  - 筛选栏：`SegmentedControl`（`全部` / `连载中` / `已完结`）+ `SearchField`（宽 `220px`）+ 总数 `tabular-nums`。
  - 订阅行/卡片网格（`repeat(auto-fill, minmax(320px, 1fr))` gap `16px`）：`56×84` 竖海报 + 剧名 `14px` 半粗 + 来源胶囊（本地订阅 / 自建服务名）+ 进度摘要（`已更新至 S2E8` `tabular-nums`）+ 下次播出日 + 右侧操作（提醒 `Bell` 开关、刷新单条、取消订阅 `Trash` 带 4s 撤销 Toast）。
- **空态**：原创订阅线稿 `EmptyState` + 「前往发现页」「配置自建服务」双按钮。

### 7.3 `DownloadPage`（下载队列与离线记录）

- **顶栏**：标题「下载」，右侧显示磁盘占用摘要（`已用 {used} · 剩余 {free}` `tabular-nums`）+ 批量操作（`全部暂停` / `清理已完成`，无任务时禁用）。
- **分栏**：`SegmentedControl`（`进行中 (N)` | `已完成 (M)`）。
- **任务行规格**（高 `76px`，`.rex-card px-3.5 py-2.5`，网格 `112px 1fr auto`）：
  - 左：`112×63` 缩略图；
  - 中：标题 `14px` 半粗 + 来源与文件规格 `12px` `text-fg-muted` + `ProgressBar(height=4)` + 右对齐进度文本（`62% · 1.4 GB / 2.3 GB · 12.8 MB/s` `tabular-nums`）；
  - 右：状态胶囊 + 暂停/继续、失败重试、已完成项支持「直接播放」「在资源管理器中显示」、删除任务（二次确认弹窗勾选「同时删除本地缓存文件」）。
- **平台与阶段诚实边界**：当前阶段云盘/SMB 优先流式直播，离线下载引擎尚未启用时，页面完整保留筛选与空态外壳，并在空态 `EmptyState` 明确说明「暂无离线下载记录；在线片源支持直接硬解流式播放，离线任务接入后将在此统一管理」，提供「浏览资源库」与「存储与缓存设置」入口。

---

## 8. 资源库、原始文件视图与「我的」页

### 8.1 资源库页（`LibrariesPage`）Phase 4 增量升级

在 [LibrariesPage.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/main/LibrariesPage.tsx) 基础上补齐 4 项能力：

1. **来源分组与卡片拖排**：
   - 顶栏右侧「+ 添加」左侧补回 **`调整顺序`** ghost 小按钮；进入排序模式后：
     - 每个来源分组头左侧显示 `DragHandle`（可拖拽或键盘重排「Drivemby」「本机 SMB 共享」「本地文件夹」三组的展示顺序）；
     - 组内多张 SMB/本地卡片左上角显示 `DragHandle` 支持组内排序；
     - 顶栏切换为 `恢复默认` + `完成`，顺序持久化至 `localStorage["rex.libraries.order"]`。
2. **Drivemby 状态概览卡增强**：
   - 在媒体库磁贴与云盘来源行之间预留结构化状态条，完整映射 `03-ui-ux-and-player.md` §3 的状态集合（`未连接 / 检查中 / 需绑定邮箱 / 开通中 / 添加库 / 同步中 / 已同步 / 失败`）；
   - 当存在 Agent/服务端同步元数据时展示 5 项指标条（文件夹数、视频数、已识别、待识别、未匹配，全部 `tabular-nums`）与「最后同步时间」；
   - 当前 Phase 2 Agent 暂缓状态下，仅展示已拉取的真实连接状态、媒体库统计与云盘来源，不渲染虚假同步进度，并在需要管理刮削目录时给出「在 Drivemby 控制台管理刮削 ↗」。
3. **SMB 卡片直通原始文件**：`SmbShareCard` 操作行新增 **`浏览文件`**（secondary sm，点击入栈 `RawFilesPage(sourceKind="smb")`），位于「测试连接」之前。
4. **本地文件夹分组与入口**：顶栏「+ 添加」下拉新增 `添加本地文件夹`（弹出系统目录选择器），落地「本地文件夹」可折叠分组，每卡展示目录名、完整本地路径（`font-mono`）、操作按钮（`浏览文件`、`打开资源管理器`、`移除`）。

### 8.2 `RawFilesPage`（原始文件浏览视图）

- **路由入栈**：`{ name: "rawFiles"; rootKind: "smb_share" | "local_folder"; rootId: string; sourceName: string; relSegments: string[] }`（**安全边界 P4-B4**：前端仅持有受控 `rootId` 与相对段数组 `relSegments`，绝不传递或拼接任意操作系统绝对路径/UNC）。
- **Sticky 工具区**（两行，滚过 `4px` 显底部 `--line`）：
  - **行 1 · 面包屑栏（`44px`）**：来源徽记（`SourceMonogram` / `FolderIcon`）+ 来源根名 + `relSegments` 逐级目录按钮（中间用 `ChevronRightIcon 12px` 分隔；超过 4 层自动折叠中间层为 `…` 菜单按钮）；右侧 `CopyIcon` 复制当前展示的相对路径（不泄露宿主绝对磁盘路径）。
  - **行 2 · 视图/排序/搜索栏（`48px`）**：
    - 左：`SegmentedControl(size="sm")`（`列表` `LayoutListIcon` | `缩略图` `LayoutGridIcon`）+ 排序字段 `Select(size="sm")`（`名称` / `修改时间` / `大小`）+ 升降序切换 `IconButton(size="sm")`（`SortIcon` + 方向箭头提示）；
    - 右：当前目录实时过滤 `SearchField(height=36)`（宽 `220px`，`<660px` 占满换行）+ `RefreshIcon` + 条目统计（`{dirs} 个文件夹 · {files} 个文件` `tabular-nums`）。
- **列表视图（List）**：
  - 表头 `32px`（`12px` `text-fg-subtle`，点击列头直接切排序与升降序），列布局 `minmax(200px, 1fr) 88px 104px 152px`（`<660px` 简化为 `1fr 84px`，仅保留名称与大小）。
  - 行高 `44px`，文件夹固定置顶；左侧 `20px` 原创文件类型 SVG 图标（视频着 `--accent`），右侧悬停对 `playable === true` 的视频文件显现「播放」`PlayFillIcon` 圆钮。
- **缩略图视图（Grid）**：
  - `repeat(auto-fill, minmax(156px, 1fr))` gap `16px`；卡片内含 `16:9` 图标/预览画框（`bg-group`，居中 `32px` 文件类型图标，右下角显示扩展名胶囊如 `MKV` / `MP4` / `ASS`），下方 2 行文件名与大小/修改时间 `tabular-nums`。
- **交互规则**：
  - 单击/回车文件夹 → 追加段名至 `relSegments` 调用 `raw_files_list`（压入导航栈，返回恢复滚动与焦点）；
  - 单击/回车**可播视频文件**（由后端 `playable === true` 白名单判定，显式拒绝 `.m3u/.m3u8/.edl/.strm/.lnk/.exe`）→ 调用 `playback_start_raw_file({ rootKind, rootId, relSegments })` 直播（SMB 走 `127.0.0.1` 回环代理，本地目录走 `MediaOrigin::LocalFolder` 受控播放），行/卡上显示短暂加载圈；
  - 右键菜单：播放（可播视频）/ 打开（文件夹）/ 复制相对路径。
- **状态覆盖**：加载骨架、**空目录态**（原创空文件夹插画 + 「此文件夹为空」+ 「返回上级 / 刷新」）、目录内搜索无结果态、SMB 离线/权限错误态（带「编辑共享凭据 / 重试」）。

### 8.3 `MyPage`（「我的」页）

彻底替换 [MainWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/MainWindow.tsx#L238-L279) 中的 Phase 1 占位块，内容最大宽度 `1080px` 居中，垂直间距 `28px`：

1. **账号与观影环境概览卡**（`.rex-card rounded-panel p-6`，叠加轻度 `radial-gradient` 氛围，非毛玻璃）：
   - 左：`64×64` `EnvironmentAvatar`（带微交互铅笔角标，点击直接打开编辑环境弹窗）+ 环境名 `20px` 粗体 + 副行（已连 Drivemby 时显示 `邮箱 · 线路主机` + `StatusPill`；未连接时显示「未连接片库」）+ PRO 状态微胶囊；
   - 右：`切换环境`（secondary sm）、`管理资源库`（secondary sm）、`设置`（ghost sm）。
2. **观影数据统计卡组**：`grid-cols-2 @min-[920px]/main:grid-cols-4 gap-4`，每卡 `.rex-card p-4 cursor-pointer`（悬停边框高光）：
   - `在看`（`Resume` + `NextUp` 计数，点击 → `watching`）
   - `待看`（`Watchlist` 总数，点击 → `watchlist`）
   - `收藏`（`Favorites` 总数，点击 → `favorites`）
   - `模块与缓存`（`{enabled} 个已启用模块` + 副行缓存体积，点击 → 设置 `cache`）
   - 数值均用 `28px` 粗体 `tabular-nums`；未连接片库时显示 `—`。
3. **最近观看区块**：展示最近 6 条播放记录（复用 `HistoryPage` 紧凑行样式，高 `64px`），区块头右侧「查看全部 ›」入栈 `HistoryPage`；无记录时显示精简提示条。
4. **快捷入口网格**：`repeat(auto-fill, minmax(220px, 1fr))` gap `12px`，磁贴高 `64px` 圆角 `14px` `bg-surface border-line`：直达 `播放历史`、`我的收藏`、`待看清单`、`播出日历`、`资源库管理`、`存储与缓存管理（设置 › cache）`、`外观与侧栏设置（设置 › interface）`、`应用设置（设置窗口）`。

---

## 9. 6 分组 18 设置页全量界面规格

### 9.1 设置窗口外壳与导航持久化

- **窗口几何**：独立单例窗口 `1000×720`（最小 `760×540`），实色左栏 `228px`（`bg-surface border-r border-line`），顶栏 `52px`（含前进/后退按钮、`分组 / 页面` 面包屑、同步状态徽标）。
- **导航栈持久化**：
  - 将 `{ history: SettingsPaneId[]; index: number }` 实时写入 `localStorage["rex.settings.navStack"]`；关闭后重新打开设置窗口自动恢复上次浏览页面与前进/后退栈。
  - 支持主窗口带目标面板打开（如 `openSettingsWindow("modules" | "cache" | "interface" | "self-hosted-subscriptions" | "episode-reminders")`），自动压入栈顶。
  - 键盘 `Alt+←` / `Alt+→` 与鼠标侧键 `XButton1/2` 驱动设置窗口历史前进/后退。
- **统一设置行规约**：
  - 内容区最大宽 `680px` 居中（`modules` 放宽至 `760px`）；页头 `28px` 粗体 + `14px` `text-fg-muted` 描述；
  - 卡片使用 `.rex-card divide-y divide-line`，设置行 `px-4 py-3.5 min-h-[54px] flex items-center justify-between gap-4`，标题 `14px` 中粗、副说明 `12px` `text-fg-muted`；
  - 所有键值写入走乐观并发 `settings_set`（`storage.conflict` 时自动重载并弹出 warning Toast）。

### 9.2 全部 6 分组 18 页面明细规格

> 下表中的「关联设置键」严格对齐 [phase4-arch-review.md §2](file:///C:/Users/zewen/repos/rex-windows/docs/reviews/phase4-arch-review.md) 白名单（标 `★` 为 Phase 1 既有键）；所有敏感凭据（API Key / 代理密码 / Trakt Token / 自建服务凭据 / 授权密钥）严格走 `service_configs` + `SecretStore`，**零明文进 `app_settings`**。

| # | 分组 / 页面 ID | 页面标题（中 / 英） | 分区卡片与控件清单 | 默认值 / 关联键与平台边界说明 |
|---|---|---|---|---|
| **1** | 无标题首组<br>`rex-pro` | **Rex PRO**<br>Rex PRO | ① 方案状态卡（当前状态胶囊 + 权益摘要）；② 能力矩阵表（硬解 HDR/DV 色调映射、RexScript v0.0.6、13 种画板、多观影环境、弹幕/双字幕）；③ 页脚跳转 `pro-licensing`。 | 键：`pro.bannerDismissed` (`false`)。Windows 独立构建默认「桌面完整体验态」；不弹虚假 Apple IAP 付费墙，诚实展示本地已开放能力。 |
| **2** | 无标题首组<br>`cache` | **存储与缓存**<br>Cache | ① 总占用分段进度条 + 数据目录路径（`font-mono`）+ `自动清理过期缓存` `Switch`；② 5 项分类存储行（图片缓存 + 上限 `Select` / 视频播放缓存 + 上限 `Select` / 离线下载数据 / AI 语音模型 / 元数据与脚本缓存 + 独立 `Widget.sharedCache` 清理选项），每项带体积 `tabular-nums` 与独立 `清理` 按钮；③ `一键清理全部安全缓存`（danger + 确认 Dialog）。 | 键：`cache.imageMaxSizeMb` (`1024`)、`cache.videoCacheMaxSizeMb` (`2048`)、`cache.autoCleanExpired` (`true`)；调用 `cache_get_stats` / `cache_clear_category`，严守 P4-B8 禁区（不清除 `Widget.storage`、插件文件、头像与登录凭据）。 |
| **3** | 无标题首组<br>`icloud` | **iCloud**<br>iCloud | ① 顶部 `InlineBanner(info)` 平台边界说明；② iCloud 自动同步 `Switch`（禁用态 + 原因）；③ **本地快照备份与恢复卡**：备份范围勾选（画板配置 / 设置偏好 / 观看状态）、上次备份时间、`立即导出配置备份 (.json)` 按钮、`从备份文件恢复…` 按钮（预览差异并确认覆盖）。 | 键：`sync.enabled` (`false`)、`sync.includeBoards` (`true`)、`sync.includeSettings` (`true`)、`sync.includeWatchState` (`true`)、`sync.lastBackupAt` (`null`)；调用 `config_backup_export` / `config_backup_import`。**Windows 边界**：Apple CloudKit 不可用，以本地 JSON 备份（不含凭据）替代。 |
| **4** | 无标题首组<br>`trakt` | **Trakt**<br>Trakt | ① 连接卡（账号状态 `StatusPill` + `连接 Trakt` / `断开` + 凭据配置区）；② 同步范围卡（4 枚 `Switch`：播放进度 Scrobble / 已看同步 / 待看同步 / 收藏同步）+ `立即同步` 按钮与上次同步时间。 | 全部配置与 Token 走 `service_configs('trakt')` + `SecretStore`（`hasSecret` 只读投影，绝不回传 Token 明文）；未授权时同步开关置灰并说明需先连接。 |
| **5** | 播放体验<br>`playback` | **播放**<br>Playback | ① 起播与显示卡（`Switch` ×4：起播规格 HUD / 起播加载动画 / 显示剩余时间 / 始终从头播放 + 默认音量滑块 `0–100%`）；② 缓存与预加载卡（解复用缓冲大小 `Select` `32..2048MB` / 详情预加载 `Switch` / 连播预加载 `Switch`）；③ 定位与预览卡（精确定位 `Switch` / 时间轴缩略图预览 `Switch`）；④ **片段跳过卡**（片头/片尾/中间模式 `Select`：`off/manual/auto` + 自动跳过提醒 `Select` + 取消后保留手动按钮 `Switch` + 时间戳来源优先级拖排列表 `manual / emby / theintrodb / introdb / publicmetadb`，每项 `DragHandle` + `Switch`）；⑤ 折叠诊断区（SMB UNC 直读回退 `Switch`）。 | 既有键：`★ player.defaultVolume` (`80`)、`★ player.autoSkipIntro` (`false`)、`★ player.autoSkipCredits` (`false`)、`★ player.smbDirectUncFallback` (`false`)。新增键：`player.showStartupSpecHud` (`true`)、`player.startupLoadingAnimation` (`true`)、`player.showRemainingTime` (`false`)、`player.alwaysPlayFromStart` (`false`)、`player.demuxerCacheMb` (`256`)、`player.preloadDetail` (`true`)、`player.preloadNextEpisode` (`true`)、`player.exactSeek` (`true`)、`player.timelinePreview` (`true`)、`player.skipIntroMode` (`"manual"`)、`player.skipCreditsMode` (`"manual"`)、`player.skipClipsMode` (`"off"`)、`player.skipAutoNotice` (`"before"`)、`player.skipKeepManualAfterCancel` (`true`)、`player.skipSourcesOrder`、`player.skipSourcesEnabled`。 |
| **6** | 播放体验<br>`picture-sound` | **音画**<br>Picture & Sound | ① 画面与解码卡（硬件解码 `SegmentedControl`：`auto / d3d11va / no`；画面适配 `Select`：`fit / fill / stretch / original`）；② 色彩与 HDR 卡（HDR 模式 `Select`：`auto/force_hdr/sdr_tonemap`、SDR 转 HDR `Switch`、动态色调映射 `Select`、画质增强 `Select`：`off/cas/anime4k_fast/anime4k_hq` + Windows DV 色调映射边界 `InlineBanner`）；③ 音频与首选语言卡（音频引擎 `Select`：`wasapi / wasapi_exclusive / auto`、空间音频/天空声道 `Switch`、首选音轨语言 `Select`、首选主/副字幕语言 `Select`）。 | 既有键：`★ player.hwdec` (`"auto"`)。新增键：`video.aspectMode` (`"fit"`)、`video.hdrMode` (`"auto"`)、`video.sdrToHdr` (`false`)、`video.dynamicToneMapping` (`"auto"`)、`video.enhancement` (`"off"`)、`audio.engine` (`"wasapi"`)、`audio.spatialAudio` (`false`)、`audio.preferredLang` (`"zh-CN"`)、`subtitle.preferredLang` (`"zh-CN"`)、`subtitle.secondaryLang` (`null`)。 |
| **7** | 播放体验<br>`controls` | **操控**<br>Controls | ① 基础操控卡（快退秒数 `Select` `1..120s` 默认 `10`、快进秒数 `Select` 默认 `15`、双击全屏 `Switch`、默认倍速 `Select` `0.5–2×`、长按倍速 `Select` `1.25–4×`）；② **播放快捷键录制卡**（8 项动作 + `ShortcutRecorder` 录制框 + `恢复出厂快捷键` 按钮）。 | 键：`controls.seekBackwardSecs` (`10`)、`controls.seekForwardSecs` (`15`)、`controls.doubleClickFullscreen` (`true`)、`controls.defaultRate` (`1.0`)、`controls.longPressRate` (`2.0`)、`controls.shortcuts`（8 动作对象）。**录制交互**：点击录键、`Delete` 清空、`Esc` 取消、系统保留键（`Escape`/`Alt+F4`/`Ctrl+W`/`Ctrl+Q`/`Alt+←/→`/`F11`/`Tab`/`PrintScreen`）拒绝提示、冲突键弹确认替换并将原动作置 `null`【SSOT】。Windows 截图默认 `Ctrl+'`。 |
| **8** | 播放体验<br>`ai-subtitles` | **AI 字幕**<br>AI Subtitles | ① 语音识别卡（识别模型 `Select`：`none / whisper-tiny..large-v3-turbo`、源语言 `Select`）；② 翻译服务商卡（翻译模式 `SegmentedControl`：`off/system/ai`、显示形式 `SegmentedControl`：`translated_only / orig_plus_trans / trans_plus_orig`、目标语言 `Select`、服务商 URL/模型 `TextField`、API Key 密码框[走 `service_configs('ai_subtitles')` + `SecretStore`，显示脱敏 `maskedHint`] + `测试连通性` 按钮）；③ 规则与用量卡（双语术语/提示词规则 `textarea` ≤2000 字、本月用量估算 `tabular-nums`）。 | 键：`aiSubtitle.asrModel` (`"none"`)、`aiSubtitle.sourceLang` (`"auto"`)、`aiSubtitle.targetLang` (`"zh-CN"`)、`aiSubtitle.translateMode` (`"off"`)、`aiSubtitle.displayMode` (`"orig_plus_trans"`)、`aiSubtitle.bilingualRules` (`""`)；服务商凭据走 `service_configs('ai_subtitles')`；标注播放器实时挂载于 Phase 5 联调生效。 |
| **9** | 使用偏好<br>`aggregated-data` | **数据与资源**<br>Aggregated Data | ① 元数据与图源卡（元数据/海报/Logo 语言 `Select`、主元数据源 `Select`：`drivemby/tmdb/rexscript`、服务器预处理缩略图 `Switch`）；② 聚合与片源排序卡（聚合优先级 `DragHandle` 列表：`drivemby / tmdb / rexscript`；默认片源排序 `Select`：`quality / bitrate / size / name / origin`）。 | 既有键：`★ library.defaultCatalogId`。新增键：`data.metadataLang` / `data.posterLang` / `data.logoLang` (`"zh-CN"`)、`data.primarySource` (`"drivemby"`)、`data.aggregationPriority`、`data.sourceSortOrder` (`"quality"`)、`data.useServerThumbnails` (`true`)。 |
| **10** | 使用偏好<br>`modules` | **模块**<br>Modules | 延续升级 [ModulesSettingsPane.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/settings/ModulesSettingsPane.tsx)：① TMDB 桥配置卡；② 导入卡（单 URL / 模块源 JSON / 本地 `.js`）；③ 已安装模块卡（新增 `DragHandle` 调用 `rexscript_reorder_modules`、重复 `widgetId` 冲突警告徽标、**首页引用计数**、统一 `Switch` 与原创图标、内联参数编辑与测试运行器）；④ 模块来源卡；⑤ 缓存维护卡。 | 调用既有 `rexscript_*` + 新增 `rexscript_reorder_modules`；卸载被首页引用的模块时，确认弹窗列出受影响首页名称。 |
| **11** | 使用偏好<br>`interface` | **外观与交互**<br>Interface | ① 外观与语言卡（主题 `SegmentedControl`、语言 `SegmentedControl`）；② 动效与启动卡（**减弱动画 `SegmentedControl`：`跟随系统 / 开启 / 关闭`** + 降低透明度 `Switch`、恢复上次栏目 `Switch`）；③ 内容与封面卡（详情 Hero 图源 `SegmentedControl`：`auto / backdrop / textless_poster`、预告播放 `SegmentedControl`：`off / muted / on`、图标集 `Select`：`default / minimal / classic`、显示资源规格徽标 `Switch`）；④ **首页与侧栏配置卡**（锁定首页布局 `Switch`、侧栏各项显隐与拖排表——其中「订阅 / 下载」为三态 `Select`：`auto / show / hide`，其余 `Switch` + `DragHandle` + `恢复默认侧栏`）。 | 既有键：`★ appearance.theme` (`"dark"`)、`★ appearance.language` (`"zh-CN"`)。新增键：`interface.restoreLastTab` (`true`)、`interface.reducedMotion` (`"system"`)、`interface.reducedTransparency` (`false`)、`interface.heroArtworkMode` (`"auto"`)、`interface.trailerAutoplay` (`"off"`)、`interface.iconPack` (`"default"`)、`interface.showResourceBadges` (`true`)、`interface.lockHomeBoard` (`false`)、`interface.sidebarShowSubscription` (`"auto"`)、`interface.sidebarShowDownload` (`"auto"`)、`interface.activeEnvironmentId`。 |
| **12** | 服务<br>`episode-reminders` | **剧集提醒**<br>Episode Reminders | ① 提醒总控卡（启用剧集提醒 `Switch`、默认提醒时间 `HH:MM` 输入/选择、提前提醒分钟 `Select`、播出日提醒 `Switch`、入库提醒 `Switch` + `发送测试通知`）；② 已订阅提醒列表（读取 `reminder_list`，支持单项取消 `reminder_dismiss`）。 | 键：`reminders.enabled` (`false`)、`reminders.defaultTime` (`"20:00"`)、`reminders.notifyOnAirDate` (`true`)、`reminders.notifyOnLibraryArrival` (`true`)、`reminders.advanceMinutes` (`0`)。 |
| **13** | 服务<br>`reverse-proxy` | **反向代理**<br>Reverse Proxy | ① 总开关 `Switch` + 安全提示 `InlineBanner(warning)`（明示仅作用于绑定的媒体服务器，不影响 RexScript 或本地回环）；② 代理线路列表卡（名称、HTTPS URL、可选认证[密码走 `SecretStore` 恒不回显]、测试连通 + `+ 添加代理`）；③ 媒体服务器线路绑定表（逐个 Drivemby 实例选择直连或绑定指定代理）。 | 开关键 `proxy.enabled` (`false`)；规则与密码走 `service_configs('proxy:<uuid>')` + `service_config_test`（P4-B2）。 |
| **14** | 服务<br>`self-hosted-subscriptions` | **自建服务订阅**<br>Self-hosted Subscriptions | ① 启用 `Switch`；② 连接配置卡（服务地址 `TextField`、认证方式 `SegmentedControl`：`API Token / 账号密码`、凭据输入框[存 `SecretStore`]、**OTP 验证码输入框 + `验证连接` 按钮**、验证状态 `StatusPill`）；③ 同步行为卡（取消订阅同步移除服务端 `Switch`、立即同步按钮、断开服务 danger 按钮）。 | 走 `service_configs('self_hosted_sub')` + `service_config_test({ serviceId, otpCode })`；启用并验证成功后经 `service-config://changed` 触发侧栏「订阅」在 `auto` 模式下自动显现。 |
| **15** | 应用<br>`pro-licensing` | **PRO 与授权**<br>PRO & Licensing | ① 本机设备与账号卡（设备名、`DeviceId` 截断展示+复制、授权状态胶囊）；② 授权码/权益卡（权益清单 + 授权码兑换表单走 `service_configs('pro_license')`）；③ 订单记录卡（空态诚实说明）。 | 独立 Windows 端不调用 Apple DeviceCheck；展示本机真实设备标识与当前版本权益说明。 |
| **16** | 应用<br>`feedback` | **反馈与改进**<br>Feedback & Improvements | ① 反馈提交表单卡（类型 `SegmentedControl`：`bug/feature/playback/ui/other`、标题、详细说明、可选联系方式、附带脱敏诊断复选框+预览）；② 动作按钮（`保存本地反馈` / `导出诊断包` / `前往反馈页面 ↗`）；③ 历史反馈记录列表（`feedback_list` / `feedback_delete`）。 | 写入 `rex.db::feedback_records`；诊断信息自动脱敏所有 Token、密码与 API Key。 |
| **17** | 应用<br>`onboarding` | **重新认识 Rex**<br>Onboarding | ① 4 步亮点预览卡（片库连接 / 13 种首页画板 / RexScript 插件生态 / 硬解播放器）；② 主按钮 **`重新进入引导`**（切回主窗口弹出可随时跳过的 4 步引导弹窗，不清空任何现有数据）。 | 键：`onboarding.completed` (`false`)、`onboarding.lastShownVersion` (`null`)。 |
| **18** | 关于<br>`about` | **关于 Rex**<br>About Rex | ① 品牌与版本卡（`RexMark 56px` + `app_get_about_info` 返回的应用版本、Tauri/WebView2、libmpv API 版本、RexScript `v0.0.6` `tabular-nums`）；② 更新行（`检查更新`）；③ 隐私、条款与开源许可致谢；④ **TMDB 合规免责声明**（中英双语必备）；⑤ 折叠「命令行与 AI 控制（实验性）」说明卡。 | 只读调用 `app_get_about_info`；遵循 03 规格 §4 保留 TMDB 声明与「命令行与 AI 控制」说明，不伪造未接入接口。 |

---

## 10. 验收矩阵、路由落地与后端协同清单

### 10.1 可自动化断言的核心 UI 验收矩阵（对照 `03-ui-ux-and-player.md` 末段）

以下所有条目均应绑定稳定 `data-testid` 与 ARIA 属性，供 Vitest / Playwright 自动化验证：

| 验收维度 | 目标项 | 自动化可断言条件 |
|---|---|---|
| **视觉口径与双主题/双语** | `light`/`dark`/`system` × `zh-Hans`/`en` | 扫描主窗口与设置窗口 18 页无未替换 `lucide-react`、无深色下对比度 `<4.5:1` 的 `--accent` 主按钮；所有数值元素带 `.tabular-nums`；`.rex-glass` 仅出现在 `role="dialog"` / `menu` / `tooltip` / 浮钮，不出现在 `<aside>` 或常规 `.rex-card`。 |
| **双联动减弱动效** | `interface.reducedMotion` + OS `prefers-reduced-motion` | 设置 `interface` 中「减弱动画」切为 `on`（或 `system` 且 OS 启用减弱动态）后，`document.documentElement.dataset.reducedMotion === "true"`；海报悬停 `getComputedStyle(el).transform === "none"`；骨架 `animationName === "none"`；待看点击不渲染票根动画仅弹 Toast。 |
| **容器断点响应** | `@container/main` `<660 / 660–919 / 920–1219 / ≥1220px` | 窗口缩至 `900×620`（侧栏展开 `248px` → `<main>` `652px`）：`.rex-page-pad` 左右为 `20px`；`posterCollage` 渲染 3 列（最多 9 项）；`list` 渲染 2 列；搜索筛选折叠为「筛选」按钮；详情 Hero 文案在图下。 |
| **侧栏与观影环境** | 拖排、条件隐藏、顺序还原、`Ctrl+K`、折叠持久化 | ① 隐藏项前后有 A/B/C，拖排可见项后重新显示该隐藏项，**其索引位置保持原位**；② 默认状态下 `subscription`/`download` 隐藏，配置自建订阅或设显式 `show` 后立即显现；③ `Ctrl+K` 面板列出所有隐藏页并可直达；④ 折叠态 `64px` 重载后保持。 |
| **13 种首页画板与编辑器** | 全部 13 个 `BoardWidgetStyle` + 草稿隔离 | ① 13 种样式逐一渲染并断言几何特征（`banner 2.8:1`、`posterWall` 两排 `142×213`、`listCompact 56px`、`fullWidthWatchProgress 240×135`、`personRail 88px` 圆形、`backdropFeature <=560px` 等）；② 编辑器中改样式实时预览，点「取消」完全回退不污染原首页；③ 订阅首页点编辑先弹转可编辑确认；④ 单区块报错不阻塞其他区块；⑤ 导出→导入 JSON 往返一致，缺模块显示占位引导。 |
| **发现与模块浏览** | 发现页、模块筛选与详情「添加到首页」 | 搜索/来源/能力筛选准确过滤模块列表；进入模块详情点击某列表入口「添加到首页」，目标首页末尾新增对应 `BoardSectionConfig` 并可立即渲染。 |
| **统一搜索与 AI 搜索** | `40px` 搜索栏、IME、Esc、竞态取消、筛选草稿、AI 降级 | ① 搜索框 `height === 40px` 且 `width <= 640px`；② `compositionstart` 期间发 `Enter` 不触发提交；③ `Esc` 优先关弹层不先清空输入；④ 切换来源后旧 Promise 返回被丢弃；⑤ 筛选面板点「取消」不改变已提交查询；⑥ 「保存为首页模块」可写回首页；⑦ 无 `rex.nlsearch` 时展示友好引导卡。 |
| **详情补齐与人物页** | 多源评分、演职员、预告、相似、订阅/提醒、`PersonDetail` | 无评分来源时不渲染空徽章；点击演职员头像入栈 `PersonDetailPage`；返回恢复原滚动位置与触发焦点。 |
| **追剧 6 子页 + 原始文件 + 我的** | `Calendar` / `Subscription` / `Download` / `RawFiles` / `MyPage` | ① 日历选中/今天渲染手绘 SVG 下划线，切周更新日期；② `RawFilesPage` 列表/缩略图切换、升降序、目录内过滤、点击视频触发播放、空目录显空态；③ `MyPage` 展示真实统计与快捷入口。 |
| **6 分组 18 设置页** | 全 18 页可达、历史栈持久化、快捷键录制与冲突 | 18 个 `SettingsPaneId` 全部渲染独立真实表单（零开发占位盒）；前进/后退可用且重启恢复；录制保留键被拦截提示；录制冲突键弹替换确认，确认后旧动作清空为「未设置」。 |

### 10.2 前端路由扩展与文件落地清单

**`RouteEntry`（`src/stores/navStore.ts`）增量路由**：
- 根路由补齐：`subscription`、`download`（原有 `RootRouteName` 扩展为 11 项，保留 `home / discover / search / watching / calendar / watchlist / favorites / subscription / download / libraries / my`）。
- 二级入栈路由新增：
  - `{ name: "moduleBrowser" }`
  - `{ name: "moduleDetail"; installId?: string; widgetId: string }`
  - `{ name: "person"; personId: string; name: string; catalogId?: string; installId?: string; avatarUrl?: string }`
  - `{ name: "rawFiles"; rootKind: "smb_share" | "local_folder"; rootId: string; sourceName: string; relSegments: string[] }`
  - `{ name: "sectionAll"; title: string; section: BoardSectionConfig }`（首页各画板「查看全部」通用分页落地页）

**新增目录与文件建议**：

```text
src/
├── design-system/
│   ├── avatars/index.tsx               # 24 套原创 SVG 环境头像 + 自定义图回退
│   ├── icons/index.tsx                 # 补齐 §1.5 全量图标，彻底移除 lucide-react
│   └── tokens.css                      # §1.3 data-reduced-motion 双联动规则
├── components/
│   ├── ui/
│   │   ├── Switch.tsx · Select.tsx · DragHandle.tsx · ShortcutRecorder.tsx
│   │   └── CommandPalette.tsx          # Ctrl+K / Go › Open 面板
│   ├── layout/
│   │   ├── Sidebar.tsx                 # 拖排、右键菜单、条件隐藏、折叠持久化
│   │   ├── EnvironmentPopover.tsx      # 观影环境与首页快速切换
│   │   └── EnvironmentDialog.tsx       # 环境新建/编辑/头像选择器
│   ├── board/
│   │   ├── BoardSection.tsx            # 区块外壳 + 5 态 + 13 种 style 分发
│   │   ├── styles/                     # Banner / Stack / StackEditorial / PosterCollage / Cover /
│   │   │                               # RankingList / CompactList / PosterWall / BackdropFeature /
│   │   │                               # FullWidthBackdrop / FullWidthPoster / WatchProgress / PersonRail
│   │   ├── HomeEditorBar.tsx           # 草稿吸顶工具栏
│   │   ├── AddSectionDialog.tsx        # Drivemby / RexScript / 已保存筛选三 Tab 添加器
│   │   ├── StylePickerPopover.tsx      # 13 种样式缩略示意图 + variant 实时预览
│   │   └── HomeConfigDialogs.tsx       # 管理配置 / 导入导出 JSON / 订阅转可编辑确认
│   ├── search/
│   │   ├── SearchSourcePicker.tsx      # 3 分组多选来源选择器
│   │   ├── SearchFilterBar.tsx         # 筛选条/抽屉（草稿隔离 + 保存为首页模块）
│   │   └── AiSearchPanel.tsx           # 自然语言 AI 搜索空态提示与降级引导
│   ├── detail/
│   │   ├── RatingStrip.tsx · CastRail.tsx · TrailerRail.tsx · ReminderPopover.tsx
│   └── settings/
│       ├── SettingsPaneShell.tsx       # 通用卡片/设置行组件
│       └── panes/                      # 18 个设置页按分组拆分，复用并升级 ModulesSettingsPane
├── pages/main/
│   ├── HomePage.tsx                    # 接入多首页与 13 种画板 + 编辑器
│   ├── DiscoverPage.tsx · ModuleBrowserPage.tsx · ModuleDetailPage.tsx
│   ├── SearchPage.tsx · PersonDetailPage.tsx
│   ├── CalendarPage.tsx · SubscriptionPage.tsx · DownloadPage.tsx
│   ├── RawFilesPage.tsx · MyPage.tsx · SectionAllPage.tsx
└── stores/
    ├── environmentStore.ts             # 观影环境、多首页配置、侧栏顺序、已保存筛选
    └── searchStore.ts                  # 搜索历史、最近打开、筛选草稿、查询代次
```

### 10.3 与架构评审（[phase4-arch-review.md](file:///C:/Users/zewen/repos/rex-windows/docs/reviews/phase4-arch-review.md)）的落地对齐要点

1. **权威数据层与防回环（P4-B1 / P4-B10）**：观影环境、多首页画板、搜索历史、订阅、剧集提醒、下载、反馈、本地目录及 18 页设置均以 Rust `rex.db` v4 为唯一真源；前端 Store 仅为内存投影，收到 `settings://changed`、`environment://changed`、`board://changed`、`service-config://changed` 时按单调 `rev` 去重（`ev.rev <= localRev` 丢弃），绝不在事件回调中回写。
2. **凭据物理隔离（P4-B2 / P4-B3）**：AI 字幕、反向代理、Trakt、自建订阅、PRO 授权等敏感项仅通过 `settings` 窗口调用 `service_config_*` 读写，界面仅展示 `hasSecret` 与脱敏 `maskedHint`。
3. **安全媒体与路径边界（P4-B4 / P4-B5 / P4-B7）**：`RawFilesPage` 仅使用 `(rootKind, rootId, relSegments[])` 调用 `raw_files_list` / `playback_start_raw_file`；自定义头像走 `environment_pick_custom_avatar` + `rex-img://localhost/avatar/<envId>`；导入首页配置 JSON 由后端校验 `1 MiB` / 深度 `≤16` / 区块 `≤64` / 反原型污染白名单。
4. **优雅降级（P4-B9）**：Drivemby 增量端点（`get_similar`、`get_person_detail`、`get_person_items`、`get_upcoming`、`get_genres`）在 `capabilitySupported === false` 时按 §6、§7.1 规范平滑降级，绝不阻塞页面渲染。
