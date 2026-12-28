//! Backups: to a file, and online for whoever signs in with Rogue ID.
//!
//! What's in one is decided in `rogue_studio_core::backup`; signing in and the
//! online copies are in `rogue_studio_account`. Nothing here runs by itself,
//! and nothing here can touch a running stream.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rogue_studio_account::{Addresses, Ahead, Error, Online, OnlineBackup, Person, SignIn, Tokens};
use rogue_studio_core::backup::{self, Checked, Summary};
use rogue_studio_core::error::ErrorPayload;
use rogue_studio_core::media::RecordingState;
use rogue_studio_core::secrets::{SecretKey, SecretString};
use rogue_studio_core::{CoreError, CoreResult};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::state::AppState;

type CmdResult<T> = Result<T, ErrorPayload>;

const SIGN_IN_WAIT: Duration = Duration::from_secs(600);
/// Rogue ID's lasts ten minutes.
const ACCESS_FOR: Duration = Duration::from_secs(480);
const SAFETY_COPIES: usize = 3;

fn payload(e: CoreError) -> ErrorPayload {
    ErrorPayload::from(&e)
}
fn invalid(m: impl Into<String>) -> ErrorPayload {
    payload(CoreError::validation(m.into()))
}
fn token_key() -> SecretKey {
    SecretKey::new("rogue-id/refresh-token").expect("static key name")
}
fn person_key() -> SecretKey {
    SecretKey::new("rogue-id/person").expect("static key name")
}

pub struct BackupState {
    at: Option<Addresses>,
    /// The sign-in that's waiting for the browser.
    waiting: Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
    /// One at a time: a refresh token works once.
    access: tokio::sync::Mutex<Option<(SecretString, Instant)>>,
    /// What the list on Overview showed last, to open one of them. Only in memory.
    ahead: Mutex<Vec<Ahead>>,
}

impl Default for BackupState {
    fn default() -> Self {
        let (id, online) = (option_env!("ROGUE_ID_URL"), option_env!("ROGUE_STUDIO_ONLINE_URL"));
        #[allow(unused_mut)]
        let mut at = Addresses::new(id, online);
        // Debug builds only: other addresses, to try it out.
        #[cfg(debug_assertions)]
        if let (Ok(id), Ok(online)) = (std::env::var("ROGUE_ID_TEST_URL"), std::env::var("ROGUE_STUDIO_ONLINE_TEST_URL")) {
            at = Addresses::new(Some(&id), Some(&online));
        }
        BackupState { at, waiting: Mutex::new(None), access: tokio::sync::Mutex::new(None), ahead: Mutex::new(Vec::new()) }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupOverview {
    /// Whether this build knows where Rogue ID and the online backups are.
    pub online: bool,
    pub person: Option<Person>,
}

fn person(state: &AppState) -> Option<Person> {
    let text = state.secrets.get(&person_key()).ok().flatten()?;
    state.secrets.get(&token_key()).ok().flatten()?;
    serde_json::from_str(text.expose_secret()).ok()
}

fn overview(state: &AppState, st: &BackupState) -> BackupOverview {
    BackupOverview { online: st.at.is_some(), person: st.at.as_ref().and_then(|_| person(state)) }
}

#[tauri::command]
pub async fn backup_overview(state: State<'_, AppState>, st: State<'_, BackupState>) -> CmdResult<BackupOverview> {
    Ok(overview(&state, &st))
}

// ------------------------------------------------------------------ files

fn home(app: &AppHandle) -> Option<String> {
    app.path().home_dir().ok().map(|h| h.to_string_lossy().into_owned())
}

fn make(app: &AppHandle, state: &AppState, viewers: bool) -> CmdResult<String> {
    let version = app.package_info().version.to_string();
    state.with_db(|db| backup::export(db.conn(), &version, home(app).as_deref(), viewers))
}

/// All of it or nothing, and only readable for the person whose computer it is.
fn write_file(path: &Path, text: &str) -> CoreResult<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    let part = path.with_file_name(name);
    let write = || -> std::io::Result<()> {
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        let mut f = o.open(&part)?;
        std::io::Write::write_all(&mut f, text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&part, path)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&part);
        CoreError::Io(e)
    })
}

