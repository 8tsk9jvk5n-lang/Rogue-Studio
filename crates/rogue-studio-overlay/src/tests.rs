use super::*;
use rogue_studio_core::overlays::{Overlay, Widget, WidgetKind};

fn overlay(widgets: Vec<Widget>) -> Overlay {
    Overlay { id: "o".into(), name: "T".into(), width: 400, height: 300, widgets, created_at: 0, updated_at: 0 }
}

fn renderer(widgets: Vec<Widget>) -> Renderer {
    Renderer::new(Fonts::bundled_only(), overlay(widgets))
}

fn shape(x: f32, y: f32, w: f32, h: f32, fill: Rgba) -> Widget {
    Widget::new("S", x, y, w, h, WidgetKind::Shape { fill, radius: 0.0, border_color: 0, border_width: 0.0 })
}

/// Pixels with any alpha inside [x0,x1)×[y0,y1).
fn inked(f: &Frame, x0: u32, y0: u32, x1: u32, y1: u32) -> usize {
    let mut n = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            if f.pixel(x, y)[3] > 0 {
                n += 1;
            }
        }
    }
    n
}

fn text_style() -> TextStyle {
    TextStyle { shadow: false, ..TextStyle::sized(24.0) }
}

#[test]
fn shapes_opacity_and_visibility() {
    let mut r = renderer(vec![shape(10.0, 10.0, 50.0, 50.0, 0xFF0000FF)]);
    let f = r.render(&LiveState::default(), 0);
    assert_eq!((f.width, f.height, f.rgba.len()), (400, 300, 400 * 300 * 4));
    assert_eq!(f.pixel(30, 30), [255, 0, 0, 255]);
    assert_eq!(f.pixel(5, 5), [0, 0, 0, 0], "transparent outside widgets");

    let mut half = shape(10.0, 10.0, 50.0, 50.0, 0x00FF00FF);
    half.opacity = 0.5;
    let mut hidden = shape(100.0, 100.0, 50.0, 50.0, 0x0000FFFF);
    hidden.visible = false;
    let mut r = renderer(vec![half, hidden]);
    let f = r.render(&LiveState::default(), 0);
    let px = f.pixel(30, 30);
    assert_eq!(px[1], 255, "straight alpha keeps full colour");
    assert!((126..=129).contains(&px[3]), "half opacity: {px:?}");
    assert_eq!(inked(&f, 100, 100, 150, 150), 0, "hidden widget not drawn");
}

#[test]
fn text_stays_inside_its_widget_and_aligns() {
    let w = |align| Widget::new("T", 50.0, 100.0, 300.0, 60.0, WidgetKind::Text { text: "Hello".into(), style: TextStyle { align, ..text_style() }, background: 0, padding: 0.0 });
    let mut left = renderer(vec![w(Align::Left)]);
    let f = left.render(&LiveState::default(), 0);
    let inside = inked(&f, 50, 100, 350, 160);
    assert!(inside > 100, "text drawn ({inside} px)");
    assert_eq!(inked(&f, 0, 0, 400, 100) + inked(&f, 0, 160, 400, 300), 0, "nothing outside the widget");
    assert!(inked(&f, 50, 100, 150, 160) > 0 && inked(&f, 250, 100, 350, 160) == 0, "left aligned");
    let f = renderer(vec![w(Align::Right)]).render(&LiveState::default(), 0);
    assert!(inked(&f, 250, 100, 350, 160) > 0 && inked(&f, 50, 100, 150, 160) == 0, "right aligned");
    let f = renderer(vec![w(Align::Center)]).render(&LiveState::default(), 0);
    let (l, r) = (inked(&f, 50, 100, 200, 160), inked(&f, 200, 100, 350, 160));
    assert!(l > 0 && r > 0 && (l as i64 - r as i64).abs() < (l.max(r) / 3) as i64, "centred: {l} vs {r}");
}

#[test]
fn long_text_wraps_and_is_clipped() {
    let long = "word ".repeat(200);
    let w = Widget::new("T", 0.0, 0.0, 200.0, 80.0, WidgetKind::Text { text: long, style: text_style(), background: 0, padding: 0.0 });
    let f = renderer(vec![w]).render(&LiveState::default(), 0);
    assert!(inked(&f, 0, 0, 200, 80) > 0);
    assert_eq!(inked(&f, 200, 0, 400, 300) + inked(&f, 0, 80, 200, 300), 0);
}

