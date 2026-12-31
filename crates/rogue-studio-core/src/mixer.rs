//! Sound channels that play in every scene. They're in the mixer, not in the
//! list of sources, and have what a source has: a name, volume and filters.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;

use crate::media::{AudioProps, FilterSpec, SourceSpec, Transform, validate_filters};
use crate::scenes::{ItemPatch, SceneItem, default_item_name, new_id, normalize_name};
use crate::{CoreError, CoreResult};

/// The engine has room for more, but nobody can mix more than this by hand.
pub const MAX_CHANNELS: usize = 24;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewChannel {
    pub source: SourceSpec,
    pub name: Option<String>,
}

pub fn list(conn: &Connection) -> CoreResult<Vec<SceneItem>> {
    let mut st = conn.prepare("SELECT id, name, source, audio, filters FROM mixer_channels ORDER BY position")?;
    let rows: Vec<(String, String, String, String, String)> =
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<Result<_, _>>()?;
    let mut out = Vec::with_capacity(rows.len());
    for (id, name, source, audio, filters) in rows {
        let Ok(source) = serde_json::from_str::<SourceSpec>(&source) else {
            tracing::warn!(channel = %id, "skipping unreadable mixer channel");
            continue;
        };
        out.push(SceneItem {
            id,
            name,
            source,
            visible: true,
            locked: false,
            transform: Transform::default(),
            audio: serde_json::from_str(&audio).unwrap_or_default(),
            filters: serde_json::from_str(&filters).unwrap_or_default(),
            folder: None,
        });
    }
    Ok(out)
}

pub fn get(conn: &Connection, id: &str) -> CoreResult<Option<SceneItem>> {
    Ok(list(conn)?.into_iter().find(|c| c.id == id))
}

