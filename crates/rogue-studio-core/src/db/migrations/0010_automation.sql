-- 0010: automation workflows (Milestone 7). JSON columns are validated in Rust.
-- Webhook secrets live in the OS keychain, not here.
CREATE TABLE automation_workflows (
    id            TEXT    PRIMARY KEY NOT NULL,
    name          TEXT    NOT NULL COLLATE NOCASE UNIQUE,
    enabled       INTEGER NOT NULL DEFAULT 1,
    trigger       TEXT    NOT NULL,
    conditions    TEXT    NOT NULL DEFAULT '[]',
    actions       TEXT    NOT NULL DEFAULT '[]',
    cooldown_secs INTEGER NOT NULL DEFAULT 0,
    position      INTEGER NOT NULL,
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
);

CREATE TABLE automation_vars (
    name       TEXT PRIMARY KEY NOT NULL COLLATE NOCASE,
    value      TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
