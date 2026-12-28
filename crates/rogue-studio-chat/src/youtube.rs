//! YouTube live chat through the YouTube Data API v3.
//!
//! - Sign-in: Google's device flow with the user's own OAuth client of type
//!   "TVs and Limited Input devices" (its client secret is not confidential
//!   for this client type, but is still kept in the OS keychain).
//! - Reading: the API is poll-based. The connector waits as long as YouTube
//!   asks (`pollingIntervalMillis`) and never less than the configured
//!   minimum, because every request uses the project's daily quota.
//! - Writing: messages, deletions and temporary bans (timeouts).

use std::time::Duration;

use rogue_studio_core::bot::{ChatMessage, Role};
use rogue_studio_core::overlays::{Activity, ActivityKind};
use rogue_studio_core::secrets::SecretString;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::common::{Outbound, PlatformHandle, RecentSent, Tokens, net_err, state, wait_or_stop};
use crate::twitch::{ChatEvent, ChatState};

pub const SCOPE: &str = "https://www.googleapis.com/auth/youtube";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub oauth: String,
    pub api: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints { oauth: "https://oauth2.googleapis.com".into(), api: "https://www.googleapis.com/youtube/v3".into() }
    }
}

pub struct Creds {
    pub client_id: String,
    pub client_secret: SecretString,
}

// ------------------------------------------------------------------ sign-in

#[derive(Debug, Clone)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_url: String,
    pub expires_in: u64,
    pub interval: u64,
}

pub enum Poll {
    Pending,
    SlowDown,
    Done(Tokens),
}

#[derive(Deserialize)]
struct GErr {
    #[serde(default)]
    error: Value,
    #[serde(default)]
    error_description: String,
}

pub async fn start_device(ep: &Endpoints, client_id: &str) -> Result<DeviceCode, String> {
    #[derive(Deserialize)]
    struct R {
        device_code: String,
        user_code: String,
        verification_url: String,
        expires_in: u64,
        interval: u64,
    }
    let resp = crate::http().post(format!("{}/device/code", ep.oauth)).form(&[("client_id", client_id), ("scope", SCOPE)]).send().await.map_err(net_err)?;
    if !resp.status().is_success() {
        let e = resp.json::<GErr>().await.ok();
        let code = e.as_ref().and_then(|e| e.error.as_str().map(str::to_string)).unwrap_or_default();
        return Err(match code.as_str() {
            "invalid_client" => "Google does not recognise this client ID. Copy it again from Google Cloud Console.".into(),
            "unauthorized_client" | "invalid_scope" => "This Google client is not of type \"TVs and Limited Input devices\", or the YouTube Data API is not enabled for its project.".into(),
            _ => format!("Google refused to start sign-in ({}).", e.map(|e| e.error_description).unwrap_or(code)),
        });
    }
    let r: R = resp.json().await.map_err(net_err)?;
    Ok(DeviceCode { device_code: r.device_code, user_code: r.user_code, verification_url: r.verification_url, expires_in: r.expires_in, interval: r.interval.max(1) })
}

#[derive(Deserialize)]
struct TokenResp {
    access_token: String,
    refresh_token: Option<String>,
}

pub async fn poll_device(ep: &Endpoints, creds: &Creds, device_code: &str) -> Result<Poll, String> {
    let resp = crate::http()
        .post(format!("{}/token", ep.oauth))
        .form(&[
            ("client_id", creds.client_id.as_str()),
            ("client_secret", creds.client_secret.expose_secret()),
            ("device_code", device_code),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ])
        .send()
        .await
        .map_err(net_err)?;
    if resp.status().is_success() {
        let t: TokenResp = resp.json().await.map_err(net_err)?;
        return Ok(Poll::Done(Tokens { access: SecretString::new(t.access_token), refresh: t.refresh_token.map(SecretString::new) }));
    }
    let e = resp.json::<GErr>().await.ok();
    match e.as_ref().and_then(|e| e.error.as_str()).unwrap_or("") {
        "authorization_pending" => Ok(Poll::Pending),
        "slow_down" => Ok(Poll::SlowDown),
        "access_denied" => Err("Sign-in was declined on Google.".into()),
        "expired_token" => Err("The sign-in code expired. Start again.".into()),
        "invalid_client" => Err("Google rejected the client ID or client secret.".into()),
        other => Err(format!("Google sign-in failed ({other}).")),
    }
}

