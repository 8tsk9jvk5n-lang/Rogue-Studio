//! Milestone 4: destinations, Go Live and per-destination health.
//!
//! Stream keys flow keychain → engine only. They never reach the UI, the
//! database or the log; commands return `hasKey` instead.

use std::collections::HashMap;
use std::sync::Mutex;

use rogue_studio_core::destinations::{self, Destination, DestinationInput, PlatformInfo};
use rogue_studio_core::error::ErrorPayload;
use rogue_studio_core::media::{OutputState, OutputStats, Reconnect};
use rogue_studio_core::automation::{Event, EventKind};
use rogue_studio_core::sessions::{self, OutputTotals, Session};
use rogue_studio_core::CoreError;
use serde::Serialize;
use tauri::{Manager, State};

use crate::state::AppState;

type CmdResult<T> = Result<T, ErrorPayload>;

fn payload(e: CoreError) -> ErrorPayload {
    ErrorPayload::from(&e)
}

/// One destination taking part in the current session.
struct LiveOutput {
    name: String,
    platform: String,
    row: String,
    reconnecting: bool,
    reconnects: u32,
    ended: bool,
}

#[derive(Default)]
pub struct LiveSession {
    session: Option<String>,
    started_at: Option<i64>,
    outputs: HashMap<String, LiveOutput>,
    /// Whether "stream started" was announced (automation, plugins) for this session.
    announced: bool,
}

pub type LiveState = Mutex<LiveSession>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DestinationLive {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub stats: OutputStats,
    pub reconnects: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveStatus {
    /// At least one destination is connecting, live or reconnecting.
    pub live: bool,
    pub session_started_at: Option<i64>,
    pub destinations: Vec<DestinationLive>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoLiveResult {
    pub status: LiveStatus,
    /// Destinations that could not start, with the reason (others still went live).
    pub failures: Vec<(String, String)>,
    pub engine_warning: Option<String>,
}

fn lock(live: &LiveState) -> std::sync::MutexGuard<'_, LiveSession> {
    live.lock().unwrap_or_else(|p| p.into_inner())
}

fn is_running(s: &OutputState) -> bool {
    matches!(s, OutputState::Connecting | OutputState::Live | OutputState::Reconnecting)
}

fn platform_name(d: &Destination) -> String {
    serde_json::to_value(d.platform).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

/// Whether a session is running, and since when (for the bot's `{uptime}`).
pub fn on_air(live: &LiveState) -> (bool, Option<i64>) {
    let l = lock(live);
    (l.session.is_some(), l.started_at)
}

/// Announces "stream started" / "stream ended" exactly once per session,
/// however it started or ended: Go Live, a workflow, or every destination
/// dropping on its own. While live, a watcher keeps checking.
pub(crate) fn sync_events(app: &tauri::AppHandle, make: impl Fn(EventKind) -> Event) {
    let Some(live) = app.try_state::<LiveState>() else { return };
    let change = {
        let mut l = lock(&live);
        let on = l.session.is_some();
        if on != l.announced {
            l.announced = on;
            Some(on)
        } else {
            None
        }
    };
    match change {
        Some(true) => {
            crate::automation::emit(app, make(EventKind::StreamStarted));
            watch(app);
        }
        Some(false) => crate::automation::emit(app, make(EventKind::StreamStopped)),
        None => {}
    }
}

fn watch(app: &tauri::AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            let (Some(state), Some(live)) = (app.try_state::<AppState>(), app.try_state::<LiveState>()) else { return };
            let status = poll(&state, &live);
            sync_events(&app, Event::new);
            if !status.live && !on_air(&live).0 {
                return;
            }
        }
    });
}

/// Reads every output, updates history, and closes the session once nothing runs.
pub fn poll(state: &AppState, live: &LiveState) -> LiveStatus {
    let engine = state.engine();
    let mut l = lock(live);
    let mut out = Vec::new();
    let mut ids: Vec<String> = l.outputs.keys().cloned().collect();
    ids.sort_by(|a, b| l.outputs[a].name.to_lowercase().cmp(&l.outputs[b].name.to_lowercase()));
    for id in ids {
        let stats = engine.output_stats(&id).unwrap_or_else(|_| OutputStats::idle());
        let o = l.outputs.get_mut(&id).expect("listed above");
        let now_reconnecting = matches!(stats.state, OutputState::Reconnecting);
        if now_reconnecting && !o.reconnecting {
            o.reconnects += 1;
            tracing::warn!(destination = %o.name, "connection lost, reconnecting");
        }
        o.reconnecting = now_reconnecting;
        let ended = !is_running(&stats.state);
        if !o.ended {
            let error = match &stats.state {
                OutputState::Stopped { error } => error.clone(),
                _ => None,
            };
            if let Some(e) = &error {
                tracing::warn!(destination = %o.name, error = %e, "destination stopped");
            }
            let totals = OutputTotals {
                bytes: stats.total_bytes,
                frames: stats.total_frames,
                dropped_frames: stats.dropped_frames,
                reconnects: o.reconnects,
                error,
            };
            // Once released, an output reports zero counters: keep the last stored ones.
            let _ = state.with_db(|db| {
                let totals = if stats.total_bytes > 0 { totals } else { OutputTotals { error: totals.error, reconnects: o.reconnects, ..sessions::totals(db.conn(), &o.row) } };
                sessions::record_output(db.conn(), &o.row, &totals, ended)
            });
            o.ended = ended;
        }
        out.push(DestinationLive { id, name: o.name.clone(), platform: o.platform.clone(), stats, reconnects: o.reconnects });
    }
    let any = out.iter().any(|d| is_running(&d.stats.state));
    if !any && let Some(sid) = l.session.take() {
        let _ = state.with_db(|db| sessions::finish_session(db.conn(), &sid));
        tracing::info!("live session ended");
    }
    LiveStatus { live: any, session_started_at: if any { l.started_at } else { None }, destinations: out }
}

