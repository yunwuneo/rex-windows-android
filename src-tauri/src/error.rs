pub use rex_core::error::*;

pub fn require_window_label(
    window: &tauri::WebviewWindow,
    allowed: &[&str],
    command: &str,
) -> AppResult<()> {
    let label = window.label();
    if allowed.contains(&label) {
        Ok(())
    } else {
        Err(AppError::forbidden_window(label, command))
    }
}
