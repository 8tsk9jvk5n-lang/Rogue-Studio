//! In-app preview, built to cost almost nothing.
//!
//! About ten times a second, right after libobs has composed the program, the
//! GPU draws it into a texture of at most full HD and copies that to memory. Nothing else
//! is read back: full-size frames stay on the GPU, so previewing doesn't slow
//! down a game, a recording or a stream. The Studio-mode scene is drawn the
//! same way, only when its preview needs a frame, instead of running a second
//! full-rate video output. A worker thread JPEG-encodes a frame only when the
//! picture changed.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;

use rogue_studio_core::media::{PreviewFeed, PreviewFrame};

use crate::ffi::{self, Api, Ptr};

/// Pixels in a preview picture at most: a full HD canvas goes out as it is, a
/// bigger one is made smaller. That stays sharp in a big window.
pub const PREVIEW_PIXELS: u32 = 1920 * 1080;
/// JPEG quality; lower smears small text.
const PREVIEW_QUALITY: u8 = 85;
/// Preview frames per second (approximate; a whole fraction of the canvas rate).
pub const PREVIEW_FPS: u32 = 10;

/// Every how many canvas frames the preview takes one.
pub fn divisor(num: u32, den: u32) -> u32 {
    let fps = num as f64 / den.max(1) as f64;
    ((fps / PREVIEW_FPS as f64).round() as u32).max(1)
}

/// What the preview shows.
#[derive(Clone, Copy)]
pub enum Picture {
    Program,
    /// A scene that isn't on air (Studio mode).
    Scene(Ptr),
}

/// Pixels on their way to the encoder. The buffers are reused.
#[derive(Default)]
struct Handoff {
    ready: bool,
    pixels: Vec<u8>,
}

/// GPU objects, only touched on libobs's graphics thread (or inside
/// `obs_enter_graphics` once the callback is gone).
struct Gpu {
    target: Ptr,
    staging: Ptr,
    /// The staging surface holds a frame that hasn't been read yet.
    staged: bool,
    tick: u32,
}

struct Shared {
    api: Arc<Api>,
    picture: Picture,
    canvas: (u32, u32),
    size: (u32, u32),
    every: AtomicU32,
    gpu: Mutex<Gpu>,
    handoff: Mutex<Handoff>,
    wake: Condvar,
    feed: Arc<PreviewFeed>,
    stop: AtomicBool,
}

// SAFETY: the raw pointers are libobs objects used only as described above.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

pub struct Preview {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

/// Preview size for a given output size, in its shape and never bigger than it.
/// Counted in pixels, so every shape costs about the same.
pub fn preview_size((w, h): (u32, u32)) -> (u32, u32) {
    let pixels = (w as f64 * h as f64).max(1.0);
    let scale = (PREVIEW_PIXELS as f64 / pixels).sqrt().min(1.0);
    let side = |v: u32| ((v as f64 * scale).round() as u32).max(2) & !1;
    (side(w), side(h))
}

unsafe extern "C" fn on_rendered(param: *mut c_void) {
    // SAFETY: param is the Arc<Shared> registered in `start`, alive until the
    // callback is removed; libobs calls this with the graphics context held.
    let s = unsafe { &*(param as *const Shared) };
    let Ok(mut g) = s.gpu.try_lock() else { return };
    let every = s.every.load(Ordering::Relaxed);
    if g.staged {
        g.staged = false;
        unsafe { s.collect(&g) };
    }
    g.tick = g.tick.wrapping_add(1);
    if !g.tick.is_multiple_of(every) {
        return;
    }
    if s.handoff.try_lock().map_or(true, |h| h.ready) {
        return; // the encoder is still busy: skip this one
    }
    if unsafe { s.draw(&mut g) } {
        if every == 1 {
            // Nothing is being recorded or streamed, so a short wait for the
            // GPU disturbs nobody and the preview is one frame fresher.
            unsafe { s.collect(&g) };
        } else {
            // Read it on the next frame, when the copy is certainly done.
            g.staged = true;
        }
    }
}

impl Shared {
    /// Draws the picture small and starts its copy to memory.
    unsafe fn draw(&self, g: &mut Gpu) -> bool {
        let api = &self.api;
        let (w, h) = self.size;
        unsafe {
            if g.target.is_null() {
                g.target = (api.gs_texrender_create)(ffi::GS_RGBA, ffi::GS_ZS_NONE);
                g.staging = (api.gs_stagesurface_create)(w, h, ffi::GS_RGBA);
            }
            if g.target.is_null() || g.staging.is_null() {
                return false;
            }
            (api.gs_texrender_reset)(g.target);
            if !(api.gs_texrender_begin)(g.target, w, h) {
                return false;
            }
            let black = ffi::vec4 { x: 0.0, y: 0.0, z: 0.0, w: 1.0 };
            (api.gs_clear)(ffi::GS_CLEAR_COLOR, &black, 0.0, 0);
            (api.gs_ortho)(0.0, self.canvas.0 as f32, 0.0, self.canvas.1 as f32, -100.0, 100.0);
            (api.gs_blend_state_push)();
            match self.picture {
                Picture::Program => {
                    (api.gs_blend_function)(ffi::GS_BLEND_ONE, ffi::GS_BLEND_ZERO);
                    (api.obs_render_main_texture)();
                }
                Picture::Scene(src) => {
                    (api.gs_reset_blend_state)();
                    (api.obs_source_video_render)(src);
                }
            }
            (api.gs_blend_state_pop)();
            (api.gs_texrender_end)(g.target);
            (api.gs_stage_texture)(g.staging, (api.gs_texrender_get_texture)(g.target));
        }
        true
    }

