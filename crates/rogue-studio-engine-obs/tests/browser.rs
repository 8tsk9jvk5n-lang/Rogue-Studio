//! A web page in a scene, against real libobs with obs-browser
//! (ROGUE_OBS_TEST=1). Distribution packages of OBS often come without
//! obs-browser; then this is skipped. OBS's own package for Ubuntu has it:
//! unpack it and point ROGUE_OBS_LIB_DIR, ROGUE_OBS_PLUGIN_BIN,
//! ROGUE_OBS_PLUGIN_DATA and ROGUE_OBS_DATA at it.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use rogue_studio_core::media::*;
use rogue_studio_core::settings::ProfileTemplate;
use rogue_studio_engine_obs::{ObsConfig, ObsEngine};

type Rgb = (u8, u8, u8);

fn rgb_at(jpeg: &[u8], dir: &Path, x: u32, y: u32) -> Rgb {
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

#[test]
fn a_web_page_is_drawn_see_through_and_heard() {
    if std::env::var("ROGUE_OBS_TEST").as_deref() != Ok("1") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let engine = ObsEngine::start(&ObsConfig::detect(tmp.path(), tmp.path().join("obs-config")), &ProfileTemplate::Light.settings()).unwrap();
    let page = tmp.path().join("page.html");
    // The left half is red, the right half empty; it also plays a tone.
    std::fs::write(
        &page,
        "<body><div id=box style='position:absolute;left:0;top:0;width:50%;height:100%;background:#f00'></div>
         <script>const a = new AudioContext(), o = a.createOscillator(); o.frequency.value = 1000; o.connect(a.destination); o.start();</script></body>",
    )
    .unwrap();
    let web = |css: &str| {
        let mut i = ProgramItem::fitted(SourceSpec::Browser { url: format!("file://{}", page.display()), css: css.into(), width: 1280, height: 720, close_when_hidden: false });
        i.id = "page".into();
        i
    };
    if !engine.status().capabilities.browser {
        let err = engine.set_program(&ProgramSpec { items: vec![web("")] }).unwrap_err().to_string();
        assert!(err.contains("Web pages"), "{err}");
        eprintln!("skipped: this libobs has no obs-browser");
        return;
    }
    let blue = ProgramItem::fitted(SourceSpec::ColorFill { rgba: 0x0000FFFF });
    engine.set_preview(true).unwrap();
    let wait = |what: &str, ok: fn(Rgb, Rgb) -> bool| {
        let t0 = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(200));
            if let Some(f) = engine.preview_frame() {
                let (l, r) = (rgb_at(&f.jpeg, tmp.path(), 160, 180), rgb_at(&f.jpeg, tmp.path(), 480, 180));
                if ok(l, r) {
                    eprintln!("{what}: left {l:?}, right {r:?}, after {:?}", t0.elapsed());
                    return;
                }
                assert!(t0.elapsed() < Duration::from_secs(25), "{what}: left {l:?}, right {r:?}");
            }
        }
    };
    engine.set_program(&ProgramSpec { items: vec![blue.clone(), web("")] }).unwrap();
    wait("page over blue", |l, r| l.0 > 200 && l.2 < 60 && r.2 > 200 && r.0 < 60);
    let t0 = Instant::now();
    while !engine.audio_levels().iter().any(|l| l.id == "page" && l.peak_db.iter().any(|v| *v > -40.0)) {
        assert!(t0.elapsed() < Duration::from_secs(10), "no sound: {:?}", engine.audio_levels());
        std::thread::sleep(Duration::from_millis(100));
    }
    // Own CSS.
    engine.set_program(&ProgramSpec { items: vec![blue.clone(), web("#box { background: #0f0 !important; }")] }).unwrap();
    wait("own style", |l, r| l.1 > 200 && l.0 < 60 && r.2 > 200);
    // Gone again.
    engine.set_program(&ProgramSpec { items: vec![blue] }).unwrap();
    wait("removed", |l, _| l.2 > 200 && l.1 < 60);
}
