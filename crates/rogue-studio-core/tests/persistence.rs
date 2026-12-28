//! Integration tests against a real on-disk database, simulating restarts.

use rogue_studio_core::db::Database;
use rogue_studio_core::profiles;
use rogue_studio_core::secrets::{self, KeyringStore};
use rogue_studio_core::settings::{self, AppSettingsPatch, Fps, ProfileTemplate, UiMode};

#[test]
fn configuration_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested").join("rogue-studio.db");

    let created_id;
    {
        let mut db = Database::open(&path).unwrap();
        profiles::ensure_initialized(db.conn_mut()).unwrap();
        let p = profiles::create(db.conn(), "Gaming", ProfileTemplate::Gaming).unwrap();
        let mut s = p.settings.clone();
        s.video.fps = Fps::F59_94;
        profiles::update_settings(db.conn(), &p.id, &s).unwrap();
        profiles::set_active(db.conn(), &p.id).unwrap();
        settings::update_app_settings(
            db.conn(),
            AppSettingsPatch {
                ui_mode: Some(UiMode::Professional),
                onboarding_completed: Some(true),
                last_section: Some("studio".into()),
                ..Default::default()
            },
        )
        .unwrap();
        created_id = p.id;
    } // connection dropped = app closed

    let mut db = Database::open(&path).unwrap();
    let app = profiles::ensure_initialized(db.conn_mut()).unwrap();
    assert_eq!(app.ui_mode, UiMode::Professional);
    assert!(app.onboarding_completed);
    assert_eq!(app.last_section, "studio");
    assert_eq!(app.active_profile_id.as_deref(), Some(created_id.as_str()));

    let active = profiles::active(db.conn()).unwrap();
    assert_eq!(active.name, "Gaming");
    assert_eq!(active.settings.video.fps, Fps::F59_94);
    assert_eq!(profiles::list(db.conn()).unwrap().len(), 2);
}

#[test]
fn database_file_never_contains_secret_values() {
    // Secrets go to the store; the DB only ever sees settings documents.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rogue-studio.db");
    let store = secrets::MemoryStore::default();
    {
        let mut db = Database::open(&path).unwrap();
        profiles::ensure_initialized(db.conn_mut()).unwrap();
        let key = secrets::SecretKey::new("destination/test/stream-key").unwrap();
        use secrets::SecretStore;
        store.set(&key, &secrets::SecretString::new("live_CANARY_VALUE")).unwrap();
        db.conn().execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
    }
    let bytes = std::fs::read(&path).unwrap();
    let needle = b"CANARY_VALUE";
    assert!(!bytes.windows(needle.len()).any(|w| w == needle));
}

/// Exercises the real OS credential store. Ignored by default because CI
/// containers and headless sessions often have no keychain; run with
/// `cargo test -- --ignored` on a developer machine.
#[test]
#[ignore]
fn os_keyring_self_test() {
    let report = secrets::self_test(&KeyringStore);
    assert!(report.ok, "{} — {}", report.backend, report.detail);
}
