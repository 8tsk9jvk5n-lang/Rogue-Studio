//! Updates: available when the build was made with an update signing key
//! and address (the release workflow adds them). Updates are signed; the
//! updater refuses anything not signed with this build's key.

use std::sync::Mutex;

use rogue_studio_core::{CoreError, now_millis};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::state::AppState;

type CmdResult<T> = Result<T, rogue_studio_core::error::ErrorPayload>;

fn err(msg: impl Into<String>) -> rogue_studio_core::error::ErrorPayload {
    rogue_studio_core::error::ErrorPayload::from(&CoreError::validation(msg.into()))
}

#[derive(Default)]
pub struct UpdateState {
    pending: Mutex<Option<Update>>,
    last_checked: Mutex<Option<i64>>,
    installing: Mutex<bool>,
}

/// Whether this build's configuration has an updater section.
pub fn configured(config: &tauri::Config) -> bool {
    config.plugins.0.get("updater").and_then(|u| u.get("pubkey")).and_then(|k| k.as_str()).is_some_and(|k| !k.trim().is_empty())
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    pub version: String,
    pub notes: String,
    pub date: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub configured: bool,
    pub current_version: String,
    pub check_automatically: bool,
    pub last_checked: Option<i64>,
    pub available: Option<Available>,
    pub installing: bool,
}

fn available(u: &Update) -> Available {
    Available { version: u.version.clone(), notes: u.body.clone().unwrap_or_default(), date: u.date.map(|d| d.to_string()) }
}

fn status(app: &AppHandle, state: &AppState) -> UpdateStatus {
    let u = app.state::<UpdateState>();
    UpdateStatus {
        configured: configured(app.config()),
        current_version: app.package_info().version.to_string(),
        check_automatically: state.with_db(|db| rogue_studio_core::settings::load_app_settings(db.conn())).map(|s| s.check_updates).unwrap_or(true),
        last_checked: *u.last_checked.lock().unwrap_or_else(|p| p.into_inner()),
        available: u.pending.lock().unwrap_or_else(|p| p.into_inner()).as_ref().map(available),
        installing: *u.installing.lock().unwrap_or_else(|p| p.into_inner()),
    }
}

async fn check(app: &AppHandle) -> Result<Option<Available>, String> {
    if !configured(app.config()) {
        return Err("Updates aren't set up in this build.".into());
    }
    let updater = app.updater().map_err(|e| e.to_string())?;
    let found = updater.check().await.map_err(|e| format!("Couldn't check for updates: {e}"))?;
    let u = app.state::<UpdateState>();
    *u.last_checked.lock().unwrap_or_else(|p| p.into_inner()) = Some(now_millis());
    let out = found.as_ref().map(available);
    *u.pending.lock().unwrap_or_else(|p| p.into_inner()) = found;
    Ok(out)
}

/// Checks once, shortly after start, when the user allows it.
pub fn init(app: &AppHandle) {
    if !configured(app.config()) {
        return;
    }
    let state = app.state::<AppState>();
    let auto = state.with_db(|db| rogue_studio_core::settings::load_app_settings(db.conn())).map(|s| s.check_updates).unwrap_or(true);
    if !auto {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(15)).await;
        match check(&app).await {
            Ok(Some(a)) => {
                tracing::info!(version = %a.version, "update available");
                let _ = app.emit("update-available", a);
            }
            Ok(None) => tracing::info!("no update available"),
            Err(e) => tracing::warn!(error = %e, "update check failed"),
        }
    });
}

#[tauri::command]
pub async fn update_status(app: AppHandle, state: State<'_, AppState>) -> CmdResult<UpdateStatus> {
    Ok(status(&app, &state))
}

#[tauri::command]
pub async fn check_for_updates(app: AppHandle, state: State<'_, AppState>) -> CmdResult<UpdateStatus> {
    check(&app).await.map_err(err)?;
    Ok(status(&app, &state))
}

/// Downloads, verifies the signature, installs and restarts. Refused while
/// streaming or recording.
#[tauri::command]
pub async fn install_update(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    if let Some(live) = app.try_state::<crate::live::LiveState>()
        && crate::live::on_air(&live).0
    {
        return Err(err("End the stream before updating."));
    }
    if state.engine().recording_stats().state == rogue_studio_core::media::RecordingState::Recording {
        return Err(err("Stop recording before updating."));
    }
    let update = app.state::<UpdateState>().pending.lock().unwrap_or_else(|p| p.into_inner()).take().ok_or_else(|| err("Check for updates first."))?;
    *app.state::<UpdateState>().installing.lock().unwrap_or_else(|p| p.into_inner()) = true;
    let mut received = 0u64;
    let progress_app = app.clone();
    let result = update
        .download_and_install(
            move |chunk, total| {
                received += chunk as u64;
                let _ = progress_app.emit("update-progress", serde_json::json!({ "received": received, "total": total }));
            },
            || {},
        )
        .await;
    *app.state::<UpdateState>().installing.lock().unwrap_or_else(|p| p.into_inner()) = false;
    result.map_err(|e| err(format!("The update couldn't be installed: {e}")))?;
    tracing::info!("update installed; restarting");
    app.restart();
}
