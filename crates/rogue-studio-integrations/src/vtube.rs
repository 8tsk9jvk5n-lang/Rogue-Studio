//! VTube Studio through its plugin API (github.com/DenchiSoft/VTubeStudio):
//! hotkeys, expressions and models. VTube Studio asks the user once whether
//! Rogue Studio may connect.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rogue_studio_chat::common::Ws;
use rogue_studio_core::secrets::SecretString;
use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::{End, Link, Op, Request, Requests, Update, clip, dial, locked, next_json, send_json, text};

const WHAT: &str = "VTube Studio";
const PLUGIN: &str = "Rogue Studio";
const DEVELOPER: &str = "Rogue Studio contributors";
/// The error VTube Studio gives when the user presses Deny.
const DENIED: i64 = 50;

fn message(id: &str, kind: &str, data: Value) -> Value {
    json!({ "apiName": "VTubeStudioPublicAPI", "apiVersion": "1.0", "requestID": id, "messageType": kind, "data": data })
}

pub(crate) async fn session(url: String, token: Arc<Mutex<Option<SecretString>>>, requests: Requests, link: Link) -> End {
    match run(&url, &token, &requests, &link).await {
        Err(e) => e,
        Ok(()) => End::Retry("VTube Studio closed the connection.".into()),
    }
}

/// Sends one request and waits for its answer (only during setup).
async fn call(ws: &mut Ws, kind: &str, data: Value, wait: Duration) -> Result<Value, End> {
    let id = uuid::Uuid::new_v4().simple().to_string();
    send_json(ws, &message(&id, kind, data)).await?;
    let answer = async {
        loop {
            let v = next_json(ws, WHAT).await?;
            if v["requestID"] == id.as_str() {
                return Ok(v);
            }
        }
    };
    tokio::time::timeout(wait, answer).await.unwrap_or_else(|_| Err(End::Retry("VTube Studio didn't answer.".into())))
}

