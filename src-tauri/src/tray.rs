//! The tray icon: its shape follows the engine's status, its color the taskbar theme.

use std::io::{self, Cursor};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ico::IconDir;
use tauri::async_runtime;
use tauri::image::Image;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Runtime};
use tokio::sync::watch;
use tokio::time::MissedTickBehavior;

use crate::flyout;
use crate::listening::Status;
use crate::snapshot::Snapshot;

const TRAY_ID: &str = "main";
const TOOLTIP: &str = "Now Playing Status";

/// How often the taskbar theme and the display scale are read again: no event reports either.
const LOOK_POLL: Duration = Duration::from_secs(2);

/// The tray icon side at 100 % display scale, in pixels.
const BASE_SIDE: f64 = 16.0;

const PERSONALIZE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

/// The taskbar's theme, which the glyph color follows rather than the app's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Taskbar {
    Light,
    Dark,
}

/// What the icon shows.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    status: Status,
    taskbar: Taskbar,
    scale: f64,
}

/// Creates the tray icon and keeps it in step with the engine's status.
///
/// # Errors
///
/// A [`tauri::Error`] if the tray icon cannot be created.
pub fn create<R: Runtime>(
    app: &AppHandle<R>,
    mut snapshot: watch::Receiver<Snapshot>,
) -> tauri::Result<()> {
    let first = look(app, snapshot.borrow().status);
    // Only the app keeps the tray icon: the copy that drops last removes it from the
    // taskbar, and a copy kept here would outlive the exit and leave a dead icon behind.
    TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(TOOLTIP)
        .icon(icon(first)?)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
            {
                flyout::toggle(tray.app_handle(), rect);
            }
        })
        .build(app)?;
    let shown = Arc::new(Mutex::new(first));
    let app = app.clone();
    async_runtime::spawn(async move {
        let mut poll = tokio::time::interval(LOOK_POLL);
        poll.set_missed_tick_behavior(MissedTickBehavior::Delay);
        // The status stops changing once the engine has ended; the theme still changes.
        let mut following = true;
        loop {
            tokio::select! {
                changed = snapshot.changed(), if following => following = changed.is_ok(),
                _ = poll.tick() => {}
            }
            let current = snapshot.borrow().status;
            let (main, shown) = (app.clone(), Arc::clone(&shown));
            // The tray icon is not thread-safe, and reading the monitor from here would block
            // this worker on the main thread: both happen there.
            if app
                .run_on_main_thread(move || refresh(&main, current, &shown))
                .is_err()
            {
                return;
            }
        }
    });
    Ok(())
}

/// Shows the icon for `status` if it differs from the one `shown`. Main thread only.
fn refresh<R: Runtime>(app: &AppHandle<R>, status: Status, shown: &Mutex<Look>) {
    let next = look(app, status);
    let mut shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
    if *shown == next {
        return;
    }
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    match icon(next).and_then(|image| tray.set_icon(Some(image))) {
        Ok(()) => *shown = next,
        // Not recorded as shown, so the next poll tries again.
        Err(error) => eprintln!("could not update the tray icon: {error}"),
    }
}

fn look<R: Runtime>(app: &AppHandle<R>, status: Status) -> Look {
    let scale = app
        .primary_monitor()
        .ok()
        .flatten()
        .map_or(1.0, |monitor| monitor.scale_factor());
    Look {
        status,
        taskbar: taskbar(),
        scale,
    }
}

fn taskbar() -> Taskbar {
    let light = windows_registry::CURRENT_USER
        .open(PERSONALIZE_KEY)
        .and_then(|key| key.get_u32("SystemUsesLightTheme"));
    // A missing value is a Windows that predates the light taskbar: its taskbar is dark.
    match light {
        Ok(1) => Taskbar::Light,
        _ => Taskbar::Dark,
    }
}

