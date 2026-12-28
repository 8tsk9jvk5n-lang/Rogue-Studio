//! Chatbot (Milestone 5): commands, timers, moderation, loyalty points and
//! giveaways. Platform-neutral: a chat connection feeds [`ChatMessage`]s in
//! and carries [`BotAction`]s out. The clock and randomness are passed in, so
//! every rule is deterministic under test.

pub mod commands;
pub mod giveaways;
pub mod loyalty;
pub mod moderation;
pub mod store;
pub mod template;
pub mod timers;

use std::collections::HashMap;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::CoreResult;

pub use commands::Command;
pub use loyalty::LoyaltyConfig;
pub use moderation::ModerationConfig;
pub use timers::Timer;

/// Twitch's limit; longer replies are cut.
pub const MAX_MESSAGE_CHARS: usize = 500;

/// Who may use something. Ordered: each role includes the ones below it.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    #[default]
    Everyone,
    Subscriber,
    Vip,
    Moderator,
    Broadcaster,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Everyone => "everyone",
            Role::Subscriber => "subscriber",
            Role::Vip => "vip",
            Role::Moderator => "moderator",
            Role::Broadcaster => "broadcaster",
        }
    }
    pub fn parse(s: &str) -> Role {
        match s {
            "subscriber" => Role::Subscriber,
            "vip" => Role::Vip,
            "moderator" => Role::Moderator,
            "broadcaster" => Role::Broadcaster,
            _ => Role::Everyone,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub platform: String,
    /// Platform message id (needed to delete or reply).
    pub id: String,
    pub user_id: String,
    pub login: String,
    pub display_name: String,
    pub role: Role,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "kind")]
pub enum BotAction {
    Say { text: String, reply_to: Option<String> },
    Delete { message_id: String, reason: String },
    Timeout { user_id: String, login: String, seconds: u32, reason: String },
    /// For the activity log only; nothing is sent to chat.
    Note { text: String },
}

/// Randomness for `{random}` and giveaway draws.
pub trait Random {
    /// Uniform in `0..n` (`n > 0`).
    fn below(&mut self, n: u64) -> u64;
}

/// Operating-system randomness (via UUID v4), rejection-sampled so draws are unbiased.
pub struct OsRandom;

impl Random for OsRandom {
    fn below(&mut self, n: u64) -> u64 {
        let n = n.max(1);
        let zone = u64::MAX - (u64::MAX % n);
        loop {
            let v = uuid::Uuid::new_v4().as_u64_pair().0;
            if v < zone {
                return v % n;
            }
        }
    }
}

/// What the bot knows about the moment it acts in.
pub struct Context<'a> {
    pub now_ms: i64,
    pub live: bool,
    pub uptime_ms: Option<u64>,
    pub channel: &'a str,
    /// The latest heart rate (Pulsoid, HypeRate), if any.
    pub heart_rate: Option<u32>,
    pub random: &'a mut dyn Random,
}

/// Everything the bot is configured with, loaded from the database.
#[derive(Debug, Clone, Default)]
pub struct BotConfig {
    pub commands: Vec<Command>,
    pub timers: Vec<Timer>,
    pub moderation: ModerationConfig,
    pub loyalty: LoyaltyConfig,
}

impl BotConfig {
    pub fn load(conn: &Connection) -> CoreResult<Self> {
        Ok(BotConfig {
            commands: commands::list(conn)?,
            timers: timers::list(conn)?,
            moderation: store::get(conn, "moderation")?.unwrap_or_default(),
            loyalty: store::get(conn, "loyalty")?.unwrap_or_default(),
        })
    }
}

/// The bot's live state. Rebuild the config with [`Bot::reload`] after edits.
pub struct Bot {
    config: BotConfig,
    last_global: HashMap<String, i64>,
    last_user: HashMap<(String, String), i64>,
    permits: HashMap<String, i64>,
    /// (platform, user_id) → (login, display name, last message time).
    active: HashMap<(String, String), (String, String, i64)>,
    timer_state: HashMap<String, (i64, u64)>,
    started_ms: i64,
    last_award_ms: i64,
}

impl Bot {
    pub fn new(config: BotConfig, now_ms: i64) -> Self {
        Bot {
            config,
            last_global: HashMap::new(),
            last_user: HashMap::new(),
            permits: HashMap::new(),
            active: HashMap::new(),
            timer_state: HashMap::new(),
            started_ms: now_ms,
            last_award_ms: now_ms,
        }
    }

