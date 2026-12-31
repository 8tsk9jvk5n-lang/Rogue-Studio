-- 0016: sound that's in the mixer for every scene, without being a source in
-- one: microphones, outputs and programs. It belongs to this computer, so it
-- isn't part of a scene collection. Columns as in scene_items.
CREATE TABLE mixer_channels (
    id       TEXT    PRIMARY KEY NOT NULL,
    name     TEXT    NOT NULL,
    source   TEXT    NOT NULL UNIQUE,
    audio    TEXT    NOT NULL,
    filters  TEXT    NOT NULL,
    position INTEGER NOT NULL
);
