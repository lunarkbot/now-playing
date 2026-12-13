//! The Settings and setup windows: opened on request, shown once their page has set its
//! backdrop.

use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};

/// A window the app opens on request.
pub struct AppWindow {
    /// The label, which the page reads to know which view to draw.
    pub label: &'static str,
    /// The title in the system title bar.
    pub title: &'static str,
    /// The inner width, in logical pixels.
    pub width: f64,
    /// The inner height, in logical pixels: the design's height without its 32 px title bar.
    pub height: f64,
}

/// The Settings window, 880 x 680 in the design.
pub const SETTINGS: AppWindow = AppWindow {
    label: "settings",
    title: "Now Playing Status",
    width: 880.0,
    height: 648.0,
};

/// The setup wizard, 600 x 580 in the design.
pub const WIZARD: AppWindow = AppWindow {
    label: "wizard",
    title: "Set up Now Playing Status",
    width: 600.0,
    height: 548.0,
};

/// Held while one call opens a window: a second click would otherwise create it twice.
static OPENING: Mutex<()> = Mutex::new(());

/// Brings `window` forward, creating it if it is not open.
///
/// # Errors
///
/// A [`tauri::Error`] if the window cannot be created or shown.
pub fn open<R: Runtime>(app: &AppHandle<R>, window: &AppWindow) -> tauri::Result<()> {
    let _opening = OPENING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(open) = app.get_webview_window(window.label) {
        // Still hidden, it waits for its page to set the backdrop; that page shows it.
        if !open.is_visible()? {
            return Ok(());
        }
        open.unminimize()?;
        open.show()?;
        return open.set_focus();
    }
    // Hidden until the page reports its backdrop (`reveal_window`): a transparent window
    // shown earlier is see-through where Mica is missing.
    let created = WebviewWindowBuilder::new(app, window.label, WebviewUrl::default())
        .title(window.title)
        .inner_size(window.width, window.height)
        .resizable(false)
        .maximizable(false)
        .transparent(true)
        .visible(false)
        .build()?;
    if let Err(error) = window_vibrancy::apply_mica(&created, None) {
        eprintln!(
            "could not put Mica behind the {} window: {error}",
            window.label
        );
    }
    Ok(())
}
