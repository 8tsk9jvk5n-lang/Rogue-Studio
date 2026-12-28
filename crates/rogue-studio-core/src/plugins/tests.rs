use super::*;
use serde_json::json;

fn manifest(extra: Value) -> Manifest {
    let mut base = json!({ "id": "com.example.dice", "name": "Dice", "version": "1.0.0" });
    base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    Manifest::parse(base.to_string().as_bytes()).unwrap()
}

fn parse_err(extra: Value) -> String {
    let mut base = json!({ "id": "com.example.dice", "name": "Dice", "version": "1.0.0" });
    base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    Manifest::parse(base.to_string().as_bytes()).unwrap_err().to_string()
}

fn db() -> crate::db::Database {
    crate::db::Database::open_in_memory().unwrap()
}

#[test]
fn parses_a_full_manifest() {
    let m = manifest(json!({
        "permissions": ["events:chat", "chat:send", "network"],
        "network": ["api.open-meteo.com"],
        "settings": [{ "key": "sides", "label": "Sides", "type": "number", "default": 6, "min": 2, "max": 100 }, { "key": "token", "label": "Token", "type": "secret" }],
        "actions": [{ "id": "roll", "label": "Roll", "params": [{ "key": "count", "label": "Dice", "type": "number", "default": 1 }] }],
        "triggers": [{ "id": "crit", "label": "Natural 20", "fields": ["user"] }],
        "widgets": [{ "id": "poll", "name": "Poll", "html": "widgets/poll.html" }]
    }));
    assert_eq!(m.main, "main.js");
    assert_eq!(m.requested().permissions.len(), 3);
    assert!(m.action("roll").is_some());
    assert_eq!(m.widgets[0].width, 600);
}

#[test]
fn rejects_bad_manifests() {
    assert!(parse_err(json!({ "id": "Dice" })).contains("plugin id"));
    assert!(parse_err(json!({ "id": "a/../b" })).contains("plugin id"));
    assert!(parse_err(json!({ "apiVersion": 2 })).contains("plugin API 2"));
    assert!(parse_err(json!({ "main": "../evil.js" })).contains("main"));
    assert!(parse_err(json!({ "permissions": ["root:everything"] })).contains("can't be read"));
    assert!(parse_err(json!({ "unknownField": 1 })).contains("can't be read"));
    assert!(parse_err(json!({ "permissions": ["chat:send", "chat:send"] })).contains("twice"));
    assert!(parse_err(json!({ "network": ["api.example.org"] })).contains("permission isn't requested"));
    assert!(parse_err(json!({ "permissions": ["network"] })).contains("needs the hosts"));
    for host in ["localhost", "127.0.0.1", "192.168.1.10", "printer.local", "router", "intranet.lan", "[::1]", "a..b.com"] {
        assert!(parse_err(json!({ "permissions": ["network"], "network": [host] })).contains("public host"), "{host}");
    }
    assert!(parse_err(json!({ "actions": [{ "id": "a", "label": "A" }, { "id": "a", "label": "B" }] })).contains("unique"));
    assert!(parse_err(json!({ "actions": [{ "id": "a", "label": "A", "params": [{ "key": "k", "label": "K", "type": "secret" }] }] })).contains("can't be a secret"));
    assert!(parse_err(json!({ "settings": [{ "key": "c", "label": "C", "type": "select" }] })).contains("options"));
    assert!(parse_err(json!({ "settings": [{ "key": "n", "label": "N", "type": "number", "default": "x" }] })).contains("default"));
    assert!(parse_err(json!({ "widgets": [{ "id": "w", "name": "W", "html": "/etc/passwd" }] })).contains("Widget"));
}

#[test]
fn hosts() {
    assert!(valid_host("api.open-meteo.com") && valid_host("API.Twitch.tv"));
    assert!(!valid_host("localhost") && !valid_host("10.0.0.1") && !valid_host("x.local") && !valid_host("-a.com") && !valid_host("a.com:8080"));
}

