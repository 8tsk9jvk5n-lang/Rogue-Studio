//! The online copy: a few of somebody's last backups, kept encrypted by Rogue
//! Studio's own small service. What's in one is up to
//! `rogue_studio_core::backup`.

use rogue_studio_core::secrets::SecretString;
use serde::{Deserialize, Serialize};

use crate::{Addresses, Error, net};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineBackup {
    pub id: String,
    /// When it arrived, in milliseconds.
    pub created_at: i64,
    pub bytes: u64,
    /// The version of Rogue Studio that made it.
    pub app: String,
}

#[derive(Deserialize)]
struct List {
    backups: Vec<OnlineBackup>,
}

/// Talks to the service with a token that is still good.
pub struct Online<'a> {
    pub at: &'a Addresses,
    pub access: &'a SecretString,
}

impl Online<'_> {
    async fn ask(&self, method: reqwest::Method, path: &str, body: Option<String>) -> Result<reqwest::Response, Error> {
        // 5 MB over a slow line needs more than the usual quarter of a minute.
        let large = body.is_some() || (method == reqwest::Method::GET && !path.is_empty());
        let mut r = rogue_studio_chat::http()
            .request(method, format!("{}/v1/backups{path}", self.at.backups))
            .timeout(std::time::Duration::from_secs(if large { 120 } else { 15 }))
            .bearer_auth(self.access.expose_secret());
        if let Some(b) = body {
            r = r.header("content-type", "application/json").body(b);
        }
        let r = r.send().await.map_err(net)?;
        match r.status().as_u16() {
            200..300 => Ok(r),
            401 => Err(Error::SignedOut),
            404 => Err(Error::Other("That backup isn't there any more.".into())),
            413 => Err(Error::Other("This backup is too large to keep online (5 MB). Save it to a file instead.".into())),
            429 => Err(Error::Other("That's a lot of backups in a short time. Try again in an hour.".into())),
            400 | 422 => Err(Error::Other("The service doesn't take this backup. Update Rogue Studio, or save it to a file.".into())),
            _ => Err(Error::Offline),
        }
    }

    pub async fn list(&self) -> Result<Vec<OnlineBackup>, Error> {
        Ok(self.ask(reqwest::Method::GET, "", None).await?.json::<List>().await.map_err(net)?.backups)
    }

    /// Keeps it; the oldest one goes when there are more than the service keeps.
    pub async fn add(&self, json: String) -> Result<Vec<OnlineBackup>, Error> {
        Ok(self.ask(reqwest::Method::POST, "", Some(json)).await?.json::<List>().await.map_err(net)?.backups)
    }

    pub async fn get(&self, id: &str) -> Result<String, Error> {
        self.ask(reqwest::Method::GET, &path(id)?, None).await?.text().await.map_err(net)
    }

    pub async fn delete(&self, id: &str) -> Result<(), Error> {
        self.ask(reqwest::Method::DELETE, &path(id)?, None).await.map(|_| ())
    }

    pub async fn delete_all(&self) -> Result<(), Error> {
        self.ask(reqwest::Method::DELETE, "", None).await.map(|_| ())
    }
}

fn path(id: &str) -> Result<String, Error> {
    let ok = id.len() == 36 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    if ok { Ok(format!("/{id}")) } else { Err(Error::Other("That backup isn't there any more.".into())) }
}
