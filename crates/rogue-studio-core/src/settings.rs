//! Typed, validated settings.
//!
//! Two scopes:
//! - [`AppSettings`]: global, one per installation (interface mode, active
//!   profile, onboarding state, last opened section).
//! - [`ProfileSettings`]: per profile (video canvas, recording, audio).
//!
//! Both are stored as JSON documents. `#[serde(default)]` on every struct
//! means a document written by an older build gains defaults for new fields,
//! so adding a setting never requires a migration. Validation runs on every
//! write; nothing invalid reaches the database.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::{CoreError, CoreResult, now_millis};

// ---------------------------------------------------------------------------
// Application settings
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum UiMode {
    #[default]
    Beginner,
    Professional,
}

/// Navigation sections. Kept in sync with the frontend's section registry
/// (`src/app/sections.ts`); a test on each side guards the list.
pub const SECTIONS: &[&str] = &[
    "overview",
    "studio",
    "destinations",
    "bot",
    "overlays",
    "audio",
    "recordings",
    "automation",
    "analytics",
    "integrations",
    "plugins",
    "settings",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub ui_mode: UiMode,
    pub active_profile_id: Option<String>,
    pub onboarding_completed: bool,
    pub last_section: String,
    pub reduce_motion: bool,
    pub active_collection_id: Option<String>,
    pub active_scene_id: Option<String>,
    pub transition: crate::media::TransitionSpec,
    /// Voice commands (off until set up).
    pub voice: crate::voice::VoiceSettings,
    /// Look for a new version when the app starts (builds with updates only).
    pub check_updates: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            ui_mode: UiMode::Beginner,
            active_profile_id: None,
            onboarding_completed: false,
            last_section: "overview".into(),
            reduce_motion: false,
            active_collection_id: None,
            active_scene_id: None,
            transition: crate::media::TransitionSpec::default(),
            voice: crate::voice::VoiceSettings::default(),
            check_updates: true,
        }
    }
}

impl AppSettings {
    pub fn validate(&self) -> CoreResult<()> {
        self.voice.validate()?;
        if !SECTIONS.contains(&self.last_section.as_str()) {
            return Err(CoreError::validation(format!(
                "Unknown section \"{}\".",
                self.last_section
            )));
        }
        self.transition.validate()?;
        Ok(())
    }
}

/// Partial update sent by the UI. Only `Some` fields change.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettingsPatch {
    pub ui_mode: Option<UiMode>,
    pub onboarding_completed: Option<bool>,
    pub last_section: Option<String>,
    pub reduce_motion: Option<bool>,
    pub transition: Option<crate::media::TransitionSpec>,
    pub check_updates: Option<bool>,
}

impl AppSettingsPatch {
    pub fn apply(self, s: &mut AppSettings) {
        if let Some(v) = self.ui_mode {
            s.ui_mode = v;
        }
        if let Some(v) = self.onboarding_completed {
            s.onboarding_completed = v;
        }
        if let Some(v) = self.last_section {
            s.last_section = v;
        }
        if let Some(v) = self.reduce_motion {
            s.reduce_motion = v;
        }
        if let Some(v) = self.check_updates {
            s.check_updates = v;
        }
        if let Some(v) = self.transition {
            s.transition = v;
        }
    }
}

pub fn load_app_settings(conn: &Connection) -> CoreResult<AppSettings> {
    let data: Option<String> = conn
        .query_row("SELECT data FROM app_settings WHERE id = 1", [], |r| r.get(0))
        .optional()?;
    match data {
        Some(json) => match serde_json::from_str::<AppSettings>(&json) {
            Ok(s) if s.validate().is_ok() => Ok(s),
            // A corrupted or hand-edited document must not brick the app:
            // fall back to defaults and log it. The active profile is
            // re-resolved by `profiles::ensure_initialized`.
            Ok(_) | Err(_) => {
                tracing::warn!("app settings document invalid; restoring defaults");
                Ok(AppSettings::default())
            }
        },
        None => Ok(AppSettings::default()),
    }
}

pub fn save_app_settings(conn: &Connection, s: &AppSettings) -> CoreResult<()> {
    s.validate()?;
    let json = serde_json::to_string(s)?;
    conn.execute(
        "INSERT INTO app_settings (id, data, updated_at) VALUES (1, ?1, ?2)
         ON CONFLICT(id) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at",
        params![json, now_millis()],
    )?;
    Ok(())
}

