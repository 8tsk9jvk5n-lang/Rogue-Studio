//! Runs one plugin in its own QuickJS runtime on its own thread.
//!
//! The runtime has no file, process or network access of its own: the only
//! way out is `host.call`, which checks the plugin's grant, its manifest
//! declarations and rate limits. Memory is capped, and every entry into
//! plugin code has a time limit enforced by QuickJS's interrupt handler;
//! a plugin that keeps running over is stopped.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rogue_studio_core::plugins::{Grant, Manifest, Permission};
use rquickjs::{Context, Ctx, Exception, Function, Object, Persistent, Runtime};
use serde::Serialize;
use serde_json::{Value, json};

use crate::host::{Host, HttpRequest, HttpResponse, LogLevel, Op};

/// A plugin with no timer sleeps this long at most between messages.
const IDLE_WAIT: Duration = Duration::from_secs(3600);
const PRELUDE: &str = include_str!("prelude.js");

/// Resource limits for one plugin.
#[derive(Debug, Clone)]
pub struct Limits {
    pub memory_bytes: usize,
    /// Each event handler, timer or promise job.
    pub call_time: Duration,
    /// Running the plugin's main file.
    pub start_time: Duration,
    /// An automation step provided by the plugin.
    pub action_time: Duration,
    pub max_timers: usize,
    pub min_timeout: Duration,
    pub min_interval: Duration,
    /// Time-limit overruns within `strike_window` before the plugin is stopped.
    pub max_strikes: usize,
    pub strike_window: Duration,
    /// Tests only: allow http:// and loopback addresses.
    pub allow_loopback_http: bool,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            memory_bytes: 32 * 1024 * 1024,
            call_time: Duration::from_millis(500),
            start_time: Duration::from_secs(2),
            action_time: Duration::from_secs(10),
            max_timers: 50,
            min_timeout: Duration::from_millis(10),
            min_interval: Duration::from_secs(1),
            max_strikes: 3,
            strike_window: Duration::from_secs(600),
            allow_loopback_http: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "state", content = "message")]
pub enum Status {
    Starting,
    Running,
    Stopped,
    /// Stopped because of an error (start failure, too slow, out of memory).
    Failed(String),
}

/// What starts a plugin.
#[derive(Debug, Clone)]
pub struct PluginSpec {
    pub manifest: Manifest,
    pub grant: Grant,
    /// The main file's source.
    pub code: String,
    pub limits: Limits,
}

enum Msg {
    Event { kind: String, data: Value },
    Action { call_id: u64, id: String, params: Value, event: Value, reply: SyncSender<Result<Value, String>> },
    Http { id: u64, result: Result<HttpResponse, String> },
    Stop,
}

/// A running plugin. Dropping it stops the plugin.
pub struct PluginHandle {
    id: String,
    tx: Sender<Msg>,
    thread: Option<JoinHandle<()>>,
    status: Arc<Mutex<Status>>,
    subscriptions: Arc<Mutex<HashSet<String>>>,
    action_time: Duration,
}

static CALLS: AtomicU64 = AtomicU64::new(1);

/// Which permission an event subscription needs.
pub fn event_permission(kind: &str) -> Result<Option<Permission>, String> {
    Ok(match kind {
        "chat" => Some(Permission::EventsChat),
        "alert" => Some(Permission::EventsAlerts),
        "streamStarted" | "streamStopped" | "recordingStarted" | "recordingStopped" | "sceneChanged" => Some(Permission::EventsStream),
        "settingsChanged" => None,
        other => return Err(format!("Unknown event \"{other}\". Events: chat, alert, streamStarted, streamStopped, recordingStarted, recordingStopped, sceneChanged, settingsChanged.")),
    })
}

