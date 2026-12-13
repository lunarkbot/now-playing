//! Commands about the calling window itself.

/// Puts Mica behind the calling window, tinted for `dark`, and reports whether it took:
/// `false` where Mica is unavailable (Windows 10), so the window paints a solid background.
#[tauri::command]
pub fn apply_window_backdrop(window: tauri::WebviewWindow, dark: bool) -> bool {
    window_vibrancy::apply_mica(&window, Some(dark)).is_ok()
}