#[test]
fn grants() {
    let g = Grant { permissions: vec![Permission::ChatSend, Permission::Network], network: vec!["api.a.com".into()] };
    assert!(g.allows(Permission::ChatSend) && !g.allows(Permission::ScenesControl));
    assert!(g.allows_host("API.a.com") && !g.allows_host("api.b.com"));
    let wanted = Grant { permissions: vec![Permission::ChatSend, Permission::ScenesControl], network: vec!["api.a.com".into(), "api.b.com".into()] };
    let missing = g.missing(&wanted);
    assert_eq!(missing.permissions, [Permission::ScenesControl]);
    assert_eq!(missing.network, ["api.b.com"]);
    assert!(g.missing(&g).is_empty());
    // Without the network permission, listed hosts don't count.
    assert!(!Grant { permissions: vec![], network: vec!["api.a.com".into()] }.allows_host("api.a.com"));
}

#[test]
fn values_are_checked_and_defaulted() {
    let m = manifest(json!({ "settings": [
        { "key": "sides", "label": "Sides", "type": "number", "default": 6, "min": 2, "max": 100 },
        { "key": "loud", "label": "Loud", "type": "toggle" },
        { "key": "mode", "label": "Mode", "type": "select", "options": [{ "value": "a", "label": "A" }, { "value": "b", "label": "B" }] },
        { "key": "msg", "label": "Message", "type": "text", "maxLength": 5 },
        { "key": "token", "label": "Token", "type": "secret" }
    ] }));
    let v = validate_values(&m.settings, &Map::new()).unwrap();
    assert_eq!(Value::Object(v), json!({ "sides": 6.0, "loud": false, "mode": "a", "msg": "" }));
    let v = validate_values(&m.settings, json!({ "sides": "20", "loud": true, "mode": "b", "extra": 1, "token": "x" }).as_object().unwrap()).unwrap();
    assert_eq!(v["sides"], json!(20.0));
    assert!(!v.contains_key("extra") && !v.contains_key("token"), "unknown keys and secrets are dropped");
    assert!(validate_values(&m.settings, json!({ "sides": 1 }).as_object().unwrap()).unwrap_err().to_string().contains("between 2 and 100"));
    assert!(validate_values(&m.settings, json!({ "mode": "z" }).as_object().unwrap()).is_err());
    assert!(validate_values(&m.settings, json!({ "msg": "toolong" }).as_object().unwrap()).is_err());
}

#[test]
fn install_update_and_uninstall() {
    let d = db();
    let c = d.conn();
    let m = manifest(json!({ "permissions": ["chat:send"], "settings": [{ "key": "sides", "label": "Sides", "type": "number", "default": 6 }] }));
    let p = install(c, &m, &m.requested(), "abc").unwrap();
    assert!(p.enabled && p.grant.allows(Permission::ChatSend));
    save_settings(c, &m.id, json!({ "sides": 12 }).as_object().unwrap()).unwrap();
    set_enabled(c, &m.id, false).unwrap();
    // Update keeps settings and the on/off state.
    let mut m2 = m.clone();
    m2.version = "1.1.0".into();
    let p = install(c, &m2, &m.requested(), "def").unwrap();
    assert_eq!((p.manifest.version.as_str(), p.settings["sides"].clone(), p.enabled, p.sha256.as_str()), ("1.1.0", json!(12.0), false, "def"));
    storage_set(c, &m.id, "count", &json!({ "n": 3 })).unwrap();
    assert_eq!(storage_get(c, &m.id, "count").unwrap(), Some(json!({ "n": 3 })));
    assert_eq!(storage_keys(c, &m.id).unwrap(), ["count"]);
    uninstall(c, &m.id).unwrap();
    assert!(get(c, &m.id).is_err());
    assert_eq!(storage_get(c, &m.id, "count").unwrap(), None, "storage goes with the plugin");
    assert!(uninstall(c, &m.id).is_err());
}

#[test]
fn storage_limits() {
    let d = db();
    let c = d.conn();
    assert!(storage_set(c, "p", "", &json!(1)).is_err());
    assert!(storage_set(c, "p", "big", &json!("x".repeat(MAX_STORAGE_VALUE))).is_err());
    let chunk = json!("x".repeat(60_000));
    for i in 0..16 {
        storage_set(c, "p", &format!("k{i}"), &chunk).unwrap();
    }
    assert!(storage_set(c, "p", "k16", &chunk).unwrap_err().to_string().contains("full"));
    // Replacing a key counts its new size only.
    storage_set(c, "p", "k0", &chunk).unwrap();
    storage_delete(c, "p", "k0").unwrap();
    storage_set(c, "p", "k16", &chunk).unwrap();
}
