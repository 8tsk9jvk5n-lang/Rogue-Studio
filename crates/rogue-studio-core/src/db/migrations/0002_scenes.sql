-- 0002: scene collections, scenes and scene items.
--
-- A collection is a set of scenes (like OBS scene collections) and is
-- independent of profiles. Item `source` is a SourceSpec JSON document and
-- `transform` a Transform JSON document, both validated in Rust.

CREATE TABLE scene_collections (
    id         TEXT    PRIMARY KEY NOT NULL,
    name       TEXT    NOT NULL COLLATE NOCASE UNIQUE,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE scenes (
    id            TEXT    PRIMARY KEY NOT NULL,
    collection_id TEXT    NOT NULL REFERENCES scene_collections(id) ON DELETE CASCADE,
    name          TEXT    NOT NULL COLLATE NOCASE,
    position      INTEGER NOT NULL,
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL,
    UNIQUE (collection_id, name)
);
CREATE INDEX scenes_by_collection ON scenes (collection_id, position);

CREATE TABLE scene_items (
    id         TEXT    PRIMARY KEY NOT NULL,
    scene_id   TEXT    NOT NULL REFERENCES scenes(id) ON DELETE CASCADE,
    name       TEXT    NOT NULL,
    source     TEXT    NOT NULL,
    visible    INTEGER NOT NULL DEFAULT 1,
    locked     INTEGER NOT NULL DEFAULT 0,
    transform  TEXT    NOT NULL,
    position   INTEGER NOT NULL
);
CREATE INDEX scene_items_by_scene ON scene_items (scene_id, position);
