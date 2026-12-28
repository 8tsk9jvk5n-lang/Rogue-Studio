//! Facebook Live comments on a Page's live video.
//!
//! - Sign-in: Facebook Login for Devices with the user's own Meta app (app ID
//!   and client token). The user then picks the Page; its Page token is what
//!   the bot uses.
//! - Reading: the live comments stream (server-sent events) of the Page's
//!   current live video.
//! - Writing: comments as the Page; moderation deletes comments. Facebook's
//!   API has no timeouts, so a timeout removes the comment instead.

use std::time::{Duration, Instant};

use rogue_studio_core::bot::{ChatMessage, Role};
use rogue_studio_core::secrets::SecretString;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::mpsc;

use crate::common::{Outbound, PlatformHandle, RecentSent, backoff, net_err, state, wait_or_stop};
use crate::twitch::{ChatEvent, ChatState};

pub const SCOPES: &str = "pages_show_list,pages_read_engagement,pages_read_user_content,pages_manage_engagement";
pub const GRAPH_VERSION: &str = "v25.0";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub graph: String,
    pub streaming: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints { graph: format!("https://graph.facebook.com/{GRAPH_VERSION}"), streaming: "https://streaming-graph.facebook.com".into() }
    }
}

// ------------------------------------------------------------------ sign-in

