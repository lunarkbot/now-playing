# AGENTS.md

Rules for AI agents (and humans) working in this repository. Read it in full before changing anything. It is the only agent-rules file here: do not add `CLAUDE.md`, `.cursorrules` or similar.

## 1. Project

**Now Playing Status** is a Windows tray app that shows the music playing on the user's PC in their Telegram status.

- It reads the current track from Windows media sessions (SMTC), only from apps on the user's allow-list.
- It writes to Telegram through the user's **own** bot: the bio through a Telegram Business connection, the emoji status through a permission granted once in a Mini App.
- It runs locally. There is no server of ours; every user runs their own instance with their own bot.
- `mini-app/` is a static page on GitHub Pages that asks for the emoji-status permission. It holds no secrets.

**Stack:** Tauri 2 (Rust, edition 2024) + React + TypeScript, built with Vite, managed with pnpm. Windows only.

**Language:** everything in the repository is English (US): code, comments, UI text, docs, commit messages.

## 2. Hard rules

### 2.1. Read before you write

Do not invent file paths, types or dependency versions. Before proposing a change, read the files it touches and check `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` for what is already installed and how it is configured. If a file is not visible to you, say so.

### 2.2. Strong typing, no escape hatches

**TypeScript**

- No `any`, explicit or implicit. An unknown shape is `unknown` and gets narrowed.
- No `@ts-ignore`, `@ts-expect-error` or `@ts-nocheck`. No non-null `!` to silence a nullability the code has not ruled out.
- No `as` to make two shapes agree. A genuine widening at a boundary carries a comment saying why the value cannot be typed instead.
- Data crossing a trust boundary (a file, a network response) is parsed by a validator that returns a typed value or an error, never asserted.

**Rust**

- No `unwrap()` / `expect()` outside tests: `clippy::unwrap_used`, `clippy::expect_used` and `disallowed_methods` deny them.
- No `unsafe`: `unsafe_code` is denied. Adding one is a discussion, not a commit. The one agreed exception: `src-tauri/src/power.rs` registers for the sleep notification (`PowerRegisterSuspendResumeNotification`, which Tauri and WinRT do not offer), in a single `unsafe` call under `#[expect(unsafe_code, reason = "…")]`.
- A lint is silenced with `#[expect(lint, reason = "…")]`, never `#[allow]`: an expectation fails once the lint stops firing.
- Errors are `thiserror` enums. No `anyhow`.
- External payloads (Bot API responses) deserialize into typed structs through `serde`, never into `serde_json::Value` probed by key.

**Enforced.** ESLint runs `typescript-eslint` `strictTypeChecked` + `stylisticTypeChecked` with `--max-warnings 0`; both tsconfigs set every strict flag; clippy runs with `-D warnings`. Do not relax any of it. A rule a change cannot satisfy is a conversation about the change.

### 2.3. Comments: short, and only where they stop a mistake

Write a comment only for:

- **a hazard** — touching this breaks something that will not fail loudly;
- **a non-obvious choice** — the obvious alternative is wrong and someone will try it;
- **an outside constraint** — a platform behavior, an API quirk;
- **a load-bearing oddity** — code that looks removable and is not.

One to three lines. State the rule, then stop. Never put history, ticket or milestone numbers, rejected alternatives or a restatement of the code in a comment. A comment that has become wrong is deleted or fixed in the same change. Prefer code over commentary: an enum instead of a list of legal combinations, a named constant instead of a commented number.

Public items carry a one-sentence summary on the first line of their doc comment. A Rust `pub fn` returning `Result` has an `# Errors` section; a TypeScript export that throws has `@throws`.

`TODO` comments are not committed. Open work lives in issues. Code never cites this file: it states the reason itself.

### 2.4. No premature abstraction

No machinery for callers that do not exist yet: no trait or generic until a second implementation is in sight, no setting without the behavior that reacts to it, no dependency the current change does not use.

### 2.5. Tests cover what can be wrong quietly

- Test what fails silently: parsing across the Tauri bridge and the Bot API, error mapping, the allow-list filter, restoring the user's own bio and status, time and expiry math.
- A bug fix arrives with the test that reproduces it, seen to fail first.
- A guard is tested by breaking it: disable the check, watch the suite go red, restore it.
- What cannot be unit tested (a running tray app, a real Telegram account) is a written manual check in the pull request, never a check that claims to have run.
- Coverage is not a goal. Do not test what the type checker already refuses.

Rust unit tests go at the bottom of the file:

```rust
//region Unit Tests
#[cfg(test)]
mod tests {
    use super::*;
}
//endregion
```

### 2.6. Privacy

- No analytics, metrics, telemetry or crash reporting, and no dependency that sends any.
- The app talks to `api.telegram.org` and nothing else. The `host-budget` invariant enforces it.
- The bot token lives in the OS keyring, never in a file, a log or the frontend.
- The app reads only media sessions of apps on the user's allow-list.

