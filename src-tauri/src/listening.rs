//! Listening sessions, and the pace of profile writes: what the profile should show, and
//! when the app may next change it.

use std::time::{Duration, Instant};

use serde::Serialize;

use crate::media::{MediaSession, Track};
use crate::profile::ProfileError;
use crate::telegram::TelegramError;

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

/// A change to the owner's profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Put this text into the bio.
    Write(String),
    /// Put the user's own bio and emoji status back.
    Restore,
}

/// The change that brings the profile to `wanted`: the bio while a session lasts, `None`
/// between sessions. `written` is the text this run last put into the bio; `saved` says the
/// state holds the user's own profile, so the app's may still be in its place, even from an
/// earlier run.
#[must_use]
pub fn next_change(wanted: Option<&str>, written: Option<&str>, saved: bool) -> Option<Change> {
    match wanted {
        Some(bio) if written == Some(bio) => None,
        Some(bio) => Some(Change::Write(bio.to_owned())),
        None if saved => Some(Change::Restore),
        None => None,
    }
}

/// What this run knows the bio holds: the text it last wrote, or nothing known.
#[derive(Debug, Default)]
pub struct Written(Option<String>);

impl Written {
    /// The text this run last wrote, while it is known to be in the bio.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        self.0.as_deref()
    }

    /// Records how `change` went. After a failure the bio is unknown: a write may have
    /// landed, a restore may have put the bio back but not the emoji status.
    pub fn record(&mut self, change: Change, succeeded: bool) {
        self.0 = match change {
            Change::Write(bio) if succeeded => Some(bio),
            _ => None,
        };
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

    #[test]
    fn new_text_is_written() {
        assert_eq!(
            next_change(Some("🎧 A — B"), None, false),
            Some(Change::Write("🎧 A — B".to_owned()))
        );
        assert_eq!(
            next_change(Some("🎧 A — C"), Some("🎧 A — B"), true),
            Some(Change::Write("🎧 A — C".to_owned()))
        );
    }

    #[test]
    fn text_already_written_is_not_written_again() {
        assert_eq!(next_change(Some("🎧 A — B"), Some("🎧 A — B"), true), None);
    }

    #[test]
    fn end_of_session_restores_the_users_own() {
        assert_eq!(
            next_change(None, Some("🎧 A — B"), true),
            Some(Change::Restore)
        );
    }

    #[test]
    fn stale_profile_from_an_earlier_run_is_restored() {
        assert_eq!(next_change(None, None, true), Some(Change::Restore));
    }

    #[test]
    fn nothing_to_do_between_sessions_with_nothing_saved() {
        assert_eq!(next_change(None, None, false), None);
    }

    #[test]
    fn failed_write_is_written_again_on_return_to_the_earlier_track() {
        let mut written = Written::default();
        written.record(Change::Write("🎧 A".to_owned()), true);
        // The write of B may have landed even though it failed.
        written.record(Change::Write("🎧 B".to_owned()), false);
        assert_eq!(
            next_change(Some("🎧 A"), written.text(), true),
            Some(Change::Write("🎧 A".to_owned()))
        );
    }

    #[test]
    fn half_done_restore_writes_the_track_again_when_it_resumes() {
        let mut written = Written::default();
        written.record(Change::Write("🎧 A".to_owned()), true);
        // The bio came back, the emoji status did not.
        written.record(Change::Restore, false);
        assert_eq!(
            next_change(Some("🎧 A"), written.text(), true),
            Some(Change::Write("🎧 A".to_owned()))
        );
    }

    #[test]
    fn successful_restore_forgets_the_text() {
        let mut written = Written::default();
        written.record(Change::Write("🎧 A".to_owned()), true);
        written.record(Change::Restore, true);
        assert_eq!(written.text(), None);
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
