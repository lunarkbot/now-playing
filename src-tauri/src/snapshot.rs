//! What the windows show of the engine: its status, the track, the bio it sends and the
//! allowed players.

use serde::Serialize;

use crate::listening::Status;
use crate::media::{MediaSession, PlaybackStatus};
use crate::problem::Problem;
use crate::settings::KnownPlayer;
use crate::telegram::EmojiStatus;

/// The engine as the windows show it. Sent to them as JSON, in camelCase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// What the app is doing.
    pub status: Status,
    /// The user paused broadcasting, whatever the status shows above it.
    pub paused: bool,
    /// The user's own bio and emoji status are in place: none of the app's is left to undo.
    pub restored: bool,
    /// What is wrong, while the status is an error.
    pub problem: Option<Problem>,
    /// The track broadcast; else the one playing, or else one paused, in an allowed player.
    pub track: Option<ShownTrack>,
    /// The text in the bio, while broadcasting.
    pub bio: Option<String>,
    /// The app's emoji status, while broadcasting with one set.
    pub emoji_status: Option<ShownEmojiStatus>,
    /// The allowed players, in the order first seen, each with what it is doing.
    pub players: Vec<Player>,
    /// Setup is not done: no bot token is stored or no owner is bound, so the engine waits.
    pub needs_setup: bool,
}

/// The app's emoji status and when another emoji takes its place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShownEmojiStatus {
    /// The custom emoji id.
    pub custom_emoji_id: String,
    /// When the next emoji is picked, in Unix seconds; `None` when the emoji stays for the
    /// session. Not its expiry, which the app keeps renewing.
    pub next_pick_at: Option<i64>,
}

/// A track and the player it is in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShownTrack {
    /// The title.
    pub title: String,
    /// The artist; empty when the player reports none.
    pub artist: String,
    /// The player's name.
    pub player: String,
    /// Its player plays it now. The broadcast track stays shown for a while after its player
    /// paused or stopped, so this comes from the sessions read last, not the broadcast.
    pub playing: bool,
}

/// An allowed player and what it is doing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Player {
    /// The player's name.
    pub name: String,
    /// Whether it plays.
    pub state: PlayerState,
}

/// What a player is doing, liveliest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayerState {
    /// Playing.
    Playing,
    /// Paused.
    Paused,
    /// Stopped, closed or with nothing loaded.
    Idle,
}

/// What is being broadcast: the session and the bio written for it.
#[derive(Debug, Clone, Copy)]
pub struct Broadcast<'a> {
    /// The player's session the bio follows, which may have just stopped.
    pub session: &'a MediaSession,
    /// The text in the bio.
    pub bio: &'a str,
    /// The app's emoji status, while one is set.
    pub emoji_status: Option<&'a EmojiStatus>,
    /// When the next emoji is picked, in Unix seconds; `None` when the emoji stays.
    pub next_emoji_at: Option<i64>,
}

/// What the engine is doing, apart from what plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Condition {
    /// What the app is doing.
    pub status: Status,
    /// The user paused broadcasting.
    pub paused: bool,
    /// None of the app's text is left in the profile to undo.
    pub restored: bool,
    /// What is wrong; sent only with an error.
    pub problem: Option<Problem>,
}

impl Snapshot {
    /// A snapshot with no sessions read, such as before the engine runs: idle, or in error
    /// for `problem`.
    #[must_use]
    pub fn empty(problem: Option<Problem>) -> Self {
        let status = if problem.is_some() {
            Status::Error
        } else {
            Status::Idle
        };
        let condition = Condition {
            status,
            paused: false,
            restored: true,
            problem,
        };
        Self::new(condition, &[], &[], None, None)
    }

    /// The snapshot while setup is not done: idle, waiting for the wizard.
    #[must_use]
    pub fn needing_setup() -> Self {
        Self {
            needs_setup: true,
            ..Self::empty(None)
        }
    }