/// Adds channels at the end; what's in the mixer already is left as it is.
pub fn add(conn: &mut Connection, new: &[NewChannel]) -> CoreResult<()> {
    let tx = conn.transaction()?;
    for c in new {
        if !c.source.is_audio() {
            return Err(CoreError::validation("Only microphones, outputs and programs can be in the mixer for every scene."));
        }
        c.source.validate()?;
        let source = serde_json::to_string(&c.source)?;
        let there: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM mixer_channels WHERE source = ?1)", [&source], |r| r.get(0))?;
        if there {
            continue;
        }
        let (count, next): (i64, i64) = tx.query_row("SELECT COUNT(*), COALESCE(MAX(position) + 1, 0) FROM mixer_channels", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if count as usize >= MAX_CHANNELS {
            return Err(CoreError::validation(format!("The mixer has room for {MAX_CHANNELS} channels. Remove one first.")));
        }
        // Names come from Windows and can be longer than a name here may be.
        let name: String = c.name.as_deref().map(str::trim).filter(|n| !n.is_empty()).unwrap_or(default_item_name(&c.source)).chars().take(64).collect();
        tx.execute(
            "INSERT INTO mixer_channels (id, name, source, audio, filters, position) VALUES (?1, ?2, ?3, ?4, '[]', ?5)",
            params![new_id(), normalize_name(&name, "Channel")?, source, serde_json::to_string(&AudioProps::default())?, next],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Changes what's in the patch. False: there's no such channel.
pub fn update(conn: &Connection, id: &str, patch: &ItemPatch) -> CoreResult<bool> {
    let Some(mut c) = get(conn, id)? else { return Ok(false) };
    if let Some(name) = &patch.name {
        c.name = normalize_name(name, "Channel")?;
    }
    if let Some(source) = &patch.source {
        source.validate()?;
        if !source.is_audio() {
            return Err(CoreError::validation("Only microphones, outputs and programs can be in the mixer for every scene."));
        }
        c.source = source.clone();
    }
    if let Some(audio) = &patch.audio {
        audio.validate()?;
        c.audio = *audio;
    }
    if let Some(filters) = &patch.filters {
        validate_filters(filters, true, false)?;
        c.filters = filters.clone();
    }
    let source = serde_json::to_string(&c.source)?;
    let taken: Option<String> = conn.query_row("SELECT name FROM mixer_channels WHERE source = ?1 AND id <> ?2", params![source, id], |r| r.get(0)).optional()?;
    if let Some(name) = taken {
        return Err(CoreError::Conflict(format!("\"{name}\" in the mixer has this sound already.")));
    }
    conn.execute(
        "UPDATE mixer_channels SET name = ?1, source = ?2, audio = ?3, filters = ?4 WHERE id = ?5",
        params![c.name, source, serde_json::to_string(&c.audio)?, serde_json::to_string::<Vec<FilterSpec>>(&c.filters)?, id],
    )?;
    Ok(true)
}

/// False: there's no such channel.
pub fn remove(conn: &Connection, id: &str) -> CoreResult<bool> {
    Ok(conn.execute("DELETE FROM mixer_channels WHERE id = ?1", [id])? > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;
    use crate::scenes;

    fn output(id: &str) -> SourceSpec {
        SourceSpec::DesktopAudio { device_id: Some(id.into()) }
    }
    fn channel(id: &str) -> NewChannel {
        NewChannel { source: output(id), name: Some(id.into()) }
    }

    #[test]
    fn channels_play_in_every_scene_and_once() {
        let mut db = Database::open_in_memory().unwrap();
        let app = scenes::ensure_initialized(db.conn_mut()).unwrap();
        let first = app.active_scene_id.unwrap();
        let second = scenes::create_scene(db.conn(), &app.active_collection_id.unwrap(), None).unwrap();
        scenes::add_item(db.conn(), &second, None, &output("Music")).unwrap();

        add(db.conn_mut(), &[channel("Game"), channel("Music"), channel("Game")]).unwrap();
        add(db.conn_mut(), &[channel("Music")]).unwrap();
        let all = list(db.conn()).unwrap();
        assert_eq!(all.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Game", "Music"]);

        let sounds = |scene: &str| scenes::program_for_scene(db.conn(), scene).unwrap().items.into_iter().filter(|i| i.source == output("Music") || i.source == output("Game")).map(|i| i.id).collect::<Vec<_>>();
        let ids: Vec<String> = all.iter().map(|c| c.id.clone()).collect();
        assert_eq!(sounds(&first), ids);
        assert_eq!(sounds(&second), ids, "the mixer's channel plays, not the scene's as well");
    }

    #[test]
    fn channels_can_be_changed_and_removed() {
        let mut db = Database::open_in_memory().unwrap();
        add(db.conn_mut(), &[channel("Game"), channel("Music"), NewChannel { source: SourceSpec::Microphone { device_id: None }, name: None }]).unwrap();
        let all = list(db.conn()).unwrap();
        assert_eq!(all[2].name, "Microphone");
        let audio = AudioProps { volume_db: -6.0, muted: true, ..Default::default() };
        let patch = ItemPatch { name: Some("Songs".into()), audio: Some(audio), filters: Some(vec![FilterSpec::Gain { db: 3.0 }]), ..Default::default() };
        assert!(update(db.conn(), &all[1].id, &patch).unwrap());
        let c = get(db.conn(), &all[1].id).unwrap().unwrap();
        assert_eq!((c.name.as_str(), &c.audio, c.filters.len()), ("Songs", &audio, 1));

        let same = ItemPatch { source: Some(output("Game")), ..Default::default() };
        assert_eq!(update(db.conn(), &all[1].id, &same).unwrap_err().code(), "conflict");
        assert!(!update(db.conn(), "nope", &patch).unwrap());
        assert!(remove(db.conn(), &all[0].id).unwrap());
        assert!(!remove(db.conn(), &all[0].id).unwrap());
        assert_eq!(list(db.conn()).unwrap().len(), 2);
    }

    #[test]
    fn says_no_to_pictures_and_too_many() {
        let mut db = Database::open_in_memory().unwrap();
        let picture = NewChannel { source: SourceSpec::ColorFill { rgba: 0xFF }, name: None };
        assert!(add(db.conn_mut(), &[channel("Game"), picture]).is_err());
        assert!(list(db.conn()).unwrap().is_empty(), "all or nothing");
        let long = NewChannel { source: output("x"), name: Some("Ä".repeat(200)) };
        add(db.conn_mut(), &[long]).unwrap();
        let many: Vec<_> = (0..MAX_CHANNELS).map(|n| channel(&n.to_string())).collect();
        assert!(add(db.conn_mut(), &many).is_err());
        add(db.conn_mut(), &many[1..]).unwrap();
        assert_eq!(list(db.conn()).unwrap().len(), MAX_CHANNELS);
    }
}
