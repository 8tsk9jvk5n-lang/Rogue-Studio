//! Plugins in the app: install, start and stop them, deliver events, carry
//! out their (permission-checked) requests, and run their automation steps.
//! The sandbox itself is `rogue_studio_plugins`.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use rogue_studio_core::automation::{self as auto, Event, EventKind};
use rogue_studio_core::plugins::{self as core, FieldKind, Grant, InstalledPlugin, Manifest};
use rogue_studio_core::secrets::{SecretKey, SecretString};
use rogue_studio_core::{CoreError, now_millis, scenes};
use rogue_studio_plugins::{Host, HttpDone, HttpRequest, HttpResponse, Limits, LogLevel, Op, Package, PluginHandle, PluginSpec, Status};
use serde::Serialize;
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;

type CmdResult<T> = Result<T, rogue_studio_core::error::ErrorPayload>;
const LOG_CAP: usize = 300;

fn payload(e: CoreError) -> rogue_studio_core::error::ErrorPayload {
    rogue_studio_core::error::ErrorPayload::from(&e)
}

fn err(msg: impl Into<String>) -> rogue_studio_core::error::ErrorPayload {
    payload(CoreError::validation(msg.into()))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub at: i64,
    pub level: LogLevel,
    pub message: String,
}

#[derive(Default)]
pub struct PluginsState {
    running: Mutex<HashMap<String, Arc<PluginHandle>>>,
    logs: Mutex<HashMap<String, VecDeque<LogLine>>>,
    /// The last package inspected, so install uses exactly what was shown.
    inspected: Mutex<Option<Package>>,
}

impl PluginsState {
    fn running(&self) -> MutexGuard<'_, HashMap<String, Arc<PluginHandle>>> {
        self.running.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn handle(&self, id: &str) -> Option<Arc<PluginHandle>> {
        self.running().get(id).cloned()
    }
}

fn plugins_dir(app: &AppHandle) -> Option<PathBuf> {
    crate::data_dir(app).ok().map(|d| d.join("plugins"))
}

/// Bundled example plugins (folders).
fn examples_dir(app: &AppHandle) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(r) = app.path().resource_dir() {
        candidates.push(r.join("plugins"));
    }
    if cfg!(debug_assertions) {
        candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../plugins/examples"));
    }
    candidates.into_iter().find(|d| d.is_dir())
}

fn secret_key(plugin: &str, key: &str) -> SecretKey {
    SecretKey::new(format!("plugin/{plugin}/{key}")).expect("valid secret key")
}

// ------------------------------------------------------------------ host

struct AppHost {
    app: AppHandle,
}

fn log_line(app: &AppHandle, plugin: &str, level: LogLevel, message: &str) {
    let line = LogLine { at: now_millis(), level, message: message.to_string() };
    match level {
        LogLevel::Error => tracing::warn!(plugin, "{message}"),
        _ => tracing::debug!(plugin, "{message}"),
    }
    if let Some(p) = app.try_state::<PluginsState>() {
        let mut logs = p.logs.lock().unwrap_or_else(|e| e.into_inner());
        let q = logs.entry(plugin.to_string()).or_default();
        q.push_back(line.clone());
        while q.len() > LOG_CAP {
            q.pop_front();
        }
    }
    let _ = app.emit("plugin-log", json!({ "plugin": plugin, "line": line }));
}

fn find_scene<'a>(c: &'a scenes::Collection, scene: &str) -> Result<&'a scenes::Scene, String> {
    c.scenes
        .iter()
        .find(|s| s.id == scene)
        .or_else(|| c.scenes.iter().find(|s| s.name.eq_ignore_ascii_case(scene)))
        .ok_or_else(|| format!("There's no scene called \"{scene}\"."))
}

