//! Window capture against real libobs (ROGUE_OBS_TEST=1): a red test window
//! is listed and captured. On systems without game capture or application
//! audio (everything but Windows), those sources fail with an explanation
//! instead of showing nothing.
//!
//! Linux needs an EWMH window manager for the window list, and a GPU-backed
//! X server for XComposite to import window pixels (EGL images). Set
//! ROGUE_OBS_GPU=1 where that exists to also check the captured pixels; a
//! virtual display without a GPU can't provide them (OBS itself shows
//! nothing there either).

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use rogue_studio_core::media::*;
use rogue_studio_core::settings::ProfileTemplate;
use rogue_studio_engine_obs::{ObsConfig, ObsEngine};

fn rgb_at(jpeg: &[u8], dir: &Path, x: u32, y: u32) -> (u8, u8, u8) {
    let f = dir.join("frame.jpg");
    std::fs::write(&f, jpeg).unwrap();
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(&f)
        .args(["-vf", &format!("crop=8:8:{}:{},scale=1:1", x - 4, y - 4), "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap();
    (out.stdout[0], out.stdout[1], out.stdout[2])
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn window_capture_shows_the_chosen_window() {
    if std::env::var("ROGUE_OBS_TEST").as_deref() != Ok("1") || !cfg!(target_os = "linux") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    // A solid red window to capture.
    let _win = Kill(
        Command::new("ffplay")
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=red:s=320x240:r=10", "-window_title", "RogueCaptureTest"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("ffplay"),
    );
    let config = ObsConfig::detect(tmp.path(), tmp.path().join("obs-config"));
    let engine = ObsEngine::start(&config, &ProfileTemplate::Light.settings()).unwrap();
    assert!(engine.status().capabilities.window_capture);

    // The window appears in the list (give it a moment to map).
    let t0 = Instant::now();
    let window = loop {
        let list = engine.list_devices(DeviceKind::Window).unwrap();
        if let Some(w) = list.iter().find(|d| d.name.contains("RogueCaptureTest")) {
            break w.clone();
        }
        assert!(t0.elapsed() < Duration::from_secs(10), "test window not listed: {list:?}");
        std::thread::sleep(Duration::from_millis(200));
    };
    eprintln!("captured window: {} ({})", window.name, window.id.replace('\r', "\\r").replace('\n', "\\n"));

    let blue = ProgramItem::fitted(SourceSpec::ColorFill { rgba: 0x0000FFFF });
    let cap = ProgramItem::fitted(SourceSpec::WindowCapture { window: window.id.clone(), capture_cursor: false });
    engine.set_program(&ProgramSpec { items: vec![blue, cap] }).unwrap();
    engine.set_preview(true).unwrap();
    let gpu = std::env::var("ROGUE_OBS_GPU").as_deref() == Ok("1");
    // XComposite needs a few frames before the window's pixels arrive.
    let t0 = Instant::now();
    let centre = if !gpu {
        eprintln!("ROGUE_OBS_GPU not set: window listed and capture created; pixel check skipped");
        (0, 0, 0)
    } else { loop {
        std::thread::sleep(Duration::from_millis(300));
        if let Some(f) = engine.preview_frame() {
            let c = rgb_at(&f.jpeg, tmp.path(), 320, 180);
            if c.0 > 200 && c.2 < 60 {
                break c;
            }
            assert!(t0.elapsed() < Duration::from_secs(10), "window pixels never arrived; centre is {c:?}");
        }
    } };
    if gpu {
        eprintln!("program centre: {centre:?}");
    }

    // Not available here: clear errors, not black layers.
    if !engine.status().capabilities.game_capture {
        let err = engine.set_program(&ProgramSpec { items: vec![ProgramItem::fitted(SourceSpec::GameCapture { window: None, capture_cursor: false })] }).unwrap_err();
        assert!(err.to_string().contains("Windows only"), "{err}");
    }
    if !engine.status().capabilities.application_audio_capture {
        let err = engine.set_program(&ProgramSpec { items: vec![ProgramItem::fitted(SourceSpec::ApplicationAudio { window: "x".into() })] }).unwrap_err();
        assert!(err.to_string().contains("Windows 10"), "{err}");
    }
}
