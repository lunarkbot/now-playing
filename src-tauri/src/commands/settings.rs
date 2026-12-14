//! Commands of the Settings window.

use tauri::{AppHandle, Emitter, Manager, State, async_runtime};

use crate::app_windows;
use crate::settings::{Settings, SettingsError, SettingsPatch, SettingsStore};

/// The event that carries the settings to every window once they change.
const SETTINGS_EVENT: &str = "settings";

/// The settings in force.
#[tauri::command]
pub fn get_settings(store: State<'_, SettingsStore>) -> Settings {
    store.current()
}

/// Applies `patch` to the settings and saves them; returns them as kept.
///
/// # Errors
///
/// A [`SettingsError`] if they are refused or cannot be saved.
// Async, so the file is flushed to disk off the main thread; the store is looked up rather
// than borrowed, since an async command borrowing state expands to code clippy refuses.
#[tauri::command]
pub async fn set_settings(app: AppHandle, patch: SettingsPatch) -> Result<Settings, SettingsError> {
    store(&app)?.update(patch)
}

/// Lets the player `app_id` be shown, or not; returns the settings as kept.
///
/// # Errors
///
/// A [`SettingsError`] if the settings cannot be saved.
#[tauri::command]
pub async fn set_player_allowed(
    app: AppHandle,
    app_id: String,
    allowed: bool,
) -> Result<Settings, SettingsError> {
    store(&app)?.set_player_allowed(&app_id, allowed)
}

/// Forgets the player `app_id` until it is seen again; returns the settings as kept.
///
/// # Errors
///
/// A [`SettingsError`] if the settings cannot be saved.
#[tauri::command]
pub async fn remove_player(app: AppHandle, app_id: String) -> Result<Settings, SettingsError> {
    store(&app)?.remove_player(&app_id)
}

/// Adds the custom emoji `id` to the set; returns the settings as kept.
///
/// # Errors
///
/// A [`SettingsError`] if `id` is not a custom emoji id or the settings cannot be saved.
#[tauri::command]
pub async fn add_emoji(app: AppHandle, id: String) -> Result<Settings, SettingsError> {
    store(&app)?.add_emoji(&id)
}

/// Lets the random modes pick the emoji `id`, or not; returns the settings as kept.
///
/// # Errors
///
/// A [`SettingsError`] if the settings cannot be saved.
#[tauri::command]
pub async fn set_emoji_picked(
    app: AppHandle,
    id: String,
    picked: bool,
) -> Result<Settings, SettingsError> {
    store(&app)?.set_emoji_picked(&id, picked)
}

/// Lets the random modes pick every emoji of the set, or none; returns the settings as kept.
///
/// # Errors
///
/// A [`SettingsError`] if the settings cannot be saved.
#[tauri::command]
pub async fn set_all_emoji_picked(app: AppHandle, picked: bool) -> Result<Settings, SettingsError> {
    store(&app)?.set_all_emoji_picked(picked)
}

/// Makes the emoji `id` the fixed one, or none; returns the settings as kept.
///
/// # Errors
///
/// A [`SettingsError`] if the settings cannot be saved.
#[tauri::command]
pub async fn set_fixed_emoji(
    app: AppHandle,
    id: String,
    chosen: bool,
) -> Result<Settings, SettingsError> {
    store(&app)?.set_fixed_emoji(&id, chosen)
}

/// Takes the emoji `id` out of the set; returns the settings as kept.
///
/// # Errors
///
/// A [`SettingsError`] if the settings cannot be saved.
#[tauri::command]
pub async fn remove_emoji(app: AppHandle, id: String) -> Result<Settings, SettingsError> {
    store(&app)?.remove_emoji(&id)
}

fn store(app: &AppHandle) -> Result<State<'_, SettingsStore>, SettingsError> {
    app.try_state::<SettingsStore>()
        .ok_or(SettingsError::NotLoaded)
}

/// Sends every window the settings each time they change, whoever changed them.
pub fn announce_changes(app: &AppHandle, store: &SettingsStore) {
    let mut changes = store.subscribe();
    let app = app.clone();
    async_runtime::spawn(async move {
        while changes.changed().await.is_ok() {
            let settings = changes.borrow_and_update().clone();
            if let Err(error) = app.emit(SETTINGS_EVENT, settings) {
                eprintln!("could not send the windows the settings: {error}");
            }
        }
    });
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
    app_windows::open(&app, &app_windows::SETTINGS)
}
