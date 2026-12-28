//! Connections to other apps and services (Milestone 10).
//!
//! Each module holds one service. [`spawn`] starts a connection that keeps
//! itself alive (reconnecting with growing pauses) and reports through
//! [`Update`]s; [`Handle::request`] asks an app to do something. Tokens come
//! in as [`SecretString`]s and refreshed ones go out as [`Update::Secret`];
//! storing them is the caller's job (OS keychain).

pub mod crowdcontrol;
pub mod discord;
pub mod donordrive;
pub mod hyperate;
pub mod pulsoid;
pub mod streamelements;
pub mod streamerbot;
pub mod streamlabs;
pub mod tiltify;
pub mod vtube;

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rogue_studio_chat::common::{Ws, WsError, backoff, open_ws};
use rogue_studio_core::integrations::{Service, ServiceConfig};
use rogue_studio_core::now_millis;
use rogue_studio_core::overlays::{Activity, ActivityKind};
use rogue_studio_core::secrets::SecretString;
use serde_json::Value;
use tokio::sync::{Mutex, mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

/// Service addresses. Tests point these at local stand-ins; release builds
/// always use the defaults. (Streamer.bot and VTube Studio are the user's
/// own programs: their address is a setting.)
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub pulsoid: String,
    pub pulsoid_ws: String,
    pub hyperate_ws: String,
    pub crowdcontrol: String,
    pub crowdcontrol_ws: String,
    pub streamlabs_ws: String,
    pub streamelements_ws: String,
    pub tiltify: String,
    /// `None`: https and the site from the settings.
    pub donordrive: Option<String>,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints {
            pulsoid: "https://pulsoid.net".into(),
            pulsoid_ws: "wss://dev.pulsoid.net/api/v1/data/real_time".into(),
            hyperate_ws: "wss://app.hyperate.io/socket/websocket".into(),
            crowdcontrol: "https://openapi.crowdcontrol.live".into(),
            crowdcontrol_ws: "wss://pubsub.crowdcontrol.live/".into(),
            streamlabs_ws: "wss://sockets.streamlabs.com/socket.io/".into(),
            streamelements_ws: "wss://astro.streamelements.com/".into(),
            tiltify: "https://v5api.tiltify.com".into(),
            donordrive: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Connecting,
    /// `detail`: who or what is connected, for the status line.
    Connected { detail: String },
    Retrying { reason: String, in_secs: u64 },
    /// Needs the user (a wrong key, a denied permission); it won't retry.
    Failed { error: String },
}

#[derive(Debug)]
pub enum Update {
    State(State),
    HeartRate(u32),
    /// A tip, donation or effect; `payload` has the details for `{payload.…}`.
    Activity { activity: Activity, payload: Value },
    Charity { raised: f64, goal: Option<f64>, currency: String },
    /// Streamer.bot ran an action or broadcast a custom event.
    StreamerBot { custom: bool, name: String, data: Value },
    /// A new token to keep in the keychain.
    Secret { key: &'static str, value: SecretString },
}

pub(crate) type Tx = mpsc::UnboundedSender<Update>;

/// What an app can be asked to do.
#[derive(Debug, Clone)]
pub enum Op {
    /// Actions, hotkeys, expressions and models to choose from.
    Catalog,
    RunAction { id: String, name: String, args: BTreeMap<String, String> },
    Hotkey { id: String },
    /// `None` switches it over.
    Expression { file: String, active: Option<bool> },
    Model { id: String },
}

pub(crate) struct Request {
    pub op: Op,
    pub reply: oneshot::Sender<Result<Value, String>>,
}

pub(crate) type Requests = Arc<Mutex<mpsc::UnboundedReceiver<Request>>>;

/// A running connection. Dropping it closes the connection.
pub struct Handle {
    task: tokio::task::AbortHandle,
    requests: mpsc::UnboundedSender<Request>,
    up: Arc<AtomicBool>,
    name: &'static str,
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Handle {
    pub fn is_up(&self) -> bool {
        self.up.load(Ordering::Relaxed)
    }

    pub async fn request(&self, op: Op) -> Result<Value, String> {
        if !self.is_up() {
            return Err(format!("{} isn't connected.", self.name));
        }
        let (reply, rx) = oneshot::channel();
        self.requests.send(Request { op, reply }).map_err(|_| format!("{} isn't connected.", self.name))?;
        match tokio::time::timeout(Duration::from_secs(10), rx).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => Err(format!("{} disconnected before it answered.", self.name)),
            Err(_) => Err(format!("{} didn't answer.", self.name)),
        }
    }
}

/// Why a session ended.
#[derive(Debug)]
pub(crate) enum End {
    /// Retrying can't help.
    Fatal(String),
    Retry(String),
}

impl End {
    /// A refused websocket: a wrong key won't get better by retrying.
    pub(crate) fn ws(e: WsError, bad_key: &str) -> End {
        match e.status {
            Some(401 | 403) => End::Fatal(bad_key.into()),
            _ => End::Retry(e.message),
        }
    }
}

/// What a session needs to report.
#[derive(Clone)]
pub(crate) struct Link {
    pub tx: Tx,
    up: Arc<AtomicBool>,
}

impl Link {
    pub fn connected(&self, detail: impl Into<String>) {
        self.up.store(true, Ordering::Relaxed);
        self.send(Update::State(State::Connected { detail: detail.into() }));
    }
    pub fn send(&self, u: Update) {
        let _ = self.tx.send(u);
    }
    pub fn activity(&self, kind: ActivityKind, service: Service, user: &str, amount: String, message: &str, payload: Value) {
        let user = user.trim();
        let activity = Activity {
            kind,
            platform: service.key().into(),
            user: if user.is_empty() { "Anonymous".into() } else { clip(user, 100) },
            amount: clip(&amount, 200),
            message: clip(message.trim(), 500),
            at_ms: now_millis(),
        };
        self.send(Update::Activity { activity, payload });
    }
}

pub(crate) fn clip(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect()
}

async fn supervise<F, Fut>(link: Link, mut session: F)
where
    F: FnMut(Link) -> Fut,
    Fut: Future<Output = End>,
{
    let mut attempt = 0;
    loop {
        link.send(Update::State(State::Connecting));
        let end = session(link.clone()).await;
        let was_up = link.up.swap(false, Ordering::Relaxed);
        match end {
            End::Fatal(error) => {
                link.send(Update::State(State::Failed { error }));
                return;
            }
            End::Retry(reason) => {
                attempt = if was_up { 1 } else { attempt + 1 };
                let in_secs = backoff(attempt);
                let reason = rogue_studio_core::redact::sanitize(&reason);
                tracing::info!(%reason, in_secs, "integration reconnecting");
                link.send(Update::State(State::Retrying { reason, in_secs }));
                tokio::time::sleep(Duration::from_secs(in_secs)).await;
            }
        }
    }
}

/// Everything a connection needs. `secret` reads the keychain.
pub struct Setup<'a> {
    pub endpoints: &'a Endpoints,
    pub config: &'a ServiceConfig,
    pub secret: &'a dyn Fn(&str) -> Option<SecretString>,
}

/// Starts a connection, or says what is missing.
pub fn spawn(rt: &tokio::runtime::Handle, service: Service, s: &Setup, tx: Tx) -> Result<Handle, String> {
    let up = Arc::new(AtomicBool::new(false));
    let link = Link { tx, up: up.clone() };
    let (requests, rx) = mpsc::unbounded_channel();
    let rx: Requests = Arc::new(Mutex::new(rx));
    let opt = |k: &str| s.config.get(service, k);
    let need = |k: &str| -> Result<SecretString, String> {
        (s.secret)(k).ok_or_else(|| {
            let label = service.field(k).map(|f| f.label).unwrap_or(k);
            if service == Service::CrowdControl { "Sign in with Crowd Control first.".to_string() } else { format!("{label} is missing.") }
        })
    };
    let need_opt = |k: &str| -> Result<String, String> {
        let v = opt(k);
        if v.is_empty() { Err(format!("{} is missing.", service.field(k).map(|f| f.label).unwrap_or(k))) } else { Ok(v) }
    };
    let ep = s.endpoints.clone();
    let port = || opt("port").parse::<u16>().map_err(|_| "The port is missing.".to_string());
    let task = match service {
        Service::Pulsoid => {
            let token = Arc::new(need("token")?);
            rt.spawn(supervise(link, move |l| pulsoid::session(ep.pulsoid_ws.clone(), token.clone(), l)))
        }
        Service::HypeRate => {
            let (id, key) = (need_opt("deviceId")?, Arc::new(need("apiKey")?));
            rt.spawn(supervise(link, move |l| hyperate::session(ep.hyperate_ws.clone(), id.clone(), key.clone(), l)))
        }
        Service::CrowdControl => {
            let shared = crowdcontrol::Shared::new(ep.crowdcontrol.clone(), ep.crowdcontrol_ws.clone(), need("token")?, opt("when") == "success")?;
            rt.spawn(supervise(link, move |l| crowdcontrol::session(shared.clone(), l)))
        }
        Service::Streamlabs => {
            let (token, seen) = (Arc::new(need("token")?), Seen::shared());
            rt.spawn(supervise(link, move |l| streamlabs::session(ep.streamlabs_ws.clone(), token.clone(), seen.clone(), l)))
        }
        Service::StreamElements => {
            let (token, seen) = (Arc::new(need("token")?), Seen::shared());
            rt.spawn(supervise(link, move |l| streamelements::session(ep.streamelements_ws.clone(), token.clone(), seen.clone(), l)))
        }
        Service::Tiltify => {
            let campaign = rogue_studio_core::integrations::tiltify_campaign(&need_opt("campaign")?).ok_or("The campaign address isn't one Rogue Studio understands.")?;
            let shared = tiltify::Shared::new(ep.tiltify.clone(), campaign, need_opt("clientId")?, need("clientSecret")?);
            rt.spawn(supervise(link, move |l| tiltify::session(shared.clone(), l)))
        }
        Service::DonorDrive => {
            let base = ep.donordrive.clone().unwrap_or_else(|| format!("https://{}", opt("site")));
            let shared = donordrive::Shared::new(base, opt("kind"), need_opt("id")?);
            rt.spawn(supervise(link, move |l| donordrive::session(shared.clone(), l)))
        }
        Service::StreamerBot => {
            let url = format!("ws://{}:{}{}", opt("host"), port()?, opt("endpoint"));
            let password = (s.secret)("password").map(Arc::new);
            rt.spawn(supervise(link, move |l| streamerbot::session(url.clone(), password.clone(), rx.clone(), l)))
        }
        Service::VtubeStudio => {
            let url = format!("ws://{}:{}", opt("host"), port()?);
            let token = Arc::new(std::sync::Mutex::new((s.secret)("token")));
            rt.spawn(supervise(link, move |l| vtube::session(url.clone(), token.clone(), rx.clone(), l)))
        }
        // A webhook has no connection to keep.
        Service::Discord => return Err("Discord has no connection to start.".into()),
    };
    Ok(Handle { task: task.abort_handle(), requests, up, name: service.name() })
}

// ----------------------------------------------------------------- helpers

/// Ids already announced, so a repeated or updated event shows once. Kept
/// across reconnections.
#[derive(Default)]
pub(crate) struct Seen {
    set: HashSet<String>,
    order: VecDeque<String>,
}

impl Seen {
    pub fn shared() -> Arc<std::sync::Mutex<Seen>> {
        Arc::default()
    }
    /// True the first time an id is given. Events without an id always count.
    pub fn first(&mut self, id: &str) -> bool {
        if id.is_empty() {
            return true;
        }
        if !self.set.insert(id.to_string()) {
            return false;
        }
        self.order.push_back(id.to_string());
        while self.order.len() > 2_000 {
            if let Some(old) = self.order.pop_front() {
                self.set.remove(&old);
            }
        }
        true
    }
}

pub(crate) fn locked<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

pub(crate) async fn dial(url: &str, what: &str) -> Result<Ws, WsError> {
    open_ws(url, what, &[]).await
}

pub(crate) async fn send_json(ws: &mut Ws, v: &Value) -> Result<(), End> {
    send_text(ws, v.to_string()).await
}

pub(crate) async fn send_text(ws: &mut Ws, t: impl Into<String>) -> Result<(), End> {
    ws.send(Message::text(t.into())).await.map_err(|e| End::Retry(format!("The connection was lost: {e}")))
}

/// The next text message. Pings are answered by the library while reading.
/// Safe to use inside `select!`.
pub(crate) async fn next_text(ws: &mut Ws, what: &str) -> Result<String, End> {
    loop {
        match ws.next().await {
            Some(Ok(Message::Text(t))) => return Ok(t.as_str().to_string()),
            Some(Ok(Message::Close(c))) => {
                let why = c.map(|c| c.reason.as_str().to_string()).filter(|r| !r.is_empty());
                return Err(End::Retry(match why {
                    Some(r) => format!("{what} closed the connection: {r}"),
                    None => format!("{what} closed the connection."),
                }));
            }
            Some(Ok(_)) => {}
            Some(Err(e)) => return Err(End::Retry(format!("The connection to {what} was lost: {e}"))),
            None => return Err(End::Retry(format!("{what} closed the connection."))),
        }
    }
}

pub(crate) async fn next_json(ws: &mut Ws, what: &str) -> Result<Value, End> {
    loop {
        if let Ok(v) = serde_json::from_str(&next_text(ws, what).await?) {
            return Ok(v);
        }
    }
}

/// `next_json` that gives up: for replies that must come soon.
pub(crate) async fn reply_json(ws: &mut Ws, what: &str) -> Result<Value, End> {
    tokio::time::timeout(Duration::from_secs(15), next_json(ws, what)).await.unwrap_or_else(|_| Err(End::Retry(format!("{what} didn't answer."))))
}

/// Percent-encodes a query value.
pub(crate) fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// A number sent as a number or as text ("13.37").
pub(crate) fn number(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).filter(|n| n.is_finite())
}

