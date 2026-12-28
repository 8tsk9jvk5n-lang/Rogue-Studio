//! What an overlay layer costs each composed frame (ROGUE_OBS_TEST=1, `--ignored`).
use std::sync::Arc;
use std::time::{Duration, Instant};

use rogue_studio_core::media::*;
use rogue_studio_core::settings::ProfileTemplate;
use rogue_studio_engine_obs::{ObsConfig, ObsEngine};

#[test]
#[ignore = "measurement"]
fn overlay_layer_cost() {
    let tmp = tempfile::tempdir().unwrap();
    let e = ObsEngine::start(&ObsConfig::detect(tmp.path(), tmp.path().join("c")), &ProfileTemplate::Standard.settings()).unwrap();
    let cpu = || {
        let s = std::fs::read_to_string("/proc/self/stat").unwrap();
        let f: Vec<f64> = s.rsplit_once(')').unwrap().1.split_whitespace().skip(1).map(|x| x.parse().unwrap_or(0.0)).collect();
        (f[10] + f[11]) * 10.0
    };
    let load = |what: &str| {
        std::thread::sleep(Duration::from_secs(1));
        let (c, t) = (cpu(), Instant::now());
        std::thread::sleep(Duration::from_secs(5));
        eprintln!("{what}: {:.0}%", (cpu() - c) / t.elapsed().as_secs_f64() / 10.0);
    };
    let fill = ProgramItem::fitted(SourceSpec::ColorFill { rgba: 0x336699FF });
    e.set_program(&ProgramSpec { items: vec![fill.clone()] }).unwrap();
    load("colour only");
    let (w, h) = (1920usize, 1080usize);
    let mut px = vec![0u8; w * h * 4];
    for y in 40..130 {
        px[(y * w + 40) * 4..(y * w + 500) * 4].fill(200);
    }
    let part = Area { x0: 40, y0: 40, x1: 500, y1: 130 };
    let pic = OverlayPicture { width: w as u32, height: h as u32, rgba: Arc::new(px), parts: vec![part], changed: vec![part] };
    e.push_overlay_frame("o", &pic);
    e.set_program(&ProgramSpec { items: vec![fill, ProgramItem::fitted(SourceSpec::Overlay { overlay_id: "o".into() })] }).unwrap();
    load("with a mostly empty 1080p overlay");
    let t = Instant::now();
    let mut n = 0;
    let c = cpu();
    while t.elapsed() < Duration::from_secs(5) {
        e.push_overlay_frame("o", &pic);
        n += 1;
        std::thread::sleep(Duration::from_millis(33));
    }
    eprintln!("animating at {:.0} fps: {:.0}%", n as f64 / 5.0, (cpu() - c) / t.elapsed().as_secs_f64() / 10.0);
}
