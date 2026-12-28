//! Live session history: one session per Go Live, one row per destination.
//! Every number comes from the engine's output counters.

use rusqlite::{Connection, params};
use serde::Serialize;

use crate::{CoreResult, now_millis};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SessionOutput {
    pub id: String,
    pub destination_id: Option<String>,
    pub name: String,
    pub platform: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub bytes: u64,
    pub frames: u64,
    pub dropped_frames: u64,
    pub reconnects: u32,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub outputs: Vec<SessionOutput>,
}

/// Final counters for one output.
#[derive(Debug, Clone, Default)]
pub struct OutputTotals {
    pub bytes: u64,
    pub frames: u64,
    pub dropped_frames: u64,
    pub reconnects: u32,
    pub error: Option<String>,
}

pub fn start_session(conn: &Connection) -> CoreResult<String> {
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute("INSERT INTO stream_sessions (id, started_at) VALUES (?1, ?2)", params![id, now_millis()])?;
    Ok(id)
}

pub fn add_output(conn: &Connection, session_id: &str, destination_id: &str, name: &str, platform: &str) -> CoreResult<String> {
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO stream_session_outputs (id, session_id, destination_id, name, platform, started_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, session_id, destination_id, name, platform, now_millis()],
    )?;
    Ok(id)
}

/// Updates the running counters; `ended` closes the row.
pub fn record_output(conn: &Connection, id: &str, t: &OutputTotals, ended: bool) -> CoreResult<()> {
    conn.execute(
        "UPDATE stream_session_outputs SET bytes = ?1, frames = ?2, dropped_frames = ?3, reconnects = ?4,
         error = COALESCE(?5, error), ended_at = CASE WHEN ?6 THEN COALESCE(ended_at, ?7) ELSE ended_at END WHERE id = ?8",
        params![t.bytes as i64, t.frames as i64, t.dropped_frames as i64, t.reconnects, t.error, ended, now_millis(), id],
    )?;
    Ok(())
}

/// Counters stored so far for one output row.
pub fn totals(conn: &Connection, row: &str) -> OutputTotals {
    conn.query_row("SELECT bytes, frames, dropped_frames, reconnects FROM stream_session_outputs WHERE id = ?1", [row], |r| {
        Ok(OutputTotals {
            bytes: r.get::<_, i64>(0)? as u64,
            frames: r.get::<_, i64>(1)? as u64,
            dropped_frames: r.get::<_, i64>(2)? as u64,
            reconnects: r.get(3)?,
            error: None,
        })
    })
    .unwrap_or_default()
}

pub fn finish_session(conn: &Connection, id: &str) -> CoreResult<()> {
    let now = now_millis();
    conn.execute("UPDATE stream_session_outputs SET ended_at = ?1 WHERE session_id = ?2 AND ended_at IS NULL", params![now, id])?;
    conn.execute("UPDATE stream_sessions SET ended_at = ?1 WHERE id = ?2 AND ended_at IS NULL", params![now, id])?;
    Ok(())
}

/// Sessions left open by a crash end at their last recorded activity
/// (unknown, so the start time) and are marked.
pub fn close_interrupted(conn: &Connection) -> CoreResult<usize> {
    conn.execute(
        "UPDATE stream_session_outputs SET ended_at = started_at, error = COALESCE(error, 'Rogue Studio closed unexpectedly during this stream.') WHERE ended_at IS NULL",
        [],
    )?;
    Ok(conn.execute("UPDATE stream_sessions SET ended_at = started_at WHERE ended_at IS NULL", [])?)
}

pub fn list(conn: &Connection, limit: usize) -> CoreResult<Vec<Session>> {
    let mut st = conn.prepare("SELECT id, started_at, ended_at FROM stream_sessions ORDER BY started_at DESC LIMIT ?1")?;
    let sessions = st
        .query_map([limit as i64], |r| Ok(Session { id: r.get(0)?, started_at: r.get(1)?, ended_at: r.get(2)?, outputs: vec![] }))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut ost = conn.prepare(
        "SELECT id, destination_id, name, platform, started_at, ended_at, bytes, frames, dropped_frames, reconnects, error
         FROM stream_session_outputs WHERE session_id = ?1 ORDER BY started_at, name",
    )?;
    sessions
        .into_iter()
        .map(|mut s| {
            s.outputs = ost
                .query_map([&s.id], |r| {
                    Ok(SessionOutput {
                        id: r.get(0)?,
                        destination_id: r.get(1)?,
                        name: r.get(2)?,
                        platform: r.get(3)?,
                        started_at: r.get(4)?,
                        ended_at: r.get(5)?,
                        bytes: r.get::<_, i64>(6)? as u64,
                        frames: r.get::<_, i64>(7)? as u64,
                        dropped_frames: r.get::<_, i64>(8)? as u64,
                        reconnects: r.get(9)?,
                        error: r.get(10)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(s)
        })
        .collect()
}

pub fn delete(conn: &Connection, id: &str) -> CoreResult<()> {
    conn.execute("DELETE FROM stream_sessions WHERE id = ?1 AND ended_at IS NOT NULL", [id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    #[test]
    fn session_lifecycle_and_crash_recovery() {
        let db = Database::open_in_memory().unwrap();
        let c = db.conn();
        let s = start_session(c).unwrap();
        let a = add_output(c, &s, "d1", "Twitch", "twitch").unwrap();
        let b = add_output(c, &s, "d2", "YouTube", "youtube").unwrap();
        record_output(c, &a, &OutputTotals { bytes: 1000, frames: 60, dropped_frames: 2, reconnects: 1, error: None }, false).unwrap();
        record_output(c, &b, &OutputTotals { error: Some("rejected".into()), ..Default::default() }, true).unwrap();
        // a later counter update without an error keeps the stored one
        record_output(c, &b, &OutputTotals::default(), true).unwrap();
        let open = list(c, 10).unwrap();
        assert!(open[0].ended_at.is_none());
        let ob = open[0].outputs.iter().find(|o| o.name == "YouTube").unwrap();
        assert!(ob.ended_at.is_some() && ob.error.as_deref() == Some("rejected"));
        finish_session(c, &s).unwrap();
        let done = list(c, 10).unwrap();
        assert!(done[0].ended_at.is_some() && done[0].outputs.iter().all(|o| o.ended_at.is_some()));
        let oa = done[0].outputs.iter().find(|o| o.name == "Twitch").unwrap();
        assert_eq!((oa.bytes, oa.frames, oa.dropped_frames, oa.reconnects), (1000, 60, 2, 1));

        let s2 = start_session(c).unwrap();
        add_output(c, &s2, "d1", "Twitch", "twitch").unwrap();
        delete(c, &s2).unwrap();
        assert_eq!(list(c, 10).unwrap().len(), 2, "an open session cannot be deleted");
        assert_eq!(close_interrupted(c).unwrap(), 1);
        let rec = list(c, 10).unwrap();
        assert!(rec.iter().all(|s| s.ended_at.is_some()));
        assert!(rec.iter().flat_map(|s| &s.outputs).any(|o| o.error.as_deref().is_some_and(|e| e.contains("unexpectedly"))));
        delete(c, &s).unwrap();
        assert_eq!(list(c, 10).unwrap().len(), 1);
    }
}
