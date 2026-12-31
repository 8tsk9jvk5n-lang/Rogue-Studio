//! Automation runtime: turns app events into workflow runs and performs
//! their steps (Milestone 7). Matching, conditions and safeguards live in
//! `rogue_studio_core::automation`; this module does the work.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rogue_studio_core::automation::{self as core, Action, Decision, Event, EventKind, Outcome, RunRecord, SetOp, SoundOutput, Situation, StepRecord, Trigger, Workflow, WorkflowInput};
use rogue_studio_core::integrations::Service;
use rogue_studio_core::media::Monitoring;
use rogue_studio_core::overlays::{self, WidgetKind};
use rogue_studio_core::mixer;
use rogue_studio_core::scenes::{self, ItemPatch};
use rogue_studio_core::secrets::{SecretKey, SecretString};
use rogue_studio_core::{CoreError, now_millis};
use rogue_studio_integrations::Op;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::live::LiveState;
use crate::overlays::OverlayHub;
use crate::state::AppState;

type CmdResult<T> = Result<T, rogue_studio_core::error::ErrorPayload>;
const LOG_CAP: usize = 200;
/// Webhook requests older (or newer) than this are refused.
const WEBHOOK_WINDOW_SECS: i64 = 300;

#[derive(Default)]
struct Inner {
    workflows: Vec<Workflow>,
    guard: core::Guard,
    log: VecDeque<RunRecord>,
    seq: u64,
    /// Registered hotkeys: accelerator as stored.
    hotkeys: Vec<String>,
    /// Webhook signatures seen recently (replay protection).
    seen_signatures: VecDeque<(String, i64)>,
    /// Workflows whose current run should stop at the next step.
    cancelled: Vec<String>,
}

#[derive(Default)]
pub struct AutomationState {
    inner: Mutex<Inner>,
}

impl AutomationState {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The loaded workflows.
    pub fn workflows(&self) -> Vec<Workflow> {
        self.lock().workflows.clone()
    }
}

fn payload(e: CoreError) -> rogue_studio_core::error::ErrorPayload {
    rogue_studio_core::error::ErrorPayload::from(&e)
}

fn err(msg: impl Into<String>) -> rogue_studio_core::error::ErrorPayload {
    payload(CoreError::validation(msg.into()))
}

// ------------------------------------------------------------------ startup

pub fn init(app: &AppHandle) {
    if let (Some(state), Some(auto)) = (app.try_state::<AppState>(), app.try_state::<AutomationState>()) {
        let saved = state.with_db(|db| core::load_runs(db.conn())).unwrap_or_default();
        let mut i = auto.lock();
        i.seq = saved.iter().map(|r| r.seq).max().unwrap_or(0);
        i.log = saved.into();
    }
    reload(app);
    publish_vars(app);
    let ticker = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut t = tokio::time::interval(Duration::from_secs(5));
        loop {
            t.tick().await;
            intervals(&ticker);
        }
    });
}

/// Sends the variables to overlays (text widgets show `{var.NAME}`).
pub(crate) fn publish_vars(app: &AppHandle) {
    let (Some(state), Some(hub)) = (app.try_state::<AppState>(), app.try_state::<crate::overlays::OverlayHub>()) else { return };
    let vars = state.with_db(|db| core::vars(db.conn())).unwrap_or_default();
    hub.on_vars(vars.into_iter().map(|(k, v)| (k.to_ascii_lowercase(), v)).collect());
}

/// Reloads workflows from the database and re-registers hotkeys.
fn reload(app: &AppHandle) {
    let (Some(state), Some(auto)) = (app.try_state::<AppState>(), app.try_state::<AutomationState>()) else { return };
    let workflows = state.with_db(|db| core::list(db.conn())).unwrap_or_default();
    let wanted: Vec<String> = workflows
        .iter()
        .filter(|w| w.enabled)
        .filter_map(|w| match &w.trigger {
            Trigger::Hotkey { accelerator } => Some(accelerator.clone()),
            _ => None,
        })
        .collect();
    let old = {
        let mut i = auto.lock();
        i.workflows = workflows;
        std::mem::take(&mut i.hotkeys)
    };
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let gs = app.global_shortcut();
    for a in old {
        let _ = gs.unregister(a.as_str());
    }
    let mut registered = Vec::new();
    for a in wanted {
        match gs.register(a.as_str()) {
            Ok(()) => registered.push(a),
            Err(e) => tracing::warn!(accelerator = %a, error = %e, "automation hotkey unavailable"),
        }
    }
    auto.lock().hotkeys = registered;
    // Voice phrases may have changed.
    crate::voice::refresh(app);
}

