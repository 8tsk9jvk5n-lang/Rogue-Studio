//! Automation (Milestone 7): "when something happens, if conditions hold, do
//! these steps".
//!
//! This module is the pure part: workflows and their validation, storage,
//! matching events to workflows, conditions, text placeholders, and the
//! safeguards that keep automations from running away (cooldowns, rate
//! limits, loop and chain-depth protection, step and wait limits). The
//! desktop app performs the steps.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::bot::Role;
use crate::overlays::ActivityKind;
use crate::{CoreError, CoreResult, now_millis};

pub const MAX_ACTIONS: usize = 50;
pub const MAX_CONDITIONS: usize = 10;
/// Waits in one workflow may add up to this many seconds.
pub const MAX_TOTAL_WAIT_SECS: f64 = 600.0;
/// A workflow's steps can trigger other workflows (e.g. switching scenes);
/// chains deeper than this stop.
pub const MAX_CHAIN_DEPTH: usize = 3;
/// Runs per workflow per minute; more are skipped.
pub const MAX_RUNS_PER_MINUTE: usize = 20;
/// Runs of all workflows together per minute.
pub const MAX_TOTAL_RUNS_PER_MINUTE: usize = 120;
/// Triggers that arrive while a workflow runs wait in line, up to this many.
pub const MAX_QUEUED: usize = 5;
/// A heart-rate trigger fires once when the rate crosses its limit, and again
/// only after the rate has moved back by this much.
pub const HEART_RATE_MARGIN: u32 = 5;
/// Values that come from integrations, not from the user (`{heartRate}`,
/// `{charityRaised}`, `{charityGoal}`). They travel with the variables under
/// this prefix, which variable names can't contain.
pub const LIVE_PREFIX: char = '@';
pub const LIVE_VALUES: &[&str] = &["heartRate", "charityRaised", "charityGoal"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Trigger {
    /// A chat command such as `!raidmode` on any connected platform.
    ChatCommand {
        command: String,
        #[serde(default)]
        min_role: Role,
    },
    /// A chat message containing some text (case-insensitive).
    ChatKeyword {
        text: String,
        #[serde(default)]
        min_role: Role,
    },
    /// A follow, sub, cheer, raid, Super Chat… `min_amount` compares with the
    /// first number in the event's amount (bits, viewers, months, money).
    Activity {
        kind: ActivityKind,
        #[serde(default)]
        min_amount: f64,
        /// Only when the amount or message contains this text (e.g. a Crowd
        /// Control effect's name). Empty: always.
        #[serde(default)]
        contains: String,
    },
    StreamStarted,
    StreamStopped,
    RecordingStarted,
    RecordingStopped,
    /// `None`: any scene.
    SceneChanged {
        #[serde(default)]
        scene_id: Option<String>,
    },
    /// A global keyboard shortcut, e.g. `CommandOrControl+Shift+B`.
    Hotkey { accelerator: String },
    /// A signed HTTP request to Rogue Studio's local server.
    Webhook,
    Interval {
        minutes: u32,
        #[serde(default)]
        only_when_live: bool,
    },
    /// A spoken phrase (see `crate::voice`); `{number}` catches a number.
    VoiceCommand { phrases: Vec<String> },
    /// An event a plugin sends (declared in its manifest's `triggers`).
    PluginEvent { plugin_id: String, event: String },
    /// The heart rate reaches `bpm` from below (`above`) or from above.
    HeartRate { above: bool, bpm: u32 },
    /// Streamer.bot ran an action, or (`custom`) broadcast a custom event.
    /// An empty name matches every custom event.
    StreamerBot {
        #[serde(default)]
        custom: bool,
        name: String,
    },
}

impl Trigger {
    pub fn describe(&self) -> String {
        match self {
            Trigger::ChatCommand { command, .. } => format!("chat command !{command}"),
            Trigger::ChatKeyword { text, .. } => format!("chat message containing \"{text}\""),
            Trigger::Activity { kind, contains, .. } if !contains.trim().is_empty() => format!("{kind:?} containing \"{}\"", contains.trim()),
            Trigger::Activity { kind, min_amount, .. } if *min_amount > 0.0 => format!("{kind:?} of at least {min_amount}"),
            Trigger::Activity { kind, .. } => format!("{kind:?}"),
            Trigger::StreamStarted => "stream started".into(),
            Trigger::StreamStopped => "stream stopped".into(),
            Trigger::RecordingStarted => "recording started".into(),
            Trigger::RecordingStopped => "recording stopped".into(),
            Trigger::SceneChanged { scene_id: None } => "scene changed".into(),
            Trigger::SceneChanged { .. } => "switched to a scene".into(),
            Trigger::Hotkey { accelerator } => format!("hotkey {accelerator}"),
            Trigger::Webhook => "webhook".into(),
            Trigger::Interval { minutes, .. } => format!("every {minutes} min"),
            Trigger::PluginEvent { event, .. } => format!("plugin event {event}"),
            Trigger::HeartRate { above: true, bpm } => format!("heart rate {bpm} or higher"),
            Trigger::HeartRate { bpm, .. } => format!("heart rate {bpm} or lower"),
            Trigger::StreamerBot { custom: false, name } => format!("Streamer.bot action \"{name}\""),
            Trigger::StreamerBot { name, .. } if name.trim().is_empty() => "Streamer.bot event".into(),
            Trigger::StreamerBot { name, .. } => format!("Streamer.bot event \"{name}\""),
            Trigger::VoiceCommand { phrases } => match phrases.first() {
                Some(p) => format!("voice \"{p}\""),
                None => "voice command".into(),
            },
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Compare {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    Contains,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Condition {
    Live { live: bool },
    Scene { scene_id: String, is: bool },
    Variable { name: String, op: Compare, value: String },
    /// Local time window, "HH:MM". `from > to` spans midnight.
    TimeBetween { from: String, to: String },
    /// The event came from this platform (twitch, youtube, kick, facebook).
    Platform { platform: String },
    /// The current heart rate. Never true while there is no reading.
    HeartRate { op: Compare, bpm: u32 },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Toggle {
    On,
    Off,
    Toggle,
}

impl Toggle {
    pub fn apply(self, current: bool) -> bool {
        match self {
            Toggle::On => true,
            Toggle::Off => false,
            Toggle::Toggle => !current,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SetOp {
    Set,
    Add,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Action {
    SwitchScene { scene_id: String },
    /// Show, hide or toggle a source in a scene.
    SourceVisibility { scene_id: String, item_id: String, visible: Toggle },
    /// Mute, unmute or toggle a source's audio.
    SourceMute { scene_id: String, item_id: String, muted: Toggle },
    /// Show, hide or toggle a widget in an overlay.
    WidgetVisibility { overlay_id: String, widget_id: String, visible: Toggle },
    /// Change a goal widget's progress; `amount` may use placeholders.
    AdjustGoal { overlay_id: String, widget_id: String, op: SetOp, amount: String },
    /// `platform: None` sends to the platform the event came from, or to
    /// every connected chat when there is none.
    SendChat {
        text: String,
        #[serde(default)]
        platform: Option<String>,
    },
    Wait { seconds: f64 },
    StartRecording,
    StopRecording,
    SaveReplay,
    StartStream,
    StopStream,
    SetVariable { name: String, op: SetOp, value: String },
    /// Runs an action a plugin provides; text parameters may use placeholders.
    PluginAction {
        plugin_id: String,
        action: String,
        #[serde(default)]
        params: serde_json::Map<String, serde_json::Value>,
    },
    /// Plays an audio file; `volume` in percent.
    PlaySound {
        path: String,
        volume: u32,
        #[serde(default)]
        output: SoundOutput,
    },
    /// Shows text on an Alerts widget.
    ShowAlert { overlay_id: String, widget_id: String, text: String },
    /// Runs an action in Streamer.bot; argument values may use placeholders.
    StreamerBotAction {
        action_id: String,
        name: String,
        #[serde(default)]
        args: BTreeMap<String, String>,
    },
    /// Triggers a hotkey of the current VTube Studio model.
    VtubeHotkey { hotkey_id: String, name: String },
    VtubeExpression { file: String, active: Toggle },
    VtubeModel { model_id: String, name: String },
    /// Posts to the Discord webhook. `mentions`: @everyone and roles notify people.
    DiscordMessage {
        text: String,
        #[serde(default)]
        mentions: bool,
    },
}

/// Who hears a sound.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum SoundOutput {
    /// You and the stream, once each: through your speakers alone when the
    /// scene captures desktop audio, otherwise through both.
    #[default]
    Auto,
    Stream,
    Speakers,
}

impl Action {
    pub fn describe(&self) -> String {
        match self {
            Action::SwitchScene { .. } => "Switch scene".into(),
            Action::SourceVisibility { visible, .. } => format!("{} source", toggle_word(*visible, "Show", "Hide")),
            Action::SourceMute { muted, .. } => format!("{} source", toggle_word(*muted, "Mute", "Unmute")),
            Action::WidgetVisibility { visible, .. } => format!("{} widget", toggle_word(*visible, "Show", "Hide")),
            Action::AdjustGoal { op: SetOp::Add, amount, .. } => format!("Add {amount} to goal"),
            Action::AdjustGoal { amount, .. } => format!("Set goal to {amount}"),
            Action::SendChat { .. } => "Send chat message".into(),
            Action::Wait { seconds } => format!("Wait {seconds} s"),
            Action::StartRecording => "Start recording".into(),
            Action::StopRecording => "Stop recording".into(),
            Action::SaveReplay => "Save replay".into(),
            Action::StartStream => "Go live".into(),
            Action::StopStream => "End stream".into(),
            Action::SetVariable { name, op: SetOp::Add, value } => format!("Add {value} to {name}"),
            Action::SetVariable { name, value, .. } => format!("Set {name} to {value}"),
            Action::PluginAction { action, .. } => format!("Plugin: {action}"),
            Action::PlaySound { path, .. } => format!("Play {}", path.rsplit(['/', '\\']).next().unwrap_or("sound")),
            Action::ShowAlert { .. } => "Show an alert".into(),
            Action::StreamerBotAction { name, .. } => format!("Streamer.bot: {name}"),
            Action::VtubeHotkey { name, .. } => format!("VTube Studio hotkey: {name}"),
            Action::VtubeExpression { file, active } => format!("{} expression {}", toggle_word(*active, "Turn on", "Turn off"), file.trim_end_matches(".exp3.json")),
            Action::VtubeModel { name, .. } => format!("VTube Studio model: {name}"),
            Action::DiscordMessage { .. } => "Post to Discord".into(),
        }
    }
}

fn toggle_word(t: Toggle, on: &str, off: &str) -> String {
    match t {
        Toggle::On => on.into(),
        Toggle::Off => off.into(),
        Toggle::Toggle => format!("{on}/{off}"),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Workflow {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub trigger: Trigger,
    #[serde(default)]
    pub conditions: Vec<Condition>,
    pub actions: Vec<Action>,
    #[serde(default)]
    pub cooldown_secs: u32,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

/// What the editor sends when creating or saving.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowInput {
    pub name: String,
    pub enabled: bool,
    pub trigger: Trigger,
    #[serde(default)]
    pub conditions: Vec<Condition>,
    pub actions: Vec<Action>,
    #[serde(default)]
    pub cooldown_secs: u32,
}

pub const SOUND_EXTENSIONS: &[&str] = &["mp3", "wav", "ogg", "flac", "m4a", "aac", "opus"];

fn valid_var(name: &str) -> bool {
    (1..=40).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn valid_hhmm(s: &str) -> bool {
    parse_hhmm(s).is_some()
}

pub fn parse_hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60 && s.len() == 5).then_some(h * 60 + m)
}

/// `CommandOrControl+Shift+B` style: at least one modifier and one key.
pub fn valid_accelerator(a: &str) -> bool {
    let parts: Vec<&str> = a.split('+').map(str::trim).collect();
    let modifiers = ["commandorcontrol", "cmdorctrl", "control", "ctrl", "command", "cmd", "super", "alt", "option", "shift"];
    let mods = parts.iter().filter(|p| modifiers.contains(&p.to_lowercase().as_str())).count();
    let key = parts.last().is_some_and(|k| !k.is_empty() && !modifiers.contains(&k.to_lowercase().as_str()));
    parts.len() >= 2 && mods == parts.len() - 1 && key && a.len() <= 60
}

pub fn normalize_command(c: &str) -> String {
    c.trim().trim_start_matches('!').to_lowercase()
}

impl WorkflowInput {
    pub fn validate(&self) -> CoreResult<()> {
        let bad = |m: &str| Err(CoreError::validation(m));
        if self.name.trim().is_empty() || self.name.trim().chars().count() > 80 {
            return bad("Workflow names must be 1–80 characters.");
        }
        if self.cooldown_secs > 86_400 {
            return bad("The cooldown can be at most a day (86,400 s).");
        }
        match &self.trigger {
            Trigger::ChatCommand { command, .. } => {
                let c = normalize_command(command);
                if c.is_empty() || c.len() > 30 || !c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
                    return bad("Commands are 1–30 letters, digits or _, like !raidmode.");
                }
            }
            Trigger::ChatKeyword { text, .. } => {
                if text.trim().is_empty() || text.chars().count() > 100 {
                    return bad("Keywords are 1–100 characters.");
                }
            }
            Trigger::Activity { min_amount, .. } if !min_amount.is_finite() || *min_amount < 0.0 => return bad("The minimum amount must be zero or more."),
            Trigger::Hotkey { accelerator } if !valid_accelerator(accelerator) => return bad("A hotkey needs at least one modifier (Ctrl, Alt, Shift…) and a key, e.g. Ctrl+Shift+B."),
            Trigger::Interval { minutes, .. } if !(1..=1440).contains(minutes) => return bad("Intervals are 1 to 1,440 minutes."),
            Trigger::VoiceCommand { phrases } => {
                crate::voice::validate_phrases(phrases)?;
            }
            Trigger::Activity { contains, .. } if contains.chars().count() > 100 => return bad("The text to look for can be up to 100 characters."),
            Trigger::HeartRate { bpm, .. } if !(30..=250).contains(bpm) => return bad("The heart rate must be between 30 and 250."),
            Trigger::StreamerBot { custom, name } if name.chars().count() > 200 || (!custom && name.trim().is_empty()) => return bad("Choose or type the name of a Streamer.bot action."),
            Trigger::PluginEvent { plugin_id, event } if plugin_id.is_empty() || event.is_empty() => return bad("Choose a plugin event."),
            _ => {}
        }
        if self.conditions.len() > MAX_CONDITIONS {
            return bad("A workflow can have up to 10 conditions.");
        }
        for c in &self.conditions {
            match c {
                Condition::Scene { scene_id, .. } if scene_id.is_empty() => return bad("Choose a scene for the condition."),
                Condition::Variable { name, value, .. } if !valid_var(name) || value.chars().count() > 200 => {
                    return bad("Variable names are 1–40 letters, digits or _.");
                }
                Condition::TimeBetween { from, to } if !valid_hhmm(from) || !valid_hhmm(to) => return bad("Times are written HH:MM, e.g. 21:30."),
                Condition::Platform { platform } if !crate::overlays::PLATFORMS.contains(&platform.as_str()) => return bad("Unknown platform."),
                Condition::HeartRate { bpm, .. } if !(30..=250).contains(bpm) => return bad("The heart rate must be between 30 and 250."),
                Condition::HeartRate { op: Compare::Contains, .. } => return bad("Heart rates can't be compared with \"contains\"."),
                _ => {}
            }
        }
        if self.actions.is_empty() {
            return bad("Add at least one step.");
        }
        if self.actions.len() > MAX_ACTIONS {
            return bad("A workflow can have up to 50 steps.");
        }
        let mut waited = 0.0;
        for a in &self.actions {
            match a {
                Action::SwitchScene { scene_id } if scene_id.is_empty() => return bad("Choose a scene to switch to."),
                Action::SourceVisibility { scene_id, item_id, .. } | Action::SourceMute { scene_id, item_id, .. } if scene_id.is_empty() || item_id.is_empty() => {
                    return bad("Choose a scene and a source.");
                }
                Action::WidgetVisibility { overlay_id, widget_id, .. } | Action::AdjustGoal { overlay_id, widget_id, .. } if overlay_id.is_empty() || widget_id.is_empty() => {
                    return bad("Choose an overlay and a widget.");
                }
                Action::AdjustGoal { amount, .. } if amount.trim().is_empty() || amount.len() > 100 => return bad("Enter an amount (a number or a placeholder like {amount})."),
                Action::SendChat { text, platform } => {
                    if text.trim().is_empty() || text.chars().count() > crate::bot::MAX_MESSAGE_CHARS {
                        return bad("Chat messages are 1–500 characters.");
                    }
                    if platform.as_deref().is_some_and(|p| !crate::overlays::PLATFORMS.contains(&p)) {
                        return bad("Unknown platform.");
                    }
                }
                Action::Wait { seconds } => {
                    if !seconds.is_finite() || !(0.1..=MAX_TOTAL_WAIT_SECS).contains(seconds) {
                        return bad("Waits are 0.1 to 600 seconds.");
                    }
                    waited += seconds;
                }
                Action::SetVariable { name, value, .. } if !valid_var(name) || value.chars().count() > 200 => {
                    return bad("Variable names are 1–40 letters, digits or _; values up to 200 characters.");
                }
                Action::PluginAction { plugin_id, action, params } if plugin_id.is_empty() || action.is_empty() || serde_json::to_string(params).map_or(true, |s| s.len() > 10_000) => {
                    return bad("Choose a plugin action.");
                }
                Action::PlaySound { path, volume, .. } => {
                    let p = std::path::Path::new(path);
                    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                    if !p.is_absolute() || !SOUND_EXTENSIONS.contains(&ext.as_str()) {
                        return bad("Choose a sound file (MP3, WAV, OGG, FLAC, M4A, AAC or Opus).");
                    }
                    if *volume > 100 {
                        return bad("The volume is 0 to 100%.");
                    }
                }
                Action::ShowAlert { overlay_id, widget_id, text } => {
                    if overlay_id.is_empty() || widget_id.is_empty() {
                        return bad("Choose an overlay and an Alerts widget.");
                    }
                    if text.trim().is_empty() || text.chars().count() > 300 {
                        return bad("Alert text is 1–300 characters.");
                    }
                }
                Action::StreamerBotAction { action_id, name, args } => {
                    if action_id.is_empty() && name.trim().is_empty() {
                        return bad("Choose a Streamer.bot action.");
                    }
                    if args.len() > 20 || args.iter().any(|(k, v)| k.trim().is_empty() || k.len() > 60 || v.chars().count() > 500) {
                        return bad("Up to 20 arguments, each with a name and at most 500 characters.");
                    }
                }
                Action::VtubeHotkey { hotkey_id, .. } if hotkey_id.is_empty() => return bad("Choose a VTube Studio hotkey."),
                Action::VtubeExpression { file, .. } if !file.ends_with(".exp3.json") => return bad("Choose a VTube Studio expression."),
                Action::VtubeModel { model_id, .. } if model_id.is_empty() => return bad("Choose a VTube Studio model."),
                Action::DiscordMessage { text, .. } if text.trim().is_empty() || text.chars().count() > 1_800 => return bad("Discord messages are 1–1,800 characters."),
                _ => {}
            }
        }
        if waited > MAX_TOTAL_WAIT_SECS {
            return bad("Waits in one workflow can add up to 10 minutes at most.");
        }
        Ok(())
    }
}

// ------------------------------------------------------------------ storage

const COLS: &str = "id, name, enabled, trigger, conditions, actions, cooldown_secs, created_at, updated_at";

type Row = (String, String, bool, String, String, String, u32, i64, i64);

fn read(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?))
}

fn to_workflow(t: Row) -> CoreResult<Workflow> {
    Ok(Workflow {
        id: t.0,
        name: t.1,
        enabled: t.2,
        trigger: serde_json::from_str(&t.3)?,
        conditions: serde_json::from_str(&t.4)?,
        actions: serde_json::from_str(&t.5)?,
        cooldown_secs: t.6,
        created_at: t.7,
        updated_at: t.8,
    })
}

pub fn list(conn: &Connection) -> CoreResult<Vec<Workflow>> {
    let mut st = conn.prepare(&format!("SELECT {COLS} FROM automation_workflows ORDER BY position, created_at"))?;
    let rows = st.query_map([], read)?.collect::<Result<Vec<_>, _>>()?;
    rows.into_iter().map(to_workflow).collect()
}

pub fn get(conn: &Connection, id: &str) -> CoreResult<Workflow> {
    let row = conn.query_row(&format!("SELECT {COLS} FROM automation_workflows WHERE id = ?1"), [id], read).optional()?;
    to_workflow(row.ok_or_else(|| CoreError::NotFound("The workflow".into()))?)
}

fn taken(conn: &Connection, name: &str, except: &str) -> CoreResult<bool> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM automation_workflows WHERE name = ?1 AND id <> ?2", params![name.trim(), except], |r| r.get(0))?;
    Ok(n > 0)
}

pub fn create(conn: &Connection, input: &WorkflowInput) -> CoreResult<Workflow> {
    input.validate()?;
    if taken(conn, &input.name, "")? {
        return Err(CoreError::Conflict(format!("A workflow named \"{}\" already exists.", input.name.trim())));
    }
    let id = uuid::Uuid::new_v4().to_string();
    let now = now_millis();
    let pos: i64 = conn.query_row("SELECT COALESCE(MAX(position), -1) + 1 FROM automation_workflows", [], |r| r.get(0))?;
    conn.execute(
        "INSERT INTO automation_workflows (id, name, enabled, trigger, conditions, actions, cooldown_secs, position, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
        params![
            id,
            input.name.trim(),
            input.enabled,
            serde_json::to_string(&input.trigger)?,
            serde_json::to_string(&input.conditions)?,
            serde_json::to_string(&input.actions)?,
            input.cooldown_secs,
            pos,
            now
        ],
    )?;
    get(conn, &id)
}

pub fn update(conn: &Connection, id: &str, input: &WorkflowInput) -> CoreResult<Workflow> {
    input.validate()?;
    if taken(conn, &input.name, id)? {
        return Err(CoreError::Conflict(format!("A workflow named \"{}\" already exists.", input.name.trim())));
    }
    let n = conn.execute(
        "UPDATE automation_workflows SET name = ?2, enabled = ?3, trigger = ?4, conditions = ?5, actions = ?6, cooldown_secs = ?7, updated_at = ?8 WHERE id = ?1",
        params![
            id,
            input.name.trim(),
            input.enabled,
            serde_json::to_string(&input.trigger)?,
            serde_json::to_string(&input.conditions)?,
            serde_json::to_string(&input.actions)?,
            input.cooldown_secs,
            now_millis()
        ],
    )?;
    if n == 0 {
        return Err(CoreError::NotFound("The workflow".into()));
    }
    get(conn, id)
}

pub fn set_enabled(conn: &Connection, id: &str, enabled: bool) -> CoreResult<Workflow> {
    let n = conn.execute("UPDATE automation_workflows SET enabled = ?2, updated_at = ?3 WHERE id = ?1", params![id, enabled, now_millis()])?;
    if n == 0 {
        return Err(CoreError::NotFound("The workflow".into()));
    }
    get(conn, id)
}

pub fn delete(conn: &Connection, id: &str) -> CoreResult<()> {
    conn.execute("DELETE FROM automation_workflows WHERE id = ?1", [id])?;
    Ok(())
}

/// Hotkeys already used by another workflow (and Rogue Studio's own).
/// Every enabled workflow's voice phrases, for the recognizer.
pub fn voice_commands(workflows: &[Workflow]) -> Vec<crate::voice::VoiceCommand> {
    workflows
        .iter()
        .filter(|w| w.enabled)
        .filter_map(|w| match &w.trigger {
            Trigger::VoiceCommand { phrases } => Some(crate::voice::VoiceCommand { workflow_id: w.id.clone(), workflow_name: w.name.clone(), phrases: phrases.clone() }),
            _ => None,
        })
        .collect()
}

pub fn hotkey_owner(conn: &Connection, accelerator: &str, except: &str) -> CoreResult<Option<String>> {
    for w in list(conn)? {
        if w.id != except
            && let Trigger::Hotkey { accelerator: a } = &w.trigger
            && a.eq_ignore_ascii_case(accelerator)
        {
            return Ok(Some(w.name));
        }
    }
    Ok(None)
}

pub fn vars(conn: &Connection) -> CoreResult<HashMap<String, String>> {
    let mut st = conn.prepare("SELECT name, value FROM automation_vars ORDER BY name")?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows.into_iter().collect())
}

pub fn set_var(conn: &Connection, name: &str, value: &str) -> CoreResult<()> {
    if !valid_var(name) {
        return Err(CoreError::validation("Variable names are 1–40 letters, digits or _."));
    }
    conn.execute(
        "INSERT INTO automation_vars (name, value, updated_at) VALUES (?1, ?2, ?3) ON CONFLICT(name) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![name, value, now_millis()],
    )?;
    Ok(())
}

pub fn delete_var(conn: &Connection, name: &str) -> CoreResult<()> {
    conn.execute("DELETE FROM automation_vars WHERE name = ?1", [name])?;
    Ok(())
}

// ------------------------------------------------------------------ events

#[derive(Debug, Clone, PartialEq)]
pub enum EventKind {
    Chat,
    Activity(ActivityKind),
    StreamStarted,
    StreamStopped,
    RecordingStarted,
    RecordingStopped,
    SceneChanged,
    Hotkey(String),
    /// A verified webhook for this workflow id.
    Webhook(String),
    /// An interval came due for this workflow id.
    Interval(String),
    /// "Run now" in the editor, for this workflow id.
    Manual(String),
    /// One of this workflow's voice phrases was heard.
    Voice(String),
    /// A plugin sent one of its declared events: (plugin id, event id).
    Plugin(String, String),
    /// The heart rate crossed this workflow's limit.
    HeartRate(String),
    /// Streamer.bot ran an action or (`custom`) broadcast an event.
    StreamerBot { custom: bool, name: String },
}

/// Something that happened, with the details placeholders can use.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Event {
    pub kind: Option<EventKind>,
    pub platform: String,
    pub user: String,
    pub role: Role,
    pub message: String,
    pub amount: String,
    pub scene_id: String,
    pub payload: serde_json::Value,
    /// Workflows whose steps led to this event (loop protection).
    pub chain: Vec<String>,
}

impl Event {
    pub fn new(kind: EventKind) -> Self {
        Event { kind: Some(kind), ..Default::default() }
    }
    /// An event caused by a step of `workflow` in a run that was itself
    /// caused by `parent`.
    pub fn caused_by(mut self, parent: &Event, workflow: &str) -> Self {
        self.chain = parent.chain.clone();
        // A Stream Deck key acts without a workflow.
        if !workflow.is_empty() {
            self.chain.push(workflow.to_string());
        }
        self
    }
}

/// The first number in a platform's amount text: "100 bits" → 100,
/// "€5.00" → 5, "42 viewers" → 42, "for 3 months" → 3.
pub fn amount_number(text: &str) -> Option<f64> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let num: String = text[start..].chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',').filter(|c| *c != ',').collect();
    num.trim_end_matches('.').parse().ok()
}

fn matches(trigger: &Trigger, wf_id: &str, ev: &Event) -> bool {
    let Some(kind) = &ev.kind else { return false };
    match (trigger, kind) {
        (_, EventKind::Manual(id)) => id == wf_id,
        (Trigger::ChatCommand { command, min_role }, EventKind::Chat) => {
            let first = ev.message.split_whitespace().next().unwrap_or("");
            first.starts_with('!') && normalize_command(first) == normalize_command(command) && ev.role >= *min_role
        }
        (Trigger::ChatKeyword { text, min_role }, EventKind::Chat) => ev.message.to_lowercase().contains(&text.trim().to_lowercase()) && ev.role >= *min_role,
        (Trigger::Activity { kind: k, min_amount, contains }, EventKind::Activity(a)) => {
            let text = contains.trim().to_lowercase();
            k == a
                && (*min_amount <= 0.0 || amount_number(&ev.amount).is_some_and(|n| n >= *min_amount))
                && (text.is_empty() || ev.amount.to_lowercase().contains(&text) || ev.message.to_lowercase().contains(&text))
        }
        (Trigger::StreamStarted, EventKind::StreamStarted)
        | (Trigger::StreamStopped, EventKind::StreamStopped)
        | (Trigger::RecordingStarted, EventKind::RecordingStarted)
        | (Trigger::RecordingStopped, EventKind::RecordingStopped) => true,
        (Trigger::SceneChanged { scene_id }, EventKind::SceneChanged) => scene_id.as_deref().is_none_or(|s| s == ev.scene_id),
        (Trigger::Hotkey { accelerator }, EventKind::Hotkey(a)) => accelerator.eq_ignore_ascii_case(a),
        (Trigger::Webhook, EventKind::Webhook(id)) | (Trigger::Interval { .. }, EventKind::Interval(id)) | (Trigger::VoiceCommand { .. }, EventKind::Voice(id)) | (Trigger::HeartRate { .. }, EventKind::HeartRate(id)) => id == wf_id,
        (Trigger::StreamerBot { custom, name }, EventKind::StreamerBot { custom: c, name: n }) => custom == c && ((*custom && name.trim().is_empty()) || name.trim().eq_ignore_ascii_case(n.trim())),
        (Trigger::PluginEvent { plugin_id, event }, EventKind::Plugin(p, e)) => plugin_id == p && event == e,
        _ => false,
    }
}

/// What conditions can look at.
pub struct Situation<'a> {
    pub live: bool,
    pub scene_id: &'a str,
    pub vars: &'a HashMap<String, String>,
    /// Local minutes since midnight.
    pub minute_of_day: u32,
}

fn compare(left: &str, op: Compare, right: &str) -> bool {
    let nums = (left.trim().parse::<f64>(), right.trim().parse::<f64>());
    match op {
        Compare::Contains => left.to_lowercase().contains(&right.to_lowercase()),
        Compare::Eq => match nums {
            (Ok(a), Ok(b)) => a == b,
            _ => left.eq_ignore_ascii_case(right),
        },
        Compare::Ne => !compare(left, Compare::Eq, right),
        _ => match nums {
            (Ok(a), Ok(b)) => match op {
                Compare::Gt => a > b,
                Compare::Ge => a >= b,
                Compare::Lt => a < b,
                _ => a <= b,
            },
            // Ordering needs numbers; anything else is false, not a guess.
            _ => false,
        },
    }
}

pub fn conditions_hold(conds: &[Condition], ev: &Event, s: &Situation) -> Result<(), String> {
    for c in conds {
        let ok = match c {
            Condition::Live { live } => s.live == *live,
            Condition::Scene { scene_id, is } => (s.scene_id == scene_id) == *is,
            Condition::Variable { name, op, value } => {
                let current = s.vars.get(name).map(String::as_str).unwrap_or("");
                compare(current, *op, &fill(value, ev, s.vars))
            }
            Condition::TimeBetween { from, to } => {
                let (a, b) = (parse_hhmm(from).unwrap_or(0), parse_hhmm(to).unwrap_or(0));
                if a <= b { (a..b).contains(&s.minute_of_day) } else { s.minute_of_day >= a || s.minute_of_day < b }
            }
            Condition::Platform { platform } => ev.platform == *platform,
            Condition::HeartRate { op, bpm } => live_value(s.vars, "heartRate").is_some_and(|v| compare(v, *op, &bpm.to_string())),
        };
        if !ok {
            return Err(match c {
                Condition::Live { live: true } => "not live".into(),
                Condition::Live { live: false } => "live".into(),
                Condition::Scene { .. } => "scene condition not met".into(),
                Condition::Variable { name, .. } => format!("variable {name} condition not met"),
                Condition::TimeBetween { from, to } => format!("outside {from}–{to}"),
                Condition::Platform { platform } => format!("not from {platform}"),
                Condition::HeartRate { .. } => match live_value(s.vars, "heartRate") {
                    Some(v) => format!("heart rate is {v}"),
                    None => "no heart rate".into(),
                },
            });
        }
    }
    Ok(())
}

/// A value from an integration (see [`LIVE_VALUES`]), if there is one now.
pub fn live_value<'a>(vars: &'a HashMap<String, String>, name: &str) -> Option<&'a str> {
    vars.get(&format!("{LIVE_PREFIX}{name}")).map(String::as_str)
}

