//! Draws overlays into RGBA frames.
//!
//! One renderer per overlay. The desktop app gives it the overlay layout,
//! the live state (chat, events, viewer counts, leaderboard) and the clock;
//! it returns frames with straight (non-premultiplied) alpha, ready for the
//! engine and for browser sources. Only the parts that changed are redrawn: a
//! beating heart on a 1080p overlay costs its own small box, not the canvas.
//! Nothing here invents data: a widget with
//! nothing real to show (no viewer count, no song) draws nothing.

// Drawing helpers take a rectangle, colour and opacity as plain numbers.
#![allow(clippy::too_many_arguments)]

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, Style, SwashCache, Weight};
pub use rogue_studio_core::media::{Area, add_area};
use rogue_studio_core::overlays::{Activity, ActivityKind, Align, ImageFit, Overlay, Rgba, TextStyle, Widget, WidgetKind};
use tiny_skia::{FillRule, Mask, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Stroke, Transform};

/// Alerts fade and slide in and out over this long.
pub const FADE_MS: i64 = 350;
const FRAME_MS: i64 = 33;
const MARGIN: u32 = 3;
const FILE_POLL_MS: i64 = 1_000;
pub const MAX_CHAT: usize = 50;
pub const MAX_EVENTS: usize = 25;
const MAX_ALERT_QUEUE: usize = 50;
const MAX_IMAGE_SIDE: u32 = 8_192;

static INTER: [&[u8]; 4] = [
    include_bytes!("../fonts/Inter-Regular.otf"),
    include_bytes!("../fonts/Inter-Bold.otf"),
    include_bytes!("../fonts/Inter-Italic.otf"),
    include_bytes!("../fonts/Inter-BoldItalic.otf"),
];
pub const DEFAULT_FONT: &str = "Inter";

/// Shared font database. Building it scans system fonts, so make one.
pub struct Fonts {
    inner: Mutex<(FontSystem, SwashCache)>,
}

impl Fonts {
    /// Bundled Inter plus every installed font (for emoji and other scripts).
    pub fn with_system_fonts() -> Arc<Self> {
        let sources = INTER.iter().map(|b| cosmic_text::fontdb::Source::Binary(Arc::new(b.to_vec())));
        Arc::new(Fonts { inner: Mutex::new((FontSystem::new_with_fonts(sources), SwashCache::new())) })
    }

    /// Bundled Inter only: identical output on every machine (tests).
    pub fn bundled_only() -> Arc<Self> {
        let mut db = cosmic_text::fontdb::Database::new();
        for b in INTER {
            db.load_font_data(b.to_vec());
        }
        db.set_sans_serif_family(DEFAULT_FONT);
        let fs = FontSystem::new_with_locale_and_db("en-US".into(), db);
        Arc::new(Fonts { inner: Mutex::new((fs, SwashCache::new())) })
    }

