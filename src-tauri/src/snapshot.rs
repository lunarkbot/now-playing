//! What the windows show of the engine: its status, the track, the bio it sends and the
//! allowed players.

use serde::Serialize;

use crate::listening::Status;
use crate::media::{MediaSession, PlaybackStatus, current};
use crate::problem::Problem;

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
    /// The allowed players with a media session, in the order Windows lists them.
    pub players: Vec<Player>,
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

/// What a player is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
        Self::new(status, false, true, problem, &[], None)
    }

    /// The snapshot of `sessions` in `status`. While `broadcast` is given, its session is the
    /// track shown: the bio still carries it for a moment after the player stopped.
    #[must_use]
    pub fn new(
        status: Status,
        paused: bool,
        restored: bool,
        problem: Option<Problem>,
        sessions: &[MediaSession],
        broadcast: Option<Broadcast<'_>>,
    ) -> Self {
        let shown = broadcast.map(|b| b.session).or_else(|| current(sessions));
        Self {
            status,
            paused,
            restored,
            problem: problem.filter(|_| status == Status::Error),
            track: shown.map(|session| ShownTrack {
                title: session.track.title.clone(),
                artist: session.track.artist.clone(),
                player: player_name(&session.app_id),
            }),
            bio: broadcast.map(|b| b.bio.to_owned()),
            players: sessions
                .iter()
                .map(|session| Player {
                    name: player_name(&session.app_id),
                    state: match session.status {
                        PlaybackStatus::Playing => PlayerState::Playing,
                        PlaybackStatus::Paused => PlayerState::Paused,
                        _ => PlayerState::Idle,
                    },
                })
                .collect(),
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

    #[test]
    fn track_and_players_come_from_the_sessions() {
        let sessions = [
            session("vlc.exe", PlaybackStatus::Stopped, "Old"),
            session("Spotify.exe", PlaybackStatus::Playing, "Midnight City"),
        ];
        let broadcast = Broadcast {
            session: &sessions[1],
            bio: "🎧 M83 — Midnight City",
        };
        let snapshot = Snapshot::new(
            Status::Broadcasting,
            false,
            false,
            None,
            &sessions,
            Some(broadcast),
        );
        assert_eq!(
            snapshot.track,
            Some(ShownTrack {
                title: "Midnight City".to_owned(),
                artist: "M83".to_owned(),
                player: "Spotify".to_owned(),
            })
        );
        assert_eq!(snapshot.bio.as_deref(), Some("🎧 M83 — Midnight City"));
        assert_eq!(
            snapshot.players,
            vec![
                Player {
                    name: "vlc".to_owned(),
                    state: PlayerState::Idle
                },
                Player {
                    name: "Spotify".to_owned(),
                    state: PlayerState::Playing
                },
            ]
        );
    }

    #[test]
    fn broadcast_track_stays_shown_after_its_player_stopped() {
        let stopped = session("Spotify.exe", PlaybackStatus::Stopped, "Midnight City");
        let paused = session("vlc.exe", PlaybackStatus::Paused, "Other song");
        let broadcast = Broadcast {
            session: &stopped,
            bio: "🎧 M83 — Midnight City",
        };
        let snapshot = Snapshot::new(
            Status::Broadcasting,
            false,
            false,
            None,
            &[paused],
            Some(broadcast),
        );
        assert_eq!(
            snapshot.track.map(|track| (track.title, track.player)),
            Some(("Midnight City".to_owned(), "Spotify".to_owned()))
        );
    }

    #[test]
    fn without_a_broadcast_there_is_no_bio_and_the_track_is_the_current_one() {
        let sessions = [session("Spotify.exe", PlaybackStatus::Paused, "Song")];
        let snapshot = Snapshot::new(Status::Paused, true, true, None, &sessions, None);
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
    fn problem_is_sent_only_with_an_error() {
        let snapshot = Snapshot::new(Status::Idle, false, true, Some(Problem::Offline), &[], None);
        assert_eq!(snapshot.problem, None);
    }

    #[test]
    fn problem_serializes_in_camel_case() {
        let json = serde_json::to_value(Problem::TokenRejected).ok();
        assert_eq!(json, Some(serde_json::json!("tokenRejected")));
    }

    #[test]
    fn serializes_in_the_shape_the_windows_read() {
        let sessions = [session("Spotify.exe", PlaybackStatus::Paused, "Song")];
        let json = serde_json::to_value(Snapshot::new(
            Status::Paused,
            true,
            true,
            None,
            &sessions,
            None,
        ));
        assert_eq!(
            json.ok(),
            Some(serde_json::json!({
                "status": "paused",
                "paused": true,
                "restored": true,
                "problem": null,
                "track": { "title": "Song", "artist": "M83", "player": "Spotify" },
                "bio": null,
                "players": [{ "name": "Spotify", "state": "paused" }],
            }))
        );
    }
}
//endregion