    /// Copies the staged frame to the encoder's buffer.
    unsafe fn collect(&self, g: &Gpu) {
        let (w, h) = (self.size.0 as usize, self.size.1 as usize);
        let Ok(mut out) = self.handoff.try_lock() else { return };
        if out.ready {
            return;
        }
        let (mut data, mut stride) = (std::ptr::null_mut::<u8>(), 0u32);
        // SAFETY: libobs maps `h` rows of `stride` bytes until unmap.
        unsafe {
            if !(self.api.gs_stagesurface_map)(g.staging, &mut data, &mut stride) {
                return;
            }
            out.pixels.resize(w * h * 4, 0);
            for (y, row) in out.pixels.chunks_exact_mut(w * 4).enumerate() {
                std::ptr::copy_nonoverlapping(data.add(y * stride as usize), row.as_mut_ptr(), w * 4);
            }
            (self.api.gs_stagesurface_unmap)(g.staging);
        }
        out.ready = true;
        drop(out);
        self.wake.notify_one();
    }
}

impl Preview {
    /// `every`: take one of this many canvas frames.
    pub fn start(api: &Arc<Api>, picture: Picture, canvas: (u32, u32), output: (u32, u32), every: u32) -> Self {
        let shared = Arc::new(Shared {
            api: api.clone(),
            picture,
            canvas,
            size: preview_size(output),
            every: AtomicU32::new(every.max(1)),
            gpu: Mutex::new(Gpu { target: std::ptr::null_mut(), staging: std::ptr::null_mut(), staged: false, tick: 0 }),
            handoff: Mutex::default(),
            wake: Condvar::new(),
            feed: Arc::default(),
            stop: AtomicBool::new(false),
        });
        let worker_shared = shared.clone();
        let worker = std::thread::Builder::new().name("preview-encode".into()).spawn(move || encode_loop(&worker_shared)).ok();
        unsafe {
            if let Picture::Scene(src) = picture {
                // Its sources capture only while someone looks at it.
                (api.obs_source_inc_showing)(src);
            }
            (api.obs_add_main_rendered_callback)(on_rendered, Arc::as_ptr(&shared) as *mut c_void);
        }
        Preview { shared, worker }
    }

    pub fn set_every(&self, every: u32) {
        self.shared.every.store(every.max(1), Ordering::Relaxed);
    }

    pub fn stop(mut self) {
        let api = &self.shared.api;
        unsafe {
            // Waits for a running callback, so nothing below races with it.
            (api.obs_remove_main_rendered_callback)(on_rendered, Arc::as_ptr(&self.shared) as *mut c_void);
            if let Picture::Scene(src) = self.shared.picture {
                (api.obs_source_dec_showing)(src);
            }
            (api.obs_enter_graphics)();
            let mut g = self.shared.gpu.lock().unwrap_or_else(|p| p.into_inner());
            if !g.target.is_null() {
                (api.gs_texrender_destroy)(g.target);
            }
            if !g.staging.is_null() {
                (api.gs_stagesurface_destroy)(g.staging);
            }
            (g.target, g.staging) = (std::ptr::null_mut(), std::ptr::null_mut());
            drop(g);
            (api.obs_leave_graphics)();
        }
        {
            // Under the lock, so the worker can't miss it between check and wait.
            let _h = self.shared.handoff.lock().unwrap_or_else(|p| p.into_inner());
            self.shared.stop.store(true, Ordering::SeqCst);
        }
        self.shared.wake.notify_all();
        self.shared.feed.close();
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }

    pub fn feed(&self) -> Arc<PreviewFeed> {
        self.shared.feed.clone()
    }
}

fn encode_loop(shared: &Shared) {
    let (w, h) = shared.size;
    let mut sequence = 0;
    let mut shown: Vec<u8> = Vec::new();
    let mut next: Vec<u8> = Vec::new();
    loop {
        {
            let mut out = shared.handoff.lock().unwrap_or_else(|p| p.into_inner());
            while !out.ready && !shared.stop.load(Ordering::SeqCst) {
                out = shared.wake.wait(out).unwrap_or_else(|p| p.into_inner());
            }
            if shared.stop.load(Ordering::SeqCst) {
                return;
            }
            std::mem::swap(&mut out.pixels, &mut next);
            out.ready = false;
        }
        if next == shown {
            continue; // the same picture: nothing to encode, send or draw
        }
        let mut jpeg = Vec::with_capacity(256 * 1024);
        if jpeg_encoder::Encoder::new(&mut jpeg, PREVIEW_QUALITY).encode(&next, w as u16, h as u16, jpeg_encoder::ColorType::Rgba).is_ok() {
            sequence += 1;
            shared.feed.publish(PreviewFrame { jpeg: Arc::new(jpeg), width: w, height: h, sequence });
        }
        std::mem::swap(&mut shown, &mut next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_keeps_aspect_ratio_with_even_height() {
        assert_eq!(preview_size((1920, 1080)), (1920, 1080));
        assert_eq!(preview_size((1280, 720)), (1280, 720), "never blown up");
        assert_eq!(preview_size((1080, 1920)), (1080, 1920));
        assert_eq!(preview_size((3840, 2160)), (1920, 1080));
        assert_eq!(preview_size((3440, 1440)), (2226, 932));
        assert_eq!(preview_size((7680, 4320)), (1920, 1080));
        assert_eq!(preview_size((2560, 1080)).1 % 2, 0);
    }

    #[test]
    fn preview_takes_a_whole_fraction_of_the_canvas_rate() {
        assert_eq!(divisor(60, 1), 6);
        assert_eq!(divisor(60000, 1001), 6);
        assert_eq!(divisor(30, 1), 3);
        assert_eq!(divisor(24, 1), 2);
        assert_eq!(divisor(60, 6), 1, "already at the preview rate");
    }
}