/// Text, or a number as text (ids come both ways).
pub(crate) fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// A device's plausible reading; monitors report 0 while they search.
pub(crate) fn plausible(bpm: Option<f64>) -> Option<u32> {
    bpm.map(|b| b.round()).filter(|b| (20.0..=300.0).contains(b)).map(|b| b as u32)
}

/// Sign-in in the browser: open `url`, then poll.
#[derive(Debug, Clone, PartialEq)]
pub struct SignInStart {
    pub url: String,
    pub code: String,
    pub expires_secs: u64,
    pub interval_secs: u64,
    /// What polling needs; never shown.
    pub device: String,
    pub verifier: String,
}

#[derive(Debug)]
pub enum SignInPoll {
    Pending,
    Done(SecretString),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seen_ids_count_once_and_are_bounded() {
        let mut s = Seen::default();
        assert!(s.first("a") && !s.first("a"));
        assert!(s.first("") && s.first(""));
        for i in 0..3_000 {
            s.first(&format!("n{i}"));
        }
        assert_eq!((s.set.len(), s.order.len()), (2_000, 2_000));
        assert!(s.first("a"), "forgotten after 2,000 newer ones");
    }

    #[test]
    fn small_parsers() {
        assert_eq!(enc("a b/ü&"), "a%20b%2F%C3%BC%26");
        assert_eq!(number(&serde_json::json!("13.37")), Some(13.37));
        assert_eq!(number(&serde_json::json!("NaN")), None);
        assert_eq!(text(&serde_json::json!(42)), "42");
        assert_eq!((plausible(Some(0.0)), plausible(Some(72.4)), plausible(Some(900.0))), (None, Some(72), None));
        assert_eq!(clip("a\u{7}bcd", 3), "abc");
    }
}
