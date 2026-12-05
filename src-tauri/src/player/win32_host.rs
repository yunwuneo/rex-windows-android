//! Plan A Win32 native video host (`RexVideoHost`) + owned transparent Tauri overlay sync.
//!
//! Strictly implements all Win32 guardrails from `docs/reviews/phase0-arch-review.md` §1.4:
//! - Host HWND is created and destroyed exclusively on the tao main thread.
//! - Host uses `WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN` + `BLACK_BRUSH` (no `WS_EX_NOREDIRECTIONBITMAP`).
//! - Overlay Tauri `WebviewWindow` (`player`) uses `owner_raw(host_hwnd)`, `transparent(true)`,
//!   `decorations(false)`, `shadow(false)`, `skip_taskbar(true)`, and forbids `WS_EX_LAYERED` /
//!   `WS_EX_TRANSPARENT` / `WS_CHILD`.
//! - Host `WM_WINDOWPOSCHANGED` synchronously aligns the overlay to the host's physical client rect
//!   under a thread-local RAII `SYNCING` guard.
//! - Overlay installs `SetWindowSubclass` to intercept rogue move/resize/syscommand/DPI changes
//!   and forward them to the host, removing the subclass on `WM_NCDESTROY`.
//! - Borderless fullscreen operates solely on the host (`GetWindowPlacement` / `SetWindowPlacement`,
//!   `rcMonitor`, `SWP_FRAMECHANGED`) + `ITaskbarList2::MarkFullscreenWindow(overlay, TRUE/FALSE)`.
//! - Focus forwards from host to overlay (`overlay.set_focus()` -> WebView2 `MoveFocus`), and
//!   `WM_NCACTIVATE` keeps the host titlebar visually active while the owned overlay has focus.
//! - Close requests (`WM_CLOSE` & `CloseRequested`) never destroy windows; they trigger `hide_and_stop`
//!   (hide overlay first, then hide host). Full destruction happens only on application exit in the
//!   strict order: `overlay.destroy()` -> `WindowEvent::Destroyed` -> `DestroyWindow(host)`.

