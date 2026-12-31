//! Audio level meters (libobs volmeter). The callback runs on libobs's audio
//! thread and only stores the latest readings; `read` returns them.

use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::ffi::{self, Api, Ptr};

/// Sound comes in small pieces, more often than the meters are read. The
/// highest peak stays this long, so none is missed and the number is steady.
const HOLD: Duration = Duration::from_millis(90);

struct Levels {
    peak: [f32; ffi::MAX_AUDIO_CHANNELS],
    peak_at: [Option<Instant>; ffi::MAX_AUDIO_CHANNELS],
    magnitude: [f32; ffi::MAX_AUDIO_CHANNELS],
    at: Option<Instant>,
}

pub struct Meter {
    volmeter: Ptr,
    shared: Box<Mutex<Levels>>,
}

// SAFETY: the volmeter pointer is only used under the engine's lock.
unsafe impl Send for Meter {}

unsafe extern "C" fn on_levels(param: *mut c_void, magnitude: *const f32, peak: *const f32, _input_peak: *const f32) {
    // SAFETY: param is the Box<Mutex<Levels>> registered in `attach`, alive
    // until the callback is removed in `destroy`; arrays have 8 floats.
    unsafe {
        let shared = &*(param as *const Mutex<Levels>);
        if let Ok(mut l) = shared.try_lock() {
            let now = Instant::now();
            for (n, &new) in std::slice::from_raw_parts(peak, ffi::MAX_AUDIO_CHANNELS).iter().enumerate() {
                if new >= l.peak[n] || l.peak_at[n].is_none_or(|t| now.duration_since(t) > HOLD) {
                    l.peak[n] = new;
                    l.peak_at[n] = Some(now);
                }
            }
            l.magnitude.copy_from_slice(std::slice::from_raw_parts(magnitude, ffi::MAX_AUDIO_CHANNELS));
            l.at = Some(now);
        }
    }
}

impl Meter {
    pub fn attach(api: &Api, source: Ptr) -> Option<Meter> {
        let shared = Box::new(Mutex::new(Levels {
            peak: [f32::NEG_INFINITY; ffi::MAX_AUDIO_CHANNELS],
            peak_at: [None; ffi::MAX_AUDIO_CHANNELS],
            magnitude: [f32::NEG_INFINITY; ffi::MAX_AUDIO_CHANNELS],
            at: None,
        }));
        unsafe {
            let vm = (api.obs_volmeter_create)(ffi::OBS_FADER_LOG);
            if vm.is_null() {
                return None;
            }
            if !(api.obs_volmeter_attach_source)(vm, source) {
                (api.obs_volmeter_destroy)(vm);
                return None;
            }
            (api.obs_volmeter_add_callback)(vm, on_levels, &*shared as *const Mutex<Levels> as Ptr);
            Some(Meter { volmeter: vm, shared })
        }
    }

    /// (peak, magnitude) per channel in dBFS. Readings older than half a
    /// second count as silence: a source that stops sending audio (muted,
    /// unplugged) must not leave a frozen meter.
    pub fn read(&self, channels: usize) -> (Vec<f32>, Vec<f32>) {
        let n = channels.clamp(1, ffi::MAX_AUDIO_CHANNELS);
        let l = self.shared.lock().unwrap_or_else(|p| p.into_inner());
        let fresh = l.at.is_some_and(|t| t.elapsed() < Duration::from_millis(500));
        let pick = |a: &[f32]| a[..n].iter().map(|&v| if fresh && v.is_finite() { v } else { f32::NEG_INFINITY }).collect();
        (pick(&l.peak), pick(&l.magnitude))
    }

    pub fn destroy(self, api: &Api) {
        unsafe {
            (api.obs_volmeter_remove_callback)(self.volmeter, on_levels, &*self.shared as *const Mutex<Levels> as Ptr);
            (api.obs_volmeter_destroy)(self.volmeter);
        }
    }
}
