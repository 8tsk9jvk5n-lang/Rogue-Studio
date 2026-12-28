-- 0008: chatbot (Milestone 5). No tokens here: they live in the OS keychain.
CREATE TABLE bot_config (
    key    TEXT PRIMARY KEY NOT NULL,
    value  TEXT NOT NULL
);

CREATE TABLE bot_commands (
    id               TEXT    PRIMARY KEY NOT NULL,
    name             TEXT    NOT NULL COLLATE NOCASE UNIQUE,
    aliases          TEXT    NOT NULL DEFAULT '[]',
    response         TEXT    NOT NULL,
    permission       TEXT    NOT NULL,
    global_cooldown  INTEGER NOT NULL,
    user_cooldown    INTEGER NOT NULL,
    enabled          INTEGER NOT NULL DEFAULT 1,
    uses             INTEGER NOT NULL DEFAULT 0,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL
);

CREATE TABLE bot_timers (
    id                TEXT    PRIMARY KEY NOT NULL,
    name              TEXT    NOT NULL,
    message           TEXT    NOT NULL,
    interval_minutes  INTEGER NOT NULL,
    min_lines         INTEGER NOT NULL,
    only_when_live    INTEGER NOT NULL DEFAULT 1,
    enabled           INTEGER NOT NULL DEFAULT 1,
    position          INTEGER NOT NULL
);

CREATE TABLE bot_points (
    platform      TEXT    NOT NULL,
    user_id       TEXT    NOT NULL,
    login         TEXT    NOT NULL,
    display_name  TEXT    NOT NULL,
    points        INTEGER NOT NULL DEFAULT 0,
    updated_at    INTEGER NOT NULL,
    PRIMARY KEY (platform, user_id)
);
CREATE INDEX bot_points_login ON bot_points(platform, login);

CREATE TABLE bot_giveaways (
    id          TEXT    PRIMARY KEY NOT NULL,
    title       TEXT    NOT NULL,
    keyword     TEXT    NOT NULL,
    entry_cost  INTEGER NOT NULL,
    min_role    TEXT    NOT NULL,
    status      TEXT    NOT NULL,
    created_at  INTEGER NOT NULL,
    closed_at   INTEGER
);

CREATE TABLE bot_giveaway_entries (
    giveaway_id   TEXT    NOT NULL REFERENCES bot_giveaways(id) ON DELETE CASCADE,
    platform      TEXT    NOT NULL,
    user_id       TEXT    NOT NULL,
    login         TEXT    NOT NULL,
    display_name  TEXT    NOT NULL,
    entered_at    INTEGER NOT NULL,
    winner_rank   INTEGER,
    PRIMARY KEY (giveaway_id, platform, user_id)
);
