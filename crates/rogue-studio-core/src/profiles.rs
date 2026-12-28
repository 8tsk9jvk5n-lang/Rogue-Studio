//! Profiles: named sets of output configuration (video canvas, recording,
//! audio). Exactly one profile is active at a time. At least one profile
//! always exists; [`ensure_initialized`] guarantees this on startup.

use rusqlite::{Connection, ErrorCode, OptionalExtension, Row, params};
use serde::Serialize;

use crate::settings::{
    self, AppSettings, ProfileSettings, ProfileTemplate, load_app_settings, save_app_settings,
};
use crate::{CoreError, CoreResult, now_millis};

pub const MAX_NAME_LEN: usize = 64;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub settings: ProfileSettings,
    pub created_at: i64,
    pub updated_at: i64,
}

fn row_to_profile(row: &Row<'_>) -> rusqlite::Result<(String, String, String, i64, i64)> {
    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
}

fn hydrate(raw: (String, String, String, i64, i64)) -> CoreResult<Profile> {
    let (id, name, json, created_at, updated_at) = raw;
    let settings = match serde_json::from_str::<ProfileSettings>(&json) {
        Ok(s) => s,
        Err(e) => {
            // Keep the profile usable; the user sees defaults and can re-save.
            tracing::warn!(profile = %id, error = %e, "profile settings unreadable; using defaults");
            ProfileSettings::default()
        }
    };
    Ok(Profile { id, name, settings, created_at, updated_at })
}

/// Trims and validates a profile name.
pub fn normalize_name(name: &str) -> CoreResult<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(CoreError::validation("Profile name cannot be empty."));
    }
    if trimmed.chars().count() > MAX_NAME_LEN {
        return Err(CoreError::validation(format!(
            "Profile name must be {MAX_NAME_LEN} characters or fewer."
        )));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(CoreError::validation("Profile name cannot contain control characters."));
    }
    Ok(trimmed.to_string())
}

fn map_unique(e: rusqlite::Error, name: &str) -> CoreError {
    if let rusqlite::Error::SqliteFailure(f, _) = &e
        && f.code == ErrorCode::ConstraintViolation
    {
        return CoreError::Conflict(format!("A profile named \"{name}\" already exists."));
    }
    CoreError::Database(e)
}

pub fn list(conn: &Connection) -> CoreResult<Vec<Profile>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, settings, created_at, updated_at FROM profiles ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], row_to_profile)?;
    rows.map(|r| hydrate(r?)).collect()
}

pub fn get(conn: &Connection, id: &str) -> CoreResult<Profile> {
    let raw = conn
        .query_row(
            "SELECT id, name, settings, created_at, updated_at FROM profiles WHERE id = ?1",
            [id],
            row_to_profile,
        )
        .optional()?;
    match raw {
        Some(r) => hydrate(r),
        None => Err(CoreError::NotFound("Profile".into())),
    }
}

pub fn create(conn: &Connection, name: &str, template: ProfileTemplate) -> CoreResult<Profile> {
    create_with_settings(conn, name, &template.settings())
}

fn create_with_settings(conn: &Connection, name: &str, s: &ProfileSettings) -> CoreResult<Profile> {
    let name = normalize_name(name)?;
    s.validate()?;
    let id = uuid::Uuid::new_v4().to_string();
    let now = now_millis();
    conn.execute(
        "INSERT INTO profiles (id, name, settings, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
        params![id, name, serde_json::to_string(s)?, now],
    )
    .map_err(|e| map_unique(e, &name))?;
    get(conn, &id)
}

pub fn rename(conn: &Connection, id: &str, name: &str) -> CoreResult<Profile> {
    let name = normalize_name(name)?;
    let n = conn
        .execute(
            "UPDATE profiles SET name = ?1, updated_at = ?2 WHERE id = ?3",
            params![name, now_millis(), id],
        )
        .map_err(|e| map_unique(e, &name))?;
    if n == 0 {
        return Err(CoreError::NotFound("Profile".into()));
    }
    get(conn, id)
}

