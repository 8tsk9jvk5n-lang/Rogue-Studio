//! Per-OS libobs source ids, device property names and default paths.
//!
//! Windows ids are from OBS's win-dshow, win-wasapi and win-capture plugins;
//! macOS ids from mac-avcapture, mac-capture and coreaudio. Linux ids were
//! verified at runtime against libobs 30 (see the integration test).
//! Windows and macOS entries must be confirmed on real machines.

use rogue_studio_core::media::DeviceKind;

/// Candidate input ids, first available wins, and the list property that
/// enumerates devices.
pub struct InputMapping {
    pub ids: &'static [&'static str],
    pub device_property: &'static str,
    /// The property stores an integer (e.g. X11 screen index), not a string.
    pub device_is_int: bool,
}

#[cfg(target_os = "windows")]
pub fn input(kind: DeviceKind) -> InputMapping {
    match kind {
        DeviceKind::Camera | DeviceKind::CaptureCard => InputMapping { ids: &["dshow_input"], device_property: "video_device_id", device_is_int: false },
        DeviceKind::Microphone => InputMapping { ids: &["wasapi_input_capture"], device_property: "device_id", device_is_int: false },
        DeviceKind::AudioOutput => InputMapping { ids: &["wasapi_output_capture"], device_property: "device_id", device_is_int: false },
        DeviceKind::Display => InputMapping { ids: &["monitor_capture"], device_property: "monitor_id", device_is_int: false },
        DeviceKind::Window => InputMapping { ids: &["window_capture"], device_property: "window", device_is_int: false },
    }
}