/// Stops every output and closes history (app exit).
pub fn stop_everything(state: &AppState, live: &LiveState) {
    let ids: Vec<String> = lock(live).outputs.keys().cloned().collect();
    // Record final counters before releasing the outputs.
    poll(state, live);
    for id in &ids {
        let _ = state.engine().stop_output(id);
    }
    let mut l = lock(live);
    for o in l.outputs.values() {
        let _ = state.with_db(|db| sessions::record_output(db.conn(), &o.row, &OutputTotals { reconnects: o.reconnects, ..sessions::totals(db.conn(), &o.row) }, true));
    }
    if let Some(sid) = l.session.take() {
        let _ = state.with_db(|db| sessions::finish_session(db.conn(), &sid));
    }
}

// ------------------------------------------------------------- commands

#[tauri::command]
pub async fn list_platforms() -> CmdResult<Vec<PlatformInfo>> {
    Ok(destinations::platforms())
}

#[tauri::command]
pub async fn list_destinations(state: State<'_, AppState>) -> CmdResult<Vec<Destination>> {
    state.with_db(|db| destinations::list(db.conn(), state.secrets.as_ref()))
}

#[tauri::command]
pub async fn create_destination(state: State<'_, AppState>, input: DestinationInput, stream_key: String) -> CmdResult<Vec<Destination>> {
    state.with_db(|db| {
        let d = destinations::create(db.conn(), state.secrets.as_ref(), &input, &stream_key)?;
        tracing::info!(destination = %d.name, platform = %platform_name(&d), "destination added");
        destinations::list(db.conn(), state.secrets.as_ref())
    })
}

fn ensure_not_live(state: &AppState, live: &LiveState, id: &str) -> CmdResult<()> {
    let running = lock(live).outputs.contains_key(id) && state.engine().output_stats(id).is_ok_and(|s| is_running(&s.state));
    if running {
        return Err(payload(CoreError::Conflict("Stop this destination before changing or removing it.".into())));
    }
    Ok(())
}

#[tauri::command]
pub async fn update_destination(
    state: State<'_, AppState>,
    live: State<'_, LiveState>,
    id: String,
    input: DestinationInput,
    stream_key: Option<String>,
) -> CmdResult<Vec<Destination>> {
    ensure_not_live(&state, &live, &id)?;
    state.with_db(|db| {
        destinations::update(db.conn(), state.secrets.as_ref(), &id, &input, stream_key.as_deref())?;
        destinations::list(db.conn(), state.secrets.as_ref())
    })
}

#[tauri::command]
pub async fn set_destination_enabled(state: State<'_, AppState>, id: String, enabled: bool) -> CmdResult<Vec<Destination>> {
    state.with_db(|db| {
        destinations::set_enabled(db.conn(), state.secrets.as_ref(), &id, enabled)?;
        destinations::list(db.conn(), state.secrets.as_ref())
    })
}

#[tauri::command]
pub async fn delete_destination(state: State<'_, AppState>, live: State<'_, LiveState>, id: String) -> CmdResult<Vec<Destination>> {
    ensure_not_live(&state, &live, &id)?;
    lock(&live).outputs.remove(&id);
    state.with_db(|db| {
        destinations::delete(db.conn(), state.secrets.as_ref(), &id)?;
        destinations::list(db.conn(), state.secrets.as_ref())
    })
}

/// Starts the given destinations, or every enabled one. Each starts on its
/// own: one failing (bad key, server down) does not stop the others.
#[tauri::command]
pub async fn go_live(app: tauri::AppHandle, state: State<'_, AppState>, live: State<'_, LiveState>, ids: Option<Vec<String>>) -> CmdResult<GoLiveResult> {
    let r = go_live_now(&state, &live, ids)?;
    sync_events(&app, Event::new);
    Ok(r)
}

