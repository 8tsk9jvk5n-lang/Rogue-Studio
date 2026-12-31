//! Recording and replay history, file naming, and disk-space checks.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::settings::RecordingContainer;
use crate::{CoreError, CoreResult, now_millis};

/// Refuse to start recording below this much free space.
pub const MIN_FREE_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecordingEntry {
    pub id: String,
    pub kind: String,
    pub path: String,
    pub container: String,
    pub width: u32,
    pub height: u32,
    pub fps: String,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    /// Size recorded when it finished, or the current size while running.
    pub bytes: Option<u64>,
    pub error: Option<String>,
    /// Whether the file is still on disk.
    pub file_exists: bool,
}

pub fn extension(c: RecordingContainer) -> &'static str {
    match c {
        RecordingContainer::Mkv => "mkv",
        RecordingContainer::FragmentedMp4 | RecordingContainer::Mp4 => "mp4",
        RecordingContainer::Mov => "mov",
    }
}

fn container_name(c: RecordingContainer) -> &'static str {
    match c {
        RecordingContainer::Mkv => "mkv",
        RecordingContainer::FragmentedMp4 => "fragmentedMp4",
        RecordingContainer::Mp4 => "mp4",
        RecordingContainer::Mov => "mov",
    }
}

/// Expands a file-name pattern (%Y %m %d %H %M %S and other strftime codes)
/// with the local time. An invalid pattern falls back to the default.
pub fn file_stem(pattern: &str, now: chrono::DateTime<chrono::Local>) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    if write!(out, "{}", now.format(pattern)).is_err() || out.trim().is_empty() {
        out.clear();
        let _ = write!(out, "{}", now.format("Rogue Studio %Y-%m-%d %H-%M-%S"));
    }
    out.chars().map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { '-' } else { c }).collect()
}

/// `dir/stem.ext`, or `dir/stem (2).ext`… if that exists.
pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..).map(|n| dir.join(format!("{stem} ({n}).{ext}"))).find(|p| !p.exists()).unwrap()
}

/// Free bytes on the drive holding `path` (or its nearest existing parent).
pub fn free_space(path: &Path) -> Option<u64> {
    let mut probe = path.to_path_buf();
    while !probe.exists() {
        probe = probe.parent()?.to_path_buf();
    }
    let probe = plain_path(probe.canonicalize().ok()?);
    let disks = sysinfo::Disks::new_with_refreshed_list().ok()?;
    disks
        .iter()
        .filter(|d| probe.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space())
}

/// Windows' canonical paths start with `\\?\` (`\\?\C:\Users\…`,
/// `\\?\UNC\server\share\…`), which never match a drive's mount point
/// (`C:\`). Gives the ordinary form; other systems are unchanged.
fn plain_path(p: std::path::PathBuf) -> std::path::PathBuf {
    let plain = {
        let s = p.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            Some(format!(r"\\{rest}"))
        } else {
            s.strip_prefix(r"\\?\").filter(|rest| rest.as_bytes().get(1) == Some(&b':')).map(str::to_owned)
        }
    };
    plain.map(std::path::PathBuf::from).unwrap_or(p)
}

