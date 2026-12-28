//! Streaming destinations (Milestone 4).
//!
//! A destination is a platform + ingest server + stream key + its own output
//! settings. Keys are written only to the OS credential store through
//! [`SecretStore`]; the database never sees them and the UI only learns
//! whether one is saved.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::media::{StreamEncoding, StreamTarget};
use crate::secrets::{SecretKey, SecretStore, SecretString};
use crate::{CoreError, CoreResult, now_millis};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Platform {
    Twitch,
    Youtube,
    Kick,
    Facebook,
    Tiktok,
    Custom,
}

/// What Rogue Studio knows about a platform. Server lists contain only the
/// platforms' published, account-independent ingest URLs; where a platform
/// issues a per-account or per-session URL (Kick, TikTok), the user pastes it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    pub id: Platform,
    pub name: &'static str,
    pub servers: Vec<(&'static str, &'static str)>,
    /// Where the platform shows the stream key.
    pub key_help: &'static str,
    /// Advisory ceiling shown in the UI; never enforced.
    pub suggested_max_kbps: Option<u32>,
    /// Sign-in support status. Official OAuth exists for these platforms but
    /// needs a registered developer application; see docs/PLATFORMS.md.
    pub sign_in: &'static str,
}

pub fn platforms() -> Vec<PlatformInfo> {
    use Platform::*;
    vec![
        PlatformInfo {
            id: Twitch,
            name: "Twitch",
            servers: vec![("Automatic (recommended)", "rtmp://live.twitch.tv/app")],
            key_help: "Twitch Creator Dashboard › Settings › Stream › Primary Stream key",
            suggested_max_kbps: Some(6000),
            sign_in: "Needs a Twitch developer application (client ID).",
        },
        PlatformInfo {
            id: Youtube,
            name: "YouTube Live",
            servers: vec![("Primary (RTMPS)", "rtmps://a.rtmps.youtube.com:443/live2"), ("Primary (RTMP)", "rtmp://a.rtmp.youtube.com/live2")],
            key_help: "YouTube Studio › Create › Go live › Stream key",
            suggested_max_kbps: None,
            sign_in: "Needs a Google Cloud project with the YouTube Data API enabled.",
        },
        PlatformInfo {
            id: Kick,
            name: "Kick",
            servers: vec![],
            key_help: "Kick Creator Dashboard › Settings › Stream URL & Key (copy both)",
            suggested_max_kbps: None,
            sign_in: "Needs a Kick developer application.",
        },
        PlatformInfo {
            id: Facebook,
            name: "Facebook Live",
            servers: vec![("Default (RTMPS)", "rtmps://live-api-s.facebook.com:443/rtmp/")],
            key_help: "Facebook Live Producer › Streaming software › Stream key",
            suggested_max_kbps: None,
            sign_in: "Needs a Meta developer app with Live Video API access.",
        },
        PlatformInfo {
            id: Tiktok,
            name: "TikTok LIVE",
            servers: vec![],
            key_help: "Only for accounts TikTok has given a stream key: LIVE Center › Server URL & Stream key (copy both; they can change per session)",
            suggested_max_kbps: None,
            sign_in: "No public streaming sign-in API; paste the URL and key TikTok shows.",
        },
        PlatformInfo {
            id: Custom,
            name: "Custom RTMP/RTMPS",
            servers: vec![],
            key_help: "From your server or service.",
            suggested_max_kbps: None,
            sign_in: "Not applicable.",
        },
    ]
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Destination {
    pub id: String,
    pub name: String,
    pub platform: Platform,
    pub server_url: String,
    pub enabled: bool,
    pub video_bitrate_kbps: u32,
    pub audio_bitrate_kbps: u32,
    pub keyframe_sec: u32,
    pub video_encoder: Option<String>,
    pub reconnect_retries: u32,
    pub reconnect_delay_sec: u32,
    /// Whether a stream key is saved in the OS credential store.
    pub has_key: bool,
}

/// Fields the user edits. The key travels separately and only inbound.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DestinationInput {
    pub name: String,
    pub platform: Platform,
    pub server_url: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default = "default_video")]
    pub video_bitrate_kbps: u32,
    #[serde(default = "default_audio")]
    pub audio_bitrate_kbps: u32,
    #[serde(default = "default_keyframe")]
    pub keyframe_sec: u32,
    #[serde(default)]
    pub video_encoder: Option<String>,
    #[serde(default = "default_retries")]
    pub reconnect_retries: u32,
    #[serde(default = "default_delay")]
    pub reconnect_delay_sec: u32,
}

