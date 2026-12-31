//! Title and category, against stand-ins that answer like the platforms do.

use std::sync::{Arc, Mutex};

use rogue_studio_chat::auth::AuthError;
use rogue_studio_chat::stream_info::*;
use rogue_studio_chat::{Endpoints, kick, youtube};
use rogue_studio_core::secrets::SecretString;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

type Log = Arc<Mutex<Vec<(String, Value)>>>;

/// Answers "METHOD path" with a status and a body, and remembers what came in.
async fn server(route: impl Fn(&str) -> (u16, Value) + Send + Sync + 'static) -> (String, Log) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let log: Log = Arc::default();
    let seen = log.clone();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            let (head, body) = loop {
                let n = s.read(&mut tmp).await.unwrap();
                buf.extend_from_slice(&tmp[..n]);
                let all = String::from_utf8_lossy(&buf).to_string();
                let Some((head, body)) = all.split_once("\r\n\r\n") else { continue };
                let len = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok())).unwrap_or(0);
                if body.len() >= len {
                    break (head.to_string(), body.to_string());
                }
            };
            let line = head.lines().next().unwrap().trim_end_matches(" HTTP/1.1").to_string();
            let (status, answer) = if head.contains("Bearer tok") { route(&line) } else { (401, json!({})) };
            seen.lock().unwrap().push((line, serde_json::from_str(&body).unwrap_or(Value::Null)));
            let answer = if status == 204 { String::new() } else { answer.to_string() };
            let _ = s.write_all(format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()).as_bytes()).await;
        }
    });
    (base, log)
}

fn title(t: &str) -> Change {
    Change { title: Some(t.into()), category_id: None }
}

#[tokio::test(flavor = "multi_thread")]
async fn twitch_title_and_category() {
    let (base, log) = server(|r| match r {
        "GET /channels?broadcaster_id=7" => (200, json!({ "data": [{ "title": "Old", "game_id": "33", "game_name": "Fortnite" }] })),
        "GET /search/categories?query=just+chat&first=20" => (200, json!({ "data": [{ "id": "509658", "name": "Just Chatting", "box_art_url": "x" }] })),
        "PATCH /channels?broadcaster_id=7" => (204, Value::Null),
        "PATCH /channels?broadcaster_id=8" => (400, json!({ "message": "The title contains a word that isn't allowed" })),
        _ => (404, json!({})),
    })
    .await;
    let ep = Endpoints { helix_base: base, ..Endpoints::default() };
    let tok = SecretString::new("tok");
    let t = Twitch { ep: &ep, client_id: "cid", token: &tok, broadcaster_id: "7" };
    let fortnite = Category { id: "33".into(), name: "Fortnite".into() };
    assert_eq!(t.get().await.unwrap(), StreamInfo { title: "Old".into(), category: Some(fortnite) });
    assert_eq!(t.search("just chat").await.unwrap(), [Category { id: "509658".into(), name: "Just Chatting".into() }]);
    t.set(&Change { title: Some("New".into()), category_id: Some("509658".into()) }).await.unwrap();
    t.set(&title("Only the title")).await.unwrap();
    let sent: Vec<Value> = log.lock().unwrap().iter().filter(|r| r.0.starts_with("PATCH")).map(|r| r.1.clone()).collect();
    assert_eq!(sent, [json!({ "title": "New", "game_id": "509658" }), json!({ "title": "Only the title" })]);
    let no = Twitch { broadcaster_id: "8", ..t }.set(&title("x")).await.unwrap_err().to_string();
    assert!(no.contains("isn't allowed"), "{no}");
    let old = SecretString::new("old");
    assert!(matches!(Twitch { ep: &ep, client_id: "cid", token: &old, broadcaster_id: "7" }.get().await, Err(AuthError::Unauthorized)));
}

#[tokio::test(flavor = "multi_thread")]
async fn youtube_changes_the_title_and_keeps_the_rest() {
    let (base, log) = server(|r| match r {
        "GET /liveBroadcasts?part=snippet&broadcastStatus=active&broadcastType=all" => (200, json!({ "items": [] })),
        "GET /liveBroadcasts?part=snippet&broadcastStatus=upcoming&broadcastType=all" => (200, json!({ "items": [
            { "id": "later", "snippet": { "title": "Next week", "scheduledStartTime": "2027-01-09T19:00:00Z" } },
            { "id": "soon", "snippet": { "title": "Tonight", "scheduledStartTime": "2027-01-01T19:00:00Z" } },
        ] })),
        "GET /videos?part=snippet&id=soon" => (200, json!({ "items": [{ "id": "soon", "snippet": { "title": "Tonight", "description": "Hello", "tags": ["a", "b"], "categoryId": "20", "channelId": "c", "defaultLanguage": null } }] })),
        "PUT /videos?part=snippet" => (200, json!({})),
        _ => (404, json!({})),
    })
    .await;
    let ep = youtube::Endpoints { oauth: String::new(), api: base };
    let tok = SecretString::new("tok");
    let y = Youtube { ep: &ep, token: &tok };
    assert_eq!(y.get().await.unwrap().title, "Tonight");
    y.set(&title("New")).await.unwrap();
    let sent = log.lock().unwrap().last().unwrap().1.clone();
    assert_eq!(sent, json!({ "id": "soon", "snippet": { "title": "New", "description": "Hello", "tags": ["a", "b"], "categoryId": "20" } }));
}

#[tokio::test(flavor = "multi_thread")]
async fn youtube_without_a_stream_says_what_to_do() {
    let (base, _) = server(|_| (200, json!({ "items": [] }))).await;
    let ep = youtube::Endpoints { oauth: String::new(), api: base };
    let tok = SecretString::new("tok");
    let e = Youtube { ep: &ep, token: &tok }.set(&title("x")).await.unwrap_err().to_string();
    assert!(e.contains("Go live"), "{e}");
}

#[tokio::test(flavor = "multi_thread")]
async fn kick_title_and_category() {
    let (base, log) = server(|r| match r {
        "GET /channels" => (200, json!({ "data": [{ "slug": "me", "stream_title": "Old", "category": { "id": 0, "name": "" } }] })),
        "GET /categories?q=rust" => (200, json!({ "data": [{ "id": 12, "name": "Rust", "thumbnail": "x" }] })),
        "PATCH /channels" => (204, Value::Null),
        _ => (404, json!({})),
    })
    .await;
    let ep = kick::Endpoints { api: base, ..kick::Endpoints::default() };
    let tok = SecretString::new("tok");
    let k = Kick { ep: &ep, token: &tok };
    assert_eq!(k.get().await.unwrap(), StreamInfo { title: "Old".into(), category: None });
    assert_eq!(k.search("rust").await.unwrap(), [Category { id: "12".into(), name: "Rust".into() }]);
    k.set(&Change { title: Some("New".into()), category_id: Some("12".into()) }).await.unwrap();
    assert_eq!(log.lock().unwrap().last().unwrap().1, json!({ "stream_title": "New", "category_id": 12 }));
}
