//! Writing the track into the owner's profile, and putting the owner's own bio and emoji
//! status back afterwards.
//!
//! Before the app first replaces either, it saves the user's own to the state file; it
//! keeps that copy until it has restored it, so a crash in between loses nothing.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::media::Track;
use crate::problem::Problem;
use crate::state::{BusinessLink, OriginalBio, OriginalEmojiStatus, State, StateError, StateFile};
use crate::telegram::{Bot, EmojiStatus, TelegramError, UserId};

/// The longest bio Telegram accepts from a Premium account, in UTF-16 code units.
pub const BIO_LIMIT: usize = 140;

/// An emoji status that expires sooner than this is not worth restoring.
const RESTORE_MARGIN_SECS: i64 = 60;

/// Telegram's code for a rate limit, which may come without the wait it asks for.
const TOO_MANY_REQUESTS: i32 = 429;

/// How far Telegram's clock may run ahead of ours: the app's emoji status missing this close
/// to its expiry has expired, not been cleared by hand.
const EXPIRY_SLACK_SECS: i64 = 30;

/// A profile change that could not be made.
#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    /// No owner is bound.
    #[error("no owner is bound yet: send /start to the bot and confirm it in the app")]
    NoOwner,
    /// The owner has not connected the bot in Telegram Business.
    #[error("the owner has not connected the bot in Telegram Business")]
    NoBusinessLink,
    /// The owner disconnected the bot in Telegram Business.
    #[error("the bot is disconnected in Telegram Business")]
    BusinessLinkDisabled,
    /// The owner connected the bot without the right to edit the bio.
    #[error("the Telegram Business connection does not allow the bot to edit the bio")]
    NoBioRight,
    /// The bio is longer than Telegram allows.
    #[error("the bio is {0} characters long; Telegram allows {BIO_LIMIT}")]
    BioTooLong(usize),
    /// The Bot API call failed.
    #[error(transparent)]
    Telegram(#[from] TelegramError),
    /// The state file could not be written.
    #[error(transparent)]
    State(#[from] StateError),
}

/// What the user changed by hand since the app last wrote it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Edits {
    /// The bio no longer holds the app's text.
    pub bio: bool,
    /// The emoji status is no longer the app's.
    pub emoji_status: bool,
}

impl Edits {
    /// Whether anything was changed by hand.
    #[must_use]
    pub fn any(self) -> bool {
        self.bio || self.emoji_status
    }
}

/// What [`restore`] put back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Restored {
    /// The user's own bio was put back.
    pub bio: bool,
    /// The user's own emoji status was put back.
    pub emoji_status: bool,
}

/// The bio for a track: `prefix Artist — Title`, or the title alone without an artist,
/// shortened to fit. An empty prefix leaves the track alone.
#[must_use]
pub fn bio_for_track(track: &Track, prefix: &str) -> String {
    let title = track.title.trim();
    let artist = track.artist.trim();
    let line = if artist.is_empty() {
        title.to_owned()
    } else {
        format!("{artist} — {title}")
    };
    let prefix = prefix.trim();
    if prefix.is_empty() {
        fit_bio(&line)
    } else {
        fit_bio(&format!("{prefix} {line}"))
    }
}

/// The text cut to [`BIO_LIMIT`], ending in `…` when cut.
#[must_use]
pub fn fit_bio(text: &str) -> String {
    if bio_length(text) <= BIO_LIMIT {
        return text.to_owned();
    }
    let mut fitted = String::new();
    let mut length = 1; // the ellipsis
    for c in text.chars() {
        length += c.len_utf16();
        if length > BIO_LIMIT {
            break;
        }
        fitted.push(c);
    }
    fitted.truncate(fitted.trim_end().len());
    fitted.push('…');
    fitted
}

/// The length Telegram measures a bio by: UTF-16 code units, so an emoji may count twice.
fn bio_length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The emoji status to put back: the saved one, unless it has expired or is about to.
#[must_use]
pub fn restorable_emoji_status(original: Option<EmojiStatus>, now: i64) -> Option<EmojiStatus> {
    original.filter(|status| {
        status
            .expires_at
            .is_none_or(|expires_at| expires_at > now.saturating_add(RESTORE_MARGIN_SECS))
    })
}

/// The current time in Unix seconds.
#[must_use]
pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}

/// Sets the owner's bio through the Business connection, saving the user's own first.
///
/// # Errors
///
/// A [`ProfileError`] if no owner or no usable Business connection is set up, the bio is
/// too long, the Bot API call fails or the state cannot be saved.
pub async fn set_bio(
    bot: &Bot,
    file: &StateFile,
    state: &mut State,
    bio: &str,
) -> Result<(), ProfileError> {
    let owner = owner(state)?;
    let connection_id = writable_link(state)?.connection_id.clone();
    let length = bio_length(bio);
    if length > BIO_LIMIT {
        return Err(ProfileError::BioTooLong(length));
    }
    let took_copy = state.original_bio.is_none();
    if took_copy {
        let chat = bot.get_chat(owner).await?;
        commit(file, state, |s| {
            s.original_bio = Some(OriginalBio { bio: chat.bio })
        })?;
    }
    let previous = forget_written(file, state)?;
    let written = bot
        .set_business_account_bio(&connection_id, Some(bio))
        .await;
    if refused(&written) {
        let _ = commit(file, state, |s| {
            s.written_bio = previous;
            if took_copy {
                s.original_bio = None;
            }
        });
    }
    written?;
    commit(file, state, |s| s.written_bio = Some(bio.to_owned()))?;
    Ok(())
}