impl PluginHandle {
    pub fn start(spec: PluginSpec, host: Arc<dyn Host>) -> PluginHandle {
        let (tx, rx) = channel();
        let status = Arc::new(Mutex::new(Status::Starting));
        let subscriptions = Arc::new(Mutex::new(HashSet::new()));
        let id = spec.manifest.id.clone();
        let action_time = spec.limits.action_time;
        let (status2, subs2, tx2) = (status.clone(), subscriptions.clone(), tx.clone());
        let thread = std::thread::Builder::new()
            .name(format!("plugin-{id}"))
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let id = spec.manifest.id.clone();
                let result = run(spec, host.clone(), rx, tx2, status2.clone(), subs2);
                let mut st = status2.lock().unwrap_or_else(|p| p.into_inner());
                match result {
                    Ok(()) => {
                        if !matches!(*st, Status::Failed(_)) {
                            *st = Status::Stopped;
                        }
                    }
                    Err(e) => {
                        host.log(&id, LogLevel::Error, &format!("Stopped: {e}"));
                        *st = Status::Failed(e);
                    }
                }
            })
            .expect("plugin thread");
        PluginHandle { id, tx, thread: Some(thread), status, subscriptions, action_time }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn is_running(&self) -> bool {
        matches!(self.status(), Status::Running | Status::Starting)
    }

    /// Delivers an app event if the plugin subscribed to it (it could only
    /// subscribe with the matching permission).
    pub fn event(&self, kind: &str, data: Value) {
        if self.subscriptions.lock().unwrap_or_else(|p| p.into_inner()).contains(kind) {
            let _ = self.tx.send(Msg::Event { kind: kind.into(), data });
        }
    }

    pub fn subscribed(&self, kind: &str) -> bool {
        self.subscriptions.lock().unwrap_or_else(|p| p.into_inner()).contains(kind)
    }

    /// Runs one of the plugin's actions and waits for its result (blocking).
    pub fn call_action(&self, id: &str, params: Value, event: Value) -> Result<Value, String> {
        if !self.is_running() {
            return Err("The plugin isn't running.".into());
        }
        let (reply, rx) = sync_channel(1);
        let call_id = CALLS.fetch_add(1, Ordering::Relaxed);
        self.tx.send(Msg::Action { call_id, id: id.into(), params, event, reply }).map_err(|_| "The plugin isn't running.".to_string())?;
        match rx.recv_timeout(self.action_time + Duration::from_secs(1)) {
            Ok(r) => r,
            Err(_) => Err(format!("The plugin action took longer than {} s.", self.action_time.as_secs())),
        }
    }

    /// Tells the plugin its settings changed.
    pub fn settings_changed(&self) {
        self.event("settingsChanged", Value::Null);
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        let _ = self.tx.send(Msg::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for PluginHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

// ------------------------------------------------------------------ limits

struct Bucket {
    max: usize,
    per: Duration,
    hits: VecDeque<Instant>,
}

impl Bucket {
    fn new(max: usize, per_secs: u64) -> Bucket {
        Bucket { max, per: Duration::from_secs(per_secs), hits: VecDeque::new() }
    }

    fn take(&mut self, now: Instant) -> bool {
        while self.hits.front().is_some_and(|t| now.duration_since(*t) >= self.per) {
            self.hits.pop_front();
        }
        if self.hits.len() >= self.max {
            return false;
        }
        self.hits.push_back(now);
        true
    }
}

struct Timer {
    due: Instant,
    every: Option<Duration>,
}

struct State {
    plugin: String,
    manifest: Manifest,
    grant: Grant,
    limits: Limits,
    host: Arc<dyn Host>,
    tx: Sender<Msg>,
    subscriptions: Arc<Mutex<HashSet<String>>>,
    dispatcher: Option<Persistent<Function<'static>>>,
    timers: BTreeMap<u64, Timer>,
    http_next: u64,
    http_open: usize,
    replies: HashMap<u64, (SyncSender<Result<Value, String>>, Instant)>,
    actions: HashSet<String>,
    buckets: HashMap<&'static str, Bucket>,
    log_dropped: bool,
}

impl State {
    fn limit(&mut self, class: &'static str) -> Result<(), String> {
        let (max, per) = match class {
            "chat" => (20, 60),
            "http" => (30, 60),
            "emit" => (60, 60),
            "widget" => (600, 60),
            "write" => (600, 60),
            "scenes" => (60, 60),
            "recording" => (10, 60),
            "log" => (300, 60),
            _ => (600, 60),
        };
        if self.buckets.entry(class).or_insert_with(|| Bucket::new(max, per)).take(Instant::now()) {
            Ok(())
        } else {
            Err(format!("Too many requests: at most {max} {class} calls a minute."))
        }
    }

    fn need(&self, p: Permission) -> Result<(), String> {
        if self.grant.allows(p) {
            Ok(())
        } else {
            Err(format!("Permission denied: this plugin wasn't allowed \"{}\" ({}).", p.key(), p.describe().to_lowercase()))
        }
    }
}

fn arg_str(a: &Value, key: &str) -> Result<String, String> {
    a.get(key).and_then(Value::as_str).map(str::to_string).ok_or_else(|| format!("\"{key}\" is required."))
}

/// Checks a URL against the plugin's approved hosts. Returns the host.
pub fn check_url(url: &str, grant: &Grant, allow_loopback_http: bool) -> Result<String, String> {
    let (scheme, rest) = url.split_once("://").ok_or("Not a URL.")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return Err("URLs with a user name or password aren't allowed.".into());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.contains(']') || h.ends_with(']') => (h, Some(p)),
        _ => (authority, None),
    };
    let host = host.to_ascii_lowercase();
    if allow_loopback_http && (host == "127.0.0.1" || host == "localhost") && (scheme == "http" || scheme == "https") {
        return Ok(host);
    }
    if scheme != "https" {
        return Err("Only https:// addresses are allowed.".into());
    }
    if port.is_some_and(|p| p != "443") {
        return Err("Only the standard https port is allowed.".into());
    }
    if !grant.allows(Permission::Network) {
        return Err("Permission denied: this plugin wasn't allowed to connect to the internet.".into());
    }
    if !grant.allows_host(&host) {
        return Err(format!("Permission denied: \"{host}\" isn't one of the hosts this plugin may connect to ({}).", grant.network.join(", ")));
    }
    Ok(host)
}

const FORBIDDEN_HEADERS: &[&str] = &["host", "cookie", "content-length", "connection", "transfer-encoding", "upgrade", "te", "trailer", "expect", "keep-alive"];

fn http_request(s: &State, a: &Value) -> Result<HttpRequest, String> {
    let url = arg_str(a, "url")?;
    check_url(&url, &s.grant, s.limits.allow_loopback_http)?;
    let method = a.get("method").and_then(Value::as_str).unwrap_or("GET").to_ascii_uppercase();
    if !["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"].contains(&method.as_str()) {
        return Err(format!("HTTP method {method} isn't allowed."));
    }
    let mut headers = BTreeMap::new();
    if let Some(h) = a.get("headers").and_then(Value::as_object) {
        if h.len() > 20 {
            return Err("At most 20 headers.".into());
        }
        for (k, v) in h {
            let name = k.to_ascii_lowercase();
            if FORBIDDEN_HEADERS.contains(&name.as_str()) || name.starts_with("proxy-") || name.starts_with("sec-") {
                return Err(format!("The header \"{k}\" can't be set."));
            }
            let v = v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
            if v.len() > 4_000 || v.contains(['\r', '\n']) || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(format!("The header \"{k}\" isn't valid."));
            }
            headers.insert(k.clone(), v);
        }
    }
    let body = a.get("body").and_then(Value::as_str).map(str::to_string);
    if body.as_ref().is_some_and(|b| b.len() > 256 * 1024) {
        return Err("Request bodies are limited to 256 KB.".into());
    }
    Ok(HttpRequest { url, method, headers, body, allowed_hosts: s.grant.network.clone() })
}

