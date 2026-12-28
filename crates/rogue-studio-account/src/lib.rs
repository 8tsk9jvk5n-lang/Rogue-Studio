//! Signing in with Rogue ID, and the online copy of somebody's backups.
//!
//! Always optional: without an address built in, or without signing in, the
//! rest of the program never comes here. What Rogue ID gives is a name, a
//! picture and a number that only Rogue Studio knows this person by. Stream
//! keys and the sign-ins of streaming platforms never go out.
//!
//! OpenID Connect the way RFC 8252 describes it for programs: an
//! authorization code with PKCE in the person's own browser, which returns to
//! a free port on this computer. A program can't keep a secret, so there is
//! none. The refresh token changes at every use; storing it (the operating
//! system's credential store) is the caller's job.

mod ahead;
mod backups;
mod id_token;

use std::time::{Duration, Instant};

use rogue_studio_chat::common::{b64url, random_token};
use rogue_studio_core::secrets::SecretString;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub use ahead::Ahead;
pub use backups::{Online, OnlineBackup};

pub const CLIENT_ID: &str = "rogue-studio";
/// `plans.read` is a question of its own at Rogue ID, and off unless somebody switches it on.
const SCOPES: &str = "openid profile offline_access plans.read";

/// Where Rogue ID and the online backups are. Built in, never typed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Addresses {
    /// `https://<Rogue ID>/oidc`
    pub issuer: String,
    pub backups: String,
}

impl Addresses {
    /// `None` when one of them is missing or isn't safe: then there's no sign-in.
    pub fn new(rogue_id: Option<&str>, backups: Option<&str>) -> Option<Addresses> {
        let clean = |u: Option<&str>| {
            let u = u?.trim().trim_end_matches('/');
            let local = ["http://127.0.0.1:", "http://localhost:"].iter().any(|l| u.starts_with(l));
            let safe = u.strip_prefix("https://").is_some_and(|h| !h.is_empty()) || (cfg!(debug_assertions) && local);
            (safe && !u.chars().any(|c| c.is_whitespace() || matches!(c, '?' | '#' | '@'))).then(|| u.to_string())
        };
        Some(Addresses { issuer: format!("{}/oidc", clean(rogue_id)?), backups: clean(backups)? })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The sign-in doesn't count any more: signed out everywhere, access taken
    /// back, or not used for a long time. Signing in again is the only way.
    SignedOut,
    /// No answer. Nothing changed; trying again later is fine.
    Offline,
    Other(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::SignedOut => write!(f, "You're signed out of Rogue ID. Sign in again."),
            Error::Offline => write!(f, "Can't be reached right now. Check your internet connection, or try again later."),
            Error::Other(m) => write!(f, "{m}"),
        }
    }
}
impl std::error::Error for Error {}

pub(crate) fn net(e: reqwest::Error) -> Error {
    if e.is_decode() || e.is_body() { Error::Other("The answer couldn't be read. Try again later.".into()) } else { Error::Offline }
}

pub struct Tokens {
    /// Ten minutes. Only ever in memory.
    pub access: SecretString,
    pub refresh: SecretString,
}

/// Who signed in, as Rogue ID tells it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    /// Only Rogue Studio knows them by this.
    pub sub: String,
    pub name: String,
}

/// A sign-in under way. The browser opens `url`; [`SignIn::finish`] waits for it.
pub struct SignIn {
    pub url: String,
    at: Addresses,
    listener: TcpListener,
    redirect: String,
    verifier: SecretString,
    state: String,
    nonce: String,
}

fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn dec(s: &str) -> String {
    let b = s.replace('+', " ").into_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What the person sees in the browser afterwards.
fn page(ok: bool) -> String {
    let (title, text) = if ok {
        ("You're signed in", "You can close this page and go back to Rogue Studio.")
    } else {
        ("You're not signed in", "Go back to Rogue Studio and try again when you like. Everything else keeps working.")
    };
    format!(
        "<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><title>{title}</title><body style=\"margin:0;min-height:100vh;display:grid;place-content:center;background:#0b0a12;color:#f3f1fa;font:16px/1.5 system-ui,sans-serif;text-align:center;padding:2rem\"><h1 style=\"font-size:1.5rem;margin:0 0 .5rem\">{title}</h1><p style=\"margin:0;color:#b6b1c9\">{text}</p>"
    )
}

impl SignIn {
    pub async fn start(at: &Addresses) -> Result<SignIn, Error> {
        // Any free port: Rogue ID accepts every port, but only on this computer.
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.map_err(|e| Error::Other(format!("This computer doesn't let Rogue Studio wait for the browser ({e}).")))?;
        let port = listener.local_addr().map_err(|e| Error::Other(e.to_string()))?.port();
        let redirect = format!("http://127.0.0.1:{port}/callback");
        let (verifier, state, nonce) = (random_token(), random_token(), random_token());
        let challenge = b64url(ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes()).as_ref());
        // Always asks: another program could pretend to be this one, so a yes from before isn't enough.
        let url = format!(
            "{}/auth?response_type=code&client_id={CLIENT_ID}&redirect_uri={}&scope={}&state={state}&nonce={nonce}&code_challenge={challenge}&code_challenge_method=S256&prompt=consent",
            at.issuer,
            enc(&redirect),
            enc(SCOPES)
        );
        Ok(SignIn { url, at: at.clone(), listener, redirect, verifier: SecretString::new(verifier), state, nonce })
    }

    /// Waits until the browser is back, and swaps the code for tokens.
    pub async fn finish(self, wait: Duration) -> Result<(Person, Tokens), Error> {
        let code = self.code(Instant::now() + wait).await?;
        let form = [
            ("grant_type", "authorization_code"),
            ("client_id", CLIENT_ID),
            ("code", code.as_str()),
            ("redirect_uri", self.redirect.as_str()),
            ("code_verifier", self.verifier.expose_secret()),
        ];
        let got = token(&self.at, &form).await?;
        let id_token = got.id_token.ok_or_else(|| Error::Other("Rogue ID's answer isn't complete. Try again.".into()))?;
        let keys = fetch_keys(&self.at).await?;
        let sub = id_token::check(&id_token, &keys, &self.at.issuer, CLIENT_ID, &self.nonce, rogue_studio_core::now_millis() / 1000).map_err(Error::Other)?;
        let tokens = Tokens {
            access: SecretString::new(got.access_token),
            refresh: SecretString::new(got.refresh_token.ok_or_else(|| Error::Other("Rogue ID doesn't let Rogue Studio stay signed in. Try again later.".into()))?),
        };
        let person = who(&self.at, &tokens.access).await?;
        // The one who signed in and the one we asked about have to be the same.
        if person.sub != sub {
            return Err(Error::Other("Rogue ID's answers don't belong together. Try again.".into()));
        }
        Ok((person, tokens))
    }

    async fn code(&self, until: Instant) -> Result<String, Error> {
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let (mut s, _) = tokio::time::timeout(left, self.listener.accept())
                .await
                .map_err(|_| Error::Other("That took too long. Start signing in again.".into()))?
                .map_err(|e| Error::Other(e.to_string()))?;
            let mut buf = vec![0u8; 8192];
            let n = tokio::time::timeout(Duration::from_secs(5), s.read(&mut buf)).await.ok().and_then(Result::ok).unwrap_or(0);
            let line = String::from_utf8_lossy(&buf[..n]).lines().next().unwrap_or("").to_string();
            let mut words = line.split_whitespace();
            let (method, path) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
            let answer = (method == "GET").then(|| path.strip_prefix("/callback?")).flatten().map(|q| {
                let get = |k: &str| q.split('&').find_map(|kv| kv.strip_prefix(k)?.strip_prefix('=')).map(dec);
                (get("state"), get("iss"), get("code"), get("error"))
            });
            // Something else on this computer that knocks, or a page from an earlier try.
            let Some((_, iss, code, error)) = answer.filter(|a| a.0.as_deref() == Some(self.state.as_str())) else {
                let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                continue;
            };
            let ok = error.is_none() && code.is_some() && iss.as_deref().is_none_or(|i| i == self.at.issuer);
            let body = page(ok);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n", body.len());
            let _ = s.write_all(format!("{head}{body}").as_bytes()).await;
            let _ = s.shutdown().await;
            return match (ok, code, error.as_deref()) {
                (true, Some(c), _) => Ok(c),
                (_, _, Some("access_denied")) => Err(Error::Other("You didn't sign in. Nothing changed.".into())),
                _ => Err(Error::Other("Signing in didn't work. Try again.".into())),
            };
        }
    }
}

