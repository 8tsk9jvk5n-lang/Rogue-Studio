//! The engine slows down and rests when nobody needs its picture, and is back
//! at the profile's frame rate before anything is recorded (ROGUE_OBS_TEST=1).
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use rogue_studio_core::media::*;
use rogue_studio_core::settings::{ProfileTemplate, RecordingContainer};
use rogue_studio_engine_obs::{ObsConfig, ObsEngine};

fn cpu_ms() -> f64 {
    let s = std::fs::read_to_string("/proc/self/stat").unwrap();
    let f: Vec<&str> = s.rsplit_once(')').unwrap().1.split_whitespace().collect();
    (f[11].parse::<f64>().unwrap() + f[12].parse::<f64>().unwrap()) * 10.0
}

fn load(what: &str) -> f64 {
    let (c, t) = (cpu_ms(), Instant::now());
    std::thread::sleep(Duration::from_secs(3));
    let pct = (cpu_ms() - c) / t.elapsed().as_secs_f64() / 10.0;
    eprintln!("{what}: {pct:.0}% of a core (software graphics)");
    pct
}

fn settle(e: &ObsEngine) {
    for _ in 0..10 {
        e.settle();
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn first_frame_rgb(path: &std::path::Path) -> Vec<u8> {
    Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(path).args(["-frames:v", "1", "-vf", "scale=1:1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]).output().unwrap().stdout
}

#[test]
fn engine_rests_and_returns_to_full_speed() {
    if std::env::var("ROGUE_OBS_TEST").as_deref() != Ok("1") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let config = ObsConfig::detect(tmp.path(), tmp.path().join("obs-config"));
    let e = ObsEngine::start(&config, &ProfileTemplate::Gaming.settings()).unwrap(); // 720p60
    let bells = Arc::new(AtomicU32::new(0));
    let b = bells.clone();
    e.on_layers_changed(Arc::new(move || {
        b.fetch_add(1, Ordering::SeqCst);
    }));
    let red = ProgramSpec { items: vec![ProgramItem::fitted(SourceSpec::ColorFill { rgba: 0xFF0000FF })] };
    e.set_program(&red).unwrap();
    let full = load("full speed");

    e.set_preview(true).unwrap();
    settle(&e);
    assert!(e.picture_in_use(), "a preview is open");
    let preview = load("preview only");
    assert!(e.preview_frame().is_some());

    e.set_preview(false).unwrap();
    let before = bells.load(Ordering::SeqCst);
    settle(&e);
    assert!(!e.picture_in_use(), "nobody looks");
    assert!(bells.load(Ordering::SeqCst) > before, "overlays are told");
    let rest = load("resting");
    assert!(preview < full * 0.6 && rest < preview, "full {full}, preview {preview}, rest {rest}");

    // Scenes and transitions can change while resting.
    e.set_transition(&TransitionSpec { kind: TransitionKind::Fade, duration_ms: 300, ..Default::default() }).unwrap();
    e.transition_to(&red).unwrap();
    assert!(!e.picture_in_use());

    // Recording from rest: right rate, and the picture is there from the first frame.
    let file = tmp.path().join("r.mkv");
    let t0 = Instant::now();
    e.start_recording(&RecordingRequest { path: file.clone(), container: RecordingContainer::Mkv, video_bitrate_kbps: 4000, video_encoder: None, audio_tracks: 1 }).unwrap();
    eprintln!("recording started from rest in {:?}", t0.elapsed());
    assert!(e.picture_in_use());
    e.start_replay_buffer(&ReplayRequest { directory: tmp.path().into(), video_bitrate_kbps: 4000, max_seconds: 10, max_mb: 64 }).unwrap();
    settle(&e);
    assert!(e.picture_in_use(), "recording keeps it awake");
    e.stop_recording().unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert!(e.replay_status().active, "the shared encoder outlives the recording");
    e.stop_replay_buffer().unwrap();
    let rate = Command::new("ffprobe").args(["-v", "error", "-select_streams", "v", "-show_entries", "stream=avg_frame_rate", "-of", "csv=p=0"]).arg(&file).output().unwrap().stdout;
    let rate = String::from_utf8_lossy(&rate).trim().trim_end_matches(',').to_string();
    let (n, d) = rate.split_once('/').unwrap();
    let fps = n.parse::<f64>().unwrap() / d.parse::<f64>().unwrap();
    assert!((fps - 60.0).abs() < 1.0, "recorded at the profile's rate: {rate}");
    let c = first_frame_rgb(&file);
    assert!(c[0] > 200 && c[1] < 60, "no black start: {c:?}");

    // A media file's sound is part of its picture, so its meter needs both.
    // A microphone's doesn't.
    settle(&e);
    assert!(!e.picture_in_use());
    e.audio_levels();
    assert!(!e.picture_in_use());
    let clip = tmp.path().join("clip.mp4");
    let made = Command::new("ffmpeg").args(["-v", "error", "-f", "lavfi", "-i", "testsrc=s=320x180:d=2", "-f", "lavfi", "-i", "sine=d=2", "-shortest"]).arg(&clip).status().unwrap();
    assert!(made.success());
    e.set_program(&ProgramSpec { items: vec![ProgramItem::fitted(SourceSpec::MediaFile { path: clip.to_string_lossy().into(), looping: true })] }).unwrap();
    assert!(!e.picture_in_use());
    e.audio_levels();
    assert!(e.picture_in_use());
}
