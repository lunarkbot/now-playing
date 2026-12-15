//! Commands of the About page.

use serde::Deserialize;

use crate::browser::{self, BrowserError};

/// A page the About tab links to. The window names one, never an address: a URL taken
/// from the window would let it open anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Link {
    Source,
    Privacy,
    Impressum,
}

impl Link {
    const fn url(self) -> &'static str {
        match self {
            Self::Source => "https://github.com/lunarkbot/now-playing",
            Self::Privacy => "https://lunarkbot.github.io/now-playing/privacy/",
            Self::Impressum => "https://lunarkbot.dev/en/impressum/",
        }
    }
}

/// Opens `link` in the user's browser.
///
/// # Errors
///
/// [`BrowserError`] if the browser could not be started.
#[tauri::command]
pub async fn open_link(link: Link) -> Result<(), BrowserError> {
    browser::open(link.url().to_owned()).await
}

//region Unit Tests
#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests fail loudly on a bad fixture"
)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_links_the_window_names() {
        let links: Vec<Link> =
            serde_json::from_str(r#"["source", "privacy", "impressum"]"#).unwrap();
        assert_eq!(links, [Link::Source, Link::Privacy, Link::Impressum]);
    }

    #[test]
    fn refuses_an_address() {
        assert!(serde_json::from_str::<Link>(r#""https://example.com""#).is_err());
    }
}
//endregion
