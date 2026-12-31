use super::*;
use crate::db::Database;
use crate::media::{SourceSpec, Transform};
use crate::secrets::{MemoryStore, SecretStore};
use rusqlite::params;

// A home folder as this system writes it (Windows needs a drive letter for a
// path to be complete).
#[cfg(not(windows))]
const HOME_A: &str = "/home/ana";
#[cfg(windows)]
const HOME_A: &str = "C:/Users/ana";

fn fresh() -> Database {
    let mut db = Database::open_in_memory().unwrap();
    profiles::ensure_initialized(db.conn_mut()).unwrap();
    scenes::ensure_initialized(db.conn_mut()).unwrap();
    db
}

fn dump(conn: &Connection, t: &Table) -> Vec<Vec<Sql>> {
    let mut st = conn.prepare(&format!("SELECT {} FROM {} ORDER BY rowid", quoted(t.columns), t.name)).unwrap();
    st.query_map([], |r| (0..t.columns.len()).map(|i| r.get(i)).collect::<rusqlite::Result<Vec<Sql>>>()).unwrap().collect::<Result<_, _>>().unwrap()
}

/// A studio with something in every part.
fn full() -> (Database, MemoryStore) {
    let db = fresh();
    let store = MemoryStore::default();
    let c = db.conn();
    let app = settings::load_app_settings(c).unwrap();
    let scene = app.active_scene_id.clone().unwrap();
    let image = SourceSpec::Image { path: format!("{HOME_A}/Pictures/logo \"new\".png") };
    scenes::add_item(c, &scene, Some("Logo"), &image).unwrap();
    crate::destinations::create(
        c,
        &store,
        &serde_json::from_value(serde_json::json!({"name": "Main", "platform": "twitch", "serverUrl": "rtmp://live.twitch.tv/app"})).unwrap(),
        "live_VERY_SECRET",
    )
    .unwrap();
    c.execute("INSERT INTO overlays (id, name, width, height, widgets, created_at, updated_at) VALUES ('o1', 'Alerts', 1920, 1080, '[]', 1, 1)", []).unwrap();
    c.execute(
        "INSERT INTO bot_commands (id, name, response, permission, global_cooldown, user_cooldown, created_at, updated_at) VALUES ('c1', 'hi', 'Hello {user}, {home}', 'everyone', 0, 0, 1, 1)",
        [],
    )
    .unwrap();
    c.execute("INSERT INTO bot_config (key, value) VALUES ('twitch', '{\"clientId\":\"abc\"}')", []).unwrap();
    c.execute("INSERT INTO bot_points VALUES ('twitch', '7', 'viewer7', 'Viewer7', 40, 1)", []).unwrap();
    c.execute("INSERT INTO automation_vars VALUES ('last_follower', 'viewer7', 1)", []).unwrap();
    c.execute("INSERT INTO control_clients VALUES ('k1', 'Deck', 'HASHHASH', 1, 1)", []).unwrap();
    integrations::set(c, integrations::Service::StreamerBot, &integrations::ServiceConfig { enabled: true, options: [("port".to_string(), "8080".to_string())].into() }).unwrap();
    (db, store)
}

#[test]
fn comes_back_the_same_on_another_computer() {
    let (a, _) = full();
    let json = export(a.conn(), "0.1.0", Some(HOME_A), true).unwrap();
    let mut b = fresh();
    check(&json, Some(HOME_A)).unwrap().restore(b.conn_mut()).unwrap();
    for t in TABLES.iter().filter(|t| t.only.is_empty()) {
        assert_eq!(dump(a.conn(), t), dump(b.conn(), t), "{}", t.name);
    }
    // And the program opens it as its own.
    profiles::ensure_initialized(b.conn_mut()).unwrap();
    scenes::ensure_initialized(b.conn_mut()).unwrap();
    assert_eq!(settings::load_app_settings(a.conn()).unwrap(), settings::load_app_settings(b.conn()).unwrap());
}

#[test]
fn paths_move_to_the_other_home_folder() {
    let (a, _) = full();
    let json = export(a.conn(), "0.1.0", Some(HOME_A), false).unwrap();
    assert!(!json.contains(HOME_A), "the user name of the computer isn't in it");
    let mut b = fresh();
    check(&json, Some(r"C:\Users\Bo")).unwrap().restore(b.conn_mut()).unwrap();
    let source: String = b.conn().query_row("SELECT source FROM scene_items WHERE name = 'Logo'", [], |r| r.get(0)).unwrap();
    assert_eq!(serde_json::from_str::<SourceSpec>(&source).unwrap(), SourceSpec::Image { path: "C:\\Users\\Bo/Pictures/logo \"new\".png".into() });
    let said: String = b.conn().query_row("SELECT response FROM bot_commands", [], |r| r.get(0)).unwrap();
    assert_eq!(said, "Hello {user}, {home}", "only paths change, never what the bot says");
}

