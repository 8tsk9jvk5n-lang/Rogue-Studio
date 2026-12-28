//! The plugin sandbox: API, permissions, limits and escape attempts.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rogue_studio_core::plugins::{Grant, Manifest, Permission};
use rogue_studio_plugins::*;
use serde_json::{Value, json};

#[derive(Default)]
struct Mock {
    ops: Mutex<Vec<Op>>,
    logs: Mutex<Vec<(LogLevel, String)>>,
    http: Mutex<Vec<HttpRequest>>,
}

impl Host for Mock {
    fn op(&self, _plugin: &str, op: Op) -> Result<Value, String> {
        let reply = match &op {
            Op::ScenesList => json!([{ "id": "s1", "name": "Game" }]),
            Op::GetVar { .. } => json!("7"),
            Op::StorageGet { .. } => json!({ "n": 1 }),
            Op::GetSetting { key } => json!(format!("value-of-{key}")),
            _ => Value::Null,
        };
        self.ops.lock().unwrap().push(op);
        Ok(reply)
    }
    fn http(&self, _plugin: &str, req: HttpRequest, done: HttpDone) {
        self.http.lock().unwrap().push(req.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            done(Ok(HttpResponse { status: 200, headers: Default::default(), body: format!("{{\"echo\":\"{}\"}}", req.url) }));
        });
    }
    fn log(&self, _plugin: &str, level: LogLevel, message: &str) {
        self.logs.lock().unwrap().push((level, message.to_string()));
    }
}

impl Mock {
    fn ops(&self) -> Vec<Op> {
        self.ops.lock().unwrap().clone()
    }
    fn errors(&self) -> String {
        self.logs.lock().unwrap().iter().filter(|(l, _)| *l == LogLevel::Error).map(|(_, m)| m.clone()).collect::<Vec<_>>().join("\n")
    }
    fn infos(&self) -> Vec<String> {
        self.logs.lock().unwrap().iter().filter(|(l, _)| *l == LogLevel::Info).map(|(_, m)| m.clone()).collect()
    }
}

fn manifest() -> Manifest {
    Manifest::parse(
        json!({
            "id": "com.test.p", "name": "Test", "version": "1.0.0",
            "permissions": ["events:chat", "chat:send", "network", "overlays:send"],
            "network": ["api.example.org"],
            "settings": [{ "key": "token", "label": "Token", "type": "secret" }],
            "actions": [{ "id": "add", "label": "Add" }, { "id": "boom", "label": "Boom" }, { "id": "hang", "label": "Hang" }, { "id": "unregistered", "label": "U" }],
            "triggers": [{ "id": "ping", "label": "Ping" }],
            "widgets": [{ "id": "w", "name": "W", "html": "w.html" }]
        })
        .to_string()
        .as_bytes(),
    )
    .unwrap()
}

fn start_with(code: &str, grant: Grant, limits: Limits) -> (PluginHandle, Arc<Mock>) {
    let mock = Arc::new(Mock::default());
    let h = PluginHandle::start(PluginSpec { manifest: manifest(), grant, code: code.into(), limits }, mock.clone());
    wait(|| h.status() != Status::Starting);
    (h, mock)
}

fn start(code: &str) -> (PluginHandle, Arc<Mock>) {
    start_with(code, manifest().requested(), Limits::default())
}

