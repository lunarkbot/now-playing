# Now Playing Status

Shows the music playing on your Windows PC in your Telegram bio and emoji status.

- **Your bio** follows the track: `🎧 M83 — Midnight City`, with a prefix you choose.
- **Your emoji status** turns into a music emoji while you listen: one you pick, or one at random from your own set, each session or every few minutes.
- **Your own bio and status come back** when the music stops, the PC sleeps or the app quits. Change either by hand while music plays and the app leaves it alone (both can be turned off).
- It reads only the players you allow, Spotify to start with; browsers are never offered.
- It lives in the tray: click the icon to see what is playing, copy it, or pause.

## How it works, and what it does with your data

The app runs on your PC and talks to Telegram through a bot **you** create and own. There is no server of ours: the app sends nothing to the developer, has no analytics or telemetry, and talks to `api.telegram.org` and nothing else. Your bot's token stays in Windows Credential Manager.

The bot changes your bio through a Telegram Business connection with one right, Edit bio, and your emoji status through a permission you grant once on a small page in Telegram. Details: [privacy policy](https://lunarkbot.github.io/now-playing/privacy/).

## What you need

- Windows 10 (version 1809 or later) or Windows 11.
- **Telegram Premium**: both the Business connection and emoji statuses are Premium features.
- A few minutes in Telegram to create a bot.

## Install

The app is on its way to the Microsoft Store. Until it is there, build it from source as described under [Development](#development).

## Setup

On first start a setup window walks you through five steps. Each one checks itself, so you cannot get past a step that is not done.

1. **Connect your bot.** In Telegram, send `/newbot` to [@BotFather](https://t.me/BotFather), pick a name and a username, and paste the token it sends you.
2. **Confirm it's you.** Send `/start` to your new bot. The app shows who did; confirm it. From then on the bot listens to you alone.
3. **Add the Business connection.** In Telegram: Settings → Business → Chatbots, add your bot, set chats to Only Selected Chats with just the chat with the bot, and allow **Edit bio** and nothing else. The step shows which rights are still on.
4. **Allow emoji status.** The bot sends you an "Allow emoji status" button; tap it, then Allow. Skip this step if you only want the bio.
5. **Choose your emoji.** Send custom emoji to your bot, or add them by ID or emoji pack link, then pick how they are used.

Everything can be changed later in Settings: theme, Start with Windows (in the Store version), the bio prefix, how often the app looks for your own edits, players, emoji, and the bot itself.

## Removing it

Before you uninstall, open Settings → Telegram → **Forget token**. It puts your own bio and emoji status back and deletes the token from Credential Manager, which an uninstall does not touch. A version built from source keeps its files in `%APPDATA%\dev.lunarkbot.now-playing`, which no uninstall removes: delete that folder by hand. In Telegram you can then disconnect the bot under Settings → Business → Chatbots and delete it with @BotFather.

## Development

Prerequisites: [Rust](https://rustup.rs) (the version in `rust-toolchain.toml` installs itself), Node.js 24, [pnpm](https://pnpm.io), [just](https://github.com/casey/just), and the [Tauri prerequisites for Windows](https://v2.tauri.app/start/prerequisites/).

```powershell
just setup      # install dependencies, enable the git hooks
just dev        # run the app with hot reload
just ci         # every check the pre-commit hook and CI run
just mini-app   # build the Mini App into mini-app/dist, as the Pages workflow does
just licenses   # collect third-party license texts for Settings → About, after a dependency changes
```

### Packaging

`just msix` makes a release build and packs it as an unsigned MSIX in `src-tauri/target/msix`; the Store signs it. To try the package locally, turn on Developer Mode in Windows, quit any running copy of the app, and run `just msix-install`; `just msix-uninstall` removes it. Start with Windows works only in the installed package.

`just build` makes the release build with an NSIS installer.

### Debug CLI

`just debug <command>` runs the core without the tray app, against your real player and bot. `just debug` alone lists the commands. To try it end to end:

1. `just debug sessions` lists the media sessions; `just debug watch` prints the track as it changes.
2. `just debug token` stores your bot token in Windows Credential Manager.
3. `just debug bind`: send `/start` to your bot and confirm it is you, then connect the bot in Telegram > Settings > Business > Chatbots with the right to edit the bio.
4. `just debug set-bio Hello` changes your bio; `just debug restore` puts your own back.
5. `just debug emoji-access`: the bot sends you an "Allow emoji status" button that opens the Mini App; allow it there. Then `just debug set-status <emoji-id> <minutes>` sets your emoji status.

`just` hands the arguments to PowerShell, which acts on `|`, expands `%VAR%` and drops `"`. For text with those, call the CLI directly: `cargo run --manifest-path src-tauri/Cargo.toml --example debug -- set-bio "A | B"`.

The state lives in `%APPDATA%\dev.lunarkbot.now-playing\state.json`. Stop the app before running `bind` or `emoji-access`: two programs polling the same bot make Telegram refuse one of them.

Contributor and agent rules: [AGENTS.md](AGENTS.md).

## License

[MIT](LICENSE). Third-party licenses are listed in the app under Settings → About.

Now Playing Status is not affiliated with Telegram.
