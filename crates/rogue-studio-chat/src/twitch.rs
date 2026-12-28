//! Twitch chat over IRC. One task per connection: it joins the channel,
//! turns PRIVMSGs into [`ChatMessage`]s, answers PING, follows RECONNECT,
//! and reconnects with growing delays (1 s → 60 s) when the link drops.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rogue_studio_core::bot::{ChatMessage, Role};
use rogue_studio_core::secrets::SecretString;
use serde::Serialize;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

use crate::{Endpoints, irc};

pub struct Auth {
    pub login: String,
    pub token: SecretString,
}

pub struct ChatConfig {
    pub ep: Endpoints,
    pub channel: String,
    /// `None`: read-only (anonymous) connection.
    pub auth: Option<Auth>,
    /// Moderators and the broadcaster may send 100 messages per 30 s instead of 20.
    pub elevated: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "state")]
pub enum ChatState {
    Connecting,
    Joined { read_only: bool },
    Reconnecting { attempt: u32, in_secs: u64, reason: String },
    Stopped { error: Option<String> },
}

#[derive(Debug)]
pub enum ChatEvent {
    State(ChatState),
    Message(ChatMessage),
    /// Something the platform told us (e.g. "This room is in subscribers-only mode").
    Notice(String),
    /// Something failed (a reply or moderation action); shown as an error.
    Error(String),
    /// A follow, subscription, cheer, raid, Super Chat… (see [`Activity`]).
    Activity(rogue_studio_core::overlays::Activity),
    /// Current viewers as the platform reports them; `None` when not live.
    Viewers(Option<u64>),
    /// The connector refreshed its sign-in; the caller stores the new tokens.
    Tokens { access: rogue_studio_core::secrets::SecretString, refresh: Option<rogue_studio_core::secrets::SecretString> },
}

enum Cmd {
    Say { text: String, reply_to: Option<String> },
    Stop,
}

pub struct ChatHandle {
    tx: mpsc::UnboundedSender<Cmd>,
    read_only: bool,
}

impl ChatHandle {
    pub fn read_only(&self) -> bool {
        self.read_only
    }

    /// Queues a message; it is sent as soon as Twitch's rate limit allows.
    pub fn say(&self, text: &str, reply_to: Option<String>) -> Result<(), String> {
        if self.read_only {
            return Err("The bot is connected read-only. Sign in with Twitch so it can reply.".into());
        }
        let text = text.replace(['\r', '\n'], " ");
        if text.trim().is_empty() {
            return Ok(());
        }
        self.tx.send(Cmd::Say { text, reply_to }).map_err(|_| "Chat is not connected.".to_string())
    }

    pub fn stop(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }
}

impl Drop for ChatHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn normalize_channel(c: &str) -> Result<String, String> {
    let c = c.trim().trim_start_matches('#').trim_start_matches('@').to_lowercase();
    let c = c.rsplit('/').next().unwrap_or("").to_string(); // accept twitch.tv/name
    if (3..=25).contains(&c.len()) && c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
        Ok(c)
    } else {
        Err("Enter a Twitch channel name (letters, digits or _).".into())
    }
}

/// Starts the connection on the given runtime.
pub fn spawn(rt: &tokio::runtime::Handle, cfg: ChatConfig, events: mpsc::UnboundedSender<ChatEvent>) -> ChatHandle {
    let (tx, rx) = mpsc::unbounded_channel();
    let read_only = cfg.auth.is_none();
    rt.spawn(run(cfg, rx, events));
    ChatHandle { tx, read_only }
}

enum End {
    Stopped,
    AuthFailed(String),
    /// Lost: reason, whether the link had been up long enough to reset the backoff.
    Lost(String, bool),
    ReconnectNow,
}

