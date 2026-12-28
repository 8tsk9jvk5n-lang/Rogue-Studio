//! Pulsoid: heart rate over a websocket (docs.pulsoid.net), with OAuth
//! device sign-in or a token the user made.

use std::sync::Arc;
use std::time::Duration;

use rogue_studio_chat::common::{net_err, open_ws};
use rogue_studio_core::secrets::SecretString;
use serde_json::Value;

use crate::{End, Endpoints, Link, SignInPoll, SignInStart, Update, next_json, plausible, text};

const SCOPE: &str = "data:heart_rate:read";

pub(crate) async fn session(url: String, token: Arc<SecretString>, link: Link) -> End {
    match run(&url, &token, &link).await {
        Err(e) => e,
        Ok(()) => End::Retry("Pulsoid closed the connection.".into()),
    }
}

async fn run(url: &str, token: &SecretString, link: &Link) -> Result<(), End> {
    // The token goes in a header rather than the address, so it can't end up in a log.
    let auth = format!("Bearer {}", token.expose_secret());
    let mut ws = open_ws(url, "Pulsoid", &[("Authorization", &auth)]).await.map_err(|e| End::ws(e, "Pulsoid didn't accept the token. Sign in again or paste a new one."))?;
    link.connected("");
    loop {
        let m = next_json(&mut ws, "Pulsoid").await?;
        if let Some(bpm) = plausible(m["data"]["heart_rate"].as_f64()) {
            link.send(Update::HeartRate(bpm));
        }
    }
}

pub async fn start_sign_in(ep: &Endpoints, client_id: &str) -> Result<SignInStart, String> {
    let r = rogue_studio_chat::http()
        .post(format!("{}/oauth2/device_authorization", ep.pulsoid))
        .form(&[("client_id", client_id), ("scope", SCOPE)])
        .send()
        .await
        .map_err(net_err)?;
    let ok = r.status().is_success();
    let v: Value = r.json().await.unwrap_or_default();
    let (device, url) = (text(&v["device_code"]), v["verification_uri_complete"].as_str().or(v["verification_uri"].as_str()).unwrap_or("").to_string());
    if !ok || device.is_empty() || !(url.starts_with("https://") || cfg!(debug_assertions)) {
        return Err(match v["error_description"].as_str().or(v["error"].as_str()) {
            Some(e) => format!("Pulsoid didn't start the sign-in: {}. Check the client ID.", crate::clip(e, 200)),
            None => "Pulsoid didn't start the sign-in. Check the client ID.".into(),
        });
    }
    Ok(SignInStart { url, code: text(&v["user_code"]), expires_secs: v["expires_in"].as_u64().unwrap_or(600), interval_secs: v["interval"].as_u64().unwrap_or(5).clamp(1, 60), device, verifier: String::new() })
}

pub async fn poll_sign_in(ep: &Endpoints, client_id: &str, s: &SignInStart) -> Result<SignInPoll, String> {
    let r = rogue_studio_chat::http()
        .post(format!("{}/oauth2/token", ep.pulsoid))
        .timeout(Duration::from_secs(15))
        .form(&[("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("device_code", &s.device), ("client_id", client_id)])
        .send()
        .await;
    // A dropped request says nothing about the sign-in: ask again.
    let Ok(r) = r else { return Ok(SignInPoll::Pending) };
    let server_trouble = r.status().is_server_error();
    let v: Value = r.json().await.unwrap_or_default();
    if let Some(t) = v["access_token"].as_str() {
        return Ok(SignInPoll::Done(SecretString::new(t)));
    }
    match v["error"].as_str() {
        Some("authorization_pending" | "slow_down") => Ok(SignInPoll::Pending),
        _ if server_trouble => Ok(SignInPoll::Pending),
        Some("expired_token") => Err("The sign-in took too long. Start again.".into()),
        Some("invalid_grant") => Err("The sign-in wasn't approved.".into()),
        _ => Err("Pulsoid refused the sign-in. Start again.".into()),
    }
}