    pub fn reload(&mut self, config: BotConfig) {
        self.config = config;
    }

    pub fn config(&self) -> &BotConfig {
        &self.config
    }

    /// Reacts to one chat message. Moderation runs first; a removed message
    /// triggers nothing else.
    pub fn handle(&mut self, conn: &Connection, msg: &ChatMessage, ctx: &mut Context<'_>) -> CoreResult<Vec<BotAction>> {
        self.active.insert((msg.platform.clone(), msg.user_id.clone()), (msg.login.clone(), msg.display_name.clone(), ctx.now_ms));
        for (_, lines) in self.timer_state.values_mut() {
            *lines += 1;
        }
        self.permits.retain(|_, exp| *exp > ctx.now_ms);
        let permitted = self.permits.contains_key(&msg.login.to_lowercase());
        if let Some(actions) = moderation::check(&self.config.moderation, msg, permitted) {
            return Ok(actions);
        }
        let mut out = Vec::new();
        if let Some(a) = giveaways::try_enter(conn, msg)? {
            out.push(a);
        }
        let text = msg.text.trim();
        let Some(body) = text.strip_prefix('!') else { return Ok(out) };
        let mut parts = body.split_whitespace();
        let Some(name) = parts.next().map(str::to_lowercase) else { return Ok(out) };
        let args: Vec<&str> = parts.collect();
        if let Some(a) = self.builtin(conn, msg, &name, &args, ctx)? {
            out.extend(a);
            return Ok(out);
        }
        let Some(cmd) = self.config.commands.iter().find(|c| c.enabled && (c.name == name || c.aliases.contains(&name))).cloned() else {
            return Ok(out);
        };
        if msg.role < cmd.permission {
            return Ok(out);
        }
        let bypass = msg.role >= Role::Moderator;
        // Viewers are told apart by platform too: ids can repeat across services.
        let global_key = if cmd.cooldown_per_platform { format!("{}\u{1f}{}", cmd.id, msg.platform) } else { cmd.id.clone() };
        let user_key = (cmd.id.clone(), format!("{}\u{1f}{}", msg.platform, msg.user_id));
        if !bypass {
            let g = self.last_global.get(&global_key).copied();
            let u = self.last_user.get(&user_key).copied();
            let cooling = g.is_some_and(|t| ctx.now_ms - t < cmd.global_cooldown as i64 * 1000) || u.is_some_and(|t| ctx.now_ms - t < cmd.user_cooldown as i64 * 1000);
            if cooling {
                return Ok(out);
            }
        }
        self.last_global.insert(global_key, ctx.now_ms);
        self.last_user.insert(user_key, ctx.now_ms);
        let uses = commands::record_use(conn, &cmd.id)?;
        let vars = template::Vars { msg, args: &args, uses, ctx_channel: ctx.channel, uptime_ms: ctx.uptime_ms, points_name: &self.config.loyalty.points_name, heart_rate: ctx.heart_rate };
        let text = template::render(&cmd.response, &vars, conn, ctx.random)?;
        if !text.trim().is_empty() {
            out.push(BotAction::Say { text: clip(&text), reply_to: None });
        }
        Ok(out)
    }

