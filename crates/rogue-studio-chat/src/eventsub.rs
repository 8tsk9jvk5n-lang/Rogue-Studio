//! Twitch EventSub over WebSocket: follows, subscriptions, gifted subs,
//! cheers and raids, plus the viewer count from Helix once a minute.
//!
//! Runs next to the IRC chat connection while the bot is signed in. Twitch
//! only delivers subscription and cheer events to the broadcaster's own
//! sign-in, and follows to the broadcaster or a moderator; events the
//! sign-in can't receive are skipped with one notice saying why.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rogue_studio_core::overlays::{Activity, ActivityKind};
use rogue_studio_core::secrets::SecretString;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

use crate::Endpoints;
use crate::auth::{self, AuthError};
use crate::common::{backoff, connect_ws};
use crate::twitch::ChatEvent;

pub struct EventSubConfig {
    pub ep: Endpoints,
    pub client_id: String,
    pub access: SecretString,
    pub refresh: Option<SecretString>,
    /// Scopes of the sign-in (from token validation).
    pub scopes: Vec<String>,
    pub broadcaster_id: String,
    /// The signed-in account.
    pub user_id: String,
    pub viewer_poll: Duration,
}

/// Stops the task when dropped.
pub struct EventSubHandle {
    stop: Option<tokio::sync::oneshot::Sender<()>>,
}

impl Drop for EventSubHandle {
    fn drop(&mut self) {
        if let Some(s) = self.stop.take() {
            let _ = s.send(());
        }
    }
}

struct Sub {
    kind: &'static str,
    version: &'static str,
    scope: Option<&'static str>,
    broadcaster_only: bool,
    label: &'static str,
}

const SUBS: &[Sub] = &[
    Sub { kind: "channel.follow", version: "2", scope: Some("moderator:read:followers"), broadcaster_only: false, label: "follows" },
    Sub { kind: "channel.subscribe", version: "1", scope: Some("channel:read:subscriptions"), broadcaster_only: true, label: "subscriptions" },
    Sub { kind: "channel.subscription.message", version: "1", scope: Some("channel:read:subscriptions"), broadcaster_only: true, label: "resubscriptions" },
    Sub { kind: "channel.subscription.gift", version: "1", scope: Some("channel:read:subscriptions"), broadcaster_only: true, label: "gifted subs" },
    Sub { kind: "channel.cheer", version: "1", scope: Some("bits:read"), broadcaster_only: true, label: "cheers" },
    Sub { kind: "channel.raid", version: "1", scope: None, broadcaster_only: false, label: "raids" },
];

pub fn spawn(rt: &tokio::runtime::Handle, cfg: EventSubConfig, events: mpsc::UnboundedSender<ChatEvent>) -> EventSubHandle {
    let (tx, rx) = tokio::sync::oneshot::channel();
    rt.spawn(async move {
        tokio::select! {
            _ = run(cfg, events) => {}
            _ = rx => {}
        }
    });
    EventSubHandle { stop: Some(tx) }
}

fn name_or_anon(e: &Value, key: &str) -> String {
    if e["is_anonymous"].as_bool() == Some(true) {
        return "Anonymous".into();
    }
    e[key].as_str().filter(|s| !s.is_empty()).unwrap_or("Someone").to_string()
}

fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Turns an EventSub notification into an alert. `None` for events that are
/// covered by another notification (a gifted sub's `channel.subscribe`).
pub fn to_activity(kind: &str, e: &Value, now_ms: i64) -> Option<Activity> {
    let tier = |e: &Value| match e["tier"].as_str() {
        Some("2000") => "at Tier 2".to_string(),
        Some("3000") => "at Tier 3".to_string(),
        _ => String::new(),
    };
    let (k, user, amount, message) = match kind {
        "channel.follow" => (ActivityKind::Follow, name_or_anon(e, "user_name"), String::new(), String::new()),
        "channel.subscribe" => {
            if e["is_gift"].as_bool() == Some(true) {
                return None;
            }
            (ActivityKind::Subscribe, name_or_anon(e, "user_name"), tier(e), String::new())
        }
        "channel.subscription.message" => {
            let months = e["cumulative_months"].as_u64().unwrap_or(0);
            let amount = if months > 1 { format!("for {months} months") } else { tier(e) };
            (ActivityKind::Subscribe, name_or_anon(e, "user_name"), amount, e["message"]["text"].as_str().unwrap_or("").to_string())
        }
        "channel.subscription.gift" => (ActivityKind::GiftSubs, name_or_anon(e, "user_name"), plural(e["total"].as_u64().unwrap_or(1), "sub", "subs"), String::new()),
        "channel.cheer" => (ActivityKind::Cheer, name_or_anon(e, "user_name"), plural(e["bits"].as_u64().unwrap_or(0), "bit", "bits"), e["message"].as_str().unwrap_or("").to_string()),
        "channel.raid" => (
            ActivityKind::Raid,
            e["from_broadcaster_user_name"].as_str().unwrap_or("Someone").to_string(),
            plural(e["viewers"].as_u64().unwrap_or(0), "viewer", "viewers"),
            String::new(),
        ),
        _ => return None,
    };
    Some(Activity { kind: k, platform: "twitch".into(), user, amount, message, at_ms: now_ms })
}

struct Api {
    ep: Endpoints,
    client_id: String,
    scopes: Vec<String>,
    broadcaster_id: String,
    user_id: String,
    /// (access, refresh), shared by the viewer and event loops so a refresh
    /// by one is used by the other.
    tokens: tokio::sync::Mutex<(SecretString, Option<SecretString>)>,
    events: mpsc::UnboundedSender<ChatEvent>,
}

impl Api {
    async fn send(&self, build: impl Fn(&reqwest::Client, &str) -> reqwest::RequestBuilder) -> Result<reqwest::Response, AuthError> {
        for attempt in 0..2 {
            let token = self.tokens.lock().await.0.expose_secret().to_string();
            let resp = build(&crate::http(), &token).header("Client-Id", &self.client_id).send().await.map_err(|e| AuthError::Other(crate::common::net_err(e)))?;
            if resp.status().as_u16() == 401 && attempt == 0 {
                let mut t = self.tokens.lock().await;
                if t.0.expose_secret() == token {
                    let Some(r) = &t.1 else { return Err(AuthError::Unauthorized) };
                    let fresh = auth::refresh(&self.ep, &self.client_id, r).await?;
                    let _ = self.events.send(ChatEvent::Tokens { access: SecretString::new(fresh.access.expose_secret()), refresh: fresh.refresh.as_ref().map(|r| SecretString::new(r.expose_secret())) });
                    t.0 = fresh.access;
                    if fresh.refresh.is_some() {
                        t.1 = fresh.refresh;
                    }
                }
                continue;
            }
            return Ok(resp);
        }
        unreachable!("loop returns")
    }

    async fn viewers(&self) -> Result<Option<u64>, AuthError> {
        let url = format!("{}/streams", self.ep.helix_base);
        let resp = self.send(|c, t| c.get(&url).query(&[("user_id", self.broadcaster_id.as_str())]).bearer_auth(t)).await?;
        if !resp.status().is_success() {
            return Err(AuthError::Other(format!("Twitch did not return the viewer count (HTTP {}).", resp.status().as_u16())));
        }
        let v: Value = resp.json().await.map_err(|e| AuthError::Other(e.to_string()))?;
        Ok(v["data"].get(0).and_then(|s| s["viewer_count"].as_u64()))
    }