    /// Installed font family names, sorted, for the font picker.
    pub fn families(&self) -> Vec<String> {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut names: Vec<String> = g.0.db().faces().filter_map(|f| f.families.first().map(|(n, _)| n.clone())).collect();
        names.sort_by_key(|n| n.to_lowercase());
        names.dedup();
        names
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatLine {
    pub id: String,
    pub platform: String,
    pub user: String,
    pub text: String,
    pub at_ms: i64,
}

/// Everything live that widgets can show. Owned by the app, shared by all
/// overlays.
#[derive(Debug, Clone, Default)]
pub struct LiveState {
    pub chat: VecDeque<ChatLine>,
    /// Newest last.
    pub events: VecDeque<Activity>,
    /// Viewer count per platform, only for platforms that reported one.
    pub viewers: std::collections::BTreeMap<String, u64>,
    /// (name, points), highest first.
    pub leaderboard: Vec<(String, i64)>,
    /// Automation variables (lower-case names), shown with `{var.NAME}`.
    pub vars: std::collections::BTreeMap<String, String>,
    /// Latest heart rate, only while readings arrive.
    pub heart_rate: Option<u32>,
    /// Charity totals as shown by `{charityRaised}` and `{charityGoal}`.
    pub charity: Option<(String, String)>,
}

/// Fills `{var.NAME}`, `{heartRate}`, `{charityRaised}` and `{charityGoal}`.
/// Values that aren't available right now show as "–".
pub fn fill_text(text: &str, live: &LiveState) -> String {
    let text = fill_vars(text, &live.vars);
    if !text.contains('{') {
        return text;
    }
    let or_dash = |v: Option<&str>| v.unwrap_or("–").to_string();
    text.replace("{heartRate}", &live.heart_rate.map_or("–".into(), |h| h.to_string()))
        .replace("{charityRaised}", &or_dash(live.charity.as_ref().map(|c| c.0.as_str())))
        .replace("{charityGoal}", &or_dash(live.charity.as_ref().map(|c| c.1.as_str())))
}

/// Replaces `{var.NAME}` with the variable's value ("0" when unset, so a
/// counter shows 0 before its first change).
pub fn fill_vars(text: &str, vars: &std::collections::BTreeMap<String, String>) -> String {
    if !text.contains("{var.") {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{var.") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 5..];
        match after.find('}') {
            Some(end) if after[..end].chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && end > 0 => {
                let name = after[..end].to_ascii_lowercase();
                out.push_str(vars.get(&name).map(String::as_str).unwrap_or("0"));
                rest = &after[end + 1..];
            }
            _ => {
                out.push_str("{var.");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

impl LiveState {
    pub fn push_chat(&mut self, line: ChatLine) {
        self.chat.push_back(line);
        while self.chat.len() > MAX_CHAT {
            self.chat.pop_front();
        }
    }
    pub fn remove_chat(&mut self, id: &str) -> bool {
        let before = self.chat.len();
        self.chat.retain(|l| l.id != id);
        before != self.chat.len()
    }
    pub fn push_event(&mut self, a: Activity) {
        self.events.push_back(a);
        while self.events.len() > MAX_EVENTS {
            self.events.pop_front();
        }
    }
}

#[derive(Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Straight-alpha RGBA, row-major, no padding. Shared, not copied.
    pub rgba: Arc<Vec<u8>>,
}

/// A new picture and where it differs from the one before.
pub struct Change {
    pub frame: Frame,
    pub areas: Vec<Area>,
    /// The only places that can hold anything: one per group of widgets.
    pub parts: Vec<Area>,
}

impl Frame {
    /// PNG for browser sources (fast compression; frames are mostly empty).
    pub fn png(&self) -> Vec<u8> {
        self.png_of(Area { x0: 0, y0: 0, x1: self.width, y1: self.height })
    }

    /// PNG of one part of the picture.
    pub fn png_of(&self, a: Area) -> Vec<u8> {
        use image::ImageEncoder;
        use image::codecs::png::{CompressionType, FilterType, PngEncoder};
        let mut out = Vec::new();
        let enc = PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub);
        let stride = self.width as usize * 4;
        let cut: Vec<u8>;
        let pixels = if (a.width(), a.height()) == (self.width, self.height) {
            self.rgba.as_slice()
        } else {
            cut = (a.y0..a.y1).flat_map(|y| &self.rgba[y as usize * stride + a.x0 as usize * 4..y as usize * stride + a.x1 as usize * 4]).copied().collect();
            &cut
        };
        let _ = enc.write_image(pixels, a.width(), a.height(), image::ExtendedColorType::Rgba8);
        out
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2], self.rgba[i + 3]]
    }
}

struct AlertPlayer {
    queue: VecDeque<Activity>,
    current: Option<(Activity, i64)>,
}

struct CachedImage {
    modified: Option<SystemTime>,
    checked_ms: Option<i64>,
    pixmap: Option<Pixmap>,
    /// Counts loads, so a changed file is noticed.
    version: u64,
}

struct CachedText {
    modified: Option<SystemTime>,
    checked_ms: Option<i64>,
    text: String,
}

pub struct Renderer {
    fonts: Arc<Fonts>,
    overlay: Overlay,
    alerts: HashMap<String, AlertPlayer>,
    images: HashMap<String, CachedImage>,
    files: HashMap<String, CachedText>,
    /// The last picture, and what each widget showed in it.
    canvas: Option<Arc<Vec<u8>>>,
    shown: Vec<Shown>,
}

/// What a widget looked like when it was last drawn.
#[derive(Clone, Copy, PartialEq)]
struct Shown {
    /// Hash of everything that decides its picture, besides the layout.
    content: u64,
    area: Option<Area>,
}

pub fn platform_color(p: &str) -> Rgba {
    match p {
        "twitch" => 0x9146FFFF,
        "youtube" => 0xFF3355FF,
        "kick" => 0x53FC18FF,
        "facebook" => 0x3B8BF5FF,
        "crowdControl" => 0xFFD400FF,
        "streamlabs" => 0x80F5D2FF,
        "streamElements" => 0x4B69FFFF,
        "tiltify" => 0x1A9CB7FF,
        "donorDrive" => 0x4DB8FFFF,
        _ => 0xA1A1AAFF,
    }
}

/// A stable, readable colour for a chatter's name.
pub fn name_color(user: &str) -> Rgba {
    const PALETTE: [Rgba; 10] = [0xF472B6FF, 0xFB923CFF, 0xFACC15FF, 0x4ADE80FF, 0x2DD4BFFF, 0x38BDF8FF, 0x818CF8FF, 0xC084FCFF, 0xF87171FF, 0xA3E635FF];
    let h = user.to_lowercase().bytes().fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32);
    PALETTE[(h % PALETTE.len() as u32) as usize]
}

pub fn group_number(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn fmt_amount(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 && v.abs() < 1e15 { group_number(v.round() as u64) } else { format!("{v:.2}") }
}

pub fn countdown_text(remaining_ms: i64) -> String {
    let s = (remaining_ms.max(0) + 999) / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) }
}

fn rgba_parts(c: Rgba) -> (u8, u8, u8, u8) {
    ((c >> 24) as u8, (c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn ct_color(c: Rgba) -> Color {
    let (r, g, b, a) = rgba_parts(c);
    Color::rgba(r, g, b, a)
}

fn paint(c: Rgba, opacity: f32) -> Paint<'static> {
    let (r, g, b, a) = rgba_parts(c);
    let mut p = Paint::default();
    p.set_color_rgba8(r, g, b, (a as f32 * opacity).round() as u8);
    p.anti_alias = true;
    p
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    if r < 0.5 {
        return PathBuilder::from_rect(Rect::from_xywh(x, y, w, h)?).into();
    }
    let steps = ((r * 1.5).sqrt().ceil() as usize * 2).clamp(6, 64);
    let mut pb = PathBuilder::new();
    // Corner centres, clockwise from the top left, each with its start angle.
    for (n, (cx, cy)) in [(x + r, y + r), (x + w - r, y + r), (x + w - r, y + h - r), (x + r, y + h - r)].into_iter().enumerate() {
        for i in 0..=steps {
            let t = std::f32::consts::FRAC_PI_2 * (n as f32 + 2.0 + i as f32 / steps as f32);
            line_or_move(&mut pb, cx + r * t.cos(), cy + r * t.sin());
        }
    }
    pb.close();
    pb.finish()
}

/// Curves are drawn as short lines. tiny-skia approximates a curve slightly
/// differently when the edge of the drawing cuts it; a cut line stays exact,
/// so a part drawn on its own matches the whole picture.
fn line_or_move(pb: &mut PathBuilder, x: f32, y: f32) {
    if pb.is_empty() { pb.move_to(x, y) } else { pb.line_to(x, y) }
}

fn curve(pb: &mut PathBuilder, p1: (f32, f32), p2: (f32, f32), p3: (f32, f32)) {
    let Some(p0) = pb.last_point() else { return };
    for i in 1..=24 {
        let t = i as f32 / 24.0;
        let u = 1.0 - t;
        let at = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
        pb.line_to(at(p0.x, p1.0, p2.0, p3.0), at(p0.y, p1.1, p2.1, p3.1));
    }
}

fn fill_rounded(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgba, opacity: f32) {
    if color & 0xFF == 0 || w <= 0.0 || h <= 0.0 {
        return;
    }
    if let Some(path) = rounded_rect(x, y, w, h, r) {
        pm.fill_path(&path, &paint(color, opacity), FillRule::Winding, Transform::identity(), None);
    }
}

/// Clip rectangle in whole pixels, inside the canvas.
#[derive(Clone, Copy)]
struct Clip {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}

impl Clip {
    fn new(pm: &Pixmap, x: f32, y: f32, w: f32, h: f32) -> Self {
        Clip {
            x0: (x.floor() as i32).max(0),
            y0: (y.floor() as i32).max(0),
            x1: ((x + w).ceil() as i32).min(pm.width() as i32),
            y1: ((y + h).ceil() as i32).min(pm.height() as i32),
        }
    }
}

/// Blends one straight-alpha colour over premultiplied pixels.
fn blend_rect(pm: &mut Pixmap, clip: Clip, x: i32, y: i32, w: u32, h: u32, c: Color, opacity: f32) {
    let sa = (c.a() as f32 * opacity).round() as u32;
    if sa == 0 {
        return;
    }
    let (sr, sg, sb) = (c.r() as u32, c.g() as u32, c.b() as u32);
    let width = pm.width() as i32;
    let data = pm.data_mut();
    for py in y.max(clip.y0)..(y + h as i32).min(clip.y1) {
        for px in x.max(clip.x0)..(x + w as i32).min(clip.x1) {
            let i = ((py * width + px) * 4) as usize;
            let inv = 255 - sa;
            data[i] = ((sr * sa + data[i] as u32 * inv) / 255) as u8;
            data[i + 1] = ((sg * sa + data[i + 1] as u32 * inv) / 255) as u8;
            data[i + 2] = ((sb * sa + data[i + 2] as u32 * inv) / 255) as u8;
            data[i + 3] = (sa + data[i + 3] as u32 * inv / 255) as u8;
        }
    }
}

fn attrs_for(style: &TextStyle) -> Attrs<'_> {
    let family = if style.font.trim().is_empty() { Family::Name(DEFAULT_FONT) } else { Family::Name(style.font.trim()) };
    Attrs::new()
        .family(family)
        .weight(if style.bold { Weight::BOLD } else { Weight::NORMAL })
        .style(if style.italic { Style::Italic } else { Style::Normal })
        .color(ct_color(style.color))
}

fn ct_align(a: Align) -> cosmic_text::Align {
    match a {
        Align::Left => cosmic_text::Align::Left,
        Align::Center => cosmic_text::Align::Center,
        Align::Right => cosmic_text::Align::Right,
    }
}

/// A laid-out block of text.
struct Block {
    buf: Buffer,
    height: f32,
}

struct Painter<'a> {
    fs: &'a mut FontSystem,
    cache: &'a mut SwashCache,
}

impl Painter<'_> {
    fn layout(&mut self, spans: &[(&str, Attrs)], style: &TextStyle, width: f32, size: f32) -> Block {
        let mut buf = Buffer::new(self.fs, Metrics::new(size, (size * 1.25).ceil()));
        buf.set_size(Some(width.max(1.0)), None);
        let base = attrs_for(style);
        buf.set_rich_text(spans.iter().map(|(t, a)| (*t, a.clone())), &base, Shaping::Advanced, Some(ct_align(style.align)));
        buf.shape_until_scroll(self.fs, false);
        let height = buf.layout_runs().last().map(|r| r.line_top + r.line_height).unwrap_or(0.0);
        Block { buf, height }
    }

