//! Bot API types the app reads and writes, trimmed to the fields it uses.

use std::fmt;

use serde::ser::SerializeStruct as _;
use serde::{Deserialize, Serialize, Serializer};

/// A Telegram user id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UserId(pub i64);

impl fmt::Display for UserId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// One incoming update from `getUpdates`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Update {
    /// Increasing id; the next `getUpdates` offset is the last id plus one.
    pub update_id: i64,
    /// A message sent to the bot.
    pub message: Option<Message>,
    /// The bot was connected to or disconnected from a Telegram Business account.
    pub business_connection: Option<BusinessConnection>,
}

/// A message sent to the bot.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Message {
    /// The sender; absent for messages sent on behalf of a chat.
    pub from: Option<User>,
    /// The chat the message was sent in.
    pub chat: Chat,
    /// The text, for text messages.
    pub text: Option<String>,
    /// What a Mini App opened from a keyboard button sent back.
    pub web_app_data: Option<WebAppData>,
    /// The marked-up parts of the text, custom emoji among them.
    #[serde(default)]
    pub entities: Vec<MessageEntity>,
}

/// A marked-up part of a message's text.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MessageEntity {
    /// The custom emoji shown there, for a custom emoji entity.
    // Text, not a `CustomEmojiId`: one Telegram wrote oddly must not fail the whole batch of
    // updates, which would then come again and again.
    pub custom_emoji_id: Option<String>,
}

/// The data a Mini App sent with `Telegram.WebApp.sendData`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WebAppData {
    /// The data, as the Mini App wrote it; the user's client could have sent anything.
    pub data: String,
}

/// A keyboard the bot shows the user in place of the usual one, or takes away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyMarkup {
    /// Shows a keyboard.
    Keyboard(ReplyKeyboard),
    /// Takes away a keyboard the bot showed before.
    Remove,
}

impl Serialize for ReplyMarkup {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Keyboard(keyboard) => keyboard.serialize(serializer),
            Self::Remove => {
                // Telegram's `ReplyKeyboardRemove`: the field is required and only `true` is valid.
                let mut remove = serializer.serialize_struct("ReplyKeyboardRemove", 1)?;
                remove.serialize_field("remove_keyboard", &true)?;
                remove.end()
            }
        }
    }
}

/// Rows of buttons in place of the user's keyboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReplyKeyboard {
    /// The rows, top to bottom.
    pub keyboard: Vec<Vec<KeyboardButton>>,
    /// Fit the keyboard's height to its buttons.
    pub resize_keyboard: bool,
    /// Hide the keyboard once a button is used.
    pub one_time_keyboard: bool,
}

/// A keyboard button that opens a Mini App.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyboardButton {
    /// The label.
    pub text: String,
    /// The Mini App it opens.
    pub web_app: WebAppInfo,
}

/// A Mini App, by its HTTPS URL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WebAppInfo {
    /// The page Telegram opens.
    pub url: String,
}

/// The chat a message was sent in.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Chat {
    /// Whether the chat is a private chat with the bot, a group or a channel.
    #[serde(rename = "type")]
    pub kind: ChatKind,
}

/// The type of a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChatKind {
    /// A private chat between one user and the bot.
    Private,
    /// A basic group.
    Group,
    /// A supergroup.
    Supergroup,
    /// A channel.
    Channel,
    /// A chat type newer than this build.
    #[serde(other)]
    Other,
}

/// A Telegram user or bot.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct User {
    /// The user id.
    pub id: UserId,
    /// Whether this is a bot.
    pub is_bot: bool,
    /// The first name.
    pub first_name: String,
    /// The last name.
    pub last_name: Option<String>,
    /// The username, without the `@`.
    pub username: Option<String>,
}

impl User {
    /// The name to show the user when asking who this is: full name and username.
    #[must_use]
    pub fn display_name(&self) -> String {
        let mut name = self.first_name.clone();
        if let Some(last) = &self.last_name {
            name.push(' ');
            name.push_str(last);
        }
        if let Some(username) = &self.username {
            name.push_str(" (@");
            name.push_str(username);
            name.push(')');
        }
        name
    }
}

/// The bot's connection to a user's Telegram Business account.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct BusinessConnection {
    /// The connection id, passed to the methods that act on the account.
    pub id: String,
    /// The user who connected the bot.
    pub user: User,
    /// What the bot may do on the account; absent when it may do nothing.
    pub rights: Option<BusinessBotRights>,
    /// False once the user disconnects the bot.
    pub is_enabled: bool,
}

