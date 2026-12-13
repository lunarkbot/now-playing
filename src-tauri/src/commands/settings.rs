//! Commands of the Settings window.

use tauri::{AppHandle, Emitter, State};

use crate::settings::{Settings, SettingsError, SettingsStore};
use crate::settings_window;

/// The event that carries the settings to every window once they change.
const SETTINGS_EVENT: &str = "settings";

/// The settings in force.
#[tauri::command]
pub fn get_settings(store: State<'_, SettingsStore>) -> Settings {
    store.current()
}

/// Checks, saves and applies `settings`, and tells every window; returns them as kept.
///
/// # Errors
///
/// A [`SettingsError`] if they are refused or cannot be saved.
#[tauri::command]
pub fn set_settings(
    app: AppHandle,
    store: State<'_, SettingsStore>,
    settings: Settings,
) -> Result<Settings, SettingsError> {
    let kept = store.set(settings)?;
    if let Err(error) = app.emit(SETTINGS_EVENT, &kept) {
        eprintln!("could not send the windows the settings: {error}");
    }
    Ok(kept)
}

/// Opens the Settings window, or brings it forward.
///
/// # Errors
///
/// A [`tauri::Error`] if the window cannot be created or shown.
// Async on purpose: a sync command runs on the main thread, where creating a webview window
// deadlocks on Windows and freezes every later command.
#[tauri::command]
pub async fn open_settings(app: AppHandle) -> tauri::Result<()> {
    settings_window::open(&app)
}
