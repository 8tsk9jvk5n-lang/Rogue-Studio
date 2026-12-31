//! Kick chat.
//!
//! - Reading: Kick's official API delivers chat only by webhook to a public
//!   server, which a desktop app cannot receive. Rogue Studio therefore reads
//!   the public chat feed that kick.com's own website uses (a Pusher
//!   WebSocket, no login). It is undocumented and may change; the app says so.
//! - Writing and moderation: Kick's official public API, signed in with the
//!   user's own Kick app (OAuth 2.1 with PKCE, browser sign-in returning to
//!   a local address).

use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use rogue_studio_core::bot::{ChatMessage, Role};
use rogue_studio_core::secrets::SecretString;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

use crate::common::{Outbound, PlatformHandle, RecentSent, Tokens, b64url, backoff, net_err, random_token, state, wait_or_stop};
use crate::twitch::{ChatEvent, ChatState};

pub const SCOPES: &str = "user:read channel:read channel:write chat:write moderation:ban moderation:chat_message:manage";
/// Local address Kick sends the browser back to after sign-in. Register it in the Kick app.
pub const REDIRECT_PORT: u16 = 39581;
pub fn redirect_uri() -> String {
    format!("http://localhost:{REDIRECT_PORT}/callback")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub id: String,
    pub api: String,
    pub web: String,
    /// Pusher WebSocket URL of kick.com's chat feed (ws:// only in tests).
    pub pusher: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints {
            id: "https://id.kick.com".into(),
            api: "https://api.kick.com/public/v1".into(),
            web: "https://kick.com".into(),
            pusher: "wss://ws-us2.pusher.com/app/32cbd69e4b950bf97679?protocol=7&client=js&version=8.4.0&flash=false".into(),
        }
    }
}

pub struct Creds {
    pub client_id: String,
    pub client_secret: Option<SecretString>,
}

// ------------------------------------------------------------------ sign-in

pub struct Authorize {
    pub url: String,
    pub verifier: String,
    pub state: String,
}

pub fn authorize_url(ep: &Endpoints, client_id: &str) -> Authorize {
    let verifier = random_token();
    let challenge = b64url(ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes()).as_ref());
    let st = uuid::Uuid::new_v4().simple().to_string();
    let enc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>();
    let url = format!(
        "{}/oauth/authorize?response_type=code&client_id={}&redirect_uri={}&scope={}&state={st}&code_challenge={challenge}&code_challenge_method=S256",
        ep.id,
        enc(client_id),
        enc(&redirect_uri()),
        enc(SCOPES)
    );
    Authorize { url, verifier, state: st }
}

/// Waits for the browser to come back to the local address; returns the code.
pub async fn wait_for_code(port: u16, expected_state: &str, timeout: Duration) -> Result<String, String> {
    let listener = TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| format!("Could not listen on localhost:{port} for the sign-in ({e}). Is another app using it?"))?;
    let deadline = Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let (mut s, _) = tokio::time::timeout(left, listener.accept()).await.map_err(|_| "Sign-in timed out. Start again.".to_string())?.map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 8192];
        let n = tokio::time::timeout(Duration::from_secs(5), s.read(&mut buf)).await.ok().and_then(|r| r.ok()).unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]).to_string();
        let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("").to_string();
        if !path.starts_with("/callback") {
            let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            continue;
        }
        let query = path.split_once('?').map(|(_, q)| q).unwrap_or("");
        let get = |k: &str| query.split('&').find_map(|kv| kv.strip_prefix(&format!("{k}="))).map(|v| v.replace('+', " ")).map(|v| percent_decode(&v));
        let (code, st, err) = (get("code"), get("state"), get("error"));
        let ok = st.as_deref() == Some(expected_state) && code.is_some() && err.is_none();
        let page = if ok { "Signed in. You can close this tab and return to Rogue Studio." } else { "Sign-in did not complete. Return to Rogue Studio and try again." };
        let body = format!("<!doctype html><meta charset=utf-8><title>Rogue Studio</title><body style=\"font-family:sans-serif;padding:3em\"><h2>{page}</h2>");
        let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
        if let Some(e) = err {
            return Err(if e == "access_denied" { "Sign-in was declined on Kick.".into() } else { format!("Kick sign-in failed ({e}).") });
        }
        if st.as_deref() != Some(expected_state) {
            continue; // not ours (stale tab); keep waiting
        }
        return code.ok_or_else(|| "Kick did not return a sign-in code.".into());
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or(""), 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Deserialize)]
struct TokenResp {
    access_token: String,
    refresh_token: Option<String>,
}

