//! The setup wizard's checks: the bot a token belongs to, and its owner's `/start`.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::problem::Problem;
use crate::state::{Owner, State, StateError, StateFile};
use crate::telegram::{Bot, BusinessConnection, TelegramError, Update, User, UserId};
use crate::token::TokenError;
use crate::updates::{self, Event};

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
    /// The app failed on its side: the Credential Manager, its own files, or no call made.
    #[error("the app failed on its side")]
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

impl TokenCheckError {
    /// Why the engine cannot hear what only its reads bring: a new Business connection or the
    /// emoji status grant. The Business problems leave the reads alone.
    #[must_use]
    pub fn of_engine(problem: Problem) -> Option<Self> {
        match problem {
            Problem::Internal => Some(Self::Internal),
            Problem::TokenRejected => Some(Self::Rejected),
            Problem::Offline => Some(Self::Offline),
            Problem::Refused => Some(Self::Refused),
            Problem::BusinessDisconnected | Problem::NoBioRight => None,
        }
    }
}

impl From<StateError> for TokenCheckError {
    fn from(_: StateError) -> Self {
        Self::Internal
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

/// The bot's page in Telegram, `https://t.me/<username>`; `None` for a username that is not
/// one, which could make another URL of it.
#[must_use]
pub fn bot_link(username: &str) -> Option<String> {
    let valid = !username.is_empty()
        && username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_');
    valid.then(|| format!("https://t.me/{username}"))
}

/// Someone the wizard shows: the owner, or who sent `/start`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    /// The user id.
    pub id: UserId,
    /// The full name.
    pub name: String,
    /// The username, without the `@`.
    pub username: Option<String>,
}

impl From<&User> for Person {
    fn from(user: &User) -> Self {
        let name = match &user.last_name {
            Some(last) => format!("{} {last}", user.first_name),
            None => user.first_name.clone(),
        };
        Self {
            id: user.id,
            name,
            username: user.username.clone(),
        }
    }
}

impl From<&Owner> for Person {
    fn from(owner: &Owner) -> Self {
        Self {
            id: owner.id,
            // The owner's name was kept with the username in it.
            name: owner.name.clone(),
            username: None,
        }
    }
}

/// What the Owner step shows. Sent to the wizard as JSON, in camelCase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnerStatus {
    /// The owner, once bound.
    pub owner: Option<Person>,
    /// Who sent `/start` last, while no owner is bound and the user has not turned them down.
    pub candidate: Option<Person>,
    /// Why updates cannot be read, while they cannot.
    pub problem: Option<TokenCheckError>,
}

impl OwnerStatus {
    /// The status with no owner, no candidate and nothing wrong.
    #[must_use]
    pub fn bound_to_nobody() -> Self {
        Self {
            owner: None,
            candidate: None,
            problem: None,
        }
    }

    /// The status once `owner` is bound.
    #[must_use]
    pub fn bound(owner: &Owner) -> Self {
        Self {
            owner: Some(owner.into()),
            candidate: None,
            problem: None,
        }
    }
}

/// The wait for the owner's `/start`, for one bot: setup's own reading of updates, since the
/// engine reads none before an owner is bound.
#[derive(Debug)]
pub struct OwnerSearch {
    bot: UserId,
    /// Only the offset and an owner that stays `None` are used.
    updates: State,
    candidate: Option<User>,
    /// Turned down with "Not me": their `/start` is ignored for the rest of the setup.
    ignored: HashSet<UserId>,
    /// The last Business connection each user made while no owner was bound: the engine
    /// never hears of one the search read, so the owner's goes into the state with them.
    connections: HashMap<UserId, BusinessConnection>,
    problem: Option<TokenCheckError>,
}

impl OwnerSearch {
    /// A search for `bot`'s owner, reading updates from `offset`.
    #[must_use]
    pub fn new(bot: UserId, offset: Option<i64>) -> Self {
        Self {
            bot,
            updates: State {
                update_offset: offset,
                ..State::default()
            },
            candidate: None,
            ignored: HashSet::new(),
            connections: HashMap::new(),
            problem: None,
        }
    }

    /// The bot whose owner is looked for.
    #[must_use]
    pub fn bot(&self) -> UserId {
        self.bot
    }

    /// The offset to read updates from.
    #[must_use]
    pub fn offset(&self) -> Option<i64> {
        self.updates.update_offset
    }

    /// Reads a batch of updates: a `/start` in a private chat from anyone not turned down
    /// makes them the candidate.
    pub fn take(&mut self, batch: Vec<Update>) {
        self.problem = None;
        for update in batch {
            if let Some(connection) = &update.business_connection {
                self.connections
                    .insert(connection.user.id, connection.clone());
            }
            if let Some(Event::OwnerCandidate(user)) = updates::apply(&mut self.updates, update)
                && !self.ignored.contains(&user.id)
            {
                self.candidate = Some(user);
            }
        }
    }

