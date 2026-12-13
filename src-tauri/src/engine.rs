//! The engine: follows the allowed players and the bot for the life of the app, and keeps the
//! owner's bio in step with what plays.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tauri::async_runtime;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::MissedTickBehavior;

use crate::apps;
use crate::listening::{
    Change, Listening, Pacer, Status, Written, next_change, retry_delay, status,
};
use crate::media::smtc::{MediaError, Smtc};
use crate::media::{AllowList, MediaSession, current, is_browser, now_playing};
use crate::power::PowerEvent;
use crate::problem::Problem;
use crate::profile::{self, ProfileError};
use crate::settings::{KnownPlayer, Settings, SettingsStore};
use crate::snapshot::{Broadcast, Condition, Snapshot};
use crate::state::{State, StateError, StateFile};
use crate::telegram::{Bot, TelegramError, Update};
use crate::token::{BotToken, TokenError};
use crate::updates::{self, Event};

/// How often the media sessions are read.
const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// How long Telegram holds a `getUpdates` call open waiting for an update.
const LONG_POLL: Duration = Duration::from_secs(30);

/// How long after a suspend the bio is left alone at most: the wake ends it, and this ends it
/// should the wake go unheard.
const ASLEEP_AT_MOST: Duration = Duration::from_secs(30);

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
    #[error("no owner is bound yet")]
    NoOwner,
    #[error(transparent)]
    Token(#[from] TokenError),
    #[error(transparent)]
    Telegram(#[from] TelegramError),
    #[error(transparent)]
    State(#[from] StateError),
    #[error(transparent)]
    Media(#[from] MediaError),
}

impl StartError {
    /// What the flyout shows for it; `None` for a setup not done yet, which is no error.
    fn problem(&self) -> Option<Problem> {
        match self {
            Self::NoToken | Self::NoOwner => None,
            Self::Telegram(error) => Some(Problem::of_telegram(error)),
            Self::Token(_) | Self::State(_) | Self::Media(_) => Some(Problem::Internal),
        }
    }
}

/// A request to put the user's own profile back and stop, answered once done.
type StopRequest = oneshot::Sender<()>;

/// A handle to the running engine.
pub struct Engine {
    stops: mpsc::Sender<StopRequest>,
    snapshot: watch::Receiver<Snapshot>,
    paused: watch::Sender<bool>,
    /// Counts the user's retries; the engine and the poller each watch it.
    retries: watch::Sender<u64>,
    stopping: AtomicBool,
    stopped: AtomicBool,
}

impl Engine {
    /// Starts the engine on Tauri's async runtime, following the user's settings in `store`
    /// and adding the players it sees to them.
    #[must_use]
    pub fn start(store: SettingsStore, power: mpsc::UnboundedReceiver<PowerEvent>) -> Self {
        let (stops, stop_requests) = mpsc::channel(1);
        let (publish, snapshot) = watch::channel(Snapshot::empty(None));
        let (paused, pause_requests) = watch::channel(false);
        let pause_control = paused.clone();
        let (retries, retry_requests) = watch::channel(0);
        async_runtime::spawn(run(
            stop_requests,
            pause_requests,
            retry_requests,
            pause_control,
            store,
            power,
            publish,
        ));
        Self {
            stops,
            snapshot,
            paused,
            retries,
            stopping: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
        }
    }

    /// The engine's snapshot, as it changes. It stops changing once the engine has ended.
    #[must_use]
    pub fn snapshot(&self) -> watch::Receiver<Snapshot> {
        self.snapshot.clone()
    }

    /// Pauses broadcasting, putting the user's own bio back, or resumes it.
    pub fn set_paused(&self, paused: bool) {
        self.paused.send_if_modified(|current| {
            let changed = *current != paused;
            *current = paused;
            changed
        });
    }

    /// Tries again at once what failed: opening the engine, calling Telegram, writing the
    /// profile.
    pub fn retry(&self) {
        self.retries
            .send_modify(|count| *count = count.wrapping_add(1));
    }

    /// Marks the engine as stopping. Returns `false` if it already was.
    pub fn begin_stop(&self) -> bool {
        !self.stopping.swap(true, Ordering::SeqCst)
    }

    /// Whether [`Engine::stop`] has finished.
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    /// Puts the user's own profile back and stops the engine, waiting at most
    /// [`STOP_TIMEOUT`].
    pub async fn stop(&self) {
        let (reply, done) = oneshot::channel();
        let stopped = async {
            // A send fails once the engine has stopped.
            if self.stops.send(reply).await.is_ok() {
                let _ = done.await;
            }
        };
        let _ = tokio::time::timeout(STOP_TIMEOUT, stopped).await;
        self.stopped.store(true, Ordering::SeqCst);
    }
}

async fn run(
    mut stop_requests: mpsc::Receiver<StopRequest>,
    mut pause_requests: watch::Receiver<bool>,
    mut retry_requests: watch::Receiver<u64>,
    pause_control: watch::Sender<bool>,
    store: SettingsStore,
    mut power: mpsc::UnboundedReceiver<PowerEvent>,
    publish: watch::Sender<Snapshot>,
) {
    let mut settings = store.subscribe();
    let mut core = loop {
        match Core::open(pause_control.clone(), store.clone()).await {
            Ok(core) => break core,
            Err(error) => {
                eprintln!("Now Playing Status is idle: {error}");
                publish.send_replace(Snapshot::empty(error.problem()));
                loop {
                    tokio::select! {
                        biased;
                        stop = stop_requests.recv() => {
                            if let Some(reply) = stop {
                                let _ = reply.send(());
                            }
                            return;
                        }
                        // Nothing of the app's is in the profile to put back: let it sleep.
                        Some(event) = power.recv() => {
                            if let PowerEvent::Suspending { ready, .. } = event {
                                let _ = ready.send(());
                            }
                        }
                        Ok(()) = retry_requests.changed() => break,
                    }
                }
            }
        }
    };
    core.paused = *pause_requests.borrow_and_update();
    core.settings = settings.borrow_and_update().clone();
    let (updates_sender, mut updates) = mpsc::channel(1);
    let poller = async_runtime::spawn(poll_updates(
        Arc::clone(&core.bot),
        core.state.update_offset,
        updates_sender,
        Arc::clone(&core.poll_problem),
        retry_requests.clone(),
    ));
    let mut tick = tokio::time::interval(POLL_INTERVAL);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        // In this order: a stop must not wait behind another write, nor a changed Business
        // connection behind a write that would use the old one.
        tokio::select! {
            biased;
            stop = stop_requests.recv() => {
                poller.abort();
                // The settings as they are now: a change may still wait behind this branch.
                core.settings = settings.borrow_and_update().clone();
                if core.settings.restore_on_quit_or_sleep {
                    core.restore().await;
                }
                if let Some(reply) = stop {
                    let _ = reply.send(());
                }
                return;
            }
            Some(event) = power.recv() => match event {
                PowerEvent::Suspending { ready, deadline } => {
                    core.settings = settings.borrow_and_update().clone();
                    // Read past its deadline, the event comes from a sleep already over.
                    let left = deadline.saturating_duration_since(Instant::now());
                    if !left.is_zero() && core.settings.restore_on_quit_or_sleep {
                        core.asleep_since = Some(Instant::now());
                        // Cut off when Windows stops waiting, or the loop would hang on a dead
                        // network past the wake; a restore cut short is made after the wake.
                        let _ = tokio::time::timeout(left, core.restore()).await;
                    }
                    let _ = ready.send(());
                }
                PowerEvent::Resumed => {
                    core.asleep_since = None;
                    core.pacer.reset();
                    core.follow_playback().await;
                }
            },
            Ok(()) = retry_requests.changed() => {
                core.pacer.reset();
                core.follow_playback().await;
            }
            Ok(()) = pause_requests.changed() => {
                core.paused = *pause_requests.borrow_and_update();
                core.pacer.skip_gap();
                core.follow_playback().await;
            }
            Ok(()) = settings.changed() => {
                core.settings = settings.borrow_and_update().clone();
                core.follow_playback().await;
            }
            Some((batch, applied)) = updates.recv() => {
                core.apply_updates(batch);
                let _ = applied.send(());
            }
            _ = tick.tick() => core.follow_playback().await,
        }
        let next = core.snapshot();
        publish.send_if_modified(|current| {
            let changed = *current != next;
            *current = next;
            changed
        });
    }
}

/// What the engine works with.
struct Core {
    bot: Arc<Bot>,
    file: StateFile,
    state: State,
    smtc: Smtc,
    /// Where the players seen are added.
    store: SettingsStore,
    /// The allowed players' sessions, as last read.
    sessions: Vec<MediaSession>,
    listening: Listening,
    /// The user paused broadcasting.
    paused: bool,
    /// Pauses broadcasting as the user's own button does, when the engine decides to.
    pause_control: watch::Sender<bool>,
    /// When the bio was last read for a hand edit.
    edit_checked: Instant,
    /// When the PC began to sleep, the user's own bio put back for it; `None` while awake.
    asleep_since: Option<Instant>,
    settings: Settings,
    pacer: Pacer,
    written: Written,
    /// Why the last profile write or restore failed.
    write_problem: Option<Problem>,
    /// Why the last `getUpdates` failed; set by the poller.
    poll_problem: Arc<Mutex<Option<Problem>>>,
}

impl Core {
    async fn open(
        pause_control: watch::Sender<bool>,
        store: SettingsStore,
    ) -> Result<Self, StartError> {
        let token = BotToken::load()?.ok_or(StartError::NoToken)?;
        let file = StateFile::in_app_data()?;
        let mut state = file.load()?;
        let previous = state.bot;
        state.use_bot(token.bot());
        if state.bot != previous {
            file.save(&state)?;
        }
        // Polling now would take the owner's `/start` away from the binding.
        if state.owner.is_none() {
            return Err(StartError::NoOwner);
        }
        Ok(Self {
            bot: Arc::new(Bot::new(&token)?),
            file,
            state,
            smtc: Smtc::connect().await?,
            store,
            sessions: Vec::new(),
            listening: Listening::default(),
            paused: false,
            pause_control,
            edit_checked: Instant::now(),
            asleep_since: None,
            settings: Settings::default(),
            pacer: Pacer::default(),
            written: Written::default(),
            write_problem: None,
            poll_problem: Arc::new(Mutex::new(None)),
        })
    }

    fn snapshot(&self) -> Snapshot {
        let problem = self.problem();
        let wanted = self.wanted_bio();
        // Broadcasting while the bio carries a track: not while asleep, though a track plays.
        let status = status(wanted.is_some(), self.paused, problem.is_some());
        let broadcast = match (status, self.listening.session(), wanted.as_deref()) {
            (Status::Broadcasting, Some(session), Some(bio)) => Some(Broadcast { session, bio }),
            _ => None,
        };
        let condition = Condition {
            status,
            paused: self.paused,
            restored: !self.saved(),
            problem,
        };
        Snapshot::new(
            condition,
            &self.settings.players,
            &self.sessions,
            current(&self.sessions, self.settings.music_only),
            broadcast,
        )
    }

    /// The weightiest thing wrong now, if any.
    fn problem(&self) -> Option<Problem> {
        let polled = *self
            .poll_problem
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let link = profile::check_bio_link(&self.state)
            .err()
            .map(|error| Problem::of_profile(&error));
        [self.write_problem, polled, link]
            .into_iter()
            .flatten()
            .min()
    }

    /// The bio the profile should show: the session's track, unless broadcasting is paused.
    fn wanted_bio(&self) -> Option<String> {
        if self.paused || self.asleep() {
            return None;
        }
        self.listening
            .track()
            .map(|track| profile::bio_for_track(track, &self.settings.bio_prefix))
    }

    async fn follow_playback(&mut self) {
        let now = Instant::now();
        self.add_new_players();
        match self.smtc.sessions(&self.settings.allow_list()).await {
            Ok(sessions) => {
                self.listening
                    .observe(now, now_playing(&sessions, self.settings.music_only));
                self.sessions = sessions;
            }
            // The players count as last read: a pause still puts the user's own bio back.
            Err(error) => eprintln!("{error}"),
        }
        let wanted = self.wanted_bio();
        let Some(change) = next_change(wanted.as_deref(), self.written.text(), self.saved()) else {
            // Nothing is left to write, so an earlier failure no longer stands.
            self.write_problem = None;
            self.look_for_hand_edits(now).await;
            return;
        };
        if !self.pacer.ready(now) {
            return;
        }
        let result = self.apply(&change).await;
        self.written.record(change, matches!(result, Ok(true)));
        self.settle(result.map(drop));
    }

    /// Between changes, reads the bio as often as the user picked, to notice a hand edit
    /// before the next track. A change reads it itself, and a pause is followed by a restore
    /// that does.
    async fn look_for_hand_edits(&mut self, now: Instant) {
        let due =
            self.settings.edit_check.interval().is_some_and(|interval| {
                now.saturating_duration_since(self.edit_checked) >= interval
            });
        if self.paused || self.asleep() || !due || !self.pacer.ready(now) {
            return;
        }
        // A read that went through leaves the pace of writes alone; a failed one waits as a
        // failed write would, a rate limit included.
        if let Err(error) = self.leave_hand_edits().await {
            self.settle(Err(error));
        }
    }

    /// Records how a call to Telegram went: its problem, if any, and when the next may go.
    fn settle(&mut self, result: Result<(), ProfileError>) {
        self.write_problem = result.as_ref().err().map(Problem::of_profile);
        match result {
            Ok(()) => self.pacer.written(Instant::now()),
            Err(error) => {
                eprintln!("could not update the profile: {error}");
                self.pacer.failed(Instant::now(), &error);
            }
        }
    }

    fn apply_updates(&mut self, batch: Vec<Update>) {
        let mut link_changed = false;
        for update in batch {
            if let Some(Event::BusinessLinkChanged(_)) = updates::apply(&mut self.state, update) {
                link_changed = true;
            }
        }
        if let Err(error) = self.file.save(&self.state) {
            eprintln!("{error}");
        }
        if link_changed {
            self.pacer.reset();
            self.write_problem = None;
        }
    }

    async fn restore(&mut self) {
        if !self.saved() {
            return;
        }
        // Before the call, so a restore cut short leaves no stale text: once the user's bio is
        // back, the same track must be written again when it plays.
        self.written = Written::default();
        if let Err(error) = self.apply(&Change::Restore).await {
            eprintln!("could not restore the profile: {error}");
        }
    }

    /// When the user changed the bio by hand since the app last wrote it, and wants such edits
    /// left alone: hands the bio over to them and pauses broadcasting until they resume it.
    /// Returns whether it did.
    async fn leave_hand_edits(&mut self) -> Result<bool, ProfileError> {
        // A Business link that cannot write the bio fails the change on its own: reading the
        // bio first would cost a call on every retry.
        if !self.settings.leave_manual_edits || profile::check_bio_link(&self.state).is_err() {
            return Ok(false);
        }
        self.edit_checked = Instant::now();
        if !profile::bio_edited_by_hand(&self.bot, &self.state).await? {
            return Ok(false);
        }
        profile::hand_bio_over(&self.file, &mut self.state)?;
        self.written = Written::default();
        self.paused = true;
        self.pause_control.send_replace(true);
        Ok(true)
    }

    /// Makes `change`, unless the user changed the bio by hand since the app last wrote it:
    /// then the bio is theirs, neither written over nor put back, and broadcasting pauses until
    /// they resume it. Returns whether the app's text went into the bio.
    async fn apply(&mut self, change: &Change) -> Result<bool, ProfileError> {
        if self.leave_hand_edits().await? && matches!(change, Change::Write(_)) {
            return Ok(false);
        }
        match change {
            Change::Write(bio) => profile::set_bio(&self.bot, &self.file, &mut self.state, bio)
                .await
                .map(|()| true),
            Change::Restore => profile::restore(&self.bot, &self.file, &mut self.state)
                .await
                .map(|_| false),
        }
    }

    /// Adds to the settings the players with a session they do not know yet, browsers left
    /// out: the Sources tab lists every player seen. Spotify is allowed as it is added.
    fn add_new_players(&self) {
        let app_ids = match self.smtc.app_ids() {
            Ok(app_ids) => app_ids,
            Err(error) => {
                eprintln!("{error}");
                return;
            }
        };
        let first_allowed = AllowList::default();
        let found: Vec<KnownPlayer> = app_ids
            .into_iter()
            .filter(|app_id| !is_browser(app_id) && !self.settings.knows(app_id))
            .map(|app_id| KnownPlayer {
                name: apps::display_name(&app_id),
                allowed: first_allowed.permits(&app_id),
                app_id,
            })
            .collect();
        if found.is_empty() {
            return;
        }
        if let Err(error) = self.store.add_players(found) {
            eprintln!("could not list the new players: {error}");
        }
    }

    /// The PC is going to sleep or asleep: music still playing must not write the track back
    /// over the bio just restored for the sleep.
    fn asleep(&self) -> bool {
        self.asleep_since
            .is_some_and(|since| since.elapsed() < ASLEEP_AT_MOST)
    }

    /// The state holds the user's own bio or emoji status, so the app's may be in its place.
    fn saved(&self) -> bool {
        self.state.original_bio.is_some() || self.state.original_emoji_status.is_some()
    }
}

/// A batch of updates, and the sender to answer once the engine has applied and saved it.
type Batch = (Vec<Update>, oneshot::Sender<()>);

/// Long-polls the bot and hands each batch of updates to the engine, until the engine stops.
async fn poll_updates(
    bot: Arc<Bot>,
    mut offset: Option<i64>,
    updates: mpsc::Sender<Batch>,
    problem: Arc<Mutex<Option<Problem>>>,
    mut retries: watch::Receiver<u64>,
) {
    // After a failure or a retry, a call that returns at once tells whether Telegram is back;
    // a long poll would keep the error up for its whole wait.
    let mut recovering = false;
    loop {
        let wait = if recovering {
            Duration::ZERO
        } else {
            LONG_POLL
        };
        let polled = tokio::select! {
            polled = bot.get_updates(offset, wait) => polled,
            // A retry cuts short a call that may hang on a dead connection. Nothing is lost:
            // the offset moves on only once a batch is saved.
            Ok(()) = retries.changed() => {
                recovering = true;
                continue;
            }
        };
        recovering = polled.is_err();
        *problem.lock().unwrap_or_else(PoisonError::into_inner) =
            polled.as_ref().err().map(Problem::of_telegram);
        match polled {
            Ok(batch) => {
                let Some(next) = batch.last().map(|last| last.update_id + 1) else {
                    continue;
                };
                // The next call confirms the batch to Telegram, which then drops it: wait until
                // the engine has saved it, or a stop in between would lose it for good.
                let (applied, saved) = oneshot::channel();
                if updates.send((batch, applied)).await.is_err() || saved.await.is_err() {
                    return;
                }
                offset = Some(next);
            }
            Err(error) => {
                eprintln!("{error}");
                tokio::select! {
                    () = tokio::time::sleep(retry_delay(UPDATES_RETRY, &error)) => {}
                    Ok(()) = retries.changed() => {}
                }
            }
        }
    }
}
