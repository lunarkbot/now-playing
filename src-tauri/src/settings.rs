//! The user's settings, kept in `settings.json` beside the state and shared with the engine
//! and the windows.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize, Serializer};
use tokio::sync::watch;

use crate::media::{AllowList, is_browser};
use crate::state::{StateError, app_data_dir, load_json, save_json};
use crate::telegram::{CustomEmojiId, InvalidCustomEmojiId};

const FILE_NAME: &str = "settings.json";

/// The bio prefix until the user picks another.
pub const DEFAULT_BIO_PREFIX: &str = "🎧";

/// The longest bio prefix, in the UTF-16 code units Telegram counts a bio in: every unit it
/// takes is one the track cannot use.
pub const BIO_PREFIX_LIMIT: usize = 16;

/// The minutes the user may pick between two emoji in [`EmojiMode::EveryN`].
pub const EMOJI_INTERVALS: [u32; 5] = [5, 10, 15, 30, 60];

/// The minutes between two emoji until the user picks others.
const DEFAULT_EMOJI_INTERVAL: u32 = 10;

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

/// How the emoji status is chosen while music plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EmojiMode {
    /// One emoji picked at random from the set when a session starts, kept until it ends.
    #[default]
    EachSession,
    /// An emoji picked at random from the set, and again every so many minutes.
    EveryN,
    /// The one emoji the user chose; none leaves the user's own status alone.
    Fixed,
}

/// A custom emoji in the user's set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetEmoji {
    /// Its id.
    pub id: CustomEmojiId,
    /// The random modes may pick it.
    pub picked: bool,
}

/// A player the app has seen, and whether the user lets it be shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownPlayer {
    /// Its AppUserModelID.
    pub app_id: String,
    /// Its name as shown.
    pub name: String,
    /// Its sessions may be read and shown.
    pub allowed: bool,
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
    /// Every player the app has seen, browsers left out, in the order first seen.
    pub players: Vec<KnownPlayer>,
    /// Show only what a player marks as music.
    pub music_only: bool,
    /// How the emoji status is chosen.
    pub emoji_mode: EmojiMode,
    /// The minutes between two emoji in [`EmojiMode::EveryN`], one of [`EMOJI_INTERVALS`].
    pub emoji_interval: u32,
    /// The custom emoji the user added, in the order added.
    pub emoji_set: Vec<SetEmoji>,
    /// The emoji of [`EmojiMode::Fixed`]; always one of the set.
    pub fixed_emoji: Option<CustomEmojiId>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            bio_prefix: DEFAULT_BIO_PREFIX.to_owned(),
            restore_on_quit_or_sleep: true,
            leave_manual_edits: true,
            edit_check: EditCheck::Every30s,
            players: Vec::new(),
            music_only: false,
            emoji_mode: EmojiMode::EachSession,
            emoji_interval: DEFAULT_EMOJI_INTERVAL,
            emoji_set: Vec::new(),
            fixed_emoji: None,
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
    /// The new music-only switch.
    pub music_only: Option<bool>,
    /// The new emoji mode.
    pub emoji_mode: Option<EmojiMode>,
    /// The new minutes between two emoji.
    pub emoji_interval: Option<u32>,
}

