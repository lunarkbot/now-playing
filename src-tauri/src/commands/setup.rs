//! Commands of the setup wizard.

use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tauri::async_runtime::{self, JoinHandle};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow, WindowEvent};

use crate::app_windows;
use crate::engine::Engine;
use crate::setup::{self, BotProfile, OwnerSearch, OwnerStatus, TokenCheckError};
use crate::state::StateFile;
use crate::telegram::{Bot, UserId};
use crate::token::{BotToken, TokenError};

/// The event the Owner step hears its status as.
const OWNER_EVENT: &str = "owner";

/// How long one read of updates waits for a `/start`.
const SEARCH_POLL: Duration = Duration::from_secs(30);

/// How long the search waits after a failed read before it reads again.
const SEARCH_RETRY: Duration = Duration::from_secs(5);

/// The wait for the owner's `/start` while the wizard is open; managed by the app.
#[derive(Default)]
pub struct OwnerWatch {
    search: Arc<Mutex<Option<OwnerSearch>>>,
    /// Reads updates for the search. Stopped before the engine starts: a second `getUpdates`
    /// caller on the same bot cuts the first one off with 409 Conflict.
    poller: Mutex<Option<JoinHandle<()>>>,
}

impl OwnerWatch {
    fn search(&self) -> std::sync::MutexGuard<'_, Option<OwnerSearch>> {
        self.search.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Stops reading updates; the search, and whom it turned down, stay.
    fn stop(&self) {
        if let Some(poller) = self
            .poller
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            poller.abort();
        }
    }
}

/// Reads updates into `search` until stopped, sending the Owner step each change.
async fn search_owner(app: AppHandle, bot: Bot, search: Arc<Mutex<Option<OwnerSearch>>>) {
    let lock = || search.lock().unwrap_or_else(PoisonError::into_inner);
    let mut shown = None;
    loop {
        let Some(offset) = lock().as_ref().map(OwnerSearch::offset) else {
            return;
        };
        let polled = bot.get_updates(offset, SEARCH_POLL).await;
        let status = {
            let mut guard = lock();
            let Some(search) = guard.as_mut() else {
                return;
            };
            match polled {
                Ok(batch) => search.take(batch),
                Err(error) => search.fail(error.into()),
            }
            search.status()
        };
        let failed = status.problem.is_some();
        if shown.as_ref() != Some(&status) {
            if let Err(error) = app.emit(OWNER_EVENT, &status) {
                eprintln!("could not send the owner status: {error}");
            }
            shown = Some(status);
        }
        if failed {
            tokio::time::sleep(SEARCH_RETRY).await;
        }
    }
}

/// The stored token; the Owner step comes after it is stored.
fn stored_token() -> Result<BotToken, TokenCheckError> {
    BotToken::load()?.ok_or(TokenCheckError::NotAToken)
}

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

/// What the Owner step shows; starts waiting for the owner's `/start` while none is bound.
/// The wait stops when the calling window closes.
///
/// # Errors
///
/// A [`TokenCheckError`] if no token is stored, or the state or the token cannot be read.
#[tauri::command]
pub fn watch_owner(
    app: AppHandle,
    window: WebviewWindow,
    watch: State<'_, OwnerWatch>,
) -> Result<OwnerStatus, TokenCheckError> {
    let token = stored_token()?;
    let state = StateFile::in_app_data()?.load()?;
    let same_bot = state.bot == Some(token.bot());
    if let Some(owner) = state.owner.as_ref().filter(|_| same_bot) {
        return Ok(OwnerStatus::bound(owner));
    }
    let status = {
        let mut search = watch.search();
        if search
            .as_ref()
            .is_none_or(|search| search.bot() != token.bot())
        {
            // Another bot: the reads for the old one stop with its search.
            watch.stop();
            let offset = state.update_offset.filter(|_| same_bot);
            *search = Some(OwnerSearch::new(token.bot(), offset));
        }
        search
            .as_ref()
            .map_or_else(OwnerStatus::bound_to_nobody, OwnerSearch::status)
    };
    let mut poller = watch.poller.lock().unwrap_or_else(PoisonError::into_inner);
    if poller.is_none() {
        let bot = Bot::new(&token)?;
        *poller = Some(async_runtime::spawn(search_owner(
            app.clone(),
            bot,
            Arc::clone(&watch.search),
        )));
        window.on_window_event(move |event| {
            if matches!(event, WindowEvent::Destroyed) {
                app.state::<OwnerWatch>().stop();
            }
        });
    }
    Ok(status)
}

/// "Not me": turns down who sent `/start`, for the rest of the setup.
#[tauri::command]
pub fn reject_owner(app: AppHandle, id: UserId, watch: State<'_, OwnerWatch>) -> OwnerStatus {
    let status = watch
        .search()
        .as_mut()
        .map_or_else(OwnerStatus::bound_to_nobody, |search| {
            search.reject(id);
            search.status()
        });
    if let Err(error) = app.emit(OWNER_EVENT, &status) {
        eprintln!("could not send the owner status: {error}");
    }
    status
}

/// "Yes, that's me": binds who sent `/start` as the owner, stops the wait and has the engine
/// start.
///
/// # Errors
///
/// A [`TokenCheckError`] if `id` is not the candidate shown, or the owner cannot be saved;
/// nothing is bound then.
#[tauri::command]
pub fn confirm_owner(
    app: AppHandle,
    id: UserId,
    watch: State<'_, OwnerWatch>,
) -> Result<OwnerStatus, TokenCheckError> {
    let token = stored_token()?;
    let (user, offset) = {
        let search = watch.search();
        let search = search
            .as_ref()
            .filter(|search| search.bot() == token.bot())
            .ok_or(TokenCheckError::Internal)?;
        let user = search
            .confirm(id)
            .cloned()
            .ok_or(TokenCheckError::Internal)?;
        (user, search.offset())
    };
    // Before the engine starts: it reads updates too.
    watch.stop();
    let owner = setup::bind(&StateFile::in_app_data()?, token.bot(), &user, offset)?;
    *watch.search() = None;
    if let Some(engine) = app.try_state::<Engine>() {
        engine.retry();
    }
    let status = OwnerStatus::bound(&owner);
    if let Err(error) = app.emit(OWNER_EVENT, &status) {
        eprintln!("could not send the owner status: {error}");
    }
    Ok(status)
}

/// Opens the bot's page, `https://t.me/<username>`, in the default browser.
///
/// # Errors
///
/// A [`TokenCheckError`] if the bot cannot be asked for its username, or the browser cannot
/// be started.
#[tauri::command]
pub async fn open_bot() -> Result<(), TokenCheckError> {
    let token = stored_token()?;
    let profile = setup::profile(&Bot::new(&token)?).await?;
    let link = profile
        .username
        .as_deref()
        .and_then(setup::bot_link)
        .ok_or(TokenCheckError::Internal)?;
    // Explorer hands a URL to its default handler. Its exit code is 1 even when it did.
    let started =
        async_runtime::spawn_blocking(move || Command::new("explorer.exe").arg(link).status())
            .await;
    match started {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(error)) => {
            eprintln!("could not start the browser: {error}");
            Err(TokenCheckError::Internal)
        }
        Err(error) => {
            eprintln!("could not start the browser: {error}");
            Err(TokenCheckError::Internal)
        }
    }
}
