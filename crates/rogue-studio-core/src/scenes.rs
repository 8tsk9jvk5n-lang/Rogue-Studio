//! Scene collections, scenes and scene items.
//!
//! Every mutation returns enough for the UI to re-render; the desktop layer
//! returns the whole active collection after each change (collections are
//! small). Ordering uses a dense `position` column rewritten on reorder.
//! Invariants: at least one collection, every collection has at least one
//! scene, and the active collection/scene ids always point at real rows.

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::media::{AudioProps, FilterSpec, ProgramItem, ProgramSpec, SourceSpec, Transform, validate_filters};
use crate::settings::{AppSettings, load_app_settings, save_app_settings};
use crate::{CoreError, CoreResult, now_millis};

pub const MAX_NAME_LEN: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SceneItem {
    pub id: String,
    pub name: String,
    pub source: SourceSpec,
    pub visible: bool,
    pub locked: bool,
    pub transform: Transform,
    pub audio: AudioProps,
    pub filters: Vec<FilterSpec>,
    /// Optional folder it is grouped under in the layer list. Layers with the
    /// same folder are next to each other.
    pub folder: Option<String>,
}

/// Where a layer goes: its place in the list and its folder.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Placed {
    pub id: String,
    pub folder: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    pub id: String,
    pub name: String,
    /// Optional folder the scene is grouped under in the scene list.
    pub folder: Option<String>,
    /// Bottom to top.
    pub items: Vec<SceneItem>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollectionSummary {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub scenes: Vec<Scene>,
}

/// Partial update of a scene item; `None` fields are unchanged.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ItemPatch {
    pub name: Option<String>,
    pub visible: Option<bool>,
    pub locked: Option<bool>,
    pub transform: Option<Transform>,
    pub source: Option<SourceSpec>,
    pub audio: Option<AudioProps>,
    pub filters: Option<Vec<FilterSpec>>,
}

pub(crate) fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub(crate) fn normalize_name(name: &str, what: &str) -> CoreResult<String> {
    let t = name.trim();
    if t.is_empty() {
        return Err(CoreError::validation(format!("{what} name cannot be empty.")));
    }
    if t.chars().count() > MAX_NAME_LEN {
        return Err(CoreError::validation(format!("{what} name must be {MAX_NAME_LEN} characters or fewer.")));
    }
    if t.chars().any(char::is_control) {
        return Err(CoreError::validation(format!("{what} name cannot contain control characters.")));
    }
    Ok(t.to_string())
}

fn unique_violation(e: rusqlite::Error, msg: String) -> CoreError {
    match &e {
        rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => CoreError::Conflict(msg),
        _ => CoreError::Database(e),
    }
}

/// A source's display name when the user does not give one.
pub fn default_item_name(source: &SourceSpec) -> &'static str {
    match source {
        SourceSpec::ColorFill { .. } => "Colour",
        SourceSpec::Display { .. } => "Display capture",
        SourceSpec::Camera { .. } => "Camera",
        SourceSpec::Microphone { .. } => "Microphone",
        SourceSpec::DesktopAudio { .. } => "Desktop audio",
        SourceSpec::Image { .. } => "Image",
        SourceSpec::MediaFile { .. } => "Media",
        SourceSpec::Overlay { .. } => "Overlay",
        SourceSpec::GameCapture { .. } => "Game capture",
        SourceSpec::WindowCapture { .. } => "Window capture",
        SourceSpec::ApplicationAudio { .. } => "Application audio",
        SourceSpec::Browser { .. } => "Web page",
    }
}

// --------------------------------------------------------------- collections

