//! The title and category of your stream, on the platforms whose API lets the
//! channel's own sign-in change them: Twitch, YouTube (title) and Kick.

use rogue_studio_core::secrets::SecretString;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::auth::AuthError;
use crate::{Endpoints, kick, youtube};

/// Twitch's permission for this; sign-ins from before it lack it.
pub const TWITCH_SCOPE: &str = "channel:manage:broadcast";
pub const TWITCH_TITLE_MAX: usize = 140;
pub const YOUTUBE_TITLE_MAX: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamInfo {
    pub title: String,
    pub category: Option<Category>,
}

/// What changes; the rest stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    pub title: Option<String>,
    pub category_id: Option<String>,
}

async fn answer(req: reqwest::RequestBuilder, platform: &str) -> Result<Value, AuthError> {
    let resp = req
        .send()
        .await
        .map_err(|e| AuthError::Other(format!("Could not reach {platform}: {}", rogue_studio_core::redact::sanitize(&e.without_url().to_string()))))?;
    let status = resp.status().as_u16();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    match status {
        200..=299 => Ok(body),
        401 => Err(AuthError::Unauthorized),
        _ => {
            let why = body["error"]["message"].as_str().or(body["message"].as_str()).unwrap_or("").trim();
            Err(AuthError::Other(if why.is_empty() { format!("{platform} refused this (HTTP {status}).") } else { format!("{platform} refused this: {why}") }))
        }
    }
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// No category is an empty name, or number 0.
fn category(id: &Value, name: &Value) -> Option<Category> {
    let c = Category { id: text(id), name: text(name) };
    (!c.name.is_empty() && !c.id.is_empty()).then_some(c)
}

fn categories(list: &Value) -> Vec<Category> {
    list.as_array().into_iter().flatten().filter_map(|c| category(&c["id"], &c["name"])).take(20).collect()
}

// ------------------------------------------------------------------ Twitch

pub struct Twitch<'a> {
    pub ep: &'a Endpoints,
    pub client_id: &'a str,
    pub token: &'a SecretString,
    pub broadcaster_id: &'a str,
}

impl Twitch<'_> {
    fn req(&self, m: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        crate::http().request(m, format!("{}{path}", self.ep.helix_base)).header("Client-Id", self.client_id).bearer_auth(self.token.expose_secret())
    }
    pub async fn get(&self) -> Result<StreamInfo, AuthError> {
        let v = answer(self.req(reqwest::Method::GET, "/channels").query(&[("broadcaster_id", self.broadcaster_id)]), "Twitch").await?;
        let c = &v["data"][0];
        Ok(StreamInfo { title: text(&c["title"]), category: category(&c["game_id"], &c["game_name"]) })
    }
    pub async fn search(&self, query: &str) -> Result<Vec<Category>, AuthError> {
        let v = answer(self.req(reqwest::Method::GET, "/search/categories").query(&[("query", query), ("first", "20")]), "Twitch").await?;
        Ok(categories(&v["data"]))
    }
    pub async fn set(&self, change: &Change) -> Result<(), AuthError> {
        let mut body = Map::new();
        if let Some(t) = &change.title {
            body.insert("title".into(), json!(t));
        }
        if let Some(c) = &change.category_id {
            body.insert("game_id".into(), json!(c));
        }
        answer(self.req(reqwest::Method::PATCH, "/channels").query(&[("broadcaster_id", self.broadcaster_id)]).json(&body), "Twitch").await.map(|_| ())
    }
}

// ----------------------------------------------------------------- YouTube

pub struct Youtube<'a> {
    pub ep: &'a youtube::Endpoints,
    pub token: &'a SecretString,
}

impl Youtube<'_> {
    fn req(&self, m: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        crate::http().request(m, format!("{}{path}", self.ep.api)).bearer_auth(self.token.expose_secret())
    }
    /// The stream that's on, or else the next one: (video id, its title).
    async fn broadcast(&self) -> Result<(String, String), AuthError> {
        for status in ["active", "upcoming"] {
            let v = answer(self.req(reqwest::Method::GET, "/liveBroadcasts").query(&[("part", "snippet"), ("broadcastStatus", status), ("broadcastType", "all")]), "YouTube").await?;
            // Of several, the first to start.
            let mut all: Vec<&Value> = v["items"].as_array().into_iter().flatten().collect();
            all.sort_by_key(|b| text(&b["snippet"]["scheduledStartTime"]));
            if let Some(b) = all.first() {
                return Ok((text(&b["id"]), text(&b["snippet"]["title"])));
            }
        }
        Err(AuthError::Other("YouTube has no stream of yours that's live or planned. Go live, or plan one in YouTube Studio, then set the title here.".into()))
    }
    pub async fn get(&self) -> Result<StreamInfo, AuthError> {
        self.broadcast().await.map(|(_, title)| StreamInfo { title, category: None })
    }
    pub async fn set(&self, change: &Change) -> Result<(), AuthError> {
        let Some(title) = &change.title else { return Ok(()) };
        let (id, _) = self.broadcast().await?;
        let v = answer(self.req(reqwest::Method::GET, "/videos").query(&[("part", "snippet"), ("id", id.as_str())]), "YouTube").await?;
        let was = &v["items"][0]["snippet"];
        if !was.is_object() {
            return Err(AuthError::Other("YouTube couldn't find your stream.".into()));
        }
        // YouTube empties what a change leaves out: everything else goes back as it was.
        let mut snippet = Map::new();
        for k in ["description", "tags", "categoryId", "defaultLanguage", "defaultAudioLanguage"] {
            if !was[k].is_null() {
                snippet.insert(k.into(), was[k].clone());
            }
        }
        snippet.insert("title".into(), json!(title));
        answer(self.req(reqwest::Method::PUT, "/videos").query(&[("part", "snippet")]).json(&json!({ "id": id, "snippet": snippet })), "YouTube").await.map(|_| ())
    }
}

// -------------------------------------------------------------------- Kick

pub struct Kick<'a> {
    pub ep: &'a kick::Endpoints,
    pub token: &'a SecretString,
}

impl Kick<'_> {
    fn req(&self, m: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        crate::http().request(m, format!("{}{path}", self.ep.api)).bearer_auth(self.token.expose_secret())
    }
    /// Without a name, Kick answers with the signed-in channel: the one that `set` changes.
    pub async fn get(&self) -> Result<StreamInfo, AuthError> {
        let v = answer(self.req(reqwest::Method::GET, "/channels"), "Kick").await?;
        let c = &v["data"][0];
        Ok(StreamInfo { title: text(&c["stream_title"]), category: category(&c["category"]["id"], &c["category"]["name"]) })
    }
    pub async fn search(&self, query: &str) -> Result<Vec<Category>, AuthError> {
        let v = answer(self.req(reqwest::Method::GET, "/categories").query(&[("q", query)]), "Kick").await?;
        Ok(categories(&v["data"]))
    }
    pub async fn set(&self, change: &Change) -> Result<(), AuthError> {
        let mut body = Map::new();
        if let Some(t) = &change.title {
            body.insert("stream_title".into(), json!(t));
        }
        if let Some(c) = &change.category_id {
            let id: u64 = c.parse().map_err(|_| AuthError::Other("Choose a category from the list.".into()))?;
            body.insert("category_id".into(), json!(id));
        }
        answer(self.req(reqwest::Method::PATCH, "/channels").json(&body), "Kick").await.map(|_| ())
    }
}
