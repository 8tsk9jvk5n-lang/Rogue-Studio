//! Integrations (Milestone 10): other apps and services Rogue Studio talks
//! to. This module is the pure part: which services exist, the settings each
//! one needs, their validation and storage, and the list of paired
//! controllers (Stream Deck). `rogue-studio-integrations` holds the
//! connections; the desktop app wires them to overlays and automation.

use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::{CoreError, CoreResult, now_millis};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Service {
    Pulsoid,
    HypeRate,
    CrowdControl,
    Streamlabs,
    StreamElements,
    Tiltify,
    DonorDrive,
    StreamerBot,
    VtubeStudio,
    Discord,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FieldKind {
    Text,
    /// Kept in the OS keychain, never in the database or sent back to the UI.
    Secret,
    Port,
    Select,
}

/// One setting of a service; the UI builds its form from these.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub kind: FieldKind,
    pub required: bool,
    pub default: &'static str,
    /// (value, label), for `Select`.
    pub options: &'static [(&'static str, &'static str)],
}

const fn field(key: &'static str, label: &'static str, help: &'static str, kind: FieldKind, required: bool) -> Field {
    Field { key, label, help, kind, required, default: "", options: &[] }
}

const HOST: Field = Field { default: "127.0.0.1", ..field("host", "Address", "Leave as it is when the app runs on this computer.", FieldKind::Text, true) };

impl Service {
    pub const ALL: [Service; 10] = [
        Service::Pulsoid,
        Service::HypeRate,
        Service::CrowdControl,
        Service::Streamlabs,
        Service::StreamElements,
        Service::Tiltify,
        Service::DonorDrive,
        Service::StreamerBot,
        Service::VtubeStudio,
        Service::Discord,
    ];

