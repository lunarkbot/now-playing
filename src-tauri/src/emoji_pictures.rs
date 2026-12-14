//! Still pictures of custom emoji for the windows: fetched from Telegram in Rust, kept in the
//! app data and served on the [`SCHEME`] protocol, so the file URL, which carries the bot
//! token, never reaches a window.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::sync::Semaphore;

use tauri::http::header::{CONTENT_TYPE, HeaderValue};
use tauri::http::{Response, StatusCode};

use crate::state::{StateError, app_data_dir};
use crate::telegram::{Bot, CustomEmojiId, Sticker, TelegramError};
use crate::token::{BotToken, TokenError};

/// The protocol the windows load pictures from, as `http://emoji.localhost/<id>` on Windows.
pub const SCHEME: &str = "emoji";

/// The folder under the app data that keeps the pictures, one file per emoji id.
const CACHE_DIR: &str = "emoji";

/// How many pictures are fetched at once: a set seen for the first time asks for all of them,
/// three calls each, and Telegram rate limits the bot as a whole.
static FETCHES: Semaphore = Semaphore::const_new(4);

/// Numbers the files being written, so two writes of one picture never share one.
static PARTS: AtomicU64 = AtomicU64::new(0);

/// No picture could be had.
#[derive(Debug, thiserror::Error)]
enum PictureError {
    #[error("no bot token is stored")]
    NoToken,
    #[error("Telegram has no still picture of this emoji")]
    NoPicture,
    #[error("the file is no picture a window can show")]
    NotAPicture,
    #[error(transparent)]
    Token(#[from] TokenError),
    #[error(transparent)]
    Telegram(#[from] TelegramError),
    #[error(transparent)]
    State(#[from] StateError),
}

/// Answers a window's request for `path` (`/<custom emoji id>`): the picture, or 404 while
/// there is none, which leaves the stand-in tile.
pub async fn respond(path: &str) -> Response<Vec<u8>> {
    // Only digits pass, so the id is safe as a file name.
    let Ok(id) = CustomEmojiId::parse(path.trim_start_matches('/')) else {
        return empty(StatusCode::BAD_REQUEST);
    };
    let picture = match app_data_dir() {
        Ok(dir) => picture(&dir.join(CACHE_DIR), &id, fetch(&id)).await,
        Err(error) => Err(error.into()),
    };
    match picture {
        Ok((bytes, kind)) => {
            let mut response = Response::new(bytes);
            response
                .headers_mut()
                .insert(CONTENT_TYPE, HeaderValue::from_static(kind));
            response
        }
        Err(error) => {
            eprintln!("no picture for emoji {}: {error}", id.as_str());
            empty(StatusCode::NOT_FOUND)
        }
    }
}

fn empty(status: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = status;
    response
}

/// The picture of `id` and its content type: kept in `dir`, else from `fetched`, which is
/// kept for the next time once it proves a picture.
async fn picture(
    dir: &Path,
    id: &CustomEmojiId,
    fetched: impl Future<Output = Result<Vec<u8>, PictureError>>,
) -> Result<(Vec<u8>, &'static str), PictureError> {
    let kept = dir.join(id.as_str());
    if let Some(picture) = read_kept(&kept) {
        return Ok(picture);
    }
    // Never closed. A request for the same picture that waited here finds it kept.
    let _permit = FETCHES.acquire().await.ok();
    if let Some(picture) = read_kept(&kept) {
        return Ok(picture);
    }
    let bytes = fetched.await?;
    let kind = content_type(&bytes).ok_or(PictureError::NotAPicture)?;
    if let Err(error) = keep(dir, &kept, &bytes) {
        eprintln!(
            "could not keep the picture of emoji {}: {error}",
            id.as_str()
        );
    }
    Ok((bytes, kind))
}

fn read_kept(path: &Path) -> Option<(Vec<u8>, &'static str)> {
    let bytes = std::fs::read(path).ok()?;
    let kind = content_type(&bytes)?;
    Some((bytes, kind))
}

/// Writes `bytes` to `path` whole or not at all: a window could read a half-written file.
fn keep(dir: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut part = path.as_os_str().to_owned();
    part.push(format!(".{}.part", PARTS.fetch_add(1, Ordering::Relaxed)));
    let part = PathBuf::from(part);
    let kept = std::fs::write(&part, bytes).and_then(|()| std::fs::rename(&part, path));
    if kept.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    kept
}

/// Fetches the picture of `id` with the stored token's bot.
async fn fetch(id: &CustomEmojiId) -> Result<Vec<u8>, PictureError> {
    let token = BotToken::load()?.ok_or(PictureError::NoToken)?;
    fetch_with(&Bot::new(&token)?, id).await
}

async fn fetch_with(bot: &Bot, id: &CustomEmojiId) -> Result<Vec<u8>, PictureError> {
    let stickers = bot
        .get_custom_emoji_stickers(std::slice::from_ref(id))
        .await?;
    let file_id = stickers
        .iter()
        .find(|sticker| sticker.custom_emoji_id.as_ref() == Some(id))
        .and_then(Sticker::picture)
        .ok_or(PictureError::NoPicture)?;
    let path = bot
        .get_file(file_id)
        .await?
        .file_path
        .ok_or(PictureError::NoPicture)?;
    Ok(bot.download(&path).await?)
}

/// The content type of a picture a window can show, told by its first bytes; `None` for
/// anything else, such as an animated sticker's TGS.
fn content_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.get(..4) == Some(b"RIFF".as_slice()) && bytes.get(8..12) == Some(b"WEBP".as_slice()) {
        Some("image/webp")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else {
        None
    }
}

//region Unit Tests
#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests fail loudly on a bad fixture"
)]
mod tests {
    use super::*;
    use crate::telegram::fake_api;

