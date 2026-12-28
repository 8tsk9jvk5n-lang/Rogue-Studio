//! Overlay layers: a tiny libobs source type that shows pictures Rogue Studio
//! draws itself (`rogue-studio-overlay`).
//!
//! Overlays are canvas-sized but mostly empty. Drawing them as one texture
//! makes the GPU blend millions of transparent pixels for every composed
//! frame, so only the parts that hold something become textures: one per
//! group of widgets. A change uploads just the parts it touches, and a part
//! that turns out empty isn't drawn at all.
//!
//! `push` only stores the new picture; uploading happens on libobs's graphics
//! thread the next time the layer is drawn. Several layers showing the same
//! overlay share its textures.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_char;
use std::sync::{Arc, Mutex, MutexGuard};

use rogue_studio_core::media::{Area, OverlayPicture};

use crate::ffi::{self, Api, Ptr};

pub const SOURCE_ID: &str = "rogue_overlay";
/// Source setting that names the overlay.
pub const SETTING: &str = "overlay";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

struct Part {
    area: Area,
    /// Null while the part is empty (or not uploaded yet).
    texture: Ptr,
    stale: bool,
}

#[derive(Default)]
struct Shown {
    size: (u32, u32),
    rgba: Arc<Vec<u8>>,
    parts: Vec<Part>,
    /// Textures no part uses any more: reused when the size fits.
    spare: Vec<(u32, u32, Ptr)>,
    /// Live libobs sources drawing this.
    users: usize,
    /// Upload buffer, reused.
    scratch: Vec<u8>,
}

// SAFETY: textures are only used on the graphics thread or inside
// obs_enter_graphics, always under the picture's lock.
unsafe impl Send for Shown {}

impl Shown {
    fn set(&mut self, p: &OverlayPicture) {
        let resized = self.size != (p.width, p.height);
        self.size = (p.width, p.height);
        self.rgba = p.rgba.clone();
        let mut old = std::mem::take(&mut self.parts);
        for &area in &p.parts {
            let kept = old.iter().position(|o| o.area == area).map(|i| old.swap_remove(i));
            self.parts.push(match kept {
                Some(o) => Part { stale: o.stale || resized || p.changed.iter().any(|c| c.touches(&area)), ..o },
                None => Part { area, texture: std::ptr::null_mut(), stale: true },
            });
        }
        self.spare.extend(old.into_iter().filter(|o| !o.texture.is_null()).map(|o| (o.area.width(), o.area.height(), o.texture)));
    }

    /// Uploads what changed. Graphics thread only.
    unsafe fn upload(&mut self, api: &Api) {
        let Shown { size, rgba, parts, spare, scratch, .. } = self;
        let stride = size.0 as usize * 4;
        for p in parts.iter_mut().filter(|p| p.stale) {
            p.stale = false;
            let (w, h) = (p.area.width(), p.area.height());
            let (from, to) = (p.area.x0 as usize * 4, p.area.x1 as usize * 4);
            let empty = (p.area.y0 as usize..p.area.y1 as usize).all(|y| rgba[y * stride + from..y * stride + to].as_chunks::<4>().0.iter().all(|px| px[3] == 0));
            if empty {
                if !p.texture.is_null() {
                    spare.push((w, h, std::mem::replace(&mut p.texture, std::ptr::null_mut())));
                }
                continue;
            }
            // libobs blends images with their colours already multiplied by
            // alpha, like its own image and browser sources.
            scratch.clear();
            for y in p.area.y0 as usize..p.area.y1 as usize {
                scratch.extend_from_slice(&rgba[y * stride + from..y * stride + to]);
            }
            for px in scratch.as_chunks_mut::<4>().0.iter_mut().filter(|px| px[3] != 255) {
                let a = px[3] as u32;
                px[..3].iter_mut().for_each(|c| *c = ((*c as u32 * a + 127) / 255) as u8);
            }
            unsafe {
                if p.texture.is_null() {
                    p.texture = match spare.iter().position(|s| (s.0, s.1) == (w, h)) {
                        Some(i) => spare.swap_remove(i).2,
                        None => (api.gs_texture_create)(w, h, ffi::GS_RGBA, 1, std::ptr::null(), ffi::GS_DYNAMIC),
                    };
                }
                if !p.texture.is_null() {
                    // libobs copies `h` rows of `w` pixels before returning.
                    (api.gs_texture_set_image)(p.texture, scratch.as_ptr(), w * 4, false);
                }
            }
        }
        for (_, _, t) in spare.drain(..) {
            unsafe { (api.gs_texture_destroy)(t) };
        }
    }

