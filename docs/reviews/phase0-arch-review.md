Requested model claude-opus-5-5; the provider reported running claude-opus-5-5-high.

# Phase 0 架构评审：Tauri 2 (WebView2) + libmpv-2.dll 透明覆层与全屏播放

**评审范围**：[ARCHITECTURE.md](C:/Users/zewen/repos/rex-windows/docs/ARCHITECTURE.md) §2.1 / §2.4 / §4，[03-ui-ux-and-player.md](C:/Users/zewen/repos/rex-windows/docs/specs/03-ui-ux-and-player.md) §5、§6。仓库里目前只有文档，还没有 `src-tauri`，所以这是一份设计评审，不是代码评审。全程只读，没有改动任何文件。

---

## 结论

1. **定案用方案 A**：独立的原生 Win32 视频宿主窗口（`--wid`），加一个由它拥有（owned）的透明 Tauri 覆层窗口。方案 B 依赖 WebView2 与兄弟子窗口之间未公开的合成行为，不作为交付路径。方案 C 在 libmpv 上不可行：libmpv 的 render API 只支持 OpenGL 和软件渲染，不支持 D3D11，接入后会失去 HDR 和 d3d11va 零拷贝。
2. **线程模型**：用一个"mpv 单所有者 actor 线程"同时负责事件和命令，替换现在"独立事件线程 + 独立命令线程"的设计。UI 主线程一律不调用 libmpv。`mpv_terminate_destroy` 必须放在非 UI 线程执行，且执行期间 UI 线程要继续处理消息，否则会必然死锁。
3. **两个平台硬限制需要在 SSOT 中改写**：
   - CSS `backdrop-filter` 无法模糊另一个窗口里的视频，所以视频上方做不出"真毛玻璃"。
   - Windows PC 不能把杜比视界信号原样输出给显示器。能做到的是 libplacebo 把 DV 映射为 PQ/HDR10 输出，或色调映射为 SDR。
4. **播放器窗口建议"常驻复用"**：关闭播放器 = `stop` + 隐藏；只有退出应用时才销毁 mpv 和窗口。这样销毁时序的风险基本只剩"退出应用"一条路径，同时还能省下每次起播重新创建 WebView2 的 300–800ms。

---

## 0. 需要先修正的 SSOT 冲突与勘误（编码前由指挥官定夺）

| # | 位置 | 问题 | 建议 |
|---|---|---|---|
| E1 | [03 §6](C:/Users/zewen/repos/rex-windows/docs/specs/03-ui-ux-and-player.md:184) | 写的是 WKWebView、Retina，引用的是 `render.h`，这是 macOS 语境 | 改为 Windows：WebView2 + `--wid`，并注明 render API 不支持 D3D11，不予采用 |
| E2 | [ARCH §2.4](C:/Users/zewen/repos/rex-windows/docs/ARCHITECTURE.md:88) 与 [03 §5](C:/Users/zewen/repos/rex-windows/docs/specs/03-ui-ux-and-player.md:145) | 前者写起播 HUD 在**左上角**，后者的独立实现写**右上角** | 二选一后同步两份文档 |
| E3 | ARCH 多处写"1:1 复刻"，[03 开头](C:/Users/zewen/repos/rex-windows/docs/specs/03-ui-ux-and-player.md:3)写"像素级复刻需要授权，采用独立视觉" | 法务口径冲突 | 统一为"交互 1:1，视觉独立" |
| E4 | ARCH §2.1 写"杜比视界直出" | Windows 上没有 DV 信令输出 | 改为"DV P5/P8 由 libplacebo 解析 RPU 后输出 HDR10/PQ，或色调映射为 SDR；HDR10 直出需要用户在系统中开启 Windows HDR" |
| E5 | ARCH §2.1 写"透明毛玻璃覆层" | 见 §1.6 | 改为"视频上方使用半透明着色面板，不使用 backdrop blur" |
| E6 | 分发 shinchiro 版 `libmpv-2.dll` | 该构建默认开启 GPL（含 GPL 组件）；与它动态链接后整体分发，存在 GPL 传染风险 | 法务决策：改用 LGPL 构建（mpv `-Dgpl=false`，FFmpeg 不开 `--enable-gpl`），或者接受整个应用以 GPL 发布 |

---

## 1. 视频层与 WebView2 覆层的合成方案

### 1.1 三种方案对比