async fn run(cfg: ChatConfig, mut rx: mpsc::UnboundedReceiver<Cmd>, events: mpsc::UnboundedSender<ChatEvent>) {
    let mut attempt: u32 = 0;
    loop {
        let _ = events.send(ChatEvent::State(ChatState::Connecting));
        let end = session(&cfg, &mut rx, &events).await;
        let (reason, stable) = match end {
            End::Stopped => {
                let _ = events.send(ChatEvent::State(ChatState::Stopped { error: None }));
                return;
            }
            End::AuthFailed(m) => {
                tracing::warn!("twitch chat sign-in rejected");
                let _ = events.send(ChatEvent::State(ChatState::Stopped { error: Some(m) }));
                return;
            }
            End::ReconnectNow => {
                // Planned server move: reconnect at once; it is not a failure.
                attempt = 0;
                let _ = events.send(ChatEvent::State(ChatState::Reconnecting { attempt: 0, in_secs: 0, reason: "Twitch asked to reconnect".into() }));
                continue;
            }
            End::Lost(r, s) => (r, s),
        };
        if stable {
            attempt = 0;
        }
        attempt += 1;
        let delay = (1u64 << (attempt - 1).min(6)).min(60);
        tracing::info!(attempt, delay, reason = %reason, "twitch chat reconnecting");
        let _ = events.send(ChatEvent::State(ChatState::Reconnecting { attempt, in_secs: delay, reason }));
        let sleep = tokio::time::sleep(Duration::from_secs(delay));
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                _ = &mut sleep => break,
                c = rx.recv() => match c {
                    None | Some(Cmd::Stop) => {
                        let _ = events.send(ChatEvent::State(ChatState::Stopped { error: None }));
                        return;
                    }
                    Some(Cmd::Say { .. }) => {} // dropped while offline
                },
            }
        }
    }
}

pub trait StreamIo: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> StreamIo for T {}

async fn connect(ep: &Endpoints) -> Result<Box<dyn StreamIo>, String> {
    let tcp = tokio::time::timeout(Duration::from_secs(10), TcpStream::connect((ep.irc_host.as_str(), ep.irc_port)))
        .await
        .map_err(|_| "Connecting to Twitch chat timed out.".to_string())?
        .map_err(|e| format!("Could not connect to Twitch chat: {e}"))?;
    let _ = tcp.set_nodelay(true);
    if !ep.irc_tls {
        return Ok(Box::new(tcp));
    }
    crate::ensure_crypto();
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let tls = rustls::ClientConfig::builder_with_provider(crate::provider())
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS setup failed: {e}"))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name = rustls::pki_types::ServerName::try_from(ep.irc_host.clone()).map_err(|_| "Invalid chat server name.".to_string())?;
    let s = tokio_rustls::TlsConnector::from(Arc::new(tls)).connect(name, tcp).await.map_err(|e| format!("Secure connection to Twitch chat failed: {e}"))?;
    Ok(Box::new(s))
}

fn role_of(m: &irc::Message, channel: &str) -> Role {
    let badges = m.tag("badges").unwrap_or("");
    let has = |b: &str| badges.split(',').any(|x| x.split('/').next() == Some(b));
    if has("broadcaster") || m.nick() == Some(channel) {
        Role::Broadcaster
    } else if has("moderator") || m.tag("mod") == Some("1") {
        Role::Moderator
    } else if has("vip") || m.tags.contains_key("vip") {
        Role::Vip
    } else if has("subscriber") || has("founder") || m.tag("subscriber") == Some("1") {
        Role::Subscriber
    } else {
        Role::Everyone
    }
}

pub fn to_chat_message(m: &irc::Message, channel: &str) -> Option<ChatMessage> {
    if m.command != "PRIVMSG" {
        return None;
    }
    let login = m.nick()?.to_string();
    let mut text = m.text().to_string();
    // /me actions arrive as CTCP ACTION.
    if let Some(t) = text.strip_prefix("\u{1}ACTION ").and_then(|t| t.strip_suffix('\u{1}')) {
        text = t.to_string();
    }
    Some(ChatMessage {
        platform: "twitch".into(),
        id: m.tag("id").unwrap_or("").to_string(),
        user_id: m.tag("user-id").map(str::to_string).unwrap_or_else(|| format!("login:{login}")),
        display_name: m.tag("display-name").map(str::to_string).unwrap_or_else(|| login.clone()),
        role: role_of(m, channel),
        login,
        text,
    })
}

