//! Extra Life and other DonorDrive events: donations to a participant or
//! team, from the public API (github.com/DonorDrive/PublicAPI). It asks for
//! at most one request every 15 seconds, so the donation list is only read
//! when the total has changed.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::StatusCode;
use rogue_studio_chat::common::net_err;
use rogue_studio_core::integrations::{Service, money};
use rogue_studio_core::overlays::ActivityKind;
use serde_json::{Value, json};

use crate::{End, Link, Seen, Update, enc, locked, number, text};

const EVERY: Duration = Duration::from_secs(15);

pub(crate) struct Shared {
    base: String,
    kind: String,
    id: String,
    first_look: Mutex<bool>,
    seen: Mutex<Seen>,
}

impl Shared {
    pub fn new(base: String, kind: String, id: String) -> Arc<Self> {
        Arc::new(Shared { base, kind, id, first_look: Mutex::new(true), seen: Mutex::default() })
    }
}

pub(crate) async fn session(s: Arc<Shared>, link: Link) -> End {
    match run(&s, &link).await {
        Err(e) => e,
        Ok(()) => End::Retry("DonorDrive stopped answering.".into()),
    }
}

/// `None` when nothing changed since `etag`.
async fn get(url: &str, etag: &mut String) -> Result<Option<Value>, End> {
    let mut r = rogue_studio_chat::http().get(url);
    if !etag.is_empty() {
        r = r.header("If-None-Match", etag.as_str());
    }
    let r = r.send().await.map_err(|e| End::Retry(net_err(e)))?;
    match r.status() {
        StatusCode::NOT_MODIFIED => return Ok(None),
        StatusCode::NO_CONTENT => return Ok(Some(json!([]))),
        StatusCode::NOT_FOUND | StatusCode::BAD_REQUEST => return Err(End::Fatal("That fundraising page wasn't found. Check the ID, whether it's a participant or a team, and the site.".into())),
        s if !s.is_success() => return Err(End::Retry(format!("DonorDrive answered HTTP {}.", s.as_u16()))),
        _ => {}
    }
    if let Some(t) = r.headers().get("etag").and_then(|v| v.to_str().ok()) {
        *etag = t.to_string();
    }
    r.json().await.map(Some).map_err(|e| End::Retry(net_err(e)))
}

async fn run(s: &Shared, link: &Link) -> Result<(), End> {
    let page = format!("{}/api/{}/{}", s.base, s.kind, enc(&s.id));
    let (mut tag, mut list_tag) = (String::new(), String::new());
    let mut up = false;
    loop {
        if let Some(v) = get(&format!("{page}?version=1.6"), &mut tag).await? {
            // The docs show the single page inside a list.
            let p = v.as_array().and_then(|a| a.first()).unwrap_or(&v).clone();
            let raised = number(&p["sumDonations"]).unwrap_or(0.0);
            link.send(Update::Charity { raised, goal: number(&p["fundraisingGoal"]), currency: "USD".into() });
            tokio::time::sleep(if up { EVERY } else { Duration::ZERO }).await;
            if let Some(list) = get(&format!("{page}/donations?version=1.6&limit=100"), &mut list_tag).await? {
                announce(s, link, &list);
            }
            if !up {
                up = true;
                link.connected([&p["displayName"], &p["name"]].into_iter().map(text).find(|n| !n.is_empty()).unwrap_or_default());
            }
        }
        tokio::time::sleep(EVERY).await;
    }
}

fn announce(s: &Shared, link: &Link, list: &Value) {
    let first = std::mem::replace(&mut *locked(&s.first_look), false);
    // Newest first; announce oldest first.
    for d in list.as_array().into_iter().flatten().rev() {
        if !locked(&s.seen).first(&text(&d["donationID"])) || first {
            continue;
        }
        // Donors can hide their name, amount and message.
        let value = number(&d["amount"]);
        let amount = value.map(|v| money(v, "USD")).unwrap_or_default();
        link.activity(ActivityKind::CharityDonation, Service::DonorDrive, d["displayName"].as_str().unwrap_or(""), amount.clone(), d["message"].as_str().unwrap_or(""), json!({ "amount": value, "formatted": amount }));
    }
}