#[cfg(target_os = "windows")]
mod imp {
    use std::cell::Cell;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};

    use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
    use tokio::sync::oneshot;
    use tracing::{debug, error, info, warn};
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
        DWM_WINDOW_CORNER_PREFERENCE,
    };
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, ClientToScreen, EndPaint, FillRect, GetMonitorInfoW, GetStockObject,
        MonitorFromWindow, BLACK_BRUSH, HBRUSH, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
    use windows::Win32::UI::Shell::{
        DefSubclassProc, ITaskbarList2, RemoveWindowSubclass, SetWindowSubclass, TaskbarList,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetForegroundWindow,
        GetWindow, GetWindowLongPtrW, GetWindowLongW, GetWindowPlacement, GetWindowRect, IsIconic,
        IsWindowVisible, IsZoomed, LoadCursorW, LoadIconW, PostMessageW, RegisterClassExW,
        SetWindowLongPtrW, SetWindowLongW, SetWindowPlacement, SetWindowPos, SetWindowTextW,
        ShowWindow, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, GWLP_USERDATA, GWL_EXSTYLE, GWL_STYLE,
        GW_OWNER, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, IDC_ARROW, IDI_APPLICATION, SC_MAXIMIZE,
        SC_MINIMIZE, SC_MOVE, SC_RESTORE, SC_SIZE, SET_WINDOW_POS_FLAGS, SIZE_MINIMIZED,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
        SWP_SHOWWINDOW, SW_HIDE, SW_RESTORE, SW_SHOW, WA_ACTIVE, WA_CLICKACTIVE, WINDOWPLACEMENT,
        WINDOWPOS, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_APP, WM_CLOSE, WM_DPICHANGED,
        WM_ENTERSIZEMOVE, WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_NCACTIVATE, WM_NCDESTROY, WM_PAINT,
        WM_SETFOCUS, WM_SIZE, WM_SYSCOMMAND, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING,
        WNDCLASSEXW, WS_CHILD, WS_CLIPCHILDREN, WS_EX_LAYERED, WS_EX_TRANSPARENT,
        WS_OVERLAPPEDWINDOW,
    };

    use crate::player::{EventBroadcaster, PlayerEvent, WindowStatePayload};

    use crate::storage::db::Db;
    use crate::workspace::window::{
        clamp_window_rect_to_monitors, enumerate_monitor_work_areas, get_window_state_db,
        SavedWindowRect, WindowGeometryManager,
    };

    const HOST_CLASS_NAME: PCWSTR = w!("RexVideoHost");
    const OVERLAY_SUBCLASS_ID: usize = 0x5245_5801;

    const WM_APP_RESYNC: u32 = WM_APP + 1;
    const WM_APP_FOCUS_OVERLAY: u32 = WM_APP + 2;
    const WM_APP_OVERLAY_DELTA: u32 = WM_APP + 3;

    const DEFAULT_LOGICAL_WIDTH: i32 = 1120;
    const DEFAULT_LOGICAL_HEIGHT: i32 = 700;

    static REGISTER_CLASS: OnceLock<Result<(), String>> = OnceLock::new();

    thread_local! {
        static SYNCING_OVERLAY: Cell<bool> = const { Cell::new(false) };
    }

    struct SyncGuard(bool);

    impl SyncGuard {
        fn enter() -> Self {
            Self(SYNCING_OVERLAY.with(|f| f.replace(true)))
        }
    }

    impl Drop for SyncGuard {
        fn drop(&mut self) {
            SYNCING_OVERLAY.with(|f| f.set(self.0));
        }
    }

    fn is_syncing_overlay() -> bool {
        SYNCING_OVERLAY.with(Cell::get)
    }

    #[derive(Clone, Copy)]
    struct SavedWindowGeometry {
        placement: WINDOWPLACEMENT,
        style: i32,
    }

    /// Per-host state stored in `GWLP_USERDATA` and reclaimed in `WM_NCDESTROY`.
    struct HostWindowState {
        overlay_hwnd: HWND,
        overlay_window: Option<WebviewWindow>,
        broadcaster: Arc<EventBroadcaster>,
        shared_state: Arc<Mutex<WindowStatePayload>>,
        on_close_requested: Arc<dyn Fn() + Send + Sync>,
        saved_before_fullscreen: Cell<Option<SavedWindowGeometry>>,
        is_fullscreen: Cell<bool>,
        is_topmost: Cell<bool>,
        live_resizing: Cell<bool>,
        minimized: Cell<bool>,
        dpi: Cell<u32>,
        geometry: Option<WindowGeometryManager>,
    }

    impl HostWindowState {
        unsafe fn record_geometry(&self, host: HWND) {
            if self.is_fullscreen.get()
                || IsIconic(host).as_bool()
                || IsZoomed(host).as_bool()
                || !IsWindowVisible(host).as_bool()
            {
                return;
            }
            let mut rect = RECT::default();
            if let Some(geometry) = &self.geometry {
                if GetWindowRect(host, &mut rect).is_ok() {
                    geometry.record_player_geometry(
                        (
                            rect.left,
                            rect.top,
                            rect.right - rect.left,
                            rect.bottom - rect.top,
                        ),
                        self.dpi.get(),
                    );
                }
            }
        }

        fn publish_window_state(&self, fullscreen_phase: Option<&str>) {
            let payload = WindowStatePayload {
                fullscreen: self.is_fullscreen.get(),
                fullscreen_phase: fullscreen_phase.map(ToString::to_string),
                minimized: self.minimized.get(),
                topmost: self.is_topmost.get(),
                dpi: self.dpi.get(),
                live_resizing: self.live_resizing.get(),
            };
            if let Ok(mut guard) = self.shared_state.lock() {
                *guard = payload.clone();
            }
            self.broadcaster.broadcast(PlayerEvent::WindowState {
                fullscreen: payload.fullscreen,
                fullscreen_phase: payload.fullscreen_phase,
                minimized: payload.minimized,
                topmost: payload.topmost,
                dpi: payload.dpi,
                live_resizing: payload.live_resizing,
            });
        }
    }

    /// Handle to the native Win32 host + owned Tauri overlay pair.
    pub struct Win32PlayerWindows {
        host_hwnd: usize,
        overlay_hwnd: usize,
        overlay_ready: Arc<AtomicBool>,
        visible: Arc<AtomicBool>,
        window_state: Arc<Mutex<WindowStatePayload>>,
        overlay_destroyed_rx: Mutex<Option<oneshot::Receiver<()>>>,
    }

    impl Win32PlayerWindows {
        pub fn host_wid(&self) -> i64 {
            self.host_hwnd as isize as i64
        }

        pub fn host_hwnd_raw(&self) -> usize {
            self.host_hwnd
        }

        pub fn is_visible(&self) -> bool {
            self.visible.load(Ordering::SeqCst)
        }

        pub fn current_window_state(&self) -> WindowStatePayload {
            self.window_state
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default()
        }

        /// Create both `RexVideoHost` and the owned transparent `player` overlay on the tao main thread.
        pub async fn create_on_main_thread(
            app: &AppHandle,
            broadcaster: Arc<EventBroadcaster>,
            on_close_requested: Arc<dyn Fn() + Send + Sync>,
        ) -> Result<Self, String> {
            let saved = match app.try_state::<Db>() {
                Some(db) => get_window_state_db(&db, "player")
                    .await
                    .ok()
                    .flatten()
                    .map(|rect| SavedWindowRect {
                        x: rect.x,
                        y: rect.y,
                        width: rect.width,
                        height: rect.height,
                        maximized: false,
                    }),
                None => None,
            };
            let (tx, rx) = oneshot::channel();
            let app_clone = app.clone();

            app.run_on_main_thread(move || {
                let res = create_host_and_overlay_sync(
                    &app_clone,
                    broadcaster,
                    on_close_requested,
                    saved,
                );
                let _ = tx.send(res);
            })
            .map_err(|e| {
                format!("Failed to dispatch player window creation to main thread: {e}")
            })?;

            rx.await
                .map_err(|_| "Main thread dropped player window creation channel".to_string())?
        }

        /// Show the host window and align/reveal the overlay (if `overlay_ready` has already fired).
        pub async fn show(&self, app: &AppHandle) -> Result<(), String> {
            let host_raw = self.host_hwnd;
            let overlay_raw = self.overlay_hwnd;
            let overlay_ready = self.overlay_ready.clone();
            let visible = self.visible.clone();
            let app_clone = app.clone();
            let (tx, rx) = oneshot::channel();

            app.run_on_main_thread(move || {
                unsafe {
                    let host = HWND(host_raw as *mut c_void);
                    let overlay = HWND(overlay_raw as *mut c_void);
                    let show_mode = if IsIconic(host).as_bool() {
                        SW_RESTORE
                    } else {
                        SW_SHOW
                    };
                    let _ = ShowWindow(host, show_mode);
                    if let Some(state) = get_host_state(host) {
                        sync_overlay_geometry(host, &state);
                    }
                    visible.store(true, Ordering::SeqCst);

                    if overlay_ready.load(Ordering::SeqCst) {
                        reveal_and_focus_overlay(&app_clone, host, overlay);
                    }
                }
                let _ = tx.send(());
            })
            .map_err(|e| format!("Failed to show player windows: {e}"))?;

            let _ = rx.await;
            Ok(())
        }

        /// Called once the React overlay has rendered its first painted frame (`requestAnimationFrame`).
        pub async fn mark_overlay_ready(&self, app: &AppHandle) -> Result<(), String> {
            self.overlay_ready.store(true, Ordering::SeqCst);
            let host_raw = self.host_hwnd;
            let overlay_raw = self.overlay_hwnd;
            let visible = self.visible.clone();
            let app_clone = app.clone();
            let (tx, rx) = oneshot::channel();

            app.run_on_main_thread(move || {
                if visible.load(Ordering::SeqCst) {
                    unsafe {
                        let host = HWND(host_raw as *mut c_void);
                        let overlay = HWND(overlay_raw as *mut c_void);
                        reveal_and_focus_overlay(&app_clone, host, overlay);
                    }
                }
                let _ = tx.send(());
            })
            .map_err(|e| format!("Failed to mark overlay ready on main thread: {e}"))?;

            let _ = rx.await;
            Ok(())
        }

        /// Hide overlay FIRST, then hide host (per §1.4.6 — hiding owner does not hide owned).
        pub async fn hide_both(&self, app: &AppHandle) -> Result<(), String> {
            let host_raw = self.host_hwnd;
            let overlay_raw = self.overlay_hwnd;
            let visible = self.visible.clone();
            let (tx, rx) = oneshot::channel();

            app.run_on_main_thread(move || {
                visible.store(false, Ordering::SeqCst);
                unsafe {
                    let host = HWND(host_raw as *mut c_void);
                    let overlay = HWND(overlay_raw as *mut c_void);
                    // Exit fullscreen cleanly if hidden while fullscreen so next open starts clean.
                    if let Some(state) = get_host_state(host) {
                        state.record_geometry(host);
                        if state.is_fullscreen.get() {
                            apply_fullscreen_sync(host, &state, false);
                        }
                    }
                    let _ = ShowWindow(overlay, SW_HIDE);
                    let _ = ShowWindow(host, SW_HIDE);
                }
                let _ = tx.send(());
            })
            .map_err(|e| format!("Failed to hide player windows: {e}"))?;

            let _ = rx.await;
            if let Some(geometry) = app.try_state::<WindowGeometryManager>() {
                geometry.flush_window("player").await;
            }
            Ok(())
        }

        /// Toggle or set borderless fullscreen on the host window only.
        pub async fn set_fullscreen(
            &self,
            app: &AppHandle,
            enable: Option<bool>,
        ) -> Result<bool, String> {
            let host_raw = self.host_hwnd;
            let (tx, rx) = oneshot::channel();

            app.run_on_main_thread(move || {
                let result = unsafe {
                    let host = HWND(host_raw as *mut c_void);
                    if let Some(state) = get_host_state(host) {
                        let target = enable.unwrap_or(!state.is_fullscreen.get());
                        apply_fullscreen_sync(host, &state, target);
                        Ok(state.is_fullscreen.get())
                    } else {
                        Err("Host window state unavailable".to_string())
                    }
                };
                let _ = tx.send(result);
            })
            .map_err(|e| format!("Failed to dispatch fullscreen toggle: {e}"))?;

            rx.await
                .map_err(|_| "Fullscreen command channel dropped".to_string())?
        }

        /// Toggle always-on-top on the host window ONLY (owned overlay follows automatically).
        pub async fn set_topmost(&self, app: &AppHandle, topmost: bool) -> Result<bool, String> {
            let host_raw = self.host_hwnd;
            let (tx, rx) = oneshot::channel();

            app.run_on_main_thread(move || {
                let result = unsafe {
                    let host = HWND(host_raw as *mut c_void);
                    let insert_after = if topmost {
                        HWND_TOPMOST
                    } else {
                        HWND_NOTOPMOST
                    };
                    let _ = SetWindowPos(
                        host,
                        Some(insert_after),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                    if let Some(state) = get_host_state(host) {
                        state.is_topmost.set(topmost);
                        state.publish_window_state(None);
                        Ok(state.is_topmost.get())
                    } else {
                        Err("Host window state unavailable".to_string())
                    }
                };
                let _ = tx.send(result);
            })
            .map_err(|e| format!("Failed to dispatch topmost update: {e}"))?;

            rx.await
                .map_err(|_| "Topmost command channel dropped".to_string())?
        }

        /// Update the native Win32 host window title (shown in taskbar / Alt+Tab / titlebar).
        pub fn set_title_nonblocking(&self, app: &AppHandle, title: String) {
            let host_raw = self.host_hwnd;
            let _ = app.run_on_main_thread(move || {
                let mut wide: Vec<u16> = format!("{title} - Rex").encode_utf16().collect();
                wide.push(0);
                unsafe {
                    let host = HWND(host_raw as *mut c_void);
                    let _ = SetWindowTextW(host, PCWSTR(wide.as_ptr()));
                }
            });
        }

        /// Destroy ONLY the Tauri `player` overlay window and hide the native host WITHOUT
        /// calling `DestroyWindow(host)` (used by L1/L2 recovery when `mpv_terminate_destroy`
        /// has not confirmed completion so the `player` label can be safely recycled).
        pub async fn destroy_overlay_only(&self, app: &AppHandle) {
            let destroyed_rx = self
                .overlay_destroyed_rx
                .lock()
                .ok()
                .and_then(|mut g| g.take());

            let host_raw = self.host_hwnd;
            let app_clone = app.clone();
            let (step1_tx, step1_rx) = oneshot::channel();
            let _ = app.run_on_main_thread(move || {
                unsafe {
                    let host = HWND(host_raw as *mut c_void);
                    let _ = ShowWindow(host, SW_HIDE);
                }
                if let Some(overlay) = app_clone.get_webview_window("player") {
                    if let Err(err) = overlay.destroy() {
                        warn!(error = %err, "overlay.destroy() returned error in destroy_overlay_only");
                    }
                }
                let _ = step1_tx.send(());
            });
            let _ = step1_rx.await;

            if let Some(rx) = destroyed_rx {
                let _ = tokio::time::timeout(std::time::Duration::from_millis(600), rx).await;
            }
            self.visible.store(false, Ordering::SeqCst);
            warn!(
                host = host_raw,
                "Destroyed player overlay only; leaked hidden RexVideoHost HWND to avoid UAF"
            );
        }

        /// Final teardown executed strictly on app exit AFTER `mpv_terminate_destroy` completes:
        /// 1. Destroy Tauri `player` overlay first and await `WindowEvent::Destroyed`.
        /// 2. Destroy native `RexVideoHost` HWND.
        pub async fn destroy_in_order(&self, app: &AppHandle) {
            let host_raw = self.host_hwnd;
            let (geometry_tx, geometry_rx) = oneshot::channel();
            let _ = app.run_on_main_thread(move || {
                unsafe {
                    let host = HWND(host_raw as *mut c_void);
                    if let Some(state) = get_host_state(host) {
                        state.record_geometry(host);
                    }
                }
                let _ = geometry_tx.send(());
            });
            let _ = geometry_rx.await;
            if let Some(geometry) = app.try_state::<WindowGeometryManager>() {
                geometry.flush_window("player").await;
            }
            let destroyed_rx = self
                .overlay_destroyed_rx
                .lock()
                .ok()
                .and_then(|mut g| g.take());

            let app_clone = app.clone();
            let (step1_tx, step1_rx) = oneshot::channel();
            let _ = app.run_on_main_thread(move || {
                if let Some(overlay) = app_clone.get_webview_window("player") {
                    if let Err(err) = overlay.destroy() {
                        warn!(error = %err, "overlay.destroy() returned error during exit");
                    }
                }
                let _ = step1_tx.send(());
            });
            let _ = step1_rx.await;

            // Wait briefly for Tauri `WindowEvent::Destroyed` so tao cleans up before DestroyWindow(host).
            if let Some(rx) = destroyed_rx {
                let _ = tokio::time::timeout(std::time::Duration::from_millis(600), rx).await;
            }

            let host_raw = self.host_hwnd;
            let (step2_tx, step2_rx) = oneshot::channel();
            let _ = app.run_on_main_thread(move || {
                unsafe {
                    let host = HWND(host_raw as *mut c_void);
                    let _ = DestroyWindow(host);
                }
                let _ = step2_tx.send(());
            });
            let _ = step2_rx.await;
            info!("Destroyed player overlay and RexVideoHost in strict order");
        }
    }

    fn create_host_and_overlay_sync(
        app: &AppHandle,
        broadcaster: Arc<EventBroadcaster>,
        on_close_requested: Arc<dyn Fn() + Send + Sync>,
        saved: Option<SavedWindowRect>,
    ) -> Result<Win32PlayerWindows, String> {
        unsafe {
            let hmodule =
                GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW failed: {e}"))?;

            REGISTER_CLASS
                .get_or_init(|| {
                    let black_brush = HBRUSH(GetStockObject(BLACK_BRUSH).0);
                    let icon = LoadIconW(Some(hmodule.into()), PCWSTR(32512 as *const u16))
                        .or_else(|_| LoadIconW(None, IDI_APPLICATION))
                        .unwrap_or_default();
                    let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();

                    let wc = WNDCLASSEXW {
                        cbSize: size_of::<WNDCLASSEXW>() as u32,
                        style: CS_HREDRAW | CS_VREDRAW,
                        lpfnWndProc: Some(host_wnd_proc),
                        cbClsExtra: 0,
                        cbWndExtra: 0,
                        hInstance: hmodule.into(),
                        hIcon: icon,
                        hCursor: cursor,
                        hbrBackground: black_brush,
                        lpszMenuName: PCWSTR::null(),
                        lpszClassName: HOST_CLASS_NAME,
                        hIconSm: icon,
                    };

                    if RegisterClassExW(&wc) == 0 {
                        Err("RegisterClassExW(RexVideoHost) failed".to_string())
                    } else {
                        Ok(())
                    }
                })
                .clone()?;

            let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
            let ex_style = WINDOW_EX_STYLE(0);
            let sys_dpi = GetDpiForSystem().max(96);
            let (win_w, win_h) = compute_window_size_for_dpi(style, ex_style, sys_dpi);
            let work_areas = enumerate_monitor_work_areas();
            let clamped = clamp_window_rect_to_monitors("player", saved.as_ref(), &work_areas);
            let (x, y, w, h) = clamped
                .map_or((CW_USEDEFAULT, CW_USEDEFAULT, win_w, win_h), |rect| {
                    (rect.x, rect.y, rect.width, rect.height)
                });

            let host_hwnd = CreateWindowExW(
                ex_style,
                HOST_CLASS_NAME,
                w!("Rex Player"),
                style,
                x,
                y,
                w,
                h,
                None,
                None,
                Some(hmodule.into()),
                None,
            )
            .map_err(|e| format!("CreateWindowExW(RexVideoHost) failed: {e}"))?;

            let actual_dpi = GetDpiForWindow(host_hwnd).max(96);
            if clamped.is_none() && actual_dpi != sys_dpi {
                let (adj_w, adj_h) = compute_window_size_for_dpi(style, ex_style, actual_dpi);
                let _ = SetWindowPos(
                    host_hwnd,
                    None,
                    0,
                    0,
                    adj_w,
                    adj_h,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }

            // Build the owned transparent Tauri overlay window (hidden until overlay_ready).
            let overlay = WebviewWindowBuilder::new(
                app,
                "player",
                WebviewUrl::App("index.html?window=player".into()),
            )
            .title("Rex Player")
            .transparent(true)
            .decorations(false)
            .shadow(false)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .skip_taskbar(true)
            .visible(false)
            .focused(false)
            .owner_raw(host_hwnd)
            .build()
            .map_err(|e| {
                let _ = DestroyWindow(host_hwnd);
                format!("Failed to build transparent player overlay window: {e}")
            })?;

            let overlay_hwnd = overlay.hwnd().map_err(|e| {
                let _ = overlay.destroy();
                let _ = DestroyWindow(host_hwnd);
                format!("Failed to get overlay HWND: {e}")
            })?;

            // Post-creation invariant verification per §1.4.2.
            let actual_owner = GetWindow(overlay_hwnd, GW_OWNER).unwrap_or_default();
            let overlay_style = GetWindowLongW(overlay_hwnd, GWL_STYLE);
            let overlay_ex_style = GetWindowLongW(overlay_hwnd, GWL_EXSTYLE);
            let has_ws_child = (overlay_style & (WS_CHILD.0 as i32)) != 0;
            let has_forbidden_ex = (overlay_ex_style
                & ((WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as i32))
                != 0;

            if actual_owner != host_hwnd || has_ws_child || has_forbidden_ex {
                error!(
                    expected_owner = ?host_hwnd,
                    actual_owner = ?actual_owner,
                    has_ws_child,
                    has_forbidden_ex,
                    "Overlay HWND owner/style invariant check failed!"
                );
                let _ = overlay.destroy();
                let _ = DestroyWindow(host_hwnd);
                return Err(
                    "Player overlay HWND failed owner_raw / non-WS_CHILD / non-layered invariant verification"
                        .to_string(),
                );
            }
            info!(
                host = ?host_hwnd,
                overlay = ?overlay_hwnd,
                dpi = actual_dpi,
                "Verified player overlay GW_OWNER == RexVideoHost and !WS_CHILD"
            );

            // Apply Win11 rounded corners to overlay (ignored gracefully on Win10).
            set_overlay_corner_preference(overlay_hwnd, DWMWCP_ROUND);

            // Install overlay subclass geometry & syscommand guard.
            let subclass_ok = SetWindowSubclass(
                overlay_hwnd,
                Some(overlay_subclass_proc),
                OVERLAY_SUBCLASS_ID,
                host_hwnd.0 as usize,
            );
            if !subclass_ok.as_bool() {
                let _ = overlay.destroy();
                let _ = DestroyWindow(host_hwnd);
                return Err("SetWindowSubclass on player overlay returned FALSE".into());
            }

            let initial_window_state = WindowStatePayload {
                fullscreen: false,
                fullscreen_phase: None,
                minimized: false,
                topmost: false,
                dpi: actual_dpi,
                live_resizing: false,
            };
            let shared_window_state = Arc::new(Mutex::new(initial_window_state));

            // Hook Tauri CloseRequested & Destroyed events on the overlay.
            let (destroyed_tx, destroyed_rx) = oneshot::channel::<()>();
            let destroyed_tx_cell = Mutex::new(Some(destroyed_tx));
            let close_cb = on_close_requested.clone();
            overlay.on_window_event(move |event| match event {
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    close_cb();
                }
                WindowEvent::Destroyed => {
                    if let Ok(mut guard) = destroyed_tx_cell.lock() {
                        if let Some(tx) = guard.take() {
                            let _ = tx.send(());
                        }
                    }
                }
                _ => {}
            });

            // Attach HostWindowState to GWLP_USERDATA (reclaimed in WM_NCDESTROY).
            let host_state = Rc::new(HostWindowState {
                overlay_hwnd,
                overlay_window: Some(overlay),
                broadcaster,
                shared_state: shared_window_state.clone(),
                on_close_requested,
                saved_before_fullscreen: Cell::new(None),
                is_fullscreen: Cell::new(false),
                is_topmost: Cell::new(false),
                live_resizing: Cell::new(false),
                minimized: Cell::new(false),
                dpi: Cell::new(actual_dpi),
                geometry: app
                    .try_state::<WindowGeometryManager>()
                    .map(|manager| manager.inner().clone()),
            });
            let state_ptr = Rc::into_raw(host_state);
            SetWindowLongPtrW(host_hwnd, GWLP_USERDATA, state_ptr as isize);

            // Initial geometry alignment while still hidden.
            if let Some(state_ref) = get_host_state(host_hwnd) {
                sync_overlay_geometry(host_hwnd, &state_ref);
            }

            Ok(Win32PlayerWindows {
                host_hwnd: host_hwnd.0 as usize,
                overlay_hwnd: overlay_hwnd.0 as usize,
                overlay_ready: Arc::new(AtomicBool::new(false)),
                visible: Arc::new(AtomicBool::new(false)),
                window_state: shared_window_state,
                overlay_destroyed_rx: Mutex::new(Some(destroyed_rx)),
            })
        }
    }

    unsafe fn compute_window_size_for_dpi(
        style: WINDOW_STYLE,
        ex_style: WINDOW_EX_STYLE,
        dpi: u32,
    ) -> (i32, i32) {
        let scale = f64::from(dpi) / 96.0;
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: (f64::from(DEFAULT_LOGICAL_WIDTH) * scale).round() as i32,
            bottom: (f64::from(DEFAULT_LOGICAL_HEIGHT) * scale).round() as i32,
        };
        let _ = AdjustWindowRectExForDpi(&mut rect, style, false, ex_style, dpi);
        (rect.right - rect.left, rect.bottom - rect.top)
    }

    unsafe fn get_host_state(hwnd: HWND) -> Option<Rc<HostWindowState>> {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const HostWindowState;
        if ptr.is_null() {
            None
        } else {
            // Only the UI thread accesses GWLP_USERDATA. Keep the state alive across
            // synchronous Win32 calls that can reenter the window procedure.
            Rc::increment_strong_count(ptr);
            Some(Rc::from_raw(ptr))
        }
    }

    unsafe fn set_overlay_corner_preference(overlay: HWND, pref: DWM_WINDOW_CORNER_PREFERENCE) {
        let _ = DwmSetWindowAttribute(
            overlay,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&pref as *const DWM_WINDOW_CORNER_PREFERENCE).cast::<c_void>(),
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
    }

    unsafe fn sync_overlay_geometry(host: HWND, state: &HostWindowState) {
        if state.overlay_hwnd.0.is_null() || IsIconic(host).as_bool() {
            return;
        }
        let mut client_rect = RECT::default();
        if GetClientRect(host, &mut client_rect).is_err() {
            return;
        }
        let w = client_rect.right - client_rect.left;
        let h = client_rect.bottom - client_rect.top;
        if w <= 0 || h <= 0 {
            return;
        }

        let mut origin = POINT { x: 0, y: 0 };
        if !ClientToScreen(host, &mut origin).as_bool() {
            return;
        }

        let _guard = SyncGuard::enter();
        let _ = SetWindowPos(
            state.overlay_hwnd,
            None,
            origin.x,
            origin.y,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );

        let corner = if state.is_fullscreen.get() || IsZoomed(host).as_bool() {
            DWMWCP_DONOTROUND
        } else {
            DWMWCP_ROUND
        };
        set_overlay_corner_preference(state.overlay_hwnd, corner);
    }

    unsafe fn reveal_and_focus_overlay(app: &AppHandle, host: HWND, overlay: HWND) {
        if let Some(state) = get_host_state(host) {
            sync_overlay_geometry(host, &state);
        }
        let _guard = SyncGuard::enter();
        let _ = SetWindowPos(
            overlay,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE
                | SWP_NOSIZE
                | SWP_NOZORDER
                | SWP_NOACTIVATE
                | SWP_NOOWNERZORDER
                | SWP_SHOWWINDOW,
        );
        drop(_guard);

        if let Some(win) = app.get_webview_window("player") {
            let _ = win.set_focus();
        }
    }

    unsafe fn mark_taskbar_fullscreen(overlay: HWND, fullscreen: bool) {
        match CoCreateInstance::<_, ITaskbarList2>(&TaskbarList, None, CLSCTX_ALL) {
            Ok(taskbar) => {
                if let Err(err) = taskbar.HrInit() {
                    debug!(error = %err, "ITaskbarList2::HrInit failed");
                    return;
                }
                if let Err(err) = taskbar.MarkFullscreenWindow(overlay, fullscreen) {
                    debug!(error = %err, "ITaskbarList2::MarkFullscreenWindow failed");
                }
            }
            Err(err) => {
                debug!(error = %err, "CoCreateInstance(ITaskbarList2) unavailable");
            }
        }
    }

    unsafe fn apply_fullscreen_sync(host: HWND, state: &HostWindowState, enable: bool) {
        if state.is_fullscreen.get() == enable {
            return;
        }

        if enable {
            state.publish_window_state(Some("entering"));

            let mut placement = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            let _ = GetWindowPlacement(host, &mut placement);
            let style = GetWindowLongW(host, GWL_STYLE);
            state
                .saved_before_fullscreen
                .set(Some(SavedWindowGeometry { placement, style }));

            state.is_fullscreen.set(true);
            let borderless_style = style & !(WS_OVERLAPPEDWINDOW.0 as i32);
            SetWindowLongW(host, GWL_STYLE, borderless_style);

            let monitor = MonitorFromWindow(host, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut mi).as_bool() {
                let rc = mi.rcMonitor;
                let _ = SetWindowPos(
                    host,
                    Some(HWND_TOP),
                    rc.left,
                    rc.top,
                    rc.right - rc.left,
                    rc.bottom - rc.top,
                    SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
                );
            }

            sync_overlay_geometry(host, state);
            mark_taskbar_fullscreen(state.overlay_hwnd, true);
            state.publish_window_state(None);
        } else {
            state.publish_window_state(Some("exiting"));

            state.is_fullscreen.set(false);
            if let Some(saved) = state.saved_before_fullscreen.take() {
                SetWindowLongW(host, GWL_STYLE, saved.style);
                let _ = SetWindowPlacement(host, &saved.placement);
            } else {
                let style = GetWindowLongW(host, GWL_STYLE);
                SetWindowLongW(host, GWL_STYLE, style | (WS_OVERLAPPEDWINDOW.0 as i32));
            }

            let insert_after = if state.is_topmost.get() {
                Some(HWND_TOPMOST)
            } else {
                None
            };
            let flags = if state.is_topmost.get() {
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER | SWP_FRAMECHANGED
            } else {
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED
            };
            let _ = SetWindowPos(host, insert_after, 0, 0, 0, 0, flags);

            sync_overlay_geometry(host, state);
            mark_taskbar_fullscreen(state.overlay_hwnd, false);
            state.publish_window_state(None);
        }
    }

    /// Host window procedure — wrapped in `catch_unwind` to prevent panics from unwinding across FFI.
    unsafe extern "system" fn host_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let res = catch_unwind(AssertUnwindSafe(|| {
            host_wnd_proc_inner(hwnd, msg, wparam, lparam)
        }));
        match res {
            Ok(lr) => lr,
            Err(_) => {
                error!(msg, "Panic caught inside RexVideoHost WndProc");
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
    }

    unsafe fn host_wnd_proc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_ERASEBKGND => {
                let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut c_void);
                let mut rc = RECT::default();
                if GetClientRect(hwnd, &mut rc).is_ok() {
                    let brush = HBRUSH(GetStockObject(BLACK_BRUSH).0);
                    FillRect(hdc, &rc, brush);
                }
                LRESULT(1)
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let brush = HBRUSH(GetStockObject(BLACK_BRUSH).0);
                FillRect(hdc, &ps.rcPaint, brush);
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_WINDOWPOSCHANGED => {
                let lr = DefWindowProcW(hwnd, msg, wparam, lparam);
                if let Some(state) = get_host_state(hwnd) {
                    sync_overlay_geometry(hwnd, &state);
                }
                lr
            }
            WM_APP_RESYNC => {
                if let Some(state) = get_host_state(hwnd) {
                    sync_overlay_geometry(hwnd, &state);
                }
                LRESULT(0)
            }
            WM_APP_OVERLAY_DELTA => {
                if let Some(state) = get_host_state(hwnd) {
                    if !state.is_fullscreen.get() && !IsZoomed(hwnd).as_bool() {
                        let dx = wparam.0 as isize as i32;
                        let dy = lparam.0 as i32;
                        let mut rc = RECT::default();
                        if GetWindowRect(hwnd, &mut rc).is_ok() {
                            let _ = SetWindowPos(
                                hwnd,
                                None,
                                rc.left + dx,
                                rc.top + dy,
                                0,
                                0,
                                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                            );
                        }
                    }
                    sync_overlay_geometry(hwnd, &state);
                }
                LRESULT(0)
            }
            WM_APP_FOCUS_OVERLAY => {
                if let Some(state) = get_host_state(hwnd) {
                    let foreground = GetForegroundWindow();
                    if (foreground == hwnd || foreground == state.overlay_hwnd)
                        && !IsIconic(hwnd).as_bool()
                        && IsWindowVisible(state.overlay_hwnd).as_bool()
                    {
                        if let Some(ref win) = state.overlay_window {
                            let _ = win.set_focus();
                        }
                    }
                }
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let new_dpi = (wparam.0 & 0xFFFF) as u32;
                let suggested = lparam.0 as *const RECT;
                if !suggested.is_null() {
                    let rc = &*suggested;
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        rc.left,
                        rc.top,
                        rc.right - rc.left,
                        rc.bottom - rc.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                if let Some(state) = get_host_state(hwnd) {
                    state.dpi.set(new_dpi.max(96));
                    sync_overlay_geometry(hwnd, &state);
                    state.publish_window_state(None);
                }
                LRESULT(0)
            }
            WM_ENTERSIZEMOVE => {
                if let Some(state) = get_host_state(hwnd) {
                    state.live_resizing.set(true);
                    state.publish_window_state(None);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_EXITSIZEMOVE => {
                if let Some(state) = get_host_state(hwnd) {
                    state.live_resizing.set(false);
                    state.record_geometry(hwnd);
                    sync_overlay_geometry(hwnd, &state);
                    state.publish_window_state(None);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_SIZE => {
                let minimized = wparam.0 == SIZE_MINIMIZED as usize;
                if let Some(state) = get_host_state(hwnd) {
                    if state.minimized.get() != minimized {
                        state.minimized.set(minimized);
                        state.publish_window_state(None);
                    }
                    if !minimized {
                        sync_overlay_geometry(hwnd, &state);
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_ACTIVATE => {
                let active_kind = (wparam.0 & 0xFFFF) as u32;
                if (active_kind == WA_ACTIVE || active_kind == WA_CLICKACTIVE)
                    && !IsIconic(hwnd).as_bool()
                {
                    let _ = PostMessageW(Some(hwnd), WM_APP_FOCUS_OVERLAY, WPARAM(0), LPARAM(0));
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_SETFOCUS => {
                if !IsIconic(hwnd).as_bool() {
                    let _ = PostMessageW(Some(hwnd), WM_APP_FOCUS_OVERLAY, WPARAM(0), LPARAM(0));
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_NCACTIVATE => {
                if wparam.0 == 0 && lparam.0 != 0 {
                    if let Some(state) = get_host_state(hwnd) {
                        let other_hwnd = HWND(lparam.0 as *mut c_void);
                        if other_hwnd == state.overlay_hwnd {
                            // Keep host titlebar painted as active when owned overlay holds focus.
                            return DefWindowProcW(hwnd, WM_NCACTIVATE, WPARAM(1), lparam);
                        }
                    }
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_CLOSE => {
                // Never destroy host on user close; notify coordinator to hide_and_stop.
                if let Some(state) = get_host_state(hwnd) {
                    (state.on_close_requested)();
                }
                LRESULT(0)
            }
            WM_NCDESTROY => {
                let ptr = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *const HostWindowState;
                if !ptr.is_null() {
                    drop(Rc::from_raw(ptr));
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    /// Overlay subclass guard preventing unauthorized geometry drift and forwarding syscommands.
    unsafe extern "system" fn overlay_subclass_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        uidsubclass: usize,
        dwrefdata: usize,
    ) -> LRESULT {
        let res = catch_unwind(AssertUnwindSafe(|| {
            overlay_subclass_inner(hwnd, msg, wparam, lparam, uidsubclass, dwrefdata)
        }));
        match res {
            Ok(lr) => lr,
            Err(_) => {
                error!(msg, "Panic caught inside overlay subclass proc");
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
        }
    }

    unsafe fn overlay_subclass_inner(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        uidsubclass: usize,
        dwrefdata: usize,
    ) -> LRESULT {
        let host = HWND(dwrefdata as *mut c_void);

        match msg {
            WM_WINDOWPOSCHANGING => {
                if !is_syncing_overlay() && lparam.0 != 0 {
                    let wp = &mut *(lparam.0 as *mut WINDOWPOS);
                    let nomove = (wp.flags & SWP_NOMOVE) != SET_WINDOW_POS_FLAGS(0);
                    let nosize = (wp.flags & SWP_NOSIZE) != SET_WINDOW_POS_FLAGS(0);
                    if !nomove || !nosize {
                        if !nomove {
                            let mut cur = RECT::default();
                            if GetWindowRect(hwnd, &mut cur).is_ok() {
                                let dx = wp.x - cur.left;
                                let dy = wp.y - cur.top;
                                if dx != 0 || dy != 0 {
                                    let _ = PostMessageW(
                                        Some(host),
                                        WM_APP_OVERLAY_DELTA,
                                        WPARAM(dx as isize as usize),
                                        LPARAM(dy as isize),
                                    );
                                }
                            }
                        } else {
                            let _ = PostMessageW(Some(host), WM_APP_RESYNC, WPARAM(0), LPARAM(0));
                        }
                        wp.flags |= SWP_NOMOVE | SWP_NOSIZE;
                    }
                }
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            WM_SYSCOMMAND => {
                let cmd = (wparam.0 & 0xFFF0) as u32;
                if matches!(
                    cmd,
                    SC_MINIMIZE | SC_MAXIMIZE | SC_RESTORE | SC_MOVE | SC_SIZE
                ) {
                    let _ = PostMessageW(Some(host), WM_SYSCOMMAND, wparam, lparam);
                    return LRESULT(0);
                }
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            WM_DPICHANGED => {
                // Allow tao/WebView2 to update its scale factor under SyncGuard so tao's internal
                // SetWindowPos cannot be misconstrued as a user drag delta, then resync to host.
                let lr = {
                    let _guard = SyncGuard::enter();
                    DefSubclassProc(hwnd, msg, wparam, lparam)
                };
                let _ = PostMessageW(Some(host), WM_APP_RESYNC, WPARAM(0), LPARAM(0));
                lr
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(overlay_subclass_proc), uidsubclass);
                DefSubclassProc(hwnd, msg, wparam, lparam)
            }
            _ => DefSubclassProc(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use tauri::AppHandle;

    use crate::player::{EventBroadcaster, WindowStatePayload};

    pub struct Win32PlayerWindows {
        visible: Arc<AtomicBool>,
    }

    impl Win32PlayerWindows {
        pub fn host_wid(&self) -> i64 {
            0
        }

        pub fn host_hwnd_raw(&self) -> usize {
            0
        }

        pub fn is_visible(&self) -> bool {
            self.visible.load(Ordering::SeqCst)
        }

        pub fn current_window_state(&self) -> WindowStatePayload {
            WindowStatePayload::default()
        }

        pub async fn create_on_main_thread(
            _app: &AppHandle,
            _broadcaster: Arc<EventBroadcaster>,
            _on_close_requested: Arc<dyn Fn() + Send + Sync>,
        ) -> Result<Self, String> {
            Err("Win32PlayerWindows is only supported on Windows".to_string())
        }

        pub async fn show(&self, _app: &AppHandle) -> Result<(), String> {
            Ok(())
        }

        pub async fn mark_overlay_ready(&self, _app: &AppHandle) -> Result<(), String> {
            Ok(())
        }

        pub async fn hide_both(&self, _app: &AppHandle) -> Result<(), String> {
            Ok(())
        }

        pub async fn set_fullscreen(
            &self,
            _app: &AppHandle,
            _enable: Option<bool>,
        ) -> Result<bool, String> {
            Ok(false)
        }

        pub async fn set_topmost(&self, _app: &AppHandle, _topmost: bool) -> Result<bool, String> {
            Ok(false)
        }

        pub fn set_title_nonblocking(&self, _app: &AppHandle, _title: String) {}

        pub async fn destroy_overlay_only(&self, _app: &AppHandle) {}

        pub async fn destroy_in_order(&self, _app: &AppHandle) {}
    }
}

pub use imp::Win32PlayerWindows;
