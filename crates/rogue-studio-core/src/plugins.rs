//! Plugins: the `plugin.json` manifest, the permission catalogue, settings
//! and action parameters, and storage of installed plugins.
//!
//! Plugin code runs in the sandbox in `rogue-studio-plugins`; this module
//! only describes and stores plugins. A plugin gets exactly the permissions
//! the user approved at install (`Grant`), never more.

use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::{CoreError, CoreResult};
use crate::now_millis;

/// The plugin API version this build provides.
pub const API_VERSION: u32 = 1;
pub const MAX_MAIN_BYTES: usize = 1_000_000;
pub const MAX_PACKAGE_BYTES: usize = 5_000_000;
pub const MAX_FILES: usize = 200;
pub const MAX_STORAGE_BYTES: usize = 1_000_000;
pub const MAX_STORAGE_VALUE: usize = 64_000;
pub const MAX_STORAGE_KEYS: usize = 1_000;

// ------------------------------------------------------------------ permissions

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Permission {
    #[serde(rename = "events:chat")]
    EventsChat,
    #[serde(rename = "events:alerts")]
    EventsAlerts,
    #[serde(rename = "events:stream")]
    EventsStream,
    #[serde(rename = "chat:send")]
    ChatSend,
    #[serde(rename = "scenes:read")]
    ScenesRead,
    #[serde(rename = "scenes:control")]
    ScenesControl,
    #[serde(rename = "recording:control")]
    RecordingControl,
    #[serde(rename = "variables:read")]
    VariablesRead,
    #[serde(rename = "variables:write")]
    VariablesWrite,
    #[serde(rename = "overlays:send")]
    OverlaysSend,
    /// HTTPS to the hosts listed in the manifest's `network`.
    #[serde(rename = "network")]
    Network,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Risk {
    Low,
    Medium,
    High,
}

impl Permission {
    pub const ALL: [Permission; 11] = [
        Permission::EventsChat,
        Permission::EventsAlerts,
        Permission::EventsStream,
        Permission::ChatSend,
        Permission::ScenesRead,
        Permission::ScenesControl,
        Permission::RecordingControl,
        Permission::VariablesRead,
        Permission::VariablesWrite,
        Permission::OverlaysSend,
        Permission::Network,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Permission::EventsChat => "events:chat",
            Permission::EventsAlerts => "events:alerts",
            Permission::EventsStream => "events:stream",
            Permission::ChatSend => "chat:send",
            Permission::ScenesRead => "scenes:read",
            Permission::ScenesControl => "scenes:control",
            Permission::RecordingControl => "recording:control",
            Permission::VariablesRead => "variables:read",
            Permission::VariablesWrite => "variables:write",
            Permission::OverlaysSend => "overlays:send",
            Permission::Network => "network",
        }
    }

    /// What the user is asked to allow, in plain words.
    pub fn describe(self) -> &'static str {
        match self {
            Permission::EventsChat => "Read chat messages from your connected chats",
            Permission::EventsAlerts => "See follows, subscriptions, cheers, raids and other alerts",
            Permission::EventsStream => "Know when you go live, record or switch scenes",
            Permission::ChatSend => "Send chat messages as you (or your bot)",
            Permission::ScenesRead => "See the names of your scenes and sources",
            Permission::ScenesControl => "Switch scenes and show or hide sources",
            Permission::RecordingControl => "Start and stop recording and save replays",
            Permission::VariablesRead => "Read automation variables",
            Permission::VariablesWrite => "Change automation variables",
            Permission::OverlaysSend => "Send data to its own overlay widgets",
            Permission::Network => "Connect to websites on the internet",
        }
    }

    pub fn risk(self) -> Risk {
        match self {
            Permission::ChatSend | Permission::ScenesControl | Permission::RecordingControl | Permission::Network => Risk::High,
            Permission::EventsChat | Permission::VariablesWrite => Risk::Medium,
            _ => Risk::Low,
        }
    }
}

/// What a plugin was allowed at install (or its last approved update).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub permissions: Vec<Permission>,
    pub network: Vec<String>,
}

impl Grant {
    pub fn allows(&self, p: Permission) -> bool {
        self.permissions.contains(&p)
    }

    /// Whether `host` (lower case) is one of the approved hosts.
    pub fn allows_host(&self, host: &str) -> bool {
        self.allows(Permission::Network) && self.network.iter().any(|h| h.eq_ignore_ascii_case(host))
    }

