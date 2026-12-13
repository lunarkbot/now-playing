//! Commands of the setup wizard.

use tauri::{AppHandle, Manager};

use crate::app_windows;
use crate::engine::Engine;
use crate::setup::{self, BotProfile, TokenCheckError};
use crate::telegram::Bot;
use crate::token::{BotToken, TokenError};

/// The bot `token` belongs to, asked of Telegram; nothing is stored.
///
/// # Errors
///
/// A [`TokenCheckError`] if `token` is no bot token, or Telegram does not answer with its bot.
#[tauri::command]
pub async fn check_token(token: String) -> Result<BotProfile, TokenCheckError> {
    let token = BotToken::parse(&token)?;
    setup::profile(&Bot::new(&token)?).await
}

/// The bot of the token stored in the Credential Manager; `None` if none is stored.
///
/// # Errors
///
/// A [`TokenCheckError`] if the Credential Manager fails or Telegram does not answer.
#[tauri::command]
pub async fn stored_bot() -> Result<Option<BotProfile>, TokenCheckError> {
    let token = match BotToken::load() {
        Ok(Some(token)) => token,
        // A stored text that is no token is as good as none: the wizard asks for one.
        Ok(None) | Err(TokenError::StoredMalformed) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    setup::profile(&Bot::new(&token)?).await.map(Some)
}

/// Checks `token` with Telegram, stores it in the Credential Manager and has an engine waiting
/// for setup try to start with it; returns its bot. A running engine keeps its token.
///
/// # Errors
///
/// A [`TokenCheckError`] if the token is not taken; nothing is stored then.
#[tauri::command]
pub async fn save_token(app: AppHandle, token: String) -> Result<BotProfile, TokenCheckError> {
    let token = BotToken::parse(&token)?;
    // Checked again here: only a token Telegram knows is kept.
    let profile = setup::profile(&Bot::new(&token)?).await?;
    token.store()?;
    if let Some(engine) = app.try_state::<Engine>() {
        engine.retry();
    }
    Ok(profile)
}

/// Opens the setup wizard, or brings it forward.
///
/// # Errors
///
/// A [`tauri::Error`] if the window cannot be created or shown.
// Async on purpose: a sync command runs on the main thread, where creating a webview window
// deadlocks on Windows.
#[tauri::command]
pub async fn open_setup(app: AppHandle) -> tauri::Result<()> {
    app_windows::open(&app, &app_windows::WIZARD)
}
