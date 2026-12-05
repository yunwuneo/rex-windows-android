//! Window geometry persistence (`window_states`), multi-monitor `rcWork` safe clamping,
//! debounced writes, and `open_settings_window(pane?)` navigation (§3.6, P4-B6).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
};
use tracing::{info, warn};

use crate::error::{now_unix_ms, require_window_label, AppError, AppResult};
use crate::storage::db::{map_sqlite_err, Db};

const DEBOUNCE_DELAY: Duration = Duration::from_millis(400);
const MIN_VISIBLE_INTERSECT_W: i32 = 200;
const MIN_VISIBLE_INTERSECT_H: i32 = 48;

/// Allowlist of all 18 settings panes (6 groups × 18 pages, §3.1).
pub const ALLOWED_SETTINGS_PANES: &[&str] = &[
    "rex-pro",
    "cache",
    "icloud",
    "trakt",
    "playback",
    "picture-sound",
    "controls",
    "ai-subtitles",
    "aggregated-data",
    "modules",
    "interface",
    "episode-reminders",
    "reverse-proxy",
    "self-hosted-subscriptions",
    "pro-licensing",
    "feedback",
    "onboarding",
    "about",
];

pub fn validate_settings_pane(pane: &str) -> AppResult<String> {
    let trimmed = pane.trim();
    if ALLOWED_SETTINGS_PANES.contains(&trimmed) {
        Ok(trimmed.to_string())
    } else {
        Err(AppError::invalid_arg(format!(
            "Unsupported settings pane '{trimmed}'"
        )))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowStateDto {
    pub window_label: String,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
    pub last_settings_pane: Option<String>,
    pub scale_factor_milli: i32,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsNavigateEvent {
    pub pane: String,
}

/// Physical monitor work area (`rcWork`, excluding taskbar).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonitorWorkArea {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub scale_factor: f64,
    pub is_primary: bool,
}

impl MonitorWorkArea {
    pub fn right(&self) -> i32 {
        self.left.saturating_add(self.width)
    }

    pub fn bottom(&self) -> i32 {
        self.top.saturating_add(self.height)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedWindowRect {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClampedWindowRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

/// Returns `true` for Windows minimized sentinel coordinates (e.g. `(-32000, -32000)`).
pub fn is_minimized_sentinel_rect(x: i32, y: i32) -> bool {
    x <= -30_000 || y <= -30_000
}

fn logical_bounds_for_window(window_label: &str) -> ((i32, i32), (i32, i32)) {
    match window_label {
        "settings" => ((760, 540), (1000, 720)),
        "player" => ((480, 300), (1120, 700)),
        _ => ((900, 620), (1360, 880)),
    }
}

fn intersection_size(
    ax: i32,
    ay: i32,
    aw: i32,
    ah: i32,
    m: &MonitorWorkArea,
) -> (i32, i32) {
    let left = ax.max(m.left);
    let top = ay.max(m.top);
    let right = ax.saturating_add(aw).min(m.right());
    let bottom = ay.saturating_add(ah).min(m.bottom());
    ((right - left).max(0), (bottom - top).max(0))
}

/// Pure, testable multi-monitor `rcWork` safe geometry clamper (§3.6, P4-B6):
/// - Verifies intersection with at least one monitor's work area (`w >= 200`, `h >= 48`, `y >= work.top`).
/// - Clamps size within `[min_logical * scale, work.size]`.
/// - Falls back to centering default size inside the primary monitor when off-screen (e.g., disconnected secondary monitor).
pub fn clamp_window_rect_to_monitors(
    window_label: &str,
    saved: Option<&SavedWindowRect>,
    monitors: &[MonitorWorkArea],
) -> Option<ClampedWindowRect> {
    if monitors.is_empty() {
        return None;
    }
    let ((min_w_log, min_h_log), (def_w_log, def_h_log)) = logical_bounds_for_window(window_label);
    let primary = monitors
        .iter()
        .find(|m| m.is_primary)
        .unwrap_or(&monitors[0]);

    if let Some(s) = saved {
        if let (Some(sx), Some(sy)) = (s.x, s.y) {
            if !is_minimized_sentinel_rect(sx, sy) && s.width > 0 && s.height > 0 {
                // Find the monitor with the largest valid intersection.
                let best = monitors
                    .iter()
                    .filter_map(|m| {
                        let (iw, ih) = intersection_size(sx, sy, s.width, s.height, m);
                        if iw >= MIN_VISIBLE_INTERSECT_W
                            && ih >= MIN_VISIBLE_INTERSECT_H
                            && sy >= m.top
                        {
                            Some((i64::from(iw) * i64::from(ih), m))
                        } else {
                            None
                        }
                    })
                    .max_by_key(|(area, _)| *area)
                    .map(|(_, m)| m);

                if let Some(mon) = best {
                    let scale = mon.scale_factor.clamp(0.5, 8.0);
                    let min_w = ((min_w_log as f64) * scale).round() as i32;
                    let min_h = ((min_h_log as f64) * scale).round() as i32;
                    let eff_min_w = min_w.min(mon.width).max(100);
                    let eff_min_h = min_h.min(mon.height).max(100);

                    let width = s.width.clamp(eff_min_w, mon.width.max(eff_min_w));
                    let height = s.height.clamp(eff_min_h, mon.height.max(eff_min_h));

                    let min_x = mon.left.saturating_sub(width).saturating_add(MIN_VISIBLE_INTERSECT_W);
                    let max_x = mon.right().saturating_sub(MIN_VISIBLE_INTERSECT_W).max(min_x);
                    let x = sx.clamp(min_x, max_x);

                    let min_y = mon.top;
                    let max_y = mon.bottom().saturating_sub(MIN_VISIBLE_INTERSECT_H).max(min_y);
                    let y = sy.clamp(min_y, max_y);

                    return Some(ClampedWindowRect {
                        x,
                        y,
                        width,
                        height,
                        maximized: s.maximized,
                    });
                }
            }
        }
    }

    // Fallback: center default size on primary monitor work area.
    let scale = primary.scale_factor.clamp(0.5, 8.0);
    let min_w = ((min_w_log as f64) * scale).round() as i32;
    let min_h = ((min_h_log as f64) * scale).round() as i32;
    let def_w = ((def_w_log as f64) * scale).round() as i32;
    let def_h = ((def_h_log as f64) * scale).round() as i32;

    let eff_min_w = min_w.min(primary.width).max(100);
    let eff_min_h = min_h.min(primary.height).max(100);
    let width = def_w.clamp(eff_min_w, primary.width.max(eff_min_w));
    let height = def_h.clamp(eff_min_h, primary.height.max(eff_min_h));

    let x = primary.left + (primary.width - width).max(0) / 2;
    let y = primary.top + (primary.height - height).max(0) / 2;

    Some(ClampedWindowRect {
        x,
        y,
        width,
        height,
        maximized: saved.is_some_and(|s| s.maximized),
    })
}

/// Enumerate physical monitor work areas (`rcWork`) on Windows via Win32 `EnumDisplayMonitors`.
#[cfg(target_os = "windows")]
pub(crate) fn enumerate_monitor_work_areas() -> Vec<MonitorWorkArea> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

    unsafe extern "system" fn callback(
        hmon: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let out = &mut *(data.0 as *mut Vec<MonitorWorkArea>);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            let mut dpi_x: u32 = 96;
            let mut dpi_y: u32 = 96;
            let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
            let scale = if dpi_x > 0 {
                (dpi_x as f64) / 96.0
            } else {
                1.0
            };
            let rc = info.rcWork;
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            if w > 0 && h > 0 {
                out.push(MonitorWorkArea {
                    left: rc.left,
                    top: rc.top,
                    width: w,
                    height: h,
                    scale_factor: scale,
                    is_primary: (info.dwFlags & MONITORINFOF_PRIMARY) != 0,
                });
            }
        }
        BOOL(1)
    }

    let mut areas: Vec<MonitorWorkArea> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(callback),
            LPARAM((&mut areas as *mut Vec<MonitorWorkArea>) as isize),
        );
    }
    areas
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn enumerate_monitor_work_areas() -> Vec<MonitorWorkArea> {
    Vec::new()
}

#[derive(Debug, Clone)]
struct PendingGeometryUpdate {
    rect: Option<(i32, i32, i32, i32)>,
    maximized: bool,
    scale_factor_milli: i32,
    generation: u64,
}

/// Manages debounced persistence of window geometry to `rex.db::window_states` (§3.6).
#[derive(Clone)]
pub struct WindowGeometryManager {
    db: Db,
    pending: Arc<Mutex<HashMap<String, PendingGeometryUpdate>>>,
}

impl WindowGeometryManager {
    pub fn new(db: Db) -> Self {
        Self {
            db,
            pending: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Capture current window geometry from a Tauri `Moved`/`Resized` event (400ms debounced).
    /// - Skips minimized windows (`IsIconic` / `(-32000, -32000)`).
    /// - Maximized windows update ONLY the `maximized` flag and preserve the last normal rect.
    pub fn record_window_geometry(&self, window: &WebviewWindow) {
        let label = window.label();
        if !matches!(label, "main" | "settings") {
            return;
        }
        if window.is_minimized().unwrap_or(false) {
            return;
        }
        let maximized = window.is_maximized().unwrap_or(false);
        let scale = window.scale_factor().unwrap_or(1.0);
        let scale_milli = ((scale * 1000.0).round() as i32).clamp(500, 8000);

        let rect = if maximized {
            None
        } else {
            let Ok(pos) = window.outer_position() else {
                return;
            };
            let Ok(size) = window.inner_size() else {
                return;
            };
            if is_minimized_sentinel_rect(pos.x, pos.y) || size.width == 0 || size.height == 0 {
                return;
            }
            Some((pos.x, pos.y, size.width as i32, size.height as i32))
        };

        self.record_geometry(label, rect, maximized, scale_milli);
    }

    pub(crate) fn record_player_geometry(&self, rect: (i32, i32, i32, i32), dpi: u32) {
        self.record_geometry(
            "player",
            Some(rect),
            false,
            ((f64::from(dpi) / 96.0) * 1000.0).round() as i32,
        );
    }

    fn record_geometry(
        &self,
        label: &str,
        rect: Option<(i32, i32, i32, i32)>,
        maximized: bool,
        scale_milli: i32,
    ) {
        let gen = {
            let mut map = self.pending.lock().unwrap_or_else(|p| p.into_inner());
            let next_gen = map.get(label).map(|e| e.generation + 1).unwrap_or(1);
            let merged_rect = rect.or_else(|| map.get(label).and_then(|e| e.rect));
            map.insert(
                label.to_string(),
                PendingGeometryUpdate {
                    rect: merged_rect,
                    maximized,
                    scale_factor_milli: scale_milli,
                    generation: next_gen,
                },
            );
            next_gen
        };

        let this = self.clone();
        let lbl = label.to_string();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(DEBOUNCE_DELAY).await;
            let should_flush = {
                let map = this.pending.lock().unwrap_or_else(|p| p.into_inner());
                map.get(&lbl).is_some_and(|e| e.generation == gen)
            };
            if should_flush {
                this.flush_window(&lbl).await;
            }
        });
    }

    pub async fn flush_window(&self, label: &str) {
        let entry = {
            let mut map = self.pending.lock().unwrap_or_else(|p| p.into_inner());
            map.remove(label)
        };
        let Some(upd) = entry else {
            return;
        };
        if let Err(err) = persist_window_geometry_db(
            &self.db,
            label,
            upd.rect,
            upd.maximized,
            upd.scale_factor_milli,
        )
        .await
        {
            warn!(label, error = %err, "Failed persisting window geometry");
        }
    }

    pub async fn flush_all(&self) {
        let entries: Vec<(String, PendingGeometryUpdate)> = {
            let mut map = self.pending.lock().unwrap_or_else(|p| p.into_inner());
            map.drain().collect()
        };
        for (label, upd) in entries {
            let _ = persist_window_geometry_db(
                &self.db,
                &label,
                upd.rect,
                upd.maximized,
                upd.scale_factor_milli,
            )
            .await;
        }
    }
}

pub async fn get_window_state_db(db: &Db, window_label: &str) -> AppResult<Option<WindowStateDto>> {
    let label = window_label.to_string();
    db.read(move |conn| {
        let mut stmt = conn
            .prepare(
                "SELECT window_label, x, y, width, height, maximized, last_settings_pane,
                        scale_factor_milli, updated_at
                 FROM window_states
                 WHERE window_label = ?1",
            )
            .map_err(map_sqlite_err)?;
        let mut rows = stmt.query([&label]).map_err(map_sqlite_err)?;
        if let Some(r) = rows.next().map_err(map_sqlite_err)? {
            Ok(Some(WindowStateDto {
                window_label: r.get(0).map_err(map_sqlite_err)?,
                x: r.get(1).map_err(map_sqlite_err)?,
                y: r.get(2).map_err(map_sqlite_err)?,
                width: r.get(3).map_err(map_sqlite_err)?,
                height: r.get(4).map_err(map_sqlite_err)?,
                maximized: r.get::<_, i64>(5).map_err(map_sqlite_err)? != 0,
                last_settings_pane: r.get(6).map_err(map_sqlite_err)?,
                scale_factor_milli: r.get(7).map_err(map_sqlite_err)?,
                updated_at: r.get(8).map_err(map_sqlite_err)?,
            }))
        } else {
            Ok(None)
        }
    })
    .await
}

/// Persist window geometry while respecting minimized/maximized invariants (§3.6).
pub async fn persist_window_geometry_db(
    db: &Db,
    window_label: &str,
    rect: Option<(i32, i32, i32, i32)>,
    maximized: bool,
    scale_factor_milli: i32,
) -> AppResult<()> {
    if !matches!(window_label, "main" | "settings" | "player") {
        return Ok(());
    }
    if let Some((x, y, w, h)) = rect {
        if is_minimized_sentinel_rect(x, y) || w <= 0 || h <= 0 {
            return Ok(());
        }
    }
    let label = window_label.to_string();
    let scale = scale_factor_milli.clamp(500, 8000);
    let now = now_unix_ms();
    let (_, (def_w, def_h)) = logical_bounds_for_window(window_label);

    db.write(move |tx| {
        let existing: Option<(Option<i32>, Option<i32>, i32, i32)> = tx
            .query_row(
                "SELECT x, y, width, height FROM window_states WHERE window_label = ?1",
                [&label],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .ok();

        match (existing, rect) {
            (Some(_), Some((x, y, w, h))) => {
                tx.execute(
                    "UPDATE window_states
                     SET x = ?1, y = ?2, width = ?3, height = ?4, maximized = ?5,
                         scale_factor_milli = ?6, updated_at = ?7
                     WHERE window_label = ?8",
                    rusqlite::params![x, y, w, h, i32::from(maximized), scale, now, label],
                )
                .map_err(map_sqlite_err)?;
            }
            (Some(_), None) => {
                // Maximized: preserve normal rect, only update maximized flag & scale!
                tx.execute(
                    "UPDATE window_states
                     SET maximized = ?1, scale_factor_milli = ?2, updated_at = ?3
                     WHERE window_label = ?4",
                    rusqlite::params![i32::from(maximized), scale, now, label],
                )
                .map_err(map_sqlite_err)?;
            }
            (None, Some((x, y, w, h))) => {
                tx.execute(
                    "INSERT INTO window_states (
                        window_label, x, y, width, height, maximized, last_settings_pane,
                        scale_factor_milli, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7, ?8)",
                    rusqlite::params![label, x, y, w, h, i32::from(maximized), scale, now],
                )
                .map_err(map_sqlite_err)?;
            }
            (None, None) => {
                tx.execute(
                    "INSERT INTO window_states (
                        window_label, x, y, width, height, maximized, last_settings_pane,
                        scale_factor_milli, updated_at
                     ) VALUES (?1, NULL, NULL, ?2, ?3, ?4, NULL, ?5, ?6)",
                    rusqlite::params![label, def_w, def_h, i32::from(maximized), scale, now],
                )
                .map_err(map_sqlite_err)?;
            }
        }
        Ok(())
    })
    .await
}

/// Apply saved & multi-monitor-clamped geometry to a Tauri window before showing it (§3.6).
pub async fn apply_saved_window_state(db: &Db, window: &WebviewWindow) {
    let label = window.label();
    let saved = get_window_state_db(db, label).await.ok().flatten();
    let saved_rect = saved.as_ref().map(|s| SavedWindowRect {
        x: s.x,
        y: s.y,
        width: s.width,
        height: s.height,
        maximized: s.maximized,
    });

    let mut monitors = enumerate_monitor_work_areas();
    if monitors.is_empty() {
        if let Ok(tauri_mons) = window.available_monitors() {
            let primary_name = window
                .primary_monitor()
                .ok()
                .flatten()
                .and_then(|m| m.name().cloned());
            for (idx, m) in tauri_mons.into_iter().enumerate() {
                let pos = m.position();
                let size = m.size();
                let is_primary = primary_name
                    .as_ref()
                    .is_some_and(|pn| m.name() == Some(pn))
                    || idx == 0;
                monitors.push(MonitorWorkArea {
                    left: pos.x,
                    top: pos.y,
                    width: size.width as i32,
                    height: size.height as i32,
                    scale_factor: m.scale_factor(),
                    is_primary,
                });
            }
        }
    }

    if let Some(clamped) = clamp_window_rect_to_monitors(label, saved_rect.as_ref(), &monitors) {
        let _ = window.set_size(PhysicalSize::new(
            clamped.width.max(100) as u32,
            clamped.height.max(100) as u32,
        ));
        let _ = window.set_position(PhysicalPosition::new(clamped.x, clamped.y));
        if clamped.maximized {
            let _ = window.maximize();
        }
    }
}

static SETTINGS_CREATING: AtomicBool = AtomicBool::new(false);

struct SettingsCreateGuard;
impl Drop for SettingsCreateGuard {
    fn drop(&mut self) {
        SETTINGS_CREATING.store(false, Ordering::SeqCst);
    }
}

/// Open or focus the dedicated singleton `settings` window, optionally navigating to `pane`.
#[tauri::command]
pub async fn open_settings_window(
    app: AppHandle,
    window: WebviewWindow,
    db: State<'_, Db>,
    geom: State<'_, WindowGeometryManager>,
    pane: Option<String>,
) -> AppResult<()> {
    require_window_label(&window, &["main", "settings", "player"], "open_settings_window")?;
    let validated_pane = pane
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(validate_settings_pane)
        .transpose()?;

    if let Some(settings_win) = app.get_webview_window("settings") {
        settings_win
            .show()
            .map_err(|e| AppError::non_retryable("window.showFailed", e.to_string()))?;
        settings_win
            .unminimize()
            .map_err(|e| AppError::non_retryable("window.showFailed", e.to_string()))?;
        settings_win
            .set_focus()
            .map_err(|e| AppError::non_retryable("window.focusFailed", e.to_string()))?;
        if let Some(p) = validated_pane {
            let _ = app.emit_to("settings", "settings://navigate", SettingsNavigateEvent { pane: p });
        }
        return Ok(());
    }

    if SETTINGS_CREATING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Ok(());
    }
    let _guard = SettingsCreateGuard;

    if let Some(settings_win) = app.get_webview_window("settings") {
        settings_win
            .show()
            .map_err(|e| AppError::non_retryable("window.showFailed", e.to_string()))?;
        settings_win
            .unminimize()
            .map_err(|e| AppError::non_retryable("window.showFailed", e.to_string()))?;
        settings_win
            .set_focus()
            .map_err(|e| AppError::non_retryable("window.focusFailed", e.to_string()))?;
        if let Some(p) = validated_pane {
            let _ = app.emit_to("settings", "settings://navigate", SettingsNavigateEvent { pane: p });
        }
        return Ok(());
    }

    let url_str = match validated_pane {
        Some(ref p) => format!("index.html?window=settings&pane={p}"),
        None => "index.html?window=settings".to_string(),
    };

    let settings_win = WebviewWindowBuilder::new(&app, "settings", WebviewUrl::App(url_str.into()))
        .title("Rex Settings")
        .inner_size(1000.0, 720.0)
        .min_inner_size(760.0, 540.0)
        .resizable(true)
        .visible(false)
        .center()
        .build()
        .map_err(|e| AppError::non_retryable("window.createFailed", e.to_string()))?;

    apply_saved_window_state(&db, &settings_win).await;

    let geom_clone = geom.inner().clone();
    let win_clone = settings_win.clone();
    settings_win.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            geom_clone.record_window_geometry(&win_clone);
        }
        WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
            let g = geom_clone.clone();
            tauri::async_runtime::spawn(async move {
                g.flush_window("settings").await;
            });
        }
        _ => {}
    });

    let _ = settings_win.show();
    let _ = settings_win.set_focus();

    info!("Created settings window with clamped saved geometry");
    Ok(())
}

#[tauri::command]
pub async fn window_get_state(
    window: WebviewWindow,
    db: State<'_, Db>,
) -> AppResult<Option<WindowStateDto>> {
    require_window_label(&window, &["main", "settings"], "window_get_state")?;
    get_window_state_db(&db, window.label()).await
}

#[tauri::command]
pub async fn window_save_settings_pane(
    window: WebviewWindow,
    db: State<'_, Db>,
    pane: String,
) -> AppResult<()> {
    require_window_label(&window, &["settings"], "window_save_settings_pane")?;
    let valid_pane = validate_settings_pane(&pane)?;
    let now = now_unix_ms();
    db.write(move |tx| {
        tx.execute(
            "INSERT INTO window_states (
                window_label, x, y, width, height, maximized, last_settings_pane,
                scale_factor_milli, updated_at
             ) VALUES ('settings', NULL, NULL, 1000, 720, 0, ?1, 1000, ?2)
             ON CONFLICT(window_label) DO UPDATE SET
                last_settings_pane = excluded.last_settings_pane,
                updated_at = excluded.updated_at",
            rusqlite::params![valid_pane, now],
        )
        .map_err(map_sqlite_err)?;
        Ok(())
    })
    .await
}