async fn token_request(ep: &Endpoints, creds: &Creds, extra: &[(&str, &str)]) -> Result<Tokens, String> {
    let mut form: Vec<(&str, &str)> = vec![("client_id", creds.client_id.as_str())];
    if let Some(s) = &creds.client_secret {
        form.push(("client_secret", s.expose_secret()));
    }
    form.extend_from_slice(extra);
    let resp = crate::http().post(format!("{}/oauth/token", ep.id)).form(&form).send().await.map_err(net_err)?;
    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let v: Value = resp.json().await.unwrap_or(Value::Null);
        let m = v["error_description"].as_str().or(v["message"].as_str()).or(v["error"].as_str()).unwrap_or("").to_string();
        return Err(format!("Kick refused the sign-in (HTTP {status}{}).", if m.is_empty() { String::new() } else { format!(": {m}") }));
    }
    let t: TokenResp = resp.json().await.map_err(net_err)?;
    Ok(Tokens { access: SecretString::new(t.access_token), refresh: t.refresh_token.map(SecretString::new) })
}

pub async fn exchange(ep: &Endpoints, creds: &Creds, code: &str, verifier: &str) -> Result<Tokens, String> {
    let redirect = redirect_uri();
    token_request(ep, creds, &[("grant_type", "authorization_code"), ("code", code), ("redirect_uri", &redirect), ("code_verifier", verifier)]).await
}

pub async fn refresh(ep: &Endpoints, creds: &Creds, refresh_token: &SecretString) -> Result<Tokens, String> {
    token_request(ep, creds, &[("grant_type", "refresh_token"), ("refresh_token", refresh_token.expose_secret())])
        .await
        .map_err(|_| "Kick no longer accepts the saved sign-in. Sign in with Kick again.".into())
}

/// The signed-in account: (user id, name).
pub async fn me(ep: &Endpoints, token: &SecretString) -> Result<(u64, String), String> {
    let resp = crate::http().get(format!("{}/users", ep.api)).bearer_auth(token.expose_secret()).send().await.map_err(net_err)?;
    if resp.status().as_u16() == 401 {
        return Err("unauthorized".into());
    }
    let v: Value = resp.json().await.map_err(net_err)?;
    let u = &v["data"][0];
    Ok((u["user_id"].as_u64().unwrap_or(0), u["name"].as_str().unwrap_or("").to_string()))
}

/// A channel's broadcaster id (official API).
pub async fn broadcaster_id(ep: &Endpoints, token: &SecretString, slug: &str) -> Result<Option<u64>, String> {
    let resp = crate::http().get(format!("{}/channels", ep.api)).query(&[("slug", slug)]).bearer_auth(token.expose_secret()).send().await.map_err(net_err)?;
    if resp.status().as_u16() == 401 {
        return Err("unauthorized".into());
    }
    let v: Value = resp.json().await.map_err(net_err)?;
    Ok(v["data"][0]["broadcaster_user_id"].as_u64())
}

/// A channel's chatroom number from kick.com. Kick's website often blocks
/// non-browser requests; then the user enters the number (see the app's help).
pub async fn chatroom_id(ep: &Endpoints, slug: &str) -> Result<u64, String> {
    let resp = crate::http().get(format!("{}/api/v2/channels/{slug}", ep.web)).header("Accept", "application/json").send().await.map_err(net_err)?;
    if resp.status().as_u16() == 404 {
        return Err(format!("Kick has no channel named {slug}."));
    }
    if !resp.status().is_success() {
        return Err("Kick's website did not answer the chatroom lookup (it often blocks apps). Enter the chatroom number instead.".into());
    }
    let v: Value = resp.json().await.map_err(|_| "Kick's website did not return channel data. Enter the chatroom number instead.".to_string())?;
    v["chatroom"]["id"].as_u64().ok_or_else(|| "Kick's answer had no chatroom number. Enter it instead.".into())
}

// ------------------------------------------------------------------ chat

pub struct KickAuth {
    pub creds: Creds,
    pub tokens: Tokens,
    pub broadcaster_user_id: u64,
    pub own_user_id: u64,
}

pub struct KickConfig {
    pub ep: Endpoints,
    pub chatroom_id: u64,
    pub auth: Option<KickAuth>,
}

pub fn spawn(rt: &tokio::runtime::Handle, cfg: KickConfig, events: mpsc::UnboundedSender<ChatEvent>) -> PlatformHandle {
    let (tx, rx) = mpsc::unbounded_channel();
    let read_only = cfg.auth.is_none();
    rt.spawn(run(cfg, rx, events));
    PlatformHandle { tx, read_only }
}

