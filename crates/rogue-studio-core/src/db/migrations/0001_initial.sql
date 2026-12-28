-- 0001: application settings and profiles.
--
-- app_settings is a single-row table holding the AppSettings JSON document.
-- profiles holds one row per profile; `settings` is the ProfileSettings JSON.
-- JSON documents are versioned by serde defaults (new fields get defaults),
-- while structural changes go through new numbered migrations.

CREATE TABLE app_settings (
    id         INTEGER PRIMARY KEY CHECK (id = 1),
    data       TEXT    NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE profiles (
    id         TEXT    PRIMARY KEY NOT NULL,
    name       TEXT    NOT NULL COLLATE NOCASE UNIQUE,
    settings   TEXT    NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
