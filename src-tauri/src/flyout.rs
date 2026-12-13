//! The tray flyout: a borderless window over the tray icon, hidden once it loses focus.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::webview::Color;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, Rect, Runtime,
    WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, async_runtime,
};
use tokio::sync::watch;

use crate::snapshot::Snapshot;

/// The flyout window's label.
pub const LABEL: &str = "flyout";

/// The event that carries each new [`Snapshot`] to the flyout.
pub const SNAPSHOT_EVENT: &str = "snapshot";

const WIDTH: f64 = 360.0;

/// The height before the page reports its own.
const START_HEIGHT: f64 = 400.0;

/// The gap between the flyout and the taskbar, in physical pixels.
const MARGIN: i32 = 12;

/// A click on the tray icon while the flyout is open first takes its focus, which hides it,
/// then arrives as a click: within this time it must not open it again.
const REOPEN_GUARD: Duration = Duration::from_millis(250);

/// A rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Area {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

/// What the app keeps about the flyout between clicks.
#[derive(Debug, Default)]
struct Placement {
    /// The tray icon the flyout opened over last.
    anchor: Option<Area>,
    /// When the flyout last hid.
    hidden_at: Option<Instant>,
}

/// Creates the flyout, hidden, so that a click shows a page already loaded, and sends it the
/// engine's snapshots.
///
/// # Errors
///
/// A [`tauri::Error`] if the window cannot be created.
pub fn create<R: Runtime>(
    app: &AppHandle<R>,
    mut snapshot: watch::Receiver<Snapshot>,
) -> tauri::Result<()> {
    // Before the window: its page may call `fit_flyout` as soon as it exists.
    app.manage(Mutex::new(Placement::default()));
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::default())
        .title("Now Playing Status")
        .inner_size(WIDTH, START_HEIGHT)
        .resizable(false)
        .decorations(false)
        .shadow(true)
        .transparent(true)
        .background_color(Color(0, 0, 0, 0))
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .focused(false)
        .build()?;
    if let Err(error) = window_vibrancy::apply_acrylic(&window, None) {
        eprintln!("could not put Acrylic behind the flyout: {error}");
    }
    let app_for_events = app.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Focused(false) => hide(&app_for_events),
        // Alt+F4 hides it: closed, it would be gone until the next start.
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide(&app_for_events);
        }
        _ => {}
    });

    let app = app.clone();
    async_runtime::spawn(async move {
        while snapshot.changed().await.is_ok() {
            let current = snapshot.borrow_and_update().clone();
            if let Err(error) = app.emit_to(LABEL, SNAPSHOT_EVENT, current) {
                eprintln!("could not send the flyout its snapshot: {error}");
            }
        }
    });
    Ok(())
}

/// Opens the flyout over the tray icon at `tray`, or hides it when open.
pub fn toggle<R: Runtime>(app: &AppHandle<R>, tray: Rect) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        hide(app);
        return;
    }
    let Ok(scale) = window.scale_factor() else {
        return;
    };
    let position = tray.position.to_physical::<i32>(scale);
    let size = tray.size.to_physical::<i32>(scale);
    let anchor = Area {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    };
    {
        let mut placement = placement(app);
        let just_hidden = placement
            .hidden_at
            .is_some_and(|hidden| hidden.elapsed() < REOPEN_GUARD);
        if just_hidden {
            return;
        }
        placement.anchor = Some(anchor);
    }
    let shown = place(&window, anchor)
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus());
    if let Err(error) = shown {
        eprintln!("could not open the flyout: {error}");
    }
}

/// Sizes the flyout to its page, `height` logical pixels tall, keeping it over the tray icon.
///
/// # Errors
///
/// A [`tauri::Error`] if the window cannot be resized or moved.
pub fn fit<R: Runtime>(window: &WebviewWindow<R>, height: f64) -> tauri::Result<()> {
    window.set_size(LogicalSize::new(WIDTH, height))?;
    let anchor = placement(window.app_handle()).anchor;
    match anchor {
        Some(anchor) if window.is_visible()? => place(window, anchor),
        _ => Ok(()),
    }
}

fn hide<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    if !window.is_visible().unwrap_or(false) {
        return;
    }
    placement(app).hidden_at = Some(Instant::now());
    if let Err(error) = window.hide() {
        eprintln!("could not hide the flyout: {error}");
    }
}

fn placement<R: Runtime>(app: &AppHandle<R>) -> std::sync::MutexGuard<'_, Placement> {
    app.state::<Mutex<Placement>>()
        .inner()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Moves the flyout over `anchor`, within the work area of the monitor the tray icon is on.
