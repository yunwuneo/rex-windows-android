# Rex 1.0.2 UI/UX 功能规格与独立视觉实现

本规格以本地 **Rex 1.0.2，Build 19，macOS ARM64** 为基准。对原界面做像素级 1:1 复刻需要权利人授权。下文保留可验证的导航、页面、状态和播放交互，并为 React + Tailwind/CSS + Tauri 2 + libmpv 提供一套视觉独立的实现参数。

已直接核对安装包、本地化、资源目录和部分 ARM64 指令。**已确认**指安装包中有直接证据，**文档记载**指已有分析报告中的观察，**实现值**指本规格选定的参数。此次未启动 Rex，原窗口尺寸、卡片像素尺寸、部分控件的默认排列，以及 HUD 与缓冲动画的精确计时仍待运行时测量。REA 原生会话工具在当前环境未暴露，本次用系统工具做了只读静态复核。原项目文件未修改。 [分析索引](/Users/neo/TestReverse/rex/analysis/README.md) · [原视觉分析](/Users/neo/TestReverse/rex/analysis/07-ui-ux-design-guide.md) · [版本与哈希](/Users/neo/TestReverse/rex/analysis/evidence/identity.json)

## 1. 窗口与导航

| 区域 | Rex 可确认的行为 | 独立实现规格 |
|---|---|---|
| 主窗口 | 内容延伸至标题栏下方，存在默认工具栏和页面工具栏，全屏过渡单独管理。主内容区与侧栏有独立布局 | 初始 `1360×880`，最小 `900×620`。展开侧栏 `248px`，约占初始窗口宽度的 `18%`。紧凑栏 `64px`。按窗口保存位置和尺寸，按观影环境保存路由与侧栏配置 |
| 顶部栏 | 页面可以提供自己的工具栏。浏览顶栏有标题与尾部动作，页面内有返回动作 | 原生交通灯保留，顶部设 `52px` 工具栏。左侧返回和标题，右侧快捷搜索与页面动作。拖窗区域只覆盖空白处 |
| 左侧栏 | 支持展开、收起、页面拖排、右键隐藏、首页配置切换。Swift 行类型含首页、普通页面、搜索、管理配置、导入配置、分组标题、分隔线 | 使用固定实色栏，分组选中项显示竖向蓝色指示条。行高 `38px`，图标 `18px`。主区与侧栏分别滚动。折叠后保留图标及工具提示 |
| 搜索入口 | Mac 搜索字段有来源选择、清除、焦点状态，以及提交、退出和方向键命令 | 顶栏搜索入口进入搜索路由。页内搜索框高 `40px`，宽度 `min(100%, 640px)`。查询为空时显示历史与发现入口，筛选在下一行 |
| 设置与播放器 | Settings 与 Player 均有独立的窗口控制器。设置窗口使用左侧分组和可前进、后退的详情栈 | 三个窗口标签 `main`、`settings`、`player`。设置初始 `1000×720`、侧栏 `228px`。播放器初始 `1120×700`，开启后按媒体比例容纳视频 |