| 维度 | **A：独立宿主 + owned 透明覆层** | B：单 Tauri 窗口内嵌子 HWND | C：DirectComposition / 离屏纹理 |
|---|---|---|---|
| 可行性 | ✅ 只用公开的 Win32 原语：owned 顶层窗口，加 DWM 对整窗按像素 alpha 合成 | ⚠️ 依赖 WebView2 窗口化托管模式下，它的 DComp 子窗口能和兄弟 HWND 里的 flip 交换链做 alpha 合成。这是未公开行为，不同 Win10 版本、驱动表现不一 | ❌ libmpv render API 只有 OpenGL 和软件渲染；mpv 也不暴露自己的 D3D11 交换链；wry 不提供 WebView2 CompositionController 可视化托管 |
| Airspace 遮挡 | 不存在：两个顶层窗口由 DWM 合成 | 有风险：WebView2 渲染进程或 GPU 进程崩溃后会重建子窗口，Z-order 可能翻转，视频盖住 UI | — |
| DPI | 需要自己同步：两个窗口各自收到 `WM_DPICHANGED`，必须由宿主统一仲裁（见 §1.4.4） | 简单：同一窗口 | — |
| 全屏 | 由宿主执行无边框全屏，覆层跟随；需要手写，但可控 | 简单：直接用 tao 的 fullscreen | — |
| HDR / DV | ✅ mpv 在自己的子窗口里用 flip 交换链 + `target-colorspace-hint` 输出；上方有覆层会失去 independent flip（DWM 需合成每一帧），但 HDR 仍然成立 | ✅ 同 A，但合成正确性未经验证 | ❌ 走 GL 互操作后 HDR 和零拷贝都没了 |
| 输入与焦点 | 覆层盖满客户区，是唯一的输入入口。代价是要处理"owned 窗口获得激活"带来的一系列问题（见 §1.4.6） | 简单：WebView 盖满窗口 | — |
| 拖拽缩放时对齐 | 覆层可能滞后 ≤1 帧（在宿主 `WM_WINDOWPOSCHANGED` 中同线程同步） | 无几何滞后，但 WebView2 尺寸调整本身是异步的，同样会闪 | — |
| 对内部实现的依赖 | 低 | 高：依赖 `Chrome_WidgetWin_*` 层级和 wry 的子窗口管理 | — |

### 1.2 定案

**采用方案 A**，理由有三：
- 唯一一个只依赖公开 Win32/DWM 行为的方案；
- 失效模式可以观测、可以修复（几何不同步、焦点问题），而 B 的失效模式是"Win10 某版本加某驱动上整片黑屏"，没法修；
- 它的复杂度集中在 Rust 的窗口管理代码里，能写测试，能做门禁。

**重评触发条件**：如果 Phase 0 实测发现拖拽缩放期间覆层错位超过 1 帧、而且肉眼不可接受，再回到架构评审。不要预先并行开发 B。

### 1.3 窗口拓扑与职责

```
[RexVideoHost]  原生 Win32 顶层窗口，无 owner，有任务栏按钮 / 图标 / 标题
   └─(子窗口，由 mpv 在其 VO 线程创建) mpv 视频窗口 ← flip 交换链（D3D11）
[player]        Tauri WebviewWindow，owner = RexVideoHost，透明、无边框、无任务栏
   └─ WebView2   React 覆层：控制条 / HUD / 恐龙动画 / 弹幕 Canvas / 抽屉
```

- **宿主**：负责窗口在系统中的身份（任务栏、Alt+Tab、最小化、置顶、全屏），并且是几何状态的唯一真源。
- **覆层**：完全从属于宿主，只负责绘制和接收输入。它的几何、置顶和全屏状态只能由 Rust 改写，前端无权直接改。
- **不要**把宿主设成 `main` 的 owned 窗口：那样 `main` 永远无法盖到播放器上面，而且最小化 `main` 时播放器也会一起被隐藏。

### 1.4 Phase 0 必须落实的 Win32 细节

#### 1.4.1 线程归属（最高优先级）
- 宿主 HWND 必须在 **tao 事件循环所在的主线程**上创建和销毁（`setup` 钩子或 `app.run_on_main_thread`）。owner 和 owned 窗口跨线程会让两边的输入队列隐式挂接（AttachThreadInput 效果），引入死锁面。
- mpv 会在自己的线程里，把视频子窗口创建在宿主之下。跨线程父子窗口同样会挂接输入队列，这一点无法避免，所以：
  - 不对 mpv 子窗口调用 `SetFocus`；
  - 设置 `input-vo-keyboard=no`，并让覆层完全盖住 mpv 子窗口；
  - **UI 线程永远不调用任何 libmpv API**。
- mpv 会自己跟踪父窗口尺寸来调整子窗口（具体机制以所用版本的 `w32_common` 实现为准，原型阶段要实测）。宿主不要主动对 mpv 子窗口调 `SetWindowPos`；如果确实需要，必须加 `SWP_ASYNCWINDOWPOS`。
- 宿主的 WndProc 写成 `extern "system"`，外层套 `catch_unwind`（panic 穿越 FFI 会直接 abort）。窗口状态用 `Box` 存入 `GWLP_USERDATA`，在 `WM_NCDESTROY` 中释放。

#### 1.4.2 窗口样式