/// Fills `{user}`, `{message}`, `{amount}`, `{platform}`, `{args}`, `{1}`…,
/// `{var.NAME}`, `{payload.a.b}` (webhooks) and the integration values
/// (`{heartRate}`…, "–" when there is none). Unknown placeholders stay.
pub fn fill(template: &str, ev: &Event, vars: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    let args: Vec<&str> = ev.message.split_whitespace().skip(1).collect();
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let key = &after[..close];
        let value: Option<String> = match key {
            "user" => Some(ev.user.clone()),
            "message" => Some(ev.message.clone()),
            "amount" => Some(ev.amount.clone()),
            "number" => Some(amount_number(&ev.amount).map(|n| n.to_string()).unwrap_or_default()),
            "platform" => Some(ev.platform.clone()),
            "args" => Some(args.join(" ")),
            k if k.parse::<usize>().is_ok_and(|n| n >= 1) => Some(args.get(k.parse::<usize>().unwrap() - 1).copied().unwrap_or("").to_string()),
            k if k.starts_with("var.") => Some(vars.get(&k[4..]).cloned().unwrap_or_default()),
            k if k.starts_with("payload.") => {
                let mut v = &ev.payload;
                for part in k[8..].split('.') {
                    v = &v[part];
                }
                Some(match v {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Null => String::new(),
                    other => other.to_string(),
                })
            }
            k if LIVE_VALUES.contains(&k) => Some(live_value(vars, k).unwrap_or("–").to_string()),
            _ => None,
        };
        match value {
            Some(v) => out.push_str(&v),
            None => {
                out.push('{');
                out.push_str(key);
                out.push('}');
            }
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

// ------------------------------------------------------------- decisions

#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    Run,
    /// The workflow is running; this trigger runs after it ([`Guard::finish`]).
    Queued,
    Skip(String),
}

/// Runtime state for safeguards: who ran when, what is running, intervals.
#[derive(Debug, Default)]
pub struct Guard {
    last_run: HashMap<String, i64>,
    recent: HashMap<String, VecDeque<i64>>,
    all_recent: VecDeque<i64>,
    running: HashSet<String>,
    queued: HashMap<String, VecDeque<Event>>,
    last_interval: HashMap<String, i64>,
    /// Heart-rate workflows whose limit was reached and not yet left again.
    heart_reached: HashSet<String>,
}

impl Guard {
    /// Workflows this event triggers, each with whether it runs, waits in
    /// line or why not. A `Run` decision marks the workflow running until
    /// [`Guard::finish`].
    pub fn decide(&mut self, workflows: &[Workflow], ev: &Event, s: &Situation, now_ms: i64) -> Vec<(Workflow, Decision)> {
        let mut out = Vec::new();
        let manual = matches!(ev.kind, Some(EventKind::Manual(_)));
        for w in workflows.iter().filter(|w| (w.enabled || manual) && matches(&w.trigger, &w.id, ev)) {
            let mut d = self.check(w, ev, s, now_ms, manual);
            if d == Decision::Run && self.running.contains(&w.id) {
                let q = self.queued.entry(w.id.clone()).or_default();
                d = if q.len() < MAX_QUEUED {
                    q.push_back(ev.clone());
                    Decision::Queued
                } else {
                    Decision::Skip(format!("still running with {MAX_QUEUED} more waiting"))
                };
            }
            if d == Decision::Run || d == Decision::Queued {
                self.running.insert(w.id.clone());
                self.last_run.insert(w.id.clone(), now_ms);
                self.recent.entry(w.id.clone()).or_default().push_back(now_ms);
                self.all_recent.push_back(now_ms);
            }
            out.push((w.clone(), d));
        }
        out
    }

    fn check(&mut self, w: &Workflow, ev: &Event, s: &Situation, now: i64, manual: bool) -> Decision {
        if ev.chain.iter().any(|id| id == &w.id) {
            return Decision::Skip("would trigger itself in a loop".into());
        }
        if ev.chain.len() >= MAX_CHAIN_DEPTH {
            return Decision::Skip(format!("more than {MAX_CHAIN_DEPTH} workflows in a chain"));
        }
        let minute_ago = now - 60_000;
        let q = self.recent.entry(w.id.clone()).or_default();
        while q.front().is_some_and(|t| *t <= minute_ago) {
            q.pop_front();
        }
        while self.all_recent.front().is_some_and(|t| *t <= minute_ago) {
            self.all_recent.pop_front();
        }
        if q.len() >= MAX_RUNS_PER_MINUTE {
            return Decision::Skip(format!("ran {MAX_RUNS_PER_MINUTE} times in the last minute"));
        }
        if self.all_recent.len() >= MAX_TOTAL_RUNS_PER_MINUTE {
            return Decision::Skip("too many automation runs in the last minute".into());
        }
        if !manual {
            if let Some(last) = self.last_run.get(&w.id)
                && now - last < w.cooldown_secs as i64 * 1000
            {
                return Decision::Skip("cooling down".into());
            }
            if let Err(why) = conditions_hold(&w.conditions, ev, s) {
                return Decision::Skip(why);
            }
        }
        Decision::Run
    }

    /// The run ended. Returns the next waiting trigger, if any: the
    /// workflow stays running and the caller runs it for that event.
    pub fn finish(&mut self, workflow_id: &str) -> Option<Event> {
        let next = self.queued.get_mut(workflow_id).and_then(VecDeque::pop_front);
        if next.is_none() {
            self.running.remove(workflow_id);
        }
        next
    }

    /// Drops waiting triggers (the workflow was turned off or deleted).
    pub fn clear_queue(&mut self, workflow_id: &str) {
        self.queued.remove(workflow_id);
    }

    pub fn is_running(&self, workflow_id: &str) -> bool {
        self.running.contains(workflow_id)
    }

    /// Heart-rate workflows whose limit this reading reaches. Each fires once
    /// per crossing: the rate must move back by [`HEART_RATE_MARGIN`] first.
    pub fn heart_rate(&mut self, workflows: &[Workflow], bpm: u32) -> Vec<String> {
        let mut due = Vec::new();
        for w in workflows.iter().filter(|w| w.enabled) {
            let Trigger::HeartRate { above, bpm: limit } = &w.trigger else { continue };
            let reached = if *above { bpm >= *limit } else { bpm <= *limit };
            let left = if *above { bpm + HEART_RATE_MARGIN <= *limit } else { bpm >= *limit + HEART_RATE_MARGIN };
            if reached && self.heart_reached.insert(w.id.clone()) {
                due.push(w.id.clone());
            } else if left {
                self.heart_reached.remove(&w.id);
            }
        }
        due
    }

    /// Interval workflows due now. The first check after start only sets the clock.
    pub fn due_intervals(&mut self, workflows: &[Workflow], live: bool, now_ms: i64) -> Vec<String> {
        let mut due = Vec::new();
        for w in workflows.iter().filter(|w| w.enabled) {
            if let Trigger::Interval { minutes, only_when_live } = &w.trigger {
                let last = *self.last_interval.entry(w.id.clone()).or_insert(now_ms);
                if now_ms - last >= *minutes as i64 * 60_000 {
                    self.last_interval.insert(w.id.clone(), now_ms);
                    if !*only_when_live || live {
                        due.push(w.id.clone());
                    }
                }
            }
        }
        due
    }
}

/// One step's result, for the run log.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StepRecord {
    pub action: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Outcome {
    Running,
    Done,
    Failed { error: String },
    Skipped { reason: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunRecord {
    pub seq: u64,
    pub at: i64,
    pub workflow_id: String,
    pub workflow_name: String,
    pub trigger: String,
    pub outcome: Outcome,
    pub steps: Vec<StepRecord>,
}

// ------------------------------------------------------------ run log store

/// How many runs the log keeps.
pub const RUN_LOG_CAP: usize = 200;

/// Saves a run (new or updated) and drops the oldest beyond the cap.
pub fn save_run(conn: &Connection, r: &RunRecord) -> CoreResult<()> {
    let outcome = serde_json::to_string(&r.outcome)?;
    let steps = serde_json::to_string(&r.steps)?;
    conn.execute(
        "INSERT INTO automation_runs (seq, at, workflow_id, workflow_name, trigger_text, outcome, steps) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(seq) DO UPDATE SET outcome = excluded.outcome, steps = excluded.steps",
        params![r.seq as i64, r.at, r.workflow_id, r.workflow_name, r.trigger, outcome, steps],
    )?;
    conn.execute(
        "DELETE FROM automation_runs WHERE seq <= (SELECT seq FROM automation_runs ORDER BY seq DESC LIMIT 1 OFFSET ?1)",
        [RUN_LOG_CAP as i64],
    )?;
    Ok(())
}

/// The saved runs, oldest first. A run still marked as running was cut off
/// when Rogue Studio closed, so it is shown as failed.
pub fn load_runs(conn: &Connection) -> CoreResult<Vec<RunRecord>> {
    let mut st = conn.prepare(
        "SELECT seq, at, workflow_id, workflow_name, trigger_text, outcome, steps FROM (
             SELECT * FROM automation_runs ORDER BY seq DESC LIMIT ?1) ORDER BY seq",
    )?;
    let rows = st
        .query_map([RUN_LOG_CAP as i64], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .map(|(seq, at, workflow_id, workflow_name, trigger, outcome, steps)| {
            let outcome = match serde_json::from_str(&outcome) {
                Ok(Outcome::Running) | Err(_) => Outcome::Failed { error: "Rogue Studio closed before this run finished.".into() },
                Ok(o) => o,
            };
            RunRecord {
                seq: seq.max(0) as u64,
                at,
                workflow_id,
                workflow_name,
                trigger,
                outcome,
                steps: serde_json::from_str(&steps).unwrap_or_default(),
            }
        })
        .collect())
}

/// Empties the run log.
pub fn clear_runs(conn: &Connection) -> CoreResult<()> {
    conn.execute("DELETE FROM automation_runs", [])?;
    Ok(())
}

#[cfg(test)]
mod tests;