    unsafe fn free(&mut self, api: &Api) {
        for p in &mut self.parts {
            if !p.texture.is_null() {
                self.spare.push((0, 0, std::mem::replace(&mut p.texture, std::ptr::null_mut())));
            }
            p.stale = true;
        }
        for (_, _, t) in self.spare.drain(..) {
            unsafe { (api.gs_texture_destroy)(t) };
        }
    }
}

type Picture = Arc<Mutex<Shown>>;
type Pictures = (Arc<Api>, HashMap<String, Picture>);

/// libobs creates sources through C callbacks, which can only find the
/// overlays through a global. There is one engine per process.
static PICTURES: Mutex<Option<Pictures>> = Mutex::new(None);

fn picture(id: &str) -> Option<(Arc<Api>, Picture)> {
    let mut g = lock(&PICTURES);
    let (api, all) = g.as_mut()?;
    Some((api.clone(), all.entry(id.to_string()).or_default().clone()))
}

/// What libobs hands back to the callbacks for one source.
struct Layer {
    api: Arc<Api>,
    picture: Picture,
}

unsafe extern "C" fn get_name(_: Ptr) -> *const c_char {
    c"Rogue Studio overlay".as_ptr()
}

unsafe extern "C" fn create(settings: Ptr, _source: Ptr) -> Ptr {
    let api = lock(&PICTURES).as_ref().map(|(a, _)| a.clone());
    let id = api.and_then(|a| unsafe { crate::from_c((a.obs_data_get_string)(settings, c"overlay".as_ptr())) }).unwrap_or_default();
    let Some((api, picture)) = picture(&id) else { return std::ptr::null_mut() };
    lock(&picture).users += 1;
    Box::into_raw(Box::new(Layer { api, picture })).cast()
}

unsafe extern "C" fn destroy(data: Ptr) {
    if data.is_null() {
        return;
    }
    // SAFETY: `data` came from `create` and libobs is done with it.
    let l = unsafe { Box::from_raw(data.cast::<Layer>()) };
    // Graphics first, then the picture: the order the graphics thread uses.
    unsafe { (l.api.obs_enter_graphics)() };
    let mut p = lock(&l.picture);
    p.users -= 1;
    if p.users == 0 {
        unsafe { p.free(&l.api) };
    }
    drop(p);
    unsafe { (l.api.obs_leave_graphics)() };
}

unsafe extern "C" fn get_width(data: Ptr) -> u32 {
    // SAFETY: as in `render`.
    unsafe { data.cast::<Layer>().as_ref() }.map_or(0, |l| lock(&l.picture).size.0)
}

unsafe extern "C" fn get_height(data: Ptr) -> u32 {
    // SAFETY: as in `render`.
    unsafe { data.cast::<Layer>().as_ref() }.map_or(0, |l| lock(&l.picture).size.1)
}

unsafe extern "C" fn render(data: Ptr, effect: Ptr) {
    // SAFETY: `data` is the Layer from `create`, alive until `destroy`.
    let Some(l) = (unsafe { data.cast::<Layer>().as_ref() }) else { return };
    let api = &l.api;
    let mut p = lock(&l.picture);
    unsafe {
        p.upload(api);
        if p.parts.iter().all(|p| p.texture.is_null()) {
            return;
        }
        // The same way libobs's image source draws.
        (api.gs_blend_state_push)();
        (api.gs_blend_function)(ffi::GS_BLEND_ONE, ffi::GS_BLEND_INVSRCALPHA);
        let image = (api.gs_effect_get_param_by_name)(effect, c"image".as_ptr());
        let linear = (api.gs_get_linear_srgb)();
        let before = (api.gs_framebuffer_srgb_enabled)();
        if linear {
            (api.gs_enable_framebuffer_srgb)(true);
        }
        for part in p.parts.iter().filter(|p| !p.texture.is_null()) {
            if linear {
                (api.gs_effect_set_texture_srgb)(image, part.texture);
            } else {
                (api.gs_effect_set_texture)(image, part.texture);
            }
            (api.gs_matrix_push)();
            (api.gs_matrix_translate3f)(part.area.x0 as f32, part.area.y0 as f32, 0.0);
            (api.gs_draw_sprite)(part.texture, 0, 0, 0);
            (api.gs_matrix_pop)();
        }
        (api.gs_blend_state_pop)();
        (api.gs_enable_framebuffer_srgb)(before);
    }
}

