//! Milestone 6: overlay layers against real libobs (ROGUE_OBS_TEST=1).
//! Frames pushed for an overlay appear in the program output with their
//! transparency, update in place, and reach layers created later.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rogue_studio_core::media::*;
use rogue_studio_core::settings::ProfileTemplate;
use rogue_studio_engine_obs::{ObsConfig, ObsEngine};

/// Average colour of an 8×8 block of a preview JPEG, taken as 640×360, centred at (x, y).
fn rgb_at(jpeg: &[u8], dir: &Path, x: u32, y: u32) -> (u8, u8, u8) {
    let f = dir.join("frame.jpg");
    std::fs::write(&f, jpeg).unwrap();
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(&f)
        .args(["-vf", &format!("scale=640:360,crop=8:8:{}:{},scale=1:1", x - 4, y - 4), "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap();
    (out.stdout[0], out.stdout[1], out.stdout[2])
}

fn frame_after(engine: &ObsEngine, after: u64) -> PreviewFrame {
    let t0 = Instant::now();
    loop {
        if let Some(f) = engine.preview_frame().filter(|f| f.sequence > after) {
            return f;
        }
        assert!(t0.elapsed() < Duration::from_secs(5), "no preview frame");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Waits for libobs to show a pushed frame (async frames land on the next tick).
fn settled(engine: &ObsEngine) -> PreviewFrame {
    // An unchanged picture isn't encoded again, so take whatever is there.
    std::thread::sleep(Duration::from_millis(600));
    frame_after(engine, 0)
}

fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    // Raw RGBA → PNG through ffmpeg (already required by these tests).
    let raw = path.with_extension("rgba");
    std::fs::write(&raw, rgba).unwrap();
    let ok = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-i"])
        .arg(&raw)
        .args(["-frames:v", "1"])
        .arg(path)
        .status()
        .unwrap();
    assert!(ok.success());
}

fn whole(width: u32, height: u32, rgba: Vec<u8>) -> OverlayPicture {
    let all = Area { x0: 0, y0: 0, x1: width, y1: height };
    OverlayPicture { width, height, rgba: Arc::new(rgba), parts: vec![all], changed: vec![all] }
}

/// Left half opaque `left`, right half `right` (straight alpha).
fn picture(w: u32, h: u32, left: [u8; 4], right: [u8; 4]) -> Vec<u8> {
    let mut v = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..h {
        for x in 0..w {
            v.extend_from_slice(if x < w / 2 { &left } else { &right });
        }
    }
    v
}

#[test]
fn overlay_frames_reach_the_program() {
    if std::env::var("ROGUE_OBS_TEST").as_deref() != Ok("1") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let config = ObsConfig::detect(tmp.path(), tmp.path().join("obs-config"));
    let profile = ProfileTemplate::Light.settings();
    let (w, h) = (profile.video.base_width, profile.video.base_height);
    let engine = ObsEngine::start(&config, &profile).unwrap();

    // A frame pushed before any layer exists is kept for later.
    engine.push_overlay_frame("ov1", &whole(w, h, picture(w, h, [255, 0, 0, 255], [255, 0, 0, 128])));
    assert!(engine.active_overlays().is_empty());

    let blue = ProgramItem::fitted(SourceSpec::ColorFill { rgba: 0x0000FFFF });
    let overlay = ProgramItem::fitted(SourceSpec::Overlay { overlay_id: "ov1".into() });
    engine.set_program(&ProgramSpec { items: vec![blue.clone(), overlay.clone()] }).unwrap();
    engine.set_preview(true).unwrap();
    assert_eq!(engine.active_overlays(), vec!["ov1".to_string()]);

    let f = settled(&engine);
    let left = rgb_at(&f.jpeg, tmp.path(), 160, 180);
    let right = rgb_at(&f.jpeg, tmp.path(), 480, 180);
    eprintln!("opaque half {left:?}, half-transparent half {right:?}");
    assert!(left.0 > 220 && left.2 < 40, "opaque overlay pixels cover the scene: {left:?}");
    // libobs blends in linear light; a half-transparent PNG in OBS's own image
    // source must look exactly the same as the overlay.
    let png = tmp.path().join("half.png");
    let half: Vec<u8> = [255u8, 0, 0, 128].repeat((w * h) as usize);
    write_png(&png, w, h, &half);
    let image = ProgramItem::fitted(SourceSpec::Image { path: png.to_string_lossy().into() });
    engine.set_program(&ProgramSpec { items: vec![blue.clone(), image] }).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let reference = rgb_at(&settled(&engine).jpeg, tmp.path(), 480, 180);
    eprintln!("OBS image source, same 50% red: {reference:?}");
    let close = |a: u8, b: u8| (a as i32 - b as i32).abs() <= 6;
    assert!(close(right.0, reference.0) && close(right.1, reference.1) && close(right.2, reference.2), "overlay {right:?} vs image source {reference:?}");
    assert!(right.0 > 90 && right.2 > 90, "both layers visible through 50% alpha");
    engine.set_program(&ProgramSpec { items: vec![blue.clone(), overlay.clone()] }).unwrap();

    // A new frame replaces the picture.
    engine.push_overlay_frame("ov1", &whole(w, h, picture(w, h, [0, 0, 0, 0], [0, 255, 0, 255])));
    let f = settled(&engine);
    let left = rgb_at(&f.jpeg, tmp.path(), 160, 180);
    let right = rgb_at(&f.jpeg, tmp.path(), 480, 180);
    assert!(left.2 > 220 && left.0 < 40, "fully transparent shows the scene: {left:?}");
    assert!(right.1 > 220 && right.0 < 40 && right.2 < 40, "updated picture: {right:?}");

    // Frames for other overlays don't leak in; a wrong-sized buffer is ignored.
    engine.push_overlay_frame("other", &whole(w, h, picture(w, h, [255, 255, 255, 255], [255, 255, 255, 255])));
    engine.push_overlay_frame("ov1", &whole(w, h, vec![0u8; 16]));
    let f = settled(&engine);
    assert!(rgb_at(&f.jpeg, tmp.path(), 480, 180).1 > 220);

    // Only the changed part is uploaded, in its own place; empty parts vanish.
    let (l, r) = (Area { x0: 0, y0: 0, x1: w / 2, y1: h }, Area { x0: w / 2, y0: 0, x1: w, y1: h });
    let px = picture(w, h, [255, 0, 0, 255], [0, 0, 0, 0]);
    engine.push_overlay_frame("ov1", &OverlayPicture { width: w, height: h, rgba: Arc::new(px), parts: vec![l, r], changed: vec![l, r] });
    let f = settled(&engine);
    let (a, b) = (rgb_at(&f.jpeg, tmp.path(), 160, 180), rgb_at(&f.jpeg, tmp.path(), 480, 180));
    assert!(a.0 > 220 && a.2 < 40 && b.2 > 220 && b.0 < 40, "red | scene: {a:?} {b:?}");
    let px = picture(w, h, [255, 0, 0, 255], [0, 255, 0, 255]);
    engine.push_overlay_frame("ov1", &OverlayPicture { width: w, height: h, rgba: Arc::new(px), parts: vec![l, r], changed: vec![r] });
    let f = settled(&engine);
    let (a, b) = (rgb_at(&f.jpeg, tmp.path(), 160, 180), rgb_at(&f.jpeg, tmp.path(), 480, 180));
    assert!(a.0 > 220 && a.1 < 40 && b.1 > 220 && b.0 < 40, "red | green: {a:?} {b:?}");

    // Removing the layer stops tracking it; frames still kept for next time.
    engine.set_program(&ProgramSpec { items: vec![blue.clone()] }).unwrap();
    assert!(engine.active_overlays().is_empty());
    engine.set_program(&ProgramSpec { items: vec![blue, overlay] }).unwrap();
    let f = settled(&engine);
    assert!(rgb_at(&f.jpeg, tmp.path(), 480, 180).1 > 220, "re-added layer starts with the last frame");
    engine.forget_overlay("ov1");
}

