//! The chatbot wired to every chat platform at once (Twitch, YouTube, Kick,
//! Facebook).
//!
//! Each platform connection runs its own task and feeds chat events here; the
//! bot's rules (`rogue-studio-core::bot`) decide; replies and moderation go
//! back to the platform the message came from, while timers and giveaway
//! announcements go to every connected chat. Tokens and client secrets live
//! in the OS keychain only.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rogue_studio_chat::auth::{self, AuthError, Poll};
use rogue_studio_chat::common::{Outbound, PlatformHandle, Tokens};
use rogue_studio_chat::facebook::{self, Page};
use rogue_studio_chat::helix::Helix;
use rogue_studio_chat::twitch::{self, Auth, ChatConfig, ChatEvent, ChatHandle, ChatState};
use rogue_studio_chat::{Endpoints, eventsub, kick, youtube};
use rogue_studio_core::bot::commands::{self, CommandInput};
use rogue_studio_core::bot::giveaways::{self, Giveaway, GiveawayInput};
use rogue_studio_core::bot::loyalty::{self, Balance};
use rogue_studio_core::bot::timers::{self, TimerInput};
use rogue_studio_core::bot::{self as core_bot, Bot, BotAction, BotConfig, ChatMessage, Context, LoyaltyConfig, ModerationConfig, OsRandom, Role, store};
use rogue_studio_core::error::ErrorPayload;
use rogue_studio_core::secrets::{SecretKey, SecretString};
use rogue_studio_core::{CoreError, now_millis};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tokio::sync::mpsc;

use crate::live::{self, LiveState};
use crate::overlays::OverlayHub;
use rogue_studio_core::automation::{Event as AutoEvent, EventKind as AutoKind};

fn activity_event(a: &rogue_studio_core::overlays::Activity) -> AutoEvent {
    let mut ev = AutoEvent::new(AutoKind::Activity(a.kind));
    ev.platform = a.platform.clone();
    ev.user = a.user.clone();
    ev.amount = a.amount.clone();
    ev.message = a.message.clone();
    ev
}
use crate::state::AppState;

type CmdResult<T> = Result<T, ErrorPayload>;

fn payload(e: CoreError) -> ErrorPayload {
    ErrorPayload::from(&e)
}
pub(crate) fn err(msg: impl Into<String>) -> ErrorPayload {
    payload(CoreError::Engine(msg.into()))
}
pub(crate) fn invalid(msg: impl Into<String>) -> ErrorPayload {
    payload(CoreError::validation(msg))
}

const LOG_CAP: usize = 300;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Platform {
    Twitch,
    Youtube,
    Kick,
    Facebook,
}

impl Platform {
    pub const ALL: [Platform; 4] = [Platform::Twitch, Platform::Youtube, Platform::Kick, Platform::Facebook];
    pub fn key(self) -> &'static str {
        match self {
            Platform::Twitch => "twitch",
            Platform::Youtube => "youtube",
            Platform::Kick => "kick",
            Platform::Facebook => "facebook",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Platform::Twitch => "Twitch",
            Platform::Youtube => "YouTube",
            Platform::Kick => "Kick",
            Platform::Facebook => "Facebook",
        }
    }
    fn from_key(k: &str) -> Option<Platform> {
        Platform::ALL.into_iter().find(|p| p.key() == k)
    }
    fn secret(self, what: &str) -> SecretKey {
        SecretKey::new(format!("{}/{what}", self.key())).expect("static key name")
    }
}

/// Per-platform settings (no secrets). `extra` holds platform-specific options:
/// kick `chatroomId`, facebook `pageId`/`pageName`, youtube `minPollSeconds`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PlatformSettings {
    pub client_id: String,
    pub channel: String,
    pub login: Option<String>,
    pub user_id: Option<String>,
    pub auto_connect: bool,
    pub extra: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub seq: u64,
    pub at: i64,
    /// chat | bot | mod | notice | error | test
    pub kind: &'static str,
    pub platform: Option<Platform>,
    pub user: Option<String>,
    pub role: Option<Role>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "state")]
pub enum SignIn {
    Idle,
    /// Enter `user_code` at `verification_uri` (Twitch, YouTube, Facebook).
    Waiting { user_code: String, verification_uri: String, expires_at: i64 },
    /// Approve in the browser opened at `url`; it returns to Rogue Studio (Kick).
    Browser { url: String },
    /// Facebook: pick which Page the bot speaks as.
    ChoosePage { pages: Vec<Page> },
    Done { login: String },
    Failed { error: String },
}

struct Ident {
    client_id: String,
    moderator_id: String,
    broadcaster_id: String,
}

enum Conn {
    /// `_events`: alerts and viewer count (EventSub), while signed in; stops when dropped.
    Twitch { handle: ChatHandle, ident: Option<Arc<Ident>>, _events: Option<eventsub::EventSubHandle> },
    Other(PlatformHandle),
}

impl Conn {
    fn read_only(&self) -> bool {
        match self {
            Conn::Twitch { handle, .. } => handle.read_only(),
            Conn::Other(h) => h.read_only(),
        }
    }
    fn say(&self, text: &str, reply_to: Option<String>) -> Result<(), String> {
        match self {
            Conn::Twitch { handle, .. } => handle.say(text, reply_to),
            Conn::Other(h) => h.send(Outbound::Say { text: text.to_string(), reply_to }),
        }
    }
    fn stop(&self) {
        match self {
            Conn::Twitch { handle, .. } => handle.stop(),
            Conn::Other(h) => h.stop(),
        }
    }
}

struct Slot {
    conn: Conn,
    generation: u64,
}

struct Inner {
    conns: HashMap<Platform, Slot>,
    states: HashMap<Platform, ChatState>,
    generation: u64,
    bot: Bot,
    log: VecDeque<LogEntry>,
    seq: u64,
    sign_in: HashMap<Platform, SignIn>,
    sign_in_gen: HashMap<Platform, u64>,
    /// Facebook Pages offered after sign-in, with their tokens, until one is chosen.
    fb_pages: Vec<(Page, SecretString)>,
}

pub struct EndpointSet {
    pub twitch: Endpoints,
    pub youtube: youtube::Endpoints,
    pub kick: kick::Endpoints,
    pub facebook: facebook::Endpoints,
}

pub struct BotState {
    inner: Mutex<Inner>,
    pub ep: EndpointSet,
}

