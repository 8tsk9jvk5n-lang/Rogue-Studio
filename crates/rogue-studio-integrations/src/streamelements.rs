//! StreamElements tips through Astro, its websocket gateway
//! (docs.streamelements.com/websockets).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rogue_studio_core::integrations::{Service, money};
use rogue_studio_core::overlays::ActivityKind;
use rogue_studio_core::secrets::SecretString;
use serde_json::{Value, json};

use crate::{End, Link, Seen, dial, locked, number, send_json, text};

/// The server pings every 30 s; silence for longer means the line is dead.
const SILENCE: Duration = Duration::from_secs(90);

pub(crate) async fn session(url: String, token: Arc<SecretString>, seen: Arc<Mutex<Seen>>, link: Link) -> End {
    match run(&url, &token, &seen, &link).await {
        Err(e) => e,
        Ok(()) => End::Retry("StreamElements closed the connection.".into()),
    }
}

async fn run(url: &str, token: &SecretString, seen: &Mutex<Seen>, link: &Link) -> Result<(), End> {
    let mut ws = dial(url, "StreamElements").await.map_err(|e| End::Retry(e.message))?;
    let nonce = uuid::Uuid::new_v4().to_string();
    send_json(&mut ws, &json!({ "type": "subscribe", "nonce": nonce, "data": { "topic": "channel.tips", "token": token.expose_secret(), "token_type": "jwt" } })).await?;
    // Our own pings make a dead line show up as an error or silence.
    let mut check = tokio::time::interval(Duration::from_secs(30));
    let mut last = tokio::time::Instant::now();
    loop {
        tokio::select! {
            _ = check.tick() => {
                if last.elapsed() > SILENCE {
                    return Err(End::Retry("StreamElements stopped answering.".into()));
                }
                use futures_util::SinkExt;
                ws.send(tokio_tungstenite::tungstenite::Message::Ping(Default::default())).await.map_err(|_| End::Retry("The connection to StreamElements was lost.".into()))?;
            }
            m = next_or_pong(&mut ws) => {
                last = tokio::time::Instant::now();
                let Some(m) = m? else { continue };
                match m["type"].as_str() {
                    Some("response") if m["nonce"] == nonce.as_str() || m["error"].is_string() => match m["error"].as_str() {
                        None => link.connected(""),
                        Some("err_unauthorized") => return Err(End::Fatal("StreamElements didn't accept the token. Copy the JWT token again.".into())),
                        Some("err_bad_request") => return Err(End::Fatal(format!("StreamElements refused the request: {}", crate::clip(m["data"]["message"].as_str().unwrap_or("bad request"), 200)))),
                        Some(e) => return Err(End::Retry(format!("StreamElements answered {e}."))),
                    },
                    Some("message") if m["topic"] == "channel.tips" => tip(&m["data"], seen, link),
                    // The server is restarting; subscribing again is enough.
                    Some("reconnect") => return Err(End::Retry("StreamElements asked to reconnect.".into())),
                    _ => {}
                }
            }
        }
    }
}

/// A JSON message, or `None` for a pong or ping (also a sign of life).
async fn next_or_pong(ws: &mut rogue_studio_chat::common::Ws) -> Result<Option<Value>, End> {
    use futures_util::StreamExt;
    use tokio_tungstenite::tungstenite::Message;
    match ws.next().await {
        Some(Ok(Message::Text(t))) => Ok(serde_json::from_str(t.as_str()).ok()),
        Some(Ok(Message::Close(_))) | None => Err(End::Retry("StreamElements closed the connection.".into())),
        Some(Ok(_)) => Ok(None),
        Some(Err(e)) => Err(End::Retry(format!("The connection to StreamElements was lost: {e}"))),
    }
}

fn tip(d: &Value, seen: &Mutex<Seen>, link: &Link) {
    // With tip moderation on, a tip shows once it has been allowed; a refused
    // or unfinished payment never does.
    if d["approved"].as_str().is_some_and(|a| a != "allowed") || d["status"].as_str().is_some_and(|s| s != "success") {
        return;
    }
    if !locked(seen).first(&text(&d["_id"])) {
        return;
    }
    let t = &d["donation"];
    let (value, currency) = (number(&t["amount"]), text(&t["currency"]));
    let amount = value.map(|v| money(v, &currency)).unwrap_or_default();
    link.activity(ActivityKind::Tip, Service::StreamElements, t["user"]["username"].as_str().unwrap_or(""), amount.clone(), t["message"].as_str().unwrap_or(""), json!({ "amount": value, "currency": currency, "formatted": amount }));
}

