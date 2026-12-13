//! The user's settings, kept in `settings.json` beside the state and shared with the engine
//! and the windows.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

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

/// How often the bio is read for a hand edit while it carries the app's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EditCheck {
    /// Only when the app is about to write the next track or put the user's bio back.
    TrackChange,
    /// Every 30 seconds, as well.
    #[default]
    Every30s,
    /// Every 60 seconds, as well.
    Every60s,
}

impl EditCheck {
    /// The time between reads beside the ones before each change; `None` for none.
    #[must_use]
    pub fn interval(self) -> Option<Duration> {
        match self {
            Self::TrackChange => None,
            Self::Every30s => Some(Duration::from_secs(30)),
            Self::Every60s => Some(Duration::from_secs(60)),
        }
    }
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
    /// When the user changes the bio by hand, leave it to them and pause broadcasting.
    pub leave_manual_edits: bool,
    /// How often to look for such an edit.
    pub edit_check: EditCheck,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            bio_prefix: DEFAULT_BIO_PREFIX.to_owned(),
            restore_on_quit_or_sleep: true,
            leave_manual_edits: true,
            edit_check: EditCheck::Every30s,
        }
    }
}

/// A change to some of the settings: the fields left out keep their value. Applied to the
/// settings in force, so two quick changes from the window cannot undo each other.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingsPatch {
    /// The new color scheme.
    pub theme: Option<Theme>,
    /// The new bio prefix.
    pub bio_prefix: Option<String>,
    /// The new restore switch.
    pub restore_on_quit_or_sleep: Option<bool>,
    /// The new manual-edits switch.
    pub leave_manual_edits: Option<bool>,
    /// The new edit check.
    pub edit_check: Option<EditCheck>,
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
    /// The app has not read its settings yet.
    #[error("the settings are not loaded yet")]
    NotLoaded,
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

    /// These settings with `patch` applied.
    #[must_use]
    pub fn patched(self, patch: SettingsPatch) -> Self {
        Self {
            theme: patch.theme.unwrap_or(self.theme),
            bio_prefix: patch.bio_prefix.unwrap_or(self.bio_prefix),
            restore_on_quit_or_sleep: patch
                .restore_on_quit_or_sleep
                .unwrap_or(self.restore_on_quit_or_sleep),
            leave_manual_edits: patch.leave_manual_edits.unwrap_or(self.leave_manual_edits),
            edit_check: patch.edit_check.unwrap_or(self.edit_check),
        }
    }

    /// Settings read from the file, made to pass [`Settings::checked`]: an edit by hand that
    /// does not would otherwise make every later save fail.
    fn loaded(self) -> Self {
        match self.clone().checked() {
            Ok(settings) => settings,
            Err(error) => {
                eprintln!("using the default bio prefix: {error}");
                Self {
                    bio_prefix: DEFAULT_BIO_PREFIX.to_owned(),
                    ..self
                }
            }
        }
    }
}

/// The settings in force: read at start, changed by the user, watched by the engine.
pub struct SettingsStore {
    path: PathBuf,
    current: watch::Sender<Settings>,
    /// Held from reading the settings to telling the windows: changes apply one at a time,
    /// in the order the windows hear of them.
    updating: Mutex<()>,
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
            Ok(settings) => settings.unwrap_or_default().loaded(),
            Err(error) => {
                eprintln!("using the default settings: {error}");
                Settings::default()
            }
        };
        Ok(Self {
            path,
            current: watch::channel(settings).0,
            updating: Mutex::new(()),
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

    /// Applies `patch` to the settings in force, checks, saves and applies the result, and
    /// hands it to `announce` before the next change can start; returns it as kept.
    ///
    /// # Errors
    ///
    /// A [`SettingsError`] if the result does not pass [`Settings::checked`] or cannot be
    /// saved; the settings in force stay as they were.
    pub fn update(
        &self,
        patch: SettingsPatch,
        announce: impl FnOnce(&Settings),
    ) -> Result<Settings, SettingsError> {
        let _updating = self.updating.lock().unwrap_or_else(PoisonError::into_inner);
        let settings = self.current().patched(patch).checked()?;
        save_json(&self.path, &settings)?;
        self.current.send_replace(settings.clone());
        announce(&settings);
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
        assert!(settings.leave_manual_edits);
        assert_eq!(settings.edit_check, EditCheck::Every30s);
    }

    #[test]
    fn edit_check_intervals() {
        assert_eq!(EditCheck::TrackChange.interval(), None);
        assert_eq!(
            EditCheck::Every30s.interval(),
            Some(Duration::from_secs(30))
        );
        assert_eq!(
            EditCheck::Every60s.interval(),
            Some(Duration::from_secs(60))
        );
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
                "leaveManualEdits": true,
                "editCheck": "every30s",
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
    fn patch_changes_only_its_fields() {
        let settings = Settings::default().patched(SettingsPatch {
            theme: Some(Theme::Dark),
            ..SettingsPatch::default()
        });
        assert_eq!(
            settings,
            Settings {
                theme: Theme::Dark,
                ..Settings::default()
            }
        );
    }

    #[test]
    fn patch_with_an_unknown_field_is_refused() {
        assert!(serde_json::from_str::<SettingsPatch>(r#"{"volume":3}"#).is_err());
    }

    #[test]
    fn hand_edited_prefix_over_the_limit_falls_back_to_the_default() {
        let edited = Settings {
            theme: Theme::Light,
            bio_prefix: "Now listening to:".to_owned(),
            restore_on_quit_or_sleep: false,
            leave_manual_edits: true,
            edit_check: EditCheck::Every60s,
        };
        assert_eq!(
            edited.loaded(),
            Settings {
                theme: Theme::Light,
                bio_prefix: DEFAULT_BIO_PREFIX.to_owned(),
                restore_on_quit_or_sleep: false,
                leave_manual_edits: true,
                edit_check: EditCheck::Every60s,
            }
        );
    }

    #[test]
    fn loaded_prefix_is_trimmed() {
        let edited = Settings {
            bio_prefix: " ♪ ".to_owned(),
            ..Settings::default()
        };
        assert_eq!(edited.loaded().bio_prefix, "♪");
    }

    #[test]
    fn saved_settings_load_back() {
        let dir =
            std::env::temp_dir().join(format!("now-playing-settings-test-{}", std::process::id()));
        let path = dir.join(FILE_NAME);
        let store = SettingsStore {
            path: path.clone(),
            current: watch::channel(Settings::default()).0,
            updating: Mutex::new(()),
        };
        let wanted = Settings {
            theme: Theme::Light,
            bio_prefix: "♪".to_owned(),
            restore_on_quit_or_sleep: false,
            leave_manual_edits: false,
            edit_check: EditCheck::TrackChange,
        };
        let mut announced = None;
        let patch = SettingsPatch {
            theme: Some(Theme::Light),
            bio_prefix: Some(" ♪ ".to_owned()),
            restore_on_quit_or_sleep: Some(false),
            leave_manual_edits: Some(false),
            edit_check: Some(EditCheck::TrackChange),
        };
        let kept = store
            .update(patch, |settings| announced = Some(settings.clone()))
            .unwrap();
        assert_eq!(kept, wanted);
        assert_eq!(announced, Some(wanted.clone()));
        assert_eq!(store.current(), wanted);
        assert_eq!(load_json::<Settings>(&path).unwrap(), Some(wanted));
        let _ = std::fs::remove_dir_all(dir);
    }
}
//endregion