#[tauri::command]
pub async fn save_backup_file(app: AppHandle, state: State<'_, AppState>, path: String, viewers: bool) -> CmdResult<()> {
    let mut path = PathBuf::from(path);
    if path.extension().and_then(|e| e.to_str()).is_none_or(|e| !e.eq_ignore_ascii_case("json")) {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(".json");
        path.set_file_name(name);
    }
    if path.is_dir() {
        return Err(invalid("Choose a file name, not a folder."));
    }
    let text = make(&app, &state, viewers)?;
    write_file(&path, &text).map_err(payload)?;
    tracing::info!(bytes = text.len(), viewers, "backup saved to a file");
    Ok(())
}

fn read_file(path: &str) -> CmdResult<String> {
    let path = Path::new(path);
    let meta = std::fs::metadata(path).map_err(|e| payload(CoreError::Io(e)))?;
    if !meta.is_file() || meta.len() as usize > backup::MAX_BYTES {
        return Err(invalid("This isn't a backup of Rogue Studio."));
    }
    std::fs::read_to_string(path).map_err(|_| invalid("This isn't a backup of Rogue Studio."))
}

fn read(app: &AppHandle, text: &str) -> CmdResult<Checked> {
    backup::check(text, home(app).as_deref()).map_err(payload)
}

/// What's in it, before anything changes.
#[tauri::command]
pub async fn look_at_backup_file(app: AppHandle, state: State<'_, AppState>, path: String) -> CmdResult<Summary> {
    let checked = read(&app, &read_file(&path)?)?;
    state.with_db(|db| checked.summary(db.conn()))
}

#[tauri::command]
pub async fn restore_backup_file(app: AppHandle, path: String) -> CmdResult<()> {
    put_back(&app, &read_file(&path)?)
}

fn safety_dir(app: &AppHandle) -> CmdResult<PathBuf> {
    let dir = app.state::<AppState>().paths.data_dir.join("backups");
    std::fs::create_dir_all(&dir).map_err(|e| payload(CoreError::Io(e)))?;
    Ok(dir)
}

/// First a copy of how it is now, then the backup in its place, then a new start of the program.
fn put_back(app: &AppHandle, text: &str) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let busy = app.try_state::<crate::live::LiveState>().is_some_and(|l| crate::live::on_air(&l).0);
    if busy {
        return Err(invalid("End the stream first."));
    }
    if state.engine().recording_stats().state == RecordingState::Recording {
        return Err(invalid("Stop recording first."));
    }
    let checked = read(app, text)?;
    let dir = safety_dir(app)?;
    let name = format!("before-restoring-{}.json", chrono::Local::now().format("%Y-%m-%d-%H%M%S"));
    write_file(&dir.join(name), &make(app, &state, true)?).map_err(payload)?;
    keep_newest(&dir);
    state.with_db(|db| checked.restore(db.conn_mut()))?;
    tracing::info!("backup restored; restarting");
    app.restart();
}

fn keep_newest(dir: &Path) {
    let mut all: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("before-restoring-") && n.ends_with(".json")))
        .collect();
    all.sort();
    for old in all.iter().rev().skip(SAFETY_COPIES) {
        let _ = std::fs::remove_file(old);
    }
}

// ------------------------------------------------------------------ online

fn told(e: Error) -> ErrorPayload {
    invalid(e.to_string())
}

fn address(st: &BackupState) -> CmdResult<Addresses> {
    st.at.clone().ok_or_else(|| invalid("Online backups aren't available in this version."))
}

fn forget(state: &AppState) {
    let _ = state.secrets.delete(&token_key());
    let _ = state.secrets.delete(&person_key());
}

fn keep(state: &AppState, t: &Tokens) -> CmdResult<()> {
    state.secrets.set(&token_key(), &t.refresh).map_err(payload)
}