pub fn role_of(sender: &Value) -> Role {
    let badges: Vec<&str> = sender["identity"]["badges"].as_array().into_iter().flatten().filter_map(|b| b["type"].as_str()).collect();
    let has = |t: &str| badges.contains(&t);
    if has("broadcaster") {
        Role::Broadcaster
    } else if has("moderator") {
        Role::Moderator
    } else if has("vip") {
        Role::Vip
    } else if has("subscriber") || has("founder") {
        Role::Subscriber
    } else {
        Role::Everyone
    }
}

pub fn to_chat_message(data: &Value) -> Option<ChatMessage> {
    let sender = &data["sender"];
    let name = sender["username"].as_str()?;
    Some(ChatMessage {
        platform: "kick".into(),
        id: data["id"].as_str().unwrap_or("").to_string(),
        user_id: sender["id"].as_u64().map(|i| i.to_string()).unwrap_or_default(),
        login: sender["slug"].as_str().unwrap_or(name).to_lowercase(),
        display_name: name.to_string(),
        role: role_of(sender),
        text: data["content"].as_str().unwrap_or("").to_string(),
    })
}

type Ws = crate::common::Ws;

const VIEWER_POLL: Duration = Duration::from_secs(60);

async fn connect_ws(url: &str) -> Result<Ws, String> {
    crate::common::connect_ws(url, "Kick chat").await
}

struct Api<'a> {
    ep: &'a Endpoints,
    auth: &'a mut KickAuth,
    events: &'a mpsc::UnboundedSender<ChatEvent>,
}