    /// Notes why updates could not be read.
    pub fn fail(&mut self, problem: TokenCheckError) {
        self.problem = Some(problem);
    }

    /// Turns `id` down: "Not me". Their `/start` no longer counts in this setup.
    pub fn reject(&mut self, id: UserId) {
        self.ignored.insert(id);
        if self.candidate.as_ref().is_some_and(|user| user.id == id) {
            self.candidate = None;
        }
    }

    /// The candidate, if it is `id`: "Yes, that's me" on what the window showed.
    #[must_use]
    pub fn confirm(&self, id: UserId) -> Option<&User> {
        self.candidate.as_ref().filter(|user| user.id == id)
    }

    /// The last Business connection `id` made during the search.
    #[must_use]
    pub fn connection_of(&self, id: UserId) -> Option<&BusinessConnection> {
        self.connections.get(&id)
    }

    /// What the Owner step shows while no owner is bound.
    #[must_use]
    pub fn status(&self) -> OwnerStatus {
        OwnerStatus {
            owner: None,
            candidate: self.candidate.as_ref().map(Person::from),
            problem: self.problem,
        }
    }
}

/// Binds `user` as the owner of `bot` in `file`, with the updates read up to `offset` and the
/// Business `connection` they made meanwhile, and returns the owner kept.
///
/// # Errors
///
/// A [`StateError`] if the file cannot be read or saved; nothing is bound then.
pub fn bind(
    file: &StateFile,
    bot: UserId,
    user: &User,
    offset: Option<i64>,
    connection: Option<BusinessConnection>,
) -> Result<Owner, StateError> {
    let mut state = file.load()?;
    state.use_bot(bot);
    updates::bind_owner(&mut state, user);
    if let Some(connection) = connection {
        state.business = Some(updates::business_link(connection));
    }
    // The search read past these updates; the engine must not read them again.
    state.update_offset = offset.max(state.update_offset);
    file.save(&state)?;
    Ok(Owner::from(user))
}

/// What the Business step shows of the owner's connection. Sent to the wizard as JSON, in
/// camelCase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BusinessCheck {
    /// The owner connected the bot and has not switched it off.
    pub active: bool,
    /// The bot may edit the bio.
    pub can_edit_bio: bool,
    /// The bot may act in the owner's chats; the step allows none of it.
    pub reaches_chats: bool,
    /// The bot may spend the owner's Stars or give away or convert their gifts; the step does
    /// not allow it.
    pub moves_stars_or_gifts: bool,
    /// The step's check passes: active, with the bio right, no message right and nothing
    /// that moves Stars or gifts. "Read messages", which Telegram keeps on, has no field.
    pub ready: bool,
}

impl BusinessCheck {
    /// The check of `connection`; `None` when the owner has none.
    #[must_use]
    pub fn of(connection: Option<&BusinessConnection>) -> Self {
        let active = connection.is_some_and(|connection| connection.is_enabled);
        let rights = connection
            .and_then(|connection| connection.rights)
            .unwrap_or_default();
        Self {
            active,
            can_edit_bio: rights.can_edit_bio,
            reaches_chats: rights.reach_chats(),
            moves_stars_or_gifts: rights.move_stars_or_gifts(),
            ready: active
                && rights.can_edit_bio
                && !rights.reach_chats()
                && !rights.move_stars_or_gifts(),
        }
    }
}

/// Asks Telegram for the owner's Business connection as it is now.
///
/// # Errors
///
/// A [`TokenCheckError`] if Telegram does not answer.
pub async fn check_business(bot: &Bot, state: &State) -> Result<BusinessCheck, TokenCheckError> {
    let (Some(owner), Some(link)) = (&state.owner, &state.business) else {
        return Ok(BusinessCheck::of(None));
    };
    let connection = bot.get_business_connection(&link.connection_id).await?;
    Ok(BusinessCheck::of(
        Some(&connection).filter(|connection| connection.user.id == owner.id),
    ))
}

//region Unit Tests
#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests fail loudly on a bad fixture"
)]
mod tests {
    use super::*;
    use crate::state::BusinessLink;
    use crate::telegram::{BusinessBotRights, Chat, ChatKind, Message, fake_api};

    const BOT: UserId = UserId(1000);

    fn user(id: i64) -> User {
        User {
            id: UserId(id),
            is_bot: false,
            first_name: "Alex".to_owned(),
            last_name: Some("Morgan".to_owned()),
            username: Some("alexm".to_owned()),
        }
    }

    fn start(update_id: i64, from: i64, kind: ChatKind) -> Update {
        Update {
            update_id,
            message: Some(Message {
                from: Some(user(from)),
                chat: Chat { kind },
                text: Some("/start".to_owned()),
                web_app_data: None,
                entities: Vec::new(),
            }),
            business_connection: None,
        }
    }