pub(crate) fn go_live_now(state: &AppState, live: &LiveState, ids: Option<Vec<String>>) -> CmdResult<GoLiveResult> {
    let all = state.with_db(|db| destinations::list(db.conn(), state.secrets.as_ref()))?;
    let chosen: Vec<&Destination> = match &ids {
        Some(ids) => all.iter().filter(|d| ids.contains(&d.id)).collect(),
        None => all.iter().filter(|d| d.enabled).collect(),
    };
    if chosen.is_empty() {
        return Err(payload(CoreError::validation(if all.is_empty() {
            "Add a destination first (Destinations page)."
        } else {
            "No destinations are switched on. Turn on at least one on the Destinations page."
        })));
    }
    state.apply_waiting_profile();
    let engine_warning = state.push_program();
    let engine = state.engine();
    let mut failures = Vec::new();
    {
        let mut l = lock(live);
        for d in chosen {
            if engine.output_stats(&d.id).is_ok_and(|s| is_running(&s.state)) {
                continue;
            }
            let plan = state.with_db(|db| destinations::stream_plan(db.conn(), state.secrets.as_ref(), &d.id));
            let started = plan.and_then(|(_, target, enc, (retries, delay_sec))| {
                engine.start_output(&d.id, &target, &enc, Reconnect { retries, delay_sec }).map_err(|e| {
                    tracing::warn!(destination = %d.name, code = e.code(), error = %e, "destination did not start");
                    payload(e)
                })
            });
            match started {
                Ok(()) => {
                    let sid = match &l.session {
                        Some(s) => s.clone(),
                        None => {
                            let s = state.with_db(|db| sessions::start_session(db.conn()))?;
                            l.session = Some(s.clone());
                            l.started_at = Some(rogue_studio_core::now_millis());
                            s
                        }
                    };
                    let row = state.with_db(|db| sessions::add_output(db.conn(), &sid, &d.id, &d.name, &platform_name(d)))?;
                    tracing::info!(destination = %d.name, "going live");
                    l.outputs.insert(
                        d.id.clone(),
                        LiveOutput { name: d.name.clone(), platform: platform_name(d), row, reconnecting: false, reconnects: 0, ended: false },
                    );
                }
                Err(e) => failures.push((d.name.clone(), e.message)),
            }
        }
    }
    let status = poll(state, live);
    if !status.live && !failures.is_empty() {
        // Nothing went live at all: report it as an error so the button shows it.
        let msg = failures.iter().map(|(n, e)| format!("{n}: {e}")).collect::<Vec<_>>().join(" · ");
        return Err(payload(CoreError::Engine(msg)));
    }
    Ok(GoLiveResult { status, failures, engine_warning })
}

/// Stops the given destinations, or all of them.
#[tauri::command]
pub async fn end_live(app: tauri::AppHandle, state: State<'_, AppState>, live: State<'_, LiveState>, ids: Option<Vec<String>>) -> CmdResult<LiveStatus> {
    let status = end_live_now(&state, &live, ids)?;
    sync_events(&app, Event::new);
    Ok(status)
}

pub(crate) fn end_live_now(state: &AppState, live: &LiveState, ids: Option<Vec<String>>) -> CmdResult<LiveStatus> {
    let targets: Vec<String> = match ids {
        Some(ids) => ids,
        None => lock(live).outputs.keys().cloned().collect(),
    };
    poll(state, live); // final counters before release
    for id in &targets {
        state.engine().stop_output(id).map_err(payload)?;
    }
    state.apply_waiting_profile();
    {
        let mut l = lock(live);
        for id in &targets {
            if let Some(o) = l.outputs.get_mut(id) {
                if !o.ended {
                    let _ = state.with_db(|db| {
                        sessions::record_output(db.conn(), &o.row, &OutputTotals { reconnects: o.reconnects, ..sessions::totals(db.conn(), &o.row) }, true)
                    });
                }
                o.ended = true;
            }
        }
        if ids_all_ended(&l) {
            // Next Go Live starts a fresh session and a clean list.
            l.outputs.clear();
        }
    }
    Ok(poll(state, live))
}

fn ids_all_ended(l: &LiveSession) -> bool {
    l.outputs.values().all(|o| o.ended)
}

#[tauri::command]
pub async fn get_live_status(app: tauri::AppHandle, state: State<'_, AppState>, live: State<'_, LiveState>) -> CmdResult<LiveStatus> {
    let status = poll(&state, &live);
    sync_events(&app, Event::new);
    Ok(status)
}

#[tauri::command]
pub async fn list_stream_sessions(state: State<'_, AppState>) -> CmdResult<Vec<Session>> {
    state.with_db(|db| sessions::list(db.conn(), 100))
}

#[tauri::command]
pub async fn delete_stream_session(state: State<'_, AppState>, id: String) -> CmdResult<Vec<Session>> {
    state.with_db(|db| {
        sessions::delete(db.conn(), &id)?;
        sessions::list(db.conn(), 100)
    })
}