async fn run(url: &str, token: &Mutex<Option<SecretString>>, requests: &Requests, link: &Link) -> Result<(), End> {
    let mut ws = dial(url, WHAT).await.map_err(|e| End::Retry(format!("{} Is VTube Studio open, with its plugin API turned on?", e.message)))?;
    let saved = locked(token).as_ref().map(|t| t.expose_secret().to_string());
    let mut signed_in = false;
    if let Some(t) = saved {
        let v = call(&mut ws, "AuthenticationRequest", json!({ "pluginName": PLUGIN, "pluginDeveloper": DEVELOPER, "authenticationToken": t }), Duration::from_secs(15)).await?;
        signed_in = v["data"]["authenticated"] == true;
    }
    if !signed_in {
        link.send(Update::State(crate::State::Retrying { reason: "Look at VTube Studio and press Allow.".into(), in_secs: 0 }));
        // The user has to find the window and answer.
        let v = call(&mut ws, "AuthenticationTokenRequest", json!({ "pluginName": PLUGIN, "pluginDeveloper": DEVELOPER }), Duration::from_secs(300)).await?;
        let Some(t) = v["data"]["authenticationToken"].as_str() else {
            return Err(End::Fatal(if v["data"]["errorID"] == DENIED { "VTube Studio didn't allow the connection. Turn this off and on to be asked again.".into() } else { problem(&v) }));
        };
        let t = t.to_string();
        let v = call(&mut ws, "AuthenticationRequest", json!({ "pluginName": PLUGIN, "pluginDeveloper": DEVELOPER, "authenticationToken": t }), Duration::from_secs(15)).await?;
        if v["data"]["authenticated"] != true {
            return Err(End::Fatal("VTube Studio didn't accept its own permission. Turn this off and on to try again.".into()));
        }
        *locked(token) = Some(SecretString::new(t.clone()));
        link.send(Update::Secret { key: "token", value: SecretString::new(t) });
    }
    let model = call(&mut ws, "CurrentModelRequest", json!({}), Duration::from_secs(15)).await?;
    link.connected(text(&model["data"]["modelName"]));

    let mut requests = requests.lock().await;
    let mut waiting: HashMap<String, Step> = HashMap::new();
    loop {
        tokio::select! {
            r = requests.recv() => {
                let Some(Request { op, reply }) = r else { return Ok(()) };
                let step = match op {
                    Op::Catalog => Step { ask: vec![("ExpressionStateRequest", json!({ "details": false })), ("AvailableModelsRequest", json!({}))], got: json!({}), reply, then: Then::Collect },
                    Op::Hotkey { .. } | Op::Model { .. } | Op::Expression { active: Some(_), .. } => Step { ask: vec![], got: Value::Null, reply, then: Then::Done },
                    Op::Expression { ref file, active: None } => Step { ask: vec![], got: Value::Null, reply, then: Then::Flip(file.clone()) },
                    Op::RunAction { .. } => {
                        let _ = reply.send(Err("VTube Studio can't do that.".into()));
                        continue;
                    }
                };
                let (kind, data) = match op {
                    Op::Catalog => ("HotkeysInCurrentModelRequest", json!({})),
                    Op::Hotkey { id } => ("HotkeyTriggerRequest", json!({ "hotkeyID": id })),
                    Op::Model { id } => ("ModelLoadRequest", json!({ "modelID": id })),
                    Op::Expression { file, active: Some(on) } => ("ExpressionActivationRequest", json!({ "expressionFile": file, "active": on })),
                    Op::Expression { file, active: None } => ("ExpressionStateRequest", json!({ "details": false, "expressionFile": file })),
                    Op::RunAction { .. } => unreachable!("answered above"),
                };
                waiting.retain(|_, s| !s.reply.is_closed());
                ask(&mut ws, &mut waiting, step, kind, data).await?;
            }
            m = next_json(&mut ws, WHAT) => {
                let m = m?;
                let Some(mut step) = m["requestID"].as_str().and_then(|id| waiting.remove(id)) else { continue };
                if m["messageType"] == "APIError" {
                    let _ = step.reply.send(Err(format!("VTube Studio: {}", problem(&m))));
                    continue;
                }
                match std::mem::replace(&mut step.then, Then::Done) {
                    Then::Done => {
                        let _ = step.reply.send(Ok(Value::Null));
                    }
                    Then::Flip(file) => {
                        let on = m["data"]["expressions"].as_array().and_then(|a| a.first()).is_some_and(|e| e["active"] == true);
                        ask(&mut ws, &mut waiting, step, "ExpressionActivationRequest", json!({ "expressionFile": file, "active": !on })).await?;
                    }
                    Then::Collect => {
                        collect(&mut step.got, &m);
                        match step.ask.pop() {
                            Some((kind, data)) => {
                                step.then = Then::Collect;
                                ask(&mut ws, &mut waiting, step, kind, data).await?;
                            }
                            None => {
                                let _ = step.reply.send(Ok(step.got));
                            }
                        }
                    }
                }
            }
        }
    }
}

enum Then {
    Done,
    /// Got the expression's state: now set the opposite.
    Flip(String),
    Collect,
}

struct Step {
    /// Requests still to make, last first.
    ask: Vec<(&'static str, Value)>,
    got: Value,
    reply: oneshot::Sender<Result<Value, String>>,
    then: Then,
}

async fn ask(ws: &mut Ws, waiting: &mut HashMap<String, Step>, step: Step, kind: &str, data: Value) -> Result<(), End> {
    let id = uuid::Uuid::new_v4().simple().to_string();
    waiting.insert(id.clone(), step);
    send_json(ws, &message(&id, kind, data)).await
}

fn problem(v: &Value) -> String {
    clip(v["data"]["message"].as_str().unwrap_or("it refused the request."), 300)
}

fn collect(got: &mut Value, m: &Value) {
    let list = |v: &Value, f: &dyn Fn(&Value) -> Value| Value::Array(v.as_array().into_iter().flatten().map(f).collect());
    let d = &m["data"];
    match m["messageType"].as_str() {
        Some("HotkeysInCurrentModelResponse") => {
            got["model"] = d["modelName"].clone();
            got["hotkeys"] = list(&d["availableHotkeys"], &|h| json!({ "id": h["hotkeyID"], "name": if text(&h["name"]).is_empty() { h["description"].clone() } else { h["name"].clone() }, "type": h["type"] }));
        }
        Some("ExpressionStateResponse") => got["expressions"] = list(&d["expressions"], &|e| json!({ "file": e["file"], "name": e["name"], "active": e["active"] })),
        Some("AvailableModelsResponse") => got["models"] = list(&d["availableModels"], &|e| json!({ "id": e["modelID"], "name": e["modelName"] })),
        _ => {}
    }
}
