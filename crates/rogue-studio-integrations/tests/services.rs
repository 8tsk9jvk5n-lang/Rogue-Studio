//! Every connection against a local stand-in that speaks the service's
//! documented protocol (Milestone 10).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rogue_studio_core::integrations::{Service, ServiceConfig};
use rogue_studio_core::overlays::{Activity, ActivityKind};
use rogue_studio_core::secrets::SecretString;
use rogue_studio_integrations::{Endpoints, Handle, Op, Setup, SignInPoll, State, Update, crowdcontrol, discord, pulsoid, spawn};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};

type Ws = WebSocketStream<TcpStream>;

/// A websocket server: `f` gets each connection with its path and headers.
async fn ws_server<F, Fut>(f: F) -> u16
where
    F: Fn(Ws, String, usize) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        let mut n = 0;
        while let Ok((s, _)) = l.accept().await {
            let seen = Arc::new(Mutex::new(String::new()));
            let s2 = seen.clone();
            #[allow(clippy::result_large_err)]
            let ws = tokio_tungstenite::accept_hdr_async(s, move |r: &Request, resp: Response| {
                *s2.lock().unwrap() = format!("{} auth={:?}", r.uri(), r.headers().get("authorization"));
                Ok(resp)
            })
            .await;
            let Ok(ws) = ws else { continue };
            let head = seen.lock().unwrap().clone();
            tokio::spawn(f(ws, head, n));
            n += 1;
        }
    });
    port
}

type Log = Arc<Mutex<Vec<(String, String, String)>>>;

/// An HTTP server: `f(method+path, body, nth)` → (status, extra headers, body).
async fn http_server(f: impl Fn(&str, &str, usize) -> (u16, String, String) + Send + Sync + 'static) -> (String, Log) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let log: Log = Arc::default();
    let log2 = log.clone();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let mut buf = Vec::new();
            let mut tmp = [0u8; 8192];
            let end = loop {
                let n = s.read(&mut tmp).await.unwrap_or(0);
                if n == 0 {
                    break 0;
                }
                buf.extend_from_slice(&tmp[..n]);
                if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break p + 4;
                }
            };
            if end == 0 {
                continue;
            }
            let head = String::from_utf8_lossy(&buf[..end]).to_string();
            let len: usize = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap())).unwrap_or(0);
            while buf.len() < end + len {
                let n = s.read(&mut tmp).await.unwrap();
                buf.extend_from_slice(&tmp[..n]);
            }
            let first = head.lines().next().unwrap().trim_end_matches(" HTTP/1.1").to_string();
            let body = String::from_utf8_lossy(&buf[end..]).to_string();
            let nth = log2.lock().unwrap().iter().filter(|(p, _, _)| *p == first).count();
            let (status, extra, out) = f(&first, &body, nth);
            log2.lock().unwrap().push((first, head, body));
            let _ = s.write_all(format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{out}", out.len()).as_bytes()).await;
        }
    });
    (base, log)
}

async fn say(ws: &mut Ws, v: Value) {
    ws.send(Message::text(v.to_string())).await.unwrap();
}

async fn hear(ws: &mut Ws) -> Value {
    loop {
        match ws.next().await {
            Some(Ok(Message::Text(t))) => return serde_json::from_str(t.as_str()).unwrap_or(Value::String(t.as_str().into())),
            Some(Ok(_)) => {}
            _ => return Value::Null,
        }
    }
}

struct Conn {
    handle: Handle,
    rx: mpsc::UnboundedReceiver<Update>,
}

