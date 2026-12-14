//! Commands about the calling window itself.

use tauri::WebviewWindow;

use crate::flyout;

/// Puts the calling window's backdrop behind it and reports whether it took: Acrylic for the
/// flyout, whose page tints it, Mica tinted for `dark` for the others. `false` where the
/// material is unavailable (Mica on Windows 10), so the window paints a solid background.
#[tauri::command]
pub fn apply_window_backdrop(window: WebviewWindow, dark: bool) -> bool {
    if window.label() == flyout::LABEL {
        window_vibrancy::apply_acrylic(&window, None).is_ok()
    } else {
        window_vibrancy::apply_mica(&window, Some(dark)).is_ok()
    }
}

/// Closes the calling window.
///
/// # Errors
///
/// A [`tauri::Error`] if the window cannot be closed.
#[tauri::command]
pub fn close_window(window: WebviewWindow) -> tauri::Result<()> {
    window.close()
}

/// Shows the calling window once its page has set its backdrop. The flyout is left alone:
/// the tray icon shows it.
///
/// # Errors
///
/// A [`tauri::Error`] if the window cannot be shown.
#[tauri::command]
pub fn reveal_window(window: WebviewWindow) -> tauri::Result<()> {
    if window.label() == flyout::LABEL || window.is_visible()? {
        return Ok(());
    }
    window.show()?;
    window.set_focus()
}
