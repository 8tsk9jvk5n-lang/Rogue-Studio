//! Renders a sample overlay to a PNG: `cargo run -p rogue-studio-overlay --example sample -- out.png`
use rogue_studio_core::overlays::*;
use rogue_studio_overlay::*;

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "sample.png".into());
    let mut widgets = vec![Widget::new("Backdrop", 0.0, 0.0, 1280.0, 720.0, WidgetKind::Shape { fill: 0x1E293BFF, radius: 0.0, border_color: 0, border_width: 0.0 })];
    let style = TextStyle::sized(22.0);
    widgets.push(Widget::new("Chat", 860.0, 240.0, 400.0, 460.0, WidgetKind::ChatBox { style: style.clone(), max_lines: 10, hide_after_secs: 0, show_platform: true, hide_commands: false, background: 0x0E0F1299, padding: 14.0 }));
    widgets.push(Widget::new("Alerts", 320.0, 40.0, 640.0, 120.0, WidgetKind::Alerts { style: TextStyle { size: 40.0, bold: true, align: Align::Center, ..Default::default() }, background: 0x7C3AEDE6, duration_secs: 6, kinds: ActivityKind::ALL.to_vec(), templates: Default::default(), image_path: String::new() }));
    widgets.push(Widget::new("Goal", 40.0, 620.0, 500.0, 60.0, WidgetKind::Goal { title: "Sub goal".into(), current: 37.0, target: 50.0, style: style.clone(), bar_color: 0xA78BFAFF, track_color: 0xFFFFFF33 }));
    widgets.push(Widget::new("Viewers", 40.0, 40.0, 220.0, 50.0, WidgetKind::ViewerCount { label: "Viewers".into(), platform: String::new(), style: style.clone(), background: 0x00000080 }));
    widgets.push(Widget::new("Countdown", 40.0, 110.0, 220.0, 50.0, WidgetKind::Countdown { target_ms: 125_000, label: "Break".into(), done_text: "Back!".into(), style: style.clone(), background: 0x00000080 }));
    widgets.push(Widget::new("Top", 40.0, 300.0, 300.0, 170.0, WidgetKind::Leaderboard { title: "Top chatters".into(), count: 3, style: TextStyle { size: 20.0, ..style.clone() }, background: 0x00000080 }));
    let o = Overlay { id: "s".into(), name: "Sample".into(), width: 1280, height: 720, widgets, created_at: 0, updated_at: 0 };
    let mut r = Renderer::new(Fonts::with_system_fonts(), o);
    let mut live = LiveState::default();
    for (i, (p, u, t)) in [("twitch", "Ana", "hello everyone 👋"), ("youtube", "Yuki", "first time here, love the overlay"), ("kick", "Kai", "!discord"), ("facebook", "Fran", "GG that was close")].iter().enumerate() {
        live.push_chat(ChatLine { id: i.to_string(), platform: p.to_string(), user: u.to_string(), text: t.to_string(), at_ms: 0 });
    }
    live.viewers.insert("twitch".into(), 1234);
    live.viewers.insert("youtube".into(), 56);
    live.leaderboard = vec![("Ana".into(), 15400), ("Yuki".into(), 9800), ("Kai".into(), 1200)];
    r.push_activity(&test_activity(ActivityKind::Cheer, 0));
    r.render(&live, 0);
    let f = r.render(&live, 2_000);
    std::fs::write(&out, f.png()).unwrap();
}