async fn session(cfg: &ChatConfig, rx: &mut mpsc::UnboundedReceiver<Cmd>, events: &mpsc::UnboundedSender<ChatEvent>) -> End {
    let channel = cfg.channel.clone();
    let stream = match connect(&cfg.ep).await {
        Ok(s) => s,
        Err(e) => return End::Lost(e, false),
    };
    let (r, mut w) = tokio::io::split(stream);
    let mut lines = BufReader::new(r).lines();
    let nick = match &cfg.auth {
        Some(a) => a.login.to_lowercase(),
        None => format!("justinfan{}", 10_000 + uuid::Uuid::new_v4().as_u64_pair().0 % 89_999),
    };
    let mut hello = String::from("CAP REQ :twitch.tv/tags twitch.tv/commands\r\n");
    match &cfg.auth {
        Some(a) => hello.push_str(&format!("PASS oauth:{}\r\n", a.token.expose_secret().trim_start_matches("oauth:"))),
        None => hello.push_str("PASS SCHMOOPIIE\r\n"),
    }
    hello.push_str(&format!("NICK {nick}\r\nJOIN #{channel}\r\n"));
    if w.write_all(hello.as_bytes()).await.is_err() {
        return End::Lost("The connection closed while signing in.".into(), false);
    }
    drop(hello);

    let limit = if cfg.elevated { 100 } else { 20 };
    let mut sent: VecDeque<Instant> = VecDeque::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    let mut joined_at: Option<Instant> = None;
    let mut flush = tokio::time::interval(Duration::from_millis(200));
    flush.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let stable = |j: Option<Instant>| j.is_some_and(|t| t.elapsed() > Duration::from_secs(60));

    loop {
        tokio::select! {
            // Twitch PINGs about every 5 minutes; 6 minutes of silence means the link is dead.
            line = tokio::time::timeout(Duration::from_secs(360), lines.next_line()) => {
                let line = match line {
                    Err(_) => return End::Lost("No data from Twitch for 6 minutes.".into(), stable(joined_at)),
                    Ok(Err(e)) => return End::Lost(format!("Connection error: {e}"), stable(joined_at)),
                    Ok(Ok(None)) => return End::Lost("Twitch closed the connection.".into(), stable(joined_at)),
                    Ok(Ok(Some(l))) => l,
                };
                let Some(m) = irc::parse(&line) else { continue };
                match m.command.as_str() {
                    "PING" => {
                        if w.write_all(format!("PONG :{}\r\n", m.text()).as_bytes()).await.is_err() {
                            return End::Lost("Connection error while answering PING.".into(), stable(joined_at));
                        }
                    }
                    "RECONNECT" => return End::ReconnectNow,
                    "JOIN" if m.nick() == Some(nick.as_str()) => {
                        joined_at = Some(Instant::now());
                        tracing::info!(channel = %channel, read_only = cfg.auth.is_none(), "twitch chat joined");
                        let _ = events.send(ChatEvent::State(ChatState::Joined { read_only: cfg.auth.is_none() }));
                    }
                    "NOTICE" => {
                        let t = m.text();
                        if t.contains("Login authentication failed") || t.contains("Improperly formatted auth") || t.contains("Login unsuccessful") {
                            return End::AuthFailed("Twitch rejected the bot's sign-in. Sign in with Twitch again.".into());
                        }
                        let _ = events.send(ChatEvent::Notice(t.to_string()));
                        if matches!(m.tag("msg-id"), Some("msg_channel_suspended") | Some("tos_ban")) {
                            return End::AuthFailed(format!("Twitch: {t}"));
                        }
                    }
                    "PRIVMSG" => {
                        if let Some(cm) = to_chat_message(&m, &channel) {
                            let _ = events.send(ChatEvent::Message(cm));
                        }
                    }
                    _ => {}
                }
            }
            c = rx.recv() => match c {
                None | Some(Cmd::Stop) => {
                    let _ = w.write_all(format!("PART #{channel}\r\n").as_bytes()).await;
                    let _ = w.shutdown().await;
                    return End::Stopped;
                }
                Some(Cmd::Say { text, reply_to }) => {
                    let tag = reply_to.filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).map(|id| format!("@reply-parent-msg-id={id} ")).unwrap_or_default();
                    queue.push_back(format!("{tag}PRIVMSG #{channel} :{text}\r\n"));
                    if queue.len() > 50 {
                        queue.pop_front();
                        tracing::warn!("chat send queue full; oldest message dropped");
                    }
                }
            },
            // Only ticks while something waits to be sent.
            _ = flush.tick(), if !queue.is_empty() => {
                let now = Instant::now();
                while sent.front().is_some_and(|t| now.duration_since(*t) > Duration::from_secs(30)) {
                    sent.pop_front();
                }
                while joined_at.is_some() && sent.len() < limit {
                    let Some(line) = queue.pop_front() else { break };
                    if w.write_all(line.as_bytes()).await.is_err() {
                        return End::Lost("Connection error while sending.".into(), stable(joined_at));
                    }
                    sent.push_back(now);
                }
            }
        }
    }
}