impl Host for AppHost {
    fn op(&self, plugin: &str, op: Op) -> Result<Value, String> {
        let app = &self.app;
        let state = app.state::<AppState>();
        match op {
            Op::SendChat { text, platform } => {
                let sent = crate::bot::say_from_automation(app, platform.as_deref(), &text)?;
                Ok(json!(sent))
            }
            Op::ScenesList => {
                let s = crate::commands::scenes_state_with(&state, false, false).map_err(|e| e.message)?;
                Ok(Value::Array(
                    s.collection
                        .scenes
                        .iter()
                        .map(|sc| json!({ "id": sc.id, "name": sc.name, "live": sc.id == s.active_scene_id, "sources": sc.items.iter().map(|i| json!({ "id": i.id, "name": i.name, "visible": i.visible })).collect::<Vec<_>>() }))
                        .collect(),
                ))
            }
            Op::CurrentScene => {
                let s = crate::commands::scenes_state_with(&state, false, false).map_err(|e| e.message)?;
                Ok(s.collection.scenes.iter().find(|sc| sc.id == s.active_scene_id).map(|sc| json!({ "id": sc.id, "name": sc.name })).unwrap_or(Value::Null))
            }
            Op::SwitchScene { scene } => {
                let s = crate::commands::scenes_state_with(&state, false, false).map_err(|e| e.message)?;
                let id = find_scene(&s.collection, &scene)?.id.clone();
                state.with_db(|db| scenes::set_active_scene(db.conn(), &id)).map_err(|e| e.message)?;
                crate::commands::scenes_state_with(&state, true, true).map_err(|e| e.message)?;
                crate::automation::scene_changed(app, &id, None);
                Ok(Value::Null)
            }
            Op::SourceVisible { scene, source, visible } => {
                let s = crate::commands::scenes_state_with(&state, false, false).map_err(|e| e.message)?;
                let sc = find_scene(&s.collection, &scene)?;
                let item = sc
                    .items
                    .iter()
                    .find(|i| i.id == source)
                    .or_else(|| sc.items.iter().find(|i| i.name.eq_ignore_ascii_case(&source)))
                    .ok_or_else(|| format!("\"{}\" has no source called \"{source}\".", sc.name))?;
                state
                    .with_db(|db| scenes::update_item(db.conn(), &item.id, scenes::ItemPatch { visible: Some(visible), ..Default::default() }))
                    .map_err(|e| e.message)?;
                let active = sc.id == s.active_scene_id;
                crate::commands::scenes_state_with(&state, active, false).map_err(|e| e.message)?;
                let _ = app.emit("scenes-changed", ());
                Ok(Value::Null)
            }
            Op::StartRecording => {
                crate::commands::start_recording_now(&state).map_err(|e| e.message)?;
                crate::automation::emit(app, Event::new(EventKind::RecordingStarted));
                Ok(Value::Null)
            }
            Op::StopRecording => {
                crate::commands::stop_recording_now(&state).map_err(|e| e.message)?;
                crate::automation::emit(app, Event::new(EventKind::RecordingStopped));
                Ok(Value::Null)
            }
            Op::SaveReplay => state.engine().save_replay().map(|_| Value::Null).map_err(|e| e.to_string()),
            Op::GetVar { name } => {
                let vars = state.with_db(|db| auto::vars(db.conn())).map_err(|e| e.message)?;
                Ok(vars.iter().find(|(k, _)| k.eq_ignore_ascii_case(&name)).map(|(_, v)| json!(v)).unwrap_or(Value::Null))
            }
            Op::SetVar { name, value } => {
                if value.chars().count() > 200 {
                    return Err("Variable values are limited to 200 characters.".into());
                }
                state.with_db(|db| auto::set_var(db.conn(), &name, &value)).map_err(|e| e.message)?;
                crate::automation::publish_vars(app);
                Ok(Value::Null)
            }
            Op::StorageGet { key } => state.with_db(|db| core::storage_get(db.conn(), plugin, &key)).map(|v| v.unwrap_or(Value::Null)).map_err(|e| e.message),
            Op::StorageSet { key, value } => state.with_db(|db| core::storage_set(db.conn(), plugin, &key, &value)).map(|_| Value::Null).map_err(|e| e.message),
            Op::StorageDelete { key } => state.with_db(|db| core::storage_delete(db.conn(), plugin, &key)).map(|_| Value::Null).map_err(|e| e.message),
            Op::StorageKeys => state.with_db(|db| core::storage_keys(db.conn(), plugin)).map(|k| json!(k)).map_err(|e| e.message),
            Op::GetSetting { key } => {
                let p = state.with_db(|db| core::get(db.conn(), plugin)).map_err(|e| e.message)?;
                let field = p.manifest.settings.iter().find(|f| f.key == key).ok_or("Unknown setting.")?;
                if field.kind == FieldKind::Secret {
                    return Ok(state.secrets.get(&secret_key(plugin, &key)).ok().flatten().map(|s| json!(s.expose_secret())).unwrap_or(Value::Null));
                }
                Ok(p.settings.get(&key).cloned().unwrap_or(Value::Null))
            }
            Op::Emit { trigger, data } => {
                let mut ev = Event::new(EventKind::Plugin(plugin.to_string(), trigger));
                ev.payload = data;
                crate::automation::emit(app, ev);
                Ok(Value::Null)
            }
            Op::WidgetSend { widget, data } => {
                if let Some(hub) = app.try_state::<crate::overlays::OverlayHub>() {
                    hub.plugin_data(plugin, &widget, data);
                }
                Ok(Value::Null)
            }
        }
    }

