//! Tiltify: donations to a campaign, from its public API
//! (developers.tiltify.com). Tiltify pushes only to public web servers, so
//! Rogue Studio asks every few seconds.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::StatusCode;
use rogue_studio_chat::common::net_err;
use rogue_studio_core::integrations::{Service, TiltifyRef, money};
use rogue_studio_core::now_millis;
use rogue_studio_core::overlays::ActivityKind;
use rogue_studio_core::secrets::SecretString;
use serde_json::{Value, json};

use crate::{End, Link, Seen, Update, enc, locked, number, text};

const EVERY: Duration = Duration::from_secs(10);
/// Donations are matched by when they completed; this much overlap makes up
/// for clocks that differ.
const OVERLAP_MS: i64 = 10 * 60_000;
const MAX_PAGES: usize = 5;

pub(crate) struct Shared {
    base: String,
    campaign: TiltifyRef,
    client_id: String,
    secret: SecretString,
    /// Set once the donations from before connecting are known.
    since_ms: Mutex<Option<i64>>,
    seen: Mutex<Seen>,
}

impl Shared {
    pub fn new(base: String, campaign: TiltifyRef, client_id: String, secret: SecretString) -> Arc<Self> {
        Arc::new(Shared { base, campaign, client_id, secret, since_ms: Mutex::new(None), seen: Mutex::default() })
    }
}

pub(crate) async fn session(s: Arc<Shared>, link: Link) -> End {
    match run(&s, &link).await {
        Err(e) => e,
        Ok(()) => End::Retry("Tiltify stopped answering.".into()),
    }
}

async fn token(s: &Shared) -> Result<(String, i64), End> {
    let r = rogue_studio_chat::http()
        .post(format!("{}/oauth/token", s.base))
        .json(&json!({ "grant_type": "client_credentials", "client_id": s.client_id, "client_secret": s.secret.expose_secret(), "scope": "public" }))
        .send()
        .await
        .map_err(|e| End::Retry(net_err(e)))?;
    let status = r.status();
    let v: Value = r.json().await.unwrap_or_default();
    match v["access_token"].as_str() {
        Some(t) if status.is_success() => Ok((t.into(), now_millis() + (v["expires_in"].as_i64().unwrap_or(7_200) - 120).max(60) * 1000)),
        _ if status.is_client_error() && status != StatusCode::TOO_MANY_REQUESTS => Err(End::Fatal("Tiltify didn't accept the client ID and secret.".into())),
        _ => Err(End::Retry(format!("Tiltify answered HTTP {}.", status.as_u16()))),
    }
}

async fn get(url: String, token: &str) -> Result<Value, End> {
    let r = rogue_studio_chat::http().get(url).bearer_auth(token).send().await.map_err(|e| End::Retry(net_err(e)))?;
    match r.status() {
        s if s.is_success() => r.json().await.map_err(|e| End::Retry(net_err(e))),
        StatusCode::NOT_FOUND => Err(End::Fatal("Tiltify has no such campaign. Check its address, and that it is published.".into())),
        s => Err(End::Retry(format!("Tiltify answered HTTP {}.", s.as_u16()))),
    }
}

/// "2026-12-23T14:45:00Z" from Unix milliseconds.
fn iso(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, t) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Howard Hinnant's civil-from-days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", t / 3_600, t / 60 % 60, t % 60)
}

async fn run(s: &Shared, link: &Link) -> Result<(), End> {
    let (mut tok, mut good_until) = token(s).await?;
    let find = match &s.campaign {
        TiltifyRef::Id(id) => format!("{}/api/public/campaigns/{}", s.base, enc(id)),
        TiltifyRef::Slugs { user, campaign } => format!("{}/api/public/campaigns/by/slugs/{}/{}", s.base, enc(user), enc(campaign)),
    };
    let mut up = false;
    loop {
        if now_millis() > good_until {
            (tok, good_until) = token(s).await?;
        }
        let c = get(find.clone(), &tok).await?["data"].take();
        let id = text(&c["id"]);
        if id.is_empty() {
            return Err(End::Retry("Tiltify's answer had no campaign.".into()));
        }
        if let Some(raised) = number(&c["total_amount_raised"]["value"]).or(number(&c["amount_raised"]["value"])) {
            link.send(Update::Charity { raised, goal: number(&c["goal"]["value"]), currency: text(&c["amount_raised"]["currency"]) });
        }
        donations(s, link, &id, &tok).await?;
        if !up {
            up = true;
            link.connected(text(&c["name"]));
        }
        tokio::time::sleep(EVERY).await;
    }
}

async fn donations(s: &Shared, link: &Link, campaign: &str, tok: &str) -> Result<(), End> {
    let known = *locked(&s.since_ms);
    let since = known.unwrap_or_else(now_millis) - OVERLAP_MS;
    let started = now_millis();
    let base = format!("{}/api/public/campaigns/{}/donations?limit=100&completed_after={}", s.base, enc(campaign), enc(&iso(since)));
    let mut all = Vec::new();
    let mut after = String::new();
    for _ in 0..MAX_PAGES {
        let url = if after.is_empty() { base.clone() } else { format!("{base}&after={}", enc(&after)) };
        let v = get(url, tok).await?;
        let page = v["data"].as_array().cloned().unwrap_or_default();
        let full = page.len() >= 100;
        all.extend(page);
        after = text(&v["metadata"]["after"]);
        if !full || after.is_empty() {
            break;
        }
    }
    // Oldest first, whatever order they came in.
    all.sort_by_key(|d| text(&d["completed_at"]));
    for d in &all {
        let new = locked(&s.seen).first(&text(&d["id"]));
        // The first look only learns what was there before connecting.
        if !new || known.is_none() {
            continue;
        }
        let (value, currency) = (number(&d["amount"]["value"]), text(&d["amount"]["currency"]));
        let amount = value.map(|v| money(v, &currency)).unwrap_or_default();
        link.activity(ActivityKind::CharityDonation, Service::Tiltify, d["donor_name"].as_str().unwrap_or(""), amount.clone(), d["donor_comment"].as_str().unwrap_or(""), json!({ "amount": value, "currency": currency, "formatted": amount }));
    }
    *locked(&s.since_ms) = Some(started);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::iso;

    #[test]
    fn dates_match_known_values() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(951_782_400_000), "2000-02-29T00:00:00Z");
        assert_eq!(iso(1_798_037_100_999), "2026-12-23T14:45:00Z");
    }
}
