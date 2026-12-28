//! Crash reports, kept on this computer.
//!
//! Two kinds: a Rust panic (message, place, backtrace) and an unclean
//! shutdown (the app didn't exit normally last time, e.g. a crash inside a
//! native library, or the computer turned off), which includes the end of
//! the previous log. Reports are scrubbed of secrets and of the user's home
//! folder before they are written. Nothing is ever sent; the user can read,
//! copy, delete, or choose to share a report.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::redact::sanitize;

pub const REPORTS_DIR: &str = "crash-reports";
const SESSION_MARKER: &str = "session.running";
const SEEN_FILE: &str = "seen";
/// Reports kept; older ones are deleted.
pub const MAX_REPORTS: usize = 20;
pub const LOG_TAIL_LINES: usize = 150;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CrashKind {
    Panic,
    Unclean,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CrashSummary {
    pub id: String,
    pub at_ms: i64,
    pub kind: CrashKind,
    /// First line of the problem, for lists.
    pub summary: String,
}

/// Facts about this build and computer that go in every report.
#[derive(Debug, Clone)]
pub struct Environment {
    pub version: String,
    pub os: String,
    pub arch: String,
    pub home: Option<String>,
}

impl Environment {
    pub fn current(version: &str, home: Option<&Path>) -> Environment {
        Environment {
            version: version.to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            home: home.map(|h| h.to_string_lossy().into_owned()).filter(|h| h.len() > 3),
        }
    }
}

/// Removes secrets (stream keys, tokens…) and the home folder (which
/// usually contains the user's name).
pub fn scrub(text: &str, env: &Environment) -> String {
    let mut s = text.to_string();
    if let Some(home) = &env.home {
        s = s.replace(home.as_str(), "~");
        // Backtraces on Windows may use forward slashes.
        let alt = home.replace('\\', "/");
        if alt != *home {
            s = s.replace(&alt, "~");
        }
    }
    s.lines().map(sanitize).collect::<Vec<_>>().join("\n")
}

fn header(kind: &str, at_ms: i64, env: &Environment) -> String {
    let when = chrono_like(at_ms);
    format!("Rogue Studio crash report\nKind: {kind}\nTime (UTC): {when}\nVersion: {}\nSystem: {} {}\n", env.version, env.os, env.arch)
}

/// UTC "YYYY-MM-DD HH:MM:SS" without a date library.
fn chrono_like(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil-from-days (Howard Hinnant), proleptic Gregorian.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// The text of a panic report.
pub fn panic_report(message: &str, location: &str, thread: &str, backtrace: &str, at_ms: i64, env: &Environment) -> String {
    let body = format!("{}\nWhat happened: {message}\nWhere: {location}\nThread: {thread}\n\nBacktrace:\n{backtrace}\n", header("panic", at_ms, env));
    scrub(&body, env)
}

/// The text of an unclean-shutdown report, with the end of the last log.
pub fn unclean_report(log_tail: &str, started_ms: Option<i64>, at_ms: i64, env: &Environment) -> String {
    let started = started_ms.map(chrono_like).unwrap_or_else(|| "unknown".into());
    let body = format!(
        "{}\nWhat happened: Rogue Studio didn't close normally last time (session started {started} UTC). It may have crashed, or the computer turned off.\n\nEnd of the log before that:\n{log_tail}\n",
        header("unclean shutdown", at_ms, env)
    );
    scrub(&body, env)
}

fn valid_id(id: &str) -> bool {
    id.len() < 80 && id.ends_with(".txt") && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.') && !id.contains("..")
}

/// Writes a report; returns its id. Old reports beyond the limit are removed.
pub fn write(dir: &Path, kind: CrashKind, at_ms: i64, text: &str) -> std::io::Result<String> {
    std::fs::create_dir_all(dir)?;
    let tag = match kind {
        CrashKind::Panic => "panic",
        CrashKind::Unclean => "unclean",
    };
    let mut id = format!("{at_ms}-{tag}.txt");
    let mut n = 1;
    while dir.join(&id).exists() {
        n += 1;
        id = format!("{at_ms}-{tag}-{n}.txt");
    }
    std::fs::write(dir.join(&id), text)?;
    let all = list(dir);
    for old in all.iter().skip(MAX_REPORTS) {
        let _ = std::fs::remove_file(dir.join(&old.id));
    }
    Ok(id)
}

fn summarize(text: &str, kind: CrashKind) -> String {
    let line = text.lines().find_map(|l| l.strip_prefix("What happened: ")).unwrap_or("");
    let s: String = line.chars().take(160).collect();
    if s.is_empty() {
        match kind {
            CrashKind::Panic => "Rogue Studio stopped unexpectedly".into(),
            CrashKind::Unclean => "Rogue Studio didn't close normally".into(),
        }
    } else {
        s
    }
}

/// Reports, newest first.
pub fn list(dir: &Path) -> Vec<CrashSummary> {
    let mut out: Vec<CrashSummary> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            if !valid_id(&id) {
                return None;
            }
            let (ms, rest) = id.split_once('-')?;
            let at_ms: i64 = ms.parse().ok()?;
            let kind = if rest.starts_with("panic") { CrashKind::Panic } else { CrashKind::Unclean };
            let text = std::fs::read_to_string(e.path()).ok()?;
            Some(CrashSummary { summary: summarize(&text, kind), id, at_ms, kind })
        })
        .collect();
    out.sort_by(|a, b| b.at_ms.cmp(&a.at_ms).then(b.id.cmp(&a.id)));
    out
}