    /// Subscribes what this sign-in may receive; returns notes about what
    /// was skipped and why, for one notice.
    async fn subscribe(&self, session: &str) -> Result<Vec<String>, AuthError> {
        let is_broadcaster = self.user_id == self.broadcaster_id;
        let mut missing_scope = Vec::new();
        let mut not_broadcaster = Vec::new();
        let mut refused = Vec::new();
        let url = format!("{}/eventsub/subscriptions", self.ep.helix_base);
        for s in SUBS {
            if s.broadcaster_only && !is_broadcaster {
                not_broadcaster.push(s.label);
                continue;
            }
            if let Some(scope) = s.scope
                && !self.scopes.iter().any(|x| x == scope)
            {
                missing_scope.push(s.label);
                continue;
            }
            let condition = match s.kind {
                "channel.follow" => json!({ "broadcaster_user_id": self.broadcaster_id, "moderator_user_id": self.user_id }),
                "channel.raid" => json!({ "to_broadcaster_user_id": self.broadcaster_id }),
                _ => json!({ "broadcaster_user_id": self.broadcaster_id }),
            };
            let body = json!({ "type": s.kind, "version": s.version, "condition": condition, "transport": { "method": "websocket", "session_id": session } });
            let resp = self.send(|c, t| c.post(&url).json(&body).bearer_auth(t)).await?;
            match resp.status().as_u16() {
                200..=299 | 409 => {}
                _ => refused.push(s.label),
            }
        }
        let mut notes = Vec::new();
        if !not_broadcaster.is_empty() {
            notes.push(format!("{} reach only the channel owner's sign-in", not_broadcaster.join(", ")));
        }
        if !missing_scope.is_empty() {
            notes.push(format!("{} need you to sign in to Twitch again (new permissions)", missing_scope.join(", ")));
        }
        if !refused.is_empty() {
            notes.push(format!("Twitch refused {} (the bot must be a moderator for follows)", refused.join(", ")));
        }
        Ok(notes)
    }
}

async fn run(cfg: EventSubConfig, events: mpsc::UnboundedSender<ChatEvent>) {
    let poll = cfg.viewer_poll;
    let api = std::sync::Arc::new(Api {
        ep: cfg.ep,
        client_id: cfg.client_id,
        scopes: cfg.scopes,
        broadcaster_id: cfg.broadcaster_id,
        user_id: cfg.user_id,
        tokens: tokio::sync::Mutex::new((cfg.access, cfg.refresh)),
        events: events.clone(),
    });
    tokio::join!(viewer_loop(api.clone(), poll, events.clone()), event_loop(api, events));
}

async fn viewer_loop(api: std::sync::Arc<Api>, poll: Duration, events: mpsc::UnboundedSender<ChatEvent>) {
    let mut tick = tokio::time::interval(poll);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        match api.viewers().await {
            Ok(n) => {
                let _ = events.send(ChatEvent::Viewers(n));
            }
            Err(AuthError::Unauthorized) => return,
            Err(_) => {}
        }
    }
}

