//! The user's settings, kept in `settings.json` beside the state and shared with the engine
//! and the windows.

use std::path::PathBuf;

use serde::{Deserialize, Serialize, Serializer};
use tokio::sync::watch;

use crate::state::{StateError, app_data_dir, load_json, save_json};

const FILE_NAME: &str = "settings.json";

/// The bio prefix until the user picks another.
pub const DEFAULT_BIO_PREFIX: &str = "🎧";

/// The longest bio prefix, in the UTF-16 code units Telegram counts a bio in: every unit it
/// takes is one the track cannot use.
pub const BIO_PREFIX_LIMIT: usize = 16;

/// The app's color scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follows Windows.
    #[default]
    System,
    /// Light.
    Light,
    /// Dark.
    Dark,
}

/// The settings. Sent to the windows and kept on disk as JSON, in camelCase; a field missing
/// from the file takes its default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// The app's color scheme.
    pub theme: Theme,
    /// Shown before `Artist — Title` in the bio; empty for none.
    pub bio_prefix: String,
    /// Put the user's own bio and emoji status back when the app quits.
    pub restore_on_quit_or_sleep: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            bio_prefix: DEFAULT_BIO_PREFIX.to_owned(),
            restore_on_quit_or_sleep: true,
        }
    }
}

/// Settings that could not be taken or kept.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// The bio prefix is longer than [`BIO_PREFIX_LIMIT`].
    #[error("the bio prefix is {0} characters long; at most {BIO_PREFIX_LIMIT} fit")]
    PrefixTooLong(usize),
    /// The settings file could not be written.
    #[error(transparent)]
    File(#[from] StateError),
}

// A command's error reaches the window as its message.
impl Serialize for SettingsError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl Settings {
    /// The settings as they are kept: the bio prefix trimmed.
    ///
    /// # Errors
    ///
    /// [`SettingsError::PrefixTooLong`] if the trimmed prefix is over [`BIO_PREFIX_LIMIT`].
    pub fn checked(mut self) -> Result<Self, SettingsError> {
        self.bio_prefix = self.bio_prefix.trim().to_owned();
        let length = self.bio_prefix.encode_utf16().count();
        if length > BIO_PREFIX_LIMIT {
            return Err(SettingsError::PrefixTooLong(length));
        }
        Ok(self)
    }
}

/// The settings in force: read at start, changed by the user, watched by the engine.
pub struct SettingsStore {
    path: PathBuf,
    current: watch::Sender<Settings>,
}

impl SettingsStore {
    /// Reads the settings file. A file that is missing or cannot be read gives the defaults:
    /// unlike the state, it holds nothing of the user's that starting over would lose.
    ///
    /// # Errors
    ///
    /// [`StateError::NoAppData`] if `%APPDATA%` is not set.
    pub fn open() -> Result<Self, StateError> {
        let path = app_data_dir()?.join(FILE_NAME);
        let settings = match load_json::<Settings>(&path) {
            Ok(settings) => settings.unwrap_or_default(),
            Err(error) => {
                eprintln!("using the default settings: {error}");
                Settings::default()
            }
        };
        Ok(Self {
            path,
            current: watch::channel(settings).0,
        })
    }

    /// The settings now.
    #[must_use]
    pub fn current(&self) -> Settings {
        self.current.borrow().clone()
    }

    /// The settings, as they change.
    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<Settings> {
        self.current.subscribe()
    }

    /// Checks, saves and applies `settings`, returning them as kept.
    ///
    /// # Errors
    ///
    /// A [`SettingsError`] if they do not pass [`Settings::checked`] or cannot be saved; the
    /// settings in force stay as they were.
    pub fn set(&self, settings: Settings) -> Result<Settings, SettingsError> {
        let settings = settings.checked()?;
        save_json(&self.path, &settings)?;
        self.current.send_replace(settings.clone());
        Ok(settings)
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

    #[test]
    fn missing_fields_take_their_defaults() {
        let settings: Settings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(
            settings,
            Settings {
                theme: Theme::Dark,
                ..Settings::default()
            }
        );
    }

    #[test]
    fn defaults_are_the_designs() {
        let settings = Settings::default();
        assert_eq!(settings.theme, Theme::System);
        assert_eq!(settings.bio_prefix, "🎧");
        assert!(settings.restore_on_quit_or_sleep);
    }

    #[test]
    fn serializes_in_the_shape_the_windows_read() {
        let json = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "theme": "system",
                "bioPrefix": "🎧",
                "restoreOnQuitOrSleep": true,
            })
        );
    }

    #[test]
    fn unknown_theme_is_refused() {
        assert!(serde_json::from_str::<Settings>(r#"{"theme":"sepia"}"#).is_err());
    }

    #[test]
    fn prefix_is_trimmed() {
        let settings = Settings {
            bio_prefix: "  ♪ ".to_owned(),
            ..Settings::default()
        };
        assert_eq!(settings.checked().unwrap().bio_prefix, "♪");
    }

    #[test]
    fn prefix_up_to_the_limit_fits() {
        let settings = Settings {
            bio_prefix: "x".repeat(BIO_PREFIX_LIMIT),
            ..Settings::default()
        };
        assert!(settings.checked().is_ok());
    }

    #[test]
    fn prefix_over_the_limit_is_refused_counting_emoji_twice() {
        let settings = Settings {
            bio_prefix: "🎧".repeat(BIO_PREFIX_LIMIT / 2 + 1),
            ..Settings::default()
        };
        assert!(matches!(
            settings.checked(),
            Err(SettingsError::PrefixTooLong(18))
        ));
    }

    #[test]
    fn saved_settings_load_back() {
        let dir =
            std::env::temp_dir().join(format!("now-playing-settings-test-{}", std::process::id()));
        let path = dir.join(FILE_NAME);
        let store = SettingsStore {
            path: path.clone(),
            current: watch::channel(Settings::default()).0,
        };
        let wanted = Settings {
            theme: Theme::Light,
            bio_prefix: "♪".to_owned(),
            restore_on_quit_or_sleep: false,
        };
        let kept = store.set(wanted.clone()).unwrap();
        assert_eq!(kept, wanted);
        assert_eq!(store.current(), wanted);
        assert_eq!(load_json::<Settings>(&path).unwrap(), Some(wanted));
        let _ = std::fs::remove_dir_all(dir);
    }
}
//endregion
