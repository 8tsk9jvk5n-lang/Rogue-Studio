//! The Twitch client against local stand-ins for Twitch's chat server and API.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use rogue_studio_chat::auth::{self, Poll};
use rogue_studio_chat::helix::Helix;
use rogue_studio_chat::twitch::{self, Auth, ChatConfig, ChatEvent, ChatState};
use rogue_studio_chat::Endpoints;
use rogue_studio_core::bot::Role;
use rogue_studio_core::secrets::SecretString;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

fn ep(irc_port: u16, http_port: u16) -> Endpoints {
    Endpoints { irc_host: "127.0.0.1".into(), irc_port, irc_tls: false, id_base: format!("http://127.0.0.1:{http_port}"), helix_base: format!("http://127.0.0.1:{http_port}/helix"), eventsub_ws: "ws://127.0.0.1:1/ws".into() }
}

async fn next_state(rx: &mut mpsc::UnboundedReceiver<ChatEvent>) -> ChatState {
    loop {
        match tokio::time::timeout(Duration::from_secs(10), rx.recv()).await.expect("event in time").expect("channel open") {
            ChatEvent::State(s) => return s,
            _ => continue,
        }
    }
}

async fn next_message(rx: &mut mpsc::UnboundedReceiver<ChatEvent>) -> rogue_studio_core::bot::ChatMessage {
    loop {
        if let ChatEvent::Message(m) = tokio::time::timeout(Duration::from_secs(10), rx.recv()).await.unwrap().unwrap() {
            return m;
        }
    }
}

/// Reads the client's sign-in lines up to JOIN; returns them.
async fn handshake(lines: &mut tokio::io::Lines<BufReader<tokio::io::ReadHalf<TcpStream>>>) -> Vec<String> {
    let mut got = vec![];
    while let Ok(Some(l)) = tokio::time::timeout(Duration::from_secs(5), lines.next_line()).await.unwrap() {
        let join = l.starts_with("JOIN");
        got.push(l);
        if join {
            break;
        }
    }
    got
}

