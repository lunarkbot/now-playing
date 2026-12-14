//! The Telegram Bot API, through the user's own bot.

mod client;
mod types;

#[cfg(test)]
pub(crate) use client::fake_api;
pub use client::{Bot, TelegramError};
pub use types::{
    BusinessBotRights, BusinessConnection, Chat, ChatFullInfo, ChatKind, CustomEmojiId,
    EmojiStatus, File, InvalidCustomEmojiId, KeyboardButton, Message, MessageEntity, PhotoSize,
    ReplyKeyboard, ReplyMarkup, Sticker, StickerSet, StickerType, Update, User, UserId, WebAppData,
    WebAppInfo,
};
