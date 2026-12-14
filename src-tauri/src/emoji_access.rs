//! Asking the owner for emoji status access through the Mini App.
//!
//! The bot sends the owner a keyboard button that opens the Mini App. Once the owner allows
//! access there, the Mini App sends [`GRANTED`] back, which arrives as a message from the
//! owner (see [`crate::updates`]). Telegram offers no way to read whether access was granted.

use crate::telegram::{
    Bot, KeyboardButton, ReplyKeyboard, ReplyMarkup, TelegramError, UserId, WebAppInfo,
};

/// The Mini App, on GitHub Pages.
pub const MINI_APP_URL: &str = "https://lunarkbot.github.io/now-playing/";

/// What the Mini App sends once the owner allowed access.
// `ACCESS_GRANTED` in `mini-app/src/access.ts` must match: a test in tools/invariants holds
// them together.
pub const GRANTED: &str = "emoji-status-access:allowed";

const BUTTON: &str = "Allow emoji status";

const REQUEST: &str = "Tap “Allow emoji status” below to let Now Playing Status set your \
                       emoji status while music plays.";

const ACKNOWLEDGEMENT: &str = "Emoji status access granted. Now Playing Status takes it from here.";

/// Sends the owner the button that opens the Mini App.
///
/// # Errors
///
/// A [`TelegramError`] if the message cannot be sent, such as when the owner blocked the bot.
pub async fn request(bot: &Bot, owner: UserId) -> Result<(), TelegramError> {
    let keyboard = ReplyMarkup::Keyboard(ReplyKeyboard {
        keyboard: vec![vec![KeyboardButton {
            text: BUTTON.to_owned(),
            web_app: WebAppInfo {
                url: MINI_APP_URL.to_owned(),
            },
        }]],
        resize_keyboard: true,
        one_time_keyboard: true,
    });
    bot.send_message(owner, REQUEST, Some(&keyboard)).await
}

/// Thanks the owner for the grant and takes the button away.
///
/// # Errors
///
/// A [`TelegramError`] if the message cannot be sent.
pub async fn acknowledge(bot: &Bot, owner: UserId) -> Result<(), TelegramError> {
    bot.send_message(owner, ACKNOWLEDGEMENT, Some(&ReplyMarkup::Remove))
        .await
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

    const SENT: &str =
        r#"{"ok":true,"result":{"message_id":3,"date":0,"chat":{"id":42,"type":"private"}}}"#;

    #[tokio::test]
    async fn request_sends_the_owner_a_button_that_opens_the_mini_app() {
        let api = fake_api::serve(&[("sendMessage", SENT)]);
        request(&api.bot, UserId(42)).await.unwrap();
        let expected = format!(
            r#"{{"chat_id":42,"text":"{REQUEST}","reply_markup":{{"keyboard":[[{{"text":"{BUTTON}","web_app":{{"url":"{MINI_APP_URL}"}}}}]],"resize_keyboard":true,"one_time_keyboard":true}}}}"#
        );
        assert_eq!(api.calls(), [("sendMessage".to_owned(), expected)]);
    }

    #[tokio::test]
    async fn acknowledgement_takes_the_button_away() {
        let api = fake_api::serve(&[("sendMessage", SENT)]);
        acknowledge(&api.bot, UserId(42)).await.unwrap();
        let expected = format!(
            r#"{{"chat_id":42,"text":"{ACKNOWLEDGEMENT}","reply_markup":{{"remove_keyboard":true}}}}"#
        );
        assert_eq!(api.calls(), [("sendMessage".to_owned(), expected)]);
    }
}
//endregion