    /// The snapshot in `condition`, of the allowed `players` and their `sessions`. The track
    /// shown is the broadcast one while there is one, since the bio still carries it for a
    /// moment after its player stopped; else `current`.
    #[must_use]
    pub fn new(
        condition: Condition,
        players: &[KnownPlayer],
        sessions: &[MediaSession],
        current: Option<&MediaSession>,
        broadcast: Option<Broadcast<'_>>,
    ) -> Self {
        let name_of = |app_id: &str| {
            players
                .iter()
                .find(|player| player.app_id.eq_ignore_ascii_case(app_id))
                .map_or_else(|| player_name(app_id), |player| player.name.clone())
        };
        let shown = broadcast.map(|b| b.session).or(current);
        Self {
            status: condition.status,
            paused: condition.paused,
            restored: condition.restored,
            problem: condition
                .problem
                .filter(|_| condition.status == Status::Error),
            track: shown.map(|session| ShownTrack {
                title: session.track.title.clone(),
                artist: session.track.artist.clone(),
                player: name_of(&session.app_id),
                playing: sessions.iter().any(|live| {
                    live.status == PlaybackStatus::Playing
                        && live.app_id.eq_ignore_ascii_case(&session.app_id)
                        && live.track == session.track
                }),
            }),
            bio: broadcast.map(|b| b.bio.to_owned()),
            emoji_status: broadcast.and_then(|b| {
                b.emoji_status.map(|status| ShownEmojiStatus {
                    custom_emoji_id: status.custom_emoji_id.as_str().to_owned(),
                    next_pick_at: b.next_emoji_at,
                })
            }),
            players: players
                .iter()
                .filter(|player| player.allowed)
                .map(|player| Player {
                    name: player.name.clone(),
                    // A player may have several sessions: the liveliest one tells.
                    state: sessions
                        .iter()
                        .filter(|session| session.app_id.eq_ignore_ascii_case(&player.app_id))
                        .map(|session| match session.status {
                            PlaybackStatus::Playing => PlayerState::Playing,
                            PlaybackStatus::Paused => PlayerState::Paused,
                            _ => PlayerState::Idle,
                        })
                        .min()
                        .unwrap_or(PlayerState::Idle),
                })
                .collect(),
            needs_setup: false,
        }
    }
}

/// A readable name from an AppUserModelID: the app's part of a packaged app's id
/// (`Publisher.Name_hash!App`), or the program's name without `.exe`.
#[must_use]
pub fn player_name(app_id: &str) -> String {
    let name = app_id.rsplit_once('!').map_or(app_id, |(_, app)| app);
    let name = name
        .len()
        .checked_sub(4)
        .filter(|&stem| {
            name.get(stem..)
                .is_some_and(|ext| ext.eq_ignore_ascii_case(".exe"))
        })
        .and_then(|stem| name.get(..stem))
        .unwrap_or(name);
    name.to_owned()
}

//region Unit Tests
#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "serde_json::json! unwraps its own literal"
)]
mod tests {
    use super::*;
    use crate::media::{MediaKind, Track};

    fn session(app_id: &str, status: PlaybackStatus, title: &str) -> MediaSession {
        MediaSession {
            app_id: app_id.to_owned(),
            status,
            kind: MediaKind::Music,
            track: Track {
                title: title.to_owned(),
                artist: "M83".to_owned(),
            },
        }
    }

    #[test]
    fn packaged_app_is_named_after_its_app_part() {
        assert_eq!(
            player_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"),
            "Spotify"
        );
    }

    #[test]
    fn desktop_program_is_named_without_exe() {
        assert_eq!(player_name("Spotify.exe"), "Spotify");
        assert_eq!(player_name("vlc.EXE"), "vlc");
    }

    #[test]
    fn other_ids_are_kept() {
        assert_eq!(player_name("foobar2000"), "foobar2000");
        assert_eq!(player_name(".exe"), "");
        assert_eq!(player_name("exe"), "exe");
        assert_eq!(player_name("é.exe"), "é");
    }

    fn condition(status: Status) -> Condition {
        Condition {
            status,
            paused: false,
            restored: false,
            problem: None,
        }
    }

    fn known(app_id: &str, name: &str, allowed: bool) -> KnownPlayer {
        KnownPlayer {
            app_id: app_id.to_owned(),
            name: name.to_owned(),
            allowed,
        }
    }