    /// Same spelling as in JSON; also the `{platform}` of its events.
    pub fn key(self) -> &'static str {
        match self {
            Service::Pulsoid => "pulsoid",
            Service::HypeRate => "hypeRate",
            Service::CrowdControl => "crowdControl",
            Service::Streamlabs => "streamlabs",
            Service::StreamElements => "streamElements",
            Service::Tiltify => "tiltify",
            Service::DonorDrive => "donorDrive",
            Service::StreamerBot => "streamerBot",
            Service::VtubeStudio => "vtubeStudio",
            Service::Discord => "discord",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Service::Pulsoid => "Pulsoid",
            Service::HypeRate => "HypeRate",
            Service::CrowdControl => "Crowd Control",
            Service::Streamlabs => "Streamlabs",
            Service::StreamElements => "StreamElements",
            Service::Tiltify => "Tiltify",
            Service::DonorDrive => "Extra Life / DonorDrive",
            Service::StreamerBot => "Streamer.bot",
            Service::VtubeStudio => "VTube Studio",
            Service::Discord => "Discord",
        }
    }

    pub fn from_key(k: &str) -> Option<Service> {
        Service::ALL.into_iter().find(|s| s.key() == k)
    }

    /// Whether "Sign in" (approve in the browser) is offered.
    pub fn has_sign_in(self) -> bool {
        matches!(self, Service::Pulsoid | Service::CrowdControl)
    }

    pub fn fields(self) -> &'static [Field] {
        use FieldKind::*;
        match self {
            Service::Pulsoid => {
                const F: &[Field] = &[
                    field("clientId", "Client ID", "Only for signing in with the button: create an API client at pulsoid.net/ui/api-clients. Not needed with a token.", Text, false),
                    field("token", "Access token", "Filled in by signing in. Or create one yourself at pulsoid.net/ui/keys and paste it.", Secret, true),
                ];
                F
            }
            Service::HypeRate => {
                const F: &[Field] = &[
                    field("deviceId", "HypeRate ID", "The short code in the HypeRate app, e.g. AB12. \"internal-testing\" sends test values.", Text, true),
                    field("apiKey", "API key", "Request one at hyperate.io/api.", Secret, true),
                ];
                F
            }
            Service::CrowdControl => {
                const F: &[Field] = &[
                    field("appId", "Application ID", "Create a Signals app at dev.crowdcontrol.live (My Apps) and paste its ID (ccaid-…).", Text, false),
                    Field {
                        default: "request",
                        options: &[("request", "When a viewer sends it"), ("success", "When the game has run it")],
                        ..field("when", "Announce an effect", "A sent effect can still fail and be refunded.", Select, true)
                    },
                    field("token", "Sign-in", "", Secret, true),
                ];
                F
            }
            Service::Streamlabs => {
                const F: &[Field] = &[field("token", "Socket API token", "Streamlabs dashboard › Settings › API Settings › API Tokens › Your Socket API Token.", Secret, true)];
                F
            }
            Service::StreamElements => {
                const F: &[Field] = &[field("token", "JWT token", "StreamElements dashboard: click your avatar, then your channel name, and copy the JWT token.", Secret, true)];
                F
            }
            Service::Tiltify => {
                const F: &[Field] = &[
                    field("campaign", "Campaign", "The address of your campaign, e.g. https://tiltify.com/@you/your-campaign, or its ID. Team campaigns aren't supported.", Text, true),
                    field("clientId", "Client ID", "Create an application in your Tiltify dashboard (Settings › Developers).", Text, true),
                    field("clientSecret", "Client secret", "From the same application.", Secret, true),
                ];
                F
            }
            Service::DonorDrive => {
                const F: &[Field] = &[
                    Field { default: "participants", options: &[("participants", "A participant"), ("teams", "A team")], ..field("kind", "Follow", "", Select, true) },
                    field("id", "Fundraising page or ID", "The address of the fundraising page, or the number after participantID= or teamID=.", Text, true),
                    Field { default: "www.extra-life.org", ..field("site", "Site", "Extra Life by default. For another DonorDrive event, its web address.", Text, true) },
                ];
                F
            }
            Service::StreamerBot => {
                const F: &[Field] = &[
                    HOST,
                    Field { default: "8080", ..field("port", "Port", "Streamer.bot › Servers/Clients › WebSocket Server. The server must be started there.", Port, true) },
                    Field { default: "/", ..field("endpoint", "Endpoint", "", Text, true) },
                    field("password", "Password", "Only if authentication is on in Streamer.bot.", Secret, false),
                ];
                F
            }
            Service::VtubeStudio => {
                const F: &[Field] = &[
                    HOST,
                    Field { default: "8001", ..field("port", "Port", "VTube Studio › Settings › turn on \"Start API\" / \"Allow Plugin API access\". The port is shown there.", Port, true) },
                    field("token", "Permission", "", Secret, false),
                ];
                F
            }
            Service::Discord => {
                const F: &[Field] = &[field("webhook", "Webhook address", "In Discord: channel settings › Integrations › Webhooks › New Webhook › Copy Webhook URL.", Secret, true)];
                F
            }
        }
    }

    pub fn field(self, key: &str) -> Option<&'static Field> {
        self.fields().iter().find(|f| f.key == key)
    }
}

/// A service's saved settings, without secrets.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ServiceConfig {
    pub enabled: bool,
    pub options: BTreeMap<String, String>,
}

impl ServiceConfig {
    /// The saved value, or the field's default.
    pub fn get(&self, s: Service, key: &str) -> String {
        match self.options.get(key).map(|v| v.trim()) {
            Some(v) if !v.is_empty() => v.to_string(),
            _ => s.field(key).map(|f| f.default).unwrap_or_default().to_string(),
        }
    }
}

fn host_ok(h: &str) -> bool {
    (1..=253).contains(&h.len()) && h.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')) && !h.starts_with(['.', '-'])
}

