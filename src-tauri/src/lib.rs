//! Now Playing: shows the music playing on this PC in the user's Telegram status.

/// Builds the Tauri application and runs its event loop until the app exits.
#[expect(
    clippy::disallowed_methods,
    reason = "tauri::generate_context! expands to .unwrap() / .expect() that cannot be rewritten"
)]
pub fn run() {
    if let Err(error) = tauri::Builder::default().run(tauri::generate_context!()) {
        eprintln!("Now Playing failed to start: {error}");
        std::process::exit(1);
    }
}