pub fn duplicate(conn: &Connection, id: &str, new_name: &str) -> CoreResult<Profile> {
    let source = get(conn, id)?;
    create_with_settings(conn, new_name, &source.settings)
}

pub fn update_settings(conn: &Connection, id: &str, s: &ProfileSettings) -> CoreResult<Profile> {
    s.validate()?;
    let n = conn.execute(
        "UPDATE profiles SET settings = ?1, updated_at = ?2 WHERE id = ?3",
        params![serde_json::to_string(s)?, now_millis(), id],
    )?;
    if n == 0 {
        return Err(CoreError::NotFound("Profile".into()));
    }
    get(conn, id)
}

/// Deletes a profile. The last remaining profile cannot be deleted. If the
/// active profile is deleted, the alphabetically first remaining profile
/// becomes active. Runs in one transaction.
pub fn delete(conn: &mut Connection, id: &str) -> CoreResult<AppSettings> {
    let tx = conn.transaction()?;
    let count: i64 = tx.query_row("SELECT COUNT(*) FROM profiles", [], |r| r.get(0))?;
    let exists: bool = tx
        .query_row("SELECT 1 FROM profiles WHERE id = ?1", [id], |_| Ok(true))
        .optional()?
        .unwrap_or(false);
    if !exists {
        return Err(CoreError::NotFound("Profile".into()));
    }
    if count <= 1 {
        return Err(CoreError::Conflict(
            "Rogue Studio needs at least one profile. Create another profile before deleting this one.".into(),
        ));
    }
    tx.execute("DELETE FROM profiles WHERE id = ?1", [id])?;

    let mut app = load_app_settings(&tx)?;
    if app.active_profile_id.as_deref() == Some(id) {
        let next: String = tx.query_row(
            "SELECT id FROM profiles ORDER BY name COLLATE NOCASE LIMIT 1",
            [],
            |r| r.get(0),
        )?;
        app.active_profile_id = Some(next);
        save_app_settings(&tx, &app)?;
    }
    tx.commit()?;
    Ok(app)
}

pub fn set_active(conn: &Connection, id: &str) -> CoreResult<AppSettings> {
    get(conn, id)?; // existence check
    let mut app = load_app_settings(conn)?;
    app.active_profile_id = Some(id.to_string());
    save_app_settings(conn, &app)?;
    Ok(app)
}

pub fn active(conn: &Connection) -> CoreResult<Profile> {
    let app = load_app_settings(conn)?;
    match app.active_profile_id {
        Some(id) => get(conn, &id),
        None => Err(CoreError::NotFound("Active profile".into())),
    }
}