/// The rights of a business bot that the app reads: the bio, the four message rights and
/// the three that move Stars or gifts.
// Telegram omits a right the bot does not hold instead of sending `false`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct BusinessBotRights {
    /// May send and edit messages in chats with an incoming message in the last 24 hours.
    pub can_reply: bool,
    /// May mark incoming messages as read.
    pub can_read_messages: bool,
    /// May delete the messages it sent.
    pub can_delete_sent_messages: bool,
    /// May delete any message in the chats it manages.
    pub can_delete_all_messages: bool,
    /// May change the account's bio.
    pub can_edit_bio: bool,
    /// May send the account's Stars away.
    pub can_transfer_stars: bool,
    /// May give the account's gifts away and pay Stars to upgrade them.
    pub can_transfer_and_upgrade_gifts: bool,
    /// May turn the account's gifts into Stars, which cannot be undone.
    pub can_convert_gifts_to_stars: bool,
}

impl BusinessBotRights {
    /// Whether the bot may act in the account's chats: reply, mark read or delete.
    #[must_use]
    pub fn reach_chats(&self) -> bool {
        self.can_reply
            || self.can_read_messages
            || self.can_delete_sent_messages
            || self.can_delete_all_messages
    }

    /// Whether the bot may spend the account's Stars or give away or convert its gifts.
    #[must_use]
    pub fn move_stars_or_gifts(&self) -> bool {
        self.can_transfer_stars
            || self.can_transfer_and_upgrade_gifts
            || self.can_convert_gifts_to_stars
    }
}

/// The parts of a `getChat` answer the app reads: the user's own bio and emoji status.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ChatFullInfo {
    /// The bio; absent when empty.
    pub bio: Option<String>,
    /// The custom emoji of the emoji status; absent when no status is set.
    pub emoji_status_custom_emoji_id: Option<CustomEmojiId>,
    /// When the emoji status expires, in Unix seconds; absent when it does not.
    pub emoji_status_expiration_date: Option<i64>,
}

impl ChatFullInfo {
    /// The emoji status, if one is set.
    #[must_use]
    pub fn emoji_status(&self) -> Option<EmojiStatus> {
        self.emoji_status_custom_emoji_id
            .as_ref()
            .map(|id| EmojiStatus {
                custom_emoji_id: id.clone(),
                expires_at: self.emoji_status_expiration_date,
            })
    }
}

/// A sticker, as `getCustomEmojiStickers` gives one.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Sticker {
    /// The sticker's own file: WebP, or TGS when animated, or WebM when a video.
    pub file_id: String,
    /// The sticker is a TGS animation.
    pub is_animated: bool,
    /// The sticker is a WebM video.
    pub is_video: bool,
    /// A still picture of it, which an animated or a video sticker may have.
    pub thumbnail: Option<PhotoSize>,
    /// The custom emoji it is.
    pub custom_emoji_id: Option<CustomEmojiId>,
}

impl Sticker {
    /// Whether it is an animation or a video rather than a still picture.
    #[must_use]
    pub fn moves(&self) -> bool {
        self.is_animated || self.is_video
    }

    /// The file to show it with as a still picture: its own when static, else its thumbnail.
    #[must_use]
    pub fn picture(&self) -> Option<&str> {
        if self.moves() {
            self.thumbnail
                .as_ref()
                .map(|thumbnail| thumbnail.file_id.as_str())
        } else {
            Some(&self.file_id)
        }
    }
}

/// One size of a picture.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PhotoSize {
    /// The file to download it with.
    pub file_id: String,
}

/// A file ready to download, as `getFile` gives it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct File {
    /// Where it downloads from; absent when Telegram cannot serve it.
    pub file_path: Option<String>,
}

/// A sticker set: a pack of stickers or of custom emoji.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StickerSet {
    /// The pack's name as its owner titled it.
    pub title: String,
    /// What the pack holds.
    pub sticker_type: StickerType,
    /// The pack's stickers, in its order.
    pub stickers: Vec<Sticker>,
}

/// What a sticker set holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StickerType {
    /// Custom emoji.
    CustomEmoji,
    /// Stickers, masks, or a kind added later.
    #[serde(other)]
    Other,
}

/// The id of a custom emoji: a positive 64-bit number, written in decimal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CustomEmojiId(String);

/// Text that is not a custom emoji id.
#[derive(Debug, thiserror::Error)]
#[error("a custom emoji id is a positive number, such as 5368324170671202286")]
pub struct InvalidCustomEmojiId;

