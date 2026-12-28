//! Loyalty points for active chatters.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::{CoreError, CoreResult, now_millis};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LoyaltyConfig {
    pub enabled: bool,
    pub points_name: String,
    /// Chat command that shows a balance (without `!`).
    pub command: String,
    pub points_per_interval: u32,
    pub interval_minutes: u32,
    /// Someone counts as active if they chatted within this many minutes.
    pub active_minutes: u32,
    pub only_when_live: bool,
}

impl Default for LoyaltyConfig {
    fn default() -> Self {
        LoyaltyConfig { enabled: false, points_name: "points".into(), command: "points".into(), points_per_interval: 10, interval_minutes: 10, active_minutes: 15, only_when_live: true }
    }
}

impl LoyaltyConfig {
    pub fn validate(&self) -> CoreResult<()> {
        let n = self.points_name.trim().chars().count();
        if n == 0 || n > 30 {
            return Err(CoreError::validation("The points name must be 1-30 characters."));
        }
        if !super::valid_name(self.command.trim_start_matches('!')) {
            return Err(CoreError::validation("The points command must be letters, digits or _."));
        }
        if self.points_per_interval > 100_000 || !(1..=1440).contains(&self.interval_minutes) || !(1..=1440).contains(&self.active_minutes) {
            return Err(CoreError::validation("Points per interval up to 100,000; interval and active window 1-1,440 minutes."));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Balance {
    pub platform: String,
    pub user_id: String,
    pub login: String,
    pub display_name: String,
    pub points: i64,
}

pub fn points(conn: &Connection, platform: &str, user_id: &str) -> CoreResult<i64> {
    Ok(conn.query_row("SELECT points FROM bot_points WHERE platform = ?1 AND user_id = ?2", params![platform, user_id], |r| r.get(0)).optional()?.unwrap_or(0))
}

pub fn points_by_login(conn: &Connection, platform: &str, login: &str) -> CoreResult<Option<i64>> {
    Ok(conn.query_row("SELECT points FROM bot_points WHERE platform = ?1 AND login = ?2", params![platform, login.to_lowercase()], |r| r.get(0)).optional()?)
}

/// Adds (or removes) points; balances never go below zero. Returns the new balance.
pub fn adjust(conn: &Connection, platform: &str, user_id: &str, login: &str, display: &str, delta: i64) -> CoreResult<i64> {
    conn.execute(
        "INSERT INTO bot_points (platform, user_id, login, display_name, points, updated_at) VALUES (?1, ?2, ?3, ?4, MAX(0, ?5), ?6)
         ON CONFLICT(platform, user_id) DO UPDATE SET points = MAX(0, points + ?5), login = excluded.login, display_name = excluded.display_name, updated_at = excluded.updated_at",
        params![platform, user_id, login.to_lowercase(), display, delta, now_millis()],
    )?;
    points(conn, platform, user_id)
}

pub fn adjust_by_login(conn: &Connection, platform: &str, login: &str, delta: i64) -> CoreResult<Option<i64>> {
    let n = conn.execute(
        "UPDATE bot_points SET points = MAX(0, points + ?1), updated_at = ?2 WHERE platform = ?3 AND login = ?4",
        params![delta, now_millis(), platform, login.to_lowercase()],
    )?;
    if n == 0 {
        return Ok(None);
    }
    points_by_login(conn, platform, login)
}

pub fn set(conn: &Connection, platform: &str, user_id: &str, points: i64) -> CoreResult<()> {
    if !(0..=1_000_000_000).contains(&points) {
        return Err(CoreError::validation("Points must be between 0 and 1,000,000,000."));
    }
    if conn.execute("UPDATE bot_points SET points = ?1, updated_at = ?2 WHERE platform = ?3 AND user_id = ?4", params![points, now_millis(), platform, user_id])? == 0 {
        return Err(CoreError::NotFound("Viewer".into()));
    }
    Ok(())
}

pub fn leaderboard(conn: &Connection, search: Option<&str>, limit: usize) -> CoreResult<Vec<Balance>> {
    let pattern = format!("%{}%", search.unwrap_or("").to_lowercase().replace(['%', '_'], ""));
    let mut st = conn.prepare("SELECT platform, user_id, login, display_name, points FROM bot_points WHERE login LIKE ?1 ORDER BY points DESC, login LIMIT ?2")?;
    Ok(st
        .query_map(params![pattern, limit as i64], |r| Ok(Balance { platform: r.get(0)?, user_id: r.get(1)?, login: r.get(2)?, display_name: r.get(3)?, points: r.get(4)? }))?
        .collect::<Result<Vec<_>, _>>()?)
}

pub fn reset_all(conn: &Connection) -> CoreResult<usize> {
    Ok(conn.execute("DELETE FROM bot_points", [])?)
}