fn nick_of(lines: &[String]) -> String {
    lines.iter().find_map(|l| l.strip_prefix("NICK ")).unwrap().to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn signed_in_chat_end_to_end() {
    let irc = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = irc.local_addr().unwrap().port();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let handle = twitch::spawn(
        &tokio::runtime::Handle::current(),
        ChatConfig { ep: ep(port, 1), channel: "rogue".into(), auth: Some(Auth { login: "RogueBot".into(), token: SecretString::new("tok123") }), elevated: false },
        tx,
    );
    assert!(matches!(next_state(&mut rx).await, ChatState::Connecting));

    // First connection.
    let (s, _) = irc.accept().await.unwrap();
    let (r, mut w) = tokio::io::split(s);
    let mut lines = BufReader::new(r).lines();
    let hello = handshake(&mut lines).await;
    assert_eq!(hello[0], "CAP REQ :twitch.tv/tags twitch.tv/commands");
    assert!(hello.contains(&"PASS oauth:tok123".to_string()));
    assert_eq!(nick_of(&hello), "roguebot");
    assert_eq!(hello.last().unwrap(), "JOIN #rogue");
    w.write_all(b":tmi.twitch.tv 001 roguebot :Welcome, GLHF!\r\n:roguebot!roguebot@roguebot.tmi.twitch.tv JOIN #rogue\r\n").await.unwrap();
    assert_eq!(next_state(&mut rx).await, ChatState::Joined { read_only: false });

    w.write_all(b"@badges=moderator/1;display-name=Ana;id=msg-1;user-id=42 :ana!ana@ana.tmi.twitch.tv PRIVMSG #rogue :!hello there\r\n").await.unwrap();
    let m = next_message(&mut rx).await;
    assert_eq!((m.id.as_str(), m.user_id.as_str(), m.login.as_str(), m.display_name.as_str(), m.role, m.text.as_str()), ("msg-1", "42", "ana", "Ana", Role::Moderator, "!hello there"));
    w.write_all(b"@badges=subscriber/6;display-name=Bo;id=msg-2;user-id=7 :bo!bo@bo PRIVMSG #rogue :\x01ACTION waves\x01\r\n").await.unwrap();
    let m = next_message(&mut rx).await;
    assert_eq!((m.role, m.text.as_str()), (Role::Subscriber, "waves"));
    w.write_all(b":rogue!rogue@rogue PRIVMSG #rogue :hi chat\r\n").await.unwrap();
    assert_eq!(next_message(&mut rx).await.role, Role::Broadcaster, "the channel owner");

    w.write_all(b"PING :tmi.twitch.tv\r\n").await.unwrap();
    assert_eq!(lines.next_line().await.unwrap().unwrap(), "PONG :tmi.twitch.tv");

    handle.say("Hello Ana\nsecond line", Some("msg-1".into())).unwrap();
    assert_eq!(lines.next_line().await.unwrap().unwrap(), "@reply-parent-msg-id=msg-1 PRIVMSG #rogue :Hello Ana second line");

    // Twitch asks the client to move: it reconnects at once.
    w.write_all(b":tmi.twitch.tv RECONNECT\r\n").await.unwrap();
    assert!(matches!(next_state(&mut rx).await, ChatState::Reconnecting { in_secs: 0, .. }));
    let (s2, _) = tokio::time::timeout(Duration::from_secs(5), irc.accept()).await.unwrap().unwrap();
    let (r2, mut w2) = tokio::io::split(s2);
    let mut lines2 = BufReader::new(r2).lines();
    handshake(&mut lines2).await;
    w2.write_all(b":roguebot!roguebot@x JOIN #rogue\r\n").await.unwrap();
    assert!(matches!(next_state(&mut rx).await, ChatState::Connecting));
    assert_eq!(next_state(&mut rx).await, ChatState::Joined { read_only: false });

    // The connection drops: retry after a delay.
    drop((lines2, w2));
    let st = next_state(&mut rx).await;
    assert!(matches!(&st, ChatState::Reconnecting { attempt: 1, in_secs: 1, .. }), "{st:?}");
    let (s3, _) = tokio::time::timeout(Duration::from_secs(5), irc.accept()).await.unwrap().unwrap();
    let (r3, mut w3) = tokio::io::split(s3);
    let mut lines3 = BufReader::new(r3).lines();
    handshake(&mut lines3).await;
    w3.write_all(b":roguebot!roguebot@x JOIN #rogue\r\n").await.unwrap();
    assert!(matches!(next_state(&mut rx).await, ChatState::Connecting));
    assert_eq!(next_state(&mut rx).await, ChatState::Joined { read_only: false });

    handle.stop();
    assert_eq!(lines3.next_line().await.unwrap().unwrap(), "PART #rogue");
    assert_eq!(next_state(&mut rx).await, ChatState::Stopped { error: None });
}

#[tokio::test(flavor = "multi_thread")]
async fn anonymous_is_read_only_and_bad_sign_in_stops() {
    let irc = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = irc.local_addr().unwrap().port();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let h = twitch::spawn(&tokio::runtime::Handle::current(), ChatConfig { ep: ep(port, 1), channel: "rogue".into(), auth: None, elevated: false }, tx);
    let (s, _) = irc.accept().await.unwrap();
    let (r, mut w) = tokio::io::split(s);
    let mut lines = BufReader::new(r).lines();
    let hello = handshake(&mut lines).await;
    let nick = nick_of(&hello);
    assert!(nick.starts_with("justinfan"), "{nick}");
    assert!(!hello.iter().any(|l| l.contains("oauth:")));
    w.write_all(format!(":{nick}!{nick}@x JOIN #rogue\r\n").as_bytes()).await.unwrap();
    next_state(&mut rx).await;
    assert_eq!(next_state(&mut rx).await, ChatState::Joined { read_only: true });
    assert!(h.say("hi", None).unwrap_err().contains("read-only"));
    drop(h);

    let (tx, mut rx) = mpsc::unbounded_channel();
    let _h = twitch::spawn(&tokio::runtime::Handle::current(), ChatConfig { ep: ep(port, 1), channel: "rogue".into(), auth: Some(Auth { login: "bot".into(), token: SecretString::new("expired") }), elevated: false }, tx);
    let (s, _) = irc.accept().await.unwrap();
    let (r, mut w) = tokio::io::split(s);
    let mut lines = BufReader::new(r).lines();
    handshake(&mut lines).await;
    w.write_all(b":tmi.twitch.tv NOTICE * :Login authentication failed\r\n").await.unwrap();
    next_state(&mut rx).await;
    match next_state(&mut rx).await {
        ChatState::Stopped { error: Some(e) } => assert!(e.contains("Sign in with Twitch again") && !e.contains("expired")),
        s => panic!("{s:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn sends_respect_twitch_rate_limit() {
    let irc = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = irc.local_addr().unwrap().port();
    let (tx, mut rx) = mpsc::unbounded_channel();
    let h = twitch::spawn(&tokio::runtime::Handle::current(), ChatConfig { ep: ep(port, 1), channel: "rogue".into(), auth: Some(Auth { login: "bot".into(), token: SecretString::new("t") }), elevated: false }, tx);
    let (s, _) = irc.accept().await.unwrap();
    let (r, mut w) = tokio::io::split(s);
    let mut lines = BufReader::new(r).lines();
    handshake(&mut lines).await;
    w.write_all(b":bot!bot@x JOIN #rogue\r\n").await.unwrap();
    next_state(&mut rx).await;
    next_state(&mut rx).await;
    for i in 0..25 {
        h.say(&format!("m{i}"), None).unwrap();
    }
    let mut got = 0;
    while let Ok(Ok(Some(_))) = tokio::time::timeout(Duration::from_millis(1500), lines.next_line()).await {
        got += 1;
    }
    assert_eq!(got, 20, "20 messages per 30 seconds for a normal account");
}

#[derive(Clone, Debug)]
struct Req {
    method: String,
    path: String,
    headers: String,
    body: String,
}

/// A tiny HTTP server: `route` answers (status, json).
async fn http_server(route: impl Fn(&Req) -> (u16, String) + Send + Sync + 'static) -> (u16, Arc<Mutex<Vec<Req>>>) {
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
                let mut tmp = [0u8; 4096];
                let head_end = loop {
                    let n = s.read(&mut tmp).await.unwrap();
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
                let first = head.lines().next().unwrap().to_string();
                let mut it = first.split(' ');
                let req = Req { method: it.next().unwrap().into(), path: it.next().unwrap().into(), headers: head.clone(), body: String::from_utf8_lossy(&buf[head_end..head_end + len]).into() };
                let (status, body) = route(&req);
                log.lock().unwrap().push(req);
                let resp = format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = s.write_all(resp.as_bytes()).await;
            });
        }
    });
    (port, log)
}