/// Called by the global-shortcut handler for shortcuts that aren't Rogue Studio's own.
pub fn on_shortcut(app: &AppHandle, shortcut: &tauri_plugin_global_shortcut::Shortcut) {
    let Some(auto) = app.try_state::<AutomationState>() else { return };
    let hit = auto.lock().hotkeys.iter().find(|a| a.parse::<tauri_plugin_global_shortcut::Shortcut>().is_ok_and(|s| s.id() == shortcut.id())).cloned();
    if let Some(a) = hit {
        emit(app, Event::new(EventKind::Hotkey(a)));
    }
}

/// The variables plus the live values from integrations (`{heartRate}`…).
fn all_vars(app: &AppHandle, state: &AppState) -> std::collections::HashMap<String, String> {
    let mut vars = state.with_db(|db| core::vars(db.conn())).unwrap_or_default();
    for (k, v) in crate::integrations::live_values(app) {
        vars.insert(format!("{}{k}", core::LIVE_PREFIX), v);
    }
    vars
}

/// A new heart-rate reading: runs the workflows whose limit it reaches.
pub fn heart_rate(app: &AppHandle, bpm: u32) {
    let Some(auto) = app.try_state::<AutomationState>() else { return };
    let due = {
        let mut i = auto.lock();
        let wfs = i.workflows.clone();
        i.guard.heart_rate(&wfs, bpm)
    };
    for id in due {
        let mut ev = Event::new(EventKind::HeartRate(id));
        // {amount} and {number} are the rate.
        ev.amount = bpm.to_string();
        emit(app, ev);
    }
}

/// Performs one step outside any workflow (a Stream Deck key).
pub async fn act(app: &AppHandle, action: &Action) -> Result<String, String> {
    perform(app, "", &Event::default(), action).await
}

fn intervals(app: &AppHandle) {
    let Some(auto) = app.try_state::<AutomationState>() else { return };
    let live = live_now(app);
    let due = {
        let mut i = auto.lock();
        let wfs = i.workflows.clone();
        i.guard.due_intervals(&wfs, live, now_millis())
    };
    for id in due {
        emit(app, Event::new(EventKind::Interval(id)));
    }
}

// ------------------------------------------------------------------ events

fn live_now(app: &AppHandle) -> bool {
    app.try_state::<LiveState>().map(|l| crate::live::on_air(&l).0).unwrap_or(false)
}

fn active_scene(state: &AppState) -> String {
    state.with_db(|db| Ok(rogue_studio_core::settings::load_app_settings(db.conn())?.active_scene_id)).ok().flatten().unwrap_or_default()
}

/// The active scene changed (by the user or a workflow step in `cause`).
pub fn scene_changed(app: &AppHandle, scene_id: &str, cause: Option<(&Event, &str)>) {
    let _ = app.emit("scenes-changed", ());
    let mut ev = Event::new(EventKind::SceneChanged);
    ev.scene_id = scene_id.to_string();
    if let Some((parent, wf)) = cause {
        ev = ev.caused_by(parent, wf);
    }
    emit(app, ev);
}

/// Something happened: run every workflow it triggers.
pub fn emit(app: &AppHandle, ev: Event) {
    crate::plugins::forward(app, &ev);
    let (Some(state), Some(auto)) = (app.try_state::<AppState>(), app.try_state::<AutomationState>()) else { return };
    if auto.lock().workflows.is_empty() {
        return;
    }
    let vars = all_vars(app, &state);
    let scene = active_scene(&state);
    let minute = {
        use chrono::Timelike;
        let t = chrono::Local::now();
        t.hour() * 60 + t.minute()
    };
    let situation = Situation { live: live_now(app), scene_id: &scene, vars: &vars, minute_of_day: minute };
    let decisions = {
        let mut i = auto.lock();
        let wfs = i.workflows.clone();
        i.guard.decide(&wfs, &ev, &situation, now_millis())
    };
    for (wf, d) in decisions {
        match d {
            Decision::Run => {
                let app = app.clone();
                let ev = ev.clone();
                tauri::async_runtime::spawn(async move { run(app, wf, ev).await });
            }
            // Runs when the current run ends (see `run`).
            Decision::Queued => {}
            Decision::Skip(reason) => {
                // Cooldowns on busy chat triggers would flood the log.
                if reason != "cooling down" {
                    record(app, &auto, &wf, &ev, Outcome::Skipped { reason }, vec![]);
                }
            }
        }
    }
}