/// Cleans and checks one option; returns what to store.
pub fn clean_option(s: Service, key: &str, value: &str) -> CoreResult<String> {
    let f = s.field(key).filter(|f| f.kind != FieldKind::Secret).ok_or_else(|| CoreError::validation("Unknown setting."))?;
    let v = value.trim();
    let bad = |m: &str| Err(CoreError::validation(format!("{}: {m}", f.label)));
    if v.chars().count() > 300 || v.chars().any(char::is_control) {
        return bad("that's too long or has unusable characters.");
    }
    if v.is_empty() {
        return Ok(String::new());
    }
    match (s, key) {
        _ if f.kind == FieldKind::Port => match v.parse::<u16>() {
            Ok(p) if p > 0 => Ok(p.to_string()),
            _ => bad("enter a port from 1 to 65535."),
        },
        _ if f.kind == FieldKind::Select => {
            if f.options.iter().any(|(o, _)| *o == v) {
                Ok(v.into())
            } else {
                bad("choose one of the options.")
            }
        }
        (_, "host") if !host_ok(v) => bad("enter an address like 127.0.0.1 or 192.168.1.20."),
        (_, "endpoint") => {
            if v.contains(['?', '#', ' ', '\\']) {
                return bad("enter a path like /.");
            }
            Ok(format!("/{}", v.trim_start_matches('/')))
        }
        (Service::HypeRate, "deviceId") => {
            // The app shows an ID; people often paste the whole widget address.
            let id = v.trim_end_matches('/').rsplit('/').next().unwrap_or("").split('?').next().unwrap_or("");
            if id.is_empty() || id.len() > 40 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                return bad("enter the short code from the HypeRate app.");
            }
            Ok(id.into())
        }
        (Service::DonorDrive, "site") => {
            let h = v.trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or("");
            if !host_ok(h) || !h.contains('.') { bad("enter a web address like www.extra-life.org.") } else { Ok(h.to_ascii_lowercase()) }
        }
        (Service::DonorDrive, "id") => match donordrive_id(v) {
            Some(id) => Ok(id),
            None => bad("enter the page's address or its number."),
        },
        (Service::Tiltify, "campaign") => match tiltify_campaign(v) {
            Some(_) => Ok(v.into()),
            None => bad("enter the campaign's address or its ID."),
        },
        _ => Ok(v.into()),
    }
}

/// Checks a secret before it goes to the keychain.
pub fn clean_secret(s: Service, key: &str, value: &str) -> CoreResult<String> {
    let f = s.field(key).filter(|f| f.kind == FieldKind::Secret).ok_or_else(|| CoreError::validation("Unknown setting."))?;
    let v = value.trim();
    if v.is_empty() || v.len() > 8_000 || v.chars().any(|c| c.is_control()) {
        return Err(CoreError::validation(format!("{}: paste the whole value.", f.label)));
    }
    if s == Service::Discord && !["https://discord.com/api/webhooks/", "https://discordapp.com/api/webhooks/", "https://ptb.discord.com/api/webhooks/", "https://canary.discord.com/api/webhooks/"].iter().any(|p| v.starts_with(p)) {
        return Err(CoreError::validation("Webhook address: it starts with https://discord.com/api/webhooks/."));
    }
    // Passwords may contain spaces; tokens never do.
    if key != "password" && v.contains(char::is_whitespace) {
        return Err(CoreError::validation(format!("{}: it can't contain spaces.", f.label)));
    }
    Ok(v.into())
}

/// The participant or team in a fundraising address, or a plain number or alias.
pub fn donordrive_id(v: &str) -> Option<String> {
    let ok = |s: &str| (1..=80).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let lower = v.to_ascii_lowercase();
    for k in ["participantid=", "teamid="] {
        if let Some(i) = lower.find(k) {
            let id: String = v[i + k.len()..].chars().take_while(char::is_ascii_digit).collect();
            return ok(&id).then_some(id);
        }
    }
    let last = v.trim_end_matches('/').rsplit('/').next().unwrap_or("").split(['?', '#']).next().unwrap_or("");
    ok(last).then(|| last.to_string())
}

#[derive(Debug, Clone, PartialEq)]
pub enum TiltifyRef {
    Id(String),
    Slugs { user: String, campaign: String },
}

pub fn tiltify_campaign(v: &str) -> Option<TiltifyRef> {
    let ok = |s: &str| (1..=120).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    let rest = v.trim().trim_start_matches("https://").trim_start_matches("http://");
    if let Some(path) = rest.strip_prefix("tiltify.com/").or_else(|| rest.strip_prefix("www.tiltify.com/")) {
        let path = path.split(['?', '#']).next().unwrap_or("");
        let mut parts = path.split('/').filter(|p| !p.is_empty());
        let (user, campaign) = (parts.next()?.trim_start_matches('@'), parts.next()?);
        // Team pages (tiltify.com/+team/...) use another API.
        return (ok(user) && ok(campaign)).then(|| TiltifyRef::Slugs { user: user.into(), campaign: campaign.into() });
    }
    (ok(rest) && !rest.contains('.')).then(|| TiltifyRef::Id(rest.into()))
}