#[tokio::test(flavor = "multi_thread")]
async fn device_sign_in_validate_refresh() {
    let polls = Arc::new(Mutex::new(0));
    let p2 = polls.clone();
    let (port, log) = http_server(move |r| match (r.method.as_str(), r.path.as_str()) {
        ("POST", "/oauth2/device") if r.body.contains("client_id=good") => (200, r#"{"device_code":"dev1","user_code":"ABCD-EFGH","verification_uri":"https://www.twitch.tv/activate?public=true&device-code=ABCD-EFGH","expires_in":1800,"interval":5}"#.into()),
        ("POST", "/oauth2/device") => (400, r#"{"status":400,"message":"invalid client"}"#.into()),
        ("POST", "/oauth2/token") if r.body.contains("grant_type=refresh_token") => {
            if r.body.contains("refresh_token=r1") { (200, r#"{"access_token":"a2","refresh_token":"r2","expires_in":14000}"#.into()) } else { (400, r#"{"status":400,"message":"Invalid refresh token"}"#.into()) }
        }
        ("POST", "/oauth2/token") => {
            let mut n = p2.lock().unwrap();
            *n += 1;
            match *n {
                1 => (400, r#"{"status":400,"message":"authorization_pending"}"#.into()),
                2 => (400, r#"{"status":400,"message":"slow_down"}"#.into()),
                _ => (200, r#"{"access_token":"a1","refresh_token":"r1","expires_in":14000,"scope":["chat:read"],"token_type":"bearer"}"#.into()),
            }
        }
        ("GET", "/oauth2/validate") if r.headers.contains("OAuth a1") => (200, r#"{"client_id":"good","login":"roguebot","scopes":["chat:read","chat:edit"],"user_id":"99","expires_in":13999}"#.into()),
        ("GET", "/oauth2/validate") => (401, r#"{"status":401,"message":"invalid access token"}"#.into()),
        _ => (404, "{}".into()),
    })
    .await;
    let ep = ep(1, port);
    let err = auth::start_device(&ep, "bad").await.unwrap_err().to_string();
    assert!(err.contains("does not recognise this client ID"), "{err}");
    let dc = auth::start_device(&ep, "good").await.unwrap();
    assert_eq!((dc.user_code.as_str(), dc.interval), ("ABCD-EFGH", 5));
    assert!(log.lock().unwrap().last().unwrap().body.contains("moderator%3Amanage%3Abanned_users"), "requests the moderation scopes");
    assert!(matches!(auth::poll_device(&ep, "good", &dc.device_code).await.unwrap(), Poll::Pending));
    assert!(matches!(auth::poll_device(&ep, "good", &dc.device_code).await.unwrap(), Poll::SlowDown));
    let Poll::Done(t) = auth::poll_device(&ep, "good", &dc.device_code).await.unwrap() else { panic!() };
    assert_eq!(t.access.expose_secret(), "a1");
    let v = auth::validate(&ep, &t.access).await.unwrap();
    assert_eq!((v.login.as_str(), v.user_id.as_str()), ("roguebot", "99"));
    assert!(matches!(auth::validate(&ep, &SecretString::new("nope")).await, Err(auth::AuthError::Unauthorized)));
    let t2 = auth::refresh(&ep, "good", t.refresh.as_ref().unwrap()).await.unwrap();
    assert_eq!((t2.access.expose_secret(), t2.refresh.unwrap().expose_secret()), ("a2", "r2"));
    assert!(matches!(auth::refresh(&ep, "good", &SecretString::new("old")).await, Err(auth::AuthError::Unauthorized)));
}

#[tokio::test(flavor = "multi_thread")]
async fn helix_moderation_calls() {
    let (port, log) = http_server(|r| {
        if !r.headers.contains("Bearer tok") || !r.headers.to_lowercase().contains("client-id: cid") {
            return (401, "{}".into());
        }
        match (r.method.as_str(), r.path.split('?').next().unwrap()) {
            ("GET", "/helix/users") => (200, r#"{"data":[{"id":"1234","login":"rogue"}]}"#.into()),
            ("DELETE", "/helix/moderation/chat") => (204, String::new()),
            ("POST", "/helix/moderation/bans") if r.path.contains("broadcaster_id=1234") => (200, r#"{"data":[]}"#.into()),
            ("POST", "/helix/moderation/bans") => (403, r#"{"message":"not a moderator"}"#.into()),
            _ => (404, "{}".into()),
        }
    })
    .await;
    let ep = ep(1, port);
    let tok = SecretString::new("tok");
    let h = Helix { ep: &ep, client_id: "cid", token: &tok };
    assert_eq!(h.user_id("rogue").await.unwrap().as_deref(), Some("1234"));
    h.delete_message("1234", "99", "msg-1").await.unwrap();
    h.timeout("1234", "99", "42", 600, "links").await.unwrap();
    let e = h.timeout("555", "99", "42", 600, "x").await.unwrap_err().to_string();
    assert!(e.contains("must be a moderator"), "{e}");
    let reqs = log.lock().unwrap().clone();
    assert!(reqs[1].path.contains("message_id=msg-1"));
    assert!(reqs[2].body.contains(r#""duration":600"#) && reqs[2].body.contains(r#""user_id":"42""#));
    let bad = SecretString::new("bad");
    assert!(matches!(Helix { ep: &ep, client_id: "cid", token: &bad }.delete_message("1", "2", "3").await, Err(auth::AuthError::Unauthorized)));
}