pub fn read(dir: &Path, id: &str) -> Option<String> {
    valid_id(id).then(|| std::fs::read_to_string(dir.join(id)).ok()).flatten()
}

pub fn delete(dir: &Path, id: &str) -> bool {
    valid_id(id) && std::fs::remove_file(dir.join(id)).is_ok()
}

pub fn delete_all(dir: &Path) {
    for r in list(dir) {
        let _ = std::fs::remove_file(dir.join(&r.id));
    }
}

/// The newest report the user hasn't been told about yet.
pub fn unseen(dir: &Path) -> Option<CrashSummary> {
    let seen: i64 = std::fs::read_to_string(dir.join(SEEN_FILE)).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
    list(dir).into_iter().find(|r| r.at_ms > seen)
}

pub fn mark_seen(dir: &Path, at_ms: i64) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join(SEEN_FILE), at_ms.to_string());
}

/// Starts a session: if the previous one didn't end cleanly, writes an
/// unclean-shutdown report (with `log_tail`) and returns its id. Then marks
/// this session as running.
pub fn begin_session(dir: &Path, log_tail: impl FnOnce() -> String, at_ms: i64, env: &Environment) -> Option<String> {
    let marker = dir.join(SESSION_MARKER);
    let mut id = None;
    if let Ok(prev) = std::fs::read_to_string(&marker) {
        let started = prev.trim().parse::<i64>().ok();
        let text = unclean_report(&log_tail(), started, at_ms, env);
        id = write(dir, CrashKind::Unclean, at_ms, &text).ok();
    }
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(&marker, at_ms.to_string());
    id
}

/// Ends the session cleanly (normal exit).
pub fn end_session(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(SESSION_MARKER));
}

/// The line the app logs first in every session.
pub const SESSION_START_LINE: &str = "Rogue Studio starting";

/// The last `n` lines of a log file (empty if there's none), starting no
/// earlier than the last session's first line, so a report only holds the
/// session it is about.
pub fn tail(path: &Path, n: usize) -> String {
    let Ok(text) = std::fs::read_to_string(path) else { return String::new() };
    let lines: Vec<&str> = text.lines().collect();
    let session = lines.iter().rposition(|l| l.contains(SESSION_START_LINE)).unwrap_or(0);
    lines[lines.len().saturating_sub(n).max(session)..].join("\n")
}

