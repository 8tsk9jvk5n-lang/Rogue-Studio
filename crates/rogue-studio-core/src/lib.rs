//! Rogue Studio core.
//!
//! Everything in this crate is independent of Tauri and of any particular
//! media engine, so it can be unit-tested headlessly and reused by future
//! tooling (CLI, cloud relay, test harnesses).
//!
//! Module map:
//! - [`db`]       SQLite connection and versioned migrations.
//! - [`settings`] Typed, validated application and profile settings.
//! - [`profiles`] Profile CRUD (named configuration sets, like OBS profiles).
//! - [`secrets`]  Boundary over OS-native credential storage.
//! - [`media`]    Engine-neutral media-engine abstraction.
//! - [`redact`]   Helpers that keep secrets out of logs.
//! - [`system`]   Real local resource measurements.
//! - [`overlays`] Overlay canvases and widgets (Milestone 6).
//! - [`backup`]   Everything somebody set up, as one document, and putting it back.
//! - [`integrations`] Other apps and services, and paired controllers (Milestone 10).

pub mod automation;
pub mod backup;
pub mod bot;
pub mod crash;
pub mod db;
pub mod destinations;
pub mod error;
pub mod integrations;
pub mod media;
pub mod mixer;
pub mod overlays;
pub mod plugins;
pub mod profiles;
pub mod recordings;
pub mod redact;
pub mod scenes;
pub mod secrets;
pub mod sessions;
pub mod settings;
pub mod system;
pub mod voice;

pub use error::{CoreError, CoreResult};

/// Milliseconds since the Unix epoch. Stored as INTEGER in SQLite.
pub fn now_millis() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