fn chat(id: &str, user: &str, text: &str, at: i64) -> ChatLine {
    ChatLine { id: id.into(), platform: "twitch".into(), user: user.into(), text: text.into(), at_ms: at }
}

fn chat_box(hide_after_secs: u32, hide_commands: bool) -> Widget {
    Widget::new("Chat", 0.0, 0.0, 400.0, 300.0, WidgetKind::ChatBox { style: text_style(), max_lines: 10, hide_after_secs, show_platform: true, hide_commands, background: 0, padding: 0.0 })
}

#[test]
fn chat_box_newest_at_bottom_hiding_and_commands() {
    let mut live = LiveState::default();
    let mut r = renderer(vec![chat_box(0, true)]);
    assert_eq!(inked(&r.render(&live, 0), 0, 0, 400, 300), 0, "empty chat draws nothing");
    live.push_chat(chat("1", "Ana", "hello", 0));
    let f = r.render(&live, 0);
    assert!(inked(&f, 0, 250, 400, 300) > 0 && inked(&f, 0, 0, 400, 200) == 0, "one line sits at the bottom");
    live.push_chat(chat("2", "Bo", "!discord", 0));
    let f2 = r.render(&live, 0);
    assert_eq!(f.rgba, f2.rgba, "commands hidden");
    for i in 0..60 {
        live.push_chat(chat(&format!("m{i}"), "Cy", "a line", 0));
    }
    assert_eq!(live.chat.len(), MAX_CHAT);
    assert!(inked(&r.render(&live, 0), 0, 0, 400, 60) > 0, "full box reaches the top");
    assert!(live.remove_chat("m59"));

    let mut r = renderer(vec![chat_box(10, false)]);
    let live = LiveState { chat: [chat("1", "Ana", "hi", 0)].into(), ..Default::default() };
    assert!(inked(&r.render(&live, 5_000), 0, 0, 400, 300) > 0);
    assert_eq!(r.next_wake(&live, 5_000), Some(10_000 - FADE_MS), "wakes when the fade starts");
    assert_eq!(r.next_wake(&live, 9_800), Some(9_800 + FRAME_MS), "animates during the fade");
    assert_eq!(inked(&r.render(&live, 10_000), 0, 0, 400, 300), 0, "gone after 10 s");
    assert_eq!(r.next_wake(&live, 10_000), None);
}

fn alerts(duration: u32, kinds: Vec<ActivityKind>) -> Widget {
    Widget::new(
        "Alerts",
        0.0,
        100.0,
        400.0,
        100.0,
        WidgetKind::Alerts { style: text_style(), background: 0x7C3AEDFF, duration_secs: duration, kinds, templates: Default::default(), image_path: String::new() },
    )
}

#[test]
fn alerts_queue_animate_and_filter() {
    let live = LiveState::default();
    let mut r = renderer(vec![alerts(5, vec![ActivityKind::Follow, ActivityKind::Cheer])]);
    assert!(!r.push_activity(&test_activity(ActivityKind::Raid, 0)), "kind not chosen");
    assert_eq!(r.next_wake(&live, 0), None);
    assert!(r.push_activity(&test_activity(ActivityKind::Follow, 0)));
    assert!(r.push_activity(&test_activity(ActivityKind::Cheer, 0)));
    assert_eq!(r.next_wake(&live, 1_000), Some(1_000 + FRAME_MS), "first alert starts fading in");
    let start = r.render(&live, 1_000);
    assert_eq!(inked(&start, 0, 0, 400, 300), 0, "fully transparent on its first frame");
    let mid = r.render(&live, 3_000);
    assert_eq!(mid.pixel(200, 110)[..3], [0x7C, 0x3A, 0xED], "background at full strength mid-alert");
    assert_eq!(r.next_wake(&live, 3_000), Some(1_000 + 5_000 - FADE_MS), "sleeps until the fade-out");
    let mid2 = r.render(&live, 3_500);
    assert_eq!(mid.rgba, mid2.rgba, "still between fades");
    // First alert ends at 6000; the second starts then.
    r.render(&live, 6_000);
    let next = r.render(&live, 6_000 + FADE_MS);
    assert_eq!(next.pixel(200, 110)[3], 255, "second alert showing");
    assert_ne!(next.rgba, mid.rgba, "different text");
    r.render(&live, 11_400);
    assert_eq!(r.next_wake(&live, 11_400), None, "queue empty");
    r.push_activity(&test_activity(ActivityKind::Follow, 0));
    r.clear_alerts();
    assert_eq!(r.next_wake(&live, 12_000), None);
}

