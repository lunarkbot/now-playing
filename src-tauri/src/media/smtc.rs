//! Windows media sessions (System Media Transport Controls).

use std::time::Duration;

use tokio::time::timeout;
use windows::Foundation::IReference;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as RawStatus,
};
use windows::Media::MediaPlaybackType;

use super::{AllowList, MediaKind, MediaSession, PlaybackStatus, Track};

/// How long one session may take to read. A suspended or hung player can leave the read
/// pending for good.
const READ_TIMEOUT: Duration = Duration::from_secs(2);

/// Windows refused to list or read the media sessions.
#[derive(Debug, thiserror::Error)]
#[error("Windows media sessions could not be read: {0}")]
pub struct MediaError(#[from] windows::core::Error);

/// A connection to the Windows media session manager.
pub struct Smtc {
    manager: SessionManager,
}

impl Smtc {
    /// Connects to the media session manager.
    ///
    /// # Errors
    ///
    /// [`MediaError`] if Windows refuses, such as on a system without the media controls.
    pub async fn connect() -> Result<Self, MediaError> {
        let manager = SessionManager::RequestAsync()?.await?;
        Ok(Self { manager })
    }

    /// The AppUserModelID of every app with a media session, permitted or not, for the
    /// user to choose from. Reads nothing else of a session.
    ///
    /// # Errors
    ///
    /// [`MediaError`] if Windows refuses to list the sessions.
    pub fn app_ids(&self) -> Result<Vec<String>, MediaError> {
        Ok(self
            .identified()?
            .into_iter()
            .map(|(app_id, _)| app_id)
            .collect())
    }

    /// The status and track of each session the allow-list permits, in the order Windows
    /// lists them. Other sessions are not read past their app id.
    ///
    /// # Errors
    ///
    /// [`MediaError`] if Windows refuses to list the sessions.
    pub async fn sessions(&self, allow: &AllowList) -> Result<Vec<MediaSession>, MediaError> {
        let mut sessions = Vec::new();
        for (app_id, session) in allow.retain(self.identified()?) {
            if let Ok(Ok(Some(session))) = timeout(READ_TIMEOUT, read(app_id, &session)).await {
                sessions.push(session);
            }
        }
        Ok(sessions)
    }

    /// Every session with its app id. A session that cannot be read is left out, here and
    /// in [`read`]: it belongs to an app that is closing, and must not hide the others.
    fn identified(&self) -> Result<Vec<(String, Session)>, MediaError> {
        Ok(self
            .manager
            .GetSessions()?
            .into_iter()
            .filter_map(|session| {
                let app_id = session.SourceAppUserModelId().ok()?.to_string_lossy();
                Some((app_id, session))
            })
            .collect())
    }
}

async fn read(app_id: String, session: &Session) -> windows::core::Result<Option<MediaSession>> {
    let info = session.GetPlaybackInfo()?;
    let Some(status) = playback_status(info.PlaybackStatus()?) else {
        return Ok(None);
    };
    let properties = session.TryGetMediaPropertiesAsync()?.await?;
    // The two fields are set apart, and a player may fill either.
    let kind = match reported_kind(properties.PlaybackType()) {
        MediaKind::Unknown => reported_kind(info.PlaybackType()),
        kind => kind,
    };
    Ok(Some(MediaSession {
        app_id,
        status,
        kind,
        track: Track {
            title: properties.Title()?.to_string_lossy(),
            artist: properties.Artist()?.to_string_lossy(),
        },
    }))
}

/// An unreported kind is a null reference, which reads as an error.
fn reported_kind(raw: windows::core::Result<IReference<MediaPlaybackType>>) -> MediaKind {
    raw.and_then(|kind| kind.Value())
        .map_or(MediaKind::Unknown, media_kind)
}

fn media_kind(raw: MediaPlaybackType) -> MediaKind {
    match raw {
        MediaPlaybackType::Music => MediaKind::Music,
        MediaPlaybackType::Video => MediaKind::Video,
        MediaPlaybackType::Image => MediaKind::Image,
        _ => MediaKind::Unknown,
    }
}

/// `None` for a status newer than this build: the session is skipped, not guessed at.
fn playback_status(raw: RawStatus) -> Option<PlaybackStatus> {
    match raw {
        RawStatus::Closed => Some(PlaybackStatus::Closed),
        RawStatus::Opened => Some(PlaybackStatus::Opened),
        RawStatus::Changing => Some(PlaybackStatus::Changing),
        RawStatus::Stopped => Some(PlaybackStatus::Stopped),
        RawStatus::Playing => Some(PlaybackStatus::Playing),
        RawStatus::Paused => Some(PlaybackStatus::Paused),
        _ => None,
    }
}