/// Settings that could not be taken or kept.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// The bio prefix is longer than [`BIO_PREFIX_LIMIT`].
    #[error("the bio prefix is {0} characters long; at most {BIO_PREFIX_LIMIT} fit")]
    PrefixTooLong(usize),
    /// The minutes between two emoji are not among [`EMOJI_INTERVALS`].
    #[error("an emoji is picked every 5, 10, 15, 30 or 60 minutes, not every {0}")]
    UnknownInterval(u32),
    /// The text is not a custom emoji id.
    #[error(transparent)]
    EmojiId(#[from] InvalidCustomEmojiId),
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
    /// [`SettingsError::PrefixTooLong`] if the trimmed prefix is over [`BIO_PREFIX_LIMIT`],
    /// [`SettingsError::UnknownInterval`] for minutes not among [`EMOJI_INTERVALS`].
    pub fn checked(mut self) -> Result<Self, SettingsError> {
        self.bio_prefix = self.bio_prefix.trim().to_owned();
        let length = self.bio_prefix.encode_utf16().count();
        if length > BIO_PREFIX_LIMIT {
            return Err(SettingsError::PrefixTooLong(length));
        }
        if !EMOJI_INTERVALS.contains(&self.emoji_interval) {
            return Err(SettingsError::UnknownInterval(self.emoji_interval));
        }
        Ok(self)
    }

    /// The emoji the current mode picks from: the fixed one, or the picked ones of the set.
    #[must_use]
    pub fn emoji_pool(&self) -> Vec<CustomEmojiId> {
        match self.emoji_mode {
            EmojiMode::Fixed => self.fixed_emoji.iter().cloned().collect(),
            EmojiMode::EachSession | EmojiMode::EveryN => self
                .emoji_set
                .iter()
                .filter(|emoji| emoji.picked)
                .map(|emoji| emoji.id.clone())
                .collect(),
        }
    }

    /// The time between two picks: in [`EmojiMode::EveryN`] only.
    #[must_use]
    pub fn emoji_repick(&self) -> Option<Duration> {
        (self.emoji_mode == EmojiMode::EveryN)
            .then(|| Duration::from_secs(u64::from(self.emoji_interval) * 60))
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
            music_only: patch.music_only.unwrap_or(self.music_only),
            emoji_mode: patch.emoji_mode.unwrap_or(self.emoji_mode),
            emoji_interval: patch.emoji_interval.unwrap_or(self.emoji_interval),
            ..self
        }
    }

    /// Settings read from the file, made to pass [`Settings::checked`] (an edit by hand that
    /// does not would otherwise make every later save fail), with the players and emoji listed
    /// once each, without the browsers a newer build knows, and a fixed emoji from the set.
    fn loaded(mut self) -> Self {
        let mut players: Vec<KnownPlayer> = Vec::new();
        for player in self.players {
            let listed = players
                .iter()
                .any(|kept| kept.app_id.eq_ignore_ascii_case(&player.app_id));
            if !listed && !player.app_id.trim().is_empty() && !is_browser(&player.app_id) {
                players.push(player);
            }
        }
        self.players = players;
        let mut emoji_set: Vec<SetEmoji> = Vec::new();
        for emoji in self.emoji_set {
            if !emoji_set.iter().any(|kept| kept.id == emoji.id) {
                emoji_set.push(emoji);
            }
        }
        self.emoji_set = emoji_set;
        if !self.has_emoji(self.fixed_emoji.as_ref()) {
            self.fixed_emoji = None;
        }
        if !EMOJI_INTERVALS.contains(&self.emoji_interval) {
            eprintln!(
                "using the default emoji interval for {}",
                self.emoji_interval
            );
            self.emoji_interval = DEFAULT_EMOJI_INTERVAL;
        }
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

    fn has_emoji(&self, id: Option<&CustomEmojiId>) -> bool {
        id.is_some_and(|id| self.emoji_set.iter().any(|emoji| &emoji.id == id))
    }
}

impl Settings {
    /// The players whose sessions may be read.
    #[must_use]
    pub fn allow_list(&self) -> AllowList {
        AllowList::new(
            self.players
                .iter()
                .filter(|player| player.allowed)
                .map(|player| player.app_id.clone()),
        )
    }

    /// Whether `app_id` is among the players seen; Windows compares ids ignoring case.
    #[must_use]
    pub fn knows(&self, app_id: &str) -> bool {
        self.players
            .iter()
            .any(|player| player.app_id.eq_ignore_ascii_case(app_id))
    }
}

/// The settings in force: read at start, changed by the user and the engine, watched by the
/// engine and the windows. Clones share them.
#[derive(Clone)]
pub struct SettingsStore {
    path: PathBuf,
    current: watch::Sender<Settings>,
    /// Held from reading the settings to applying the change: changes apply one at a time,
    /// each to the result of the last.
    updating: Arc<Mutex<()>>,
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
            updating: Arc::new(Mutex::new(())),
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

