//! Title and category of the stream, for every platform the bot is signed in
//! to that lets us change them (Twitch, YouTube, Kick).

use rogue_studio_chat::auth::AuthError;
use rogue_studio_chat::stream_info::{Category, Change, Kick, StreamInfo, TWITCH_SCOPE, TWITCH_TITLE_MAX, Twitch, YOUTUBE_TITLE_MAX, Youtube};
use rogue_studio_chat::{kick, youtube};
use rogue_studio_core::secrets::SecretString;
use serde::Serialize;
use tauri::State;

use crate::bot::{self, BotState, Platform};
use crate::state::AppState;

type CmdResult<T> = Result<T, rogue_studio_core::error::ErrorPayload>;

const PLATFORMS: [Platform; 3] = [Platform::Twitch, Platform::Youtube, Platform::Kick];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    pub platform: Platform,
    pub name: &'static str,
    pub title: String,
    pub category: Option<Category>,
    /// YouTube has no list of games to choose from.
    pub has_categories: bool,
    /// Why it can't be changed now, in words for the person.
    pub problem: Option<String>,
}

enum Do<'a> {
    Get,
    Search(&'a str),
    Set(&'a Change),
}

enum Done {
    Info(StreamInfo),
    Found(Vec<Category>),
    Set,
}

fn again(p: Platform) -> String {
    format!("Sign in to {} again, under Bot & Commands: changing the title is a new permission.", p.name())
}

/// One call; a sign-in that ran out is renewed once.
async fn call(state: &AppState, bot: &BotState, p: Platform, what: Do<'_>) -> Result<Done, String> {
    let s = bot::settings(state, p).map_err(|e| e.message)?;
    if p == Platform::Twitch {
        let (token, who) = bot::twitch_token(state, &bot.ep.twitch, &s.client_id).await.map_err(|e| e.message)?;
        if !matches!(what, Do::Search(_)) {
            if !who.login.eq_ignore_ascii_case(s.channel.trim().trim_start_matches(['#', '@'])) && !s.channel.is_empty() {
                return Err(format!("You're signed in as {}. Only the channel's own account can change the title of {}.", who.login, s.channel));
            }
            if !who.scopes.iter().any(|x| x == TWITCH_SCOPE) {
                return Err(again(p));
            }
        }
        let t = Twitch { ep: &bot.ep.twitch, client_id: &s.client_id, token: &token, broadcaster_id: &who.user_id };
        return match what {
            Do::Get => t.get().await.map(Done::Info),
            Do::Search(q) => t.search(q).await.map(Done::Found),
            Do::Set(c) => t.set(c).await.map(|()| Done::Set),
        }
        .map_err(|e| if matches!(e, AuthError::Unauthorized) { again(p) } else { e.to_string() });
    }
    let mut tokens = bot::tokens(state, p).ok_or_else(|| format!("Sign in to {} first.", p.name()))?;
    for attempt in 0..2 {
        let r = with_token(bot, p, &tokens.access, &what).await;
        match r {
            Err(AuthError::Unauthorized) if attempt == 0 => {
                let refresh = tokens.refresh.as_ref().ok_or_else(|| again(p))?;
                let secret = bot::secret(state, p, "client-secret");
                tokens = match p {
                    Platform::Youtube => {
                        let creds = youtube::Creds { client_id: s.client_id.clone(), client_secret: secret.ok_or_else(|| again(p))? };
                        youtube::refresh(&bot.ep.youtube, &creds, refresh).await?
                    }
                    _ => kick::refresh(&bot.ep.kick, &kick::Creds { client_id: s.client_id.clone(), client_secret: secret }, refresh).await?,
                };
                bot::store_tokens(state, p, &tokens).map_err(|e| e.message)?;
            }
            Err(AuthError::Unauthorized) => return Err(again(p)),
            r => return r.map_err(|e| e.to_string()),
        }
    }
    Err(again(p))
}

async fn with_token(bot: &BotState, p: Platform, token: &SecretString, what: &Do<'_>) -> Result<Done, AuthError> {
    if p == Platform::Youtube {
        let y = Youtube { ep: &bot.ep.youtube, token };
        return match what {
            Do::Get => y.get().await.map(Done::Info),
            Do::Search(_) => Ok(Done::Found(Vec::new())),
            Do::Set(c) => y.set(c).await.map(|()| Done::Set),
        };
    }
    let k = Kick { ep: &bot.ep.kick, token };
    match what {
        Do::Get => k.get().await.map(Done::Info),
        Do::Search(q) => k.search(q).await.map(Done::Found),
        Do::Set(c) => k.set(c).await.map(|()| Done::Set),
    }
}

/// Every platform the person is signed in to; empty when there's none.
#[tauri::command]
pub async fn get_stream_info(state: State<'_, AppState>, bot: State<'_, BotState>) -> CmdResult<Vec<PlatformInfo>> {
    let mut out = Vec::new();
    for p in PLATFORMS {
        if !bot::signed_in(&state, p, &bot::settings(&state, p)?) {
            continue;
        }
        let (info, problem) = match call(&state, &bot, p, Do::Get).await {
            Ok(Done::Info(i)) => (i, None),
            Ok(_) => continue,
            Err(e) => (StreamInfo { title: String::new(), category: None }, Some(e)),
        };
        out.push(PlatformInfo { platform: p, name: p.name(), title: info.title, category: info.category, has_categories: p != Platform::Youtube, problem });
    }
    Ok(out)
}

#[tauri::command]
pub async fn search_stream_categories(state: State<'_, AppState>, bot: State<'_, BotState>, platform: String, query: String) -> CmdResult<Vec<Category>> {
    let p = bot::platform(&platform)?;
    let q = query.trim();
    if q.is_empty() || q.chars().count() > 100 || !PLATFORMS.contains(&p) {
        return Ok(Vec::new());
    }
    match call(&state, &bot, p, Do::Search(q)).await.map_err(bot::err)? {
        Done::Found(l) => Ok(l),
        _ => Ok(Vec::new()),
    }
}

#[tauri::command]
pub async fn set_stream_info(state: State<'_, AppState>, bot: State<'_, BotState>, platform: String, title: Option<String>, category_id: Option<String>) -> CmdResult<()> {
    let p = bot::platform(&platform)?;
    if !PLATFORMS.contains(&p) {
        return Err(bot::invalid("The title can't be changed there."));
    }
    let title = title.map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "));
    if let Some(t) = &title {
        let max = if p == Platform::Youtube { YOUTUBE_TITLE_MAX } else { TWITCH_TITLE_MAX };
        if t.is_empty() {
            return Err(bot::invalid("Give your stream a title."));
        }
        if t.chars().count() > max {
            return Err(bot::invalid(format!("{} takes titles up to {max} characters.", p.name())));
        }
        if p == Platform::Youtube && t.contains(['<', '>']) {
            return Err(bot::invalid("YouTube doesn't take < and > in a title."));
        }
    }
    if title.is_none() && category_id.is_none() {
        return Ok(());
    }
    call(&state, &bot, p, Do::Set(&Change { title, category_id })).await.map_err(bot::err)?;
    tracing::info!(platform = p.key(), "stream title or category changed");
    Ok(())
}