#[test]
fn alert_text_uses_templates() {
    let a = test_activity(ActivityKind::Cheer, 0);
    assert_eq!(a.render(ActivityKind::Cheer.default_template()), "Test viewer cheered 100 bits");
    let mut w = alerts(5, vec![ActivityKind::Cheer]);
    let plain = {
        let mut r = renderer(vec![w.clone()]);
        r.push_activity(&a);
        r.render(&LiveState::default(), 0);
        r.render(&LiveState::default(), 2_000)
    };
    if let WidgetKind::Alerts { templates, .. } = &mut w.kind {
        templates.insert(ActivityKind::Cheer, "Thanks {user}!".into());
    }
    let mut r = renderer(vec![w]);
    r.push_activity(&a);
    r.render(&LiveState::default(), 0);
    assert_ne!(r.render(&LiveState::default(), 2_000).rgba, plain.rgba);
}

#[test]
fn countdown_ticks_once_a_second() {
    let w = Widget::new("C", 0.0, 0.0, 400.0, 100.0, WidgetKind::Countdown { target_ms: 10_000, label: "Starts in".into(), done_text: "Live!".into(), style: text_style(), background: 0 });
    let mut r = renderer(vec![w]);
    let live = LiveState::default();
    assert_eq!(countdown_text(1_500), "00:02");
    assert_eq!(countdown_text(3_600_000), "1:00:00");
    assert_eq!(r.next_wake(&live, 8_500), Some(9_000));
    assert_eq!(r.next_wake(&live, 9_000), Some(10_000));
    let a = r.render(&live, 8_500);
    let b = r.render(&live, 8_999);
    let c = r.render(&live, 9_000);
    assert_eq!(a.rgba, b.rgba);
    assert_ne!(b.rgba, c.rgba);
    assert!(inked(&r.render(&live, 10_000), 0, 0, 400, 100) > 0, "done text shown");
    assert_eq!(r.next_wake(&live, 10_000), None);
}

#[test]
fn goal_bar_fills_to_progress() {
    let w = Widget::new("G", 0.0, 0.0, 400.0, 80.0, WidgetKind::Goal { title: String::new(), current: 50.0, target: 100.0, style: text_style(), bar_color: 0x00FF00FF, track_color: 0x333333FF });
    let f = renderer(vec![w]).render(&LiveState::default(), 0);
    assert_eq!(f.pixel(150, 70)[..3], [0, 255, 0], "filled part at 37%");
    assert_eq!(f.pixel(250, 70)[..3], [0x33, 0x33, 0x33], "track at 62%");
}

