//! The setup wizard's checks: the bot a token belongs to.

use serde::Serialize;

use crate::problem::Problem;
use crate::telegram::{Bot, TelegramError, User};
use crate::token::TokenError;

/// The bot a token belongs to, as the wizard shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BotProfile {
    /// The bot's name.
    pub name: String,
    /// The bot's username, without the `@`; every bot has one, but the Bot API marks it
    /// optional.
    pub username: Option<String>,
}

impl From<User> for BotProfile {
    fn from(user: User) -> Self {
        Self {
            name: user.first_name,
            username: user.username,
        }
    }
}

/// Why a token was not taken. Sent to the wizard as a camelCase string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
pub enum TokenCheckError {
    /// The text is not shaped like a bot token.
    #[error("this is not a bot token")]
    NotAToken,
    /// Telegram does not accept the token.
    #[error("Telegram rejected the token")]
    Rejected,
    /// Telegram cannot be reached.
    #[error("Telegram cannot be reached")]
    Offline,
    /// Telegram refused the check for another reason, such as too many attempts.
    #[error("Telegram refused the check")]
    Refused,
    /// The app could not keep the token or call Telegram at all.
    #[error("the app could not keep the token")]
    Internal,
}

impl From<TokenError> for TokenCheckError {
    fn from(error: TokenError) -> Self {
        match error {
            TokenError::Malformed | TokenError::StoredMalformed => Self::NotAToken,
            #[cfg(windows)]
            TokenError::Keyring(_) => Self::Internal,
        }
    }
}

impl From<TelegramError> for TokenCheckError {
    fn from(error: TelegramError) -> Self {
        match Problem::of_telegram(&error) {
            Problem::TokenRejected => Self::Rejected,
            Problem::Offline => Self::Offline,
            Problem::Internal => Self::Internal,
            Problem::Refused | Problem::BusinessDisconnected | Problem::NoBioRight => Self::Refused,
        }
    }
}

/// Asks Telegram which bot `bot`'s token belongs to.
///
/// # Errors
///
/// A [`TokenCheckError`] saying why Telegram did not answer with the bot.
pub async fn profile(bot: &Bot) -> Result<BotProfile, TokenCheckError> {
    Ok(bot.get_me().await?.into())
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

    fn refusal(code: i32) -> TelegramError {
        TelegramError::Api {
            method: "getMe",
            code,
            description: "refused".to_owned(),
            retry_after: None,
        }
    }

    #[tokio::test]
    async fn found_bot_is_named_by_its_username() {
        let api = fake_api::serve(&[(
            "getMe",
            r#"{"ok":true,"result":{"id":1,"is_bot":true,"first_name":"Friend","username":"friend_np_bot","can_join_groups":true}}"#,
        )]);
        assert_eq!(
            profile(&api.bot).await.unwrap(),
            BotProfile {
                name: "Friend".to_owned(),
                username: Some("friend_np_bot".to_owned()),
            }
        );
        assert_eq!(api.methods(), ["getMe"]);
    }

    #[tokio::test]
    async fn unauthorized_token_is_rejected() {
        let api = fake_api::serve(&[(
            "getMe",
            r#"{"ok":false,"error_code":401,"description":"Unauthorized"}"#,
        )]);
        assert_eq!(
            profile(&api.bot).await.unwrap_err(),
            TokenCheckError::Rejected
        );
    }

    #[test]
    fn failures_map_to_what_the_wizard_says() {
        assert_eq!(
            TokenCheckError::from(TokenError::Malformed),
            TokenCheckError::NotAToken
        );
        assert_eq!(
            TokenCheckError::from(refusal(429)),
            TokenCheckError::Refused
        );
        let unreadable = serde_json::from_str::<bool>("<html>").unwrap_err();
        assert_eq!(
            TokenCheckError::from(TelegramError::Malformed(unreadable)),
            TokenCheckError::Offline
        );
    }

    #[test]
    fn serializes_in_the_shape_the_wizard_reads() {
        assert_eq!(
            serde_json::to_string(&TokenCheckError::NotAToken).unwrap(),
            r#""notAToken""#
        );
        let profile = BotProfile {
            name: "Friend".to_owned(),
            username: None,
        };
        assert_eq!(
            serde_json::to_string(&profile).unwrap(),
            r#"{"name":"Friend","username":null}"#
        );
    }
}
//endregion