impl Default for BotState {
    fn default() -> Self {
        #[allow(unused_mut)]
        let mut ep = EndpointSet { twitch: Endpoints::default(), youtube: youtube::Endpoints::default(), kick: kick::Endpoints::default(), facebook: facebook::Endpoints::default() };
        // Debug builds only: point every platform at local stand-ins (tests).
        // Release builds always talk to the real platforms, so no setting can redirect tokens.
        #[cfg(debug_assertions)]
        if let Ok(v) = std::env::var("ROGUE_CHAT_TEST_ENDPOINT")
            && let Some((irc, http)) = v.split_once(',')
            && let Some((h, p)) = irc.rsplit_once(':')
        {
            let http = http.trim_end_matches('/').to_string();
            ep.twitch = Endpoints { irc_host: h.into(), irc_port: p.parse().unwrap_or(6667), irc_tls: false, id_base: format!("{http}/twitch"), helix_base: format!("{http}/twitch/helix"), eventsub_ws: std::env::var("ROGUE_TWITCH_TEST_EVENTSUB").unwrap_or_else(|_| "ws://127.0.0.1:1/ws".into()) };
            ep.youtube = youtube::Endpoints { oauth: format!("{http}/google"), api: format!("{http}/youtube") };
            ep.kick = kick::Endpoints { id: format!("{http}/kickid"), api: format!("{http}/kick"), web: format!("{http}/kickweb"), pusher: std::env::var("ROGUE_KICK_TEST_PUSHER").unwrap_or_default() };
            ep.facebook = facebook::Endpoints { graph: format!("{http}/fb"), streaming: format!("{http}/fbstream") };
        }
        BotState {
            inner: Mutex::new(Inner {
                conns: HashMap::new(),
                states: HashMap::new(),
                generation: 0,
                bot: Bot::new(BotConfig::default(), now_millis()),
                log: VecDeque::new(),
                seq: 0,
                sign_in: HashMap::new(),
                sign_in_gen: HashMap::new(),
                fb_pages: Vec::new(),
            }),
            ep,
        }
    }
}

impl BotState {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }
}

impl Inner {
    fn push(&mut self, kind: &'static str, platform: Option<Platform>, user: Option<String>, role: Option<Role>, text: String) {
        self.seq += 1;
        self.log.push_back(LogEntry { seq: self.seq, at: now_millis(), kind, platform, user, role, text });
        while self.log.len() > LOG_CAP {
            self.log.pop_front();
        }
    }
    /// Sends to every chat that can send; returns where it went.
    fn say_all(&mut self, text: &str) -> Vec<Platform> {
        let mut ok = Vec::new();
        for (p, slot) in &self.conns {
            let joined = matches!(self.states.get(p), Some(ChatState::Joined { read_only: false }));
            if joined && !slot.conn.read_only() && slot.conn.say(text, None).is_ok() {
                ok.push(*p);
            }
        }
        ok.sort();
        ok
    }
    fn stop(&mut self, p: Platform) {
        if let Some(s) = self.conns.remove(&p) {
            s.conn.stop();
        }
        self.states.insert(p, ChatState::Stopped { error: None });
    }
}

pub(crate) fn settings(state: &AppState, p: Platform) -> CmdResult<PlatformSettings> {
    state.with_db(|db| Ok(store::get(db.conn(), p.key())?.unwrap_or_default()))
}

fn save_settings(state: &AppState, p: Platform, s: &PlatformSettings) -> CmdResult<()> {
    state.with_db(|db| store::set(db.conn(), p.key(), s))
}

pub(crate) fn secret(state: &AppState, p: Platform, what: &str) -> Option<SecretString> {
    state.secrets.get(&p.secret(what)).ok().flatten()
}

pub(crate) fn store_tokens(state: &AppState, p: Platform, t: &Tokens) -> CmdResult<()> {
    state.secrets.set(&p.secret("access-token"), &t.access).map_err(payload)?;
    if let Some(r) = &t.refresh {
        state.secrets.set(&p.secret("refresh-token"), r).map_err(payload)?;
    }
    Ok(())
}

pub(crate) fn tokens(state: &AppState, p: Platform) -> Option<Tokens> {
    Some(Tokens { access: secret(state, p, "access-token")?, refresh: secret(state, p, "refresh-token") })
}

pub(crate) fn signed_in(state: &AppState, p: Platform, s: &PlatformSettings) -> bool {
    s.login.is_some()
        && match p {
            Platform::Facebook => secret(state, p, "page-token").is_some(),
            _ => secret(state, p, "access-token").is_some(),
        }
}

/// Reloads commands, timers and rules into the running bot.
fn reload(state: &AppState, bot: &BotState) -> CmdResult<()> {
    let cfg = state.with_db(|db| BotConfig::load(db.conn()))?;
    bot.lock().bot.reload(cfg);
    Ok(())
}

pub fn init(app: &AppHandle) {
    let (Some(state), Some(bot)) = (app.try_state::<AppState>(), app.try_state::<BotState>()) else { return };
    if let Err(e) = reload(&state, &bot) {
        tracing::warn!(error = %e.message, "bot configuration could not be loaded");
        return;
    }
    // One clock for timers and loyalty, whatever is connected.
    let ticker = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut t = tokio::time::interval(Duration::from_secs(5));
        loop {
            t.tick().await;
            tick(&ticker);
        }
    });
    for p in Platform::ALL {
        if let Ok(s) = settings(&state, p)
            && s.auto_connect
        {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = connect_inner(&app, p).await {
                    tracing::warn!(platform = p.key(), error = %e.message, "bot auto-connect failed");
                    app.state::<BotState>().lock().push("error", Some(p), None, None, e.message);
                }
            });
        }
    }
}

pub fn shutdown(app: &AppHandle) {
    if let Some(bot) = app.try_state::<BotState>() {
        let mut i = bot.lock();
        i.generation += 1;
        for (_, s) in i.conns.drain() {
            s.conn.stop();
        }
    }
}

// ------------------------------------------------------------- Twitch tokens

pub(crate) async fn twitch_token(state: &AppState, ep: &Endpoints, client_id: &str) -> Result<(SecretString, auth::Validated), ErrorPayload> {
    let p = Platform::Twitch;
    let tok = secret(state, p, "access-token").ok_or_else(|| err("Sign in with Twitch first."))?;
    match auth::validate(ep, &tok).await {
        Ok(v) => Ok((tok, v)),
        Err(AuthError::Unauthorized) => {
            let refresh = secret(state, p, "refresh-token").ok_or_else(|| err("The Twitch sign-in expired. Sign in again."))?;
            let t = auth::refresh(ep, client_id, &refresh).await.map_err(|e| err(e.to_string()))?;
            store_tokens(state, p, &Tokens { access: SecretString::new(t.access.expose_secret()), refresh: t.refresh.as_ref().map(|r| SecretString::new(r.expose_secret())) })?;
            tracing::info!("twitch sign-in refreshed");
            let v = auth::validate(ep, &t.access).await.map_err(|e| err(e.to_string()))?;
            Ok((t.access, v))
        }
        Err(e) => Err(err(e.to_string())),
    }
}

// ------------------------------------------------------------- connection

