//! What is playing: media sessions, filtered by the user's allow-list.

#[cfg(windows)]
pub mod smtc;

/// Whether a media session is playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackStatus {
    /// The player closed its media session.
    Closed,
    /// The player opened a session but has nothing loaded.
    Opened,
    /// The player is switching tracks.
    Changing,
    /// Playback stopped.
    Stopped,
    /// Playing.
    Playing,
    /// Paused.
    Paused,
}

/// What a session plays, as the player reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    /// Music.
    Music,
    /// Video.
    Video,
    /// Images, such as a slideshow.
    Image,
    /// The player reports no kind, or one this build does not know.
    Unknown,
}

/// A track as the player reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    /// The title.
    pub title: String,
    /// The artist; empty when the player reports none.
    pub artist: String,
}

/// A media session of an app on the allow-list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaSession {
    /// The app's AppUserModelID, the key of the allow-list.
    pub app_id: String,
    /// Whether it is playing.
    pub status: PlaybackStatus,
    /// What it plays.
    pub kind: MediaKind,
    /// What it has loaded.
    pub track: Track,
}

/// The apps whose media sessions the app may read, by AppUserModelID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowList {
    app_ids: Vec<String>,
}

impl Default for AllowList {
    /// Spotify only: the desktop installer and the Microsoft Store build.
    fn default() -> Self {
        Self::new(
            [
                "Spotify.exe",
                "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify",
            ]
            .map(String::from),
        )
    }
}

impl AllowList {
    /// An allow-list of the given AppUserModelIDs.
    pub fn new(app_ids: impl IntoIterator<Item = String>) -> Self {
        Self {
            app_ids: app_ids.into_iter().collect(),
        }
    }

    /// Whether the app may be read.
    #[must_use]
    pub fn permits(&self, app_id: &str) -> bool {
        // Windows compares AppUserModelIDs case-insensitively.
        self.app_ids
            .iter()
            .any(|id| id.eq_ignore_ascii_case(app_id))
    }

    /// Keeps the sessions of permitted apps, in order, from `(app id, session)` pairs.
    ///
    /// The privacy guard: a session dropped here is never read past its app id.
    pub fn retain<S>(&self, sessions: Vec<(String, S)>) -> Vec<(String, S)> {
        sessions
            .into_iter()
            .filter(|(app_id, _)| self.permits(app_id))
            .collect()
    }
}

/// The track to show: the first playing session's, if it has a title and is not a video or
/// images.
#[must_use]
pub fn now_playing(sessions: &[MediaSession]) -> Option<&Track> {
    sessions
        .iter()
        .find(|s| {
            s.status == PlaybackStatus::Playing
                && is_listenable(s.kind)
                && !s.track.title.trim().is_empty()
        })
        .map(|s| &s.track)
}

/// The session to show: the one now playing, else one paused, if it has a title and is not a
/// video or images.
#[must_use]
pub fn current(sessions: &[MediaSession]) -> Option<&MediaSession> {
    let shown = |status: PlaybackStatus| {
        sessions.iter().find(move |s| {
            s.status == status && is_listenable(s.kind) && !s.track.title.trim().is_empty()
        })
    };
    shown(PlaybackStatus::Playing).or_else(|| shown(PlaybackStatus::Paused))
}

/// Only a kind the player states rules a session out: many players report none.
fn is_listenable(kind: MediaKind) -> bool {
    !matches!(kind, MediaKind::Video | MediaKind::Image)
}

//region Unit Tests
#[cfg(test)]
mod tests {
    use super::*;

    fn session(app_id: &str, status: PlaybackStatus, title: &str) -> MediaSession {
        MediaSession {
            app_id: app_id.to_owned(),
            status,
            kind: MediaKind::Music,
            track: Track {
                title: title.to_owned(),
                artist: "Artist".to_owned(),
            },
        }
    }

