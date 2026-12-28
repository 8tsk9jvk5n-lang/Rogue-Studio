//! Multistreaming against real libobs: three destinations at once (two with
//! matching settings, which must share one encoder), a destination whose
//! server is down, a dropped connection that recovers, and independent stop.
//!
//!     DISPLAY=:99 ROGUE_OBS_TEST=1 cargo test -p rogue-studio-engine-obs --test multistream -- --nocapture

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use rogue_studio_core::media::{MediaEngine, OutputState, OutputStats, ProgramItem, ProgramSpec, Reconnect, SourceSpec, StreamEncoding, StreamTarget};
use rogue_studio_core::secrets::SecretString;
use rogue_studio_core::settings::ProfileTemplate;
use rogue_studio_engine_obs::{ObsConfig, ObsEngine};

fn server(port: u16, out: &Path) -> Child {
    Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-listen", "1", "-i", &format!("rtmp://127.0.0.1:{port}/live/key"), "-c", "copy"])
        .arg(out)
        .stdin(Stdio::null())
        .spawn()
        .expect("ffmpeg")
}

fn target(port: u16) -> StreamTarget {
    StreamTarget { server_url: format!("rtmp://127.0.0.1:{port}/live"), stream_key: SecretString::new("key") }
}

fn enc(kbps: u32) -> StreamEncoding {
    StreamEncoding { video_bitrate_kbps: kbps, audio_bitrate_kbps: 128, keyframe_interval_sec: 2, video_encoder: Some("obs_x264".into()) }
}

fn wait(engine: &ObsEngine, id: &str, secs: u64, pred: impl Fn(&OutputState) -> bool) -> OutputStats {
    let start = Instant::now();
    loop {
        let s = engine.output_stats(id).unwrap();
        if pred(&s.state) || start.elapsed() > Duration::from_secs(secs) {
            return s;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn probe_kbps(path: &Path) -> (f64, String) {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration,size:stream=codec_name", "-of", "default=nw=1"])
        .arg(path)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let (dur, size) = (get("duration="), get("size="));
    (if dur > 0.0 { size * 8.0 / dur / 1000.0 } else { 0.0 }, text)
}

#[test]
fn several_destinations_at_once() {
    if std::env::var("ROGUE_OBS_TEST").as_deref() != Ok("1") {
        eprintln!("skipped: set ROGUE_OBS_TEST=1");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let engine = ObsEngine::start(&ObsConfig::detect(tmp.path(), tmp.path().join("cfg")), &ProfileTemplate::Light.settings()).unwrap();
    // Moving content so the encoder has real work: the X screen over a colour.
    let displays = engine.list_devices(rogue_studio_core::media::DeviceKind::Display).unwrap();
    engine
        .set_program(&ProgramSpec {
            items: vec![
                ProgramItem::fitted(SourceSpec::ColorFill { rgba: 0x204080FF }),
                ProgramItem::fitted(SourceSpec::Display { device_id: displays.first().map(|d| d.id.clone()) }),
            ],
        })
        .unwrap();

    let (fa, fb, fc, fb2) = (tmp.path().join("a.flv"), tmp.path().join("b.flv"), tmp.path().join("c.flv"), tmp.path().join("b2.flv"));
    let mut sa = server(19381, &fa);
    let mut sb = server(19382, &fb);
    let mut sc = server(19383, &fc);
    std::thread::sleep(Duration::from_millis(800));

    let quick = Reconnect { retries: 15, delay_sec: 1 };
    engine.start_output("a", &target(19381), &enc(3000), quick).unwrap();
    engine.start_output("b", &target(19382), &enc(3000), quick).unwrap();
    engine.start_output("c", &target(19383), &enc(1200), quick).unwrap();
    // Nothing listens on 19389: this one must fail alone.
    engine.start_output("down", &target(19389), &enc(3000), Reconnect { retries: 0, delay_sec: 1 }).unwrap();
    assert_eq!(engine.start_output("a", &target(19381), &enc(3000), quick).unwrap_err().code(), "conflict");

    for id in ["a", "b", "c"] {
        let s = wait(&engine, id, 20, |s| matches!(s, OutputState::Live));
        assert!(matches!(s.state, OutputState::Live), "{id} live: {:?}", s.state);
    }
    let down = wait(&engine, "down", 40, |s| matches!(s, OutputState::Stopped { .. }));
    eprintln!("down: {:?}", down.state);
    assert!(matches!(&down.state, OutputState::Stopped { error: Some(e) } if e.contains("connect")), "{:?}", down.state);

    std::thread::sleep(Duration::from_secs(4));
    let (a, b, c) = (engine.output_stats("a").unwrap(), engine.output_stats("b").unwrap(), engine.output_stats("c").unwrap());
    eprintln!("a shared={} {:?}kbps  b shared={} {:?}kbps  c shared={} {:?}kbps", a.encoder_shared, a.bitrate_kbps, b.encoder_shared, b.bitrate_kbps, c.encoder_shared, c.bitrate_kbps);
    assert!(a.encoder_shared && b.encoder_shared, "matching settings share one encoder");
    assert!(!c.encoder_shared, "different bitrate gets its own encoder");
    assert!(matches!(c.state, OutputState::Live) && matches!(a.state, OutputState::Live), "the failed destination did not disturb the others");

    // Drop b's connection; it must retry and come back once the server returns.
    sb.kill().unwrap();
    sb.wait().unwrap();
    let r = wait(&engine, "b", 20, |s| matches!(s, OutputState::Reconnecting));
    eprintln!("b after server loss: {:?}", r.state);
    assert!(matches!(r.state, OutputState::Reconnecting), "{:?}", r.state);
    assert!(matches!(engine.output_stats("a").unwrap().state, OutputState::Live), "a unaffected (shares b's encoder)");
    let mut sb2 = server(19382, &fb2);
    let back = wait(&engine, "b", 40, |s| matches!(s, OutputState::Live));
    eprintln!("b after server returns: {:?}", back.state);
    assert!(matches!(back.state, OutputState::Live), "b reconnected: {:?}", back.state);
    std::thread::sleep(Duration::from_secs(3));

    // Stop a alone: b keeps streaming on the shared encoder.
    engine.stop_output("a").unwrap();
    assert!(matches!(engine.output_stats("a").unwrap().state, OutputState::Idle));
    std::thread::sleep(Duration::from_secs(2));
    let b = engine.output_stats("b").unwrap();
    assert!(matches!(b.state, OutputState::Live), "{:?}", b.state);
    assert!(!b.encoder_shared, "b is now the encoder's only user");
    engine.stop_output("b").unwrap();
    engine.stop_output("c").unwrap();

    for s in [&mut sa, &mut sb2, &mut sc] {
        let start = Instant::now();
        while s.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(200));
        }
        let _ = s.kill();
        let _ = s.wait();
    }
    let (ka, ta) = probe_kbps(&fa);
    let (kb2, tb2) = probe_kbps(&fb2);
    let (kc, tc) = probe_kbps(&fc);
    eprintln!("received: a {ka:.0} kbps, b(after reconnect) {kb2:.0} kbps, c {kc:.0} kbps\n{ta}\n{tc}");
    for t in [&ta, &tb2, &tc] {
        assert!(t.contains("codec_name=h264") && t.contains("codec_name=aac"), "{t}");
    }
    assert!(kc < ka * 0.75, "the 1200 kbps destination really received less than the 3000 kbps one ({kc:.0} vs {ka:.0})");
}
