//! A backup of everything somebody set up, as one JSON document.
//!
//! The same document is saved as a file and, for whoever signs in with
//! Rogue ID, kept online. What goes in is written out below, table by table
//! and column by column, so a new column never ends up in a backup by
//! accident. Stream keys, tokens and passwords are in the operating system's
//! credential store and never in here.
//!
//! Restoring never touches the running database until everything was read,
//! brought up to this version and checked in a copy in memory.

use rusqlite::types::{Value as Sql, ValueRef};
use rusqlite::{Connection, params_from_iter};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::db::{MIGRATIONS, apply_migrations, latest_version};
use crate::{CoreError, CoreResult, automation, bot, integrations, now_millis, overlays, plugins, profiles, scenes, settings};

pub const FORMAT: &str = "rogue-studio.backup";
pub const FORMAT_VERSION: u32 = 1;
pub const MAX_BYTES: usize = 5 * 1024 * 1024;
/// Stands for the home folder in paths, so they work for another user name.
const HOME: &str = "%ROGUE_STUDIO_HOME%";

struct Table {
    name: &'static str,
    columns: &'static [&'static str],
    /// Which rows, when not all.
    only: &'static str,
    /// Can hold the names of viewers: only in a file, and only when asked.
    viewers: bool,
}

const fn table(name: &'static str, columns: &'static [&'static str]) -> Table {
    Table { name, columns, only: "", viewers: false }
}

/// In the order in which they can be filled: what others point to first.
const TABLES: &[Table] = &[
    table("app_settings", &["id", "data", "updated_at"]),
    table("profiles", &["id", "name", "settings", "created_at", "updated_at"]),
    table("scene_collections", &["id", "name", "created_at", "updated_at"]),
    table("scenes", &["id", "collection_id", "name", "position", "created_at", "updated_at", "folder"]),
    table("scene_items", &["id", "scene_id", "name", "source", "visible", "locked", "transform", "position", "audio", "filters", "folder"]),
    table("mixer_channels", &["id", "name", "source", "audio", "filters", "position"]),
    table(
        "destinations",
        &[
            "id", "name", "platform", "server_url", "enabled", "video_bitrate_kbps", "audio_bitrate_kbps", "keyframe_sec", "video_encoder", "reconnect_retries",
            "reconnect_delay_sec", "position", "created_at", "updated_at",
        ],
    ),
    table("overlays", &["id", "name", "width", "height", "widgets", "created_at", "updated_at"]),
    table("automation_workflows", &["id", "name", "enabled", "trigger", "conditions", "actions", "cooldown_secs", "position", "created_at", "updated_at"]),
    Table { name: "bot_config", columns: &["key", "value"], only: "key IN ('moderation', 'loyalty')", viewers: false },
    table(
        "bot_commands",
        &["id", "name", "aliases", "response", "permission", "global_cooldown", "user_cooldown", "enabled", "uses", "created_at", "updated_at", "cooldown_per_platform"],
    ),
    table("bot_timers", &["id", "name", "message", "interval_minutes", "min_lines", "only_when_live", "enabled", "position"]),
    table("integrations", &["service", "enabled", "options", "updated_at"]),
    Table { viewers: true, ..table("bot_points", &["platform", "user_id", "login", "display_name", "points", "updated_at"]) },
    Table { viewers: true, ..table("automation_vars", &["name", "value", "updated_at"]) },
];

/// A plugin's settings. Its code isn't in a backup: it's installed again from its own file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PluginNote {
    pub id: String,
    pub name: String,
    pub version: String,
    pub settings: Map<String, Value>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Document {
    format: String,
    version: u32,
    /// The database version it was made with.
    schema: i64,
    app: String,
    created_at: i64,
    viewers: bool,
    tables: Map<String, Value>,
    plugins: Vec<PluginNote>,
}

/// What somebody sees before they choose to put it back.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub created_at: i64,
    pub app: String,
    pub collections: usize,
    pub scenes: usize,
    pub profiles: usize,
    pub destinations: usize,
    pub overlays: usize,
    pub workflows: usize,
    pub commands: usize,
    pub viewers: bool,
    /// Plugins it has settings for that aren't installed here.
    pub missing_plugins: Vec<String>,
}