#[derive(Deserialize)]
struct TokenAnswer {
    access_token: String,
    refresh_token: Option<String>,
    id_token: Option<String>,
}

async fn token(at: &Addresses, form: &[(&str, &str)]) -> Result<TokenAnswer, Error> {
    let r = rogue_studio_chat::http().post(format!("{}/token", at.issuer)).form(form).send().await.map_err(net)?;
    match r.status().as_u16() {
        200..300 => r.json().await.map_err(net),
        // The only answer that ends a sign-in. Anything else can be a bad day at the server.
        400 => {
            let v: serde_json::Value = r.json().await.unwrap_or_default();
            Err(if v["error"] == "invalid_grant" { Error::SignedOut } else { Error::Other("Rogue ID said no. Update Rogue Studio, or try again later.".into()) })
        }
        s @ (401 | 403) => Err(Error::Other(format!("Rogue ID doesn't know this version of Rogue Studio (HTTP {s})."))),
        _ => Err(Error::Offline),
    }
}

async fn fetch_keys(at: &Addresses) -> Result<serde_json::Value, Error> {
    let r = rogue_studio_chat::http().get(format!("{}/jwks", at.issuer)).send().await.map_err(net)?;
    if !r.status().is_success() {
        return Err(Error::Offline);
    }
    r.json().await.map_err(net)
}

/// New tokens for the old one, which stops working at that moment: keep the new one first.
pub async fn refresh(at: &Addresses, old: &SecretString) -> Result<Tokens, Error> {
    let got = token(at, &[("grant_type", "refresh_token"), ("client_id", CLIENT_ID), ("refresh_token", old.expose_secret())]).await?;
    let refresh = got.refresh_token.unwrap_or_else(|| old.expose_secret().to_string());
    Ok(Tokens { access: SecretString::new(got.access_token), refresh: SecretString::new(refresh) })
}

pub async fn who(at: &Addresses, access: &SecretString) -> Result<Person, Error> {
    let r = rogue_studio_chat::http().get(format!("{}/me", at.issuer)).bearer_auth(access.expose_secret()).send().await.map_err(net)?;
    match r.status().as_u16() {
        200 => {}
        401 | 403 => return Err(Error::SignedOut),
        _ => return Err(Error::Offline),
    }
    let v: serde_json::Value = r.json().await.map_err(net)?;
    let sub = v["sub"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| Error::Other("Rogue ID's answer isn't complete. Try again.".into()))?;
    let name: String = v["name"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(60).collect();
    Ok(Person { sub: sub.into(), name: if name.trim().is_empty() { "Your Rogue ID".into() } else { name } })
}

/// Tells Rogue ID that this computer is done. Signing out here doesn't wait for the answer.
pub async fn sign_out(at: &Addresses, refresh: &SecretString) -> Result<(), Error> {
    let form = [("client_id", CLIENT_ID), ("token", refresh.expose_secret()), ("token_type_hint", "refresh_token")];
    let r = rogue_studio_chat::http().post(format!("{}/token/revocation", at.issuer)).form(&form).send().await.map_err(net)?;
    if r.status().is_success() { Ok(()) } else { Err(Error::Offline) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_safe_addresses() {
        let a = |id, b| Addresses::new(Some(id), Some(b));
        assert_eq!(a("https://id.example.org/", "https://b.example.org").unwrap().issuer, "https://id.example.org/oidc");
        assert!(a("http://127.0.0.1:9", "http://localhost:9").is_some(), "for trying it out, never in a release");
        for bad in ["", "http://id.example.org", "https://", "https://a@b.org", "https://a.org?x", "https://a .org", "ftp://a.org", "http://localhost.evil.org"] {
            assert!(a(bad, "https://b.example.org").is_none() && a("https://b.example.org", bad).is_none(), "{bad}");
        }
        assert!(Addresses::new(None, Some("https://b.org")).is_none() && Addresses::new(Some("https://b.org"), None).is_none());
    }

    #[test]
    fn reads_what_a_browser_sends() {
        assert_eq!(dec("a%20b+c%2F%zz%4"), "a b c/%zz%4");
        assert_eq!(dec(&enc("https://x.y/oidc?a=b&c")), "https://x.y/oidc?a=b&c");
        assert_eq!(dec("%€"), "%€");
    }
}
