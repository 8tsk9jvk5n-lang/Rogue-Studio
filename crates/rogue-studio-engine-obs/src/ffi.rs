//! Minimal libobs C API, loaded at runtime with `libloading`.
//!
//! Runtime loading (instead of link-time) means Rogue Studio builds on any
//! machine and starts even when libobs is missing; the engine then reports
//! "not installed" with the paths it tried.
//!
//! Struct layouts and enum values were checked against libobs 30 headers with
//! a C `offsetof` program (obs_video_info: 56 bytes; see `layout` test).

#![allow(non_camel_case_types, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_int, c_void};

use libloading::Library;

pub type Ptr = *mut c_void;

#[repr(C)]
pub struct obs_video_info {
    pub graphics_module: *const c_char,
    pub fps_num: u32,
    pub fps_den: u32,
    pub base_width: u32,
    pub base_height: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub output_format: u32,
    pub adapter: u32,
    pub gpu_conversion: bool,
    pub colorspace: u32,
    pub range: u32,
    pub scale_type: u32,
}

#[repr(C)]
pub struct obs_audio_info {
    pub samples_per_sec: u32,
    pub speakers: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct vec2 {
    pub x: f32,
    pub y: f32,
}

/// libobs's vec4 is an SSE register, so it must be 16-byte aligned.
#[repr(C, align(16))]
pub struct vec4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

pub const GS_RGBA: c_int = 3;
pub const GS_DYNAMIC: u32 = 1 << 1;
pub const GS_ZS_NONE: c_int = 0;
pub const GS_CLEAR_COLOR: u32 = 1;
pub const GS_BLEND_ZERO: c_int = 0;
pub const GS_BLEND_ONE: c_int = 1;
pub const GS_BLEND_INVSRCALPHA: c_int = 5;

#[repr(C)]
pub struct obs_sceneitem_crop {
    pub left: c_int,
    pub top: c_int,
    pub right: c_int,
    pub bottom: c_int,
}

pub const OBS_BOUNDS_NONE: c_int = 0;


/// Size of `struct obs_source_info` in the libobs 30.0 headers. libobs
/// zero-fills the rest when a newer version's struct is larger.
pub const OBS_SOURCE_INFO_SIZE: usize = 408;
pub const OBS_SOURCE_TYPE_INPUT: u32 = 0;
pub const OBS_SOURCE_VIDEO: u32 = 1 << 0;
pub const OBS_SOURCE_SRGB: u32 = 1 << 15;
pub const OBS_SOURCE_DO_NOT_DUPLICATE: u32 = 1 << 7;

/// The fields of `struct obs_source_info` Rogue Studio uses; the rest stay zero.
#[repr(C)]
pub struct obs_source_info {
    pub id: *const c_char,
    pub type_: u32,
    pub output_flags: u32,
    pub get_name: unsafe extern "C" fn(Ptr) -> *const c_char,
    pub create: unsafe extern "C" fn(Ptr, Ptr) -> Ptr,
    pub destroy: unsafe extern "C" fn(Ptr),
    pub get_width: unsafe extern "C" fn(Ptr) -> u32,
    pub get_height: unsafe extern "C" fn(Ptr) -> u32,
    /// get_defaults … video_tick
    pub unused: [usize; 8],
    pub video_render: unsafe extern "C" fn(Ptr, Ptr),
    pub rest: [u8; OBS_SOURCE_INFO_SIZE - 128],
}

pub type RenderedCallback = unsafe extern "C" fn(Ptr);
pub type SignalCallback = unsafe extern "C" fn(Ptr, Ptr);
/// magnitude, peak, input_peak: arrays of MAX_AUDIO_CHANNELS floats (dBFS).
pub type VolmeterCallback = unsafe extern "C" fn(Ptr, *const f32, *const f32, *const f32);
pub const MAX_AUDIO_CHANNELS: usize = 8;
pub const OBS_FADER_LOG: c_int = 2;
pub const OBS_TRANSITION_MODE_AUTO: c_int = 0;

/// libobs calldata_t; zero-initialised = empty argument list.
#[repr(C)]
pub struct calldata {
    pub stack: *mut u8,
    pub size: usize,
    pub capacity: usize,
    pub fixed: bool,
}
pub const VIDEO_FORMAT_I420: u32 = 1;
pub const VIDEO_FORMAT_NV12: u32 = 2;
pub const VIDEO_FORMAT_I444: u32 = 10;
pub const VIDEO_FORMAT_P010: u32 = 18;
pub const VIDEO_CS_709: u32 = 2;
pub const VIDEO_CS_SRGB: u32 = 3;
pub const VIDEO_CS_2100_PQ: u32 = 4;
pub const VIDEO_CS_2100_HLG: u32 = 5;
pub const VIDEO_RANGE_PARTIAL: u32 = 1;
pub const VIDEO_RANGE_FULL: u32 = 2;
pub const OBS_SCALE_BICUBIC: u32 = 2;
pub const OBS_SCALE_BILINEAR: u32 = 3;
pub const OBS_SCALE_LANCZOS: u32 = 4;
pub const OBS_SCALE_AREA: u32 = 5;
pub const SPEAKERS_MONO: u32 = 1;
pub const SPEAKERS_STEREO: u32 = 2;
pub const OBS_COMBO_FORMAT_INT: c_int = 1;
pub const OBS_COMBO_FORMAT_STRING: c_int = 3;
pub const OBS_BOUNDS_SCALE_INNER: c_int = 2;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub const OBS_NIX_PLATFORM_X11_EGL: c_int = 1;
pub const LOG_ERROR: c_int = 100;
pub const LOG_WARNING: c_int = 200;
pub const LOG_INFO: c_int = 300;

pub type LogHandler = unsafe extern "C" fn(c_int, *const c_char, Ptr, Ptr);

macro_rules! obs_api {
    ($( fn $name:ident($($ty:ty),*) $(-> $ret:ty)?; )*) => {
        #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
        pub struct Api {
            $( pub $name: unsafe extern "C" fn($($ty),*) $(-> $ret)?, )*
            pub set_nix_platform: Option<unsafe extern "C" fn(c_int)>,
            pub set_nix_platform_display: Option<unsafe extern "C" fn(Ptr)>,
            // Never unloaded: libobs registers thread-local and exit-time
            // destructors, so unmapping it before process exit crashes.
            _lib: std::mem::ManuallyDrop<Library>,
        }

        impl Api {
            pub unsafe fn load(lib: Library) -> Result<Self, String> {
                unsafe {
                    $(
                        let $name = *lib
                            .get::<unsafe extern "C" fn($($ty),*) $(-> $ret)?>(concat!(stringify!($name), "\0").as_bytes())
                            .map_err(|e| format!("libobs is missing `{}`: {e}", stringify!($name)))?;
                    )*
                    let set_nix_platform = lib.get::<unsafe extern "C" fn(c_int)>(b"obs_set_nix_platform\0").ok().map(|s| *s);
                    let set_nix_platform_display = lib.get::<unsafe extern "C" fn(Ptr)>(b"obs_set_nix_platform_display\0").ok().map(|s| *s);
                    Ok(Api { $($name,)* set_nix_platform, set_nix_platform_display, _lib: std::mem::ManuallyDrop::new(lib) })
                }
            }
        }
    };
}

obs_api! {
    fn base_set_log_handler(Option<LogHandler>, Ptr);
    fn obs_startup(*const c_char, *const c_char, Ptr) -> bool;
    fn obs_shutdown();
    fn obs_get_version_string() -> *const c_char;
    fn obs_add_data_path(*const c_char);
    fn obs_reset_video(*mut obs_video_info) -> c_int;
    fn obs_reset_audio(*const obs_audio_info) -> bool;
    fn obs_add_module_path(*const c_char, *const c_char);
    fn obs_add_safe_module(*const c_char);
    fn obs_load_all_modules();
    fn obs_open_module(*mut Ptr, *const c_char, *const c_char) -> c_int;
    fn obs_init_module(Ptr) -> bool;
    fn obs_post_load_modules();
    fn obs_enum_input_types(usize, *mut *const c_char) -> bool;
    fn obs_enum_encoder_types(usize, *mut *const c_char) -> bool;
    fn obs_enum_output_types(usize, *mut *const c_char) -> bool;
    fn obs_get_encoder_type(*const c_char) -> c_int;
    fn obs_get_video() -> Ptr;
    fn obs_add_main_rendered_callback(RenderedCallback, Ptr);
    fn obs_remove_main_rendered_callback(RenderedCallback, Ptr);
    fn obs_render_main_texture();
    fn obs_source_video_render(Ptr);
    fn obs_source_inc_showing(Ptr);
    fn obs_source_dec_showing(Ptr);
    fn obs_enter_graphics();
    fn obs_leave_graphics();
    fn gs_texrender_create(c_int, c_int) -> Ptr;
    fn gs_texrender_destroy(Ptr);
    fn gs_texrender_reset(Ptr);
    fn gs_texrender_begin(Ptr, u32, u32) -> bool;
    fn gs_texrender_end(Ptr);
    fn gs_texrender_get_texture(Ptr) -> Ptr;
    fn gs_stagesurface_create(u32, u32, c_int) -> Ptr;
    fn gs_stagesurface_destroy(Ptr);
    fn gs_stage_texture(Ptr, Ptr);
    fn gs_stagesurface_map(Ptr, *mut *mut u8, *mut u32) -> bool;
    fn gs_stagesurface_unmap(Ptr);
    fn gs_clear(u32, *const vec4, f32, u8);
    fn gs_ortho(f32, f32, f32, f32, f32, f32);
    fn gs_blend_state_push();
    fn gs_blend_state_pop();
    fn gs_reset_blend_state();
    fn gs_blend_function(c_int, c_int);
    fn obs_get_audio() -> Ptr;
    fn obs_set_output_source(u32, Ptr);

    fn obs_data_create() -> Ptr;
    fn obs_data_release(Ptr);
    fn obs_data_set_string(Ptr, *const c_char, *const c_char);
    fn obs_data_set_int(Ptr, *const c_char, i64);
    fn obs_data_set_bool(Ptr, *const c_char, bool);
    fn obs_get_private_data() -> Ptr;
    fn obs_data_set_double(Ptr, *const c_char, f64);
    fn obs_transition_set(Ptr, Ptr);
    fn obs_transition_start(Ptr, c_int, u32, Ptr) -> bool;
    fn obs_source_filter_add(Ptr, Ptr);
    fn obs_source_set_audio_mixers(Ptr, u32);
    fn obs_output_get_proc_handler(Ptr) -> Ptr;
    fn proc_handler_call(Ptr, *const c_char, *mut calldata) -> bool;

    fn obs_source_create_private(*const c_char, *const c_char, Ptr) -> Ptr;
    fn obs_source_properties(Ptr) -> Ptr;
    fn obs_properties_get(Ptr, *const c_char) -> Ptr;
    fn obs_properties_destroy(Ptr);
    fn obs_property_list_format(Ptr) -> c_int;
    fn obs_property_list_item_count(Ptr) -> usize;
    fn obs_property_list_item_name(Ptr, usize) -> *const c_char;
    fn obs_property_list_item_string(Ptr, usize) -> *const c_char;
    fn obs_property_list_item_int(Ptr, usize) -> i64;
    fn obs_property_list_item_disabled(Ptr, usize) -> bool;

    fn obs_source_create(*const c_char, *const c_char, Ptr, Ptr) -> Ptr;
    fn obs_source_set_volume(Ptr, f32);
    fn obs_source_set_muted(Ptr, bool);
    fn obs_source_set_monitoring_type(Ptr, c_int);
    fn obs_source_media_get_state(Ptr) -> c_int;
    fn obs_volmeter_create(c_int) -> Ptr;
    fn obs_volmeter_destroy(Ptr);
    fn obs_volmeter_attach_source(Ptr, Ptr) -> bool;
    fn obs_volmeter_add_callback(Ptr, VolmeterCallback, Ptr);
    fn obs_volmeter_remove_callback(Ptr, VolmeterCallback, Ptr);
    fn obs_source_release(Ptr);
    fn obs_source_get_width(Ptr) -> u32;
    fn obs_source_get_height(Ptr) -> u32;
    fn obs_scene_create(*const c_char) -> Ptr;
    fn obs_scene_create_private(*const c_char) -> Ptr;
    fn obs_scene_release(Ptr);
    fn obs_scene_get_source(Ptr) -> Ptr;
    fn obs_scene_add(Ptr, Ptr) -> Ptr;
    fn obs_sceneitem_set_bounds_type(Ptr, c_int);
    fn obs_sceneitem_set_bounds(Ptr, *const vec2);
    fn obs_sceneitem_set_pos(Ptr, *const vec2);
    fn obs_sceneitem_set_scale(Ptr, *const vec2);
    fn obs_sceneitem_set_rot(Ptr, f32);
    fn obs_sceneitem_set_crop(Ptr, *const obs_sceneitem_crop);
    fn obs_sceneitem_set_visible(Ptr, bool);

    fn obs_video_encoder_create(*const c_char, *const c_char, Ptr, Ptr) -> Ptr;
    fn obs_audio_encoder_create(*const c_char, *const c_char, Ptr, usize, Ptr) -> Ptr;
    fn obs_encoder_set_video(Ptr, Ptr);
    fn obs_encoder_set_audio(Ptr, Ptr);
    fn obs_encoder_release(Ptr);

    fn obs_service_create(*const c_char, *const c_char, Ptr, Ptr) -> Ptr;
    fn obs_service_release(Ptr);

    fn obs_output_create(*const c_char, *const c_char, Ptr, Ptr) -> Ptr;
    fn obs_output_release(Ptr);
    fn obs_output_set_video_encoder(Ptr, Ptr);
    fn obs_output_set_audio_encoder(Ptr, Ptr, usize);
    fn obs_output_set_service(Ptr, Ptr);
    fn obs_output_set_reconnect_settings(Ptr, c_int, c_int);
    fn obs_output_get_signal_handler(Ptr) -> Ptr;
    fn signal_handler_connect(Ptr, *const c_char, SignalCallback, Ptr);
    fn signal_handler_disconnect(Ptr, *const c_char, SignalCallback, Ptr);
    fn calldata_get_data(Ptr, *const c_char, *mut c_void, usize) -> bool;
    fn obs_output_start(Ptr) -> bool;
    fn obs_output_stop(Ptr);
    fn obs_output_active(Ptr) -> bool;
    fn obs_output_reconnecting(Ptr) -> bool;
    fn obs_output_get_last_error(Ptr) -> *const c_char;
    fn obs_output_get_total_bytes(Ptr) -> u64;
    fn obs_output_get_total_frames(Ptr) -> c_int;
    fn obs_output_get_frames_dropped(Ptr) -> c_int;
    fn obs_output_get_connect_time_ms(Ptr) -> c_int;

    fn obs_register_source_s(*const obs_source_info, usize);
    fn obs_data_get_string(Ptr, *const c_char) -> *const c_char;
    fn gs_texture_create(u32, u32, c_int, u32, *const *const u8, u32) -> Ptr;
    fn gs_texture_destroy(Ptr);
    fn gs_texture_set_image(Ptr, *const u8, u32, bool);
    fn gs_effect_get_param_by_name(Ptr, *const c_char) -> Ptr;
    fn gs_effect_set_texture(Ptr, Ptr);
    fn gs_effect_set_texture_srgb(Ptr, Ptr);
    fn gs_draw_sprite(Ptr, u32, u32, u32);
    fn gs_matrix_push();
    fn gs_matrix_pop();
    fn gs_matrix_translate3f(f32, f32, f32);
    fn gs_get_linear_srgb() -> bool;
    fn gs_framebuffer_srgb_enabled() -> bool;
    fn gs_enable_framebuffer_srgb(bool);
}

/// Opens the X11 display libobs needs on Linux (development platform only).
#[cfg(target_os = "linux")]
pub fn open_x11_display() -> Result<(Library, Ptr), String> {
    unsafe {
        let lib = Library::new("libX11.so.6").map_err(|e| format!("libX11 not found: {e}"))?;
        let open = *lib
            .get::<unsafe extern "C" fn(*const c_char) -> Ptr>(b"XOpenDisplay\0")
            .map_err(|e| e.to_string())?;
        let display = open(std::ptr::null());
        if display.is_null() {
            return Err("No X11 display is available (is DISPLAY set?). Wayland sessions are not supported yet.".into());
        }
        Ok((lib, display))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_matches_libobs_headers() {
        // Values from offsetof()/sizeof() against libobs 30 obs.h.
        assert_eq!(std::mem::size_of::<obs_video_info>(), if cfg!(target_pointer_width = "64") { 56 } else { 52 });
        assert_eq!(std::mem::offset_of!(obs_video_info, fps_num), std::mem::size_of::<usize>());
        assert_eq!(std::mem::offset_of!(obs_video_info, gpu_conversion) - std::mem::offset_of!(obs_video_info, fps_num), 32);
        assert_eq!(std::mem::offset_of!(obs_video_info, scale_type) - std::mem::offset_of!(obs_video_info, fps_num), 44);
        assert_eq!(std::mem::size_of::<obs_audio_info>(), 8);
        assert_eq!(std::mem::size_of::<vec2>(), 8);
        assert_eq!(std::mem::size_of::<obs_sceneitem_crop>(), 16);
        assert_eq!((std::mem::size_of::<vec4>(), std::mem::align_of::<vec4>()), (16, 16));
        if cfg!(target_pointer_width = "64") {
            assert_eq!(std::mem::size_of::<calldata>(), 32);
        }
        if cfg!(target_pointer_width = "64") {
            // obs_source_info, measured with offsetof() on libobs 30 headers.
            assert_eq!(std::mem::size_of::<obs_source_info>(), OBS_SOURCE_INFO_SIZE);
            assert_eq!(std::mem::offset_of!(obs_source_info, create), 24);
            assert_eq!(std::mem::offset_of!(obs_source_info, destroy), 32);
            assert_eq!(std::mem::offset_of!(obs_source_info, get_height), 48);
            assert_eq!(std::mem::offset_of!(obs_source_info, video_render), 120);
        }
    }
}