/// Forgets the app's text before a change to the bio and returns it. Until the outcome is
/// saved, the bio may hold the old text or the new one: a write that lands unseen, or a crash
/// before its outcome is saved, must not leave the old text to be taken for a hand edit. A
/// refusal leaves the bio as it was, so the caller puts the text back.
fn forget_written(file: &StateFile, state: &mut State) -> Result<Option<String>, StateError> {
    let previous = state.written_bio.clone();
    if previous.is_some() {
        commit(file, state, |s| s.written_bio = None)?;
    }
    Ok(previous)
}

/// What the user changed by hand since the app last wrote it, read in one call: a bio that no
/// longer holds the app's text, an emoji status that is no longer the app's. Only `bio` asks
/// about the bio; a part the app has nothing of its own known in is not changed.
///
/// # Errors
///
/// A [`ProfileError`] if no owner is bound or the profile cannot be read.
pub async fn edits_by_hand(
    bot: &Bot,
    state: &State,
    bio: bool,
    now: i64,
) -> Result<Edits, ProfileError> {
    let written_bio = state
        .original_bio
        .as_ref()
        .and(state.written_bio.as_deref())
        .filter(|_| bio);
    let written_status = state
        .original_emoji_status
        .as_ref()
        .and(state.written_emoji_status.as_ref());
    if written_bio.is_none() && written_status.is_none() {
        return Ok(Edits::default());
    }
    let chat = bot.get_chat(owner(state)?).await?;
    Ok(Edits {
        // Compared trimmed: Telegram may drop spaces at the ends of a bio it stores.
        bio: written_bio
            .is_some_and(|written| chat.bio.as_deref().map(str::trim) != Some(written.trim())),
        emoji_status: written_status
            .is_some_and(|written| emoji_status_edited(chat.emoji_status().as_ref(), written, now)),
    })
}

/// Whether the emoji status `current` is not the app's `written` one, nor gone because the
/// app's expired.
fn emoji_status_edited(current: Option<&EmojiStatus>, written: &EmojiStatus, now: i64) -> bool {
    match current {
        Some(status) => status.custom_emoji_id != written.custom_emoji_id,
        None => !written
            .expires_at
            .is_some_and(|expires_at| expires_at <= now.saturating_add(EXPIRY_SLACK_SECS)),
    }
}

/// Leaves the bio to the user: forgets the saved copy and the app's text, so the app
/// neither writes over what they set nor puts the old bio back over it.
///
/// # Errors
///
/// A [`StateError`] if the state cannot be saved; the copy is then kept.
pub fn hand_bio_over(file: &StateFile, state: &mut State) -> Result<(), StateError> {
    commit(file, state, |s| {
        s.original_bio = None;
        s.written_bio = None;
    })
}

/// Leaves the emoji status to the user, as [`hand_bio_over`] does the bio.
///
/// # Errors
///
/// A [`StateError`] if the state cannot be saved; the copy is then kept.
pub fn hand_emoji_status_over(file: &StateFile, state: &mut State) -> Result<(), StateError> {
    commit(file, state, |s| {
        s.original_emoji_status = None;
        s.written_emoji_status = None;
    })
}

/// Leaves to the user what they changed by hand since the app last set it: its saved copy is
/// dropped, so nothing writes it over or puts it back. Returns what they changed.
///
/// # Errors
///
/// A [`ProfileError`] if the profile cannot be read or the state cannot be saved.
pub async fn leave_hand_edits(
    bot: &Bot,
    file: &StateFile,
    state: &mut State,
    now: i64,
) -> Result<Edits, ProfileError> {
    // A Business link that cannot write the bio fails the change on its own: reading the bio
    // first would cost a call on every retry.
    let bio = check_bio_link(state).is_ok();
    let edits = edits_by_hand(bot, state, bio, now).await?;
    if edits.bio {
        hand_bio_over(file, state)?;
    }
    if edits.emoji_status {
        hand_emoji_status_over(file, state)?;
    }
    Ok(edits)
}

/// Sets the owner's emoji status, saving the user's own first.
///
/// # Errors
///
/// A [`ProfileError`] if no owner is bound, the Bot API call fails (such as when the owner
/// has not granted the bot access to the emoji status) or the state cannot be saved.
pub async fn set_emoji_status(
    bot: &Bot,
    file: &StateFile,
    state: &mut State,
    status: &EmojiStatus,
) -> Result<(), ProfileError> {
    let owner = owner(state)?;
    let took_copy = state.original_emoji_status.is_none();
    if took_copy {
        let chat = bot.get_chat(owner).await?;
        commit(file, state, |s| {
            s.original_emoji_status = Some(OriginalEmojiStatus {
                status: chat.emoji_status(),
            });
        })?;
    }
    let previous = forget_written_emoji_status(file, state)?;
    let written = bot.set_user_emoji_status(owner, Some(status)).await;
    if refused(&written) {
        let denied = written.as_ref().is_err_and(is_denial);
        let _ = commit(file, state, |s| {
            s.written_emoji_status = previous;
            if took_copy {
                s.original_emoji_status = None;
            }
            if denied {
                s.emoji_status_granted = false;
            }
        });
    }
    written?;
    // Telegram takes the status only from a bot the owner allowed: proof of the grant, even
    // one the app never heard or forgot after a mistyped emoji id was refused.
    commit(file, state, |s| {
        s.written_emoji_status = Some(status.clone());
        s.emoji_status_granted = true;
    })?;
    Ok(())
}

