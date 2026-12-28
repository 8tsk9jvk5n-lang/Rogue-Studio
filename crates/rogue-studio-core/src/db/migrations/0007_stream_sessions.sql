-- 0007: live session history (what went out where, measured by the engine).
CREATE TABLE stream_sessions (
    id          TEXT    PRIMARY KEY NOT NULL,
    started_at  INTEGER NOT NULL,
    ended_at    INTEGER
);

CREATE TABLE stream_session_outputs (
    id              TEXT    PRIMARY KEY NOT NULL,
    session_id      TEXT    NOT NULL REFERENCES stream_sessions(id) ON DELETE CASCADE,
    destination_id  TEXT,
    name            TEXT    NOT NULL,
    platform        TEXT    NOT NULL,
    started_at      INTEGER NOT NULL,
    ended_at        INTEGER,
    bytes           INTEGER NOT NULL DEFAULT 0,
    frames          INTEGER NOT NULL DEFAULT 0,
    dropped_frames  INTEGER NOT NULL DEFAULT 0,
    reconnects      INTEGER NOT NULL DEFAULT 0,
    error           TEXT
);
CREATE INDEX stream_session_outputs_session ON stream_session_outputs(session_id);
