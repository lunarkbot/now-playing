//! The Bot API client: the methods the app calls, over HTTPS to `api.telegram.org`.

use std::time::Duration;

use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Serialize};

use super::types::{
    BusinessConnection, ChatFullInfo, EmojiStatus, ReplyMarkup, Update, User, UserId,
};
use crate::token::BotToken;

const API_ORIGIN: &str = "https://api.telegram.org";

/// How long a call other than a long poll may take.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

/// Extra time a long poll gets past the poll timeout Telegram is asked to hold the request for.
const LONG_POLL_GRACE: Duration = Duration::from_secs(10);

/// The update types the app asks for; Telegram remembers the list between calls.
const ALLOWED_UPDATES: [&str; 2] = ["message", "business_connection"];

/// A failed Bot API call.
#[derive(Debug, thiserror::Error)]
pub enum TelegramError {
    /// The HTTP client could not be set up.
    #[error("could not set up the HTTP client: {0}")]
    Client(reqwest::Error),
    /// The request did not reach Telegram or no answer came back.
    #[error("could not reach the Telegram Bot API: {0}")]
    Transport(reqwest::Error),
    /// Telegram answered with something that is not a Bot API response.
    #[error("the Telegram Bot API sent an answer that could not be read: {0}")]
    Malformed(serde_json::Error),
    /// Telegram refused the call.
    #[error("Telegram refused `{method}`: {description} (error {code})")]
    Api {
        /// The Bot API method that was called.
        method: &'static str,
        /// The error code, close to an HTTP status: 401 for a revoked token, 429 when rate limited.
        code: i32,
        /// Telegram's explanation.
        description: String,
        /// Seconds to wait before retrying, when rate limited.
        retry_after: Option<u64>,
    },
}

impl TelegramError {
    // The request URL contains the bot token, and reqwest puts the URL into its errors.
    fn transport(error: reqwest::Error) -> Self {
        Self::Transport(error.without_url())
    }
}

/// A client for the user's own bot.
pub struct Bot {
    http: reqwest::Client,
    /// `https://api.telegram.org/bot<token>`: a secret, never logged or shown.
    base: String,
}

impl Bot {
    /// Creates a client that calls the Bot API as the bot the token belongs to.
    ///
    /// # Errors
    ///
    /// [`TelegramError::Client`] if the HTTP client cannot be set up, such as when the
    /// system TLS backend fails to load.
    pub fn new(token: &BotToken) -> Result<Self, TelegramError> {
        Self::with_base(format!("{API_ORIGIN}/bot{}", token.expose()))
    }

    fn with_base(base: String) -> Result<Self, TelegramError> {
        // The token is in the URL: a followed redirect would carry it to another host in
        // the Referer header. The Bot API never redirects.
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .referer(false)
            .build()
            .map_err(TelegramError::Client)?;
        Ok(Self { http, base })
    }

    /// Fetches the updates after `offset`, waiting up to `timeout` for one to arrive.
    ///
    /// # Errors
    ///
    /// A [`TelegramError`] if the call fails; a 409 [`TelegramError::Api`] means another
    /// instance is polling the same bot.
    pub async fn get_updates(
        &self,
        offset: Option<i64>,
        timeout: Duration,
    ) -> Result<Vec<Update>, TelegramError> {
        #[derive(Serialize)]
        struct Params {
            #[serde(skip_serializing_if = "Option::is_none")]
            offset: Option<i64>,
            timeout: u64,
            allowed_updates: [&'static str; 2],
        }
        let params = Params {
            offset,
            timeout: timeout.as_secs(),
            allowed_updates: ALLOWED_UPDATES,
        };
        self.call("getUpdates", &params, timeout + LONG_POLL_GRACE)
            .await
    }

    /// The bot itself: what Telegram knows the token as.
    ///
    /// # Errors
    ///
    /// A [`TelegramError`] if the call fails; a 401 [`TelegramError::Api`] means Telegram
    /// does not accept the token.
    pub async fn get_me(&self) -> Result<User, TelegramError> {
        self.call("getMe", &serde_json::Map::new(), REQUEST_TIMEOUT)
            .await
    }

    /// Reads the user's profile: bio and emoji status.
    ///
    /// # Errors
    ///
    /// A [`TelegramError`] if the call fails, such as when the user never started the bot.
    pub async fn get_chat(&self, user: UserId) -> Result<ChatFullInfo, TelegramError> {
        #[derive(Serialize)]
        struct Params {
            chat_id: UserId,
        }
        self.call("getChat", &Params { chat_id: user }, REQUEST_TIMEOUT)
            .await
    }

    /// The bot's Business connection `connection_id`, with the rights it holds now.
    ///
    /// # Errors
    ///
    /// A [`TelegramError`] if the call fails.
    pub async fn get_business_connection(
        &self,
        connection_id: &str,
    ) -> Result<BusinessConnection, TelegramError> {
        #[derive(Serialize)]
        struct Params<'a> {
            business_connection_id: &'a str,
        }
        let params = Params {
            business_connection_id: connection_id,
        };
        self.call("getBusinessConnection", &params, REQUEST_TIMEOUT)
            .await
    }