fn trigger_text(wf: &Workflow, ev: &Event) -> String {
    match &ev.kind {
        Some(EventKind::Manual(_)) => "Run now".into(),
        _ if !ev.user.is_empty() => format!("{} ({})", wf.trigger.describe(), ev.user),
        _ => wf.trigger.describe(),
    }
}

fn record(app: &AppHandle, auto: &AutomationState, wf: &Workflow, ev: &Event, outcome: Outcome, steps: Vec<StepRecord>) -> u64 {
    let rec = {
        let mut i = auto.lock();
        i.seq += 1;
        let rec = RunRecord { seq: i.seq, at: now_millis(), workflow_id: wf.id.clone(), workflow_name: wf.name.clone(), trigger: trigger_text(wf, ev), outcome, steps };
        i.log.push_back(rec.clone());
        while i.log.len() > LOG_CAP {
            i.log.pop_front();
        }
        rec
    };
    save(app, &rec);
    rec.seq
}

fn update_record(app: &AppHandle, auto: &AutomationState, seq: u64, f: impl FnOnce(&mut RunRecord)) {
    let rec = auto.lock().log.iter_mut().find(|r| r.seq == seq).map(|r| {
        f(r);
        r.clone()
    });
    if let Some(rec) = rec {
        save(app, &rec);
    }
}

/// Keeps the run log across restarts. A failed save only loses history.
fn save(app: &AppHandle, rec: &RunRecord) {
    if let Some(state) = app.try_state::<AppState>()
        && let Err(e) = state.with_db(|db| core::save_run(db.conn(), rec))
    {
        tracing::warn!("couldn't save the automation run log: {}", e.message);
    }
}

async fn run(app: AppHandle, wf: Workflow, first: Event) {
    let auto = app.state::<AutomationState>();
    let mut ev = first;
    loop {
        let seq = record(&app, &auto, &wf, &ev, Outcome::Running, vec![]);
        let mut outcome = Outcome::Done;
        for action in &wf.actions {
            if auto.lock().cancelled.contains(&wf.id) {
                outcome = Outcome::Failed { error: "Stopped: the workflow was turned off or deleted.".into() };
                break;
            }
            let result = perform(&app, &wf.id, &ev, action).await;
            let ok = result.is_ok();
            let label = match action {
                Action::PluginAction { plugin_id, action: id, .. } => crate::plugins::action_label(&app, plugin_id, id).unwrap_or_else(|| action.describe()),
                _ => action.describe(),
            };
            let step = StepRecord { action: label, ok, detail: result.clone().unwrap_or_else(|e| e) };
            update_record(&app, &auto, seq, |r| r.steps.push(step));
            if let Err(e) = result {
                outcome = Outcome::Failed { error: e };
                break;
            }
        }
        update_record(&app, &auto, seq, |r| r.outcome = outcome);
        let next = {
            let mut i = auto.lock();
            if i.cancelled.contains(&wf.id) {
                i.guard.clear_queue(&wf.id);
            }
            let next = i.guard.finish(&wf.id);
            if next.is_none() {
                i.cancelled.retain(|id| id != &wf.id);
            }
            next
        };
        match next {
            // A trigger that arrived during this run.
            Some(e) => ev = e,
            None => return,
        }
    }
}

fn find_item(state: &AppState, scene_id: &str, item_id: &str) -> Result<scenes::SceneItem, String> {
    // In the mixer for every scene: then it doesn't matter which one was chosen.
    if let Ok(Some(channel)) = state.with_db(|db| mixer::get(db.conn(), item_id)) {
        return Ok(channel);
    }
    let (sid, item) = state.with_db(|db| scenes::get_item(db.conn(), item_id)).map_err(|_| "That source no longer exists.".to_string())?;
    if sid != scene_id {
        return Err("That source is no longer in the chosen scene.".into());
    }
    Ok(item)
}