    #[test]
    fn default_permits_spotify_in_any_case() {
        let allow = AllowList::default();
        assert!(allow.permits("Spotify.exe"));
        assert!(allow.permits("spotify.EXE"));
        assert!(allow.permits("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"));
    }

    #[test]
    fn default_refuses_other_players_and_browsers() {
        let allow = AllowList::default();
        for app_id in [
            "chrome",
            "MSEdge",
            "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
            "Spotify",
            "",
        ] {
            assert!(!allow.permits(app_id), "permitted {app_id:?}");
        }
    }

    #[test]
    fn retain_drops_sessions_of_apps_not_on_the_list() {
        let allow = AllowList::new(["Spotify.exe".to_owned(), "foobar2000.exe".to_owned()]);
        let kept = allow.retain(vec![
            ("chrome".to_owned(), 1),
            ("Spotify.exe".to_owned(), 2),
            ("vlc.exe".to_owned(), 3),
            ("foobar2000.exe".to_owned(), 4),
        ]);
        assert_eq!(
            kept,
            vec![
                ("Spotify.exe".to_owned(), 2),
                ("foobar2000.exe".to_owned(), 4)
            ]
        );
    }

    #[test]
    fn empty_list_permits_nothing() {
        let kept = AllowList::new([]).retain(vec![("Spotify.exe".to_owned(), ())]);
        assert!(kept.is_empty());
    }

    #[test]
    fn now_playing_takes_the_first_playing_session_with_a_title() {
        let sessions = [
            session("a", PlaybackStatus::Paused, "Paused song"),
            session("b", PlaybackStatus::Playing, "  "),
            session("c", PlaybackStatus::Playing, "Song"),
            session("d", PlaybackStatus::Playing, "Later song"),
        ];
        assert_eq!(
            now_playing(&sessions).map(|t| t.title.as_str()),
            Some("Song")
        );
    }

    #[test]
    fn nothing_plays_when_every_session_is_paused_or_stopped() {
        let sessions = [
            session("a", PlaybackStatus::Paused, "Song"),
            session("b", PlaybackStatus::Stopped, "Song"),
            session("c", PlaybackStatus::Changing, "Song"),
        ];
        assert_eq!(now_playing(&sessions), None);
    }

    #[test]
    fn current_prefers_the_playing_session_to_a_paused_one() {
        let sessions = [
            session("a", PlaybackStatus::Paused, "Paused song"),
            session("b", PlaybackStatus::Playing, "Song"),
        ];
        assert_eq!(current(&sessions).map(|s| s.app_id.as_str()), Some("b"));
    }

    #[test]
    fn current_falls_back_to_a_paused_session() {
        let mut video = session("a", PlaybackStatus::Paused, "Film");
        video.kind = MediaKind::Video;
        let sessions = [
            video,
            session("b", PlaybackStatus::Stopped, "Stopped song"),
            session("c", PlaybackStatus::Paused, "Paused song"),
        ];
        assert_eq!(current(&sessions).map(|s| s.app_id.as_str()), Some("c"));
    }

    #[test]
    fn nothing_current_without_a_playing_or_paused_session() {
        let sessions = [session("a", PlaybackStatus::Stopped, "Song")];
        assert_eq!(current(&sessions), None);
    }

    #[test]
    fn video_and_images_are_skipped() {
        let mut video = session("a", PlaybackStatus::Playing, "Film");
        video.kind = MediaKind::Video;
        let mut images = session("b", PlaybackStatus::Playing, "Slideshow");
        images.kind = MediaKind::Image;
        let song = session("c", PlaybackStatus::Playing, "Song");
        assert_eq!(
            now_playing(&[video, images, song]).map(|t| t.title.as_str()),
            Some("Song")
        );
    }

    #[test]
    fn session_of_unknown_kind_plays() {
        let mut unknown = session("a", PlaybackStatus::Playing, "Song");
        unknown.kind = MediaKind::Unknown;
        assert_eq!(
            now_playing(&[unknown]).map(|t| t.title.as_str()),
            Some("Song")
        );
    }
}
//endregion
