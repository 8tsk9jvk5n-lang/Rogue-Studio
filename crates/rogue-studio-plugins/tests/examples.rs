//! The bundled example plugins load and behave in the real sandbox.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rogue_studio_plugins::*;
use serde_json::{Value, json};

#[derive(Default)]
struct Mock {
    ops: Mutex<Vec<Op>>,
    logs: Mutex<Vec<String>>,
}

impl Host for Mock {
    fn op(&self, _: &str, op: Op) -> Result<Value, String> {
        let r = match &op {
            Op::GetSetting { key } => match key.as_str() {
                "command" => json!("roll"),
                "maxDice" => json!(10),
                "announce" | "toChat" => json!(true),
                "message" => json!("Drink!"),
                "minutes" => json!(30),
                _ => Value::Null,
            },
            _ => Value::Null,
        };
        self.ops.lock().unwrap().push(op);
        Ok(r)
    }
    fn http(&self, _: &str, _: HttpRequest, done: HttpDone) {
        done(Err("offline in tests".into()));
    }
    fn log(&self, _: &str, level: LogLevel, m: &str) {
        self.logs.lock().unwrap().push(format!("{level:?}: {m}"));
    }
}

fn load(name: &str) -> (PluginHandle, Arc<Mock>) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../plugins/examples").join(name);
    let pkg = Package::read(&dir).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mock = Arc::new(Mock::default());
    let h = PluginHandle::start(PluginSpec { manifest: pkg.manifest.clone(), grant: pkg.manifest.requested(), code: pkg.main_code(), limits: Limits::default() }, mock.clone());
    let until = Instant::now() + Duration::from_secs(5);
    while h.status() == Status::Starting && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(h.status(), Status::Running, "{name}: {:?}", mock.logs.lock().unwrap());
    (h, mock)
}

fn chats(m: &Mock) -> Vec<String> {
    m.ops.lock().unwrap().iter().filter_map(|o| if let Op::SendChat { text, .. } = o { Some(text.clone()) } else { None }).collect()
}

fn settle() {
    std::thread::sleep(Duration::from_millis(150));
}

#[test]
fn dice_roller() {
    let (h, m) = load("dice-roller");
    h.event("chat", json!({ "platform": "twitch", "user": "Ana", "text": "!roll 3d6" }));
    h.event("chat", json!({ "platform": "twitch", "user": "Bo", "text": "!roll banana" }));
    h.event("chat", json!({ "platform": "twitch", "user": "Cy", "text": "hello" }));
    settle();
    let c = chats(&m);
    assert_eq!(c.len(), 2, "{c:?}");
    assert!(c[0].starts_with("🎲 Ana rolled 3d6: "), "{}", c[0]);
    assert!(c[1].contains("try !roll d20"));
    let r = h.call_action("roll", json!({ "count": 1, "sides": 20 }), json!({ "user": "Streamer" })).unwrap();
    assert!(r.as_str().unwrap().starts_with("🎲 Streamer rolled 1d20: "));
}

#[test]
fn chat_poll() {
    let (h, m) = load("chat-poll");
    assert!(h.call_action("start", json!({ "question": "Next?", "options": "Only one", "seconds": 60 }), Value::Null).unwrap_err().contains("at least two"));
    h.call_action("start", json!({ "question": "Next?", "options": "Horror | Racing", "seconds": 60 }), Value::Null).unwrap();
    for (u, v) in [("a", "!vote 1"), ("b", "!vote 2"), ("c", "!vote racing"), ("a", "!vote 2"), ("d", "!vote 9")] {
        h.event("chat", json!({ "platform": "twitch", "user": u, "text": v }));
    }
    settle();
    let r = h.call_action("end", Value::Null, Value::Null).unwrap();
    assert_eq!(r, json!("Ended: Racing"));
    let ops = m.ops.lock().unwrap().clone();
    let last_widget = ops.iter().rev().find_map(|o| if let Op::WidgetSend { data, .. } = o { Some(data.clone()) } else { None }).unwrap();
    assert_eq!(last_widget["counts"], json!([0, 3]), "a changed their vote; 9 isn't a choice");
    assert!(ops.contains(&Op::Emit { trigger: "pollEnded".into(), data: json!({ "question": "Next?", "winner": "Racing", "votes": 3 }) }));
    assert!(chats(&m).iter().any(|c| c.contains("Poll closed") && c.contains("Racing")));
}

#[test]
fn hydration_and_weather_start() {
    let (h, m) = load("hydration-reminder");
    assert_eq!(h.call_action("remindNow", Value::Null, Value::Null).unwrap(), json!("Reminder 1 sent"));
    assert_eq!(chats(&m), ["Drink!"]);
    let (h, m) = load("weather");
    h.event("chat", json!({ "platform": "twitch", "user": "Ana", "text": "!weather" }));
    settle();
    assert_eq!(chats(&m), ["@Ana offline in tests"], "errors are answered politely");
    assert!(h.call_action("update", Value::Null, Value::Null).unwrap_err().contains("offline"));
}
