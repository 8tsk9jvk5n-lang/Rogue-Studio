//! Crowd Control: effects viewers send, from the streamer's public topic
//! (developer.crowdcontrol.live). Rogue Studio only listens; it never
//! answers, charges or refunds an effect.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rogue_studio_chat::common::{b64url, net_err, random_token};
use rogue_studio_core::integrations::Service;
use rogue_studio_core::now_millis;
use rogue_studio_core::overlays::ActivityKind;
use rogue_studio_core::secrets::SecretString;
use serde_json::{Value, json};

use crate::{End, Endpoints, Link, Seen, SignInPoll, SignInStart, Update, dial, locked, next_text, send_json, text};

/// Closed after 10 idle minutes; and always 2 hours after connecting.
const PING_EVERY: Duration = Duration::from_secs(8 * 60);
const PONG_WITHIN: Duration = Duration::from_secs(15);
const LIFETIME: Duration = Duration::from_secs(115 * 60);
/// Tokens last a day; renew with half of it left.
const RENEW_BEFORE_MS: i64 = 12 * 3_600_000;

struct Claims {
    uid: String,
    jti: String,
    name: String,
    exp_ms: i64,
}

fn unb64url(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// Reads whose token it is. Not a check: Crowd Control does that.
fn claims(token: &str) -> Option<Claims> {
    let v: Value = serde_json::from_slice(&unb64url(token.split('.').nth(1)?)?).ok()?;
    let uid = v["ccUID"].as_str()?.to_string();
    if uid.is_empty() || !uid.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return None;
    }
    Some(Claims { uid, jti: text(&v["jti"]), name: text(&v["name"]), exp_ms: v["exp"].as_i64().unwrap_or(0) * 1000 })
}

pub(crate) struct Shared {
    http: String,
    ws: String,
    token: Mutex<SecretString>,
    on_success: bool,
    seen: Mutex<Seen>,
}

impl Shared {
    pub fn new(http: String, ws: String, token: SecretString, on_success: bool) -> Result<Arc<Self>, String> {
        claims(token.expose_secret()).ok_or("The Crowd Control sign-in can't be read. Sign in again.")?;
        Ok(Arc::new(Shared { http, ws, token: Mutex::new(token), on_success, seen: Mutex::default() }))
    }
}

pub(crate) async fn session(s: Arc<Shared>, link: Link) -> End {
    match run(&s, &link).await {
        Err(e) => e,
        Ok(()) => End::Retry("Crowd Control closed the connection.".into()),
    }
}

/// Renews the token while it is still valid.
async fn renew(s: &Shared, link: &Link) {
    let token = locked(&s.token).expose_secret().to_string();
    let Some(c) = claims(&token) else { return };
    let left = c.exp_ms - now_millis();
    if !(0..RENEW_BEFORE_MS).contains(&left) {
        return;
    }
    let r = rogue_studio_chat::http().post(format!("{}/auth/token/extend", s.http)).header("Authorization", format!("cc-auth-token {token}")).json(&json!({ "jti": c.jti })).send().await;
    let fresh = match r {
        Ok(r) if r.status().is_success() => r.json::<Value>().await.ok().and_then(|v| v["token"].as_str().map(str::to_string)),
        _ => None,
    };
    match fresh.filter(|t| claims(t).is_some()) {
        Some(t) => {
            *locked(&s.token) = SecretString::new(t.clone());
            link.send(Update::Secret { key: "token", value: SecretString::new(t) });
        }
        None => tracing::info!("the Crowd Control sign-in could not be renewed yet"),
    }
}

async fn run(s: &Shared, link: &Link) -> Result<(), End> {
    renew(s, link).await;
    let token = locked(&s.token).expose_secret().to_string();
    let c = claims(&token).ok_or_else(|| End::Fatal("Sign in with Crowd Control again.".into()))?;
    let mut ws = dial(&s.ws, "Crowd Control").await.map_err(|e| End::Retry(e.message))?;
    let topic = format!("pub/{}", c.uid);
    // The public topic can be read without a token, so a sign-in that ran
    // out while Rogue Studio was closed keeps working.
    let mut with_token = c.exp_ms > now_millis();
    let subscribe = |with: bool| {
        let mut data = json!({ "topics": [topic] });
        if with {
            data["token"] = json!(token);
        }
        json!({ "action": "subscribe", "data": data })
    };
    send_json(&mut ws, &subscribe(with_token)).await?;
    let started = tokio::time::Instant::now();
    let mut ping_at = started + PING_EVERY;
    let mut pong_by: Option<tokio::time::Instant> = None;
    loop {
        tokio::select! {
            _ = tokio::time::sleep_until(started + LIFETIME) => return Err(End::Retry("Refreshing the connection.".into())),
            _ = tokio::time::sleep_until(pong_by.unwrap_or(ping_at)) => {
                if pong_by.is_some() {
                    return Err(End::Retry("Crowd Control stopped answering.".into()));
                }
                send_json(&mut ws, &json!({ "action": "ping" })).await?;
                pong_by = Some(tokio::time::Instant::now() + PONG_WITHIN);
            }
            m = next_text(&mut ws, "Crowd Control") => {
                let m = m?;
                pong_by = None;
                ping_at = tokio::time::Instant::now() + PING_EVERY;
                let Ok(v) = serde_json::from_str::<Value>(&m) else { continue };
                let p = &v["payload"];
                match (v["domain"].as_str().unwrap_or(""), v["type"].as_str().unwrap_or("")) {
                    ("direct", "subscription-result") => {
                        let has = |k: &str| p[k].as_array().is_some_and(|a| a.iter().any(|t| t == topic.as_str()));
                        if has("success") {
                            link.connected(c.name.clone());
                        } else if with_token {
                            with_token = false;
                            send_json(&mut ws, &subscribe(false)).await?;
                        } else {
                            return Err(End::Fatal("Crowd Control didn't allow reading your effects. Sign in again.".into()));
                        }
                    }
                    // How it refuses an expired or missing token.
                    ("direct", "bad-request") if !link.up.load(std::sync::atomic::Ordering::Relaxed) => {
                        if !with_token {
                            return Err(End::Fatal("The Crowd Control sign-in has run out. Sign in again.".into()));
                        }
                        with_token = false;
                        send_json(&mut ws, &subscribe(false)).await?;
                    }
                    ("pub", "effect-request") if !s.on_success => effect(p, s, link),
                    ("pub", "effect-success") if s.on_success => effect(p, s, link),
                    _ => {}
                }
            }
        }
    }
}

