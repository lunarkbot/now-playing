//! Incoming updates: binding the owner, following the owner's Business connection, and
//! hearing the owner's emoji status grant.
//!
//! The bot works for one user. Until the user confirms who that is, the only update that
//! means anything is `/start` in a private chat; afterwards, only the owner's own Business
//! connection and the owner's answer from the Mini App do. Everything else is skipped.

use crate::emoji_access;
use crate::state::{BusinessLink, Owner, State};
use crate::telegram::{BusinessConnection, ChatKind, Message, Update, User, UserId};

/// What an update asks of the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Someone sent `/start` while no owner is bound. The user confirms in the app
    /// whether this is them, then [`bind_owner`] records it.
    OwnerCandidate(User),
    /// The owner connected the bot, changed its rights or disconnected it. The new link
    /// is already in the state.
    BusinessLinkChanged(BusinessLink),
    /// The owner allowed the bot to set their emoji status, in the Mini App. The grant is
    /// already in the state.
    EmojiStatusAccessGranted,
}

/// Applies one update: moves the offset past it and records the owner's Business
/// connection. `None` when the update means nothing to the app.
pub fn apply(state: &mut State, update: Update) -> Option<Event> {
    state.update_offset = Some(update.update_id + 1);

    let Some(owner) = &state.owner else {
        return update
            .message
            .and_then(start_sender)
            .map(Event::OwnerCandidate);
    };

    if let Some(message) = update.message {
        if !grants_emoji_status_access(&message, owner.id) {
            return None;
        }
        state.emoji_status_granted = true;
        return Some(Event::EmojiStatusAccessGranted);
    }

    let connection = update.business_connection?;
    if connection.user.id != owner.id {
        return None;
    }
    let link = business_link(connection);
    state.business = Some(link.clone());
    Some(Event::BusinessLinkChanged(link))
}

/// Records the user the app's user confirmed as themselves as the owner.
pub fn bind_owner(state: &mut State, user: &User) {
    state.owner = Some(Owner::from(user));
}

/// The person who sent `/start` in a private chat, if this is that message.
fn start_sender(message: Message) -> Option<User> {
    let text = message.text?;
    // `/start <payload>` is what a deep link sends.
    let is_start = text == "/start" || text.starts_with("/start ");
    let user = message.from?;
    (is_start && message.chat.kind == ChatKind::Private && !user.is_bot).then_some(user)
}

/// Whether this is the Mini App's grant, sent by the owner in the private chat with the bot.
fn grants_emoji_status_access(message: &Message, owner: UserId) -> bool {
    message.chat.kind == ChatKind::Private
        && message.from.as_ref().is_some_and(|user| user.id == owner)
        && message
            .web_app_data
            .as_ref()
            .is_some_and(|answer| answer.data == emoji_access::GRANTED)
}

/// The link the app keeps of a Business connection.
#[must_use]
pub fn business_link(connection: BusinessConnection) -> BusinessLink {
    BusinessLink {
        connection_id: connection.id,
        can_edit_bio: connection.rights.is_some_and(|r| r.can_edit_bio),
        is_enabled: connection.is_enabled,
    }
}

//region Unit Tests
#[cfg(test)]
mod tests {
    use super::*;
    use crate::telegram::{BusinessBotRights, Chat, WebAppData};

    const OWNER: i64 = 42;
    const STRANGER: i64 = 7;

    fn user(id: i64) -> User {
        User {
            id: UserId(id),
            is_bot: false,
            first_name: format!("User {id}"),
            last_name: None,
            username: None,
        }
    }

    fn message(update_id: i64, from: User, kind: ChatKind, text: &str) -> Update {
        Update {
            update_id,
            message: Some(Message {
                from: Some(from),
                chat: Chat { kind },
                text: Some(text.to_owned()),
                web_app_data: None,
            }),
            business_connection: None,
        }
    }

    fn start(update_id: i64, from: i64) -> Update {
        message(update_id, user(from), ChatKind::Private, "/start")
    }

    fn mini_app_answer(update_id: i64, from: i64, kind: ChatKind, data: &str) -> Update {
        Update {
            update_id,
            message: Some(Message {
                from: Some(user(from)),
                chat: Chat { kind },
                text: None,
                web_app_data: Some(WebAppData {
                    data: data.to_owned(),
                }),
            }),
            business_connection: None,
        }
    }

    fn connection(
        update_id: i64,
        from: i64,
        can_edit_bio: Option<bool>,
        is_enabled: bool,
    ) -> Update {
        Update {
            update_id,
            message: None,
            business_connection: Some(BusinessConnection {
                id: format!("conn-{update_id}"),
                user: user(from),
                rights: can_edit_bio.map(|can_edit_bio| BusinessBotRights {
                    can_edit_bio,
                    ..BusinessBotRights::default()
                }),
                is_enabled,
            }),
        }
    }

    fn bound() -> State {
        let mut state = State::default();
        bind_owner(&mut state, &user(OWNER));
        state
    }