#[test]
fn widgets_without_real_data_draw_nothing() {
    let style = text_style();
    let ws = vec![
        Widget::new("V", 0.0, 0.0, 400.0, 50.0, WidgetKind::ViewerCount { label: "Viewers".into(), platform: String::new(), style: style.clone(), background: 0x000000FF }),
        Widget::new("L", 0.0, 50.0, 400.0, 50.0, WidgetKind::Leaderboard { title: "Top".into(), count: 3, style: style.clone(), background: 0x000000FF }),
        Widget::new("N", 0.0, 100.0, 400.0, 50.0, WidgetKind::NowPlaying { file_path: "/nonexistent/song.txt".into(), prefix: "♪".into(), style: style.clone(), background: 0x000000FF }),
        Widget::new("R", 0.0, 150.0, 400.0, 50.0, WidgetKind::RecentEvents { style: style.clone(), background: 0x000000FF, max_items: 3, kinds: ActivityKind::ALL.to_vec() }),
        Widget::new("I", 0.0, 200.0, 400.0, 50.0, WidgetKind::Image { path: "/nonexistent/a.png".into(), fit: ImageFit::Contain }),
        Widget::new("X", 0.0, 250.0, 400.0, 50.0, WidgetKind::Custom { html: "<b>hi</b>".into(), css: String::new(), js: String::new() }),
    ];
    let mut r = renderer(ws);
    let f = r.render(&LiveState::default(), 0);
    assert_eq!(inked(&f, 0, 0, 400, 300), 0);

    let mut live = LiveState::default();
    live.viewers.insert("twitch".into(), 1200);
    live.viewers.insert("youtube".into(), 34);
    live.leaderboard = vec![("Ana".into(), 1500)];
    live.push_event(test_activity(ActivityKind::Follow, 0));
    let f = r.render(&live, 0);
    for band in [0, 1, 3] {
        assert!(inked(&f, 0, band * 50, 400, band * 50 + 50) > 0, "band {band} shows live data");
    }
    assert_eq!(inked(&f, 0, 100, 400, 150), 0, "missing song file still shows nothing");
}

#[test]
fn viewer_count_per_platform_and_sum() {
    let w = |platform: &str| Widget::new("V", 0.0, 0.0, 400.0, 60.0, WidgetKind::ViewerCount { label: String::new(), platform: platform.into(), style: text_style(), background: 0 });
    let mut live = LiveState::default();
    live.viewers.insert("twitch".into(), 1200);
    live.viewers.insert("youtube".into(), 34);
    let sum = renderer(vec![w("")]).render(&live, 0);
    let tw = renderer(vec![w("twitch")]).render(&live, 0);
    let kick = renderer(vec![w("kick")]).render(&live, 0);
    assert_ne!(sum.rgba, tw.rgba);
    assert_eq!(inked(&kick, 0, 0, 400, 300), 0, "no count from Kick: nothing shown");
    assert_eq!(group_number(1234567), "1,234,567");
    assert_eq!(group_number(12), "12");
}