/// One `host.call` from plugin code.
fn host_call(state: &Rc<RefCell<State>>, op: &str, args: &str) -> Result<Value, String> {
    if args.len() > 512 * 1024 {
        return Err("The request is too large.".into());
    }
    let a: Value = serde_json::from_str(args).map_err(|e| e.to_string())?;
    let mut s = state.borrow_mut();
    let run = |s: &mut State, class: &'static str, op: Op| -> Result<Value, String> {
        if let Some(p) = op.permission() {
            s.need(p)?;
        }
        s.limit(class)?;
        let (host, plugin) = (s.host.clone(), s.plugin.clone());
        host.op(&plugin, op)
    };
    match op {
        "info" => Ok(json!({ "id": s.manifest.id, "name": s.manifest.name, "version": s.manifest.version })),
        "log" => {
            let level = match a.get("level").and_then(Value::as_str) {
                Some("error") => LogLevel::Error,
                Some("warn") => LogLevel::Warn,
                Some("debug") => LogLevel::Debug,
                _ => LogLevel::Info,
            };
            let msg: String = a.get("message").and_then(Value::as_str).unwrap_or("").chars().take(4_000).collect();
            if s.limit("log").is_ok() {
                s.log_dropped = false;
                s.host.log(&s.plugin, level, &msg);
            } else if !s.log_dropped {
                s.log_dropped = true;
                s.host.log(&s.plugin, LogLevel::Warn, "Too many log lines; some were dropped.");
            }
            Ok(Value::Null)
        }
        "subscribe" => {
            let kind = arg_str(&a, "type")?;
            if let Some(p) = event_permission(&kind)? {
                s.need(p)?;
            }
            s.subscriptions.lock().unwrap_or_else(|p| p.into_inner()).insert(kind);
            Ok(Value::Null)
        }
        "registerAction" => {
            let id = arg_str(&a, "id")?;
            if s.manifest.action(&id).is_none() {
                return Err(format!("The action \"{id}\" isn't declared in plugin.json \"actions\"."));
            }
            s.actions.insert(id);
            Ok(Value::Null)
        }
        "actionDone" => {
            let call_id = a.get("callId").and_then(Value::as_u64).unwrap_or(0);
            if let Some((reply, _)) = s.replies.remove(&call_id) {
                let result = if a.get("ok").and_then(Value::as_bool) == Some(true) {
                    let v = a.get("value").cloned().unwrap_or(Value::Null);
                    if v.to_string().len() > 64 * 1024 { Err("The action's result is too large.".into()) } else { Ok(v) }
                } else {
                    Err(a.get("error").and_then(Value::as_str).unwrap_or("The action failed.").chars().take(500).collect())
                };
                let _ = reply.send(result);
            }
            Ok(Value::Null)
        }
        "timer" => {
            let id = a.get("id").and_then(Value::as_u64).ok_or("Bad timer.")?;
            let repeat = a.get("repeat").and_then(Value::as_bool).unwrap_or(false);
            if s.timers.len() >= s.limits.max_timers {
                return Err(format!("At most {} timers at once.", s.limits.max_timers));
            }
            let ms = a.get("ms").and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 86_400_000.0);
            let min = if repeat { s.limits.min_interval } else { s.limits.min_timeout };
            let d = Duration::from_millis(ms as u64).max(min);
            s.timers.insert(id, Timer { due: Instant::now() + d, every: repeat.then_some(d) });
            Ok(Value::Null)
        }
        "clearTimer" => {
            if let Some(id) = a.get("id").and_then(Value::as_u64) {
                s.timers.remove(&id);
            }
            Ok(Value::Null)
        }
        "emit" => {
            let trigger = arg_str(&a, "trigger")?;
            if !s.manifest.triggers.iter().any(|t| t.id == trigger) {
                return Err(format!("The trigger \"{trigger}\" isn't declared in plugin.json \"triggers\"."));
            }
            let data = a.get("data").cloned().unwrap_or(Value::Null);
            if data.to_string().len() > 16 * 1024 {
                return Err("Trigger data is limited to 16 KB.".into());
            }
            run(&mut s, "emit", Op::Emit { trigger, data })
        }
        "widgets.send" => {
            let widget = arg_str(&a, "widget")?;
            if !s.manifest.widgets.iter().any(|w| w.id == widget) {
                return Err(format!("The widget \"{widget}\" isn't declared in plugin.json \"widgets\"."));
            }
            let data = a.get("data").cloned().unwrap_or(Value::Null);
            if data.to_string().len() > 64 * 1024 {
                return Err("Widget data is limited to 64 KB.".into());
            }
            run(&mut s, "widget", Op::WidgetSend { widget, data })
        }
        "chat.send" => {
            let text = arg_str(&a, "text")?;
            if text.trim().is_empty() || text.chars().count() > 500 {
                return Err("Chat messages are 1–500 characters.".into());
            }
            run(&mut s, "chat", Op::SendChat { text, platform: a.get("platform").and_then(Value::as_str).map(str::to_string) })
        }
        "scenes.list" => run(&mut s, "read", Op::ScenesList),
        "scenes.current" => run(&mut s, "read", Op::CurrentScene),
        "scenes.switch" => {
            let scene = arg_str(&a, "scene")?;
            run(&mut s, "scenes", Op::SwitchScene { scene })
        }
        "scenes.sourceVisible" => {
            let (scene, source) = (arg_str(&a, "scene")?, arg_str(&a, "source")?);
            let visible = a.get("visible").and_then(Value::as_bool).unwrap_or(true);
            run(&mut s, "scenes", Op::SourceVisible { scene, source, visible })
        }
        "recording.start" => run(&mut s, "recording", Op::StartRecording),
        "recording.stop" => run(&mut s, "recording", Op::StopRecording),
        "recording.saveReplay" => run(&mut s, "recording", Op::SaveReplay),
        "variables.get" => {
            let name = arg_str(&a, "name")?;
            run(&mut s, "read", Op::GetVar { name })
        }
        "variables.set" => {
            let (name, value) = (arg_str(&a, "name")?, arg_str(&a, "value")?);
            run(&mut s, "write", Op::SetVar { name, value })
        }
        "storage.get" => {
            let key = arg_str(&a, "key")?;
            run(&mut s, "read", Op::StorageGet { key })
        }
        "storage.set" => {
            let key = arg_str(&a, "key")?;
            run(&mut s, "write", Op::StorageSet { key, value: a.get("value").cloned().unwrap_or(Value::Null) })
        }
        "storage.delete" => {
            let key = arg_str(&a, "key")?;
            run(&mut s, "write", Op::StorageDelete { key })
        }
        "storage.keys" => run(&mut s, "read", Op::StorageKeys),
        "settings.get" => {
            let key = arg_str(&a, "key")?;
            if !s.manifest.settings.iter().any(|f| f.key == key) {
                return Err(format!("\"{key}\" isn't a setting in plugin.json."));
            }
            run(&mut s, "read", Op::GetSetting { key })
        }
        "http" => {
            let req = http_request(&s, &a)?;
            if s.http_open >= 4 {
                return Err("At most 4 requests at once.".into());
            }
            s.limit("http")?;
            s.http_next += 1;
            s.http_open += 1;
            let id = s.http_next;
            let tx = s.tx.clone();
            let (host, plugin) = (s.host.clone(), s.plugin.clone());
            drop(s);
            host.http(&plugin, req, Box::new(move |result| {
                let _ = tx.send(Msg::Http { id, result });
            }));
            Ok(json!(id))
        }
        other => Err(format!("Unknown request \"{other}\".")),
    }
}

