//! What the app remembers between runs: the owner, the Business connection, the update
//! offset, and the user's own bio and emoji status while the app's are in their place.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::telegram::{EmojiStatus, User, UserId};

/// Must match `identifier` in `tauri.conf.json`, so the app and the debug CLI share one file.
const APP_DIR: &str = "dev.lunarkbot.now-playing";
const FILE_NAME: &str = "state.json";

/// The saved state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// The bot the owner, the Business connection and the offset below belong to.
    pub bot: Option<UserId>,
    /// The Telegram user the bot works for; `None` until the user confirms one.
    pub owner: Option<Owner>,
    /// The owner's Business connection to the bot, as last reported.
    pub business: Option<BusinessLink>,
    /// The `getUpdates` offset: the id after the last update handled.
    pub update_offset: Option<i64>,
    /// The owner allowed the bot to set their emoji status, and Telegram has not refused it
    /// since.
    pub emoji_status_granted: bool,
    /// Present while the app's text is in the bio: the bio to put back.
    pub original_bio: Option<OriginalBio>,
    /// Present while the app's emoji status is set: the status to put back.
    pub original_emoji_status: Option<OriginalEmojiStatus>,
    /// The text the app last put into the bio, while known to be there: a bio that differs
    /// from it was changed by hand.
    pub written_bio: Option<String>,
    /// The emoji status the app last set, while known to be there: a status that differs from
    /// it, before it expires, was changed by hand.
    pub written_emoji_status: Option<EmojiStatus>,
    /// Whose profile the saved bio and status are from, once that owner is no longer bound;
    /// `None` while they are bound, and in a state saved before this was kept.
    pub copies_of: Option<UserId>,
}

impl State {
    /// Ties the state to `bot`. Another bot than before drops what belonged to the old one:
    /// the owner binding, the Business connection and the update offset, since update ids are
    /// counted per bot, and the emoji status grant, which was given to the old bot. The user's
    /// own saved bio and status stay, to be restored. Returns
    /// whether anything was dropped.
    pub fn use_bot(&mut self, bot: UserId) -> bool {
        if self.bot == Some(bot) {
            return false;
        }
        let dropped = self.owner.is_some()
            || self.business.is_some()
            || self.update_offset.is_some()
            || self.emoji_status_granted;
        *self = Self {
            bot: Some(bot),
            copies_of: self.copies_owner(),
            original_bio: self.original_bio.take(),
            original_emoji_status: self.original_emoji_status.take(),
            written_bio: self.written_bio.take(),
            written_emoji_status: self.written_emoji_status.take(),
            ..Self::default()
        };
        dropped
    }

    /// Binds `owner`. Saved copies of another user's bio and status are dropped: put back
    /// into this owner's profile, they would write over theirs.
    pub fn bind(&mut self, owner: Owner) {
        if self.copies_of.is_some_and(|of| of != owner.id) {
            self.original_bio = None;
            self.original_emoji_status = None;
            self.written_bio = None;
            self.written_emoji_status = None;
        }
        self.copies_of = None;
        self.owner = Some(owner);
    }

    /// The owner the saved copies are from, if any are saved.
    fn copies_owner(&self) -> Option<UserId> {
        let saved = self.original_bio.is_some()
            || self.original_emoji_status.is_some()
            || self.written_bio.is_some()
            || self.written_emoji_status.is_some();
        let owner = self.owner.as_ref().map(|owner| owner.id);
        owner.or(self.copies_of).filter(|_| saved)
    }
}

impl State {
    /// Forgets the bot and all that belonged to it, as [`State::use_bot`] does for another
    /// bot. The user's own saved bio and status stay: a bot set up later may still put them
    /// back.
    pub fn forget_bot(&mut self) {
        *self = Self {
            copies_of: self.copies_owner(),
            original_bio: self.original_bio.take(),
            original_emoji_status: self.original_emoji_status.take(),
            written_bio: self.written_bio.take(),
            written_emoji_status: self.written_emoji_status.take(),
            ..Self::default()
        };
    }
}

/// The Telegram user the bot works for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owner {
    /// The user id.
    pub id: UserId,
    /// The name shown when the owner was confirmed.
    pub name: String,
}

impl From<&User> for Owner {
    fn from(user: &User) -> Self {
        Self {
            id: user.id,
            name: user.display_name(),
        }
    }
}

