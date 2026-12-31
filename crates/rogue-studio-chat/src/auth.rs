//! Twitch sign-in with the device-code flow (RFC 8628) for a public client.
//!
//! The user registers a free application at dev.twitch.tv (category "Chat
//! Bot", client type "Public") and pastes its client ID. No client secret
//! exists for public clients, so none is stored.

use rogue_studio_core::secrets::SecretString;
use serde::Deserialize;

use crate::Endpoints;

/// What the bot needs: read and send chat, delete messages, time users out.
/// Chat and moderation, plus reading followers, subscriptions and cheers for
/// overlay alerts (Milestone 6), and changing the title and category. Older
/// sign-ins without the last ones still work for chat; the rest then asks to
/// sign in again.
pub const SCOPES: &str = "chat:read chat:edit moderator:manage:chat_messages moderator:manage:banned_users moderator:read:followers channel:read:subscriptions bits:read channel:manage:broadcast";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

pub struct Tokens {
    pub access: SecretString,
    pub refresh: Option<SecretString>,
    pub expires_in: u64,
}

pub enum Poll {
    Pending,
    SlowDown,
    Done(Tokens),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Validated {
    pub login: String,
    pub user_id: String,
    pub scopes: Vec<String>,
    pub expires_in: u64,
}

#[derive(Debug)]
pub enum AuthError {
    /// The token is no longer valid; sign in again.
    Unauthorized,
    /// The user declined or the code expired.
    Denied(String),
    Other(String),
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthError::Unauthorized => write!(f, "Twitch no longer accepts the saved sign-in. Sign in again."),
            AuthError::Denied(m) | AuthError::Other(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for AuthError {}

fn net(e: reqwest::Error) -> AuthError {
    AuthError::Other(if e.is_timeout() || e.is_connect() { "Could not reach Twitch. Check your internet connection.".into() } else { format!("Twitch request failed: {}", rogue_studio_core::redact::sanitize(&e.without_url().to_string())) })
}

#[derive(Deserialize)]
struct Msg {
    #[serde(default)]
    message: String,
}

pub async fn start_device(ep: &Endpoints, client_id: &str) -> Result<DeviceCode, AuthError> {
    #[derive(Deserialize)]
    struct R {
        device_code: String,
        user_code: String,
        verification_uri: String,
        expires_in: u64,
        interval: u64,
    }
    let resp = crate::http().post(format!("{}/oauth2/device", ep.id_base)).form(&[("client_id", client_id), ("scopes", SCOPES)]).send().await.map_err(net)?;
    if !resp.status().is_success() {
        let m = resp.json::<Msg>().await.map(|m| m.message).unwrap_or_default();
        return Err(AuthError::Other(match m.as_str() {
            "invalid client" | "invalid client_id" => "Twitch does not recognise this client ID. Copy it again from dev.twitch.tv.".into(),
            _ if m.contains("public") || m.contains("client type") => "This Twitch application is not a public client. Set its client type to Public on dev.twitch.tv.".into(),
            _ => format!("Twitch refused to start sign-in ({m})."),
        }));
    }
    let r: R = resp.json().await.map_err(net)?;
    Ok(DeviceCode { device_code: r.device_code, user_code: r.user_code, verification_uri: r.verification_uri, expires_in: r.expires_in, interval: r.interval.max(1) })
}

#[derive(Deserialize)]
struct TokenResp {
    access_token: String,
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: u64,
}

pub async fn poll_device(ep: &Endpoints, client_id: &str, device_code: &str) -> Result<Poll, AuthError> {
    let resp = crate::http()
        .post(format!("{}/oauth2/token", ep.id_base))
        .form(&[("client_id", client_id), ("scopes", SCOPES), ("device_code", device_code), ("grant_type", "urn:ietf:params:oauth:grant-type:device_code")])
        .send()
        .await
        .map_err(net)?;
    if resp.status().is_success() {
        let t: TokenResp = resp.json().await.map_err(net)?;
        return Ok(Poll::Done(Tokens { access: SecretString::new(t.access_token), refresh: t.refresh_token.map(SecretString::new), expires_in: t.expires_in }));
    }
    let m = resp.json::<Msg>().await.map(|m| m.message).unwrap_or_default();
    match m.as_str() {
        "authorization_pending" => Ok(Poll::Pending),
        "slow_down" => Ok(Poll::SlowDown),
        "access_denied" => Err(AuthError::Denied("Sign-in was declined on Twitch.".into())),
        "expired_token" | "invalid device code" => Err(AuthError::Denied("The sign-in code expired. Start again.".into())),
        _ => Err(AuthError::Other(format!("Twitch sign-in failed ({m})."))),
    }
}

pub async fn refresh(ep: &Endpoints, client_id: &str, refresh_token: &SecretString) -> Result<Tokens, AuthError> {
    let resp = crate::http()
        .post(format!("{}/oauth2/token", ep.id_base))
        .form(&[("client_id", client_id), ("grant_type", "refresh_token"), ("refresh_token", refresh_token.expose_secret())])
        .send()
        .await
        .map_err(net)?;
    if resp.status() == reqwest::StatusCode::BAD_REQUEST || resp.status() == reqwest::StatusCode::UNAUTHORIZED {
        return Err(AuthError::Unauthorized);
    }
    if !resp.status().is_success() {
        return Err(AuthError::Other(format!("Twitch could not refresh the sign-in (HTTP {}).", resp.status().as_u16())));
    }
    let t: TokenResp = resp.json().await.map_err(net)?;
    Ok(Tokens { access: SecretString::new(t.access_token), refresh: t.refresh_token.map(SecretString::new), expires_in: t.expires_in })
}

pub async fn validate(ep: &Endpoints, token: &SecretString) -> Result<Validated, AuthError> {
    #[derive(Deserialize)]
    struct R {
        login: String,
        user_id: String,
        #[serde(default)]
        scopes: Vec<String>,
        #[serde(default)]
        expires_in: u64,
    }
    let resp = crate::http().get(format!("{}/oauth2/validate", ep.id_base)).header("Authorization", format!("OAuth {}", token.expose_secret())).send().await.map_err(net)?;
    if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
        return Err(AuthError::Unauthorized);
    }
    if !resp.status().is_success() {
        return Err(AuthError::Other(format!("Twitch could not check the sign-in (HTTP {}).", resp.status().as_u16())));
    }
    let r: R = resp.json().await.map_err(net)?;
    Ok(Validated { login: r.login, user_id: r.user_id, scopes: r.scopes, expires_in: r.expires_in })
}