pub fn update_app_settings(conn: &Connection, patch: AppSettingsPatch) -> CoreResult<AppSettings> {
    let mut s = load_app_settings(conn)?;
    patch.apply(&mut s);
    save_app_settings(conn, &s)?;
    Ok(s)
}

// ---------------------------------------------------------------------------
// Profile settings
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Fps {
    #[serde(rename = "24")]
    F24,
    #[serde(rename = "25")]
    F25,
    #[serde(rename = "29.97")]
    F29_97,
    #[serde(rename = "30")]
    F30,
    #[serde(rename = "50")]
    F50,
    #[serde(rename = "59.94")]
    F59_94,
    #[serde(rename = "60")]
    F60,
}

impl Fps {
    /// Exact rational frame rate, as encoders expect it.
    pub fn rational(self) -> (u32, u32) {
        match self {
            Fps::F24 => (24, 1),
            Fps::F25 => (25, 1),
            Fps::F29_97 => (30000, 1001),
            Fps::F30 => (30, 1),
            Fps::F50 => (50, 1),
            Fps::F59_94 => (60000, 1001),
            Fps::F60 => (60, 1),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ScaleFilter {
    Bilinear,
    Bicubic,
    Lanczos,
    Area,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ColorFormat {
    Nv12,
    I420,
    I444,
    P010,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ColorSpace {
    Srgb,
    Rec709,
    Rec2100Pq,
    Rec2100Hlg,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ColorRange {
    Limited,
    Full,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct VideoSettings {
    pub base_width: u32,
    pub base_height: u32,
    pub output_width: u32,
    pub output_height: u32,
    pub fps: Fps,
    pub scale_filter: ScaleFilter,
    pub color_format: ColorFormat,
    pub color_space: ColorSpace,
    pub color_range: ColorRange,
}

impl Default for VideoSettings {
    fn default() -> Self {
        VideoSettings {
            base_width: 1920,
            base_height: 1080,
            output_width: 1920,
            output_height: 1080,
            fps: Fps::F30,
            scale_filter: ScaleFilter::Bicubic,
            color_format: ColorFormat::Nv12,
            color_space: ColorSpace::Rec709,
            color_range: ColorRange::Limited,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RecordingContainer {
    /// Survives crashes; remux to MP4 afterwards.
    Mkv,
    /// Fragmented MP4: crash-tolerant and widely compatible.
    FragmentedMp4,
    Mp4,
    Mov,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct RecordingSettings {
    /// `None` means the OS default videos folder, resolved by the app layer.
    pub directory: Option<String>,
    pub container: RecordingContainer,
    pub filename_pattern: String,
    /// Warn when free space on the recording drive drops below this.
    pub low_disk_warning_gb: u32,
    pub video_bitrate_kbps: u32,
    /// Bit mask of audio tracks 1-6 to record (bit 0 = track 1).
    pub audio_tracks: u8,
    pub replay_seconds: u32,
    pub replay_max_mb: u32,
}

impl Default for RecordingSettings {
    fn default() -> Self {
        RecordingSettings {
            directory: None,
            container: RecordingContainer::FragmentedMp4,
            filename_pattern: "Rogue Studio %Y-%m-%d %H-%M-%S".into(),
            low_disk_warning_gb: 10,
            video_bitrate_kbps: 12_000,
            audio_tracks: 1,
            replay_seconds: 30,
            replay_max_mb: 512,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum SampleRate {
    #[serde(rename = "44100")]
    Hz44100,
    #[serde(rename = "48000")]
    Hz48000,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ChannelLayout {
    Mono,
    Stereo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct AudioSettings {
    pub sample_rate: SampleRate,
    pub channels: ChannelLayout,
}

impl Default for AudioSettings {
    fn default() -> Self {
        AudioSettings { sample_rate: SampleRate::Hz48000, channels: ChannelLayout::Stereo }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ProfileSettings {
    pub video: VideoSettings,
    pub recording: RecordingSettings,
    pub audio: AudioSettings,
}

/// Shortest and longest side, either way up: 8K also fits vertically.
const MIN_SIDE: u32 = 128;
const MAX_SIDE: u32 = 7680;

fn check_dim(label: &str, w: u32, h: u32) -> CoreResult<()> {
    if ![w, h].iter().all(|side| (MIN_SIDE..=MAX_SIDE).contains(side)) {
        return Err(CoreError::validation(format!(
            "{label}: width and height must be between {MIN_SIDE} and {MAX_SIDE} (got {w}×{h})."
        )));
    }
    if !w.is_multiple_of(2) || !h.is_multiple_of(2) {
        return Err(CoreError::validation(format!(
            "{label} must use even numbers; video encoders reject odd sizes (got {w}×{h})."
        )));
    }
    Ok(())
}

impl ProfileSettings {
    pub fn validate(&self) -> CoreResult<()> {
        let v = &self.video;
        check_dim("Canvas resolution", v.base_width, v.base_height)?;
        check_dim("Output resolution", v.output_width, v.output_height)?;
        if v.output_width > v.base_width || v.output_height > v.base_height {
            return Err(CoreError::validation(
                "Output resolution cannot be larger than the canvas; upscaling adds bitrate without adding detail.",
            ));
        }
        if matches!(v.color_space, ColorSpace::Rec2100Pq | ColorSpace::Rec2100Hlg)
            && v.color_format != ColorFormat::P010
        {
            return Err(CoreError::validation(
                "HDR colour spaces (Rec. 2100) need the 10-bit P010 colour format.",
            ));
        }

        let r = &self.recording;
        let pattern = r.filename_pattern.trim();
        if pattern.is_empty() {
            return Err(CoreError::validation("Recording file name pattern cannot be empty."));
        }
        if pattern.chars().count() > 128 {
            return Err(CoreError::validation(
                "Recording file name pattern must be 128 characters or fewer.",
            ));
        }
        const FORBIDDEN: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];
        if pattern.chars().any(|c| FORBIDDEN.contains(&c) || c.is_control()) {
            return Err(CoreError::validation(
                "Recording file name pattern contains characters that Windows or macOS do not allow in file names (/ \\ : * ? \" < > |).",
            ));
        }
        if let Some(dir) = &r.directory {
            if dir.trim().is_empty() {
                return Err(CoreError::validation(
                    "Recording folder cannot be blank; clear it to use the default folder.",
                ));
            }
            if !std::path::Path::new(dir).is_absolute() {
                return Err(CoreError::validation("Recording folder must be an absolute path."));
            }
        }
        if r.low_disk_warning_gb > 10_000 {
            return Err(CoreError::validation("Low-disk warning threshold is unrealistically high."));
        }
        if !(500..=200_000).contains(&r.video_bitrate_kbps) {
            return Err(CoreError::validation("Recording bitrate must be between 500 and 200,000 kbps."));
        }
        if r.audio_tracks == 0 || r.audio_tracks > 0b11_1111 {
            return Err(CoreError::validation("Record at least one audio track (tracks 1-6)."));
        }
        if !(5..=600).contains(&r.replay_seconds) {
            return Err(CoreError::validation("Replay buffer length must be between 5 seconds and 10 minutes."));
        }
        if !(64..=8192).contains(&r.replay_max_mb) {
            return Err(CoreError::validation("Replay buffer memory limit must be between 64 MB and 8 GB."));
        }
        Ok(())
    }
}

/// Starting points offered in Beginner Mode and when creating profiles.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ProfileTemplate {
    /// 720p30 — older PCs or slower uploads.
    Light,
    /// 1080p30 — talk shows, creative streams, most desktops.
    Standard,
    /// 720p60 — fast games on typical uploads.
    Gaming,
    /// 1080p60 — strong PCs with fast, stable uploads.
    HighQuality,
}

impl ProfileTemplate {
    pub const ALL: [ProfileTemplate; 4] = [
        ProfileTemplate::Light,
        ProfileTemplate::Standard,
        ProfileTemplate::Gaming,
        ProfileTemplate::HighQuality,
    ];

    pub fn settings(self) -> ProfileSettings {
        let mut s = ProfileSettings::default();
        let (w, h, fps) = match self {
            ProfileTemplate::Light => (1280, 720, Fps::F30),
            ProfileTemplate::Standard => (1920, 1080, Fps::F30),
            ProfileTemplate::Gaming => (1280, 720, Fps::F60),
            ProfileTemplate::HighQuality => (1920, 1080, Fps::F60),
        };
        s.video.output_width = w;
        s.video.output_height = h;
        s.video.fps = fps;
        s
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TemplateInfo {
    pub id: ProfileTemplate,
    pub settings: ProfileSettings,
}

pub fn templates() -> Vec<TemplateInfo> {
    ProfileTemplate::ALL.iter().map(|&id| TemplateInfo { id, settings: id.settings() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    #[test]
    fn defaults_are_valid() {
        AppSettings::default().validate().unwrap();
        ProfileSettings::default().validate().unwrap();
        for t in ProfileTemplate::ALL {
            t.settings().validate().unwrap();
        }
    }

    #[test]
    fn app_settings_round_trip_and_patch() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(load_app_settings(db.conn()).unwrap(), AppSettings::default());
        let s = update_app_settings(
            db.conn(),
            AppSettingsPatch {
                ui_mode: Some(UiMode::Professional),
                last_section: Some("audio".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(s.ui_mode, UiMode::Professional);
        let reloaded = load_app_settings(db.conn()).unwrap();
        assert_eq!(reloaded.last_section, "audio");
        assert!(!reloaded.onboarding_completed, "untouched fields keep their value");
    }

    #[test]
    fn rejects_unknown_section() {
        let db = Database::open_in_memory().unwrap();
        let err = update_app_settings(
            db.conn(),
            AppSettingsPatch { last_section: Some("nope".into()), ..Default::default() },
        )
        .unwrap_err();
        assert_eq!(err.code(), "validation");
    }

    #[test]
    fn corrupted_app_settings_fall_back_to_defaults() {
        let db = Database::open_in_memory().unwrap();
        db.conn()
            .execute("INSERT INTO app_settings VALUES (1, '{not json', 0)", [])
            .unwrap();
        assert_eq!(load_app_settings(db.conn()).unwrap(), AppSettings::default());
    }

    #[test]
    fn older_documents_gain_new_fields() {
        // Simulates a document written before `reduceMotion` existed.
        let s: AppSettings = serde_json::from_str(r#"{"uiMode":"professional"}"#).unwrap();
        assert_eq!(s.ui_mode, UiMode::Professional);
        assert!(!s.reduce_motion);
        assert_eq!(s.last_section, "overview");
    }

    #[test]
    fn video_validation() {
        let mut s = ProfileSettings::default();
        s.video.output_width = 1281;
        assert!(s.validate().unwrap_err().to_string().contains("even"));

        let mut s = ProfileSettings::default();
        s.video.output_width = 2560;
        s.video.output_height = 1440;
        assert!(s.validate().unwrap_err().to_string().contains("larger than the canvas"));

        let mut s = ProfileSettings::default();
        s.video.base_width = 100;
        assert!(s.validate().is_err());

        // Either way up, from 144p to 8K.
        for (w, h) in [(256, 144), (1080, 1920), (4320, 7680), (7680, 4320), (5120, 1440), (1366, 768)] {
            let mut s = ProfileSettings::default();
            (s.video.base_width, s.video.base_height, s.video.output_width, s.video.output_height) = (w, h, w, h);
            s.validate().unwrap_or_else(|e| panic!("{w}×{h}: {e}"));
        }

        let mut s = ProfileSettings::default();
        s.video.color_space = ColorSpace::Rec2100Pq;
        assert!(s.validate().unwrap_err().to_string().contains("P010"));
        s.video.color_format = ColorFormat::P010;
        s.validate().unwrap();
    }

    #[test]
    fn recording_validation() {
        let mut s = ProfileSettings::default();
        s.recording.filename_pattern = "bad/name".into();
        assert!(s.validate().is_err());

        let mut s = ProfileSettings::default();
        s.recording.filename_pattern = "   ".into();
        assert!(s.validate().is_err());

        let mut s = ProfileSettings::default();
        s.recording.directory = Some("relative/path".into());
        assert!(s.validate().unwrap_err().to_string().contains("absolute"));
    }

    #[test]
    fn fps_serializes_as_display_value() {
        assert_eq!(serde_json::to_string(&Fps::F59_94).unwrap(), "\"59.94\"");
        assert_eq!(Fps::F29_97.rational(), (30000, 1001));
    }
}