[窗口与侧栏字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:26430) · [Tauri 窗口定制]​(https://v2.tauri.app/learn/window-customization/) · [Tauri 窗口状态](https://v2.tauri.app/plugin/window-state/)

### 侧栏功能分区

- **环境与首页**。头像切换观影环境或首页，支持内置头像及自定义图。入口包括「发现 / Discover」「搜索 / Search」「管理配置 / Manage Configuration」「导入配置 / Import Configuration」。首页配置可切换、拖排、编辑、导出和同步。订阅的首页转为可编辑配置后停止接收原配置更新。原文档也记载了顶部 PRO 入口。 [Mac 导航文案](/Users/neo/TestReverse/rex/analysis/evidence/localizations.json) · [窗口结构](/Users/neo/TestReverse/rex/analysis/07-ui-ux-design-guide.md:100)
- **追剧 / Watch**。实现顺序建议为「在看 / Watching」「日历 / Calendar」「待看 / WatchList」「收藏 / Favorites」「订阅 / Subscription」「下载 / Download」。这是实现顺序。已确认 Mac 有独立的「侧栏『追剧』分区」设置，未配置订阅服务时隐藏订阅，没有可显示下载记录时隐藏下载。隐藏页面可从菜单「前往 › 打开 / Go › Open」进入。拖排应保留隐藏项的存储顺序，重新显示后恢复其位置。 [侧栏记录与条件字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:26701) · [中英规则](/Users/neo/TestReverse/rex/analysis/evidence/localizations.json:2629)
- **管理入口**。中部还有「资源库 / Libraries」「我的 / My」。底部是「设置 / Settings」，有可用更新时出现「更新 / update」。原应用还提供「快捷播放 / Quick Play」菜单动作。跨端文案中的主 Tab、最多 8 项和副 Tab 属于另一套路由描述，Mac 规格以自身侧栏字段和 Mac 文案为准。 [Mac 菜单与跨端文案](/Users/neo/TestReverse/rex/analysis/evidence/localizations.json)

## 2. 设计系统与素材

安装包与分析文档显示，Rex 使用系统语义色、海报驱动氛围、连续圆角、细描边和等宽数字。原生玻璃由 `NSGlassEffectView` 或 `NSVisualEffectView` 承担。详情页调色依赖封面明暗、系统主题和滚动位置。文档中的 `blur(24px)` 出现在 Web 示例中，原生固定模糊半径未获证实。 [材质、取色和排版证据](/Users/neo/TestReverse/rex/analysis/07-ui-ux-design-guide.md:31)

### 独立视觉实现值

| Token | 浅色 | 深色 |
|---|---|---|
| 页面 `--page` | `#F4F3EF` | `#121723` |
| 卡片 `--surface` | `#FFFFFF` | `#1C2434` |
| 分组 `--group` | `#EBEDF2` | `#242F44` |
| 主文字 `--text` | `#1C2433` | `#F2F5FA` |
| 次文字 `--text-muted` | `#526075` | `#ABB7CA` |
| 弱文字 `--text-subtle` | `#66748A` | `#8999B0` |
| 主强调 `--accent` | `#2457D5` | `#9AB5FF` |
| 描边 `--line` | 黑 `10%` | 白 `14%` |

- **排版与空间**。界面 `system-ui, "PingFang SC", sans-serif`。辅助、正文、强调正文、区块标题、页标题、Hero 使用 `12/14/16/20/28/40px`。时间、进度、码率和评分使用 `tabular-nums`。基础间距 `4/8/12/16/24/32/48px`。圆角采用普通圆弧，控件、卡片、面板分别 `8/14/20px`。
- **网格**。按主内容容器宽度设断点 `660/920/1220px`。页边距取 `20/28/36px`，海报墙用 `repeat(auto-fill, minmax(148px, 1fr))`，间距 `16px`。低于 `660px` 时筛选折叠进抽屉，详情元数据在图下换行。
- **材质与动效**。导航使用实色。仅弹出面板采用 `blur(14px) saturate(120%)`，面底不透明度浅色 `.86`、深色 `.84`，内高光 `1px`，浮层阴影 `0 12px 32px rgb(0 0 0 / .22)`。普通卡片依赖描边与明度。悬停 `140ms`，浮层 `180ms`。系统减弱动态效果开启时取消位移、弹簧和循环动效。
- **Hero 取色**。将获授权的封面缩放为 `48×48`，跳过透明像素，按色相与饱和度分桶取代表色并按图片 ID 缓存。取色只用于标题背后的局部氛围，色层最大透明度 `.22`。另铺透明到页面底色的纵向渐变。文字颜色对实际叠合背景测对比度，正文目标 `4.5:1`，不足时增强文字背后的遮罩。图片缺失或采样失败时回退到主题底色。滚动经过 Hero 后恢复常规主题顶栏。

### 安装包素材清单

`assetutil -I` 枚举得到 **5 个 `Assets.car` 文件、4 份不同内容**。Dino 与 Showcase 的目录文件逐字节相同。尺寸下列为资源内像素尺寸。

| 位置 | 已核对的资源与特征 |
|---|---|
| 主 `Assets.car`、`AppIcon.icns` | 应用图标、多尺寸 rendition、图标底板和品牌标记。目录有亮暗相关图层 |
| `RexMacUI` | 单色 `RexLogo` 矢量及位图 rendition。`DrivembyMark` 有明暗两张 `192×192`。含 `Danmu`、手绘日历下划线 `DayUnderline`、评分标记、文件夹和视频/图片/文档类型图标、Emby/Jellyfin/Plex/本地文件夹图标，以及关于和订单页的两张 sprite |
| `RexHomeCore` 和 `RexMacUI` | 分别存在 `avatar-1…24` 与 `EnvironmentAvatar/avatar-1…24`。两套目录同时存在 |
| `RexDinoCore` | `rex-layers.json` 含 `20` 个 `64×64` 字符像素矩阵，分为静止、呼吸、肢体、眼眉嘴与姿势层。票根资源有背景、条码、打印机出口和阴影。背景 `364×138`、单色条码 `98×31`，均有 2 倍 rendition。另有透明的 `watchList` 插画，具体页面用途未动态确认 |
| `RexShowcaseResources` | `65` 条展示媒体记录，配套 `199` 张 JPEG/PNG，其中 `44` 张电影、`21` 张剧集命名图、`134` 张其他 artwork。清单注明 TMDB 来源 |
| `RexBadgeCore` | **41 张 WebP、41 条规则**。分辨率 `4K / 1080p / 720p`，质量 `Remux / BluRay / WEB-DL / WEBRip / SeaDex`，视觉 `DV / HDR10+ / HDR10 / HDR / IMAX Enhanced / IMAX / SDR`，音频 `Atmos+Vision / Atmos / TrueHD+Vision / TrueHD / DTS:X / DTS-HD MA / DTS-HD / DTS / Digital+Vision / DD+ / DD`，声道 `7.1 / 5.1`，编码 `x265 / x264 / AV1`，另有 10 家服务商徽标 |
| 播放资源与空态 | 包含 `PingFangSC.ttf`、Anime4K GLSL 和 Metal 库。静态字段确认资源库和追剧有专用空态 View。资源清单中未确认一套通用空态插画 |

独立实现使用原创图标、SVG 文件类型图和纯文本规格徽标，并使用具有相应授权的海报、片名图与字体。 [安装包资源](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources) · [像素分层数据](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexDesign_RexDinoCore.bundle/Contents/Resources/rex-layers.json) · [徽章分组与规则](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexDesign_RexBadgeCore.bundle/Contents/Resources/ResourceBadgeDefault.json)

## 3. 核心页面

### 首页与发现画板

静态字段确认 **13 个 `BoardWidgetStyle`** 和 **17 个 `BoardSectionKind`**。渲染层另有 `homeBanner`、多个堆叠网格和排行网格。编辑器里的「列表预览 - 小／中／宽／大／超大／全宽」是另一套预设文案，和 13 个枚举的逐项映射仅部分确认。表内尺寸与交互是实现值。 [画板枚举与卡片字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:54198) · [编辑器中英文案](/Users/neo/TestReverse/rex/analysis/evidence/localizations.json:3354)

| 枚举 | 显示名或实现标签 | 布局、构成与交互 |
|---|---|---|
| `banner` | 焦点推荐 - 横幅 / Featured - Banner | 全栏 `2.8:1`，图文分区，标题、年份、简介、查看详情。上一张/下一张可键盘聚焦，悬停暂停轮播 |
| `stack` | 堆叠列表 / Stacked List | 用 `2×1 / 2×2 / 3×2 / 4×4` 作为可配置网格。竖海报 `2:3`，标题与条目数共用底部行，点击打开整组 |
| `stackEditorial` | 专题组合 / Curated Collection | `2:1` 面板，左侧大主图，右侧两张辅图，各图独立进详情，标题进集合 |
| `posterCollage` | 海报拼贴 - 超大 / Poster Collage - Extra Large | `4×4` 拼贴，海报格 `2:3`。窄屏降至 `3×3`，保留查看全部。悬停描边提示可点范围 |
| `cover` | 内容封面 / Content Cover | 单专题入口，竖版 `2:3`、宽版 `16:9`。图外显示标题与来源，悬停仅提升边框与标题明度 |
| `list` | 排行列表 / Rankings | `3×3` 或 `4×4`，窄屏两列。条目含 `44×66px` 缩略图、名次、标题、评分、年份 |
| `listCompact` | 排行榜 - 紧凑 / Rankings - Compact | `56px` 高的紧凑行，左端名次，中间片名，右端评分。悬停显示详情操作 |
| `posterWall` | 海报墙 - 双排 / Poster Wall - Two Rows | 两行，单张 `142×213px`，横向按列滚动，标题在图片下方。首末边缘箭头按可滚动方向显隐 |
| `backdropFeature` | 横图焦点 / Featured Backdrop | 单张 `16:9`，轨道项宽 `min(66cqw, 560px)`，图下显示标题和摘要 |
| `fullWidthBackdrop` | 全宽横图轨道 / Full-width Backdrops | 区块占整栏，内部为 `16:9` 横图卡，桌面约三张，窄屏保留下一卡露出 |
| `fullWidthPoster` | 全宽海报轨道 / Full-width Posters | 区块占整栏，`2:3` 海报轨道，标题、年份和来源可在图下显示 |
| `fullWidthWatchProgress` | 观看进度 - 全宽 / Viewing Progress - Full Width | `240×135px` 缩略图，显示季集、最后进度、剩余时长和继续播放。右键可移除继续观看记录 |
| `personRail` | 热门人物 - 横向 / Popular People - Horizontal | `88px` 圆形头像，姓名及代表作或身份。点击进入人物页 |

角标按数据出现。排行名次固定在排序列，继续观看保留进度，片源规格集中展示在片源卡，无数据时省略对应标签。海报悬停与键盘焦点共用反馈。轨道响应横向手势，垂直滚轮继续滚动页面。编辑器支持添加、拖排、显隐、样式预览、跨首页复制、取消与恢复。组件状态覆盖单区块加载失败、模块缺失、空列表和导入配置失效。 [轨道与悬停文档](/Users/neo/TestReverse/rex/analysis/07-ui-ux-design-guide.md:108) · [发现页编辑字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json)

### 搜索与模块浏览

- **搜索首页**有热门、本日或本周趋势、历史与最近打开的内容。搜索来源按内置来源、媒体库和脚本分组，支持全选、取消全选和单项切换。提交关键词后按来源或结果类型呈现，影片用海报，人物用头像与代表作。允许「查看全部」、清除、重试和空结果状态。输入法组合期间不提交，Esc 先关闭弹层，方向键导航弹层选项。 [搜索文案](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/zh-Hans.lproj/Search.strings) · [Mac 搜索字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:24020)
- **筛选**包括电影、剧集、年份、地区、语言、分类、平台与公司、关键词与自定义 ID。排序覆盖热度、评分、票数、日期及电影票房，具体项目按来源能力显示。「应用」「取消」「重置」分离草稿与已提交查询。可把筛选保存为首页模块。 [搜索中英文案](/Users/neo/TestReverse/rex/analysis/evidence/localizations.json)
- **自然语言搜索**已确认来自官方 `rex.nlsearch` 的「AI 发现 / AI Discover」与「AI 搜索 / AI Search」。脚本接收关键词、语言和用户 ID，返回匹配条目数组，含空输入与服务失败处理。实现采用带示例建议的一次提交搜索，结果仍进入条目浏览。切换搜索来源时撤销前一次查询。 [官方 AI 搜索脚本](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/nlsearch.js:160)
- **模块浏览**以「Rex 官方模块 / Rex Official Modules」、自定义模块合集、导入模块和功能模块为入口。静态材料支持模块列表与管理页，独立命名为「模块广场」的 Mac 页签未获确认。实现可用模块浏览页承载搜索、来源筛选和卡片。卡片含图标、名字、版本、作者、能力和安装状态，进入详情后展示函数与参数，按能力提供添加到首页。 [模块管理本地化](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/zh-Hans.lproj/SettingsModules.strings) · [官方模块清单](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/RexScript_RexScript.bundle/Contents/Resources/OfficialModules/manifest.json)

### 媒体库与 Drivemby

| 视图 | 实现规格 |
|---|---|
| 资源库首页 | 可折叠分组放来源卡。卡面展示头像、库名、类型、连接状态和附带状态。支持新增、管理、重排。已缓存且线路离线时保留可浏览内容和状态提示 |
| 媒体目录 | 顶部提供库切换、当前分类、搜索、刷新、排序。默认海报墙，按适配器提供电影、剧集、合集、目录与分类。点击合集进入子视图并保留返回状态。按电影与剧集分别保存排序。标题、加入日、发行日、评分、时长、分辨率、年份等按来源能力开放 |
| 原始文件 | 面包屑、列表/缩略图切换、按名称/修改时间/大小升降序。提供自己的文件搜索、刷新和空目录状态 |
| Drivemby | 显示未连接、检查中、需绑定邮箱、开通中、添加库、同步中、已同步、失败。同步卡展示文件夹数、视频数与最后同步时间，有数据时展示已识别、待识别和未匹配数。支持立即同步、选择刮削目录、开始或继续刮削及停止。断开后仍可浏览原始文件，已整理内容按服务端状态处理 |

识别整理与视频播放分别建模。接入记录存库与线路身份，播放请求从适配器解析当前可用线路。Emby/Jellyfin、Plex、本地目录与直接文件源各自保留能力状态。同步界面使用文件和目录**元数据**描述，Swift 节点模型包含名称以外的大小、修改时间等字段。 [Drivemby 分析](/Users/neo/TestReverse/rex/analysis/01-drivemby.md:15) · [同步和刮削本地化](/Users/neo/TestReverse/rex/analysis/evidence/feature-localizations.txt:1) · [原生媒体目录字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:19983)

### 影视详情

1. **Hero**。按用户偏好取横向剧照或无字海报。独立布局设 `clamp(300px, 43cqw, 520px)`，图片区与标题区可以并排，窄屏时标题落到图下。信息顺序为片名图或文字标题、年份/分级/时长/类型、评分、简介和动作。简介默认两行，可展开。评分只显示有数据的来源。
2. **播放与选源**。主按钮有准备、播放、继续播放、失败重试状态。旁侧提供选源、待看、收藏、标记观看、订阅及更多。片源卡包含来源、文件/版本名、码率、规格徽标和预加载状态。多版本及线路进入独立选择层。技术媒体信息默认折叠，展开后按视频、音频、字幕三组列字段。
3. **待看反馈**。Rex 票根模型包含标题、副标题、发行信息、海报与评分，原生字段支持重力、落地与拖拽。独立实现用一张**竖向观影凭证**从待看按钮旁升起，`180ms` 入场、`1400ms` 停留、`160ms` 退出。成功写入才触发动效，移出只更新状态。提供撤销，减弱动态效果时使用静态确认。
4. **剧集与附属内容**。分季切换后保留当前季，上方标记正在观看的集。剧集条目有缩略图、集数、标题、时长、播出日、简介和观看进度。后续区块为演职员、预告与特辑、相关推荐和相似作品。有对应数据时显示集合、播出日历及提醒入口。 [详情页文档](/Users/neo/TestReverse/rex/analysis/07-ui-ux-design-guide.md:121) · [票根字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:15639) · [详情中英资源](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/zh-Hans.lproj/Details.strings)

## 4. Mac 设置的 6 个分组与 18 个页面

原生 `MacSettingsPane` 是**侧栏页面**结构。通过函数 `0x1012adc28` 与静态数组 `0x1039009f0…0x103900ae0` 核对了下表的分组和顺序。「资源库」「观影环境」「弹幕」「片段跳过」应保留各自操作入口。它们未出现在此 Mac 顶级枚举中。 [设置窗口与分组字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:26317) · [设置中英文案](/Users/neo/TestReverse/rex/analysis/evidence/localizations.json:4280)

| 分组 | 页面顺序与主要配置 |
|---|---|
| 首组，无标题 | **Rex PRO**，计划与权益。**存储与缓存 / Cache**，图片、视频、下载、模型、资源库数据及清理。**iCloud**，同步开关、状态、手动同步、备份及恢复。**Trakt**，连接、授权状态、读取和上报范围 |
| 播放体验 / Playback Experience | **播放 / Playback**，起播规格、起播动画、剩余时间、从头播放、缓存、详情预加载、连播预加载、精确定位、预览和片段跳过。**音画 / Picture and Sound**，画面适配、HDR、SDR 转 HDR、动态映射、画质增强、音频引擎、天空声道和首选语言。**操控 / Controls**，快退快进秒数、双击全屏、倍速、快捷键恢复。**AI 字幕 / AI Subtitles**，识别模型、语言、系统或 AI 翻译、服务商、测试、规则及用量 |
| 使用偏好 / App Preferences | **数据与资源 / Aggregated Data**，元数据、海报和 Logo 语言、来源、聚合优先级、片源排序、服务器预处理缩略图。**模块 / Modules**，文件或链接导入、模块源、启停、排序、重复项、首页引用及功能类型。**外观与交互 / Interface**，跟随系统/深色/浅色、恢复上次栏目、减弱动画与视觉效果、封面和剧照、预告播放、图标库、资源徽标、首页锁定和侧栏配置 |
| 服务 / Services | **剧集提醒 / Episode Reminders**，默认提醒时间、通知与入库提醒。**反向代理 / Reverse Proxy**，配置代理（`http://`/`https://`/`socks5://`/`socks5h://`），按 `boundCatalogIds` 绑定媒体服务器线路，并支持全局唯一 `applyToExternal` 外网代理开关。**自建服务订阅 / Self-hosted Service Subscriptions**，开关、服务地址、账号密码或 API Token、OTP 测试、验证状态、同步移除 |
| 应用 / App | **PRO 与授权 / PRO and Licensing**，账号、设备、权益、订单。**反馈与改进 / Feedback and Improvements**，提交问题、附件、反馈记录与会话。**重新认识 Rex / Onboarding**，重新进入引导 |
| 关于 / About | **关于 Rex / About Rex**，应用信息、隐私与条款、TMDB 声明。安装包还有「命令行与 AI 控制」页面文案和类型，具体导航位置未独立核实 |

资源库管理保留连接、媒体库、线路、iCloud、高级等表单分段，具体随来源变化。播放设置的共享资源还含横屏、触控捏合和移动端背景手势。Mac 实现应按实际平台能力显示设置。 [资源库表单枚举](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:19038) · [播放配置文案](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/zh-Hans.lproj/SettingsPlayback.strings) · [AI 字幕文案](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/zh-Hans.lproj/SettingsSubtitle.strings)

### 反向代理作用域与隔离边界（跨端实现约定）

- **配置结构与互斥规则**：`service_configs` 中 `service_kind = "reverse_proxy"` 的 `serviceId` 必须匹配 `proxy:<id>`（如 `proxy:<uuid>`、`proxy:mobile`、`proxy:tv`），支持 `http://`、`https://`、`socks5://`、`socks5h://`（禁止内嵌凭据、query、fragment 与端口 `0`，推荐 `http://` 或 `socks5h://`）。`boundCatalogIds` 控制 Drivemby / Emby 同源 API 代理；`applyToExternal` 为全局互斥外网开关（任意节点保存 `applyToExternal: true` 时，后端在同一事务内自动将其余节点的 `applyToExternal` 置为 `false` 并递增 `rev`）。
- **外网代理接入面**：当 `proxy.enabled = true` 且存在启用中的 `applyToExternal` 代理时，统一代理外部图片（`rex-img://localhost/ext`）、Drivemby 图片 `302` 跳转、TMDB API、第三方跳过源与 RexScript 插件常规外网请求。
- **直连隔离与 Fail-Closed**：媒体直连 CDN / 视频流、RexScript 大流量视频流、`127.0.0.1` 本地 SMB 回环代理、App 自动更新与遥测保持直连隔离；外网链路通过 `ProxyHostExemptDnsResolver` 仅豁免代理宿主自身解析，目标地址仍受 SSRF 与本机网卡枚举校验约束，且在代理异常时严格 **Fail-Closed**（不静默回退直连）。

## 5. 播放器覆层

### 顶栏、底栏和时间轴

原生控件字段确认了顶、底、角三个独立遮罩，打开主窗口、标题、置顶、状态工具栏、时间、进度、播放、快退/快进、下一集、画质、音量、原盘版本、选集和倍速。Mac 顶栏可从操作面板点击添加或移除按钮，也可拖入和排序，容纳不足时有「更多」。 [原生控件字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:21920) · [播放器文案](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/zh-Hans.lproj/MacPlayer.strings)

独立实现采用以下布局和交互。

- **顶栏 `54px`**。左侧主窗口入口与片名/季集，右侧放信息、置顶与更多。状态工具栏内的字幕、弹幕、片段按钮可编辑。弹层打开时保持控件可见，Esc 先关闭最上层弹层。
- **底栏 `96px`**。上行是左侧当前时间、中央时间轴、右侧总时长或剩余时长。下行左侧播放、快退、快进和下一集，右侧音量、倍速、选集、片源、更多面板及全屏。视觉轨高 `4px`，命中区高 `24px`。
- **时间轴**。底轨、缓存段、已播放段分层，章节是点标记，可跳片段是区间。指针悬停或拖动时显示时间与 `160×90px` 缩略图，靠边时限制预览框位置。拖动期间使用局部预览值，释放才提交 seek。缩略图未就绪时继续显示时间，服务器缩略图可用时优先使用。键盘焦点支持操作时间轴。
- **显隐策略**。播放且空闲 `2400ms` 后隐藏控制和遮罩。指针移动、键盘唤醒、键盘焦点、暂停、拖动或弹层都能保持可见。焦点离开当前窗口时取消未提交拖动。音量、速度和快退/快进回显用顶部居中的短提示。
- **片段跳过**。按片头、片尾、中间片段提供关闭、手动、自动和自定义。时间戳来源包括 Rex 手动数据、Emby、TheIntroDB、IntroDB、PublicMetaDB，支持启停及拖排优先级。自动模式可在跳前或跳后提醒，取消自动跳过后是否保留手动按钮取决于偏好。手动点按跳至片段结束。编辑支持标记开始、结束、调整类型、跳到位置、保存和删除。实现中按播放项与片段 ID 记录跳过或取消，避免同一次进入区间时反复触发。 [片段配置](/Users/neo/TestReverse/rex/analysis/evidence/localizations.json:2) · [片段与 HUD 字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:62928)

### 起播规格 HUD 与缓冲动画

| 状态 | Rex 证据 | 独立实现 |
|---|---|---|
| 起播规格 HUD | 本地化明确为开始播放后显示在**左上角**。可确认分辨率、动态范围、编码、音频。数据模型还有位深、帧率、码率、声道、Atmos 标记和 DV Profile。原生 View 有计时、折叠、标记成形与退出字段。完整显示时长未确认 | 在**右上角**做两行规格条，`220–320px` 宽。首行分辨率与动态范围，次行编码与音频。首帧且数据可用时触发，每个播放代次一次。`160ms` 淡入、`2600ms` 停留、`180ms` 淡出。缺失值省略，详细值进入信息面板 |
| 起播等待 | 明确有「起播加载动画」开关，关闭时用加载圈。静态追踪器有 `hidden / loading / finishing`。资源有分层像素恐龙；背景模型含客厅、书房、卧室、露营、影院及日、暮、夜、雨。确切进入延迟和中途缓冲是否复用未确认 | 使用原创逐格取景框动画。切源或选集后等待 `300ms` 仍未出首帧才出现，首帧后 `120ms` 退场。关动画或减弱动态时用简单指示器。首帧后的再缓冲使用轻量状态提示，错误显示重试与换源 |

[播放器偏好原文](/Users/neo/TestReverse/rex/Rex.app/Contents/Resources/en.lproj/SettingsPlayback.strings) · [规格和起播状态模型](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:62928) · [已有动效分析](/Users/neo/TestReverse/rex/analysis/07-ui-ux-design-guide.md:140)

### 播放面板

| 面板 | 控件与状态 |
|---|---|
| 片源与原盘 | 当前来源、其他来源、版本、服务器线路、预加载与失败状态。切换时保留目标时间，线路切换失败可继续原线路 |
| 选集 | 季、来源分组、集列表、当前集、已看和进度。打开定位当前集，切集时更新窗口标题与可用轨道 |
| 音轨 | 语言、轨道名、编码、声道、默认与选中。提供音频延迟，切源后重新匹配轨道 |
| 字幕 | 主字幕、副字幕、关闭、内封、外挂导入、来源和 AI。支持字幕正负延迟，位置、字号、颜色、描边、背景、阴影、图片字幕缩放，以及内嵌样式、HDR 字幕。对不能调整而会互相覆盖的双图形字幕给出冲突状态。翻译显示支持仅翻译、原文＋翻译或翻译＋原文 |
| 弹幕 | 开关、来源、导入、重新加载、搜索结果、数量与加载状态。可设不透明度、行数、行距、顶部/底部/滚动、固定转滚动及关键词过滤。按当前播放时间重置发送游标 |
| 倍速与画面 | 倍速即时生效，长按状态与持久倍速分开。画面支持适应、填满裁剪、拉伸及不裁剪。实现倍速预设置为 `0.5 / 0.75 / 1 / 1.25 / 1.5 / 1.75 / 2×` |
| 信息与调校 | 当前源、容器、解码方式、分辨率、帧率、位深、动态范围、视频与音频编码、码率、声道、采样率、缓存、下载速度和播放状态。画质增强与 HDR 调校依据后端能力启用 |

播放器面板采用靠右停驻的 `320px` 抽屉，窄窗口改为底部抽屉。面板内明确区分本次播放设置与持久偏好。 [播放面板中英语料](/Users/neo/TestReverse/rex/analysis/evidence/localizations.json) · [音轨和字幕偏好字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:63094)

### Mac 出厂播放快捷键

以下是八个**可录制的播放动作**。默认值来自 `MacShortcutAction` 枚举与 ARM64 默认分支 `0x100f757e8…0x100f75950`，并在另一处代码路径中交叉核对。

| 动作 | Rex 出厂键位 |
|---|---|
| 播放 / 暂停 · Play / Pause | `Space` |
| 快退 · Seek Backward | `←` |
| 快进 · Fast Forward | `→` |
| 增大音量 · Volume Up | `↑` |
| 减小音量 · Volume Down | `↓` |
| 上一集 · Previous Episode | 无 |
| 下一集 · Next Episode | 无 |
| 截图 · Capture Frame | `⌘'`，Command 加单引号 |

点按录制框再按组合键，`Delete` 清除，`Esc` 取消。保留的菜单键产生错误提示。与另一个播放动作冲突可确认替换，替换后原动作变为无。左右键与快退、快进按钮共用设定时长。实现中由原生菜单和 React 共用动作注册表，在文本输入、录制框、弹层导航和时间轴聚焦时，交给相应的焦点组件处理。 [动作字段](/Users/neo/TestReverse/rex/analysis/evidence/swift-fields.json:20920) · [快捷键冲突与录制文案](/Users/neo/TestReverse/rex/analysis/evidence/localizations.json:2755)

## 6. React、Tauri 2 与 libmpv 的实现契约

- **React 与 CSS**。组件可落为 `AppShell`、`Sidebar`、`BoardSection`、`SearchPage`、`LibraryPage`、`MediaDetail`、`SettingsShell`、`PlayerOverlay` 和 `Timeline`。首页配置用稳定的 `sectionId + style + variant`，样式与网格变体分别保存。路由保存环境、首页、来源、作品和季集身份。返回时恢复搜索条件、海报区滚动与触发控件焦点。
- **原生视频与 Web UI**。Rust 持有 libmpv 会话与原生视频表面，WKWebView 展示覆层。先用最小集成验证视频表面、透明合成、焦点、全屏和 Retina 缩放。原生视频像素保留在原生渲染路径。Rust 到 WebView 用 Tauri `Channel` 推送状态，UI 用命令提交操作，进度消息可合并。Rex 原播放链路的现有分析指向 KSPlayer/FFmpeg 等组件。libmpv 是本方案的实现选择。 [Rex 播放链路分析](/Users/neo/TestReverse/rex/analysis/06-native-disassembly-deep-dive.md:114) · [libmpv 渲染接口](https://github.com/mpv-player/mpv/blob/master/include/mpv/render.h) · [Tauri Channel](https://v2.tauri.app/develop/calling-frontend/)
- **状态契约**。统一快照包含 `generation`、`mediaId`、`phase`、`position`、`duration`、`pausedForCache`、`seekableRanges`、`chapters`、`segments`、`tracks`、`selectedTracks`、`rate`、`mediaSpec` 和 `error`。加载或换源生成新代次，丢弃旧代次的缩略图、轨道和定时器回调。观察 `time-pos`、`duration`、`paused-for-cache`、`demuxer-cache-state`、`chapter-list` 和 `track-list`。`playback-restart` 也会在 seek 后出现，首帧 HUD 还应检查当前代次是否已展示及原生表面的呈现状态。HDR、双字幕、原盘、AI 和分辨率切换由后端上报实际能力。 [mpv 属性与事件手册](https://mpv.io/manual/master/) · [libmpv 客户端接口](https://github.com/mpv-player/mpv/blob/master/include/mpv/client.h)

验收应覆盖 **13 个首页样式、18 个设置页、两套语言和两种主题**，以及侧栏隐藏恢复、来源切换失败回退、键盘录制冲突、双字幕冲突、缩略图缺失回退、手动与自动跳过、换源后的起播反馈去重。原应用的默认几何、部分首页预设映射和动画精确计时属于仍待实测的项目。上述实现尺寸和时长可直接作为独立设计的验收值。