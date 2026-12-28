//! Platform events and viewer counts (Milestone 6) against local stand-ins:
//! Twitch EventSub, YouTube Super Chats and memberships, and viewer counts
//! from Twitch, YouTube, Kick and Facebook.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rogue_studio_chat::common::Tokens;
use rogue_studio_chat::eventsub::{self, EventSubConfig};
use rogue_studio_chat::twitch::ChatEvent;
use rogue_studio_chat::{Endpoints, facebook, kick, youtube};
use rogue_studio_core::overlays::{Activity, ActivityKind};
use rogue_studio_core::secrets::SecretString;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

#[derive(Clone, Debug)]
struct Req {
    method: String,
    path: String,
    headers: String,
    body: String,
}

enum Resp {
    Json(u16, String),
    /// Server-sent events: lines written, then the connection stays open.
    Sse(Vec<String>),
}

async fn server(route: impl Fn(&Req) -> Resp + Send + Sync + 'static) -> (u16, Arc<Mutex<Vec<Req>>>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let log = Arc::new(Mutex::new(Vec::new()));
    let (route, log2) = (Arc::new(route), log.clone());
    tokio::spawn(async move {
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            let (route, log) = (route.clone(), log2.clone());
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 8192];
                let head_end = loop {
                    let n = s.read(&mut tmp).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break p + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
                let len = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap())).unwrap_or(0);
                while buf.len() < head_end + len {
                    let n = s.read(&mut tmp).await.unwrap();
                    buf.extend_from_slice(&tmp[..n]);
                }
                let mut it = head.lines().next().unwrap().split(' ');
                let req = Req { method: it.next().unwrap().into(), path: it.next().unwrap().into(), headers: head.clone(), body: String::from_utf8_lossy(&buf[head_end..head_end + len]).into() };
                let resp = route(&req);
                log.lock().unwrap().push(req);
                match resp {
                    Resp::Json(status, body) => {
                        let _ = s.write_all(format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
                    }
                    Resp::Sse(lines) => {
                        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").await;
                        for l in lines {
                            let _ = s.write_all(format!("{l}\n").as_bytes()).await;
                            tokio::time::sleep(Duration::from_millis(50)).await;
                        }
                        tokio::time::sleep(Duration::from_secs(30)).await;
                    }
                }
            });
        }
    });
    (port, log)
}


async fn next(rx: &mut mpsc::UnboundedReceiver<ChatEvent>) -> ChatEvent {
    tokio::time::timeout(Duration::from_secs(10), rx.recv()).await.expect("event in time").expect("open")
}

async fn activity(rx: &mut mpsc::UnboundedReceiver<ChatEvent>) -> Activity {
    loop {
        match next(rx).await {
            ChatEvent::Activity(a) => return a,
            ChatEvent::Error(e) => panic!("error: {e}"),
            _ => {}
        }
    }
}

async fn viewers(rx: &mut mpsc::UnboundedReceiver<ChatEvent>) -> Option<u64> {
    loop {
        if let ChatEvent::Viewers(n) = next(rx).await {
            return n;
        }
    }
}

async fn notice(rx: &mut mpsc::UnboundedReceiver<ChatEvent>) -> String {
    loop {
        match next(rx).await {
            ChatEvent::Notice(n) => return n,
            ChatEvent::Error(e) => panic!("error: {e}"),
            _ => {}
        }
    }
}

fn twitch_ep(http: u16, ws: u16) -> Endpoints {
    Endpoints {
        irc_host: "127.0.0.1".into(),
        irc_port: 1,
        irc_tls: false,
        id_base: format!("http://127.0.0.1:{http}"),
        helix_base: format!("http://127.0.0.1:{http}/helix"),
        eventsub_ws: format!("ws://127.0.0.1:{ws}/ws"),
    }
}

