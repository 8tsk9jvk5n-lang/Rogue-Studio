//! Milestone 3 features against real libobs (ROGUE_OBS_TEST=1): transitions,
//! Studio-mode preview, filters, multi-track recording while streaming, and
//! the replay buffer. Colours are checked on decoded preview frames; files
//! are checked with ffprobe.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use rogue_studio_core::media::*;
use rogue_studio_core::secrets::SecretString;
use rogue_studio_core::settings::{ProfileTemplate, RecordingContainer};
use rogue_studio_engine_obs::{ObsConfig, ObsEngine};

fn center_rgb(jpeg: &[u8], dir: &Path) -> (u8, u8, u8) {
    let f = dir.join("frame.jpg");
    std::fs::write(&f, jpeg).unwrap();
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(&f)
        .args(["-vf", "crop=8:8:316:176,scale=1:1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap();
    (out.stdout[0], out.stdout[1], out.stdout[2])
}

fn fresh_frame(get: impl Fn() -> Option<PreviewFrame>, after: u64) -> PreviewFrame {
    let t0 = Instant::now();
    loop {
        if let Some(f) = get().filter(|f| f.sequence > after) {
            return f;
        }
        assert!(t0.elapsed() < Duration::from_secs(5), "no preview frame");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn fill(rgba: u32) -> ProgramItem {
    ProgramItem::fitted(SourceSpec::ColorFill { rgba })
}

fn probe(path: &Path) -> String {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "stream=codec_type,codec_name:format=duration", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn duration_of(report: &str) -> f64 {
    report.lines().filter_map(|l| l.trim().parse::<f64>().ok()).next().unwrap_or(0.0)
}

#[test]
fn studio_features_end_to_end() {
    if std::env::var("ROGUE_OBS_TEST").as_deref() != Ok("1") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let config = ObsConfig::detect(tmp.path(), tmp.path().join("obs-config"));
    let engine = ObsEngine::start(&config, &ProfileTemplate::Light.settings()).unwrap();
    let (red, blue, green) = (0xFF0000FFu32, 0x0000FFFFu32, 0x00FF00FFu32);

    // ---------------------------------------------------------- layer sizes
    let png = tmp.path().join("logo.png");
    assert!(Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "color=c=lime:s=300x200", "-frames:v", "1"])
        .arg(&png)
        .status()
        .unwrap()
        .success());
    let mut logo = ProgramItem::fitted(SourceSpec::Image { path: png.to_string_lossy().into() });
    logo.id = "logo".into();
    logo.transform = Transform { fit: false, x: 10.0, y: 20.0, scale_x: 2.0, ..Default::default() };
    let mut sound = ProgramItem::fitted(SourceSpec::DesktopAudio { device_id: None });
    sound.id = "sound".into();
    let with_logo = ProgramSpec { items: vec![fill(red), logo, sound] };
    engine.set_program(&with_logo).unwrap();
    let t0 = Instant::now();
    while engine.layer_sizes(&with_logo).len() < 2 && t0.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let sizes = engine.layer_sizes(&with_logo);
    let of = |id: &str| sizes.iter().find(|s| s.id == id).map(|s| (s.width, s.height));
    assert_eq!(of("logo"), Some((300, 200)), "the picture's own size, not the scaled one");
    assert_eq!(of("sound"), None, "sound has no size");
    assert_eq!(sizes.len(), 2);

    // ---------------------------------------------------------- transitions
    engine.set_program(&ProgramSpec { items: vec![fill(red)] }).unwrap();
    engine.set_preview(true).unwrap();
    let f = fresh_frame(|| engine.preview_frame(), 0);
    let c = center_rgb(&f.jpeg, tmp.path());
    assert!(c.0 > 200 && c.2 < 60, "program starts red: {c:?}");

    engine.set_transition(&TransitionSpec { kind: TransitionKind::Fade, duration_ms: 1200, ..Default::default() }).unwrap();
    engine.transition_to(&ProgramSpec { items: vec![fill(blue)] }).unwrap();
    std::thread::sleep(Duration::from_millis(550));
    let mid = fresh_frame(|| engine.preview_frame(), f.sequence);
    let m = center_rgb(&mid.jpeg, tmp.path());
    eprintln!("mid-fade colour: {m:?}");
    assert!(m.0 > 40 && m.2 > 40, "halfway through a fade both scenes are visible: {m:?}");
    std::thread::sleep(Duration::from_millis(1200));
    let end = fresh_frame(|| engine.preview_frame(), mid.sequence);
    let e = center_rgb(&end.jpeg, tmp.path());
    assert!(e.2 > 200 && e.0 < 60, "fade ends on blue: {e:?}");

    engine.set_transition(&TransitionSpec { kind: TransitionKind::Cut, duration_ms: 0, ..Default::default() }).unwrap();
    engine.transition_to(&ProgramSpec { items: vec![fill(red)] }).unwrap();
    std::thread::sleep(Duration::from_millis(250));
    let cut = fresh_frame(|| engine.preview_frame(), end.sequence);
    assert!(center_rgb(&cut.jpeg, tmp.path()).0 > 200, "cut is immediate");
    for kind in [TransitionKind::Swipe, TransitionKind::Slide, TransitionKind::FadeToColor] {
        engine.set_transition(&TransitionSpec { kind, duration_ms: 300, ..Default::default() }).unwrap();
    }
    // Stinger: a generated 1 s clip; the scene switches 300 ms in.
    let clip = tmp.path().join("stinger.mp4");
    assert!(Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "color=c=white:s=640x360:d=1:r=30", "-pix_fmt", "yuv420p"])
        .arg(&clip)
        .status()
        .unwrap()
        .success());
    engine
        .set_transition(&TransitionSpec { kind: TransitionKind::Stinger, duration_ms: 1000, stinger_path: Some(clip.to_string_lossy().into()), stinger_point_ms: 300 })
        .unwrap();
    // OBS loads the stinger clip in the background when the transition is set
    // (in real use, long before the switch).
    std::thread::sleep(Duration::from_millis(1500));
    let before = engine.preview_frame().map(|f| f.sequence).unwrap_or(0);
    engine.transition_to(&ProgramSpec { items: vec![fill(blue)] }).unwrap();
    let mut frames = Vec::new();
    let t0 = Instant::now();
    let mut last = before;
    while t0.elapsed() < Duration::from_millis(1200) {
        if let Some(f) = engine.preview_frame().filter(|f| f.sequence > last) {
            last = f.sequence;
            frames.push(f);
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let samples: Vec<_> = frames.iter().map(|f| center_rgb(&f.jpeg, tmp.path())).collect();
    let during = *samples.iter().max_by_key(|c| c.1).unwrap_or(&(0, 0, 0));
    std::thread::sleep(Duration::from_millis(1000));
    let after = center_rgb(&fresh_frame(|| engine.preview_frame(), 0).jpeg, tmp.path());
    eprintln!("stinger: during {during:?}, after {after:?}");
    assert!(during.1 > 150, "the stinger clip (white) plays over the switch: {during:?}");
    assert!(after.2 > 200 && after.0 < 60, "the new scene is live after the stinger: {after:?}");

    // ---------------------------------------------------------- studio mode
    engine.set_program(&ProgramSpec { items: vec![fill(blue)] }).unwrap();
    engine.set_studio_preview(Some(&ProgramSpec { items: vec![fill(green)] })).unwrap();
    let sp = fresh_frame(|| engine.studio_preview_frame(), 0);
    let s = center_rgb(&sp.jpeg, tmp.path());
    std::thread::sleep(Duration::from_millis(200));
    let pg = center_rgb(&fresh_frame(|| engine.preview_frame(), 0).jpeg, tmp.path());
    eprintln!("studio preview {s:?}, program {pg:?}");
    assert!(s.1 > 200 && s.0 < 60, "studio preview shows the off-air scene");
    assert!(pg.2 > 200 && pg.1 < 60, "program is unaffected");
    engine.set_studio_preview(None).unwrap();
    assert!(engine.studio_preview_frame().is_none());

    // ---------------------------------------------------------- video filters
    let check_center = |items: Vec<ProgramItem>| {
        engine.set_program(&ProgramSpec { items }).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        center_rgb(&fresh_frame(|| engine.preview_frame(), 0).jpeg, tmp.path())
    };
    let mut hidden = fill(red);
    hidden.filters = vec![FilterSpec::ColorCorrection { brightness: 0.0, contrast: 0.0, saturation: 0.0, gamma: 0.0, opacity: 0.0 }];
    let c = check_center(vec![fill(blue), hidden]);
    assert!(c.2 > 200 && c.0 < 60, "opacity 0 colour correction hides the red layer: {c:?}");
    let mut keyed = fill(red);
    keyed.filters = vec![FilterSpec::ChromaKey { color: 0xFF0000, similarity: 400, smoothness: 80 }];
    let c = check_center(vec![fill(blue), keyed]);
    assert!(c.2 > 200 && c.0 < 60, "chroma key removes the keyed colour: {c:?}");

    // ---------------------------------------------------------- audio filters
    let tone = tmp.path().join("tone.wav");
    assert!(Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "aevalsrc=0.5*sin(2*PI*1000*t)|0.5*sin(2*PI*1000*t):s=48000:d=30"])
        .arg(&tone)
        .status()
        .unwrap()
        .success());
    let level = |filters: Vec<FilterSpec>| {
        let mut item = ProgramItem::fitted(SourceSpec::MediaFile { path: tone.to_string_lossy().into(), looping: true });
        item.filters = filters;
        let id = item.id.clone();
        engine.set_program(&ProgramSpec { items: vec![item] }).unwrap();
        std::thread::sleep(Duration::from_millis(1200));
        let mut best = f32::NEG_INFINITY;
        for _ in 0..6 {
            std::thread::sleep(Duration::from_millis(100));
            if let Some(l) = engine.audio_levels().into_iter().find(|l| l.id == id) {
                best = best.max(l.peak_db.iter().copied().fold(f32::NEG_INFINITY, f32::max));
            }
        }
        best
    };
    let base = level(vec![]);
    let gained = level(vec![FilterSpec::Gain { db: -10.0 }]);
    let gated = level(vec![FilterSpec::NoiseGate { open_db: -2.0, close_db: -3.0 }]);
    eprintln!("tone {base:.1} dB, with -10 dB gain {gained:.1} dB, gate above tone {gated:.1} dB");
    assert!((base - gained - 10.0).abs() < 2.0, "gain filter lowers the level by 10 dB");
    assert!(gated < -40.0, "a gate set above the tone keeps it closed");
    level(vec![FilterSpec::NoiseSuppression, FilterSpec::Compressor { ratio: 4.0, threshold_db: -20.0 }, FilterSpec::Limiter { threshold_db: -6.0 }, FilterSpec::Equalizer { low_db: 2.0, mid_db: 0.0, high_db: -2.0 }]);

    // ---------------------------------------------- recording while streaming
    let mut tone_item = ProgramItem::fitted(SourceSpec::MediaFile { path: tone.to_string_lossy().into(), looping: true });
    tone_item.audio.tracks = 0b11; // on tracks 1 and 2
    engine.set_program(&ProgramSpec { items: vec![fill(blue), tone_item] }).unwrap();
    let flv = tmp.path().join("stream.flv");
    let mut server = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-listen", "1", "-i", "rtmp://127.0.0.1:19371/live/k", "-c", "copy"])
        .arg(&flv)
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    engine
        .start_stream(&StreamTarget { server_url: "rtmp://127.0.0.1:19371/live".into(), stream_key: SecretString::new("k") }, &StreamEncoding { video_bitrate_kbps: 1500, ..Default::default() })
        .unwrap();
    let mkv = tmp.path().join("take.mkv");
    let mp4 = tmp.path().join("take.mp4");
    engine
        .start_recording(&RecordingRequest { path: mkv.clone(), container: RecordingContainer::Mkv, video_bitrate_kbps: 4000, audio_tracks: 0b11, video_encoder: None })
        .unwrap();
    assert_eq!(engine.start_recording(&RecordingRequest { path: mp4.clone(), container: RecordingContainer::Mp4, video_bitrate_kbps: 4000, audio_tracks: 1, video_encoder: None }).unwrap_err().code(), "conflict");
    std::thread::sleep(Duration::from_secs(3));
    let rs = engine.recording_stats();
    eprintln!("recording stats: {rs:?}");
    assert!(matches!(rs.state, RecordingState::Recording) && rs.bytes > 0);
    assert_eq!(engine.stream_stats().unwrap().state, OutputState::Live, "stream live while recording");
    engine.stop_recording().unwrap();
    engine.stop_stream().unwrap();
    std::thread::sleep(Duration::from_secs(1));
    let _ = server.kill();
    let _ = server.wait();
    let rec = probe(&mkv);
    eprintln!("recording: {rec}");
    assert_eq!(rec.matches("audio").count(), 2, "two audio tracks recorded");
    assert!(rec.contains("h264,video") || rec.contains("video"));
    assert!(duration_of(&rec) > 2.0, "about 3 s recorded");
    assert!(probe(&flv).contains("audio"), "the stream received audio at the same time");

    // Fragmented MP4 records and is readable.
    let fmp4 = tmp.path().join("frag.mp4");
    engine
        .start_recording(&RecordingRequest { path: fmp4.clone(), container: RecordingContainer::FragmentedMp4, video_bitrate_kbps: 3000, audio_tracks: 1, video_encoder: None })
        .unwrap();
    std::thread::sleep(Duration::from_secs(2));
    engine.stop_recording().unwrap();
    let fr = probe(&fmp4);
    assert!(fr.contains("video") && fr.contains("audio") && duration_of(&fr) > 1.0, "fragmented MP4: {fr}");

    // ---------------------------------------------------------- replay buffer
    let replays = tmp.path().join("replays");
    engine.start_replay_buffer(&ReplayRequest { directory: replays.clone(), max_seconds: 5, max_mb: 256, video_bitrate_kbps: 3000 }).unwrap();
    std::thread::sleep(Duration::from_secs(4));
    engine.save_replay().unwrap();
    let t0 = Instant::now();
    let saved = loop {
        let st = engine.replay_status();
        if let Some(p) = st.saved.last() {
            break p.clone();
        }
        assert!(t0.elapsed() < Duration::from_secs(10), "replay saved");
        std::thread::sleep(Duration::from_millis(200));
    };
    std::thread::sleep(Duration::from_millis(800));
    let rp = probe(Path::new(&saved));
    eprintln!("replay {saved}: {rp}");
    let d = duration_of(&rp);
    assert!(d > 2.0 && d <= 6.5, "replay holds up to the last 5 s: {d}");
    engine.stop_replay_buffer().unwrap();
    assert!(!engine.replay_status().active);
}
