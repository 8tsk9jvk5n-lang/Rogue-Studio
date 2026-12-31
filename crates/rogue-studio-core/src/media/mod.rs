//! Engine-neutral media abstraction.
//!
//! The rest of Rogue Studio talks only to [`MediaEngine`] and the plain data
//! types in this module. No libobs, GStreamer or FFmpeg type may appear here
//! or leak past an adapter. This keeps the licensing decision (ADR-0002)
//! reversible: swapping engines means writing one adapter, not refactoring
//! the application.
//!
//! Milestone 1 ships [`UnavailableEngine`], which reports truthfully that no
//! engine is installed. It never pretends to find devices.

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};

mod studio;
pub use studio::*;

use crate::secrets::SecretString;
use crate::settings::ProfileSettings;
use crate::{CoreError, CoreResult};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DeviceKind {
    Camera,
    Microphone,
    AudioOutput,
    Display,
    Window,
    CaptureCard,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    /// Stable, engine-assigned identifier. Persisted in scenes.
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum EngineState {
    /// No engine is compiled in or its runtime is missing.
    NotInstalled { reason: String },
    Initializing,
    Ready,
    Failed { message: String },
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EngineCapabilities {
    pub camera_capture: bool,
    pub display_capture: bool,
    pub window_capture: bool,
    pub game_capture: bool,
    pub audio_input: bool,
    pub audio_output_capture: bool,
    pub application_audio_capture: bool,
    /// Web pages in a scene.
    pub browser: bool,
    pub rtmp_output: bool,
    pub recording: bool,
    pub replay_buffer: bool,
    /// Hardware encoders detected on this machine, e.g. "nvenc_h264".
    pub hardware_encoders: Vec<String>,
    /// Every video encoder the engine offers, hardware first.
    pub video_encoders: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub engine_id: String,
    pub engine_name: String,
    pub version: Option<String>,
    pub license: Option<String>,
    #[serde(flatten)]
    pub state: EngineState,
    pub capabilities: EngineCapabilities,
}

/// One layer of the program output, described without engine types.
/// Video layers are drawn bottom to top in the order given; audio layers are
/// mixed. Device ids come from [`MediaEngine::list_devices`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
// Fields are camelCase on the wire; aliases read data saved before 0.1.1 (snake_case).
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "kind")]
pub enum SourceSpec {
    /// Solid colour filling the canvas, 0xRRGGBBAA.
    ColorFill { rgba: u32 },
    /// `None` captures the primary display.
    Display {
        #[serde(alias = "device_id")]
        device_id: Option<String>,
    },
    Camera {
        #[serde(alias = "device_id")]
        device_id: String,
    },
    /// `None` uses the system default input.
    Microphone {
        #[serde(alias = "device_id")]
        device_id: Option<String>,
    },
    /// `None` uses the system default output.
    DesktopAudio {
        #[serde(alias = "device_id")]
        device_id: Option<String>,
    },
    Image { path: String },
    /// A video or audio file, optionally looping.
    MediaFile { path: String, looping: bool },
    /// An overlay drawn by Rogue Studio (see [`crate::overlays`]).
    Overlay { overlay_id: String },
    /// Windows: hooks a game's rendering (DirectX, OpenGL, Vulkan). Works in
    /// fullscreen and costs little. `window: None` captures whichever game
    /// is fullscreen; otherwise the game whose window id (from
    /// [`DeviceKind::Window`]) matches, by executable.
    GameCapture {
        #[serde(default)]
        window: Option<String>,
        #[serde(default)]
        capture_cursor: bool,
    },
    /// One application window (any OS). Window ids come from [`DeviceKind::Window`].
    WindowCapture {
        window: String,
        #[serde(default = "yes")]
        capture_cursor: bool,
    },
    /// Windows 10 (2004) and later: the sound of one application only.
    ApplicationAudio { window: String },
    /// A web page, such as an alert box or chat widget. Its sound goes to the mixer.
    Browser {
        url: String,
        /// Style of the page, on top of its own.
        #[serde(default)]
        css: String,
        width: u32,
        height: u32,
        /// Closes the page while it can't be seen; it loads again afterwards.
        #[serde(default)]
        close_when_hidden: bool,
    },
}

