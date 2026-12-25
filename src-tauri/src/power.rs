//! Sleep and wake: Windows tells the app it is about to suspend, and waits a moment.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::mpsc as std_mpsc;
use std::time::{Duration, Instant};

use tokio::sync::mpsc;
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, PowerRegisterSuspendResumeNotification,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND,
};

/// How long the suspend waits for the engine. Windows allows about two seconds for a
/// suspend notification; past that the PC sleeps whatever the app is doing.
const SUSPEND_BUDGET: Duration = Duration::from_millis(1800);

/// A change of the PC's power state.
#[derive(Debug)]
pub enum PowerEvent {
    /// The PC is about to sleep: answer on `ready` by `deadline`, when Windows stops
    /// waiting. Read after it, the PC has already slept.
    Suspending {
        /// Answered once the app is ready to sleep.
        ready: std_mpsc::Sender<()>,
        /// When the PC sleeps whether or not the app has answered.
        deadline: Instant,
    },
    /// The PC woke up.
    Resumed,
}

/// The app could not listen for sleep.
#[derive(Debug, thiserror::Error)]
pub enum PowerError {
    /// [`watch`] was called before.
    #[error("sleep notifications are already being watched")]
    AlreadyWatching,
    /// Windows refused the registration.
    #[error("Windows refused the sleep notification (error {0})")]
    Refused(u32),
}

/// Where the callback sends the events; set once, by [`watch`].
static EVENTS: OnceLock<mpsc::UnboundedSender<PowerEvent>> = OnceLock::new();

/// Sends the PC's sleep and wake to `events` for the life of the app.
///
/// # Errors
///
/// [`PowerError`] if Windows refuses the registration, or this is called a second time.
pub fn watch(events: mpsc::UnboundedSender<PowerEvent>) -> Result<(), PowerError> {
    EVENTS
        .set(events)
        .map_err(|_| PowerError::AlreadyWatching)?;
    // Read by Windows for as long as the registration lasts, which is the life of the app.
    let parameters: &'static mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS =
        Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(on_power_change),
            Context: std::ptr::null_mut(),
        }));
    let recipient = HANDLE(std::ptr::from_mut(parameters).cast::<c_void>());
    // Never unregistered: the registration ends with the process.
    let mut registration: *mut c_void = std::ptr::null_mut();
    #[expect(
        unsafe_code,
        reason = "the only way a desktop app hears of a suspend in time; Tauri and WinRT offer none"
    )]
    // SAFETY: `recipient` points to parameters that live for the rest of the process, whose
    // callback is a plain function; `registration` is a valid place for the handle.
    let result = unsafe {
        PowerRegisterSuspendResumeNotification(DEVICE_NOTIFY_CALLBACK, recipient, &mut registration)
    };
    if result == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(PowerError::Refused(result.0))
    }
}

/// Called by Windows on a power change. Before a suspend it waits for the engine, so the
/// user's own bio can go back before the PC sleeps.
extern "system" fn on_power_change(
    _context: *const c_void,
    kind: u32,
    _setting: *const c_void,
) -> u32 {
    let Some(events) = EVENTS.get() else {
        return ERROR_SUCCESS.0;
    };
    match kind {
        PBT_APMSUSPEND => {
            let (ready, done) = std_mpsc::channel();
            let now = Instant::now();
            let deadline = now.checked_add(SUSPEND_BUDGET).unwrap_or(now);
            if events
                .send(PowerEvent::Suspending { ready, deadline })
                .is_ok()
            {
                let _ = done.recv_timeout(SUSPEND_BUDGET);
            }
        }
        PBT_APMRESUMEAUTOMATIC => {
            let _ = events.send(PowerEvent::Resumed);
        }
        _ => {}
    }
    ERROR_SUCCESS.0
}
