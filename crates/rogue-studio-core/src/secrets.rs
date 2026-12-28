//! Secret storage boundary.
//!
//! Stream keys and OAuth tokens never touch SQLite or log files. The database
//! stores only a [`SecretKey`] reference; the value lives in the operating
//! system's credential store:
//! - macOS: Keychain (Security.framework)
//! - Windows: Credential Manager
//! - Linux (developer builds only): kernel keyutils
//!
//! [`SecretString`] has no `Display`, no `Serialize`, and a redacting `Debug`,
//! so a secret cannot be accidentally formatted into a log line or sent to the
//! frontend.

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use serde::Serialize;

use crate::{CoreError, CoreResult};

/// Keychain service name. Changing it orphans every stored credential.
pub const SERVICE: &str = "app.roguestudio.desktop";

/// Identifies one secret, e.g. `destination/<uuid>/stream-key`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SecretKey(String);

impl SecretKey {
    pub fn new(key: impl Into<String>) -> CoreResult<Self> {
        let key = key.into();
        let ok = !key.is_empty()
            && key.len() <= 200
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'));
        if !ok {
            return Err(CoreError::validation("Invalid secret identifier."));
        }
        Ok(SecretKey(key))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub struct SecretString(String);

impl SecretString {
    pub fn new(value: impl Into<String>) -> Self {
        SecretString(value.into())
    }

    /// Deliberately verbose name so every use is easy to audit.
    pub fn expose_secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretString([redacted])")
    }
}

impl Drop for SecretString {
    fn drop(&mut self) {
        // Best-effort wipe of the heap buffer before it is freed.
        // SAFETY: writing zero bytes keeps the String valid UTF-8.
        unsafe {
            for b in self.0.as_bytes_mut() {
                std::ptr::write_volatile(b, 0);
            }
        }
    }
}

pub trait SecretStore: Send + Sync {
    /// Short human-readable backend name for diagnostics.
    fn backend(&self) -> &'static str;
    fn set(&self, key: &SecretKey, value: &SecretString) -> CoreResult<()>;
    fn get(&self, key: &SecretKey) -> CoreResult<Option<SecretString>>;
    /// Deleting a missing secret is not an error.
    fn delete(&self, key: &SecretKey) -> CoreResult<()>;
}

/// OS-native credential store.
pub struct KeyringStore;

impl KeyringStore {
    fn entry(key: &SecretKey) -> CoreResult<keyring::Entry> {
        keyring::Entry::new(SERVICE, key.as_str()).map_err(map_keyring)
    }
}

fn map_keyring(e: keyring::Error) -> CoreError {
    // keyring errors never include the secret value, only platform detail.
    CoreError::SecretStore(e.to_string())
}

impl SecretStore for KeyringStore {
    fn backend(&self) -> &'static str {
        if cfg!(target_os = "macos") {
            "macOS Keychain"
        } else if cfg!(target_os = "windows") {
            "Windows Credential Manager"
        } else {
            "Secret Service (GNOME Keyring / KWallet)"
        }
    }

    fn set(&self, key: &SecretKey, value: &SecretString) -> CoreResult<()> {
        Self::entry(key)?.set_password(value.expose_secret()).map_err(map_keyring)
    }

    fn get(&self, key: &SecretKey) -> CoreResult<Option<SecretString>> {
        match Self::entry(key)?.get_password() {
            Ok(v) => Ok(Some(SecretString::new(v))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(map_keyring(e)),
        }
    }

    fn delete(&self, key: &SecretKey) -> CoreResult<()> {
        match Self::entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(map_keyring(e)),
        }
    }
}

/// In-process store for tests. Never used in release builds.
#[derive(Default)]
pub struct MemoryStore {
    inner: Mutex<HashMap<SecretKey, String>>,
}