| 窗口 | 样式与设置 |
|---|---|
| 宿主 | Phase 0 先用标准 `WS_OVERLAPPEDWINDOW \| WS_CLIPCHILDREN`，保留原生标题栏，降低风险（自定义标题栏见 1.4.8）。窗口类设 `hbrBackground = BLACK_BRUSH`；`WM_ERASEBKGND` 填黑。**不要**加 `WS_EX_NOREDIRECTIONBITMAP`（mpv 还没出帧时窗口会是全透明的）。用 `WM_SETICON` 设置应用图标，用 `SetWindowTextW` 设置片名。尺寸用 `GetDpiForWindow` + `AdjustWindowRectExForDpi`，把逻辑尺寸 1120×700 换算成物理像素 |
| 覆层（Tauri） | `transparent(true)`、`decorations(false)`、**`shadow(false)`**（否则 Win10/11 上会多出 1px 边框和阴影）、`resizable(false)`、`maximizable(false)`、`minimizable(false)`、`skip_taskbar(true)`、`visible(false)`、`focused(false)`、不设 `min_inner_size`。owner 用 Windows 专属的 **`owner_raw(host_hwnd)`**；**严禁**使用任何会产生 `WS_CHILD` 的 parent 类 API（以所用 Tauri 版本的签名为准） |
| 覆层禁用项 | **禁止** `WS_EX_LAYERED` 和 `WS_EX_TRANSPARENT`：WebView2 在分层窗口下渲染异常，而且会退化成 CPU 合成；同时也**禁止**调用 `set_ignore_cursor_events`，因为 tao 正是通过这两个样式实现它的 |
| 创建后自检 | 检查 `GetWindow(overlay, GW_OWNER) == host`，并且 `GWL_STYLE` 中没有 `WS_CHILD` |
| Win11 圆角 | 窗口化状态下，对覆层设置 `DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND`，与宿主客户区下沿的圆角对齐；最大化或全屏时设为 `DWMWCP_DONOTROUND` |

**WebView2 初始化的坑**：三个窗口共用一个 WebView2 Environment，所以所有窗口的 `additional_browser_args` 必须**完全一致**，否则创建会因 Environment 选项不匹配而失败。播放器入口的 `index.html` 里要内联写 `html,body{background:transparent}`。等前端发来 `overlay_ready` 事件（首帧已绘制）之后再显示覆层，避免闪屏。

#### 1.4.3 创建顺序
1. 主线程创建宿主（隐藏状态）。
2. 创建覆层，owner 设为宿主（隐藏状态）。
3. actor 线程执行 `mpv_create`，把 `wid` 以 `MPV_FORMAT_INT64` 写入，然后 `mpv_initialize`。
4. `ShowWindow(host)`，执行一次几何同步。
5. 等收到 `overlay_ready` 后，再用 `SetWindowPos(overlay, …, SWP_SHOWWINDOW | SWP_NOACTIVATE)` 显示覆层。
6. 把焦点交给覆层。

#### 1.4.4 几何同步（`WM_WINDOWPOSCHANGED` / `WM_DPICHANGED`）
- 宿主的 `WM_WINDOWPOSCHANGED` 统一处理位置变化，`WM_SIZE` 和 `WM_MOVE` 都包含在内：
  - 先用 `GetClientRect` + `ClientToScreen` 得到**物理像素**矩形；
  - 再**在同一线程同步**调用 `SetWindowPos(overlay, NULL, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER)`；
  - 用 RAII 守卫置位 `SYNCING` 标志。
- **不要**用 Tauri 的逻辑坐标 `set_position` / `set_size`，原因有二：有舍入误差；会经由事件循环异步执行。
- 覆层用 `SetWindowSubclass` 挂子类，作为几何守卫：
  - `WM_WINDOWPOSCHANGING`：如果当前不是 `SYNCING` 状态，而位置或尺寸发生变化（典型来源是 Win+Shift+←/→ 跨屏、贴靠、外部工具），就把位移量 `PostMessage` 转给宿主，并在本次消息中强制加上 `SWP_NOMOVE | SWP_NOSIZE`。
  - `WM_SYSCOMMAND`：`SC_MINIMIZE`、`SC_MAXIMIZE`、`SC_RESTORE`、`SC_MOVE`、`SC_SIZE` 一律转发给宿主，覆层自己吞掉。
  - `WM_DPICHANGED`：允许 tao 更新缩放系数，但随后要 `PostMessage(host, WM_APP_RESYNC)`，重新套用宿主的几何。原因是覆层只覆盖客户区，它的重心和宿主不同，所以两者触发 DPI 变化的时刻不同，中间会短暂失配。
  - 在自己的 `WM_NCDESTROY` 里调用 `RemoveWindowSubclass`。
- 宿主的 `WM_DPICHANGED`：按 `lParam` 给出的建议矩形调用 `SetWindowPos`，几何同步会随之触发。
- 前端：弹幕 Canvas 通过监听 `matchMedia('(resolution: …dppx)')` 来重建后备缓冲，不要缓存 `devicePixelRatio`。
- 拖拽缩放期间（`WM_ENTERSIZEMOVE` 到 `WM_EXITSIZEMOVE`）通知前端隐藏控制条，减轻 WebView2 异步重排造成的残影。