pub fn list_collections(conn: &Connection) -> CoreResult<Vec<CollectionSummary>> {
    let mut st = conn.prepare("SELECT id, name FROM scene_collections ORDER BY name COLLATE NOCASE")?;
    let rows = st.query_map([], |r| Ok(CollectionSummary { id: r.get(0)?, name: r.get(1)? }))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn insert_scene(conn: &Connection, collection_id: &str, name: &str) -> CoreResult<String> {
    let name = normalize_name(name, "Scene")?;
    let pos: i64 = conn.query_row(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM scenes WHERE collection_id = ?1",
        [collection_id],
        |r| r.get(0),
    )?;
    let id = new_id();
    let now = now_millis();
    conn.execute(
        "INSERT INTO scenes (id, collection_id, name, position, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![id, collection_id, name, pos, now],
    )
    .map_err(|e| unique_violation(e, format!("A scene named \"{name}\" already exists in this collection.")))?;
    Ok(id)
}

#[allow(clippy::too_many_arguments)]
fn insert_item(conn: &Connection, scene_id: &str, name: &str, source: &SourceSpec, transform: &Transform, visible: bool, locked: bool, audio: &AudioProps, filters: &[FilterSpec]) -> CoreResult<String> {
    source.validate()?;
    transform.validate()?;
    audio.validate()?;
    validate_filters(filters, source.has_audio(), !source.is_audio())?;
    let name = normalize_name(name, "Source")?;
    let pos: i64 = conn.query_row("SELECT COALESCE(MAX(position) + 1, 0) FROM scene_items WHERE scene_id = ?1", [scene_id], |r| r.get(0))?;
    let id = new_id();
    conn.execute(
        "INSERT INTO scene_items (id, scene_id, name, source, visible, locked, transform, position, audio, filters) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![id, scene_id, name, serde_json::to_string(source)?, visible, locked, serde_json::to_string(transform)?, pos, serde_json::to_string(audio)?, serde_json::to_string(filters)?],
    )?;
    Ok(id)
}

/// Creates a collection with one scene. `starter` adds the beginner layout
/// (primary display, desktop audio, default microphone).
pub fn create_collection(conn: &mut Connection, name: &str, starter: bool) -> CoreResult<CollectionSummary> {
    let name = normalize_name(name, "Scene collection")?;
    let tx = conn.transaction()?;
    let id = new_id();
    let now = now_millis();
    tx.execute("INSERT INTO scene_collections (id, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)", params![id, name, now])
        .map_err(|e| unique_violation(e, format!("A scene collection named \"{name}\" already exists.")))?;
    let scene = insert_scene(&tx, &id, "Scene 1")?;
    if starter {
        for src in [SourceSpec::Display { device_id: None }, SourceSpec::DesktopAudio { device_id: None }, SourceSpec::Microphone { device_id: None }] {
            insert_item(&tx, &scene, default_item_name(&src), &src, &Transform::default(), true, false, &AudioProps::default(), &[])?;
        }
    }
    tx.commit()?;
    Ok(CollectionSummary { id, name })
}

pub fn rename_collection(conn: &Connection, id: &str, name: &str) -> CoreResult<()> {
    let name = normalize_name(name, "Scene collection")?;
    let n = conn
        .execute("UPDATE scene_collections SET name = ?1, updated_at = ?2 WHERE id = ?3", params![name, now_millis(), id])
        .map_err(|e| unique_violation(e, format!("A scene collection named \"{name}\" already exists.")))?;
    if n == 0 { Err(CoreError::NotFound("Scene collection".into())) } else { Ok(()) }
}

pub fn delete_collection(conn: &mut Connection, id: &str) -> CoreResult<AppSettings> {
    let tx = conn.transaction()?;
    let count: i64 = tx.query_row("SELECT COUNT(*) FROM scene_collections", [], |r| r.get(0))?;
    if count <= 1 {
        return Err(CoreError::Conflict("Rogue Studio needs at least one scene collection.".into()));
    }
    if tx.execute("DELETE FROM scene_collections WHERE id = ?1", [id])? == 0 {
        return Err(CoreError::NotFound("Scene collection".into()));
    }
    let app = repair_active(&tx)?;
    tx.commit()?;
    Ok(app)
}

pub fn load_collection(conn: &Connection, id: &str) -> CoreResult<Collection> {
    let name: String = conn
        .query_row("SELECT name FROM scene_collections WHERE id = ?1", [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| CoreError::NotFound("Scene collection".into()))?;
    let mut st = conn.prepare("SELECT id, name, folder FROM scenes WHERE collection_id = ?1 ORDER BY position")?;
    let scene_rows: Vec<(String, String, Option<String>)> =
        st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<Result<_, _>>()?;
    let mut scenes = Vec::with_capacity(scene_rows.len());
    for (sid, sname, folder) in scene_rows {
        scenes.push(Scene { items: load_items(conn, &sid)?, id: sid, name: sname, folder });
    }
    Ok(Collection { id: id.to_string(), name, scenes })
}

/// One item and the scene it belongs to.
pub fn get_item(conn: &Connection, item_id: &str) -> CoreResult<(String, SceneItem)> {
    let scene_id: String = conn
        .query_row("SELECT scene_id FROM scene_items WHERE id = ?1", [item_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| CoreError::NotFound("Source".into()))?;
    let item = load_items(conn, &scene_id)?.into_iter().find(|i| i.id == item_id).ok_or_else(|| CoreError::NotFound("Source".into()))?;
    Ok((scene_id, item))
}

fn load_items(conn: &Connection, scene_id: &str) -> CoreResult<Vec<SceneItem>> {
    let mut st = conn.prepare("SELECT id, name, source, visible, locked, transform, audio, filters, folder FROM scene_items WHERE scene_id = ?1 ORDER BY position")?;
    #[allow(clippy::type_complexity)]
    let rows: Vec<(String, String, String, bool, bool, String, Option<String>, Option<String>, Option<String>)> = st
        .query_map([scene_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)))?
        .collect::<Result<_, _>>()?;
    let mut items = Vec::with_capacity(rows.len());
    for (id, name, source, visible, locked, transform, audio, filters, folder) in rows {
        // A row this build cannot read (e.g. a source kind from a newer
        // version) is skipped rather than breaking the whole collection.
        let Ok(source) = serde_json::from_str::<SourceSpec>(&source) else {
            tracing::warn!(item = %id, "skipping unreadable scene item");
            continue;
        };
        let transform = serde_json::from_str(&transform).unwrap_or_default();
        let audio = audio.and_then(|a| serde_json::from_str(&a).ok()).unwrap_or_default();
        let filters = filters.and_then(|f| serde_json::from_str(&f).ok()).unwrap_or_default();
        items.push(SceneItem { id, name, source, visible, locked, transform, audio, filters, folder });
    }
    Ok(items)
}

// --------------------------------------------------------------- scenes

fn scene_collection(conn: &Connection, scene_id: &str) -> CoreResult<String> {
    conn.query_row("SELECT collection_id FROM scenes WHERE id = ?1", [scene_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| CoreError::NotFound("Scene".into()))
}

pub fn create_scene(conn: &Connection, collection_id: &str, name: Option<&str>) -> CoreResult<String> {
    let exists: Option<i64> = conn.query_row("SELECT 1 FROM scene_collections WHERE id = ?1", [collection_id], |r| r.get(0)).optional()?;
    if exists.is_none() {
        return Err(CoreError::NotFound("Scene collection".into()));
    }
    let name = match name {
        Some(n) => n.to_string(),
        None => next_scene_name(conn, collection_id)?,
    };
    insert_scene(conn, collection_id, &name)
}

fn next_scene_name(conn: &Connection, collection_id: &str) -> CoreResult<String> {
    for n in 1.. {
        let candidate = format!("Scene {n}");
        let taken: Option<i64> = conn
            .query_row("SELECT 1 FROM scenes WHERE collection_id = ?1 AND name = ?2", params![collection_id, candidate], |r| r.get(0))
            .optional()?;
        if taken.is_none() {
            return Ok(candidate);
        }
    }
    unreachable!()
}

pub fn rename_scene(conn: &Connection, id: &str, name: &str) -> CoreResult<()> {
    let name = normalize_name(name, "Scene")?;
    let n = conn
        .execute("UPDATE scenes SET name = ?1, updated_at = ?2 WHERE id = ?3", params![name, now_millis(), id])
        .map_err(|e| unique_violation(e, format!("A scene named \"{name}\" already exists in this collection.")))?;
    if n == 0 { Err(CoreError::NotFound("Scene".into())) } else { Ok(()) }
}

fn normalize_folder(folder: Option<&str>) -> CoreResult<Option<String>> {
    folder.map(str::trim).filter(|f| !f.is_empty()).map(|f| normalize_name(f, "Folder")).transpose()
}

pub fn set_scene_folder(conn: &Connection, id: &str, folder: Option<&str>) -> CoreResult<()> {
    let folder = normalize_folder(folder)?;
    let n = conn.execute("UPDATE scenes SET folder = ?1, updated_at = ?2 WHERE id = ?3", params![folder, now_millis(), id])?;
    if n == 0 { Err(CoreError::NotFound("Scene".into())) } else { Ok(()) }
}

pub fn duplicate_scene(conn: &mut Connection, id: &str, name: &str) -> CoreResult<String> {
    let tx = conn.transaction()?;
    let collection = scene_collection(&tx, id)?;
    let new_scene = insert_scene(&tx, &collection, name)?;
    let folder: Option<String> = tx.query_row("SELECT folder FROM scenes WHERE id = ?1", [id], |r| r.get(0))?;
    tx.execute("UPDATE scenes SET folder = ?1 WHERE id = ?2", params![folder, new_scene])?;
    for item in load_items(&tx, id)? {
        let copy = insert_item(&tx, &new_scene, &item.name, &item.source, &item.transform, item.visible, item.locked, &item.audio, &item.filters)?;
        set_item_folder(&tx, &copy, item.folder.as_deref())?;
    }
    tx.commit()?;
    Ok(new_scene)
}

pub fn delete_scene(conn: &mut Connection, id: &str) -> CoreResult<AppSettings> {
    let tx = conn.transaction()?;
    let collection = scene_collection(&tx, id)?;
    let count: i64 = tx.query_row("SELECT COUNT(*) FROM scenes WHERE collection_id = ?1", [&collection], |r| r.get(0))?;
    if count <= 1 {
        return Err(CoreError::Conflict("A scene collection needs at least one scene.".into()));
    }
    tx.execute("DELETE FROM scenes WHERE id = ?1", [id])?;
    let app = repair_active(&tx)?;
    tx.commit()?;
    Ok(app)
}

fn reorder(tx: &Transaction<'_>, table: &str, parent_col: &str, parent: &str, ids: &[String], what: &str) -> CoreResult<()> {
    let mut st = tx.prepare(&format!("SELECT id FROM {table} WHERE {parent_col} = ?1"))?;
    let mut current: Vec<String> = st.query_map([parent], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let mut wanted = ids.to_vec();
    current.sort();
    wanted.sort();
    if current != wanted {
        return Err(CoreError::validation(format!("The new {what} order must list each {what} exactly once.")));
    }
    for (pos, id) in ids.iter().enumerate() {
        tx.execute(&format!("UPDATE {table} SET position = ?1 WHERE id = ?2"), params![pos as i64, id])?;
    }
    Ok(())
}

pub fn reorder_scenes(conn: &mut Connection, collection_id: &str, ids: &[String]) -> CoreResult<()> {
    let tx = conn.transaction()?;
    reorder(&tx, "scenes", "collection_id", collection_id, ids, "scene")?;
    tx.commit()?;
    Ok(())
}

// --------------------------------------------------------------- items

pub fn add_item(conn: &Connection, scene_id: &str, name: Option<&str>, source: &SourceSpec) -> CoreResult<String> {
    scene_collection(conn, scene_id)?;
    let name = name.map(str::to_string).unwrap_or_else(|| default_item_name(source).to_string());
    insert_item(conn, scene_id, &name, source, &Transform::default(), true, false, &AudioProps::default(), &[])
}

/// Returns the scene id the item belongs to.
pub fn update_item(conn: &Connection, item_id: &str, patch: ItemPatch) -> CoreResult<String> {
    let (scene_id, locked, source_json): (String, bool, String) = conn
        .query_row("SELECT scene_id, locked, source FROM scene_items WHERE id = ?1", [item_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()?
        .ok_or_else(|| CoreError::NotFound("Source".into()))?;
    let still_locked = patch.locked.unwrap_or(locked);
    if still_locked && (patch.transform.is_some() || patch.source.is_some()) {
        return Err(CoreError::Conflict("This source is locked. Unlock it to move or change it.".into()));
    }
    if let Some(name) = &patch.name {
        conn.execute("UPDATE scene_items SET name = ?1 WHERE id = ?2", params![normalize_name(name, "Source")?, item_id])?;
    }
    if let Some(v) = patch.visible {
        conn.execute("UPDATE scene_items SET visible = ?1 WHERE id = ?2", params![v, item_id])?;
    }
    if let Some(l) = patch.locked {
        conn.execute("UPDATE scene_items SET locked = ?1 WHERE id = ?2", params![l, item_id])?;
    }
    if let Some(t) = &patch.transform {
        t.validate()?;
        conn.execute("UPDATE scene_items SET transform = ?1 WHERE id = ?2", params![serde_json::to_string(t)?, item_id])?;
    }
    if let Some(f) = &patch.filters {
        let src = match &patch.source {
            Some(s) => s.clone(),
            None => serde_json::from_str::<SourceSpec>(&source_json)?,
        };
        validate_filters(f, src.has_audio(), !src.is_audio())?;
        conn.execute("UPDATE scene_items SET filters = ?1 WHERE id = ?2", params![serde_json::to_string(f)?, item_id])?;
    }
    if let Some(a) = &patch.audio {
        a.validate()?;
        conn.execute("UPDATE scene_items SET audio = ?1 WHERE id = ?2", params![serde_json::to_string(a)?, item_id])?;
    }
    if let Some(s) = &patch.source {
        s.validate()?;
        conn.execute("UPDATE scene_items SET source = ?1 WHERE id = ?2", params![serde_json::to_string(s)?, item_id])?;
    }
    Ok(scene_id)
}

/// Puts a scene's sources back as they were (undo and redo). `now` is what the
/// scene has, `items` what it should have, both bottom to top. Rows this
/// version can't read aren't in either, and stay.
pub fn restore_items(conn: &mut Connection, scene_id: &str, now: &[SceneItem], items: &[SceneItem]) -> CoreResult<()> {
    let folders = items.iter().map(|i| normalize_folder(i.folder.as_deref())).collect::<CoreResult<Vec<_>>>()?;
    let tx = conn.transaction()?;
    for old in now.iter().filter(|o| !items.iter().any(|i| i.id == o.id)) {
        tx.execute("DELETE FROM scene_items WHERE id = ?1 AND scene_id = ?2", params![old.id, scene_id])?;
    }
    for (position, (i, folder)) in items.iter().zip(&folders).enumerate() {
        i.source.validate()?;
        i.transform.validate()?;
        i.audio.validate()?;
        validate_filters(&i.filters, i.source.has_audio(), !i.source.is_audio())?;
        let elsewhere: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM scene_items WHERE id = ?1 AND scene_id <> ?2)", params![i.id, scene_id], |r| r.get(0))?;
        if elsewhere || i.id.is_empty() || i.id.len() > 64 {
            return Err(CoreError::validation("This source belongs to another scene."));
        }
        tx.execute(
            "INSERT INTO scene_items (id, scene_id, name, source, visible, locked, transform, position, audio, filters, folder)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, source = excluded.source, visible = excluded.visible, locked = excluded.locked,
               transform = excluded.transform, position = excluded.position, audio = excluded.audio, filters = excluded.filters, folder = excluded.folder",
            params![
                i.id,
                scene_id,
                normalize_name(&i.name, "Source")?,
                serde_json::to_string(&i.source)?,
                i.visible,
                i.locked,
                serde_json::to_string(&i.transform)?,
                position as i64,
                serde_json::to_string(&i.audio)?,
                serde_json::to_string(&i.filters)?,
                folder
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Returns the scene id the item belonged to.
pub fn remove_item(conn: &Connection, item_id: &str) -> CoreResult<String> {
    let scene_id: String = conn
        .query_row("SELECT scene_id FROM scene_items WHERE id = ?1", [item_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| CoreError::NotFound("Source".into()))?;
    conn.execute("DELETE FROM scene_items WHERE id = ?1", [item_id])?;
    Ok(scene_id)
}

/// `ids` lists the scene's items bottom to top.
pub fn reorder_items(conn: &mut Connection, scene_id: &str, ids: &[String]) -> CoreResult<()> {
    let tx = conn.transaction()?;
    reorder(&tx, "scene_items", "scene_id", scene_id, ids, "source")?;
    tx.commit()?;
    Ok(())
}

fn set_item_folder(conn: &Connection, id: &str, folder: Option<&str>) -> CoreResult<()> {
    conn.execute("UPDATE scene_items SET folder = ?1 WHERE id = ?2", params![normalize_folder(folder)?, id])?;
    Ok(())
}

/// Puts the scene's layers in this order (bottom to top) and in these folders.
pub fn arrange_items(conn: &mut Connection, scene_id: &str, placed: &[Placed]) -> CoreResult<()> {
    let folders = placed.iter().map(|p| normalize_folder(p.folder.as_deref())).collect::<CoreResult<Vec<_>>>()?;
    for (i, f) in folders.iter().enumerate() {
        // Somewhere below, but not directly below: the folder would be in two pieces.
        if f.is_some() && i > 0 && folders[i - 1] != *f && folders[..i].contains(f) {
            return Err(CoreError::validation("Layers in one folder must be next to each other."));
        }
    }
    let ids: Vec<String> = placed.iter().map(|p| p.id.clone()).collect();
    let tx = conn.transaction()?;
    reorder(&tx, "scene_items", "scene_id", scene_id, &ids, "source")?;
    for (p, f) in placed.iter().zip(&folders) {
        tx.execute("UPDATE scene_items SET folder = ?1 WHERE id = ?2", params![f, p.id])?;
    }
    tx.commit()?;
    Ok(())
}

/// Shows, hides, locks or unlocks a whole folder at once.
pub fn update_folder(conn: &Connection, scene_id: &str, folder: &str, visible: Option<bool>, locked: Option<bool>) -> CoreResult<()> {
    let n = conn.execute(
        "UPDATE scene_items SET visible = COALESCE(?1, visible), locked = COALESCE(?2, locked) WHERE scene_id = ?3 AND folder = ?4",
        params![visible, locked, scene_id, folder],
    )?;
    if n == 0 { Err(CoreError::NotFound("Folder".into())) } else { Ok(()) }
}

// --------------------------------------------------------------- import / export

pub const EXPORT_FORMAT: &str = "rogue-studio.scene-collection";
pub const EXPORT_VERSION: u32 = 1;
/// Refuse files larger than this when importing.
pub const MAX_IMPORT_BYTES: usize = 5 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportFile {
    format: String,
    version: u32,
    name: String,
    scenes: Vec<ExportScene>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportScene {
    name: String,
    #[serde(default)]
    folder: Option<String>,
    #[serde(default)]
    items: Vec<ExportItem>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportItem {
    name: String,
    source: SourceSpec,
    #[serde(default = "yes")]
    visible: bool,
    #[serde(default)]
    locked: bool,
    #[serde(default)]
    transform: Transform,
    #[serde(default)]
    audio: AudioProps,
    #[serde(default)]
    filters: Vec<FilterSpec>,
    #[serde(default)]
    folder: Option<String>,
}

fn yes() -> bool {
    true
}

/// Serialises a collection to a portable JSON document. Device ids are kept;
/// on another computer, missing devices are reported when the scene is used.
pub fn export_collection(conn: &Connection, id: &str) -> CoreResult<String> {
    let c = load_collection(conn, id)?;
    let file = ExportFile {
        format: EXPORT_FORMAT.into(),
        version: EXPORT_VERSION,
        name: c.name,
        scenes: c
            .scenes
            .into_iter()
            .map(|s| ExportScene {
                name: s.name,
                folder: s.folder,
                items: s
                    .items
                    .into_iter()
                    .map(|i| ExportItem { name: i.name, source: i.source, visible: i.visible, locked: i.locked, transform: i.transform, audio: i.audio, filters: i.filters, folder: i.folder })
                    .collect(),
            })
            .collect(),
    };
    Ok(serde_json::to_string_pretty(&file)?)
}

fn unique_name(taken: &[String], wanted: &str) -> String {
    let lower: Vec<String> = taken.iter().map(|t| t.to_lowercase()).collect();
    if !lower.contains(&wanted.to_lowercase()) {
        return wanted.to_string();
    }
    (2..).map(|n| format!("{wanted} ({n})")).find(|c| !lower.contains(&c.to_lowercase())).unwrap()
}

/// Imports a collection exported by [`export_collection`]. Name clashes get a
/// numeric suffix. Everything is validated; nothing is written on error.
pub fn import_collection(conn: &mut Connection, json: &str) -> CoreResult<CollectionSummary> {
    if json.len() > MAX_IMPORT_BYTES {
        return Err(CoreError::validation("This file is too large to be a scene collection."));
    }
    let file: ExportFile = serde_json::from_str(json)
        .map_err(|e| CoreError::validation(format!("This is not a Rogue Studio scene collection file ({e}).")))?;
    if file.format != EXPORT_FORMAT {
        return Err(CoreError::validation("This is not a Rogue Studio scene collection file."));
    }
    if file.version > EXPORT_VERSION {
        return Err(CoreError::validation("This scene collection was exported by a newer version of Rogue Studio."));
    }
    if file.scenes.is_empty() {
        return Err(CoreError::validation("The file contains no scenes."));
    }
    let tx = conn.transaction()?;
    let existing: Vec<String> = list_collections(&tx)?.into_iter().map(|c| c.name).collect();
    let name = unique_name(&existing, &normalize_name(&file.name, "Scene collection")?);
    let id = new_id();
    let now = now_millis();
    tx.execute("INSERT INTO scene_collections (id, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)", params![id, name, now])?;
    let mut scene_names: Vec<String> = Vec::new();
    for scene in &file.scenes {
        let sname = unique_name(&scene_names, &normalize_name(&scene.name, "Scene")?);
        scene_names.push(sname.clone());
        let sid = insert_scene(&tx, &id, &sname)?;
        set_scene_folder(&tx, &sid, scene.folder.as_deref())?;
        for item in &scene.items {
            let iid = insert_item(&tx, &sid, &item.name, &item.source, &item.transform, item.visible, item.locked, &item.audio, &item.filters)?;
            set_item_folder(&tx, &iid, item.folder.as_deref())?;
        }
    }
    tx.commit()?;
    Ok(CollectionSummary { id, name })
}

// --------------------------------------------------------------- active scene

pub fn program_for_scene(conn: &Connection, scene_id: &str) -> CoreResult<ProgramSpec> {
    scene_collection(conn, scene_id)?;
    let channels = crate::mixer::list(conn)?;
    // What's in the mixer for every scene plays from there, not twice.
    let items = load_items(conn, scene_id)?
        .into_iter()
        .filter(|i| !channels.iter().any(|c| c.source == i.source))
        .chain(channels.iter().cloned())
        .map(|i| ProgramItem { id: i.id, source: i.source, transform: i.transform, visible: i.visible, audio: i.audio, filters: i.filters })
        .collect();
    Ok(ProgramSpec { items })
}

pub fn set_active_scene(conn: &Connection, scene_id: &str) -> CoreResult<AppSettings> {
    let collection = scene_collection(conn, scene_id)?;
    let mut app = load_app_settings(conn)?;
    app.active_collection_id = Some(collection);
    app.active_scene_id = Some(scene_id.to_string());
    save_app_settings(conn, &app)?;
    Ok(app)
}

pub fn set_active_collection(conn: &Connection, collection_id: &str) -> CoreResult<AppSettings> {
    let first: String = conn
        .query_row("SELECT id FROM scenes WHERE collection_id = ?1 ORDER BY position LIMIT 1", [collection_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| CoreError::NotFound("Scene collection".into()))?;
    set_active_scene(conn, &first)
}

/// Points active ids at real rows, preferring the current ones.
fn repair_active(conn: &Connection) -> CoreResult<AppSettings> {
    let mut app = load_app_settings(conn)?;
    let scene_ok = match &app.active_scene_id {
        Some(s) => scene_collection(conn, s).ok(),
        None => None,
    };
    match scene_ok {
        Some(collection) => app.active_collection_id = Some(collection),
        None => {
            let preferred = app.active_collection_id.clone().unwrap_or_default();
            let row: Option<(String, String)> = conn
                .query_row(
                    "SELECT s.collection_id, s.id FROM scenes s JOIN scene_collections c ON c.id = s.collection_id
                     ORDER BY (s.collection_id = ?1) DESC, c.created_at, s.position LIMIT 1",
                    [preferred],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let (c, s) = row.ok_or_else(|| CoreError::NotFound("Scene".into()))?;
            app.active_collection_id = Some(c);
            app.active_scene_id = Some(s);
        }
    }
    save_app_settings(conn, &app)?;
    Ok(app)
}

/// Startup invariant: a collection with a scene exists and is active. A new
/// installation gets the beginner starter layout.
pub fn ensure_initialized(conn: &mut Connection) -> CoreResult<AppSettings> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM scene_collections", [], |r| r.get(0))?;
    if count == 0 {
        create_collection(conn, "Default", true)?;
    }
    // A collection left without scenes (should not happen) gets one back.
    let empty: Vec<String> = {
        let mut st = conn.prepare("SELECT id FROM scene_collections c WHERE NOT EXISTS (SELECT 1 FROM scenes s WHERE s.collection_id = c.id)")?;
        st.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?
    };
    for c in empty {
        insert_scene(conn, &c, "Scene 1")?;
    }
    repair_active(conn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    fn db() -> (Database, AppSettings) {
        let mut db = Database::open_in_memory().unwrap();
        let app = ensure_initialized(db.conn_mut()).unwrap();
        (db, app)
    }

    fn active(db: &Database, app: &AppSettings) -> Collection {
        load_collection(db.conn(), app.active_collection_id.as_ref().unwrap()).unwrap()
    }

    #[test]
    fn new_install_gets_starter_scene() {
        let (db, app) = db();
        let c = active(&db, &app);
        assert_eq!(c.name, "Default");
        assert_eq!(c.scenes.len(), 1);
        let kinds: Vec<_> = c.scenes[0].items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(kinds, ["Display capture", "Desktop audio", "Microphone"]);
        assert_eq!(app.active_scene_id.as_deref(), Some(c.scenes[0].id.as_str()));
    }

    #[test]
    fn initialization_is_idempotent() {
        let (mut db, _) = db();
        ensure_initialized(db.conn_mut()).unwrap();
        assert_eq!(list_collections(db.conn()).unwrap().len(), 1);
    }

    #[test]
    fn scene_crud_and_unique_names() {
        let (mut db, app) = db();
        let cid = app.active_collection_id.clone().unwrap();
        let s2 = create_scene(db.conn(), &cid, None).unwrap();
        assert_eq!(active(&db, &app).scenes[1].name, "Scene 2");
        assert_eq!(create_scene(db.conn(), &cid, Some("scene 2")).unwrap_err().code(), "conflict");
        rename_scene(db.conn(), &s2, "Just Chatting").unwrap();
        let first = active(&db, &app).scenes[0].id.clone();
        let dup = duplicate_scene(db.conn_mut(), &first, "Starting soon").unwrap();
        let c = active(&db, &app);
        assert_eq!(c.scenes.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Scene 1", "Just Chatting", "Starting soon"]);
        assert_eq!(c.scenes[2].items.len(), 3, "duplicate copies items");
        assert_ne!(c.scenes[2].items[0].id, c.scenes[0].items[0].id);
        let _ = dup;
    }

    #[test]
    fn cannot_delete_last_scene_and_active_is_repaired() {
        let (mut db, app) = db();
        let cid = app.active_collection_id.clone().unwrap();
        let first = app.active_scene_id.clone().unwrap();
        assert_eq!(delete_scene(db.conn_mut(), &first).unwrap_err().code(), "conflict");
        let second = create_scene(db.conn(), &cid, None).unwrap();
        let app = delete_scene(db.conn_mut(), &first).unwrap();
        assert_eq!(app.active_scene_id.as_deref(), Some(second.as_str()));
    }

    #[test]
    fn reorder_scenes_validates_the_set() {
        let (mut db, app) = db();
        let cid = app.active_collection_id.clone().unwrap();
        let a = app.active_scene_id.clone().unwrap();
        let b = create_scene(db.conn(), &cid, None).unwrap();
        reorder_scenes(db.conn_mut(), &cid, &[b.clone(), a.clone()]).unwrap();
        assert_eq!(active(&db, &app).scenes[0].id, b);
        assert_eq!(reorder_scenes(db.conn_mut(), &cid, std::slice::from_ref(&a)).unwrap_err().code(), "validation");
    }

    #[test]
    fn items_add_update_lock_reorder_remove() {
        let (mut db, app) = db();
        let sid = app.active_scene_id.clone().unwrap();
        let img = add_item(db.conn(), &sid, None, &SourceSpec::Image { path: if cfg!(windows) { r"C:\tmp\logo.png" } else { "/tmp/logo.png" }.into() }).unwrap();
        assert_eq!(add_item(db.conn(), &sid, None, &SourceSpec::Image { path: "relative.png".into() }).unwrap_err().code(), "validation");

        let t = Transform { fit: false, x: 100.0, y: 50.0, scale_x: 0.5, scale_y: 0.5, ..Default::default() };
        update_item(db.conn(), &img, ItemPatch { transform: Some(t), name: Some("Logo".into()), ..Default::default() }).unwrap();
        update_item(db.conn(), &img, ItemPatch { locked: Some(true), ..Default::default() }).unwrap();
        let moved = Transform { x: 0.0, ..t };
        assert_eq!(update_item(db.conn(), &img, ItemPatch { transform: Some(moved), ..Default::default() }).unwrap_err().code(), "conflict");
        // Unlocking in the same patch allows the change.
        update_item(db.conn(), &img, ItemPatch { locked: Some(false), transform: Some(moved), ..Default::default() }).unwrap();
        let bad = Transform { scale_x: 0.0, ..t };
        assert_eq!(update_item(db.conn(), &img, ItemPatch { transform: Some(bad), ..Default::default() }).unwrap_err().code(), "validation");

        let scene = &active(&db, &app).scenes[0];
        let item = scene.items.last().unwrap();
        assert_eq!((item.name.as_str(), item.transform.x), ("Logo", 0.0));

        let mut ids: Vec<String> = scene.items.iter().map(|i| i.id.clone()).collect();
        ids.rotate_right(1); // logo to the bottom
        reorder_items(db.conn_mut(), &sid, &ids).unwrap();
        assert_eq!(active(&db, &app).scenes[0].items[0].id, img);

        remove_item(db.conn(), &img).unwrap();
        assert_eq!(active(&db, &app).scenes[0].items.len(), 3);
    }

    #[test]
    fn program_reflects_scene_order_and_visibility() {
        let (db, app) = db();
        let sid = app.active_scene_id.clone().unwrap();
        let first = active(&db, &app).scenes[0].items[0].id.clone();
        update_item(db.conn(), &first, ItemPatch { visible: Some(false), ..Default::default() }).unwrap();
        let p = program_for_scene(db.conn(), &sid).unwrap();
        assert_eq!(p.items.len(), 3);
        assert!(!p.items[0].visible);
        assert!(matches!(p.items[0].source, SourceSpec::Display { .. }));
    }

    #[test]
    fn collections_switch_and_delete() {
        let (mut db, app) = db();
        let other = create_collection(db.conn_mut(), "Podcast", false).unwrap();
        assert_eq!(create_collection(db.conn_mut(), "podcast", false).unwrap_err().code(), "conflict");
        let switched = set_active_collection(db.conn(), &other.id).unwrap();
        assert_eq!(switched.active_collection_id.as_deref(), Some(other.id.as_str()));
        assert!(load_collection(db.conn(), &other.id).unwrap().scenes[0].items.is_empty());
        let after = delete_collection(db.conn_mut(), &other.id).unwrap();
        assert_eq!(after.active_collection_id, app.active_collection_id);
        assert_eq!(delete_collection(db.conn_mut(), app.active_collection_id.as_ref().unwrap()).unwrap_err().code(), "conflict");
    }

    #[test]
    fn folders_set_clear_and_survive_duplication() {
        let (mut db, app) = db();
        let sid = app.active_scene_id.clone().unwrap();
        set_scene_folder(db.conn(), &sid, Some("  Intermission  ")).unwrap();
        assert_eq!(active(&db, &app).scenes[0].folder.as_deref(), Some("Intermission"));
        duplicate_scene(db.conn_mut(), &sid, "BRB").unwrap();
        assert_eq!(active(&db, &app).scenes[1].folder.as_deref(), Some("Intermission"));
        set_scene_folder(db.conn(), &sid, Some("   ")).unwrap();
        assert_eq!(active(&db, &app).scenes[0].folder, None);
    }

    #[test]
    fn export_import_round_trip() {
        let (mut db, app) = db();
        let cid = app.active_collection_id.clone().unwrap();
        let sid = app.active_scene_id.clone().unwrap();
        set_scene_folder(db.conn(), &sid, Some("Live")).unwrap();
        let first = active(&db, &app).scenes[0].items[0].id.clone();
        let t = Transform { fit: false, x: 10.0, y: 20.0, scale_x: 0.5, scale_y: 0.5, ..Default::default() };
        update_item(db.conn(), &first, ItemPatch { transform: Some(t), ..Default::default() }).unwrap();
        update_item(db.conn(), &first, ItemPatch { locked: Some(true), ..Default::default() }).unwrap();

        let json = export_collection(db.conn(), &cid).unwrap();
        assert!(json.contains(EXPORT_FORMAT));
        let imported = import_collection(db.conn_mut(), &json).unwrap();
        assert_eq!(imported.name, "Default (2)", "name clash gets a suffix");
        let c = load_collection(db.conn(), &imported.id).unwrap();
        let original = active(&db, &app);
        assert_eq!(c.scenes.len(), original.scenes.len());
        assert_eq!(c.scenes[0].folder.as_deref(), Some("Live"));
        assert_eq!(c.scenes[0].items.len(), 3);
        assert_eq!(c.scenes[0].items[0].transform, t);
        assert!(c.scenes[0].items[0].locked);
        assert_ne!(c.scenes[0].items[0].id, original.scenes[0].items[0].id, "fresh ids");
    }

    #[test]
    fn import_rejects_bad_files_without_writing() {
        let (mut db, _) = db();
        for bad in [
            "not json",
            r#"{"format":"something-else","version":1,"name":"x","scenes":[{"name":"a"}]}"#,
            r#"{"format":"rogue-studio.scene-collection","version":99,"name":"x","scenes":[{"name":"a"}]}"#,
            r#"{"format":"rogue-studio.scene-collection","version":1,"name":"x","scenes":[]}"#,
            r#"{"format":"rogue-studio.scene-collection","version":1,"name":"x","scenes":[{"name":"a","items":[{"name":"i","source":{"kind":"image","path":"rel.png"}}]}]}"#,
        ] {
            assert_eq!(import_collection(db.conn_mut(), bad).unwrap_err().code(), "validation", "{bad}");
        }
        assert_eq!(list_collections(db.conn()).unwrap().len(), 1, "nothing partially imported");
    }

    #[test]
    fn import_deduplicates_scene_names_in_file() {
        let (mut db, _) = db();
        let json = r#"{"format":"rogue-studio.scene-collection","version":1,"name":"Pack","scenes":[{"name":"Live"},{"name":"live"}]}"#;
        let c = import_collection(db.conn_mut(), json).unwrap();
        let names: Vec<String> = load_collection(db.conn(), &c.id).unwrap().scenes.into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["Live", "live (2)"]);
    }

    #[test]
    fn audio_settings_persist_validate_and_reach_the_program() {
        let (db, app) = db();
        let sid = app.active_scene_id.clone().unwrap();
        let mic = active(&db, &app).scenes[0].items[2].id.clone();
        let a = AudioProps { volume_db: -12.0, muted: true, monitoring: crate::media::Monitoring::MonitorAndOutput, tracks: 0b11 };
        update_item(db.conn(), &mic, ItemPatch { audio: Some(a), ..Default::default() }).unwrap();
        assert_eq!(active(&db, &app).scenes[0].items[2].audio, a);
        let bad = AudioProps { volume_db: 99.0, ..a };
        assert_eq!(update_item(db.conn(), &mic, ItemPatch { audio: Some(bad), ..Default::default() }).unwrap_err().code(), "validation");
        let p = program_for_scene(db.conn(), &sid).unwrap();
        assert_eq!((p.items[2].id.as_str(), p.items[2].audio), (mic.as_str(), a));
    }

    #[test]
    fn filters_are_validated_per_source_and_reach_the_program() {
        let (db, app) = db();
        let sid = app.active_scene_id.clone().unwrap();
        let items = active(&db, &app).scenes[0].items.clone();
        let (display, mic) = (items[0].id.clone(), items[2].id.clone());
        let chroma = FilterSpec::ChromaKey { color: 0x00FF00, similarity: 400, smoothness: 80 };
        update_item(db.conn(), &display, ItemPatch { filters: Some(vec![chroma.clone()]), ..Default::default() }).unwrap();
        assert_eq!(update_item(db.conn(), &mic, ItemPatch { filters: Some(vec![chroma]), ..Default::default() }).unwrap_err().code(), "validation");
        update_item(db.conn(), &mic, ItemPatch { filters: Some(vec![FilterSpec::NoiseSuppression]), ..Default::default() }).unwrap();
        let p = program_for_scene(db.conn(), &sid).unwrap();
        assert_eq!(p.items[2].filters, vec![FilterSpec::NoiseSuppression]);
        let json = export_collection(db.conn(), app.active_collection_id.as_ref().unwrap()).unwrap();
        assert!(json.contains("noiseSuppression") && json.contains("chromaKey"));
    }

    #[test]
    fn a_scene_goes_back_to_how_it_was() {
        let (mut db, app) = db();
        let sid = app.active_scene_id.clone().unwrap();
        let before = active(&db, &app).scenes[0].items.clone();
        let mic = before[2].id.clone();
        update_item(db.conn(), &before[0].id, ItemPatch { name: Some("Game".into()), locked: Some(true), ..Default::default() }).unwrap();
        remove_item(db.conn(), &mic).unwrap();
        add_item(db.conn(), &sid, None, &SourceSpec::ColorFill { rgba: 0xFF }).unwrap();
        let after = active(&db, &app).scenes[0].items.clone();
        assert_ne!(before, after);

        // Undo, with the same ids, and redo.
        restore_items(db.conn_mut(), &sid, &after, &before).unwrap();
        assert_eq!(active(&db, &app).scenes[0].items, before);
        restore_items(db.conn_mut(), &sid, &before, &after).unwrap();
        assert_eq!(active(&db, &app).scenes[0].items, after);

        // Something wrong in it: nothing changes.
        let mut bad = before.clone();
        bad[1].name = " ".into();
        assert!(restore_items(db.conn_mut(), &sid, &after, &bad).is_err());
        assert_eq!(active(&db, &app).scenes[0].items, after);
        // A source of another scene can't be taken along.
        duplicate_scene(db.conn_mut(), &sid, "Copy").unwrap();
        let others = active(&db, &app).scenes[1].items.clone();
        assert_eq!(restore_items(db.conn_mut(), &sid, &after, &others).unwrap_err().code(), "validation");
        assert_eq!(active(&db, &app).scenes[0].items, after);
    }

    #[test]
    fn layer_folders_are_kept_together_and_travel_along() {
        let (mut db, app) = db();
        let sid = app.active_scene_id.clone().unwrap();
        let ids: Vec<String> = active(&db, &app).scenes[0].items.iter().map(|i| i.id.clone()).collect();
        let place = |n: usize, f: Option<&str>| Placed { id: ids[n].clone(), folder: f.map(str::to_string) };
        let folders = |c: &Collection, s: usize| c.scenes[s].items.iter().map(|i| i.folder.clone()).collect::<Vec<_>>();

        arrange_items(db.conn_mut(), &sid, &[place(2, None), place(0, Some(" Sound ")), place(1, Some("Sound"))]).unwrap();
        let sound = Some("Sound".to_string());
        assert_eq!(folders(&active(&db, &app), 0), [None, sound.clone(), sound.clone()]);
        assert_eq!(active(&db, &app).scenes[0].items[0].id, ids[2]);

        let split = arrange_items(db.conn_mut(), &sid, &[place(0, Some("A")), place(1, None), place(2, Some("A"))]);
        assert_eq!(split.unwrap_err().code(), "validation");
        assert_eq!(arrange_items(db.conn_mut(), &sid, &[place(0, None)]).unwrap_err().code(), "validation");
        assert_eq!(folders(&active(&db, &app), 0), [None, sound.clone(), sound.clone()], "refused changes change nothing");

        update_folder(db.conn(), &sid, "Sound", Some(false), None).unwrap();
        update_folder(db.conn(), &sid, "Sound", None, Some(true)).unwrap();
        let seen: Vec<_> = active(&db, &app).scenes[0].items.iter().map(|i| (i.visible, i.locked)).collect();
        assert_eq!(seen, [(true, false), (false, true), (false, true)]);
        assert_eq!(update_folder(db.conn(), &sid, "Nope", Some(true), None).unwrap_err().code(), "not_found");

        duplicate_scene(db.conn_mut(), &sid, "Copy").unwrap();
        assert_eq!(folders(&active(&db, &app), 1), [None, sound.clone(), sound.clone()]);
        let json = export_collection(db.conn(), app.active_collection_id.as_ref().unwrap()).unwrap();
        let there = import_collection(db.conn_mut(), &json).unwrap();
        assert_eq!(folders(&load_collection(db.conn(), &there.id).unwrap(), 0), [None, sound.clone(), sound]);
    }

    #[test]
    fn unreadable_items_are_skipped_not_fatal() {
        let (db, app) = db();
        let sid = app.active_scene_id.clone().unwrap();
        db.conn()
            .execute(
                "INSERT INTO scene_items (id, scene_id, name, source, transform, position) VALUES ('x', ?1, 'Future', '{\"kind\":\"hologram\"}', '{}', 99)",
                [&sid],
            )
            .unwrap();
        assert_eq!(active(&db, &app).scenes[0].items.len(), 3);
    }
}
