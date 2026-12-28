//! Timed messages: posted every N minutes once enough chat has happened.

use rusqlite::{Connection, Row, params};
use serde::{Deserialize, Serialize};

use crate::{CoreError, CoreResult};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Timer {
    pub id: String,
    pub name: String,
    pub message: String,
    pub interval_minutes: u32,
    /// Chat messages needed since the last post (keeps a quiet chat from filling with bot posts).
    pub min_lines: u32,
    pub only_when_live: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerInput {
    pub name: String,
    pub message: String,
    pub interval_minutes: u32,
    #[serde(default)]
    pub min_lines: u32,
    #[serde(default = "yes")]
    pub only_when_live: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

impl TimerInput {
    fn validate(&self) -> CoreResult<()> {
        let n = self.name.trim().chars().count();
        if n == 0 || n > 64 {
            return Err(CoreError::validation("Timer name must be 1-64 characters."));
        }
        let m = self.message.trim().chars().count();
        if m == 0 || m > 500 {
            return Err(CoreError::validation("The message must be 1-500 characters."));
        }
        if !(1..=1440).contains(&self.interval_minutes) {
            return Err(CoreError::validation("The interval must be between 1 and 1,440 minutes."));
        }
        if self.min_lines > 1000 {
            return Err(CoreError::validation("Minimum chat lines must be 1,000 or fewer."));
        }
        Ok(())
    }
}

fn row(r: &Row<'_>) -> rusqlite::Result<Timer> {
    Ok(Timer { id: r.get(0)?, name: r.get(1)?, message: r.get(2)?, interval_minutes: r.get(3)?, min_lines: r.get(4)?, only_when_live: r.get(5)?, enabled: r.get(6)? })
}

const COLS: &str = "id, name, message, interval_minutes, min_lines, only_when_live, enabled";

pub fn list(conn: &Connection) -> CoreResult<Vec<Timer>> {
    let mut st = conn.prepare(&format!("SELECT {COLS} FROM bot_timers ORDER BY position, name"))?;
    Ok(st.query_map([], row)?.collect::<Result<Vec<_>, _>>()?)
}

pub fn create(conn: &Connection, t: &TimerInput) -> CoreResult<Timer> {
    t.validate()?;
    let id = uuid::Uuid::new_v4().to_string();
    let pos: i64 = conn.query_row("SELECT COALESCE(MAX(position) + 1, 0) FROM bot_timers", [], |r| r.get(0))?;
    conn.execute(
        "INSERT INTO bot_timers (id, name, message, interval_minutes, min_lines, only_when_live, enabled, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![id, t.name.trim(), t.message.trim(), t.interval_minutes, t.min_lines, t.only_when_live, t.enabled, pos],
    )?;
    Ok(conn.query_row(&format!("SELECT {COLS} FROM bot_timers WHERE id = ?1"), [&id], row)?)
}

pub fn update(conn: &Connection, id: &str, t: &TimerInput) -> CoreResult<Timer> {
    t.validate()?;
    let n = conn.execute(
        "UPDATE bot_timers SET name = ?1, message = ?2, interval_minutes = ?3, min_lines = ?4, only_when_live = ?5, enabled = ?6 WHERE id = ?7",
        params![t.name.trim(), t.message.trim(), t.interval_minutes, t.min_lines, t.only_when_live, t.enabled, id],
    )?;
    if n == 0 {
        return Err(CoreError::NotFound("Timer".into()));
    }
    Ok(conn.query_row(&format!("SELECT {COLS} FROM bot_timers WHERE id = ?1"), [id], row)?)
}

pub fn delete(conn: &Connection, id: &str) -> CoreResult<()> {
    if conn.execute("DELETE FROM bot_timers WHERE id = ?1", [id])? == 0 {
        return Err(CoreError::NotFound("Timer".into()));
    }
    Ok(())
}