/// Startup invariant: at least one profile exists and the active profile id
/// refers to an existing profile. Safe to call on every launch.
pub fn ensure_initialized(conn: &mut Connection) -> CoreResult<AppSettings> {
    let tx = conn.transaction()?;
    let count: i64 = tx.query_row("SELECT COUNT(*) FROM profiles", [], |r| r.get(0))?;
    if count == 0 {
        create(&tx, "Default", ProfileTemplate::Standard)?;
    }
    let mut app = settings::load_app_settings(&tx)?;
    let valid = match &app.active_profile_id {
        Some(id) => tx
            .query_row("SELECT 1 FROM profiles WHERE id = ?1", [id], |_| Ok(()))
            .optional()?
            .is_some(),
        None => false,
    };
    if !valid {
        let first: String = tx.query_row(
            "SELECT id FROM profiles ORDER BY created_at, name LIMIT 1",
            [],
            |r| r.get(0),
        )?;
        app.active_profile_id = Some(first);
    }
    save_app_settings(&tx, &app)?;
    tx.commit()?;
    Ok(app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    fn db() -> Database {
        let mut db = Database::open_in_memory().unwrap();
        ensure_initialized(db.conn_mut()).unwrap();
        db
    }

    #[test]
    fn bootstrap_creates_default_active_profile() {
        let db = db();
        let all = list(db.conn()).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].name, "Default");
        assert_eq!(active(db.conn()).unwrap().id, all[0].id);
    }

    #[test]
    fn bootstrap_is_idempotent() {
        let mut db = db();
        ensure_initialized(db.conn_mut()).unwrap();
        assert_eq!(list(db.conn()).unwrap().len(), 1);
    }

    #[test]
    fn bootstrap_repairs_dangling_active_id() {
        let mut db = db();
        let mut app = load_app_settings(db.conn()).unwrap();
        app.active_profile_id = Some("missing".into());
        save_app_settings(db.conn(), &app).unwrap();
        let repaired = ensure_initialized(db.conn_mut()).unwrap();
        assert_ne!(repaired.active_profile_id.as_deref(), Some("missing"));
    }

    #[test]
    fn create_rename_duplicate() {
        let db = db();
        let p = create(db.conn(), "  Gaming  ", ProfileTemplate::Gaming).unwrap();
        assert_eq!(p.name, "Gaming", "names are trimmed");
        assert_eq!(p.settings.video.output_height, 720);

        let r = rename(db.conn(), &p.id, "Speedruns").unwrap();
        assert_eq!(r.name, "Speedruns");

        let d = duplicate(db.conn(), &p.id, "Speedruns copy").unwrap();
        assert_ne!(d.id, p.id);
        assert_eq!(d.settings, p.settings);
    }

    #[test]
    fn names_are_unique_case_insensitively() {
        let db = db();
        let err = create(db.conn(), "default", ProfileTemplate::Light).unwrap_err();
        assert_eq!(err.code(), "conflict");
        let p = create(db.conn(), "Other", ProfileTemplate::Light).unwrap();
        assert_eq!(rename(db.conn(), &p.id, "DEFAULT").unwrap_err().code(), "conflict");
    }

    #[test]
    fn rejects_bad_names() {
        let db = db();
        assert_eq!(create(db.conn(), "   ", ProfileTemplate::Light).unwrap_err().code(), "validation");
        let long = "x".repeat(MAX_NAME_LEN + 1);
        assert_eq!(create(db.conn(), &long, ProfileTemplate::Light).unwrap_err().code(), "validation");
        assert_eq!(create(db.conn(), "a\u{7}b", ProfileTemplate::Light).unwrap_err().code(), "validation");
    }

    #[test]
    fn cannot_delete_last_profile() {
        let mut db = db();
        let only = list(db.conn()).unwrap().remove(0);
        assert_eq!(delete(db.conn_mut(), &only.id).unwrap_err().code(), "conflict");
    }

    #[test]
    fn deleting_active_profile_reassigns_active() {
        let mut db = db();
        let default = active(db.conn()).unwrap();
        let other = create(db.conn(), "Another", ProfileTemplate::Light).unwrap();
        let app = delete(db.conn_mut(), &default.id).unwrap();
        assert_eq!(app.active_profile_id.as_deref(), Some(other.id.as_str()));
        assert_eq!(active(db.conn()).unwrap().id, other.id);
    }

    #[test]
    fn update_settings_validates_and_persists() {
        let db = db();
        let p = active(db.conn()).unwrap();
        let mut s = p.settings.clone();
        s.video.fps = crate::settings::Fps::F60;
        let updated = update_settings(db.conn(), &p.id, &s).unwrap();
        assert_eq!(updated.settings.video.fps, crate::settings::Fps::F60);

        s.video.output_width = 999;
        assert_eq!(update_settings(db.conn(), &p.id, &s).unwrap_err().code(), "validation");
        // The invalid write must not have changed anything.
        assert_eq!(get(db.conn(), &p.id).unwrap().settings.video.output_width, 1920);
    }

    #[test]
    fn set_active_requires_existing_profile() {
        let db = db();
        assert_eq!(set_active(db.conn(), "nope").unwrap_err().code(), "not_found");
    }
}