    fn text(&mut self, text: &str, style: &TextStyle, width: f32) -> Block {
        let a = attrs_for(style);
        self.layout(&[(text, a)], style, width, style.size)
    }

    fn draw(&mut self, pm: &mut Pixmap, block: &mut Block, x: f32, y: f32, style: &TextStyle, clip: Clip, opacity: f32) {
        // Rounds the same way left of zero, so a part drawn on its own matches.
        let (ox, oy) = ((x + 0.5).floor() as i32, (y + 0.5).floor() as i32);
        let default = ct_color(style.color);
        let mut pass = |pm: &mut Pixmap, dx: i32, dy: i32, tint: Option<Rgba>| {
            let fs = &mut *self.fs;
            block.buf.draw(fs, self.cache, default, |gx, gy, w, h, c| {
                let c = match tint {
                    Some(t) => {
                        let (r, g, b, a) = rgba_parts(t);
                        Color::rgba(r, g, b, ((c.a() as u32 * a as u32) / 255) as u8)
                    }
                    None => c,
                };
                blend_rect(pm, clip, ox + gx + dx, oy + gy + dy, w, h, c, opacity);
            });
        };
        let r = (style.size / 16.0).clamp(1.0, 6.0).round() as i32;
        if style.shadow {
            pass(pm, r, r, Some(0x000000A0));
        }
        if style.outline & 0xFF != 0 {
            for (dx, dy) in [(-r, 0), (r, 0), (0, -r), (0, r), (-r, -r), (r, r), (-r, r), (r, -r)] {
                pass(pm, dx, dy, Some(style.outline));
            }
        }
        pass(pm, 0, 0, None);
    }
}

