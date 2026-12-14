//! Debug CLI over the core, for checking it against a real player and a real bot.
//! Run it with `just debug <command>`; `just debug` lists the commands.

use std::io::{self, BufRead, Write};
use std::process::ExitCode;
use std::time::Duration;

use now_playing_lib::emoji_access;
use now_playing_lib::media::smtc::{MediaError, Smtc};
use now_playing_lib::media::{AllowList, now_playing};
use now_playing_lib::profile::{self, ProfileError};
use now_playing_lib::settings::DEFAULT_BIO_PREFIX;
use now_playing_lib::state::{State, StateError, StateFile};
use now_playing_lib::telegram::{Bot, CustomEmojiId, EmojiStatus, TelegramError};
use now_playing_lib::token::{BotToken, TokenError};
use now_playing_lib::updates::{self, Event};
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as SessionManager;
use windows::Media::MediaPlaybackType;

const USAGE: &str = "\
Usage: just debug <command>

  sessions                     list media sessions; tracks only for apps on the allow-list
  watch                        print the allowed track and its bio whenever it changes
  probe                        print every field the allowed players report, whenever it changes
  token                        read a bot token from stdin into Windows Credential Manager
  bind                         confirm the owner (/start) and wait for the Business connection
  emoji-access                 send the owner the Mini App button and wait for the grant
  status                       print the saved state
  set-bio <text>               set the bio, saving the user's own first
  set-status <emoji-id> <min>  set the emoji status for <min> minutes, saving the user's own first
  restore                      put back the user's own bio and emoji status";

const POLL_INTERVAL: Duration = Duration::from_secs(1);
const LONG_POLL: Duration = Duration::from_secs(30);

