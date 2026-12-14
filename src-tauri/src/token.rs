//! The bot token: its shape, and its place in the Windows Credential Manager.

use std::fmt;

use crate::telegram::UserId;

/// A bot token as BotFather issues it: `<bot id>:<secret>`.
///
/// Never logged or shown: `Debug` prints a placeholder and there is no `Display`.
#[derive(Clone, PartialEq, Eq)]
pub struct BotToken {
    text: String,
    bot: UserId,
}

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
        let bot = id
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| id.parse::<i64>().ok())
            .flatten()
            .filter(|&n| n > 0)
            .ok_or(TokenError::Malformed)?;
        let well_formed = !secret.is_empty()
            && secret
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if well_formed {
            Ok(Self {
                text: token.to_owned(),
                bot: UserId(bot),
            })
        } else {
            Err(TokenError::Malformed)
        }
    }

    /// The bot the token belongs to: the number before the colon.
    #[must_use]
    pub fn bot(&self) -> UserId {
        self.bot
    }

    pub(crate) fn expose(&self) -> &str {
        &self.text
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

    /// What a Credential Manager read means for the token.
    pub(super) fn stored(
        read: Result<String, keyring_core::Error>,
    ) -> Result<Option<BotToken>, TokenError> {
        match read {
            Ok(text) => BotToken::parse(&text)
                .map(Some)
                .map_err(|_| TokenError::StoredMalformed),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            // These errors carry the stored bytes, which may be the token itself.
            Err(keyring_core::Error::BadEncoding(_) | keyring_core::Error::BadDataFormat(..)) => {
                Err(TokenError::StoredMalformed)
            }
            Err(error) => Err(error.into()),
        }
    }

    impl BotToken {
        /// Reads the token from the Windows Credential Manager; `None` if none is stored.
        ///
        /// # Errors
        ///
        /// [`TokenError::Keyring`] if the Credential Manager fails, or
        /// [`TokenError::StoredMalformed`] if what it holds is not a bot token.
        pub fn load() -> Result<Option<Self>, TokenError> {
            stored(entry()?.get_password())
        }

        /// Stores the token in the Windows Credential Manager, replacing any stored before.
        ///
        /// # Errors
        ///
        /// [`TokenError::Keyring`] if the Credential Manager fails.
        pub fn store(&self) -> Result<(), TokenError> {
            Ok(entry()?.set_password(&self.text)?)
        }

        /// Deletes the stored token from the Windows Credential Manager; none stored is fine.
        ///
        /// # Errors
        ///
        /// [`TokenError::Keyring`] if the Credential Manager fails.
        pub fn delete() -> Result<(), TokenError> {
            match entry()?.delete_credential() {
                Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
                Err(error) => Err(error.into()),
            }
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
        assert_eq!(token.bot(), UserId(123_456));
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
            "0:secret",
            "99999999999999999999:secret",
        ] {
            assert!(
                matches!(BotToken::parse(text), Err(TokenError::Malformed)),
                "accepted {text:?}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn undecodable_stored_token_does_not_carry_its_bytes() {
        let bytes = b"123456:SECRET".to_vec();
        let error = keyring::stored(Err(keyring_core::Error::BadEncoding(bytes))).unwrap_err();
        assert!(matches!(error, TokenError::StoredMalformed), "{error:?}");
        assert!(!format!("{error:?}").contains("83, 69, 67"), "{error:?}");
    }

    #[cfg(windows)]
    #[test]
    fn stored_token_reads() {
        assert!(matches!(
            keyring::stored(Err(keyring_core::Error::NoEntry)),
            Ok(None)
        ));
        assert!(matches!(
            keyring::stored(Ok("1:abc".to_owned())),
            Ok(Some(_))
        ));
        assert!(matches!(
            keyring::stored(Ok("garbage".to_owned())),
            Err(TokenError::StoredMalformed)
        ));
    }

    #[test]
    fn debug_hides_the_token() {
        let token = BotToken::parse("123456:SECRET").unwrap();
        assert!(!format!("{token:?}").contains("SECRET"));
    }
}
//endregion