fn refresh_scene(app: &AppHandle, state: &AppState, scene_id: &str) -> Result<(), String> {
    let active = crate::commands::is_active_scene(state, scene_id);
    crate::commands::scenes_state_with(state, active, false).map_err(|e| e.message)?;
    let _ = app.emit("scenes-changed", ());
    Ok(())
}

fn widget_change(app: &AppHandle, overlay_id: &str, widget_id: &str, f: impl FnOnce(&mut overlays::Widget) -> Result<String, String>) -> Result<String, String> {
    let state = app.state::<AppState>();
    let mut o = state.with_db(|db| overlays::get(db.conn(), overlay_id)).map_err(|_| "That overlay no longer exists.".to_string())?;
    let w = o.widgets.iter_mut().find(|w| w.id == widget_id).ok_or("That widget no longer exists.")?;
    let detail = f(w)?;
    let saved = state.with_db(|db| overlays::save(db.conn(), &o)).map_err(|e| e.message)?;
    if let Some(hub) = app.try_state::<OverlayHub>() {
        hub.overlay_saved(&saved);
    }
    let _ = app.emit("overlay-changed", &saved.id);
    Ok(detail)
}

async fn perform(app: &AppHandle, wf_id: &str, ev: &Event, action: &Action) -> Result<String, String> {
    let state = app.state::<AppState>();
    let vars = || all_vars(app, &state);
    match action {
        Action::Wait { seconds } => {
            tokio::time::sleep(Duration::from_secs_f64(*seconds)).await;
            Ok(String::new())
        }
        Action::SwitchScene { scene_id } => {
            let name = state.with_db(|db| scenes::set_active_scene(db.conn(), scene_id)).map_err(|_| "That scene no longer exists.".to_string())?;
            let _ = name;
            crate::commands::scenes_state_with(&state, true, true).map_err(|e| e.message)?;
            scene_changed(app, scene_id, Some((ev, wf_id)));
            Ok(String::new())
        }
        Action::SourceVisibility { scene_id, item_id, visible } => {
            let item = find_item(&state, scene_id, item_id)?;
            let v = visible.apply(item.visible);
            state.with_db(|db| scenes::update_item(db.conn(), item_id, ItemPatch { visible: Some(v), ..Default::default() })).map_err(|e| e.message)?;
            refresh_scene(app, &state, scene_id)?;
            Ok(format!("{} {}", item.name, if v { "shown" } else { "hidden" }))
        }
        Action::SourceMute { scene_id, item_id, muted } => {
            let item = find_item(&state, scene_id, item_id)?;
            if !item.source.has_audio() {
                return Err(format!("{} has no sound.", item.name));
            }
            let m = muted.apply(item.audio.muted);
            let audio = rogue_studio_core::media::AudioProps { muted: m, ..item.audio };
            let patch = ItemPatch { audio: Some(audio), ..Default::default() };
            if state.with_db(|db| mixer::update(db.conn(), item_id, &patch)).map_err(|e| e.message)? {
                crate::commands::scenes_state_with(&state, true, false).map_err(|e| e.message)?;
                let _ = app.emit("scenes-changed", ());
            } else {
                state.with_db(|db| scenes::update_item(db.conn(), item_id, patch)).map_err(|e| e.message)?;
                refresh_scene(app, &state, scene_id)?;
            }
            Ok(format!("{} {}", item.name, if m { "muted" } else { "unmuted" }))
        }
        Action::WidgetVisibility { overlay_id, widget_id, visible } => widget_change(app, overlay_id, widget_id, |w| {
            w.visible = visible.apply(w.visible);
            Ok(format!("{} {}", w.name, if w.visible { "shown" } else { "hidden" }))
        }),
        Action::AdjustGoal { overlay_id, widget_id, op, amount } => {
            let text = core::fill(amount, ev, &vars());
            let n = core::amount_number(&text).ok_or_else(|| format!("\"{text}\" is not a number."))?;
            widget_change(app, overlay_id, widget_id, |w| match &mut w.kind {
                WidgetKind::Goal { current, .. } => {
                    *current = match op {
                        SetOp::Add => (*current + n).max(0.0),
                        SetOp::Set => n.max(0.0),
                    };
                    Ok(format!("goal at {current}"))
                }
                _ => Err(format!("{} is not a goal.", w.name)),
            })
        }
        Action::SendChat { text, platform } => {
            let text = core::fill(text, ev, &vars());
            let target = platform.clone().or_else(|| overlays::PLATFORMS.contains(&ev.platform.as_str()).then(|| ev.platform.clone()));
            let sent = crate::bot::say_from_automation(app, target.as_deref(), &text)?;
            Ok(format!("sent to {}", sent.join(", ")))
        }
        Action::StartRecording => {
            crate::commands::start_recording_now(&state).map_err(|e| e.message)?;
            emit(app, Event::new(EventKind::RecordingStarted).caused_by(ev, wf_id));
            Ok(String::new())
        }
        Action::StopRecording => {
            crate::commands::stop_recording_now(&state).map_err(|e| e.message)?;
            emit(app, Event::new(EventKind::RecordingStopped).caused_by(ev, wf_id));
            Ok(String::new())
        }
        Action::SaveReplay => state.engine().save_replay().map(|_| String::new()).map_err(|e| e.to_string()),
        Action::StartStream => {
            let live = app.state::<LiveState>();
            let r = crate::live::go_live_now(&state, &live, None).map_err(|e| e.message)?;
            crate::live::sync_events(app, |k| Event::new(k).caused_by(ev, wf_id));
            Ok(if r.failures.is_empty() { String::new() } else { format!("{} destination(s) failed", r.failures.len()) })
        }
        Action::StopStream => {
            let live = app.state::<LiveState>();
            crate::live::end_live_now(&state, &live, None).map_err(|e| e.message)?;
            crate::live::sync_events(app, |k| Event::new(k).caused_by(ev, wf_id));
            Ok(String::new())
        }
        Action::PluginAction { plugin_id, action, params } => {
            let v = vars();
            crate::plugins::run_action(app, plugin_id, action, params, ev, &v).await
        }
        Action::PlaySound { path, volume, output } => {
            if !std::path::Path::new(path).is_file() {
                return Err("The sound file is gone.".into());
            }
            play_sound(app, &state, path, *volume as f32 / 100.0, *output)?;
            Ok(String::new())
        }
        Action::ShowAlert { overlay_id, widget_id, text } => {
            let text: String = core::fill(text, ev, &vars()).chars().take(300).collect();
            let a = overlays::Activity { kind: overlays::ActivityKind::Custom, platform: ev.platform.clone(), user: ev.user.clone(), amount: ev.amount.clone(), message: text.clone(), at_ms: now_millis() };
            let shown = app.state::<OverlayHub>().show_alert(overlay_id, widget_id, a);
            Ok(if shown { text } else { "not shown: that Alerts widget isn't on screen anywhere".into() })
        }
        Action::StreamerBotAction { action_id, name, args } => {
            let v = vars();
            let mut args: std::collections::BTreeMap<String, String> = args.iter().map(|(k, t)| (k.trim().to_string(), core::fill(t, ev, &v))).collect();
            // What Streamer.bot actions usually expect.
            for (k, t) in [("user", &ev.user), ("message", &ev.message), ("amount", &ev.amount), ("platform", &ev.platform)] {
                if !t.is_empty() {
                    args.entry(k.into()).or_insert_with(|| t.clone());
                }
            }
            crate::integrations::request(app, Service::StreamerBot, Op::RunAction { id: action_id.clone(), name: name.clone(), args }).await.map(|_| String::new())
        }
        Action::VtubeHotkey { hotkey_id, .. } => crate::integrations::request(app, Service::VtubeStudio, Op::Hotkey { id: hotkey_id.clone() }).await.map(|_| String::new()),
        Action::VtubeExpression { file, active } => {
            let active = match active {
                core::Toggle::On => Some(true),
                core::Toggle::Off => Some(false),
                core::Toggle::Toggle => None,
            };
            crate::integrations::request(app, Service::VtubeStudio, Op::Expression { file: file.clone(), active }).await.map(|_| String::new())
        }
        Action::VtubeModel { model_id, .. } => crate::integrations::request(app, Service::VtubeStudio, Op::Model { id: model_id.clone() }).await.map(|_| String::new()),
        Action::DiscordMessage { text, mentions } => {
            let text: String = core::fill(text, ev, &vars()).chars().take(2_000).collect();
            crate::integrations::discord(app, &text, *mentions).await?;
            Ok(String::new())
        }
        Action::SetVariable { name, op, value } => {
            let v = vars();
            let text = core::fill(value, ev, &v);
            let new = match op {
                SetOp::Set => text,
                SetOp::Add => {
                    let add = core::amount_number(&text).or_else(|| text.trim().parse().ok()).ok_or_else(|| format!("\"{text}\" is not a number."))?;
                    let cur: f64 = v.get(name).and_then(|c| c.trim().parse().ok()).unwrap_or(0.0);
                    let sum = cur + if text.trim_start().starts_with('-') { -add.abs() } else { add };
                    if sum.fract() == 0.0 { format!("{}", sum as i64) } else { format!("{sum}") }
                }
            };
            state.with_db(|db| core::set_var(db.conn(), name, &new)).map_err(|e| e.message)?;
            publish_vars(app);
            Ok(format!("{name} = {new}"))
        }
    }
}