    /// Permissions or hosts `wanted` asks for beyond this grant.
    pub fn missing(&self, wanted: &Grant) -> Grant {
        Grant {
            permissions: wanted.permissions.iter().copied().filter(|p| !self.permissions.contains(p)).collect(),
            network: wanted.network.iter().filter(|h| !self.network.iter().any(|g| g.eq_ignore_ascii_case(h))).cloned().collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.permissions.is_empty() && self.network.is_empty()
    }
}

// ------------------------------------------------------------------ manifest

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FieldKind {
    Text,
    Number,
    Toggle,
    Select,
    /// Stored in the OS keychain, never in the database.
    Secret,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SelectOption {
    pub value: String,
    pub label: String,
}

/// A setting or an action parameter.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: FieldKind,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub help: String,
    #[serde(default)]
    pub options: Vec<SelectOption>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    /// For text: the longest value accepted.
    #[serde(default)]
    pub max_length: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ActionDef {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub params: Vec<Field>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TriggerDef {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    /// Fields of the data it sends, usable as {payload.NAME} in steps.
    #[serde(default)]
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WidgetDef {
    pub id: String,
    pub name: String,
    /// Files in the package.
    pub html: String,
    #[serde(default)]
    pub css: Option<String>,
    #[serde(default)]
    pub js: Option<String>,
    #[serde(default = "default_w")]
    pub width: u32,
    #[serde(default = "default_h")]
    pub height: u32,
}

fn default_w() -> u32 {
    600
}
fn default_h() -> u32 {
    300
}
fn default_main() -> String {
    "main.js".into()
}
fn default_api() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default = "default_main")]
    pub main: String,
    #[serde(default = "default_api")]
    pub api_version: u32,
    #[serde(default)]
    pub permissions: Vec<Permission>,
    #[serde(default)]
    pub network: Vec<String>,
    #[serde(default)]
    pub settings: Vec<Field>,
    #[serde(default)]
    pub actions: Vec<ActionDef>,
    #[serde(default)]
    pub triggers: Vec<TriggerDef>,
    #[serde(default)]
    pub widgets: Vec<WidgetDef>,
}

fn bad<T>(msg: impl Into<String>) -> CoreResult<T> {
    Err(CoreError::validation(msg.into()))
}

fn valid_id(s: &str) -> bool {
    (3..=64).contains(&s.len())
        && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-' || c == '_')
        && s.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && !s.contains("..")
}

fn valid_key(s: &str) -> bool {
    (1..=40).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') && s.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
}

/// A package path: relative, forward slashes, no `..`.
pub fn valid_path(p: &str) -> bool {
    !p.is_empty() && p.len() <= 200 && !p.starts_with('/') && !p.contains('\\') && !p.split('/').any(|s| s.is_empty() || s == "." || s == "..") && !p.contains(':')
}

/// A public host name a plugin may contact: no IP addresses, no local names.
pub fn valid_host(h: &str) -> bool {
    let h = h.to_ascii_lowercase();
    let labels: Vec<&str> = h.split('.').collect();
    labels.len() >= 2
        && h.len() <= 253
        && labels.iter().all(|l| !l.is_empty() && l.len() <= 63 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !l.starts_with('-') && !l.ends_with('-'))
        && !labels.last().is_some_and(|tld| tld.chars().all(|c| c.is_ascii_digit()))
        && !["localhost", "local", "internal", "lan", "home", "arpa", "test", "invalid", "example"].contains(labels.last().unwrap_or(&""))
}

fn check_fields(fields: &[Field], what: &str, allow_secret: bool) -> CoreResult<()> {
    if fields.len() > 30 {
        return bad(format!("Up to 30 {what}."));
    }
    let mut seen = std::collections::HashSet::new();
    for f in fields {
        if !valid_key(&f.key) || !seen.insert(f.key.to_ascii_lowercase()) {
            return bad(format!("{what}: \"{}\" is not a valid or unique key.", f.key));
        }
        if f.label.trim().is_empty() || f.label.chars().count() > 80 {
            return bad(format!("{what}: \"{}\" needs a label of 1–80 characters.", f.key));
        }
        if f.kind == FieldKind::Secret && !allow_secret {
            return bad(format!("{what}: \"{}\" can't be a secret.", f.key));
        }
        if f.kind == FieldKind::Select && f.options.is_empty() {
            return bad(format!("{what}: \"{}\" needs options.", f.key));
        }
        if let Some(d) = &f.default {
            coerce(f, d).map_err(|e| CoreError::validation(format!("{what}: default for \"{}\": {e}", f.key)))?;
        }
    }
    Ok(())
}

impl Manifest {
    pub fn parse(json: &[u8]) -> CoreResult<Manifest> {
        let m: Manifest = serde_json::from_slice(json).map_err(|e| CoreError::validation(format!("plugin.json can't be read: {e}")))?;
        m.validate()?;
        Ok(m)
    }

