//! Pieces shared by the HTTP/WebSocket platform connectors (YouTube, Kick, Facebook).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use rogue_studio_core::secrets::SecretString;
use tokio::sync::mpsc;

use crate::twitch::{ChatEvent, ChatState};

/// What the bot asks a connection to do.
#[derive(Debug)]
pub enum Outbound {
    Say { text: String, reply_to: Option<String> },
    Delete { message_id: String },
    Timeout { user_id: String, seconds: u32, reason: String },
    Stop,
}

/// Control handle for a running connection. Dropping it stops the connection.
pub struct PlatformHandle {
    pub(crate) tx: mpsc::UnboundedSender<Outbound>,
    pub(crate) read_only: bool,
}

impl PlatformHandle {
    pub fn read_only(&self) -> bool {
        self.read_only
    }
    pub fn send(&self, o: Outbound) -> Result<(), String> {
        if self.read_only && !matches!(o, Outbound::Stop) {
            return Err("This chat is connected read-only. Sign in so the bot can reply and moderate.".into());
        }
        self.tx.send(o).map_err(|_| "Chat is not connected.".to_string())
    }
    pub fn stop(&self) {
        let _ = self.tx.send(Outbound::Stop);
    }
}

impl Drop for PlatformHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Sign-in tokens for an OAuth platform.
pub struct Tokens {
    pub access: SecretString,
    pub refresh: Option<SecretString>,
}

impl Tokens {
    pub fn dup(&self) -> Tokens {
        Tokens { access: SecretString::new(self.access.expose_secret()), refresh: self.refresh.as_ref().map(|r| SecretString::new(r.expose_secret())) }
    }
}

/// The platforms echo the bot's own messages back into the chat feed;
/// remembering recent sends keeps the bot from answering itself.
#[derive(Default)]
pub(crate) struct RecentSent(VecDeque<(String, Instant)>);

impl RecentSent {
    pub(crate) fn push(&mut self, text: &str) {
        self.0.push_back((text.trim().to_string(), Instant::now()));
        while self.0.len() > 30 {
            self.0.pop_front();
        }
    }
    /// True (and forgotten) if `text` from the bot's own account was sent by the bot recently.
    pub(crate) fn take_echo(&mut self, from_self: bool, text: &str) -> bool {
        if !from_self {
            return false;
        }
        self.0.retain(|(_, t)| t.elapsed() < Duration::from_secs(120));
        let t = text.trim();
        if let Some(i) = self.0.iter().position(|(s, _)| s == t) {
            self.0.remove(i);
            return true;
        }
        false
    }
}

pub(crate) fn state(events: &mpsc::UnboundedSender<ChatEvent>, s: ChatState) {
    let _ = events.send(ChatEvent::State(s));
}

/// Waits `secs`, returning false if a Stop arrived meanwhile (other commands are dropped).
pub(crate) async fn wait_or_stop(rx: &mut mpsc::UnboundedReceiver<Outbound>, secs: u64) -> bool {
    let sleep = tokio::time::sleep(Duration::from_secs(secs));
    tokio::pin!(sleep);
    loop {
        tokio::select! {
            _ = &mut sleep => return true,
            c = rx.recv() => match c {
                None | Some(Outbound::Stop) => return false,
                Some(_) => {}
            },
        }
    }
}

pub fn backoff(attempt: u32) -> u64 {
    (1u64 << attempt.saturating_sub(1).min(6)).min(60)
}

pub fn net_err(e: reqwest::Error) -> String {
    if e.is_timeout() || e.is_connect() {
        "Could not reach the platform. Check your internet connection.".into()
    } else {
        rogue_studio_core::redact::sanitize(&e.without_url().to_string())
    }
}

