//! Why the app is in error, as the flyout explains it.

use serde::Serialize;

use crate::profile::ProfileError;
use crate::telegram::TelegramError;

/// What went wrong. Ordered by weight: when several hold, the first one is shown, since
/// fixing it is the user's first step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    /// The app could not read or save its own data, or reach the media controls.
    Internal,
    /// Telegram rejected the bot token.
    TokenRejected,
    /// Telegram cannot be reached. Ahead of the Business link: what the app knows of that
    /// link comes from Telegram, and cannot change while it is out of reach.
    Offline,
    /// The bot is not connected, or switched off, in Telegram Business.
    BusinessDisconnected,
    /// The Business connection does not let the bot edit the bio.
    NoBioRight,
    /// Telegram refused a call.
    Refused,
}

/// The Bot API's error code for a token it does not accept.
const UNAUTHORIZED: i32 = 401;

impl Problem {
    /// The problem a failed Bot API call points at.
    #[must_use]
    pub fn of_telegram(error: &TelegramError) -> Self {
        match error {
            TelegramError::Client(_) => Self::Internal,
            // A body that is not the Bot API's comes from something in between, such as a
            // captive portal: Telegram itself is out of reach.
            TelegramError::Transport(_) | TelegramError::Malformed(_) => Self::Offline,
            TelegramError::Api { code, .. } if *code == UNAUTHORIZED => Self::TokenRejected,
            TelegramError::Api { .. } | TelegramError::TooLarge => Self::Refused,
        }
    }

    /// The problem a failed profile change points at.
    #[must_use]
    pub fn of_profile(error: &ProfileError) -> Self {
        match error {
            ProfileError::NoOwner
            | ProfileError::NoBusinessLink
            | ProfileError::BusinessLinkDisabled => Self::BusinessDisconnected,
            ProfileError::NoBioRight => Self::NoBioRight,
            ProfileError::BioTooLong(_) => Self::Refused,
            ProfileError::Telegram(error) => Self::of_telegram(error),
            ProfileError::State(_) => Self::Internal,
        }
    }
}

//region Unit Tests
#[cfg(test)]
mod tests {
    use super::*;

    fn refusal(code: i32) -> TelegramError {
        TelegramError::Api {
            method: "getUpdates",
            code,
            description: "refused".to_owned(),
            retry_after: None,
        }
    }

    #[test]
    fn unauthorized_is_a_rejected_token() {
        assert_eq!(Problem::of_telegram(&refusal(401)), Problem::TokenRejected);
    }

    #[test]
    fn other_refusals_are_refused() {
        for code in [400, 403, 409, 429] {
            assert_eq!(
                Problem::of_telegram(&refusal(code)),
                Problem::Refused,
                "{code}"
            );
        }
    }

    #[test]
    fn unreadable_answer_means_telegram_is_out_of_reach() {
        let malformed = serde_json::from_str::<u8>("<html>").err();
        assert_eq!(
            malformed.map(|error| Problem::of_telegram(&TelegramError::Malformed(error))),
            Some(Problem::Offline)
        );
    }

    #[test]
    fn business_link_problems_map_to_what_the_user_fixes() {
        for error in [
            ProfileError::NoOwner,
            ProfileError::NoBusinessLink,
            ProfileError::BusinessLinkDisabled,
        ] {
            assert_eq!(Problem::of_profile(&error), Problem::BusinessDisconnected);
        }
        assert_eq!(
            Problem::of_profile(&ProfileError::NoBioRight),
            Problem::NoBioRight
        );
    }

    #[test]
    fn telegram_failure_of_a_profile_change_keeps_its_cause() {
        let error = ProfileError::Telegram(refusal(401));
        assert_eq!(Problem::of_profile(&error), Problem::TokenRejected);
    }

    #[test]
    fn being_offline_outweighs_a_business_link_it_keeps_from_updating() {
        let shown = [Problem::BusinessDisconnected, Problem::Offline]
            .into_iter()
            .min();
        assert_eq!(shown, Some(Problem::Offline));
    }

    #[test]
    fn the_weightiest_problem_comes_first() {
        let shown = [
            Problem::Offline,
            Problem::NoBioRight,
            Problem::TokenRejected,
        ]
        .into_iter()
        .min();
        assert_eq!(shown, Some(Problem::TokenRejected));
    }
}
//endregion