fn load_image(path: &str) -> Option<Pixmap> {
    let img = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let (w, h) = img.into_dimensions().ok()?;
    if w == 0 || h == 0 || w > MAX_IMAGE_SIDE || h > MAX_IMAGE_SIDE {
        return None;
    }
    let rgba = image::open(path).ok()?.to_rgba8();
    let mut data = rgba.into_raw();
    for px in data.as_chunks_mut::<4>().0.iter_mut() {
        let a = px[3] as u32;
        for c in &mut px[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
    Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(w, h)?)
}

fn read_song(path: &str) -> String {
    use std::io::Read;
    let mut buf = Vec::new();
    if let Ok(f) = std::fs::File::open(path) {
        let _ = f.take(4096).read_to_end(&mut buf);
    }
    let s = String::from_utf8_lossy(&buf);
    let line = s.trim_start_matches('\u{feff}').lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    line.chars().take(200).collect()
}

fn modified(path: &str) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl Renderer {
    pub fn new(fonts: Arc<Fonts>, overlay: Overlay) -> Self {
        let mut r = Renderer { fonts, overlay: overlay.clone(), alerts: HashMap::new(), images: HashMap::new(), files: HashMap::new(), canvas: None, shown: Vec::new() };
        r.set_overlay(overlay);
        r
    }

    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    /// New layout. Alert queues of widgets that still exist are kept.
    pub fn set_overlay(&mut self, overlay: Overlay) {
        let ids: Vec<String> = overlay.widgets.iter().filter(|w| matches!(w.kind, WidgetKind::Alerts { .. })).map(|w| w.id.clone()).collect();
        self.alerts.retain(|k, _| ids.contains(k));
        for id in ids {
            self.alerts.entry(id).or_insert_with(|| AlertPlayer { queue: VecDeque::new(), current: None });
        }
        self.overlay = overlay;
        self.canvas = None;
    }

    /// Queues an alert on every visible alert widget that shows this kind.
    /// Returns whether any widget took it.
    pub fn push_activity(&mut self, a: &Activity) -> bool {
        let mut taken = false;
        for w in &self.overlay.widgets {
            if let WidgetKind::Alerts { kinds, .. } = &w.kind
                && w.visible
                && kinds.contains(&a.kind)
                && let Some(p) = self.alerts.get_mut(&w.id)
            {
                if p.queue.len() < MAX_ALERT_QUEUE {
                    p.queue.push_back(a.clone());
                }
                taken = true;
            }
        }
        taken
    }

    /// Queues an alert on one Alerts widget whatever kinds it shows (a
    /// workflow's "Show an alert"). False when it isn't a visible Alerts widget.
    pub fn push_to(&mut self, widget_id: &str, a: Activity) -> bool {
        if !self.overlay.widgets.iter().any(|w| w.id == widget_id && w.visible) {
            return false;
        }
        match self.alerts.get_mut(widget_id) {
            Some(p) => {
                if p.queue.len() < MAX_ALERT_QUEUE {
                    p.queue.push_back(a);
                }
                true
            }
            None => false,
        }
    }

    /// Drops queued and playing alerts (the "skip" button).
    pub fn clear_alerts(&mut self) {
        for p in self.alerts.values_mut() {
            p.queue.clear();
            p.current = None;
        }
    }

    fn advance(&mut self, now: i64) {
        for w in &self.overlay.widgets {
            if let WidgetKind::Alerts { duration_secs, .. } = &w.kind
                && let Some(p) = self.alerts.get_mut(&w.id)
            {
                let dur = *duration_secs as i64 * 1000;
                if p.current.as_ref().is_some_and(|(_, start)| now - start >= dur) {
                    p.current = None;
                }
                if p.current.is_none()
                    && let Some(next) = p.queue.pop_front()
                {
                    p.current = Some((next, now));
                }
            }
        }
    }

    /// When the picture can next change on its own (animations, clocks,
    /// files). `None`: only new live data changes it.
    pub fn next_wake(&mut self, live: &LiveState, now: i64) -> Option<i64> {
        self.advance(now);
        let mut wake: Option<i64> = None;
        let mut at = |t: i64| wake = Some(wake.map_or(t, |w: i64| w.min(t)));
        for w in self.overlay.widgets.iter().filter(|w| w.visible) {
            match &w.kind {
                WidgetKind::Alerts { duration_secs, .. } => {
                    if let Some(p) = self.alerts.get(&w.id) {
                        if let Some((_, start)) = &p.current {
                            let dur = *duration_secs as i64 * 1000;
                            let e = now - start;
                            if e < FADE_MS || e >= dur - FADE_MS { at(now + FRAME_MS) } else { at(start + dur - FADE_MS) }
                        } else if !p.queue.is_empty() {
                            at(now)
                        }
                    }
                }
                WidgetKind::Countdown { target_ms, .. } => {
                    let r = target_ms - now;
                    if r > 0 {
                        at(now + (r - ((r - 1) / 1000) * 1000));
                    }
                }
                WidgetKind::ChatBox { hide_after_secs, max_lines, .. } if *hide_after_secs > 0 => {
                    for l in live.chat.iter().rev().take(*max_lines as usize) {
                        let hide = l.at_ms + *hide_after_secs as i64 * 1000;
                        if now < hide - FADE_MS {
                            at(hide - FADE_MS);
                        } else if now < hide {
                            at(now + FRAME_MS);
                        }
                    }
                }
                WidgetKind::HeartRate { beat: true, .. } => {
                    if let Some(bpm) = live.heart_rate {
                        at(now + beat(bpm, now).1);
                    }
                }
                WidgetKind::NowPlaying { file_path, .. } if !file_path.is_empty() => at(now + FILE_POLL_MS),
                WidgetKind::Image { .. } => at(now + FILE_POLL_MS),
                _ => {}
            }
        }
        wake
    }

    fn image(&mut self, path: &str, now: i64) -> Option<&Pixmap> {
        let entry = self.images.entry(path.to_string()).or_insert(CachedImage { modified: None, checked_ms: None, pixmap: None, version: 0 });
        if entry.checked_ms.is_none_or(|t| now - t >= FILE_POLL_MS * 2) {
            entry.checked_ms = Some(now);
            let m = modified(path);
            if m != entry.modified || (entry.pixmap.is_none() && m.is_some()) {
                entry.modified = m;
                entry.version += 1;
                entry.pixmap = if m.is_some() { load_image(path) } else { None };
            }
        }
        entry.pixmap.as_ref()
    }

    fn song(&mut self, path: &str, now: i64) -> String {
        let entry = self.files.entry(path.to_string()).or_insert(CachedText { modified: None, checked_ms: None, text: String::new() });
        if entry.checked_ms.is_none_or(|t| now - t >= FILE_POLL_MS) {
            entry.checked_ms = Some(now);
            let m = modified(path);
            if m != entry.modified {
                entry.modified = m;
                entry.text = if m.is_some() { read_song(path) } else { String::new() };
            }
        }
        entry.text.clone()
    }

    /// The picture right now, whether or not it changed.
    pub fn render(&mut self, live: &LiveState, now: i64) -> Frame {
        let changed = self.update(live, now).map(|c| c.frame);
        changed.unwrap_or_else(|| Frame { width: self.overlay.width, height: self.overlay.height, rgba: self.canvas.clone().expect("drawn by update") })
    }

    /// Redraws what changed since the last call. `None`: nothing did.
    pub fn update(&mut self, live: &LiveState, now: i64) -> Option<Change> {
        self.advance(now);
        let size = (self.overlay.width, self.overlay.height);
        let widgets: Vec<Widget> = self.overlay.widgets.iter().filter(|w| w.visible && w.opacity > 0.0).cloned().collect();
        let shown: Vec<Shown> = widgets.iter().map(|w| Shown { content: self.content(w, live, now), area: self.area(w, now) }).collect();
        let whole = Area { x0: 0, y0: 0, x1: size.0, y1: size.1 };
        let mut areas = Vec::new();
        if self.canvas.is_none() || self.shown.len() != shown.len() {
            areas.push(whole);
        } else {
            for (old, new) in self.shown.iter().zip(&shown).filter(|(a, b)| a != b) {
                for a in [old.area, new.area].into_iter().flatten() {
                    add_area(&mut areas, a);
                }
            }
        }
        self.shown = shown;
        if areas.is_empty() {
            return None;
        }
        let fonts = self.fonts.clone();
        let mut guard = fonts.inner.lock().unwrap_or_else(|e| e.into_inner());
        let (fs, cache) = &mut *guard;
        let mut p = Painter { fs, cache };
        for &a in &areas {
            // Drawn with a small margin that isn't copied: curves cut right at
            // the edge would come out slightly different from a full redraw.
            let m = Area { x0: a.x0.saturating_sub(MARGIN), y0: a.y0.saturating_sub(MARGIN), x1: (a.x1 + MARGIN).min(size.0), y1: (a.y1 + MARGIN).min(size.1) };
            let mut pm = Pixmap::new(m.width(), m.height()).expect("areas aren't empty");
            for (n, w) in widgets.iter().enumerate() {
                if self.shown[n].area.is_some_and(|b| b.touches(&m)) {
                    let local = Widget { x: w.x - m.x0 as f32, y: w.y - m.y0 as f32, ..w.clone() };
                    self.draw_widget(&mut pm, &mut p, &local, live, now);
                }
            }
            let mut part = pm.take();
            straight_alpha(&mut part);
            if a == whole {
                self.canvas = Some(Arc::new(part));
            } else if let Some(canvas) = &mut self.canvas {
                let (stride, row) = (size.0 as usize * 4, a.width() as usize * 4);
                let canvas = Arc::make_mut(canvas);
                for y in a.y0..a.y1 {
                    let from = ((y - m.y0) * m.width() + (a.x0 - m.x0)) as usize * 4;
                    let to = y as usize * stride + a.x0 as usize * 4;
                    canvas[to..to + row].copy_from_slice(&part[from..from + row]);
                }
            }
        }
        let rgba = self.canvas.clone()?;
        let mut parts = Vec::new();
        for (w, s) in widgets.iter().zip(&self.shown) {
            if let Some(a) = s.area.filter(|_| !matches!(w.kind, WidgetKind::Custom { .. })) {
                add_area(&mut parts, a);
            }
        }
        Some(Change { frame: Frame { width: size.0, height: size.1, rgba }, areas, parts })
    }

    /// Everything a widget can draw on (some reach outside their box).
    fn area(&self, w: &Widget, now: i64) -> Option<Area> {
        let (mut y, mut ww, mut wh) = (w.y, w.width, w.height);
        match &w.kind {
            // Slides in from below.
            WidgetKind::Alerts { duration_secs, .. } => y += self.alert_pose(&w.id, *duration_secs, now)?.1,
            // The bar goes under its label, however tall that is.
            WidgetKind::Goal { .. } => wh = (self.overlay.height as f32 - y).max(wh),
            WidgetKind::HeartRate { .. } => ww = ww.max(wh + 12.0),
            _ => {}
        }
        Area::inside(w.x, y, ww, wh, (self.overlay.width, self.overlay.height))
    }

    /// Opacity and vertical offset of the alert a widget is playing.
    fn alert_pose(&self, widget: &str, duration_secs: u32, now: i64) -> Option<(f32, f32)> {
        let (_, start) = self.alerts.get(widget)?.current.as_ref()?;
        let e = now - start;
        let t = (e.min(duration_secs as i64 * 1000 - e) as f32 / FADE_MS as f32).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - t) * (1.0 - t);
        // Whole pixels: text moves in whole pixels too, so the box keeps step with it.
        Some((ease, ((1.0 - ease) * 24.0).round()))
    }

    /// Hash of the live data a widget shows. It must cover everything
    /// `draw_widget` reads besides the widget itself.
    fn content(&mut self, w: &Widget, live: &LiveState, now: i64) -> u64 {
        let mut h = DefaultHasher::new();
        match &w.kind {
            WidgetKind::Text { text, .. } => fill_text(text, live).hash(&mut h),
            WidgetKind::Image { path, .. } => self.image_version(path, now).hash(&mut h),
            WidgetKind::ChatBox { max_lines, hide_after_secs, hide_commands, .. } => {
                for l in chat_lines(live, *max_lines as usize, *hide_after_secs as i64, *hide_commands, now) {
                    (&l.id, &l.platform, &l.user, &l.text, chat_fade(l, *hide_after_secs as i64, now).to_bits()).hash(&mut h);
                }
            }
            WidgetKind::Alerts { duration_secs, image_path, .. } => {
                if let Some((ease, _)) = self.alert_pose(&w.id, *duration_secs, now) {
                    let (_, start) = self.alerts[&w.id].current.as_ref().expect("has a pose");
                    // Two alerts can't start on one widget at the same moment.
                    (start, ease.to_bits()).hash(&mut h);
                    if !image_path.is_empty() {
                        self.image_version(image_path, now).hash(&mut h);
                    }
                }
            }
            WidgetKind::RecentEvents { max_items, kinds, .. } => recent_events(live, *max_items as usize, kinds).hash(&mut h),
            WidgetKind::Countdown { target_ms, .. } => ((target_ms - now).max(0) + 999).div_euclid(1000).hash(&mut h),
            WidgetKind::Leaderboard { count, .. } => live.leaderboard.iter().take(*count as usize).for_each(|l| l.hash(&mut h)),
            WidgetKind::NowPlaying { file_path, .. } if !file_path.is_empty() => self.song(file_path, now).hash(&mut h),
            WidgetKind::ViewerCount { platform, .. } => viewer_count(live, platform).hash(&mut h),
            WidgetKind::HeartRate { beat: beats, .. } => live.heart_rate.map(|bpm| (bpm, *beats && beat(bpm, now).0)).hash(&mut h),
            WidgetKind::Shape { .. } | WidgetKind::Goal { .. } | WidgetKind::NowPlaying { .. } | WidgetKind::Custom { .. } => {}
        }
        h.finish()
    }

    fn image_version(&mut self, path: &str, now: i64) -> u64 {
        self.image(path, now);
        self.images.get(path).map_or(0, |i| i.version)
    }

    fn draw_widget(&mut self, pm: &mut Pixmap, p: &mut Painter, w: &Widget, live: &LiveState, now: i64) {
        let (x, y, ww, wh, op) = (w.x, w.y, w.width, w.height, w.opacity);
        let clip = Clip::new(pm, x, y, ww, wh);
        if clip.x0 >= clip.x1 || clip.y0 >= clip.y1 {
            return;
        }
        // Text block vertically centred in a box with optional background.
        let boxed = |pm: &mut Pixmap, p: &mut Painter, text: &str, style: &TextStyle, bg: Rgba, pad: f32| {
            if text.is_empty() {
                return;
            }
            fill_rounded(pm, x, y, ww, wh, 12.0, bg, op);
            let mut b = p.text(text, style, ww - 2.0 * pad);
            let ty = y + ((wh - b.height) / 2.0).max(pad.min(wh / 2.0));
            p.draw(pm, &mut b, x + pad, ty, style, clip, op);
        };
        match &w.kind {
            WidgetKind::Text { text, style, background, padding } => boxed(pm, p, &fill_text(text, live), style, *background, *padding),
            WidgetKind::Shape { fill, radius, border_color, border_width } => {
                fill_rounded(pm, x, y, ww, wh, *radius, *fill, op);
                if *border_width > 0.0
                    && border_color & 0xFF != 0
                    && let Some(path) = rounded_rect(x + border_width / 2.0, y + border_width / 2.0, ww - border_width, wh - border_width, (*radius - border_width / 2.0).max(0.0))
                {
                    let stroke = Stroke { width: *border_width, ..Default::default() };
                    pm.stroke_path(&path, &paint(*border_color, op), &stroke, Transform::identity(), None);
                }
            }
            WidgetKind::Image { path, fit } => {
                if let Some(img) = self.image(path, now) {
                    draw_image(pm, img, x, y, ww, wh, *fit, op);
                }
            }
            WidgetKind::ChatBox { style, max_lines, hide_after_secs, show_platform, hide_commands, background, padding } => {
                let lines: Vec<&ChatLine> = chat_lines(live, *max_lines as usize, *hide_after_secs as i64, *hide_commands, now).collect();
                if lines.is_empty() {
                    return;
                }
                fill_rounded(pm, x, y, ww, wh, 12.0, *background, op);
                let pad = *padding;
                let mut bottom = y + wh - pad;
                let gap = (style.size * 0.35).round();
                let base = attrs_for(style);
                for l in lines {
                    let fade = chat_fade(l, *hide_after_secs as i64, now);
                    let dot = base.clone().color(ct_color(platform_color(&l.platform)));
                    let name = base.clone().weight(Weight::BOLD).color(ct_color(name_color(&l.user)));
                    let mut spans: Vec<(&str, Attrs)> = Vec::new();
                    if *show_platform {
                        spans.push(("● ", dot));
                    }
                    spans.push((&l.user, name));
                    spans.push((": ", base.clone()));
                    spans.push((&l.text, base.clone()));
                    let mut b = p.layout(&spans, style, ww - 2.0 * pad, style.size);
                    let top = bottom - b.height;
                    if top < y {
                        break;
                    }
                    p.draw(pm, &mut b, x + pad, top, style, clip, op * fade);
                    bottom = top - gap;
                }
            }
            WidgetKind::Alerts { style, background, duration_secs, templates, image_path, .. } => {
                let Some((a, _)) = self.alerts.get(&w.id).and_then(|pl| pl.current.clone()) else { return };
                let Some((ease, dy)) = self.alert_pose(&w.id, *duration_secs, now) else { return };
                let op = op * ease;
                let y = y + dy;
                fill_rounded(pm, x, y, ww, wh, (wh / 4.0).min(24.0), *background, op);
                let pad = (wh * 0.12).clamp(4.0, 40.0);
                let mut tx = x + pad;
                if !image_path.is_empty()
                    && let Some(img) = self.image(image_path, now)
                {
                    let side = wh - 2.0 * pad;
                    draw_image(pm, img, tx, y + pad, side, side, ImageFit::Contain, op);
                    tx += side + pad;
                }
                let tw = x + ww - pad - tx;
                let template = templates.get(&a.kind).map(String::as_str).unwrap_or(a.kind.default_template());
                let mut main = p.text(&a.render(template), style, tw);
                let sub_style = TextStyle { size: (style.size * 0.55).max(4.0), bold: false, ..style.clone() };
                let mut sub = (!a.message.is_empty() && a.kind != ActivityKind::Custom).then(|| p.text(&a.message, &sub_style, tw));
                let total = main.height + sub.as_ref().map_or(0.0, |s| s.height + 4.0);
                let ty = y + (wh - total) / 2.0;
                let clip = Clip::new(pm, x, y, ww, wh);
                p.draw(pm, &mut main, tx, ty, style, clip, op);
                if let Some(s) = sub.as_mut() {
                    p.draw(pm, s, tx, ty + main.height + 4.0, &sub_style, clip, op);
                }
            }
            WidgetKind::RecentEvents { style, background, max_items, kinds } => {
                let lines = recent_events(live, *max_items as usize, kinds);
                boxed(pm, p, &lines.join("\n"), style, *background, 12.0);
            }
            WidgetKind::Goal { title, current, target, style, bar_color, track_color } => {
                let label = format!("{title}  {} / {}", fmt_amount(*current), fmt_amount(*target));
                let mut b = p.text(label.trim(), style, ww);
                p.draw(pm, &mut b, x, y, style, clip, op);
                let by = y + b.height + 8.0;
                let bh = (y + wh - by).max(6.0);
                fill_rounded(pm, x, by, ww, bh, bh / 2.0, *track_color, op);
                let frac = (current / target).clamp(0.0, 1.0) as f32;
                if frac > 0.0 {
                    fill_rounded(pm, x, by, (ww * frac).max(bh.min(ww)), bh, bh / 2.0, *bar_color, op);
                }
            }
            WidgetKind::Countdown { target_ms, label, done_text, style, background } => {
                let left = target_ms - now;
                let text = if left > 0 { format!("{label} {}", countdown_text(left)).trim().to_string() } else { done_text.clone() };
                boxed(pm, p, &text, style, *background, 12.0);
            }
            WidgetKind::Leaderboard { title, count, style, background } => {
                if live.leaderboard.is_empty() {
                    return;
                }
                let mut text = if title.is_empty() { String::new() } else { format!("{title}\n") };
                for (i, (name, pts)) in live.leaderboard.iter().take(*count as usize).enumerate() {
                    text.push_str(&format!("{}. {name}  {}\n", i + 1, group_number((*pts).max(0) as u64)));
                }
                boxed(pm, p, text.trim_end(), style, *background, 12.0);
            }
            WidgetKind::NowPlaying { file_path, prefix, style, background } => {
                if file_path.is_empty() {
                    return;
                }
                let song = self.song(file_path, now);
                if !song.is_empty() {
                    boxed(pm, p, format!("{prefix} {song}").trim(), style, *background, 12.0);
                }
            }
            WidgetKind::ViewerCount { label, platform, style, background } => {
                if let Some(n) = viewer_count(live, platform) {
                    boxed(pm, p, format!("{label} {}", group_number(n)).trim(), style, *background, 12.0);
                }
            }
            WidgetKind::HeartRate { label, show_unit, beat: beats, heart_color, high_bpm, high_color, style, background } => {
                let Some(bpm) = live.heart_rate else { return };
                let high = *high_bpm > 0 && bpm >= *high_bpm;
                let color = if high { *high_color } else { *heart_color };
                let style = &TextStyle { color: if high { *high_color } else { style.color }, ..style.clone() };
                fill_rounded(pm, x, y, ww, wh, 12.0, *background, op);
                let side = (style.size * 0.95).min(wh * 0.8);
                let big = *beats && beat(bpm, now).0;
                if let Some(path) = heart(x + 12.0 + side / 2.0, y + wh / 2.0, side * if big { 1.0 } else { 0.84 }) {
                    pm.fill_path(&path, &paint(color, op), FillRule::Winding, Transform::identity(), None);
                }
                let text = format!("{label} {bpm}{}", if *show_unit { " bpm" } else { "" });
                let tx = x + 12.0 + side + (style.size * 0.35).round();
                let mut b = p.text(text.trim(), style, (x + ww - 12.0 - tx).max(1.0));
                let ty = y + (wh - b.height) / 2.0;
                p.draw(pm, &mut b, tx, ty, style, clip, op);
            }
            WidgetKind::Custom { .. } => {}
        }
    }
}

