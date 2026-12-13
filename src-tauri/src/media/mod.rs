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
    /// The players allowed when first seen: Spotify only, the desktop installer and the
    /// Microsoft Store build.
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

/// The session to broadcast: the first playing one with a title whose kind passes
/// [`is_listenable`].
#[must_use]
pub fn now_playing(sessions: &[MediaSession], music_only: bool) -> Option<&MediaSession> {
    sessions.iter().find(|s| {
        s.status == PlaybackStatus::Playing
            && is_listenable(s.kind, music_only)
            && !s.track.title.trim().is_empty()
    })
}

/// The session to show: the one now playing, else one paused, if it has a title and its kind
/// passes [`is_listenable`].
#[must_use]
pub fn current(sessions: &[MediaSession], music_only: bool) -> Option<&MediaSession> {
    let shown = |status: PlaybackStatus| {
        sessions.iter().find(move |s| {
            s.status == status
                && is_listenable(s.kind, music_only)
                && !s.track.title.trim().is_empty()
        })
    };
    shown(PlaybackStatus::Playing).or_else(|| shown(PlaybackStatus::Paused))
}

/// Without `music_only`, only a kind the player states rules a session out: many players
/// report none. With it, only music passes, and a player that reports no kind never does.
#[must_use]
pub fn is_listenable(kind: MediaKind, music_only: bool) -> bool {
    if music_only {
        kind == MediaKind::Music
    } else {
        !matches!(kind, MediaKind::Video | MediaKind::Image)
    }
}

/// Browsers by the id they give their media sessions. Chromium-based ones use their brand,
/// sometimes followed by `.` and a suffix for the install, so a match is the name alone or
/// the name and a suffix. A browser is never listed among the players: its one id covers
/// every tab, not just the music.
const BROWSER_IDS: [&str; 24] = [
    "chrome",
    "chromebeta",
    "chromedev",
    "chromecanary",
    "chromium",
    "msedge",
    "msedgebeta",
    "msedgedev",
    "msedgecanary",
    "brave",
    "brave-browser",
    "vivaldi",
    "opera",
    "opera gx",
    "operastable",
    "operabeta",
    "operadeveloper",
    "operagxstable",
    "yandex",
    "yandexbrowser",
    "thorium",
    // Firefox and Firefox Developer Edition, which name their sessions by a hash.
    "308046b0af4a39cb",
    "6f193ccc56814779",
    // Arc, a packaged app: its publisher, then `.Arc_…`.
    "thebrowsercompany",
];

/// The programs behind browsers, for those that name a session after their program.
/// `browser.exe` is Yandex Browser's.
const BROWSER_PROGRAMS: [&str; 15] = [
    "chrome.exe",
    "chromium.exe",
    "msedge.exe",
    "brave.exe",
    "vivaldi.exe",
    "opera.exe",
    "browser.exe",
    "thorium.exe",
    "arc.exe",
    "firefox.exe",
    "waterfox.exe",
    "librewolf.exe",
    "floorp.exe",
    "zen.exe",
    "iexplore.exe",
];

/// Whether `app_id` belongs to a browser the app knows.
#[must_use]
pub fn is_browser(app_id: &str) -> bool {
    let id = app_id.to_ascii_lowercase();
    if BROWSER_PROGRAMS.contains(&id.as_str()) {
        return true;
    }
    BROWSER_IDS.iter().any(|browser| {
        id.strip_prefix(browser)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '_', '!']))
    })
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
            now_playing(&sessions, false).map(|s| s.track.title.as_str()),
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
        assert_eq!(now_playing(&sessions, false), None);
    }

    #[test]
    fn current_prefers_the_playing_session_to_a_paused_one() {
        let sessions = [
            session("a", PlaybackStatus::Paused, "Paused song"),
            session("b", PlaybackStatus::Playing, "Song"),
        ];
        assert_eq!(
            current(&sessions, false).map(|s| s.app_id.as_str()),
            Some("b")
        );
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
        assert_eq!(
            current(&sessions, false).map(|s| s.app_id.as_str()),
            Some("c")
        );
    }

    #[test]
    fn nothing_current_without_a_playing_or_paused_session() {
        let sessions = [session("a", PlaybackStatus::Stopped, "Song")];
        assert_eq!(current(&sessions, false), None);
    }

    #[test]
    fn music_only_lets_only_music_through() {
        let mut unknown = session("a", PlaybackStatus::Playing, "Episode");
        unknown.kind = MediaKind::Unknown;
        let song = session("b", PlaybackStatus::Playing, "Song");
        let sessions = [unknown, song];
        assert_eq!(
            now_playing(&sessions, true).map(|s| s.app_id.as_str()),
            Some("b")
        );
        assert_eq!(
            current(&sessions[..1], true).map(|s| s.app_id.as_str()),
            None
        );
    }

    #[test]
    fn browsers_are_known_in_any_case() {
        for app_id in [
            "MSEdge",
            "CHROME.EXE",
            "308046B0AF4A39CB",
            "Opera",
            "opera.exe",
            "Opera GX",
            "OperaStable",
            "OperaGXStable",
            "Vivaldi",
            "Brave",
            "Yandex",
            "browser.exe",
            "librewolf.exe",
        ] {
            assert!(is_browser(app_id), "{app_id}");
        }
    }

    #[test]
    fn a_browser_with_an_install_suffix_is_known() {
        assert!(is_browser("Chrome.UserData.ABCDEF"));
        assert!(is_browser("Vivaldi.XYZ123"));
        assert!(is_browser("TheBrowserCompany.Arc_ttt1ap7aakyb4!Arc"));
    }

    #[test]
    fn players_named_like_a_browser_are_not_taken_for_one() {
        for app_id in [
            "Spotify.exe",
            "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify",
            "Operator.exe",
            "chromecast-player.exe",
            "foobar2000.exe",
            "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
        ] {
            assert!(!is_browser(app_id), "{app_id}");
        }
    }

    #[test]
    fn video_and_images_are_skipped() {
        let mut video = session("a", PlaybackStatus::Playing, "Film");
        video.kind = MediaKind::Video;
        let mut images = session("b", PlaybackStatus::Playing, "Slideshow");
        images.kind = MediaKind::Image;
        let song = session("c", PlaybackStatus::Playing, "Song");
        assert_eq!(
            now_playing(&[video, images, song], false).map(|s| s.track.title.as_str()),
            Some("Song")
        );
    }

    #[test]
    fn session_of_unknown_kind_plays() {
        let mut unknown = session("a", PlaybackStatus::Playing, "Song");
        unknown.kind = MediaKind::Unknown;
        assert_eq!(
            now_playing(&[unknown], false).map(|s| s.track.title.as_str()),
            Some("Song")
        );
    }
}
//endregion
