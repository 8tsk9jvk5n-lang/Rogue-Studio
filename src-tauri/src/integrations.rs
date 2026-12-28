//! Integrations in the app (Milestone 10): keeps the connections the user
//! turned on, and passes what they report to overlays, automation and the
//! bot. Tokens live in the OS keychain; the UI only learns whether one is set.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rogue_studio_core::automation::{Event, EventKind};
use rogue_studio_core::error::ErrorPayload;
use rogue_studio_core::integrations::{self as core, Field, FieldKind, Service, ServiceConfig, money};
use rogue_studio_core::overlays::{Activity, ActivityKind};
use rogue_studio_core::secrets::{SecretKey, SecretString};
use rogue_studio_core::{CoreError, now_millis};
use rogue_studio_integrations::{self as net, Endpoints, Handle, Op, Setup, SignInPoll, State as ConnState, Update};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::mpsc;

use crate::overlays::OverlayHub;
use crate::state::AppState;

type CmdResult<T> = Result<T, ErrorPayload>;

/// A reading older than this is no longer shown: the monitor came off or the
/// phone lost its connection.
const HEART_STALE_MS: i64 = 15_000;
const RECENT_CAP: usize = 30;

fn payload(e: CoreError) -> ErrorPayload {
    ErrorPayload::from(&e)
}
fn invalid(msg: impl Into<String>) -> ErrorPayload {
    payload(CoreError::validation(msg.into()))
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "state")]
pub enum Status {
    Off,
    Connecting,
    Connected { detail: String },
    Retrying { reason: String, in_secs: u64 },
    Failed { error: String },
}

impl From<ConnState> for Status {
    fn from(s: ConnState) -> Self {
        match s {
            ConnState::Connecting => Status::Connecting,
            ConnState::Connected { detail } => Status::Connected { detail },
            ConnState::Retrying { reason, in_secs } => Status::Retrying { reason, in_secs },
            ConnState::Failed { error } => Status::Failed { error },
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "state")]
pub enum SignIn {
    Waiting { url: String, code: String },
    Failed { error: String },
}

struct Running {
    handle: std::sync::Arc<Handle>,
    generation: u64,
}

#[derive(Default)]
struct Inner {
    running: HashMap<Service, Running>,
    status: HashMap<Service, Status>,
    sign_in: HashMap<Service, SignIn>,
    /// Changes when a sign-in starts, is cancelled or ends.
    sign_in_gen: u64,
    generation: u64,
    heart: Option<(u32, i64)>,
    charity: Option<Charity>,
    recent: VecDeque<Activity>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Charity {
    pub service: Service,
    pub raised: String,
    pub goal: Option<String>,
}

pub struct IntegrationsState {
    inner: Mutex<Inner>,
    ep: Endpoints,
}

impl Default for IntegrationsState {
    fn default() -> Self {
        #[allow(unused_mut)]
        let mut ep = Endpoints::default();
        // Debug builds only, like the chat platforms: local stand-ins for tests.
        // ROGUE_INTEGRATIONS_TEST=http://127.0.0.1:PORT
        #[cfg(debug_assertions)]
        if let Ok(http) = std::env::var("ROGUE_INTEGRATIONS_TEST") {
            let http = http.trim_end_matches('/').to_string();
            let ws = http.replacen("http", "ws", 1);
            let pick = |var: &str, d: String| std::env::var(var).unwrap_or(d);
            ep = Endpoints {
                pulsoid: format!("{http}/pulsoid"),
                pulsoid_ws: format!("{ws}/pulsoid/real_time"),
                hyperate_ws: format!("{ws}/hyperate"),
                crowdcontrol: pick("ROGUE_CROWDCONTROL_TEST_HTTP", format!("{http}/cc")),
                crowdcontrol_ws: pick("ROGUE_CROWDCONTROL_TEST_WS", format!("{ws}/cc")),
                streamlabs_ws: pick("ROGUE_STREAMLABS_TEST_WS", format!("{ws}/streamlabs/socket.io/")),
                streamelements_ws: format!("{ws}/astro"),
                tiltify: format!("{http}/tiltify"),
                donordrive: Some(format!("{http}/donordrive")),
            };
        }
        IntegrationsState { inner: Mutex::default(), ep }
    }
}

impl IntegrationsState {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }
}

fn key(s: Service, what: &str) -> SecretKey {
    SecretKey::new(format!("integration/{}/{what}", s.key())).expect("static key names")
}

/// Keys the owner of a release build registered once for everybody, so users
/// can sign in without creating their own app (docs/RELEASING.md).
fn built_in(s: Service, field: &str) -> Option<&'static str> {
    let v = match (s, field) {
        (Service::Pulsoid, "clientId") => option_env!("ROGUE_PULSOID_CLIENT_ID"),
        (Service::CrowdControl, "appId") => option_env!("ROGUE_CROWDCONTROL_APP_ID"),
        (Service::HypeRate, "apiKey") => option_env!("ROGUE_HYPERATE_API_KEY"),
        _ => None,
    };
    v.filter(|v| !v.is_empty())
}