    fn http(&self, _plugin: &str, req: HttpRequest, done: HttpDone) {
        let allow_loopback = test_http();
        tauri::async_runtime::spawn(async move {
            let r = rogue_studio_chat::guarded_http::fetch(rogue_studio_chat::guarded_http::GuardedRequest {
                url: req.url,
                method: req.method,
                headers: req.headers,
                body: req.body,
                allowed_hosts: req.allowed_hosts,
                allow_loopback,
            })
            .await
            .map(|r| HttpResponse { status: r.status, headers: r.headers, body: r.body });
            done(r);
        });
    }

    fn log(&self, plugin: &str, level: LogLevel, message: &str) {
        log_line(&self.app, plugin, level, message);
    }
}

/// Development and tests only: lets plugins reach http://127.0.0.1.
fn test_http() -> bool {
    std::env::var_os("ROGUE_PLUGIN_TEST_HTTP").is_some_and(|v| v == "1")
}

// ------------------------------------------------------------------ lifecycle

pub fn init(app: &AppHandle) {
    let state = app.state::<AppState>();
    let plugins = state.with_db(|db| core::list(db.conn())).unwrap_or_default();
    for p in plugins.into_iter().filter(|p| p.enabled) {
        start(app, &p);
    }
}

fn start(app: &AppHandle, p: &InstalledPlugin) {
    let Some(ps) = app.try_state::<PluginsState>() else { return };
    stop(app, &p.manifest.id);
    let Some(dir) = plugins_dir(app).map(|d| d.join(&p.manifest.id)) else { return };
    let code = match std::fs::read_to_string(dir.join(&p.manifest.main)) {
        Ok(c) => c,
        Err(e) => {
            log_line(app, &p.manifest.id, LogLevel::Error, &format!("The plugin's files are missing ({e}); install it again."));
            return;
        }
    };
    let limits = Limits { allow_loopback_http: test_http(), ..Limits::default() };
    let spec = PluginSpec { manifest: p.manifest.clone(), grant: p.grant.clone(), code, limits };
    let handle = PluginHandle::start(spec, Arc::new(AppHost { app: app.clone() }));
    log_line(app, &p.manifest.id, LogLevel::Info, &format!("Started {} {}.", p.manifest.name, p.manifest.version));
    ps.running().insert(p.manifest.id.clone(), Arc::new(handle));
}

fn stop(app: &AppHandle, id: &str) {
    let Some(ps) = app.try_state::<PluginsState>() else { return };
    let old = ps.running().remove(id);
    if let Some(h) = old {
        // The thread joins when the last reference goes; do it off the caller.
        std::thread::spawn(move || drop(h));
        log_line(app, id, LogLevel::Info, "Stopped.");
    }
}

/// Delivers an app event to plugins that subscribed (with permission).
pub fn forward(app: &AppHandle, ev: &Event) {
    let Some(ps) = app.try_state::<PluginsState>() else { return };
    let (kind, data) = match &ev.kind {
        Some(EventKind::Chat) => ("chat", json!({ "platform": ev.platform, "user": ev.user, "text": ev.message, "role": ev.role })),
        Some(EventKind::Activity(k)) => ("alert", json!({ "kind": k, "platform": ev.platform, "user": ev.user, "amount": ev.amount, "message": ev.message })),
        Some(EventKind::StreamStarted) => ("streamStarted", json!({})),
        Some(EventKind::StreamStopped) => ("streamStopped", json!({})),
        Some(EventKind::RecordingStarted) => ("recordingStarted", json!({})),
        Some(EventKind::RecordingStopped) => ("recordingStopped", json!({})),
        Some(EventKind::SceneChanged) => ("sceneChanged", json!({ "sceneId": ev.scene_id })),
        _ => return,
    };
    let handles: Vec<Arc<PluginHandle>> = ps.running().values().cloned().collect();
    for h in handles {
        h.event(kind, data.clone());
    }
}

