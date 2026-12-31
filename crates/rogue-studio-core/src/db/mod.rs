//! SQLite persistence with versioned, checksummed migrations.
//!
//! Migrations are embedded at compile time and applied in order inside a
//! single transaction each. Every applied migration records a checksum; if a
//! shipped migration is ever edited after release, startup fails loudly
//! instead of silently diverging schemas. A database written by a newer build
//! is refused rather than downgraded.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use crate::{CoreError, CoreResult, now_millis};

pub struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
}

/// All migrations, in order. Append only: never edit or reorder a shipped entry.
pub const MIGRATIONS: &[Migration] = &[
    Migration { version: 1, name: "initial", sql: include_str!("migrations/0001_initial.sql") },
    Migration { version: 2, name: "scenes", sql: include_str!("migrations/0002_scenes.sql") },
    Migration { version: 3, name: "scene_folders", sql: include_str!("migrations/0003_scene_folders.sql") },
    Migration { version: 4, name: "item_audio", sql: include_str!("migrations/0004_item_audio.sql") },
    Migration { version: 5, name: "filters_recordings", sql: include_str!("migrations/0005_filters_recordings.sql") },
    Migration { version: 6, name: "destinations", sql: include_str!("migrations/0006_destinations.sql") },
    Migration { version: 7, name: "stream_sessions", sql: include_str!("migrations/0007_stream_sessions.sql") },
    Migration { version: 8, name: "bot", sql: include_str!("migrations/0008_bot.sql") },
    Migration { version: 9, name: "overlays", sql: include_str!("migrations/0009_overlays.sql") },
    Migration { version: 10, name: "automation", sql: include_str!("migrations/0010_automation.sql") },
    Migration { version: 11, name: "plugins", sql: include_str!("migrations/0011_plugins.sql") },
    Migration { version: 12, name: "automation_runs", sql: include_str!("migrations/0012_automation_runs.sql") },
    Migration { version: 13, name: "command_cooldown_scope", sql: include_str!("migrations/0013_command_cooldown_scope.sql") },
    Migration { version: 14, name: "integrations", sql: include_str!("migrations/0014_integrations.sql") },
    Migration { version: 15, name: "layer_folders", sql: include_str!("migrations/0015_layer_folders.sql") },
    Migration { version: 16, name: "mixer_channels", sql: include_str!("migrations/0016_mixer_channels.sql") },
];

pub fn latest_version() -> i64 {
    MIGRATIONS.last().map(|m| m.version).unwrap_or(0)
}

/// FNV-1a 64-bit. Not cryptographic; only detects accidental edits.
fn checksum(sql: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in sql.replace("\r\n", "\n").bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub struct Database {
    conn: Connection,
}

impl Database {
    /// Opens (creating if needed) the database file and migrates it.
    pub fn open(path: &Path) -> CoreResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::configure(&conn, true)?;
        let mut db = Database { conn };
        db.migrate()?;
        Ok(db)
    }

    /// In-memory database, used by tests.
    pub fn open_in_memory() -> CoreResult<Self> {
        let conn = Connection::open_in_memory()?;
        Self::configure(&conn, false)?;
        let mut db = Database { conn };
        db.migrate()?;
        Ok(db)
    }

    fn configure(conn: &Connection, on_disk: bool) -> CoreResult<()> {
        if on_disk {
            // WAL keeps the UI responsive while writes happen; NORMAL sync is
            // durable across application crashes (not power loss mid-commit),
            // which is the right trade-off for configuration data.
            conn.pragma_update(None, "journal_mode", "WAL")?;
            conn.pragma_update(None, "synchronous", "NORMAL")?;
        }
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        Ok(())
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    /// Counts every row changed since the database was opened. While it
    /// stays the same, whatever was read before is still current.
    pub fn changes(&self) -> CoreResult<i64> {
        Ok(self.conn.query_row("SELECT total_changes()", [], |r| r.get(0))?)
    }

    pub fn schema_version(&self) -> CoreResult<i64> {
        let v: Option<i64> = self
            .conn
            .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| r.get(0))
            .optional()?
            .flatten();
        Ok(v.unwrap_or(0))
    }

    fn migrate(&mut self) -> CoreResult<()> {
        apply_migrations(&mut self.conn, MIGRATIONS)
    }
}

