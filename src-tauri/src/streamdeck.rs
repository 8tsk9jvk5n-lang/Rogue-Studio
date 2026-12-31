//! The Stream Deck plugin's side of Rogue Studio (Milestone 10, ADR-0015).
//!
//! The plugin (`streamdeck/`) opens a websocket to the local server. The
//! first time, Rogue Studio asks the user, showing the same code the keys
//! show; after "Allow" the plugin gets a token of its own. Web pages can't
//! connect: browsers always send an Origin header, and those are refused.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rogue_studio_core::automation::{self as auto, Action, EventKind, SetOp, Toggle};
use rogue_studio_core::error::ErrorPayload;
use rogue_studio_core::integrations::{self as core, ControlClient};
use rogue_studio_core::media::RecordingState;
use rogue_studio_core::mixer;
use rogue_studio_core::scenes::{self, ItemPatch};
use rogue_studio_core::{CoreError, now_millis};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::net::TcpStream;
use tokio::sync::{Notify, oneshot, watch};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};

use crate::live::LiveState;
use crate::overlays::{respond, same};
use crate::state::AppState;

type CmdResult<T> = Result<T, ErrorPayload>;
type Ws = WebSocketStream<TcpStream>;

pub const PROTOCOL: u64 = 1;
const PLUGIN_FILE: &str = "app.roguestudio.desktop.streamDeckPlugin";
const REFRESH: Duration = Duration::from_millis(250);
/// The question disappears after this long without an answer.
const PAIR_FOR: Duration = Duration::from_secs(120);
/// Pauses between questions from a plugin that was refused.
const REFUSED_FOR_MS: i64 = 5_000;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Pairing {
    pub id: String,
    pub name: String,
    pub code: String,
}

#[derive(Default)]
struct Inner {
    pairing: Option<(Pairing, oneshot::Sender<bool>)>,
    refused: HashMap<String, i64>,
    /// Client id → open connections; `kick` ends them.
    connected: HashMap<String, usize>,
}

pub struct DeckState {
    inner: Mutex<Inner>,
    open: AtomicUsize,
    /// Rung when a controller connects.
    connected: Notify,
    /// The latest state as JSON text.
    state: watch::Sender<String>,
    /// Bumped with the id of a removed controller.
    kick: watch::Sender<String>,
}

impl Default for DeckState {
    fn default() -> Self {
        DeckState { inner: Mutex::default(), open: AtomicUsize::new(0), connected: Notify::new(), state: watch::channel(String::new()).0, kick: watch::channel(String::new()).0 }
    }
}

impl DeckState {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }
}

