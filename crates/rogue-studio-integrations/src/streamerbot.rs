//! Streamer.bot over its WebSocket server (docs.streamer.bot/api/websocket):
//! runs its actions, and hears when it runs one or broadcasts a custom event.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use rogue_studio_core::secrets::SecretString;
use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::{End, Link, Op, Request, Requests, Update, clip, dial, next_json, reply_json, send_json, text};

const WHAT: &str = "Streamer.bot";

/// Standard base64 of a SHA-256, as Streamer.bot (and OBS) use for sign-in.
fn sha256_b64(s: &str) -> String {
    let d = ring::digest::digest(&ring::digest::SHA256, s.as_bytes());
    let url = rogue_studio_chat::common::b64url(d.as_ref()).replace('-', "+").replace('_', "/");
    format!("{url}{}", "=".repeat((4 - url.len() % 4) % 4))
}

pub(crate) fn auth(password: &str, salt: &str, challenge: &str) -> String {
    sha256_b64(&format!("{}{challenge}", sha256_b64(&format!("{password}{salt}"))))
}

pub(crate) async fn session(url: String, password: Option<Arc<SecretString>>, requests: Requests, link: Link) -> End {
    match run(&url, password.as_deref(), &requests, &link).await {
        Err(e) => e,
        Ok(()) => End::Retry("Streamer.bot closed the connection.".into()),
    }
}

async fn run(url: &str, password: Option<&SecretString>, requests: &Requests, link: &Link) -> Result<(), End> {
    let mut ws = dial(url, WHAT).await.map_err(|e| End::Retry(format!("{} Is Streamer.bot open, with its WebSocket server started?", e.message)))?;
    // Current versions greet first. Old ones wait to be asked.
    let mut version = String::new();
    if let Ok(hello) = tokio::time::timeout(Duration::from_secs(3), next_json(&mut ws, WHAT)).await {
        let hello = hello?;
        version = text(&hello["info"]["version"]);
        if let (Some(salt), Some(challenge)) = (hello["authentication"]["salt"].as_str(), hello["authentication"]["challenge"].as_str())
            && let Some(p) = password
        {
            send_json(&mut ws, &json!({ "request": "Authenticate", "id": "auth", "authentication": auth(p.expose_secret(), salt, challenge) })).await?;
            if answer(&mut ws, "auth").await?["status"] != "ok" {
                return Err(End::Fatal("Streamer.bot didn't accept the password.".into()));
            }
        }
    }
    send_json(&mut ws, &json!({ "request": "Subscribe", "id": "sub", "events": { "General": ["Custom"], "Raw": ["Action"] } })).await?;
    if answer(&mut ws, "sub").await?["status"] != "ok" {
        return Err(End::Fatal(if password.is_none() { "Streamer.bot asks for a password. Enter the one from its WebSocket server settings." } else { "Streamer.bot refused the connection." }.into()));
    }
    link.connected(if version.is_empty() { String::new() } else { format!("version {version}") });
    let mut requests = requests.lock().await;
    let mut waiting: HashMap<String, (Op, oneshot::Sender<Result<Value, String>>)> = HashMap::new();
    let mut n = 0u64;
    loop {
        tokio::select! {
            r = requests.recv() => {
                let Some(Request { op, reply }) = r else { return Ok(()) };
                n += 1;
                let id = format!("r{n}");
                let body = match &op {
                    Op::Catalog => json!({ "request": "GetActions", "id": id }),
                    Op::RunAction { id: action, name, args } => {
                        let mut a = json!({ "name": name });
                        if !action.is_empty() {
                            a["id"] = json!(action);
                        }
                        json!({ "request": "DoAction", "id": id, "action": a, "args": args })
                    }
                    _ => {
                        let _ = reply.send(Err("Streamer.bot can't do that.".into()));
                        continue;
                    }
                };
                waiting.retain(|_, (_, r)| !r.is_closed());
                waiting.insert(id, (op, reply));
                send_json(&mut ws, &body).await?;
            }
            m = next_json(&mut ws, WHAT) => {
                let m = m?;
                if let Some((op, reply)) = m["id"].as_str().and_then(|id| waiting.remove(id)) {
                    let _ = reply.send(result(&op, &m));
                } else if m["event"].is_object() {
                    event(&m, link);
                }
            }
        }
    }
}

/// The answer to one request, past events that arrive in between.
async fn answer(ws: &mut rogue_studio_chat::common::Ws, id: &str) -> Result<Value, End> {
    for _ in 0..200 {
        let v = reply_json(ws, WHAT).await?;
        if v["id"] == id {
            return Ok(v);
        }
    }
    Err(End::Retry("Streamer.bot didn't answer.".into()))
}

fn result(op: &Op, m: &Value) -> Result<Value, String> {
    if m["status"] != "ok" {
        let why = m["error"].as_str().map(|e| clip(e, 200)).unwrap_or_else(|| "it refused the request".into());
        return Err(format!("Streamer.bot: {why}."));
    }
    Ok(match op {
        Op::Catalog => {
            let actions: Vec<Value> = m["actions"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|a| json!({ "id": a["id"], "name": a["name"], "group": a["group"], "enabled": a["enabled"] }))
                .collect();
            json!({ "actions": actions })
        }
        _ => Value::Null,
    })
}

fn event(m: &Value, link: &Link) {
    let d = &m["data"];
    match (m["event"]["source"].as_str(), m["event"]["type"].as_str()) {
        (Some("Raw"), Some("Action")) => {
            let name = text(&d["name"]);
            if !name.is_empty() {
                link.send(Update::StreamerBot { custom: false, name, data: d.clone() });
            }
        }
        (Some("General"), Some("Custom")) => {
            // CPH.WebsocketBroadcastString sends text, which may itself be JSON.
            let d = match d {
                Value::String(s) => serde_json::from_str::<Value>(s).ok().filter(Value::is_object).unwrap_or_else(|| json!({ "event": s, "text": s })),
                o => o.clone(),
            };
            let name = ["event", "name", "type"].iter().map(|k| text(&d[*k])).find(|s| !s.is_empty()).unwrap_or_default();
            link.send(Update::StreamerBot { custom: true, name: clip(&name, 200), data: d });
        }
        _ => {}
    }
}
