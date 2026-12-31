//! Overlays (Milestone 6): a canvas of widgets drawn over the stream.
//!
//! An overlay is data only. `rogue-studio-overlay` draws it; the desktop app
//! feeds it live state (chat, alerts, viewer counts) and serves it to
//! browser sources.

use std::collections::{BTreeMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::{CoreError, CoreResult, now_millis};

pub const MAX_WIDGETS: usize = 100;
pub const MAX_CUSTOM_CODE: usize = 200_000;
pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp"];

/// 0xRRGGBBAA.
pub type Rgba = u32;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TextStyle {
    /// Font family name; empty uses the built-in font (Inter).
    pub font: String,
    pub size: f32,
    pub color: Rgba,
    pub bold: bool,
    pub italic: bool,
    pub align: Align,
    pub shadow: bool,
    /// Outline colour; alpha 0 means no outline.
    pub outline: Rgba,
}

impl Default for TextStyle {
    fn default() -> Self {
        TextStyle { font: String::new(), size: 32.0, color: 0xFFFFFFFF, bold: false, italic: false, align: Align::Left, shadow: true, outline: 0 }
    }
}

impl TextStyle {
    pub fn sized(size: f32) -> Self {
        TextStyle { size, ..Default::default() }
    }
    fn validate(&self) -> CoreResult<()> {
        if !(4.0..=400.0).contains(&self.size) {
            return Err(CoreError::validation("Text size must be between 4 and 400 pixels."));
        }
        if self.font.chars().count() > 100 {
            return Err(CoreError::validation("Font name is too long."));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum ImageFit {
    #[default]
    Contain,
    Cover,
    Stretch,
}

/// Things that happen on a channel and can be shown as alerts.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum ActivityKind {
    Follow,
    Subscribe,
    GiftSubs,
    Cheer,
    Raid,
    SuperChat,
    Membership,
    GiveawayWinner,
    FirstChat,
    /// A tip through Streamlabs or StreamElements.
    Tip,
    /// A donation to a charity campaign (Tiltify, Extra Life).
    CharityDonation,
    /// A Crowd Control effect; `amount` is the effect's name.
    CrowdControl,
    /// An alert a workflow shows; its text is in `message`. Goes to one
    /// chosen widget, so it is not a kind widgets can pick.
    Custom,
}

impl ActivityKind {
    /// Every kind a widget or trigger can choose.
    pub const ALL: [ActivityKind; 12] = [
        ActivityKind::Follow,
        ActivityKind::Subscribe,
        ActivityKind::GiftSubs,
        ActivityKind::Cheer,
        ActivityKind::Raid,
        ActivityKind::SuperChat,
        ActivityKind::Membership,
        ActivityKind::GiveawayWinner,
        ActivityKind::FirstChat,
        ActivityKind::Tip,
        ActivityKind::CharityDonation,
        ActivityKind::CrowdControl,
    ];

    pub fn default_template(self) -> &'static str {
        match self {
            ActivityKind::Follow => "{user} followed",
            ActivityKind::Subscribe => "{user} subscribed {amount}",
            ActivityKind::GiftSubs => "{user} gifted {amount}",
            ActivityKind::Cheer => "{user} cheered {amount}",
            ActivityKind::Raid => "{user} raided with {amount}",
            ActivityKind::SuperChat => "{user} sent {amount}",
            ActivityKind::Membership => "{user} became a member {amount}",
            ActivityKind::GiveawayWinner => "{user} won the giveaway",
            ActivityKind::FirstChat => "Welcome, {user}!",
            ActivityKind::Tip => "{user} tipped {amount}",
            ActivityKind::CharityDonation => "{user} donated {amount}",
            ActivityKind::CrowdControl => "{user} sent {amount}",
            ActivityKind::Custom => "{message}",
        }
    }
}

/// One channel event, from any platform.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub kind: ActivityKind,
    pub platform: String,
    pub user: String,
    /// Human-readable amount as the platform reports it ("€5.00", "100 bits",
    /// "5 subs", "23 viewers", "for 3 months"). Empty when there is none.
    #[serde(default)]
    pub amount: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub at_ms: i64,
}

impl Activity {
    /// Fills {user}, {amount}, {message} and {platform}; collapses the double
    /// spaces an empty amount leaves behind.
    pub fn render(&self, template: &str) -> String {
        let s = template
            .replace("{user}", &self.user)
            .replace("{amount}", &self.amount)
            .replace("{message}", &self.message)
            .replace("{platform}", &self.platform);
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum WidgetKind {
    Text {
        text: String,
        #[serde(default)]
        style: TextStyle,
        #[serde(default)]
        background: Rgba,
        #[serde(default)]
        padding: f32,
    },
    Image {
        path: String,
        #[serde(default)]
        fit: ImageFit,
    },
    Shape {
        fill: Rgba,
        #[serde(default)]
        radius: f32,
        #[serde(default)]
        border_color: Rgba,
        #[serde(default)]
        border_width: f32,
    },
    ChatBox {
        #[serde(default)]
        style: TextStyle,
        max_lines: u32,
        /// 0 keeps messages on screen.
        #[serde(default)]
        hide_after_secs: u32,
        #[serde(default)]
        show_platform: bool,
        #[serde(default)]
        hide_commands: bool,
        #[serde(default)]
        background: Rgba,
        #[serde(default)]
        padding: f32,
    },
    Alerts {
        #[serde(default)]
        style: TextStyle,
        #[serde(default)]
        background: Rgba,
        duration_secs: u32,
        kinds: Vec<ActivityKind>,
        /// Per-kind text; kinds missing here use the default text.
        #[serde(default)]
        templates: BTreeMap<ActivityKind, String>,
        #[serde(default)]
        image_path: String,
    },
    RecentEvents {
        #[serde(default)]
        style: TextStyle,
        #[serde(default)]
        background: Rgba,
        max_items: u32,
        kinds: Vec<ActivityKind>,
    },
    Goal {
        title: String,
        current: f64,
        target: f64,
        #[serde(default)]
        style: TextStyle,
        bar_color: Rgba,
        track_color: Rgba,
    },
    Countdown {
        /// Unix milliseconds.
        target_ms: i64,
        #[serde(default)]
        label: String,
        #[serde(default)]
        done_text: String,
        #[serde(default)]
        style: TextStyle,
        #[serde(default)]
        background: Rgba,
    },
    Leaderboard {
        #[serde(default)]
        title: String,
        count: u32,
        #[serde(default)]
        style: TextStyle,
        #[serde(default)]
        background: Rgba,
    },
    NowPlaying {
        /// A text file that a music app keeps up to date with the current song.
        file_path: String,
        #[serde(default)]
        prefix: String,
        #[serde(default)]
        style: TextStyle,
        #[serde(default)]
        background: Rgba,
    },
    ViewerCount {
        #[serde(default)]
        label: String,
        /// Empty sums every connected platform.
        #[serde(default)]
        platform: String,
        #[serde(default)]
        style: TextStyle,
        #[serde(default)]
        background: Rgba,
    },
    /// The latest heart rate from Pulsoid or HypeRate.
    HeartRate {
        #[serde(default)]
        label: String,
        /// Show "bpm" after the number.
        #[serde(default = "yes")]
        show_unit: bool,
        /// The heart beats at the measured rate.
        #[serde(default = "yes")]
        beat: bool,
        #[serde(default = "heart_red")]
        heart_color: Rgba,
        /// From this rate on, text and heart use `high_color`; 0 = never.
        #[serde(default)]
        high_bpm: u32,
        #[serde(default = "heart_red")]
        high_color: Rgba,
        #[serde(default)]
        style: TextStyle,
        #[serde(default)]
        background: Rgba,
    },
    /// Web code. Runs only in browser sources and the editor preview, inside
    /// a sandboxed frame with no network access.
    Custom {
        #[serde(default)]
        html: String,
        #[serde(default)]
        css: String,
        #[serde(default)]
        js: String,
    },
}

impl WidgetKind {
    pub fn type_name(&self) -> &'static str {
        match self {
            WidgetKind::Text { .. } => "Text",
            WidgetKind::Image { .. } => "Image",
            WidgetKind::Shape { .. } => "Shape",
            WidgetKind::ChatBox { .. } => "Chat box",
            WidgetKind::Alerts { .. } => "Alerts",
            WidgetKind::RecentEvents { .. } => "Recent events",
            WidgetKind::Goal { .. } => "Goal",
            WidgetKind::Countdown { .. } => "Countdown",
            WidgetKind::Leaderboard { .. } => "Leaderboard",
            WidgetKind::NowPlaying { .. } => "Now playing",
            WidgetKind::ViewerCount { .. } => "Viewer count",
            WidgetKind::HeartRate { .. } => "Heart rate",
            WidgetKind::Custom { .. } => "Custom code",
        }
    }

    fn validate(&self) -> CoreResult<()> {
        let check_bg = |padding: f32| -> CoreResult<()> {
            if !(0.0..=200.0).contains(&padding) {
                return Err(CoreError::validation("Padding must be between 0 and 200 pixels."));
            }
            Ok(())
        };
        let kinds_ok = |kinds: &[ActivityKind]| -> CoreResult<()> {
            if kinds.is_empty() {
                return Err(CoreError::validation("Choose at least one kind of event."));
            }
            Ok(())
        };
        match self {
            WidgetKind::Text { text, style, padding, .. } => {
                if text.chars().count() > 2_000 {
                    return Err(CoreError::validation("Text is limited to 2,000 characters."));
                }
                style.validate()?;
                check_bg(*padding)
            }
            // Empty until one is chosen; it draws nothing, and everything else still saves.
            WidgetKind::Image { path, .. } => image_path(path),
            WidgetKind::Shape { radius, border_width, .. } => {
                if !(0.0..=2_000.0).contains(radius) || !(0.0..=200.0).contains(border_width) {
                    return Err(CoreError::validation("Corner radius or border width is out of range."));
                }
                Ok(())
            }
            WidgetKind::ChatBox { style, max_lines, hide_after_secs, padding, .. } => {
                style.validate()?;
                if !(1..=50).contains(max_lines) {
                    return Err(CoreError::validation("A chat box shows between 1 and 50 messages."));
                }
                if *hide_after_secs > 3_600 {
                    return Err(CoreError::validation("Messages can stay for at most an hour (3,600 s)."));
                }
                check_bg(*padding)
            }
            WidgetKind::Alerts { style, duration_secs, kinds, templates, image_path: img, .. } => {
                style.validate()?;
                kinds_ok(kinds)?;
                if !(1..=60).contains(duration_secs) {
                    return Err(CoreError::validation("Alerts show for 1 to 60 seconds."));
                }
                if templates.values().any(|t| t.chars().count() > 300) {
                    return Err(CoreError::validation("Alert text is limited to 300 characters."));
                }
                image_path(img)
            }
            WidgetKind::RecentEvents { style, max_items, kinds, .. } => {
                style.validate()?;
                kinds_ok(kinds)?;
                if !(1..=25).contains(max_items) {
                    return Err(CoreError::validation("Recent events shows between 1 and 25 items."));
                }
                Ok(())
            }
            WidgetKind::Goal { title, current, target, style, .. } => {
                style.validate()?;
                if title.chars().count() > 200 {
                    return Err(CoreError::validation("Goal title is limited to 200 characters."));
                }
                if !current.is_finite() || !target.is_finite() || *target <= 0.0 || *current < 0.0 {
                    return Err(CoreError::validation("A goal needs a target above zero and a progress of zero or more."));
                }
                Ok(())
            }
            WidgetKind::Countdown { label, done_text, style, .. } => {
                style.validate()?;
                if label.chars().count() > 200 || done_text.chars().count() > 200 {
                    return Err(CoreError::validation("Countdown texts are limited to 200 characters."));
                }
                Ok(())
            }
            WidgetKind::Leaderboard { title, count, style, .. } => {
                style.validate()?;
                if title.chars().count() > 200 {
                    return Err(CoreError::validation("Title is limited to 200 characters."));
                }
                if !(1..=25).contains(count) {
                    return Err(CoreError::validation("A leaderboard shows between 1 and 25 viewers."));
                }
                Ok(())
            }
            WidgetKind::NowPlaying { file_path, prefix, style, .. } => {
                style.validate()?;
                if prefix.chars().count() > 200 {
                    return Err(CoreError::validation("Prefix is limited to 200 characters."));
                }
                if !file_path.is_empty() && !std::path::Path::new(file_path).is_absolute() {
                    return Err(CoreError::validation("Choose the song file with its full path."));
                }
                Ok(())
            }
            WidgetKind::ViewerCount { label, platform, style, .. } => {
                style.validate()?;
                if label.chars().count() > 200 {
                    return Err(CoreError::validation("Label is limited to 200 characters."));
                }
                if !platform.is_empty() && !PLATFORMS.contains(&platform.as_str()) {
                    return Err(CoreError::validation("Unknown platform."));
                }
                Ok(())
            }
            WidgetKind::HeartRate { label, high_bpm, style, .. } => {
                style.validate()?;
                if label.chars().count() > 200 {
                    return Err(CoreError::validation("Label is limited to 200 characters."));
                }
                if *high_bpm > 300 {
                    return Err(CoreError::validation("The high heart rate can be at most 300."));
                }
                Ok(())
            }
            WidgetKind::Custom { html, css, js } => {
                if html.len() + css.len() + js.len() > MAX_CUSTOM_CODE {
                    return Err(CoreError::validation("Custom code is limited to 200 KB."));
                }
                Ok(())
            }
        }
    }
}

pub const PLATFORMS: &[&str] = &["twitch", "youtube", "kick", "facebook"];

fn image_path(path: &str) -> CoreResult<()> {
    if path.is_empty() {
        return Ok(());
    }
    let p = std::path::Path::new(path);
    if !p.is_absolute() {
        return Err(CoreError::validation("Choose the image with its full path."));
    }
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        return Err(CoreError::validation("Images must be PNG, JPEG, GIF, WebP or BMP."));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Widget {
    pub id: String,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default = "one")]
    pub opacity: f32,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
    pub kind: WidgetKind,
}

fn heart_red() -> Rgba {
    0xF43F5EFF
}
fn one() -> f32 {
    1.0
}
fn yes() -> bool {
    true
}

impl Widget {
    pub fn new(name: &str, x: f32, y: f32, width: f32, height: f32, kind: WidgetKind) -> Self {
        Widget { id: uuid::Uuid::new_v4().to_string(), name: name.into(), x, y, width, height, opacity: 1.0, visible: true, locked: false, kind }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Overlay {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub widgets: Vec<Widget>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Overlay {
    pub fn validate(&self) -> CoreResult<()> {
        validate_name(&self.name)?;
        validate_size(self.width, self.height)?;
        if self.widgets.len() > MAX_WIDGETS {
            return Err(CoreError::validation(format!("An overlay can hold up to {MAX_WIDGETS} widgets.")));
        }
        let mut ids = HashSet::new();
        let limit = (self.width.max(self.height) * 4) as f32;
        for w in &self.widgets {
            if w.id.is_empty() || !ids.insert(w.id.as_str()) {
                return Err(CoreError::validation("Widget ids must be unique."));
            }
            if w.name.trim().is_empty() || w.name.chars().count() > 80 {
                return Err(CoreError::validation("Widget names must be 1–80 characters."));
            }
            let nums = [w.x, w.y, w.width, w.height, w.opacity];
            if nums.iter().any(|v| !v.is_finite()) {
                return Err(CoreError::validation("Widget position and size must be numbers."));
            }
            if w.width < 1.0 || w.height < 1.0 || w.width > limit || w.height > limit {
                return Err(CoreError::validation(format!("\"{}\" has a size outside the allowed range.", w.name)));
            }
            if w.x.abs() > limit || w.y.abs() > limit {
                return Err(CoreError::validation(format!("\"{}\" is far outside the canvas.", w.name)));
            }
            if !(0.0..=1.0).contains(&w.opacity) {
                return Err(CoreError::validation("Opacity must be between 0% and 100%."));
            }
            w.kind.validate().map_err(|e| match e {
                CoreError::Validation(m) => CoreError::Validation(format!("{}: {m}", w.name)),
                e => e,
            })?;
        }
        Ok(())
    }
}

fn validate_name(name: &str) -> CoreResult<()> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 80 {
        return Err(CoreError::validation("Overlay names must be 1–80 characters."));
    }
    Ok(())
}

fn validate_size(w: u32, h: u32) -> CoreResult<()> {
    if !(16..=7680).contains(&w) || !(16..=4320).contains(&h) {
        return Err(CoreError::validation("Overlay size must be between 16×16 and 7680×4320."));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Template {
    Blank,
    ChatAndAlerts,
    StartingSoon,
}

fn template_widgets(t: Template, w: u32, h: u32) -> Vec<Widget> {
    let (w, h) = (w as f32, h as f32);
    match t {
        Template::Blank => vec![],
        Template::ChatAndAlerts => vec![
            Widget::new(
                "Chat",
                w - 520.0_f32.min(w * 0.4) - 24.0,
                h * 0.35,
                520.0_f32.min(w * 0.4),
                h * 0.6,
                WidgetKind::ChatBox {
                    style: TextStyle::sized(26.0),
                    max_lines: 10,
                    hide_after_secs: 0,
                    show_platform: true,
                    hide_commands: false,
                    background: 0x0E0F1299,
                    padding: 16.0,
                },
            ),
            Widget::new(
                "Alerts",
                w * 0.25,
                h * 0.08,
                w * 0.5,
                140.0,
                WidgetKind::Alerts {
                    style: TextStyle { size: 48.0, bold: true, align: Align::Center, ..Default::default() },
                    background: 0x7C3AEDE6,
                    duration_secs: 6,
                    // First-message alerts are opt-in: on a busy chat they never stop.
                    kinds: ActivityKind::ALL.into_iter().filter(|k| *k != ActivityKind::FirstChat).collect(),
                    templates: BTreeMap::new(),
                    image_path: String::new(),
                },
            ),
        ],
        Template::StartingSoon => vec![
            Widget::new("Background", 0.0, 0.0, w, h, WidgetKind::Shape { fill: 0x0E0F12FF, radius: 0.0, border_color: 0, border_width: 0.0 }),
            Widget::new(
                "Title",
                0.0,
                h * 0.33,
                w,
                h * 0.12,
                WidgetKind::Text {
                    text: "Starting soon".into(),
                    style: TextStyle { size: (h * 0.08).max(12.0), bold: true, align: Align::Center, ..Default::default() },
                    background: 0,
                    padding: 0.0,
                },
            ),
            Widget::new(
                "Countdown",
                0.0,
                h * 0.5,
                w,
                h * 0.1,
                WidgetKind::Countdown {
                    target_ms: now_millis() + 5 * 60_000,
                    label: String::new(),
                    done_text: "Any moment now".into(),
                    style: TextStyle { size: (h * 0.06).max(12.0), color: 0xA78BFAFF, align: Align::Center, ..Default::default() },
                    background: 0,
                },
            ),
        ],
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OverlaySummary {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub widget_count: usize,
    pub updated_at: i64,
}

fn read(r: &rusqlite::Row) -> rusqlite::Result<(String, String, u32, u32, String, i64, i64)> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
}

fn to_overlay(t: (String, String, u32, u32, String, i64, i64)) -> CoreResult<Overlay> {
    Ok(Overlay { id: t.0, name: t.1, width: t.2, height: t.3, widgets: serde_json::from_str(&t.4)?, created_at: t.5, updated_at: t.6 })
}

const COLS: &str = "id, name, width, height, widgets, created_at, updated_at";

pub fn list(conn: &Connection) -> CoreResult<Vec<Overlay>> {
    let mut stmt = conn.prepare(&format!("SELECT {COLS} FROM overlays ORDER BY name COLLATE NOCASE"))?;
    let rows = stmt.query_map([], read)?.collect::<Result<Vec<_>, _>>()?;
    rows.into_iter().map(to_overlay).collect()
}

pub fn summaries(conn: &Connection) -> CoreResult<Vec<OverlaySummary>> {
    Ok(list(conn)?
        .into_iter()
        .map(|o| OverlaySummary { id: o.id, name: o.name, width: o.width, height: o.height, widget_count: o.widgets.len(), updated_at: o.updated_at })
        .collect())
}

pub fn get(conn: &Connection, id: &str) -> CoreResult<Overlay> {
    let row = conn.query_row(&format!("SELECT {COLS} FROM overlays WHERE id = ?1"), [id], read).optional()?;
    to_overlay(row.ok_or_else(|| CoreError::NotFound("The overlay".into()))?)
}

fn name_taken(conn: &Connection, name: &str, except: &str) -> CoreResult<bool> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM overlays WHERE name = ?1 AND id <> ?2", params![name.trim(), except], |r| r.get(0))?;
    Ok(n > 0)
}

pub fn create(conn: &Connection, name: &str, width: u32, height: u32, template: Template) -> CoreResult<Overlay> {
    validate_name(name)?;
    validate_size(width, height)?;
    if name_taken(conn, name, "")? {
        return Err(CoreError::Conflict(format!("An overlay named \"{}\" already exists.", name.trim())));
    }
    let now = now_millis();
    let o = Overlay {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.trim().into(),
        width,
        height,
        widgets: template_widgets(template, width, height),
        created_at: now,
        updated_at: now,
    };
    o.validate()?;
    conn.execute(
        "INSERT INTO overlays (id, name, width, height, widgets, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![o.id, o.name, o.width, o.height, serde_json::to_string(&o.widgets)?, now],
    )?;
    Ok(o)
}

/// Replaces name, size and widgets. Returns the stored overlay.
pub fn save(conn: &Connection, overlay: &Overlay) -> CoreResult<Overlay> {
    overlay.validate()?;
    if name_taken(conn, &overlay.name, &overlay.id)? {
        return Err(CoreError::Conflict(format!("An overlay named \"{}\" already exists.", overlay.name.trim())));
    }
    let n = conn.execute(
        "UPDATE overlays SET name = ?2, width = ?3, height = ?4, widgets = ?5, updated_at = ?6 WHERE id = ?1",
        params![overlay.id, overlay.name.trim(), overlay.width, overlay.height, serde_json::to_string(&overlay.widgets)?, now_millis()],
    )?;
    if n == 0 {
        return Err(CoreError::NotFound("The overlay".into()));
    }
    get(conn, &overlay.id)
}

pub fn duplicate(conn: &Connection, id: &str, name: &str) -> CoreResult<Overlay> {
    let src = get(conn, id)?;
    let mut o = create(conn, name, src.width, src.height, Template::Blank)?;
    o.widgets = src.widgets.into_iter().map(|w| Widget { id: uuid::Uuid::new_v4().to_string(), ..w }).collect();
    save(conn, &o)
}

/// Scene items that show this overlay, as "Scene › Item" labels.
pub fn used_by(conn: &Connection, id: &str) -> CoreResult<Vec<String>> {
    let mut stmt = conn.prepare("SELECT s.name, i.name, i.source FROM scene_items i JOIN scenes s ON s.id = i.scene_id ORDER BY s.name, i.name")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
    let mut out = Vec::new();
    for row in rows {
        let (scene, item, source) = row?;
        let v: serde_json::Value = serde_json::from_str(&source).unwrap_or_default();
        if v.get("kind").and_then(|k| k.as_str()) == Some("overlay") && v.get("overlayId").and_then(|k| k.as_str()) == Some(id) {
            out.push(format!("{scene} › {item}"));
        }
    }
    Ok(out)
}

/// Refuses while a scene still shows the overlay, so nothing silently goes blank.
pub fn delete(conn: &Connection, id: &str) -> CoreResult<()> {
    let users = used_by(conn, id)?;
    if !users.is_empty() {
        return Err(CoreError::Conflict(format!("This overlay is used in {}. Remove it from those scenes first.", users.join(", "))));
    }
    let n = conn.execute("DELETE FROM overlays WHERE id = ?1", [id])?;
    if n == 0 {
        return Err(CoreError::NotFound("The overlay".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    fn db() -> Database {
        Database::open_in_memory().unwrap()
    }

    #[test]
    fn create_save_duplicate_delete() {
        let d = db();
        let c = d.conn();
        let o = create(c, "Main", 1920, 1080, Template::ChatAndAlerts).unwrap();
        assert_eq!(o.widgets.len(), 2);
        assert!(matches!(create(c, " main ", 1920, 1080, Template::Blank), Err(CoreError::Conflict(_))));
        let mut edited = o.clone();
        edited.widgets[0].x = 10.0;
        edited.name = "Main overlay".into();
        let saved = save(c, &edited).unwrap();
        assert_eq!(saved.widgets[0].x, 10.0);
        assert_eq!(get(c, &o.id).unwrap().name, "Main overlay");
        let copy = duplicate(c, &o.id, "Copy").unwrap();
        assert_eq!(copy.widgets.len(), 2);
        assert_ne!(copy.widgets[0].id, saved.widgets[0].id);
        assert_eq!(summaries(c).unwrap().len(), 2);
        delete(c, &copy.id).unwrap();
        assert!(matches!(get(c, &copy.id), Err(CoreError::NotFound(_))));
    }

    #[test]
    fn templates_are_valid_at_many_sizes() {
        let d = db();
        for (i, (w, h)) in [(1920, 1080), (1280, 720), (3840, 2160), (720, 1280), (400, 300)].into_iter().enumerate() {
            for t in [Template::Blank, Template::ChatAndAlerts, Template::StartingSoon] {
                create(d.conn(), &format!("o{i}{t:?}"), w, h, t).unwrap();
            }
        }
    }

    #[test]
    fn validation_rejects_bad_widgets() {
        let d = db();
        let base = create(d.conn(), "V", 1920, 1080, Template::Blank).unwrap();
        let with = |k: WidgetKind| {
            let mut o = base.clone();
            o.widgets = vec![Widget::new("W", 0.0, 0.0, 100.0, 100.0, k)];
            o.validate()
        };
        assert!(with(WidgetKind::Text { text: "x".repeat(2001), style: TextStyle::default(), background: 0, padding: 0.0 }).is_err());
        assert!(with(WidgetKind::Text { text: "Hi".into(), style: TextStyle::sized(2.0), background: 0, padding: 0.0 }).is_err());
        // Just added, no file chosen yet: the rest of the overlay must still save.
        assert!(with(WidgetKind::Image { path: String::new(), fit: ImageFit::Contain }).is_ok());
        assert!(with(WidgetKind::Image { path: "relative.png".into(), fit: ImageFit::Contain }).is_err());
        let abs = if cfg!(windows) { "C:\\x\\a.exe" } else { "/x/a.exe" };
        assert!(with(WidgetKind::Image { path: abs.into(), fit: ImageFit::Contain }).is_err());
        assert!(with(WidgetKind::Goal { title: "G".into(), current: 1.0, target: 0.0, style: TextStyle::default(), bar_color: 0, track_color: 0 }).is_err());
        assert!(with(WidgetKind::RecentEvents { style: TextStyle::default(), background: 0, max_items: 5, kinds: vec![] }).is_err());
        assert!(with(WidgetKind::ViewerCount { label: String::new(), platform: "myspace".into(), style: TextStyle::default(), background: 0 }).is_err());
        assert!(with(WidgetKind::Custom { html: "x".repeat(MAX_CUSTOM_CODE + 1), css: String::new(), js: String::new() }).is_err());
        let err = with(WidgetKind::ChatBox { style: TextStyle::default(), max_lines: 0, hide_after_secs: 0, show_platform: false, hide_commands: false, background: 0, padding: 0.0 })
            .unwrap_err()
            .to_string();
        assert!(err.starts_with("W:"), "{err}");

        let mut o = base.clone();
        let w = Widget::new("A", 0.0, 0.0, 10.0, 10.0, WidgetKind::Shape { fill: 0xFF0000FF, radius: 0.0, border_color: 0, border_width: 0.0 });
        o.widgets = vec![w.clone(), w.clone()];
        assert!(o.validate().is_err(), "duplicate ids");
        o.widgets = vec![Widget { width: f32::NAN, ..w.clone() }];
        assert!(o.validate().is_err());
        o.widgets = vec![Widget { opacity: 1.5, ..w }];
        assert!(o.validate().is_err());
    }

    #[test]
    fn overlay_in_a_scene_cannot_be_deleted() {
        let mut d = db();
        let o = create(d.conn(), "Used", 1920, 1080, Template::Blank).unwrap();
        let c = d.conn_mut();
        c.execute("INSERT INTO scene_collections (id, name, created_at, updated_at) VALUES ('c', 'C', 0, 0)", []).unwrap();
        c.execute("INSERT INTO scenes (id, collection_id, name, position, created_at, updated_at) VALUES ('s', 'c', 'Live', 0, 0, 0)", []).unwrap();
        let src = serde_json::to_string(&crate::media::SourceSpec::Overlay { overlay_id: o.id.clone() }).unwrap();
        c.execute("INSERT INTO scene_items (id, scene_id, name, source, transform, position) VALUES ('i', 's', 'Alerts', ?1, '{}', 0)", [src]).unwrap();
        assert_eq!(used_by(c, &o.id).unwrap(), vec!["Live › Alerts".to_string()]);
        let err = delete(c, &o.id).unwrap_err();
        assert!(matches!(err, CoreError::Conflict(_)) && err.to_string().contains("Live › Alerts"));
    }

    #[test]
    fn activity_text_and_wire_format() {
        let a = Activity { kind: ActivityKind::Follow, platform: "twitch".into(), user: "Ana".into(), amount: String::new(), message: String::new(), at_ms: 0 };
        assert_eq!(a.render(ActivityKind::Subscribe.default_template()), "Ana subscribed");
        let b = Activity { kind: ActivityKind::Cheer, amount: "100 bits".into(), ..a };
        assert_eq!(b.render(ActivityKind::Cheer.default_template()), "Ana cheered 100 bits");

        let w = Widget::new("Chat", 0.0, 0.0, 10.0, 10.0, WidgetKind::ChatBox { style: TextStyle::default(), max_lines: 5, hide_after_secs: 30, show_platform: true, hide_commands: true, background: 0, padding: 4.0 });
        let v = serde_json::to_value(&w).unwrap();
        assert_eq!(v["kind"]["type"], "chatBox");
        assert_eq!(v["kind"]["maxLines"], 5);
        assert_eq!(v["kind"]["hideAfterSecs"], 30);
        let back: Widget = serde_json::from_value(v).unwrap();
        assert_eq!(back, w);
        let partial: Widget = serde_json::from_str(r#"{"id":"1","name":"T","x":0,"y":0,"width":5,"height":5,"kind":{"type":"text","text":"hi"}}"#).unwrap();
        assert!(partial.visible && partial.opacity == 1.0);
    }
}
