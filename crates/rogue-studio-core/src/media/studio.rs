//! Engine-neutral types for transitions, filters, recording and the replay
//! buffer (Milestone 3).

use serde::{Deserialize, Serialize};

use crate::settings::RecordingContainer;
use crate::{CoreError, CoreResult};

// ------------------------------------------------------------ transitions

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TransitionKind {
    Cut,
    Fade,
    Swipe,
    Slide,
    FadeToColor,
    /// A video clip played over the switch; the scene changes at `stinger_point_ms`.
    Stinger,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TransitionSpec {
    pub kind: TransitionKind,
    pub duration_ms: u32,
    pub stinger_path: Option<String>,
    pub stinger_point_ms: u32,
}

impl Default for TransitionSpec {
    fn default() -> Self {
        TransitionSpec { kind: TransitionKind::Fade, duration_ms: 300, stinger_path: None, stinger_point_ms: 500 }
    }
}

impl TransitionSpec {
    pub fn validate(&self) -> CoreResult<()> {
        if self.kind != TransitionKind::Cut && !(50..=10_000).contains(&self.duration_ms) {
            return Err(CoreError::validation("Transition duration must be between 50 ms and 10 seconds."));
        }
        if self.kind == TransitionKind::Stinger {
            match &self.stinger_path {
                Some(p) if std::path::Path::new(p).is_absolute() => {}
                _ => return Err(CoreError::validation("A stinger needs the full path to a video file.")),
            }
            if self.stinger_point_ms > 60_000 {
                return Err(CoreError::validation("The stinger's switch point must be within its first minute."));
            }
        }
        Ok(())
    }
}

// ------------------------------------------------------------ filters

/// A filter on a source. Audio filters apply to sources that make sound,
/// video filters to sources that are drawn.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
// Fields are camelCase on the wire; aliases read data saved before 0.1.1 (snake_case).
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "kind")]
pub enum FilterSpec {
    NoiseSuppression,
    NoiseGate {
        #[serde(alias = "open_db")]
        open_db: f32,
        #[serde(alias = "close_db")]
        close_db: f32,
    },
    Compressor {
        ratio: f32,
        #[serde(alias = "threshold_db")]
        threshold_db: f32,
    },
    Limiter {
        #[serde(alias = "threshold_db")]
        threshold_db: f32,
    },
    Gain { db: f32 },
    Equalizer {
        #[serde(alias = "low_db")]
        low_db: f32,
        #[serde(alias = "mid_db")]
        mid_db: f32,
        #[serde(alias = "high_db")]
        high_db: f32,
    },
    /// `color` is 0xRRGGBB; similarity and smoothness 1-1000 (OBS scale).
    ChromaKey { color: u32, similarity: u32, smoothness: u32 },
    /// brightness -1..1, contrast -4..4, saturation -1..5, gamma -3..3, opacity 0..1.
    ColorCorrection { brightness: f32, contrast: f32, saturation: f32, gamma: f32, opacity: f32 },
}

fn range(v: f32, lo: f32, hi: f32, what: &str) -> CoreResult<()> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(CoreError::validation(format!("{what} must be between {lo} and {hi}.")))
    }
}

impl FilterSpec {
    pub fn is_audio(&self) -> bool {
        !matches!(self, FilterSpec::ChromaKey { .. } | FilterSpec::ColorCorrection { .. })
    }

    pub fn validate(&self) -> CoreResult<()> {
        match *self {
            FilterSpec::NoiseSuppression => Ok(()),
            FilterSpec::NoiseGate { open_db, close_db } => {
                range(open_db, -96.0, 0.0, "Gate open threshold")?;
                range(close_db, -96.0, 0.0, "Gate close threshold")?;
                if close_db > open_db {
                    return Err(CoreError::validation("The gate's close threshold must be at or below its open threshold."));
                }
                Ok(())
            }
            FilterSpec::Compressor { ratio, threshold_db } => {
                range(ratio, 1.0, 32.0, "Compressor ratio")?;
                range(threshold_db, -60.0, 0.0, "Compressor threshold")
            }
            FilterSpec::Limiter { threshold_db } => range(threshold_db, -60.0, 0.0, "Limiter threshold"),
            FilterSpec::Gain { db } => range(db, -30.0, 30.0, "Gain"),
            FilterSpec::Equalizer { low_db, mid_db, high_db } => {
                for (v, n) in [(low_db, "Low"), (mid_db, "Mid"), (high_db, "High")] {
                    range(v, -20.0, 20.0, n)?;
                }
                Ok(())
            }
            FilterSpec::ChromaKey { color, similarity, smoothness } => {
                if color > 0xFF_FFFF {
                    return Err(CoreError::validation("Key colour is not a valid colour."));
                }
                range(similarity as f32, 1.0, 1000.0, "Similarity")?;
                range(smoothness as f32, 1.0, 1000.0, "Smoothness")
            }
            FilterSpec::ColorCorrection { brightness, contrast, saturation, gamma, opacity } => {
                range(brightness, -1.0, 1.0, "Brightness")?;
                range(contrast, -4.0, 4.0, "Contrast")?;
                range(saturation, -1.0, 5.0, "Saturation")?;
                range(gamma, -3.0, 3.0, "Gamma")?;
                range(opacity, 0.0, 1.0, "Opacity")
            }
        }
    }
}

