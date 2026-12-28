//! IRCv3 line parsing (tags, prefix, command, params) as Twitch sends it.

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Message {
    pub tags: HashMap<String, String>,
    /// `nick!user@host` or a server name.
    pub prefix: Option<String>,
    pub command: String,
    pub params: Vec<String>,
}

impl Message {
    pub fn nick(&self) -> Option<&str> {
        self.prefix.as_deref().map(|p| p.split('!').next().unwrap_or(p))
    }
    pub fn tag(&self, k: &str) -> Option<&str> {
        self.tags.get(k).map(String::as_str).filter(|v| !v.is_empty())
    }
    /// The last parameter (the "trailing" text).
    pub fn text(&self) -> &str {
        self.params.last().map(String::as_str).unwrap_or("")
    }
}

fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some(':') => out.push(';'),
            Some('s') => out.push(' '),
            Some('\\') => out.push('\\'),
            Some('r') => out.push('\r'),
            Some('n') => out.push('\n'),
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

pub fn parse(line: &str) -> Option<Message> {
    let mut rest = line.trim_end_matches(['\r', '\n']);
    let mut m = Message::default();
    if let Some(r) = rest.strip_prefix('@') {
        let (tags, after) = r.split_once(' ')?;
        for t in tags.split(';') {
            let (k, v) = t.split_once('=').unwrap_or((t, ""));
            m.tags.insert(k.to_string(), unescape(v));
        }
        rest = after.trim_start();
    }
    if let Some(r) = rest.strip_prefix(':') {
        let (p, after) = r.split_once(' ')?;
        m.prefix = Some(p.to_string());
        rest = after.trim_start();
    }
    let (cmd, mut rest) = match rest.split_once(' ') {
        Some((c, r)) => (c, r),
        None => (rest, ""),
    };
    if cmd.is_empty() {
        return None;
    }
    m.command = cmd.to_string();
    while !rest.is_empty() {
        if let Some(t) = rest.strip_prefix(':') {
            m.params.push(t.to_string());
            break;
        }
        match rest.split_once(' ') {
            Some((p, r)) => {
                if !p.is_empty() {
                    m.params.push(p.to_string());
                }
                rest = r;
            }
            None => {
                m.params.push(rest.to_string());
                break;
            }
        }
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_twitch_privmsg_with_tags() {
        let l = "@badge-info=;badges=moderator/1,subscriber/12;display-name=Ana\\sB;id=abc-1;user-id=42 :ana!ana@ana.tmi.twitch.tv PRIVMSG #rogue :hello there :)\r\n";
        let m = parse(l).unwrap();
        assert_eq!(m.command, "PRIVMSG");
        assert_eq!(m.nick(), Some("ana"));
        assert_eq!(m.params, ["#rogue", "hello there :)"]);
        assert_eq!(m.tag("display-name"), Some("Ana B"));
        assert_eq!(m.tag("badge-info"), None);
        assert_eq!(m.tag("badges"), Some("moderator/1,subscriber/12"));
    }

    #[test]
    fn parses_plain_lines() {
        assert_eq!(parse("PING :tmi.twitch.tv").unwrap().text(), "tmi.twitch.tv");
        let m = parse(":tmi.twitch.tv 001 justinfan1 :Welcome, GLHF!").unwrap();
        assert_eq!((m.command.as_str(), m.params.len()), ("001", 2));
        assert_eq!(parse(":tmi.twitch.tv RECONNECT").unwrap().command, "RECONNECT");
        assert!(parse("").is_none());
    }
}
