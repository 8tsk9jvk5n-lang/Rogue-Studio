//! File logging with secret scrubbing.
//!
//! Every formatted log line passes through `rogue_studio_core::redact::sanitize`
//! before reaching disk, so an SDK error message that echoes an RTMP URL or a
//! bearer token cannot leak it. One previous log file is kept (`.old`).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rogue_studio_core::redact::sanitize;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;

const MAX_LOG_BYTES: u64 = 10 * 1024 * 1024;
pub const LOG_FILE: &str = "rogue-studio.log";

#[derive(Clone)]
struct SanitizingFile(Arc<Mutex<File>>);

struct Guard<'a>(std::sync::MutexGuard<'a, File>);

impl Write for Guard<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let clean = sanitize(&String::from_utf8_lossy(buf));
        self.0.write_all(clean.as_bytes())?;
        // Report the original length so the formatter does not retry.
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl<'a> MakeWriter<'a> for SanitizingFile {
    type Writer = Guard<'a>;
    fn make_writer(&'a self) -> Self::Writer {
        Guard(self.0.lock().unwrap_or_else(|p| p.into_inner()))
    }
}

fn rotate(path: &Path) {
    if fs::metadata(path).map(|m| m.len() > MAX_LOG_BYTES).unwrap_or(false) {
        let _ = fs::rename(path, path.with_extension("log.old"));
    }
}

/// Initialises global logging. Falls back to stderr if the log directory is
/// unwritable; logging problems must never stop the app from starting.
pub fn init(log_dir: &Path) -> Option<PathBuf> {
    let filter = EnvFilter::try_from_env("ROGUE_STUDIO_LOG")
        .unwrap_or_else(|_| EnvFilter::new("info,tao=warn,wry=warn"));
    let path = log_dir.join(LOG_FILE);
    let file = fs::create_dir_all(log_dir).and_then(|_| {
        rotate(&path);
        OpenOptions::new().create(true).append(true).open(&path)
    });
    match file {
        Ok(f) => {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(filter)
                .with_ansi(false)
                .with_writer(SanitizingFile(Arc::new(Mutex::new(f))))
                .try_init();
            Some(path)
        }
        Err(e) => {
            let _ = tracing_subscriber::fmt().with_env_filter(filter).with_writer(io::stderr).try_init();
            tracing::warn!(error = %e, "could not open log file; logging to stderr");
            None
        }
    }
}