#[derive(Debug, thiserror::Error)]
enum CliError {
    #[error("{0}\n\n{USAGE}")]
    Usage(String),
    #[error("no bot token is stored: run `just debug token` first")]
    NoToken,
    #[error("no owner is bound: run `just debug bind` first")]
    NoOwner,
    #[error("terminal or runtime failure: {0}")]
    Io(#[from] io::Error),
    #[error(transparent)]
    Media(#[from] MediaError),
    #[error("Windows media sessions could not be read: {0}")]
    Windows(#[from] windows::core::Error),
    #[error(transparent)]
    Token(#[from] TokenError),
    #[error(transparent)]
    Telegram(#[from] TelegramError),
    #[error(transparent)]
    State(#[from] StateError),
    #[error(transparent)]
    Profile(#[from] ProfileError),
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Built by hand: `#[tokio::main]` expands to an `.expect()` the lints refuse.
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(CliError::from)
        .and_then(|runtime| runtime.block_on(run(&args)));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run(args: &[String]) -> Result<(), CliError> {
    let (command, rest) = args
        .split_first()
        .ok_or_else(|| CliError::Usage("no command given".to_owned()))?;
    match (command.as_str(), rest) {
        ("sessions", []) => sessions().await,
        ("watch", []) => watch().await,
        ("probe", []) => probe().await,
        ("token", []) => token(),
        ("bind", []) => bind().await,
        ("emoji-access", []) => emoji_access().await,
        ("status", []) => status(),
        // Joined so that `just debug set-bio two words` works without quoting through just.
        ("set-bio", words) if !words.is_empty() => set_bio(&words.join(" ")).await,
        ("set-status", [emoji_id, minutes]) => set_status(emoji_id, minutes).await,
        ("restore", []) => restore().await,
        _ => Err(CliError::Usage(format!(
            "unknown command or arguments: {}",
            args.join(" ")
        ))),
    }
}

async fn sessions() -> Result<(), CliError> {
    let smtc = Smtc::connect().await?;
    let allow = AllowList::default();
    let app_ids = smtc.app_ids()?;
    if app_ids.is_empty() {
        println!("No app has a media session.");
    }
    for app_id in app_ids.iter().filter(|id| !allow.permits(id)) {
        println!("{app_id}  (not on the allow-list: not read)");
    }
    for session in smtc.sessions(&allow).await? {
        println!(
            "{}  {:?}  {} — {}",
            session.app_id, session.status, session.track.artist, session.track.title
        );
    }
    Ok(())
}

async fn watch() -> Result<(), CliError> {
    let smtc = Smtc::connect().await?;
    let allow = AllowList::default();
    let mut last = None;
    println!("Watching the allow-listed players. Ctrl+C to stop.");
    loop {
        match smtc.sessions(&allow).await {
            Ok(sessions) => {
                let current = now_playing(&sessions, false).map(|session| session.track.clone());
                if current != last {
                    match &current {
                        Some(track) => println!(
                            "playing: {}",
                            profile::bio_for_track(track, DEFAULT_BIO_PREFIX)
                        ),
                        None => println!("nothing playing"),
                    }
                    last = current;
                }
            }
            Err(error) => eprintln!("error: {error}"),
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

async fn probe() -> Result<(), CliError> {
    let manager = SessionManager::RequestAsync()?.await?;
    let allow = AllowList::default();
    let mut last = String::new();
    println!("Probing the allow-listed players. Ctrl+C to stop.");
    loop {
        match probe_report(&manager, &allow).await {
            Ok(report) if report != last => {
                println!("{report}");
                last = report;
            }
            Ok(_) => {}
            Err(error) => eprintln!("error: {error}"),
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

async fn probe_report(
    manager: &SessionManager,
    allow: &AllowList,
) -> windows::core::Result<String> {
    let mut report = String::new();
    for session in manager.GetSessions()? {
        let app_id = session.SourceAppUserModelId()?.to_string_lossy();
        if !allow.permits(&app_id) {
            continue;
        }
        let info = session.GetPlaybackInfo()?;
        let controls = info.Controls()?;
        let properties = session.TryGetMediaPropertiesAsync()?.await?;
        let timeline = session.GetTimelineProperties()?;
        let genres: Vec<String> = properties
            .Genres()?
            .into_iter()
            .map(|genre| genre.to_string_lossy())
            .collect();
        let end_secs = timeline.EndTime()?.Duration / 10_000_000;
        report.push_str(&format!(
            "{app_id}\n\
             \x20 status            {:?}\n\
             \x20 title             {:?}\n\
             \x20 subtitle          {:?}\n\
             \x20 artist            {:?}\n\
             \x20 album             {:?}\n\
             \x20 album artist      {:?}\n\
             \x20 track number      {} of {}\n\
             \x20 genres            {genres:?}\n\
             \x20 type (media)      {}\n\
             \x20 type (playback)   {}\n\
             \x20 rate              {:?}\n\
             \x20 length            {}:{:02}\n\
             \x20 controls          rate {} shuffle {} repeat {} next {} prev {} ff {} rew {}\n",
            info.PlaybackStatus()?,
            properties.Title()?.to_string_lossy(),
            properties.Subtitle()?.to_string_lossy(),
            properties.Artist()?.to_string_lossy(),
            properties.AlbumTitle()?.to_string_lossy(),
            properties.AlbumArtist()?.to_string_lossy(),
            properties.TrackNumber()?,
            properties.AlbumTrackCount()?,
            playback_type(properties.PlaybackType().and_then(|value| value.Value())),
            playback_type(info.PlaybackType().and_then(|value| value.Value())),
            info.PlaybackRate().and_then(|value| value.Value()).ok(),
            end_secs / 60,
            end_secs % 60,
            controls.IsPlaybackRateEnabled()?,
            controls.IsShuffleEnabled()?,
            controls.IsRepeatEnabled()?,
            controls.IsNextEnabled()?,
            controls.IsPreviousEnabled()?,
            controls.IsFastForwardEnabled()?,
            controls.IsRewindEnabled()?,
        ));
    }
    Ok(report)
}

fn playback_type(value: windows::core::Result<MediaPlaybackType>) -> &'static str {
    match value {
        Ok(MediaPlaybackType::Music) => "music",
        Ok(MediaPlaybackType::Video) => "video",
        Ok(MediaPlaybackType::Image) => "image",
        Ok(MediaPlaybackType::Unknown) => "unknown",
        Ok(_) => "newer than this build",
        Err(_) => "not reported",
    }
}

fn token() -> Result<(), CliError> {
    print!("Bot token from BotFather (shown as you type): ");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    let token = BotToken::parse(&line)?;
    token.store()?;
    println!("Stored in Windows Credential Manager.");
    open(&token)?;
    Ok(())
}

async fn bind() -> Result<(), CliError> {
    let (bot, file, mut state) = session()?;
    println!("Polling the bot. Ctrl+C to stop.");
    // Updates waiting since the last run come first, so a reconnected or changed Business
    // connection is read before the state is judged ready.
    let mut wait = Duration::ZERO;
    loop {
        for update in bot.get_updates(state.update_offset, wait).await? {
            match updates::apply(&mut state, update) {
                Some(Event::OwnerCandidate(user)) => {
                    if confirm(&format!(
                        "{} (id {}) sent /start. Is this you?",
                        user.display_name(),
                        user.id
                    ))? {
                        updates::bind_owner(&mut state, &user);
                        println!("Bound.");
                    } else {
                        println!("Ignored.");
                    }
                }
                Some(Event::BusinessLinkChanged(link)) => println!(
                    "Business connection {}: enabled {}, may edit the bio {}.",
                    link.connection_id, link.is_enabled, link.can_edit_bio
                ),
                Some(Event::EmojiStatusAccessGranted) => {
                    println!("Emoji status access granted.");
                }
                Some(Event::EmojiSent(ids)) => {
                    let ids: Vec<&str> = ids.iter().map(|id| id.as_str()).collect();
                    println!("The owner sent custom emoji {}.", ids.join(", "));
                }
                None => {}
            }
        }
        file.save(&state)?;
        wait = LONG_POLL;

        if let Some(owner) = &state.owner {
            match &state.business {
                Some(link) if link.is_enabled && link.can_edit_bio => {
                    println!(
                        "Ready: owner {} ({}), Business connection {}.",
                        owner.name, owner.id, link.connection_id
                    );
                    return Ok(());
                }
                _ => println!(
                    "Owner {}: waiting for a Business connection with the right to edit the bio \
                     (Telegram > Settings > Telegram Business > Chatbots).",
                    owner.name
                ),
            }
        } else {
            println!("No owner: send /start to the bot from your own account.");
        }
    }
}

async fn emoji_access() -> Result<(), CliError> {
    let (bot, file, mut state) = session()?;
    let owner = state.owner.as_ref().ok_or(CliError::NoOwner)?.id;
    // A grant left over from an earlier request would otherwise pass for the answer to this one.
    loop {
        let waiting = bot.get_updates(state.update_offset, Duration::ZERO).await?;
        if waiting.is_empty() {
            break;
        }
        for update in waiting {
            updates::apply(&mut state, update);
        }
        file.save(&state)?;
    }
    emoji_access::request(&bot, owner).await?;
    println!(
        "Sent. In the chat with your bot, tap \"Allow emoji status\" below the messages and \
         allow it. Ctrl+C to stop."
    );
    loop {
        let mut granted = false;
        for update in bot.get_updates(state.update_offset, LONG_POLL).await? {
            if updates::apply(&mut state, update) == Some(Event::EmojiStatusAccessGranted) {
                granted = true;
            }
        }
        file.save(&state)?;
        if granted {
            emoji_access::acknowledge(&bot, owner).await?;
            println!("Granted. `just debug set-status <emoji-id> <min>` should work now.");
            return Ok(());
        }
    }
}

fn status() -> Result<(), CliError> {
    let file = StateFile::in_app_data()?;
    let State {
        bot,
        owner,
        business,
        update_offset,
        emoji_status_granted,
        original_bio,
        original_emoji_status,
        written_bio,
        written_emoji_status,
        copies_of,
    } = file.load()?;
    println!("state file:      {}", file.path().display());
    println!("token stored:    {}", BotToken::load()?.is_some());
    println!("bot:             {bot:?}");
    println!("owner:           {owner:?}");
    println!("business:        {business:?}");
    println!("update offset:   {update_offset:?}");
    println!("emoji granted:   {emoji_status_granted}");
    println!("saved bio:       {original_bio:?}");
    println!("saved status:    {original_emoji_status:?}");
    println!("written bio:     {written_bio:?}");
    println!("written status:  {written_emoji_status:?}");
    println!("copies of:       {copies_of:?}");
    Ok(())
}

async fn set_bio(text: &str) -> Result<(), CliError> {
    let (bot, file, mut state) = session()?;
    profile::set_bio(&bot, &file, &mut state, text).await?;
    println!("Bio set. `just debug restore` puts yours back.");
    Ok(())
}

async fn set_status(emoji_id: &str, minutes: &str) -> Result<(), CliError> {
    let minutes: u32 =
        minutes.parse().ok().filter(|&m| m > 0).ok_or_else(|| {
            CliError::Usage(format!("not a positive number of minutes: {minutes}"))
        })?;
    let custom_emoji_id =
        CustomEmojiId::parse(emoji_id).map_err(|error| CliError::Usage(error.to_string()))?;
    let expires_at = profile::unix_now().saturating_add(i64::from(minutes) * 60);
    // Telegram reads dates as 32-bit numbers.
    if expires_at > i64::from(i32::MAX) {
        return Err(CliError::Usage(format!("too many minutes: {minutes}")));
    }
    let (bot, file, mut state) = session()?;
    let status = EmojiStatus {
        custom_emoji_id,
        expires_at: Some(expires_at),
    };
    profile::set_emoji_status(&bot, &file, &mut state, &status).await?;
    println!("Emoji status set. `just debug restore` puts yours back.");
    Ok(())
}

async fn restore() -> Result<(), CliError> {
    let (bot, file, mut state) = session()?;
    let restored = profile::restore(&bot, &file, &mut state).await?;
    println!(
        "Restored: bio {}, emoji status {}.",
        restored.bio, restored.emoji_status
    );
    Ok(())
}

/// The stored bot and the state, tied to that bot.
fn session() -> Result<(Bot, StateFile, State), CliError> {
    let token = BotToken::load()?.ok_or(CliError::NoToken)?;
    let (file, state) = open(&token)?;
    Ok((Bot::new(&token)?, file, state))
}

/// Loads the state and ties it to the token's bot, saying so when that drops anything.
fn open(token: &BotToken) -> Result<(StateFile, State), CliError> {
    let file = StateFile::in_app_data()?;
    let mut state = file.load()?;
    let previous = state.bot;
    if state.use_bot(token.bot()) {
        println!("The bot changed: its owner binding, Business connection and offset were reset.");
    }
    if state.bot != previous {
        file.save(&state)?;
    }
    Ok((file, state))
}

fn confirm(question: &str) -> Result<bool, CliError> {
    print!("{question} [y/N] ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer)?;
    Ok(matches!(answer.trim(), "y" | "Y" | "yes"))
}
