# Now Playing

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
```

Contributor and agent rules: [AGENTS.md](AGENTS.md).

## License

[MIT](LICENSE)