async fn event_loop(api: std::sync::Arc<Api>, events: mpsc::UnboundedSender<ChatEvent>) {
    let mut url = api.ep.eventsub_ws.clone();
    let mut attempt = 0u32;
    let mut notified = false;
    loop {
        let mut ws = match connect_ws(&url, "Twitch events").await {
            Ok(ws) => ws,
            Err(e) => {
                attempt += 1;
                let wait = backoff(attempt);
                let _ = events.send(ChatEvent::Error(format!("{e} Alerts retry in {wait} s.")));
                tokio::time::sleep(Duration::from_secs(wait)).await;
                url = api.ep.eventsub_ws.clone();
                continue;
            }
        };
        let mut keepalive = Duration::from_secs(30);
        let mut moved = false;
        let mut carried_over = url != api.ep.eventsub_ws;
        loop {
            let text = match tokio::time::timeout(keepalive, ws.next()).await {
                Err(_) | Ok(None) | Ok(Some(Err(_))) | Ok(Some(Ok(Message::Close(_)))) => break,
                Ok(Some(Ok(Message::Text(t)))) => t.to_string(),
                Ok(Some(Ok(Message::Ping(p)))) => {
                    let _ = ws.send(Message::Pong(p)).await;
                    continue;
                }
                Ok(Some(Ok(_))) => continue,
            };
            let v: Value = serde_json::from_str(&text).unwrap_or_default();
            match v["metadata"]["message_type"].as_str().unwrap_or("") {
                "session_welcome" => {
                    attempt = 0;
                    let s = &v["payload"]["session"];
                    keepalive = Duration::from_secs(s["keepalive_timeout_seconds"].as_u64().unwrap_or(10) + 10);
                    // After a session_reconnect the subscriptions carry over.
                    if std::mem::take(&mut carried_over) {
                        continue;
                    }
                    let id = s["id"].as_str().unwrap_or("").to_string();
                    match api.subscribe(&id).await {
                        Ok(notes) if !notes.is_empty() && !notified => {
                            notified = true;
                            let _ = events.send(ChatEvent::Notice(format!("Some Twitch alerts are off: {}.", notes.join("; "))));
                        }
                        Ok(_) => {}
                        Err(AuthError::Unauthorized) => {
                            let _ = events.send(ChatEvent::Error("Twitch sign-in expired, so alerts stopped. Sign in again.".into()));
                            return;
                        }
                        Err(e) => {
                            let _ = events.send(ChatEvent::Error(format!("Could not turn on Twitch alerts: {e}")));
                        }
                    }
                }
                "notification" => {
                    let kind = v["payload"]["subscription"]["type"].as_str().unwrap_or("");
                    if let Some(a) = to_activity(kind, &v["payload"]["event"], rogue_studio_core::now_millis()) {
                        let _ = events.send(ChatEvent::Activity(a));
                    }
                }
                "session_reconnect" => {
                    if let Some(u) = v["payload"]["session"]["reconnect_url"].as_str() {
                        url = u.to_string();
                        moved = true;
                        break;
                    }
                }
                "revocation" => {
                    let kind = v["payload"]["subscription"]["type"].as_str().unwrap_or("an event");
                    let _ = events.send(ChatEvent::Notice(format!("Twitch stopped sending {kind} (permission removed).")));
                }
                _ => {}
            }
        }
        drop(ws);
        if !moved {
            // A fresh session needs fresh subscriptions.
            attempt += 1;
            tokio::time::sleep(Duration::from_secs(backoff(attempt).min(5))).await;
            url = api.ep.eventsub_ws.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifications_become_alerts() {
        let a = to_activity("channel.follow", &json!({ "user_name": "Ana" }), 1).unwrap();
        assert_eq!((a.kind, a.user.as_str(), a.amount.as_str()), (ActivityKind::Follow, "Ana", ""));
        assert!(to_activity("channel.subscribe", &json!({ "user_name": "Bo", "is_gift": true, "tier": "1000" }), 1).is_none());
        let s = to_activity("channel.subscribe", &json!({ "user_name": "Bo", "is_gift": false, "tier": "2000" }), 1).unwrap();
        assert_eq!(s.amount, "at Tier 2");
        let r = to_activity("channel.subscription.message", &json!({ "user_name": "Cy", "cumulative_months": 7, "tier": "1000", "message": { "text": "hi" } }), 1).unwrap();
        assert_eq!((r.amount.as_str(), r.message.as_str()), ("for 7 months", "hi"));
        let g = to_activity("channel.subscription.gift", &json!({ "user_name": null, "is_anonymous": true, "total": 5 }), 1).unwrap();
        assert_eq!((g.user.as_str(), g.amount.as_str()), ("Anonymous", "5 subs"));
        let c = to_activity("channel.cheer", &json!({ "user_name": "Di", "bits": 1, "message": "Cheer1 go" }), 1).unwrap();
        assert_eq!(c.amount, "1 bit");
        let raid = to_activity("channel.raid", &json!({ "from_broadcaster_user_name": "BigStreamer", "viewers": 420 }), 1).unwrap();
        assert_eq!((raid.user.as_str(), raid.amount.as_str()), ("BigStreamer", "420 viewers"));
        assert!(to_activity("channel.unknown", &json!({}), 1).is_none());
    }
}