    /// Applies `patch` to the settings in force; returns them as kept.
    ///
    /// # Errors
    ///
    /// A [`SettingsError`] if the result does not pass [`Settings::checked`] or cannot be
    /// saved; the settings in force stay as they were.
    pub fn update(&self, patch: SettingsPatch) -> Result<Settings, SettingsError> {
        self.change(|settings| {
            *settings = settings.clone().patched(patch);
            true
        })
    }

    /// Adds the players in `found` the settings do not know yet.
    ///
    /// # Errors
    ///
    /// A [`SettingsError`] if the settings cannot be saved.
    pub fn add_players(&self, found: Vec<KnownPlayer>) -> Result<Settings, SettingsError> {
        self.change(|settings| {
            let before = settings.players.len();
            for player in found {
                if !settings.knows(&player.app_id) {
                    settings.players.push(player);
                }
            }
            settings.players.len() != before
        })
    }

    /// Lets the player `app_id` be shown, or not.
    ///
    /// # Errors
    ///
    /// A [`SettingsError`] if the settings cannot be saved.
    pub fn set_player_allowed(
        &self,
        app_id: &str,
        allowed: bool,
    ) -> Result<Settings, SettingsError> {
        self.change(|settings| {
            let mut changed = false;
            for player in &mut settings.players {
                if player.app_id.eq_ignore_ascii_case(app_id) && player.allowed != allowed {
                    player.allowed = allowed;
                    changed = true;
                }
            }
            changed
        })
    }

    /// Forgets the player `app_id`; it is listed again the next time it is seen.
    ///
    /// # Errors
    ///
    /// A [`SettingsError`] if the settings cannot be saved.
    pub fn remove_player(&self, app_id: &str) -> Result<Settings, SettingsError> {
        self.change(|settings| {
            let before = settings.players.len();
            settings
                .players
                .retain(|player| !player.app_id.eq_ignore_ascii_case(app_id));
            settings.players.len() != before
        })
    }

    /// Adds the custom emoji `id` to the set, picked; an emoji already there stays as it is.
    ///
    /// # Errors
    ///
    /// A [`SettingsError`] if `id` is not a custom emoji id or the settings cannot be saved.
    pub fn add_emoji(&self, id: &str) -> Result<Settings, SettingsError> {
        let id = CustomEmojiId::parse(id)?;
        self.add_emoji_ids(&[id]).map(|(settings, _)| settings)
    }

    /// Adds the custom emoji of `ids` the set lacks, picked, in their order; returns the
    /// settings as kept and how many were added.
    ///
    /// # Errors
    ///
    /// A [`SettingsError`] if the settings cannot be saved.
    pub fn add_emoji_ids(&self, ids: &[CustomEmojiId]) -> Result<(Settings, usize), SettingsError> {
        let mut added = 0;
        let settings = self.change(|settings| {
            for id in ids {
                if !settings.has_emoji(Some(id)) {
                    settings.emoji_set.push(SetEmoji {
                        id: id.clone(),
                        picked: true,
                    });
                    added += 1;
                }
            }
            added > 0
        })?;
        Ok((settings, added))
    }

    /// Lets the random modes pick the emoji `id`, or not.
    ///
    /// # Errors
    ///
    /// A [`SettingsError`] if the settings cannot be saved.
    pub fn set_emoji_picked(&self, id: &str, picked: bool) -> Result<Settings, SettingsError> {
        self.change(|settings| {
            let mut changed = false;
            for emoji in &mut settings.emoji_set {
                if emoji.id.as_str() == id && emoji.picked != picked {
                    emoji.picked = picked;
                    changed = true;
                }
            }
            changed
        })
    }

    /// Lets the random modes pick every emoji of the set, or none.
    ///
    /// # Errors
    ///
    /// A [`SettingsError`] if the settings cannot be saved.
    pub fn set_all_emoji_picked(&self, picked: bool) -> Result<Settings, SettingsError> {
        self.change(|settings| {
            let mut changed = false;
            for emoji in &mut settings.emoji_set {
                changed |= emoji.picked != picked;
                emoji.picked = picked;
            }
            changed
        })
    }

