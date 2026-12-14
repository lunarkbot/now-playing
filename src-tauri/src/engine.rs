//! The engine: follows the allowed players and the bot for the life of the app, and keeps the
//! owner's bio and emoji status in step with what plays.

use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tauri::async_runtime;
use tokio::sync::{Notify, mpsc, oneshot, watch};
use tokio::time::MissedTickBehavior;

use crate::emoji_access;
use crate::listening::{
    Change, EmojiPick, Listening, Pacer, Saved, Status, Wanted, Written, next_change, retry_delay,
    status,
};
use crate::media::smtc::{MediaError, Smtc};
use crate::media::{MediaSession, current, is_listenable, now_playing};
use crate::power::PowerEvent;
use crate::problem::Problem;
use crate::profile::{self, ProfileError, unix_now};
use crate::settings::{Settings, SettingsError, SettingsStore};
use crate::snapshot::{Broadcast, Condition, Snapshot};
use crate::state::{State, StateError, StateFile};
use crate::telegram::{Bot, CustomEmojiId, TelegramError, Update};
use crate::token::{self, BotToken, TokenError};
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
    /// What the windows show while the engine cannot start: a setup not done yet is no error.
    fn snapshot(&self) -> Snapshot {
        match self {
            // A stored text that is no token is entered again in the wizard, as a missing one.
            Self::NoToken | Self::NoOwner | Self::Token(TokenError::StoredMalformed) => {
                Snapshot::needing_setup()
            }
            Self::Telegram(error) => Snapshot::empty(Some(Problem::of_telegram(error))),
            Self::Token(_) | Self::State(_) | Self::Media(_) => {
                Snapshot::empty(Some(Problem::Internal))
            }
        }
    }
}

/// A request to put the user's own profile back and stop, answered once done.
type StopRequest = oneshot::Sender<()>;

/// A request to start over from what is stored, answered once the run before is over.
enum Restart {
    /// Opens again with the token stored now, after putting the user's own profile back.
    Reopen(oneshot::Sender<()>),
    /// Puts the user's own profile back, then forgets the token and the owner, unless a token
    /// was stored after `seen` ([`token::stores`]).
    Forget {
        seen: u64,
        reply: oneshot::Sender<Result<bool, ForgetError>>,
    },
}

