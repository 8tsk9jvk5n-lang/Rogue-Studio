//! Custom chat commands.

use rusqlite::{Connection, Row, params};
use serde::{Deserialize, Serialize};

use super::{Role, valid_name};
use crate::{CoreError, CoreResult, now_millis};

/// Names the bot answers itself; a custom command with the same name wins.
pub const BUILTINS: &[&str] = &["commands", "points", "addpoints", "removepoints", "permit"];

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Command {
    pub id: String,
    pub name: String,
    pub aliases: Vec<String>,
    pub response: String,
    pub permission: Role,
    pub global_cooldown: u32,
    pub user_cooldown: u32,
    /// Cooldowns count separately on each platform (otherwise across all).
    pub cooldown_per_platform: bool,
    pub enabled: bool,
    pub uses: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandInput {
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub response: String,
    #[serde(default)]
    pub permission: Role,
    #[serde(default = "five")]
    pub global_cooldown: u32,
    #[serde(default = "fifteen")]
    pub user_cooldown: u32,
    #[serde(default)]
    pub cooldown_per_platform: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn five() -> u32 {
    5
}
fn fifteen() -> u32 {
    15
}
fn yes() -> bool {
    true
}

fn norm(n: &str) -> String {
    n.trim().trim_start_matches('!').to_lowercase()
}

impl CommandInput {
    fn normalized(&self) -> CoreResult<(String, Vec<String>)> {
        let name = norm(&self.name);
        if !valid_name(&name) {
            return Err(CoreError::validation("Command names are 1-30 letters, digits or _ (the ! is added for you)."));
        }
        let mut aliases: Vec<String> = self.aliases.iter().map(|a| norm(a)).filter(|a| !a.is_empty() && *a != name).collect();
        aliases.sort();
        aliases.dedup();
        if aliases.len() > 10 || aliases.iter().any(|a| !valid_name(a)) {
            return Err(CoreError::validation("Use up to 10 aliases made of letters, digits or _."));
        }
        let len = self.response.trim().chars().count();
        if len == 0 || len > 500 {
            return Err(CoreError::validation("The response must be 1-500 characters."));
        }
        if self.global_cooldown > 86_400 || self.user_cooldown > 86_400 {
            return Err(CoreError::validation("Cooldowns can be at most 24 hours (86,400 seconds)."));
        }
        Ok((name, aliases))
    }
}

fn row(r: &Row<'_>) -> rusqlite::Result<Command> {
    let aliases: String = r.get(2)?;
    let perm: String = r.get(4)?;
    Ok(Command {
        id: r.get(0)?,
        name: r.get(1)?,
        aliases: serde_json::from_str(&aliases).unwrap_or_default(),
        response: r.get(3)?,
        permission: Role::parse(&perm),
        global_cooldown: r.get(5)?,
        user_cooldown: r.get(6)?,
        enabled: r.get(7)?,
        uses: r.get::<_, i64>(8)? as u64,
        cooldown_per_platform: r.get(9)?,
    })
}

const COLS: &str = "id, name, aliases, response, permission, global_cooldown, user_cooldown, enabled, uses, cooldown_per_platform";

pub fn list(conn: &Connection) -> CoreResult<Vec<Command>> {
    let mut st = conn.prepare(&format!("SELECT {COLS} FROM bot_commands ORDER BY name"))?;
    Ok(st.query_map([], row)?.collect::<Result<Vec<_>, _>>()?)
}

/// A name or alias may belong to only one command.
fn check_clash(conn: &Connection, except: Option<&str>, name: &str, aliases: &[String]) -> CoreResult<()> {
    for c in list(conn)?.into_iter().filter(|c| Some(c.id.as_str()) != except) {
        for n in std::iter::once(name).chain(aliases.iter().map(String::as_str)) {
            if c.name == n || c.aliases.iter().any(|a| a == n) {
                return Err(CoreError::Conflict(format!("!{n} is already used by !{}.", c.name)));
            }
        }
    }
    Ok(())
}

pub fn create(conn: &Connection, input: &CommandInput) -> CoreResult<Command> {
    let (name, aliases) = input.normalized()?;
    check_clash(conn, None, &name, &aliases)?;
    let id = uuid::Uuid::new_v4().to_string();
    let now = now_millis();
    conn.execute(
        "INSERT INTO bot_commands (id, name, aliases, response, permission, global_cooldown, user_cooldown, enabled, created_at, updated_at, cooldown_per_platform)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, ?10)",
        params![id, name, serde_json::to_string(&aliases)?, input.response.trim(), input.permission.as_str(), input.global_cooldown, input.user_cooldown, input.enabled, now, input.cooldown_per_platform],
    )?;
    get(conn, &id)
}

pub fn get(conn: &Connection, id: &str) -> CoreResult<Command> {
    conn.query_row(&format!("SELECT {COLS} FROM bot_commands WHERE id = ?1"), [id], row).map_err(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => CoreError::NotFound("Command".into()),
        e => e.into(),
    })
}

pub fn update(conn: &Connection, id: &str, input: &CommandInput) -> CoreResult<Command> {
    get(conn, id)?;
    let (name, aliases) = input.normalized()?;
    check_clash(conn, Some(id), &name, &aliases)?;
    conn.execute(
        "UPDATE bot_commands SET name = ?1, aliases = ?2, response = ?3, permission = ?4, global_cooldown = ?5, user_cooldown = ?6, enabled = ?7, updated_at = ?8, cooldown_per_platform = ?10 WHERE id = ?9",
        params![name, serde_json::to_string(&aliases)?, input.response.trim(), input.permission.as_str(), input.global_cooldown, input.user_cooldown, input.enabled, now_millis(), id, input.cooldown_per_platform],
    )?;
    get(conn, id)
}

pub fn delete(conn: &Connection, id: &str) -> CoreResult<()> {
    if conn.execute("DELETE FROM bot_commands WHERE id = ?1", [id])? == 0 {
        return Err(CoreError::NotFound("Command".into()));
    }
    Ok(())
}

pub(crate) fn record_use(conn: &Connection, id: &str) -> CoreResult<u64> {
    conn.execute("UPDATE bot_commands SET uses = uses + 1 WHERE id = ?1", [id])?;
    Ok(conn.query_row("SELECT uses FROM bot_commands WHERE id = ?1", [id], |r| r.get::<_, i64>(0))? as u64)
}