/// "Chat poll: Start a poll", for the run log.
pub fn action_label(app: &AppHandle, plugin_id: &str, action: &str) -> Option<String> {
    let p = app.state::<AppState>().with_db(|db| core::get(db.conn(), plugin_id)).ok()?;
    let a = p.manifest.action(action)?;
    Some(format!("{}: {}", p.manifest.name, a.label))
}

/// Runs a plugin's automation step.
pub async fn run_action(app: &AppHandle, plugin_id: &str, action: &str, params: &Map<String, Value>, ev: &Event, vars: &HashMap<String, String>) -> Result<String, String> {
    let state = app.state::<AppState>();
    let p = state.with_db(|db| core::get(db.conn(), plugin_id)).map_err(|_| "That plugin isn't installed.".to_string())?;
    if !p.enabled {
        return Err(format!("{} is turned off.", p.manifest.name));
    }
    let def = p.manifest.action(action).ok_or_else(|| format!("{} has no action \"{action}\" (was it updated?).", p.manifest.name))?;
    // Text parameters can use placeholders ({user}, {var.x}…).
    let filled: Map<String, Value> = params.iter().map(|(k, v)| (k.clone(), match v { Value::String(s) => Value::String(auto::fill(s, ev, vars)), other => other.clone() })).collect();
    let values = core::validate_values(&def.params, &filled).map_err(|e| e.to_string())?;
    let handle = app.state::<PluginsState>().handle(plugin_id).ok_or_else(|| format!("{} isn't running (see its log).", p.manifest.name))?;
    let event = json!({ "user": ev.user, "message": ev.message, "amount": ev.amount, "platform": ev.platform, "payload": ev.payload });
    let action = action.to_string();
    let result = tauri::async_runtime::spawn_blocking(move || handle.call_action(&action, Value::Object(values), event)).await.map_err(|e| e.to_string())??;
    Ok(match result {
        Value::Null => String::new(),
        Value::String(s) => s.chars().take(200).collect(),
        other => other.to_string().chars().take(200).collect(),
    })
}