async fn connect_inner(app: &AppHandle, p: Platform) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let bot = app.state::<BotState>();
    let mut s = settings(&state, p)?;
    let rt = tauri::async_runtime::handle();
    let rt = rt.inner();
    let (tx, rx) = mpsc::unbounded_channel();
    let signed = signed_in(&state, p, &s);
    let conn = match p {
        Platform::Twitch => {
            let channel = twitch::normalize_channel(&s.channel).map_err(invalid)?;
            s.channel = channel.clone();
            let ep = bot.ep.twitch.clone();
            let mut events_cfg = None;
            let (auth, ident, elevated) = if signed && !s.client_id.is_empty() {
                let (tok, v) = twitch_token(&state, &ep, &s.client_id).await?;
                let broadcaster_id = if v.login.eq_ignore_ascii_case(&channel) {
                    v.user_id.clone()
                } else {
                    Helix { ep: &ep, client_id: &s.client_id, token: &tok }
                        .user_id(&channel)
                        .await
                        .map_err(|e| err(e.to_string()))?
                        .ok_or_else(|| invalid(format!("Twitch has no channel named {channel}.")))?
                };
                let elevated = v.login.eq_ignore_ascii_case(&channel);
                events_cfg = Some(eventsub::EventSubConfig {
                    ep: ep.clone(),
                    client_id: s.client_id.clone(),
                    access: SecretString::new(tok.expose_secret()),
                    refresh: secret(&state, p, "refresh-token"),
                    scopes: v.scopes.clone(),
                    broadcaster_id: broadcaster_id.clone(),
                    user_id: v.user_id.clone(),
                    viewer_poll: Duration::from_secs(60),
                });
                s.login = Some(v.login.clone());
                s.user_id = Some(v.user_id.clone());
                (Some(Auth { login: v.login, token: tok }), Some(Arc::new(Ident { client_id: s.client_id.clone(), moderator_id: v.user_id, broadcaster_id })), elevated)
            } else {
                (None, None, false)
            };
            let events = events_cfg.map(|c| eventsub::spawn(rt, c, tx.clone()));
            Conn::Twitch { handle: twitch::spawn(rt, ChatConfig { ep, channel, auth, elevated }, tx), ident, _events: events }
        }
        Platform::Youtube => {
            let (Some(t), Some(secret)) = (tokens(&state, p).filter(|_| signed), secret(&state, p, "client-secret")) else {
                return Err(invalid("Sign in with YouTube first. YouTube has no read-only chat access without signing in."));
            };
            let min_poll_ms = s.extra.get("minPollSeconds").and_then(|v| v.parse::<u64>().ok()).unwrap_or(5).clamp(1, 120) * 1000;
            Conn::Other(youtube::spawn(rt, youtube::YoutubeConfig { ep: bot.ep.youtube.clone(), creds: youtube::Creds { client_id: s.client_id.clone(), client_secret: secret }, tokens: t, min_poll_ms }, tx))
        }
        Platform::Kick => {
            let slug = s.channel.trim().trim_start_matches('@').rsplit('/').next().unwrap_or("").to_lowercase();
            if slug.is_empty() || !slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                return Err(invalid("Enter a Kick channel name."));
            }
            s.channel = slug.clone();
            let ep = bot.ep.kick.clone();
            let chatroom = match s.extra.get("chatroomId").and_then(|v| v.trim().parse::<u64>().ok()) {
                Some(id) => id,
                None => {
                    let id = kick::chatroom_id(&ep, &slug).await.map_err(err)?;
                    s.extra.insert("chatroomId".into(), id.to_string());
                    id
                }
            };
            let auth = match tokens(&state, p).filter(|_| signed) {
                None => None,
                Some(mut t) => {
                    let creds = kick::Creds { client_id: s.client_id.clone(), client_secret: secret(&state, p, "client-secret") };
                    let bid = match kick::broadcaster_id(&ep, &t.access, &slug).await {
                        Err(e) if e == "unauthorized" => {
                            let r = t.refresh.as_ref().ok_or_else(|| err("The Kick sign-in expired. Sign in again."))?;
                            t = kick::refresh(&ep, &creds, r).await.map_err(err)?;
                            store_tokens(&state, p, &t)?;
                            kick::broadcaster_id(&ep, &t.access, &slug).await.map_err(err)?
                        }
                        r => r.map_err(err)?,
                    }
                    .ok_or_else(|| invalid(format!("Kick has no channel named {slug}.")))?;
                    let own: u64 = s.user_id.as_deref().and_then(|u| u.parse().ok()).unwrap_or(0);
                    Some(kick::KickAuth { creds, tokens: t, broadcaster_user_id: bid, own_user_id: own })
                }
            };
            Conn::Other(kick::spawn(rt, kick::KickConfig { ep, chatroom_id: chatroom, auth }, tx))
        }
        Platform::Facebook => {
            let (Some(page_id), Some(token)) = (s.extra.get("pageId").cloned(), secret(&state, p, "page-token")) else {
                return Err(invalid("Sign in with Facebook and choose a Page first."));
            };
            Conn::Other(facebook::spawn(rt, facebook::FacebookConfig { ep: bot.ep.facebook.clone(), page_id, page_token: token }, tx))
        }
    };
    s.auto_connect = true;
    save_settings(&state, p, &s)?;
    reload(&state, &bot)?;
    let read_only = conn.read_only();
    let generation = {
        let mut i = bot.lock();
        i.stop(p);
        i.generation += 1;
        let g = i.generation;
        i.conns.insert(p, Slot { conn, generation: g });
        i.states.insert(p, ChatState::Connecting);
        let what = if s.channel.is_empty() { s.extra.get("pageName").cloned().unwrap_or_default() } else { s.channel.clone() };
        i.push("notice", Some(p), None, None, format!("Connecting to {} {what}{}.", p.name(), if read_only { " (read-only: sign in so the bot can reply)" } else { "" }));
        g
    };
    tauri::async_runtime::spawn(event_loop(app.clone(), p, rx, generation));
    Ok(())
}

/// Sends a message for an automation step: to one platform, or to every
/// connected chat. Returns where it went.
pub fn say_from_automation(app: &AppHandle, platform: Option<&str>, text: &str) -> Result<Vec<String>, String> {
    let bot = app.state::<BotState>();
    let mut i = bot.lock();
    let sent: Vec<Platform> = match platform {
        Some(key) => {
            let p = Platform::ALL.into_iter().find(|p| p.key() == key).ok_or("Unknown platform.")?;
            let slot = i.conns.get(&p).ok_or_else(|| format!("{} chat is not connected.", p.name()))?;
            slot.conn.say(text, None)?;
            vec![p]
        }
        None => i.say_all(text),
    };
    if sent.is_empty() {
        return Err("No chat is connected with sign-in.".into());
    }
    i.push("bot", if sent.len() == 1 { Some(sent[0]) } else { None }, None, None, format!("{text}  (automation)"));
    Ok(sent.iter().map(|p| p.name().to_string()).collect())
}

fn current(bot: &BotState, p: Platform, generation: u64) -> bool {
    bot.lock().conns.get(&p).is_some_and(|s| s.generation == generation)
}