#### 1.4.5 全屏切换顺序
全屏只作用在宿主上，**禁止**对覆层调用 Tauri 的 `set_fullscreen`；同时要禁用 HTML5 Fullscreen API，前端不得调用 `requestFullscreen`。

**进入全屏**：
1. 通过 Channel 推送 `windowState { fullscreen: "entering" }`，前端关闭过渡动画并隐藏控制条。
2. 用 `GetWindowPlacement` 保存窗口状态和原 `GWL_STYLE`（保存的状态里包含"是否最大化"）。
3. 把样式改为 `style & ~WS_OVERLAPPEDWINDOW`（参照 Raymond Chen 的写法）。
4. 用 `MonitorFromWindow(host, MONITOR_DEFAULTTONEAREST)` + `GetMonitorInfo` 取得 `rcMonitor`。
5. 调用 `SetWindowPos(host, HWND_TOP, rcMonitor, SWP_NOOWNERZORDER | SWP_FRAMECHANGED)`，**不要**用 `HWND_TOPMOST`。
6. 几何同步会让覆层**精确等于** `rcMonitor`。前台窗口其实是覆层，系统靠它的矩形判定"全屏应用"；哪怕偏差 1px，任务栏也会压在视频上。
7. 再调用 `ITaskbarList2::MarkFullscreenWindow(overlay, TRUE)` 双保险。
8. 推送 `fullscreen: true`。

**退出全屏**：恢复样式，调用 `SetWindowPlacement(saved)`（会还原最大化状态）并加 `SWP_FRAMECHANGED`，然后 `MarkFullscreenWindow(FALSE)`，推送状态。

#### 1.4.6 激活、焦点、最小化、置顶的联动
- **焦点**：宿主收到 `WM_ACTIVATE`（`WA_ACTIVE` 或 `WA_CLICKACTIVE`）或 `WM_SETFOCUS` 时，立即把焦点转给覆层；Tauri 的 `set_focus` 会接着调用 WebView2 的 `MoveFocus`。目标是无论从哪条路径激活，Space 都能直接生效。
- **标题栏保持激活外观**：覆层被激活后，宿主会收到 `WM_NCACTIVATE(FALSE)`。如果 `lParam` 正是覆层的 HWND，就返回 `DefWindowProc(hwnd, WM_NCACTIVATE, TRUE, lParam)`，让宿主标题栏继续显示为激活状态。这是工具调色板窗口的常规做法。
- **最小化**：宿主最小化时，系统会自动隐藏覆层，还原时自动显示。但**隐藏宿主不会连带隐藏 owned 窗口**，所以隐藏时必须先隐藏覆层、再隐藏宿主。宿主最小化或还原要推送给前端，用于暂停弹幕 rAF 和 HUD 计时。
- **置顶**：只对宿主调用 `HWND_TOPMOST` 或 `HWND_NOTOPMOST`，系统会带着 owned 窗口一起变化。**禁止**单独让覆层置顶，否则会出现"控制条漂浮在其他应用上方"。
- **Alt+Tab 与任务栏**：只应出现宿主一项。点击任务栏按钮要能正常最小化和还原（这时前台窗口是覆层，要实测）。

#### 1.4.7 关闭与销毁时序（防死锁、防僵尸窗口）
在"常驻复用"策略下，用户点"关闭播放器"**只执行 stop + 隐藏**；下面这套完整销毁流程只在应用退出时运行。

1. **统一入口**：
   - 宿主 `WM_CLOSE` 不调用 `DefWindowProc`，改为发给会话控制器；
   - 覆层的 Alt+F4 会触发 Tauri `CloseRequested`，在回调里 `api.prevent_close()`，然后发给同一个控制器；
   - 两条路径都**不能**在回调里同步等待任何结果。
2. 控制器（tokio 任务）冻结最终进度并写库。上报 Sessions Stopped 的钩子要预留，超时设为 1.5s。
3. 主线程先隐藏覆层，再隐藏宿主，让用户立刻看到反馈。
4. actor 线程执行 `mpv_terminate_destroy`。mpv 的 VO 线程在销毁子窗口时，可能会向宿主线程发送同步消息（如 `WM_PARENTNOTIFY`）；UI 线程此时正常处理消息，所以不会死锁。**禁止**在 UI 线程上调用它，也禁止 UI 线程阻塞等待它返回。
5. 它返回后，actor 调用 `run_on_main_thread` 回到主线程：
   - **先**调用 Tauri 的 `overlay.destroy()`，等收到 `WindowEvent::Destroyed`；
   - **再**调用 `DestroyWindow(host)`；
   - 如果先销毁宿主，系统会顺带销毁 owned 的覆层，tao 的内部状态就会悬空，`webview_windows()` 中留下僵尸项。
