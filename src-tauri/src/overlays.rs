//! Overlay runtime: live data → renderers → engine layers and browser sources.
//!
//! - The hub collects chat, alerts, viewer counts and the points leaderboard.
//! - One render thread redraws only overlays someone is showing (a scene
//!   layer, a browser source or the editor), only the widgets that changed,
//!   and sleeps until something happens or an animation, clock or watched
//!   file is due. With nothing on screen it doesn't wake at all.
//! - A local server (127.0.0.1 only, with a per-install key) serves each
//!   overlay to browser sources in OBS, Meld, vMix… and to the editor preview.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use rogue_studio_core::bot::loyalty;
use rogue_studio_core::media::OverlayPicture;
use rogue_studio_core::now_millis;
use rogue_studio_core::overlays::{self, Activity, ActivityKind, Overlay, WidgetKind};
use rogue_studio_core::secrets::{SecretKey, SecretString};
use rogue_studio_overlay::{Area, ChatLine, Fonts, Frame, LiveState, Renderer, add_area};
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, watch};

use crate::state::AppState;

/// First port tried for the browser-source server; the next 20 are tried if busy.
pub const DEFAULT_PORT: u16 = 7470;
/// Viewer counts older than this are dropped (connectors report every minute).
const VIEWERS_STALE_MS: i64 = 180_000;
/// An overlay the editor or a browser source asked for stays rendered this long.
const WATCH_MS: i64 = 5_000;
const LEADERBOARD_EVERY_MS: i64 = 15_000;

/// Browser sources that are further behind than this get the whole picture.
const CHANGES_KEPT: usize = 32;
/// While nobody sees an overlay its alert queue still runs, this coarsely.
const UNSEEN_MS: i64 = 250;

/// Changed areas sent to a browser source, ready to write to its socket.
struct Patch {
    since: u64,
    version: u64,
    bytes: Arc<Vec<u8>>,
}

struct Entry {
    renderer: Renderer,
    frame: Option<Frame>,
    png: Option<(u64, Arc<Vec<u8>>)>,
    patch: Option<Patch>,
    /// What each recent version changed, newest last.
    changes: VecDeque<Vec<Area>>,
    version: u64,
    dirty: bool,
    wake: Option<i64>,
}

/// Wakes the render thread. A ring is never lost, and ringing takes no lock
/// that anything else holds for long, so the engine may ring it too.
#[derive(Default)]
pub struct Bell {
    rung: Mutex<bool>,
    cv: Condvar,
}

impl Bell {
    pub fn ring(&self) {
        *lock(&self.rung) = true;
        self.cv.notify_all();
    }

    fn wait(&self, timeout: Duration) {
        let (mut rung, _) = self.cv.wait_timeout_while(lock(&self.rung), timeout, |r| !*r).unwrap_or_else(|p| p.into_inner());
        *rung = false;
    }
}

#[derive(Default)]
struct Inner {
    live: LiveState,
    viewers: HashMap<String, (u64, i64)>,
    seen_chatters: HashSet<String>,
    entries: HashMap<String, Entry>,
    /// Overlay id → last time the editor or a browser source asked for it.
    watched: HashMap<String, i64>,
    /// Overlay id → open browser-source frame streams.
    streams: HashMap<String, usize>,
    leaderboard_at: i64,
    data_dirty: bool,
    reload: HashSet<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub port: u16,
    /// Base address including the key, e.g. `http://127.0.0.1:7470/overlay/`.
    pub base: String,
    pub key_query: String,
}

pub struct OverlayHub {
    inner: Mutex<Inner>,
    pub bell: Arc<Bell>,
    /// Loaded when an overlay or the font list first needs them.
    fonts: Mutex<Option<Arc<Fonts>>>,
    fonts_wanted: AtomicBool,
    server: Mutex<Option<ServerInfo>>,
    server_error: Mutex<Option<String>>,
    key: Mutex<String>,
    /// Bumped whenever any overlay's picture changes (browser-source streams wait on it).
    frames: watch::Sender<u64>,
    /// JSON events for custom widgets.
    events: broadcast::Sender<String>,
}

