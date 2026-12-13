# Now Playing Status

Shows what you're listening to in your Telegram status. A Windows tray app that runs locally.

> **Status:** early development. Nothing works end to end yet.

## How it will work

- Reads the current track from Windows media sessions, only from the players you allow (Spotify by default).
- Writes it to your Telegram bio, and sets a music emoji status, through **your own** Telegram bot.
- Runs on your PC. There is no server in between: your bot token stays in the Windows Credential Manager, and the app talks to `api.telegram.org` and nothing else.

Requires Windows 10 or 11 and Telegram Premium.

## Development

Prerequisites: [Rust](https://rustup.rs) (the version in `rust-toolchain.toml` installs itself), Node.js 24, [pnpm](https://pnpm.io), [just](https://github.com/casey/just), and the [Tauri prerequisites for Windows](https://v2.tauri.app/start/prerequisites/).

```powershell
just setup   # install dependencies, enable the git hooks
just dev     # run the app with hot reload
just ci      # every check the pre-commit hook and CI run
just mini-app   # build the Mini App into mini-app/dist, as the Pages workflow does
```

### Debug CLI

`just debug <command>` runs the core without the tray app, against your real player and bot. `just debug` alone lists the commands. To try it end to end:

1. `just debug sessions` lists the media sessions; `just debug watch` prints the track as it changes.
2. `just debug token` stores your bot token in Windows Credential Manager.
3. `just debug bind`: send `/start` to your bot and confirm it is you, then connect the bot in Telegram > Settings > Telegram Business > Chatbots with the right to edit the bio.
4. `just debug set-bio Hello` changes your bio; `just debug restore` puts your own back.
5. `just debug emoji-access`: the bot sends you an "Allow emoji status" button that opens the Mini App; allow it there. Then `just debug set-status <emoji-id> <minutes>` sets your emoji status.

`just` hands the arguments to PowerShell, which acts on `|`, expands `%VAR%` and drops `"`. For text with those, call the CLI directly: `cargo run --manifest-path src-tauri/Cargo.toml --example debug -- set-bio "A | B"`.

The state lives in `%APPDATA%\dev.lunarkbot.now-playing\state.json`. Stop the app before running `bind` or `emoji-access`: two programs polling the same bot make Telegram refuse one of them.

Contributor and agent rules: [AGENTS.md](AGENTS.md).

## License

[MIT](LICENSE)