/// Plays a sound for both the streamer and the stream, or for one of them.
fn play_sound(app: &AppHandle, state: &AppState, path: &str, volume: f32, output: SoundOutput) -> Result<(), String> {
    let route = match output {
        SoundOutput::Stream => Monitoring::Off,
        SoundOutput::Speakers => Monitoring::MonitorOnly,
        SoundOutput::Auto => {
            // If the scene captures desktop audio, the speakers' sound is
            // already in the stream; sending it directly too would echo.
            let captured = crate::commands::scenes_state_with(state, false, false)
                .map(|s| s.collection.scenes.iter().find(|sc| sc.id == s.active_scene_id).is_some_and(|sc| sc.items.iter().any(|i| i.visible && !i.audio.muted && matches!(i.source, rogue_studio_core::media::SourceSpec::DesktopAudio { .. }))))
                .unwrap_or(false);
            if captured { Monitoring::MonitorOnly } else { Monitoring::MonitorAndOutput }
        }
    };
    state.engine().play_sound(path, volume, route).map_err(|e| e.to_string())?;
    // Ended sounds are freed here, so their files don't stay open.
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            if app.try_state::<AppState>().is_none_or(|s| s.engine().sounds_playing() == 0) {
                return;
            }
        }
    });
    Ok(())
}

