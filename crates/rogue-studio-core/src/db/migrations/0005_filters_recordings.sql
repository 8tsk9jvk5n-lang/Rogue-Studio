-- 0005: per-item filters (JSON list) and recording/replay history.
ALTER TABLE scene_items ADD COLUMN filters TEXT;

CREATE TABLE recordings (
    id          TEXT    PRIMARY KEY NOT NULL,
    kind        TEXT    NOT NULL CHECK (kind IN ('recording', 'replay')),
    path        TEXT    NOT NULL,
    container   TEXT    NOT NULL,
    width       INTEGER NOT NULL,
    height      INTEGER NOT NULL,
    fps         TEXT    NOT NULL,
    started_at  INTEGER NOT NULL,
    ended_at    INTEGER,
    bytes       INTEGER,
    error       TEXT
);
CREATE INDEX recordings_by_start ON recordings (started_at DESC);
