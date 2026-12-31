//! Many sounds at once, as from Wave Link or Voicemeeter, against real libobs
//! (ROGUE_OBS_TEST=1). Needs a sound server with outputs named rogue_1 to
//! rogue_6, each playing its own tone (n × 500 Hz); skipped without them.

use std::process::Command;
use std::time::Duration;

use rogue_studio_core::media::*;
use rogue_studio_core::settings::{ProfileTemplate, RecordingContainer};
use rogue_studio_engine_obs::{ObsConfig, ObsEngine};

/// Level of one tone in a file, in dB.
fn tone(file: &std::path::Path, hz: u32) -> f32 {
    let filter = format!("bandpass=f={hz}:width_type=h:w=20,bandpass=f={hz}:width_type=h:w=20,volumedetect");
    let out = Command::new("ffmpeg").args(["-hide_banner", "-ss", "1.5", "-i"]).arg(file).args(["-vn", "-af", &filter, "-f", "null", "-"]).output().unwrap();
    String::from_utf8_lossy(&out.stderr).lines().find_map(|l| l.split("mean_volume:").nth(1)).and_then(|v| v.trim().trim_end_matches(" dB").parse().ok()).unwrap_or(f32::NEG_INFINITY)
}

#[test]
fn six_outputs_play_at_once() {
    if std::env::var("ROGUE_OBS_TEST").as_deref() != Ok("1") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let engine = ObsEngine::start(&ObsConfig::detect(tmp.path(), tmp.path().join("obs-config")), &ProfileTemplate::Light.settings()).unwrap();
    let mut outputs: Vec<Device> = engine.list_devices(DeviceKind::AudioOutput).unwrap_or_default().into_iter().filter(|d| d.id.starts_with("rogue_")).collect();
    outputs.sort_by(|a, b| a.id.cmp(&b.id));
    if outputs.len() < 6 {
        eprintln!("skipped: no test outputs");
        return;
    }
    let items: Vec<ProgramItem> = outputs.iter().map(|d| ProgramItem::fitted(SourceSpec::DesktopAudio { device_id: Some(d.id.clone()) })).collect();
    let picture = |rgba| ProgramItem::fitted(SourceSpec::ColorFill { rgba });
    let scene = |rgba, sounds: &[ProgramItem]| ProgramSpec { items: [vec![picture(rgba)], sounds.to_vec()].concat() };

    let record = |name: &str, during: &dyn Fn()| {
        let path = tmp.path().join(name);
        engine
            .start_recording(&RecordingRequest { path: path.clone(), container: RecordingContainer::Mkv, video_bitrate_kbps: 1000, audio_tracks: 1, video_encoder: None })
            .unwrap();
        std::thread::sleep(Duration::from_secs(3));
        during();
        std::thread::sleep(Duration::from_secs(3));
        engine.stop_recording().unwrap();
        path
    };

    engine.set_program(&scene(0xFF0000FF, &items)).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    // Another scene in the middle: the sound goes on.
    let all = record("all.mkv", &|| engine.transition_to(&scene(0x0000FFFF, &items)).unwrap());
    for n in 1..=6 {
        let level = tone(&all, n * 500);
        eprintln!("output {n}: {level:.1} dB");
        assert!(level > -45.0, "output {n} is in the recording ({level} dB)");
    }
    let quiet = Command::new("ffmpeg").args(["-hide_banner", "-ss", "1", "-i"]).arg(&all).args(["-vn", "-af", "silencedetect=n=-45dB:d=0.02", "-f", "null", "-"]).output().unwrap();
    assert!(!String::from_utf8_lossy(&quiet.stderr).contains("silence_start"), "no gap at the change of scene");

    // Muted and removed ones are gone, the others stay.
    let mut fewer = items.clone();
    fewer[4].audio.muted = true;
    fewer.remove(1);
    engine.set_program(&scene(0x0000FFFF, &fewer)).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let some = record("some.mkv", &|| {});
    for (n, heard) in [(1, true), (2, false), (3, true), (4, true), (5, false), (6, true)] {
        let level = tone(&some, n * 500);
        eprintln!("output {n}: {level:.1} dB, expected {heard}");
        assert_eq!(level > -45.0, heard, "output {n}: {level} dB");
    }
}
