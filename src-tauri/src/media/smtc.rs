//! Windows media sessions (System Media Transport Controls).

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as RawStatus,
};

use super::{AllowList, MediaSession, PlaybackStatus, Track};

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
    /// [`MediaError`] if Windows refuses to list or read a session, such as when its app
    /// quits midway.
    pub async fn sessions(&self, allow: &AllowList) -> Result<Vec<MediaSession>, MediaError> {
        let mut sessions = Vec::new();
        for (app_id, session) in allow.retain(self.identified()?) {
            let Some(status) = playback_status(session.GetPlaybackInfo()?.PlaybackStatus()?) else {
                continue;
            };
            let properties = session.TryGetMediaPropertiesAsync()?.await?;
            sessions.push(MediaSession {
                app_id,
                status,
                track: Track {
                    title: properties.Title()?.to_string_lossy(),
                    artist: properties.Artist()?.to_string_lossy(),
                },
            });
        }
        Ok(sessions)
    }

    fn identified(&self) -> Result<Vec<(String, Session)>, MediaError> {
        self.manager
            .GetSessions()?
            .into_iter()
            .map(|session| Ok((session.SourceAppUserModelId()?.to_string_lossy(), session)))
            .collect()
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