// ------------------------------------------------------------------ runtime

fn exception_text(ctx: &Ctx<'_>) -> String {
    value_text(&ctx.catch())
}

fn value_text(v: &rquickjs::Value<'_>) -> String {
    if let Some(e) = v.as_exception() {
        let msg = e.message().unwrap_or_default();
        let stack = e.stack().unwrap_or_default();
        return if stack.is_empty() { msg } else { format!("{msg}\n{stack}") };
    }
    if v.is_null() || v.is_undefined() {
        // QuickJS throws null when it can't even allocate the error object.
        return "It ran out of memory (plugins have a memory limit).".into();
    }
    v.as_string().and_then(|s| s.to_string().ok()).unwrap_or_else(|| format!("{v:?}"))
}

struct Engine {
    ctx: Context,
    /// Kept alive for the context (dropped after it).
    _rt: Runtime,
    deadline: Rc<Cell<Option<Instant>>>,
    state: Rc<RefCell<State>>,
    strikes: VecDeque<Instant>,
}

impl Drop for Engine {
    fn drop(&mut self) {
        // Values saved outside the runtime must go before the runtime does.
        let mut s = self.state.borrow_mut();
        s.dispatcher = None;
        s.replies.clear();
        s.timers.clear();
    }
}

#[derive(Debug)]
enum Entry {
    Ok,
    /// The script threw (logged).
    Threw,
    /// Ran past its time limit.
    TooSlow,
}