pub async fn refresh(ep: &Endpoints, creds: &Creds, refresh_token: &SecretString) -> Result<Tokens, String> {
    let resp = crate::http()
        .post(format!("{}/token", ep.oauth))
        .form(&[
            ("client_id", creds.client_id.as_str()),
            ("client_secret", creds.client_secret.expose_secret()),
            ("refresh_token", refresh_token.expose_secret()),
            ("grant_type", "refresh_token"),
        ])
        .send()
        .await
        .map_err(net_err)?;
    if !resp.status().is_success() {
        return Err("Google no longer accepts the saved sign-in. Sign in with YouTube again.".into());
    }
    let t: TokenResp = resp.json().await.map_err(net_err)?;
    Ok(Tokens {
        access: SecretString::new(t.access_token),
        // Google keeps the old refresh token valid and usually returns none here.
        refresh: Some(t.refresh_token.map(SecretString::new).unwrap_or_else(|| SecretString::new(refresh_token.expose_secret()))),
    })
}

/// The signed-in channel: (channel id, title).
pub async fn my_channel(ep: &Endpoints, token: &SecretString) -> Result<(String, String), String> {
    let resp = crate::http().get(format!("{}/channels", ep.api)).query(&[("part", "snippet"), ("mine", "true")]).bearer_auth(token.expose_secret()).send().await.map_err(net_err)?;
    if resp.status().as_u16() == 401 {
        return Err("unauthorized".into());
    }
    let v: Value = resp.json().await.map_err(net_err)?;
    let item = v["items"].get(0).ok_or("This Google account has no YouTube channel.")?;
    Ok((item["id"].as_str().unwrap_or("").to_string(), item["snippet"]["title"].as_str().unwrap_or("").to_string()))
}

// ------------------------------------------------------------------ chat

const VIEWER_POLL: Duration = Duration::from_secs(60);

pub struct YoutubeConfig {
    pub ep: Endpoints,
    pub creds: Creds,
    pub tokens: Tokens,
    /// Never poll more often than this (quota protection), even if YouTube allows it.
    pub min_poll_ms: u64,
}

pub fn spawn(rt: &tokio::runtime::Handle, cfg: YoutubeConfig, events: mpsc::UnboundedSender<ChatEvent>) -> PlatformHandle {
    let (tx, rx) = mpsc::unbounded_channel();
    rt.spawn(run(cfg, rx, events));
    PlatformHandle { tx, read_only: false }
}

enum ApiErr {
    Auth(String),
    Quota,
    ChatEnded,
    Other(String),
}

impl ApiErr {
    fn text(&self) -> String {
        match self {
            ApiErr::Auth(m) | ApiErr::Other(m) => m.clone(),
            ApiErr::Quota => "The YouTube API daily quota of your Google project is used up. It resets at midnight Pacific time; you can ask Google for more in Cloud Console.".into(),
            ApiErr::ChatEnded => "The live chat has ended.".into(),
        }
    }
}

struct Api {
    cfg: YoutubeConfig,
    events: mpsc::UnboundedSender<ChatEvent>,
}

impl Api {
    async fn call(&mut self, method: reqwest::Method, path: &str, query: &[(&str, &str)], body: Option<Value>) -> Result<Value, ApiErr> {
        for attempt in 0..2 {
            let mut req = crate::http().request(method.clone(), format!("{}{path}", self.cfg.ep.api)).query(query).bearer_auth(self.cfg.tokens.access.expose_secret());
            if let Some(b) = &body {
                req = req.json(b);
            }
            let resp = req.send().await.map_err(|e| ApiErr::Other(net_err(e)))?;
            let status = resp.status().as_u16();
            if status == 401 && attempt == 0 {
                let Some(r) = &self.cfg.tokens.refresh else { return Err(ApiErr::Auth("YouTube sign-in expired. Sign in again.".into())) };
                let t = refresh(&self.cfg.ep, &self.cfg.creds, r).await.map_err(ApiErr::Auth)?;
                let _ = self.events.send(ChatEvent::Tokens { access: SecretString::new(t.access.expose_secret()), refresh: t.refresh.as_ref().map(|r| SecretString::new(r.expose_secret())) });
                self.cfg.tokens = t;
                continue;
            }
            if (200..300).contains(&status) {
                return Ok(if status == 204 { Value::Null } else { resp.json().await.unwrap_or(Value::Null) });
            }
            let v: Value = resp.json().await.unwrap_or(Value::Null);
            let reason = v["error"]["errors"][0]["reason"].as_str().unwrap_or("").to_string();
            let msg = v["error"]["message"].as_str().unwrap_or("").to_string();
            return Err(match (status, reason.as_str()) {
                (401, _) => ApiErr::Auth("YouTube sign-in expired. Sign in again.".into()),
                (_, "quotaExceeded" | "dailyLimitExceeded") => ApiErr::Quota,
                (_, "liveChatEnded" | "liveChatNotFound" | "liveChatDisabled") => ApiErr::ChatEnded,
                (403, "forbidden" | "insufficientPermissions") => ApiErr::Other("YouTube did not allow this. The signed-in channel must own the stream or be a moderator in its chat.".into()),
                _ => ApiErr::Other(format!("YouTube refused the request (HTTP {status}{}).", if msg.is_empty() { String::new() } else { format!(": {msg}") })),
            });
        }
        unreachable!("loop returns")
    }
}