    const WEBP: &[u8] = b"RIFF\x04\x00\x00\x00WEBPVP8 ";
    const ID: &str = "5368324170671202286";

    fn id() -> CustomEmojiId {
        CustomEmojiId::parse(ID).unwrap()
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("now-playing-tests")
            .join(format!("pictures-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn sticker(fields: &'static str) -> (&'static str, &'static str) {
        ("getCustomEmojiStickers", fields)
    }

    const GET_FILE: (&str, &str) = (
        "getFile",
        r#"{"ok":true,"result":{"file_id":"f","file_unique_id":"u","file_path":"stickers/file_0.webp"}}"#,
    );

    #[test]
    fn only_pictures_a_window_shows_have_a_content_type() {
        assert_eq!(content_type(WEBP), Some("image/webp"));
        assert_eq!(content_type(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(content_type(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        // A TGS is gzip; a refusal is JSON; a short RIFF is no WebP.
        assert_eq!(content_type(&[0x1F, 0x8B, 0x08]), None);
        assert_eq!(content_type(br#"{"ok":false}"#), None);
        assert_eq!(content_type(b"RIFF"), None);
    }

    #[tokio::test]
    async fn a_kept_picture_is_served_without_asking_telegram() {
        let dir = scratch("kept");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(ID), WEBP).unwrap();
        let fetched = async { Err(PictureError::NoToken) };
        let (bytes, kind) = picture(&dir, &id(), fetched).await.unwrap();
        assert_eq!((bytes.as_slice(), kind), (WEBP, "image/webp"));
    }

    #[tokio::test]
    async fn a_fetched_picture_is_kept_and_anything_else_is_not() {
        let dir = scratch("fetched");
        let fetched = async { Ok(b"{\"ok\":false}".to_vec()) };
        let refused = picture(&dir, &id(), fetched).await;
        assert!(
            matches!(refused, Err(PictureError::NotAPicture)),
            "{refused:?}"
        );
        assert!(!dir.join(ID).exists(), "kept what is no picture");

        let fetched = async { Ok(WEBP.to_vec()) };
        picture(&dir, &id(), fetched).await.unwrap();
        assert_eq!(std::fs::read(dir.join(ID)).unwrap(), WEBP);
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(left.len(), 1, "a partial file was left behind");
    }

    #[tokio::test]
    async fn a_static_emoji_is_shown_by_its_own_file() {
        let api = fake_api::serve(&[
            sticker(
                r#"{"ok":true,"result":[{"file_id":"own","is_animated":false,"is_video":false,"thumbnail":{"file_id":"thumb"},"custom_emoji_id":"5368324170671202286"}]}"#,
            ),
            GET_FILE,
            ("file_0.webp", "RIFF\u{4}\0\0\0WEBPVP8 "),
        ]);
        assert_eq!(fetch_with(&api.bot, &id()).await.unwrap(), WEBP);
        let (_, asked) = &api.calls()[1];
        assert_eq!(asked, r#"{"file_id":"own"}"#);
    }

    #[tokio::test]
    async fn an_animated_emoji_is_shown_by_its_thumbnail_or_not_at_all() {
        let api = fake_api::serve(&[
            sticker(
                r#"{"ok":true,"result":[{"file_id":"own","is_animated":true,"is_video":false,"thumbnail":{"file_id":"thumb"},"custom_emoji_id":"5368324170671202286"}]}"#,
            ),
            GET_FILE,
            ("file_0.webp", "RIFF\u{4}\0\0\0WEBPVP8 "),
        ]);
        fetch_with(&api.bot, &id()).await.unwrap();
        let (_, asked) = &api.calls()[1];
        assert_eq!(asked, r#"{"file_id":"thumb"}"#);

        let api = fake_api::serve(&[sticker(
            r#"{"ok":true,"result":[{"file_id":"own","is_animated":false,"is_video":true,"custom_emoji_id":"5368324170671202286"}]}"#,
        )]);
        let shown = fetch_with(&api.bot, &id()).await;
        assert!(matches!(shown, Err(PictureError::NoPicture)), "{shown:?}");
    }

    #[tokio::test]
    async fn an_emoji_telegram_does_not_know_has_no_picture() {
        let api = fake_api::serve(&[sticker(r#"{"ok":true,"result":[]}"#)]);
        let shown = fetch_with(&api.bot, &id()).await;
        assert!(matches!(shown, Err(PictureError::NoPicture)), "{shown:?}");
    }

    #[tokio::test]
    async fn a_request_for_anything_but_an_id_is_refused() {
        for path in ["/..%2Fstate.json", "/../state.json", "/0", "/abc"] {
            assert_eq!(
                respond(path).await.status(),
                StatusCode::BAD_REQUEST,
                "{path}"
            );
        }
    }
}
//endregion
