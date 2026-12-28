//! HypeRate: heart rate over a Phoenix channel (github.com/HypeRate/DevDocs).

use std::sync::Arc;
use std::time::Duration;

use rogue_studio_core::secrets::SecretString;
use serde_json::json;

use crate::{End, Link, Update, dial, enc, next_json, plausible, send_json};

const HEARTBEAT: Duration = Duration::from_secs(10);

pub(crate) async fn session(url: String, id: String, key: Arc<SecretString>, link: Link) -> End {
    match run(&url, &id, &key, &link).await {
        Err(e) => e,
        Ok(()) => End::Retry("HypeRate closed the connection.".into()),
    }
}

async fn run(url: &str, id: &str, key: &SecretString, link: &Link) -> Result<(), End> {
    let mut ws = dial(&format!("{url}?token={}", enc(key.expose_secret())), "HypeRate").await.map_err(|e| End::ws(e, "HypeRate didn't accept the API key."))?;
    let topic = format!("hr:{id}");
    send_json(&mut ws, &json!({ "topic": topic, "event": "phx_join", "payload": {}, "ref": 0 })).await?;
    let mut beat = tokio::time::interval(HEARTBEAT);
    beat.tick().await;
    loop {
        tokio::select! {
            _ = beat.tick() => send_json(&mut ws, &json!({ "topic": "phoenix", "event": "heartbeat", "payload": {}, "ref": 0 })).await?,
            m = next_json(&mut ws, "HypeRate") => {
                let m = m?;
                if m["topic"] != topic.as_str() {
                    continue;
                }
                match m["event"].as_str() {
                    Some("phx_reply") if m["payload"]["status"] == "ok" => link.connected(id),
                    Some("phx_reply") => return Err(End::Fatal(format!("HypeRate has no ID \"{id}\", or the API key can't read it."))),
                    Some("phx_error" | "phx_close") => return Err(End::Retry("HypeRate closed the channel.".into())),
                    Some("hr_update") => {
                        if let Some(bpm) = plausible(m["payload"]["hr"].as_f64()) {
                            link.send(Update::HeartRate(bpm));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}