## 3. Dependencies

- **Every addition needs a reason** that survives "what breaks if we just don't?", works with **Tauri 2** and stable Rust on Windows, and sends no telemetry.
- **Lockfiles are committed**: `pnpm-lock.yaml` and `src-tauri/Cargo.lock`.
- **New versions are quarantined for 3 days.** pnpm enforces it through `minimumReleaseAge` in `pnpm-workspace.yaml` and resolves to the newest version old enough on its own. Cargo has no such setting: after `cargo update`, check the publish dates of what changed and hold back anything younger than 3 days with `cargo update -p <crate> --precise <version>`.
- **Do not lower `minimumReleaseAge`, unset `blockExoticSubdeps` or blanket-approve `allowBuilds`** to unblock an install. A version genuinely needed early gets a scoped `minimumReleaseAgeExclude` entry with a sentence saying why.
- A vulnerable transitive dependency is pinned with a scoped `overrides` entry naming the advisory, removed once the parent ships the fix.
- **TypeScript stays on `~6.0`** until `typescript-eslint` declares support for 7 in its peer range.
- **Rust is pinned** in `rust-toolchain.toml`. A crate that needs a newer `rustc` is a deliberate toolchain bump.

## 4. Layout

```
now-playing/
├── AGENTS.md, README.md, LICENSE
├── justfile                  ← task runner; `just ci` is the full gate
├── .githooks/pre-commit      ← change-aware gate; enable with `just setup`
├── package.json, pnpm-workspace.yaml, pnpm-lock.yaml
├── eslint.config.js, tsconfig.json, tsconfig.node.json, vite.config.ts
├── rust-toolchain.toml, rustfmt.toml, clippy.toml
├── index.html
├── .github/workflows/        ← CI (`just ci`), Mini App deployment to Pages
├── src/                      ← frontend (React + TypeScript)
├── mini-app/                 ← Mini App: one static page, TypeScript, its own Vite build
├── src-tauri/                ← backend (Rust): Cargo.toml, tauri.conf.json, capabilities/, src/,
│                               examples/debug.rs (debug CLI, `just debug`),
│                               msix/ (package manifest and logos, `just msix`)
└── tools/                    ← invariants/ (repository checks, run by Vitest), icons/, msix/ and
                                licenses/ (scripts behind `just icons`, `just tray-icons`,
                                `just msix`, `just licenses`)
```

Only `AGENTS.md`, `README.md` and `LICENSE` live at the root as documents.

### Conventions

- New Tauri commands go in `src-tauri/src/commands/<area>.rs` and are registered in `generate_handler!` in `src-tauri/src/lib.rs`.
- Command arguments are camelCase on the JS side; Tauri maps them to snake_case. No `rename_all`.
- Network, secrets, timers and anything that outlives a window live in Rust. The frontend lays out, formats and sends the user's input as commands. It opens no file and no store.
- Platform code sits behind `#[cfg(windows)]`.

## 5. Build invariants

Every promise the project makes about itself is enforced by `just ci` or it is decoration. A check fails the build; none of them warns.

**Toolchain:** `cargo fmt --check`, `clippy --all-targets -D warnings`, `cargo test`, ESLint `--max-warnings 0`, `prettier --check`, `tsc --noEmit` over the app and over `vite.config.ts` + `tools/`, Vitest. Finding no tests is a failure: do not add `--passWithNoTests`.

**Repository invariants** (`tools/invariants/`; the notices check in `tools/licenses/`):

| Invariant              | Fails on                                                                                        |
| :--------------------- | :---------------------------------------------------------------------------------------------- |
| `command-registration` | a `#[command]` missing from `generate_handler!`, or an `invoke('…')` no registered command answers |
| `host-budget`          | an outbound host in shipped code or config that is not in `tools/invariants/budgets.ts`          |
| `capability-budget`    | a permission in `src-tauri/capabilities/*.json` that is not in `tools/invariants/budgets.ts`     |
| `third-party notices`  | `src/settings/notices/third-party.json` out of step with the lockfiles (run `just licenses`), or a shipped package with no license text |

Each list entry carries its reason. The lists grow by reviewed addition, never by a bypass flag, an env var or a comment.

## 6. Workflow

- `just setup` once after cloning: points git at `.githooks/`.
- `just ci` before every commit; the pre-commit hook runs the relevant part of it.
- `just fix` applies the mechanical fixes (clippy, rustfmt, ESLint, Prettier).
- Formatting: `.editorconfig` is authoritative (4 spaces, LF, UTF-8); Prettier with single quotes in TS and double quotes in JSX attributes.
- Work is committed to `develop`; a `feature/…` branch only when the owner asks for one. `main` only takes a PR from `develop`: a push to it can publish the Mini App.
- Commits follow Conventional Commits: `feat(tray): …`, `fix(telegram): …`, `chore(deps): …`.