/// The owner's Business connection to the bot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusinessLink {
    /// The connection id.
    pub connection_id: String,
    /// The owner granted the right to edit the bio.
    pub can_edit_bio: bool,
    /// The owner has not disconnected the bot.
    pub is_enabled: bool,
}

/// The user's own bio, saved before the app's text replaced it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginalBio {
    /// The bio; `None` when it was empty.
    pub bio: Option<String>,
}

/// The user's own emoji status, saved before the app's replaced it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginalEmojiStatus {
    /// The status; `None` when none was set.
    pub status: Option<EmojiStatus>,
}

/// The state file could not be found, read or written.
#[derive(Debug, thiserror::Error)]
pub enum StateError {
    /// `%APPDATA%` is not set.
    #[error("the APPDATA environment variable is not set, so there is nowhere to keep the state")]
    NoAppData,
    /// The file exists and could not be read.
    #[error("could not read {}: {source}", path.display())]
    Read {
        /// The state file.
        path: PathBuf,
        /// The cause.
        source: io::Error,
    },
    /// The file does not hold what it should.
    #[error("{} does not hold valid data: {source}", path.display())]
    Parse {
        /// The file.
        path: PathBuf,
        /// The cause.
        source: serde_json::Error,
    },
    /// The file could not be written.
    #[error("could not write {}: {source}", path.display())]
    Write {
        /// The state file.
        path: PathBuf,
        /// The cause.
        source: io::Error,
    },
}

/// The file the state lives in.
#[derive(Debug, Clone)]
pub struct StateFile {
    path: PathBuf,
}

impl StateFile {
    /// The state file at `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The state file in the app's folder under `%APPDATA%`.
    ///
    /// # Errors
    ///
    /// [`StateError::NoAppData`] if `%APPDATA%` is not set.
    pub fn in_app_data() -> Result<Self, StateError> {
        Ok(Self::new(app_data_dir()?.join(FILE_NAME)))
    }

    /// Where the file is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads the state; a file that does not exist yet is an empty state.
    ///
    /// # Errors
    ///
    /// [`StateError::Read`] or [`StateError::Parse`] if the file exists and cannot be read.
    pub fn load(&self) -> Result<State, StateError> {
        // A file that does not parse is an error, never an empty state: starting over
        // would drop the user's own bio that the file holds.
        Ok(load_json(&self.path)?.unwrap_or_default())
    }

    /// Writes the state, creating the folder if needed.
    ///
    /// # Errors
    ///
    /// [`StateError::Write`] if the folder or the file cannot be written.
    pub fn save(&self, state: &State) -> Result<(), StateError> {
        save_json(&self.path, state)
    }
}

/// The app's folder under `%APPDATA%`.
///
/// # Errors
///
/// [`StateError::NoAppData`] if `%APPDATA%` is not set.
pub fn app_data_dir() -> Result<PathBuf, StateError> {
    let app_data = std::env::var_os("APPDATA").ok_or(StateError::NoAppData)?;
    Ok(PathBuf::from(app_data).join(APP_DIR))
}

/// Reads the JSON file at `path`; `None` if it does not exist yet.
///
/// # Errors
///
/// [`StateError::Read`] or [`StateError::Parse`] if the file exists and cannot be read.
pub fn load_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, StateError> {
    let text = match fs::read(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(StateError::Read {
                path: path.to_owned(),
                source,
            });
        }
    };
    serde_json::from_slice(&text)
        .map(Some)
        .map_err(|source| StateError::Parse {
            path: path.to_owned(),
            source,
        })
}

/// Writes `value` as JSON to `path`, creating the folder if needed.
///
/// # Errors
///
/// [`StateError::Write`] if the folder or the file cannot be written.
pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), StateError> {
    let write_error = |source| StateError::Write {
        path: path.to_owned(),
        source,
    };
    let text = serde_json::to_vec_pretty(value).map_err(|e| write_error(e.into()))?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(write_error)?;
    }
    // Written aside, flushed to disk, then renamed over the old file: a crash or power
    // loss must not leave a torn or empty file where the user's own bio was.
    let staged = path.with_extension("tmp");
    let mut file = fs::File::create(&staged).map_err(write_error)?;
    file.write_all(&text).map_err(write_error)?;
    file.sync_all().map_err(write_error)?;
    drop(file);
    fs::rename(&staged, path).map_err(write_error)
}

//region Unit Tests
#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests fail loudly on a bad fixture"
)]
mod tests {
    use super::*;
    use crate::telegram::CustomEmojiId;

