//! Settings › About: version, licence and third-party notices.

use std::path::PathBuf;

use rogue_studio_core::CoreError;
use serde::Serialize;
use tauri::{AppHandle, Manager};

type CmdResult<T> = Result<T, rogue_studio_core::error::ErrorPayload>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AboutInfo {
    pub version: String,
    pub licence: &'static str,
    /// Where the source code is published, when the build says.
    pub source_url: Option<&'static str>,
    pub os: &'static str,
    pub arch: &'static str,
    pub data_folder: String,
}

fn resource(app: &AppHandle, name: &str) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(r) = app.path().resource_dir() {
        candidates.push(r.join(name));
    }
    if cfg!(debug_assertions) {
        candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join(name));
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn source_url() -> Option<&'static str> {
    option_env!("ROGUE_SOURCE_URL").filter(|u| u.starts_with("https://"))
}

/// The page with the newest version, for copies that don't update themselves.
#[tauri::command]
pub async fn open_download_page(app: AppHandle) -> CmdResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let fail = |m: String| rogue_studio_core::error::ErrorPayload::from(&CoreError::validation(m));
    let url = source_url().ok_or_else(|| fail("This copy doesn't know where it was downloaded.".into()))?;
    app.opener().open_url(format!("{url}/releases/latest"), None::<&str>).map_err(|e| fail(e.to_string()))
}

#[tauri::command]
pub async fn about(app: AppHandle) -> CmdResult<AboutInfo> {
    Ok(AboutInfo {
        version: app.package_info().version.to_string(),
        licence: "GNU General Public License, version 2 or later (version 3 for builds with voice recognition)",
        source_url: source_url(),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        data_folder: crate::data_dir(&app).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
    })
}

/// The full text of LICENSE or THIRD-PARTY-NOTICES.md shipped with the app.
#[tauri::command]
pub async fn legal_text(app: AppHandle, which: String) -> CmdResult<String> {
    let name = match which.as_str() {
        "licence" => "LICENSE",
        "notices" => "THIRD-PARTY-NOTICES.md",
        _ => return Err(rogue_studio_core::error::ErrorPayload::from(&CoreError::validation("Unknown document."))),
    };
    let path = resource(&app, name).ok_or_else(|| rogue_studio_core::error::ErrorPayload::from(&CoreError::NotFound(name.into())))?;
    std::fs::read_to_string(path).map_err(|e| rogue_studio_core::error::ErrorPayload::from(&CoreError::validation(e.to_string())))
}