async fn event_loop(app: AppHandle, p: Platform, mut rx: mpsc::UnboundedReceiver<ChatEvent>, generation: u64) {
    while let Some(ev) = rx.recv().await {
        let bot = app.state::<BotState>();
        if !current(&bot, p, generation) {
            return;
        }
        match ev {
            ChatEvent::State(st) => {
                let mut i = bot.lock();
                match &st {
                    ChatState::Joined { read_only } => i.push("notice", Some(p), None, None, format!("Joined {} chat{}.", p.name(), if *read_only { " read-only" } else { "" })),
                    ChatState::Reconnecting { in_secs, reason, .. } if *in_secs > 0 => i.push("notice", Some(p), None, None, format!("{reason} Trying again in {in_secs} s.")),
                    ChatState::Stopped { error: Some(e) } => i.push("error", Some(p), None, None, e.clone()),
                    _ => {}
                }
                i.states.insert(p, st);
            }
            ChatEvent::Notice(n) => bot.lock().push("notice", Some(p), None, None, n),
            ChatEvent::Error(e) => bot.lock().push("error", Some(p), None, None, e),
            ChatEvent::Tokens { access, refresh } => {
                let state = app.state::<AppState>();
                if let Err(e) = store_tokens(&state, p, &Tokens { access, refresh }) {
                    bot.lock().push("error", Some(p), None, None, format!("The refreshed sign-in could not be saved: {}", e.message));
                }
            }
            ChatEvent::Message(m) => process(&app, Some(p), m, false),
            ChatEvent::Activity(a) => {
                bot.lock().push("event", Some(p), Some(a.user.clone()), None, a.render(a.kind.default_template()));
                crate::automation::emit(&app, activity_event(&a));
                if let Some(hub) = app.try_state::<OverlayHub>() {
                    hub.on_activity(a);
                }
            }
            ChatEvent::Viewers(n) => {
                if let Some(hub) = app.try_state::<OverlayHub>() {
                    hub.on_viewers(p.key(), n);
                }
            }
        }
    }
}

fn context_parts(app: &AppHandle) -> (bool, Option<u64>) {
    match app.try_state::<LiveState>() {
        Some(l) => {
            let (on, since) = live::on_air(&l);
            (on, since.map(|t| (now_millis() - t).max(0) as u64))
        }
        None => (false, None),
    }
}

fn channel_name(state: &AppState) -> String {
    Platform::ALL.into_iter().filter_map(|p| settings(state, p).ok()).map(|s| s.channel).find(|c| !c.is_empty()).unwrap_or_default()
}

fn tick(app: &AppHandle) {
    let (Some(state), Some(bot)) = (app.try_state::<AppState>(), app.try_state::<BotState>()) else { return };
    if bot.lock().conns.is_empty() {
        return;
    }
    let (on, uptime) = context_parts(app);
    let channel = channel_name(&state);
    let actions = {
        let mut i = bot.lock();
        let mut rnd = OsRandom;
        let mut ctx = Context { now_ms: now_millis(), live: on, uptime_ms: uptime, channel: &channel, heart_rate: crate::integrations::heart_rate(app), random: &mut rnd };
        state.with_db(|db| i.bot.tick(db.conn(), &mut ctx))
    };
    match actions {
        Ok(a) => execute(app, None, a, false),
        Err(e) => bot.lock().push("error", None, None, None, e.message),
    }
}

/// Runs a message through the bot. `test`: typed in Rogue Studio; nothing is sent.
fn process(app: &AppHandle, origin: Option<Platform>, m: ChatMessage, test: bool) {
    let state = app.state::<AppState>();
    let bot = app.state::<BotState>();
    let (on, uptime) = context_parts(app);
    let channel = origin.and_then(|p| settings(&state, p).ok()).map(|s| s.channel).unwrap_or_else(|| channel_name(&state));
    if let (false, Some(p), Some(hub)) = (test, origin, app.try_state::<OverlayHub>())
        && let Some(first) = hub.on_chat(p.key(), &m.user_id, &m.id, &m.display_name, &m.text)
    {
        hub.on_activity(first);
    }
    if let (false, Some(p)) = (test, origin) {
        let mut ev = AutoEvent::new(AutoKind::Chat);
        ev.platform = p.key().into();
        ev.user = m.display_name.clone();
        ev.role = m.role;
        ev.message = m.text.clone();
        crate::automation::emit(app, ev);
    }
    let actions = {
        let mut i = bot.lock();
        i.push(if test { "test" } else { "chat" }, origin, Some(m.display_name.clone()), Some(m.role), m.text.clone());
        let mut rnd = OsRandom;
        let mut ctx = Context { now_ms: now_millis(), live: on, uptime_ms: uptime, channel: &channel, heart_rate: crate::integrations::heart_rate(app), random: &mut rnd };
        state.with_db(|db| i.bot.handle(db.conn(), &m, &mut ctx))
    };
    match actions {
        Ok(a) => execute(app, origin, a, test),
        Err(e) => bot.lock().push("error", origin, None, None, e.message),
    }
}

/// `origin`: the chat a message came from (replies and moderation go there);
/// `None` for timers, which post to every chat.
fn execute(app: &AppHandle, origin: Option<Platform>, actions: Vec<BotAction>, test: bool) {
    let bot = app.state::<BotState>();
    for a in actions {
        match a {
            BotAction::Say { text, reply_to } => {
                let mut i = bot.lock();
                if test {
                    i.push("bot", None, None, None, format!("{text}  (test, not sent)"));
                    continue;
                }
                match origin {
                    Some(p) => {
                        let r = i.conns.get(&p).map(|s| s.conn.say(&text, reply_to)).unwrap_or_else(|| Err("Chat is not connected.".into()));
                        match r {
                            Ok(()) => i.push("bot", Some(p), None, None, text),
                            Err(e) => i.push("error", Some(p), None, None, format!("Reply not sent: {e}")),
                        }
                    }
                    None => {
                        if !i.say_all(&text).is_empty() {
                            i.push("bot", None, None, None, text);
                        }
                    }
                }
            }
            BotAction::Note { text } => bot.lock().push("notice", origin, None, None, text),
            BotAction::Delete { message_id, reason } => {
                bot.lock().push("mod", origin, None, None, format!("Removed a message ({reason}){}", if test { "  (test, not sent)" } else { "" }));
                if let (false, Some(p)) = (test, origin) {
                    if let Some(hub) = app.try_state::<OverlayHub>() {
                        hub.on_chat_removed(&message_id);
                    }
                    moderate(app, p, Outbound::Delete { message_id });
                }
            }
            BotAction::Timeout { user_id, login, seconds, reason } => {
                bot.lock().push("mod", origin, Some(login), None, format!("Timed out for {seconds} s ({reason}){}", if test { "  (test, not sent)" } else { "" }));
                if let (false, Some(p)) = (test, origin) {
                    moderate(app, p, Outbound::Timeout { user_id, seconds, reason });
                }
            }
        }
    }
}