/// Forgets the app's emoji status before a change to it and returns it, for the reason
/// [`forget_written`] gives for the bio.
fn forget_written_emoji_status(
    file: &StateFile,
    state: &mut State,
) -> Result<Option<EmojiStatus>, StateError> {
    let previous = state.written_emoji_status.clone();
    if previous.is_some() {
        commit(file, state, |s| s.written_emoji_status = None)?;
    }
    Ok(previous)
}

/// Puts back the user's own bio and emoji status, whichever the app replaced, and forgets
/// the saved copies. Tries both even when the first fails.
///
/// # Errors
///
/// A [`ProfileError`] of either: one that [`may_pass`] before one that may not, else the
/// bio's. A copy that could not be restored stays saved for the next attempt.
pub async fn restore(
    bot: &Bot,
    file: &StateFile,
    state: &mut State,
) -> Result<Restored, ProfileError> {
    let bio = restore_bio(bot, file, state).await;
    let emoji_status = restore_emoji_status(bot, file, state).await;
    match (bio, emoji_status) {
        (Ok(bio), Ok(emoji_status)) => Ok(Restored { bio, emoji_status }),
        // Whether trying again is worth it hangs on the error given.
        (Err(bio), Err(emoji_status)) if !may_pass(&bio) && may_pass(&emoji_status) => {
            Err(emoji_status)
        }
        (Err(error), _) | (_, Err(error)) => Err(error),
    }
}

async fn restore_bio(bot: &Bot, file: &StateFile, state: &mut State) -> Result<bool, ProfileError> {
    let Some(original) = &state.original_bio else {
        return Ok(false);
    };
    let bio = original.bio.clone();
    let connection_id = writable_link(state)?.connection_id.clone();
    // Kept going when the state cannot be saved: putting the user's bio back comes first.
    let previous = forget_written(file, state).unwrap_or_else(|_| state.written_bio.clone());
    let restored = bot
        .set_business_account_bio(&connection_id, bio.as_deref())
        .await;
    if refused(&restored) {
        let _ = commit(file, state, |s| s.written_bio = previous);
    }
    restored?;
    commit(file, state, |s| {
        s.original_bio = None;
        s.written_bio = None;
    })?;
    Ok(true)
}

/// Puts back the user's own emoji status, if the app replaced it, and forgets the saved copy.
/// Returns whether it put one back: not when there was none, nor when Telegram denied the bot
/// the emoji status. Then the copy is dropped, since no attempt could succeed, and the app's
/// own status expires by itself.
///
/// # Errors
///
/// A [`ProfileError`] if the Bot API call fails otherwise or the state cannot be saved; the
/// copy then stays for the next attempt.
pub async fn restore_emoji_status(
    bot: &Bot,
    file: &StateFile,
    state: &mut State,
) -> Result<bool, ProfileError> {
    let Some(original) = &state.original_emoji_status else {
        return Ok(false);
    };
    let status = restorable_emoji_status(original.status.clone(), unix_now());
    let owner = owner(state)?;
    let previous = forget_written_emoji_status(file, state)
        .unwrap_or_else(|_| state.written_emoji_status.clone());
    let restored = bot.set_user_emoji_status(owner, status.as_ref()).await;
    if let Err(error) = &restored
        && is_denial(error)
    {
        commit(file, state, |s| {
            s.original_emoji_status = None;
            s.written_emoji_status = None;
            s.emoji_status_granted = false;
        })?;
        return Ok(false);
    }
    if refused(&restored) {
        let _ = commit(file, state, |s| s.written_emoji_status = previous);
    }
    restored?;
    commit(file, state, |s| {
        s.original_emoji_status = None;
        s.written_emoji_status = None;
    })?;
    Ok(true)
}

/// Whether a failed change may succeed if tried again later: Telegram out of reach, busy or
/// rate limiting, or a state file that could not be saved. A refusal, a rejected token or a
/// missing Business connection stays until the user acts.
#[must_use]
pub fn may_pass(error: &ProfileError) -> bool {
    match error {
        ProfileError::Telegram(TelegramError::Api {
            code, retry_after, ..
        }) => retry_after.is_some() || *code == TOO_MANY_REQUESTS || *code >= 500,
        ProfileError::Telegram(error) => Problem::of_telegram(error) == Problem::Offline,
        ProfileError::State(_) => true,
        ProfileError::NoOwner
        | ProfileError::NoBusinessLink
        | ProfileError::BusinessLinkDisabled
        | ProfileError::NoBioRight
        | ProfileError::BioTooLong(_) => false,
    }
}

/// Telegram turned the request down for good, as it does the emoji status of a user who has
/// not granted the bot access. A rejected token or a rate limit is no denial: both pass.
#[must_use]
pub fn is_denial(error: &TelegramError) -> bool {
    matches!(
        error,
        TelegramError::Api {
            code: 400 | 403,
            retry_after: None,
            ..
        }
    )
}