    pub fn validate(&self) -> CoreResult<()> {
        if !valid_id(&self.id) {
            return bad("The plugin id must be 3–64 lower-case letters, digits, dots or dashes, like com.example.dice.");
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 60 {
            return bad("The plugin name must be 1–60 characters.");
        }
        if self.version.is_empty() || self.version.len() > 20 || !self.version.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '+') {
            return bad("The version must look like 1.0.0.");
        }
        if self.author.chars().count() > 80 || self.description.chars().count() > 1_000 {
            return bad("The author or description is too long.");
        }
        if self.api_version != API_VERSION {
            return bad(format!("This plugin needs plugin API {}, but Rogue Studio provides {API_VERSION}.", self.api_version));
        }
        if !valid_path(&self.main) || !self.main.ends_with(".js") {
            return bad("\"main\" must be a .js file in the package.");
        }
        if let Some(h) = &self.homepage
            && !h.starts_with("https://")
        {
            return bad("The homepage must be an https:// address.");
        }
        let mut perms = self.permissions.clone();
        perms.sort();
        perms.dedup();
        if perms.len() != self.permissions.len() {
            return bad("A permission is listed twice.");
        }
        if self.network.len() > 10 {
            return bad("Up to 10 network hosts.");
        }
        for h in &self.network {
            if !valid_host(h) {
                return bad(format!("\"{h}\" isn't a public host name (IP addresses and local names aren't allowed)."));
            }
        }
        if !self.network.is_empty() && !self.permissions.contains(&Permission::Network) {
            return bad("Hosts are listed in \"network\" but the \"network\" permission isn't requested.");
        }
        if self.permissions.contains(&Permission::Network) && self.network.is_empty() {
            return bad("The \"network\" permission needs the hosts it connects to in \"network\".");
        }
        check_fields(&self.settings, "Settings", true)?;
        let mut ids = std::collections::HashSet::new();
        for a in &self.actions {
            if !valid_key(&a.id) || !ids.insert(a.id.clone()) || a.label.trim().is_empty() {
                return bad(format!("Action \"{}\" needs a unique id and a label.", a.id));
            }
            check_fields(&a.params, &format!("Action \"{}\" parameters", a.id), false)?;
        }
        let mut ids = std::collections::HashSet::new();
        for t in &self.triggers {
            if !valid_key(&t.id) || !ids.insert(t.id.clone()) || t.label.trim().is_empty() {
                return bad(format!("Trigger \"{}\" needs a unique id and a label.", t.id));
            }
        }
        if self.widgets.len() > 10 {
            return bad("Up to 10 widgets.");
        }
        let mut ids = std::collections::HashSet::new();
        for w in &self.widgets {
            let paths_ok = valid_path(&w.html) && w.css.as_deref().is_none_or(valid_path) && w.js.as_deref().is_none_or(valid_path);
            if !valid_key(&w.id) || !ids.insert(w.id.clone()) || w.name.trim().is_empty() || !paths_ok || !(50..=3840).contains(&w.width) || !(50..=2160).contains(&w.height) {
                return bad(format!("Widget \"{}\" needs a unique id, a name, package files and a size.", w.id));
            }
        }
        if self.actions.len() > 30 || self.triggers.len() > 30 {
            return bad("Up to 30 actions and 30 triggers.");
        }
        Ok(())
    }

    /// What the plugin asks to be allowed.
    pub fn requested(&self) -> Grant {
        Grant { permissions: self.permissions.clone(), network: self.network.iter().map(|h| h.to_ascii_lowercase()).collect() }
    }