impl SecretStore for MemoryStore {
    fn backend(&self) -> &'static str {
        "in-memory (tests)"
    }

    fn set(&self, key: &SecretKey, value: &SecretString) -> CoreResult<()> {
        self.inner.lock().unwrap().insert(key.clone(), value.expose_secret().to_string());
        Ok(())
    }

    fn get(&self, key: &SecretKey) -> CoreResult<Option<SecretString>> {
        Ok(self.inner.lock().unwrap().get(key).map(|v| SecretString::new(v.clone())))
    }

    fn delete(&self, key: &SecretKey) -> CoreResult<()> {
        self.inner.lock().unwrap().remove(key);
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SelfTestReport {
    pub ok: bool,
    pub backend: String,
    pub detail: String,
}

/// Writes, reads back and deletes a random throwaway value. Proves the OS
/// store is reachable before the user enters a real stream key.
pub fn self_test(store: &dyn SecretStore) -> SelfTestReport {
    let backend = store.backend().to_string();
    let fail = |stage: &str, e: CoreError| SelfTestReport {
        ok: false,
        backend: backend.clone(),
        detail: format!("Failed while {stage}: {e}"),
    };
    let key = match SecretKey::new(format!("selftest/{}", uuid::Uuid::new_v4())) {
        Ok(k) => k,
        Err(e) => return fail("preparing", e),
    };
    let probe = uuid::Uuid::new_v4().to_string();
    if let Err(e) = store.set(&key, &SecretString::new(probe.clone())) {
        return fail("writing a test credential", e);
    }
    let read = store.get(&key);
    let cleanup = store.delete(&key);
    match read {
        Ok(Some(v)) if v.expose_secret() == probe => {}
        Ok(Some(_)) => {
            return SelfTestReport {
                ok: false,
                backend,
                detail: "The credential store returned a different value than was written.".into(),
            };
        }
        Ok(None) => {
            return SelfTestReport {
                ok: false,
                backend,
                detail: "The credential store accepted a value but could not return it.".into(),
            };
        }
        Err(e) => return fail("reading the test credential back", e),
    }
    if let Err(e) = cleanup {
        return fail("removing the test credential", e);
    }
    SelfTestReport {
        ok: true,
        backend,
        detail: "Credentials can be stored, read and removed securely.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_is_redacted() {
        let s = SecretString::new("live_123456_supersecret");
        let shown = format!("{s:?}");
        assert!(!shown.contains("supersecret"));
        assert!(shown.contains("redacted"));
    }

    #[test]
    fn secret_key_rejects_odd_characters() {
        assert!(SecretKey::new("destination/abc/stream-key").is_ok());
        assert!(SecretKey::new("").is_err());
        assert!(SecretKey::new("has space").is_err());
        assert!(SecretKey::new("semi;colon").is_err());
    }

    #[test]
    fn memory_store_round_trip() {
        let store = MemoryStore::default();
        let key = SecretKey::new("a/b").unwrap();
        assert!(store.get(&key).unwrap().is_none());
        store.set(&key, &SecretString::new("v")).unwrap();
        assert_eq!(store.get(&key).unwrap().unwrap().expose_secret(), "v");
        store.delete(&key).unwrap();
        store.delete(&key).unwrap(); // idempotent
        assert!(store.get(&key).unwrap().is_none());
    }

    #[test]
    fn self_test_passes_on_working_store() {
        let r = self_test(&MemoryStore::default());
        assert!(r.ok, "{}", r.detail);
    }

    struct BrokenStore;
    impl SecretStore for BrokenStore {
        fn backend(&self) -> &'static str {
            "broken"
        }
        fn set(&self, _: &SecretKey, _: &SecretString) -> CoreResult<()> {
            Err(CoreError::SecretStore("locked".into()))
        }
        fn get(&self, _: &SecretKey) -> CoreResult<Option<SecretString>> {
            Ok(None)
        }
        fn delete(&self, _: &SecretKey) -> CoreResult<()> {
            Ok(())
        }
    }

    #[test]
    fn self_test_reports_failures_honestly() {
        let r = self_test(&BrokenStore);
        assert!(!r.ok);
        assert!(r.detail.contains("writing"));
    }
}