impl Engine {
    /// Runs `f` with a deadline, then pending promise jobs within the same deadline.
    fn enter(&mut self, limit: Duration, what: &str, f: impl FnOnce(&Ctx<'_>) -> rquickjs::Result<()>) -> Entry {
        let until = Instant::now() + limit;
        self.deadline.set(Some(until));
        let mut threw = None;
        let mut job_errors = Vec::new();
        self.ctx.with(|ctx| {
            if f(&ctx).is_err() {
                threw = Some(exception_text(&ctx));
            }
            // Promise jobs (async functions, .then) run within the same deadline.
            loop {
                match ctx.drain_jobs() {
                    Ok(()) => break,
                    Err(e) => {
                        job_errors.push(e.into_value(&ctx).map(|v| value_text(&v)).unwrap_or_else(|_| "a promise job failed".into()));
                        if Instant::now() > until {
                            break;
                        }
                    }
                }
            }
        });
        self.deadline.set(None);
        if threw.is_some() || !job_errors.is_empty() {
            // Frees what a failed call left behind (e.g. after hitting the memory limit).
            self._rt.run_gc();
        }
        let late = Instant::now() > until;
        let (host, plugin) = {
            let s = self.state.borrow();
            (s.host.clone(), s.plugin.clone())
        };
        if late {
            host.log(&plugin, LogLevel::Error, &format!("{what} took longer than {} ms and was stopped.", limit.as_millis()));
            return Entry::TooSlow;
        }
        for e in job_errors {
            host.log(&plugin, LogLevel::Error, &format!("{what}: {e}"));
        }
        if let Some(e) = threw {
            host.log(&plugin, LogLevel::Error, &format!("{what}: {e}"));
            return Entry::Threw;
        }
        Entry::Ok
    }

    fn dispatch(&mut self, kind: &str, data: Value, what: &str) -> Entry {
        let limit = self.state.borrow().limits.call_time;
        let Some(f) = self.state.borrow().dispatcher.clone() else { return Entry::Ok };
        let json = data.to_string();
        let kind = kind.to_string();
        self.enter(limit, what, move |ctx| {
            let f = f.restore(ctx)?;
            f.call::<_, ()>((kind, json))
        })
    }

    /// Records a time-limit overrun; true when the plugin must stop.
    fn strike(&mut self) -> bool {
        let (max, window) = {
            let s = self.state.borrow();
            (s.limits.max_strikes, s.limits.strike_window)
        };
        let now = Instant::now();
        self.strikes.push_back(now);
        while self.strikes.front().is_some_and(|t| now.duration_since(*t) > window) {
            self.strikes.pop_front();
        }
        self.strikes.len() >= max
    }
}

fn run(spec: PluginSpec, host: Arc<dyn Host>, rx: Receiver<Msg>, tx: Sender<Msg>, status: Arc<Mutex<Status>>, subscriptions: Arc<Mutex<HashSet<String>>>) -> Result<(), String> {
    let rt = Runtime::new().map_err(|e| e.to_string())?;
    rt.set_memory_limit(spec.limits.memory_bytes);
    rt.set_max_stack_size(1024 * 1024);
    let deadline: Rc<Cell<Option<Instant>>> = Rc::new(Cell::new(None));
    let d2 = deadline.clone();
    rt.set_interrupt_handler(Some(Box::new(move || d2.get().is_some_and(|d| Instant::now() > d))));
    let ctx = Context::full(&rt).map_err(|e| e.to_string())?;
    let state = Rc::new(RefCell::new(State {
        plugin: spec.manifest.id.clone(),
        manifest: spec.manifest.clone(),
        grant: spec.grant.clone(),
        limits: spec.limits.clone(),
        host: host.clone(),
        tx,
        subscriptions,
        dispatcher: None,
        timers: BTreeMap::new(),
        http_next: 0,
        http_open: 0,
        replies: HashMap::new(),
        actions: HashSet::new(),
        buckets: HashMap::new(),
        log_dropped: false,
    }));

    // The one native entry point.
    let installed = ctx.with(|ctx| -> rquickjs::Result<()> {
        let obj = Object::new(ctx.clone())?;
        let st = state.clone();
        obj.set(
            "call",
            Function::new(ctx.clone(), move |ctx: Ctx<'_>, op: String, args: String| -> rquickjs::Result<String> {
                match host_call(&st, &op, &args) {
                    Ok(v) => Ok(if v.is_null() { String::new() } else { v.to_string() }),
                    Err(e) => Err(Exception::throw_message(&ctx, &e)),
                }
            })?,
        )?;
        let st = state.clone();
        obj.set(
            "setDispatcher",
            Function::new(ctx.clone(), move |f: Function<'_>| -> rquickjs::Result<()> {
                let ctx = f.ctx().clone();
                st.borrow_mut().dispatcher = Some(Persistent::save(&ctx, f));
                Ok(())
            })?,
        )?;
        ctx.globals().set("__host", obj)?;
        ctx.eval::<(), _>(PRELUDE)?;
        Ok(())
    });
    let failed = installed.is_err().then(|| ctx.with(|ctx| exception_text(&ctx)));
    let mut engine = Engine { ctx, _rt: rt, deadline, state: state.clone(), strikes: VecDeque::new() };
    if let Some(msg) = failed {
        return Err(format!("The plugin API couldn't be set up: {msg}"));
    }

    let start_time = spec.limits.start_time;
    let code = spec.code;
    let name = spec.manifest.main.clone();
    match engine.enter(start_time, "Starting", move |ctx| {
        let mut opts = rquickjs::context::EvalOptions::default();
        opts.global = true;
        opts.strict = false;
        let _ = name;
        ctx.eval_with_options::<(), _>(code.as_bytes(), opts)
    }) {
        Entry::Ok => {}
        Entry::Threw => return Err("The plugin's code failed when it started (see the log).".into()),
        Entry::TooSlow => return Err(format!("The plugin took longer than {} s to start.", start_time.as_secs())),
    }
    *status.lock().unwrap_or_else(|p| p.into_inner()) = Status::Running;

    loop {
        // Next wake: a timer or an action deadline; without either, only a message.
        let now = Instant::now();
        let next = {
            let s = state.borrow();
            let t = s.timers.values().map(|t| t.due).min();
            let a = s.replies.values().map(|(_, d)| *d).min();
            [t, a].into_iter().flatten().min().unwrap_or(now + IDLE_WAIT)
        };
        let wait = next.saturating_duration_since(now);
        let mut outcome = Entry::Ok;
        match rx.recv_timeout(wait) {
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Ok(Msg::Event { kind, data }) => {
                outcome = engine.dispatch("event", json!({ "type": kind, "data": data }), &format!("\"{kind}\" handler"));
            }
            Ok(Msg::Http { id, result }) => {
                {
                    let mut s = state.borrow_mut();
                    s.http_open = s.http_open.saturating_sub(1);
                }
                let payload = match result {
                    Ok(r) => json!({ "id": id, "status": r.status, "headers": r.headers, "body": r.body }),
                    Err(e) => json!({ "id": id, "error": e }),
                };
                outcome = engine.dispatch("http", payload, "HTTP response");
            }
            Ok(Msg::Action { call_id, id, params, event, reply }) => {
                let (declared, registered, until) = {
                    let s = state.borrow();
                    (s.manifest.action(&id).is_some(), s.actions.contains(&id), Instant::now() + s.limits.action_time)
                };
                if !declared {
                    let _ = reply.send(Err(format!("The plugin has no action \"{id}\".")));
                } else if !registered {
                    let _ = reply.send(Err(format!("The plugin didn't register \"{id}\" with rogue.action.")));
                } else {
                    state.borrow_mut().replies.insert(call_id, (reply, until));
                    outcome = engine.dispatch("action", json!({ "callId": call_id, "id": id, "params": params, "event": event }), &format!("Action \"{id}\""));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if matches!(outcome, Entry::TooSlow) && engine.strike() {
            return Err("It kept running longer than allowed and was stopped.".into());
        }
        // Timers that are due.
        let due: Vec<u64> = {
            let mut s = state.borrow_mut();
            let now = Instant::now();
            let ids: Vec<u64> = s.timers.iter().filter(|(_, t)| t.due <= now).map(|(id, _)| *id).collect();
            for id in &ids {
                let keep = match s.timers.get_mut(id) {
                    Some(t) => match t.every {
                        Some(e) => {
                            t.due = now + e;
                            true
                        }
                        None => false,
                    },
                    None => false,
                };
                if !keep {
                    s.timers.remove(id);
                }
            }
            ids
        };
        for id in due {
            if matches!(engine.dispatch("timer", json!({ "id": id }), "Timer"), Entry::TooSlow) && engine.strike() {
                return Err("It kept running longer than allowed and was stopped.".into());
            }
        }
        // Actions that never answered.
        let now = Instant::now();
        let expired: Vec<u64> = state.borrow().replies.iter().filter(|(_, (_, d))| *d <= now).map(|(id, _)| *id).collect();
        for id in expired {
            if let Some((reply, _)) = state.borrow_mut().replies.remove(&id) {
                let _ = reply.send(Err("The plugin action didn't finish in time.".into()));
            }
        }
    }
}