/// Applies `migrations` to `conn`. Public within the crate so tests can feed
/// synthetic migration lists.
pub(crate) fn apply_migrations(conn: &mut Connection, migrations: &[Migration]) -> CoreResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version    INTEGER PRIMARY KEY NOT NULL,
            name       TEXT    NOT NULL,
            checksum   TEXT    NOT NULL,
            applied_at INTEGER NOT NULL
        );",
    )?;

    let supported = migrations.last().map(|m| m.version).unwrap_or(0);
    let current: i64 = conn
        .query_row("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", [], |r| r.get(0))?;
    if current > supported {
        return Err(CoreError::SchemaTooNew { found: current, supported });
    }

    for m in migrations {
        let applied: Option<String> = conn
            .query_row(
                "SELECT checksum FROM schema_migrations WHERE version = ?1",
                [m.version],
                |r| r.get(0),
            )
            .optional()?;
        let sum = checksum(m.sql);
        match applied {
            Some(existing) if existing == sum => continue,
            Some(_) => return Err(CoreError::MigrationChecksumMismatch { version: m.version }),
            None => {
                let tx = conn.transaction()?;
                tx.execute_batch(m.sql)?;
                tx.execute(
                    "INSERT INTO schema_migrations (version, name, checksum, applied_at) VALUES (?1, ?2, ?3, ?4)",
                    params![m.version, m.name, sum, now_millis()],
                )?;
                tx.commit()?;
                tracing::info!(version = m.version, name = m.name, "applied migration");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_database_reaches_latest_version() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.schema_version().unwrap(), latest_version());
    }

    #[test]
    fn migrations_are_idempotent() {
        let mut db = Database::open_in_memory().unwrap();
        db.migrate().unwrap();
        db.migrate().unwrap();
        let count: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, MIGRATIONS.len() as i64);
    }

    #[test]
    fn refuses_database_from_newer_build() {
        let mut db = Database::open_in_memory().unwrap();
        db.conn()
            .execute(
                "INSERT INTO schema_migrations VALUES (999, 'future', 'x', 0)",
                [],
            )
            .unwrap();
        let err = apply_migrations(db.conn_mut(), MIGRATIONS).unwrap_err();
        assert!(matches!(err, CoreError::SchemaTooNew { found: 999, .. }));
    }

    #[test]
    fn detects_edited_migration() {
        let mut conn = Connection::open_in_memory().unwrap();
        let original = [Migration { version: 1, name: "a", sql: "CREATE TABLE t (x INTEGER);" }];
        apply_migrations(&mut conn, &original).unwrap();
        let edited = [Migration { version: 1, name: "a", sql: "CREATE TABLE t (y TEXT);" }];
        let err = apply_migrations(&mut conn, &edited).unwrap_err();
        assert!(matches!(err, CoreError::MigrationChecksumMismatch { version: 1 }));
    }

    #[test]
    fn failed_migration_rolls_back() {
        let mut conn = Connection::open_in_memory().unwrap();
        let bad = [Migration {
            version: 1,
            name: "bad",
            sql: "CREATE TABLE ok (x INTEGER); THIS IS NOT SQL;",
        }];
        assert!(apply_migrations(&mut conn, &bad).is_err());
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='ok'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(exists, 0, "partial migration must not persist");
    }

    #[test]
    fn checksum_ignores_line_ending_style() {
        assert_eq!(checksum("a\nb"), checksum("a\r\nb"));
        assert_ne!(checksum("a"), checksum("b"));
    }
}