    /// Makes the emoji `id` the fixed one, or, with `chosen` false, leaves none fixed if it was.
    ///
    /// # Errors
    ///
    /// A [`SettingsError`] if the settings cannot be saved.
    pub fn set_fixed_emoji(&self, id: &str, chosen: bool) -> Result<Settings, SettingsError> {
        self.change(|settings| {
            let is_fixed = settings
                .fixed_emoji
                .as_ref()
                .is_some_and(|fixed| fixed.as_str() == id);
            if chosen && !is_fixed {
                let Some(emoji) = settings.emoji_set.iter().find(|e| e.id.as_str() == id) else {
                    return false;
                };
                settings.fixed_emoji = Some(emoji.id.clone());
                true
            } else if !chosen && is_fixed {
                settings.fixed_emoji = None;
                true
            } else {
                false
            }
        })
    }

    /// Takes the emoji `id` out of the set, and out of the fixed choice.
    ///
    /// # Errors
    ///
    /// A [`SettingsError`] if the settings cannot be saved.
    pub fn remove_emoji(&self, id: &str) -> Result<Settings, SettingsError> {
        self.change(|settings| {
            let before = settings.emoji_set.len();
            settings.emoji_set.retain(|emoji| emoji.id.as_str() != id);
            if settings
                .fixed_emoji
                .as_ref()
                .is_some_and(|fixed| fixed.as_str() == id)
            {
                settings.fixed_emoji = None;
            }
            settings.emoji_set.len() != before
        })
    }

    /// Applies `edit` to the settings in force and, if it says they changed, checks, saves
    /// and applies them, all before the next change can start.
    fn change(&self, edit: impl FnOnce(&mut Settings) -> bool) -> Result<Settings, SettingsError> {
        let _updating = self.updating.lock().unwrap_or_else(PoisonError::into_inner);
        let mut settings = self.current();
        if !edit(&mut settings) {
            return Ok(settings);
        }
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
        assert!(settings.leave_manual_edits);
        assert_eq!(settings.edit_check, EditCheck::Every30s);
        assert_eq!(settings.emoji_mode, EmojiMode::EachSession);
        assert_eq!(settings.emoji_interval, 10);
    }

    fn emoji(id: &str) -> CustomEmojiId {
        CustomEmojiId::parse(id).unwrap()
    }

    fn in_set(id: &str, picked: bool) -> SetEmoji {
        SetEmoji {
            id: emoji(id),
            picked,
        }
    }

    #[test]
    fn interval_outside_the_choices_is_refused() {
        let settings = Settings {
            emoji_interval: 7,
            ..Settings::default()
        };
        assert!(matches!(
            settings.checked(),
            Err(SettingsError::UnknownInterval(7))
        ));
    }

    #[test]
    fn random_modes_pick_from_the_picked_emoji_and_fixed_from_the_fixed_one() {
        let settings = Settings {
            emoji_set: vec![in_set("1", true), in_set("2", false), in_set("3", true)],
            fixed_emoji: Some(emoji("2")),
            ..Settings::default()
        };
        assert_eq!(settings.emoji_pool(), [emoji("1"), emoji("3")]);
        let fixed = Settings {
            emoji_mode: EmojiMode::Fixed,
            ..settings.clone()
        };
        assert_eq!(fixed.emoji_pool(), [emoji("2")]);
        let none_fixed = Settings {
            fixed_emoji: None,
            ..fixed
        };
        assert!(none_fixed.emoji_pool().is_empty());
    }

    #[test]
    fn only_every_n_minutes_picks_again() {
        let every = Settings {
            emoji_mode: EmojiMode::EveryN,
            emoji_interval: 15,
            ..Settings::default()
        };
        assert_eq!(every.emoji_repick(), Some(Duration::from_secs(15 * 60)));
        assert_eq!(Settings::default().emoji_repick(), None);
    }