fn hash(token: &str) -> String {
    ring::digest::digest(&ring::digest::SHA256, token.as_bytes()).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn changed(app: &AppHandle) {
    let _ = app.emit("stream-deck-changed", ());
}

// -------------------------------------------------------------- what keys show

/// Sources that make sound, once each: the same microphone in five scenes is
/// one key. `ids` are its places in the scenes.
fn sound_sources(c: &scenes::Collection, mixer: &[scenes::SceneItem], active: &str) -> Vec<(String, Vec<String>, String, bool)> {
    let mut out: Vec<(String, Vec<String>, String, bool)> = Vec::new();
    let order = c.scenes.iter().filter(|s| s.id == active).chain(c.scenes.iter().filter(|s| s.id != active));
    // The mixer comes first: a source that's in both plays from there.
    for i in mixer.iter().chain(order.flat_map(|s| s.items.iter())).filter(|i| i.source.has_audio()) {
        let k = serde_json::to_string(&i.source).unwrap_or_default();
        match out.iter_mut().find(|(key, ..)| *key == k) {
            Some((_, ids, ..)) => ids.push(i.id.clone()),
            // The active scene comes first, so its state is the one shown.
            None => out.push((k, vec![i.id.clone()], i.name.clone(), i.audio.muted)),
        }
    }
    out
}

/// What the last look at the app found, so an unchanged app costs one cheap
/// query per look instead of reading every scene.
#[derive(Default)]
struct Seen {
    recording_since: Option<i64>,
    now: Option<Now>,
    db_changes: Option<i64>,
    /// The parts that come from the database.
    saved: serde_json::Map<String, Value>,
}

/// The parts that change without the database.
#[derive(PartialEq, Clone)]
struct Now {
    live: bool,
    live_since: Option<i64>,
    recording_since: Option<i64>,
    heart_rate: Option<u32>,
}

/// The state keys show, or `None` when nothing changed since last time.
fn snapshot(app: &AppHandle, seen: &mut Seen) -> Option<Value> {
    let state = app.state::<AppState>();
    let rec = state.engine().recording_stats();
    let recording = matches!(rec.state, RecordingState::Recording);
    seen.recording_since = match (recording, seen.recording_since) {
        (true, None) => Some(now_millis() - rec.duration_ms as i64),
        (true, t) => t,
        (false, _) => None,
    };
    let (live, live_since) = app.try_state::<LiveState>().map(|l| crate::live::on_air(&l)).unwrap_or((false, None));
    let now = Now { live, live_since, recording_since: seen.recording_since, heart_rate: crate::integrations::heart_rate(app) };
    let changes = state.with_db(|db| db.changes()).ok()?;
    if seen.db_changes == Some(changes) && seen.now.as_ref() == Some(&now) {
        return None;
    }
    if seen.db_changes != Some(changes) {
        let s = crate::commands::scenes_state_with(&state, false, false).ok()?;
        let mut vars: Vec<(String, String)> = state.with_db(|db| auto::vars(db.conn())).unwrap_or_default().into_iter().collect();
        vars.sort();
        let workflows: Vec<Value> = state.with_db(|db| auto::list(db.conn())).unwrap_or_default().iter().map(|w| json!({ "id": w.id, "name": w.name })).collect();
        let sources: Vec<Value> = sound_sources(&s.collection, &s.mixer, &s.active_scene_id).into_iter().map(|(_, ids, name, muted)| json!({ "ids": ids, "name": name, "muted": muted })).collect();
        let saved = json!({
            "type": "state",
            "scene": s.active_scene_id,
            "scenes": s.collection.scenes.iter().map(|x| json!({ "id": x.id, "name": x.name })).collect::<Vec<_>>(),
            "sources": sources,
            "workflows": workflows,
            "vars": vars.into_iter().map(|(k, v)| (k, Value::String(v))).collect::<serde_json::Map<_, _>>(),
        });
        let Value::Object(saved) = saved else { return None };
        seen.saved = saved;
        seen.db_changes = Some(changes);
    }
    let mut all = seen.saved.clone();
    all.insert("live".into(), json!(now.live));
    all.insert("liveSince".into(), json!(now.live_since));
    all.insert("recording".into(), json!(recording));
    all.insert("recordingSince".into(), json!(now.recording_since));
    all.insert("heartRate".into(), json!(now.heart_rate));
    seen.now = Some(now);
    Some(Value::Object(all))
}

pub fn init(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut seen = Seen::default();
        let mut t = tokio::time::interval(REFRESH);
        t.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let deck = app.state::<DeckState>();
            // No Stream Deck, no work: sleep until one connects.
            while deck.open.load(Ordering::Relaxed) == 0 {
                deck.connected.notified().await;
            }
            t.tick().await;
            if let Some(v) = snapshot(&app, &mut seen) {
                let text = v.to_string();
                deck.state.send_if_modified(|old| {
                    let new = *old != text;
                    if new {
                        *old = text;
                    }
                    new
                });
            }
        }
    });
}

// --------------------------------------------------------------- what keys do

#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum Do {
    GoLive,
    EndStream,
    StartRecording,
    StopRecording,
    SaveReplay,
    SwitchScene { scene_id: String },
    RunWorkflow { workflow_id: String },
    /// Any of the source's ids; every scene that has the source follows.
    Mute { ids: Vec<String>, muted: Toggle },
    SetVariable { name: String, op: SetOp, value: String },
}