/// Super Chats, Super Stickers and memberships as alerts.
pub fn to_activity(item: &Value, now_ms: i64) -> Option<Activity> {
    let s = &item["snippet"];
    let user = item["authorDetails"]["displayName"].as_str().unwrap_or("YouTube viewer").to_string();
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let (kind, amount, message) = match s["type"].as_str()? {
        "superChatEvent" => (ActivityKind::SuperChat, text(&s["superChatDetails"]["amountDisplayString"]), text(&s["superChatDetails"]["userComment"])),
        "superStickerEvent" => (ActivityKind::SuperChat, text(&s["superStickerDetails"]["amountDisplayString"]), String::new()),
        "newSponsorEvent" => {
            let level = text(&s["newSponsorDetails"]["memberLevelName"]);
            (ActivityKind::Membership, if level.is_empty() { level } else { format!("({level})") }, String::new())
        }
        "memberMilestoneChatEvent" => {
            let months = s["memberMilestoneChatDetails"]["memberMonth"].as_u64().unwrap_or(0);
            (ActivityKind::Membership, format!("for {months} months"), text(&s["memberMilestoneChatDetails"]["userComment"]))
        }
        "membershipGiftingEvent" => {
            let n = s["membershipGiftingDetails"]["giftMembershipsCount"].as_u64().unwrap_or(1);
            (ActivityKind::GiftSubs, format!("{n} membership{}", if n == 1 { "" } else { "s" }), String::new())
        }
        _ => return None,
    };
    Some(Activity { kind, platform: "youtube".into(), user, amount, message, at_ms: now_ms })
}

pub fn to_chat_message(item: &Value) -> Option<ChatMessage> {
    let s = &item["snippet"];
    let kind = s["type"].as_str()?;
    let text = match kind {
        "textMessageEvent" => s["textMessageDetails"]["messageText"].as_str().or(s["displayMessage"].as_str())?,
        "superChatEvent" => s["superChatDetails"]["userComment"].as_str().unwrap_or(""),
        _ => return None,
    };
    let a = &item["authorDetails"];
    let name = a["displayName"].as_str().unwrap_or("YouTube viewer");
    let role = if a["isChatOwner"].as_bool() == Some(true) {
        Role::Broadcaster
    } else if a["isChatModerator"].as_bool() == Some(true) {
        Role::Moderator
    } else if a["isChatSponsor"].as_bool() == Some(true) {
        Role::Subscriber
    } else {
        Role::Everyone
    };
    Some(ChatMessage {
        platform: "youtube".into(),
        id: item["id"].as_str().unwrap_or("").to_string(),
        user_id: a["channelId"].as_str().unwrap_or("").to_string(),
        login: name.trim_start_matches('@').to_lowercase(),
        display_name: name.to_string(),
        role,
        text: text.to_string(),
    })
}