fn secret(state: &AppState, s: Service, field: &str) -> Option<SecretString> {
    state.secrets.get(&key(s, field)).ok().flatten().or_else(|| built_in(s, field).map(SecretString::new))
}

fn app_id(cfg: &ServiceConfig, s: Service) -> Option<String> {
    let field = if s == Service::Pulsoid { "clientId" } else { "appId" };
    let own = cfg.get(s, field);
    if own.is_empty() { built_in(s, field).map(str::to_string) } else { Some(own) }
}

fn config(state: &AppState, s: Service) -> CmdResult<ServiceConfig> {
    state.with_db(|db| core::get(db.conn(), s))
}

fn changed(app: &AppHandle) {
    let _ = app.emit("integrations-changed", ());
}

// ------------------------------------------------------------------ running

pub fn init(app: &AppHandle) {
    let state = app.state::<AppState>();
    for s in Service::ALL {
        if config(&state, s).is_ok_and(|c| c.enabled) {
            start(app, s);
        }
    }
    // A heart rate that stops arriving disappears instead of freezing.
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut t = tokio::time::interval(Duration::from_secs(2));
        loop {
            t.tick().await;
            let st = app.state::<IntegrationsState>();
            let gone = {
                let mut i = st.lock();
                let old = i.heart.is_some_and(|(_, at)| now_millis() - at > HEART_STALE_MS);
                if old {
                    i.heart = None;
                }
                old
            };
            if gone {
                app.state::<OverlayHub>().on_heart_rate(None);
                changed(&app);
            }
        }
    });
}

fn stop(app: &AppHandle, s: Service) {
    let st = app.state::<IntegrationsState>();
    let charity_gone = {
        let mut i = st.lock();
        i.running.remove(&s);
        i.status.remove(&s);
        let gone = i.charity.as_ref().is_some_and(|c| c.service == s);
        if gone {
            i.charity = None;
        }
        gone
    };
    if charity_gone {
        app.state::<OverlayHub>().on_charity(None);
    }
}

fn start(app: &AppHandle, s: Service) {
    stop(app, s);
    let (state, st) = (app.state::<AppState>(), app.state::<IntegrationsState>());
    let Ok(cfg) = config(&state, s) else { return };
    if s == Service::Discord {
        let status = if secret(&state, s, "webhook").is_some() { Status::Connected { detail: String::new() } } else { Status::Failed { error: "Webhook address is missing.".into() } };
        st.lock().status.insert(s, status);
        return changed(app);
    }
    let (tx, rx) = mpsc::unbounded_channel();
    let rt = tauri::async_runtime::handle();
    let started = net::spawn(rt.inner(), s, &Setup { endpoints: &st.ep, config: &cfg, secret: &|k| secret(&state, s, k) }, tx);
    let mut i = st.lock();
    match started {
        Ok(h) => {
            i.generation += 1;
            let generation = i.generation;
            i.running.insert(s, Running { handle: std::sync::Arc::new(h), generation });
            i.status.insert(s, Status::Connecting);
            drop(i);
            tauri::async_runtime::spawn(listen(app.clone(), s, generation, rx));
        }
        Err(error) => {
            i.status.insert(s, Status::Failed { error });
            drop(i);
        }
    }
    changed(app);
}

