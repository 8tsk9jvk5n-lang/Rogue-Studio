//! Response variables:
//! `{user}` sender, `{touser}` first argument or sender, `{args}` all
//! arguments, `{1}`..`{9}` single arguments, `{count}` times used,
//! `{points}` sender's points, `{pointsname}`, `{channel}`, `{uptime}`,
//! `{random}` 1–100 or `{random:5-20}`, `{heartRate}` ("–" without a reading).

use rusqlite::Connection;

use super::{ChatMessage, Random, loyalty};
use crate::CoreResult;

pub struct Vars<'a> {
    pub msg: &'a ChatMessage,
    pub args: &'a [&'a str],
    pub uses: u64,
    pub ctx_channel: &'a str,
    pub uptime_ms: Option<u64>,
    pub points_name: &'a str,
    pub heart_rate: Option<u32>,
}

pub fn format_uptime(ms: u64) -> String {
    let m = ms / 60_000;
    match (m / 60, m % 60) {
        (0, m) => format!("{m} minute{}", if m == 1 { "" } else { "s" }),
        (h, 0) => format!("{h} hour{}", if h == 1 { "" } else { "s" }),
        (h, m) => format!("{h}h {m}m"),
    }
}

pub fn render(tpl: &str, v: &Vars<'_>, conn: &Connection, random: &mut dyn Random) -> CoreResult<String> {
    let mut out = String::with_capacity(tpl.len());
    let mut rest = tpl;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            return Ok(out);
        };
        let key = &after[..end];
        let value = match key {
            "user" => Some(v.msg.display_name.clone()),
            "touser" => Some(v.args.first().map(|a| a.trim_start_matches('@').to_string()).unwrap_or_else(|| v.msg.display_name.clone())),
            "args" => Some(v.args.join(" ")),
            "count" => Some(v.uses.to_string()),
            "channel" => Some(v.ctx_channel.to_string()),
            "pointsname" => Some(v.points_name.to_string()),
            "points" => Some(if v.msg.user_id.is_empty() { "0".into() } else { loyalty::points(conn, &v.msg.platform, &v.msg.user_id)?.to_string() }),
            "uptime" => Some(v.uptime_ms.map(format_uptime).unwrap_or_else(|| "offline".into())),
            "heartRate" => Some(v.heart_rate.map(|h| h.to_string()).unwrap_or_else(|| "–".into())),
            "random" => Some((1 + random.below(100)).to_string()),
            k if k.starts_with("random:") => k[7..].split_once('-').and_then(|(a, b)| {
                let (a, b) = (a.trim().parse::<i64>().ok()?, b.trim().parse::<i64>().ok()?);
                (a <= b && b - a < 1_000_000_000).then(|| (a + random.below((b - a + 1) as u64) as i64).to_string())
            }),
            k if k.len() == 1 && k.as_bytes()[0].is_ascii_digit() && k != "0" => {
                Some(v.args.get(k.parse::<usize>().unwrap_or(1) - 1).map(|s| s.to_string()).unwrap_or_default())
            }
            _ => None,
        };
        match value {
            Some(s) => out.push_str(&s),
            None => {
                out.push('{');
                out.push_str(key);
                out.push('}');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}