impl CustomEmojiId {
    /// Parses an id, ignoring the whitespace around it that a paste often brings, and writes it
    /// without leading zeros, as Telegram does: ids are compared as text.
    ///
    /// # Errors
    ///
    /// [`InvalidCustomEmojiId`] if the text is not a positive decimal number that fits 64 bits.
    pub fn parse(text: &str) -> Result<Self, InvalidCustomEmojiId> {
        let id = text.trim();
        // Telegram reads a malformed id as 0 and clears the status, answering success.
        let number = id
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| id.parse::<i64>().ok())
            .flatten()
            .filter(|&n| n > 0);
        number
            .map(|n| Self(n.to_string()))
            .ok_or(InvalidCustomEmojiId)
    }

    /// The id as Telegram takes it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for CustomEmojiId {
    type Error = InvalidCustomEmojiId;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text)
    }
}

impl From<CustomEmojiId> for String {
    fn from(id: CustomEmojiId) -> Self {
        id.0
    }
}

/// An emoji status: a custom emoji next to the user's name, optionally until a set time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmojiStatus {
    /// The custom emoji id.
    pub custom_emoji_id: CustomEmojiId,
    /// When the status expires, in Unix seconds; `None` keeps it until changed.
    pub expires_at: Option<i64>,
}

//region Unit Tests
#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests fail loudly on a bad fixture"
)]
mod tests {
    use super::*;

