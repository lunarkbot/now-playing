//! The user's default browser.

use std::process::Command;

use serde::{Serialize, Serializer};
use tauri::async_runtime;

/// Windows could not start the browser.
#[derive(Debug, thiserror::Error)]
pub enum BrowserError {
    #[error("could not start the browser: {0}")]
    Start(#[from] std::io::Error),
    #[error("could not start the browser: {0}")]
    Task(#[from] tauri::Error),
}

impl Serialize for BrowserError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

/// Opens `url` in the user's default browser.
///
/// # Errors
///
/// [`BrowserError`] if Explorer could not be started.
pub async fn open(url: String) -> Result<(), BrowserError> {
    // Explorer hands a URL to its default handler. Its exit code is 1 even when it did.
    async_runtime::spawn_blocking(move || Command::new("explorer.exe").arg(url).status()).await??;
    Ok(())
}
