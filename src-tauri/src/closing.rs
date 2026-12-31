//! Closing the window ends a stream and a recording, so ask first.

use std::sync::atomic::{AtomicBool, Ordering};

use rogue_studio_core::media::RecordingState;
use tauri::{Manager, Window, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::live::{self, LiveState};
use crate::state::AppState;

static ASKING: AtomicBool = AtomicBool::new(false);

/// What would be lost, in the words of the question. None: just close.
fn question(live: bool, recording: bool, replay: bool) -> Option<&'static str> {
    match (live, recording, replay) {
        (true, true, _) => Some("You're live and recording. Closing Rogue Studio ends the stream and the recording."),
        (true, false, _) => Some("You're live. Closing Rogue Studio ends the stream."),
        (false, true, _) => Some("You're recording. Closing Rogue Studio ends the recording; what you have so far is saved."),
        (false, false, true) => Some("The replay buffer is on. Closing Rogue Studio ends it, and moments you didn't save are gone."),
        (false, false, false) => None,
    }
}

/// The system's own window asks, so this also works when the page hangs.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else { return };
    let Some(state) = window.try_state::<AppState>() else { return };
    let engine = state.engine();
    let on_air = window.try_state::<LiveState>().is_some_and(|l| live::on_air(&l).0);
    let recording = matches!(engine.recording_stats().state, RecordingState::Recording);
    let Some(text) = question(on_air, recording, engine.replay_status().active) else { return };
    api.prevent_close();
    if ASKING.swap(true, Ordering::SeqCst) {
        return;
    }
    let to_close = window.clone();
    window
        .dialog()
        .message(text)
        .title("Close Rogue Studio?")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom("Stop and close".into(), "Stay".into()))
        .parent(window)
        .show(move |close| {
            ASKING.store(false, Ordering::SeqCst);
            if close {
                let _ = to_close.destroy();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::question;

    #[test]
    fn asks_only_when_something_would_be_lost() {
        assert_eq!(question(false, false, false), None);
        assert!(question(true, false, true).unwrap().contains("ends the stream"));
        assert!(question(true, true, false).unwrap().contains("the stream and the recording"));
        assert!(question(false, true, true).unwrap().contains("is saved"));
        assert!(question(false, false, true).unwrap().contains("replay buffer"));
    }
}
