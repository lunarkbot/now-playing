//! Now Playing Status: shows the music playing on this PC in the user's Telegram status.

pub mod listening;
pub mod media;
pub mod profile;
pub mod state;
pub mod telegram;
pub mod token;
pub mod updates;

/// Builds the Tauri application and runs its event loop until the app exits.
pub fn run() {
    #[expect(
        clippy::disallowed_methods,
        reason = "tauri::generate_context! expands to .unwrap() / .expect() that cannot be rewritten"
    )]
    let context = tauri::generate_context!();

    if let Err(error) = tauri::Builder::default().run(context) {
        eprintln!("Now Playing Status failed to start: {error}");
        std::process::exit(1);
    }
}