#[test]
fn now_playing_and_images_follow_their_files() {
    let dir = std::env::temp_dir().join(format!("rs-ov-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let song = dir.join("song.txt");
    std::fs::write(&song, "\u{feff}\n  Artist – Track  \nignored").unwrap();
    assert_eq!(read_song(song.to_str().unwrap()), "Artist – Track");
    let img = dir.join("red.png");
    image::RgbaImage::from_pixel(4, 2, image::Rgba([255, 0, 0, 255])).save(&img).unwrap();

    let ws = vec![
        Widget::new("N", 0.0, 0.0, 400.0, 50.0, WidgetKind::NowPlaying { file_path: song.to_string_lossy().into(), prefix: String::new(), style: text_style(), background: 0 }),
        Widget::new("I", 0.0, 100.0, 200.0, 200.0, WidgetKind::Image { path: img.to_string_lossy().into(), fit: ImageFit::Contain }),
    ];
    let mut r = renderer(ws);
    let live = LiveState::default();
    let f = r.render(&live, 0);
    assert!(inked(&f, 0, 0, 400, 50) > 0);
    // 4×2 image contained in 200×200 → 200×100, centred vertically.
    assert_eq!(f.pixel(100, 200), [255, 0, 0, 255]);
    assert_eq!(f.pixel(100, 120)[3], 0, "letterboxed");
    assert_eq!(r.next_wake(&live, 0), Some(1_000), "files are polled");

    std::fs::write(&song, "").unwrap();
    // Some filesystems keep a coarse modification time; force a change.
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options().write(true).open(&song).unwrap().set_modified(later).unwrap();
    let f = r.render(&live, 1_000);
    assert_eq!(inked(&f, 0, 0, 400, 50), 0, "empty song file: nothing shown");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn png_round_trip_keeps_alpha() {
    let mut half = shape(0.0, 0.0, 10.0, 10.0, 0xFF000080);
    half.opacity = 1.0;
    let f = renderer(vec![half]).render(&LiveState::default(), 0);
    let png = f.png();
    let back = image::load_from_memory(&png).unwrap().to_rgba8();
    assert_eq!(back.dimensions(), (400, 300));
    assert_eq!(back.get_pixel(5, 5).0, f.pixel(5, 5));
    assert_eq!(back.get_pixel(50, 50).0[3], 0);
}

#[test]
fn text_shows_variables() {
    let mut vars = std::collections::BTreeMap::new();
    vars.insert("deaths".to_string(), "7".to_string());
    assert_eq!(fill_vars("Deaths: {var.Deaths}", &vars), "Deaths: 7");
    assert_eq!(fill_vars("{var.wins} wins", &vars), "0 wins");
    assert_eq!(fill_vars("{var.} {var.a b} {var.x", &vars), "{var.} {var.a b} {var.x");
    // The frame changes when the variable does.
    let w = Widget::new("T", 0.0, 0.0, 300.0, 80.0, WidgetKind::Text { text: "Deaths: {var.deaths}".into(), style: text_style(), background: 0, padding: 0.0 });
    let mut r = renderer(vec![w]);
    let mut live = LiveState { vars: vars.clone(), ..Default::default() };
    let a = r.render(&live, 0).rgba;
    live.vars.insert("deaths".into(), "8".into());
    let b = r.render(&live, 0).rgba;
    assert_ne!(a, b);
}

// ------------------------------------------------------- integrations (M10)

fn heart_widget(high_bpm: u32) -> Widget {
    let style = TextStyle { shadow: false, ..TextStyle::sized(40.0) };
    Widget::new("HR", 0.0, 0.0, 300.0, 80.0, WidgetKind::HeartRate { label: String::new(), show_unit: true, beat: true, heart_color: 0xFF0000FF, high_bpm, high_color: 0x00FF00FF, style, background: 0 })
}

#[test]
fn heart_rate_draws_only_with_a_reading_and_beats() {
    let mut r = renderer(vec![heart_widget(140)]);
    let mut live = LiveState::default();
    assert_eq!(inked(&r.render(&live, 0), 0, 0, 400, 300), 0, "nothing invented without a reading");
    assert_eq!(r.next_wake(&live, 0), None);

    live.heart_rate = Some(60); // one beat a second: large for 300 ms
    let big = r.render(&live, 0);
    let small = r.render(&live, 500);
    // The heart's centre: 12 px in, half its width.
    assert_eq!(big.pixel(31, 40), [255, 0, 0, 255]);
    let area = |f: &Frame| inked(f, 0, 0, 52, 80);
    assert!(area(&big) > area(&small) && area(&small) > 300, "{} {}", area(&big), area(&small));
    assert!(inked(&big, 60, 0, 300, 80) > 200, "the number is drawn");
    assert_eq!(r.next_wake(&live, 0), Some(300));
    assert_eq!(r.next_wake(&live, 500), Some(1000));

    live.heart_rate = Some(150);
    assert_eq!(r.render(&live, 0).pixel(31, 40), [0, 255, 0, 255], "high colour from 140");
}

#[test]
fn live_values_in_text() {
    let mut live = LiveState::default();
    live.vars.insert("deaths".into(), "3".into());
    assert_eq!(fill_text("{heartRate} / {charityRaised} of {charityGoal} / {var.deaths}", &live), "– / – of – / 3");
    live.heart_rate = Some(88);
    live.charity = Some(("$120.00".into(), "$500.00".into()));
    assert_eq!(fill_text("{heartRate} / {charityRaised} of {charityGoal} {other}", &live), "88 / $120.00 of $500.00 {other}");
}

#[test]
fn a_workflow_alert_goes_to_one_widget() {
    let alerts = |x: f32| Widget::new("A", x, 0.0, 150.0, 80.0, WidgetKind::Alerts { style: text_style(), background: 0x0000FFFF, duration_secs: 5, kinds: vec![ActivityKind::Follow], templates: Default::default(), image_path: String::new() });
    let (a, b) = (alerts(0.0), alerts(200.0));
    let id = b.id.clone();
    let mut r = renderer(vec![a, b]);
    let custom = Activity { kind: ActivityKind::Custom, platform: String::new(), user: String::new(), amount: String::new(), message: "Breathe!".into(), at_ms: 0 };
    assert!(!r.push_activity(&custom), "no widget subscribes to it");
    assert!(!r.push_to("missing", custom.clone()));
    assert!(r.push_to(&id, custom));
    r.render(&LiveState::default(), 0);
    let f = r.render(&LiveState::default(), 2_000);
    assert_eq!(inked(&f, 0, 0, 160, 100), 0);
    assert!(inked(&f, 200, 0, 350, 100) > 5_000);
}

/// Every widget at once, some overlapping and some hanging off the canvas.
fn busy() -> Vec<Widget> {
    let style = TextStyle { outline: 0x000000FF, ..TextStyle::sized(20.0) };
    let bg = 0x112233AA;
    let all = ActivityKind::ALL.to_vec();
    vec![
        shape(0.0, 0.0, 300.0, 200.0, 0x33669980),
        Widget::new("t", -7.5, 4.3, 220.0, 40.0, WidgetKind::Text { text: "deaths {var.deaths} · {heartRate}".into(), style: style.clone(), background: bg, padding: 6.0 }),
        Widget::new("c", 30.5, 90.5, 200.0, 190.0, WidgetKind::ChatBox { style: style.clone(), max_lines: 6, hide_after_secs: 4, show_platform: true, hide_commands: true, background: bg, padding: 8.0 }),
        Widget::new("a", 120.0, 60.0, 270.0, 90.0, WidgetKind::Alerts { style: style.clone(), background: 0x8B3DFFC0, duration_secs: 2, kinds: all.clone(), templates: Default::default(), image_path: String::new() }),
        Widget::new("h", 300.0, 220.0, 60.0, 90.0, WidgetKind::HeartRate { label: String::new(), show_unit: false, beat: true, heart_color: 0xF43F5EFF, high_bpm: 140, high_color: 0xFFFF00FF, style: style.clone(), background: bg }),
        Widget::new("e", 240.0, 150.0, 150.0, 120.0, WidgetKind::RecentEvents { style: style.clone(), background: bg, max_items: 3, kinds: all }),
        Widget::new("d", 10.0, 250.0, 200.0, 40.0, WidgetKind::Countdown { target_ms: 9_000, label: "in".into(), done_text: "go".into(), style: style.clone(), background: bg }),
        Widget::new("v", 200.0, 5.0, 150.0, 40.0, WidgetKind::ViewerCount { label: "viewers".into(), platform: String::new(), style: style.clone(), background: bg }),
        Widget::new("g", 220.0, 100.0, 170.0, 20.0, WidgetKind::Goal { title: "Subs".into(), current: 3.0, target: 10.0, style, bar_color: 0x22C55EFF, track_color: 0xFFFFFF40 }),
    ]
}

/// Redrawing only what changed must give the picture a full redraw gives.
#[test]
fn partial_redraw_equals_full_redraw() {
    let mut live = LiveState::default();
    let mut r = renderer(busy());
    let (mut partial, mut skipped) = (0, 0);
    for step in 0..160i64 {
        let now = step * 70;
        match step % 23 {
            3 => live.push_chat(ChatLine { id: format!("m{step}"), platform: "twitch".into(), user: format!("User{step}"), text: "a message that is long enough to wrap".into(), at_ms: now }),
            7 => live.heart_rate = [Some(75), Some(150), None][(step / 23 % 3) as usize],
            11 => {
                let a = test_activity(ActivityKind::ALL[(step / 23) as usize], now);
                r.push_activity(&a);
                live.push_event(a);
            }
            15 => drop(live.vars.insert("deaths".into(), step.to_string())),
            19 => drop(live.viewers.insert("kick".into(), step as u64)),
            _ => {}
        }
        let change = r.update(&live, now);
        let Some(c) = change else {
            skipped += 1;
            continue;
        };
        for (i, a) in c.areas.iter().enumerate() {
            assert!(a.x1 <= 400 && a.y1 <= 300 && c.areas[i + 1..].iter().all(|b| !a.touches(b)), "areas don't overlap: {:?}", c.areas);
        }
        partial += (c.areas != [Area { x0: 0, y0: 0, x1: 400, y1: 300 }]) as u32;
        let old = r.canvas.take().unwrap();
        let full = r.render(&live, now);
        // Compared as seen (colour × alpha): a rounded corner cut at the edge
        // of an area may round one step differently.
        let seen = |p: &[u8]| [p[0], p[1], p[2], 255].map(|c| (c as i32 * p[3] as i32 + 127) / 255);
        for (i, (a, b)) in old.as_chunks::<4>().0.iter().zip(full.rgba.as_chunks::<4>().0).enumerate() {
            let same = seen(a).iter().zip(seen(b)).all(|(a, b)| (a - b).abs() <= 2);
            assert!(same, "step {step}: pixel ({}, {}) {a:?} vs {b:?}, areas {:?}", i % 400, i / 400, c.areas);
        }
    }
    assert!(partial > 60 && skipped > 20, "{partial} partial, {skipped} skipped");
}

#[test]
fn a_heartbeat_redraws_only_its_box() {
    let mut r = renderer(vec![
        shape(0.0, 0.0, 400.0, 300.0, 0x336699FF),
        Widget::new("h", 20.0, 20.0, 160.0, 50.0, WidgetKind::HeartRate { label: String::new(), show_unit: false, beat: true, heart_color: 0xF43F5EFF, high_bpm: 0, high_color: 0, style: text_style(), background: 0 }),
    ]);
    let live = LiveState { heart_rate: Some(60), ..Default::default() };
    r.render(&live, 0);
    assert!(r.update(&live, 100).is_none(), "same phase of the beat");
    let c = r.update(&live, 400).expect("the heart shrinks");
    assert_eq!(c.areas, [Area { x0: 20, y0: 20, x1: 180, y1: 70 }]);
    // One part as a PNG has that part's size and pixels.
    let png = image::load_from_memory(&c.frame.png_of(c.areas[0])).unwrap().to_rgba8();
    assert_eq!(png.dimensions(), (160, 50));
    assert_eq!(png.get_pixel(150, 45).0, c.frame.pixel(170, 65));
}

/// Cost of the usual changes on a 1080p overlay (`cargo test --release … -- --ignored --nocapture`).
#[test]
#[ignore = "measurement"]
fn measure_common_changes() {
    let mut o = overlay(busy());
    (o.width, o.height) = (1920, 1080);
    let mut r = Renderer::new(Fonts::bundled_only(), o);
    let mut live = LiveState { heart_rate: Some(120), ..Default::default() };
    r.render(&live, 0);
    let mut time = |what: &str, f: &mut dyn FnMut(&mut Renderer, &mut LiveState, i64)| {
        let t = std::time::Instant::now();
        for n in 0..200 {
            f(&mut r, &mut live, n);
        }
        eprintln!("{what}: {:.3} ms", t.elapsed().as_secs_f64() * 5.0);
    };
    time("nothing changed", &mut |r, l, _| drop(r.update(l, 0)));
    time("heartbeat", &mut |r, l, n| drop(r.update(l, 9_000 + n * 250)));
    time("chat message", &mut |r, l, n| {
        l.push_chat(ChatLine { id: n.to_string(), platform: "twitch".into(), user: "Someone".into(), text: "hello there everyone".into(), at_ms: 59_000 });
        drop(r.update(l, 59_000));
    });
    time("everything", &mut |r, l, _| {
        r.canvas = None;
        drop(r.update(l, 59_000))
    });
}

#[test]
fn parts_join_when_they_touch() {
    let area = |x0, x1| Area { x0, y0: 0, x1, y1: 4 };
    let mut list = Vec::new();
    for a in [area(0, 4), area(8, 12), area(20, 24), area(3, 9)] {
        add_area(&mut list, a);
    }
    assert_eq!(list, [area(20, 24), area(0, 12)]);
    // Together they hold everything that isn't transparent.
    let mut r = renderer(busy());
    let live = LiveState { heart_rate: Some(80), ..Default::default() };
    let c = r.update(&live, 0).unwrap();
    for y in 0..300 {
        for x in 0..400 {
            let dot = Area { x0: x, y0: y, x1: x + 1, y1: y + 1 };
            assert!(c.frame.pixel(x, y)[3] == 0 || c.parts.iter().any(|p| p.touches(&dot)), "({x}, {y}) is outside every part");
        }
    }
}