pub fn register(api: &Arc<Api>) {
    *lock(&PICTURES) = Some((api.clone(), HashMap::new()));
    let info = ffi::obs_source_info {
        id: c"rogue_overlay".as_ptr(),
        type_: ffi::OBS_SOURCE_TYPE_INPUT,
        output_flags: ffi::OBS_SOURCE_VIDEO | ffi::OBS_SOURCE_SRGB | ffi::OBS_SOURCE_DO_NOT_DUPLICATE,
        get_name,
        create,
        destroy,
        get_width,
        get_height,
        unused: [0; 8],
        video_render: render,
        rest: [0; ffi::OBS_SOURCE_INFO_SIZE - 128],
    };
    unsafe { (api.obs_register_source_s)(&info, ffi::OBS_SOURCE_INFO_SIZE) };
}

/// Forgets every overlay; the engine is shutting down.
pub fn unregister() {
    *lock(&PICTURES) = None;
}

/// Which overlay each live overlay source shows.
#[derive(Default)]
pub struct Overlays {
    sources: RefCell<Vec<(String, Ptr)>>,
}

impl Overlays {
    pub fn add(&self, overlay_id: &str, src: Ptr) {
        self.sources.borrow_mut().push((overlay_id.to_string(), src));
    }

    pub fn forget(&self, src: Ptr) {
        self.sources.borrow_mut().retain(|(_, s)| *s != src);
    }

    /// Pictures whose sizes don't add up are ignored.
    pub fn push(&self, overlay_id: &str, p: &OverlayPicture) {
        let inside = |a: &Area| a.x0 < a.x1 && a.y0 < a.y1 && a.x1 <= p.width && a.y1 <= p.height;
        if p.rgba.len() != p.width as usize * p.height as usize * 4 || !p.parts.iter().all(inside) {
            return;
        }
        if let Some((_, shown)) = picture(overlay_id) {
            lock(&shown).set(p);
        }
    }

    pub fn active(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.sources.borrow().iter().map(|(id, _)| id.clone()).collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// The overlay was deleted: layers still showing it go blank.
    pub fn drop_frame(&self, overlay_id: &str) {
        let Some((_, shown)) = picture(overlay_id) else { return };
        lock(&shown).set(&OverlayPicture::default());
        if let Some((_, all)) = lock(&PICTURES).as_mut()
            && lock(&shown).users == 0
        {
            all.remove(overlay_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x0: u32, y0: u32, x1: u32, y1: u32) -> Area {
        Area { x0, y0, x1, y1 }
    }

    #[test]
    fn only_touched_parts_are_uploaded_again() {
        let (a, b) = (area(0, 0, 4, 4), area(8, 0, 12, 4));
        let p = |parts: Vec<Area>, changed: Vec<Area>| OverlayPicture { width: 16, height: 4, rgba: Arc::new(vec![0; 256]), parts, changed };
        let mut s = Shown::default();
        s.set(&p(vec![a, b], vec![area(0, 0, 16, 4)]));
        assert!(s.parts.iter().all(|p| p.stale));
        s.parts.iter_mut().for_each(|p| p.stale = false);
        s.set(&p(vec![b, a], vec![area(9, 1, 10, 2)]));
        let stale = |s: &Shown| s.parts.iter().map(|p| (p.area, p.stale)).collect::<Vec<_>>();
        assert_eq!(stale(&s), [(b, true), (a, false)]);
        // A change that hasn't been drawn yet isn't lost by the next one.
        s.set(&p(vec![a, b], vec![a]));
        assert_eq!(stale(&s), [(a, true), (b, true)]);
    }
}
