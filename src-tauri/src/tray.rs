//! The tray icon: its shape follows the engine's status, its color the taskbar theme. A left
//! click opens the flyout, a right click a menu with its main actions.

use std::io::{self, Cursor};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ico::IconDir;
use tauri::async_runtime;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager as _, Runtime};
use tokio::sync::watch;
use tokio::time::MissedTickBehavior;

use crate::app_windows::{self, AppWindow};
use crate::engine::Engine;
use crate::flyout;
use crate::listening::Status;
use crate::snapshot::Snapshot;

const TRAY_ID: &str = "main";
const TOOLTIP: &str = "Now Playing Status";

const MAIN_ITEM: &str = "main";
const SETTINGS_ITEM: &str = "settings";
const QUIT_ITEM: &str = "quit";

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

/// What the menu's first item does: the same as the flyout's main button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MainAction {
    SetUp,
    TryAgain,
    Pause,
    Resume,
}

impl MainAction {
    fn of(snapshot: &Snapshot) -> Self {
        if snapshot.needs_setup {
            Self::SetUp
        } else if snapshot.status == Status::Error {
            Self::TryAgain
        } else if snapshot.paused {
            Self::Resume
        } else {
            Self::Pause
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::SetUp => "Set up",
            Self::TryAgain => "Try again",
            Self::Pause => "Pause broadcasting",
            Self::Resume => "Resume broadcasting",
        }
    }
}

/// The menu's first item and the action it offers since the menu last opened.
struct MainItem<R: Runtime> {
    item: MenuItem<R>,
    offered: Mutex<MainAction>,
}

/// Creates the tray icon with its menu and keeps the icon in step with the engine.
///
/// # Errors
///
/// A [`tauri::Error`] if the tray icon or its menu cannot be created.
pub fn create<R: Runtime>(
    app: &AppHandle<R>,
    mut snapshot: watch::Receiver<Snapshot>,
) -> tauri::Result<()> {
    let first = look(app, snapshot.borrow().status);
    let action = MainAction::of(&snapshot.borrow());
    let main = Arc::new(MainItem {
        item: MenuItem::with_id(app, MAIN_ITEM, action.label(), true, None::<&str>)?,
        offered: Mutex::new(action),
    });
    let menu = Menu::with_items(
        app,
        &[
            &main.item,
            &MenuItem::with_id(app, SETTINGS_ITEM, "Settings", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, QUIT_ITEM, "Quit", true, None::<&str>)?,
        ],
    )?;
    let (main_for_clicks, main_for_menu) = (Arc::clone(&main), main);
    let for_clicks = snapshot.clone();
    // Only the app keeps the tray icon: the copy that drops last removes it from the
    // taskbar, and a copy kept here would outlive the exit and leave a dead icon behind.
    TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(TOOLTIP)
        .icon(icon(first)?)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .show_menu_on_right_click(false)
        .on_menu_event(move |app, event| on_menu(app, event.id().as_ref(), &main_for_menu))
        .on_tray_icon_event(move |tray, event| {
            let TrayIconEvent::Click {
                button,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
            else {
                return;
            };
            match button {
                MouseButton::Left => flyout::toggle(tray.app_handle(), rect),
                MouseButton::Right => open_menu(tray, &main_for_clicks, &for_clicks),
                MouseButton::Middle => {}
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

/// Shows the menu, its first item offering what the engine needs now. Main thread only.
// Set only here, before the menu opens: an item changed while it is open could still read
// as before, and a click on it would do something else than it says.
fn open_menu<R: Runtime>(
    tray: &TrayIcon<R>,
    main: &MainItem<R>,
    snapshot: &watch::Receiver<Snapshot>,
) {
    let action = MainAction::of(&snapshot.borrow());
    {
        let mut offered = main.offered.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(error) = main.item.set_text(action.label()) {
            eprintln!("could not set the tray menu: {error}");
            return;
        }
        *offered = action;
    }
    // The menu runs its own message loop until it closes; the click arrives after the lock.
    if let Err(error) = tray.show_menu() {
        eprintln!("could not open the tray menu: {error}");
    }
}

/// Does what the menu item `id` names; the first item, what it offered. Main thread only.
fn on_menu<R: Runtime>(app: &AppHandle<R>, id: &str, main: &MainItem<R>) {
    match id {
        MAIN_ITEM => {
            let action = *main.offered.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(engine) = app.try_state::<Engine>() else {
                return;
            };
            match action {
                MainAction::SetUp => open_window(app, &app_windows::WIZARD),
                MainAction::TryAgain => engine.retry(),
                MainAction::Pause => engine.set_paused(true),
                MainAction::Resume => engine.set_paused(false),
            }
        }
        SETTINGS_ITEM => open_window(app, &app_windows::SETTINGS),
        QUIT_ITEM => app.exit(0),
        _ => {}
    }
}

/// Opens `window`, or brings it forward, off the main thread.
fn open_window<R: Runtime>(app: &AppHandle<R>, window: &'static AppWindow) {
    let app = app.clone();
    // Creating a webview window on the main thread, where menu events arrive, deadlocks; it
    // blocks until the window is built, so not on a worker of the async runtime either.
    async_runtime::spawn_blocking(move || {
        if let Err(error) = app_windows::open(&app, window) {
            eprintln!("could not open the {} window: {error}", window.label);
        }
    });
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
    use crate::problem::Problem;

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
    fn menu_offers_setup_before_anything_else() {
        let snapshot = Snapshot {
            paused: true,
            ..Snapshot::needing_setup()
        };
        assert_eq!(MainAction::of(&snapshot), MainAction::SetUp);
    }

    #[test]
    fn menu_offers_to_try_again_on_an_error_even_when_paused() {
        let snapshot = Snapshot {
            paused: true,
            ..Snapshot::empty(Some(Problem::Offline))
        };
        assert_eq!(MainAction::of(&snapshot), MainAction::TryAgain);
    }

    #[test]
    fn menu_offers_to_resume_a_pause_and_to_pause_otherwise() {
        let paused = Snapshot {
            paused: true,
            ..Snapshot::empty(None)
        };
        assert_eq!(MainAction::of(&paused), MainAction::Resume);
        assert_eq!(MainAction::of(&Snapshot::empty(None)), MainAction::Pause);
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