async fn listen(app: AppHandle, s: Service, generation: u64, mut rx: mpsc::UnboundedReceiver<Update>) {
    while let Some(u) = rx.recv().await {
        let st = app.state::<IntegrationsState>();
        if st.lock().running.get(&s).is_none_or(|r| r.generation != generation) {
            return;
        }
        match u {
            Update::State(c) => {
                if let ConnState::Failed { error } = &c {
                    tracing::warn!(service = s.key(), %error, "integration stopped");
                }
                st.lock().status.insert(s, c.into());
                changed(&app);
            }
            Update::HeartRate(bpm) => heart(&app, bpm),
            Update::Activity { activity, payload } => announce(&app, activity, payload),
            Update::Charity { raised, goal, currency } => {
                let c = Charity { service: s, raised: money(raised, &currency), goal: goal.filter(|g| *g > 0.0).map(|g| money(g, &currency)) };
                let new = {
                    let mut i = st.lock();
                    let new = i.charity.as_ref() != Some(&c);
                    i.charity = Some(c.clone());
                    new
                };
                if new {
                    app.state::<OverlayHub>().on_charity(Some((c.raised, c.goal.unwrap_or_else(|| "–".into()))));
                    changed(&app);
                }
            }
            Update::StreamerBot { custom, name, data } => {
                let mut ev = Event::new(EventKind::StreamerBot { custom, name });
                let from = if data["arguments"].is_object() { &data["arguments"] } else { &data };
                let pick = |k: &str| from[k].as_str().unwrap_or_default().chars().take(200).collect::<String>();
                ev.user = pick("user");
                ev.message = pick("message");
                ev.platform = s.key().into();
                ev.payload = data;
                crate::automation::emit(&app, ev);
            }
            Update::Secret { key: k, value } => {
                let state = app.state::<AppState>();
                if let Err(e) = state.secrets.set(&key(s, k), &value) {
                    tracing::warn!(service = s.key(), error = %e, "a renewed sign-in could not be saved");
                }
            }
        }
    }
}

fn heart(app: &AppHandle, bpm: u32) {
    let first = {
        let st = app.state::<IntegrationsState>();
        let mut i = st.lock();
        i.heart.replace((bpm, now_millis())).is_none()
    };
    app.state::<OverlayHub>().on_heart_rate(Some(bpm));
    crate::automation::heart_rate(app, bpm);
    if first {
        changed(app);
    }
}

/// A tip, donation or effect: alerts, recent events, workflows and plugins.
fn announce(app: &AppHandle, a: Activity, payload: Value) {
    {
        let st = app.state::<IntegrationsState>();
        let mut i = st.lock();
        i.recent.push_front(a.clone());
        i.recent.truncate(RECENT_CAP);
    }
    let mut ev = Event::new(EventKind::Activity(a.kind));
    ev.platform = a.platform.clone();
    ev.user = a.user.clone();
    ev.amount = a.amount.clone();
    ev.message = a.message.clone();
    ev.payload = payload;
    crate::automation::emit(app, ev);
    app.state::<OverlayHub>().on_activity(a);
    changed(app);
}

/// The current heart rate, while readings arrive.
pub fn heart_rate(app: &AppHandle) -> Option<u32> {
    app.try_state::<IntegrationsState>()?.lock().heart.map(|h| h.0)
}

/// `{heartRate}`, `{charityRaised}` and `{charityGoal}`, where known.
pub fn live_values(app: &AppHandle) -> Vec<(&'static str, String)> {
    let Some(st) = app.try_state::<IntegrationsState>() else { return vec![] };
    let i = st.lock();
    let mut v = Vec::new();
    if let Some((bpm, _)) = i.heart {
        v.push(("heartRate", bpm.to_string()));
    }
    if let Some(c) = &i.charity {
        v.push(("charityRaised", c.raised.clone()));
        if let Some(g) = &c.goal {
            v.push(("charityGoal", g.clone()));
        }
    }
    v
}

