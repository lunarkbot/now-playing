# Now Playing Status task runner. `just` is a dev-only tool: cargo install just
# Run `just` with no arguments to list the recipes.

set windows-shell := ["powershell.exe", "-NoLogo", "-Command"]

# The Tauri backend is a single crate: recipes name its manifest so they work from any directory.
cargo_manifest := "src-tauri/Cargo.toml"

# Show all recipes.
default:
    @just --list

# One-time setup after cloning: install dependencies and enable the git hooks.
setup:
    pnpm install
    git config core.hooksPath .githooks

# Apply every mechanical fix: clippy, rustfmt, ESLint, Prettier. Review the diff afterwards.
fix:
    cargo clippy --manifest-path {{cargo_manifest}} --fix --all-targets --allow-dirty --allow-staged
    cargo fmt --manifest-path {{cargo_manifest}} --all
    pnpm exec eslint . --fix
    pnpm exec prettier --write .

# Format Rust and the frontend in place.
fmt:
    cargo fmt --manifest-path {{cargo_manifest}} --all
    pnpm exec prettier --write .

# Verify Rust formatting.
fmt-check:
    cargo fmt --manifest-path {{cargo_manifest}} --all --check

# Clippy over every target; warnings fail.
lint:
    cargo clippy --manifest-path {{cargo_manifest}} --all-targets -- -D warnings

# Rust tests.
test:
    cargo test --manifest-path {{cargo_manifest}}

# Type-check the app, the Mini App, then the Vite configs and `tools/`, which neither covers.
fe-typecheck:
    pnpm exec tsc --noEmit
    pnpm exec tsc --noEmit -p mini-app
    pnpm exec tsc --noEmit -p tsconfig.node.json

# ESLint; warnings fail.
fe-lint:
    pnpm exec eslint . --max-warnings 0

# Verify Prettier formatting.
fe-format-check:
    pnpm exec prettier --check .

# Frontend tests and repository invariants. Finding no tests is a failure.
fe-test:
    pnpm exec vitest run

# Repository invariants alone, for a commit with no frontend file in it.
invariants:
    pnpm exec vitest run tools

# Regenerate the app icons from src-tauri/icons/icon.svg, keeping only what Windows uses, and
# the package's logos in src-tauri/msix/Assets.
[windows]
icons:
    pnpm exec tauri icon src-tauri/icons/icon.svg --output src-tauri/icons
    Remove-Item -Recurse -Force src-tauri/icons/android, src-tauri/icons/ios, src-tauri/icons/icon.icns, src-tauri/icons/StoreLogo.png, src-tauri/icons/64x64.png, src-tauri/icons/Square*Logo.png
    node tools/icons/store-assets.ts

# Regenerate the tray icons from their SVG masters in src-tauri/icons/tray: one .ico per
# master, with the 16, 20, 24, 32 and 48 px frames the tray picks from by display scale.
[windows]
tray-icons:
    foreach ($svg in Get-ChildItem src-tauri/icons/tray/*.svg) { $frames = Join-Path $env:TEMP "now-playing-$($svg.BaseName)"; pnpm exec tauri icon $svg.FullName --output $frames --png '16,20,24,32,48' | Out-Null; if ($LASTEXITCODE) { exit $LASTEXITCODE }; node tools/icons/pack-ico.ts (Join-Path $svg.DirectoryName "$($svg.BaseName).ico") (16, 20, 24, 32, 48 | ForEach-Object { Join-Path $frames "$($_)x$($_).png" }); if ($LASTEXITCODE) { exit $LASTEXITCODE }; Remove-Item -Recurse -Force $frames }

# Run the app with hot reload.
dev:
    pnpm exec tauri dev

# Debug CLI over the core, against a real player and bot: `just debug sessions`. `just debug` lists the commands.
# `--%` keeps `(Remix)` or `#1` in a bio as text, but PowerShell still acts on `|`, expands
# `%VAR%` and drops `"`. For such text, run `cargo run --example debug -- …` directly.
debug *args:
    cargo run --quiet --manifest-path {{cargo_manifest}} --example debug --% -- {{args}}

# Collect the license texts of every shipped crate and npm package for the About page, after
# a dependency changes. A test fails until it has run.
licenses:
    node tools/licenses/update.ts

# Build the Mini App into mini-app/dist, as the Pages workflow does.
mini-app:
    pnpm run mini-app:build

# Release build with the installer.
build:
    pnpm exec tauri build

# Release build packed as an MSIX in src-tauri/target/msix, unsigned: the Store signs it.
[windows]
msix:
    pnpm exec tauri build --no-bundle
    node tools/msix/pack.ts

# Install the layout `just msix` left, for testing; needs Developer Mode. Quit the dev app
# first: a second copy only hands over to the one running.
[windows]
msix-install:
    Add-AppxPackage -Register src-tauri/target/msix/layout/AppxManifest.xml

# Remove the test install.
[windows]
msix-uninstall:
    Get-AppxPackage lunarkbot.dev.NowPlayingStatus | Remove-AppxPackage

# The full gate: every check, unconditionally.
ci: fmt-check lint test fe-lint fe-format-check fe-typecheck fe-test