    pub fn action(&self, id: &str) -> Option<&ActionDef> {
        self.actions.iter().find(|a| a.id == id)
    }
}

// ------------------------------------------------------------------ values

/// Checks one value against a field, converting where obvious ("5" → 5).
pub fn coerce(f: &Field, v: &Value) -> Result<Value, String> {
    match f.kind {
        FieldKind::Text | FieldKind::Secret => {
            let s = match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                Value::Null => String::new(),
                _ => return Err("must be text".into()),
            };
            if s.chars().count() > f.max_length.unwrap_or(2_000) {
                return Err("is too long".into());
            }
            Ok(Value::String(s))
        }
        FieldKind::Number => {
            let n = match v {
                Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
                Value::String(s) => s.trim().parse::<f64>().map_err(|_| "must be a number".to_string())?,
                _ => return Err("must be a number".into()),
            };
            if !n.is_finite() {
                return Err("must be a number".into());
            }
            if f.min.is_some_and(|m| n < m) || f.max.is_some_and(|m| n > m) {
                return Err(format!("must be between {} and {}", f.min.map_or("-∞".into(), |m| m.to_string()), f.max.map_or("∞".into(), |m| m.to_string())));
            }
            Ok(serde_json::Number::from_f64(n).map(Value::Number).unwrap_or(Value::Null))
        }
        FieldKind::Toggle => match v {
            Value::Bool(b) => Ok(Value::Bool(*b)),
            Value::String(s) if s == "true" || s == "false" => Ok(Value::Bool(s == "true")),
            _ => Err("must be on or off".into()),
        },
        FieldKind::Select => {
            let s = v.as_str().ok_or("must be one of the choices")?;
            if f.options.iter().any(|o| o.value == s) { Ok(Value::String(s.into())) } else { Err("must be one of the choices".into()) }
        }
    }
}

/// Checks values for a set of fields: unknown keys are dropped, missing
/// ones get their default. Secrets are skipped (they live in the keychain).
pub fn validate_values(fields: &[Field], values: &Map<String, Value>) -> CoreResult<Map<String, Value>> {
    let mut out = Map::new();
    for f in fields.iter().filter(|f| f.kind != FieldKind::Secret) {
        let v = match values.get(&f.key) {
            Some(v) if !v.is_null() => v.clone(),
            _ => match &f.default {
                Some(d) => d.clone(),
                None => match f.kind {
                    FieldKind::Toggle => Value::Bool(false),
                    FieldKind::Text => Value::String(String::new()),
                    FieldKind::Select => Value::String(f.options.first().map(|o| o.value.clone()).unwrap_or_default()),
                    _ => continue,
                },
            },
        };
        let v = coerce(f, &v).map_err(|e| CoreError::validation(format!("{}: {e}.", f.label)))?;
        out.insert(f.key.clone(), v);
    }
    Ok(out)
}

// ------------------------------------------------------------------ storage

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPlugin {
    pub manifest: Manifest,
    pub enabled: bool,
    pub grant: Grant,
    /// Non-secret settings.
    pub settings: Map<String, Value>,
    pub sha256: String,
    pub installed_at: i64,
    pub updated_at: i64,
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<(String, bool, String, String, String, i64, i64)> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
}

fn to_installed((manifest, enabled, grant, settings, sha256, installed_at, updated_at): (String, bool, String, String, String, i64, i64)) -> CoreResult<InstalledPlugin> {
    Ok(InstalledPlugin { manifest: serde_json::from_str(&manifest)?, enabled, grant: serde_json::from_str(&grant)?, settings: serde_json::from_str(&settings)?, sha256, installed_at, updated_at })
}

const COLS: &str = "manifest, enabled, granted, settings, sha256, installed_at, updated_at";

pub fn list(conn: &Connection) -> CoreResult<Vec<InstalledPlugin>> {
    let mut st = conn.prepare(&format!("SELECT {COLS} FROM plugins ORDER BY installed_at, id"))?;
    let rows = st.query_map([], row)?.collect::<Result<Vec<_>, _>>()?;
    rows.into_iter().map(to_installed).collect()
}

pub fn get(conn: &Connection, id: &str) -> CoreResult<InstalledPlugin> {
    let r = conn.query_row(&format!("SELECT {COLS} FROM plugins WHERE id = ?1"), [id], row).optional()?;
    to_installed(r.ok_or_else(|| CoreError::NotFound("The plugin".into()))?)
}

/// Installs or updates. `grant` is what the user approved. Settings keep
/// their values where the fields still exist.
pub fn install(conn: &Connection, manifest: &Manifest, grant: &Grant, sha256: &str) -> CoreResult<InstalledPlugin> {
    manifest.validate()?;
    let now = now_millis();
    let old = get(conn, &manifest.id).ok();
    let settings = validate_values(&manifest.settings, old.as_ref().map(|o| &o.settings).unwrap_or(&Map::new())).or_else(|_| validate_values(&manifest.settings, &Map::new()))?;
    conn.execute(
        "INSERT INTO plugins (id, manifest, enabled, granted, settings, sha256, installed_at, updated_at) VALUES (?1, ?2, 1, ?3, ?4, ?5, ?6, ?6)
         ON CONFLICT(id) DO UPDATE SET manifest = excluded.manifest, granted = excluded.granted, settings = excluded.settings, sha256 = excluded.sha256, updated_at = excluded.updated_at",
        params![manifest.id, serde_json::to_string(manifest)?, serde_json::to_string(grant)?, serde_json::to_string(&settings)?, sha256, now],
    )?;
    get(conn, &manifest.id)
}

