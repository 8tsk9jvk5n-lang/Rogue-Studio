//! Posts to a Discord channel through a webhook.

use rogue_studio_chat::common::net_err;
use rogue_studio_core::secrets::SecretString;
use serde_json::{Value, json};

/// `mentions`: @everyone, @here and roles notify people. Without it they are
/// only text, so a viewer's name or message can never ping a server.
pub async fn post(webhook: &SecretString, text: &str, mentions: bool) -> Result<(), String> {
    let allowed: &[&str] = if mentions { &["everyone", "roles", "users"] } else { &[] };
    let r = rogue_studio_chat::http().post(webhook.expose_secret()).json(&json!({ "content": text, "allowed_mentions": { "parse": allowed } })).send().await.map_err(net_err)?;
    let status = r.status().as_u16();
    if r.status().is_success() {
        return Ok(());
    }
    let v: Value = r.json().await.unwrap_or_default();
    Err(match status {
        401 | 403 | 404 => "Discord doesn't know this webhook any more. Create a new one and paste its address.".into(),
        429 => format!("Discord is limiting messages; try again in {} s.", v["retry_after"].as_f64().unwrap_or(1.0).ceil()),
        _ => format!("Discord refused the message (HTTP {status})."),
    })
}