fn moderate(app: &AppHandle, p: Platform, action: Outbound) {
    let bot = app.state::<BotState>();
    let mut i = bot.lock();
    let Some(slot) = i.conns.get(&p) else { return };
    if slot.conn.read_only() {
        i.push("error", Some(p), None, None, format!("Moderation needs the bot signed in with {} (read-only connections cannot remove messages).", p.name()));
        return;
    }
    match &slot.conn {
        Conn::Other(h) => {
            if let Err(e) = h.send(action) {
                i.push("error", Some(p), None, None, e);
            }
        }
        Conn::Twitch { ident, .. } => {
            let Some(ident) = ident.clone() else { return };
            drop(i);
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let state = app.state::<AppState>();
                let bot = app.state::<BotState>();
                let ep = bot.ep.twitch.clone();
                let result = async {
                    let (tok, _) = twitch_token(&state, &ep, &ident.client_id).await.map_err(|e| e.message)?;
                    let h = Helix { ep: &ep, client_id: &ident.client_id, token: &tok };
                    match &action {
                        Outbound::Delete { message_id } => h.delete_message(&ident.broadcaster_id, &ident.moderator_id, message_id).await,
                        Outbound::Timeout { user_id, seconds, reason } => h.timeout(&ident.broadcaster_id, &ident.moderator_id, user_id, *seconds, reason).await,
                        _ => Ok(()),
                    }
                    .map_err(|e| e.to_string())
                }
                .await;
                if let Err(e) = result {
                    tracing::warn!(error = %e, "twitch moderation action failed");
                    bot.lock().push("error", Some(Platform::Twitch), None, None, e);
                }
            });
        }
    }
}

// ------------------------------------------------------------- overview

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformView {
    pub id: Platform,
    pub name: &'static str,
    pub settings: PlatformSettings,
    pub signed_in: bool,
    /// A client secret / client token is saved in the keychain.
    pub has_secret: bool,
    pub chat_state: ChatState,
    pub sign_in: SignIn,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BotOverview {
    pub platforms: Vec<PlatformView>,
    pub commands: Vec<commands::Command>,
    pub builtins: &'static [&'static str],
    pub timers: Vec<timers::Timer>,
    pub moderation: ModerationConfig,
    pub loyalty: LoyaltyConfig,
    pub giveaway: Option<Giveaway>,
}

fn overview(state: &AppState, bot: &BotState) -> CmdResult<BotOverview> {
    let (cfg, giveaway) = state.with_db(|db| Ok((BotConfig::load(db.conn())?, giveaways::open(db.conn())?)))?;
    let mut platforms = Vec::new();
    for p in Platform::ALL {
        let s = settings(state, p)?;
        let signed = signed_in(state, p, &s);
        let has_secret = secret(state, p, "client-secret").is_some();
        let i = bot.lock();
        platforms.push(PlatformView {
            id: p,
            name: p.name(),
            signed_in: signed,
            has_secret,
            chat_state: i.states.get(&p).cloned().unwrap_or(ChatState::Stopped { error: None }),
            sign_in: i.sign_in.get(&p).cloned().unwrap_or(SignIn::Idle),
            settings: s,
        });
    }
    Ok(BotOverview { platforms, commands: cfg.commands, builtins: commands::BUILTINS, timers: cfg.timers, moderation: cfg.moderation, loyalty: cfg.loyalty, giveaway })
}

pub(crate) fn platform(key: &str) -> CmdResult<Platform> {
    Platform::from_key(key).ok_or_else(|| invalid("Unknown platform."))
}

// ------------------------------------------------------------- commands

#[tauri::command]
pub async fn get_bot(state: State<'_, AppState>, bot: State<'_, BotState>) -> CmdResult<BotOverview> {
    overview(&state, &bot)
}

#[tauri::command]
pub async fn bot_connect(app: AppHandle, platform: String, channel: Option<String>) -> CmdResult<BotOverview> {
    let p = self::platform(&platform)?;
    let state = app.state::<AppState>();
    if let Some(c) = channel {
        let mut s = settings(&state, p)?;
        if !s.channel.is_empty() && s.channel != c.trim() && p == Platform::Kick {
            s.extra.remove("chatroomId"); // a new channel has a different chatroom
        }
        s.channel = c.trim().to_string();
        save_settings(&state, p, &s)?;
    }
    connect_inner(&app, p).await?;
    overview(&state, &app.state::<BotState>())
}

#[tauri::command]
pub async fn bot_disconnect(state: State<'_, AppState>, bot: State<'_, BotState>, platform: String) -> CmdResult<BotOverview> {
    let p = self::platform(&platform)?;
    {
        let mut i = bot.lock();
        i.stop(p);
        i.push("notice", Some(p), None, None, format!("Disconnected from {} chat.", p.name()));
    }
    let mut s = settings(&state, p)?;
    s.auto_connect = false;
    save_settings(&state, p, &s)?;
    overview(&state, &bot)
}

/// Saves the client ID (and, when given, the client secret / client token, to the keychain).
#[tauri::command]
pub async fn bot_set_credentials(state: State<'_, AppState>, bot: State<'_, BotState>, platform: String, client_id: String, secret: Option<String>) -> CmdResult<BotOverview> {
    let p = self::platform(&platform)?;
    let id = client_id.trim();
    let ok = match p {
        Platform::Facebook => (5..=32).contains(&id.len()) && id.chars().all(|c| c.is_ascii_digit()),
        Platform::Youtube => id.len() <= 200 && id.ends_with(".apps.googleusercontent.com"),
        _ => (10..=100).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
    };
    if !ok {
        return Err(invalid(match p {
            Platform::Twitch => "A Twitch client ID is letters and digits. Copy it from your application on dev.twitch.tv.",
            Platform::Youtube => "A Google client ID ends in .apps.googleusercontent.com. Copy it from Google Cloud Console › Clients.",
            Platform::Kick => "Copy the client ID from your app at kick.com/settings/developer.",
            Platform::Facebook => "A Meta app ID is a number. Copy it from your app's dashboard.",
        }));
    }
    let mut s = settings(&state, p)?;
    s.client_id = id.to_string();
    save_settings(&state, p, &s)?;
    if let Some(sec) = secret.map(|x| x.trim().to_string()).filter(|x| !x.is_empty()) {
        if sec.len() > 512 || sec.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(invalid("The secret contains spaces or invisible characters; copy it again."));
        }
        state.secrets.set(&p.secret("client-secret"), &SecretString::new(sec)).map_err(payload)?;
    }
    overview(&state, &bot)
}

