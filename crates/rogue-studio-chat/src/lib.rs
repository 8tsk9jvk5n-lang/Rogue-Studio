//! Chat platform connections: Twitch, YouTube, Kick and Facebook (see each module). Twitch:
//!
//! - [`twitch::spawn`]: IRC chat over TLS (read-only without sign-in), with
//!   reconnection, keep-alive and Twitch's send rate limits.
//! - [`auth`]: device-code sign-in using the user's own Twitch application
//!   client ID (a public client: no secret is needed or stored), token
//!   refresh and validation.
//! - [`helix`]: the moderation calls Twitch only offers over its API
//!   (deleting messages, timeouts).
//!
//! Tokens are passed in as [`SecretString`](rogue_studio_core::secrets::SecretString);
//! storing them is the caller's job (OS keychain).

pub mod auth;
pub mod common;
pub mod download;
pub mod guarded_http;
pub mod eventsub;
pub mod facebook;
pub mod helix;
pub mod irc;
pub mod kick;
pub mod stream_info;
pub mod twitch;
pub mod youtube;

/// Twitch's endpoints. Tests point these at local fake servers.
/// (Each other platform has its own `Endpoints` in its module.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    /// `host:port` of chat. `tls` false only for local test servers.
    pub irc_host: String,
    pub irc_port: u16,
    pub irc_tls: bool,
    pub id_base: String,
    pub helix_base: String,
    /// EventSub websocket (follows, subs, cheers, raids).
    pub eventsub_ws: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints {
            irc_host: "irc.chat.twitch.tv".into(),
            irc_port: 6697,
            irc_tls: true,
            id_base: "https://id.twitch.tv".into(),
            helix_base: "https://api.twitch.tv/helix".into(),
            eventsub_ws: "wss://eventsub.wss.twitch.tv/ws".into(),
        }
    }
}

/// ring is used because aws-lc needs CMake and NASM to build on Windows.
/// (rustls marks it deprecated only for lacking post-quantum key exchange.)
#[allow(deprecated)]
pub(crate) fn provider() -> std::sync::Arc<rustls::crypto::CryptoProvider> {
    std::sync::Arc::new(rustls::crypto::ring::default_provider())
}

/// Installs ring as rustls's process-wide crypto provider (once).
pub fn ensure_crypto() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = std::sync::Arc::unwrap_or_clone(provider()).install_default();
    });
}

pub fn http() -> reqwest::Client {
    ensure_crypto();
    reqwest::Client::builder()
        .user_agent(concat!("RogueStudio/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .expect("HTTP client")
}
