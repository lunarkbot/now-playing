//! Debug CLI over the core, for checking it against a real player and a real bot.
//! Run it with `just debug <command>`; `just debug` lists the commands.

use std::io::{self, BufRead, Write};
use std::process::ExitCode;
use std::time::Duration;

use now_playing_lib::media::smtc::{MediaError, Smtc};
use now_playing_lib::media::{AllowList, now_playing};
use now_playing_lib::profile::{self, ProfileError};
use now_playing_lib::state::{State, StateError, StateFile};
use now_playing_lib::telegram::{Bot, EmojiStatus, TelegramError};
use now_playing_lib::token::{BotToken, TokenError};
use now_playing_lib::updates::{self, Event};

const USAGE: &str = "\
Usage: just debug <command>

  sessions                     list media sessions; tracks only for apps on the allow-list
  watch                        print the allowed track and its bio whenever it changes
  token                        read a bot token from stdin into Windows Credential Manager
  bind                         confirm the owner (/start) and wait for the Business connection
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
    #[error("terminal or runtime failure: {0}")]
    Io(#[from] io::Error),
    #[error(transparent)]
    Media(#[from] MediaError),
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
        ("token", []) => token(),
        ("bind", []) => bind().await,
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
                let current = now_playing(&sessions).cloned();
                if current != last {
                    match &current {
                        Some(track) => println!("playing: {}", profile::bio_for_track(track)),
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

fn token() -> Result<(), CliError> {
    print!("Bot token from BotFather (shown as you type): ");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    BotToken::parse(&line)?.store()?;
    println!("Stored in Windows Credential Manager.");
    Ok(())
}

async fn bind() -> Result<(), CliError> {
    let bot = bot()?;
    let file = StateFile::in_app_data()?;
    let mut state = file.load()?;
    println!("Polling the bot. Ctrl+C to stop.");
    loop {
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

        for update in bot.get_updates(state.update_offset, LONG_POLL).await? {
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
                None => {}
            }
        }
        file.save(&state)?;
    }
}

fn status() -> Result<(), CliError> {
    let file = StateFile::in_app_data()?;
    let State {
        owner,
        business,
        update_offset,
        original_bio,
        original_emoji_status,
    } = file.load()?;
    println!("state file:      {}", file.path().display());
    println!("token stored:    {}", BotToken::load()?.is_some());
    println!("owner:           {owner:?}");
    println!("business:        {business:?}");
    println!("update offset:   {update_offset:?}");
    println!("saved bio:       {original_bio:?}");
    println!("saved status:    {original_emoji_status:?}");
    Ok(())
}

async fn set_bio(text: &str) -> Result<(), CliError> {
    let bot = bot()?;
    let file = StateFile::in_app_data()?;
    let mut state = file.load()?;
    profile::set_bio(&bot, &file, &mut state, text).await?;
    println!("Bio set. `just debug restore` puts yours back.");
    Ok(())
}

async fn set_status(emoji_id: &str, minutes: &str) -> Result<(), CliError> {
    let minutes: u32 =
        minutes.parse().ok().filter(|&m| m > 0).ok_or_else(|| {
            CliError::Usage(format!("not a positive number of minutes: {minutes}"))
        })?;
    if emoji_id.trim().is_empty() {
        return Err(CliError::Usage("the custom emoji id is empty".to_owned()));
    }
    let bot = bot()?;
    let file = StateFile::in_app_data()?;
    let mut state = file.load()?;
    let status = EmojiStatus {
        custom_emoji_id: emoji_id.to_owned(),
        expires_at: Some(profile::unix_now().saturating_add(i64::from(minutes) * 60)),
    };
    profile::set_emoji_status(&bot, &file, &mut state, &status).await?;
    println!("Emoji status set. `just debug restore` puts yours back.");
    Ok(())
}

async fn restore() -> Result<(), CliError> {
    let bot = bot()?;
    let file = StateFile::in_app_data()?;
    let mut state = file.load()?;
    let restored = profile::restore(&bot, &file, &mut state).await?;
    println!(
        "Restored: bio {}, emoji status {}.",
        restored.bio, restored.emoji_status
    );
    Ok(())
}

fn bot() -> Result<Bot, CliError> {
    let token = BotToken::load()?.ok_or(CliError::NoToken)?;
    Ok(Bot::new(&token)?)
}

fn confirm(question: &str) -> Result<bool, CliError> {
    print!("{question} [y/N] ");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer)?;
    Ok(matches!(answer.trim(), "y" | "Y" | "yes"))
}
