//! What a plugin can ask Rogue Studio to do. The app implements [`Host`];
//! the sandbox checks permissions, declarations and rate limits before any
//! request reaches it.

use std::collections::BTreeMap;

use rogue_studio_core::plugins::Permission;
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

/// A request from plugin code, already permission-checked.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    SendChat { text: String, platform: Option<String> },
    ScenesList,
    CurrentScene,
    /// Scene id or name.
    SwitchScene { scene: String },
    SourceVisible { scene: String, source: String, visible: bool },
    StartRecording,
    StopRecording,
    SaveReplay,
    GetVar { name: String },
    SetVar { name: String, value: String },
    StorageGet { key: String },
    StorageSet { key: String, value: Value },
    StorageDelete { key: String },
    StorageKeys,
    /// A setting's current value (secrets come from the keychain).
    GetSetting { key: String },
    /// A declared trigger: start workflows that use it.
    Emit { trigger: String, data: Value },
    /// Data for the plugin's own overlay widget.
    WidgetSend { widget: String, data: Value },
}

impl Op {
    /// The permission this request needs, if any.
    pub fn permission(&self) -> Option<Permission> {
        Some(match self {
            Op::SendChat { .. } => Permission::ChatSend,
            Op::ScenesList | Op::CurrentScene => Permission::ScenesRead,
            Op::SwitchScene { .. } | Op::SourceVisible { .. } => Permission::ScenesControl,
            Op::StartRecording | Op::StopRecording | Op::SaveReplay => Permission::RecordingControl,
            Op::GetVar { .. } => Permission::VariablesRead,
            Op::SetVar { .. } => Permission::VariablesWrite,
            Op::WidgetSend { .. } => Permission::OverlaysSend,
            Op::StorageGet { .. } | Op::StorageSet { .. } | Op::StorageDelete { .. } | Op::StorageKeys | Op::GetSetting { .. } | Op::Emit { .. } => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HttpRequest {
    pub url: String,
    pub method: String,
    pub headers: BTreeMap<String, String>,
    pub body: Option<String>,
    /// Hosts the response may come from (redirects to others are refused).
    pub allowed_hosts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: String,
}

pub type HttpDone = Box<dyn FnOnce(Result<HttpResponse, String>) + Send>;

/// Implemented by the app. Calls come from plugin threads.
pub trait Host: Send + Sync + 'static {
    fn op(&self, plugin: &str, op: Op) -> Result<Value, String>;
    /// Performs the request off the plugin's thread and calls `done`.
    fn http(&self, plugin: &str, req: HttpRequest, done: HttpDone);
    fn log(&self, plugin: &str, level: LogLevel, message: &str);
}