/// Checks the recording folder before starting. Err when recording cannot
/// work; Ok(Some(warning)) when space is low but usable.
pub fn check_destination(dir: &Path, warn_below_gb: u32) -> CoreResult<Option<String>> {
    std::fs::create_dir_all(dir).map_err(|e| CoreError::validation(format!("The recording folder {} cannot be used: {e}", dir.display())))?;
    let probe = dir.join(".rogue-studio-write-test");
    std::fs::write(&probe, b"").map_err(|_| CoreError::validation(format!("Rogue Studio cannot write to {}.", dir.display())))?;
    let _ = std::fs::remove_file(&probe);
    match free_space(dir) {
        Some(free) if free < MIN_FREE_BYTES => Err(CoreError::validation(format!(
            "Only {:.1} GB is free on the recording drive. Free some space or choose another folder.",
            free as f64 / 1e9
        ))),
        Some(free) if free < warn_below_gb as u64 * 1_000_000_000 => Ok(Some(format!("Low disk space: {:.1} GB free on the recording drive.", free as f64 / 1e9))),
        _ => Ok(None),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn start(conn: &Connection, kind: &str, path: &Path, container: RecordingContainer, width: u32, height: u32, fps: &str) -> CoreResult<String> {
    let id = uuid::Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO recordings (id, kind, path, container, width, height, fps, started_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![id, kind, path.to_string_lossy(), container_name(container), width, height, fps, now_millis()],
    )?;
    Ok(id)
}

/// A saved replay: `length_ms` long, and complete at once.
pub fn add_replay(conn: &Connection, path: &Path, width: u32, height: u32, fps: &str, length_ms: i64) -> CoreResult<()> {
    let id = start(conn, "replay", path, RecordingContainer::Mkv, width, height, fps)?;
    conn.execute("UPDATE recordings SET started_at = started_at - ?1 WHERE id = ?2", params![length_ms.max(0), id])?;
    finish(conn, &id, None)
}

/// Where a recording in the history is.
pub fn path_of(conn: &Connection, id: &str) -> CoreResult<std::path::PathBuf> {
    let path: Option<String> = conn.query_row("SELECT path FROM recordings WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    path.map(Into::into).ok_or_else(|| CoreError::NotFound("Recording".into()))
}

/// Marks a recording finished, storing its final size.
pub fn finish(conn: &Connection, id: &str, error: Option<&str>) -> CoreResult<()> {
    let path: Option<String> = conn.query_row("SELECT path FROM recordings WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    let Some(path) = path else { return Err(CoreError::NotFound("Recording".into())) };
    let bytes = std::fs::metadata(&path).map(|m| m.len() as i64).ok();
    conn.execute(
        "UPDATE recordings SET ended_at = COALESCE(ended_at, ?1), bytes = ?2, error = COALESCE(?3, error) WHERE id = ?4",
        params![now_millis(), bytes, error, id],
    )?;
    Ok(())
}

/// Recordings left unfinished by a crash are closed at startup.
pub fn close_interrupted(conn: &Connection) -> CoreResult<usize> {
    let ids: Vec<String> = {
        let mut st = conn.prepare("SELECT id FROM recordings WHERE ended_at IS NULL")?;
        st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?
    };
    for id in &ids {
        finish(conn, id, Some("Rogue Studio closed while this was recording."))?;
    }
    Ok(ids.len())
}

pub fn list(conn: &Connection, limit: u32) -> CoreResult<Vec<RecordingEntry>> {
    let mut st = conn.prepare(
        "SELECT id, kind, path, container, width, height, fps, started_at, ended_at, bytes, error FROM recordings ORDER BY started_at DESC LIMIT ?1",
    )?;
    let rows = st.query_map([limit], |r| {
        Ok(RecordingEntry {
            id: r.get(0)?,
            kind: r.get(1)?,
            path: r.get(2)?,
            container: r.get(3)?,
            width: r.get(4)?,
            height: r.get(5)?,
            fps: r.get(6)?,
            started_at: r.get(7)?,
            ended_at: r.get(8)?,
            bytes: r.get::<_, Option<i64>>(9)?.map(|b| b as u64),
            error: r.get(10)?,
            file_exists: false,
        })
    })?;
    let mut out: Vec<RecordingEntry> = rows.collect::<Result<_, _>>()?;
    for e in &mut out {
        let meta = std::fs::metadata(&e.path).ok();
        e.file_exists = meta.is_some();
        if e.ended_at.is_none() {
            e.bytes = meta.map(|m| m.len());
        }
    }
    Ok(out)
}

/// Removes an entry from the history. The file itself is left alone.
pub fn remove(conn: &Connection, id: &str) -> CoreResult<()> {
    if conn.execute("DELETE FROM recordings WHERE id = ?1", [id])? == 0 {
        return Err(CoreError::NotFound("Recording".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use chrono::TimeZone;

    #[test]
    fn file_names_expand_and_stay_legal() {
        let t = chrono::Local.with_ymd_and_hms(2026, 12, 19, 21, 5, 9).unwrap();
        assert_eq!(file_stem("Stream %Y-%m-%d %H-%M-%S", t), "Stream 2026-12-19 21-05-09");
        assert_eq!(file_stem("%H:%M", t), "21-05", "colons replaced");
        assert!(file_stem("bad %Q", t).starts_with("Rogue Studio 2026"), "invalid pattern falls back");
    }

    #[test]
    fn a_replay_has_its_real_length_and_can_be_found() {
        let db = Database::open_in_memory().unwrap();
        add_replay(db.conn(), Path::new("/v/r.mkv"), 1920, 1080, "60", 12_000).unwrap();
        let r = list(db.conn(), 10).unwrap().remove(0);
        let length = r.ended_at.unwrap() - r.started_at;
        assert!((12_000..12_500).contains(&length), "{length}");
        assert_eq!(path_of(db.conn(), &r.id).unwrap(), Path::new("/v/r.mkv"));
        assert_eq!(path_of(db.conn(), "nope").unwrap_err().code(), "not_found");
    }

    #[test]
    fn unique_paths_never_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let a = unique_path(dir.path(), "take", "mkv");
        std::fs::write(&a, b"x").unwrap();
        let b = unique_path(dir.path(), "take", "mkv");
        assert_ne!(a, b);
        assert!(b.to_string_lossy().ends_with("take (2).mkv"));
    }

    #[test]
    fn windows_verbatim_paths_become_plain() {
        use std::path::PathBuf;
        assert_eq!(plain_path(PathBuf::from(r"\\?\C:\Users\ana\Videos")), PathBuf::from(r"C:\Users\ana\Videos"));
        assert_eq!(plain_path(PathBuf::from(r"\\?\UNC\nas\share\rec")), PathBuf::from(r"\\nas\share\rec"));
        assert_eq!(plain_path(PathBuf::from("/home/ana/Videos")), PathBuf::from("/home/ana/Videos"));
        // Other verbatim forms (no drive letter) are left alone.
        assert_eq!(plain_path(PathBuf::from(r"\\?\Volume{1}\x")), PathBuf::from(r"\\?\Volume{1}\x"));
    }

    #[test]
    fn destination_checks() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("new").join("folder");
        assert!(check_destination(&nested, 0).unwrap().is_none());
        assert!(nested.is_dir(), "folder created");
        assert!(free_space(&nested).unwrap() > 0);
        // An absurd warning threshold triggers the warning, not a refusal.
        assert!(check_destination(&nested, 9_999).unwrap().unwrap().contains("Low disk space"));
    }

    #[test]
    fn history_lifecycle() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        let path = dir.path().join("a.mkv");
        let id = start(db.conn(), "recording", &path, RecordingContainer::Mkv, 1920, 1080, "30").unwrap();
        std::fs::write(&path, vec![0u8; 1234]).unwrap();
        let running = list(db.conn(), 10).unwrap();
        assert_eq!((running[0].ended_at, running[0].bytes, running[0].file_exists), (None, Some(1234), true));
        finish(db.conn(), &id, None).unwrap();
        let done = &list(db.conn(), 10).unwrap()[0];
        assert!(done.ended_at.is_some());
        assert_eq!(done.bytes, Some(1234));

        let id2 = start(db.conn(), "recording", &dir.path().join("b.mkv"), RecordingContainer::Mkv, 1280, 720, "60").unwrap();
        assert_eq!(close_interrupted(db.conn()).unwrap(), 1);
        let e = list(db.conn(), 10).unwrap().into_iter().find(|e| e.id == id2).unwrap();
        assert!(e.error.unwrap().contains("closed while"));
        assert!(!e.file_exists);
        remove(db.conn(), &id2).unwrap();
        assert_eq!(list(db.conn(), 10).unwrap().len(), 1);
    }
}