6. **看门狗**：SMB 不可达或 HTTP 卡住时，`terminate` 可能阻塞几十秒。在 mpv 返回之前**绝不**销毁宿主（销毁的话 mpv 的 VO 还在往一个已销毁的窗口渲染）。退出应用时等待超过 5s，就记日志后直接 `ExitProcess`。
7. 宿主 HWND 不是 Tauri 窗口，而隐藏的覆层又仍算"打开的窗口"，所以**所有窗口关闭后不会自动触发 `ExitRequested`**，必须按产品策略显式调用 `app.exit()`。

#### 1.4.8 自定义标题栏（Phase 0 做验证性 spike，Phase 5 交付）
- 宿主保留 `WS_OVERLAPPEDWINDOW`，`WM_NCCALCSIZE` 只去掉顶部标题栏，保留左、右、下三侧不可见的缩放边框（这部分在客户区外，覆层盖不到）。
- 移动窗口：覆层前端在拖拽区域按下鼠标后调用命令，Rust 在主线程执行 `ReleaseCapture()` + `PostMessage(host, WM_NCLBUTTONDOWN, HTCAPTION, pt)`（tao 的 `start_dragging` 也是这样做的）。
- 顶边缩放：由覆层顶部 4px 区域转发 `SC_SIZE | WMSZ_TOP`。
- 已知限制：Win11 悬停最大化按钮弹出的 Snap Layouts 浮层做不了，列为非目标。

### 1.5 HDR / 杜比视界 护栏
- 基线配置：`vo=gpu-next`，`gpu-api=d3d11`，`gpu-context=d3d11`，`d3d11-flip=yes`，`target-colorspace-hint=yes`，`hwdec=d3d11va`（失败时回退 `auto-safe`）。如果驱动不支持，可以写成回退列表 `vo=gpu-next,gpu`。
- 必须读回**实际生效值**上报能力，不能拿配置值当实际值：`current-vo`、`hwdec-current`、`video-params`、`video-target-params`。
- Windows HDR 关闭时，mpv 应正确色调映射为 SDR；窗口在 HDR 屏和 SDR 屏之间移动时，输出要随之切换。
- 字幕交给 mpv/libass 渲染，放在视频层里，这样 HDR 亮度和时间同步都正确。弹幕放在 WebView Canvas。

### 1.6 毛玻璃限制
覆层里的 CSS `backdrop-filter` 只能取样同一个 WebView 内的内容，而这里背后是透明的，**视频所在的窗口对它不可见**，所以视频上方的面板会"模糊了个空"。
- **Phase 0/5 方案**：播放器内的面板改用不透明度 0.86–0.90 的着色底，加上细描边和高光。规格里的面板原本就是 0.84/0.86 的不透明度，去掉 blur 后观感差别很小。
- 可选的后续实验：抽屉做成单独的 owned 窗口，开启 DWM Acrylic（`DWMSBT_TRANSIENTWINDOW`）。但每多一个窗口就多一套同步负担，不进入 Phase 0。

---

## 2. `libmpv-2.dll` 动态加载与 Rust 线程模型

### 2.1 加载护栏
- 用 `libloading::os::windows::Library::load_with_flags(abs_path, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS)`，路径用 `resource_dir()` 拼出的**绝对路径**，避免从当前目录劫持加载 DLL。中文安装路径没问题（底层走 `LoadLibraryExW`）。
- **加载时一次性解析全部符号**，存进一张函数表，缺任何一个就立即报错。先检查 `mpv_client_api_version()`：主版本必须是 2，次版本不低于锁定 DLL 的版本。
- `Library` **故意泄漏**（放进 `OnceLock<&'static>`，永不 `FreeLibrary`），因为 mpv 线程仍在运行时卸载会直接崩溃。
- 结构体（`mpv_event`、`mpv_node`、`mpv_event_end_file`、`mpv_event_start_file` 等）用锁定版本的 `client.h` 通过 bindgen **一次性生成后提交进仓库**，构建时不跑 bindgen。DLL 的版本号和 SHA-256 写进仓库。
- 找不到 DLL 或版本不符时，向前端返回可读的错误，**不能 panic**。
- 初始化前必须设置以下选项，保证行为确定、也更安全：

  | 选项 | 作用 |
  |---|---|
  | `config=no` | 不读用户的 `%APPDATA%\mpv` |
  | `load-scripts=no`、`ytdl=no` | 不加载脚本，不拉起 yt-dlp 进程 |
  | `osc=no`、`input-default-bindings=no`、`input-vo-keyboard=no`、`input-cursor=no`、`cursor-autohide=no` | 关闭 mpv 自带界面和输入 |
  | `terminal=no` | 不输出到终端 |
  | `idle=yes`、`keep-open=yes` | 空闲常驻；播完停在最后一帧，由 Rust 决定是否连播 |
  | `hr-seek=yes` | 按规格的"精确定位" |

  每一次 `mpv_set_option_string` 都要检查返回码。
- 日志：用 `mpv_request_log_messages("info")` 接入 tracing，并**脱敏**：URL 里的 token、Cookie、Authorization 一律掩码。

