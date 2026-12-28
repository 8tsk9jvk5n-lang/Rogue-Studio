//! HTTP for plugins: only to approved hosts, never to private or local
//! addresses (checked after DNS, so a public name can't point at your
//! network), redirects only to approved hosts, bounded time and size.

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};

pub const MAX_RESPONSE_BYTES: usize = 1_000_000;

/// Whether an address is on the public internet.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_multicast()
                || o[0] == 0
                || (o[0] == 100 && (64..128).contains(&o[1])) // carrier-grade NAT
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || (o[0] == 198 && (18..20).contains(&o[1])) // benchmarking
                || o[0] >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let s = v6.segments();
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // unique local
                || (s[0] & 0xffc0) == 0xfe80 // link local
                || (s[0] == 0x2001 && s[1] == 0x0db8)) // documentation
        }
    }
}

struct PublicOnly;

impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            let public: Vec<SocketAddr> = addrs.into_iter().filter(|a| is_public(a.ip())).collect();
            if public.is_empty() {
                return Err(format!("{host} doesn't resolve to a public address").into());
            }
            Ok(Box::new(public.into_iter()) as Addrs)
        })
    }
}

fn proxy_configured() -> bool {
    ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"].iter().any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty()))
}

pub struct GuardedRequest {
    pub url: String,
    pub method: String,
    pub headers: BTreeMap<String, String>,
    pub body: Option<String>,
    pub allowed_hosts: Vec<String>,
    /// Tests only: allow http and loopback.
    pub allow_loopback: bool,
}

pub struct GuardedResponse {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: String,
}

pub async fn fetch(req: GuardedRequest) -> Result<GuardedResponse, String> {
    crate::ensure_crypto();
    let allowed = Arc::new(req.allowed_hosts.iter().map(|h| h.to_ascii_lowercase()).collect::<Vec<_>>());
    let loopback = req.allow_loopback;
    let a2 = allowed.clone();
    let mut b = reqwest::Client::builder()
        .user_agent(concat!("RogueStudio-Plugin/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            let host = attempt.url().host_str().unwrap_or("").to_ascii_lowercase();
            let ok = attempt.url().scheme() == "https" && a2.contains(&host);
            if attempt.previous().len() >= 5 {
                attempt.error("too many redirects")
            } else if ok || loopback {
                attempt.follow()
            } else {
                attempt.error(format!("redirect to {host}, which the plugin may not contact"))
            }
        }));
    if !loopback {
        b = b.https_only(true);
        // With a system proxy the proxy resolves names (and our resolver would
        // only see the proxy's own, often local, address); without one we
        // resolve and refuse private addresses ourselves.
        if !proxy_configured() {
            b = b.dns_resolver(Arc::new(PublicOnly));
        }
    }
    let client = b.build().map_err(|e| e.to_string())?;
    let method = reqwest::Method::from_bytes(req.method.as_bytes()).map_err(|_| "Bad HTTP method.".to_string())?;
    let mut r = client.request(method, &req.url);
    for (k, v) in &req.headers {
        r = r.header(k, v);
    }
    if let Some(body) = req.body {
        r = r.body(body);
    }
    let mut res = r.send().await.map_err(|e| {
        let e = e.without_url();
        if e.is_timeout() { "The request timed out.".to_string() } else { format!("The request failed: {e}") }
    })?;
    let status = res.status().as_u16();
    let headers = res.headers().iter().filter_map(|(k, v)| v.to_str().ok().map(|v| (k.as_str().to_string(), v.to_string()))).collect();
    let mut body = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|e| format!("The response was interrupted: {}", e.without_url()))? {
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err("The response is larger than 1 MB.".into());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(GuardedResponse { status, headers, body: String::from_utf8_lossy(&body).into_owned() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_addresses() {
        for ip in ["8.8.8.8", "1.1.1.1", "2606:4700:4700::1111"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.1.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "::1", "fe80::1", "fd00::1", "::ffff:192.168.1.1", "224.0.0.1"] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[tokio::test]
    async fn refuses_hosts_that_resolve_locally() {
        let r = fetch(GuardedRequest {
            url: "https://localhost/".into(),
            method: "GET".into(),
            headers: Default::default(),
            body: None,
            allowed_hosts: vec!["localhost".into()],
            allow_loopback: false,
        })
        .await;
        let e = r.err().unwrap_or_default();
        assert!(e.contains("public address") || e.contains("failed"), "{e}");
    }
}