/// A page on the web, or a file on this computer.
fn is_page_address(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    ["https://", "http://", "file:///"].iter().any(|s| lower.len() > s.len() && lower.starts_with(s)) && !url.trim().contains(char::is_whitespace)
}

fn yes() -> bool {
    true
}

impl SourceSpec {
    /// Audio-only sources (routed to the mixer, never drawn).
    pub fn is_audio(&self) -> bool {
        matches!(self, SourceSpec::Microphone { .. } | SourceSpec::DesktopAudio { .. } | SourceSpec::ApplicationAudio { .. })
    }

    /// Sources that produce sound and appear in the audio mixer.
    pub fn has_audio(&self) -> bool {
        self.is_audio() || matches!(self, SourceSpec::MediaFile { .. } | SourceSpec::Browser { .. })
    }

    pub fn validate(&self) -> CoreResult<()> {
        match self {
            SourceSpec::Camera { device_id } if device_id.trim().is_empty() => {
                Err(CoreError::validation("Choose a camera."))
            }
            SourceSpec::Image { path } if !std::path::Path::new(path).is_absolute() => {
                Err(CoreError::validation("Image path must be an absolute path."))
            }
            SourceSpec::MediaFile { path, .. } if !std::path::Path::new(path).is_absolute() => {
                Err(CoreError::validation("Media file path must be an absolute path."))
            }
            SourceSpec::Overlay { overlay_id } if overlay_id.trim().is_empty() => Err(CoreError::validation("Choose an overlay.")),
            SourceSpec::WindowCapture { window, .. } if window.trim().is_empty() => Err(CoreError::validation("Choose a window.")),
            SourceSpec::ApplicationAudio { window } if window.trim().is_empty() => Err(CoreError::validation("Choose an application.")),
            SourceSpec::Browser { url, .. } if !is_page_address(url) => Err(CoreError::validation("Paste the whole address of the page, starting with https://.")),
            SourceSpec::Browser { width, height, .. } if !(16..=7680).contains(width) || !(16..=4320).contains(height) => {
                Err(CoreError::validation("The size of the page must be between 16 × 16 and 7680 × 4320."))
            }
            SourceSpec::GameCapture { window: Some(w), .. } if w.trim().is_empty() => Err(CoreError::validation("Choose a game window, or capture any fullscreen game.")),
            _ => Ok(()),
        }
    }
}

/// Position, size and crop of a video layer, in canvas pixels.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Transform {
    /// Scale to fit the canvas, keeping aspect ratio (ignores x/y/scale).
    pub fit: bool,
    pub x: f32,
    pub y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    /// Degrees, clockwise.
    pub rotation: f32,
    pub crop_left: u32,
    pub crop_top: u32,
    pub crop_right: u32,
    pub crop_bottom: u32,
}

impl Default for Transform {
    fn default() -> Self {
        Transform { fit: true, x: 0.0, y: 0.0, scale_x: 1.0, scale_y: 1.0, rotation: 0.0, crop_left: 0, crop_top: 0, crop_right: 0, crop_bottom: 0 }
    }
}

impl Transform {
    pub fn validate(&self) -> CoreResult<()> {
        let finite = [self.x, self.y, self.scale_x, self.scale_y, self.rotation].iter().all(|v| v.is_finite());
        if !finite {
            return Err(CoreError::validation("Transform values must be numbers."));
        }
        if !(0.01..=100.0).contains(&self.scale_x.abs()) || !(0.01..=100.0).contains(&self.scale_y.abs()) {
            return Err(CoreError::validation("Scale must be between 1% and 10,000%."));
        }
        if self.x.abs() > 100_000.0 || self.y.abs() > 100_000.0 {
            return Err(CoreError::validation("Position is far outside the canvas."));
        }
        if !(-360.0..=360.0).contains(&self.rotation) {
            return Err(CoreError::validation("Rotation must be between -360° and 360°."));
        }
        if [self.crop_left, self.crop_top, self.crop_right, self.crop_bottom].iter().any(|&c| c > 16_384) {
            return Err(CoreError::validation("Crop values must be 16,384 pixels or less."));
        }
        Ok(())
    }
}