/// "$5.00", "€5.00", "5.00 SEK"; whole numbers for currencies without cents.
pub fn money(value: f64, currency: &str) -> String {
    let c = currency.trim().to_ascii_uppercase();
    let n = if matches!(c.as_str(), "JPY" | "KRW" | "CLP" | "VND") { format!("{value:.0}") } else { format!("{value:.2}") };
    match c.as_str() {
        "USD" => format!("${n}"),
        "EUR" => format!("€{n}"),
        "GBP" => format!("£{n}"),
        "JPY" => format!("¥{n}"),
        "CAD" => format!("CA${n}"),
        "AUD" => format!("A${n}"),
        "" => n,
        _ => format!("{n} {c}"),
    }
}

// ------------------------------------------------------------------ storage

pub fn get(conn: &Connection, s: Service) -> CoreResult<ServiceConfig> {
    let row: Option<(bool, String)> = conn.query_row("SELECT enabled, options FROM integrations WHERE service = ?1", [s.key()], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    Ok(match row {
        Some((enabled, o)) => ServiceConfig { enabled, options: serde_json::from_str(&o)? },
        None => ServiceConfig::default(),
    })
}

pub fn set(conn: &Connection, s: Service, c: &ServiceConfig) -> CoreResult<()> {
    conn.execute(
        "INSERT INTO integrations (service, enabled, options, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(service) DO UPDATE SET enabled = excluded.enabled, options = excluded.options, updated_at = excluded.updated_at",
        params![s.key(), c.enabled, serde_json::to_string(&c.options)?, now_millis()],
    )?;
    Ok(())
}

/// A paired controller (a Stream Deck).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ControlClient {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub last_seen: i64,
}

pub fn clients(conn: &Connection) -> CoreResult<Vec<ControlClient>> {
    let mut st = conn.prepare("SELECT id, name, created_at, last_seen FROM control_clients ORDER BY created_at")?;
    let v = st.query_map([], |r| Ok(ControlClient { id: r.get(0)?, name: r.get(1)?, created_at: r.get(2)?, last_seen: r.get(3)? }))?.collect::<Result<Vec<_>, _>>()?;
    Ok(v)
}

/// Pairing again replaces the earlier token.
pub fn add_client(conn: &Connection, id: &str, name: &str, token_hash: &str) -> CoreResult<()> {
    let now = now_millis();
    conn.execute(
        "INSERT INTO control_clients (id, name, token_hash, created_at, last_seen) VALUES (?1, ?2, ?3, ?4, ?4)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, token_hash = excluded.token_hash, last_seen = excluded.last_seen",
        params![id, name, token_hash, now],
    )?;
    Ok(())
}

/// The token hash of a paired client; also notes that it was seen.
pub fn client_hash(conn: &Connection, id: &str) -> CoreResult<Option<String>> {
    let h = conn.query_row("SELECT token_hash FROM control_clients WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    if h.is_some() {
        conn.execute("UPDATE control_clients SET last_seen = ?2 WHERE id = ?1", params![id, now_millis()])?;
    }
    Ok(h)
}