async fn perform(app: &AppHandle, d: Do) -> Result<(), String> {
    let step = match d {
        Do::GoLive => Action::StartStream,
        Do::EndStream => Action::StopStream,
        Do::StartRecording => Action::StartRecording,
        Do::StopRecording => Action::StopRecording,
        Do::SaveReplay => Action::SaveReplay,
        Do::SwitchScene { scene_id } => Action::SwitchScene { scene_id },
        Do::SetVariable { name, op, value } => {
            if value.chars().count() > 200 {
                return Err("Values are limited to 200 characters.".into());
            }
            Action::SetVariable { name, op, value }
        }
        Do::RunWorkflow { workflow_id } => {
            if !app.state::<crate::automation::AutomationState>().workflows().iter().any(|w| w.id == workflow_id) {
                return Err("That workflow no longer exists.".into());
            }
            crate::automation::emit(app, auto::Event::new(EventKind::Manual(workflow_id)));
            return Ok(());
        }
        Do::Mute { ids, muted } => return mute(app, &ids, muted),
    };
    let r = crate::automation::act(app, &step).await;
    r.map(|_| ())
}

fn mute(app: &AppHandle, ids: &[String], muted: Toggle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let s = crate::commands::scenes_state_with(&state, false, false).map_err(|e| e.message)?;
    let (_, ids, _, now) = sound_sources(&s.collection, &s.mixer, &s.active_scene_id).into_iter().find(|(_, have, ..)| have.iter().any(|h| ids.contains(h))).ok_or("That source no longer exists.")?;
    let m = muted.apply(now);
    for id in ids {
        state
            .with_db(|db| {
                let muted = |audio| ItemPatch { audio: Some(rogue_studio_core::media::AudioProps { muted: m, ..audio }), ..Default::default() };
                if let Some(channel) = mixer::get(db.conn(), &id)? {
                    return mixer::update(db.conn(), &id, &muted(channel.audio)).map(|_| ());
                }
                let (_, item) = scenes::get_item(db.conn(), &id)?;
                scenes::update_item(db.conn(), &id, muted(item.audio)).map(|_| ())
            })
            .map_err(|e| e.message)?;
    }
    crate::commands::scenes_state_with(&state, true, false).map_err(|e| e.message)?;
    let _ = app.emit("scenes-changed", ());
    Ok(())
}

// --------------------------------------------------------------- connection

