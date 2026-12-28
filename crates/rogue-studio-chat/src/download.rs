//! Verified file downloads (voice models): streamed to disk, size and
//! SHA-256 checked, cancellable. The file only appears at `dest` when it
//! matches.

use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Downloads `url` to `dest`. `progress(received, total)` is called as data
/// arrives. Fails (and leaves nothing at `dest`) on a size or checksum
/// mismatch, an HTTP error or cancellation.
pub async fn download_verified(url: &str, sha256_hex: &str, expected_size: u64, dest: &Path, progress: &(dyn Fn(u64, u64) + Send + Sync), cancel: &AtomicBool) -> Result<(), String> {
    crate::ensure_crypto();
    let client = reqwest::Client::builder()
        .user_agent(concat!("RogueStudio/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let mut res = client.get(url).send().await.map_err(|e| format!("Download failed: {}", e.without_url()))?;
    if !res.status().is_success() {
        return Err(format!("Download failed: the server answered {}.", res.status()));
    }
    let total = res.content_length().unwrap_or(expected_size);
    if expected_size > 0 && total != expected_size {
        return Err(format!("The download is {total} bytes, expected {expected_size}; it was not used."));
    }
    let part = dest.with_extension("part");
    let mut file = std::fs::File::create(&part).map_err(|e| format!("Could not write {}: {e}", part.display()))?;
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    let mut received = 0u64;
    let result: Result<(), String> = async {
        while let Some(chunk) = res.chunk().await.map_err(|e| format!("Download interrupted: {}", e.without_url()))? {
            if cancel.load(Ordering::Relaxed) {
                return Err("Download cancelled.".into());
            }
            received += chunk.len() as u64;
            if expected_size > 0 && received > expected_size {
                return Err("The download is larger than expected; it was not used.".into());
            }
            hash.update(&chunk);
            file.write_all(&chunk).map_err(|e| format!("Could not write the download: {e}"))?;
            progress(received, total);
        }
        file.flush().map_err(|e| e.to_string())?;
        let got: String = hash.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
        if !got.eq_ignore_ascii_case(sha256_hex) {
            return Err("The download's checksum doesn't match; it was not used.".into());
        }
        Ok(())
    }
    .await;
    drop(file);
    match result {
        Ok(()) => std::fs::rename(&part, dest).map_err(|e| format!("Could not save the download: {e}")),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}
