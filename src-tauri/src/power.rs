//! Keeps the app light when nobody uses it and fast when it's on air.

use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::state::AppState;

/// How often the engine checks whether it can slow down.
const EVERY: Duration = Duration::from_secs(4);

pub fn init(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut t = tokio::time::interval(EVERY);
        t.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut on_air = false;
        loop {
            t.tick().await;
            let busy = app.state::<AppState>().engine().settle();
            if busy != on_air {
                on_air = busy;
                never_throttle(busy);
            }
        }
    });
}

/// WebView2 isn't told when its window is minimised, so the page would keep
/// drawing and polling behind a game. Hiding it makes the page "hidden", which
/// every timer in the interface respects. macOS and Linux do this themselves.
pub fn on_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    if !cfg!(windows) || !matches!(event, tauri::WindowEvent::Resized(_)) {
        return;
    }
    let minimised = window.is_minimized().unwrap_or(false);
    for w in window.webviews() {
        let _ = if minimised { w.hide() } else { w.show() };
    }
}

/// Windows 11 runs minimised apps in efficiency mode with coarse timers,
/// which would make a stream stutter while the game is in front. Opt out
/// while something is live or recording; otherwise let Windows save power.
#[cfg(windows)]
fn never_throttle(on: bool) {
    use std::ffi::c_void;
    // PROCESS_POWER_THROTTLING_STATE and SetProcessInformation, processthreadsapi.h.
    #[repr(C)]
    struct Throttling {
        version: u32,
        control: u32,
        state: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn SetProcessInformation(process: *mut c_void, class: i32, info: *const c_void, size: u32) -> i32;
    }
    const PROCESS_POWER_THROTTLING: i32 = 4;
    const EXECUTION_SPEED: u32 = 0x1;
    const IGNORE_TIMER_RESOLUTION: u32 = 0x4;
    // Controlled but not set = never throttled; not controlled = Windows decides.
    let info = Throttling { version: 1, control: if on { EXECUTION_SPEED | IGNORE_TIMER_RESOLUTION } else { 0 }, state: 0 };
    // SAFETY: a valid pseudo-handle and a struct that outlives the call.
    let ok = unsafe { SetProcessInformation(GetCurrentProcess(), PROCESS_POWER_THROTTLING, (&raw const info).cast(), std::mem::size_of::<Throttling>() as u32) };
    if ok == 0 {
        // Windows 10 doesn't know the timer flag: ask for full speed alone.
        let info = Throttling { control: info.control & EXECUTION_SPEED, ..info };
        unsafe { SetProcessInformation(GetCurrentProcess(), PROCESS_POWER_THROTTLING, (&raw const info).cast(), std::mem::size_of::<Throttling>() as u32) };
    }
}

#[cfg(not(windows))]
fn never_throttle(_on: bool) {}