    /// Sets the bio of the Business account, or clears it with `None`.
    ///
    /// # Errors
    ///
    /// A [`TelegramError`] if the call fails, such as when the connection lacks the right
    /// to edit the bio.
    pub async fn set_business_account_bio(
        &self,
        connection_id: &str,
        bio: Option<&str>,
    ) -> Result<(), TelegramError> {
        #[derive(Serialize)]
        struct Params<'a> {
            business_connection_id: &'a str,
            #[serde(skip_serializing_if = "Option::is_none")]
            bio: Option<&'a str>,
        }
        let params = Params {
            business_connection_id: connection_id,
            bio,
        };
        self.call::<_, bool>("setBusinessAccountBio", &params, REQUEST_TIMEOUT)
            .await
            .map(drop)
    }

    /// Sets the user's emoji status, or clears it with `None`.
    ///
    /// # Errors
    ///
    /// A [`TelegramError`] if the call fails, such as when the user has not granted the bot
    /// access to the emoji status.
    pub async fn set_user_emoji_status(
        &self,
        user: UserId,
        status: Option<&EmojiStatus>,
    ) -> Result<(), TelegramError> {
        #[derive(Serialize)]
        struct Params<'a> {
            user_id: UserId,
            emoji_status_custom_emoji_id: &'a str,
            #[serde(skip_serializing_if = "Option::is_none")]
            emoji_status_expiration_date: Option<i64>,
        }
        let params = Params {
            user_id: user,
            // Telegram takes an empty id, not a missing one, as clearing the status.
            emoji_status_custom_emoji_id: status.map_or("", |s| s.custom_emoji_id.as_str()),
            emoji_status_expiration_date: status.and_then(|s| s.expires_at),
        };
        self.call::<_, bool>("setUserEmojiStatus", &params, REQUEST_TIMEOUT)
            .await
            .map(drop)
    }

    /// Sends a text message to the user in the private chat with the bot, with a keyboard
    /// shown or taken away.
    ///
    /// # Errors
    ///
    /// A [`TelegramError`] if the call fails, such as when the user never started the bot or
    /// blocked it.
    pub async fn send_message(
        &self,
        user: UserId,
        text: &str,
        markup: &ReplyMarkup,
    ) -> Result<(), TelegramError> {
        #[derive(Serialize)]
        struct Params<'a> {
            chat_id: UserId,
            text: &'a str,
            reply_markup: &'a ReplyMarkup,
        }
        let params = Params {
            chat_id: user,
            text,
            reply_markup: markup,
        };
        self.call::<_, serde::de::IgnoredAny>("sendMessage", &params, REQUEST_TIMEOUT)
            .await
            .map(drop)
    }

    async fn call<P: Serialize, R: DeserializeOwned>(
        &self,
        method: &'static str,
        params: &P,
        timeout: Duration,
    ) -> Result<R, TelegramError> {
        let response = self
            .http
            .post(format!("{}/{method}", self.base))
            .json(params)
            .timeout(timeout)
            .send()
            .await
            .map_err(TelegramError::transport)?;
        // A refused call comes with a 4xx status and its reason in the body: read the
        // body whatever the status is.
        let body = response.bytes().await.map_err(TelegramError::transport)?;
        parse_response(method, &body)
    }
}

#[derive(Deserialize)]
struct Envelope<R> {
    ok: bool,
    result: Option<R>,
    error_code: Option<i32>,
    description: Option<String>,
    parameters: Option<ResponseParameters>,
}

#[derive(Deserialize)]
struct ResponseParameters {
    retry_after: Option<u64>,
}

fn parse_response<R: DeserializeOwned>(
    method: &'static str,
    body: &[u8],
) -> Result<R, TelegramError> {
    let envelope: Envelope<R> = serde_json::from_slice(body).map_err(TelegramError::Malformed)?;
    if envelope.ok {
        return envelope.result.ok_or_else(|| {
            TelegramError::Malformed(serde_json::Error::custom(
                "`ok` is true but `result` is missing",
            ))
        });
    }
    Err(TelegramError::Api {
        method,
        code: envelope.error_code.unwrap_or_default(),
        description: envelope
            .description
            .unwrap_or_else(|| "no description given".to_owned()),
        retry_after: envelope.parameters.and_then(|p| p.retry_after),
    })
}

//region Unit Tests
/// A Bot API stand-in on loopback, for tests of code that calls the bot.
#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "a broken test server fails the test loudly"
)]
pub(crate) mod fake_api {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use super::Bot;

    /// A served fake: the bot that calls it, and the calls it received.
    pub(crate) struct FakeApi {
        pub(crate) bot: Bot,
        calls: Arc<Mutex<Vec<(String, String)>>>,
    }