#[cfg(target_os = "macos")]
pub fn input(kind: DeviceKind) -> InputMapping {
    match kind {
        DeviceKind::Camera | DeviceKind::CaptureCard => {
            InputMapping { ids: &["macos-avcapture", "av_capture_input"], device_property: "device", device_is_int: false }
        }
        DeviceKind::Microphone => InputMapping { ids: &["coreaudio_input_capture"], device_property: "device_id", device_is_int: false },
        DeviceKind::AudioOutput => InputMapping { ids: &["coreaudio_output_capture"], device_property: "device_id", device_is_int: false },
        DeviceKind::Display => InputMapping { ids: &["screen_capture"], device_property: "display_uuid", device_is_int: false },
        DeviceKind::Window => InputMapping { ids: &["screen_capture"], device_property: "window", device_is_int: false },
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn input(kind: DeviceKind) -> InputMapping {
    match kind {
        DeviceKind::Camera | DeviceKind::CaptureCard => InputMapping { ids: &["v4l2_input"], device_property: "device_id", device_is_int: false },
        DeviceKind::Microphone => InputMapping { ids: &["pulse_input_capture"], device_property: "device_id", device_is_int: false },
        DeviceKind::AudioOutput => InputMapping { ids: &["pulse_output_capture"], device_property: "device_id", device_is_int: false },
        DeviceKind::Display => InputMapping { ids: &["xshm_input"], device_property: "screen", device_is_int: true },
        DeviceKind::Window => InputMapping { ids: &["xcomposite_input"], device_property: "capture_window", device_is_int: false },
    }
}

/// win-capture's game capture (Windows only).
pub const GAME_CAPTURE_ID: &str = "game_capture";
/// win-wasapi's per-application audio (Windows 10 2004+).
pub const APP_AUDIO_ID: &str = "wasapi_process_output_capture";
/// obs-browser: a web page.
pub const BROWSER_ID: &str = "browser_source";
/// win-capture's window matching: 0 class, 1 title, 2 executable.
pub const WINDOW_PRIORITY_EXE: i64 = 2;

pub enum Setting<'a> {
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Str(&'a str),
    #[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
    Int(i64),
    Bool(bool),
}

type Set<'f> = dyn FnMut(&str, Setting<'_>) -> rogue_studio_core::CoreResult<()> + 'f;

/// Window capture settings for this OS. `window` is an id from the window list.
#[cfg(target_os = "windows")]
pub fn window_capture_settings(window: &str, cursor: bool, set: &mut Set<'_>) -> rogue_studio_core::CoreResult<()> {
    set("window", Setting::Str(window))?;
    set("cursor", Setting::Bool(cursor))?;
    // 0 = automatic (Windows Graphics Capture where available, else BitBlt).
    set("method", Setting::Int(0))
}

/// macOS ScreenCaptureKit: type 1 = one window; window ids are numbers that
/// change when the app restarts.
#[cfg(target_os = "macos")]
pub fn window_capture_settings(window: &str, cursor: bool, set: &mut Set<'_>) -> rogue_studio_core::CoreResult<()> {
    let id: i64 = window.parse().map_err(|_| rogue_studio_core::CoreError::validation("Choose the window again (macOS gives windows new ids when an app restarts)."))?;
    set("type", Setting::Int(1))?;
    set("window", Setting::Int(id))?;
    set("show_cursor", Setting::Bool(cursor))
}

/// Linux (X11 XComposite).
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn window_capture_settings(window: &str, cursor: bool, set: &mut Set<'_>) -> rogue_studio_core::CoreResult<()> {
    set("capture_window", Setting::Str(window))?;
    set("show_cursor", Setting::Bool(cursor))
}

pub const COLOR_SOURCE_IDS: &[&str] = &["color_source_v3", "color_source_v2", "color_source"];
pub const IMAGE_SOURCE_IDS: &[&str] = &["image_source"];
pub const MEDIA_SOURCE_IDS: &[&str] = &["ffmpeg_source"];

/// Video encoders in preference order: hardware first, x264 last.
pub const VIDEO_ENCODER_PREFERENCE: &[&str] = &[
    "obs_nvenc_h264_tex",
    "jim_nvenc",
    "ffmpeg_nvenc",
    "obs_qsv11_v2",
    "obs_qsv11",
    "h264_texture_amf",
    "com.apple.videotoolbox.videoencoder.ave.avc",
    "com.apple.videotoolbox.videoencoder.h264.gva",
    "ffmpeg_vaapi_tex",
    "obs_x264",
];

/// Encoder ids that are software-only, used to separate hardware encoders.
pub const SOFTWARE_VIDEO_ENCODERS: &[&str] = &["obs_x264", "ffmpeg_svt_av1", "ffmpeg_aom_av1"];

pub const AUDIO_ENCODER_PREFERENCE: &[&str] = &["ffmpeg_aac", "CoreAudio_AAC", "libfdk_aac"];

#[cfg(target_os = "windows")]
pub const GRAPHICS_MODULE: &str = "libobs-d3d11";
#[cfg(not(target_os = "windows"))]
pub const GRAPHICS_MODULE: &str = "libobs-opengl";

#[cfg(target_os = "windows")]
pub const LIBRARY_CANDIDATES: &[&str] = &["obs.dll"];
#[cfg(target_os = "macos")]
pub const LIBRARY_CANDIDATES: &[&str] = &["libobs.framework/Versions/A/libobs", "libobs.framework/libobs", "libobs.dylib"];
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub const LIBRARY_CANDIDATES: &[&str] = &["libobs.so.30", "libobs.so.0", "libobs.so"];

/// Plugins Rogue Studio loads. libobs treats a non-empty "safe module" list
/// as an allowlist, which keeps OBS's own Qt UI plugins (websocket, frontend
/// tools, DeckLink UI) out of the process: they need a Qt application and
/// abort without one.
#[cfg(target_os = "windows")]
pub const MODULE_ALLOWLIST: &[&str] = &[
    "image-source", "obs-ffmpeg", "obs-filters", "obs-outputs", "obs-transitions", "obs-x264", "rtmp-services",
    "obs-text", "win-capture", "win-dshow", "win-wasapi", "obs-nvenc", "obs-qsv11", "coreaudio-encoder", "obs-browser",
];
#[cfg(target_os = "macos")]
pub const MODULE_ALLOWLIST: &[&str] = &[
    "image-source", "obs-ffmpeg", "obs-filters", "obs-outputs", "obs-transitions", "obs-x264", "rtmp-services",
    "text-freetype2", "mac-capture", "mac-avcapture", "mac-videotoolbox", "coreaudio-encoder",
];
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub const MODULE_ALLOWLIST: &[&str] = &[
    "image-source", "obs-ffmpeg", "obs-filters", "obs-outputs", "obs-transitions", "obs-x264", "rtmp-services",
    "text-freetype2", "linux-capture", "linux-pulseaudio", "linux-alsa", "linux-v4l2", "linux-pipewire", "obs-browser",
];