/// Applies `change` to the state only once the changed state is saved: memory must never
/// hold a copy of the user's own profile that the file lacks, or the reverse.
fn commit(
    file: &StateFile,
    state: &mut State,
    change: impl FnOnce(&mut State),
) -> Result<(), StateError> {
    let mut next = state.clone();
    change(&mut next);
    file.save(&next)?;
    *state = next;
    Ok(())
}

/// Telegram refused the write, so the profile is unchanged and a copy taken for it must go:
/// kept, it would later overwrite what the user sets by hand. A transport error is not a
/// refusal: the write may have landed.
fn refused(result: &Result<(), TelegramError>) -> bool {
    matches!(result, Err(TelegramError::Api { .. }))
}

fn owner(state: &State) -> Result<UserId, ProfileError> {
    state
        .owner
        .as_ref()
        .map(|owner| owner.id)
        .ok_or(ProfileError::NoOwner)
}

/// Checks that an owner is bound and their Business connection lets the bot write the bio.
///
/// # Errors
///
/// The [`ProfileError`] naming what is missing.
pub fn check_bio_link(state: &State) -> Result<(), ProfileError> {
    owner(state)?;
    writable_link(state).map(drop)
}

fn writable_link(state: &State) -> Result<&BusinessLink, ProfileError> {
    let link = state
        .business
        .as_ref()
        .ok_or(ProfileError::NoBusinessLink)?;
    if !link.is_enabled {
        Err(ProfileError::BusinessLinkDisabled)
    } else if !link.can_edit_bio {
        Err(ProfileError::NoBioRight)
    } else {
        Ok(link)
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
    use crate::state::Owner;
    use crate::telegram::{CustomEmojiId, fake_api};

    const GET_CHAT: (&str, &str) = (
        "getChat",
        r#"{"ok":true,"result":{"id":42,"type":"private","bio":"my own bio","emoji_status_custom_emoji_id":"111"}}"#,
    );
    /// The owner's bio still holds the app's text.
    const GET_CHAT_APP_BIO: (&str, &str) = (
        "getChat",
        r#"{"ok":true,"result":{"id":42,"type":"private","bio":"🎧 Song"}}"#,
    );
    const OK: &str = r#"{"ok":true,"result":true}"#;
    const REFUSED: &str =
        r#"{"ok":false,"error_code":403,"description":"Forbidden: not enough rights"}"#;

    /// A bound owner with a Business connection that may edit the bio.
    fn ready() -> State {
        State {
            owner: Some(Owner {
                id: UserId(42),
                name: "Ada".to_owned(),
            }),
            business: Some(BusinessLink {
                connection_id: "conn".to_owned(),
                can_edit_bio: true,
                is_enabled: true,
            }),
            ..State::default()
        }
    }

    /// A fresh folder of its own under the system temp dir.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir()
            .join("now-playing-tests")
            .join(format!("profile-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn writable(name: &str) -> StateFile {
        StateFile::new(scratch(name).join("state.json"))
    }

    /// A state file whose folder is a file, so every save fails.
    fn unwritable(name: &str) -> StateFile {
        let blocker = scratch(name).join("blocker");
        std::fs::write(&blocker, b"").unwrap();
        StateFile::new(blocker.join("state.json"))
    }

    #[tokio::test]
    async fn bio_is_saved_then_written_then_restored() {
        let api = fake_api::serve(&[GET_CHAT, ("setBusinessAccountBio", OK)]);
        let file = writable("roundtrip");
        let mut state = ready();

        set_bio(&api.bot, &file, &mut state, "🎧 Song")
            .await
            .unwrap();
        let saved = Some(OriginalBio {
            bio: Some("my own bio".to_owned()),
        });
        assert_eq!(state.original_bio, saved);
        assert_eq!(file.load().unwrap().original_bio, saved);

        let restored = restore(&api.bot, &file, &mut state).await.unwrap();
        assert!(restored.bio && !restored.emoji_status);
        assert_eq!(state.original_bio, None);
        assert_eq!(file.load().unwrap().original_bio, None);
        let calls = api.calls();
        assert_eq!(
            api.methods(),
            ["getChat", "setBusinessAccountBio", "setBusinessAccountBio"]
        );
        assert!(
            calls[2].1.contains(r#""bio":"my own bio""#),
            "{}",
            calls[2].1
        );
    }

    /// The state after the app wrote `🎧 Song` over the user's own bio.
    fn written() -> State {
        State {
            original_bio: Some(OriginalBio {
                bio: Some("my own bio".to_owned()),
            }),
            written_bio: Some("🎧 Song".to_owned()),
            ..ready()
        }
    }

    #[tokio::test]
    async fn written_text_is_remembered_then_forgotten_on_restore() {
        let api = fake_api::serve(&[GET_CHAT, ("setBusinessAccountBio", OK)]);
        let file = writable("written");
        let mut state = ready();
        set_bio(&api.bot, &file, &mut state, "🎧 Song")
            .await
            .unwrap();
        assert_eq!(state.written_bio.as_deref(), Some("🎧 Song"));
        assert_eq!(file.load().unwrap().written_bio.as_deref(), Some("🎧 Song"));

        restore(&api.bot, &file, &mut state).await.unwrap();
        assert_eq!(state.written_bio, None);
        assert_eq!(file.load().unwrap().written_bio, None);
    }

    /// An answer that is not the Bot API's: the write may have landed or not.
    const UNREADABLE: &str = "<html>gateway timeout</html>";

    #[tokio::test]
    async fn write_of_unknown_outcome_forgets_the_written_text() {
        let api = fake_api::serve(&[("setBusinessAccountBio", UNREADABLE)]);
        let file = writable("unknown-write");
        let mut state = written();
        let result = set_bio(&api.bot, &file, &mut state, "🎧 Other").await;
        assert!(result.is_err());
        assert_eq!(state.written_bio, None);
        assert_eq!(file.load().unwrap().written_bio, None);
        assert!(state.original_bio.is_some(), "a copy taken earlier stays");
    }

    #[tokio::test]
    async fn refused_write_keeps_the_written_text() {
        let api = fake_api::serve(&[("setBusinessAccountBio", REFUSED)]);
        let file = writable("refused-write");
        let mut state = written();
        let result = set_bio(&api.bot, &file, &mut state, "🎧 Other").await;
        assert!(result.is_err());
        assert_eq!(state.written_bio.as_deref(), Some("🎧 Song"));
        assert_eq!(file.load().unwrap().written_bio.as_deref(), Some("🎧 Song"));
    }

    #[tokio::test]
    async fn write_that_cannot_forget_the_old_text_is_not_sent() {
        let api = fake_api::serve(&[("setBusinessAccountBio", OK)]);
        let mut state = written();
        let result = set_bio(
            &api.bot,
            &unwritable("stale-written"),
            &mut state,
            "🎧 Other",
        )
        .await;
        assert!(matches!(result, Err(ProfileError::State(_))), "{result:?}");
        assert!(
            api.methods().is_empty(),
            "wrote while the old text stayed on disk"
        );
    }

    #[tokio::test]
    async fn restore_of_unknown_outcome_forgets_the_written_text() {
        let api = fake_api::serve(&[("setBusinessAccountBio", UNREADABLE)]);
        let file = writable("unknown-restore");
        let mut state = written();
        assert!(restore(&api.bot, &file, &mut state).await.is_err());
        assert_eq!(state.written_bio, None);
        assert!(
            state.original_bio.is_some(),
            "the copy waits for the next restore"
        );
    }

    #[tokio::test]
    async fn refused_restore_keeps_the_written_text() {
        let api = fake_api::serve(&[("setBusinessAccountBio", REFUSED)]);
        let file = writable("refused-restore");
        let mut state = written();
        assert!(restore(&api.bot, &file, &mut state).await.is_err());
        assert_eq!(state.written_bio.as_deref(), Some("🎧 Song"));
    }

    #[tokio::test]
    async fn bio_holding_the_apps_text_is_not_a_hand_edit() {
        let api = fake_api::serve(&[GET_CHAT_APP_BIO]);
        let edits = edits_by_hand(&api.bot, &written(), true, NOW)
            .await
            .unwrap();
        assert!(!edits.any());
    }

    #[tokio::test]
    async fn bio_that_differs_from_the_apps_text_was_edited_by_hand() {
        let api = fake_api::serve(&[GET_CHAT]);
        let edits = edits_by_hand(&api.bot, &written(), true, NOW)
            .await
            .unwrap();
        assert_eq!(
            edits,
            Edits {
                bio: true,
                emoji_status: false
            }
        );
    }

    #[tokio::test]
    async fn without_the_apps_text_known_nothing_is_read() {
        let api = fake_api::serve(&[GET_CHAT]);
        let state = State {
            written_bio: None,
            ..written()
        };
        assert!(
            !edits_by_hand(&api.bot, &state, true, NOW)
                .await
                .unwrap()
                .any()
        );
        assert!(api.methods().is_empty());
    }

    #[tokio::test]
    async fn bio_left_out_of_the_check_is_not_read() {
        let api = fake_api::serve(&[GET_CHAT]);
        assert!(
            !edits_by_hand(&api.bot, &written(), false, NOW)
                .await
                .unwrap()
                .any()
        );
        assert!(api.methods().is_empty());
    }

    /// A moment well before the app's emoji status expires.
    const NOW: i64 = 1_000;

    /// The state after the app set the emoji status `222` over the user's own `111`.
    fn status_written() -> State {
        State {
            original_emoji_status: Some(OriginalEmojiStatus {
                status: Some(EmojiStatus {
                    custom_emoji_id: CustomEmojiId::parse("111").unwrap(),
                    expires_at: None,
                }),
            }),
            written_emoji_status: Some(app_status()),
            ..ready()
        }
    }

    fn app_status() -> EmojiStatus {
        EmojiStatus {
            custom_emoji_id: CustomEmojiId::parse("222").unwrap(),
            expires_at: Some(NOW + 600),
        }
    }

    #[tokio::test]
    async fn emoji_status_changed_by_hand_is_an_edit() {
        // The owner wears 111, their own, not the app's 222.
        let api = fake_api::serve(&[GET_CHAT]);
        let edits = edits_by_hand(&api.bot, &status_written(), true, NOW)
            .await
            .unwrap();
        assert_eq!(
            edits,
            Edits {
                bio: false,
                emoji_status: true
            }
        );
    }

    #[test]
    fn the_apps_own_emoji_status_is_no_edit() {
        assert!(!emoji_status_edited(
            Some(&app_status()),
            &app_status(),
            NOW
        ));
    }

    #[test]
    fn emoji_status_cleared_before_it_expired_is_an_edit() {
        assert!(emoji_status_edited(None, &app_status(), NOW));
    }

    #[test]
    fn emoji_status_gone_once_it_expired_is_no_edit() {
        let expiry = NOW + 600;
        assert!(!emoji_status_edited(None, &app_status(), expiry));
        assert!(!emoji_status_edited(
            None,
            &app_status(),
            expiry - EXPIRY_SLACK_SECS
        ));
        assert!(emoji_status_edited(
            None,
            &app_status(),
            expiry - EXPIRY_SLACK_SECS - 1
        ));
    }

    #[tokio::test]
    async fn emoji_status_is_saved_then_set_then_restored() {
        let api = fake_api::serve(&[GET_CHAT, ("setUserEmojiStatus", OK)]);
        let file = writable("status-roundtrip");
        let mut state = ready();
        set_emoji_status(&api.bot, &file, &mut state, &app_status())
            .await
            .unwrap();
        assert_eq!(state.written_emoji_status, Some(app_status()));
        assert!(
            file.load().unwrap().emoji_status_granted,
            "a status taken proves the grant"
        );
        assert_eq!(
            file.load().unwrap().written_emoji_status,
            Some(app_status())
        );

        assert!(
            restore_emoji_status(&api.bot, &file, &mut state)
                .await
                .unwrap()
        );
        assert_eq!(state.original_emoji_status, None);
        assert_eq!(state.written_emoji_status, None);
        let calls = api.calls();
        assert!(
            calls[2]
                .1
                .contains(r#""emoji_status_custom_emoji_id":"111""#),
            "{}",
            calls[2].1
        );
    }

    #[tokio::test]
    async fn no_status_of_the_users_own_is_put_back_as_an_empty_one() {
        let api = fake_api::serve(&[("setUserEmojiStatus", OK)]);
        let file = writable("status-none");
        let mut state = State {
            original_emoji_status: Some(OriginalEmojiStatus { status: None }),
            ..status_written()
        };
        assert!(
            restore_emoji_status(&api.bot, &file, &mut state)
                .await
                .unwrap()
        );
        let calls = api.calls();
        assert!(
            calls[0].1.contains(r#""emoji_status_custom_emoji_id":"""#),
            "{}",
            calls[0].1
        );
    }

    #[tokio::test]
    async fn refused_emoji_status_keeps_the_one_written_before() {
        let api = fake_api::serve(&[("setUserEmojiStatus", REFUSED)]);
        let file = writable("status-refused-later");
        let mut state = status_written();
        let other = EmojiStatus {
            custom_emoji_id: CustomEmojiId::parse("333").unwrap(),
            expires_at: Some(NOW + 600),
        };
        let result = set_emoji_status(&api.bot, &file, &mut state, &other).await;
        assert!(result.is_err());
        assert_eq!(state.written_emoji_status, Some(app_status()));
        assert!(state.original_emoji_status.is_some());
    }

    #[tokio::test]
    async fn denied_restore_of_the_emoji_status_forgets_the_copy() {
        let api = fake_api::serve(&[("setUserEmojiStatus", REFUSED)]);
        let file = writable("status-denied");
        let mut state = State {
            emoji_status_granted: true,
            ..status_written()
        };
        let restored = restore_emoji_status(&api.bot, &file, &mut state).await;
        assert!(!restored.unwrap(), "nothing was put back");
        assert_eq!(state.original_emoji_status, None);
        assert_eq!(state.written_emoji_status, None);
        assert!(!state.emoji_status_granted);
        assert_eq!(file.load().unwrap().original_emoji_status, None);
    }

    #[test]
    fn only_a_failure_that_may_pass_is_worth_waiting_for() {
        let api = |code, retry_after| {
            ProfileError::Telegram(TelegramError::Api {
                method: "setBusinessAccountBio",
                code,
                description: String::new(),
                retry_after,
            })
        };
        assert!(may_pass(&api(429, Some(5))));
        assert!(may_pass(&api(429, None)));
        assert!(may_pass(&api(502, None)));
        assert!(!may_pass(&api(401, None)));
        assert!(!may_pass(&api(403, None)));
        assert!(!may_pass(&ProfileError::NoBusinessLink));
        assert!(!may_pass(&ProfileError::NoBioRight));
    }

    #[tokio::test]
    async fn restore_gives_the_failure_that_may_pass() {
        let busy = r#"{"ok":false,"error_code":502,"description":"Bad Gateway"}"#;
        let api = fake_api::serve(&[("setUserEmojiStatus", busy)]);
        let file = writable("restore-passing");
        let mut state = State {
            business: Some(BusinessLink {
                connection_id: "conn".to_owned(),
                can_edit_bio: true,
                is_enabled: false,
            }),
            ..State {
                original_bio: written().original_bio,
                ..status_written()
            }
        };
        let result = restore(&api.bot, &file, &mut state).await;
        assert!(
            result.as_ref().is_err_and(may_pass),
            "a lasting bio failure hid one that may pass: {result:?}"
        );
    }

    #[tokio::test]
    async fn denied_emoji_status_forgets_the_grant() {
        let api = fake_api::serve(&[("setUserEmojiStatus", REFUSED)]);
        let file = writable("status-denied-grant");
        let mut state = State {
            emoji_status_granted: true,
            ..status_written()
        };
        assert!(
            set_emoji_status(&api.bot, &file, &mut state, &app_status())
                .await
                .is_err()
        );
        assert!(!state.emoji_status_granted);
        assert!(!file.load().unwrap().emoji_status_granted);
    }

    #[tokio::test]
    async fn emoji_status_turned_down_for_a_passing_reason_keeps_the_grant() {
        let limited = r#"{"ok":false,"error_code":429,"description":"Too Many Requests","parameters":{"retry_after":5}}"#;
        let api = fake_api::serve(&[("setUserEmojiStatus", limited)]);
        let file = writable("status-limited-grant");
        let mut state = State {
            emoji_status_granted: true,
            ..status_written()
        };
        assert!(
            set_emoji_status(&api.bot, &file, &mut state, &app_status())
                .await
                .is_err()
        );
        assert!(state.emoji_status_granted);
    }

    #[tokio::test]
    async fn restore_turned_down_for_a_passing_reason_keeps_the_copy() {
        let rejected = r#"{"ok":false,"error_code":401,"description":"Unauthorized"}"#;
        let limited = r#"{"ok":false,"error_code":429,"description":"Too Many Requests","parameters":{"retry_after":5}}"#;
        for (name, answer) in [("token", rejected), ("limit", limited)] {
            let api = fake_api::serve(&[("setUserEmojiStatus", answer)]);
            let file = writable(&format!("status-kept-{name}"));
            let mut state = status_written();
            assert!(
                restore_emoji_status(&api.bot, &file, &mut state)
                    .await
                    .is_err()
            );
            assert!(state.original_emoji_status.is_some(), "{name}");
            assert_eq!(state.written_emoji_status, Some(app_status()), "{name}");
        }
    }

    #[tokio::test]
    async fn handing_the_emoji_status_over_forgets_the_copy() {
        let file = writable("status-hand-over");
        let mut state = status_written();
        hand_emoji_status_over(&file, &mut state).unwrap();
        assert_eq!(state.original_emoji_status, None);
        assert_eq!(state.written_emoji_status, None);
    }

    #[tokio::test]
    async fn a_bio_edited_by_hand_is_not_put_back() {
        let api = fake_api::serve(&[GET_CHAT]);
        let file = writable("left-to-the-user");
        let mut state = written();
        let edits = leave_hand_edits(&api.bot, &file, &mut state, NOW)
            .await
            .unwrap();
        assert!(edits.bio);
        restore(&api.bot, &file, &mut state).await.unwrap();
        assert_eq!(
            api.methods(),
            ["getChat"],
            "the user's own edit is written over"
        );
    }

    #[tokio::test]
    async fn handing_the_bio_over_forgets_the_copy() {
        let file = writable("hand-over");
        let mut state = written();
        hand_bio_over(&file, &mut state).unwrap();
        assert_eq!(state.original_bio, None);
        assert_eq!(state.written_bio, None);
        assert_eq!(file.load().unwrap().original_bio, None);
    }

    #[tokio::test]
    async fn copy_that_could_not_be_saved_is_not_kept() {
        let api = fake_api::serve(&[GET_CHAT, ("setBusinessAccountBio", OK)]);
        let mut state = ready();
        let result = set_bio(&api.bot, &unwritable("unsaved"), &mut state, "x").await;
        assert!(matches!(result, Err(ProfileError::State(_))), "{result:?}");
        assert_eq!(
            state.original_bio, None,
            "memory claims a copy the file lacks"
        );
        assert_eq!(
            api.methods(),
            ["getChat"],
            "wrote the bio without a saved copy"
        );
    }

    #[tokio::test]
    async fn restored_copy_is_kept_until_the_file_forgets_it() {
        let api = fake_api::serve(&[("setBusinessAccountBio", OK)]);
        let original = Some(OriginalBio { bio: None });
        let mut state = State {
            original_bio: original.clone(),
            ..ready()
        };
        let result = restore(&api.bot, &unwritable("restore"), &mut state).await;
        assert!(matches!(result, Err(ProfileError::State(_))), "{result:?}");
        assert_eq!(state.original_bio, original);
    }

    #[tokio::test]
    async fn refused_bio_drops_the_copy_it_just_took() {
        let api = fake_api::serve(&[GET_CHAT, ("setBusinessAccountBio", REFUSED)]);
        let file = writable("refused-bio");
        let mut state = ready();
        let result = set_bio(&api.bot, &file, &mut state, "x").await;
        assert!(
            matches!(
                result,
                Err(ProfileError::Telegram(TelegramError::Api { code: 403, .. }))
            ),
            "{result:?}"
        );
        assert_eq!(state.original_bio, None);
        assert_eq!(file.load().unwrap().original_bio, None);
    }

    #[tokio::test]
    async fn refused_emoji_status_drops_the_copy_it_just_took() {
        let api = fake_api::serve(&[GET_CHAT, ("setUserEmojiStatus", REFUSED)]);
        let file = writable("refused-status");
        let mut state = ready();
        let status = EmojiStatus {
            custom_emoji_id: CustomEmojiId::parse("222").unwrap(),
            expires_at: None,
        };
        let result = set_emoji_status(&api.bot, &file, &mut state, &status).await;
        assert!(
            matches!(
                result,
                Err(ProfileError::Telegram(TelegramError::Api { .. }))
            ),
            "{result:?}"
        );
        assert_eq!(state.original_emoji_status, None);
        assert_eq!(file.load().unwrap().original_emoji_status, None);
    }

    #[tokio::test]
    async fn refused_write_keeps_a_copy_taken_earlier() {
        let api = fake_api::serve(&[("setBusinessAccountBio", REFUSED)]);
        let file = writable("refused-later");
        let original = Some(OriginalBio {
            bio: Some("from before".to_owned()),
        });
        let mut state = State {
            original_bio: original.clone(),
            ..ready()
        };
        let result = set_bio(&api.bot, &file, &mut state, "x").await;
        assert!(result.is_err());
        assert_eq!(
            state.original_bio, original,
            "the app's earlier text is still in the bio"
        );
    }

    #[test]
    fn far_future_now_does_not_overflow() {
        assert_eq!(
            restorable_emoji_status(Some(status(Some(i64::MAX))), i64::MAX),
            None
        );
    }

    fn track(artist: &str, title: &str) -> Track {
        Track {
            title: title.to_owned(),
            artist: artist.to_owned(),
        }
    }

    fn status(expires_at: Option<i64>) -> EmojiStatus {
        EmojiStatus {
            custom_emoji_id: CustomEmojiId::parse("5368324170671202286").unwrap(),
            expires_at,
        }
    }

    #[test]
    fn bio_names_artist_and_title() {
        assert_eq!(
            bio_for_track(&track(" Daft Punk ", "One More Time "), "🎧"),
            "🎧 Daft Punk — One More Time"
        );
    }

    #[test]
    fn bio_without_artist_is_the_title_alone() {
        assert_eq!(
            bio_for_track(&track("", "Podcast episode"), "🎧"),
            "🎧 Podcast episode"
        );
    }

    #[test]
    fn bio_takes_the_users_prefix() {
        assert_eq!(
            bio_for_track(&track("M83", "Midnight City"), " ♪ "),
            "♪ M83 — Midnight City"
        );
    }

    #[test]
    fn empty_prefix_leaves_the_track_alone() {
        assert_eq!(
            bio_for_track(&track("M83", "Midnight City"), "  "),
            "M83 — Midnight City"
        );
    }

    #[test]
    fn short_text_is_kept_whole() {
        let text = "a".repeat(BIO_LIMIT);
        assert_eq!(fit_bio(&text), text);
    }

    #[test]
    fn long_text_is_cut_to_the_limit_with_an_ellipsis() {
        let fitted = fit_bio(&"a".repeat(BIO_LIMIT + 1));
        assert_eq!(bio_length(&fitted), BIO_LIMIT);
        assert!(fitted.ends_with("a…"));
    }

    #[test]
    fn emoji_count_as_two_units_and_are_not_split() {
        // 🎵 is one char and two UTF-16 units; 70 of them are 140 units, 71 are too many.
        assert_eq!(fit_bio(&"🎵".repeat(70)), "🎵".repeat(70));
        let fitted = fit_bio(&"🎵".repeat(71));
        assert_eq!(fitted, format!("{}…", "🎵".repeat(69)));
        assert!(bio_length(&fitted) <= BIO_LIMIT);
    }

    #[test]
    fn cut_drops_trailing_spaces_before_the_ellipsis() {
        let text = format!("{} tail", "a".repeat(BIO_LIMIT - 2));
        assert_eq!(fit_bio(&text), format!("{}…", "a".repeat(BIO_LIMIT - 2)));
    }

    #[test]
    fn status_without_expiry_is_restored() {
        assert_eq!(
            restorable_emoji_status(Some(status(None)), 1000),
            Some(status(None))
        );
    }

    #[test]
    fn status_expiring_later_is_restored_with_its_expiry() {
        let later = Some(status(Some(1000 + RESTORE_MARGIN_SECS + 1)));
        assert_eq!(restorable_emoji_status(later.clone(), 1000), later);
    }

    #[test]
    fn status_expired_or_about_to_is_cleared() {
        for expires_at in [0, 999, 1000, 1000 + RESTORE_MARGIN_SECS] {
            assert_eq!(
                restorable_emoji_status(Some(status(Some(expires_at))), 1000),
                None,
                "{expires_at}"
            );
        }
    }

    #[test]
    fn no_status_stays_no_status() {
        assert_eq!(restorable_emoji_status(None, 1000), None);
    }

    #[test]
    fn bio_writes_need_an_enabled_link_with_the_bio_right() {
        let mut state = State::default();
        assert!(matches!(
            writable_link(&state),
            Err(ProfileError::NoBusinessLink)
        ));
        state.business = Some(BusinessLink {
            connection_id: "c".to_owned(),
            can_edit_bio: true,
            is_enabled: false,
        });
        assert!(matches!(
            writable_link(&state),
            Err(ProfileError::BusinessLinkDisabled)
        ));
        state.business = Some(BusinessLink {
            connection_id: "c".to_owned(),
            can_edit_bio: false,
            is_enabled: true,
        });
        assert!(matches!(
            writable_link(&state),
            Err(ProfileError::NoBioRight)
        ));
        state.business = Some(BusinessLink {
            connection_id: "c".to_owned(),
            can_edit_bio: true,
            is_enabled: true,
        });
        assert!(writable_link(&state).is_ok());
    }
}
//endregion
