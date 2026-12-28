//! Chat filters: blocked terms, links, excessive capitals.

use serde::{Deserialize, Serialize};

use super::{BotAction, ChatMessage, Role, clip};
use crate::{CoreError, CoreResult};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ModAction {
    /// Remove the message.
    Delete,
    /// Remove the message and post the warning.
    Warn,
    /// Remove the user's messages and mute them for a while.
    Timeout { seconds: u32 },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FilterRule {
    pub enabled: bool,
    pub action: ModAction,
    /// This role and above are never filtered.
    pub exempt: Role,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ModerationConfig {
    pub terms: FilterRule,
    pub blocked_terms: Vec<String>,
    pub links: FilterRule,
    pub allowed_domains: Vec<String>,
    pub permit_seconds: u32,
    pub caps: FilterRule,
    pub caps_min_length: u32,
    pub caps_max_percent: u32,
    /// Posted with Warn; `{user}` and `{reason}` are replaced.
    pub warning: String,
}

impl Default for ModerationConfig {
    fn default() -> Self {
        ModerationConfig {
            terms: FilterRule { enabled: false, action: ModAction::Timeout { seconds: 600 }, exempt: Role::Moderator },
            blocked_terms: vec![],
            links: FilterRule { enabled: false, action: ModAction::Warn, exempt: Role::Subscriber },
            allowed_domains: vec!["twitch.tv".into(), "clips.twitch.tv".into(), "youtube.com".into(), "youtu.be".into()],
            permit_seconds: 60,
            caps: FilterRule { enabled: false, action: ModAction::Warn, exempt: Role::Vip },
            caps_min_length: 15,
            caps_max_percent: 70,
            warning: "{user}, please don't post {reason}.".into(),
        }
    }
}

impl ModerationConfig {
    pub fn validate(&self) -> CoreResult<()> {
        for r in [self.terms, self.links, self.caps] {
            if let ModAction::Timeout { seconds } = r.action
                && !(1..=1_209_600).contains(&seconds)
            {
                return Err(CoreError::validation("Timeouts must be between 1 second and 14 days."));
            }
        }
        if self.blocked_terms.len() > 1000 || self.blocked_terms.iter().any(|t| t.chars().count() > 100) {
            return Err(CoreError::validation("Use up to 1,000 blocked terms of at most 100 characters."));
        }
        if !(1..=100).contains(&self.caps_max_percent) || self.caps_min_length > 500 {
            return Err(CoreError::validation("Capitals: percentage 1-100, minimum length up to 500."));
        }
        if !(10..=3600).contains(&self.permit_seconds) {
            return Err(CoreError::validation("A permit lasts 10 seconds to 1 hour."));
        }
        if self.warning.chars().count() > 300 {
            return Err(CoreError::validation("The warning can be at most 300 characters."));
        }
        Ok(())
    }
}

/// `None`: the message is fine.
pub fn check(cfg: &ModerationConfig, msg: &ChatMessage, permitted: bool) -> Option<Vec<BotAction>> {
    let applies = |r: &FilterRule| r.enabled && msg.role < r.exempt;
    let (rule, reason) = if applies(&cfg.terms) && contains_blocked(&msg.text, &cfg.blocked_terms) {
        (cfg.terms, "blocked words")
    } else if applies(&cfg.links) && !permitted && has_link(&msg.text, &cfg.allowed_domains) {
        (cfg.links, "links")
    } else if applies(&cfg.caps) && too_many_caps(&msg.text, cfg.caps_min_length, cfg.caps_max_percent) {
        (cfg.caps, "so many capitals")
    } else {
        return None;
    };
    let mut out = Vec::new();
    match rule.action {
        ModAction::Delete => out.push(BotAction::Delete { message_id: msg.id.clone(), reason: reason.into() }),
        ModAction::Warn => {
            out.push(BotAction::Delete { message_id: msg.id.clone(), reason: reason.into() });
            let w = cfg.warning.replace("{user}", &msg.display_name).replace("{reason}", reason);
            if !w.trim().is_empty() {
                out.push(BotAction::Say { text: clip(&w), reply_to: None });
            }
        }
        ModAction::Timeout { seconds } => {
            out.push(BotAction::Timeout { user_id: msg.user_id.clone(), login: msg.login.clone(), seconds, reason: format!("Rogue Studio filter: {reason}") })
        }
    }
    Some(out)
}

fn contains_blocked(text: &str, terms: &[String]) -> bool {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    terms.iter().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).any(|t| {
        if t.contains(char::is_whitespace) || !t.chars().all(char::is_alphanumeric) {
            lower.contains(&t)
        } else {
            words.contains(&t.as_str())
        }
    })
}

/// Domains in the text that are not allowed (subdomains of allowed ones are fine).
fn has_link(text: &str, allowed: &[String]) -> bool {
    text.split_whitespace().filter_map(domain_of).any(|d| {
        !allowed.iter().map(|a| a.trim().to_lowercase()).filter(|a| !a.is_empty()).any(|a| d == a || d.ends_with(&format!(".{a}")))
    })
}

fn domain_of(token: &str) -> Option<String> {
    let t = token.trim_matches(|c: char| "()[]<>\"',!?".contains(c)).to_lowercase();
    let t = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://")).unwrap_or(&t);
    let host = t.split(['/', '?', '#']).next()?.split(':').next()?;
    let host = host.strip_prefix("www.").unwrap_or(host);
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|l| l.is_empty() || !l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) {
        return None;
    }
    let tld = labels.last()?;
    // A real top-level domain: letters only, 2-24 long ("v1.2" or "3.5" are not links).
    (tld.len() >= 2 && tld.len() <= 24 && tld.chars().all(|c| c.is_ascii_alphabetic())).then(|| host.to_string())
}

fn too_many_caps(text: &str, min_len: u32, max_pct: u32) -> bool {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    if (letters.len() as u32) < min_len.max(1) {
        return false;
    }
    let upper = letters.iter().filter(|c| c.is_uppercase()).count();
    upper * 100 > letters.len() * max_pct as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_detection() {
        let allowed = vec!["twitch.tv".to_string()];
        for t in ["check example.com", "go to https://evil.co/x", "WWW.SPAM.NET!", "bit.ly/abc"] {
            assert!(has_link(t, &allowed), "{t}");
        }
        for t in ["version 1.2.3", "clips.twitch.tv/abc", "twitch.tv/rogue", "ok... sure", "3.5 stars", "e.g. this"] {
            assert!(!has_link(t, &allowed), "{t}");
        }
    }

    #[test]
    fn caps_and_terms() {
        assert!(too_many_caps("THIS IS SO MUCH SHOUTING", 15, 70));
        assert!(!too_many_caps("OMG", 15, 70), "short messages are left alone");
        assert!(!too_many_caps("This Is Title Case Text Here", 15, 70));
        let terms = vec!["badword".to_string(), "two words".to_string()];
        assert!(contains_blocked("you BADWORD!", &terms));
        assert!(contains_blocked("say two  words... no: two words", &terms));
        assert!(!contains_blocked("badwords are different", &terms), "whole words only");
    }
}
