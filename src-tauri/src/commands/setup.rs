//! Commands of the setup wizard.

use std::process::Command;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tauri::async_runtime::{self, JoinHandle};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow, WindowEvent};

use crate::app_windows;
use crate::emoji_access;
use crate::engine::{Engine, ForgetError};
use crate::listening::retry_delay;
use crate::setup::{
    self, BotProfile, BusinessCheck, OwnerSearch, OwnerStatus, Person, TokenCheckError,
};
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

    /// Starts reading updates for the search with `token`, unless reading already; the reads
    /// stop when `window` closes.
    fn ensure_polling(
        &self,
        app: &AppHandle,
        window: &WebviewWindow,
        token: &BotToken,
    ) -> Result<(), TokenCheckError> {
        let mut poller = self.poller.lock().unwrap_or_else(PoisonError::into_inner);
        if poller.is_some() {
            return Ok(());
        }
        *poller = Some(async_runtime::spawn(search_owner(
            app.clone(),
            Bot::new(token)?,
            token.bot(),
            Arc::clone(&self.search),
        )));
        let app = app.clone();
        window.on_window_event(move |event| {
            if matches!(event, WindowEvent::Destroyed) {
                app.state::<OwnerWatch>().stop();
            }
        });
        Ok(())
    }
}

/// Sends the Owner step `status`.
fn send(app: &AppHandle, status: &OwnerStatus) {
    if let Err(error) = app.emit_to(app_windows::WIZARD.label, OWNER_EVENT, status) {
        eprintln!("could not send the owner status: {error}");
    }
}

/// Reads `mine`'s updates into `search` until stopped or the search is for another bot,
/// sending the Owner step each change.
async fn search_owner(
    app: AppHandle,
    bot: Bot,
    mine: UserId,
    search: Arc<Mutex<Option<OwnerSearch>>>,
) {
    let lock = || search.lock().unwrap_or_else(PoisonError::into_inner);
    // A stopped reader may still finish a read: it must not land in another bot's search.
    let ours = |search: &OwnerSearch| search.bot() == mine;
    let mut shown = None;
    // After a failure, a call that returns at once tells whether Telegram is back; a long
    // poll would keep the error up for its whole wait.
    let mut recovering = lock()
        .as_ref()
        .is_some_and(|search| search.status().problem.is_some());
    loop {
        let Some(offset) = lock().as_ref().filter(|s| ours(s)).map(OwnerSearch::offset) else {
            return;
        };
        let wait = if recovering {
            Duration::ZERO
        } else {
            SEARCH_POLL
        };
        let polled = bot.get_updates(offset, wait).await;
        recovering = polled.is_err();
        let delay = polled
            .as_ref()
            .err()
            .map(|error| retry_delay(SEARCH_RETRY, error));
        {
            let mut guard = lock();
            let Some(search) = guard.as_mut().filter(|s| ours(s)) else {
                return;
            };
            match polled {
                Ok(batch) => search.take(batch),
                Err(error) => search.fail(error.into()),
            }
            let status = search.status();
            // Sent under the lock: a status read before a confirmation or a rejection must
            // not reach the window after it.
            if shown.as_ref() != Some(&status) {
                send(&app, &status);
                shown = Some(status);
            }
        }
        if let Some(delay) = delay {
            tokio::time::sleep(delay).await;
        }
    }
}

// Reached through the app: an async command with a borrowed `State` expands to a panicking
// branch the lints refuse.
fn owner_watch(app: &AppHandle) -> Result<State<'_, OwnerWatch>, TokenCheckError> {
    app.try_state::<OwnerWatch>()
        .ok_or(TokenCheckError::Internal)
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

/// Checks `token` with Telegram, stores it in the Credential Manager and starts the engine
/// over with it; returns its bot. A running engine puts the user's own profile back first.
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
    // Reads with the old token would go on; the Owner step starts them again with this one.
    if let Some(watch) = app.try_state::<OwnerWatch>() {
        watch.stop();
    }
    if let Some(engine) = app.try_state::<Engine>() {
        engine.restart().await;
    }
    Ok(profile)
}

/// Puts the user's own bio and emoji status back, then forgets the stored token and the
/// owner: the app waits for setup again.
///
/// # Errors
///
/// A [`TokenCheckError`] if the profile cannot be put back yet (the token is kept then), or
/// the token or the state cannot be changed.
#[tauri::command]
pub async fn forget_token(app: AppHandle) -> Result<(), TokenCheckError> {
    let engine = app.try_state::<Engine>().ok_or(TokenCheckError::Internal)?;
    let forgotten = engine.forget().await.map_err(|error| {
        eprintln!("could not forget the token: {error}");
        match error {
            ForgetError::Restore(problem) => {
                TokenCheckError::of_engine(problem).unwrap_or(TokenCheckError::Internal)
            }
            ForgetError::Token(_) | ForgetError::State(_) | ForgetError::Ended => {
                TokenCheckError::Internal
            }
        }
    })?;
    // Only now: with the token kept, an Owner step open goes on looking. A token stored
    // meanwhile is the wizard's, whose search goes on too.
    if forgotten && let Some(watch) = app.try_state::<OwnerWatch>() {
        watch.stop();
        *watch.search() = None;
    }
    Ok(())
}