fn notification(kind: &str, event: &str) -> Message {
    Message::Text(format!(r#"{{"metadata":{{"message_type":"notification","subscription_type":"{kind}"}},"payload":{{"subscription":{{"type":"{kind}"}},"event":{event}}}}}"#).into())
}

fn welcome(id: &str) -> Message {
    Message::Text(format!(r#"{{"metadata":{{"message_type":"session_welcome"}},"payload":{{"session":{{"id":"{id}","keepalive_timeout_seconds":10}}}}}}"#).into())
}

#[tokio::test(flavor = "multi_thread")]
async fn twitch_eventsub_alerts_and_viewers() {
    let (http, log) = server(|r| {
        let path = r.path.split('?').next().unwrap();
        match (r.method.as_str(), path) {
            _ if !r.headers.contains("Bearer tok") || !r.headers.to_lowercase().contains("client-id: cid") => Resp::Json(401, "{}".into()),
            ("POST", "/helix/eventsub/subscriptions") => Resp::Json(202, r#"{"data":[{"status":"enabled"}]}"#.into()),
            ("GET", "/helix/streams") => Resp::Json(200, r#"{"data":[{"viewer_count":1234}]}"#.into()),
            _ => Resp::Json(404, "{}".into()),
        }
    })
    .await;
    let ws1 = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ws2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (p1, p2) = (ws1.local_addr().unwrap().port(), ws2.local_addr().unwrap().port());
    let all_scopes: Vec<String> = ["moderator:read:followers", "channel:read:subscriptions", "bits:read"].iter().map(|s| s.to_string()).collect();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let handle = eventsub::spawn(
        &tokio::runtime::Handle::current(),
        EventSubConfig {
            ep: twitch_ep(http, p1),
            client_id: "cid".into(),
            access: SecretString::new("tok"),
            refresh: None,
            scopes: all_scopes,
            broadcaster_id: "99".into(),
            user_id: "99".into(),
            viewer_poll: Duration::from_millis(300),
        },
        tx,
    );
    assert_eq!(viewers(&mut rx).await, Some(1234), "viewer count from Helix");

    let (s, _) = ws1.accept().await.unwrap();
    let mut ws = tokio_tungstenite::accept_async(s).await.unwrap();
    ws.send(welcome("sess1")).await.unwrap();
    // All six subscriptions, on this session, with the right conditions.
    let t0 = std::time::Instant::now();
    while log.lock().unwrap().iter().filter(|r| r.path.contains("eventsub")).count() < 6 {
        assert!(t0.elapsed() < Duration::from_secs(5), "subscriptions created");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let subs: Vec<String> = log.lock().unwrap().iter().filter(|r| r.path.contains("eventsub")).map(|r| r.body.clone()).collect();
    assert!(subs.iter().all(|b| b.contains(r#""session_id":"sess1""#) && b.contains(r#""method":"websocket""#)));
    assert!(subs.iter().any(|b| b.contains(r#""type":"channel.follow""#) && b.contains(r#""moderator_user_id":"99""#) && b.contains(r#""version":"2""#)));
    assert!(subs.iter().any(|b| b.contains(r#""type":"channel.raid""#) && b.contains(r#""to_broadcaster_user_id":"99""#)));

    ws.send(notification("channel.follow", r#"{"user_name":"Ana"}"#)).await.unwrap();
    let a = activity(&mut rx).await;
    assert_eq!((a.kind, a.user.as_str(), a.platform.as_str()), (ActivityKind::Follow, "Ana", "twitch"));
    ws.send(notification("channel.subscribe", r#"{"user_name":"Gifted","is_gift":true,"tier":"1000"}"#)).await.unwrap();
    ws.send(notification("channel.cheer", r#"{"user_name":"Bo","is_anonymous":false,"bits":500,"message":"Cheer500 nice"}"#)).await.unwrap();
    let c = activity(&mut rx).await;
    assert_eq!((c.kind, c.amount.as_str(), c.message.as_str()), (ActivityKind::Cheer, "500 bits", "Cheer500 nice"), "gifted sub's own notice skipped");

    // Twitch moves the session: the new socket keeps the subscriptions.
    ws.send(Message::Text(format!(r#"{{"metadata":{{"message_type":"session_reconnect"}},"payload":{{"session":{{"id":"sess1","reconnect_url":"ws://127.0.0.1:{p2}/ws"}}}}}}"#).into())).await.unwrap();
    let (s2, _) = ws2.accept().await.unwrap();
    let mut wsb = tokio_tungstenite::accept_async(s2).await.unwrap();
    wsb.send(welcome("sess1")).await.unwrap();
    wsb.send(notification("channel.raid", r#"{"from_broadcaster_user_name":"BigStreamer","viewers":420}"#)).await.unwrap();
    let r = activity(&mut rx).await;
    assert_eq!((r.kind, r.user.as_str(), r.amount.as_str()), (ActivityKind::Raid, "BigStreamer", "420 viewers"));
    assert_eq!(log.lock().unwrap().iter().filter(|r| r.path.contains("eventsub")).count(), 6, "no duplicate subscriptions after the move");
    drop(handle);
}

#[tokio::test(flavor = "multi_thread")]
async fn twitch_eventsub_explains_what_a_sign_in_cannot_receive() {
    let (http, log) = server(|r| match r.path.split('?').next().unwrap() {
        "/helix/eventsub/subscriptions" if r.body.contains("channel.follow") => Resp::Json(403, r#"{"message":"subscription missing proper authorization"}"#.into()),
        "/helix/eventsub/subscriptions" => Resp::Json(202, "{}".into()),
        _ => Resp::Json(200, r#"{"data":[]}"#.into()),
    })
    .await;
    let wsl = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = wsl.local_addr().unwrap().port();
    let (tx, mut rx) = mpsc::unbounded_channel();
    // A moderator bot (not the channel owner) with an old sign-in (no new scopes).
    let _h = eventsub::spawn(
        &tokio::runtime::Handle::current(),
        EventSubConfig {
            ep: twitch_ep(http, port),
            client_id: "cid".into(),
            access: SecretString::new("tok"),
            refresh: None,
            scopes: vec!["moderator:read:followers".into()],
            broadcaster_id: "99".into(),
            user_id: "7".into(),
            viewer_poll: Duration::from_secs(3600),
        },
        tx,
    );
    assert_eq!(viewers(&mut rx).await, None, "offline channel: no viewer count");
    let (s, _) = wsl.accept().await.unwrap();
    let mut ws = tokio_tungstenite::accept_async(s).await.unwrap();
    ws.send(welcome("s")).await.unwrap();
    let n = notice(&mut rx).await;
    assert!(n.contains("subscriptions") && n.contains("channel owner"), "{n}");
    assert!(n.contains("refused follows"), "{n}");
    let bodies: Vec<String> = log.lock().unwrap().iter().filter(|r| r.path.contains("eventsub")).map(|r| r.body.clone()).collect();
    assert_eq!(bodies.len(), 2, "only follow and raid were tried: {bodies:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn youtube_super_chats_memberships_and_viewers() {
    let polls = Arc::new(Mutex::new(0u32));
    let p2 = polls.clone();
    let (port, _log) = server(move |r| match (r.method.as_str(), r.path.split('?').next().unwrap()) {
        ("GET", "/channels") => Resp::Json(200, r#"{"items":[{"id":"UCme","snippet":{"title":"Rogue"}}]}"#.into()),
        ("GET", "/liveBroadcasts") => Resp::Json(200, r#"{"items":[{"id":"vid1","snippet":{"liveChatId":"chat1"}}]}"#.into()),
        ("GET", "/videos") if r.path.contains("id=vid1") => Resp::Json(200, r#"{"items":[{"liveStreamingDetails":{"concurrentViewers":"321"}}]}"#.into()),
        ("GET", "/liveChat/messages") => {
            let mut n = p2.lock().unwrap();
            *n += 1;
            Resp::Json(200, if *n == 2 {
                r#"{"pollingIntervalMillis":100,"items":[
                    {"id":"s1","snippet":{"type":"superChatEvent","superChatDetails":{"amountDisplayString":"€5.00","userComment":"love it"}},"authorDetails":{"channelId":"UCa","displayName":"Ana"}},
                    {"id":"s2","snippet":{"type":"newSponsorEvent","newSponsorDetails":{"memberLevelName":"Gold"}},"authorDetails":{"channelId":"UCb","displayName":"Bo"}},
                    {"id":"s3","snippet":{"type":"membershipGiftingEvent","membershipGiftingDetails":{"giftMembershipsCount":5}},"authorDetails":{"channelId":"UCc","displayName":"Cy"}},
                    {"id":"s4","snippet":{"type":"memberMilestoneChatEvent","memberMilestoneChatDetails":{"memberMonth":12,"userComment":"a year!"}},"authorDetails":{"channelId":"UCd","displayName":"Di"}}]}"#
            } else {
                r#"{"pollingIntervalMillis":100,"items":[]}"#
            }.into())
        }
        _ => Resp::Json(404, "{}".into()),
    })
    .await;
    let ep = youtube::Endpoints { oauth: format!("http://127.0.0.1:{port}"), api: format!("http://127.0.0.1:{port}") };
    let (tx, mut rx) = mpsc::unbounded_channel();
    let _h = youtube::spawn(
        &tokio::runtime::Handle::current(),
        youtube::YoutubeConfig { ep, creds: youtube::Creds { client_id: "c".into(), client_secret: SecretString::new("s") }, tokens: Tokens { access: SecretString::new("good"), refresh: None }, min_poll_ms: 100 },
        tx,
    );
    let mut got = Vec::new();
    let mut seen_viewers = None;
    while got.len() < 4 || seen_viewers.is_none() {
        match next(&mut rx).await {
            ChatEvent::Activity(a) => got.push(a),
            ChatEvent::Viewers(n) => seen_viewers = Some(n),
            ChatEvent::Error(e) => panic!("{e}"),
            _ => {}
        }
    }
    assert_eq!(seen_viewers, Some(Some(321)));
    let summary: Vec<(ActivityKind, &str, &str, &str)> = got.iter().map(|a| (a.kind, a.user.as_str(), a.amount.as_str(), a.message.as_str())).collect();
    assert_eq!(
        summary,
        vec![
            (ActivityKind::SuperChat, "Ana", "€5.00", "love it"),
            (ActivityKind::Membership, "Bo", "(Gold)", ""),
            (ActivityKind::GiftSubs, "Cy", "5 memberships", ""),
            (ActivityKind::Membership, "Di", "for 12 months", "a year!"),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn kick_and_facebook_viewer_counts() {
    // Kick: official API with sign-in, chat from the feed.
    let (api, kick_log) = server(|r| match r.path.as_str() {
        "/channels?broadcaster_user_id=55" => Resp::Json(200, r#"{"data":[{"broadcaster_user_id":55,"stream":{"is_live":true,"viewer_count":77}}]}"#.into()),
        _ => Resp::Json(404, "{}".into()),
    })
    .await;
    let feed = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let fport = feed.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (s, _) = feed.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(s).await.unwrap();
        ws.send(Message::Text(r#"{"event":"pusher:connection_established","data":"{\"socket_id\":\"1.2\",\"activity_timeout\":120}"}"#.into())).await.unwrap();
        while let Some(Ok(_)) = ws.next().await {}
    });
    let (tx, mut rx) = mpsc::unbounded_channel();
    let _k = kick::spawn(
        &tokio::runtime::Handle::current(),
        kick::KickConfig {
            ep: kick::Endpoints { id: String::new(), api: format!("http://127.0.0.1:{api}"), web: String::new(), pusher: format!("ws://127.0.0.1:{fport}/app") },
            chatroom_id: 668,
            auth: Some(kick::KickAuth {
                creds: kick::Creds { client_id: "c".into(), client_secret: None },
                tokens: Tokens { access: SecretString::new("k"), refresh: None },
                broadcaster_user_id: 55,
                own_user_id: 55,
            }),
        },
        tx,
    );
    assert_eq!(viewers(&mut rx).await, Some(77));
    assert!(kick_log.lock().unwrap().iter().any(|r| r.headers.contains("Bearer k")));

    // Facebook: live_views of the current live video.
    let (graph, _) = server(|r| match r.path.split('?').next().unwrap() {
        "/page9/live_videos" => Resp::Json(200, r#"{"data":[{"id":"live1","video":{"id":"v1"}}]}"#.into()),
        "/live1" if r.path.contains("fields=live_views") => Resp::Json(200, r#"{"live_views":12,"id":"live1"}"#.into()),
        "/live1/live_comments" => Resp::Sse(vec![]),
        _ => Resp::Json(404, "{}".into()),
    })
    .await;
    let (tx, mut rx) = mpsc::unbounded_channel();
    let _f = facebook::spawn(
        &tokio::runtime::Handle::current(),
        facebook::FacebookConfig {
            ep: facebook::Endpoints { graph: format!("http://127.0.0.1:{graph}"), streaming: format!("http://127.0.0.1:{graph}") },
            page_id: "page9".into(),
            page_token: SecretString::new("pt"),
        },
        tx,
    );
    assert_eq!(viewers(&mut rx).await, Some(12));
}
