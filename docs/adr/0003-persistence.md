# ADR-0003: Local persistence

- Status: Accepted
- Date: 2026-12-19

## Decision

- SQLite via `rusqlite` with the `bundled` feature, so every platform uses the
  same SQLite version and no system library is needed.
- A built-in migrator (about 60 lines) instead of a migration crate: embedded
  SQL files, ordered, transactional, checksummed, refusing newer schemas.
- Settings stored as validated JSON documents (`app_settings` single row;
  `profiles.settings` per profile). New fields get serde defaults, so most
  setting additions need no migration.
- Synchronous access behind a `Mutex<Database>` inside async Tauri commands.
  Configuration writes are small and infrequent; a connection pool is not
  justified yet.

## Rejected alternatives

- **JSON files on disk**: no atomic multi-record updates (profile delete plus
  active-profile reassignment), and harder to grow into scenes, bot data and
  history.
- **sqlx**: async and compile-time-checked queries are attractive, but it pulls
  in a runtime and build-time database setup for little gain at this scale.
- **tauri-plugin-sql / tauri-plugin-store**: these put persistence logic in the
  frontend, which conflicts with keeping validation and invariants in Rust.

## Consequences

- Scenes (Milestone 2), destinations (4) and bot data (5) add tables through
  new migrations.
- High-volume data (chat logs, analytics samples) may later need separate files
  or retention policies so the configuration database stays small.
