# Rex for Android & Android TV — UI/UX 设计规格书

> **适用范围**：Android 手机 / 平板（`mobile` 风味，Jetpack Compose Material 3）与 Android TV（`tv` 风味，Compose for TV `androidx.tv:tv-material`）全端界面、组件、动效、双引擎播放器覆层、焦点树与原创资产规范。  
> **交付对象**：Android 实现子代理（Kotlin + Jetpack Compose + Material 3 + Compose for TV + Coil 3 + Media3 + libmpv JNI）与测试/评审子代理。  
> **单一事实源（SSOT）**：
> - [03-ui-ux-and-player.md](file:///C:/Users/zewen/repos/rex-windows/docs/specs/03-ui-ux-and-player.md)
> - [04-android-and-tv.md](file:///C:/Users/zewen/repos/rex-windows/docs/specs/04-android-and-tv.md)
> - [tokens.css](file:///C:/Users/zewen/repos/rex-windows/src/design-system/tokens.css)
> - [phase1-ui-ux-design-spec.md](file:///C:/Users/zewen/repos/rex-windows/docs/design/phase1-ui-ux-design-spec.md)
> - [phase4-ui-ux-design-spec.md](file:///C:/Users/zewen/repos/rex-windows/docs/design/phase4-ui-ux-design-spec.md)
> - [phase5-ui-ux-design-spec.md](file:///C:/Users/zewen/repos/rex-windows/docs/design/phase5-ui-ux-design-spec.md)
>
> **本文性质**：纯 UI/UX 设计规格文档，不修改任何源代码。

---

## 0. 全局视觉总纲与双端硬约束

1. **视觉血统 100% 同源**：Android Mobile 与 Android TV 无条件继承 Rex 既有视觉语言——温润纸白/深海夜蓝语义色板、海报驱动局部氛围、统一圆角阶梯（`8 / 14 / 20.dp`）、细描边与明度分层、等宽数字（`tnum`）以及 100% 原创图标与像素资产。
2. **禁止拷贝原 App 或第三方品牌素材**：所有 UI 图标、应用图标、TV `320×180` Banner、24 套观影环境头像、32×32 像素恐龙矩阵、手绘日历下划线、单字云盘徽记及纯文本规格徽标均为原创矢量/Canvas 代码实现，**严禁**引入第三方图标库或复制官方网盘/流媒体商标。
3. **双构建风味隔离（严格按交互介质设计）**：
   - `mobile`（`com.rex.android`）：触控与单手可达优先，采用 Material 3 + `WindowSizeClass` 自适应导航、全面屏手势安全区避让、触控播放器手势仲裁与画中画（PiP）。
   - `tv`（`com.rex.android.tv`）：10-foot 客厅遥控器 D-Pad 焦点优先，采用 `androidx.tv:tv-material` + `androidx.compose.foundation` 现代焦点/居中滚屏原语（`LocalBringIntoViewSpec` + `Modifier.focusRestorer()`），强制暗色影院优先与过扫描安全区（`48.dp / 27.dp`）。
4. **材质与性能硬边界**：
   - 导航栏、抽屉底、页面常规卡片一律实色（`surface` / `group` + `1.dp` `line` 描边）。
   - **禁止在播放器 `SurfaceView` 上方及低内存 Android TV 设备上启用实时 `RenderEffect` 高斯模糊**：视频覆层与 TV 弹层统一使用三档影院暗色半透明着色底（`0.86 / 0.88 / 0.90` + 顶部 `1.dp` 内高光边框），与 Windows 端 `.rex-player-glass` 保持严格一致。
5. **减弱动效与降低透明度双联动**：所有动画均受 `LocalRexReducedMotion` 门控（同时监听应用内 `interface.reducedMotion` 与系统 `Settings.Global.ANIMATOR_DURATION_SCALE == 0f`）；`interface.reducedTransparency == true` 时所有半透明覆层降级为实色。

---

## 1. 共享 Design System Tokens（`:core:designsystem` Compose 实现映射）

共享设计系统模块 `:core:designsystem` 向 `:feature:mobile` 与 `:feature:tv` 提供统一的 `RexTheme`、`LocalRexColors`、`LocalRexTypography`、`LocalRexShapes`、`LocalRexSpacing`、`LocalRexReducedMotion` 与 `LocalRexReducedTransparency`。

### 1.1 浅色 / 深色 / 影院暗色语义色板与 TV 暗色优先策略

严格对齐 [tokens.css](file:///C:/Users/zewen/repos/rex-windows/src/design-system/tokens.css)，禁用 Android 12+ Material You 壁纸动态主题覆写 Rex 语义色（`dynamicColor = false`），动态取色仅用于影视详情 Hero 局部氛围。

| Token 名（`RexColors` 字段） | 浅色模式（Light） | 深色模式（Dark） | 播放器影院暗色（CinemaDark） | 用途与对比度基线 |
|---|---|---|---|---|
| `page` | `#F4F3EF` (`0xFFF4F3EF`) | `#121723` (`0xFF121723`) | `#0D111A` (`0xFF0D111A`) | 页面底色（TV 默认深蓝夜幕，避免纯黑拖影） |
| `surface` | `#FFFFFF` (`0xFFFFFFFF`) | `#1C2434` (`0xFF1C2434`) | `rgba(18,23,35,0.90)` (`0xE6121723`) | 卡片、导航栏、设置组容器底色 |
| `group` | `#EBEDF2` (`0xFFEBEDF2`) | `#242F44` (`0xFF242F44`) | `rgba(255,255,255,0.08)` (`0x14FFFFFF`) | 次级分组槽、分段控件底、骨架底 |
| `text` | `#1C2433` (`0xFF1C2433`) | `#F2F5FA` (`0xFFF2F5FA`) | `#F2F5FA` (`0xFFF2F5FA`) | 主文字（浅/深对比度均 > `12:1`） |
| `textMuted` | `#526075` (`0xFF526075`) | `#ABB7CA` (`0xFFABB7CA`) | `rgba(242,245,250,0.74)` (`0xBDF2F5FA`) | 次要信息、副标题、简介（≥ `4.8:1`） |
| `textSubtle` | `#66748A` (`0xFF66748A`) | `#8999B0` (`0xFF8999B0`) | `rgba(242,245,250,0.56)` (`0x8FF2F5FA`) | 辅助标签、弱提示（≥ `4.5:1`） |
| `accent` | `#2457D5` (`0xFF2457D5`) | `#9AB5FF` (`0xFF9AB5FF`) | `#9AB5FF` (`0xFF9AB5FF`) | 主强调、主按钮、TV 焦点描边、已播进度 |
| `accentSoft` | `rgba(36,87,213,0.12)` (`0x1F2457D5`) | `rgba(154,181,255,0.15)` (`0x269AB5FF`) | `rgba(154,181,255,0.18)` (`0x2E9AB5FF`) | 选中胶囊底、侧栏选中态、高强调徽标底 |
| `onAccent` | `#FFFFFF` (`0xFFFFFFFF`) | `#0E1A3A` (`0xFF0E1A3A`) | `#0E1A3A` (`0xFF0E1A3A`) | **强制约束**：深色下 `#9AB5FF` 上用深靛字（对比度 `8.9:1`），严禁白字 |
| `line` | `rgba(0,0,0,0.10)` (`0x1A000000`) | `rgba(255,255,255,0.14)` (`0x24FFFFFF`) | `rgba(255,255,255,0.14)` (`0x24FFFFFF`) | 常规 `1.dp` 卡片边框与分割线 |
| `lineStrong` | `rgba(0,0,0,0.16)` (`0x29000000`) | `rgba(255,255,255,0.22)` (`0x38FFFFFF`) | `rgba(255,255,255,0.24)` (`0x3DFFFFFF`) | 悬停/高亮边框、降透明实色边框 |
| `success` / `successSoft` | `#1B7F45` / `0x1F1B7F45` | `#6FD69A` / `0x296FD69A` | `#6FD69A` / `0x296FD69A` | 已连接、已看、已预加载、成功反馈 |
| `warning` / `warningSoft` | `#A15C00` / `0x1AA15C00` | `#F2B866` / `0x24F2B866` | `#F2B866` / `0x29F2B866` | 离线缓存、shareMissing、双字幕冲突 |
| `danger` / `dangerSoft` | `#C2362F` / `0x1AC2362F` | `#FF8A80` / `0x24FF8A80` | `#FF8A80` / `0x29FF8A80` | 鉴权过期、播放失败、危险删除 |
| `scrim` | `0x660C1018` (`40%`) | `0x8F04060A` (`56%`) | `0x9904060A` (`60%`) | 模态弹窗、侧边抽屉展开遮罩 |
| `mediaScrim` | `0x8C000000` (`55%`) | `0x8C000000` (`55%`) | `0x8C000000` (`55%`) | 海报/剧照上的角标托底（主题无关） |
| `glassTier1` | `0xDBFFFFFF` (`86%`) | `0xDB1C2434` (`86%`) | `0xDB121723` (`86%`) | 轻浮层（时间气泡、回显胶囊、再缓冲条） |
| `glassTier2` | `0xE0FFFFFF` (`88%`) | `0xE01C2434` (`88%`) | `0xE0121723` (`88%`) | 标准覆层（HUD、跳过浮层、恐龙加载卡） |
| `glassTier3` | `0xE6FFFFFF` (`90%`) | `0xE61C2434` (`90%`) | `0xE6121723` (`90%`) | 高对比面板（播放抽屉、弹窗、错误卡） |
| `reducedTransparencySolid` | `#FFFFFF` | `#1C2434` | `#141A27` | `reducedTransparency = true` 时实色底 |

**专用扩展色常量（`RexExtendedColors`）**：
- **云盘单字徽记**：
  - 百度网盘（`百`）：浅 `#E8EEFC` / `#2D5BD8`；深 `#24345A` / `#A8C0FF`
  - 光鸭网盘（`鸭`）：浅 `#FDF1DC` / `#9A5B00`；深 `#4A3A1C` / `#F5C979`
  - 115 网盘（`115`）：浅 `#E3F1FB` / `#1C6FA8`；深 `#1D3A50` / `#8CCBF5`
- **时间轴 5 类可跳片段色**：
  - `intro`（片头）：`#F5B942` · `outro`（片尾）：`#8B7CFF` · `recap`（前情回顾）：`#4CC9F0` · `preview`（预告）：`#6FD69A` · `intermission`（插曲）：`#F48FB1`

**TV 暗色影院优先策略**：
- `tv` 风味默认锁定 `RexDarkColors`（客厅 10-foot 观影环境下，大面积浅色页面在暗光房间会产生眩光、降低海报色彩饱和度感知并加剧 OLED/Mini-LED 光晕）。
- 若云端/备份配置中 `appearance.theme == "light"`，TV 端读取本地默认开启的 `tv.cinemaDarkPriority = true`（可在 TV「设置 → 外观与交互」手动关闭以允许切换浅色），避免跨端同步误将客厅电视切成刺眼白底。
- **播放器全局隔离**：无论 `mobile` 还是 `tv`，进入播放器路由时一律在外层包裹 `RexTheme(colorMode = RexColorMode.CinemaDark)`，确保抽屉内所有复用控件（`Switch`、`SegmentedControl`、下拉菜单、卡片）恒为暗影院高对比语义。

```kotlin
// :core:designsystem — Material 3 与 TV Material 桥接示意
@Immutable
data class RexColors(
    val isDark: Boolean,
    val page: Color,
    val surface: Color,
    val group: Color,
    val text: Color,
    val textMuted: Color,
    val textSubtle: Color,
    val accent: Color,
    val accentSoft: Color,
    val onAccent: Color,
    val line: Color,
    val lineStrong: Color,
    val success: Color,
    val successSoft: Color,
    val warning: Color,
    val warningSoft: Color,
    val danger: Color,
    val dangerSoft: Color,
    val scrim: Color,
    val mediaScrim: Color,
    val glassTier1: Color,
    val glassTier2: Color,
    val glassTier3: Color,
    val reducedTransparencySolid: Color,
)

// Mobile Material3 ColorScheme 映射关键项
fun RexColors.toMaterial3ColorScheme() = if (isDark) {
    darkColorScheme(
        primary = accent,
        onPrimary = onAccent,
        primaryContainer = accentSoft,
        onPrimaryContainer = accent,
        background = page,
        onBackground = text,
        surface = surface,
        onSurface = text,
        surfaceVariant = group,
        onSurfaceVariant = textMuted,
        outline = line,
        outlineVariant = lineStrong,
        error = danger,
        onError = Color(0xFF1C0908),
        scrim = scrim,
    )
} else {
    lightColorScheme(
        primary = accent,
        onPrimary = onAccent,
        primaryContainer = accentSoft,
        onPrimaryContainer = accent,
        background = page,
        onBackground = text,
        surface = surface,
        onSurface = text,
        surfaceVariant = group,
        onSurfaceVariant = textMuted,
        outline = line,
        outlineVariant = lineStrong,
        error = danger,
        onError = Color.White,
        scrim = scrim,
    )
}
```

### 1.2 排版字阶（Mobile vs TV 10-foot 放大体系）与 `tnum` 等宽数字

继承 Rex 严格的 6 级主字阶 + 1 级 MicroBadge 特例；TV 端基于 **10-foot（约 2.5–3 米观影距离）** 应用 **`1.20× ~ 1.33×`** 放大系数，正文字号下限严格为 **`18.sp`**，辅助文字下限严格为 **`16.sp`**（仅高对比徽标允许 `13.sp`）。

| 语义角色（`RexTypography`） | Mobile（Phone / Tablet）字号 / 行高 / 字重 | TV（10-foot）字号 / 行高 / 字重 | TV 放大倍率 | 典型用途 |
|---|---|---|---|---|
| `microBadge` | `11.sp / 14.sp` · `SemiBold (600)` | `13.sp / 18.sp` · `SemiBold (600)` | `1.18×` | `SpecBadge`（`4K/DV/Atmos`）、作用域标、角标胶囊 |
| `caption` | `12.sp / 16.sp` · `Medium (500)` | `16.sp / 22.sp` · `Medium (500)` | `1.33×` | 年份/评分/时长、帮助说明、时间轴时间、HUD 次行 |
| `body` | `14.sp / 21.sp` · `Normal (400)` | `18.sp / 26.sp` · `Normal (400)` | `1.29×` | 影片简介、表单正文、错误描述、设置说明 |
| `bodyStrong` | `14.sp / 20.sp` · `SemiBold (600)` | `18.sp / 24.sp` · `SemiBold (600)` | `1.29×` | 海报/剧集卡片标题、列表行主标题、按钮文案 |
| `emphasis` | `16.sp / 22.sp` · `SemiBold (600)` | `20.sp / 28.sp` · `SemiBold (600)` | `1.25×` | 顶栏标题、抽屉面板标题、弹窗标题、排位数字 |
| `section` | `20.sp / 28.sp` · `SemiBold (600)` | `24.sp / 32.sp` · `SemiBold (600)` | `1.20×` | 首页画板区块标题、详情分集/演职员区块头 |
| `page` | `26.sp / 32.sp`（Compact）<br>`28.sp / 34.sp`（Medium+）· `Bold (700)` | `32.sp / 40.sp` · `Bold (700)` | `1.14–1.23×` | 顶层页头大标题、设置页标题、空态主标题 |
| `hero` | `32.sp / 38.sp`（Compact）<br>`40.sp / 44.sp`（Medium+）· `Bold (700)` · `-0.01.em` | `44.sp / 50.sp` · `Bold (700)` · `-0.01.em` | `1.10–1.38×` | 影视详情无 Logo 时的主片名 |

**字体与 `tnum` 等宽数字铁律**：
- 界面字体：`FontFamily.SansSerif`（系统 Roboto + Noto Sans CJK SC 混排，零额外 TTF 包体负担）；路径/SMB 地址/票根编号：`FontFamily.Monospace`。
- **强制 `tnum` 扩展属性**：
  ```kotlin
  fun TextStyle.tabular(): TextStyle = copy(fontFeatureSettings = "tnum")
  ```
- **强制调用 `.tabular()` 清单**：播放当前时间/总时长/剩余时长、拖动预览时间、分辨率/帧率/码率/位深/采样率、音量/亮度百分比、倍速数值、音轨/字幕延迟秒数、评分（`8.6`）、年份与季集号（`S2 · E8`）、排行榜名次、文件大小/下载速度/缓存体积、弹幕与屏蔽条数、片段倒计时秒数与版本号。

### 1.3 圆角、间距与覆层描边规范

| 类别 | Token 名 | Mobile 参数 | TV 参数 | 说明 |
|---|---|---|---|---|
| **圆角** | `control` | `8.dp` | `10.dp` | 按钮、输入框、分段项、缩略小图、徽标（徽标 `6.dp`） |
| | `card` | `14.dp` | `14.dp` | 海报卡、剧集卡、片源卡、设置卡片、HUD 卡片 |
| | `panel` | `20.dp` | `20.dp` | BottomSheet 顶角、Dialog、Banner 横幅、播放抽屉 |
| | `pill` | `999.dp` | `999.dp` | FilterChip、StatusPill、跳过手动胶囊、顶部回显 |
| **间距** | `xxs / xs / sm / md / lg / xl / xxl` | `4 / 8 / 12 / 16 / 24 / 32 / 48.dp` | `4 / 8 / 12 / 16 / 24 / 32 / 48.dp` | 严格 4dp 网格体系 |
| **页面水平边距** | `pageHorizontal` | Compact `16.dp` · Medium `24.dp` · Expanded `28.dp` | **`48.dp`**（过扫描安全区） | 全出血背景忽略此值，可交互内容严格遵守 |
| **区块垂直间距** | `sectionGap` | Compact `24.dp` · Tablet `32.dp` | **`32.dp`** | 画板区块间、详情分区间垂直留白 |
| **区块头到内容** | `sectionHeaderGap` | `12.dp` | `16.dp` | TV 额外留 `4.dp` 缓冲供首排聚焦放大 `1.06×` |
| **卡片网格间距** | `cardGap` | Compact `12.dp` · Tablet `16.dp` | **`20.dp`** | TV `20.dp` 间距确保 `1.06×` 放大 + `2.5.dp` 描边永不触碰邻卡 |

**覆层表面统一绘制 Modifier（`Modifier.rexOverlaySurface(tier)`）**：
- 背景：当 `LocalRexReducedTransparency.current == true` 时取 `colors.reducedTransparencySolid`，否则按档位取 `glassTier1 (0.86)` / `glassTier2 (0.88)` / `glassTier3 (0.90)`。
- 边框：`1.dp` `colors.line`（Tier 3 或降透明态 `colors.lineStrong`），并在顶部内缘通过 `drawWithContent` 绘制 `1.dp` 高光线（浅色 `Color(0xB3FFFFFF)`，深色/影院 `Color(0x1FFFFFFF)`）。

### 1.4 动效曲线与减弱动效双联动（`RexMotion`）

```kotlin
object RexMotion {
    val StandardEasing = CubicBezierEasing(0.2f, 0f, 0f, 1f)
    val EmphasizedEasing = CubicBezierEasing(0.2f, 0.8f, 0.2f, 1.15f)

    const val DUR_HOVER_OR_PRESS = 140
    const val DUR_TV_FOCUS = 160
    const val DUR_POPOVER_ENTER = 180
    const val DUR_POPOVER_EXIT = 140
    const val DUR_PROGRESS = 400
    const val DUR_REDUCED_FADE = 100

    // 特色动效精确时间轴（SSOT）
    const val TICKET_ENTER_MS = 180
    const val TICKET_HOLD_MS = 1400
    const val TICKET_EXIT_MS = 160

    const val HUD_ENTER_MS = 160
    const val HUD_HOLD_MS = 2600
    const val HUD_EXIT_MS = 180

    const val DINO_DELAY_MS = 300
    const val DINO_ENTER_MS = 160
    const val DINO_EXIT_MS = 120
}
```

**减弱动效双联动判定**：
- `isReducedMotion = (setting == "on") || (setting == "system" && systemAnimatorScale == 0f)`，实时观察 `ContentObserver` 监听 `Settings.Global.ANIMATOR_DURATION_SCALE`。
- **降级规则**：① 禁止位移、缩放、回弹与循环动画（骨架扫光切为静态 `group` 底色、`banner` 暂停自动轮播、日历手绘下划线直接全显、待看票根降级为静态 Snackbar）；② TV 焦点卡片禁止 `1.06×` 缩放，改为静态 `3.dp` 高亮描边 + `accentSoft` 内光；③ 像素恐龙仅绘制单帧静态画布；④ 滚动弹幕自动降速至 `0.6×`。

### 1.5 海报动态取色氛围算法与 4.5:1 对比度保底遮罩

Android 端使用 Coil 3 加载图片，在 `Dispatchers.Default` 对解码后的 `Bitmap` 执行与桌面端等价的轻量确定性取色算法，并以 `itemId + imageTag` 为键写入内存 `LruCache<String, HeroPalette>(500)`：

1. **取色步骤**：
   - 将图片缩放到 `48×48` 软件 `Bitmap`（`Bitmap.Config.ARGB_8888`）；
   - 遍历像素，跳过 `alpha < 128`，转换至 HSL 空间，排除极暗（`L < 0.08f`）与极亮（`L > 0.92f`）像素；
   - 按 **12 色相桶（每 `30°` 一桶）× 3 饱和度档（`0.15–0.40 / 0.40–0.70 / 0.70–1.00`）** 统计；
   - 选取 `pixelCount * (0.4f + saturation * 0.6f)` 得分最高的桶，计算桶内平均 RGB 作为 `ambientColor`；
   - 采样失败或无图时回退：`ambientColor = colors.accent`，`ambientAlpha = 0.10f`（正常上限严格为 **`0.22f`**）。
2. **4.5:1 对比度保底遮罩（WCAG 2.1）**：
   - 同步计算文字落位区（Mobile 竖屏：底 `45%` 全宽；Tablet / TV：左 `60%` × 底 `45%`）的平均相对亮度 `luminanceBL`；
   - 按以下 3 档阶梯测试将 `luminanceBL` 与页面色遮罩 `veil` 混合后的合成背景亮度 `L_bg`，计算与 `colors.text` 的对比度 `CR = (max(L_fg, L_bg) + 0.05) / (min(L_fg, L_bg) + 0.05)`：
     - `veil = 0.70f`：若 `CR >= 4.5` 即采用；
     - 否则尝试 `veil = 0.80f` → `0.90f`；
     - 若 `0.90f` 仍不足 `4.5:1`（如极亮雪地剧照配浅色/深色极值），在文字容器后自动叠加 `colors.page.copy(alpha = 0.45f)` 圆角 `20.dp` 内边距 `16.dp` 的保底衬底。
3. **Hero 5 层 Compose `Box` 绘制栈（自底向上）**：
   - `L0`：实色底 `colors.page`
   - `L1`：全出血 `AsyncImage`（`ContentScale.Crop`，对齐 `BiasAlignment(0f, -0.5f)` 偏向顶部 `25%` 防切头；无 Backdrop 时降级 `Primary` 封面 + 缩放 `1.15f` + `0.35f` 暗化遮罩；淡入 `240ms`）
   - `L2`：页面色纵向渐变 `Brush.verticalGradient(0f to Transparent, 0.45f to page.copy(0.40f), 0.78f to page.copy(0.88f), 1f to page)`
   - `L3`：文字区侧向/底部遮罩（Tablet/TV 左侧水平渐变 `page.copy(veil)` → `Transparent` 至 `62%` 宽；Compact 竖屏并入底部强渐变）
   - `L4`：局部氛围径向光 `Brush.radialGradient(ambientColor.copy(alpha = 0.22f) to Transparent)`，中心位于 `(18% W, 85% H)`，向下自然溢出 `96.dp` 后渐隐融入页面底
   - `L5`：Hero 文字与操作内容

---

## 2. Android Mobile（`mobile` 风味，手机 + 平板）信息架构与页面设计

### 2.1 自适应导航框架（`WindowWidthSizeClass`）

严格依据 Material 3 `WindowSizeClass` 划分 3 档形态，同时适配全面屏手势（`enableEdgeToEdge()`）：

```text
Compact (< 600.dp，手机竖屏)               Medium (600–839.dp)            Expanded (>= 840.dp，平板横屏)
┌───────────────────────────┐            ┌────┬──────────────────────┐  ┌──────────┬──────────────────────┐
│[32 Ava] 默认首页▾  [🔍][⋯]│ 56dp+状态栏│[36]│ 首页▾       [🔍][编辑]│  │[32] 默认▾│ 默认首页▾   [🔍][编辑]│
├───────────────────────────┤            ├────┤                      │  ├──────────┤                      │
│                           │            │┃🏠 │                      │  │┃🏠 首页  │                      │
│       主内容垂直滚动       │            │ 🧭 │     主内容滚动区      │  │ 🧭 发现  │      主内容滚动区     │
│      (页边距 16.dp)       │            │ 🎬 │    (页边距 24.dp)     │  │ 🔍 搜索  │     (页边距 28.dp)    │
│                           │            │ 🗂 │                      │  │ 追剧     │                      │
│                           │            │ 👤 │                      │  │ 🎬 在看  │                      │
├───────────────────────────┤            ├────┤                      │  │ 📅 日历… │                      │
│ 🏠   🧭   🎬   🗂   👤    │ 64dp+导航栏│ ⚙  │                      │  │ 🗂 资源库│                      │
│ 首页 发现 追剧 资源库 我的 │            └────┴──────────────────────┘  │ ⚙  设置  │                      │
└───────────────────────────┘            Rail 72.dp                     └──────────┴──────────────────────┘
                                                                        Drawer 240.dp (可折叠至 72.dp)
```

| 尺寸分级 | 导航结构 | 观影环境切换入口 | 追剧 6 子页承载 | 搜索与「前往」入口 |
|---|---|---|---|---|
| **Compact** (`< 600.dp`) | 实色 `NavigationBar`（高 `64.dp` + `navigationBarsPadding()`，顶 `1.dp` `line`；选中胶囊 `56×32.dp` `accentSoft`）：5 项固定 `首页 / 发现 / 追剧 / 资源库 / 我的` | 顶栏左上角 **`32×32.dp` `EnvironmentAvatar`**（点击热区 `48×48.dp`），弹出 `EnvironmentBottomSheet` | 「追剧」页顶栏下方内嵌可横向滑动 `ScrollableTabRow`（`在看 / 日历 / 待看 / 收藏 / 订阅[条件] / 下载[条件]`），并保留隐藏项直达菜单 | 顶栏右侧固定「搜索」图标按钮 + 「前往/快捷」按钮（弹 `QuickJumpBottomSheet`，等价桌面 `Ctrl+K`，列出全部含隐藏页面与快捷播放） |
| **Medium** (`600–839.dp`) | 左侧 `NavigationRail`（宽 `72.dp`，实色 `surface`，右 `1.dp` `line`，选中左缘 `3×18.dp` `accent` 条）：`首页 / 发现 / 搜索 / 追剧 / 资源库 / 我的` + 底部 `设置` | Rail 顶部 **`36×36.dp` `EnvironmentAvatar`**，点击弹出锚定 Popover | 同上，或长按「追剧」快捷切换子页 | Rail 内独立「搜索」入口 + 顶栏「前往」入口 |
| **Expanded** (`>= 840.dp`) | 左侧可折叠侧栏（展开 `240.dp` / 收起 `72.dp`，过渡 `160ms`），完整对齐桌面 3 分组（主导航 / 追剧 6 项含条件自动隐藏与顺序保真 / 管理 + 底部主题/语言/设置） | 侧栏顶部头像+环境名行，点击弹出 `272.dp` `EnvironmentPopover` | 侧栏直接展开 6 子页（支持隐藏项顺序保留算法） | 侧栏独立「搜索」入口 + 顶栏「前往」与外接键盘 `Ctrl+K` |

**全局触控与手势规范**：
- 所有按钮与导航图标最小触控命中区 **`48×48.dp`**；列表行最小高度 **`52.dp`**。
- 顶部应用栏支持 `TopAppBarDefaults.enterAlwaysScrollBehavior()`（首页/发现/追剧）或固定透明叠层（影视详情页）。
- **观影环境切换 Sheet / Dialog**：完整提供 24 套原创 `EnvironmentAvatar`（`6×4` 网格，每格 `44×44.dp`，选 `avatar-19..24` 支持 1–2 字印章覆写）、系统 Photo Picker 选图（经 Rust `environment_pick_custom_avatar` 校验栅格图 ≤ 2 MiB、拒 SVG，以 `rex-img://localhost/avatar/<envId>` 加载）、多首页切换与编辑/管理/导入入口。

### 2.2 全部 13 种 `BoardWidgetStyle` 自适应规格与首页编辑器

所有画板区块外层共用 `MobileBoardSectionShell`：垂直间距 Compact `24.dp` / Tablet `32.dp`，区块头高 `32.dp`（左 `section` 标题 + 右「查看全部 ›」触控热区 `48×32.dp`）；横向轨道均采用 `LazyRow` + `rememberSnapFlingBehavior`，页边距内缩为 `contentPadding = PaddingValues(horizontal = pageHorizontal)` 以支持卡片滑到屏幕边缘无硬切。长按卡片或点击卡片右上 `⋯` 弹出 `ModalBottomSheet` 上下文菜单（替代桌面右键菜单）。

| # | `BoardWidgetStyle` | 手机竖屏（Compact `<600.dp`） | 手机横屏 / 竖屏平板（Medium `600–839.dp`） | 平板横屏（Expanded `>=840.dp`） | 构成与核心交互 |
|---|---|---|---|---|---|
| 1 | **`banner`** | `HorizontalPager`，全宽扣除 `32.dp` 页边距，比例 **`16:9`**（最小 `186.dp`），圆角 `14.dp`；仅留标题（`20.sp`）、年份/评分与「查看详情」按钮，隐藏简介 | 比例 **`2.2:1`**（高 `240–300.dp`），圆角 `18.dp`，左文右景显示 2 行简介 | 比例 **`2.8:1`**（高 `280–380.dp`），圆角 `20.dp`，同桌面完整图文分区 | `variant`: `single / carousel`（最多 6 帧）；底右圆点指示；自动轮播 `6500ms`，手指按下拖动或减弱动效暂停 |
| 2 | **`stack`** | `LazyRow` 单卡宽 **`208.dp`**（内部 `2×2 / 3×2` 缩略 `2:3` 海报，`4×4` 自动降至 `3×3`），外框 `surface + line` 圆角 `14.dp` 内距 `10.dp` | 2–3 列自适应网格或横轨，单卡 `minmax(220.dp, 1fr)`，完整支持 `2×1 / 2×2 / 3×2 / 4×4` | 3–4 列网格，单卡 `minmax(240.dp, 1fr)` | 顶部微缩海报格（圆角 `6.dp` 间距 `4.dp`），底行左 `14.sp` 标题 + 右条目数胶囊（`tnum`）；整卡点进整组列表 |
| 3 | **`stackEditorial`** | 单列全宽或横轨（卡宽 `88%` 屏宽），面板比例 **`16:10`**，左右分栏 `1.2fr : 1fr`，间距 `6.dp` | 2 列网格，单卡 **`2:1`**（高 `>= 196.dp`），左右 `1.35fr : 1fr` | 自适应 `minmax(360.dp, 1fr)`，单卡 **`2:1`** | 左主图跨 2 行 + 底部渐变片名；右上下两辅图；**三图独立点击进对应作品详情**，底/顶专题标题进整组集合 |
| 4 | **`posterCollage`** | 严格降级 **`3×3`**（3 列，最多 **9 张**，`gap = 8.dp`），每格纯净 `2:3` 海报圆角 `10.dp` | **`4×4`**（或 `4×2`），`gap = 10.dp`，最多 16 张，圆角 `12.dp` | **`4×4`**（或 `4×2`），`gap = 12.dp`，圆角 `14.dp` | 图内底部轻渐变浮现单行片名 + 评分；区块头固定保留「查看全部 ›」进入全量网格 |
| 5 | **`cover`** | `LazyRow`：`portrait (2:3)` 宽 **`136.dp`**；`wide (16:9)` 宽 **`76%` 屏宽**（约 `260.dp`，右侧露下一卡） | `portrait` `156.dp`；`wide` `264.dp` | `portrait` `168.dp`；`wide` `280.dp` | 纯净封面圆角 `14.dp` + `1.dp` `line`；**图外下方** 2 行（标题 + 来源名），按压仅涟漪与边框明度变化，不缩放 |
| 6 | **`list`** | 横向分页列（`HorizontalPager` 或 `LazyRow` 每列含 **3 条** 垂直排行，列宽 `84%` 屏宽），避免竖屏拉太长 | 2 列 × 3–4 行网格，列距 `16.dp` | `3×3` 或 `4×4` 网格，列距 `20.dp` | 每条高 `72.dp`：`26.dp` 名次（Top 3 着 `accent`）+ `44×66.dp` 圆角 `6.dp` 海报 + 片名与 `★评分 · 年份 · 类型`（`tnum`） |
| 7 | **`listCompact`** | 单列 `.rex-card` 分割线容器，每行固定高 **`56.dp`**，隐藏同行年份，仅留名次 + 片名 + 右端评分 | 单列或双列（`variant: 1col/2col`），行高 **`56.dp`**，显示同行弱化年份 | 1 列或 2 列，行高 **`56.dp`**，右端评分 + 详情箭头 | 紧凑高效榜单，点击整行进详情 |
| 8 | **`posterWall`** | **两排横向按列滚动**（`LazyHorizontalGrid(rows = Fixed(2))`），单张海报 **`116×174.dp`**（总行高约 `448.dp`），间距 `12.dp` | 两排横滚，单张 **`132×198.dp`**，间距 `14.dp` | 两排横滚，单张 **`142×213.dp`**（与桌面一致），间距 `16.dp` | 标题（单行）+ 年份/评分在图下；平滑横向 fling |
| 9 | **`backdropFeature`** | `LazyRow` 单卡宽 **`84%` 屏宽**（`<= 360.dp`），顶部 `16:9` 图 + 图下标题/评分 + **1 行** 摘要 | 单卡宽 **`min(66%, 480.dp)`**，2 行摘要 | 单卡宽 **`min(62%, 560.dp)`**，2 行摘要 | 剧照圆角 `14.dp`，图下间距 `10.dp` |
| 10 | **`fullWidthBackdrop`** | `LazyRow` 单卡宽 **`78%` 屏宽**（露下一卡），`16:9` 剧照，间距 `12.dp` | 单卡宽约 **`44%` 屏宽**（同屏 ~2.2 张），间距 `14.dp` | 单卡宽约 **`31%` 屏宽**（同屏 ~3 张，最小 `260.dp`），间距 `16.dp` | 右下可选时长/集数角标（`mediaScrim`），图下片名 + 副行 |
| 11 | **`fullWidthPoster`** | `LazyRow` 单排 `2:3` 海报，`standard` **`118×177.dp`** / `large` **`136×204.dp`**，间距 `12.dp` | `standard` `136×204.dp` / `large` `156×234.dp` | `standard` `148×222.dp` / `large` `172×258.dp` | 图下片名 + 年份/评分 + 多源混合时显示来源短标签 |
| 12 | **`fullWidthWatchProgress`** | `LazyRow` `16:9` 续播卡 **`220×124.dp`**，间距 `12.dp` | `232×130.dp`，间距 `14.dp` | **`240×135.dp`**，间距 `16.dp` | 左下剩余时长（`tnum`）、贴底 `4.dp` 进度条、居中半透明播放标、右上 `⋯` 按钮；**点图直接续播、点标题进详情、点 `⋯` 或长按可「从继续观看中隐藏 + 撤销」**；无数据时自动整块隐藏 |
| 13 | **`personRail`** | `LazyRow` 单卡宽 `84.dp`，圆形头像 **`72×72.dp`**，间距 `12.dp` | 单卡宽 `96.dp`，头像 `80.dp` | 单卡宽 `104.dp`，头像 **`88×88.dp`** | 无图回退双色剪影 + 首字；下方居中姓名 + 代表作/身份；点击进 `PersonDetailScreen` |

**区块 5 态兜底**：首次加载（对应样式骨架屏，延迟 `150ms` 淡入）、单区块加载失败（高 `112.dp` 实色容错卡 + 重试，绝不阻断同页其他区块）、模块缺失/停用（`warning` 引导卡 + 去启用/移除）、空列表（浏览态按属性隐藏或 `84.dp` 空条，编辑态恒可见）、离线缓存（标题旁 `SpecBadge(warning)`「缓存」）。

**移动端首页编辑器**：
- **入口**：顶栏「编辑」按钮（首页锁定显示 `LockIcon` 提示解锁；订阅首页点击先弹确认 Dialog「转为可编辑后将停止接收原订阅自动更新」）。
- **草稿隔离顶栏（高 `56.dp`，吸顶 `surface + bottom border accent 40%`）**：左「编辑「{名}」」+ 未保存蓝点；右 `+ 添加`、`恢复`、`取消`（有改动弹确认）、`完成`（原子写回 `rex-core`）。
- **区块编辑外壳**：虚线边框 + 顶部工具条（长按/拖柄 `DragHandle` 上下换序 + 无障碍 `↑`/`↓` 按钮 + 内联标题 + 「样式」按钮 + 显隐 `Switch` + `⋯` 更多菜单含「配置数据源」「复制到其他首页…」「删除」）。
- **样式选择器（`StylePickerBottomSheet`）**：3 列网格展示全部 13 种样式原创线稿示意图 + 底部动态 `variant` 胶囊组；切换时同步更新草稿并在收起/半展开态即时预览真实渲染效果。
- **添加区块与配置管理**：三 Tab Sheet（`Drivemby 媒体库` / `RexScript 模块[含 ParamItemDto + belongTo 条件表单]` / `已保存筛选`）；配置管理支持重排首页、新建、锁定、通过 Android SAF 导出/导入 `.rex-home.json`（缺失模块列 warning 清单允许带占位导入）。

### 2.3 发现 / 模块浏览 / 统一搜索与 AI 搜索

1. **发现页（`DiscoverScreen`）**：
   - 顶部横向可滚 `FilterChip` 分类条（`精选 / 电影 / 剧集 / 动漫 / 趋势榜单 / AI 发现`）+ 顶栏「模块浏览」「刷新」按钮；
   - 内容流：趋势精选横幅 → 官方与已安装模块横轨（宽 `252.dp` 卡片：图标、名称、版本、能力徽标、状态）→ 按能力聚合发现频道轨（每轨右上附「+ 添加到首页」快捷键）；
   - 未配置 TMDB Key 时顶部插入 `InlineBanner(info)` 引导直达「设置 → 模块」。
2. **模块浏览（`ModuleBrowserScreen`）与模块详情（`ModuleDetailScreen`）**：
   - 顶部搜索框 + 来源 `SegmentedControl`（`全部 / 官方内置 / 远程源 / 本地脚本`）+ 能力筛选 `FilterChip` 行 + 右上「+ 导入模块」；
   - 模块卡片网格：Compact 1 列 / Medium 2 列 / Expanded 3 列（`40.dp` 图标、名称、版本、启用状态胶囊、2 行描述、作者、能力胶囊与入口计数）；
   - 模块详情页：`56.dp` 图标、名称、元信息、操作条（启停 `Switch` / 全局参数 / 更新 / 回滚 / 卸载）、全局参数摘要卡（保留 `belongTo` 依赖与敏感项掩码）、三分组入口函数卡（列表/搜索/功能能力），列表入口提供 **「添加到首页」**（弹出目标首页+参数+样式选择 Sheet）与 **「预览数据」**。
3. **统一搜索与自然语言 AI 搜索（`SearchScreen`）**：
   - **头部**：模式切换 `SegmentedControl`（`标准搜索` | `✦ AI 搜索`）+ 搜索输入框（高 `44.dp`，平板宽 `min(100%, 640.dp)`，圆角 `12.dp`，配置 `KeyboardOptions(imeAction = ImeAction.Search)`，IME 组合态不提前提交，一键清除按钮）+ 控制行（`来源：全部 (N) ▾` / `筛选 (N)` / `保存为首页模块`）。
   - **空查询态**：搜索历史流式胶囊（最多 20 条，点 `×` 删单条，清空附 4s 撤销 Snackbar）→ 最近打开横轨（`96×144.dp` 小海报或 `56.dp` 人物圆像）→ 热门与趋势（`本日 / 本周` 分段切换）。
   - **多来源选择与竞态取消**：点击「来源」弹出 3 分组多选 BottomSheet（`内置来源` / `媒体库` / `RexScript 脚本`，顶栏「全选 / 取消全选」）；取消全选提交时行内 warning 提示。每次新查询或切换来源/模式立即 `currentSearchJob?.cancel()` 并递增 `queryToken`，丢弃任何过时结果。
   - **高级筛选草稿隔离**：Compact 点击「筛选」弹出 `ModalBottomSheet`（Tablet 可展开为吸顶筛选栏），包含类型/年份/地区/语言/分类/平台/排序/自定义 ID（按来源能力动态启停）；底栏固定 **`重置`** / **`取消`** / **`应用`**，改动仅写入 `draftFilters`；有活跃筛选时支持「保存为首页模块」。
   - **AI 搜索模式（`rex.nlsearch`）**：
     - 可用态：空查询展示 6 张可点击示例提示词卡片，点击即填入并单次提交（不做自动联想防抖）；查询中展示单行进度条 + 「取消」；结果海报卡下方附 1 行 AI 推荐理由摘要。
     - 不可用/报错降级：未安装或停用 `rex.nlsearch` 时显示引导卡（「前往模块管理启用」+「切回标准搜索」）；请求失败展示 `InlineBanner(warning)` + 「重试」 + 「使用相同关键词执行标准搜索」。

### 2.4 影视详情页（`MediaDetailScreen`）与人物详情页（`PersonDetailScreen`）

```text
Compact 手机竖屏影视详情                                   竖向原创观影凭证票根 (148×220.dp)
┌──────────────────────────────┐                         ┌──────────────────┐
│ [‹]                    [⋯]   │ ← 透明沉浸顶栏 56dp     │ ░░░░░ 氛围色 ░░░░░ │ ← 顶 20% ambient @ 18%
│        Backdrop 16:10        │ ← 全出血 + 5 层渐变取色  │  观影凭证         │ ← 10sp tracking 0.12em
│   ░░░░░ 动态氛围色层 ░░░░░    │                         │ ┌───┐ 沙丘：      │
│  [Logo 或 32sp 粗体片名]      │                         │ │海 │ 第二部      │ ← 44×66dp 迷你海报
│  2024 · PG-13 · 2h46m · 科幻  │                         │ │报 │ 2024 ★8.1   │
│  [TMDB ★8.3] [IMDb ★8.5]     │ ← 多源评分条             ├◖- - - - - - - -◗┤ ← Canvas 半圆缺口+虚线
│  简介两行……………………… 展开     │                         │ ║│║║│║│║║│║║│║   │ ← Canvas 原创条码 96×28dp
│  ┌──────────────────────┬──┐ │                         │ No. 7F3A21       │ ← 10sp mono tnum
│  │ ▶ 继续播放 · 剩58分   │▾ │ │ ← 48dp 全宽主拆分按钮    └──────────────────┘
│  └──────────────────────┴──┘ │
│  [🔖]  [♡]  [✓]  [🔔]  [⏰]  │ ← 5 枚 48dp 触控次按钮
│  ┌ 片源卡 ──────────────────┐ │
│  │ [百] 百度网盘 · Dune…mkv │ │
│  │ [4K][DV][HEVC][Atmos] 切换│
│  └─────────────────────────┘ │
│  剧集            共10集·已看4 │
│  (第1季•) (第2季) (特别篇)    │
│  [128×72 剧照] E03 · 47m     │
└──────────────────────────────┘
```

1. **Hero 与滚动顶栏**：
   - 高度：Compact 竖屏背景图高 `240–280.dp`（约 `16:10`），文字区从图片底部 `65%` 处衔接向下延展，确保图景与信息互不遮挡；Medium/Expanded 平板高 `clamp(300.dp, 43% W, 480.dp)`，图文融合排布，Logo 最大高 Compact `64.dp` / Tablet `112.dp`。
   - 透明顶栏（`statusBarsPadding()` + `56.dp`）含圆形半透明返回键与更多键；通过 `derivedStateOf { listState.firstVisibleItemIndex > 0 || listState.firstVisibleItemScrollOffset > heroThresholdPx }` 触发 `180ms` 过渡切换为实色 `surface` 顶栏 + 底边线 + 淡入片名。
   - 多来源评分条：仅渲染有效分值（`> 0`）的胶囊（高 `26.dp`，圆角 `8.dp`，`tnum`）；无数据整条省略。
   - 简介两行精准展开：使用 `Text(maxLines = if (expanded) Int.MAX_VALUE else 2, onTextLayout = { hasOverflow = it.hasVisualOverflow })`，仅真正溢出时显示「展开 / 收起」。
2. **操作行与原创待看票根弹入动效（`WatchlistTicketOverlay`）**：
   - **主播放拆分按钮**：Compact 全宽（高 `48.dp`，圆角 `12.dp`），Tablet 最小宽 `168.dp`（高 `44.dp`），内嵌底部 `3.dp` 续播进度条；右侧 `44.dp` 下拉区（仅有多源或续播进度时显示）弹出「从头播放 / 选择片源」。完整映射 `idle-play / idle-resume / idle-episode / preparing(超8s可取消) / bindRequired / failed / unaired` 7 态；`link_expired` 自动静默重解一次。
   - **次级操作行**：待看（`bookmark`）、收藏（`heart`，`160ms` `1.0 → 1.18 → 1.0` 脉冲）、已看（剧集弹全部标记确认弹窗并说明将清除续播位置）、订阅（剧集）、剧集提醒（弹 Sheet 配开播/入库提醒）、更多。
   - **原创待看票根（Compose `Popup` + `Animatable` + `Canvas`）**：
     - 乐观切换按钮图标，**仅在写入成功后触发动效**（移出不播票根，仅弹带撤销的 Snackbar）；快速连点按 `requestGen` 丢弃旧动画。
     - 定位：锚定于待看按钮正上方 `12.dp`（Compact 居中偏上避让顶部安全区，左右自动钳位距屏边 `>= 16.dp`）。
     - 精确三段动画（SSOT）：入场 **`180ms`** `EmphasizedEasing`（`translationY: 24.dp→0`, `scale: 0.6→1.0`, `rotationZ: -6f→-2f`, `alpha: 0→1`，枢轴 `TransformOrigin(0.5f, 1f)`）→ 停留 **`1400ms`** 轻微上下浮动 `0 ↔ -2.dp` → 退场 **`160ms`** `StandardEasing`（`translationY: 0→-16.dp`, `scale: 1→0.96`, `alpha: 1→0`）；入场瞬间触发轻触觉反馈；点击票根提前退场。
     - 同步弹出 `Snackbar`「已加入待看」+「撤销」操作（撤销时调用删除接口恢复状态，不反向播放票根）；`LocalRexReducedMotion == true` 时跳过票根直接显示带迷你票根图标的静态 Snackbar。
3. **片源卡、选择层与 SMB 引导**：
   - 片源卡（`.rex-card` 圆角 `14.dp`，内距 `12×16.dp`）：云盘单字徽记 `36.dp` + 来源与文件名中间截断（保留扩展名）+ 纯文本 `SpecBadge`（4K/DV/HDR10+/HEVC/TrueHD 7.1/Atmos/MKV/大小/码率/直链或 SMB 代理）+ 预加载标；多源时点击「切换 (N)」打开 `SourcePickerBottomSheet`（按 Drive 分组，记住该作品首选源）；下方折叠行「媒体技术信息 ▸」展开视频/音频/字幕三组详情。
   - 预检 `shareMissing` / 离线 / 凭据失败 / 路径越权时，片源卡原地替换为对应语气引导卡，提供「绑定共享（打开 SMB 表单 Sheet）」「使用其他片源」「复制 `smb://` 路径」三操作；绑定成功后变绿 `2s` 自动切回常规片源卡。
4. **分季分集与附属区块**：
   - 分季横向 `LazyRow` `FilterChip`（当前播放季带 `6.dp` `accent` 圆点，「特别篇」`index=0` 置末，持久记忆上次选中季）；
   - 分集行：Compact 缩略图 **`128×72.dp`**（Tablet **`176×99.dp`**），底部 `3.dp` 进度条，右上已看勾，整行点击即播，未播出 `0.55f` 禁用，右侧 `⋯` 菜单支持从头播放/标记已看/选源；
   - 下方依次为：演职员横轨（点击进 `PersonDetailScreen`）→ 预告与特辑横轨（`220×124.dp` 16:9，点击直播预告）→ 所属合集条 → 相关推荐 → 相似作品（无数据各自静默省略）。
5. **人物详情页（`PersonDetailScreen`）**：
   - Compact 顶部居中堆叠（`104.dp` 圆形头像 + 姓名 + 身份胶囊 + 出生信息 + 3 行可展开传记）；Tablet 左右两栏（`136.dp` 头像）；
   - 下接「代表作」横轨（最多 8 部）与「参演作品」自适应海报网格（类型 `SegmentedControl` + 职位 `Chip` + 排序 + 计数）。

### 2.5 追剧 6 子页（含播放历史）

| 子页 | 布局与核心交互规格 |
|---|---|
| **在看 (`Watching`)** | 顶栏右上附「播放历史」入口 + 刷新。区块 1「继续观看」：`16:9` 网格（Compact 1 列全宽卡或横屏 2 列，Tablet `minmax(240.dp, 1fr)`），点图一键续播、点标题进详情、右上 `⋯`/长按弹「从继续观看隐藏（乐观移除 + 4s 撤销）」「标记已看（明确提示清除续播位置，无撤销）」。区块 2「下一集」：无进度条带「下一集」徽标，空时整块隐藏。 |
| **日历 (`Calendar`)** | 顶栏切换 `周视图 / 日程列表` + 周步进器（`‹ 日期区间 · 今天 · ›`）+ 来源筛选 Chip。7 日历头条（Compact 横向可滚每格 `52×68.dp`，Tablet 均分 7 列），今日与选中日下方以 Compose `Canvas` + `PathMeasure` 绘制 **原创手绘弧线下划线（`44×8.dp`，`M3,5.8 C12.5,2.4 28.5,1.8 41,4.6`，`2.4.dp` `accent` 描边，`180ms` 绘制动画，减弱动效直接全显）**。下方日程卡高 `84.dp`（`112×63.dp` 剧照 + 剧名/季集/状态胶囊 + 右侧提醒铃铛 `48.dp` 触控开关）。 |
| **待看 (`WatchList`) & 收藏 (`Favorites`)** | 顶部 `SegmentedControl`（`全部 / 电影 / 剧集`）+ 排序下拉 + 计数（`tnum`）；自适应海报墙（Compact 3 列 / Medium 4–5 列 / Expanded 6+ 列，间距 `12/16.dp`）；长按或右上操作按钮即时乐观移除 + Snackbar 4s 撤销，失败回滚并边框闪烁 `600ms` danger 脉冲。 |
| **订阅 (`Subscription`)** | 默认按条件自动隐藏（未启用自建服务且本地订阅数为 0 时隐藏，可在外观设置强制显隐）。顶部自建服务状态卡（或可关闭引导条）+ `全部 / 连载中 / 已完结` 筛选 + 订阅卡片列表（`56×84.dp` 海报、进度摘要、下次播出日、提醒开关与取消订阅撤销）。 |
| **下载 (`Download`)** | 默认按条件自动隐藏。顶栏磁盘占用摘要（`tnum`）+ `进行中 / 已完成` 双 Tab + 任务行（`112×63.dp` 缩略图、进度条、速率与体积 `tnum`、暂停/重试/播放/删缓存）；离线引擎未启用时展示诚实边界空态并引导流式直播与缓存设置。 |
| **播放历史 (`History`)** | 日期吸顶分组时间线（`stickyHeader`），每行 `112×63.dp` 缩略图 + 片名/季集/时间点，支持左滑/菜单删除（4s 延迟撤销）与 4 档范围清空弹窗。 |

### 2.6 资源库、原始文件浏览与「我的」页

1. **资源库页（`LibrariesScreen`）**：
   - 可折叠分组（`Drivemby` / `本机 SMB 共享` / `本地文件夹`），分组头高 `44.dp` 含旋转箭头与计数胶囊；顶栏「调整顺序」进入分组/卡片重排模式、「+ 添加」弹出连接 Drivemby / 添加 SMB / 通过 Android SAF `OpenDocumentTree` 授权本地文件夹。
   - Drivemby 状态卡完整覆盖 8 态（未连接 / 检查中 / 需绑定邮箱 / 开通中 / 添加库 / 同步中 / 已同步 / 失败），有元数据时展示 5 项同步统计指标（文件夹/视频/已识别/待识别/未匹配，`tnum`）；离线有缓存时显示 warning 横幅并保留可浏览能力。
   - 媒体目录页：顶部库切换、分类、搜索、刷新、排序（电影与剧集独立记忆），默认海报墙，合集入栈保留返回状态。
   - SMB 与本地文件夹卡片均提供直通按钮 **「浏览文件」** 进入 `RawFilesScreen`。
2. **原始文件浏览（`RawFilesScreen`）**：
   - 路由仅持有受控 `(rootKind, rootId, relSegments[])`（零绝对路径拼接）。
   - 两行 Sticky 顶栏：行 1 为横向自动滚动末尾的面包屑栏（`44.dp`）+ 复制相对路径；行 2 为 `列表 / 缩略图` 切换 + 排序字段（名称/修改时间/大小）与升降序 + 目录内过滤输入框 + 刷新。
   - 列表视图：行高 **`52.dp`**，文件夹置顶，左侧 `22.dp` 原创文件类型矢量图标（视频着 `accent`），Compact 隐藏修改时间仅留文件名+大小（`tnum`），Tablet 显示完整列；缩略图视图：Compact 2 列 / Tablet `minmax(156.dp, 1fr)`，`16:9` 图标画框 + 右下扩展名胶囊。
   - 点击文件夹压栈；点击可播视频直接通过 Android SMB Loopback Proxy / 本地安全句柄启动播放器；覆盖空目录、搜索无结果、SMB 凭据失效/离线空态。
3. **「我的」页（`MyScreen`）**：
   - 顶部环境与账号概览卡（`64.dp` `EnvironmentAvatar` 带编辑角标 + 环境名 + Drivemby 邮箱/线路/状态胶囊 + PRO 微标 + `切换环境 / 设置` 快捷按钮）；
   - 观影统计宫格（Compact `2×2`，Expanded `4×1`）：在看 / 待看 / 收藏 / 模块与缓存（`28.sp` 粗体 `tnum`，点击直达对应页）；
   - 最近观看（最多 6 条紧凑行 + 「查看全部 ›」进历史）+ 快捷入口宫格。

### 2.7 6 分组 18 设置页与双播放器内核显隐规范

- **自适应外壳**：Compact（`< 600.dp`）先展示 6 分组主列表页，点选进入对应设置子页；Medium/Expanded（`>= 600.dp`）自动切为左栏 `248.dp` + 右栏表单（最大宽 `680.dp` 居中）双栏架构，记忆上次浏览面板。
- **6 分组 18 页面完整映射与 Android 平台适配**：

| 分组 | 包含页面（严格对齐 18 页） | Android Mobile 核心适配说明 |
|---|---|---|
| **首组（无标题）** | 1. Rex PRO · 2. 存储与缓存 · 3. 云端同步与备份（原 iCloud） · 4. Trakt | `存储与缓存` 展示 Android 内部存储/缓存占用分类清理；`云端同步与备份` 诚实说明无 Apple iCloud，提供基于 Android SAF 的 `.json` 配置快照导出/导入（不含凭据）；`Trakt` 凭据走 Android Keystore `SecretStore`。 |
| **播放体验** | 5. **播放** · 6. **音画** · 7. 操控 · 8. AI 字幕 | **`播放` 与 `音画` 新增双播放器内核切换与条件显隐区（见下表）**；`操控` 改为触控手势开关（左亮度/右音量/横滑 seek/双击快进退/长按倍速/双指捏合）+ 默认快进退秒数 + 自动横屏与自动进入画中画（PiP）开关 + 外接蓝牙键盘快捷键。 |
| **使用偏好** | 9. 数据与资源 · 10. 模块 · 11. 外观与交互 | `模块` 支持导入 URL / JSON / SAF 本地 `.js`；`外观与交互` 含浅/深/跟随系统、中/英语言、减弱动画（跟随系统/开/关）、降低透明度、详情 Hero 图源、资源徽标、首页锁定与导航/侧栏显隐配置。 |
| **服务** | 12. 剧集提醒 · 13. 反向代理 · 14. 自建服务订阅 | `剧集提醒` 对接 Android 通知渠道（`POST_NOTIFICATIONS` 权限按需申请）；`反向代理` 与 `自建服务订阅` 全部密码/Token 经 `AndroidKeystoreSecretBridge` 加密存储，界面仅显示 `hasSecret` 与脱敏 `maskedHint`。 |
| **应用** | 15. PRO 与授权 · 16. 反馈与改进 · 17. 重新认识 Rex | 展示本机 `DeviceId` 与本地权益状态、脱敏诊断包导出与 4 步可跳过引导页。 |
| **关于** | 18. 关于 Rex | 版本号、Rust `rex-core` / Media3 / libmpv 版本号（`tnum`）、TMDB 合规免责声明与开源许可。 |

**双播放器内核（`player.engine`）与专属选项显隐规则【核心】**：

在「设置 → 播放体验 → 播放」首张卡片置顶放置 **播放器内核选择器**（`SegmentedControl`：`自动（推荐）` / `Media3` / `libmpv`）：
- 若设备 ABI 未内置 `libmpv.so` 或初始化自检失败，`libmpv` 选项置灰并附 `warning` 说明「当前设备架构不支持 libmpv，已自动使用 Media3」。

| 配置分组 | 设置项 | `auto`（自动） | `media3` | `libmpv` | 显隐与交互策略 |
|---|---|---|---|---|---|
| **双引擎共用** | 起播规格 HUD / 起播加载动画 / 剩余时间 / 从头播放 / 详情与连播预加载 / 缩略图预览 / 5 源片段跳过优先级 / 画面适配 / 首选音轨与主字幕语言 | **显示可用** | **显示可用** | **显示可用** | 两套引擎 100% 一致生效 |
| **Media3 专属**（`音画` 页分区卡片） | 音频直通（IEC61937 TrueHD/DTS-HD/Atmos）、杜比视界硬件直出、自动帧率匹配（AFR, API 30+）、隧道播放（Tunneled Playback） | **显示可用**<br>（标注「Media3 生效」） | **显示可用** | **折叠置灰**<br>（副标「当前已固定 libmpv，此项不生效」） | 避免误导用户以为 libmpv 下开启直通有效；API < 30 自动灰显 AFR |
| **libmpv 专属**（`播放` / `音画` 页分区卡片） | 硬件解码后端（`mediacodec-copy / mediacodec / no`）、解复用缓冲（`32–2048 MB`）、视频渲染后端（`gpu / gpu-next`）、动态色调映射算法、画质增强 GLSL（`CAS / Anime4K`）、副字幕默认语言、保留 ASS 内嵌样式、HDR 字幕峰值亮度 | **显示可用**<br>（标注「libmpv 生效」） | **折叠置灰**<br>（副标「当前已固定 Media3，此项不生效」） | **显示可用** | 当设备无 `libmpv.so` 时整体折叠并提示不可用 |

### 2.8 Mobile 触控播放器（`MobilePlayerScreen`）

#### 1. 屏幕形态、安全区与顶底栏

```text
┌────────────────────────────────────────────────────────────────────────────┐
│ [‹]  沙丘：第二部 · S1E3 [Media3 ▾]          [💬][弹][⏭][⧉ PiP][🔒][⋯]    │ 顶栏 56dp (避让刘海)
│      SMB 代理 · 4K · DV · HEVC                                              │
│                                                                            │
│  ┌──────────────────────┐                       ┌────────────────────┐     │
│  │ [4K][DV][Atmos][M3]  │ ← 左上 HUD            │ ⟳ 缓冲中… · 8.2s   │     │ ← 右上再缓冲
│  │ HEVC 10b · 23.976fps │   (160/2600/180ms)    └────────────────────┘     │
│  └──────────────────────┘                                                  │
│                         ┌────────────────────┐                             │
│                         │  [32×32 像素恐龙]   │  ← 起播 >300ms 才出现       │
│                         │   正在准备播放…     │                             │
│                         └────────────────────┘                             │
│                                                    ┌──────────────────┐    │
│                                                    │ ⏭ 跳过片头 01:30  │    │ ← 右下跳过浮层
│                                                    └──────────────────┘    │
│  00:42:18  ━━━━━━━━━━●▓▓▓▓▓▓▓░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░  -01:23:42   │ 底栏 104dp (行1: 36dp)
│  [⏮] ( ▶ ) [⏭]               [1.25×] [选集] [片源] [字幕²] [音轨] [弹幕] [⛶]│ (行2: 48dp)
└────────────────────────────────────────────────────────────────────────────┘
```

- **全面屏避让**：横屏进入全屏沉浸态，自动隐藏系统状态栏与导航栏；顶栏、底栏、左上 HUD、右上再缓冲胶囊、右下跳过浮层与侧边抽屉均附加 `displayCutoutPadding()`，杜绝被前置摄像头挖孔遮挡。
- **顶栏（`56.dp`）**：返回按钮（`48×48.dp`）+ 片名/季集双行 + **实时内核交互徽标**（`Media3` 或 `libmpv`，高 `24.dp` 圆角 `6.dp` `accentSoft`，点击直达引擎热切换确认/信息面板）+ 右侧操作组（字幕、弹幕、片段编辑、**PiP 画中画**、屏幕锁定[锁屏后全屏仅在轻触时显示左侧 `48.dp` 解锁图标 `2500ms`]、更多菜单[截图/旋转/播放设置]）。
- **底栏（`104.dp`）**：
  - 行 1（`36.dp`）：左侧当前时间（`12.sp tnum`）+ 中央 **6 层增强时间轴**（视觉轨 `4.dp` → 拖动 `6.dp`，触控命中区高 **`32.dp`**；自底向上 L0 底轨 `white 20%` → L1 缓冲段 `white 34%` → L2 5 色可跳片段区间 `0.82f` → L3 已播段 `#9AB5FF` 叠 `2.dp` 片段顶边 → L4 章节切缝/高光圆点 → L5 `14.dp` 白色圆钮拖动放大至 `18.dp` 带 `accent 30%` 光环；上方 `160×90.dp` 缩略图预览卡严格钳位不越界，无图降级纯时间/章节气泡）+ 右侧总时长/剩余时长点击切换按钮。
  - 行 2（`48.dp`）：左传输组（上一集 / `44.dp` 白色实心主播放圆钮 / 下一集）；右控制组（倍速胶囊[长按临时倍速显示 `临时` 角标] / 选集 / 片源 / 字幕[双字幕显示角标 `2`] / 音轨 / 弹幕 / 画面适配或全屏切换；宽度 `< 640.dp` 自动将音轨/弹幕收拢进面板 Tab）。
- **自动隐藏**：播放中空闲 **`3000ms`** 平滑淡出（`150ms`）；暂停、拖动、长按、面板/弹层打开期间常驻。

#### 2. 触控手势完整仲裁状态机

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> EdgePassThrough: 落点在左右24dp或顶底32dp系统边缘区
    Idle --> Pressing: 非边缘区单指按下
    Idle --> PinchZoom: 双指同时按下 (缩放切换 fit/fill)
    Pressing --> LongPressBoost: 按住 >= 320ms 且位移 <= 12dp && 播放中
    Pressing --> HorizontalScrub: |dx| > 16dp 且 |dx| > |dy| * 1.2
    Pressing --> VerticalBrightness: |dy| > 16dp 且落点 x < 50% 屏宽
    Pressing --> VerticalVolume: |dy| > 16dp 且落点 x >= 50% 屏宽
    Pressing --> TapArbitration: 抬起 (<320ms, 位移<=12dp)
    TapArbitration --> SingleTapToggle: 200ms 内无第二次点击 (切控条显隐)
    TapArbitration --> DoubleTapAction: 200ms 内二次点击 (左退/中暂/右进)
    LongPressBoost --> Idle: 抬起或取消 → 原子恢复持久倍速
    HorizontalScrub --> Idle: 抬起提交单次 Seek / 取消不提交
    VerticalBrightness --> Idle: 抬起隐藏回显 (800ms)
    VerticalVolume --> Idle: 抬起隐藏回显 (800ms)
```

| 手势动作 | 触发区域与阈值 | 视觉回显与运行时行为 |
|---|---|---|
| **左侧上下滑动** | 屏幕左半 `24.dp ~ 50%`，纵向位移 `> 16.dp` | 调节当前 Activity 窗口亮度（`0.01f..1.0f`），顶部居中弹出亮度胶囊 + 进度条 + 百分比 `tnum` |
| **右侧上下滑动** | 屏幕右半 `50% ~ W-24.dp`，纵向位移 `> 16.dp` | 调节系统媒体音量（`AudioManager.STREAM_MUSIC`），顶部居中弹出音量胶囊 + 进度条 + 百分比 `tnum` |
| **水平滑动 Scrub** | 全非边缘区，水平位移 `> 16.dp` 且轴锁 | 按屏宽灵敏度映射时间偏移（整屏约 `120s` 精细滑动），居中偏上展示 `160×90.dp` 缩略图（无图退化为纯文本卡）+ 目标时间与相对增量（如 `+00:25 · 00:42:43`），**松手才提交单次 `seek`**，手势中断取消不提交 |
| **左 / 中 / 右双击** | 左 `35%` / 中 `30%` / 右 `35%`（间隔 `<= 200ms`） | 左双击快退 `-seekBackwardSecs`（默认 `10s`，连续点击累加并半透明弧光波纹）；右双击快进 `+seekForwardSecs`（默认 `15s`，连击累加）；中双击切换播放/暂停 |
| **长按临时加速** | 非边缘区按住 `>= 320ms`（播放中生效） | 轻触觉震动，即时切至 `controls.longPressRate`（默认 `2.0×`），顶部居中常驻 `FastForwardPulseIcon + 2.0× 加速中` 胶囊，底栏倍速胶囊显 `临时` 徽标；松开/中断原子恢复原持久倍速 |
| **双指捏合** | 双指张合比例变化 `> 12%` | 外张切 `fill`（填满裁剪），内捏切 `fit`（适应比例），顶部回显当前画面模式 |

#### 3. 特色视觉模块（HUD / 像素恐龙 / 弹幕 / 跳过 / 7 大面板与引擎热切 / PiP）

1. **起播规格 HUD**：定位左上安全区（`start = 16.dp + cutout, top = 12.dp`），宽 `240–320.dp`，Tier 2 `0.88` 底色圆角 `14.dp`。首行按顺序渲染分辨率/动态范围/音频徽标 + 当前引擎短标（`Media3` / `libmpv`）；次行 `12.sp tnum` 渲染编码/位深/帧率/码率/声道/硬件解码。同一 `generation` 至多自动触发 1 次（`160ms` 淡入 / `2600ms` 停留 / `180ms` 淡出），Seek 不重触。
2. **原创 32×32 像素恐龙起播加载 Canvas**：
   - 使用与 [phase5-ui-ux-design-spec.md §5.1](file:///C:/Users/zewen/repos/rex-windows/docs/design/phase5-ui-ux-design-spec.md#L429-L488) 完全一致的 100% 原创 32×32 像素矩阵与 10 色调色板（`O #1E2B4A / B #7DA2FF / L #B8CEFF / S #5376D6 / C #3E5EC0 / U #E4ECFF / E #FFFFFF / K #0E1629 / A #F5B942`）；
   - Compose `Canvas` 尺寸 `160×108.dp`，恐龙主体占 `96×96.dp`（每逻辑像素 `3.dp × 3.dp`，直接 `drawRect` 整数对齐像素，严禁双线性插值模糊）；
   - 4 层合成（3 种氛围微场景 `cinema / night / rain` + 躯干呼吸 2 帧 `420ms` + 步态 4 帧 `160ms` + 眨眼 `2400–4200ms` 随机触发 `140ms`）；
   - 严格延迟 **`300ms`** 后 `160ms` 淡入，首帧 `120ms` 淡出；关闭动画降级为简洁旋圈；减弱动效渲染单帧静态恐龙停止循环；首帧后中途缓冲绝不弹出恐龙，仅右上角显示轻量再缓冲胶囊（`缓冲中… · Xs`）。
3. **高帧率弹幕 Compose Canvas**：
   - 独立覆盖层 `Canvas`（不拦截点击，位于视频之上、控条之下），顶部安全距 `14.dp`，底部避让 `22%` 屏高（至少 `96.dp`）给字幕与底栏；
   - `withFrameNanos` 驱动，基础字号 `clamp(stageHeightDp * 0.042f, 15f, 22f).sp`，`lineSpacing 1.1–1.6×`，先描边后填充；
   - 复用防追尾轨道碰撞算法、顶/底固定槽位（`4.0s`）、关键词/安全正则过滤、倍速联动、`paused/pausedForCache` 立即冻结并停止帧回调、Seek 跳变 `> 1.2s` 立即清屏并二分重置游标、减弱动效自动 `0.6×` 降速。
4. **片段跳过浮层（5 源聚合）**：
   - 定位右下安全区（底栏显 `bottom = 112.dp` / 底栏隐 `bottom = 24.dp`，抽屉展开时自动左移避让）；
   - 三形态完全对齐：① 手动胶囊（高 `40.dp` 全圆角，`跳过片头 · 01:30`）；② 自动 `before` 3s 倒计时（高 `44.dp` 圆角 `12.dp`，贴底 `2.dp` 递减进度条 + 「立即」「取消」）；③ 自动 `after` 跳后 4s 轻提示（高 `40.dp` + 「撤销跳回」）。按 `(generation, mediaId, segmentId)` 严格去重。
5. **7 大播放面板 + 片段编辑器 + 实时引擎热切换**：
   - **自适应容器**：横屏宽度 `>= 600.dp` 采用 **右侧停驻 `340.dp` 面板**（Tier 3 `0.90` 影院暗色，`180ms` 滑入，顶底栏自动右缩避让）；竖屏或 `< 600.dp` 采用 **底部 `ModalBottomSheet`**（高 `58%` 屏高，顶圆角 `20.dp`）。
   - **Tab 列表**：`片源` / `选集`（仅剧集显示） / `音轨`（含 `±5.0s` `0.05s` 步进延迟） / `字幕`（含主副双槽、`±10.0s` 延迟、本地 SAF 导入、RexScript 在线搜字幕、AI 字幕状态、外观样式 8 项） / `弹幕`（开关、RexScript 搜索绑定、本地导入、排版、关键词过滤） / `倍速与画面`（7 档预设 + 长按倍速 + 4 种原创画幅示意卡） / `信息与调校`（15 项实时技术明细 + 能力门控画质调校）+ 独立入口 `片段编辑`（实时打点开始/结束、5 类型胶囊、全部片段管理）。
   - **双作用域保护**：每个分区明确标示 `本次播放` / `持久默认` 胶囊；调整本次参数且偏离全局默认时，底部自动滑出 `48.dp` `SaveAsDefaultBar`（`已仅应用于本次播放` + `恢复默认` + `保存为默认`）。
   - **引擎实时热切换入口（三处直达）**：① 顶栏内核胶囊点击；②「信息与调校」面板首张高亮卡片；③ 「字幕」面板当 Media3 下用户选择副字幕或检测到高级 ASS 特效轨时的引导横幅。
     - 切换卡片清晰列出当前内核与目标内核的能力标签对比；点击切换后记录 `positionSec / paused / rate / audioLang / subLang`，显示轻量切换提示，按顺序释放旧 Surface → 挂载新 Surface → 恢复进度与轨道；若目标引擎加载失败，自动无损切回原引擎并顶部弹 `InlineBanner(warning)` 说明原因。
   - **双图形字幕冲突提示**：在 `libmpv` 引擎下同时选择两路位图图形字幕（PGS / VobSub / DVB）时，在主/副槽位卡下方强制显示 `InlineBanner(warning)`（「主副字幕均为图形字幕，无法自由排版，画面可能互相覆盖重叠」+ 一键「关闭副字幕」按钮）。
6. **画中画（PiP）**：
   - API 26+ 支持顶栏 `PiP` 按钮主动进入；API 31+ 当播放中且开启「返回桌面自动小窗」时通过 `PictureInPictureParams.Builder().setAutoEnterEnabled(true).setSeamlessResizeEnabled(true)` 无缝收缩。
   - `isInPictureInPictureMode == true` 时隐藏一切 OSD 控条、HUD、跳过浮层、抽屉与弹幕，仅留满帧视频面；注册 3 枚系统 `RemoteAction` 按钮（快退 `10s` / 播放暂停 / 快进 `15s`），并同步更新 `MediaSession` 状态与锁屏控制。

---

## 3. Android TV（`tv` 风味，10-foot 遥控器优先）信息架构与页面设计

基于 `androidx.tv:tv-material`（`1.0.0+`）与 `androidx.compose.foundation` 现代焦点原语（`Modifier.focusRestorer()`、`LocalBringIntoViewSpec`），全程保证 **零触控依赖、100% D-Pad 遥控器闭环、绝不丢焦点、绝不陷入滚动死循环**。

### 3.1 10-foot 过扫描安全区与画布几何

以标准 TV 逻辑画布 **`960 × 540.dp`**（对应 1080p `@xhdpi` / 4K `@420–640dpi` 等效映射）为基准：

```text
┌─────────────────────────────────────────────────────────────────────────┐ 0dp (全出血背景/视频)
│                          ▲ 顶部过扫描安全区 27.dp                         │
│  ┌──────┬─────────────────────────────────────────────────────────┐     │
│  │ 左栏  │                   主内容安全区                            │ 48dp│
│  │ 76dp │              (净宽约 812.dp，净高 486.dp)                  │ 右安│
│  │ (折叠)│  ← 48.dp 左安全区由抽屉内距承担                           │ 全区│
│  │      │                                                         │     │
│  └──────┴─────────────────────────────────────────────────────────┘     │
│                          ▼ 底部过扫描安全区 27.dp                         │
└─────────────────────────────────────────────────────────────────────────┘
```

- **硬性安全边界**：水平安全区 **`48.dp`**（左安全区整合在左侧抽屉与内容起始边距内，右侧距屏缘严格 `48.dp`），垂直安全区 **`27.dp`**（顶/底距屏缘严格 `27.dp`）。
- **防聚焦描边裁切铁律**：所有横向轨道 `LazyRow` 必须在上下预留 **`14.dp`** 的 `contentPadding(vertical = 14.dp)` 且关闭多余硬裁剪，防止卡片放大 `1.06×` + `2.5.dp` 描边 + `12.dp` 阴影在轨道顶部/底部被切平。
- **视口居中聚焦（Pivot Scroll）**：为垂直主 `LazyColumn` 配置自定义 `BringIntoViewSpec`，将当前聚焦行平滑对齐至屏幕垂直 **`30%–35%`** 黄金视觉线（而非贴着底边出现），浏览上下区块时视域始终开阔。

### 3.2 左侧折叠 / 展开式 `NavigationDrawer`

采用 `androidx.tv.material3.ModalNavigationDrawer`：

- **折叠态（默认，主内容区获焦）**：宽 **`76.dp`**，实色 `surface` (`#1C2434`) + 右 `1.dp` `line`；内容垂直居中排布，左侧留 `18.dp` 缓冲确保过扫描安全：
  - 顶部：`36×36.dp` 原创 `EnvironmentAvatar`（当前观影环境头像）；
  - 主区图标（`22.dp` 矢量图标，项高 `44.dp`，间距 `4.dp`）：`首页`、`发现`、`搜索`、`在看`、`日历`、`待看`、`收藏`、`订阅`（按条件隐藏）、`下载`（按条件隐藏）、`资源库`、`我的`；当前激活项左侧紧贴 `3×20.dp` `accent` 圆角指示条；
  - 底部固定：`设置` 图标。
- **展开态（遥控器按 `DPAD_LEFT` 焦点移入抽屉时触发）**：
  - 宽度在 `180ms StandardEasing` 内平滑展开至 **`248.dp`**，主内容区叠加 `45%` `scrim` 遮罩；
  - 顶部显示环境头像 + 环境名（`18.sp` 粗体）+ 当前首页配置名（`14.sp` `textMuted`），按 OK 弹出「切换观影环境与首页」焦点弹窗；
  - 完整显示分组标题（`13.sp` `textSubtle`）与各项 `18.sp` 名称；
  - 按 `DPAD_CENTER` 切换路由并自动收起抽屉、将焦点交回主内容区首项；按 `DPAD_RIGHT` 或 `BACK` 收起抽屉并**精准还原主内容区离开前的焦点**。

### 3.3 全局 D-Pad 焦点树、焦点视觉规范与返回栈规则

```mermaid
flowchart LR
    Drawer["左侧 NavigationDrawer\n(折叠 76dp / 展开 248dp)"]
    Main["主内容垂直 LazyColumn\n(单轴垂直滚动 + Pivot 32%)"]
    Row0["区块 0 (如 Banner / 横轨)\nModifier.focusRestorer()"]
    Row1["区块 1 (如 继续观看横轨)\nModifier.focusRestorer()"]
    RowN["区块 N (有限 2 行网格 / 横轨)\nModifier.focusRestorer()"]

    Drawer -- "DPAD_RIGHT / OK 选中" --> Main
    Main -- "第 0 列 DPAD_LEFT" --> Drawer
    Main --> Row0
    Main --> Row1
    Main --> RowN
    Row0 -- "DPAD_DOWN" --> Row1
    Row1 -- "DPAD_UP (恢复上次列索引)" --> Row0
    Row1 -- "DPAD_DOWN" --> RowN
```

1. **焦点视觉规范（`RexTvFocusStyle`）**：
   - **标准海报/剧照卡获焦**：
     - 缩放：**`1.06f`**（时长 `160ms StandardEasing`）；超宽横幅/大剧照卡（`banner` / `backdropFeature`）收敛至 **`1.03f`**；按钮与设置行 **`1.04f`**；
     - 描边：**`2.5.dp`** `accent`（`#9AB5FF`），内嵌 `2.dp` 暗色（`#121723`）视觉隔离缝，确保亮白海报边缘依然与亮蓝描边形成清晰双环界限；圆角公式 `outerRadius = innerRadius + 2.dp`（卡片 `14.dp` → 外环 `16.dp`）；
     - 阴影与提亮：`12.dp` 柔和阴影 + 图面轻微提亮 `1.05×` + 标题文字由 `textMuted` 升格为高对比 `text (#F2F5FA)`。
   - **减弱动效降级（`LocalRexReducedMotion == true`）**：
     - 取消所有缩放动画（`scale = 1.0f`），描边增粗至 **`3.dp`** `#9AB5FF` 实线并叠加 `accentSoft` 内光底框，远距客厅识别度零衰减。
2. **焦点记忆与防丢失契约**：
   - 所有水平轨道与网格区块均挂载 `Modifier.focusRestorer()`，垂直切换区块后返回时精准恢复原聚焦列。
   - 轨道首项（`index == 0`）显式配置 `focusProperties { left = drawerFocusRequester }`；轨道末项（`index == lastIndex`）配置 `focusProperties { right = FocusRequester.Cancel }`，杜绝边界连按导致焦点意外逃逸到陌生区域。
   - 页面数据异步到达替换骨架屏时，若当前视图无焦点节点，自动在 `LaunchedEffect` 中请求初始主焦点，保证遥控器任何时候不会「按键无反应」。
3. **返回栈（`BACK` 键）规范**：
   - 弹窗/菜单打开 → 关闭最顶层弹窗并还原触发焦点；
   - 二级页（详情、人物、合集、原始文件、查看全部）→ 出栈并恢复上一页滚动与卡片焦点；
   - 顶层主内容区（非抽屉聚焦）→ 按 `BACK` 平滑收拢焦点至左侧 `NavigationDrawer` 的当前导航项（用户无需一路连按左键回侧栏！）；
   - 焦点已在抽屉且位于非「首页」路由 → 切回「首页」；已在抽屉「首页」 → 底部安全区弹出提示「再按一次返回退出 Rex」（`2000ms` 内二次按 `BACK` 退出）。

### 3.4 13 种 `BoardWidgetStyle` 的 TV 遥控器重排与防死循环方案

**核心防死循环准则**：TV 首页外层是唯一垂直 `LazyColumn`。任何区块内部**严禁**嵌套可独立垂直滚动的多行列表或超过 2 行的垂直网格，保证用户按 `DPAD_DOWN` 最多 1–2 次必然离开当前区块进入下一区块，按 `DPAD_LEFT` 到头必然回到左侧 `NavigationDrawer`。

| # | `BoardWidgetStyle` | TV 10-foot 布局重排与尺寸（安全净宽 `812.dp`） | 焦点流与防死循环规则 |
|---|---|---|---|
| 1 | **`banner`** | 全宽焦点轮播 **`812 × 276.dp`**，圆角 `16.dp`；左文（标题 `32.sp`、元数据 `16.sp`、2 行简介 `18.sp`、主按钮「查看详情」+ 辅按钮「下一推荐」），右全幅剧照渐变 | 焦点在 Banner 内时**自动暂停轮播**；主按钮「查看详情」为首焦，其 `left` 直接指向左侧抽屉（绝不因左切上一帧锁死抽屉出口！），切帧由「下一推荐」按钮或底部独立可聚焦指示器行控制 |
| 2 | **`stack`** | 单排 `LazyRow` 合集卡，单卡 **`224 × 176.dp`**（内部静态 `2×2` 或 `3×2` 缩略图，`4×4` 降级 `3×2` 保证 3 米可读），底行标题 `18.sp` + 条目数 `16.sp tnum` | 整卡为单一焦点单元，按 OK 进入合集页 |
| 3 | **`stackEditorial`** | 单排 `LazyRow` 专题组合，每组占宽 `480.dp` 高 `240.dp`：左侧大主卡（`268×240.dp`）+ 右侧静态上下两辅卡（各 `196×112.dp`，间距 `16.dp`）+ 上方区块标题可进入集合 | 静态 3 节点组合无内部滚动；上辅卡 `up` 离开区块、下辅卡 `down` 离开区块、首组左主卡 `left` 进抽屉 |
| 4 | **`posterCollage`** | **防陷阱重排**：桌面 `4×4` 重排为**单排横轨**或**固定 2 行 × 4 列有限静态网格（最多 8 张，每张 `186×279.dp` 间距 `20.dp`）**，并在第 8 格或区块头提供醒目「查看全部 ›」焦点卡 | 最多按 2 次 `DPAD_DOWN` 离开本区块；绝不铺开 4×4 导致遥控器垂直卡顿 |
| 5 | **`cover`** | 单排 `LazyRow`：`portrait` **`172 × 258.dp`**；`wide` **`312 × 176.dp`**，图外下方 `18.sp` 标题 + `16.sp` 来源 | 获焦缩放 `1.06×` + `2.5.dp` 描边，单轴左右浏览 |
| 6 | **`list`** | **防陷阱重排**：重排为 **固定 2 行横向按列滚动排行轨**（`LazyHorizontalGrid(rows = Fixed(2))`，单卡 **`288 × 104.dp`**）：左 `28.sp` 粗体名次（`tnum`，Top 3 `accent`）+ `60×90.dp` 缩略图 + 右标题/评分/年份 | 行 0 `up` 离开、行 1 `down` 离开、列 0 `left` 回抽屉；避免多列 4×4 垂直迷宫 |
| 7 | **`listCompact`** | **防陷阱重排**：重排为单排 `LazyRow` 紧凑排行卡（单卡 `248 × 84.dp`，左名次 + 中标题 + 右评分）或仅展示 Top 5 的单列（行高 `56.dp`）+ 末尾「查看完整榜单 ›」焦点行 | 严禁超 5 行直出，防止遥控器长按跳过 |
| 8 | **`posterWall`** | 固定 **2 行** `LazyHorizontalGrid`，单张海报 **`152 × 228.dp`** + 下方 `48.dp` 标题/元数据，横纵间距 `20.dp` | 严格绑定行 0 `up` 出、行 1 `down` 出、列 0 `left` 回抽屉，带 `focusRestorer` |
| 9 | **`backdropFeature`** | 单排 `LazyRow` 宽剧照卡，单卡 **`448 × 252.dp`**（16:9）+ 下方 `20.sp` 标题与 2 行简介，获焦 `1.03×` | 单轴左右滑动，同屏显示 1.7 张引导右滑 |
| 10 | **`fullWidthBackdrop`** | 单排 `LazyRow` `16:9` 剧照卡，单卡 **`304 × 171.dp`**，间距 `20.dp`（同屏 ~2.5 张），下方标题 + 元数据 | 单轴左右滑动 |
| 11 | **`fullWidthPoster`** | 单排 `LazyRow` `2:3` 海报卡，`standard` **`160 × 240.dp`** / `large` **`184 × 276.dp`**，间距 `20.dp`（同屏 ~4.5 张） | 单轴左右滑动，主焦点卡片模板 |
| 12 | **`fullWidthWatchProgress`** | 单排 `LazyRow` `16:9` 续播卡，单卡 **`288 × 162.dp`**，贴底 `4.dp` 进度条，左下剩余时长 `16.sp tnum`；无数据自动隐藏 | **单击 OK 直接续播**；**长按 OK (`>= 500ms`) 或按 `MENU` 键** 弹出 TV 焦点操作弹窗（继续播放 / 从头播放 / 查看详情 / 从继续观看中隐藏 + 撤销） |
| 13 | **`personRail`** | 单排 `LazyRow` 人物卡，单卡宽 `136.dp`，圆形头像 **`112 × 112.dp`**，下方居中 `18.sp` 姓名 + `16.sp` 角色/身份 | 点击进入 TV 版人物详情页 |

- **TV 首页轻量化管理**：在顶栏/抽屉提供「切换首页配置」与「管理画板顺序」弹窗（焦点选中区块按 OK 进入移动态，按 `DPAD_UP/DOWN` 调序、按 OK 落地、按 `MENU` 开关显隐/切样式）；支持通过本地/局域网备份恢复复杂配置。

### 3.5 TV 影视详情页（`TvMediaDetailScreen`）

```text
┌─────────────────────────────────────────────────────────────────────────┐
│                    全幅沉浸式 Backdrop 剧照 (100% 铺满)                   │
│  ████████████▓▓▓▓░░░░░░                                                 │
│  ██ [片名 Logo / 44sp 标题]                                              │
│  ██ 2024 · PG-13 · 2小时46分 · 科幻/冒险   [TMDB ★8.3] [IMDb ★8.5]        │
│  ██ 保罗·厄崔迪与弗雷曼人联手，踏上复仇与宿命之路…… (按 OK 查看完整简介)    │
│  ██                                                                     │
│  ██ [ ▶ 继续播放 · 剩58分 ]  [ 切换片源(3) ]  [🔖] [♡] [✓] [🔔] [⋯]     │ ← 初始焦点落主按钮
│  ██ [4K] [DV] [HEVC] [TrueHD 7.1] [Atmos] · 百度网盘 · 62.4 GB · 直链    │
│  ██                                                        ┌──────────┐ │
│  ── 剧集 · 第 1 季 (共 10 集 · 已看 4) ─────────────────── │ 待看票根  │ │ ← 触发时右下浮现
│  (第 1 季•) (第 2 季) (特别篇)                              │ 168×248dp│ │   不遮挡操作行
│  ┌──────────────┐ ┌──────────────┐ ┌──────────────┐        └──────────┘ │
│  │ 272×153 剧照  │ │ 272×153 剧照  │ │ 272×153 剧照  │                    │
│  └──────────────┘ └──────────────┘ └──────────────┘                    │
└─────────────────────────────────────────────────────────────────────────┘
```

- **全出血沉浸背景**：100% 铺满全屏 `Backdrop` + 左侧 `65%` 深蓝渐变遮罩（`#121723` `92% → 58% → 0%`，叠加 4.5:1 自动对比度校验）+ 底部融合渐变 + 海报动态取色氛围（max `0.20f`）。
- **首屏黄金区（高 `400.dp`，扣除安全区）**：左对齐 `560.dp` 文本区，打开页面瞬间自动将初始焦点落在 **「▶ 播放 / 继续播放」** 主按钮（高 `48.dp`，圆角 `10.dp`，获焦 `1.05×` + 强描边）；焦点操作行一字排开：主播放按钮 → 选源按钮（打开居中/右侧 TV 片源选择列表，若 `shareMissing` 优先显示「绑定 SMB 共享」）→ 待看（写入成功时在右侧安全区浮出 `168×248.dp` 原创竖向观影凭证票根 `180/1400/160ms` + 底部安全区 Toast 撤销）→ 收藏 → 已看 → 订阅/更多。
- **向下滚动分区（全部横向 `LazyRow`，禁止竖向长表）**：
  - 分季横轨（`FilterChip`，当前季蓝点）→ 分集横轨（单卡 `272×153.dp` 16:9 剧照 + 底部 `4.dp` 进度条 + 下方 `E03 · 集标题 · 47m`，按 OK 即播，长按 OK/Menu 弹从头播放与标记已看）→ 演职员横轨（`112.dp` 圆像）→ 预告与特辑横轨 → 相关推荐 / 相似作品横轨。

### 3.6 TV 搜索页与 TV 双栏设置页

1. **TV 搜索页（`TvSearchScreen`）**：
   - 顶部栏（安全区内）：`标准搜索 | ✦ AI 搜索` 焦点切换胶囊 + **`52×52.dp` 语音搜索麦克风按钮**（自动为页面初始焦点或紧邻输入框，调用 `RecognizerIntent.ACTION_RECOGNIZE_SPEECH` 实现客厅动口不动手搜索）+ 搜索输入焦点框（高 `52.dp`，按 OK 唤起 TV 软键盘）+ `来源 (N)` / `筛选` 按钮（打开右侧焦点选择抽屉）。
   - 空查询态：左侧 `260.dp` 垂直列展示「搜索历史」（长按 OK 删除单条，顶部「清空」按钮），右侧主区展示「热门趋势海报横轨」或 AI 搜索模式下 **6 张大尺寸示例提示词焦点卡片**（`2×3` 网格，按 OK 一键发起 AI 搜索）。
   - 搜索结果态：按类型拆分为独立横向 `LazyRow`（电影 / 剧集 / 人物，标注来源与 AI 推荐理由），左右浏览丝滑无卡顿。
2. **TV 追剧 / 资源库 / 原始文件**：
   - `在看 / 待看 / 收藏 / 日历 / 订阅 / 下载` 均以安全区顶栏筛选胶囊 + 横向轨或 4–5 列固定网格呈现（日历保留原创手绘下划线与 7 日横向焦点条）；
   - `资源库` 与 `原始文件` 采用高 `56.dp` 大焦点列表行（含面包屑焦点行、排序切换与列表/网格视图），点击视频直播。
3. **TV 双栏设置页（`TvSettingsScreen`）**：
   - 左栏宽 **`280.dp`**（含左安全区 `48.dp`）：6 大分组 + 18 项页面垂直焦点列（项高 `48.dp`，圆角 `10.dp`，右侧 `1.dp` `line`）；
   - 右栏（宽 `min(620.dp, 剩余安全宽)`）：对应页面设置项列表（每行高 `>= 58.dp`，按 OK 切换 `Switch` 或弹出居中焦点单选框），左右键可在两栏间无缝穿梭并由 `focusRestorer` 记住位置。
   - **TV 核心音画与双引擎专属选项（`播放` & `音画` 页）**：
     - **播放器内核**：`自动（TV 推荐 Media3）` / `Media3 (ExoPlayer)` / `libmpv`；
     - **HDR / 杜比视界直出**：`自动直出（推荐）` / `强制 SDR 色调映射`；
     - **音频直通（HDMI eARC/ARC Passthrough）**：`关闭（PCM）` / `自动直通（TrueHD / DTS-HD MA / Atmos / DD+）`（实测设备 `AudioCapabilities` 并显示支持编解码徽标）；
     - **自动帧率匹配（AFR）**：`关闭` / `仅无缝切换` / `总是匹配（23.976 / 24 / 25 / 50 / 60 Hz）`；
     - **隧道播放（Tunneled Playback）**：开启可显著降低 4K 高码率视频音画漂移；
     - 双引擎专属显隐规则与 Mobile §2.7 完全一致。

### 3.7 TV 播放器 OSD（`TvPlayerScreen`）

#### 1. 遥控器全按键完整映射表

| 遥控器按键 (`KeyEvent`) | OSD 隐藏态（纯观影） | OSD 显示态（控条可见） | 右侧 `360.dp` 抽屉打开态 |
|---|---|---|---|
| **`DPAD_CENTER` / `ENTER`** | ① 若右下「跳过片段」可见 → **直接一键跳过（或撤销跳回）**；<br>② 否则切换播放/暂停并唤出 OSD（焦点落底栏主播放钮） | 激活当前获焦控件（时间轴态按 OK 立即提交预览 Seek） | 激活抽屉内获焦项（选音轨/字幕/切换内核/切集等） |
| **`KEYCODE_MEDIA_PLAY_PAUSE`** | 直接切换播放/暂停并唤出 OSD（`3500ms` 自动隐藏） | 直接切换播放/暂停 | 直接切换播放/暂停（不关抽屉） |
| **`DPAD_LEFT` / `DPAD_RIGHT`** | 进入 **零遮挡时间轴预览模式**（仅底部精简时间轴 + 上方 `192×108.dp` 缩略图），单按 `±10s / ±15s`，连按加速至 `±30s / ±60s`，按住平滑拖动，停手 `800ms` 或按 OK 提交 Seek | 焦点在时间轴：步进预览；焦点在按钮行：水平切换焦点按钮 | 在抽屉 Tab 栏切换面板；在滑块项（音频/字幕延迟、弹幕不透明度）微调数值；列表首列按 **`DPAD_LEFT` 关闭抽屉** |
| **`DPAD_UP`** | 唤出左上起播规格 HUD + 顶部快捷栏（返回/片名/内核标） | 焦点上移：底栏按钮 → 时间轴 → 顶栏 | 抽屉列表焦点上移 |
| **`DPAD_DOWN`** | 唤出完整底栏并将焦点直接落在底部面板快捷行（选集/片源/字幕/音轨/弹幕） | 焦点下移：顶栏 → 时间轴 → 底栏按钮 | 抽屉列表焦点下移 |
| **`BACK`** | 若处于自动跳过 3s 倒计时 → 取消跳过；否则触发「再按一次返回退出播放」（`2000ms` 确认提示，防误触） | ① 存在未提交拖动 → 取消拖动回弹；<br>② 否则立即隐藏 OSD 回归纯净播放 | **关闭右侧 `360.dp` 抽屉**，焦点回落底栏对应入口 |
| **`MENU` / `INFO` / `BOOKMARK`** | 一键打开右侧 `360.dp` 焦点抽屉（默认聚焦「信息与调校 / 内核切换」或上次 Tab） | 切换右侧 `360.dp` 抽屉开关 | 关闭右侧抽屉 |
| **`MEDIA_FAST_FORWARD` / `REWIND`** | 立即快进/快退（读设定秒数），顶部安全区回显 `+15s · HH:MM:SS` | 同左 | 忽略或步进 |
| **`MEDIA_NEXT` / `PREVIOUS`** | 切换下一集 / 上一集（无目标集时顶部安全区回显） | 同左 | 同左 |
| **`CAPTIONS`** | 直接打开右侧 `360.dp` 抽屉并定位至「字幕」Tab | 切换至「字幕」Tab | 切换至「字幕」Tab |

#### 2. 零遮挡时间轴预览与右侧 `360.dp` TV 焦点抽屉

```text
TV 零遮挡预览态 (仅按左右键触发)                                  TV 播放器 + 右侧 360.dp 焦点抽屉
┌──────────────────────────────────────────────────────────┐    ┌────────────────────────────────┬───────────────────┐
│  [4K][DV P8.1][Atmos][Media3][23.976Hz]                  │    │                                │ 字幕  [本次播放]   │
│  HEVC 10-bit · 48.2 Mbps · 7.1 · MediaCodec              │    │                                ├───────────────────┤
│                                                          │    │         视频正常播放            │ [源][集][音][字]  │
│               画面 80% 区域完全零遮挡                     │    │      (右侧 360dp 避让)         │ [弹][速][讯][段]  │
│                                                          │    │                                ├───────────────────┤
│               ┌──────────────────┐                       │    │                                │ ▶ 主字幕: 中英ASS │
│               │  [192×108 缩略图] │                       │    │                                │   副字幕: 已关闭   │
│               │  00:18:42 · 片头  │                       │    │                                │ ┌───────────────┐ │
│               └────────┬─────────┘                       │    │                                │ │ℹ Media3不支持 │ │
│  00:18:42  ━━━━━━●▓▓▓▓▓▓▓░░░░░░░░░░░░░░░░░░  -01:47:18   │    │                                │ │双字幕，可热切 │ │
│  (底部 27dp 安全区)                                       │    │        ┌────────────────────┐  │ │[切换至 libmpv]│ │
└──────────────────────────────────────────────────────────┘    │        │ [OK] 跳过片头 01:30│  │ └───────────────┘ │
                                                                │        └────────────────────┘  │ [ 保存为默认 ]    │
                                                                └────────────────────────────────┴───────────────────┘
```

- **零遮挡时间轴预览（Zero-Obstruction Scrubbing）**：
  - 仅按 `DPAD_LEFT / RIGHT` 唤醒时，**不渲染顶部深色遮罩与底部整排功能按钮**，仅在底安全区上方渲染精简 6 层时间轴（轨高 `6.dp`，聚焦外环 `2.5.dp` `#9AB5FF`，完整显示缓冲段、5 色可跳片段区间、章节圆点、已播段）+ 边界钳位的 **`192×108.dp`** 缩略图浮框（无图退化为 `18.sp tnum` 纯时间与章节气泡），视觉通透。
- **右侧 `360.dp` TV 焦点抽屉（`TvPlayerDrawer`）**：
  - 宽度严格 **`360.dp`**，右内边距 `28.dp` 兼顾过扫描安全，背景 Tier 3 影院暗色 `Color(0xE6121723)` + 左侧 `1.dp` `lineStrong` 边线（零实时模糊，保障 TV 盒子 60fps 帧率）；
  - 顶部两行紧凑可聚焦 Tab（`片源 / 选集 / 音轨 / 字幕 / 弹幕 / 倍速 / 信息 / 片段`），所有选项行高 `>= 52.dp`，字号遵循 TV 10-foot 体系（`18.sp / 16.sp`），支持 `DPAD_UP/DOWN` 聚焦滚动与 `focusRestorer`；
  - **引擎实时热切换**：置于「信息与调校」顶部首张焦点卡，以及「字幕」面板 Media3 双字幕/ASS 引导条，按 OK 即刻原地热切换 Media3 ↔ libmpv（保留进度与轨道，失败无损回退）；
  - 保留 `本次播放 / 持久默认` 作用域胶囊、底部「保存为默认」大焦点按钮，以及 `libmpv` 下的双图形字幕冲突警告横幅与一键「关闭副字幕」焦点按钮。
- **TV 起播规格 HUD / 像素恐龙 / 弹幕 / 一键跳过浮层**：
  - **起播规格 HUD**：定位左上安全区（`start = 48.dp, top = 27.dp`），宽 `320–420.dp`，首行 `13.sp` 规格徽标（含当前内核 `Media3/libmpv` 与 AFR 帧率如 `23.976Hz`），次行 `16.sp tnum` 精简参数，`160ms / 2600ms / 180ms` 单代次去重；
  - **像素恐龙加载**：居中 `280.dp` 卡片内 `192×128.dp` Canvas（每逻辑像素 `4.dp × 4.dp` 整数锐利放大），延迟 `300ms` 淡入、首帧 `120ms` 退场；首帧后缓冲仅右上安全区（`end = 48.dp, top = 27.dp`）轻量胶囊；
  - **弹幕 Canvas**：10-foot 字号 `24–34.sp` 视觉等效，底部保留 `22%` 字幕与 OSD 安全区，支持暂停冻结、Seek 重置游标与减弱动效降速；
  - **遥控器一键跳过浮层**：定位右下安全区（`end = 48.dp`，OSD 隐藏 `bottom = 36.dp` / OSD 显示 `bottom = 148.dp`，抽屉展开左移 `376.dp`），高 `52.dp` 圆角 `14.dp`，前置高对比 **`OK` 键帽图标**（如 `[OK] 跳过片头 · 01:30` / `[OK] 立即 · [返回] 取消` / `[OK] 撤销跳回`），无需移动焦点即可单键秒跳。

---

## 4. 原创资产与全链路状态兜底规范

### 4.1 原创应用图标与 Android TV `320×180` Banner

| 资产 | 规格与路径 | 100% 原创构图与色彩规范 |
|---|---|---|
| **应用自适应图标（Mobile & TV 共用）** | `res/mipmap-anydpi-v26/ic_launcher.xml`（前景 `108×108dp`，安全裁切圆 `66×66dp`；单色层 `ic_launcher_monochrome.xml` 适配 Android 13+ 主题图标） | **背景层**：深影院夜蓝 `#121723` 叠加居中偏上微妙钴蓝光晕 `#1E325C`。<br>**前景层**：原创双几何元素——圆角取景框轮廓（`#9AB5FF` → `#2457D5` 线性渐变，圆角 `12dp`）内嵌极简几何 3 折角恐龙侧面剪影（纯白 `#F2F5FA` + 暖琥珀 `#F5B942` 放映点缀瞳孔），矢量纯 XML 零栅格模糊。 |
| **Android TV 启动器 Banner** | `app/src/tv/res/drawable/tv_banner.xml`（严格 **`320×180dp`** 矢量绘制 + `xhdpi` `320×180px` 兼容校验） | **底板**：深蓝影院底 `#121723`，自右上角向中心投射 `24%` 不透明度钴蓝放映光束（`#2457D5`）。<br>**主体（四边留 `24dp` 安全余量防 Google TV 圆角裁切）**：左侧居中 `64×64dp` 原创 Rex 前景标志；右侧间距 `16dp` 排布粗体几何字标 **`Rex`**（`40sp` `#F2F5FA`）与下方小字 **`Cinema`**（`13sp` 字距 `0.18em` `#9AB5FF`）。 |
| **共享矢量图标、24 套头像、云盘徽记与像素恐龙** | `:core:designsystem`（纯 Compose `ImageVector` / `Canvas`） | 全部 `24×24dp` 网格、`1.75.dp` 圆头描边（TV 端放大渲染至 `22–28.dp` 保持视觉粗细均衡）；24 套 `EnvironmentAvatar`（影院几何 / 氛围意象 / 几何徽章 / 字符印章）、单字云盘徽记（`百/鸭/115`）、32×32 像素恐龙矩阵与手绘日历下划线全部单份实现双端复用。 |

### 4.2 全链路异常与降级兜底矩阵

| 场景类别 | 触发条件 | Mobile（触控）视觉与恢复动作 | TV（10-foot 焦点）视觉与恢复动作 |
|---|---|---|---|
| **首次空态（未连片库 / 库空 / 无搜索结果 / 空目录）** | 数据长度为 0 且无错误 | 居中 `EmptyState`（最大宽 `360.dp`、`64.dp` 原创线稿插画 + `20.sp` 标题 + `14.sp` 说明 + 主/次操作按钮） | 居中 `EmptyState`（最大宽 `520.dp`、`80.dp` 插画 + `26.sp` 标题 + `18.sp` 说明），**自动请求初始焦点落至主操作按钮**（防空页死焦点） |
| **离线缓存态** | 网络超时但命中本地 `rex.db` / `cache.db` | 顶部插入 `InlineBanner(warning)`：「线路离线，正在显示 {HH:mm} 缓存」+ 右侧「重试」按钮；下方正常浏览缓存 | 顶部安全区精简 `warning` 状态条 + 顶栏「重试」焦点钮，不打断下方海报焦点浏览 |
| **单区块 / 单源失败** | 首页某区块或搜索某源报错 | 区块内渲染 `112.dp` 容错卡 + 「重试」按钮，同页其余区块零受影响 | 区块内渲染可聚焦 `120.dp` 容错卡（按 OK 重试），保留标准上下焦点通道不断链 |
| **`libmpv` 引擎不可用降级** | 设备 ABI 无 `libmpv.so` 或 JNI 初始化失败 | 设置页 `libmpv` 灰显标「当前设备不支持」；播放启动自动切至 `Media3Engine`，顶部弹 `warning` 轻提示，绝不崩溃 | 同左；播放抽屉内 `libmpv` 热切换按钮灰显并附原因文案 |
| **Media3 解码/封装失败引导切换** | Media3 报 `UnrecognizedInputFormat` / `DecoderException` | 居中错误卡（Tier 3 `0.90`）除「重试」「切换片源」「返回」外，若 `libmpv` 可用则 **前置主推「改用 libmpv 播放」** 按钮 | 居中 `440.dp` TV 焦点错误卡，**初始焦点直接落于「改用 libmpv 播放」**（若不可用则落「重试」），一键即刻挽救播放 |
| **引擎热切换失败回退** | 热切目标引擎超时（`>8s`）或首帧失败 | 原子切回原引擎并定位至切换前 `positionSec`，顶部/抽屉展示 `InlineBanner(warning)`：「切换至 {引擎} 失败，已保留原引擎继续播放」 | 同左，焦点保持在当前控制态不丢失 |
| **Keystore 退化 / 401 鉴权过期** | Android Keystore 异常或服务端 401 自动重登失败 | 资源库卡显 `danger` 横幅 + 「重新登录」按钮（打开表单聚焦密码框），不清空本地画板与历史 | 同左；弹出 TV 焦点的重新认证入口（支持扫码/远程输入密码） |
| **SMB 共享缺失 / 离线 / 凭据错** | 预检或解析返回 `share_missing` / 离线 / 认证拒 | 详情页片源卡原地替换为对应语气引导卡，支持「绑定共享」「使用其他片源」「复制路径」 | 详情页主操作区明确切为「绑定共享」或「使用其他片源」大焦点按钮，按 OK 进入向导 |

### 4.3 Gradle 模块落地规划与自动化验收 `testTag` 契约

```text
android/
├── core/designsystem/src/main/java/com/rex/core/designsystem/
│   ├── theme/          # RexColors.kt, RexTypography.kt (tabular()), RexShapes.kt, RexMotion.kt, RexTheme.kt
│   ├── palette/        # HeroPaletteExtractor.kt (48x48 分桶 + 4.5:1 对比度遮罩计算 + LruCache)
│   ├── assets/         # RexIcons.kt, EnvironmentAvatars.kt (24 套), SourceMonograms.kt, PixelDinoMatrix.kt, DayUnderline.kt
│   └── components/     # RexOverlaySurface.kt, SpecBadge.kt, StatusPill.kt, EmptyState.kt, InlineBanner.kt
├── core/player/src/main/java/com/rex/core/player/
│   ├── ui/             # StartupSpecHud.kt, PixelDinoLoaderCanvas.kt, DanmuOverlayCanvas.kt,
│   │                   # PlayerTimeline6Layer.kt, SkipOverlay.kt, DualEngineSwitchCard.kt
├── feature/mobile/src/main/java/com/rex/feature/mobile/
│   ├── shell/          # MobileAppShell.kt (Compact NavBar / Medium Rail / Expanded Drawer + EnvironmentSheet)
│   ├── board/          # MobileBoardSection.kt (13 种 BoardWidgetStyle) + MobileHomeEditor.kt + StylePickerSheet.kt
│   ├── discover/       # DiscoverScreen.kt, ModuleBrowserScreen.kt, ModuleDetailScreen.kt
│   ├── search/         # MobileSearchScreen.kt (标准 + AI 搜索 + 草稿筛选 Sheet)
│   ├── detail/         # MobileMediaDetailScreen.kt, WatchlistTicketOverlay.kt, MobilePersonDetailScreen.kt
│   ├── watch/          # WatchingScreen.kt, CalendarScreen.kt, WatchListScreen.kt, FavoritesScreen.kt, SubscriptionScreen.kt, DownloadScreen.kt, HistoryScreen.kt
│   ├── library/        # LibrariesScreen.kt, RawFilesScreen.kt, MyScreen.kt
│   ├── settings/       # MobileSettingsHost.kt (6 分组 18 页 + 双引擎显隐规则)
│   └── player/         # MobilePlayerScreen.kt (手势仲裁 + 侧边/底部 7 面板 + PiP)
└── feature/tv/src/main/java/com/rex/feature/tv/
    ├── shell/          # TvAppShell.kt (过扫描 48/27dp + 76/248dp NavigationDrawer + 全局焦点树与 Back 栈)
    ├── board/          # TvBoardSection.kt (13 种防死循环横轨/2行网格重排 + focusRestorer)
    ├── detail/         # TvMediaDetailScreen.kt (全出血背景 + 焦点操作行 + 分集横轨)
    ├── search/         # TvSearchScreen.kt (语音搜索 + 提示词卡 + 分类横轨)
    ├── settings/       # TvSettingsScreen.kt (280dp 左栏 + 右栏双引擎/HDR/直通/AFR 开关)
    └── player/         # TvPlayerScreen.kt (全遥控器键位映射 + 零遮挡时间轴 + 360dp 右抽屉 + OK 一键跳过)
```

**核心自动化验收 `Modifier.testTag(...)` 契约**（供 Compose UI Test / 单元测试断言）：
- 共享主题与焦点：`rex_theme_root`、`rex_hero_ambient`、`rex_watchlist_ticket`、`rex_day_underline`
- Mobile 导航与画板：`mobile_nav_bar`、`mobile_nav_rail`、`mobile_env_avatar`、`board_section_{style}_{id}`、`home_editor_bar`、`style_picker_sheet`
- TV 安全区与焦点：`tv_overscan_root`、`tv_nav_drawer`、`tv_focus_card_{id}`、`tv_settings_left_pane`、`tv_settings_right_pane`
- 播放器跨端统一：`player_surface_host`、`player_engine_badge`、`player_startup_hud`、`player_pixel_dino_canvas`、`player_danmu_canvas`、`player_timeline`、`player_skip_overlay`、`player_drawer`、`player_dual_bitmap_warning`、`player_engine_switch_btn`