/// The icon for `look`, in the frame closest to its size on screen.
fn icon(look: Look) -> tauri::Result<Image<'static>> {
    let dir = IconDir::read(Cursor::new(icon_file(look.status, look.taskbar)))?;
    let widths: Vec<u32> = dir.entries().iter().map(ico::IconDirEntry::width).collect();
    let side = (BASE_SIDE * look.scale).round().clamp(1.0, 256.0) as u32;
    let entry = pick_frame(&widths, side)
        .and_then(|index| dir.entries().get(index))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "the tray icon has no frames"))?;
    let image = entry.decode()?;
    Ok(Image::new_owned(
        image.rgba_data().to_vec(),
        image.width(),
        image.height(),
    ))
}

/// The `.ico` of a state for a taskbar: a dark taskbar takes the white glyph.
fn icon_file(status: Status, taskbar: Taskbar) -> &'static [u8] {
    match (status, taskbar) {
        (Status::Broadcasting, Taskbar::Dark) => {
            include_bytes!("../icons/tray/tray-broadcasting-dark.ico")
        }
        (Status::Broadcasting, Taskbar::Light) => {
            include_bytes!("../icons/tray/tray-broadcasting-light.ico")
        }
        // A pause shows as idle: the tray tells only whether the bio carries a track.
        (Status::Idle | Status::Paused, Taskbar::Dark) => {
            include_bytes!("../icons/tray/tray-idle-dark.ico")
        }
        (Status::Idle | Status::Paused, Taskbar::Light) => {
            include_bytes!("../icons/tray/tray-idle-light.ico")
        }
        (Status::Error, Taskbar::Dark) => include_bytes!("../icons/tray/tray-error-dark.ico"),
        (Status::Error, Taskbar::Light) => include_bytes!("../icons/tray/tray-error-light.ico"),
    }
}

/// The frame to show `side` pixels wide: the smallest at least that wide, else the widest.
/// Windows scales the one image it gets, so a frame drawn for the size stays sharp.
fn pick_frame(widths: &[u32], side: u32) -> Option<usize> {
    let wide_enough = widths
        .iter()
        .enumerate()
        .filter(|&(_, &width)| width >= side)
        .min_by_key(|&(_, &width)| width);
    wide_enough
        .or_else(|| widths.iter().enumerate().max_by_key(|&(_, &width)| width))
        .map(|(index, _)| index)
}

//region Unit Tests
#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests fail loudly on a bad fixture"
)]
mod tests {
    use super::*;

    const FRAMES: [u32; 5] = [16, 20, 24, 32, 48];

    #[test]
    fn exact_size_takes_its_own_frame() {
        assert_eq!(pick_frame(&FRAMES, 16), Some(0));
        assert_eq!(pick_frame(&FRAMES, 24), Some(2));
        assert_eq!(pick_frame(&FRAMES, 48), Some(4));
    }

    #[test]
    fn size_between_frames_takes_the_next_larger() {
        assert_eq!(pick_frame(&FRAMES, 18), Some(1));
        assert_eq!(pick_frame(&FRAMES, 28), Some(3));
    }

    #[test]
    fn size_beyond_every_frame_takes_the_largest() {
        assert_eq!(pick_frame(&FRAMES, 64), Some(4));
    }

    #[test]
    fn frames_in_any_order_are_picked_by_width() {
        assert_eq!(pick_frame(&[48, 16, 32], 20), Some(2));
    }

    #[test]
    fn no_frames_no_pick() {
        assert_eq!(pick_frame(&[], 16), None);
    }

    #[test]
    fn every_shipped_icon_has_the_five_frames_and_decodes() {
        for status in [Status::Broadcasting, Status::Idle, Status::Error] {
            for taskbar in [Taskbar::Light, Taskbar::Dark] {
                let dir = IconDir::read(Cursor::new(icon_file(status, taskbar))).unwrap();
                let widths: Vec<u32> = dir.entries().iter().map(ico::IconDirEntry::width).collect();
                assert_eq!(widths, FRAMES, "{status:?} on a {taskbar:?} taskbar");
                for entry in dir.entries() {
                    let image = entry.decode().unwrap();
                    assert_eq!(image.width(), image.height());
                }
            }
        }
    }
}
//endregion
