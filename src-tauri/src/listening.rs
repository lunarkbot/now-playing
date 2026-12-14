//! Listening sessions, and the pace of profile writes: what the profile should show, and
//! when the app may next change it.

use std::time::{Duration, Instant};

use serde::Serialize;

use crate::media::{MediaSession, Track};
use crate::profile::ProfileError;
use crate::telegram::{CustomEmojiId, EmojiStatus, TelegramError};

/// How long playback may stop before the session ends: a track change passes through a
/// moment with nothing playing, and ending the session there would restore the bio for it.
pub const END_GRACE: Duration = Duration::from_secs(5);

/// The shortest gap between two profile writes: skipping through tracks writes only the
/// track the user stays on.
pub const MIN_WRITE_GAP: Duration = Duration::from_secs(5);

/// How long to wait after a failed write before trying again.
pub const RETRY_DELAY: Duration = Duration::from_secs(30);

/// The longest wait a rate limit may impose: `retry_after` comes from the network.
pub const MAX_RETRY_DELAY: Duration = Duration::from_secs(60 * 60);

/// How long the app's emoji status lasts once set, in seconds: should the app stop without
/// putting the user's own back, Telegram takes it away by itself.
pub const EMOJI_STATUS_LIFETIME_SECS: i64 = 10 * 60;

/// How long before it expires the app's emoji status is set again while music plays.
pub const EMOJI_STATUS_RENEWAL_SECS: i64 = 5 * 60;

/// What the app is doing, as the tray and the flyout show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// A session is on and its track goes into the bio.
    Broadcasting,
    /// Nothing plays, or the app is not set up yet.
    Idle,
    /// The user paused broadcasting: their own bio stays in place.
    Paused,
    /// The bot cannot be reached or may not write the bio.
    Error,
}

/// The status, from whether a session is on, whether the user paused broadcasting and
/// whether something is wrong. An error wins: a pause still needs the user's own bio put back.
#[must_use]
pub fn status(in_session: bool, paused: bool, failing: bool) -> Status {
    if failing {
        Status::Error
    } else if paused {
        Status::Paused
    } else if in_session {
        Status::Broadcasting
    } else {
        Status::Idle
    }
}

/// The current listening session: from play in an allowed player until playback has
/// stopped for [`END_GRACE`].
#[derive(Debug, Default)]
pub struct Listening {
    /// The player's session and when it was last seen playing.
    current: Option<(MediaSession, Instant)>,
}

impl Listening {
    /// Takes in what plays at `now`.
    pub fn observe(&mut self, now: Instant, playing: Option<&MediaSession>) {
        match playing {
            Some(session) => self.current = Some((session.clone(), now)),
            None => {
                let ended = self
                    .current
                    .as_ref()
                    .is_some_and(|(_, seen)| now.saturating_duration_since(*seen) >= END_GRACE);
                if ended {
                    self.current = None;
                }
            }
        }
    }

    /// Ends the session now, without the grace given to a gap between tracks.
    pub fn end(&mut self) {
        self.current = None;
    }

    /// The player's session as last seen playing; `None` between sessions.
    #[must_use]
    pub fn session(&self) -> Option<&MediaSession> {
        self.current.as_ref().map(|(session, _)| session)
    }

    /// The track of the session; `None` between sessions.
    #[must_use]
    pub fn track(&self) -> Option<&Track> {
        self.session().map(|session| &session.track)
    }
}

/// The emoji picked for the session: kept while the session lasts, unless it leaves the set
/// or, in [`crate::settings::EmojiMode::EveryN`], its time is up.
#[derive(Debug, Default)]
pub struct EmojiPick {
    current: Option<(CustomEmojiId, Instant)>,
}

impl EmojiPick {
    /// Follows the session at `now`: no emoji between sessions or from an empty `pool`; else
    /// the one picked, or a new one taken from `pool` by `random` when that one is no longer
    /// in it or was picked `repick` ago. A new pick differs from the last where it can.
    pub fn follow(
        &mut self,
        in_session: bool,
        pool: &[CustomEmojiId],
        repick: Option<Duration>,
        now: Instant,
        random: u64,
    ) {
        if !in_session || pool.is_empty() {
            self.current = None;
            return;
        }
        let keep = self.current.as_ref().is_some_and(|(id, picked_at)| {
            pool.contains(id)
                && repick.is_none_or(|every| now.saturating_duration_since(*picked_at) < every)
        });
        if keep {
            return;
        }
        let last = self.current.take().map(|(id, _)| id);
        let others: Vec<&CustomEmojiId> = pool
            .iter()
            .filter(|id| Some(*id) != last.as_ref())
            .collect();
        let choices = if others.is_empty() {
            pool.iter().collect()
        } else {
            others
        };
        let index = u64::try_from(choices.len())
            .ok()
            .and_then(|len| random.checked_rem(len))
            .and_then(|index| usize::try_from(index).ok())
            .unwrap_or(0);
        self.current = choices.get(index).map(|&id| (id.clone(), now));
    }

