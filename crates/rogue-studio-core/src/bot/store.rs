//! Key/value JSON settings for the bot (moderation, loyalty, connection).

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};

use crate::CoreResult;

pub fn get<T: DeserializeOwned>(conn: &Connection, key: &str) -> CoreResult<Option<T>> {
    let raw: Option<String> = conn.query_row("SELECT value FROM bot_config WHERE key = ?1", [key], |r| r.get(0)).optional()?;
    Ok(match raw {
        Some(v) => Some(serde_json::from_str(&v)?),
        None => None,
    })
}

pub fn set<T: Serialize>(conn: &Connection, key: &str, value: &T) -> CoreResult<()> {
    conn.execute(
        "INSERT INTO bot_config (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, serde_json::to_string(value)?],
    )?;
    Ok(())
}