// ----------------------------------------------------------------- webhooks

fn webhook_key(id: &str) -> SecretKey {
    SecretKey::new(format!("automation/webhook/{id}")).expect("uuid key")
}

fn webhook_secret(state: &AppState, id: &str, create: bool) -> Option<String> {
    if let Ok(Some(s)) = state.secrets.get(&webhook_key(id)) {
        return Some(s.expose_secret().to_string());
    }
    if !create {
        return None;
    }
    let fresh = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    state.secrets.set(&webhook_key(id), &SecretString::new(fresh.clone())).ok()?;
    Some(fresh)
}

pub fn signature(secret: &str, timestamp: &str, body: &[u8]) -> String {
    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, secret.as_bytes());
    let mut ctx = ring::hmac::Context::with_key(&key);
    ctx.update(timestamp.as_bytes());
    ctx.update(b".");
    ctx.update(body);
    ctx.sign().as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// A POST to /hook/{id}. Returns (HTTP status, message).
pub fn webhook(app: &AppHandle, id: &str, timestamp: Option<&str>, sig: Option<&str>, body: &[u8]) -> (u16, String) {
    let (Some(state), Some(auto)) = (app.try_state::<AppState>(), app.try_state::<AutomationState>()) else { return (503, "Starting".into()) };
    let is_webhook = auto.lock().workflows.iter().any(|w| w.id == id && w.enabled && matches!(w.trigger, Trigger::Webhook));
    if !is_webhook {
        return (404, "No enabled webhook workflow with this address.".into());
    }
    let Some(secret) = webhook_secret(&state, id, false) else { return (404, "No secret set for this webhook.".into()) };
    let (Some(ts), Some(sig)) = (timestamp, sig) else { return (401, "Missing X-Rogue-Timestamp or X-Rogue-Signature.".into()) };
    let Ok(t) = ts.parse::<i64>() else { return (401, "Bad timestamp.".into()) };
    let now = now_millis() / 1000;
    if (now - t).abs() > WEBHOOK_WINDOW_SECS {
        return (401, "Timestamp too old or in the future (allowed: 5 minutes).".into());
    }
    let expected = format!("sha256={}", signature(&secret, ts, body));
    let given = sig.trim();
    let same = expected.len() == given.len() && expected.bytes().zip(given.bytes()).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0;
    if !same {
        return (401, "Signature does not match.".into());
    }
    {
        let mut i = auto.lock();
        let cutoff = now - WEBHOOK_WINDOW_SECS * 2;
        i.seen_signatures.retain(|(_, at)| *at > cutoff);
        if i.seen_signatures.iter().any(|(s, _)| s == given) {
            return (409, "This request was already received.".into());
        }
        i.seen_signatures.push_back((given.to_string(), now));
    }
    let mut ev = Event::new(EventKind::Webhook(id.to_string()));
    ev.payload = serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
    emit(app, ev);
    (202, "Accepted".into())
}

