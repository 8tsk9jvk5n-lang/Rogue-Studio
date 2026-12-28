//! Streamlabs tips and charity donations through its Socket API
//! (dev.streamlabs.com/docs/socket-api). It speaks Socket.IO 2, i.e.
//! Engine.IO 3 packets: a digit for the type, then the data.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rogue_studio_core::integrations::{Service, money};
use rogue_studio_core::overlays::ActivityKind;
use rogue_studio_core::secrets::SecretString;
use serde_json::{Value, json};

use crate::{End, Link, Seen, dial, enc, locked, next_text, number, send_text, text};

const BAD_TOKEN: &str = "Streamlabs didn't accept the token. Copy the Socket API token again.";

pub(crate) async fn session(url: String, token: Arc<SecretString>, seen: Arc<Mutex<Seen>>, link: Link) -> End {
    match run(&url, &token, &seen, &link).await {
        Err(e) => e,
        Ok(()) => End::Retry("Streamlabs closed the connection.".into()),
    }
}

async fn run(url: &str, token: &SecretString, seen: &Mutex<Seen>, link: &Link) -> Result<(), End> {
    let url = format!("{url}?token={}&EIO=3&transport=websocket", enc(token.expose_secret()));
    let mut ws = dial(&url, "Streamlabs").await.map_err(|e| End::ws(e, BAD_TOKEN))?;
    // The server says how often to ping; without an answer the connection is dead.
    let (mut every, mut patience) = (Duration::from_secs(25), Duration::from_secs(5));
    let mut ping_at = tokio::time::Instant::now() + every;
    let mut pong_by: Option<tokio::time::Instant> = None;
    let mut up = false;
    loop {
        let deadline = pong_by.unwrap_or(ping_at);
        tokio::select! {
            _ = tokio::time::sleep_until(deadline) => {
                if pong_by.is_some() {
                    return Err(End::Retry("Streamlabs stopped answering.".into()));
                }
                send_text(&mut ws, "2").await?;
                let now = tokio::time::Instant::now();
                (ping_at, pong_by) = (now + every, Some(now + patience));
            }
            m = next_text(&mut ws, "Streamlabs") => {
                let m = match m {
                    // An unknown token is accepted, then dropped without a word.
                    Err(End::Retry(_)) if !up => return Err(End::Retry("Streamlabs closed the connection before it was ready. If this keeps happening, copy the Socket API token again.".into())),
                    m => m?,
                };
                match (m.get(..1).unwrap_or(""), m.get(1..).unwrap_or("")) {
                    ("0", open) => {
                        let v: Value = serde_json::from_str(open).unwrap_or_default();
                        let ms = |k: &str, d: u64| Duration::from_millis(v[k].as_u64().unwrap_or(d).clamp(1_000, 120_000));
                        (every, patience) = (ms("pingInterval", 25_000), ms("pingTimeout", 5_000));
                        ping_at = tokio::time::Instant::now() + every;
                    }
                    ("1", _) => return Err(End::Retry("Streamlabs closed the connection.".into())),
                    ("3", _) => pong_by = None,
                    ("4", p) => match (p.get(..1).unwrap_or(""), p.get(1..).unwrap_or("")) {
                        ("0", _) => {
                            up = true;
                            link.connected("");
                        }
                        ("1", _) if up => return Err(End::Retry("Streamlabs ended the session.".into())),
                        ("1" | "4", _) => return Err(End::Fatal(BAD_TOKEN.into())),
                        ("2", body) => {
                            if let Ok(Value::Array(a)) = serde_json::from_str::<Value>(body)
                                && a.first().is_some_and(|n| n == "event")
                                && let Some(ev) = a.get(1)
                            {
                                event(ev, seen, link);
                            }
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
    }
}

fn event(ev: &Value, seen: &Mutex<Seen>, link: &Link) {
    // Follows, subs and Super Chats already come from the platforms themselves.
    let kind = match ev["type"].as_str() {
        Some("donation") => ActivityKind::Tip,
        Some("streamlabscharitydonation") => ActivityKind::CharityDonation,
        _ => return,
    };
    let list = match &ev["message"] {
        Value::Array(a) => a.clone(),
        o @ Value::Object(_) => vec![o.clone()],
        _ => return,
    };
    for d in list {
        // "Replay" in the Streamlabs dashboard sends an old event again.
        if d["repeat"] == true {
            continue;
        }
        let id = [&d["_id"], &d["id"], &d["donation_id"], &d["event_id"]].into_iter().map(text).find(|s| !s.is_empty()).unwrap_or_default();
        if !locked(seen).first(&id) {
            continue;
        }
        let currency = text(&d["currency"]);
        let value = number(&d["amount"]);
        let amount = d["formatted_amount"].as_str().or(d["formattedAmount"].as_str()).map(str::to_string).or_else(|| value.map(|v| money(v, &currency))).unwrap_or_default();
        let user = d["name"].as_str().or(d["from"].as_str()).unwrap_or("");
        let message = d["message"].as_str().unwrap_or("");
        link.activity(kind, Service::Streamlabs, user, amount.clone(), message, json!({ "amount": value, "currency": currency, "formatted": amount, "test": d["isTest"] == true }));
    }
}