/// Opens the browser, and waits until the person is back or cancels.
#[tauri::command]
pub async fn online_sign_in(app: AppHandle) -> CmdResult<BackupOverview> {
    let (state, st) = (app.state::<AppState>(), app.state::<BackupState>());
    let at = address(&st)?;
    let sign_in = SignIn::start(&at).await.map_err(told)?;
    app.opener().open_url(&sign_in.url, None::<&str>).map_err(|_| invalid("The browser couldn't be opened."))?;
    let (stop, stopped) = tokio::sync::oneshot::channel();
    // One before this one ends here: its sender is dropped.
    *st.waiting.lock().unwrap_or_else(|p| p.into_inner()) = Some(stop);
    let done = tokio::select! {
        r = sign_in.finish(SIGN_IN_WAIT) => r.map_err(told),
        _ = stopped => Err(invalid("You didn't sign in. Nothing changed.")),
    };
    let (person, tokens) = done?;
    st.waiting.lock().unwrap_or_else(|p| p.into_inner()).take();
    let mut access = st.access.lock().await;
    keep(&state, &tokens)?;
    let text = serde_json::to_string(&person).map_err(|e| payload(e.into()))?;
    state.secrets.set(&person_key(), &SecretString::new(text)).map_err(payload)?;
    *access = Some((tokens.access, Instant::now()));
    drop(access);
    tracing::info!("signed in with Rogue ID");
    Ok(overview(&state, &st))
}

#[tauri::command]
pub async fn online_cancel_sign_in(st: State<'_, BackupState>) -> CmdResult<()> {
    if let Some(stop) = st.waiting.lock().unwrap_or_else(|p| p.into_inner()).take() {
        let _ = stop.send(());
    }
    Ok(())
}

/// Signs out here at once; Rogue ID hears it when it can be reached.
#[tauri::command]
pub async fn online_sign_out(state: State<'_, AppState>, st: State<'_, BackupState>) -> CmdResult<BackupOverview> {
    let mut access = st.access.lock().await;
    *access = None;
    st.ahead.lock().unwrap_or_else(|p| p.into_inner()).clear();
    let old = state.secrets.get(&token_key()).ok().flatten();
    forget(&state);
    if let (Some(at), Some(old)) = (st.at.clone(), old)
        && let Err(e) = rogue_studio_account::sign_out(&at, &old).await
    {
        tracing::info!(error = %e, "Rogue ID didn't hear the sign-out; it ends by itself");
    }
    drop(access);
    Ok(overview(&state, &st))
}

/// What the online service is asked.
enum Ask {
    List,
    Add(String),
    Get(String),
    /// One of them, or all.
    Delete(Option<String>),
    /// Not a backup: what's coming up for them in the other Rogue products.
    Ahead,
}

enum Answer {
    List(Vec<OnlineBackup>),
    Backup(String),
    Ahead(Option<Vec<Ahead>>),
}

impl Answer {
    fn list(self) -> Vec<OnlineBackup> {
        if let Answer::List(l) = self { l } else { Vec::new() }
    }
    fn backup(self) -> String {
        if let Answer::Backup(b) = self { b } else { String::new() }
    }
}

async fn ask_with(online: &Online<'_>, ask: &Ask) -> Result<Answer, Error> {
    match ask {
        Ask::Get(id) => return online.get(id).await.map(Answer::Backup),
        Ask::Add(text) => return online.add(text.clone()).await.map(Answer::List),
        Ask::Delete(Some(id)) => online.delete(id).await?,
        Ask::Delete(None) => online.delete_all().await?,
        Ask::Ahead => return online.ahead().await.map(Answer::Ahead),
        Ask::List => {}
    }
    online.list().await.map(Answer::List)
}