pub fn reports_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(REPORTS_DIR)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> Environment {
        Environment { version: "1.2.3".into(), os: "linux".into(), arch: "x86_64".into(), home: Some("/home/julie".into()) }
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rogue-crash-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn dates() {
        assert_eq!(chrono_like(0), "1970-01-01 00:00:00");
        assert_eq!(chrono_like(1_766_182_445_000), "2025-12-19 22:14:05");
        assert_eq!(chrono_like(951_782_400_000), "2000-02-29 00:00:00");
    }

    #[test]
    fn reports_are_scrubbed() {
        let r = panic_report(
            "connect to rtmp://live.twitch.tv/app/live_123456_abcdefSECRET failed",
            "/home/julie/code/src/live.rs:10:5",
            "main",
            "  at /home/julie/.cargo/registry/x.rs:1\n  Authorization: Bearer abc.def.ghi",
            0,
            &env(),
        );
        assert!(r.contains("Version: 1.2.3") && r.contains("System: linux x86_64"));
        assert!(!r.contains("julie"), "{r}");
        assert!(r.contains("~/code/src/live.rs:10:5"));
        assert!(!r.contains("live_123456_abcdefSECRET"), "{r}");
        assert!(!r.contains("abc.def.ghi"), "{r}");
    }

    #[test]
    fn write_list_read_delete() {
        let d = dir("wl");
        let a = write(&d, CrashKind::Panic, 1000, &panic_report("boom", "x.rs:1", "main", "", 1000, &env())).unwrap();
        let b = write(&d, CrashKind::Unclean, 2000, &unclean_report("last line", Some(500), 2000, &env())).unwrap();
        let l = list(&d);
        assert_eq!(l.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), [b.as_str(), a.as_str()]);
        assert_eq!(l[1].summary, "boom");
        assert!(l[0].summary.starts_with("Rogue Studio didn't close normally"));
        assert!(read(&d, &b).unwrap().contains("last line"));
        assert!(read(&d, "../../etc/passwd").is_none() && read(&d, "x/../../a.txt").is_none());
        assert!(!delete(&d, "../seen"));
        assert!(delete(&d, &a));
        delete_all(&d);
        assert!(list(&d).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn keeps_at_most_twenty() {
        let d = dir("max");
        for i in 0..25 {
            write(&d, CrashKind::Panic, 1000 + i, "What happened: x").unwrap();
        }
        let l = list(&d);
        assert_eq!(l.len(), MAX_REPORTS);
        assert_eq!(l.last().unwrap().at_ms, 1005, "oldest removed");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sessions_and_notices() {
        let d = dir("sess");
        assert_eq!(begin_session(&d, || "unused".into(), 1000, &env()), None, "first start");
        end_session(&d);
        assert_eq!(begin_session(&d, || "unused".into(), 2000, &env()), None, "clean exit before");
        // No end_session: the app died.
        let id = begin_session(&d, || "INFO streaming\nERROR /home/julie/x".into(), 3000, &env()).expect("unclean report");
        let text = read(&d, &id).unwrap();
        assert!(text.contains("INFO streaming") && text.contains("~/x") && !text.contains("julie"));
        assert_eq!(unseen(&d).map(|r| r.id), Some(id.clone()));
        mark_seen(&d, 3000);
        assert_eq!(unseen(&d), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn tails() {
        let d = dir("tail");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("log");
        std::fs::write(&p, (1..=10).map(|i| i.to_string()).collect::<Vec<_>>().join("\n")).unwrap();
        assert_eq!(tail(&p, 3), "8\n9\n10");
        assert_eq!(tail(&d.join("none"), 3), "");
        std::fs::write(&p, "old 1\nold 2\nx Rogue Studio starting\nnew 1\nnew 2").unwrap();
        assert_eq!(tail(&p, 10), "x Rogue Studio starting\nnew 1\nnew 2");
        assert_eq!(tail(&p, 2), "new 1\nnew 2");
        let _ = std::fs::remove_dir_all(&d);
    }
}