    fn scratch(name: &str) -> StateFile {
        let dir = std::env::temp_dir()
            .join("now-playing-tests")
            .join(format!("setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        StateFile::new(dir.join("state.json"))
    }

    #[test]
    fn start_in_a_private_chat_makes_the_candidate() {
        let mut search = OwnerSearch::new(BOT, Some(5));
        search.take(vec![start(5, 42, ChatKind::Private)]);
        assert_eq!(search.offset(), Some(6));
        let status = search.status();
        assert_eq!(
            status.candidate,
            Some(Person {
                id: UserId(42),
                name: "Alex Morgan".to_owned(),
                username: Some("alexm".to_owned()),
            })
        );
        assert!(search.confirm(UserId(42)).is_some());
    }

    #[test]
    fn start_in_a_group_makes_no_candidate() {
        let mut search = OwnerSearch::new(BOT, None);
        search.take(vec![start(5, 42, ChatKind::Other)]);
        assert_eq!(search.status().candidate, None);
        assert_eq!(search.offset(), Some(6));
    }

    #[test]
    fn not_me_ignores_that_user_for_the_rest_of_the_setup() {
        let mut search = OwnerSearch::new(BOT, None);
        search.take(vec![start(5, 7, ChatKind::Private)]);
        search.reject(UserId(7));
        assert_eq!(search.status().candidate, None);
        search.take(vec![start(6, 7, ChatKind::Private)]);
        assert_eq!(search.status().candidate, None);
        search.take(vec![start(7, 42, ChatKind::Private)]);
        assert_eq!(
            search.status().candidate.map(|person| person.id),
            Some(UserId(42))
        );
    }

    #[test]
    fn only_the_candidate_shown_can_be_confirmed() {
        let mut search = OwnerSearch::new(BOT, None);
        search.take(vec![
            start(5, 7, ChatKind::Private),
            start(6, 42, ChatKind::Private),
        ]);
        assert!(search.confirm(UserId(7)).is_none());
        assert!(search.confirm(UserId(42)).is_some());
    }

    #[test]
    fn a_read_clears_the_last_failure() {
        let mut search = OwnerSearch::new(BOT, None);
        search.fail(TokenCheckError::Offline);
        assert_eq!(search.status().problem, Some(TokenCheckError::Offline));
        search.take(Vec::new());
        assert_eq!(search.status().problem, None);
    }

    #[test]
    fn binding_keeps_the_owner_and_the_offset_read() {
        let file = scratch("bind");
        let owner = bind(&file, BOT, &user(42), Some(9), None).unwrap();
        let state = file.load().unwrap();
        assert_eq!(state.bot, Some(BOT));
        assert_eq!(state.owner, Some(owner));
        assert_eq!(state.update_offset, Some(9));
    }

    #[test]
    fn binding_never_moves_the_offset_back() {
        let file = scratch("offset");
        file.save(&State {
            bot: Some(BOT),
            update_offset: Some(20),
            ..State::default()
        })
        .unwrap();
        bind(&file, BOT, &user(42), Some(9), None).unwrap();
        assert_eq!(file.load().unwrap().update_offset, Some(20));
    }

    fn connection(
        from: i64,
        rights: Option<BusinessBotRights>,
        is_enabled: bool,
    ) -> BusinessConnection {
        BusinessConnection {
            id: "conn".to_owned(),
            user: user(from),
            rights,
            is_enabled,
        }
    }

    fn bio_only() -> Option<BusinessBotRights> {
        Some(BusinessBotRights {
            can_edit_bio: true,
            ..BusinessBotRights::default()
        })
    }

    #[test]
    fn a_connection_made_before_binding_is_kept_with_the_owner() {
        let mut search = OwnerSearch::new(BOT, None);
        search.take(vec![
            Update {
                update_id: 4,
                message: None,
                business_connection: Some(connection(42, bio_only(), true)),
            },
            start(5, 42, ChatKind::Private),
        ]);
        let made = search.connection_of(UserId(42)).cloned();
        assert!(made.is_some());
        let file = scratch("connection");
        bind(&file, BOT, &user(42), search.offset(), made).unwrap();
        assert_eq!(
            file.load().unwrap().business,
            Some(BusinessLink {
                connection_id: "conn".to_owned(),
                can_edit_bio: true,
                is_enabled: true,
            })
        );
    }

    #[test]
    fn business_is_ready_when_active_with_the_bio_right_alone() {
        let ready = BusinessCheck::of(Some(&connection(42, bio_only(), true)));
        assert_eq!(
            ready,
            BusinessCheck {
                active: true,
                can_edit_bio: true,
                reaches_chats: false,
                moves_stars_or_gifts: false,
                ready: true,
            }
        );
        let chats = Some(BusinessBotRights {
            can_edit_bio: true,
            can_reply: true,
            ..BusinessBotRights::default()
        });
        let reaching = BusinessCheck::of(Some(&connection(42, chats, true)));
        assert!(reaching.reaches_chats && !reaching.ready);
        let stars = Some(BusinessBotRights {
            can_edit_bio: true,
            can_transfer_stars: true,
            ..BusinessBotRights::default()
        });
        let paying = BusinessCheck::of(Some(&connection(42, stars, true)));
        assert!(paying.moves_stars_or_gifts && !paying.ready);
        let gifts = Some(BusinessBotRights {
            can_edit_bio: true,
            can_transfer_and_upgrade_gifts: true,
            ..BusinessBotRights::default()
        });
        let giving = BusinessCheck::of(Some(&connection(42, gifts, true)));
        assert!(giving.moves_stars_or_gifts && !giving.ready);
    }

    #[test]
    fn business_is_not_ready_off_without_the_bio_right_or_unconnected() {
        assert!(!BusinessCheck::of(Some(&connection(42, bio_only(), false))).ready);
        assert!(!BusinessCheck::of(Some(&connection(42, None, true))).ready);
        let none = BusinessCheck::of(None);
        assert!(!none.active && !none.ready);
    }

    fn bound_state(business: bool) -> State {
        State {
            bot: Some(BOT),
            owner: Some(Owner::from(&user(42))),
            business: business.then(|| BusinessLink {
                connection_id: "conn".to_owned(),
                can_edit_bio: false,
                is_enabled: false,
            }),
            ..State::default()
        }
    }

    #[tokio::test]
    async fn business_check_asks_telegram_for_the_connection_now() {
        let api = fake_api::serve(&[(
            "getBusinessConnection",
            r#"{"ok":true,"result":{"id":"conn","user":{"id":42,"is_bot":false,"first_name":"A"},
                "user_chat_id":42,"date":0,"rights":{"can_edit_bio":true},"is_enabled":true}}"#,
        )]);
        let check = check_business(&api.bot, &bound_state(true)).await.unwrap();
        assert!(check.ready);
        assert_eq!(api.methods(), ["getBusinessConnection"]);
    }

