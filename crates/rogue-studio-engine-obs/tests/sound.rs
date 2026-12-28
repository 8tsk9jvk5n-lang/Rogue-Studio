//! Automation sounds against real libobs (ROGUE_OBS_TEST=1): what a recording
//! contains while a sound plays to the stream, or only to the speakers.

use std::process::Command;
use std::time::Duration;

use rogue_studio_core::media::{MediaEngine, Monitoring, RecordingRequest};
use rogue_studio_core::settings::{ProfileTemplate, RecordingContainer};
use rogue_studio_engine_obs::{ObsConfig, ObsEngine};

#[test]
fn sounds_reach_the_output_once_and_end() {
    if std::env::var("ROGUE_OBS_TEST").as_deref() != Ok("1") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let tone = tmp.path().join("horn.wav");
    let ok = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "aevalsrc=0.5*sin(2*PI*1000*t)|0.5*sin(2*PI*1000*t):s=48000:d=1"])
        .arg(&tone)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let config = ObsConfig::detect(tmp.path(), tmp.path().join("obs-config"));
    let engine = ObsEngine::start(&config, &ProfileTemplate::Light.settings()).unwrap();
    let path = tone.to_str().unwrap();

    let record = |name: &str, route: Option<Monitoring>, volume: f32| -> f32 {
        let file = tmp.path().join(name);
        engine.start_recording(&RecordingRequest { path: file.clone(), container: RecordingContainer::Mkv, video_bitrate_kbps: 1000, audio_tracks: 1, video_encoder: None }).unwrap();
        std::thread::sleep(Duration::from_millis(800));
        if let Some(r) = route {
            engine.play_sound(path, volume, r).unwrap();
            assert_eq!(engine.sounds_playing(), 1);
        }
        std::thread::sleep(Duration::from_millis(2_200));
        assert_eq!(engine.sounds_playing(), 0, "an ended sound is freed");
        engine.stop_recording().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let out = Command::new("ffmpeg").args(["-hide_banner", "-i"]).arg(&file).args(["-vn", "-af", "volumedetect", "-f", "null", "-"]).output().unwrap();
        String::from_utf8_lossy(&out.stderr).lines().find_map(|l| l.split("max_volume:").nth(1)).and_then(|v| v.trim().trim_end_matches(" dB").parse().ok()).unwrap_or(f32::NAN)
    };
    let silent = record("none.mkv", None, 1.0);
    let full = record("full.mkv", Some(Monitoring::Off), 1.0);
    let half = record("half.mkv", Some(Monitoring::Off), 0.5);
    let speakers = record("speakers.mkv", Some(Monitoring::MonitorOnly), 1.0);
    eprintln!("nothing {silent:.1}, full {full:.1}, half {half:.1}, speakers only {speakers:.1} dB");
    assert!(silent < -80.0);
    assert!((full + 6.0).abs() < 1.5, "a -6 dB tone arrives as it is: {full}");
    assert!((full - half - 6.0).abs() < 1.5, "50% is 6 dB quieter: {half}");
    assert!(speakers < -80.0, "speakers only: not in the output: {speakers}");

    // Overlapping sounds use separate channels, up to eight.
    for _ in 0..8 {
        engine.play_sound(path, 0.1, Monitoring::Off).unwrap();
    }
    assert!(engine.play_sound(path, 0.1, Monitoring::Off).is_err());
    std::thread::sleep(Duration::from_millis(2_000));
    engine.play_sound(path, 0.1, Monitoring::Off).unwrap();
    // A missing file doesn't occupy its channel for long.
    engine.play_sound("/nowhere/x.wav", 1.0, Monitoring::Off).unwrap();
    std::thread::sleep(Duration::from_millis(3_300));
    assert_eq!(engine.sounds_playing(), 0);
}