    #[test]
    fn loaded_emoji_lose_repeats_a_fixed_one_outside_the_set_and_a_bad_interval() {
        let edited = Settings {
            emoji_set: vec![in_set("1", true), in_set("1", false), in_set("2", false)],
            fixed_emoji: Some(emoji("3")),
            emoji_interval: 7,
            ..Settings::default()
        };
        let loaded = edited.loaded();
        assert_eq!(loaded.emoji_set, [in_set("1", true), in_set("2", false)]);
        assert_eq!(loaded.fixed_emoji, None);
        assert_eq!(loaded.emoji_interval, DEFAULT_EMOJI_INTERVAL);
    }

    #[test]
    fn malformed_emoji_id_is_refused() {
        let (store, _) = scratch_store("bad-emoji");
        assert!(matches!(
            store.add_emoji("not an id"),
            Err(SettingsError::EmojiId(_))
        ));
        assert!(store.current().emoji_set.is_empty());
    }

    #[test]
    fn all_emoji_are_picked_or_none() {
        let (store, _) = scratch_store("emoji-all");
        store.add_emoji("111").unwrap();
        store.add_emoji("222").unwrap();
        store.set_emoji_picked("111", false).unwrap();
        let kept = store.set_all_emoji_picked(true).unwrap();
        assert_eq!(kept.emoji_set, [in_set("111", true), in_set("222", true)]);
        let kept = store.set_all_emoji_picked(false).unwrap();
        assert_eq!(kept.emoji_set, [in_set("111", false), in_set("222", false)]);
    }

    #[test]
    fn emoji_the_set_lacks_are_added_in_order_and_counted() {
        let (store, _) = scratch_store("emoji-ids");
        store.add_emoji("222").unwrap();
        store.set_emoji_picked("222", false).unwrap();
        let ids = [emoji("333"), emoji("222"), emoji("111")];
        let (kept, added) = store.add_emoji_ids(&ids).unwrap();
        assert_eq!(added, 2);
        assert_eq!(
            kept.emoji_set,
            [
                in_set("222", false),
                in_set("333", true),
                in_set("111", true)
            ],
            "one already there stays as it is"
        );
        let (_, again) = store.add_emoji_ids(&ids).unwrap();
        assert_eq!(again, 0);
    }