    /// A state file in a fresh folder of its own under the system temp dir.
    fn scratch(name: &str) -> StateFile {
        let dir = std::env::temp_dir()
            .join("now-playing-tests")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        StateFile::new(dir.join("nested").join(FILE_NAME))
    }

    fn sample() -> State {
        State {
            bot: Some(UserId(7)),
            owner: Some(Owner {
                id: UserId(42),
                name: "Ada (@ada)".to_owned(),
            }),
            business: Some(BusinessLink {
                connection_id: "conn".to_owned(),
                can_edit_bio: true,
                is_enabled: true,
            }),
            update_offset: Some(101),
            emoji_status_granted: true,
            original_bio: Some(OriginalBio { bio: None }),
            original_emoji_status: Some(OriginalEmojiStatus {
                status: Some(EmojiStatus {
                    custom_emoji_id: CustomEmojiId::parse("123").unwrap(),
                    expires_at: Some(1_700_000_000),
                }),
            }),
            written_bio: Some("🎧 Song".to_owned()),
            written_emoji_status: Some(EmojiStatus {
                custom_emoji_id: CustomEmojiId::parse("456").unwrap(),
                expires_at: Some(1_700_000_600),
            }),
            copies_of: None,
        }
    }

    #[test]
    fn another_bot_drops_what_belonged_to_the_old_one() {
        let mut state = sample();
        assert!(state.use_bot(UserId(8)));
        assert_eq!(state.bot, Some(UserId(8)));
        assert_eq!(
            (state.owner.as_ref(), state.business.as_ref()),
            (None, None)
        );
        assert_eq!(state.update_offset, None);
        assert!(!state.emoji_status_granted);
        let kept = sample();
        assert_eq!(state.original_bio, kept.original_bio);
        assert_eq!(state.original_emoji_status, kept.original_emoji_status);
        assert_eq!(state.written_bio, kept.written_bio);
        assert_eq!(state.written_emoji_status, kept.written_emoji_status);
        assert_eq!(state.copies_of, Some(UserId(42)), "whose copies they are");
    }

    #[test]
    fn forgetting_the_bot_keeps_only_the_users_own_profile() {
        let mut state = sample();
        state.forget_bot();
        let kept = sample();
        assert_eq!(
            state,
            State {
                original_bio: kept.original_bio,
                original_emoji_status: kept.original_emoji_status,
                written_bio: kept.written_bio,
                written_emoji_status: kept.written_emoji_status,
                copies_of: Some(UserId(42)),
                ..State::default()
            }
        );
    }

    #[test]
    fn same_bot_keeps_everything() {
        let mut state = sample();
        assert!(!state.use_bot(UserId(7)));
        assert_eq!(state, sample());
    }

    #[test]
    fn first_bot_on_an_empty_state_drops_nothing() {
        let mut state = State::default();
        assert!(!state.use_bot(UserId(7)));
        assert_eq!(state.bot, Some(UserId(7)));
    }

    #[test]
    fn missing_file_is_an_empty_state() {
        assert_eq!(scratch("missing").load().unwrap(), State::default());
    }

    #[test]
    fn saved_state_loads_back_unchanged() {
        let file = scratch("roundtrip");
        file.save(&sample()).unwrap();
        assert_eq!(file.load().unwrap(), sample());
        assert!(!file.path().with_extension("tmp").exists());
    }

    #[test]
    fn saving_again_replaces_the_file() {
        let file = scratch("replace");
        file.save(&sample()).unwrap();
        file.save(&State::default()).unwrap();
        assert_eq!(file.load().unwrap(), State::default());
    }

    #[test]
    fn corrupt_file_is_an_error_not_an_empty_state() {
        let file = scratch("corrupt");
        fs::create_dir_all(file.path().parent().unwrap()).unwrap();
        fs::write(file.path(), b"{\"owner\": ").unwrap();
        assert!(matches!(file.load(), Err(StateError::Parse { .. })));
    }

    #[test]
    fn fields_missing_from_the_file_default() {
        let file = scratch("partial");
        fs::create_dir_all(file.path().parent().unwrap()).unwrap();
        fs::write(file.path(), br#"{"update_offset": 7}"#).unwrap();
        let state = file.load().unwrap();
        assert_eq!(state.update_offset, Some(7));
        assert_eq!(state.owner, None);
    }
}
//endregion