pub fn set_enabled(conn: &Connection, id: &str, enabled: bool) -> CoreResult<()> {
    let n = conn.execute("UPDATE plugins SET enabled = ?2, updated_at = ?3 WHERE id = ?1", params![id, enabled, now_millis()])?;
    if n == 0 {
        return Err(CoreError::NotFound("The plugin".into()));
    }
    Ok(())
}

pub fn save_settings(conn: &Connection, id: &str, values: &Map<String, Value>) -> CoreResult<Map<String, Value>> {
    let p = get(conn, id)?;
    let v = validate_values(&p.manifest.settings, values)?;
    conn.execute("UPDATE plugins SET settings = ?2, updated_at = ?3 WHERE id = ?1", params![id, serde_json::to_string(&v)?, now_millis()])?;
    Ok(v)
}

pub fn uninstall(conn: &Connection, id: &str) -> CoreResult<()> {
    conn.execute("DELETE FROM plugin_storage WHERE plugin_id = ?1", [id])?;
    let n = conn.execute("DELETE FROM plugins WHERE id = ?1", [id])?;
    if n == 0 {
        return Err(CoreError::NotFound("The plugin".into()));
    }
    Ok(())
}

// Per-plugin key/value storage (JSON values), size-capped.

pub fn storage_get(conn: &Connection, id: &str, key: &str) -> CoreResult<Option<Value>> {
    let v: Option<String> = conn.query_row("SELECT value FROM plugin_storage WHERE plugin_id = ?1 AND key = ?2", params![id, key], |r| r.get(0)).optional()?;
    Ok(v.map(|s| serde_json::from_str(&s)).transpose()?)
}

pub fn storage_keys(conn: &Connection, id: &str) -> CoreResult<Vec<String>> {
    let mut st = conn.prepare("SELECT key FROM plugin_storage WHERE plugin_id = ?1 ORDER BY key")?;
    let rows = st.query_map([id], |r| r.get(0))?.collect::<Result<Vec<String>, _>>()?;
    Ok(rows)
}

pub fn storage_set(conn: &Connection, id: &str, key: &str, value: &Value) -> CoreResult<()> {
    if key.is_empty() || key.chars().count() > 100 {
        return bad("Storage keys are 1–100 characters.");
    }
    let json = serde_json::to_string(value)?;
    if json.len() > MAX_STORAGE_VALUE {
        return bad(format!("A stored value can be at most {MAX_STORAGE_VALUE} bytes."));
    }
    let (count, total): (i64, i64) =
        conn.query_row("SELECT COUNT(*), COALESCE(SUM(LENGTH(key) + LENGTH(value)), 0) FROM plugin_storage WHERE plugin_id = ?1 AND key <> ?2", params![id, key], |r| Ok((r.get(0)?, r.get(1)?)))?;
    if count as usize >= MAX_STORAGE_KEYS {
        return bad(format!("A plugin can store at most {MAX_STORAGE_KEYS} keys."));
    }
    if total as usize + key.len() + json.len() > MAX_STORAGE_BYTES {
        return bad("The plugin's storage is full (1 MB).");
    }
    conn.execute(
        "INSERT INTO plugin_storage (plugin_id, key, value) VALUES (?1, ?2, ?3) ON CONFLICT(plugin_id, key) DO UPDATE SET value = excluded.value",
        params![id, key, json],
    )?;
    Ok(())
}

pub fn storage_delete(conn: &Connection, id: &str, key: &str) -> CoreResult<()> {
    conn.execute("DELETE FROM plugin_storage WHERE plugin_id = ?1 AND key = ?2", params![id, key])?;
    Ok(())
}

/// Permission descriptions for the UI.
pub fn permission_catalogue() -> BTreeMap<&'static str, (&'static str, Risk)> {
    Permission::ALL.iter().map(|p| (p.key(), (p.describe(), p.risk()))).collect()
}

#[cfg(test)]
mod tests;