fn place<R: Runtime>(window: &WebviewWindow<R>, anchor: Area) -> tauri::Result<()> {
    let before = window.outer_size()?;
    move_over(window, anchor, before)?;
    // A monitor of another scale resizes the window as it arrives: place it by its new size.
    let after = window.outer_size()?;
    if after != before {
        move_over(window, anchor, after)?;
    }
    Ok(())
}

fn move_over<R: Runtime>(
    window: &WebviewWindow<R>,
    anchor: Area,
    size: PhysicalSize<u32>,
) -> tauri::Result<()> {
    let monitor = window
        .monitor_from_point(f64::from(anchor.x), f64::from(anchor.y))?
        .or(window.primary_monitor()?);
    let Some(monitor) = monitor else {
        return Ok(());
    };
    let work = monitor.work_area();
    let (x, y) = position(
        anchor,
        (
            i32::try_from(size.width).unwrap_or(i32::MAX),
            i32::try_from(size.height).unwrap_or(i32::MAX),
        ),
        Area {
            x: work.position.x,
            y: work.position.y,
            width: i32::try_from(work.size.width).unwrap_or(i32::MAX),
            height: i32::try_from(work.size.height).unwrap_or(i32::MAX),
        },
    );
    window.set_position(PhysicalPosition::new(x, y))
}

/// Where the flyout goes: centered on the tray icon, on the side of it that faces the middle of
/// the screen, `MARGIN` clear of the taskbar and inside the work area.
fn position(anchor: Area, (width, height): (i32, i32), work: Area) -> (i32, i32) {
    let right = work.x.saturating_add(work.width);
    let bottom = work.y.saturating_add(work.height);
    let center = anchor.x.saturating_add(anchor.width / 2);
    let x = center
        .saturating_sub(width / 2)
        .min(right.saturating_sub(width).saturating_sub(MARGIN))
        .max(work.x.saturating_add(MARGIN));
    let tray_in_lower_half = anchor.y >= work.y.saturating_add(work.height / 2);
    let y = if tray_in_lower_half {
        anchor
            .y
            .min(bottom)
            .saturating_sub(height)
            .saturating_sub(MARGIN)
    } else {
        anchor
            .y
            .saturating_add(anchor.height)
            .max(work.y)
            .saturating_add(MARGIN)
    };
    (
        x,
        y.max(work.y).min(bottom.saturating_sub(height).max(work.y)),
    )
}

//region Unit Tests
#[cfg(test)]
mod tests {
    use super::*;

    /// A 1920x1080 screen with a 48 px taskbar at the bottom.
    const WORK: Area = Area {
        x: 0,
        y: 0,
        width: 1920,
        height: 1032,
    };
    const FLYOUT: (i32, i32) = (360, 480);

    fn tray(x: i32, y: i32) -> Area {
        Area {
            x,
            y,
            width: 32,
            height: 40,
        }
    }

    #[test]
    fn bottom_taskbar_puts_the_flyout_above_it_centered_on_the_icon() {
        assert_eq!(
            position(tray(1000, 1036), FLYOUT, WORK),
            (1000 + 16 - 180, 1032 - 480 - MARGIN)
        );
    }

    #[test]
    fn icon_near_the_right_edge_keeps_the_flyout_on_screen() {
        assert_eq!(
            position(tray(1880, 1036), FLYOUT, WORK).0,
            1920 - 360 - MARGIN
        );
    }

    #[test]
    fn icon_near_the_left_edge_keeps_the_flyout_on_screen() {
        assert_eq!(position(tray(4, 1036), FLYOUT, WORK).0, MARGIN);
    }

    #[test]
    fn top_taskbar_puts_the_flyout_below_it() {
        let work = Area {
            x: 0,
            y: 48,
            width: 1920,
            height: 1032,
        };
        assert_eq!(position(tray(1000, 4), FLYOUT, work).1, 48 + MARGIN);
    }

    #[test]
    fn second_monitor_to_the_left_uses_its_own_coordinates() {
        let work = Area {
            x: -1920,
            y: 0,
            width: 1920,
            height: 1032,
        };
        let (x, y) = position(tray(-100, 1036), FLYOUT, work);
        assert_eq!((x, y), (-360 - MARGIN, 1032 - 480 - MARGIN));
    }

    #[test]
    fn flyout_taller_than_the_screen_starts_at_its_top() {
        assert_eq!(position(tray(1000, 1036), (360, 2000), WORK).1, 0);
    }
}
//endregion
