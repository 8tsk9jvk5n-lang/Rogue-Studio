-- 0009: overlays (Milestone 6). `widgets` is a JSON array validated in Rust.
CREATE TABLE overlays (
    id         TEXT    PRIMARY KEY NOT NULL,
    name       TEXT    NOT NULL COLLATE NOCASE UNIQUE,
    width      INTEGER NOT NULL,
    height     INTEGER NOT NULL,
    widgets    TEXT    NOT NULL DEFAULT '[]',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