/// The chat lines a box shows, newest first.
fn chat_lines(live: &LiveState, max: usize, hide_after_secs: i64, hide_commands: bool, now: i64) -> impl Iterator<Item = &ChatLine> {
    live.chat
        .iter()
        .rev()
        .filter(move |l| !(hide_commands && l.text.trim_start().starts_with('!')))
        .filter(move |l| hide_after_secs == 0 || now < l.at_ms + hide_after_secs * 1000)
        .take(max)
}

fn chat_fade(l: &ChatLine, hide_after_secs: i64, now: i64) -> f32 {
    if hide_after_secs == 0 { 1.0 } else { ((l.at_ms + hide_after_secs * 1000 - now) as f32 / FADE_MS as f32).clamp(0.0, 1.0) }
}

fn recent_events(live: &LiveState, max: usize, kinds: &[ActivityKind]) -> Vec<String> {
    live.events.iter().rev().filter(|a| kinds.contains(&a.kind)).take(max).map(|a| a.render(a.kind.default_template())).collect()
}

fn viewer_count(live: &LiveState, platform: &str) -> Option<u64> {
    if !platform.is_empty() {
        live.viewers.get(platform).copied()
    } else if live.viewers.is_empty() {
        None
    } else {
        Some(live.viewers.values().sum())
    }
}