/// Base64url without padding (PKCE).
pub fn b64url(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        let chars = chunk.len() + 1;
        for i in 0..chars {
            out.push(A[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

pub fn random_token() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

pub type Ws = tokio_tungstenite::WebSocketStream<Box<dyn crate::twitch::StreamIo>>;

/// Why a websocket could not be opened.
#[derive(Debug)]
pub struct WsError {
    /// The HTTP status, when the server answered and refused.
    pub status: Option<u16>,
    pub message: String,
}

/// Opens a websocket (`wss://` with rustls/ring, `ws://` for local apps and tests).
/// `what` names the service in error messages.
pub(crate) async fn connect_ws(url: &str, what: &str) -> Result<Ws, String> {
    open_ws(url, what, &[]).await.map_err(|e| e.message)
}

/// Like [`connect_ws`], with extra request headers and the refusal's status.
pub async fn open_ws(url: &str, what: &str, headers: &[(&'static str, &str)]) -> Result<Ws, WsError> {
    use tokio_tungstenite::tungstenite::{self, client::IntoClientRequest, http::HeaderValue};
    let fail = |message: String| WsError { status: None, message };
    let mut request = url.into_client_request().map_err(|_| fail(format!("Bad {what} address.")))?;
    let h = request.headers_mut();
    h.insert("User-Agent", HeaderValue::from_static(concat!("RogueStudio/", env!("CARGO_PKG_VERSION"))));
    for (k, v) in headers {
        h.insert(*k, HeaderValue::from_str(v).map_err(|_| fail(format!("The {what} key contains unusable characters.")))?);
    }
    let stream = open_stream(url, what).await.map_err(fail)?;
    match tokio::time::timeout(Duration::from_secs(15), tokio_tungstenite::client_async(request, stream)).await {
        Err(_) => Err(fail(format!("{what} did not answer."))),
        Ok(Ok((ws, _))) => Ok(ws),
        Ok(Err(tungstenite::Error::Http(r))) => Err(WsError { status: Some(r.status().as_u16()), message: format!("{what} refused the connection (HTTP {}).", r.status().as_u16()) }),
        Ok(Err(e)) => Err(fail(format!("{what} refused the connection: {e}"))),
    }
}

async fn open_stream(url: &str, what: &str) -> Result<Box<dyn crate::twitch::StreamIo>, String> {
    use std::sync::Arc;
    let (scheme, rest) = url.split_once("://").ok_or(format!("Bad {what} address."))?;
    let host_port = rest.split(['/', '?']).next().unwrap_or("");
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().unwrap_or(443)),
        None => (host_port.to_string(), if scheme == "wss" { 443 } else { 80 }),
    };
    let tcp = tokio::time::timeout(Duration::from_secs(10), tokio::net::TcpStream::connect((host.as_str(), port)))
        .await
        .map_err(|_| format!("Connecting to {what} timed out."))?
        .map_err(|e| format!("Could not connect to {what}: {e}"))?;
    let stream: Box<dyn crate::twitch::StreamIo> = if scheme == "wss" {
        crate::ensure_crypto();
        let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        let tls = rustls::ClientConfig::builder_with_provider(crate::provider())
            .with_safe_default_protocol_versions()
            .map_err(|e| e.to_string())?
            .with_root_certificates(roots)
            .with_no_client_auth();
        let name = rustls::pki_types::ServerName::try_from(host.clone()).map_err(|_| format!("Invalid {what} server name."))?;
        Box::new(tokio_rustls::TlsConnector::from(Arc::new(tls)).connect(name, tcp).await.map_err(|e| format!("Secure connection to {what} failed: {e}"))?)
    } else {
        Box::new(tcp)
    };
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64url_matches_rfc4648() {
        assert_eq!(b64url(b""), "");
        assert_eq!(b64url(b"f"), "Zg");
        assert_eq!(b64url(b"fo"), "Zm8");
        assert_eq!(b64url(b"foo"), "Zm9v");
        assert_eq!(b64url(b"foob"), "Zm9vYg");
        assert_eq!(b64url(&[0xfb, 0xff]), "-_8");
    }

    #[test]
    fn echo_detection() {
        let mut r = RecentSent::default();
        r.push("hello chat ");
        assert!(!r.take_echo(false, "hello chat"), "someone else saying it is not an echo");
        assert!(r.take_echo(true, "hello chat"));
        assert!(!r.take_echo(true, "hello chat"), "only once");
    }
}