fn yes() -> bool {
    true
}
fn default_video() -> u32 {
    4500
}
fn default_audio() -> u32 {
    160
}
fn default_keyframe() -> u32 {
    2
}
fn default_retries() -> u32 {
    20
}
fn default_delay() -> u32 {
    2
}

pub fn key_ref(id: &str) -> CoreResult<SecretKey> {
    SecretKey::new(format!("destination/{id}/stream-key"))
}

impl DestinationInput {
    pub fn validate(&self) -> CoreResult<()> {
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
            return Err(CoreError::validation("Destination name must be 1-64 characters."));
        }
        // Reuse the stream target URL rules with a placeholder key.
        StreamTarget { server_url: self.server_url.clone(), stream_key: SecretString::new("x") }.validate()?;
        StreamEncoding {
            video_bitrate_kbps: self.video_bitrate_kbps,
            audio_bitrate_kbps: self.audio_bitrate_kbps,
            keyframe_interval_sec: self.keyframe_sec,
            video_encoder: None,
        }
        .validate()?;
        if self.reconnect_retries > 100 {
            return Err(CoreError::validation("Reconnect attempts must be 100 or fewer."));
        }
        if !(1..=60).contains(&self.reconnect_delay_sec) {
            return Err(CoreError::validation("Reconnect delay must be between 1 and 60 seconds."));
        }
        Ok(())
    }
}

fn validate_key(key: &str) -> CoreResult<SecretString> {
    let k = key.trim();
    if k.is_empty() {
        return Err(CoreError::validation("Enter the stream key."));
    }
    if k.len() > 512 || k.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::validation("The stream key contains spaces or invisible characters; copy it again from your platform."));
    }
    Ok(SecretString::new(k))
}

fn platform_str(p: Platform) -> String {
    serde_json::to_value(p).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

type Raw = (String, String, String, String, bool, u32, u32, u32, Option<String>, u32, u32);

fn row(r: &Row<'_>) -> rusqlite::Result<Raw> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?))
}

const COLS: &str = "id, name, platform, server_url, enabled, video_bitrate_kbps, audio_bitrate_kbps, keyframe_sec, video_encoder, reconnect_retries, reconnect_delay_sec";

fn hydrate(raw: Raw, store: &dyn SecretStore) -> Destination {
    let (id, name, platform, server_url, enabled, v, a, k, enc, rr, rd) = raw;
    // A keychain read failure counts as "no key": going live then reports it.
    let has_key = key_ref(&id).ok().and_then(|r| store.get(&r).ok().flatten()).is_some();
    Destination {
        platform: serde_json::from_value(serde_json::Value::String(platform)).unwrap_or(Platform::Custom),
        id,
        name,
        server_url,
        enabled,
        video_bitrate_kbps: v,
        audio_bitrate_kbps: a,
        keyframe_sec: k,
        video_encoder: enc,
        reconnect_retries: rr,
        reconnect_delay_sec: rd,
        has_key,
    }
}

pub fn list(conn: &Connection, store: &dyn SecretStore) -> CoreResult<Vec<Destination>> {
    let mut st = conn.prepare(&format!("SELECT {COLS} FROM destinations ORDER BY position, name"))?;
    let rows = st.query_map([], row)?.collect::<Result<Vec<_>, _>>()?;
    Ok(rows.into_iter().map(|r| hydrate(r, store)).collect())
}

pub fn get(conn: &Connection, store: &dyn SecretStore, id: &str) -> CoreResult<Destination> {
    let raw = conn.query_row(&format!("SELECT {COLS} FROM destinations WHERE id = ?1"), [id], row).optional()?;
    raw.map(|r| hydrate(r, store)).ok_or_else(|| CoreError::NotFound("Destination".into()))
}

fn conflict(e: rusqlite::Error, name: &str) -> CoreError {
    match &e {
        rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
            CoreError::Conflict(format!("A destination named \"{name}\" already exists."))
        }
        _ => CoreError::Database(e),
    }
}