/// Premultiplied to straight alpha.
fn straight_alpha(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0.iter_mut() {
        let a = px[3] as u32;
        if a != 0 && a != 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

/// Where the heart is in its beat: (large phase, ms until it changes). Two
/// pictures per beat keep the overlay cheap to draw.
fn beat(bpm: u32, now: i64) -> (bool, i64) {
    let period = 60_000 / bpm.clamp(20, 300) as i64;
    let large = period * 3 / 10;
    let at = now.rem_euclid(period);
    if at < large { (true, large - at) } else { (false, period - at) }
}

/// A heart centred on (cx, cy), `size` wide.
fn heart(cx: f32, cy: f32, size: f32) -> Option<tiny_skia::Path> {
    let p = |x: f32, y: f32| (cx + x * size, cy + y * size);
    let mut pb = PathBuilder::new();
    let (sx, sy) = p(0.0, 0.46);
    pb.move_to(sx, sy);
    for m in [-1.0, 1.0] {
        // Bottom tip → side → top notch, then mirrored back down.
        let pts: [[f32; 2]; 6] = [[0.12, 0.34], [0.5, 0.12], [0.5, -0.16], [0.5, -0.5], [0.12, -0.54], [0.0, -0.22]];
        let seg = |a: [f32; 2]| p(a[0] * m, a[1]);
        if m < 0.0 {
            let [a, b, c, d, e, f] = pts.map(seg);
            curve(&mut pb, a, b, c);
            curve(&mut pb, d, e, f);
        } else {
            let [a, b, c, d, e, _] = pts.map(seg);
            curve(&mut pb, e, d, c);
            curve(&mut pb, b, a, (sx, sy));
        }
    }
    pb.close();
    pb.finish()
}

fn draw_image(pm: &mut Pixmap, img: &Pixmap, x: f32, y: f32, w: f32, h: f32, fit: ImageFit, op: f32) {
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    let (sx, sy) = match fit {
        ImageFit::Stretch => (w / iw, h / ih),
        ImageFit::Contain => {
            let s = (w / iw).min(h / ih);
            (s, s)
        }
        ImageFit::Cover => {
            let s = (w / iw).max(h / ih);
            (s, s)
        }
    };
    let (dw, dh) = (iw * sx, ih * sy);
    let (dx, dy) = (x + (w - dw) / 2.0, y + (h - dh) / 2.0);
    let mask = match (fit, Rect::from_xywh(x, y, w, h)) {
        (ImageFit::Cover, Some(r)) => Mask::new(pm.width(), pm.height()).map(|mut m| {
            m.fill_path(&PathBuilder::from_rect(r), FillRule::Winding, true, Transform::identity());
            m
        }),
        _ => None,
    };
    let paint = PixmapPaint { opacity: op, quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
    pm.draw_pixmap(0, 0, img.as_ref(), &paint, Transform::from_row(sx, 0.0, 0.0, sy, dx, dy), mask.as_ref());
}

/// Sample live data so the editor and test buttons have something to show.
/// Clearly labelled as a test wherever it appears.
pub fn test_activity(kind: ActivityKind, now: i64) -> Activity {
    let amount = match kind {
        ActivityKind::Subscribe => "for 3 months",
        ActivityKind::GiftSubs => "5 subs",
        ActivityKind::Cheer => "100 bits",
        ActivityKind::Raid => "42 viewers",
        ActivityKind::SuperChat => "€5.00",
        ActivityKind::Tip => "$5.00",
        ActivityKind::CharityDonation => "$25.00",
        ActivityKind::CrowdControl => "Spawn a surprise",
        ActivityKind::Membership => "",
        _ => "",
    };
    Activity { kind, platform: "test".into(), user: "Test viewer".into(), amount: amount.into(), message: String::new(), at_ms: now }
}

#[cfg(test)]
mod tests;
