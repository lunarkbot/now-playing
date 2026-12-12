//! Writing the track into the owner's profile, and putting the owner's own bio and emoji
//! status back afterwards.
//!
//! Before the app first replaces either, it saves the user's own to the state file; it
//! keeps that copy until it has restored it, so a crash in between loses nothing.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::media::Track;
use crate::state::{BusinessLink, OriginalBio, OriginalEmojiStatus, State, StateError, StateFile};
use crate::telegram::{Bot, EmojiStatus, TelegramError, UserId};

/// The longest bio Telegram accepts from a Premium account, in UTF-16 code units.
pub const BIO_LIMIT: usize = 140;

/// An emoji status that expires sooner than this is not worth restoring.
const RESTORE_MARGIN_SECS: i64 = 60;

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

/// What [`restore`] put back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Restored {
    /// The user's own bio was put back.
    pub bio: bool,
    /// The user's own emoji status was put back.
    pub emoji_status: bool,
}

/// The bio for a track: `🎧 Artist — Title`, shortened to fit.
#[must_use]
pub fn bio_for_track(track: &Track) -> String {
    let title = track.title.trim();
    let artist = track.artist.trim();
    if artist.is_empty() {
        fit_bio(&format!("🎧 {title}"))
    } else {
        fit_bio(&format!("🎧 {artist} — {title}"))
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
            .is_none_or(|expires_at| expires_at > now + RESTORE_MARGIN_SECS)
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
    if state.original_bio.is_none() {
        let chat = bot.get_chat(owner).await?;
        state.original_bio = Some(OriginalBio { bio: chat.bio });
        file.save(state)?;
    }
    bot.set_business_account_bio(&connection_id, Some(bio))
        .await?;
    Ok(())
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
    if state.original_emoji_status.is_none() {
        let chat = bot.get_chat(owner).await?;
        state.original_emoji_status = Some(OriginalEmojiStatus {
            status: chat.emoji_status(),
        });
        file.save(state)?;
    }
    bot.set_user_emoji_status(owner, Some(status)).await?;
    Ok(())
}

/// Puts back the user's own bio and emoji status, whichever the app replaced, and forgets
/// the saved copies. Tries both even when the first fails.
///
/// # Errors
///
/// The first [`ProfileError`] met; a copy that could not be restored stays saved for the
/// next attempt.
pub async fn restore(
    bot: &Bot,
    file: &StateFile,
    state: &mut State,
) -> Result<Restored, ProfileError> {
    let bio = restore_bio(bot, file, state).await;
    let emoji_status = restore_emoji_status(bot, file, state).await;
    Ok(Restored {
        bio: bio?,
        emoji_status: emoji_status?,
    })
}

async fn restore_bio(bot: &Bot, file: &StateFile, state: &mut State) -> Result<bool, ProfileError> {
    let Some(original) = &state.original_bio else {
        return Ok(false);
    };
    let connection_id = writable_link(state)?.connection_id.as_str();
    bot.set_business_account_bio(connection_id, original.bio.as_deref())
        .await?;
    state.original_bio = None;
    file.save(state)?;
    Ok(true)
}

async fn restore_emoji_status(
    bot: &Bot,
    file: &StateFile,
    state: &mut State,
) -> Result<bool, ProfileError> {
    let Some(original) = &state.original_emoji_status else {
        return Ok(false);
    };
    let status = restorable_emoji_status(original.status.clone(), unix_now());
    bot.set_user_emoji_status(owner(state)?, status.as_ref())
        .await?;
    state.original_emoji_status = None;
    file.save(state)?;
    Ok(true)
}

fn owner(state: &State) -> Result<UserId, ProfileError> {
    state
        .owner
        .as_ref()
        .map(|owner| owner.id)
        .ok_or(ProfileError::NoOwner)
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
mod tests {
    use super::*;

    fn track(artist: &str, title: &str) -> Track {
        Track {
            title: title.to_owned(),
            artist: artist.to_owned(),
        }
    }

    fn status(expires_at: Option<i64>) -> EmojiStatus {
        EmojiStatus {
            custom_emoji_id: "5368324170671202286".to_owned(),
            expires_at,
        }
    }

    #[test]
    fn bio_names_artist_and_title() {
        assert_eq!(
            bio_for_track(&track(" Daft Punk ", "One More Time ")),
            "🎧 Daft Punk — One More Time"
        );
    }

    #[test]
    fn bio_without_artist_is_the_title_alone() {
        assert_eq!(
            bio_for_track(&track("", "Podcast episode")),
            "🎧 Podcast episode"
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