### 2.2 线程模型：单所有者 actor 线程
原设计是"事件线程 + 命令通道"，但命令从其他线程直接调用 mpv。这带来一个问题：命令调用和 `mpv_terminate_destroy` 可能并发，而 `mpv_wakeup` 也可能落到一个已经被销毁的句柄上，两者都是未定义行为。建议改为：

```
UI / Tauri async 命令 ──(crossbeam 通道 + WakeHandle.wakeup())──► [mpv-actor 线程]
                                                                 loop {
                                                                   ev = mpv_wait_event(timeout)
                                                                   拷贝 ev 中的数据（指针仅在下次 wait 之前有效）
                                                                   drain 命令通道 → *_async 调用，reply_userdata 关联请求
                                                                   需要时合并、节流后推送快照（Channel::send）
                                                                 }
```

- **唤醒不会丢失**：`mpv_wakeup` 的语义是"如果当前没有线程在等待，下一次 `wait_event` 立即返回"。
- **`WakeHandle`** 内部是 `RwLock<Option<*mut mpv_handle>>`。actor 在销毁前持写锁把它置为 `None`；发送方只在读锁下调用 wakeup。这样就**杜绝了对已销毁句柄调用 wakeup 的 UAF**。
- **不使用 `mpv_set_wakeup_callback`**：回调运行在 mpv 的线程上，不能阻塞、不能 panic，徒增风险。
- **Tauri 命令必须是 `async fn`**。Tauri 2 的同步命令跑在**主线程**上，一旦在里面等 mpv 就是死锁。`on_window_event` 的回调也跑在主线程，同样不能阻塞。
- **跨线程交互全部单向、非阻塞**：主线程发给 actor 是投递消息；actor 回主线程用 `run_on_main_thread`，发出即不管。不允许出现两个线程互相同步等待。
- 不在锁内跨 `await`。每个代次一个 `CancellationToken`，用来取消缩略图、片段跳过、进度上报等异步任务。

### 2.3 generation 代次设计
- 代次 **只由 actor 分配**：每次执行 `load` 时加 1，并返回给前端。前端发出的所有命令都要带 `gen`（比如 `seek{gen,pos}`）；`gen` 与当前不符的命令直接丢弃，防止选集后旧的点击生效。
- mpv 的事件本身没有代次，必须**绑定到 `playlist_entry_id`**：
  - `loadfile` 命令结果和 `START_FILE` / `END_FILE` 事件中都带有 `playlist_entry_id`，维护一张 `entry_id → gen` 映射；
  - 新文件 `START_FILE` 之前到达的属性变化一律算作旧代次，直接丢弃。
- `END_FILE` 中 `reason=STOP` 是被替换的旧文件发出的，**不算错误，也不算播完**。只有 `EOF` 才触发连播；`ERROR` 只影响它所属的那个代次。
- 推送分两类，并带上单调递增的 `seq`：

  | 类型 | 内容 | 频率 |
  |---|---|---|
  | `Tick` | `gen, seq, pos, paused, pausedForCache, cache` | ≤10–15Hz；前端用 rAF 按 `rate` 插值 |
  | `Snapshot` | 轨道、章节、`mediaSpec` 等重数据 | 变化时才发 |

  `time-pos` 每帧都在变，如果把完整快照通过 `Channel` 逐帧推送，会经主线程 eval 压垮 IPC。
- 首帧 HUD 的判定条件：当前代次的 `file-loaded` 之后，第一次满足 `vo-configured=true` 并收到 `playback-restart`，并且本代次的 `hudShown` 还是 `false`。seek 之后也会产生 `playback-restart`，不能重复触发 HUD。
- **直链过期后续链**（115、百度的链接有时效）：要么开一个新代次并带上 `reason: relink` 和起播位置，要么保留同代次的子序号；无论哪种，前端都**不能**重播 HUD 和恐龙动画。