pub fn validate_filters(filters: &[FilterSpec], has_audio: bool, has_video: bool) -> CoreResult<()> {
    if filters.len() > 16 {
        return Err(CoreError::validation("A source can have at most 16 filters."));
    }
    for f in filters {
        f.validate()?;
        if f.is_audio() && !has_audio {
            return Err(CoreError::validation("Audio filters can only be added to sources that make sound."));
        }
        if !f.is_audio() && !has_video {
            return Err(CoreError::validation("Video filters can only be added to sources that are shown."));
        }
    }
    Ok(())
}

// ------------------------------------------------------------ recording

#[derive(Debug, Clone, PartialEq)]
pub struct RecordingRequest {
    pub path: std::path::PathBuf,
    pub container: RecordingContainer,
    pub video_bitrate_kbps: u32,
    /// Bit mask of audio tracks 1-6 to record (bit 0 = track 1).
    pub audio_tracks: u8,
    pub video_encoder: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum RecordingState {
    Idle,
    Recording,
    Stopped { error: Option<String> },
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStats {
    #[serde(flatten)]
    pub state: RecordingState,
    pub path: Option<String>,
    pub bytes: u64,
    pub duration_ms: u64,
    pub dropped_frames: u64,
}

impl RecordingStats {
    pub fn idle() -> Self {
        RecordingStats { state: RecordingState::Idle, path: None, bytes: 0, duration_ms: 0, dropped_frames: 0 }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReplayRequest {
    pub directory: std::path::PathBuf,
    pub max_seconds: u32,
    pub max_mb: u32,
    pub video_bitrate_kbps: u32,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReplayStatus {
    pub active: bool,
    pub max_seconds: u32,
    /// Files saved since the buffer started, newest last.
    pub saved: Vec<String>,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transition_validation() {
        TransitionSpec::default().validate().unwrap();
        assert!(TransitionSpec { duration_ms: 10, ..Default::default() }.validate().is_err());
        TransitionSpec { kind: TransitionKind::Cut, duration_ms: 0, ..Default::default() }.validate().unwrap();
        assert!(TransitionSpec { kind: TransitionKind::Stinger, ..Default::default() }.validate().is_err());
        TransitionSpec { kind: TransitionKind::Stinger, stinger_path: Some(if cfg!(windows) { r"C:\s.webm" } else { "/s.webm" }.into()), ..Default::default() }.validate().unwrap();
    }

    #[test]
    fn filter_validation_and_placement() {
        assert!(FilterSpec::NoiseGate { open_db: -40.0, close_db: -30.0 }.validate().is_err());
        assert!(FilterSpec::Gain { db: 50.0 }.validate().is_err());
        assert!(FilterSpec::ColorCorrection { brightness: 0.0, contrast: 0.0, saturation: 0.0, gamma: 0.0, opacity: 2.0 }.validate().is_err());
        let chroma = FilterSpec::ChromaKey { color: 0x00FF00, similarity: 400, smoothness: 80 };
        chroma.validate().unwrap();
        assert!(validate_filters(std::slice::from_ref(&chroma), true, false).is_err(), "no video filters on audio-only sources");
        assert!(validate_filters(&[FilterSpec::NoiseSuppression], false, true).is_err(), "no audio filters on silent sources");
        validate_filters(&[chroma, FilterSpec::Gain { db: 3.0 }], true, true).unwrap();
    }
}

#[cfg(test)]
mod wire_tests {
    use super::FilterSpec;
    use crate::media::SourceSpec;

    /// The UI sends camelCase; data saved by earlier builds used snake_case.
    #[test]
    fn camel_case_on_the_wire_and_old_data_still_reads() {
        let s = serde_json::to_string(&SourceSpec::Camera { device_id: "cam1".into() }).unwrap();
        assert_eq!(s, r#"{"kind":"camera","deviceId":"cam1"}"#);
        let old: SourceSpec = serde_json::from_str(r#"{"kind":"camera","device_id":"cam1"}"#).unwrap();
        assert_eq!(old, SourceSpec::Camera { device_id: "cam1".into() });
        let ui: SourceSpec = serde_json::from_str(r#"{"kind":"microphone","deviceId":"mic2"}"#).unwrap();
        assert_eq!(ui, SourceSpec::Microphone { device_id: Some("mic2".into()) });
        let f: FilterSpec = serde_json::from_str(r#"{"kind":"noiseGate","openDb":-26,"closeDb":-32}"#).unwrap();
        assert_eq!(f, FilterSpec::NoiseGate { open_db: -26.0, close_db: -32.0 });
        let old_f: FilterSpec = serde_json::from_str(r#"{"kind":"equalizer","low_db":1,"mid_db":0,"high_db":-1}"#).unwrap();
        assert_eq!(old_f, FilterSpec::Equalizer { low_db: 1.0, mid_db: 0.0, high_db: -1.0 });
        assert!(serde_json::to_string(&FilterSpec::Limiter { threshold_db: -6.0 }).unwrap().contains("thresholdDb"));
    }
}