    #[test]
    fn emoji_are_added_once_picked_fixed_and_removed() {
        let (store, _) = scratch_store("emoji");
        store.add_emoji(" 111 ").unwrap();
        store.add_emoji("222").unwrap();
        store.add_emoji("111").unwrap();
        store.set_emoji_picked("111", false).unwrap();
        let kept = store.set_fixed_emoji("222", true).unwrap();
        assert_eq!(kept.emoji_set, [in_set("111", false), in_set("222", true)]);
        assert_eq!(kept.fixed_emoji, Some(emoji("222")));

        let kept = store.set_fixed_emoji("111", false).unwrap();
        assert_eq!(
            kept.fixed_emoji,
            Some(emoji("222")),
            "another one was fixed"
        );
        let kept = store.set_fixed_emoji("333", true).unwrap();
        assert_eq!(kept.fixed_emoji, Some(emoji("222")), "not in the set");

        let kept = store.remove_emoji("222").unwrap();
        assert_eq!(kept.emoji_set, [in_set("111", false)]);
        assert_eq!(kept.fixed_emoji, None);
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
                "players": [],
                "musicOnly": false,
                "emojiMode": "eachSession",
                "emojiInterval": 10,
                "emojiSet": [],
                "fixedEmoji": null,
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
            ..Settings::default()
        };
        assert_eq!(
            edited.loaded(),
            Settings {
                theme: Theme::Light,
                bio_prefix: DEFAULT_BIO_PREFIX.to_owned(),
                restore_on_quit_or_sleep: false,
                leave_manual_edits: true,
                edit_check: EditCheck::Every60s,
                ..Settings::default()
            }
        );
    }

    #[test]
    fn loaded_players_lose_browsers_blanks_and_repeats() {
        let edited = Settings {
            players: vec![
                KnownPlayer {
                    app_id: "Spotify.exe".to_owned(),
                    name: "Spotify".to_owned(),
                    allowed: true,
                },
                KnownPlayer {
                    app_id: "Chrome.UserData.ABC".to_owned(),
                    name: "Chrome".to_owned(),
                    allowed: false,
                },
                KnownPlayer {
                    app_id: "spotify.EXE".to_owned(),
                    name: "Spotify again".to_owned(),
                    allowed: false,
                },
                KnownPlayer {
                    app_id: " ".to_owned(),
                    name: String::new(),
                    allowed: false,
                },
            ],
            ..Settings::default()
        };
        let players: Vec<String> = edited
            .loaded()
            .players
            .into_iter()
            .map(|player| player.name)
            .collect();
        assert_eq!(players, ["Spotify"]);
    }

    #[test]
    fn loaded_prefix_is_trimmed() {
        let edited = Settings {
            bio_prefix: " ♪ ".to_owned(),
            ..Settings::default()
        };
        assert_eq!(edited.loaded().bio_prefix, "♪");
    }

    /// A store over a file of its own under the system temp dir.
    fn scratch_store(name: &str) -> (SettingsStore, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "now-playing-settings-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join(FILE_NAME);
        let store = SettingsStore {
            path: path.clone(),
            current: watch::channel(Settings::default()).0,
            updating: Arc::new(Mutex::new(())),
        };
        (store, path)
    }

    fn player(app_id: &str, allowed: bool) -> KnownPlayer {
        KnownPlayer {
            app_id: app_id.to_owned(),
            name: app_id.to_owned(),
            allowed,
        }
    }

    #[test]
    fn new_players_are_added_once_known_ones_kept_as_they_are() {
        let (store, _) = scratch_store("add");
        store
            .add_players(vec![player("Spotify.exe", true)])
            .unwrap();
        let kept = store
            .add_players(vec![player("SPOTIFY.EXE", false), player("vlc.exe", false)])
            .unwrap();
        assert_eq!(
            kept.players,
            vec![player("Spotify.exe", true), player("vlc.exe", false)]
        );
    }

    #[test]
    fn allowing_and_removing_a_player() {
        let (store, _) = scratch_store("allow");
        store
            .add_players(vec![player("Spotify.exe", true), player("vlc.exe", false)])
            .unwrap();
        store.set_player_allowed("VLC.exe", true).unwrap();
        let kept = store.remove_player("spotify.exe").unwrap();
        assert_eq!(kept.players, vec![player("vlc.exe", true)]);
        assert!(kept.allow_list().permits("vlc.exe"));
        assert!(!kept.allow_list().permits("Spotify.exe"));
    }

    #[test]
    fn a_patch_keeps_the_players() {
        let (store, _) = scratch_store("patch-players");
        store
            .add_players(vec![player("Spotify.exe", true)])
            .unwrap();
        let kept = store
            .update(SettingsPatch {
                music_only: Some(true),
                ..SettingsPatch::default()
            })
            .unwrap();
        assert_eq!(kept.players, vec![player("Spotify.exe", true)]);
        assert!(kept.music_only);
    }

    #[test]
    fn saved_settings_load_back() {
        let (store, path) = scratch_store("load-back");
        let dir = path.parent().unwrap().to_owned();
        let wanted = Settings {
            theme: Theme::Light,
            bio_prefix: "♪".to_owned(),
            restore_on_quit_or_sleep: false,
            leave_manual_edits: false,
            edit_check: EditCheck::TrackChange,
            players: Vec::new(),
            music_only: true,
            emoji_mode: EmojiMode::EveryN,
            emoji_interval: 30,
            emoji_set: Vec::new(),
            fixed_emoji: None,
        };
        let patch = SettingsPatch {
            theme: Some(Theme::Light),
            bio_prefix: Some(" ♪ ".to_owned()),
            restore_on_quit_or_sleep: Some(false),
            leave_manual_edits: Some(false),
            edit_check: Some(EditCheck::TrackChange),
            music_only: Some(true),
            emoji_mode: Some(EmojiMode::EveryN),
            emoji_interval: Some(30),
        };
        let kept = store.update(patch).unwrap();
        assert_eq!(kept, wanted);
        assert_eq!(store.current(), wanted);
        assert_eq!(load_json::<Settings>(&path).unwrap(), Some(wanted));
        let _ = std::fs::remove_dir_all(dir);
    }
}
//endregion