impl Default for OverlayHub {
    fn default() -> Self {
        OverlayHub {
            inner: Mutex::new(Inner::default()),
            bell: Arc::default(),
            fonts: Mutex::new(None),
            fonts_wanted: AtomicBool::new(false),
            server: Mutex::new(None),
            server_error: Mutex::new(None),
            key: Mutex::new(String::new()),
            frames: watch::channel(0).0,
            events: broadcast::channel(256).0,
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl OverlayHub {
    fn data(&self) -> MutexGuard<'_, Inner> {
        lock(&self.inner)
    }

    fn changed(&self, mut i: MutexGuard<'_, Inner>) {
        i.data_dirty = true;
        drop(i);
        self.bell.ring();
    }

    fn emit(&self, v: serde_json::Value) {
        // Only custom widgets listen; without one there's nothing to format.
        if self.events.receiver_count() > 0 {
            let _ = self.events.send(v.to_string());
        }
    }

    pub fn server_info(&self) -> Option<ServerInfo> {
        lock(&self.server).clone()
    }

    pub fn server_error(&self) -> Option<String> {
        lock(&self.server_error).clone()
    }

    pub fn font_families(&self) -> Vec<String> {
        let loaded = lock(&self.fonts).clone();
        if loaded.is_none() && !self.fonts_wanted.swap(true, Ordering::Relaxed) {
            self.bell.ring();
        }
        loaded.map(|f| f.families()).unwrap_or_default()
    }

    // ---------------------------------------------------------- live data

    /// A chat message from a platform. Returns a first-chat alert for people
    /// seen for the first time since Rogue Studio started.
    pub fn on_chat(&self, platform: &str, user_id: &str, id: &str, user: &str, text: &str) -> Option<Activity> {
        let now = now_millis();
        let mut i = self.data();
        i.live.push_chat(ChatLine { id: id.into(), platform: platform.into(), user: user.into(), text: text.into(), at_ms: now });
        let first = i.seen_chatters.insert(format!("{platform}:{user_id}"));
        self.changed(i);
        self.emit(json!({ "type": "chat", "data": { "id": id, "platform": platform, "user": user, "text": text } }));
        first.then(|| Activity { kind: ActivityKind::FirstChat, platform: platform.into(), user: user.into(), amount: String::new(), message: text.into(), at_ms: now })
    }

    pub fn on_chat_removed(&self, id: &str) {
        let mut i = self.data();
        if i.live.remove_chat(id) {
            self.changed(i);
            self.emit(json!({ "type": "chatDeleted", "data": { "id": id } }));
        }
    }

    pub fn on_activity(&self, a: Activity) {
        let mut i = self.data();
        for e in i.entries.values_mut() {
            if e.renderer.push_activity(&a) {
                e.dirty = true;
            }
        }
        i.live.push_event(a.clone());
        self.changed(i);
        self.emit(json!({ "type": "activity", "data": { "kind": a.kind, "platform": a.platform, "user": a.user, "amount": a.amount, "message": a.message, "text": a.render(a.kind.default_template()) } }));
    }

    /// Data a plugin sends to its widgets (custom code widgets get it as a "plugin" event).
    pub fn plugin_data(&self, plugin: &str, widget: &str, data: serde_json::Value) {
        self.emit(json!({ "type": "plugin", "data": { "plugin": plugin, "widget": widget, "data": data } }));
    }

    /// Automation variables changed (shown in text widgets as `{var.NAME}`).
    pub fn on_vars(&self, vars: std::collections::BTreeMap<String, String>) {
        let mut i = self.data();
        if i.live.vars != vars {
            i.live.vars = vars;
            self.changed(i);
        }
    }

    /// The latest heart rate, or `None` when readings stopped.
    pub fn on_heart_rate(&self, bpm: Option<u32>) {
        let mut i = self.data();
        if i.live.heart_rate != bpm {
            i.live.heart_rate = bpm;
            self.changed(i);
            self.emit(json!({ "type": "heartRate", "data": { "bpm": bpm } }));
        }
    }

    /// Charity totals as text: (raised, goal).
    pub fn on_charity(&self, totals: Option<(String, String)>) {
        let mut i = self.data();
        if i.live.charity != totals {
            i.live.charity = totals;
            self.changed(i);
        }
    }

    /// Shows a workflow's text on one Alerts widget. False when the overlay
    /// isn't on screen anywhere, so nobody could see it.
    pub fn show_alert(&self, overlay_id: &str, widget_id: &str, a: Activity) -> bool {
        let mut i = self.data();
        let shown = match i.entries.get_mut(overlay_id) {
            Some(e) => {
                let ok = e.renderer.push_to(widget_id, a);
                e.dirty |= ok;
                ok
            }
            None => false,
        };
        self.changed(i);
        shown
    }

    pub fn on_viewers(&self, platform: &str, n: Option<u64>) {
        let mut i = self.data();
        match n {
            Some(n) => {
                i.viewers.insert(platform.into(), (n, now_millis()));
            }
            None => {
                i.viewers.remove(platform);
            }
        }
        let snapshot = viewers_json(&i.viewers);
        self.changed(i);
        self.emit(json!({ "type": "viewers", "data": snapshot }));
    }

    /// Test alert on one overlay (or every loaded one).
    pub fn test_alert(&self, overlay_id: Option<&str>, kind: ActivityKind) {
        let a = rogue_studio_overlay::test_activity(kind, now_millis());
        let mut i = self.data();
        for (id, e) in i.entries.iter_mut() {
            if overlay_id.is_none_or(|o| o == id) && e.renderer.push_activity(&a) {
                e.dirty = true;
            }
        }
        self.changed(i);
        self.emit(json!({ "type": "activity", "data": { "kind": a.kind, "platform": "test", "user": a.user, "amount": a.amount, "message": "", "text": a.render(a.kind.default_template()), "test": true } }));
    }

    pub fn clear_alerts(&self) {
        let mut i = self.data();
        for e in i.entries.values_mut() {
            e.renderer.clear_alerts();
            e.dirty = true;
        }
        self.changed(i);
    }

    /// The overlay was saved: use the new layout.
    pub fn overlay_saved(&self, o: &Overlay) {
        let mut i = self.data();
        if let Some(e) = i.entries.get_mut(&o.id) {
            e.renderer.set_overlay(o.clone());
            e.dirty = true;
        }
        self.changed(i);
        self.emit(json!({ "type": "layout", "data": { "id": o.id } }));
    }

    pub fn overlay_deleted(&self, id: &str) {
        let mut i = self.data();
        i.entries.remove(id);
        i.watched.remove(id);
        drop(i);
        self.emit(json!({ "type": "layout", "data": { "id": id } }));
    }

    /// The editor or a browser source wants this overlay drawn now.
    pub fn watch(&self, id: &str) -> u64 {
        let mut i = self.data();
        let fresh = !i.entries.contains_key(id) && !i.watched.contains_key(id);
        i.watched.insert(id.to_string(), now_millis());
        let v = i.entries.get(id).map(|e| e.version).unwrap_or(0);
        if fresh {
            i.reload.insert(id.to_string());
            drop(i);
            self.bell.ring();
        }
        v
    }

    fn png(&self, id: &str) -> Option<Arc<Vec<u8>>> {
        let mut i = self.data();
        let e = i.entries.get_mut(id)?;
        if let Some((v, png)) = &e.png
            && *v == e.version
        {
            return Some(png.clone());
        }
        let frame = e.frame.clone()?;
        let version = e.version;
        drop(i);
        let png = Arc::new(frame.png());
        let mut i = self.data();
        if let Some(e) = i.entries.get_mut(id)
            && e.version == version
        {
            e.png = Some((version, png.clone()));
        }
        Some(png)
    }

    fn version(&self, id: &str) -> u64 {
        self.data().entries.get(id).map(|e| e.version).unwrap_or(0)
    }

    /// What changed since `since` (0: everything), and the version it leads to.
    ///
    /// All numbers are little-endian u32: part count, overlay width, overlay
    /// height; then for each part its PNG's length, x, y and the PNG.
    fn patch(&self, id: &str, since: u64) -> Option<(u64, Arc<Vec<u8>>)> {
        let i = self.data();
        let e = i.entries.get(id)?;
        let (version, frame) = (e.version, e.frame.clone()?);
        if version == since {
            return None;
        }
        if let Some(p) = e.patch.as_ref().filter(|p| (p.since, p.version) == (since, version)) {
            return Some((version, p.bytes.clone()));
        }
        let behind = version.saturating_sub(since) as usize;
        let areas = if since == 0 || since > version || behind > e.changes.len() {
            vec![Area { x0: 0, y0: 0, x1: frame.width, y1: frame.height }]
        } else {
            let mut all = Vec::new();
            e.changes.iter().rev().take(behind).flatten().for_each(|&a| add_area(&mut all, a));
            all
        };
        drop(i);
        let mut out = Vec::new();
        let put = |out: &mut Vec<u8>, n: u32| out.extend_from_slice(&n.to_le_bytes());
        for n in [areas.len() as u32, frame.width, frame.height] {
            put(&mut out, n);
        }
        for a in areas {
            let png = frame.png_of(a);
            for n in [png.len() as u32, a.x0, a.y0] {
                put(&mut out, n);
            }
            out.extend_from_slice(&png);
        }
        let bytes = Arc::new(out);
        if let Some(e) = self.data().entries.get_mut(id) {
            e.patch = Some(Patch { since, version, bytes: bytes.clone() });
        }
        Some((version, bytes))
    }
}

fn viewers_json(v: &HashMap<String, (u64, i64)>) -> serde_json::Value {
    let per: serde_json::Map<String, serde_json::Value> = v.iter().map(|(k, (n, _))| (k.clone(), json!(n))).collect();
    json!({ "total": v.values().map(|(n, _)| n).sum::<u64>(), "platforms": per })
}

// ------------------------------------------------------------- render thread

pub fn init(app: &AppHandle) {
    let handle = app.clone();
    let _ = std::thread::Builder::new().name("overlay-render".into()).spawn(move || render_loop(handle));
    let handle = app.clone();
    tauri::async_runtime::spawn(async move { serve(handle).await });
}

fn needs_leaderboard(o: &Overlay) -> bool {
    o.widgets.iter().any(|w| w.visible && matches!(w.kind, WidgetKind::Leaderboard { .. }))
}

fn render_loop(app: AppHandle) {
    let hub = app.state::<OverlayHub>();
    let state = app.state::<AppState>();
    let mut fonts: Option<Arc<Fonts>> = None;
    loop {
        let now = now_millis();
        let engine = state.engine();
        let in_scenes: HashSet<String> = engine.active_overlays().into_iter().collect();
        let program_seen = engine.picture_in_use();
        let mut i = hub.data();
        i.watched.retain(|_, t| now - *t < WATCH_MS);
        let on_screen: HashSet<String> = i.streams.iter().filter(|(_, n)| **n > 0).map(|(k, _)| k.clone()).chain(i.watched.keys().cloned()).collect();
        let demand: HashSet<String> = in_scenes.iter().cloned().chain(on_screen.iter().cloned()).collect();
        // Renderers nobody shows are dropped (alert queues with them).
        i.entries.retain(|id, _| demand.contains(id));
        if demand.is_empty() && !hub.fonts_wanted.load(Ordering::Relaxed) {
            drop(i);
            // Held while waiting, it would keep the engine from shutting down.
            drop(engine);
            hub.bell.wait(Duration::from_secs(3600));
            continue;
        }
        let fonts = match &fonts {
            Some(f) => f.clone(),
            None => {
                drop(i);
                // Scanning system fonts can take a moment, so only when needed.
                let f = Fonts::with_system_fonts();
                *lock(&hub.fonts) = Some(f.clone());
                hub.fonts_wanted.store(false, Ordering::Relaxed);
                fonts = Some(f.clone());
                i = hub.data();
                f
            }
        };
        hub.fonts_wanted.store(false, Ordering::Relaxed);
        // Load renderers for overlays newly in demand, and reload on request.
        let reload: Vec<String> = i.reload.drain().collect();
        let missing: Vec<String> = demand.iter().filter(|id| !i.entries.contains_key(*id) || reload.contains(id)).cloned().collect();
        if !missing.is_empty() {
            drop(i);
            let loaded: Vec<Overlay> = missing.iter().filter_map(|id| state.with_db(|db| overlays::get(db.conn(), id)).ok()).collect();
            i = hub.data();
            for o in loaded {
                let id = o.id.clone();
                match i.entries.get_mut(&id) {
                    Some(e) => {
                        e.renderer.set_overlay(o);
                        e.dirty = true;
                    }
                    None => {
                        let e = Entry { renderer: Renderer::new(fonts.clone(), o), frame: None, png: None, patch: None, changes: VecDeque::new(), version: 0, dirty: true, wake: None };
                        i.entries.insert(id, e);
                    }
                }
            }
        }
        // Stale viewer counts disappear rather than freeze.
        let before = i.viewers.len();
        i.viewers.retain(|_, (_, at)| now - *at < VIEWERS_STALE_MS);
        if i.viewers.len() != before {
            i.data_dirty = true;
        }
        let has_board = i.entries.values().any(|e| needs_leaderboard(e.renderer.overlay()));
        if has_board && now - i.leaderboard_at >= LEADERBOARD_EVERY_MS {
            i.leaderboard_at = now;
            drop(i);
            let board = state.with_db(|db| loyalty::leaderboard(db.conn(), None, 25)).unwrap_or_default();
            i = hub.data();
            let board: Vec<(String, i64)> = board.into_iter().map(|b| (if b.display_name.is_empty() { b.login } else { b.display_name }, b.points)).collect();
            if board != i.live.leaderboard {
                i.live.leaderboard = board;
                i.data_dirty = true;
            }
        }
        let data_dirty = std::mem::take(&mut i.data_dirty);
        let (mut pushed, mut next) = (false, i64::MAX);
        // Watched overlays have to be let go in time, clocks for data that
        // changes on its own have to be looked at.
        if !i.watched.is_empty() {
            next = now + 1_000;
        } else if has_board || !i.viewers.is_empty() {
            next = now + LEADERBOARD_EVERY_MS;
        }
        let Inner { live, viewers, entries, .. } = &mut *i;
        if data_dirty {
            live.viewers = viewers.iter().map(|(k, (n, _))| (k.clone(), *n)).collect();
        }
        for (id, e) in entries.iter_mut() {
            let seen = on_screen.contains(id) || (program_seen && in_scenes.contains(id));
            if !seen {
                // Drawn when someone looks again; alerts still come and go.
                e.dirty = true;
                e.wake = e.renderer.next_wake(live, now).map(|w| w.max(now + UNSEEN_MS));
            } else {
                if (e.dirty || data_dirty || e.wake.is_some_and(|w| w <= now))
                    && let Some(c) = e.renderer.update(live, now)
                {
                    let f = &c.frame;
                    engine.push_overlay_frame(id, &OverlayPicture { width: f.width, height: f.height, rgba: f.rgba.clone(), parts: c.parts, changed: c.areas.clone() });
                    e.frame = Some(c.frame);
                    e.version += 1;
                    e.changes.push_back(c.areas);
                    if e.changes.len() > CHANGES_KEPT {
                        e.changes.pop_front();
                    }
                    pushed = true;
                }
                e.dirty = false;
                e.wake = e.renderer.next_wake(live, now);
            }
            next = next.min(e.wake.unwrap_or(i64::MAX));
        }
        drop(i);
        if pushed {
            hub.frames.send_modify(|v| *v += 1);
        }
        drop(engine);
        hub.bell.wait(Duration::from_millis((next.saturating_sub(now_millis())).clamp(1, 3_600_000) as u64));
    }
}

// --------------------------------------------------------- browser sources

fn overlay_key(state: &AppState) -> String {
    let k = SecretKey::new("overlay/key").expect("static key");
    if let Ok(Some(v)) = state.secrets.get(&k)
        && v.expose_secret().len() >= 32
    {
        return v.expose_secret().to_string();
    }
    // Two v4 UUIDs come from the OS random generator: 244 random bits.
    let fresh = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    if let Err(e) = state.secrets.set(&k, &SecretString::new(fresh.clone())) {
        tracing::warn!(error = %e, "overlay key could not be saved; browser-source addresses change on restart");
    }
    fresh
}

async fn serve(app: AppHandle) {
    let (state, hub) = (app.state::<AppState>(), app.state::<OverlayHub>());
    let key = overlay_key(&state);
    *lock(&hub.key) = key.clone();
    let mut listener = None;
    for port in DEFAULT_PORT..DEFAULT_PORT + 20 {
        if let Ok(l) = TcpListener::bind(("127.0.0.1", port)).await {
            listener = Some((l, port));
            break;
        }
    }
    let Some((listener, port)) = listener else {
        *lock(&hub.server_error) = Some(format!("Ports {DEFAULT_PORT}–{} are all in use, so browser sources can't load overlays.", DEFAULT_PORT + 19));
        return;
    };
    tracing::info!(port, "overlay server listening on 127.0.0.1");
    *lock(&hub.server) = Some(ServerInfo { port, base: format!("http://127.0.0.1:{port}/overlay/"), key_query: format!("key={key}") });
    loop {
        let Ok((sock, _)) = listener.accept().await else { continue };
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let _ = handle_conn(app, sock, port).await;
        });
    }
}

