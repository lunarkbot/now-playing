//! What the windows show of the engine: its status, the track, the bio it sends and the
//! allowed players.

use serde::Serialize;

use crate::listening::Status;
use crate::media::{MediaSession, PlaybackStatus, current};

/// The engine as the windows show it. Sent to them as JSON, in camelCase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// What the app is doing.
    pub status: Status,
    /// The track playing, or else one paused, in an allowed player.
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

impl Snapshot {
    /// A snapshot with no sessions read, such as before the engine runs.
    #[must_use]
    pub fn empty(status: Status) -> Self {
        Self::new(status, &[], None)
    }

    /// The snapshot of `sessions` in `status`; `bio` is shown only while broadcasting.
    #[must_use]
    pub fn new(status: Status, sessions: &[MediaSession], bio: Option<String>) -> Self {
        Self {
            status,
            track: current(sessions).map(|session| ShownTrack {
                title: session.track.title.clone(),
                artist: session.track.artist.clone(),
                player: player_name(&session.app_id),
            }),
            bio: bio.filter(|_| status == Status::Broadcasting),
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
        let snapshot = Snapshot::new(
            Status::Broadcasting,
            &sessions,
            Some("🎧 M83 — Midnight City".to_owned()),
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
    fn bio_is_shown_only_while_broadcasting() {
        let sessions = [session("Spotify.exe", PlaybackStatus::Playing, "Song")];
        for status in [Status::Idle, Status::Paused, Status::Error] {
            let snapshot = Snapshot::new(status, &sessions, Some("🎧 M83 — Song".to_owned()));
            assert_eq!(snapshot.bio, None, "{status:?}");
        }
    }

    #[test]
    fn serializes_in_the_shape_the_windows_read() {
        let sessions = [session("Spotify.exe", PlaybackStatus::Paused, "Song")];
        let json = serde_json::to_value(Snapshot::new(Status::Paused, &sessions, None));
        assert_eq!(
            json.ok(),
            Some(serde_json::json!({
                "status": "paused",
                "track": { "title": "Song", "artist": "M83", "player": "Spotify" },
                "bio": null,
                "players": [{ "name": "Spotify", "state": "paused" }],
            }))
        );
    }
}
//endregion