/// The token and the owner could not be forgotten.
#[derive(Debug, thiserror::Error)]
pub enum ForgetError {
    /// The user's own profile could not be put back yet; without the token it never could.
    #[error("could not put the user's own profile back: {0:?}")]
    Restore(Problem),
    #[error(transparent)]
    Token(#[from] TokenError),
    #[error(transparent)]
    State(#[from] StateError),
    #[error("the engine has stopped")]
    Ended,
}

/// A handle to the running engine.
pub struct Engine {
    stops: mpsc::Sender<StopRequest>,
    restarts: mpsc::Sender<Restart>,
    snapshot: watch::Receiver<Snapshot>,
    paused: watch::Sender<bool>,
    /// Counts the user's retries; the engine and the poller each watch it.
    retries: watch::Sender<u64>,
    /// Why the bot's updates cannot be read now, if they cannot.
    unheard: Arc<Mutex<Option<Problem>>>,
    stopping: AtomicBool,
    stopped: AtomicBool,
}

impl Engine {
    /// Starts the engine on Tauri's async runtime, following the user's settings in `store`.
    #[must_use]
    pub fn start(store: SettingsStore, power: mpsc::UnboundedReceiver<PowerEvent>) -> Self {
        let (stops, stop_requests) = mpsc::channel(1);
        let (restarts, restart_requests) = mpsc::channel(1);
        let (publish, snapshot) = watch::channel(Snapshot::empty(None));
        let (paused, pause_requests) = watch::channel(false);
        let pause_control = paused.clone();
        let (retries, retry_requests) = watch::channel(0);
        let requests = Requests {
            stops: stop_requests,
            restarts: restart_requests,
            pauses: pause_requests,
            retries: retry_requests,
        };
        let unheard = Arc::new(Mutex::new(None));
        async_runtime::spawn(run(
            requests,
            pause_control,
            store,
            power,
            publish,
            Arc::clone(&unheard),
        ));
        Self {
            stops,
            restarts,
            snapshot,
            paused,
            retries,
            unheard,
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

    /// Why the bot's updates cannot be read now, if they cannot: the last read's failure, or
    /// what keeps the engine from starting. The snapshot's problem may put another ahead of it,
    /// such as a Business connection not there yet, which only these reads can bring.
    #[must_use]
    pub fn updates_problem(&self) -> Option<Problem> {
        *self.unheard.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tries again at once what failed: opening the engine, calling Telegram, writing the
    /// profile.
    pub fn retry(&self) {
        self.retries
            .send_modify(|count| *count = count.wrapping_add(1));
    }

    /// Starts over with the token stored now: a running engine puts the user's own profile
    /// back first, since another bot may not be allowed to. Returns once the run before is
    /// over.
    pub async fn restart(&self) {
        let (reply, done) = oneshot::channel();
        if self.restarts.send(Restart::Reopen(reply)).await.is_ok() {
            let _ = done.await;
        }
    }

    /// Puts the user's own profile back, then forgets the stored token and the owner; the
    /// engine then waits for setup. Returns `false` if a token was stored meanwhile: that one
    /// is kept, and nothing is forgotten.
    ///
    /// # Errors
    ///
    /// A [`ForgetError`] if the profile could not be put back for a reason that may pass,
    /// which keeps the token, or the token or the state could not be changed.
    pub async fn forget(&self) -> Result<bool, ForgetError> {
        let seen = token::stores();
        let (reply, done) = oneshot::channel();
        self.restarts
            .send(Restart::Forget { seen, reply })
            .await
            .map_err(|_| ForgetError::Ended)?;
        done.await.map_err(|_| ForgetError::Ended)?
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

/// What the [`Engine`] handle asks of the run.
struct Requests {
    stops: mpsc::Receiver<StopRequest>,
    restarts: mpsc::Receiver<Restart>,
    pauses: watch::Receiver<bool>,
    retries: watch::Receiver<u64>,
}

async fn run(
    requests: Requests,
    pause_control: watch::Sender<bool>,
    store: SettingsStore,
    mut power: mpsc::UnboundedReceiver<PowerEvent>,
    publish: watch::Sender<Snapshot>,
    unheard: Arc<Mutex<Option<Problem>>>,
) {
    let Requests {
        stops: mut stop_requests,
        restarts: mut restart_requests,
        pauses: mut pause_requests,
        retries: mut retry_requests,
    } = requests;
    let mut settings = store.subscribe();
    'open: loop {
        let mut core = loop {
            match Core::open(pause_control.clone()).await {
                Ok(mut core) => {
                    *unheard.lock().unwrap_or_else(PoisonError::into_inner) = None;
                    core.poll_problem = Arc::clone(&unheard);
                    break core;
                }
                Err(error) => {
                    eprintln!("Now Playing Status is idle: {error}");
                    let snapshot = error.snapshot();
                    *unheard.lock().unwrap_or_else(PoisonError::into_inner) = snapshot.problem;
                    publish.send_replace(snapshot);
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
                            Some(request) = restart_requests.recv() => {
                                let leave = settings.borrow().leave_manual_edits;
                                if request.answer(&restore_unopened(leave).await) {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        };
        core.paused = *pause_requests.borrow_and_update();
        core.settings = settings.borrow_and_update().clone();
        // The snapshot from before the start would stand through the first loop's network calls.
        publish.send_replace(core.snapshot());
        let (updates_sender, mut updates) = mpsc::channel(1);
        let poller = async_runtime::spawn(poll_updates(
            Arc::clone(&core.bot),
            core.state.update_offset,
            updates_sender,
            Arc::clone(&core.poll_problem),
            retry_requests.clone(),
            Arc::clone(&core.wake_poller),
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
                Some(request) = restart_requests.recv() => {
                    let restored = core.restore_now().await;
                    if request.answer(&restored) {
                        poller.abort();
                        continue 'open;
                    }
                    // Forgetting was refused: the run goes on, and the failure waits like a write's.
                    core.settle(restored);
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
                        // The long poll from before the sleep failed or hangs on a dead connection.
                        core.wake_poller.notify_one();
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
                    let pool = core.settings.emoji_pool();
                    core.settings = settings.borrow_and_update().clone();
                    // Other emoji may be accepted where the last were refused, such as a mistyped id.
                    if core.settings.emoji_pool() != pool {
                        core.emoji_denied = false;
                    }
                    core.follow_playback().await;
                }
                Some((batch, applied)) = updates.recv() => {
                    let outcome = core.apply_updates(batch, &store);
                    let _ = applied.send(outcome.saved);
                    // Unsaved, the batch comes again: thanking now would thank twice.
                    if outcome.saved && outcome.granted {
                        core.acknowledge_grant().await;
                        core.follow_playback().await;
                    }
                    if outcome.saved && let Some(added) = outcome.added {
                        core.answer_sent_emoji(added).await;
                    }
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
}

impl Restart {
    /// Answers the request now that `restored` tells how putting the user's own profile back
    /// went. Returns whether the run is to start over: a forget is refused, and the run kept,
    /// while that failure may still pass.
    fn answer(self, restored: &Result<(), ProfileError>) -> bool {
        match self {
            Self::Reopen(reply) => {
                if let Err(error) = restored {
                    eprintln!("could not restore the profile: {error}");
                }
                let _ = reply.send(());
                true
            }
            Self::Forget { seen, reply } => {
                if let Err(error) = restored
                    && profile::may_pass(error)
                {
                    eprintln!("could not restore the profile, so the token is kept: {error}");
                    let _ = reply.send(Err(ForgetError::Restore(Problem::of_profile(error))));
                    return false;
                }
                let _ = reply.send(forget_setup(seen));
                true
            }
        }
    }
}

/// Puts back what an earlier run left of the user's profile while the engine cannot open,
/// such as when the players cannot be read; with `leave_manual_edits`, not what the user
/// changed by hand since.
async fn restore_unopened(leave_manual_edits: bool) -> Result<(), ProfileError> {
    // No token, or none that can be read: there is no bot to put the profile back with.
    let Ok(Some(token)) = BotToken::load() else {
        return Ok(());
    };
    let file = StateFile::in_app_data()?;
    let mut state = file.load()?;
    let saved = state.original_bio.is_some() || state.original_emoji_status.is_some();
    if state.bot != Some(token.bot()) || !saved {
        return Ok(());
    }
    let bot = Bot::new(&token)?;
    if leave_manual_edits {
        profile::leave_hand_edits(&bot, &file, &mut state, unix_now()).await?;
    }
    profile::restore(&bot, &file, &mut state).await.map(|_| ())
}

/// Forgets the bot and its owner in the state, then deletes the stored token, unless a token
/// was stored after `seen`; returns whether it did. Any failure leaves the token stored, as
/// the caller is told, to be forgotten on the next try.
fn forget_setup(seen: u64) -> Result<bool, ForgetError> {
    BotToken::forget_unless_stored_since(seen, || {
        let file = StateFile::in_app_data()?;
        let mut state = file.load()?;
        state.forget_bot();
        file.save(&state)?;
        Ok(())
    })
}

/// What a batch of updates did.
struct Applied {
    /// The state was saved, so the batch may be confirmed to Telegram.
    saved: bool,
    /// The owner granted emoji status access in it.
    granted: bool,
    /// How many of the custom emoji the owner sent the bot in it joined the set; `None` when
    /// none were sent.
    added: Option<usize>,
}

/// A batch of updates applied to a copy of the state.
struct Batched {
    state: State,
    link_changed: bool,
    granted: bool,
    added: Option<usize>,
}

/// Applies `batch` to a copy of `state`, keeping the custom emoji the owner sent with
/// `keep_emoji` first: if they cannot be kept, nothing of the batch is taken, so its offset is
/// not saved, and it comes again.
fn apply_batch<E>(
    state: &State,
    batch: Vec<Update>,
    keep_emoji: impl FnOnce(&[CustomEmojiId]) -> Result<Option<usize>, E>,
) -> Result<Batched, E> {
    let mut next = state.clone();
    let mut link_changed = false;
    let mut granted = false;
    let mut sent: Vec<CustomEmojiId> = Vec::new();
    for update in batch {
        match updates::apply(&mut next, update) {
            Some(Event::BusinessLinkChanged(_)) => link_changed = true,
            Some(Event::EmojiStatusAccessGranted) => granted = true,
            Some(Event::EmojiSent(ids)) => {
                for id in ids {
                    if !sent.contains(&id) {
                        sent.push(id);
                    }
                }
            }
            Some(Event::OwnerCandidate(_)) | None => {}
        }
    }
    Ok(Batched {
        added: keep_emoji(&sent)?,
        state: next,
        link_changed,
        granted,
    })
}

/// What the engine works with.
struct Core {
    bot: Arc<Bot>,
    file: StateFile,
    state: State,
    smtc: Smtc,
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
    /// The emoji of the session's emoji status.
    emoji_pick: EmojiPick,
    /// When that emoji was picked, in Unix seconds: taken once, so the time shown for the
    /// next pick holds still from one snapshot to the next.
    emoji_picked_at: i64,
    /// Telegram denied the bot the emoji status: the session goes on with the bio alone.
    emoji_denied: bool,
    pacer: Pacer,
    written: Written,
    /// Why the last profile write or restore failed.
    write_problem: Option<Problem>,
    /// Why the last look for hand edits failed; it stands until a look goes through.
    check_problem: Option<Problem>,
    /// Why the last `getUpdates` failed; set by the poller.
    poll_problem: Arc<Mutex<Option<Problem>>>,
    /// Cuts the poller's wait short, so a failure it reported is looked at again at once.
    wake_poller: Arc<Notify>,
}

impl Core {
    async fn open(pause_control: watch::Sender<bool>) -> Result<Self, StartError> {
        let token = BotToken::load()?.ok_or(StartError::NoToken)?;
        let file = StateFile::in_app_data()?;
        let mut state = file.load()?;
        let previous = state.bot;
        state.use_bot(token.bot());
        if state.bot != previous {
            file.save(&state)?;
            // A pause was the old bot's: the wizard ends on "Start broadcasting".
            pause_control.send_replace(false);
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
            sessions: Vec::new(),
            listening: Listening::default(),
            paused: false,
            pause_control,
            edit_checked: Instant::now(),
            asleep_since: None,
            settings: Settings::default(),
            emoji_pick: EmojiPick::default(),
            emoji_picked_at: 0,
            emoji_denied: false,
            pacer: Pacer::default(),
            written: Written::default(),
            write_problem: None,
            check_problem: None,
            poll_problem: Arc::new(Mutex::new(None)),
            wake_poller: Arc::new(Notify::new()),
        })
    }

    fn snapshot(&self) -> Snapshot {
        let problem = self.problem();
        let wanted = self.wanted_bio();
        // Broadcasting while the bio carries a track: not while asleep, though a track plays.
        let status = status(wanted.is_some(), self.paused, problem.is_some());
        let broadcast = match (status, self.listening.session(), wanted.as_deref()) {
            (Status::Broadcasting, Some(session), Some(bio)) => Some(Broadcast {
                session,
                bio,
                emoji_status: self.written.emoji_status(),
                next_emoji_at: self.next_emoji_at(),
            }),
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
        [self.write_problem, self.check_problem, polled, link]
            .into_iter()
            .flatten()
            .min()
    }

    /// What the profile should show: the session's track and emoji, unless broadcasting is
    /// paused.
    fn wanted(&self) -> Option<Wanted> {
        self.wanted_bio().map(|bio| Wanted {
            bio,
            emoji: self.emoji_pick.emoji().cloned(),
        })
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
        let allowed = self.settings.allow_list();
        // A player just disallowed, or a session Music only now refuses, ends the session at
        // once: the grace between tracks must not keep its track in the bio.
        if let Some(session) = self.listening.session()
            && (!allowed.permits(&session.app_id)
                || !is_listenable(session.kind, self.settings.music_only))
        {
            self.listening.end();
        }
        match self.smtc.sessions(&allowed).await {
            Ok(sessions) => {
                self.listening
                    .observe(now, now_playing(&sessions, self.settings.music_only));
                self.sessions = sessions;
            }
            // The players count as last read: a pause still puts the user's own bio back.
            Err(error) => eprintln!("{error}"),
        }
        self.pick_emoji(now);
        let saved = Saved {
            any: self.saved(),
            emoji_status: self.state.original_emoji_status.is_some(),
        };
        let wanted = self.wanted();
        let Some(change) = next_change(wanted.as_ref(), &self.written, saved, unix_now()) else {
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

    /// When another emoji is picked, in Unix seconds: in Every N minutes, from two or more,
    /// once the emoji picked is the one set.
    fn next_emoji_at(&self) -> Option<i64> {
        let repick = self.settings.emoji_repick()?;
        let picked = self.emoji_pick.emoji()?;
        let set = self
            .written
            .emoji_status()
            .map(|status| &status.custom_emoji_id);
        if set != Some(picked) || self.settings.emoji_pool().len() < 2 {
            return None;
        }
        let every = i64::try_from(repick.as_secs()).unwrap_or(i64::MAX);
        Some(self.emoji_picked_at.saturating_add(every))
    }

    /// Picks the session's emoji, or none between sessions; a new session may try an emoji
    /// status Telegram denied the last one.
    fn pick_emoji(&mut self, now: Instant) {
        let in_session = self.wanted_bio().is_some();
        if !in_session {
            self.emoji_denied = false;
        }
        let pool = if self.emoji_denied {
            Vec::new()
        } else {
            self.settings.emoji_pool()
        };
        let picked = self.emoji_pick.follow(
            in_session,
            &pool,
            self.settings.emoji_repick(),
            now,
            random(),
        );
        if picked {
            self.emoji_picked_at = unix_now();
        }
    }

    /// Between changes, reads the bio as often as the user picked, to notice a hand edit
    /// before the next track. A change reads it itself, and a pause is followed by a restore
    /// that does.
    async fn look_for_hand_edits(&mut self, now: Instant) {
        let Some(interval) = self.settings.edit_check.interval() else {
            self.check_problem = None;
            return;
        };
        if self.paused || self.asleep() {
            self.check_problem = None;
            return;
        }
        // A failed look is due again as soon as the pacer allows, or at once on Try again.
        let due = self.check_problem.is_some()
            || now.saturating_duration_since(self.edit_checked) >= interval;
        if !due || !self.pacer.ready(now) {
            return;
        }
        // A read that went through leaves the pace of writes alone; a failed one waits as a
        // failed write would, a rate limit included. Its problem is kept apart from a write's,
        // which is cleared on every tick with nothing to write.
        if let Err(error) = self.leave_hand_edits().await {
            eprintln!("could not look for hand edits: {error}");
            self.check_problem = Some(Problem::of_profile(&error));
            self.pacer.failed(Instant::now(), &error);
        }
    }

    /// Telegram answered: a `getUpdates` failure the poller waits out is looked at again now.
    fn telegram_answered(&self) {
        let polled = self
            .poll_problem
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some();
        if polled {
            self.wake_poller.notify_one();
        }
    }

    /// Records how a call to Telegram went: its problem, if any, and when the next may go.
    fn settle(&mut self, result: Result<(), ProfileError>) {
        self.write_problem = result.as_ref().err().map(Problem::of_profile);
        match result {
            Ok(()) => {
                self.pacer.written(Instant::now());
                self.telegram_answered();
            }
            Err(error) => {
                eprintln!("could not update the profile: {error}");
                self.pacer.failed(Instant::now(), &error);
            }
        }
    }

    /// Applies a batch of updates and saves the state.
    fn apply_updates(&mut self, batch: Vec<Update>, store: &SettingsStore) -> Applied {
        let Ok(Batched {
            state,
            link_changed,
            granted,
            added,
        }) = apply_batch(&self.state, batch, |sent| add_sent_emoji(store, sent))
        else {
            return Applied {
                saved: false,
                granted: false,
                added: None,
            };
        };
        self.state = state;
        let saved = self.file.save(&self.state);
        if let Err(error) = &saved {
            eprintln!("{error}");
        }
        if link_changed {
            self.pacer.reset();
            self.write_problem = None;
        }
        if granted {
            self.emoji_denied = false;
        }
        Applied {
            saved: saved.is_ok(),
            granted,
            added,
        }
    }

    /// Tells the owner, in the chat they sent them in, how many of their emoji joined the set.
    async fn answer_sent_emoji(&self, added: usize) {
        let Some(owner) = &self.state.owner else {
            return;
        };
        if let Err(error) = self
            .bot
            .send_message(owner.id, &sent_emoji_reply(added), None)
            .await
        {
            eprintln!("could not answer the owner's emoji: {error}");
        }
    }

    /// Thanks the owner for the emoji status grant and takes the Mini App button away.
    async fn acknowledge_grant(&self) {
        let Some(owner) = &self.state.owner else {
            return;
        };
        if let Err(error) = emoji_access::acknowledge(&self.bot, owner.id).await {
            eprintln!("could not thank the owner for the grant: {error}");
        }
    }

    async fn restore(&mut self) {
        if let Err(error) = self.restore_now().await {
            eprintln!("could not restore the profile: {error}");
        }
    }

    /// Puts the user's own bio and emoji status back, if the app replaced them.
    async fn restore_now(&mut self) -> Result<(), ProfileError> {
        if !self.saved() {
            return Ok(());
        }
        // Before the call, so a restore cut short leaves no stale text: once the user's bio is
        // back, the same track must be written again when it plays.
        self.written = Written::default();
        self.apply(&Change::Restore).await.map(|_| ())
    }

    /// When the user changed the bio or the emoji status by hand since the app last set it, and
    /// wants such edits left alone: hands what they changed over to them and pauses
    /// broadcasting until they resume it. Returns whether it did.
    async fn leave_hand_edits(&mut self) -> Result<bool, ProfileError> {
        if !self.settings.leave_manual_edits {
            self.check_problem = None;
            return Ok(false);
        }
        self.edit_checked = Instant::now();
        let edits =
            profile::leave_hand_edits(&self.bot, &self.file, &mut self.state, unix_now()).await?;
        self.check_problem = None;
        self.telegram_answered();
        if !edits.any() {
            return Ok(false);
        }
        self.written = Written::default();
        self.paused = true;
        self.pause_control.send_replace(true);
        Ok(true)
    }

    /// Makes `change`, unless the user changed the profile by hand since the app last set it:
    /// then what they changed is theirs, neither written over nor put back, and broadcasting
    /// pauses until they resume it. Returns whether the app's text or emoji went in.
    async fn apply(&mut self, change: &Change) -> Result<bool, ProfileError> {
        let sets = matches!(change, Change::Write(_) | Change::SetEmojiStatus(_));
        if self.leave_hand_edits().await? && sets {
            return Ok(false);
        }
        match change {
            Change::Write(bio) => profile::set_bio(&self.bot, &self.file, &mut self.state, bio)
                .await
                .map(|()| true),
            Change::SetEmojiStatus(status) => {
                match profile::set_emoji_status(&self.bot, &self.file, &mut self.state, status)
                    .await
                {
                    Ok(()) => Ok(true),
                    // No access granted yet, or taken back: no error, the bio carries on.
                    Err(ProfileError::Telegram(error)) if profile::is_denial(&error) => {
                        eprintln!("the emoji status is left alone this session: {error}");
                        self.emoji_denied = true;
                        Ok(false)
                    }
                    Err(error) => Err(error),
                }
            }
            Change::RestoreEmojiStatus => {
                profile::restore_emoji_status(&self.bot, &self.file, &mut self.state)
                    .await
                    .map(|_| false)
            }
            Change::Restore => profile::restore(&self.bot, &self.file, &mut self.state)
                .await
                .map(|_| false),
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

/// Adds the emoji the owner sent to the set: how many were new, `None` when none were sent.
fn add_sent_emoji(
    store: &SettingsStore,
    sent: &[CustomEmojiId],
) -> Result<Option<usize>, SettingsError> {
    if sent.is_empty() {
        return Ok(None);
    }
    let added = store.add_emoji_ids(sent).map(|(_, added)| Some(added));
    if let Err(error) = &added {
        eprintln!("could not add the owner's emoji to the set: {error}");
    }
    added
}

/// What the bot answers the owner's emoji with, once `added` of them joined the set.
fn sent_emoji_reply(added: usize) -> String {
    match added {
        0 => "Already in your set.".to_owned(),
        added => format!("Added {added} emoji to your set."),
    }
}

/// A random number for picking an emoji: std keys every `RandomState` afresh, which is all a
/// pick among a few emoji needs.
fn random() -> u64 {
    RandomState::new().hash_one(())
}

/// A batch of updates, and the sender to answer once the engine has applied it: whether the
/// state with it was saved.
type Batch = (Vec<Update>, oneshot::Sender<bool>);

/// Long-polls the bot and hands each batch of updates to the engine, until the engine stops.
async fn poll_updates(
    bot: Arc<Bot>,
    mut offset: Option<i64>,
    updates: mpsc::Sender<Batch>,
    problem: Arc<Mutex<Option<Problem>>>,
    mut retries: watch::Receiver<u64>,
    wake: Arc<Notify>,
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
            () = wake.notified() => {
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
                if updates.send((batch, applied)).await.is_err() {
                    return;
                }
                match saved.await {
                    Ok(true) => offset = Some(next),
                    // Unconfirmed, the batch comes again with the next call.
                    Ok(false) => {
                        *problem.lock().unwrap_or_else(PoisonError::into_inner) =
                            Some(Problem::Internal);
                        tokio::select! {
                            () = tokio::time::sleep(UPDATES_RETRY) => {}
                            Ok(()) = retries.changed() => {}
                        }
                    }
                    Err(_) => return,
                }
            }
            Err(error) => {
                eprintln!("{error}");
                tokio::select! {
                    () = tokio::time::sleep(retry_delay(UPDATES_RETRY, &error)) => {}
                    Ok(()) = retries.changed() => {}
                    () = wake.notified() => {}
                }
            }
        }
    }
}

//region Unit Tests
#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests fail loudly on a bad fixture"
)]
mod tests {
    use super::*;

    #[test]
    fn setup_not_done_asks_for_the_wizard() {
        for error in [
            StartError::NoToken,
            StartError::NoOwner,
            StartError::Token(TokenError::StoredMalformed),
        ] {
            let snapshot = error.snapshot();
            assert!(snapshot.needs_setup, "{error}");
            assert_eq!(snapshot.problem, None, "{error}");
        }
    }

    #[test]
    fn other_failures_to_start_are_problems_not_setup() {
        let snapshot = StartError::Token(TokenError::Malformed).snapshot();
        assert!(!snapshot.needs_setup);
        assert_eq!(snapshot.problem, Some(Problem::Internal));
    }

    #[test]
    fn the_bot_says_how_many_emoji_joined_the_set() {
        assert_eq!(sent_emoji_reply(0), "Already in your set.");
        assert_eq!(sent_emoji_reply(1), "Added 1 emoji to your set.");
        assert_eq!(sent_emoji_reply(3), "Added 3 emoji to your set.");
    }

    #[test]
    fn a_batch_whose_emoji_cannot_be_kept_is_not_taken() {
        use crate::telegram::{Chat, ChatKind, Message, MessageEntity, User, UserId};

        let owner = User {
            id: UserId(42),
            is_bot: false,
            first_name: "A".to_owned(),
            last_name: None,
            username: None,
        };
        let mut state = State::default();
        updates::bind_owner(&mut state, &owner);
        let batch = || {
            vec![Update {
                update_id: 7,
                message: Some(Message {
                    from: Some(owner.clone()),
                    chat: Chat {
                        kind: ChatKind::Private,
                    },
                    text: Some("🎵".to_owned()),
                    web_app_data: None,
                    entities: vec![MessageEntity {
                        custom_emoji_id: Some("111".to_owned()),
                    }],
                }),
                business_connection: None,
            }]
        };

        let failed = apply_batch(&state, batch(), |_| Err(()));
        assert!(failed.is_err());

        let mut kept = Vec::new();
        let applied = apply_batch(&state, batch(), |sent| {
            kept.extend_from_slice(sent);
            Ok::<_, ()>(Some(sent.len()))
        })
        .unwrap();
        assert_eq!(kept, [CustomEmojiId::parse("111").unwrap()]);
        assert_eq!(applied.added, Some(1));
        assert_eq!(applied.state.update_offset, Some(8));
        assert_eq!(state.update_offset, None, "the state itself is left alone");
    }
}
//endregion