fn quoted(columns: &[&str]) -> String {
    columns.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(", ")
}

fn to_json(v: ValueRef<'_>) -> CoreResult<Value> {
    Ok(match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => i.into(),
        ValueRef::Real(f) => f.into(),
        ValueRef::Text(t) => String::from_utf8_lossy(t).into_owned().into(),
        ValueRef::Blob(_) => return Err(CoreError::validation("Something in the settings can't be put in a backup.")),
    })
}

/// Columns with paths in them. They're JSON documents, where a backslash is written twice.
const PATHS: &[(&str, &str)] =
    &[("app_settings", "data"), ("profiles", "settings"), ("scene_items", "source"), ("overlays", "widgets"), ("automation_workflows", "actions")];

/// The home folder as it's written inside a JSON document.
fn written(home: &str) -> String {
    let json = serde_json::to_string(home).unwrap_or_default();
    json.trim_matches('"').to_string()
}

fn hide_home(text: &str, home: &str) -> String {
    let home = written(home);
    if home.len() < 4 {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(&home) {
        let after = &rest[at + home.len()..];
        out.push_str(&rest[..at]);
        // "/home/ana" isn't a part of "/home/anastasia".
        out.push_str(if after.starts_with(['/', '\\', '"']) { HOME } else { &home });
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Everything somebody set up. `viewers` also takes the loyalty points and the
/// automation variables, which can hold viewers' names.
pub fn export(conn: &Connection, app: &str, home: Option<&str>, viewers: bool) -> CoreResult<String> {
    let mut tables = Map::new();
    for t in TABLES.iter().filter(|t| viewers || !t.viewers) {
        let filter = if t.only.is_empty() { String::new() } else { format!(" WHERE {}", t.only) };
        let mut stmt = conn.prepare(&format!("SELECT {} FROM {}{filter} ORDER BY rowid", quoted(t.columns), t.name))?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            let mut one = Map::new();
            for (i, c) in t.columns.iter().enumerate() {
                let v = match to_json(row.get_ref(i)?)? {
                    Value::String(s) if PATHS.contains(&(t.name, *c)) => Value::String(home.map_or(s.clone(), |h| hide_home(&s, h))),
                    v => v,
                };
                one.insert((*c).into(), v);
            }
            out.push(Value::Object(one));
        }
        tables.insert(t.name.into(), Value::Array(out));
    }
    let plugins = plugins::list(conn)?
        .into_iter()
        .map(|p| PluginNote { id: p.manifest.id, name: p.manifest.name, version: p.manifest.version, settings: p.settings })
        .collect();
    let doc = Document {
        format: FORMAT.into(),
        version: FORMAT_VERSION,
        schema: latest_version(),
        app: app.into(),
        created_at: now_millis(),
        viewers,
        tables,
        plugins,
    };
    let json = serde_json::to_string(&doc)?;
    if json.len() > MAX_BYTES {
        return Err(CoreError::validation("There's more in here than fits in a backup (5 MB). Overlays with pictures inside them are the usual reason."));
    }
    Ok(json)
}

/// A backup that was read, brought up to this version and found to be right.
pub struct Checked {
    copy: Connection,
    doc: Document,
}

fn wrong(what: &str) -> CoreError {
    CoreError::validation(format!("This backup is damaged ({what}). Nothing was changed."))
}

/// `home`: this computer's home folder, for the columns with paths.
fn to_sql(v: &Value, home: Option<&str>) -> CoreResult<Sql> {
    Ok(match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(i64::from(*b)),
        Value::Number(n) => match n.as_i64() {
            Some(i) => Sql::Integer(i),
            None => Sql::Real(n.as_f64().ok_or_else(|| wrong("a number"))?),
        },
        Value::String(s) => Sql::Text(home.map_or(s.clone(), |h| s.replace(HOME, &written(h)))),
        _ => return Err(wrong("a value")),
    })
}

fn insert(conn: &Connection, table: &str, columns: &[&str], values: Vec<Sql>) -> rusqlite::Result<()> {
    let marks = (1..=columns.len()).map(|i| format!("?{i}")).collect::<Vec<_>>().join(", ");
    conn.prepare_cached(&format!("INSERT INTO {table} ({}) VALUES ({marks})", quoted(columns)))?.execute(params_from_iter(values)).map(|_| ())
}

/// Reads a backup without changing anything. Says no to what isn't one, to
/// one from a newer version, and to anything the program couldn't have made.
pub fn check(json: &str, home: Option<&str>) -> CoreResult<Checked> {
    if json.len() > MAX_BYTES {
        return Err(CoreError::validation("This file is too large to be a backup of Rogue Studio."));
    }
    let doc: Document = serde_json::from_str(json).map_err(|_| CoreError::validation("This isn't a backup of Rogue Studio."))?;
    if doc.format != FORMAT {
        return Err(CoreError::validation("This isn't a backup of Rogue Studio."));
    }
    if doc.version > FORMAT_VERSION || doc.schema > latest_version() {
        return Err(CoreError::validation("This backup was made with a newer version of Rogue Studio. Update Rogue Studio first."));
    }
    let at = MIGRATIONS.iter().position(|m| m.version == doc.schema).ok_or_else(|| wrong("its version"))?;
    // The database as it was in the version that made the backup.
    let mut copy = Connection::open_in_memory()?;
    copy.pragma_update(None, "foreign_keys", "ON")?;
    apply_migrations(&mut copy, &MIGRATIONS[..=at])?;
    for (name, rows) in &doc.tables {
        let t = TABLES.iter().find(|t| t.name == name).ok_or_else(|| wrong("an unknown part"))?;
        if t.viewers && !doc.viewers {
            return Err(wrong(name));
        }
        let _ = rows.as_array().ok_or_else(|| wrong(name))?;
    }
    for t in TABLES {
        for row in doc.tables.get(t.name).and_then(Value::as_array).into_iter().flatten() {
            let row = row.as_object().ok_or_else(|| wrong(t.name))?;
            if row.keys().any(|k| !t.columns.contains(&k.as_str())) {
                return Err(wrong(t.name));
            }
            let columns: Vec<&str> = t.columns.iter().copied().filter(|c| row.contains_key(*c)).collect();
            let values = columns.iter().map(|c| to_sql(&row[*c], home.filter(|_| PATHS.contains(&(t.name, *c))))).collect::<CoreResult<Vec<_>>>()?;
            insert(&copy, t.name, &columns, values).map_err(|_| wrong(t.name))?;
        }
    }
    apply_migrations(&mut copy, MIGRATIONS)?;
    prove(&copy)?;
    Ok(Checked { copy, doc })
}

fn json_column<T: serde::de::DeserializeOwned>(conn: &Connection, sql: &str, what: &str, ok: impl Fn(&T) -> bool) -> CoreResult<()> {
    let mut stmt = conn.prepare(sql)?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let text: Option<String> = row.get(0).map_err(|_| wrong(what))?;
        let Some(text) = text else { continue };
        let value = serde_json::from_str::<T>(&text).map_err(|_| wrong(what))?;
        if !ok(&value) {
            return Err(wrong(what));
        }
    }
    Ok(())
}

