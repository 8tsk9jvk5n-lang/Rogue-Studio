//! One Rogue Studio at a time. Starting it again shows the window that's
//! already there, instead of a second copy that fights over the camera, the
//! overlay port and the database.
//!
//! `rogue-studio://` links on web pages (the Rogue Launcher has one) start the
//! program the same way. That's all they can do: whatever stands behind
//! `rogue-studio://` isn't read, so no page can change, start or stop anything.

use tauri::{AppHandle, Manager, Runtime, plugin::TauriPlugin};

/// Must be the first plugin: a second copy has to stop before it opens anything.
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    tauri_plugin_single_instance::init(|app, _args, _dir| show(app))
}

/// Brings the window to the front, also when it was minimised.
pub fn show<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}
