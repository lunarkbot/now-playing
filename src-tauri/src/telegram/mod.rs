//! The Telegram Bot API, through the user's own bot.

mod client;
mod types;

pub use client::{Bot, TelegramError};
pub use types::{
    BusinessBotRights, BusinessConnection, Chat, ChatFullInfo, ChatKind, EmojiStatus, Message,
    Update, User, UserId,
};
