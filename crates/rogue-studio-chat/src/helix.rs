//! Twitch API calls for moderation (Twitch removed /timeout and /delete from chat in 2023).

use rogue_studio_core::secrets::SecretString;
use serde::Deserialize;

use crate::Endpoints;
use crate::auth::AuthError;

pub struct Helix<'a> {
    pub ep: &'a Endpoints,
    pub client_id: &'a str,
    pub token: &'a SecretString,
}

#[derive(Deserialize)]
struct Msg {
    #[serde(default)]
    message: String,
}

impl Helix<'_> {
    fn req(&self, m: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        crate::http().request(m, format!("{}{path}", self.ep.helix_base)).header("Client-Id", self.client_id).bearer_auth(self.token.expose_secret())
    }

    async fn check(resp: Result<reqwest::Response, reqwest::Error>, what: &str) -> Result<reqwest::Response, AuthError> {
        let resp = resp.map_err(|e| AuthError::Other(format!("Could not reach Twitch to {what}: {}", rogue_studio_core::redact::sanitize(&e.without_url().to_string()))))?;
        match resp.status().as_u16() {
            200..=299 => Ok(resp),
            401 => Err(AuthError::Unauthorized),
            403 => Err(AuthError::Other(format!("Twitch did not allow the bot to {what}. The bot account must be a moderator of the channel."))),
            s => {
                let m = resp.json::<Msg>().await.map(|m| m.message).unwrap_or_default();
                Err(AuthError::Other(format!("Twitch refused to {what} (HTTP {s}{}).", if m.is_empty() { String::new() } else { format!(": {m}") })))
            }
        }
    }

    /// The numeric id of a channel name.
    pub async fn user_id(&self, login: &str) -> Result<Option<String>, AuthError> {
        #[derive(Deserialize)]
        struct U {
            id: String,
        }
        #[derive(Deserialize)]
        struct R {
            data: Vec<U>,
        }
        let resp = Self::check(self.req(reqwest::Method::GET, "/users").query(&[("login", login)]).send().await, "look up the channel").await?;
        let r: R = resp.json().await.map_err(|e| AuthError::Other(e.to_string()))?;
        Ok(r.data.into_iter().next().map(|u| u.id))
    }

    pub async fn delete_message(&self, broadcaster: &str, moderator: &str, message_id: &str) -> Result<(), AuthError> {
        Self::check(
            self.req(reqwest::Method::DELETE, "/moderation/chat").query(&[("broadcaster_id", broadcaster), ("moderator_id", moderator), ("message_id", message_id)]).send().await,
            "delete a message",
        )
        .await
        .map(|_| ())
    }

    pub async fn timeout(&self, broadcaster: &str, moderator: &str, user_id: &str, seconds: u32, reason: &str) -> Result<(), AuthError> {
        let body = serde_json::json!({ "data": { "user_id": user_id, "duration": seconds, "reason": reason } });
        Self::check(
            self.req(reqwest::Method::POST, "/moderation/bans").query(&[("broadcaster_id", broadcaster), ("moderator_id", moderator)]).json(&body).send().await,
            "time out a user",
        )
        .await
        .map(|_| ())
    }
}
