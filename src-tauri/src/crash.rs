//! Crash reports in the app: a panic hook, detection of an unclean exit
//! last time, and commands to read, copy, delete or share reports. Nothing
//! is sent anywhere unless the user chooses to.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rogue_studio_core::crash::{self as core, CrashKind, CrashSummary, Environment};
use rogue_studio_core::{CoreError, now_millis};
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

type CmdResult<T> = Result<T, rogue_studio_core::error::ErrorPayload>;

static DIR: OnceLock<PathBuf> = OnceLock::new();
static ENV: OnceLock<Environment> = OnceLock::new();

/// Where "Report a problem" leads, if this build sets one (https only).
pub fn issues_url() -> Option<&'static str> {
    option_env!("ROGUE_ISSUES_URL").filter(|u| u.starts_with("https://"))
}

fn err(msg: impl Into<String>) -> rogue_studio_core::error::ErrorPayload {
    rogue_studio_core::error::ErrorPayload::from(&CoreError::validation(msg.into()))
}

/// Call first in setup, before logging starts (so the previous session's
/// log tail is read as it was).
pub fn init(data_dir: &Path, log_file: Option<&Path>, home: Option<&Path>) {
    let dir = core::reports_dir(data_dir);
    let env = Environment::current(env!("CARGO_PKG_VERSION"), home);
    let log = log_file.map(Path::to_path_buf);
    core::begin_session(&dir, || log.as_deref().map(|p| core::tail(p, core::LOG_TAIL_LINES)).unwrap_or_default(), now_millis(), &env);
    let _ = DIR.set(dir);
    let _ = ENV.set(env);
    install_panic_hook();
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let (Some(dir), Some(env)) = (DIR.get(), ENV.get()) {
            let message = info
                .payload()
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| info.payload().downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".into());
            let location = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_default();
            let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
            let backtrace = std::backtrace::Backtrace::force_capture().to_string();
            let at = now_millis();
            let text = core::panic_report(&message, &location, &thread, &backtrace, at, env);
            let _ = core::write(dir, CrashKind::Panic, at, &text);
        }
        previous(info);
    }));
}

/// Normal exit.
pub fn end_session() {
    if let Some(dir) = DIR.get() {
        core::end_session(dir);
    }
}

fn dir() -> CmdResult<&'static PathBuf> {
    DIR.get().ok_or_else(|| err("Crash reports aren't available."))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashOverview {
    pub reports: Vec<CrashSummary>,
    /// A report from since the user last looked, to mention once.
    pub notice: Option<CrashSummary>,
    pub folder: String,
    pub can_report: bool,
}

#[tauri::command]
pub async fn crash_reports() -> CmdResult<CrashOverview> {
    let d = dir()?;
    Ok(CrashOverview { reports: core::list(d), notice: core::unseen(d), folder: d.to_string_lossy().into_owned(), can_report: issues_url().is_some() })
}

#[tauri::command]
pub async fn read_crash_report(id: String) -> CmdResult<String> {
    core::read(dir()?, &id).ok_or_else(|| err("That report no longer exists."))
}

#[tauri::command]
pub async fn delete_crash_report(id: Option<String>) -> CmdResult<CrashOverview> {
    let d = dir()?;
    match id {
        Some(id) => {
            core::delete(d, &id);
        }
        None => core::delete_all(d),
    }
    crash_reports().await
}

#[tauri::command]
pub async fn dismiss_crash_notice() -> CmdResult<()> {
    let d = dir()?;
    if let Some(r) = core::list(d).first() {
        core::mark_seen(d, r.at_ms);
    }
    Ok(())
}

#[tauri::command]
pub async fn open_crash_folder(app: AppHandle) -> CmdResult<()> {
    let d = dir()?;
    std::fs::create_dir_all(d).map_err(|e| err(e.to_string()))?;
    app.opener().open_path(d.to_string_lossy(), None::<&str>).map_err(|e| err(e.to_string()))
}

/// Opens a new issue on the project's tracker with the report filled in;
/// the user reviews it in the browser before anything is posted.
#[tauri::command]
pub async fn report_crash(app: AppHandle, id: String) -> CmdResult<()> {
    let base = issues_url().ok_or_else(|| err("This build has no place to report problems; copy the report instead."))?;
    let text = core::read(dir()?, &id).ok_or_else(|| err("That report no longer exists."))?;
    // Browsers accept about 8 KB in a link; the start of a report has what matters most.
    let body: String = format!("<!-- Check this report before you post it. -->\n\n```\n{}\n```", text.chars().take(5_500).collect::<String>());
    let title = text.lines().find_map(|l| l.strip_prefix("What happened: ")).unwrap_or("Crash report").chars().take(100).collect::<String>();
    let url = format!("{base}?title={}&body={}", encode(&format!("Crash: {title}")), encode(&body));
    app.opener().open_url(url, None::<&str>).map_err(|e| err(e.to_string()))
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn encodes_urls() {
        assert_eq!(super::encode("a b&c=d/é"), "a%20b%26c%3Dd%2F%C3%A9");
    }
}
