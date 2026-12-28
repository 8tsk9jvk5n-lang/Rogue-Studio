//! Log sanitisation.
//!
//! Two layers:
//! 1. [`Redacted`] wraps any value so `{}`/`{:?}` print `[redacted]`.
//! 2. [`sanitize`] scrubs free text (error strings from SDKs, URLs) of
//!    credential-shaped content before it is written to a log file.

use std::fmt;

pub const MASK: &str = "[redacted]";

pub struct Redacted<T>(pub T);

impl<T> fmt::Debug for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(MASK)
    }
}

impl<T> fmt::Display for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(MASK)
    }
}

/// Query/form parameter names whose values are always secret.
const SECRET_PARAMS: &[&str] = &[
    "key",
    "streamkey",
    "stream_key",
    "token",
    "access_token",
    "refresh_token",
    "client_secret",
    "password",
    "secret",
    "auth",
    "code",
];

/// Scrubs credential-shaped content from `input`:
/// - values of secret-named query parameters (`?token=abc` → `?token=[redacted]`)
/// - the stream-key path segment of RTMP/RTMPS/SRT URLs
///   (`rtmp://host/app/KEY` → `rtmp://host/app/[redacted]`)
/// - `Authorization: Bearer …` / `OAuth …` header values
pub fn sanitize(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for (i, token) in input.split(' ').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&sanitize_token(token));
    }
    redact_auth_headers(&out)
}

fn sanitize_token(token: &str) -> String {
    let lower = token.to_ascii_lowercase();
    let mut t = token.to_string();
    if ["rtmp://", "rtmps://", "srt://"].iter().any(|s| lower.starts_with(s)) {
        t = redact_ingest_key(&t);
    }
    redact_params(&t)
}

/// RTMP URLs are `scheme://host[:port]/app[/key]`. Anything after the app
/// segment is treated as the key.
fn redact_ingest_key(url: &str) -> String {
    let Some(scheme_end) = url.find("://") else { return url.to_string() };
    let rest = &url[scheme_end + 3..];
    let (path_part, query) = match rest.find('?') {
        Some(q) => (&rest[..q], &rest[q..]),
        None => (rest, ""),
    };
    let segments: Vec<&str> = path_part.split('/').collect();
    // [host, app, key...]
    if segments.len() >= 3 && segments[2..].iter().any(|s| !s.is_empty()) {
        format!("{}{}/{}/{}{}", &url[..scheme_end + 3], segments[0], segments[1], MASK, query)
    } else {
        url.to_string()
    }
}

fn redact_params(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(eq) = rest.find('=') {
        let (before, after) = rest.split_at(eq);
        let name_start = before
            .rfind(['?', '&', ';', ',', '"', '\'', '(', '{'])
            .map(|i| i + 1)
            .unwrap_or(0);
        let name = before[name_start..].trim().to_ascii_lowercase();
        result.push_str(before);
        result.push('=');
        let after = &after[1..];
        let value_end = after
            .find(['&', ';', ',', '"', '\'', ')', '}'])
            .unwrap_or(after.len());
        if SECRET_PARAMS.contains(&name.as_str()) && value_end > 0 {
            result.push_str(MASK);
        } else {
            result.push_str(&after[..value_end]);
        }
        rest = &after[value_end..];
    }
    result.push_str(rest);
    result
}

fn redact_auth_headers(s: &str) -> String {
    let mut out = s.to_string();
    for scheme in ["Bearer ", "bearer ", "OAuth ", "oauth:"] {
        let mut search_from = 0;
        while let Some(pos) = out[search_from..].find(scheme) {
            let start = search_from + pos + scheme.len();
            let end = out[start..]
                .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
                .map(|e| start + e)
                .unwrap_or(out.len());
            if end > start && &out[start..end] != MASK {
                out.replace_range(start..end, MASK);
            }
            search_from = start + MASK.len().min(out.len() - start);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapper_hides_value() {
        let r = Redacted("live_abc");
        assert_eq!(format!("{r}"), MASK);
        assert_eq!(format!("{r:?}"), MASK);
    }

    #[test]
    fn rtmp_key_segment_is_removed() {
        let s = sanitize("connecting to rtmp://live.twitch.tv/app/live_123_SECRET now");
        assert_eq!(s, "connecting to rtmp://live.twitch.tv/app/[redacted] now");
        assert!(!s.contains("SECRET"));
    }

    #[test]
    fn rtmps_with_port_and_query() {
        let s = sanitize("rtmps://a.rtmp.youtube.com:443/live2/abcd-efgh?backup=1");
        assert_eq!(s, "rtmps://a.rtmp.youtube.com:443/live2/[redacted]?backup=1");
    }

    #[test]
    fn server_url_without_key_is_untouched() {
        assert_eq!(sanitize("rtmp://live.twitch.tv/app"), "rtmp://live.twitch.tv/app");
        assert_eq!(sanitize("rtmp://live.twitch.tv/app/"), "rtmp://live.twitch.tv/app/");
    }

    #[test]
    fn secret_query_params() {
        let s = sanitize("GET https://api.example.com/x?user=bob&access_token=tok123&page=2");
        assert!(s.contains("user=bob"));
        assert!(s.contains("access_token=[redacted]"));
        assert!(s.contains("page=2"));
        assert!(!s.contains("tok123"));
    }

    #[test]
    fn bearer_headers() {
        let s = sanitize("Authorization: Bearer eyJhbGciOi.payload.sig failed");
        assert_eq!(s, "Authorization: Bearer [redacted] failed");
        let s = sanitize("PASS oauth:abcdef123");
        assert_eq!(s, "PASS oauth:[redacted]");
    }

    #[test]
    fn plain_text_unchanged() {
        let t = "Encoder started at 6000 kbps, keyframe=2";
        assert_eq!(sanitize(t), t);
    }
}