/// Creates a destination. The key is saved first; if the credential store
/// refuses, nothing is written (no destination without a safe key).
pub fn create(conn: &Connection, store: &dyn SecretStore, input: &DestinationInput, key: &str) -> CoreResult<Destination> {
    input.validate()?;
    let secret = validate_key(key)?;
    let id = uuid::Uuid::new_v4().to_string();
    store.set(&key_ref(&id)?, &secret)?;
    let pos: i64 = conn.query_row("SELECT COALESCE(MAX(position) + 1, 0) FROM destinations", [], |r| r.get(0))?;
    let now = now_millis();
    let name = input.name.trim().to_string();
    let res = conn.execute(
        "INSERT INTO destinations (id, name, platform, server_url, enabled, video_bitrate_kbps, audio_bitrate_kbps, keyframe_sec, video_encoder, reconnect_retries, reconnect_delay_sec, position, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
        params![
            id, name, platform_str(input.platform), input.server_url.trim(), input.enabled, input.video_bitrate_kbps, input.audio_bitrate_kbps,
            input.keyframe_sec, input.video_encoder, input.reconnect_retries, input.reconnect_delay_sec, pos, now
        ],
    );
    if let Err(e) = res {
        let _ = store.delete(&key_ref(&id)?);
        return Err(conflict(e, &name));
    }
    get(conn, store, &id)
}

/// Updates settings; `key` replaces the saved key when given.
pub fn update(conn: &Connection, store: &dyn SecretStore, id: &str, input: &DestinationInput, key: Option<&str>) -> CoreResult<Destination> {
    input.validate()?;
    get(conn, store, id)?;
    let name = input.name.trim().to_string();
    conn.execute(
        "UPDATE destinations SET name = ?1, platform = ?2, server_url = ?3, enabled = ?4, video_bitrate_kbps = ?5, audio_bitrate_kbps = ?6,
         keyframe_sec = ?7, video_encoder = ?8, reconnect_retries = ?9, reconnect_delay_sec = ?10, updated_at = ?11 WHERE id = ?12",
        params![
            name, platform_str(input.platform), input.server_url.trim(), input.enabled, input.video_bitrate_kbps, input.audio_bitrate_kbps,
            input.keyframe_sec, input.video_encoder, input.reconnect_retries, input.reconnect_delay_sec, now_millis(), id
        ],
    )
    .map_err(|e| conflict(e, &name))?;
    if let Some(k) = key.filter(|k| !k.trim().is_empty()) {
        store.set(&key_ref(id)?, &validate_key(k)?)?;
    }
    get(conn, store, id)
}

pub fn set_enabled(conn: &Connection, store: &dyn SecretStore, id: &str, enabled: bool) -> CoreResult<Destination> {
    if conn.execute("UPDATE destinations SET enabled = ?1, updated_at = ?2 WHERE id = ?3", params![enabled, now_millis(), id])? == 0 {
        return Err(CoreError::NotFound("Destination".into()));
    }
    get(conn, store, id)
}

/// Deletes the destination and its saved key.
pub fn delete(conn: &Connection, store: &dyn SecretStore, id: &str) -> CoreResult<()> {
    if conn.execute("DELETE FROM destinations WHERE id = ?1", [id])? == 0 {
        return Err(CoreError::NotFound("Destination".into()));
    }
    store.delete(&key_ref(id)?)
}

