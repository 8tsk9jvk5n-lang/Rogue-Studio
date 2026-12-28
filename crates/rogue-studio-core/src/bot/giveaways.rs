//! Giveaways: viewers enter with a keyword; winners are drawn at random.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::{BotAction, ChatMessage, Random, Role, loyalty, valid_name};
use crate::{CoreError, CoreResult, now_millis};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Open,
    Closed,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub user_id: String,
    pub login: String,
    pub display_name: String,
    pub entered_at: i64,
    pub winner_rank: Option<u32>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Giveaway {
    pub id: String,
    pub title: String,
    pub keyword: String,
    pub entry_cost: u32,
    pub min_role: Role,
    pub status: Status,
    pub created_at: i64,
    pub closed_at: Option<i64>,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GiveawayInput {
    pub title: String,
    pub keyword: String,
    #[serde(default)]
    pub entry_cost: u32,
    #[serde(default)]
    pub min_role: Role,
}

fn head(r: &Row<'_>) -> rusqlite::Result<Giveaway> {
    let role: String = r.get(4)?;
    let status: String = r.get(5)?;
    Ok(Giveaway {
        id: r.get(0)?,
        title: r.get(1)?,
        keyword: r.get(2)?,
        entry_cost: r.get(3)?,
        min_role: Role::parse(&role),
        status: if status == "open" { Status::Open } else { Status::Closed },
        created_at: r.get(6)?,
        closed_at: r.get(7)?,
        entries: vec![],
    })
}

const COLS: &str = "id, title, keyword, entry_cost, min_role, status, created_at, closed_at";

fn with_entries(conn: &Connection, mut g: Giveaway) -> CoreResult<Giveaway> {
    let mut st = conn.prepare("SELECT user_id, login, display_name, entered_at, winner_rank FROM bot_giveaway_entries WHERE giveaway_id = ?1 ORDER BY entered_at, login")?;
    g.entries = st
        .query_map([&g.id], |r| Ok(Entry { user_id: r.get(0)?, login: r.get(1)?, display_name: r.get(2)?, entered_at: r.get(3)?, winner_rank: r.get(4)? }))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(g)
}

pub fn get(conn: &Connection, id: &str) -> CoreResult<Giveaway> {
    let g = conn.query_row(&format!("SELECT {COLS} FROM bot_giveaways WHERE id = ?1"), [id], head).optional()?.ok_or_else(|| CoreError::NotFound("Giveaway".into()))?;
    with_entries(conn, g)
}

pub fn open(conn: &Connection) -> CoreResult<Option<Giveaway>> {
    let g = conn.query_row(&format!("SELECT {COLS} FROM bot_giveaways WHERE status = 'open'"), [], head).optional()?;
    g.map(|g| with_entries(conn, g)).transpose()
}

pub fn list(conn: &Connection, limit: usize) -> CoreResult<Vec<Giveaway>> {
    let mut st = conn.prepare(&format!("SELECT {COLS} FROM bot_giveaways ORDER BY created_at DESC LIMIT ?1"))?;
    let heads = st.query_map([limit as i64], head)?.collect::<Result<Vec<_>, _>>()?;
    heads.into_iter().map(|g| with_entries(conn, g)).collect()
}

/// Opens a giveaway. Only one can be open at a time.
pub fn start(conn: &Connection, input: &GiveawayInput) -> CoreResult<Giveaway> {
    let title = input.title.trim();
    if title.is_empty() || title.chars().count() > 100 {
        return Err(CoreError::validation("The title must be 1-100 characters."));
    }
    let keyword = input.keyword.trim().trim_start_matches('!').to_lowercase();
    if !valid_name(&keyword) {
        return Err(CoreError::validation("The keyword must be letters, digits or _ (viewers type it with !)."));
    }
    if input.entry_cost > 1_000_000 {
        return Err(CoreError::validation("The entry cost can be at most 1,000,000 points."));
    }
    if open(conn)?.is_some() {
        return Err(CoreError::Conflict("A giveaway is already open. Close it first.".into()));
    }
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO bot_giveaways (id, title, keyword, entry_cost, min_role, status, created_at) VALUES (?1, ?2, ?3, ?4, ?5, 'open', ?6)",
        params![id, title, keyword, input.entry_cost, input.min_role.as_str(), now_millis()],
    )?;
    get(conn, &id)
}

/// Stops accepting entries.
pub fn close(conn: &Connection, id: &str) -> CoreResult<Giveaway> {
    conn.execute("UPDATE bot_giveaways SET status = 'closed', closed_at = COALESCE(closed_at, ?1) WHERE id = ?2", params![now_millis(), id])?;
    get(conn, id)
}

/// Draws one more winner among entrants who have not won yet.
pub fn draw(conn: &Connection, id: &str, random: &mut dyn Random) -> CoreResult<(Giveaway, Entry)> {
    let g = get(conn, id)?;
    let pool: Vec<&Entry> = g.entries.iter().filter(|e| e.winner_rank.is_none()).collect();
    if pool.is_empty() {
        return Err(CoreError::validation(if g.entries.is_empty() { "Nobody has entered yet." } else { "Everyone who entered has already won." }));
    }
    let pick = pool[random.below(pool.len() as u64) as usize].clone();
    let rank = g.entries.iter().filter(|e| e.winner_rank.is_some()).count() as u32 + 1;
    conn.execute("UPDATE bot_giveaway_entries SET winner_rank = ?1 WHERE giveaway_id = ?2 AND user_id = ?3", params![rank, id, pick.user_id])?;
    let g = get(conn, id)?;
    let winner = g.entries.iter().find(|e| e.user_id == pick.user_id).cloned().expect("just updated");
    Ok((g, winner))
}

pub fn delete(conn: &Connection, id: &str) -> CoreResult<()> {
    conn.execute("DELETE FROM bot_giveaways WHERE id = ?1 AND status = 'closed'", [id])?;
    Ok(())
}

/// Enters the sender if the message is the open giveaway's keyword.
pub(crate) fn try_enter(conn: &Connection, msg: &ChatMessage) -> CoreResult<Option<BotAction>> {
    let text = msg.text.trim();
    let Some(word) = text.strip_prefix('!') else { return Ok(None) };
    if word.contains(char::is_whitespace) {
        return Ok(None);
    }
    let Some(g) = open(conn)? else { return Ok(None) };
    if !word.eq_ignore_ascii_case(&g.keyword) || msg.role < g.min_role {
        return Ok(None);
    }
    if g.entries.iter().any(|e| e.user_id == msg.user_id) {
        return Ok(None);
    }
    if g.entry_cost > 0 {
        let have = loyalty::points(conn, &msg.platform, &msg.user_id)?;
        if have < g.entry_cost as i64 {
            return Ok(Some(BotAction::Note { text: format!("{} could not enter: needs {} points, has {have}.", msg.display_name, g.entry_cost) }));
        }
        loyalty::adjust(conn, &msg.platform, &msg.user_id, &msg.login, &msg.display_name, -(g.entry_cost as i64))?;
    }
    conn.execute(
        "INSERT OR IGNORE INTO bot_giveaway_entries (giveaway_id, platform, user_id, login, display_name, entered_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![g.id, msg.platform, msg.user_id, msg.login.to_lowercase(), msg.display_name, now_millis()],
    )?;
    Ok(Some(BotAction::Note { text: format!("{} entered \"{}\".", msg.display_name, g.title) }))
}