pub fn remove_client(conn: &Connection, id: &str) -> CoreResult<()> {
    conn.execute("DELETE FROM control_clients WHERE id = ?1", [id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    #[test]
    fn keys_match_their_json_names_and_fields_are_unique() {
        for s in Service::ALL {
            assert_eq!(serde_json::to_value(s).unwrap(), s.key());
            assert_eq!(Service::from_key(s.key()), Some(s));
            let mut keys: Vec<_> = s.fields().iter().map(|f| f.key).collect();
            keys.dedup();
            assert_eq!(keys.len(), s.fields().len());
            for f in s.fields().iter().filter(|f| f.kind == FieldKind::Select) {
                assert!(f.options.iter().any(|(v, _)| *v == f.default), "{} {}", s.key(), f.key);
            }
        }
    }

    #[test]
    fn options_are_cleaned_and_checked() {
        let ok = |s, k, v: &str| clean_option(s, k, v).unwrap();
        assert_eq!(ok(Service::StreamerBot, "port", " 8080 "), "8080");
        assert_eq!(ok(Service::StreamerBot, "endpoint", "ws"), "/ws");
        assert_eq!(ok(Service::HypeRate, "deviceId", "https://app.hyperate.io/AB12"), "AB12");
        assert_eq!(ok(Service::DonorDrive, "site", "https://www.Extra-Life.org/index.cfm"), "www.extra-life.org");
        assert_eq!(ok(Service::DonorDrive, "id", "https://www.extra-life.org/index.cfm?fuseaction=donorDrive.participant&participantID=19265#donate"), "19265");
        assert_eq!(ok(Service::DonorDrive, "id", "https://www.extra-life.org/participants/johns-page-2026"), "johns-page-2026");
        for (s, k, v) in [
            (Service::StreamerBot, "port", "0"),
            (Service::StreamerBot, "port", "70000"),
            (Service::StreamerBot, "host", "evil.com/path"),
            (Service::VtubeStudio, "host", "a b"),
            (Service::CrowdControl, "when", "never"),
            (Service::DonorDrive, "site", "localhost"),
            (Service::Tiltify, "campaign", "https://example.com/x"),
            (Service::Tiltify, "clientSecret", "not an option"),
            (Service::Pulsoid, "nope", "x"),
        ] {
            assert!(clean_option(s, k, v).is_err(), "{k}={v}");
        }
    }

    #[test]
    fn secrets_are_checked() {
        assert!(clean_secret(Service::Discord, "webhook", "https://evil.example/api/webhooks/1/x").is_err());
        assert!(clean_secret(Service::Discord, "webhook", "https://discord.com/api/webhooks/1/x").is_ok());
        assert!(clean_secret(Service::Streamlabs, "token", "two words").is_err());
        assert_eq!(clean_secret(Service::StreamerBot, "password", " my pass word ").unwrap(), "my pass word");
        assert!(clean_secret(Service::StreamerBot, "port", "1").is_err(), "not a secret");
    }

    #[test]
    fn tiltify_addresses() {
        assert_eq!(tiltify_campaign("https://tiltify.com/@ana/games-for-good?x=1"), Some(TiltifyRef::Slugs { user: "ana".into(), campaign: "games-for-good".into() }));
        assert_eq!(tiltify_campaign("9c3dc859-b0f7-46cb-a496-71f8f94183b8"), Some(TiltifyRef::Id("9c3dc859-b0f7-46cb-a496-71f8f94183b8".into())));
        assert_eq!(tiltify_campaign("https://tiltify.com/+team/campaign"), None);
        assert_eq!(tiltify_campaign("https://tiltify.com/@ana"), None);
    }

    #[test]
    fn money_reads_naturally() {
        assert_eq!(money(5.0, "usd"), "$5.00");
        assert_eq!(money(4.2, "EUR"), "€4.20");
        assert_eq!(money(500.0, "JPY"), "¥500");
        assert_eq!(money(20.0, "SEK"), "20.00 SEK");
        assert_eq!(crate::automation::amount_number(&money(1234.5, "USD")), Some(1234.5));
    }

    #[test]
    fn storage_round_trips_and_clients_can_be_removed() {
        let db = Database::open_in_memory().unwrap();
        let c = db.conn();
        assert_eq!(get(c, Service::Tiltify).unwrap(), ServiceConfig::default());
        let cfg = ServiceConfig { enabled: true, options: [("port".to_string(), "9000".to_string())].into() };
        set(c, Service::StreamerBot, &cfg).unwrap();
        assert_eq!(get(c, Service::StreamerBot).unwrap(), cfg);
        assert_eq!(cfg.get(Service::StreamerBot, "port"), "9000");
        assert_eq!(cfg.get(Service::StreamerBot, "host"), "127.0.0.1");

        add_client(c, "deck", "Stream Deck", "h1").unwrap();
        add_client(c, "deck", "Stream Deck XL", "h2").unwrap();
        assert_eq!(client_hash(c, "deck").unwrap().as_deref(), Some("h2"));
        assert_eq!(clients(c).unwrap().len(), 1);
        remove_client(c, "deck").unwrap();
        assert_eq!(client_hash(c, "deck").unwrap(), None);
    }
}