/// Everything in it can be read by the parts of the program that use it.
/// Some of those quietly fall back to their defaults, so those documents are
/// read here once more, strictly.
fn prove(conn: &Connection) -> CoreResult<()> {
    json_column::<settings::AppSettings>(conn, "SELECT data FROM app_settings", "settings", |s| s.validate().is_ok())?;
    json_column::<settings::ProfileSettings>(conn, "SELECT settings FROM profiles", "profiles", |s| s.validate().is_ok())?;
    json_column::<crate::media::SourceSpec>(conn, "SELECT source FROM scene_items", "scenes", |_| true)?;
    json_column::<crate::media::SourceSpec>(conn, "SELECT source FROM mixer_channels", "sound channels", |s| s.is_audio())?;
    json_column::<bot::moderation::ModerationConfig>(conn, "SELECT value FROM bot_config WHERE key = 'moderation'", "chat rules", |_| true)?;
    json_column::<bot::loyalty::LoyaltyConfig>(conn, "SELECT value FROM bot_config WHERE key = 'loyalty'", "points", |_| true)?;
    let read = || -> CoreResult<()> {
        profiles::list(conn)?;
        for c in scenes::list_collections(conn)? {
            scenes::load_collection(conn, &c.id)?;
        }
        overlays::list(conn)?;
        automation::list(conn)?;
        bot::commands::list(conn)?;
        bot::timers::list(conn)?;
        for s in integrations::Service::ALL {
            // Cleaned the same way as when somebody types it in: nothing else gets through.
            for (key, value) in integrations::get(conn, s)?.options {
                integrations::clean_option(s, &key, &value)?;
            }
        }
        crate::destinations::list(conn, &crate::secrets::MemoryStore::default())?;
        Ok(())
    };
    read().map_err(|e| match e {
        CoreError::Validation(m) if m.starts_with("This backup") => CoreError::Validation(m),
        e => {
            tracing::warn!(error = %e, "backup refused");
            wrong("something in it can't be read")
        }
    })
}