pub(crate) async fn serve(app: AppHandle, mut sock: TcpStream, headers: &HashMap<String, String>) -> std::io::Result<()> {
    if headers.contains_key("origin") {
        return respond(&mut sock, "403 Forbidden", "text/plain", "", b"Web pages can't control Rogue Studio.").await;
    }
    let wants_ws = headers.get("upgrade").is_some_and(|u| u.eq_ignore_ascii_case("websocket"));
    let Some(key) = headers.get("sec-websocket-key").filter(|_| wants_ws) else {
        return respond(&mut sock, "426 Upgrade Required", "text/plain", "Upgrade: websocket\r\n", b"This address is for the Stream Deck plugin.").await;
    };
    let accept = derive_accept_key(key.as_bytes());
    use tokio::io::AsyncWriteExt;
    sock.write_all(format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n").as_bytes()).await?;
    let limits = WebSocketConfig::default().max_message_size(Some(64 * 1024)).max_frame_size(Some(64 * 1024));
    let mut ws = WebSocketStream::from_raw_socket(sock, Role::Server, Some(limits)).await;
    let _ = talk(&app, &mut ws).await;
    let _ = ws.close(None).await;
    Ok(())
}

async fn say(ws: &mut Ws, v: Value) -> Option<()> {
    ws.send(Message::text(v.to_string())).await.ok()
}

async fn hear(ws: &mut Ws) -> Option<Value> {
    loop {
        match ws.next().await? {
            Ok(Message::Text(t)) => return serde_json::from_str(t.as_str()).ok(),
            Ok(Message::Close(_)) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect::<String>().trim().to_string()
}

async fn talk(app: &AppHandle, ws: &mut Ws) -> Option<()> {
    let hello = tokio::time::timeout(Duration::from_secs(10), hear(ws)).await.ok()??;
    let id = hello["id"].as_str().unwrap_or("").to_string();
    if hello["type"] != "hello" || !(8..=64).contains(&id.len()) || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    if hello["protocol"].as_u64() != Some(PROTOCOL) {
        return say(ws, json!({ "type": "update", "message": "Install the Stream Deck plugin again from Rogue Studio › Integrations." })).await;
    }
    let mut name = clean(hello["name"].as_str().unwrap_or(""), 60);
    if name.is_empty() {
        name = "Stream Deck".into();
    }
    let known = app.state::<AppState>().with_db(|db| core::client_hash(db.conn(), &id)).ok().flatten();
    let proven = matches!((&known, hello["token"].as_str()), (Some(h), Some(t)) if same(h, &hash(t)));
    if !proven {
        pair(app, ws, &id, &name).await?;
    }
    let deck = app.state::<DeckState>();
    let _open = Open::new(app, &id);
    let mut states = deck.state.subscribe();
    let mut kicked = deck.kick.subscribe();
    say(ws, json!({ "type": "ready", "version": env!("CARGO_PKG_VERSION") })).await?;
    // The kept text may be old: the next tick sends a fresh one.
    let first = snapshot(app, &mut Seen::default())?;
    say(ws, first).await?;
    loop {
        tokio::select! {
            m = hear(ws) => {
                let m = m?;
                match m["type"].as_str() {
                    Some("do") => {
                        let r = match serde_json::from_value::<Do>(m["do"].clone()) {
                            Ok(d) => perform(app, d).await,
                            Err(_) => Err("This key isn't set up yet.".into()),
                        };
                        say(ws, json!({ "type": "done", "id": m["id"], "ok": r.is_ok(), "error": r.err() })).await?;
                    }
                    Some("ping") => say(ws, json!({ "type": "pong" })).await?,
                    _ => {}
                }
            }
            Ok(()) = states.changed() => {
                let text = states.borrow_and_update().clone();
                if !text.is_empty() {
                    ws.send(Message::text(text)).await.ok()?;
                }
            }
            Ok(()) = kicked.changed() => {
                if *kicked.borrow_and_update() == id {
                    return say(ws, json!({ "type": "removed" })).await;
                }
            }
        }
    }
}

/// Counts an open connection for as long as it lives.
struct Open {
    app: AppHandle,
    id: String,
}

impl Open {
    fn new(app: &AppHandle, id: &str) -> Self {
        let deck = app.state::<DeckState>();
        deck.open.fetch_add(1, Ordering::Relaxed);
        deck.connected.notify_one();
        *deck.lock().connected.entry(id.to_string()).or_default() += 1;
        changed(app);
        Open { app: app.clone(), id: id.to_string() }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let deck = self.app.state::<DeckState>();
        deck.open.fetch_sub(1, Ordering::Relaxed);
        {
            let mut i = deck.lock();
            if let Some(n) = i.connected.get_mut(&self.id) {
                *n -= 1;
                if *n == 0 {
                    i.connected.remove(&self.id);
                }
            }
        }
        changed(&self.app);
    }
}

/// Asks the user. `None`: refused, timed out or disconnected.
async fn pair(app: &AppHandle, ws: &mut Ws, id: &str, name: &str) -> Option<()> {
    let deck = app.state::<DeckState>();
    let code = {
        let b = uuid::Uuid::new_v4();
        let n = u32::from_be_bytes(b.as_bytes()[..4].try_into().expect("16 bytes"));
        format!("{:04}", n % 10_000)
    };
    let (tx, rx) = oneshot::channel();
    let busy = {
        let mut i = deck.lock();
        let refused = i.refused.get(id).is_some_and(|at| now_millis() - at < REFUSED_FOR_MS);
        // One question at a time. A closed one doesn't count.
        let asking = i.pairing.as_ref().is_some_and(|(_, tx)| !tx.is_closed());
        if refused || asking {
            true
        } else {
            i.pairing = Some((Pairing { id: id.into(), name: name.into(), code: code.clone() }, tx));
            false
        }
    };
    if busy {
        say(ws, json!({ "type": "denied" })).await;
        return None;
    }
    changed(app);
    say(ws, json!({ "type": "pairing", "code": code })).await;
    let answer = tokio::select! {
        a = tokio::time::timeout(PAIR_FOR, rx) => matches!(a, Ok(Ok(true))).then_some(()),
        // It hung up while waiting.
        _ = async { while hear(ws).await.is_some() {} } => None,
    };
    {
        let mut i = deck.lock();
        if i.pairing.as_ref().is_some_and(|(p, _)| p.id == id) {
            i.pairing = None;
        }
        if answer.is_none() {
            i.refused.insert(id.into(), now_millis());
        } else {
            i.refused.remove(id);
        }
    }
    changed(app);
    if answer.is_none() {
        say(ws, json!({ "type": "denied" })).await;
        return None;
    }
    // Two v4 UUIDs come from the OS random generator: 244 random bits.
    let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    let saved = app.state::<AppState>().with_db(|db| core::add_client(db.conn(), id, name, &hash(&token)));
    if saved.is_err() {
        say(ws, json!({ "type": "denied" })).await;
        return None;
    }
    tracing::info!(name, "a Stream Deck was paired");
    say(ws, json!({ "type": "paired", "token": token })).await
}

// ----------------------------------------------------------------- commands

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControllerView {
    #[serde(flatten)]
    pub client: ControlClient,
    pub connected: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamDeckOverview {
    pub controllers: Vec<ControllerView>,
    pub pairing: Option<Pairing>,
    /// The Stream Deck app exists for Windows and macOS only.
    pub supported: bool,
}

fn overview(state: &AppState, deck: &DeckState) -> CmdResult<StreamDeckOverview> {
    let clients = state.with_db(|db| core::clients(db.conn()))?;
    let i = deck.lock();
    Ok(StreamDeckOverview {
        controllers: clients.into_iter().map(|c| ControllerView { connected: i.connected.contains_key(&c.id), client: c }).collect(),
        pairing: i.pairing.as_ref().map(|(p, _)| p.clone()),
        supported: cfg!(any(windows, target_os = "macos")),
    })
}

#[tauri::command]
pub async fn get_stream_deck(state: State<'_, AppState>, deck: State<'_, DeckState>) -> CmdResult<StreamDeckOverview> {
    overview(&state, &deck)
}

#[tauri::command]
pub async fn answer_pairing(state: State<'_, AppState>, deck: State<'_, DeckState>, id: String, allow: bool) -> CmdResult<StreamDeckOverview> {
    let pending = {
        let mut i = deck.lock();
        if i.pairing.as_ref().is_some_and(|(p, _)| p.id == id) { i.pairing.take() } else { None }
    };
    if let Some((_, tx)) = pending {
        let _ = tx.send(allow);
    }
    overview(&state, &deck)
}

#[tauri::command]
pub async fn remove_controller(state: State<'_, AppState>, deck: State<'_, DeckState>, id: String) -> CmdResult<StreamDeckOverview> {
    state.with_db(|db| core::remove_client(db.conn(), &id))?;
    deck.kick.send_replace(id);
    overview(&state, &deck)
}

/// Opens the bundled plugin file; the Stream Deck app then installs it.
#[tauri::command]
pub async fn install_stream_deck_plugin(app: AppHandle) -> CmdResult<()> {
    let fail = |m: &str| ErrorPayload::from(&CoreError::Engine(m.into()));
    let mut places = Vec::new();
    if let Ok(r) = app.path().resource_dir() {
        places.push(r.join("streamdeck").join(PLUGIN_FILE));
    }
    if cfg!(debug_assertions) {
        places.push(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../streamdeck/release").join(PLUGIN_FILE));
    }
    let file = places.into_iter().find(|p| p.is_file()).ok_or_else(|| fail("The plugin file is missing from this installation."))?;
    tauri_plugin_opener::open_path(&file, None::<&str>).map_err(|_| fail("The Stream Deck app isn't installed. Get it from elgato.com/downloads, then try again."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_ask_for_known_actions_only() {
        let ok = |v: Value| serde_json::from_value::<Do>(v).is_ok();
        assert!(ok(json!({ "action": "goLive" })));
        assert!(ok(json!({ "action": "switchScene", "sceneId": "s" })));
        assert!(ok(json!({ "action": "mute", "ids": ["i"], "muted": "toggle" })));
        assert!(ok(json!({ "action": "setVariable", "name": "deaths", "op": "add", "value": "1" })));
        assert!(!ok(json!({ "action": "switchScene" })), "nothing chosen yet");
        assert!(!ok(json!({ "action": "pluginAction" })));
        assert!(!ok(json!({})));
    }

    #[test]
    fn token_hashes() {
        assert_eq!(hash("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
