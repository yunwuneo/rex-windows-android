# Rex for Windows · Phase 1 UI/UX 设计规格

> **范围**：Drivemby 核心媒体库、追剧视图、媒体源配置、播放器联调
> **交付对象**：前端实现子代理（React 19 + TypeScript + Tailwind CSS v4 + Zustand + Tauri 2）
> **依据（SSOT）**：[ARCHITECTURE.md](file:///C:/Users/zewen/repos/rex-windows/docs/ARCHITECTURE.md) · [01-drivemby-and-sources.md](file:///C:/Users/zewen/repos/rex-windows/docs/specs/01-drivemby-and-sources.md) · [03-ui-ux-and-player.md](file:///C:/Users/zewen/repos/rex-windows/docs/specs/03-ui-ux-and-player.md) · 现有代码 [tokens.css](file:///C:/Users/zewen/repos/rex-windows/src/design-system/tokens.css)、[MainWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/MainWindow.tsx)、[Sidebar.tsx](file:///C:/Users/zewen/repos/rex-windows/src/components/layout/Sidebar.tsx)、[PlayerWindow.tsx](file:///C:/Users/zewen/repos/rex-windows/src/pages/PlayerWindow.tsx)
> **本文性质**：只读设计产出，不改代码。

---

## 0. 阅读约定

| 标记 | 含义 |
|---|---|
| **【SSOT】** | 直接沿用规格书或架构文档中的数值和行为 |
| **【设计】** | 本文为 Phase 1 新定的实现值，可直接作为验收值 |
| **【缺口】** | 公开契约不足或需要指挥官/后端确认，见第 13 节 |

**视觉口径（硬约束）**
1. 交互流程、信息层级、比例与氛围 1:1 对齐 Rex。全部图标用原创 SVG，不使用 Rex 的二进制素材，也不复制第三方品牌 Logo。
2. 颜色只取 `tokens.css` 语义变量，加上本文 §1.1 增补的变量。组件内不写死色值。现有代码里 `#2457d5` 和 `#9ab5ff` 这类硬编码属于需要清理的技术债。
3. 材质：
   - **主窗口**：导航和页面底用实色；**弹层**（Dialog、Popover、Menu、Toast、悬浮按钮）可以用 `.rex-glass` 毛玻璃，参数是 `blur(14px) saturate(120%)`。
   - **播放器覆层**：视频上方的面板一律用 `.rex-player-glass`，即 `0.86–0.90` 半透明着色底加 `1px` 内高光，**禁止使用 `backdrop-filter`**。
4. 所有数字类信息（时长、进度、计数、码率、评分、延迟）都用 `tabular-nums`。
5. 系统开启 `prefers-reduced-motion` 时，取消位移、缩放、弹簧和循环动效，只保留透明度变化（≤120ms），或者直接切换。

---

## 1. 全局设计基础

### 1.1 Token 增补【设计】

现有 token 缺少状态色、强调色上的文字色、遮罩、焦点环和骨架屏。Phase 1 需要在 `tokens.css` 中补齐以下变量：

| Token | 浅色 | 深色 | 用途 / 对比度 |
|---|---|---|---|
| `--on-accent` | `#FFFFFF` | `#0E1A3A` | 主按钮文字。深色主题的 `--accent` 是浅蓝 `#9AB5FF`，白字对比度只有约 2:1，**现有代码 `text-white on var(--accent)` 在深色下不达标，必须改** |
| `--success` | `#1B7F45` | `#6FD69A` | 已连接、已看完。浅色对白底 5.0:1 |
| `--success-soft` | `rgb(27 127 69 / .12)` | `rgb(111 214 154 / .16)` | 状态胶囊底 |
| `--warning` | `#A15C00` | `#F2B866` | 离线、shareMissing。浅色对白底 5.2:1 |
| `--warning-soft` | `rgb(161 92 0 / .10)` | `rgb(242 184 102 / .14)` | 引导卡底 |
| `--danger` | `#C2362F` | `#FF8A80` | 认证过期、错误、删除。浅色对白底 5.4:1 |
| `--danger-soft` | `rgb(194 54 47 / .10)` | `rgb(255 138 128 / .14)` | 错误横幅底 |
| `--scrim` | `rgb(12 16 24 / .40)` | `rgb(4 6 10 / .56)` | Dialog 背后遮罩 |
| `--focus-ring` | `0 0 0 2px var(--page), 0 0 0 4px var(--accent)` | 同左 | 统一 `:focus-visible` |
| `--skeleton` | `var(--group)` | `var(--group)` | 骨架底 |
| `--skeleton-shine` | `rgb(255 255 255 / .55)` | `rgb(255 255 255 / .06)` | 骨架扫光 |
| `--media-scrim` | `rgb(0 0 0 / .55)` | `rgb(0 0 0 / .55)` | 图片上的角标底，不随主题变化 |
| `--font-mono` | `ui-monospace, "Cascadia Mono", Consolas, monospace` | 同左 | 路径、地址 |
| `--ease-standard` | `cubic-bezier(.2, 0, 0, 1)` | — | 通用 |
| `--ease-emphasized` | `cubic-bezier(.2, .8, .2, 1.15)` | — | 票根入场（轻微回弹） |
| `--dur-exit` | `140ms` | — | 弹层退出 |
| `--dur-progress` | `400ms` | — | 进度条静默更新 |
| `--poster-w-rail` | `142px` | — | 首页海报轨道单卡宽【SSOT `posterWall 142×213`】 |
| `--thumb-w-progress` | `240px` | — | 观看进度卡宽【SSOT `240×135`】 |

### 1.2 Tailwind v4 映射【设计】

把语义变量注册为 Tailwind 主题，组件里就能直接写 `bg-surface text-fg-muted rounded-card`，不再需要内联 `style`：

```css
/* tokens.css 末尾追加 */
@custom-variant dark (&:where([data-theme="dark"], [data-theme="dark"] *));

@theme inline {
  --color-page: var(--page);
  --color-surface: var(--surface);
  --color-group: var(--group);
  --color-fg: var(--text);
  --color-fg-muted: var(--text-muted);
  --color-fg-subtle: var(--text-subtle);
  --color-accent: var(--accent);
  --color-accent-soft: var(--accent-soft);
  --color-on-accent: var(--on-accent);
  --color-line: var(--line);
  --color-line-strong: var(--line-strong);
  --color-success: var(--success);   --color-success-soft: var(--success-soft);
  --color-warning: var(--warning);   --color-warning-soft: var(--warning-soft);
  --color-danger: var(--danger);     --color-danger-soft: var(--danger-soft);
  --radius-control: 8px;
  --radius-card: 14px;
  --radius-panel: 20px;
  --font-mono: var(--font-mono);
}
```

> [!NOTE]
> 主内容 `<main>` 要声明 `container-type: inline-size; container-name: main`（Tailwind 写法是 `@container/main`）。Hero 高度里的 `43cqw` 和 `@min-[660px]/main:` 这类断点都依赖这个容器。

### 1.3 排版【SSOT】

字号只用 6 级：`12 / 14 / 16 / 20 / 28 / 40px`。

| 角色 | 字号 / 行高 / 字重 | 用法 |
|---|---|---|
| Caption | 12 / 16 / 400–500 | 元数据、角标、帮助文字 |
| Body | 14 / 22 / 400 | 正文、简介、表单 |
| Body Strong | 14 / 20 / 600 | 卡片标题、行标题 |
| Emphasis | 16 / 22 / 600 | 顶栏标题、弹窗副标题 |
| Section | 20 / 28 / 600 | 区块标题（继续观看、剧集） |
| Page | 28 / 34 / 700 | 空态大标题、弹窗大标题 |
| Hero | 40 / 44 / 700，`letter-spacing: -0.01em` | 详情片名 |

角标文字统一用 11px 半粗，作为徽标专用的唯一例外；徽标高度固定 20px。

### 1.4 主内容容器、断点与页边距【SSOT】

| 主内容宽度（容器查询） | 页边距 | 行为 |
|---|---|---|
| `< 660px` | `20px` | 筛选折叠进「筛选」按钮弹层；详情元数据移到图下；剧集缩略图缩小到 128px |
| `660–919px` | `28px` | 标准 |
| `920–1219px` | `28px` | 标准 |
| `≥ 1220px` | `36px` | 宽屏 |

主窗口最小宽度 `900px` 减去展开侧栏 `248px` 后，内容区只有 `652px`，会落入 `<660` 的窄布局。**窄布局在实际使用中会出现，必须实现并验收。**

垂直节奏：页面顶部内边距 `24px`，区块之间 `32px`，区块标题与内容之间 `12px`，卡片网格间距 `16px`。

### 1.5 动效【SSOT + 设计】

| 场景 | 时长 / 曲线 | 属性 |
|---|---|---|
| 悬停（卡片、按钮） | `140ms` `--ease-standard` | border-color、background、transform、box-shadow |
| 弹层入场 | `180ms` `--ease-standard` | opacity 0→1，scale .98→1，translateY 4→0 |
| 弹层退出 | `140ms` | opacity→0，scale→.98 |
| 卡片移除（列表） | `180ms` 后执行网格重排 | opacity→0，scale→.96 |
| 列表重排（FLIP） | `240ms` `--ease-standard` | transform |
| 进度条静默更新 | `400ms` `--ease-standard` | width |
| 待看票根 | 入场 `180ms` / 停留 `1400ms` / 退出 `160ms`【SSOT】 | 见 §4.6 |
| 骨架扫光 | `1200ms linear infinite` | background-position；减弱动效时改为静态 |

### 1.6 图标与来源标识【设计】

- **图标规范**：原创 SVG，24×24 网格，`stroke-width: 1.75`，圆头圆角，颜色走 `currentColor`；放在 `src/design-system/icons/`，每个图标一个组件，接收 `size` 参数。侧栏用 18px，按钮内用 16–18px，角标内用 12–14px。目前的 `lucide-react` 只当过渡占位，Phase 1 新增页面一律走自有图标入口 `@/design-system/icons`，这样以后可以一次性替换。
- **Phase 1 需要的图标清单**：`play`、`play-fill`、`pause`、`resume`、`bookmark`、`bookmark-fill`、`heart`、`heart-fill`、`check-circle`、`check-circle-fill`、`more-h`、`chevron-left/right/down`、`refresh`、`search`、`close`、`plus`、`sort`、`filter`、`stack`（合集）、`film`、`tv`、`folder-network`（SMB）、`cloud`、`server`、`lock`、`eye`、`eye-off`、`copy`、`trash`、`clock`（历史）、`device-desktop/phone/tv/browser`、`external-link`、`link`、`alert-triangle`、`alert-circle`、`wifi-off`、`key`、`grip`（拖排）、`drivemby-mark`（原创抽象标志：圆角方块里放一条胶片和一朵云，不仿制官方标志）。
- **云盘来源标识**：不使用百度、光鸭、115 的官方 Logo，统一用**原创单字徽记**（Monogram Tile）：圆角 8px 的方块，内放 1–3 个字符。

| 来源 `kind` | 徽记 | 底色（浅 / 深） | 字色 |
|---|---|---|---|
| `baiduyun` | 百 | `#E8EEFC` / `#24345A` | `#2D5BD8` / `#A8C0FF` |
| `guangyapan` | 鸭 | `#FDF1DC` / `#4A3A1C` | `#9A5B00` / `#F5C979` |
| `pan115` | 115 | `#E3F1FB` / `#1D3A50` | `#1C6FA8` / `#8CCBF5` |
| `smb` | `folder-network` 图标 | `var(--group)` | `var(--text-muted)` |
| 未知 Drive | `cloud` 图标 | `var(--group)` | `var(--text-muted)` |

徽记尺寸：卡片里 36px，内联 20px，字号分别为 14 和 11。`Origin.Drive` 是不透明字符串【SSOT】，前端用关键字表映射到 `kind`（`baidu`/`百度` → `baiduyun`，`guangya`/`光鸭` → `guangyapan`，`115` → `pan115`），匹配不上时按未知处理，并把原字符串直接显示出来。

### 1.7 通用组件规格【设计】

| 组件 | 尺寸 / 结构 | 状态 |
|---|---|---|
| `Button` primary | 高 40（大）/ 32（小），左右内边距 20 / 12，圆角 8，14px 半粗，`bg-accent text-on-accent`，图标 18 / 16 | hover `brightness(1.06)`；active `brightness(.94)`；disabled 透明度 .45；loading 时左侧显示 16px 旋转圈，文字换成「…中」，宽度保持不变（`min-width` 锁定为初始宽度） |
| `Button` secondary | 同尺寸，`bg-surface border-line text-fg` | hover 时边框变 `--line-strong`、背景变 `--group` |
| `Button` ghost | 无底无边，`text-fg-muted` | hover 时背景变 `--group`、文字变 `--text` |
| `Button` danger | secondary 结构，文字和图标用 `--danger` | hover 背景变 `--danger-soft` |
| `IconButton` | 40 / 32 / 28 方形，圆角 8，图标 18 / 16 / 14 | 必须带 `aria-label`；悬停 500ms 后出现 Tooltip |
| `Tooltip` | 12px，`rex-glass`，内边距 4×8，圆角 8 | 延迟 500ms，离开时立即消失 |
| `SegmentedControl` | 容器高 36、内边距 3、圆角 10、`bg-group`；选项高 30、左右 14、圆角 8、14px 中粗 | 选中项为 `bg-surface` 加 `0 1px 2px rgb(0 0 0/.12)` 阴影、`text-fg`；未选中为 `text-fg-muted`；滑块位移 180ms；方向键切换 |
| `Chip`（筛选） | 高 30，左右 12，全圆角，14px | 默认 `border-line text-fg-muted`；悬停 `bg-group`；选中 `bg-accent-soft text-accent`、无边框 |
| `TextField` | 高 36，左右 12，圆角 8，`bg-surface border-line` | focus 时边框变 `--accent`，外加 `0 0 0 3px var(--accent-soft)`；错误时边框变 `--danger`，下方显示 12px 错误文字并带 `alert-circle` 12px 图标 |
| `SearchField` | 高 36（工具栏）/ 40（搜索页）【SSOT】，左侧 16px 图标，有内容时右侧出现 20px 清除按钮 | 输入法组合期间不提交；Esc 先清空内容，再按一次失焦；防抖 300ms |
| `Menu` / `Dropdown` | `rex-glass`，圆角 14，内边距 6，最小宽度 200；菜单项高 32、左右 10、圆角 8，14px | 方向键、Home/End、Enter、Esc；选中项右侧显示勾；危险项用 `--danger` |
| `ContextMenu` | 同 Menu，在指针位置弹出，靠近窗口边缘时自动翻转 | 支持右键、`Shift+F10` 和菜单键；**全局禁用 WebView2 默认右键菜单**（输入框除外） |
| `Dialog` | `rex-glass`，圆角 20，宽 480 / 600，最大高度 `min(720px, 100vh - 64px)`；页头 56（标题 16 半粗 + 关闭按钮 32），内容区内边距 24，页脚上边线 `--line`、内边距 16×24，按钮右对齐、间距 8 | 遮罩用 `--scrim`；焦点困在弹窗内；Esc 关闭（提交中要先确认）；Enter 提交主操作；打开时聚焦第一个可编辑字段 |
| `Toast` | 底部居中，距底 24px，`rex-glass`，圆角 14，高 44，最大宽 480；左侧状态图标 16，文字 14，右侧可选文本按钮（`text-accent`，如「撤销」） | 带撤销 4000ms，普通提示 3000ms；悬停时暂停计时；最多叠 3 条；容器 `aria-live="polite"` |
| `StatusPill` | 高 22，左右 8，全圆角，12px 中粗，前置 6px 圆点 | 见 §2.3 |
| `Skeleton` | `bg-[--skeleton]`，圆角与真实元素一致，带扫光渐变 | 减弱动效时为静态 |
| `SpecBadge` | 高 20，左右 6，圆角 6，11px 半粗，`tabular-nums`，`bg-group text-fg-muted` | 强调型（4K / DV / HDR10+ / HDR10 / Atmos）用 `bg-accent-soft text-accent` |
| `ProgressBar` | 海报上高 3、缩略图上高 4、按钮内高 2；全圆角；轨道在图片上用 `rgb(255 255 255/.28)`、普通底上用 `--line`；填充用 `--accent` | 宽度 `transition: width var(--dur-progress)` |
| `EmptyState` | 居中，最大宽 420；72px 原创线稿插画，`text-fg-subtle`；标题 20 半粗；说明 14 `text-fg-muted`；按钮组间距 12，上边距 24 | — |
| `InlineBanner` | 圆角 14，内边距 12×16，左侧图标 16，文字 14，右侧文本按钮 | `info`（accent-soft）/ `warning` / `danger` 三种语气 |

### 1.8 通用状态模式【设计】

所有数据区块统一走以下四种状态加一种叠加状态：

| 状态 | 判定 | 表现 |
|---|---|---|
| **首次加载** | 没有任何数据，也没有缓存 | 骨架屏，形状与真实布局一致。延迟 150ms 再显示，避免一闪而过 |
| **后台刷新** | 已有数据，正在重新获取 | **不显示骨架，也不替换 DOM**。只有工具栏的刷新图标在转（用户主动刷新时），或者完全静默 |
| **空** | 请求成功、结果为 0 | `EmptyState`，按场景区分文案（库空 / 筛选为空 / 搜索为空） |
| **错误** | 请求失败、没有缓存 | 区块内显示 `EmptyState` 错误版：`alert-circle` 插画、错误文案和「重试」按钮。只有单个区块失败时，不影响页面上的其他区块【SSOT：单区块加载失败】 |
| **离线缓存**（叠加） | 请求失败、但有缓存 | 继续显示缓存内容，顶部插入 warning 语气的 `InlineBanner`：「线路离线，正在显示 10:32 缓存的内容」，右侧带重试 |

### 1.9 路由与返回栈【设计】

现有 `MainRoute` 只是侧栏的路由 ID，承载不了带参数的二级页面，需要扩展为可入栈的路由对象：

```ts
type RouteEntry =
  | { name: "home" }
  | { name: "libraries" }
  | { name: "libraryBrowse"; sourceId: string; viewId?: string;
      kind: "movies" | "tvshows" | "boxsets" | "all"; boxSetId?: string; boxSetName?: string }
  | { name: "detail"; sourceId: string; itemId: string; seasonId?: string }
  | { name: "watching" } | { name: "watchlist" } | { name: "favorites" }
  | { name: "history" } | { name: "calendar" } | { name: "my" }
  | { name: "discover" } | { name: "search" };

interface StackFrame {
  route: RouteEntry;
  scrollTop: number;          // 离开时记录主滚动容器位置
  focusKey?: string;          // 离开时记录触发元素的 data-focus-key
  viewState?: unknown;        // 筛选、排序、搜索词、当前季等
}
```

- 点侧栏 = **重置栈**到对应根路由；在页面内点击（卡片、合集、详情）= **入栈**。
- 返回方式：顶栏返回按钮、`Alt+←`、鼠标侧键 `XButton1`、`Backspace`（焦点不在输入框时）。返回后恢复 `scrollTop`、`viewState`，并把焦点还给 `focusKey` 对应的元素【SSOT：返回时恢复搜索条件、海报区滚动与触发控件焦点】。
- 顶栏的前进和后退按钮在栈非空时启用（现有代码是常驻 disabled）。
- 侧栏高亮按栈底的根路由计算。例如 `detail` 从「待看」进入时，侧栏仍高亮「待看」。

### 1.10 数据获取与静默刷新约定【设计】

> [!IMPORTANT]
> 「无闪烁静默刷新」（§6.3）依赖**带结构共享的 stale-while-revalidate 缓存**。建议引入 `@tanstack/react-query` v5（需要指挥官批准新依赖，见 §13）。如果不批准，就需要在 Zustand 里自己实现同等语义：按 key 缓存、保留旧数据、按 `Id` 做结构共享，并区分 `isPending` 和 `isFetching`。

Query Key 约定（所有 key 都以 `sourceId` 开头）：

| Key | 数据来源 |
|---|---|
| `["views", sid]` | `GET /Users/{uid}/Views` |
| `["counts", sid]` | `GET /Items/Counts` |
| `["items", sid, query]` | `GET /Users/{uid}/Items`（无限查询） |
| `["item", sid, id]` | `GET /Users/{uid}/Items/{id}` |
| `["seasons", sid, seriesId]` / `["episodes", sid, seriesId, seasonId]` | Shows |
| `["resume", sid]` / `["nextUp", sid]` / `["latest", sid, parentId?]` | 续播 / 下一集 / 最新入库 |
| `["watchlist", sid, query]` / `["favorites", sid, query]` | 待看 / 收藏 |
| `["history", sid, search]` | 历史（游标分页） |
| `["genres", sid, viewId]` | 类型列表 |
| `["sources"]` | 本地资源库配置（Drivemby + SMB） |

规则：
- 骨架屏**只在** `isPending`（无数据）时出现；`isFetching` 时保持现有 DOM。
- 列表 `key` 一律用服务端 `Id`，不能用数组下标。
- 写操作（待看、收藏、已看、隐藏续播）走**乐观更新**：先改所有相关缓存里该条目的 `UserData`，失败时回滚，并弹出 danger Toast。
- 窗口重新获得焦点时，如果 `resume` 和 `nextUp` 距上次获取超过 30 秒，在后台重新获取。

---

## 2. 模块一：资源库首页（`Libraries`）与媒体源接入弹窗

### 2.1 页面结构

```
┌ Topbar 52 ─────────────────────────────────────────────────────────┐
│ ‹ ›  资源库                                   [调整顺序]  [+ 添加 ▾] │
└────────────────────────────────────────────────────────────────────┘
  ▾ Drivemby  1                                                       ← 分组头 36
  ┌──────────────────────────────────────────────────────────────────┐
  │ DrivembyCard（整宽）                                              │
  └──────────────────────────────────────────────────────────────────┘
                                                                      ← 28
  ▾ 本机共享  2                                         [+ 添加共享]
  ┌─────────────────────┐ ┌─────────────────────┐ ┌ ─ ─ ─ ─ ─ ─ ─ ─ ┐
  │ SmbShareCard        │ │ SmbShareCard        │   + 添加共享（虚线）
  └─────────────────────┘ └─────────────────────┘ └ ─ ─ ─ ─ ─ ─ ─ ─ ┘
```

- 内容最大宽度 `1120px`，水平居中，页边距按 §1.4。
- 顶栏右侧：
  - 「调整顺序」：ghost 小按钮。进入编辑模式后，卡片左侧出现 `grip` 拖拽柄，分组也可以拖动；按钮变为「完成」。Phase 1 可以只做分组内排序。
  - 「+ 添加」：primary 小按钮加下拉，菜单项为：
    1. `drivemby-mark` 连接 Drivemby（已连接时置灰，并显示「已连接」）
    2. `folder-network` 添加本机 SMB 共享
    3. 分隔线
    4. `pan115` 115 网盘（扫码直连）：禁用，副文字「将在后续版本提供」

### 2.2 可折叠来源分组

- 分组头高 `36px`：`chevron-down` 16px（折叠时旋转 -90°，过渡 180ms）+ 标题 14px 半粗 + 计数胶囊（12px，`bg-group text-fg-muted`，高 20，左右 8）+ 右侧分组动作（ghost 小按钮，比如「+ 添加共享」）。
- 整个分组头都可以点击，是一个按钮，带 `aria-expanded`。展开和折叠用 `grid-template-rows: 0fr ↔ 1fr` 过渡 180ms，减弱动效时直接切换。
- 折叠状态按分组 ID 持久化到 `localStorage`（`rex.libraries.collapsed`）。
- 分组之间间距 `28px`，分组头与内容之间 `12px`。
- Phase 1 只有 **Drivemby** 和 **本机共享（SMB）** 两个分组；某个分组为空时整组隐藏。如果两组都空，显示整页空态（§2.7）。

### 2.3 连接状态模型

| 状态 `status` | 胶囊 | 卡片附加表现 | 触发 |
|---|---|---|---|
| `connected` | `bg-success-soft text-success`，绿点 | — | 最近一次探测或请求成功 |
| `checking` | `bg-group text-fg-muted`，圆点换成 10px 旋转圈 | 操作按钮保持可用 | 启动、手动刷新、网络恢复后探测 |
| `offline` | `bg-warning-soft text-warning`，`wifi-off` 12px | 卡片内出现 warning 横幅：「无法连接到 {line}，正在显示缓存内容」+「重试」 | 探测超时或网络错误，且有缓存 |
| `authExpired` | `bg-danger-soft text-danger`，`key` 12px | 卡片内出现 danger 横幅：「登录已过期…」+ primary 小按钮「重新登录」（打开 §2.5 弹窗的管理模式，并聚焦密码框） | 401，并且用已存连接密码自动重登也失败【SSOT：401 用有效连接密码重新登录，失效时由用户更新】 |
| `notConnected` | `bg-group text-fg-subtle` | 只出现在首页引导等场景；资源库里未连接时不显示卡片 | — |
| `refreshing` | 同 `checking`，文字为「刷新中」 | 统计数字保持旧值 | 手动刷新片库 |

状态切换规则：`checking` 状态最短显示 400ms，防止胶囊闪烁；从 `connected` 进入 `checking` 时，如果 600ms 内就完成了探测，胶囊**完全不变化**（后台静默）。

```mermaid
stateDiagram-v2
    [*] --> checking
    checking --> connected: 探测与鉴权成功
    checking --> offline: 网络错误或超时
    checking --> authExpired: 401 且自动重登失败
    connected --> checking: 手动刷新 / 网络恢复 / 窗口唤醒
    connected --> authExpired: 任一请求 401 且重登失败
    offline --> checking: 重试 / 网络事件
    authExpired --> checking: 用户更新密码并重新登录
```

### 2.4 来源卡片

#### 2.4.1 DrivembyCard（主库卡，整宽）

```
┌──────────────────────────────────────────────────────────────────────┐
│ [48 mark]  Drivemby                     ● 已连接   [浏览片库] [⟳] [⋯] │ ← 48
│            user@example.com · 官方主线路 · 42 ms                      │
│ ──────────────────────────────────────────────────────────────────── │ ← 上下 16
│ ┌────────────┐ ┌────────────┐ ┌────────────┐                         │
│ │🎬 电影     │ │📺 剧集     │ │▣ 合集      │   ← 媒体库磁贴 h64        │
│ │   1,284 部 │ │   312 部   │ │   46 部    │                          │
│ └────────────┘ └────────────┘ └────────────┘                         │
│ 云盘来源  [百] 百度网盘  [鸭] 光鸭云盘  [115] 115 网盘   打开控制台 ↗  │ ← 32
│ 最后刷新 10:32                                                        │
└──────────────────────────────────────────────────────────────────────┘
```

- 卡片：`.rex-card`，圆角 14，内边距 20，悬停时**不上浮**（这是管理卡，不是内容卡）。
- **头部行**：
  - 左侧 48px `drivemby-mark` 方块，圆角 14。
  - 中间标题「Drivemby」16px 半粗；副行 12px `text-fg-muted`，内容为 `邮箱 · 线路名 · 延迟`，延迟用 `tabular-nums`，按 ≤150ms / ≤400ms / 更高分别着 success / warning / danger 色。
  - 右侧依次是 StatusPill、secondary 小按钮「浏览片库」（进入 `libraryBrowse`，`kind: "all"`）、IconButton 32 `refresh`（刷新片库：重新获取 Views、Counts 和 Latest，图标旋转）、IconButton 32 `more-h`。
- **更多菜单**：管理连接 / 切换线路 › 二级菜单（线路列表，带延迟，当前线路打勾）/ 打开 Drivemby 控制台 ↗ / 分隔线 / **退出登录**（danger，点击后弹确认框）。
- **媒体库磁贴**：数据来自 `Views`。只显示 `CollectionType` 为 `movies` 或 `tvshows` 的媒体库，另加一个虚拟「合集」磁贴（`IncludeItemTypes=BoxSet`）。
  - 磁贴高 64，最小宽 160，`repeat(auto-fill, minmax(160px, 1fr))`，间距 12，圆角 8，`bg-group`。
  - 内容：图标 20 + 库名 14 半粗 + 计数 12 `text-fg-muted`（例如「1,284 部」，计数来自 `/Items/Counts`）。
  - 悬停时边框变 `--line-strong`；点击进入对应的 `libraryBrowse`。
- **云盘来源行**：标签「云盘来源」12px `text-fg-subtle`，后面跟着 20px 来源徽记和名称（14px）。数据是前端在浏览时从 `MediaSource.Origin.Drive` 中累计识别出的来源集合，持久化缓存。末尾放 ghost 链接「打开控制台 ↗」，用系统浏览器打开 `https://drivemby.com/console`。
  - **【缺口】**公开契约里没有「已绑定云盘列表」接口。如果还没识别到任何来源，这一行显示为三个半透明（opacity .5）徽记，加文字「支持百度网盘、光鸭云盘、115 网盘 · 在控制台绑定」。
- **底部**：「最后刷新 10:32」12px `text-fg-subtle`。
- **Phase 2 预留位**：Agent 同步卡（文件夹数、视频数、已识别 / 待识别 / 未匹配、最后同步时间、立即同步）【SSOT】会插在磁贴下方，Phase 1 不渲染。

#### 2.4.2 SmbShareCard（网格）

```
┌───────────────────────────────────────┐
│ [40 ▤]  客厅 NAS · Movies    ● 已连接  │
│         \\nas.local\Movies\Video       │ ← mono 12
│ [账号密码] [:445]                       │
│                        [测试] [编辑] [⋯]│
└───────────────────────────────────────┘
```

- 网格 `repeat(auto-fill, minmax(300px, 1fr))`，间距 16。卡片最小高度 128，内边距 16，圆角 14。
- 第 1 行：40px 徽记（`folder-network`）+ 显示名 14 半粗（默认取 `主机 · 共享`）+ 右侧 StatusPill。
- 第 2 行：UNC 路径 `\\host\share\rootPath`，12px mono，`text-fg-muted`，单行截断，悬停时 Tooltip 显示全文。
- 第 3 行：认证方式 `SpecBadge`（系统凭据 / 账号密码 / 访客）；端口不是 445 时额外显示端口徽标。
- 第 4 行（右对齐）：ghost 小按钮「测试连接」（测试中显示旋转圈，结果用 Toast 和胶囊反馈）、ghost 小按钮「编辑」（打开 §2.6 弹窗的编辑模式）、IconButton `more-h`（复制 UNC 路径 / 在资源管理器中打开 / 分隔线 / 移除共享）。
- SMB 状态：`connected` / `checking` / `offline`（主机不可达）/ `authExpired`（显示为「凭据无效」，横幅按钮是「更新凭据」）。
- 网格末尾固定放一个**虚线添加卡**：同样尺寸，`border: 1.5px dashed var(--line-strong)`，居中是 `plus` 图标和「添加共享」，悬停时背景变 `--group`。
- **移除确认**：Dialog 宽 420，文案见 `library.smb.removeConfirm*`，主按钮用 danger 样式。

### 2.5 添加 / 登录 Drivemby 弹窗（`DrivembyConnectDialog`）

**宽 480**，模式有 `connect`（新建）和 `manage`（编辑，带预填）两种。

```
┌ 连接 Drivemby ──────────────────────────────── ✕ ┐
│ 使用 Drivemby 控制台中的邮箱与「播放器连接」密码登录。  │ ← 14 muted
│                                                    │
│ 服务器地址                                          │
│ [ ● 官方主线路 · drivemby.com/emby     42 ms ▾ ] [测速]│
│                                                    │
│ 邮箱                                                │
│ [ name@example.com                              ]  │
│                                                    │
│ 连接密码                                            │
│ [ ••••••••••••                              👁 ]   │
│ 在 Drivemby 控制台「播放器连接」中查看或重置。 ↗       │ ← 12 subtle
│                                                    │
│ ┌ 检查结果（测试后出现）─────────────────────────┐   │
│ │ ✓ 服务器可达   Drivemby · 版本 4.x · 42 ms     │   │
│ │ ✓ 账号验证                                     │   │
│ │ ✓ 媒体库可读取  找到 2 个媒体库                  │   │
│ └──────────────────────────────────────────────┘   │
├────────────────────────────────────────────────────┤
│ [退出登录](manage)            [测试连接]  [ 连接 ]   │
└────────────────────────────────────────────────────┘
```

**字段**

| 字段 | 控件 | 默认 / 校验 |
|---|---|---|
| 服务器地址 | 组合下拉，高 36 | 默认「官方主线路 · `https://drivemby.com/emby`」【SSOT】。下拉分组：**主线路**、**备用线路**（打开下拉时调用 `GET /System/Ext/ServerDomains` 拉取 `{name,url}`【SSOT】，加载中显示 3 行骨架）、**自定义地址…**（选中后下方展开一个 TextField）。每个选项右侧显示延迟徽标，未测速时显示「—」。必须以 `https://` 或 `http://` 开头，`http://` 会额外显示 warning 帮助文字「明文连接，凭据可能被窃听」。会自动去掉末尾的 `/` |
| 测速 | secondary 小按钮，高 36 | 对所有线路并行请求 `GET /System/Ping`，3 秒超时，逐项回填延迟；最快的一项带 `drivemby.lineFastest` 徽标，并自动选中（前提是用户还没手动选过） |
| 邮箱 | TextField `type=email`，`autocomplete=username` | 失焦时校验格式；manage 模式下可以修改 |
| 连接密码 | TextField `type=password`，带显示/隐藏切换按钮（`eye`/`eye-off`，IconButton 28） | 必填。manage 模式显示为「••••••（已保存）」占位，不改动就表示沿用已存的密码 |

**按钮与流程**

- 「测试连接」（secondary）：依次执行 ①`GET /System/Info/Public` ②`AuthenticateByName` ③`Views`，但**不保存**任何东西。检查结果面板逐行出现，每行间隔 ≥120ms，每行左侧是 16px 状态图标：等待中为 `text-fg-subtle` 圆点，进行中为旋转圈，成功为 success 勾，失败为 danger 叉。失败的那一行下面显示 12px 错误说明（§8）和修复建议，后续行保持等待态。
- 「连接」（primary）：执行同样的三步，成功后再执行保存（凭据写入 Windows Credential Manager）。
  - 按钮在 loading 时文案为「正在连接…」。
  - 成功后，按钮变成 success 色的勾，停留 600ms，然后关闭弹窗，弹出 Toast「已连接 Drivemby」。
  - 关闭后的去向：从首页引导进入的 → 留在首页，首页刷新出轨道；从资源库进入的 → 出现 DrivembyCard（入场动画 180ms）；从 shareMissing 流程间接进入的 → 返回原处。
- 「退出登录」（只在 manage 模式出现，页脚左侧 danger ghost）：二次确认后调用 `POST /Sessions/Logout`，删除凭据，**保留缓存**。
- 字段级错误显示在对应字段下方，例如 401 显示在密码框下；网络、TLS、5xx 这类全局错误显示在检查结果面板里。429 时按 `Retry-After` 把「连接」按钮禁用并倒计时（`重试（12）`）。
- 提交过程中 Esc 和 ✕ 会先弹出「放弃连接？」的轻确认 Popover；没有在提交时直接关闭。

```mermaid
stateDiagram-v2
    [*] --> editing
    editing --> probing: 测试连接 / 连接
    probing --> authenticating: 服务器可达
    probing --> failed: 网络 / TLS / URL / 5xx
    authenticating --> readingViews: 200 + AccessToken
    authenticating --> failed: 401 / 429
    readingViews --> tested: 测试模式
    readingViews --> saving: 连接模式
    saving --> success: 凭据写入成功
    success --> [*]: 600ms 后关闭
    failed --> editing: 用户修改字段
    tested --> editing
```

### 2.6 添加 / 管理本机 SMB 共享弹窗（`SmbShareDialog`）

**宽 600**，模式有 `add`、`edit`、`bind`（由 shareMissing 进入）三种。

```
┌ 添加本机 SMB 共享 ─────────────────────────────────────── ✕ ┐
│ [bind 模式横幅：Drivemby 中的片源位于 \\nas\Movies。添加…]        │
│                                                             │
│ 服务器                                                       │
│ 主机                                       端口              │
│ [ nas.local                            ]  [ 445   ]          │ ← 主机 1fr，端口 96px
│ 也可以直接粘贴 \\主机\共享 或 smb:// 地址                       │
│                                                             │
│ 身份验证                                                     │
│ [ 系统凭据 | 账号密码 | 访客 ]                                │ ← Segmented
│ 域（可选）            用户名                                  │
│ [ WORKGROUP     ]   [ neo                        ]          │
│ 密码                                                         │
│ [ ••••••••                                    👁 ]           │
│ 🔒 密码仅保存在 Windows 凭据管理器中。                          │
│                                                             │
│ 共享                                          [列出共享]      │
│ ┌──────────────────────────────────────────────────────┐   │
│ │ ☑ Movies     根路径 [ /Video        ] [浏览…]  显示名[..]│   │
│ │ ☐ TV                                                  │   │
│ │ ☐ Music                                    已添加      │   │
│ └──────────────────────────────────────────────────────┘   │
│                                                             │
│ ┌ 检查结果 ──────────────────────────────────────────────┐  │
│ │ ✓ 解析主机 192.168.1.10  ✓ 端口可达  ✓ 身份验证          │  │
│ │ ✓ 共享可读  ✓ 随机读取                                  │  │
│ └──────────────────────────────────────────────────────┘  │
├─────────────────────────────────────────────────────────────┤
│                              [测试连接]  [ 添加 1 个共享 ]    │
└─────────────────────────────────────────────────────────────┘
```

**字段与交互**

| 字段 | 规则 |
|---|---|
| 主机 | 必填。粘贴 `\\host\share\path` 或 `smb://host[:port]/share/path` 时**自动拆分**，回填到主机、端口、共享和根路径，并弹出 Toast「已识别地址」。会做规范化处理：去掉首尾空白，主机名转为小写 |
| 端口 | 数字框，宽 96，默认 `445`【SSOT】，范围 1–65535。不是 445 时，下方显示 warning 帮助文字：「非 445 端口需要系统支持自定义 SMB 端口（Windows 11 24H2 及以上）…」【SSOT】 |
| 认证方式 | SegmentedControl，三项：`system` / `password` / `guest`【SSOT】，默认 `password`。`system` 模式隐藏域、用户名和密码，并显示说明 `smb.auth.systemHelp`；`guest` 模式同样隐藏，并显示 warning 说明 `smb.auth.guestHelp`【SSOT：访客受 SMB 签名与本机策略影响，作为显式模式】 |
| 域 / 用户名 / 密码 | 只在 `password` 模式出现；域和用户名并排（1fr 2fr）。edit 模式下密码显示「已保存」占位 |
| 共享列表 | 点「列出共享」后枚举（右侧旋转圈，结果出来前显示 3 行骨架）。每行高 44：复选框 + 共享名 14 半粗。勾选后该行展开显示根路径（TextField，默认 `/`，旁边有「浏览…」）和显示名（默认 `主机 · 共享`）。已添加过的共享显示灰色「已添加」，不可勾选。枚举失败时，在列表区显示错误，同时出现「手动输入共享名」的 TextField 作为退路 |
| 根路径浏览 | 「浏览…」会在弹窗内**原地替换**内容区，变成一个文件夹选择器：顶部是面包屑，下面是文件夹行（行高 36，`folder` 图标 + 名称），页脚按钮为「选择此文件夹 / 返回」。只显示文件夹 |

**测试连接**：检查结果面板依次显示 5 项（§9 `smb.check.*`），每项单独给出成功或失败；失败时给出对应的错误文案（§8）。其中「随机读取」项会对根路径下任意一个视频文件发起 Range 请求，验证 seek 能力；没有视频文件时显示「跳过 · 未找到视频文件」（中性色）。

**保存**：主按钮文案随勾选数量变化（`smb.action.saveCount`）；保存时自动执行一次测试，测试不通过时允许「仍然保存」，这个选项以二级文本按钮的形式出现。保存成功后弹出 Toast，每个勾选的共享各生成一张卡片。

**bind 模式（由 shareMissing 进入）**：
1. 标题换成「绑定 Drivemby 片源所需的共享」；顶部显示 info 语气横幅，内容是 `smb.dialog.bindBanner`，其中的 `{path}` 用 mono 格式。
2. 用 Drivemby 返回的 `smb://` 地址预填主机、端口、共享和根路径。根路径默认取共享根 `/`，并附帮助文字：「授权整个共享可让同共享下的其他片源也能播放」。
3. 光标直接聚焦在**用户名**上；预填字段旁显示 `link` 12px 图标，表示「来自 Drivemby」。
4. 保存成功后弹窗关闭，回到详情页；片源卡切换为 success 状态「已绑定，可以播放」，持续 2 秒，然后恢复为普通片源卡，主按钮恢复为「播放」并获得焦点（§4.5）。

### 2.7 资源库的空态、加载态与错误态

| 场景 | 设计 |
|---|---|
| 首次加载 | 1 张整宽骨架卡（高 220）+ 2 张网格骨架卡（高 128） |
| 没有任何来源 | 整页 `EmptyState`，插画是原创的「云 + NAS + 胶片」线稿，标题和说明见 `library.empty.*`。下方并排放两张**行动卡**（各宽 240、高 120、圆角 14，内容为图标 + 标题 + 一行说明，悬停上浮 2px），分别是「连接 Drivemby」和「添加本机共享」 |
| Drivemby 离线 / 认证过期 | 按 §2.3 在卡片内显示横幅，磁贴和计数保留缓存值 |
| 来源配置读取失败（本地 SQLite） | 整页错误态，显示「重试」 |

---

## 3. 模块二：Drivemby 媒体目录海报墙（`LibraryBrowse`）

### 3.1 页面结构

```
┌ Topbar 52 ───────────────────────────────────────────────────────┐
│ ‹ ›  Drivemby · 电影                                         [⟳]  │
└──────────────────────────────────────────────────────────────────┘
┌ Sticky Toolbar ──────────────────────────────────────────────────┐
│ [电影|剧集|合集|全部]        [🔍 在 电影 中搜索    ] [⇅ 加入日期 ▾] │ ← 行1 56
│ (全部)(未看)(已看)(收藏)(类型 ▾)                       共 1,284 部 │ ← 行2 44
└──────────────────────────────────────────────────────────────────┘
  ┌────┐ ┌────┐ ┌────┐ ┌────┐ ┌────┐ ┌────┐
  │2:3 │ │    │ │    │ │    │ │    │ │    │   repeat(auto-fill, minmax(148px,1fr))
  └────┘ └────┘ └────┘ └────┘ └────┘ └────┘   gap 16
  片名    片名 …
  2024 · ★ 8.1
```

- 顶栏标题：`来源名 · 库名`；进入合集子视图时为 `合集名`，顶栏下方加一个 12px 面包屑「合集 › 漫威电影宇宙」，返回时恢复上一级的完整状态【SSOT】。
- 顶栏右侧放刷新 IconButton 32，等同于工具栏刷新。工具栏空间不足（<660）时，刷新按钮只出现在顶栏。

### 3.2 Sticky 工具栏

- 吸附在滚动容器顶部（`position: sticky; top: 0`），背景为 `--page`。滚动超过 4px 后显示下边线 `--line`（通过 IntersectionObserver 哨兵设置 `data-stuck`），过渡 140ms。
- **行 1**（高 56，垂直居中，控件统一高 36）：
  - 左：**库切换器** SegmentedControl，选项为「电影 / 剧集 / 合集 / 全部」。映射关系：
    - 电影 → `ParentId={moviesViewId}&IncludeItemTypes=Movie`
    - 剧集 → `ParentId={tvViewId}&IncludeItemTypes=Series`
    - 合集 → `IncludeItemTypes=BoxSet&Recursive=true`
    - 全部 → `IncludeItemTypes=Movie,Series&Recursive=true&GroupItemsIntoCollections=false`
    - 如果某个视图不存在（比如账号下没有剧集库），对应选项直接隐藏。
  - 右：**内联搜索** `SearchField`，宽 `clamp(180px, 26cqw, 320px)`，传 `SearchTerm`，防抖 300ms，并做输入法组合守卫。
  - 右：**排序下拉**，secondary 按钮高 36，内容为 `sort` 图标 + 「加入日期」+ 方向箭头。
  - 右（≥660 时）：刷新 IconButton 36。
- **行 2**（高 44）：
  - 筛选 Chip 组「全部 / 未看 / 已看 / 收藏」，四项**单选**，映射为 `Filters=IsUnplayed`、`IsPlayed`、`IsFavorite`。
  - 「类型 ▾」Chip 可多选：打开一个 Popover（宽 280，最大高 360，可滚动），数据来自 `GET /Genres?ParentId=`。类型超过 20 个时顶部出现搜索框，每项高 32、带复选框；页脚放「清除」和「完成」。选中后 Chip 文案变为「类型 · 动作 +2」。
  - 有任何非默认筛选时，末尾出现 ghost「清除筛选」。
  - 最右侧显示结果数「共 1,284 部」，12px `text-fg-subtle`，`tabular-nums`，取自 `TotalRecordCount`。
- **窄布局（<660）**：行 2 收成一个「筛选」按钮（带已选数量徽标），点击后弹出 Popover，内容与行 2 相同；搜索框宽度变为 `1fr`。

**排序菜单**【SSOT 排序键 + 能力门控】

| 选项 | `SortBy` | 默认方向 |
|---|---|---|
| 标题 | `SortName` | 升序 |
| 加入日期 | `DateCreated` | 降序（**默认**） |
| 发行日期 | `PremiereDate` | 降序 |
| 年份 | `ProductionYear,SortName` | 降序 |
| 评分 | `CommunityRating` | 降序 |
| 最近播放 | `DatePlayed` | 降序 |

- 菜单分两段：上面是排序键（单选，带勾），分隔线下面是「升序 / 降序」（单选）。
- **【缺口】**Drivemby 公开的 `SortBy` 枚举里**不含 `CommunityRating`**【SSOT 列表】。「评分」项默认显示为禁用，副文字为 `browse.sort.unsupported`；后端探测到支持时再启用。
- 排序**按库类型分别持久化**（电影、剧集、合集各存一份）【SSOT】，key 为 `rex.browse.sort.{sourceId}.{kind}`。

### 3.3 海报网格

- `display: grid; grid-template-columns: repeat(auto-fill, minmax(148px, 1fr)); gap: 16px;`【SSOT】。网格容器 `padding-top: 12px`，给合集的堆叠层留出位置。
- 分页：`Limit=60`（公开契约默认 50、最大 200；60 能被 2、3、4、5、6 整除，末行更整齐），按 `StartIndex` 递增。
- **无限滚动**：在网格末尾放哨兵，`IntersectionObserver` 设 `rootMargin: 800px`，触发时在网格末尾**追加 12 张骨架海报**，数据返回后原位替换（不跳动）。
- 加载失败时，末尾显示一行「加载失败 · 重试」（ghost 按钮），已加载的内容保留。
- 全部加载完后，底部显示「已显示全部 1,284 部」（12px `text-fg-subtle`，居中，上下各 24）。
- 条目超过 600 时，建议启用行级虚拟化（按列数计算行高）。Phase 1 可以先不做，但 DOM 结构要预留成「行」可替换的形式。

### 3.4 `PosterCard` 规格

```
┌──────────────┐  ← 圆角 14，1px --line，overflow hidden
│[▣ 合集·8]  ✓ │  ← 左上合集徽标 / 右上已看勾或未看集数
│              │
│     2:3      │
│              │
│▔▔▔▔▔▔▔▔▔░░░░ │  ← 进度条 3px，左右底各内缩 8px
└──────────────┘
 片名（14/20 半粗，单行截断）        ← 上边距 8
 2024 · ★ 8.1  /  3 季  /  合集 · 8 部（12 muted）
```

| 元素 | 规格 |
|---|---|
| 图片 | `Primary`，请求宽度为渲染宽度 × DPR，取整到 200/300/400 三档（`maxWidth` 参数）。`object-fit: cover`。加载前显示 `bg-group`，中央是片名首字（28px，`text-fg-subtle`）；`onload` 后淡入 180ms；加载失败时显示 `film` 32px 图标 + 片名（12px，最多 3 行），居中 |
| 已看 | 右上角距边 8px，20px 圆形，`bg-accent`，内放 `check` 12px（`text-on-accent`），条件为 `UserData.Played` |
| 剧集未看数 | 如果服务端返回 `UserData.UnplayedItemCount`，在同一位置显示胶囊（高 20，左右 6，`bg-accent text-on-accent`，11px）；字段缺失就不显示 |
| 进度 | 当 `0 < PlayedPercentage < 100` 或 `PlaybackPositionTicks > 0` 时显示。底部加 `linear-gradient(to top, rgb(0 0 0/.45), transparent 32%)` 托底，进度条轨道用 `rgb(255 255 255/.28)` |
| 评分 / 年份 | 放在说明行：`ProductionYear` · `★ CommunityRating`（星号用 `--warning` 色，保留 1 位小数）。哪个字段没有就省略哪个，中间的 `·` 也一起省略 |
| 剧集 | 说明行显示「n 季」（来自 `ChildCount`，没有就省略） |
| **合集** | 左上角徽标 `▣ 合集 · 8`（高 20，`bg-[--media-scrim] text-white`，11px，`stack` 12px 图标）。**堆叠视觉**：卡片后面有两层伪元素，`::before` 为 `top:-6px; left:8px; right:8px; height:100%; border-radius:14px; background:var(--group); border:1px solid var(--line)`，`::after` 为 `top:-11px; left:16px; right:16px; opacity:.6`，同样的样式。说明行显示「合集 · 8 部」 |
| 悬停 | `transform: translateY(-3px)`；边框变 `--line-strong`；阴影 `0 10px 24px -8px rgb(0 0 0/.35)`；深色下额外加 `inset 0 0 0 1px rgb(255 255 255/.06)` 细高光；图片 `filter: brightness(1.04)`。合集的堆叠层同步上移 3px。时长 140ms |
| 悬停快捷播放 | 只对**电影或单集**生效：右下角距边 8px，出现 36px 圆形 `rex-glass` 播放按钮，带 `play-fill` 16 图标，淡入 140ms。点击直接播放，有进度就续播（`stopPropagation`）。剧集和合集不显示 |
| 键盘焦点 | `:focus-visible` 表现同悬停，外加 `--focus-ring`。网格内支持方向键移动焦点（roving tabindex），Enter 打开 |
| 点击 | Movie / Series → 入栈 `detail`；BoxSet → 入栈 `libraryBrowse`（`boxSetId`） |
| 右键菜单 | 播放 / 查看详情 / 分隔线 / 加入（移出）待看 / 收藏（取消收藏）/ 标记已看（未看） |

### 3.5 状态

| 场景 | 设计 |
|---|---|
| 首次加载 | 3 行骨架海报（列数按容器宽度计算），带 2 行说明骨架（宽 75% 和 45%） |
| 切换库、排序或筛选 | **保留旧网格**，透明度降到 .5（过渡 140ms），工具栏刷新图标旋转；数据返回后替换，并 `scrollTop=0` |
| 库为空 | `EmptyState`：`browse.empty.library*` |
| 筛选为空 | `EmptyState`：`browse.empty.filtered` + 按钮「清除筛选」 |
| 搜索为空 | `EmptyState`：`browse.empty.search` + 按钮「清除搜索」 |
| 请求错误 | §1.8 错误态；有缓存时显示离线横幅 |
| 认证过期 | 页面顶部 danger 横幅「登录已过期 · 重新登录」，缓存的网格仍可浏览 |

---

## 4. 模块三：影视详情页（`MediaDetail`，Phase 1 可玩闭环版）

### 4.1 页面骨架

```
┌──────────────────────────────────────────────────────────────────┐
│ ‹ (glass 32)                                    (glass 32) ⋯     │ ← 透明顶栏，叠在 Hero 上
│                                                                  │
│            Backdrop 全出血 · 高 clamp(300px, 43cqw, 520px)         │
│  ░ 氛围色层  ░ 页面色纵向渐变  ░ 左侧文字遮罩                        │
│                                                                  │
│  [Logo 或 40px 片名]                                              │
│  2024 · PG-13 · 2小时46分 · 科幻 / 冒险           ★ 8.1             │
│  简介两行……………………………………………………………… 展开                         │
├──────────────────────────────────────────────────────────────────┤ ← Hero 底边融入 --page
│  [▶ 继续播放 · 剩 58 分钟 ▾]  [🔖] [♡] [✓] [⋯]                    │ ← 操作行，上边距 20
│  ┌ 片源卡 ─────────────────────────────────────────────────────┐ │ ← 上边距 16，宽 min(100%,640)
│  │ [百] 百度网盘 · Dune.Part.Two.2024.2160p…mkv   [切换 (3) ▾]  │ │
│  │ 4K  DV  HEVC  TrueHD 7.1  Atmos  MKV  62.4 GB  直链          │ │
│  └─────────────────────────────────────────────────────────────┘ │
│                                                                  │ ← 32
│  剧集                                         共 10 集 · 已看 4   │
│  (第 1 季•)(第 2 季)(特别篇)                                       │
│  ┌──────┐ 第 3 集 · 47 分钟 · 2024-03-08    [正在观看]       ⋯    │
│  │16:9  │ 标题                                                    │
│  └▔▔▔░░┘ 简介两行……                                              │
│  …                                                               │
│  相似作品（可选，海报轨道）                                          │
└──────────────────────────────────────────────────────────────────┘
```

- 详情页**不使用**常规实色顶栏。顶栏是透明叠层（高 52），左侧为返回 IconButton 32（`rex-glass`），右侧为更多 IconButton 32（`rex-glass`）。
- 用一个 IntersectionObserver 哨兵观察 Hero 底边。滚过 Hero 后，顶栏切换为实色 `--surface` 加下边线，并淡入片名（16px 半粗），过渡 180ms【SSOT：滚动经过 Hero 后恢复常规主题顶栏】。
- 内容区左右边距按 §1.4；Hero 的背景图片全出血（贴满主内容区宽度），文字和其他内容对齐页边距。

### 4.2 Hero 氛围区

**高度** `clamp(300px, 43cqw, 520px)`【SSOT】，依赖 `@container/main`。

**分层**（自下而上）：

| 层 | 内容 |
|---|---|
| L0 底色 | `--page` |
| L1 背景图 | `Backdrop[0]`；没有时用 `Primary`，并做 `object-fit: cover`、`filter: blur(24px) saturate(1.2)`、`scale(1.15)` 作为降级。`object-position: center 25%`。加载完成后淡入 240ms |
| L2 页面色纵向渐变 | `linear-gradient(to top, var(--page) 0%, color-mix(in srgb, var(--page) 88%, transparent) 22%, color-mix(in srgb, var(--page) 40%, transparent) 55%, transparent 80%)` |
| L3 左侧文字遮罩 | `linear-gradient(to right, color-mix(in srgb, var(--page) calc(var(--veil) * 100%), transparent) 0%, transparent 62%)`。`--veil` 默认 `.70`，取值见下方「对比度自适应」 |
| L4 氛围色层 | `radial-gradient(ellipse 70% 80% at 18% 85%, rgb(var(--ambient) / .22), transparent 70%)`【SSOT 最大透明度 .22】。还会向下溢出到页面 120px，用 `mask-image` 渐隐，让 Hero 和下方内容自然衔接 |
| L5 文字内容 | 贴底，底部内边距 24，最大宽度 `min(720px, 62%)`；窄布局下占满宽度 |

**动态取色**【SSOT】：
1. 把封面缩放到 `48×48`，跳过 alpha < 128 的像素，按 12 个色相 × 3 档饱和度分桶，排除极暗（L<.08）和极亮（L>.92）的像素，选「像素数 × 饱和度权重」最大的桶，取桶内平均色作为 `--ambient`（RGB 三元组）。
2. 结果按 `itemId + ImageTag` 缓存（内存 + `localStorage`，LRU 500 条）。
3. 采样失败或图片缺失时，`--ambient` 取 `--accent` 的 RGB，并把透明度降到 `.10`。
4. **【缺口】跨域污染**：Drivemby 图片可能 302 到 CDN，前端 canvas 读取像素会被浏览器拦截（canvas 被污染）。**建议由 Rust 提供 `image_palette(sourceId, itemId, imageType, tag)` 命令**，返回 `{ambient:[r,g,b], luminanceBL:number}`，前端不直接读图片像素。

**对比度自适应**【SSOT 4.5:1】：Rust 或取色模块同时返回左下文字区域（宽 60%、高 45% 的范围）的平均亮度 `luminanceBL`。前端把它与 L2、L3 遮罩合成后，计算合成背景与 `--text` 的对比度：
- 对比度 ≥4.5 时，`--veil=.70`；
- 不足时依次尝试 `.80` → `.90`；
- 仍不足时，在文字块后面加一层 `--page` 的 40% 衬底（圆角 20，内边距 16），作为最终兜底。

**文字块**：

| 元素 | 规格 |
|---|---|
| 标题 | 有 `Logo` 图时显示 Logo（最大高 120，最大宽 `min(420px, 80%)`，`object-fit: contain`，左下对齐），并给出 `aria-label` 为片名；没有 Logo 时显示 40px 粗体片名，最多 2 行 |
| 元数据行 | 上边距 12，14px `text-fg-muted`，`·` 分隔：年份（剧集显示为 `2016–2025`）· 分级（`OfficialRating`，有才显示，带 1px 边框徽标）· 时长（`RunTimeTicks` 换算，如「2小时46分」；剧集显示「n 季」）· 类型（前 3 个，用 `/` 连接） |
| 评分 | 同行右侧或下一行，`★ 8.1`，只显示有数据的来源【SSOT】 |
| 简介 | 上边距 12，14/22，`-webkit-line-clamp: 2`。文本超过 2 行时，在行尾显示「展开」文本按钮（`text-accent`）；展开后完整显示，按钮变为「收起」，过渡 `max-height` 180ms。没有简介时整块省略 |

**窄布局（<660）**：Hero 高度不变，但文字块移到图片下方（Hero 只保留图片和渐变），Logo 最大高度改为 80。

### 4.3 操作行

上边距 20，`display: flex; gap: 12px; flex-wrap: wrap`。Hero 区内的按钮底色用 `color-mix(in srgb, var(--surface) 72%, transparent)` 加 `backdrop-filter: blur(14px)`（主窗口内允许毛玻璃）。

**主播放按钮（SplitButton）**：高 40，最小宽 148，圆角 8，`bg-accent text-on-accent`。

| 状态 | 文案 / 图标 | 说明 |
|---|---|---|
| `idle-play` | `play-fill` 播放 | 没有进度的电影 |
| `idle-resume` | `play-fill` 继续播放 · 剩 58 分钟 | 按钮内底部有 2px 进度条（轨道 `on-accent/.30`，填充 `on-accent`）。Tooltip 为「从 1:12:30 继续」 |
| `idle-episode` | `play-fill` 播放 S1E3 / 继续 S1E3 · 12:04 | 剧集取 `NextUp` 或继续观看中的单集 |
| `preparing` | 16px 旋转圈 + 准备中… | 调用 `playback_resolve` 期间；超过 8 秒后文案变为「仍在准备…」，并出现「取消」 |
| `bindRequired` | `folder-network` 绑定共享后播放 | shareMissing 时，点击打开 SMB 绑定弹窗（§2.6 bind 模式） |
| `failed` | `refresh` 重试播放 | 解析失败；按钮旁边出现 12px danger 错误文字（§8） |
| `unaired` | 尚未播出（禁用） | 剧集还没开播 |

- **右侧下拉段**（宽 32，与主体之间有 1px `on-accent/.25` 分隔线）只在有进度或有多个片源时出现。菜单项：从头播放 / 选择片源…（打开 §4.4 的选择层）。
- **签名链接失效**：`errors.linkExpired` 场景下前端**自动重新解析一次**，按钮保持 `preparing`，不提示用户；第二次仍失败才进入 `failed`。

```mermaid
stateDiagram-v2
    [*] --> idle
    idle --> preparing: 点击播放
    preparing --> playing: 解析成功 → player_open_window
    preparing --> bindRequired: share_missing
    preparing --> failed: 其他错误
    preparing --> preparing: link_expired 自动重试 1 次
    bindRequired --> idle: SMB 绑定成功（2s 成功态）
    failed --> preparing: 重试
    playing --> idle: playback://session-ended（刷新进度）
```

**次级操作按钮**：40×40 IconButton，圆角 8，带 1px `--line` 边框。

| 按钮 | 未激活 / 激活 | 交互 |
|---|---|---|
| 待看 | `bookmark` / `bookmark-fill`（`text-accent`，`bg-accent-soft`） | 见 §4.6 票根 |
| 收藏 | `heart` / `heart-fill`（`text-danger`） | 乐观切换；图标做 `scale 1→1.18→1` 的 160ms 脉冲（减弱动效时取消）；Toast「已收藏」或「已取消收藏」带撤销；失败时回滚并提示 `watch.toast.syncFailed` |
| 已看 | `check-circle` / `check-circle-fill`（`text-success`） | Tooltip 写明 `detail.markPlayedHint`（「将清除续播进度」）【SSOT：已看会清空续播位置】。剧集点击时先弹确认 Popover：「将全部 24 集标记为已看？」 |
| 更多 | `more-h` | 菜单：从头播放 / 选择片源… / 复制片名 / 在 Drivemby 网页中打开 ↗（如果有对应链接）/ 媒体信息 |

每个按钮下方**不放**文字标签（Rex 只用图标），Tooltip 文案随状态切换（如「加入待看」和「移出待看」）。

### 4.4 片源卡（`SourceCard`）与选择层

**数据来源**：剧集取当前目标单集，电影取作品本身，用 `PlaybackInfo` 或详情里的 `MediaSources`。默认片源为用户上次为此作品选择的那个（本地持久化 `rex.source.pref.{sid}.{itemId}`），否则取第一个。

```
┌───────────────────────────────────────────────────────────────┐
│ [36 徽记]  百度网盘 · Dune.Part.Two.2024.2160p.UHD…mkv  [切换(3)▾]│ ← 14 半粗，文件名截断
│            [4K][DV][HEVC][TrueHD 7.1][Atmos][MKV][62.4 GB][直链] │ ← SpecBadge，上边距 6，间距 6
└───────────────────────────────────────────────────────────────┘
```

- 卡片：`.rex-card`，内边距 12×16，最小高 64，宽 `min(100%, 640px)`，圆角 14。
- **标题行**：`Origin.Drive`（经 §1.6 映射为显示名）· `Origin.FileName`（没有就用 `MediaSource.Name`）。中间截断，保留扩展名，例如 `Dune.Part.Two…2160p.mkv`；悬停 Tooltip 显示完整路径（`Origin.Directory/FileName`）。
- **徽标推导**（由 `MediaStreams` 计算，缺失的值整个徽标省略）【SSOT】：

| 徽标 | 推导规则 |
|---|---|
| 分辨率 | 视频流 `Width`：≥3800 为 `4K`，≥1900 为 `1080p`，≥1260 为 `720p`，其余为 `SD`（强调型） |
| 动态范围 | `VideoRangeType` 包含 `DOVI` 为 `DV`；`HDR10Plus` 为 `HDR10+`；`HDR10` 为 `HDR10`；`HLG` 为 `HLG`；SDR 不显示（强调型） |
| 视频编码 | `hevc/h265` 为 `HEVC`，`h264/avc` 为 `H.264`，`av1` 为 `AV1` |
| 音频 | 默认音轨 `Codec` 映射为 `TrueHD`/`DTS-HD MA`/`DTS`/`DD+`/`DD`/`AAC`，后接 `ChannelLayout`（`7.1`/`5.1`），如 `TrueHD 7.1` |
| Atmos | `Profile` 或 `DisplayTitle` 中包含 `Atmos` 时显示（强调型） |
| 容器 | `Container` 转大写 |
| 大小 | `Size`（十进制字符串，按 GB/MB 显示，保留 1 位小数） |
| 码率 | 视频流 `BitRate`，以 Mbps 显示（有才显示） |
| 类型标记 | HTTP 直链为 `直链`（`bg-accent-soft`）；SMB 已匹配时为 `本机共享 · {显示名}`（`bg-success-soft text-success`）；SMB 未匹配时整张卡切换为 §4.5 的引导卡 |

- **切换按钮**：只有 `MediaSources.length > 1` 时出现，ghost 小按钮「切换 (3) ▾」。
- **选择层（`SourcePicker`）**：Popover，`rex-glass`，宽 440，最大高 420，圆角 14，内边距 6，锚定在片源卡右下方。
  - 内容按 Drive 分组，组头为 12px `text-fg-subtle`。每行高 64，结构与卡片相同但更紧凑，左侧是单选圆点，当前选中项有 `bg-accent-soft` 背景。
  - shareMissing 的片源仍然可选，但行尾带 warning `alert-triangle` 图标和文字「需绑定共享」。
  - 页脚 12px 文案 `detail.source.pickerRemember`。
  - 支持方向键和 Enter；选中后关闭 Popover 并持久化选择，片源卡做 140ms 交叉淡入。
- **技术媒体信息**（可选，Phase 1 推荐做）：片源卡下方放一个「媒体信息 ▸」折叠行，展开后按视频、音频、字幕三组列出字段（2 列 `dl`，12px）【SSOT：默认折叠】。

### 4.5 shareMissing 引导卡（以及共享离线、凭据无效）

判定条件：`playback_resolve` 返回 `share_missing`，或者详情加载时预检发现 `MediaSource.Path` 是 `smb://` 且不匹配任何本机共享【SSOT `library.drivemby.shareMissing`】。**建议在详情加载时就预检**，这样用户点击播放之前就能看到引导，而不是点了才失败。

```
┌─────────────────────────────────────────────────────────────────┐ ← bg --warning-soft
│ [32 ⚠▤]  需要绑定本机共享才能播放                                   │   border warning 35%
│          此片源存储在 SMB 共享 \\nas.local\Movies 中，本机尚未添加    │   圆角 14，内边距 16
│          该共享或其凭据。                                           │
│          ┌──────────────────────────────────────────┐            │
│          │ smb://nas.local:445/Movies/Video/Dune…mkv │ [⧉]        │ ← mono 12，bg surface/60
│          └──────────────────────────────────────────┘            │
│          [ 绑定共享 ]  [使用其他片源 (2)]  复制路径                   │ ← 上边距 12
└─────────────────────────────────────────────────────────────────┘
```

- 引导卡替换片源卡的位置，宽度相同。
- 首次出现时，左边框做一次 `--warning` 色的 600ms 脉冲（减弱动效时取消）。用户点击处于 `bindRequired` 状态的主按钮时，页面会把引导卡滚动到可视区，再脉冲一次，然后打开绑定弹窗。
- **「绑定共享」**（primary 小按钮）：打开 `SmbShareDialog` 的 bind 模式（§2.6），把解析出的 `host`、`port`、`share`、`path` 传进去。
- **「使用其他片源 (n)」**：只在还有非 SMB 片源或已匹配片源时出现；点击直接切换到第一个可播片源。
- **「复制路径」**：ghost，复制原始 `smb://` 地址，并弹出 Toast「已复制」。
- **绑定成功的回流**：卡片变为 success 语气（`bg-success-soft`，图标为 `check-circle-fill`），标题「已绑定，可以播放了」，副行显示共享显示名；2 秒后交叉淡入为普通片源卡（类型标记为 `本机共享 · 客厅 NAS · Movies`）。主按钮恢复为播放或继续状态，并 `focus()`。

**同族变体**：

| 变体 | 语气 | 标题 / 动作 |
|---|---|---|
| `shareOffline`（已配置但主机不可达） | danger | 「共享暂时无法访问」；动作：重试（重新解析）/ 编辑共享 / 使用其他片源 |
| `shareAuthFailed`（凭据被拒） | danger | 「共享凭据无效」；动作：更新凭据（打开 edit 模式并聚焦密码）/ 使用其他片源 |
| `sharePathDenied`（路径不在授权根路径内） | warning | 「此片源不在已授权的路径内」；动作：调整根路径（打开 edit 模式，并把根路径预改为共享根） |

### 4.6 待看票根微动效（`WatchlistTicket`）

**触发**：点击待看按钮 → 按钮图标立即切换为 `bookmark-fill`（乐观更新），同时发出 `POST WatchlistItems`。**服务端返回成功后才播放票根动画**；失败时回滚图标，并弹出 danger Toast【SSOT：成功写入才触发动效，移出只更新状态】。如果请求超过 300ms 还没返回，按钮图标位置显示 14px 旋转圈。

**票根视觉**（竖向「观影凭证」，原创设计）：

```
   ┌──────────────┐  148 × 220，圆角 14，bg --surface，阴影 --glass-shadow
   │ 观影凭证      │  ← 10px 字距 .12em text-fg-subtle（en: ADMIT ONE）
   │ ┌──┐         │
   │ │海│ 沙丘：   │  ← 海报 44×66 圆角 6 + 片名 14 半粗，最多 2 行
   │ │报│ 第二部   │
   │ └──┘ 2024 ★8.1│  ← 12 muted
   ├ ◖- - - - - -◗ ┤  ← 撕线：虚线 + 两侧半圆缺口（径向渐变遮罩，直径 14）
   │ ║│║║│║│║║│║  │  ← 原创条码：repeating-linear-gradient，96×28，--text 色
   │ No. 7F3A21    │  ← 10px mono，取 itemId 后 6 位
   └──────────────┘
   顶部 20% 叠加 --ambient 氛围色（透明度 .18），与 Hero 呼应
```

**位置**：通过 Portal 渲染，水平中心对齐待看按钮，底边位于按钮顶部上方 12px；距窗口边缘不足 16px 时做 clamp 偏移。

**时间线**【SSOT 180 / 1400 / 160】：

| 阶段 | 时长 | 变换 |
|---|---|---|
| 入场 | 180ms，`--ease-emphasized` | `translateY(24px) scale(.6) rotate(-6deg) opacity:0` → `translateY(0) scale(1) rotate(-2deg) opacity:1`，`transform-origin: bottom center` |
| 停留 | 1400ms | 轻微漂浮 `translateY(0 → -2px)`，`ease-in-out` |
| 退出 | 160ms，`--ease-standard` | `translateY(-16px) scale(.96) opacity:0` |

- 票根 `pointer-events: auto`，点击可提前退出；其余区域不拦截操作。
- 动画同时弹出 Toast「已加入待看」带「撤销」。撤销时调用 `DELETE WatchlistItems`，按钮恢复，票根**不会**反向重播。
- **移出待看**：只切换图标，弹出 Toast「已移出待看 · 撤销」，没有票根。
- **减弱动效**：不渲染票根，只弹出 Toast，Toast 左侧图标换成 16px 的迷你票根图标。
- 快速连续点击时：第二次点击会取消尚未完成的第一次请求的动画（按代次号丢弃），状态以最后一次为准。

### 4.7 剧集：分季 Tab 与分集列表

**区块头**：「剧集」20px 半粗，右侧是「共 10 集 · 已看 4」（12px `text-fg-subtle`，`tabular-nums`）。

**分季 Tab**：区块头下方 12px，可横向滚动（两端有 24px 渐隐遮罩），Tab 之间间距 8。
- Tab 高 32，左右 14，全圆角，14px 中粗。默认 `text-fg-muted`，悬停 `bg-group`；选中 `bg-accent-soft text-accent`。
- 文案：`第 1 季` / `Season 1`；`IndexNumber=0` 显示为「特别篇」，并**排在最后**。
- **正在观看标记**：`NextUp` 或续播单集所在的季，Tab 文案右侧有 6px `--accent` 圆点。
- **默认季**：上次在这部剧选择的季（`rex.detail.season.{sid}.{seriesId}`）→ 正在观看的季 → 第 1 季【SSOT：分季切换后保留当前季】。
- 键盘：Tab 组是 `role="tablist"`，左右方向键切换。

**分集行（`EpisodeRow`）**：

```
┌──────────────────────────────────────────────────────────────────┐ 行内边距 8，圆角 14
│ ┌────────────┐  第 3 集 · 47 分钟 · 2024-03-08   [下一集]       ⋯ │ ← 12 muted tabular
│ │   16:9     │  沙丘之子                                         │ ← 14 半粗，单行
│ │  176×99  ✓ │  保罗在沙漠中……（简介 12/18 muted，2 行）          │
│ └▔▔▔▔▔░░░░░░┘                                                    │ ← 缩略图底部进度 3px
└──────────────────────────────────────────────────────────────────┘
```

| 元素 | 规格 |
|---|---|
| 行 | 网格 `176px 1fr auto`，列间距 16，行间距 4。悬停背景 `color-mix(in srgb, var(--group) 60%, transparent)`，过渡 140ms。**整行点击即播**【需求】 |
| 缩略图 | 16:9，宽 176（窄布局 128），圆角 8。图片取单集 `Primary`（剧照）【SSOT】；没有时用剧集 Backdrop 加居中的大号集号（28px，`text-white/80`，`--media-scrim` 底） |
| 悬停播放 | 缩略图中心淡入 36px `rex-glass` 圆形 `play-fill` 按钮 |
| 解析中 | 缩略图中心换成旋转圈，整行 `aria-busy` |
| 进度 | 缩略图底部 3px，全宽（贴底，不内缩），轨道 `rgb(255 255 255/.28)` |
| 已看 | 缩略图右上角 18px `bg-accent` 勾；集号行前缀加 `check` 12px（`text-success`） |
| 集号行 | 「第 3 集」，多集合并时为「第 3–4 集」（`IndexNumberEnd`）；接着是 `· 47 分钟 · 2024-03-08`，缺什么省略什么 |
| 状态徽标 | 当前续播集显示「正在观看」，NextUp 集显示「下一集」；`bg-accent-soft text-accent`，高 20，11px |
| 未播出 | `PremiereDate` 在未来：整行透明度 .55，集号行显示「12月8日播出」，**不可播放**（点击无效，cursor 为 default） |
| 更多 | 右侧 IconButton 28 `more-h`，悬停或聚焦时显示；菜单：播放 / 从头播放（有进度时）/ 标记已看（未看）/ 选择片源… |

**状态**：切换季时如果有缓存就直接显示；没有缓存时显示 4 行骨架，旧列表在 .5 透明度下保留到新数据到达。某一季加载失败时，只在该季区域显示错误态和重试；本季为空时显示 `detail.seasonEmpty`。

### 4.8 附属区块（Phase 1 可选）

- **相似作品**：`GET /Items/{id}/Similar`，用海报轨道（§6.1 Rail，卡宽 142）展示，标题为「相似作品」。为空时整块省略。
- 演职员、预告、合集归属等区块留给 Phase 4，Phase 1 不预留空位。

### 4.9 详情页状态

| 场景 | 设计 |
|---|---|
| 首次加载 | Hero 骨架：`bg-group` 渐变 + 标题骨架（宽 40%，高 40）+ 元数据骨架（宽 30%）+ 2 行简介骨架；操作行显示 4 个按钮骨架；片源卡骨架 |
| 从海报墙进入 | **复用列表里已有的数据**：先用 `Primary`、片名、年份渲染 Hero，背景图和其他字段异步补齐，避免整页骨架 |
| 404 | 整页 `EmptyState`：`detail.error.notFound` + 「返回」 |
| 网络错误 | 有缓存时显示离线横幅；没有缓存时显示错误态和重试 |

---

## 5. 模块四：追剧视图（`Watch`）

### 5.1 侧栏映射【SSOT 顺序与条件】

| 侧栏项 | Phase 1 路由 | 内容 |
|---|---|---|
| 在看 / Watching | `watching` | 继续观看 + 下一集；顶栏入口「播放历史」 |
| 日历 / Calendar | `calendar` | 占位空态 `watch.calendar.placeholder` |
| 待看 / WatchList | `watchlist` | 海报墙 |
| 收藏 / Favorites | `favorites` | 海报墙 |
| 订阅 / Subscription | — | **隐藏**（没有配置订阅服务）【SSOT】 |
| 下载 / Download | — | **隐藏**（没有下载记录）【SSOT】 |
| （二级）播放历史 | `history` | 从「在看」顶栏和「我的」页入栈进入 |

Drivemby 未连接时，追剧各页统一显示 §6.2 的引导空态卡（紧凑版）。

### 5.2 在看（Watching / Continue Watching）

**顶栏**：标题「在看」；右侧依次是 ghost 小按钮 `clock` 播放历史（入栈 `history`）、刷新 IconButton 32。

**区块 1：继续观看**：数据来自 `GET /Users/{uid}/Items/Resume?Limit=48`。

- 网格 `repeat(auto-fill, minmax(240px, 1fr))`，间距 16（基准卡尺寸 `240×135`【SSOT】）。

```
┌──────────────────────────────┐ 圆角 14，overflow hidden
│                          [⋯] │ ← 悬停显示 28 glass
│            16:9              │
│           ( ▶ )              │ ← 悬停显示 44 glass 播放
│ 剩余 23 分钟                  │ ← 12 白色中粗 + text-shadow，左下距边 10
│▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔░░░░░░░░░░░░░│ ← 4px 贴底全宽
└──────────────────────────────┘
 绝命毒师                          ← 14 半粗，上边距 8
 S2 · E4 · 黑色星期五               ← 12 muted（电影：2024 · 2小时46分）
```

| 元素 | 规格 |
|---|---|
| 图片 | 单集取 `Primary`（剧照），没有时取剧集的 `Backdrop`/`Thumb`；电影取 `Backdrop`，没有时取 `Primary` 并居中裁切 |
| 底部托底 | `linear-gradient(to top, rgb(0 0 0/.6), transparent 45%)` |
| 剩余时长 | `RunTimeTicks - PlaybackPositionTicks`，换算为「剩余 23 分钟」或「剩余 1 小时 05 分」 |
| 进度 | 4px，贴底全宽，轨道 `rgb(255 255 255/.24)` |
| **点击图片** | **一键续播**：直接调用 `playback_resolve` 并从当前位置开始；卡片中心显示旋转圈 |
| 点击标题 | 进入详情（剧集打开 Series 详情，并定位到该季） |
| 悬停 | 上浮 3px + 边框高光，同 PosterCard |
| 右键 / ⋯ 菜单 | 继续播放 / 从头播放 / 查看详情 / 分隔线 / 标记已看 / **从继续观看中隐藏** |

**隐藏（`HideFromResume`）**：
- 乐观执行：卡片做移除动画（opacity→0、scale→.96，180ms），之后其余卡片通过 FLIP 重排（240ms）。
- 弹出 Toast「已从继续观看中隐藏」带「撤销」。撤销时调用 `Hide=false`【SSOT：保留进度】，卡片回到原位置并淡入。
- 请求失败：卡片回到原位置，弹出 danger Toast `watch.toast.syncFailed`。

**标记已看**：乐观移除，Toast「已标记为已看」。**不提供撤销**，因为服务端已经清空续播位置，无法恢复【SSOT】。菜单项下方有 12px 副文字「将清除续播进度」。

**区块 2：下一集（Up Next）**：数据来自 `GET /Shows/NextUp?Limit=24`（已排除继续观看中的重复项【SSOT】）。卡片结构与继续观看相同，但**没有进度条**，左下角文字改为「下一集」徽标；点击图片直接播放该集。为空时整块隐藏。

**空态**：两个区块都为空时，显示整页 `EmptyState`，插画为原创「空胶片盒」，文案见 `watch.empty.watching.*`，按钮「浏览资源库」。

**加载**：继续观看显示 1 行骨架（列数自适应），下一集显示 1 行骨架。

### 5.3 待看（WatchList）与收藏（Favorites）

两页结构相同，复用 `PosterGrid` 和 `PosterCard`。

- **顶栏**：标题加右侧刷新。
- **工具栏**（与 §3.2 同样的 sticky 规则，只有一行，高 56）：
  - 左：类型切换 SegmentedControl「全部 / 电影 / 剧集」。
  - 右：排序下拉，选项为加入时间（待看用 `DateWatchlisted`、收藏用 `DateCreated`，降序为默认）/ 标题 / 年份。
  - 右端显示计数。
- **数据**：
  - 待看：`GET /Users/{uid}/Watchlist`（默认 `DateWatchlisted / Descending`【SSOT】）。
  - 收藏：`GET /Users/{uid}/Items?IsFavorite=true&Recursive=true&IncludeItemTypes=Movie,Series`。
- **移除入口**：悬停或聚焦时，卡片右上角出现 28px `rex-glass` 圆形按钮（待看用 `bookmark-fill` 图标，悬停时变成 `close`；收藏用 `heart-fill`，同样悬停变 `close`），`aria-label` 为「移出待看」或「取消收藏」。右键菜单也有对应项。
- **即时移除与同步反馈**：

| 阶段 | 表现 |
|---|---|
| 点击移除 | 卡片**立即**做移除动画（180ms），网格 FLIP 重排；Toast「已从待看移除 · 撤销」 |
| 请求进行中 | 不阻塞操作；请求超过 300ms 时，Toast 左侧图标换成旋转圈，文案追加「正在同步…」 |
| 同步成功 | Toast 图标变成 success 勾（如果 Toast 还在显示） |
| 撤销 | 立即在原索引位置恢复卡片（淡入 180ms），并发出 `POST` 重新加入。如果原 `DELETE` 还没返回，就排在它之后执行 |
| 同步失败 | 卡片回到原索引位置，并给它的边框加 600ms `--danger` 脉冲；弹出 danger Toast「无法同步到 Drivemby，已恢复」 |

- **空态**：
  - 待看：插画为原创「空票夹」，文案见 `watch.watchlist.empty.*`。
  - 收藏：插画为原创「空心形」，文案见 `watch.favorites.empty.*`。
  - 按类型筛选后为空：显示「没有符合条件的影片」。

### 5.4 播放历史（History）

**顶栏**：标题「播放历史」，返回按钮可用；右侧是 `SearchField`（宽 240，传 `SearchTerm`）和 danger ghost 小按钮「清空历史」。

**数据**：`GET /Users/{uid}/PlaybackHistory?Limit=50&Cursor=`，按 `NextCursor` 无限滚动【SSOT】。

**时间线布局**：

```
今天 ───────────────────────────────────────────── ← sticky 日期头 36，12 半粗 subtle
┌────────┐ 绝命毒师                       20:14–21:02    ⟲  🗑 │ ← 行高 72，悬停显示操作
│ 16:9   │ S2 · E4 · 黑色星期五             观看 64%            │
│112×63  │ 🖥 此设备 · Rex for Windows · [百] 百度网盘           │
└▔▔▔▔░░░┘
昨天 ─────────────────────────────────────────────
…
```

| 元素 | 规格 |
|---|---|
| 日期分组 | 按 `StartedAt` 的本地日期分组：「今天」「昨天」「12月2日 星期三」（en：`Wed, Dec 2`）；跨年时加上年份。日期头 `position: sticky; top: 0`，背景 `--page`，下边线 `--line` |
| 行 | 网格 `112px 1fr auto`，列间距 16，内边距 8×12，圆角 14，悬停背景 `group/60` |
| 缩略图 | 16:9 112×63，圆角 8，底部 3px 进度条（`PlayedPercentage`） |
| 标题 | 14 半粗：`Name`（单集为剧名），第 2 行 12 muted 为季集和集标题 |
| 设备行 | 12 `text-fg-subtle`：设备图标（按 `Client`/`DeviceName` 推断 desktop、phone、tv 或 browser）+ `DeviceName`（如果 DeviceId 等于本机，显示为「此设备」）· `Client` · 20px 来源徽记 + `SourceName` |
| 右列 | 宽 140，右对齐，`tabular-nums`：起止时间 `20:14–21:02`（12 muted）；第 2 行为「观看 64%」，`Completed=true` 时改为 success 胶囊「已看完」 |
| 悬停操作 | 继续播放 IconButton 28（未看完时出现）、删除 IconButton 28 `trash`（悬停变 danger） |
| 点击行 | 进入详情 |

**单条删除（延迟提交）**：服务端没有恢复接口，因此采用**延迟提交**。点击删除后，该行折叠消失（高度和透明度过渡 180ms），Toast「已删除 1 条记录 · 撤销」显示 4000ms；**Toast 结束后才真正调用 `DELETE`**。撤销时直接把行恢复回来，不发出任何请求。如果用户在 4 秒内离开页面或关闭窗口，立即提交。

**清空确认**（Dialog 宽 440）：

```
清空播放历史
不会影响收藏、待看、已看状态与续播进度。       ← 14 muted【SSOT 独立语义】
( ) 全部
( ) 今天之前
(•) 7 天前
( ) 30 天前
                          [取消]  [清空]（danger）
```

- 调用 `POST /PlaybackHistory/Clear`，body 为 `{Before: <ISO 时间>}`（包含边界）【SSOT】。「全部」对应 `Before = now`。
- 成功后列表清掉对应日期的分组（淡出），弹出 Toast「已清空」（不可撤销）。

**状态**：首次加载显示两个日期分组、各 3 行骨架；空态见 `watch.history.empty.*`；搜索为空时显示 `watch.history.empty.search`。

---

## 6. 模块五：首页联动与跨窗口联动

### 6.1 首页（Home）Phase 1 布局

Phase 0 的开发卡片（工程状态卡、占位画板）全部移除。「播放器测试窗口」入口只保留在开发构建中（`import.meta.env.DEV`），挪到顶栏的更多菜单里。

**已连接**：

```
继续观看                                           查看全部 ›     ← 区块标题 20 半粗 + ghost 链接
[240×135][240×135][240×135][240×135][240×1…    ‹ ›               ← fullWidthWatchProgress 轨道
                                                                   ← 32
最新入库                                           查看全部 ›
[142×213][142×213][142×213][142×213][142×213][14…               ← 海报轨道
```

| 区块 | 数据 | 卡片 | 查看全部 |
|---|---|---|---|
| 继续观看 | `Resume?Limit=20` | §5.2 的卡片，宽度固定 240【SSOT `fullWidthWatchProgress`】，交互完全一致（续播、右键隐藏） | → `watching` |
| 最新入库 | `Items/Latest?Limit=24`【SSOT 默认 20、最多 200】 | PosterCard，宽度固定 142【SSOT `posterWall` 卡宽】，说明行显示「年份 · 类型」 | → `libraryBrowse`（`kind:"all"`，按 `DateCreated` 降序） |

**`Rail` 组件**（横向轨道）【SSOT】：
- 横向滚动，`scroll-snap-type: x proximity`，卡片间距 16，左右内边距与页边距对齐（首张卡左缘对齐区块标题）。
- 两端有 24px `mask-image` 渐隐，只在对应方向还能滚动时出现。
- **边缘箭头**：32px 圆形 `rex-glass`，垂直方向对齐图片区中线，悬停区块时淡入（140ms）。按可滚动方向显隐；每次滚动「可视宽度 × 0.8」，`behavior: smooth`。
- 触控板横向手势直接滚动轨道；**垂直滚轮继续滚动页面**，不劫持；`Shift + 滚轮` 横向滚动轨道。
- 键盘：轨道内左右方向键移动焦点，`scrollIntoView({ inline: "nearest" })`。

**区块级状态**【SSOT：单区块加载失败】：
- 加载时显示一行骨架卡（数量按宽度计算）。
- 单个区块失败时，在区块内显示一个高 135 的错误条：「此区块加载失败 · 重试」。
- 继续观看为空时**整块隐藏**；最新入库为空时显示 §6.2 的「片库整理中」卡。

**认证过期 / 离线**：页面顶部显示对应横幅，轨道继续显示缓存数据。

### 6.2 未连接 Drivemby 的引导空态卡

```
┌────────────────────────────────────────────────────────────────────┐ 圆角 20，最小高 300
│                                                                    │ 内边距 40（窄布局 24）
│  ┌──────────────┐   连接 Drivemby，开始你的片库                      │ ← 28 粗体
│  │  原创插画     │   绑定百度网盘、光鸭云盘或 115 网盘后，Drivemby      │ ← 14 muted，最大宽 520
│  │ 云+胶片+NAS   │   会自动整理成带海报的媒体库；Rex 负责高清播放与…    │
│  │  200×160     │                                                  │
│  └──────────────┘   [ 连接 Drivemby ]  [添加本机共享]  什么是 Drivemby？↗│
│                                                                    │
│  ─────────────────────────────────────────────────────────────────  │
│  ☁ 云盘片库              ▤ 本机直读               ⟲ 多端同步          │ ← 三列特性，图标 20
│  海报墙、剧集分季、合集   SMB 共享拖动不卡顿       续播、待看、收藏随账号同步│   标题 14 半粗 + 12 muted
└────────────────────────────────────────────────────────────────────┘
```

- **背景**：`--surface`，叠加 `radial-gradient(ellipse 60% 80% at 15% 30%, var(--accent-soft), transparent 70%)` 作为氛围；边框 1px `--line`。**不使用**毛玻璃，因为它不是弹层。
- **插画**：原创线稿，双色调（`--accent` 和 `--text-subtle`），SVG 内联，跟随主题变色。减弱动效关闭时，插画里的云可以做一个 6 秒的缓慢漂浮循环；开启减弱动效时取消。
- **CTA**：「连接 Drivemby」打开 §2.5 弹窗；「添加本机共享」打开 §2.6 弹窗。如果用户只添加了 SMB，这张卡仍然保留，但追加一行说明「SMB 共享的影片需要通过 Drivemby 整理后才会出现在首页」。
- **窄布局（<660）**：插画移到顶部，宽 160；特性改为纵向排列。
- **紧凑版**（用在追剧各页）：没有特性行，插画 120，最小高 220。
- **已连接但片库为空**：使用同一张卡的「整理中」变体，标题和说明见 `home.libraryEmpty.*`，按钮为「打开控制台 ↗」和「刷新」。

### 6.3 跨窗口联动：`playback://session-ended` 静默刷新

**事件契约（建议，以后端实现为准）**：

```ts
// Rust 在 POST /Sessions/Playing/Stopped 被服务端确认之后，向所有窗口 emit
interface PlaybackSessionEnded {
  sourceId: string;
  itemId: string;
  seriesId?: string;
  seasonId?: string;
  mediaSourceId?: string;
  positionTicks: string;        // 十进制字符串【SSOT：IPC 的 64 位 ticks 用字符串】
  runTimeTicks?: string;
  playedPercentage?: number;
  reason: "stopped" | "ended" | "switched" | "error" | "closed";
  nextItemId?: string;          // 连播时下一集
}
// 可选：播放过程中的进度事件，节流 ≥15s，或者在暂停、seek 结束时发出
interface PlaybackProgressEvent { sourceId: string; itemId: string; positionTicks: string; paused: boolean; }
```

> [!IMPORTANT]
> 必须在**服务端确认 `Stopped` 之后**再 emit。否则 main 窗口重新获取 `Resume` 时，可能拿到旧进度，界面先跳到新值、再跳回旧值，形成可见的闪烁。

**main 窗口的处理流程（两段式）**：

```mermaid
sequenceDiagram
    participant P as player 窗口 / Rust
    participant M as main 窗口
    participant C as Query 缓存
    participant S as Drivemby
    P->>S: POST /Sessions/Playing/Stopped
    S-->>P: 204
    P-->>M: emit playback://session-ended
    M->>C: ① 本地补丁：所有含 itemId 的缓存更新 UserData
    Note over M: 进度条宽度用 400ms 过渡，无骨架、无 DOM 替换
    M->>M: 800ms 防抖合并多个事件
    M->>S: ② 后台重新获取 resume / nextUp / item / episodes(当季)
    S-->>M: 新数据
    M->>C: 按 Id 结构共享合并，未变化的对象引用保持不变
    Note over M: 顺序变化 → FLIP 240ms；完成 → 退出动画 180ms
```

**① 本地补丁**（立即执行，在任何可见视图上都没有闪烁）：
- 遍历 `resume`、`nextUp`、`latest`、`items`（无限查询的每一页）、`item`、`episodes`、`watchlist`、`favorites` 这些缓存，找到 `Id === itemId` 的条目（剧集还要匹配 `seriesId` 下的父级），把 `UserData.PlaybackPositionTicks` 和 `PlayedPercentage` 更新为事件里的值。
- `reason === "ended"`，或者 `playedPercentage` 达到服务端判定的阈值时，**不在本地猜测 `Played`**（自动已看由服务端判定【SSOT】），等第 ② 步的结果。

**② 后台重新获取**：
- 只对**当前活跃（挂载中）**的 key 立即发出请求；不活跃的只标记为 stale。
- main 窗口不可见时（被最小化，或者因为播放器在播而被隐藏【SSOT：关闭 main 时若播放器可见则仅隐藏】），**只做第 ① 步**，等到窗口 `focus` 或 `visibilitychange` 时再执行第 ②，这样就不会在后台空跑请求。

**视图层的无闪烁保证**：

| 视图 | 变化 | 表现 |
|---|---|---|
| 继续观看（首页轨道 / 在看页） | 条目进度变化 | 进度条宽度 400ms 过渡，剩余时长文字直接替换（`tabular-nums` 保证不抖动） |
| | 条目移到第一位 | 网格用 FLIP 240ms；首页轨道里如果该条目不在视口内，就**不自动滚动** |
| | 新出现的条目（第一次观看） | 在首位插入，淡入并展开 180ms |
| | 看完被移出 | 退出动画 180ms，其余卡片 FLIP |
| 下一集 | 推进到下一集 | 同一张卡片（key 是 `seriesId`）交叉淡入新的图片和文字，时长 180ms |
| 详情页 | 主按钮 | 文案从「播放」变成「继续播放 · 剩 xx 分钟」，按钮宽度用 `min-width` 锁定，避免布局跳动；内置进度条 400ms 过渡 |
| | 分集列表 | 对应行的进度条更新、已看勾淡入；「正在观看」和「下一集」徽标换到新的行；**不自动切换**用户正在查看的季，只在对应季的 Tab 上移动圆点 |
| 海报墙 | 进度条 / 已看勾 | 原地更新 |
| 全局 | — | 任何情况下都**不显示**骨架、**不重置**滚动位置、**不重新请求**已缓存的图片（图片 URL 带 `tag`，tag 没变就不变） |

**正在播放标记（可选，推荐）**：订阅 `playback://session-started`（建议契约），在对应的继续观看卡片、海报和分集行上，显示一个 16px 的「播放中」律动条角标（三根竖条，1.2 秒循环；减弱动效时改为静态图标），`session-ended` 时移除。

---

## 7. 播放器 Phase 1 联调覆层增补

> 本节只覆盖 Phase 1 联调所需的增量。所有面板一律使用 `.rex-player-glass`（0.86–0.90 着色底，**不用** blur）。

| 项 | 设计 |
|---|---|
| 移除测试 Dock | 开发构建中把它保留在顶栏「更多 › 调试加载」里；正式路径由 main 窗口调用 `player_open_window`，把解析后的目标传进来 |
| 顶栏标题 | 电影显示片名；单集显示「剧名 · S1E3 集标题」。副行 12px `text-white/70` 显示片源，如 `[百] 百度网盘 · 4K HDR10`。Phase 0 的 `phase · #gen · vo · dpi` 调试胶囊只在开发构建显示 |
| 起播等待 | 切换片源或选集后，等待 300ms 仍然没有首帧时，在中央显示等待指示（Phase 1 先用简单的 32px 旋转圈加「正在准备播放…」，像素恐龙动画留到 Phase 5）；首帧出现后 120ms 内退场【SSOT】 |
| 再缓冲 | 首帧之后再次缓冲时，在右上角显示轻量提示 `rex-player-glass`（已有实现），文案改用 i18n |
| 错误卡 | 居中，宽 360，`rex-player-glass`，圆角 14，内边距 20。内容：标题「播放中断」+ 错误说明（§8）+ 按钮「重试」（primary）/「换个片源」（打开片源面板，Phase 1 可以先回到 main 的选择层）/「返回主窗口」 |
| 播放器内的 shareMissing | 一般不会出现，因为 main 窗口已经拦截。万一出现（比如连播的下一集落在未绑定的共享上），错误卡标题用 `detail.shareMissing.title`，主按钮「在主窗口中绑定」会调用 `focus_main_window`，并让 main 窗口导航到该作品详情、自动打开 bind 弹窗 |
| 下一集 | 底栏左侧传输控件组里，在快进按钮后面加 `next-episode` IconButton（只对剧集显示，tooltip 为下一集的标题） |
| 关闭 | 关闭播放器时，Rust 上报 `Stopped` 并 emit `session-ended`（§6.3）；覆层不需要额外的 UI |

---

## 8. 错误码 → UI 映射【设计】

后端的错误统一为 `{ code: string; status?: number; retryAfter?: number; detail?: Record<string,string> }`，前端只按 `code` 显示文案。

| `code` | 典型来源 | 文案键 | 显示位置 | 自动行为 |
|---|---|---|---|---|
| `network_unreachable` | DNS / 连接失败 | `errors.network` | 区块错误态 / 检查行 | 有缓存时切到离线横幅 |
| `timeout` | 超时 | `errors.timeout` | 同上 | — |
| `tls_error` | 证书 | `errors.tls` | 检查行（服务器可达） | — |
| `invalid_url` | 地址格式 | `drivemby.validation.urlInvalid` | 服务器字段下方 | — |
| `auth_invalid` | 登录 401 | `errors.authInvalid` | 密码字段下方 | 聚焦密码框并全选 |
| `auth_expired` | 会话 401 且重登失败 | `errors.authExpired` | 卡片 / 页面横幅 | 状态切到 `authExpired` |
| `rate_limited` | 429 | `errors.rateLimited` | Toast / 按钮倒计时 | 按 `retryAfter` 禁用按钮 |
| `server_error` | 5xx | `errors.server` | 区块错误态 | — |
| `not_found` | 404 | `detail.error.notFound` | 整页 | — |
| `share_missing` | 解析到 `smb://` 但没有匹配的本机共享 | `detail.shareMissing.*` | 片源引导卡 | 主按钮切到 `bindRequired` |
| `share_offline` | SMB 主机不可达 | `detail.shareOffline.*` / `errors.smbHostUnreachable` | 片源卡 / SMB 卡 | — |
| `share_auth_failed` | SMB 凭据被拒 | `detail.shareAuthFailed.*` / `errors.smbAuthFailed` | 同上 | — |
| `share_path_denied` | 片源路径不在授权根路径内 | `detail.sharePathDenied.*` | 片源卡 | — |
| `smb_port_blocked` | 端口不通 | `errors.smbPortBlocked` | 检查行（端口可达） | — |
| `smb_guest_denied` | 主机拒绝访客 | `errors.smbGuestDenied` | 检查行（身份验证） | 建议切换到「账号密码」 |
| `smb_share_not_found` | 共享不存在 | `errors.smbShareNotFound` | 检查行（共享可读） | — |
| `smb_path_not_found` | 根路径不存在 | `errors.smbPathNotFound` | 根路径字段下方 | — |
| `link_expired` | 签名直链失效 | `errors.linkExpired` | 不显示（静默） | 自动重新解析 1 次 |
| `playback_failed` | mpv 加载失败 | `errors.playbackFailed` | 主按钮旁 / 播放器错误卡 | — |
| `unknown` | 其他 | `errors.unknown` | 区块错误态 | 日志里记录 `code` 和 `detail` |

---

## 9. 双语文案键全表

**格式约定**：
- 键按点路径嵌套到现有的 `Dictionary` 结构里。
- 插值用 `{name}`。
- 英文复数形式用 `_one` / `_other` 后缀（中文只取 `_other`）。
- 时间和数字统一用 `Intl.NumberFormat`、`Intl.DateTimeFormat` 和 `Intl.RelativeTimeFormat` 格式化，locale 用 `zh-CN` 或 `en-US`。

### 9.1 common / time / status / source

| 键 | zh-Hans | en |
|---|---|---|
| `common.retry` | 重试 | Retry |
| `common.cancel` | 取消 | Cancel |
| `common.save` | 保存 | Save |
| `common.done` | 完成 | Done |
| `common.close` | 关闭 | Close |
| `common.undo` | 撤销 | Undo |
| `common.back` | 返回 | Back |
| `common.more` | 更多 | More |
| `common.seeAll` | 查看全部 | See All |
| `common.refresh` | 刷新 | Refresh |
| `common.copy` | 复制 | Copy |
| `common.copied` | 已复制 | Copied |
| `common.delete` | 删除 | Delete |
| `common.edit` | 编辑 | Edit |
| `common.add` | 添加 | Add |
| `common.manage` | 管理 | Manage |
| `common.reorder` | 调整顺序 | Reorder |
| `common.expand` | 展开 | More |
| `common.collapse` | 收起 | Less |
| `common.optional` | 可选 | Optional |
| `common.learnMore` | 了解更多 | Learn More |
| `common.loadingMore` | 正在加载更多… | Loading more… |
| `common.loadMoreFailed` | 加载失败 | Couldn't load more |
| `common.endOfList_other` | 已显示全部 {count} 项 | Showing all {count} items |
| `common.offlineCached` | 线路离线，正在显示 {time} 缓存的内容 | Offline — showing content cached at {time} |
| `common.phaseLater` | 将在后续版本提供 | Coming in a later version |
| `common.discardConfirm` | 放弃当前操作？ | Discard this action? |
| `common.syncing` | 正在同步… | Syncing… |
| `time.remainingMin` | 剩余 {m} 分钟 | {m}m left |
| `time.remainingHourMin` | 剩余 {h} 小时 {m} 分 | {h}h {m}m left |
| `time.durationMin` | {m} 分钟 | {m} min |
| `time.durationHourMin` | {h}小时{m}分 | {h} hr {m} min |
| `time.today` | 今天 | Today |
| `time.yesterday` | 昨天 | Yesterday |
| `time.updatedAt` | 更新于 {time} | Updated {time} |
| `status.connected` | 已连接 | Connected |
| `status.checking` | 检查中 | Checking |
| `status.refreshing` | 刷新中 | Refreshing |
| `status.offline` | 离线 | Offline |
| `status.authExpired` | 认证过期 | Sign-in Expired |
| `status.credentialInvalid` | 凭据无效 | Credentials Invalid |
| `status.notConnected` | 未连接 | Not Connected |
| `source.baiduyun` | 百度网盘 | Baidu Netdisk |
| `source.guangyapan` | 光鸭云盘 | Guangya Cloud Drive |
| `source.pan115` | 115 网盘 | 115 Cloud |
| `source.smb` | 本机共享 | Local Share |
| `source.unknown` | 云盘 | Cloud Drive |

### 9.2 library（资源库首页）

| 键 | zh-Hans | en |
|---|---|---|
| `library.title` | 资源库 | Libraries |
| `library.add` | 添加 | Add |
| `library.addDrivemby` | 连接 Drivemby | Connect Drivemby |
| `library.addSmb` | 添加本机 SMB 共享 | Add SMB Share |
| `library.add115Native` | 115 网盘（扫码直连） | 115 Cloud (QR Sign-in) |
| `library.alreadyConnected` | 已连接 | Connected |
| `library.group.drivemby` | Drivemby | Drivemby |
| `library.group.smb` | 本机共享 | Local Shares |
| `library.group.addShare` | 添加共享 | Add Share |
| `library.empty.title` | 还没有添加任何资源库 | No libraries yet |
| `library.empty.desc` | 连接 Drivemby 浏览云盘片库，或添加本机 SMB 共享以直读 NAS 中的文件。 | Connect Drivemby to browse your cloud library, or add an SMB share to play files from your NAS directly. |
| `library.drivemby.browse` | 浏览片库 | Browse |
| `library.drivemby.refresh` | 刷新片库 | Refresh Library |
| `library.drivemby.manage` | 管理连接 | Manage Connection |
| `library.drivemby.switchLine` | 切换线路 | Switch Server Line |
| `library.drivemby.openConsole` | 打开控制台 | Open Console |
| `library.drivemby.signOut` | 退出登录 | Sign Out |
| `library.drivemby.signOutConfirmTitle` | 退出 Drivemby？ | Sign out of Drivemby? |
| `library.drivemby.signOutConfirmDesc` | 退出后将清除本机的 Drivemby 会话，片库缓存会保留。 | This removes the Drivemby session from this device. Cached library data is kept. |
| `library.drivemby.reauth` | 重新登录 | Sign In Again |
| `library.drivemby.authExpiredBanner` | 登录已过期，请更新连接密码后重新登录。 | Your sign-in has expired. Update your connection password to sign in again. |
| `library.drivemby.offlineBanner` | 无法连接到 {line}，正在显示缓存内容。 | Can't reach {line}. Showing cached content. |
| `library.drivemby.viewMovies` | 电影 | Movies |
| `library.drivemby.viewShows` | 剧集 | TV Shows |
| `library.drivemby.viewCollections` | 合集 | Collections |
| `library.drivemby.itemCount_one` | {count} 部 | {count} title |
| `library.drivemby.itemCount_other` | {count} 部 | {count} titles |
| `library.drivemby.cloudSources` | 云盘来源 | Cloud Sources |
| `library.drivemby.cloudSourcesEmpty` | 支持百度网盘、光鸭云盘、115 网盘 · 在控制台绑定 | Supports Baidu Netdisk, Guangya Cloud Drive and 115 Cloud · Link them in the console |
| `library.drivemby.lastRefreshed` | 最后刷新 {time} | Last refreshed {time} |
| `library.drivemby.shareMissing` | 需要绑定本机共享 | Local share required |
| `library.smb.test` | 测试连接 | Test Connection |
| `library.smb.testOk` | 「{name}」连接正常 | "{name}" is reachable |
| `library.smb.edit` | 编辑 | Edit |
| `library.smb.copyUnc` | 复制网络路径 | Copy Network Path |
| `library.smb.openInExplorer` | 在资源管理器中打开 | Open in File Explorer |
| `library.smb.remove` | 移除共享 | Remove Share |
| `library.smb.removeConfirmTitle` | 移除「{name}」？ | Remove "{name}"? |
| `library.smb.removeConfirmDesc` | 移除后，引用此共享的 Drivemby 片源将无法在本机播放；已保存的凭据也会从 Windows 凭据管理器中删除。 | Drivemby sources on this share will no longer play on this device, and the saved credential will be deleted from Windows Credential Manager. |
| `library.smb.updateCredential` | 更新凭据 | Update Credentials |
| `library.smb.authSystem` | 系统凭据 | Windows Credentials |
| `library.smb.authPassword` | 账号密码 | Username & Password |
| `library.smb.authGuest` | 访客 | Guest |

### 9.3 drivemby（连接弹窗）

| 键 | zh-Hans | en |
|---|---|---|
| `drivemby.dialog.titleConnect` | 连接 Drivemby | Connect Drivemby |
| `drivemby.dialog.titleManage` | 管理 Drivemby 连接 | Manage Drivemby Connection |
| `drivemby.dialog.subtitle` | 使用 Drivemby 控制台中的邮箱与「播放器连接」密码登录。 | Sign in with your Drivemby email and the "Player Connection" password from the console. |
| `drivemby.field.server` | 服务器地址 | Server |
| `drivemby.field.serverPrimary` | 官方主线路 | Official Primary |
| `drivemby.field.serverBackupGroup` | 备用线路 | Backup Lines |
| `drivemby.field.serverCustom` | 自定义地址… | Custom Address… |
| `drivemby.field.serverCustomPlaceholder` | https://example.com/emby | https://example.com/emby |
| `drivemby.field.serverHttpWarning` | 明文连接，凭据可能被窃听 | Unencrypted connection — credentials may be exposed |
| `drivemby.field.measure` | 测速 | Test Speed |
| `drivemby.field.lineFastest` | 最快 | Fastest |
| `drivemby.field.email` | 邮箱 | Email |
| `drivemby.field.emailPlaceholder` | name@example.com | name@example.com |
| `drivemby.field.password` | 连接密码 | Connection Password |
| `drivemby.field.passwordSaved` | 已保存（不修改请留空） | Saved (leave blank to keep) |
| `drivemby.field.passwordHelp` | 在 Drivemby 控制台「播放器连接」中查看或重置。 | Find or reset it under "Player Connection" in the Drivemby console. |
| `drivemby.field.showPassword` | 显示密码 | Show password |
| `drivemby.field.hidePassword` | 隐藏密码 | Hide password |
| `drivemby.action.test` | 测试连接 | Test Connection |
| `drivemby.action.connect` | 连接 | Connect |
| `drivemby.action.connecting` | 正在连接… | Connecting… |
| `drivemby.action.saveChanges` | 保存更改 | Save Changes |
| `drivemby.action.retryIn` | 重试（{seconds}） | Retry ({seconds}) |
| `drivemby.check.server` | 服务器可达 | Server reachable |
| `drivemby.check.serverDetail` | {name} · 版本 {version} · {ms} ms | {name} · v{version} · {ms} ms |
| `drivemby.check.auth` | 账号验证 | Account verified |
| `drivemby.check.views` | 媒体库可读取 | Library accessible |
| `drivemby.check.viewsDetail_other` | 找到 {count} 个媒体库 | Found {count} libraries |
| `drivemby.success` | 已连接 Drivemby | Connected to Drivemby |
| `drivemby.validation.emailInvalid` | 请输入有效的邮箱地址 | Enter a valid email address |
| `drivemby.validation.passwordRequired` | 请输入连接密码 | Enter your connection password |
| `drivemby.validation.urlInvalid` | 地址需以 https:// 或 http:// 开头 | Address must start with https:// or http:// |

### 9.4 smb（共享弹窗）

| 键 | zh-Hans | en |
|---|---|---|
| `smb.dialog.titleAdd` | 添加本机 SMB 共享 | Add SMB Share |
| `smb.dialog.titleEdit` | 编辑 SMB 共享 | Edit SMB Share |
| `smb.dialog.titleBind` | 绑定 Drivemby 片源所需的共享 | Link Share for Drivemby Source |
| `smb.dialog.bindBanner` | Drivemby 中的片源位于 {path}。添加此共享后即可在本机直接播放。 | This Drivemby source is stored at {path}. Add this share to play it directly on this device. |
| `smb.dialog.prefilledFromDrivemby` | 来自 Drivemby | From Drivemby |
| `smb.dialog.addressParsed` | 已识别地址 | Address recognized |
| `smb.section.server` | 服务器 | Server |
| `smb.section.auth` | 身份验证 | Authentication |
| `smb.section.shares` | 共享 | Shares |
| `smb.field.host` | 主机 | Host |
| `smb.field.hostPlaceholder` | nas.local 或 192.168.1.10 | nas.local or 192.168.1.10 |
| `smb.field.hostHelp` | 也可以直接粘贴 \\\\主机\\共享 或 smb:// 地址 | You can also paste a \\\\host\\share or smb:// address |
| `smb.field.port` | 端口 | Port |
| `smb.field.portHelpNonDefault` | 非 445 端口需要系统支持自定义 SMB 端口（Windows 11 24H2 及以上），可能需要管理员权限。 | Non-445 ports require custom SMB port support (Windows 11 24H2 or later) and may need administrator rights. |
| `smb.field.authMode` | 认证方式 | Authentication |
| `smb.auth.systemHelp` | 使用 Windows 已为该主机保存的凭据或当前登录身份。 | Uses credentials Windows has saved for this host, or your current sign-in. |
| `smb.auth.guestHelp` | 访客访问可能被 SMB 签名或本机安全策略阻止。 | Guest access may be blocked by SMB signing or local security policy. |
| `smb.field.domain` | 域 | Domain |
| `smb.field.domainPlaceholder` | WORKGROUP（可选） | WORKGROUP (optional) |
| `smb.field.user` | 用户名 | Username |
| `smb.field.password` | 密码 | Password |
| `smb.field.passwordSaved` | 已保存（不修改请留空） | Saved (leave blank to keep) |
| `smb.field.credentialNote` | 密码仅保存在 Windows 凭据管理器中。 | Passwords are stored only in Windows Credential Manager. |
| `smb.field.share` | 共享 | Share |
| `smb.field.shareManual` | 手动输入共享名 | Enter share name manually |
| `smb.field.rootPath` | 根路径 | Root Path |
| `smb.field.rootPathHelp` | 仅授权此路径及其子目录 | Only this folder and its subfolders are authorized |
| `smb.field.rootPathBindHelp` | 授权整个共享可让同共享下的其他片源也能播放 | Authorizing the whole share lets other sources on it play too |
| `smb.field.displayName` | 显示名称 | Display Name |
| `smb.action.listShares` | 列出共享 | List Shares |
| `smb.action.browse` | 浏览… | Browse… |
| `smb.action.selectFolder` | 选择此文件夹 | Select This Folder |
| `smb.action.test` | 测试连接 | Test Connection |
| `smb.action.save` | 保存共享 | Save Share |
| `smb.action.saveCount_one` | 添加 {count} 个共享 | Add {count} Share |
| `smb.action.saveCount_other` | 添加 {count} 个共享 | Add {count} Shares |
| `smb.action.saveAnyway` | 仍然保存 | Save Anyway |
| `smb.shares.loading` | 正在读取共享列表… | Loading shares… |
| `smb.shares.empty` | 该主机没有可访问的共享 | No accessible shares on this host |
| `smb.shares.alreadyAdded` | 已添加 | Added |
| `smb.check.resolve` | 解析主机 | Resolve host |
| `smb.check.port` | 端口可达 | Port reachable |
| `smb.check.auth` | 身份验证 | Authentication |
| `smb.check.read` | 共享可读 | Share readable |
| `smb.check.seek` | 随机读取 | Random access |
| `smb.check.seekSkipped` | 跳过 · 未找到视频文件 | Skipped · No video files found |
| `smb.success` | 共享已保存 | Share saved |
| `smb.bindSuccess` | 已绑定，可以播放了 | Share linked — ready to play |
| `smb.validation.hostRequired` | 请输入主机地址 | Enter a host |
| `smb.validation.portInvalid` | 端口范围 1–65535 | Port must be 1–65535 |
| `smb.validation.shareRequired` | 请选择或输入共享名 | Choose or enter a share |
| `smb.validation.userRequired` | 请输入用户名 | Enter a username |

### 9.5 browse（海报墙）

| 键 | zh-Hans | en |
|---|---|---|
| `browse.kind.movies` | 电影 | Movies |
| `browse.kind.tvshows` | 剧集 | TV Shows |
| `browse.kind.boxsets` | 合集 | Collections |
| `browse.kind.all` | 全部 | All |
| `browse.searchPlaceholder` | 在 {library} 中搜索 | Search {library} |
| `browse.sort.label` | 排序 | Sort |
| `browse.sort.sortName` | 标题 | Title |
| `browse.sort.dateCreated` | 加入日期 | Date Added |
| `browse.sort.premiereDate` | 发行日期 | Release Date |
| `browse.sort.productionYear` | 年份 | Year |
| `browse.sort.communityRating` | 评分 | Rating |
| `browse.sort.datePlayed` | 最近播放 | Recently Played |
| `browse.sort.asc` | 升序 | Ascending |
| `browse.sort.desc` | 降序 | Descending |
| `browse.sort.unsupported` | 当前来源不支持此排序 | Not supported by this source |
| `browse.filter.all` | 全部 | All |
| `browse.filter.unplayed` | 未看 | Unwatched |
| `browse.filter.played` | 已看 | Watched |
| `browse.filter.favorite` | 收藏 | Favorites |
| `browse.filter.genre` | 类型 | Genre |
| `browse.filter.genreSelected` | 类型 · {first} +{rest} | Genre · {first} +{rest} |
| `browse.filter.genreSearch` | 搜索类型 | Search genres |
| `browse.filter.filters` | 筛选 | Filters |
| `browse.filter.clear` | 清除筛选 | Clear Filters |
| `browse.total_one` | 共 {count} 部 | {count} title |
| `browse.total_other` | 共 {count} 部 | {count} titles |
| `browse.collectionBadge` | 合集 · {count} | Collection · {count} |
| `browse.collectionMeta_other` | 合集 · {count} 部 | Collection · {count} titles |
| `browse.seasonsCount_one` | {count} 季 | {count} Season |
| `browse.seasonsCount_other` | {count} 季 | {count} Seasons |
| `browse.breadcrumbCollections` | 合集 | Collections |
| `browse.empty.library` | 这个媒体库还没有内容 | This library is empty |
| `browse.empty.libraryDesc` | Drivemby 整理完成后，影片会出现在这里。 | Titles appear here once Drivemby finishes organizing. |
| `browse.empty.filtered` | 没有符合条件的影片 | No matching titles |
| `browse.empty.search` | 没有找到「{query}」 | No results for "{query}" |
| `browse.empty.clearSearch` | 清除搜索 | Clear Search |
| `browse.error.title` | 无法加载媒体库 | Couldn't load library |
| `browse.quickPlay` | 播放 | Play |

### 9.6 detail（详情）

| 键 | zh-Hans | en |
|---|---|---|
| `detail.play` | 播放 | Play |
| `detail.resume` | 继续播放 | Resume |
| `detail.resumeRemaining` | 继续播放 · {remaining} | Resume · {remaining} |
| `detail.resumeAt` | 从 {time} 继续 | Resume from {time} |
| `detail.playEpisode` | 播放 S{s}E{e} | Play S{s}E{e} |
| `detail.resumeEpisode` | 继续 S{s}E{e} · {time} | Resume S{s}E{e} · {time} |
| `detail.preparing` | 准备中… | Preparing… |
| `detail.preparingSlow` | 仍在准备… | Still preparing… |
| `detail.retry` | 重试播放 | Retry |
| `detail.playFromStart` | 从头播放 | Play from Beginning |
| `detail.chooseSource` | 选择片源… | Choose Source… |
| `detail.bindToPlay` | 绑定共享后播放 | Link Share to Play |
| `detail.unaired` | 尚未播出 | Not Yet Aired |
| `detail.watchlistAdd` | 加入待看 | Add to Watchlist |
| `detail.watchlistRemove` | 移出待看 | Remove from Watchlist |
| `detail.watchlistAdded` | 已加入待看 | Added to Watchlist |
| `detail.watchlistRemoved` | 已移出待看 | Removed from Watchlist |
| `detail.favoriteAdd` | 收藏 | Favorite |
| `detail.favoriteRemove` | 取消收藏 | Unfavorite |
| `detail.favoriteAdded` | 已收藏 | Added to Favorites |
| `detail.favoriteRemoved` | 已取消收藏 | Removed from Favorites |
| `detail.markPlayed` | 标记已看 | Mark as Watched |
| `detail.markUnplayed` | 标记未看 | Mark as Unwatched |
| `detail.markPlayedHint` | 将清除续播进度 | Clears resume progress |
| `detail.markSeriesPlayedConfirm` | 将全部 {count} 集标记为已看？ | Mark all {count} episodes as watched? |
| `detail.copyTitle` | 复制片名 | Copy Title |
| `detail.overviewExpand` | 展开 | More |
| `detail.overviewCollapse` | 收起 | Less |
| `detail.source.switchCount` | 切换 ({count}) | Switch ({count}) |
| `detail.source.directLink` | 直链 | Direct |
| `detail.source.smbLinked` | 本机共享 · {name} | Local Share · {name} |
| `detail.source.pickerTitle` | 选择片源 | Choose Source |
| `detail.source.pickerRemember` | 将为此作品记住所选片源 | Your choice is remembered for this title |
| `detail.source.needsBinding` | 需绑定共享 | Share required |
| `detail.mediaInfo` | 媒体信息 | Media Info |
| `detail.mediaInfo.video` | 视频 | Video |
| `detail.mediaInfo.audio` | 音频 | Audio |
| `detail.mediaInfo.subtitle` | 字幕 | Subtitles |
| `detail.shareMissing.title` | 需要绑定本机共享才能播放 | Link a local share to play |
| `detail.shareMissing.desc` | 此片源存储在 SMB 共享 {share} 中，本机尚未添加该共享或其凭据。 | This source is stored on SMB share {share}, which hasn't been added on this device yet. |
| `detail.shareMissing.bind` | 绑定共享 | Link Share |
| `detail.shareMissing.useOther` | 使用其他片源（{count}） | Use Another Source ({count}) |
| `detail.shareMissing.copyPath` | 复制路径 | Copy Path |
| `detail.shareLinked.title` | 已绑定，可以播放了 | Linked — ready to play |
| `detail.shareOffline.title` | 共享暂时无法访问 | Share unavailable |
| `detail.shareOffline.desc` | 无法连接到 {share}，请确认 NAS 已开机并与本机处于同一网络。 | Can't reach {share}. Make sure the NAS is on and on the same network. |
| `detail.shareOffline.edit` | 编辑共享 | Edit Share |
| `detail.shareAuthFailed.title` | 共享凭据无效 | Share credentials rejected |
| `detail.shareAuthFailed.desc` | {share} 拒绝了保存的凭据。 | {share} rejected the saved credentials. |
| `detail.sharePathDenied.title` | 此片源不在已授权的路径内 | This source is outside the authorized folder |
| `detail.sharePathDenied.adjust` | 调整根路径 | Adjust Root Path |
| `detail.ticket.label` | 观影凭证 | ADMIT ONE |
| `detail.ticket.no` | No. {no} | No. {no} |
| `detail.episodes` | 剧集 | Episodes |
| `detail.season` | 第 {n} 季 | Season {n} |
| `detail.specials` | 特别篇 | Specials |
| `detail.episodeNumber` | 第 {n} 集 | Episode {n} |
| `detail.episodeRange` | 第 {a}–{b} 集 | Episodes {a}–{b} |
| `detail.episodesSummary` | 共 {count} 集 · 已看 {played} | {count} episodes · {played} watched |
| `detail.nowWatching` | 正在观看 | Watching |
| `detail.upNext` | 下一集 | Up Next |
| `detail.airsOn` | {date} 播出 | Airs {date} |
| `detail.seasonEmpty` | 本季暂无剧集 | No episodes in this season |
| `detail.similar` | 相似作品 | More Like This |
| `detail.error.notFound` | 这部作品已不在片库中 | This title is no longer in the library |
| `detail.error.load` | 无法加载详情 | Couldn't load details |

### 9.7 watch（追剧）

| 键 | zh-Hans | en |
|---|---|---|
| `watch.watching.title` | 在看 | Watching |
| `watch.watching.continue` | 继续观看 | Continue Watching |
| `watch.watching.nextUp` | 下一集 | Up Next |
| `watch.watching.history` | 播放历史 | History |
| `watch.menu.resume` | 继续播放 | Resume |
| `watch.menu.playFromStart` | 从头播放 | Play from Beginning |
| `watch.menu.viewDetails` | 查看详情 | View Details |
| `watch.menu.markPlayed` | 标记已看 | Mark as Watched |
| `watch.menu.hideFromResume` | 从继续观看中隐藏 | Hide from Continue Watching |
| `watch.toast.hidden` | 已从继续观看中隐藏 | Hidden from Continue Watching |
| `watch.toast.markedPlayed` | 已标记为已看 | Marked as watched |
| `watch.toast.removedWatchlist` | 已从待看移除 | Removed from Watchlist |
| `watch.toast.removedFavorites` | 已取消收藏 | Removed from Favorites |
| `watch.toast.synced` | 已同步 | Synced |
| `watch.toast.syncFailed` | 无法同步到 Drivemby，已恢复 | Couldn't sync with Drivemby — change reverted |
| `watch.empty.watching.title` | 还没有正在观看的内容 | Nothing in progress |
| `watch.empty.watching.desc` | 开始播放后，进度会出现在这里，并在你的设备间同步。 | Titles you start appear here and sync across your devices. |
| `watch.empty.watching.cta` | 浏览资源库 | Browse Libraries |
| `watch.watchlist.title` | 待看 | Watchlist |
| `watch.watchlist.empty.title` | 待看清单是空的 | Your watchlist is empty |
| `watch.watchlist.empty.desc` | 在详情页点「待看」，把想看的作品留在这里。 | Tap Watchlist on any title to save it for later. |
| `watch.favorites.title` | 收藏 | Favorites |
| `watch.favorites.empty.title` | 还没有收藏 | No favorites yet |
| `watch.favorites.empty.desc` | 收藏你喜欢的作品，方便随时回看。 | Favorite the titles you love to find them quickly. |
| `watch.sort.dateAdded` | 加入时间 | Date Added |
| `watch.sort.title` | 标题 | Title |
| `watch.sort.year` | 年份 | Year |
| `watch.filter.all` | 全部 | All |
| `watch.filter.movies` | 电影 | Movies |
| `watch.filter.shows` | 剧集 | TV Shows |
| `watch.remove.watchlist` | 移出待看 | Remove from Watchlist |
| `watch.remove.favorites` | 取消收藏 | Unfavorite |
| `watch.history.title` | 播放历史 | Playback History |
| `watch.history.searchPlaceholder` | 搜索历史 | Search history |
| `watch.history.clear` | 清空历史 | Clear History |
| `watch.history.clearTitle` | 清空播放历史 | Clear Playback History |
| `watch.history.clearDesc` | 不会影响收藏、待看、已看状态与续播进度。 | Favorites, watchlist, watched status and resume progress are not affected. |
| `watch.history.clearAll` | 全部 | All history |
| `watch.history.clearBeforeToday` | 今天之前 | Before today |
| `watch.history.clearBefore7d` | 7 天前 | Older than 7 days |
| `watch.history.clearBefore30d` | 30 天前 | Older than 30 days |
| `watch.history.clearConfirm` | 清空 | Clear |
| `watch.history.cleared` | 已清空 | History cleared |
| `watch.history.deleted` | 已删除 1 条记录 | Entry deleted |
| `watch.history.watchedPercent` | 观看 {p}% | {p}% watched |
| `watch.history.completed` | 已看完 | Completed |
| `watch.history.thisDevice` | 此设备 | This Device |
| `watch.history.resume` | 继续播放 | Resume |
| `watch.history.empty.title` | 暂无播放历史 | No playback history |
| `watch.history.empty.search` | 没有匹配「{query}」的记录 | No history matches "{query}" |
| `watch.calendar.placeholder` | 日历将在后续版本提供 | Calendar is coming in a later version |

### 9.8 home / errors / player（增补）

| 键 | zh-Hans | en |
|---|---|---|
| `home.continueWatching` | 继续观看 | Continue Watching |
| `home.latest` | 最新入库 | Recently Added |
| `home.section.error` | 此区块加载失败 | This section failed to load |
| `home.onboarding.title` | 连接 Drivemby，开始你的片库 | Connect Drivemby to start your library |
| `home.onboarding.desc` | 绑定百度网盘、光鸭云盘或 115 网盘后，Drivemby 会自动整理成带海报的媒体库；Rex 负责高清播放与进度同步。 | Link Baidu Netdisk, Guangya Cloud Drive or 115 Cloud, and Drivemby organizes them into a poster-rich library. Rex handles high-quality playback and progress sync. |
| `home.onboarding.cta` | 连接 Drivemby | Connect Drivemby |
| `home.onboarding.secondary` | 添加本机共享 | Add Local Share |
| `home.onboarding.link` | 什么是 Drivemby？ | What is Drivemby? |
| `home.onboarding.smbOnlyNote` | SMB 共享的影片需要通过 Drivemby 整理后才会出现在首页 | Titles on SMB shares appear here after Drivemby organizes them |
| `home.onboarding.feature1` | 云盘片库 | Cloud libraries |
| `home.onboarding.feature1Desc` | 海报墙、剧集分季、合集 | Posters, seasons and collections |
| `home.onboarding.feature2` | 本机直读 | Local playback |
| `home.onboarding.feature2Desc` | SMB 共享拖动不卡顿 | Smooth seeking over SMB |
| `home.onboarding.feature3` | 多端同步 | Synced progress |
| `home.onboarding.feature3Desc` | 续播、待看、收藏随账号同步 | Resume, watchlist and favorites follow your account |
| `home.libraryEmpty.title` | 片库还在整理中 | Your library is being organized |
| `home.libraryEmpty.desc` | 在 Drivemby 控制台查看整理进度，完成后内容会自动出现。 | Check progress in the Drivemby console. Titles appear here automatically when ready. |
| `errors.network` | 网络连接失败，请检查网络后重试。 | Network error. Check your connection and try again. |
| `errors.timeout` | 请求超时，请稍后重试。 | The request timed out. Try again later. |
| `errors.tls` | 无法建立安全连接（证书错误）。 | Couldn't establish a secure connection (certificate error). |
| `errors.authInvalid` | 邮箱或连接密码不正确。 | Incorrect email or connection password. |
| `errors.authExpired` | 登录已过期，请重新登录。 | Your sign-in has expired. Please sign in again. |
| `errors.rateLimited` | 请求过于频繁，请在 {seconds} 秒后重试。 | Too many requests. Try again in {seconds}s. |
| `errors.server` | 服务器暂时不可用（{code}）。 | Server unavailable ({code}). |
| `errors.unknown` | 出现未知错误。 | Something went wrong. |
| `errors.smbHostUnreachable` | 找不到主机 {host}。 | Can't find host {host}. |
| `errors.smbPortBlocked` | 端口 {port} 无法连接，可能被防火墙阻止。 | Port {port} is unreachable. It may be blocked by a firewall. |
| `errors.smbAuthFailed` | 用户名或密码不正确。 | Incorrect username or password. |
| `errors.smbGuestDenied` | 该主机不允许访客访问，请改用账号密码。 | This host doesn't allow guest access. Use a username and password instead. |
| `errors.smbShareNotFound` | 共享 {share} 不存在或无权访问。 | Share {share} doesn't exist or access is denied. |
| `errors.smbPathNotFound` | 根路径不存在。 | Root path not found. |
| `errors.linkExpired` | 播放地址已过期，正在重新获取… | Playback link expired. Refreshing… |
| `errors.playbackFailed` | 无法播放此片源。 | Couldn't play this source. |
| `player.preparing` | 正在准备播放… | Preparing playback… |
| `player.buffering` | 缓冲中… | Buffering… |
| `player.error.title` | 播放中断 | Playback stopped |
| `player.error.switchSource` | 换个片源 | Try Another Source |
| `player.error.bindInMain` | 在主窗口中绑定 | Link in Main Window |
| `player.nextEpisode` | 下一集 | Next Episode |
| `player.debugLoad` | 调试加载 | Debug Load |

---

## 10. 建议 IPC / 事件契约（前端视角）

> 本节只用来对齐前端的调用形状。命令名、字段以 Rust 实现子代理的最终定义为准；所有 64 位的 ticks 和字节数都用十进制字符串传输【SSOT】。

| 命令 / 事件 | 入参 | 返回 / 载荷 | 使用位置 |
|---|---|---|---|
| `drivemby_probe` | `{baseUrl}` | `{serverName, version, latencyMs}` | §2.5 检查行 1 |
| `drivemby_server_domains` | `{baseUrl}` | `[{name, url}]` | §2.5 线路下拉 |
| `drivemby_ping_lines` | `{urls[]}` | `[{url, latencyMs or null}]` | 测速 |
| `drivemby_login` | `{baseUrl, email, password, dryRun}` | `{sourceId, userId, viewsCount}` | 测试（`dryRun=true`）/ 连接 |
| `drivemby_logout` | `{sourceId}` | — | 退出登录 |
| `sources_list` | — | `SourceRecord[]`，包含 `status`、`lastCheckedAt`、`line` 等字段 | §2 |
| `library_views` / `library_counts` | `{sourceId}` | Views / Counts | §2.4.1 |
| `library_items` | `{sourceId, query}` | `ItemList` | §3 |
| `library_genres` | `{sourceId, parentId}` | `Genre[]` | §3.2 |
| `item_detail` / `item_seasons` / `item_episodes` / `item_similar` | … | … | §4 |
| `watch_resume` / `watch_next_up` / `library_latest` / `watch_watchlist` / `watch_favorites` | … | `ItemList` | §5、§6 |
| `user_set_watchlist` / `user_set_favorite` / `user_set_played` / `user_hide_from_resume` | `{sourceId, itemId, value}` | `UserData` | 乐观写入 |
| `history_list` / `history_delete` / `history_clear` | `{cursor, search}` / `{historyId}` / `{before}` | — | §5.4 |
| `playback_resolve` | `{sourceId, itemId, mediaSourceId?}` | `ResolvedPlayback`，或错误 `share_missing`（`detail` 中带 `{host, port, share, path, smbUrl}`） | §4.3 |
| `playback_precheck` | `{sourceId, itemId}` | `[{mediaSourceId, kind: "http" / "smbLinked" / "shareMissing" / "shareOffline"}]` | §4.5 预检 |
| `image_palette` | `{sourceId, itemId, imageType, tag}` | `{ambient:[r,g,b], luminanceBL}` | §4.2 |
| `smb_parse_address` | `{input}` | `{host, port, share, path}` | §2.6 粘贴识别（也可以纯前端实现） |
| `smb_list_shares` / `smb_browse` / `smb_test` / `smb_save` / `smb_delete` | … | … | §2.6 |
| **事件** `library://status-changed` | — | `{sourceId, status}` | 状态胶囊实时更新 |
| **事件** `playback://session-started` | — | `{sourceId, itemId}` | 播放中角标 |
| **事件** `playback://session-ended` | — | §6.3 | 静默刷新 |
| **事件** `playback://progress`（可选） | — | §6.3 | 实时进度 |

---

## 11. 组件与文件落地清单【设计】

```text
src/
├── design-system/
│   ├── tokens.css                    # §1.1 增补 + §1.2 @theme 映射
│   ├── icons/                        # 原创 SVG 图标组件（§1.6）
│   ├── illustrations/                # 空态插画：empty-film, empty-ticket, empty-heart, cloud-nas
│   └── ambient.ts                    # 取色结果缓存与对比度计算（像素由 Rust 返回）
├── components/
│   ├── ui/                           # Button, IconButton, Tooltip, Segmented, Chip, TextField,
│   │                                 # SearchField, Menu, ContextMenu, Dialog, Toast(+useToast),
│   │                                 # StatusPill, Skeleton, EmptyState, InlineBanner, ProgressBar,
│   │                                 # SpecBadge, SourceMonogram
│   ├── layout/                       # Sidebar（条件隐藏订阅/下载）、PageTopbar（返回栈、透明模式）
│   ├── media/                        # PosterCard, PosterGrid(+infinite), ProgressThumbCard, Rail,
│   │                                 # NowPlayingBadge
│   ├── library/                      # SourceGroup, DrivembyCard, ViewTile, SmbShareCard, AddShareTile,
│   │                                 # DrivembyConnectDialog, SmbShareDialog, SmbFolderPicker, CheckList
│   ├── detail/                       # DetailHero, PlaySplitButton, ActionToggles, SourceCard,
│   │                                 # SourcePicker, ShareGuideCard, WatchlistTicket, SeasonTabs,
│   │                                 # EpisodeRow, MediaInfoPanel
│   └── watch/                        # HistoryTimeline, HistoryRow, ClearHistoryDialog, OnboardingCard
├── pages/main/
│   ├── HomePage.tsx · LibrariesPage.tsx · LibraryBrowsePage.tsx · MediaDetailPage.tsx
│   └── WatchingPage.tsx · WatchlistPage.tsx · FavoritesPage.tsx · HistoryPage.tsx · CalendarPage.tsx
├── stores/
│   ├── appStore.ts                   # 保留主题、语言、侧栏
│   └── navStore.ts                   # §1.9 返回栈、滚动与焦点恢复
├── data/                             # Query hooks、key 工厂、乐观更新、session-ended 监听器
└── i18n/                             # §9 键表
```

`MainWindow.tsx` 只保留 Shell（侧栏、顶栏插槽、`<main>` 滚动容器、路由出口），各页面拆到 `pages/main/`。

---

## 12. 验收清单

**通用**
- [ ] 浅色和深色两种主题、中英两种语言下，§2–§6 的所有页面都没有硬编码色值；深色主题下主按钮文字对比度 ≥4.5:1（使用 `--on-accent`）。
- [ ] 窗口宽 900px（内容区 652px）时，所有页面正确进入窄布局。
- [ ] 开启减弱动效后：没有位移、缩放或循环动画，票根降级为 Toast，骨架屏不扫光。
- [ ] 键盘可以完成全部流程：Tab 顺序合理、焦点环可见、Esc 先关闭最上层弹层、方向键可在网格、轨道、Tab、菜单中导航。
- [ ] 主窗口禁用了 WebView2 默认右键菜单；自定义菜单支持右键、`Shift+F10` 和菜单键。

**模块一**
- [ ] Drivemby 状态胶囊在 5 种状态之间正确切换；`checking` 不会闪烁。
- [ ] Drivemby 弹窗：线路下拉能加载备用线路、测速后回填延迟；401、429、TLS、网络错误分别显示在正确的位置；「测试连接」不保存数据。
- [ ] SMB 弹窗：粘贴 UNC 或 `smb://` 地址能自动拆分；三种认证方式切换时字段显隐正确；端口不是 445 时有提示；可以多选共享批量添加；5 项检查逐项给出结果。
- [ ] bind 模式预填字段正确、焦点落在用户名上，保存后能回流到详情页。

**模块二**
- [ ] 网格为 `minmax(148px,1fr)` 加 16px 间距、2:3 比例、圆角 14；悬停上浮 3px 并显示描边高光；合集有堆叠层和徽标。
- [ ] 排序按库类型分别持久化；「评分」排序在后端不支持时为禁用状态。
- [ ] 无限滚动时追加骨架、不跳动；返回后恢复滚动位置和焦点。

**模块三**
- [ ] Hero 高度为 `clamp(300px,43cqw,520px)`；取色失败时回退；正文对比度 ≥4.5:1；滚过 Hero 后顶栏变为实色。
- [ ] 主按钮 7 种状态齐全；`link_expired` 能静默重试一次。
- [ ] shareMissing 能预检出现；「绑定共享」走通 bind 弹窗，成功后 2 秒成功态，再恢复为可播放。
- [ ] 票根只在服务端写入成功后播放；时长为 180/1400/160ms；撤销后不重播。
- [ ] 分季默认选中顺序正确；整行点击即播；未播出的集不可播放；多集合并显示为「第 3–4 集」。

**模块四**
- [ ] 继续观看卡尺寸为 240×135 基准；点击图片续播，点击标题进入详情；隐藏后可撤销，`Hide=false` 会恢复。
- [ ] 待看和收藏的移除是乐观更新、可撤销，失败时回滚到原索引。
- [ ] 历史按日期分组且日期头吸顶；单条删除是延迟提交（4 秒）；清空有 4 个时间范围选项，并说明不影响其他状态。
- [ ] 侧栏中的订阅和下载按条件隐藏；日历显示占位。

**模块五**
- [ ] 未连接时首页显示引导卡；已连接时显示继续观看和最新入库两条轨道；单区块失败不影响其他区块。
- [ ] 关闭播放器后，main 窗口的继续观看、详情页主按钮、分集进度**没有骨架、没有闪烁、不重置滚动**地完成更新；顺序变化时有 FLIP 动画；main 隐藏时延迟到获得焦点再重新获取。

---

## 13. 待决事项（需要指挥官 / 后端确认）

| # | 事项 | 建议 |
|---|---|---|
| 1 | **引入 `@tanstack/react-query` v5**，用来支撑 §1.10 和 §6.3 的无闪烁静默刷新 | 建议批准；替代方案是在 Zustand 中自建同等语义的缓存（成本更高） |
| 2 | **图片取色与 canvas 跨域污染**：Drivemby 图片可能 302 到 CDN | 由 Rust 实现 `image_palette`（§10），前端不读取像素 |
| 3 | **已绑定云盘列表**：公开契约里没有对应接口【缺口】 | Phase 1 从 `MediaSource.Origin.Drive` 累计识别；Phase 2 评估 Agent `status` 能否补充 |
| 4 | **`CommunityRating` 排序**：不在公开的 `SortBy` 枚举里【缺口】 | 默认禁用该项，由后端探测后开放 |
| 5 | **`session-ended` 的发出时机**：必须在 `Stopped` 被服务端确认之后 | 请 Rust 子代理按 §6.3 实现，并确保 main 窗口隐藏时事件也能送达 |
| 6 | **播放历史的入口位置**：Rex 侧栏里没有「历史」项 | 采用「在看」顶栏按钮加「我的」页入口，侧栏不新增 |
| 7 | **起播规格 HUD 位置不一致**：ARCHITECTURE §2.4 写的是「左上角」，规格书 03 §5 写的是「右上角」，现有代码用的是左上 | 不属于 Phase 1 范围，但请在 Phase 5 之前统一 SSOT |
| 8 | **图标迁移**：现有代码依赖 `lucide-react` | Phase 1 新页面统一走 `@/design-system/icons` 入口，Phase 4 一次性替换为原创 SVG |
| 9 | **深色主题主按钮对比度**：现有代码在 `--accent` 上用白字，深色下约 2:1 | 新增 `--on-accent` 并全局替换（Phase 1 顺带修复） |