    #[test]
    fn every_update_moves_the_offset_past_it() {
        let mut state = State::default();
        apply(
            &mut state,
            message(5, user(STRANGER), ChatKind::Private, "hello"),
        );
        assert_eq!(state.update_offset, Some(6));
        let mut state = bound();
        apply(&mut state, connection(9, STRANGER, Some(true), true));
        assert_eq!(state.update_offset, Some(10));
    }

    #[test]
    fn start_in_private_chat_makes_a_candidate_while_unbound() {
        let mut state = State::default();
        assert_eq!(
            apply(&mut state, start(1, OWNER)),
            Some(Event::OwnerCandidate(user(OWNER)))
        );
        assert_eq!(
            state.owner, None,
            "binding waits for the user's confirmation"
        );
    }

    #[test]
    fn start_with_a_deep_link_payload_counts() {
        let mut state = State::default();
        let update = message(1, user(OWNER), ChatKind::Private, "/start setup");
        assert_eq!(
            apply(&mut state, update),
            Some(Event::OwnerCandidate(user(OWNER)))
        );
    }

    #[test]
    fn other_messages_make_no_candidate() {
        let mut bot = user(STRANGER);
        bot.is_bot = true;
        for update in [
            message(1, user(OWNER), ChatKind::Private, "hello"),
            message(2, user(OWNER), ChatKind::Private, "/started"),
            message(3, user(OWNER), ChatKind::Group, "/start"),
            message(4, user(OWNER), ChatKind::Supergroup, "/start"),
            message(5, bot, ChatKind::Private, "/start"),
        ] {
            let mut state = State::default();
            assert_eq!(apply(&mut state, update.clone()), None, "{update:?}");
        }
    }

    #[test]
    fn start_is_ignored_once_an_owner_is_bound() {
        let mut state = bound();
        assert_eq!(apply(&mut state, start(1, STRANGER)), None);
        assert_eq!(apply(&mut state, start(2, OWNER)), None);
        assert_eq!(state.owner.map(|o| o.id), Some(UserId(OWNER)));
    }

    #[test]
    fn owner_business_connection_is_recorded() {
        let mut state = bound();
        let link = BusinessLink {
            connection_id: "conn-3".to_owned(),
            can_edit_bio: true,
            is_enabled: true,
        };
        assert_eq!(
            apply(&mut state, connection(3, OWNER, Some(true), true)),
            Some(Event::BusinessLinkChanged(link.clone()))
        );
        assert_eq!(state.business, Some(link));
    }

    #[test]
    fn business_connection_from_anyone_else_is_ignored() {
        let mut state = bound();
        apply(&mut state, connection(3, OWNER, Some(true), true));
        assert_eq!(
            apply(&mut state, connection(4, STRANGER, Some(true), true)),
            None
        );
        assert_eq!(
            state.business.map(|b| b.connection_id),
            Some("conn-3".to_owned())
        );
    }

    #[test]
    fn business_connection_is_ignored_while_unbound() {
        let mut state = State::default();
        assert_eq!(
            apply(&mut state, connection(3, OWNER, Some(true), true)),
            None
        );
        assert_eq!(state.business, None);
    }

    #[test]
    fn missing_bio_right_and_disconnection_are_recorded() {
        let mut state = bound();
        apply(&mut state, connection(3, OWNER, None, true));
        assert_eq!(state.business.as_ref().map(|b| b.can_edit_bio), Some(false));
        apply(&mut state, connection(4, OWNER, Some(false), true));
        assert_eq!(state.business.as_ref().map(|b| b.can_edit_bio), Some(false));
        apply(&mut state, connection(5, OWNER, Some(true), false));
        assert_eq!(state.business.as_ref().map(|b| b.is_enabled), Some(false));
    }

    #[test]
    fn owners_grant_from_the_mini_app_is_heard() {
        let mut state = bound();
        let update = mini_app_answer(3, OWNER, ChatKind::Private, emoji_access::GRANTED);
        assert_eq!(
            apply(&mut state, update),
            Some(Event::EmojiStatusAccessGranted)
        );
        assert_eq!(state.update_offset, Some(4));
        assert!(state.emoji_status_granted);
    }

    #[test]
    fn other_mini_app_answers_grant_nothing() {
        for update in [
            mini_app_answer(1, STRANGER, ChatKind::Private, emoji_access::GRANTED),
            mini_app_answer(2, OWNER, ChatKind::Group, emoji_access::GRANTED),
            mini_app_answer(3, OWNER, ChatKind::Private, "emoji-status-access:declined"),
            message(4, user(OWNER), ChatKind::Private, emoji_access::GRANTED),
        ] {
            let mut state = bound();
            assert_eq!(apply(&mut state, update.clone()), None, "{update:?}");
            assert!(!state.emoji_status_granted, "{update:?}");
        }
    }

    #[test]
    fn grant_is_not_heard_while_unbound() {
        let mut state = State::default();
        let update = mini_app_answer(1, OWNER, ChatKind::Private, emoji_access::GRANTED);
        assert_eq!(apply(&mut state, update), None);
        assert!(!state.emoji_status_granted);
    }
}
//endregion
