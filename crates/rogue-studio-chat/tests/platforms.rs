//! YouTube, Kick and Facebook connectors against local stand-ins for their APIs.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rogue_studio_chat::common::{Outbound, Tokens};
use rogue_studio_chat::twitch::{ChatEvent, ChatState};
use rogue_studio_chat::{facebook, kick, youtube};
use rogue_studio_core::bot::{ChatMessage, Role};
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
async fn state(rx: &mut mpsc::UnboundedReceiver<ChatEvent>) -> ChatState {
    loop {
        if let ChatEvent::State(s) = next(rx).await {
            return s;
        }
    }
}
async fn message(rx: &mut mpsc::UnboundedReceiver<ChatEvent>) -> ChatMessage {
    loop {
        match next(rx).await {
            ChatEvent::Message(m) => return m,
            ChatEvent::Error(e) => panic!("unexpected error: {e}"),
            _ => {}
        }
    }
}
async fn until(log: &Arc<Mutex<Vec<Req>>>, pred: impl Fn(&Req) -> bool) -> Req {
    for _ in 0..100 {
        if let Some(r) = log.lock().unwrap().iter().find(|r| pred(r)).cloned() {
            return r;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("request not seen");
}

#[tokio::test(flavor = "multi_thread")]
async fn youtube_chat_end_to_end() {
    let polls = Arc::new(Mutex::new(0u32));
    let p2 = polls.clone();
    let (port, log) = server(move |r| {
        let auth_ok = r.headers.contains("Bearer good");
        let path = r.path.split('?').next().unwrap();
        if r.path.starts_with("/token") {
            return if r.body.contains("refresh_token=r1") && r.body.contains("client_secret=sec") { Resp::Json(200, r#"{"access_token":"good","expires_in":3599}"#.into()) } else { Resp::Json(400, r#"{"error":"invalid_grant"}"#.into()) };
        }
        if !auth_ok {
            return Resp::Json(401, r#"{"error":{"code":401,"message":"Invalid Credentials","errors":[{"reason":"authError"}]}}"#.into());
        }
        match (r.method.as_str(), path) {
            ("GET", "/channels") => Resp::Json(200, r#"{"items":[{"id":"UCme","snippet":{"title":"Rogue"}}]}"#.into()),
            ("GET", "/liveBroadcasts") => Resp::Json(200, r#"{"items":[{"id":"b1","snippet":{"liveChatId":"chat1"}}]}"#.into()),
            ("GET", "/liveChat/messages") => {
                let mut n = p2.lock().unwrap();
                *n += 1;
                Resp::Json(200, match *n {
                    1 => r#"{"nextPageToken":"p1","pollingIntervalMillis":100,"items":[{"id":"old","snippet":{"type":"textMessageEvent","textMessageDetails":{"messageText":"!old"}},"authorDetails":{"channelId":"UCa","displayName":"Old"}}]}"#.into(),
                    2 => r#"{"nextPageToken":"p2","pollingIntervalMillis":100,"items":[
                        {"id":"m1","snippet":{"type":"textMessageEvent","textMessageDetails":{"messageText":"!hello"}},"authorDetails":{"channelId":"UCana","displayName":"@Ana","isChatModerator":true}},
                        {"id":"m2","snippet":{"type":"superChatEvent","superChatDetails":{"userComment":"great stream"}},"authorDetails":{"channelId":"UCbo","displayName":"Bo","isChatSponsor":true}},
                        {"id":"m3","snippet":{"type":"tombstone"},"authorDetails":{"channelId":"UCx","displayName":"X"}}]}"#.into(),
                    3 => r#"{"nextPageToken":"p3","pollingIntervalMillis":100,"items":[
                        {"id":"m4","snippet":{"type":"textMessageEvent","textMessageDetails":{"messageText":"Hi Ana"}},"authorDetails":{"channelId":"UCme","displayName":"Rogue","isChatOwner":true}},
                        {"id":"m5","snippet":{"type":"textMessageEvent","textMessageDetails":{"messageText":"typed by me"}},"authorDetails":{"channelId":"UCme","displayName":"Rogue","isChatOwner":true}}]}"#.into(),
                    _ => r#"{"nextPageToken":"p4","pollingIntervalMillis":100,"items":[]}"#.into(),
                })
            }
            ("POST", "/liveChat/messages") => Resp::Json(200, "{}".into()),
            ("DELETE", "/liveChat/messages") => Resp::Json(204, String::new()),
            ("POST", "/liveChat/bans") => Resp::Json(200, "{}".into()),
            _ => Resp::Json(404, "{}".into()),
        }
    })
    .await;
    let ep = youtube::Endpoints { oauth: format!("http://127.0.0.1:{port}"), api: format!("http://127.0.0.1:{port}") };
    let (tx, mut rx) = mpsc::unbounded_channel();
    // The saved access token is stale: the connector must refresh it.
    let h = youtube::spawn(
        &tokio::runtime::Handle::current(),
        youtube::YoutubeConfig { ep, creds: youtube::Creds { client_id: "cid".into(), client_secret: SecretString::new("sec") }, tokens: Tokens { access: SecretString::new("stale"), refresh: Some(SecretString::new("r1")) }, min_poll_ms: 100 },
        tx,
    );
    assert!(matches!(state(&mut rx).await, ChatState::Connecting));
    let mut refreshed = false;
    loop {
        match next(&mut rx).await {
            ChatEvent::Tokens { access, .. } => {
                assert_eq!(access.expose_secret(), "good");
                refreshed = true;
            }
            ChatEvent::State(ChatState::Joined { read_only: false }) => break,
            ChatEvent::State(s) => panic!("{s:?}"),
            _ => {}
        }
    }
    assert!(refreshed, "stale token refreshed and handed back for storage");
    let a = message(&mut rx).await;
    assert_eq!((a.platform.as_str(), a.id.as_str(), a.user_id.as_str(), a.login.as_str(), a.role, a.text.as_str()), ("youtube", "m1", "UCana", "ana", Role::Moderator, "!hello"), "history page skipped");
    let b = message(&mut rx).await;
    assert_eq!((b.role, b.text.as_str()), (Role::Subscriber, "great stream"));
    h.send(Outbound::Say { text: "Hi Ana".into(), reply_to: None }).unwrap();
    let post = until(&log, |r| r.method == "POST" && r.path.starts_with("/liveChat/messages")).await;
    assert!(post.body.contains(r#""liveChatId":"chat1""#) && post.body.contains(r#""messageText":"Hi Ana""#));
    let c = message(&mut rx).await;
    assert_eq!((c.text.as_str(), c.role), ("typed by me", Role::Broadcaster), "the bot's own echo is skipped, the owner's typing is not");
    h.send(Outbound::Delete { message_id: "m1".into() }).unwrap();
    assert!(until(&log, |r| r.method == "DELETE").await.path.contains("id=m1"));
    h.send(Outbound::Timeout { user_id: "UCbo".into(), seconds: 300, reason: "x".into() }).unwrap();
    let ban = until(&log, |r| r.path.starts_with("/liveChat/bans")).await;
    assert!(ban.body.contains(r#""banDurationSeconds":300"#) && ban.body.contains(r#""channelId":"UCbo""#) && ban.body.contains(r#""type":"temporary""#));
    h.stop();
    loop {
        if let ChatState::Stopped { error: None } = state(&mut rx).await {
            break;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn youtube_device_sign_in() {
    let n = Arc::new(Mutex::new(0));
    let n2 = n.clone();
    let (port, log) = server(move |r| match r.path.as_str() {
        "/device/code" => Resp::Json(200, r#"{"device_code":"d1","user_code":"GQVQ-JKEC","verification_url":"https://www.google.com/device","expires_in":1800,"interval":5}"#.into()),
        "/token" => {
            let mut c = n2.lock().unwrap();
            *c += 1;
            if *c == 1 { Resp::Json(428, r#"{"error":"authorization_pending"}"#.into()) } else { Resp::Json(200, r#"{"access_token":"a","refresh_token":"r","expires_in":3599}"#.into()) }
        }
        _ => Resp::Json(404, "{}".into()),
    })
    .await;
    let ep = youtube::Endpoints { oauth: format!("http://127.0.0.1:{port}"), api: String::new() };
    let d = youtube::start_device(&ep, "cid").await.unwrap();
    assert_eq!((d.user_code.as_str(), d.verification_url.as_str()), ("GQVQ-JKEC", "https://www.google.com/device"));
    assert!(log.lock().unwrap()[0].body.contains("youtube"));
    let creds = youtube::Creds { client_id: "cid".into(), client_secret: SecretString::new("sec") };
    assert!(matches!(youtube::poll_device(&ep, &creds, "d1").await.unwrap(), youtube::Poll::Pending));
    let youtube::Poll::Done(t) = youtube::poll_device(&ep, &creds, "d1").await.unwrap() else { panic!() };
    assert_eq!((t.access.expose_secret(), t.refresh.unwrap().expose_secret()), ("a", "r"));
    assert!(log.lock().unwrap()[2].body.contains("client_secret=sec"));
}

#[tokio::test(flavor = "multi_thread")]
async fn kick_chat_feed_and_official_api() {
    // Pusher stand-in.
    let ws_l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ws_port = ws_l.local_addr().unwrap().port();
    let (sub_tx, mut sub_rx) = mpsc::unbounded_channel::<String>();
    let posted = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let posted_ws = posted.clone();
    tokio::spawn(async move {
        let (s, _) = ws_l.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(s).await.unwrap();
        ws.send(Message::Text(r#"{"event":"pusher:connection_established","data":"{\"socket_id\":\"1.2\",\"activity_timeout\":120}"}"#.into())).await.unwrap();
        let Some(Ok(Message::Text(sub))) = ws.next().await else { panic!() };
        sub_tx.send(sub.to_string()).unwrap();
        ws.send(Message::Text(r#"{"event":"pusher_internal:subscription_succeeded","data":"{}","channel":"chatrooms.668.v2"}"#.into())).await.unwrap();
        let chat = |id: &str, uid: u64, name: &str, badges: &str, text: &str| {
            let inner = format!(r##"{{"id":"{id}","chatroom_id":668,"content":"{text}","type":"message","sender":{{"id":{uid},"username":"{name}","slug":"{}","identity":{{"color":"#fff","badges":[{badges}]}}}}}}"##, name.to_lowercase());
            serde_json::json!({ "event": "App\\Events\\ChatMessageEvent", "data": inner, "channel": "chatrooms.668.v2" }).to_string()
        };
        ws.send(Message::Text(r#"{"event":"pusher:ping","data":{}}"#.into())).await.unwrap();
        ws.send(Message::Text(chat("k1", 42, "Ana", r#"{"type":"moderator","text":"Moderator"}"#, "!hello").into())).await.unwrap();
        ws.send(Message::Text(chat("k2", 7, "Bo", r#"{"type":"subscriber","text":"Sub","count":3}"#, "hi").into())).await.unwrap();
        // Kick echoes the bot's message after it was sent.
        while !posted_ws.load(std::sync::atomic::Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        ws.send(Message::Text(chat("k3", 99, "RogueBot", "", "Hi Ana").into())).await.unwrap();
        ws.send(Message::Text(chat("k4", 1, "Rogue", r#"{"type":"broadcaster","text":"Broadcaster"}"#, "welcome").into())).await.unwrap();
        while let Some(Ok(m)) = ws.next().await {
            if let Message::Text(t) = m
                && t.contains("pusher:pong")
            {
                sub_tx.send("pong".into()).unwrap();
            }
        }
    });
    let (port, log) = server(move |r| {
        if !r.headers.contains("Bearer kt") {
            return Resp::Json(401, "{}".into());
        }
        match (r.method.as_str(), r.path.as_str()) {
            ("POST", "/chat") => {
                posted.store(true, std::sync::atomic::Ordering::SeqCst);
                Resp::Json(200, r#"{"data":{"is_sent":true}}"#.into())
            }
            ("DELETE", "/chat/k2") => Resp::Json(204, String::new()),
            ("POST", "/moderation/bans") => Resp::Json(200, "{}".into()),
            _ => Resp::Json(404, "{}".into()),
        }
    })
    .await;
    let ep = kick::Endpoints { id: String::new(), api: format!("http://127.0.0.1:{port}"), web: String::new(), pusher: format!("ws://127.0.0.1:{ws_port}/app/key?protocol=7") };
    let (tx, mut rx) = mpsc::unbounded_channel();
    let h = kick::spawn(
        &tokio::runtime::Handle::current(),
        kick::KickConfig {
            ep,
            chatroom_id: 668,
            auth: Some(kick::KickAuth { creds: kick::Creds { client_id: "c".into(), client_secret: None }, tokens: Tokens { access: SecretString::new("kt"), refresh: None }, broadcaster_user_id: 1, own_user_id: 99 }),
        },
        tx,
    );
    assert!(matches!(state(&mut rx).await, ChatState::Connecting));
    assert_eq!(state(&mut rx).await, ChatState::Joined { read_only: false });
    let sub = sub_rx.recv().await.unwrap();
    assert!(sub.contains(r#""channel":"chatrooms.668.v2""#) && sub.contains("pusher:subscribe"));
    let a = message(&mut rx).await;
    assert_eq!((a.platform.as_str(), a.id.as_str(), a.user_id.as_str(), a.login.as_str(), a.role, a.text.as_str()), ("kick", "k1", "42", "ana", Role::Moderator, "!hello"));
    assert_eq!(message(&mut rx).await.role, Role::Subscriber);
    h.send(Outbound::Say { text: "Hi Ana".into(), reply_to: Some("k1".into()) }).unwrap();
    let post = until(&log, |r| r.method == "POST" && r.path == "/chat").await;
    assert!(post.body.contains(r#""broadcaster_user_id":1"#) && post.body.contains(r#""content":"Hi Ana""#) && post.body.contains(r#""reply_to_message_id":"k1""#));
    let w = message(&mut rx).await;
    assert_eq!((w.role, w.text.as_str()), (Role::Broadcaster, "welcome"), "the bot's echo (k3) skipped");
    assert_eq!(tokio::time::timeout(Duration::from_secs(5), sub_rx.recv()).await.unwrap().unwrap(), "pong", "answers Pusher pings");
    h.send(Outbound::Delete { message_id: "k2".into() }).unwrap();
    until(&log, |r| r.method == "DELETE" && r.path == "/chat/k2").await;
    h.send(Outbound::Timeout { user_id: "7".into(), seconds: 90, reason: "links".into() }).unwrap();
    let ban = until(&log, |r| r.path == "/moderation/bans").await;
    assert!(ban.body.contains(r#""duration":2"#) && ban.body.contains(r#""user_id":7"#), "90 s rounds up to 2 minutes: {}", ban.body);
}

#[tokio::test(flavor = "multi_thread")]
async fn kick_read_only_and_pkce_sign_in() {
    let a = kick::authorize_url(&kick::Endpoints::default(), "my client");
    assert!(a.url.starts_with("https://id.kick.com/oauth/authorize?response_type=code&client_id=my%20client&redirect_uri=http%3A%2F%2Flocalhost%3A39581%2Fcallback&scope=user%3Aread%20channel%3Aread%20channel%3Awrite%20chat%3Awrite%20moderation%3Aban%20moderation%3Achat_message%3Amanage"));
    assert!(a.url.contains("code_challenge_method=S256") && a.url.contains(&format!("state={}", a.state)));
    assert!(a.verifier.len() >= 43);

    // The browser returns to the local address: a stale tab first, then the real one.
    let st = a.state.clone();
    let waiter = tokio::spawn(async move { kick::wait_for_code(39582, &st, Duration::from_secs(10)).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    for path in ["/callback?code=old&state=other", &format!("/callback?code=abc%2B1&state={}", a.state)] {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", 39582)).await.unwrap();
        s.write_all(format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes()).await.unwrap();
        let mut resp = String::new();
        let _ = s.read_to_string(&mut resp).await;
        assert!(resp.starts_with("HTTP/1.1 200"));
    }
    assert_eq!(waiter.await.unwrap().unwrap(), "abc+1");

    // Token exchange proves the verifier.
    let verifier = a.verifier.clone();
    let (port, log) = server(move |r| {
        if r.path == "/oauth/token" && r.body.contains("grant_type=authorization_code") && r.body.contains(&format!("code_verifier={verifier}")) {
            Resp::Json(200, r#"{"access_token":"kat","refresh_token":"krt","expires_in":7200,"token_type":"Bearer"}"#.into())
        } else {
            Resp::Json(400, r#"{"error":"invalid_grant"}"#.into())
        }
    })
    .await;
    let ep = kick::Endpoints { id: format!("http://127.0.0.1:{port}"), ..kick::Endpoints::default() };
    let t = kick::exchange(&ep, &kick::Creds { client_id: "c".into(), client_secret: Some(SecretString::new("s")) }, "abc+1", &a.verifier).await.unwrap();
    assert_eq!(t.access.expose_secret(), "kat");
    assert!(log.lock().unwrap()[0].body.contains("client_secret=s"));

    // Read-only connection refuses to send.
    let h = kick::spawn(&tokio::runtime::Handle::current(), kick::KickConfig { ep: kick::Endpoints { pusher: "ws://127.0.0.1:1/x".into(), ..kick::Endpoints::default() }, chatroom_id: 1, auth: None }, mpsc::unbounded_channel().0);
    assert!(h.read_only());
    assert!(h.send(Outbound::Say { text: "x".into(), reply_to: None }).unwrap_err().contains("read-only"));
}

#[tokio::test(flavor = "multi_thread")]
async fn facebook_live_comments() {
    let (port, log) = server(|r| {
        if !r.path.contains("access_token=pt") && !r.body.contains("access_token=pt") {
            return Resp::Json(400, r#"{"error":{"code":190,"message":"Invalid OAuth access token"}}"#.into());
        }
        let path = r.path.split('?').next().unwrap();
        match (r.method.as_str(), path) {
            ("GET", "/page1/live_videos") => Resp::Json(200, r#"{"data":[{"id":"live9","video":{"id":"vid9"}}]}"#.into()),
            ("GET", "/live9/live_comments") => Resp::Sse(vec![
                ": ping".into(),
                r#"data: {"id":"c1","message":"!hello","from":{"id":"u1","name":"Ana Lee"}}"#.into(),
                r#"data: {"id":"c2","message":"anonymous hi"}"#.into(),
                r#"data: {"id":"c3","message":"Hi Ana","from":{"id":"page1","name":"Rogue Page"}}"#.into(),
                r#"data: {"id":"c4","message":"from the page itself","from":{"id":"page1","name":"Rogue Page"}}"#.into(),
            ]),
            ("POST", "/vid9/comments") => Resp::Json(200, r#"{"id":"c5"}"#.into()),
            ("DELETE", "/c2") => Resp::Json(200, r#"{"success":true}"#.into()),
            ("DELETE", "/c1") => Resp::Json(200, r#"{"success":true}"#.into()),
            _ => Resp::Json(404, "{}".into()),
        }
    })
    .await;
    let ep = facebook::Endpoints { graph: format!("http://127.0.0.1:{port}"), streaming: format!("http://127.0.0.1:{port}") };
    let (tx, mut rx) = mpsc::unbounded_channel();
    let h = facebook::spawn(&tokio::runtime::Handle::current(), facebook::FacebookConfig { ep, page_id: "page1".into(), page_token: SecretString::new("pt") }, tx);
    assert!(matches!(state(&mut rx).await, ChatState::Connecting));
    assert_eq!(state(&mut rx).await, ChatState::Joined { read_only: false });
    let a = message(&mut rx).await;
    assert_eq!((a.platform.as_str(), a.id.as_str(), a.user_id.as_str(), a.display_name.as_str(), a.text.as_str()), ("facebook", "c1", "u1", "Ana Lee", "!hello"));
    let anon = message(&mut rx).await;
    assert_eq!((anon.display_name.as_str(), anon.user_id.as_str()), ("Facebook user", "anon:c2"), "commenters who hide their identity stay anonymous");
    h.send(Outbound::Say { text: "Hi Ana".into(), reply_to: None }).unwrap();
    let post = until(&log, |r| r.method == "POST").await;
    assert!(post.path == "/vid9/comments" && post.body.contains("message=Hi+Ana"));
    let own = message(&mut rx).await;
    assert_eq!((own.text.as_str(), own.role), ("from the page itself", Role::Broadcaster), "the bot's echo (c3) skipped");
    h.send(Outbound::Delete { message_id: "c2".into() }).unwrap();
    until(&log, |r| r.method == "DELETE" && r.path.starts_with("/c2")).await;
    h.send(Outbound::Timeout { user_id: "c1".into(), seconds: 60, reason: "x".into() }).unwrap();
    until(&log, |r| r.method == "DELETE" && r.path.starts_with("/c1")).await;
    loop {
        if let ChatEvent::Notice(n) = next(&mut rx).await {
            assert!(n.contains("no timeouts"));
            break;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn facebook_device_login_and_pages() {
    let n = Arc::new(Mutex::new(0));
    let n2 = n.clone();
    let (port, _log) = server(move |r| match (r.method.as_str(), r.path.split('?').next().unwrap()) {
        ("POST", "/device/login") if r.body.contains("access_token=123%7Cctok") => Resp::Json(200, r#"{"code":"LONG","user_code":"A1B2C3","verification_uri":"https://www.facebook.com/device","expires_in":420,"interval":5}"#.into()),
        ("POST", "/device/login") => Resp::Json(400, r#"{"error":{"code":190,"message":"Invalid OAuth access token"}}"#.into()),
        ("POST", "/device/login_status") => {
            let mut c = n2.lock().unwrap();
            *c += 1;
            if *c == 1 { Resp::Json(400, r#"{"error":{"code":31,"error_subcode":1349174,"message":"pending"}}"#.into()) } else { Resp::Json(200, r#"{"access_token":"ut","expires_in":5183999}"#.into()) }
        }
        ("GET", "/me/accounts") if r.path.contains("access_token=ut") => Resp::Json(200, r#"{"data":[{"id":"page1","name":"Rogue Page","access_token":"pt"},{"id":"page2","name":"Other"}]}"#.into()),
        _ => Resp::Json(404, "{}".into()),
    })
    .await;
    let ep = facebook::Endpoints { graph: format!("http://127.0.0.1:{port}"), streaming: String::new() };
    assert!(facebook::start_device(&ep, "123", &SecretString::new("wrong")).await.unwrap_err().contains("app ID or client token"));
    let d = facebook::start_device(&ep, "123", &SecretString::new("ctok")).await.unwrap();
    assert_eq!(d.user_code, "A1B2C3");
    assert!(matches!(facebook::poll_device(&ep, "123", &SecretString::new("ctok"), &d.code).await.unwrap(), facebook::Poll::Pending));
    let facebook::Poll::Done(ut) = facebook::poll_device(&ep, "123", &SecretString::new("ctok"), &d.code).await.unwrap() else { panic!() };
    let pages = facebook::pages(&ep, &ut).await.unwrap();
    assert_eq!(pages.len(), 1, "a Page without a token is skipped");
    assert_eq!((pages[0].0.name.as_str(), pages[0].1.expose_secret()), ("Rogue Page", "pt"));
}
