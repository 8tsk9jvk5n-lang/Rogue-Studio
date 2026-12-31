//! Every kind of canvas against real libobs (ROGUE_OBS_TEST=1): it can be
//! set, drawn and recorded at exactly that size.

use std::process::Command;
use std::time::{Duration, Instant};

use rogue_studio_core::media::*;
use rogue_studio_core::settings::{ProfileTemplate, RecordingContainer};
use rogue_studio_engine_obs::{ObsConfig, ObsEngine};

#[test]
fn unusual_canvas_sizes_draw_and_record() {
    if std::env::var("ROGUE_OBS_TEST").as_deref() != Ok("1") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let config = ObsConfig::detect(tmp.path(), tmp.path().join("obs-config"));
    let engine = ObsEngine::start(&config, &ProfileTemplate::Light.settings()).unwrap();
    let program = ProgramSpec { items: vec![ProgramItem::fitted(SourceSpec::ColorFill { rgba: 0xFF0000FF })] };
    engine.set_program(&program).unwrap();
    engine.set_preview(true).unwrap();
    // canvas → output
    for ((cw, ch), (ow, oh)) in [
        ((256, 144), (256, 144)),
        ((1080, 1920), (720, 1280)),
        ((1080, 1080), (1080, 1080)),
        ((3440, 1440), (2580, 1080)),
        ((1366, 768), (852, 480)),
        ((5120, 1440), (3840, 1080)),
        ((1280, 1024), (1280, 1024)),
        ((7680, 4320), (1280, 720)),
        ((4320, 7680), (720, 1280)),
        // Another shape: stretched, which the settings warn about.
        ((1280, 720), (720, 720)),
    ] {
        let mut p = ProfileTemplate::Light.settings();
        (p.video.base_width, p.video.base_height, p.video.output_width, p.video.output_height) = (cw, ch, ow, oh);
        engine.apply_profile(&p).unwrap_or_else(|e| panic!("{cw}×{ch} → {ow}×{oh}: {e}"));
        let t0 = Instant::now();
        let after = engine.preview_frame().map(|f| f.sequence).unwrap_or(0);
        while engine.preview_frame().is_none_or(|f| f.sequence == after && after != 0) && t0.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(30));
        }
        assert!(engine.preview_frame().is_some(), "{cw}×{ch} shows a picture");
        let path = tmp.path().join(format!("{cw}x{ch}.mkv"));
        engine.start_recording(&request(&path)).unwrap_or_else(|e| panic!("{ow}×{oh} records: {e}"));
        std::thread::sleep(Duration::from_millis(1500));
        engine.stop_recording().unwrap();
        let out = Command::new("ffprobe").args(["-v", "error", "-select_streams", "v", "-show_entries", "stream=width,height", "-of", "csv=p=0"]).arg(&path).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim().trim_end_matches(','), format!("{ow},{oh}"));
        // The colour fills the new canvas, up to the last corner.
        for (name, crop) in [("first", "crop=4:4:4:4"), ("last", "crop=4:4:iw-8:ih-8")] {
            let rgb = Command::new("ffmpeg")
                .args(["-v", "error", "-ss", "0.5", "-i"])
                .arg(&path)
                .args(["-frames:v", "1", "-vf", &format!("{crop},scale=1:1"), "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
                .output()
                .unwrap()
                .stdout;
            eprintln!("{cw}×{ch} → {ow}×{oh}: {name} corner {rgb:?}");
            assert!(rgb[0] > 180 && rgb[1] < 60, "{cw}×{ch} fills {ow}×{oh}");
        }
        let sizes = engine.layer_sizes(&program);
        assert_eq!((sizes[0].width, sizes[0].height), (cw, ch), "the colour is as big as the canvas");
    }
}

fn request(path: &std::path::Path) -> RecordingRequest {
    RecordingRequest { path: path.into(), container: RecordingContainer::Mkv, video_bitrate_kbps: 4000, audio_tracks: 1, video_encoder: None }
}
