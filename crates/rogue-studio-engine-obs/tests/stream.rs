//! End-to-end test against real libobs: start the engine, enumerate devices,
//! build a program, stream RTMP to a local ffmpeg server and verify the
//! received media with ffprobe.
//!
//! Needs libobs, its plugins, a display (Xvfb works) and ffmpeg/ffprobe, so it
//! only runs when ROGUE_OBS_TEST=1:
//!
//!     Xvfb :99 & DISPLAY=:99 ROGUE_OBS_TEST=1 cargo test -p rogue-studio-engine-obs --test stream -- --nocapture

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rogue_studio_core::media::{DeviceKind, EngineState, MediaEngine, OutputState, ProgramItem, ProgramSpec, SourceSpec, StreamEncoding, StreamTarget, Transform};
use rogue_studio_core::secrets::SecretString;
use rogue_studio_core::settings::ProfileTemplate;
use rogue_studio_engine_obs::{ObsConfig, ObsEngine};

fn enabled() -> bool {
    std::env::var("ROGUE_OBS_TEST").as_deref() == Ok("1")
}

fn wait_for(engine: &ObsEngine, timeout: Duration, pred: impl Fn(&OutputState) -> bool) -> rogue_studio_core::media::OutputStats {
    let start = Instant::now();
    loop {
        let s = engine.stream_stats().unwrap();
        if pred(&s.state) || start.elapsed() > timeout {
            return s;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

#[test]
fn engine_streams_rtmp_end_to_end() {
    if !enabled() {
        eprintln!("skipped: set ROGUE_OBS_TEST=1 to run against real libobs");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let config = ObsConfig::detect(tmp.path(), tmp.path().join("obs-config"));
    let profile = ProfileTemplate::Light.settings(); // 1080p canvas → 720p30 output
    let engine = ObsEngine::start(&config, &profile).expect("libobs starts");

    // 1. Status reflects what the loaded plugins really provide.
    let status = engine.status();
    assert!(matches!(status.state, EngineState::Ready));
    eprintln!("engine: {}  inputs: {:?}", status.engine_name, engine.input_types());
    eprintln!("video encoders: {:?}", status.capabilities.video_encoders);
    assert!(status.capabilities.rtmp_output);
    assert!(status.capabilities.display_capture);
    assert!(!status.capabilities.video_encoders.is_empty());

    // 2. Real device enumeration: the X server's screen.
    let displays = engine.list_devices(DeviceKind::Display).unwrap();
    eprintln!("displays: {displays:?}");
    assert!(!displays.is_empty(), "xshm should list at least one screen");
    let mics = engine.list_devices(DeviceKind::Microphone);
    eprintln!("microphones: {mics:?}");

    // 3. Program: background colour with the captured display on top.
    let display = SourceSpec::Display { device_id: Some(displays[0].id.clone()) };
    let scene_a = ProgramSpec { items: vec![ProgramItem::fitted(SourceSpec::ColorFill { rgba: 0x1A0C34FF }), ProgramItem::fitted(display.clone())] };
    // Scene B: same display, shrunk into a corner and cropped, plus a hidden colour.
    let corner = Transform { fit: false, x: 960.0, y: 540.0, scale_x: 0.5, scale_y: 0.5, crop_left: 10, ..Default::default() };
    let scene_b = ProgramSpec {
        items: vec![
            ProgramItem { visible: false, ..ProgramItem::fitted(SourceSpec::ColorFill { rgba: 0xFF0000FF }) },
            ProgramItem { transform: corner, ..ProgramItem::fitted(display.clone()) },
        ],
    };
    engine.set_program(&scene_b).unwrap();
    engine.set_program(&scene_a).unwrap();
    assert_eq!(engine.live_source_count(), 2, "display reused across scenes, unused colour released");

    // 4. Local RTMP server.
    let out = tmp.path().join("received.flv");
    let mut server = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-listen", "1", "-i", "rtmp://127.0.0.1:19350/live/test-key", "-c", "copy"])
        .arg(&out)
        .stdin(Stdio::null())
        .spawn()
        .expect("ffmpeg available");
    std::thread::sleep(Duration::from_millis(1500));

    // 5. Stream.
    let target = StreamTarget { server_url: "rtmp://127.0.0.1:19350/live".into(), stream_key: SecretString::new("test-key") };
    let enc = StreamEncoding { video_bitrate_kbps: 2500, ..Default::default() };
    engine.start_stream(&target, &enc).expect("stream starts");
    assert_eq!(engine.start_stream(&target, &enc).unwrap_err().code(), "conflict", "second start is refused");

    let live = wait_for(&engine, Duration::from_secs(15), |s| matches!(s, OutputState::Live));
    assert!(matches!(live.state, OutputState::Live), "went live: {live:?}");
    // Switching scenes while live keeps the stream running.
    engine.set_program(&scene_b).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    engine.set_program(&scene_a).unwrap();
    std::thread::sleep(Duration::from_secs(5));
    let stats = engine.stream_stats().unwrap();
    eprintln!("stats after ~5s live: {stats:?}");
    assert!(stats.total_bytes > 100_000, "bytes sent");
    assert!(stats.total_frames > 60, "frames encoded");
    assert!(stats.bitrate_kbps.unwrap_or(0.0) > 100.0, "measured bitrate");

    // Video settings cannot change mid-stream.
    assert_eq!(engine.apply_profile(&ProfileTemplate::Standard.settings()).unwrap_err().code(), "conflict");

    engine.stop_stream().unwrap();
    assert!(matches!(engine.stream_stats().unwrap().state, OutputState::Idle));

    // 6. Server side: what arrived is real H.264 + AAC at the output size.
    let deadline = Instant::now() + Duration::from_secs(10);
    while server.try_wait().unwrap().is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = server.kill();
    let probe = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "stream=codec_name,width,height", "-of", "csv=p=0"])
        .arg(&out)
        .output()
        .unwrap();
    let report = String::from_utf8_lossy(&probe.stdout);
    eprintln!("ffprobe: {report}");
    assert!(report.contains("h264,1280,720"), "video stream received");
    assert!(report.contains("aac"), "audio stream received");

    // 7. Failure is reported, not hidden: nothing listens on this port.
    let bad = StreamTarget { server_url: "rtmp://127.0.0.1:19351/live".into(), stream_key: SecretString::new("x") };
    engine.start_stream(&bad, &enc).unwrap();
    let t0 = Instant::now();
    let failed = wait_for(&engine, Duration::from_secs(40), |s| matches!(s, OutputState::Stopped { .. } | OutputState::Reconnecting));
    eprintln!("unreachable server after {:?}: {failed:?}", t0.elapsed());
    assert!(matches!(&failed.state, OutputState::Stopped { error: Some(e) } if e.contains("Could not connect")));
    assert!(t0.elapsed() < Duration::from_secs(10), "failure reported promptly via libobs stop signal");
    engine.stop_stream().unwrap();

    // 8. Profile changes apply when idle.
    engine.apply_profile(&ProfileTemplate::Standard.settings()).unwrap();
}