fn count(conn: &Connection, table: &str) -> CoreResult<usize> {
    Ok(conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get::<_, i64>(0))? as usize)
}

impl Checked {
    /// `live`: the database it would go into, for which plugins are there.
    pub fn summary(&self, live: &Connection) -> CoreResult<Summary> {
        let here: Vec<String> = plugins::list(live)?.into_iter().map(|p| p.manifest.id).collect();
        let c = &self.copy;
        Ok(Summary {
            created_at: self.doc.created_at,
            app: self.doc.app.chars().filter(|c| !c.is_control()).take(40).collect(),
            collections: count(c, "scene_collections")?,
            scenes: count(c, "scenes")?,
            profiles: count(c, "profiles")?,
            destinations: count(c, "destinations")?,
            overlays: count(c, "overlays")?,
            workflows: count(c, "automation_workflows")?,
            commands: count(c, "bot_commands")?,
            viewers: self.doc.viewers,
            missing_plugins: self.doc.plugins.iter().filter(|p| !here.contains(&p.id)).map(|p| p.name.chars().take(80).collect()).collect(),
        })
    }

    /// Puts it in the place of what's there, in one step: all of it, or nothing.
    /// What a backup never holds (recordings, history, paired Stream Decks,
    /// installed plugins) stays as it is.
    pub fn restore(self, live: &mut Connection) -> CoreResult<()> {
        let tx = live.transaction()?;
        let taken: Vec<&Table> = TABLES.iter().filter(|t| self.doc.viewers || !t.viewers).collect();
        for t in taken.iter().rev() {
            let filter = if t.only.is_empty() { String::new() } else { format!(" WHERE {}", t.only) };
            tx.execute(&format!("DELETE FROM {}{filter}", t.name), [])?;
        }
        for t in &taken {
            let mut stmt = self.copy.prepare(&format!("SELECT {} FROM {} ORDER BY rowid", quoted(t.columns), t.name))?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let values = (0..t.columns.len()).map(|i| row.get::<_, Sql>(i)).collect::<rusqlite::Result<Vec<_>>>()?;
                insert(&tx, t.name, t.columns, values)?;
            }
        }
        for p in plugins::list(&tx)? {
            let Some(note) = self.doc.plugins.iter().find(|n| n.id == p.manifest.id) else { continue };
            // Checked against the plugin that's installed here. When they don't fit, it keeps its own.
            if let Err(e) = plugins::save_settings(&tx, &p.manifest.id, &note.settings) {
                tracing::info!(plugin = %p.manifest.id, error = %e, "settings from the backup don't fit this plugin");
            }
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "backup_tests.rs"]
mod tests;