/// The size of a layer's own picture, before crop and scale.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LayerSize {
    pub id: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum Monitoring {
    /// Heard by viewers only.
    #[default]
    Off,
    /// Heard in your headphones only (not streamed).
    MonitorOnly,
    /// Heard by viewers and in your headphones.
    MonitorAndOutput,
}

/// Mixer settings for a source that produces sound.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioProps {
    /// Gain in dB. 0 = unchanged; at or below MIN_VOLUME_DB = silent.
    pub volume_db: f32,
    pub muted: bool,
    pub monitoring: Monitoring,
    /// Bit mask of recording tracks 1-6 this source plays on (bit 0 = track 1,
    /// which is also the stream mix).
    pub tracks: u8,
}

impl AudioProps {
    pub const MIN_VOLUME_DB: f32 = -60.0;
    pub const MAX_VOLUME_DB: f32 = 20.0;

    pub fn validate(&self) -> CoreResult<()> {
        if !self.volume_db.is_finite() || !(-100.0..=Self::MAX_VOLUME_DB).contains(&self.volume_db) {
            return Err(CoreError::validation("Volume must be between -100 dB and +20 dB."));
        }
        if self.tracks > 0b11_1111 {
            return Err(CoreError::validation("Audio tracks must be between 1 and 6."));
        }
        Ok(())
    }

    /// Linear multiplier libobs-style engines expect.
    pub fn multiplier(&self) -> f32 {
        if self.volume_db <= Self::MIN_VOLUME_DB { 0.0 } else { 10f32.powf(self.volume_db / 20.0) }
    }
}