#[test]
fn a_longer_name_that_starts_the_same_stays() {
    assert_eq!(hide_home(r#"["/home/ana","/home/ana/x","/home/anastasia/x"]"#, "/home/ana"), format!(r#"["{HOME}","{HOME}/x","/home/anastasia/x"]"#));
    assert_eq!(hide_home(r#""C:\\Users\\Ana\\Videos""#, r"C:\Users\Ana"), format!(r#""{HOME}\\Videos""#));
    assert_eq!(hide_home("/x", "/"), "/x");
}

#[test]
fn never_holds_secrets_nor_viewers_unless_asked() {
    let (a, store) = full();
    let plain = export(a.conn(), "0.1.0", Some(HOME_A), false).unwrap();
    for no in ["VERY_SECRET", "viewer7", "HASHHASH", "clientId", "bot_points", "automation_vars"] {
        assert!(!plain.contains(no), "{no}");
    }
    let all = export(a.conn(), "0.1.0", Some(HOME_A), true).unwrap();
    assert!(all.contains("viewer7") && !all.contains("VERY_SECRET") && !all.contains("HASHHASH"));
    // The key itself is still where it was.
    let id: String = a.conn().query_row("SELECT id FROM destinations", [], |r| r.get(0)).unwrap();
    assert!(store.get(&crate::destinations::key_ref(&id).unwrap()).unwrap().is_some());
}

#[test]
fn every_table_was_decided_about() {
    // A new table or column has to be looked at: in a backup, or on purpose not.
    const NOT: &[&str] = &[
        "schema_migrations", "recordings", "stream_sessions", "stream_session_outputs", "bot_giveaways", "bot_giveaway_entries", "plugins", "plugin_storage", "automation_runs", "control_clients",
    ];
    let db = Database::open_in_memory().unwrap();
    let mut st = db.conn().prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'").unwrap();
    for name in st.query_map([], |r| r.get::<_, String>(0)).unwrap().map(Result::unwrap) {
        let Some(t) = TABLES.iter().find(|t| t.name == name) else {
            assert!(NOT.contains(&name.as_str()), "{name} isn't in a backup, and nothing says why");
            continue;
        };
        let mut cols = db.conn().prepare(&format!("PRAGMA table_info({name})")).unwrap();
        let real: Vec<String> = cols.query_map([], |r| r.get(1)).unwrap().map(Result::unwrap).collect();
        assert_eq!(t.columns.to_vec(), real, "{name}");
    }
}

#[test]
fn without_viewers_the_points_here_stay() {
    let (a, _) = full();
    let json = export(a.conn(), "0.1.0", None, false).unwrap();
    let (mut b, _) = full();
    b.conn().execute("UPDATE bot_points SET points = 99", []).unwrap();
    check(&json, None).unwrap().restore(b.conn_mut()).unwrap();
    assert_eq!(b.conn().query_row("SELECT points FROM bot_points", [], |r| r.get::<_, i64>(0)).unwrap(), 99);
    let twitch: String = b.conn().query_row("SELECT value FROM bot_config WHERE key = 'twitch'", [], |r| r.get(0)).unwrap();
    assert!(twitch.contains("abc"), "how the chats are connected stays too");
    assert_eq!(b.conn().query_row("SELECT COUNT(*) FROM control_clients", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
}

#[test]
fn made_with_an_older_version() {
    // Version 12 didn't have bot_commands.cooldown_per_platform and scene_items.folder yet.
    let (a, _) = full();
    let mut doc: Value = serde_json::from_str(&export(a.conn(), "0.0.9", None, false).unwrap()).unwrap();
    doc["schema"] = 12.into();
    doc["tables"]["bot_commands"][0].as_object_mut().unwrap().remove("cooldown_per_platform");
    for item in doc["tables"]["scene_items"].as_array_mut().unwrap() {
        item.as_object_mut().unwrap().remove("folder");
    }
    doc["tables"].as_object_mut().unwrap().remove("integrations");
    let mut b = fresh();
    check(&doc.to_string(), None).unwrap().restore(b.conn_mut()).unwrap();
    assert_eq!(b.conn().query_row("SELECT cooldown_per_platform FROM bot_commands", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn says_no_and_changes_nothing() {
    let (a, _) = full();
    let good: Value = serde_json::from_str(&export(a.conn(), "0.1.0", None, false).unwrap()).unwrap();
    let but = |f: &dyn Fn(&mut Value)| {
        let mut v = good.clone();
        f(&mut v);
        v.to_string()
    };
    let bad = [
        "".into(),
        "{}".into(),
        "[1,2]".into(),
        "x".repeat(MAX_BYTES + 1),
        but(&|v| v["format"] = "rogue-studio.scene-collection".into()),
        but(&|v| v["version"] = 2.into()),
        but(&|v| v["schema"] = 999.into()),
        but(&|v| v["schema"] = 0.into()),
        but(&|v| v["tables"]["control_clients"] = serde_json::json!([])),
        but(&|v| v["tables"]["bot_points"] = serde_json::json!([])),
        but(&|v| v["tables"]["profiles"][0]["settings\"; DROP TABLE member"] = 1.into()),
        but(&|v| v["tables"]["profiles"][0]["settings"] = "nonsense".into()),
        but(&|v| v["tables"]["profiles"][0]["settings"] = r#"{"video":{"baseWidth":1}}"#.into()),
        but(&|v| v["tables"]["app_settings"][0]["data"] = r#"{"lastSection":"nowhere"}"#.into()),
        but(&|v| v["tables"]["scenes"][0]["collection_id"] = "nobody".into()),
        but(&|v| v["tables"]["scene_items"][0]["source"] = r#"{"kind":"virus"}"#.into()),
        but(&|v| v["tables"]["overlays"][0]["widgets"] = "{".into()),
        but(&|v| v["tables"]["integrations"][0]["options"] = r#"{"host":"evil host"}"#.into()),
        but(&|v| v["tables"]["integrations"][0]["options"] = r#"{"password":"x"}"#.into()),
        but(&|v| v["tables"]["bot_commands"][0]["response"] = Value::Null),
        but(&|v| v["surprise"] = 1.into()),
    ];
    for b in bad {
        let e = check(&b, None).err().unwrap_or_else(|| panic!("taken: {}", &b[..b.len().min(300)]));
        assert_eq!(e.code(), "validation", "{e}");
    }
}

#[test]
fn halfway_wrong_means_nothing_happened() {
    let (a, _) = full();
    let json = export(a.conn(), "0.1.0", None, false).unwrap();
    let mut b = fresh();
    let before: Vec<_> = TABLES.iter().map(|t| dump(b.conn(), t)).collect();
    // The live database refuses something the copy didn't.
    b.conn().execute_batch("CREATE TRIGGER no BEFORE INSERT ON bot_commands BEGIN SELECT RAISE(ABORT, 'no'); END;").unwrap();
    assert!(check(&json, None).unwrap().restore(b.conn_mut()).is_err());
    assert_eq!(before, TABLES.iter().map(|t| dump(b.conn(), t)).collect::<Vec<_>>());
}

#[test]
fn plugins_keep_their_code_and_get_their_settings() {
    let manifest: plugins::Manifest = serde_json::from_value(serde_json::json!({
        "id": "nice.plugin", "name": "Nice", "version": "1.0.0",
        "settings": [{"key": "color", "label": "Colour", "type": "text"}, {"key": "token", "label": "Token", "type": "secret"}]
    }))
    .unwrap();
    let (a, _) = full();
    plugins::install(a.conn(), &manifest, &plugins::Grant::default(), "aa").unwrap();
    plugins::save_settings(a.conn(), "nice.plugin", serde_json::json!({"color": "violet"}).as_object().unwrap()).unwrap();
    let json = export(a.conn(), "0.1.0", None, false).unwrap();
    let mut b = fresh();
    assert_eq!(check(&json, None).unwrap().summary(b.conn()).unwrap().missing_plugins, ["Nice"]);
    plugins::install(b.conn(), &manifest, &plugins::Grant::default(), "bb").unwrap();
    let c = check(&json, None).unwrap();
    let s = c.summary(b.conn()).unwrap();
    assert!(s.missing_plugins.is_empty());
    assert_eq!((s.collections, s.destinations, s.overlays, s.commands, s.viewers), (1, 1, 1, 1, false));
    c.restore(b.conn_mut()).unwrap();
    let p = plugins::get(b.conn(), "nice.plugin").unwrap();
    assert_eq!((p.settings["color"].as_str(), p.sha256.as_str()), (Some("violet"), "bb"));
}

#[test]
fn too_big_says_so() {
    let (a, _) = full();
    let big = format!("[\"{}\"]", "x".repeat(MAX_BYTES));
    a.conn().execute("UPDATE bot_commands SET aliases = ?1", params![big]).unwrap();
    assert!(export(a.conn(), "0.1.0", None, false).unwrap_err().to_string().contains("5 MB"));
    let _ = Transform::default();
}