    impl FakeApi {
        /// The `(method, JSON body)` of every call so far, in order.
        pub(crate) fn calls(&self) -> Vec<(String, String)> {
            self.calls.lock().unwrap().clone()
        }

        /// The names of the methods called so far, in order.
        pub(crate) fn methods(&self) -> Vec<String> {
            self.calls().into_iter().map(|(method, _)| method).collect()
        }
    }

    /// Answers each listed method with its body; any other method is refused with 404.
    pub(crate) fn serve(answers: &[(&'static str, &'static str)]) -> FakeApi {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let answers = answers.to_vec();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&calls);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let method = line
                    .split(' ')
                    .nth(1)
                    .and_then(|path| path.rsplit('/').next())
                    .unwrap_or_default()
                    .to_owned();
                let mut length = 0;
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    if header.trim().is_empty() {
                        break;
                    }
                    if let Some((name, value)) = header.split_once(':')
                        && name.eq_ignore_ascii_case("content-length")
                    {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let answer = answers.iter().find(|(name, _)| *name == method).map_or(
                    r#"{"ok":false,"error_code":404,"description":"Not Found"}"#,
                    |(_, body)| body,
                );
                recorded
                    .lock()
                    .unwrap()
                    .push((method, String::from_utf8(body).unwrap()));
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                )
                .unwrap();
            }
        });
        let bot = Bot::with_base(format!("http://127.0.0.1:{port}/bot1:fake")).unwrap();
        FakeApi { bot, calls }
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests fail loudly on a bad fixture"
)]
mod tests {
    use super::*;

    #[test]
    fn successful_response_yields_result() {
        let result: bool =
            parse_response("setBusinessAccountBio", br#"{"ok":true,"result":true}"#).unwrap();
        assert!(result);
    }

    #[test]
    fn refusal_maps_to_api_error_with_retry_after() {
        let error = parse_response::<bool>(
            "getUpdates",
            br#"{"ok":false,"error_code":429,"description":"Too Many Requests: retry after 5","parameters":{"retry_after":5}}"#,
        )
        .unwrap_err();
        assert!(
            matches!(
                &error,
                TelegramError::Api {
                    method: "getUpdates",
                    code: 429,
                    description,
                    retry_after: Some(5),
                } if description == "Too Many Requests: retry after 5"
            ),
            "{error:?}"
        );
    }

    #[test]
    fn refusal_without_details_still_maps_to_api_error() {
        let error = parse_response::<bool>("getChat", br#"{"ok":false}"#).unwrap_err();
        assert!(matches!(
            error,
            TelegramError::Api {
                code: 0,
                retry_after: None,
                ..
            }
        ));
    }

    #[test]
    fn ok_without_result_is_malformed() {
        let error = parse_response::<bool>("getChat", br#"{"ok":true}"#).unwrap_err();
        assert!(matches!(error, TelegramError::Malformed(_)));
    }

    #[test]
    fn result_of_the_wrong_shape_is_malformed() {
        let error = parse_response::<Vec<Update>>("getUpdates", br#"{"ok":true,"result":{"x":1}}"#)
            .unwrap_err();
        assert!(matches!(error, TelegramError::Malformed(_)));
    }

    #[test]
    fn non_json_body_is_malformed() {
        let error = parse_response::<bool>("getChat", b"<html>Bad Gateway</html>").unwrap_err();
        assert!(matches!(error, TelegramError::Malformed(_)));
    }

    #[tokio::test]
    async fn redirect_is_not_followed() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let elsewhere = TcpListener::bind("127.0.0.1:0").unwrap();
        elsewhere.set_nonblocking(true).unwrap();
        let target = elsewhere.local_addr().unwrap().port();
        let api = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = api.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = api.accept().unwrap();
            let mut request = [0; 4096];
            let _ = stream.read(&mut request).unwrap();
            write!(
                stream,
                "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:{target}/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
        });

        let bot = Bot::with_base(format!("http://127.0.0.1:{port}/bot1:SECRET")).unwrap();
        let error = bot.get_chat(UserId(1)).await.unwrap_err();
        assert!(matches!(error, TelegramError::Malformed(_)), "{error:?}");
        assert!(elsewhere.accept().is_err(), "the redirect was followed");
    }

    #[tokio::test]
    async fn transport_error_does_not_reveal_the_token() {
        // Port 1 on loopback refuses the connection without leaving the machine.
        let bot = Bot::with_base("http://127.0.0.1:1/bot123456:SECRET-token".to_owned()).unwrap();
        let error = bot.get_chat(UserId(1)).await.unwrap_err();
        assert!(matches!(error, TelegramError::Transport(_)));
        let shown = format!("{error} {error:?}");
        assert!(!shown.contains("SECRET-token"), "token leaked: {shown}");
    }
}
//endregion