impl Default for AudioProps {
    fn default() -> Self {
        AudioProps { volume_db: 0.0, muted: false, monitoring: Monitoring::Off, tracks: 1 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProgramItem {
    /// Caller's stable id for this layer (the scene item id); audio levels
    /// are reported per id.
    pub id: String,
    pub source: SourceSpec,
    pub transform: Transform,
    pub visible: bool,
    pub audio: AudioProps,
    pub filters: Vec<FilterSpec>,
}

impl ProgramItem {
    /// A visible, canvas-fitted layer at unity gain.
    pub fn fitted(source: SourceSpec) -> Self {
        ProgramItem { id: uuid::Uuid::new_v4().to_string(), source, transform: Transform::default(), visible: true, audio: AudioProps::default(), filters: Vec::new() }
    }
}

/// Live level of one audio layer, in dBFS per channel (-inf for silence).
/// Levels are measured at the source (after volume, before mute), so a
/// muted microphone still shows that it is picking up sound; `muted` says
/// whether that sound reaches the output.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AudioLevel {
    pub id: String,
    pub muted: bool,
    pub peak_db: Vec<f32>,
    pub magnitude_db: Vec<f32>,
}

/// What the program output shows: items bottom to top.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProgramSpec {
    pub items: Vec<ProgramItem>,
}

/// Where to send a stream. The key is a secret and never logged.
#[derive(Debug)]
pub struct StreamTarget {
    pub server_url: String,
    pub stream_key: SecretString,
}

impl StreamTarget {
    pub fn validate(&self) -> CoreResult<()> {
        let url = self.server_url.trim();
        let lower = url.to_ascii_lowercase();
        let rest = lower
            .strip_prefix("rtmp://")
            .or_else(|| lower.strip_prefix("rtmps://"))
            .ok_or_else(|| CoreError::validation("Server URL must start with rtmp:// or rtmps://."))?;
        if rest.split('/').next().unwrap_or("").is_empty() {
            return Err(CoreError::validation("Server URL is missing a host name."));
        }
        if url.chars().any(char::is_whitespace) {
            return Err(CoreError::validation("Server URL cannot contain spaces."));
        }
        let key = self.stream_key.expose_secret();
        if key.is_empty() {
            return Err(CoreError::validation("Enter a stream key."));
        }
        if key.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(CoreError::validation(
                "The stream key contains spaces or invisible characters; copy it again from your platform.",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StreamEncoding {
    pub video_bitrate_kbps: u32,
    pub audio_bitrate_kbps: u32,
    pub keyframe_interval_sec: u32,
    /// Specific encoder id, or `None` for the best available (hardware first).
    pub video_encoder: Option<String>,
}

impl Default for StreamEncoding {
    fn default() -> Self {
        StreamEncoding { video_bitrate_kbps: 4500, audio_bitrate_kbps: 160, keyframe_interval_sec: 2, video_encoder: None }
    }
}

impl StreamEncoding {
    pub fn validate(&self) -> CoreResult<()> {
        if !(300..=51_000).contains(&self.video_bitrate_kbps) {
            return Err(CoreError::validation("Video bitrate must be between 300 and 51,000 kbps."));
        }
        if !(32..=320).contains(&self.audio_bitrate_kbps) {
            return Err(CoreError::validation("Audio bitrate must be between 32 and 320 kbps."));
        }
        if !(1..=10).contains(&self.keyframe_interval_sec) {
            return Err(CoreError::validation("Keyframe interval must be between 1 and 10 seconds."));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum OutputState {
    Idle,
    Connecting,
    Live,
    /// Connection lost; libobs is retrying with increasing delays.
    Reconnecting,
    Stopped { error: Option<String> },
}

/// Measured by the engine; nothing here is estimated.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OutputStats {
    #[serde(flatten)]
    pub state: OutputState,
    pub video_encoder: Option<String>,
    pub total_bytes: u64,
    pub total_frames: u64,
    pub dropped_frames: u64,
    /// Average over the interval since the previous stats call.
    pub bitrate_kbps: Option<f64>,
    pub connect_time_ms: Option<u32>,
    pub uptime_ms: Option<u64>,
    /// The video encoder is shared with another destination (same settings).
    pub encoder_shared: bool,
}

/// How an output retries after losing its connection. libobs grows the
/// delay between attempts on its own, starting from `delay_sec`.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Reconnect {
    pub retries: u32,
    pub delay_sec: u32,
}

impl Default for Reconnect {
    fn default() -> Self {
        Reconnect { retries: 20, delay_sec: 2 }
    }
}

impl OutputStats {
    pub fn idle() -> Self {
        OutputStats {
            state: OutputState::Idle,
            video_encoder: None,
            total_bytes: 0,
            total_frames: 0,
            dropped_frames: 0,
            bitrate_kbps: None,
            connect_time_ms: None,
            uptime_ms: None,
            encoder_shared: false,
        }
    }
}

fn unavailable<T>() -> CoreResult<T> {
    Err(CoreError::Engine(UNAVAILABLE_REASON.into()))
}

/// The contract every media-engine adapter implements. It grows milestone by
/// milestone (scenes, sources, outputs). Methods with default bodies report
/// the engine as unavailable, so placeholder engines stay honest.
pub trait MediaEngine: Send + Sync {
    fn status(&self) -> EngineStatus;
    fn list_devices(&self, kind: DeviceKind) -> CoreResult<Vec<Device>>;

    /// Applies canvas, output resolution, frame rate and colour settings.
    /// Refused while an output is active.
    fn apply_profile(&self, _settings: &ProfileSettings) -> CoreResult<()> {
        unavailable()
    }

    /// Replaces what the program output shows and plays.
    fn set_program(&self, _program: &ProgramSpec) -> CoreResult<()> {
        unavailable()
    }

    fn start_stream(&self, _target: &StreamTarget, _encoding: &StreamEncoding) -> CoreResult<()> {
        unavailable()
    }

    fn stop_stream(&self) -> CoreResult<()> {
        unavailable()
    }

    fn stream_stats(&self) -> CoreResult<OutputStats> {
        Ok(OutputStats::idle())
    }

    /// Starts or stops producing preview frames. Engines stop all preview
    /// work while disabled so a hidden Studio costs nothing.
    /// Starts a named output (one per destination). Outputs whose encoding
    /// settings match share one video and one audio encoder.
    fn start_output(&self, _id: &str, _target: &StreamTarget, _encoding: &StreamEncoding, _reconnect: Reconnect) -> CoreResult<()> {
        unavailable()
    }

    fn stop_output(&self, _id: &str) -> CoreResult<()> {
        Ok(())
    }

    fn output_stats(&self, _id: &str) -> CoreResult<OutputStats> {
        Ok(OutputStats::idle())
    }

    fn set_preview(&self, _enabled: bool) -> CoreResult<()> {
        unavailable()
    }

    /// The most recent preview frame, if preview is enabled.
    fn preview_frame(&self) -> Option<PreviewFrame> {
        self.preview_feed(false).and_then(|f| f.latest())
    }

    /// Frames of the program (or, with `studio`, of the Studio-mode scene) as
    /// they arrive. `None` while that preview is off.
    fn preview_feed(&self, _studio: bool) -> Option<Arc<PreviewFeed>> {
        None
    }

    /// Called every few seconds: lets the engine slow down or rest when
    /// nobody sees, records or streams its picture. True while an output
    /// (stream, recording, replay buffer) runs.
    fn settle(&self) -> bool {
        false
    }

    /// False while the engine rests: nobody sees the program, so overlays
    /// needn't be redrawn.
    fn picture_in_use(&self) -> bool {
        true
    }

    /// `notify` is called when overlay layers come or go and when the engine
    /// starts or stops resting. It must not call the engine.
    fn on_layers_changed(&self, _notify: Arc<dyn Fn() + Send + Sync>) {}

    /// Current meter readings for every audio layer in the program.
    fn audio_levels(&self) -> Vec<AudioLevel> {
        Vec::new()
    }

    fn set_transition(&self, _transition: &TransitionSpec) -> CoreResult<()> {
        unavailable()
    }

    /// Shows a new picture on every layer that displays this overlay. Engines
    /// keep it, so layers created later start with it.
    fn push_overlay_frame(&self, _overlay_id: &str, _picture: &OverlayPicture) {}

    /// Overlays that some program or Studio-mode layer currently shows.
    fn active_overlays(&self) -> Vec<String> {
        Vec::new()
    }

    /// Plays an audio file once, on top of the program. `volume` is 0.0–1.0;
    /// `route` says who hears it.
    fn play_sound(&self, _path: &str, _volume: f32, _route: Monitoring) -> CoreResult<()> {
        unavailable()
    }

    /// Frees sounds that have ended; returns how many still play.
    fn sounds_playing(&self) -> usize {
        0
    }

    /// Forgets the kept frame of a deleted overlay.
    fn forget_overlay(&self, _overlay_id: &str) {}

    /// How big each layer's own picture is now, in pixels. Layers without a
    /// picture (sound, a camera that isn't there) are left out.
    fn layer_sizes(&self, _program: &ProgramSpec) -> Vec<LayerSize> {
        Vec::new()
    }

    /// Like `set_program`, but animated with the configured transition.
    fn transition_to(&self, program: &ProgramSpec) -> CoreResult<()> {
        self.set_program(program)
    }

    /// Studio mode: build (Some) or drop (None) the off-air preview scene.
    fn set_studio_preview(&self, _program: Option<&ProgramSpec>) -> CoreResult<()> {
        unavailable()
    }

    fn studio_preview_frame(&self) -> Option<PreviewFrame> {
        self.preview_feed(true).and_then(|f| f.latest())
    }

    fn start_recording(&self, _request: &RecordingRequest) -> CoreResult<()> {
        unavailable()
    }

    fn stop_recording(&self) -> CoreResult<()> {
        unavailable()
    }

    fn recording_stats(&self) -> RecordingStats {
        RecordingStats::idle()
    }

    fn start_replay_buffer(&self, _request: &ReplayRequest) -> CoreResult<()> {
        unavailable()
    }

    fn stop_replay_buffer(&self) -> CoreResult<()> {
        unavailable()
    }

    fn save_replay(&self) -> CoreResult<()> {
        unavailable()
    }

    fn replay_status(&self) -> ReplayStatus {
        ReplayStatus::default()
    }
}

/// Whole pixels: left, top, right, bottom (exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

impl Area {
    pub fn width(&self) -> u32 {
        self.x1 - self.x0
    }
    pub fn height(&self) -> u32 {
        self.y1 - self.y0
    }
    pub fn touches(&self, o: &Area) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }
    pub fn union(&self, o: &Area) -> Area {
        Area { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
    /// The part of a rectangle inside the canvas, or `None` when it's empty.
    pub fn inside(x: f32, y: f32, w: f32, h: f32, canvas: (u32, u32)) -> Option<Area> {
        let a = Area {
            x0: x.floor().clamp(0.0, canvas.0 as f32) as u32,
            y0: y.floor().clamp(0.0, canvas.1 as f32) as u32,
            x1: (x + w).ceil().clamp(0.0, canvas.0 as f32) as u32,
            y1: (y + h).ceil().clamp(0.0, canvas.1 as f32) as u32,
        };
        (a.x0 < a.x1 && a.y0 < a.y1).then_some(a)
    }
}

/// Adds an area, joining it with those it touches so none overlap.
pub fn add_area(list: &mut Vec<Area>, mut a: Area) {
    while let Some(i) = list.iter().position(|o| o.touches(&a)) {
        a = a.union(&list.swap_remove(i));
    }
    list.push(a);
}

/// An overlay's picture for its layers. `rgba` is straight-alpha,
/// `width * height * 4` bytes, shared rather than copied.
#[derive(Clone, Default)]
pub struct OverlayPicture {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
    /// Non-overlapping areas; everything outside them is transparent.
    pub parts: Vec<Area>,
    /// What differs from the picture pushed before this one.
    pub changed: Vec<Area>,
}

/// A JPEG snapshot of the program output for the in-app preview.
#[derive(Debug, Clone)]
pub struct PreviewFrame {
    pub jpeg: std::sync::Arc<Vec<u8>>,
    pub width: u32,
    pub height: u32,
    /// Increments with every new picture; an unchanged picture keeps it.
    pub sequence: u64,
}

/// The latest preview picture, and a way to wait for the next one.
#[derive(Default)]
pub struct PreviewFeed {
    state: Mutex<FeedState>,
    changed: Condvar,
}

#[derive(Default)]
struct FeedState {
    latest: Option<PreviewFrame>,
    /// Sequence of the frame `next` last handed out.
    taken: u64,
    closed: bool,
}

impl PreviewFeed {
    fn state(&self) -> std::sync::MutexGuard<'_, FeedState> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn publish(&self, frame: PreviewFrame) {
        self.state().latest = Some(frame);
        self.changed.notify_all();
    }

    /// The preview stopped: waiting readers return at once.
    pub fn close(&self) {
        self.state().closed = true;
        self.changed.notify_all();
    }

    pub fn latest(&self) -> Option<PreviewFrame> {
        self.state().latest.clone()
    }

    /// Waits until there is a picture that hasn't been taken yet, or until
    /// `timeout`; then returns the latest one, new or not. A picture that
    /// doesn't change is therefore fetched and drawn once, not ten times a
    /// second. `fresh`: a new viewer, who gets the current picture at once.
    pub fn next(&self, fresh: bool, timeout: Duration) -> Option<PreviewFrame> {
        let mut s = self.state();
        if fresh {
            s.taken = 0;
        }
        let (mut s, _) = self
            .changed
            .wait_timeout_while(s, timeout, |s| !s.closed && s.latest.as_ref().is_none_or(|f| f.sequence == s.taken))
            .unwrap_or_else(|p| p.into_inner());
        if let Some(n) = s.latest.as_ref().map(|f| f.sequence) {
            s.taken = n;
        }
        s.latest.clone()
    }
}

/// Placeholder that tells the truth: there is no engine yet.
pub struct UnavailableEngine;

pub const UNAVAILABLE_REASON: &str = "No media engine is available. Rogue Studio uses libobs; install it or check Diagnostics for where it was looked for.";

/// Reported while the real engine starts in the background.
pub struct StartingEngine;

impl MediaEngine for StartingEngine {
    fn status(&self) -> EngineStatus {
        EngineStatus {
            engine_id: "starting".into(),
            engine_name: "Media engine".into(),
            version: None,
            license: None,
            state: EngineState::Initializing,
            capabilities: EngineCapabilities::default(),
        }
    }

    fn list_devices(&self, _kind: DeviceKind) -> CoreResult<Vec<Device>> {
        Err(CoreError::Engine("The media engine is still starting. Try again in a moment.".into()))
    }
}

/// An engine that could not start; carries the reason for the UI.
pub struct FailedEngine {
    pub not_installed: bool,
    pub reason: String,
}

impl MediaEngine for FailedEngine {
    fn status(&self) -> EngineStatus {
        EngineStatus {
            engine_id: "libobs".into(),
            engine_name: "libobs".into(),
            version: None,
            license: None,
            state: if self.not_installed {
                EngineState::NotInstalled { reason: self.reason.clone() }
            } else {
                EngineState::Failed { message: self.reason.clone() }
            },
            capabilities: EngineCapabilities::default(),
        }
    }

    fn list_devices(&self, _kind: DeviceKind) -> CoreResult<Vec<Device>> {
        Err(CoreError::Engine(self.reason.clone()))
    }
}

impl MediaEngine for UnavailableEngine {
    fn status(&self) -> EngineStatus {
        EngineStatus {
            engine_id: "none".into(),
            engine_name: "No engine".into(),
            version: None,
            license: None,
            state: EngineState::NotInstalled { reason: UNAVAILABLE_REASON.into() },
            capabilities: EngineCapabilities::default(),
        }
    }

    fn list_devices(&self, _kind: DeviceKind) -> CoreResult<Vec<Device>> {
        Err(CoreError::Engine(UNAVAILABLE_REASON.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_readers_wait_for_a_new_picture() {
        let feed = Arc::new(PreviewFeed::default());
        let frame = |sequence| PreviewFrame { jpeg: Arc::default(), width: 1, height: 1, sequence };
        let seq = |fresh, ms| feed.next(fresh, Duration::from_millis(ms)).map(|f| f.sequence);
        assert_eq!(seq(true, 5), None, "nothing yet");
        feed.publish(frame(1));
        assert_eq!(seq(false, 5_000), Some(1), "new: at once");
        let t = std::time::Instant::now();
        assert_eq!(seq(false, 60), Some(1), "unchanged: after the wait, never blank");
        assert!(t.elapsed() >= Duration::from_millis(60));
        assert_eq!(seq(true, 5_000), Some(1), "a new viewer doesn't wait");
        let later = feed.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(40));
            later.publish(PreviewFrame { jpeg: Arc::default(), width: 1, height: 1, sequence: 2 });
            std::thread::sleep(Duration::from_millis(40));
            later.close();
        });
        assert_eq!(seq(false, 5_000), Some(2));
        let begun = std::time::Instant::now();
        seq(false, 5_000);
        assert!(begun.elapsed() < Duration::from_secs(1), "closing lets readers go");
        t.join().unwrap();
    }

    #[test]
    fn unavailable_engine_never_fakes_devices() {
        let e = UnavailableEngine;
        for kind in [DeviceKind::Camera, DeviceKind::Microphone, DeviceKind::Display] {
            let err = e.list_devices(kind).unwrap_err();
            assert_eq!(err.code(), "engine");
        }
        let s = e.status();
        assert!(matches!(s.state, EngineState::NotInstalled { .. }));
        assert!(!s.capabilities.rtmp_output);
        assert!(s.capabilities.hardware_encoders.is_empty());
    }

    #[test]
    fn status_serializes_with_flat_state_tag() {
        let v = serde_json::to_value(UnavailableEngine.status()).unwrap();
        assert_eq!(v["state"], "notInstalled");
        assert!(v["reason"].as_str().unwrap().contains("libobs"));
    }

    #[test]
    fn placeholder_engines_refuse_to_stream() {
        let t = StreamTarget { server_url: "rtmp://x/app".into(), stream_key: SecretString::new("k") };
        assert_eq!(UnavailableEngine.start_stream(&t, &StreamEncoding::default()).unwrap_err().code(), "engine");
        assert_eq!(StartingEngine.list_devices(DeviceKind::Camera).unwrap_err().code(), "engine");
        assert!(matches!(StartingEngine.status().state, EngineState::Initializing));
        assert_eq!(UnavailableEngine.stream_stats().unwrap().state, OutputState::Idle);
    }

    #[test]
    fn stream_target_validation() {
        let t = |u: &str, k: &str| StreamTarget { server_url: u.into(), stream_key: SecretString::new(k) }.validate();
        assert!(t("rtmp://live.twitch.tv/app", "live_123").is_ok());
        assert!(t("rtmps://a.rtmps.youtube.com:443/live2", "abcd-efgh").is_ok());
        assert!(t("http://example.com", "k").is_err());
        assert!(t("rtmp:///app", "k").is_err());
        assert!(t("rtmp://host/app", "").is_err());
        assert!(t("rtmp://host/app", "key with space").is_err());
    }

    #[test]
    fn stream_target_debug_hides_key() {
        let t = StreamTarget { server_url: "rtmp://h/a".into(), stream_key: SecretString::new("SUPERSECRET") };
        assert!(!format!("{t:?}").contains("SUPERSECRET"));
    }

    #[test]
    fn audio_props_math_and_validation() {
        assert_eq!(AudioProps::default().multiplier(), 1.0);
        assert!((AudioProps { volume_db: -6.0, ..Default::default() }.multiplier() - 0.501).abs() < 0.01);
        assert_eq!(AudioProps { volume_db: -60.0, ..Default::default() }.multiplier(), 0.0);
        assert!(AudioProps { volume_db: f32::NAN, ..Default::default() }.validate().is_err());
        assert!(AudioProps { volume_db: 30.0, ..Default::default() }.validate().is_err());
        assert!(SourceSpec::MediaFile { path: "clip.mp4".into(), looping: true }.validate().is_err());
        assert!(SourceSpec::MediaFile { path: "/clips/a.mp4".into(), looping: true }.has_audio());
        assert!(SourceSpec::WindowCapture { window: " ".into(), capture_cursor: true }.validate().is_err());
        assert!(SourceSpec::ApplicationAudio { window: String::new() }.validate().is_err());
        let page = |url: &str, width| SourceSpec::Browser { url: url.into(), css: String::new(), width, height: 600, close_when_hidden: false };
        assert!(page("https://example.com/alerts?token=1", 800).validate().is_ok());
        assert!(page("file:///C:/overlays/a.html", 800).validate().is_ok());
        assert!(page("https://example.com", 800).has_audio());
        for bad in ["", "example.com", "https://", "javascript:alert(1)", "https://a b"] {
            assert!(page(bad, 800).validate().is_err(), "{bad}");
        }
        assert!(page("https://example.com", 0).validate().is_err());
        assert!(SourceSpec::GameCapture { window: Some(String::new()), capture_cursor: false }.validate().is_err());
        assert!(SourceSpec::GameCapture { window: None, capture_cursor: false }.validate().is_ok());
        assert!(SourceSpec::ApplicationAudio { window: "Spotify:Chrome_WidgetWin_0:Spotify.exe".into() }.is_audio());
        assert!(!SourceSpec::GameCapture { window: None, capture_cursor: false }.has_audio());
        let g: SourceSpec = serde_json::from_str(r#"{"kind":"gameCapture"}"#).unwrap();
        assert_eq!(g, SourceSpec::GameCapture { window: None, capture_cursor: false });
        let w: SourceSpec = serde_json::from_str(r#"{"kind":"windowCapture","window":"x"}"#).unwrap();
        assert_eq!(w, SourceSpec::WindowCapture { window: "x".into(), capture_cursor: true });
        assert_eq!(serde_json::to_value(SourceSpec::GameCapture { window: Some("g".into()), capture_cursor: true }).unwrap()["captureCursor"], true);
    }

    #[test]
    fn encoding_validation() {
        StreamEncoding::default().validate().unwrap();
        let bad = StreamEncoding { video_bitrate_kbps: 100, ..Default::default() };
        assert!(bad.validate().is_err());
    }
}
