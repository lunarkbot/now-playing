//! The Settings window: opened from the flyout, shown once its page has set its backdrop.

use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

/// The Settings window's label.
pub const LABEL: &str = "settings";

/// Inside the system title bar, which the design draws 32 px tall in an 880 x 680 window.
const WIDTH: f64 = 880.0;
const HEIGHT: f64 = 648.0;

/// Held while one call opens the window: a second click would otherwise create it twice.
static OPENING: Mutex<()> = Mutex::new(());

/// Brings the Settings window forward, creating it if it is not open.
///
/// # Errors
///
/// A [`tauri::Error`] if the window cannot be created or shown.
pub fn open<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let _opening = OPENING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(window) = app.get_webview_window(LABEL) {
        // Still hidden, it waits for its page to set the backdrop; that page shows it.
        if !window.is_visible()? {
            return Ok(());
        }
        window.unminimize()?;
        window.show()?;
        return window.set_focus();
    }
    // Hidden until the page reports its backdrop (`reveal_window`): a transparent window
    // shown earlier is see-through where Mica is missing.
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::default())
        .title("Now Playing Status")
        .inner_size(WIDTH, HEIGHT)
        .resizable(false)
        .maximizable(false)
        .transparent(true)
        .visible(false)
        .build()?;
    if let Err(error) = window_vibrancy::apply_mica(&window, None) {
        eprintln!("could not put Mica behind the Settings window: {error}");
    }
    Ok(())
}