    #[test]
    fn track_comes_from_the_broadcast_named_as_known() {
        let sessions = [session(
            "Spotify.exe",
            PlaybackStatus::Playing,
            "Midnight City",
        )];
        let broadcast = Broadcast {
            session: &sessions[0],
            bio: "🎧 M83 — Midnight City",
            emoji_status: None,
            next_emoji_at: None,
        };
        let players = [known("Spotify.exe", "Spotify", true)];
        let snapshot = Snapshot::new(
            condition(Status::Broadcasting),
            &players,
            &sessions,
            None,
            Some(broadcast),
        );
        assert_eq!(
            snapshot.track,
            Some(ShownTrack {
                title: "Midnight City".to_owned(),
                artist: "M83".to_owned(),
                player: "Spotify".to_owned(),
                playing: true,
            })
        );
        assert_eq!(snapshot.bio.as_deref(), Some("🎧 M83 — Midnight City"));
    }

    #[test]
    fn players_are_the_allowed_ones_with_their_state_or_idle_without_a_session() {
        let sessions = [
            session("VLC.EXE", PlaybackStatus::Paused, "Song"),
            session("Spotify.exe", PlaybackStatus::Playing, "Song"),
        ];
        let players = [
            known("Spotify.exe", "Spotify", true),
            known("foobar2000.exe", "foobar2000", true),
            known("vlc.exe", "VLC media player", true),
            known("Microsoft.ZuneMusic!App", "Media Player", false),
        ];
        let snapshot = Snapshot::new(condition(Status::Idle), &players, &sessions, None, None);
        assert_eq!(
            snapshot.players,
            vec![
                Player {
                    name: "Spotify".to_owned(),
                    state: PlayerState::Playing
                },
                Player {
                    name: "foobar2000".to_owned(),
                    state: PlayerState::Idle
                },
                Player {
                    name: "VLC media player".to_owned(),
                    state: PlayerState::Paused
                },
            ]
        );
    }

    #[test]
    fn a_player_with_several_sessions_shows_its_liveliest() {
        let sessions = [
            session("vlc.exe", PlaybackStatus::Stopped, "Old"),
            session("vlc.exe", PlaybackStatus::Paused, "Other"),
            session("vlc.exe", PlaybackStatus::Playing, "Song"),
        ];
        let players = [known("vlc.exe", "VLC", true)];
        let snapshot = Snapshot::new(condition(Status::Idle), &players, &sessions, None, None);
        assert_eq!(snapshot.players[0].state, PlayerState::Playing);
    }

    #[test]
    fn emoji_status_is_shown_with_its_next_pick() {
        let sessions = [session("Spotify.exe", PlaybackStatus::Playing, "Song")];
        let status = EmojiStatus {
            custom_emoji_id: crate::telegram::CustomEmojiId::parse("5368324170671202286").unwrap(),
            expires_at: Some(1_700_000_600),
        };
        let broadcast = Broadcast {
            session: &sessions[0],
            bio: "🎧 M83 — Song",
            emoji_status: Some(&status),
            next_emoji_at: Some(1_700_000_900),
        };
        let json = serde_json::to_value(Snapshot::new(
            condition(Status::Broadcasting),
            &[],
            &sessions,
            None,
            Some(broadcast),
        ));
        assert_eq!(
            json.ok().map(|json| json["emojiStatus"].clone()),
            Some(serde_json::json!({
                "customEmojiId": "5368324170671202286",
                "nextPickAt": 1_700_000_900,
            }))
        );
    }

    #[test]
    fn broadcast_track_stays_shown_after_its_player_stopped() {
        let stopped = session("Spotify.exe", PlaybackStatus::Stopped, "Midnight City");
        let paused = session("vlc.exe", PlaybackStatus::Paused, "Other song");
        let broadcast = Broadcast {
            session: &stopped,
            bio: "🎧 M83 — Midnight City",
            emoji_status: None,
            next_emoji_at: None,
        };
        let snapshot = Snapshot::new(
            condition(Status::Broadcasting),
            &[],
            std::slice::from_ref(&paused),
            Some(&paused),
            Some(broadcast),
        );
        assert_eq!(
            snapshot
                .track
                .map(|track| (track.title, track.player, track.playing)),
            Some(("Midnight City".to_owned(), "Spotify".to_owned(), false))
        );
    }