async fn run(cfg: YoutubeConfig, mut rx: mpsc::UnboundedReceiver<Outbound>, events: mpsc::UnboundedSender<ChatEvent>) {
    let min_poll = cfg.min_poll_ms.max(1000);
    let mut api = Api { cfg, events: events.clone() };
    let mut sent = RecentSent::default();
    let stop = |error: Option<String>| ChatState::Stopped { error };
    'outer: loop {
        state(&events, ChatState::Connecting);
        let own = match my_channel(&api.cfg.ep, &api.cfg.tokens.access).await {
            Ok((id, _)) => id,
            Err(e) if e == "unauthorized" => match api.call(reqwest::Method::GET, "/channels", &[("part", "id"), ("mine", "true")], None).await {
                Ok(v) => v["items"][0]["id"].as_str().unwrap_or("").to_string(),
                Err(e) => return state(&events, stop(Some(e.text()))),
            },
            Err(e) => {
                state(&events, ChatState::Reconnecting { attempt: 1, in_secs: 15, reason: e });
                if !wait_or_stop(&mut rx, 15).await {
                    return state(&events, stop(None));
                }
                continue;
            }
        };
        // Find the live broadcast and its chat.
        let found = match api.call(reqwest::Method::GET, "/liveBroadcasts", &[("part", "snippet"), ("broadcastStatus", "active"), ("broadcastType", "all")], None).await {
            Ok(v) => v["items"].as_array().and_then(|a| {
                a.iter().find_map(|b| b["snippet"]["liveChatId"].as_str().map(|c| (b["id"].as_str().unwrap_or("").to_string(), c.to_string())))
            }),
            Err(ApiErr::Auth(m)) => return state(&events, stop(Some(m))),
            Err(ApiErr::Quota) => return state(&events, stop(Some(ApiErr::Quota.text()))),
            Err(e) => {
                state(&events, ChatState::Reconnecting { attempt: 1, in_secs: 15, reason: e.text() });
                if !wait_or_stop(&mut rx, 15).await {
                    return state(&events, stop(None));
                }
                continue;
            }
        };
        let Some((video_id, chat_id)) = found else {
            state(&events, ChatState::Reconnecting { attempt: 0, in_secs: 30, reason: "Waiting for a live broadcast on this YouTube channel.".into() });
            if !wait_or_stop(&mut rx, 30).await {
                return state(&events, stop(None));
            }
            continue;
        };
        state(&events, ChatState::Joined { read_only: false });
        let mut page: Option<String> = None;
        let mut first = true;
        let mut wait_ms = 0u64;
        let mut viewers_at = std::time::Instant::now();
        loop {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(wait_ms)) => {
                    let mut q = vec![("liveChatId", chat_id.as_str()), ("part", "snippet,authorDetails"), ("maxResults", "200")];
                    if let Some(p) = &page { q.push(("pageToken", p.as_str())); }
                    match api.call(reqwest::Method::GET, "/liveChat/messages", &q, None).await {
                        Ok(v) => {
                            page = v["nextPageToken"].as_str().map(str::to_string);
                            wait_ms = v["pollingIntervalMillis"].as_u64().unwrap_or(5000).max(min_poll);
                            // The first page is history: do not answer old messages.
                            if !first {
                                for item in v["items"].as_array().into_iter().flatten() {
                                    if let Some(a) = to_activity(item, rogue_studio_core::now_millis()) {
                                        let _ = events.send(ChatEvent::Activity(a));
                                    }
                                    if let Some(m) = to_chat_message(item) {
                                        if sent.take_echo(m.user_id == own, &m.text) { continue; }
                                        let _ = events.send(ChatEvent::Message(m));
                                    }
                                }
                            }
                            first = false;
                            // Viewer count: one cheap call (1 quota unit) a minute.
                            if !video_id.is_empty() && std::time::Instant::now() >= viewers_at {
                                viewers_at = std::time::Instant::now() + VIEWER_POLL;
                                if let Ok(d) = api.call(reqwest::Method::GET, "/videos", &[("part", "liveStreamingDetails"), ("id", video_id.as_str())], None).await {
                                    let n = d["items"][0]["liveStreamingDetails"]["concurrentViewers"].as_str().and_then(|s| s.parse::<u64>().ok());
                                    let _ = events.send(ChatEvent::Viewers(n));
                                }
                            }
                            if v["offlineAt"].is_string() {
                                let _ = events.send(ChatEvent::Notice("The YouTube broadcast went offline.".into()));
                                continue 'outer;
                            }
                        }
                        Err(ApiErr::ChatEnded) => {
                            let _ = events.send(ChatEvent::Notice("The YouTube live chat ended.".into()));
                            continue 'outer;
                        }
                        Err(e @ (ApiErr::Auth(_) | ApiErr::Quota)) => return state(&events, stop(Some(e.text()))),
                        Err(e) => {
                            let _ = events.send(ChatEvent::Error(e.text()));
                            wait_ms = 15_000;
                        }
                    }
                }
                c = rx.recv() => {
                    let r = match c {
                        None | Some(Outbound::Stop) => return state(&events, stop(None)),
                        Some(Outbound::Say { text, .. }) => {
                            sent.push(&text);
                            let body = json!({ "snippet": { "liveChatId": chat_id, "type": "textMessageEvent", "textMessageDetails": { "messageText": text } } });
                            api.call(reqwest::Method::POST, "/liveChat/messages", &[("part", "snippet")], Some(body)).await.map(|_| ())
                        }
                        Some(Outbound::Delete { message_id }) => api.call(reqwest::Method::DELETE, "/liveChat/messages", &[("id", message_id.as_str())], None).await.map(|_| ()),
                        Some(Outbound::Timeout { user_id, seconds, .. }) => {
                            let body = json!({ "snippet": { "liveChatId": chat_id, "type": "temporary", "banDurationSeconds": seconds, "bannedUserDetails": { "channelId": user_id } } });
                            api.call(reqwest::Method::POST, "/liveChat/bans", &[("part", "snippet")], Some(body)).await.map(|_| ())
                        }
                    };
                    if let Err(e) = r {
                        if let ApiErr::Auth(_) | ApiErr::Quota = e { return state(&events, stop(Some(e.text()))); }
                        let _ = events.send(ChatEvent::Error(e.text()));
                    }
                    // Keep polling on schedule after handling a command.
                    wait_ms = wait_ms.min(min_poll);
                }
            }
        }
    }
}