    /// The emoji picked; `None` for none.
    #[must_use]
    pub fn emoji(&self) -> Option<&CustomEmojiId> {
        self.current.as_ref().map(|(id, _)| id)
    }

    /// When [`Self::follow`] picks again, `repick` after the emoji picked; `None` without a
    /// pick or a `repick`.
    #[must_use]
    pub fn next_pick(&self, repick: Option<Duration>) -> Option<Instant> {
        let (_, picked_at) = self.current.as_ref()?;
        picked_at.checked_add(repick?)
    }
}

/// What the profile should show while a session broadcasts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    /// The bio.
    pub bio: String,
    /// The custom emoji of the emoji status; `None` leaves the user's own in place.
    pub emoji: Option<CustomEmojiId>,
}

/// A change to the owner's profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Put this text into the bio.
    Write(String),
    /// Set this emoji status.
    SetEmojiStatus(EmojiStatus),
    /// Put the user's own emoji status back, leaving the bio as it is.
    RestoreEmojiStatus,
    /// Put the user's own bio and emoji status back.
    Restore,
}

/// What the state holds of the user's own profile, so the app's may be in its place, even
/// from an earlier run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Saved {
    /// The bio or the emoji status.
    pub any: bool,
    /// The emoji status.
    pub emoji_status: bool,
}

/// The change that brings the profile to `wanted` at `now`, in Unix seconds: the bio, then
/// the emoji status, while a session lasts; the user's own between sessions. `written` is what
/// this run last put into the profile. The app's emoji status is set again a while before it
/// expires.
#[must_use]
pub fn next_change(
    wanted: Option<&Wanted>,
    written: &Written,
    saved: Saved,
    now: i64,
) -> Option<Change> {
    let Some(wanted) = wanted else {
        return saved.any.then_some(Change::Restore);
    };
    if written.bio() != Some(wanted.bio.as_str()) {
        return Some(Change::Write(wanted.bio.clone()));
    }
    let Some(emoji) = &wanted.emoji else {
        return saved.emoji_status.then_some(Change::RestoreEmojiStatus);
    };
    let lasts = written.emoji_status().is_some_and(|status| {
        &status.custom_emoji_id == emoji
            && status.expires_at.is_some_and(|expires_at| {
                expires_at > now.saturating_add(EMOJI_STATUS_RENEWAL_SECS)
            })
    });
    (!lasts).then(|| {
        Change::SetEmojiStatus(EmojiStatus {
            custom_emoji_id: emoji.clone(),
            expires_at: Some(now.saturating_add(EMOJI_STATUS_LIFETIME_SECS)),
        })
    })
}

/// What this run knows the profile holds of its own: the text and the emoji status it last
/// set, each while known to be there.
#[derive(Debug, Default)]
pub struct Written {
    bio: Option<String>,
    emoji_status: Option<EmojiStatus>,
}

impl Written {
    /// The text this run last wrote, while it is known to be in the bio.
    #[must_use]
    pub fn bio(&self) -> Option<&str> {
        self.bio.as_deref()
    }

    /// The emoji status this run last set, while it is known to be in place.
    #[must_use]
    pub fn emoji_status(&self) -> Option<&EmojiStatus> {
        self.emoji_status.as_ref()
    }

    /// Records how `change` went. After a failure the part it changed is unknown: a write
    /// may have landed, a restore may have put the bio back but not the emoji status.
    pub fn record(&mut self, change: Change, succeeded: bool) {
        match change {
            Change::Write(bio) => self.bio = succeeded.then_some(bio),
            Change::SetEmojiStatus(status) => self.emoji_status = succeeded.then_some(status),
            Change::RestoreEmojiStatus => self.emoji_status = None,
            Change::Restore => *self = Self::default(),
        }
    }
}

/// When the next profile write may go out.
#[derive(Debug, Default)]
pub struct Pacer {
    not_before: Option<Instant>,
    /// The wait is for a failure, not the gap after a write.
    after_failure: bool,
}

