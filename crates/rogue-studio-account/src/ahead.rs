//! What's coming up for somebody in the other Rogue products: their own events,
//! matches and work with a date. Only for who switched that on at Rogue ID
//! (`plans.read`); it's never kept on this computer.

use serde::{Deserialize, Serialize};

use crate::{Error, Online, net};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Ahead {
    pub id: String,
    /// "Rogue Events"
    pub name: String,
    pub title: String,
    /// "You host it"
    pub why: String,
    /// In milliseconds.
    pub at: i64,
    /// Only a day, without a time.
    pub day: bool,
    /// Where it is, in the browser. Never given to the page of the program.
    #[serde(skip_serializing)]
    pub url: String,
}

#[derive(Deserialize)]
struct List {
    ahead: Vec<Ahead>,
}

/// Only a web address that this program may hand to the browser.
fn safe(url: &str) -> bool {
    let local = cfg!(debug_assertions) && ["http://127.0.0.1:", "http://localhost:"].iter().any(|l| url.starts_with(l));
    let host = url.strip_prefix("https://").map(|r| r.split(['/', '?', '#']).next().unwrap_or(""));
    (local || host.is_some_and(|h| !h.is_empty() && !h.contains('@')))
        && url.len() < 2000
        && !url.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\' | '<' | '>'))
}

fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect()
}

impl Online<'_> {
    /// `None`: they didn't switch it on for Rogue Studio, or switched it off.
    pub async fn ahead(&self) -> Result<Option<Vec<Ahead>>, Error> {
        let r = rogue_studio_chat::http()
            .get(format!("{}/v1/ahead", self.at.backups))
            .timeout(std::time::Duration::from_secs(15))
            .bearer_auth(self.access.expose_secret())
            .send()
            .await
            .map_err(net)?;
        match r.status().as_u16() {
            200 => {}
            401 => return Err(Error::SignedOut),
            // 404: a service from before this was there.
            403 | 404 => return Ok(None),
            _ => return Err(Error::Offline),
        }
        let list = r.json::<List>().await.map_err(net)?.ahead;
        Ok(Some(
            list.into_iter()
                .filter(|a| safe(&a.url))
                .take(20)
                .map(|a| Ahead { name: clean(&a.name, 40), title: clean(&a.title, 160), why: clean(&a.why, 60), ..a })
                .collect(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_go_to_the_browser() {
        assert!(safe("https://events.example.org/auth/oidc?to=%2Fe%2Fcup"));
        assert!(safe("http://localhost:4700/x"), "for trying it out, never in a release");
        for bad in ["", "https://", "https:///x", "http://events.example.org", "file:///etc/passwd", "javascript:alert(1)", "https://a@evil.org/", "https://a.org/ x", "https://a.org/\"x", "rogue-studio://x", "http://localhost.evil.org"] {
            assert!(!safe(bad), "{bad}");
        }
    }

    #[test]
    fn the_address_stays_on_this_side() {
        let a: Ahead = serde_json::from_str(r#"{"id":"1","product":"events","name":"Rogue Events","title":"Cup","why":"You host it","at":5,"day":false,"url":"https://e.org/x"}"#).unwrap();
        assert_eq!(a.url, "https://e.org/x");
        assert!(!serde_json::to_string(&a).unwrap().contains("e.org"));
        assert_eq!(clean("a\u{7}b\nc", 2), "ab");
    }
}
