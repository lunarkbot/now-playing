//! Custom emoji packs, found by the link the user pastes, such as `t.me/addemoji/<name>`.
//!
//! The link is never opened: the pack's name is read out of it and asked of the Bot API.

use serde::{Serialize, Serializer};

use crate::telegram::{Bot, CustomEmojiId, StickerType, TelegramError};
use crate::token::TokenError;

/// The longest name Telegram gives a sticker set.
const MAX_NAME_LENGTH: usize = 64;

/// What the Bot API answers `getStickerSet` with for a name no set goes by.
const BAD_REQUEST: i32 = 400;

/// A pack of custom emoji, as the windows show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EmojiPack {
    /// The pack's title.
    pub title: String,
    /// Its custom emoji, in the pack's order.
    pub emoji: Vec<CustomEmojiId>,
}

/// A pack that could not be found.
#[derive(Debug, thiserror::Error)]
pub enum PackError {
    /// The text is not a pack link.
    #[error("paste a pack link, such as https://t.me/addemoji/name, or an emoji ID")]
    NotALink,
    /// No pack goes by the name in the link.
    #[error("no pack goes by that link")]
    NotFound,
    /// The pack holds stickers, which cannot be an emoji status.
    #[error("that pack has stickers, not custom emoji")]
    NotEmoji,
    /// No bot token is stored.
    #[error("the bot is not set up")]
    NoBot,
    /// The stored bot token could not be read.
    #[error(transparent)]
    Token(#[from] TokenError),
    /// Telegram did not answer.
    #[error("Telegram cannot be reached; try again in a moment")]
    Offline,
    /// Telegram refused to give the pack.
    #[error("{0}")]
    Telegram(TelegramError),
}

impl From<TelegramError> for PackError {
    fn from(error: TelegramError) -> Self {
        match error {
            TelegramError::Transport(_) | TelegramError::Malformed(_) => Self::Offline,
            TelegramError::Api { code, .. } if code == BAD_REQUEST => Self::NotFound,
            error => Self::Telegram(error),
        }
    }
}

// A command's error reaches the window as its message.
impl Serialize for PackError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

/// The pack called `name`, as [`pack_name`] reads it out of a link, asked of Telegram.
///
/// # Errors
///
/// A [`PackError`] when the pack cannot be had, or holds no custom emoji.
pub async fn find(bot: &Bot, name: &str) -> Result<EmojiPack, PackError> {
    let set = bot.get_sticker_set(name).await?;
    if set.sticker_type != StickerType::CustomEmoji {
        return Err(PackError::NotEmoji);
    }
    Ok(EmojiPack {
        title: set.title,
        emoji: set
            .stickers
            .into_iter()
            .filter_map(|sticker| sticker.custom_emoji_id)
            .collect(),
    })
}

/// The pack name in `link`: `https://t.me/addemoji/<name>`, with or without its scheme, or
/// the same for `addstickers`; all but the name in any case, as a pasted link may come.
///
/// # Errors
///
/// [`PackError::NotALink`] for text that is no pack link.
pub fn pack_name(link: &str) -> Result<&str, PackError> {
    read_name(link).ok_or(PackError::NotALink)
}

fn read_name(link: &str) -> Option<&str> {
    let link = link.trim();
    let address = strip_prefix_ignoring_case(link, "https://")
        .or_else(|| strip_prefix_ignoring_case(link, "http://"))
        .unwrap_or(link);
    let path = strip_prefix_ignoring_case(address, "t.me/")?;
    let name = strip_prefix_ignoring_case(path, "addemoji/")
        .or_else(|| strip_prefix_ignoring_case(path, "addstickers/"))?;
    let name = name.split(['/', '?', '#']).next()?;
    is_pack_name(name).then_some(name)
}

/// `text` past `prefix`, which it starts with in any ASCII case.
fn strip_prefix_ignoring_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| text.get(prefix.len()..))
        .flatten()
}