    #[tokio::test]
    async fn someone_elses_connection_does_not_count() {
        let api = fake_api::serve(&[(
            "getBusinessConnection",
            r#"{"ok":true,"result":{"id":"conn","user":{"id":7,"is_bot":false,"first_name":"B"},
                "user_chat_id":7,"date":0,"rights":{"can_edit_bio":true},"is_enabled":true}}"#,
        )]);
        let check = check_business(&api.bot, &bound_state(true)).await.unwrap();
        assert!(!check.active);
    }

    #[tokio::test]
    async fn no_connection_known_asks_nothing() {
        let api = fake_api::serve(&[]);
        let check = check_business(&api.bot, &bound_state(false)).await.unwrap();
        assert!(!check.active);
        assert!(api.methods().is_empty());
    }

    #[test]
    fn business_check_serializes_in_the_shape_the_wizard_reads() {
        assert_eq!(
            serde_json::to_value(BusinessCheck::of(None)).unwrap(),
            serde_json::json!({
                "active": false,
                "canEditBio": false,
                "reachesChats": false,
                "movesStarsOrGifts": false,
                "ready": false,
            })
        );
    }

    #[test]
    fn only_an_engine_cut_off_from_telegram_blocks_the_business_check() {
        assert_eq!(
            TokenCheckError::of_engine(Problem::Offline),
            Some(TokenCheckError::Offline)
        );
        assert_eq!(
            TokenCheckError::of_engine(Problem::TokenRejected),
            Some(TokenCheckError::Rejected)
        );
        assert_eq!(
            TokenCheckError::of_engine(Problem::Refused),
            Some(TokenCheckError::Refused)
        );
        assert_eq!(
            TokenCheckError::of_engine(Problem::BusinessDisconnected),
            None
        );
        assert_eq!(TokenCheckError::of_engine(Problem::NoBioRight), None);
    }

    #[test]
    fn bot_link_takes_only_a_username() {
        assert_eq!(
            bot_link("friend_np_bot").as_deref(),
            Some("https://t.me/friend_np_bot")
        );
        assert_eq!(bot_link(""), None);
        assert_eq!(bot_link("evil.example/x"), None);
        assert_eq!(bot_link("a b"), None);
    }

    #[test]
    fn owner_status_serializes_in_the_shape_the_wizard_reads() {
        let mut search = OwnerSearch::new(BOT, None);
        search.take(vec![start(5, 42, ChatKind::Private)]);
        assert_eq!(
            serde_json::to_value(search.status()).unwrap(),
            serde_json::json!({
                "owner": null,
                "candidate": { "id": 42, "name": "Alex Morgan", "username": "alexm" },
                "problem": null,
            })
        );
    }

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