    fn builtin(&mut self, conn: &Connection, msg: &ChatMessage, name: &str, args: &[&str], ctx: &mut Context<'_>) -> CoreResult<Option<Vec<BotAction>>> {
        let say = |t: String| Some(vec![BotAction::Say { text: clip(&t), reply_to: None }]);
        let custom = |n: &str| self.config.commands.iter().any(|c| c.enabled && (c.name == n || c.aliases.iter().any(|a| a == n)));
        // A user command with the same name wins over a built-in.
        if custom(name) {
            return Ok(None);
        }
        let l = &self.config.loyalty;
        match name {
            "commands" => {
                let names: Vec<String> = self.config.commands.iter().filter(|c| c.enabled && c.permission == Role::Everyone).map(|c| format!("!{}", c.name)).collect();
                if names.is_empty() {
                    return Ok(Some(vec![]));
                }
                Ok(say(format!("Commands: {}", names.join(" "))))
            }
            n if l.enabled && n == l.command => {
                let target = args.first().map(|a| a.trim_start_matches('@'));
                let (who, pts) = match target {
                    Some(t) => (t.to_string(), loyalty::points_by_login(conn, &msg.platform, t)?),
                    None => (msg.display_name.clone(), Some(loyalty::points(conn, &msg.platform, &msg.user_id)?)),
                };
                Ok(match pts {
                    Some(p) => say(format!("{who} has {p} {}.", l.points_name)),
                    None => say(format!("{who} has no {} yet.", l.points_name)),
                })
            }
            "addpoints" | "removepoints" if l.enabled && msg.role >= Role::Moderator => {
                let (Some(user), Some(n)) = (args.first().map(|a| a.trim_start_matches('@')), args.get(1).and_then(|n| n.parse::<i64>().ok())) else {
                    return Ok(say(format!("Usage: !{name} <user> <amount>")));
                };
                let delta = if name == "addpoints" { n } else { -n };
                match loyalty::adjust_by_login(conn, &msg.platform, user, delta)? {
                    Some(total) => Ok(say(format!("{user} now has {total} {}.", l.points_name))),
                    None => Ok(say(format!("{user} has not chatted here yet."))),
                }
            }
            "permit" if msg.role >= Role::Moderator && self.config.moderation.links.enabled => {
                let Some(user) = args.first().map(|a| a.trim_start_matches('@').to_lowercase()) else {
                    return Ok(say("Usage: !permit <user>".into()));
                };
                let secs = self.config.moderation.permit_seconds;
                self.permits.insert(user.clone(), ctx.now_ms + secs as i64 * 1000);
                Ok(say(format!("{user} may post one link in the next {secs} seconds.")))
            }
            _ => Ok(None),
        }
    }

    /// Runs time-based rules: timers and loyalty awards. Call every few seconds.
    pub fn tick(&mut self, conn: &Connection, ctx: &mut Context<'_>) -> CoreResult<Vec<BotAction>> {
        let mut out = Vec::new();
        let start = self.started_ms;
        for t in self.config.timers.iter().filter(|t| t.enabled) {
            let (last, lines) = self.timer_state.entry(t.id.clone()).or_insert((start, 0));
            if t.only_when_live && !ctx.live {
                continue;
            }
            if ctx.now_ms - *last >= t.interval_minutes as i64 * 60_000 && *lines >= t.min_lines as u64 {
                *last = ctx.now_ms;
                *lines = 0;
                let vars = template::Vars { msg: &ChatMessage::system(), args: &[], uses: 0, ctx_channel: ctx.channel, uptime_ms: ctx.uptime_ms, points_name: &self.config.loyalty.points_name, heart_rate: ctx.heart_rate };
                let text = template::render(&t.message, &vars, conn, ctx.random)?;
                out.push(BotAction::Say { text: clip(&text), reply_to: None });
            }
        }
        let l = &self.config.loyalty;
        let interval = l.interval_minutes as i64 * 60_000;
        if l.enabled && (!l.only_when_live || ctx.live) && ctx.now_ms - self.last_award_ms >= interval {
            self.last_award_ms = ctx.now_ms;
            let window = l.active_minutes as i64 * 60_000;
            let mut n = 0;
            for ((platform, user_id), (login, display, seen)) in &self.active {
                if ctx.now_ms - seen <= window {
                    loyalty::adjust(conn, platform, user_id, login, display, l.points_per_interval as i64)?;
                    n += 1;
                }
            }
            if n > 0 {
                out.push(BotAction::Note { text: format!("{} {} awarded to {n} active chatter{}.", l.points_per_interval, l.points_name, if n == 1 { "" } else { "s" }) });
            }
        } else if !l.enabled || (l.only_when_live && !ctx.live) {
            self.last_award_ms = ctx.now_ms;
        }
        self.active.retain(|_, (_, _, seen)| ctx.now_ms - *seen <= 6 * 3_600_000);
        Ok(out)
    }
}

impl ChatMessage {
    fn system() -> Self {
        ChatMessage { platform: String::new(), id: String::new(), user_id: String::new(), login: String::new(), display_name: String::new(), role: Role::Broadcaster, text: String::new() }
    }
}

pub(crate) fn clip(s: &str) -> String {
    let s = s.replace(['\r', '\n'], " ");
    if s.chars().count() <= MAX_MESSAGE_CHARS {
        return s;
    }
    s.chars().take(MAX_MESSAGE_CHARS - 1).chain(std::iter::once('…')).collect()
}

/// Shared name rule for commands and giveaway keywords: letters, digits, `_`.
pub(crate) fn valid_name(s: &str) -> bool {
    (1..=30).contains(&s.chars().count()) && s.chars().all(|c| c.is_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests;