fn wait(mut f: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(Instant::now() < until, "timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn reacts_to_chat_with_permission() {
    let (h, mock) = start(r#"rogue.on("chat", (m) => { if (m.text === "!hi") rogue.chat.send(`Hi ${m.user}!`); });"#);
    assert_eq!(h.status(), Status::Running);
    assert!(h.subscribed("chat") && !h.subscribed("alert"));
    h.event("chat", json!({ "user": "Ana", "text": "!hi" }));
    h.event("chat", json!({ "user": "Bo", "text": "hello" }));
    h.event("alert", json!({ "kind": "raid" })); // not subscribed: never delivered
    wait(|| !mock.ops().is_empty());
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(mock.ops(), [Op::SendChat { text: "Hi Ana!".into(), platform: None }]);
    h.stop();
}

#[test]
fn permissions_are_enforced() {
    let grant = Grant { permissions: vec![Permission::EventsChat], network: vec![] };
    let (h, mock) = start_with(
        r#"
        rogue.on("chat", () => {
          try { rogue.chat.send("x"); } catch (e) { rogue.log("denied: " + e.message); }
          try { rogue.scenes.switchTo("Game"); } catch (e) { rogue.log("denied: " + e.message); }
        });"#,
        grant,
        Limits::default(),
    );
    h.event("chat", json!({}));
    wait(|| mock.infos().len() >= 2);
    let infos = mock.infos().join("\n");
    assert!(infos.contains("wasn't allowed \"chat:send\""), "{infos}");
    assert!(infos.contains("wasn't allowed \"scenes:control\""), "{infos}");
    assert!(mock.ops().is_empty(), "nothing reached the app");
    // Subscribing to an event without its permission fails at start.
    let (h2, mock2) = start_with(r#"rogue.on("alert", () => {});"#, Grant::default(), Limits::default());
    assert!(matches!(h2.status(), Status::Failed(_)));
    assert!(mock2.errors().contains("events:alerts"), "{}", mock2.errors());
    h.stop();
}

#[test]
fn no_way_out_of_the_sandbox() {
    let (h, mock) = start(
        r#"
        const g = Function("return this")();
        const found = ["require", "process", "std", "os", "fetch", "XMLHttpRequest", "WebSocket", "__host", "Deno", "Bun", "importScripts"]
          .filter((n) => typeof g[n] !== "undefined");
        let frozen = false;
        try { rogue.chat = null; } catch (e) {}
        frozen = Object.isFrozen(rogue) && rogue.chat !== null;
        let imported = "no";
        import("os").then(() => { imported = "yes"; }, () => { imported = "refused"; });
        rogue.on("chat", () => rogue.log(JSON.stringify({ found, frozen, imported })));
        "#,
    );
    assert_eq!(h.status(), Status::Running, "{}", mock.errors());
    h.event("chat", json!({}));
    wait(|| !mock.infos().is_empty());
    let r: Value = serde_json::from_str(&mock.infos()[0]).unwrap();
    assert_eq!(r, json!({ "found": [], "frozen": true, "imported": "refused" }));
    h.stop();
}

#[test]
fn runaway_code_is_stopped() {
    let limits = Limits { call_time: Duration::from_millis(50), start_time: Duration::from_millis(200), max_strikes: 2, ..Limits::default() };
    // At start.
    let (h, mock) = start_with("while (true) {}", Grant::default(), limits.clone());
    assert!(matches!(h.status(), Status::Failed(ref m) if m.contains("to start")), "{:?}", h.status());
    assert!(mock.errors().contains("took longer"));
    // In a handler: once is logged, twice stops the plugin.
    let (h, mock) = start_with(r#"rogue.on("chat", () => { for (;;) {} });"#, manifest().requested(), limits);
    h.event("chat", json!({}));
    wait(|| mock.errors().contains("took longer"));
    assert_eq!(h.status(), Status::Running);
    h.event("chat", json!({}));
    wait(|| matches!(h.status(), Status::Failed(_)));
    // A promise loop counts too.
    let (h, mock) = start_with(
        r#"rogue.on("chat", () => { const spin = () => Promise.resolve().then(spin); spin(); });"#,
        manifest().requested(),
        Limits { call_time: Duration::from_millis(50), ..Limits::default() },
    );
    h.event("chat", json!({}));
    wait(|| mock.errors().contains("took longer"));
}

#[test]
fn memory_is_capped() {
    let limits = Limits { memory_bytes: 8 * 1024 * 1024, call_time: Duration::from_secs(5), ..Limits::default() };
    let (h, mock) = start_with(
        r#"rogue.on("chat", () => { const a = []; for (;;) a.push("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx" + a.length); });
           rogue.on("settingsChanged", () => rogue.log("still alive"));"#,
        manifest().requested(),
        limits,
    );
    h.event("chat", json!({}));
    wait(|| mock.errors().to_lowercase().contains("memory"));
    h.settings_changed();
    wait(|| mock.infos().iter().any(|m| m == "still alive"));
    h.stop();
}

#[test]
fn timers_and_triggers() {
    let limits = Limits { min_interval: Duration::from_millis(30), ..Limits::default() };
    let (h, mock) = start_with(
        r#"
        setTimeout((x) => rogue.emit("ping", { x }), 20, 5);
        let n = 0;
        const t = setInterval(() => { n++; rogue.emit("ping", { n }); if (n === 3) clearInterval(t); }, 1);
        try { rogue.emit("nope", {}); } catch (e) { rogue.log(e.message); }
        try { rogue.widgets.send("nope", {}); } catch (e) { rogue.log(e.message); }
        "#,
        manifest().requested(),
        limits,
    );
    wait(|| mock.ops().len() >= 4);
    std::thread::sleep(Duration::from_millis(150));
    let ops = mock.ops();
    assert_eq!(ops.len(), 4, "interval stopped after 3: {ops:?}");
    assert!(ops.contains(&Op::Emit { trigger: "ping".into(), data: json!({ "x": 5 }) }));
    assert!(ops.contains(&Op::Emit { trigger: "ping".into(), data: json!({ "n": 3 }) }));
    let infos = mock.infos().join("\n");
    assert!(infos.contains("\"nope\" isn't declared in plugin.json \"triggers\""), "{infos}");
    assert!(infos.contains("\"nope\" isn't declared in plugin.json \"widgets\""), "{infos}");
    h.stop();
}

#[test]
fn actions() {
    let limits = Limits { action_time: Duration::from_millis(300), ..Limits::default() };
    let (h, mock) = start_with(
        r#"
        rogue.action("add", async (p, ctx) => ({ sum: p.a + p.b, user: ctx.event.user }));
        rogue.action("boom", () => { throw new Error("no dice"); });
        rogue.action("hang", () => new Promise(() => {}));
        try { rogue.action("undeclared", () => 1); } catch (e) { rogue.log(e.message); }
        "#,
        manifest().requested(),
        limits,
    );
    assert_eq!(h.call_action("add", json!({ "a": 2, "b": 3 }), json!({ "user": "Ana" })), Ok(json!({ "sum": 5, "user": "Ana" })));
    assert_eq!(h.call_action("boom", json!({}), Value::Null), Err("no dice".into()));
    assert!(h.call_action("hang", json!({}), Value::Null).unwrap_err().contains("in time"));
    assert!(h.call_action("unregistered", json!({}), Value::Null).unwrap_err().contains("didn't register"));
    assert!(h.call_action("missing", json!({}), Value::Null).unwrap_err().contains("no action"));
    assert!(mock.infos().join("\n").contains("\"undeclared\" isn't declared"));
    h.stop();
}

#[test]
fn http_only_to_approved_hosts() {
    let (h, mock) = start(
        r#"
        rogue.on("chat", async () => {
          const r = await rogue.http.fetch("https://api.example.org/v1?q=1", { headers: { "X-Key": "abc" } });
          rogue.log("got " + r.status + " " + r.json().echo);
          try { await rogue.http.fetch("https://evil.example.com/steal"); } catch (e) { rogue.log("refused: " + e.message); }
          try { await rogue.http.fetch("http://api.example.org/"); } catch (e) { rogue.log("refused: " + e.message); }
          try { await rogue.http.fetch("https://api.example.org/", { headers: { Cookie: "x" } }); } catch (e) { rogue.log("refused: " + e.message); }
        });"#,
    );
    h.event("chat", json!({}));
    wait(|| mock.infos().len() >= 4);
    let infos = mock.infos();
    assert_eq!(infos[0], "got 200 https://api.example.org/v1?q=1");
    assert!(infos[1].contains("\"evil.example.com\" isn't one of the hosts"), "{infos:?}");
    assert!(infos[2].contains("Only https://"), "{infos:?}");
    assert!(infos[3].contains("\"Cookie\" can't be set"), "{infos:?}");
    let reqs = mock.http.lock().unwrap().clone();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].headers.get("X-Key").map(String::as_str), Some("abc"));
    assert_eq!(reqs[0].allowed_hosts, ["api.example.org"]);
    h.stop();
}

#[test]
fn urls() {
    let g = Grant { permissions: vec![Permission::Network], network: vec!["api.example.org".into()] };
    assert_eq!(check_url("https://API.example.org/x", &g, false), Ok("api.example.org".into()));
    assert!(check_url("https://api.example.org:443/", &g, false).is_ok());
    assert!(check_url("https://api.example.org:8443/", &g, false).is_err());
    assert!(check_url("https://user:pw@api.example.org/", &g, false).is_err());
    assert!(check_url("https://api.example.org@evil.com/", &g, false).is_err());
    assert!(check_url("https://evil.com/?h=api.example.org", &g, false).is_err());
    assert!(check_url("ftp://api.example.org/", &g, false).is_err());
    assert!(check_url("http://127.0.0.1:8080/", &g, false).is_err());
    assert!(check_url("http://127.0.0.1:8080/", &g, true).is_ok(), "test mode only");
    assert!(check_url("https://api.example.org/", &Grant { permissions: vec![], network: vec!["api.example.org".into()] }, false).is_err());
}

#[test]
fn rate_limits_and_host_data() {
    let (h, mock) = start(
        r#"
        rogue.on("chat", () => {
          let sent = 0, refused = "";
          for (let i = 0; i < 25; i++) { try { rogue.chat.send("m" + i); sent++; } catch (e) { refused = e.message; } }
          rogue.log(JSON.stringify({ sent, refused, setting: rogue.settings.get("token"), stored: rogue.storage.get("k") }));
          try { rogue.settings.get("nope"); } catch (e) { rogue.log(e.message); }
        });"#,
    );
    h.event("chat", json!({}));
    wait(|| mock.infos().len() >= 2);
    let r: Value = serde_json::from_str(&mock.infos()[0]).unwrap();
    assert_eq!(r["sent"], 20);
    assert!(r["refused"].as_str().unwrap().contains("at most 20 chat calls a minute"));
    assert_eq!(r["setting"], "value-of-token");
    assert_eq!(r["stored"], json!({ "n": 1 }));
    assert!(mock.infos()[1].contains("isn't a setting"));
    h.stop();
}

#[test]
fn errors_are_logged_and_the_plugin_keeps_running() {
    let (h, mock) = start(
        r#"
        rogue.on("chat", (m) => { if (m.bad) throw new Error("handler broke"); rogue.log("ok"); });
        rogue.on("chat", async () => { await null; throw new Error("async broke"); });
        console.warn("warned", { a: 1 });
        "#,
    );
    h.event("chat", json!({ "bad": true }));
    wait(|| mock.errors().contains("async broke"));
    assert!(mock.errors().contains("handler broke"));
    h.event("chat", json!({ "bad": false }));
    wait(|| mock.infos().iter().any(|m| m == "ok"));
    assert!(mock.logs.lock().unwrap().iter().any(|(l, m)| *l == LogLevel::Warn && m == "warned {\"a\":1}"));
    assert_eq!(h.status(), Status::Running);
    h.stop();
}

#[test]
fn syntax_errors_fail_the_start() {
    let (h, mock) = start("this is not javascript");
    assert!(matches!(h.status(), Status::Failed(_)));
    assert!(mock.errors().contains("SyntaxError") || mock.errors().contains("expecting"), "{}", mock.errors());
}