fn start(service: Service, ep: &Endpoints, options: &[(&str, &str)], secrets: &[(&'static str, &str)]) -> Conn {
    let config = ServiceConfig { enabled: true, options: options.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() };
    let secrets: BTreeMap<String, String> = secrets.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let (tx, rx) = mpsc::unbounded_channel();
    let handle = spawn(&tokio::runtime::Handle::current(), service, &Setup { endpoints: ep, config: &config, secret: &|k| secrets.get(k).map(|v| SecretString::new(v.clone())) }, tx).unwrap();
    Conn { handle, rx }
}

impl Conn {
    async fn next(&mut self) -> Update {
        tokio::time::timeout(Duration::from_secs(20), self.rx.recv()).await.expect("an update in time").expect("still running")
    }
    async fn state(&mut self, want: impl Fn(&State) -> bool) -> State {
        loop {
            if let Update::State(s) = self.next().await
                && want(&s)
            {
                return s;
            }
        }
    }
    async fn connected(&mut self) -> String {
        match self.state(|s| matches!(s, State::Connected { .. } | State::Failed { .. })).await {
            State::Connected { detail } => detail,
            s => panic!("{s:?}"),
        }
    }
    async fn failed(&mut self) -> String {
        match self.state(|s| matches!(s, State::Failed { .. })).await {
            State::Failed { error } => error,
            _ => unreachable!(),
        }
    }
    async fn activity(&mut self) -> (Activity, Value) {
        loop {
            if let Update::Activity { activity, payload } = self.next().await {
                return (activity, payload);
            }
        }
    }
    async fn quiet(&mut self, ms: u64) {
        let r = tokio::time::timeout(Duration::from_millis(ms), async {
            loop {
                if let Some(Update::Activity { activity, .. }) = self.rx.recv().await {
                    return activity;
                }
            }
        })
        .await;
        assert!(r.is_err(), "unexpected {r:?}");
    }
}

// ---------------------------------------------------------------- heart rate

#[tokio::test(flavor = "multi_thread")]
async fn pulsoid_reads_the_rate_and_reconnects() {
    let port = ws_server(|mut ws, head, n| async move {
        assert!(head.contains("Bearer tok"), "{head}");
        assert!(!head.starts_with("/?"), "the token stays out of the address: {head}");
        say(&mut ws, json!({ "measured_at": 1, "data": { "heart_rate": 0 } })).await; // still searching
        say(&mut ws, json!({ "measured_at": 2, "data": { "heart_rate": 72 + n } })).await;
        // Dropped: the client must come back.
    })
    .await;
    let ep = Endpoints { pulsoid_ws: format!("ws://127.0.0.1:{port}/"), ..Default::default() };
    let mut c = start(Service::Pulsoid, &ep, &[], &[("token", "tok")]);
    let mut rates = vec![];
    while rates.len() < 2 {
        if let Update::HeartRate(b) = c.next().await {
            rates.push(b);
        }
    }
    assert_eq!(rates, [72, 73]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_token_stops_with_an_explanation() {
    let (base, log) = http_server(|_, _, _| (401, String::new(), "{}".into())).await;
    let ep = Endpoints { pulsoid_ws: base.replace("http", "ws"), ..Default::default() };
    let mut c = start(Service::Pulsoid, &ep, &[], &[("token", "bad")]);
    assert!(c.failed().await.contains("didn't accept the token"));
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(log.lock().unwrap().len(), 1, "it doesn't hammer the service");
    assert_eq!(c.handle.request(Op::Catalog).await.unwrap_err(), "Pulsoid isn't connected.");
}

#[tokio::test(flavor = "multi_thread")]
async fn pulsoid_device_sign_in() {
    let (base, log) = http_server(|p, _, nth| match p {
        "POST /oauth2/device_authorization" => (200, String::new(), json!({ "device_code": "dev", "user_code": "AB-12", "verification_uri": "https://pulsoid.net/d", "verification_uri_complete": "https://pulsoid.net/d?c=AB-12", "expires_in": 600, "interval": 3 }).to_string()),
        _ if nth == 0 => (400, String::new(), json!({ "error": "authorization_pending" }).to_string()),
        _ if nth == 1 => (200, String::new(), json!({ "access_token": "fresh", "token_type": "bearer" }).to_string()),
        _ => (400, String::new(), json!({ "error": "invalid_grant", "error_description": "user didn't grant access" }).to_string()),
    })
    .await;
    let ep = Endpoints { pulsoid: base, ..Default::default() };
    let s = pulsoid::start_sign_in(&ep, "cid").await.unwrap();
    assert_eq!((s.url.as_str(), s.code.as_str(), s.interval_secs), ("https://pulsoid.net/d?c=AB-12", "AB-12", 3));
    assert!(matches!(pulsoid::poll_sign_in(&ep, "cid", &s).await, Ok(SignInPoll::Pending)));
    match pulsoid::poll_sign_in(&ep, "cid", &s).await {
        Ok(SignInPoll::Done(t)) => assert_eq!(t.expose_secret(), "fresh"),
        r => panic!("{r:?}"),
    }
    assert!(pulsoid::poll_sign_in(&ep, "cid", &s).await.unwrap_err().contains("wasn't approved"));
    assert!(log.lock().unwrap()[0].2.contains("scope=data%3Aheart_rate%3Aread"));
}

#[tokio::test(flavor = "multi_thread")]
async fn hyperate_joins_the_channel() {
    let port = ws_server(|mut ws, head, _| async move {
        assert!(head.contains("token=k%26y"), "{head}");
        let join = hear(&mut ws).await;
        assert_eq!(join["event"], "phx_join");
        let topic = join["topic"].clone();
        let ok = topic == "hr:AB12";
        say(&mut ws, json!({ "event": "phx_reply", "payload": { "status": if ok { "ok" } else { "error" }, "response": {} }, "ref": 0, "topic": topic })).await;
        say(&mut ws, json!({ "event": "hr_update", "payload": { "hr": 79 }, "ref": null, "topic": topic })).await;
        // The client's heartbeat, 10 s in.
        assert_eq!(hear(&mut ws).await["event"], "heartbeat");
        say(&mut ws, json!({ "event": "hr_update", "payload": { "hr": 80 }, "ref": null, "topic": topic })).await;
        hear(&mut ws).await;
    })
    .await;
    let ep = Endpoints { hyperate_ws: format!("ws://127.0.0.1:{port}/socket/websocket"), ..Default::default() };
    let mut c = start(Service::HypeRate, &ep, &[("deviceId", "AB12")], &[("apiKey", "k&y")]);
    assert_eq!(c.connected().await, "AB12");
    assert!(matches!(c.next().await, Update::HeartRate(79)));
    assert!(matches!(c.next().await, Update::HeartRate(80)), "after the heartbeat");
    let mut wrong = start(Service::HypeRate, &ep, &[("deviceId", "ZZ")], &[("apiKey", "k&y")]);
    assert!(wrong.failed().await.contains("no ID \"ZZ\""));
}

// ---------------------------------------------------------------------- tips

#[tokio::test(flavor = "multi_thread")]
async fn streamlabs_tips_and_charity() {
    let port = ws_server(|mut ws, head, _| async move {
        if head.contains("token=bad") {
            ws.send(Message::text("0{\"sid\":\"s\",\"pingInterval\":25000,\"pingTimeout\":5000}")).await.unwrap();
            ws.send(Message::text("44\"invalid token\"")).await.unwrap();
            hear(&mut ws).await;
            return;
        }
        assert!(head.contains("EIO=3") && head.contains("transport=websocket"), "{head}");
        ws.send(Message::text("0{\"sid\":\"s\",\"upgrades\":[],\"pingInterval\":1000,\"pingTimeout\":5000}")).await.unwrap();
        ws.send(Message::text("40")).await.unwrap();
        let emit = |v: Value| Message::text(format!("42{}", json!(["event", v])));
        let tip = json!({ "type": "donation", "message": [{ "id": 96164121, "name": "test", "amount": "13.37", "formatted_amount": "$13.37", "message": "hi there", "currency": "USD", "from": "John", "_id": "c5c5" }], "event_id": "evt_1" });
        ws.send(emit(tip.clone())).await.unwrap();
        ws.send(emit(tip)).await.unwrap(); // the same one again
        ws.send(emit(json!({ "type": "follow", "for": "twitch_account", "message": [{ "name": "f", "_id": "x" }] }))).await.unwrap();
        ws.send(emit(json!({ "type": "alertPlaying", "message": { "type": "donation" } }))).await.unwrap();
        ws.send(emit(json!({ "type": "streamlabscharitydonation", "message": [{ "from": "Bea", "amount": 5, "currency": "EUR", "message": "", "_id": "ch1" }] }))).await.unwrap();
        // The client keeps the connection alive.
        assert_eq!(hear(&mut ws).await, 2);
        ws.send(Message::text("3")).await.unwrap();
        ws.send(emit(json!({ "type": "donation", "message": [{ "name": "", "amount": 2, "currency": "SEK", "_id": "z" }] }))).await.unwrap();
        hear(&mut ws).await;
    })
    .await;
    let ep = Endpoints { streamlabs_ws: format!("ws://127.0.0.1:{port}/socket.io/"), ..Default::default() };
    let mut c = start(Service::Streamlabs, &ep, &[], &[("token", "good")]);
    c.connected().await;
    let (a, p) = c.activity().await;
    assert_eq!((a.kind, a.platform.as_str(), a.user.as_str(), a.amount.as_str(), a.message.as_str()), (ActivityKind::Tip, "streamlabs", "test", "$13.37", "hi there"));
    assert_eq!(p["amount"], 13.37);
    let (a, _) = c.activity().await;
    assert_eq!((a.kind, a.user.as_str(), a.amount.as_str()), (ActivityKind::CharityDonation, "Bea", "€5.00"), "the repeat and the follow were skipped");
    let (a, _) = c.activity().await;
    assert_eq!((a.user.as_str(), a.amount.as_str()), ("Anonymous", "2.00 SEK"));
    let mut bad = start(Service::Streamlabs, &ep, &[], &[("token", "bad")]);
    assert!(bad.failed().await.contains("Copy the Socket API token again"));
}

#[tokio::test(flavor = "multi_thread")]
async fn streamelements_tips() {
    let port = ws_server(|mut ws, _, _| async move {
        say(&mut ws, json!({ "id": "1", "ts": "t", "type": "welcome", "data": { "message": "hi", "client_id": "c" } })).await;
        let sub = hear(&mut ws).await;
        assert_eq!((&sub["type"], &sub["data"]["topic"], &sub["data"]["token_type"]), (&json!("subscribe"), &json!("channel.tips"), &json!("jwt")));
        if sub["data"]["token"] != "good" {
            say(&mut ws, json!({ "type": "response", "nonce": sub["nonce"], "error": "err_unauthorized", "data": { "message": "no" } })).await;
            hear(&mut ws).await;
            return;
        }
        say(&mut ws, json!({ "type": "response", "nonce": sub["nonce"], "data": { "message": "successfully subscribed to topic", "topic": "channel.tips", "room": "r" } })).await;
        let tip = |id: &str, approved: &str, status: &str| json!({ "id": "e", "ts": "t", "type": "message", "topic": "channel.tips", "room": "r", "data": { "donation": { "user": { "username": "Styler", "email": "private@example.com" }, "message": "gg", "amount": 4.2, "currency": "USD" }, "_id": id, "approved": approved, "status": status } });
        say(&mut ws, tip("held", "pending", "success")).await;
        say(&mut ws, tip("failed", "allowed", "failed")).await;
        say(&mut ws, tip("held", "allowed", "success")).await;
        say(&mut ws, tip("held", "allowed", "success")).await;
        hear(&mut ws).await;
    })
    .await;
    let ep = Endpoints { streamelements_ws: format!("ws://127.0.0.1:{port}/"), ..Default::default() };
    let mut c = start(Service::StreamElements, &ep, &[], &[("token", "good")]);
    c.connected().await;
    let (a, p) = c.activity().await;
    assert_eq!((a.kind, a.user.as_str(), a.amount.as_str(), a.message.as_str()), (ActivityKind::Tip, "Styler", "$4.20", "gg"));
    assert!(!p.to_string().contains("private@example.com"), "the donor's e-mail goes no further");
    c.quiet(300).await;
    let mut bad = start(Service::StreamElements, &ep, &[], &[("token", "bad")]);
    assert!(bad.failed().await.contains("JWT token again"));
}

// ------------------------------------------------------------------- charity

#[tokio::test(flavor = "multi_thread")]
async fn tiltify_announces_only_new_donations() {
    let donation = |id: &str, name: &str, at: &str, v: &str| json!({ "id": id, "donor_name": name, "donor_comment": "for the kids", "completed_at": at, "amount": { "currency": "USD", "value": v } });
    let (base, log) = http_server(move |p, body, nth| {
        if p == "POST /oauth/token" {
            return if body.contains("\"client_secret\":\"sec\"") { (200, String::new(), json!({ "access_token": "app", "expires_in": 7200 }).to_string()) } else { (401, String::new(), "{}".into()) };
        }
        if p.starts_with("GET /api/public/campaigns/by/slugs/ana/games") {
            return (200, String::new(), json!({ "data": { "id": "camp-1", "name": "Games for good", "goal": { "currency": "USD", "value": "500.00" }, "amount_raised": { "currency": "USD", "value": if nth == 0 { "20.00" } else { "55.00" } } } }).to_string());
        }
        if p.starts_with("GET /api/public/campaigns/camp-1/donations?limit=100&completed_after=20") {
            let old = donation("d1", "Old", "2026-12-23T10:00:00Z", "20.00");
            let page = if p.contains("completed_after") && COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0 {
                vec![donation("d3", "Cy", "2026-12-23T10:02:00Z", "25.00"), donation("d2", "Bo", "2026-12-23T10:01:00Z", "10.00"), old]
            } else {
                vec![old]
            };
            return (200, String::new(), json!({ "data": page, "metadata": { "after": null, "limit": 100 } }).to_string());
        }
        (404, String::new(), "{}".into())
    })
    .await;
    let ep = Endpoints { tiltify: base, ..Default::default() };
    let mut c = start(Service::Tiltify, &ep, &[("campaign", "https://tiltify.com/@ana/games"), ("clientId", "id")], &[("clientSecret", "sec")]);
    loop {
        if let Update::Charity { raised, goal, currency } = c.next().await {
            assert_eq!((raised, goal, currency.as_str()), (20.0, Some(500.0), "USD"));
            break;
        }
    }
    assert_eq!(c.connected().await, "Games for good");
    let (a, _) = c.activity().await;
    assert_eq!((a.kind, a.platform.as_str(), a.user.as_str(), a.amount.as_str()), (ActivityKind::CharityDonation, "tiltify", "Bo", "$10.00"), "oldest first; the earlier one isn't announced");
    assert_eq!(c.activity().await.0.user, "Cy");
    assert!(log.lock().unwrap().iter().filter(|(p, _, _)| p.starts_with("GET")).all(|(_, h, _)| h.to_lowercase().contains("authorization: bearer app")));
    let mut bad = start(Service::Tiltify, &ep, &[("campaign", "camp-1"), ("clientId", "id")], &[("clientSecret", "wrong")]);
    assert!(bad.failed().await.contains("client ID and secret"));
    let mut missing = start(Service::Tiltify, &ep, &[("campaign", "nope"), ("clientId", "id")], &[("clientSecret", "sec")]);
    assert!(missing.failed().await.contains("no such campaign"));
}
static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[tokio::test(flavor = "multi_thread")]
async fn donordrive_reads_donations_when_the_total_changes() {
    let (base, log) = http_server(|p, _, nth| match p {
        "GET /api/participants/19265?version=1.6" if nth == 0 => (200, "ETag: \"a\"\r\n".into(), json!([{ "displayName": "Liam Bonham", "sumDonations": 4661, "fundraisingGoal": 8000 }]).to_string()),
        "GET /api/participants/19265?version=1.6" if nth == 1 => (200, "ETag: \"b\"\r\n".into(), json!([{ "displayName": "Liam Bonham", "sumDonations": 4671, "fundraisingGoal": 8000 }]).to_string()),
        "GET /api/participants/19265?version=1.6" => (304, String::new(), String::new()),
        "GET /api/participants/19265/donations?version=1.6&limit=100" => {
            let mut l = vec![json!({ "donationID": "old", "displayName": "Old", "amount": 5 })];
            if nth > 0 {
                l.insert(0, json!({ "donationID": "new", "displayName": null, "amount": 10, "message": null }));
            }
            (200, String::new(), Value::Array(l).to_string())
        }
        _ => (404, String::new(), "{}".into()),
    })
    .await;
    let ep = Endpoints { donordrive: Some(base), ..Default::default() };
    let mut missing = start(Service::DonorDrive, &ep, &[("id", "1")], &[]);
    assert!(missing.failed().await.contains("wasn't found"));
    let mut c = start(Service::DonorDrive, &ep, &[("id", "19265")], &[]);
    assert_eq!(c.connected().await, "Liam Bonham");
    // At most one request per 15 s: page (15 s) → list (15 s more).
    let t = tokio::time::Instant::now();
    let a = loop {
        match tokio::time::timeout(Duration::from_secs(40), c.rx.recv()).await.unwrap().unwrap() {
            Update::Activity { activity, .. } => break activity,
            _ => continue,
        }
    };
    assert_eq!((a.kind, a.user.as_str(), a.amount.as_str()), (ActivityKind::CharityDonation, "Anonymous", "$10.00"));
    assert!(t.elapsed() >= Duration::from_secs(29), "{:?}", t.elapsed());
    let l = log.lock().unwrap();
    assert!(l.iter().filter(|(p, _, _)| p == "GET /api/participants/19265?version=1.6").nth(1).unwrap().1.to_lowercase().contains("if-none-match: \"a\""));
}

// ------------------------------------------------------------- Crowd Control

fn jwt(exp_in_secs: i64, jti: &str) -> String {
    let exp = rogue_studio_core::now_millis() / 1000 + exp_in_secs;
    let body = json!({ "type": "user", "jti": jti, "ccUID": "ccuid-1", "name": "Ana", "exp": exp }).to_string();
    format!("h.{}.s", rogue_studio_chat::common::b64url(body.as_bytes()))
}

#[tokio::test(flavor = "multi_thread")]
async fn crowd_control_effects_and_renewal() {
    let fresh = jwt(86_400, "j2");
    let f2 = fresh.clone();
    let (http, log) = http_server(move |p, _, _| match p {
        "POST /auth/token/extend" => (200, String::new(), json!({ "token": f2 }).to_string()),
        _ => (404, String::new(), "{}".into()),
    })
    .await;
    let port = ws_server(|mut ws, _, _| async move {
        let sub = hear(&mut ws).await;
        assert_eq!((&sub["action"], &sub["data"]["topics"]), (&json!("subscribe"), &json!(["pub/ccuid-1"])));
        say(&mut ws, json!({ "domain": "direct", "type": "subscription-result", "payload": { "success": ["pub/ccuid-1"], "failure": [] } })).await;
        let effect = |kind: &str, id: &str, extra: Value| {
            let mut p = json!({ "requestID": id, "effect": { "effectID": "spawn_creeper", "type": "game", "name": "Spawn Creeper", "duration": 30 }, "game": { "gameID": "Minecraft", "name": "Minecraft" }, "requester": { "ccUID": "ccuid-9", "name": "Bo" } });
            for (k, v) in extra.as_object().unwrap() {
                p[k] = v.clone();
            }
            json!({ "domain": "pub", "type": kind, "payload": p, "timestamp": 1 })
        };
        say(&mut ws, effect("effect-request", "r1", json!({ "quantity": 2 }))).await;
        say(&mut ws, effect("effect-success", "r1", json!({}))).await;
        say(&mut ws, effect("effect-request", "r2", json!({ "anonymous": true, "effect": { "effectID": "heal", "name": { "public": "Heal" } } }))).await;
        say(&mut ws, effect("effect-request", "r3", json!({ "sourceDetails": { "type": "crowd-control-retry" } }))).await;
        hear(&mut ws).await;
    })
    .await;
    let ep = Endpoints { crowdcontrol: http, crowdcontrol_ws: format!("ws://127.0.0.1:{port}/"), ..Default::default() };
    // One hour left: renewed before connecting, and the new one is handed over.
    let mut c = start(Service::CrowdControl, &ep, &[], &[("token", &jwt(3_600, "j1"))]);
    let mut renewed = None;
    let a = loop {
        match c.next().await {
            Update::Secret { key, value } => renewed = Some((key, value.expose_secret().to_string())),
            Update::Activity { activity, payload } => break (activity, payload),
            _ => {}
        }
    };
    assert_eq!(renewed, Some(("token", fresh)));
    assert_eq!(log.lock().unwrap()[0].2, r#"{"jti":"j1"}"#);
    assert_eq!((a.0.kind, a.0.user.as_str(), a.0.amount.as_str()), (ActivityKind::CrowdControl, "Bo", "Spawn Creeper ×2"));
    assert_eq!((&a.1["effectId"], &a.1["game"], &a.1["duration"]), (&json!("spawn_creeper"), &json!("Minecraft"), &json!(30.0)));
    let (b, _) = c.activity().await;
    assert_eq!((b.user.as_str(), b.amount.as_str()), ("Anonymous", "Heal"), "an anonymous viewer stays anonymous");
    c.quiet(300).await;
    // "When the game has run it"; and an expired sign-in still reads the public topic.
    let mut late = start(Service::CrowdControl, &ep, &[("when", "success")], &[("token", &jwt(-60, "old"))]);
    assert_eq!(late.connected().await, "Ana");
    assert_eq!(late.activity().await.0.amount, "Spawn Creeper");
    late.quiet(300).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn crowd_control_explains_a_sign_in_that_ran_out() {
    let port = ws_server(|mut ws, _, _| async move {
        while !hear(&mut ws).await.is_null() {
            say(&mut ws, json!({ "domain": "direct", "type": "bad-request", "payload": { "message": "Unauthorized: this token has been revoked or has expired." } })).await;
        }
    })
    .await;
    let ep = Endpoints { crowdcontrol_ws: format!("ws://127.0.0.1:{port}/"), ..Default::default() };
    let mut c = start(Service::CrowdControl, &ep, &[], &[("token", &jwt(86_400, "revoked"))]);
    assert_eq!(c.failed().await, "The Crowd Control sign-in has run out. Sign in again.");
}

#[tokio::test(flavor = "multi_thread")]
async fn crowd_control_sign_in_proves_who_started_it() {
    let token = jwt(86_400, "j");
    let t2 = token.clone();
    let (base, log) = http_server(move |p, _, nth| match p {
        "POST /auth/application/code" => (200, String::new(), json!({ "code": "E2NBAAHC", "url": "http://auth.crowdcontrol.live/code/E2NBAAHC" }).to_string()),
        _ if nth == 0 => (400, String::new(), json!({ "message": "not redeemed" }).to_string()),
        _ => (200, String::new(), json!({ "token": t2 }).to_string()),
    })
    .await;
    let ep = Endpoints { crowdcontrol: base, ..Default::default() };
    let s = crowdcontrol::start_sign_in(&ep, "ccaid-x").await.unwrap();
    assert_eq!(s.url, "https://auth.crowdcontrol.live/code/E2NBAAHC");
    assert!(matches!(crowdcontrol::poll_sign_in(&ep, "ccaid-x", &s).await, Ok(SignInPoll::Pending)));
    match crowdcontrol::poll_sign_in(&ep, "ccaid-x", &s).await {
        Ok(SignInPoll::Done(t)) => assert_eq!(t.expose_secret(), token),
        r => panic!("{r:?}"),
    }
    let l = log.lock().unwrap();
    let (a, b): (Value, Value) = (serde_json::from_str(&l[0].2).unwrap(), serde_json::from_str(&l[1].2).unwrap());
    let hash = ring::digest::digest(&ring::digest::SHA256, b["codeVerifier"].as_str().unwrap().as_bytes());
    assert_eq!(a["codeChallenge"], rogue_studio_chat::common::b64url(hash.as_ref()));
}

// ---------------------------------------------------------------------- apps

#[tokio::test(flavor = "multi_thread")]
async fn streamer_bot_actions_and_events() {
    let port = ws_server(|mut ws, head, _| async move {
        let locked = head.starts_with("/locked");
        let mut hello = json!({ "request": "Hello", "timestamp": "t", "session": "s", "info": { "instanceId": "i", "name": "Streamer.bot", "version": "1.0.1" } });
        if locked {
            hello["authentication"] = json!({ "salt": "c2FsdA==", "challenge": "Y2hhbA==" });
        }
        say(&mut ws, hello).await;
        let mut open = !locked;
        loop {
            let m = hear(&mut ws).await;
            let id = m["id"].clone();
            match m["request"].as_str() {
                Some("Authenticate") => {
                    // AUTH was computed separately, with Python, for the password "pass".
                    open = m["authentication"] == AUTH;
                    say(&mut ws, json!({ "status": if open { "ok" } else { "error" }, "id": id })).await;
                }
                _ if !open => say(&mut ws, json!({ "status": "error", "error": "Authentication required", "id": id })).await,
                Some("Subscribe") => {
                    say(&mut ws, json!({ "status": "ok", "id": id, "events": m["events"] })).await;
                    say(&mut ws, json!({ "timeStamp": "t", "event": { "source": "General", "type": "Custom" }, "data": { "event": "boss", "hp": 3 } })).await;
                    say(&mut ws, json!({ "timeStamp": "t", "event": { "source": "General", "type": "Custom" }, "data": "plain words" })).await;
                }
                Some("GetActions") => say(&mut ws, json!({ "status": "ok", "id": id, "count": 1, "actions": [{ "id": "g1", "name": "Hype", "group": "None", "enabled": true, "subaction_count": 2 }] })).await,
                Some("DoAction") if m["action"]["id"] == "g1" => {
                    assert_eq!(m["args"]["who"], "Ana");
                    // The event arrives before the answer: both must be handled.
                    say(&mut ws, json!({ "timeStamp": "t", "event": { "source": "Raw", "type": "Action" }, "data": { "id": "run", "actionId": "g1", "name": "Hype", "arguments": m["args"] } })).await;
                    say(&mut ws, json!({ "status": "ok", "id": id })).await;
                }
                Some("DoAction") => say(&mut ws, json!({ "status": "error", "error": "Action not found", "id": id })).await,
                _ => return,
            }
        }
    })
    .await;
    let p = port.to_string();
    let ep = Endpoints::default();
    let mut c = start(Service::StreamerBot, &ep, &[("port", &p)], &[]);
    assert_eq!(c.connected().await, "version 1.0.1");
    for (want, field) in [("boss", "hp"), ("plain words", "text")] {
        match c.next().await {
            Update::StreamerBot { custom: true, name, data } => {
                assert_eq!(name, want);
                assert!(!data[field].is_null());
            }
            u => panic!("{u:?}"),
        }
    }
    assert_eq!(c.handle.request(Op::Catalog).await.unwrap()["actions"][0]["name"], "Hype");
    c.handle.request(Op::RunAction { id: "g1".into(), name: "Hype".into(), args: [("who".to_string(), "Ana".to_string())].into() }).await.unwrap();
    assert!(matches!(c.next().await, Update::StreamerBot { custom: false, name, .. } if name == "Hype"));
    assert_eq!(c.handle.request(Op::RunAction { id: "no".into(), name: "No".into(), args: BTreeMap::new() }).await.unwrap_err(), "Streamer.bot: Action not found.");

    let mut ok = start(Service::StreamerBot, &ep, &[("port", &p), ("endpoint", "/locked")], &[("password", "pass")]);
    ok.connected().await;
    let mut wrong = start(Service::StreamerBot, &ep, &[("port", &p), ("endpoint", "/locked")], &[("password", "nope")]);
    assert!(wrong.failed().await.contains("didn't accept the password"));
    let mut none = start(Service::StreamerBot, &ep, &[("port", &p), ("endpoint", "/locked")], &[]);
    assert!(none.failed().await.contains("asks for a password"));
}
const AUTH: &str = "GJNm1q5Xi8RkJhibWUnNb0W57i0AE5wh/hR6JAiOV5w=";

#[tokio::test(flavor = "multi_thread")]
async fn vtube_studio_asks_once_then_controls_the_model() {
    let active = Arc::new(Mutex::new(false));
    let port = ws_server(move |mut ws, _, n| {
        let active = active.clone();
        async move {
            let mut allowed = false;
            loop {
                let m = hear(&mut ws).await;
                if m.is_null() {
                    return;
                }
                assert_eq!((&m["apiName"], &m["apiVersion"]), (&json!("VTubeStudioPublicAPI"), &json!("1.0")));
                let d = &m["data"];
                let kind = m["messageType"].as_str().unwrap();
                let (out, data) = match kind {
                    "AuthenticationTokenRequest" if n == 1 => ("APIError", json!({ "errorID": 50, "message": "User has denied API access for your plugin." })),
                    "AuthenticationTokenRequest" => ("AuthenticationTokenResponse", json!({ "authenticationToken": "vts-token" })),
                    "AuthenticationRequest" => {
                        allowed = d["authenticationToken"] == "vts-token" && d["pluginName"] == "Rogue Studio";
                        ("AuthenticationResponse", json!({ "authenticated": allowed, "reason": "" }))
                    }
                    _ if !allowed => ("APIError", json!({ "errorID": 8, "message": "not authenticated" })),
                    "CurrentModelRequest" => ("CurrentModelResponse", json!({ "modelLoaded": true, "modelName": "Akari", "modelID": "m1" })),
                    "HotkeysInCurrentModelRequest" => ("HotkeysInCurrentModelResponse", json!({ "modelLoaded": true, "modelName": "Akari", "availableHotkeys": [{ "name": "", "type": "TriggerAnimation", "description": "Triggers an animation", "hotkeyID": "h1" }] })),
                    "HotkeyTriggerRequest" if d["hotkeyID"] == "h1" => ("HotkeyTriggerResponse", json!({ "hotkeyID": "h1" })),
                    "HotkeyTriggerRequest" => ("APIError", json!({ "errorID": 202, "message": "Hotkey not found." })),
                    "ExpressionStateRequest" => ("ExpressionStateResponse", json!({ "expressions": [{ "name": "angry", "file": "angry.exp3.json", "active": *active.lock().unwrap() }] })),
                    "ExpressionActivationRequest" => {
                        *active.lock().unwrap() = d["active"].as_bool().unwrap();
                        ("ExpressionActivationResponse", json!({}))
                    }
                    "AvailableModelsRequest" => ("AvailableModelsResponse", json!({ "availableModels": [{ "modelName": "Akari", "modelID": "m1" }, { "modelName": "Hijiki", "modelID": "m2" }] })),
                    "ModelLoadRequest" => ("ModelLoadResponse", json!({ "modelID": d["modelID"] })),
                    k => panic!("{k}"),
                };
                say(&mut ws, json!({ "apiName": "VTubeStudioPublicAPI", "apiVersion": "1.0", "timestamp": 1, "requestID": m["requestID"], "messageType": out, "data": data })).await;
            }
        }
    })
    .await;
    let p = port.to_string();
    let ep = Endpoints::default();
    let mut c = start(Service::VtubeStudio, &ep, &[("port", &p)], &[]);
    c.state(|s| matches!(s, State::Retrying { reason, .. } if reason.contains("press Allow"))).await;
    match c.next().await {
        Update::Secret { key: "token", value } => assert_eq!(value.expose_secret(), "vts-token"),
        u => panic!("{u:?}"),
    }
    assert_eq!(c.connected().await, "Akari");
    let cat = c.handle.request(Op::Catalog).await.unwrap();
    assert_eq!(cat["hotkeys"][0], json!({ "id": "h1", "name": "Triggers an animation", "type": "TriggerAnimation" }));
    assert_eq!((&cat["expressions"][0]["file"], &cat["models"][1]["name"]), (&json!("angry.exp3.json"), &json!("Hijiki")));
    c.handle.request(Op::Hotkey { id: "h1".into() }).await.unwrap();
    assert_eq!(c.handle.request(Op::Hotkey { id: "x".into() }).await.unwrap_err(), "VTube Studio: Hotkey not found.");
    let state = |c: &Value| c["expressions"][0]["active"].clone();
    c.handle.request(Op::Expression { file: "angry.exp3.json".into(), active: None }).await.unwrap();
    assert_eq!(state(&c.handle.request(Op::Catalog).await.unwrap()), true);
    c.handle.request(Op::Expression { file: "angry.exp3.json".into(), active: None }).await.unwrap();
    assert_eq!(state(&c.handle.request(Op::Catalog).await.unwrap()), false);
    c.handle.request(Op::Model { id: "m2".into() }).await.unwrap();

    let mut denied = start(Service::VtubeStudio, &ep, &[("port", &p)], &[]);
    assert!(denied.failed().await.contains("didn't allow"));
    let mut again = start(Service::VtubeStudio, &ep, &[("port", &p)], &[("token", "vts-token")]);
    match again.next().await {
        Update::State(State::Connecting) => {}
        u => panic!("{u:?}"),
    }
    assert!(matches!(again.next().await, Update::State(State::Connected { .. })), "the saved permission is enough");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_app_that_is_closed_is_retried() {
    let free = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port().to_string();
    let mut c = start(Service::StreamerBot, &Endpoints::default(), &[("port", &free)], &[]);
    let State::Retrying { reason, in_secs } = c.state(|s| matches!(s, State::Retrying { .. })).await else { unreachable!() };
    assert!(reason.contains("Is Streamer.bot open") && in_secs == 1, "{reason}");
    let State::Retrying { in_secs, .. } = c.state(|s| matches!(s, State::Retrying { .. })).await else { unreachable!() };
    assert_eq!(in_secs, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn discord_never_pings_unless_asked() {
    let (base, log) = http_server(|p, _, _| if p.ends_with("/gone") { (404, String::new(), "{}".into()) } else { (204, String::new(), String::new()) }).await;
    let hook = SecretString::new(format!("{base}/ok"));
    discord::post(&hook, "hi @everyone", false).await.unwrap();
    discord::post(&hook, "live! @everyone", true).await.unwrap();
    let l: Vec<Value> = log.lock().unwrap().iter().map(|(_, _, b)| serde_json::from_str(b).unwrap()).collect();
    assert_eq!((&l[0]["content"], &l[0]["allowed_mentions"]["parse"]), (&json!("hi @everyone"), &json!([])));
    assert_eq!(l[1]["allowed_mentions"]["parse"], json!(["everyone", "roles", "users"]));
    assert!(discord::post(&SecretString::new(format!("{base}/gone")), "x", false).await.unwrap_err().contains("doesn't know this webhook"));
}