/// Platform options: `channel`, kick `chatroomId`, youtube `minPollSeconds`.
#[tauri::command]
pub async fn bot_set_option(state: State<'_, AppState>, bot: State<'_, BotState>, platform: String, key: String, value: String) -> CmdResult<BotOverview> {
    let p = self::platform(&platform)?;
    let mut s = settings(&state, p)?;
    let v = value.trim().to_string();
    match key.as_str() {
        "channel" => s.channel = v,
        "chatroomId" if p == Platform::Kick => {
            if v.is_empty() {
                s.extra.remove("chatroomId");
            } else if v.parse::<u64>().is_ok() {
                s.extra.insert(key, v);
            } else {
                return Err(invalid("The chatroom number is digits only."));
            }
        }
        "minPollSeconds" if p == Platform::Youtube => match v.parse::<u64>() {
            Ok(n) if (1..=120).contains(&n) => {
                s.extra.insert(key, n.to_string());
            }
            _ => return Err(invalid("Check YouTube chat every 1 to 120 seconds.")),
        },
        _ => return Err(invalid("Unknown option.")),
    }
    save_settings(&state, p, &s)?;
    overview(&state, &bot)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatLog {
    pub entries: Vec<LogEntry>,
    pub states: BTreeMap<Platform, ChatState>,
    pub sign_in: BTreeMap<Platform, SignIn>,
}

#[tauri::command]
pub async fn get_chat_log(bot: State<'_, BotState>, after: u64) -> CmdResult<ChatLog> {
    let i = bot.lock();
    Ok(ChatLog {
        entries: i.log.iter().filter(|e| e.seq > after).cloned().collect(),
        states: Platform::ALL.into_iter().map(|p| (p, i.states.get(&p).cloned().unwrap_or(ChatState::Stopped { error: None }))).collect(),
        sign_in: Platform::ALL.into_iter().map(|p| (p, i.sign_in.get(&p).cloned().unwrap_or(SignIn::Idle))).collect(),
    })
}

/// Sends a message as the bot, to one platform or (None) every chat that can send.
#[tauri::command]
pub async fn bot_say(bot: State<'_, BotState>, text: String, platform: Option<String>) -> CmdResult<()> {
    let text = text.trim().to_string();
    if text.is_empty() || text.chars().count() > core_bot::MAX_MESSAGE_CHARS {
        return Err(invalid("Messages are 1-500 characters."));
    }
    let mut i = bot.lock();
    match platform.as_deref().map(self::platform).transpose()? {
        Some(p) => {
            let r = i.conns.get(&p).map(|s| s.conn.say(&text, None)).unwrap_or_else(|| Err(format!("{} chat is not connected.", p.name())));
            r.map_err(err)?;
            i.push("bot", Some(p), None, None, text);
        }
        None => {
            if i.say_all(&text).is_empty() {
                return Err(err("No chat is connected with sign-in."));
            }
            i.push("bot", None, None, None, text);
        }
    }
    Ok(())
}

/// Runs text through the bot as a pretend viewer. Nothing reaches any platform.
#[tauri::command]
pub async fn bot_test_message(app: AppHandle, text: String, role: Role) -> CmdResult<()> {
    if text.trim().is_empty() {
        return Ok(());
    }
    let m = ChatMessage {
        platform: "test".into(),
        id: format!("test-{}", now_millis()),
        user_id: format!("test-{}", role.as_str()),
        login: format!("test_{}", role.as_str()),
        display_name: format!("Test {}", role.as_str()),
        role,
        text,
    };
    process(&app, None, m, true);
    Ok(())
}

fn begin_sign_in(bot: &BotState, p: Platform, status: SignIn) -> u64 {
    let mut i = bot.lock();
    let g = i.sign_in_gen.entry(p).or_insert(0);
    *g += 1;
    let g = *g;
    i.sign_in.insert(p, status);
    g
}

fn sign_in_current(bot: &BotState, p: Platform, g: u64) -> bool {
    bot.lock().sign_in_gen.get(&p) == Some(&g)
}

fn finish_sign_in(app: &AppHandle, p: Platform, g: u64, outcome: Result<String, String>) {
    let bot = app.state::<BotState>();
    let mut i = bot.lock();
    if i.sign_in_gen.get(&p) != Some(&g) {
        return;
    }
    match outcome {
        Ok(login) => {
            tracing::info!(platform = p.key(), "sign-in completed");
            i.push("notice", Some(p), None, None, format!("Signed in to {} as {login}. Connect (or reconnect) to use it.", p.name()));
            i.sign_in.insert(p, SignIn::Done { login });
        }
        Err(e) => {
            i.sign_in.insert(p, SignIn::Failed { error: e });
        }
    }
}

/// Starts sign-in. Device-code platforms return the code to show; Kick
/// returns the browser address to open. A background task finishes it.
#[tauri::command]
pub async fn bot_start_sign_in(app: AppHandle, platform: String) -> CmdResult<SignIn> {
    let p = self::platform(&platform)?;
    let state = app.state::<AppState>();
    let bot = app.state::<BotState>();
    let s = settings(&state, p)?;
    if s.client_id.is_empty() {
        return Err(invalid("Enter the client ID first."));
    }
    let need_secret = matches!(p, Platform::Youtube | Platform::Facebook);
    let sec = secret(&state, p, "client-secret");
    if need_secret && sec.is_none() {
        return Err(invalid(if p == Platform::Youtube { "Enter the client secret too." } else { "Enter the client token too." }));
    }
    let app2 = app.clone();
    match p {
        Platform::Twitch => {
            let ep = bot.ep.twitch.clone();
            let dc = auth::start_device(&ep, &s.client_id).await.map_err(|e| err(e.to_string()))?;
            let status = SignIn::Waiting { user_code: dc.user_code.clone(), verification_uri: dc.verification_uri.clone(), expires_at: now_millis() + dc.expires_in as i64 * 1000 };
            let g = begin_sign_in(&bot, p, status.clone());
            tauri::async_runtime::spawn(async move {
                let state = app2.state::<AppState>();
                let bot = app2.state::<BotState>();
                let mut interval = dc.interval;
                let deadline = now_millis() + dc.expires_in as i64 * 1000;
                let outcome = loop {
                    tokio::time::sleep(Duration::from_secs(interval)).await;
                    if !sign_in_current(&bot, p, g) {
                        return;
                    }
                    if now_millis() > deadline {
                        break Err("The sign-in code expired. Start again.".into());
                    }
                    match auth::poll_device(&ep, &s.client_id, &dc.device_code).await {
                        Ok(Poll::Pending) => {}
                        Ok(Poll::SlowDown) => interval += 5,
                        Ok(Poll::Done(t)) => {
                            let t = Tokens { access: t.access, refresh: t.refresh };
                            if let Err(e) = store_tokens(&state, p, &t) {
                                break Err(e.message);
                            }
                            break match auth::validate(&ep, &t.access).await {
                                Ok(v) => {
                                    let mut st = settings(&state, p).unwrap_or_default();
                                    st.login = Some(v.login.clone());
                                    st.user_id = Some(v.user_id);
                                    if st.channel.is_empty() {
                                        st.channel = v.login.clone();
                                    }
                                    let _ = save_settings(&state, p, &st);
                                    Ok(v.login)
                                }
                                Err(e) => Err(e.to_string()),
                            };
                        }
                        Err(e) => break Err(e.to_string()),
                    }
                };
                finish_sign_in(&app2, p, g, outcome);
            });
            Ok(status)
        }
        Platform::Youtube => {
            let ep = bot.ep.youtube.clone();
            let dc = youtube::start_device(&ep, &s.client_id).await.map_err(err)?;
            let status = SignIn::Waiting { user_code: dc.user_code.clone(), verification_uri: dc.verification_url.clone(), expires_at: now_millis() + dc.expires_in as i64 * 1000 };
            let g = begin_sign_in(&bot, p, status.clone());
            let creds = youtube::Creds { client_id: s.client_id.clone(), client_secret: sec.expect("checked above") };
            tauri::async_runtime::spawn(async move {
                let state = app2.state::<AppState>();
                let bot = app2.state::<BotState>();
                let mut interval = dc.interval;
                let deadline = now_millis() + dc.expires_in as i64 * 1000;
                let outcome = loop {
                    tokio::time::sleep(Duration::from_secs(interval)).await;
                    if !sign_in_current(&bot, p, g) {
                        return;
                    }
                    if now_millis() > deadline {
                        break Err("The sign-in code expired. Start again.".into());
                    }
                    match youtube::poll_device(&ep, &creds, &dc.device_code).await {
                        Ok(youtube::Poll::Pending) => {}
                        Ok(youtube::Poll::SlowDown) => interval += 5,
                        Ok(youtube::Poll::Done(t)) => {
                            if let Err(e) = store_tokens(&state, p, &t) {
                                break Err(e.message);
                            }
                            break match youtube::my_channel(&ep, &t.access).await {
                                Ok((id, title)) => {
                                    let mut st = settings(&state, p).unwrap_or_default();
                                    st.login = Some(title.clone());
                                    st.user_id = Some(id);
                                    let _ = save_settings(&state, p, &st);
                                    Ok(title)
                                }
                                Err(e) => Err(e),
                            };
                        }
                        Err(e) => break Err(e),
                    }
                };
                finish_sign_in(&app2, p, g, outcome);
            });
            Ok(status)
        }
        Platform::Kick => {
            let ep = bot.ep.kick.clone();
            let a = kick::authorize_url(&ep, &s.client_id);
            let status = SignIn::Browser { url: a.url.clone() };
            let g = begin_sign_in(&bot, p, status.clone());
            let creds = kick::Creds { client_id: s.client_id.clone(), client_secret: sec };
            tauri::async_runtime::spawn(async move {
                let state = app2.state::<AppState>();
                let outcome = async {
                    let code = kick::wait_for_code(kick::REDIRECT_PORT, &a.state, Duration::from_secs(600)).await?;
                    let t = kick::exchange(&ep, &creds, &code, &a.verifier).await?;
                    store_tokens(&state, p, &t).map_err(|e| e.message)?;
                    let (uid, name) = kick::me(&ep, &t.access).await?;
                    let mut st = settings(&state, p).unwrap_or_default();
                    st.login = Some(name.clone());
                    st.user_id = Some(uid.to_string());
                    if st.channel.is_empty() {
                        st.channel = name.to_lowercase();
                    }
                    let _ = save_settings(&state, p, &st);
                    Ok::<_, String>(name)
                }
                .await;
                finish_sign_in(&app2, p, g, outcome);
            });
            Ok(status)
        }
        Platform::Facebook => {
            let ep = bot.ep.facebook.clone();
            let ct = sec.expect("checked above");
            let dc = facebook::start_device(&ep, &s.client_id, &ct).await.map_err(err)?;
            let status = SignIn::Waiting { user_code: dc.user_code.clone(), verification_uri: dc.verification_uri.clone(), expires_at: now_millis() + dc.expires_in as i64 * 1000 };
            let g = begin_sign_in(&bot, p, status.clone());
            tauri::async_runtime::spawn(async move {
                let state = app2.state::<AppState>();
                let bot = app2.state::<BotState>();
                let mut interval = dc.interval;
                let deadline = now_millis() + dc.expires_in as i64 * 1000;
                let outcome = loop {
                    tokio::time::sleep(Duration::from_secs(interval)).await;
                    if !sign_in_current(&bot, p, g) {
                        return;
                    }
                    if now_millis() > deadline {
                        break Err("The sign-in code expired. Start again.".into());
                    }
                    match facebook::poll_device(&ep, &s.client_id, &ct, &dc.code).await {
                        Ok(facebook::Poll::Pending) => {}
                        Ok(facebook::Poll::SlowDown) => interval += 5,
                        Ok(facebook::Poll::Done(user_token)) => {
                            let _ = state.secrets.set(&p.secret("access-token"), &user_token);
                            break match facebook::pages(&ep, &user_token).await {
                                Ok(pages) if pages.is_empty() => Err("This Facebook account manages no Pages the bot can use. Live comments are read through a Page.".into()),
                                Ok(mut pages) if pages.len() == 1 => {
                                    let (page, token) = pages.remove(0);
                                    choose_page(&state, &page, &token).map(|_| page.name)
                                }
                                Ok(pages) => {
                                    let list: Vec<Page> = pages.iter().map(|(p, _)| p.clone()).collect();
                                    let mut i = bot.lock();
                                    i.fb_pages = pages;
                                    if i.sign_in_gen.get(&p) == Some(&g) {
                                        i.sign_in.insert(p, SignIn::ChoosePage { pages: list });
                                    }
                                    return;
                                }
                                Err(e) => Err(e),
                            };
                        }
                        Err(e) => break Err(e),
                    }
                };
                finish_sign_in(&app2, p, g, outcome);
            });
            Ok(status)
        }
    }
}

fn choose_page(state: &AppState, page: &Page, token: &SecretString) -> Result<(), String> {
    state.secrets.set(&Platform::Facebook.secret("page-token"), token).map_err(|e| e.to_string())?;
    let mut st = settings(state, Platform::Facebook).map_err(|e| e.message)?;
    st.login = Some(page.name.clone());
    st.user_id = Some(page.id.clone());
    st.extra.insert("pageId".into(), page.id.clone());
    st.extra.insert("pageName".into(), page.name.clone());
    save_settings(state, Platform::Facebook, &st).map_err(|e| e.message)
}

#[tauri::command]
pub async fn facebook_choose_page(state: State<'_, AppState>, bot: State<'_, BotState>, page_id: String) -> CmdResult<BotOverview> {
    let (page, token) = {
        let mut i = bot.lock();
        let idx = i.fb_pages.iter().position(|(p, _)| p.id == page_id).ok_or_else(|| invalid("That Page is not in the list; sign in again."))?;
        let (p, t) = i.fb_pages.remove(idx);
        i.fb_pages.clear();
        (p, t)
    };
    choose_page(&state, &page, &token).map_err(err)?;
    {
        let mut i = bot.lock();
        i.sign_in.insert(Platform::Facebook, SignIn::Done { login: page.name.clone() });
        i.push("notice", Some(Platform::Facebook), None, None, format!("The bot will speak as the Page {}.", page.name));
    }
    overview(&state, &bot)
}

#[tauri::command]
pub async fn bot_cancel_sign_in(bot: State<'_, BotState>, platform: String) -> CmdResult<()> {
    let p = self::platform(&platform)?;
    begin_sign_in(&bot, p, SignIn::Idle);
    Ok(())
}

#[tauri::command]
pub async fn bot_sign_out(state: State<'_, AppState>, bot: State<'_, BotState>, platform: String) -> CmdResult<BotOverview> {
    let p = self::platform(&platform)?;
    for what in ["access-token", "refresh-token", "page-token"] {
        state.secrets.delete(&p.secret(what)).map_err(payload)?;
    }
    let mut s = settings(&state, p)?;
    s.login = None;
    s.user_id = None;
    s.extra.remove("pageId");
    s.extra.remove("pageName");
    save_settings(&state, p, &s)?;
    {
        let mut i = bot.lock();
        begin_sign_in_locked(&mut i, p);
        if i.conns.get(&p).is_some_and(|s| !s.conn.read_only()) {
            i.stop(p);
        }
        i.push("notice", Some(p), None, None, format!("Signed out of {}.", p.name()));
    }
    overview(&state, &bot)
}

fn begin_sign_in_locked(i: &mut Inner, p: Platform) {
    *i.sign_in_gen.entry(p).or_insert(0) += 1;
    i.sign_in.insert(p, SignIn::Idle);
}

macro_rules! edit {
    ($state:expr, $bot:expr, $body:expr) => {{
        $state.with_db($body)?;
        reload(&$state, &$bot)?;
        overview(&$state, &$bot)
    }};
}

#[tauri::command]
pub async fn create_bot_command(state: State<'_, AppState>, bot: State<'_, BotState>, input: CommandInput) -> CmdResult<BotOverview> {
    edit!(state, bot, |db| commands::create(db.conn(), &input).map(|_| ()))
}

#[tauri::command]
pub async fn update_bot_command(state: State<'_, AppState>, bot: State<'_, BotState>, id: String, input: CommandInput) -> CmdResult<BotOverview> {
    edit!(state, bot, |db| commands::update(db.conn(), &id, &input).map(|_| ()))
}

#[tauri::command]
pub async fn delete_bot_command(state: State<'_, AppState>, bot: State<'_, BotState>, id: String) -> CmdResult<BotOverview> {
    edit!(state, bot, |db| commands::delete(db.conn(), &id))
}

#[tauri::command]
pub async fn create_bot_timer(state: State<'_, AppState>, bot: State<'_, BotState>, input: TimerInput) -> CmdResult<BotOverview> {
    edit!(state, bot, |db| timers::create(db.conn(), &input).map(|_| ()))
}

#[tauri::command]
pub async fn update_bot_timer(state: State<'_, AppState>, bot: State<'_, BotState>, id: String, input: TimerInput) -> CmdResult<BotOverview> {
    edit!(state, bot, |db| timers::update(db.conn(), &id, &input).map(|_| ()))
}

#[tauri::command]
pub async fn delete_bot_timer(state: State<'_, AppState>, bot: State<'_, BotState>, id: String) -> CmdResult<BotOverview> {
    edit!(state, bot, |db| timers::delete(db.conn(), &id))
}

#[tauri::command]
pub async fn set_bot_moderation(state: State<'_, AppState>, bot: State<'_, BotState>, config: ModerationConfig) -> CmdResult<BotOverview> {
    config.validate().map_err(payload)?;
    edit!(state, bot, |db| store::set(db.conn(), "moderation", &config))
}

#[tauri::command]
pub async fn set_bot_loyalty(state: State<'_, AppState>, bot: State<'_, BotState>, config: LoyaltyConfig) -> CmdResult<BotOverview> {
    config.validate().map_err(payload)?;
    let mut config = config;
    config.command = config.command.trim_start_matches('!').to_lowercase();
    edit!(state, bot, |db| store::set(db.conn(), "loyalty", &config))
}

#[tauri::command]
pub async fn list_bot_points(state: State<'_, AppState>, search: Option<String>) -> CmdResult<Vec<Balance>> {
    state.with_db(|db| loyalty::leaderboard(db.conn(), search.as_deref().filter(|s| !s.trim().is_empty()), 100))
}

#[tauri::command]
pub async fn set_bot_points(state: State<'_, AppState>, platform: String, user_id: String, points: i64, search: Option<String>) -> CmdResult<Vec<Balance>> {
    state.with_db(|db| {
        loyalty::set(db.conn(), &platform, &user_id, points)?;
        loyalty::leaderboard(db.conn(), search.as_deref().filter(|s| !s.trim().is_empty()), 100)
    })
}

#[tauri::command]
pub async fn reset_bot_points(state: State<'_, AppState>) -> CmdResult<Vec<Balance>> {
    state.with_db(|db| {
        let n = loyalty::reset_all(db.conn())?;
        tracing::info!(viewers = n, "loyalty points reset");
        Ok(vec![])
    })
}

#[tauri::command]
pub async fn start_giveaway(state: State<'_, AppState>, bot: State<'_, BotState>, input: GiveawayInput) -> CmdResult<BotOverview> {
    let g = state.with_db(|db| giveaways::start(db.conn(), &input))?;
    let mut i = bot.lock();
    let text = format!("Giveaway open: {}! Type !{} to enter{}.", g.title, g.keyword, if g.entry_cost > 0 { format!(" ({} points)", g.entry_cost) } else { String::new() });
    announce(&mut i, text);
    drop(i);
    overview(&state, &bot)
}

fn announce(i: &mut Inner, text: String) {
    let sent = i.say_all(&text);
    if sent.is_empty() {
        i.push("notice", None, None, None, format!("{text}  (not announced: no chat is connected with sign-in)"));
    } else {
        i.push("bot", None, None, None, text);
    }
}

#[tauri::command]
pub async fn close_giveaway(state: State<'_, AppState>, bot: State<'_, BotState>, id: String) -> CmdResult<Vec<Giveaway>> {
    let g = state.with_db(|db| giveaways::close(db.conn(), &id))?;
    announce(&mut bot.lock(), format!("Entries for {} are closed ({} entered).", g.title, g.entries.len()));
    state.with_db(|db| giveaways::list(db.conn(), 20))
}

#[tauri::command]
pub async fn draw_giveaway(app: AppHandle, state: State<'_, AppState>, bot: State<'_, BotState>, hub: State<'_, OverlayHub>, id: String) -> CmdResult<Vec<Giveaway>> {
    let (g, w) = state.with_db(|db| giveaways::draw(db.conn(), &id, &mut OsRandom))?;
    announce(&mut bot.lock(), format!("Congratulations @{}, you won {}!", w.display_name, g.title));
    let a = rogue_studio_core::overlays::Activity {
        kind: rogue_studio_core::overlays::ActivityKind::GiveawayWinner,
        platform: String::new(),
        user: w.display_name.clone(),
        amount: String::new(),
        message: g.title.clone(),
        at_ms: now_millis(),
    };
    crate::automation::emit(&app, activity_event(&a));
    hub.on_activity(a);
    state.with_db(|db| giveaways::list(db.conn(), 20))
}

#[tauri::command]
pub async fn list_giveaways(state: State<'_, AppState>) -> CmdResult<Vec<Giveaway>> {
    state.with_db(|db| giveaways::list(db.conn(), 20))
}

#[tauri::command]
pub async fn delete_giveaway(state: State<'_, AppState>, id: String) -> CmdResult<Vec<Giveaway>> {
    state.with_db(|db| {
        giveaways::delete(db.conn(), &id)?;
        giveaways::list(db.conn(), 20)
    })
}
