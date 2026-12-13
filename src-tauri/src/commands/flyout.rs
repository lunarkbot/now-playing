//! Commands of the tray flyout.

use tauri::{AppHandle, State, WebviewWindow};

use crate::engine::Engine;
use crate::flyout;
use crate::snapshot::Snapshot;

/// The engine's snapshot now; later ones arrive as the `snapshot` event.
#[tauri::command]
pub fn get_snapshot(engine: State<'_, Engine>) -> Snapshot {
    engine.snapshot().borrow().clone()
}

/// Pauses broadcasting, putting the user's own bio back, or resumes it.
#[tauri::command]
pub fn set_broadcasting_paused(engine: State<'_, Engine>, paused: bool) {
    engine.set_paused(paused);
}

/// Tries again at once what failed.
#[tauri::command]
pub fn retry(engine: State<'_, Engine>) {
    engine.retry();
}

/// Sizes the flyout to its page, `height` logical pixels tall. Other windows are left alone.
///
/// # Errors
///
/// A [`tauri::Error`] if the window cannot be resized or moved.
#[tauri::command]
pub fn fit_flyout(window: WebviewWindow, height: f64) -> tauri::Result<()> {
    if window.label() != flyout::LABEL || !height.is_finite() || height <= 0.0 {
        return Ok(());
    }
    flyout::fit(&window, height)
}

/// Quits the app; the user's own bio comes back first.
#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}