// ----------------------------------------------------------------- commands

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationOverview {
    pub workflows: Vec<Workflow>,
    pub runs: Vec<RunRecord>,
    pub vars: Vec<(String, String)>,
    /// Hotkeys that are saved but could not be registered (in use elsewhere).
    pub unavailable_hotkeys: Vec<String>,
    pub running: Vec<String>,
}

fn overview(state: &AppState, auto: &AutomationState) -> CmdResult<AutomationOverview> {
    let workflows = state.with_db(|db| core::list(db.conn()))?;
    let mut vars: Vec<(String, String)> = state.with_db(|db| core::vars(db.conn()))?.into_iter().collect();
    vars.sort();
    let i = auto.lock();
    let unavailable = workflows
        .iter()
        .filter(|w| w.enabled)
        .filter_map(|w| match &w.trigger {
            Trigger::Hotkey { accelerator } if !i.hotkeys.contains(accelerator) => Some(accelerator.clone()),
            _ => None,
        })
        .collect();
    let running = workflows.iter().filter(|w| i.guard.is_running(&w.id)).map(|w| w.id.clone()).collect();
    Ok(AutomationOverview { workflows, runs: i.log.iter().rev().cloned().collect(), vars, unavailable_hotkeys: unavailable, running })
}

fn check_hotkey(app: &AppHandle, state: &AppState, input: &WorkflowInput, except: &str) -> CmdResult<()> {
    if let Trigger::Hotkey { accelerator } = &input.trigger {
        if accelerator.parse::<tauri_plugin_global_shortcut::Shortcut>().is_err() {
            return Err(err("That hotkey isn't recognised. Use modifiers and a key, e.g. Ctrl+Shift+B."));
        }
        let ours: tauri_plugin_global_shortcut::Shortcut = crate::SAVE_REPLAY_SHORTCUT.parse().expect("static shortcut");
        if accelerator.parse::<tauri_plugin_global_shortcut::Shortcut>().is_ok_and(|s| s.id() == ours.id()) {
            return Err(err("That hotkey saves the replay buffer. Choose another."));
        }
        if let Some(ptt) = crate::voice::push_to_talk_key(app)
            && ptt.parse::<tauri_plugin_global_shortcut::Shortcut>().is_ok_and(|p| accelerator.parse::<tauri_plugin_global_shortcut::Shortcut>().is_ok_and(|s| s.id() == p.id()))
        {
            return Err(err("That key is voice push-to-talk. Choose another."));
        }
        if let Some(owner) = state.with_db(|db| core::hotkey_owner(db.conn(), accelerator, except))? {
            return Err(payload(CoreError::Conflict(format!("\"{owner}\" already uses this hotkey."))));
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn get_automation(state: State<'_, AppState>, auto: State<'_, AutomationState>) -> CmdResult<AutomationOverview> {
    overview(&state, &auto)
}

#[tauri::command]
pub async fn create_workflow(app: AppHandle, state: State<'_, AppState>, auto: State<'_, AutomationState>, input: WorkflowInput) -> CmdResult<AutomationOverview> {
    check_hotkey(&app, &state, &input, "")?;
    state.with_db(|db| core::create(db.conn(), &input))?;
    reload(&app);
    overview(&state, &auto)
}

#[tauri::command]
pub async fn update_workflow(app: AppHandle, state: State<'_, AppState>, auto: State<'_, AutomationState>, id: String, input: WorkflowInput) -> CmdResult<AutomationOverview> {
    check_hotkey(&app, &state, &input, &id)?;
    state.with_db(|db| core::update(db.conn(), &id, &input))?;
    if !input.enabled {
        auto.lock().cancelled.push(id);
    }
    reload(&app);
    overview(&state, &auto)
}

#[tauri::command]
pub async fn set_workflow_enabled(app: AppHandle, state: State<'_, AppState>, auto: State<'_, AutomationState>, id: String, enabled: bool) -> CmdResult<AutomationOverview> {
    state.with_db(|db| core::set_enabled(db.conn(), &id, enabled))?;
    if !enabled {
        auto.lock().cancelled.push(id);
    }
    reload(&app);
    overview(&state, &auto)
}

#[tauri::command]
pub async fn delete_workflow(app: AppHandle, state: State<'_, AppState>, auto: State<'_, AutomationState>, id: String) -> CmdResult<AutomationOverview> {
    state.with_db(|db| core::delete(db.conn(), &id))?;
    let _ = state.secrets.delete(&webhook_key(&id));
    auto.lock().cancelled.push(id);
    reload(&app);
    overview(&state, &auto)
}

/// "Run now": ignores the trigger, conditions and cooldown; safeguards still apply.
#[tauri::command]
pub async fn run_workflow(app: AppHandle, state: State<'_, AppState>, auto: State<'_, AutomationState>, id: String) -> CmdResult<AutomationOverview> {
    state.with_db(|db| core::get(db.conn(), &id))?;
    emit(&app, Event::new(EventKind::Manual(id)));
    overview(&state, &auto)
}

#[tauri::command]
pub async fn set_automation_var(app: AppHandle, state: State<'_, AppState>, auto: State<'_, AutomationState>, name: String, value: String) -> CmdResult<AutomationOverview> {
    if value.chars().count() > 200 {
        return Err(err("Values are limited to 200 characters."));
    }
    state.with_db(|db| core::set_var(db.conn(), name.trim(), &value))?;
    publish_vars(&app);
    overview(&state, &auto)
}

#[tauri::command]
pub async fn delete_automation_var(app: AppHandle, state: State<'_, AppState>, auto: State<'_, AutomationState>, name: String) -> CmdResult<AutomationOverview> {
    state.with_db(|db| core::delete_var(db.conn(), &name))?;
    publish_vars(&app);
    overview(&state, &auto)
}

#[tauri::command]
pub async fn clear_automation_runs(state: State<'_, AppState>, auto: State<'_, AutomationState>) -> CmdResult<AutomationOverview> {
    state.with_db(|db| core::clear_runs(db.conn()))?;
    // Runs still going stay, so their result is still recorded.
    auto.lock().log.retain(|r| r.outcome == Outcome::Running);
    overview(&state, &auto)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebhookInfo {
    /// None until the local server has started.
    pub url: Option<String>,
    pub secret: String,
}

#[tauri::command]
pub async fn workflow_webhook(state: State<'_, AppState>, hub: State<'_, OverlayHub>, id: String, regenerate: bool) -> CmdResult<WebhookInfo> {
    state.with_db(|db| core::get(db.conn(), &id))?;
    if regenerate {
        let _ = state.secrets.delete(&webhook_key(&id));
    }
    let secret = webhook_secret(&state, &id, true).ok_or_else(|| payload(CoreError::SecretStore("The webhook secret could not be saved in the OS keychain.".into())))?;
    let url = hub.server_info().map(|s| format!("http://127.0.0.1:{}/hook/{id}", s.port));
    Ok(WebhookInfo { url, secret })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webhook_signature_matches_a_known_value() {
        // Reference: Python hmac.new(b"secret", b"1700000000.{}", hashlib.sha256).hexdigest()
        assert_eq!(signature("secret", "1700000000", b"{}"), "b8569b78799ff9e3cbff0fc2d63a33a2b57f3282abd07c37ae5e8e7d79a5f163");
        assert_ne!(signature("secret", "1700000001", b"{}"), signature("secret", "1700000000", b"{}"));
    }
}