#[derive(Debug, Clone)]
pub struct DeviceCode {
    pub code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

pub enum Poll {
    Pending,
    SlowDown,
    Done(SecretString),
}

fn app_token(app_id: &str, client_token: &SecretString) -> String {
    format!("{app_id}|{}", client_token.expose_secret())
}

fn graph_error(v: &Value) -> (i64, i64, String) {
    let e = &v["error"];
    (e["code"].as_i64().unwrap_or(0), e["error_subcode"].as_i64().unwrap_or(0), e["message"].as_str().unwrap_or("").to_string())
}

pub async fn start_device(ep: &Endpoints, app_id: &str, client_token: &SecretString) -> Result<DeviceCode, String> {
    let at = app_token(app_id, client_token);
    let resp = crate::http().post(format!("{}/device/login", ep.graph)).form(&[("access_token", at.as_str()), ("scope", SCOPES)]).send().await.map_err(net_err)?;
    let ok = resp.status().is_success();
    let v: Value = resp.json().await.map_err(net_err)?;
    if !ok {
        let (code, _, m) = graph_error(&v);
        return Err(match code {
            190 | 101 => "Facebook rejected the app ID or client token. Copy both again from your Meta app (Settings › Advanced › Client token).".into(),
            _ if m.contains("Login from Devices") || m.contains("device") => "Turn on \"Login from Devices\" in your Meta app (Facebook Login › Settings).".into(),
            _ => format!("Facebook refused to start sign-in ({m})."),
        });
    }
    Ok(DeviceCode {
        code: v["code"].as_str().unwrap_or("").into(),
        user_code: v["user_code"].as_str().unwrap_or("").into(),
        verification_uri: v["verification_uri"].as_str().unwrap_or("https://www.facebook.com/device").into(),
        expires_in: v["expires_in"].as_u64().unwrap_or(420),
        interval: v["interval"].as_u64().unwrap_or(5).max(1),
    })
}

pub async fn poll_device(ep: &Endpoints, app_id: &str, client_token: &SecretString, code: &str) -> Result<Poll, String> {
    let at = app_token(app_id, client_token);
    let resp = crate::http().post(format!("{}/device/login_status", ep.graph)).form(&[("access_token", at.as_str()), ("code", code)]).send().await.map_err(net_err)?;
    let v: Value = resp.json().await.map_err(net_err)?;
    if let Some(t) = v["access_token"].as_str() {
        return Ok(Poll::Done(SecretString::new(t)));
    }
    match graph_error(&v) {
        (_, 1349174, _) => Ok(Poll::Pending),
        (_, 1349172, _) => Ok(Poll::SlowDown),
        (_, 1349152, _) => Err("The sign-in code expired. Start again.".into()),
        (_, _, m) => Err(format!("Facebook sign-in failed ({m}).")),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub id: String,
    pub name: String,
}

/// Pages the user manages, with their Page tokens (kept out of `Page`, which goes to the UI).
pub async fn pages(ep: &Endpoints, user_token: &SecretString) -> Result<Vec<(Page, SecretString)>, String> {
    let resp = crate::http().get(format!("{}/me/accounts", ep.graph)).query(&[("fields", "id,name,access_token"), ("access_token", user_token.expose_secret())]).send().await.map_err(net_err)?;
    let ok = resp.status().is_success();
    let v: Value = resp.json().await.map_err(net_err)?;
    if !ok {
        let (code, _, m) = graph_error(&v);
        return Err(if code == 190 { "Facebook sign-in expired. Sign in again.".into() } else { format!("Facebook did not list your Pages ({m}).") });
    }
    Ok(v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((Page { id: p["id"].as_str()?.into(), name: p["name"].as_str().unwrap_or("Page").into() }, SecretString::new(p["access_token"].as_str()?))))
        .collect())
}

// ------------------------------------------------------------------ chat

const VIEWER_POLL: Duration = Duration::from_secs(60);

pub struct FacebookConfig {
    pub ep: Endpoints,
    pub page_id: String,
    pub page_token: SecretString,
}

pub fn spawn(rt: &tokio::runtime::Handle, cfg: FacebookConfig, events: mpsc::UnboundedSender<ChatEvent>) -> PlatformHandle {
    let (tx, rx) = mpsc::unbounded_channel();
    rt.spawn(run(cfg, rx, events));
    PlatformHandle { tx, read_only: false }
}

pub fn to_chat_message(v: &Value, page_id: &str) -> Option<ChatMessage> {
    let text = v["message"].as_str()?;
    let from = &v["from"];
    // Facebook only reveals who commented when they allow it; others are anonymous.
    let (uid, name) = match (from["id"].as_str(), from["name"].as_str()) {
        (Some(id), name) => (id.to_string(), name.unwrap_or("Facebook user").to_string()),
        _ => (String::new(), "Facebook user".to_string()),
    };
    Some(ChatMessage {
        platform: "facebook".into(),
        id: v["id"].as_str().unwrap_or("").to_string(),
        role: if !uid.is_empty() && uid == page_id { Role::Broadcaster } else { Role::Everyone },
        login: name.to_lowercase().replace(' ', "_"),
        user_id: if uid.is_empty() { format!("anon:{}", v["id"].as_str().unwrap_or("")) } else { uid },
        display_name: name,
        text: text.to_string(),
    })
}

enum Live {
    Found { live_id: String, video_id: Option<String> },
    None,
}

async fn find_live(cfg: &FacebookConfig) -> Result<Live, (bool, String)> {
    let resp = crate::http()
        .get(format!("{}/{}/live_videos", cfg.ep.graph, cfg.page_id))
        .query(&[("broadcast_status", "[\"LIVE\"]"), ("fields", "id,video{id}"), ("access_token", cfg.page_token.expose_secret())])
        .send()
        .await
        .map_err(|e| (false, net_err(e)))?;
    let ok = resp.status().is_success();
    let v: Value = resp.json().await.map_err(|e| (false, net_err(e)))?;
    if !ok {
        let (code, _, m) = graph_error(&v);
        return Err((code == 190, if code == 190 { "Facebook sign-in expired. Sign in again.".into() } else { format!("Facebook: {m}") }));
    }
    Ok(match v["data"].get(0) {
        Some(l) => Live::Found { live_id: l["id"].as_str().unwrap_or("").into(), video_id: l["video"]["id"].as_str().map(str::to_string) },
        None => Live::None,
    })
}

async fn act(cfg: &FacebookConfig, target: &str, o: Outbound) -> Result<(), String> {
    let (req, what) = match o {
        Outbound::Say { text, .. } => (crate::http().post(format!("{}/{target}/comments", cfg.ep.graph)).form(&[("message", text.as_str()), ("access_token", cfg.page_token.expose_secret())]), "post a comment"),
        Outbound::Delete { message_id } | Outbound::Timeout { user_id: message_id, .. } => {
            (crate::http().delete(format!("{}/{message_id}", cfg.ep.graph)).query(&[("access_token", cfg.page_token.expose_secret())]), "remove a comment")
        }
        Outbound::Stop => return Ok(()),
    };
    let resp = req.send().await.map_err(net_err)?;
    if resp.status().is_success() {
        return Ok(());
    }
    let v: Value = resp.json().await.unwrap_or(Value::Null);
    let (code, _, m) = graph_error(&v);
    Err(match code {
        190 => "Facebook sign-in expired. Sign in again.".into(),
        10 | 200 => format!("Facebook did not allow the bot to {what}. Grant the Page permissions when signing in."),
        _ => format!("Facebook refused to {what} ({m})."),
    })
}

async fn run(cfg: FacebookConfig, mut rx: mpsc::UnboundedReceiver<Outbound>, events: mpsc::UnboundedSender<ChatEvent>) {
    let mut attempt = 0u32;
    let mut sent = RecentSent::default();
    loop {
        state(&events, ChatState::Connecting);
        let (live_id, target) = match find_live(&cfg).await {
            Ok(Live::Found { live_id, video_id }) => {
                let target = video_id.unwrap_or_else(|| live_id.clone());
                (live_id, target)
            }
            Ok(Live::None) => {
                state(&events, ChatState::Reconnecting { attempt: 0, in_secs: 30, reason: "Waiting for a live video on this Facebook Page.".into() });
                if !wait_or_stop(&mut rx, 30).await {
                    return state(&events, ChatState::Stopped { error: None });
                }
                continue;
            }
            Err((true, m)) => return state(&events, ChatState::Stopped { error: Some(m) }),
            Err((false, m)) => {
                attempt += 1;
                let d = backoff(attempt);
                state(&events, ChatState::Reconnecting { attempt, in_secs: d, reason: m });
                if !wait_or_stop(&mut rx, d).await {
                    return state(&events, ChatState::Stopped { error: None });
                }
                continue;
            }
        };
        let resp = crate::http()
            .get(format!("{}/{live_id}/live_comments", cfg.ep.streaming))
            .query(&[("access_token", cfg.page_token.expose_secret()), ("comment_rate", "ten_per_second"), ("fields", "from{name,id},message")])
            .timeout(Duration::from_secs(60 * 60 * 24))
            .send()
            .await;
        let mut resp = match resp {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                let v: Value = r.json().await.unwrap_or(Value::Null);
                let (code, _, m) = graph_error(&v);
                if code == 190 {
                    return state(&events, ChatState::Stopped { error: Some("Facebook sign-in expired. Sign in again.".into()) });
                }
                attempt += 1;
                let d = backoff(attempt);
                state(&events, ChatState::Reconnecting { attempt, in_secs: d, reason: format!("Facebook comments stream refused: {m}") });
                if !wait_or_stop(&mut rx, d).await {
                    return state(&events, ChatState::Stopped { error: None });
                }
                continue;
            }
            Err(e) => {
                attempt += 1;
                let d = backoff(attempt);
                state(&events, ChatState::Reconnecting { attempt, in_secs: d, reason: net_err(e) });
                if !wait_or_stop(&mut rx, d).await {
                    return state(&events, ChatState::Stopped { error: None });
                }
                continue;
            }
        };
        state(&events, ChatState::Joined { read_only: false });
        let joined = Instant::now();
        let mut buf = String::new();
        let mut deadline = tokio::time::Instant::now() + Duration::from_secs(120);
        let mut viewer_tick = tokio::time::interval(VIEWER_POLL);
        viewer_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let reason = loop {
            tokio::select! {
                _ = viewer_tick.tick() => {
                    let url = format!("{}/{live_id}", cfg.ep.graph);
                    if let Ok(r) = crate::http().get(url).query(&[("fields", "live_views"), ("access_token", cfg.page_token.expose_secret())]).send().await
                        && r.status().is_success()
                    {
                        let v: Value = r.json().await.unwrap_or(Value::Null);
                        let _ = events.send(ChatEvent::Viewers(v["live_views"].as_u64()));
                    }
                }
                chunk = tokio::time::timeout_at(deadline, resp.chunk()) => {
                    deadline = tokio::time::Instant::now() + Duration::from_secs(120);
                    let bytes = match chunk {
                        Err(_) => break "No data from Facebook for 2 minutes.".to_string(),
                        Ok(Err(e)) => break net_err(e),
                        Ok(Ok(None)) => break "The Facebook comments stream ended.".to_string(),
                        Ok(Ok(Some(b))) => b,
                    };
                    buf.push_str(&String::from_utf8_lossy(&bytes));
                    while let Some(i) = buf.find('\n') {
                        let line: String = buf.drain(..=i).collect();
                        let Some(data) = line.trim_end().strip_prefix("data:") else { continue };
                        let Ok(v) = serde_json::from_str::<Value>(data.trim()) else { continue };
                        if let Some(m) = to_chat_message(&v, &cfg.page_id) {
                            if sent.take_echo(m.role == Role::Broadcaster, &m.text) { continue; }
                            let _ = events.send(ChatEvent::Message(m));
                        }
                    }
                }
                c = rx.recv() => {
                    match c {
                        None | Some(Outbound::Stop) => return state(&events, ChatState::Stopped { error: None }),
                        Some(o) => {
                            let note = matches!(o, Outbound::Timeout { .. });
                            if let Outbound::Say { text, .. } = &o { sent.push(text); }
                            match act(&cfg, &target, o).await {
                                Ok(()) if note => { let _ = events.send(ChatEvent::Notice("Facebook has no timeouts; the comment was removed instead.".into())); }
                                Ok(()) => {}
                                Err(e) => { let _ = events.send(ChatEvent::Error(e)); }
                            }
                        }
                    }
                }
            }
        };
        if joined.elapsed() > Duration::from_secs(60) {
            attempt = 0;
        }
        attempt += 1;
        let d = backoff(attempt);
        state(&events, ChatState::Reconnecting { attempt, in_secs: d, reason });
        if !wait_or_stop(&mut rx, d).await {
            return state(&events, ChatState::Stopped { error: None });
        }
    }
}