    #[test]
    fn broadcast_track_is_not_playing_once_its_player_paused() {
        let broadcast_from = session("Spotify.exe", PlaybackStatus::Playing, "Midnight City");
        let live = [session(
            "SPOTIFY.EXE",
            PlaybackStatus::Paused,
            "Midnight City",
        )];
        let broadcast = Broadcast {
            session: &broadcast_from,
            bio: "🎧 M83 — Midnight City",
            emoji_status: None,
            next_emoji_at: None,
        };
        let snapshot = Snapshot::new(
            condition(Status::Broadcasting),
            &[],
            &live,
            None,
            Some(broadcast),
        );
        assert_eq!(snapshot.track.map(|track| track.playing), Some(false));
    }

    #[test]
    fn broadcast_track_is_not_playing_once_its_player_moved_on() {
        let broadcast_from = session("Spotify.exe", PlaybackStatus::Playing, "Midnight City");
        let live = [session("Spotify.exe", PlaybackStatus::Playing, "Next song")];
        let broadcast = Broadcast {
            session: &broadcast_from,
            bio: "🎧 M83 — Midnight City",
            emoji_status: None,
            next_emoji_at: None,
        };
        let snapshot = Snapshot::new(
            condition(Status::Broadcasting),
            &[],
            &live,
            None,
            Some(broadcast),
        );
        assert_eq!(snapshot.track.map(|track| track.playing), Some(false));
    }

    #[test]
    fn without_a_broadcast_there_is_no_bio_and_the_track_is_the_current_one() {
        let sessions = [session("Spotify.exe", PlaybackStatus::Paused, "Song")];
        let snapshot = Snapshot::new(
            condition(Status::Paused),
            &[],
            &sessions,
            Some(&sessions[0]),
            None,
        );
        assert_eq!(snapshot.bio, None);
        assert_eq!(
            snapshot.track.map(|track| track.title).as_deref(),
            Some("Song")
        );
    }

    #[test]
    fn engine_that_cannot_start_shows_its_problem() {
        let snapshot = Snapshot::empty(Some(Problem::Internal));
        assert_eq!(snapshot.status, Status::Error);
        assert_eq!(snapshot.problem, Some(Problem::Internal));
        assert_eq!(Snapshot::empty(None).status, Status::Idle);
    }

    #[test]
    fn setup_not_done_is_idle_and_says_so() {
        let snapshot = Snapshot::needing_setup();
        assert!(snapshot.needs_setup);
        assert_eq!(snapshot.status, Status::Idle);
        assert_eq!(snapshot.problem, None);
        assert!(!Snapshot::empty(None).needs_setup);
    }

    #[test]
    fn problem_is_sent_only_with_an_error() {
        let idle = Condition {
            problem: Some(Problem::Offline),
            ..condition(Status::Idle)
        };
        assert_eq!(Snapshot::new(idle, &[], &[], None, None).problem, None);
    }

    #[test]
    fn problem_serializes_in_camel_case() {
        let json = serde_json::to_value(Problem::TokenRejected).ok();
        assert_eq!(json, Some(serde_json::json!("tokenRejected")));
    }

    #[test]
    fn serializes_in_the_shape_the_windows_read() {
        let sessions = [session("Spotify.exe", PlaybackStatus::Paused, "Song")];
        let paused = Condition {
            paused: true,
            restored: true,
            ..condition(Status::Paused)
        };
        let players = [known("Spotify.exe", "Spotify", true)];
        let json = serde_json::to_value(Snapshot::new(
            paused,
            &players,
            &sessions,
            Some(&sessions[0]),
            None,
        ));
        assert_eq!(
            json.ok(),
            Some(serde_json::json!({
                "status": "paused",
                "paused": true,
                "restored": true,
                "problem": null,
                "track": {
                    "title": "Song",
                    "artist": "M83",
                    "player": "Spotify",
                    "playing": false,
                },
                "bio": null,
                "emojiStatus": null,
                "players": [{ "name": "Spotify", "state": "paused" }],
                "needsSetup": false,
            }))
        );
    }
}
//endregion