/// Asks with a token that works. When Rogue ID says the sign-in is over, it's over here too.
async fn online(app: &AppHandle, ask: Ask) -> CmdResult<Answer> {
    let (state, st) = (app.state::<AppState>(), app.state::<BackupState>());
    let at = address(&st)?;
    let mut access = st.access.lock().await;
    for fresh in [false, true] {
        if fresh || access.as_ref().is_none_or(|(_, since)| since.elapsed() > ACCESS_FOR) {
            let Some(old) = state.secrets.get(&token_key()).map_err(payload)? else {
                return Err(told(Error::SignedOut));
            };
            match rogue_studio_account::refresh(&at, &old).await {
                Ok(t) => {
                    keep(&state, &t)?;
                    *access = Some((t.access, Instant::now()));
                }
                Err(Error::SignedOut) => {
                    *access = None;
                    forget(&state);
                    return Err(told(Error::SignedOut));
                }
                Err(e) => return Err(told(e)),
            }
        }
        let Some((token, _)) = access.as_ref() else { break };
        match ask_with(&Online { at: &at, access: token }, &ask).await {
            // It can have ended a moment ago: once more with a new one, which tells.
            Err(Error::SignedOut) if !fresh => continue,
            r => return r.map_err(told),
        }
    }
    Err(told(Error::SignedOut))
}

#[tauri::command]
pub async fn online_backups(app: AppHandle) -> CmdResult<Vec<OnlineBackup>> {
    Ok(online(&app, Ask::List).await?.list())
}

/// Never with the names of viewers: those stay on this computer.
#[tauri::command]
pub async fn save_backup_online(app: AppHandle) -> CmdResult<Vec<OnlineBackup>> {
    let text = make(&app, &app.state::<AppState>(), false)?;
    let bytes = text.len();
    let list = online(&app, Ask::Add(text)).await?.list();
    tracing::info!(bytes, "backup saved online");
    Ok(list)
}

#[tauri::command]
pub async fn look_at_online_backup(app: AppHandle, id: String) -> CmdResult<Summary> {
    let checked = read(&app, &online(&app, Ask::Get(id)).await?.backup())?;
    app.state::<AppState>().with_db(|db| checked.summary(db.conn()))
}

#[tauri::command]
pub async fn restore_online_backup(app: AppHandle, id: String) -> CmdResult<()> {
    put_back(&app, &online(&app, Ask::Get(id)).await?.backup())
}

/// One of them, or all when there's no id.
#[tauri::command]
pub async fn delete_online_backup(app: AppHandle, id: Option<String>) -> CmdResult<Vec<OnlineBackup>> {
    Ok(online(&app, Ask::Delete(id)).await?.list())
}

// ------------------------------------------------------------- coming up

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComingUp {
    /// Whether they switched it on for Rogue Studio, at Rogue ID.
    pub on: bool,
    pub items: Vec<Ahead>,
}

/// Somebody's own next events and work in the other Rogue products. Asked while Overview is open.
#[tauri::command]
pub async fn coming_up(app: AppHandle) -> CmdResult<ComingUp> {
    let list = match online(&app, Ask::Ahead).await? {
        Answer::Ahead(l) => l,
        _ => None,
    };
    let st = app.state::<BackupState>();
    *st.ahead.lock().unwrap_or_else(|p| p.into_inner()) = list.clone().unwrap_or_default();
    Ok(ComingUp { on: list.is_some(), items: list.unwrap_or_default() })
}

/// Opens one of the list in the browser. The page only says which: the address stays here.
#[tauri::command]
pub async fn open_coming_up(app: AppHandle, id: String) -> CmdResult<()> {
    let url = app.state::<BackupState>().ahead.lock().unwrap_or_else(|p| p.into_inner()).iter().find(|a| a.id == id).map(|a| a.url.clone());
    let Some(url) = url else { return Err(invalid("That isn't in the list any more.")) };
    app.opener().open_url(&url, None::<&str>).map_err(|_| invalid("The browser couldn't be opened."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_whole_or_not_there() {
        let dir = std::env::temp_dir().join(format!("rogue-backup-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("my.backup.json");
        write_file(&f, "one").unwrap();
        write_file(&f, "two").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing left behind");
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&f).unwrap().permissions()) & 0o777, 0o600);
        assert!(write_file(&dir.join("no/such/folder.json"), "x").is_err());
        for i in 0..5 {
            write_file(&dir.join(format!("before-restoring-2026-12-25-10000{i}.json")), "x").unwrap();
        }
        keep_newest(&dir);
        let mut left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["before-restoring-2026-12-25-100002.json", "before-restoring-2026-12-25-100003.json", "before-restoring-2026-12-25-100004.json", "my.backup.json"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