/// Asks a connected app to do something.
pub async fn request(app: &AppHandle, s: Service, op: Op) -> Result<Value, String> {
    let handle = app.state::<IntegrationsState>().lock().running.get(&s).map(|r| r.handle.clone());
    match handle {
        Some(h) => h.request(op).await,
        None => Err(format!("{} is turned off (Integrations).", s.name())),
    }
}

pub async fn discord(app: &AppHandle, text: &str, mentions: bool) -> Result<(), String> {
    let hook = {
        let state = app.state::<AppState>();
        if !config(&state, Service::Discord).is_ok_and(|c| c.enabled) {
            return Err("Discord is turned off (Integrations).".into());
        }
        secret(&state, Service::Discord, "webhook").ok_or("The Discord webhook address is missing.")?
    };
    net::discord::post(&hook, text, mentions).await
}

// ----------------------------------------------------------------- commands

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceView {
    pub service: Service,
    pub name: &'static str,
    pub enabled: bool,
    pub status: Status,
    pub fields: Vec<Field>,
    /// Current values (defaults filled in), without secrets.
    pub options: BTreeMap<String, String>,
    pub secrets_set: Vec<&'static str>,
    pub has_sign_in: bool,
    pub sign_in: Option<SignIn>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationsOverview {
    pub services: Vec<ServiceView>,
    pub heart_rate: Option<u32>,
    pub charity: Option<Charity>,
    pub recent: Vec<Activity>,
}

/// Fields the user never fills in by hand: they come from signing in or from
/// the app's own permission question.
fn automatic(s: Service, field: &str) -> bool {
    matches!((s, field), (Service::CrowdControl | Service::VtubeStudio, "token"))
}

fn overview(state: &AppState, st: &IntegrationsState) -> CmdResult<IntegrationsOverview> {
    let mut services = Vec::new();
    for s in Service::ALL {
        let cfg = config(state, s)?;
        let secrets_set = s.fields().iter().filter(|f| f.kind == FieldKind::Secret && state.secrets.get(&key(s, f.key)).ok().flatten().is_some()).map(|f| f.key).collect();
        let i = st.lock();
        services.push(ServiceView {
            service: s,
            name: s.name(),
            enabled: cfg.enabled,
            status: if cfg.enabled { i.status.get(&s).cloned().unwrap_or(Status::Connecting) } else { Status::Off },
            fields: s.fields().iter().filter(|f| !automatic(s, f.key) && built_in(s, f.key).is_none()).copied().collect(),
            options: s.fields().iter().filter(|f| f.kind != FieldKind::Secret).map(|f| (f.key.to_string(), cfg.get(s, f.key))).collect(),
            secrets_set,
            has_sign_in: s.has_sign_in(),
            sign_in: i.sign_in.get(&s).cloned(),
        });
    }
    let i = st.lock();
    Ok(IntegrationsOverview { services, heart_rate: i.heart.map(|h| h.0), charity: i.charity.clone(), recent: i.recent.iter().cloned().collect() })
}

fn service(k: &str) -> CmdResult<Service> {
    Service::from_key(k).ok_or_else(|| invalid("Unknown integration."))
}

#[tauri::command]
pub async fn get_integrations(state: State<'_, AppState>, st: State<'_, IntegrationsState>) -> CmdResult<IntegrationsOverview> {
    overview(&state, &st)
}

/// Saves options and secrets (`None` deletes a secret), then reconnects.
#[tauri::command]
pub async fn save_integration(app: AppHandle, service: String, options: BTreeMap<String, String>, secrets: BTreeMap<String, Option<String>>) -> CmdResult<IntegrationsOverview> {
    let s = self::service(&service)?;
    let (state, st) = (app.state::<AppState>(), app.state::<IntegrationsState>());
    let mut cfg = config(&state, s)?;
    // Check everything before changing anything.
    let mut clean = Vec::new();
    for (k, v) in &options {
        clean.push((k.clone(), core::clean_option(s, k, v).map_err(payload)?));
    }
    let mut keys = Vec::new();
    for (k, v) in &secrets {
        match v {
            Some(v) => keys.push((k.clone(), Some(core::clean_secret(s, k, v).map_err(payload)?))),
            None if s.field(k).is_some_and(|f| f.kind == FieldKind::Secret) => keys.push((k.clone(), None)),
            None => return Err(invalid("Unknown setting.")),
        }
    }
    for (k, v) in keys {
        match v {
            Some(v) => state.secrets.set(&key(s, &k), &SecretString::new(v)).map_err(payload)?,
            None => state.secrets.delete(&key(s, &k)).map_err(payload)?,
        }
    }
    for (k, v) in clean {
        if v.is_empty() {
            cfg.options.remove(&k);
        } else {
            cfg.options.insert(k, v);
        }
    }
    state.with_db(|db| core::set(db.conn(), s, &cfg))?;
    if cfg.enabled {
        start(&app, s);
    }
    overview(&state, &st)
}

#[tauri::command]
pub async fn set_integration_enabled(app: AppHandle, service: String, enabled: bool) -> CmdResult<IntegrationsOverview> {
    let s = self::service(&service)?;
    let (state, st) = (app.state::<AppState>(), app.state::<IntegrationsState>());
    let mut cfg = config(&state, s)?;
    cfg.enabled = enabled;
    state.with_db(|db| core::set(db.conn(), s, &cfg))?;
    if enabled {
        start(&app, s);
    } else {
        stop(&app, s);
        changed(&app);
    }
    overview(&state, &st)
}

/// Starts signing in; the UI opens the returned address. Ends in the background.
#[tauri::command]
pub async fn integration_sign_in(app: AppHandle, service: String) -> CmdResult<SignIn> {
    let s = self::service(&service)?;
    if !s.has_sign_in() {
        return Err(invalid(format!("{} has no sign-in.", s.name())));
    }
    let (state, st) = (app.state::<AppState>(), app.state::<IntegrationsState>());
    let id = app_id(&config(&state, s)?, s).ok_or_else(|| invalid(if s == Service::Pulsoid { "Enter the client ID first, or paste an access token instead." } else { "Enter the Application ID first." }))?;
    let ep = st.ep.clone();
    let begun = match s {
        Service::Pulsoid => net::pulsoid::start_sign_in(&ep, &id).await,
        _ => net::crowdcontrol::start_sign_in(&ep, &id).await,
    }
    .map_err(|e| payload(CoreError::Engine(e)))?;
    let view = SignIn::Waiting { url: begun.url.clone(), code: begun.code.clone() };
    let generation = {
        let mut i = st.lock();
        i.sign_in_gen += 1;
        i.sign_in.insert(s, view.clone());
        i.sign_in_gen
    };
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        let deadline = now_millis() + begun.expires_secs as i64 * 1000;
        let outcome = loop {
            tokio::time::sleep(Duration::from_secs(begun.interval_secs)).await;
            if app2.state::<IntegrationsState>().lock().sign_in_gen != generation {
                return;
            }
            if now_millis() > deadline {
                break Err("The sign-in took too long. Start again.".to_string());
            }
            let polled = match s {
                Service::Pulsoid => net::pulsoid::poll_sign_in(&ep, &id, &begun).await,
                _ => net::crowdcontrol::poll_sign_in(&ep, &id, &begun).await,
            };
            match polled {
                Ok(SignInPoll::Pending) => {}
                Ok(SignInPoll::Done(t)) => break Ok(t),
                Err(e) => break Err(e),
            }
        };
        finish_sign_in(&app2, s, generation, outcome);
    });
    Ok(view)
}