/// Whether `name` is shaped as Telegram names a sticker set: a letter, then letters, digits
/// and underscores.
fn is_pack_name(name: &str) -> bool {
    name.len() <= MAX_NAME_LENGTH
        && name.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

//region Unit Tests
#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests fail loudly on a bad fixture"
)]
mod tests {
    use super::*;
    use crate::telegram::fake_api;

    const EMOJI_PACK: &str = r#"{"ok":true,"result":{"name":"Notes","title":"Music notes","sticker_type":"custom_emoji","stickers":[
        {"file_id":"a","file_unique_id":"a1","type":"custom_emoji","width":100,"height":100,"is_animated":true,"is_video":false,"custom_emoji_id":"111"},
        {"file_id":"b","file_unique_id":"b1","type":"custom_emoji","width":100,"height":100,"is_animated":false,"is_video":true,"custom_emoji_id":"222"}]}}"#;
    const STICKER_PACK: &str = r#"{"ok":true,"result":{"name":"Cats","title":"Cats","sticker_type":"regular","stickers":[
        {"file_id":"c","file_unique_id":"c1","type":"regular","width":512,"height":512,"is_animated":false,"is_video":false}]}}"#;
    const NO_SUCH_SET: &str =
        r#"{"ok":false,"error_code":400,"description":"Bad Request: STICKERSET_INVALID"}"#;

    #[test]
    fn a_pack_link_gives_its_name() {
        for link in [
            "https://t.me/addemoji/Notes",
            " http://t.me/addemoji/Notes ",
            "t.me/addemoji/Notes",
            "https://t.me/addemoji/Notes/",
            "https://t.me/addemoji/Notes?startapp=1",
            "https://t.me/addstickers/Notes",
            "HTTPS://T.me/AddEmoji/Notes",
        ] {
            assert_eq!(read_name(link), Some("Notes"), "{link}");
        }
        assert_eq!(
            read_name("t.me/addemoji/Music_2_by_somebot"),
            Some("Music_2_by_somebot")
        );
    }

    #[test]
    fn other_text_is_no_pack_link() {
        let too_long = format!("t.me/addemoji/{}", "a".repeat(MAX_NAME_LENGTH + 1));
        for text in [
            "",
            "Notes",
            "5368324170671202286",
            "https://t.me/somebot",
            "https://t.me/addemoji/",
            "https://t.me/addemoji/2Notes",
            "https://t.me/addemoji/No-tes",
            "https://example.com/addemoji/Notes",
            "https://t.me.example.com/addemoji/Notes",
            "ftp://t.me/addemoji/Notes",
            too_long.as_str(),
            "t.mé/addemoji/Notes",
        ] {
            assert_eq!(read_name(text), None, "{text}");
        }
        assert!(matches!(pack_name("Notes"), Err(PackError::NotALink)));
    }

    #[tokio::test]
    async fn a_pack_of_custom_emoji_is_found_by_its_name() {
        let api = fake_api::serve(&[("getStickerSet", EMOJI_PACK)]);
        let pack = find(&api.bot, "Notes").await.unwrap();
        assert_eq!(
            pack,
            EmojiPack {
                title: "Music notes".to_owned(),
                emoji: vec![
                    CustomEmojiId::parse("111").unwrap(),
                    CustomEmojiId::parse("222").unwrap()
                ],
            }
        );
        assert_eq!(
            api.calls(),
            [("getStickerSet".to_owned(), r#"{"name":"Notes"}"#.to_owned())]
        );
    }

    #[tokio::test]
    async fn a_pack_that_is_not_one_of_custom_emoji_is_refused() {
        let api = fake_api::serve(&[("getStickerSet", STICKER_PACK)]);
        let found = find(&api.bot, "Cats").await;
        assert!(matches!(found, Err(PackError::NotEmoji)), "{found:?}");

        let api = fake_api::serve(&[("getStickerSet", NO_SUCH_SET)]);
        let found = find(&api.bot, "Gone").await;
        assert!(matches!(found, Err(PackError::NotFound)), "{found:?}");
    }
}
//endregion