    fn parse<T: serde::de::DeserializeOwned>(json: &str) -> T {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn private_start_message_parses() {
        let update: Update = parse(
            r#"{"update_id":10,"message":{"message_id":1,"date":1700000000,
                "from":{"id":42,"is_bot":false,"first_name":"Ada","last_name":"L","username":"ada","language_code":"en"},
                "chat":{"id":42,"type":"private","first_name":"Ada"},
                "text":"/start","entities":[{"offset":0,"length":6,"type":"bot_command"}]}}"#,
        );
        let message = update.message.unwrap();
        assert_eq!(update.update_id, 10);
        assert_eq!(message.chat.kind, ChatKind::Private);
        assert_eq!(message.text.as_deref(), Some("/start"));
        assert_eq!(message.from.unwrap().display_name(), "Ada L (@ada)");
        assert_eq!(update.business_connection, None);
    }

    #[test]
    fn mini_app_answer_parses() {
        let message: Message = parse(
            r#"{"message_id":2,"date":1700000000,
                "from":{"id":42,"is_bot":false,"first_name":"Ada"},
                "chat":{"id":42,"type":"private","first_name":"Ada"},
                "web_app_data":{"data":"emoji-status-access:allowed","button_text":"Allow emoji status"}}"#,
        );
        assert_eq!(message.text, None);
        assert_eq!(
            message.web_app_data,
            Some(WebAppData {
                data: "emoji-status-access:allowed".to_owned()
            })
        );
    }

    #[test]
    fn keyboards_serialize_as_the_bot_api_reads_them() {
        let keyboard = ReplyMarkup::Keyboard(ReplyKeyboard {
            keyboard: vec![vec![KeyboardButton {
                text: "Allow".to_owned(),
                web_app: WebAppInfo {
                    url: "https://example.com/".to_owned(),
                },
            }]],
            resize_keyboard: true,
            one_time_keyboard: true,
        });
        assert_eq!(
            serde_json::to_string(&keyboard).unwrap(),
            r#"{"keyboard":[[{"text":"Allow","web_app":{"url":"https://example.com/"}}]],"resize_keyboard":true,"one_time_keyboard":true}"#
        );
        assert_eq!(
            serde_json::to_string(&ReplyMarkup::Remove).unwrap(),
            r#"{"remove_keyboard":true}"#
        );
    }

    #[test]
    fn unknown_chat_type_parses_as_other() {
        let chat: Chat = parse(r#"{"id":1,"type":"something_new"}"#);
        assert_eq!(chat.kind, ChatKind::Other);
    }

    #[test]
    fn business_connection_with_bio_right_parses() {
        let update: Update = parse(
            r#"{"update_id":11,"business_connection":{"id":"conn-1",
                "user":{"id":42,"is_bot":false,"first_name":"Ada"},"user_chat_id":42,"date":1700000000,
                "rights":{"can_edit_bio":true,"can_read_messages":true},"is_enabled":true}}"#,
        );
        let connection = update.business_connection.unwrap();
        assert_eq!(connection.id, "conn-1");
        assert_eq!(connection.user.id, UserId(42));
        assert!(connection.is_enabled);
        assert_eq!(
            connection.rights,
            Some(BusinessBotRights {
                can_edit_bio: true,
                can_read_messages: true,
                ..BusinessBotRights::default()
            })
        );
    }

    #[test]
    fn the_rights_read_parse_among_the_others() {
        let rights: BusinessBotRights = parse(
            r#"{"can_reply":true,"can_read_messages":true,"can_delete_sent_messages":true,
                "can_delete_all_messages":true,"can_edit_name":true,"can_edit_bio":true,
                "can_edit_profile_photo":true,"can_edit_username":true,
                "can_change_gift_settings":true,"can_view_gifts_and_stars":true,
                "can_convert_gifts_to_stars":true,"can_transfer_and_upgrade_gifts":true,
                "can_transfer_stars":true,"can_manage_stories":true}"#,
        );
        assert!(rights.reach_chats());
        assert!(rights.can_edit_bio && rights.move_stars_or_gifts());
        assert!(
            rights.can_transfer_stars
                && rights.can_transfer_and_upgrade_gifts
                && rights.can_convert_gifts_to_stars
        );
    }

    #[test]
    fn each_stars_or_gifts_right_moves_them() {
        let stars = BusinessBotRights {
            can_transfer_stars: true,
            ..BusinessBotRights::default()
        };
        let gifts = BusinessBotRights {
            can_transfer_and_upgrade_gifts: true,
            ..BusinessBotRights::default()
        };
        let conversion = BusinessBotRights {
            can_convert_gifts_to_stars: true,
            ..BusinessBotRights::default()
        };
        assert!(stars.move_stars_or_gifts() && gifts.move_stars_or_gifts());
        assert!(conversion.move_stars_or_gifts());
        assert!(!BusinessBotRights::default().move_stars_or_gifts());
    }

    #[test]
    fn each_message_right_reaches_chats() {
        let only = [
            BusinessBotRights {
                can_reply: true,
                ..BusinessBotRights::default()
            },
            BusinessBotRights {
                can_read_messages: true,
                ..BusinessBotRights::default()
            },
            BusinessBotRights {
                can_delete_sent_messages: true,
                ..BusinessBotRights::default()
            },
            BusinessBotRights {
                can_delete_all_messages: true,
                ..BusinessBotRights::default()
            },
        ];
        assert!(only.iter().all(BusinessBotRights::reach_chats));
        let bio_only = BusinessBotRights {
            can_edit_bio: true,
            ..BusinessBotRights::default()
        };
        assert!(!bio_only.reach_chats());
    }

    #[test]
    fn omitted_bio_right_parses_as_false() {
        let connection: BusinessConnection = parse(
            r#"{"id":"c","user":{"id":1,"is_bot":false,"first_name":"A"},"user_chat_id":1,"date":0,
                "rights":{"can_reply":true},"is_enabled":true}"#,
        );
        assert_eq!(
            connection.rights,
            Some(BusinessBotRights {
                can_reply: true,
                ..BusinessBotRights::default()
            })
        );
    }

    #[test]
    fn chat_full_info_yields_emoji_status() {
        let info: ChatFullInfo = parse(
            r#"{"id":42,"type":"private","bio":"hi","accent_color_id":1,"max_reaction_count":11,
                "emoji_status_custom_emoji_id":"5368324170671202286","emoji_status_expiration_date":1700000600}"#,
        );
        assert_eq!(info.bio.as_deref(), Some("hi"));
        assert_eq!(
            info.emoji_status(),
            Some(EmojiStatus {
                custom_emoji_id: CustomEmojiId::parse("5368324170671202286").unwrap(),
                expires_at: Some(1_700_000_600),
            })
        );
    }

    #[test]
    fn custom_emoji_id_is_a_positive_number() {
        assert_eq!(
            CustomEmojiId::parse(" 5368324170671202286\n")
                .unwrap()
                .as_str(),
            "5368324170671202286"
        );
        for text in [
            "",
            "0",
            "00",
            "-5",
            "+5",
            "🎧",
            "12a",
            "99999999999999999999",
        ] {
            assert!(CustomEmojiId::parse(text).is_err(), "accepted {text:?}");
        }
    }

    #[test]
    fn custom_emoji_id_loses_its_leading_zeros() {
        assert_eq!(
            CustomEmojiId::parse("0123").unwrap(),
            CustomEmojiId::parse("123").unwrap()
        );
        assert_eq!(CustomEmojiId::parse("0123").unwrap().as_str(), "123");
    }

    #[test]
    fn malformed_custom_emoji_id_is_refused_when_read() {
        let result =
            serde_json::from_str::<EmojiStatus>(r#"{"custom_emoji_id":"🎧","expires_at":null}"#);
        assert!(result.is_err());
    }

    #[test]
    fn chat_full_info_without_status_or_bio() {
        let info: ChatFullInfo = parse(r#"{"id":42,"type":"private"}"#);
        assert_eq!(info.bio, None);
        assert_eq!(info.emoji_status(), None);
    }
}
//endregion