fn finish_sign_in(app: &AppHandle, s: Service, generation: u64, outcome: Result<SecretString, String>) {
    let (state, st) = (app.state::<AppState>(), app.state::<IntegrationsState>());
    if st.lock().sign_in_gen != generation {
        return;
    }
    let saved = outcome.and_then(|t| state.secrets.set(&key(s, "token"), &t).map_err(|e| e.to_string()));
    match saved {
        Ok(()) => {
            st.lock().sign_in.remove(&s);
            // Signing in means the user wants it on.
            if let Ok(mut c) = config(&state, s) {
                c.enabled = true;
                let _ = state.with_db(|db| core::set(db.conn(), s, &c));
            }
            start(app, s);
        }
        Err(error) => {
            st.lock().sign_in.insert(s, SignIn::Failed { error });
        }
    }
    changed(app);
}

#[tauri::command]
pub async fn integration_cancel_sign_in(state: State<'_, AppState>, st: State<'_, IntegrationsState>, service: String) -> CmdResult<IntegrationsOverview> {
    let s = self::service(&service)?;
    {
        let mut i = st.lock();
        i.sign_in_gen += 1;
        i.sign_in.remove(&s);
    }
    overview(&state, &st)
}

/// Forgets the token and turns the integration off.
#[tauri::command]
pub async fn integration_sign_out(app: AppHandle, service: String) -> CmdResult<IntegrationsOverview> {
    let s = self::service(&service)?;
    let state = app.state::<AppState>();
    if s.field("token").is_some() {
        state.secrets.delete(&key(s, "token")).map_err(payload)?;
    }
    set_integration_enabled(app, service, false).await
}