/// Everything needed to start this destination's output, key included.
pub fn stream_plan(conn: &Connection, store: &dyn SecretStore, id: &str) -> CoreResult<(Destination, StreamTarget, StreamEncoding, (u32, u32))> {
    let d = get(conn, store, id)?;
    let key = store
        .get(&key_ref(id)?)?
        .ok_or_else(|| CoreError::validation(format!("{} has no stream key saved. Edit it and paste the key.", d.name)))?;
    let target = StreamTarget { server_url: d.server_url.clone(), stream_key: key };
    let enc = StreamEncoding {
        video_bitrate_kbps: d.video_bitrate_kbps,
        audio_bitrate_kbps: d.audio_bitrate_kbps,
        keyframe_interval_sec: d.keyframe_sec,
        video_encoder: d.video_encoder.clone(),
    };
    let reconnect = (d.reconnect_retries, d.reconnect_delay_sec);
    Ok((d, target, enc, reconnect))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::secrets::MemoryStore;

    fn input(name: &str, platform: Platform, url: &str) -> DestinationInput {
        DestinationInput {
            name: name.into(),
            platform,
            server_url: url.into(),
            enabled: true,
            video_bitrate_kbps: 6000,
            audio_bitrate_kbps: 160,
            keyframe_sec: 2,
            video_encoder: None,
            reconnect_retries: 20,
            reconnect_delay_sec: 2,
        }
    }

    #[test]
    fn keys_go_to_the_store_never_the_database() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Database::open(&dir.path().join("d.db")).unwrap();
        let store = MemoryStore::default();
        let d = create(db.conn(), &store, &input("Twitch", Platform::Twitch, "rtmp://live.twitch.tv/app"), "live_SECRET_123").unwrap();
        assert!(d.has_key);
        assert_eq!(store.get(&key_ref(&d.id).unwrap()).unwrap().unwrap().expose_secret(), "live_SECRET_123");
        db.conn_mut().execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
        drop(db);
        let bytes = std::fs::read(dir.path().join("d.db")).unwrap();
        assert!(!bytes.windows(10).any(|w| w == b"SECRET_123"), "stream key must not be in the database file");
        assert!(!serde_json::to_string(&d).unwrap().contains("SECRET"), "the UI view never carries the key");
    }

    #[test]
    fn crud_validation_and_key_replacement() {
        let db = Database::open_in_memory().unwrap();
        let store = MemoryStore::default();
        assert_eq!(create(db.conn(), &store, &input("Bad", Platform::Custom, "http://x"), "k").unwrap_err().code(), "validation");
        assert_eq!(create(db.conn(), &store, &input("NoKey", Platform::Custom, "rtmp://h/app"), "  ").unwrap_err().code(), "validation");
        let a = create(db.conn(), &store, &input("YouTube", Platform::Youtube, "rtmps://a.rtmps.youtube.com:443/live2"), "abcd").unwrap();
        assert_eq!(create(db.conn(), &store, &input("youtube", Platform::Youtube, "rtmp://a.rtmp.youtube.com/live2"), "x").unwrap_err().code(), "conflict");
        let mut changed = input("YouTube main", Platform::Youtube, "rtmp://a.rtmp.youtube.com/live2");
        changed.video_bitrate_kbps = 9000;
        let u = update(db.conn(), &store, &a.id, &changed, None).unwrap();
        assert_eq!((u.name.as_str(), u.video_bitrate_kbps), ("YouTube main", 9000));
        assert_eq!(store.get(&key_ref(&a.id).unwrap()).unwrap().unwrap().expose_secret(), "abcd", "key kept when not replaced");
        update(db.conn(), &store, &a.id, &changed, Some("new-key")).unwrap();
        let (_, target, enc, reconnect) = stream_plan(db.conn(), &store, &a.id).unwrap();
        assert_eq!((target.stream_key.expose_secret(), enc.video_bitrate_kbps, reconnect), ("new-key", 9000, (20, 2)));
        assert!(!set_enabled(db.conn(), &store, &a.id, false).unwrap().enabled);
        delete(db.conn(), &store, &a.id).unwrap();
        assert!(store.get(&key_ref(&a.id).unwrap()).unwrap().is_none(), "key deleted with the destination");
        assert!(list(db.conn(), &store).unwrap().is_empty());
    }

    #[test]
    fn missing_key_is_reported_when_going_live() {
        let db = Database::open_in_memory().unwrap();
        let store = MemoryStore::default();
        let d = create(db.conn(), &store, &input("Kick", Platform::Kick, "rtmps://example.contribute.live-video.net:443/app/"), "sk_x").unwrap();
        store.delete(&key_ref(&d.id).unwrap()).unwrap();
        assert!(!get(db.conn(), &store, &d.id).unwrap().has_key);
        assert!(stream_plan(db.conn(), &store, &d.id).unwrap_err().to_string().contains("no stream key"));
    }

    struct LockedStore;
    impl SecretStore for LockedStore {
        fn backend(&self) -> &'static str {
            "locked"
        }
        fn set(&self, _: &SecretKey, _: &SecretString) -> CoreResult<()> {
            Err(CoreError::SecretStore("locked".into()))
        }
        fn get(&self, _: &SecretKey) -> CoreResult<Option<SecretString>> {
            Ok(None)
        }
        fn delete(&self, _: &SecretKey) -> CoreResult<()> {
            Ok(())
        }
    }

    #[test]
    fn no_destination_without_a_safely_stored_key() {
        let db = Database::open_in_memory().unwrap();
        let err = create(db.conn(), &LockedStore, &input("T", Platform::Twitch, "rtmp://live.twitch.tv/app"), "k").unwrap_err();
        assert_eq!(err.code(), "secret_store");
        assert!(list(db.conn(), &LockedStore).unwrap().is_empty(), "nothing saved in plaintext or otherwise");
    }

    #[test]
    fn platform_presets_are_valid_targets() {
        for p in platforms() {
            for (_, url) in &p.servers {
                StreamTarget { server_url: url.to_string(), stream_key: SecretString::new("k") }.validate().unwrap();
            }
        }
    }
}
