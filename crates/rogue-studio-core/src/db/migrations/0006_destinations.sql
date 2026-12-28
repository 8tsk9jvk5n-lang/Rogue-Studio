-- 0006: streaming destinations. Stream keys are NOT stored here; they live in
-- the OS credential store under "destination/<id>/stream-key".
CREATE TABLE destinations (
    id                  TEXT    PRIMARY KEY NOT NULL,
    name                TEXT    NOT NULL COLLATE NOCASE UNIQUE,
    platform            TEXT    NOT NULL,
    server_url          TEXT    NOT NULL,
    enabled             INTEGER NOT NULL DEFAULT 1,
    video_bitrate_kbps  INTEGER NOT NULL,
    audio_bitrate_kbps  INTEGER NOT NULL,
    keyframe_sec        INTEGER NOT NULL,
    video_encoder       TEXT,
    reconnect_retries   INTEGER NOT NULL,
    reconnect_delay_sec INTEGER NOT NULL,
    position            INTEGER NOT NULL,
    created_at          INTEGER NOT NULL,
    updated_at          INTEGER NOT NULL
);