/// Sends a sample through alerts, widgets and workflows (Discord: a message).
#[tauri::command]
pub async fn integration_test(app: AppHandle, service: String) -> CmdResult<()> {
    let s = self::service(&service)?;
    let kind = match s {
        Service::Pulsoid | Service::HypeRate => {
            heart(&app, 120);
            return Ok(());
        }
        Service::Discord => return discord(&app, "Test message from Rogue Studio.", false).await.map_err(|e| payload(CoreError::Engine(e))),
        Service::StreamerBot | Service::VtubeStudio => return Err(invalid("Try it with a step in Automation.")),
        Service::CrowdControl => ActivityKind::CrowdControl,
        Service::Streamlabs | Service::StreamElements => ActivityKind::Tip,
        Service::Tiltify | Service::DonorDrive => ActivityKind::CharityDonation,
    };
    let mut a = rogue_studio_overlay::test_activity(kind, now_millis());
    a.platform = s.key().into();
    let details = match kind {
        ActivityKind::CrowdControl => json!({ "effect": a.amount, "effectId": "test", "quantity": 1, "test": true }),
        _ => json!({ "amount": rogue_studio_core::automation::amount_number(&a.amount), "currency": "USD", "formatted": a.amount, "test": true }),
    };
    announce(&app, a, details);
    Ok(())
}

/// Actions, hotkeys, expressions and models to choose from in the editor.
#[tauri::command]
pub async fn integration_catalog(app: AppHandle, service: String) -> CmdResult<Value> {
    let s = self::service(&service)?;
    request(&app, s, Op::Catalog).await.map_err(|e| payload(CoreError::Engine(e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_secret_field_is_a_valid_keychain_key() {
        for s in Service::ALL {
            for f in s.fields() {
                assert!(key(s, f.key).as_str().starts_with("integration/"));
            }
        }
    }

    #[test]
    fn the_window_may_open_the_sign_in_pages() {
        // Tauri refuses addresses its capability file doesn't list.
        let caps = include_str!("../capabilities/default.json");
        for page in ["https://pulsoid.net/*", "https://auth.crowdcontrol.live/*"] {
            assert!(caps.contains(page), "{page}");
        }
    }

    #[test]
    fn automatic_fields_exist() {
        assert!(Service::CrowdControl.field("token").is_some() && Service::VtubeStudio.field("token").is_some());
        assert!(!automatic(Service::Pulsoid, "token"), "a Pulsoid token can also be pasted");
    }
}