impl Pacer {
    /// Whether a write may go out at `now`.
    #[must_use]
    pub fn ready(&self, now: Instant) -> bool {
        self.not_before.is_none_or(|not_before| now >= not_before)
    }

    /// A write went out at `now`.
    pub fn written(&mut self, now: Instant) {
        self.not_before = now.checked_add(MIN_WRITE_GAP);
        self.after_failure = false;
    }

    /// A write failed at `now`: waits [`RETRY_DELAY`], or longer when Telegram asks to.
    pub fn failed(&mut self, now: Instant, error: &ProfileError) {
        let delay = match error {
            ProfileError::Telegram(error) => retry_delay(RETRY_DELAY, error),
            _ => RETRY_DELAY,
        };
        self.not_before = now.checked_add(delay);
        self.after_failure = true;
    }

    /// Lets the next write go out at once, such as when the Business connection changed.
    pub fn reset(&mut self) {
        self.not_before = None;
        self.after_failure = false;
    }

    /// Lets the next write go out at once unless it waits for a failure: a pause or resume
    /// skips the gap between writes, but must not cut short a rate limit.
    pub fn skip_gap(&mut self) {
        if !self.after_failure {
            self.not_before = None;
        }
    }
}

/// How long to wait after a failed call: `base`, or longer when Telegram asks to, up to
/// [`MAX_RETRY_DELAY`].
#[must_use]
pub fn retry_delay(base: Duration, error: &TelegramError) -> Duration {
    match error {
        TelegramError::Api {
            retry_after: Some(seconds),
            ..
        } => Duration::from_secs(*seconds).clamp(base, MAX_RETRY_DELAY),
        _ => base,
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

    fn track(title: &str) -> Track {
        Track {
            title: title.to_owned(),
            artist: "Artist".to_owned(),
        }
    }

    fn playing(title: &str) -> MediaSession {
        MediaSession {
            app_id: "Spotify.exe".to_owned(),
            status: crate::media::PlaybackStatus::Playing,
            kind: crate::media::MediaKind::Music,
            track: track(title),
        }
    }

    fn rate_limit(seconds: u64) -> TelegramError {
        TelegramError::Api {
            method: "setBusinessAccountBio",
            code: 429,
            description: "Too Many Requests".to_owned(),
            retry_after: Some(seconds),
        }
    }

    fn rate_limited(seconds: u64) -> ProfileError {
        ProfileError::Telegram(rate_limit(seconds))
    }

    #[test]
    fn status_follows_the_session() {
        assert_eq!(status(true, false, false), Status::Broadcasting);
        assert_eq!(status(false, false, false), Status::Idle);
    }

    #[test]
    fn pause_wins_over_a_session() {
        assert_eq!(status(true, true, false), Status::Paused);
        assert_eq!(status(false, true, false), Status::Paused);
    }

    #[test]
    fn a_problem_is_an_error_even_between_sessions_or_paused() {
        assert_eq!(status(true, false, true), Status::Error);
        assert_eq!(status(false, false, true), Status::Error);
        assert_eq!(status(false, true, true), Status::Error);
    }

    #[test]
    fn session_starts_on_play_and_follows_the_track() {
        let start = Instant::now();
        let mut listening = Listening::default();
        assert_eq!(listening.track(), None);

        listening.observe(start, Some(&playing("One")));
        assert_eq!(listening.track(), Some(&track("One")));

        listening.observe(start + Duration::from_secs(1), Some(&playing("Two")));
        assert_eq!(listening.track(), Some(&track("Two")));
    }

    #[test]
    fn short_gap_between_tracks_keeps_the_session() {
        let start = Instant::now();
        let mut listening = Listening::default();
        listening.observe(start, Some(&playing("One")));
        listening.observe(start + END_GRACE - Duration::from_millis(1), None);
        assert_eq!(listening.track(), Some(&track("One")));
    }

    #[test]
    fn session_ends_once_playback_stopped_for_the_grace() {
        let start = Instant::now();
        let mut listening = Listening::default();
        listening.observe(start, Some(&playing("One")));
        listening.observe(start + Duration::from_secs(1), None);
        listening.observe(start + END_GRACE, None);
        assert_eq!(listening.track(), None);
    }

    #[test]
    fn ended_session_is_over_at_once() {
        let start = Instant::now();
        let mut listening = Listening::default();
        listening.observe(start, Some(&playing("One")));
        listening.end();
        assert_eq!(listening.track(), None);
    }

    #[test]
    fn grace_counts_from_the_last_moment_seen_playing() {
        let start = Instant::now();
        let mut listening = Listening::default();
        listening.observe(start, Some(&playing("One")));
        listening.observe(start + Duration::from_secs(4), Some(&playing("One")));
        listening.observe(start + END_GRACE, None);
        assert_eq!(listening.track(), Some(&track("One")));
    }

    /// A moment in Unix seconds.
    const NOW: i64 = 1_000_000;

    const NOTHING_SAVED: Saved = Saved {
        any: false,
        emoji_status: false,
    };
    const BIO_SAVED: Saved = Saved {
        any: true,
        emoji_status: false,
    };
    const ALL_SAVED: Saved = Saved {
        any: true,
        emoji_status: true,
    };

    fn emoji(id: &str) -> CustomEmojiId {
        CustomEmojiId::parse(id).unwrap()
    }

    fn wanted(bio: &str, emoji_id: Option<&str>) -> Wanted {
        Wanted {
            bio: bio.to_owned(),
            emoji: emoji_id.map(emoji),
        }
    }

    fn written(bio: Option<&str>, status: Option<EmojiStatus>) -> Written {
        let mut written = Written::default();
        if let Some(bio) = bio {
            written.record(Change::Write(bio.to_owned()), true);
        }
        if let Some(status) = status {
            written.record(Change::SetEmojiStatus(status), true);
        }
        written
    }

    fn app_status(id: &str, expires_at: i64) -> EmojiStatus {
        EmojiStatus {
            custom_emoji_id: emoji(id),
            expires_at: Some(expires_at),
        }
    }

    #[test]
    fn new_text_is_written() {
        assert_eq!(
            next_change(
                Some(&wanted("🎧 A — B", None)),
                &Written::default(),
                NOTHING_SAVED,
                NOW
            ),
            Some(Change::Write("🎧 A — B".to_owned()))
        );
        assert_eq!(
            next_change(
                Some(&wanted("🎧 A — C", None)),
                &written(Some("🎧 A — B"), None),
                BIO_SAVED,
                NOW
            ),
            Some(Change::Write("🎧 A — C".to_owned()))
        );
    }

    #[test]
    fn text_already_written_is_not_written_again() {
        assert_eq!(
            next_change(
                Some(&wanted("🎧 A — B", None)),
                &written(Some("🎧 A — B"), None),
                BIO_SAVED,
                NOW
            ),
            None
        );
    }

    #[test]
    fn end_of_session_restores_the_users_own() {
        assert_eq!(
            next_change(None, &written(Some("🎧 A — B"), None), BIO_SAVED, NOW),
            Some(Change::Restore)
        );
    }

    #[test]
    fn stale_profile_from_an_earlier_run_is_restored() {
        assert_eq!(
            next_change(None, &Written::default(), BIO_SAVED, NOW),
            Some(Change::Restore)
        );
    }

    #[test]
    fn nothing_to_do_between_sessions_with_nothing_saved() {
        assert_eq!(
            next_change(None, &Written::default(), NOTHING_SAVED, NOW),
            None
        );
    }

    #[test]
    fn emoji_status_is_set_after_the_bio_for_the_lifetime() {
        let wanted = wanted("🎧 A", Some("7"));
        assert_eq!(
            next_change(Some(&wanted), &Written::default(), NOTHING_SAVED, NOW),
            Some(Change::Write("🎧 A".to_owned()))
        );
        assert_eq!(
            next_change(Some(&wanted), &written(Some("🎧 A"), None), BIO_SAVED, NOW),
            Some(Change::SetEmojiStatus(app_status(
                "7",
                NOW + EMOJI_STATUS_LIFETIME_SECS
            )))
        );
    }

    #[test]
    fn emoji_status_is_renewed_only_once_close_to_its_expiry() {
        let wanted = wanted("🎧 A", Some("7"));
        let set_at = NOW - EMOJI_STATUS_LIFETIME_SECS + EMOJI_STATUS_RENEWAL_SECS;
        let fresh = written(
            Some("🎧 A"),
            Some(app_status("7", set_at + EMOJI_STATUS_LIFETIME_SECS + 1)),
        );
        assert_eq!(next_change(Some(&wanted), &fresh, ALL_SAVED, NOW), None);
        let due = written(
            Some("🎧 A"),
            Some(app_status("7", set_at + EMOJI_STATUS_LIFETIME_SECS)),
        );
        assert_eq!(
            next_change(Some(&wanted), &due, ALL_SAVED, NOW),
            Some(Change::SetEmojiStatus(app_status(
                "7",
                NOW + EMOJI_STATUS_LIFETIME_SECS
            )))
        );
    }

    #[test]
    fn another_emoji_is_set_at_once() {
        let current = written(Some("🎧 A"), Some(app_status("7", NOW + 500)));
        assert_eq!(
            next_change(Some(&wanted("🎧 A", Some("8"))), &current, ALL_SAVED, NOW),
            Some(Change::SetEmojiStatus(app_status(
                "8",
                NOW + EMOJI_STATUS_LIFETIME_SECS
            )))
        );
    }

    #[test]
    fn no_emoji_wanted_puts_the_users_own_status_back_and_keeps_the_bio() {
        let current = written(Some("🎧 A"), Some(app_status("7", NOW + 500)));
        assert_eq!(
            next_change(Some(&wanted("🎧 A", None)), &current, ALL_SAVED, NOW),
            Some(Change::RestoreEmojiStatus)
        );
        assert_eq!(
            next_change(Some(&wanted("🎧 A", None)), &current, BIO_SAVED, NOW),
            None
        );
    }

    #[test]
    fn failed_write_is_written_again_on_return_to_the_earlier_track() {
        let mut written = written(Some("🎧 A"), None);
        // The write of B may have landed even though it failed.
        written.record(Change::Write("🎧 B".to_owned()), false);
        assert_eq!(
            next_change(Some(&wanted("🎧 A", None)), &written, BIO_SAVED, NOW),
            Some(Change::Write("🎧 A".to_owned()))
        );
    }

    #[test]
    fn failed_emoji_status_is_set_again_and_keeps_the_bio_known() {
        let mut written = written(Some("🎧 A"), Some(app_status("7", NOW + 500)));
        written.record(Change::SetEmojiStatus(app_status("8", NOW + 600)), false);
        assert_eq!(written.bio(), Some("🎧 A"));
        assert_eq!(written.emoji_status(), None);
    }

    #[test]
    fn half_done_restore_writes_the_track_again_when_it_resumes() {
        let mut written = written(Some("🎧 A"), None);
        // The bio came back, the emoji status did not.
        written.record(Change::Restore, false);
        assert_eq!(
            next_change(Some(&wanted("🎧 A", None)), &written, ALL_SAVED, NOW),
            Some(Change::Write("🎧 A".to_owned()))
        );
    }

    #[test]
    fn successful_restore_forgets_the_text_and_the_status() {
        let mut written = written(Some("🎧 A"), Some(app_status("7", NOW + 500)));
        written.record(Change::Restore, true);
        assert_eq!(written.bio(), None);
        assert_eq!(written.emoji_status(), None);
    }

    #[test]
    fn restoring_the_emoji_status_keeps_the_bio_known() {
        let mut written = written(Some("🎧 A"), Some(app_status("7", NOW + 500)));
        written.record(Change::RestoreEmojiStatus, true);
        assert_eq!(written.bio(), Some("🎧 A"));
        assert_eq!(written.emoji_status(), None);
    }

    fn pool(ids: &[&str]) -> Vec<CustomEmojiId> {
        ids.iter().map(|id| emoji(id)).collect()
    }

    #[test]
    fn no_emoji_between_sessions_or_from_an_empty_pool() {
        let start = Instant::now();
        let mut pick = EmojiPick::default();
        pick.follow(false, &pool(&["1"]), None, start, 0);
        assert_eq!(pick.emoji(), None);
        pick.follow(true, &[], None, start, 0);
        assert_eq!(pick.emoji(), None);
    }

    #[test]
    fn the_pick_is_kept_for_the_session() {
        let start = Instant::now();
        let mut pick = EmojiPick::default();
        let ids = pool(&["1", "2", "3"]);
        pick.follow(true, &ids, None, start, 1);
        assert_eq!(pick.emoji(), Some(&emoji("2")));
        pick.follow(true, &ids, None, start + Duration::from_secs(3600), 2);
        assert_eq!(pick.emoji(), Some(&emoji("2")));
    }

    #[test]
    fn a_new_session_picks_again() {
        let start = Instant::now();
        let mut pick = EmojiPick::default();
        let ids = pool(&["1", "2"]);
        pick.follow(true, &ids, None, start, 0);
        pick.follow(false, &ids, None, start, 0);
        pick.follow(true, &ids, None, start, 1);
        assert_eq!(pick.emoji(), Some(&emoji("2")));
    }

    #[test]
    fn an_emoji_taken_out_of_the_pool_is_replaced() {
        let start = Instant::now();
        let mut pick = EmojiPick::default();
        pick.follow(true, &pool(&["1", "2"]), None, start, 0);
        pick.follow(true, &pool(&["2", "3"]), None, start, 0);
        assert_eq!(pick.emoji(), Some(&emoji("2")));
    }

    #[test]
    fn every_n_minutes_picks_another_once_the_time_is_up() {
        let start = Instant::now();
        let every = Some(Duration::from_secs(300));
        let mut pick = EmojiPick::default();
        let ids = pool(&["1", "2"]);
        pick.follow(true, &ids, every, start, 0);
        pick.follow(true, &ids, every, start + Duration::from_secs(299), 0);
        assert_eq!(pick.emoji(), Some(&emoji("1")));
        // The same random number would pick 1 again: the last one is left out.
        pick.follow(true, &ids, every, start + Duration::from_secs(300), 0);
        assert_eq!(pick.emoji(), Some(&emoji("2")));
    }

    #[test]
    fn the_next_pick_is_due_only_every_n_minutes() {
        let start = Instant::now();
        let every = Duration::from_secs(300);
        let mut pick = EmojiPick::default();
        assert_eq!(pick.next_pick(Some(every)), None);
        pick.follow(true, &pool(&["1", "2"]), Some(every), start, 0);
        assert_eq!(pick.next_pick(Some(every)), Some(start + every));
        assert_eq!(pick.next_pick(None), None);
    }

    #[test]
    fn a_pool_of_one_picks_it_again() {
        let start = Instant::now();
        let every = Some(Duration::from_secs(300));
        let mut pick = EmojiPick::default();
        pick.follow(true, &pool(&["1"]), every, start, 5);
        pick.follow(
            true,
            &pool(&["1"]),
            every,
            start + Duration::from_secs(300),
            5,
        );
        assert_eq!(pick.emoji(), Some(&emoji("1")));
    }

    #[test]
    fn pacer_spaces_writes() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        assert!(pacer.ready(start));

        pacer.written(start);
        assert!(!pacer.ready(start + MIN_WRITE_GAP - Duration::from_millis(1)));
        assert!(pacer.ready(start + MIN_WRITE_GAP));
    }

    #[test]
    fn pacer_waits_after_a_failure() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.failed(start, &ProfileError::NoOwner);
        assert!(!pacer.ready(start + RETRY_DELAY - Duration::from_millis(1)));
        assert!(pacer.ready(start + RETRY_DELAY));
    }

    #[test]
    fn pacer_honours_a_longer_rate_limit() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.failed(start, &rate_limited(120));
        assert!(!pacer.ready(start + Duration::from_secs(119)));
        assert!(pacer.ready(start + Duration::from_secs(120)));
    }

    #[test]
    fn pacer_caps_a_rate_limit_from_the_network() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.failed(start, &rate_limited(u64::MAX));
        assert!(pacer.ready(start + MAX_RETRY_DELAY));
    }

    #[test]
    fn retry_delay_is_the_base_without_a_rate_limit() {
        let refused = TelegramError::Api {
            method: "getUpdates",
            code: 409,
            description: "Conflict".to_owned(),
            retry_after: None,
        };
        let base = Duration::from_secs(30);
        assert_eq!(retry_delay(base, &refused), base);
        assert_eq!(
            retry_delay(base, &rate_limit(120)),
            Duration::from_secs(120)
        );
    }

    #[test]
    fn reset_lets_the_next_write_go_at_once() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.failed(start, &ProfileError::NoBusinessLink);
        pacer.reset();
        assert!(pacer.ready(start));
    }

    #[test]
    fn skipping_the_gap_lets_a_write_go_at_once() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.written(start);
        pacer.skip_gap();
        assert!(pacer.ready(start));
    }

    #[test]
    fn skipping_the_gap_keeps_a_rate_limit() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.failed(start, &rate_limited(120));
        pacer.skip_gap();
        assert!(!pacer.ready(start + Duration::from_secs(119)));
    }

    #[test]
    fn a_write_after_a_failure_makes_the_gap_skippable_again() {
        let start = Instant::now();
        let mut pacer = Pacer::default();
        pacer.failed(start, &ProfileError::NoOwner);
        pacer.written(start + RETRY_DELAY);
        pacer.skip_gap();
        assert!(pacer.ready(start + RETRY_DELAY));
    }
}
//endregion