### 2.4 CString、UTF-8 与路径
- `mpv_command` 的参数先构造成 `Vec<CString>`，再构造 `Vec<*const c_char>` 并以 null 结尾；**CString 向量必须活到调用返回**。严禁写成 `CString::new(x).unwrap().as_ptr()` 这种临时值形式。
- `*_async` 系列调用会在调用期间拷贝参数，所以不需要延长生命周期。
- 字符串中间含 NUL（`CString::new` 失败）时**返回错误，不 unwrap**。URL 和请求头可能来自 RexScript 插件，属于不可信输入。
- `mpv_get_property_string` 返回的字符串要用 `mpv_free` 释放；node 用 `mpv_free_node_contents`；**事件里的字符串不要释放**。
- 外部输入严格按 UTF-8 处理：`PathBuf::to_str()` 返回 `None` 时（Windows 文件名里可能有不成对的代理字符）报错或改走回环代理，**禁止用 `to_string_lossy` 静默替换**。mpv 输出的字符串则可以 `to_string_lossy`，宽松处理即可。
- 本地文件直接传纯路径，不转成 `file://` URL（那样需要百分号编码）。长路径：给应用 exe 的清单加 `<longPathAware>true</longPathAware>`（通过 tauri-build 自定义清单）。对 `\\?\` 前缀和 `\\?\UNC\` 的支持要在测试矩阵里实测，没把握的情况统一改走 `127.0.0.1` 回环代理。

### 2.5 热切换 `http-header-fields` / `user-agent`
- **每次加载都把 `user-agent`、`referrer`、`http-header-fields` 全部重写一遍**，没有值的写空。这样可以防止上一个片源的 Cookie 或 Authorization **泄漏给下一个主机**。
- `http-header-fields` 用 `mpv_set_property(MPV_FORMAT_NODE, NODE_ARRAY)` 设置，避免字符串列表按逗号拆分（Cookie、Accept 头里常有逗号）。在 actor 线程内先 `set` 再 `loadfile`，顺序天然有保证。
- **播放期间不要改全局请求头**：外挂音轨、字幕的 `sub-add` / `audio-files` 以及流重开都会读取当时的全局值。
- 校验请求头的值里没有 CR/LF，防止插件注入额外的头。
- 已知风险：FFmpeg 跟随跨域重定向时会带上自定义请求头。这条要写进文档，后续可以评估回环代理统一转发。

### 2.6 优雅退出
- 退出（应用退出时）：actor 收到 `Shutdown` 后：
  1. `WakeHandle` 置为 `None`；
  2. 调用 `mpv_terminate_destroy`；
  3. 发送 `Terminated` 给控制器；
  4. 主线程按 §1.4.7 第 5 步销毁窗口。
- 用 `terminate_destroy`，不用 `mpv_destroy`，因为前者会等核心退出、结束时间确定。初始化失败时也要走 `terminate_destroy`。
- 注意：VO 和 d3d11 初始化失败发生在**加载文件时**，不在 `mpv_initialize` 时，会通过 `END_FILE(ERROR)` 和日志体现，要做降级处理。

---

## 3. 三窗口生命周期与 IPC 边界

### 3.1 生命周期策略

| 窗口 | 创建 | 关闭行为 | 备注 |
|---|---|---|---|
| `main` | 启动时创建 | 待指挥官决策，二选一：①播放器在播时隐藏，否则退出应用；②总是退出应用，并先关闭播放器 | 需要显式调用 `app.exit()`（见 1.4.7 第 7 条） |
| `settings` | 第一次打开时由 **Rust 命令** `open_settings` 创建（单例） | 销毁窗口，但持久化路由栈 | Rust 侧加"创建中"互斥标志，防止连续点击时 `get_webview_window` 都返回 None、重复创建；前端不允许 `new WebviewWindow` |
| `player`（宿主 + 覆层） | 第一次播放时创建，之后常驻 | stop + 隐藏；只在退出应用时销毁 | Rust 状态机：`Uninit → Creating → Ready(Idle/Playing) → Closing`；创建过程中到达的播放请求排队，后到的覆盖先到的 |

### 3.2 竞态、泄漏、状态不同步风险

| 风险 | 后果 | 护栏 |
|---|---|---|
| 设置项在多个窗口里各自持有 Zustand 状态并回写 | 后写覆盖先写，设置丢失 | Rust `SettingsStore` 是唯一真源，写入带 `rev` 做乐观并发；变更时广播 `settings://changed {key, rev}`，各窗口重新拉取 |
| 关闭播放器后 `main` 的"继续观看"没刷新 | 进度显示旧值 | 先提交数据库写入，**之后**再 emit `playback://session-ended {mediaId, pos, gen}` |
| 覆层 WebView 重载（开发热更新、渲染进程崩溃） | 旧 `Channel` 失效，`send` 报错，订阅者泄漏 | `send` 失败就移除该订阅者；前端加载时调用 `player_attach()`，拿到完整快照后重新订阅。WebView2 `ProcessFailed` 时用宿主的原生标题栏作为兜底，保证仍能关闭 |
| 正在关闭时又发起新的播放 | 窗口刚隐藏又显示，或者重复创建 | 常驻复用策略下，新的播放直接取消隐藏；状态机串行处理 |
| 每个代次的资源（SMB 代理临时句柄、进度定时器、缩略图任务） | 泄漏 | 全部挂到该代次的 `CancellationToken` 和 Drop 守卫上，代次结束时一起撤销 |
| 前端直接调用 Tauri 窗口 API 操作 `player` | 几何、全屏、置顶不同步 | **capabilities 按窗口标签隔离**：`player` 不授予 `core:window:allow-set-{fullscreen,size,position,always-on-top}` 和 `start-dragging`，这些操作只能走 Rust 命令 |
| 子类化后的窗口过程、宿主 `USERDATA` 没释放 | USER 对象和内存泄漏 | 在 `WM_NCDESTROY` 中解除子类化并释放；验收时检查 `GetGuiResources` |
| WebView2 Environment 参数不一致 | 第二个窗口创建失败 | 浏览器参数在全局集中定义 |