/// Names are plain text or `{ "public": "…" }`.
fn name(v: &Value) -> Option<String> {
    v.as_str().or(v["public"].as_str()).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn effect(p: &Value, s: &Shared, link: &Link) {
    let retry = p["sourceDetails"]["type"] == "crowd-control-retry";
    if retry || !locked(&s.seen).first(&text(&p["requestID"])) {
        return;
    }
    let e = &p["effect"];
    let id = text(&e["effectID"]);
    let Some(effect) = name(&e["name"]).or((!id.is_empty()).then(|| id.clone())) else { return };
    let anonymous = p["anonymous"] == true;
    let user = p["userDisplay"]["name"].as_str().filter(|n| !n.is_empty()).or(p["requester"]["name"].as_str().filter(|_| !anonymous)).unwrap_or("");
    let quantity = p["quantity"].as_u64().unwrap_or(1).max(1);
    let shown = if quantity > 1 { format!("{effect} ×{quantity}") } else { effect.clone() };
    let duration = e["duration"].as_f64().or(e["duration"]["value"].as_f64());
    let payload = json!({ "effect": effect, "effectId": id, "quantity": quantity, "duration": duration, "game": name(&p["game"]["name"]), "test": p["sourceDetails"]["type"] == "crowd-control-test" });
    link.activity(ActivityKind::CrowdControl, Service::CrowdControl, user, shown, p["message"].as_str().unwrap_or(""), payload);
}

// ------------------------------------------------------------------ sign-in

pub async fn start_sign_in(ep: &Endpoints, app_id: &str) -> Result<SignInStart, String> {
    let verifier = random_token();
    let challenge = b64url(ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes()).as_ref());
    let r = rogue_studio_chat::http()
        .post(format!("{}/auth/application/code", ep.crowdcontrol))
        .json(&json!({ "appID": app_id, "scopes": ["profile:read", "session:read", "token:extend"], "codeChallenge": challenge, "codeChallengeMethod": "S256" }))
        .send()
        .await
        .map_err(net_err)?;
    let ok = r.status().is_success();
    let v: Value = r.json().await.unwrap_or_default();
    let (code, url) = (text(&v["code"]), text(&v["url"]));
    if !ok || code.is_empty() || !url.starts_with("http") {
        return Err(match v["message"].as_str() {
            Some(m) => format!("Crowd Control didn't start the sign-in: {}. Check the Application ID.", crate::clip(m, 200)),
            None => "Crowd Control didn't start the sign-in. Check the Application ID.".into(),
        });
    }
    // Their docs show http:// here; the approval page works over https.
    let url = if url.starts_with("http://auth.crowdcontrol.live/") { url.replacen("http://", "https://", 1) } else { url };
    Ok(SignInStart { url, code: code.clone(), expires_secs: 300, interval_secs: 3, device: code, verifier })
}

pub async fn poll_sign_in(ep: &Endpoints, app_id: &str, s: &SignInStart) -> Result<SignInPoll, String> {
    let r = rogue_studio_chat::http().post(format!("{}/auth/application/token", ep.crowdcontrol)).json(&json!({ "appID": app_id, "code": s.device, "codeVerifier": s.verifier })).send().await;
    // Refused until the streamer approves.
    let Ok(r) = r else { return Ok(SignInPoll::Pending) };
    if !r.status().is_success() {
        return Ok(SignInPoll::Pending);
    }
    let v: Value = r.json().await.unwrap_or_default();
    match v["token"].as_str() {
        Some(t) if claims(t).is_some() => Ok(SignInPoll::Done(SecretString::new(t))),
        Some(_) => Err("Crowd Control sent a sign-in Rogue Studio can't read.".into()),
        None => Ok(SignInPoll::Pending),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_token_and_rejects_nonsense() {
        let body = b64url(br#"{"ccUID":"ccuid-01j7","jti":"j1","name":"Ana \u00fc","exp":1700000000}"#);
        let c = claims(&format!("x.{body}.y")).unwrap();
        assert_eq!((c.uid.as_str(), c.jti.as_str(), c.name.as_str(), c.exp_ms), ("ccuid-01j7", "j1", "Ana ü", 1_700_000_000_000));
        assert!(claims("nonsense").is_none());
        assert!(claims(&format!("x.{}.y", b64url(br#"{"ccUID":"a/b"}"#))).is_none());
    }
}
