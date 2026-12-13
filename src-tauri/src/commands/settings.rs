//! Commands of the Settings window.

use tauri::{AppHandle, Emitter, Manager, State};

use crate::settings::{Settings, SettingsError, SettingsPatch, SettingsStore};
use crate::settings_window;

/// The event that carries the settings to every window once they change.
const SETTINGS_EVENT: &str = "settings";

/// The settings in force.
#[tauri::command]
pub fn get_settings(store: State<'_, SettingsStore>) -> Settings {
    store.current()
}

/// Applies `patch` to the settings, saves them and tells every window; returns them as kept.
///
/// # Errors
///
/// A [`SettingsError`] if they are refused or cannot be saved.
// Async, so the file is flushed to disk off the main thread; the store is looked up rather
// than borrowed, since an async command borrowing state expands to code clippy refuses.
#[tauri::command]
pub async fn set_settings(app: AppHandle, patch: SettingsPatch) -> Result<Settings, SettingsError> {
    let store = app
        .try_state::<SettingsStore>()
        .ok_or(SettingsError::NotLoaded)?;
    store.update(patch, |kept| {
        if let Err(error) = app.emit(SETTINGS_EVENT, kept) {
            eprintln!("could not send the windows the settings: {error}");
        }
    })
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