// ------------------------------------------------------------------ commands

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginInfo {
    #[serde(flatten)]
    pub installed: InstalledPlugin,
    pub status: Status,
    /// Secret settings that have a value (values never leave the keychain here).
    pub secrets_set: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExampleInfo {
    pub folder: String,
    pub id: String,
    pub name: String,
    pub description: String,
    pub installed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionInfo {
    pub key: &'static str,
    pub description: &'static str,
    pub risk: core::Risk,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginsOverview {
    pub plugins: Vec<PluginInfo>,
    pub examples: Vec<ExampleInfo>,
    pub permissions: Vec<PermissionInfo>,
}

fn overview(app: &AppHandle, state: &AppState) -> CmdResult<PluginsOverview> {
    let ps = app.state::<PluginsState>();
    let installed = state.with_db(|db| core::list(db.conn()))?;
    let plugins = installed
        .into_iter()
        .map(|p| {
            let status = match ps.handle(&p.manifest.id) {
                Some(h) => h.status(),
                None => Status::Stopped,
            };
            let secrets_set = p
                .manifest
                .settings
                .iter()
                .filter(|f| f.kind == FieldKind::Secret && state.secrets.get(&secret_key(&p.manifest.id, &f.key)).ok().flatten().is_some())
                .map(|f| f.key.clone())
                .collect();
            PluginInfo { installed: p, status, secrets_set }
        })
        .collect::<Vec<_>>();
    let mut examples = Vec::new();
    if let Some(dir) = examples_dir(app)
        && let Ok(rd) = std::fs::read_dir(&dir)
    {
        for e in rd.flatten() {
            let path = e.path();
            if let Ok(bytes) = std::fs::read(path.join("plugin.json"))
                && let Ok(m) = Manifest::parse(&bytes)
            {
                examples.push(ExampleInfo {
                    folder: e.file_name().to_string_lossy().into_owned(),
                    installed: plugins.iter().any(|p| p.installed.manifest.id == m.id),
                    id: m.id,
                    name: m.name,
                    description: m.description,
                });
            }
        }
    }
    examples.sort_by(|a, b| a.name.cmp(&b.name));
    let permissions = core::Permission::ALL.iter().map(|p| PermissionInfo { key: p.key(), description: p.describe(), risk: p.risk() }).collect();
    Ok(PluginsOverview { plugins, examples, permissions })
}

#[tauri::command]
pub async fn list_plugins(app: AppHandle, state: State<'_, AppState>) -> CmdResult<PluginsOverview> {
    overview(&app, &state)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inspection {
    pub manifest: Manifest,
    pub sha256: String,
    pub requested: Grant,
    /// Set when this updates an installed plugin.
    pub installed_version: Option<String>,
    /// Permissions and hosts beyond what was approved before (all of them for a new plugin).
    pub new_permissions: Grant,
    pub files: usize,
}

/// Reads a package (a file the user chose, or a bundled example) and
/// describes what it asks for. Nothing is installed.
#[tauri::command]
pub async fn inspect_plugin(app: AppHandle, state: State<'_, AppState>, path: Option<String>, example: Option<String>) -> CmdResult<Inspection> {
    let source = match (path, example) {
        (Some(p), _) => PathBuf::from(p),
        (None, Some(e)) => {
            if !core::valid_path(&e) || e.contains('/') {
                return Err(err("Unknown example."));
            }
            examples_dir(&app).ok_or_else(|| err("The example plugins aren't included in this build."))?.join(e)
        }
        _ => return Err(err("Choose a plugin file.")),
    };
    let pkg = tauri::async_runtime::spawn_blocking(move || Package::read(&source)).await.map_err(|e| err(e.to_string()))?.map_err(err)?;
    let existing = state.with_db(|db| core::get(db.conn(), &pkg.manifest.id)).ok();
    let requested = pkg.manifest.requested();
    let new_permissions = existing.as_ref().map(|e| e.grant.missing(&requested)).unwrap_or_else(|| requested.clone());
    let out = Inspection {
        manifest: pkg.manifest.clone(),
        sha256: pkg.sha256.clone(),
        requested,
        installed_version: existing.map(|e| e.manifest.version),
        new_permissions,
        files: pkg.files.len(),
    };
    *app.state::<PluginsState>().inspected.lock().unwrap_or_else(|p| p.into_inner()) = Some(pkg);
    Ok(out)
}

/// Installs the package last inspected, granting what it requested; the
/// user approved exactly that (matched by checksum).
#[tauri::command]
pub async fn install_plugin(app: AppHandle, state: State<'_, AppState>, sha256: String) -> CmdResult<PluginsOverview> {
    let pkg = app
        .state::<PluginsState>()
        .inspected
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take()
        .filter(|p| p.sha256 == sha256)
        .ok_or_else(|| err("Choose the plugin again; the file changed or the install was already done."))?;
    let dir = plugins_dir(&app).ok_or_else(|| err("No app data folder."))?;
    std::fs::create_dir_all(&dir).map_err(|e| err(e.to_string()))?;
    let id = pkg.manifest.id.clone();
    stop(&app, &id);
    let target = dir.join(&id);
    let pkg2 = pkg.clone();
    tauri::async_runtime::spawn_blocking(move || pkg2.write_to(&target)).await.map_err(|e| err(e.to_string()))?.map_err(err)?;
    let installed = state.with_db(|db| core::install(db.conn(), &pkg.manifest, &pkg.manifest.requested(), &pkg.sha256))?;
    log_line(&app, &id, LogLevel::Info, &format!("Installed {} {} ({}).", installed.manifest.name, installed.manifest.version, &pkg.sha256[..12]));
    if installed.enabled {
        start(&app, &installed);
    }
    overview(&app, &state)
}

#[tauri::command]
pub async fn set_plugin_enabled(app: AppHandle, state: State<'_, AppState>, id: String, enabled: bool) -> CmdResult<PluginsOverview> {
    state.with_db(|db| core::set_enabled(db.conn(), &id, enabled))?;
    if enabled {
        let p = state.with_db(|db| core::get(db.conn(), &id))?;
        start(&app, &p);
    } else {
        stop(&app, &id);
    }
    overview(&app, &state)
}

#[tauri::command]
pub async fn restart_plugin(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<PluginsOverview> {
    let p = state.with_db(|db| core::get(db.conn(), &id))?;
    if !p.enabled {
        return Err(err("Turn the plugin on first."));
    }
    start(&app, &p);
    overview(&app, &state)
}

#[tauri::command]
pub async fn uninstall_plugin(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<PluginsOverview> {
    let p = state.with_db(|db| core::get(db.conn(), &id))?;
    stop(&app, &id);
    for f in p.manifest.settings.iter().filter(|f| f.kind == FieldKind::Secret) {
        let _ = state.secrets.delete(&secret_key(&id, &f.key));
    }
    state.with_db(|db| core::uninstall(db.conn(), &id))?;
    if let Some(dir) = plugins_dir(&app).map(|d| d.join(&id))
        && dir.starts_with(plugins_dir(&app).unwrap_or_default())
    {
        let _ = std::fs::remove_dir_all(dir);
    }
    app.state::<PluginsState>().logs.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    overview(&app, &state)
}

/// Saves settings; `secrets` maps a secret's key to a new value, or null to clear it.
#[tauri::command]
pub async fn save_plugin_settings(app: AppHandle, state: State<'_, AppState>, id: String, values: Map<String, Value>, secrets: Map<String, Value>) -> CmdResult<PluginsOverview> {
    let p = state.with_db(|db| core::get(db.conn(), &id))?;
    state.with_db(|db| core::save_settings(db.conn(), &id, &values))?;
    for (key, v) in secrets {
        let Some(f) = p.manifest.settings.iter().find(|f| f.key == key && f.kind == FieldKind::Secret) else {
            return Err(err(format!("\"{key}\" isn't a secret setting.")));
        };
        match v.as_str() {
            Some(s) if !s.is_empty() => {
                if s.len() > 4_000 {
                    return Err(err(format!("{} is too long.", f.label)));
                }
                state.secrets.set(&secret_key(&id, &key), &SecretString::new(s.to_string())).map_err(payload)?;
            }
            _ => {
                let _ = state.secrets.delete(&secret_key(&id, &key));
            }
        }
    }
    if let Some(h) = app.state::<PluginsState>().handle(&id) {
        h.settings_changed();
    }
    overview(&app, &state)
}

#[tauri::command]
pub async fn plugin_log(app: AppHandle, id: String) -> CmdResult<Vec<LogLine>> {
    Ok(app.state::<PluginsState>().logs.lock().unwrap_or_else(|e| e.into_inner()).get(&id).map(|q| q.iter().cloned().collect()).unwrap_or_default())
}

#[tauri::command]
pub async fn clear_plugin_log(app: AppHandle, id: String) -> CmdResult<()> {
    app.state::<PluginsState>().logs.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginWidgetCode {
    pub name: String,
    pub html: String,
    pub css: String,
    pub js: String,
    pub width: u32,
    pub height: u32,
}

/// A plugin widget's code, to add to an overlay as a custom code widget.
/// `Rogue.onPlugin(fn)` receives what the plugin sends with rogue.widgets.send.
#[tauri::command]
pub async fn plugin_widget(app: AppHandle, state: State<'_, AppState>, id: String, widget: String) -> CmdResult<PluginWidgetCode> {
    let p = state.with_db(|db| core::get(db.conn(), &id))?;
    let w = p.manifest.widgets.iter().find(|w| w.id == widget).ok_or_else(|| err("Unknown widget."))?;
    let dir = plugins_dir(&app).ok_or_else(|| err("No app data folder."))?.join(&id);
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).map_err(|e| err(format!("{f}: {e}")));
    let html = read(&w.html)?;
    let css = match &w.css {
        Some(f) => read(f)?,
        None => String::new(),
    };
    let js = match &w.js {
        Some(f) => read(f)?,
        None => String::new(),
    };
    let ids = serde_json::to_string(&json!({ "plugin": id, "widget": widget })).unwrap_or_default();
    let helper = format!(
        "// Added by Rogue Studio: data from the plugin \"{}\".\nconst ROGUE_PLUGIN = {ids};\nRogue.onPlugin = (fn) => Rogue.on(\"plugin\", (m) => {{ if (m.plugin === ROGUE_PLUGIN.plugin && m.widget === ROGUE_PLUGIN.widget) fn(m.data); }});\n\n",
        p.manifest.name.replace(['\n', '"'], " ")
    );
    Ok(PluginWidgetCode { name: format!("{} · {}", p.manifest.name, w.name), html, css, js: format!("{helper}{js}"), width: w.width, height: w.height })
}