impl Api<'_> {
    async fn call(&mut self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<(), String> {
        self.request(method, path, body).await.map(|_| ())
    }

    async fn request(&mut self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value, String> {
        for attempt in 0..2 {
            let mut req = crate::http().request(method.clone(), format!("{}{path}", self.ep.api)).bearer_auth(self.auth.tokens.access.expose_secret());
            if let Some(b) = &body {
                req = req.json(b);
            }
            let resp = req.send().await.map_err(net_err)?;
            let status = resp.status().as_u16();
            if status == 401 && attempt == 0 {
                let r = self.auth.tokens.refresh.as_ref().ok_or("Kick sign-in expired. Sign in again.")?;
                let t = refresh(self.ep, &self.auth.creds, r).await?;
                let _ = self.events.send(ChatEvent::Tokens { access: SecretString::new(t.access.expose_secret()), refresh: t.refresh.as_ref().map(|r| SecretString::new(r.expose_secret())) });
                self.auth.tokens = t;
                continue;
            }
            if (200..300).contains(&status) {
                return Ok(resp.json().await.unwrap_or(Value::Null));
            }
            let v: Value = resp.json().await.unwrap_or(Value::Null);
            let m = v["message"].as_str().unwrap_or("").to_string();
            return Err(match status {
                401 => "Kick sign-in expired. Sign in again.".into(),
                403 => "Kick did not allow this. The signed-in account must own the channel or be a moderator there, with the needed permissions granted.".into(),
                429 => "Kick is rate-limiting the bot; try again shortly.".into(),
                _ => format!("Kick refused the request (HTTP {status}{}).", if m.is_empty() { String::new() } else { format!(": {m}") }),
            });
        }
        unreachable!()
    }
}

async fn run(mut cfg: KickConfig, mut rx: mpsc::UnboundedReceiver<Outbound>, events: mpsc::UnboundedSender<ChatEvent>) {
    let channel = format!("chatrooms.{}.v2", cfg.chatroom_id);
    let mut attempt = 0u32;
    let mut sent = RecentSent::default();
    let mut viewer_tick = tokio::time::interval(VIEWER_POLL);
    viewer_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        state(&events, ChatState::Connecting);
        let mut joined_at: Option<Instant> = None;
        let reason = match connect_ws(&cfg.ep.pusher).await {
            Err(e) => e,
            Ok(mut ws) => 'session: loop {
                tokio::select! {
                    // Pusher expects a ping when the link is quiet (activity timeout 120 s).
                    _ = tokio::time::sleep(Duration::from_secs(60)) => {
                        if ws.send(Message::Text(r#"{"event":"pusher:ping","data":{}}"#.into())).await.is_err() {
                            break 'session "Kick chat connection lost.".to_string();
                        }
                    }
                    frame = tokio::time::timeout(Duration::from_secs(150), ws.next()) => {
                        let text = match frame {
                            Err(_) => break 'session "No data from Kick chat for 150 seconds.".to_string(),
                            Ok(None) => break 'session "Kick chat closed the connection.".to_string(),
                            Ok(Some(Err(e))) => break 'session format!("Kick chat connection error: {e}"),
                            Ok(Some(Ok(Message::Text(t)))) => t.to_string(),
                            Ok(Some(Ok(Message::Ping(p)))) => { let _ = ws.send(Message::Pong(p)).await; continue; }
                            Ok(Some(Ok(Message::Close(_)))) => break 'session "Kick chat closed the connection.".to_string(),
                            Ok(Some(Ok(_))) => continue,
                        };
                        let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
                        match v["event"].as_str().unwrap_or("") {
                            "pusher:connection_established" => {
                                let sub = json!({ "event": "pusher:subscribe", "data": { "auth": "", "channel": channel } });
                                if ws.send(Message::Text(sub.to_string().into())).await.is_err() { break 'session "Could not subscribe to the chatroom.".to_string(); }
                            }
                            "pusher_internal:subscription_succeeded" => {
                                joined_at = Some(Instant::now());
                                state(&events, ChatState::Joined { read_only: cfg.auth.is_none() });
                            }
                            "pusher:ping" => { let _ = ws.send(Message::Text(r#"{"event":"pusher:pong","data":{}}"#.into())).await; }
                            "pusher:error" => {
                                let m = v["data"]["message"].as_str().unwrap_or("error").to_string();
                                break 'session format!("Kick chat feed error: {m}");
                            }
                            "App\\Events\\ChatMessageEvent" => {
                                // `data` is JSON encoded as a string.
                                let data: Value = v["data"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_else(|| v["data"].clone());
                                if let Some(m) = to_chat_message(&data) {
                                    let own = cfg.auth.as_ref().is_some_and(|a| m.user_id == a.own_user_id.to_string());
                                    if sent.take_echo(own, &m.text) { continue; }
                                    let _ = events.send(ChatEvent::Message(m));
                                }
                            }
                            _ => {}
                        }
                    }
                    // Viewer count from Kick's official API (signed in only).
                    _ = viewer_tick.tick(), if cfg.auth.is_some() => {
                        if let Some(auth) = cfg.auth.as_mut() {
                            let path = format!("/channels?broadcaster_user_id={}", auth.broadcaster_user_id);
                            let mut api = Api { ep: &cfg.ep, auth, events: &events };
                            if let Ok(v) = api.request(reqwest::Method::GET, &path, None).await {
                                let st = &v["data"][0]["stream"];
                                let n = if st["is_live"].as_bool() == Some(true) { st["viewer_count"].as_u64() } else { None };
                                let _ = events.send(ChatEvent::Viewers(n));
                            }
                        }
                    }
                    c = rx.recv() => {
                        let Some(c) = c else { return state(&events, ChatState::Stopped { error: None }) };
                        if let Outbound::Stop = c {
                            let _ = ws.close(None).await;
                            return state(&events, ChatState::Stopped { error: None });
                        }
                        let Some(auth) = cfg.auth.as_mut() else {
                            let _ = events.send(ChatEvent::Error("Kick is connected read-only. Sign in with Kick so the bot can reply and moderate.".into()));
                            continue;
                        };
                        let bid = auth.broadcaster_user_id;
                        let mut api = Api { ep: &cfg.ep, auth, events: &events };
                        let r = match c {
                            Outbound::Say { text, reply_to } => {
                                sent.push(&text);
                                let mut body = json!({ "broadcaster_user_id": bid, "content": text, "type": "user" });
                                if let Some(id) = reply_to { body["reply_to_message_id"] = json!(id); }
                                api.call(reqwest::Method::POST, "/chat", Some(body)).await
                            }
                            Outbound::Delete { message_id } => api.call(reqwest::Method::DELETE, &format!("/chat/{message_id}"), None).await,
                            Outbound::Timeout { user_id, seconds, reason } => {
                                // Kick timeouts are in whole minutes (1 minute to 7 days).
                                let minutes = seconds.div_ceil(60).clamp(1, 10_080);
                                let uid: u64 = user_id.parse().unwrap_or(0);
                                api.call(reqwest::Method::POST, "/moderation/bans", Some(json!({ "broadcaster_user_id": bid, "user_id": uid, "duration": minutes, "reason": reason }))).await
                            }
                            Outbound::Stop => unreachable!(),
                        };
                        if let Err(e) = r { let _ = events.send(ChatEvent::Error(e)); }
                    }
                }
            },
        };
        let stable = joined_at.is_some_and(|t| t.elapsed() > Duration::from_secs(60));
        if stable {
            attempt = 0;
        }
        attempt += 1;
        let delay = backoff(attempt);
        state(&events, ChatState::Reconnecting { attempt, in_secs: delay, reason });
        if !wait_or_stop(&mut rx, delay).await {
            return state(&events, ChatState::Stopped { error: None });
        }
    }
}