struct Request {
    method: String,
    path: String,
    query: HashMap<String, String>,
    host: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

/// Webhook bodies are small JSON documents.
const MAX_BODY: usize = 64 * 1024;

async fn read_request(sock: &mut TcpStream) -> Option<Request> {
    let mut buf = Vec::with_capacity(1024);
    let mut tmp = [0u8; 4096];
    let head_end = loop {
        let n = tokio::time::timeout(Duration::from_secs(10), sock.read(&mut tmp)).await.ok()?.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p + 4;
        }
        if buf.len() > 16 * 1024 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.lines();
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_string();
    if method != "GET" && method != "POST" {
        return None;
    }
    let target = first.next()?;
    let (path, q) = target.split_once('?').unwrap_or((target, ""));
    let query = q
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let headers: HashMap<String, String> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).collect();
    let host = headers.get("host").cloned().unwrap_or_default();
    let mut body = buf[head_end..].to_vec();
    if method == "POST" {
        let len: usize = headers.get("content-length").and_then(|v| v.parse().ok())?;
        if len > MAX_BODY {
            return None;
        }
        while body.len() < len {
            let n = tokio::time::timeout(Duration::from_secs(10), sock.read(&mut tmp)).await.ok()?.ok()?;
            if n == 0 {
                return None;
            }
            body.extend_from_slice(&tmp[..n]);
        }
        body.truncate(len);
    }
    Some(Request { method, path: path.to_string(), query, host, headers, body })
}

pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub(crate) async fn respond(sock: &mut TcpStream, status: &str, ctype: &str, extra: &str, body: &[u8]) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n{extra}Connection: close\r\n\r\n",
        body.len()
    );
    sock.write_all(head.as_bytes()).await?;
    sock.write_all(body).await
}

/// `*` only covers web addresses; the editor's preview is framed by the app
/// itself, which is `tauri:` on macOS and Linux.
const PAGE_CSP: &str = "Content-Security-Policy: default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self'; connect-src 'self'; frame-src 'self'; frame-ancestors * tauri:\r\n";
const WIDGET_CSP: &str = "Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:\r\n";

async fn handle_conn(app: AppHandle, mut sock: TcpStream, port: u16) -> std::io::Result<()> {
    let Some(req) = read_request(&mut sock).await else { return Ok(()) };
    // Only this machine, by its loopback name (blocks DNS-rebinding pages).
    if req.host != format!("127.0.0.1:{port}") && req.host != format!("localhost:{port}") {
        return respond(&mut sock, "403 Forbidden", "text/plain", "", b"Forbidden").await;
    }
    if req.method == "POST" {
        // Webhooks prove themselves with their own signature, not the overlay key.
        let parts: Vec<&str> = req.path.trim_matches('/').split('/').collect();
        let (status, msg) = match parts.as_slice() {
            ["hook", id] => crate::automation::webhook(&app, id, req.headers.get("x-rogue-timestamp").map(String::as_str), req.headers.get("x-rogue-signature").map(String::as_str), &req.body),
            _ => (404, "Not found".into()),
        };
        let line = match status {
            202 => "202 Accepted",
            401 => "401 Unauthorized",
            404 => "404 Not Found",
            409 => "409 Conflict",
            _ => "503 Service Unavailable",
        };
        return respond(&mut sock, line, "text/plain; charset=utf-8", "", msg.as_bytes()).await;
    }
    if req.path == "/streamdeck" {
        // Paired controllers prove themselves with their own token.
        return crate::streamdeck::serve(app, sock, &req.headers).await;
    }
    let hub = app.state::<OverlayHub>();
    let key = lock(&hub.key).clone();
    if !req.query.get("key").is_some_and(|k| same(k, &key)) {
        return respond(&mut sock, "403 Forbidden", "text/plain; charset=utf-8", "", "This overlay address is missing its key. Copy it again from Rogue Studio › Overlays.".as_bytes()).await;
    }
    let parts: Vec<&str> = req.path.trim_matches('/').split('/').collect();
    let state = app.state::<AppState>();
    match parts.as_slice() {
        ["overlay", id] => {
            let exists = state.with_db(|db| overlays::get(db.conn(), id)).is_ok();
            if !exists {
                return respond(&mut sock, "404 Not Found", "text/plain; charset=utf-8", "", "This overlay was deleted in Rogue Studio.".as_bytes()).await;
            }
            respond(&mut sock, "200 OK", "text/html; charset=utf-8", PAGE_CSP, PAGE_HTML.as_bytes()).await
        }
        ["overlay", id, "layout"] => {
            let Ok(o) = state.with_db(|db| overlays::get(db.conn(), id)) else {
                return respond(&mut sock, "404 Not Found", "application/json", "", b"{}").await;
            };
            let custom: Vec<_> = o
                .widgets
                .iter()
                .filter(|w| matches!(w.kind, WidgetKind::Custom { .. }))
                .map(|w| json!({ "id": w.id, "x": w.x, "y": w.y, "width": w.width, "height": w.height, "opacity": w.opacity, "visible": w.visible }))
                .collect();
            let body = json!({ "width": o.width, "height": o.height, "custom": custom, "updatedAt": o.updated_at }).to_string();
            respond(&mut sock, "200 OK", "application/json", "", body.as_bytes()).await
        }
        ["overlay", id, "widget", wid] => {
            let Ok(o) = state.with_db(|db| overlays::get(db.conn(), id)) else {
                return respond(&mut sock, "404 Not Found", "text/plain", "", b"").await;
            };
            let Some(WidgetKind::Custom { html, css, js }) = o.widgets.iter().find(|w| w.id == *wid).map(|w| &w.kind) else {
                return respond(&mut sock, "404 Not Found", "text/plain", "", b"").await;
            };
            let doc = widget_document(html, css, js);
            respond(&mut sock, "200 OK", "text/html; charset=utf-8", WIDGET_CSP, doc.as_bytes()).await
        }
        ["overlay", id, "frame.png"] => {
            hub.watch(id);
            for _ in 0..40 {
                if let Some(png) = hub.png(id) {
                    return respond(&mut sock, "200 OK", "image/png", "", &png).await;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            respond(&mut sock, "503 Service Unavailable", "text/plain", "", b"Not drawn yet").await
        }
        // Overlay pages use "patches"; "frames" is a plain live image for
        // anything that can show one.
        ["overlay", id, "frames" | "patches"] => {
            let id = id.to_string();
            *hub.data().streams.entry(id.clone()).or_default() += 1;
            hub.bell.ring();
            let r = if parts[2] == "patches" { stream_patches(&hub, &mut sock, &id).await } else { stream_frames(&hub, &mut sock, &id).await };
            if let Some(n) = hub.data().streams.get_mut(&id) {
                *n = n.saturating_sub(1);
            }
            hub.bell.ring();
            r
        }
        ["overlay", id, "events"] => {
            let mut rx = hub.events.subscribe();
            sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: keep-alive\r\n\r\nretry: 2000\n\n").await?;
            let hello = json!({ "type": "viewers", "data": viewers_json(&hub.data().viewers) });
            sock.write_all(format!("data: {hello}\n\n").as_bytes()).await?;
            let heart = json!({ "type": "heartRate", "data": { "bpm": hub.data().live.heart_rate } });
            sock.write_all(format!("data: {heart}\n\n").as_bytes()).await?;
            loop {
                tokio::select! {
                    m = rx.recv() => match m {
                        Ok(m) => {
                            let v: serde_json::Value = serde_json::from_str(&m).unwrap_or_default();
                            // Layout changes only matter to the overlay that changed.
                            if v["type"] == "layout" && v["data"]["id"] != *id { continue; }
                            sock.write_all(format!("data: {m}\n\n").as_bytes()).await?;
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(_) => return Ok(()),
                    },
                    _ = tokio::time::sleep(Duration::from_secs(15)) => sock.write_all(b": keep-alive\n\n").await?,
                }
            }
        }
        _ => respond(&mut sock, "404 Not Found", "text/plain", "", b"Not found").await,
    }
}

/// A multipart stream of PNG frames (`multipart/x-mixed-replace`), the
/// format browsers show as a live-updating image.
async fn stream_frames(hub: &OverlayHub, sock: &mut TcpStream, id: &str) -> std::io::Result<()> {
    sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=rogueframe\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n").await?;
    let mut rx = hub.frames.subscribe();
    let mut sent = 0u64;
    loop {
        let v = hub.version(id);
        if v != sent
            && let Some(png) = hub.png(id)
        {
            sent = v;
            sock.write_all(format!("--rogueframe\r\nContent-Type: image/png\r\nContent-Length: {}\r\n\r\n", png.len()).as_bytes()).await?;
            sock.write_all(&png).await?;
            sock.write_all(b"\r\n").await?;
        }
        // A closed page is noticed by the next write or by its end of the socket.
        if !next_frame(&mut rx, sock).await {
            return Ok(());
        }
    }
}

/// Waits for a new picture on any overlay. False once the reader hung up.
async fn next_frame(rx: &mut watch::Receiver<u64>, sock: &mut TcpStream) -> bool {
    let mut byte = [0u8; 16];
    tokio::select! {
        r = rx.changed() => r.is_ok(),
        r = sock.read(&mut byte) => matches!(r, Ok(n) if n > 0),
    }
}

/// Like `stream_frames`, but only the parts that changed (see
/// `OverlayHub::patch`): a heartbeat is a few kilobytes, not a whole canvas
/// to compress here and decode there. A slow reader skips ahead.
async fn stream_patches(hub: &OverlayHub, sock: &mut TcpStream, id: &str) -> std::io::Result<()> {
    sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n").await?;
    let mut rx = hub.frames.subscribe();
    let mut sent = 0u64;
    loop {
        rx.borrow_and_update();
        if let Some((v, bytes)) = hub.patch(id, sent) {
            sent = v;
            sock.write_all(&bytes).await?;
        }
        if !next_frame(&mut rx, sock).await {
            return Ok(());
        }
    }
}

const WIDGET_API: &str = r#"<script>
// Rogue Studio widget API. Rogue.on(type, fn) with type "chat", "chatDeleted",
// "activity", "viewers", "heartRate" or "*" (every event). Rogue.width / Rogue.height.
window.Rogue = { _h: {}, width: innerWidth, height: innerHeight,
  on(type, fn) { (this._h[type] = this._h[type] || []).push(fn); } };
addEventListener('resize', () => { Rogue.width = innerWidth; Rogue.height = innerHeight; });
addEventListener('message', (e) => {
  const m = e.data; if (!m || m.rogue !== 1) return;
  for (const t of [m.type, '*']) for (const f of (Rogue._h[t] || [])) { try { f(t === '*' ? m : m.data); } catch (err) { console.error(err); } }
});
</script>"#;

pub fn widget_document(html: &str, css: &str, js: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><style>html,body{{margin:0;background:transparent;overflow:hidden;width:100%;height:100%}}</style><style>{}</style>{WIDGET_API}</head><body>{html}<script>{}</script></body></html>",
        css.replace("</style", "<\\/style"),
        js.replace("</script", "<\\/script")
    )
}

/// The browser-source page: the drawn overlay as a live image, custom code
/// widgets in sandboxed frames above it, scaled to fit the source.
const PAGE_HTML: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Rogue Studio overlay</title>
<style>
html,body{margin:0;padding:0;background:transparent;overflow:hidden;width:100%;height:100%}
#c{position:absolute;left:0;top:0;transform-origin:0 0}
#f{position:absolute;left:0;top:0}
iframe{position:absolute;border:0;background:transparent;color-scheme:normal}
</style></head><body><div id="c"><canvas id="f" width="1" height="1"></canvas></div>
<script>
const q = location.search, base = location.pathname.replace(/\/$/, '');
const c = document.getElementById('c'), cv = document.getElementById('f'), g = cv.getContext('2d');
let W = 1920, H = 1080, frames = [], stamp = null;
function fit() { const s = Math.min(innerWidth / W, innerHeight / H) || 1; c.style.transform = 'scale(' + s + ')'; }
addEventListener('resize', fit);
async function layout() {
  try {
    const l = await (await fetch(base + '/layout' + q, { cache: 'no-store' })).json();
    if (l.updatedAt === stamp) return; stamp = l.updatedAt;
    W = l.width; H = l.height; c.style.width = W + 'px'; c.style.height = H + 'px'; fit();
    frames.forEach(f => f.remove()); frames = [];
    for (const w of l.custom) {
      if (!w.visible) continue;
      const f = document.createElement('iframe');
      f.setAttribute('sandbox', 'allow-scripts');
      Object.assign(f.style, { left: w.x + 'px', top: w.y + 'px', width: w.width + 'px', height: w.height + 'px', opacity: w.opacity });
      f.src = base + '/widget/' + encodeURIComponent(w.id) + q + '&t=' + l.updatedAt;
      c.appendChild(f); frames.push(f);
    }
  } catch (e) { setTimeout(layout, 2000); }
}
// The picture arrives as changed rectangles: count, width, height, then for
// each its PNG length, x, y and the PNG itself.
async function picture() {
  try {
    const rd = (await fetch(base + '/patches' + q, { cache: 'no-store' })).body.getReader();
    let have = [], size = 0;
    const need = async (n) => {
      while (size < n) { const r = await rd.read(); if (r.done) throw 0; have.push(r.value); size += r.value.length; }
      const all = new Uint8Array(size); let at = 0;
      for (const h of have) { all.set(h, at); at += h.length; }
      have = [all.subarray(n)]; size -= n;
      return all.subarray(0, n);
    };
    const u32 = async (n) => { const b = await need(4 * n), v = new DataView(b.buffer, b.byteOffset, b.length); return Array.from({ length: n }, (_, i) => v.getUint32(4 * i, true)); };
    for (;;) {
      const [n, w, h] = await u32(3), parts = [];
      for (let i = 0; i < n; i++) {
        const [len, x, y] = await u32(3);
        parts.push([await createImageBitmap(new Blob([await need(len)], { type: 'image/png' })), x, y]);
      }
      if (cv.width !== w || cv.height !== h) { cv.width = w; cv.height = h; }
      for (const [b, x, y] of parts) { g.clearRect(x, y, b.width, b.height); g.drawImage(b, x, y); b.close(); }
    }
  } catch (e) { setTimeout(picture, 2000); }
}
const es = new EventSource(base + '/events' + q);
es.onopen = () => { stamp = null; layout(); };
es.onmessage = (e) => {
  const m = JSON.parse(e.data);
  if (m.type === 'layout') { layout(); return; }
  for (const f of frames) f.contentWindow && f.contentWindow.postMessage(Object.assign({ rogue: 1 }, m), '*');
};
layout(); picture();
</script></body></html>"#;


// ------------------------------------------------------------------ commands

type CmdResult<T> = Result<T, rogue_studio_core::error::ErrorPayload>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayRuntime {
    /// `None` while starting or when no port was free (see `server_error`).
    pub server: Option<ServerInfo>,
    pub server_error: Option<String>,
    /// Installed font families (empty until the font scan finishes).
    pub fonts: Vec<String>,
    /// Canvas size of the active profile, the usual overlay size.
    pub canvas: (u32, u32),
}

#[tauri::command]
pub async fn list_overlays(state: tauri::State<'_, AppState>) -> CmdResult<Vec<overlays::OverlaySummary>> {
    state.with_db(|db| overlays::summaries(db.conn()))
}

#[tauri::command]
pub async fn get_overlay(state: tauri::State<'_, AppState>, id: String) -> CmdResult<Overlay> {
    state.with_db(|db| overlays::get(db.conn(), &id))
}

#[tauri::command]
pub async fn create_overlay(state: tauri::State<'_, AppState>, name: String, width: u32, height: u32, template: overlays::Template) -> CmdResult<Overlay> {
    state.with_db(|db| overlays::create(db.conn(), &name, width, height, template))
}

#[tauri::command]
pub async fn save_overlay(state: tauri::State<'_, AppState>, hub: tauri::State<'_, OverlayHub>, overlay: Overlay) -> CmdResult<Overlay> {
    let saved = state.with_db(|db| overlays::save(db.conn(), &overlay))?;
    hub.overlay_saved(&saved);
    Ok(saved)
}

#[tauri::command]
pub async fn duplicate_overlay(state: tauri::State<'_, AppState>, id: String, name: String) -> CmdResult<Overlay> {
    state.with_db(|db| overlays::duplicate(db.conn(), &id, &name))
}

#[tauri::command]
pub async fn delete_overlay(state: tauri::State<'_, AppState>, hub: tauri::State<'_, OverlayHub>, id: String) -> CmdResult<Vec<overlays::OverlaySummary>> {
    state.with_db(|db| overlays::delete(db.conn(), &id))?;
    hub.overlay_deleted(&id);
    state.engine().forget_overlay(&id);
    state.with_db(|db| overlays::summaries(db.conn()))
}

#[tauri::command]
pub async fn overlay_runtime(state: tauri::State<'_, AppState>, hub: tauri::State<'_, OverlayHub>) -> CmdResult<OverlayRuntime> {
    let canvas = state
        .with_db(|db| rogue_studio_core::profiles::active(db.conn()))
        .map(|p| (p.settings.video.base_width, p.settings.video.base_height))
        .unwrap_or((1920, 1080));
    Ok(OverlayRuntime { server: hub.server_info(), server_error: hub.server_error(), fonts: hub.font_families(), canvas })
}

/// The editor shows this overlay: keep it drawn. Returns its frame version.
#[tauri::command]
pub async fn overlay_watch(hub: tauri::State<'_, OverlayHub>, id: String) -> CmdResult<u64> {
    Ok(hub.watch(&id))
}

#[tauri::command]
pub async fn overlay_test_alert(hub: tauri::State<'_, OverlayHub>, overlay_id: Option<String>, kind: ActivityKind) -> CmdResult<()> {
    hub.test_alert(overlay_id.as_deref(), kind);
    Ok(())
}

#[tauri::command]
pub async fn overlay_clear_alerts(hub: tauri::State<'_, OverlayHub>) -> CmdResult<()> {
    hub.clear_alerts();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widget_code_cannot_close_its_own_tags() {
        let d = widget_document("<div id=x></div>", "b{}</style><script>", "let s='</script><b>';");
        assert!(d.contains("<\\/style><script>") && d.contains("'<\\/script><b>'"));
        assert!(d.contains("window.Rogue"));
    }

    #[test]
    fn webview_policy_allows_every_overlay_port() {
        // The editor preview frames the local server; WebKitGTK rejects a
        // wildcard port in frame-src, so each port is listed.
        let conf = include_str!("../tauri.conf.json");
        for port in DEFAULT_PORT..DEFAULT_PORT + 20 {
            assert!(conf.contains(&format!("http://127.0.0.1:{port}")), "frame-src lacks port {port}");
        }
        assert!(!conf.contains("127.0.0.1:*"));
    }

    #[test]
    fn the_app_itself_may_frame_overlays() {
        assert!(PAGE_CSP.contains("frame-ancestors * tauri:"));
    }

    #[test]
    fn browser_sources_get_only_what_changed() {
        let hub = OverlayHub::default();
        let whole = Area { x0: 0, y0: 0, x1: 64, y1: 32 };
        let (a, b) = (Area { x0: 2, y0: 2, x1: 10, y1: 6 }, Area { x0: 40, y0: 8, x1: 50, y1: 20 });
        let o = Overlay { id: "o".into(), name: "o".into(), width: 64, height: 32, widgets: vec![], created_at: 0, updated_at: 0 };
        let e = Entry {
            renderer: Renderer::new(Fonts::bundled_only(), o),
            frame: Some(Frame { width: 64, height: 32, rgba: Arc::new(vec![200; 64 * 32 * 4]) }),
            png: None,
            patch: None,
            changes: [vec![whole], vec![a], vec![b]].into(),
            version: 3,
            dirty: false,
            wake: None,
        };
        hub.data().entries.insert("o".into(), e);
        // (x, y) of each part, read back like the page does.
        let parts = |since: u64| {
            let (v, bytes) = hub.patch("o", since).unwrap();
            assert_eq!(v, 3);
            let u = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            assert_eq!((u(4), u(8)), (64, 32));
            let mut at = 12;
            let out: Vec<_> = (0..u(0))
                .map(|_| {
                    let (len, x, y) = (u(at) as usize, u(at + 4), u(at + 8));
                    assert_eq!(&bytes[at + 13..at + 16], b"PNG");
                    at += 12 + len;
                    (x, y)
                })
                .collect();
            assert_eq!(at, bytes.len());
            out
        };
        assert_eq!(parts(0), [(0, 0)], "a new page gets everything");
        assert_eq!(parts(2), [(40, 8)]);
        assert_eq!(parts(1).len(), 2, "one that missed a picture catches up");
        assert_eq!(parts(9), [(0, 0)], "so does one from before a restart");
        assert!(hub.patch("o", 3).is_none(), "nothing new");
        hub.data().entries.get_mut("o").unwrap().changes.pop_front();
        hub.data().entries.get_mut("o").unwrap().changes.pop_front();
        assert_eq!(parts(1), [(0, 0)], "too far behind");
    }

    #[test]
    fn a_bell_rung_early_is_not_missed() {
        let bell = Bell::default();
        bell.ring();
        let t = std::time::Instant::now();
        bell.wait(Duration::from_secs(5));
        assert!(t.elapsed() < Duration::from_secs(1));
        bell.wait(Duration::from_millis(30));
        assert!(t.elapsed() >= Duration::from_millis(30), "one ring, one wake");
    }

    #[test]
    fn key_comparison() {
        assert!(same("abc", "abc"));
        assert!(!same("abc", "abd") && !same("abc", "ab"));
    }

    #[test]
    fn first_chat_once_per_person() {
        let hub = OverlayHub::default();
        assert!(hub.on_chat("twitch", "1", "m1", "Ana", "hi").is_some());
        assert!(hub.on_chat("twitch", "1", "m2", "Ana", "again").is_none());
        assert!(hub.on_chat("youtube", "1", "m3", "Ana", "other platform").is_some());
        hub.on_chat_removed("m2");
        assert_eq!(hub.data().live.chat.len(), 2);
        hub.on_viewers("twitch", Some(10));
        hub.on_viewers("kick", Some(5));
        assert_eq!(viewers_json(&hub.data().viewers)["total"], 15);
        hub.on_viewers("kick", None);
        assert_eq!(viewers_json(&hub.data().viewers)["total"], 10);
    }
}
