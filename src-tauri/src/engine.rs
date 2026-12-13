//! The engine: follows the allowed players and the bot for the life of the app, and keeps the
//! owner's bio in step with what plays.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tauri::async_runtime;
use tokio::sync::{mpsc, oneshot};
use tokio::time::MissedTickBehavior;

use crate::listening::{Change, Listening, Pacer, next_change};
use crate::media::smtc::{MediaError, Smtc};
use crate::media::{AllowList, now_playing};
use crate::profile;
use crate::state::{State, StateError, StateFile};
use crate::telegram::{Bot, TelegramError, Update};
use crate::token::{BotToken, TokenError};
use crate::updates::{self, Event};

/// How often the media sessions are read.
const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// How long Telegram holds a `getUpdates` call open waiting for an update.
const LONG_POLL: Duration = Duration::from_secs(30);

/// How long to wait after a failed `getUpdates` before calling again.
const UPDATES_RETRY: Duration = Duration::from_secs(30);

/// How long quitting waits for the user's own profile to come back. A restore that misses it
/// is made on the next start.
const STOP_TIMEOUT: Duration = Duration::from_secs(5);

/// The engine could not start.
#[derive(Debug, thiserror::Error)]
enum StartError {
    #[error("no bot token is stored")]
    NoToken,
    #[error(transparent)]
    Token(#[from] TokenError),
    #[error(transparent)]
    Telegram(#[from] TelegramError),
    #[error(transparent)]
    State(#[from] StateError),
    #[error(transparent)]
    Media(#[from] MediaError),
}

enum Command {
    /// Put the user's own profile back, answer, and stop.
    Stop(oneshot::Sender<()>),
}

/// A handle to the running engine.
pub struct Engine {
    commands: mpsc::Sender<Command>,
    stopping: AtomicBool,
}

impl Engine {
    /// Starts the engine on Tauri's async runtime.
    #[must_use]
    pub fn start() -> Self {
        let (commands, receiver) = mpsc::channel(1);
        async_runtime::spawn(run(receiver));
        Self {
            commands,
            stopping: AtomicBool::new(false),
        }
    }

    /// Marks the engine as stopping. Returns `false` if it already was.
    pub fn begin_stop(&self) -> bool {
        !self.stopping.swap(true, Ordering::SeqCst)
    }

    /// Puts the user's own profile back and stops the engine, waiting at most
    /// [`STOP_TIMEOUT`].
    pub async fn stop(&self) {
        let (reply, done) = oneshot::channel();
        // A send fails once the engine has ended, such as when it could not start.
        if self.commands.send(Command::Stop(reply)).await.is_ok() {
            let _ = tokio::time::timeout(STOP_TIMEOUT, done).await;
        }
    }
}

async fn run(mut commands: mpsc::Receiver<Command>) {
    let mut core = match Core::open().await {
        Ok(core) => core,
        Err(error) => {
            eprintln!("Now Playing Status is idle: {error}");
            return;
        }
    };
    let (updates_sender, mut updates) = mpsc::channel(8);
    let poller = async_runtime::spawn(poll_updates(
        Arc::clone(&core.bot),
        core.state.update_offset,
        updates_sender,
    ));
    let mut tick = tokio::time::interval(POLL_INTERVAL);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            _ = tick.tick() => core.follow_playback().await,
            Some(batch) = updates.recv() => core.apply_updates(batch),
            command = commands.recv() => {
                poller.abort();
                core.restore().await;
                if let Some(Command::Stop(reply)) = command {
                    let _ = reply.send(());
                }
                return;
            }
        }
    }
}

/// What the engine works with.
struct Core {
    bot: Arc<Bot>,
    file: StateFile,
    state: State,
    smtc: Smtc,
    allow: AllowList,
    listening: Listening,
    pacer: Pacer,
    /// The text this run last put into the bio.
    written: Option<String>,
}

impl Core {
    async fn open() -> Result<Self, StartError> {
        let token = BotToken::load()?.ok_or(StartError::NoToken)?;
        let file = StateFile::in_app_data()?;
        let mut state = file.load()?;
        let previous = state.bot;
        state.use_bot(token.bot());
        if state.bot != previous {
            file.save(&state)?;
        }
        Ok(Self {
            bot: Arc::new(Bot::new(&token)?),
            file,
            state,
            smtc: Smtc::connect().await?,
            allow: AllowList::default(),
            listening: Listening::default(),
            pacer: Pacer::default(),
            written: None,
        })
    }

    async fn follow_playback(&mut self) {
        let now = Instant::now();
        let sessions = match self.smtc.sessions(&self.allow).await {
            Ok(sessions) => sessions,
            Err(error) => {
                eprintln!("{error}");
                return;
            }
        };
        self.listening.observe(now, now_playing(&sessions));
        let wanted = self.listening.track().map(profile::bio_for_track);
        let Some(change) = next_change(wanted.as_deref(), self.written.as_deref(), self.saved())
        else {
            return;
        };
        if !self.pacer.ready(now) {
            return;
        }
        let result = match change {
            Change::Write(bio) => profile::set_bio(&self.bot, &self.file, &mut self.state, &bio)
                .await
                .map(|()| Some(bio)),
            Change::Restore => profile::restore(&self.bot, &self.file, &mut self.state)
                .await
                .map(|_| None),
        };
        match result {
            Ok(written) => {
                self.written = written;
                self.pacer.written(Instant::now());
            }
            Err(error) => {
                eprintln!("could not update the profile: {error}");
                self.pacer.failed(Instant::now(), &error);
            }
        }
    }

    fn apply_updates(&mut self, batch: Vec<Update>) {
        let mut link_changed = false;
        for update in batch {
            // An owner candidate is left alone: the user confirms one in the setup wizard.
            if let Some(Event::BusinessLinkChanged(_)) = updates::apply(&mut self.state, update) {
                link_changed = true;
            }
        }
        if let Err(error) = self.file.save(&self.state) {
            eprintln!("{error}");
        }
        if link_changed {
            self.pacer.reset();
        }
    }

    async fn restore(&mut self) {
        if !self.saved() {
            return;
        }
        if let Err(error) = profile::restore(&self.bot, &self.file, &mut self.state).await {
            eprintln!("could not restore the profile: {error}");
        }
    }

    /// The state holds the user's own bio or emoji status, so the app's may be in its place.
    fn saved(&self) -> bool {
        self.state.original_bio.is_some() || self.state.original_emoji_status.is_some()
    }
}

/// Long-polls the bot and hands each batch of updates to the engine, until the engine stops.
async fn poll_updates(bot: Arc<Bot>, mut offset: Option<i64>, updates: mpsc::Sender<Vec<Update>>) {
    loop {
        match bot.get_updates(offset, LONG_POLL).await {
            Ok(batch) => {
                let Some(last) = batch.last() else {
                    continue;
                };
                offset = Some(last.update_id + 1);
                if updates.send(batch).await.is_err() {
                    return;
                }
            }
            Err(error) => {
                eprintln!("{error}");
                tokio::time::sleep(UPDATES_RETRY).await;
            }
        }
    }
}