### 3.3 IPC 约定
- **命令**（`invoke`，全部是 async）：`player_load/seek/set_pause/set_track/toggle_fullscreen/set_topmost/window_drag/attach/close`，每条都带 `gen`，并设 2s 超时返回错误。
- **Channel**：只用于播放器的高频数据（`Tick` 与 `Snapshot`）。
- **事件广播**：用于跨窗口的低频通知（设置变更、会话结束、媒体库变化）。
- 前端可以收到的窗口状态包括 `windowState {fullscreen, minimized, topmost, dpi, liveResizing}`。

---

## 4. Phase 0 验收检查表

**以下全部通过才算 Phase 0 完成。测试矩阵**：Win10 22H2、Win11 23H2/24H2；Intel 核显、AMD、NVIDIA 至少各一台；显示器缩放覆盖 100%、150%、200%，并包含混合 DPI 的双屏组合；至少一台 HDR 显示器。

**A. 加载与解码**
- [ ] 安装到中文路径时 DLL 能加载；版本检查通过；DLL 缺失或版本不符时给出友好报错，不 panic
- [ ] H.264、HEVC 10-bit、AV1（GPU 支持的前提下）播放时 `hwdec-current=d3d11va`，`current-vo=gpu-next`
- [ ] 开启 Windows HDR 后播 HDR10 样片，`video-target-params` 显示 PQ/BT.2020；关闭 HDR 后能正确色调映射；DV P5 和 P8 样片颜色正常（不发紫、不发绿）；窗口在 HDR 屏与 SDR 屏之间移动时输出正确切换

**B. 合成与输入**
- [ ] 覆层没有黑底、白闪、1px 边框或阴影；点击全透明区域时事件到达覆层（能切换控制条显隐）
- [ ] 拖拽移动和缩放结束后完全对齐（0px 偏差）；拖拽过程中最多滞后 1 帧
- [ ] 最大化、还原；Win+方向键和 Win+Shift+方向键（焦点在覆层时）作用到宿主，两窗口不分离
- [ ] 跨不同 DPI 的显示器移动后对齐，文字清晰，弹幕 Canvas 的 DPR 已更新
- [ ] 通过双击、快捷键、Esc 进出全屏，任务栏完全隐藏；退出后恢复原状态（包括原先是最大化的情况）；连续切换 50 次无漂移
- [ ] 任务栏点击、Win+D、Win+M 最小化后再还原，覆层可见且有焦点；置顶开关时两个窗口同步
- [ ] Alt+Tab 和任务栏都只显示一项，图标和标题正确；任何方式激活后 Space 键都直接可用；宿主标题栏一直显示为激活状态
- [ ] Win11 窗口化状态下覆层圆角与宿主对齐

**C. 生命周期与线程**
- [ ] 打开、关闭播放器 100 次（包括 X 按钮、Alt+F4、命令三种方式）：USER/GDI 对象数（`GetGuiResources`）、线程数、内存都稳定；没有僵尸窗口，没有残留进程
- [ ] 在加载卡住时（黑洞 IP）、seek 进行中、SMB 不可达时关闭：UI 不卡死，200ms 内隐藏；退出应用 ≤5s，看门狗兜底生效
- [ ] 2 秒内连续执行 20 次 `loadfile`：只显示最后一个代次的状态；HUD 不重复、也不来自旧代次；`END_FILE(STOP)` 不被当作错误
- [ ] 两个片源先后使用不同的 UA 和请求头：服务端日志显示每个请求的头都正确，不存在泄漏；含逗号的 Cookie 值完整传递
- [ ] 文件名包含中文、emoji、空格、`,`、`%`、`#`，以及路径超过 260 字符、UNC 路径时都能播放
- [ ] 覆层 WebView 重载后能重新挂载并拿到完整快照
- [ ] 代码审查确认：UI 线程上没有任何 libmpv 调用；没有同步的 Tauri 命令会触碰播放器；`mpv_terminate_destroy` 只在 actor 线程调用

**D. 性能基线**
- [ ] 4K HEVC HDR 全屏、控制条隐藏时，GPU 占用不超过纯 mpv 播放的 +10%；弹幕关闭时覆层 CPU 占用不超过 1%

---

## 5. 需要指挥官决策的事项

1. E2（HUD 位置）、E3（复刻口径）、E6（GPL 还是 LGPL 构建）的定案。
2. `main` 窗口的关闭策略（见 §3.1）。
3. 是否接受"播放器常驻复用"策略（本评审推荐接受）。
4. Phase 0 是否纳入 §1.4.8 的自定义标题栏 spike（推荐纳入，但只做验证，不做交付）。

以上结论里有几项依赖具体版本，需要在原型中实测确认：mpv 跟踪父窗口尺寸的实现机制；Tauri `owner_raw` 的确切签名；tao 透明窗口在点击全透明像素时的命中行为。它们已经覆盖在验收表 B 和 C 中。