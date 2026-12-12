//! The bot token: its shape, and its place in the Windows Credential Manager.

use std::fmt;

/// A bot token as BotFather issues it: `<bot id>:<secret>`.
///
/// Never logged or shown: `Debug` prints a placeholder and there is no `Display`.
#[derive(Clone, PartialEq, Eq)]
pub struct BotToken(String);

/// A token that is not shaped like a bot token, or that the Credential Manager would not keep.
#[derive(Debug, thiserror::Error)]
pub enum TokenError {
    /// The text is not a bot token.
    #[error(
        "this is not a bot token: expected `<digits>:<letters, digits, - or _>`, as BotFather gives it"
    )]
    Malformed,
    /// The token stored in the Credential Manager is not a bot token.
    #[error("the token stored in Windows Credential Manager is not a bot token; enter it again")]
    StoredMalformed,
    /// The Credential Manager failed.
    #[cfg(windows)]
    #[error("Windows Credential Manager failed: {0}")]
    Keyring(#[from] keyring_core::Error),
}

impl BotToken {
    /// Parses a token, ignoring the whitespace around it that a paste often brings.
    ///
    /// # Errors
    ///
    /// [`TokenError::Malformed`] if the text is not shaped like a bot token.
    pub fn parse(text: &str) -> Result<Self, TokenError> {
        let token = text.trim();
        let (id, secret) = token.split_once(':').ok_or(TokenError::Malformed)?;
        // The token becomes part of the request path: anything outside this set could
        // redirect the request.
        let well_formed = !id.is_empty()
            && id.bytes().all(|b| b.is_ascii_digit())
            && !secret.is_empty()
            && secret
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if well_formed {
            Ok(Self(token.to_owned()))
        } else {
            Err(TokenError::Malformed)
        }
    }

    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for BotToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BotToken(<redacted>)")
    }
}

#[cfg(windows)]
mod keyring {
    use std::sync::Arc;

    use keyring_core::{CredentialStore, Entry};

    use super::{BotToken, TokenError};

    const SERVICE: &str = "dev.lunarkbot.now-playing";
    const ACCOUNT: &str = "bot-token";

    fn entry() -> Result<Entry, TokenError> {
        let store: Arc<CredentialStore> = windows_native_keyring_store::Store::new()?;
        Ok(Entry::new_in_store(&store, SERVICE, ACCOUNT)?)
    }

    impl BotToken {
        /// Reads the token from the Windows Credential Manager; `None` if none is stored.
        ///
        /// # Errors
        ///
        /// [`TokenError::Keyring`] if the Credential Manager fails, or
        /// [`TokenError::StoredMalformed`] if what it holds is not a bot token.
        pub fn load() -> Result<Option<Self>, TokenError> {
            match entry()?.get_password() {
                Ok(text) => Self::parse(&text)
                    .map(Some)
                    .map_err(|_| TokenError::StoredMalformed),
                Err(keyring_core::Error::NoEntry) => Ok(None),
                Err(error) => Err(error.into()),
            }
        }

        /// Stores the token in the Windows Credential Manager, replacing any stored before.
        ///
        /// # Errors
        ///
        /// [`TokenError::Keyring`] if the Credential Manager fails.
        pub fn store(&self) -> Result<(), TokenError> {
            Ok(entry()?.set_password(&self.0)?)
        }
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
    fn parses_a_token_and_trims_the_paste() {
        let token = BotToken::parse("  123456:AAH-x_9Z\r\n").unwrap();
        assert_eq!(token.expose(), "123456:AAH-x_9Z");
    }

    #[test]
    fn rejects_text_that_is_not_a_token() {
        for text in [
            "",
            "123456",
            ":secret",
            "123456:",
            "12a456:secret",
            "123456:sec/ret",
            "123456:sec?ret",
            "123456:sec ret",
            "123456:se:cret",
        ] {
            assert!(
                matches!(BotToken::parse(text), Err(TokenError::Malformed)),
                "accepted {text:?}"
            );
        }
    }

    #[test]
    fn debug_hides_the_token() {
        let token = BotToken::parse("123456:SECRET").unwrap();
        assert!(!format!("{token:?}").contains("SECRET"));
    }
}
//endregion
