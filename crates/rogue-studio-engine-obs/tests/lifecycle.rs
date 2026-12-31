//! Start and shut down libobs without streaming (ROGUE_OBS_TEST=1).
use std::time::Duration;

use rogue_studio_core::media::{MediaEngine, ProgramItem, ProgramSpec, SourceSpec};
use rogue_studio_core::settings::ProfileTemplate;
use rogue_studio_engine_obs::{ObsConfig, ObsEngine};

#[test]
fn start_and_shutdown_cleanly() {
    if std::env::var("ROGUE_OBS_TEST").as_deref() != Ok("1") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let config = ObsConfig::detect(tmp.path(), tmp.path().join("obs-config"));
    let engine = ObsEngine::start(&config, &ProfileTemplate::Light.settings()).unwrap();
    engine
        .set_program(&ProgramSpec { items: vec![ProgramItem::fitted(SourceSpec::ColorFill { rgba: 0x8B3DFFFF })] })
        .unwrap();

    // Preview: real JPEG frames at preview size, refreshing over time.
    assert!(engine.preview_frame().is_none(), "no frames while disabled");
    engine.set_preview(true).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    let a = engine.preview_frame().expect("preview frame");
    assert_eq!((a.width, a.height), (1280, 720));
    assert_eq!(&a.jpeg[..2], &[0xFF, 0xD8], "JPEG start marker");
    assert_eq!(&a.jpeg[a.jpeg.len() - 2..], &[0xFF, 0xD9], "JPEG end marker");
    std::fs::write(tmp.path().join("preview.jpg"), &*a.jpeg).unwrap();
    if let Ok(dir) = std::env::var("ROGUE_OBS_ARTIFACTS") {
        std::fs::write(std::path::Path::new(&dir).join("preview.jpg"), &*a.jpeg).unwrap();
    }
    // The same picture is encoded once, not ten times a second.
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(engine.preview_frame().unwrap().sequence, a.sequence, "nothing changed");
    // A changing picture arrives at the preview's rate.
    let t0 = std::time::Instant::now();
    for n in 0..40u32 {
        engine.set_program(&ProgramSpec { items: vec![ProgramItem::fitted(SourceSpec::ColorFill { rgba: (n * 6) << 24 | 0xFF })] }).unwrap();
        std::thread::sleep(Duration::from_millis(50));
    }
    let b = engine.preview_frame().unwrap();
    let rate = (b.sequence - a.sequence) as f64 / t0.elapsed().as_secs_f64();
    eprintln!("preview: {} bytes per frame, ~{rate:.1} fps", b.jpeg.len());
    assert!((5.0..=15.0).contains(&rate), "about 10 a second: {rate}");

    // Video settings can change while the preview runs (it pauses around the reset).
    engine.apply_profile(&ProfileTemplate::Standard.settings()).unwrap();
    std::thread::sleep(Duration::from_millis(1000));
    assert!(engine.preview_frame().is_some(), "the preview survives new video settings");
    engine.set_preview(false).unwrap();
    assert!(engine.preview_frame().is_none());
    drop(engine);
}
