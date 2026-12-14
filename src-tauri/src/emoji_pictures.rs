//! Pictures and animations of custom emoji for the windows: fetched from Telegram in Rust,
//! kept in the app data and served on the [`SCHEME`] protocol, so the file URL, which carries
//! the bot token, never reaches a window.

use std::future::Future;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::sync::Semaphore;

use flate2::read::GzDecoder;
use tauri::http::header::{ACCESS_CONTROL_ALLOW_ORIGIN, CONTENT_TYPE, HeaderValue};
use tauri::http::{Response, StatusCode};

use crate::state::{StateError, app_data_dir};
use crate::telegram::{Bot, CustomEmojiId, Sticker, TelegramError};
use crate::token::{BotToken, TokenError};

/// The protocol the windows load pictures from, as `http://emoji.localhost/<id>` on Windows,
/// and animations, as `…/<id>.animation`.
pub const SCHEME: &str = "emoji";

/// What an animation's address adds to the emoji id, and its kept file to the id.
const ANIMATION: &str = ".animation";

/// The largest Lottie JSON a TGS may unpack to: a few hundred kilobytes is usual, and a
/// small TGS can unpack to gigabytes.
const MAX_LOTTIE_BYTES: u64 = 2 * 1024 * 1024;

/// What a window is served: the bytes and their content type.
type Served = (Vec<u8>, &'static str);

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
    #[error("the file is no picture or animation a window can show")]
    NotAPicture,
    #[error(transparent)]
    Token(#[from] TokenError),
    #[error(transparent)]
    Telegram(#[from] TelegramError),
    #[error(transparent)]
    State(#[from] StateError),
}

/// Answers a window's request for `path`: `/<custom emoji id>` the picture, `/<id>.animation`
/// the animation. 404 while there is none: the picture, or the stand-in tile, stays.
pub async fn respond(path: &str) -> Response<Vec<u8>> {
    let name = path.trim_start_matches('/');
    let (text, animated) = match name.strip_suffix(ANIMATION) {
        Some(text) => (text, true),
        None => (name, false),
    };
    // Only digits pass, so the id is safe as a file name.
    let Ok(id) = CustomEmojiId::parse(text) else {
        return response(StatusCode::BAD_REQUEST, None);
    };
    let served = match app_data_dir() {
        Ok(dir) if animated => animation(&dir.join(CACHE_DIR), &id, fetch_animation(&id)).await,
        Ok(dir) => picture(&dir.join(CACHE_DIR), &id, fetch(&id))
            .await
            .map(Some),
        Err(error) => Err(error.into()),
    };
    match served {
        Ok(Some(served)) => response(StatusCode::OK, Some(served)),
        Ok(None) => response(StatusCode::NOT_FOUND, None),
        Err(error) => {
            eprintln!("nothing to show of emoji {}: {error}", id.as_str());
            response(StatusCode::NOT_FOUND, None)
        }
    }
}

fn response(status: StatusCode, served: Option<Served>) -> Response<Vec<u8>> {
    let (bytes, kind) = served.unwrap_or_default();
    let mut response = Response::new(bytes);
    *response.status_mut() = status;
    let headers = response.headers_mut();
    if !kind.is_empty() {
        headers.insert(CONTENT_TYPE, HeaderValue::from_static(kind));
    }
    // A window reads an animation with `fetch` from its own origin. Only this app's windows
    // can reach the scheme at all.
    headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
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

/// The animation of `id`: kept in `dir`, else from `fetched`, which is kept once it proves
/// one. `None` for an emoji that does not move, kept as an empty file so it is asked once.
async fn animation(
    dir: &Path,
    id: &CustomEmojiId,
    fetched: impl Future<Output = Result<Option<Vec<u8>>, PictureError>>,
) -> Result<Option<Served>, PictureError> {
    let kept = dir.join(format!("{}{ANIMATION}", id.as_str()));
    if let Some(animation) = read_animation(&kept) {
        return Ok(animation);
    }
    // Never closed. A request for the same animation that waited here finds it kept.
    let _permit = FETCHES.acquire().await.ok();
    if let Some(animation) = read_animation(&kept) {
        return Ok(animation);
    }
    // Kept as fetched; an empty file stands for an emoji that does not move.
    let (bytes, served) = match fetched.await? {
        None => (Vec::new(), None),
        Some(bytes) => {
            let served = playable(&bytes).ok_or(PictureError::NotAPicture)?;
            (bytes, Some(served))
        }
    };
    if let Err(error) = keep(dir, &kept, &bytes) {
        eprintln!(
            "could not keep the animation of emoji {}: {error}",
            id.as_str()
        );
    }
    Ok(served)
}

/// What is kept at `path`: `Some(None)` for an emoji that does not move, `None` when nothing
/// usable is kept.
fn read_animation(path: &Path) -> Option<Option<Served>> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() {
        return Some(None);
    }
    playable(&bytes).map(Some)
}

/// What a window plays of a sticker's own file: a WebM as it is, a TGS unpacked to the Lottie
/// JSON it holds; `None` for anything else.
fn playable(bytes: &[u8]) -> Option<Served> {
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some((bytes.to_vec(), "video/webm"));
    }
    if !bytes.starts_with(&[0x1F, 0x8B]) {
        return None;
    }
    let mut json = Vec::new();
    GzDecoder::new(bytes)
        .take(MAX_LOTTIE_BYTES + 1)
        .read_to_end(&mut json)
        .ok()?;
    if json.len() as u64 > MAX_LOTTIE_BYTES {
        return None;
    }
    serde_json::from_slice::<Lottie>(&json).ok()?;
    Some((json, "application/json"))
}

/// What makes JSON a Lottie animation the player can open: its layers.
#[derive(serde::Deserialize)]
struct Lottie {
    #[expect(dead_code, reason = "read only to prove the field is there")]
    layers: Vec<serde::de::IgnoredAny>,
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
    let sticker = sticker(bot, id).await?;
    let file_id = sticker.picture().ok_or(PictureError::NoPicture)?;
    download(bot, file_id).await
}

/// Fetches the animation of `id` with the stored token's bot; `None` if it does not move.
async fn fetch_animation(id: &CustomEmojiId) -> Result<Option<Vec<u8>>, PictureError> {
    let token = BotToken::load()?.ok_or(PictureError::NoToken)?;
    fetch_animation_with(&Bot::new(&token)?, id).await
}

async fn fetch_animation_with(
    bot: &Bot,
    id: &CustomEmojiId,
) -> Result<Option<Vec<u8>>, PictureError> {
    let sticker = sticker(bot, id).await?;
    if !sticker.moves() {
        return Ok(None);
    }
    download(bot, &sticker.file_id).await.map(Some)
}

async fn sticker(bot: &Bot, id: &CustomEmojiId) -> Result<Sticker, PictureError> {
    bot.get_custom_emoji_stickers(std::slice::from_ref(id))
        .await?
        .into_iter()
        .find(|sticker| sticker.custom_emoji_id.as_ref() == Some(id))
        .ok_or(PictureError::NoPicture)
}

async fn download(bot: &Bot, file_id: &str) -> Result<Vec<u8>, PictureError> {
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

    fn gzip(bytes: &[u8]) -> Vec<u8> {
        use std::io::Write as _;
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    const WEBM: &[u8] = &[0x1A, 0x45, 0xDF, 0xA3, 0x9F, 0x42, 0x86, 0x81];

    #[test]
    fn a_webm_plays_as_it_is_and_a_tgs_as_its_lottie_json() {
        assert_eq!(playable(WEBM), Some((WEBM.to_vec(), "video/webm")));
        let lottie = br#"{"v":"5.5.2","fr":60,"layers":[]}"#;
        assert_eq!(
            playable(&gzip(lottie)),
            Some((lottie.to_vec(), "application/json"))
        );
    }

    #[test]
    fn nothing_else_plays() {
        assert_eq!(playable(&gzip(b"not json")), None);
        assert_eq!(playable(&gzip(br#"{"ok":false}"#)), None, "JSON, no Lottie");
        assert_eq!(playable(&gzip(b"[]")), None, "JSON, no Lottie");
        assert_eq!(playable(WEBP), None);
        assert_eq!(playable(&[0x1F, 0x8B, 0x08, 0x00]), None, "a cut-off gzip");
        // Unpacks past the limit; cut off at it, it would still read as JSON.
        let past = usize::try_from(MAX_LOTTIE_BYTES).unwrap() + 1;
        let bomb = gzip(format!(r#"{{"layers":[]}}{}"#, " ".repeat(past)).as_bytes());
        assert!(bomb.len() < 16 * 1024);
        assert_eq!(playable(&bomb), None);
    }

    #[tokio::test]
    async fn an_emoji_that_does_not_move_is_asked_about_once() {
        let dir = scratch("still-animation");
        let none = animation(&dir, &id(), async { Ok(None) }).await.unwrap();
        assert_eq!(none, None);
        let again = animation(&dir, &id(), async { Err(PictureError::NoToken) }).await;
        assert!(matches!(again, Ok(None)), "asked again: {again:?}");
    }

    #[tokio::test]
    async fn a_fetched_animation_is_kept_and_anything_else_is_not() {
        let dir = scratch("animation");
        // An empty download is no emoji that does not move.
        for unplayable in [WEBP.to_vec(), Vec::new()] {
            let refused = animation(&dir, &id(), async { Ok(Some(unplayable)) }).await;
            assert!(
                matches!(refused, Err(PictureError::NotAPicture)),
                "{refused:?}"
            );
            assert!(
                !dir.join(format!("{ID}{ANIMATION}")).exists(),
                "kept what plays not"
            );
        }

        let played = animation(&dir, &id(), async { Ok(Some(WEBM.to_vec())) }).await;
        assert_eq!(played.unwrap(), Some((WEBM.to_vec(), "video/webm")));
        let kept = animation(&dir, &id(), async { Err(PictureError::NoToken) }).await;
        assert_eq!(kept.unwrap(), Some((WEBM.to_vec(), "video/webm")));
    }

    #[tokio::test]
    async fn an_animated_emoji_plays_its_own_file_and_a_still_one_nothing() {
        let api = fake_api::serve(&[
            sticker(
                r#"{"ok":true,"result":[{"file_id":"own","is_animated":true,"is_video":false,"thumbnail":{"file_id":"thumb"},"custom_emoji_id":"5368324170671202286"}]}"#,
            ),
            GET_FILE,
            ("file_0.webp", "RIFF"),
        ]);
        fetch_animation_with(&api.bot, &id()).await.unwrap();
        let (_, asked) = &api.calls()[1];
        assert_eq!(asked, r#"{"file_id":"own"}"#);

        let api = fake_api::serve(&[sticker(
            r#"{"ok":true,"result":[{"file_id":"own","is_animated":false,"is_video":false,"custom_emoji_id":"5368324170671202286"}]}"#,
        )]);
        assert_eq!(fetch_animation_with(&api.bot, &id()).await.unwrap(), None);
        assert_eq!(api.methods(), ["getCustomEmojiStickers"]);
    }

    #[tokio::test]
    async fn a_request_for_anything_but_an_id_is_refused() {
        for path in [
            "/..%2Fstate.json",
            "/../state.json",
            "/0",
            "/abc",
            "/1.animation.animation",
            "/.animation",
        ] {
            assert_eq!(
                respond(path).await.status(),
                StatusCode::BAD_REQUEST,
                "{path}"
            );
        }
    }
}
//endregion
