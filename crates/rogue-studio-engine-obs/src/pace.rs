//! How hard the engine works.
//!
//! - **Full**: something is recorded or streamed (or the replay buffer runs):
//!   the profile's frame rate, exactly.
//! - **Preview**: only the in-app preview shows the program, so libobs
//!   composes at the preview's rate instead of 60 times a second.
//! - **Resting**: nobody sees the program at all (window hidden, or another
//!   page open). It leaves the output, so screen, window and game captures
//!   stop. Microphones and desktop audio stay connected.
//!
//! Speeding up happens at once, before an output starts. Slowing down waits
//! for `settle`, called every few seconds, so switching pages doesn't make
//! the engine flap.

use std::time::{Duration, Instant};

use rogue_studio_core::media::{Monitoring, ProgramSpec};
use rogue_studio_core::{CoreError, CoreResult};

use crate::{Inner, preview, reset_video};

/// How long the lower gear has to be enough before the engine shifts down.
const SETTLE_AFTER: Duration = Duration::from_secs(8);
/// Reading the meters counts as watching for this long.
const METERS_WATCHED: Duration = Duration::from_secs(3);
/// Captures need a moment to deliver a picture after a rest; an output that
/// starts from rest waits this long so it doesn't begin with a black frame.
const WARM_UP: Duration = Duration::from_millis(250);

#[derive(Default)]
pub(crate) struct Pace {
    /// Composing at the preview rate instead of the profile's.
    pub(crate) slow: bool,
    pub(crate) resting: bool,
    /// Since when nothing needed the full rate / the picture.
    quiet_since: Option<Instant>,
    unseen_since: Option<Instant>,
    pub(crate) meters_read: Option<Instant>,
    /// A program layer plays sound to the user's own headphones, which would
    /// stop with the picture.
    pub(crate) heard: bool,
    /// A program layer with a picture also has sound (a video file), so its
    /// meter only moves while the picture runs.
    pub(crate) sounding: bool,
}

pub(crate) fn sounding(program: &ProgramSpec) -> bool {
    program.items.iter().any(|i| i.visible && !i.source.is_audio() && i.source.has_audio())
}

/// True when a visible layer with a picture is monitored by the user.
pub(crate) fn heard(program: &ProgramSpec) -> bool {
    program.items.iter().any(|i| i.visible && !i.source.is_audio() && i.source.has_audio() && !i.audio.muted && i.audio.monitoring != Monitoring::Off)
}

impl Inner {
    /// Frame rate libobs composes at: the profile's, or a whole fraction of it.
    pub(crate) fn rate(&self) -> (u32, u32) {
        let (n, d) = self.profile.video.fps.rational();
        if self.pace.slow { (n, d * preview::divisor(n, d)) } else { (n, d) }
    }

    /// Frames between two preview pictures at the current rate.
    pub(crate) fn preview_every(&self) -> u32 {
        let (n, d) = self.rate();
        preview::divisor(n, d)
    }

    fn set_slow(&mut self, slow: bool) -> CoreResult<()> {
        if self.pace.slow == slow {
            return Ok(());
        }
        self.pace.slow = slow;
        let rate = self.rate();
        if let Err(e) = reset_video(&self.api, &self.profile, rate) {
            // Keep a working picture at the old rate.
            self.pace.slow = !slow;
            let old = self.rate();
            let _ = reset_video(&self.api, &self.profile, old);
            return Err(e);
        }
        let every = self.preview_every();
        for p in self.preview.iter().chain(self.studio.iter().filter_map(|s| s.preview.as_ref())) {
            p.set_every(every);
        }
        tracing::debug!(fps = rate.0 as f64 / rate.1 as f64, "engine frame rate");
        Ok(())
    }

    fn set_resting(&mut self, rest: bool) {
        if self.pace.resting == rest {
            return;
        }
        self.pace.resting = rest;
        unsafe { (self.api.obs_set_output_source)(0, if rest { std::ptr::null_mut() } else { self.transition }) };
        tracing::debug!(rest, "engine picture");
        self.layers_changed();
    }

    /// Someone is about to look at the program.
    pub(crate) fn wake(&mut self) {
        self.pace.unseen_since = None;
        self.set_resting(false);
    }

    /// The program is about to be recorded or streamed.
    pub(crate) fn full_speed(&mut self) -> CoreResult<()> {
        let rested = self.pace.resting;
        self.pace.quiet_since = None;
        self.set_slow(false).map_err(|e| CoreError::Engine(format!("The engine could not return to full speed: {e}")))?;
        self.wake();
        if rested {
            std::thread::sleep(WARM_UP);
        }
        Ok(())
    }

    fn output_running(&self) -> bool {
        self.recording.is_some() || self.replay.is_some() || self.outputs.any_wanted(&self.api)
    }

    pub(crate) fn settle(&mut self) -> bool {
        let now = Instant::now();
        let past = |since: &mut Option<Instant>, idle: bool| {
            if !idle {
                *since = None;
                return false;
            }
            now.duration_since(*since.get_or_insert(now)) >= SETTLE_AFTER
        };
        let busy = self.output_running();
        // Troubleshooting: rules out slowing down as the cause of a problem.
        if std::env::var_os("ROGUE_ENGINE_ALWAYS_ON").is_some() {
            return busy;
        }
        let seen = busy || self.preview.is_some() || self.pace.heard || self.pace.meters_read.is_some_and(|t| t.elapsed() < METERS_WATCHED);
        if past(&mut self.pace.quiet_since, !busy)
            && let Err(e) = self.set_slow(true)
        {
            // An output that is still closing keeps the video busy: next time.
            tracing::debug!(error = %e, "engine stays at full speed");
        }
        if past(&mut self.pace.unseen_since, !seen) {
            self.set_resting(true);
        }
        busy
    }
}