/// The owner bound to the stored token's bot; `None` while none is.
///
/// # Errors
///
/// A [`TokenCheckError`] if the Credential Manager or the state cannot be read.
#[tauri::command]
pub async fn bound_owner() -> Result<Option<Person>, TokenCheckError> {
    let token = match BotToken::load() {
        Ok(Some(token)) => token,
        Ok(None) | Err(TokenError::StoredMalformed) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let state = StateFile::in_app_data()?.load()?;
    Ok(state
        .owner
        .as_ref()
        .filter(|_| state.bot == Some(token.bot()))
        .map(Person::from))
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
pub async fn watch_owner(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<OwnerStatus, TokenCheckError> {
    let watch = owner_watch(&app)?;
    let token = stored_token()?;
    let state = StateFile::in_app_data()?.load()?;
    let same_bot = state.bot == Some(token.bot());
    if let Some(owner) = state.owner.as_ref().filter(|_| same_bot) {
        // A search for another bot would send its status over this one.
        watch.stop();
        *watch.search() = None;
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
    watch.ensure_polling(&app, &window, &token)?;
    Ok(status)
}

/// "Not me": turns down who sent `/start`, for the rest of the setup.
#[tauri::command]
pub fn reject_owner(app: AppHandle, id: UserId, watch: State<'_, OwnerWatch>) -> OwnerStatus {
    let mut search = watch.search();
    let status = search
        .as_mut()
        .map_or_else(OwnerStatus::bound_to_nobody, |search| {
            search.reject(id);
            search.status()
        });
    send(&app, &status);
    status
}

/// "Yes, that's me": binds who sent `/start` as the owner, stops the wait and has the engine
/// start.
///
/// # Errors
///
/// A [`TokenCheckError`] if `id` is not the candidate shown, or the owner cannot be saved;
/// nothing is bound then, and the wait goes on.
#[tauri::command]
pub async fn confirm_owner(
    app: AppHandle,
    window: WebviewWindow,
    id: UserId,
) -> Result<OwnerStatus, TokenCheckError> {
    let watch = owner_watch(&app)?;
    let token = stored_token()?;
    let user = watch
        .search()
        .as_ref()
        .filter(|search| search.bot() == token.bot())
        .and_then(|search| search.confirm(id).cloned())
        .ok_or(TokenCheckError::Internal)?;
    // Before the engine starts: it reads updates too.
    watch.stop();
    let (offset, connection) = watch
        .search()
        .as_ref()
        .filter(|search| search.bot() == token.bot())
        .map_or((None, None), |search| {
            (search.offset(), search.connection_of(user.id).cloned())
        });
    let file = StateFile::in_app_data()?;
    let owner = match setup::bind(&file, token.bot(), &user, offset, connection) {
        Ok(owner) => owner,
        Err(error) => {
            eprintln!("could not bind the owner: {error}");
            watch.ensure_polling(&app, &window, &token)?;
            return Err(error.into());
        }
    };
    let status = OwnerStatus::bound(&owner);
    {
        let mut search = watch.search();
        *search = None;
        send(&app, &status);
    }
    if let Some(engine) = app.try_state::<Engine>() {
        engine.retry();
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
    open_chat(&Bot::new(&stored_token()?)?).await
}

/// Opens the chat with `bot` in Telegram, through the user's browser.
async fn open_chat(bot: &Bot) -> Result<(), TokenCheckError> {
    let profile = setup::profile(bot).await?;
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

/// Sends the owner the button that opens the Mini App, then opens the chat with the bot.
///
/// # Errors
///
/// A [`TokenCheckError`] if no token or owner is stored, Telegram does not take the message,
/// or the browser cannot be started.
#[tauri::command]
pub async fn request_emoji_access() -> Result<(), TokenCheckError> {
    let token = stored_token()?;
    let state = StateFile::in_app_data()?.load()?;
    let owner = state
        .owner
        .filter(|_| state.bot == Some(token.bot()))
        .ok_or(TokenCheckError::Internal)?;
    let bot = Bot::new(&token)?;
    emoji_access::request(&bot, owner.id).await?;
    open_chat(&bot).await
}

/// Whether the owner allowed the bot to set their emoji status, as the engine last heard.
///
/// # Errors
///
/// A [`TokenCheckError`] if no token is stored, the state cannot be read, or, while no grant
/// is known, the engine cannot hear Telegram.
#[tauri::command]
pub async fn emoji_access_granted(app: AppHandle) -> Result<bool, TokenCheckError> {
    let token = stored_token()?;
    let state = StateFile::in_app_data()?.load()?;
    let granted = state.bot == Some(token.bot()) && state.emoji_status_granted;
    if !granted && let Some(engine) = app.try_state::<Engine>() {
        // Asked every few seconds: no `retry` here, which would cut a rate limit's wait short.
        if let Some(error) = engine
            .updates_problem()
            .and_then(TokenCheckError::of_engine)
        {
            return Err(error);
        }
    }
    Ok(granted)
}

/// What the Business step shows: the owner's connection as Telegram has it now. With `retry`,
/// the engine's reads, failing, try again at once: only for the user's own click, since the
/// step asks every few seconds and would cut a rate limit's wait short.
///
/// # Errors
///
/// A [`TokenCheckError`] if no token is stored, the state cannot be read, Telegram does not
/// answer, or, while no connection is known, the engine cannot hear Telegram.
#[tauri::command]
pub async fn check_business(app: AppHandle, retry: bool) -> Result<BusinessCheck, TokenCheckError> {
    let token = stored_token()?;
    let state = StateFile::in_app_data()?.load()?;
    if state.bot != Some(token.bot()) {
        return Ok(BusinessCheck::of(None));
    }
    if state.business.is_none()
        && let Some(engine) = app.try_state::<Engine>()
    {
        // A new connection comes only through the engine's reads: "No" would hide why.
        if let Some(error) = engine
            .updates_problem()
            .and_then(TokenCheckError::of_engine)
        {
            if retry {
                engine.retry();
            }
            return Err(error);
        }
    }
    setup::check_business(&Bot::new(&token)?, &state).await
}
