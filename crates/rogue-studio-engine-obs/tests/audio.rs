//! Audio mixer against real libobs (ROGUE_OBS_TEST=1): a generated tone at a
//! known level is played through a media-file source and measured with the
//! engine's level meters under different volume and mute settings.

use std::process::Command;
use std::time::Duration;

use rogue_studio_core::media::{AudioProps, MediaEngine, ProgramItem, ProgramSpec, SourceSpec, StreamEncoding, StreamTarget};
use rogue_studio_core::secrets::SecretString;
use rogue_studio_core::settings::ProfileTemplate;
use rogue_studio_engine_obs::{ObsConfig, ObsEngine};

fn peak(engine: &ObsEngine, id: &str) -> f32 {
    // Average a few readings to smooth the meter's ballistics.
    let mut best = f32::NEG_INFINITY;
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(100));
        if let Some(l) = engine.audio_levels().into_iter().find(|l| l.id == id) {
            best = best.max(l.peak_db.iter().copied().fold(f32::NEG_INFINITY, f32::max));
        }
    }
    best
}

#[test]
fn meters_follow_volume_and_mute() {
    if std::env::var("ROGUE_OBS_TEST").as_deref() != Ok("1") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let tone = tmp.path().join("tone.wav");
    // 1 kHz sine at amplitude 0.5 on both channels = -6 dBFS peak, 5 s.
    let ok = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "aevalsrc=0.5*sin(2*PI*1000*t)|0.5*sin(2*PI*1000*t):s=48000:d=5"])
        .arg(&tone)
        .status()
        .unwrap()
        .success();
    assert!(ok, "ffmpeg generated the tone");
    // Independent reference: ffmpeg's own measurement of the file.
    let out = Command::new("ffmpeg").args(["-hide_banner", "-i"]).arg(&tone).args(["-af", "volumedetect", "-f", "null", "-"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stderr);
    let reference: f32 = text
        .lines()
        .find_map(|l| l.split("max_volume:").nth(1))
        .and_then(|v| v.trim().trim_end_matches(" dB").parse().ok())
        .expect("volumedetect output");
    eprintln!("reference (ffmpeg volumedetect): {reference:.1} dBFS");

    let config = ObsConfig::detect(tmp.path(), tmp.path().join("obs-config"));
    let engine = ObsEngine::start(&config, &ProfileTemplate::Light.settings()).unwrap();
    let mut item = ProgramItem::fitted(SourceSpec::MediaFile { path: tone.to_string_lossy().into(), looping: true });
    let id = item.id.clone();
    engine.set_program(&ProgramSpec { items: vec![item.clone()] }).unwrap();
    std::thread::sleep(Duration::from_millis(800));

    let unity = peak(&engine, &id);
    eprintln!("unity gain peak: {unity:.1} dBFS");
    assert!((unity - reference).abs() < 1.5, "meter matches the reference: {unity} vs {reference}");

    item.audio = AudioProps { volume_db: -20.0, ..Default::default() };
    engine.set_program(&ProgramSpec { items: vec![item.clone()] }).unwrap();
    // The meter holds a peak for a moment.
    std::thread::sleep(Duration::from_millis(300));
    let quiet = peak(&engine, &id);
    eprintln!("-20 dB fader peak: {quiet:.1} dBFS");
    assert!((unity - quiet - 20.0).abs() < 2.5, "fader lowers the level by ~20 dB ({unity} → {quiet})");

    item.audio = AudioProps { muted: true, ..Default::default() };
    engine.set_program(&ProgramSpec { items: vec![item.clone()] }).unwrap();
    let muted = peak(&engine, &id);
    let level = engine.audio_levels().into_iter().find(|l| l.id == id).unwrap();
    eprintln!("muted: flag={} level={muted:.1} dBFS", level.muted);
    assert!(level.muted, "mute is reported");
    assert!((muted - reference).abs() < 1.5, "a muted source still shows its input level");

    // What actually goes out: stream muted, then unmuted, and measure the
    // audio the server received each time.
    let received_max = |engine: &ObsEngine, port: u16, name: &str| -> f32 {
        let file = tmp.path().join(name);
        let url = format!("rtmp://127.0.0.1:{port}/live/k");
        let mut server = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-listen", "1", "-i", &url, "-c", "copy"])
            .arg(&file)
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(1200));
        let target = StreamTarget { server_url: format!("rtmp://127.0.0.1:{port}/live"), stream_key: SecretString::new("k") };
        engine.start_stream(&target, &StreamEncoding { video_bitrate_kbps: 1000, ..Default::default() }).unwrap();
        std::thread::sleep(Duration::from_secs(4));
        engine.stop_stream().unwrap();
        std::thread::sleep(Duration::from_secs(2));
        let _ = server.kill();
        let _ = server.wait();
        let out = Command::new("ffmpeg").args(["-hide_banner", "-i"]).arg(&file).args(["-vn", "-af", "volumedetect", "-f", "null", "-"]).output().unwrap();
        String::from_utf8_lossy(&out.stderr)
            .lines()
            .find_map(|l| l.split("max_volume:").nth(1))
            .and_then(|v| v.trim().trim_end_matches(" dB").parse().ok())
            .unwrap_or(f32::NAN)
    };
    let out_muted = received_max(&engine, 19361, "muted.flv");
    eprintln!("received audio while muted: max {out_muted:.1} dB");
    assert!(out_muted < -60.0, "muted source is silent in the stream");

    // Unmuting brings the level back; the source was not recreated.
    item.audio = AudioProps::default();
    engine.set_program(&ProgramSpec { items: vec![item.clone()] }).unwrap();
    assert!((peak(&engine, &id) - reference).abs() < 1.5);
    assert_eq!(engine.live_source_count(), 1);
    let out_unmuted = received_max(&engine, 19362, "unmuted.flv");
    eprintln!("received audio unmuted: max {out_unmuted:.1} dB");
    assert!(out_unmuted > -12.0, "unmuted tone reaches the stream");
}
